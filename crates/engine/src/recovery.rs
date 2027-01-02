//! Bounded recovery drafts and the crash-loop breaker.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::fs_safe::{create_temp_file, sync_file, sync_parent_dir};
use crate::hash::{hex, sha256};

pub const DEFAULT_PER_DRAFT_BYTES: u64 = 64 * 1024 * 1024;
pub const DEFAULT_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoveryLimits {
    pub per_draft: u64,
    pub total: u64,
}

impl Default for RecoveryLimits {
    fn default() -> Self {
        Self { per_draft: DEFAULT_PER_DRAFT_BYTES, total: DEFAULT_TOTAL_BYTES }
    }
}

#[derive(Debug)]
pub enum RecoveryError {
    Io(io::Error),
    CapExceeded { requested: u64, limit: u64, total: u64 },
    InvalidKey,
    Disabled,
}

impl std::fmt::Display for RecoveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "recovery io error: {error}"),
            Self::CapExceeded { requested, limit, total } => write!(f, "recovery cap exceeded: requested {requested}, total {total}, limit {limit}"),
            Self::InvalidKey => write!(f, "invalid recovery draft key"),
            Self::Disabled => write!(f, "autosave is disabled"),
        }
    }
}

impl std::error::Error for RecoveryError {}

impl From<io::Error> for RecoveryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Recovery drafts live under `<state>/pho-docs/recovery/<hex-key>/draft`.
#[derive(Clone, Debug)]
pub struct RecoveryStore {
    root: PathBuf,
    limits: RecoveryLimits,
}

impl RecoveryStore {
    pub fn new(state_root: &Path, limits: RecoveryLimits) -> Self {
        Self { root: state_root.join("pho-docs").join("recovery"), limits }
    }

    pub fn key_for_path(path: &Path) -> String {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            hex(&sha256(path.as_os_str().as_bytes()))
        }
        #[cfg(not(unix))]
        {
            let text = path.to_string_lossy();
            hex(&sha256(text.as_bytes()))
        }
    }

    fn valid_key(key: &str) -> bool {
        !key.is_empty() && key.len() <= 128 && key.bytes().all(|b| b.is_ascii_hexdigit())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn limits(&self) -> RecoveryLimits {
        self.limits
    }

    pub fn draft_path(&self, key: &str) -> Option<PathBuf> {
        Self::valid_key(key).then(|| self.root.join(key).join("draft"))
    }

    pub fn total_bytes(&self) -> io::Result<u64> {
        fn walk(dir: &Path, total: &mut u64) -> io::Result<()> {
            let entries = match fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error),
            };
            for entry in entries {
                let entry = entry?;
                let metadata = fs::symlink_metadata(entry.path())?;
                if metadata.file_type().is_symlink() {
                    continue;
                }
                if metadata.is_dir() {
                    walk(&entry.path(), total)?;
                } else if metadata.is_file() {
                    *total = total.saturating_add(metadata.len());
                }
            }
            Ok(())
        }
        let mut total = 0;
        walk(&self.root, &mut total)?;
        Ok(total)
    }

    fn ensure_dir(&self, path: &Path) -> io::Result<()> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {}
            Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidInput, "recovery path is not a directory")),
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

    /// Writes/replaces a draft only when autosave is enabled and both caps allow it. Never
    /// evicts another draft when the total cap is reached.
    pub fn write_draft(&self, key: &str, bytes: &[u8], autosave_enabled: bool) -> Result<PathBuf, RecoveryError> {
        if !autosave_enabled {
            return Err(RecoveryError::Disabled);
        }
        let Some(path) = self.draft_path(key) else { return Err(RecoveryError::InvalidKey) };
        let requested = bytes.len() as u64;
        if requested > self.limits.per_draft {
            return Err(RecoveryError::CapExceeded { requested, limit: self.limits.per_draft, total: self.total_bytes()? });
        }
        let existing = fs::symlink_metadata(&path).ok().filter(|meta| meta.is_file() && !meta.file_type().is_symlink()).map_or(0, |meta| meta.len());
        let total = self.total_bytes()?.saturating_sub(existing).saturating_add(requested);
        if total > self.limits.total {
            return Err(RecoveryError::CapExceeded { requested, limit: self.limits.total, total });
        }
        let dir = path.parent().ok_or(RecoveryError::InvalidKey)?;
        if let Some(base) = self.root.parent() {
            self.ensure_dir(base)?;
        }
        self.ensure_dir(&self.root)?;
        self.ensure_dir(dir)?;
        // Remove only this app's stale draft temp files before counting/writing new drafts.
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(".draft-") && name.ends_with(".tmp") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let (tmp, mut file) = create_temp_file(dir, "draft")?;
        let result = (|| -> io::Result<()> {
            file.write_all(bytes)?;
            sync_file(&file)?;
            drop(file);
            fs::rename(&tmp, &path)?;
            sync_parent_dir(dir)?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&tmp);
            return Err(RecoveryError::Io(error));
        }
        Ok(path)
    }

    /// Reads one draft through no-follow open, bounded by the per-draft cap and caller cap.
    pub fn read_draft(&self, key: &str, max_bytes: u64) -> Result<Option<Vec<u8>>, RecoveryError> {
        let Some(path) = self.draft_path(key) else { return Err(RecoveryError::InvalidKey) };
        let limit = max_bytes.min(self.limits.per_draft);
        match crate::fs_safe::read_small_regular(&path, limit) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(RecoveryError::Io(error)),
        }
    }

    /// Removes one draft after a successful save or explicit discard. Missing drafts are ignored.
    pub fn clear_draft(&self, key: &str) -> io::Result<()> {
        let Some(path) = self.draft_path(key) else { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid draft key")) };
        match fs::remove_file(&path) {
            Ok(()) => {
                if let Some(dir) = path.parent() {
                    let _ = fs::remove_dir(dir);
                }
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// A missing regular draft is not evidence that its identity is free. Only
    /// positively absent directory entries authorize seed reuse or cleanup.
    /// Uncertain per-key occupants reserve the key; a malformed shared root
    /// or an I/O error fails closed instead of making New skip forever.
    pub fn draft_absence_verified(&self, key: &str) -> Result<bool, RecoveryError> {
        let path = self.draft_path(key).ok_or(RecoveryError::InvalidKey)?;
        let base = self.root.parent().ok_or(RecoveryError::InvalidKey)?;
        let state = base.parent().ok_or(RecoveryError::InvalidKey)?;
        for dir in [state, base, self.root.as_path()] {
            match fs::symlink_metadata(dir) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidInput, "recovery root is not a plain directory").into()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
                Err(error) => return Err(error.into()),
            }
        }
        let key_dir = path.parent().ok_or(RecoveryError::InvalidKey)?;
        match fs::symlink_metadata(key_dir) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
            Err(error) => return Err(error.into()),
        }
        match fs::symlink_metadata(path) {
            Ok(_) => Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
            Err(error) => Err(error.into()),
        }
    }

    pub fn draft_exists(&self, key: &str) -> bool {
        self.draft_path(key).is_some_and(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && !meta.file_type().is_symlink()))
    }
}

