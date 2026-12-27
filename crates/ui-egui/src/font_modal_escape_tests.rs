// Font-only Escape generation and dismissal regressions. Real shell and AT/paint,
// synthetic document/bridge, no platform clipboard or LibreOffice process.
#[derive(Default)]
struct FontEscapeWitness {
    raw: Vec<egui::Event>,
    craft_held: bool,
    egui_held: bool,
    cancel_plain: bool,
    actual_at: bool,
    prior_font: bool,
    focused: bool,
    joint_stripped: bool,
    joint_raw: bool,
}

fn font_escape_key(pressed: bool, repeat: bool) -> egui::Event {
    egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat, modifiers: egui::Modifiers::NONE }
}

fn font_escape_frame(
    run: &mut FontModalTest<'_>,
    events: Vec<egui::Event>,
    at: Option<ModalAtId>,
    discard: bool,
    focused: bool,
) -> (egui::FullOutput, FontEscapeWitness) {
    run.time += 0.045;
    let mut delivered = vec![false; events.len()];
    let mut input = egui::RawInput { screen_rect: Some(run.viewport), time: Some(run.time), events: events.clone(), focused, ..Default::default() };
    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("actual root viewport")).native_pixels_per_point = Some(run.scale);
    let ctx = run.ctx;
    let doc = &mut *run.doc;
    let menu = run.menu;
    let mut witness = FontEscapeWitness::default();
    let mut out = ctx.run_ui(input, |ui| {
        let raw = ui.input(|i| i.events.clone());
        let craft_held = pho_ui::runtime::keys::held(ctx).iter().any(|key| key.to_egui() == egui::Key::Escape);
        let egui_held = ui.input(|i| i.key_down(egui::Key::Escape));
        let cancel_plain = pho_ui::runtime::keys::escape_mods(ctx).is_some_and(|mods| mods.is_none());
        let actual_at = at.is_some_and(|id| {
            raw.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==id&&r.action==ModalAtAction::Click))
        });
        let prior_font = FontModalPointerRoute::exclusive(doc, ctx)
            && ctx.data(|data| data.get_temp::<FontModalPointerRoute>(font_modal_pointer_id(doc))).and_then(|route| route.live).is_some_and(|live| {
                live.frame.checked_add(1) == Some(ctx.cumulative_frame_nr())
                    && live.pass.checked_add(1) == Some(ctx.cumulative_pass_nr())
                    && pho_ui::runtime::overlay::is_top_modal(ctx, live.id)
            });
        let keyed = pho_ui::runtime::keys::keyed(ctx);
        let raw_down = raw.contains(&font_escape_key(true, false));
        let stripped = prior_font && keyed && cancel_plain && craft_held && !egui_held && !raw_down;
        let raw_modal = prior_font && keyed && !cancel_plain && craft_held && egui_held && raw_down;
        witness.joint_stripped |= stripped && (at.is_none() || actual_at);
        witness.joint_raw |= raw_modal && (at.is_none() || actual_at);
        witness.actual_at |= actual_at;
        witness.prior_font |= prior_font;
        witness.craft_held = craft_held;
        witness.egui_held = egui_held;
        witness.cancel_plain |= cancel_plain;
        witness.focused = ui.input(|i| i.focused);
        for (event, seen) in events.iter().zip(&mut delivered) {
            *seen |= raw.contains(event);
        }
        witness.raw.extend(raw);
        if discard && ctx.current_pass_index() == 0 {
            ctx.request_discard("Font Escape ownership across real discarded pass");
        }
        let _ = show_document(doc, ui, menu);
    });
    assert_eq!(out.pixels_per_point, run.scale);
    assert_eq!(witness.focused, focused);
    for (event, seen) in events.iter().zip(delivered) {
        if matches!(
            event,
            egui::Event::PointerMoved(_)
                | egui::Event::PointerButton { .. }
                | egui::Event::MouseWheel { .. }
                | egui::Event::PointerGone
                | egui::Event::WindowFocused(_)
        ) {
            assert!(seen, "actual physical event {event:?}");
        }
    }
    if at.is_some() {
        assert!(witness.actual_at, "actual current matching AT click");
    }
    if discard {
        assert!(out.platform_output.num_completed_passes >= 2, "actual discard");
    }
    out.textures_delta.clear();
    (out, witness)
}

