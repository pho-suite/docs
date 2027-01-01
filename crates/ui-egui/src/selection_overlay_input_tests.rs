fn selection_overlay_surface(ctx: &egui::Context, doc: &DocumentWindow) -> Option<SelectionOverlaySurface> {
    ctx.data(|data| data.get_temp::<SelectionOverlayRoute>(SelectionOverlayInput::id(doc))).and_then(|route| route.live)
}

fn open_selection_context(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    width: f32,
    time: &mut f64,
) -> egui::accesskit::TreeUpdate {
    let _ = dux1b_settled_tree(ctx, doc, menu, width, time);
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    let pos = canvas.visible.right_bottom() - egui::vec2(18., 18.);
    let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    let _ = dux1b_frame(ctx, doc, menu, width, time, vec![egui::Event::PointerMoved(pos), press(true)]);
    let _ = dux1b_frame(ctx, doc, menu, width, time, vec![press(false)]);
    dux1b_settled_tree(ctx, doc, menu, width, time)
}

#[test]
fn selection_overlay_context_actual_roles_geometry_and_native_origin_matrix() {
    use egui::accesskit::Role;
    for lang in ["en", "vi"] {
        assert!(i18n::set_language(lang));
        for theme_name in ["white", "black"] {
            for scale in [1.0, 1.25] {
                for (width, height) in [(640., 480.), (900., 600.), (1100., 800.), (1920., 1032.)] {
                    for read_only in [false, true] {
                        let dir = TestDir::new("selection-context-matrix");
                        let (config, trace) = status_input_trace_config(&dir);
                        let mut ws = Workspace::new(None, Some(config));
                        let source = dir.user_doc("context.odt", source_bytes());
                        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
                        let menu = ws.window_menu();
                        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
                        doc.active_tab = RibbonTab::View;
                        doc.read_only_view = read_only;
                        let ctx = dux1a_context();
                        theme::apply_preference(&ctx, Some(theme_name), false);
                        ctx.set_pixels_per_point(scale);
                        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
                        let mut time = 0.;
                        let tree = open_selection_context(&ctx, doc, &menu, width, &mut time);
                        let surface = selection_overlay_surface(&ctx, doc)
                            .unwrap_or_else(|| panic!("live context {lang}/{theme_name}/{scale}/{width}/{read_only}"));
                        assert!(surface.popup.is_some());
                        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
                        assert!(screen.contains_rect(surface.rect) && (surface.rect.width() - 222.).abs() <= 3., "actual popup: {:?}", surface.rect);
                        let commands: Vec<_> = if read_only {
                            vec![CommandId::Copy, CommandId::SelectAll]
                        } else {
                            CONTEXT_FORMAT_TOOLS
                                .iter()
                                .copied()
                                .chain([
                                    CommandId::Cut,
                                    CommandId::Copy,
                                    CommandId::Paste,
                                    CommandId::SelectAll,
                                    CommandId::FontDialog,
                                    CommandId::ParagraphDialog,
                                ])
                                .collect()
                        };
                        assert_eq!(surface.leaves.len(), commands.len());
                        let mut tool_hits = Vec::new();
                        let mut row_hits = Vec::new();
                        for (&leaf, command) in surface.leaves.iter().zip(commands) {
                            let node =
                                &tree.nodes.iter().find(|(id, _)| *id == leaf.accesskit_id()).unwrap_or_else(|| panic!("real leaf {command:?}")).1;
                            assert_eq!(node.role(), Role::Button);
                            assert_eq!(node.label(), Some(i18n::t(command_spec(command).label)));
                            assert_eq!(node.is_disabled(), matches!(command, CommandId::Copy | CommandId::Cut));
                            let hit = ctx.widget_rect_last_pass(leaf).unwrap_or_else(|| panic!("actual hit")).interact_rect;
                            assert!(surface.rect.contains_rect(hit));
                            if CONTEXT_FORMAT_TOOLS.contains(&command) {
                                assert!(hit.width() >= 24. - 0.05 && hit.height() >= 24. - 0.05);
                                tool_hits.push(hit);
                            } else {
                                assert!((hit.width() - CONTEXT_ROW_WIDTH).abs() <= 1. && (hit.height() - CONTEXT_ROW_HEIGHT).abs() <= 1.);
                                row_hits.push(hit);
                            }
                        }
                        assert!(
                            tool_hits
                                .windows(2)
                                .all(|pair| { pair[0].right() <= pair[1].left() + 0.05 && (pair[0].center().y - pair[1].center().y).abs() <= 0.05 }),
                            "actual context tools occupy one aligned row"
                        );
                        assert!(
                            row_hits
                                .windows(2)
                                .all(|pair| pair[0].bottom() <= pair[1].top() + 0.05 && (pair[0].left() - pair[1].left()).abs() <= 0.05)
                        );
                        let receipt = status_input_trace(&trace);
                        let secondary: Vec<_> =
                            receipt.iter().filter(|row| row.starts_with("mouse|") && row.split('|').nth(6) == Some("2")).collect();
                        assert_eq!(secondary.len(), 2, "initial actual native secondary pair must not be captured by new popup; {receipt:?}");
                        assert!(secondary[0].starts_with("mouse|button_down|") && secondary[1].starts_with("mouse|button_up|"));
                        let copy_index = if read_only { 0 } else { 9 };
                        let copy = ctx.widget_rect_last_pass(surface.leaves[copy_index]).unwrap_or_else(|| panic!("copy")).interact_rect.center();
                        status_input_click(&ctx, doc, &menu, width, &mut time, copy);
                        assert_eq!(status_input_trace(&trace), receipt, "disabled context Copy cannot leak native pointer input");
                        let _ =
                            dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
                        let _ =
                            dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
                        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        assert!(selection_overlay_surface(&ctx, doc).is_none());
                        assert_eq!(status_input_trace(&trace), receipt, "plain context Escape cannot leak editor key edges");
                        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
                    }
                }
            }
        }
    }
    assert!(i18n::set_language("en"));
}

#[test]
fn selection_overlay_actual_context_dialog_keyboard_clickaway_and_canvas_fresh() {
    use egui::accesskit::Action;
    let dir = TestDir::new("selection-context-owner");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("context.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    let width = 1100.;
    let mut time = 0.;
    let _ = open_selection_context(&ctx, doc, &menu, width, &mut time);
    let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context"));
    let font = surface.leaves[12];
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(font.accesskit_id(), Action::Focus)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        width,
        &mut time,
        vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
    );
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
    assert!(doc.font_dialog, "actual focused context Font opens real modal");
    assert_eq!(status_input_trace(&trace), before, "Space companion and matching up cannot edit document");
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    assert!(!doc.font_dialog);
    let _ = open_selection_context(&ctx, doc, &menu, width, &mut time);
    let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context"));
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    let outside = canvas.visible.left_top() + egui::vec2(28., 28.);
    assert!(!surface.rect.contains(outside));
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(outside), status_input_button(outside, true)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_button(outside, false)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    assert!(selection_overlay_surface(&ctx, doc).is_none());
    assert_eq!(status_input_trace(&trace), before, "context clickaway and matching up are overlay-owned");
    status_input_click(&ctx, doc, &menu, width, &mut time, outside);
    let after = status_input_trace(&trace);
    assert!(after.len() > before.len(), "fresh actual canvas click must work after retired popup");
    assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
}

