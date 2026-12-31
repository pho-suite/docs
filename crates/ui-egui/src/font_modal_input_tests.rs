// Font modal safety regressions, using the real shell, actual modal tree and synthetic bridge.
use egui::accesskit::{Action as ModalAtAction, NodeId as ModalAtId, Role as ModalAtRole, TreeUpdate as ModalAtTree};

struct FontModalTest<'a> {
    ctx: &'a egui::Context,
    doc: &'a mut DocumentWindow,
    menu: &'a WindowMenu,
    trace: &'a Path,
    viewport: egui::Rect,
    scale: f32,
    time: f64,
}

fn font_modal_tree(output: &egui::FullOutput) -> &ModalAtTree {
    output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual modal accessibility tree"))
}

fn font_modal_bounds(node: &egui::accesskit::Node) -> Option<egui::Rect> {
    let b = node.bounds()?;
    Some(egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
}

fn font_modal_members(tree: &ModalAtTree) -> std::collections::HashSet<ModalAtId> {
    let roots: Vec<_> = tree.nodes.iter().filter(|(_, node)| node.role() == ModalAtRole::Dialog).collect();
    assert_eq!(roots.len(), 1, "one real Font modal");
    assert_eq!(roots[0].1.label(), Some(i18n::t("Font")));
    let mut todo = vec![roots[0].0];
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = todo.pop() {
        if seen.insert(id)
            && let Some((_, node)) = tree.nodes.iter().find(|(nid, _)| *nid == id)
        {
            todo.extend(node.children().iter().copied());
        }
    }
    seen
}

fn font_modal_painted_text(shape: &egui::Shape, clip: egui::Rect, wanted: egui::Rect, label: &str, hits: &mut Vec<egui::Rect>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text().trim() == label => {
            let r = t.visual_bounding_rect().intersect(clip).intersect(wanted);
            if r.is_positive() {
                hits.push(r);
            }
        }
        egui::Shape::Vec(children) => {
            for child in children {
                font_modal_painted_text(child, clip, wanted, label, hits);
            }
        }
        _ => {}
    }
}

