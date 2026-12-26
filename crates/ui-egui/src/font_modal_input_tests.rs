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
        if seen.insert(id) {
            if let Some((_, node)) = tree.nodes.iter().find(|(nid, _)| *nid == id) {
                todo.extend(node.children().iter().copied());
            }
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
        self.time += 0.045;
        let mut input =
            egui::RawInput { screen_rect: Some(self.viewport), time: Some(self.time), events, ..Default::default() };
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root viewport")).native_pixels_per_point = Some(self.scale);
        let ctx = self.ctx;
        let doc = &mut *self.doc;
        let menu = self.menu;
        let mut escaped = false;
        let mut actual_at = false;
        let mut live_seen = false;
        let mut out = ctx.run_ui(input, |ui| {
            let raw = ui.input(|i| i.events.clone());
            // Inspect the public runtime receipt before show_document, not a forged
            // raw Escape (Craft has consumed it in the observed real route).
            if pho_ui::runtime::keys::keyed(ctx) && pho_ui::runtime::keys::held(ctx).iter().any(|k| k.to_egui() == egui::Key::Escape) {
                escaped = true;
            }
            if let Some(target) = expect_at {
                actual_at |= raw.iter().any(|e| matches!(e, egui::Event::AccessKitActionRequest(r) if r.target_node == target && r.action == ModalAtAction::Click));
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
        let tree = font_modal_tree(output);
        let members = font_modal_members(tree);
        let label = i18n::t("Bold Italic");
        let nodes: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(id, n)| members.contains(id) && n.role() == ModalAtRole::Button && n.label() == Some(label) && !n.is_disabled() && n.supports_action(ModalAtAction::Click))
            .collect();
        assert_eq!(nodes.len(), 1, "actual live style target (not ribbon)");
        let bounds = font_modal_bounds(&nodes[0].1).unwrap_or_else(|| panic!("actual style bounds")).intersect(self.viewport);
        let mut hits = Vec::new();
        for shape in &output.shapes {
            font_modal_painted_text(&shape.shape, shape.clip_rect, bounds, label, &mut hits);
        }
        assert_eq!(hits.len(), 1, "actual intersected style paint and AT hit");
        (nodes[0].0, hits[0].center())
    }

    fn prior_current_page(&mut self, prior: &egui::FullOutput) -> egui::Pos2 {
        let page_clip = |output: &egui::FullOutput, doc: &DocumentWindow| {
            let tree = font_modal_tree(output);
            let canvas = tree.nodes.iter().find_map(|(_, n)| {
                (n.label() == Some(i18n::t("Document canvas"))).then(|| font_modal_bounds(n)).flatten()
            }).unwrap_or_else(|| panic!("actual Canvas bounds"));
            let (w, h) = doc.rendered_extent_px();
            let size = egui::vec2(w as f32 * doc.zoom, h as f32 * doc.zoom);
            let pages: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(r) if r.fill == egui::Color32::WHITE && (r.rect.size() - size).length() < 0.05 => {
                    let hit = r.rect.intersect(shape.clip_rect).intersect(canvas);
                    hit.is_positive().then_some(hit)
                }
                _ => None,
            }).collect();
            assert_eq!(pages.len(), 1, "actual painted page clip");
            pages[0]
        };
        let a = page_clip(prior, self.doc);
        let current = self.settle();
        let hit = a.intersect(page_clip(&current, self.doc)).intersect(self.viewport);
        assert!(hit.is_positive(), "actual prior/current visible page intersection");
        hit.center()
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
        for (row, prefix) in tail.iter().zip(["mouse|button_down|", "mouse|move|", "mouse|button_up|", "ext_text_input|input|", "ext_text_input|end|"]) {
            assert!(row.starts_with(prefix), "{tail:?}");
        }
    }

    fn escape(&mut self) {
        let _ = self.frame(vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)], true, None, true, false);
        let _ = self.frame(vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)], false, None, false, false);
        let _ = self.settle();
        assert!(!self.doc.font_dialog, "actual Font Escape closed");
    }
}

fn font_modal_fixture(wide: bool, test: impl FnOnce(&mut FontModalTest<'_>)) {
    let dir = TestDir::new("font-modal-safety");
    let (config, trace) = status_input_trace_config(&dir);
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
    assert_eq!(route.classify(&[down.clone()], false).events, [false]);
    assert!(!route.classify(&[], true).primary_owned, "a prior real Canvas-origin hold is never adopted");
    assert_eq!(route.classify(&[up.clone()], true).events, [false]);
    assert_eq!(route.classify(&[down.clone()], true).events, [true]);
    assert!(route.classify(&[], false).primary_owned);
    assert!(route.classify(&[egui::Event::PointerGone], false).primary_owned);
    let secondary = egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE };
    let unowned = route.classify(&[secondary], true);
    assert_eq!(unowned.events, [false], "primary-only scope never takes secondary");
    assert!(unowned.primary_owned, "unrelated release cannot clear primary tombstone");
    let receipt = route.classify(&[up.clone(), down.clone(), up.clone()], false);
    assert_eq!(receipt.events, [true, false, false], "ordered matching up then fresh Canvas press/up");
    assert!(!receipt.primary_owned);
    let _ = route.classify(&[down.clone()], true);
    assert_eq!(route.classify(&[down], false).events, [false], "superseding fresh press even if old release missing");
    assert_eq!(route.classify(&[up], false).events, [false]);
}

