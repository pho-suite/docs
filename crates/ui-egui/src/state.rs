//! Local-only UI persistence under `<state>/pho-docs/ui/` (on Unix: private 0700 dir, 0600 files;
//! other platforms use the per-user state directory ACLs until platform ACL hardening lands).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::commands::{CommandId, command_actionable, command_from_key, command_key};
use crate::theme;

/// Local Options pages: first set is wired; unsupported pages stay disabled with reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionsPage {
    General,
    Display,
    Proofing,
    Save,
    Language,
    Accessibility,
    Advanced,
    CustomizeRibbon,
    Keyboard,
    AddIns,
    TrustCenter,
}

impl OptionsPage {
    pub(crate) const ALL: [OptionsPage; 11] = [
        OptionsPage::General,
        OptionsPage::Display,
        OptionsPage::Proofing,
        OptionsPage::Save,
        OptionsPage::Language,
        OptionsPage::Accessibility,
        OptionsPage::Advanced,
        OptionsPage::CustomizeRibbon,
        OptionsPage::Keyboard,
        OptionsPage::AddIns,
        OptionsPage::TrustCenter,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::General => crate::i18n::t("General"),
            Self::Display => crate::i18n::t("Display"),
            Self::Proofing => crate::i18n::t("Proofing"),
            Self::Save => crate::i18n::t("Save"),
            Self::Language => crate::i18n::t("Language"),
            Self::Accessibility => crate::i18n::t("Accessibility"),
            Self::Advanced => crate::i18n::t("Advanced"),
            Self::CustomizeRibbon => crate::i18n::t("Customize Ribbon"),
            Self::Keyboard => crate::i18n::t("Quick Access Toolbar"),
            Self::AddIns => crate::i18n::t("Add-ins"),
            Self::TrustCenter => crate::i18n::t("Trust Center"),
        }
    }

    pub(crate) fn disabled_reason(self) -> Option<&'static str> {
        match self {
            Self::General
            | Self::Display
            | Self::Proofing
            | Self::Save
            | Self::Language
            | Self::Keyboard
            | Self::CustomizeRibbon
            | Self::TrustCenter => None,
            Self::Accessibility => Some(crate::i18n::t(
                "Accessibility checker settings are not available in this prototype; no unverified accessibility claims are exposed.",
            )),
            Self::Advanced => {
                Some(crate::i18n::t("Advanced compatibility settings are not available in this prototype; no unverified options are exposed."))
            }
            Self::AddIns => Some(crate::i18n::t("Add-ins are disabled in this local-first prototype.")),
        }
    }
}

pub(crate) const MAX_STATE_FILE_BYTES: u64 = 16 * 1024;
pub(crate) const MAX_RECENT: usize = 20;
pub(crate) const MAX_PINNED: usize = 20;
pub(crate) const MAX_QAT: usize = 12;
const MAX_PATH_BYTES: usize = 4096;

/// Ribbon display modes mirrored from the Word-style ribbon display options menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RibbonDisplay {
    #[default]
    Always,
    TabsOnly,
    AutoHide,
}

impl RibbonDisplay {
    pub(crate) const ALL: [RibbonDisplay; 3] = [RibbonDisplay::Always, RibbonDisplay::TabsOnly, RibbonDisplay::AutoHide];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::TabsOnly => "tabs",
            Self::AutoHide => "auto-hide",
        }
    }

    pub(crate) fn from_key(value: &str) -> Option<Self> {
        match value {
            "always" => Some(Self::Always),
            "tabs" => Some(Self::TabsOnly),
            "auto-hide" => Some(Self::AutoHide),
            _ => None,
        }
    }
}

/// Private local display preference only; never document-author metadata.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct LocalDisplayIdentity {
    pub(crate) name: String,
    pub(crate) initials: String,
}

impl std::fmt::Debug for LocalDisplayIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Local identity may be personal data. Even diagnostic Debug output
        // should not print user-chosen names or initials.
        f.debug_struct("LocalDisplayIdentity").field("name_set", &!self.name.is_empty()).field("initials_set", &!self.initials.is_empty()).finish()
    }
}

