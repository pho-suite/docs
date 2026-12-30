// All product-proof workflows draw actual Workspace::show with the same
// app-local output plugin installed after Craft. No native host executes
// viewport commands: only known synthetic fake-bridge Paste is supplied.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum RootPasteTestLate {
    #[default]
    None,
    DiscardWithModal,
    Denied,
    OtherFocus,
    OtherOutput,
}

#[derive(Clone, Copy, Debug)]
struct RootPasteTestCanvas {
    viewport: egui::ViewportId,
    frame: u64,
    pass: u64,
    id: egui::Id,
    visible: egui::Rect,
    hit: egui::Rect,
    enabled: bool,
    blocked: bool,
}

fn root_paste_test_canvas_key(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("pho-docs-test-root-paste-actual-canvas", viewport))
}

pub(super) fn root_paste_test_observe_canvas(ctx: &egui::Context, response: &egui::Response, page: egui::Rect, blocked: bool) {
    if ctx.data(|data| data.get_temp::<bool>(egui::Id::unique("pho-docs-test-root-paste-observe"))).unwrap_or(false) {
        let receipt = RootPasteTestCanvas {
            viewport: ctx.viewport_id(),
            frame: ctx.cumulative_frame_nr(),
            pass: ctx.cumulative_pass_nr(),
            id: response.id,
            visible: page.intersect(response.interact_rect),
            hit: response.interact_rect,
            enabled: response.enabled(),
            blocked,
        };
        ctx.data_mut(|data| data.insert_temp(root_paste_test_canvas_key(receipt.viewport), receipt));
    }
}

#[derive(Clone, Debug)]
struct RootPasteTestEnd {
    frame: u64,
    pass: u64,
    seal: bool,
    focus: Option<egui::Id>,
    requested_discard: bool,
    will_discard: bool,
    request_count: usize,
    actual_focus: Option<egui::Id>,
    at_focus: Option<egui::accesskit::NodeId>,
    seal_remaining: bool,
}

#[derive(Default)]
struct RootPasteTestBoundaryState {
    mode: RootPasteTestLate,
    other_focus: Option<egui::Id>,
    ends: Vec<RootPasteTestEnd>,
}

struct RootPasteTestBoundary {
    state: Arc<Mutex<RootPasteTestBoundaryState>>,
    pending: Option<RootPasteTestEnd>,
}

fn root_paste_test_requests(output: &egui::FullOutput, viewport: egui::ViewportId) -> usize {
    output
        .viewport_output
        .get(&viewport)
        .map_or(0, |v| v.commands.iter().filter(|command| matches!(command, egui::ViewportCommand::RequestPaste)).count())
}

impl egui::Plugin for RootPasteTestBoundary {
    fn debug_name(&self) -> &'static str {
        "pho-docs-test-only-root-paste-pass-observer"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if ctx.viewport_id() != egui::ViewportId::ROOT {
            self.pending = None;
            return;
        }
        let (mode, other_focus) = {
            let state = self.state.lock().unwrap_or_else(|e| panic!("{e}"));
            (state.mode, state.other_focus)
        };
        let seal = ctx.data(|data| data.get_temp::<RootPasteSeal>(root_paste_key())).is_some();
        // The real production boundary has captured the pass-local receipt
        // before this explicit late test fixture. This injector is registered
        // after the real Craft/runtime and product plugin.
        if ctx.current_pass_index() == 0 && seal {
            match mode {
                RootPasteTestLate::DiscardWithModal | RootPasteTestLate::Denied => ctx.request_discard("test-only after actual Workspace and Craft"),
                RootPasteTestLate::OtherFocus => {
                    let target = other_focus.unwrap_or_else(|| panic!("actual different current registered leaf"));
                    let response = ctx.read_response(target).unwrap_or_else(|| panic!("actual competing response"));
                    assert!(response.enabled());
                    response.request_focus();
                }
                RootPasteTestLate::OtherOutput => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                RootPasteTestLate::None => {}
            }
        }
        self.pending = Some(RootPasteTestEnd {
            frame: ctx.cumulative_frame_nr(),
            pass: ctx.cumulative_pass_nr(),
            seal,
            focus: ctx.memory(|m| m.focused()),
            requested_discard: ctx.output(|o| o.requested_discard()),
            will_discard: ctx.will_discard(),
            request_count: 0,
            actual_focus: None,
            at_focus: None,
            seal_remaining: false,
        });
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let Some(mut record) = self.pending.take() else {
            return;
        };
        assert_eq!(ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT), record.pass + 1);
        assert_eq!(ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT), record.frame);
        record.request_count = root_paste_test_requests(output, egui::ViewportId::ROOT);
        record.actual_focus = ctx.memory(|m| m.focused());
        record.at_focus = output.platform_output.accesskit_update.as_ref().map(|tree| tree.focus);
        record.seal_remaining = ctx.data(|data| data.get_temp::<RootPasteSeal>(root_paste_key())).is_some();
        assert_eq!(record.requested_discard, output.platform_output.requested_discard());
        assert!(!record.seal_remaining, "product must consume/drop the exact same-pass receipt");
        println!("B3B_PRODUCT_ACTUAL_END {record:?}");
        self.state.lock().unwrap_or_else(|e| panic!("{e}")).ends.push(record);
    }
}

#[derive(Debug)]
struct RootPasteTestPass {
    frame: u64,
    pass: u64,
    raw: Vec<egui::Event>,
    held: Vec<egui::Key>,
    keyed: bool,
    textless_paste: bool,
    leaf: Option<egui::Id>,
    accepted: bool,
    focus: Option<egui::Id>,
    canvas: Option<RootPasteTestCanvas>,
    seal: bool,
}

struct RootPasteTestFrame {
    output: egui::FullOutput,
    passes: Vec<RootPasteTestPass>,
    ends: Vec<RootPasteTestEnd>,
}

impl RootPasteTestFrame {
    fn requests(&self) -> usize {
        root_paste_test_requests(&self.output, egui::ViewportId::ROOT)
    }
}

struct RootPasteTestFixture {
    workspace: Workspace,
    root: WindowId,
    ctx: egui::Context,
    trace: PathBuf,
    state: Arc<Mutex<RootPasteTestBoundaryState>>,
    time: f64,
    width: f32,
    at: bool,
    focused: bool,
}

impl RootPasteTestFixture {
    fn doc(&mut self) -> &mut DocumentWindow {
        self.workspace.windows.get_mut(self.root).unwrap_or_else(|| panic!("actual live root document"))
    }

