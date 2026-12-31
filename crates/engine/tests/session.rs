#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use pho_docs_engine::{Command, CommandResult, EngineConfig, EngineError, RecoveryLimits, Session};
use pho_docs_protocol::{BridgeRequest, BridgeResponse};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!("pho-docs-engine-{name}-{}-{nanos}-{serial}", std::process::id()));
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("test dir: {e}"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("chmod: {e}"));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn config(&self) -> EngineConfig {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_engine_bridge.py");
        let bridge = self.0.join("fake_bridge.py");
        fs::copy(fixture, &bridge).unwrap_or_else(|e| panic!("copy fixture: {e}"));
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("chmod fixture: {e}"));
        let lo = self.0.join("lo");
        fs::create_dir_all(lo.join("program")).unwrap_or_else(|e| panic!("lo program: {e}"));
        fs::create_dir_all(lo.join("share/fonts")).unwrap_or_else(|e| panic!("lo fonts: {e}"));
        fs::write(lo.join("share/fonts/pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|e| panic!("fontconfig: {e}"));
        let state = self.0.join("state");
        let _ = fs::create_dir_all(&state);
        EngineConfig::new(state, bridge, lo.join("program"))
    }

    fn user_doc(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap_or_else(|e| panic!("write doc: {e}"));
        path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn source_bytes() -> &'static [u8] {
    b"PK\x03\x04fake-odt-payload"
}

#[test]
fn open_save_save_as_export_pdf_and_tile_relay() {
    let dir = TestDir::new("lifecycle");
    let config = dir.config();
    let destination = dir.user_doc("report.odt", source_bytes());
    let mut session = Session::open(config, "sess-1", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    assert_eq!(fs::read(session.session_dir().join("source.odt")).unwrap_or_default(), source_bytes());
    assert_eq!(session.document_info().tile_mode, 1);
    assert!(!session.is_dirty());

    // tile relay returns raw bytes
    let reply =
        session.forward(BridgeRequest::PaintTile { width: 8, height: 8, x_twips: 0, y_twips: 0 }).unwrap_or_else(|error| panic!("tile: {error}"));
    assert!(matches!(reply.response, BridgeResponse::Tile { byte_len: 256, .. }));
    assert_eq!(reply.tile.map(|tile| tile.pixels.len()), Some(256));

    // state relay forwards callback event frames
    let reply = session.forward(BridgeRequest::State).unwrap_or_else(|error| panic!("state: {error}"));
    assert_eq!(reply.events.len(), 1);
    assert!(matches!(reply.response, BridgeResponse::State { .. }));

    session.mark_dirty();
    assert!(session.is_dirty());
    let saved = session.execute(Command::Save).unwrap_or_else(|error| panic!("save: {error}"));
    assert_eq!(saved, CommandResult::Saved(destination.clone()));
    assert!(!session.is_dirty());
    assert_eq!(fs::read(&destination).unwrap_or_default(), source_bytes());

    session.mark_dirty();
    let new_doc = dir.path().join("renamed.docx");
    let saved = session.execute(Command::SaveAs(new_doc.clone())).unwrap_or_else(|error| panic!("save-as: {error}"));
    assert_eq!(saved, CommandResult::Saved(new_doc.clone()));
    assert_eq!(session.destination(), new_doc.as_path());
    assert!(new_doc.is_file());
    assert!(!session.is_dirty());

    let pdf = dir.path().join("out.pdf");
    let exported = session.execute(Command::ExportPdf(pdf.clone())).unwrap_or_else(|error| panic!("pdf: {error}"));
    assert_eq!(exported, CommandResult::Exported(pdf.clone()));
    assert_eq!(fs::read(&pdf).unwrap_or_default(), b"%PDF-1.4\nfake\n");

    // existing PDF overwrite requires its own fresh baseline and succeeds when unchanged
    fs::write(&pdf, b"%PDF-old").unwrap_or_else(|e| panic!("write old pdf: {e}"));
    let Err(EngineError::OverwriteRequired(previous)) = session.export_pdf(&pdf) else { panic!("must confirm PDF replacement") };
    assert_eq!(fs::read(&pdf).unwrap_or_default(), b"%PDF-old");
    fs::write(&pdf, b"%PDF-new").unwrap_or_else(|e| panic!("external edit: {e}"));
    assert!(matches!(session.export_pdf_checked(&pdf, Some(&previous)), Err(EngineError::SourceChanged)));
    assert_eq!(fs::read(&pdf).unwrap_or_default(), b"%PDF-new");
    let Err(EngineError::OverwriteRequired(current)) = session.export_pdf(&pdf) else { panic!("must confirm new PDF") };
    session.export_pdf_checked(&pdf, Some(&current)).unwrap_or_else(|error| panic!("pdf overwrite: {error}"));
    assert_eq!(fs::read(&pdf).unwrap_or_default(), b"%PDF-1.4\nfake\n");

    let Err(EngineError::OverwriteRequired(copy)) = session.save_as(&destination) else { panic!("must confirm document replacement") };
    assert!(matches!(session.save_as_checked(&new_doc, Some(&copy)), Err(EngineError::SourceChanged)));
    assert!(matches!(session.save_as_checked(&dir.path().join("other.odt"), Some(&copy)), Err(EngineError::SourceChanged)));
    session.save_as_checked(&destination, Some(&copy)).unwrap_or_else(|error| panic!("confirmed save: {error}"));
    let session_dir = session.session_dir().to_path_buf();
    session.execute(Command::Close).unwrap_or_else(|error| panic!("close: {error}"));
    assert!(!session_dir.exists());
    let error =
        session.forward(BridgeRequest::Save { name: "x.odt".into(), format: "odt".into() }).err().unwrap_or_else(|| panic!("forward save must fail"));
    assert!(matches!(error, EngineError::InvalidReply(_)), "{error}");
}

#[test]
fn source_changed_blocks_overwrite_and_recovery_draft_survives() {
    let dir = TestDir::new("source-changed");
    let mut config = dir.config();
    config.recovery_limits = RecoveryLimits { per_draft: 1024, total: 4096 };
    let destination = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(config, "sess-2", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    assert!(session.recovery_draft_exists());
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    assert!(draft_path.is_file());
    let mode = fs::metadata(&draft_path).unwrap_or_else(|e| panic!("draft meta: {e}")).permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    // second autosave with autosave off does nothing and preserves existing draft
    session.set_autosave(false);
    assert!(!session.autosave().unwrap_or_else(|error| panic!("autosave off: {error}")));
    assert!(draft_path.is_file());
    session.set_autosave(true);

    // destination changes behind our back: save must refuse and leave destination/draft untouched
    fs::write(&destination, b"changed-externally").unwrap_or_else(|e| panic!("external edit: {e}"));
    assert!(matches!(session.save_as(&destination), Err(EngineError::SourceChanged)));
    let error = session.save().err().unwrap_or_else(|| panic!("save must fail"));
    assert!(matches!(error, EngineError::SourceChanged), "{error}");
    assert_eq!(fs::read(&destination).unwrap_or_default(), b"changed-externally");
    assert!(draft_path.is_file());
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap_or_else(|e| panic!("read dir: {e}"))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".pho-docs-"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left behind: {leftovers:?}");

    // explicit discard removes the draft; a later save would still be refused until reopened
    session.discard_draft().unwrap_or_else(|error| panic!("discard: {error}"));
    assert!(!session.recovery_draft_exists());
}

#[test]
fn published_destination_requires_verified_identity_and_expected_bytes_before_reuse() {
    use pho_docs_engine::RecoveryStore;
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::{Duration, Instant};

    const PREFIX: &[u8] = b"NEW durable synthetic bytes\n";
    const ALTERED: &[u8] = b"BAD durable synthetic bytes\n";
    const PAYLOAD: usize = 32 * 1024 * 1024;
    let mut expected = PREFIX.to_vec();
    expected.resize(PREFIX.len() + PAYLOAD, b'x');
    for (save_as, fault) in [(false, "permission"), (true, "permission"), (false, "altered"), (true, "replaced")] {
        let dir = TestDir::new(fault);
        let config = dir.config();
        let source = dir.user_doc("original.txt", b"old source\n");
        let target = if save_as { dir.path().join("destination.txt") } else { source.clone() };
        let old_inode = fs::metadata(&target).ok().map(|m| m.ino());
        let fixture = dir.path().join("fake_bridge.py");
        let script = fs::read_to_string(&fixture).unwrap_or_else(|error| panic!("read fixture: {error}"));
        let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
        assert_eq!(script.matches(receipt).count(), 1);
        let injected = format!(
            "        if fmt == 'txt':\n            (session_dir / name).write_bytes(b'NEW durable synthetic bytes\\n' + b'x' * (32*1024*1024))\n{receipt}"
        );
        fs::write(&fixture, script.replace(receipt, &injected)).unwrap_or_else(|error| panic!("inject synthetic export: {error}"));
        let mut session = Session::open(config, "published-baseline", &source).unwrap_or_else(|error| panic!("open: {error}"));
        let old_key = session.recovery_key().to_owned();
        let target_key = RecoveryStore::key_for_path(&target);
        let draft_bytes = include_bytes!("../../../sample/p0/hello.odt");
        let old_draft = session.recovery().write_draft(&old_key, draft_bytes, true).unwrap_or_else(|error| panic!("old draft: {error}"));
        let target_draft =
            save_as.then(|| session.recovery().write_draft(&target_key, draft_bytes, true).unwrap_or_else(|error| panic!("target draft: {error}")));
        let replacement = dir.path().join("replacement.txt");
        if fault == "replaced" {
            // Same expected bytes but a distinct, already-existing inode.
            fs::write(&replacement, &expected).unwrap_or_else(|error| panic!("replacement fixture: {error}"));
        }
        session.mark_dirty();
        let barrier = Arc::new(Barrier::new(2));
        let watch_barrier = barrier.clone();
        let watched = target.clone();
        let watcher = thread::spawn(move || {
            watch_barrier.wait();
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(15) {
                if let Ok(metadata) = fs::metadata(&watched)
                    && Some(metadata.ino()) != old_inode
                    && metadata.len() > PAYLOAD as u64
                {
                    let mode = metadata.permissions().mode();
                    match fault {
                        "permission" => fs::set_permissions(&watched, fs::Permissions::from_mode(0o000))
                            .unwrap_or_else(|error| panic!("synthetic permission: {error}")),
                        "altered" => {
                            let mut file =
                                fs::OpenOptions::new().write(true).open(&watched).unwrap_or_else(|error| panic!("synthetic external edit: {error}"));
                            file.write_all(ALTERED).unwrap_or_else(|error| panic!("synthetic write: {error}"));
                            file.sync_all().unwrap_or_else(|error| panic!("synthetic sync: {error}"));
                        }
                        "replaced" => fs::rename(&replacement, &watched).unwrap_or_else(|error| panic!("synthetic replacement: {error}")),
                        _ => panic!("unknown fixture fault"),
                    }
                    return Some((mode, metadata.ino()));
                }
                thread::yield_now();
            }
            None
        });
        barrier.wait();
        let saved = if save_as { session.save_as(&target) } else { session.save() };
        let (mode, published_inode) =
            watcher.join().unwrap_or_else(|_| panic!("observer thread panicked")).unwrap_or_else(|| panic!("synthetic observer did not trigger"));
        if fault == "permission" {
            fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o777))
                .unwrap_or_else(|error| panic!("restore synthetic permission: {error}"));
        }
        assert_eq!(saved.unwrap_or_else(|error| panic!("publication should succeed: {error}")), target);
        assert_eq!(session.destination(), target.as_path());
        assert_eq!(session.recovery_key(), target_key);
        assert!(!session.destination_baseline_verified(), "{fault}: verification must not adopt uncertain bytes or identity");
        assert!(!session.is_dirty(), "publication completed");
        let actual = fs::read(&target).unwrap_or_else(|error| panic!("target: {error}"));
        let mut expected_current = expected.clone();
        if fault == "altered" {
            expected_current[..ALTERED.len()].copy_from_slice(ALTERED);
        }
        assert_eq!(actual, expected_current);
        let observed_inode = fs::metadata(&target).unwrap_or_else(|error| panic!("metadata: {error}")).ino();
        assert_eq!(observed_inode != published_inode, fault == "replaced");
        assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
        assert_eq!(fs::read(session.session_dir().join("source.txt")).unwrap_or_default(), expected);
        if save_as {
            assert_eq!(fs::read(&source).unwrap_or_default(), b"old source\n");
        }
        assert!(matches!(session.save(), Err(EngineError::DestinationBaselineUnverified)));
        let other = dir.path().join("other.txt");
        assert!(matches!(session.save_as(&other), Err(EngineError::DestinationBaselineUnverified)));
        assert!(!other.exists());
        assert!(matches!(session.restart_core(), Err(EngineError::DestinationBaselineUnverified)));
        assert!(matches!(session.restore_draft(), Err(EngineError::DestinationBaselineUnverified)));
        session.mark_dirty();
        assert!(matches!(session.autosave(), Err(EngineError::DestinationBaselineUnverified)));
        assert_eq!(fs::read(&target).unwrap_or_default(), actual);
        assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
        if let Some(target_draft) = target_draft {
            assert_eq!(fs::read(&target_draft).unwrap_or_default(), draft_bytes);
        }
        session.close().unwrap_or_else(|error| panic!("close: {error}"));
        let reopened = Session::open(dir.config(), "verified-reopen", &target).unwrap_or_else(|error| panic!("explicit reopen: {error}"));
        assert!(reopened.destination_baseline_verified());
        assert_eq!(fs::read(reopened.session_dir().join("source.txt")).unwrap_or_default(), actual);
    }
}

#[test]
fn recovery_success_clears_draft_and_crash_breaker_stops_after_two() {
    let dir = TestDir::new("recovery");
    let config = dir.config();
    let destination = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(config, "sess-3", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    assert!(session.recovery_draft_exists());
    session.save().unwrap_or_else(|error| panic!("save: {error}"));
    assert!(!session.recovery_draft_exists());

    assert!(session.record_core_crash());
    assert!(session.crash_breaker().auto_reopen_allowed());
    assert!(!session.record_core_crash());
    assert!(!session.crash_breaker().auto_reopen_allowed());
    session.reset_crash_streak();
    assert!(session.crash_breaker().auto_reopen_allowed());
}

#[test]
fn rejects_symlink_fifo_oversize_and_symlink_destination() {
    let dir = TestDir::new("unsafe");
    let mut config = dir.config();
    config.max_document_bytes = 64;

    let real = dir.user_doc("real.odt", source_bytes());
    let link = dir.path().join("link.odt");
    std::os::unix::fs::symlink(&real, &link).unwrap_or_else(|e| panic!("symlink: {e}"));
    let error = Session::open(config.clone(), "s1", &link).err().unwrap_or_else(|| panic!("symlink open must fail"));
    assert!(matches!(error, EngineError::UnsafePath(_)), "{error}");

    let fifo = dir.path().join("pipe.odt");
    let status = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap_or_else(|e| panic!("mkfifo: {e}"));
    assert!(status.success());
    let error = Session::open(config.clone(), "s2", &fifo).err().unwrap_or_else(|| panic!("fifo open must fail"));
    assert!(matches!(error, EngineError::UnsafePath(_)), "{error}");

    let big = dir.user_doc("big.odt", &[b'x'; 65]);
    let error = Session::open(config.clone(), "s3", &big).err().unwrap_or_else(|| panic!("big open must fail"));
    assert!(matches!(error, EngineError::TooLarge(_)), "{error}");

    let doc = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(config, "s4", &doc).unwrap_or_else(|error| panic!("open: {error}"));
    let target = dir.user_doc("target.txt", b"do-not-touch");
    let dest_link = dir.path().join("dest-link.pdf");
    std::os::unix::fs::symlink(&target, &dest_link).unwrap_or_else(|e| panic!("dest symlink: {e}"));
    let relative = Path::new("relative.odt");
    let error = session.save_as(relative).err().unwrap_or_else(|| panic!("relative path must fail"));
    assert!(matches!(error, EngineError::UnsafePath(_)), "{error}");
    let dotdot = dir.path().join("sub/../escape.odt");
    let _ = fs::create_dir_all(dir.path().join("sub"));
    let error = session.save_as(&dotdot).err().unwrap_or_else(|| panic!("dotdot path must fail"));
    assert!(matches!(error, EngineError::UnsafePath(_)), "{error}");
    let state_path = session.recovery().root().join("inside.odt");
    let error = session.save_as(&state_path).err().unwrap_or_else(|| panic!("state path must fail"));
    assert!(matches!(error, EngineError::UnsafePath(_)), "{error}");
    let error = session.forward(BridgeRequest::Shutdown).err().unwrap_or_else(|| panic!("shutdown forward must fail"));
    assert!(matches!(error, EngineError::InvalidReply(_)), "{error}");
    let error = session.export_pdf(&dest_link).err().unwrap_or_else(|| panic!("symlink dest must fail"));
    assert!(matches!(error, EngineError::UnsafePath(_)), "{error}");
    assert_eq!(fs::read(&target).unwrap_or_default(), b"do-not-touch");
}

#[test]
fn txt_save_utf8_and_permissions_preserved_on_overwrite() {
    let dir = TestDir::new("perm");
    let config = dir.config();
    let destination = dir.user_doc("doc.odt", source_bytes());
    fs::set_permissions(&destination, fs::Permissions::from_mode(0o640)).unwrap_or_else(|e| panic!("chmod doc: {e}"));
    let mut session = Session::open(config, "sess-5", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    session.save().unwrap_or_else(|error| panic!("save: {error}"));
    let mode = fs::metadata(&destination).unwrap_or_else(|e| panic!("meta: {e}")).permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);

    let txt = dir.path().join("out.txt");
    session.save_as(&txt).unwrap_or_else(|error| panic!("txt save-as: {error}"));
    assert_eq!(fs::read(&txt).unwrap_or_default(), source_bytes());

    // A TXT document whose exported bytes are not UTF-8 must be rejected, not written.
    let bad = dir.user_doc("bad.txt", &[0xff, 0xfe, b'x']);
    let mut bad_session = Session::open(dir.config(), "sess-bad-txt", &bad).unwrap_or_else(|error| panic!("open bad txt: {error}"));
    bad_session.mark_dirty();
    let error = bad_session.save().err().unwrap_or_else(|| panic!("non-UTF-8 TXT save must fail"));
    assert!(matches!(error, EngineError::InvalidDocument(_)), "{error}");
    assert_eq!(fs::read(&bad).unwrap_or_default(), &[0xff, 0xfe, b'x']);
}

#[test]
fn blank_document_seed_is_private_and_new() {
    let dir = TestDir::new("blank");
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap_or_else(|error| panic!("{error}"));
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap_or_else(|error| panic!("{error}"));
    let path = pho_docs_engine::create_blank_document(&state, 1).unwrap_or_else(|error| panic!("blank: {error}"));
    let parent = path.parent().unwrap_or_else(|| panic!("parent"));
    assert_eq!(path.file_name().and_then(|name| name.to_str()), Some("Untitled-1.rtf"));
    assert!(fs::read(&path).unwrap_or_default().starts_with(b"{\\rtf1"));
    assert_eq!(fs::metadata(&state).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o755, "shared state root mode must not change");
    assert_eq!(fs::metadata(parent).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o700);
    assert_eq!(fs::metadata(&path).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o600);
    assert!(
        matches!(pho_docs_engine::create_blank_document(&state, 1), Err(EngineError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists)
    );
    let link = dir.path().join("state-link");
    symlink(&state, &link).unwrap_or_else(|error| panic!("symlink: {error}"));
    let error = pho_docs_engine::create_blank_document(&link, 2).err().unwrap_or_else(|| panic!("symlink state must fail"));
    assert!(matches!(error, EngineError::Io(_) | EngineError::UnsafePath(_)), "{error}");

    let resolved = pho_docs_engine::resolve_state_root(Path::new("relative-state")).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(resolved, std::env::current_dir().unwrap_or_else(|error| panic!("{error}")).join("relative-state"));
    assert!(matches!(pho_docs_engine::resolve_state_root(Path::new("../escape")), Err(EngineError::UnsafePath(_))));
    assert!(matches!(pho_docs_engine::resolve_state_root(&state.join("x/../y")), Err(EngineError::UnsafePath(_))));

    // Seed paths are blocked for user open/Save As (including another window's seed) and cannot be overwritten/deleted.
    let mut config = dir.config();
    config.state_root = state.clone();
    assert!(matches!(Session::open(config.clone(), "sess-open-seed", &path), Err(EngineError::UnsafePath(_))));
    let other_seed = pho_docs_engine::create_blank_document(&state, 2).unwrap_or_else(|error| panic!("{error}"));
    let doc = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(config.clone(), "sess-save-seed", &doc).unwrap_or_else(|error| panic!("open: {error}"));
    let original = fs::read(&other_seed).unwrap_or_default();
    assert!(matches!(session.save_as(&other_seed), Err(EngineError::UnsafePath(_))));
    assert!(matches!(session.save_as(&path), Err(EngineError::UnsafePath(_))));
    assert_eq!(fs::read(&other_seed).unwrap_or_default(), original, "another seed must stay untouched");
    assert!(path.is_file());
    let mut own = Session::open_seed(config, "sess-open-own-seed", &path).unwrap_or_else(|error| panic!("open seed: {error}"));
    assert_eq!(own.state_root(), state.as_path());
    assert!(matches!(own.save(), Err(EngineError::UnsafePath(_))), "engine save must refuse seed overwrite");
    assert!(path.is_file());
}

#[test]
fn import_image_copies_regular_bounded_files_and_rejects_unsafe_inputs() {
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68,
        65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0, 5, 131, 2, 127, 149, 9, 252, 89, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let dir = TestDir::new("image");
    let doc = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(dir.config(), "sess-image", &doc).unwrap_or_else(|error| panic!("open: {error}"));
    let png = dir.user_doc("picture.png", PNG);
    let imported = session.import_image(&png).unwrap_or_else(|error| panic!("import png: {error}"));
    assert_eq!(imported.parent(), Some(session.session_dir()));
    assert_eq!(imported.file_name().and_then(|name| name.to_str()), Some("image-0.png"));
    assert_eq!(fs::read(&imported).unwrap_or_default(), PNG);
    assert_eq!(fs::metadata(&imported).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o600);
    let second = session.import_image(&png).unwrap_or_else(|error| panic!("import second: {error}"));
    assert_eq!(second.file_name().and_then(|name| name.to_str()), Some("image-1.png"));

    let bad_ext = dir.user_doc("picture.svg", b"<svg/>");
    assert!(matches!(session.import_image(&bad_ext), Err(EngineError::InvalidDocument(_))));
    let empty = dir.user_doc("empty.png", b"");
    assert!(matches!(session.import_image(&empty), Err(EngineError::InvalidDocument(_))));
    let large = dir.user_doc("large.png", &vec![1u8; 10 * 1024 * 1024 + 1]);
    assert!(matches!(session.import_image(&large), Err(EngineError::TooLarge(_))));
    let link = dir.path().join("link.png");
    symlink(&png, &link).unwrap_or_else(|error| panic!("{error}"));
    assert!(matches!(session.import_image(&link), Err(EngineError::UnsafePath(_))));
    let fifo = dir.path().join("pipe.png");
    let status = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap_or_else(|error| panic!("{error}"));
    assert!(status.success());
    assert!(matches!(session.import_image(&fifo), Err(EngineError::UnsafePath(_) | EngineError::Io(_))));
    let dir_path = dir.path().join("folder.png");
    fs::create_dir_all(&dir_path).unwrap_or_else(|error| panic!("{error}"));
    assert!(matches!(session.import_image(&dir_path), Err(EngineError::UnsafePath(_))));
    assert!(matches!(session.import_image(Path::new("relative.png")), Err(EngineError::UnsafePath(_))));
    let seed_dir = dir.config().state_root.join("pho-docs-new");
    fs::create_dir_all(&seed_dir).unwrap_or_else(|error| panic!("{error}"));
    let protected = seed_dir.join("hidden.png");
    fs::copy(&png, &protected).unwrap_or_else(|error| panic!("{error}"));
    assert!(matches!(session.import_image(&protected), Err(EngineError::UnsafePath(_))));
    let listing: Vec<_> = fs::read_dir(session.session_dir())
        .unwrap_or_else(|error| panic!("{error}"))
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("image-"))
        .collect();
    assert_eq!(listing.len(), 2, "failed imports must not leave files: {listing:?}");
}

#[test]
fn restore_draft_loads_draft_and_keeps_it_until_save_or_discard() {
    let dir = TestDir::new("restore");
    let destination = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(dir.config(), "sess-restore", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    let recovered = b"PK\x03\x04recovered-draft-payload";
    fs::write(&draft_path, recovered).unwrap_or_else(|error| panic!("write draft: {error}"));
    assert!(session.restore_draft().unwrap_or_else(|error| panic!("restore: {error}")));
    assert!(session.is_dirty());
    assert_eq!(fs::read(session.session_dir().join("source.odt")).unwrap_or_default(), recovered);
    assert!(session.recovery_draft_exists(), "draft stays until save or explicit discard");
    let saved = session.save().unwrap_or_else(|error| panic!("save restored: {error}"));
    assert_eq!(saved, destination);
    assert_eq!(fs::read(&destination).unwrap_or_default(), recovered);
    assert!(!session.recovery_draft_exists());

    // Invalid draft bytes are refused and left untouched.
    let second = dir.user_doc("second.odt", source_bytes());
    let mut session = Session::open(dir.config(), "sess-restore-bad", &second).unwrap_or_else(|error| panic!("open second: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave second: {error}")));
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    fs::write(&draft_path, b"not-an-odt").unwrap_or_else(|error| panic!("write bad draft: {error}"));
    let error = session.restore_draft().err().unwrap_or_else(|| panic!("bad draft restore must fail"));
    assert!(matches!(error, EngineError::InvalidDocument(_)), "{error}");
    assert!(draft_path.is_file());
}

#[test]
fn restart_core_recovers_dirty_draft_and_discard_clears_it() {
    let dir = TestDir::new("restart");
    let destination = dir.user_doc("doc.odt", source_bytes());
    let mut session = Session::open(dir.config(), "sess-restart", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    let recovered = b"PK\x03\x04restart-draft";
    fs::write(&draft_path, recovered).unwrap_or_else(|error| panic!("write draft: {error}"));
    let restored = session.restart_core().unwrap_or_else(|error| panic!("restart: {error}"));
    assert!(restored);
    assert!(session.is_dirty());
    assert_eq!(fs::read(session.session_dir().join("source.odt")).unwrap_or_default(), recovered);
    session.discard_draft().unwrap_or_else(|error| panic!("discard: {error}"));
    assert!(!session.recovery_draft_exists());

    let clean_reopen = Session::open(dir.config(), "sess-restart-clean", &destination).unwrap_or_else(|error| panic!("open clean: {error}"));
    let mut clean = clean_reopen;
    assert!(!clean.restart_core().unwrap_or_else(|error| panic!("restart clean: {error}")));
    assert!(!clean.is_dirty());
}

#[test]
fn ordered_command_completion_uncertain_blocks_further_writes_and_preserves_recovery() {
    for command in [".uno:ExecuteSearch", ".uno:SelectAll", ".uno:Undo", ".uno:Redo"] {
        for code in ["ordered_completion_timeout", "ordered_completion_unavailable", "disconnect"] {
            let dir = TestDir::new(&format!("{code}-{command}"));
            let config = dir.config();
            let bridge = dir.path().join("fake_bridge.py");
            let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
            let marker = "        command = message.get(\"command\")\n";
            assert_eq!(script.matches(marker).count(), 1);
            let fault = if code == "disconnect" {
                "            raise SystemExit(9)\n".to_owned()
            } else {
                format!("            send({{\"type\":\"error\",\"code\":\"{code}\",\"message\":\"uncertain command\"}})\n            break\n")
            };
            fs::write(&bridge, script.replace(marker, &format!("{marker}        if command == \"{command}\":\n{fault}")))
                .unwrap_or_else(|e| panic!("fault fixture: {e}"));
            let source = dir.user_doc("source.odt", source_bytes());
            let destination = dir.path().join("new.odt");
            let pdf = dir.path().join("new.pdf");
            let mut session = Session::open(config.clone(), "search-uncertain", &source).unwrap_or_else(|e| panic!("open: {e}"));
            session.mark_dirty();
            assert!(session.autosave().unwrap_or_else(|e| panic!("autosave: {e}")));
            let draft = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
            let prior = fs::read(&draft).unwrap_or_else(|e| panic!("draft: {e}"));
            let private = session.session_dir().join(session.source_name());
            let original_private = fs::read(&private).unwrap_or_else(|e| panic!("private: {e}"));
            let err = session.forward(BridgeRequest::Command {
            command: command.to_owned(),
            args: (command == ".uno:ExecuteSearch").then(|| r#"{"SearchItem.SearchString":{"type":"string","value":"Hello"},"SearchItem.Backward":{"type":"boolean","value":"false"},"SearchItem.ReplaceString":{"type":"string","value":"Hi"},"SearchItem.Command":{"type":"long","value":"2"}}"#.to_owned()),
        }).expect_err("command completion must be uncertain");
            assert!(matches!(err, EngineError::OrderedCommandCompletionUncertain));
            assert!(session.ordered_command_completion_uncertain() && session.is_dirty());
            assert!(matches!(session.save(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.save_as(&destination), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.export_pdf(&pdf), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.autosave(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.restart_core(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.restore_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.discard_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(!destination.exists() && !pdf.exists());
            assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
            assert_eq!(fs::read(&private).unwrap_or_default(), original_private);
            assert_eq!(fs::read(&draft).unwrap_or_default(), prior);
            session.close().unwrap_or_else(|e| panic!("close: {e}"));
            assert_eq!(fs::read(&draft).unwrap_or_default(), prior);
            let reopened = Session::open(config, "search-reopened", &source).unwrap_or_else(|e| panic!("reopen: {e}"));
            assert!(!reopened.ordered_command_completion_uncertain());
            assert!(reopened.recovery_draft_exists());
        }
    }
}