impl LocalDisplayIdentity {
    fn safe_value(value: &str, max_bytes: usize, max_chars: usize) -> bool {
        value.len() <= max_bytes
            && value.chars().count() <= max_chars
            && !value.chars().any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
    }

    pub(crate) fn normalized(&self) -> Result<Self, &'static str> {
        if !Self::safe_value(&self.name, 128, 64) {
            return Err(crate::i18n::t("Display name must be at most 128 UTF-8 bytes and 64 characters, with no control or line-break characters."));
        }
        if !Self::safe_value(&self.initials, 16, 4) {
            return Err(crate::i18n::t("Initials must be at most 4 characters and 16 UTF-8 bytes, with no control or line-break characters."));
        }
        Ok(Self { name: self.name.trim().to_owned(), initials: self.initials.trim().to_owned() })
    }

    pub(crate) fn display_name(&self) -> &str {
        if self.name.is_empty() { crate::i18n::t("PHO Docs") } else { &self.name }
    }

    pub(crate) fn display_initials(&self) -> &str {
        if self.initials.is_empty() { crate::i18n::t("PD") } else { &self.initials }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UiPreferences {
    pub(crate) language: Option<String>,
    pub(crate) identity: LocalDisplayIdentity,
    /// Office theme preference: `None` follows the system; otherwise canonical
    /// `"white"`, `"dark-gray"`, `"black"` or `"colorful"` (legacy light/dark normalize to white/black).
    pub(crate) theme: Option<String>,
    /// Word-style "Never change the document page color" option for dark/black themes.
    pub(crate) never_change_page_color: bool,
    pub(crate) ribbon_display: RibbonDisplay,
    pub(crate) ruler_default: bool,
    pub(crate) autosave: bool,
    pub(crate) hidden_tabs: Vec<String>,
    pub(crate) qat: Vec<CommandId>,
}

pub(crate) const HIDEABLE_RIBBON_TABS: [&str; 9] = ["Insert", "Draw", "Design", "Layout", "References", "Mailings", "Review", "View", "Help"];

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            language: None,
            identity: LocalDisplayIdentity::default(),
            theme: None,
            never_change_page_color: true,
            ribbon_display: RibbonDisplay::Always,
            ruler_default: false,
            autosave: true,
            hidden_tabs: Vec::new(),
            qat: vec![CommandId::Save, CommandId::Undo, CommandId::Redo],
        }
    }
}

impl UiPreferences {
    pub(crate) fn set_tab_hidden(&mut self, tab: &str, hidden: bool) {
        if !HIDEABLE_RIBBON_TABS.contains(&tab) {
            return;
        }
        self.hidden_tabs.retain(|entry| entry != tab);
        if hidden {
            self.hidden_tabs.push(tab.to_owned());
        }
    }
}

impl UiPreferences {
    pub(crate) fn add_qat(&mut self, id: CommandId) -> bool {
        if self.qat.len() >= MAX_QAT || self.qat.contains(&id) || !command_actionable(id) {
            return false;
        }
        self.qat.push(id);
        true
    }

    pub(crate) fn remove_qat(&mut self, id: CommandId) -> bool {
        let before = self.qat.len();
        self.qat.retain(|command| *command != id);
        self.qat.len() != before
    }
}

fn private_dir(path: &Path, create: bool, label: &str) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{label} is not a real directory"))),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
            }
            Ok(true)
        }
        Err(error) => Err(error),
    }
}

fn ui_dir(state_root: &Path, create: bool) -> io::Result<PathBuf> {
    let base = state_root.join("pho-docs");
    let dir = base.join("ui");
    if !private_dir(state_root, create, "state root")? {
        return Ok(dir);
    }
    if !private_dir(&base, create, "UI state base")? {
        return Ok(dir);
    }
    if !private_dir(&dir, create, "UI state path")? {
        return Ok(dir);
    }
    if create {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(dir)
}

fn read_private(state_root: &Path, file: &str) -> io::Result<Option<String>> {
    let path = ui_dir(state_root, false)?.join(file);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_STATE_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "UI state file is not a private regular file"));
    }
    let file = File::open(&path)?;
    let opened = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if opened.dev() != meta.dev() || opened.ino() != meta.ino() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "UI state file was replaced while opening"));
        }
    }
    if !opened.is_file() || opened.len() > MAX_STATE_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "UI state file changed while reading"));
    }
    let mut text = String::new();
    file.take(MAX_STATE_FILE_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_STATE_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "UI state file exceeds cap"));
    }
    Ok(Some(text))
}

