#![cfg(unix)]
use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use pho_docs_engine::{HandoffError, HandoffServer, send_handoff, socket_path};
use pho_docs_protocol::{HandoffRequest, MAX_HANDOFF_BYTES, encode_handoff};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
        let path =
            std::env::temp_dir().join(format!("pho-docs-handoff-{name}-{}-{nanos}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("temp: {e}"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("chmod: {e}"));
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn user_doc(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, b"PK\x03\x04doc").unwrap_or_else(|e| panic!("doc: {e}"));
        path
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_poll(server: &HandoffServer) -> Vec<pho_docs_engine::HandoffEvent> {
    let start = Instant::now();
    loop {
        let events = server.poll();
        if !events.is_empty() {
            return events;
        }
        if start.elapsed() > Duration::from_secs(2) {
            panic!("handoff poll timed out");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn state_root(temp: &TempDir) -> PathBuf {
    temp.path().join("state")
}

#[test]
fn server_receives_valid_paths_and_rejects_stale_and_active_binds() {
    let temp = TempDir::new("basic");
    let state = state_root(&temp);
    let doc = temp.user_doc("hello.odt");
    // stale socket file (listener dropped, mode 0600) is cleaned and replaced
    fs::create_dir_all(state.join("pho-docs")).unwrap_or_else(|e| panic!("{e}"));
    fs::set_permissions(state.join("pho-docs"), fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("{e}"));
    {
        let stale = UnixListener::bind(socket_path(&state)).unwrap_or_else(|e| panic!("stale: {e}"));
        drop(stale);
    }
    fs::set_permissions(socket_path(&state), fs::Permissions::from_mode(0o600)).unwrap_or_else(|e| panic!("{e}"));
    let server = HandoffServer::bind(&state).unwrap_or_else(|e| panic!("bind: {e}"));
    let meta = fs::symlink_metadata(socket_path(&state)).unwrap_or_else(|e| panic!("meta: {e}"));
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    assert!(matches!(HandoffServer::bind(&state), Err(HandoffError::AlreadyRunning) | Err(HandoffError::Io(_))));
    send_handoff(&state, std::slice::from_ref(&doc)).unwrap_or_else(|e| panic!("send: {e}"));
    let events = wait_poll(&server);
    assert_eq!(events.len(), 1);
    assert!(events[0].error.is_none(), "{:?}", events[0].error);
    assert_eq!(events[0].paths, vec![doc]);
    let socket = socket_path(&state);
    drop(server);
    assert!(!socket.exists(), "drop cleans socket");
}

#[test]
fn rejects_oversized_malformed_traversal_symlink_and_wrong_mode() {
    let temp = TempDir::new("neg");
    let state = state_root(&temp);
    let doc = temp.user_doc("doc.odt");
    let server = HandoffServer::bind(&state).unwrap_or_else(|e| panic!("bind: {e}"));
    let socket = socket_path(&state);

    // oversized declared length rejected before allocation
    let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("connect: {e}"));
    stream.write_all(&((MAX_HANDOFF_BYTES as u32) + 1).to_be_bytes()).unwrap_or_else(|e| panic!("{e}"));
    drop(stream);
    let events = wait_poll(&server);
    assert!(events.iter().any(|event| event.error.as_deref().is_some_and(|msg| msg.contains("too large"))));

    // malformed JSON
    let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("connect: {e}"));
    let body = b"{not-json";
    stream.write_all(&(body.len() as u32).to_be_bytes()).unwrap_or_else(|e| panic!("{e}"));
    stream.write_all(body).unwrap_or_else(|e| panic!("{e}"));
    drop(stream);
    let events = wait_poll(&server);
    assert!(events.iter().any(|event| event.error.is_some()));

    // traversal and symlink path frames rejected by receiver
    for bad in ["../escape.odt", "relative.odt"] {
        let raw = encode_handoff(&HandoffRequest { protocol: 1, client: "test".into(), paths: vec![bad.into()] }).unwrap_or_else(|e| panic!("{e}"));
        let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("{e}"));
        stream.write_all(&raw).unwrap_or_else(|e| panic!("{e}"));
        drop(stream);
        let events = wait_poll(&server);
        assert!(events.iter().any(|event| event.error.is_some()));
    }
    let link = temp.path().join("link.odt");
    symlink(&doc, &link).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(send_handoff(&state, std::slice::from_ref(&link)), Err(HandoffError::UnsafePath(_))));
    let inside = state.join("pho-docs").join("inside.odt");
    assert!(matches!(send_handoff(&state, &[inside]), Err(HandoffError::UnsafePath(_))));
    let missing = temp.path().join("missing.odt");
    assert!(matches!(send_handoff(&state, &[missing]), Err(HandoffError::UnsafePath(_))));
    assert!(matches!(send_handoff(&state, &[]), Err(HandoffError::InvalidData(_))));

    // socket mode too broad refused by sender; symlink refused by bind/send
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o644)).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(send_handoff(&state, std::slice::from_ref(&doc)), Err(HandoffError::UnsafePath(_))));
    drop(server);
    let link_socket = temp.path().join("socket-link");
    symlink(&doc, &link_socket).unwrap_or_else(|e| panic!("{e}"));
    symlink(&link_socket, &socket).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(HandoffServer::bind(&state), Err(HandoffError::UnsafePath(_))));
    assert!(matches!(send_handoff(&state, &[doc]), Err(HandoffError::UnsafePath(_))));
}
