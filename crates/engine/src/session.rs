//! Session lifecycle, bridge relay, safe open/save and recovery integration.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use pho_docs_core::{BridgeInfo, CoreConfig, CoreError, Supervisor};
use pho_docs_protocol::{BridgeEvent, BridgeRequest, BridgeResponse, Frame, FrameKind, ProtocolError, validate_tile_size};

use crate::commands::{Command, CommandResult};
use crate::fs_safe::{
    Baseline, DirectorySync, baseline_for_path, copy_and_hash, create_private_file, create_temp_file, open_nofollow, publish_file,
    read_small_regular, sync_file, sync_parent_dir, verify_baseline,
};
use crate::recovery::{CrashBreaker, RecoveryError, RecoveryLimits, RecoveryStore};

/// A temporary PDF with a checked completion envelope and verified publication identity
/// in the existing private engine state
/// directory. Keep the exact publisher's descriptor alive, rather than
/// adopting metadata from whichever file later occupies the path.
#[derive(Debug)]
pub struct OwnedPrintPreview {
    path: PathBuf,
    parent_identity: crate::FileIdentity,
    baseline: Baseline,
    retained: fs::File,
}

impl OwnedPrintPreview {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The actual current file size, only while the managed parent and the
    /// exact still-open, verified regular file are unchanged.
    pub fn current_bytes(&self) -> Option<u64> {
        let parent = preview_parent_identity(self.path.parent()?).ok()?;
        if !same_preview_parent(&parent, &self.parent_identity) {
            return None;
        }
        let metadata = fs::symlink_metadata(&self.path).ok()?;
        let retained = self.retained.metadata().ok()?;
        let expected = &self.baseline.identity;
        (metadata.is_file()
            && retained.is_file()
            && crate::fs_safe::file_identity(&metadata) == *expected
            && crate::fs_safe::file_identity(&retained) == *expected)
            .then_some(expected.len)
    }

    /// Recheck exact bytes as well as identity before a copy-path or cleanup.
    /// Never adopt a changed, missing or replaced name as an owned preview.
    pub fn is_current(&self) -> bool {
        self.current_bytes().is_some()
            && verify_baseline(&self.path, &self.baseline, self.baseline.identity.len).unwrap_or(false)
            && self.current_bytes().is_some()
    }

    pub fn cleanup(self) {
        // The path is engine-generated in a checked 0700 directory; no caller
        // path or recursive cleanup. Same-user concurrent namespace changes
        // between the last check and unlink are not an atomic OS guarantee.
        if self.is_current() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn preview_parent_identity(path: &Path) -> Result<crate::FileIdentity, EngineError> {
    let metadata = fs::symlink_metadata(path)?;
    let identity = crate::fs_safe::file_identity(&metadata);
    if !metadata.is_dir() || identity.mode & 0o777 != 0o700 {
        return Err(EngineError::UnsafePath("PDF preview parent is not a private directory".into()));
    }
    Ok(identity)
}

fn same_preview_parent(left: &crate::FileIdentity, right: &crate::FileIdentity) -> bool {
    // Directory timestamps legitimately change when another session publishes.
    left.dev == right.dev && left.ino == right.ino && left.mode == right.mode
}

pub const DEFAULT_MAX_DOCUMENT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

/// Resolves a state root to an absolute path without `.`/`..` components. Relative config/env
/// values resolve against the current directory; parent traversal is rejected for safety.
pub fn resolve_state_root(path: &Path) -> Result<PathBuf, EngineError> {
    use std::path::Component;
    if path.as_os_str().is_empty() {
        return Err(EngineError::UnsafePath("state root is empty".into()));
    }
    let joined = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) };
    let mut clean = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => return Err(EngineError::UnsafePath("state root contains ./..".into())),
            other => clean.push(other.as_os_str()),
        }
    }
    Ok(clean)
}

fn protected_state_dir(path: &Path, state_root: &Path) -> bool {
    ["pho-docs", "pho-docs-new"].iter().any(|name| path.starts_with(state_root.join(name)))
}

/// Lexical + canonical-parent check so symlink aliases cannot target engine state directories.
fn is_protected_state_path(path: &Path, state_root: &Path) -> bool {
    if protected_state_dir(path, state_root) {
        return true;
    }
    let (Ok(parent), Ok(state)) = (fs::canonicalize(path.parent().unwrap_or(path)), fs::canonicalize(state_root)) else {
        return false;
    };
    ["pho-docs", "pho-docs-new"].iter().any(|name| parent.starts_with(state.join(name)))
}

/// Receipt for the exact private file produced by one successful create-new
/// operation. Never infer ownership from whichever inode later has this name.
#[derive(Debug)]
pub struct OwnedUntitledSeed {
    state_root: PathBuf,
    path: PathBuf,
    baseline: Baseline,
}

impl OwnedUntitledSeed {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A fresh New may not adopt a changed seed or a newly arrived recovery.
    pub fn is_current(&self) -> bool {
        seed_cleanup_authorized(&self.state_root, &self.path, &self.baseline)
    }

    pub fn cleanup(&self) {
        if self.is_current() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Minimal RTF seed for **New blank document**. It is written into a private state directory
/// (`<state>/pho-docs-new/Untitled-N.rtf`, create-new 0600) so the engine can open/copy it like
/// any user document; the UI treats it as untitled and requires Save As before publishing.
pub fn create_blank_document(state_root: &Path, serial: u64) -> Result<PathBuf, EngineError> {
    create_owned_blank_document(state_root, serial).map(|seed| seed.path)
}

pub fn create_owned_blank_document(state_root: &Path, serial: u64) -> Result<OwnedUntitledSeed, EngineError> {
    create_seed_document(state_root, serial, b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 }")
}

/// Original local template seeds (no external/Microsoft template assets).
pub fn create_template_document(state_root: &Path, serial: u64, template: &str) -> Result<PathBuf, EngineError> {
    create_owned_template_document(state_root, serial, template).map(|seed| seed.path)
}

pub fn create_owned_template_document(state_root: &Path, serial: u64, template: &str) -> Result<OwnedUntitledSeed, EngineError> {
    let seed: &[u8] = match template {
        "welcome" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 {\\b Welcome to PHO Docs}\\par\\par This local guide introduces the Home ribbon, the Quick Access Toolbar and local-first editing.\\par Use Save As to choose where a new document lives; nothing is sent to a network.\\par}",
        "spaced" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24\\par\\par\\par }",
        "calendar" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 {\\b Calendar snapshot}\\par\\par Monday\\tab Planning and review\\par Tuesday\\tab Local editing and notes\\par Wednesday\\tab Export and archive\\par\\par Keep this page in the current local folder.\\par}",
        "contents" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 {\\b Table of contents}\\par\\par Introduction\\tab 1\\par Local editing flow\\tab 3\\par Layout and printing\\tab 7\\par Summary\\tab 9\\par}",
        "resume" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 {\\b Local Chronicle Resume}\\par Name and contact\\par\\par {\\b Profile}\\par Concise summary of experience and local projects.\\par\\par {\\b Experience}\\par Team projects and clear outcomes.\\par\\par {\\b Education}\\par Relevant coursework and training.\\par}",
        "cover" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 {\\b Local Chronicle Cover Letter}\\par Dear Hiring Team,\\par\\par I am writing to share my interest in this role and my local project experience.\\par I welcome the opportunity to discuss how my work can contribute to your team.\\par\\par Sincerely,\\par Local Author\\par}",
        "report" => b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 {\\b Local Project Report}\\par\\par {\\b Purpose}\\par Describe the goal and local scope in one paragraph.\\par\\par {\\b Findings}\\par Record observations and decisions from your notes.\\par\\par {\\b Next steps}\\par List the follow-up actions and owners.\\par}",
        _ => return Err(EngineError::InvalidDocument("unknown local template".into())),
    };
    create_seed_document(state_root, serial, seed)
}

fn create_seed_document(state_root: &Path, serial: u64, seed: &[u8]) -> Result<OwnedUntitledSeed, EngineError> {
    let state_root = resolve_state_root(state_root)?;
    match fs::symlink_metadata(&state_root) {
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err(EngineError::UnsafePath("state root is not a plain directory".into())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(&state_root).map_err(EngineError::Io)?;
        }
        Err(error) => return Err(EngineError::Io(error)),
    }
    let dir = state_root.join("pho-docs-new");
    ensure_private_dir(&dir)?;
    let path = dir.join(format!("Untitled-{serial}.rtf"));
    let recovery = RecoveryStore::new(&state_root, RecoveryLimits::default());
    if !recovery.draft_absence_verified(&RecoveryStore::key_for_path(&path))? {
        return Err(EngineError::Io(io::Error::new(io::ErrorKind::AlreadyExists, "untitled recovery identity is reserved")));
    }
    let mut file = create_private_file(&path)?;
    let write_result = (|| -> io::Result<()> {
        file.write_all(seed)?;
        sync_file(&file)?;
        sync_parent_dir(&dir)?;
        Ok(())
    })();
    // Use the held create-new descriptor and exact requested bytes; do not
    // adopt metadata from the path after creation. On interrupted writes only
    // a fully verified original seed can ever be removed.
    let baseline = verified_published_baseline(&path, &file, seed, seed.len() as u64);
    if let Err(error) = write_result {
        if let Ok(baseline) = baseline {
            OwnedUntitledSeed { state_root, path, baseline }.cleanup();
        }
        return Err(EngineError::Io(error));
    }
    let owned = OwnedUntitledSeed { state_root, path, baseline: baseline.map_err(|_| EngineError::SourceChanged)? };
    if !owned.is_current() {
        return Err(EngineError::SourceChanged);
    }
    Ok(owned)
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub state_root: PathBuf,
    pub bridge: PathBuf,
    pub lo_program: PathBuf,
    /// Explicit bundled A6 application-font-only Fontconfig file; `None` derives it from
    /// `lo_program` parent (`share/fonts/pho-fonts.conf`) and fails closed if missing.
    pub fontconfig: Option<PathBuf>,
    pub max_document_bytes: u64,
    pub bridge_timeout: Duration,
    pub recovery_limits: RecoveryLimits,
}

impl EngineConfig {
    pub fn new(state_root: impl Into<PathBuf>, bridge: impl Into<PathBuf>, lo_program: impl Into<PathBuf>) -> Self {
        Self {
            state_root: state_root.into(),
            bridge: bridge.into(),
            lo_program: lo_program.into(),
            fontconfig: None,
            max_document_bytes: DEFAULT_MAX_DOCUMENT_BYTES,
            bridge_timeout: Duration::from_secs(10),
            recovery_limits: RecoveryLimits::default(),
        }
    }