#[test]
fn selection_overlay_historical_context_dialog_pointer_keyboard_width_matrix() {
    use egui::accesskit::{Action, Role};
    assert!(i18n::set_language("en"));
    for (width, target, pointer) in [
        (640., CommandId::ParagraphDialog, true),
        (900., CommandId::ParagraphDialog, false),
        (1100., CommandId::FontDialog, true),
        (1920., CommandId::FontDialog, false),
    ] {
        let dir = TestDir::new("selection-context-dialog-width");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("context-dialog.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.active_tab = RibbonTab::View;
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("white"), false);
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let tree = open_selection_context(&ctx, doc, &menu, width, &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context at {width}"));
        let leaf = surface
            .leaves
            .iter()
            .copied()
            .find(|leaf| {
                tree.nodes.iter().any(|(id, node)| {
                    *id == leaf.accesskit_id()
                        && node.role() == Role::Button
                        && !node.is_disabled()
                        && node.label() == Some(i18n::t(command_spec(target).label))
                })
            })
            .unwrap_or_else(|| panic!("actual enabled dialog row {target:?} at {width}"));
        let before = status_input_trace(&trace);
        if pointer {
            let hit = ctx.widget_rect_last_pass(leaf).unwrap_or_else(|| panic!("actual hit")).interact_rect;
            assert!(surface.rect.contains_rect(hit));
            status_input_click(&ctx, doc, &menu, width, &mut time, hit.center());
        } else {
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(leaf.accesskit_id(), Action::Focus)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let _ = dux1b_frame(
                &ctx,
                doc,
                &menu,
                width,
                &mut time,
                vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
            );
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        }
        assert_eq!(doc.font_dialog, target == CommandId::FontDialog, "actual Font modal at {width}/{pointer}");
        assert_eq!(doc.paragraph_dialog, target == CommandId::ParagraphDialog, "actual Paragraph modal at {width}/{pointer}");
        assert_eq!(status_input_trace(&trace), before, "context action and matching release must not edit at {width}/{pointer}");
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!doc.font_dialog && !doc.paragraph_dialog && selection_overlay_surface(&ctx, doc).is_none(), "actual modal/overlay dismissal");
        assert_eq!(status_input_trace(&trace), before, "no raw input leaked from the old width/activation cases");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }
}

// Test-only real-shaped native selection receipts: only an accepted primary
// down followed by a moved primary generates geometry. No forced mini state.
fn selection_overlay_drag_config(dir: &TestDir) -> (EngineConfig, PathBuf) {
    let (config, trace) = status_input_trace_config(dir);
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
    let mouse = "        send({\"type\": \"accepted\", \"operation\": \"mouse\"})";
    let state = "selected_text = \"fake\"";
    assert_eq!(script.matches(mouse).count(), 1);
    assert_eq!(script.matches(state).count(), 1);
    let hook = format!(
        "        if message.get('button') == 0:\n            event=message.get('event')\n            if event=='button_down':\n                pointer_anchor=(message.get('x'),message.get('y'))\n                selected_text=''\n                send({{'type':'callback','kind':'LOK_CALLBACK_TEXT_SELECTION','payload':''}},kind=2)\n            elif event=='move' and pointer_anchor is not None and abs(message.get('x')-pointer_anchor[0])>30:\n                selected_text='pointer selection'\n                left=min(pointer_anchor[0],message.get('x'))\n                width=abs(message.get('x')-pointer_anchor[0])\n                send({{'type':'callback','kind':'LOK_CALLBACK_TEXT_SELECTION','payload':f'{{left}},{{pointer_anchor[1]}},{{width}},330'}},kind=2)\n            elif event=='button_up':\n                pointer_anchor=None\n{mouse}"
    );
    fs::write(&bridge, script.replace(state, &format!("{state}\npointer_anchor=None")).replace(mouse, &hook)).unwrap_or_else(|e| panic!("{e}"));
    (config, trace)
}

fn selection_overlay_drag_start_end(ctx: &egui::Context) -> (egui::Pos2, egui::Pos2) {
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    let start = canvas.visible.left_top() + egui::vec2(100., 100.);
    let end = start + egui::vec2(120., 0.);
    assert!(canvas.visible.contains(end));
    (start, end)
}

fn selection_overlay_drag(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64, release: bool) -> egui::Pos2 {
    let _ = dux1b_settled_tree(ctx, doc, menu, 1920., time);
    let (start, end) = selection_overlay_drag_start_end(ctx);
    let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(start), status_input_button(start, true)]);
    let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(end)]);
    assert!(doc.canvas_primary_active() && selection_overlay_surface(ctx, doc).is_none());
    if release {
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(end, false)]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 1920., time);
        assert!(doc.mini_selection_anchor().is_some());
        assert!(selection_overlay_surface(ctx, doc).is_some_and(|surface| surface.popup.is_none()));
    }
    end
}

