//! Local single-instance handoff channel (Linux Unix domain socket in `<state>/pho-docs/`).
//!
//! Security: socket lives in a 0700 dir, mode 0600, owner must match the current euid, symlinks
//! and non-sockets are refused, frames are bounded before allocation, paths are absolute/UTF-8/
//! regular with no symlink ancestor and never inside `<state>/pho-docs` or
//! `<state>/pho-docs-new`. No network, no shell,
//! no unsafe; unsupported platforms compile without this module.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use pho_docs_protocol::{HandoffRequest, MAX_HANDOFF_BYTES, encode_handoff};

const SOCKET_NAME: &str = "handoff.sock";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(400);
const IO_TIMEOUT: Duration = Duration::from_millis(300);
const MAX_PATHS: usize = 32;
const MAX_PATH_BYTES: usize = 4096;
const MAX_PENDING: usize = 8;

#[derive(Debug)]
pub enum HandoffError {
    NoServer,
    AlreadyRunning,
    UnsafePath(String),
    InvalidData(String),
    TooLarge(String),
    Io(io::Error),
}

impl std::fmt::Display for HandoffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoServer => write!(f, "no running handoff server"),
            Self::AlreadyRunning => write!(f, "another handoff server is already running"),
            Self::UnsafePath(message) => write!(f, "unsafe handoff path: {message}"),
            Self::InvalidData(message) => write!(f, "invalid handoff data: {message}"),
            Self::TooLarge(message) => write!(f, "handoff frame too large: {message}"),
            Self::Io(error) => write!(f, "handoff io error: {error}"),
        }
    }
}
impl std::error::Error for HandoffError {}
impl From<io::Error> for HandoffError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug)]
pub struct HandoffEvent {
    pub paths: Vec<PathBuf>,
    pub error: Option<String>,
}

struct PendingConnection {
    stream: UnixStream,
    buffer: Vec<u8>,
    deadline: Instant,
}

/// Linux-only handoff server. `current_uid` fails closed if `/proc/self` is unavailable.
pub struct HandoffServer {
    socket: PathBuf,
    state_dir: PathBuf,
    listener: UnixListener,
    dev: u64,
    ino: u64,
    pending: Vec<PendingConnection>,
}

fn current_uid() -> Result<u32, HandoffError> {
    fs::metadata("/proc/self")
        .map(|metadata| metadata.uid())
        .map_err(|error| HandoffError::UnsafePath(format!("cannot determine current uid: {error}")))
}

pub fn socket_path(state_root: &Path) -> PathBuf {
    state_root.join("pho-docs").join(SOCKET_NAME)
}

fn state_dir(state_root: &Path) -> Result<PathBuf, HandoffError> {
    if !state_root.is_absolute() {
        return Err(HandoffError::UnsafePath("state root must be absolute".into()));
    }
    for component in state_root.components() {
        if matches!(component, Component::CurDir | Component::ParentDir) {
            return Err(HandoffError::UnsafePath("state root contains ./..".into()));
        }
    }
    fs::create_dir_all(state_root)?;
    let dir = state_root.join("pho-docs");
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => return Err(HandoffError::UnsafePath("state dir is not a plain directory".into())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(create_error) if create_error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(create_error) => return Err(create_error.into()),
        },
        Err(error) => return Err(error.into()),
    }
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return Err(HandoffError::UnsafePath("state dir is not a plain directory".into()));
    }
    if meta.uid() != current_uid()? {
        return Err(HandoffError::UnsafePath("state dir has wrong owner".into()));
    }
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    Ok(dir)
}

fn validate_socket(path: &Path, require_exists: bool) -> Result<bool, HandoffError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound && !require_exists => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(HandoffError::NoServer),
        Err(error) => return Err(error.into()),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
        return Err(HandoffError::UnsafePath("handoff socket is a symlink or not a socket".into()));
    }
    if meta.uid() != current_uid()? {
        return Err(HandoffError::UnsafePath("handoff socket has wrong owner".into()));
    }
    if meta.permissions().mode() & 0o777 != 0o600 {
        return Err(HandoffError::UnsafePath("handoff socket mode must be 0600".into()));
    }
    Ok(true)
}