fn font_escape_checkbox_indicator(shape: &egui::Shape, clip: egui::Rect, bounds: egui::Rect, viewport: egui::Rect, hits: &mut Vec<egui::Rect>) {
    match shape {
        egui::Shape::Rect(r)
            if r.fill.a() > 0
                && (r.rect.width() - bounds.width()).abs() <= 2.
                && r.rect.height() <= bounds.height() + 2.
                && (r.rect.center() - bounds.center()).length() <= 4. =>
        {
            let hit = r.rect.intersect(clip).intersect(bounds).intersect(viewport);
            if hit.is_positive() && hit.width() + 1. >= r.rect.width() && hit.height() + 1. >= r.rect.height() && !hits.contains(&hit) {
                hits.push(hit);
            }
        }
        egui::Shape::Vec(children) => {
            for s in children {
                font_escape_checkbox_indicator(s, clip, bounds, viewport, hits);
            }
        }
        _ => {}
    }
}

fn font_escape_subscript(run: &FontModalTest<'_>, output: &egui::FullOutput) -> ModalAtId {
    let tree = font_modal_tree(output);
    let members = font_modal_members(tree);
    let mut actual = Vec::new();
    for (id, n) in &tree.nodes {
        if !members.contains(id)
            || n.role() != ModalAtRole::CheckBox
            || n.label() != Some(i18n::t("Subscript"))
            || n.is_disabled()
            || !n.supports_action(ModalAtAction::Click)
        {
            continue;
        }
        if let Some(bounds) = font_modal_bounds(n) {
            let mut hits = Vec::new();
            for s in &output.shapes {
                font_escape_checkbox_indicator(&s.shape, s.clip_rect, bounds, run.viewport, &mut hits);
            }
            if hits.len() == 1 {
                actual.push(*id);
            }
        }
    }
    assert_eq!(actual.len(), 1, "actual unique visible Subscript indicator after wheel");
    actual[0]
}

#[test]
fn font_modal_escape_ordered_raw_generation() {
    let mut route = FontModalPointerRoute::default();
    let down = font_escape_key(true, false);
    let repeat = font_escape_key(true, true);
    let up = font_escape_key(false, false);
    assert_eq!(route.classify(std::slice::from_ref(&down), false).events, [false]);
    assert_eq!(route.classify(std::slice::from_ref(&repeat), true).events, [false]);
    assert_eq!(route.classify(std::slice::from_ref(&down), true).events, [false], "continuing Canvas held key never adopted");
    assert_eq!(route.classify(std::slice::from_ref(&up), true).events, [false]);
    assert_eq!(route.classify(std::slice::from_ref(&down), true).events, [true]);
    assert_eq!(route.classify(std::slice::from_ref(&repeat), false).events, [true]);
    assert_eq!(
        route
            .classify(
                &[status_input_key(egui::Key::F2, true, egui::Modifiers::NONE), status_input_key(egui::Key::F2, false, egui::Modifiers::NONE)],
                false
            )
            .events,
        [false, false],
        "Escape-only scope never adopts unrelated keys"
    );
    assert_eq!(route.classify(&[egui::Event::PointerGone], false).events, [false]);
    assert!(route.escape_owned);
    assert_eq!(route.classify(&[egui::Event::WindowFocused(false)], false).events, [false]);
    assert!(route.escape_owned && !route.escape_held);
    assert_eq!(route.classify(&[up.clone(), down.clone(), up.clone()], false).events, [true, false, false]);
    assert_eq!(route.classify(std::slice::from_ref(&down), true).events, [true]);
    let _ = route.classify(&[egui::Event::WindowFocused(false)], false);
    assert_eq!(route.classify(&[down, up], false).events, [false, false], "actual fresh key replaces abandoned origin");
    assert!(!route.escape_owned);
}