#[test]
fn selection_overlay_historical_actual_find_and_keyboard_selection_never_promote_mini() {
    let dir = TestDir::new("selection-find-keyboard-no-mini");
    let (config, trace) = selection_overlay_drag_config(&dir);
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
    let search = "            send({\"type\": \"accepted\", \"operation\": \"command\"})\n            continue";
    let key = "        send({\"type\": \"accepted\", \"operation\": \"key\"})";
    assert_eq!(script.matches(search).count(), 1);
    assert_eq!(script.matches(key).count(), 1);
    // Real-shaped selection evidence generated only by actual search/keyboard
    // calls from the installed editor, not by forcing an internal mini flag.
    let search_hook = format!(
        "            send({{'type':'callback','kind':'LOK_CALLBACK_TEXT_SELECTION','payload':'1724, 1724, 1912, 331' if selected_text else ''}},kind=2)\n{search}"
    );
    let key_hook = format!(
        "        if message.get('event')=='key_input' and message.get('modifiers')==1 and message.get('key_code')==1029:\n            selected_text='keyboard selection'\n            send({{'type':'callback','kind':'LOK_CALLBACK_TEXT_SELECTION','payload':'1724, 1724, 1912, 331'}},kind=2)\n{key}"
    );
    fs::write(&bridge, script.replace(search, &search_hook).replace(key, &key_hook)).unwrap_or_else(|e| panic!("fixture: {e}"));
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("selection.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    doc.active_tab = RibbonTab::View;
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    let mut time = 0.;
    let width = 1100.;
    doc.open_find(false);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Text("Hello".into())]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::Text);
    assert_eq!(doc.selection_rectangles, [[1724, 1724, 1912, 331]], "actual search selection callback geometry");
    assert!(doc.mini_selection_anchor().is_none() && selection_overlay_surface(&ctx, doc).is_none());
    assert!(status_input_trace(&trace).iter().any(|row| row.starts_with("command||.uno:ExecuteSearch|")));
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    assert!(
        !doc.find_open && doc.mini_selection_anchor().is_none() && selection_overlay_surface(&ctx, doc).is_none(),
        "closing actual Find cannot promote its match"
    );
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    status_input_click(&ctx, doc, &menu, width, &mut time, canvas.visible.center());
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    assert!(doc.selection_rectangles.is_empty(), "new actual caret clears the old match");
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::End, true, egui::Modifiers::SHIFT)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::End, false, egui::Modifiers::SHIFT)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let after = status_input_trace(&trace);
    assert!(
        after[before.len()..].iter().any(|row| row.starts_with("key|key_input|") && row.ends_with("|1029")),
        "actual Shift-End reached the fixture"
    );
    assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::Text);
    assert_eq!(doc.selection_rectangles, [[1724, 1724, 1912, 331]], "actual keyboard selection callback geometry");
    assert!(doc.mini_selection_anchor().is_none() && selection_overlay_surface(&ctx, doc).is_none());
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn selection_overlay_historical_held_mini_primary_escape_retires_exact_pair() {
    let dir = TestDir::new("selection-mini-held-escape");
    let (config, trace) = selection_overlay_drag_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("selection.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    doc.active_tab = RibbonTab::View;
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    let mut time = 0.;
    let width = 1100.;
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (start, end) = selection_overlay_drag_start_end(&ctx);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(start), status_input_button(start, true)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(end)]);
    assert!(doc.canvas_primary_active() && selection_overlay_surface(&ctx, doc).is_none(), "no mini while genuine native primary is held");
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_button(end, false)]);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual mini after accepted drag"));
    assert!(surface.popup.is_none() && doc.mini_selection_anchor().is_some());
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    assert!(
        canvas.visible.contains_rect(surface.rect),
        "actual rendered mini remains wholly in visible page: {:?}/{:?}",
        canvas.visible,
        surface.rect
    );
    let bold = surface
        .leaves
        .iter()
        .copied()
        .find(|leaf| {
            tree.nodes.iter().any(|(id, node)| {
                *id == leaf.accesskit_id() && !node.is_disabled() && node.label() == Some(i18n::t(command_spec(CommandId::Bold).label))
            })
        })
        .unwrap_or_else(|| panic!("actual mini Bold"));
    let hit = ctx.widget_rect_last_pass(bold).unwrap_or_else(|| panic!("actual mini hit")).interact_rect.center();
    let before = status_input_trace(&trace);
    // Pointer-only held press, with no preceding AT/keyboard focus.
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(hit), status_input_button(hit, true)]);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        width,
        &mut time,
        vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE), egui::Event::PointerMoved(end), status_input_button(end, false)],
    );
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    assert!(doc.mini_selection_anchor().is_none() && selection_overlay_surface(&ctx, doc).is_none());
    assert_eq!(status_input_trace(&trace), before, "held mini dismissal cannot leak command, raw Escape, or matching primary release");
    let point = canvas.visible.left_bottom() + egui::vec2(48., -48.);
    status_input_click(&ctx, doc, &menu, width, &mut time, point);
    let after = status_input_trace(&trace);
    let added = &after[before.len()..];
    assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_down|") && row.split('|').nth(6) == Some("0")).count(), 1);
    assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_up|") && row.split('|').nth(6) == Some("0")).count(), 1);
    assert!(!doc.canvas_primary_active());
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn selection_overlay_competing_actual_highlight_popup_and_held_native_release() {
    use egui::accesskit::Action;
    for held in [false, true] {
        let dir = TestDir::new("selection-overlay-highlight");
        let (config, trace) = selection_overlay_drag_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("selection.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.active_tab = RibbonTab::Home;
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let end = selection_overlay_drag(&ctx, doc, &menu, &mut time, !held);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let (combo, _) = FontProbePicker::Highlight.combo(&ctx, doc, &tree);
        let count_up = |rows: &[String]| rows.iter().filter(|row| row.starts_with("mouse|button_up|") && row.split('|').nth(6) == Some("0")).count();
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        assert!(egui::ComboBox::is_open(&ctx, combo), "actual Highlight popup");
        assert!(selection_overlay_surface(&ctx, doc).is_none() && doc.mini_selection_anchor().is_none(), "real competing popup retires mini");
        if held {
            assert!(doc.canvas_primary_active(), "presentation suppression cannot cancel a genuine held generation");
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_button(end, false)]);
            assert!(!doc.canvas_primary_active());
            assert_eq!(count_up(&status_input_trace(&trace)), count_up(&before) + 1, "genuine matching Up while popup is open");
        }
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        assert!(!egui::ComboBox::is_open(&ctx, combo));
        assert!(selection_overlay_surface(&ctx, doc).is_none() && doc.mini_selection_anchor().is_none(), "no stale mini on popup retirement");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn selection_overlay_actual_local_at_escape_priority_both_orders() {
    use egui::accesskit::Action;
    for escape_first in [false, true] {
        let dir = TestDir::new("selection-overlay-at-escape");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("context.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = open_selection_context(&ctx, doc, &menu, 1100., &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context"));
        let click = dux1a_at(surface.leaves[0].accesskit_id(), Action::Click);
        let escape = status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE);
        let before = status_input_trace(&trace);
        let events = if escape_first { vec![escape, click] } else { vec![click, escape] };
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, events);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        assert!(selection_overlay_surface(&ctx, doc).is_none(), "actual local Escape wins regardless order");
        assert_eq!(status_input_trace(&trace), before, "no competing format or raw Escape input");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn selection_overlay_actual_mini_and_home_at_one_winner_both_orders() {
    use egui::accesskit::Action;
    for mini_first in [false, true] {
        let dir = TestDir::new("selection-overlay-competing-at");
        let (config, trace) = selection_overlay_drag_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("selection.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.active_tab = RibbonTab::Home;
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = selection_overlay_drag(&ctx, doc, &menu, &mut time, true);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual mini"));
        assert_eq!(surface.leaves.len(), 10);
        let mini = surface.leaves[0].accesskit_id();
        let home = tree
            .nodes
            .iter()
            .find_map(|(id, node)| {
                (node.label() == Some(i18n::t(command_spec(CommandId::Bold).label))
                    && !surface.leaves.iter().any(|leaf| leaf.accesskit_id() == *id)
                    && !node.is_disabled()
                    && node.supports_action(Action::Click))
                .then_some(*id)
            })
            .unwrap_or_else(|| panic!("actual Home Bold"));
        let mini_click = dux1a_at(mini, Action::Click);
        let home_click = dux1a_at(home, Action::Click);
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, if mini_first { vec![mini_click, home_click] } else { vec![home_click, mini_click] });
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let after = status_input_trace(&trace);
        let added = &after[before.len()..];
        assert!(added.len() <= 1 && added.iter().all(|row| row.starts_with("command|")), "at most one actual winner, no raw input: {added:?}");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn selection_overlay_actual_mini_at_with_genuine_new_canvas_press_and_matching_up() {
    use egui::accesskit::Action;
    for mini_first in [false, true] {
        let dir = TestDir::new("selection-overlay-native-transition");
        let (config, trace) = selection_overlay_drag_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("selection.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = selection_overlay_drag(&ctx, doc, &menu, &mut time, true);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual mini"));
        let canvas = ctx
            .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
            .unwrap_or_else(|| panic!("actual canvas"));
        let point = canvas.visible.left_bottom() + egui::vec2(48., -48.);
        assert!(!surface.rect.contains(point));
        let at = dux1a_at(surface.leaves[0].accesskit_id(), Action::Click);
        let press = status_input_button(point, true);
        let before = status_input_trace(&trace);
        let mut events = vec![egui::Event::PointerMoved(point)];
        if mini_first {
            events.extend([at, press]);
        } else {
            events.extend([press, at]);
        }
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, events);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_button(point, false)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let after = status_input_trace(&trace);
        let added = &after[before.len()..];
        assert!(
            !added.iter().any(|row| row.starts_with("command|")),
            "stale selected action cannot run across a genuine new native press: {added:?}"
        );
        assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_down|") && row.split('|').nth(6) == Some("0")).count(), 1);
        assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_up|") && row.split('|').nth(6) == Some("0")).count(), 1);
        assert!(!doc.canvas_primary_active() && doc.mini_selection_anchor().is_none());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

// Force a genuine egui discard, not a second manually constructed frame.
// Record actual raw and passive pre-Craft receipts at each app boundary.
fn selection_overlay_discard_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    width: f32,
    time: &mut f64,
    events: Vec<egui::Event>,
) -> Vec<(Vec<egui::Event>, bool)> {
    *time += 0.045;
    let height = if width <= 1100. { 800. } else { 1032. };
    let mut seen = Vec::new();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
        time: Some(*time),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let raw = ui.input(|i| i.events.clone());
        let escape = ActivationBatch::actual(doc, ctx).is_some_and(|batch| {
            !batch.overflow && batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::PlainEscape { pressed: true, repeat: false }))
        });
        let pass = ctx.current_pass_index();
        seen.push((raw, escape));
        if pass == 0 {
            ctx.request_discard("actual selection overlay owned input across discarded pass");
        }
        let _ = show_document(doc, ui, menu);
    });
    assert!(out.platform_output.num_completed_passes >= 2 && seen.len() >= 2, "actual discard occurred");
    assert!(
        seen.iter().skip(1).all(|(raw, _)| !raw.iter().any(|event| matches!(event, egui::Event::PointerButton { .. } | egui::Event::Key { .. }))),
        "egui discarded pass must not replay raw edges: {seen:?}"
    );
    out.textures_delta.clear();
    seen
}

