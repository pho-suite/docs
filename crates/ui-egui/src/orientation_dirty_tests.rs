// Orientation alone is a persistent document mutation, not just view layout.
// Keep the authorized Save/recovery/ordered-command routes unchanged.
fn orientation_dirty_source_close_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    incoming_close: bool,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<DocAction>) {
    *time += 0.045;
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
        time: Some(*time),
        events,
        ..Default::default()
    };
    if incoming_close {
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("actual root viewport")).events.push(egui::ViewportEvent::Close);
    }
    let mut action = None;
    let mut output = ctx.run_ui(input, |ui| action = show_document(doc, ui, menu));
    output.textures_delta.clear();
    (output, action)
}

fn orientation_dirty_actual_landscape(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
) {
    doc.active_tab = RibbonTab::Layout;
    let tree = dux1b_settled_tree(ctx, doc, menu, 1920., time);
    let trigger = dux1b_named_node(&tree, "Orientation").unwrap_or_else(|| panic!("actual Orientation trigger")).1.center();
    status_input_click(ctx, doc, menu, 1920., time, trigger);
    let tree = dux1b_settled_tree(ctx, doc, menu, 1920., time);
    let landscape = dux1b_named_node(&tree, "Landscape").unwrap_or_else(|| panic!("actual gallery row")).1.center();
    status_input_click(ctx, doc, menu, 1920., time, landscape);
    let _ = dux1b_settled_tree(ctx, doc, menu, 1920., time);
}

