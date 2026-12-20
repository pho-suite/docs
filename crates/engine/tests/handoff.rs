#![cfg(target_os = "linux")]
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

fn wait_poll(server: &mut HandoffServer) -> Vec<pho_docs_engine::HandoffEvent> {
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
    let mut server = HandoffServer::bind(&state).unwrap_or_else(|e| panic!("bind: {e}"));
    let meta = fs::symlink_metadata(socket_path(&state)).unwrap_or_else(|e| panic!("meta: {e}"));
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    assert!(matches!(HandoffServer::bind(&state), Err(HandoffError::AlreadyRunning) | Err(HandoffError::Io(_))));
    send_handoff(&state, std::slice::from_ref(&doc)).unwrap_or_else(|e| panic!("send: {e}"));
    let events = wait_poll(&mut server);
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
    let mut server = HandoffServer::bind(&state).unwrap_or_else(|e| panic!("bind: {e}"));
    let socket = socket_path(&state);

    // oversized declared length rejected before allocation
    let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("connect: {e}"));
    stream.write_all(&((MAX_HANDOFF_BYTES as u32) + 1).to_be_bytes()).unwrap_or_else(|e| panic!("{e}"));
    drop(stream);
    let events = wait_poll(&mut server);
    assert!(events.iter().any(|event| event.error.as_deref().is_some_and(|msg| msg.contains("cap") || msg.contains("length"))));

    // malformed JSON
    let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("connect: {e}"));
    let body = b"{not-json";
    stream.write_all(&(body.len() as u32).to_be_bytes()).unwrap_or_else(|e| panic!("{e}"));
    stream.write_all(body).unwrap_or_else(|e| panic!("{e}"));
    drop(stream);
    let events = wait_poll(&mut server);
    assert!(events.iter().any(|event| event.error.is_some()));

    // traversal and symlink path frames rejected by receiver
    for bad in ["../escape.odt", "relative.odt"] {
        let raw = encode_handoff(&HandoffRequest { protocol: 1, client: "test".into(), paths: vec![bad.into()] }).unwrap_or_else(|e| panic!("{e}"));
        let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("{e}"));
        stream.write_all(&raw).unwrap_or_else(|e| panic!("{e}"));
        drop(stream);
        let events = wait_poll(&mut server);
        assert!(events.iter().any(|event| event.error.is_some()));
    }
    let link = temp.path().join("link.odt");
    symlink(&doc, &link).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(send_handoff(&state, std::slice::from_ref(&link)), Err(HandoffError::UnsafePath(_))));
    let inside = state.join("pho-docs").join("inside.odt");
    assert!(matches!(send_handoff(&state, &[inside]), Err(HandoffError::UnsafePath(_))));
    let seed_dir = state.join("pho-docs-new");
    fs::create_dir_all(&seed_dir).unwrap_or_else(|e| panic!("{e}"));
    fs::set_permissions(&seed_dir, fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("{e}"));
    let seed = seed_dir.join("Untitled-1.rtf");
    fs::write(&seed, b"{\rtf1}").unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(send_handoff(&state, std::slice::from_ref(&seed)), Err(HandoffError::UnsafePath(_))));
    let raw = encode_handoff(&HandoffRequest { protocol: 1, client: "test".into(), paths: vec![seed.to_string_lossy().into_owned()] })
        .unwrap_or_else(|e| panic!("{e}"));
    let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("{e}"));
    stream.write_all(&raw).unwrap_or_else(|e| panic!("{e}"));
    drop(stream);
    let events = wait_poll(&mut server);
    assert!(events.iter().any(|event| event.error.as_deref().is_some_and(|msg| msg.contains("state directory"))), "{events:?}");
    let missing = temp.path().join("missing.odt");
    assert!(matches!(send_handoff(&state, &[missing]), Err(HandoffError::UnsafePath(_))));
    assert!(matches!(send_handoff(&state, &[]), Err(HandoffError::InvalidData(_))));

    // parent symlink and non-UTF8 paths are rejected by both sender and receiver.
    let parent_link = temp.path().join("parent-link");
    symlink(temp.path(), &parent_link).unwrap_or_else(|e| panic!("{e}"));
    let via_parent = parent_link.join("doc.odt");
    assert!(matches!(send_handoff(&state, std::slice::from_ref(&via_parent)), Err(HandoffError::UnsafePath(_))));
    let raw = encode_handoff(&HandoffRequest { protocol: 1, client: "test".into(), paths: vec![via_parent.to_string_lossy().into_owned()] })
        .unwrap_or_else(|e| panic!("{e}"));
    let mut stream = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("{e}"));
    stream.write_all(&raw).unwrap_or_else(|e| panic!("{e}"));
    drop(stream);
    let events = wait_poll(&mut server);
    assert!(events.iter().any(|event| event.error.as_deref().is_some_and(|msg| msg.contains("symlink"))), "{events:?}");

    let non_utf8 = {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        temp.path().join(OsString::from_vec(b"bad-\xff.odt".to_vec()))
    };
    fs::write(&non_utf8, b"PK\x03\x04x").unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(send_handoff(&state, std::slice::from_ref(&non_utf8)), Err(HandoffError::UnsafePath(_))));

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