impl FontModalTest<'_> {
    fn frame(
        &mut self,
        events: Vec<egui::Event>,
        expect_escape: bool,
        expect_at: Option<ModalAtId>,
        require_live_modal: bool,
        discard: bool,
    ) -> egui::FullOutput {
        self.frame_focused(events, expect_escape, expect_at, require_live_modal, discard, true)
    }

    fn frame_focused(
        &mut self,
        events: Vec<egui::Event>,
        expect_escape: bool,
        expect_at: Option<ModalAtId>,
        require_live_modal: bool,
        discard: bool,
        focused: bool,
    ) -> egui::FullOutput {
        self.time += 0.045;
        let pointers: Vec<_> =
            events.iter().filter(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::PointerMoved(_))).cloned().collect();
        let mut pointer_delivery = vec![false; pointers.len()];
        let mut input = egui::RawInput { screen_rect: Some(self.viewport), time: Some(self.time), events, focused, ..Default::default() };
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root viewport")).native_pixels_per_point = Some(self.scale);
        let ctx = self.ctx;
        let doc = &mut *self.doc;
        let menu = self.menu;
        let mut escaped = false;
        let mut actual_at = false;
        let mut joint_receipt = false;
        let mut focus_receipt = false;
        let mut live_seen = false;
        let mut out = ctx.run_ui(input, |ui| {
            let raw = ui.input(|i| i.events.clone());
            // The two supplied actions must arrive together at the genuine app boundary
            // (public Craft Escape receipt, matching raw AT action), not in separate passes.
            let escape_now = pho_ui::runtime::keys::keyed(ctx) && pho_ui::runtime::keys::held(ctx).iter().any(|k| k.to_egui() == egui::Key::Escape);
            let at_now = expect_at.is_some_and(|target| {
                raw.iter().any(|e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.target_node == target && r.action == ModalAtAction::Click))
            });
            escaped |= escape_now;
            actual_at |= at_now;
            joint_receipt |= escape_now && at_now;
            focus_receipt |= ui.input(|i| i.focused) == focused;
            for (event, delivered) in pointers.iter().zip(&mut pointer_delivery) {
                *delivered |= raw.contains(event);
            }
            if let Some(route) = ctx.data(|d| d.get_temp::<FontModalPointerRoute>(font_modal_pointer_id(doc))) {
                live_seen |= doc.font_dialog
                    && route.live.is_some_and(|live| {
                        live.frame.checked_add(1) == Some(ctx.cumulative_frame_nr())
                            && live.pass.checked_add(1) == Some(ctx.cumulative_pass_nr())
                            && pho_ui::runtime::overlay::is_top_modal(ctx, live.id)
                    });
            }
            if discard && ctx.current_pass_index() == 0 {
                ctx.request_discard("Font modal actual ownership across discarded pass");
            }
            let _ = show_document(doc, ui, menu);
        });
        assert_eq!(out.pixels_per_point, self.scale, "real logical DPI");
        if expect_escape {
            assert!(escaped, "Craft actually read the supplied Escape into its key stage");
        }
        if expect_at.is_some() {
            assert!(actual_at, "actual current/stale AT Click reached shell");
        }
        if expect_escape && expect_at.is_some() {
            assert!(joint_receipt, "actual same-pass Craft Escape receipt and prior live AT Click");
        }
        assert!(pointer_delivery.iter().all(|&delivered| delivered), "actual primary pointer edge/move delivery: {pointers:?} {pointer_delivery:?}");
        assert!(focus_receipt, "actual viewport focus receipt");
        if require_live_modal {
            assert!(live_seen, "real prior non-measure Font modal is witnessed as top");
        }
        if discard {
            assert!(out.platform_output.num_completed_passes >= 2, "actual same-frame discard exercised");
        }
        out.textures_delta.clear();
        out
    }

    fn settle(&mut self) -> egui::FullOutput {
        for _ in 0..3 {
            let _ = self.frame(vec![], false, None, false, false);
        }
        self.frame(vec![], false, None, false, false)
    }

    fn tap(&mut self, pos: egui::Pos2, require_live: bool) {
        assert!(self.viewport.contains(pos), "real clipped pointer target");
        let _ = self.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, require_live, false);
        let _ = self.frame(vec![status_input_button(pos, false)], false, None, false, false);
    }

    fn launcher(&mut self) -> egui::FullOutput {
        let mut output = self.settle();
        for _ in 0..=ribbon_entries(RibbonTab::Home).len() {
            let tree = font_modal_tree(&output);
            let count = dux1b_leaf_nodes(tree).iter().filter(|(_, s, _)| s == i18n::t("Font dialog launcher")).count();
            if count == 1 {
                return output;
            }
            assert_eq!(count, 0, "no duplicate actual launcher");
            let (next, bounds) = dux1b_named_node(tree, "More ribbon groups").unwrap_or_else(|| panic!("actual current pager"));
            assert!(bounds.intersect(self.viewport).is_positive());
            let _ = self.frame(vec![dux1a_at(next, ModalAtAction::Click)], false, Some(next), false, false);
            output = self.settle();
        }
        panic!("real Font Home launcher absent");
    }

    fn open(&mut self) -> egui::FullOutput {
        let editor = self.launcher();
        let (_, bounds, node) = font_probe_node(font_modal_tree(&editor), i18n::t("Font dialog launcher"));
        let hit = bounds.intersect(self.viewport);
        assert!(!node.is_disabled() && hit.is_positive(), "real enabled Font launcher");
        self.tap(hit.center(), false);
        let shown = self.settle();
        assert!(self.doc.font_dialog, "actual modal opened");
        shown
    }

    fn target(&self, output: &egui::FullOutput) -> (ModalAtId, egui::Pos2) {
        self.painted_button(output, i18n::t("Bold Italic"))
    }

    fn painted_button(&self, output: &egui::FullOutput, label: &str) -> (ModalAtId, egui::Pos2) {
        let tree = font_modal_tree(output);
        let members = font_modal_members(tree);
        let mut actual = Vec::new();
        for (id, node) in &tree.nodes {
            if !members.contains(id)
                || node.role() != ModalAtRole::Button
                || node.label() != Some(label)
                || node.is_disabled()
                || !node.supports_action(ModalAtAction::Click)
            {
                continue;
            }
            let bounds = font_modal_bounds(node).unwrap_or_else(|| panic!("actual button bounds")).intersect(self.viewport);
            let mut hits = Vec::new();
            for shape in &output.shapes {
                font_modal_painted_text(&shape.shape, shape.clip_rect, bounds, label, &mut hits);
            }
            if hits.len() == 1 {
                actual.push((*id, hits[0].center()));
            }
        }
        assert_eq!(actual.len(), 1, "unique actual modal button with proven visible paint: {label}");
        actual[0]
    }

    fn prior_current_page(&mut self, prior: &egui::FullOutput) -> egui::Pos2 {
        self.prior_current_page_rect(prior).center()
    }

    fn prior_current_page_rect(&mut self, prior: &egui::FullOutput) -> egui::Rect {
        let page_clip = |output: &egui::FullOutput, doc: &DocumentWindow| {
            let tree = font_modal_tree(output);
            let canvas = tree
                .nodes
                .iter()
                .find_map(|(_, n)| (n.label() == Some(i18n::t("Document canvas"))).then(|| font_modal_bounds(n)).flatten())
                .unwrap_or_else(|| panic!("actual Canvas bounds"));
            let (w, h) = doc.rendered_extent_px();
            let size = egui::vec2(w as f32 * doc.zoom, h as f32 * doc.zoom);
            let pages: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(r) if r.fill == egui::Color32::WHITE && (r.rect.size() - size).length() < 0.05 => {
                        let hit = r.rect.intersect(shape.clip_rect).intersect(canvas);
                        hit.is_positive().then_some(hit)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(pages.len(), 1, "actual painted page clip");
            pages[0]
        };
        let a = page_clip(prior, self.doc);
        let current = self.settle();
        let hit = a.intersect(page_clip(&current, self.doc)).intersect(self.viewport);
        assert!(hit.is_positive(), "actual prior/current visible page intersection");
        hit
    }

    fn fresh_canvas(&mut self) {
        assert!(!self.doc.font_dialog);
        let prior = self.settle();
        let pos = self.prior_current_page(&prior);
        let before = status_input_trace(self.trace).len();
        self.tap(pos, false);
        let _ = self.frame(vec![egui::Event::Text("x".into())], false, None, false, false);
        let final_frame = self.settle();
        let tree = font_modal_tree(&final_frame);
        let canvas = tree.nodes.iter().find(|(_, node)| node.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual canvas"));
        assert_eq!(tree.focus, canvas.0, "genuine fresh Canvas focus");
        let rows = status_input_trace(self.trace);
        let tail = &rows[before..];
        assert_eq!(tail.len(), 5, "actual fresh Canvas down/move/up/text/end: {tail:?}");
        for (row, prefix) in
            tail.iter().zip(["mouse|button_down|", "mouse|move|", "mouse|button_up|", "ext_text_input|input|", "ext_text_input|end|"])
        {
            assert!(row.starts_with(prefix), "{tail:?}");
        }
        assert_eq!(tail[3], "ext_text_input|input||||x||");
        assert_eq!(tail[4], "ext_text_input|end||||||");
    }

    fn escape(&mut self) {
        let _ = self.frame(vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)], true, None, true, false);
        let _ = self.frame(vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)], false, None, false, false);
        let _ = self.settle();
        assert!(!self.doc.font_dialog, "actual Font Escape closed");
    }
}

