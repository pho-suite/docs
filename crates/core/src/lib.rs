#![forbid(unsafe_code)]
//! Supervisor for the C++ `pho-docs-core` LibreOfficeKit bridge.
//!
//! The supervisor owns the child process group, builds a scrubbed allowlist environment,
//! creates per-instance session/profile directories, starts the bridge with an explicit
//! `-env:UserInstallation` URL and performs the length-framed JSON handshake. It never invokes a
//! shell: argv is fixed (`--lo-program`, `--session-dir`, `-env:UserInstallation=...`) and the
//! bridge path must be a regular executable file.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use pho_docs_protocol::{BridgeRequest, BridgeResponse, Frame, FrameKind, PROTOCOL_VERSION, ProtocolError, read_frame, write_frame};

/// Environment variables passed from the parent (if present); every other parent variable is dropped.
pub const ALLOWLIST_ENV: [&str; 5] = ["PATH", "LANG", "LC_ALL", "LC_CTYPE", "TZ"];
/// Variables owned by the supervisor and pinned into the session directory.
pub const PINNED_DIR_ENV: [&str; 7] = ["HOME", "TMPDIR", "TEMP", "TMP", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"];
/// Application-font-only switch required by decision A6.
pub const SAL_FONT_ENV: &str = "SAL_NON_APPLICATION_FONT_USE";
/// Requested Linux sandbox mode; the bridge always fails closed if it cannot install it.
pub const SANDBOX_ENV: &str = "PHO_DOCS_SANDBOX";
/// Per-file write cap forwarded to the C++ bridge's `RLIMIT_FSIZE`.
pub const MAX_FILE_ENV: &str = "PHO_DOCS_MAX_FILE_BYTES";
/// Initial Linux RSS cap (2 GiB) before tuning in later performance work.
pub const DEFAULT_MAX_RSS_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Per-file write cap default (1 GiB), leaving margin above the 512 MiB engine document ceiling.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
/// Private runtime session + profile directory quota default (2 GiB).
pub const DEFAULT_SESSION_QUOTA_BYTES: u64 = 2 * 1024 * 1024 * 1024;
#[cfg(target_os = "linux")]
const RESOURCE_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Which supervisor resource cap killed the bridge process group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceViolation {
    /// The Linux `/proc/<pid>/status` `VmRSS` reading exceeded `max_rss_bytes`.
    Memory,
    /// Regular files under the private session/profile directories exceeded `session_quota_bytes`
    /// (or the quota scan hit an unreadable path and failed closed).
    SessionQuota,
}

impl fmt::Display for ResourceViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory => f.write_str("bridge memory limit exceeded"),
            Self::SessionQuota => f.write_str("session directory quota exceeded"),
        }
    }
}

/// Configuration for one bridge instance.
#[derive(Clone, Debug)]
pub struct CoreConfig {
    /// Path to the C++ bridge executable (regular file; no shell).
    pub bridge: PathBuf,
    /// LibreOffice `program/` directory (contains `libmergedlo.so`); its parent supplies the
    /// default `share/fonts/pho-fonts.conf` when `fontconfig` is not explicitly set.
    pub lo_program: PathBuf,
    /// Explicit application-font-only Fontconfig file (A6). When `None`, the supervisor derives
    /// `<lo_program parent>/share/fonts/pho-fonts.conf` and still fails closed if it is missing.
    pub fontconfig: Option<PathBuf>,
    /// State root (`<state>`); session/profile directories are created under `<state>/pho-docs/`.
    pub state_root: PathBuf,
    /// Opaque instance id (ASCII alphanumerics, `-`, `_`, `.`; no path separators).
    pub session_id: String,
    /// Bound for the bridge handshake and shutdown replies.
    pub timeout: Duration,
    /// Linux RSS monitor cap in bytes; the supervisor kills the core process group (never the UI).
    pub max_rss_bytes: u64,
    /// Per-file `RLIMIT_FSIZE` cap forwarded to the bridge.
    pub max_file_bytes: u64,
    /// Session-directory regular-file quota monitored by the supervisor.
    pub session_quota_bytes: u64,
}