#[test]
fn poll_is_nonblocking_for_partial_and_empty_connections() {
    let temp = TempDir::new("nonblock");
    let state = state_root(&temp);
    let mut server = HandoffServer::bind(&state).unwrap_or_else(|e| panic!("bind: {e}"));
    let socket = socket_path(&state);
    let mut partial = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("{e}"));
    partial.write_all(&[0, 0]).unwrap_or_else(|e| panic!("{e}"));
    let start = Instant::now();
    let events = server.poll();
    assert!(start.elapsed() < Duration::from_millis(150), "poll must not block");
    assert!(events.iter().all(|event| event.error.is_none()), "{events:?}");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut timed_out = false;
    while Instant::now() < deadline {
        let events = server.poll();
        if events.iter().any(|event| event.error.as_deref().is_some_and(|msg| msg.contains("timed out"))) {
            timed_out = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(timed_out, "partial frame should time out without blocking UI");
    drop(partial);
    let empty = UnixStream::connect(&socket).unwrap_or_else(|e| panic!("{e}"));
    drop(empty);
    std::thread::sleep(Duration::from_millis(20));
    let events = server.poll();
    assert!(events.is_empty(), "empty probe connections are ignored: {events:?}");
}

#[test]
fn concurrent_bind_yields_one_server_and_one_already_running() {
    use std::sync::{Arc, Barrier};
    for round in 0..50_u32 {
        let temp = TempDir::new("race");
        let state = state_root(&temp);
        if round % 2 == 1 {
            // Leave a dead-owned socket entry so both threads race stale cleanup too.
            let dir = state.join("pho-docs");
            fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("{e}"));
            let stale = UnixListener::bind(socket_path(&state)).unwrap_or_else(|e| panic!("{e}"));
            fs::set_permissions(socket_path(&state), fs::Permissions::from_mode(0o600)).unwrap_or_else(|e| panic!("{e}"));
            drop(stale);
        }
        let barrier = Arc::new(Barrier::new(2));
        let mut handles = Vec::new();
        for _ in 0..2 {
            let state = state.clone();
            let barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                HandoffServer::bind(&state)
            }));
        }
        // Keep both resulting servers alive until the assertions finish: dropping a bound
        // server legitimately frees the socket, which would let the other bind succeed.
        let results: Vec<Result<HandoffServer, HandoffError>> =
            handles.into_iter().map(|handle| handle.join().unwrap_or_else(|e| panic!("{e:?}"))).collect();
        let bound = results.iter().filter(|result| result.is_ok()).count();
        let already = results.iter().filter(|result| matches!(result, Err(HandoffError::AlreadyRunning))).count();
        let summary: Vec<&str> = results
            .iter()
            .map(|result| match result {
                Ok(_) => "bound",
                Err(HandoffError::AlreadyRunning) => "already-running",
                Err(_) => "other-error",
            })
            .collect();
        assert_eq!((bound, already), (1, 1), "round {round} (stale={}): {summary:?}", round % 2 == 1);
        drop(results);
    }
}