fn font_modal_fixture(wide: bool, test: impl FnOnce(&mut FontModalTest<'_>)) {
    font_modal_fixture_with_error(wide, false, test);
}

fn font_modal_fixture_with_error(wide: bool, fail_format: bool, test: impl FnOnce(&mut FontModalTest<'_>)) {
    let dir = TestDir::new("font-modal-safety");
    let (config, trace) = status_input_trace_config(&dir);
    if fail_format {
        // Real selected formatting action raises a typed error from the local fake
        // bridge; the production error path opens the unrelated Notice over Font.
        let bridge = dir.path().join("fake_bridge.py");
        let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("fixture bridge: {e}"));
        let marker = "        command = message.get(\"command\")\n";
        assert_eq!(script.matches(marker).count(), 1);
        let replacement = format!(
            "{marker}        if command in (\".uno:Bold\", \".uno:Italic\"):\n            send({{\"type\": \"error\", \"code\": \"font_modal_test_rejected\", \"message\": \"synthetic rejected formatting\"}})\n            continue\n"
        );
        fs::write(&bridge, script.replace(marker, &replacement)).unwrap_or_else(|e| panic!("fixture bridge write: {e}"));
    }
    let mut workspace = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-font-modal.odt", source_bytes());
    let id = workspace.open_path_from_root(&source).unwrap_or_else(|e| panic!("open fixture: {e}"));
    let menu = workspace.window_menu();
    let doc = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("fixture document"));
    assert!(i18n::set_language(if wide { "en" } else { "vi" }));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some(if wide { "white" } else { "black" }), true);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, if wide { egui::vec2(1920., 1032.) } else { egui::vec2(640., 480.) });
    let mut run = FontModalTest { ctx: &ctx, doc, menu: &menu, trace: &trace, viewport, scale: if wide { 1. } else { 1.25 }, time: 0. };
    test(&mut run);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("read fixture: {e}")), source_bytes());
}

