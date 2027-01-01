// Font-only responsive visual regressions. Actual Home launcher, real modal/paint
// and genuine pointer/AT input; the existing synthetic local bridge, never real LOK.

fn font_layout_modal(output: &egui::FullOutput) -> egui::Rect {
    let tree = font_modal_tree(output);
    let actual: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            (node.role() == ModalAtRole::Dialog && node.label() == Some(i18n::t("Font"))).then(|| font_modal_bounds(node)).flatten()
        })
        .collect();
    assert_eq!(actual.len(), 1, "actual visible Font dialog root");
    actual[0]
}

fn font_layout_button(run: &FontModalTest<'_>, output: &egui::FullOutput, label: &str) -> (ModalAtId, egui::Rect, egui::Pos2) {
    let (id, pos) = run.painted_button(output, label);
    let tree = font_modal_tree(output);
    let bounds = tree
        .nodes
        .iter()
        .find_map(|(at, n)| (*at == id).then(|| font_modal_bounds(n)).flatten())
        .unwrap_or_else(|| panic!("actual current visible {label} bounds"));
    assert!(font_layout_modal(output).expand(0.5).contains_rect(bounds), "actual {label} inside modal: {bounds:?}");
    assert!(run.viewport.expand(0.5).contains_rect(bounds), "actual {label} inside viewport: {bounds:?}");
    assert!(bounds.contains(pos));
    (id, bounds, pos)
}

fn font_layout_text(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    let modal = font_layout_modal(output);
    let mut hits = Vec::new();
    for shape in &output.shapes {
        font_modal_painted_text(&shape.shape, shape.clip_rect, modal, label, &mut hits);
    }
    assert!(hits.len() <= 1, "unique actual visible Font body text {label}: {hits:?}");
    hits.pop()
}

fn font_layout_wheel(run: &mut FontModalTest<'_>, pos: egui::Pos2, delta: f32) -> egui::FullOutput {
    assert!(run.viewport.contains(pos));
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, delta),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    };
    // Witness actual arrival at the shell's public input boundary; an issued wheel
    // event or a changed stored ScrollArea state alone is not proof of real scroll.
    run.time += 0.045;
    let mut input = egui::RawInput {
        screen_rect: Some(run.viewport),
        time: Some(run.time),
        events: vec![egui::Event::PointerMoved(pos), wheel.clone()],
        ..Default::default()
    };
    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root viewport")).native_pixels_per_point = Some(run.scale);
    let ctx = run.ctx;
    let doc = &mut *run.doc;
    let menu = run.menu;
    let mut delivered = false;
    let mut live = false;
    let mut out = ctx.run_ui(input, |ui| {
        delivered |= ui.input(|i| i.events.contains(&wheel));
        if let Some(route) = ctx.data(|d| d.get_temp::<FontModalPointerRoute>(font_modal_pointer_id(doc))) {
            live |= route.live.is_some_and(|r| {
                doc.font_dialog
                    && r.frame.checked_add(1) == Some(ctx.cumulative_frame_nr())
                    && r.pass.checked_add(1) == Some(ctx.cumulative_pass_nr())
                    && pho_ui::runtime::overlay::is_top_modal(ctx, r.id)
            });
        }
        let _ = show_document(doc, ui, menu);
    });
    assert!(delivered && live, "actual modal-origin wheel at real live Font layer");
    assert_eq!(out.pixels_per_point, run.scale);
    out.textures_delta.clear();
    run.settle()
}

#[test]
fn font_dialog_layout_actual_footer_fit_and_close() {
    for (wide, room) in [(true, egui::vec2(1920., 1032.)), (false, egui::vec2(640., 480.)), (false, egui::vec2(900., 600.))] {
        font_modal_fixture(wide, |run| {
            run.viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, room);
            let shown = run.open();
            let modal = font_layout_modal(&shown);
            let (_, tab, _) = font_layout_button(run, &shown, i18n::t("Font"));
            let (_, close, pos) = font_layout_button(run, &shown, i18n::t("Close"));
            println!("F1_ACTUAL_FOOTER room={room:?} dpi={} modal={modal:?} tab={tab:?} close={close:?}", run.scale);
            assert!(run.viewport.expand(0.5).contains_rect(modal), "actual entire Font modal fits: {modal:?}");
            assert!(close.top() > tab.bottom(), "true separate footer below pinned tabs");
            if wide {
                // The reference is exact503×510; allow a small initial pinned-header/control
                // residual, report measured actual metrics and never call them pixel parity.
                assert!(
                    (modal.width() - 503.0).abs() <= 12.0 && (modal.height() - 510.0).abs() <= 16.0,
                    "actual wide Font modal near reference: {modal:?}"
                );
            }
            let before = status_input_trace(run.trace).len();
            run.tap(pos, true);
            let _ = run.settle();
            assert!(!run.doc.font_dialog && !run.doc.is_dirty(), "actual hit Close dismisses with no formatting");
            assert_eq!(status_input_trace(run.trace).len(), before, "actual modal footer pointer never reaches document");
            run.fresh_canvas();
        });
    }
}