#[test]
fn font_modal_escape_checkbox_dismissal_wins_current_at() {
    // 36 actual cases: same control, languages, direct and resized geometry,
    // both input orders, real discard, and ordinary Escape/current AT positives.
    for en in [true, false] {
        for geometry in ["wide", "compact", "held-resize"] {
            for case in 0..6 {
                font_modal_fixture(en, |run| {
                    run.viewport = egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        if geometry == "compact" { egui::vec2(640., 480.) } else { egui::vec2(1920., 1032.) },
                    );
                    run.scale = if geometry == "compact" { 1.25 } else { 1. };
                    let mut shown = run.open();
                    let before = status_input_trace(run.trace).len();
                    let initial = run.doc.format.clone();
                    if geometry == "held-resize" {
                        let (_, press) = run.target(&shown);
                        let _ = run.frame(vec![egui::Event::PointerMoved(press), status_input_button(press, true)], false, None, true, false);
                        run.viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.));
                        run.scale = 1.25;
                        let compact = run.settle();
                        let (_, rel) = run.painted_button(&compact, i18n::t("Bold"));
                        let _ = run.frame(vec![egui::Event::PointerMoved(rel), status_input_button(rel, false)], false, None, false, false);
                        shown = run.settle();
                        assert_eq!(status_input_trace(run.trace).len(), before);
                    }
                    let (_, pos) = run.target(&shown);
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -400.),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    };
                    let _ = font_escape_frame(run, vec![egui::Event::PointerMoved(pos), wheel], None, false, true);
                    let scrolled = run.settle();
                    let target = font_escape_subscript(run, &scrolled);
                    assert_eq!(status_input_trace(run.trace).len(), before);
                    if case == 1 {
                        let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), true, false);
                        let _ = run.settle();
                        let rows = status_input_trace(run.trace);
                        assert!(run.doc.font_dialog && run.doc.is_dirty() && run.doc.format.subscript);
                        assert_eq!(&rows[before..], ["command||.uno:SubScript|||||"]);
                        run.escape();
                        run.fresh_canvas();
                        return;
                    }
                    let esc = font_escape_key(true, false);
                    let at = dux1a_at(target, ModalAtAction::Click);
                    let ev = match case {
                        0 => vec![esc],
                        2 | 4 => vec![esc, at],
                        3 | 5 => vec![at, esc],
                        _ => unreachable!(),
                    };
                    let (_, receipt) = font_escape_frame(run, ev, (case != 0).then_some(target), case >= 4, true);
                    assert!(receipt.joint_stripped, "real scoped stripped Cancel and current AT in same pass, {geometry}/{case}/{en}");
                    let _ = run.frame(vec![font_escape_key(false, false)], false, None, false, false);
                    let _ = run.settle();
                    assert!(
                        !run.doc.font_dialog && !run.doc.is_dirty() && run.doc.format == initial,
                        "actual dismissal must win {geometry}/{case}/{en}"
                    );
                    assert_eq!(status_input_trace(run.trace).len(), before, "no stale formatting/raw after close");
                    run.fresh_canvas();
                });
            }
        }
    }
}

fn font_escape_popup(run: &mut FontModalTest<'_>, shown: &egui::FullOutput, color: bool) -> (ModalAtId, egui::Pos2) {
    let selected = if color {
        run.doc.format.text_color
    } else if run.doc.format.underline {
        i18n::t("Single")
    } else {
        i18n::t("None")
    };
    let option = if color { "Red" } else { i18n::t("Single") };
    let tree = font_modal_tree(shown);
    let members = font_modal_members(tree);
    let mut controls = Vec::new();
    for (id, n) in &tree.nodes {
        if !members.contains(id) || n.role() != ModalAtRole::ComboBox || n.value().or(n.label()) != Some(selected) || n.is_disabled() {
            continue;
        }
        if let Some(bounds) = font_modal_bounds(n) {
            let mut hits = Vec::new();
            for s in &shown.shapes {
                font_modal_painted_text(&s.shape, s.clip_rect, bounds.intersect(run.viewport), selected, &mut hits);
            }
            if hits.len() == 1 {
                controls.push(hits[0].center());
            }
        }
    }
    assert_eq!(controls.len(), 1, "unique actual visible picker");
    let old: std::collections::HashSet<_> = tree.nodes.iter().map(|(id, _)| *id).collect();
    run.tap(controls[0], true);
    let popup = run.settle();
    let t = font_modal_tree(&popup);
    let mut actual = Vec::new();
    for (id, n) in &t.nodes {
        // The diagnostic proved the second Single candidate is the Line spacing
        // ComboBox, not an option. Only the actual new painted Button qualifies.
        if old.contains(id)
            || n.role() != ModalAtRole::Button
            || n.label().or(n.value()) != Some(option)
            || n.is_disabled()
            || !n.supports_action(ModalAtAction::Click)
        {
            continue;
        }
        if let Some(bounds) = font_modal_bounds(n) {
            let mut hits = Vec::new();
            for s in &popup.shapes {
                font_modal_painted_text(&s.shape, s.clip_rect, bounds.intersect(run.viewport), option, &mut hits);
            }
            if hits.len() == 1 {
                actual.push((*id, hits[0].center()));
            }
        }
    }
    assert_eq!(actual.len(), 1, "unique current actual option Button");
    actual[0]
}

