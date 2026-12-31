//! Explicit, metadata-only Linux folder browsing. No implicit home/cwd scan.
use crate::{EngineError, FileIdentity, fs_safe::file_identity};
use rustix::fs::{Dir, Mode, OFlags, open, openat};
use std::{
    fs::{self, File},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Component, Path, PathBuf},
};

pub const BROWSE_SCAN_LIMIT: usize = 512;
pub const BROWSE_DISPLAY_LIMIT: usize = 128;
const MAX_FOLDER_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DirectoryIdentity {
    dev: u64,
    ino: u64,
}

impl DirectoryIdentity {
    fn of(file: &File) -> Result<Self, EngineError> {
        let meta = file.metadata()?;
        if !meta.is_dir() {
            return Err(EngineError::UnsafePath("not a directory".into()));
        }
        let id = file_identity(&meta);
        Ok(Self { dev: id.dev, ino: id.ino })
    }
}

/// A regular file explicitly advertised by the bounded directory scan.
/// The fields are private: only the scanner can construct this selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowseSelection {
    path: PathBuf,
    parent: DirectoryIdentity,
    identity: FileIdentity,
}

impl BrowseSelection {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn identity(&self) -> &FileIdentity {
        &self.identity
    }

    /// Reopen the parent without following any component, check the exact row
    /// identity, then read through the already verified regular-file descriptor.
    /// Never reopen an untrusted string between checking and reading.
    pub(crate) fn open_checked(&self, state_root: &Path) -> Result<File, EngineError> {
        let path = checked_path(&self.path)?;
        if protected(&path, state_root)? {
            return Err(EngineError::UnsafePath("path is inside engine state".into()));
        }
        let parent_path = path.parent().ok_or_else(|| EngineError::UnsafePath("no parent directory".into()))?;
        let name = path.file_name().ok_or_else(|| EngineError::UnsafePath("no file name".into()))?;
        let parent = open_directory(parent_path)?;
        if DirectoryIdentity::of(&parent)? != self.parent {
            return Err(EngineError::SourceChanged);
        }
        let handle = File::from(openat(&parent, name, OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty()).map_err(io_error)?);
        let meta = handle.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || file_identity(&meta) != self.identity {
            return Err(EngineError::SourceChanged);
        }
        // O_PATH checked the exact regular object without opening a replaced
        // FIFO/device. /proc/self/fd refers to this still-live descriptor, not
        // a path supplied by the chooser.
        let fd_path = PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd()));
        let source = File::from(open(&fd_path, OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK, Mode::empty()).map_err(io_error)?);
        let source_meta = source.metadata()?;
        if !source_meta.is_file() || source_meta.nlink() != 1 || file_identity(&source_meta) != self.identity {
            return Err(EngineError::SourceChanged);
        }
        self.verify_current(state_root)?;
        Ok(source)
    }

    pub(crate) fn verify_current(&self, state_root: &Path) -> Result<(), EngineError> {
        let path = checked_path(&self.path)?;
        if protected(&path, state_root)? {
            return Err(EngineError::UnsafePath("path is inside engine state".into()));
        }
        let parent_path = path.parent().ok_or_else(|| EngineError::UnsafePath("no parent directory".into()))?;
        let name = path.file_name().ok_or_else(|| EngineError::UnsafePath("no file name".into()))?;
        let parent = open_directory(parent_path)?;
        if DirectoryIdentity::of(&parent)? != self.parent {
            return Err(EngineError::SourceChanged);
        }
        let handle = File::from(openat(&parent, name, OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty()).map_err(io_error)?);
        let metadata = handle.metadata()?;
        if !metadata.is_file() || metadata.nlink() != 1 || file_identity(&metadata) != self.identity {
            return Err(EngineError::SourceChanged);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowseEntry {
    Folder { name: String, path: PathBuf },
    Document { name: String, selection: BrowseSelection },
}

impl BrowseEntry {
    pub fn name(&self) -> &str {
        match self {
            Self::Folder { name, .. } | Self::Document { name, .. } => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowseDirectory {
    pub path: PathBuf,
    pub entries: Vec<BrowseEntry>,
    pub incomplete: bool,
}

fn io_error(error: rustix::io::Errno) -> EngineError {
    EngineError::Io(error.into())
}

fn is_safe_text(text: &str) -> bool {
    !text.is_empty()
        && !text.chars().any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn checked_path(path: &Path) -> Result<PathBuf, EngineError> {
    let text = path.to_str().ok_or_else(|| EngineError::UnsafePath("path is not valid UTF-8".into()))?;
    if !path.is_absolute() || text.len() > MAX_FOLDER_BYTES || !is_safe_text(text) || text.split('/').any(|part| matches!(part, "." | "..")) {
        return Err(EngineError::UnsafePath("expected an absolute folder path without control or traversal components".into()));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Normal(_) => clean.push(component.as_os_str()),
            _ => return Err(EngineError::UnsafePath("invalid folder path component".into())),
        }
    }
    Ok(clean)
}

fn protected_roots(state_root: &Path) -> Result<Vec<PathBuf>, EngineError> {
    let state = checked_path(state_root)?;
    let mut roots = vec![state.clone()];
    match fs::canonicalize(&state) {
        Ok(root) if root != state => roots.push(root),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(roots.into_iter().flat_map(|root| ["pho-docs", "pho-docs-new"].map(|name| root.join(name))).collect())
}

fn protected(path: &Path, state_root: &Path) -> Result<bool, EngineError> {
    Ok(protected_roots(state_root)?.iter().any(|root| path.starts_with(root)))
}

fn open_directory(path: &Path) -> Result<File, EngineError> {
    let clean = checked_path(path)?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut fd = open("/", flags, Mode::empty()).map_err(io_error)?;
    for component in clean.components() {
        if let Component::Normal(name) = component {
            fd = openat(&fd, name, flags, Mode::empty()).map_err(io_error)?;
        }
    }
    Ok(File::from(fd))
}

fn supported_document(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ["odt", "docx", "rtf", "txt"].iter().any(|known| known.eq_ignore_ascii_case(ext)))
}

/// List only the explicitly requested directory, no symlinks, no content reads,
/// never recursive, at most 512 observed entries and 128 displayed rows.
pub fn browse_directory(path: &Path, state_root: &Path) -> Result<BrowseDirectory, EngineError> {
    let path = checked_path(path)?;
    let protected = protected_roots(state_root)?;
    if protected.iter().any(|root| path.starts_with(root)) {
        return Err(EngineError::UnsafePath("folder is inside engine state".into()));
    }
    let parent = open_directory(&path)?;
    let identity = DirectoryIdentity::of(&parent)?;
    let mut reader = Dir::read_from(&parent).map_err(io_error)?;
    let mut entries = Vec::new();
    let mut incomplete = false;
    for (index, row) in (&mut reader).take(BROWSE_SCAN_LIMIT).enumerate() {
        let row = row.map_err(io_error)?;
        // At the cap we conservatively report incomplete without reading a
        // 513th entry just to distinguish an exact-length directory.
        if index + 1 == BROWSE_SCAN_LIMIT {
            incomplete = true;
        }
        let Ok(name) = row.file_name().to_str() else { continue };
        if name.starts_with('.') || !is_safe_text(name) || name.len() > 255 {
            continue;
        }
        let child = path.join(name);
        if child.as_os_str().len() > MAX_FOLDER_BYTES || protected.iter().any(|root| child.starts_with(root)) {
            continue;
        }
        // PATH handles metadata only; NOFOLLOW opens a symlink itself, which
        // is then excluded by the file-type check. No directory/path traversal
        // happens through an entry until the user explicitly requests it.
        let Ok(handle) = openat(&parent, name, OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty()) else { continue };
        let Ok(meta) = File::from(handle).metadata() else { continue };
        let entry = if meta.is_dir() {
            BrowseEntry::Folder { name: name.to_owned(), path: child }
        } else if meta.is_file() && meta.nlink() == 1 && supported_document(&child) {
            BrowseEntry::Document {
                name: name.to_owned(),
                selection: BrowseSelection { path: child, parent: identity, identity: file_identity(&meta) },
            }
        } else {
            continue;
        };
        if entries.len() < BROWSE_DISPLAY_LIMIT {
            entries.push(entry);
        } else {
            incomplete = true;
        }
    }
    if DirectoryIdentity::of(&open_directory(&path)?)? != identity {
        return Err(EngineError::SourceChanged);
    }
    entries.sort_by(|left, right| {
        let folder = |entry: &BrowseEntry| !matches!(entry, BrowseEntry::Folder { .. });
        folder(left).cmp(&folder(right)).then_with(|| left.name().cmp(right.name()))
    });
    Ok(BrowseDirectory { path, entries, incomplete })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ffi::OsString,
        os::unix::{ffi::OsStringExt, fs::symlink},
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("pho-local-browse-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap_or_else(|e| panic!("{e}"));
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn write(path: &Path) {
        fs::write(path, b"synthetic").unwrap_or_else(|e| panic!("{e}"));
    }
    fn list(path: &Path, root: &Path) -> BrowseDirectory {
        browse_directory(path, root).unwrap_or_else(|e| panic!("{e}"))
    }
    fn selected(list: &BrowseDirectory, name: &str) -> BrowseSelection {
        list.entries
            .iter()
            .find_map(|entry| match entry {
                BrowseEntry::Document { name: n, selection } if n == name => Some(selection.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("selection {name}"))
    }

    #[test]
    fn only_explicit_direct_safe_metadata_rows_and_protected_state() {
        let tmp = Temp::new();
        let folder = tmp.0.join("chosen");
        let state = tmp.0.join("state");
        fs::create_dir_all(folder.join("subfolder")).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir_all(state.join("pho-docs")).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir_all(state.join("pho-docs-new")).unwrap_or_else(|e| panic!("{e}"));
        write(&folder.join("Good.DOCX"));
        write(&folder.join(".hidden.txt"));
        write(&folder.join("not.pdf"));
        write(&folder.join("bad\n.txt"));
        write(&folder.join(OsString::from_vec(b"nonutf\xff.txt".to_vec())));
        write(&folder.join("subfolder/inner.odt"));
        write(&state.join("pho-docs/secret.txt"));
        fs::hard_link(state.join("pho-docs/secret.txt"), folder.join("hardlink.txt")).unwrap_or_else(|e| panic!("{e}"));
        symlink(folder.join("Good.DOCX"), folder.join("alias.docx")).unwrap_or_else(|e| panic!("{e}"));
        symlink(&state, folder.join("alias-folder")).unwrap_or_else(|e| panic!("{e}"));
        let parent = open_directory(&folder).unwrap_or_else(|e| panic!("{e}"));
        rustix::fs::mknodat(&parent, "special.txt", rustix::fs::FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap_or_else(|e| panic!("{e}"));
        let result = list(&folder, &state);
        assert_eq!(result.entries.iter().map(BrowseEntry::name).collect::<Vec<_>>(), vec!["subfolder", "Good.DOCX"]);
        assert!(!result.incomplete);
        assert!(browse_directory(&folder.join("alias-folder"), &state).is_err());
        assert!(browse_directory(&folder.join("../state"), &state).is_err());
        assert!(browse_directory(&folder.join("./subfolder"), &state).is_err());
        assert!(browse_directory(Path::new("chosen"), &state).is_err());
        assert!(browse_directory(&state.join("pho-docs"), &state).is_err());
        assert!(browse_directory(&state.join("pho-docs-new"), &state).is_err());
        assert!(list(&state, &state).entries.is_empty());
        let state_alias = tmp.0.join("state-alias");
        symlink(&state, &state_alias).unwrap_or_else(|e| panic!("{e}"));
        assert!(browse_directory(&state.join("pho-docs"), &state_alias).is_err());
    }

    #[test]
    fn capped_listing_and_exact_selected_file_parent_revalidation() {
        let tmp = Temp::new();
        let folder = tmp.0.join("chosen");
        let many = tmp.0.join("many");
        let state = tmp.0.join("state");
        fs::create_dir(&folder).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir(&many).unwrap_or_else(|e| panic!("{e}"));
        for i in 0..600 {
            write(&many.join(format!("fixture-{i}.txt")));
        }
        let capped = list(&many, &state);
        assert!(capped.incomplete);
        assert_eq!(capped.entries.len(), BROWSE_DISPLAY_LIMIT);
        let file = folder.join("same.txt");
        write(&file);
        let row = selected(&list(&folder, &state), "same.txt");
        assert!(row.open_checked(&state).is_ok());
        let new_link = folder.join("new-link.txt");
        fs::hard_link(&file, &new_link).unwrap_or_else(|e| panic!("{e}"));
        assert!(row.open_checked(&state).is_err());
        assert!(!list(&folder, &state).entries.iter().any(|entry| matches!(entry.name(), "same.txt" | "new-link.txt")));
        fs::remove_file(&new_link).unwrap_or_else(|e| panic!("{e}"));
        let row = selected(&list(&folder, &state), "same.txt");
        fs::rename(&file, folder.join("old.txt")).unwrap_or_else(|e| panic!("{e}"));
        write(&file);
        assert!(matches!(row.open_checked(&state), Err(EngineError::SourceChanged)));
        let row = selected(&list(&folder, &state), "same.txt");
        fs::rename(&folder, tmp.0.join("old-parent")).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir(&folder).unwrap_or_else(|e| panic!("{e}"));
        write(&file);
        assert!(matches!(row.open_checked(&state), Err(EngineError::SourceChanged)));
        fs::remove_file(&file).unwrap_or_else(|e| panic!("{e}"));
        symlink(tmp.0.join("old-parent/same.txt"), &file).unwrap_or_else(|e| panic!("{e}"));
        assert!(row.open_checked(&state).is_err());
    }
}