/// Stops auto-reopen after two consecutive core crashes; caller must ask the user/do a fresh open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrashBreaker {
    consecutive: u8,
    limit: u8,
}

impl Default for CrashBreaker {
    fn default() -> Self {
        Self { consecutive: 0, limit: 2 }
    }
}

impl CrashBreaker {
    pub fn new(limit: u8) -> Self {
        Self { consecutive: 0, limit: limit.max(1) }
    }

    pub fn consecutive(&self) -> u8 {
        self.consecutive
    }

    pub fn auto_reopen_allowed(&self) -> bool {
        self.consecutive < self.limit
    }

    /// Returns whether automatic reopening is allowed after this crash.
    pub fn record_crash(&mut self) -> bool {
        self.consecutive = self.consecutive.saturating_add(1);
        self.auto_reopen_allowed()
    }

    pub fn reset(&mut self) {
        self.consecutive = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let serial = std::process::id().to_string();
            let path = std::env::temp_dir().join(format!("pho-docs-recovery-test-{name}-{serial}-{}", crate::fs_safe::random_token()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap_or_else(|error| panic!("temp: {error}"));
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn drafts_obey_caps_and_never_evict() {
        let temp = Temp::new("caps");
        let store = RecoveryStore::new(&temp.0, RecoveryLimits { per_draft: 10, total: 15 });
        let path = store.write_draft("aa", b"1234567890", true).unwrap_or_else(|error| panic!("draft: {error}"));
        assert!(path.exists());
        assert!(matches!(store.write_draft("bb", b"123456", true), Err(RecoveryError::CapExceeded { .. })));
        assert!(store.draft_exists("aa"));
        assert!(!store.draft_exists("bb"));
        assert!(matches!(store.write_draft("cc", b"12345678901", true), Err(RecoveryError::CapExceeded { .. })));
        assert!(matches!(store.write_draft("aa", b"x", false), Err(RecoveryError::Disabled)));
        assert!(store.draft_exists("aa"));
    }

    #[test]
    fn clear_only_explicit_and_crash_breaker_stops_after_two() {
        let temp = Temp::new("clear");
        let store = RecoveryStore::new(&temp.0, RecoveryLimits { per_draft: 100, total: 1000 });
        store.write_draft("ab", b"data", true).unwrap_or_else(|error| panic!("draft: {error}"));
        store.clear_draft("ab").unwrap_or_else(|error| panic!("clear: {error}"));
        assert!(!store.draft_exists("ab"));
        let mut breaker = CrashBreaker::default();
        assert!(breaker.record_crash());
        assert!(!breaker.record_crash());
        assert!(!breaker.auto_reopen_allowed());
        breaker.reset();
        assert!(breaker.auto_reopen_allowed());
        assert!(store.draft_path("../bad").is_none());
    }
}