fn validate_document_path(path: &Path, state_root: &Path) -> Result<PathBuf, HandoffError> {
    if !path.is_absolute() {
        return Err(HandoffError::UnsafePath("path must be absolute".into()));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) | Component::Normal(_) => clean.push(component.as_os_str()),
            Component::CurDir | Component::ParentDir => return Err(HandoffError::UnsafePath("path contains ./..".into())),
        }
    }
    if ["pho-docs", "pho-docs-new"].iter().any(|name| clean.starts_with(state_root.join(name))) {
        return Err(HandoffError::UnsafePath("path is inside the state directory".into()));
    }
    if clean.to_str().is_none() {
        return Err(HandoffError::UnsafePath("path is not valid UTF-8".into()));
    }
    let raw = clean.as_os_str();
    use std::os::unix::ffi::OsStrExt;
    if raw.len() > MAX_PATH_BYTES || raw.as_bytes().contains(&0) {
        return Err(HandoffError::InvalidData("path length or NUL is invalid".into()));
    }
    let extension = clean.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase);
    if !matches!(extension.as_deref(), Some("odt" | "docx" | "rtf" | "txt")) {
        return Err(HandoffError::UnsafePath("unsupported document extension".into()));
    }
    let mut cursor = PathBuf::new();
    for component in clean.components() {
        cursor.push(component.as_os_str());
        let meta = fs::symlink_metadata(&cursor).map_err(|error| HandoffError::UnsafePath(format!("path component is inaccessible: {error}")))?;
        if meta.file_type().is_symlink() {
            return Err(HandoffError::UnsafePath("path contains a symlink component".into()));
        }
        if cursor != clean && !meta.is_dir() {
            return Err(HandoffError::UnsafePath("path parent is not a directory".into()));
        }
        if cursor == clean && !meta.is_file() {
            return Err(HandoffError::UnsafePath("path is not a regular file".into()));
        }
    }
    Ok(clean)
}

fn validate_paths(state_root: &Path, paths: &[PathBuf]) -> Result<Vec<PathBuf>, HandoffError> {
    if paths.is_empty() || paths.len() > MAX_PATHS {
        return Err(HandoffError::InvalidData("path count is out of range".into()));
    }
    paths.iter().map(|path| validate_document_path(path, state_root)).collect()
}

fn finish_handoff_payload(payload: &[u8], state_root: &Path) -> Result<Vec<PathBuf>, HandoffError> {
    let request = pho_docs_protocol::decode_handoff(payload).map_err(|error| HandoffError::InvalidData(error.to_string()))?;
    if request.protocol != pho_docs_protocol::HANDOFF_PROTOCOL_VERSION {
        return Err(HandoffError::InvalidData("handoff protocol mismatch".into()));
    }
    if request.client.is_empty() || request.client.len() > 64 {
        return Err(HandoffError::InvalidData("invalid handoff client".into()));
    }
    if request.paths.len() > MAX_PATHS {
        return Err(HandoffError::InvalidData("too many handoff paths".into()));
    }
    let paths: Vec<PathBuf> = request.paths.iter().map(PathBuf::from).collect();
    validate_paths(state_root, &paths)
}

