//! Session lifecycle, bridge relay, safe open/save and recovery integration.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pho_docs_core::{BridgeInfo, CoreConfig, CoreError, Supervisor};
use pho_docs_protocol::{BridgeEvent, BridgeRequest, BridgeResponse, Frame, FrameKind, ProtocolError};

use crate::commands::{Command, CommandResult};
use crate::fs_safe::{
    Baseline, baseline_for_path, copy_and_hash, create_private_file, create_temp_file, open_nofollow, publish_file, read_small_regular, sync_file,
    verify_baseline,
};
use crate::recovery::{CrashBreaker, RecoveryError, RecoveryLimits, RecoveryStore};

pub const DEFAULT_MAX_DOCUMENT_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub state_root: PathBuf,
    pub bridge: PathBuf,
    pub lo_program: PathBuf,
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
            max_document_bytes: DEFAULT_MAX_DOCUMENT_BYTES,
            bridge_timeout: Duration::from_secs(10),
            recovery_limits: RecoveryLimits::default(),
        }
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

pub struct Session {
    config: EngineConfig,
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
}

impl Session {
    /// Opens the user file through one no-follow handle, copies it into a private session copy,
    /// records baseline identity+hash and starts one core process for this document (A4).
    pub fn open(config: EngineConfig, session_id: impl Into<String>, path: &Path) -> Result<Self, EngineError> {
        let session_id = session_id.into();
        validate_session_id(&session_id)?;
        let destination = absolute(path)?;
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
        core_config.timeout = config.bridge_timeout;
        let mut supervisor = Supervisor::new(core_config);
        let bridge_info = supervisor.ensure_running()?.clone();
        let recovery = RecoveryStore::new(&config.state_root, config.recovery_limits);
        let recovery_key = RecoveryStore::key_for_path(&destination);
        let mut session = Self {
            config,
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
        };
        let reply = session.bridge_request(BridgeRequest::Open { name: session.source_name.clone() })?;
        match reply.response {
            BridgeResponse::DocumentOpened { width_twips, height_twips, tile_mode } => {
                session.document = DocumentInfo { width_twips, height_twips, tile_mode };
            }
            other => return Err(EngineError::InvalidReply(format!("unexpected open reply: {other:?}"))),
        }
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
        let session = self.supervisor.session_mut().ok_or(EngineError::InvalidReply("bridge session is not running".into()))?;
        session.send(&Frame::json(&request)?)?;
        let mut events = Vec::new();
        loop {
            let frame = session.recv_timeout(self.config.bridge_timeout)?.ok_or(EngineError::InvalidReply("bridge closed".into()))?;
            match frame.kind {
                FrameKind::State => {
                    if let Ok(event) = frame.decode_state::<BridgeEvent>() {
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
                        let bytes_frame =
                            session.recv_timeout(self.config.bridge_timeout)?.ok_or(EngineError::InvalidReply("missing tile bytes".into()))?;
                        if bytes_frame.kind != FrameKind::Bytes || bytes_frame.payload.len() != byte_len as usize {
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

    /// Relays a protocol request (tile, state, input, command) to this document's core.
    pub fn forward(&mut self, request: BridgeRequest) -> Result<BridgeReply, EngineError> {
        self.bridge_request(request)
    }

    fn next_export_name(&mut self, format: &str) -> String {
        let serial = self.export_counter;
        self.export_counter = self.export_counter.saturating_add(1);
        format!("pho-docs-export-{serial}.{format}")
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
            "txt" => Err(EngineError::InvalidDocument("TXT save needs a UTF-8 filter (deferred)".into())),
            _ => Err(EngineError::InvalidDocument("unsupported save format".into())),
        }
    }

    pub fn save(&mut self) -> Result<PathBuf, EngineError> {
        let format = self.derive_format()?;
        let bytes = self.bridge_export(format)?;
        let destination = self.destination.clone();
        if !verify_baseline(&destination, &self.baseline, self.config.max_document_bytes)? {
            return Err(EngineError::SourceChanged);
        }
        self.write_destination(&destination, &bytes, Some(&self.baseline))?;
        self.baseline = baseline_for_path(&destination, self.config.max_document_bytes)?;
        self.dirty = false;
        self.recovery.clear_draft(&self.recovery_key)?;
        self.crash_breaker.reset();
        Ok(destination)
    }

    pub fn save_as(&mut self, path: &Path) -> Result<PathBuf, EngineError> {
        let destination = absolute(path)?;
        let ext = extension_of(&destination)?;
        let format = match ext.as_str() {
            "odt" => "odt",
            "docx" => "docx",
            "rtf" => "rtf",
            "txt" => return Err(EngineError::InvalidDocument("TXT save needs a UTF-8 filter (deferred)".into())),
            _ => return Err(EngineError::InvalidDocument("unsupported save-as extension".into())),
        };
        let bytes = self.bridge_export(format)?;
        let existing = fs::symlink_metadata(&destination);
        let baseline = match existing {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(EngineError::UnsafePath("destination is not a regular file".into()));
            }
            Ok(_) => Some(baseline_for_path(&destination, self.config.max_document_bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(EngineError::Io(error)),
        };
        if let Some(previous) = &baseline
            && !verify_baseline(&destination, previous, self.config.max_document_bytes)?
        {
            return Err(EngineError::SourceChanged);
        }
        self.write_destination(&destination, &bytes, baseline.as_ref())?;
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
        let destination = absolute(path)?;
        if extension_of(&destination)? != "pdf" {
            return Err(EngineError::InvalidDocument("export destination must end in .pdf".into()));
        }
        let bytes = self.bridge_export("pdf")?;
        let existing = fs::symlink_metadata(&destination);
        let baseline = match existing {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                return Err(EngineError::UnsafePath("export destination is not a regular file".into()));
            }
            Ok(_) => Some(baseline_for_path(&destination, self.config.max_document_bytes.max(bytes.len() as u64))?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(EngineError::Io(error)),
        };
        if let Some(previous) = &baseline
            && !verify_baseline(&destination, previous, self.config.max_document_bytes.max(bytes.len() as u64))?
        {
            return Err(EngineError::SourceChanged);
        }
        self.write_destination(&destination, &bytes, baseline.as_ref())?;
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
        drop(temp);
        if let Err(error) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(EngineError::Io(error));
        }
        if let Some(baseline) = baseline {
            if !verify_baseline(destination, baseline, self.config.max_document_bytes.max(bytes.len() as u64))? {
                let _ = fs::remove_file(&temp_path);
                return Err(EngineError::SourceChanged);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&temp_path, fs::Permissions::from_mode(baseline.identity.mode & 0o7777));
            }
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
        self.supervisor.stop()?;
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

fn absolute(path: &Path) -> Result<PathBuf, EngineError> {
    if path.is_absolute() { Ok(path.to_path_buf()) } else { Ok(std::env::current_dir()?.join(path)) }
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