fn write_private(state_root: &Path, file: &str, contents: &str) -> io::Result<()> {
    if contents.len() as u64 > MAX_STATE_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "UI state content exceeds cap"));
    }
    let dir = ui_dir(state_root, true)?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    let temp = dir.join(format!(".{file}-{}-{nanos}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut handle = options.open(&temp)?;
    let result = (|| -> io::Result<()> {
        handle.write_all(contents.as_bytes())?;
        handle.sync_all()?;
        drop(handle);
        fs::rename(&temp, dir.join(file))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(crate) fn load_preferences(state_root: &Path) -> UiPreferences {
    let Some(text) = read_private(state_root, "preferences.txt").ok().flatten() else {
        return UiPreferences::default();
    };
    let mut prefs = UiPreferences {
        language: None,
        identity: LocalDisplayIdentity::default(),
        theme: None,
        never_change_page_color: true,
        ribbon_display: RibbonDisplay::Always,
        ruler_default: false,
        autosave: true,
        hidden_tabs: Vec::new(),
        qat: Vec::new(),
    };
    let mut saw_qat = false;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "language" => {
                prefs.language = matches!(value, "en" | "vi").then(|| value.to_owned());
            }
            "profile_name" => {
                if LocalDisplayIdentity::safe_value(value, 128, 64) {
                    prefs.identity.name = value.trim().to_owned();
                }
            }
            "profile_initials" => {
                if LocalDisplayIdentity::safe_value(value, 16, 4) {
                    prefs.identity.initials = value.trim().to_owned();
                }
            }
            "theme" => {
                prefs.theme = theme::canonical_theme_preference(value).flatten().map(str::to_owned);
            }
            "never_change_page_color" => {
                prefs.never_change_page_color = value == "1";
            }
            "ribbon_display" => {
                if let Some(mode) = RibbonDisplay::from_key(value) {
                    prefs.ribbon_display = mode;
                }
            }
            "ruler_default" => prefs.ruler_default = value == "1",
            "autosave" => prefs.autosave = value != "0",
            "hidden_tab" => {
                if HIDEABLE_RIBBON_TABS.contains(&value) && !prefs.hidden_tabs.iter().any(|entry| entry == value) {
                    prefs.hidden_tabs.push(value.to_owned());
                }
            }
            "qat" => {
                saw_qat = true;
                if let Some(id) = command_from_key(value)
                    && command_actionable(id)
                    && !prefs.qat.contains(&id)
                    && prefs.qat.len() < MAX_QAT
                {
                    prefs.qat.push(id);
                }
            }
            _ => {}
        }
    }
    if !saw_qat {
        prefs.qat = UiPreferences::default().qat;
    }
    prefs
}

pub(crate) fn save_preferences(state_root: &Path, prefs: &UiPreferences) -> Result<(), String> {
    let identity = prefs.identity.normalized().map_err(str::to_owned)?;
    let mut text = String::new();
    text.push_str(&format!("profile_name={}\nprofile_initials={}\n", identity.name, identity.initials));
    text.push_str(&format!("language={}\n", prefs.language.as_deref().filter(|lang| matches!(*lang, "en" | "vi")).unwrap_or("system")));
    let theme_value = prefs.theme.as_deref().and_then(theme::canonical_theme_preference).flatten().unwrap_or("system");
    text.push_str(&format!("theme={theme_value}\n"));
    text.push_str(&format!("never_change_page_color={}\n", if prefs.never_change_page_color { 1 } else { 0 }));
    text.push_str(&format!("ribbon_display={}\n", prefs.ribbon_display.key()));
    text.push_str(&format!("ruler_default={}\n", if prefs.ruler_default { 1 } else { 0 }));
    text.push_str(&format!("autosave={}\n", if prefs.autosave { 1 } else { 0 }));
    for tab in HIDEABLE_RIBBON_TABS {
        if prefs.hidden_tabs.iter().any(|entry| entry == tab) {
            text.push_str(&format!("hidden_tab={tab}\n"));
        }
    }
    let mut wrote_qat = false;
    for command in prefs.qat.iter().take(MAX_QAT) {
        if command_actionable(*command) {
            text.push_str(&format!("qat={}\n", command_key(*command)));
            wrote_qat = true;
        }
    }
    if !wrote_qat {
        // Explicit empty marker distinguishes an intentionally empty QAT from an old file without QAT.
        text.push_str("qat=\n");
    }
    write_private(state_root, "preferences.txt", &text).map_err(|error| error.to_string())
}

fn valid_absolute_path(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return false;
    };
    if !path.is_absolute() || text.is_empty() || path.as_os_str().len() > MAX_PATH_BYTES {
        return false;
    }
    if text.contains(['\n', '\r', '\0']) {
        return false;
    }
    !path.components().any(|component| matches!(component, Component::CurDir | Component::ParentDir))
}

fn load_paths(state_root: &Path, file: &str, max: usize) -> Vec<PathBuf> {
    let Some(text) = read_private(state_root, file).ok().flatten() else { return Vec::new() };
    let mut paths: Vec<PathBuf> = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let path = PathBuf::from(line);
        if valid_absolute_path(&path) && !paths.contains(&path) && paths.len() < max {
            paths.push(path);
        }
    }
    paths
}

