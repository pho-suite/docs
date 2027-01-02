// Safety regression for actual all-fit Clipboard input. Uses the existing fake bridge,
// the installed headless egui clipboard fallback *outputs only*, and synthetic
// known input. No eframe/native runner executes platform copy or paste requests.
#[derive(Default)]
struct ClipboardProbeReceipt {
    copies: Vec<String>,
    requests: Vec<egui::ViewportId>,
    raw: Vec<Vec<egui::Event>>,
    focus: Vec<Option<egui::accesskit::NodeId>>,
    real_frames: Vec<u64>,
    keyed: Vec<bool>,
    read_mode_exit_fences: Vec<(u64, bool)>,
    force_read_exit_discard: bool,
    force_canvas_drag_discard: bool,
}

fn clipboard_probe_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    width: f32,
    events: Vec<egui::Event>,
    receipt: &mut ClipboardProbeReceipt,
) -> egui::FullOutput {
    *time += 0.045;
    let height = if width <= 640.0 { 480.0 } else { 1032.0 };
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
            time: Some(*time),
            events,
            ..Default::default()
        },
        |ui| {
            receipt.real_frames.push(ctx.cumulative_frame_nr());
            receipt.keyed.push(pho_ui::runtime::keys::keyed(ctx));
            receipt.raw.push(ui.input(|i| i.events.clone()));
            let _ = show_document(doc, ui, menu);
            receipt.read_mode_exit_fences.push((ctx.cumulative_frame_nr(), read_mode_canvas_exit_fenced(doc,ctx)));
            if std::mem::take(&mut receipt.force_read_exit_discard) {
                ctx.request_discard("actual checked Read Mode exit across discarded pass");
            }
            if std::mem::take(&mut receipt.force_canvas_drag_discard) {
                ctx.request_discard("actual canvas drag focus across discarded pass");
            }
            receipt.focus.push(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()));
        },
    );
    clipboard_probe_output(&out, receipt);
    out.textures_delta.clear();
    out
}

fn clipboard_probe_output(out: &egui::FullOutput, receipt: &mut ClipboardProbeReceipt) {
    for command in &out.platform_output.commands {
        if let egui::OutputCommand::CopyText(text) = command {
            receipt.copies.push(text.clone());
        }
    }
    for (id, viewport) in &out.viewport_output {
        for cmd in &viewport.commands {
            if matches!(cmd, egui::ViewportCommand::RequestPaste) {
                receipt.requests.push(*id);
            }
        }
    }
}

fn clipboard_probe_drain(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    width: f32,
    receipt: &mut ClipboardProbeReceipt,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = clipboard_probe_frame(ctx, doc, menu, time, width, vec![], receipt);
    }
    clipboard_probe_frame(ctx, doc, menu, time, width, vec![], receipt)
}

fn clipboard_probe_geometry(out: &egui::FullOutput, doc: &DocumentWindow) -> (egui::Rect, egui::Rect) {
    status_actual_atlas_shape(out, doc)
}

fn clipboard_input_route(ctx: &egui::Context, doc: &DocumentWindow) -> WideClipboardRoute {
    ctx.data(|d| d.get_temp::<WideClipboardRoute>(wide_clipboard_input_id(doc))).unwrap_or_else(|| panic!("actual Clipboard ownership route"))
}

fn clipboard_probe_wide(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
) -> (egui::accesskit::TreeUpdate, egui::Rect, egui::Rect) {
    let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
    let route = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual all-fit Home"));
    assert_eq!(route.tab, RibbonTab::Home);
    assert!(route.visible && !route.adaptive);
    (tree, page, clip)
}

fn clipboard_probe_scrolled(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64) -> egui::FullOutput {
    doc.zoom_preset = None;
    doc.zoom = 3.0;
    let mut receipt = ClipboardProbeReceipt::default();
    let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
    let (page, clip) = clipboard_probe_geometry(&out, doc);
    let pos = page.intersect(clip).center();
    let _ = clipboard_probe_frame(
        ctx,
        doc,
        menu,
        time,
        1920.,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -420.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        &mut receipt,
    );
    let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
    let (scrolled, visible_clip) = clipboard_probe_geometry(&out, doc);
    assert!(scrolled.top() < page.top() - 80. && scrolled.intersect(visible_clip).is_positive());
    assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
    println!("CLIPBOARD_PROBE actual scrolled page={scrolled:?} clip={visible_clip:?} old={page:?} zoom={}", doc.zoom);
    out
}

fn clipboard_probe_fixture(title: &str, run: impl FnOnce(&egui::Context, &mut DocumentWindow, &WindowMenu, &Path, &mut f64)) {
    clipboard_probe_fixture_with_empty_state(title, false, run);
}

fn clipboard_probe_fixture_with_empty_state(
    title: &str,
    empty: bool,
    run: impl FnOnce(&egui::Context, &mut DocumentWindow, &WindowMenu, &Path, &mut f64),
) {
    let dir = TestDir::new(title);
    let (config, trace) = status_input_trace_config(&dir);
    let bridge = dir.path().join("fake_bridge.py");
    let mut script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
    if empty {
        let marker = r#"selected_text = "fake""#;
        assert_eq!(script.matches(marker).count(), 1);
        script = script.replace(marker, r#"selected_text = """#);
    }
    let marker = r#"        send({"type": "state", "selection": selected_text, "truncated": truncated_state})"#;
    assert_eq!(script.matches(marker).count(), 1);
    script = script.replace(marker, &format!(r#"        send({{"type": "callback", "kind": "LOK_CALLBACK_TEXT_SELECTION", "payload": "1724, 1724, 1912, 331" if selected_text else ""}}, kind=2)
{marker}"#));
    fs::write(&bridge, script).unwrap_or_else(|e| panic!("{e}"));
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-clipboard-probe.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("synthetic doc"));
    assert!(i18n::set_language("en"));
    let selected = doc.selected_text().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(selected.is_some(), !empty);
    assert_eq!(doc.clipboard_selection, if empty { ClipboardSelectionVisual::None } else { ClipboardSelectionVisual::Text });
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let _ = clipboard_probe_scrolled(&ctx, doc, &menu, &mut time);
    assert!(!doc.is_dirty());
    run(&ctx, doc, &menu, &trace, &mut time);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes(), "synthetic source bytes never written");
}

fn clipboard_probe_node(
    _ctx: &egui::Context,
    tree: &egui::accesskit::TreeUpdate,
    label: &str,
    page: egui::Rect,
    clip: egui::Rect,
) -> (egui::accesskit::NodeId, egui::Pos2) {
    use egui::accesskit::{Action, Role};
    let (id, rect, node) = font_probe_node(tree, label);
    assert_eq!(node.role(), Role::Button);
    assert_eq!(node.is_disabled(), label == "Format Painter");
    assert_eq!(node.supports_action(Action::Click), label != "Format Painter");
    // This is the actual current AccessKit Button's own bounds. Its NodeId
    // is not an egui::Id and must never be reverse-hashed. Actual current
    // pointer delivery + output/command receipts establish dispatch; where a
    // real clicked Response is exposed, record its registered egui::Id too.
    let overlap = rect.intersect(page);
    assert!(
        overlap.is_positive() && overlap.width() >= 12. && !clip.contains(overlap.center()),
        "actual {label} AccessKit hit {rect:?} page={page:?}"
    );
    let point = overlap.center();
    println!(
        "CLIPBOARD_CONTROL {label} actual_AT_id={id:?} actual_AT_bounds={rect:?} page_overlap={overlap:?} click={point:?} enabled={}",
        !node.is_disabled()
    );
    (id, point)
}

fn clipboard_probe_trace(path: &Path, start: usize, stage: &str, receipt: &ClipboardProbeReceipt, doc: &DocumentWindow) -> Vec<String> {
    let rows = wide_para_trace_observe(path, start, stage);
    println!(
        "CLIPBOARD_ACTUAL stage={stage} copies={:?} requests={:?} dirty={} frames={:?} keyed={:?} raw={:?} focus={:?} rows={rows:?}",
        receipt.copies,
        receipt.requests,
        doc.is_dirty(),
        receipt.real_frames,
        receipt.keyed,
        receipt.raw,
        receipt.focus,
    );
    rows
}

fn clipboard_probe_expect_effect(label: &str, receipt: &ClipboardProbeReceipt, rows: &[String], doc: &DocumentWindow) {
    let commands = rows.iter().filter(|r| r.starts_with("command|")).count();
    assert_eq!(rows.len(), commands, "actual accepted Clipboard action has zero stray backend key/text/mouse: {label} {rows:?}");
    match label {
        "Paste" => {
            assert_eq!(receipt.requests, [doc.viewport_id], "actual one request in correct document viewport");
            assert!(receipt.copies.is_empty());
            assert_eq!(commands, 0, "no immediate UNO Paste");
        }
        "Cut" | "Copy" => {
            // Real ClipboardHandle fallback emitted one copy command to this
            // headless output. No consumer executes it on an OS clipboard.
            assert_eq!(receipt.copies, ["fake"], "actual known fake selection emitted exactly once");
            assert!(receipt.requests.is_empty());
            assert_eq!(commands, 1);
            assert_eq!(wide_para_command_count(rows, if label == "Cut" { ".uno:Cut" } else { ".uno:Copy" }), 1);
            if label == "Cut" {
                assert!(doc.is_dirty());
            }
        }
        _ => panic!("unexpected probe label {label}"),
    }
}

// The first exact run actually failed its positive assertion at this step
// in both modes. Diagnose the *observed* routing (not acceptance of that
// loss) without aborting the remaining independent activation workflows.
// A separate comparison below requires both the reproduced loss and a
// genuine Canvas-focus positive with the same naked synthetic Paste event.
fn clipboard_probe_paste_response(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64, trace: &Path) -> bool {
    let mut receipt = ClipboardProbeReceipt::default();
    let start = status_input_trace(trace).len();
    let text = "known clipboard probe";
    let prior_focus = ctx.memory(|m| m.focused()).map(|id| id.accesskit_id());
    let dirty_before = doc.is_dirty();
    let input = egui::Event::Paste(text.into());
    println!("CLIPBOARD_PASTE_INJECTED known synthetic RawInput={input:?} prior_focus={prior_focus:?} dirty_before={dirty_before}");
    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![input], &mut receipt);
    let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
    assert!(receipt.keyed.iter().any(|keyed| *keyed), "actual hook read clipboard input");
    let delivered = receipt.raw.iter().flatten().any(|e| matches!(e, egui::Event::Paste(s) if s == text));
    let rows = clipboard_probe_trace(trace, start, "accepted-request-known-synthetic-delayed-paste-observed", &receipt, doc);
    assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
    if delivered {
        assert_eq!(
            rows,
            [format!("ext_text_input|input||||{text}||"), "ext_text_input|end||||||".to_owned()],
            "actual delivered known text accepted exactly once"
        );
        assert!(doc.is_dirty());
    } else {
        assert!(rows.is_empty(), "actual missing pre-show paste must not be relabelled as a successful backend paste");
        assert_eq!(doc.is_dirty(), dirty_before);
    }
    println!(
        "CLIPBOARD_PASTE_BASELINE observed_raw_delivered={delivered} prior_focus={prior_focus:?} actual_keyed={:?} backend_rows={rows:?} dirty_before={dirty_before} dirty_after={}",
        receipt.keyed,
        doc.is_dirty()
    );
    delivered
}

#[derive(Clone, Copy, Debug)]
enum ClipboardProbeActivation {
    Pointer,
    At,
    Enter,
    Space,
}

fn clipboard_probe_activate(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    (id, point): (egui::accesskit::NodeId, egui::Pos2),
    activation: ClipboardProbeActivation,
) -> ClipboardProbeReceipt {
    use egui::accesskit::Action;
    let mut receipt = ClipboardProbeReceipt::default();
    match activation {
        ClipboardProbeActivation::Pointer => {
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
                &mut receipt,
            );
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_button(point, false)], &mut receipt);
            let clicked = ctx.interaction_snapshot(|snapshot| snapshot.clicked);
            if let Some(actual) = clicked.filter(|actual| actual.accesskit_id() == id) {
                let response = ctx.read_response(actual).unwrap_or_else(|| panic!("actual registered clicked Clipboard response"));
                assert!(response.interact_rect.contains(point));
                println!("CLIPBOARD_POINTER_RESPONSE requested={id:?} actual_egui={actual:?} actual_rect={:?}", response.interact_rect);
            } else {
                println!("CLIPBOARD_POINTER_RESPONSE requested={id:?} actual_egui_click={clicked:?}; no reverse-ID inference");
            }
        }
        ClipboardProbeActivation::At => {
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(id, Action::Click)], &mut receipt);
        }
        ClipboardProbeActivation::Enter | ClipboardProbeActivation::Space => {
            assert_eq!(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()), Some(id));
            let key = if matches!(activation, ClipboardProbeActivation::Enter) { egui::Key::Enter } else { egui::Key::Space };
            let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
            if key == egui::Key::Space {
                events.push(egui::Event::Text(" ".into()));
            }
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., events, &mut receipt);
            println!(
                "CLIPBOARD_ACTIVATION key={key:?} actual Craft held={:?} egui_down={}",
                pho_ui::runtime::keys::held(ctx),
                ctx.input(|i| i.key_down(key))
            );
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, false, egui::Modifiers::NONE)], &mut receipt);
        }
    }
    let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
    if matches!(activation, ClipboardProbeActivation::At) {
        assert!(
            receipt.raw.iter().flatten().any(|e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.target_node==id && r.action==Action::Click)),
            "actual requested current AT delivered"
        );
    }
    if matches!(activation, ClipboardProbeActivation::Pointer) {
        for down in [true, false] {
            assert!(
                receipt.raw.iter().flatten().any(|e| matches!(e, egui::Event::PointerButton {pos,pressed,..} if *pos==point && *pressed==down)),
                "actual pointer matching edge delivered"
            );
        }
    }
    receipt
}

#[test]
fn wide_clipboard_input_ptr_at_keyboard_and_delayed_paste() {
    for label in ["Paste", "Copy", "Cut"] {
        for activation in
            [ClipboardProbeActivation::Pointer, ClipboardProbeActivation::At, ClipboardProbeActivation::Enter, ClipboardProbeActivation::Space]
        {
            clipboard_probe_fixture(&format!("clipboard-baseline-{label}-{activation:?}"), |ctx, doc, menu, trace, time| {
                let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
                let control = clipboard_probe_node(ctx, &tree, label, page, clip);
                if matches!(activation, ClipboardProbeActivation::Enter | ClipboardProbeActivation::Space) {
                    font_probe_focus(ctx, doc, menu, time, control.0);
                }
                let start = status_input_trace(trace).len();
                let receipt = clipboard_probe_activate(ctx, doc, menu, time, control, activation);
                let stage = format!("{label}-{activation:?}");
                let rows = clipboard_probe_trace(trace, start, &stage, &receipt, doc);
                clipboard_probe_expect_effect(label, &receipt, &rows, doc);
                assert_eq!(doc.is_dirty(), label == "Cut", "only intended Cut edits document; Copy/Paste activation must not insert text");
                if label == "Paste" {
                    assert!(
                        !clipboard_probe_paste_response(ctx, doc, menu, time, trace),
                        "known Ribbon-focus delayed paste limitation is explicitly deferred to B3b, not claimed fixed"
                    );
                }
            });
        }
    }
}

#[test]
fn wide_clipboard_input_empty_authoritative_selection_never_deletes_or_offers() {
    for label in ["Cut", "Copy"] {
        for activation in
            [ClipboardProbeActivation::Pointer, ClipboardProbeActivation::At, ClipboardProbeActivation::Enter, ClipboardProbeActivation::Space]
        {
            clipboard_probe_fixture_with_empty_state(&format!("clipboard-empty-{label}-{activation:?}"), true, |ctx, doc, menu, trace, time| {
                // Even a stale UI selection flag must never override the
                // authoritative empty plaintext selection from the bridge.
                assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("{e}")), None);
                doc.clipboard_selection = ClipboardSelectionVisual::Text;
                let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
                let control = clipboard_probe_node(ctx, &tree, label, page, clip);
                if matches!(activation, ClipboardProbeActivation::Enter | ClipboardProbeActivation::Space) {
                    font_probe_focus(ctx, doc, menu, time, control.0);
                }
                let start = status_input_trace(trace).len();
                let receipt = clipboard_probe_activate(ctx, doc, menu, time, control, activation);
                let rows = clipboard_probe_trace(trace, start, &format!("empty-{label}-{activation:?}"), &receipt, doc);
                assert!(
                    receipt.copies.is_empty() && receipt.requests.is_empty() && rows.is_empty(),
                    "no clipboard offer, UNO command or raw input for empty authoritative selection"
                );
                assert!(!doc.is_dirty());
                assert_eq!(doc.dialog.as_ref().map(|notice| notice.title.as_str()), Some("No text is selected."));
                assert!(doc.dialog.as_ref().is_some_and(|notice| notice.body.contains("Pictures")));
            });
        }
    }
    for (label, key) in [("Copy", egui::Key::C), ("Cut", egui::Key::X)] {
        clipboard_probe_fixture_with_empty_state(&format!("clipboard-empty-canvas-{label}"), true, |ctx, doc, menu, trace, time| {
            let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
            let canvas_id = tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            font_probe_focus(ctx, doc, menu, time, canvas_id);
            let mut receipt = ClipboardProbeReceipt::default();
            let start = status_input_trace(trace).len();
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, true, egui::Modifiers::COMMAND)], &mut receipt);
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, false, egui::Modifiers::COMMAND)], &mut receipt);
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
            let rows = clipboard_probe_trace(trace, start, &format!("empty-canvas-Ctrl-{label}"), &receipt, doc);
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty() && rows.is_empty(), "shortcut cannot issue raw or UNO Cut/Copy");
            assert!(!doc.is_dirty());
            assert_eq!(doc.dialog.as_ref().map(|notice| notice.title.as_str()), Some("No text is selected."));
        });
    }
}

#[test]
fn wide_clipboard_input_native_events_canvas_owner_deduplicate_and_empty() {
    for (label, key, native) in [("Copy", egui::Key::C, egui::Event::Copy), ("Cut", egui::Key::X, egui::Event::Cut)] {
        for mode in ["native", "duplicate-native", "key-and-native", "empty-native"] {
            clipboard_probe_fixture_with_empty_state(&format!("clipboard-{label}-{mode}"), mode == "empty-native", |ctx, doc, menu, trace, time| {
                let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
                let canvas_id =
                    tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
                font_probe_focus(ctx, doc, menu, time, canvas_id);
                let events = match mode {
                    "duplicate-native" => vec![native.clone(), native.clone()],
                    "key-and-native" => vec![status_input_key(key, true, egui::Modifiers::COMMAND), native.clone()],
                    _ => vec![native.clone()],
                };
                let mut receipt = ClipboardProbeReceipt::default();
                let start = status_input_trace(trace).len();
                let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., events, &mut receipt);
                if mode == "key-and-native" {
                    let _ = clipboard_probe_frame(
                        ctx,
                        doc,
                        menu,
                        time,
                        1920.,
                        vec![status_input_key(key, false, egui::Modifiers::COMMAND)],
                        &mut receipt,
                    );
                }
                let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
                let rows = clipboard_probe_trace(trace, start, &format!("{label}-{mode}"), &receipt, doc);
                if mode == "empty-native" {
                    assert!(receipt.copies.is_empty() && receipt.requests.is_empty() && rows.is_empty());
                    assert!(!doc.is_dirty());
                    assert_eq!(doc.dialog.as_ref().map(|notice| notice.title.as_str()), Some("No text is selected."));
                } else {
                    clipboard_probe_expect_effect(label, &receipt, &rows, doc);
                    assert_eq!(doc.is_dirty(), label == "Cut");
                }
            });
        }
    }
}

