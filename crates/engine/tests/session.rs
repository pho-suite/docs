#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use pho_docs_engine::{Command, CommandResult, EngineConfig, EngineError, RecoveryLimits, Session};
use pho_docs_protocol::{BridgeRequest, BridgeResponse};

#[path = "fixtures/executable.rs"]
mod executable_fixture;
use executable_fixture::{copy_executable, write_executable};

static COUNTER: AtomicU64 = AtomicU64::new(0);
const FAKE_PDF: &[u8] = include_bytes!("fixtures/fake-simple.pdf");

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
        copy_executable(&fixture, &bridge).unwrap_or_else(|e| panic!("copy fixture: {e}"));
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
    recovery_source_bytes()
}

fn recovery_source_bytes() -> &'static [u8] {
    include_bytes!("../../../sample/p0/hello.odt")
}

#[test]
fn owned_print_preview_only_removes_the_unchanged_published_file() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = TestDir::new("owned-pdf-preview");
    let config = dir.config();
    let parent = config.state_root.join("pho-docs");
    let source = dir.user_doc("preview-source.odt", source_bytes());
    let mut session = Session::open(config, "owned-preview", &source).unwrap_or_else(|e| panic!("open: {e}"));
    let first = session.generate_print_preview().unwrap_or_else(|e| panic!("first preview: {e}"));
    let first_path = first.path().to_owned();
    assert_eq!(first_path.parent(), Some(parent.as_path()));
    assert_eq!(fs::metadata(&parent).unwrap_or_else(|e| panic!("parent: {e}")).permissions().mode() & 0o777, 0o700);
    assert_eq!(fs::metadata(&first_path).unwrap_or_else(|e| panic!("preview: {e}")).permissions().mode() & 0o777, 0o600);
    assert_eq!(first.current_bytes(), Some(FAKE_PDF.len() as u64));
    assert!(first.is_current());
    // Public paths cannot overwrite the generated protected preview.
    assert!(matches!(session.export_pdf(&first_path), Err(EngineError::UnsafePath(_))));
    assert!(matches!(session.save_as(&first_path), Err(EngineError::UnsafePath(_))));

    // Same bytes at the same name but a different inode are not owned.
    let second = session.generate_print_preview().unwrap_or_else(|e| panic!("second preview: {e}"));
    let second_path = second.path().to_owned();
    assert_ne!(first_path, second_path);
    fs::remove_file(&second_path).unwrap_or_else(|e| panic!("remove: {e}"));
    fs::write(&second_path, FAKE_PDF).unwrap_or_else(|e| panic!("replace: {e}"));
    assert!(second.current_bytes().is_none() && !second.is_current());
    second.cleanup();
    assert_eq!(fs::read(&second_path).unwrap_or_else(|e| panic!("replacement: {e}")), FAKE_PDF);

    let third = session.generate_print_preview().unwrap_or_else(|e| panic!("third preview: {e}"));
    let third_path = third.path().to_owned();
    fs::remove_file(&third_path).unwrap_or_else(|e| panic!("remove: {e}"));
    symlink(&source, &third_path).unwrap_or_else(|e| panic!("symlink: {e}"));
    assert!(third.current_bytes().is_none() && !third.is_current());
    third.cleanup();
    assert!(fs::symlink_metadata(&third_path).unwrap_or_else(|e| panic!("link: {e}")).file_type().is_symlink());

    let fourth = session.generate_print_preview().unwrap_or_else(|e| panic!("fourth preview: {e}"));
    let fourth_path = fourth.path().to_owned();
    fs::remove_file(&fourth_path).unwrap_or_else(|e| panic!("remove: {e}"));
    assert!(fourth.current_bytes().is_none() && !fourth.is_current());
    fourth.cleanup();
    assert!(!fourth_path.exists());

    first.cleanup();
    assert!(!first_path.exists());
    assert_eq!(session.destination(), source.as_path());
    assert!(!session.is_dirty() && session.destination_baseline_verified());
    assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("source: {e}")), source_bytes());
}

#[test]
fn invalid_pdf_export_never_publishes_or_replaces_a_destination() {
    let dir = TestDir::new("bad-pdf-export");
    let config = dir.config();
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
    let valid = "(session_dir / name).write_bytes(FAKE_PDF)";
    assert_eq!(script.matches(valid).count(), 1);
    write_executable(&bridge, script.replace(valid, r#"(session_dir / name).write_bytes(b"invalid exported bytes")"#))
        .unwrap_or_else(|e| panic!("fixture: {e}"));
    let source = dir.user_doc("source.odt", source_bytes());
    let mut session = Session::open(config, "bad-pdf", &source).unwrap_or_else(|e| panic!("open: {e}"));
    let fresh = dir.path().join("fresh.pdf");
    assert!(matches!(session.export_pdf(&fresh), Err(EngineError::InvalidExportPackage(_))));
    assert!(!fresh.exists());
    assert!(matches!(session.generate_print_preview(), Err(EngineError::InvalidExportPackage(_))));
    let leaked = fs::read_dir(session.state_root().join("pho-docs"))
        .unwrap_or_else(|e| panic!("state: {e}"))
        .filter_map(Result::ok)
        .any(|entry| entry.file_name().to_string_lossy().starts_with("print-preview-"));
    assert!(!leaked, "invalid PDF bytes must not be published as a preview");
    let existing = dir.user_doc("existing.pdf", b"%PDF-existing");
    let Err(EngineError::OverwriteRequired(overwrite)) = session.export_pdf(&existing) else { panic!("must first confirm") };
    assert!(matches!(session.export_pdf_checked(&existing, Some(&overwrite)), Err(EngineError::InvalidExportPackage(_))));
    assert_eq!(fs::read(&existing).unwrap_or_else(|e| panic!("existing: {e}")), b"%PDF-existing");
    assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("source: {e}")), source_bytes());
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

    let reply = session.forward(BridgeRequest::PageGeometry).unwrap_or_else(|error| panic!("page geometry: {error}"));
    let BridgeResponse::PageGeometry { geometry: Some(geometry) } = reply.response else { panic!("typed geometry") };
    assert!(geometry.is_valid());
    assert_eq!((geometry.width_twips, geometry.height_twips, geometry.page_count), (12808, 16408, 1));
    assert!(reply.tile.is_none() && !session.is_dirty());
    assert_eq!(fs::read(&destination).unwrap_or_default(), source_bytes());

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
    assert_eq!(fs::read(&pdf).unwrap_or_default(), FAKE_PDF);

    // existing PDF overwrite requires its own fresh baseline and succeeds when unchanged
    fs::write(&pdf, b"%PDF-old").unwrap_or_else(|e| panic!("write old pdf: {e}"));
    let Err(EngineError::OverwriteRequired(previous)) = session.export_pdf(&pdf) else { panic!("must confirm PDF replacement") };
    assert_eq!(fs::read(&pdf).unwrap_or_default(), b"%PDF-old");
    fs::write(&pdf, b"%PDF-new").unwrap_or_else(|e| panic!("external edit: {e}"));
    assert!(matches!(session.export_pdf_checked(&pdf, Some(&previous)), Err(EngineError::SourceChanged)));
    assert_eq!(fs::read(&pdf).unwrap_or_default(), b"%PDF-new");
    let Err(EngineError::OverwriteRequired(current)) = session.export_pdf(&pdf) else { panic!("must confirm new PDF") };
    session.export_pdf_checked(&pdf, Some(&current)).unwrap_or_else(|error| panic!("pdf overwrite: {error}"));
    assert_eq!(fs::read(&pdf).unwrap_or_default(), FAKE_PDF);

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
    config.recovery_limits = RecoveryLimits { per_draft: 2048, total: 4096 };
    let destination = dir.user_doc("doc.odt", recovery_source_bytes());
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
fn save_as_blocks_distinct_destination_recovery_and_preserves_both_drafts() {
    use pho_docs_engine::RecoveryStore;

    let dir = TestDir::new("save-as-recovery-conflict");
    let source = dir.user_doc("source.odt", recovery_source_bytes());
    let target = dir.user_doc("target.odt", b"PK\x03\x04target-original");
    let absent = dir.path().join("absent.odt");
    let mut session = Session::open(dir.config(), "sess-save-as-conflict", &source).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let old_key = session.recovery_key().to_owned();
    let old_draft = session.recovery().draft_path(&old_key).unwrap_or_else(|| panic!("old draft path"));
    let old_bytes = fs::read(&old_draft).unwrap_or_else(|error| panic!("old draft: {error}"));
    let target_key = RecoveryStore::key_for_path(&target);
    let absent_key = RecoveryStore::key_for_path(&absent);
    let draft_bytes = b"PK\x03\x04unrelated-target-recovery";

    // A draft may appear after the overwrite prompt. Its presence invalidates that confirmation.
    let Err(EngineError::OverwriteRequired(confirmed)) = session.save_as(&target) else { panic!("must confirm initial overwrite") };
    for (path, key) in [(&target, &target_key), (&absent, &absent_key)] {
        let target_draft = session.recovery().write_draft(key, draft_bytes, true).unwrap_or_else(|error| panic!("write unrelated draft: {error}"));
        assert!(matches!(session.save_as(path), Err(EngineError::DestinationRecoveryExists)));
        assert_eq!(fs::read(&target_draft).unwrap_or_default(), draft_bytes);
        if path == &target {
            assert!(matches!(session.save_as_checked(path, Some(&confirmed)), Err(EngineError::DestinationRecoveryExists)));
            assert_eq!(fs::read(&target_draft).unwrap_or_default(), draft_bytes);
        }
    }
    assert_eq!(session.destination(), source.as_path());
    assert_eq!(session.recovery_key(), old_key);
    assert!(session.is_dirty());
    assert_eq!(fs::read(&source).unwrap_or_default(), recovery_source_bytes());
    assert_eq!(fs::read(&target).unwrap_or_default(), b"PK\x03\x04target-original");
    assert!(!absent.exists());
    assert_eq!(fs::read(&old_draft).unwrap_or_default(), old_bytes);

    // Explicitly remove only the synthetic target draft, then test nonregular recovery entries.
    session.recovery().clear_draft(&target_key).unwrap_or_else(|error| panic!("clear test draft: {error}"));
    let target_draft = session.recovery().draft_path(&target_key).unwrap_or_else(|| panic!("target draft path"));
    fs::create_dir_all(&target_draft).unwrap_or_else(|error| panic!("directory at draft path: {error}"));
    assert!(matches!(session.save_as(&target), Err(EngineError::DestinationRecoveryExists)));
    assert!(target_draft.is_dir());
    fs::remove_dir(&target_draft).unwrap_or_else(|error| panic!("remove synthetic directory: {error}"));
    symlink(dir.path().join("nonexistent-draft-target"), &target_draft).unwrap_or_else(|error| panic!("synthetic dangling link: {error}"));
    assert!(matches!(session.save_as(&target), Err(EngineError::DestinationRecoveryExists)));
    assert!(fs::symlink_metadata(&target_draft).is_ok_and(|meta| meta.file_type().is_symlink()));
    fs::remove_file(&target_draft).unwrap_or_else(|error| panic!("remove synthetic link: {error}"));
    // A failed metadata query (ENOTDIR here) is not evidence of an absent draft.
    let parent = target_draft.parent().unwrap_or_else(|| panic!("draft parent"));
    fs::remove_dir(parent).unwrap_or_else(|error| panic!("remove synthetic empty directory: {error}"));
    fs::write(parent, b"unrelated entry").unwrap_or_else(|error| panic!("write synthetic non-directory: {error}"));
    assert!(matches!(session.save_as(&target), Err(EngineError::Io(_))));
    assert_eq!(fs::read(parent).unwrap_or_default(), b"unrelated entry");
    fs::remove_file(parent).unwrap_or_else(|error| panic!("remove synthetic entry: {error}"));

    // Ordinary overwrite with a clear destination still works; only the old draft is discarded.
    let Err(EngineError::OverwriteRequired(confirmed)) = session.save_as(&target) else { panic!("must confirm clear destination") };
    assert_eq!(session.save_as_checked(&target, Some(&confirmed)).unwrap_or_else(|error| panic!("save as: {error}")), target);
    assert_eq!(session.destination(), target.as_path());
    assert_eq!(session.recovery_key(), target_key);
    assert!(!session.is_dirty());
    assert!(!old_draft.exists());
    assert_eq!(fs::read(&target).unwrap_or_default(), recovery_source_bytes());
    let unrelated = session.recovery().draft_path(&absent_key).unwrap_or_else(|| panic!("unrelated draft path"));
    assert_eq!(fs::read(unrelated).unwrap_or_default(), draft_bytes);
}

#[test]
fn save_as_blocks_recovery_created_during_export_before_publication() {
    use pho_docs_engine::RecoveryStore;

    let dir = TestDir::new("save-as-late-recovery");
    let config = dir.config();
    let source = dir.user_doc("source.odt", recovery_source_bytes());
    let target = dir.user_doc("target.odt", b"PK\x03\x04target-original");
    let destination_key = RecoveryStore::key_for_path(&target);
    let fixture = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&fixture).unwrap_or_else(|error| panic!("read fixture: {error}"));
    let before_receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
    assert_eq!(script.matches(before_receipt).count(), 1);
    // Only this synthetic fixture writes a separately owned draft just before the save reply.
    let injected = format!(
        "        if (Path(__file__).parent / 'create-late-draft').is_file():\n            late = Path(__file__).parent / 'state' / 'pho-docs' / 'recovery' / '{destination_key}' / 'draft'\n            late.parent.mkdir(parents=True, exist_ok=True)\n            late.write_bytes(b'late independent recovery')\n{before_receipt}"
    );
    write_executable(&fixture, script.replace(before_receipt, &injected)).unwrap_or_else(|error| panic!("inject synthetic late draft: {error}"));
    let mut session = Session::open(config, "sess-save-as-late", &source).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let old_key = session.recovery_key().to_owned();
    let old_draft = session.recovery().draft_path(&old_key).unwrap_or_else(|| panic!("old draft path"));
    let previous = fs::read(&old_draft).unwrap_or_else(|error| panic!("read old draft: {error}"));
    let Err(EngineError::OverwriteRequired(confirmed)) = session.save_as(&target) else { panic!("must confirm overwrite") };
    fs::write(dir.path().join("create-late-draft"), b"").unwrap_or_else(|error| panic!("arm late draft fixture: {error}"));
    assert!(matches!(session.save_as_checked(&target, Some(&confirmed)), Err(EngineError::DestinationRecoveryExists)));
    assert_eq!(session.destination(), source.as_path());
    assert_eq!(session.recovery_key(), old_key);
    assert!(session.is_dirty());
    assert_eq!(fs::read(&source).unwrap_or_default(), recovery_source_bytes());
    assert_eq!(fs::read(&target).unwrap_or_default(), b"PK\x03\x04target-original");
    assert_eq!(fs::read(old_draft).unwrap_or_default(), previous);
    let late_draft = session.recovery().draft_path(&destination_key).unwrap_or_else(|| panic!("late draft path"));
    assert_eq!(fs::read(late_draft).unwrap_or_default(), b"late independent recovery");
    assert!(
        fs::read_dir(dir.path())
            .unwrap_or_else(|error| panic!("read synthetic dir: {error}"))
            .flatten()
            .all(|entry| !entry.file_name().to_string_lossy().starts_with(".pho-docs-"))
    );
}

