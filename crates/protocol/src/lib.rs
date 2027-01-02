#![forbid(unsafe_code)]
//! Length-prefixed IPC framing between the Rust supervisor and the C++ LOK bridge.
//!
//! Wire format: 4-byte big-endian length (kind byte + payload, bounded by [`MAX_FRAME_BYTES`]),
//! one kind byte (`json`, `state`, `bytes`), then the payload. This crate is a trust boundary:
//! readers check the cap before allocating and reject malformed/truncated frames.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Current handshake protocol version.
pub const PROTOCOL_VERSION: u16 = 1;
/// Maximum length of one frame including the kind byte.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Maximum queued frames before backpressure/error.
pub const MAX_QUEUE_FRAMES: usize = 64;
/// Maximum queued payload bytes before backpressure/error.
pub const MAX_QUEUE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum width/height of one tile in pixels.
pub const MAX_TILE_DIMENSION: u32 = 1024;
/// Maximum tile pixel payload in bytes (RGBA/BGRA).
pub const MAX_TILE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum `.uno:*` argument JSON length in bytes.
pub const MAX_COMMAND_ARGS_BYTES: usize = 4096;
/// Maximum visible selection text returned by the bridge (must match `kMaxSelectionBytes`).
pub const MAX_SELECTION_BYTES: usize = 256 * 1024;
/// Maximum ext-text-input payload in bytes.
pub const MAX_EXT_TEXT_BYTES: usize = 4096;
/// Maximum session file name length in bytes.
pub const MAX_FILE_NAME_BYTES: usize = 128;

/// Bounded native Writer graphic selection evidence, independent of clipboard
/// availability. The object identity is valid only in the current native core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriterGraphicSelection {
    pub id: u64,
    pub rect: [i32; 4],
}

impl WriterGraphicSelection {
    pub fn contains(self, x: i32, y: i32) -> bool {
        let [left, top, width, height] = self.rect;
        left.checked_add(width).is_some_and(|right| (left..=right).contains(&x))
            && top.checked_add(height).is_some_and(|bottom| (top..=bottom).contains(&y))
    }
}

/// The pinned LOK callback is x,y,width,height,angle, then JSON metadata.
/// Unknown, non-Writer, malformed or oversized receipts have no edit authority.
pub fn parse_writer_graphic_selection(payload: &str) -> Option<WriterGraphicSelection> {
    #[derive(Deserialize)]
    struct Metadata {
        id: String,
        #[serde(rename = "isWriterGraphic")]
        writer: bool,
    }
    const MAX_PAYLOAD: usize = 64 * 1024;
    const MAX_COORDINATE: i32 = 10_000_000;
    if payload.len() > MAX_PAYLOAD {
        return None;
    }
    let mut fields = payload.splitn(6, ',').map(str::trim);
    let rect = [fields.next()?.parse().ok()?, fields.next()?.parse().ok()?, fields.next()?.parse().ok()?, fields.next()?.parse().ok()?];
    let [x, y, width, height] = rect;
    let _: i32 = fields.next()?.parse().ok()?;
    if !(-MAX_COORDINATE..=MAX_COORDINATE).contains(&x)
        || !(-MAX_COORDINATE..=MAX_COORDINATE).contains(&y)
        || !(1..=MAX_COORDINATE).contains(&width)
        || !(1..=MAX_COORDINATE).contains(&height)
        || x.checked_add(width).is_none_or(|right| right > MAX_COORDINATE)
        || y.checked_add(height).is_none_or(|bottom| bottom > MAX_COORDINATE)
    {
        return None;
    }
    let metadata: Metadata = serde_json::from_str(fields.next()?).ok()?;
    if !metadata.writer || metadata.id.is_empty() || metadata.id.len() > 20 || !metadata.id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id: u64 = metadata.id.parse().ok()?;
    (id != 0 && id.to_string() == metadata.id).then_some(WriterGraphicSelection { id, rect })
}