#[test]
fn selection_overlay_actual_discard_preserves_retired_nonprimary_and_escape_release() {
    for button in [Some(egui::PointerButton::Secondary), Some(egui::PointerButton::Middle), None] {
        let dir = TestDir::new("selection-overlay-discard");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("context.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = open_selection_context(&ctx, doc, &menu, 1100., &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context"));
        let canvas =
            ctx.data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT))).unwrap_or_else(|| panic!("canvas"));
        let outside = canvas.visible.left_top() + egui::vec2(32., 32.);
        assert!(!surface.rect.contains(outside));
        let at_release = outside + egui::vec2(35., 0.);
        let edge = |pressed, pos| match button {
            Some(button) => egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE },
            None => status_input_key(egui::Key::Escape, pressed, egui::Modifiers::NONE),
        };
        let before = status_input_trace(&trace);
        let press = edge(true, outside);
        let witnessed = selection_overlay_discard_frame(&ctx, doc, &menu, 1100., &mut time, vec![egui::Event::PointerMoved(outside), press.clone()]);
        if button.is_some() {
            assert!(witnessed[0].0.contains(&press), "actual physical overlay-origin press");
        } else {
            assert!(witnessed[0].0.contains(&press) || witnessed[0].1, "actual raw or passive plain Escape down");
        }
        let route = ctx.data(|d| d.get_temp::<SelectionOverlayRoute>(SelectionOverlayInput::id(doc))).unwrap_or_else(|| panic!("actual route"));
        assert!(route.frame_dismiss && route.live.is_none());
        if let Some(button) = button {
            assert!(route.buttons[button as usize], "retired overlay matching nonprimary up tombstone survived discard");
        } else {
            assert!(route.keys.contains(&egui::Key::Escape), "retired Escape up tombstone survived discard");
        }
        assert_eq!(status_input_trace(&trace), before, "owned discard press did not reach document");
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![egui::Event::PointerMoved(at_release), edge(false, at_release)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        assert!(selection_overlay_surface(&ctx, doc).is_none(), "owned delayed secondary up cannot reopen stale popup");
        assert_eq!(status_input_trace(&trace), before, "delayed owned matching up over canvas stays inert");
        status_input_click(&ctx, doc, &menu, 1100., &mut time, outside);
        let after = status_input_trace(&trace);
        let added = &after[before.len()..];
        assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_down|") && row.split('|').nth(6) == Some("0")).count(), 1);
        assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_up|") && row.split('|').nth(6) == Some("0")).count(), 1);
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn selection_overlay_actual_discard_native_primary_matching_up_once() {
    let dir = TestDir::new("selection-overlay-native-discard");
    let (config, trace) = selection_overlay_drag_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("selection.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    let mut time = 0.;
    let end = selection_overlay_drag(&ctx, doc, &menu, &mut time, false);
    let before = status_input_trace(&trace);
    let release = status_input_button(end, false);
    let witnessed = selection_overlay_discard_frame(&ctx, doc, &menu, 1920., &mut time, vec![release.clone()]);
    assert!(witnessed[0].0.contains(&release), "actual genuine native primary up");
    assert!(!doc.canvas_primary_active());
    let after = status_input_trace(&trace);
    assert_eq!(
        after[before.len()..].iter().filter(|row| row.starts_with("mouse|button_up|") && row.split('|').nth(6) == Some("0")).count(),
        1,
        "raw matching native up exactly once across real discard"
    );
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let (start, _) = selection_overlay_drag_start_end(&ctx);
    let point = start + egui::vec2(0., 160.);
    let before = status_input_trace(&trace);
    status_input_click(&ctx, doc, &menu, 1920., &mut time, point);
    let after = status_input_trace(&trace);
    assert_eq!(after[before.len()..].iter().filter(|row| row.starts_with("mouse|button_down|") && row.split('|').nth(6) == Some("0")).count(), 1);
    assert_eq!(after[before.len()..].iter().filter(|row| row.starts_with("mouse|button_up|") && row.split('|').nth(6) == Some("0")).count(), 1);
    assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
}

#[test]
fn selection_overlay_actual_mini_grow_bold_and_context_format_positive_actions() {
    use egui::accesskit::Action;
    for (context, pointer, command) in
        [(false, true, CommandId::GrowFont), (false, false, CommandId::Bold), (true, true, CommandId::GrowFont), (true, false, CommandId::Bold)]
    {
        let dir = TestDir::new("selection-overlay-positive");
        let (config, trace) = selection_overlay_drag_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("selection.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.active_tab = RibbonTab::View;
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = selection_overlay_drag(&ctx, doc, &menu, &mut time, true);
        assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::Text);
        let tree =
            if context { open_selection_context(&ctx, doc, &menu, 1920., &mut time) } else { dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time) };
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("genuine selected overlay"));
        assert_eq!(surface.popup.is_some(), context);
        assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::Text, "selected callback state before actual action");
        let leaf = surface
            .leaves
            .iter()
            .copied()
            .find(|leaf| {
                tree.nodes
                    .iter()
                    .any(|(id, node)| *id == leaf.accesskit_id() && node.label() == Some(i18n::t(command_spec(command).label)) && !node.is_disabled())
            })
            .unwrap_or_else(|| panic!("genuine enabled {command:?}"));
        let before = status_input_trace(&trace);
        if pointer {
            let hit = ctx.widget_rect_last_pass(leaf).unwrap_or_else(|| panic!("actual hit")).interact_rect.center();
            if context {
                status_input_click(&ctx, doc, &menu, 1920., &mut time, hit);
            } else {
                let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(hit), status_input_button(hit, true)]);
                assert!(doc.mini_selection_anchor().is_some(), "actual mini-owned primary press must not retire its own selection evidence");
                assert!(selection_overlay_surface(&ctx, doc).is_some_and(|surface| surface.popup.is_none()));
                assert!(!doc.canvas_primary_active(), "overlay-owned Down must not become a canvas hold");
                assert_eq!(status_input_trace(&trace), before, "overlay press alone cannot send a native request");
                let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_button(hit, false)]);
            }
        } else {
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(leaf.accesskit_id(), Action::Click)]);
        }
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let after = status_input_trace(&trace);
        let added = &after[before.len()..];
        let expected = if command == CommandId::GrowFont { ".uno:Grow" } else { ".uno:Bold" };
        assert_eq!(added.len(), 1, "exactly one accepted format action, no raw input: {added:?}");
        assert!(added[0].starts_with(&format!("command||{expected}|")), "real command receipt: {added:?}");
        assert!(selection_overlay_surface(&ctx, doc).is_none(), "chosen actual action retires selection chrome");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn selection_overlay_actual_nonmodal_key_retirement_delayed_space_enter_up_and_fresh_canvas() {
    use egui::accesskit::Action;
    for context in [false, true] {
        for key in [egui::Key::Space, egui::Key::Enter] {
            let dir = TestDir::new("selection-overlay-split-key");
            let (config, trace) = selection_overlay_drag_config(&dir);
            let mut ws = Workspace::new(None, Some(config));
            let source = dir.user_doc("selection.odt", source_bytes());
            let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
            let menu = ws.window_menu();
            let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
            doc.active_tab = RibbonTab::View;
            let ctx = dux1a_context();
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
            let mut time = 0.;
            let _ = selection_overlay_drag(&ctx, doc, &menu, &mut time, true);
            if context {
                let _ = open_selection_context(&ctx, doc, &menu, 1920., &mut time);
            }
            let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual selection overlay"));
            let leaf = surface.leaves[0].accesskit_id(); // actual Grow, nonmodal formatting
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(leaf, Action::Focus)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
            assert_eq!(tree.focus, leaf, "actual scoped focused formatting leaf");
            let before = status_input_trace(&trace);
            // One real physical keydown only; witness its pre-Craft receipt
            // before the actual document shell, not a fabricated activation.
            time += 0.045;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(time),
                events: vec![status_input_key(key, true, egui::Modifiers::NONE)],
                ..Default::default()
            };
            let mut witnessed = false;
            let mut output = ctx.run_ui(input, |ui| {
                witnessed |= ActivationBatch::actual(doc, &ctx).is_some_and(|batch| {
                    !batch.overflow
                        && batch
                            .edges
                            .iter()
                            .any(|edge| matches!(edge, ActivationEdge::Key { key: actual, pressed: true, plain: true } if *actual == key))
                        && !batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::LiteralSpace))
                });
                let _ = show_document(doc, ui, &menu);
            });
            output.textures_delta.clear();
            assert!(witnessed, "actual down-only pre-Craft activation witness");
            let after = status_input_trace(&trace);
            assert_eq!(after.len(), before.len() + 1, "one nonmodal actual format receipt on keydown: {:?}", &after[before.len()..]);
            assert!(after.last().is_some_and(|row| row.starts_with("command||.uno:Grow|")));
            assert!(selection_overlay_surface(&ctx, doc).is_none(), "chosen formatting has retired overlay");
            let route = ctx.data(|d| d.get_temp::<SelectionOverlayRoute>(SelectionOverlayInput::id(doc))).unwrap_or_else(|| panic!("actual route"));
            assert!(route.keys.contains(&key));
            assert_eq!(route.pending_space.is_some(), key == egui::Key::Space);
            // One idle redraw cannot erase an accepted pending companion.
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, Vec::new());
            if key == egui::Key::Space {
                let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::Text(" ".into())]);
                assert_eq!(status_input_trace(&trace), after, "actual delayed one literal after retired format action cannot edit document");
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(key, false, egui::Modifiers::NONE)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
            assert_eq!(status_input_trace(&trace), after, "matching retired overlay key-up stays inert");
            let route = ctx.data(|d| d.get_temp::<SelectionOverlayRoute>(SelectionOverlayInput::id(doc))).unwrap_or_default();
            assert!(route.pending_space.is_none(), "one companion only, no persistent future text owner");
            let (start, _) = selection_overlay_drag_start_end(&ctx);
            let point = start + egui::vec2(0., 160.);
            status_input_click(&ctx, doc, &menu, 1920., &mut time, point);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
            let before = status_input_trace(&trace);
            let _ = dux1b_frame(
                &ctx,
                doc,
                &menu,
                1920.,
                &mut time,
                vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
            );
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
            let after = status_input_trace(&trace);
            assert_eq!(
                &after[before.len()..],
                ["ext_text_input|input|||| ||", "ext_text_input|end||||||"],
                "fresh true canvas literal retains actual editor input"
            );
            assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        }
    }
}