    fn frame(&mut self, events: Vec<egui::Event>, mode: RootPasteTestLate, other_focus: Option<egui::Id>) -> RootPasteTestFrame {
        self.time += 0.045;
        let max = if mode == RootPasteTestLate::DiscardWithModal {
            2
        } else if mode == RootPasteTestLate::Denied {
            1
        } else {
            2
        };
        self.ctx.options_mut(|options| options.max_passes = std::num::NonZeroUsize::new(max).unwrap_or_else(|| panic!("actual max passes")));
        let before = {
            let mut state = self.state.lock().unwrap_or_else(|e| panic!("{e}"));
            state.mode = mode;
            state.other_focus = other_focus;
            state.ends.len()
        };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(self.width, if self.width <= 640. { 480. } else { 1032. }));
        let mut raw = egui::RawInput { screen_rect: Some(rect), time: Some(self.time), events, focused: self.focused, ..Default::default() };
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                native_pixels_per_point: Some(1.0),
                inner_rect: Some(rect),
                monitor_size: Some(rect.size()),
                focused: Some(self.focused),
                ..Default::default()
            },
        );
        let ctx = self.ctx.clone();
        let mut passes = Vec::new();
        let mut output = ctx.run_ui(raw, |ui| {
            assert_eq!(ctx.viewport_id(), egui::ViewportId::ROOT);
            let frame = ctx.cumulative_frame_nr();
            let pass = ctx.cumulative_pass_nr();
            let raw = ui.input(|i| i.events.clone());
            let held = pho_ui::runtime::keys::held(&ctx).into_iter().map(|key| key.to_egui()).collect();
            let keyed = pho_ui::runtime::keys::keyed(&ctx);
            let textless_paste = pho_ui::runtime::keys::textless_paste(&ctx);
            if mode == RootPasteTestLate::DiscardWithModal && ctx.current_pass_index() > 0 {
                // Deliberate synthetic later-pass modal supersession fixture,
                // not a claim of a user action. Actual modal UI is rendered.
                self.doc().font_dialog = true;
            }
            self.workspace.show(ui);
            let route = clipboard_input_route(&ctx, self.doc());
            let leaf = route.surface.as_ref().and_then(|s| s.leaves.first()).copied();
            let accepted =
                route.surface.as_ref().and_then(|s| s.activated_leaf).is_some_and(|r| Some(r.id) == leaf && r.accepted == Some(ToolbarAction::Paste));
            let canvas = ctx
                .data(|data| data.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
                .filter(|receipt| receipt.viewport == egui::ViewportId::ROOT && receipt.frame == frame && receipt.pass == pass);
            let seal = ctx.data(|data| data.get_temp::<RootPasteSeal>(root_paste_key())).is_some();
            let actual =
                RootPasteTestPass { frame, pass, raw, held, keyed, textless_paste, leaf, accepted, focus: ctx.memory(|m| m.focused()), canvas, seal };
            println!("B3B_PRODUCT_ACTUAL_PASS {actual:?}");
            passes.push(actual);
        });
        output.textures_delta.clear();
        let ends = self.state.lock().unwrap_or_else(|e| panic!("{e}")).ends[before..].to_vec();
        assert_eq!(ends.len(), passes.len());
        for (pass, end) in passes.iter().zip(&ends) {
            assert_eq!((pass.frame, pass.pass, pass.seal), (end.frame, end.pass, end.seal));
        }
        assert_eq!(output.platform_output.accesskit_update.is_some(), self.at);
        RootPasteTestFrame { output, passes, ends }
    }

    fn normal(&mut self, events: Vec<egui::Event>) -> RootPasteTestFrame {
        self.frame(events, RootPasteTestLate::None, None)
    }

    fn settle(&mut self) -> RootPasteTestFrame {
        for _ in 0..3 {
            assert_eq!(self.normal(vec![]).requests(), 0);
        }
        let out = self.normal(vec![]);
        assert_eq!(out.requests(), 0);
        out
    }

    fn leaf(&mut self, index: usize) -> (egui::Id, egui::Rect) {
        let ctx = self.ctx.clone();
        let surface = clipboard_input_route(&ctx, self.doc()).surface.unwrap_or_else(|| panic!("actual stable all-fit scope"));
        let id = surface.leaves[index];
        let rect = surface.bounds.iter().find(|(actual, _)| *actual == id).unwrap_or_else(|| panic!("actual leaf rect")).1;
        assert!(rect.is_positive() && surface.rect.contains_rect(rect));
        (id, rect)
    }

    fn focus_leaf(&mut self, id: egui::Id) {
        if self.at {
            let out = self.normal(vec![dux1a_at(id.accesskit_id(), egui::accesskit::Action::Focus)]);
            assert!(out.passes.iter().flat_map(|p| &p.raw).any(
                |e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==id.accesskit_id()&&r.action==egui::accesskit::Action::Focus)
            ));
            let _ = self.settle();
        } else {
            let mut hops = 0;
            let mut observed = 0;
            while !self.ctx.memory(|m| m.has_focus(id)) && hops < 120 {
                let down = self.normal(vec![status_input_key(egui::Key::Tab, true, egui::Modifiers::NONE)]);
                assert_eq!(down.requests(), 0);
                observed += usize::from(down.passes.iter().any(|p| {
                    p.held.contains(&egui::Key::Tab) || p.raw.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Tab, pressed: true, .. }))
                }));
                let up = self.normal(vec![status_input_key(egui::Key::Tab, false, egui::Modifiers::NONE)]);
                assert_eq!(up.requests(), 0);
                let _ = self.settle();
                hops += 1;
            }
            assert!(observed > 0 && self.ctx.memory(|m| m.has_focus(id)), "actual native Tab route to Paste");
            println!("B3B_PRODUCT_NATIVE_TAB hops={hops} observed={observed}");
        }
        assert!(self.ctx.memory(|m| m.has_focus(id)));
    }

    fn pointer_down(&mut self, point: egui::Pos2) {
        let out = self.normal(vec![egui::Event::PointerMoved(point), status_input_button(point, true)]);
        assert_eq!(out.requests(), 0);
        assert!(out.passes.iter().flat_map(|p| &p.raw).any(|e| matches!(e,egui::Event::PointerButton{pos,pressed:true,..} if *pos==point)));
    }

    fn pointer_paste(&mut self, mode: RootPasteTestLate, other_focus: Option<egui::Id>) -> RootPasteTestFrame {
        let (_, rect) = self.leaf(0);
        let point = rect.center();
        self.pointer_down(point);
        let out = self.frame(vec![status_input_button(point, false)], mode, other_focus);
        assert!(out.passes.iter().flat_map(|p| &p.raw).any(|e| matches!(e,egui::Event::PointerButton{pos,pressed:false,..} if *pos==point)));
        out
    }

    fn marker(&mut self, key: egui::Key) -> Option<RootPasteHeldKey> {
        let ctx = self.ctx.clone();
        clipboard_input_route(&ctx, self.doc()).root_paste_keys.into_iter().find(|held| held.key == key)
    }

    fn trace_len(&self) -> usize {
        status_input_trace(&self.trace).len()
    }

    fn assert_positive(&self, out: &RootPasteTestFrame) -> RootPasteTestCanvas {
        assert_eq!(out.requests(), 1, "only one actual final root RequestPaste");
        assert_eq!(out.ends.iter().map(|r| r.request_count).sum::<usize>(), 1);
        let end = out.ends.iter().find(|r| r.request_count == 1).unwrap_or_else(|| panic!("actual final output"));
        let pass = out.passes.iter().find(|p| p.frame == end.frame && p.pass == end.pass).unwrap_or_else(|| panic!("actual same-pass local winner"));
        assert!(pass.accepted && pass.leaf.is_some() && pass.seal && end.seal);
        let canvas = pass.canvas.unwrap_or_else(|| panic!("actual current Canvas"));
        assert!(canvas.enabled && !canvas.blocked && canvas.hit.is_positive() && canvas.visible.is_positive());
        assert_eq!(pass.focus, Some(canvas.id));
        assert_eq!(end.focus, Some(canvas.id));
        assert_eq!(end.actual_focus, Some(canvas.id));
        assert_eq!(end.at_focus, self.at.then(|| canvas.id.accesskit_id()));
        assert!(!end.requested_discard && !end.will_discard && !end.seal_remaining);
        assert!(self.ctx.memory(|m| m.has_focus(canvas.id)), "automatic actual Canvas focus, no manual restoration from test");
        canvas
    }

    fn known_response(&mut self, start: usize) {
        assert!(status_input_trace(&self.trace)[start..].is_empty(), "request is not document input");
        let out = self.normal(vec![egui::Event::Paste("b3b synthetic known payload".into())]);
        assert_eq!(out.requests(), 0);
        assert_eq!(
            out.passes.iter().flat_map(|p| &p.raw).filter(|e| matches!(e,egui::Event::Paste(text) if text=="b3b synthetic known payload")).count(),
            1
        );
        let _ = self.settle();
        assert_eq!(&status_input_trace(&self.trace)[start..], ["ext_text_input|input||||b3b synthetic known payload||", "ext_text_input|end||||||"]);
        assert!(self.doc().is_dirty());
    }

    fn assert_no_replay(&mut self) {
        let out = self.settle();
        assert!(out.passes.iter().all(|p| !p.seal) && out.ends.iter().all(|r| !r.seal_remaining));
        assert!(self.ctx.data(|data| data.get_temp::<RootPasteSeal>(root_paste_key())).is_none());
    }
}

