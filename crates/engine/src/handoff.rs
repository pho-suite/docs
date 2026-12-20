//! Local single-instance handoff channel (Unix domain socket in `<state>/pho-docs/`).
//!
//! Security: socket lives in a 0700 dir, mode 0600, owner is the current user, symlinks and
//! non-sockets are refused, frames are bounded before allocation, paths are absolute/lexical/
//! regular (not symlinks), and never inside `<state>/pho-docs`. No network, no shell, no unsafe.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use pho_docs_protocol::{HandoffRequest, MAX_HANDOFF_BYTES, encode_handoff};

const SOCKET_NAME: &str = "handoff.sock";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(400);
const IO_TIMEOUT: Duration = Duration::from_millis(300);
const MAX_PATHS: usize = 32;
const MAX_PATH_BYTES: usize = 4096;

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

pub struct HandoffEvent {
    pub paths: Vec<PathBuf>,
    pub error: Option<String>,
}

pub struct HandoffServer {
    socket: PathBuf,
    state_dir: PathBuf,
    listener: UnixListener,
    dev: u64,
    ino: u64,
}

fn current_uid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|metadata| metadata.uid())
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
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(&dir)?;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
        Err(error) => return Err(error.into()),
    }
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return Err(HandoffError::UnsafePath("state dir is not a plain directory".into()));
    }
    if let Some(uid) = current_uid()
        && meta.uid() != uid
    {
        return Err(HandoffError::UnsafePath("state dir has wrong owner".into()));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(HandoffError::UnsafePath("state dir permissions are too broad".into()));
    }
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
    if let Some(uid) = current_uid()
        && meta.uid() != uid
    {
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
    let state = state_root.join("pho-docs");
    if clean.starts_with(&state) {
        return Err(HandoffError::UnsafePath("path is inside the state directory".into()));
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
    let meta = fs::symlink_metadata(&clean).map_err(|error| HandoffError::UnsafePath(format!("path is not a regular file: {error}")))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(HandoffError::UnsafePath("path is a symlink or not a regular file".into()));
    }
    Ok(clean)
}

fn validate_paths(state_root: &Path, paths: &[PathBuf]) -> Result<Vec<PathBuf>, HandoffError> {
    if paths.is_empty() || paths.len() > MAX_PATHS {
        return Err(HandoffError::InvalidData("path count is out of range".into()));
    }
    paths.iter().map(|path| validate_document_path(path, state_root)).collect()
}

fn read_exact_limited(stream: &mut UnixStream, buf: &mut [u8]) -> Result<(), HandoffError> {
    stream.read_exact(buf).map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof || error.kind() == io::ErrorKind::WouldBlock || error.kind() == io::ErrorKind::TimedOut {
            HandoffError::InvalidData("truncated or timed-out handoff frame".into())
        } else {
            HandoffError::Io(error)
        }
    })
}

fn read_handoff(stream: &mut UnixStream, state_root: &Path) -> Result<Option<Vec<PathBuf>>, HandoffError> {
    let mut header = [0_u8; 4];
    let mut read = 0_usize;
    while read < header.len() {
        match stream.read(&mut header[read..]) {
            Ok(0) if read == 0 => return Ok(None),
            Ok(0) => return Err(HandoffError::InvalidData("truncated handoff header".into())),
            Ok(n) => read += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(HandoffError::InvalidData(format!("handoff read failed: {error}")));
            }
        }
    }
    let length = u32::from_be_bytes(header) as usize;
    if length == 0 || length > MAX_HANDOFF_BYTES {
        return Err(HandoffError::TooLarge(format!("frame length {length} exceeds cap {MAX_HANDOFF_BYTES}")));
    }
    let mut payload = vec![0_u8; length];
    read_exact_limited(stream, &mut payload)?;
    let request = pho_docs_protocol::decode_handoff(&payload).map_err(|error| HandoffError::InvalidData(error.to_string()))?;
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
    validate_paths(state_root, &paths).map(Some)
}

impl HandoffServer {
    pub fn bind(state_root: &Path) -> Result<Self, HandoffError> {
        let dir = state_dir(state_root)?;
        let socket = dir.join(SOCKET_NAME);
        if validate_socket(&socket, false)? {
            match UnixStream::connect(&socket) {
                Ok(_) => return Err(HandoffError::AlreadyRunning),
                Err(error) if matches!(error.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound | io::ErrorKind::TimedOut) => {
                    fs::remove_file(&socket)?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        let listener = UnixListener::bind(&socket)?;
        if let Err(error) = fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&socket);
            return Err(error.into());
        }
        let meta = fs::symlink_metadata(&socket)?;
        if !meta.file_type().is_socket() || meta.permissions().mode() & 0o777 != 0o600 {
            let _ = fs::remove_file(&socket);
            return Err(HandoffError::UnsafePath("new handoff socket failed mode/type check".into()));
        }
        if let Some(uid) = current_uid()
            && meta.uid() != uid
        {
            let _ = fs::remove_file(&socket);
            return Err(HandoffError::UnsafePath("new handoff socket has wrong owner".into()));
        }
        listener.set_nonblocking(true)?;
        Ok(Self { socket, state_dir: state_root.to_path_buf(), listener, dev: meta.dev(), ino: meta.ino() })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket
    }

    /// Non-blocking accept loop; each connection is read with a short timeout and bounded frame.
    pub fn poll(&self) -> Vec<HandoffEvent> {
        let mut events = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                    match read_handoff(&mut stream, &self.state_dir) {
                        Ok(Some(paths)) => events.push(HandoffEvent { paths, error: None }),
                        Ok(None) => {}
                        Err(error) => events.push(HandoffEvent { paths: Vec::new(), error: Some(error.to_string()) }),
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    events.push(HandoffEvent { paths: Vec::new(), error: Some(HandoffError::Io(error).to_string()) });
                    break;
                }
            }
        }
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
        paths: clean.iter().map(|path| path.to_string_lossy().into_owned()).collect(),
    };
    let bytes = encode_handoff(&request).map_err(|error| HandoffError::TooLarge(error.to_string()))?;
    stream.write_all(&bytes)?;
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(())
}