#[test]
fn selection_overlay_actual_craft_stripped_companion_spends_grant_and_expiry() {
    use egui::accesskit::Action;
    for strip in [true, false] {
        let dir = TestDir::new("selection-overlay-one-shot");
        let (config, trace) = selection_overlay_drag_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("selection.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.active_tab = RibbonTab::View;
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = selection_overlay_drag(&ctx, doc, &menu, &mut time, true);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual mini"));
        let leaf = surface.leaves[0].accesskit_id(); // actual nonmodal Grow
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(leaf, Action::Focus)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        assert_eq!(tree.focus, leaf);
        let before = status_input_trace(&trace);
        time += 0.045;
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
        let input = egui::RawInput {
            screen_rect: Some(viewport),
            time: Some(time),
            events: vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)],
            ..Default::default()
        };
        let mut capture_owner = None;
        let mut output = ctx.run_ui(input, |ui| {
            let _ = show_document(doc, ui, &menu);
            if strip {
                // Diagnostic-only *real installed Craft* capture for exactly
                // the next input. Unlike a fake raw-event filter this exercises
                // pinned keys/route::withdraw_taken and its actual claim.
                let canvas = ctx
                    .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
                    .unwrap_or_else(|| panic!("actual canvas"));
                capture_owner = Some(canvas.id);
                pho_ui::runtime::keys::capture(&ctx, canvas.id, "Space".parse().unwrap_or_else(|_| panic!("plain Space chord")));
            }
        });
        output.textures_delta.clear();
        let after = status_input_trace(&trace);
        assert_eq!(after.len(), before.len() + 1);
        assert!(after.last().is_some_and(|row| row.starts_with("command||.uno:Grow|")));
        let route = ctx.data(|d| d.get_temp::<SelectionOverlayRoute>(SelectionOverlayInput::id(doc))).unwrap_or_default();
        assert!(
            route.pending_space.is_some() && route.keys.contains(&egui::Key::Space) && route.live.is_none(),
            "actual accepted retired Space grant"
        );
        if strip {
            time += 0.045;
            let input = egui::RawInput {
                screen_rect: Some(viewport),
                time: Some(time),
                events: vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
                ..Default::default()
            };
            let mut pre_literal = false;
            let mut raw_literal = false;
            let mut claimed = false;
            let mut output = ctx.run_ui(input, |ui| {
                pre_literal |= ActivationBatch::actual(doc, &ctx).is_some_and(|batch| {
                    !batch.overflow
                        && matches!(
                            batch.edges.as_slice(),
                            [ActivationEdge::Key { key: egui::Key::Space, pressed: true, plain: true }, ActivationEdge::LiteralSpace]
                        )
                });
                raw_literal |= ui.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::Text(text) if text == " ")));
                claimed |= pho_ui::runtime::keys::take_claimed(
                    &ctx,
                    capture_owner.unwrap_or_else(|| panic!("actual capture owner")),
                    "Space".parse().unwrap_or_else(|_| panic!("plain Space chord")),
                );
                let _ = show_document(doc, ui, &menu);
                // Do not renew the diagnostic capture.
            });
            output.textures_delta.clear();
            assert!(
                pre_literal && !raw_literal && claimed,
                "actual pinned Craft stripped the exact pre-Craft literal: pre={pre_literal} raw={raw_literal} claim={claimed}"
            );
            assert_eq!(status_input_trace(&trace), after);
        } else {
            // Expire by real input time with no foreign focus or physical
            // event, while the original key generation is still held.
            time += 0.30;
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, Vec::new());
        }
        let route = ctx.data(|d| d.get_temp::<SelectionOverlayRoute>(SelectionOverlayInput::id(doc))).unwrap_or_default();
        assert!(route.pending_space.is_none(), "first stripped receipt or bounded expiry spent grant before next literal");
        assert!(route.keys.contains(&egui::Key::Space), "key tombstone remains independent of literal grant");
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, Vec::new());
        time += 0.045;
        let input =
            egui::RawInput { screen_rect: Some(viewport), time: Some(time), events: vec![egui::Event::Text(" ".into())], ..Default::default() };
        let mut raw_next = false;
        let mut output = ctx.run_ui(input, |ui| {
            raw_next |= ui.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::Text(text) if text == " ")));
            let _ = show_document(doc, ui, &menu);
        });
        output.textures_delta.clear();
        assert!(raw_next, "next independent literal really reached app after spent grant");
        assert_eq!(
            &status_input_trace(&trace)[after.len()..],
            ["ext_text_input|input|||| ||", "ext_text_input|end||||||"],
            "next literal cannot be captured by retired grant"
        );
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        let (start, _) = selection_overlay_drag_start_end(&ctx);
        status_input_click(&ctx, doc, &menu, 1920., &mut time, start + egui::vec2(0., 160.));
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::Text(" ".into())]);
        assert_eq!(
            &status_input_trace(&trace)[before.len()..],
            ["ext_text_input|input|||| ||", "ext_text_input|end||||||"],
            "fresh true canvas boundary remains positive"
        );
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn selection_overlay_pure_pre_only_literal_spends_one_shot_without_raw() {
    // Diagnostic receipt shape only: pinned Craft can withdraw associated
    // physical-key text, but a lone blank is not a key chord in this runtime.
    // The one-shot algorithm must also fail closed if a future host supplies
    // pre-only literal metadata, without pretending this was observed live.
    let batch = ActivationBatch { frame: 1, pass: 1, edges: vec![ActivationEdge::LiteralSpace], ..Default::default() };
    let mut owned = [];
    assert!(!SelectionOverlaySpace::map_literal(&batch, &[], &mut owned));
    let events = [egui::Event::Text(" ".into()), egui::Event::Text(" ".into())];
    let batch = ActivationBatch::capture(2, 2, &events);
    let mut owned = [false; 2];
    assert!(!SelectionOverlaySpace::map_literal(&batch, &events, &mut owned));
    assert_eq!(owned, [true, false], "one companion only, second literal stays independent");
}

