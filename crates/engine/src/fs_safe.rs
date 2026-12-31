//! Safe filesystem primitives for document open/copy/publish and baselines.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::hash::Sha256;

#[cfg(target_os = "linux")]
pub(crate) const O_NOFOLLOW: i32 = 0o400000;
#[cfg(target_os = "linux")]
pub(crate) const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "linux")]
pub(crate) const O_CLOEXEC: i32 = 0o2000000;
#[cfg(target_os = "linux")]
pub(crate) const O_DIRECTORY: i32 = 0o200000;

#[cfg(not(target_os = "linux"))]
pub(crate) const O_NOFOLLOW: i32 = 0;
#[cfg(not(target_os = "linux"))]
pub(crate) const O_NONBLOCK: i32 = 0;
#[cfg(not(target_os = "linux"))]
pub(crate) const O_CLOEXEC: i32 = 0;
#[cfg(not(target_os = "linux"))]
pub(crate) const O_DIRECTORY: i32 = 0;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    pub len: u64,
    pub dev: u64,
    pub ino: u64,
    pub mode: u32,
    pub mtime_sec: i64,
    pub mtime_nsec: i64,
    pub ctime_sec: i64,
    pub ctime_nsec: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Baseline {
    pub identity: FileIdentity,
    pub hash: [u8; 32],
}

pub(crate) fn identity(metadata: &Metadata) -> FileIdentity {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        FileIdentity {
            len: metadata.len(),
            dev: metadata.dev(),
            ino: metadata.ino(),
            mode: metadata.mode(),
            mtime_sec: metadata.mtime(),
            mtime_nsec: metadata.mtime_nsec(),
            ctime_sec: metadata.ctime(),
            ctime_nsec: metadata.ctime_nsec(),
        }
    }
    #[cfg(not(unix))]
    {
        FileIdentity { len: metadata.len(), dev: 0, ino: 0, mode: 0, mtime_sec: 0, mtime_nsec: 0, ctime_sec: 0, ctime_nsec: 0 }
    }
}

/// Opens `path` without following a final symlink, non-blocking, close-on-exec. Fail closed on
/// platforms where these flags are not implemented (Linux is the P2 target).
pub fn open_nofollow(path: &Path) -> io::Result<File> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = OpenOptions::new();
        options.read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
        options.open(path)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        Err(io::Error::new(io::ErrorKind::Unsupported, "no-follow open is not implemented on this platform"))
    }
}

pub(crate) fn file_identity(metadata: &Metadata) -> FileIdentity {
    identity(metadata)
}

pub(crate) fn read_and_hash(file: &mut File, max_bytes: u64) -> io::Result<([u8; 32], u64)> {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 65536];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total = total.checked_add(read as u64).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "file size overflow"))?;
        if total > max_bytes {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds size cap"));
        }
        hasher.update(&buffer[..read]);
    }
    Ok((hasher.finish(), total))
}

pub(crate) fn copy_and_hash(input: &mut File, output: &mut impl Write, max_bytes: u64) -> io::Result<([u8; 32], u64)> {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 65536];
    let mut total = 0_u64;
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total = total.checked_add(read as u64).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "file size overflow"))?;
        if total > max_bytes {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds size cap"));
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
    }
    Ok((hasher.finish(), total))
}

/// Records the baseline identity+hash for an existing regular file.
pub fn baseline_for_path(path: &Path, max_bytes: u64) -> io::Result<Baseline> {
    let mut file = open_nofollow(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"));
    }
    if metadata.len() > max_bytes {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds size cap"));
    }
    let identity = identity(&metadata);
    let (hash, _) = read_and_hash(&mut file, max_bytes)?;
    Ok(Baseline { identity, hash })
}

/// Verifies a destination still matches its baseline. Any open/symlink/regular/identity/hash
/// mismatch returns `Ok(false)`; callers refuse the change.
pub fn verify_baseline(path: &Path, baseline: &Baseline, max_bytes: u64) -> io::Result<bool> {
    let mut file = match open_nofollow(path) {
        Ok(file) => file,
        Err(_) => return Ok(false),
    };
    let metadata = match file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => return Ok(false),
    };
    if !metadata.is_file() || identity(&metadata) != baseline.identity {
        return Ok(false);
    }
    match read_and_hash(&mut file, max_bytes) {
        Ok((hash, _)) => Ok(hash == baseline.hash),
        Err(_) => Ok(false),
    }
}

pub(crate) fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(O_NOFOLLOW | O_CLOEXEC);
    }
    options.open(path)
}

pub(crate) fn create_temp_file(dir: &Path, prefix: &str) -> io::Result<(PathBuf, File)> {
    for _ in 0..16 {
        let serial = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".{prefix}-{}-{serial}.tmp", std::process::id()));
        match create_private_file(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "could not allocate temp file"))
}

pub(crate) fn sync_parent_dir(dir: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    }
    let dir = options.open(dir)?;
    dir.sync_all()
}

pub(crate) fn sync_file(file: &File) -> io::Result<()> {
    file.sync_all()
}

/// Outcome after a successful namespace operation.
pub(crate) enum DirectorySync {
    Confirmed,
    Unconfirmed(io::Error),
}

/// Publishes `temp` to `dest`: hard-link no-replace for new destinations; atomic rename replace
/// only after the caller's baseline check for overwrites. Copies mode bits from `mode_from` on
/// overwrite where possible (owner/ACL are OS-dependent; documented limitation).
/// An Err means namespace publication did not return success. Once rename/link
/// succeeds, preserve that distinct outcome even if directory durability fails.
pub(crate) fn publish_file(temp: &Path, dest: &Path, overwrite: bool, mode_from: Option<&Metadata>) -> io::Result<DirectorySync> {
    publish_file_with_sync(temp, dest, overwrite, mode_from, sync_parent_dir)
}

fn publish_file_with_sync(
    temp: &Path,
    dest: &Path,
    overwrite: bool,
    mode_from: Option<&Metadata>,
    sync: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<DirectorySync> {
    let parent = dest.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "destination has no parent"))?;
    if overwrite {
        if let Some(metadata) = mode_from {
            fs::set_permissions(temp, metadata.permissions())?;
        }
        fs::rename(temp, dest)?;
    } else {
        fs::hard_link(temp, dest)?;
        let _ = fs::remove_file(temp);
    }
    Ok(match sync(parent) {
        Ok(()) => DirectorySync::Confirmed,
        Err(error) => DirectorySync::Unconfirmed(error),
    })
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) fn publish_file_with_failed_dir_sync(
    temp: &Path,
    dest: &Path,
    overwrite: bool,
    mode_from: Option<&Metadata>,
) -> io::Result<DirectorySync> {
    publish_file_with_sync(temp, dest, overwrite, mode_from, |_| Err(io::Error::from_raw_os_error(5)))
}

pub(crate) fn read_small_regular(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut file = open_nofollow(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > max_bytes {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a regular file or over cap"));
    }
    let mut data = Vec::new();
    let (_, total) = copy_and_hash(&mut file, &mut VecWriter(&mut data), max_bytes)?;
    if total != metadata.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file size changed while reading"));
    }
    Ok(data)
}

struct VecWriter<'a>(&'a mut Vec<u8>);

impl Write for VecWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn random_token() -> u64 {
    TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
}