#[test]
fn font_modal_route_ordered_primary_tombstone() {
    let pos = egui::pos2(20., 20.);
    let down = status_input_button(pos, true);
    let up = status_input_button(pos, false);
    let mut route = FontModalPointerRoute::default();
    assert_eq!(route.classify(std::slice::from_ref(&down), false).events, [false]);
    assert!(!route.classify(&[], true).primary_owned, "a prior real Canvas-origin hold is never adopted");
    assert_eq!(route.classify(std::slice::from_ref(&up), true).events, [false]);
    assert_eq!(route.classify(std::slice::from_ref(&down), true).events, [true]);
    assert!(route.classify(&[], false).primary_owned);
    assert!(route.classify(&[egui::Event::PointerGone], false).primary_owned);
    let secondary = egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE };
    let unowned = route.classify(&[secondary], true);
    assert_eq!(unowned.events, [false], "primary-only scope never takes secondary");
    assert!(unowned.primary_owned, "unrelated release cannot clear primary tombstone");
    let receipt = route.classify(&[up.clone(), down.clone(), up.clone()], false);
    assert_eq!(receipt.events, [true, false, false], "ordered matching up then fresh Canvas press/up");
    assert!(!receipt.primary_owned);
    let _ = route.classify(std::slice::from_ref(&down), true);
    assert_eq!(route.classify(&[down], false).events, [false], "superseding fresh press even if old release missing");
    assert_eq!(route.classify(&[up], false).events, [false]);
}

#[test]
fn font_modal_actual_dismissal_wins_prior_at() {
    for wide in [true, false] {
        for (held, at_first, discard) in
            [(false, false, false), (false, true, false), (true, false, false), (false, false, true), (true, false, true)]
        {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (target, pos) = run.target(&shown);
                let initial = run.doc.format.clone();
                let before = status_input_trace(run.trace).len();
                if held {
                    let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, true, false);
                }
                let escape = status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE);
                let at = dux1a_at(target, ModalAtAction::Click);
                let _ = run.frame(if at_first { vec![at, escape] } else { vec![escape, at] }, true, Some(target), true, discard);
                let mut release = Vec::new();
                if held {
                    release.push(status_input_button(pos, false));
                }
                release.push(status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE));
                let _ = run.frame(release, false, None, false, false);
                let _ = run.settle();
                assert!(!run.doc.font_dialog, "actual dismissal closed");
                assert_eq!(run.doc.format, initial, "same-pass dismissed formatting never applied");
                assert!(!run.doc.is_dirty());
                assert_eq!(status_input_trace(run.trace).len(), before, "zero modal-origin raw/commands on dismissal and release");
                run.fresh_canvas();
            });
        }
    }
}

