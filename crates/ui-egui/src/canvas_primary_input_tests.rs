// Genuine synthetic egui canvas receipts and the existing private fake bridge;
// these tests do not read or write the OS clipboard or user documents.
#[derive(Clone, Debug)]
struct CanvasPrimaryPass {
    frame: u64,
    pass: u64,
    rect: egui::Rect,
    zoom: f32,
    events: Vec<egui::Event>,
}

fn canvas_primary_pass_key() -> egui::Id {
    egui::Id::unique("pho-docs-test-canvas-primary-pass")
}

/// Observe real geometry at the raw canvas input boundary, not a previous
/// frame's painted rectangle (scroll can settle by one logical pixel).
pub(super) fn canvas_primary_test_observe(ctx: &egui::Context, rect: egui::Rect, zoom: f32, events: &[egui::Event]) {
    let frame = ctx.cumulative_frame_nr();
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| {
        if let Some(mut receipts) = data.get_temp::<Vec<CanvasPrimaryPass>>(canvas_primary_pass_key()) {
            receipts.push(CanvasPrimaryPass { frame, pass, rect, zoom, events: events.to_vec() });
            data.insert_temp(canvas_primary_pass_key(), receipts);
        }
    });
}

fn canvas_primary_passes(ctx: &egui::Context) -> Vec<CanvasPrimaryPass> {
    ctx.data(|data| data.get_temp::<Vec<CanvasPrimaryPass>>(canvas_primary_pass_key())).unwrap_or_default()
}

fn canvas_primary_expected_row(ctx: &egui::Context, event: &egui::Event, kind: &str, pos: egui::Pos2) -> String {
    let passes = canvas_primary_passes(ctx);
    let observed = passes
        .iter()
        .find(|pass| pass.events.contains(event))
        .unwrap_or_else(|| panic!("actual canvas event boundary receipt for {event:?}, got {passes:?}"));
    canvas_primary_row(kind, observed.rect, pos, observed.zoom)
}

fn canvas_primary_probe_geometry(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64) -> (egui::Rect, egui::Rect) {
    doc.zoom_preset = None;
    doc.zoom = 1.0;
    let mut receipt = ClipboardProbeReceipt::default();
    let out = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
    let (page, clip) = clipboard_probe_geometry(&out, doc);
    let visible = page.intersect(clip);
    assert!(visible.width() > 400. && visible.height() > 200.);
    ctx.data_mut(|data| data.insert_temp(canvas_primary_pass_key(), Vec::<CanvasPrimaryPass>::new()));
    (page, visible)
}

fn canvas_primary_probe_rows(trace: &Path, before: usize) -> Vec<String> {
    status_input_trace(trace)[before..].to_vec()
}

fn canvas_primary_row(kind: &str, rect: egui::Rect, pos: egui::Pos2, zoom: f32) -> String {
    let (x, y) = bounded_canvas_point(rect, pos, zoom).unwrap_or_else(|| panic!("valid actual canvas point"));
    format!("mouse|{kind}||{x}|{y}||0|")
}