#[test]
fn font_dialog_layout_actual_compact_scroll_keeps_tabs_and_footer() {
    font_modal_fixture(false, |run| {
        let shown = run.open();
        let modal = font_layout_modal(&shown);
        let (_, tab, _) = font_layout_button(run, &shown, i18n::t("Font"));
        let (_, close, _) = font_layout_button(run, &shown, i18n::t("Close"));
        let (_, first, pos) = font_layout_button(run, &shown, i18n::t("Bold Italic"));
        let preview_before = font_layout_text(&shown, i18n::t("Preview"));
        let before = status_input_trace(run.trace).len();
        let scrolled = font_layout_wheel(run, pos, -400.0);
        let preview_after = font_layout_text(&scrolled, i18n::t("Preview")).unwrap_or_else(|| panic!("real Preview painted after body scroll"));
        let (_, scrolled_tab, _) = font_layout_button(run, &scrolled, i18n::t("Font"));
        let (_, scrolled_close, close_pos) = font_layout_button(run, &scrolled, i18n::t("Close"));
        println!(
            "F1_ACTUAL_SCROLL modal={modal:?} first={first:?} preview_before={preview_before:?} preview_after={preview_after:?} tabs={tab:?}/{scrolled_tab:?} close={close:?}/{scrolled_close:?}"
        );
        assert!(
            preview_before.is_none_or(|r| preview_after.center().y < r.center().y - 1.0),
            "real body text moves or becomes visible, not merely issued wheel"
        );
        assert_eq!(font_layout_modal(&scrolled), modal, "whole dialog stationary while form scrolls");
        assert_eq!(scrolled_tab, tab, "actual pinned Font tab stationary");
        assert_eq!(scrolled_close, close, "actual separate footer stationary");
        assert!(preview_after.bottom() < close.top(), "body paint clipped before footer");
        assert!(run.doc.font_dialog && !run.doc.is_dirty());
        assert_eq!(status_input_trace(run.trace).len(), before, "scroll never forwards raw Canvas or format");
        // Footer is actually still hittable after scrolled body, not an offscreen node.
        run.tap(close_pos, true);
        let _ = run.settle();
        assert!(!run.doc.font_dialog && !run.doc.is_dirty());
        assert_eq!(status_input_trace(run.trace).len(), before);
        run.fresh_canvas();
    });
}

#[test]
fn font_dialog_layout_actual_resize_reflows_and_keeps_current_action() {
    font_modal_fixture(true, |run| {
        let wide = run.open();
        let wide_modal = font_layout_modal(&wide);
        let _ = font_layout_button(run, &wide, i18n::t("Close"));
        let before = status_input_trace(run.trace).len();
        run.viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.));
        run.scale = 1.25;
        let compact = run.settle();
        let compact_modal = font_layout_modal(&compact);
        let _ = font_layout_button(run, &compact, i18n::t("Close"));
        let _ = run.target(&compact);
        assert!(run.viewport.expand(0.5).contains_rect(compact_modal));
        run.viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
        run.scale = 1.0;
        let again = run.settle();
        let again_modal = font_layout_modal(&again);
        let _ = font_layout_button(run, &again, i18n::t("Close"));
        println!("F1_ACTUAL_RESIZE wide={wide_modal:?} compact={compact_modal:?} wide_again={again_modal:?}");
        assert!(
            (again_modal.width() - wide_modal.width()).abs() <= 2.0 && (again_modal.height() - wide_modal.height()).abs() <= 2.0,
            "actual re-expansion restores wide measured size instead of retaining compact cap"
        );
        assert!(run.doc.font_dialog && !run.doc.is_dirty());
        assert_eq!(status_input_trace(run.trace).len(), before, "resize no accidental format/raw");
        let (target, _) = run.target(&again);
        let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), true, false);
        let _ = run.settle();
        let rows = status_input_trace(run.trace);
        assert_eq!(&rows[before..], ["command||.uno:Bold|||||", "command||.uno:Italic|||||"], "current real post-resize action exactly");
        assert!(run.doc.font_dialog && run.doc.is_dirty() && run.doc.format.bold && run.doc.format.italic);
        run.escape();
        run.fresh_canvas();
    });
}