#[test]
fn save_as_confirmed_overwrite_does_not_discard_unrelated_recovery() {
    use pho_docs_engine::RecoveryStore;

    let dir = TestDir::new("save-as-confirmed-recovery");
    let source = dir.user_doc("report.odt", recovery_source_bytes());
    let target = dir.user_doc("target.odt", b"PK\x03\x04target-original");
    let mut session = Session::open(dir.config(), "sess-save-as-confirmed", &source).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let old_draft = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("old draft"));
    let old_bytes = fs::read(&old_draft).unwrap_or_else(|error| panic!("read old draft: {error}"));
    let key = RecoveryStore::key_for_path(&target);
    let draft_bytes = b"PK\x03\x04unrelated-target-recovery";
    let target_draft = session.recovery().write_draft(&key, draft_bytes, true).unwrap_or_else(|error| panic!("write unrelated draft: {error}"));
    // Keep the same assertion on both revisions: either the request is refused before
    // confirmation, or an older implementation asks for confirmation and must refuse it.
    let result = match session.save_as(&target) {
        Err(EngineError::OverwriteRequired(confirmed)) => session.save_as_checked(&target, Some(&confirmed)),
        result => result,
    };
    let actual_target = fs::read(&target).unwrap_or_default();
    let actual_target_draft = fs::read(&target_draft).ok();
    let actual_old_draft = fs::read(&old_draft).ok();
    assert!(
        result.is_err()
            && actual_target == b"PK\x03\x04target-original"
            && actual_target_draft.as_deref() == Some(draft_bytes.as_slice())
            && actual_old_draft.as_deref() == Some(old_bytes.as_slice()),
        "must refuse target recovery conflict; result={result:?}, target unchanged={}, target draft present={}, old draft present={}",
        actual_target == b"PK\x03\x04target-original",
        actual_target_draft.is_some(),
        actual_old_draft.is_some()
    );
    assert_eq!(session.destination(), source.as_path());
    assert!(session.is_dirty());
}

#[test]
fn autosave_invalid_package_preserves_previous_valid_recovery() {
    let dir = TestDir::new("invalid-autosave");
    let mut config = dir.config();
    config.recovery_limits = RecoveryLimits { per_draft: 2048, total: 4096 };
    let source = dir.user_doc("doc.odt", recovery_source_bytes());
    let fixture = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&fixture).unwrap_or_else(|error| panic!("read fixture: {error}"));
    let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
    assert_eq!(script.matches(receipt).count(), 1);
    let injected = format!(
        "        if (Path(__file__).parent / 'invalid-next-export').is_file() and fmt == 'odt':\n            (session_dir / name).write_bytes(b'PK\\x03\\x04invalid ODT package')\n        if (Path(__file__).parent / 'limit-next-export').is_file() and fmt == 'odt':\n            (session_dir / name).write_bytes(b'0' * 3000)\n{receipt}"
    );
    write_executable(&fixture, script.replace(receipt, &injected)).unwrap_or_else(|error| panic!("inject invalid export: {error}"));
    let mut session = Session::open(config, "invalid-autosave", &source).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("first autosave: {error}")));
    let key = session.recovery_key().to_owned();
    let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft path"));
    let previous = fs::read(&draft).unwrap_or_else(|error| panic!("read draft: {error}"));
    assert_eq!(previous, recovery_source_bytes());
    fs::write(dir.path().join("invalid-next-export"), b"").unwrap_or_else(|error| panic!("arm invalid fixture: {error}"));
    assert!(matches!(session.autosave(), Err(EngineError::InvalidRecoveryPackage(_))));
    assert_eq!(fs::read(&draft).unwrap_or_default(), previous);
    fs::remove_file(dir.path().join("invalid-next-export")).unwrap_or_else(|error| panic!("disarm invalid fixture: {error}"));
    fs::write(dir.path().join("limit-next-export"), b"").unwrap_or_else(|error| panic!("arm limit fixture: {error}"));
    assert!(matches!(session.autosave(), Err(EngineError::RecoveryValidationLimit(_))));
    assert_eq!(fs::read(&draft).unwrap_or_default(), previous);
    assert_eq!(fs::read(source).unwrap_or_default(), recovery_source_bytes());
    assert_eq!(session.recovery_key(), key);
    assert!(session.is_dirty());
}

// A well-formed Saved reply is not sufficient authority to publish bytes
// for a different request or a different staged length.
#[test]
fn export_receipt_faults_never_publish_or_change_authority() {
    #[derive(Clone, Copy, Debug)]
    enum Route {
        Save,
        SaveAsNew,
        SaveAsExisting,
        ExportNew,
        ExportExisting,
        Preview,
        Autosave,
    }
    const REPLACEMENT: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    const PDF: &[u8] = include_bytes!("fixtures/native-simple.pdf");
    const FOREIGN: &[u8] = b"unrelated outside receipt path";
    const LIVE_SELECTION: &str = "exact live receipt fixture";
    let mut violations = Vec::new();
    for route in [Route::Save, Route::SaveAsNew, Route::SaveAsExisting, Route::ExportNew, Route::ExportExisting, Route::Preview, Route::Autosave] {
        for fault in [
            "name",
            "traversal",
            "format",
            "format-case",
            "size-short",
            "size-long",
            "size-zero",
            "size-over-cap",
            "variant-accepted",
            "variant-state",
            "variant-opened",
        ] {
            let dir = TestDir::new("export-receipt");
            let config = dir.config();
            let fixture = dir.path().join("fake_bridge.py");
            let script = fs::read_to_string(&fixture).unwrap_or_else(|e| panic!("fixture: {e}"));
            let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
            assert_eq!(script.matches(receipt).count(), 1);
            let injected = r#"        control = Path(__file__).parent
        replacement = control / 'replacement.odt'
        if replacement.is_file():
            if fmt == 'odt':
                shutil.copyfile(replacement, session_dir / name)
            elif fmt == 'pdf':
                shutil.copyfile(control / 'replacement.pdf', session_dir / name)
        if (control / 'fault').is_file():
            fault = (control / 'fault').read_text()
            reply = {'type': 'saved', 'name': name, 'format': fmt, 'bytes': (session_dir / name).stat().st_size}
            if fault == 'name':
                reply['name'] = 'unrelated-receipt.odt'
            elif fault == 'traversal':
                reply['name'] = str(control / 'outside-receipt.odt')
            elif fault == 'format':
                reply['format'] = 'txt'
            elif fault == 'format-case':
                reply['format'] = fmt.upper()
            elif fault == 'size-short':
                reply['bytes'] -= 1
            elif fault == 'size-long':
                reply['bytes'] += 1
            elif fault == 'size-zero':
                reply['bytes'] = 0
            elif fault == 'size-over-cap':
                reply['bytes'] = 18446744073709551615
            elif fault == 'variant-accepted':
                reply = {'type': 'accepted', 'operation': 'save'}
            elif fault == 'variant-state':
                reply = {'type': 'state', 'selection': 'unexpected', 'truncated': False}
            elif fault == 'variant-opened':
                reply = {'type': 'document_opened', 'width_twips': 12808, 'height_twips': 16408, 'tile_mode': 1}
            else:
                raise RuntimeError('unexpected test fault')
            send(reply)
            continue
"#;
            write_executable(&fixture, script.replace(receipt, &format!("{injected}{receipt}"))).unwrap_or_else(|e| panic!("fixture injection: {e}"));
            let source = dir.user_doc("source.odt", recovery_source_bytes());
            let foreign = dir.user_doc("outside-receipt.odt", FOREIGN);
            let target = match route {
                Route::Save => source.clone(),
                Route::SaveAsExisting => dir.user_doc("existing.odt", recovery_source_bytes()),
                Route::SaveAsNew => dir.path().join("new.odt"),
                Route::ExportExisting => dir.user_doc("existing.pdf", b"%PDF-previous"),
                Route::ExportNew => dir.path().join("new.pdf"),
                Route::Preview | Route::Autosave => dir.path().join("no-user-publication"),
            };
            let target_before = fs::read(&target).ok();
            let mut session = Session::open(config, "export-receipt", &source).unwrap_or_else(|e| panic!("open: {e}"));
            session.mark_dirty();
            assert!(session.autosave().unwrap_or_else(|e| panic!("prior valid draft: {e}")));
            let key = session.recovery_key().to_owned();
            let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft path"));
            let private_source = session.session_dir().join("source.odt");
            let unrelated = session.session_dir().join("unrelated-receipt.odt");
            fs::write(&unrelated, FOREIGN).unwrap_or_else(|e| panic!("private unrelated file: {e}"));
            assert_eq!(fs::read(&draft).unwrap_or_default(), recovery_source_bytes());
            assert_eq!(fs::read(&private_source).unwrap_or_default(), recovery_source_bytes());
            fs::write(dir.path().join("replacement.odt"), REPLACEMENT).unwrap_or_else(|e| panic!("replacement: {e}"));
            fs::write(dir.path().join("replacement.pdf"), PDF).unwrap_or_else(|e| panic!("replacement PDF: {e}"));
            let confirmation = match route {
                Route::SaveAsExisting => match session.save_as(&target) {
                    Err(EngineError::OverwriteRequired(value)) => Some(value),
                    result => panic!("expected Save As confirmation: {result:?}"),
                },
                Route::ExportExisting => match session.export_pdf(&target) {
                    Err(EngineError::OverwriteRequired(value)) => Some(value),
                    result => panic!("expected PDF confirmation: {result:?}"),
                },
                _ => None,
            };
            let reply = session.forward(BridgeRequest::Command {
                command: ".uno:ExecuteSearch".into(),
                args: Some(format!(r#"{{"SearchItem.SearchString":{{"type":"string","value":"{LIVE_SELECTION}"}},"SearchItem.Command":{{"type":"long","value":"0"}}}}"#)),
            }).unwrap_or_else(|e| panic!("live marker: {e}"));
            assert!(matches!(reply.response, BridgeResponse::Accepted { .. }));
            fs::write(dir.path().join("fault"), fault).unwrap_or_else(|e| panic!("arm fault: {e}"));
            let mut preview = None;
            let attempt = match route {
                Route::Save => session.save().map(|_| ()),
                Route::SaveAsNew | Route::SaveAsExisting => session.save_as_checked(&target, confirmation.as_deref()).map(|_| ()),
                Route::ExportNew | Route::ExportExisting => session.export_pdf_checked(&target, confirmation.as_deref()).map(|_| ()),
                Route::Preview => session.generate_print_preview().map(|owned| preview = Some(owned)),
                Route::Autosave => session.autosave().map(|saved| assert!(saved)),
            };
            let source_ok = fs::read(&source).ok().as_deref() == Some(recovery_source_bytes());
            let private_ok = fs::read(&private_source).ok().as_deref() == Some(recovery_source_bytes());
            let draft_ok = fs::read(&draft).ok().as_deref() == Some(recovery_source_bytes());
            let dest_ok = fs::read(&target).ok() == target_before;
            let authority_ok = session.destination() == source.as_path()
                && session.recovery_key() == key
                && session.destination_baseline_verified()
                && session.source_cache_current()
                && session.recovery_ownership_verified()
                && !session.publication_durability_unconfirmed();
            let dirty = session.is_dirty();
            let foreign_ok = fs::read(&foreign).ok().as_deref() == Some(FOREIGN) && fs::read(&unrelated).ok().as_deref() == Some(FOREIGN);
            let (format, expected_stage) =
                if matches!(route, Route::ExportNew | Route::ExportExisting | Route::Preview) { ("pdf", PDF) } else { ("odt", REPLACEMENT) };
            let staged = session.session_dir().join(format!("pho-docs-export-1.{format}"));
            let staged_preserved = fs::read(&staged).ok().as_deref() == Some(expected_stage);
            println!(
                "EXPORT_RECEIPT route={route:?} fault={fault} result={attempt:?} source={source_ok} private={private_ok} draft={draft_ok} destination={dest_ok} authority={authority_ok} dirty={dirty} foreign={foreign_ok} staged_preserved={staged_preserved} preview={}",
                preview.is_some()
            );
            if !matches!(attempt, Err(EngineError::InvalidExportReceipt(_)))
                || !(source_ok && private_ok && draft_ok && dest_ok && authority_ok && dirty && foreign_ok && staged_preserved)
                || preview.is_some()
            {
                violations.push(format!("{route:?}/{fault}"));
                continue;
            }
            // No crash/restart is needed to handle a semantic mismatch.
            let live = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("live core after refusal: {e}"));
            assert!(matches!(live.response, BridgeResponse::State { selection, .. } if selection == LIVE_SELECTION));
            fs::remove_file(dir.path().join("fault")).unwrap_or_else(|e| panic!("disarm fault: {e}"));
            // Each existing destination still has the same confirmed baseline.
            match route {
                Route::Save => {
                    assert_eq!(session.save().unwrap_or_else(|e| panic!("retry: {e}")), source);
                    assert_eq!(fs::read(&source).unwrap_or_default(), REPLACEMENT);
                    assert!(!session.is_dirty() && !draft.exists());
                }
                Route::SaveAsNew | Route::SaveAsExisting => {
                    assert_eq!(session.save_as_checked(&target, confirmation.as_deref()).unwrap_or_else(|e| panic!("retry: {e}")), target);
                    assert_eq!(fs::read(&target).unwrap_or_default(), REPLACEMENT);
                    assert_eq!(fs::read(&source).unwrap_or_default(), recovery_source_bytes());
                    assert!(!session.is_dirty() && !draft.exists());
                }
                Route::ExportNew | Route::ExportExisting => {
                    assert_eq!(session.export_pdf_checked(&target, confirmation.as_deref()).unwrap_or_else(|e| panic!("retry PDF: {e}")), target);
                    assert_eq!(fs::read(&target).unwrap_or_default(), PDF);
                    assert!(session.is_dirty() && draft.exists());
                }
                Route::Preview => {
                    let preview = session.generate_print_preview().unwrap_or_else(|e| panic!("retry preview: {e}"));
                    assert_eq!(fs::read(preview.path()).unwrap_or_default(), PDF);
                    assert!(session.is_dirty() && draft.exists());
                }
                Route::Autosave => {
                    assert!(session.autosave().unwrap_or_else(|e| panic!("retry draft: {e}")));
                    assert_eq!(fs::read(&draft).unwrap_or_default(), REPLACEMENT);
                    assert!(session.is_dirty());
                }
            }
            assert_eq!(fs::read(&staged).unwrap_or_default(), expected_stage, "later successful retry never removes uncertain prior stage");
            assert!(
                fs::symlink_metadata(session.session_dir().join(format!("pho-docs-export-2.{format}"))).is_err(),
                "exact good receipt cleans its own staged path"
            );
        }
    }
    assert!(violations.is_empty(), "invalid export receipts must refuse publication: {violations:?}");
}

#[test]
fn export_receipt_missing_unsafe_and_colliding_managed_paths_preserve_authority() {
    const ORIGINAL: &[u8] = include_bytes!("../../../sample/p0/hello.odt");
    const REPLACEMENT: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    const SENTINEL: &[u8] = b"unrelated occupant";
    for fault in [
        "missing",
        "symlink",
        "fifo",
        "oversize",
        "preexisting",
        "late-collision",
        "bridge-error",
        "wrong-name-late-occupant",
        "wrong-format-late-occupant",
        "wrong-count-late-occupant",
        "wrong-variant-late-occupant",
    ] {
        let dir = TestDir::new("export-receipt-path");
        let mut config = dir.config();
        config.max_document_bytes = 64 * 1024;
        let fixture = dir.path().join("fake_bridge.py");
        let script = fs::read_to_string(&fixture).unwrap_or_else(|e| panic!("fixture: {e}"));
        let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
        assert_eq!(script.matches(receipt).count(), 1);
        let injected = r#"        control = Path(__file__).parent
        staged = session_dir / name
        if (control / 'replacement.odt').is_file():
            shutil.copyfile(control / 'replacement.odt', staged)
        if (control / 'fault').is_file():
            fault = (control / 'fault').read_text()
            count = staged.stat().st_size
            if fault == 'missing':
                staged.unlink()
            elif fault == 'symlink':
                staged.unlink()
                staged.symlink_to(control / 'outside.odt')
            elif fault == 'fifo':
                staged.unlink()
                __import__('os').mkfifo(staged)
            elif fault == 'oversize':
                staged.write_bytes(b'X' * 65537)
            elif fault == 'late-collision':
                staged.write_bytes(b'unrelated occupant')
                send({'type': 'error', 'code': 'file_exists', 'message': 'synthetic late collision'})
                continue
            elif fault == 'bridge-error':
                staged.unlink()
                send({'type': 'error', 'code': 'save_failed', 'message': 'synthetic bridge refusal'})
                continue
            elif fault.endswith('-late-occupant'):
                staged.write_bytes(b'unrelated occupant')
                if fault == 'wrong-name-late-occupant':
                    send({'type': 'saved', 'name': str(control / 'outside.odt'), 'format': fmt, 'bytes': count})
                elif fault == 'wrong-format-late-occupant':
                    send({'type': 'saved', 'name': name, 'format': 'pdf', 'bytes': count})
                elif fault == 'wrong-count-late-occupant':
                    send({'type': 'saved', 'name': name, 'format': fmt, 'bytes': count})
                elif fault == 'wrong-variant-late-occupant':
                    send({'type': 'accepted', 'operation': 'save'})
                else:
                    raise RuntimeError('unexpected test fault')
                continue
            else:
                raise RuntimeError('preexisting requested path should never reach bridge')
            send({'type': 'saved', 'name': name, 'format': fmt, 'bytes': count})
            continue
"#;
        write_executable(&fixture, script.replace(receipt, &format!("{injected}{receipt}"))).unwrap_or_else(|e| panic!("inject: {e}"));
        let source = dir.user_doc("source.odt", ORIGINAL);
        let outside = dir.user_doc("outside.odt", SENTINEL);
        let mut session = Session::open(config, "export-receipt-path", &source).unwrap_or_else(|e| panic!("open: {e}"));
        session.mark_dirty();
        assert!(session.autosave().unwrap_or_else(|e| panic!("prior draft: {e}")));
        let key = session.recovery_key().to_owned();
        let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft"));
        let private = session.session_dir().join("source.odt");
        let requested = session.session_dir().join("pho-docs-export-1.odt");
        let keep_occupant = matches!(fault, "preexisting" | "late-collision") || fault.ends_with("-late-occupant");
        if fault == "preexisting" {
            fs::write(&requested, SENTINEL).unwrap_or_else(|e| panic!("managed path occupant: {e}"));
        }
        fs::write(dir.path().join("replacement.odt"), REPLACEMENT).unwrap_or_else(|e| panic!("replacement: {e}"));
        fs::write(dir.path().join("fault"), fault).unwrap_or_else(|e| panic!("fault: {e}"));
        let result = session.save();
        match fault {
            "preexisting" | "late-collision" => assert!(matches!(result, Err(EngineError::Bridge { code, .. }) if code == "file_exists")),
            "bridge-error" => assert!(
                matches!(result, Err(EngineError::Bridge { code, message }) if code == "save_failed" && message == "synthetic bridge refusal")
            ),
            fault if fault.ends_with("-late-occupant") => assert!(matches!(result, Err(EngineError::InvalidExportReceipt(_)))),
            _ => assert!(matches!(result, Err(EngineError::Io(_))), "{fault}: {result:?}"),
        }
        assert!(
            session.is_dirty() && session.destination_baseline_verified() && session.source_cache_current() && session.recovery_ownership_verified()
        );
        assert_eq!(session.destination(), source.as_path());
        assert_eq!(session.recovery_key(), key);
        assert_eq!(fs::read(&source).unwrap_or_default(), ORIGINAL);
        assert_eq!(fs::read(&private).unwrap_or_default(), ORIGINAL);
        assert_eq!(fs::read(&draft).unwrap_or_default(), ORIGINAL);
        assert_eq!(fs::read(&outside).unwrap_or_default(), SENTINEL);
        let verify_unsafe_stage = || match fault {
            "symlink" => assert_eq!(fs::read_link(&requested).unwrap_or_else(|e| panic!("retained symlink: {e}")), outside),
            "fifo" => {
                use std::os::unix::fs::FileTypeExt;
                assert!(fs::symlink_metadata(&requested).unwrap_or_else(|e| panic!("retained FIFO: {e}")).file_type().is_fifo());
            }
            "oversize" => assert_eq!(fs::read(&requested).unwrap_or_default(), vec![b'X'; 65537]),
            _ if keep_occupant => assert_eq!(fs::read(&requested).unwrap_or_default(), SENTINEL),
            _ => assert!(fs::symlink_metadata(&requested).is_err(), "no staged path was created or retained"),
        };
        verify_unsafe_stage();
        assert!(matches!(
            session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("live session: {e}")).response,
            BridgeResponse::State { .. }
        ));
        fs::remove_file(dir.path().join("fault")).unwrap_or_else(|e| panic!("clear fault: {e}"));
        assert_eq!(session.save().unwrap_or_else(|e| panic!("retry: {e}")), source);
        assert_eq!(fs::read(&source).unwrap_or_default(), REPLACEMENT);
        assert!(!session.is_dirty() && !draft.exists());
        verify_unsafe_stage();
        assert!(fs::symlink_metadata(session.session_dir().join("pho-docs-export-2.odt")).is_err());
        assert_eq!(fs::read(&outside).unwrap_or_default(), SENTINEL);
        let private_dir = session.session_dir().to_owned();
        session.close().unwrap_or_else(|e| panic!("normal teardown: {e}"));
        assert!(!private_dir.exists());
        assert_eq!(fs::read(&outside).unwrap_or_default(), SENTINEL, "private teardown must not follow a retained staged symlink");
    }
}

