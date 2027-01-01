// Viewport navigation may request missing visible tile pixels, but never
// document input, caret commands, State, Save or unnecessary geometry probes.
fn page_navigation_nonpaint_requests(trace: &Path) -> Vec<String> {
    fs::read_to_string(trace)
        .unwrap_or_else(|e| panic!("trace: {e}"))
        .lines()
        .filter(|line| !line.starts_with("paint_tile|"))
        .map(str::to_owned)
        .collect()
}

fn page_view_node(tree: &egui::accesskit::TreeUpdate, ordinal: usize) -> (egui::accesskit::NodeId, egui::Rect, bool) {
    let ordinal = ordinal.to_string();
    let plain = i18n::tf("View page {page}", &[("page", &ordinal)]);
    let visible = i18n::tf("View page {page} (in view)", &[("page", &ordinal)]);
    let mut nodes = tree.nodes.iter().filter_map(|(id, n)| {
        let label = n.label()?;
        if n.role() != egui::accesskit::Role::Button || (label != plain && label != visible) {
            return None;
        }
        assert!(n.supports_action(egui::accesskit::Action::Click) && !n.is_disabled(), "real page row action");
        let b = n.bounds()?;
        Some((*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)), label == visible))
    });
    let row = nodes.next().unwrap_or_else(|| panic!("actual page row {ordinal}"));
    assert!(nodes.next().is_none(), "unique actual page row {ordinal}");
    row
}