#[test]
fn selection_overlay_actual_context_raw_enter_with_distinct_at_is_not_a_double_action() {
    use egui::accesskit::Action;
    for enter_first in [false, true] {
        let dir = TestDir::new("selection-overlay-context-enter-at");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("context.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = open_selection_context(&ctx, doc, &menu, 1100., &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context"));
        let grow = surface.leaves[0].accesskit_id();
        let bold = surface.leaves[3].accesskit_id();
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(grow, Action::Focus)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        assert_eq!(tree.focus, grow);
        let before = status_input_trace(&trace);
        let enter = status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE);
        let at = dux1a_at(bold, Action::Click);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, if enter_first { vec![enter, at] } else { vec![at, enter] });
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        assert_eq!(status_input_trace(&trace), before, "distinct context raw Enter and AT are ambiguous, no command/raw");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }
}

// Actual fake bridge receipts mirror the observed native ordering: changed
// primary Move accepts without text, the next PaintTile drains the callback.
// All modes retain real native request handling rather than setting mini state.
fn mini_passive_paint_fixture(dir: &TestDir, mode: &str) -> (EngineConfig, PathBuf) {
    let (config, trace) = status_input_trace_config(dir);
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
    let state = "selected_text = \"fake\"";
    let mouse = "    elif mtype == \"mouse\":\n";
    let paint = "    elif mtype == \"paint_tile\":\n";
    let command = "        command = message.get(\"command\")";
    let tile_mode = "\"tile_mode\": 1, \"byte_len\": width * height * 4";
    for marker in [state, mouse, paint, command, tile_mode] {
        assert_eq!(script.matches(marker).count(), 1, "fixture marker {marker}");
    }
    let setup = format!(
        "{state}\nmini_mode={mode:?}\nmini_initial=True\nmini_start=None\nmini_last=None\nmini_pending=None\nmini_late=False\nmini_moves=0"
    );
    let mouse_hook = r#"    elif mtype == "mouse":
        if message.get("button") == 0:
            point=(message.get("x"),message.get("y"))
            event=message.get("event")
            if event=="button_down":
                mini_start=point
                mini_last=point
                if mini_mode=="rearm" and point[0]==100:
                    mini_pending=None
                    selected_text=""
                    send({"type":"callback","kind":"LOK_CALLBACK_TEXT_SELECTION","payload":""},kind=2)
            elif event=="move" and mini_start is not None and point!=mini_last:
                mini_last=point
                if abs(point[0]-mini_start[0])>30 and mini_pending is None:
                    left=min(point[0],mini_start[0])
                    width=abs(point[0]-mini_start[0])
                    mini_moves+=1
                    if mini_mode!="later-empty" or mini_moves==1:
                        mini_pending=f"{left},{point[1]},{width},330"
                    selected_text="pointer selection"
            elif event=="button_up":
                mini_start=None
                mini_last=None
"#;
    let paint_hook = r#"    elif mtype == "paint_tile":
        mini_invalid=False
        if mini_initial:
            mini_initial=False
            selected_text=""
            send({"type":"callback","kind":"LOK_CALLBACK_TEXT_SELECTION","payload":""},kind=2)
        if mini_pending is not None:
            if mini_mode=="late" and not mini_late:
                mini_late=True
            else:
                payload=mini_pending
                mini_pending=None
                if mini_mode=="empty":
                    payload=""
                if mini_mode=="partial":
                    payload += "; malformed"
                if mini_mode=="graphic-empty":
                    send({"type":"callback","kind":"LOK_CALLBACK_GRAPHIC_SELECTION","payload":""},kind=2)
                send({"type":"callback","kind":"LOK_CALLBACK_TEXT_SELECTION","payload":payload},kind=2)
                if mini_mode=="double":
                    send({"type":"callback","kind":"LOK_CALLBACK_TEXT_SELECTION","payload":"100,200,301,40"},kind=2)
                if mini_mode=="invalid":
                    mini_invalid=True
"#;
    let command_hook = r#"        command = message.get("command")
        if mini_mode in ("old-command","rearm") and command==".uno:ExecuteSearch":
            mini_pending="100,200,300,40""#;
    let script = script
        .replace(state, &setup)
        .replace(mouse, mouse_hook)
        .replace(paint, paint_hook)
        .replace(command, command_hook)
        .replace(tile_mode, "\"tile_mode\": 99 if mini_invalid else 1, \"byte_len\": width * height * 4");
    fs::write(&bridge, script).unwrap_or_else(|e| panic!("{e}"));
    (config, trace)
}

