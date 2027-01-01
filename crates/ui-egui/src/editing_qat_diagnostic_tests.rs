// Diagnostic-only regressions on the current exact main. The old #97 safety
// fix is deliberately absent: observe actual rendered owner and protocol trace.
fn editing_qat_diagnostic_tree(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    width: f32,
    time: &mut f64,
    editing: bool,
) -> egui::accesskit::TreeUpdate {
    let mut tree = dux1b_settled_tree(ctx, doc, menu, width, time);
    if !editing {
        return tree;
    }
    let index = ribbon_entries(RibbonTab::Home).iter().position(|entry| entry.label() == "Editing").unwrap_or_else(|| panic!("Editing group"));
    for _ in 0..8 {
        let page = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual page"));
        if page.range.contains(&index) {
            return tree;
        }
        let label = if page.range.start > index { "Previous ribbon groups" } else { "More ribbon groups" };
        let (nav, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual pager {label}"));
        let _ = dux1b_frame(ctx, doc, menu, width, time, vec![dux1a_at(nav, egui::accesskit::Action::Click)]);
        tree = dux1b_settled_tree(ctx, doc, menu, width, time);
    }
    panic!("Editing unreachable at width {width}");
}

fn editing_qat_diagnostic_leaf(tree: &egui::accesskit::TreeUpdate, label: &'static str, top: bool) -> egui::accesskit::NodeId {
    use egui::accesskit::{Action, Role};
    let matches = tree.nodes.iter().filter_map(|(id, n)| {
        let b = n.bounds()?;
        let in_region = if top {
            b.y1 <= f64::from(theme::size::TOP_BAR + 1.0)
        } else {
            b.y0 >= f64::from(theme::size::TOP_BAR + theme::size::TAB_BAR - 2.0)
                && b.y0 < f64::from(theme::size::TOP_BAR + theme::size::TAB_BAR + theme::size::RIBBON - 2.0)
        };
        (n.role() == Role::Button && n.label() == Some(i18n::t(label)) && in_region && !n.is_disabled() && n.supports_action(Action::Click))
            .then_some(*id)
    }).collect::<Vec<_>>();
    assert_eq!(matches.len(), 1, "actual enabled {label} top={top}");
    matches[0]
}

fn editing_qat_diagnostic_key_owner(label: &'static str, uno: &'static str, top: bool) {
    use egui::accesskit::{Action, NodeId};
    let dir = TestDir::new(if top { "qat-bold-owner" } else { "editing-select-owner" });
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("trace.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    if top {
        doc.prefs.lock().unwrap_or_else(|error| error.into_inner()).qat = vec![CommandId::Bold, CommandId::Cut, CommandId::Copy];
    }
    let ctx = dux1a_context();
    let mut time = 0.0;
    let width = 1920.0;
    let mut receipts = Vec::new();
    for key in [egui::Key::Space, egui::Key::Enter] {
        let tree = editing_qat_diagnostic_tree(&ctx, doc, &menu, width, &mut time, !top);
        let leaf = editing_qat_diagnostic_leaf(&tree, label, top);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(leaf, Action::Focus)]);
        assert_eq!(ctx.memory(|m| m.focused().map(|id| NodeId(id.value()))), Some(leaf), "actual focused owner before {key:?}");
        let baseline = status_input_trace(&trace).len();
        let mut press = vec![status_input_key(key, true, egui::Modifiers::NONE)];
        if key == egui::Key::Space {
            press.push(egui::Event::Text(" ".to_owned()));
        }
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, press);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(key, false, egui::Modifiers::NONE)]);
        let delta = status_input_trace(&trace).into_iter().skip(baseline).collect::<Vec<_>>();
        let count = delta.iter().filter(|line| line.starts_with(&format!("command||{uno}|"))).count();
        let raw = delta.iter().filter(|line| !line.starts_with("command|")).cloned().collect::<Vec<_>>();
        println!("diagnostic {label}/{key:?}: backend={count} raw={raw:?} all={delta:?}");
        receipts.push((key, count, raw));
    }
    // Positive control: actual fresh canvas focus and text, not pointer after
    // toolbar interpreted as an owner. An over-broad filter must fail this.
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (canvas, _) = tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas"));
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(*canvas, Action::Focus)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Text("x".to_owned())]);
    let raw = status_input_trace(&trace).into_iter().skip(before).filter(|line| !line.starts_with("command|")).collect::<Vec<_>>();
    assert_eq!(raw, ["ext_text_input|input||||x||", "ext_text_input|end||||||"], "fresh canvas route");
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Text(" ".to_owned())]);
    let fresh_space = status_input_trace(&trace).into_iter().skip(before).filter(|line| !line.starts_with("command|")).collect::<Vec<_>>();
    assert_eq!(fresh_space, ["ext_text_input|input|||| ||", "ext_text_input|end||||||"], "fresh actual canvas space remains real");
    assert_eq!(fs::read(source).unwrap_or_else(|error| panic!("{error}")), source_bytes());
    for (key, count, raw) in receipts {
        assert_eq!(count, 1, "{label}/{key:?} must dispatch exactly one command");
        assert!(raw.is_empty(), "{label}/{key:?} leaked owner raw: {raw:?}");
    }
}