fn root_paste_test_fixture(name: &str, at: bool, run: impl FnOnce(&mut RootPasteTestFixture, &TestDir)) {
    let dir = TestDir::new(name);
    let (config, trace) = status_input_trace_config(&dir);
    // The competing Copy leaf in these fixtures must be a genuinely
    // enabled leaf. Model the actual observed text selection callback for
    // the fake bridge's known positive selected text, not a dummy enabled UI.
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
    let marker = r#"        send({"type": "state", "selection": selected_text, "truncated": truncated_state})"#;
    assert_eq!(script.matches(marker).count(), 1);
    let script = script.replace(marker, &format!(r#"        send({{"type":"callback","kind":"LOK_CALLBACK_TEXT_SELECTION","payload":"1724, 1724, 1912, 331" if selected_text else ""}}, kind=2)
{marker}"#));
    fs::write(&bridge, script).unwrap_or_else(|e| panic!("{e}"));
    let mut workspace = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-b3b-root.odt", source_bytes());
    let root = workspace.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(workspace.root_document, Some(root));
    {
        let document = workspace.windows.get_mut(root).unwrap_or_else(|| panic!("synthetic root"));
        assert_eq!(document.selected_text().unwrap_or_else(|e| panic!("{e}")), Some("fake".to_owned()));
        assert!(document.has_text_selection);
    }
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    if !at {
        ctx.disable_accesskit();
    }
    theme::apply_preference(&ctx, Some("white"), true);
    ctx.add_plugin(RootRibbonPasteBoundary);
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    let state = Arc::new(Mutex::new(RootPasteTestBoundaryState::default()));
    ctx.add_plugin(RootPasteTestBoundary { state: Arc::clone(&state), pending: None });
    let mut fixture = RootPasteTestFixture { workspace, root, ctx, trace, state, time: 0., width: 1920., at, focused: true };
    fixture.doc().zoom_preset = None;
    fixture.doc().zoom = 3.;
    let out = fixture.settle();
    assert!(out.passes.last().and_then(|p| p.canvas).is_some_and(|canvas| canvas.enabled && !canvas.blocked && canvas.visible.is_positive()));
    assert!(!fixture.doc().is_dirty());
    run(&mut fixture, &dir);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn root_ribbon_paste_actual_pointer_at_and_native_keyboard_focus_delivery() {
    for at in [true, false] {
        for method in
            [ClipboardProbeActivation::Pointer, ClipboardProbeActivation::At, ClipboardProbeActivation::Enter, ClipboardProbeActivation::Space]
        {
            if !at && matches!(method, ClipboardProbeActivation::At) {
                continue;
            }
            root_paste_test_fixture(&format!("root-paste-{at}-{method:?}"), at, |fixture, _| {
                let (id, _) = fixture.leaf(0);
                if matches!(method, ClipboardProbeActivation::Enter | ClipboardProbeActivation::Space) {
                    fixture.focus_leaf(id);
                }
                let start = fixture.trace_len();
                match method {
                    ClipboardProbeActivation::Pointer => {
                        let out = fixture.pointer_paste(RootPasteTestLate::None, None);
                        fixture.assert_positive(&out);
                    }
                    ClipboardProbeActivation::At => {
                        let out = fixture.normal(vec![dux1a_at(id.accesskit_id(), egui::accesskit::Action::Click)]);
                        assert!(out.passes.iter().flat_map(|p|&p.raw).any(|e|matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==id.accesskit_id()&&r.action==egui::accesskit::Action::Click)));
                        fixture.assert_positive(&out);
                    }
                    ClipboardProbeActivation::Enter | ClipboardProbeActivation::Space => {
                        let key = if matches!(method, ClipboardProbeActivation::Enter) { egui::Key::Enter } else { egui::Key::Space };
                        let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
                        if key == egui::Key::Space {
                            events.push(egui::Event::Text(" ".into()));
                        }
                        let down = fixture.normal(events);
                        assert!(down.passes.iter().any(|p| p.held.contains(&key)
                            || p.raw.iter().any(|e| matches!(e,egui::Event::Key{key:actual,pressed:true,..} if *actual==key))));
                        fixture.assert_positive(&down);
                        let up = fixture.normal(vec![status_input_key(key, false, egui::Modifiers::NONE)]);
                        assert_eq!(up.requests(), 0);
                    }
                }
                fixture.known_response(start);
            });
        }
    }
}

#[test]
fn root_ribbon_paste_actual_late_discard_max_focus_and_output_drop() {
    for at in [true, false] {
        for mode in [RootPasteTestLate::DiscardWithModal, RootPasteTestLate::Denied, RootPasteTestLate::OtherFocus, RootPasteTestLate::OtherOutput] {
            root_paste_test_fixture(&format!("root-paste-late-{at}-{mode:?}"), at, |fixture, _| {
                let other = fixture.leaf(2).0;
                let start = fixture.trace_len();
                let dropped = fixture.pointer_paste(mode, Some(other));
                assert_eq!(dropped.requests(), 0);
                assert!(dropped.ends.iter().all(|r| r.request_count == 0 && !r.seal_remaining));
                let end =
                    dropped.ends.iter().find(|r| r.seal).unwrap_or_else(|| panic!("actual eligible first pass before test-only late supersession"));
                assert!(dropped.passes.iter().any(|p| p.frame == end.frame && p.pass == end.pass && p.accepted && p.seal));
                match mode {
                    RootPasteTestLate::DiscardWithModal => {
                        assert!(end.requested_discard && end.will_discard);
                        assert!(
                            dropped.passes.iter().any(|p| p.frame == end.frame && p.pass > end.pass && p.canvas.is_some_and(|canvas| canvas.blocked))
                        );
                        assert!(fixture.doc().font_dialog);
                    }
                    RootPasteTestLate::Denied => assert!(end.requested_discard && !end.will_discard),
                    RootPasteTestLate::OtherFocus => assert_eq!(end.actual_focus, Some(other)),
                    RootPasteTestLate::OtherOutput => {
                        assert!(
                            dropped
                                .output
                                .viewport_output
                                .get(&egui::ViewportId::ROOT)
                                .is_some_and(|v| v.commands.iter().any(|cmd| matches!(cmd, egui::ViewportCommand::Focus)))
                        );
                    }
                    RootPasteTestLate::None => panic!("late fixture expected"),
                }
                assert!(status_input_trace(&fixture.trace)[start..].is_empty());
                // Clear only the explicit later-pass test fixture, not focus
                // or an actual clipboard event. No queued request replays.
                if mode == RootPasteTestLate::DiscardWithModal {
                    fixture.doc().font_dialog = false;
                }
                fixture.assert_no_replay();
                // A new genuine Canvas pointer focus makes the retry
                // independent of the intentional competing Focus fixture.
                let current = fixture.settle();
                let canvas = current.passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual current Canvas"));
                fixture.pointer_down(canvas.visible.center());
                let _ = fixture.normal(vec![status_input_button(canvas.visible.center(), false)]);
                let _ = fixture.settle();
                let start = fixture.trace_len();
                let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
                fixture.assert_positive(&fresh);
                fixture.known_response(start);
            });
        }
    }
}

fn root_paste_test_at_delivered(pass: &RootPasteTestPass, id: egui::accesskit::NodeId, action: egui::accesskit::Action) -> bool {
    pass.raw.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==id&&r.action==action))
}