/// Validates tile dimensions/count caps and returns the required byte length.
pub fn validate_tile_size(width: u32, height: u32) -> Result<usize, ProtocolError> {
    if width == 0 || height == 0 || width > MAX_TILE_DIMENSION || height > MAX_TILE_DIMENSION {
        return Err(ProtocolError::InvalidTile { width, height });
    }
    let pixels = usize::try_from(width).ok().and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)));
    let bytes = pixels.and_then(|pixels| pixels.checked_mul(4));
    match bytes {
        Some(bytes) if bytes <= MAX_TILE_BYTES => Ok(bytes),
        _ => Err(ProtocolError::InvalidTile { width, height }),
    }
}

/// Validates a relative file name accepted by the bridge session.
pub fn validate_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_FILE_NAME_BYTES
        && name != "."
        && name != ".."
        && !name.contains("..")
        && !name.starts_with('.')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

/// Payload kind of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameKind {
    Json = 1,
    State = 2,
    Bytes = 3,
}

impl FrameKind {
    fn from_wire(byte: u8) -> Result<Self, ProtocolError> {
        match byte {
            1 => Ok(Self::Json),
            2 => Ok(Self::State),
            3 => Ok(Self::Bytes),
            other => Err(ProtocolError::InvalidKind(other)),
        }
    }
}

/// One framed payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: FrameKind,
    pub payload: Vec<u8>,
}

impl Frame {
    /// A JSON payload. Serialization failure is reported as an error, never panics.
    pub fn json<T: Serialize>(value: &T) -> Result<Self, ProtocolError> {
        let payload = serde_json::to_vec(value).map_err(ProtocolError::Json)?;
        Self::checked(FrameKind::Json, payload)
    }

    /// A state payload (JSON encoded, carried as [`FrameKind::State`]).
    pub fn state<T: Serialize>(value: &T) -> Result<Self, ProtocolError> {
        let payload = serde_json::to_vec(value).map_err(ProtocolError::Json)?;
        Self::checked(FrameKind::State, payload)
    }

    /// Opaque bytes (tiles/exports) with the same frame cap.
    pub fn bytes(payload: Vec<u8>) -> Result<Self, ProtocolError> {
        Self::checked(FrameKind::Bytes, payload)
    }

    fn checked(kind: FrameKind, payload: Vec<u8>) -> Result<Self, ProtocolError> {
        let total = payload.len().checked_add(1).ok_or(ProtocolError::FrameTooLarge { length: usize::MAX, limit: MAX_FRAME_BYTES })?;
        if total > MAX_FRAME_BYTES {
            return Err(ProtocolError::FrameTooLarge { length: total, limit: MAX_FRAME_BYTES });
        }
        Ok(Self { kind, payload })
    }

    /// Decodes a JSON payload into `T`.
    pub fn decode_json<T: DeserializeOwned>(&self) -> Result<T, ProtocolError> {
        if self.kind != FrameKind::Json {
            return Err(ProtocolError::WrongKind(self.kind));
        }
        serde_json::from_slice(&self.payload).map_err(ProtocolError::Json)
    }

    /// Decodes a state payload into `T`.
    pub fn decode_state<T: DeserializeOwned>(&self) -> Result<T, ProtocolError> {
        if self.kind != FrameKind::State {
            return Err(ProtocolError::WrongKind(self.kind));
        }
        serde_json::from_slice(&self.payload).map_err(ProtocolError::Json)
    }

    /// Total wire bytes including the 4-byte length and kind byte.
    pub fn wire_len(&self) -> usize {
        self.payload.len().saturating_add(5)
    }
}

/// Framing, validation and queue errors.
#[derive(Debug)]
pub enum ProtocolError {
    Io(io::Error),
    InvalidKind(u8),
    WrongKind(FrameKind),
    FrameTooLarge { length: usize, limit: usize },
    ZeroLength,
    Truncated { expected: usize, read: usize },
    Json(serde_json::Error),
    QueueFull { frames: usize, bytes: usize },
    InvalidTile { width: u32, height: u32 },
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "ipc io error: {error}"),
            Self::InvalidKind(kind) => write!(f, "invalid frame kind {kind}"),
            Self::WrongKind(kind) => write!(f, "unexpected frame kind {kind:?}"),
            Self::FrameTooLarge { length, limit } => write!(f, "frame length {length} exceeds cap {limit}"),
            Self::ZeroLength => write!(f, "zero-length frame"),
            Self::Truncated { expected, read } => write!(f, "truncated frame: expected {expected} bytes, got {read}"),
            Self::Json(error) => write!(f, "malformed json payload: {error}"),
            Self::QueueFull { frames, bytes } => write!(f, "bounded queue full ({frames} frames, {bytes} bytes)"),
            Self::InvalidTile { width, height } => write!(f, "invalid or oversized tile {width}x{height}"),
        }
    }
}