#[test]
fn editing_qat_diagnostic_actual_qat_bold_space_enter_owner() {
    editing_qat_diagnostic_key_owner("Bold", ".uno:Bold", true);
}

#[test]
fn editing_qat_diagnostic_actual_select_all_space_enter_owner() {
    editing_qat_diagnostic_key_owner("Select All", ".uno:SelectAll", false);
}

#[test]
fn editing_qat_diagnostic_replace_escape_pair_and_fresh_canvas_pair() {
    use egui::accesskit::Action;
    let dir = TestDir::new("replace-escape-owner");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("trace.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let mut time = 0.0;
    let width = 640.0;
    let tree = editing_qat_diagnostic_tree(&ctx, doc, &menu, width, &mut time, true);
    let replace = editing_qat_diagnostic_leaf(&tree, "Replace", false);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(replace, Action::Click)]);
    assert!(doc.replace_dialog, "actual Replace opens");
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
    assert!(!doc.replace_dialog, "actual modal dismiss consumed fresh Escape");
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
    let delta = status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>();
    println!("diagnostic actual Replace Escape trace: {delta:?}");
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (canvas, _) = tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas"));
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(*canvas, Action::Focus)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let before = status_input_trace(&trace).len();
    for pressed in [true, false] {
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, pressed, egui::Modifiers::NONE)]);
    }
    let fresh = status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>();
    assert_eq!(fresh, ["key|key_input||||||1281", "key|key_up||||||1281"], "fresh actual canvas Escape generation");
    assert_eq!(fs::read(source).unwrap_or_else(|error| panic!("{error}")), source_bytes());
    assert!(delta.is_empty(), "Replace modal Escape leaked matching generation: {delta:?}");
}