#[test]
fn root_ribbon_paste_actual_competing_input_find_focus_and_same_enum_origin() {
    use egui::accesskit::Action;
    for scenario in ["Tab", "ArrowRight", "OtherFocus", "CanvasPress", "Textless", "NewFind", "SameEnum", "OtherToolbar"] {
        root_paste_test_fixture(&format!("root-paste-competing-{scenario}"), true, |fixture, _| {
            let (copy, _) = fixture.leaf(2);
            let mut modifiers = egui::Modifiers::NONE;
            let mut key = None;
            let mut canvas_press = None;
            let mut qat = None;
            let mut other_action = None;
            let mut events = vec![];
            match scenario {
                "Tab" | "ArrowRight" => {
                    let pressed = if scenario == "Tab" { egui::Key::Tab } else { egui::Key::ArrowRight };
                    events.push(status_input_key(pressed, true, modifiers));
                    key = Some(pressed);
                }
                "OtherFocus" => events.push(dux1a_at(copy.accesskit_id(), Action::Focus)),
                "CanvasPress" => {
                    let actual = fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual current Canvas"));
                    let point = actual.visible.center();
                    events.extend([egui::Event::PointerMoved(point), status_input_button(point, true)]);
                    canvas_press = Some(point);
                }
                "Textless" => events.push(egui::Event::PasteImage(Arc::new(egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT)))),
                "NewFind" => {
                    modifiers = egui::Modifiers::COMMAND;
                    key = Some(egui::Key::F);
                    events.push(status_input_key(egui::Key::F, true, modifiers));
                }
                "SameEnum" => {
                    {
                        fixture.doc().prefs.lock().unwrap_or_else(|e| e.into_inner()).qat = vec![CommandId::Paste];
                    }
                    let settled = fixture.settle();
                    let tree = settled.output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual QAT tree"));
                    let ids = tree
                        .nodes
                        .iter()
                        .filter_map(|(id, node)| {
                            (node.role() == egui::accesskit::Role::Button
                                && node.label() == Some("Paste")
                                && node.bounds().is_some_and(|b| b.y1 < 49.))
                            .then_some(*id)
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(ids.len(), 1, "actual separate titlebar Paste control");
                    qat = Some(ids[0]);
                    events.push(dux1a_at(ids[0], Action::Click));
                }
                "OtherToolbar" => {
                    let settled = fixture.settle();
                    let tree = settled.output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual current ribbon tree"));
                    let (id, _, _) = font_probe_node(tree, "Center");
                    other_action = Some(id);
                    events.push(dux1a_at(id, Action::Click));
                }
                _ => panic!("unknown test fixture"),
            }
            let (paste, _) = fixture.leaf(0);
            if scenario == "CanvasPress" {
                // Actual cdc and 6f91 proved AT before the physical press
                // delivers both events in the same real pass (H0).
                events.insert(0, dux1a_at(paste.accesskit_id(), Action::Click));
            } else {
                events.push(dux1a_at(paste.accesskit_id(), Action::Click));
            }
            let start = fixture.trace_len();
            let out = fixture.normal(events);
            let current = out
                .passes
                .iter()
                .find(|p| root_paste_test_at_delivered(p, paste.accesskit_id(), Action::Click))
                .unwrap_or_else(|| panic!("actual current Ribbon Paste Click delivered"));
            match scenario {
                "Tab" | "ArrowRight" | "NewFind" => {
                    let key = key.unwrap_or_else(|| panic!("actual intended competing key"));
                    assert!(
                        current.held.contains(&key)
                            || current.raw.iter().any(|e| matches!(e,egui::Event::Key{key:actual,pressed:true,..}if *actual==key)),
                        "actual same-pass competing key/public held"
                    );
                    assert!(current.keyed);
                }
                "OtherFocus" => assert!(root_paste_test_at_delivered(current, copy.accesskit_id(), Action::Focus)),
                "CanvasPress" => {
                    assert!(current.raw.iter().any(|e| matches!(e,egui::Event::PointerButton{pos,pressed:true,..} if Some(*pos)==canvas_press)))
                }
                "Textless" => assert!(current.textless_paste && current.keyed, "actual textless known image receipt same pass"),
                "SameEnum" => assert!(root_paste_test_at_delivered(current, qat.unwrap_or_else(|| panic!("actual QAT")), Action::Click)),
                "OtherToolbar" => assert!(root_paste_test_at_delivered(
                    current,
                    other_action.unwrap_or_else(|| panic!("actual other current action")),
                    Action::Click
                )),
                _ => panic!("unknown fixture"),
            }
            assert_eq!(out.requests(), 0);
            assert!(out.ends.iter().all(|r| !r.seal && r.request_count == 0));
            if let Some(key) = key {
                let _ = fixture.normal(vec![status_input_key(key, false, modifiers)]);
            }
            if let Some(point) = canvas_press {
                let _ = fixture.normal(vec![status_input_button(point, false)]);
            }
            fixture.assert_no_replay();
            let rows = status_input_trace(&fixture.trace)[start..].to_vec();
            if scenario == "CanvasPress" {
                assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
                assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).count(), 1);
                assert!(rows.iter().all(|r| r.starts_with("mouse|")));
            } else if scenario == "OtherToolbar" {
                assert_eq!(rows.len(), 1);
                assert!(rows[0].contains(".uno:CenterPara"));
            } else {
                // A genuine competing navigation key may be handled by its
                // own existing Canvas path, but cannot insert Paste data.
                assert!(rows.iter().all(|r| r.starts_with("key|")) || rows.is_empty());
            }
            if scenario == "NewFind" {
                assert!(fixture.doc().find_open);
                let _ = fixture.normal(vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
                let _ = fixture.normal(vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
                fixture.assert_no_replay();
                assert!(!fixture.doc().find_open);
            }
            if let Some(qat) = qat {
                // Genuine QAT-only invocation retains existing immediate
                // request path and never creates our root Ribbon seal.
                let q = fixture.normal(vec![dux1a_at(qat, Action::Click)]);
                assert_eq!(q.requests(), 1);
                assert!(q.passes.iter().any(|p| root_paste_test_at_delivered(p, qat, Action::Click)));
                assert!(q.ends.iter().all(|r| !r.seal));
                fixture.assert_no_replay();
            }
            let actual = fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual fresh Canvas"));
            fixture.pointer_down(actual.visible.center());
            let _ = fixture.normal(vec![status_input_button(actual.visible.center(), false)]);
            let _ = fixture.settle();
            let start = fixture.trace_len();
            let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
            fixture.assert_positive(&fresh);
            fixture.known_response(start);
        });
    }
}

#[test]
fn root_ribbon_paste_actual_held_key_repeats_and_canvas_origin() {
    use egui::accesskit::Action;
    for at in [true, false] {
        for key in [egui::Key::Enter, egui::Key::Space] {
            root_paste_test_fixture(&format!("root-paste-accepted-held-{at}-{key:?}"), at, |fixture, _| {
                let (paste, _) = fixture.leaf(0);
                fixture.focus_leaf(paste);
                let start = fixture.trace_len();
                let mut initial = vec![status_input_key(key, true, egui::Modifiers::NONE)];
                if key == egui::Key::Space {
                    initial.push(egui::Event::Text(" ".into()));
                }
                let down = fixture.normal(initial);
                fixture.assert_positive(&down);
                assert!(fixture.marker(key).is_some_and(|held| held.live), "actual root keyboard focus transfer seeds its exact input-only hold");
                // Real matching repeated physical press before keyup. No
                // repeated Paste, raw backend press, text or orphan up.
                let mut repeated = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: true, modifiers: egui::Modifiers::NONE }];
                if key == egui::Key::Space {
                    repeated.push(egui::Event::Text(" ".into()));
                }
                let rep = fixture.normal(repeated);
                assert!(
                    rep.passes.iter().any(|p| p.keyed
                        && p.held.contains(&key)
                        && p.raw.iter().any(|e| matches!(e,egui::Event::Key{key:actual,pressed:true,repeat:false,..}if *actual==key))),
                    "actual normalized repeat still delivered; not fixture removal"
                );
                if key == egui::Key::Space {
                    assert!(rep.passes.iter().any(|p| {
                        p.raw.windows(2).any(|events| {
                            matches!(&events[0], egui::Event::Key { key: egui::Key::Space, pressed: true, .. })
                                && matches!(&events[1],egui::Event::Text(text)if text==" ")
                        })
                    }));
                }
                assert_eq!(rep.requests(), 0);
                assert!(fixture.marker(key).is_some_and(|held| held.live));
                let repeat_rows = status_input_trace(&fixture.trace)[start..].to_vec();
                println!("B3B_PRODUCT_HELD_REPEAT key={key:?} actual_backend={repeat_rows:?}");
                assert!(repeat_rows.is_empty());
                let up = fixture.normal(vec![status_input_key(key, false, egui::Modifiers::NONE)]);
                assert_eq!(up.requests(), 0);
                assert!(up.passes.iter().any(|p| p.raw.iter().any(|e| matches!(e,egui::Event::Key{key:actual,pressed:false,..}if *actual==key))));
                assert!(fixture.marker(key).is_none());
                let up_rows = status_input_trace(&fixture.trace)[start..].to_vec();
                println!("B3B_PRODUCT_HELD_RELEASE key={key:?} actual_backend={up_rows:?}");
                assert!(up_rows.is_empty());
                fixture.known_response(start);
            });
        }
    }
    for key in [egui::Key::Enter, egui::Key::Space] {
        root_paste_test_fixture(&format!("root-paste-canvas-origin-held-{key:?}"), true, |fixture, _| {
            let canvas = fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual Canvas"));
            fixture.pointer_down(canvas.visible.center());
            let _ = fixture.normal(vec![status_input_button(canvas.visible.center(), false)]);
            let _ = fixture.settle();
            assert!(fixture.ctx.memory(|m| m.has_focus(canvas.id)));
            let start = fixture.trace_len();
            let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
            if key == egui::Key::Space {
                events.push(egui::Event::Text(" ".into()));
            }
            let down = fixture.normal(events);
            assert!(down.passes.iter().any(|p| p.held.contains(&key)));
            assert_eq!(down.requests(), 0);
            let (paste, _) = fixture.leaf(0);
            // Genuine fresh current AT while a Canvas-origin physical key
            // remains held must not grant a root Paste transaction.
            let out = fixture.normal(vec![dux1a_at(paste.accesskit_id(), Action::Click)]);
            assert!(out.passes.iter().any(|p| p.held.contains(&key) && root_paste_test_at_delivered(p, paste.accesskit_id(), Action::Click)));
            assert_eq!(out.requests(), 0);
            let up = fixture.normal(vec![status_input_key(key, false, egui::Modifiers::NONE)]);
            assert_eq!(up.requests(), 0);
            fixture.assert_no_replay();
            let rows = status_input_trace(&fixture.trace)[start..].to_vec();
            if key == egui::Key::Enter {
                assert_eq!(rows, ["key|key_input||||||1280", "key|key_up||||||1280"]);
            } else {
                assert_eq!(rows, ["ext_text_input|input|||| ||", "ext_text_input|end||||||"]);
            }
            let start = fixture.trace_len();
            let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
            fixture.assert_positive(&fresh);
            fixture.known_response(start);
        });
    }
}