#[test]
fn font_modal_actual_held_pointer_survives_dismissal_without_leaking() {
    for wide in [true, false] {
        for moved in [false, true] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (_, pos) = run.target(&shown);
                let before = status_input_trace(run.trace).len();
                let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, true, false);
                run.escape(); // includes actual empty frames while primary is still held
                let closed = run.settle();
                let release_pos = if moved {
                    let current = run.prior_current_page(&closed);
                    let _ = run.frame(vec![egui::Event::PointerMoved(current)], false, None, false, false);
                    current
                } else {
                    pos
                };
                let _ = run.frame(vec![status_input_button(release_pos, false)], false, None, false, moved);
                let _ = run.settle();
                assert_eq!(status_input_trace(run.trace).len(), before, "no implicit Move or unmatched up from modal-held pointer");
                assert!(!run.doc.is_dirty());
                run.fresh_canvas();
            });
        }
    }
}

#[test]
fn font_modal_actual_genuine_canvas_hold_and_current_modal_positives() {
    for wide in [true, false] {
        font_modal_fixture(wide, |run| {
            let editor = run.launcher();
            let pos = run.prior_current_page(&editor);
            let before = status_input_trace(run.trace).len();
            let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, false, false);
            let settled = run.settle();
            let (launcher, bounds, node) = font_probe_node(font_modal_tree(&settled), i18n::t("Font dialog launcher"));
            assert!(!node.is_disabled() && bounds.intersect(run.viewport).is_positive());
            let _ = run.frame(vec![dux1a_at(launcher, ModalAtAction::Click)], false, Some(launcher), false, false);
            let _ = run.settle();
            assert!(run.doc.font_dialog, "genuine Canvas hold then actual AT launcher");
            run.escape();
            let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
            let _ = run.settle();
            let rows = status_input_trace(run.trace);
            let tail = &rows[before..];
            assert_eq!(tail.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
            assert_eq!(tail.iter().filter(|r| r.starts_with("mouse|button_up|")).count(), 1);
            assert_eq!(tail.iter().filter(|r| r.starts_with("mouse|move|")).count(), 10, "same actual Canvas-origin held stream");
            assert!(tail.iter().all(|r| r.starts_with("mouse|")), "actual matched Canvas-held sequence {tail:?}");
            assert!(!run.doc.is_dirty());
            run.fresh_canvas();
        });
        for at in [false, true] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (target, pos) = run.target(&shown);
                let before = status_input_trace(run.trace).len();
                if at {
                    let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), true, false);
                } else {
                    run.tap(pos, true);
                }
                let _ = run.settle();
                let rows = status_input_trace(run.trace);
                assert_eq!(&rows[before..], ["command||.uno:Bold|||||", "command||.uno:Italic|||||"], "actual live immediate Bold Italic exactly");
                assert!(run.doc.font_dialog && run.doc.is_dirty() && run.doc.format.bold && run.doc.format.italic);
                run.escape();
                run.fresh_canvas();
            });
        }
    }
}

#[test]
fn font_modal_actual_abandoned_and_delayed_primary_after_focus_loss() {
    for wide in [true, false] {
        for delayed_release in [true, false] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (_, pos) = run.target(&shown);
                let before = status_input_trace(run.trace).len();
                let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, true, false);
                run.escape();
                let _ = run.frame_focused(vec![egui::Event::PointerGone], false, None, false, false, false);
                let _ = run.frame_focused(vec![], false, None, false, false, false);
                // Do not infer release from PointerGone or focus loss: the integration may
                // later deliver the actual matching up, or the next real press supersedes it.
                let _ = run.frame_focused(vec![], false, None, false, false, true);
                if delayed_release {
                    let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
                }
                assert_eq!(status_input_trace(run.trace).len(), before, "abandoned modal-origin gesture never reaches Canvas");
                run.fresh_canvas();
            });
        }
    }
}