#[test]
fn canvas_primary_actual_ordered_split_and_batched_drag_receipts() {
    for read_only in [false, true] {
        for mode in ["split", "batched"] {
            clipboard_probe_fixture(&format!("canvas-primary-{mode}-read-{read_only}"), |ctx, doc, menu, trace, time| {
                doc.read_only_view = read_only;
                let (_page, visible) = canvas_primary_probe_geometry(ctx, doc, menu, time);
                let start = visible.left_top() + egui::vec2(100., 100.);
                let mid = start + egui::vec2(60., 0.);
                let end = start + egui::vec2(125., 0.);
                assert!(visible.contains(start) && visible.contains(end));
                let before = status_input_trace(trace).len();
                let mut receipt = ClipboardProbeReceipt::default();
                let down = status_input_button(start, true);
                let up = status_input_button(end, false);
                let move_mid = egui::Event::PointerMoved(mid);
                let move_end = egui::Event::PointerMoved(end);
                let supplied = vec![egui::Event::PointerMoved(start), down.clone(), move_mid.clone(), move_end.clone(), up.clone()];
                if mode == "split" {
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., supplied[..2].to_vec(), &mut receipt);
                    assert!(doc.canvas_primary_active(), "successful real down started generation");
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![move_mid.clone()], &mut receipt);
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![move_end.clone()], &mut receipt);
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![up.clone()], &mut receipt);
                } else {
                    let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., supplied, &mut receipt);
                }
                let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
                let delivered = receipt.raw.iter().flatten().collect::<Vec<_>>();
                let order = [&down, &move_mid, &move_end, &up]
                    .map(|event| delivered.iter().position(|actual| *actual == event).unwrap_or_else(|| panic!("actual delivered {event:?}")));
                assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "actual raw drag order");
                let moves_up_same_pass = receipt.raw.iter().any(|raw| [&move_mid, &move_end, &up].into_iter().all(|event| raw.contains(event)));
                let canvas_passes = canvas_primary_passes(ctx);
                let down_pass = canvas_passes.iter().find(|pass| pass.events.contains(&down)).expect("actual canvas down receipt");
                let movement_up = canvas_passes.iter().find(|pass| [&move_mid, &move_end, &up].into_iter().all(|event| pass.events.contains(event)));
                if mode == "split" {
                    assert!(!moves_up_same_pass && movement_up.is_none(), "separate platform input frames cannot be the same pass");
                } else {
                    // Pinned Craft splits the supplied single burst into its
                    // accepted Down pass and a following actual Move/Move/Up
                    // pass. The final primary_down of the latter is false:
                    // this is the exact fast native failure boundary.
                    let motion_pass = movement_up.unwrap_or_else(|| panic!("actual both Moves and Up in one canvas pass: {canvas_passes:?}"));
                    assert!(moves_up_same_pass);
                    assert!(down_pass.pass < motion_pass.pass && down_pass.frame <= motion_pass.frame, "actual earlier accepted Down");
                    assert!(!motion_pass.events.contains(&down));
                    let indexes = [&move_mid, &move_end, &up]
                        .map(|event| motion_pass.events.iter().position(|actual| actual == event).expect("actual motion+release"));
                    assert!(indexes.windows(2).all(|pair| pair[0] < pair[1]));
                }
                let rows = canvas_primary_probe_rows(trace, before);
                let expected = [
                    canvas_primary_expected_row(ctx, &down, "button_down", start),
                    canvas_primary_expected_row(ctx, &move_mid, "move", mid),
                    canvas_primary_expected_row(ctx, &move_end, "move", end),
                    canvas_primary_expected_row(ctx, &up, "button_up", end),
                ];
                let order = expected
                    .iter()
                    .map(|row| rows.iter().position(|actual| actual == row).unwrap_or_else(|| panic!("missing {row} in {rows:?}")))
                    .collect::<Vec<_>>();
                assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "native movement must precede matching up");
                assert_eq!(rows.iter().filter(|row| row.starts_with("mouse|button_down|")).count(), 1);
                assert_eq!(rows.iter().filter(|row| row.starts_with("mouse|button_up|")).count(), 1);
                assert!(rows.iter().all(|row| row.starts_with("mouse|")));
                assert!(receipt.copies.is_empty() && receipt.requests.is_empty());
                assert!(!doc.canvas_primary_active() && !doc.is_dirty());
                println!(
                    "CANVAS_PRIMARY_ORDER mode={mode} read_only={read_only} actual_moves_up_same_pass={moves_up_same_pass} frames={:?} canvas_frames_passes={:?} rows={rows:?}",
                    receipt.real_frames,
                    canvas_passes.iter().map(|p| (p.frame, p.pass)).collect::<Vec<_>>()
                );
            });
        }
    }
}

#[test]
fn canvas_primary_local_raw_all_events_one_pass_without_craft_split() {
    // Separate local route proof: plain egui context, no Craft input
    // integration. Do not claim the actual rendered host used one pass.
    clipboard_probe_fixture("canvas-primary-local-all-in-one", |_host, doc, _menu, trace, _time| {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let rect = egui::Rect::from_min_size(egui::pos2(10., 10.), egui::vec2(500., 500.));
        doc.zoom = 1.;
        let start = egui::pos2(100., 120.);
        let mid = egui::pos2(150., 120.);
        let end = egui::pos2(200., 120.);
        let down = status_input_button(start, true);
        let move_mid = egui::Event::PointerMoved(mid);
        let move_end = egui::Event::PointerMoved(end);
        let up = status_input_button(end, false);
        let supplied = vec![egui::Event::PointerMoved(start), down.clone(), move_mid.clone(), move_end.clone(), up.clone()];
        ctx.data_mut(|data| data.insert_temp(canvas_primary_pass_key(), Vec::<CanvasPrimaryPass>::new()));
        let before = status_input_trace(trace).len();
        let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(rect), events: supplied, ..Default::default() }, |ui| {
            let _ = process_canvas_input(doc, ui, rect, rect, None, &mut StatusCanvasInput::default());
        });
        output.textures_delta.clear();
        let passes = canvas_primary_passes(&ctx);
        let one_pass = passes
            .iter()
            .find(|pass| [&down, &move_mid, &move_end, &up].into_iter().all(|event| pass.events.contains(event)))
            .unwrap_or_else(|| panic!("actual local all-in-one input: {passes:?}"));
        let indexes =
            [&down, &move_mid, &move_end, &up].map(|event| one_pass.events.iter().position(|actual| actual == event).expect("actual local input"));
        assert!(indexes.windows(2).all(|pair| pair[0] < pair[1]));
        let rows = canvas_primary_probe_rows(trace, before);
        assert_eq!(
            rows,
            [
                canvas_primary_expected_row(&ctx, &down, "button_down", start),
                canvas_primary_expected_row(&ctx, &move_mid, "move", mid),
                canvas_primary_expected_row(&ctx, &move_end, "move", end),
                canvas_primary_expected_row(&ctx, &up, "button_up", end),
            ]
        );
        assert!(!doc.canvas_primary_active() && !doc.is_dirty());
        println!("CANVAS_PRIMARY_LOCAL all-in-one frame={} pass={} rows={rows:?}", one_pass.frame, one_pass.pass);
    });
}