#[test]
fn font_modal_actual_dismissal_wins_prior_at() {
    for wide in [true, false] {
        for (held, at_first, discard) in [(false,false,false), (false,true,false), (true,false,false), (false,false,true)] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (target, pos) = run.target(&shown);
                let initial = run.doc.format.clone();
                let before = status_input_trace(run.trace).len();
                if held {
                    let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos,true)], false, None, true, false);
                }
                let escape = status_input_key(egui::Key::Escape,true,egui::Modifiers::NONE);
                let at = dux1a_at(target, ModalAtAction::Click);
                let _ = run.frame(if at_first { vec![at, escape] } else { vec![escape, at] }, true, Some(target), true, discard);
                let mut release = Vec::new();
                if held {
                    release.push(status_input_button(pos,false));
                }
                release.push(status_input_key(egui::Key::Escape,false,egui::Modifiers::NONE));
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
    for wide in [true,false] {
        for moved in [false,true] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (_, pos) = run.target(&shown);
                let before = status_input_trace(run.trace).len();
                let _ = run.frame(vec![egui::Event::PointerMoved(pos),status_input_button(pos,true)],false,None,true,false);
                run.escape(); // includes actual empty frames while primary is still held
                let closed = run.settle();
                let release_pos = if moved {
                    let current = run.prior_current_page(&closed);
                    let _ = run.frame(vec![egui::Event::PointerMoved(current)],false,None,false,false);
                    current
                } else { pos };
                let _ = run.frame(vec![status_input_button(release_pos,false)],false,None,false,moved);
                let _ = run.settle();
                assert_eq!(status_input_trace(run.trace).len(),before,"no implicit Move or unmatched up from modal-held pointer");
                assert!(!run.doc.is_dirty());
                run.fresh_canvas();
            });
        }
    }
}

#[test]
fn font_modal_actual_genuine_canvas_hold_and_current_modal_positives() {
    for wide in [true,false] {
        font_modal_fixture(wide, |run| {
            let editor = run.launcher();
            let pos = run.prior_current_page(&editor);
            let before = status_input_trace(run.trace).len();
            let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos,true)],false,None,false,false);
            let settled = run.settle();
            let (launcher, bounds, node) = font_probe_node(font_modal_tree(&settled),i18n::t("Font dialog launcher"));
            assert!(!node.is_disabled() && bounds.intersect(run.viewport).is_positive());
            let _ = run.frame(vec![dux1a_at(launcher,ModalAtAction::Click)],false,Some(launcher),false,false);
            let _ = run.settle();
            assert!(run.doc.font_dialog,"genuine Canvas hold then actual AT launcher");
            run.escape();
            let _ = run.frame(vec![status_input_button(pos,false)],false,None,false,false);
            let _ = run.settle();
            let rows = status_input_trace(run.trace);
            let tail = &rows[before..];
            assert_eq!(tail.iter().filter(|r|r.starts_with("mouse|button_down|")).count(),1);
            assert_eq!(tail.iter().filter(|r|r.starts_with("mouse|button_up|")).count(),1);
            assert!(tail.iter().any(|r|r.starts_with("mouse|move|")));
            assert!(tail.iter().all(|r|r.starts_with("mouse|")),"actual matched Canvas-held sequence {tail:?}");
            assert!(!run.doc.is_dirty());
            run.fresh_canvas();
        });
        for at in [false,true] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let (target,pos)=run.target(&shown);
                let before=status_input_trace(run.trace).len();
                if at {
                    let _=run.frame(vec![dux1a_at(target,ModalAtAction::Click)],false,Some(target),true,false);
                } else { run.tap(pos,true); }
                let _=run.settle();
                let rows=status_input_trace(run.trace);
                assert_eq!(&rows[before..],["command||.uno:Bold|||||","command||.uno:Italic|||||"],"actual live immediate Bold Italic exactly");
                assert!(run.doc.font_dialog && run.doc.is_dirty() && run.doc.format.bold && run.doc.format.italic);
                run.escape();
                run.fresh_canvas();
            });
        }
    }
}