#[test]
fn font_modal_actual_x_footer_and_clickaway_keep_close_behavior() {
    for wide in [true, false] {
        font_modal_fixture(wide, |run| {
            let shown = run.open();
            let tree = font_modal_tree(&shown);
            let members = font_modal_members(tree);
            let mut buttons = Vec::new();
            for (id, heading) in &tree.nodes {
                if !members.contains(id) || heading.role() != ModalAtRole::Heading || heading.label() != Some(i18n::t("Font")) {
                    continue;
                }
                let header = font_modal_bounds(heading).unwrap_or_else(|| panic!("actual heading bounds"));
                for (cid, node) in &tree.nodes {
                    if heading.children().contains(cid)
                        && node.role() == ModalAtRole::Button
                        && !node.is_disabled()
                        && node.supports_action(ModalAtAction::Click)
                        && ["Close", i18n::t("Close")].contains(&node.label().unwrap_or(""))
                        && font_modal_bounds(node).is_some_and(|b| b.intersect(header).intersect(run.viewport).is_positive())
                    {
                        buttons.push(*cid);
                    }
                }
            }
            assert_eq!(buttons.len(), 1, "actual title X, including current English accessible label in VI");
            let before = status_input_trace(run.trace).len();
            let _ = run.frame(vec![dux1a_at(buttons[0], ModalAtAction::Click)], false, Some(buttons[0]), true, false);
            let _ = run.settle();
            assert!(!run.doc.font_dialog && !run.doc.is_dirty());
            assert_eq!(status_input_trace(run.trace).len(), before);
            run.fresh_canvas();
        });
        font_modal_fixture(wide, |run| {
            let shown = run.open();
            let tree = font_modal_tree(&shown);
            let roots: Vec<_> =
                tree.nodes.iter().filter_map(|(_, node)| (node.role() == ModalAtRole::Dialog).then(|| font_modal_bounds(node)).flatten()).collect();
            assert_eq!(roots.len(), 1, "actual modal bounds for clickaway");
            let page = run.prior_current_page_rect(&shown).shrink(2.0);
            assert!(page.is_positive());
            let pos = [page.left_top(), page.right_top(), page.left_bottom(), page.right_bottom()]
                .into_iter()
                .find(|pos| !roots[0].contains(*pos))
                .unwrap_or_else(|| panic!("actual visible page outside modal"));
            let before = status_input_trace(run.trace).len();
            run.tap(pos, true);
            let _ = run.settle();
            assert!(run.doc.font_dialog && !run.doc.is_dirty(), "clickaway neither closes nor formats");
            assert_eq!(status_input_trace(run.trace).len(), before);
            run.escape();
            run.fresh_canvas();
        });
    }
    // The previously clipped compact footer is now a genuine visible hit.
    for wide in [true, false] {
        font_modal_fixture(wide, |run| {
            let shown = run.open();
            let (_, pos) = run.painted_button(&shown, i18n::t("Close"));
            let before = status_input_trace(run.trace).len();
            run.tap(pos, true);
            let _ = run.settle();
            assert!(!run.doc.font_dialog && !run.doc.is_dirty(), "actual visible footer Close");
            assert_eq!(status_input_trace(run.trace).len(), before);
            run.fresh_canvas();
        });
    }
}