#[test]
fn mini_passive_actual_bridge_immediate_paint_and_stale_requests() {
    for mode in ["normal", "empty", "partial", "double", "graphic-empty", "invalid", "late", "old-command", "old-pointer", "same-point", "state", "rearm", "later-empty", "different-up"] {
        let dir = TestDir::new("mini-passive-actual-bridge");
        let (config, trace) = mini_passive_paint_fixture(&dir, mode);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("mini-passive.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.refresh_tiles().unwrap_or_else(|e| panic!("{mode}: {e}"));
        assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::None, "{mode}: genuine initial empty receipt");
        if matches!(mode, "old-command" | "rearm") {
            doc.send_command(".uno:ExecuteSearch", None).unwrap_or_else(|e| panic!("{e}"));
        }
        if mode == "rearm" {
            for event in [MouseEventKind::ButtonDown, MouseEventKind::ButtonUp] {
                doc.send_canvas_primary(event, 100, 100, 0).unwrap_or_else(|e| panic!("{e}"));
            }
        }
        if mode == "old-pointer" {
            doc.send_canvas_primary(MouseEventKind::ButtonDown, 100, 200, 0).unwrap_or_else(|e| panic!("{e}"));
            doc.send_canvas_primary(MouseEventKind::Move, 300, 200, 0).unwrap_or_else(|e| panic!("{e}"));
            doc.cancel_canvas_primary().unwrap_or_else(|e| panic!("{e}"));
        }
        doc.send_canvas_primary(MouseEventKind::ButtonDown, 200, 250, 0).unwrap_or_else(|e| panic!("{e}"));
        doc.send_canvas_primary(MouseEventKind::Move, 500, 250, 0).unwrap_or_else(|e| panic!("{e}"));
        if mode == "same-point" {
            doc.send_canvas_primary(MouseEventKind::Move, 500, 250, 0).unwrap_or_else(|e| panic!("{e}"));
        }
        if mode == "state" {
            let _ = doc.selected_text().unwrap_or_else(|e| panic!("{e}"));
        }
        let paint = doc.refresh_tiles();
        if mode == "invalid" {
            assert!(paint.is_err(), "actual invalid tile reply must not qualify");
        } else {
            assert!(paint.is_ok(), "{mode}: {paint:?}");
        }
        assert!(doc.canvas_primary_active() && doc.mini_selection_anchor().is_none(), "no mini until matching Up");
        if mode == "later-empty" {
            doc.send_canvas_primary(MouseEventKind::Move, 650, 250, 0).unwrap_or_else(|e| panic!("{e}"));
            doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
        }
        let up_x = if matches!(mode, "later-empty" | "different-up") { 650 } else { 500 };
        doc.send_canvas_primary(MouseEventKind::ButtonUp, up_x, 250, 0).unwrap_or_else(|e| panic!("{e}"));
        assert!(!doc.canvas_primary_active(), "{mode}: native generation matched");
        assert_eq!(doc.mini_selection_anchor().is_some(), matches!(mode, "normal" | "rearm"), "{mode}: exact presentation outcome");
        if mode != "empty" {
            assert_eq!(doc.clipboard_selection, ClipboardSelectionVisual::Text, "{mode}: ordinary selection classification unchanged");
            assert!(!doc.selection_rectangles.is_empty(), "{mode}: ordinary visual geometry remains");
        }
        assert!(status_input_trace(&trace).iter().any(|row| row.starts_with("mouse|button_up|")));
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn mini_passive_actual_split_canvas_and_competing_key_matching_release() {
    for competing in [false, true] {
        let dir = TestDir::new("mini-passive-actual-split");
        let (config, trace) = mini_passive_paint_fixture(&dir, "normal");
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("mini-passive-split.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let (start, end) = selection_overlay_drag_start_end(&ctx);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(start), status_input_button(start, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(end)]);
        assert!(doc.canvas_primary_active() && doc.mini_selection_anchor().is_none());
        let before = status_input_trace(&trace).len();
        let mut release = vec![status_input_button(end, false)];
        if competing {
            release.insert(0, dux1a_key(egui::Key::ArrowLeft, egui::Modifiers::NONE));
        }
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, release);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let after = status_input_trace(&trace);
        assert_eq!(after[before..].iter().filter(|row| row.starts_with("mouse|button_up|")).count(), 1);
        assert!(!doc.canvas_primary_active());
        assert_eq!(doc.mini_selection_anchor().is_some(), !competing);
        assert_eq!(selection_overlay_surface(&ctx, doc).is_some_and(|surface| surface.popup.is_none()), !competing);
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }
}

#[test]
fn mini_passive_actual_precraft_stripped_key_and_literal_retire_matching_release() {
    let dir = TestDir::new("mini-passive-stripped");
    let (config, trace) = mini_passive_paint_fixture(&dir, "normal");
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("mini-passive-stripped.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    let mut time = 0.;
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let (start, end) = selection_overlay_drag_start_end(&ctx);
    // Real initial caret focus; no forced focus or mini state.
    status_input_click(&ctx, doc, &menu, 1920., &mut time, start + egui::vec2(0., 160.));
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(start), status_input_button(start, true)]);
    time += 0.045;
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
    let mut capture_owner = None;
    let mut output = ctx.run_ui(
        egui::RawInput { screen_rect: Some(viewport), time: Some(time), events: vec![egui::Event::PointerMoved(end)], ..Default::default() },
        |ui| {
            let _ = show_document(doc, ui, &menu);
            let canvas = ctx
                .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
                .unwrap_or_else(|| panic!("actual canvas"));
            capture_owner = Some(canvas.id);
            // Real installed pinned Craft capture, not a synthetic raw filter.
            pho_ui::runtime::keys::capture(&ctx, canvas.id, "Space".parse().unwrap_or_else(|_| panic!("plain Space chord")));
        },
    );
    output.textures_delta.clear();
    assert!(doc.canvas_primary_active() && doc.mini_selection_anchor().is_none());
    let before = status_input_trace(&trace).len();
    time += 0.045;
    let mut pre = false;
    let mut raw_competing = false;
    let mut raw_up = false;
    let mut claimed = false;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            time: Some(time),
            events: vec![
                status_input_key(egui::Key::Space, true, egui::Modifiers::NONE),
                egui::Event::Text(" ".into()),
                status_input_button(end, false),
            ],
            ..Default::default()
        },
        |ui| {
            pre |= ActivationBatch::actual(doc, &ctx).is_some_and(|batch| {
                !batch.overflow
                    && batch.mini_primary
                    && batch.mini_competing
                    && batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::LiteralSpace))
            });
            raw_competing |= ui.input(|input| input.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key: egui::Key::Space, .. })
                    || matches!(event, egui::Event::Text(text) if text == " ")
            }));
            raw_up |= ui.input(|input| input.events.iter().any(|event| {
                matches!(event, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. })
            }));
            claimed |= pho_ui::runtime::keys::take_claimed(
                &ctx,
                capture_owner.unwrap_or_else(|| panic!("actual capture owner")),
                "Space".parse().unwrap_or_else(|_| panic!("plain Space chord")),
            );
            let _ = show_document(doc, ui, &menu);
        },
    );
    output.textures_delta.clear();
    assert!(pre && claimed && !raw_competing && raw_up, "installed Craft stripped competitor but retained primary Up");
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let after = status_input_trace(&trace);
    let added = &after[before..];
    assert_eq!(added.iter().filter(|row| row.starts_with("mouse|button_up|")).count(), 1);
    assert!(!added.iter().any(|row| row.starts_with("key|") || row.starts_with("ext_text_input|")), "no stripped competitor replay");
    assert!(!doc.canvas_primary_active() && doc.mini_selection_anchor().is_none());
    assert!(selection_overlay_surface(&ctx, doc).is_none());
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
}