impl CoreConfig {
    pub fn new(bridge: impl Into<PathBuf>, lo_program: impl Into<PathBuf>, state_root: impl Into<PathBuf>, session_id: impl Into<String>) -> Self {
        Self {
            bridge: bridge.into(),
            lo_program: lo_program.into(),
            fontconfig: None,
            state_root: state_root.into(),
            session_id: session_id.into(),
            timeout: Duration::from_secs(5),
            max_rss_bytes: DEFAULT_MAX_RSS_BYTES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            session_quota_bytes: DEFAULT_SESSION_QUOTA_BYTES,
        }
    }

    /// Overrides the resource caps (values must be non-zero; zero fails closed).
    pub fn with_resource_limits(mut self, max_rss_bytes: u64, max_file_bytes: u64, session_quota_bytes: u64) -> Self {
        self.max_rss_bytes = max_rss_bytes;
        self.max_file_bytes = max_file_bytes;
        self.session_quota_bytes = session_quota_bytes;
        self
    }

    /// Sets an explicit application-font-only Fontconfig path (validated by the supervisor).
    pub fn with_fontconfig(mut self, fontconfig: impl Into<PathBuf>) -> Self {
        self.fontconfig = Some(fontconfig.into());
        self
    }
}

/// Result of a successful bridge handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeInfo {
    pub protocol: u16,
    pub product: String,
    pub version: String,
    pub build_id: String,
    pub lok_ready: bool,
}

impl BridgeInfo {
    /// Validates the hello reply from the bridge.
    pub fn from_response(response: BridgeResponse) -> Result<Self, CoreError> {
        match response {
            BridgeResponse::Hello { protocol, product, version, build_id, lok_ready } => {
                if protocol != PROTOCOL_VERSION {
                    return Err(CoreError::HandshakeRejected(format!("protocol mismatch: bridge {protocol}, expected {PROTOCOL_VERSION}")));
                }
                if product.trim().is_empty() || version.trim().is_empty() || build_id.trim().is_empty() {
                    return Err(CoreError::HandshakeRejected("empty product/version/build id".into()));
                }
                Ok(Self { protocol, product, version, build_id, lok_ready })
            }
            BridgeResponse::Error { code, message } => Err(CoreError::HandshakeRejected(format!("{code}: {message}"))),
            other => Err(CoreError::HandshakeRejected(format!("unexpected reply: {other:?}"))),
        }
    }
}

/// Errors from configuration, process lifecycle or protocol handling.
#[derive(Debug)]
pub enum CoreError {
    Config(String),
    Io(io::Error),
    Protocol(ProtocolError),
    HandshakeTimeout,
    HandshakeRejected(String),
    ProcessExited,
    ShutdownTimeout,
    InvalidBridge(String),
    Signal(String),
    ResourceLimitExceeded(ResourceViolation),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(f, "invalid core configuration: {message}"),
            Self::Io(error) => write!(f, "core io error: {error}"),
            Self::Protocol(error) => write!(f, "core protocol error: {error}"),
            Self::HandshakeTimeout => write!(f, "bridge handshake timed out"),
            Self::HandshakeRejected(message) => write!(f, "bridge handshake rejected: {message}"),
            Self::ProcessExited => write!(f, "bridge process exited"),
            Self::ShutdownTimeout => write!(f, "bridge shutdown timed out"),
            Self::InvalidBridge(message) => write!(f, "invalid bridge: {message}"),
            Self::Signal(message) => write!(f, "could not signal bridge process group: {message}"),
            Self::ResourceLimitExceeded(violation) => write!(f, "core resource limit exceeded: {violation}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Protocol(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for CoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ProtocolError> for CoreError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}

#[cfg(target_os = "linux")]
fn spawn_monitor(
    pid: u32,
    session_dir: PathBuf,
    profile_dir: PathBuf,
    max_rss_bytes: u64,
    session_quota_bytes: u64,
    stop: Arc<AtomicBool>,
    violation: Arc<Mutex<Option<ResourceViolation>>>,
) -> io::Result<JoinHandle<()>> {
    let roots = vec![session_dir, profile_dir];
    thread::Builder::new().name("pho-docs-core-monitor".into()).spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let detected = if process_rss_bytes(pid).is_some_and(|rss| rss > max_rss_bytes) {
                Some(ResourceViolation::Memory)
            } else if !private_bytes(&roots).is_ok_and(|bytes| bytes <= session_quota_bytes) {
                Some(ResourceViolation::SessionQuota)
            } else {
                None
            };
            if let Some(violation_kind) = detected {
                if let Ok(mut slot) = violation.lock()
                    && slot.is_none()
                {
                    *slot = Some(violation_kind);
                }
                // Kill the bridge process group, not the UI. CoreSession reaps and reports it.
                let _ = signal_group(pid, "KILL");
                break;
            }
            thread::sleep(RESOURCE_POLL_INTERVAL);
        }
    })
}