#[test]
fn root_ribbon_paste_actual_find_open_canvas_positive_query_negative_and_compact_legacy() {
    use egui::accesskit::Action;
    for at in [true, false] {
        root_paste_test_fixture(&format!("root-paste-find-open-{at}"), at, |fixture, _| {
            fixture.doc().open_find(false);
            let _ = fixture.settle();
            assert!(fixture.doc().find_open && fixture.doc().find_text_focused);
            let query = fixture.ctx.memory(|m| m.focused()).unwrap_or_else(|| panic!("actual focused query"));
            if at {
                let (paste, _) = fixture.leaf(0);
                let start = fixture.trace_len();
                let competing = fixture.normal(vec![dux1a_at(query.accesskit_id(), Action::Focus), dux1a_at(paste.accesskit_id(), Action::Click)]);
                assert!(competing.passes.iter().any(|p| root_paste_test_at_delivered(p, query.accesskit_id(), Action::Focus)
                    && root_paste_test_at_delivered(p, paste.accesskit_id(), Action::Click)));
                assert_eq!(competing.requests(), 0);
                assert!(status_input_trace(&fixture.trace)[start..].is_empty());
            }
            let actual = fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual visible Canvas beside Find pane"));
            fixture.pointer_down(actual.visible.center());
            let _ = fixture.normal(vec![status_input_button(actual.visible.center(), false)]);
            let _ = fixture.settle();
            assert!(fixture.doc().find_open && !fixture.doc().find_text_focused);
            assert!(fixture.ctx.memory(|m| m.has_focus(actual.id)));
            let start = fixture.trace_len();
            let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
            fixture.assert_positive(&fresh);
            fixture.known_response(start);
            assert!(fixture.doc().find_open, "existing settled Find pane preserved");
        });
    }
    root_paste_test_fixture("root-paste-compact-legacy", true, |fixture, _| {
        fixture.width = 1100.;
        let settled = fixture.settle();
        let ctx = fixture.ctx.clone();
        let route = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(fixture.doc()))).unwrap_or_else(|| panic!("actual compact ribbon"));
        assert!(route.adaptive);
        let tree = settled.output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual compact tree"));
        let (id, _, _) = font_probe_node(tree, "Paste");
        let out = fixture.normal(vec![dux1a_at(id, Action::Click)]);
        assert!(out.passes.iter().any(|p| root_paste_test_at_delivered(p, id, Action::Click)));
        assert_eq!(out.requests(), 1, "legacy compact route unchanged");
        assert!(out.ends.iter().all(|r| !r.seal));
        fixture.assert_no_replay();
    });
}

#[derive(Clone, Copy, Debug)]
struct RootPasteTestChildOutput {
    child: egui::ViewportId,
    focused: bool,
    child_requests: usize,
    root_requests: usize,
    parent_before: u64,
    parent_after: u64,
    returned_context: egui::ViewportId,
}

#[test]
fn root_ribbon_paste_actual_workspace_child_boundary_modal_and_unfocused_root() {
    use egui::accesskit::Action;
    for at in [true, false] {
        root_paste_test_fixture(&format!("root-paste-workspace-child-{at}"), at, |fixture, dir| {
            let child_source = dir.user_doc("synthetic-child.odt", source_bytes());
            let child = fixture.workspace.open_path_with(&child_source, false).unwrap_or_else(|e| panic!("{e}"));
            let child_document = fixture.workspace.windows.get_mut(child).unwrap_or_else(|| panic!("actual live child"));
            let child_viewport = child_document.viewport_id;
            let child_route_id = wide_clipboard_input_id(child_document);
            assert_ne!(child_viewport, egui::ViewportId::ROOT);
            let child_focus = std::rc::Rc::new(std::cell::Cell::new(false));
            let child_time = std::rc::Rc::new(std::cell::Cell::new(0.));
            let child_outputs = std::rc::Rc::new(std::cell::RefCell::new(Vec::<RootPasteTestChildOutput>::new()));
            let focus = std::rc::Rc::clone(&child_focus);
            let time = std::rc::Rc::clone(&child_time);
            let records = std::rc::Rc::clone(&child_outputs);
            fixture.ctx.set_embed_viewports(false);
            egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
                let root = egui::ViewportId::ROOT;
                assert_eq!(viewport.ids.parent, root);
                assert_eq!(viewport.ids.this, child_viewport);
                let parent_before = ctx.cumulative_pass_nr_for(root);
                let focused = focus.get();
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
                time.set(time.get() + 0.045);
                let mut input =
                    egui::RawInput { viewport_id: child_viewport, screen_rect: Some(rect), time: Some(time.get()), focused, ..Default::default() };
                input.viewports.insert(
                    child_viewport,
                    egui::ViewportInfo {
                        parent: Some(root),
                        native_pixels_per_point: Some(1.0),
                        inner_rect: Some(rect),
                        monitor_size: Some(rect.size()),
                        focused: Some(focused),
                        ..Default::default()
                    },
                );
                let mut output = ctx.run_ui(input, |ui| {
                    assert_eq!(ui.ctx().viewport_id(), child_viewport);
                    assert_eq!(ui.input(|i| i.focused), focused);
                    (viewport.viewport_ui_cb)(ui);
                    let route = ui
                        .ctx()
                        .data(|data| data.get_temp::<WideClipboardRoute>(child_route_id))
                        .unwrap_or_else(|| panic!("actual independently registered child Clipboard route"));
                    assert!(route.root_paste_keys.is_empty(), "root input-only ownership never inherited by actual child");
                });
                // The actual immediate child returned independently; its
                // scope is not inferred from post-pop root memory.
                let receipt = RootPasteTestChildOutput {
                    child: child_viewport,
                    focused,
                    child_requests: root_paste_test_requests(&output, child_viewport),
                    root_requests: root_paste_test_requests(&output, root),
                    parent_before,
                    parent_after: ctx.cumulative_pass_nr_for(root),
                    returned_context: ctx.viewport_id(),
                };
                assert_eq!(receipt.parent_before, receipt.parent_after);
                assert_eq!(receipt.returned_context, root);
                assert_eq!((receipt.child_requests, receipt.root_requests), (0, 0));
                println!("B3B_PRODUCT_ACTUAL_CHILD_OUTPUT {receipt:?}");
                records.borrow_mut().push(receipt);
                // Actual returned output is observed, but this synthetic
                // headless fixture intentionally has no texture renderer.
                output.textures_delta.clear();
            });
            let _ = fixture.settle();
            assert!(!child_outputs.borrow().is_empty());

            // Synthetic simultaneous focus is explicitly conflicting. It
            // cannot produce a root RequestPaste even though the real root
            // Clipboard response has accepted the current pointer.
            child_focus.set(true);
            let before = child_outputs.borrow().len();
            let start = fixture.trace_len();
            let denied = fixture.pointer_paste(RootPasteTestLate::None, None);
            assert_eq!(denied.requests(), 0);
            assert!(denied.passes.iter().any(|p| p.accepted));
            assert!(denied.ends.iter().all(|r| !r.seal));
            assert!(child_outputs.borrow()[before..].iter().any(|r| r.child == child_viewport && r.focused));
            assert!(status_input_trace(&fixture.trace)[start..].is_empty());
            child_focus.set(false);
            fixture.assert_no_replay();

            // Root-only activation can now be genuine. The child run
            // completed before the root seal and cannot consume the output.
            let before = child_outputs.borrow().len();
            let start = fixture.trace_len();
            let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
            fixture.assert_positive(&fresh);
            assert!(child_outputs.borrow()[before..].iter().any(|r| r.child == child_viewport && !r.focused));
            fixture.known_response(start);
            if at {
                // Genuine root keyboard grant holds an exact root-session
                // input receipt while the separately rendered child stays
                // unmodified (actual child route assertion in its callback).
                let (paste, _) = fixture.leaf(0);
                fixture.focus_leaf(paste);
                let start = fixture.trace_len();
                let down = fixture.normal(root_paste_test_press_events(egui::Key::Enter, false));
                fixture.assert_positive(&down);
                assert!(fixture.marker(egui::Key::Enter).is_some_and(|held| held.live));
                let before = child_outputs.borrow().len();
                let repeated = fixture.normal(root_paste_test_press_events(egui::Key::Enter, true));
                assert!(root_paste_test_actual_matching_press(&repeated, egui::Key::Enter));
                assert_eq!(repeated.requests(), 0);
                assert!(child_outputs.borrow().len() > before);
                let up = fixture.normal(vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
                assert_eq!(up.requests(), 0);
                assert!(fixture.marker(egui::Key::Enter).is_none());
                fixture.known_response(start);
            }
            fixture.ctx.set_embed_viewports(true);
            assert_eq!(fs::read(child_source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
        });
    }
    root_paste_test_fixture("root-paste-root-modal-unfocused", true, |fixture, _| {
        let (paste, _) = fixture.leaf(0);
        fixture.workspace.root_dialog = Some(Notice { title: "Synthetic blocking root notice".into(), body: "Test fixture".into() });
        let denied = fixture.normal(vec![dux1a_at(paste.accesskit_id(), Action::Click)]);
        assert!(denied.passes.iter().any(|p| root_paste_test_at_delivered(p, paste.accesskit_id(), Action::Click)));
        assert!(fixture.workspace.root_dialog.is_some());
        assert_eq!(denied.requests(), 0);
        assert!(denied.ends.iter().all(|r| !r.seal));
        fixture.workspace.root_dialog = None; // remove explicit synthetic fixture only
        fixture.assert_no_replay();
        fixture.focused = false;
        let (paste, _) = fixture.leaf(0);
        let denied = fixture.normal(vec![dux1a_at(paste.accesskit_id(), Action::Click)]);
        assert_eq!(denied.requests(), 0);
        assert!(denied.ends.iter().all(|r| !r.seal));
        fixture.focused = true;
        fixture.assert_no_replay();
        let actual = fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual Canvas after root focus"));
        fixture.pointer_down(actual.visible.center());
        let _ = fixture.normal(vec![status_input_button(actual.visible.center(), false)]);
        let _ = fixture.settle();
        let start = fixture.trace_len();
        let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
        fixture.assert_positive(&fresh);
        fixture.known_response(start);
    });
}

fn root_paste_test_press_events(key: egui::Key, repeat: bool) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers::NONE }];
    if key == egui::Key::Space {
        events.push(egui::Event::Text(" ".into()));
    }
    events
}