#[test]
fn canvas_primary_actual_bounded_release_and_non_canvas_origin() {
    clipboard_probe_fixture("canvas-primary-bounded-release", |ctx, doc, menu, trace, time| {
        let (page, visible) = canvas_primary_probe_geometry(ctx, doc, menu, time);
        let inside = visible.left_top() + egui::vec2(120., 100.);
        let outside = egui::pos2(page.left() - 30., inside.y);
        assert!(ctx.content_rect().contains(outside) && !page.contains(outside));
        let before = status_input_trace(trace).len();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![egui::Event::PointerMoved(inside), status_input_button(inside, true)],
            &mut receipt,
        );
        assert!(doc.canvas_primary_active());
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![egui::Event::PointerMoved(outside), status_input_button(outside, false)],
            &mut receipt,
        );
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(!doc.canvas_primary_active());
        assert!(receipt.raw.iter().flatten().any(|e| e == &status_input_button(outside, false)), "actual matching release outside canvas");
        let rows = canvas_primary_probe_rows(trace, before);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
        let release = canvas_primary_expected_row(ctx, &status_input_button(outside, false), "button_up", outside);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).collect::<Vec<_>>(), [&release]);
        // Starting the next real gesture outside visible paper cannot
        // manufacture an engine down/Move/up by entering the page.
        let before = status_input_trace(trace).len();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![egui::Event::PointerMoved(outside), status_input_button(outside, true)],
            &mut receipt,
        );
        assert!(!doc.canvas_primary_active());
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::PointerMoved(inside)], &mut receipt);
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![status_input_button(inside, false)], &mut receipt);
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        assert!(receipt.raw.iter().flatten().any(|e| e == &status_input_button(inside, false)));
        assert!(canvas_primary_probe_rows(trace, before).is_empty());
        assert!(!doc.canvas_primary_active() && !doc.is_dirty());
    });
}

#[test]
fn canvas_primary_actual_focus_loss_retires_only_accepted_generation() {
    clipboard_probe_fixture("canvas-primary-focus-loss", |ctx, doc, menu, trace, time| {
        let (_page, visible) = canvas_primary_probe_geometry(ctx, doc, menu, time);
        let start = visible.left_top() + egui::vec2(120., 100.);
        let before = status_input_trace(trace).len();
        let mut receipt = ClipboardProbeReceipt::default();
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![egui::Event::PointerMoved(start), status_input_button(start, true)],
            &mut receipt,
        );
        assert!(doc.canvas_primary_active());
        let accepted = canvas_primary_probe_rows(trace, before);
        let expected_down = canvas_primary_expected_row(ctx, &status_input_button(start, true), "button_down", start);
        assert_eq!(accepted.first(), Some(&expected_down));
        let last = accepted.last().expect("last accepted native point");
        assert!(last.starts_with("mouse|move|") || last.starts_with("mouse|button_down|"));
        let release = last.replace("mouse|move|", "mouse|button_up|").replace("mouse|button_down|", "mouse|button_up|");
        let _ = clipboard_probe_frame(ctx, doc, menu, time, 1920., vec![egui::Event::WindowFocused(false)], &mut receipt);
        assert!(receipt.raw.iter().flatten().any(|e| matches!(e, egui::Event::WindowFocused(false))), "actual platform focus loss receipt");
        assert!(!doc.canvas_primary_active());
        let _ = clipboard_probe_frame(
            ctx,
            doc,
            menu,
            time,
            1920.,
            vec![egui::Event::WindowFocused(true), status_input_button(start, false)],
            &mut receipt,
        );
        let _ = clipboard_probe_drain(ctx, doc, menu, time, 1920., &mut receipt);
        let rows = canvas_primary_probe_rows(trace, before);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).collect::<Vec<_>>(), [&release]);
        assert!(!doc.canvas_primary_active() && !doc.is_dirty());
    });
}