impl std::error::Error for ProtocolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ProtocolError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Reads one frame. A clean EOF before any header byte returns `Ok(None)`; partial headers,
/// lengths over the cap and truncated bodies are errors.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Option<Frame>, ProtocolError> {
    let mut length_bytes = [0_u8; 4];
    let first = match read_some(reader, &mut length_bytes[..1])? {
        0 => return Ok(None),
        read => read,
    };
    read_exact_counted(reader, &mut length_bytes[first..])?;
    let length = u32::from_be_bytes(length_bytes) as usize;
    if length == 0 {
        return Err(ProtocolError::ZeroLength);
    }
    if length > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge { length, limit: MAX_FRAME_BYTES });
    }
    let mut body = vec![0_u8; length];
    read_exact_counted(reader, &mut body)?;
    let kind = FrameKind::from_wire(body[0])?;
    Ok(Some(Frame { kind, payload: body[1..].to_vec() }))
}

fn read_some<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<usize, ProtocolError> {
    loop {
        match reader.read(buf) {
            Ok(read) => return Ok(read),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(ProtocolError::Io(error)),
        }
    }
}

fn read_exact_counted<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), ProtocolError> {
    let mut read = 0;
    while read < buf.len() {
        let n = read_some(reader, &mut buf[read..])?;
        if n == 0 {
            return Err(ProtocolError::Truncated { expected: buf.len(), read });
        }
        read += n;
    }
    Ok(())
}

/// Writes one frame. The length is checked before touching the writer; callers flush the writer
/// after a batch if needed.
pub fn write_frame<W: Write>(writer: &mut W, frame: &Frame) -> Result<(), ProtocolError> {
    let total = frame.payload.len().checked_add(1).ok_or(ProtocolError::FrameTooLarge { length: usize::MAX, limit: MAX_FRAME_BYTES })?;
    if total > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge { length: total, limit: MAX_FRAME_BYTES });
    }
    let length = u32::try_from(total).map_err(|_| ProtocolError::FrameTooLarge { length: total, limit: MAX_FRAME_BYTES })?;
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&[frame.kind as u8])?;
    writer.write_all(&frame.payload)?;
    Ok(())
}

/// Modifier flags for [`BridgeRequest::Key`] (bitmask; Shift = 1, Ctrl = 2, Alt = 4).
pub const KEY_MODIFIER_SHIFT: u32 = 1;
pub const KEY_MODIFIER_CTRL: u32 = 2;
pub const KEY_MODIFIER_ALT: u32 = 4;
/// Maximum accepted modifier mask for a key request.
pub const MAX_KEY_MODIFIERS: u32 = KEY_MODIFIER_SHIFT | KEY_MODIFIER_CTRL | KEY_MODIFIER_ALT;
/// Maximum base key code accepted by the bridge (VCL modifier bits are added by the bridge).
pub const MAX_BASE_KEY_CODE: u32 = 0x0FFF;

/// Handoff protocol version and frame cap for the local UI process channel.
pub const HANDOFF_PROTOCOL_VERSION: u16 = 1;
pub const MAX_HANDOFF_BYTES: usize = 16 * 1024;

/// One local handoff message from a second UI invocation to the running UI process.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRequest {
    pub protocol: u16,
    pub client: String,
    pub paths: Vec<String>,
}