fn root_paste_test_actual_matching_press(out: &RootPasteTestFrame, key: egui::Key) -> bool {
    out.passes.iter().any(|p| p.held.contains(&key) && p.raw.iter().any(|e| matches!(e,egui::Event::Key{key:actual,pressed:true,..}if *actual==key)))
}

fn root_paste_test_actual_matching_up(out: &RootPasteTestFrame, key: egui::Key) -> bool {
    out.passes.iter().any(|p| p.raw.iter().any(|e| matches!(e,egui::Event::Key{key:actual,pressed:false,..}if *actual==key)))
}

#[test]
fn root_ribbon_paste_actual_unrelated_canvas_input_while_owned_space_held() {
    for at in [true, false] {
        root_paste_test_fixture(&format!("root-paste-unrelated-after-space-{at}"), at, |fixture, _| {
            let (paste, _) = fixture.leaf(0);
            fixture.focus_leaf(paste);
            let down = fixture.normal(root_paste_test_press_events(egui::Key::Space, false));
            let canvas = fixture.assert_positive(&down);
            assert!(fixture.marker(egui::Key::Space).is_some_and(|held| held.live));
            let start = fixture.trace_len();
            // A genuine different current Canvas key pair stays readable.
            let other = fixture.normal(vec![status_input_key(egui::Key::ArrowLeft, true, egui::Modifiers::NONE)]);
            assert!(root_paste_test_actual_matching_press(&other, egui::Key::ArrowLeft));
            let other_up = fixture.normal(vec![status_input_key(egui::Key::ArrowLeft, false, egui::Modifiers::NONE)]);
            assert!(root_paste_test_actual_matching_up(&other_up, egui::Key::ArrowLeft));
            // These are separately delivered standalone Canvas text events,
            // not the same-pass companion to any owned Space press.
            for text in ["x", " "] {
                let actual = fixture.normal(vec![egui::Event::Text(text.into())]);
                assert!(actual.passes.iter().flat_map(|p| &p.raw).any(|e| matches!(e,egui::Event::Text(value)if value==text)));
                assert!(
                    actual.passes.iter().flat_map(|p| &p.raw).all(|e| !matches!(e, egui::Event::Key { key: egui::Key::Space, pressed: true, .. }))
                );
                assert_eq!(actual.requests(), 0);
            }
            assert!(fixture.ctx.memory(|m| m.has_focus(canvas.id)));
            assert!(fixture.marker(egui::Key::Space).is_some_and(|held| held.live));
            let rows = status_input_trace(&fixture.trace)[start..].to_vec();
            println!("B3B_PRODUCT_UNRELATED_CURRENT_CANVAS rows={rows:?}");
            let left = lok_key_code(egui::Key::ArrowLeft).unwrap_or_else(|| panic!("actual supported left arrow"));
            assert_eq!(
                rows,
                [
                    format!("key|key_input||||||{left}"),
                    format!("key|key_up||||||{left}"),
                    "ext_text_input|input||||x||".to_owned(),
                    "ext_text_input|end||||||".to_owned(),
                    "ext_text_input|input|||| ||".to_owned(),
                    "ext_text_input|end||||||".to_owned(),
                ]
            );
            let start = fixture.trace_len();
            let repeat = fixture.normal(root_paste_test_press_events(egui::Key::Space, true));
            assert!(root_paste_test_actual_matching_press(&repeat, egui::Key::Space));
            assert_eq!(repeat.requests(), 0);
            let up = fixture.normal(vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
            assert!(root_paste_test_actual_matching_up(&up, egui::Key::Space));
            assert!(fixture.marker(egui::Key::Space).is_none());
            fixture.known_response(start);
        });
    }
}

#[test]
fn root_ribbon_paste_actual_held_focus_loss_delayed_up_or_fresh_generation() {
    for at in [true, false] {
        for key in [egui::Key::Enter, egui::Key::Space] {
            for delayed_up in [true, false] {
                root_paste_test_fixture(&format!("root-paste-lost-{at}-{key:?}-{delayed_up}"), at, |fixture, _| {
                    let (paste, _) = fixture.leaf(0);
                    fixture.focus_leaf(paste);
                    let start = fixture.trace_len();
                    let down = fixture.normal(root_paste_test_press_events(key, false));
                    fixture.assert_positive(&down);
                    assert!(fixture.marker(key).is_some_and(|held| held.live));
                    // Actual raw repeated press is preserved at the pre-show
                    // boundary. The first withheld Craft key release can
                    // otherwise be consumed before the app.
                    let repeat = fixture.normal(root_paste_test_press_events(key, true));
                    assert!(root_paste_test_actual_matching_press(&repeat, key));
                    assert_eq!(repeat.requests(), 0);
                    assert!(status_input_trace(&fixture.trace)[start..].is_empty());

                    fixture.focused = false;
                    let loss = fixture.normal(vec![egui::Event::WindowFocused(false), egui::Event::PointerGone]);
                    assert_eq!(loss.requests(), 0);
                    assert!(
                        loss.passes.iter().any(|p| p.raw.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))) && !p.held.contains(&key))
                    );
                    assert!(fixture.marker(key).is_some_and(|held| !held.live), "actual abandoned gesture, raw matching-up tombstone remains");
                    fixture.focused = true;
                    let regain = fixture.normal(vec![egui::Event::WindowFocused(true)]);
                    assert_eq!(regain.requests(), 0);
                    let canvas =
                        fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual current Canvas after focus loss"));
                    fixture.pointer_down(canvas.visible.center());
                    let _ = fixture.normal(vec![status_input_button(canvas.visible.center(), false)]);
                    let _ = fixture.settle();
                    assert!(fixture.ctx.memory(|m| m.has_focus(canvas.id)));
                    assert!(fixture.marker(key).is_some_and(|held| !held.live));
                    if delayed_up {
                        let start = fixture.trace_len();
                        let up = fixture.normal(vec![status_input_key(key, false, egui::Modifiers::NONE)]);
                        assert!(root_paste_test_actual_matching_up(&up, key), "actual delayed old UI-origin release delivered");
                        assert_eq!(up.requests(), 0);
                        assert!(fixture.marker(key).is_none());
                        assert!(status_input_trace(&fixture.trace)[start..].is_empty());
                    }
                    // In the missing-up case the old tombstone must not
                    // swallow a new actual nonrepeat Canvas key generation.
                    let start = fixture.trace_len();
                    let new_down = fixture.normal(root_paste_test_press_events(key, false));
                    assert!(root_paste_test_actual_matching_press(&new_down, key));
                    assert_eq!(new_down.requests(), 0);
                    assert!(fixture.marker(key).is_none());
                    let new_up = fixture.normal(vec![status_input_key(key, false, egui::Modifiers::NONE)]);
                    assert!(root_paste_test_actual_matching_up(&new_up, key));
                    assert_eq!(new_up.requests(), 0);
                    let rows = status_input_trace(&fixture.trace)[start..].to_vec();
                    println!("B3B_PRODUCT_FRESH_GENERATION at={at} key={key:?} delayed_up={delayed_up} rows={rows:?}");
                    if key == egui::Key::Enter {
                        assert_eq!(rows, ["key|key_input||||||1280", "key|key_up||||||1280"]);
                    } else {
                        assert_eq!(rows, ["ext_text_input|input|||| ||", "ext_text_input|end||||||"]);
                    }
                    let start = fixture.trace_len();
                    let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
                    fixture.assert_positive(&fresh);
                    fixture.known_response(start);
                });
            }
        }
    }
}