#[test]
fn font_modal_actual_list_and_fixed_footer_geometry_matrix() {
    for lang in ["en", "vi"] {
        for theme_name in ["white", "black"] {
            for scale in [1., 1.25] {
                font_modal_fixture(true, |run| {
                    assert!(i18n::set_language(lang));
                    theme::apply_preference(run.ctx, Some(theme_name), true);
                    run.scale = scale;
                    let _ = run.open();
                    for (width, height) in [(1920., 1032.), (1366., 768.), (1100., 800.), (900., 600.), (640., 480.)] {
                        run.viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
                        let shown = run.settle();
                        let tree = font_modal_tree(&shown);
                        let members = font_modal_members(tree);
                        let row = |label: &str| {
                            tree.nodes
                                .iter()
                                .find_map(|(id, n)| {
                                    (members.contains(id) && n.role() == ModalAtRole::Button && n.label() == Some(label) && n.toggled().is_some())
                                        .then_some((font_modal_bounds(n)?, n.toggled() == Some(egui::accesskit::Toggled::True)))
                                })
                                .unwrap_or_else(|| panic!("actual list row {label}"))
                        };
                        for labels in [FONT_FAMILIES.to_vec(), ["Regular", "Italic", "Bold", "Bold Italic"].into_iter().map(i18n::t).collect()] {
                            let mut previous: Option<egui::Rect> = None;
                            let mut selected = 0;
                            for label in labels {
                                let (rect, active) = row(label);
                                selected += usize::from(active);
                                assert!((rect.height() - 22.).abs() < 1., "row {label} {rect:?}");
                                assert!(run.viewport.contains_rect(rect), "row clipped {label} {rect:?} at {width}");
                                if let Some(prev) = previous {
                                    assert!((rect.left() - prev.left()).abs() < 1. && (rect.width() - prev.width()).abs() < 1.);
                                    assert!((rect.top() - prev.bottom()).abs() < 1., "actual contiguous list rows");
                                }
                                previous = Some(rect);
                            }
                            assert_eq!(selected, 1);
                        }
                        let (close, _) = run.painted_button(&shown, i18n::t("Close"));
                        let (_, node) = tree.nodes.iter().find(|(id, _)| *id == close).unwrap_or_else(|| panic!("close"));
                        let bound = font_modal_bounds(node).unwrap_or_else(|| panic!("footer bounds"));
                        assert!(
                            (bound.width() - 74.).abs() < 1. && (bound.height() - 24.).abs() < 1. && run.viewport.contains_rect(bound),
                            "footer {bound:?}"
                        );
                        fn footer_border(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
                            match shape {
                                egui::Shape::Rect(r) => {
                                    (r.rect.center() - rect.center()).length() < 1.5
                                        && (r.rect.size() - rect.shrink(0.5).size()).length() < 1.5
                                        && r.stroke.width > 0.
                                        && clip.expand(1.0).contains_rect(r.rect)
                                }
                                egui::Shape::Vec(shapes) => shapes.iter().any(|shape| footer_border(shape, clip, rect)),
                                _ => false,
                            }
                        }
                        let full_border = |rect: egui::Rect| shown.shapes.iter().any(|clip| footer_border(&clip.shape, clip.clip_rect, rect));
                        assert!(full_border(bound), "actual footer border is fully inside the modal clip at {width}");
                        for label in ["Set As Default", "Text Effects..."] {
                            let (_, n) = tree
                                .nodes
                                .iter()
                                .find(|(id, n)| members.contains(id) && n.role() == ModalAtRole::Button && n.label() == Some(i18n::t(label)))
                                .unwrap_or_else(|| panic!("disabled footer {label}"));
                            assert!(n.is_disabled());
                            let rect = font_modal_bounds(n).unwrap_or_else(|| panic!("footer bounds"));
                            assert!(run.viewport.contains_rect(rect) && rect.right() < bound.left() && rect.top() == bound.top());
                            assert!(full_border(rect), "disabled footer border must also remain fully visible");
                        }
                    }
                    let shown = run.settle();
                    let (_, pos) = run.target(&shown);
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -400.),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                        source: egui::MouseWheelSource::Unknown,
                    };
                    let _ = run.frame(vec![egui::Event::PointerMoved(pos), wheel], false, None, true, false);
                    let scrolled = run.settle();
                    let _ = run.painted_button(&scrolled, i18n::t("Close"));
                    let label = i18n::tf("Preview: {font}", &[("font", run.doc.format.font_name)]);
                    let mut hits = Vec::new();
                    for shape in &scrolled.shapes {
                        font_modal_painted_text(&shape.shape, shape.clip_rect, run.viewport, &label, &mut hits);
                    }
                    assert_eq!(hits.len(), 1, "actual preview is reachable after body scroll");
                    assert!(!run.doc.is_dirty());
                    run.escape();
                });
            }
        }
    }
}