#[test]
fn export_receipt_exact_zero_byte_txt_is_valid() {
    let dir = TestDir::new("export-receipt-empty-txt");
    let config = dir.config();
    let fixture = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&fixture).unwrap_or_else(|e| panic!("fixture: {e}"));
    let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
    assert_eq!(script.matches(receipt).count(), 1);
    let injected = format!("        if fmt == 'txt':\n            (session_dir / name).write_bytes(b'')\n{receipt}");
    write_executable(&fixture, script.replace(receipt, &injected)).unwrap_or_else(|e| panic!("inject: {e}"));
    let source = dir.user_doc("source.txt", b"synthetic nonempty text");
    let mut session = Session::open(config, "export-receipt-empty-txt", &source).unwrap_or_else(|e| panic!("open: {e}"));
    session.mark_dirty();
    assert_eq!(session.save().unwrap_or_else(|e| panic!("save empty TXT: {e}")), source);
    assert!(fs::read(&source).unwrap_or_else(|e| panic!("empty TXT: {e}")).is_empty());
    assert!(fs::read(session.session_dir().join("source.txt")).unwrap_or_else(|e| panic!("empty private TXT: {e}")).is_empty());
    assert!(!session.is_dirty() && session.destination_baseline_verified() && session.source_cache_current());
}

#[test]
fn stale_private_source_never_restarts_or_replaces_recovery_after_durable_save() {
    use pho_docs_engine::RecoveryStore;
    const OLD: &[u8] = b"OLD original text\n";
    const NEW: &[u8] = b"NEW saved text\n";
    for save_as in [false, true] {
        let dir = TestDir::new(if save_as { "source-refresh-save-as" } else { "source-refresh-save" });
        let config = dir.config();
        let source = dir.user_doc("original.txt", OLD);
        let target = if save_as { dir.path().join("saved.txt") } else { source.clone() };
        let fixture = dir.path().join("fake_bridge.py");
        let mut script = fs::read_to_string(&fixture).unwrap_or_else(|error| panic!("read fixture: {error}"));
        // Model the active fake core text independently of the private restart cache.
        let open_reply = "            send({\"type\": \"document_opened\", \"width_twips\": 12808, \"height_twips\": 16408, \"tile_mode\": 1})";
        assert_eq!(script.matches(open_reply).count(), 1);
        script = script.replace(open_reply, &format!("            live_text = (session_dir / name).read_bytes()\n{open_reply}"));
        let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
        assert_eq!(script.matches(receipt).count(), 1);
        let injected = format!(
            "        if fmt == 'txt':\n            if (Path(__file__).parent / 'fail-refresh').is_file():\n                live_text = b'NEW saved text\\n'\n            (session_dir / name).write_bytes(live_text)\n            if (Path(__file__).parent / 'fail-refresh').is_file():\n                session_dir.chmod(0o500)\n{receipt}"
        );
        write_executable(&fixture, script.replace(receipt, &injected)).unwrap_or_else(|error| panic!("inject synthetic failure: {error}"));
        let mut session = Session::open(config, "stale-cache", &source).unwrap_or_else(|error| panic!("open: {error}"));
        let key = session.recovery_key().to_owned();
        let target_key = RecoveryStore::key_for_path(&target);
        let draft_bytes = include_bytes!("../../../sample/p0/hello.odt");
        let old_draft = session.recovery().write_draft(&key, draft_bytes, true).unwrap_or_else(|error| panic!("source draft: {error}"));

        let private_source = session.session_dir().join("source.txt");
        session.mark_dirty();
        fs::write(dir.path().join("fail-refresh"), b"").unwrap_or_else(|error| panic!("arm fixture: {error}"));
        let saved = if save_as { session.save_as(&target) } else { session.save() };
        // Undo only the deliberate synthetic permission fault before assertions or cleanup.
        fs::set_permissions(session.session_dir(), fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("restore permissions: {error}"));
        fs::remove_file(dir.path().join("fail-refresh")).unwrap_or_else(|error| panic!("disarm fixture: {error}"));
        assert_eq!(saved.unwrap_or_else(|error| panic!("durable save: {error}")), target);
        assert_eq!(session.destination(), target.as_path());
        assert_eq!(session.recovery_key(), target_key);
        assert!(!session.is_dirty());
        assert!(!session.source_cache_current());
        assert_eq!(fs::read(&target).unwrap_or_default(), NEW);
        assert_eq!(fs::read(&private_source).unwrap_or_default(), OLD);
        assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
        assert!(matches!(session.restart_core(), Err(EngineError::RecoverySourceStale)));
        assert!(matches!(session.restore_draft(), Err(EngineError::RecoverySourceStale)));
        session.mark_dirty();
        assert!(matches!(session.autosave(), Err(EngineError::RecoverySourceStale)));
        assert!(matches!(session.restart_core(), Err(EngineError::RecoverySourceStale)));
        assert_eq!(fs::read(&target).unwrap_or_default(), NEW);
        assert_eq!(fs::read(&private_source).unwrap_or_default(), OLD);
        assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
        assert!(session.destination_baseline_verified() && session.recovery_ownership_verified());
        if save_as {
            // Distinct destination is clear; old-path recovery survives failed refresh.
            assert!(!session.recovery_draft_exists());
            assert_eq!(fs::read(&source).unwrap_or_default(), OLD);
            fs::write(&target, b"externally changed\n").unwrap_or_else(|error| panic!("external change: {error}"));
            assert!(matches!(session.save(), Err(EngineError::SourceChanged)));
            assert!(!session.source_cache_current());
            assert_eq!(fs::read(&target).unwrap_or_default(), b"externally changed\n");
            assert_eq!(fs::read(&old_draft).unwrap_or_default(), draft_bytes);
        } else {
            // A deliberate new successful Save refreshes the live document cache;
            // restart and subsequent Save must keep the newly committed bytes.
            session.save().unwrap_or_else(|error| panic!("save after refresh restored: {error}"));
            assert!(session.source_cache_current());
            assert!(!session.is_dirty());
            assert!(!old_draft.exists());
            assert_eq!(fs::read(&private_source).unwrap_or_default(), NEW);
            assert!(!session.restart_core().unwrap_or_else(|error| panic!("restart current cache: {error}")));
            session.save().unwrap_or_else(|error| panic!("save after restart: {error}"));
            assert_eq!(fs::read(&target).unwrap_or_default(), NEW);
        }
    }
}

#[test]
fn recovery_success_clears_draft_and_crash_breaker_stops_after_two() {
    let dir = TestDir::new("recovery");
    let config = dir.config();
    let destination = dir.user_doc("doc.odt", recovery_source_bytes());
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

    let real = dir.user_doc("real.odt", b"PK\x03\x04tiny-path-fixture");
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

    let doc = dir.user_doc("doc.odt", b"PK\x03\x04tiny-path-fixture");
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
    assert_eq!(fs::read(&txt).unwrap_or_default(), b"converted synthetic text\n");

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
    let destination = dir.user_doc("doc.odt", recovery_source_bytes());
    let mut session = Session::open(dir.config(), "sess-restore", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    let recovered = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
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
    let second = dir.user_doc("second.odt", recovery_source_bytes());
    let mut session = Session::open(dir.config(), "sess-restore-bad", &second).unwrap_or_else(|error| panic!("open second: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave second: {error}")));
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    fs::write(&draft_path, b"not-an-odt").unwrap_or_else(|error| panic!("write bad draft: {error}"));
    let error = session.restore_draft().err().unwrap_or_else(|| panic!("bad draft restore must fail"));
    assert!(matches!(error, EngineError::InvalidRecoveryRestorePackage(_)), "{error}");
    assert!(draft_path.is_file());
}