#[test]
fn mini_passive_installed_missing_or_stale_receipt_only_fences_new_path() {
    for mode in ["missing", "stale", "valid", "missing-primary"] {
        let dir = TestDir::new("mini-passive-installed-receipt");
        let (config, trace) =
            if mode == "missing-primary" { selection_overlay_drag_config(&dir) } else { mini_passive_paint_fixture(&dir, "normal") };
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("mini-passive-receipt.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        assert!(ctx.plugin_opt::<CommandActivationPreInput>().is_some(), "real installed runtime");
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let mut time = 0.;
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let (start, end) = selection_overlay_drag_start_end(&ctx);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(start), status_input_button(start, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(end)]);
        assert!(doc.canvas_primary_active());
        let before = status_input_trace(&trace).len();
        time += 0.045;
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
        let mut actual_receipt = false;
        let mut absent_receipt = false;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                time: Some(time),
                events: vec![status_input_button(end, false)],
                ..Default::default()
            },
            |ui| {
                actual_receipt |= ActivationBatch::actual(doc, &ctx).is_some();
                let key = ActivationBatch::id(doc.viewport_id);
                // Test-only withdrawal/staleness of an actually installed
                // receipt, not a forged selection or input replay.
                if matches!(mode, "missing" | "missing-primary") {
                    ctx.data_mut(|data| data.remove::<ActivationBatch>(key));
                } else if mode == "stale"
                    && let Some(mut actual) = ActivationBatch::actual(doc, &ctx)
                {
                    actual.pass = actual.pass.wrapping_add(1);
                    ctx.data_mut(|data| data.insert_temp(key, actual));
                }
                absent_receipt |= ActivationBatch::actual(doc, &ctx).is_none();
                let _ = show_document(doc, ui, &menu);
            },
        );
        output.textures_delta.clear();
        assert!(actual_receipt, "actual pre-input receipt existed before test withdrawal");
        assert_eq!(absent_receipt, mode != "valid");
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        assert!(!doc.canvas_primary_active());
        assert_eq!(status_input_trace(&trace)[before..].iter().filter(|row| row.starts_with("mouse|button_up|")).count(), 1);
        let expected = matches!(mode, "valid" | "missing-primary");
        assert_eq!(doc.mini_selection_anchor().is_some(), expected, "{mode}: old primary path unaffected");
        assert_eq!(selection_overlay_surface(&ctx, doc).is_some_and(|surface| surface.popup.is_none()), expected);
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }
}