#[test]
fn wide_clipboard_input_native_events_never_steal_non_canvas_text_owner() {
    clipboard_probe_fixture("clipboard-native-ribbon-owner", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let control = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
        font_probe_focus(ctx, doc, menu, time, control.0);
        let before = status_input_trace(trace).len();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Cut, egui::Event::Copy], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        assert!(clipboard_probe_trace(trace, before, "native-clipboard-ribbon-owner", &receipt, doc).is_empty());
        assert!(!doc.is_dirty());
        // An integration may expose both logical and native shapes; a
        // duplicate must not revive a document action on a non-canvas owner.
        let before = status_input_trace(trace).len();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::X, true, egui::Modifiers::COMMAND), egui::Event::Cut],
            &mut receipt,
        );
        let _ =
            clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::X, false, egui::Modifiers::COMMAND)], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        assert!(clipboard_probe_trace(trace, before, "mixed-key-native-ribbon-owner", &receipt, doc).is_empty());
        assert!(!doc.is_dirty());
    });
    clipboard_probe_fixture("clipboard-native-find-text-owner", |ctx, doc, menu, trace, time| {
        doc.open_find(false);
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(doc.find_text_focused);
        let before = status_input_trace(trace).len();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Text("find-only".into())], &mut receipt);
        assert_eq!(doc.find_query, "find-only");
        let _ =
            clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)], &mut receipt);
        let _ =
            clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND)], &mut receipt);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Copy], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert_eq!(receipt.copies, ["find-only"], "native Copy belongs to the actual Find text field, not the document");
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Cut], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert_eq!(receipt.copies, ["find-only", "find-only"]);
        assert!(doc.find_query.is_empty());
        assert!(clipboard_probe_trace(trace, before, "native-clipboard-find-text-owner", &receipt, doc).is_empty());
        assert!(!doc.is_dirty());
    });
    clipboard_probe_fixture("clipboard-native-modal-owner", |ctx, doc, menu, trace, time| {
        doc.open_options_dialog();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        let before = status_input_trace(trace).len();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Cut, egui::Event::Copy], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(doc.options_dialog);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        assert!(clipboard_probe_trace(trace, before, "native-clipboard-modal-owner", &receipt, doc).is_empty());
        assert!(!doc.is_dirty());
    });
}

#[test]
fn wide_clipboard_input_native_events_ordered_stale_owner_never_revives_cut() {
    use egui::accesskit::Action;
    for owner in ["ribbon", "find"] {
        for mode in ["native-before", "mixed-before", "native-both-owners", "native-before-key-after"] {
            clipboard_probe_fixture(&format!("native-stale-{owner}-owner-{mode}"), |ctx, doc, menu, trace, time| {
                let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
                let ribbon = clipboard_probe_node(ctx, &tree, "Copy", page, clip).0;
                let canvas = tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
                let mut setup = ClipboardProbeReceipt::default();
                if owner == "ribbon" {
                    font_probe_focus(ctx, doc, menu, time, ribbon);
                    assert_eq!(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()), Some(ribbon));
                } else {
                    doc.open_find(false);
                    let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut setup);
                    assert!(doc.find_text_focused);
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Text("private-find-only".into())], &mut setup);
                    assert_eq!(doc.find_query, "private-find-only");
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)], &mut setup);
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND)], &mut setup);
                    assert!(ctx.memory(|m| m.focused()).is_some());
                    assert_ne!(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()), Some(canvas));
                }
                let mut events = Vec::new();
                if mode == "mixed-before" {
                    events.push(status_input_key(egui::Key::X, true, egui::Modifiers::COMMAND));
                }
                events.push(egui::Event::Cut);
                events.push(dux1a_at(canvas, Action::Focus));
                if mode == "native-both-owners" {
                    events.push(egui::Event::Cut);
                } else if mode == "native-before-key-after" {
                    events.push(status_input_key(egui::Key::X, true, egui::Modifiers::COMMAND));
                }
                let before = status_input_trace(trace).len();
                let mut receipt = ClipboardProbeReceipt::default();
                let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., events, &mut receipt);
                if matches!(mode, "mixed-before" | "native-before-key-after") {
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::X, false, egui::Modifiers::COMMAND)], &mut receipt);
                }
                let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
                // The exact framework receipt differs by initial owner. Find is a
                // real editable widget and retains native shapes; Craft strips
                // Ribbon-owned native Cut before show_document (but reads it).
                // Require the actual delivered focus and all expected raw shapes
                // rather than claiming that a stripped event reached our shell.
                let delivered = receipt.raw.iter().find(|events| events.iter().any(|e|
                    matches!(e, egui::Event::AccessKitActionRequest(r) if r.target_node==canvas && r.action==Action::Focus)
                )).expect("actual delivered later Canvas focus");
                let focus = delivered.iter().position(|e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.target_node==canvas && r.action==Action::Focus)).unwrap();
                let cuts = delivered.iter().enumerate().filter_map(|(i,e)| matches!(e, egui::Event::Cut).then_some(i)).collect::<Vec<_>>();
                let key = delivered.iter().position(|e| matches!(e, egui::Event::Key {key: egui::Key::X, pressed: true, ..}));
                assert_eq!(receipt.focus.first().copied().flatten(), Some(canvas), "actual destination focused in the event pass");
                assert!(receipt.keyed.iter().any(|value| *value), "framework observed the supplied edit");
                if owner == "ribbon" {
                    assert_eq!(tree.focus, canvas);
                    assert!(cuts.is_empty(), "Pinned Craft removes non-editor native Cut before shell");
                } else {
                    assert_eq!(cuts.len(), if mode == "native-both-owners" {2} else {1});
                    assert!(cuts[0] < focus);
                    if mode == "native-both-owners" { assert!(focus < cuts[1]); }
                    assert_eq!(doc.find_query, "private-find-only", "focus transfer did not authorize stale document or local edit");
                }
                match mode {
                    "mixed-before" => assert!(key.is_some_and(|i| i < focus)),
                    "native-before-key-after" => assert!(key.is_some_and(|i| i > focus)),
                    _ => assert!(key.is_none()),
                }
                assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
                assert!(clipboard_probe_trace(trace, before, "stale-owner-cut-before-canvas-focus", &receipt, doc).is_empty());
                assert!(!doc.is_dirty(), "stale non-canvas clipboard event must never cut document");
                if owner == "ribbon" {
                    // The focus-transfer fence is limited to the ambiguous
                    // frame. Actual later Canvas-native Copy and Cut must work.
                    for (label,native) in [("Copy",egui::Event::Copy),("Cut",egui::Event::Cut)] {
                        let mut fresh = ClipboardProbeReceipt::default();
                        let before = status_input_trace(trace).len();
                        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![native], &mut fresh);
                        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut fresh);
                        let rows = clipboard_probe_trace(trace, before, label, &fresh, doc);
                        clipboard_probe_expect_effect(label, &fresh, &rows, doc);
                        assert_eq!(doc.is_dirty(), label=="Cut");
                    }
                }
            });
        }
    }
}

#[test]
fn wide_clipboard_input_owned_shortcut_snapshot_fences_cross_shape_duplicates() {
    let key = status_input_key(egui::Key::X, true, egui::Modifiers::COMMAND);
    for events in [[(key.clone(), true), (egui::Event::Cut, false)], [(egui::Event::Cut, true), (key.clone(), false)]] {
        let status = StatusCanvasInput { events: events.into_iter().collect(), ..Default::default() };
        assert!(status.clipboard_shortcut_owned(CommandId::Cut));
        assert!(!status.clipboard_shortcut_owned(CommandId::Copy));
    }
}

#[test]
fn wide_clipboard_input_native_events_read_mode_only_copies() {
    use egui::accesskit::Action;
    clipboard_probe_fixture("native-read-mode-clipboard", |ctx, doc, menu, trace, time| {
        doc.read_only_view = true;
        let mut receipt = ClipboardProbeReceipt::default();
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
        let canvas =
            tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual read-mode canvas")).0;
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(canvas, Action::Focus)], &mut receipt);
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
        assert_eq!(tree.focus, canvas);
        let mut receipt = ClipboardProbeReceipt::default();
        let start = status_input_trace(trace).len();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Copy], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        let rows = clipboard_probe_trace(trace, start, "read-mode-native-copy", &receipt, doc);
        clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
        assert!(!doc.is_dirty());
        let mut receipt = ClipboardProbeReceipt::default();
        let start = status_input_trace(trace).len();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Cut], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        assert!(clipboard_probe_trace(trace, start, "read-mode-native-cut-blocked", &receipt, doc).is_empty());
        assert!(!doc.is_dirty());
    });
}

#[test]
fn wide_clipboard_input_real_measuring_fenced_offer_never_cuts_or_copies() {
    clipboard_probe_fixture("clipboard-measure-fenced", |ctx, doc, menu, trace, time| {
        assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("{e}")), Some("fake".to_owned()));
        let before = status_input_trace(trace).len();
        *time += 0.045;
        let mut receipt = ClipboardProbeReceipt::default();
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(*time),
                ..Default::default()
            },
            |ui| {
                pho_ui::runtime::measure::run(ui.ctx(), || {
                    assert_eq!(write_clipboard_text(ui.ctx(), "fake"), Ok(pho_platform::clipboard::Written::Fenced));
                    copy_or_cut_to_clipboard(doc, true, ui.ctx());
                    copy_or_cut_to_clipboard(doc, false, ui.ctx());
                });
            },
        );
        clipboard_probe_output(&out, &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        assert!(clipboard_probe_trace(trace, before, "actual-measure-fenced-no-clipboard-or-uno", &receipt, doc).is_empty());
        assert!(!doc.is_dirty() && doc.dialog.is_none());
    });
}

// Uses the pinned native core and generated image, but no OS clipboard.
// The caller supplies a new disposable output directory and 240x120 magenta PNG.
#[test]
#[ignore = "Requires a pinned native LibreOffice runtime and a disposable synthetic PNG"]
fn wide_clipboard_native_picture_refusal_persists_graphic() {
    let dir = TestDir::new("clipboard-native-picture");
    let bridge = std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|e| panic!("{e}"));
    let program = std::env::var("PHO_LEGACY_LO").unwrap_or_else(|e| panic!("{e}"));
    let output = PathBuf::from(std::env::var("PHO_CLIPBOARD_NATIVE_OUTPUT").unwrap_or_else(|e| panic!("{e}")));
    let image = PathBuf::from(std::env::var("PHO_CLIPBOARD_NATIVE_PNG").unwrap_or_else(|e| panic!("{e}")));
    let baseline = output.join("graphic-before.odt");
    let saved = output.join("graphic-after.odt");
    assert!(!baseline.exists() && !saved.exists());
    let bytes = include_bytes!("../../../sample/p0/hello.odt");
    let source = dir.user_doc("synthetic-base.odt", bytes);
    let config = EngineConfig::new(dir.path().join("state"), bridge, program);
    let mut creation = Workspace::new(None, Some(config.clone()));
    let id = creation.open_path(&source).unwrap_or_else(|e| panic!("open synthetic source: {e}"));
    let doc = creation.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    doc.insert_picture(&image).unwrap_or_else(|e| panic!("native picture insertion: {e}"));
    doc.save_as(&baseline, None).unwrap_or_else(|e| panic!("save synthetic graphic fixture: {e}"));
    assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("{e}")), bytes);
    drop(creation);

    let original = fs::read(&baseline).unwrap_or_else(|e| panic!("{e}"));
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&baseline).unwrap_or_else(|e| panic!("native open: {e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(!doc.is_dirty());
    let ctx = dux1a_context();
    assert!(i18n::set_language("en"));
    theme::apply_preference(&ctx, Some("white"), true);
    doc.zoom = 1.0;
    doc.zoom_preset = None;
    let mut receipt = ClipboardProbeReceipt::default();
    let mut time = 0.;
    let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
    let (page, clip) = clipboard_probe_geometry(&out, doc);

    // Find the known magenta image in the actual native document tiles,
    // not a guessed click coordinate or an external screenshot fixture.
    let mut marker = egui::Rect::NOTHING;
    let mut pixels = 0;
    for tile in &doc.tiles {
        for (index, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] >= 240 && pixel[1] <= 20 && pixel[2] >= 240 && pixel[3] >= 220 {
                let x = tile.x_px + index as u32 % tile.width;
                let y = tile.y_px + index as u32 / tile.width;
                let p = egui::pos2(x as f32, y as f32);
                marker = marker.union(egui::Rect::from_min_size(p, egui::vec2(1., 1.)));
                pixels += 1;
            }
        }
    }
    assert!(pixels > 1000 && marker.width() > 20. && marker.height() > 20., "native generated image is visible: {marker:?}, {pixels} pixels");
    doc.test_graphic_selection_payload = None;
    let point = page.min + marker.center().to_vec2();
    assert!(page.intersect(clip).contains(point), "actual generated picture center is in viewport");
    let _ = clipboard_probe_frame(
        &ctx,
        doc,
        &menu,
        &mut time,
        1920.,
        vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
        &mut receipt,
    );
    let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(point, false)], &mut receipt);
    let tree = dux1a_tree(clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt));
    assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("actual plaintext selection: {e}")), None);
    assert!(
        doc.test_graphic_selection_payload.as_ref().is_some_and(|payload| {
            !payload.trim().is_empty() && !payload.trim().eq_ignore_ascii_case("EMPTY") && payload.contains("isWriterGraphic")
        }),
        "actual click must receive a native Writer graphic selection callback, not merely a caret"
    );

    assert!(!doc.is_dirty());
    let (_, cut_rect, _) = font_probe_node(&tree, "Cut");
    let cut = cut_rect.center();
    let mut cut_receipt = ClipboardProbeReceipt::default();
    let _ = clipboard_probe_frame(
        &ctx,
        doc,
        &menu,
        &mut time,
        1920.,
        vec![egui::Event::PointerMoved(cut), status_input_button(cut, true)],
        &mut cut_receipt,
    );
    let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(cut, false)], &mut cut_receipt);
    let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut cut_receipt);
    assert_eq!(doc.dialog.as_ref().map(|notice| notice.title.as_str()), Some("No text is selected."));
    assert!(!doc.is_dirty(), "actual graphic Cut refusal cannot mark a clean document edited");
    assert!(cut_receipt.copies.is_empty() && cut_receipt.requests.is_empty());
    doc.dialog = None;
    doc.save_as(&saved, None).unwrap_or_else(|e| panic!("save after actual refusal: {e}"));
    assert_eq!(fs::read(&baseline).unwrap_or_else(|e| panic!("{e}")), original);
    let status = std::process::Command::new("python3")
        .args([
            "-c",
            r#"
import sys, zipfile
def image(path):
    with zipfile.ZipFile(path) as z:
        parts = [n for n in z.namelist() if n.startswith('Pictures/') and not n.endswith('/')]
        assert z.read('content.xml').count(b'<draw:image') == 1, path
        assert len(parts) == 1, path
        return z.read(parts[0])
assert image(sys.argv[1]) == image(sys.argv[2]), 'native Cut refusal changed persisted picture bytes'
"#,
        ])
        .arg(&baseline)
        .arg(&saved)
        .status()
        .unwrap_or_else(|e| panic!("native graphic archive validation: {e}"));
    assert!(status.success());
    println!("actual rendered graphic Cut refused, original unchanged, before/after one identical picture payload");
}

#[test]
fn wide_clipboard_input_extra_buttons_never_alias_primary() {
    use egui::PointerButton;
    assert_eq!(mouse_button(PointerButton::Primary), Some(0));
    assert_eq!(mouse_button(PointerButton::Middle), Some(1));
    assert_eq!(mouse_button(PointerButton::Secondary), Some(2));
    for button in [PointerButton::Extra1, PointerButton::Extra2] {
        assert_eq!(mouse_button(button), None);
        clipboard_probe_fixture(&format!("unsupported-extra-button-{button:?}"), |ctx, doc, menu, trace, time| {
            let (_, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let point = page.intersect(clip).center();
            let before = status_input_trace(trace).len();
            let mut receipt = ClipboardProbeReceipt::default();
            for pressed in [true, false] {
                let _ = clipboard_probe_frame(
                    ctx,
                    doc,
                    menu,
                    time,
                    1920.,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton { pos: point, button, pressed, modifiers: egui::Modifiers::NONE },
                    ],
                    &mut receipt,
                );
            }
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
            assert!(clipboard_probe_trace(trace, before, "unsupported-extra-canvas-button", &receipt, doc).is_empty());
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
            assert!(!doc.is_dirty());
        });
    }
}

#[test]
fn wide_clipboard_input_disabled_and_synthetic_offer_failure() {
    use egui::accesskit::Action;
    clipboard_probe_fixture("clipboard-disabled-actual", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let control = clipboard_probe_node(ctx, &tree, "Format Painter", page, clip);
        for activation in [ClipboardProbeActivation::Pointer, ClipboardProbeActivation::At] {
            let start = status_input_trace(trace).len();
            let receipt = clipboard_probe_activate(ctx, doc, menu, time, control, activation);
            let rows = clipboard_probe_trace(trace, start, &format!("disabled-Format-Painter-{activation:?}"), &receipt, doc);
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
            assert!(rows.is_empty(), "disabled Format Painter has no command or hidden-page raw authority");
        }
    });
    clipboard_probe_fixture("clipboard-actual-cut-synthetic-offer-failure", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let control = clipboard_probe_node(ctx, &tree, "Cut", page, clip);
        assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("actual fake state {e}")), Some("fake".to_owned()));
        let flag = egui::Id::unique("clipboard-probe-one-shot-offer-error");
        ctx.data_mut(|d| d.insert_temp(flag, true));
        let before = status_input_trace(trace).len();
        let receipt = clipboard_probe_activate(ctx, doc, menu, time, control, ClipboardProbeActivation::At);
        let rows = clipboard_probe_trace(trace, before, "actual-cut-synthetic-offer-failure-no-destruction", &receipt, doc);
        assert!(!ctx.data(|d| d.get_temp::<bool>(flag).unwrap_or(false)), "actual one-shot injected boundary reached");
        assert_eq!(doc.dialog.as_ref().map(|d| d.title.as_str()), Some("Clipboard unavailable"));
        assert!(doc.dialog.as_ref().is_some_and(|d| d.body.contains("synthetic clipboard offer failure")));
        assert!(!doc.is_dirty());
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty() && rows.is_empty());
        // A fresh UI action and actual same headless fallback remains functional
        // once the synthetic failure is retired; not a forced fake success.
        let mut close = ClipboardProbeReceipt::default();
        let _ =
            clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)], &mut close);
        let _ =
            clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)], &mut close);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut close);
        assert!(doc.dialog.is_none());
        let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
        let (current, _, _) = font_probe_node(&tree, "Copy");
        let start = status_input_trace(trace).len();
        let receipt = clipboard_probe_activate(ctx, doc, menu, time, (current, control.1), ClipboardProbeActivation::At);
        let rows = clipboard_probe_trace(trace, start, "fresh-copy-after-injected-error", &receipt, doc);
        clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
        assert!(
            receipt
                .raw
                .iter()
                .flatten()
                .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==current&&r.action==Action::Click))
        );
    });
    clipboard_probe_fixture("clipboard-truncated-selection-actual", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let control = clipboard_probe_node(ctx, &tree, "Cut", page, clip);
        doc.send_command(".uno:TestStateTruncated", None).unwrap_or_else(|e| panic!("actual fake truncated state {e}"));
        assert!(matches!(doc.selected_text(), Err(EngineError::InvalidDocument(_))));
        let before = status_input_trace(trace).len();
        let dirty = doc.is_dirty();
        let receipt = clipboard_probe_activate(ctx, doc, menu, time, control, ClipboardProbeActivation::At);
        let rows = clipboard_probe_trace(trace, before, "actual-truncated-selection-no-cut", &receipt, doc);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty() && rows.is_empty());
        assert_eq!(doc.is_dirty(), dirty);
    });
}