impl HandoffServer {
    pub fn bind(state_root: &Path) -> Result<Self, HandoffError> {
        let dir = state_dir(state_root)?;
        let uid = current_uid()?;
        let lock_path = dir.join("handoff.lock");
        let lock_file = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(&lock_path)?;
        let lock_meta = lock_file.metadata()?;
        let lock_path_meta = fs::symlink_metadata(&lock_path)?;
        if lock_path_meta.file_type().is_symlink()
            || !lock_path_meta.is_file()
            || lock_meta.dev() != lock_path_meta.dev()
            || lock_meta.ino() != lock_path_meta.ino()
        {
            return Err(HandoffError::UnsafePath("handoff lock is not a plain file".into()));
        }
        if lock_meta.uid() != uid {
            return Err(HandoffError::UnsafePath("handoff lock has wrong owner".into()));
        }
        fs::set_permissions(&lock_path, fs::Permissions::from_mode(0o600))?;
        lock_file.lock()?;
        let _lock = lock_file;
        let socket = dir.join(SOCKET_NAME);
        if validate_socket(&socket, false)? {
            match UnixStream::connect(&socket) {
                Ok(_) => return Err(HandoffError::AlreadyRunning),
                Err(error) if matches!(error.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound | io::ErrorKind::TimedOut) => {
                    match fs::remove_file(&socket) {
                        Ok(()) => {}
                        Err(remove_error) if remove_error.kind() == io::ErrorKind::NotFound => {}
                        Err(remove_error) => return Err(remove_error.into()),
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        let listener = match UnixListener::bind(&socket) {
            Ok(listener) => listener,
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => return Err(HandoffError::AlreadyRunning),
            Err(error) => return Err(error.into()),
        };
        if let Err(error) = fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&socket);
            return Err(error.into());
        }
        let meta = fs::symlink_metadata(&socket)?;
        if !meta.file_type().is_socket() || meta.permissions().mode() & 0o777 != 0o600 {
            let _ = fs::remove_file(&socket);
            return Err(HandoffError::UnsafePath("new handoff socket failed mode/type check".into()));
        }
        if meta.uid() != uid {
            let _ = fs::remove_file(&socket);
            return Err(HandoffError::UnsafePath("new handoff socket has wrong owner".into()));
        }
        listener.set_nonblocking(true)?;
        Ok(Self { socket, state_dir: state_root.to_path_buf(), listener, dev: meta.dev(), ino: meta.ino(), pending: Vec::new() })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket
    }

    /// Non-blocking accept/read poll. Connections buffer incrementally with a bounded deadline;
    /// nothing blocks the UI thread and at most [`MAX_PENDING`] clients are tracked.
    pub fn poll(&mut self) -> Vec<HandoffEvent> {
        let mut events = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if self.pending.len() >= MAX_PENDING {
                        events.push(HandoffEvent { paths: Vec::new(), error: Some("too many pending handoff connections".into()) });
                        continue;
                    }
                    if let Err(error) = stream.set_nonblocking(true) {
                        events.push(HandoffEvent { paths: Vec::new(), error: Some(HandoffError::Io(error).to_string()) });
                        continue;
                    }
                    self.pending.push(PendingConnection { stream, buffer: Vec::new(), deadline: Instant::now() + IO_TIMEOUT });
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    events.push(HandoffEvent { paths: Vec::new(), error: Some(HandoffError::Io(error).to_string()) });
                    break;
                }
            }
        }
        let mut remaining = Vec::with_capacity(self.pending.len());
        for mut pending in self.pending.drain(..) {
            let mut chunk = [0_u8; 4096];
            let mut closed = false;
            loop {
                match pending.stream.read(&mut chunk) {
                    Ok(0) => {
                        if !pending.buffer.is_empty() {
                            events.push(HandoffEvent { paths: Vec::new(), error: Some("truncated handoff frame".into()) });
                        }
                        closed = true;
                        break;
                    }
                    Ok(read) => {
                        if pending.buffer.len().saturating_add(read) > MAX_HANDOFF_BYTES + 4 {
                            events.push(HandoffEvent { paths: Vec::new(), error: Some("handoff frame exceeds cap".into()) });
                            closed = true;
                            break;
                        }
                        pending.buffer.extend_from_slice(&chunk[..read]);
                        if pending.buffer.len() >= 4 {
                            let length = u32::from_be_bytes([pending.buffer[0], pending.buffer[1], pending.buffer[2], pending.buffer[3]]) as usize;
                            if length == 0 || length > MAX_HANDOFF_BYTES {
                                events.push(HandoffEvent { paths: Vec::new(), error: Some("handoff frame length exceeds cap".into()) });
                                closed = true;
                                break;
                            }
                            if pending.buffer.len() >= 4 + length {
                                match finish_handoff_payload(&pending.buffer[4..4 + length], &self.state_dir) {
                                    Ok(paths) => events.push(HandoffEvent { paths, error: None }),
                                    Err(error) => events.push(HandoffEvent { paths: Vec::new(), error: Some(error.to_string()) }),
                                }
                                closed = true;
                                break;
                            }
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => {
                        events.push(HandoffEvent { paths: Vec::new(), error: Some(HandoffError::Io(error).to_string()) });
                        closed = true;
                        break;
                    }
                }
            }
            if !closed {
                if Instant::now() >= pending.deadline {
                    events.push(HandoffEvent { paths: Vec::new(), error: Some("handoff connection timed out".into()) });
                } else {
                    remaining.push(pending);
                }
            }
        }
        self.pending = remaining;
        events
    }
}

impl Drop for HandoffServer {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.socket)
            && meta.file_type().is_socket()
            && meta.dev() == self.dev
            && meta.ino() == self.ino
        {
            let _ = fs::remove_file(&self.socket);
        }
    }
}

/// Sends document paths to an already-running UI process. Returns `NoServer` when stale/absent.
pub fn send_handoff(state_root: &Path, paths: &[PathBuf]) -> Result<(), HandoffError> {
    let state_root = if state_root.is_absolute() { state_root.to_path_buf() } else { std::env::current_dir()?.join(state_root) };
    let clean = validate_paths(&state_root, paths)?;
    let socket = socket_path(&state_root);
    if !validate_socket(&socket, true)? {
        return Err(HandoffError::NoServer);
    }
    let mut stream = match UnixStream::connect(&socket) {
        Ok(stream) => stream,
        Err(error) if matches!(error.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound | io::ErrorKind::TimedOut) => {
            return Err(HandoffError::NoServer);
        }
        Err(error) => return Err(error.into()),
    };
    stream.set_write_timeout(Some(CONNECT_TIMEOUT))?;
    let request = HandoffRequest {
        protocol: pho_docs_protocol::HANDOFF_PROTOCOL_VERSION,
        client: "pho-docs/ui".into(),
        paths: clean.iter().filter_map(|path| path.to_str().map(ToOwned::to_owned)).collect(),
    };
    let bytes = encode_handoff(&request).map_err(|error| HandoffError::TooLarge(error.to_string()))?;
    stream.write_all(&bytes)?;
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(())
}