#[cfg(target_os = "linux")]
fn process_rss_bytes(pid: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kb = line.split_whitespace().next()?.parse::<u64>().ok()?;
    Some(kb.saturating_mul(1024))
}

/// Sums regular files under private session/profile roots. Any scan error fails closed so a
/// bridge cannot hide files behind an unreadable directory; symlinks are never followed.
#[cfg(target_os = "linux")]
fn private_bytes(roots: &[PathBuf]) -> io::Result<u64> {
    let mut total = 0_u64;
    let mut pending = roots.to_vec();
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let metadata = match fs::symlink_metadata(entry.path()) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                pending.push(entry.path());
            } else if metadata.is_file() {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    Ok(total)
}

#[cfg(target_os = "linux")]
fn process_exited(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { return true };
    let Some((_, rest)) = stat.rsplit_once(')') else { return true };
    matches!(rest.split_whitespace().next(), Some("Z") | Some("X") | Some("x"))
}

fn is_source_copy(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name();
    let Some(name) = name.to_str() else { return false };
    if !matches!(name, "source.odt" | "source.docx" | "source.rtf" | "source.txt") {
        return false;
    }
    fs::symlink_metadata(entry.path()).is_ok_and(|meta| meta.is_file() && !meta.file_type().is_symlink())
}

fn remove_entry_no_follow(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return fs::remove_file(path);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o700 != 0o700 {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        }
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        remove_entry_no_follow(&entry.path())?;
    }
    fs::remove_dir(path)
}

/// On a quota violation removes non-source private session files and profile contents before a
/// restart so the same over-quota state cannot immediately kill the next core. Source copies
/// (`source.odt|docx|rtf|txt`) are preserved; if a source copy alone exceeds the quota, the
/// 2-crash breaker still stops automatic reopen.
fn clean_private_after_quota(session_dir: &Path, profile_dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(session_dir)? {
        let entry = entry?;
        if !is_source_copy(&entry) {
            remove_entry_no_follow(&entry.path())?;
        }
    }
    for entry in fs::read_dir(profile_dir)? {
        let entry = entry?;
        remove_entry_no_follow(&entry.path())?;
    }
    Ok(())
}

/// A live bridge process with framed stdin/stdout and a background stdout reader.
pub struct CoreSession {
    child: Child,
    pid: u32,
    stdin: Option<ChildStdin>,
    incoming: Receiver<Result<Option<Frame>, ProtocolError>>,
    reader: Option<JoinHandle<()>>,
    info: BridgeInfo,
    timeout: Duration,
    terminated: bool,
    monitor_stop: Arc<AtomicBool>,
    monitor: Option<JoinHandle<()>>,
    violation: Arc<Mutex<Option<ResourceViolation>>>,
    session_dir: PathBuf,
    profile_dir: PathBuf,
}