fn save_paths(state_root: &Path, file: &str, paths: &[PathBuf]) -> Result<(), String> {
    let mut text = String::new();
    for path in paths.iter().filter(|path| valid_absolute_path(path)).take(MAX_RECENT) {
        let Some(line) = path.to_str() else { continue };
        if text.len() + line.len() + 1 > MAX_STATE_FILE_BYTES as usize {
            break;
        }
        text.push_str(line);
        text.push('\n');
    }
    write_private(state_root, file, &text).map_err(|error| error.to_string())
}

pub(crate) fn load_recent(state_root: &Path) -> Vec<PathBuf> {
    load_paths(state_root, "recent.txt", MAX_RECENT)
}

pub(crate) fn save_recent(state_root: &Path, paths: &[PathBuf]) -> Result<(), String> {
    save_paths(state_root, "recent.txt", paths)
}

pub(crate) fn load_pinned(state_root: &Path) -> Vec<PathBuf> {
    load_paths(state_root, "pinned.txt", MAX_PINNED)
}

pub(crate) fn save_pinned(state_root: &Path, paths: &[PathBuf]) -> Result<(), String> {
    save_paths(state_root, "pinned.txt", paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_state(name: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos());
        let dir = std::env::temp_dir().join(format!("pho-docs-ui-state-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("{error}"));
        dir
    }

    #[test]
    fn local_identity_roundtrip_validation_and_legacy_defaults() {
        let root = temp_state("identity");
        let mut prefs = UiPreferences::default();
        assert_eq!(prefs.identity.display_initials(), "PD");
        prefs.identity = LocalDisplayIdentity { name: "  Mây = Mẫu  ".into(), initials: "DEMO".into() };
        save_preferences(&root, &prefs).unwrap_or_else(|e| panic!("{e}"));
        let saved = root.join("pho-docs/ui/preferences.txt");
        let exact = fs::read(&saved).unwrap_or_default();
        let loaded = load_preferences(&root);
        assert_eq!(loaded.identity.name, "Mây = Mẫu");
        assert_eq!(loaded.identity.initials, "DEMO");
        let debug = format!("{:?}", loaded.identity);
        assert!(!debug.contains("Mây") && !debug.contains("DEMO"));
        for invalid in [
            LocalDisplayIdentity { name: "x\nprofile_initials=bad".into(), initials: "PD".into() },
            LocalDisplayIdentity { name: "x\u{202E}".into(), initials: "PD".into() },
            LocalDisplayIdentity { name: "a".repeat(65), initials: "PD".into() },
            LocalDisplayIdentity { name: "😀".repeat(33), initials: "PD".into() },
            LocalDisplayIdentity { name: "ok".into(), initials: "ABCDE".into() },
        ] {
            prefs.identity = invalid;
            assert!(save_preferences(&root, &prefs).is_err());
            assert_eq!(fs::read(&saved).unwrap_or_default(), exact);
        }
        fs::write(&saved, "theme=white\nprofile_name=bad\u{202E}\nprofile_initials=ABCDE\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(load_preferences(&root).identity, LocalDisplayIdentity::default());
        fs::write(&saved, "theme=white\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(load_preferences(&root).identity, LocalDisplayIdentity::default());
        fs::remove_dir_all(root).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn preferences_roundtrip_private_permissions_and_validation() {
        let state = temp_state("prefs");
        let prefs = UiPreferences {
            language: Some("vi".into()),
            identity: LocalDisplayIdentity::default(),
            theme: Some("black".into()),
            never_change_page_color: true,
            ribbon_display: RibbonDisplay::TabsOnly,
            ruler_default: true,
            autosave: false,
            hidden_tabs: vec!["Review".into()],
            qat: vec![CommandId::Bold, CommandId::Save],
        };
        save_preferences(&state, &prefs).unwrap_or_else(|error| panic!("save: {error}"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(state.join("pho-docs/ui")).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o700);
            assert_eq!(fs::metadata(state.join("pho-docs/ui/preferences.txt")).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(load_preferences(&state), prefs);

        // Explicitly empty QAT survives restart (sentinel line), not reloaded as default.
        let empty_qat = UiPreferences {
            language: None,
            identity: LocalDisplayIdentity::default(),
            theme: None,
            never_change_page_color: false,
            ribbon_display: RibbonDisplay::Always,
            ruler_default: false,
            autosave: true,
            hidden_tabs: Vec::new(),
            qat: Vec::new(),
        };
        save_preferences(&state, &empty_qat).unwrap_or_else(|error| panic!("save empty qat: {error}"));
        assert!(fs::read_to_string(state.join("pho-docs/ui/preferences.txt")).unwrap_or_default().contains("qat=\n"));
        assert_eq!(load_preferences(&state), empty_qat);
        assert!(load_preferences(&state).autosave, "legacy files without autosave keep local autosave enabled");
        // Invalid/non-actionable entries are ignored and QAT is bounded.
        fs::write(
            state.join("pho-docs/ui/preferences.txt"),
            "language=xx\ntheme=neon\nnever_change_page_color=1\nribbon_display=bogus\nruler_default=1\nqat=Save\nqat=FontFamily\nqat=Unknown\nqat=Save\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let parsed = load_preferences(&state);
        assert_eq!(parsed.language, None);
        assert_eq!(parsed.theme, None);
        assert!(parsed.never_change_page_color);
        assert_eq!(parsed.ribbon_display, RibbonDisplay::Always);
        assert!(parsed.ruler_default);
        assert_eq!(parsed.qat, vec![CommandId::Save]);
        fs::write(state.join("pho-docs/ui/preferences.txt"), "theme=light\nnever_change_page_color=0\nribbon_display=auto-hide\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let legacy = load_preferences(&state);
        assert_eq!(legacy.theme.as_deref(), Some("white"));
        assert_eq!(legacy.ribbon_display, RibbonDisplay::AutoHide);
        assert!(!legacy.never_change_page_color);
        fs::write(state.join("pho-docs/ui/preferences.txt"), "theme=dark\n").unwrap_or_else(|e| panic!("{e}"));
        let old_missing_key = load_preferences(&state);
        assert_eq!(old_missing_key.theme.as_deref(), Some("black"));
        assert!(old_missing_key.never_change_page_color, "old preference files keep white paper default");
        let mut added = UiPreferences::default();
        assert!(!added.add_qat(CommandId::FontFamily), "combo/list commands cannot be QAT actions");
        assert!(added.add_qat(CommandId::Italic));

        // Oversized state file is ignored, and a symlink is never followed.
        fs::write(state.join("pho-docs/ui/preferences.txt"), "a".repeat(MAX_STATE_FILE_BYTES as usize + 1)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(load_preferences(&state), UiPreferences::default());
        let target = state.join("outside.txt");
        fs::write(&target, "language=vi\nqat=Save\n").unwrap_or_else(|e| panic!("{e}"));
        let link = state.join("pho-docs/ui/preferences.txt");
        fs::remove_file(&link).unwrap_or_else(|e| panic!("{e}"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(load_preferences(&state), UiPreferences::default());
        // Atomic write replaces the symlink entry, not its target.
        save_preferences(&state, &prefs).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(fs::read_to_string(&target).unwrap_or_default(), "language=vi\nqat=Save\n");
        assert_eq!(load_preferences(&state), prefs);
        // Symlinked UI base/state ancestor is rejected, never followed or overwritten.
        let other = temp_state("prefs-parent");
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            fs::remove_dir_all(state.join("pho-docs")).unwrap_or_else(|e| panic!("{e}"));
            symlink(&other, state.join("pho-docs")).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(load_preferences(&state), UiPreferences::default());
            assert!(save_preferences(&state, &prefs).is_err());
            assert!(!other.join("ui").exists());
        }
        let _ = fs::remove_dir_all(state);
        let _ = fs::remove_dir_all(other);
    }

    #[test]
    fn options_pages_are_truthful_about_supported_first_set() {
        let enabled: Vec<_> = OptionsPage::ALL.iter().copied().filter(|page| page.disabled_reason().is_none()).collect();
        assert_eq!(
            enabled,
            vec![
                OptionsPage::General,
                OptionsPage::Display,
                OptionsPage::Proofing,
                OptionsPage::Save,
                OptionsPage::Language,
                OptionsPage::CustomizeRibbon,
                OptionsPage::Keyboard,
                OptionsPage::TrustCenter
            ]
        );
        for page in [OptionsPage::Accessibility, OptionsPage::Advanced, OptionsPage::AddIns] {
            assert!(page.disabled_reason().is_some_and(|reason| !reason.is_empty()), "{page:?}");
        }
    }

    #[test]
    fn recent_and_pinned_lists_filter_invalid_paths_and_are_bounded() {
        let state = temp_state("paths");
        let valid_a = state.join("a.odt");
        let valid_b = state.join("b.odt");
        fs::create_dir_all(state.join("pho-docs/ui")).unwrap_or_else(|error| panic!("{error}"));
        fs::write(
            state.join("pho-docs/ui/pinned.txt"),
            format!("{}\nrelative.odt\n{}\n{}\n{}\n", valid_a.display(), valid_b.display(), valid_a.display(), valid_b.display()),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let pinned = load_pinned(&state);
        assert_eq!(pinned, vec![valid_a.clone(), valid_b.clone()]);
        let many: Vec<PathBuf> = (0..30).map(|index| state.join(format!("doc-{index}.odt"))).collect();
        save_recent(&state, &many).unwrap_or_else(|error| panic!("{error}"));
        let loaded = load_recent(&state);
        assert_eq!(loaded.len(), MAX_RECENT);
        assert_eq!(loaded.first(), Some(&many[0]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(state.join("pho-docs/ui/recent.txt")).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o600);
        }
        save_pinned(&state, &pinned).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(load_pinned(&state), pinned);
        // Whitespace at path edges is preserved; record control characters are rejected.
        let spaced = state.join("trailing space .odt");
        let newline_path = PathBuf::from(format!("{}/bad\nname.odt", state.display()));
        save_recent(&state, &[spaced.clone(), newline_path]).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(load_recent(&state), vec![spaced]);
        // A long list stays inside the state file budget instead of failing every save.
        let long: Vec<PathBuf> = (0..10).map(|index| state.join(format!("{}-{index}.odt", "x".repeat(3000)))).collect();
        save_recent(&state, &long).unwrap_or_else(|error| panic!("long list: {error}"));
        let loaded = load_recent(&state);
        assert!(!loaded.is_empty() && loaded.len() < long.len());
        assert!(fs::metadata(state.join("pho-docs/ui/recent.txt")).unwrap_or_else(|e| panic!("{e}")).len() <= MAX_STATE_FILE_BYTES);
        let _ = fs::remove_dir_all(state);
    }
}