    /// Sets an explicit bundled application-font-only Fontconfig path.
    pub fn with_fontconfig(mut self, fontconfig: impl Into<PathBuf>) -> Self {
        self.fontconfig = Some(fontconfig.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentInfo {
    pub width_twips: i64,
    pub height_twips: i64,
    pub tile_mode: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileData {
    pub width: u32,
    pub height: u32,
    pub tile_mode: i32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct BridgeReply {
    pub response: BridgeResponse,
    pub tile: Option<TileData>,
    pub events: Vec<BridgeEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overwrite {
    path: PathBuf,
    baseline: Baseline,
}

#[derive(Debug)]
pub enum EngineError {
    Config(String),
    Io(io::Error),
    Protocol(ProtocolError),
    Core(CoreError),
    Bridge { code: String, message: String },
    UnsafePath(String),
    InvalidDocument(String),
    TooLarge(u64),
    SourceChanged,
    OverwriteRequired(Box<Overwrite>),
    InvalidReply(String),
    InvalidExportReceipt(&'static str),
    InvalidExportPackage(&'static str),
    ExportValidationLimit(&'static str),
    Recovery(RecoveryError),
    OrderedCommandCompletionUncertain,
    TextInputCompletionUncertain,
    ViewModeUnavailable,
    ViewModeUnconfirmed,
    DestinationBaselineUnverified,
    PublicationDurabilityUnconfirmed { path: PathBuf, cause: Option<io::Error> },
    DestinationRecoveryExists,
    RecoveryOwnershipUnverified,
    RecoverySourceStale,
    InvalidRecoveryPackage(&'static str),
    RecoveryValidationLimit(&'static str),
    InvalidRecoveryRestorePackage(&'static str),
    RecoveryRestoreValidationLimit(&'static str),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Config(message) => write!(f, "engine config error: {message}"),
            Self::Io(error) => write!(f, "engine io error: {error}"),
            Self::Protocol(error) => write!(f, "engine protocol error: {error}"),
            Self::Core(error) => write!(f, "engine core error: {error}"),
            Self::Bridge { code, message } => write!(f, "bridge error {code}: {message}"),
            Self::UnsafePath(message) => write!(f, "unsafe document path: {message}"),
            Self::InvalidDocument(message) => write!(f, "invalid document: {message}"),
            Self::TooLarge(size) => write!(f, "document exceeds size cap ({size} bytes)"),
            Self::OverwriteRequired(_) => write!(f, "destination exists; confirm replacement"),
            Self::SourceChanged => write!(f, "source file changed; overwrite refused"),
            Self::InvalidReply(message) => write!(f, "invalid bridge reply: {message}"),
            Self::InvalidExportReceipt(reason) => write!(f, "invalid export receipt: {reason}"),
            Self::InvalidExportPackage(reason) => write!(f, "invalid export package: {reason}"),
            Self::ExportValidationLimit(reason) => write!(f, "export validation limit: {reason}"),
            Self::Recovery(error) => write!(f, "recovery error: {error}"),
            Self::PublicationDurabilityUnconfirmed { cause, .. } => {
                f.write_str(
                    "destination publication completed, but directory durability could not be confirmed; reopen before further saving or recovery",
                )?;
                if let Some(error) = cause {
                    write!(f, ": {error}")?;
                }
                Ok(())
            }
            Self::OrderedCommandCompletionUncertain => {
                write!(f, "command completion is uncertain; close and reopen before further editing, saving or recovery")
            }
            Self::TextInputCompletionUncertain => {
                write!(f, "text input completion is uncertain; close and reopen before further editing, saving or recovery")
            }
            Self::ViewModeUnavailable => write!(f, "native view read-only capability is unavailable"),
            Self::ViewModeUnconfirmed => write!(f, "native view mode could not be confirmed; reassert the mode before editing"),
            Self::DestinationRecoveryExists => write!(f, "save as destination has a recovery draft; choose another file"),
            Self::RecoveryOwnershipUnverified => {
                write!(f, "destination recovery ownership could not be verified; reopen and resolve the recovery draft")
            }
            Self::RecoverySourceStale => write!(f, "private source cache is stale; reopen the saved document"),
            Self::InvalidRecoveryPackage(reason) => write!(f, "invalid recovery package: {reason}"),
            Self::RecoveryValidationLimit(reason) => write!(f, "recovery validation limit: {reason}"),
            Self::InvalidRecoveryRestorePackage(reason) => write!(f, "invalid recovery draft for restore: {reason}"),
            Self::RecoveryRestoreValidationLimit(reason) => write!(f, "recovery restore validation limit: {reason}"),
            Self::DestinationBaselineUnverified => write!(f, "saved destination could not be verified; reopen before further saving or recovery"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<io::Error> for EngineError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<ProtocolError> for EngineError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}
impl From<CoreError> for EngineError {
    fn from(error: CoreError) -> Self {
        Self::Core(error)
    }
}
impl From<RecoveryError> for EngineError {
    fn from(error: RecoveryError) -> Self {
        Self::Recovery(error)
    }
}

struct OpenCleanup {
    state_root: PathBuf,
    session_id: String,
    armed: bool,
}

impl Drop for OpenCleanup {
    fn drop(&mut self) {
        if self.armed {
            cleanup_session(&self.state_root, &self.session_id);
        }
    }
}

type PublishFn = fn(&Path, &Path, bool, Option<&fs::Metadata>) -> io::Result<DirectorySync>;

struct DestinationPublication {
    retained: fs::File,
    dir_sync: DirectorySync,
}

/// Native view state belongs to one successfully opened core generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeViewMode {
    Editable,
    ReadOnly,
    Unconfirmed,
}

pub struct Session {
    config: EngineConfig,
    session_id: String,
    destination: PathBuf,
    session_dir: PathBuf,
    source_name: String,
    baseline: Baseline,
    destination_baseline_verified: bool,
    publication_durability_unconfirmed: bool,
    ordered_command_completion_uncertain: bool,
    text_input_completion_uncertain: bool,
    native_view_mode: NativeViewMode,
    native_view_id: Option<i32>,
    native_view_generation_ready: bool,
    source_cache_current: bool,
    recovery_ownership_verified: bool,
    dirty: bool,
    autosave_enabled: bool,
    supervisor: Supervisor,
    bridge_info: BridgeInfo,
    document: DocumentInfo,
    recovery: RecoveryStore,
    recovery_key: String,
    crash_breaker: CrashBreaker,
    export_counter: u64,
    image_counter: u64,
}

impl Session {
    /// Opens the user file through one no-follow handle, copies it into a private session copy,
    /// records baseline identity+hash and starts one core process for this document (A4).
    pub fn open(mut config: EngineConfig, session_id: impl Into<String>, path: &Path) -> Result<Self, EngineError> {
        let session_id = session_id.into();
        validate_session_id(&session_id)?;
        normalize_config(&mut config)?;
        let destination = validate_user_path(path, &config.state_root)?;
        Self::open_resolved(config, session_id, destination)
    }

    /// Opens an engine-created New blank seed (internal untitled flow); user Save As/export/open
    /// paths remain blocked from `<state>/pho-docs-new`.
    pub fn open_seed(mut config: EngineConfig, session_id: impl Into<String>, seed: &Path) -> Result<Self, EngineError> {
        let session_id = session_id.into();
        validate_session_id(&session_id)?;
        normalize_config(&mut config)?;
        let destination = validate_seed_path(seed, &config.state_root)?;
        Self::open_resolved(config, session_id, destination)
    }

    /// Open only the exact freshly created seed, not a replacement or a key
    /// that became reserved while the core was opening. Explicit recovery
    /// continues to use the separate internal seed-open path.
    pub fn open_created_seed(config: EngineConfig, session_id: impl Into<String>, seed: &OwnedUntitledSeed) -> Result<Self, EngineError> {
        if resolve_state_root(&config.state_root)? != seed.state_root || !seed.is_current() {
            return Err(EngineError::SourceChanged);
        }
        let mut session = Self::open_seed(config, session_id, seed.path())?;
        if session.baseline() != &seed.baseline || !seed.is_current() {
            let _ = session.close();
            return Err(EngineError::SourceChanged);
        }
        Ok(session)
    }

    fn open_resolved(config: EngineConfig, session_id: String, destination: PathBuf) -> Result<Self, EngineError> {
        let extension = allowed_open_extension(&destination)?;
        let mut source = open_nofollow(&destination).map_err(|error| EngineError::UnsafePath(format!("{}: {error}", destination.display())))?;
        let metadata = source.metadata()?;
        if !metadata.is_file() {
            return Err(EngineError::UnsafePath("not a regular file".into()));
        }
        if metadata.len() > config.max_document_bytes {
            return Err(EngineError::TooLarge(metadata.len()));
        }
        let baseline_identity = crate::fs_safe::file_identity(&metadata);
        let session_dir = config.state_root.join("pho-docs").join("session").join(&session_id);
        ensure_private_dir(&config.state_root.join("pho-docs"))?;
        ensure_private_dir(&config.state_root.join("pho-docs").join("session"))?;
        ensure_private_dir(&session_dir)?;
        let mut cleanup_guard = OpenCleanup { state_root: config.state_root.clone(), session_id: session_id.clone(), armed: true };
        let source_name = format!("source.{extension}");
        let source_path = session_dir.join(&source_name);
        let mut copy = create_private_file(&source_path)?;
        let copy_result = copy_and_hash(&mut source, &mut copy, config.max_document_bytes);
        let (hash, copied) = match copy_result {
            Ok(value) => value,
            Err(error) => {
                let _ = fs::remove_file(&source_path);
                return Err(EngineError::Io(error));
            }
        };
        if let Err(error) = sync_file(&copy) {
            let _ = fs::remove_file(&source_path);
            return Err(EngineError::Io(error));
        }
        drop(copy);
        if copied != metadata.len() {
            let _ = fs::remove_file(&source_path);
            return Err(EngineError::SourceChanged);
        }
        let baseline = Baseline { identity: baseline_identity, hash };
        let mut core_config = CoreConfig::new(&config.bridge, &config.lo_program, &config.state_root, &session_id);
        if let Some(fontconfig) = &config.fontconfig {
            core_config.fontconfig = Some(fontconfig.clone());
        }
        core_config.timeout = config.bridge_timeout;
        let mut supervisor = Supervisor::new(core_config);
        let bridge_info = supervisor.ensure_running()?.clone();
        let recovery = RecoveryStore::new(&config.state_root, config.recovery_limits);
        let recovery_key = RecoveryStore::key_for_path(&destination);
        let mut session = Self {
            config,
            session_id,
            destination,
            session_dir,
            source_name,
            baseline,
            destination_baseline_verified: true,
            publication_durability_unconfirmed: false,
            ordered_command_completion_uncertain: false,
            text_input_completion_uncertain: false,
            native_view_mode: NativeViewMode::Unconfirmed,
            native_view_id: None,
            native_view_generation_ready: false,
            source_cache_current: true,
            recovery_ownership_verified: true,
            dirty: false,
            autosave_enabled: true,
            supervisor,
            bridge_info,
            document: DocumentInfo { width_twips: 0, height_twips: 0, tile_mode: 0 },
            recovery,
            recovery_key,
            crash_breaker: CrashBreaker::default(),
            export_counter: 0,
            image_counter: 0,
        };
        let reply = session.bridge_request(BridgeRequest::Open { name: session.source_name.clone() })?;
        match reply.response {
            BridgeResponse::DocumentOpened { width_twips, height_twips, tile_mode } => {
                session.document = DocumentInfo { width_twips, height_twips, tile_mode };
                session.confirm_opened_view_generation();
            }
            other => return Err(EngineError::InvalidReply(format!("unexpected open reply: {other:?}"))),
        }
        cleanup_guard.armed = false;
        Ok(session)
    }

    pub fn destination(&self) -> &Path {
        &self.destination
    }
    pub fn session_dir(&self) -> &Path {
        &self.session_dir
    }
    pub fn source_name(&self) -> &str {
        &self.source_name
    }
    /// The baseline is authoritative only while `destination_baseline_verified()` is true.
    pub fn baseline(&self) -> &Baseline {
        &self.baseline
    }
    pub fn destination_baseline_verified(&self) -> bool {
        self.destination_baseline_verified
    }
    pub fn publication_durability_unconfirmed(&self) -> bool {
        self.publication_durability_unconfirmed
    }
    pub fn ordered_command_completion_uncertain(&self) -> bool {
        self.ordered_command_completion_uncertain
    }
    pub fn text_input_completion_uncertain(&self) -> bool {
        self.text_input_completion_uncertain
    }
    fn require_known_command_completion(&self) -> Result<(), EngineError> {
        if self.ordered_command_completion_uncertain {
            Err(EngineError::OrderedCommandCompletionUncertain)
        } else if self.text_input_completion_uncertain {
            Err(EngineError::TextInputCompletionUncertain)
        } else {
            Ok(())
        }
    }
    fn require_publication_durability(&self) -> Result<(), EngineError> {
        if self.publication_durability_unconfirmed {
            Err(EngineError::PublicationDurabilityUnconfirmed { path: self.destination.clone(), cause: None })
        } else {
            Ok(())
        }
    }
    fn require_verified_destination(&self) -> Result<(), EngineError> {
        self.require_publication_durability()?;
        self.require_known_command_completion()?;
        if self.destination_baseline_verified { Ok(()) } else { Err(EngineError::DestinationBaselineUnverified) }
    }
    fn mark_publication_uncertain(&mut self, destination: &Path, cause: io::Error) -> EngineError {
        // The namespace operation returned success, but no durable write or
        // authoritative restart cache can be claimed. Do not touch drafts.
        if self.destination != destination {
            // Namespace publication is known but a distinct recovery history
            // has not been reconciled. Do not infer ownership on this path.
            self.recovery_ownership_verified = false;
        }
        self.destination = destination.to_owned();
        self.recovery_key = RecoveryStore::key_for_path(destination);
        self.source_cache_current = false;
        self.publication_durability_unconfirmed = true;
        self.destination_baseline_verified = false;
        self.dirty = true;
        EngineError::PublicationDurabilityUnconfirmed { path: destination.to_owned(), cause: Some(cause) }
    }
    pub fn source_cache_current(&self) -> bool {
        self.source_cache_current
    }
    pub fn recovery_ownership_verified(&self) -> bool {
        self.recovery_ownership_verified
    }
    fn require_owned_recovery(&self) -> Result<(), EngineError> {
        if self.recovery_ownership_verified { Ok(()) } else { Err(EngineError::RecoveryOwnershipUnverified) }
    }
    fn require_write_authority(&self) -> Result<(), EngineError> {
        self.require_verified_destination()?;
        self.require_owned_recovery()
    }
    fn require_recovery_authority(&self) -> Result<(), EngineError> {
        self.require_write_authority()?;
        if self.source_cache_current { Ok(()) } else { Err(EngineError::RecoverySourceStale) }
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }
    pub fn document_info(&self) -> &DocumentInfo {
        &self.document
    }
    pub fn bridge_info(&self) -> &BridgeInfo {
        &self.bridge_info
    }
    /// Release only the exact original private seed, and only if its original
    /// recovery key is positively absent. A named Save As may have changed
    /// this session's destination and recovery key, so do not use either here.
    pub fn cleanup_untitled_seed(&self, seed: &Path, original: &Baseline) {
        if seed_cleanup_authorized(&self.config.state_root, seed, original) {
            let _ = fs::remove_file(seed);
        }
    }

    pub fn recovery(&self) -> &RecoveryStore {
        &self.recovery
    }
    pub fn recovery_key(&self) -> &str {
        &self.recovery_key
    }
    pub fn recovery_draft_exists(&self) -> bool {
        self.recovery.draft_exists(&self.recovery_key)
    }
    pub fn autosave_enabled(&self) -> bool {
        self.autosave_enabled
    }
    pub fn set_autosave(&mut self, enabled: bool) {
        self.autosave_enabled = enabled;
    }
    pub fn crash_breaker(&self) -> CrashBreaker {
        self.crash_breaker
    }
    pub fn record_core_crash(&mut self) -> bool {
        self.retire_native_view_generation();
        self.crash_breaker.record_crash()
    }
    pub fn reset_crash_streak(&mut self) {
        self.crash_breaker.reset();
    }
    pub fn execute(&mut self, command: Command) -> Result<CommandResult, EngineError> {
        match command {
            Command::Save => Ok(CommandResult::Saved(self.save()?)),
            Command::SaveAs(path) => Ok(CommandResult::Saved(self.save_as(&path)?)),
            Command::ExportPdf(path) => Ok(CommandResult::Exported(self.export_pdf(&path)?)),
            Command::Autosave => Ok(CommandResult::DraftSaved(self.autosave()?)),
            Command::DiscardDraft => {
                self.discard_draft()?;
                Ok(CommandResult::DraftDiscarded)
            }
            Command::Close => {
                self.close()?;
                Ok(CommandResult::Closed)
            }
        }
    }

    fn bridge_request(&mut self, request: BridgeRequest) -> Result<BridgeReply, EngineError> {
        self.require_known_command_completion()?;
        if !self.native_view_generation_ready && !matches!(&request, BridgeRequest::Open { .. }) {
            return Err(EngineError::ViewModeUnconfirmed);
        }
        if self.native_view_mode == NativeViewMode::Unconfirmed
            && matches!(
                &request,
                BridgeRequest::Key { .. } | BridgeRequest::Mouse { .. } | BridgeRequest::ExtTextInput { .. } | BridgeRequest::Command { .. }
            )
        {
            return Err(EngineError::ViewModeUnconfirmed);
        }
        let ordered = match &request {
            BridgeRequest::Command { command, .. }
                if matches!(
                    command.as_str(),
                    ".uno:ExecuteSearch"
                        | ".uno:SelectAll"
                        | ".uno:Undo"
                        | ".uno:Redo"
                        | ".uno:CharBackColor"
                        | ".uno:AttributePageSize"
                        | ".uno:Orientation"
                        | ".uno:DefaultBullet"
                        | ".uno:InsertPagebreak"
                        | ".uno:InsertTable"
                        | ".uno:SpacePara1"
                        | ".uno:SpacePara115"
                        | ".uno:SpacePara15"
                        | ".uno:SpacePara2"
                        | ".uno:LeftPara"
                        | ".uno:CenterPara"
                        | ".uno:RightPara"
                        | ".uno:JustifyPara"
                        | ".uno:StyleApply"
                        | ".uno:ParaspaceIncrease"
                        | ".uno:ParaspaceDecrease"
                ) =>
            {
                Some(command.as_str())
            }
            _ => None,
        };
        let result = self.bridge_request_inner(&request);
        let transport_failure = matches!(&result, Err(EngineError::Core(_)) | Err(EngineError::Protocol(_)) | Err(EngineError::InvalidReply(_)));
        let receipt_failure = matches!(&result, Err(EngineError::Bridge { code, .. }) if code == "ordered_completion_timeout" || code == "ordered_completion_unavailable");
        // A complete reply can still belong to a different operation. The
        // ordered fence is authoritative only for exact command acceptance.
        let identity_failure = ordered.is_some_and(
            |expected| matches!(&result, Ok(reply) if !matches!(&reply.response, BridgeResponse::Accepted { operation } if operation == expected)),
        );
        if ordered.is_some() && (transport_failure || receipt_failure || identity_failure) {
            // The dispatch may have already affected the live document. Never
            // restart or publish from an older private cache/draft automatically.
            self.ordered_command_completion_uncertain = true;
            self.dirty = true;
            self.retire_native_view_generation();
            let _ = self.supervisor.kill();
            return Err(EngineError::OrderedCommandCompletionUncertain);
        }
        // Input and End are both posted before their acknowledgment. A
        // missing or foreign reply cannot certify that either did not mutate
        // the live document. Do not reopen older saved/recovery bytes.
        if matches!(&request, BridgeRequest::ExtTextInput { .. })
            && (transport_failure
                || matches!(&result, Ok(reply) if !matches!(&reply.response, BridgeResponse::Accepted { operation } if operation == "ext_text_input")))
        {
            self.text_input_completion_uncertain = true;
            self.dirty = true;
            self.retire_native_view_generation();
            let _ = self.supervisor.kill();
            return Err(EngineError::TextInputCompletionUncertain);
        }
        if transport_failure {
            self.retire_native_view_generation();
            let _ = self.supervisor.kill();
        }
        result
    }

    fn bridge_request_inner(&mut self, request: &BridgeRequest) -> Result<BridgeReply, EngineError> {
        let timeout = self.config.bridge_timeout;
        let deadline = Instant::now() + timeout;
        let session = self.supervisor.session_mut().ok_or(EngineError::InvalidReply("bridge session is not running".into()))?;
        session.send(&Frame::json(request)?)?;
        let mut events = Vec::new();
        let mut event_bytes = 0_usize;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .ok_or(EngineError::InvalidReply("bridge reply timed out".into()))?;
            let frame = session.recv_timeout(remaining)?.ok_or(EngineError::InvalidReply("bridge closed".into()))?;
            match frame.kind {
                FrameKind::State => {
                    if let Ok(event) = frame.decode_state::<BridgeEvent>() {
                        let size = match &event {
                            BridgeEvent::Callback { kind, payload } => kind.len().saturating_add(payload.len()),
                        };
                        if events.len() >= 64 || event_bytes.saturating_add(size) > 1024 * 1024 {
                            return Err(EngineError::InvalidReply("bridge emitted too many/large events".into()));
                        }
                        event_bytes = event_bytes.saturating_add(size);
                        events.push(event);
                        continue;
                    }
                    return Err(EngineError::InvalidReply("malformed bridge event".into()));
                }
                FrameKind::Json => {
                    let response: BridgeResponse = frame.decode_json()?;
                    if let BridgeResponse::Error { code, message } = response {
                        return Err(EngineError::Bridge { code, message });
                    }
                    if let BridgeResponse::Tile { width, height, tile_mode, byte_len } = response {
                        let expected = validate_tile_size(width, height).map_err(|error| EngineError::InvalidReply(error.to_string()))?;
                        if byte_len as usize != expected || byte_len as usize != width as usize * height as usize * 4 {
                            return Err(EngineError::InvalidReply("tile dimensions/byte_len mismatch".into()));
                        }
                        let remaining = deadline
                            .checked_duration_since(Instant::now())
                            .filter(|left| !left.is_zero())
                            .ok_or(EngineError::InvalidReply("tile reply timed out".into()))?;
                        let bytes_frame = session.recv_timeout(remaining)?.ok_or(EngineError::InvalidReply("missing tile bytes".into()))?;
                        if bytes_frame.kind != FrameKind::Bytes || bytes_frame.payload.len() != expected {
                            return Err(EngineError::InvalidReply("tile bytes frame mismatch".into()));
                        }
                        return Ok(BridgeReply {
                            response: BridgeResponse::Tile { width, height, tile_mode, byte_len },
                            tile: Some(TileData { width, height, tile_mode, pixels: bytes_frame.payload }),
                            events,
                        });
                    }
                    return Ok(BridgeReply { response, tile: None, events });
                }
                FrameKind::Bytes => return Err(EngineError::InvalidReply("unexpected bytes frame".into())),
            }
        }
    }

    pub fn native_view_mode(&self) -> NativeViewMode {
        self.native_view_mode
    }

    pub fn native_view_generation_ready(&self) -> bool {
        self.native_view_generation_ready
    }

    fn retire_native_view_generation(&mut self) {
        self.native_view_mode = NativeViewMode::Unconfirmed;
        self.native_view_id = None;
        self.native_view_generation_ready = false;
    }

    fn confirm_opened_view_generation(&mut self) {
        self.native_view_mode = NativeViewMode::Editable;
        self.native_view_id = None;
        self.native_view_generation_ready = true;
    }

    /// Change only the native view, not document contents or save authority.
    /// A complete but foreign receipt cannot certify the native mode; keep
    /// the live core and fence input until an explicit checked reassertion.
    pub fn set_view_read_only(&mut self, enabled: bool) -> Result<BridgeReply, EngineError> {
        let result = self.bridge_request(BridgeRequest::SetViewReadOnly { enabled });
        match result {
            Ok(reply) => {
                if let BridgeResponse::ViewReadOnlySet { enabled: actual, view_id } = &reply.response
                    && *actual == enabled
                    && *view_id >= 0
                    && self.native_view_id.is_none_or(|previous| previous == *view_id)
                {
                    self.native_view_id = Some(*view_id);
                    self.native_view_mode = if enabled { NativeViewMode::ReadOnly } else { NativeViewMode::Editable };
                    Ok(reply)
                } else {
                    self.native_view_mode = NativeViewMode::Unconfirmed;
                    Err(EngineError::ViewModeUnconfirmed)
                }
            }
            Err(EngineError::Bridge { code, .. })
                if matches!(code.as_str(), "view_mode_bad_request" | "view_mode_unavailable" | "unknown_request") =>
            {
                Err(EngineError::ViewModeUnavailable)
            }
            Err(EngineError::Bridge { .. }) => {
                self.native_view_mode = NativeViewMode::Unconfirmed;
                Err(EngineError::ViewModeUnconfirmed)
            }
            Err(error) => Err(error),
        }
    }

    /// Relays only tile/state/geometry/input/command requests; lifecycle and Save/Open stay engine-owned.
    pub fn forward(&mut self, request: BridgeRequest) -> Result<BridgeReply, EngineError> {
        match &request {
            BridgeRequest::PaintTile { .. }
            | BridgeRequest::Key { .. }
            | BridgeRequest::Mouse { .. }
            | BridgeRequest::ExtTextInput { .. }
            | BridgeRequest::Command { .. }
            | BridgeRequest::State
            | BridgeRequest::PageGeometry => self.bridge_request(request),
            _ => Err(EngineError::InvalidReply("request is not relayable through forward".into())),
        }
    }

    fn next_export_name(&mut self, format: &str) -> String {
        let serial = self.export_counter;
        self.export_counter = self.export_counter.saturating_add(1);
        format!("pho-docs-export-{serial}.{format}")
    }

    /// Copies a local regular image into the private session directory for LOK insertion.
    /// Rejects relative/unsafe paths, symlinks/FIFOs/directories, unsupported or oversized
    /// images, and never reads outside the validated path or writes outside the session.
    pub fn import_image(&mut self, source: &Path) -> Result<PathBuf, EngineError> {
        let source = validate_user_path(source, &self.config.state_root)?;
        let ext = extension_of(&source)?;
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp") {
            return Err(EngineError::InvalidDocument("unsupported image extension".into()));
        }
        let mut input = open_nofollow(&source).map_err(|error| EngineError::UnsafePath(format!("{}: {error}", source.display())))?;
        let metadata = input.metadata()?;
        if !metadata.is_file() {
            return Err(EngineError::UnsafePath("image is not a regular file".into()));
        }
        if metadata.len() == 0 {
            return Err(EngineError::InvalidDocument("image is empty".into()));
        }
        if metadata.len() > MAX_IMAGE_BYTES {
            return Err(EngineError::TooLarge(metadata.len()));
        }
        let serial = self.image_counter;
        self.image_counter = self.image_counter.saturating_add(1);
        let destination = self.session_dir.join(format!("image-{serial}.{ext}"));
        let mut output = create_private_file(&destination)?;
        let copy_result = (|| -> io::Result<u64> {
            let mut total = 0_u64;
            let mut buffer = [0_u8; 8192];
            loop {
                let read = input.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                total = total.saturating_add(read as u64);
                if total > MAX_IMAGE_BYTES {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "image exceeds cap"));
                }
                output.write_all(&buffer[..read])?;
            }
            sync_file(&output)?;
            sync_parent_dir(&self.session_dir)?;
            Ok(total)
        })();
        let total = match copy_result {
            Ok(total) => total,
            Err(error) => {
                drop(output);
                let _ = fs::remove_file(&destination);
                return Err(if error.kind() == io::ErrorKind::InvalidData {
                    EngineError::TooLarge(MAX_IMAGE_BYTES + 1)
                } else {
                    EngineError::Io(error)
                });
            }
        };
        if total == 0 {
            drop(output);
            let _ = fs::remove_file(&destination);
            return Err(EngineError::InvalidDocument("image is empty".into()));
        }
        Ok(destination)
    }

    pub fn state_root(&self) -> &Path {
        &self.config.state_root
    }

    /// Returns the current visible text selection, truncation flag and the bridge events (state
    /// callbacks / geometry updates) that arrived with the State reply.
    pub fn selection_text_with_events(&mut self) -> Result<(String, bool, Vec<BridgeEvent>), EngineError> {
        let reply = self.bridge_request(BridgeRequest::State)?;
        match reply.response {
            BridgeResponse::State { selection, truncated } => Ok((selection, truncated, reply.events)),
            other => Err(EngineError::InvalidReply(format!("unexpected state reply: {other:?}"))),
        }
    }

    /// Compatibility helper when callers only need the selection text.
    pub fn selection_text(&mut self) -> Result<(String, bool), EngineError> {
        let (selection, truncated, _events) = self.selection_text_with_events()?;
        Ok((selection, truncated))
    }

    /// Replaces the session's source copy with freshly exported/saved bytes via a private temp file.
    fn store_session_source(&mut self, format: &str, bytes: &[u8]) -> Result<(), EngineError> {
        if !matches!(format, "odt" | "docx" | "rtf" | "txt") {
            return Err(EngineError::InvalidDocument("unsupported session source format".into()));
        }
        let (temp_path, mut temp) = create_temp_file(&self.session_dir, "source")?;
        let result = (|| -> io::Result<()> {
            temp.write_all(bytes)?;
            sync_file(&temp)?;
            drop(temp);
            let target = self.session_dir.join(format!("source.{format}"));
            fs::rename(&temp_path, &target)?;
            sync_parent_dir(&self.session_dir)?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&temp_path);
            return Err(EngineError::Io(error));
        }
        let old_name = std::mem::replace(&mut self.source_name, format!("source.{format}"));
        if old_name != self.source_name {
            let _ = fs::remove_file(self.session_dir.join(old_name));
        }
        Ok(())
    }

    fn load_draft_source(&mut self, max_bytes: u64) -> Result<bool, EngineError> {
        let key = self.recovery_key.clone();
        let Some(bytes) = self.recovery.read_draft(&key, max_bytes)? else { return Ok(false) };
        // Historical or externally changed drafts did not necessarily pass
        // today's export validation. Refuse before replacing the private
        // source cache or stopping/reopening a live core.
        crate::odt_validation::validate(&bytes, self.config.recovery_limits.per_draft, max_bytes).map_err(|error| match error {
            EngineError::InvalidRecoveryPackage(reason) => EngineError::InvalidRecoveryRestorePackage(reason),
            EngineError::RecoveryValidationLimit(reason) => EngineError::RecoveryRestoreValidationLimit(reason),
            other => other,
        })?;
        self.store_session_source("odt", &bytes)?;
        Ok(true)
    }

    fn restart_core_process(&mut self) -> Result<(), EngineError> {
        self.retire_native_view_generation();
        let _ = self.supervisor.stop();
        let mut core_config = CoreConfig::new(&self.config.bridge, &self.config.lo_program, &self.config.state_root, &self.session_id);
        if let Some(fontconfig) = &self.config.fontconfig {
            core_config.fontconfig = Some(fontconfig.clone());
        }
        core_config.timeout = self.config.bridge_timeout;
        let mut supervisor = Supervisor::new(core_config);
        let bridge_info = supervisor.ensure_running()?.clone();
        self.supervisor = supervisor;
        self.bridge_info = bridge_info;
        self.document = DocumentInfo { width_twips: 0, height_twips: 0, tile_mode: 0 };
        let source_name = self.source_name.clone();
        let reply = self.bridge_request(BridgeRequest::Open { name: source_name })?;
        match reply.response {
            BridgeResponse::DocumentOpened { width_twips, height_twips, tile_mode } => {
                self.document = DocumentInfo { width_twips, height_twips, tile_mode };
                self.confirm_opened_view_generation();
                Ok(())
            }
            other => Err(EngineError::InvalidReply(format!("unexpected open reply after restart: {other:?}"))),
        }
    }

    /// Restarts a stopped core; when dirty, restores the recovery draft first if one exists.
    /// Returns whether a draft was loaded.
    pub fn restart_core(&mut self) -> Result<bool, EngineError> {
        self.require_recovery_authority()?;
        let recovered = if self.dirty && self.recovery_draft_exists() { self.load_draft_source(self.config.max_document_bytes)? } else { false };
        self.restart_core_process()?;
        self.dirty = recovered;
        Ok(recovered)
    }

    /// Explicitly loads the recovery draft as the session source and restarts the core.
    /// Returns false when no draft exists; the draft stays on disk until save/discard.
    pub fn restore_draft(&mut self) -> Result<bool, EngineError> {
        self.require_recovery_authority()?;
        if !self.load_draft_source(self.config.max_document_bytes)? {
            return Ok(false);
        }
        self.restart_core_process()?;
        self.dirty = true;
        Ok(true)
    }

    fn bridge_export(&mut self, format: &str) -> Result<Vec<u8>, EngineError> {
        self.require_known_command_completion()?;
        let name = self.next_export_name(format);
        let path = self.session_dir.join(&name);
        // A generated name is not authority to unlink an existing occupant.
        // The bridge independently rejects a collision at publication time.
        match fs::symlink_metadata(&path) {
            Ok(_) => return Err(EngineError::Bridge { code: "file_exists".into(), message: "generated session export path already exists".into() }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(EngineError::Io(error)),
        }
        let reply = self.bridge_request(BridgeRequest::Save { name: name.clone(), format: format.to_string() })?;
        let BridgeResponse::Saved { name: saved_name, format: saved_format, bytes: saved_bytes } = reply.response else {
            // The well-formed reply has already been drained. It does not
            // authorize publication, but is not a transport failure either.
            return Err(EngineError::InvalidExportReceipt("unexpected export response type"));
        };
        // A well-formed response for another request is not publication
        // authority. Never open or unlink a path supplied by the receipt.
        // Semantic verification failure is not a transport failure: keep
        // the live session/unsaved work and allow an explicit fresh retry.
        if saved_name != name {
            return Err(EngineError::InvalidExportReceipt("generated name does not match request"));
        }
        if saved_format != format {
            return Err(EngineError::InvalidExportReceipt("generated format does not match request"));
        }
        if saved_bytes > self.config.max_document_bytes {
            return Err(EngineError::InvalidExportReceipt("reported byte count exceeds document size cap"));
        }
        let bytes = read_small_regular(&path, self.config.max_document_bytes)?;
        if u64::try_from(bytes.len()).ok() != Some(saved_bytes) {
            return Err(EngineError::InvalidExportReceipt("reported byte count does not match generated file"));
        }
        // Only an exact receipt and successful bounded regular-file read
        // authorize cleanup of the requested managed path. Retain uncertain
        // private staged entries until normal session teardown, never unlink
        // a late occupant or follow an unsafe path after a failed check.
        let _ = fs::remove_file(&path);
        Ok(bytes)
    }

    fn derive_format(&self) -> Result<&'static str, EngineError> {
        match extension_of(&self.destination)?.as_str() {
            "odt" => Ok("odt"),
            "docx" => Ok("docx"),
            "rtf" => Ok("rtf"),
            "txt" => Ok("txt"),
            _ => Err(EngineError::InvalidDocument("unsupported save format".into())),
        }
    }

    fn validate_export_bytes(&self, format: &str, bytes: &[u8]) -> Result<(), EngineError> {
        if format == "odt" {
            let cap = self.config.max_document_bytes;
            crate::odt_validation::validate(bytes, cap, cap).map_err(|error| match error {
                EngineError::InvalidRecoveryPackage(reason) => EngineError::InvalidExportPackage(reason),
                EngineError::RecoveryValidationLimit(reason) => EngineError::ExportValidationLimit(reason),
                other => other,
            })?;
        }
        if format == "docx" {
            crate::docx_package_validation::validate(bytes, self.config.max_document_bytes).map_err(|error| match error {
                crate::validation_error::ValidationError::Invalid(reason) => EngineError::InvalidExportPackage(reason),
                crate::validation_error::ValidationError::Limit(reason) => EngineError::ExportValidationLimit(reason),
            })?;
        }
        if format == "rtf" {
            crate::rtf_validation::validate(bytes, self.config.max_document_bytes).map_err(|error| match error {
                crate::validation_error::ValidationError::Invalid(reason) => EngineError::InvalidExportPackage(reason),
                crate::validation_error::ValidationError::Limit(reason) => EngineError::ExportValidationLimit(reason),
            })?;
        }
        if format == "txt" && std::str::from_utf8(bytes).is_err() {
            return Err(EngineError::InvalidDocument("TXT export is not valid UTF-8".into()));
        }
        if format == "pdf" {
            crate::pdf_validation::validate(bytes, self.config.max_document_bytes).map_err(|error| match error {
                crate::validation_error::ValidationError::Invalid(reason) => EngineError::InvalidExportPackage(reason),
                crate::validation_error::ValidationError::Limit(reason) => EngineError::ExportValidationLimit(reason),
            })?;
        }
        Ok(())
    }

    pub fn save(&mut self) -> Result<PathBuf, EngineError> {
        self.save_with_publisher(publish_file)
    }

    fn save_with_publisher(&mut self, publisher: PublishFn) -> Result<PathBuf, EngineError> {
        self.require_write_authority()?;
        if is_protected_state_path(&self.destination, &self.config.state_root) {
            return Err(EngineError::UnsafePath("refusing to overwrite an engine state or new-document seed".into()));
        }
        let format = self.derive_format()?;
        let bytes = self.bridge_export(format)?;
        self.validate_export_bytes(format, &bytes)?;
        let destination = self.destination.clone();
        if !verify_baseline(&destination, &self.baseline, self.config.max_document_bytes)? {
            return Err(EngineError::SourceChanged);
        }
        let published = self.write_destination(&destination, &bytes, Some(&self.baseline), None, publisher)?;
        if let DirectorySync::Unconfirmed(cause) = published.dir_sync {
            // The exact file descriptor remains alive while recording the
            // uncertain publication; no baseline is adopted on this path.
            return Err(self.mark_publication_uncertain(&destination, cause));
        }
        self.destination_baseline_verified = false;
        self.source_cache_current = false;
        match self.store_session_source(format, &bytes) {
            Ok(()) => self.source_cache_current = true,
            Err(error) => eprintln!("pho-docs: destination saved, session copy refresh failed: {error}"),
        }
        self.dirty = false;
        if let Ok(baseline) = verified_published_baseline(&destination, &published.retained, &bytes, self.config.max_document_bytes) {
            self.baseline = baseline;
            self.destination_baseline_verified = true;
        }
        if self.destination_baseline_verified && self.source_cache_current && self.recovery_ownership_verified {
            self.recovery.clear_draft(&self.recovery_key)?;
        }
        self.crash_breaker.reset();
        Ok(destination)
    }

    pub fn save_as(&mut self, path: &Path) -> Result<PathBuf, EngineError> {
        self.save_as_checked(path, None)
    }

    fn check_overwrite(&self, path: &Path, confirmed: Option<&Overwrite>) -> Result<(), EngineError> {
        if let Some(confirmed) = confirmed {
            return if path == confirmed.path { Ok(()) } else { Err(EngineError::SourceChanged) };
        }
        match fs::symlink_metadata(path) {
            Ok(metadata) if !metadata.is_file() => Err(EngineError::UnsafePath("destination is not a regular file".into())),
            Ok(_) => Err(EngineError::OverwriteRequired(Box::new(Overwrite {
                path: path.to_owned(),
                baseline: baseline_for_path(path, self.config.max_document_bytes)?,
            }))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Only an absent target recovery entry is clear; uncertain metadata fails closed.
    fn check_destination_recovery(&self, key: &str) -> Result<(), EngineError> {
        let path = self.recovery.draft_path(key).ok_or(RecoveryError::InvalidKey)?;
        match fs::symlink_metadata(path) {
            Ok(_) => Err(EngineError::DestinationRecoveryExists),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(EngineError::Io(error)),
        }
    }

    pub fn save_as_checked(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        self.save_as_with_publisher(path, confirmed, publish_file)
    }

    fn save_as_with_publisher(&mut self, path: &Path, confirmed: Option<&Overwrite>, publisher: PublishFn) -> Result<PathBuf, EngineError> {
        self.require_write_authority()?;
        let destination = validate_user_path(path, &self.config.state_root)?;
        if destination == self.destination {
            if confirmed.is_some() {
                return Err(EngineError::SourceChanged);
            }
            return self.save_with_publisher(publisher);
        }
        let ext = allowed_open_extension(&destination)?;
        let format = ext.as_str();
        let destination_key = RecoveryStore::key_for_path(&destination);
        self.check_destination_recovery(&destination_key)?;
        self.check_overwrite(&destination, confirmed)?;
        let bytes = self.bridge_export(format)?;
        self.validate_export_bytes(format, &bytes)?;
        let published = self.write_destination(&destination, &bytes, confirmed.map(|c| &c.baseline), Some(&destination_key), publisher)?;
        if let DirectorySync::Unconfirmed(cause) = published.dir_sync {
            return Err(self.mark_publication_uncertain(&destination, cause));
        }
        self.destination_baseline_verified = false;
        self.source_cache_current = false;
        match self.store_session_source(format, &bytes) {
            Ok(()) => self.source_cache_current = true,
            Err(error) => eprintln!("pho-docs: destination saved, session copy refresh failed: {error}"),
        }
        let old_key = self.recovery_key.clone();
        self.destination = destination.clone();
        self.recovery_key = destination_key;
        if let Ok(baseline) = verified_published_baseline(&destination, &published.retained, &bytes, self.config.max_document_bytes) {
            self.baseline = baseline;
            self.destination_baseline_verified = true;
        }
        // A distinct destination's draft belongs to a separate recovery history.
        // A late entry or metadata uncertainty requires explicit reopen/resolve.
        self.recovery_ownership_verified = self.check_destination_recovery(&self.recovery_key).is_ok();
        if self.destination_baseline_verified && self.source_cache_current && self.recovery_ownership_verified {
            let _ = self.recovery.clear_draft(&old_key);
        }
        self.dirty = false;
        self.crash_breaker.reset();
        Ok(destination)
    }

    pub fn export_pdf(&mut self, path: &Path) -> Result<PathBuf, EngineError> {
        self.export_pdf_checked(path, None)
    }

    pub fn export_pdf_checked(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        self.require_known_command_completion()?;
        let destination = validate_user_path(path, &self.config.state_root)?;
        if extension_of(&destination)? != "pdf" {
            return Err(EngineError::InvalidDocument("export destination must end in .pdf".into()));
        }
        self.check_overwrite(&destination, confirmed)?;
        let bytes = self.bridge_export("pdf")?;
        self.validate_export_bytes("pdf", &bytes)?;
        let published = self.write_destination(&destination, &bytes, confirmed.map(|c| &c.baseline), None, publish_file)?;
        // Export PDF retains its previous error behavior and does not change
        // the document's destination or publication authority.
        if let DirectorySync::Unconfirmed(error) = published.dir_sync {
            return Err(Self::publication_io_error(error));
        }
        Ok(destination)
    }

    /// Publish a temporary print PDF only at an engine-generated, no-clobber
    /// path in the private state directory (not a caller-selected destination).
    pub fn generate_print_preview(&mut self) -> Result<OwnedPrintPreview, EngineError> {
        self.generate_print_preview_with_publisher(publish_file)
    }

    fn generate_print_preview_with_publisher(&mut self, publisher: PublishFn) -> Result<OwnedPrintPreview, EngineError> {
        self.require_known_command_completion()?;
        let parent = self.config.state_root.join("pho-docs");
        let parent_identity = preview_parent_identity(&parent)?;
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
        let destination = parent.join(format!("print-preview-{}-{}-{nanos}.pdf", self.session_id, self.export_counter));
        // A managed preview never has an overwrite-confirmation workflow.
        // Do not read or fingerprint a conflicting occupant just to offer one.
        Self::require_preview_destination_absent(&destination)?;
        let bytes = self.bridge_export("pdf")?;
        self.validate_export_bytes("pdf", &bytes)?;
        if !same_preview_parent(&preview_parent_identity(&parent)?, &parent_identity) {
            return Err(EngineError::UnsafePath("PDF preview parent changed before publication".into()));
        }
        let published = self.write_destination(&destination, &bytes, None, None, publisher).map_err(Self::preview_destination_error)?;
        if let DirectorySync::Unconfirmed(error) = published.dir_sync {
            // As for permanent export, never report success or alter document
            // save authority on an unconfirmed directory sync. Do not adopt or
            // remove a possibly published name without a verified receipt.
            return Err(Self::preview_destination_error(Self::publication_io_error(error)));
        }
        let baseline = verified_published_baseline(&destination, &published.retained, &bytes, self.config.max_document_bytes)
            .map_err(|_| EngineError::UnsafePath("generated PDF preview could not be verified".into()))?;
        let preview = OwnedPrintPreview { path: destination, parent_identity, baseline, retained: published.retained };
        if preview.current_bytes().is_none() {
            return Err(EngineError::UnsafePath("generated PDF preview changed before verification".into()));
        }
        Ok(preview)
    }

    fn require_preview_destination_absent(path: &Path) -> Result<(), EngineError> {
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Ok(_) => Err(Self::preview_destination_conflict()),
            Err(error) => Err(Self::preview_destination_error(EngineError::Io(error))),
        }
    }

    fn preview_destination_conflict() -> EngineError {
        EngineError::UnsafePath("temporary PDF preview destination changed or already exists; generate a new preview".into())
    }

    fn preview_destination_error(error: EngineError) -> EngineError {
        match error {
            EngineError::SourceChanged | EngineError::OverwriteRequired(_) => Self::preview_destination_conflict(),
            EngineError::Io(error) if error.kind() == io::ErrorKind::AlreadyExists => Self::preview_destination_conflict(),
            other => other,
        }
    }

    fn publication_io_error(error: io::Error) -> EngineError {
        if error.kind() == io::ErrorKind::AlreadyExists { EngineError::SourceChanged } else { EngineError::Io(error) }
    }

    fn write_destination(
        &self,
        destination: &Path,
        bytes: &[u8],
        baseline: Option<&Baseline>,
        destination_recovery_key: Option<&str>,
        publisher: PublishFn,
    ) -> Result<DestinationPublication, EngineError> {
        let parent = destination.parent().ok_or_else(|| EngineError::UnsafePath("destination has no parent".into()))?;
        if !fs::symlink_metadata(parent).is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink()) {
            return Err(EngineError::UnsafePath("destination parent is not a regular directory".into()));
        }
        let (temp_path, mut temp) = create_temp_file(parent, "pho-docs")?;
        let write_result = (|| -> io::Result<()> {
            temp.write_all(bytes)?;
            sync_file(&temp)?;
            Ok(())
        })();
        if let Err(error) = write_result {
            drop(temp);
            let _ = fs::remove_file(&temp_path);
            return Err(EngineError::Io(error));
        }
        if let Some(baseline) = baseline {
            if !verify_baseline(destination, baseline, self.config.max_document_bytes.max(bytes.len() as u64))? {
                drop(temp);
                let _ = fs::remove_file(&temp_path);
                return Err(EngineError::SourceChanged);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                temp.set_permissions(fs::Permissions::from_mode(baseline.identity.mode & 0o7777))?;
            }
        }
        let temp_identity = temp.metadata().map(|metadata| crate::fs_safe::file_identity(&metadata))?;
        // Retain the exact already-open file across publication; the inode cannot
        // be recycled while this descriptor is alive.
        let current_temp = fs::symlink_metadata(&temp_path).map(|metadata| crate::fs_safe::file_identity(&metadata));
        if !matches!(current_temp, Ok(identity) if identity == temp_identity) {
            let _ = fs::remove_file(&temp_path);
            return Err(EngineError::SourceChanged);
        }
        if let Some(key) = destination_recovery_key
            && let Err(error) = self.check_destination_recovery(key)
        {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }
        match publisher(&temp_path, destination, baseline.is_some(), None) {
            Ok(dir_sync) => {
                if matches!(dir_sync, DirectorySync::Unconfirmed(_)) {
                    let _ = fs::remove_file(&temp_path);
                }
                Ok(DestinationPublication { retained: temp, dir_sync })
            }
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                Err(Self::publication_io_error(error))
            }
        }
    }

    /// Writes a recovery draft only when autosave is enabled; existing drafts are never evicted.
    pub fn autosave(&mut self) -> Result<bool, EngineError> {
        if !self.autosave_enabled {
            return Ok(false);
        }
        if !self.dirty {
            return Ok(false);
        }
        self.require_recovery_authority()?;
        let bytes = self.bridge_export("odt").map_err(|error| match error {
            EngineError::Bridge { code, message } if code == "bad_save_request" => EngineError::InvalidDocument(message),
            other => other,
        })?;
        crate::odt_validation::validate(&bytes, self.config.recovery_limits.per_draft, self.config.max_document_bytes)?;
        let key = self.recovery_key.clone();
        match self.recovery.write_draft(&key, &bytes, self.autosave_enabled) {
            Ok(_) => Ok(true),
            Err(RecoveryError::Disabled) => Ok(false),
            Err(error) => Err(EngineError::Recovery(error)),
        }
    }

    pub fn discard_draft(&self) -> Result<(), EngineError> {
        self.require_publication_durability()?;
        self.require_known_command_completion()?;
        self.require_owned_recovery()?;
        self.recovery.clear_draft(&self.recovery_key)?;
        Ok(())
    }

    pub fn close(&mut self) -> Result<(), EngineError> {
        let result = self.supervisor.stop();
        cleanup_session(&self.config.state_root, &self.session_id);
        result?;
        Ok(())
    }
}

/// Verify the actual published inode and the exact bytes supplied to the publisher,
/// rather than adopting whatever happens to exist at the destination after Save.
fn verified_published_baseline(destination: &Path, published: &fs::File, expected: &[u8], max_bytes: u64) -> Result<Baseline, EngineError> {
    use crate::fs_safe::{file_identity, read_and_hash};
    let mut file = open_nofollow(destination)?;
    let metadata = file.metadata()?;
    let identity = file_identity(&metadata);
    if !metadata.is_file() || identity.len != expected.len() as u64 || identity.len > max_bytes || file_identity(&published.metadata()?) != identity {
        return Err(EngineError::DestinationBaselineUnverified);
    }
    let (hash, count) = read_and_hash(&mut file, max_bytes)?;
    let path_metadata = fs::symlink_metadata(destination)?;
    if count != identity.len
        || hash != crate::hash::sha256(expected)
        || file_identity(&file.metadata()?) != identity
        || file_identity(&published.metadata()?) != identity
        || !path_metadata.is_file()
        || file_identity(&path_metadata) != identity
    {
        return Err(EngineError::DestinationBaselineUnverified);
    }
    Ok(Baseline { identity, hash })
}

fn validate_session_id(session_id: &str) -> Result<(), EngineError> {
    if session_id.is_empty() || session_id.len() > 64 {
        return Err(EngineError::Config("session_id must be 1..=64 characters".into()));
    }
    if !session_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        || session_id.contains("..")
        || session_id == "."
    {
        return Err(EngineError::Config("session_id contains a disallowed character".into()));
    }
    Ok(())
}

fn absolutize_config(path: &Path) -> Result<PathBuf, EngineError> {
    if path.is_absolute() { Ok(path.to_path_buf()) } else { Ok(std::env::current_dir()?.join(path)) }
}

fn normalize_config(config: &mut EngineConfig) -> Result<(), EngineError> {
    config.state_root = resolve_state_root(&config.state_root)?;
    config.bridge = absolutize_config(&config.bridge)?;
    config.lo_program = absolutize_config(&config.lo_program)?;
    Ok(())
}

fn clean_absolute_path(path: &Path) -> Result<PathBuf, EngineError> {
    use std::path::Component;
    if !path.is_absolute() {
        return Err(EngineError::UnsafePath("path must be absolute".into()));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => clean.push(component.as_os_str()),
            Component::CurDir | Component::ParentDir => return Err(EngineError::UnsafePath("path contains ./.. components".into())),
        }
    }
    Ok(clean)
}

fn validate_user_path(path: &Path, state_root: &Path) -> Result<PathBuf, EngineError> {
    let clean = clean_absolute_path(path)?;
    if is_protected_state_path(&clean, state_root) {
        return Err(EngineError::UnsafePath("path is inside the engine state directory".into()));
    }
    Ok(clean)
}

fn seed_cleanup_authorized(state: &Path, seed: &Path, original: &Baseline) -> bool {
    let dir = state.join("pho-docs-new");
    if seed.parent() != Some(dir.as_path())
        || !seed.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
            name.strip_prefix("Untitled-")
                .and_then(|name| name.strip_suffix(".rtf"))
                .and_then(|serial| serial.parse::<u64>().ok())
                .is_some_and(|serial| name == format!("Untitled-{serial}.rtf"))
        })
        || !fs::symlink_metadata(state).is_ok_and(|meta| meta.is_dir())
        || !fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir())
    {
        return false;
    }
    let key = RecoveryStore::key_for_path(seed);
    // The seed is a direct engine-generated file in the private state
    // directory. As with preview cleanup, same-user concurrent namespace
    // changes between the last check and unlink are not atomic.
    RecoveryStore::new(state, RecoveryLimits::default()).draft_absence_verified(&key).unwrap_or(false)
        && verify_baseline(seed, original, original.identity.len).unwrap_or(false)
}

fn validate_seed_path(path: &Path, state_root: &Path) -> Result<PathBuf, EngineError> {
    let clean = clean_absolute_path(path)?;
    let seed_dir = state_root.join("pho-docs-new");
    if !clean.starts_with(&seed_dir) {
        return Err(EngineError::UnsafePath("seed is not inside the new-document state directory".into()));
    }
    if allowed_open_extension(&clean)? != "rtf" {
        return Err(EngineError::UnsafePath("new-document seed must be an RTF file".into()));
    }
    Ok(clean)
}

fn cleanup_session(state_root: &Path, session_id: &str) {
    let base = state_root.join("pho-docs");
    let _ = fs::remove_dir_all(base.join("session").join(session_id));
    let _ = fs::remove_dir_all(base.join("lo-profile").join(session_id));
}

fn extension_of(path: &Path) -> Result<String, EngineError> {
    let extension = path.extension().and_then(|ext| ext.to_str()).ok_or_else(|| EngineError::InvalidDocument("missing extension".into()))?;
    let lower = extension.to_ascii_lowercase();
    Ok(lower)
}

fn allowed_open_extension(path: &Path) -> Result<String, EngineError> {
    let extension = extension_of(path)?;
    if matches!(extension.as_str(), "odt" | "docx" | "rtf" | "txt") {
        Ok(extension)
    } else {
        Err(EngineError::InvalidDocument("unsupported document extension".into()))
    }
}

fn ensure_private_dir(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidInput, "state path is not a directory")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir_all(path)?,
        Err(error) => return Err(error),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/fixtures/executable.rs"]
mod executable_fixture;

#[cfg(all(test, target_os = "linux"))]
mod publication_uncertainty_tests {
    use super::executable_fixture::write_executable;
    use super::*;
    use crate::fs_safe::publish_file_with_failed_dir_sync;
    use std::os::unix::fs::PermissionsExt;
    use std::time::SystemTime;

    const OLD: &[u8] = b"OLD original input\n";
    const NEW: &[u8] = b"NEW synthetic edited text\n";
    const TARGET_OLD: &[u8] = b"OLD distinct destination\n";
    const PRIOR: &[u8] = b"prior original recovery";
    const FOREIGN: &[u8] = b"prior distinct recovery";

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |duration| duration.as_nanos());
            let root = std::env::temp_dir().join(format!("pho-docs-publication-{name}-{}-{nanos}", std::process::id()));
            fs::create_dir(&root).unwrap_or_else(|error| panic!("fixture dir: {error}"));
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("fixture permissions: {error}"));
            Self(root)
        }
        fn config(&self) -> EngineConfig {
            let fixture = self.0.join("fake_bridge.py");
            let source = include_str!("../tests/fixtures/fake_engine_bridge.py");
            let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
            assert_eq!(source.matches(receipt).count(), 1);
            let injected =
                format!("        if fmt == 'txt':\n            (session_dir / name).write_bytes(b'NEW synthetic edited text\\n')\n{receipt}");
            write_executable(&fixture, source.replace(receipt, &injected)).unwrap_or_else(|error| panic!("fixture script: {error}"));
            let lo = self.0.join("lo");
            fs::create_dir_all(lo.join("program")).unwrap_or_else(|error| panic!("program: {error}"));
            fs::create_dir_all(lo.join("share/fonts")).unwrap_or_else(|error| panic!("fonts: {error}"));
            fs::write(lo.join("share/fonts/pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("fonts config: {error}"));
            EngineConfig::new(self.0.join("state"), fixture, lo.join("program"))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(path: &Path) -> Vec<u8> {
        fs::read(path).unwrap_or_else(|error| panic!("synthetic file read: {error}"))
    }

    fn late_recovery_path(dest: &Path) -> PathBuf {
        let parent = dest.parent().unwrap_or_else(|| panic!("synthetic destination parent"));
        let recovery = RecoveryStore::new(&parent.join("state"), RecoveryLimits::default());
        recovery.draft_path(&RecoveryStore::key_for_path(dest)).unwrap_or_else(|| panic!("synthetic foreign recovery path"))
    }

    fn publish_with_late_draft(temp: &Path, dest: &Path, overwrite: bool, mode: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
        let receipt = publish_file_with_failed_dir_sync(temp, dest, overwrite, mode)?;
        assert!(matches!(receipt, DirectorySync::Unconfirmed(_)));
        let draft = late_recovery_path(dest);
        fs::create_dir_all(draft.parent().unwrap_or_else(|| panic!("late draft directory")))?;
        fs::write(draft, FOREIGN)?;
        Ok(receipt)
    }

    fn publish_with_late_metadata(temp: &Path, dest: &Path, overwrite: bool, mode: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
        let receipt = publish_file_with_failed_dir_sync(temp, dest, overwrite, mode)?;
        assert!(matches!(receipt, DirectorySync::Unconfirmed(_)));
        let draft = late_recovery_path(dest);
        let obstruction = draft.parent().unwrap_or_else(|| panic!("late metadata entry"));
        fs::create_dir_all(obstruction.parent().unwrap_or_else(|| panic!("late metadata root")))?;
        fs::write(obstruction, FOREIGN)?;
        Ok(receipt)
    }

    #[test]
    fn malformed_odt_is_refused_before_any_publisher_call() {
        fn forbidden(_: &Path, _: &Path, _: bool, _: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
            panic!("invalid ODT must never reach publisher")
        }
        let fixture = Fixture::new("odt-prepublication");
        let config = fixture.config();
        let original = include_bytes!("../../../sample/p0/hello.odt");
        let source = fixture.0.join("source.odt");
        let target = fixture.0.join("target.odt");
        fs::write(&source, original).unwrap_or_else(|e| panic!("source: {e}"));
        let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
        let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
        assert_eq!(script.matches(receipt).count(), 1);
        let injected = format!(
            "        if fmt == 'odt' and (Path(__file__).parent / 'fault').is_file():\n            (session_dir / name).write_bytes(b'broken')\n{receipt}"
        );
        write_executable(&config.bridge, script.replace(receipt, &injected)).unwrap_or_else(|e| panic!("inject: {e}"));
        let mut session = Session::open(config, "odt-publisher", &source).unwrap_or_else(|e| panic!("open: {e}"));
        session.mark_dirty();
        assert!(session.autosave().unwrap_or_else(|e| panic!("prior draft: {e}")));
        fs::write(fixture.0.join("fault"), b"1").unwrap_or_else(|e| panic!("fault: {e}"));
        assert!(matches!(session.save_with_publisher(forbidden), Err(EngineError::InvalidExportPackage(_))));
        assert!(matches!(session.save_as_with_publisher(&target, None, forbidden), Err(EngineError::InvalidExportPackage(_))));
        fs::write(&target, original).unwrap_or_else(|e| panic!("target: {e}"));
        let confirmation = match session.save_as(&target) {
            Err(EngineError::OverwriteRequired(value)) => value,
            other => panic!("confirmation: {other:?}"),
        };
        assert!(matches!(session.save_as_with_publisher(&target, Some(&confirmation), forbidden), Err(EngineError::InvalidExportPackage(_))));
        assert_eq!(read(&source), original);
        assert_eq!(read(&target), original);
        assert!(session.is_dirty() && session.recovery_draft_exists());
    }

    #[test]
    fn invalid_or_overexpanded_docx_never_reaches_any_publisher() {
        use std::io::{Cursor, Write};
        use zip::write::SimpleFileOptions;
        use zip::{CompressionMethod, ZipWriter};
        fn forbidden(_: &Path, _: &Path, _: bool, _: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
            panic!("invalid DOCX must never reach publisher")
        }
        let original = include_bytes!("../../../sample/p0/hello.docx");
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("large.xml", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))
            .unwrap_or_else(|e| panic!("ZIP: {e}"));
        zip.write_all(&[0; 32768]).unwrap_or_else(|e| panic!("ZIP bytes: {e}"));
        let over = zip.finish().unwrap_or_else(|e| panic!("ZIP finish: {e}")).into_inner();
        assert!(over.len() < 16 * 1024);
        for (bytes, limit) in [(b"broken DOCX".as_slice(), false), (over.as_slice(), true)] {
            let fixture = Fixture::new("docx-prepublication");
            let mut config = fixture.config();
            config.max_document_bytes = 16 * 1024;
            let source = fixture.0.join("source.docx");
            let target = fixture.0.join("target.docx");
            fs::write(&source, original).unwrap_or_else(|e| panic!("source: {e}"));
            let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
            let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
            assert_eq!(script.matches(receipt).count(), 1);
            let injection = format!(
                "        if fmt == 'docx' and (Path(__file__).parent / 'fault').is_file():\n            shutil.copyfile(Path(__file__).parent / 'fault', session_dir / name)\n{receipt}"
            );
            write_executable(&config.bridge, script.replace(receipt, &injection)).unwrap_or_else(|e| panic!("inject: {e}"));
            let mut session = Session::open(config, "docx-publisher", &source).unwrap_or_else(|e| panic!("open: {e}"));
            session.mark_dirty();
            let key = session.recovery_key().to_owned();
            let prior = include_bytes!("../../../sample/p0/hello.odt");
            let draft = session.recovery().write_draft(&key, prior, true).unwrap_or_else(|e| panic!("draft: {e}"));
            fs::write(fixture.0.join("fault"), bytes).unwrap_or_else(|e| panic!("fault: {e}"));
            let typed = |error: &EngineError| {
                if limit { matches!(error, EngineError::ExportValidationLimit(_)) } else { matches!(error, EngineError::InvalidExportPackage(_)) }
            };
            assert!(session.save_with_publisher(forbidden).is_err_and(|e| typed(&e)));
            assert!(session.save_as_with_publisher(&target, None, forbidden).is_err_and(|e| typed(&e)));
            assert!(!target.exists());
            fs::write(&target, original).unwrap_or_else(|e| panic!("target: {e}"));
            let confirmation = match session.save_as(&target) {
                Err(EngineError::OverwriteRequired(value)) => value,
                other => panic!("confirmation: {other:?}"),
            };
            assert!(session.save_as_with_publisher(&target, Some(&confirmation), forbidden).is_err_and(|e| typed(&e)));
            assert_eq!(read(&source), original);
            assert_eq!(read(&target), original);
            assert_eq!(read(&draft), prior);
            assert_eq!(read(&session.session_dir().join("source.docx")), original);
            assert!(
                session.is_dirty()
                    && session.destination_baseline_verified()
                    && session.source_cache_current()
                    && session.recovery_ownership_verified()
            );
        }
    }

    #[test]
    fn malformed_and_overdeep_rtf_are_refused_before_any_publisher_call() {
        fn forbidden(_: &Path, _: &Path, _: bool, _: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
            panic!("invalid RTF must never reach publisher")
        }
        for limit in [false, true] {
            let fixture = Fixture::new("rtf-prepublication");
            let config = fixture.config();
            let original = include_bytes!("../../../sample/p0/hello.rtf");
            let source = fixture.0.join("source.rtf");
            let target = fixture.0.join("target.rtf");
            fs::write(&source, original).unwrap_or_else(|e| panic!("source: {e}"));
            let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
            let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
            assert_eq!(script.matches(receipt).count(), 1);
            let injected = format!(
                "        if fmt == 'rtf' and (Path(__file__).parent / 'fault').is_file():\n            shutil.copyfile(Path(__file__).parent / 'fault', session_dir / name)\n{receipt}"
            );
            write_executable(&config.bridge, script.replace(receipt, &injected)).unwrap_or_else(|e| panic!("inject: {e}"));
            let mut session = Session::open(config, "rtf-publisher", &source).unwrap_or_else(|e| panic!("open: {e}"));
            let key = session.recovery_key().to_owned();
            let prior = include_bytes!("../../../sample/p0/hello.odt");
            let draft = session.recovery().write_draft(&key, prior, true).unwrap_or_else(|e| panic!("prior: {e}"));
            session.mark_dirty();
            let mut malformed = b"{\\rtf1".to_vec();
            if limit {
                malformed.extend(std::iter::repeat_n(b'{', crate::rtf_validation::MAX_DEPTH));
                malformed.extend(std::iter::repeat_n(b'}', crate::rtf_validation::MAX_DEPTH + 1));
            }
            fs::write(fixture.0.join("fault"), malformed).unwrap_or_else(|e| panic!("fault: {e}"));
            let refusal = |result: Result<PathBuf, EngineError>| {
                assert!(
                    if limit {
                        matches!(result, Err(EngineError::ExportValidationLimit(_)))
                    } else {
                        matches!(result, Err(EngineError::InvalidExportPackage(_)))
                    },
                    "{result:?}"
                );
            };
            refusal(session.save_with_publisher(forbidden));
            refusal(session.save_as_with_publisher(&source, None, forbidden));
            refusal(session.save_as_with_publisher(&target, None, forbidden));
            assert!(!target.exists());
            fs::write(&target, original).unwrap_or_else(|e| panic!("target: {e}"));
            let confirmation = match session.save_as(&target) {
                Err(EngineError::OverwriteRequired(value)) => value,
                other => panic!("confirmation: {other:?}"),
            };
            refusal(session.save_as_with_publisher(&target, Some(&confirmation), forbidden));
            assert_eq!(read(&source), original);
            assert_eq!(read(&target), original);
            assert_eq!(read(&session.session_dir().join("source.rtf")), original);
            assert_eq!(read(&draft), prior);
            assert!(session.is_dirty() && session.recovery_draft_exists());
            assert_eq!(session.destination(), source.as_path());
            assert_eq!(session.recovery_key(), key);
            assert!(session.destination_baseline_verified() && session.source_cache_current() && session.recovery_ownership_verified());
        }
    }

    #[test]
    fn postpublication_directory_sync_failure_quarantines_target_and_keeps_recovery() {
        for mode in ["save", "new-target", "replace-target", "new-target-late-draft", "replace-target-late-draft", "new-target-late-metadata"] {
            let late_draft = mode.ends_with("late-draft");
            let late_metadata = mode.ends_with("late-metadata");
            let overwrite = mode.starts_with("replace-target");
            let fixture = Fixture::new(mode);
            let config = fixture.config();
            let source = fixture.0.join("source.txt");
            fs::write(&source, OLD).unwrap_or_else(|error| panic!("source: {error}"));
            let target = if mode == "save" { source.clone() } else { fixture.0.join("destination.txt") };
            if overwrite {
                fs::write(&target, TARGET_OLD).unwrap_or_else(|error| panic!("destination: {error}"));
            }
            let mut session = Session::open(config.clone(), "dir-sync", &source).unwrap_or_else(|error| panic!("open: {error}"));
            let old_key = session.recovery_key().to_owned();
            let old_draft = session.recovery().write_draft(&old_key, PRIOR, true).unwrap_or_else(|error| panic!("old draft: {error}"));
            let target_key = RecoveryStore::key_for_path(&target);
            let foreign =
                (late_draft || late_metadata).then(|| session.recovery().draft_path(&target_key).unwrap_or_else(|| panic!("foreign draft path")));
            let publisher: PublishFn = if late_draft {
                publish_with_late_draft
            } else if late_metadata {
                publish_with_late_metadata
            } else {
                publish_file_with_failed_dir_sync
            };
            let private_source = session.session_dir().join("source.txt");
            session.mark_dirty();

            // Real rename/link, with only the exact per-call directory sync
            // returning EIO; no hooks in the production publisher.
            let result = if mode == "save" {
                session.save_with_publisher(publisher)
            } else if overwrite {
                let Err(EngineError::OverwriteRequired(confirmation)) = session.save_as(&target) else { panic!("overwrite confirmation") };
                session.save_as_with_publisher(&target, Some(&confirmation), publisher)
            } else {
                session.save_as_with_publisher(&target, None, publisher)
            };
            assert!(matches!(result, Err(EngineError::PublicationDurabilityUnconfirmed { path, cause: Some(cause) })
                if path == target && cause.raw_os_error() == Some(5)));
            assert_eq!(session.destination(), target);
            assert_eq!(session.recovery_key(), target_key);
            assert!(session.publication_durability_unconfirmed());
            assert!(!session.destination_baseline_verified() && !session.source_cache_current());
            assert_eq!(session.recovery_ownership_verified(), mode == "save");
            assert!(session.is_dirty());
            assert_eq!(read(&target), NEW);
            if mode != "save" {
                assert_eq!(read(&source), OLD);
            }
            assert_eq!(read(&private_source), OLD);
            assert_eq!(read(&old_draft), PRIOR);
            if let Some(foreign) = &foreign {
                if late_metadata {
                    assert_eq!(read(foreign.parent().unwrap_or_else(|| panic!("foreign metadata parent"))), FOREIGN);
                } else {
                    assert_eq!(read(foreign), FOREIGN);
                }
            }

            let exports = session.export_counter;
            let other = fixture.0.join("other.txt");
            let blocked = |error| matches!(error, EngineError::PublicationDurabilityUnconfirmed { path, cause: None } if path == target);
            assert!(session.save().is_err_and(blocked));
            assert!(session.save_as(&other).is_err_and(blocked));
            assert!(session.restart_core().is_err_and(blocked));
            assert!(session.restore_draft().is_err_and(blocked));
            assert!(session.autosave().is_err_and(blocked));
            assert!(session.discard_draft().is_err_and(blocked));
            assert_eq!(session.export_counter, exports, "blocked paths cannot export from uncertain state");
            assert!(!other.exists());
            assert_eq!(read(&target), NEW);
            if mode != "save" {
                assert_eq!(read(&source), OLD);
            }
            assert_eq!(read(&private_source), OLD);
            assert_eq!(read(&old_draft), PRIOR);
            if let Some(foreign) = &foreign {
                if late_metadata {
                    assert_eq!(read(foreign.parent().unwrap_or_else(|| panic!("foreign metadata parent"))), FOREIGN);
                } else {
                    assert_eq!(read(foreign), FOREIGN);
                }
            }
            session.close().unwrap_or_else(|error| panic!("explicit close: {error}"));
            if late_metadata {
                // The metadata fault persists after close. Resolve only our own
                // non-directory synthetic entry before explicitly reopening.
                let entry = foreign.as_ref().and_then(|path| path.parent()).unwrap_or_else(|| panic!("metadata obstruction"));
                assert_eq!(read(entry), FOREIGN);
                fs::remove_file(entry).unwrap_or_else(|error| panic!("resolve synthetic entry: {error}"));
            }
            let reopened = Session::open(config, "explicit-reopen", &target).unwrap_or_else(|error| panic!("explicit reopen: {error}"));
            assert!(
                reopened.destination_baseline_verified()
                    && !reopened.publication_durability_unconfirmed()
                    && reopened.source_cache_current()
                    && reopened.recovery_ownership_verified()
            );
            assert_eq!(read(&reopened.session_dir().join("source.txt")), NEW);
            assert_eq!(read(&old_draft), PRIOR);
            assert_eq!(reopened.recovery_draft_exists(), late_draft || mode == "save");
            if late_draft {
                assert_eq!(read(foreign.as_ref().unwrap_or_else(|| panic!("foreign path"))), FOREIGN);
            }
        }
    }

    #[test]
    fn combined_directory_and_ordered_command_uncertainty_preserves_actual_target_and_drafts() {
        let fixture = Fixture::new("dirsync-and-command");
        let config = fixture.config();
        let script = fs::read_to_string(&config.bridge).unwrap_or_else(|error| panic!("fixture script: {error}"));
        let marker = "        command = message.get(\"command\")\n";
        assert_eq!(script.matches(marker).count(), 1);
        let injected = format!(
            "{marker}        if command == \".uno:Undo\":\n            send({{\"type\":\"error\",\"code\":\"ordered_completion_timeout\",\"message\":\"uncertain command\"}})\n            break\n"
        );
        write_executable(&config.bridge, script.replace(marker, &injected)).unwrap_or_else(|error| panic!("fixture: {error}"));
        let source = fixture.0.join("source.txt");
        let target = fixture.0.join("target.txt");
        let unused = fixture.0.join("unused.txt");
        let pdf = fixture.0.join("unused.pdf");
        fs::write(&source, OLD).unwrap_or_else(|error| panic!("source: {error}"));
        let mut session = Session::open(config, "dirsync-and-command", &source).unwrap_or_else(|error| panic!("open: {error}"));
        let old_draft = session.recovery().write_draft(session.recovery_key(), PRIOR, true).unwrap_or_else(|error| panic!("old draft: {error}"));
        let foreign = late_recovery_path(&target);
        let private = session.session_dir().join("source.txt");
        session.mark_dirty();
        let result = session.save_as_with_publisher(&target, None, publish_with_late_draft);
        assert!(matches!(result, Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(
            session.forward(BridgeRequest::Command { command: ".uno:Undo".to_owned(), args: None }),
            Err(EngineError::OrderedCommandCompletionUncertain)
        ));
        assert!(session.publication_durability_unconfirmed() && session.ordered_command_completion_uncertain() && session.is_dirty());
        assert!(!session.destination_baseline_verified() && !session.recovery_ownership_verified() && !session.source_cache_current());
        assert!(matches!(session.save(), Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(session.save_as(&unused), Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(session.autosave(), Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(session.restart_core(), Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(session.restore_draft(), Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(session.discard_draft(), Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) if path == target));
        assert!(matches!(session.export_pdf(&pdf), Err(EngineError::OrderedCommandCompletionUncertain)));
        assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::OrderedCommandCompletionUncertain)));
        assert!(!unused.exists() && !pdf.exists());
        assert_eq!(session.destination(), target);
        assert_eq!(read(&source), OLD);
        assert_eq!(read(&target), NEW);
        assert_eq!(read(&private), OLD);
        assert_eq!(read(&old_draft), PRIOR);
        assert_eq!(read(&foreign), FOREIGN);
        session.close().unwrap_or_else(|error| panic!("explicit close: {error}"));
        assert_eq!(read(&old_draft), PRIOR);
        assert_eq!(read(&foreign), FOREIGN);
    }

    #[test]
    fn default_bullet_uncertain_completion_quarantines_source_and_recovery() {
        assert_clean_ordered_command_quarantine(".uno:DefaultBullet");
    }

    #[test]
    fn pagebreak_uncertain_completion_quarantines_source_and_recovery() {
        assert_clean_ordered_command_quarantine(".uno:InsertPagebreak");
    }

    #[test]
    fn insert_table_uncertain_completion_quarantines_source_and_recovery() {
        assert_clean_ordered_command_quarantine(".uno:InsertTable");
    }

    fn assert_clean_ordered_command_quarantine(command: &str) {
        for failure in ["ordered_completion_timeout", "ordered_completion_unavailable", "transport"] {
            let fixture = Fixture::new(failure);
            let config = fixture.config();
            let script = fs::read_to_string(&config.bridge).unwrap_or_else(|error| panic!("fixture script: {error}"));
            let marker = "        command = message.get(\"command\")\n";
            assert_eq!(script.matches(marker).count(), 1);
            let response = if failure == "transport" {
                "            break\n".to_owned()
            } else {
                // Keep the fake bridge alive after its error so only the real
                // engine quarantine path may stop it.
                format!("            send({{\"type\":\"error\",\"code\":\"{failure}\",\"message\":\"uncertain command\"}})\n            continue\n")
            };
            let injected = format!("{marker}        if command == \"{command}\":\n{response}");
            write_executable(&config.bridge, script.replace(marker, &injected)).unwrap_or_else(|error| panic!("fixture: {error}"));
            let source = fixture.0.join("source.txt");
            let target = fixture.0.join("unused.txt");
            let pdf = fixture.0.join("unused.pdf");
            fs::write(&source, OLD).unwrap_or_else(|error| panic!("source: {error}"));
            let mut session = Session::open(config, "ordered-uncertain", &source).unwrap_or_else(|error| panic!("open: {error}"));
            let draft = session.recovery().write_draft(session.recovery_key(), PRIOR, true).unwrap_or_else(|error| panic!("draft: {error}"));
            let private = session.session_dir().join("source.txt");
            session.set_autosave(true);
            assert!(!session.is_dirty() && !session.ordered_command_completion_uncertain());
            assert!(session.supervisor.session_mut().is_some());
            assert!(
                matches!(
                    session.forward(BridgeRequest::Command {
                        command: command.to_owned(),
                        args: (command == ".uno:InsertTable")
                            .then(|| r#"{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"2"}}"#.to_owned()),
                    }),
                    Err(EngineError::OrderedCommandCompletionUncertain)
                ),
                "{failure}"
            );
            assert!(session.is_dirty() && session.ordered_command_completion_uncertain());
            assert!(session.supervisor.session_mut().is_none(), "{failure}: uncertain core must be killed");
            assert!(!session.publication_durability_unconfirmed());
            let exports = session.export_counter;
            let blocked = |error| matches!(error, EngineError::OrderedCommandCompletionUncertain);
            assert!(session.save().is_err_and(blocked));
            assert!(session.save_as(&target).is_err_and(blocked));
            assert!(session.restart_core().is_err_and(blocked));
            assert!(session.restore_draft().is_err_and(blocked));
            assert!(session.autosave().is_err_and(blocked));
            assert!(session.discard_draft().is_err_and(blocked));
            assert!(session.export_pdf(&pdf).is_err_and(blocked));
            assert!(session.forward(BridgeRequest::State).is_err_and(blocked));
            assert!(session.forward(BridgeRequest::PageGeometry).is_err_and(blocked));
            assert_eq!(session.export_counter, exports);
            assert!(session.supervisor.session_mut().is_none());
            assert_eq!(session.destination(), source);
            assert!(!target.exists() && !pdf.exists());
            assert_eq!(read(&source), OLD);
            assert_eq!(read(&private), OLD);
            assert_eq!(read(&draft), PRIOR);
            session.close().unwrap_or_else(|error| panic!("explicit close: {error}"));
            assert_eq!(read(&source), OLD);
            assert_eq!(read(&draft), PRIOR);
        }
    }

    fn fail_before_namespace(_: &Path, _: &Path, _: bool, _: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
        Err(io::Error::from_raw_os_error(5))
    }

    #[test]
    fn prepublication_error_keeps_old_destination_and_allows_explicit_retry() {
        let fixture = Fixture::new("prepublication");
        let config = fixture.config();
        let source = fixture.0.join("source.txt");
        let target = fixture.0.join("destination.txt");
        fs::write(&source, OLD).unwrap_or_else(|error| panic!("source: {error}"));
        let mut session = Session::open(config, "before-publish", &source).unwrap_or_else(|error| panic!("open: {error}"));
        let old_draft = session.recovery().write_draft(session.recovery_key(), PRIOR, true).unwrap_or_else(|error| panic!("old draft: {error}"));
        session.mark_dirty();
        assert!(
            matches!(session.save_as_with_publisher(&target, None, fail_before_namespace), Err(EngineError::Io(error)) if error.raw_os_error() == Some(5))
        );
        assert_eq!(session.destination(), source);
        assert!(session.destination_baseline_verified() && !session.publication_durability_unconfirmed() && session.is_dirty());
        assert_eq!(read(&source), OLD);
        assert_eq!(read(&old_draft), PRIOR);
        assert!(!target.exists());
        assert_eq!(session.save_as(&target).unwrap_or_else(|error| panic!("deliberate retry: {error}")), target);
        assert_eq!(read(&source), OLD);
        assert_eq!(read(&target), NEW);
        assert!(!session.is_dirty());
    }

    // Test-only receipt boundary: real namespace publication and real directory
    // sync complete first. Then the synthetic target/foreign recovery fault
    // occurs synchronously before Session checks baseline/cache/ownership.
    fn publish_confirmed_with_authority_faults(
        temp: &Path,
        dest: &Path,
        overwrite: bool,
        mode_from: Option<&fs::Metadata>,
    ) -> io::Result<DirectorySync> {
        use std::os::unix::fs::MetadataExt;
        let receipt = publish_file(temp, dest, overwrite, mode_from)?;
        assert!(matches!(receipt, DirectorySync::Confirmed), "real publication directory sync");
        let parent = dest.parent().unwrap_or_else(|| panic!("synthetic destination parent"));
        let observed = fs::metadata(dest)?;
        fs::write(parent.join("confirmed-published-identity"), format!("{} {}", observed.permissions().mode(), observed.ino()))?;
        let plan = fs::read_to_string(parent.join("confirmed-fault"))?;
        let fields: Vec<_> = plan.split_whitespace().collect();
        assert_eq!(fields.len(), 2);
        match fields[0] {
            "permission" => fs::set_permissions(dest, fs::Permissions::from_mode(0o000))?,
            "altered" => {
                let mut file = fs::OpenOptions::new().write(true).open(dest)?;
                file.write_all(b"BAD durable synthetic bytes\n")?;
                file.sync_all()?;
            }
            "replaced" => fs::rename(parent.join("replacement.txt"), dest)?,
            "none" => {}
            _ => panic!("unknown synthetic baseline fault"),
        }
        match fields[1] {
            "draft" => {
                let draft = late_recovery_path(dest);
                fs::create_dir_all(draft.parent().unwrap_or_else(|| panic!("late draft parent")))?;
                fs::write(draft, include_bytes!("../../../sample/p0/hello.odt"))?;
            }
            "metadata" => {
                let draft = late_recovery_path(dest);
                let obstruction = draft.parent().unwrap_or_else(|| panic!("late metadata entry"));
                fs::create_dir_all(obstruction.parent().unwrap_or_else(|| panic!("late recovery root")))?;
                fs::write(obstruction, b"independent non-directory entry")?;
            }
            "none" => {}
            _ => panic!("unknown synthetic recovery fault"),
        }
        Ok(receipt)
    }

    fn publish_preview_then_replace(temp: &Path, dest: &Path, overwrite: bool, mode: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
        let receipt = publish_file(temp, dest, overwrite, mode)?;
        assert!(matches!(receipt, DirectorySync::Confirmed));
        let replacement = dest.with_extension("replacement");
        fs::write(&replacement, include_bytes!("../tests/fixtures/fake-simple.pdf"))?;
        fs::rename(replacement, dest)?;
        Ok(receipt)
    }

    fn publish_preview_with_late_collision(temp: &Path, dest: &Path, overwrite: bool, mode: Option<&fs::Metadata>) -> io::Result<DirectorySync> {
        assert!(!overwrite, "managed preview must never request replacement");
        fs::write(dest, b"independent occupant")?;
        publish_file(temp, dest, overwrite, mode)
    }

    #[test]
    fn preview_conflict_never_adopts_or_changes_document_recovery_authority() {
        let fixture = Fixture::new("preview-no-clobber");
        let config = fixture.config();
        let parent = config.state_root.join("pho-docs");
        let source = fixture.0.join("source.txt");
        fs::write(&source, OLD).unwrap_or_else(|e| panic!("{e}"));
        let mut session = Session::open(config, "preview-conflict", &source).unwrap_or_else(|e| panic!("{e}"));
        let previous = session.generate_print_preview().unwrap_or_else(|e| panic!("{e}"));
        let previous_path = previous.path().to_owned();
        let key = session.recovery_key().to_owned();
        let draft = session.recovery().write_draft(&key, PRIOR, true).unwrap_or_else(|e| panic!("{e}"));
        let draft_bytes = read(&draft);
        session.mark_dirty();
        let early = parent.join("early-preview.pdf");
        fs::write(&early, b"early occupant").unwrap_or_else(|e| panic!("{e}"));
        assert!(
            matches!(Session::require_preview_destination_absent(&early), Err(EngineError::UnsafePath(message)) if message.contains("temporary PDF preview"))
        );
        assert_eq!(read(&early), b"early occupant");
        assert!(matches!(
            session.generate_print_preview_with_publisher(publish_preview_with_late_collision),
            Err(EngineError::UnsafePath(message)) if message.contains("temporary PDF preview")
        ));
        let late = fs::read_dir(&parent)
            .unwrap_or_else(|e| panic!("{e}"))
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path != &previous_path && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("print-preview-")))
            .unwrap_or_else(|| panic!("independent colliding name"));
        assert_eq!(read(&late), b"independent occupant");
        assert!(previous.is_current());
        assert_eq!(session.destination(), source.as_path());
        assert_eq!(session.recovery_key(), key);
        assert!(
            session.is_dirty() && session.destination_baseline_verified() && session.recovery_ownership_verified() && session.source_cache_current()
        );
        assert!(!session.publication_durability_unconfirmed());
        assert_eq!(read(&source), OLD);
        assert_eq!(read(&draft), draft_bytes);
        previous.cleanup();
        assert!(!previous_path.exists() && late.exists());
    }

    #[test]
    fn preview_receipt_refuses_postpublication_replacement_or_uncertain_sync_without_adoption() {
        for replaced in [true, false] {
            let fixture = Fixture::new("print-preview-receipt");
            let config = fixture.config();
            let parent = config.state_root.join("pho-docs");
            let source = fixture.0.join("source.txt");
            fs::write(&source, OLD).unwrap_or_else(|e| panic!("source: {e}"));
            let mut session = Session::open(config, "preview-receipt", &source).unwrap_or_else(|e| panic!("open: {e}"));
            let prior = session.generate_print_preview().unwrap_or_else(|e| panic!("prior preview: {e}"));
            let publisher: PublishFn = if replaced { publish_preview_then_replace } else { publish_file_with_failed_dir_sync };
            let result = session.generate_print_preview_with_publisher(publisher);
            if replaced {
                assert!(matches!(result, Err(EngineError::UnsafePath(_))));
            } else {
                assert!(matches!(result, Err(EngineError::Io(error)) if error.raw_os_error() == Some(5)));
            }
            assert!(prior.is_current());
            let prior_path = prior.path().to_owned();
            let other: Vec<_> = fs::read_dir(&parent)
                .unwrap_or_else(|e| panic!("parent: {e}"))
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path != &prior_path && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("print-preview-")))
                .collect();
            assert_eq!(other.len(), 1, "do not remove or adopt an unverifiable published name");
            assert_eq!(read(&other[0]), include_bytes!("../tests/fixtures/fake-simple.pdf"));
            prior.cleanup();
            assert!(!prior_path.exists() && other[0].exists());
            assert_eq!(session.destination(), source.as_path());
            assert!(!session.is_dirty() && session.destination_baseline_verified() && !session.publication_durability_unconfirmed());
            assert_eq!(read(&source), OLD);
        }
    }

    #[test]
    fn published_destination_requires_verified_identity_and_expected_bytes_before_reuse() {
        use std::os::unix::fs::MetadataExt;

        const PREFIX: &[u8] = b"NEW durable synthetic bytes\n";
        const ALTERED: &[u8] = b"BAD durable synthetic bytes\n";
        const PAYLOAD: usize = 32 * 1024 * 1024;
        let mut expected = PREFIX.to_vec();
        expected.resize(PREFIX.len() + PAYLOAD, b'x');
        for (save_as, fault, stale_cache, late_kind) in [
            (false, "permission", false, "none"),
            (true, "permission", false, "none"),
            (false, "altered", false, "none"),
            (true, "replaced", false, "none"),
            (false, "altered", true, "none"),
            (true, "altered", true, "draft"),
            (true, "none", false, "draft"),
            (true, "none", true, "draft"),
            (true, "none", false, "metadata"),
        ] {
            let late_recovery = late_kind != "none";
            let dir = Fixture::new(fault);
            let config = dir.config();
            let source = dir.0.join("original.txt");
            fs::write(&source, b"old source\n").unwrap_or_else(|error| panic!("source: {error}"));
            let target = if save_as { dir.0.join("destination.txt") } else { source.clone() };
            let fixture = dir.0.join("fake_bridge.py");
            let script = fs::read_to_string(&fixture).unwrap_or_else(|error| panic!("read fixture: {error}"));
            let inserted = "            (session_dir / name).write_bytes(b'NEW synthetic edited text\\n')";
            assert_eq!(script.matches(inserted).count(), 1);
            let injected = "            (session_dir / name).write_bytes(b'NEW durable synthetic bytes\\n' + b'x' * (32*1024*1024))";
            let injected = if stale_cache { format!("{injected}\n            session_dir.chmod(0o500)") } else { injected.to_owned() };
            write_executable(&fixture, script.replace(inserted, &injected)).unwrap_or_else(|error| panic!("inject synthetic export: {error}"));
            // These per-case files are read only by the test-only publisher.
            fs::write(dir.0.join("confirmed-fault"), format!("{fault} {late_kind}")).unwrap_or_else(|error| panic!("fault plan: {error}"));
            let mut session = Session::open(config.clone(), "published-baseline", &source).unwrap_or_else(|error| panic!("open: {error}"));
            let old_key = session.recovery_key().to_owned();
            let target_key = RecoveryStore::key_for_path(&target);
            let draft_bytes = include_bytes!("../../../sample/p0/hello.odt");
            let old_draft = session.recovery().write_draft(&old_key, draft_bytes, true).unwrap_or_else(|error| panic!("old draft: {error}"));
            let target_draft = late_recovery.then(|| session.recovery().draft_path(&target_key).unwrap_or_else(|| panic!("target draft path")));
            let replacement = dir.0.join("replacement.txt");
            if fault == "replaced" {
                // Same expected bytes but a distinct, already-existing inode.
                fs::write(&replacement, &expected).unwrap_or_else(|error| panic!("replacement fixture: {error}"));
            }
            session.mark_dirty();
            let saved = if save_as {
                session.save_as_with_publisher(&target, None, publish_confirmed_with_authority_faults)
            } else {
                session.save_with_publisher(publish_confirmed_with_authority_faults)
            };
            let observed =
                fs::read_to_string(dir.0.join("confirmed-published-identity")).unwrap_or_else(|error| panic!("published identity receipt: {error}"));
            let fields: Vec<_> = observed.split_whitespace().collect();
            assert_eq!(fields.len(), 2);
            let mode = fields[0].parse::<u32>().unwrap_or_else(|error| panic!("published mode: {error}"));
            let published_inode = fields[1].parse::<u64>().unwrap_or_else(|error| panic!("published inode: {error}"));
            if stale_cache {
                fs::set_permissions(session.session_dir(), fs::Permissions::from_mode(0o700))
                    .unwrap_or_else(|error| panic!("restore session permissions: {error}"));
            }
            if fault == "permission" {
                fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o777))
                    .unwrap_or_else(|error| panic!("restore synthetic permission: {error}"));
            }
            assert_eq!(saved.unwrap_or_else(|error| panic!("publication should succeed: {error}")), target);
            assert_eq!(session.destination(), target.as_path());
            assert_eq!(session.recovery_key(), target_key);
            assert_eq!(session.destination_baseline_verified(), fault == "none", "{fault}: verification must not adopt uncertain bytes or identity");
            assert_eq!(session.source_cache_current(), !stale_cache);
            assert_eq!(session.recovery_ownership_verified(), !late_recovery);
            assert!(!session.is_dirty(), "publication completed");
            assert!(!session.publication_durability_unconfirmed(), "actual directory sync confirmed");
            let actual = fs::read(&target).unwrap_or_else(|error| panic!("target: {error}"));
            let mut expected_current = expected.clone();
            if fault == "altered" {
                expected_current[..ALTERED.len()].copy_from_slice(ALTERED);
            }
            assert_eq!(actual, expected_current);
            let observed_inode = fs::metadata(&target).unwrap_or_else(|error| panic!("metadata: {error}")).ino();
            assert_eq!(observed_inode != published_inode, fault == "replaced");
            assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
            assert_eq!(
                fs::read(session.session_dir().join("source.txt")).unwrap_or_default(),
                if stale_cache { b"old source\n".to_vec() } else { expected.clone() }
            );
            if save_as {
                assert_eq!(fs::read(&source).unwrap_or_default(), b"old source\n");
            }
            let blocked = |error| match error {
                EngineError::DestinationBaselineUnverified => fault != "none",
                EngineError::RecoveryOwnershipUnverified => fault == "none" && late_recovery,
                _ => false,
            };
            let exports = session.export_counter;
            assert!(session.save().is_err_and(blocked));
            let other = dir.0.join("other.txt");
            assert!(session.save_as(&other).is_err_and(blocked));
            assert!(!other.exists());
            assert!(session.restart_core().is_err_and(blocked));
            assert!(session.restore_draft().is_err_and(blocked));
            session.mark_dirty();
            assert!(session.autosave().is_err_and(blocked));
            assert_eq!(session.export_counter, exports, "blocked paths must not export");
            assert_eq!(fs::read(&target).unwrap_or_default(), actual);
            assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
            if let Some(target_draft) = target_draft {
                assert!(matches!(session.discard_draft(), Err(EngineError::RecoveryOwnershipUnverified)));
                if late_kind == "metadata" {
                    let entry = target_draft.parent().unwrap_or_else(|| panic!("late metadata entry"));
                    assert_eq!(fs::read(entry).unwrap_or_default(), b"independent non-directory entry");
                    // Explicitly resolve only our synthetic obstruction before reopening.
                    fs::remove_file(entry).unwrap_or_else(|error| panic!("resolve synthetic entry: {error}"));
                } else {
                    assert_eq!(fs::read(&target_draft).unwrap_or_default(), draft_bytes);
                }
            }
            session.close().unwrap_or_else(|error| panic!("close: {error}"));
            let reopened = Session::open(config, "verified-reopen", &target).unwrap_or_else(|error| panic!("explicit reopen: {error}"));
            assert!(reopened.destination_baseline_verified() && reopened.source_cache_current() && reopened.recovery_ownership_verified());
            assert_eq!(reopened.recovery_draft_exists(), late_kind == "draft" || !save_as);
            assert_eq!(fs::read(reopened.session_dir().join("source.txt")).unwrap_or_default(), actual);
        }
    }
}