impl CoreSession {
    /// Spawns the bridge and performs the hello handshake within `config.timeout`.
    ///
    /// On any failure the whole child process group is killed and reaped before returning.
    pub fn start(config: &CoreConfig) -> Result<Self, CoreError> {
        let paths = PreparedPaths::create(config)?;
        let profile_arg = format!("-env:UserInstallation={}", file_url(&paths.profile_dir)?);
        let fontconfig = paths.fontconfig_file()?;
        let mut command = Command::new(&paths.bridge);
        command
            .arg("--lo-program")
            .arg(&paths.lo_program)
            .arg(profile_arg)
            .arg("--session-dir")
            .arg(&paths.session_dir)
            .env_clear()
            .env(SAL_FONT_ENV, "1")
            .env("FONTCONFIG_FILE", &fontconfig)
            .env(MAX_FILE_ENV, config.max_file_bytes.to_string())
            .env("HOME", &paths.session_dir)
            .env("TMPDIR", &paths.session_dir)
            .env("TEMP", &paths.session_dir)
            .env("TMP", &paths.session_dir)
            .env("XDG_CACHE_HOME", paths.session_dir.join("xdg-cache"))
            .env("XDG_CONFIG_HOME", paths.session_dir.join("xdg-config"))
            .env("XDG_DATA_HOME", paths.session_dir.join("xdg-data"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        command.env(SANDBOX_ENV, "required");
        for key in ALLOWLIST_ENV {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn()?;
        let pid = child.id();
        let stdin = match child.stdin.take() {
            Some(stdin) => stdin,
            None => {
                let _ = signal_group(pid, "KILL");
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::Config("bridge stdin unavailable".into()));
            }
        };
        let stdout = match child.stdout.take() {
            Some(stdout) => stdout,
            None => {
                drop(stdin);
                let _ = signal_group(pid, "KILL");
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::Config("bridge stdout unavailable".into()));
            }
        };
        let monitor_stop = Arc::new(AtomicBool::new(false));
        let violation: Arc<Mutex<Option<ResourceViolation>>> = Arc::new(Mutex::new(None));
        #[cfg(target_os = "linux")]
        let monitor: Option<JoinHandle<()>> = match spawn_monitor(
            pid,
            paths.session_dir.clone(),
            paths.profile_dir.clone(),
            config.max_rss_bytes,
            config.session_quota_bytes,
            Arc::clone(&monitor_stop),
            Arc::clone(&violation),
        ) {
            Ok(monitor) => Some(monitor),
            Err(error) => {
                drop(stdin);
                let _ = signal_group(pid, "KILL");
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::Io(error));
            }
        };
        #[cfg(not(target_os = "linux"))]
        let monitor: Option<JoinHandle<()>> = {
            let _ = (pid, config.max_rss_bytes, config.session_quota_bytes, Arc::clone(&monitor_stop), Arc::clone(&violation));
            None
        };
        // Bounded queue: a flooding bridge blocks its own reader thread at the cap instead of
        // growing supervisor memory without limit.
        let (sender, incoming) = mpsc::sync_channel(8);
        let reader = thread::spawn(move || {
            let mut stdout = stdout;
            loop {
                match read_frame(&mut stdout) {
                    Ok(Some(frame)) => {
                        if sender.send(Ok(Some(frame))).is_err() {
                            break;
                        }
                    }
                    Ok(None) => {
                        let _ = sender.send(Ok(None));
                        break;
                    }
                    Err(error) => {
                        let _ = sender.send(Err(error));
                        break;
                    }
                }
            }
        });
        let mut session = Self {
            child,
            pid,
            stdin: Some(stdin),
            incoming,
            reader: Some(reader),
            info: BridgeInfo { protocol: 0, product: String::new(), version: String::new(), build_id: String::new(), lok_ready: false },
            timeout: config.timeout,
            terminated: false,
            monitor_stop,
            monitor,
            violation,
            session_dir: paths.session_dir,
            profile_dir: paths.profile_dir,
        };
        if let Err(error) = session.handshake(config.timeout) {
            let violation = session.resource_violation();
            session.terminate();
            if let Some(violation) = violation {
                return Err(CoreError::ResourceLimitExceeded(violation));
            }
            return Err(error);
        }
        Ok(session)
    }

    /// Returns the resource cap that killed the bridge, if any.
    pub fn resource_violation(&self) -> Option<ResourceViolation> {
        self.violation.lock().ok().and_then(|guard| *guard)
    }

    fn stop_monitor(&mut self) {
        self.monitor_stop.store(true, Ordering::Relaxed);
        if let Some(monitor) = self.monitor.take() {
            let _ = monitor.join();
        }
    }

    fn cleanup_quota_violation(&self) {
        if self.resource_violation() == Some(ResourceViolation::SessionQuota) {
            let _ = clean_private_after_quota(&self.session_dir, &self.profile_dir);
        }
    }

    fn handshake(&mut self, timeout: Duration) -> Result<(), CoreError> {
        let request = BridgeRequest::hello(format!("pho-docs/{}", env!("CARGO_PKG_VERSION")));
        self.send(&Frame::json(&request)?)?;
        let frame = self.recv_timeout(timeout)?.ok_or_else(|| CoreError::HandshakeRejected("bridge closed during handshake".into()))?;
        if frame.kind != FrameKind::Json {
            return Err(CoreError::HandshakeRejected(format!("handshake frame has unexpected kind {:?}", frame.kind)));
        }
        let response: BridgeResponse = frame.decode_json()?;
        self.info = BridgeInfo::from_response(response)?;
        Ok(())
    }