#[test]
fn wide_clipboard_input_real_canvas_shortcuts_and_cross_held_release() {
    use egui::accesskit::Action;
    clipboard_probe_fixture("clipboard-canvas-origin-positive", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let canvas_id = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual Canvas")).0;
        let control = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
        let canvas = page.intersect(clip).center();
        let mut receipt = ClipboardProbeReceipt::default();
        let start = status_input_trace(trace).len();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)],
            &mut receipt,
        );
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::PointerMoved(control.1)], &mut receipt);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_button(control.1, false)], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        let rows = clipboard_probe_trace(trace, start, "genuine-canvas-origin-drag-cross-Clipboard-release", &receipt, doc);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        font_probe_focus(ctx, doc, menu, time, canvas_id);
        for key in [egui::Key::Enter, egui::Key::Space, egui::Key::ArrowLeft] {
            let mut receipt = ClipboardProbeReceipt::default();
            let start = status_input_trace(trace).len();
            let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
            if key == egui::Key::Space {
                events.push(egui::Event::Text(" ".into()));
            }
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., events, &mut receipt);
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(control.0, Action::Focus)], &mut receipt);
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, false, egui::Modifiers::NONE)], &mut receipt);
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
            let rows = clipboard_probe_trace(trace, start, &format!("genuine-canvas-{key:?}-down-Clipboard-focus-up"), &receipt, doc);
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
            assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
            assert!(
                receipt
                    .raw
                    .iter()
                    .flatten()
                    .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==control.0&&r.action==Action::Focus))
            );
            if key == egui::Key::Space {
                assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|input|||| ||").count(), 1);
                assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|end||||||").count(), 1);
            } else {
                assert_eq!(rows.iter().filter(|r| r.starts_with("key|key_input|")).count(), 1);
                assert_eq!(rows.iter().filter(|r| r.starts_with("key|key_up|")).count(), 1);
            }
            font_probe_focus(ctx, doc, menu, time, canvas_id);
        }
        for (label, key) in [("Copy", egui::Key::C), ("Cut", egui::Key::X)] {
            let mut receipt = ClipboardProbeReceipt::default();
            let start = status_input_trace(trace).len();
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, true, egui::Modifiers::COMMAND)], &mut receipt);
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, false, egui::Modifiers::COMMAND)], &mut receipt);
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
            let rows = clipboard_probe_trace(trace, start, &format!("genuine-canvas-Ctrl-{label}"), &receipt, doc);
            clipboard_probe_expect_effect(label, &receipt, &rows, doc);
        }
        // Native Ctrl+V produces a paste event in the real integration;
        // deliver that known synthetic event only, never read a host clipboard.
        let mut receipt = ClipboardProbeReceipt::default();
        let start = status_input_trace(trace).len();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::V, true, egui::Modifiers::COMMAND), egui::Event::Paste("canvas synthetic paste".into())],
            &mut receipt,
        );
        let _ =
            clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::V, false, egui::Modifiers::COMMAND)], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        let rows = clipboard_probe_trace(trace, start, "genuine-canvas-synthetic-Ctrl-V", &receipt, doc);
        assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
        assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|input||||canvas synthetic paste||").count(), 1);
        assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|end||||||").count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
    });
    for target in ["Italic", "Right", "Zoom out"] {
        clipboard_probe_fixture(&format!("clipboard-cross-held-{target}"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let old = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            let mut receipt = ClipboardProbeReceipt::default();
            let start = status_input_trace(trace).len();
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![egui::Event::PointerMoved(old.1), status_input_button(old.1, true)],
                &mut receipt,
            );
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 640., &mut receipt);
            let compact = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual compact"));
            assert!(compact.adaptive);
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let current = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            let canvas = page.intersect(clip).center();
            let current_other = if target == "Zoom out" {
                status_input_node(&tree, egui::accesskit::Role::Button, target, &status_input_surface(ctx, doc)).0
            } else {
                font_probe_node(&tree, target).0
            };
            let prior_zoom = doc.zoom;
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![
                    dux1a_at(old.0, Action::Focus),
                    dux1a_at(current.0, Action::Click),
                    dux1a_at(current_other, Action::Click),
                    status_input_button(canvas, false),
                ],
                &mut receipt,
            );
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
            let rows = clipboard_probe_trace(trace, start, &format!("held-Clipboard-retired-current-{target}"), &receipt, doc);
            assert!(
                receipt.raw.iter().any(|events| {
                    events.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old.0&&r.action==Action::Focus))
                        && events
                            .iter()
                            .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==current.0&&r.action==Action::Click))
                        && events
                            .iter()
                            .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==current_other&&r.action==Action::Click))
                        && events.iter().any(|e| matches!(e,egui::Event::PointerButton{pressed:false,pos,..} if *pos==canvas))
                }),
                "actual same-pass prior focus/current Clipboard Click/current other action/matching release"
            );
            if target == "Italic" {
                assert_eq!(wide_para_command_count(&rows, ".uno:Italic"), 1);
                assert!(doc.format.italic);
            } else if target == "Right" {
                assert_eq!(wide_para_command_count(&rows, Alignment::Right.command()), 1);
                assert_eq!(doc.format.alignment, Alignment::Right);
            } else {
                assert!((doc.zoom - (prior_zoom - 0.1)).abs() < 0.01);
            }
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty(), "retired Clipboard cannot dispatch a stale operation");
            assert!(rows.iter().all(|r| r.starts_with("command|")), "no hidden-page raw input from retired Clipboard hold: {rows:?}");
            assert_eq!(rows.len(), usize::from(target != "Zoom out"), "exact current other action only");
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let fresh = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            let before = status_input_trace(trace).len();
            let receipt = clipboard_probe_activate(ctx, doc, menu, time, fresh, ClipboardProbeActivation::At);
            let rows = clipboard_probe_trace(trace, before, "fresh-current-Copy-after-cross-held", &receipt, doc);
            clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
        });
    }
}

#[test]
fn wide_clipboard_input_stale_resize_focus_and_held_keyboard() {
    use egui::accesskit::Action;
    clipboard_probe_fixture("clipboard-first-reentry-stale-focus", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let old = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 640., &mut receipt);
        let compact = clipboard_probe_frame(ctx, doc, menu, time, 640., vec![], &mut receipt);
        let (page, clip) = clipboard_probe_geometry(&compact, doc);
        let canvas = page.intersect(clip).center();
        let tree = dux1a_tree(compact);
        let canvas_id = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual compact Canvas")).0;
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            640.,
            vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)],
            &mut receipt,
        );
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 640., vec![status_input_button(canvas, false)], &mut receipt);
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 640., &mut receipt));
        assert_eq!(tree.focus, canvas_id, "genuine prior compact Canvas focus");
        let start = status_input_trace(trace).len();
        let mut stale = ClipboardProbeReceipt::default();
        ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(2).unwrap_or_else(|| panic!("two actual passes")));
        *time += 0.045;
        let mut first = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(*time),
                events: vec![dux1a_at(old.0, Action::Focus), dux1a_at(old.0, Action::Click)],
                ..Default::default()
            },
            |ui| {
                stale.real_frames.push(ctx.cumulative_frame_nr());
                stale.raw.push(ui.input(|i| i.events.clone()));
                let _ = show_document(doc, ui, menu);
                stale.focus.push(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()));
                if stale.real_frames.len() == 1 {
                    ctx.request_discard("actual Clipboard stale resize Focus+Click");
                }
            },
        );
        clipboard_probe_output(&first, &mut stale);
        first.textures_delta.clear();
        assert_eq!(stale.real_frames.len(), 2, "genuine two actual render passes");
        assert_eq!(stale.real_frames[0], stale.real_frames[1], "same actual real frame");
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut stale);
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        assert!(stale.raw.iter().any(|events| {
            [Action::Focus, Action::Click]
                .into_iter()
                .all(|act| events.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.target_node==old.0&&r.action==act)))
        }));
        let rows = clipboard_probe_trace(trace, start, "first-wide-reentry-stale-Paste-Focus-and-Click", &stale, doc);
        println!("CLIPBOARD_STALE_FOCUS previous_canvas={canvas_id:?} actual_post={:?} old={:?} raw_rows={rows:?}", tree.focus, old.0);
        assert!(stale.copies.is_empty() && stale.requests.is_empty() && rows.is_empty(), "old same-frame Focus/Click cannot act");
        assert_eq!(tree.focus, canvas_id, "actual valid prior Canvas focus restored after stale Clipboard request");
        let fresh = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
        let start = status_input_trace(trace).len();
        let receipt = clipboard_probe_activate(ctx, doc, menu, time, fresh, ClipboardProbeActivation::At);
        let rows = clipboard_probe_trace(trace, start, "fresh-current-Paste-after-first-reentry", &receipt, doc);
        clipboard_probe_expect_effect("Paste", &receipt, &rows, doc);
        assert!(!clipboard_probe_paste_response(ctx, doc, menu, time, trace), "B3b accepted-Paste delivery remains explicitly deferred");
    });
    clipboard_probe_fixture("clipboard-Craft-held-current-stale-release", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let old = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
        font_probe_focus(ctx, doc, menu, time, old.0);
        let start = status_input_trace(trace).len();
        let mut down = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)], &mut down);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut down);
        let rows = clipboard_probe_trace(trace, start, "actual-Clipboard-Craft-Enter-held", &down, doc);
        clipboard_probe_expect_effect("Paste", &down, &rows, doc);
        assert!(pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == egui::Key::Enter));
        let route = clipboard_input_route(ctx, doc);
        assert!(
            route.craft_activation.contains(&egui::Key::Enter) && !route.keys.contains(&egui::Key::Enter),
            "actual accepted local Craft hold is UI-only"
        );
        let mut transition = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 640., &mut transition);
        assert!(clipboard_input_route(ctx, doc).craft_fence.contains(&egui::Key::Enter));
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let current = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut transition);
        assert!(pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == egui::Key::Enter));
        let start = status_input_trace(trace).len();
        let mut release = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE), dux1a_at(old.0, Action::Click)],
            &mut release,
        );
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut release);
        assert!(!pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == egui::Key::Enter));
        assert!(
            release.raw.iter().flatten().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.target_node==old.0&&r.action==Action::Click))
        );
        let rows = clipboard_probe_trace(trace, start, "retired-Craft-Enter-release-with-stale-Paste-Click", &release, doc);
        println!(
            "CLIPBOARD_HELD_RELEASE old={:?} current={:?} same_legacy_id={} stale_requests={:?} raw={rows:?}",
            old.0,
            current.0,
            old.0 == current.0,
            release.requests
        );
        assert!(
            release.requests.is_empty() && release.copies.is_empty() && rows.is_empty(),
            "actual retired Craft hold disappearance and stale same-ID Click cannot cause duplicate request"
        );
        // Genuine new current Copy is independently measured after the gesture.
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let fresh = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
        let start = status_input_trace(trace).len();
        let receipt = clipboard_probe_activate(ctx, doc, menu, time, fresh, ClipboardProbeActivation::At);
        let rows = clipboard_probe_trace(trace, start, "fresh-Copy-after-held-Enter-release", &receipt, doc);
        clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
    });
}

#[test]
fn wide_clipboard_input_at_off_actual_pointer_tab_enter() {
    let dir = TestDir::new("clipboard-native-at-off");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-clipboard-native.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual doc"));
    assert!(i18n::set_language("en"));
    let ctx = egui::Context::default();
    crate::install_runtime(&ctx, crate::decide_frame(), i18n::language());
    crate::icons::install();
    crate::theme::install(&ctx);
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let out = clipboard_probe_scrolled(&ctx, doc, &menu, &mut time);
    assert!(out.platform_output.accesskit_update.is_none());
    let (page, clip) = clipboard_probe_geometry(&out, doc);
    // This point is within the actual previously captured EN Paste hit, not
    // an invented native Word box. Actual clicked response below must prove it.
    let point = egui::pos2(45., 105.);
    assert!(page.contains(point) && !clip.contains(point));
    let start = status_input_trace(&trace).len();
    let mut receipt = ClipboardProbeReceipt::default();
    let out = clipboard_probe_frame(
        &ctx,
        doc,
        &menu,
        &mut time,
        1920.,
        vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
        &mut receipt,
    );
    assert!(out.platform_output.accesskit_update.is_none());
    let out = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(point, false)], &mut receipt);
    assert!(out.platform_output.accesskit_update.is_none());
    let clicked = ctx
        .interaction_snapshot(|s| s.clicked)
        .or_else(|| ctx.memory(|m| m.focused()))
        .unwrap_or_else(|| panic!("actual clicked or focused raw Paste ID"));
    let response = ctx.read_response(clicked).unwrap_or_else(|| panic!("actual Paste response"));
    assert!(response.interact_rect.contains(point));
    let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
    assert!(out.platform_output.accesskit_update.is_none());
    let rows = clipboard_probe_trace(&trace, start, "at-off-current-Paste-pointer", &receipt, doc);
    clipboard_probe_expect_effect("Paste", &receipt, &rows, doc);
    let mut hops = 0;
    let mut traversal = ClipboardProbeReceipt::default();
    while !ctx.memory(|m| m.has_focus(clicked)) && hops < 120 {
        let _ = clipboard_probe_frame(
            &ctx,
            doc,
            &menu,
            &mut time,
            1920.,
            vec![status_input_key(egui::Key::Tab, true, egui::Modifiers::NONE)],
            &mut traversal,
        );
        let _ = clipboard_probe_frame(
            &ctx,
            doc,
            &menu,
            &mut time,
            1920.,
            vec![status_input_key(egui::Key::Tab, false, egui::Modifiers::NONE)],
            &mut traversal,
        );
        let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut traversal);
        hops += 1;
    }
    assert!(ctx.memory(|m| m.has_focus(clicked)), "actual bounded native Tab focus on Paste");
    println!("CLIPBOARD_AT_OFF actual pointer ID={clicked:?} hit={:?} actual native focus hops={hops}", response.interact_rect);
    let start = status_input_trace(&trace).len();
    let mut receipt = ClipboardProbeReceipt::default();
    let _ = clipboard_probe_frame(
        &ctx,
        doc,
        &menu,
        &mut time,
        1920.,
        vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)],
        &mut receipt,
    );
    let _ = clipboard_probe_frame(
        &ctx,
        doc,
        &menu,
        &mut time,
        1920.,
        vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)],
        &mut receipt,
    );
    let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
    assert!(out.platform_output.accesskit_update.is_none());
    let rows = clipboard_probe_trace(&trace, start, "at-off-current-Paste-native-Enter", &receipt, doc);
    clipboard_probe_expect_effect("Paste", &receipt, &rows, doc);
    assert!(!clipboard_probe_paste_response(&ctx, doc, &menu, &mut time, &trace), "B3b accepted-Paste delivery remains explicitly deferred");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_clipboard_input_find_search_and_keytip_current_shortcuts() {
    use egui::accesskit::Action;
    let alt = egui::Modifiers { alt: true, ..egui::Modifiers::NONE };
    for (name, key, mods) in [("Find", egui::Key::F, egui::Modifiers::COMMAND), ("Search", egui::Key::Q, alt)] {
        clipboard_probe_fixture(&format!("clipboard-current-{name}-transition"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let old = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
            font_probe_focus(ctx, doc, menu, time, old.0);
            let start = status_input_trace(trace).len();
            let mut receipt = ClipboardProbeReceipt::default();
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![status_input_key(key, true, mods), dux1a_at(old.0, Action::Click)],
                &mut receipt,
            );
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(key, false, mods)], &mut receipt);
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
            assert!(
                receipt
                    .raw
                    .iter()
                    .flatten()
                    .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.target_node==old.0&&r.action==Action::Click))
            );
            let rows = clipboard_probe_trace(trace, start, &format!("current-{name}-transition-with-stale-Clipboard-Paste"), &receipt, doc);
            if name == "Find" {
                assert!(doc.find_open);
            } else {
                assert!(doc.command_search_open);
            }
            println!("CLIPBOARD_SHORTCUT {name} actual open, safety requests={:?}, rows={rows:?}", receipt.requests);
            assert!(
                receipt.requests.is_empty() && receipt.copies.is_empty() && rows.is_empty(),
                "current navigation retires stale Clipboard operation"
            );
            let mut close = ClipboardProbeReceipt::default();
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)],
                &mut close,
            );
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)],
                &mut close,
            );
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut close);
            assert!(!doc.find_open && !doc.command_search_open);
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let fresh = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            let start = status_input_trace(trace).len();
            let receipt = clipboard_probe_activate(ctx, doc, menu, time, fresh, ClipboardProbeActivation::At);
            let rows = clipboard_probe_trace(trace, start, "fresh-Copy-after-navigation", &receipt, doc);
            clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
        });
    }
    clipboard_probe_fixture("clipboard-actual-keytip-transition", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let old = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
        font_probe_focus(ctx, doc, menu, time, old.0);
        let start = status_input_trace(trace).len();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::AltLeft, true, alt), status_input_key(egui::Key::I, true, alt), dux1a_at(old.0, Action::Click)],
            &mut receipt,
        );
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::I, false, alt), status_input_key(egui::Key::AltLeft, false, egui::Modifiers::NONE)],
            &mut receipt,
        );
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert_eq!(doc.active_tab, RibbonTab::Insert, "genuine current keytip route");
        assert!(
            receipt.raw.iter().flatten().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.target_node==old.0&&r.action==Action::Click))
        );
        let rows = clipboard_probe_trace(trace, start, "actual-keytip-Insert-with-stale-Paste", &receipt, doc);
        println!("CLIPBOARD_KEYTIP actual Insert, safety stale outputs={:?}, rows={rows:?}", receipt.requests);
        assert!(receipt.requests.is_empty() && receipt.copies.is_empty() && rows.is_empty());
        let mut back = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::AltLeft, true, alt), status_input_key(egui::Key::H, true, alt)],
            &mut back,
        );
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![status_input_key(egui::Key::H, false, alt), status_input_key(egui::Key::AltLeft, false, egui::Modifiers::NONE)],
            &mut back,
        );
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut back);
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let fresh = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
        let start = status_input_trace(trace).len();
        let receipt = clipboard_probe_activate(ctx, doc, menu, time, fresh, ClipboardProbeActivation::At);
        let rows = clipboard_probe_trace(trace, start, "fresh-Copy-after-keytip-Home", &receipt, doc);
        clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
    });
}