#[test]
fn font_modal_escape_raw_picker_generation() {
    for wide in [true, false] {
        for color in [true, false] {
            for joint in [true, false] {
                font_modal_fixture(wide, |run| {
                    let shown = run.open();
                    let before = status_input_trace(run.trace).len();
                    let initial = run.doc.format.clone();
                    let (target, pos) = font_escape_popup(run, &shown, color);
                    let cmd = if color { "command||.uno:FontColor|||||" } else { "command||.uno:Underline|||||" };
                    if !joint {
                        let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), true, false);
                        let _ = run.settle();
                        let rows = status_input_trace(run.trace);
                        assert!(
                            run.doc.font_dialog
                                && run.doc.is_dirty()
                                && if color { run.doc.format.text_color == "Red" } else { run.doc.format.underline }
                        );
                        assert_eq!(&rows[before..], [cmd]);
                        return;
                    }
                    let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, true, false);
                    let (_, receipt) =
                        font_escape_frame(run, vec![font_escape_key(true, false), dux1a_at(target, ModalAtAction::Click)], Some(target), false, true);
                    assert!(receipt.joint_raw, "actual Font popup raw fresh Escape with AT");
                    let _ = font_escape_frame(run, vec![font_escape_key(true, true)], None, false, true);
                    let _ = run.frame(vec![font_escape_key(false, false)], false, None, false, false);
                    let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
                    let closed = run.settle();
                    assert!(!run.doc.font_dialog && !run.doc.is_dirty() && run.doc.format == initial);
                    assert!(!font_modal_tree(&closed).nodes.iter().any(|(id, _)| *id == target), "actual retired popup option absent");
                    let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), false, false);
                    let _ = run.settle();
                    assert_eq!(status_input_trace(run.trace).len(), before, "no stale formatting, repeat, up or old option");
                    run.fresh_canvas();
                    let current = run.open();
                    let (fresh, _) = font_escape_popup(run, &current, color);
                    let before = status_input_trace(run.trace).len();
                    let _ = run.frame(vec![dux1a_at(fresh, ModalAtAction::Click)], false, Some(fresh), true, false);
                    let _ = run.settle();
                    let rows = status_input_trace(run.trace);
                    assert!(run.doc.font_dialog && if color { run.doc.format.text_color == "Red" } else { run.doc.format.underline });
                    assert_eq!(&rows[before..], [cmd]);
                });
            }
        }
    }
}

fn font_escape_focus(run: &mut FontModalTest<'_>, focused: bool) {
    let mut ev = Vec::new();
    if !focused {
        ev.push(egui::Event::PointerGone);
    }
    ev.push(egui::Event::WindowFocused(focused));
    let (_, receipt) = font_escape_frame(run, ev, None, false, focused);
    assert!(!receipt.craft_held && !receipt.egui_held, "both actual Escape held states absent after explicit focus event");
}

fn font_escape_fresh_canvas_pair(run: &mut FontModalTest<'_>) {
    run.fresh_canvas();
    let before = status_input_trace(run.trace).len();
    let (_, down) = font_escape_frame(run, vec![font_escape_key(true, false)], None, false, true);
    let (_, up) = font_escape_frame(run, vec![font_escape_key(false, false)], None, false, true);
    let _ = run.settle();
    let rows = status_input_trace(run.trace);
    assert!(down.craft_held && down.egui_held && down.raw.contains(&font_escape_key(true, false)));
    assert!(!up.craft_held && !up.egui_held && up.raw.contains(&font_escape_key(false, false)));
    assert_eq!(&rows[before..], ["key|key_input||||||1281", "key|key_up||||||1281"]);
}