    /// Writes one frame to the bridge and flushes stdin.
    pub fn send(&mut self, frame: &Frame) -> Result<(), CoreError> {
        if let Some(violation) = self.resource_violation() {
            return Err(CoreError::ResourceLimitExceeded(violation));
        }
        let stdin = self.stdin.as_mut().ok_or(CoreError::ProcessExited)?;
        let result = match write_frame(stdin, frame) {
            Ok(()) => stdin.flush().map_err(CoreError::Io),
            Err(error) => Err(CoreError::Protocol(error)),
        };
        if let Some(violation) = self.resource_violation() {
            return Err(CoreError::ResourceLimitExceeded(violation));
        }
        result
    }

    /// Waits for the next frame, up to `timeout`. `Ok(None)` means clean EOF.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<Option<Frame>, CoreError> {
        if let Some(violation) = self.resource_violation() {
            return Err(CoreError::ResourceLimitExceeded(violation));
        }
        let result = match self.incoming.recv_timeout(timeout) {
            Ok(Ok(frame)) => Ok(frame),
            Ok(Err(error)) => Err(CoreError::Protocol(error)),
            Err(RecvTimeoutError::Timeout) => Err(CoreError::HandshakeTimeout),
            Err(RecvTimeoutError::Disconnected) => Err(CoreError::ProcessExited),
        };
        if let Some(violation) = self.resource_violation() {
            return Err(CoreError::ResourceLimitExceeded(violation));
        }
        result
    }

    pub fn info(&self) -> &BridgeInfo {
        &self.info
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn is_running(&mut self) -> Result<bool, CoreError> {
        if self.terminated {
            return Ok(false);
        }
        #[cfg(target_os = "linux")]
        {
            if !process_exited(self.pid) {
                return Ok(true);
            }
            // The direct child is still an unreaped zombie here, so its PID/PGID cannot have been
            // reused yet. Signal the remaining group exactly once, then reap/stop the monitor.
            self.terminated = true;
            let _ = signal_group(self.pid, "KILL");
            self.stop_monitor();
            let _ = self.child.try_wait();
            self.cleanup_quota_violation();
            if let Some(reader) = self.reader.take() {
                drop(reader);
            }
            Ok(false)
        }
        #[cfg(not(target_os = "linux"))]
        {
            if self.child.try_wait()?.is_some() {
                self.terminated = true;
                // No portable unreaped liveness check in std; signal immediately before other work.
                let _ = signal_group(self.pid, "KILL");
                self.stop_monitor();
                self.cleanup_quota_violation();
                if let Some(reader) = self.reader.take() {
                    drop(reader);
                }
                return Ok(false);
            }
            Ok(true)
        }
    }

    /// Sends SIGTERM/SIGKILL to the whole process group, then reaps the direct child.
    pub fn kill_group(&mut self) -> Result<(), CoreError> {
        let result = self.terminate();
        if result { Ok(()) } else { Err(CoreError::Signal(format!("bridge process group {pid} could not be killed", pid = self.pid))) }
    }

    /// Best-effort process-group termination; returns whether the group signal was delivered.
    /// Idempotent: after the child is reaped, Drop never signals the old PID/PGID again.
    fn terminate(&mut self) -> bool {
        self.stop_monitor();
        if self.terminated {
            return true;
        }
        self.terminated = true;
        self.stdin.take();
        let delivered = signal_group(self.pid, "KILL");
        let direct = self.child.kill().is_ok();
        let _ = self.child.wait();
        // Never block on a descendant that escaped the process group while holding stdout open.
        if let Some(reader) = self.reader.take() {
            drop(reader);
        }
        self.cleanup_quota_violation();
        delivered || direct
    }

    /// Sends the shutdown request, waits for `bye`, then kills any remaining process group.
    pub fn shutdown(mut self) -> Result<(), CoreError> {
        let result = self.send(&Frame::json(&BridgeRequest::Shutdown)?);
        if result.is_ok() {
            match self.recv_timeout(self.timeout) {
                Ok(Some(frame)) if frame.kind == FrameKind::Json => match frame.decode_json::<BridgeResponse>() {
                    Ok(BridgeResponse::Bye) => {}
                    Ok(other) => {
                        let _ = self.terminate();
                        return Err(CoreError::HandshakeRejected(format!("unexpected shutdown reply: {other:?}")));
                    }
                    Err(error) => {
                        let _ = self.terminate();
                        return Err(error.into());
                    }
                },
                Ok(Some(_)) => {
                    let _ = self.terminate();
                    return Err(CoreError::HandshakeRejected("shutdown reply is not JSON".into()));
                }
                Ok(None) => {}
                Err(CoreError::HandshakeTimeout) => {
                    let _ = self.terminate();
                    return Err(CoreError::ShutdownTimeout);
                }
                Err(error) => {
                    let _ = self.terminate();
                    return Err(error);
                }
            }
        }
        let _ = self.terminate();
        result
    }
}