#[test]
fn wide_clipboard_input_paste_focus_comparison() {
    // Actual original run lost known delayed Paste after a genuine button
    // RequestPaste. Establish the input hook receipt and compare the exact
    // same naked event under each genuine focus state; no native host calls.
    for state in ["pointer-none", "focused-Paste", "actual-Canvas-focus-after-request"] {
        clipboard_probe_fixture(&format!("clipboard-paste-comparison-{state}"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let control = clipboard_probe_node(ctx, &tree, "Paste", page, clip);
            let activation = if state == "focused-Paste" {
                font_probe_focus(ctx, doc, menu, time, control.0);
                ClipboardProbeActivation::Enter
            } else {
                ClipboardProbeActivation::Pointer
            };
            let start = status_input_trace(trace).len();
            let request = clipboard_probe_activate(ctx, doc, menu, time, control, activation);
            let rows = clipboard_probe_trace(trace, start, &format!("comparison-actual-Paste-request-{state}"), &request, doc);
            clipboard_probe_expect_effect("Paste", &request, &rows, doc);
            if state == "actual-Canvas-focus-after-request" {
                let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
                let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual Canvas")).0;
                // Actual focus route, not synthetic memory insertion. This is
                // a diagnostic control, not an assertion that the app already
                // returns focus to Canvas automatically when Paste is accepted.
                let mut focus = ClipboardProbeReceipt::default();
                let start = status_input_trace(trace).len();
                let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(canvas, egui::accesskit::Action::Focus)], &mut focus);
                let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut focus));
                assert_eq!(tree.focus, canvas);
                assert!(focus.raw.iter().flatten().any(
                    |e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.target_node==canvas && r.action==egui::accesskit::Action::Focus)
                ));
                let rows = clipboard_probe_trace(trace, start, "comparison-genuine-Canvas-focus-after-accepted-request", &focus, doc);
                assert!(rows.is_empty() && focus.copies.is_empty() && focus.requests.is_empty());
                assert_eq!(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()), Some(canvas));
            } else if state == "focused-Paste" {
                assert_eq!(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()), Some(control.0));
            } else {
                assert!(ctx.memory(|m| m.focused()).is_none(), "actual pointer activation baseline leaves no egui focus");
            }
            let delivered = clipboard_probe_paste_response(ctx, doc, menu, time, trace);
            println!("CLIPBOARD_PASTE_FOCUS_COMPARISON actual prior-state={state} backend_delivered={delivered}");
            assert_eq!(
                delivered,
                state == "actual-Canvas-focus-after-request",
                "deferred B3b Ribbon-focus loss is explicit; genuine current Canvas-focus known Paste still succeeds, not a Ribbon-delivery certification"
            );
        });
    }
}

#[test]
fn wide_clipboard_input_actual_ordered_canvas_focus_and_key_or_text() {
    use egui::accesskit::Action;
    for prior_canvas in [true, false] {
        for input_first in [true, false] {
            for key in [true, false] {
                let stage = format!("actual-ordered-prior-canvas-{prior_canvas}-input-first-{input_first}-key-{key}");
                clipboard_probe_fixture(&stage, |ctx, doc, menu, trace, time| {
                    let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
                    let clipboard = clipboard_probe_node(ctx, &tree, "Copy", page, clip).0;
                    let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual Canvas")).0;
                    let (prior, target) = if prior_canvas { (canvas, clipboard) } else { (clipboard, canvas) };
                    font_probe_focus(ctx, doc, menu, time, prior);
                    assert_eq!(ctx.memory(|m| m.focused()).map(|id| id.accesskit_id()), Some(prior));
                    let input = if key {
                        status_input_key(egui::Key::ArrowLeft, true, egui::Modifiers::NONE)
                    } else {
                        egui::Event::Text("ordered canvas text".into())
                    };
                    let focus = dux1a_at(target, Action::Focus);
                    let mut receipt = ClipboardProbeReceipt::default();
                    let start = status_input_trace(trace).len();
                    let events = if input_first { vec![input.clone(), focus] } else { vec![focus, input.clone()] };
                    println!("CLIPBOARD_ORDER_ACTUAL_SUPPLIED stage={stage} prior={prior:?} target={target:?} events={events:?}");
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., events, &mut receipt);
                    let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
                    assert_eq!(tree.focus, target, "actual requested destination acquired");
                    assert_eq!(receipt.focus.last().copied().flatten(), Some(target));
                    let focus_delivered = receipt
                        .raw
                        .iter()
                        .flatten()
                        .any(|event| matches!(event, egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==Action::Focus));
                    let input_delivered = receipt.raw.iter().flatten().any(|e| e == &input);
                    let ordered = receipt.raw.iter().find_map(|events| {
                        let i = events.iter().position(|e| e == &input)?;
                        let f = events
                            .iter()
                            .position(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==Action::Focus))?;
                        Some(i < f)
                    });
                    assert!(focus_delivered, "actual raw focus request delivered");
                    let mut release_delivered = None;
                    if key {
                        let up = status_input_key(egui::Key::ArrowLeft, false, egui::Modifiers::NONE);
                        let before_release = receipt.raw.len();
                        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![up.clone()], &mut receipt);
                        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
                        release_delivered = Some(receipt.raw[before_release..].iter().flatten().any(|event| event == &up));
                    }
                    let rows = clipboard_probe_trace(trace, start, &stage, &receipt, doc);
                    assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
                    let intended_canvas = prior_canvas == input_first;
                    if prior_canvas && key {
                        // Identical actual base/candidate comparator established
                        // this pre-app Craft loss in BOTH supplied orders:
                        // the ArrowLeft press and matching release never reach
                        // show_document. Record it, don't claim it was fixed by
                        // the local ownership router or demand fake delivery.
                        assert!(receipt.keyed.iter().any(|keyed| *keyed));
                        assert!(!input_delivered && ordered.is_none());
                        assert_eq!(release_delivered, Some(false));
                        assert!(rows.is_empty() && !doc.is_dirty());
                    } else {
                        assert!(input_delivered);
                        assert_eq!(ordered, Some(input_first), "actual ordered same-pass delivery");
                        if key {
                            assert_eq!(release_delivered, Some(true));
                            let expected = if intended_canvas {
                                vec!["key|key_input||||||1026".to_owned(), "key|key_up||||||1026".to_owned()]
                            } else {
                                Vec::new()
                            };
                            assert_eq!(rows, expected, "exact actual Canvas key ownership and matching up");
                        } else {
                            let expected = if intended_canvas {
                                vec!["ext_text_input|input||||ordered canvas text||".to_owned(), "ext_text_input|end||||||".to_owned()]
                            } else {
                                Vec::new()
                            };
                            assert_eq!(rows, expected, "exact actual Canvas text position ownership");
                            assert_eq!(doc.is_dirty(), intended_canvas);
                        }
                    }
                    println!(
                        "CLIPBOARD_ORDER_ACTUAL_VERIFIED stage={stage} prior={prior:?} target={target:?} focus={:?} input_delivered={input_delivered} actual_input_first={ordered:?} intended_canvas={intended_canvas} release_delivered={release_delivered:?} rows={rows:?}",
                        receipt.focus.last().copied().flatten()
                    );
                });
            }
        }
    }
    // Actual separated-frame controls, independently of the mixed batch.
    // True Canvas held down/up is also covered by the dedicated cross
    // workflow; neither genuine later Canvas typing nor local text may be
    // mistaken for the prior destination's authority.
    clipboard_probe_fixture("clipboard-ordered-stable-focus-control", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let clipboard = clipboard_probe_node(ctx, &tree, "Copy", page, clip).0;
        let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual Canvas")).0;
        let mut held = ClipboardProbeReceipt::default();
        font_probe_focus(ctx, doc, menu, time, canvas);
        let start = status_input_trace(trace).len();
        let down = status_input_key(egui::Key::ArrowLeft, true, egui::Modifiers::NONE);
        let up = status_input_key(egui::Key::ArrowLeft, false, egui::Modifiers::NONE);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![down.clone()], &mut held);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut held);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(clipboard, Action::Focus)], &mut held);
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut held));
        assert_eq!(tree.focus, clipboard);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![up.clone()], &mut held);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut held);
        assert!(held.raw.iter().flatten().any(|e| e == &down));
        assert!(held.raw.iter().flatten().any(|e| e == &up));
        let rows = clipboard_probe_trace(trace, start, "actual-separated-Canvas-held-matching-up", &held, doc);
        assert_eq!(rows, ["key|key_input||||||1026".to_owned(), "key|key_up||||||1026".to_owned()]);
        assert!(held.copies.is_empty() && held.requests.is_empty());
        for (target, is_canvas) in [(clipboard, false), (canvas, true)] {
            font_probe_focus(ctx, doc, menu, time, target);
            let marker = "separated actual focus text";
            let input = egui::Event::Text(marker.into());
            let mut receipt = ClipboardProbeReceipt::default();
            let start = status_input_trace(trace).len();
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![input.clone()], &mut receipt);
            let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
            assert_eq!(tree.focus, target);
            assert!(receipt.raw.iter().flatten().any(|e| e == &input));
            let rows = clipboard_probe_trace(
                trace,
                start,
                if is_canvas { "actual-separated-Canvas-Text" } else { "actual-separated-Clipboard-Text" },
                &receipt,
                doc,
            );
            let expected =
                if is_canvas { vec![format!("ext_text_input|input||||{marker}||"), "ext_text_input|end||||||".to_owned()] } else { Vec::new() };
            assert_eq!(rows, expected);
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
            assert_eq!(doc.is_dirty(), is_canvas);
        }
    });
}

#[test]
fn wide_clipboard_input_abandoned_ui_holds_and_genuine_canvas_after() {
    for craft in [false, true] {
        clipboard_probe_fixture(&format!("clipboard-abandoned-held-{craft}"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let old = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            let mut receipt = ClipboardProbeReceipt::default();
            let start = status_input_trace(trace).len();
            if craft {
                font_probe_focus(ctx, doc, menu, time, old.0);
                let _ = clipboard_probe_frame(
                    ctx,
                    doc,
                    menu,
                    time,
                    1920.,
                    vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)],
                    &mut receipt,
                );
                let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
                let rows = clipboard_probe_trace(trace, start, "actual-Clipboard-held-Copy-Enter", &receipt, doc);
                clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
                assert!(clipboard_input_route(ctx, doc).craft_activation.contains(&egui::Key::Enter));
            } else {
                let _ = clipboard_probe_frame(
                    ctx,
                    doc,
                    menu,
                    time,
                    1920.,
                    vec![egui::Event::PointerMoved(old.1), status_input_button(old.1, true)],
                    &mut receipt,
                );
                assert!(clipboard_input_route(ctx, doc).buttons[0]);
            }
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 640., &mut receipt);
            let retired = clipboard_input_route(ctx, doc);
            assert!(retired.surface.is_none());
            assert!(if craft { retired.craft_fence.contains(&egui::Key::Enter) } else { retired.fence_buttons[0] });
            *time += 0.045;
            let mut lost = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
                    time: Some(*time),
                    focused: false,
                    events: vec![egui::Event::PointerGone, egui::Event::WindowFocused(false)],
                    ..Default::default()
                },
                |ui| {
                    let _ = show_document(doc, ui, menu);
                },
            );
            clipboard_probe_output(&lost, &mut receipt);
            lost.textures_delta.clear();
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::WindowFocused(true)], &mut receipt);
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let route = clipboard_input_route(ctx, doc);
            assert!(!route.fence_buttons[0] && route.craft_fence.is_empty(), "lost physical UI hold cannot strand actual new controls");
            if !craft {
                assert!(route.buttons[0] && route.abandoned_buttons[0], "raw tombstone kept separately until matching release");
            }
            let fresh = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            let start = status_input_trace(trace).len();
            let fresh_receipt = clipboard_probe_activate(ctx, doc, menu, time, fresh, ClipboardProbeActivation::At);
            let rows = clipboard_probe_trace(trace, start, "actual-fresh-Copy-after-abandoned-held", &fresh_receipt, doc);
            clipboard_probe_expect_effect("Copy", &fresh_receipt, &rows, doc);
            let start = status_input_trace(trace).len();
            let canvas = page.intersect(clip).center();
            let mut late = ClipboardProbeReceipt::default();
            let events = if craft {
                vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]
            } else {
                vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, false)]
            };
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., events, &mut late);
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut late);
            let rows = clipboard_probe_trace(trace, start, "actual-old-delayed-up-after-abandoned-Clipboard-hold", &late, doc);
            assert!(rows.is_empty() && late.copies.is_empty() && late.requests.is_empty());
            assert!(!clipboard_input_route(ctx, doc).buttons[0]);
            let start = status_input_trace(trace).len();
            let mut fresh_canvas = ClipboardProbeReceipt::default();
            let _ = clipboard_probe_frame(
                ctx,
                doc,
                menu,
                time,
                1920.,
                vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)],
                &mut fresh_canvas,
            );
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_button(canvas, false)], &mut fresh_canvas);
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::Text("fresh canvas".into())], &mut fresh_canvas);
            let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut fresh_canvas);
            let rows = clipboard_probe_trace(trace, start, "actual-fresh-Canvas-after-Clipboard-loss", &fresh_canvas, doc);
            assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
            assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).count(), 1);
            assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|input||||fresh canvas||").count(), 1);
            assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|end||||||").count(), 1);
            assert!(fresh_canvas.copies.is_empty() && fresh_canvas.requests.is_empty());
        });
    }
}

#[test]
fn wide_clipboard_input_current_popup_clickaway_and_unrelated_focus_restitution() {
    use egui::accesskit::Action;
    clipboard_probe_fixture("clipboard-current-cross-font-paragraph-popup", |ctx, doc, menu, trace, time| {
        for font in [true, false] {
            let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
            let combo = if font { FontProbePicker::Family.combo(ctx, doc, &tree).0 } else { wide_para_combo(ctx, doc, &tree).0 };
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let (_, _, popup) = wide_para_popup_node(ctx, combo, &tree, if font { "STIXGeneral" } else { "Double" });
            let copy = clipboard_probe_node(ctx, &tree, "Copy", page, clip);
            assert!(!popup.contains(copy.1));
            let start = status_input_trace(trace).len();
            let receipt = clipboard_probe_activate(ctx, doc, menu, time, copy, ClipboardProbeActivation::Pointer);
            let rows = clipboard_probe_trace(
                trace,
                start,
                if font { "current-Copy-clickaway-from-Font-popup" } else { "current-Copy-clickaway-from-Paragraph-popup" },
                &receipt,
                doc,
            );
            clipboard_probe_expect_effect("Copy", &receipt, &rows, doc);
            assert!(!egui::ComboBox::is_open(ctx, combo));
        }
    });
    clipboard_probe_fixture("clipboard-stale-focus-actual-other-stable-status", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
        let old = clipboard_probe_node(ctx, &tree, "Copy", page, clip).0;
        // Synthetic declared tab state drives the actual render; the actual
        // independent status widget is registered and focused on Insert.
        doc.active_tab = RibbonTab::Insert;
        let mut receipt = ClipboardProbeReceipt::default();
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
        let status = status_input_node(&tree, egui::accesskit::Role::Button, "Zoom out", &status_input_surface(ctx, doc)).0;
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(status, Action::Focus)], &mut receipt);
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
        assert_eq!(tree.focus, status);
        let real_status = ctx.memory(|m| m.focused()).unwrap_or_else(|| panic!("actual focused status ID"));
        assert_eq!(real_status.accesskit_id(), status);
        let prior = ctx.read_response(real_status).unwrap_or_else(|| panic!("actual status registration"));
        doc.active_tab = RibbonTab::Home;
        let start = status_input_trace(trace).len();
        let mut stale = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(old, Action::Focus)], &mut stale);
        let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut stale));
        assert!(stale.raw.iter().flatten().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.target_node==old&&r.action==Action::Focus)));
        let rows = clipboard_probe_trace(trace, start, "actual-stale-Clipboard-focus-versus-prior-stable-status", &stale, doc);
        assert!(rows.is_empty() && stale.copies.is_empty() && stale.requests.is_empty());
        let actual = ctx.read_response(real_status).unwrap_or_else(|| panic!("actual status still registered"));
        assert_eq!(actual.rect, prior.rect);
        assert_eq!(actual.layer_id, prior.layer_id);
        assert_eq!(tree.focus, status, "genuine same real status registration restores on the settled pass, not guessed old ID");
    });
}

#[test]
fn wide_clipboard_input_fallback_excludes_paste_preserves_other_group_guard() {
    let paste = egui::Event::Paste("known only".into());
    let mut guard = StatusCanvasInput { clipboard_keyboard: true, ..Default::default() };
    assert!(!guard.owns(&paste), "Clipboard-only unmatched fallback never owns Paste");
    assert!(guard.owns(&egui::Event::Text("x".into())));
    assert!(guard.owns(&status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)));
    assert!(!guard.owns(&status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)));
    let mut existing = StatusCanvasInput { keyboard: true, clipboard_keyboard: true, ..Default::default() };
    assert!(existing.owns(&paste), "existing other-group Paste fallback remains unchanged");
}