#[test]
fn page_view_actual_panes_pointer_keyboard_at_and_manual_fit_scroll_only() {
    use egui::accesskit::Action;
    let dir = TestDir::new("page-view-local-only");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("page-view.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    for (lang, theme_name, width, height, dpi) in
        [("en", "white", 640., 480., 1.), ("vi", "black", 1100., 800., 1.25), ("en", "white", 1920., 1032., 1.5)]
    {
        assert!(i18n::set_language(lang));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some(theme_name), true);
        let dims = egui::vec2(width, height);
        let mut time = 0.;
        doc.close_find();
        doc.nav_open = false;
        doc.nav_show_pages = false;
        doc.reset_zoom();
        doc.active_tab = RibbonTab::View;
        // Prior actual caret callback/state and selection remain distinct from the viewport.
        doc.page_number = Some(1);
        doc.caret_position = Some((1000, 1000));
        doc.send_command(".uno:TestGeometrySelection", None).unwrap_or_else(|e| panic!("{e}"));
        let selection = doc.selected_text().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(selection.as_deref(), Some("selected heading"));
        let settle = |doc: &mut DocumentWindow, time: &mut f64| {
            for _ in 0..2 {
                let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, time, vec![]);
            }
            dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dims, dpi, time, vec![]))
        };
        let _ = settle(doc, &mut time);
        let before = page_navigation_nonpaint_requests(&trace);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::F, true, egui::Modifiers::COMMAND)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::F, false, egui::Modifiers::COMMAND)]);
        assert!(doc.find_open);
        let tree = settle(doc, &mut time);
        let (tab, _) = dux1b_named_node(&tree, "Pages").unwrap_or_else(|| panic!("actual Find Pages tab"));
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(tab, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert_eq!(doc.find_pane_tab, FindPaneTab::Pages);
        let (first, first_rect, first_visible) = page_view_node(&tree, 1);
        let (third, _, third_visible) = page_view_node(&tree, 3);
        assert!(first_visible && !third_visible, "actual initial viewport {width}");
        let left = ctx.data(|d| d.get_temp::<WorkspacePaneRoute>(WorkspacePaneRoute::id(doc))).unwrap_or_default().strips[0].0;
        assert!(left.contains_rect(first_rect));
        let initial_scroll = doc.canvas_scroll_offset;
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(third, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert!(doc.canvas_scroll_offset.y > initial_scroll.y + 100.0 && doc.viewport_visible_pages.contains(&2));
        assert!(page_view_node(&tree, 3).2 && !page_view_node(&tree, 1).2);
        assert_eq!(doc.zoom, 1.0, "manual zoom unchanged");
        // Actual pointer row activation must not leak a raw press/up.
        let pos = page_view_node(&tree, 1).1.center();
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_button(pos, false)]);
        let tree = settle(doc, &mut time);
        assert!(page_view_node(&tree, 1).2 && !page_view_node(&tree, 3).2);
        assert_eq!(page_view_node(&tree, 1).0, first, "row identity stable across scroll");
        // Actual pointer activation itself must acquire the row's focus.
        // Before the native fix it left the frame focused and Shift+Tab
        // could enter the canvas, where Space replaced the real selection.
        assert_eq!(tree.focus, first, "pointer row focus acquired without synthetic AT Focus");
        // Actual Tab advances to next row; Space may carry a text event in
        // the same frame and must never edit the document.
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Tab, true, egui::Modifiers::NONE)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Tab, false, egui::Modifiers::NONE)]);
        let tree = settle(doc, &mut time);
        let (second, _, _) = page_view_node(&tree, 2);
        assert_eq!(tree.focus, second, "actual Tab row traversal");
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dims,
            dpi,
            &mut time,
            vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
        );
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        let tree = settle(doc, &mut time);
        assert!(page_view_node(&tree, 2).2 && doc.viewport_visible_pages.contains(&1), "Space displays real page");
        if width > 640.0 {
            // Reproduce the native failure's exact reverse traversal from
            // a clicked, previously non-focused third row.
            let (third, rect, _) = page_view_node(&tree, 3);
            let pos = rect.center();
            let _ =
                status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_button(pos, false)]);
            let tree = settle(doc, &mut time);
            assert_eq!(tree.focus, third);
            let shift = egui::Modifiers::SHIFT;
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Tab, true, shift)]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Tab, false, shift)]);
            let tree = settle(doc, &mut time);
            assert_eq!(tree.focus, page_view_node(&tree, 2).0, "real pointer then Shift+Tab stays in pane");
            let _ =
                status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)]);
            // Native Text can arrive in a distinct frame after the key event.
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![egui::Event::Text(" ".into())]);
            let _ =
                status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
            let tree = settle(doc, &mut time);
            assert!(page_view_node(&tree, 2).2);
        }
        let tree = settle(doc, &mut time);
        let (third, _, _) = page_view_node(&tree, 3);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(third, Action::Focus)]);
        let tree = settle(doc, &mut time);
        assert_eq!(tree.focus, third);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        let tree = settle(doc, &mut time);
        assert!(page_view_node(&tree, 3).2);
        assert_eq!(doc.page_number, Some(1));
        assert_eq!(doc.caret_position, Some((1000, 1000)));
        assert!(!doc.is_dirty());
        // Preserve the active fit mode but retarget the actual chosen sheet.
        doc.set_zoom_preset(ZoomPreset::WholePage);
        let tree = settle(doc, &mut time);
        let (first, _, _) = page_view_node(&tree, 1);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(first, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert_eq!(doc.zoom_target_page, 0);
        assert_eq!(doc.zoom_preset, Some(ZoomPreset::WholePage));
        assert!(page_view_node(&tree, 1).2);
        doc.set_zoom_preset(ZoomPreset::PageWidth);
        let tree = settle(doc, &mut time);
        let portrait_zoom = doc.zoom;
        let second = page_view_node(&tree, 2).0;
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(second, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert_eq!(doc.zoom_target_page, 1);
        assert_eq!(doc.zoom_preset, Some(ZoomPreset::PageWidth));
        assert!(doc.zoom < portrait_zoom && page_view_node(&tree, 2).2);
        // When all physical pages are visible, do not fabricate one current or selected row.
        doc.clear_zoom_preset();
        doc.zoom = 0.1;
        let tree = settle(doc, &mut time);
        let (third, _, _) = page_view_node(&tree, 3);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(third, Action::Click)]);
        let tree = settle(doc, &mut time);
        if width > 640.0 {
            assert_eq!(doc.viewport_visible_pages, vec![0, 1, 2]);
            assert!((1..=3).all(|n| page_view_node(&tree, n).2));
        } else {
            assert!(page_view_node(&tree, 3).2);
        }
        assert_eq!(doc.zoom, 0.1);
        assert_eq!(page_navigation_nonpaint_requests(&trace), before, "Find Pages actions issue zero non-paint engine requests at {width}");
        assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("{e}")), selection);
        doc.close_find();
        doc.reset_zoom();
        // Existing View Headings opening may perform its established read-only
        // outline extraction; the Pages switch/rows/reopen are local only.
        doc.toggle_navigation_pane().unwrap_or_else(|e| panic!("{e}"));
        paint_if_needed(doc);
        let tree = settle(doc, &mut time);
        let before = page_navigation_nonpaint_requests(&trace);
        let (tab, _) = dux1b_named_node(&tree, "Pages").unwrap_or_else(|| panic!("actual View navigation Pages tab"));
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(tab, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert!(doc.nav_show_pages);
        let (third, _, _) = page_view_node(&tree, 3);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![dux1a_at(third, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert!(page_view_node(&tree, 3).2);
        doc.toggle_navigation_pane().unwrap_or_else(|e| panic!("{e}"));
        doc.toggle_navigation_pane().unwrap_or_else(|e| panic!("{e}"));
        let tree = settle(doc, &mut time);
        assert!(doc.nav_show_pages && page_view_node(&tree, 3).2);
        assert_eq!(page_navigation_nonpaint_requests(&trace), before, "View Pages actions/reopen issue zero non-paint engine requests at {width}");
        assert!(!doc.is_dirty());
        if width == 1920.0 {
            // A genuine new canvas click must release pane focus and allow
            // actual raw text input (no blanket keyboard suppression).
            let output = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![]);
            let (atlas, clip) = status_actual_atlas_shape(&output, doc);
            let pos = atlas.intersect(clip).center();
            let prior = status_input_trace(&trace).len();
            let _ =
                status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![status_input_button(pos, false)]);
            let tree = settle(doc, &mut time);
            let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas")).0;
            assert_eq!(tree.focus, canvas);
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, dpi, &mut time, vec![egui::Event::Text("z".into())]);
            let rows = status_input_trace(&trace);
            assert!(rows[prior..].iter().any(|row| row.starts_with("ext_text_input|") && row.contains("|z|")), "fresh genuine canvas text owned");
            assert!(doc.is_dirty());
        }
    }
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn page_view_competing_actual_rows_fail_closed_in_both_panes() {
    use egui::accesskit::Action;
    let dir = TestDir::new("page-view-competing");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("competing.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let dims = egui::vec2(1100., 800.);
    let mut time = 0.;
    let settle = |doc: &mut DocumentWindow, time: &mut f64| {
        for _ in 0..2 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]);
        }
        dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]))
    };
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    for find in [false, true] {
        doc.close_find();
        doc.nav_open = !find;
        doc.nav_show_pages = true;
        if find {
            doc.open_find(false);
            doc.find_pane_tab = FindPaneTab::Pages;
        }
        for preset in [false, true] {
            doc.reset_zoom();
            let tree = settle(doc, &mut time);
            let first = page_view_node(&tree, 1).0;
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(first, Action::Click)]);
            let _ = settle(doc, &mut time);
            if preset {
                doc.set_zoom_preset(ZoomPreset::PageWidth);
            }
            let tree = settle(doc, &mut time);
            let scroll = doc.canvas_scroll_offset;
            let zoom = doc.zoom;
            let target = doc.zoom_target_page;
            let before = page_navigation_nonpaint_requests(&trace);
            for reverse in [false, true] {
                let second = page_view_node(&tree, 2).0;
                let third = page_view_node(&tree, 3).0;
                let rows = if reverse { [third, second] } else { [second, third] };
                let events = rows.into_iter().map(|row| dux1a_at(row, Action::Click)).collect();
                let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, events);
                let _ = settle(doc, &mut time);
                assert_eq!(doc.canvas_scroll_offset, scroll, "competing page targets must not scroll");
                assert_eq!(doc.zoom, zoom);
                assert_eq!(doc.zoom_target_page, target);
                assert_eq!(page_navigation_nonpaint_requests(&trace), before);
            }
            // A fresh single target is still executable, including duplicate
            // requests for the same genuine leaf in one pass.
            let third = page_view_node(&tree, 3).0;
            let _ =
                status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(third, Action::Click), dux1a_at(third, Action::Click)]);
            let tree = settle(doc, &mut time);
            assert!(page_view_node(&tree, 3).2 && doc.canvas_scroll_offset.y > scroll.y);
            assert_eq!(page_navigation_nonpaint_requests(&trace), before);
        }
    }
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn page_view_find_intent_precedes_competing_rows_and_stale_nav() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("page-view-find-precedence");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("precedence.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let dims = egui::vec2(1100., 800.);
    let mut time = 0.;
    let settle = |doc: &mut DocumentWindow, time: &mut f64| {
        for _ in 0..2 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]);
        }
        dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]))
    };
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    doc.nav_open = true;
    doc.nav_show_pages = true;
    let nav = settle(doc, &mut time);
    let stale_nav = page_view_node(&nav, 3).0;
    for reverse in [false, true] {
        doc.open_find(false);
        doc.find_pane_tab = FindPaneTab::Pages;
        doc.find_query = "Hello".into();
        let tree = settle(doc, &mut time);
        let query = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TextInput && n.label() == Some("Find text"))
            .unwrap_or_else(|| panic!("actual search query"))
            .0;
        assert_eq!(tree.focus, query);
        let page = page_view_node(&tree, 3).0;
        let scroll = doc.canvas_scroll_offset;
        let before = page_navigation_nonpaint_requests(&trace);
        let mut events = vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE), dux1a_at(page, Action::Click)];
        if reverse {
            events.reverse();
        }
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, events);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        let tree = settle(doc, &mut time);
        let after = page_navigation_nonpaint_requests(&trace);
        let added = &after[before.len()..];
        assert_eq!(added.iter().filter(|line| line.starts_with("command|") && line.contains(".uno:ExecuteSearch")).count(), 1);
        assert!(
            !added
                .iter()
                .any(|line| ["mouse|", "key|", "ext_text_input|", "ext_text_input_end|", "save|"].iter().any(|prefix| line.starts_with(prefix)))
        );
        assert_eq!(doc.canvas_scroll_offset, scroll, "Find intent must not select arbitrary page");
        let close = dux1b_named_node(&tree, "Close Find pane").unwrap_or_else(|| panic!("actual close")).0;
        let mut events = vec![dux1a_at(close, Action::Click), dux1a_at(stale_nav, Action::Click)];
        if reverse {
            events.reverse();
        }
        let before = page_navigation_nonpaint_requests(&trace);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, events);
        let _ = settle(doc, &mut time);
        assert!(!doc.find_open && doc.nav_open);
        assert_eq!(doc.canvas_scroll_offset, scroll, "dismissal must not dispatch hidden Navigation row");
        assert_eq!(page_navigation_nonpaint_requests(&trace), before);
    }
    // Real Replace modal disables the visible Navigation pane: no stale
    // accessibility action from the previous live row may scroll or edit.
    let tree = settle(doc, &mut time);
    let row = page_view_node(&tree, 3).0;
    doc.open_find(true);
    let _ = settle(doc, &mut time);
    let before = page_navigation_nonpaint_requests(&trace);
    let scroll = doc.canvas_scroll_offset;
    let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(row, Action::Click)]);
    let _ = settle(doc, &mut time);
    assert!(doc.replace_dialog && !doc.is_dirty());
    assert_eq!(doc.canvas_scroll_offset, scroll);
    assert_eq!(page_navigation_nonpaint_requests(&trace), before);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn page_view_defers_to_native_primary_and_actual_toolbar_winner() {
    use egui::accesskit::Action;
    let dir = TestDir::new("page-view-owner-arbitration");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("owners.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let dims = egui::vec2(1920., 1032.);
    let mut time = 0.;
    let settle = |doc: &mut DocumentWindow, time: &mut f64| {
        for _ in 0..2 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]);
        }
        status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![])
    };
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    doc.nav_open = true;
    doc.nav_show_pages = true;
    doc.active_tab = RibbonTab::Review;
    for reverse in [false, true] {
        let out = settle(doc, &mut time);
        let (atlas, clip) = status_actual_atlas_shape(&out, doc);
        let point = atlas.intersect(clip).center();
        let tree = dux1a_tree(out);
        let third = page_view_node(&tree, 3).0;
        let scroll = doc.canvas_scroll_offset;
        let zoom = doc.zoom;
        let before = status_input_trace(&trace);
        let _ =
            status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![egui::Event::PointerMoved(point), status_input_button(point, true)]);
        assert!(doc.canvas_primary_active());
        let mut events = vec![dux1a_at(third, Action::Click), status_input_button(point, false)];
        if reverse {
            events.reverse();
        }
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, events);
        let _ = settle(doc, &mut time);
        assert!(!doc.canvas_primary_active());
        assert_eq!(doc.canvas_scroll_offset, scroll);
        assert_eq!(doc.zoom, zoom);
        let after = status_input_trace(&trace);
        let pairs = after[before.len()..].iter().filter(|line| line.starts_with("mouse|button_")).collect::<Vec<_>>();
        assert_eq!(pairs.len(), 2, "actual native matching primary pair");
        assert!(pairs[0].starts_with("mouse|button_down|") && pairs[1].starts_with("mouse|button_up|"));
        let coordinates = |line: &str| line.split('|').skip(3).take(2).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(coordinates(pairs[0]), coordinates(pairs[1]), "atlas transform preserved before matching release");
    }
    for reverse in [false, true] {
        let tree = dux1a_tree(settle(doc, &mut time));
        let page = page_view_node(&tree, 3).0;
        let word_count = dux1b_named_node(&tree, "Word Count").unwrap_or_else(|| panic!("actual Review toolbar")).0;
        let scroll = doc.canvas_scroll_offset;
        let mut events = vec![dux1a_at(word_count, Action::Click), dux1a_at(page, Action::Click)];
        if reverse {
            events.reverse();
        }
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, events);
        let _ = settle(doc, &mut time);
        assert!(doc.word_count_dialog, "actual toolbar winner remains executable");
        assert_eq!(doc.canvas_scroll_offset, scroll, "competing page request cannot alter viewport");
        doc.word_count_dialog = false;
    }
    let tree = dux1a_tree(settle(doc, &mut time));
    let page = page_view_node(&tree, 3).0;
    let before = page_navigation_nonpaint_requests(&trace);
    let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(page, Action::Click)]);
    let tree = dux1a_tree(settle(doc, &mut time));
    assert!(page_view_node(&tree, 3).2, "fresh unique page action scrolls after owners retire");
    assert_eq!(page_navigation_nonpaint_requests(&trace), before);
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn page_view_competing_actual_mini_context_receipts_fail_closed() {
    use egui::accesskit::Action;
    for reverse in [false, true] {
        let dir = TestDir::new("page-view-selection-overlay");
        let (config, trace) = selection_overlay_drag_config(&dir);
        let source = dir.user_doc("overlay.odt", source_bytes());
        let mut ws = Workspace::new(None, Some(config));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
        let width = 1920.;
        let mut time = 0.;
        doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
        paint_if_needed(doc);
        doc.nav_open = true;
        doc.nav_show_pages = true;
        let _ = selection_overlay_drag(&ctx, doc, &menu, &mut time, true);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual selection mini"));
        assert!(surface.popup.is_none());
        let mini = surface.leaves[0].accesskit_id();
        let third = page_view_node(&tree, 3).0;
        let scroll = doc.canvas_scroll_offset;
        let before = page_navigation_nonpaint_requests(&trace);
        let mut events = vec![dux1a_at(mini, Action::Click), dux1a_at(third, Action::Click)];
        if reverse {
            events.reverse();
        }
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.canvas_scroll_offset, scroll);
        assert_eq!(page_navigation_nonpaint_requests(&trace), before, "competing mini/page cannot choose any command or raw input");
        // Actual context popup owns background stale page actions as well.
        doc.clear_mini_selection();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let stale = page_view_node(&tree, 3).0;
        let _ = open_selection_context(&ctx, doc, &menu, width, &mut time);
        let surface = selection_overlay_surface(&ctx, doc).unwrap_or_else(|| panic!("actual context popup"));
        assert!(surface.popup.is_some());
        let context = surface.leaves[0].accesskit_id();
        let before = page_navigation_nonpaint_requests(&trace);
        let scroll = doc.canvas_scroll_offset;
        let mut events = vec![dux1a_at(context, Action::Click), dux1a_at(stale, Action::Click)];
        if reverse {
            events.reverse();
        }
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, events);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.canvas_scroll_offset, scroll);
        assert_eq!(page_navigation_nonpaint_requests(&trace), before, "competing context/page cannot choose any command or raw input");
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(selection_overlay_surface(&ctx, doc).is_none());
        let third = page_view_node(&tree, 3).0;
        let before = page_navigation_nonpaint_requests(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(third, Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(page_view_node(&tree, 3).2);
        assert_eq!(page_navigation_nonpaint_requests(&trace), before);
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }
}