#[test]
fn editing_qat_diagnostic_native_complete_repeat_and_adjacent_companion() {
    use egui::accesskit::{Action, NodeId};
    let dir = TestDir::new("select-all-native-batches");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("trace.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let width = 1920.;
    let mut time = 0.;
    let tree = editing_qat_diagnostic_tree(&ctx, doc, &menu, width, &mut time, true);
    let leaf = editing_qat_diagnostic_leaf(&tree, "Select All", false);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(leaf, Action::Focus)]);
    assert_eq!(ctx.memory(|m| m.focused().map(|id| NodeId(id.value()))), Some(leaf));
    let key = |pressed| status_input_key(egui::Key::Space, pressed, egui::Modifiers::NONE);
    let literal = || egui::Event::Text(" ".to_owned());
    let command = "command||.uno:SelectAll|||||";
    let cases = [
        ("actual native complete fast batch", vec![key(true), literal(), key(false)], true),
        ("native split initial down", vec![key(true), literal()], true),
        ("native held repeat edges reported repeat=false in a single frame", vec![key(true), literal(), key(true), literal(), key(true), literal()], true),
        ("native repeated down + text + final up", vec![key(true), literal(), key(false)], true),
        ("accepted down with delayed companion", vec![key(true)], true),
        ("adjacent delayed literal on exact same focused accepted leaf", vec![literal()], false),
        ("release only", vec![key(false)], false),
        ("complete generation without companion", vec![key(true), key(false)], true),
    ];
    for (label, events, action) in cases {
        let baseline = status_input_trace(&trace).len();
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
        let delta = status_input_trace(&trace).into_iter().skip(baseline).collect::<Vec<_>>();
        println!("native-batch {label}: {delta:?}");
        assert_eq!(delta, if action { vec![command] } else { vec![] }, "{label}");
    }
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![literal()]);
    assert_eq!(status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>(), ["ext_text_input|input|||| ||", "ext_text_input|end||||||"], "released generation must not claim a separate later literal");
    // A fresh actual canvas AT Focus clears the owner/adjacent companion;
    // neither ordinary x nor an independent literal Space is consumed.
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (canvas, _) = tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas"));
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(*canvas, Action::Focus)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Text("x".to_owned()), literal()]);
    let delta = status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>();
    assert_eq!(delta, ["ext_text_input|input||||x||", "ext_text_input|end||||||", "ext_text_input|input|||| ||", "ext_text_input|end||||||"]);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn editing_qat_diagnostic_activation_boundaries_never_claim_unrelated_text_or_ime() {
    use egui::accesskit::{Action, NodeId};
    let dir = TestDir::new("select-all-input-boundaries");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("trace.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let width = 1920.;
    let mut time = 0.;
    let tree = editing_qat_diagnostic_tree(&ctx, doc, &menu, width, &mut time, true);
    let leaf = editing_qat_diagnostic_leaf(&tree, "Select All", false);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(leaf, Action::Focus)]);
    assert_eq!(ctx.memory(|m| m.focused().map(|id| NodeId(id.value()))), Some(leaf));
    let key = |pressed| status_input_key(egui::Key::Space, pressed, egui::Modifiers::NONE);
    let literal = || egui::Event::Text(" ".to_owned());
    let cases = [
        ("nonspace boundary", vec![key(true), egui::Event::Text("x".to_owned()), literal(), key(false)], "x"),
        ("IME boundary", vec![key(true), egui::Event::Ime(egui::ImeEvent::Commit("i".to_owned())), literal(), key(false)], "i"),
    ];
    for (label, events, mark) in cases {
        let before = status_input_trace(&trace).len();
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
        let delta = status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>();
        println!("mixed-boundary {label}: {delta:?}");
        assert!(!delta.iter().any(|line| line == "command||.uno:SelectAll|||||"), "ambiguous Select All must not introduce destructive selection");
        assert!(delta.iter().any(|line| line == &format!("ext_text_input|input||||{mark}||")), "genuine nonspace/IME not swallowed");
        assert!(delta.iter().any(|line| line == "ext_text_input|input|||| ||"), "unpaired literal not swallowed");
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(leaf, Action::Focus)]);
    }
    // A single accepted action must not own a second distinct generation,
    // whether a different activation key or the same key after release.
    for (label, events) in [
        ("Space then fresh Space", vec![key(true), literal(), key(false), key(true), literal(), key(false)]),
        ("Space then fresh Enter", vec![key(true), literal(), key(false), status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE), status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]),
    ] {
        let before = status_input_trace(&trace).len();
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
        let delta = status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>();
        println!("mixed distinct generations {label}: {delta:?}");
        assert!(!delta.iter().any(|line| line == "command||.uno:SelectAll|||||"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(leaf, Action::Focus)]);
    }
    // Actual AT or pointer Select All with co-delivered genuine raw input
    // must not introduce a whole-document selection first, even if not focused.
    for pointer in [false, true] {
        for reverse in [false, true] {
            for (label, event, marker) in [
                ("literal", literal(), "ext_text_input|input|||| ||"),
                ("IME", egui::Event::Ime(egui::ImeEvent::Commit("i".to_owned())), "ext_text_input|input||||i||"),
                ("Paste", egui::Event::Paste("p".to_owned()), "ext_text_input|input||||p||"),
                ("Delete", status_input_key(egui::Key::Delete, true, egui::Modifiers::NONE), "key|key_input||||||1286"),
            ] {
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                let (canvas, _) = tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas"));
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(*canvas, Action::Focus)]);
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                let (_, select) = dux1b_named_node(&tree, "Select All").unwrap_or_else(|| panic!("actual Select All"));
                let pos = select.center();
                let activation = if pointer {
                    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
                    status_input_button(pos, false)
                } else { dux1a_at(leaf, Action::Click) };
                let before = status_input_trace(&trace).len();
                let events = if reverse { vec![event, activation] } else { vec![activation, event] };
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
                let delta = status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>();
                println!("mixed actual origin pointer={pointer} reverse={reverse} {label}: {delta:?}");
                assert!(!delta.iter().any(|line| line == "command||.uno:SelectAll|||||"), "must not dispatch ambiguous Select All");
                if label == "Paste" {
                    let captured = ctx.data(|data| data.get_temp::<ActivationBatch>(ActivationBatch::id(doc.viewport_id))).unwrap_or_else(|| panic!("actual pre-Craft receipt"));
                    assert!(captured.edges.iter().any(|edge| matches!(edge, ActivationEdge::ClipboardConflict)));
                }
                if label == "Paste" && pointer {
                    // Pinned Craft consumes clipboard events on the focused
                    // nontext ribbon before Docs receives its post snapshot.
                    // Never replay this missing payload to the canvas.
                    assert_eq!(ctx.input(|input| input.events.iter().filter(|event| matches!(event, egui::Event::Paste(_))).count()), 0);
                    assert!(delta.is_empty(), "consumed clipboard payload must not be replayed");
                } else if label == "Delete" {
                    assert_eq!(delta, [marker]);
                } else {
                    assert_eq!(delta, [marker, "ext_text_input|end||||||"], "genuine unowned input must remain exact");
                }
                if label == "Delete" {
                    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Delete, false, egui::Modifiers::NONE)]);
                }
            }
        }
    }
    // Genuine pointer command still operates without a companion receipt,
    // and subsequent real canvas input remains the canvas's.
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (_, pos) = dux1b_named_node(&tree, "Find").unwrap_or_else(|| panic!("actual Find"));
    status_input_click(&ctx, doc, &menu, width, &mut time, pos.center());
    assert!(doc.find_open);
    doc.close_find();
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (canvas, _) = tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas"));
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(*canvas, Action::Focus)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![literal()]);
    assert_eq!(status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>(), ["ext_text_input|input|||| ||", "ext_text_input|end||||||"]);
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Paste("fresh-paste".to_owned())]);
    assert_eq!(status_input_trace(&trace).into_iter().skip(before).collect::<Vec<_>>(), ["ext_text_input|input||||fresh-paste||", "ext_text_input|end||||||"]);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}