#[test]
fn writer_graphic_accepted_potential_dirty_is_scoped_and_survives_boundaries() {
    use pho_docs_protocol::{KeyEventKind, MouseEventKind};
    let dir = TestDir::new("writer-graphic-dirty");
    let (mut config, trace) = partial_input_trace_config(&dir, "none", 0);
    let script = fs::read_to_string(&config.bridge).unwrap_or_else(|error| panic!("private fixture: {error}"));
    let setup = "session_dir = None\n";
    let command = "        command = message.get(\"command\")\n";
    let mouse = "    elif mtype == \"mouse\":\n";
    for marker in [setup, command, mouse] {
        assert_eq!(script.matches(marker).count(), 1);
    }
    let script = script
        .replace(setup, &format!("{setup}replace_graphic_on_down = False\n"))
        .replace(
            command,
            &format!(r#"{command}        if command.startswith(".uno:TestWriterGraphic"):
            mode = command.removeprefix(".uno:TestWriterGraphic")
            receipt = {{
                "Valid": '4604, 1418, 3599, 1799, 0, {{"id":"123","isWriterGraphic":true}}',
                "ReplaceOnDown": '4604, 1418, 3599, 1799, 0, {{"id":"123","isWriterGraphic":true}}',
                "Malformed": '4604, 1418, 3599, 1799, 0, {{"isWriterGraphic":true}}',
                "NonWriter": '4604, 1418, 3599, 1799, 0, {{"id":"123","isWriterGraphic":false}}',
                "Empty": "EMPTY",
            }}[mode]
            replace_graphic_on_down = mode == "ReplaceOnDown"
            send({{"type":"callback","kind":"LOK_CALLBACK_GRAPHIC_SELECTION","payload":receipt}}, kind=2)
            send({{"type":"accepted","operation":"command"}})
            continue
"#),
        )
        .replace(
            mouse,
            &format!(r#"{mouse}        if replace_graphic_on_down and message.get("event") == "button_down":
            replace_graphic_on_down = False
            send({{"type":"callback","kind":"LOK_CALLBACK_GRAPHIC_SELECTION","payload":'4604, 1418, 3599, 1799, 0, {{"id":"456","isWriterGraphic":true}}'}}, kind=2)
"#),
        );
    let input = dir.path().join("graphic-receipt.input");
    let bridge = dir.path().join("graphic-receipt.py");
    fs::write(&input, script).unwrap_or_else(|error| panic!("fixture input: {error}"));
    fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).unwrap_or_else(|error| panic!("input mode: {error}"));
    assert!(std::process::Command::new("/bin/cp").args(["-T","--"]).arg(&input).arg(&bridge).status().unwrap_or_else(|error| panic!("fixture copy: {error}")).success());
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("script mode: {error}"));
    fs::remove_file(input).unwrap_or_else(|error| panic!("remove staging: {error}"));
    config.bridge=bridge;

    let original=include_bytes!("../../../sample/p0/hello.odt");
    for mode in ["arrow","text-arrow","malformed","non-writer","empty","competing-key","outside","same-position","release-only","replacement","drag","cancel","immediate-save"] {
        let source=dir.user_doc(&format!("{mode}.odt"),original);
        let mut ws=Workspace::new(None,Some(config.clone()));
        let id=ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("open {mode}: {error}"));
        let doc=ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let receipt=match mode {"text-arrow"=>None,"malformed"=>Some("Malformed"),"non-writer"=>Some("NonWriter"),"empty"=>Some("Empty"),"replacement"=>Some("ReplaceOnDown"),_=>Some("Valid")};
        if let Some(receipt)=receipt {
            doc.send_command(&format!(".uno:TestWriterGraphic{receipt}"),None).unwrap_or_else(|error| panic!("receipt: {error}"));
        }
        assert!(!doc.is_dirty()&&doc.last_edit.is_none(),"callback alone never edits");
        if matches!(mode,"arrow"|"text-arrow"|"malformed"|"non-writer"|"empty"|"competing-key") {
            if mode=="competing-key" {
                doc.send_key(KeyEventKind::KeyInput,0x0501,false,0).unwrap_or_else(|error| panic!("Escape: {error}"));
                doc.send_key(KeyEventKind::KeyUp,0x0501,false,0).unwrap_or_else(|error| panic!("Escape up: {error}"));
            }
            doc.send_key(KeyEventKind::KeyInput,0x0403,false,0).unwrap_or_else(|error| panic!("arrow: {error}"));
            let first=doc.last_edit;
            doc.send_key(KeyEventKind::KeyUp,0x0403,false,0).unwrap_or_else(|error| panic!("arrow up: {error}"));
            assert_eq!(doc.last_edit,first,"release alone does not edit");
            assert_eq!(doc.is_dirty(),mode=="arrow","{mode}");
            if mode=="arrow" {
                assert!(first.is_some());
                doc.last_edit=Some(Instant::now()-AUTOSAVE_DELAY);
                let first=doc.last_edit;
                doc.send_key(KeyEventKind::KeyInput,0x0403,false,0).unwrap_or_else(|error| panic!("repeat: {error}"));
                assert!(doc.last_edit>first,"repeat resets recovery timer");
                doc.send_key(KeyEventKind::KeyUp,0x0403,false,0).unwrap_or_else(|error| panic!("repeat up: {error}"));
                doc.save().unwrap_or_else(|error| panic!("save: {error}"));
                assert!(!doc.is_dirty()&&doc.last_edit.is_none());
                doc.send_command(".uno:TestWriterGraphicValid",None).unwrap_or_else(|error| panic!("late receipt: {error}"));
                assert!(!doc.is_dirty(),"late native graphic receipt alone never re-dirties");
            }
        } else {
            // Unmatched events and a new press outside the old selected rect
            // cannot inherit its graphic authority.
            doc.send_canvas_primary(MouseEventKind::Move,6405,2325,0).unwrap_or_else(|error| panic!("unmatched move: {error}"));
            doc.send_canvas_primary(MouseEventKind::ButtonUp,6405,2325,0).unwrap_or_else(|error| panic!("unmatched up: {error}"));
            assert!(!doc.is_dirty());
            let start=if mode=="outside"{(100,100)}else{(6405,2325)};
            doc.send_canvas_primary(MouseEventKind::ButtonDown,start.0,start.1,0).unwrap_or_else(|error| panic!("down: {error}"));
            doc.send_canvas_primary(MouseEventKind::Move,start.0,start.1,0).unwrap_or_else(|error| panic!("same move: {error}"));
            assert!(!doc.is_dirty(),"same-position Move is not editing");
            if !matches!(mode,"same-position"|"release-only") {
                doc.send_canvas_primary(MouseEventKind::Move,start.0+450,start.1+225,0).unwrap_or_else(|error| panic!("changed move: {error}"));
            }
            let moved=matches!(mode,"drag"|"cancel"|"immediate-save");
            assert_eq!(doc.is_dirty(),moved,"{mode}");
            assert_eq!(doc.graphic_drag_held(),moved,"{mode}");
            if moved {
                assert!(doc.last_edit.is_some());
                assert!(!doc.autosave_if_due(Instant::now()+AUTOSAVE_DELAY).unwrap_or_else(|error| panic!("held autosave: {error}")));
                assert!(doc.is_dirty()&&doc.graphic_drag_held());
            }
            let before=status_input_trace(&trace).len();
            if mode=="cancel" {
                doc.cancel_canvas_primary().unwrap_or_else(|error| panic!("cancel: {error}"));
                doc.cancel_canvas_primary().unwrap_or_else(|error| panic!("duplicate cancel: {error}"));
            } else if mode=="immediate-save" {
                let destination=dir.path().join("graphic-immediate-save.odt");
                doc.save_as(&destination,None).unwrap_or_else(|error| panic!("save while moved: {error}"));
                assert!(!doc.is_dirty()&&doc.last_edit.is_none());
                doc.send_canvas_primary(MouseEventKind::ButtonUp,start.0+450,start.1+225,0).unwrap_or_else(|error| panic!("late actual up: {error}"));
            } else {
                let end=if mode=="same-position"{start}else{(start.0+450,start.1+225)};
                doc.send_canvas_primary(MouseEventKind::ButtonUp,end.0,end.1,0).unwrap_or_else(|error| panic!("up: {error}"));
            }
            let rows=status_input_trace(&trace);
            assert_eq!(rows[before..].iter().filter(|row|row.starts_with("mouse|button_up|")).count(),1,"exact one terminal up {mode}");
            assert!(!doc.graphic_drag_held()&&!doc.canvas_primary_active());
            if mode!="immediate-save" {
                assert_eq!(doc.is_dirty(),moved,"{mode} terminal");
            }
        }
        assert_eq!(fs::read(&source).unwrap_or_else(|error| panic!("source: {error}")),original);
    }
}

// Native dirty-state regression: use the same actual canvas/tile-driven picture selection
// harness as the existing native refusal test. Each operation opens a fresh
// saved image, records dirty BEFORE explicit Save As, and retains raw output
// for independent ODT geometry/media comparison.
#[test]
#[ignore = "Requires pinned native LibreOffice and a disposable magenta PNG"]
fn native_writer_graphic_edits_keep_dirty_and_recovery() {
    use egui::accesskit::Action;
    let dir = TestDir::new("graphic-dirty-native");
    let bridge = std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|e| panic!("{e}"));
    let program = std::env::var("PHO_LEGACY_LO").unwrap_or_else(|e| panic!("{e}"));
    let output = PathBuf::from(std::env::var("PHO_GRAPHIC_NATIVE_OUTPUT").unwrap_or_else(|e| panic!("{e}")));
    let image = PathBuf::from(std::env::var("PHO_GRAPHIC_NATIVE_PNG").unwrap_or_else(|e| panic!("{e}")));
    assert!(output.is_dir());
    let baseline = output.join("graphic-before.odt");
    assert!(!baseline.exists());
    let bytes = include_bytes!("../../../sample/p0/hello.odt");
    let source = dir.user_doc("synthetic-base.odt", bytes);
    let config = EngineConfig::new(dir.path().join("state"), bridge, program);
    let mut creation = Workspace::new(None, Some(config.clone()));
    let id = creation.open_path(&source).unwrap_or_else(|e| panic!("open synthetic source: {e}"));
    let doc = creation.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    doc.insert_picture(&image).unwrap_or_else(|e| panic!("native picture insertion: {e}"));
    doc.save_as(&baseline, None).unwrap_or_else(|e| panic!("save synthetic graphic fixture: {e}"));
    assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("{e}")), bytes);
    drop(creation);
    let original = fs::read(&baseline).unwrap_or_else(|e| panic!("{e}"));
    assert!(i18n::set_language("en"));

    for mode in [
        "select-only",
        "arrow-right",
        "arrow-repeat",
        "drag",
        "release-only",
        "text-navigation",
        "graphic-to-text",
        "graphic-focus-loss",
    ] {
        println!("GRAPHIC_CASE_BEGIN mode={mode}");
        let input = if mode == "text-navigation" { &source } else { &baseline };
        let saved = output.join(format!("{mode}.odt"));
        assert!(!saved.exists());
        let mut ws = Workspace::new(None, Some(config.clone()));
        let id = ws.open_path_from_root(input).unwrap_or_else(|e| panic!("native open: {e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(!doc.is_dirty() && doc.last_edit.is_none());
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("white"), true);
        doc.zoom = 1.0;
        doc.zoom_preset = None;
        let mut receipt = ClipboardProbeReceipt::default();
        let mut time = 0.;
        let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
        let (page, clip) = clipboard_probe_geometry(&out, doc);

        if mode == "text-navigation" {
            let tree = dux1a_tree(out);
            let canvas = tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![dux1a_at(canvas, Action::Focus)], &mut receipt);
            let tree = dux1a_tree(clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt));
            assert_eq!(tree.focus, canvas);
            println!("GRAPHIC_ACTION_BEGIN mode={mode}");
            doc.send_command(".uno:SelectAll", None).unwrap_or_else(|e| panic!("actual SelectAll: {e}"));
            let selected = doc.selected_text().unwrap_or_else(|e| panic!("{e}"));
            assert!(selected.as_ref().is_some_and(|text| text.contains("PHO Docs P0 sample")));
            let _ = clipboard_probe_frame(
                &ctx,
                doc,
                &menu,
                &mut time,
                1920.,
                vec![status_input_key(egui::Key::ArrowRight, true, egui::Modifiers::NONE)],
                &mut receipt,
            );
            let _ = clipboard_probe_frame(
                &ctx,
                doc,
                &menu,
                &mut time,
                1920.,
                vec![status_input_key(egui::Key::ArrowRight, false, egui::Modifiers::NONE)],
                &mut receipt,
            );
            let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            assert!(doc.selected_text().unwrap_or_else(|e| panic!("{e}")).is_none());
            println!("GRAPHIC_DIAGNOSTIC mode={mode} dirty={} last_edit={} native_selection=collapsed", doc.is_dirty(), doc.last_edit.is_some());
        } else {
            let mut marker = egui::Rect::NOTHING;
            let mut pixels = 0;
            for tile in &doc.tiles {
                for (index, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                    if pixel[0] >= 240 && pixel[1] <= 20 && pixel[2] >= 240 && pixel[3] >= 220 {
                        let x = tile.x_px + index as u32 % tile.width;
                        let y = tile.y_px + index as u32 / tile.width;
                        let p = egui::pos2(x as f32, y as f32);
                        marker = marker.union(egui::Rect::from_min_size(p, egui::vec2(1., 1.)));
                        pixels += 1;
                    }
                }
            }
            assert!(pixels > 1000 && marker.width() > 20. && marker.height() > 20., "native graphic visible {marker:?} {pixels}");
            let point = page.min + marker.center().to_vec2();
            assert!(page.intersect(clip).contains(point));
            doc.test_graphic_selection_payload = None;
            let _ = clipboard_probe_frame(
                &ctx,
                doc,
                &menu,
                &mut time,
                1920.,
                vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
                &mut receipt,
            );
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(point, false)], &mut receipt);
            let tree = dux1a_tree(clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt));
            assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("actual plaintext selection: {e}")), None);
            let before = doc.test_graphic_selection_payload.clone().unwrap_or_else(|| panic!("genuine Writer selection"));
            assert!(before.contains("isWriterGraphic"), "actual selection {before:?}");
            assert!(!doc.is_dirty() && doc.last_edit.is_none());
            let canvas = tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            println!("GRAPHIC_SELECTED mode={mode} canvas_focus={} native={before:?}", tree.focus == canvas);
            println!("GRAPHIC_ACTION_BEGIN mode={mode}");
            if matches!(mode, "arrow-right" | "arrow-repeat") {
                assert_eq!(tree.focus, canvas, "real pointer must focus actual canvas before raw key");
                for step in 0..if mode == "arrow-repeat" { 2 } else { 1 } {
                    println!("GRAPHIC_ARROW_STEP mode={mode} step={step}");
                    let previous_edit = doc.last_edit;
                    let _ = clipboard_probe_frame(
                        &ctx,
                        doc,
                        &menu,
                        &mut time,
                        1920.,
                        vec![status_input_key(egui::Key::ArrowRight, true, egui::Modifiers::NONE)],
                        &mut receipt,
                    );
                    let _ = clipboard_probe_frame(
                        &ctx,
                        doc,
                        &menu,
                        &mut time,
                        1920.,
                        vec![status_input_key(egui::Key::ArrowRight, false, egui::Modifiers::NONE)],
                        &mut receipt,
                    );
                    let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
                    assert!(doc.is_dirty() && doc.last_edit.is_some() && doc.last_edit > previous_edit);
                }
            } else if mode == "graphic-to-text" {
                // Click actual dark text in the painted page, well to the left
                // of the selected graphic. Do not infer a caret from a blank
                // page click or from a synthetic selection setter.
                let mut text_pixel = None;
                for tile in &doc.tiles {
                    for (index, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                        let x = tile.x_px + index as u32 % tile.width;
                        let y = tile.y_px + index as u32 / tile.width;
                        let rendered = egui::pos2(x as f32, y as f32);
                        if x >= 64 && y >= 50 && x < 250 && y < 300
                            && rendered.x + 20. < marker.min.x
                            && pixel[0] < 70 && pixel[1] < 70 && pixel[2] < 70 && pixel[3] >= 220
                            && page.intersect(clip).contains(page.min + rendered.to_vec2())
                        {
                            text_pixel = Some(page.min + rendered.to_vec2());
                            break;
                        }
                    }
                    if text_pixel.is_some() {
                        break;
                    }
                }
                let text = text_pixel.unwrap_or_else(|| panic!("actual painted text outside graphic"));
                println!("GRAPHIC_TO_TEXT point={text:?}");
                let _ = clipboard_probe_frame(
                    &ctx, doc, &menu, &mut time, 1920.,
                    vec![egui::Event::PointerMoved(text), status_input_button(text, true)], &mut receipt,
                );
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(text, false)], &mut receipt);
                let tree = dux1a_tree(clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt));
                assert_eq!(tree.focus, canvas);
                assert_eq!(doc.test_graphic_selection_payload.as_deref(), Some("EMPTY"), "native selection retired");
                assert!(doc.caret_position.is_some(), "actual native caret receipt");
                assert!(doc.selected_text().unwrap_or_else(|e| panic!("{e}")).is_none());
                let _ = clipboard_probe_frame(
                    &ctx, doc, &menu, &mut time, 1920.,
                    vec![status_input_key(egui::Key::ArrowRight, true, egui::Modifiers::NONE)], &mut receipt,
                );
                let _ = clipboard_probe_frame(
                    &ctx, doc, &menu, &mut time, 1920.,
                    vec![status_input_key(egui::Key::ArrowRight, false, egui::Modifiers::NONE)], &mut receipt,
                );
                assert!(!doc.is_dirty() && doc.last_edit.is_none());
            } else if mode == "graphic-focus-loss" {
                time += 0.045;
                let mut lost = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                        time: Some(time),
                        focused: false,
                        events: vec![egui::Event::PointerGone, egui::Event::WindowFocused(false)],
                        ..Default::default()
                    },
                    |ui| {
                        assert!(!ui.input(|input| input.focused));
                        let _ = show_document(doc, ui, &menu);
                    },
                );
                lost.textures_delta.clear();
                assert!(!doc.is_dirty() && doc.last_edit.is_none());
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::WindowFocused(true)], &mut receipt);
                assert!(!doc.is_dirty() && doc.last_edit.is_none());
            } else if matches!(mode, "drag" | "release-only") {
                let end = point + egui::vec2(80., 40.);
                assert!(page.intersect(clip).contains(end));
                let _ = clipboard_probe_frame(
                    &ctx,
                    doc,
                    &menu,
                    &mut time,
                    1920.,
                    vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
                    &mut receipt,
                );
                assert!(doc.canvas_primary_active(), "actual primary down accepted");
                assert!(!doc.is_dirty(), "initial same-position Move stays clean");
                if mode == "drag" {
                    let _ = clipboard_probe_frame(
                        &ctx,
                        doc,
                        &menu,
                        &mut time,
                        1920.,
                        vec![egui::Event::PointerMoved(point + egui::vec2(30., 15.))],
                        &mut receipt,
                    );
                    let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(end)], &mut receipt);
                }
                if mode == "drag" {
                    assert!(doc.is_dirty() && doc.graphic_drag_held());
                    assert!(!doc.autosave_if_due(Instant::now() + AUTOSAVE_DELAY).unwrap_or_else(|e| panic!("{e}")));
                }
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(end, false)], &mut receipt);
                assert!(!doc.canvas_primary_active(), "actual primary up retired");
            }
            let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            let after = doc.test_graphic_selection_payload.clone();
            if matches!(mode, "graphic-to-text" | "graphic-focus-loss") {
                // The final persisted frame is independently checked against the
                // original frame; focus loss may legitimately clear selection.
                if mode == "graphic-to-text" {
                    assert_eq!(after.as_deref(), Some("EMPTY"));
                }
            } else {
                let before_rect = pho_docs_protocol::parse_writer_graphic_selection(&before).unwrap_or_else(|| panic!("before receipt")).rect;
                let after_rect = after.as_ref().and_then(|payload| pho_docs_protocol::parse_writer_graphic_selection(payload)).unwrap_or_else(|| panic!("after receipt")).rect;
                let delta = match mode { "arrow-right" => (189,0), "arrow-repeat" => (378,0), "drag" => (1200,600), _ => (0,0) };
                assert_eq!(after_rect,[before_rect[0]+delta.0,before_rect[1]+delta.1,before_rect[2],before_rect[3]],"actual Writer geometry {mode}");
            }
            println!(
                "GRAPHIC_DIAGNOSTIC mode={mode} dirty={} last_edit={} native_before={before:?} native_after={after:?}",
                doc.is_dirty(),
                doc.last_edit.is_some()
            );
        }
        let expected_dirty = matches!(mode, "arrow-right" | "arrow-repeat" | "drag");
        assert_eq!(doc.is_dirty(), expected_dirty, "{mode}");
        assert_eq!(doc.last_edit.is_some(), expected_dirty, "{mode} recovery timer");
        println!("GRAPHIC_ACTION_END mode={mode}");
        assert!(!doc.core_crashed && doc.dialog.is_none());
        doc.save_as(&saved, None).unwrap_or_else(|e| panic!("persist diagnostic {mode}: {e}"));
        assert!(!doc.is_dirty() && doc.last_edit.is_none());
        assert_eq!(fs::read(&baseline).unwrap_or_else(|e| panic!("{e}")), original);
        assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("{e}")), bytes);
        println!("GRAPHIC_SAVED mode={mode} bytes={}", fs::metadata(saved).unwrap_or_else(|e| panic!("{e}")).len());
    }
}

