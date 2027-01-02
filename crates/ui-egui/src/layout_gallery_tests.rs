// Actual rendered gallery ownership and the ordered page-format path.
// All documents and traces in this fixture are synthetic.
#[test]
fn page_setup_gallery_distinct_stale_and_canvas_hold_receipts() {
    for reverse in [false, true] {
        let dir = TestDir::new("layout-gallery-ownership");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("layout.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.active_tab = RibbonTab::Layout;
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let width = 1920.;
        let open = |doc: &mut DocumentWindow, time: &mut f64| {
            let mut tree = dux1b_settled_tree(&ctx, doc, &menu, width, time);
            if !adaptive_ribbon_popup_open(doc, &ctx) {
                let (trigger, _) = dux1b_named_node(&tree, "Size").expect("real Size trigger");
                let _ = dux1b_frame(&ctx, doc, &menu, width, time, vec![dux1a_at(trigger, egui::accesskit::Action::Click)]);
                tree = dux1b_settled_tree(&ctx, doc, &menu, width, time);
            }
            assert!(adaptive_ribbon_popup_open(doc, &ctx));
            tree
        };
        let at = |tree: &egui::accesskit::TreeUpdate, label| {
            dux1b_named_node(tree, label).expect("actual labelled gallery node").0
        };
        let click_at = |id| dux1a_at(id, egui::accesskit::Action::Click);
        let tree = open(doc, &mut time);
        let a4 = at(&tree, "A4");
        let a5 = at(&tree, "A5");
        assert!(!doc.page_orientation_known && doc.page_size.is_none());
        let before = status_input_trace(&trace);
        let mut simultaneous = vec![click_at(a4), click_at(a5)];
        if reverse {
            simultaneous.reverse();
        }
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, simultaneous);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(status_input_trace(&trace), before, "distinct actual AT choices must fail closed");
        assert!(doc.page_size.is_none() && !doc.is_dirty());
        // Retire through real Escape, then confirm a new opening has fresh IDs.
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let tree = open(doc, &mut time);
        assert_ne!(at(&tree, "A5"), a5, "reopened gallery must not recycle a stale row");
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click_at(a5)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(status_input_trace(&trace), before, "stale row must not mutate the document");
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!adaptive_ribbon_popup_open(doc, &ctx));
        let trigger = at(&tree, "Size");
        let canvas = ctx
            .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
            .expect("actual canvas geometry");
        let point = canvas.visible.center();
        let before_hold = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(point), status_input_button(point, true)]);
        assert!(doc.canvas_primary_active(), "actual canvas down reached native bridge");
        let mut mixed = vec![click_at(trigger), status_input_button(point, false)];
        if reverse {
            mixed.reverse();
        }
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, mixed);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!doc.canvas_primary_active() && !adaptive_ribbon_popup_open(doc, &ctx));
        let trace_after = status_input_trace(&trace);
        let changes = &trace_after[before_hold.len()..];
        assert_eq!(changes.iter().filter(|line| line.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(changes.iter().filter(|line| line.starts_with("mouse|button_up|")).count(), 1);
        assert!(changes.iter().all(|line| line.starts_with("mouse|")), "only original native pointer generation: {changes:?}");
        assert!(doc.page_size.is_none() && !doc.is_dirty());
        // A fresh actual row after release still reaches the existing size then
        // orientation command route, exactly once, retaining source bytes.
        let tree = open(doc, &mut time);
        let current = at(&tree, "A5");
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click_at(current)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.page_size, Some(PageSize::A5));
        assert!(doc.page_orientation_known);
        let after = status_input_trace(&trace);
        assert_eq!(
            after[trace_after.len()..].iter().filter(|line| line.starts_with("command|")).map(String::as_str).collect::<Vec<_>>(),
            ["command||.uno:AttributePageSize|||||", "command||.uno:Orientation|||||"]
        );
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn page_setup_gallery_unknown_mixed_geometry_and_failed_ordered_command() {
    let dir = TestDir::new("layout-gallery-unknown");
    let config = dir.config();
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).expect("synthetic bridge");
    let marker = "        if command == \".uno:Orientation\" and geometry_pages and document_size == [17406, 36854]:";
    assert_eq!(script.matches(marker).count(), 1);
    let script = script.replacen("geometry_fail_replace = False", "geometry_fail_replace = False\nlayout_force_reapply = None", 1);
    let rejection = r#"        if command == ".uno:AttributePageSize":
            paper = json.loads(message.get("args", "{}")).get("PaperFormat", {}).get("value")
            if paper in ("8", "9"):
                layout_force_reapply = "invalid_args" if paper == "9" else "ordered_completion_timeout"
        if command == ".uno:Orientation" and layout_force_reapply:
            failure = layout_force_reapply
            layout_force_reapply = None
            send({"type": "error", "code": failure, "message": "forced second-step rejection"})
            continue
        if command == ".uno:Orientation" and json.loads(message.get("args", "{}")).get("isLandscape", {}).get("value") == "true":
            send({"type": "error", "code": "invalid_args", "message": "forced known rejection"})
            continue
        if command == ".uno:AttributePageSize" and json.loads(message.get("args", "{}")).get("PaperFormat", {}).get("value") == "5":
            send({"type": "error", "code": "invalid_args", "message": "forced known rejection"})
            continue
"#;
    fs::write(&bridge, script.replace(marker, &format!("{rejection}{marker}"))).expect("install private failure fixture");
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("layout.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).expect("document");
    doc.active_tab = RibbonTab::Layout;
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).expect("real fixture layout callback");
    assert!(doc.page_size.is_none() && !doc.page_orientation_known);
    assert!(!LAYOUT_SIZE_COMMANDS.iter().any(|id| layout_choice_selected(doc, *id)));
    assert!(!LAYOUT_ORIENTATION_COMMANDS.iter().any(|id| layout_choice_selected(doc, *id)));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let mut time = 0.;
    for (label, choices) in [("Orientation", LAYOUT_ORIENTATION_COMMANDS), ("Size", LAYOUT_SIZE_COMMANDS)] {
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let geometry = doc.page_geometry.as_ref().expect("real mixed fixture geometry");
        assert_eq!(geometry.pages.len(), 3);
        assert!(geometry.pages[0].width < geometry.pages[0].height && geometry.pages[1].width > geometry.pages[1].height);
        let trigger = dux1b_named_node(&tree, label).expect("gallery trigger").0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(trigger, egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        for command in choices {
            let id = dux1b_named_node(&tree, command_spec(*command).label).expect("actual unknown gallery row").0;
            let node = &tree.nodes.iter().find(|(candidate, _)| *candidate == id).expect("actual node").1;
            assert_ne!(node.toggled(), Some(egui::accesskit::Toggled::True), "mixed geometry is not a selected style");
        }
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
    }
    let orientation = doc.page_orientation;
    assert!(doc.set_page_orientation(PageOrientation::Landscape).is_err());
    assert!(!doc.page_orientation_known && doc.page_orientation == orientation);
    assert!(doc.set_page_size(PageSize::A5).is_err());
    assert!(doc.page_size.is_none() && !doc.page_orientation_known);
    doc.set_page_orientation(PageOrientation::Portrait).expect("explicit accepted orientation");
    assert!(doc.page_orientation_known && layout_choice_selected(doc, CommandId::OrientationPortrait));
    doc.set_page_size(PageSize::A4).expect("size and orientation ordered success");
    assert!(layout_choice_selected(doc, CommandId::PageSizeA4) && layout_choice_selected(doc, CommandId::OrientationPortrait));
    assert!(doc.set_page_orientation(PageOrientation::Landscape).is_err());
    assert!(layout_choice_selected(doc, CommandId::OrientationPortrait) && layout_choice_selected(doc, CommandId::PageSizeA4));
    // First ordered Size succeeded, second received a definitive pre-dispatch
    // rejection. Retain the acknowledged Size but never paint orientation known.
    assert!(matches!(doc.set_page_size(PageSize::Legal), Err(EngineError::Bridge { code, .. }) if code == "invalid_args"));
    assert!(layout_choice_selected(doc, CommandId::PageSizeLegal) && !doc.page_orientation_known);
    assert_eq!(doc.page_orientation, PageOrientation::Portrait, "unchanged fallback");
    doc.set_page_orientation(PageOrientation::Portrait).expect("known orientation restored by explicit success");
    // Different second-step outcome: an ordered timeout stops the native
    // generation, so no previous style claim may remain.
    assert!(matches!(doc.set_page_size(PageSize::Letter), Err(EngineError::OrderedCommandCompletionUncertain)));
    assert!(doc.page_size.is_none() && !doc.page_orientation_known);
    assert_eq!(doc.page_orientation, PageOrientation::Portrait);
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
}

#[test]
fn page_setup_gallery_recovery_and_native_restart_retire_tracked_values() {
    let dir = TestDir::new("layout-gallery-recovery");
    let config = dir.config();
    let mut workspace = Workspace::new(None, Some(config));
    let original = include_bytes!("../../../sample/p0/hello.odt");
    let path = dir.user_doc("restore.odt", original);
    let id = workspace.open_path(&path).expect("synthetic recovery source");
    let doc = workspace.windows.get_mut(id).expect("document");
    doc.set_page_orientation(PageOrientation::Landscape).expect("known landscape");
    doc.set_page_size(PageSize::A4).expect("known A4");
    doc.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
    assert!(doc.autosave_if_due(Instant::now()).expect("valid recovery draft"));
    doc.set_page_orientation(PageOrientation::Portrait).expect("newer portrait");
    doc.set_page_size(PageSize::Legal).expect("newer legal");
    assert!(layout_choice_selected(doc, CommandId::OrientationPortrait) && layout_choice_selected(doc, CommandId::PageSizeLegal));
    doc.restore_recovery_draft().expect("actual private core replacement");
    assert!(!doc.page_orientation_known && doc.page_size.is_none());
    assert_eq!(doc.page_orientation, PageOrientation::Portrait, "backend fallback preserved");
    assert!(doc.is_dirty() && doc.recovery_draft_exists() && !doc.core_crashed);
    doc.set_page_orientation(PageOrientation::Landscape).expect("known landscape after restore");
    doc.set_page_size(PageSize::Letter).expect("known letter after restore");
    assert!(layout_choice_selected(doc, CommandId::OrientationLandscape) && layout_choice_selected(doc, CommandId::PageSizeLetter));
    for command in [".uno:Undo", ".uno:Redo"] {
        doc.send_command(command, None).expect("actual ordered history action");
        assert!(doc.page_size.is_none() && !doc.page_orientation_known, "history can restore another page style");
        doc.set_page_size(PageSize::Letter).expect("explicit fresh known size and orientation");
        assert!(layout_choice_selected(doc, CommandId::OrientationLandscape) && layout_choice_selected(doc, CommandId::PageSizeLetter));
    }
    let error = doc.send_command(".uno:TestCrash", None).expect_err("actual fake bridge exit");
    let notice = doc.handle_error(error);
    assert_eq!(notice.title, i18n::t("Document core restarted"));
    assert!(!doc.core_crashed && doc.is_dirty() && doc.recovery_draft_exists());
    assert!(!doc.page_orientation_known && doc.page_size.is_none());
    assert_eq!(doc.page_orientation, PageOrientation::Landscape, "fallback unchanged on core restart");
    assert_eq!(fs::read(path).unwrap_or_default(), original);
}

#[test]
fn page_setup_gallery_competing_outer_at_and_escape_both_orders() {
    assert!(i18n::set_language("en"));
    for rival in ["Bold", "Orientation", "Escape"] {
        for reverse in [false, true] {
            let dir = TestDir::new("layout-gallery-outer-owner");
            let (config, trace) = status_input_trace_config(&dir);
            let mut ws = Workspace::new(None, Some(config));
            let source = dir.user_doc("layout.odt", source_bytes());
            let id = ws.open_path_from_root(&source).expect("document");
            let menu = ws.window_menu();
            let doc = ws.windows.get_mut(id).expect("window");
            doc.active_tab = RibbonTab::Layout;
            doc.prefs.lock().expect("preferences").qat = vec![CommandId::Bold];
            let ctx = dux1a_context();
            let mut time = 0.;
            let width = 1920.;
            let open_size = |doc: &mut DocumentWindow, time: &mut f64| {
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, time);
                let size = dux1b_named_node(&tree, "Size").expect("actual launcher").0;
                let _ = dux1b_frame(&ctx, doc, &menu, width, time, vec![dux1a_at(size, egui::accesskit::Action::Click)]);
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, time);
                assert!(adaptive_ribbon_popup_open(doc, &ctx));
                tree
            };
            let tree = open_size(doc, &mut time);
            let a5 = dux1b_named_node(&tree, "A5").expect("actual A5 row").0;
            let rival_event = if rival == "Escape" {
                status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)
            } else {
                let target = dux1b_named_node(&tree, rival).expect("actual competing control").0;
                assert_ne!(target, a5);
                dux1a_at(target, egui::accesskit::Action::Click)
            };
            let mut events = vec![dux1a_at(a5, egui::accesskit::Action::Click), rival_event];
            if reverse {
                events.reverse();
            }
            let before = status_input_trace(&trace);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
            if rival == "Escape" {
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
                assert!(!adaptive_ribbon_popup_open(doc, &ctx), "real Escape must dismiss, not choose A5");
            }
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let after = status_input_trace(&trace);
            let delta = &after[before.len()..];
            assert!(doc.page_size.is_none() && !doc.page_orientation_known, "rival {rival} never gives the gallery authority");
            // Existing outer QAT routing may dispatch its genuine command or
            // refuse it under prior-popup ownership. No other native input
            // or command may originate from this mixed batch.
            if rival == "Bold" {
                assert!(delta.len() <= 1 && delta.iter().all(|row| row == "command||.uno:Bold|||||"), "{delta:?}");
            } else {
                assert!(delta.is_empty(), "mixed {rival} has no native command or raw input: {delta:?}");
            }
            if adaptive_ribbon_popup_open(doc, &ctx) {
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
            }
            assert!(!adaptive_ribbon_popup_open(doc, &ctx));
            let tree = open_size(doc, &mut time);
            let fresh = dux1b_named_node(&tree, "A5").expect("fresh actual A5 row").0;
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(fresh, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(doc.page_size, Some(PageSize::A5));
            assert!(doc.page_orientation_known);
            assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
        }
    }
}