/// Encodes a handoff request as a 4-byte big-endian length prefix plus JSON payload.
pub fn encode_handoff(request: &HandoffRequest) -> Result<Vec<u8>, ProtocolError> {
    let payload = serde_json::to_vec(request).map_err(ProtocolError::Json)?;
    let length = u32::try_from(payload.len()).map_err(|_| ProtocolError::FrameTooLarge { length: payload.len(), limit: MAX_HANDOFF_BYTES })?;
    if payload.is_empty() || payload.len() > MAX_HANDOFF_BYTES {
        return Err(ProtocolError::FrameTooLarge { length: payload.len(), limit: MAX_HANDOFF_BYTES });
    }
    let mut out = Vec::with_capacity(payload.len() + 4);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Decodes a handoff payload (without the 4-byte length prefix), bounded before allocation.
pub fn decode_handoff(payload: &[u8]) -> Result<HandoffRequest, ProtocolError> {
    if payload.is_empty() || payload.len() > MAX_HANDOFF_BYTES {
        return Err(ProtocolError::FrameTooLarge { length: payload.len(), limit: MAX_HANDOFF_BYTES });
    }
    serde_json::from_slice(payload).map_err(ProtocolError::Json)
}

/// Key event direction for [`BridgeRequest::Key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyEventKind {
    KeyInput,
    KeyUp,
}

/// Mouse event kind for [`BridgeRequest::Mouse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseEventKind {
    ButtonDown,
    ButtonUp,
    Move,
}

/// Ext text input event kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtTextInputKind {
    Input,
    End,
}

/// Authoritative, unscaled Writer page rectangle in document twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Current single-column Writer page geometry; unlike document size, excludes gaps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageGeometry {
    pub width_twips: u32,
    pub height_twips: u32,
    pub page_count: u32,
    pub pages: Vec<PageRect>,
}

impl PageGeometry {
    /// Reject partial, oversized, overlapping or out-of-bounds snapshots.
    pub fn is_valid(&self) -> bool {
        const MAX_TWIPS: u32 = 1_000_000;
        const MAX_PAGES: usize = 1024;
        if self.width_twips == 0
            || self.height_twips == 0
            || self.width_twips > MAX_TWIPS
            || self.height_twips > MAX_TWIPS
            || usize::try_from(self.page_count).ok() != Some(self.pages.len())
            || self.pages.is_empty()
            || self.pages.len() > MAX_PAGES
        {
            return false;
        }
        let mut previous_bottom = 0;
        for page in &self.pages {
            if page.width == 0
                || page.height == 0
                || page.y < previous_bottom
                || page.x.checked_add(page.width).is_none_or(|right| right > self.width_twips)
                || page.y.checked_add(page.height).is_none_or(|bottom| bottom > self.height_twips)
            {
                return false;
            }
            previous_bottom = page.y + page.height;
        }
        true
    }
}

// This optional feature distinguishes an explicit unavailable snapshot from a
// malformed response which omits its required geometry field.
fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

/// Request from the Rust supervisor to the C++ bridge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeRequest {
    Hello {
        protocol: u16,
        client: String,
    },
    Open {
        name: String,
    },
    PaintTile {
        width: u32,
        height: u32,
        x_twips: i32,
        y_twips: i32,
    },
    Key {
        event: KeyEventKind,
        char_code: u32,
        key_code: u32,
        #[serde(default)]
        modifiers: u32,
    },
    Mouse {
        event: MouseEventKind,
        x: i32,
        y: i32,
        count: i32,
        button: i32,
        modifiers: i32,
    },
    ExtTextInput {
        event: ExtTextInputKind,
        text: String,
    },
    Command {
        command: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<String>,
    },
    State,
    PageGeometry,
    SetViewReadOnly {
        enabled: bool,
    },
    Save {
        name: String,
        format: String,
    },
    Shutdown,
}

impl BridgeRequest {
    pub fn hello(client: impl Into<String>) -> Self {
        Self::Hello { protocol: PROTOCOL_VERSION, client: client.into() }
    }
}

/// Asynchronous callback forwarded as a [`FrameKind::State`] JSON frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeEvent {
    Callback { kind: String, payload: String },
}