impl Drop for CoreSession {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

/// Supervisor that keeps one core session and can restart it after a crash or explicit stop.
pub struct Supervisor {
    config: CoreConfig,
    session: Option<CoreSession>,
}

impl Supervisor {
    pub fn new(config: CoreConfig) -> Self {
        Self { config, session: None }
    }

    pub fn config(&self) -> &CoreConfig {
        &self.config
    }

    pub fn session(&self) -> Option<&CoreSession> {
        self.session.as_ref()
    }

    pub fn session_mut(&mut self) -> Option<&mut CoreSession> {
        self.session.as_mut()
    }

    /// Starts a fresh bridge if there is no live session; returns its handshake info.
    pub fn ensure_running(&mut self) -> Result<&BridgeInfo, CoreError> {
        let running = match self.session.as_mut() {
            Some(session) => session.is_running().unwrap_or(false),
            None => false,
        };
        if !running {
            self.session = None;
            let session = CoreSession::start(&self.config)?;
            self.session = Some(session);
        }
        self.session.as_ref().map(CoreSession::info).ok_or(CoreError::ProcessExited)
    }

    /// Stops the current session (if any) and starts a new one.
    pub fn restart(&mut self) -> Result<&BridgeInfo, CoreError> {
        if let Some(mut session) = self.session.take() {
            session.kill_group()?;
        }
        let session = CoreSession::start(&self.config)?;
        self.session = Some(session);
        self.session.as_ref().map(CoreSession::info).ok_or(CoreError::ProcessExited)
    }

    /// Sends shutdown to the current session and removes it.
    pub fn stop(&mut self) -> Result<(), CoreError> {
        if let Some(session) = self.session.take() {
            session.shutdown()?;
        }
        Ok(())
    }

    /// Kills the current session process group and removes it.
    pub fn kill(&mut self) -> Result<(), CoreError> {
        if let Some(mut session) = self.session.take() {
            session.kill_group()?;
        }
        Ok(())
    }
}

struct PreparedPaths {
    bridge: PathBuf,
    session_dir: PathBuf,
    profile_dir: PathBuf,
    lo_program: PathBuf,
    fontconfig: Option<PathBuf>,
}

impl PreparedPaths {
    fn create(config: &CoreConfig) -> Result<Self, CoreError> {
        validate_session_id(&config.session_id)?;
        let bridge = absolute(&config.bridge)?;
        validate_bridge(&bridge)?;
        if config.lo_program.as_os_str().is_empty() {
            return Err(CoreError::Config("lo_program is empty".into()));
        }
        if config.max_rss_bytes == 0 || config.max_file_bytes == 0 || config.session_quota_bytes == 0 {
            return Err(CoreError::Config("resource limits must be non-zero".into()));
        }
        let lo_program = absolute(&config.lo_program)?;
        let fontconfig = config.fontconfig.as_deref().map(absolute).transpose()?;
        let state_root = absolute(&config.state_root)?;
        let base = state_root.join("pho-docs");
        let session_dir = base.join("session").join(&config.session_id);
        let profile_dir = base.join("lo-profile").join(&config.session_id);
        create_private_dir(&base)?;
        create_private_dir(&session_dir)?;
        create_private_dir(&profile_dir)?;
        write_profile_config(&profile_dir)?;
        for sub in ["xdg-cache", "xdg-config", "xdg-data"] {
            create_private_dir(&session_dir.join(sub))?;
        }
        Ok(Self { bridge, session_dir, profile_dir, lo_program, fontconfig })
    }

