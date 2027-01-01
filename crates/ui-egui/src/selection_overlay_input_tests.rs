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
                        assert!(tool_hits.windows(2).all(|pair| pair[0].right() <= pair[1].left() + 0.05));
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
            status_input_click(&ctx, doc, &menu, 1920., &mut time, hit);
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
    let batch = ActivationBatch { frame: 1, pass: 1, edges: vec![ActivationEdge::LiteralSpace], overflow: false };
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