/// Reply from the C++ bridge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeResponse {
    Hello {
        protocol: u16,
        product: String,
        version: String,
        build_id: String,
        lok_ready: bool,
    },
    DocumentOpened {
        width_twips: i64,
        height_twips: i64,
        tile_mode: i32,
    },
    Tile {
        width: u32,
        height: u32,
        tile_mode: i32,
        byte_len: u32,
    },
    Accepted {
        operation: String,
    },
    ViewReadOnlySet {
        enabled: bool,
        view_id: i32,
    },
    State {
        selection: String,
        #[serde(default)]
        truncated: bool,
    },
    PageGeometry {
        #[serde(deserialize_with = "required_option")]
        geometry: Option<PageGeometry>,
    },
    Saved {
        name: String,
        format: String,
        bytes: u64,
    },
    Bye,
    Error {
        code: String,
        message: String,
    },
}

/// Bounded FIFO of frames used between producer and consumer threads.
#[derive(Debug)]
pub struct FrameQueue {
    frames: VecDeque<Frame>,
    bytes: usize,
    max_frames: usize,
    max_bytes: usize,
}

impl FrameQueue {
    pub fn new(max_frames: usize, max_bytes: usize) -> Self {
        Self { frames: VecDeque::new(), bytes: 0, max_frames, max_bytes }
    }

    pub fn default_bounded() -> Self {
        Self::new(MAX_QUEUE_FRAMES, MAX_QUEUE_BYTES)
    }

    pub fn push(&mut self, frame: Frame) -> Result<(), ProtocolError> {
        let freed = frame.wire_len();
        if self.frames.len() >= self.max_frames || self.bytes.saturating_add(freed) > self.max_bytes {
            return Err(ProtocolError::QueueFull { frames: self.frames.len(), bytes: self.bytes });
        }
        self.bytes += freed;
        self.frames.push_back(frame);
        Ok(())
    }