#[test]
fn font_modal_actual_family_row_and_footer_route() {
    font_modal_fixture(false, |run| {
        let shown = run.open();
        let before = status_input_trace(run.trace).len();
        let (_, family) = run.painted_button(&shown, "Noto Sans Math");
        run.tap(family, true);
        let shown = run.settle();
        assert!(run.doc.font_dialog && run.doc.is_dirty());
        assert_eq!(run.doc.format.font_name, "Noto Sans Math");
        let trace = status_input_trace(run.trace);
        assert_eq!(trace[before..].iter().filter(|row| row.contains(".uno:CharFontName")).count(), 1);
        let (_, close) = run.painted_button(&shown, i18n::t("Close"));
        run.tap(close, true);
        let _ = run.settle();
        assert!(!run.doc.font_dialog && run.doc.is_dirty());
        assert_eq!(status_input_trace(run.trace), trace, "Close neither rolls back nor dispatches extra raw input");
    });
}

#[test]
fn font_modal_does_not_adopt_a_real_unrelated_notice_press() {
    for wide in [true, false] {
        font_modal_fixture_with_error(wide, true, |run| {
            let shown = run.open();
            let live = run
                .ctx
                .data(|d| d.get_temp::<FontModalPointerRoute>(font_modal_pointer_id(run.doc)))
                .and_then(|r| r.live)
                .unwrap_or_else(|| panic!("actual prior Font modal receipt"));
            let (target, _) = run.target(&shown);
            // The typed fake error is observed through the real current formatting action.
            let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), true, false);
            let overlay = run.settle();
            assert!(run.doc.font_dialog && run.doc.dialog.is_some(), "production error path opened unrelated Notice over the surviving Font flag");
            let notices: Vec<_> = font_modal_tree(&overlay)
                .nodes
                .iter()
                .filter_map(|(_, n)| (n.role() == ModalAtRole::AlertDialog).then(|| font_modal_bounds(n)).flatten())
                .collect();
            assert_eq!(notices.len(), 1, "actual real Notice accessibility bounds");
            let hit = notices[0].intersect(run.viewport);
            assert!(hit.is_positive());
            let pos = hit.center();
            let requested = status_input_button(pos, true);
            run.time += 0.045;
            let mut input = egui::RawInput {
                screen_rect: Some(run.viewport),
                time: Some(run.time),
                events: vec![egui::Event::PointerMoved(pos), requested.clone()],
                ..Default::default()
            };
            input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root")).native_pixels_per_point = Some(run.scale);
            let ctx = run.ctx;
            let doc = &mut *run.doc;
            let menu = run.menu;
            let mut actual_other = false;
            let before = status_input_trace(run.trace).len();
            let mut output = ctx.run_ui(input, |ui| {
                actual_other |= doc.dialog.is_some()
                    && doc.font_dialog
                    && !pho_ui::runtime::overlay::is_top_modal(ctx, live.id)
                    && ui.input(|i| i.events.contains(&requested));
                let _ = show_document(doc, ui, menu);
            });
            output.textures_delta.clear();
            assert!(actual_other, "real top Notice superseded actual prior Font modal, physical press delivered");
            let route = ctx
                .data(|d| d.get_temp::<FontModalPointerRoute>(font_modal_pointer_id(run.doc)))
                .unwrap_or_else(|| panic!("actual per-doc pointer route"));
            assert!(!route.primary_owned, "Font did not adopt unrelated top modal primary origin");
            assert_eq!(status_input_trace(run.trace).len(), before, "no raw forwarding through the live Notice");
            let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
        });
    }
}