    fn fontconfig_file(&self) -> Result<PathBuf, CoreError> {
        let (root, path) = match &self.fontconfig {
            Some(path) => {
                let parent = path.parent().ok_or_else(|| CoreError::Config(format!("fontconfig has no parent: {}", path.display())))?;
                (parent.to_path_buf(), path.clone())
            }
            None => {
                let prefix = self.lo_program.parent().ok_or_else(|| CoreError::Config("lo_program has no parent prefix".into()))?;
                (prefix.to_path_buf(), prefix.join("share/fonts/pho-fonts.conf"))
            }
        };
        if !is_non_empty_regular_under(&root, &path) {
            return Err(CoreError::Config(format!("{} is not a non-empty regular fontconfig file without symlink components", path.display())));
        }
        Ok(path)
    }
}

fn is_non_empty_regular_under(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else { return false };
    let Ok(root_meta) = fs::symlink_metadata(root) else { return false };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return false;
    }
    let components: Vec<_> = rel.components().collect();
    if components.is_empty() {
        return false;
    }
    let mut current = root.to_path_buf();
    for (index, component) in components.iter().enumerate() {
        current.push(component.as_os_str());
        let Ok(meta) = fs::symlink_metadata(&current) else { return false };
        if meta.file_type().is_symlink() {
            return false;
        }
        if index + 1 == components.len() {
            if !meta.is_file() || meta.len() == 0 {
                return false;
            }
        } else if !meta.is_dir() {
            return false;
        }
    }
    true
}

fn validate_session_id(session_id: &str) -> Result<(), CoreError> {
    if session_id.is_empty() || session_id.len() > 64 {
        return Err(CoreError::Config("session_id must be 1..=64 characters".into()));
    }
    if !session_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')) {
        return Err(CoreError::Config("session_id contains a disallowed character".into()));
    }
    if session_id == "." || session_id == ".." || session_id.contains("..") {
        return Err(CoreError::Config("session_id must not contain path traversal".into()));
    }
    Ok(())
}

fn validate_bridge(bridge: &Path) -> Result<(), CoreError> {
    let metadata = fs::symlink_metadata(bridge).map_err(|error| CoreError::InvalidBridge(format!("{}: {error}", bridge.display())))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(CoreError::InvalidBridge(format!("{} is not a regular file", bridge.display())));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(CoreError::InvalidBridge(format!("{} is not executable", bridge.display())));
        }
    }
    Ok(())
}

fn absolute(path: &Path) -> Result<PathBuf, CoreError> {
    if path.is_absolute() { Ok(path.to_path_buf()) } else { Ok(std::env::current_dir()?.join(path)) }
}

/// Per-instance profile configuration written before LOK starts. These settings disable macro
/// execution, Java/Basic/Python scripting via macro/active-content controls, OLE/DDE active
/// content, OLE automation and document locking, and set link updates to Never.
pub const PROFILE_CONFIG_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableActiveContent" oor:op="fuse"><value>true</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisablePythonRuntime" oor:op="fuse"><value>true</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableOLEAutomation" oor:op="fuse"><value>true</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="CheckDocumentEvents" oor:op="fuse"><value>false</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="UseLocking" oor:op="fuse"><value>false</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="UseDocumentOOoLockFile" oor:op="fuse"><value>false</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="UseDocumentSystemFileLocking" oor:op="fuse"><value>false</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="UseWebDAVFileLocking" oor:op="fuse"><value>false</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Load"><prop oor:name="DetectWebDAVRedirection" oor:op="fuse"><value>false</value></prop></item>
 <item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
 <item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
 <item oor:path="/org.openoffice.Office.Common/Filter/Microsoft/Import"><prop oor:name="CreateMSOLockFiles" oor:op="fuse"><value>false</value></prop></item>
</oor:items>
"#;

fn write_profile_config(profile_dir: &Path) -> Result<(), CoreError> {
    let user = profile_dir.join("user");
    create_private_dir(&user)?;
    let path = user.join("registrymodifications.xcu");
    let tmp = user.join(format!("registrymodifications.xcu.tmp.{}", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    if let Err(error) = file.write_all(PROFILE_CONFIG_XML.as_bytes()).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(CoreError::Io(error));
    }
    drop(file);
    if let Err(error) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(CoreError::Io(error));
    }
    if let Ok(metadata) = fs::symlink_metadata(&path)
        && !metadata.is_file()
    {
        return Err(CoreError::Config(format!("{} is not a regular profile config file", path.display())));
    }
    Ok(())
}