    pub fn pop(&mut self) -> Option<Frame> {
        let frame = self.frames.pop_front()?;
        self.bytes = self.bytes.saturating_sub(frame.wire_len());
        Some(frame)
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn view_read_only_wire_requires_boolean_and_exact_typed_reply() {
        for enabled in [false, true] {
            let request = BridgeRequest::SetViewReadOnly { enabled };
            let encoded = serde_json::to_string(&request).expect("view request");
            assert_eq!(encoded, format!(r#"{{"type":"set_view_read_only","enabled":{enabled}}}"#));
            assert_eq!(serde_json::from_str::<BridgeRequest>(&encoded).expect("request roundtrip"), request);
            let response = BridgeResponse::ViewReadOnlySet { enabled, view_id: 0 };
            let encoded = serde_json::to_string(&response).expect("view receipt");
            assert_eq!(serde_json::from_str::<BridgeResponse>(&encoded).expect("receipt roundtrip"), response);
        }
        for invalid in [
            r#"{"type":"set_view_read_only","enabled":"true"}"#,
            r#"{"type":"set_view_read_only","enabled":1}"#,
            r#"{"type":"set_view_read_only"}"#,
            r#"{"type":"set_view_read_only","enabled":true,"enabled":false}"#,
        ] {
            assert!(serde_json::from_str::<BridgeRequest>(invalid).is_err());
        }
    }

    #[test]
    fn writer_graphic_selection_requires_exact_bounded_native_receipt() {
        let valid = r#"4604, 1418, 3599, 1799, 0, {"id":"89266601445824","isWriterGraphic":true,"handles":{"rectangle":{}}}"#;
        let receipt = parse_writer_graphic_selection(valid).unwrap_or_else(|| panic!("native graphic receipt"));
        assert_eq!(receipt.id, 89_266_601_445_824);
        assert_eq!(receipt.rect, [4604, 1418, 3599, 1799]);
        assert!(receipt.contains(6405, 2325));
        assert!(!receipt.contains(100, 2325));
        for malformed in [
            "EMPTY",
            "",
            r#"4604,1418,3599,1799,0,{"isWriterGraphic":true}"#,
            r#"4604,1418,3599,1799,0,{"id":"1","isWriterGraphic":false}"#,
            r#"4604,1418,3599,1799,0,{"id":"1","isWriterGraphic":"true"}"#,
            r#"4604,1418,3599,1799,0,{"id":"1","id":"2","isWriterGraphic":true}"#,
            r#"4604,1418,3599,1799,0,{"id":"01","isWriterGraphic":true}"#,
            r#"4604,1418,3599,1799,0,{"id":"0","isWriterGraphic":true}"#,
            r#"4604,1418,3599,1799,0,{"id":"18446744073709551616","isWriterGraphic":true}"#,
            r#"4604,1418,0,1799,0,{"id":"1","isWriterGraphic":true}"#,
            r#"9999999,1418,3599,1799,0,{"id":"1","isWriterGraphic":true}"#,
            r#"4604,1418,3599,1799,NaN,{"id":"1","isWriterGraphic":true}"#,
            r#"4604,1418,3599,1799,0,{"id":"1","isWriterGraphic":true} trailing"#,
        ] {
            assert!(parse_writer_graphic_selection(malformed).is_none(), "{malformed}");
        }
        assert!(parse_writer_graphic_selection(&"x".repeat(64 * 1024 + 1)).is_none());
    }

    use std::io::Cursor;

    use super::*;

    #[test]
    fn authoritative_geometry_rejects_partial_overlap_or_invalid_wire() {
        let p = PageRect { x: 284, y: 284, width: 11906, height: 16838 };
        let q = PageRect { x: 284, y: 17406, width: 16838, height: 11906 };
        let r = PageRect { y: 29596, ..q };
        let valid = PageGeometry { width_twips: 17406, height_twips: 41786, page_count: 3, pages: vec![p, q, r] };
        assert!(valid.is_valid());
        let response = BridgeResponse::PageGeometry { geometry: Some(valid.clone()) };
        let wire = serde_json::to_string(&response).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(serde_json::from_str::<BridgeResponse>(&wire).unwrap_or_else(|e| panic!("{e}")), response);
        for geometry in [
            PageGeometry { page_count: 2, ..valid.clone() },
            PageGeometry { page_count: 0, pages: vec![], ..valid.clone() },
            PageGeometry { page_count: 2, pages: vec![p, PageRect { y: 100, ..q }], ..valid.clone() },
            PageGeometry { page_count: 1, pages: vec![PageRect { width: 0, ..p }], ..valid.clone() },
            PageGeometry { page_count: 1, pages: vec![PageRect { x: u32::MAX, ..p }], ..valid.clone() },
            PageGeometry { page_count: 1, pages: vec![PageRect { y: 40000, ..p }], ..valid.clone() },
            PageGeometry { page_count: 1025, pages: vec![p; 1025], ..valid.clone() },
            PageGeometry { width_twips: 1_000_001, ..valid.clone() },
        ] {
            assert!(!geometry.is_valid());
        }
        for invalid in [
            r#"{"type":"page_geometry"}"#,
            r#"{"type":"page_geometry","geometry":{"width_twips":50,"height_twips":50,"pages":[]}}"#,
            r#"{"type":"page_geometry","geometry":{"width_twips":-1,"height_twips":50,"page_count":1,"pages":[]}}"#,
            r#"{"type":"page_geometry","geometry":{"width_twips":50,"height_twips":50,"page_count":1,"pages":[{"x":0,"y":0,"width":1,"height":2,"raw":"bad"}]}}"#,
            r#"{"type":"page_geometry","geometry":{"width_twips":50,"height_twips":50,"page_count":1,"pages":[{"x":0,"y":0,"width":1}]}}"#,
        ] {
            assert!(serde_json::from_str::<BridgeResponse>(invalid).is_err());
        }
        assert_eq!(
            serde_json::from_str::<BridgeResponse>(r#"{"type":"page_geometry","geometry":null}"#).unwrap_or_else(|e| panic!("{e}")),
            BridgeResponse::PageGeometry { geometry: None }
        );
        assert_eq!(serde_json::to_string(&BridgeRequest::PageGeometry).unwrap_or_else(|e| panic!("{e}")), r#"{"type":"page_geometry"}"#);
    }

    fn hello_frame() -> Frame {
        Frame::json(&BridgeRequest::hello("test")).unwrap_or_else(|error| panic!("encode: {error}"))
    }

    #[test]
    fn roundtrips_json_state_bytes() {
        let hello = hello_frame();
        let mut wire = Vec::new();
        write_frame(&mut wire, &hello).unwrap_or_else(|error| panic!("write: {error}"));
        let mut cursor = Cursor::new(wire);
        let back = read_frame(&mut cursor).unwrap_or_else(|error| panic!("read: {error}")).unwrap_or_else(|| panic!("missing frame"));
        assert_eq!(back, hello);
        let request: BridgeRequest = back.decode_json().unwrap_or_else(|error| panic!("decode: {error}"));
        assert_eq!(request, BridgeRequest::hello("test"));

        let state = Frame::state(&serde_json::json!({"page": 1})).unwrap_or_else(|error| panic!("state: {error}"));
        let any: serde_json::Value = state.decode_state().unwrap_or_else(|error| panic!("state decode: {error}"));
        assert_eq!(any["page"], 1);

        let bytes = Frame::bytes(vec![1, 2, 3]).unwrap_or_else(|error| panic!("bytes: {error}"));
        let mut wire = Vec::new();
        write_frame(&mut wire, &bytes).unwrap_or_else(|error| panic!("write bytes: {error}"));
        let mut cursor = Cursor::new(wire);
        assert_eq!(read_frame(&mut cursor).unwrap_or_else(|error| panic!("read bytes: {error}")), Some(bytes));
    }

    #[test]
    fn eof_is_clean_but_truncated_header_and_body_fail() {
        let mut empty = Cursor::new(Vec::<u8>::new());
        assert!(read_frame(&mut empty).unwrap_or_else(|error| panic!("eof: {error}")).is_none());

        let mut cut_header = Cursor::new(vec![0, 0, 0]);
        assert!(matches!(read_frame(&mut cut_header), Err(ProtocolError::Truncated { expected: 3, read: 2 })));

        let mut cut_body = Cursor::new(vec![0, 0, 0, 5, 1, b'{']);
        assert!(matches!(read_frame(&mut cut_body), Err(ProtocolError::Truncated { expected: 5, read: 2 })));
    }

    #[test]
    fn rejects_zero_oversized_invalid_and_malformed() {
        let mut zero = Cursor::new(vec![0, 0, 0, 0]);
        assert!(matches!(read_frame(&mut zero), Err(ProtocolError::ZeroLength)));

        let mut oversized = Cursor::new(((MAX_FRAME_BYTES as u32) + 1).to_be_bytes().to_vec());
        assert!(matches!(read_frame(&mut oversized), Err(ProtocolError::FrameTooLarge { .. })));

        let mut invalid = Cursor::new(vec![0, 0, 0, 2, 9, 0]);
        assert!(matches!(read_frame(&mut invalid), Err(ProtocolError::InvalidKind(9))));

        let payload = b"{not-json}".to_vec();
        let frame = Frame { kind: FrameKind::Json, payload };
        assert!(matches!(frame.decode_json::<BridgeRequest>(), Err(ProtocolError::Json(_))));

        let mut wrong = Cursor::new(Vec::new());
        let frame = Frame::bytes(vec![1]).unwrap_or_else(|error| panic!("bytes: {error}"));
        assert!(write_frame(&mut wrong, &frame).is_ok());
        assert!(matches!(frame.decode_json::<BridgeRequest>(), Err(ProtocolError::WrongKind(FrameKind::Bytes))));
    }

    #[test]
    fn frame_cap_applies_to_constructors_and_writers() {
        let too_big = vec![0_u8; MAX_FRAME_BYTES];
        assert!(matches!(Frame::bytes(too_big.clone()), Err(ProtocolError::FrameTooLarge { .. })));
        let frame = Frame { kind: FrameKind::Bytes, payload: too_big };
        let mut sink = Cursor::new(Vec::new());
        assert!(matches!(write_frame(&mut sink, &frame), Err(ProtocolError::FrameTooLarge { .. })));
    }

    #[test]
    fn tile_size_caps_and_overflow_are_rejected() {
        assert_eq!(validate_tile_size(512, 512).ok(), Some(512 * 512 * 4));
        assert!(matches!(validate_tile_size(0, 512), Err(ProtocolError::InvalidTile { .. })));
        assert!(matches!(validate_tile_size(2048, 512), Err(ProtocolError::InvalidTile { .. })));
        assert!(matches!(validate_tile_size(u32::MAX, u32::MAX), Err(ProtocolError::InvalidTile { .. })));
        assert_eq!(validate_tile_size(1024, 1024).ok(), Some(4 * 1024 * 1024));
    }

    #[test]
    fn new_bridge_messages_roundtrip_and_file_names_are_lexical() {
        let requests = [
            BridgeRequest::Open { name: "source.odt".into() },
            BridgeRequest::PaintTile { width: 256, height: 256, x_twips: 0, y_twips: 0 },
            BridgeRequest::Key { event: KeyEventKind::KeyInput, char_code: 88, key_code: 0, modifiers: KEY_MODIFIER_SHIFT },
            BridgeRequest::Mouse { event: MouseEventKind::Move, x: 10, y: 20, count: 1, button: 1, modifiers: 0 },
            BridgeRequest::ExtTextInput { event: ExtTextInputKind::Input, text: "xin chào".into() },
            BridgeRequest::Command { command: ".uno:Bold".into(), args: Some("{\"Bold\":{\"type\":\"boolean\",\"value\":\"true\"}}".into()) },
            BridgeRequest::State,
            BridgeRequest::Save { name: "saved.pdf".into(), format: "pdf".into() },
        ];
        for request in requests {
            let frame = Frame::json(&request).unwrap_or_else(|error| panic!("encode: {error}"));
            let decoded: BridgeRequest = frame.decode_json().unwrap_or_else(|error| panic!("decode: {error}"));
            assert_eq!(decoded, request);
        }
        let response = BridgeResponse::Tile { width: 256, height: 256, tile_mode: 1, byte_len: 256 * 256 * 4 };
        let frame = Frame::json(&response).unwrap_or_else(|error| panic!("encode: {error}"));
        assert_eq!(frame.decode_json::<BridgeResponse>().unwrap_or_else(|error| panic!("decode: {error}")), response);
        let event = BridgeEvent::Callback { kind: "LOK_CALLBACK_STATE_CHANGED".into(), payload: "{}".into() };
        let frame = Frame::state(&event).unwrap_or_else(|error| panic!("encode event: {error}"));
        assert_eq!(frame.decode_state::<BridgeEvent>().unwrap_or_else(|error| panic!("decode event: {error}")), event);
        assert!(validate_file_name("source.odt"));
        assert!(!validate_file_name("../source.odt"));
        assert!(!validate_file_name("a/b.odt"));
        assert!(!validate_file_name(".hidden"));
        assert!(!validate_file_name(""));
    }

    #[test]
    fn bounded_queue_caps_frames_and_bytes_and_frees_on_pop() {
        let frame = Frame::bytes(vec![1, 2, 3]).unwrap_or_else(|error| panic!("bytes: {error}"));
        let mut queue = FrameQueue::new(2, 1000);
        assert!(queue.push(frame.clone()).is_ok());
        assert!(queue.push(frame.clone()).is_ok());
        assert!(matches!(queue.push(frame.clone()), Err(ProtocolError::QueueFull { frames: 2, .. })));
        assert!(queue.pop().is_some());
        assert!(queue.push(frame).is_ok());

        let mut bytes_capped = FrameQueue::new(10, 8);
        let frame = Frame::bytes(vec![0; 10]).unwrap_or_else(|error| panic!("bytes: {error}"));
        assert!(matches!(bytes_capped.push(frame), Err(ProtocolError::QueueFull { .. })));
        assert_eq!(bytes_capped.bytes(), 0);
    }
    #[test]
    fn handoff_roundtrip_is_bounded() {
        let request = HandoffRequest { protocol: HANDOFF_PROTOCOL_VERSION, client: "pho-docs/ui".into(), paths: vec!["/tmp/hello.odt".into()] };
        let bytes = encode_handoff(&request).unwrap_or_else(|error| panic!("encode: {error}"));
        let length = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        assert_eq!(length, bytes.len() - 4);
        assert_eq!(decode_handoff(&bytes[4..]).unwrap_or_else(|error| panic!("decode: {error}")), request);
        assert!(encode_handoff(&HandoffRequest { paths: vec!["x".repeat(MAX_HANDOFF_BYTES)], ..request }).is_err());
        assert!(decode_handoff(&vec![b' '; MAX_HANDOFF_BYTES + 1]).is_err());
    }
}