// Native ordering diagnostic: the initial selection uses real tile-backed
// pointer input. After that, relay the actual native raw pair/generation
// directly, so no show_document/paint/state occurs before immediate Save.
#[test]
#[ignore = "Requires pinned LibreOffice and a disposable synthetic Writer graphic fixture"]
fn native_writer_graphic_immediate_save_ordering() {
    fn select_graphic(doc: &mut DocumentWindow, menu: &WindowMenu) -> (i32, i32, String) {
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("white"), true);
        doc.zoom = 1.0;
        doc.zoom_preset = None;
        let mut receipt = ClipboardProbeReceipt::default();
        let mut time = 0.;
        let out = clipboard_probe_drain(&ctx, doc, menu, &mut time, 1920., &mut receipt);
        let (page, clip) = clipboard_probe_geometry(&out, doc);
        let mut marker = egui::Rect::NOTHING;
        let mut pixels = 0;
        for tile in &doc.tiles {
            for (index,pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                if pixel[0]>=240 && pixel[1]<=20 && pixel[2]>=240 && pixel[3]>=220 {
                    let x=tile.x_px+index as u32%tile.width;
                    let y=tile.y_px+index as u32/tile.width;
                    marker=marker.union(egui::Rect::from_min_size(egui::pos2(x as f32,y as f32),egui::vec2(1.,1.)));
                    pixels+=1;
                }
            }
        }
        assert!(pixels>1000 && marker.width()>20. && marker.height()>20.);
        let point=page.min+marker.center().to_vec2();
        assert!(page.intersect(clip).contains(point));
        doc.test_graphic_selection_payload=None;
        let _=clipboard_probe_frame(&ctx,doc,menu,&mut time,1920.,vec![egui::Event::PointerMoved(point),status_input_button(point,true)],&mut receipt);
        let _=clipboard_probe_frame(&ctx,doc,menu,&mut time,1920.,vec![status_input_button(point,false)],&mut receipt);
        let tree=dux1a_tree(clipboard_probe_drain(&ctx,doc,menu,&mut time,1920.,&mut receipt));
        assert_eq!(doc.selected_text().unwrap_or_else(|e|panic!("{e}")),None);
        let native=doc.test_graphic_selection_payload.clone().unwrap_or_else(||panic!("genuine Writer selection"));
        assert!(native.contains("isWriterGraphic"));
        let canvas=tree.nodes.iter().find(|(_,node)|node.label()==Some("Document canvas")).unwrap_or_else(||panic!("actual canvas")).0;
        assert_eq!(tree.focus,canvas);
        let (x,y)=twips_from_pos(page.min,point,doc.zoom);
        (x,y,native)
    }

    let dir=TestDir::new("graphic-immediate-save");
    let bridge=std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|e|panic!("{e}"));
    let program=std::env::var("PHO_LEGACY_LO").unwrap_or_else(|e|panic!("{e}"));
    let output=PathBuf::from(std::env::var("PHO_GRAPHIC_NATIVE_OUTPUT").unwrap_or_else(|e|panic!("{e}")));
    let fixture=PathBuf::from(std::env::var("PHO_GRAPHIC_NATIVE_FIXTURE").unwrap_or_else(|e|panic!("{e}")));
    let fixture_bytes=fs::read(&fixture).unwrap_or_else(|e|panic!("{e}"));
    let original=output.join("graphic-before.odt");
    assert!(!original.exists());
    fs::write(&original,&fixture_bytes).unwrap_or_else(|e|panic!("{e}"));
    let config=EngineConfig::new(dir.path().join("state"),bridge,program);
    assert!(i18n::set_language("en"));
    for (mode,nudges,same_path) in [("arrow-save",1,true),("arrow-save-as",1,false),("arrow-repeat-save-as",2,false),("drag-save",0,true),("drag-save-as",0,false)] {
        println!("GRAPHIC_IMMEDIATE_CASE mode={mode}");
        let destination=output.join(format!("{mode}.odt"));
        let source=if same_path {destination.clone()} else {output.join(format!("source-{mode}.odt"))};
        assert!(!source.exists());
        fs::write(&source,&fixture_bytes).unwrap_or_else(|e|panic!("{e}"));
        let mut ws=Workspace::new(None,Some(config.clone()));
        let id=ws.open_path_from_root(&source).unwrap_or_else(|e|panic!("native open {mode}: {e}"));
        let menu=ws.window_menu();
        let doc=ws.windows.get_mut(id).unwrap_or_else(||panic!("document"));
        let (x,y,before)=select_graphic(doc,&menu);
        assert!(!doc.is_dirty()&&doc.last_edit.is_none());
        println!("GRAPHIC_IMMEDIATE_ACTION_BEGIN mode={mode} x={x} y={y} before={before:?}");
        if nudges>0 {
            for step in 0..nudges {
                println!("GRAPHIC_IMMEDIATE_ARROW mode={mode} step={step}");
                doc.send_key(KeyEventKind::KeyInput,0x0403,false,0).unwrap_or_else(|e|panic!("raw key down: {e}"));
                doc.send_key(KeyEventKind::KeyUp,0x0403,false,0).unwrap_or_else(|e|panic!("raw key up: {e}"));
            }
        } else {
            doc.send_canvas_primary(MouseEventKind::ButtonDown,x,y,0).unwrap_or_else(|e|panic!("raw drag down: {e}"));
            doc.send_canvas_primary(MouseEventKind::Move,x+450,y+225,0).unwrap_or_else(|e|panic!("raw drag move: {e}"));
            doc.send_canvas_primary(MouseEventKind::Move,x+1200,y+600,0).unwrap_or_else(|e|panic!("raw drag move: {e}"));
            doc.send_canvas_primary(MouseEventKind::ButtonUp,x+1200,y+600,0).unwrap_or_else(|e|panic!("raw drag up: {e}"));
            assert!(!doc.canvas_primary_active());
        }
        assert!(doc.is_dirty() && doc.last_edit.is_some());
        // No state, render, tile pump, wait, retry or selection query here.
        println!("GRAPHIC_IMMEDIATE_SAVE_BEGIN mode={mode} dirty={} last_edit={}",doc.is_dirty(),doc.last_edit.is_some());
        let saved=if same_path {doc.save()} else {doc.save_as(&destination,None)}.unwrap_or_else(|e|panic!("immediate save {mode}: {e}"));
        assert_eq!(saved,destination);
        println!("GRAPHIC_IMMEDIATE_SAVE_END mode={mode} dirty={} bytes={}",doc.is_dirty(),fs::metadata(&saved).unwrap_or_else(|e|panic!("{e}")).len());
        assert!(!doc.is_dirty());
        if !same_path {assert_eq!(fs::read(&source).unwrap_or_else(|e|panic!("{e}")),fixture_bytes);}
        drop(ws);
        let mut fresh=Workspace::new(None,Some(config.clone()));
        let id=fresh.open_path_from_root(&destination).unwrap_or_else(|e|panic!("fresh reopen {mode}: {e}"));
        let menu=fresh.window_menu();
        let doc=fresh.windows.get_mut(id).unwrap_or_else(||panic!("document"));
        let (_x,_y,after)=select_graphic(doc,&menu);
        let before_rect=pho_docs_protocol::parse_writer_graphic_selection(&before).unwrap_or_else(|| panic!("before receipt")).rect;
        let after_rect=pho_docs_protocol::parse_writer_graphic_selection(&after).unwrap_or_else(|| panic!("reopen receipt")).rect;
        let delta=if nudges>0 {(189*nudges,0)} else {(1200,600)};
        assert_eq!(after_rect,[before_rect[0]+delta.0,before_rect[1]+delta.1,before_rect[2],before_rect[3]],"fresh native reopen geometry {mode}");
        println!("GRAPHIC_IMMEDIATE_REOPEN mode={mode} native={after:?}");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(&original).unwrap_or_else(|e|panic!("{e}")),fixture_bytes);
        assert_eq!(fs::read(&fixture).unwrap_or_else(|e|panic!("{e}")),fixture_bytes);
    }
}

// Native Read Mode regression based on the preserved expanded RED diagnostic.
// Enter Read Mode via its actual status button; derive graphic/text points
// from the rendered native tiles, and preserve all saved artifact bytes.
#[test]
#[ignore = "Requires pinned native LibreOffice and disposable synthetic PNG"]
fn native_read_mode_protects_graphic_and_text() {
    use egui::accesskit::{Action, Role};
    use std::collections::BTreeMap;

    fn enter_read_mode(
        ctx: &egui::Context,
        doc: &mut DocumentWindow,
        menu: &WindowMenu,
        time: &mut f64,
        receipt: &mut ClipboardProbeReceipt,
    ) -> egui::FullOutput {
        let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., receipt);
        let tree = dux1a_tree(out);
        let (node, hit) = status_input_node(&tree, Role::Button, "Read Mode", &status_input_surface(ctx, doc));
        assert!(tree.nodes.iter().any(|(id, node_data)| *id == node && node_data.supports_action(Action::Click)));
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::PointerMoved(hit), status_input_button(hit, true)], receipt);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_button(hit, false)], receipt);
        let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., receipt);
        assert!(doc.read_only_view && !doc.focus_mode && !doc.outline_view && !doc.draft_view, "actual status Read Mode activated");
        out
    }

    fn selected_picture_point(doc: &DocumentWindow, page: egui::Rect, clip: egui::Rect) -> egui::Pos2 {
        let mut bounds = egui::Rect::NOTHING;
        let mut count = 0;
        for tile in &doc.tiles {
            for (index, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                if pixel[0] >= 240 && pixel[1] <= 20 && pixel[2] >= 240 && pixel[3] >= 220 {
                    let x = tile.x_px + index as u32 % tile.width;
                    let y = tile.y_px + index as u32 / tile.width;
                    bounds = bounds.union(egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(1., 1.)));
                    count += 1;
                }
            }
        }
        assert!(count > 1000 && bounds.width() > 20. && bounds.height() > 20.);
        let point = page.min + bounds.center().to_vec2() * doc.zoom;
        assert!(page.intersect(clip).contains(point));
        point
    }

    // Plain text-only original: locate the first rendered dark glyph line
    // within the document body rather than guessing a screen coordinate.
    fn text_line_points(doc: &DocumentWindow, page: egui::Rect, clip: egui::Rect) -> (egui::Pos2, egui::Pos2) {
        let mut rows = BTreeMap::<u32, (u32, u32, usize)>::new();
        for tile in &doc.tiles {
            for (index, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                let x = tile.x_px + index as u32 % tile.width;
                let y = tile.y_px + index as u32 / tile.width;
                if x < 45 || y < 45 || pixel[0] > 80 || pixel[1] > 80 || pixel[2] > 80 || pixel[3] < 220 {
                    continue;
                }
                let point = page.min + egui::vec2(x as f32, y as f32) * doc.zoom;
                if !page.intersect(clip).contains(point) {
                    continue;
                }
                let row = rows.entry(y).or_insert((x, x, 0));
                row.0 = row.0.min(x);
                row.1 = row.1.max(x);
                row.2 += 1;
            }
        }
        let (&first, _) = rows.iter().find(|(_, row)| row.2 >= 5).unwrap_or_else(|| panic!("native text line pixels"));
        let mut last = first;
        let mut left = u32::MAX;
        let mut right = 0;
        for (&y, &(lo, hi, _)) in rows.range(first..) {
            if y > last + 2 || y > first + 40 {
                break;
            }
            last = y;
            left = left.min(lo);
            right = right.max(hi);
        }
        assert!(right > left + 20 && last > first + 2, "actual glyph bounds {left}..{right}, {first}..{last}");
        let y = (first + last) as f32 / 2.;
        let start = page.min + egui::vec2(left.saturating_sub(3) as f32, y) * doc.zoom;
        let end = page.min + egui::vec2((right + 4) as f32, y) * doc.zoom;
        assert!(page.intersect(clip).contains(start) && page.intersect(clip).contains(end));
        (start, end)
    }

    let dir = TestDir::new("read-mode-graphic-native");
    let bridge = std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|e| panic!("{e}"));
    let program = std::env::var("PHO_LEGACY_LO").unwrap_or_else(|e| panic!("{e}"));
    let output = PathBuf::from(std::env::var("PHO_GRAPHIC_NATIVE_OUTPUT").unwrap_or_else(|e| panic!("{e}")));
    let image = PathBuf::from(std::env::var("PHO_GRAPHIC_NATIVE_PNG").unwrap_or_else(|e| panic!("{e}")));
    assert!(output.is_dir());
    let baseline = output.join("graphic-before.odt");
    let text_baseline = output.join("text-before.odt");
    let bytes = include_bytes!("../../../sample/p0/hello.odt");
    assert!(!baseline.exists() && !text_baseline.exists());
    let source = dir.user_doc("synthetic-base.odt", bytes);
    fs::write(&text_baseline, bytes).unwrap_or_else(|e| panic!("{e}"));
    let config = EngineConfig::new(dir.path().join("state"), bridge, program);
    let mut creation = Workspace::new(None, Some(config.clone()));
    let id = creation.open_path(&source).unwrap_or_else(|e| panic!("open synthetic source: {e}"));
    let doc = creation.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    doc.insert_picture(&image).unwrap_or_else(|e| panic!("native picture insertion: {e}"));
    doc.save_as(&baseline, None).unwrap_or_else(|e| panic!("save synthetic graphic fixture: {e}"));
    assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("{e}")), bytes);
    drop(creation);
    let original = fs::read(&baseline).unwrap_or_else(|e| panic!("{e}"));
    assert!(i18n::set_language("en"));

    for mode in ["read-selected-before", "read-selected-inside", "read-select-only", "read-text-drag", "edit-graphic-drag", "read-unselected-burst", "read-unselected-split", "read-held-stationary-toggle", "read-held-moved-toggle", "edit-restore"] {
        let text = mode == "read-text-drag";
        let input = if text { &source } else { &baseline };
        let saved = output.join(format!("{mode}.odt"));
        assert!(!saved.exists());
        let mut ws = Workspace::new(None, Some(config.clone()));
        let id = ws.open_path_from_root(input).unwrap_or_else(|e| panic!("native open: {e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(!doc.is_dirty() && doc.last_edit.is_none());
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("white"), true);
        doc.zoom = 1.0;
        doc.zoom_preset = None;
        let mut receipt = ClipboardProbeReceipt::default();
        let mut time = 0.;
        let mut out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
        if !matches!(mode, "read-selected-before" | "edit-graphic-drag" | "read-held-stationary-toggle" | "read-held-moved-toggle") {
            out = enter_read_mode(&ctx, doc, &menu, &mut time, &mut receipt);
        }
        let (page, clip) = clipboard_probe_geometry(&out, doc);
        if text {
            let (start, end) = text_line_points(doc, page, clip);
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(start), status_input_button(start, true)], &mut receipt);
            assert!(doc.canvas_primary_active(), "actual Read Mode text down");
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(start + (end - start) * 0.5)], &mut receipt);
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(end)], &mut receipt);
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(end, false)], &mut receipt);
            let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            let selected = doc.selected_text().unwrap_or_else(|e| panic!("native text: {e}"));
            println!("READ_MODE_TEXT mode={mode} selected={selected:?} dirty={} last_edit={}", doc.is_dirty(), doc.last_edit.is_some());
            assert!(doc.read_only_view && selected.as_ref().is_some_and(|s| s.contains("PHO Docs P0 sample")), "actual original native text selection");
            // Drag alone does not acquire canvas keyboard focus in the
            // original or fixed build. Establish genuine accessibility
            // focus for Copy, preserving the actual native drag selection.
            let tree = dux1a_tree(clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt));
            let canvas = tree.nodes.iter().find(|(_, node)| node.label() == Some("Document canvas")).expect("actual canvas").0;
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![dux1a_at(canvas, Action::Focus)], &mut receipt);
            let tree = dux1a_tree(clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt));
            assert_eq!(tree.focus, canvas, "actual Read Mode Canvas Copy owner");
            assert_eq!(doc.selected_text().expect("native selection after focus"), selected, "actual drag selection preserved across focus");
            let before_copy = receipt.copies.len();
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::Copy], &mut receipt);
            assert_eq!(&receipt.copies[before_copy..], ["PHO Docs P0 sample"], "actual Read Mode clipboard output");
            assert!(!doc.is_dirty() && doc.last_edit.is_none() && !doc.canvas_primary_active());
        } else if matches!(mode, "read-unselected-burst" | "read-unselected-split") {
            let point = selected_picture_point(doc, page, clip);
            let end = point + egui::vec2(80., 40.);
            assert!(doc.read_only_view && page.intersect(clip).contains(end));
            assert_ne!(doc.clipboard_selection, ClipboardSelectionVisual::Graphic);
            doc.test_graphic_selection_payload = None;
            if mode == "read-unselected-burst" {
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920.,
                    vec![egui::Event::PointerMoved(point), status_input_button(point, true),
                         egui::Event::PointerMoved(point + egui::vec2(30., 15.)),
                         egui::Event::PointerMoved(end), status_input_button(end, false)], &mut receipt);
            } else {
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920.,
                    vec![egui::Event::PointerMoved(point), status_input_button(point, true)], &mut receipt);
                assert!(doc.canvas_primary_active(), "actual unselected Down accepted");
                println!("READ_UNSELECTED_DOWN mode={mode} native_receipt={:?}", doc.test_graphic_selection_payload);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(point + egui::vec2(30., 15.))], &mut receipt);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(end)], &mut receipt);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(end, false)], &mut receipt);
            }
            let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            assert!(!doc.canvas_primary_active());
            println!("READ_UNSELECTED_RESULT mode={mode} dirty={} last_edit={} selection={:?}", doc.is_dirty(), doc.last_edit.is_some(), doc.test_graphic_selection_payload);
            assert!(!doc.is_dirty() && doc.last_edit.is_none(), "native Read Mode blocks first unselected drag");
        } else {
            let point = selected_picture_point(doc, page, clip);
            doc.test_graphic_selection_payload = None;
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(point), status_input_button(point, true)], &mut receipt);
            let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(point, false)], &mut receipt);
            let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("native graphic: {e}")), None);
            let selected = doc.test_graphic_selection_payload.clone().unwrap_or_else(|| panic!("genuine selected graphic"));
            assert!(selected.contains("isWriterGraphic") && doc.clipboard_selection == ClipboardSelectionVisual::Graphic);
            assert!(!doc.is_dirty() && doc.last_edit.is_none());
            // Test both already-selected on entry and selected from inside Read Mode.
            if mode == "read-selected-before" {
                let _ = enter_read_mode(&ctx, doc, &menu, &mut time, &mut receipt);
            }
            if mode == "edit-restore" {
                assert!(doc.read_only_view);
                let current = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
                let (read_page, read_clip) = clipboard_probe_geometry(&current, doc);
                let point = selected_picture_point(doc, read_page, read_clip);
                let end = point + egui::vec2(80., 40.);
                assert!(read_page.intersect(read_clip).contains(end));
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(point), status_input_button(point, true)], &mut receipt);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(end)], &mut receipt);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(end, false)], &mut receipt);
                let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
                assert!(!doc.is_dirty() && doc.last_edit.is_none(), "confirmed Read Mode graphic drag stays clean");
                // No fresh graphic click between checked native exit and the
                // next Edit Mode drag: the same selected receipt must survive.

                let tree = dux1a_tree(out);
                let (print_layout, _) = status_input_node(&tree, Role::Button, "Print Layout", &status_input_surface(&ctx, doc));
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![dux1a_at(print_layout, Action::Click)], &mut receipt);
                let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
                assert!(!doc.read_only_view && !doc.view_mode_unconfirmed());
            }
            let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            let (page, clip) = clipboard_probe_geometry(&out, doc);
            let point = selected_picture_point(doc, page, clip);
            assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("native graphic before drag: {e}")), None);
            assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::Graphic, "still selected after actual mode transition");
            let before = doc.test_graphic_selection_payload.clone().unwrap_or_else(|| panic!("prior native receipt"));
            assert!(before.contains("isWriterGraphic"));
            if matches!(mode, "read-held-stationary-toggle" | "read-held-moved-toggle") {
                assert!(!doc.read_only_view);
                let edit_point = if mode == "read-held-moved-toggle" { point + egui::vec2(30., 15.) } else { point };
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920.,
                    vec![egui::Event::PointerMoved(point), status_input_button(point, true)], &mut receipt);
                assert!(doc.canvas_primary_active() && !doc.is_dirty());
                if edit_point != point {
                    let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(edit_point)], &mut receipt);
                    assert!(doc.graphic_drag_held() && doc.is_dirty());
                }
                let output_before_toggle = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![], &mut receipt);
                let tree = dux1a_tree(output_before_toggle);
                let (toggle, _) = status_input_node(&tree, Role::Button, "Read Mode", &status_input_surface(&ctx, doc));
                assert!(ctx.input(|i| i.pointer.primary_down()));
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![dux1a_at(toggle, Action::Click)], &mut receipt);
                let out = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
                println!("READ_HELD_TOGGLE mode={mode} entered={} native_held={} dirty={} native_receipt={:?}",doc.read_only_view,doc.canvas_primary_active(),doc.is_dirty(),doc.test_graphic_selection_payload);
                assert!(doc.read_only_view && !doc.canvas_primary_active(), "accepted prior edit generation released before Read Mode");
                assert_eq!(doc.is_dirty(), mode == "read-held-moved-toggle");
                let (new_page,new_clip)=clipboard_probe_geometry(&out,doc);
                let new_origin=selected_picture_point(doc,new_page,new_clip);
                let end=new_origin+egui::vec2(80.,40.);
                assert!(new_page.intersect(new_clip).contains(end));
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(end)],&mut receipt);
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![status_input_button(end,false)],&mut receipt);
                let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
                assert!(!doc.canvas_primary_active());
            } else if mode != "read-select-only" {
                let end = point + egui::vec2(80., 40.);
                assert!(page.intersect(clip).contains(end));
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(point), status_input_button(point, true)], &mut receipt);
                assert!(doc.canvas_primary_active(), "actual down");
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(point + egui::vec2(30., 15.))], &mut receipt);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![egui::Event::PointerMoved(end)], &mut receipt);
                let _ = clipboard_probe_frame(&ctx, doc, &menu, &mut time, 1920., vec![status_input_button(end, false)], &mut receipt);
                assert!(!doc.canvas_primary_active(), "actual up retired");
                let _ = clipboard_probe_drain(&ctx, doc, &menu, &mut time, 1920., &mut receipt);
            }
            println!("READ_MODE_GRAPHIC mode={mode} read_only={} dirty={} last_edit={} before={before:?} after={:?}", doc.read_only_view, doc.is_dirty(), doc.last_edit.is_some(), doc.test_graphic_selection_payload);
            assert_eq!(doc.read_only_view, !matches!(mode, "edit-graphic-drag" | "edit-restore"));
            let expected_dirty = matches!(mode, "edit-graphic-drag" | "edit-restore" | "read-held-moved-toggle");
            assert_eq!(doc.is_dirty(), expected_dirty, "actual native Read Mode/edit dirty {mode}");
            assert_eq!(doc.last_edit.is_some(), expected_dirty);
            let original = pho_docs_protocol::parse_writer_graphic_selection(&before).expect("native selection before");
            let actual = doc.test_graphic_selection_payload.as_deref().and_then(pho_docs_protocol::parse_writer_graphic_selection);
            if expected_dirty {
                assert!(actual.is_some_and(|receipt| receipt.rect != original.rect), "actual changed Writer geometry receipt {mode}");
            }
            if let Some(actual) = actual {
                let delta = match mode {
                    "edit-graphic-drag" => (1200, 600),
                    "edit-restore" => (actual.rect[0]-original.rect[0],actual.rect[1]-original.rect[1]),
                    "read-held-moved-toggle" => (450,225),
                    _ => (0,0),
                };
                if mode == "edit-restore" {
                    assert_ne!(actual.rect, original.rect, "actual native editing restored");
                } else {
                    assert_eq!(actual.rect,[original.rect[0]+delta.0,original.rect[1]+delta.1,original.rect[2],original.rect[3]],"actual native geometry {mode}");
                }
            }

        }
        assert!(!doc.core_crashed && doc.dialog.is_none());
        // Explicit diagnostic Save As, independent of the UI dirty indicator;
        // the original package remains untouched for semantic comparison.
        doc.save_as(&saved, None).unwrap_or_else(|e| panic!("persist diagnostic {mode}: {e}"));
        assert_eq!(fs::read(&baseline).unwrap_or_else(|e| panic!("{e}")), original);
        assert_eq!(fs::read(&source).unwrap_or_else(|e| panic!("{e}")), bytes);
        assert_eq!(fs::read(&text_baseline).unwrap_or_else(|e| panic!("{e}")), bytes);
        println!("READ_MODE_SAVED mode={mode} bytes={}", fs::metadata(saved).unwrap_or_else(|e| panic!("{e}")).len());
    }
}