#[test]
fn orientation_only_dirty_success_refused_uncertain_and_real_close_route() {
    assert!(i18n::set_language("en"));
    for mode in ["accepted", "invalid_args", "ordered_completion_timeout"] {
        let dir = TestDir::new("orientation-only-dirty");
        let (config, trace) = status_input_trace_config(&dir);
        if mode != "accepted" {
            let bridge = dir.path().join("fake_bridge.py");
            let script = fs::read_to_string(&bridge).expect("private failure fixture");
            let marker = "        if command == \".uno:Orientation\" and geometry_pages and document_size == [17406, 36854]:";
            assert_eq!(script.matches(marker).count(), 1);
            let reject = format!(
                "        if command == \".uno:Orientation\":\n            send({{\"type\":\"error\",\"code\":{mode:?},\"message\":\"forced orientation rejection\"}})\n            continue\n"
            );
            fs::write(&bridge, script.replace(marker, &format!("{reject}{marker}"))).expect("install synthetic failure fixture");
        }
        let mut ws = Workspace::new(None, Some(config));
        let original = include_bytes!("../../../sample/p0/hello.odt");
        let path = dir.user_doc("orientation.odt", original);
        let id = ws.open_path_from_root(&path).expect("document");
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).expect("window");
        assert!(!doc.is_dirty() && doc.last_edit.is_none() && !doc.page_orientation_known);
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = status_input_trace(&trace);
        orientation_dirty_actual_landscape(&ctx, doc, &menu, &mut time);
        let after = status_input_trace(&trace);
        assert_eq!(
            after[before.len()..].iter().filter(|row| row.starts_with("command|")).map(String::as_str).collect::<Vec<_>>(),
            ["command||.uno:Orientation|||||"],
            "only the actual Orientation command; no paper size or other mutation"
        );
        assert_eq!(fs::read(&path).unwrap_or_default(), original);
        match mode {
            "accepted" => {
                assert!(doc.is_dirty() && doc.last_edit.is_some() && doc.page_orientation_known);
                assert_eq!(doc.page_orientation, PageOrientation::Landscape);
                assert!(crate::document::window_title(&doc.name, doc.is_dirty()).contains(" *"));
                let (output, close) = orientation_dirty_source_close_frame(&ctx, doc, &menu, &mut time, true, vec![]);
                assert!(close.is_none() && doc.close_dialog && doc.is_dirty());
                assert!(output.viewport_output[&egui::ViewportId::ROOT].commands.iter().any(|cmd| matches!(cmd, egui::ViewportCommand::CancelClose)));
                let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
                let cancel = confirmation_actual_buttons(&tree, false)[2].0;
                let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(cancel, egui::accesskit::Action::Click)]);
                assert!(!doc.close_dialog && doc.is_dirty());
                assert_eq!(fs::read(&path).unwrap_or_default(), original);
            }
            "invalid_args" => {
                assert!(!doc.is_dirty() && doc.last_edit.is_none() && !doc.page_orientation_known);
                assert!(!doc.core_crashed && !doc.ordered_command_completion_uncertain());
            }
            "ordered_completion_timeout" => {
                // Session quarantine is authoritative even though no successful
                // orientation receipt arrived. No definite clean claim.
                assert!(doc.is_dirty() && doc.core_crashed && doc.ordered_command_completion_uncertain());
                assert!(!doc.page_orientation_known && doc.last_edit.is_none());
                assert!(matches!(doc.save(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert!(matches!(doc.restore_recovery_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
                assert_eq!(fs::read(&path).unwrap_or_default(), original);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn actual_orientation_wrong_ordered_operation_quarantines_and_preserves_prior_draft() {
    let dir = TestDir::new("orientation-wrong-operation");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine/tests/fixtures/fake_engine_bridge.py");
    let bridge = dir.path().join("fake_bridge.py");
    let trace = dir.path().join("status-input.log");
    let script = fs::read_to_string(fixture).expect("private synthetic fixture");
    let trace_marker = "    message = json.loads(payload)\n";
    let trace_replacement = format!(
        "{trace_marker}    with open({:?}, 'a', encoding='utf-8') as trace:\n        print(message.get('type',''), message.get('event',''), message.get('command',''), message.get('x',''), message.get('y',''), message.get('text',''), message.get('button',''), message.get('key_code',''), sep='|', file=trace)\n",
        trace.to_string_lossy()
    );
    let marker = "        command = message.get(\"command\")\n";
    let rejected = format!(
        r#"{marker}        if command == ".uno:Orientation":
            send({{"type":"callback","kind":"LOK_CALLBACK_STATE_CHANGED","payload":".uno:Orientation=true"}},kind=2)
            send({{"type":"accepted","operation":"command"}})
            continue
"#
    );
    assert_eq!(script.matches(trace_marker).count(), 1);
    assert_eq!(script.matches(marker).count(), 1);
    let injected = script.replace(trace_marker, &trace_replacement).replace(marker, &rejected);
    // Only a child process writes the later executable inode, and the copy
    // completes before open. No inherited parent writable executable FD.
    let input = dir.path().join("orientation-fixture.input");
    fs::write(&input, injected).expect("nonexecutable fixture input");
    fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).expect("private fixture mode");
    let copied = std::process::Command::new("/bin/cp").args(["-T", "--"]).arg(&input).arg(&bridge).status().expect("fixture copy");
    assert!(copied.success());
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).expect("executable fixture mode");
    fs::remove_file(input).expect("fixture input cleanup");
    let lo = dir.path().join("lo");
    fs::create_dir_all(lo.join("program")).expect("fake program");
    fs::create_dir_all(lo.join("share/fonts")).expect("fake fonts");
    fs::write(lo.join("share/fonts/pho-fonts.conf"), b"<fontconfig/>\n").expect("fake fonts config");
    let config = EngineConfig::new(dir.path().join("state"), bridge, lo.join("program"));
    let original = include_bytes!("../../../sample/p0/hello.odt");
    let prior = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    let path = dir.user_doc("orientation.odt", original);
    let recovery = pho_docs_engine::RecoveryStore::new(&config.state_root, config.recovery_limits);
    let draft = recovery.write_draft(&pho_docs_engine::RecoveryStore::key_for_path(&path), prior, true).expect("valid earlier draft");
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&path).expect("document");
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).expect("window");
    doc.recovery_dialog = false;
    assert!(i18n::set_language("en"));
    assert!(!doc.is_dirty() && doc.last_edit.is_none() && !doc.page_orientation_known && doc.recovery_draft_exists());
    let ctx = dux1a_context();
    let mut time = 0.;
    let before = status_input_trace(&trace);
    orientation_dirty_actual_landscape(&ctx, doc, &menu, &mut time);
    let after = status_input_trace(&trace);
    assert_eq!(
        after[before.len()..].iter().filter(|row| row.starts_with("command|")).map(String::as_str).collect::<Vec<_>>(),
        ["command||.uno:Orientation|||||"],
    );
    let notice = doc.dialog.as_ref().expect("actual wrong-operation notice");
    assert_eq!(notice.title, "Command completion uncertain");
    assert!(notice.body.contains("Unsaved edits may not be recoverable") && notice.body.contains("Saving and automatic recovery are paused"));
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    assert!(tree.nodes.iter().any(|(_, n)| n.label().or(n.value()).is_some_and(|text| text.contains("Command completion uncertain"))));
    assert!(doc.is_dirty() && doc.core_crashed && doc.ordered_command_completion_uncertain() && doc.recovery_draft_exists());
    assert!(!doc.page_orientation_known && doc.last_edit.is_none() && !doc.can_create_snapshot());
    let target = dir.path().join("new.odt");
    let pdf = dir.path().join("new.pdf");
    assert!(matches!(doc.save(), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(matches!(doc.save_as(&target, None), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(matches!(doc.export_pdf(&pdf, None), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(matches!(doc.generate_print_preview(), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(matches!(doc.restore_recovery_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(matches!(doc.discard_draft(), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(!target.exists() && !pdf.exists());
    assert_eq!(fs::read(&path).expect("original source"), original);
    assert_eq!(fs::read(&draft).expect("previous draft"), prior);
}

// Real pinned LOK, actual installed egui pointer events and actual close
// request. The synthetic source remains unchanged until explicit Save.
#[test]
#[ignore = "requires the pinned native LibreOfficeKit bridge"]
fn native_orientation_only_dirty_autosave_and_actual_close_save() {
    let bridge = std::env::var("PHO_LEGACY_CORE").expect("native bridge");
    let program = std::env::var("PHO_LEGACY_LO").expect("native LibreOfficeKit");
    let dir = TestDir::new("native-orientation-only-dirty");
    let real_fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample/p0/hello.docx");
    let original = fs::read(&real_fixture).expect("tracked synthetic DOCX");
    let path = dir.user_doc("orientation.docx", &original);
    let config = EngineConfig::new(dir.path().join("state"), bridge, program);
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&path).expect("actual native document");
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).expect("actual native session");
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    assert!(!doc.is_dirty() && doc.last_edit.is_none());
    orientation_dirty_actual_landscape(&ctx, doc, &menu, &mut time);
    assert!(doc.is_dirty() && doc.last_edit.is_some() && doc.page_orientation_known && !doc.core_crashed);
    assert_eq!(doc.page_orientation, PageOrientation::Landscape);
    assert!(crate::document::window_title(&doc.name, doc.is_dirty()).contains(" *"));
    assert_eq!(fs::read(&path).expect("original source"), original);
    // Exercise actual autosave publication after this one mutation only.
    doc.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
    assert!(doc.autosave_if_due(Instant::now()).expect("orientation-only recovery due"));
    assert!(doc.recovery_draft_exists() && doc.is_dirty());
    assert_eq!(fs::read(&path).expect("autosave must not write original"), original);
    let (output, action) = orientation_dirty_source_close_frame(&ctx, doc, &menu, &mut time, true, vec![]);
    assert!(action.is_none() && doc.close_dialog);
    assert!(output.viewport_output[&egui::ViewportId::ROOT].commands.iter().any(|cmd| matches!(cmd, egui::ViewportCommand::CancelClose)));
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let cancel = confirmation_actual_buttons(&tree, false)[2].0;
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(cancel, egui::accesskit::Action::Click)]);
    assert!(doc.is_dirty() && !doc.close_dialog && doc.recovery_draft_exists());
    assert_eq!(fs::read(&path).expect("Cancel preserves source"), original);
    let (_, action) = orientation_dirty_source_close_frame(&ctx, doc, &menu, &mut time, true, vec![]);
    assert!(action.is_none() && doc.close_dialog);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let save = confirmation_actual_buttons(&tree, false)[0].0;
    let (_, action) = orientation_dirty_source_close_frame(&ctx, doc, &menu, &mut time, false, vec![dux1a_at(save, egui::accesskit::Action::Click)]);
    assert!(matches!(action, Some(DocAction::Close)));
    assert!(!doc.is_dirty() && !doc.close_dialog && !doc.recovery_draft_exists() && !doc.core_crashed);
    assert_ne!(fs::read(&path).expect("actual saved DOCX"), original);
    assert_eq!(fs::read(&real_fixture).expect("tracked fixture"), original);
    // Inspect actual archive XML (no new dependency or fake save). Verify
    // Landscape and every original text run, not an inferred screenshot.
    let check = std::process::Command::new("python3")
        .args(["-I", "-c", r#"
import sys, zipfile, xml.etree.ElementTree as ET
ns = {"w":"http://schemas.openxmlformats.org/wordprocessingml/2006/main"}
a = "{" + ns["w"] + "}"
def root(path):
    with zipfile.ZipFile(path) as z:
        return ET.fromstring(z.read("word/document.xml"))
original, saved = map(root, sys.argv[1:])
texts = lambda r: [n.text for n in r.findall(".//w:t", ns)]
assert len(texts(original)) == 3 and texts(saved) == texts(original)
sizes = saved.findall(".//w:pgSz", ns)
assert len(sizes) == 1
size = sizes[0].attrib
assert size[a+"orient"] == "landscape" and int(size[a+"w"]) > int(size[a+"h"])
print("orientation-only actual persisted page style", size, "all original runs unchanged")
"#])
        .arg(&real_fixture)
        .arg(&path)
        .status()
        .expect("inspect native saved DOCX");
    assert!(check.success());
}