#[test]
fn root_ribbon_paste_actual_late_denied_keyboard_focus_owns_only_matching_gesture() {
    for at in [true, false] {
        for key in [egui::Key::Enter, egui::Key::Space] {
            root_paste_test_fixture(&format!("root-paste-key-late-{at}-{key:?}"), at, |fixture, _| {
                let (paste, _) = fixture.leaf(0);
                fixture.focus_leaf(paste);
                let start = fixture.trace_len();
                let denied = fixture.frame(root_paste_test_press_events(key, false), RootPasteTestLate::Denied, None);
                assert_eq!(denied.requests(), 0);
                let end = denied.ends.iter().find(|end| end.seal).unwrap_or_else(|| panic!("actual keyboard accepted before late discard"));
                let pass = denied.passes.iter().find(|p| p.frame == end.frame && p.pass == end.pass).unwrap_or_else(|| panic!("actual first pass"));
                let canvas = pass.canvas.unwrap_or_else(|| panic!("actual current Canvas"));
                assert!(pass.accepted && end.requested_discard && !end.will_discard);
                assert_eq!(end.actual_focus, Some(canvas.id));
                assert!(fixture.marker(key).is_some_and(|held| held.live));
                let repeat = fixture.normal(root_paste_test_press_events(key, true));
                assert!(root_paste_test_actual_matching_press(&repeat, key));
                assert_eq!(repeat.requests(), 0);
                let up = fixture.normal(vec![status_input_key(key, false, egui::Modifiers::NONE)]);
                assert!(root_paste_test_actual_matching_up(&up, key));
                assert_eq!(up.requests(), 0);
                assert!(fixture.marker(key).is_none());
                fixture.assert_no_replay();
                assert!(status_input_trace(&fixture.trace)[start..].is_empty());
                let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
                fixture.assert_positive(&fresh);
                fixture.known_response(start);
            });
        }
    }
}

// Actual product eligibility proof: independent unfocused child input
// must never authorize a competing root Clipboard request. Child
// rendering, raw dispatch and its separate returned output are unchanged.
#[derive(Debug)]
struct RootPasteChildCompetitorReceipt {
    viewport: egui::ViewportId,
    focused: bool,
    pointer_down: bool,
    raw: Vec<egui::Event>,
    held: Vec<egui::Key>,
    egui_keys_down: Vec<egui::Key>,
    egui_tab_down: bool,
    keyed: bool,
    textless: bool,
    actual_leaf: Option<egui::Id>,
    actual_clicked: bool,
    actual_accepted: bool,
    root_requests: usize,
    child_requests: usize,
    root_pass_before: u64,
    root_pass_after: u64,
}

#[derive(Default)]
struct RootPasteChildCompetitorFixture {
    queued: Option<Vec<egui::Event>>,
    control: Option<(egui::Id, egui::Rect)>,
    observations: Vec<RootPasteChildCompetitorReceipt>,
    time: f64,
}