#[test]
fn restart_core_recovers_dirty_draft_and_discard_clears_it() {
    let dir = TestDir::new("restart");
    let destination = dir.user_doc("doc.odt", recovery_source_bytes());
    let mut session = Session::open(dir.config(), "sess-restart", &destination).unwrap_or_else(|error| panic!("open: {error}"));
    session.mark_dirty();
    assert!(session.autosave().unwrap_or_else(|error| panic!("autosave: {error}")));
    let draft_path = session.recovery().draft_path(session.recovery_key()).unwrap_or_else(|| panic!("draft path"));
    let recovered = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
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
    for command in [
        ".uno:ExecuteSearch",
        ".uno:SelectAll",
        ".uno:Undo",
        ".uno:Redo",
        ".uno:CharBackColor",
        ".uno:AttributePageSize",
        ".uno:Orientation",
        ".uno:DefaultBullet",
        ".uno:InsertPagebreak",
        ".uno:InsertTable",
        ".uno:SpacePara1",
        ".uno:SpacePara115",
        ".uno:SpacePara15",
        ".uno:SpacePara2",
        ".uno:LeftPara",
        ".uno:CenterPara",
        ".uno:RightPara",
        ".uno:JustifyPara",
        ".uno:StyleApply",
        ".uno:ParaspaceIncrease",
        ".uno:ParaspaceDecrease",
    ] {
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
            write_executable(&bridge, script.replace(marker, &format!("{marker}        if command == \"{command}\":\n{fault}")))
                .unwrap_or_else(|e| panic!("fault fixture: {e}"));
            let source = dir.user_doc("source.odt", recovery_source_bytes());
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
            args: match command {
                ".uno:ExecuteSearch" => Some(r#"{"SearchItem.SearchString":{"type":"string","value":"Hello"},"SearchItem.Backward":{"type":"boolean","value":"false"},"SearchItem.ReplaceString":{"type":"string","value":"Hi"},"SearchItem.Command":{"type":"long","value":"2"}}"#.to_owned()),
                ".uno:CharBackColor" => Some(r#"{"CharBackColor":{"type":"long","value":"-1"}}"#.to_owned()),
                ".uno:AttributePageSize" => Some(r#"{"PaperFormat":{"type":"long","value":"5"}}"#.to_owned()),
                ".uno:Orientation" => Some(r#"{"isLandscape":{"type":"boolean","value":"true"}}"#.to_owned()),
                ".uno:InsertTable" => Some(r#"{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"2"}}"#.to_owned()),
                ".uno:StyleApply" => Some(r#"{"Style":{"type":"string","value":"Title"},"FamilyName":{"type":"string","value":"ParagraphStyles"}}"#.to_owned()),
                _ => None,
            },
        }).expect_err("command completion must be uncertain");
            assert!(matches!(err, EngineError::OrderedCommandCompletionUncertain));
            assert!(session.ordered_command_completion_uncertain() && session.is_dirty());
            assert!(matches!(session.save(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.save_as(&destination), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.export_pdf(&pdf), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.generate_print_preview(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.autosave(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.restart_core(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.restore_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.discard_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.forward(BridgeRequest::PageGeometry), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(!destination.exists() && !pdf.exists());
            assert_eq!(fs::read(&source).unwrap_or_default(), recovery_source_bytes());
            assert_eq!(fs::read(&private).unwrap_or_default(), original_private);
            assert_eq!(fs::read(&draft).unwrap_or_default(), prior);
            session.close().unwrap_or_else(|e| panic!("close: {e}"));
            assert_eq!(fs::read(&draft).unwrap_or_default(), prior);
            let reopened = Session::open(config, "search-reopened", &source).unwrap_or_else(|e| panic!("reopen: {e}"));
            assert!(!reopened.ordered_command_completion_uncertain());
            assert!(reopened.recovery_draft_exists());
            println!("P02_DIRTY command={command} fault={code} quarantined=true");
        }
    }
}

#[test]
fn ordered_spacing_alignment_and_style_clean_failure_is_quarantined_and_keeps_prior_draft() {
    for command in [
        ".uno:SpacePara1",
        ".uno:SpacePara115",
        ".uno:SpacePara15",
        ".uno:SpacePara2",
        ".uno:LeftPara",
        ".uno:CenterPara",
        ".uno:RightPara",
        ".uno:JustifyPara",
        ".uno:StyleApply",
        ".uno:ParaspaceIncrease",
        ".uno:ParaspaceDecrease",
    ] {
        for code in ["ordered_completion_timeout", "ordered_completion_unavailable", "disconnect"] {
            let dir = TestDir::new(&format!("clean-{code}-{command}"));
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
            write_executable(&bridge, script.replace(marker, &format!("{marker}        if command == \"{command}\":\n{fault}")))
                .unwrap_or_else(|e| panic!("fault fixture: {e}"));
            let source = dir.user_doc("source.odt", recovery_source_bytes());
            let destination = dir.path().join("new.odt");
            let pdf = dir.path().join("new.pdf");
            let mut session = Session::open(config.clone(), "spacing-clean-uncertain", &source).unwrap_or_else(|e| panic!("open: {e}"));
            assert!(!session.is_dirty());
            let key = session.recovery_key().to_owned();
            let prior = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
            let draft = session.recovery().write_draft(&key, prior, true).unwrap_or_else(|e| panic!("prior draft: {e}"));
            let private = session.session_dir().join(session.source_name());
            let original_private = fs::read(&private).unwrap_or_else(|e| panic!("private: {e}"));
            assert_eq!(original_private, recovery_source_bytes());
            assert!(!session.is_dirty() && session.recovery_draft_exists());
            assert!(session.destination_baseline_verified() && session.recovery_ownership_verified() && session.source_cache_current());
            let args = (command == ".uno:StyleApply")
                .then(|| r#"{"Style":{"type":"string","value":"Title"},"FamilyName":{"type":"string","value":"ParagraphStyles"}}"#.to_owned());
            let error = session.forward(BridgeRequest::Command { command: command.to_owned(), args }).expect_err("format completion uncertain");
            assert!(matches!(error, EngineError::OrderedCommandCompletionUncertain));
            assert!(session.ordered_command_completion_uncertain() && session.is_dirty());
            assert!(session.destination_baseline_verified() && session.recovery_ownership_verified() && session.source_cache_current());
            assert_eq!(session.destination(), source.as_path());
            assert_eq!(session.recovery_key(), key);
            assert!(matches!(session.save(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.save_as(&destination), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.export_pdf(&pdf), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.generate_print_preview(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.autosave(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.restart_core(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.restore_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.discard_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(matches!(session.forward(BridgeRequest::PageGeometry), Err(EngineError::OrderedCommandCompletionUncertain)));
            assert!(!destination.exists() && !pdf.exists());
            assert_eq!(fs::read(&source).unwrap_or_default(), recovery_source_bytes());
            assert_eq!(fs::read(&private).unwrap_or_default(), original_private);
            assert_eq!(fs::read(&draft).unwrap_or_default(), prior);
            session.close().unwrap_or_else(|e| panic!("close: {e}"));
            assert_eq!(fs::read(&draft).unwrap_or_default(), prior);
            let reopened = Session::open(config, "spacing-clean-reopened", &source).unwrap_or_else(|e| panic!("reopen: {e}"));
            assert!(!reopened.ordered_command_completion_uncertain());
            assert!(reopened.recovery_draft_exists());
            println!("P02_CLEAN command={command} fault={code} quarantined=true");
        }
    }
}

#[test]
fn explicit_odt_package_faults_never_publish_or_change_authority() {
    const REPLACEMENT: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    let mut violations = Vec::new();
    for route in ["save", "save-clean", "save-as-same", "save-as-new", "save-as-existing"] {
        for fault in ["empty", "truncated", "wrong-format", "expanded-limit", "local-name"] {
            let dir = TestDir::new("explicit-odt-package");
            let mut config = dir.config();
            config.max_document_bytes = if fault == "expanded-limit" { 16 * 1024 } else { 64 * 1024 };
            config.recovery_limits = RecoveryLimits { per_draft: 2048, total: 4096 };
            let fixture = dir.path().join("fake_bridge.py");
            let script = fs::read_to_string(&fixture).unwrap_or_else(|e| panic!("fixture: {e}"));
            let receipt = "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
            assert_eq!(script.matches(receipt).count(), 1);
            let injection = r#"        control = Path(__file__).parent / 'next-export.odt'
        if fmt == 'odt' and control.is_file():
            shutil.copyfile(control, session_dir / name)
"#;
            write_executable(&fixture, script.replace(receipt, &format!("{injection}{receipt}"))).unwrap_or_else(|e| panic!("inject: {e}"));
            let source = dir.user_doc("source.odt", recovery_source_bytes());
            let target = match route {
                "save" | "save-clean" | "save-as-same" => source.clone(),
                "save-as-new" => dir.path().join("new.odt"),
                _ => dir.user_doc("existing.odt", recovery_source_bytes()),
            };
            let target_before = fs::read(&target).ok();
            let mut session = Session::open(config, "explicit-odt", &source).unwrap_or_else(|e| panic!("open: {e}"));
            let started_dirty = route != "save-clean";
            if started_dirty {
                session.mark_dirty();
                assert!(session.autosave().unwrap_or_else(|e| panic!("prior draft: {e}")));
            }
            let key = session.recovery_key().to_owned();
            let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft"));
            let private = session.session_dir().join("source.odt");
            let confirmation = if route == "save-as-existing" {
                match session.save_as(&target) {
                    Err(EngineError::OverwriteRequired(value)) => Some(value),
                    other => panic!("expected confirmation: {other:?}"),
                }
            } else {
                None
            };
            let mut bad = match fault {
                "empty" => Vec::new(),
                "truncated" => REPLACEMENT[..REPLACEMENT.len() - 22].to_vec(),
                "wrong-format" => b"%PDF-1.4\nnot an ODT\n".to_vec(),
                _ => REPLACEMENT.to_vec(),
            };
            if fault == "local-name" {
                assert_eq!(&bad[30..38], b"mimetype");
                bad[30] = b'x';
            }
            fs::write(dir.path().join("next-export.odt"), &bad).unwrap_or_else(|e| panic!("arm fault: {e}"));
            const LIVE: &str = "live ODT validation marker";
            session
                .forward(BridgeRequest::Command {
                    command: ".uno:ExecuteSearch".into(),
                    args: Some(format!(
                        r#"{{"SearchItem.SearchString":{{"type":"string","value":"{LIVE}"}},"SearchItem.Command":{{"type":"long","value":"0"}}}}"#
                    )),
                })
                .unwrap_or_else(|e| panic!("live marker: {e}"));
            let result =
                if matches!(route, "save" | "save-clean") { session.save() } else { session.save_as_checked(&target, confirmation.as_deref()) };
            let source_ok = fs::read(&source).ok().as_deref() == Some(recovery_source_bytes());
            let private_ok = fs::read(&private).ok().as_deref() == Some(recovery_source_bytes());
            let draft_ok = if started_dirty { fs::read(&draft).ok().as_deref() == Some(recovery_source_bytes()) } else { !draft.exists() };
            let destination_ok = fs::read(&target).ok() == target_before;
            let authority_ok = session.destination() == source.as_path()
                && session.recovery_key() == key
                && session.destination_baseline_verified()
                && session.source_cache_current()
                && session.recovery_ownership_verified()
                && !session.publication_durability_unconfirmed();
            let dirty = session.is_dirty();
            println!(
                "ODT_PACKAGE route={route} fault={fault} result={result:?} source={source_ok} private={private_ok} draft={draft_ok} destination={destination_ok} authority={authority_ok} dirty={dirty}"
            );
            let typed = if fault == "expanded-limit" {
                matches!(result, Err(EngineError::ExportValidationLimit(_)))
            } else {
                matches!(result, Err(EngineError::InvalidExportPackage(_)))
            };
            if !(typed && source_ok && private_ok && draft_ok && destination_ok && authority_ok && dirty == started_dirty) {
                violations.push(format!("{route}/{fault}"));
                continue;
            }
            let live = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("live core: {e}"));
            assert!(matches!(live.response, BridgeResponse::State { selection, .. } if selection == LIVE));
            let retry = if fault == "expanded-limit" { recovery_source_bytes() } else { REPLACEMENT };
            fs::write(dir.path().join("next-export.odt"), retry).unwrap_or_else(|e| panic!("retry bytes: {e}"));
            if started_dirty && fault != "expanded-limit" {
                // The same accurate export is beyond the per-draft quota
                // yet remains a valid permanent save within document limits.
                assert!(matches!(session.autosave(), Err(EngineError::RecoveryValidationLimit(_))));
                assert_eq!(fs::read(&draft).unwrap_or_default(), recovery_source_bytes());
                assert!(session.is_dirty());
            }
            let saved =
                if matches!(route, "save" | "save-clean") { session.save() } else { session.save_as_checked(&target, confirmation.as_deref()) };
            assert_eq!(saved.unwrap_or_else(|e| panic!("retry: {e}")), target);
            assert_eq!(fs::read(&target).unwrap_or_default(), retry);
            assert!(!session.is_dirty() && !draft.exists());
        }
    }
    assert!(violations.is_empty(), "explicit invalid ODT must refuse publication: {violations:?}");
}

#[test]
fn p01c_docx_malformed_exports_never_publish_or_change_authority() {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};
    const DOCX: &[u8] = include_bytes!("../../../sample/p0/hello.docx");
    const DOCX_REPLACEMENT: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.docx");
    const RTF: &[u8] = include_bytes!("../../../sample/p0/hello.rtf");
    const TYPES: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    const MAIN: &[u8] = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/></w:body></w:document>"#;
    fn package(types: &[u8], rels: Option<&[u8]>, main: Option<&[u8]>, extra: Option<&[u8]>) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in [("[Content_Types].xml", Some(types)), ("_rels/.rels", rels), ("word/document.xml", main), ("word/large.xml", extra)] {
            if let Some(data) = data {
                zip.start_file(name, opt).unwrap_or_else(|e| panic!("ZIP entry: {e}"));
                zip.write_all(data).unwrap_or_else(|e| panic!("ZIP payload: {e}"));
            }
        }
        zip.finish().unwrap_or_else(|e| panic!("ZIP finish: {e}")).into_inner()
    }
    let mut local_mismatch = DOCX_REPLACEMENT.to_vec();
    assert_eq!(&local_mismatch[..4], b"PK\x03\x04");
    local_mismatch[30] = b'X';
    let wrong_type = String::from_utf8(TYPES.to_vec()).unwrap_or_else(|e| panic!("types: {e}")).replace(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        "application/vnd.ms-word.document.macroEnabled.main+xml",
    );
    let external = RELS.replace("Target=\"word/document.xml\"", "Target=\"https://example.invalid/document.xml\" TargetMode=\"External\"");
    let unsafe_target = RELS.replace("word/document.xml", "../word/document.xml");
    let wrong_rel = RELS.replace("/officeDocument\"", "/styles\"");
    let docx_faults = vec![
        ("empty", Vec::new()),
        ("wrong-format", RTF.to_vec()),
        ("truncated", DOCX_REPLACEMENT[..DOCX_REPLACEMENT.len() - 22].to_vec()),
        ("wrong-main-type", package(wrong_type.as_bytes(), Some(RELS.as_bytes()), Some(MAIN), None)),
        ("missing-root-rels", package(TYPES, None, Some(MAIN), None)),
        ("wrong-root-rel", package(TYPES, Some(wrong_rel.as_bytes()), Some(MAIN), None)),
        ("external-main", package(TYPES, Some(external.as_bytes()), Some(MAIN), None)),
        ("unsafe-main-target", package(TYPES, Some(unsafe_target.as_bytes()), Some(MAIN), None)),
        ("missing-main", package(TYPES, Some(RELS.as_bytes()), None, None)),
        ("malformed-main", package(TYPES, Some(RELS.as_bytes()), Some(b"<bad"), None)),
        ("local-header-mismatch", local_mismatch),
        ("expanded-cap", package(TYPES, Some(RELS.as_bytes()), Some(MAIN), Some(&vec![b' '; 32768]))),
    ];
    let mut violations = Vec::new();
    let mut controls = 0usize;
    for (format, original, replacement, faults) in [("docx", DOCX, DOCX_REPLACEMENT, docx_faults)] {
        assert_ne!(original, replacement);
        for route in ["save", "save-as-new", "save-as-existing"] {
            for dirty in [false, true] {
                for (fault, invalid) in faults.iter().map(|(n, b)| (*n, b.as_slice())).chain(std::iter::once(("valid-control", replacement))) {
                    let dir = TestDir::new("p01cd-export");
                    let mut config = dir.config();
                    config.max_document_bytes = 16 * 1024;
                    let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
                    let receipt =
                        "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
                    assert_eq!(script.matches(receipt).count(), 1);
                    let injection = r#"        control = Path(__file__).parent / 'next-export'
        if fmt == 'docx' and control.is_file():
            shutil.copyfile(control, session_dir / name)
"#;
                    write_executable(&config.bridge, script.replace(receipt, &format!("{injection}{receipt}")))
                        .unwrap_or_else(|e| panic!("inject: {e}"));
                    let source = dir.user_doc(&format!("source.{format}"), original);
                    let target = match route {
                        "save" => source.clone(),
                        "save-as-new" => dir.path().join(format!("new.{format}")),
                        _ => dir.user_doc(&format!("existing.{format}"), original),
                    };
                    let before = fs::read(&target).ok();
                    let mut session = Session::open(config, "p01cd", &source).unwrap_or_else(|e| panic!("open: {e}"));
                    let key = session.recovery_key().to_owned();
                    let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft path"));
                    if dirty {
                        session.mark_dirty();
                        session.recovery().write_draft(&key, recovery_source_bytes(), true).unwrap_or_else(|e| panic!("valid prior recovery: {e}"));
                    }
                    let private = session.session_dir().join(format!("source.{format}"));
                    let confirmation = if route == "save-as-existing" {
                        match session.save_as(&target) {
                            Err(EngineError::OverwriteRequired(value)) => Some(value),
                            other => panic!("confirmation: {other:?}"),
                        }
                    } else {
                        None
                    };
                    const LIVE: &str = "live format export receipt marker";
                    session.forward(BridgeRequest::Command { command: ".uno:ExecuteSearch".into(), args: Some(format!(r#"{{"SearchItem.SearchString":{{"type":"string","value":"{LIVE}"}},"SearchItem.Command":{{"type":"long","value":"0"}}}}"#)) }).unwrap_or_else(|e| panic!("live marker: {e}"));
                    fs::write(dir.path().join("next-export"), invalid).unwrap_or_else(|e| panic!("export bytes: {e}"));
                    let attempt = if route == "save" { session.save() } else { session.save_as_checked(&target, confirmation.as_deref()) };
                    if fault == "valid-control" {
                        assert_eq!(attempt.unwrap_or_else(|e| panic!("known valid {format}: {e}")), target);
                        assert_eq!(fs::read(&target).unwrap_or_default(), replacement);
                        assert!(!session.is_dirty() && !draft.exists());
                        controls += 1;
                        println!("P01C_CONTROL format={format} route={route} dirty={dirty} valid=true");
                        continue;
                    }
                    let source_ok = fs::read(&source).ok().as_deref() == Some(original);
                    let target_ok = fs::read(&target).ok() == before;
                    let cache_ok = fs::read(&private).ok().as_deref() == Some(original);
                    let draft_ok = if dirty { fs::read(&draft).ok().as_deref() == Some(recovery_source_bytes()) } else { !draft.exists() };
                    let authority_ok = session.destination() == source.as_path()
                        && session.recovery_key() == key
                        && session.destination_baseline_verified()
                        && session.source_cache_current()
                        && session.recovery_ownership_verified()
                        && !session.publication_durability_unconfirmed();
                    let dirty_ok = session.is_dirty() == dirty;
                    println!(
                        "P01C_FAULT format={format} route={route} dirty={dirty} fault={fault} result={attempt:?} source={source_ok} target={target_ok} cache={cache_ok} draft={draft_ok} authority={authority_ok} dirty_preserved={dirty_ok}"
                    );
                    let typed = if fault == "expanded-cap" {
                        matches!(attempt, Err(EngineError::ExportValidationLimit(_)))
                    } else {
                        matches!(attempt, Err(EngineError::InvalidExportPackage(_)))
                    };
                    let staged_clean = !fs::read_dir(session.session_dir())
                        .unwrap_or_else(|e| panic!("session: {e}"))
                        .filter_map(Result::ok)
                        .any(|e| e.file_name().to_string_lossy().starts_with("pho-docs-export-"));
                    if !typed || !(source_ok && target_ok && cache_ok && draft_ok && authority_ok && dirty_ok && staged_clean) {
                        violations.push(format!("{format}/{route}/{dirty}/{fault}"));
                        continue;
                    }
                    let live = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("live core: {e}"));
                    assert!(matches!(live.response,BridgeResponse::State { selection,.. } if selection==LIVE));
                    fs::write(dir.path().join("next-export"), replacement).unwrap_or_else(|e| panic!("retry: {e}"));
                    let saved = if route == "save" { session.save() } else { session.save_as_checked(&target, confirmation.as_deref()) };
                    assert_eq!(saved.unwrap_or_else(|e| panic!("valid retry: {e}")), target);
                    assert_eq!(fs::read(&target).unwrap_or_default(), replacement);
                    assert!(!session.is_dirty() && !draft.exists());
                }
            }
        }
    }
    assert_eq!(controls, 6);
    println!("P01C_SUMMARY controls={controls} violations={}", violations.len());
    assert!(violations.is_empty(), "malformed exports must refuse publication: {violations:?}");
}

#[test]
fn rtf_malformed_export_never_publishes() {
    const DOCX: &[u8] = include_bytes!("../../../sample/p0/hello.docx");
    const RTF: &[u8] = include_bytes!("../../../sample/p0/hello.rtf");
    const RTF_REPLACEMENT: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.rtf");
    let rtf_faults = vec![
        ("empty", Vec::new()),
        ("wrong-format", DOCX.to_vec()),
        ("wrong-header", br"{\notrtf1 ordinary bytes}".to_vec()),
        ("unbalanced-open", br"{\rtf1{\b broken}".to_vec()),
        ("unbalanced-close", br"{\rtf1 text}}".to_vec()),
        ("truncated-escape", b"{\\rtf1 text\\".to_vec()),
        ("truncated-hex", br"{\rtf1 \'a}".to_vec()),
        ("truncated-bin", br"{\rtf1 \bin8 ab}".to_vec()),
        ("trailing-root", br"{\rtf1 one}{\rtf1 two}".to_vec()),
    ];
    let mut violations = Vec::new();
    let mut controls = 0usize;
    for (format, original, replacement, faults) in [("rtf", RTF, RTF_REPLACEMENT, rtf_faults)] {
        assert_ne!(original, replacement);
        for route in ["save", "save-as-new", "save-as-existing"] {
            for dirty in [false, true] {
                for (fault, invalid) in faults.iter().map(|(n, b)| (*n, b.as_slice())).chain(std::iter::once(("valid-control", replacement))) {
                    let dir = TestDir::new("p01cd-export");
                    let mut config = dir.config();
                    config.max_document_bytes = 16 * 1024;
                    let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
                    let receipt =
                        "        send({\"type\": \"saved\", \"name\": name, \"format\": fmt, \"bytes\": (session_dir / name).stat().st_size})";
                    assert_eq!(script.matches(receipt).count(), 1);
                    let injection = r#"        control = Path(__file__).parent / 'next-export'
        if fmt == 'rtf' and control.is_file():
            shutil.copyfile(control, session_dir / name)
"#;
                    write_executable(&config.bridge, script.replace(receipt, &format!("{injection}{receipt}")))
                        .unwrap_or_else(|e| panic!("inject: {e}"));
                    let source = dir.user_doc(&format!("source.{format}"), original);
                    let target = match route {
                        "save" => source.clone(),
                        "save-as-new" => dir.path().join(format!("new.{format}")),
                        _ => dir.user_doc(&format!("existing.{format}"), original),
                    };
                    let before = fs::read(&target).ok();
                    let mut session = Session::open(config, "p01cd", &source).unwrap_or_else(|e| panic!("open: {e}"));
                    let key = session.recovery_key().to_owned();
                    let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft path"));
                    if dirty {
                        session.mark_dirty();
                        session.recovery().write_draft(&key, recovery_source_bytes(), true).unwrap_or_else(|e| panic!("valid prior recovery: {e}"));
                    }
                    let private = session.session_dir().join(format!("source.{format}"));
                    let confirmation = if route == "save-as-existing" {
                        match session.save_as(&target) {
                            Err(EngineError::OverwriteRequired(value)) => Some(value),
                            other => panic!("confirmation: {other:?}"),
                        }
                    } else {
                        None
                    };
                    const LIVE: &str = "live format export receipt marker";
                    session.forward(BridgeRequest::Command { command: ".uno:ExecuteSearch".into(), args: Some(format!(r#"{{"SearchItem.SearchString":{{"type":"string","value":"{LIVE}"}},"SearchItem.Command":{{"type":"long","value":"0"}}}}"#)) }).unwrap_or_else(|e| panic!("live marker: {e}"));
                    fs::write(dir.path().join("next-export"), invalid).unwrap_or_else(|e| panic!("export bytes: {e}"));
                    let attempt = if route == "save" { session.save() } else { session.save_as_checked(&target, confirmation.as_deref()) };
                    if fault == "valid-control" {
                        assert_eq!(attempt.unwrap_or_else(|e| panic!("known valid {format}: {e}")), target);
                        assert_eq!(fs::read(&target).unwrap_or_default(), replacement);
                        assert!(!session.is_dirty() && !draft.exists());
                        controls += 1;
                        println!("P01D_CONTROL format={format} route={route} dirty={dirty} valid=true");
                        continue;
                    }
                    let source_ok = fs::read(&source).ok().as_deref() == Some(original);
                    let target_ok = fs::read(&target).ok() == before;
                    let cache_ok = fs::read(&private).ok().as_deref() == Some(original);
                    let draft_ok = if dirty { fs::read(&draft).ok().as_deref() == Some(recovery_source_bytes()) } else { !draft.exists() };
                    let authority_ok = session.destination() == source.as_path()
                        && session.recovery_key() == key
                        && session.destination_baseline_verified()
                        && session.source_cache_current()
                        && session.recovery_ownership_verified()
                        && !session.publication_durability_unconfirmed();
                    let dirty_ok = session.is_dirty() == dirty;
                    println!(
                        "P01D_FAULT format={format} route={route} dirty={dirty} fault={fault} result={attempt:?} source={source_ok} target={target_ok} cache={cache_ok} draft={draft_ok} authority={authority_ok} dirty_preserved={dirty_ok}"
                    );
                    if !matches!(attempt, Err(EngineError::InvalidExportPackage(_)))
                        || !(source_ok && target_ok && cache_ok && draft_ok && authority_ok && dirty_ok)
                    {
                        violations.push(format!("{format}/{route}/{dirty}/{fault}"));
                        continue;
                    }
                    let live = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("live core: {e}"));
                    assert!(matches!(live.response,BridgeResponse::State { selection,.. } if selection==LIVE));
                    fs::write(dir.path().join("next-export"), replacement).unwrap_or_else(|e| panic!("retry: {e}"));
                    let saved = if route == "save" { session.save() } else { session.save_as_checked(&target, confirmation.as_deref()) };
                    assert_eq!(saved.unwrap_or_else(|e| panic!("valid retry: {e}")), target);
                    assert_eq!(fs::read(&target).unwrap_or_default(), replacement);
                    assert!(!session.is_dirty() && !draft.exists());
                }
            }
        }
    }
    assert_eq!(controls, 6);
    println!("P01D_SUMMARY controls={controls} violations={}", violations.len());
    assert!(violations.is_empty(), "malformed exports must refuse publication: {violations:?}");
}

#[test]
fn ordered_response_identity_wrong_complete_replies_quarantine_before_publication() {
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    const LIVE: &str = "ordered-response-live-marker";
    let mut violations = Vec::new();
    let mut controls = 0;
    for command in [
        ".uno:ExecuteSearch",
        ".uno:SelectAll",
        ".uno:Undo",
        ".uno:Redo",
        ".uno:CharBackColor",
        ".uno:AttributePageSize",
        ".uno:Orientation",
        ".uno:DefaultBullet",
        ".uno:InsertPagebreak",
        ".uno:InsertTable",
        ".uno:SpacePara1",
        ".uno:SpacePara115",
        ".uno:SpacePara15",
        ".uno:SpacePara2",
        ".uno:LeftPara",
        ".uno:CenterPara",
        ".uno:RightPara",
        ".uno:JustifyPara",
        ".uno:StyleApply",
        ".uno:ParaspaceIncrease",
        ".uno:ParaspaceDecrease",
    ] {
        for dirty in [false, true] {
            for fault in [
                "generic",
                "sibling",
                "case",
                "state",
                "opened",
                "geometry",
                "saved",
                "bye",
                "hello",
                "tile",
                "exact",
                "predispatch-invalid",
                "predispatch-unsupported",
            ] {
                let dir = TestDir::new("ordered-response-identity");
                let config = dir.config();
                let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
                let marker = "        command = message.get(\"command\")\n";
                assert_eq!(script.matches(marker).count(), 1);
                let field = format!(
                    r#"        if command == ".uno:TestOrderedIdentityLive":
            selected_text = "{LIVE}"
            send({{"type":"accepted","operation":"command"}})
            continue
        if command == "{command}":
            fault = "{fault}"
            if fault == "exact":
                reply = {{"type":"accepted","operation":command}}
            elif fault == "predispatch-invalid":
                reply = {{"type":"error","code":"invalid_args","message":"synthetic predispatch refusal"}}
            elif fault == "predispatch-unsupported":
                reply = {{"type":"error","code":"unsupported","message":"synthetic predispatch refusal"}}
            elif fault == "generic":
                reply = {{"type":"accepted","operation":"command"}}
            elif fault == "sibling":
                reply = {{"type":"accepted","operation":".uno:Undo" if command != ".uno:Undo" else ".uno:SelectAll"}}
            elif fault == "case":
                reply = {{"type":"accepted","operation":command.upper()}}
            elif fault == "state":
                reply = {{"type":"state","selection":"foreign state","truncated":False}}
            elif fault == "opened":
                reply = {{"type":"document_opened","width_twips":12808,"height_twips":16408,"tile_mode":1}}
            elif fault == "geometry":
                reply = {{"type":"page_geometry","geometry":None}}
            elif fault == "saved":
                reply = {{"type":"saved","name":"foreign.odt","format":"odt","bytes":0}}
            elif fault == "bye":
                reply = {{"type":"bye"}}
            elif fault == "hello":
                reply = {{"type":"hello","protocol":1,"product":"fake","version":"1","build_id":"synthetic","lok_ready":True}}
            elif fault == "tile":
                reply = {{"type":"tile","width":1,"height":1,"tile_mode":1,"byte_len":4}}
            else:
                raise RuntimeError("unknown synthetic fault")
            if not fault.startswith("predispatch"):
                send({{"type":"callback","kind":"LOK_CALLBACK_STATE_CHANGED","payload":".uno:Bold=true"}},kind=2)
            send(reply)
            if fault == "tile":
                sys.stdout.buffer.write(struct.pack(">I",5)+b"\x03"+bytes([7])*4)
                sys.stdout.buffer.flush()
            continue
"#
                );
                write_executable(&config.bridge, script.replace(marker, &format!("{marker}{field}"))).unwrap_or_else(|e| panic!("inject: {e}"));
                let source = dir.user_doc("source.odt", recovery_source_bytes());
                let destination = dir.path().join("new.odt");
                let pdf = dir.path().join("new.pdf");
                let mut session = Session::open(config.clone(), "ordered-response", &source).unwrap_or_else(|e| panic!("open: {e}"));
                let initial = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("initial state: {e}"));
                assert!(matches!(initial.response, BridgeResponse::State { selection, .. } if selection == "fake"));
                let armed = session
                    .forward(BridgeRequest::Command { command: ".uno:TestOrderedIdentityLive".to_owned(), args: None })
                    .unwrap_or_else(|e| panic!("arm live marker: {e}"));
                assert!(matches!(armed.response, BridgeResponse::Accepted { operation } if operation == "command"));
                if dirty {
                    session.mark_dirty();
                }
                let key = session.recovery_key().to_owned();
                let draft = session.recovery().write_draft(&key, PRIOR, true).unwrap_or_else(|e| panic!("prior draft: {e}"));
                let private = session.session_dir().join(session.source_name());
                let args = match command {
                    ".uno:ExecuteSearch" => Some(
                        r#"{"SearchItem.SearchString":{"type":"string","value":"Hello"},"SearchItem.Command":{"type":"long","value":"0"}}"#
                            .to_owned(),
                    ),
                    ".uno:CharBackColor" => Some(r#"{"CharBackColor":{"type":"long","value":"-1"}}"#.to_owned()),
                    ".uno:AttributePageSize" => Some(r#"{"PaperFormat":{"type":"long","value":"5"}}"#.to_owned()),
                    ".uno:Orientation" => Some(r#"{"isLandscape":{"type":"boolean","value":"true"}}"#.to_owned()),
                    ".uno:InsertTable" => Some(r#"{"Columns":{"type":"long","value":"3"},"Rows":{"type":"long","value":"2"}}"#.to_owned()),
                    ".uno:StyleApply" => {
                        Some(r#"{"Style":{"type":"string","value":"Title"},"FamilyName":{"type":"string","value":"ParagraphStyles"}}"#.to_owned())
                    }
                    _ => None,
                };
                let result = session.forward(BridgeRequest::Command { command: command.to_owned(), args });
                let source_ok = fs::read(&source).ok().as_deref() == Some(recovery_source_bytes());
                let private_ok = fs::read(&private).ok().as_deref() == Some(recovery_source_bytes());
                let draft_ok = fs::read(&draft).ok().as_deref() == Some(PRIOR);
                let authority_ok = session.destination() == source.as_path()
                    && session.recovery_key() == key
                    && session.destination_baseline_verified()
                    && session.source_cache_current()
                    && session.recovery_ownership_verified()
                    && !session.publication_durability_unconfirmed();
                assert!(source_ok && private_ok && draft_ok && authority_ok && !destination.exists() && !pdf.exists());
                if fault == "exact" || fault.starts_with("predispatch") {
                    if fault == "exact" {
                        let reply = result.unwrap_or_else(|e| panic!("exact response: {e}"));
                        assert!(matches!(reply.response, BridgeResponse::Accepted { operation } if operation == command));
                    } else {
                        let expected = if fault == "predispatch-invalid" { "invalid_args" } else { "unsupported" };
                        assert!(matches!(result, Err(EngineError::Bridge { code, .. }) if code == expected));
                    }
                    assert!(!session.ordered_command_completion_uncertain() && session.is_dirty() == dirty);
                    let reply = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("same process: {e}"));
                    assert!(matches!(reply.response, BridgeResponse::State { selection, .. } if selection == LIVE));
                    // Nonordered generic Accepted is still the existing contract.
                    let ordinary = session
                        .forward(BridgeRequest::Command { command: ".uno:Bold".to_owned(), args: None })
                        .unwrap_or_else(|e| panic!("ordinary response: {e}"));
                    assert!(matches!(ordinary.response, BridgeResponse::Accepted { operation } if operation == "command"));
                    let after_ordinary = session.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("same process after ordinary command: {e}"));
                    assert!(matches!(after_ordinary.response, BridgeResponse::State { selection, .. } if selection == LIVE));
                    controls += 1;
                    println!("P03B_CONTROL command={command} dirty={dirty} reply={fault} live=true");
                    continue;
                }
                let quarantined = session.ordered_command_completion_uncertain() && session.is_dirty();
                println!(
                    "P03B_FAULT command={command} dirty={dirty} reply={fault} result={result:?} quarantine={quarantined} source={source_ok} cache={private_ok} draft={draft_ok} authority={authority_ok}"
                );
                if !matches!(result, Err(EngineError::OrderedCommandCompletionUncertain)) || !quarantined {
                    violations.push(format!("{command}/{dirty}/{fault}"));
                    continue;
                }
                assert!(matches!(session.save(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.save_as(&destination), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.export_pdf(&pdf), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.generate_print_preview(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.autosave(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.restart_core(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.restore_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.discard_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(session.forward(BridgeRequest::PageGeometry), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(!destination.exists() && !pdf.exists());
                assert_eq!(fs::read(&source).unwrap_or_default(), recovery_source_bytes());
                assert_eq!(fs::read(&private).unwrap_or_default(), recovery_source_bytes());
                assert_eq!(fs::read(&draft).unwrap_or_default(), PRIOR);
                session.close().unwrap_or_else(|e| panic!("close: {e}"));
                assert_eq!(fs::read(&draft).unwrap_or_default(), PRIOR);
                let mut reopened = Session::open(config, "ordered-response-reopened", &source).unwrap_or_else(|e| panic!("reopen: {e}"));
                assert!(!reopened.ordered_command_completion_uncertain() && reopened.recovery_draft_exists());
                let restarted = reopened.forward(BridgeRequest::State).unwrap_or_else(|e| panic!("fresh core: {e}"));
                assert!(matches!(restarted.response, BridgeResponse::State { selection, .. } if selection == "fake"));
            }
        }
    }
    assert_eq!(controls, 126);
    println!("P03B_SUMMARY controls={controls} violations={}", violations.len());
    assert!(violations.is_empty(), "ordered responses must be exact: {violations:?}");
}

#[test]
fn recovery_restore_refuses_invalid_legacy_packages_before_cache_or_core_changes() {
    const VALID: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    const LIVE: &str = "recovery-restore-live-marker";
    fn wrong_xml() -> Vec<u8> {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, content) in [
            ("mimetype", b"application/vnd.oasis.opendocument.text".as_slice()),
            ("content.xml", b"<not-an-odt/>".as_slice()),
            ("META-INF/manifest.xml", br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#.as_slice()),
        ] {
            zip.start_file(name, opts).unwrap_or_else(|e| panic!("entry: {e}"));
            zip.write_all(content).unwrap_or_else(|e| panic!("write: {e}"));
        }
        zip.finish().unwrap_or_else(|e| panic!("ZIP: {e}")).into_inner()
    }

    let mut violations = Vec::new();
    let mut controls = 0;
    for format in ["odt", "txt"] {
        for route in ["restore-clean", "restore-dirty", "restart-crashed"] {
            for fault in ["pk-only", "truncated", "local-header", "wrong-xml", "expanded-limit", "compressed-read-cap", "valid", "absent"] {
                let dir = TestDir::new("legacy-recovery");
                let mut config = dir.config();
                if fault == "expanded-limit" {
                    config.max_document_bytes = 16 * 1024; // valid native fixture is 12,196 compressed and 40,004 expanded bytes.
                }
                if fault == "compressed-read-cap" {
                    config.recovery_limits = RecoveryLimits { per_draft: 2048, total: 64 * 1024 };
                }
                let original = if format == "odt" { recovery_source_bytes() } else { b"Original synthetic text\n" };
                let source = dir.user_doc(&format!("source.{format}"), original);
                let trace = dir.path().join("restore-trace.log");
                let script = fs::read_to_string(&config.bridge).unwrap_or_else(|e| panic!("fixture: {e}"));
                let log_marker = "    mtype = message.get(\"type\")\n";
                let log = format!(
                    "{log_marker}    with open({:?}, 'a', encoding='utf-8') as trace:\n        print(mtype, message.get('name',''), sep='|', file=trace)\n",
                    trace.to_string_lossy()
                );
                let command_marker = "        command = message.get(\"command\")\n";
                let live = format!(
                    r#"{command_marker}        if command == ".uno:TestRestoreLive":
            selected_text = "{LIVE}"
            send({{"type":"accepted","operation":"command"}})
            continue
"#
                );
                assert_eq!(script.matches(log_marker).count(), 1);
                assert_eq!(script.matches(command_marker).count(), 1);
                write_executable(&config.bridge, script.replace(log_marker, &log).replace(command_marker, &live))
                    .unwrap_or_else(|e| panic!("fixture: {e}"));
                let mut session = Session::open(config, "legacy-recovery", &source).unwrap_or_else(|e| panic!("open: {e}"));
                session.forward(BridgeRequest::Command { command: ".uno:TestRestoreLive".into(), args: None }).unwrap_or_else(|e| panic!("arm: {e}"));
                let started_dirty = route != "restore-clean";
                if started_dirty {
                    session.mark_dirty();
                }
                let key = session.recovery_key().to_owned();
                let old_name = session.source_name().to_owned();
                let old_private = session.session_dir().join(&old_name);
                let odt_private = session.session_dir().join("source.odt");
                let draft = session.recovery().draft_path(&key).unwrap_or_else(|| panic!("draft"));
                let mut bad = match fault {
                    "pk-only" => b"PK\x03\x04legacy-invalid-recovery".to_vec(),
                    "truncated" => VALID[..VALID.len() - 22].to_vec(),
                    "wrong-xml" => wrong_xml(),
                    "compressed-read-cap" => vec![b'x'; 3000],
                    _ => VALID.to_vec(),
                };
                if fault == "local-header" {
                    assert_eq!(&bad[30..38], b"mimetype");
                    bad[30] = b'x';
                }
                if fault != "absent" {
                    // Simulate a historical draft left by an older writer; the
                    // current write quota must not prevent the legacy fixture.
                    session.recovery().write_draft(&key, recovery_source_bytes(), true).unwrap_or_else(|e| panic!("seed draft: {e}"));
                    fs::write(&draft, &bad).unwrap_or_else(|e| panic!("legacy draft: {e}"));
                }
                if route == "restart-crashed" {
                    assert!(session.forward(BridgeRequest::Command { command: ".uno:TestCrash".into(), args: None }).is_err());
                }
                let before = fs::read_to_string(&trace).unwrap_or_else(|e| panic!("trace: {e}"));
                let result = if route == "restart-crashed" { session.restart_core() } else { session.restore_draft() };
                let after = fs::read_to_string(&trace).unwrap_or_else(|e| panic!("trace: {e}"));
                let original_ok = fs::read(&source).ok().as_deref() == Some(original);
                let old_cache_ok = fs::read(&old_private).ok().as_deref() == Some(original)
                    && session.source_name() == old_name
                    && (format == "odt" || !odt_private.exists());
                let draft_ok = if fault == "absent" { !draft.exists() } else { fs::read(&draft).ok().as_deref() == Some(bad.as_slice()) };
                let authority_ok = session.destination() == source.as_path()
                    && session.recovery_key() == key
                    && session.destination_baseline_verified()
                    && session.source_cache_current()
                    && session.recovery_ownership_verified()
                    && !session.publication_durability_unconfirmed()
                    && !session.ordered_command_completion_uncertain();
                assert!(original_ok && draft_ok && authority_ok);
                if fault == "valid" {
                    assert!(matches!(result, Ok(true)) && session.is_dirty());
                    assert_eq!(session.source_name(), "source.odt");
                    assert_eq!(fs::read(&odt_private).unwrap_or_default(), VALID);
                    assert!(format == "odt" || !old_private.exists());
                    assert!(after[before.len()..].contains("open|source.odt\n"));
                    let state = session.selection_text().unwrap_or_else(|e| panic!("fresh state: {e}"));
                    assert_eq!(state.0, "fake");
                    controls += 1;
                } else if fault == "absent" {
                    assert!(matches!(result, Ok(false)) && old_cache_ok);
                    assert_eq!(session.is_dirty(), route == "restore-dirty");
                    if route == "restart-crashed" {
                        assert!(after[before.len()..].contains(&format!("open|{old_name}\n")));
                    } else {
                        assert_eq!(after, before);
                        assert_eq!(session.selection_text().unwrap_or_else(|e| panic!("live: {e}")).0, LIVE);
                    }
                    controls += 1;
                } else {
                    let typed = match fault {
                        "compressed-read-cap" => {
                            matches!(&result, Err(EngineError::Recovery(pho_docs_engine::RecoveryError::Io(error))) if error.kind() == std::io::ErrorKind::InvalidData)
                        }
                        "expanded-limit" => matches!(&result, Err(EngineError::RecoveryRestoreValidationLimit(_))),
                        _ => matches!(&result, Err(EngineError::InvalidRecoveryRestorePackage(_))),
                    };
                    let refused = typed && old_cache_ok && after == before && session.is_dirty() == started_dirty;
                    println!(
                        "P03C_FAULT format={format} route={route} fault={fault} result={result:?} cache={old_cache_ok} trace_unchanged={} dirty={}",
                        after == before,
                        session.is_dirty()
                    );
                    if !refused {
                        violations.push(format!("{format}/{route}/{fault}"));
                        continue;
                    }
                    if route != "restart-crashed" {
                        assert_eq!(session.selection_text().unwrap_or_else(|e| panic!("same live core: {e}")).0, LIVE);
                    }
                    assert_eq!(fs::read(&draft).unwrap_or_default(), bad);
                    assert_eq!(fs::read(&old_private).unwrap_or_default(), original);
                }
            }
        }
    }
    assert_eq!(controls, 12);
    println!("P03C_SUMMARY controls={controls} violations={}", violations.len());
    assert!(violations.is_empty(), "invalid old drafts must refuse restoration before cache/core changes: {violations:?}");
}

#[path = "fixtures/ext_text_fault.rs"]
mod ext_text_fault;

#[test]
fn ext_text_input_transport_and_identity_uncertainty_fences_publication() {
    use pho_docs_protocol::ExtTextInputKind;
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    let mut violations = Vec::new();
    let mut controls = 0;
    for fail_at in [1, 2, 3] {
        for initial_dirty in [false, true] {
            for prior_present in [false, true] {
                for fault in [
                    "generic",
                    "sibling",
                    "case",
                    "state",
                    "opened",
                    "tile",
                    "eof",
                    "partial",
                    "exact",
                    "selection_collapse_unconfirmed",
                    "bad_ext_text_input",
                    "unsupported",
                    "no_document",
                ] {
                    let dir = TestDir::new("ext-text-uncertainty");
                    let config = dir.config();
                    let trace = dir.path().join("text-trace");
                    let base = fs::read_to_string(&config.bridge).expect("fixture");
                    write_executable(&config.bridge, ext_text_fault::inject(&base, &trace, fail_at, fault)).expect("inject");
                    let source = dir.user_doc("source.odt", recovery_source_bytes());
                    let target = dir.path().join("new.odt");
                    let pdf = dir.path().join("new.pdf");
                    let mut session = Session::open(config.clone(), "text-fault", &source).expect("open");
                    if initial_dirty {
                        session.mark_dirty();
                    }
                    let key = session.recovery_key().to_owned();
                    let draft = session.recovery().draft_path(&key).expect("valid recovery key");
                    if prior_present {
                        assert_eq!(session.recovery().write_draft(&key, PRIOR, true).expect("prior draft"), draft);
                    }
                    let private = session.session_dir().join(session.source_name());
                    let mut result = None;
                    let mut expected_marker = "fake".to_owned();
                    let steps = [(ExtTextInputKind::Input, "first"), (ExtTextInputKind::End, ""), (ExtTextInputKind::Input, "later")];
                    for (index, (event, text)) in steps.iter().take(fail_at).enumerate() {
                        let reply = session.forward(BridgeRequest::ExtTextInput { event: *event, text: (*text).to_owned() });
                        if index + 1 == fail_at {
                            result = Some(reply);
                            break;
                        }
                        assert!(
                            matches!(reply.expect("prior exact reply").response, BridgeResponse::Accepted {operation} if operation == "ext_text_input")
                        );
                        if *event == ExtTextInputKind::Input {
                            session.mark_dirty(); // document's P0.3a accepted-Input behavior
                        }
                        expected_marker.push_str(&format!("|{}:{text}", if *event == ExtTextInputKind::Input { "input" } else { "end" }));
                    }
                    let result = result.expect("fault result");
                    let draft_unchanged = || if prior_present { fs::read(&draft).ok().as_deref() == Some(PRIOR) } else { !draft.exists() };
                    let authority_ok = session.destination() == source.as_path()
                        && session.recovery_key() == key
                        && session.destination_baseline_verified()
                        && session.source_cache_current()
                        && session.recovery_ownership_verified()
                        && !session.publication_durability_unconfirmed();
                    assert!(authority_ok && draft_unchanged() && !target.exists() && !pdf.exists());
                    assert_eq!(fs::read(&source).expect("source"), recovery_source_bytes());
                    assert_eq!(fs::read(&private).expect("cache"), recovery_source_bytes());
                    let before = fs::read_to_string(&trace).expect("exact trace");
                    let expected_count = if matches!(fault, "selection_collapse_unconfirmed" | "bad_ext_text_input" | "unsupported" | "no_document") {
                        fail_at - 1
                    } else {
                        fail_at
                    };
                    assert_eq!(before.lines().filter(|l| l.starts_with("post|")).count(), expected_count);
                    assert_eq!(before.lines().filter(|l| l.contains("|ext_text_input|")).count(), fail_at);
                    assert_eq!(before.lines().filter(|l| l.starts_with("open|")).count(), 1);
                    if fault == "exact" || expected_count != fail_at {
                        if fault == "exact" {
                            assert!(matches!(result.expect("exact").response, BridgeResponse::Accepted {operation} if operation == "ext_text_input"));
                            let (event, text) = steps[fail_at - 1];
                            expected_marker.push_str(&format!("|{}:{text}", if event == ExtTextInputKind::Input { "input" } else { "end" }));
                        } else {
                            assert!(matches!(result, Err(EngineError::Bridge{code,..}) if code == fault));
                        }
                        assert!(!session.ordered_command_completion_uncertain() && !session.text_input_completion_uncertain());
                        assert_eq!(session.is_dirty(), initial_dirty || fail_at > 1);
                        let response = session.forward(BridgeRequest::State).expect("same live process");
                        assert!(matches!(response.response, BridgeResponse::State{selection,..} if selection == expected_marker));
                        assert_eq!(fs::read_to_string(&trace).expect("trace").lines().filter(|l| l.starts_with("open|")).count(), 1);
                        controls += 1;
                        continue;
                    }
                    let quarantined = matches!(&result, Err(EngineError::TextInputCompletionUncertain))
                        && session.is_dirty()
                        && session.text_input_completion_uncertain()
                        && !session.ordered_command_completion_uncertain();
                    println!(
                        "P03D_FAULT at={fail_at} initial_dirty={initial_dirty} prior={prior_present} fault={fault} result={result:?} dirty={} quarantine={quarantined} source/cache/draft/authority=true",
                        session.is_dirty()
                    );
                    if !quarantined {
                        violations.push(format!("{fail_at}/{initial_dirty}/{prior_present}/{fault}"));
                        continue;
                    }
                    assert!(matches!(session.save(), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.save_as(&target), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.export_pdf(&pdf), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.generate_print_preview(), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.autosave(), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.restart_core(), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.restore_draft(), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::TextInputCompletionUncertain)));
                    assert!(matches!(session.discard_draft(), Err(EngineError::TextInputCompletionUncertain)));
                    assert_eq!(fs::read_to_string(&trace).expect("no dispatch"), before);
                    assert!(draft_unchanged() && !target.exists() && !pdf.exists());
                    assert_eq!(fs::read(&private).expect("cache"), recovery_source_bytes());
                    assert_eq!(fs::read(&source).expect("source"), recovery_source_bytes());
                    session.close().expect("explicit close");
                    let mut fresh = Session::open(config, "text-fresh", &source).expect("explicit reopen");
                    assert!(!fresh.ordered_command_completion_uncertain() && !fresh.text_input_completion_uncertain());
                    assert_eq!(fresh.recovery_draft_exists(), prior_present);
                    if prior_present {
                        assert!(fresh.restore_draft().expect("explicit restore from valid prior"));
                        assert_eq!(fs::read(fresh.session_dir().join(fresh.source_name())).expect("restored cache"), PRIOR);
                        assert!(fresh.is_dirty());
                    }
                    assert!(draft_unchanged());
                }
            }
        }
    }
    assert_eq!(controls, 60);
    println!("P03D_SUMMARY controls={controls} violations={}", violations.len());
    assert!(violations.is_empty(), "uncertain text input must fence publication: {violations:?}");
}

#[test]
fn untitled_seed_allocator_never_reuses_orphan_or_uncertain_recovery_identity() {
    use pho_docs_engine::RecoveryStore;
    let dir = TestDir::new("orphan-seed-identity");
    let config = dir.config();
    let state = &config.state_root;
    let recovery = RecoveryStore::new(state, config.recovery_limits);
    let seed_dir = state.join("pho-docs-new");
    let prior = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    let sentinel = dir.user_doc("unrelated", b"unrelated sentinel");
    fs::create_dir_all(&seed_dir).expect("seed directory");
    let mut violations = Vec::new();
    for (serial, fault) in [(1, "draft"), (2, "draft-link"), (3, "key-file"), (4, "key-link")] {
        let seed = seed_dir.join(format!("Untitled-{serial}.rtf"));
        let key = RecoveryStore::key_for_path(&seed);
        let draft = recovery.draft_path(&key).expect("key");
        let parent = draft.parent().expect("key directory");
        match fault {
            "draft" => {
                assert_eq!(recovery.write_draft(&key, prior, true).expect("legacy prior"), draft);
            }
            "draft-link" => {
                fs::create_dir_all(parent).expect("key directory");
                symlink(&sentinel, &draft).expect("uncertain draft link");
            }
            "key-file" => fs::write(parent, b"not a recovery directory").expect("uncertain key entry"),
            "key-link" => {
                let elsewhere = dir.path().join("unrelated-dir");
                fs::create_dir_all(&elsewhere).expect("unrelated directory");
                symlink(elsewhere, parent).expect("uncertain key link");
            }
            _ => panic!("fault"),
        }
        assert!(!seed.exists());
        let result = if serial % 2 == 0 {
            pho_docs_engine::create_template_document(state, serial, "calendar")
        } else {
            pho_docs_engine::create_blank_document(state, serial)
        };
        let refused = matches!(&result, Err(EngineError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists) && !seed.exists();
        println!("P03E_ALLOCATOR fault={fault} result={result:?} seed_exists={} refused={refused}", seed.exists());
        if !refused {
            violations.push(fault);
        }
        match fault {
            "draft" => assert_eq!(fs::read(&draft).expect("prior kept"), prior),
            "draft-link" => assert_eq!(fs::read_link(&draft).expect("link kept"), sentinel),
            "key-file" => assert_eq!(fs::read(parent).expect("key entry kept"), b"not a recovery directory"),
            "key-link" => assert!(fs::symlink_metadata(parent).expect("link kept").file_type().is_symlink()),
            _ => panic!("fault"),
        }
        assert_eq!(fs::read(&sentinel).expect("unrelated bytes"), b"unrelated sentinel");
    }
    let fresh = pho_docs_engine::create_blank_document(state, 5).expect("fresh identity control");
    assert_eq!(fresh, seed_dir.join("Untitled-5.rtf"));
    let fresh_bytes = fs::read(&fresh).expect("fresh seed");
    assert!(fresh_bytes.starts_with(b"{\\rtf1"));
    assert!(
        matches!(pho_docs_engine::create_blank_document(state, 5), Err(EngineError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&fresh).expect("existing seed control"), fresh_bytes);
    println!("P03E_ALLOCATOR_SUMMARY controls=2 violations={}", violations.len());
    assert!(violations.is_empty(), "new untitled identity must not collide with recovery history: {violations:?}");
}

#[test]
fn fresh_seed_receipt_refuses_replaced_or_reserved_identity_before_open() {
    use pho_docs_engine::{RecoveryStore, create_owned_blank_document, create_owned_template_document};
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    let dir = TestDir::new("created-seed-receipt");
    let config = dir.config();
    let state = &config.state_root;
    let recovery = RecoveryStore::new(state, config.recovery_limits);

    // A foreign inode with exactly the original seed bytes is still not our receipt.
    let seed = create_owned_blank_document(state, 1).unwrap_or_else(|error| panic!("original private seed: {error}"));
    let original = fs::read(seed.path()).unwrap_or_else(|error| panic!("seed bytes: {error}"));
    let replacement = dir.user_doc("replacement.rtf", &original);
    fs::rename(&replacement, seed.path()).unwrap_or_else(|error| panic!("replace exact same bytes: {error}"));
    assert!(!seed.is_current());
    assert!(matches!(Session::open_created_seed(config.clone(), "replaced", &seed), Err(EngineError::SourceChanged)));
    assert!(!state.join("pho-docs/session/replaced").exists(), "refuse before starting core");
    seed.cleanup();
    assert_eq!(fs::read(seed.path()).unwrap_or_else(|error| panic!("foreign preserved: {error}")), original);

    let seed = create_owned_template_document(state, 2, "calendar").unwrap_or_else(|error| panic!("template receipt: {error}"));
    let original = fs::read(seed.path()).unwrap_or_else(|error| panic!("seed bytes: {error}"));
    let key = RecoveryStore::key_for_path(seed.path());
    let draft = recovery.write_draft(&key, PRIOR, true).unwrap_or_else(|error| panic!("arriving recovery: {error}"));
    assert!(!seed.is_current());
    assert!(matches!(Session::open_created_seed(config.clone(), "reserved", &seed), Err(EngineError::SourceChanged)));
    assert!(!state.join("pho-docs/session/reserved").exists());
    seed.cleanup();
    assert_eq!(fs::read(seed.path()).unwrap_or_else(|error| panic!("reserved seed preserved: {error}")), original);
    assert_eq!(fs::read(draft).unwrap_or_else(|error| panic!("prior recovery preserved: {error}")), PRIOR);

    let seed = create_owned_blank_document(state, 3).unwrap_or_else(|error| panic!("healthy receipt: {error}"));
    assert!(seed.is_current());
    let mut session = Session::open_created_seed(config, "healthy", &seed).unwrap_or_else(|error| panic!("exact fresh seed opens: {error}"));
    assert_eq!(session.destination(), seed.path());
    assert!(!session.recovery_draft_exists());
    session.close().unwrap_or_else(|error| panic!("close: {error}"));
    seed.cleanup();
    assert!(!seed.path().exists());
}

#[test]
fn incomplete_pdf_export_is_refused_without_publishing_or_losing_prior_preview() {
    // Repo-original basic-text.odt exported by pinned Writer during the
    // verified P0.3d strict fidelity gate (new local evidence identity).
    const VALID: &[u8] = include_bytes!("fixtures/native-simple.pdf");
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    const LIVE: &str = "pdf-completion-live-marker";
    assert!(VALID.starts_with(b"%PDF-") && VALID.ends_with(b"%%EOF\n"));
    let mut violations = Vec::new();
    let mut controls = 0;
    for route in ["export-new", "export-existing", "preview"] {
        for dirty in [false, true] {
            for fault in ["header-only", "body-truncated", "tail-truncated", "no-header", "valid"] {
                let dir = TestDir::new("pdf-completion");
                let config = dir.config();
                let next = dir.user_doc("next-pdf", VALID);
                let script = fs::read_to_string(&config.bridge).expect("fixture");
                let original_pdf = "            (session_dir / name).write_bytes(FAKE_PDF)\n";
                assert_eq!(script.matches(original_pdf).count(), 1);
                let new_pdf = format!("            (session_dir / name).write_bytes(Path({:?}).read_bytes())\n", next.to_string_lossy());
                let command = "        command = message.get(\"command\")\n";
                let live = format!(
                    r#"{command}        if command == ".uno:TestPdfCompletionLive":
            selected_text = "{LIVE}"
            send({{"type":"accepted","operation":"command"}})
            continue
"#
                );
                assert_eq!(script.matches(command).count(), 1);
                write_executable(&config.bridge, script.replace(original_pdf, &new_pdf).replace(command, &live)).expect("synthetic executable");
                let source = dir.user_doc("source.odt", recovery_source_bytes());
                let target = dir.path().join("target.pdf");
                if route == "export-existing" {
                    fs::write(&target, VALID).expect("existing private PDF");
                }
                let mut session = Session::open(config, "pdf-completion", &source).expect("open");
                session.forward(BridgeRequest::Command { command: ".uno:TestPdfCompletionLive".to_owned(), args: None }).expect("arm live marker");
                if dirty {
                    session.mark_dirty();
                }
                let key = session.recovery_key().to_owned();
                let draft = session.recovery().write_draft(&key, PRIOR, true).expect("prior recovery");
                let previous = session.generate_print_preview().expect("valid prior preview");
                assert!(previous.is_current());
                let previous_path = previous.path().to_owned();
                let private = session.session_dir().join(session.source_name());
                let baseline = session.baseline().clone();
                let before_target = fs::read(&target).ok();
                let confirmation = if route == "export-existing" {
                    let Err(EngineError::OverwriteRequired(value)) = session.export_pdf(&target) else { panic!("confirm existing") };
                    Some(value)
                } else {
                    None
                };
                let invalid_bytes = match fault {
                    "header-only" => &VALID[..8],
                    "body-truncated" => &VALID[..VALID.len() / 2],
                    "tail-truncated" => &VALID[..VALID.len() - 6],
                    "no-header" => b"ordinary incomplete file".as_slice(),
                    "valid" => VALID,
                    _ => panic!("unknown ordinary fixture case"),
                };
                fs::write(&next, invalid_bytes).expect("ordinary next export bytes");
                let result = if route == "preview" {
                    session.generate_print_preview().map(|preview| preview.path().to_owned())
                } else {
                    session.export_pdf_checked(&target, confirmation.as_deref())
                };
                assert_eq!(fs::read(&source).expect("original"), recovery_source_bytes());
                assert_eq!(fs::read(&private).expect("cache"), recovery_source_bytes());
                assert_eq!(fs::read(&draft).expect("prior recovery"), PRIOR);
                assert_eq!(fs::read(&previous_path).expect("prior preview bytes"), VALID);
                assert!(previous.is_current());
                assert_eq!(session.selection_text().expect("same live core").0, LIVE);
                assert!(
                    session.destination() == source.as_path()
                        && session.recovery_key() == key
                        && session.baseline() == &baseline
                        && session.destination_baseline_verified()
                        && session.source_cache_current()
                        && session.recovery_ownership_verified()
                        && !session.publication_durability_unconfirmed()
                        && !session.ordered_command_completion_uncertain()
                        && !session.text_input_completion_uncertain()
                        && session.is_dirty() == dirty
                );
                if fault == "valid" {
                    let path = result.expect("complete native PDF accepted");
                    assert_eq!(fs::read(&path).expect("valid output"), VALID);
                    assert_eq!(path == target, route != "preview");
                    controls += 1;
                    continue;
                }
                let target_unchanged = fs::read(&target).ok() == before_target;
                let preview_count = fs::read_dir(previous_path.parent().expect("preview parent"))
                    .expect("private state")
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_name().to_string_lossy().starts_with("print-preview-"))
                    .count();
                let rejected = matches!(&result, Err(EngineError::InvalidExportPackage(_))) && target_unchanged && preview_count == 1;
                println!(
                    "PDF_COMPLETION_FAULT route={route} dirty={dirty} fault={fault} result={result:?} target_unchanged={target_unchanged} previews={preview_count} prior/source/cache/draft/live/authority=true refused={rejected}"
                );
                if !rejected {
                    if let Ok(path) = &result {
                        assert_eq!(fs::read(path).expect("incorrectly published bytes"), invalid_bytes);
                    }
                    violations.push(format!("{route}/{dirty}/{fault}"));
                    continue;
                }
                // On any properly refused export, the same live document can
                // retry exact complete bytes; no restart or draft loss.
                fs::write(&next, VALID).expect("complete retry");
                let retry = if route == "preview" {
                    let preview = session.generate_print_preview().expect("valid preview retry");
                    assert!(preview.is_current() && preview.path() != previous_path);
                    preview.path().to_owned()
                } else {
                    session.export_pdf_checked(&target, confirmation.as_deref()).expect("valid export retry")
                };
                assert_eq!(fs::read(retry).expect("retry output"), VALID);
                assert_eq!(fs::read(&draft).expect("prior recovery after retry"), PRIOR);
                assert!(previous.is_current());
                assert_eq!(session.is_dirty(), dirty);
                assert_eq!(session.selection_text().expect("same live core after retry").0, LIVE);
            }
        }
    }
    assert_eq!(controls, 6);
    println!("PDF_COMPLETION_SUMMARY controls={controls} violations={}", violations.len());
    assert!(violations.is_empty(), "ordinary incomplete PDF must not publish: {violations:?}");
}

#[test]
fn native_view_mode_exact_receipt_uncertainty_preserves_live_authority_and_allows_retry() {
    use pho_docs_engine::{NativeViewMode, RecoveryStore};
    use pho_docs_protocol::{ExtTextInputKind, KeyEventKind, MouseEventKind};
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    for dirty in [false, true] {
        for fault in ["wrong-bool", "wrong-id", "negative-id", "accepted", "state", "foreign-error", "unsupported", "legacy-unsupported"] {
            let dir = TestDir::new("view-mode-receipt");
            let config = dir.config();
            let script = fs::read_to_string(&config.bridge).expect("fixture");
            let marker = "    elif mtype == \"set_view_read_only\":\n";
            let setup = "session_dir = None\n";
            assert_eq!(script.matches(marker).count(), 1);
            assert_eq!(script.matches(setup).count(), 1);
            let response = match fault {
                "wrong-bool" => r#"{"type":"view_read_only_set","enabled":True,"view_id":0}"#,
                "wrong-id" => r#"{"type":"view_read_only_set","enabled":False,"view_id":1}"#,
                "negative-id" => r#"{"type":"view_read_only_set","enabled":False,"view_id":-1}"#,
                "accepted" => r#"{"type":"accepted","operation":"set_view_read_only"}"#,
                "state" => r#"{"type":"state","selection":"not a mode receipt","truncated":False}"#,
                "foreign-error" => r#"{"type":"error","code":"view_mode_unconfirmed","message":"after setter"}"#,
                "unsupported" => r#"{"type":"error","code":"view_mode_unavailable","message":"predispatch"}"#,
                "legacy-unsupported" => r#"{"type":"error","code":"unknown_request","message":"predispatch"}"#,
                _ => unreachable!(),
            };
            let inject = format!(
                "{marker}        view_requests += 1\n        if view_requests == 2:\n            selected_text = \"same-live-view-marker\"\n            send({response})\n            continue\n"
            );
            write_executable(&config.bridge, script.replace(setup, &format!("{setup}view_requests = 0\n")).replace(marker, &inject))
                .expect("fixture injection");
            let source = dir.user_doc("source.odt", source_bytes());
            let recovery = RecoveryStore::new(&config.state_root, config.recovery_limits);
            let prior = recovery.write_draft(&RecoveryStore::key_for_path(&source), PRIOR, true).expect("prior valid draft");
            let mut session = Session::open(config, format!("view-{fault}-{dirty}"), &source).expect("open");
            let cache = session.session_dir().join(session.source_name());
            let original_cache = fs::read(&cache).expect("cache");
            assert_eq!(session.native_view_mode(), NativeViewMode::Editable);
            if dirty {
                session.mark_dirty();
            }
            session.set_view_read_only(true).expect("exact enter");
            assert_eq!(session.native_view_mode(), NativeViewMode::ReadOnly);
            let error = session.set_view_read_only(false).expect_err("invalid exit receipt");
            let unsupported = matches!(fault, "unsupported" | "legacy-unsupported");
            if unsupported {
                assert!(matches!(error, EngineError::ViewModeUnavailable));
                assert_eq!(session.native_view_mode(), NativeViewMode::ReadOnly);
            } else {
                assert!(matches!(error, EngineError::ViewModeUnconfirmed));
                assert_eq!(session.native_view_mode(), NativeViewMode::Unconfirmed);
                for request in [
                    BridgeRequest::Key { event: KeyEventKind::KeyInput, char_code: 0, key_code: 0x0403, modifiers: 0 },
                    BridgeRequest::Mouse { event: MouseEventKind::ButtonDown, x: 200, y: 200, count: 1, button: 0, modifiers: 0 },
                    BridgeRequest::ExtTextInput { event: ExtTextInputKind::Input, text: "must not dispatch".into() },
                    BridgeRequest::Command { command: ".uno:Bold".into(), args: None },
                ] {
                    assert!(matches!(session.forward(request), Err(EngineError::ViewModeUnconfirmed)));
                }
                assert!(!session.session_dir().join("last_mouse.txt").exists());
            }
            assert!(session.native_view_generation_ready());
            assert_eq!(
                session.forward(BridgeRequest::State).expect("same live process").response,
                BridgeResponse::State { selection: "same-live-view-marker".into(), truncated: false }
            );
            assert_eq!(session.is_dirty(), dirty);
            assert_eq!(fs::read(&source).expect("source"), source_bytes());
            assert_eq!(fs::read(&cache).expect("cache"), original_cache);
            assert_eq!(fs::read(&prior).expect("draft"), PRIOR);
            assert!(session.destination_baseline_verified() && session.source_cache_current() && session.recovery_ownership_verified());
            let export = dir.path().join("read-mode.pdf");
            assert_eq!(session.export_pdf(&export).expect("read-only export while unconfirmed"), export);
            assert_eq!(session.is_dirty(), dirty);
            session.set_view_read_only(false).expect("explicit exact retry");
            assert_eq!(session.native_view_mode(), NativeViewMode::Editable);
            assert!(session.forward(BridgeRequest::Command { command: ".uno:Bold".into(), args: None }).is_ok());
            assert!(session.forward(BridgeRequest::SetViewReadOnly { enabled: true }).is_err(), "dedicated receipt path required");
            println!("NATIVE_VIEW_RECEIPT fault={fault} dirty={dirty} same_live=true source/cache/draft/authority=true retry=true");
        }
    }
}

#[test]
fn native_view_mode_resets_only_after_actual_generation_replacement() {
    use pho_docs_engine::{NativeViewMode, RecoveryStore};
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    for fail_open in [false, true] {
        let dir = TestDir::new("view-mode-restore");
        let config = dir.config();
        let source = dir.user_doc("source.odt", source_bytes());
        if fail_open {
            let script = fs::read_to_string(&config.bridge).expect("fixture");
            let open = "    elif mtype == \"open\":\n";
            assert_eq!(script.matches(open).count(), 1);
            let injection = format!(
                r#"{open}        stamp=Path(__file__).with_name("opened-once")
        if stamp.exists():
            send({{"type":"error","code":"load_failed","message":"new generation refused"}})
            continue
        stamp.write_text("first")
"#
            );
            write_executable(&config.bridge, script.replace(open, &injection)).expect("fixture");
        }
        let recovery = RecoveryStore::new(&config.state_root, config.recovery_limits);
        let key = RecoveryStore::key_for_path(&source);
        let prior = recovery.write_draft(&key, b"not a valid ODT", true).expect("legacy malformed draft");
        let mut session = Session::open(config, "view-restore", &source).expect("open");
        session.set_view_read_only(true).expect("read mode");
        assert!(matches!(session.restore_draft(), Err(EngineError::InvalidRecoveryRestorePackage(_))));
        assert_eq!(session.native_view_mode(), NativeViewMode::ReadOnly);
        assert!(session.native_view_generation_ready());
        assert!(session.forward(BridgeRequest::State).is_ok());
        fs::write(&prior, PRIOR).expect("valid recovery");
        let restored = session.restore_draft();
        if fail_open {
            assert!(matches!(restored,Err(EngineError::Bridge{code,..}) if code=="load_failed"));
            assert_eq!(session.native_view_mode(), NativeViewMode::Unconfirmed);
            assert!(!session.native_view_generation_ready());
            assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::ViewModeUnconfirmed)));
            assert!(matches!(session.save(), Err(EngineError::ViewModeUnconfirmed)));
            assert!(matches!(session.set_view_read_only(false), Err(EngineError::ViewModeUnconfirmed)));
        } else {
            assert!(restored.expect("actual new generation"));
            assert_eq!(session.native_view_mode(), NativeViewMode::Editable);
            assert!(session.native_view_generation_ready());
            assert!(session.forward(BridgeRequest::State).is_ok());
        }
        assert_eq!(fs::read(&source).expect("source"), source_bytes());
        assert_eq!(fs::read(&prior).expect("draft"), PRIOR);
    }
}

#[test]
fn native_view_mode_transport_failure_retires_wire_until_explicit_new_open() {
    use pho_docs_engine::{NativeViewMode, RecoveryStore};
    use std::time::Duration;
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    for fault in ["disconnect", "timeout"] {
        for dirty in [false, true] {
            let dir = TestDir::new("view-mode-transport");
            let mut config = dir.config();
            config.bridge_timeout = Duration::from_secs(1);
            let script = fs::read_to_string(&config.bridge).expect("fixture");
            let marker = "    elif mtype == \"set_view_read_only\":\n";
            assert_eq!(script.matches(marker).count(), 1);
            let failure = if fault == "disconnect" {
                "            sys.exit(0)\n"
            } else {
                "            import time\n            time.sleep(3)\n            send({\"type\":\"view_read_only_set\",\"enabled\":False,\"view_id\":0})\n            continue\n"
            };
            let injection = format!(
                r#"{marker}        stamp = Path(__file__).with_name("mode-transport-once")
        if message.get("enabled") is False and not stamp.exists():
            stamp.write_text("failed")
{failure}"#
            );
            write_executable(&config.bridge, script.replace(marker, &injection)).expect("fixture injection");
            let source = dir.user_doc("source.odt", source_bytes());
            let store = RecoveryStore::new(&config.state_root, config.recovery_limits);
            let prior = store.write_draft(&RecoveryStore::key_for_path(&source), PRIOR, true).expect("prior draft");
            let mut session = Session::open(config, format!("view-transport-{fault}-{dirty}"), &source).expect("open");
            if dirty {
                session.mark_dirty();
            }
            let cache = session.session_dir().join(session.source_name());
            let before_cache = fs::read(&cache).expect("cache");
            session.set_view_read_only(true).expect("read mode");
            let failed = session.set_view_read_only(false).expect_err("actual setter transport failure");
            assert!(matches!(failed, EngineError::Core(_) | EngineError::Protocol(_) | EngineError::InvalidReply(_)));
            assert!(dir.path().join("mode-transport-once").exists());
            assert_eq!(session.native_view_mode(), NativeViewMode::Unconfirmed);
            assert!(!session.native_view_generation_ready());
            assert!(matches!(session.forward(BridgeRequest::State), Err(EngineError::ViewModeUnconfirmed)));
            assert!(matches!(session.save(), Err(EngineError::ViewModeUnconfirmed)));
            assert!(matches!(session.set_view_read_only(false), Err(EngineError::ViewModeUnconfirmed)));
            assert_eq!(session.is_dirty(), dirty);
            assert_eq!(fs::read(&source).expect("source"), source_bytes());
            assert_eq!(fs::read(&cache).expect("private cache"), before_cache);
            assert_eq!(fs::read(&prior).expect("draft"), PRIOR);
            // A stopped process cannot preserve live unsaved memory; this is
            // an explicit new generation using the usual verified recovery.
            assert_eq!(session.restart_core().expect("explicit valid reopen"), dirty);
            assert_eq!(session.native_view_mode(), NativeViewMode::Editable);
            assert!(session.native_view_generation_ready());
            assert!(session.forward(BridgeRequest::State).is_ok());
            assert_eq!(fs::read(session.session_dir().join(session.source_name())).expect("new cache"), if dirty { PRIOR } else { source_bytes() });
            assert_eq!(fs::read(&source).expect("source"), source_bytes());
            assert_eq!(fs::read(&prior).expect("prior draft"), PRIOR);
            session.set_view_read_only(true).expect("checked new view");
            session.set_view_read_only(false).expect("checked Edit restore");
            assert_eq!(session.native_view_mode(), NativeViewMode::Editable);
            println!("VIEW_MODE_TRANSPORT fault={fault} dirty={dirty} old_wire_retired=true explicit_new_open=true");
        }
    }
}
