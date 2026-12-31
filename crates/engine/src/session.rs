//! Session lifecycle, bridge relay, safe open/save and recovery integration.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pho_docs_core::{BridgeInfo, CoreConfig, CoreError, Supervisor};
use pho_docs_protocol::{BridgeEvent, BridgeRequest, BridgeResponse, Frame, FrameKind, ProtocolError, validate_tile_size};

use crate::commands::{Command, CommandResult};
use crate::fs_safe::{
    Baseline, baseline_for_path, copy_and_hash, create_private_file, create_temp_file, open_nofollow, publish_file, read_small_regular, sync_file,
    sync_parent_dir, verify_baseline,
};
use crate::recovery::{CrashBreaker, RecoveryError, RecoveryLimits, RecoveryStore};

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

/// Minimal RTF seed for **New blank document**. It is written into a private state directory
/// (`<state>/pho-docs-new/Untitled-N.rtf`, create-new 0600) so the engine can open/copy it like
/// any user document; the UI treats it as untitled and requires Save As before publishing.
pub fn create_blank_document(state_root: &Path, serial: u64) -> Result<PathBuf, EngineError> {
    create_seed_document(state_root, serial, b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Noto Sans;}}\\f0\\fs24 }")
}

/// Original local template seeds (no external/Microsoft template assets).
pub fn create_template_document(state_root: &Path, serial: u64, template: &str) -> Result<PathBuf, EngineError> {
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

fn create_seed_document(state_root: &Path, serial: u64, seed: &[u8]) -> Result<PathBuf, EngineError> {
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
    let mut file = create_private_file(&path)?;
    let write_result = (|| -> io::Result<()> {
        file.write_all(seed)?;
        sync_file(&file)?;
        sync_parent_dir(&dir)?;
        Ok(())
    })();
    if let Err(error) = write_result {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(EngineError::Io(error));
    }
    Ok(path)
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
    Recovery(RecoveryError),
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
            Self::Recovery(error) => write!(f, "recovery error: {error}"),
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

pub struct Session {
    config: EngineConfig,
    session_id: String,
    destination: PathBuf,
    session_dir: PathBuf,
    source_name: String,
    baseline: Baseline,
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

    #[cfg(target_os = "linux")]
    pub fn open_browsed(mut config: EngineConfig, session_id: impl Into<String>, selection: &crate::BrowseSelection) -> Result<Self, EngineError> {
        let session_id = session_id.into();
        validate_session_id(&session_id)?;
        normalize_config(&mut config)?;
        let destination = validate_user_path(selection.path(), &config.state_root)?;
        let extension = allowed_open_extension(&destination)?;
        let source = selection.open_checked(&config.state_root)?;
        let state_root = config.state_root.clone();
        Self::open_resolved_file(config, session_id, destination, extension, source, Some(selection.identity()), || {
            selection.verify_current(&state_root)
        })
    }

    fn open_resolved(config: EngineConfig, session_id: String, destination: PathBuf) -> Result<Self, EngineError> {
        let extension = allowed_open_extension(&destination)?;
        let source = open_nofollow(&destination).map_err(|error| EngineError::UnsafePath(format!("{}: {error}", destination.display())))?;
        Self::open_resolved_file(config, session_id, destination, extension, source, None, || Ok(()))
    }

    fn open_resolved_file(
        config: EngineConfig,
        session_id: String,
        destination: PathBuf,
        extension: String,
        mut source: fs::File,
        expected: Option<&crate::FileIdentity>,
        revalidate: impl FnOnce() -> Result<(), EngineError>,
    ) -> Result<Self, EngineError> {
        let metadata = source.metadata()?;
        if !metadata.is_file() {
            return Err(EngineError::UnsafePath("not a regular file".into()));
        }
        if metadata.len() > config.max_document_bytes {
            return Err(EngineError::TooLarge(metadata.len()));
        }
        let baseline_identity = crate::fs_safe::file_identity(&metadata);
        if expected.is_some_and(|identity| *identity != baseline_identity) {
            return Err(EngineError::SourceChanged);
        }
        let session_dir = config.state_root.join("pho-docs").join("session").join(&session_id);
        ensure_private_dir(&config.state_root.join("pho-docs"))?;
        ensure_private_dir(&config.state_root.join("pho-docs").join("session"))?;
        // Browse is a checked selection, never reuse an old private session.
        // Its post-copy stale check must not remove an unrelated profile or
        // a pre-existing directory with the same session identifier.
        let new_browse_dir = if expected.is_some() {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&session_dir)?;
            Some(crate::fs_safe::file_identity(&fs::symlink_metadata(&session_dir)?))
        } else {
            ensure_private_dir(&session_dir)?;
            None
        };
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
        let copied_identity = if new_browse_dir.is_some() { Some(crate::fs_safe::file_identity(&copy.metadata()?)) } else { None };
        drop(copy);
        let checked = if copied != metadata.len()
            || expected.is_some_and(|identity| source.metadata().map_or(true, |meta| crate::fs_safe::file_identity(&meta) != *identity))
        {
            Err(EngineError::SourceChanged)
        } else {
            revalidate()
        };
        if let Err(error) = checked {
            if let (Some(dir_id), Some(copy_id)) = (&new_browse_dir, &copied_identity) {
                // No bridge/profile was started. Disarm recursive cleanup;
                // remove only the exact copied source and the exact empty
                // newly-created session directory, preserving unrelated data.
                cleanup_guard.armed = false;
                cleanup_stale_browse_copy(&session_dir, &source_path, dir_id, copy_id)?;
            } else {
                let _ = fs::remove_file(&source_path);
            }
            return Err(error);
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
    pub fn baseline(&self) -> &Baseline {
        &self.baseline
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
        let result = self.bridge_request_inner(request);
        if matches!(result, Err(EngineError::Core(_)) | Err(EngineError::Protocol(_)) | Err(EngineError::InvalidReply(_))) {
            let _ = self.supervisor.kill();
        }
        result
    }

    fn bridge_request_inner(&mut self, request: BridgeRequest) -> Result<BridgeReply, EngineError> {
        let timeout = self.config.bridge_timeout;
        let deadline = Instant::now() + timeout;
        let session = self.supervisor.session_mut().ok_or(EngineError::InvalidReply("bridge session is not running".into()))?;
        session.send(&Frame::json(&request)?)?;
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
                        if matches!(code.as_str(), "command_completion_timeout" | "command_completion_unavailable") {
                            // These ordered-command failures terminate the bridge; its document state is no longer
                            // trustworthy. Use the existing core recovery path, not an ordinary rejected command.
                            return Err(EngineError::InvalidReply(message));
                        }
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

    /// Relays only tile/state/input/command requests; lifecycle and Save/Open stay engine-owned.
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
        if bytes.len() < 4 || &bytes[..4] != b"PK\x03\x04" {
            return Err(EngineError::InvalidDocument("recovery draft is not an ODT package".into()));
        }
        self.store_session_source("odt", &bytes)?;
        Ok(true)
    }

    fn restart_core_process(&mut self) -> Result<(), EngineError> {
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
                Ok(())
            }
            other => Err(EngineError::InvalidReply(format!("unexpected open reply after restart: {other:?}"))),
        }
    }

    /// Restarts a stopped core; when dirty, restores the recovery draft first if one exists.
    /// Returns whether a draft was loaded.
    pub fn restart_core(&mut self) -> Result<bool, EngineError> {
        let recovered = if self.dirty && self.recovery_draft_exists() { self.load_draft_source(self.config.max_document_bytes)? } else { false };
        self.restart_core_process()?;
        self.dirty = recovered;
        Ok(recovered)
    }

    /// Explicitly loads the recovery draft as the session source and restarts the core.
    /// Returns false when no draft exists; the draft stays on disk until save/discard.
    pub fn restore_draft(&mut self) -> Result<bool, EngineError> {
        if !self.load_draft_source(self.config.max_document_bytes)? {
            return Ok(false);
        }
        self.restart_core_process()?;
        self.dirty = true;
        Ok(true)
    }

    fn bridge_export(&mut self, format: &str) -> Result<Vec<u8>, EngineError> {
        let name = self.next_export_name(format);
        let reply = self.bridge_request(BridgeRequest::Save { name: name.clone(), format: format.to_string() })?;
        match reply.response {
            BridgeResponse::Saved { .. } => {}
            other => return Err(EngineError::InvalidReply(format!("unexpected save reply: {other:?}"))),
        }
        let path = self.session_dir.join(&name);
        let bytes = read_small_regular(&path, self.config.max_document_bytes);
        let _ = fs::remove_file(&path);
        bytes.map_err(EngineError::Io)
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

    fn validate_export_bytes(format: &str, bytes: &[u8]) -> Result<(), EngineError> {
        if format == "txt" && std::str::from_utf8(bytes).is_err() {
            return Err(EngineError::InvalidDocument("TXT export is not valid UTF-8".into()));
        }
        if format == "pdf" && !bytes.starts_with(b"%PDF-") {
            return Err(EngineError::InvalidDocument("PDF export has no valid header".into()));
        }
        Ok(())
    }

    pub fn save(&mut self) -> Result<PathBuf, EngineError> {
        if is_protected_state_path(&self.destination, &self.config.state_root) {
            return Err(EngineError::UnsafePath("refusing to overwrite an engine state or new-document seed".into()));
        }
        let format = self.derive_format()?;
        let bytes = self.bridge_export(format)?;
        Self::validate_export_bytes(format, &bytes)?;
        let destination = self.destination.clone();
        if !verify_baseline(&destination, &self.baseline, self.config.max_document_bytes)? {
            return Err(EngineError::SourceChanged);
        }
        self.write_destination(&destination, &bytes, Some(&self.baseline))?;
        if let Err(error) = self.store_session_source(format, &bytes) {
            eprintln!("pho-docs: destination saved, session copy refresh failed: {error}");
        }
        self.baseline = baseline_for_path(&destination, self.config.max_document_bytes)?;
        self.dirty = false;
        self.recovery.clear_draft(&self.recovery_key)?;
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

    pub fn save_as_checked(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        let destination = validate_user_path(path, &self.config.state_root)?;
        if destination == self.destination {
            if confirmed.is_some() {
                return Err(EngineError::SourceChanged);
            }
            return self.save();
        }
        let ext = allowed_open_extension(&destination)?;
        let format = ext.as_str();
        self.check_overwrite(&destination, confirmed)?;
        let bytes = self.bridge_export(format)?;
        Self::validate_export_bytes(format, &bytes)?;
        self.write_destination(&destination, &bytes, confirmed.map(|c| &c.baseline))?;
        if let Err(error) = self.store_session_source(format, &bytes) {
            eprintln!("pho-docs: destination saved, session copy refresh failed: {error}");
        }
        let old_key = self.recovery_key.clone();
        self.destination = destination.clone();
        self.recovery_key = RecoveryStore::key_for_path(&destination);
        self.baseline = baseline_for_path(&destination, self.config.max_document_bytes)?;
        let _ = self.recovery.clear_draft(&old_key);
        self.recovery.clear_draft(&self.recovery_key)?;
        self.dirty = false;
        self.crash_breaker.reset();
        Ok(destination)
    }

    pub fn export_pdf(&mut self, path: &Path) -> Result<PathBuf, EngineError> {
        self.export_pdf_checked(path, None)
    }

    pub fn export_pdf_checked(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        let destination = validate_user_path(path, &self.config.state_root)?;
        if extension_of(&destination)? != "pdf" {
            return Err(EngineError::InvalidDocument("export destination must end in .pdf".into()));
        }
        self.check_overwrite(&destination, confirmed)?;
        let bytes = self.bridge_export("pdf")?;
        Self::validate_export_bytes("pdf", &bytes)?;
        self.write_destination(&destination, &bytes, confirmed.map(|c| &c.baseline))?;
        Ok(destination)
    }

    fn write_destination(&self, destination: &Path, bytes: &[u8], baseline: Option<&Baseline>) -> Result<(), EngineError> {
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
        drop(temp);
        let current_temp = fs::symlink_metadata(&temp_path).map(|metadata| crate::fs_safe::file_identity(&metadata));
        if !matches!(current_temp, Ok(identity) if identity == temp_identity) {
            let _ = fs::remove_file(&temp_path);
            return Err(EngineError::SourceChanged);
        }
        let publish_result = publish_file(&temp_path, destination, baseline.is_some(), None);
        if let Err(error) = publish_result {
            let _ = fs::remove_file(&temp_path);
            if error.kind() == io::ErrorKind::AlreadyExists {
                return Err(EngineError::SourceChanged);
            }
            return Err(EngineError::Io(error));
        }
        Ok(())
    }

    /// Writes a recovery draft only when autosave is enabled; existing drafts are never evicted.
    pub fn autosave(&mut self) -> Result<bool, EngineError> {
        if !self.autosave_enabled {
            return Ok(false);
        }
        if !self.dirty {
            return Ok(false);
        }
        let bytes = self.bridge_export("odt").map_err(|error| match error {
            EngineError::Bridge { code, message } if code == "bad_save_request" => EngineError::InvalidDocument(message),
            other => other,
        })?;
        let key = self.recovery_key.clone();
        match self.recovery.write_draft(&key, &bytes, self.autosave_enabled) {
            Ok(_) => Ok(true),
            Err(RecoveryError::Disabled) => Ok(false),
            Err(error) => Err(EngineError::Recovery(error)),
        }
    }

    pub fn discard_draft(&self) -> Result<(), EngineError> {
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

#[cfg(target_os = "linux")]
fn cleanup_stale_browse_copy(
    session_dir: &Path,
    source_path: &Path,
    directory: &crate::FileIdentity,
    copy: &crate::FileIdentity,
) -> Result<(), EngineError> {
    use rustix::fs::{AtFlags, Mode, OFlags, open, openat, unlinkat};
    let io = |error: rustix::io::Errno| EngineError::Io(error.into());
    if source_path.parent() != Some(session_dir) {
        return Err(EngineError::UnsafePath("browse copy is not in its exact new session".into()));
    }
    let parent_path = session_dir.parent().ok_or_else(|| EngineError::UnsafePath("new browse session parent unavailable".into()))?;
    let session_name = session_dir.file_name().ok_or_else(|| EngineError::UnsafePath("new browse session name unavailable".into()))?;
    let source_name = source_path.file_name().ok_or_else(|| EngineError::UnsafePath("new browse source name unavailable".into()))?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let parent = fs::File::from(open(parent_path, flags, Mode::empty()).map_err(io)?);
    let exact_dir = || -> Result<fs::File, EngineError> {
        let handle = fs::File::from(openat(&parent, session_name, flags, Mode::empty()).map_err(io)?);
        let metadata = handle.metadata()?;
        let identity = crate::fs_safe::file_identity(&metadata);
        if !metadata.is_dir() || identity.dev != directory.dev || identity.ino != directory.ino {
            return Err(EngineError::UnsafePath("new browse session directory changed during cleanup".into()));
        }
        Ok(handle)
    };
    let handle = exact_dir()?;
    match openat(&handle, source_name, OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty()) {
        Ok(file) => {
            let metadata = fs::File::from(file).metadata()?;
            if !metadata.is_file() || crate::fs_safe::file_identity(&metadata) != *copy {
                return Err(EngineError::UnsafePath("new browse copy changed during cleanup".into()));
            }
            unlinkat(&handle, source_name, AtFlags::empty()).map_err(io)?;
        }
        Err(rustix::io::Errno::NOENT) => {}
        Err(error) => return Err(io(error)),
    }
    exact_dir()?;
    // Never recursive: a nonempty directory or a replaced directory is not
    // ours to remove, and no profile was started by this open attempt.
    unlinkat(&parent, session_name, AtFlags::REMOVEDIR).map_err(io)?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn cleanup_stale_browse_copy(_: &Path, _: &Path, _: &crate::FileIdentity, _: &crate::FileIdentity) -> Result<(), EngineError> {
    Err(EngineError::UnsafePath("browse cleanup is Linux-only".into()))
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
mod browse_cleanup_tests {
    use super::*;
    #[test]
    fn browse_post_copy_revalidation_failure_removes_only_own_copy_and_empty_session() {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!("pho-browse-copy-cleanup-{}-{unique}", std::process::id()));
        fs::create_dir(&root).unwrap_or_else(|e| panic!("{e}"));
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _temp = Temp(root.clone());
        let state = root.join("state");
        let source_path = root.join("synthetic.txt");
        fs::write(&source_path, b"synthetic source").unwrap_or_else(|e| panic!("{e}"));
        let config = EngineConfig::new(&state, root.join("never-started"), root.join("never-loaded"));
        let session_id = "browse-stale-copy".to_owned();
        let session = state.join("pho-docs/session").join(&session_id);
        let profile = state.join("pho-docs/lo-profile").join(&session_id);
        fs::create_dir_all(&profile).unwrap_or_else(|e| panic!("{e}"));
        let sentinel = profile.join("unrelated.txt");
        fs::write(&sentinel, b"preserve").unwrap_or_else(|e| panic!("{e}"));
        let source = open_nofollow(&source_path).unwrap_or_else(|e| panic!("{e}"));
        let identity = crate::fs_safe::file_identity(&source.metadata().unwrap_or_else(|e| panic!("{e}")));
        let copied = session.join("source.txt");
        let result =
            Session::open_resolved_file(config.clone(), session_id.clone(), source_path.clone(), "txt".into(), source, Some(&identity), || {
                // Deterministic failure exactly after the new copy exists and is synced.
                assert_eq!(fs::read(&copied).unwrap_or_default(), b"synthetic source");
                Err(EngineError::SourceChanged)
            });
        assert!(matches!(result, Err(EngineError::SourceChanged)));
        assert!(!copied.exists() && !session.exists(), "no stale private copied source/session");
        assert_eq!(fs::read(&sentinel).unwrap_or_default(), b"preserve");
        assert_eq!(fs::read(&source_path).unwrap_or_default(), b"synthetic source");
        // If unrelated data appears in the new directory, remove only
        // the exact copy; never recursively remove the now-nonempty folder.
        let nonempty_id = "browse-stale-nonempty".to_owned();
        let nonempty = state.join("pho-docs/session").join(&nonempty_id);
        let foreign = nonempty.join("unrelated.txt");
        let source = open_nofollow(&source_path).unwrap_or_else(|e| panic!("{e}"));
        let result = Session::open_resolved_file(config.clone(), nonempty_id, source_path.clone(), "txt".into(), source, Some(&identity), || {
            fs::write(&foreign, b"keep").unwrap_or_else(|e| panic!("{e}"));
            Err(EngineError::SourceChanged)
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&foreign).unwrap_or_default(), b"keep");
        assert!(!nonempty.join("source.txt").exists());
        // An existing session with the same ID must fail before creating a
        // copy or arming recursive cleanup, and preserve its own sentinel.
        fs::create_dir_all(&session).unwrap_or_else(|e| panic!("{e}"));
        let existing = session.join("existing.txt");
        fs::write(&existing, b"keep").unwrap_or_else(|e| panic!("{e}"));
        let source = open_nofollow(&source_path).unwrap_or_else(|e| panic!("{e}"));
        let result =
            Session::open_resolved_file(config, session_id, source_path, "txt".into(), source, Some(&identity), || panic!("must fail before copy"));
        assert!(result.is_err());
        assert_eq!(fs::read(&existing).unwrap_or_default(), b"keep");
        assert_eq!(fs::read(&sentinel).unwrap_or_default(), b"preserve");
        assert!(!copied.exists());
    }
}