fn font_escape_current_x(run: &FontModalTest<'_>, shown: &egui::FullOutput) -> ModalAtId {
    let tree = font_modal_tree(shown);
    let members = font_modal_members(tree);
    let mut ids = Vec::new();
    for (id, h) in &tree.nodes {
        if !members.contains(id) || h.role() != ModalAtRole::Heading || h.label() != Some(i18n::t("Font")) {
            continue;
        }
        let header = font_modal_bounds(h).unwrap_or_else(|| panic!("actual header"));
        for (child, n) in &tree.nodes {
            if h.children().contains(child)
                && n.role() == ModalAtRole::Button
                && !n.is_disabled()
                && n.supports_action(ModalAtAction::Click)
                && ["Close", i18n::t("Close")].contains(&n.label().unwrap_or(""))
                && font_modal_bounds(n).is_some_and(|b| b.intersect(header).intersect(run.viewport).is_positive())
            {
                ids.push(*child);
            }
        }
    }
    assert_eq!(ids.len(), 1, "actual title X");
    ids[0]
}

#[test]
fn font_modal_escape_focus_loss_and_genuine_canvas_origin() {
    for wide in [true, false] {
        for focus in ["explicit-delayed", "explicit-abandoned", "focus-only-pre-focus", "focus-only-canvas"] {
            font_modal_fixture(wide, |run| {
                let shown = run.open();
                let before = status_input_trace(run.trace).len();
                let (target, pos) = font_escape_popup(run, &shown, true);
                let _ = run.frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)], false, None, true, false);
                let (_, receipt) =
                    font_escape_frame(run, vec![font_escape_key(true, false), dux1a_at(target, ModalAtAction::Click)], Some(target), false, true);
                assert!(receipt.joint_raw);
                if focus.starts_with("focus-only") {
                    // Actual focused=false without WindowFocused does not end the
                    // pinned key generation: both held states still prove it.
                    let (_, lost) = font_escape_frame(run, vec![egui::Event::PointerGone], None, false, false);
                    let (_, gained) = font_escape_frame(run, vec![], None, false, true);
                    assert!(lost.craft_held && lost.egui_held && gained.craft_held && gained.egui_held);
                    let initial = run.doc.format.clone();
                    if focus == "focus-only-pre-focus" {
                        // The original pre-focus sequence was observed on both
                        // merged baseline and candidate: Craft withholds the old
                        // repeat and up, leaving egui's hold after Craft releases.
                        let (_, repeat) = font_escape_frame(run, vec![font_escape_key(true, false)], None, false, true);
                        assert!(
                            repeat.raw.is_empty() && repeat.craft_held && repeat.egui_held && !repeat.cancel_plain,
                            "actual old pre-focus repeat withheld, not a fresh key: {:?}",
                            repeat.raw
                        );
                        let (_, up) = font_escape_frame(run, vec![font_escape_key(false, false)], None, false, true);
                        assert!(up.raw.is_empty() && !up.craft_held && up.egui_held, "actual withheld old up leaves split held state: {:?}", up.raw);
                        let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
                        let _ = run.settle();
                        assert!(!run.doc.font_dialog && !run.doc.is_dirty() && run.doc.format == initial);
                        assert_eq!(status_input_trace(run.trace).len(), before, "withheld repeat/up and old pointer never forward");
                        // A supplied key now would still normalize as repeat. Do
                        // not claim a new generation until actual focus events
                        // end BOTH held states.
                        font_escape_focus(run, false);
                        font_escape_focus(run, true);
                        font_escape_fresh_canvas_pair(run);
                    } else {
                        let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
                        let _ = run.settle();
                        assert!(!run.doc.font_dialog && !run.doc.is_dirty() && run.doc.format == initial);
                        assert_eq!(status_input_trace(run.trace).len(), before, "clean close before actual Canvas positive");
                        run.fresh_canvas();
                        let before_repeat = status_input_trace(run.trace).len();
                        let (_, repeat) = font_escape_frame(run, vec![font_escape_key(true, false)], None, false, true);
                        assert!(
                            repeat.raw.contains(&font_escape_key(true, true)) && repeat.craft_held && repeat.egui_held && !repeat.cancel_plain,
                            "actual Canvas-focused old normalized repeat: {:?}",
                            repeat.raw
                        );
                        let (_, up) = font_escape_frame(run, vec![font_escape_key(false, false)], None, false, true);
                        assert!(
                            up.raw.contains(&font_escape_key(false, false)) && !up.craft_held && !up.egui_held,
                            "actual delivered old up ends both holds: {:?}",
                            up.raw
                        );
                        let _ = run.settle();
                        assert!(!run.doc.font_dialog && run.doc.format == initial);
                        assert_eq!(status_input_trace(run.trace).len(), before_repeat, "old Font-owned repeat/up cannot leak to real Canvas");
                        font_escape_fresh_canvas_pair(run);
                    }
                    return;
                }
                font_escape_focus(run, false);
                font_escape_focus(run, true);
                if focus != "explicit-abandoned" {
                    let (_, up) = font_escape_frame(run, vec![font_escape_key(false, false)], None, false, true);
                    assert!(up.raw.contains(&font_escape_key(false, false)), "actual delayed old raw up");
                }
                let _ = run.frame(vec![status_input_button(pos, false)], false, None, false, false);
                let _ = run.settle();
                assert!(!run.doc.font_dialog && !run.doc.is_dirty());
                assert_eq!(status_input_trace(run.trace).len(), before, "modal old generation never leaks");
                font_escape_fresh_canvas_pair(run);
            });
        }
        for lose_focus in [true, false] {
            font_modal_fixture(wide, |run| {
                run.fresh_canvas();
                let before = status_input_trace(run.trace).len();
                let (_, down) = font_escape_frame(run, vec![font_escape_key(true, false)], None, false, true);
                assert!(down.raw.contains(&font_escape_key(true, false)) && down.craft_held && down.egui_held);
                let rows = status_input_trace(run.trace);
                assert_eq!(&rows[before..], ["key|key_input||||||1281"]);
                let launcher = run.launcher();
                let (id, bounds, node) = font_probe_node(font_modal_tree(&launcher), i18n::t("Font dialog launcher"));
                assert!(!node.is_disabled() && bounds.intersect(run.viewport).is_positive());
                let _ = run.frame(vec![dux1a_at(id, ModalAtAction::Click)], false, Some(id), false, false);
                let shown = run.settle();
                assert!(run.doc.font_dialog);
                if lose_focus {
                    font_escape_focus(run, false);
                    font_escape_focus(run, true);
                } else {
                    let (target, _) = run.target(&shown);
                    let before = status_input_trace(run.trace).len();
                    let (_, receipt) = font_escape_frame(
                        run,
                        vec![status_input_key(egui::Key::F2, true, egui::Modifiers::NONE), dux1a_at(target, ModalAtAction::Click)],
                        Some(target),
                        false,
                        true,
                    );
                    assert!(!receipt.cancel_plain && receipt.craft_held && receipt.egui_held, "old Canvas Escape and unrelated key, no new Cancel");
                    let _ = run.frame(vec![status_input_key(egui::Key::F2, false, egui::Modifiers::NONE)], false, None, false, false);
                    let _ = run.settle();
                    let rows = status_input_trace(run.trace);
                    assert_eq!(&rows[before..], ["command||.uno:Bold|||||", "command||.uno:Italic|||||"]);
                }
                let current = run.settle();
                let close = font_escape_current_x(run, &current);
                let _ = run.frame(vec![dux1a_at(close, ModalAtAction::Click)], false, Some(close), true, false);
                let _ = run.settle();
                assert!(!run.doc.font_dialog);
                let before = status_input_trace(run.trace).len();
                let (_, up) = font_escape_frame(run, vec![font_escape_key(false, false)], None, false, true);
                let _ = run.settle();
                let rows = status_input_trace(run.trace);
                assert!(up.raw.contains(&font_escape_key(false, false)));
                assert_eq!(&rows[before..], ["key|key_up||||||1281"], "true prior Canvas origin release preserved");
                font_escape_fresh_canvas_pair(run);
            });
        }
        font_modal_fixture_with_error(wide, true, |run| {
            let shown = run.open();
            let (target, _) = run.target(&shown);
            let _ = run.frame(vec![dux1a_at(target, ModalAtAction::Click)], false, Some(target), true, false);
            let overlay = run.settle();
            assert!(run.doc.font_dialog && run.doc.dialog.is_some());
            assert_eq!(font_modal_tree(&overlay).nodes.iter().filter(|(_, n)| n.role() == ModalAtRole::AlertDialog).count(), 1);
            let before = status_input_trace(run.trace).len();
            let (_, receipt) = font_escape_frame(run, vec![font_escape_key(true, false)], None, false, true);
            assert!(receipt.cancel_plain && !receipt.prior_font, "real competing Notice owns Cancel, not Font");
            let _ = run.frame(vec![font_escape_key(false, false)], false, None, false, false);
            let _ = run.settle();
            assert!(run.doc.font_dialog && run.doc.dialog.is_none(), "Notice closes but Font remains");
            assert_eq!(status_input_trace(run.trace).len(), before);
        });
    }
}