fn create_private_dir(path: &Path) -> Result<(), CoreError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(CoreError::Config(format!("{} exists and is not a directory", path.display())));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(path)?;
        }
        Err(error) => return Err(CoreError::Io(error)),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Converts an absolute path to a `file://` URL, percent-encoding every non-unreserved byte.
fn file_url(path: &Path) -> Result<String, CoreError> {
    let absolute = absolute(path)?;
    let mut out = String::from("file://");
    for byte in absolute.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    Ok(out)
}

#[cfg(unix)]
fn signal_group(pid: u32, signal: &str) -> bool {
    Command::new("/bin/kill")
        .arg("-s")
        .arg(signal)
        .arg("--")
        .arg(format!("-{pid}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(not(unix))]
fn signal_group(_pid: u32, _signal: &str) -> bool {
    false
}

/// Returns the per-session directory path for a state root and opaque session id.
pub fn session_dir(state_root: &Path, session_id: &str) -> Result<PathBuf, CoreError> {
    validate_session_id(session_id)?;
    Ok(state_root.join("pho-docs").join("session").join(session_id))
}

/// Returns the per-instance LibreOffice profile path.
pub fn profile_dir(state_root: &Path, session_id: &str) -> Result<PathBuf, CoreError> {
    validate_session_id(session_id)?;
    Ok(state_root.join("pho-docs").join("lo-profile").join(session_id))
}

/// Formats the `-env:UserInstallation` argument/URL for the profile path.
pub fn user_installation_arg(state_root: &Path, session_id: &str) -> Result<OsString, CoreError> {
    let url = file_url(&profile_dir(state_root, session_id)?)?;
    Ok(OsString::from(format!("-env:UserInstallation={url}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_config_disables_unsafe_features() {
        for needle in [
            "DisableMacrosExecution",
            "DisableActiveContent",
            "DisablePythonRuntime",
            "DisableOLEAutomation",
            "UseLocking",
            "UseDocumentOOoLockFile",
            "Link",
            "CreateMSOLockFiles",
        ] {
            assert!(PROFILE_CONFIG_XML.contains(needle), "missing {needle}");
        }
        assert!(PROFILE_CONFIG_XML.contains("<value>3</value>"));
        assert!(PROFILE_CONFIG_XML.contains("<value>false</value>"));
    }

    #[test]
    fn session_id_validation_rejects_traversal_and_separators() {
        assert!(validate_session_id("abc-123_x.y").is_ok());
        assert!(validate_session_id("").is_err());
        assert!(validate_session_id("..").is_err());
        assert!(validate_session_id("a/b").is_err());
        assert!(validate_session_id("a\\b").is_err());
        assert!(validate_session_id("a..b").is_err());
        assert!(validate_session_id("a b").is_err());
    }

    #[test]
    fn file_url_percent_encodes() {
        let path = Path::new("/tmp/a b/lo-profile/é");
        let url = file_url(path).unwrap_or_else(|error| panic!("url: {error}"));
        assert_eq!(url, "file:///tmp/a%20b/lo-profile/%C3%A9");
    }

    #[test]
    fn handshake_info_validates_protocol_and_required_fields() {
        let ok = BridgeResponse::Hello {
            protocol: PROTOCOL_VERSION,
            product: "PHO Docs Core".into(),
            version: "0.1.0".into(),
            build_id: "abc".into(),
            lok_ready: false,
        };
        let info = BridgeInfo::from_response(ok).unwrap_or_else(|error| panic!("valid: {error}"));
        assert_eq!(info.build_id, "abc");

        let wrong = BridgeResponse::Hello {
            protocol: PROTOCOL_VERSION + 1,
            product: "PHO Docs Core".into(),
            version: "0.1.0".into(),
            build_id: "abc".into(),
            lok_ready: false,
        };
        assert!(matches!(BridgeInfo::from_response(wrong), Err(CoreError::HandshakeRejected(_))));
    }

    #[test]
    fn user_installation_argument_uses_file_url() {
        let arg = user_installation_arg(Path::new("/tmp/state root"), "s1").unwrap_or_else(|error| panic!("arg: {error}"));
        assert!(user_installation_arg(Path::new("/tmp/state root"), "../s1").is_err());
        assert_eq!(arg, OsString::from("-env:UserInstallation=file:///tmp/state%20root/pho-docs/lo-profile/s1"));
    }
}