#[test]
fn root_ribbon_paste_actual_unfocused_child_competing_input_isolation() {
    use egui::accesskit::Action;
    for at in [true, false] {
        for scenario in ["ATClick", "ATFocus", "Pointer", "Tab", "PointerHeld", "TabHeld", "PassiveMove"] {
            if !at && matches!(scenario, "ATClick" | "ATFocus") {
                continue;
            }
            root_paste_test_fixture(&format!("root-paste-unfocused-child-{at}-{scenario}"), at, |fixture, dir| {
                let source = dir.user_doc("synthetic-competing-child.odt", source_bytes());
                let child = fixture.workspace.open_path_with(&source, false).unwrap_or_else(|e| panic!("{e}"));
                let child_doc = fixture.workspace.windows.get_mut(child).unwrap_or_else(|| panic!("actual live child"));
                let child_viewport = child_doc.viewport_id;
                let route_id = wide_clipboard_input_id(child_doc);
                assert_ne!(child_viewport, egui::ViewportId::ROOT);
                let shared = std::rc::Rc::new(std::cell::RefCell::new(RootPasteChildCompetitorFixture::default()));
                let callback = std::rc::Rc::clone(&shared);
                fixture.ctx.set_embed_viewports(false);
                egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
                    let root = egui::ViewportId::ROOT;
                    assert_eq!(viewport.ids.this, child_viewport);
                    assert_eq!(viewport.ids.parent, root);
                    let before = ctx.cumulative_pass_nr_for(root);
                    let (events, time) = {
                        let mut state = callback.borrow_mut();
                        state.time += 0.045;
                        (state.queued.take().unwrap_or_default(), state.time)
                    };
                    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.));
                    let mut input = egui::RawInput {
                        viewport_id: child_viewport,
                        screen_rect: Some(rect),
                        time: Some(time),
                        events,
                        focused: false,
                        ..Default::default()
                    };
                    input.viewports.insert(
                        child_viewport,
                        egui::ViewportInfo {
                            parent: Some(root),
                            native_pixels_per_point: Some(1.0),
                            inner_rect: Some(rect),
                            monitor_size: Some(rect.size()),
                            focused: Some(false),
                            ..Default::default()
                        },
                    );
                    let mut actual = Vec::new();
                    let mut output = ctx.run_ui(input, |ui| {
                        assert_eq!(ui.ctx().viewport_id(), child_viewport);
                        assert!(!ui.input(|i| i.focused), "actual unfocused child, not inferred from parent");
                        let raw = ui.input(|i| i.events.clone());
                        let pointer_down = ui.input(|i| i.pointer.any_down());
                        let (egui_keys_down, egui_tab_down) =
                            ui.input(|i| (i.keys_down.iter().copied().collect::<Vec<_>>(), i.key_down(egui::Key::Tab)));
                        assert_eq!(egui_tab_down, egui_keys_down.contains(&egui::Key::Tab));
                        let held = pho_ui::runtime::keys::held(ctx).into_iter().map(|key| key.to_egui()).collect::<Vec<_>>();
                        let keyed = pho_ui::runtime::keys::keyed(ctx);
                        let textless = pho_ui::runtime::keys::textless_paste(ctx);
                        (viewport.viewport_ui_cb)(ui);
                        let route = ctx.data(|data| data.get_temp::<WideClipboardRoute>(route_id)).unwrap_or_else(|| panic!("actual child route"));
                        assert!(route.root_paste_keys.is_empty());
                        let (leaf, clicked, accepted) = if let Some(surface) = route.surface {
                            let leaf = surface.leaves.first().copied();
                            let clicked = leaf.and_then(|id| ctx.read_response(id)).is_some_and(|response| response.clicked());
                            let accepted = surface
                                .activated_leaf
                                .is_some_and(|receipt| Some(receipt.id) == leaf && receipt.accepted == Some(ToolbarAction::Paste));
                            if let Some(id) = leaf
                                && let Some((_, rect)) = surface.bounds.into_iter().find(|(actual, _)| *actual == id)
                            {
                                callback.borrow_mut().control = Some((id, rect));
                            }
                            (leaf, clicked, accepted)
                        } else {
                            (None, false, false)
                        };
                        actual.push((raw, held, egui_keys_down, egui_tab_down, keyed, textless, pointer_down, leaf, clicked, accepted));
                    });
                    let after = ctx.cumulative_pass_nr_for(root);
                    assert_eq!(before, after);
                    assert_eq!(ctx.viewport_id(), root, "actual child output has popped to root");
                    let child_requests = root_paste_test_requests(&output, child_viewport);
                    let root_requests = root_paste_test_requests(&output, root);
                    assert_eq!(root_requests, 0, "child returned output never grants root request");
                    for (raw, held, egui_keys_down, egui_tab_down, keyed, textless, pointer_down, actual_leaf, actual_clicked, actual_accepted) in
                        actual
                    {
                        let receipt = RootPasteChildCompetitorReceipt {
                            viewport: child_viewport,
                            focused: false,
                            pointer_down,
                            raw,
                            held,
                            egui_keys_down,
                            egui_tab_down,
                            keyed,
                            textless,
                            actual_leaf,
                            actual_clicked,
                            actual_accepted,
                            root_requests,
                            child_requests,
                            root_pass_before: before,
                            root_pass_after: after,
                        };
                        println!("B3B_UNFOCUSED_CHILD_ACTUAL {receipt:?}");
                        callback.borrow_mut().observations.push(receipt);
                    }
                    output.textures_delta.clear();
                });
                let _ = fixture.settle();
                let (child_leaf, child_rect) = shared.borrow().control.unwrap_or_else(|| panic!("actual current unfocused child Clipboard control"));
                let (_, root_rect) = fixture.leaf(0);
                let pos = root_rect.center();
                fixture.pointer_down(pos);
                let child_events = match scenario {
                    "ATClick" => vec![dux1a_at(child_leaf.accesskit_id(), Action::Click)],
                    "ATFocus" => vec![dux1a_at(child_leaf.accesskit_id(), Action::Focus)],
                    "Pointer" | "PointerHeld" => vec![egui::Event::PointerMoved(child_rect.center()), status_input_button(child_rect.center(), true)],
                    "Tab" | "TabHeld" => vec![status_input_key(egui::Key::Tab, true, egui::Modifiers::NONE)],
                    "PassiveMove" => vec![egui::Event::PointerMoved(child_rect.center())],
                    _ => panic!("unknown product test scenario"),
                };
                shared.borrow_mut().queued = Some(child_events);
                if matches!(scenario, "PointerHeld" | "TabHeld") {
                    let start = shared.borrow().observations.len();
                    let no_root_action = fixture.normal(vec![]);
                    assert_eq!(no_root_action.requests(), 0);
                    let state = shared.borrow();
                    assert!(
                        state.observations[start..].iter().any(|o| {
                            if scenario == "PointerHeld" {
                                o.pointer_down && o.raw.iter().any(|event| matches!(event, egui::Event::PointerButton { pressed: true, .. }))
                            } else {
                                o.held.contains(&egui::Key::Tab)
                                    && o.keyed
                                    && o.raw.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Tab, pressed: true, .. }))
                            }
                        }),
                        "actual separate prior child physical hold"
                    );
                    println!("B3B_UNFOCUSED_CHILD_PRIOR_PHYSICAL_ACTUAL at={at} scenario={scenario} receipts={:?}", &state.observations[start..]);
                }
                let before = shared.borrow().observations.len();
                let start = fixture.trace_len();
                let root = fixture.normal(vec![status_input_button(pos, false)]);
                let accepted = root
                    .passes
                    .iter()
                    .find(|p| p.accepted && p.raw.iter().any(|e| matches!(e,egui::Event::PointerButton{pos:actual,pressed:false,..}if *actual==pos)))
                    .unwrap_or_else(|| panic!("genuine root local Paste accepted with matching release"));
                let state = shared.borrow();
                let observations = &state.observations[before..];
                assert!(!observations.is_empty());
                assert!(
                    observations
                        .iter()
                        .all(|o| o.viewport == child_viewport && !o.focused && o.root_requests == 0 && o.root_pass_before == o.root_pass_after)
                );
                let same = observations.iter().filter(|o| o.root_pass_before == accepted.pass).collect::<Vec<_>>();
                assert_eq!(same.len(), 1, "actual independently returned child run in exact root acceptance pass");
                let delivered = same.iter().any(|o| match scenario {
                    "ATClick" => o.raw.iter().any(
                        |e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.action==Action::Click&&r.target_node==child_leaf.accesskit_id()),
                    ),
                    "ATFocus" => o.raw.iter().any(
                        |e| matches!(e,egui::Event::AccessKitActionRequest(r)if r.action==Action::Focus&&r.target_node==child_leaf.accesskit_id()),
                    ),
                    "Pointer" => o.raw.iter().any(|e| matches!(e,egui::Event::PointerButton{pos,pressed:true,..}if *pos==child_rect.center())),
                    "Tab" => {
                        o.held.contains(&egui::Key::Tab)
                            || o.raw.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Tab, pressed: true, .. }))
                    }
                    "PointerHeld" => o.pointer_down && o.raw.iter().all(|e| !matches!(e, egui::Event::PointerButton { .. })),
                    "TabHeld" => (o.held.contains(&egui::Key::Tab) || o.egui_tab_down) && o.raw.iter().all(|e| !matches!(e, egui::Event::Key { .. })),
                    "PassiveMove" => {
                        o.raw.iter().any(|e| matches!(e,egui::Event::PointerMoved(pos)if *pos==child_rect.center()))
                            && !o.pointer_down
                            && o.held.is_empty()
                            && o.egui_keys_down.is_empty()
                            && !o.keyed
                            && !o.textless
                    }
                    _ => false,
                });
                // In the initial actual f0bcd fixture Craft public Tab was
                // held on the preceding unfocused pass but disappeared on
                // the next. Require both actual key-state APIs to show the
                // disappearance, not infer hardware/egui state from Craft
                // alone. A real ongoing egui-only hold still must block.
                let lost_tab_hold = scenario == "TabHeld"
                    && same.iter().all(|o| {
                        o.raw.is_empty()
                            && o.held.is_empty()
                            && o.egui_keys_down.is_empty()
                            && !o.egui_tab_down
                            && !o.pointer_down
                            && !o.keyed
                            && !o.textless
                    });
                let child_accepted = same.iter().any(|o| o.actual_accepted);
                let child_clicked = same.iter().any(|o| o.actual_clicked);
                let child_keyed = same.iter().any(|o| o.keyed || o.textless);
                assert!(
                    delivered || lost_tab_hold,
                    "actual same-pass competitor, actual passive pointer, or independently observed disappeared prior Tab hold"
                );
                assert!(!child_accepted, "exact prior ordinary child local acceptance remains false in this fixture");
                assert_eq!(child_clicked, scenario == "ATClick");
                assert!(observations.iter().filter_map(|o| o.actual_leaf).all(|id| id == child_leaf));
                assert!(observations.iter().all(|o| o.child_requests == 0));
                println!(
                    "B3B_UNFOCUSED_CHILD_GUARD_ACTUAL at={at} scenario={scenario} root_pass={} delivered={delivered} lost_tab_hold={lost_tab_hold} clicked={child_clicked} accepted={child_accepted} keyed={child_keyed} root_accepted=true root_seal={} root_requests={} child_observations={observations:?} fake_rows={:?}",
                    accepted.pass,
                    accepted.seal,
                    root.requests(),
                    &status_input_trace(&fixture.trace)[start..]
                );
                let rows = status_input_trace(&fixture.trace)[start..].to_vec();
                drop(state);
                if scenario == "Tab" {
                    // The prior exact child diagnostic observed this genuine
                    // child backend key. Root eligibility is not a child input
                    // rewrite; preserve the actual separate existing behavior.
                    assert_eq!(rows, ["key|key_input||||||1282"]);
                } else {
                    assert!(rows.is_empty());
                }
                if scenario == "PassiveMove" || lost_tab_hold {
                    fixture.assert_positive(&root);
                    fixture.known_response(start);
                } else {
                    assert_eq!(root.requests(), 0);
                    assert!(!accepted.seal && root.ends.iter().all(|end| !end.seal && end.request_count == 0));
                }
                // Finish the actual supplied child hold if there was one,
                // never send known data for a canceled/ambiguous root request.
                match scenario {
                    "Pointer" | "PointerHeld" => shared.borrow_mut().queued = Some(vec![status_input_button(child_rect.center(), false)]),
                    "Tab" | "TabHeld" => shared.borrow_mut().queued = Some(vec![status_input_key(egui::Key::Tab, false, egui::Modifiers::NONE)]),
                    _ => {}
                }
                fixture.assert_no_replay();
                let actual = fixture.settle().passes.last().and_then(|p| p.canvas).unwrap_or_else(|| panic!("actual root Canvas"));
                fixture.pointer_down(actual.visible.center());
                let _ = fixture.normal(vec![status_input_button(actual.visible.center(), false)]);
                let _ = fixture.settle();
                let start = fixture.trace_len();
                let fresh = fixture.pointer_paste(RootPasteTestLate::None, None);
                fixture.assert_positive(&fresh);
                fixture.known_response(start);
                fixture.ctx.set_embed_viewports(true);
                assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
            });
        }
    }
}