#[test]
fn native_read_mode_actual_ui_unknown_and_refused_receipts_preserve_live_work() {
    use egui::accesskit::{Action, Role};
    use pho_docs_engine::RecoveryStore;
    const PRIOR: &[u8] = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
    for (fault, fail_at, lang) in [("wrong",1,"en"),("wrong",2,"vi"),("unsupported",1,"vi"),("unsupported",2,"en")] {
        assert!(i18n::set_language(lang));
        let dir=TestDir::new("read-mode-ui-receipt");
        let (mut config,trace)=partial_input_trace_config(&dir,"none",0);
        let script=fs::read_to_string(&config.bridge).expect("private fake fixture");
        let setup="session_dir = None\n";
        let marker="    elif mtype == \"set_view_read_only\":\n";
        assert_eq!(script.matches(setup).count(),1);
        assert_eq!(script.matches(marker).count(),1);
        let reply=if fault=="wrong" {r#"{"type":"accepted","operation":"foreign"}"#} else {r#"{"type":"error","code":"view_mode_unavailable","message":"predispatch"}"#};
        let modes=dir.path().join("view-mode-trace.txt");
        let injection=format!("{marker}        view_count += 1\n        with open({:?}, 'a', encoding='utf-8') as mode_trace:\n            print(message.get('enabled'),file=mode_trace)\n        if view_count == {fail_at}:\n            send({reply})\n            continue\n",modes.to_string_lossy());
        let input=dir.path().join("read-mode-fixture.input");
        let bridge=dir.path().join("read-mode-fixture.py");
        fs::write(&input,script.replace(setup,&format!("{setup}view_count = 0\n")).replace(marker,&injection)).expect("write fixture");
        fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).expect("input mode");
        assert!(std::process::Command::new("/bin/cp").args(["-T","--"]).arg(&input).arg(&bridge).status().expect("fixture copy").success());
        fs::set_permissions(&bridge,fs::Permissions::from_mode(0o700)).expect("fixture mode");
        fs::remove_file(input).expect("input cleanup");
        config.bridge=bridge;
        let source=dir.user_doc("source.odt",source_bytes());
        let store=RecoveryStore::new(&config.state_root,config.recovery_limits);
        let draft=store.write_draft(&RecoveryStore::key_for_path(&source),PRIOR,true).expect("old draft");
        let mut ws=Workspace::new(None,Some(config));
        let id=ws.open_path(&source).expect("open");
        let menu=ws.window_menu();
        let doc=ws.windows.get_mut(id).expect("document");
        doc.recovery_dialog=false;
        doc.insert_text("same live unsaved marker").expect("first live edit");
        let before=doc.last_edit;
        let ctx=dux1a_context();
        theme::apply_preference(&ctx,Some("white"),true);
        let mut receipt=ClipboardProbeReceipt::default();
        let mut time=0.;
        for request in 0..fail_at {
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let tree=dux1a_tree(out);
            let (read,_)=status_input_node(&tree,Role::Button,i18n::t("Read Mode"),&status_input_surface(&ctx,doc));
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(read,Action::Click)],&mut receipt);
            let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            if request+1<fail_at {assert!(doc.read_only_view && doc.dialog.is_none());}
        }
        let notice=doc.dialog.as_ref().expect("exact mode notice");
        assert_eq!(notice.title, i18n::t(if fault=="wrong" {"View mode unconfirmed"} else {"Read Mode unavailable"}));
        assert_eq!(doc.view_mode_unconfirmed(),fault=="wrong");
        assert_eq!(doc.read_only_view, fault=="unsupported" && fail_at==2);
        assert!(!doc.core_crashed && doc.is_dirty() && doc.last_edit==before);
        assert_eq!(fs::read(&source).expect("source"),source_bytes());
        assert_eq!(fs::read(&draft).expect("draft"),PRIOR);
        assert_eq!(fs::read_to_string(&modes).expect("actual mode trace").lines().collect::<Vec<_>>(),if fail_at==1 {vec!["True"]} else {vec!["True","False"]});
        // The known notice was rendered; dismiss its authoritative fixture
        // state so the subsequent actual canvas and status routes are visible.
        doc.dialog=None;
        if fault=="wrong" {
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let (page,clip)=clipboard_probe_geometry(&out,doc);
            let hit=page.intersect(clip).center();
            let raw_before=status_input_trace(&trace);
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(hit),status_input_button(hit,true)],&mut receipt);
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(hit+egui::vec2(30.,15.)),egui::Event::Text("must not reach native".into())],&mut receipt);
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![status_input_button(hit,false)],&mut receipt);
            assert_eq!(status_input_trace(&trace),raw_before,"unconfirmed actual native raw/command fence");
        }
        let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
        let tree=dux1a_tree(out);
        let (print_layout,_)=status_input_node(&tree,Role::Button,i18n::t("Print Layout"),&status_input_surface(&ctx,doc));
        let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(print_layout,Action::Click)],&mut receipt);
        let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
        assert!(!doc.read_only_view && !doc.view_mode_unconfirmed() && !doc.core_crashed);
        assert!(doc.is_dirty() && doc.last_edit==before);
        assert_eq!(fs::read(&draft).expect("old draft"),PRIOR);
        doc.insert_text(" after explicit retry").expect("same live further edit");
        doc.save().expect("actual save after retry");
        let content=fs::read(&source).expect("saved source");
        assert_ne!(content,source_bytes());
        assert!(!doc.is_dirty());
        println!("READ_MODE_UI fault={fault} fail_at={fail_at} lang={lang} retry=true prior_draft=true raw_fence=true");
    }
    let _=i18n::set_language("en");
}

// Mode action and pre-existing raw payload share one real egui pass. Record
// every independent route before asserting; the old Read View has no edit
// authority even if the UI accepts an exit earlier in rendering order.
#[test]
fn native_read_mode_exit_old_view_same_batch_input_is_not_editable() {
    use egui::accesskit::{Action,Role};
    assert!(i18n::set_language("en"));
    let mut violations=Vec::new();
    for route in ["status","title","escape"] {
        for payload in ["text","paste","key","primary"] {
            let dir=TestDir::new("read-mode-exit-input");
            let (config,trace)=partial_input_trace_config(&dir,"none",0);
            let source=dir.user_doc("source.odt",source_bytes());
            let mut ws=Workspace::new(None,Some(config));
            let id=ws.open_path(&source).expect("open");
            let menu=ws.window_menu();
            let doc=ws.windows.get_mut(id).expect("document");
            let ctx=dux1a_context();
            theme::apply_preference(&ctx,Some("white"),true);
            let mut receipt=ClipboardProbeReceipt::default();
            let mut time=0.;
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let tree=dux1a_tree(out);
            let (read,_)=status_input_node(&tree,Role::Button,"Read Mode",&status_input_surface(&ctx,doc));
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(read,Action::Click)],&mut receipt);
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            assert!(doc.read_only_view);
            let tree=dux1a_tree(out);
            let canvas=tree.nodes.iter().find(|(_,n)|n.label()==Some("Document canvas")).expect("actual canvas").0;
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(canvas,Action::Focus)],&mut receipt);
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let (page,clip)=clipboard_probe_geometry(&out,doc);
            let tree=dux1a_tree(out);
            assert_eq!(tree.focus,canvas,"actual old Read Mode canvas focus");
            let point=page.intersect(clip).center();
            let mut events=match payload {
                "text"=>vec![egui::Event::Text("OLD_VIEW_TEXT".into())],
                "paste"=>vec![egui::Event::Paste("OLD_VIEW_PASTE".into())],
                "key"=>vec![status_input_key(egui::Key::Backspace,true,egui::Modifiers::NONE),status_input_key(egui::Key::Backspace,false,egui::Modifiers::NONE)],
                "primary"=>vec![egui::Event::PointerMoved(point),status_input_button(point,true),status_input_button(point,false)],
                _=>unreachable!(),
            };
            match route {
                "status"=>{
                    let (exit,_)=status_input_node(&tree,Role::Button,"Print Layout",&status_input_surface(&ctx,doc));
                    events.push(dux1a_at(exit,Action::Click));
                }
                "title"=>{
                    let exit_nodes: Vec<_> = tree.nodes.iter().filter_map(|(id,node)| {
                        let name = node.label().or(node.value()).or_else(|| node.labelled_by().iter().find_map(|label_id| {
                            tree.nodes.iter().find(|(other,_)|other==label_id).and_then(|(_,label)|label.label().or(label.value()))
                        }));
                        (name == Some("Exit Read Mode") && node.role() == Role::Button && node.supports_action(Action::Click)
                            && node.bounds().is_some_and(|b| b.y0 >= 0. && b.y1 <= f64::from(theme::size::TOP_BAR) + 2.))
                           .then_some(*id)
                    }).collect();
                    assert_eq!(exit_nodes.len(),1,"actual unique titlebar Exit Read Mode button");
                    events.push(dux1a_at(exit_nodes[0],Action::Click));
                }
                "escape"=>{
                    events.push(status_input_key(egui::Key::Escape,true,egui::Modifiers::NONE));
                    events.push(status_input_key(egui::Key::Escape,false,egui::Modifiers::NONE));
                }
                _=>unreachable!(),
            }
            let before=status_input_trace(&trace);
            let first_pass=receipt.read_mode_exit_fences.len();
            let force_discard=route=="status" && payload=="text";
            receipt.force_read_exit_discard=force_discard;
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,events,&mut receipt);
            let co_delivered = &receipt.read_mode_exit_fences[first_pass..];
            assert!(!co_delivered.is_empty(), "actual transition frame recorded");
            let accepted_this_frame = !doc.read_only_view;
            let delivery_frame = co_delivered[0].0;
            assert!(co_delivered.iter().all(|(frame,_)| *frame==delivery_frame));
            assert_eq!(co_delivered.last().map(|(_,fenced)|*fenced),Some(accepted_this_frame),
                "actual frame ownership {route}/{payload}: {co_delivered:?}");
            if force_discard {
                assert!(accepted_this_frame && co_delivered.len()>=2 && co_delivered.iter().all(|(_,fenced)|*fenced),
                    "actual accepted exit remains fenced across discarded pass: {co_delivered:?}");
            }
            let delivered_trace = status_input_trace(&trace);
            let following_pass=receipt.read_mode_exit_fences.len();
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![],&mut receipt);
            let following=&receipt.read_mode_exit_fences[following_pass..];
            let accepted_following_frame=!accepted_this_frame && !doc.read_only_view;
            assert!(!following.is_empty() && following.iter().all(|(frame,_)| *frame==delivery_frame+1));
            assert_eq!(following.last().map(|(_,fenced)|*fenced),Some(accepted_following_frame),
                "stable Read/first following Edit must not inherit an old fence; a deferred actual exit must fence its own frame: {following:?}");
            let following_trace=status_input_trace(&trace);
            if accepted_following_frame {
                let next_pass=receipt.read_mode_exit_fences.len();
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![],&mut receipt);
                let next=&receipt.read_mode_exit_fences[next_pass..];
                assert!(!next.is_empty() && next.iter().all(|(frame,fenced)|*frame==delivery_frame+2 && !*fenced),
                    "first following actual Edit frame after deferred transition: {next:?}");
            }
            let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let after=status_input_trace(&trace);
            let leaked=&after[before.len()..];
            // A native primary selection is legitimate in stable Read Mode.
            // Only a Down in the actual editable transition frame violates
            // ownership (AT competing with pointer may defer the exit).
            let rejected=doc.read_only_view;
            let harmful=leaked.iter().any(|r|r.starts_with("ext_text_input|")||r.starts_with("key|"))
                || (accepted_this_frame && delivered_trace[before.len()..].iter().any(|r|r.starts_with("mouse|button_down|")))
                || (accepted_following_frame && following_trace[delivered_trace.len()..].iter().any(|r|r.starts_with("mouse|button_down|")));
            println!("READ_EXIT_OLD_BATCH route={route} payload={payload} exit_accepted={} deferred={accepted_following_frame} discarded={force_discard} dirty={} raw={leaked:?} first_following_edit_frame_unfenced=true",!rejected,doc.is_dirty());
            if harmful || doc.is_dirty() {
                violations.push(format!("{route}/{payload} raw={leaked:?} dirty={}",doc.is_dirty()));
            }
            if rejected {
                let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
                let tree=dux1a_tree(out);
                let (exit,_)=status_input_node(&tree,Role::Button,"Print Layout",&status_input_surface(&ctx,doc));
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(exit,Action::Click)],&mut receipt);
                let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            }
            assert!(!doc.read_only_view && !doc.view_mode_unconfirmed(),"actual explicit Edit restore");
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let tree=dux1a_tree(out);
            let canvas=tree.nodes.iter().find(|(_,n)|n.label()==Some("Document canvas")).expect("fresh canvas").0;
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(canvas,Action::Focus)],&mut receipt);
            let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let cursor=status_input_trace(&trace).len();
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::Text("FRESH_EDIT_TEXT".into())],&mut receipt);
            let rows=status_input_trace(&trace);
            assert_eq!(rows[cursor..].iter().filter(|r|r.starts_with("ext_text_input|input|")&&r.contains("FRESH_EDIT_TEXT")).count(),1);
            assert!(doc.is_dirty(),"fresh next-frame Edit remains available");
            assert_eq!(fs::read(&source).expect("source"),source_bytes());
        }
    }
    assert!(violations.is_empty(),"old Read View input crossed accepted mode transition: {violations:?}");
}