#[test]
fn page_view_stale_row_does_not_compete_with_actual_native_focus_strip() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("page-view-focus-strip");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("focus-page.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let mut time = 0.;
    let mut frame = |doc: &mut DocumentWindow, events| {
        time += 0.045;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100., 800.))),
            time: Some(time),
            events,
            ..Default::default()
        };
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root")).fullscreen = Some(true);
        let mut output = ctx.run_ui(input, |ui| {
            crate::focus_fullscreen::test_stamp_root(&ctx, crate::focus_fullscreen::Capability::NativeReported);
            let _ = show_document(doc, ui, &menu);
        });
        output.textures_delta.clear();
        output
    };
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    doc.nav_open = true;
    doc.nav_show_pages = true;
    let _ = frame(doc, vec![]);
    let tree = dux1a_tree(frame(doc, vec![]));
    let stale = page_view_node(&tree, 3).0;
    doc.focus_mode = true;
    let _ = frame(doc, vec![]);
    let tree = dux1a_tree(frame(doc, vec![]));
    assert!(!tree.nodes.iter().any(|(id, _)| *id == stale), "actual Pages pane hidden in Focus");
    let surface = status_input_surface(&ctx, doc);
    assert!(surface.top && surface.focus_strip_leaves.is_some());
    let exit = status_input_node(&tree, Role::Button, "Exit Focus", &surface).0;
    let close = status_input_node(&tree, Role::Button, "Close", &surface).0;
    let before = page_navigation_nonpaint_requests(&trace);
    let scroll = doc.canvas_scroll_offset;
    for strip in [exit, close] {
        for reverse in [false, true] {
            let mut events = vec![dux1a_at(strip, Action::Click), dux1a_at(stale, Action::Click)];
            if reverse {
                events.reverse();
            }
            let output = frame(doc, events);
            assert!(!output.viewport_output[&egui::ViewportId::ROOT].commands.iter().any(|cmd| matches!(cmd, egui::ViewportCommand::Close)));
            let _ = frame(doc, vec![]);
            assert!(doc.focus_mode, "distinct strip and retired page receipts fail closed");
            assert_eq!(doc.canvas_scroll_offset, scroll);
            assert_eq!(page_navigation_nonpaint_requests(&trace), before);
        }
    }
    // A fresh real strip action and then a fresh live page row work normally.
    let _ = frame(doc, vec![dux1a_at(exit, Action::Click)]);
    assert!(!doc.focus_mode);
    if !doc.nav_open {
        doc.nav_open = true;
    }
    doc.nav_show_pages = true;
    let _ = frame(doc, vec![]);
    let tree = dux1a_tree(frame(doc, vec![]));
    let page = page_view_node(&tree, 3).0;
    let before = page_navigation_nonpaint_requests(&trace);
    let _ = frame(doc, vec![dux1a_at(page, Action::Click)]);
    let _ = frame(doc, vec![]);
    let tree = dux1a_tree(frame(doc, vec![]));
    assert!(page_view_node(&tree, 3).2);
    assert_eq!(page_navigation_nonpaint_requests(&trace), before);
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn page_view_stale_geometry_reflow_and_missing_rows_fail_closed() {
    use egui::accesskit::Action;
    let dir = TestDir::new("page-view-stale");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("stale.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let dims = egui::vec2(1100., 800.);
    let mut time = 0.;
    let settle = |doc: &mut DocumentWindow, time: &mut f64| {
        for _ in 0..2 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]);
        }
        dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]))
    };
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    doc.open_find(false);
    doc.find_pane_tab = FindPaneTab::Pages;
    let tree = settle(doc, &mut time);
    let (old, _, _) = page_view_node(&tree, 1);
    let snapshot = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry")).clone();
    let revision = doc.page_geometry_revision().unwrap_or_else(|| panic!("geometry revision"));
    doc.request_view_page(revision, 0, snapshot.pages[0]);
    doc.send_command(".uno:TestMixedGeometry", None).unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_none() && doc.viewport_visible_pages.is_empty() && doc.take_view_page_request().is_none());
    paint_if_needed(doc);
    let new = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry"));
    assert_eq!((snapshot.width_twips, snapshot.height_twips), (new.width_twips, new.height_twips));
    assert_ne!(snapshot.pages[0], new.pages[0]);
    let tree = settle(doc, &mut time);
    assert_ne!(page_view_node(&tree, 1).0, old, "stale AT ID retired on actual same-extent geometry change");
    let before = page_navigation_nonpaint_requests(&trace);
    let scroll = doc.canvas_scroll_offset;
    doc.request_view_page(revision, 0, snapshot.pages[0]);
    assert!(doc.take_view_page_request().is_none());
    let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(old, Action::Click)]);
    let _ = settle(doc, &mut time);
    assert_eq!(doc.canvas_scroll_offset, scroll);
    assert_eq!(page_navigation_nonpaint_requests(&trace), before);
    // Even if a later layout returns exactly the same rectangles, its old
    // generation and actual accessibility row IDs must be retired.
    let same_snapshot = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry")).clone();
    let same_revision = doc.page_geometry_revision().unwrap_or_else(|| panic!("revision"));
    let tree = settle(doc, &mut time);
    let same_old = page_view_node(&tree, 3).0;
    doc.send_command(".uno:TestMixedGeometry", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    assert_eq!(doc.page_geometry.as_ref(), Some(&same_snapshot));
    let tree = settle(doc, &mut time);
    assert_ne!(page_view_node(&tree, 3).0, same_old);
    doc.request_view_page(same_revision, 2, same_snapshot.pages[2]);
    assert!(doc.take_view_page_request().is_none());
    let before = page_navigation_nonpaint_requests(&trace);
    let scroll = doc.canvas_scroll_offset;
    let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(same_old, Action::Click)]);
    let _ = settle(doc, &mut time);
    assert_eq!(doc.canvas_scroll_offset, scroll);
    assert_eq!(page_navigation_nonpaint_requests(&trace), before);

    doc.send_command(".uno:TestMixedGeometryReflow", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    let tree = settle(doc, &mut time);
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry")).pages.len(), 4);
    let fourth = page_view_node(&tree, 4).0;
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    let tree = settle(doc, &mut time);
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry")).pages.len(), 3);
    assert!(!tree.nodes.iter().any(|(id, _)| *id == fourth));
    doc.send_command(".uno:TestGeometryMissing", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    let tree = settle(doc, &mut time);
    assert!(doc.page_geometry.is_none() && doc.viewport_visible_pages.is_empty());
    assert!(!tree.nodes.iter().any(|(_, n)| n.label().is_some_and(|l| l.starts_with("View page "))));
    let fallback = i18n::t("Page geometry is unavailable; scroll the document manually.");
    let output = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![]);
    assert!(
        output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()==fallback)),
        "actual painted unavailable fallback"
    );
    assert!(tree.nodes.iter().any(|(_, n)| n.label().or_else(|| n.value()) == Some(fallback)), "unavailable fallback accessible");
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
#[ignore = "Requires pinned native LibreOffice runtime and current bridge"]
fn native_physical_page_navigation_preserves_live_selection_and_source() {
    use egui::accesskit::Action;
    let bridge = std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|e| panic!("{e}"));
    let program = std::env::var("PHO_LEGACY_LO").unwrap_or_else(|e| panic!("{e}"));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/doc-fidelity");
    for format in ["odt", "docx"] {
        let dir = TestDir::new("native-page-navigation");
        let original = fs::read(fixtures.join(format!("sections-layout.{format}"))).unwrap_or_else(|e| panic!("{e}"));
        let path = dir.user_doc(&format!("mixed.{format}"), &original);
        let config = EngineConfig::new(dir.path().join("state"), bridge.clone(), program.clone());
        let mut ws = Workspace::new(None, Some(config));
        let id = ws.open_path_from_root(&path).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("white"), true);
        let dims = egui::vec2(1920., 1032.);
        let mut time = 0.;
        let settle = |doc: &mut DocumentWindow, time: &mut f64| {
            for _ in 0..3 {
                let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]);
            }
            dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dims, 1., time, vec![]))
        };
        doc.send_command(".uno:SelectAll", None).unwrap_or_else(|e| panic!("real selection: {e}"));
        let selection = doc.selected_text().unwrap_or_else(|e| panic!("real selection text: {e}"));
        assert!(selection.as_ref().is_some_and(|text| !text.is_empty()));
        let _ = settle(doc, &mut time);
        let caret_page = doc.page_number;
        let caret = doc.caret_position;
        doc.open_find(false);
        let tree = settle(doc, &mut time);
        let pages = dux1b_named_node(&tree, "Pages").unwrap_or_else(|| panic!("native Pages tab")).0;
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(pages, Action::Click)]);
        let tree = settle(doc, &mut time);
        let third = page_view_node(&tree, 3);
        let pos = third.1.center();
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![status_input_button(pos, false)]);
        let tree = settle(doc, &mut time);
        assert_eq!(tree.focus, third.0);
        assert!(page_view_node(&tree, 3).2 && doc.canvas_scroll_offset.y > 100.);
        let shift = egui::Modifiers::SHIFT;
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![status_input_key(egui::Key::Tab, true, shift)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![status_input_key(egui::Key::Tab, false, shift)]);
        let tree = settle(doc, &mut time);
        assert_eq!(tree.focus, page_view_node(&tree, 2).0);
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dims,
            1.,
            &mut time,
            vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
        );
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        let tree = settle(doc, &mut time);
        assert!(page_view_node(&tree, 2).2);
        let first = page_view_node(&tree, 1).0;
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1., &mut time, vec![dux1a_at(first, Action::Click)]);
        let tree = settle(doc, &mut time);
        assert!(page_view_node(&tree, 1).2);
        assert_eq!(doc.page_number, caret_page);
        assert_eq!(doc.caret_position, caret);
        assert_eq!(doc.selected_text().unwrap_or_else(|e| panic!("native selection after scroll: {e}")), selection);
        assert!(!doc.is_dirty() && !doc.core_crashed);
        assert_eq!(fs::read(&path).unwrap_or_default(), original);
        println!("native {format}: physical rows, pointer focus, Shift+Tab/Space and live selection preserved");
    }
}
