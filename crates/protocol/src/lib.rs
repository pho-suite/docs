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

/// Handshake request from the Rust supervisor to the C++ bridge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeRequest {
    Hello { protocol: u16, client: String },
    Shutdown,
}

impl BridgeRequest {
    pub fn hello(client: impl Into<String>) -> Self {
        Self::Hello { protocol: PROTOCOL_VERSION, client: client.into() }
    }
}

/// Handshake or command reply from the C++ bridge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeResponse {
    Hello { protocol: u16, product: String, version: String, build_id: String, lok_ready: bool },
    Bye,
    Error { code: String, message: String },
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
    use std::io::Cursor;

    use super::*;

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
}