// A wide viewport must show the complete form rather than masking the preview
// behind a redundant body scroll. Prove the actual clipped text paint.
fn font_layout_complete_text(output: &egui::FullOutput, label: &str) -> egui::Rect {
    fn collect(shape: &egui::Shape, clip: egui::Rect, allowed: egui::Rect, label: &str, hits: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Text(text) if text.galley.text().trim() == label => {
                let actual = text.visual_bounding_rect();
                let clipped = actual.intersect(clip).intersect(allowed);
                if clipped.is_positive() && clipped.width() + 1.0 >= actual.width() && clipped.height() + 1.0 >= actual.height() {
                    hits.push(clipped);
                }
            }
            egui::Shape::Vec(children) => {
                for child in children {
                    collect(child, clip, allowed, label, hits);
                }
            }
            _ => {}
        }
    }
    let modal = font_layout_modal(output);
    let mut hits = Vec::new();
    for shape in &output.shapes {
        collect(&shape.shape, shape.clip_rect, modal, label, &mut hits);
    }
    assert_eq!(hits.len(), 1, "complete visible Font body text {label}: {hits:?}");
    hits[0]
}

#[test]
fn font_dialog_layout_actual_spacious_form_no_scroll() {
    for en in [true, false] {
        font_modal_fixture(en, |run| {
            run.viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
            run.scale = 1.;
            let shown = run.open();
            let modal = font_layout_modal(&shown);
            let (_, tab, _) = font_layout_button(run, &shown, i18n::t("Font"));
            let (_, close, _) = font_layout_button(run, &shown, i18n::t("Close"));
            let sample = i18n::tf("Preview: {font}", &[("font", run.doc.format.font_name)]);
            let anchors = |output: &egui::FullOutput| {
                [i18n::t("Font:"), i18n::t("Font style:"), i18n::t("Size:"), i18n::t("Effects"), i18n::t("Preview"), sample.as_str()]
                    .map(|label| font_layout_complete_text(output, label))
            };
            let initial = anchors(&shown);
            let relative = initial.map(|rect| rect.translate(-modal.min.to_vec2()));
            println!("F1_SPACIOUS_ACTUAL en={en} modal={modal:?} anchors={relative:?} close={close:?}");
            assert!((modal.width() - 503.).abs() <= 4. && (modal.height() - 510.).abs() <= 4., "actual target outer geometry");
            // Keep the reference English column anchors. The localized style column is
            // content-measured: a longer translated row must never clip to match an English x.
            for (index, target) in [33., 257.].into_iter().enumerate() {
                assert!((relative[index].left() - target).abs() <= 5., "actual stable column anchor {index}");
            }
            if en {
                assert!((relative[2].left() - 349.).abs() <= 5., "actual English Size anchor");
            }
            for label in ["Regular", "Italic", "Bold", "Bold Italic"] {
                let label = i18n::t(label);
                let text = font_layout_complete_text(&shown, label);
                let (_, row, _) = font_layout_button(run, &shown, label);
                assert!((row.height() - 22.).abs() < 1., "original row hit height: {row:?}");
                assert!(
                    text.left() - row.left() >= 3.0 && row.right() - text.right() >= 3.0,
                    "complete localized style label with row padding: {label}, {text:?} in {row:?}"
                );
                let size_gap = initial[2].left() - row.right();
                assert!((8.0..=14.0).contains(&size_gap), "actual Size stays separate from measured style rows: {size_gap}");
            }
            // Allow a small owned typography residual but require measurable progress
            // towards the target and reject the previous (+35/+75) section offsets.
            assert!((relative[0].top() - 92.).abs() <= 8., "actual first form label anchor");
            assert!((relative[3].top() - 253.).abs() <= 14., "actual Effects anchor");
            assert!((relative[4].top() - 356.).abs() <= 14., "actual Preview anchor");
            assert!(initial[5].bottom() < close.top(), "complete preview sample above true footer");
            let before = status_input_trace(run.trace).len();
            let (_, pointer) = run.target(&shown);
            let after = font_layout_wheel(run, pointer, -400.);
            assert_eq!(font_layout_modal(&after), modal);
            assert_eq!(anchors(&after), initial, "actual spacious form is fully visible and wheel must not shift it");
            assert_eq!(font_layout_button(run, &after, i18n::t("Font")).1, tab);
            let (_, after_close, close_pos) = font_layout_button(run, &after, i18n::t("Close"));
            assert_eq!(after_close, close);
            assert!(run.doc.font_dialog && !run.doc.is_dirty());
            assert_eq!(status_input_trace(run.trace).len(), before, "actual spacious wheel must not forward to Canvas");
            run.tap(close_pos, true);
            let _ = run.settle();
            assert!(!run.doc.font_dialog && !run.doc.is_dirty());
            assert_eq!(status_input_trace(run.trace).len(), before);
            run.fresh_canvas();
        });
    }
}