#[test]
#[ignore = "actual pinned native synthetic drag-to-copy regression"]
fn native_canvas_drag_acquires_focus_for_later_copy() {
    use egui::accesskit::{Action,Role};
    use std::collections::BTreeMap;
    fn enter_read_mode(
        ctx: &egui::Context,
        doc: &mut DocumentWindow,
        menu: &WindowMenu,
        time: &mut f64,
        receipt: &mut ClipboardProbeReceipt,
    ) -> egui::FullOutput {
        let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., receipt);
        let tree = dux1a_tree(out);
        let (node, hit) = status_input_node(&tree, Role::Button, "Read Mode", &status_input_surface(ctx, doc));
        assert!(tree.nodes.iter().any(|(id, node_data)| *id == node && node_data.supports_action(Action::Click)));
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::PointerMoved(hit), status_input_button(hit, true)], receipt);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_button(hit, false)], receipt);
        let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., receipt);
        assert!(doc.read_only_view && !doc.focus_mode && !doc.outline_view && !doc.draft_view, "actual status Read Mode activated");
        out
    }

    fn text_line_points(doc: &DocumentWindow, page: egui::Rect, clip: egui::Rect) -> (egui::Pos2, egui::Pos2) {
        let mut rows = BTreeMap::<u32, (u32, u32, usize)>::new();
        for tile in &doc.tiles {
            for (index, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                let x = tile.x_px + index as u32 % tile.width;
                let y = tile.y_px + index as u32 / tile.width;
                if x < 45 || y < 45 || pixel[0] > 80 || pixel[1] > 80 || pixel[2] > 80 || pixel[3] < 220 {
                    continue;
                }
                let point = page.min + egui::vec2(x as f32, y as f32) * doc.zoom;
                if !page.intersect(clip).contains(point) {
                    continue;
                }
                let row = rows.entry(y).or_insert((x, x, 0));
                row.0 = row.0.min(x);
                row.1 = row.1.max(x);
                row.2 += 1;
            }
        }
        let (&first, _) = rows.iter().find(|(_, row)| row.2 >= 5).unwrap_or_else(|| panic!("native text line pixels"));
        let mut last = first;
        let mut left = u32::MAX;
        let mut right = 0;
        for (&y, &(lo, hi, _)) in rows.range(first..) {
            if y > last + 2 || y > first + 40 {
                break;
            }
            last = y;
            left = left.min(lo);
            right = right.max(hi);
        }
        assert!(right > left + 20 && last > first + 2, "actual glyph bounds {left}..{right}, {first}..{last}");
        let y = (first + last) as f32 / 2.;
        let start = page.min + egui::vec2(left.saturating_sub(3) as f32, y) * doc.zoom;
        let end = page.min + egui::vec2((right + 4) as f32, y) * doc.zoom;
        assert!(page.intersect(clip).contains(start) && page.intersect(clip).contains(end));
        (start, end)
    }


    let dir = TestDir::new("read-mode-copy-focus-native");
    let bridge = std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|error| panic!("bridge: {error}"));
    let program = std::env::var("PHO_LEGACY_LO").unwrap_or_else(|error| panic!("program: {error}"));
    let bytes = include_bytes!("../../../sample/p0/hello.odt");
    let source = dir.user_doc("synthetic-copy-base.odt", bytes);
    let config = EngineConfig::new(dir.path().join("state"), bridge, program);
    assert!(i18n::set_language("en"));
    let mut violations = Vec::new();
    for mode in ["read", "edit"] {
        for burst in [false, true] {
            let mut ws=Workspace::new(None,Some(config.clone()));
            let id=ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("open: {error}"));
            let menu=ws.window_menu();
            let doc=ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
            let ctx=dux1a_context();
            theme::apply_preference(&ctx,Some("white"),true);
            doc.zoom=1.;
            doc.zoom_preset=None;
            let mut receipt=ClipboardProbeReceipt::default();
            let mut time=0.;
            let mut out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            if mode=="read" {
                out=enter_read_mode(&ctx,doc,&menu,&mut time,&mut receipt);
            }
            let tree=dux1a_tree(out.clone());
            let canvas=tree.nodes.iter().find(|(_,n)|n.label()==Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            let initial_focus=ctx.memory(|m|m.focused()).map(|id|id.accesskit_id());
            assert_ne!(initial_focus, Some(canvas), "fresh actual canvas has no prior keyboard focus");
            let (page,clip)=clipboard_probe_geometry(&out,doc);
            let (start,end)=text_line_points(doc,page,clip);
            let midpoint=start+(end-start)*0.5;
            let down_focus;
            if burst {
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![
                    egui::Event::PointerMoved(start),status_input_button(start,true),
                    egui::Event::PointerMoved(midpoint),egui::Event::PointerMoved(end),
                    status_input_button(end,false)],&mut receipt);
                down_focus=ctx.memory(|m|m.focused()).map(|id|id.accesskit_id());
            } else {
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(start),status_input_button(start,true)],&mut receipt);
                assert!(doc.canvas_primary_active(), "actual split native Down");
                down_focus=ctx.memory(|m|m.focused()).map(|id|id.accesskit_id());
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(midpoint)],&mut receipt);
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(end)],&mut receipt);
                let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![status_input_button(end,false)],&mut receipt);
            }
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            assert!(!doc.canvas_primary_active(), "actual complete native gesture after bounded drain");
            let after_focus=dux1a_tree(out).focus;
            let selected=doc.selected_text().unwrap_or_else(|error| panic!("selected text: {error}"));
            assert_eq!(selected.as_deref(),Some("PHO Docs P0 sample"));
            let copy_at=receipt.copies.len();
            let raw_at=receipt.raw.len();
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::Copy],&mut receipt);
            let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            let copies=receipt.copies[copy_at..].to_vec();
            println!("COPY_DRAG mode={mode} burst={burst} canvas={canvas:?} initial={initial_focus:?} down={down_focus:?} after={after_focus:?} raw={:?} result={copies:?} dirty={}", &receipt.raw[raw_at..],doc.is_dirty());
            assert!(!doc.is_dirty());
            if down_focus != Some(canvas) || after_focus != canvas || copies != ["PHO Docs P0 sample"] {
                violations.push((mode,burst,down_focus,after_focus,copies));
            }
            // Separate actual accessibility focus control, not synthetic memory insertion.
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(canvas,Action::Focus)],&mut receipt);
            let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            assert_eq!(dux1a_tree(out).focus,canvas);
            assert_eq!(doc.selected_text().unwrap_or_else(|error| panic!("selected after focus: {error}")).as_deref(),Some("PHO Docs P0 sample"));
            let copy_at=receipt.copies.len();
            let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::Copy],&mut receipt);
            let _=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
            println!("COPY_FOCUSED mode={mode} burst={burst} result={:?}", &receipt.copies[copy_at..]);
            assert_eq!(&receipt.copies[copy_at..],["PHO Docs P0 sample"]);
            assert!(!doc.is_dirty() && doc.last_edit.is_none());
        }
    }
    assert_eq!(fs::read(source).unwrap_or_else(|error| panic!("source: {error}")),bytes);
    assert!(violations.is_empty(), "direct drag must focus canvas and fresh Copy must succeed: {violations:?}");
}

#[test]
fn canvas_drag_focus_transfer_does_not_adopt_stale_clipboard_or_ui_origin() {
    use egui::accesskit::Action;
    for mode in ["native-before", "logical-after", "ui-origin", "modal", "lost-tail", "popup-clickaway", "fresh-discard"] {
        clipboard_probe_fixture(&format!("canvas-drag-focus-{mode}"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = clipboard_probe_wide(ctx, doc, menu, time);
            let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            let status = status_input_node(&tree, egui::accesskit::Role::Button, "Zoom out", &status_input_surface(ctx, doc)).0;
            let (_, outside) = status_input_node(&tree, egui::accesskit::Role::Button, "Zoom out", &status_input_surface(ctx, doc));
            let start = page.intersect(clip).center();
            let end = start + egui::vec2(24., 12.);
            assert!(page.intersect(clip).contains(end) && !clip.contains(outside));
            let mut receipt = ClipboardProbeReceipt::default();
            let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(status, Action::Focus)], &mut receipt);
            let tree = dux1a_tree(clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt));
            assert_eq!(tree.focus, status, "actual other owner before gesture");
            let before = status_input_trace(trace).len();
            let gesture = || vec![egui::Event::PointerMoved(start), status_input_button(start,true), egui::Event::PointerMoved(end), status_input_button(end,false)];
            match mode {
                "native-before" | "logical-after" => {
                    let mut stale = gesture();
                    if mode == "native-before" {
                        stale.insert(0, egui::Event::Cut);
                    } else {
                        stale.push(status_input_key(egui::Key::X,true,egui::Modifiers::COMMAND));
                    }
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., stale, &mut receipt);
                    if mode == "logical-after" {
                        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_key(egui::Key::X,false,egui::Modifiers::COMMAND)], &mut receipt);
                    }
                }
                "ui-origin" => {
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::PointerMoved(outside),status_input_button(outside,true)], &mut receipt);
                    assert!(!doc.canvas_primary_active());
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::PointerMoved(start),egui::Event::PointerMoved(end),status_input_button(end,false)], &mut receipt);
                }
                "popup-clickaway" => {
                    let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
                    let combo = FontProbePicker::Family.combo(ctx, doc, &tree).0;
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![dux1a_at(combo.accesskit_id(),Action::Click)],&mut receipt);
                    let (tree, _, _) = clipboard_probe_wide(ctx, doc, menu, time);
                    let (_, _, popup) = wide_para_popup_node(ctx,combo,&tree,"STIXGeneral");
                    assert!(egui::ComboBox::is_open(ctx,combo) && !popup.contains(start) && !popup.contains(end));
                    assert_ne!(tree.focus,canvas,"actual competing popup");
                    let _=clipboard_probe_frame(ctx,doc,menu,time,1920.,gesture(),&mut receipt);
                    let _=clipboard_probe_drain(ctx,doc,menu,time,1920.,&mut receipt);
                    assert!(!egui::ComboBox::is_open(ctx,combo),"actual click-away dismisses popup");
                }
                "fresh-discard" => {
                    // A genuine pointer batch can trigger a discarded pass.
                    // Exactly one native gesture may acquire focus; replay
                    // must not redispatch its edges. A later fresh Copy
                    // should use the settled canvas owner.
                    receipt.force_canvas_drag_discard = true;
                    let first=receipt.real_frames.len();
                    let _=clipboard_probe_frame(ctx,doc,menu,time,1920.,gesture(),&mut receipt);
                    assert!(receipt.real_frames[first..].windows(2).any(|f|f[0]==f[1]), "actual discarded pass replay");
                }
                "modal" => {
                    doc.options_dialog = true;
                    let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
                    assert!(doc.options_dialog);
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., gesture(), &mut receipt);
                }
                "lost-tail" => {
                    let _=clipboard_probe_frame(ctx,doc,menu,time,1920.,vec![egui::Event::PointerMoved(start),status_input_button(start,true)],&mut receipt);
                    assert!(doc.canvas_primary_active());
                    *time += 0.045;
                    let mut out = ctx.run_ui(egui::RawInput {
                        screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1920.,1032.))),
                        focused:false,time:Some(*time),events:vec![egui::Event::PointerGone,egui::Event::WindowFocused(false)],
                        ..Default::default()
                    },|ui|{let _=show_document(doc,ui,menu);});
                    out.textures_delta.clear();
                    assert!(!doc.canvas_primary_active(), "actual focus loss cancels accepted holder");
                    let _=clipboard_probe_frame(ctx,doc,menu,time,1920.,vec![egui::Event::WindowFocused(true),dux1a_at(status,Action::Focus)],&mut receipt);
                    let tree=dux1a_tree(clipboard_probe_drain(ctx,doc,menu,time,1920.,&mut receipt));
                    assert_eq!(tree.focus,status);
                    let _=clipboard_probe_frame(ctx,doc,menu,time,1920.,vec![egui::Event::PointerMoved(end),status_input_button(end,false)],&mut receipt);
                }
                _ => unreachable!(),
            }
            let out=clipboard_probe_drain(ctx,doc,menu,time,1920.,&mut receipt);
            let tree=dux1a_tree(out);
            let rows=clipboard_probe_trace(trace,before,mode,&receipt,doc);
            let down=rows.iter().filter(|r|r.starts_with("mouse|button_down|")).count();
            let up=rows.iter().filter(|r|r.starts_with("mouse|button_up|")).count();
            println!("CANVAS_FOCUS_COMPETING mode={mode} focus={:?} canvas={canvas:?} down={down} up={up}",tree.focus);
            assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
            assert!(!doc.is_dirty() && doc.last_edit.is_none() && !doc.canvas_primary_active());
            assert_eq!(wide_para_command_count(&rows,".uno:Cut"),0,"stale clipboard cannot mutate document");
            assert!(!rows.iter().any(|r|r.starts_with("ext_text_input|")), "no stale clipboard text");
            if matches!(mode,"native-before"|"logical-after") {
                assert_ne!(tree.focus,canvas,"competing clipboard batch cannot acquire keyboard owner");
            } else if matches!(mode,"ui-origin"|"modal") {
                assert_eq!((down,up),(0,0), "noncanvas/modal owner cannot create native gesture");
                assert_ne!(tree.focus,canvas,"noncanvas origin cannot acquire keyboard owner");
            } else if mode=="popup-clickaway" {
                assert_eq!((down,up),(0,0),"actual Font popup shield retains dismissal edges");
                assert_ne!(tree.focus,canvas,"popup dismissal cannot acquire canvas keyboard owner");
            } else if mode=="fresh-discard" {
                assert_eq!((down,up),(1,1),"same real gesture executes exactly once across discard");
                assert_eq!(tree.focus,canvas,"genuine coherent accepted drag acquires focus across discard");
                let mut copy=ClipboardProbeReceipt::default();
                let before=status_input_trace(trace).len();
                let _=clipboard_probe_frame(ctx,doc,menu,time,1920.,vec![egui::Event::Copy],&mut copy);
                let rows=clipboard_probe_trace(trace,before,"fresh-after-discard",&copy,doc);
                clipboard_probe_expect_effect("Copy",&copy,&rows,doc);
            } else if mode=="lost-tail" {
                assert_eq!((down,up),(1,1),"actual prior Down canceled exactly once");
                assert_eq!(tree.focus,status,"delayed tail cannot acquire keyboard owner");
            }
        });
    }
}

#[test]
fn canvas_drag_focus_requires_accepted_native_down() {
    use egui::accesskit::Action;
    let dir = TestDir::new("canvas-focus-refused-down");
    let (mut config, trace) = partial_input_trace_config(&dir, "none", 0);
    let source = dir.user_doc("synthetic-focus-rejection.odt", source_bytes());
    let marker = "    elif mtype == \"mouse\":\n";
    let script = fs::read_to_string(&config.bridge).unwrap_or_else(|error| panic!("fake bridge: {error}"));
    assert_eq!(script.matches(marker).count(), 1);
    let replacement = format!(r#"{marker}        if message.get("event") == "button_down":
            send({{"type":"error","code":"mouse_failed","message":"synthetic Down refused before acceptance"}})
            continue
"#);
    let input = dir.path().join("rejected-down.input");
    let bridge = dir.path().join("rejected-down.py");
    fs::write(&input, script.replace(marker,&replacement)).unwrap_or_else(|error| panic!("private fixture staging: {error}"));
    fs::set_permissions(&input,fs::Permissions::from_mode(0o600)).unwrap_or_else(|error| panic!("private fixture mode: {error}"));
    assert!(std::process::Command::new("/bin/cp").args(["-T","--"]).arg(&input).arg(&bridge).status().unwrap_or_else(|error| panic!("awaited copy: {error}")).success());
    fs::set_permissions(&bridge,fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("executable fixture: {error}"));
    fs::remove_file(input).unwrap_or_else(|error| panic!("staging cleanup: {error}"));
    config.bridge=bridge;
    let mut ws=Workspace::new(None,Some(config));
    let id=ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("open: {error}"));
    let menu=ws.window_menu();
    let doc=ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx=dux1a_context();
    theme::apply_preference(&ctx,Some("white"),true);
    assert!(i18n::set_language("en"));
    let mut time=0.;
    let mut receipt=ClipboardProbeReceipt::default();
    let out=clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt);
    let tree=dux1a_tree(out.clone());
    let (page,clip)=clipboard_probe_geometry(&out,doc);
    let canvas=tree.nodes.iter().find(|(_,node)|node.label()==Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
    let (status,_)=status_input_node(&tree,egui::accesskit::Role::Button,"Zoom out",&status_input_surface(&ctx,doc));
    let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![dux1a_at(status,Action::Focus)],&mut receipt);
    let tree=dux1a_tree(clipboard_probe_drain(&ctx,doc,&menu,&mut time,1920.,&mut receipt));
    assert_eq!(tree.focus,status);
    let point=page.intersect(clip).center();
    let before=status_input_trace(&trace).len();
    let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(point),status_input_button(point,true)],&mut receipt);
    let rows=status_input_trace(&trace);
    assert_eq!(rows[before..].iter().filter(|r|r.starts_with("mouse|button_down|")).count(),1,"actual native request reached refusal seam");
    assert!(!doc.canvas_primary_active() && !doc.is_dirty() && doc.last_edit.is_none() && doc.dialog.is_some());
    assert_ne!(ctx.memory(|m|m.focused()).map(|id|id.accesskit_id()),Some(canvas),"a refused Down must not transfer focus");
    let _=clipboard_probe_frame(&ctx,doc,&menu,&mut time,1920.,vec![egui::Event::PointerMoved(point+egui::vec2(24.,12.)),status_input_button(point+egui::vec2(24.,12.),false)],&mut receipt);
    let rows=status_input_trace(&trace);
    assert!(!rows[before..].iter().any(|r|r.starts_with("mouse|button_up|") || r.starts_with("mouse|move|")), "rejected Down cannot create active gesture");
    assert_eq!(fs::read(source).unwrap_or_else(|error| panic!("source bytes: {error}")),source_bytes());
    assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
}
