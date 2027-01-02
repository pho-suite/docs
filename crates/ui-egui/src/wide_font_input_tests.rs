// Regressions for the actual Font safety findings on merged B1. Drive the
// real UI through its regular runtime and existing synthetic fake bridge.
// Every previously observed Font-origin raw leak must now be absent while
// genuine canvas origins and current sibling controls retain their actions.
#[derive(Clone, Copy, Debug)]
enum FontProbePicker {
    Family,
    Color,
    Highlight,
}

impl FontProbePicker {
    fn choice(self) -> &'static str {
        match self {
            Self::Family => "STIXGeneral",
            Self::Color => "Red",
            Self::Highlight => "Yellow",
        }
    }

    fn current(self, doc: &DocumentWindow) -> &'static str {
        match self {
            Self::Family => doc.format.font_name,
            Self::Color => doc.format.text_color,
            Self::Highlight => doc.format.highlight,
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Family => ".uno:CharFontName",
            Self::Color => ".uno:FontColor",
            Self::Highlight => ".uno:CharBackColor",
        }
    }

    fn combo(self, ctx: &egui::Context, doc: &DocumentWindow, tree: &egui::accesskit::TreeUpdate) -> (egui::Id, egui::Rect) {
        use egui::accesskit::{Action, Role};
        let ribbon = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual ribbon"));
        assert!(!ribbon.adaptive);
        let matches = ribbon
            .combos
            .iter()
            .filter_map(|id| {
                let (_, node) = tree.nodes.iter().find(|(nid, _)| *nid == id.accesskit_id())?;
                let b = node.bounds()?;
                let identified = match self {
                    Self::Family => node.value() == Some(doc.format.font_name),
                    Self::Color => node.label() == Some("Font color") && node.value() == Some(doc.format.text_color),
                    Self::Highlight => node.label() == Some("Highlight color") && node.value() == Some(doc.format.highlight),
                };
                (node.role() == Role::ComboBox && identified && !node.is_disabled() && node.supports_action(Action::Click))
                    .then_some((*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
            })
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 1, "actual {self:?} unique live combo");
        let widget = ctx.widget_rect_last_pass(matches[0].0).unwrap_or_else(|| panic!("actual widget {self:?}"));
        assert_eq!(widget.rect, matches[0].1);
        println!("FONT_CONTROL picker={self:?} combo={:?} rect={:?} current={:?}", matches[0].0, matches[0].1, self.current(doc));
        matches[0]
    }
}

fn font_probe_fixture(name: &str, run: impl FnOnce(&egui::Context, &mut DocumentWindow, &WindowMenu, &Path, &mut f64)) {
    let dir = TestDir::new(name);
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-font-probe.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("synthetic doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let _ = wide_para_scroll_page(&ctx, doc, &menu, &mut time);
    run(&ctx, doc, &menu, &trace, &mut time);
    assert_eq!(fs::read(source).unwrap_or_else(|error| panic!("{error}")), source_bytes(), "all synthetic source bytes unchanged on disk");
}

fn font_probe_node(tree: &egui::accesskit::TreeUpdate, label: &str) -> (egui::accesskit::NodeId, egui::Rect, egui::accesskit::Node) {
    let nodes = dux1b_leaf_nodes(tree)
        .into_iter()
        .filter_map(|(id, name, rect)| {
            (name == label).then(|| {
                let node = tree.nodes.iter().find(|(nid, _)| *nid == id).unwrap_or_else(|| panic!("actual leaf node")).1.clone();
                (id, rect, node)
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(nodes.len(), 1, "actual unique ribbon leaf {label}");
    nodes[0].clone()
}

fn font_probe_focus(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64, id: egui::accesskit::NodeId) {
    use egui::accesskit::Action;
    let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(id, Action::Focus)]);
    let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
    assert_eq!(tree.focus, id, "actual AT focus on requested real control");
}

fn font_probe_trace(trace: &Path, before: usize, stage: &str) -> Vec<String> {
    let rows = wide_para_trace_observe(trace, before, stage);
    println!(
        "FONT_INPUT_RESULT stage={stage} raw={} commands={} rows={rows:?}",
        rows.iter().filter(|s| !s.starts_with("command|")).count(),
        rows.iter().filter(|s| s.starts_with("command|")).count()
    );
    let raw = rows.iter().filter(|s| !s.starts_with("command|")).count();
    let expected = match stage {
        "genuine-canvas-held-drag-release-over-Font"
        | "genuine-canvas-held-drag-release-over-Paragraph"
        | "genuine-canvas-held-drag-release-over-status" => 4,
        "fresh-canv-click-and-text" => 5,
        "genuine-canvas-held-ArrowLeft-release-in-Font" => 2,
        "Font-resize-genuine-compact-canvas-click" => 3,
        "actual-canvas-origin-Enter-down" | "genuine-canvas-Enter-up-after-Font-focus" => 1,
        "actual-canvas-origin-Space-down" => 2,
        _ => 0,
    };
    assert_eq!(raw, expected, "actual Font/canvas origin trace {stage}: {rows:?}");
    let picker_choice =
        ["Family-", "Color-", "Highlight-"].iter().any(|prefix| stage.starts_with(prefix)) && stage.ends_with("-choice") && !stage.contains("stale");
    let one_command = picker_choice
        || matches!(
            stage,
            "Bold-actual-pointer"
                | "Italic-actual-pointer"
                | "Bold-focused-Enter"
                | "Italic-focused-Space"
                | "Font-focused-intentional-Ctrl-B"
                | "Font-popup-clickaway-to-Paragraph"
                | "current-Paragraph-Right-positive"
                | "Font-fresh-current-Bold-after-resize"
                | "Font-Craft-Bold-actual-held-Enter"
                | "Font-fresh-Italic-after-held-release"
                | "Font-fresh-picker-choice-after-held-release"
                | "actual-current-Font-AT-with-canvas-held-Enter"
                | "actual-current-Font-AT-with-canvas-held-Space"
                | "Font-fresh-settled-different-picker-positive"
                | "Font-fresh-AT-after-abandoned-old-hold"
                | "Font-fresh-AT-after-abandoned-key"
                | "Font-competing-current-Paragraph-AT"
                | "Font-fresh-after-competing-AT"
        );
    assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), usize::from(one_command), "exact total actual commands {stage}: {rows:?}");
    rows
}

fn font_probe_delivery(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    width: f32,
    (target, action): (egui::accesskit::NodeId, egui::accesskit::Action),
    events: Vec<egui::Event>,
) -> Vec<(bool, bool)> {
    *time += 0.045;
    let height = if width <= 640. { 480. } else { 1032. };
    let mut receipt = Vec::new();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
            time: Some(*time),
            events,
            ..Default::default()
        },
        |ui| {
            let actual = ui.input(|i| i.events.clone());
            let delivered = actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target && r.action==action));
            let escape = actual.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
            println!(
                "FONT_ACTUAL_DELIVERY frame={} pass={} action={action:?} target={target:?} delivered={delivered} escape={escape} events={actual:?}",
                ctx.cumulative_frame_nr(),
                receipt.len()
            );
            receipt.push((delivered, escape));
            let _ = show_document(doc, ui, menu);
        },
    );
    output.textures_delta.clear();
    assert!(receipt.iter().any(|(delivered, _)| *delivered), "actual requested AT action delivered by runtime");
    receipt
}

#[test]
fn wide_font_input_pointer_and_at_picker_choices() {
    use egui::accesskit::Action;
    for picker in [FontProbePicker::Family, FontProbePicker::Color, FontProbePicker::Highlight] {
        for pointer in [true, false] {
            font_probe_fixture(&format!("font-{picker:?}-{pointer}"), |ctx, doc, menu, trace, time| {
                let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
                let (combo, hit) = picker.combo(ctx, doc, &tree);
                assert!(page.contains(hit.center()) && !clip.contains(hit.center()), "scrolled physical page actually behind Font control");
                assert!(!egui::ComboBox::is_open(ctx, combo));
                let before = status_input_trace(trace).len();
                if pointer {
                    status_input_click(ctx, doc, menu, 1920., time, hit.center());
                } else {
                    let _ = font_probe_delivery(
                        ctx,
                        doc,
                        menu,
                        time,
                        1920.,
                        (combo.accesskit_id(), Action::Click),
                        vec![dux1a_at(combo.accesskit_id(), Action::Click)],
                    );
                }
                let (tree, page, _) = wide_para_snapshot(ctx, doc, menu, time);
                let _ = font_probe_trace(trace, before, &format!("{picker:?}-{}-open", if pointer { "pointer" } else { "AT" }));
                let (target, pos, popup) = wide_para_popup_node(ctx, combo, &tree, picker.choice());
                assert!(page.contains(pos), "actual option over full physical page");
                println!("FONT_POPUP picker={picker:?} actual={popup:?} target={target:?} pos={pos:?}");
                assert_ne!(picker.current(doc), picker.choice());
                let before = status_input_trace(trace).len();
                if pointer {
                    status_input_click(ctx, doc, menu, 1920., time, pos);
                } else {
                    let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (target, Action::Click), vec![dux1a_at(target, Action::Click)]);
                }
                let _ = wide_para_snapshot(ctx, doc, menu, time);
                let rows = font_probe_trace(trace, before, &format!("{picker:?}-{}-choice", if pointer { "pointer" } else { "AT" }));
                assert_eq!(picker.current(doc), picker.choice(), "actual formatting choice");
                assert_eq!(wide_para_command_count(&rows, picker.command()), 1, "exact one requested formatting command");
                println!(
                    "FONT_CHOICE picker={picker:?} pointer={pointer} selected={:?} remains_open={}",
                    picker.current(doc),
                    egui::ComboBox::is_open(ctx, combo)
                );
                assert!(!egui::ComboBox::is_open(ctx, combo), "accepted actual Font picker choice closes");
            });
        }
    }
}

#[test]
fn wide_font_input_keyboard_picker_choices() {
    use egui::Key;
    for (picker, open_key, choose_key) in [
        (FontProbePicker::Family, Key::Enter, Key::Space),
        (FontProbePicker::Color, Key::Space, Key::Enter),
        (FontProbePicker::Highlight, Key::Enter, Key::Space),
    ] {
        font_probe_fixture(&format!("font-key-{picker:?}"), |ctx, doc, menu, trace, time| {
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (combo, _) = picker.combo(ctx, doc, &tree);
            font_probe_focus(ctx, doc, menu, time, combo.accesskit_id());
            let before = status_input_trace(trace).len();
            wide_para_key_action(ctx, doc, menu, time, open_key);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let _ = font_probe_trace(trace, before, &format!("{picker:?}-keyboard-{open_key:?}-open"));
            let (target, _, _) = wide_para_popup_node(ctx, combo, &tree, picker.choice());
            font_probe_focus(ctx, doc, menu, time, target);
            let before = status_input_trace(trace).len();
            wide_para_key_action(ctx, doc, menu, time, choose_key);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("{picker:?}-keyboard-{choose_key:?}-choice"));
            assert_eq!(picker.current(doc), picker.choice());
            assert_eq!(wide_para_command_count(&rows, picker.command()), 1);
            println!("FONT_KEY_CHOICE picker={picker:?} selected={:?} remains_open={}", picker.current(doc), egui::ComboBox::is_open(ctx, combo));
            assert!(!egui::ComboBox::is_open(ctx, combo), "accepted keyboard Font choice closes");
        });
    }
}

#[test]
fn wide_font_input_escape_stale_actual_option_and_clickaway() {
    use egui::accesskit::Action;
    for picker in [FontProbePicker::Family, FontProbePicker::Color, FontProbePicker::Highlight] {
        font_probe_fixture(&format!("font-dismiss-{picker:?}"), |ctx, doc, menu, trace, time| {
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (combo, _) = picker.combo(ctx, doc, &tree);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
            let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
            let (_, _, popup) = wide_para_popup_node(ctx, combo, &tree, picker.choice());
            let pos = page.intersect(clip).center();
            assert!(clip.contains(pos) && page.contains(pos) && !popup.contains(pos), "actual visible canvas outside Font popup");
            let original = picker.current(doc);
            let before = status_input_trace(trace).len();
            status_input_click(ctx, doc, menu, 1920., time, pos);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let _ = font_probe_trace(trace, before, &format!("{picker:?}-popup-clickaway"));
            assert_eq!(picker.current(doc), original);
            assert!(!egui::ComboBox::is_open(ctx, combo), "actual click-away closes");
            let (combo, _) = picker.combo(ctx, doc, &tree);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (target, _, _) = wide_para_popup_node(ctx, combo, &tree, picker.choice());
            let before = status_input_trace(trace).len();
            let receipt = font_probe_delivery(
                ctx,
                doc,
                menu,
                time,
                1920.,
                (target, Action::Click),
                vec![dux1a_at(target, Action::Click), status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)],
            );
            assert!(receipt.contains(&(true, true)), "actual same-pass Escape and stale choice both delivered");
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("{picker:?}-same-pass-Escape-stale-choice"));
            assert!(rows.is_empty(), "Escape wins over actual matching stale Font choice");
            assert_eq!(picker.current(doc), original);
            assert!(!egui::ComboBox::is_open(ctx, combo));
            println!(
                "FONT_ESCAPE picker={picker:?} prior={original:?} after={:?} popup_open={}",
                picker.current(doc),
                egui::ComboBox::is_open(ctx, combo)
            );
        });
    }
}

#[test]
fn wide_font_input_direct_and_disabled_leaves() {
    use egui::accesskit::Action;
    for (label, key, command) in [("Bold", egui::Key::Enter, ".uno:Bold"), ("Italic", egui::Key::Space, ".uno:Italic")] {
        font_probe_fixture(&format!("font-enabled-{label}"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
            let (id, hit, node) = font_probe_node(&tree, label);
            assert!(!node.is_disabled() && page.contains(hit.center()) && !clip.contains(hit.center()));
            let before = status_input_trace(trace).len();
            status_input_click(ctx, doc, menu, 1920., time, hit.center());
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("{label}-actual-pointer"));
            assert_eq!(wide_para_command_count(&rows, command), 1);
            font_probe_focus(ctx, doc, menu, time, id);
            let before = status_input_trace(trace).len();
            wide_para_key_action(ctx, doc, menu, time, key);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("{label}-focused-{key:?}"));
            assert_eq!(wide_para_command_count(&rows, command), 1);
        });
    }
    for label in ["Font size", "Change Case", "Text Effects"] {
        font_probe_fixture(&format!("font-disabled-{label}"), |ctx, doc, menu, trace, time| {
            let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
            let (id, hit, node) = font_probe_node(&tree, label);
            assert!(node.is_disabled(), "actual disabled semantics");
            assert!(page.contains(hit.center()) && !clip.contains(hit.center()));
            println!("FONT_DISABLED {label} action_click={} rect={hit:?}", node.supports_action(Action::Click));
            let before = status_input_trace(trace).len();
            status_input_click(ctx, doc, menu, 1920., time, hit.center());
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("{label}-disabled-pointer"));
            assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
            let before = status_input_trace(trace).len();
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (id, Action::Click), vec![dux1a_at(id, Action::Click)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("{label}-disabled-AT"));
            assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
        });
    }
}

#[test]
fn wide_font_input_launcher_shortcuts_and_modal() {
    use egui::accesskit::Action;
    font_probe_fixture("font-launcher-shortcuts", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let (launcher, hit, node) = font_probe_node(&tree, "Font dialog launcher");
        assert!(!node.is_disabled() && page.contains(hit.center()) && !clip.contains(hit.center()));
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 1920., time, hit.center());
        let _ = dux1b_settled_tree(ctx, doc, menu, 1920., time);
        assert!(doc.font_dialog, "actual pointer launcher opens Font dialog");
        let _ = font_probe_trace(trace, before, "Font-launcher-pointer-open");
        let before = status_input_trace(trace).len();
        wide_para_key_action(ctx, doc, menu, time, egui::Key::Escape);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        assert!(!doc.font_dialog, "actual Font modal Escape");
        let _ = font_probe_trace(trace, before, "Font-launcher-Escape");
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (current_launcher, _, _) = font_probe_node(&tree, "Font dialog launcher");
        assert_ne!(current_launcher, launcher, "retired dense Font scope after the pointer-launched modal");
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (launcher, Action::Click), vec![dux1a_at(launcher, Action::Click)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        assert!(!doc.font_dialog, "actual retired Font launcher cannot reopen a modal");
        assert!(font_probe_trace(trace, before, "Font-retired-AT-launcher").is_empty());
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (current_launcher, Action::Click), vec![dux1a_at(current_launcher, Action::Click)]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 1920., time);
        assert!(doc.font_dialog, "actual fresh AT launcher opens Font dialog");
        let _ = font_probe_trace(trace, before, "Font-launcher-AT-open");
        let before = status_input_trace(trace).len();
        wide_para_key_action(ctx, doc, menu, time, egui::Key::Escape);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        assert!(!doc.font_dialog, "actual AT-launcher modal closes on Escape");
        let _ = font_probe_trace(trace, before, "Font-launcher-AT-Escape");
        let (bold, _, _) = font_probe_node(&tree, "Bold");
        font_probe_focus(ctx, doc, menu, time, bold);
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::B, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::B, false, egui::Modifiers::COMMAND)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "Font-focused-intentional-Ctrl-B");
        assert_eq!(wide_para_command_count(&rows, ".uno:Bold"), 1);
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::F, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::F, false, egui::Modifiers::COMMAND)]);
        assert!(doc.find_open);
        let _ = font_probe_trace(trace, before, "Font-focused-Ctrl-F");
        doc.close_find(); // independent next scenario, not claimed as tested dismissal.
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (bold, _, _) = font_probe_node(&tree, "Bold");
        font_probe_focus(ctx, doc, menu, time, bold);
        let alt = egui::Modifiers { alt: true, ..egui::Modifiers::NONE };
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::Q, true, alt)]);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::Q, false, alt)]);
        assert!(doc.command_search_open);
        let _ = font_probe_trace(trace, before, "Font-focused-Alt-Q");
        doc.close_command_search(); // independent next scenario.
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (bold, _, _) = font_probe_node(&tree, "Bold");
        font_probe_focus(ctx, doc, menu, time, bold);
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(
            ctx,
            doc,
            menu,
            1920.,
            time,
            vec![status_input_key(egui::Key::AltLeft, true, alt), status_input_key(egui::Key::I, true, alt)],
        );
        let _ = dux1b_frame(
            ctx,
            doc,
            menu,
            1920.,
            time,
            vec![status_input_key(egui::Key::I, false, alt), status_input_key(egui::Key::AltLeft, false, egui::Modifiers::NONE)],
        );
        assert_eq!(doc.active_tab, RibbonTab::Insert, "actual key-tip tab switch");
        let _ = font_probe_trace(trace, before, "Font-focused-keytip-Alt-I");
    });
}

#[test]
fn wide_font_input_cross_routes_and_genuine_canvas_controls() {
    use egui::accesskit::{Action, Role};
    font_probe_fixture("font-cross-routes", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, font_hit, _) = font_probe_node(&tree, "Bold");
        let (_, paragraph_hit, _) = font_probe_node(&tree, "Center");
        let status = status_input_surface(ctx, doc);
        let canvas = page.intersect(clip).center();
        for (label, end) in [("Font", font_hit.center()), ("Paragraph", paragraph_hit.center()), ("status", status.rect.center())] {
            assert!(
                page.contains(canvas) && clip.contains(canvas) && page.contains(end) && !clip.contains(end),
                "{label} actual full page outside clip"
            );
            let before = status_input_trace(trace).len();
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(end)]);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(end, false)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("genuine-canvas-held-drag-release-over-{label}"));
            assert_eq!(rows.iter().filter(|s| s.starts_with("mouse|button_down|")).count(), 1, "real canvas down");
            assert_eq!(rows.iter().filter(|s| s.starts_with("mouse|button_up|")).count(), 1, "real canvas matching up");
            assert!(rows.iter().filter(|s| s.starts_with("mouse|move|")).count() >= 2);
            assert_eq!(rows.iter().filter(|s| s.starts_with("command|")).count(), 0);
        }
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(
            ctx,
            doc,
            menu,
            1920.,
            time,
            vec![egui::Event::PointerMoved(font_hit.center()), status_input_button(font_hit.center(), true)],
        );
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas)]);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(canvas, false)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "Font-origin-press-drag-into-visible-canvas-release");
        assert!(rows.is_empty());
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 1920., time, canvas);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::Text("x".into())]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "fresh-canv-click-and-text");
        assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|input||||x||").count(), 1);
        assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|end||||||").count(), 1);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (bold, _, _) = font_probe_node(&tree, "Bold");
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::ArrowLeft, true, egui::Modifiers::NONE)]);
        font_probe_focus(ctx, doc, menu, time, bold);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::ArrowLeft, false, egui::Modifiers::NONE)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "genuine-canvas-held-ArrowLeft-release-in-Font");
        assert_eq!(rows.iter().filter(|s| s.starts_with("key|key_input|")).count(), 1);
        assert_eq!(rows.iter().filter(|s| s.starts_with("key|key_up|")).count(), 1);

        // Cross current real Font popup -> Paragraph and status, then fresh genuine
        // positive current actions independently. Record clickaway/no raw semantics.
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (combo, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, _, popup) = wide_para_popup_node(ctx, combo, &tree, "STIXGeneral");
        let (_, center, _) = font_probe_node(&tree, "Center");
        assert!(!popup.contains(center.center()));
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 1920., time, center.center());
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "Font-popup-clickaway-to-Paragraph");
        assert_eq!(wide_para_command_count(&rows, Alignment::Center.command()), 1);
        assert_eq!(doc.format.alignment, Alignment::Center);
        assert!(!egui::ComboBox::is_open(ctx, combo));
        println!("FONT_CROSS paragraph_after={:?} popup_open={}", doc.format.alignment, egui::ComboBox::is_open(ctx, combo));
        let (right, _, _) = font_probe_node(&tree, "Right");
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (right, Action::Click), vec![dux1a_at(right, Action::Click)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "current-Paragraph-Right-positive");
        assert_eq!(wide_para_command_count(&rows, Alignment::Right.command()), 1);
        let (combo, _) = FontProbePicker::Color.combo(ctx, doc, &tree);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, _, popup) = wide_para_popup_node(ctx, combo, &tree, "Red");
        let surface = status_input_surface(ctx, doc);
        let (_, zoom_out) = status_input_node(&tree, Role::Button, "Zoom out", &surface);
        assert!(!popup.contains(zoom_out));
        let prior_zoom = doc.zoom;
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 1920., time, zoom_out);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "Font-popup-clickaway-to-status");
        assert!(rows.is_empty());
        assert!((doc.zoom - (prior_zoom - 0.1)).abs() < 0.001, "actual current status action remains available on Font popup clickaway");
        assert!(!egui::ComboBox::is_open(ctx, combo));
        println!("FONT_CROSS status_zoom={:?} popup_open={}", doc.zoom, egui::ComboBox::is_open(ctx, combo));
        let (plus, _) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(ctx, doc));
        let zoom = doc.zoom;
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (plus, Action::Click), vec![dux1a_at(plus, Action::Click)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let _ = font_probe_trace(trace, before, "genuine-current-status-Zoom-in-positive");
        assert!((doc.zoom - (zoom + 0.1)).abs() < 0.001);
    });
}

#[test]
fn wide_font_input_resize_stale_old_picker_and_focus() {
    use egui::accesskit::Action;
    font_probe_fixture("font-resize-stale", |ctx, doc, menu, trace, time| {
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (combo, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
        let (bold, _, _) = font_probe_node(&tree, "Bold");
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (option, _, _) = wide_para_popup_node(ctx, combo, &tree, "STIXGeneral");
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 640., (option, Action::Click), vec![dux1a_at(option, Action::Click)]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let route = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual compact route"));
        assert!(route.adaptive, "actual collapsed layout");
        let rows = font_probe_trace(trace, before, "Font-old-picker-AT-option-on-compact-transition");
        assert!(rows.is_empty());
        assert_eq!(doc.format.font_name, "Noto Sans");
        assert!(!egui::ComboBox::is_open(ctx, combo));
        println!("FONT_RESIZE compact choice={:?} old_open={}", doc.format.font_name, egui::ComboBox::is_open(ctx, combo));
        let out = dux1b_frame(ctx, doc, menu, 640., time, vec![]);
        let (atlas, clip) = status_actual_atlas_shape(&out, doc);
        let visible = atlas.intersect(clip);
        assert!(visible.is_positive());
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 640., time, visible.center());
        let compact = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let canvas = compact.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual compact canvas"));
        let _ = font_probe_trace(trace, before, "Font-resize-genuine-compact-canvas-click");
        assert_eq!(compact.focus, canvas.0, "actual compact canvas focus before stale wide reentry");
        println!("FONT_RESIZE prior_actual_canvas={:?} visible={visible:?}", canvas.0);
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (bold, Action::Focus), vec![dux1a_at(bold, Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let _ = font_probe_trace(trace, before, "Font-old-Bold-AT-focus-first-wide-reentry");
        let actual_canvas =
            tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual reentered canvas"));
        println!("FONT_RESIZE wide_focus={:?} old_bold={bold:?} current_actual_canvas={:?}", tree.focus, actual_canvas.0);
        assert_eq!(tree.focus, actual_canvas.0, "retired Font AT Focus cannot steal genuine current canvas focus");
        let (current, _, _) = font_probe_node(&tree, "Bold");
        assert_ne!(current, bold, "the dense Font epoch after the compact route is a genuinely distinct ID");
        font_probe_focus(ctx, doc, menu, time, current);
        let before = status_input_trace(trace).len();
        wide_para_key_action(ctx, doc, menu, time, egui::Key::Enter);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "Font-fresh-current-Bold-after-resize");
        assert_eq!(wide_para_command_count(&rows, ".uno:Bold"), 1);
    });
}

#[test]
fn wide_font_input_native_and_craft_held_activation_across_resize() {
    use egui::accesskit::Action;
    for leaf in [true, false] {
        font_probe_fixture(&format!("font-real-held-{leaf}"), |ctx, doc, menu, trace, time| {
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (combo, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
            let (bold, _, _) = font_probe_node(&tree, "Bold");
            let target = if leaf { bold } else { combo.accesskit_id() };
            font_probe_focus(ctx, doc, menu, time, target);
            let before = status_input_trace(trace).len();
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows =
                font_probe_trace(trace, before, if leaf { "Font-Craft-Bold-actual-held-Enter" } else { "Font-native-family-actual-held-Enter" });
            if leaf {
                assert_eq!(wide_para_command_count(&rows, ".uno:Bold"), 1);
            } else {
                assert!(egui::ComboBox::is_open(ctx, combo));
            }
            let held = pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == egui::Key::Enter);
            assert!(held, "genuine public Craft hold");
            let native = ctx.input(|i| i.key_down(egui::Key::Enter));
            println!("FONT_HELD leaf={leaf} physical_egui_down={native} craft_held={held}");
            let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (current_combo, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
            let (current_bold, _, _) = font_probe_node(&tree, "Bold");
            let current = if leaf { current_bold } else { current_combo.accesskit_id() };
            assert_ne!(current, target, "held activation's retired dense ID differs from the current actual ID");
            assert!(pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == egui::Key::Enter), "actual hold survives resize");
            let before = status_input_trace(trace).len();
            *time += 0.045;
            let mut events = vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE), dux1a_at(target, Action::Click)];
            if current != target {
                events.push(dux1a_at(current, Action::Click));
            }
            let mut receipts = Vec::new();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                    time: Some(*time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let actual = ui.input(|i| i.events.clone());
                    let up = actual.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: false, .. }));
                    let stale =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==Action::Click));
                    let current_click =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==current&&r.action==Action::Click));
                    receipts.push((up, stale, current_click));
                    let _ = show_document(doc, ui, menu);
                },
            );
            out.textures_delta.clear();
            assert!(receipts.iter().any(|(_, old, current)| *old && *current), "actual old/current matching AT request delivered on release");
            assert!(!pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == egui::Key::Enter));
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let rows =
                font_probe_trace(trace, before, if leaf { "Font-Craft-held-release-and-stale-AT" } else { "Font-native-held-release-and-stale-AT" });
            assert!(rows.is_empty(), "Font-owned stale held release is noncanvas and cannot trigger second action");
            assert!(!egui::ComboBox::is_open(ctx, current_combo));
            println!(
                "FONT_HELD_RELEASE leaf={leaf} same_reused_id={} receipts={receipts:?} popup_open={}",
                current == target,
                egui::ComboBox::is_open(ctx, current_combo)
            );
            if leaf {
                let (italic, _, _) = font_probe_node(&tree, "Italic");
                let before = status_input_trace(trace).len();
                let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (italic, Action::Click), vec![dux1a_at(italic, Action::Click)]);
                let _ = wide_para_snapshot(ctx, doc, menu, time);
                let rows = font_probe_trace(trace, before, "Font-fresh-Italic-after-held-release");
                assert_eq!(wide_para_command_count(&rows, ".uno:Italic"), 1);
            } else {
                if egui::ComboBox::is_open(ctx, current_combo) {
                    wide_para_key_action(ctx, doc, menu, time, egui::Key::Escape);
                }
                let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
                let (fresh, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
                assert!(!egui::ComboBox::is_open(ctx, fresh));
                let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(fresh.accesskit_id(), Action::Click)]);
                let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
                let (choice, _, _) = wide_para_popup_node(ctx, fresh, &tree, "STIXGeneral");
                let before = status_input_trace(trace).len();
                let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (choice, Action::Click), vec![dux1a_at(choice, Action::Click)]);
                let _ = wide_para_snapshot(ctx, doc, menu, time);
                let rows = font_probe_trace(trace, before, "Font-fresh-picker-choice-after-held-release");
                assert_eq!(wide_para_command_count(&rows, ".uno:CharFontName"), 1);
                assert_eq!(doc.format.font_name, "STIXGeneral");
            }
        });
    }
}

#[test]
fn wide_font_input_genuine_canvas_enter_space_release_after_font_focus() {
    use egui::accesskit::Action;
    for (key, label, command) in [(egui::Key::Enter, "Bold", ".uno:Bold"), (egui::Key::Space, "Italic", ".uno:Italic")] {
        font_probe_fixture(&format!("Font-canvas-origin-{key:?}"), |ctx, doc, menu, trace, time| {
            let (_, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
            let canvas = page.intersect(clip).center();
            status_input_click(ctx, doc, menu, 1920., time, canvas);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let canvas_id = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            assert_eq!(tree.focus, canvas_id);
            let before = status_input_trace(trace).len();
            let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
            if key == egui::Key::Space {
                events.push(egui::Event::Text(" ".into()));
            }
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, events);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("actual-canvas-origin-{key:?}-down"));
            if key == egui::Key::Enter {
                assert_eq!(rows.iter().filter(|l| l.starts_with("key|key_input|")).count(), 1);
            } else {
                assert_eq!(rows.iter().filter(|l| l.as_str() == "ext_text_input|input|||| ||").count(), 1);
                assert_eq!(rows.iter().filter(|l| l.starts_with("ext_text_input|end|")).count(), 1);
            }
            assert!(pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == key));
            let (target, _, _) = font_probe_node(&tree, label);
            font_probe_focus(ctx, doc, menu, time, target);
            let before = status_input_trace(trace).len();
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (target, Action::Click), vec![dux1a_at(target, Action::Click)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("actual-current-Font-AT-with-canvas-held-{key:?}"));
            assert_eq!(wide_para_command_count(&rows, command), 1);
            let before = status_input_trace(trace).len();
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(key, false, egui::Modifiers::NONE)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, &format!("genuine-canvas-{key:?}-up-after-Font-focus"));
            if key == egui::Key::Enter {
                assert_eq!(rows.iter().filter(|l| l.starts_with("key|key_up|")).count(), 1);
            } else {
                assert!(rows.is_empty(), "Space uses text protocol without raw keyup");
            }
            assert!(!pho_ui::runtime::keys::held(ctx).into_iter().any(|k| k.to_egui() == key));
        });
    }
}

fn current_font_route(ctx: &egui::Context, doc: &DocumentWindow) -> WideFontRoute {
    ctx.data(|d| d.get_temp::<WideFontRoute>(wide_font_input_id(doc))).unwrap_or_else(|| panic!("actual Font route"))
}

#[test]
fn wide_font_input_competing_picker_and_reopen_discard() {
    use egui::accesskit::Action;
    font_probe_fixture("font-stale-competing-picker", |ctx, doc, menu, trace, time| {
        ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(2).unwrap_or_else(|| panic!("two actual passes")));
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (family, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
        let (color, _) = FontProbePicker::Color.combo(ctx, doc, &tree);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(family.accesskit_id(), Action::Click)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (old, _, _) = wide_para_popup_node(ctx, family, &tree, "STIXGeneral");
        let old_name = doc.format.font_name;
        let before = status_input_trace(trace);
        for different in [true, false] {
            if !different {
                // Make a real previous picker receipt and then close it before
                // issuing opener + old option in one real frame.
                let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
                let (family, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
                if !egui::ComboBox::is_open(ctx, family) {
                    let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(family.accesskit_id(), Action::Click)]);
                    let _ = wide_para_snapshot(ctx, doc, menu, time);
                }
                wide_para_key_action(ctx, doc, menu, time, egui::Key::Escape);
                let _ = wide_para_snapshot(ctx, doc, menu, time);
                assert!(!egui::ComboBox::is_open(ctx, family));
            }
            let opener = if different { color } else { family };
            *time += 0.045;
            let mut observations = Vec::new();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                    time: Some(*time),
                    events: vec![dux1a_at(old, Action::Click), dux1a_at(opener.accesskit_id(), Action::Click)],
                    ..Default::default()
                },
                |ui| {
                    let raw = ui.input(|i| i.events.clone());
                    let present = |target| {
                        raw.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==Action::Click))
                    };
                    let _ = show_document(doc, ui, menu);
                    let route = current_font_route(ctx, doc);
                    observations.push((ctx.cumulative_frame_nr(), present(old), present(opener.accesskit_id()), route.popup_open_frame));
                    if ctx.current_pass_index() == 0 {
                        ctx.request_discard("actual Font matching opener+stale option");
                    }
                },
            );
            assert_eq!(out.platform_output.num_completed_passes, 2);
            out.textures_delta.clear();
            println!("FONT_ACTUAL_COMPETING_DISCARD different={different} observations={observations:?}");
            assert_eq!(observations.len(), 2);
            assert!(observations.iter().any(|(_, old, opener, _)| *old && *opener), "actual stale old and current opener delivered");
            assert_eq!(observations[0].0, observations[1].0);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            assert_eq!(doc.format.font_name, old_name);
            assert_eq!(status_input_trace(trace), before, "no old option or raw input on opening/discard frame");
        }
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (color, _) = FontProbePicker::Color.combo(ctx, doc, &tree);
        if !egui::ComboBox::is_open(ctx, color) {
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(color.accesskit_id(), Action::Click)]);
        }
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (red, _, _) = wide_para_popup_node(ctx, color, &tree, "Red");
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (red, Action::Click), vec![dux1a_at(red, Action::Click)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "Font-fresh-settled-different-picker-positive");
        assert_eq!(wide_para_command_count(&rows, ".uno:FontColor"), 1);
        assert_eq!(doc.format.text_color, "Red");
        assert!(!egui::ComboBox::is_open(ctx, color));
    });
}

#[test]
fn wide_font_input_popup_shortcut_precedence_and_canvas_held_release() {
    use egui::accesskit::Action;
    font_probe_fixture("font-popup-shortcut-canvas-held", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let canvas = page.intersect(clip).center();
        let (combo, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, _, popup) = wide_para_popup_node(ctx, combo, &tree, "STIXGeneral");
        assert!(!popup.contains(canvas));
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(canvas, false)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = wide_para_trace_observe(trace, before, "actual-canvas-origin-hold-opens-Font-popup-then-matching-up");
        assert_eq!(rows.iter().filter(|s| s.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(rows.iter().filter(|s| s.starts_with("mouse|button_up|")).count(), 1, "Font popup cannot steal genuine canvas release");
        assert_eq!(rows.iter().filter(|s| s.starts_with("command|")).count(), 0);
        if !egui::ComboBox::is_open(ctx, combo) {
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(combo.accesskit_id(), Action::Click)]);
        }
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, _, _) = wide_para_popup_node(ctx, combo, &tree, "STIXGeneral");
        let before = status_input_trace(trace);
        let alt = egui::Modifiers { alt: true, ..egui::Modifiers::NONE };
        for (key, mods) in [(egui::Key::B, egui::Modifiers::COMMAND), (egui::Key::F, egui::Modifiers::COMMAND), (egui::Key::Q, alt)] {
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(key, true, mods)]);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(key, false, mods)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            assert_eq!(status_input_trace(trace), before, "actual open Font owns popup shortcuts");
            assert!(!doc.find_open && !doc.command_search_open);
        }
        let _ = dux1b_frame(
            ctx,
            doc,
            menu,
            1920.,
            time,
            vec![status_input_key(egui::Key::AltLeft, true, alt), status_input_key(egui::Key::I, true, alt)],
        );
        let _ = dux1b_frame(
            ctx,
            doc,
            menu,
            1920.,
            time,
            vec![status_input_key(egui::Key::I, false, alt), status_input_key(egui::Key::AltLeft, false, egui::Modifiers::NONE)],
        );
        assert_eq!(doc.active_tab, RibbonTab::Insert, "actual intentional keytip still switches tab");
        assert!(!egui::ComboBox::is_open(ctx, combo));
        assert_eq!(status_input_trace(trace), before);
    });
}

#[test]
fn wide_font_input_abandoned_pointer_and_competing_fresh_canvas() {
    use egui::accesskit::Action;
    font_probe_fixture("font-abandoned-hold", |ctx, doc, menu, trace, time| {
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, hit, _) = font_probe_node(&tree, "Bold");
        let before = status_input_trace(trace);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(hit.center()), status_input_button(hit.center(), true)]);
        assert!(current_font_route(ctx, doc).buttons[0]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
        assert!(current_font_route(ctx, doc).surface.is_none() && current_font_route(ctx, doc).fence_buttons[0]);
        *time += 0.045;
        let mut lost = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
                time: Some(*time),
                focused: false,
                events: vec![egui::Event::PointerGone, egui::Event::WindowFocused(false)],
                ..Default::default()
            },
            |ui| {
                let _ = show_document(doc, ui, menu);
            },
        );
        lost.textures_delta.clear();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::WindowFocused(true)]);
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let route = current_font_route(ctx, doc);
        assert!(route.buttons[0] && !route.fence_buttons[0], "raw tombstone survives, actual abandoned hold no permanent UI disable");
        let (italic, _, _) = font_probe_node(&tree, "Italic");
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (italic, Action::Click), vec![dux1a_at(italic, Action::Click)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before.len(), "Font-fresh-AT-after-abandoned-old-hold");
        assert_eq!(wide_para_command_count(&rows, ".uno:Italic"), 1);
        let canvas = page.intersect(clip).center();
        let before = status_input_trace(trace);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, false)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        assert_eq!(status_input_trace(trace), before, "delayed old Font up must not click canvas");
        assert!(!current_font_route(ctx, doc).buttons[0]);
        let (tree, wide_page, wide_clip) = wide_para_snapshot(ctx, doc, menu, time);
        let (old, _, _) = font_probe_node(&tree, "Bold");
        let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
        // egui press hit-testing uses the previous completed pass, not merely the
        // new screen rect. A first-wide-frame click must actually hit both the
        // prior compact and current wide canvas. The distinct old outside-viewport
        // case was measured on both baseline and candidate (no widget click until
        // a settled frame, even with no stale Focus); do not invent a native hit.
        let geometry = |out: &egui::FullOutput, doc: &DocumentWindow| {
            let (atlas, clip) = status_actual_atlas_shape(out, doc);
            atlas.intersect(clip)
        };
        let compact = dux1b_frame(ctx, doc, menu, 640., time, vec![]);
        let prior_visible = geometry(&compact, doc);
        let overlap = prior_visible.intersect(wide_page.intersect(wide_clip));
        assert!(overlap.is_positive());
        let canvas = overlap.center();
        assert!(prior_visible.contains(canvas) && wide_clip.contains(canvas) && wide_page.contains(canvas));
        let prior_tree = dux1a_tree(compact);
        let prior_canvas =
            prior_tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual compact canvas"));
        let prior_hit = prior_canvas.1.bounds().unwrap_or_else(|| panic!("actual compact canvas bounds"));
        assert!(prior_hit.contains(egui::accesskit::Point::new(canvas.x as f64, canvas.y as f64)), "actual prior canvas hit");
        let before = status_input_trace(trace).len();
        *time += 0.045;
        let mut receipts = Vec::new();
        let mut first = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(*time),
                events: vec![dux1a_at(old, Action::Focus), egui::Event::PointerMoved(canvas), status_input_button(canvas, true)],
                ..Default::default()
            },
            |ui| {
                let raw = ui.input(|i| i.events.clone());
                let stale = raw.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old&&r.action==Action::Focus));
                let press = raw
                    .iter()
                    .any(|e| matches!(e,egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,..} if *pos==canvas));
                let focus_before = ctx.memory(|m| m.focused()).map(|id| id.accesskit_id());
                let _ = show_document(doc, ui, menu);
                receipts.push((stale, press, focus_before, ctx.memory(|m| m.focused()).map(|id| id.accesskit_id())));
            },
        );
        first.textures_delta.clear();
        assert!(geometry(&first, doc).contains(canvas), "actual first wide canvas hit");
        assert!(
            receipts.iter().any(|(stale, press, prior, after)| *stale && *press && *prior != Some(old) && *after != Some(old)),
            "actual retired dense Font Focus cache cannot acquire or keep focus while the competing press is delivered"
        );
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(canvas, false)]);
        let clicked = ctx.interaction_snapshot(|snapshot| snapshot.clicked).unwrap_or_else(|| panic!("actual previously hit canvas release clicked"));
        let response = ctx.read_response(clicked).unwrap_or_else(|| panic!("actual clicked response"));
        assert!(response.clicked() && response.interact_rect.contains(canvas));
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let canvas_id = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
        assert_eq!(tree.focus, canvas_id, "actual fresh competing canvas gesture can focus canvas");
        assert_eq!(clicked.accesskit_id(), canvas_id, "actual matching release clicked the real canvas, not another widget");
        assert_ne!(font_probe_node(&tree, "Bold").0, old, "old dense ID was not reused on this actual first-wide transition");
        println!(
            "FONT_COMPETING_CANVAS actual_overlap={overlap:?} point={canvas:?} actual_receipts={receipts:?} release_hit={:?}",
            response.interact_rect
        );
        let rows = wide_para_trace_observe(trace, before, "actual-fresh-canvas-competing-stale-Font-Focus");
        assert_eq!(rows.len(), 3, "exact actual canvas down, move, up, no extra mutation {rows:?}");
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|move|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
    });
}

#[test]
fn wide_font_input_actual_at_off_pointer_and_keyboard() {
    let dir = TestDir::new("font-no-at");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-font.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = egui::Context::default();
    crate::install_runtime(&ctx, crate::decide_frame(), i18n::language());
    crate::icons::install();
    crate::theme::install(&ctx);
    theme::apply_preference(&ctx, Some("white"), true);
    doc.zoom_preset = None;
    doc.zoom = 2.0;
    let mut time = 0.;
    for _ in 0..4 {
        let out = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
        assert!(out.platform_output.accesskit_update.is_none());
    }
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![
            egui::Event::PointerMoved(egui::pos2(960., 600.)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -380.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let out = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
    let surface = current_font_route(&ctx, doc).surface.unwrap_or_else(|| panic!("actual Font surface"));
    let combo =
        surface.pickers.iter().find(|p| p.identity.kind == FontPickerKind::Family).unwrap_or_else(|| panic!("actual family picker")).identity.combo;
    let hit = ctx.widget_rect_last_pass(combo).unwrap_or_else(|| panic!("actual picker WidgetRect")).interact_rect;
    let (page, clip) = status_actual_atlas_shape(&out, doc);
    assert!(page.contains(hit.center()) && !clip.contains(hit.center()));
    let before = status_input_trace(&trace);
    status_input_click(&ctx, doc, &menu, 1920., &mut time, hit.center());
    for _ in 0..3 {
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
    }
    assert!(egui::ComboBox::is_open(&ctx, combo));
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Escape);
    for _ in 0..3 {
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
    }
    assert!(!egui::ComboBox::is_open(&ctx, combo));
    assert_eq!(status_input_trace(&trace), before, "actual opener+dismissal never leak without AT");
    let mut focused = ctx.memory(|m| m.has_focus(combo));
    for _ in 0..120 {
        if focused {
            break;
        }
        wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Tab);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
        focused = ctx.memory(|m| m.has_focus(combo));
    }
    assert!(focused, "actual genuine bounded Tab navigation reaches live Font combo without AT");
    let before = status_input_trace(&trace);
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Enter);
    for _ in 0..3 {
        let out = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
        assert!(out.platform_output.accesskit_update.is_none());
    }
    assert!(egui::ComboBox::is_open(&ctx, combo));
    assert_eq!(status_input_trace(&trace), before, "genuine native keyboard Font opener, zero raw");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_font_input_abandoned_native_and_craft_key() {
    use egui::accesskit::Action;
    for leaf in [false, true] {
        font_probe_fixture(&format!("font-abandoned-key-{leaf}"), |ctx, doc, menu, trace, time| {
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (combo, _) = FontProbePicker::Family.combo(ctx, doc, &tree);
            let (bold, _, _) = font_probe_node(&tree, "Bold");
            let target = if leaf { bold } else { combo.accesskit_id() };
            font_probe_focus(ctx, doc, menu, time, target);
            let before = status_input_trace(trace).len();
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows =
                font_probe_trace(trace, before, if leaf { "Font-Craft-Bold-actual-held-Enter" } else { "Font-native-family-actual-held-Enter" });
            if leaf {
                assert_eq!(wide_para_command_count(&rows, ".uno:Bold"), 1);
            } else {
                assert!(egui::ComboBox::is_open(ctx, combo));
            }
            let held = current_font_route(ctx, doc);
            assert!(
                if leaf { held.craft_activation.contains(&egui::Key::Enter) } else { held.keys.contains(&egui::Key::Enter) },
                "actual captured Font activation origin"
            );
            let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
            let retiring = current_font_route(ctx, doc);
            assert!(
                if leaf { retiring.craft_fence.contains(&egui::Key::Enter) } else { retiring.fence_keys.contains(&egui::Key::Enter) },
                "actual retired held fence"
            );
            *time += 0.045;
            let mut lost = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
                    time: Some(*time),
                    focused: false,
                    events: vec![egui::Event::PointerGone, egui::Event::WindowFocused(false)],
                    ..Default::default()
                },
                |ui| {
                    let _ = show_document(doc, ui, menu);
                },
            );
            lost.textures_delta.clear();
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::WindowFocused(true)]);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let resumed = current_font_route(ctx, doc);
            assert!(
                !resumed.fence_keys.contains(&egui::Key::Enter) && !resumed.craft_fence.contains(&egui::Key::Enter),
                "abandoned physical key cannot hold UI forever"
            );
            if !leaf {
                assert!(resumed.keys.contains(&egui::Key::Enter), "raw native tombstone retained until real up");
            }
            let (italic, _, _) = font_probe_node(&tree, "Italic");
            let before = status_input_trace(trace).len();
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (italic, Action::Click), vec![dux1a_at(italic, Action::Click)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, "Font-fresh-AT-after-abandoned-key");
            assert_eq!(wide_para_command_count(&rows, ".uno:Italic"), 1);
            let before = status_input_trace(trace);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            assert_eq!(status_input_trace(trace), before, "delayed captured/Framework-owned Enter up must not reach the document");
            assert!(!current_font_route(ctx, doc).keys.contains(&egui::Key::Enter));
            println!("FONT_ABANDONED_KEY leaf={leaf} native_tombstone={} all_fences_clear=true", resumed.keys.contains(&egui::Key::Enter));
        });
    }
}

#[test]
fn wide_font_input_competing_fresh_other_at_during_matching_release() {
    use egui::accesskit::{Action, Role};
    for paragraph in [true, false] {
        font_probe_fixture(&format!("font-competing-at-{paragraph}"), |ctx, doc, menu, trace, time| {
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (old_bold, hit, _) = font_probe_node(&tree, "Bold");
            let before = status_input_trace(trace);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(hit.center()), status_input_button(hit.center(), true)]);
            assert!(current_font_route(ctx, doc).buttons[0]);
            let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
            let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
            let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
            font_probe_focus(ctx, doc, menu, time, canvas);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            assert_eq!(tree.focus, canvas, "real prior canvas focus while held Font release pending");
            let (bold, _, _) = font_probe_node(&tree, "Bold");
            assert_ne!(bold, old_bold, "new actual dense epoch, distinct from the held old Font leaf");
            assert!(current_font_route(ctx, doc).fence_buttons[0]);
            let target = if paragraph {
                font_probe_node(&tree, "Center").0
            } else {
                let surface = status_input_surface(ctx, doc);
                status_input_node(&tree, Role::Button, "Zoom out", &surface).0
            };
            let old_zoom = doc.zoom;
            let pos = page.intersect(clip).center();
            *time += 0.045;
            let mut observations = Vec::new();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                    time: Some(*time),
                    events: vec![
                        dux1a_at(old_bold, Action::Focus),
                        dux1a_at(bold, Action::Focus),
                        dux1a_at(target, Action::Click),
                        status_input_button(pos, false),
                    ],
                    ..Default::default()
                },
                |ui| {
                    let actual = ui.input(|i| i.events.clone());
                    let old_stale =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old_bold&&r.action==Action::Focus));
                    let stale =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==bold&&r.action==Action::Focus));
                    let live =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==Action::Click));
                    let up =
                        actual.iter().any(|e| matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. }));
                    let _ = show_document(doc, ui, menu);
                    observations.push((old_stale, stale, live, up, ctx.memory(|m| m.focused())));
                },
            );
            out.textures_delta.clear();
            assert!(
                observations.iter().any(|(old_stale, stale, live, up, _)| *old_stale && *stale && *live && *up),
                "actual old dense and current fenced Focus/current other AT/matching up same pass"
            );
            let rows = font_probe_trace(
                trace,
                before.len(),
                if paragraph { "Font-competing-current-Paragraph-AT" } else { "Font-competing-current-status-AT" },
            );
            if paragraph {
                assert_eq!(wide_para_command_count(&rows, Alignment::Center.command()), 1);
                assert_eq!(doc.format.alignment, Alignment::Center);
            } else {
                assert!(rows.is_empty());
                assert!((doc.zoom - (old_zoom - 0.1)).abs() < 0.001);
            }
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            assert_ne!(tree.focus, bold, "delivered current fenced Font Focus rejected");
            assert_ne!(tree.focus, old_bold, "delivered retired Font Focus rejected");
            assert!(
                observations.iter().any(|(old_stale, stale, live, up, focus)| *old_stale
                    && *stale
                    && *live
                    && *up
                    && focus.is_none_or(|id| id.accesskit_id() != canvas)),
                "competing current AT action must not synthesize historical Canvas restore"
            );
            println!("FONT_COMPETING_CURRENT_AT paragraph={paragraph} observations={observations:?} actual_focus={:?}", tree.focus);
            let (italic, _, _) = font_probe_node(&tree, "Italic");
            let before = status_input_trace(trace).len();
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (italic, Action::Click), vec![dux1a_at(italic, Action::Click)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = font_probe_trace(trace, before, "Font-fresh-after-competing-AT");
            assert_eq!(wide_para_command_count(&rows, ".uno:Italic"), 1);
        });
    }
}

#[test]
fn wide_font_input_interleaved_cross_button_ownership() {
    font_probe_fixture("font-cross-interleaved-buttons", |ctx, doc, menu, trace, time| {
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let (_, font, _) = font_probe_node(&tree, "Bold");
        let (_, paragraph, _) = font_probe_node(&tree, "Center");
        let status = status_input_surface(ctx, doc);
        let canvas = page.intersect(clip).center();
        let secondary =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        for (label, hit) in [("Font", font.center()), ("Paragraph", paragraph.center()), ("status", status.rect.center())] {
            let before = status_input_trace(trace).len();
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(hit), secondary(hit, true)]);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas), secondary(canvas, false)]);
            let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(canvas, false)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = wide_para_trace_observe(trace, before, &format!("actual-canvas-primary-cross-{label}-secondary"));
            let transitions = rows.iter().filter(|r| r.starts_with("mouse|button_")).collect::<Vec<_>>();
            assert_eq!(transitions.len(), 2, "only real canvas-origin primary down/up, no {label} secondary transition: {rows:?}");
            assert!(transitions[0].starts_with("mouse|button_down|") && transitions[1].starts_with("mouse|button_up|"));
            assert!(transitions.iter().all(|r| r.ends_with("|0|")), "actual primary transitions, not lost/swapped secondary: {rows:?}");
            assert!(rows.iter().all(|r| r.starts_with("mouse|")), "no extra formatting/keys/text: {rows:?}");
        }
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 1920., time, canvas);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::Text("x".into())]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = font_probe_trace(trace, before, "fresh-canv-click-and-text");
        assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|input||||x||").count(), 1);
        assert_eq!(rows.iter().filter(|r| r.as_str() == "ext_text_input|end||||||").count(), 1);
    });
}

// B2 is an actual measured Font-only alternate; the prior width vector and
// whole-group page threshold remain unchanged.
#[test]
fn font_density_selection_fallback_keeps_original_and_b1() {
    let mut measured = RibbonWidths {
        key: RibbonMeasureKey {
            tab: RibbonTab::Home,
            language: "en".into(),
            dark: false,
            pixels_per_point: 1.,
            font_name: "Noto Sans",
            font_size: "12".into(),
            color: "Black",
            highlight: "None",
            spacing: LineSpacing::Single,
        },
        groups: vec![201., 320., 332., 542.],
        separator: 8.,
        balanced_paragraph: Some((2, 248.)),
        dense_font: Some((1, 304.)),
        wide_styles: None,
    };
    let original = measured.groups.iter().sum::<f32>() + measured.separator * 3.;
    assert_eq!(selected_dense_font(&measured, original, false, Some(248.)), Some(304.));
    assert_eq!(selected_dense_font(&measured, original - 1., false, Some(248.)), None, "never promote original nonfit");
    assert_eq!(selected_dense_font(&measured, original + 100., true, Some(248.)), None, "never alter adaptive page");
    assert_eq!(selected_dense_font(&measured, original + 100., false, None), None, "do not substitute Font when B1 was not selected");
    assert_eq!(selected_dense_font(&measured, original, false, Some(original)), None, "combined measured alternate must fit");
    for invalid in [0., f32::NAN, f32::INFINITY, 320., 321.] {
        measured.dense_font = Some((1, invalid));
        assert_eq!(selected_dense_font(&measured, original + 100., false, Some(248.)), None, "invalid/no-gain dense measurement {invalid}");
    }
    measured.dense_font = None;
    assert_eq!(selected_dense_font(&measured, original + 100., false, Some(248.)), None);
    assert_eq!(measured.balanced_paragraph, Some((2, 248.)), "optional Font never mutates prior measured B1");
}

fn font_density_actual_geometry(
    ctx: &egui::Context,
    doc: &DocumentWindow,
    out: &egui::FullOutput,
    dimensions: egui::Vec2,
    scale: f32,
    theme_name: &str,
    default_format: bool,
) -> (bool, f32, f32) {
    use egui::accesskit::{Action, Role};
    let (balanced, total, offset) = balanced_paragraph_actual_geometry(ctx, doc, out, dimensions.x, dimensions.y, scale, theme_name);
    let page = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual current RibbonPage"));
    let measured = ctx
        .data(|d| d.get_temp::<RibbonWidths>(egui::Id::unique(("ribbon-widths", &doc.session_id, RibbonTab::Home as u8))))
        .unwrap_or_else(|| panic!("actual measured original and alternate"));
    assert_eq!(page.widths, measured.groups);
    assert_eq!(page.gap, measured.separator);
    assert_eq!(page.dense_font, selected_dense_font(&measured, page.row, page.adaptive, page.balanced_paragraph));
    let font_index = ribbon_entries(RibbonTab::Home).iter().position(|e| e.label() == "Font").unwrap_or_else(|| panic!("original Font index"));
    let original = measured.groups[font_index];
    let font_measure = measured.dense_font.unwrap_or_else(|| panic!("actual finite independent Font alternate"));
    assert_eq!(font_measure.0, font_index);
    if page.adaptive {
        assert!(!balanced && page.dense_font.is_none() && current_font_route(ctx, doc).surface.is_none(), "original adaptive path unchanged");
        println!(
            "FONT_DENSITY_VECTOR|{}|{}|{scale}|{}|row={}|gap={}|widths={:?}|adaptive=true|original_font={original}|alternate={}",
            i18n::language(),
            theme_name,
            dimensions.x,
            page.row,
            page.gap,
            page.widths,
            font_measure.1
        );
        return (false, total, offset);
    }
    assert!(balanced && page.balanced_paragraph.is_some(), "prior B1 selected first");
    let surface = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual all-fit Font scope"));
    let dense = page.dense_font.is_some();
    assert_eq!(surface.dense_scope, dense.then_some(surface.scope));
    let selected = page.dense_font.unwrap_or(original);
    assert!((surface.rect.width() - selected).abs() <= 1., "actual group rect {:?} / selected measured {selected}", surface.rect);
    if default_format {
        assert!(dense, "default supported fixture all-fit has actual narrower alternate");
        assert!((original - 284.).abs() <= 0.5 && (selected - 280.).abs() <= 0.5,
            "actual dense lower row now fits the 280pt real top row, measured {original}→{selected}");
        if i18n::language() == "en" {
            assert!((selected + page.gap - 288.).abs() <= 2., "actual divider span without unavailable Word split variants, actual {}", selected + page.gap);
        }
    }
    let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual AT tree"));
    let group = ribbon_groups(RibbonTab::Home).find(|g| g.label == "Font").unwrap_or_else(|| panic!("actual registered Font group"));
    let (row1, row2) = font_group_rows(group.commands);
    assert_eq!((row1.len(), row2.len()), (6, 9));
    assert_eq!(surface.leaves.len(), 16);
    let leaves = surface
        .leaves
        .iter()
        .take(15)
        .zip(row1.iter().chain(&row2))
        .map(|(id, command)| {
            let node =
                &tree.nodes.iter().find(|(node_id, _)| *node_id == id.accesskit_id()).unwrap_or_else(|| panic!("actual Font node {command:?}")).1;
            let widget = ctx.widget_rect_last_pass(*id).unwrap_or_else(|| panic!("actual Font widget {command:?}"));
            assert!(
                surface.rect.contains_rect(widget.interact_rect) && widget.interact_rect.is_positive(),
                "complete actual Font hit {command:?} {:?}",
                widget.interact_rect
            );
            let enabled = matches!(command_availability(*command, CommandState::for_document(doc)), Availability::Enabled);
            assert_eq!(node.is_disabled(), !enabled, "actual availability {command:?}");
            if enabled {
                assert!(node.supports_action(Action::Click), "actual actionable control {command:?}");
            }
            match command {
                CommandId::FontFamily => {
                    assert_eq!(node.role(), Role::ComboBox);
                    assert_eq!(node.value(), Some(doc.format.font_name));
                }
                CommandId::FontSize => {
                    assert_eq!(node.role(), Role::ComboBox);
                    assert_eq!(node.label(), Some(i18n::t("Font size")));
                }
                CommandId::FontColor | CommandId::Highlight => {
                    assert_eq!(node.role(), Role::ComboBox);
                    assert_eq!(node.label(), Some(i18n::t(if *command == CommandId::FontColor { "Font color" } else { "Highlight color" })));
                    let _picker = surface.pickers.iter().find(|p| p.identity.combo == *id).unwrap_or_else(|| panic!("actual typed Font picker"));
                    assert!((widget.interact_rect.width() - 42.).abs() <= 1. && widget.interact_rect.height() >= 24. - 0.05,
                        "one whole actual color/swatch/chevron target {:?}", widget.interact_rect);
                    assert_eq!(widget.rect, widget.interact_rect);
                    return widget.rect;
                }
                _ => {
                    assert_eq!(node.role(), Role::Button);
                    assert_eq!(node.label(), Some(i18n::t(command_spec(*command).label)));
                    assert!(
                        widget.interact_rect.width() >= 24.0 - 0.05 && widget.interact_rect.height() >= 24.0 - 0.05,
                        "unchanged 24pt icon hit {command:?}"
                    );
                }
            }
            widget.rect
        })
        .collect::<Vec<_>>();
    assert_eq!(leaves.len(), 15);
    for pair in leaves[..6].windows(2) {
        assert!((pair[1].left() - pair[0].right() - 4.).abs() <= 0.25, "unchanged actual top-row gap {pair:?}");
    }
    for pair in leaves[6..].windows(2) {
        let expected = if dense { 2. } else { 4. };
        assert!((pair[1].left() - pair[0].right() - expected).abs() <= 0.25, "actual eight lower gaps {expected}pt {pair:?}");
    }
    assert!(leaves[..6].iter().all(|r| r.bottom() <= leaves[6].top()));
    assert!(
        leaves.iter().enumerate().all(|(i, r)| leaves.iter().enumerate().all(|(j, other)| i == j || !r.intersects(*other))),
        "actual Font controls disjoint"
    );
    let launcher = *surface.leaves.last().unwrap_or_else(|| panic!("actual Font launcher"));
    let launch = ctx.widget_rect_last_pass(launcher).unwrap_or_else(|| panic!("actual launcher rect")).interact_rect;
    let caption_id = surface.caption.unwrap_or_else(|| panic!("actual legacy natural caption"));
    let caption = ctx.widget_rect_last_pass(caption_id).unwrap_or_else(|| panic!("actual Font caption"));
    assert!(surface.rect.contains_rect(launch) && (launch.width() - 16.).abs() <= 0.05 && (launch.height() - 16.).abs() <= 0.05);
    assert!(
        (caption.rect.center().x - surface.rect.center().x).abs() <= 1.0
            && surface.rect.contains_rect(caption.interact_rect)
            && !caption.interact_rect.intersects(launch),
        "legacy centered natural caption and launcher {caption:?} {launch:?}"
    );
    let node = &tree.nodes.iter().find(|(id, _)| *id == caption_id.accesskit_id()).unwrap_or_else(|| panic!("actual caption node")).1;
    assert_eq!(node.role(), Role::Label);
    assert_eq!(node.value(), Some(i18n::t("Font")));
    let painted = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == i18n::t("Font") && surface.rect.contains_rect(t.visual_bounding_rect()) => {
                Some(t.galley.size())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(painted.len(), 1);
    assert!((caption.rect.size() - painted[0]).length() <= 1., "actual natural centered caption hit");
    assert!(leaves.iter().all(|r| !r.intersects(launch) && !r.intersects(caption.rect)));
    println!(
        "FONT_DENSITY_VECTOR|{}|{}|{scale}|{}|row={}|gap={}|widths={:?}|adaptive=false|original_font={original}|alternate={}|dense={dense}|selected={selected}|actual={:?}|caption={:?}|launcher={launch:?}|row2_actual={:?}",
        i18n::language(),
        theme_name,
        dimensions.x,
        page.row,
        page.gap,
        page.widths,
        font_measure.1,
        surface.rect,
        caption.rect,
        &leaves[6..]
    );
    (dense, total, offset)
}

#[test]
fn font_density_geometry_threshold_and_dynamic_format_matrix() {
    let dir = TestDir::new("dense-font-geometry-matrix");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-font-density.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual doc"));
    doc.zoom_preset = None;
    doc.zoom = 1.;
    let before = status_input_trace(&trace);
    let original_format = doc.format.clone();
    let mut profiles = 0;
    let mut dynamic = 0;
    for lang in ["en", "vi"] {
        for theme_name in ["white", "black"] {
            for scale in [1., 1.25] {
                assert!(i18n::set_language(lang));
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), true);
                let mut time = 0.;
                let wide = balanced_paragraph_matrix_frame(&ctx, doc, &menu, &mut time, 3200., 1032., scale);
                let (dense, total, offset) = font_density_actual_geometry(&ctx, doc, &wide, egui::vec2(3200., 1032.), scale, theme_name, true);
                assert!(dense);
                profiles += 1;
                let threshold = total + offset;
                for (width, height) in [
                    (640., 480.),
                    (900., 600.),
                    (1100., 800.),
                    (1366., 768.),
                    (1920., 1032.),
                    ((threshold - 2.).floor(), 1032.),
                    ((threshold + 2.).ceil(), 1032.),
                ] {
                    let out = balanced_paragraph_matrix_frame(&ctx, doc, &menu, &mut time, width, height, scale);
                    let (actual, t, off) = font_density_actual_geometry(&ctx, doc, &out, egui::vec2(width, height), scale, theme_name, true);
                    assert!((t - total).abs() <= 0.05 && (off - offset).abs() <= 0.05, "original threshold independent of alternate and width");
                    assert_eq!(actual, width > threshold);
                    // A smaller measured Clipboard group can now fit Vietnamese at
                    // 1920px. The real measured threshold above, including probes on
                    // both sides, remains the source of truth for adaptive routing.
                    profiles += 1;
                }
                // Long supported family and real typed size state: choose from actual
                // measured alternate only; do not require a fixed saving if row1 dominates.
                doc.format.font_name = FONT_FAMILIES[3];
                doc.format.font_size = crate::document::FontSizeState::Points(96.);
                let out = balanced_paragraph_matrix_frame(&ctx, doc, &menu, &mut time, 3200., 1032., scale);
                assert_eq!(doc.format.font_name, FONT_FAMILIES[3]);
                assert_eq!(doc.format.font_size, crate::document::FontSizeState::Points(96.));
                let _ = font_density_actual_geometry(&ctx, doc, &out, egui::vec2(3200., 1032.), scale, theme_name, false);
                dynamic += 1;
                doc.format = original_format.clone();
            }
        }
    }
    assert_eq!((profiles, dynamic), (64, 8));
    assert_eq!(status_input_trace(&trace), before, "actual isolated measurement and layout never dispatch fake bridge input");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    println!("FONT_DENSITY_MATRIX actual profiles={profiles} dynamic_format={dynamic}");
}

fn font_density_focus_visible_canvas(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    width: f32,
) -> egui::accesskit::NodeId {
    let _ = dux1b_settled_tree(ctx, doc, menu, width, time);
    let out = dux1b_frame(ctx, doc, menu, width, time, vec![]);
    let (atlas, clip) = status_actual_atlas_shape(&out, doc);
    let rect = atlas.intersect(clip);
    assert!(rect.is_positive());
    status_input_click(ctx, doc, menu, width, time, rect.center());
    let tree = dux1b_settled_tree(ctx, doc, menu, width, time);
    let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual current canvas")).0;
    assert_eq!(tree.focus, canvas);
    canvas
}

#[test]
fn font_density_retired_pickers_never_reuse_actual_option_ids() {
    use egui::accesskit::Action;
    for picker in [FontProbePicker::Family, FontProbePicker::Color, FontProbePicker::Highlight] {
        font_probe_fixture(&format!("font-density-retired-{picker:?}"), |ctx, doc, menu, trace, time| {
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let old = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual dense Font surface"));
            assert!(old.dense_scope.is_some());
            let (combo, _) = picker.combo(ctx, doc, &tree);
            let original = picker.current(doc);
            let before = status_input_trace(trace);
            let _ = font_probe_delivery(
                ctx,
                doc,
                menu,
                time,
                1920.,
                (combo.accesskit_id(), Action::Click),
                vec![dux1a_at(combo.accesskit_id(), Action::Click)],
            );
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (old_option, _, _) = wide_para_popup_node(ctx, combo, &tree, picker.choice());
            assert_eq!(status_input_trace(trace), before);
            let offered = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual prior offered Font picker"));
            assert!(
                offered.pickers.iter().any(|p| p.identity.combo == combo && p.popup_leaves.iter().any(|id| id.accesskit_id() == old_option)),
                "exact prior real typed chooser recorded the old option"
            );
            let _ = font_density_stale_picker_frame(ctx, doc, menu, time, (egui::vec2(640., 480.), 1.), old_option);
            let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
            assert!(current_font_route(ctx, doc).surface.is_none());
            assert!(!egui::ComboBox::is_open(ctx, combo));
            assert_eq!(picker.current(doc), original);
            assert_eq!(status_input_trace(trace), before, "retiring old picker cannot select or leak");
            let canvas = font_density_focus_visible_canvas(ctx, doc, menu, time, 640.);
            let before = status_input_trace(trace);
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (old_option, Action::Focus), vec![dux1a_at(old_option, Action::Focus)]);
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            assert_eq!(tree.focus, canvas, "retired exact old picker Focus cache cannot steal real canvas");
            assert_eq!(status_input_trace(trace), before);
            let fresh = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual fresh dense Font surface"));
            assert_ne!(old.dense_scope, fresh.dense_scope);
            assert!(old.leaves.iter().all(|id| !fresh.leaves.contains(id)), "all actual Font controls have a fresh dense epoch");
            let (new_combo, _) = picker.combo(ctx, doc, &tree);
            assert_ne!(new_combo, combo);
            let _ = font_probe_delivery(
                ctx,
                doc,
                menu,
                time,
                1920.,
                (new_combo.accesskit_id(), Action::Click),
                vec![dux1a_at(new_combo.accesskit_id(), Action::Click)],
            );
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (new_option, _, _) = wide_para_popup_node(ctx, new_combo, &tree, picker.choice());
            assert_ne!(new_option, old_option);
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (old_option, Action::Click), vec![dux1a_at(old_option, Action::Click)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            assert_eq!(picker.current(doc), original);
            assert_eq!(status_input_trace(trace), before, "old option cannot choose inside a new actual popup");
            if !egui::ComboBox::is_open(ctx, new_combo) {
                let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(new_combo.accesskit_id(), Action::Click)]);
            }
            let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
            let (new_option, _, _) = wide_para_popup_node(ctx, new_combo, &tree, picker.choice());
            let before = status_input_trace(trace).len();
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (new_option, Action::Click), vec![dux1a_at(new_option, Action::Click)]);
            let _ = wide_para_snapshot(ctx, doc, menu, time);
            let rows = wide_para_trace_observe(trace, before, "density-fresh-real-picker-positive");
            assert_eq!(rows.len(), 1);
            assert_eq!(wide_para_command_count(&rows, picker.command()), 1);
            assert_eq!(picker.current(doc), picker.choice());
            assert!(!egui::ComboBox::is_open(ctx, new_combo));
            println!(
                "FONT_DENSITY_RETIRED_PICKER {picker:?} old_scope={:?} new_scope={:?} old_option={old_option:?} new_option={new_option:?}",
                old.dense_scope, fresh.dense_scope
            );
        });
    }
}

#[test]
fn font_density_retired_legacy_centered_caption_screen_reader_focus() {
    use egui::accesskit::{Action, Role};
    font_probe_fixture("font-density-reader-caption", |ctx, doc, menu, trace, time| {
        ctx.options_mut(|o| o.screen_reader = true);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let surface = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual Font surface"));
        let old = surface.caption.unwrap_or_else(|| panic!("actual legacy Font centered caption"));
        let node = &tree.nodes.iter().find(|(id, _)| *id == old.accesskit_id()).unwrap_or_else(|| panic!("real caption AT node")).1;
        assert_eq!(node.role(), Role::Label);
        assert_eq!(node.value(), Some("Font"));
        assert!(node.supports_action(Action::Focus) && node.supports_action(Action::Click));
        let widget = ctx.widget_rect_last_pass(old).unwrap_or_else(|| panic!("real caption rect/sense"));
        assert!(widget.sense.is_focusable() && widget.sense.senses_click() && widget.sense.senses_drag());
        assert!((widget.rect.center().x - surface.rect.center().x).abs() <= 1.0);
        let before = status_input_trace(trace);
        font_probe_focus(ctx, doc, menu, time, old.accesskit_id());
        assert_eq!(status_input_trace(trace), before);
        *time += 0.045;
        let mut click_receipts = Vec::new();
        let mut click_out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(*time),
                events: vec![dux1a_at(old.accesskit_id(), Action::Click)],
                ..Default::default()
            },
            |ui| {
                let delivered = ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old.accesskit_id()&&r.action==Action::Click))
                });
                let _ = show_document(doc, ui, menu);
                click_receipts.push((delivered, ui.ctx().read_response(old).is_some_and(|response| response.clicked())));
            },
        );
        click_out.textures_delta.clear();
        assert!(click_receipts.contains(&(true, true)), "actual centered caption selectable click");
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        assert_eq!(status_input_trace(trace), before, "centered selectable caption no command/input");
        let _ =
            font_probe_delivery(ctx, doc, menu, time, 640., (old.accesskit_id(), Action::Focus), vec![dux1a_at(old.accesskit_id(), Action::Focus)]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let canvas = font_density_focus_visible_canvas(ctx, doc, menu, time, 640.);
        let before = status_input_trace(trace);
        let _ =
            font_probe_delivery(ctx, doc, menu, time, 1920., (old.accesskit_id(), Action::Focus), vec![dux1a_at(old.accesskit_id(), Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        assert_eq!(tree.focus, canvas, "retired dense caption cache cannot steal actual canvas focus");
        let fresh = current_font_route(ctx, doc)
            .surface
            .unwrap_or_else(|| panic!("actual fresh Font scope"))
            .caption
            .unwrap_or_else(|| panic!("fresh Font caption"));
        assert_ne!(fresh, old);
        font_probe_focus(ctx, doc, menu, time, fresh.accesskit_id());
        assert_eq!(status_input_trace(trace), before, "fresh actual centered caption remains focusable without backend");
        println!("FONT_DENSITY_CAPTION old={old:?} fresh={fresh:?} retained_centered_caption_sense");
    });
}

#[test]
fn font_density_cross_paragraph_retired_hold_and_current_font_action() {
    use egui::accesskit::Action;
    font_probe_fixture("font-density-cross-paragraph-held", |ctx, doc, menu, trace, time| {
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let (old_center, hit, _) = font_probe_node(&tree, "Center");
        let old_para = wide_para_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual prior Paragraph surface"));
        let before = status_input_trace(trace);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(hit.center()), status_input_button(hit.center(), true)]);
        assert!(wide_para_route(ctx, doc).buttons[0]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let (new_center, _, _) = font_probe_node(&tree, "Center");
        let new_para = wide_para_route(ctx, doc).surface.unwrap_or_else(|| panic!("fresh actual Paragraph"));
        assert_ne!(new_center, old_center);
        assert_ne!(new_para.balanced_scope, old_para.balanced_scope);
        assert!(wide_para_route(ctx, doc).fence_buttons[0]);
        let (italic, _, _) = font_probe_node(&tree, "Italic");
        let pos = page.intersect(clip).center();
        let old_alignment = doc.format.alignment;
        *time += 0.045;
        let mut receipts = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(*time),
                events: vec![
                    dux1a_at(old_center, Action::Click),
                    dux1a_at(new_center, Action::Click),
                    dux1a_at(italic, Action::Click),
                    status_input_button(pos, false),
                ],
                ..Default::default()
            },
            |ui| {
                let raw = ui.input(|i| i.events.clone());
                let has = |id| raw.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==id&&r.action==Action::Click));
                let up = raw.iter().any(|e| matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. }));
                let _ = show_document(doc, ui, menu);
                receipts.push((has(old_center), has(new_center), has(italic), up));
            },
        );
        out.textures_delta.clear();
        assert!(
            receipts.contains(&(true, true, true, true)),
            "actual old/current moved Paragraph stale plus real current Font and matching up same pass"
        );
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let rows = wide_para_trace_observe(trace, before.len(), "density-cross-retired-Paragraph-current-Font");
        assert_eq!(rows.len(), 1);
        assert_eq!(wide_para_command_count(&rows, ".uno:Italic"), 1);
        assert_eq!(doc.format.alignment, old_alignment);
        assert!(!wide_para_route(ctx, doc).buttons[0]);
        let (right, _, _) = font_probe_node(&tree, "Right");
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., (right, Action::Click), vec![dux1a_at(right, Action::Click)]);
        let (tree, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
        let rows = wide_para_trace_observe(trace, before, "density-cross-fresh-Paragraph-positive");
        assert_eq!(rows.len(), 1);
        assert_eq!(wide_para_command_count(&rows, Alignment::Right.command()), 1);
        let (_, font_hit, _) = font_probe_node(&tree, "Bold");
        let canvas = page.intersect(clip).center();
        let before = status_input_trace(trace).len();
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![egui::Event::PointerMoved(font_hit.center())]);
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(font_hit.center(), false)]);
        let _ = wide_para_snapshot(ctx, doc, menu, time);
        let rows = wide_para_trace_observe(trace, before, "density-cross-real-canvas-matching-release");
        assert_eq!(rows.len(), 4);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("mouse|button_up|")).count(), 1);
        assert_eq!(rows.iter().filter(|r| r.starts_with("command|")).count(), 0);
    });
}

fn font_density_stale_picker_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    (dimensions, scale): (egui::Vec2, f32),
    target: egui::accesskit::NodeId,
) -> egui::FullOutput {
    use egui::accesskit::Action;
    *time += 0.045;
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, dimensions)),
        time: Some(*time),
        events: vec![dux1a_at(target, Action::Click), dux1a_at(target, Action::Focus)],
        ..Default::default()
    };
    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("actual root viewport")).native_pixels_per_point = Some(scale);
    let mut receipts = Vec::new();
    let mut out = ctx.run_ui(input, |ui| {
        let raw = ui.input(|i| i.events.clone());
        let delivered = |action| raw.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==action));
        let click = delivered(Action::Click);
        let focus = delivered(Action::Focus);
        let _ = show_document(doc, ui, menu);
        receipts.push((click, focus, ui.ctx().memory(|m| m.focused()).map(|id| id.accesskit_id())));
    });
    out.textures_delta.clear();
    assert_eq!(out.pixels_per_point, scale);
    assert!(
        receipts.iter().any(|(click, focus, after)| *click && *focus && *after != Some(target)),
        "actual same-pass retired picker Click+Focus and no stale acquired focus {receipts:?}"
    );
    println!("FONT_DENSITY_RETIRED_ACTUAL_DELIVERY target={target:?} dims={dimensions:?} scale={scale} receipts={receipts:?}");
    out
}

fn font_density_actual_at_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    (dimensions, scale): (egui::Vec2, f32),
    (target, action): (egui::accesskit::NodeId, egui::accesskit::Action),
) -> egui::FullOutput {
    *time += 0.045;
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, dimensions)),
        time: Some(*time),
        events: vec![dux1a_at(target, action)],
        ..Default::default()
    };
    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("actual root viewport")).native_pixels_per_point = Some(scale);
    let mut delivered = false;
    let mut out = ctx.run_ui(input, |ui| {
        delivered |=
            ui.input(|i| i.events.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==action)));
        let _ = show_document(doc, ui, menu);
    });
    out.textures_delta.clear();
    assert_eq!(out.pixels_per_point, scale);
    assert!(delivered, "actual localized AT {action:?} delivered {target:?}");
    out
}

#[test]
fn font_density_persistent_dpi_locale_and_no_gain_epoch() {
    use egui::accesskit::{Action, Role};
    font_probe_fixture("font-density-in-place-actual-variant", |ctx, doc, menu, trace, time| {
        let dims = egui::vec2(3200., 1032.);
        let mut scale = 1.;
        let original_font = doc.format.font_name;
        let original_size = doc.format.font_size;
        for step in ["native-dpi", "locale", "no-gain", "dense-again"] {
            let before_frame = balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale);
            assert_eq!(before_frame.pixels_per_point, scale);
            let tree = dux1a_tree(before_frame);
            let old = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual prior Font surface"));
            let old_para = wide_para_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual prior balanced Paragraph"));
            assert_eq!(old.dense_scope.is_some(), step != "dense-again");
            let old_combo = old
                .pickers
                .iter()
                .find(|p| p.identity.kind == FontPickerKind::Color)
                .unwrap_or_else(|| panic!("actual prior typed FontColor"))
                .identity
                .combo;
            let color_node =
                &tree.nodes.iter().find(|(id, _)| *id == old_combo.accesskit_id()).unwrap_or_else(|| panic!("actual prior localized chooser")).1;
            assert_eq!(color_node.role(), Role::ComboBox);
            assert_eq!(color_node.label(), Some(i18n::t("Font color")));
            assert!(!color_node.is_disabled());
            let wanted = if doc.format.text_color == "Black" { "Red" } else { "Black" };
            let original_color = doc.format.text_color;
            let before = status_input_trace(trace);
            let _ = font_density_actual_at_frame(ctx, doc, menu, time, (dims, scale), (old_combo.accesskit_id(), Action::Click));
            let out = balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale);
            let tree = dux1a_tree(out);
            let (old_option, _, _) = wide_para_popup_node(ctx, old_combo, &tree, i18n::t(wanted));
            let offering = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual typed receipt"));
            assert!(
                offering.pickers.iter().any(|p| p.identity.combo == old_combo && p.popup_leaves.iter().any(|id| id.accesskit_id() == old_option))
            );
            assert_eq!(status_input_trace(trace), before);
            match step {
                "native-dpi" => scale = 1.25,
                "locale" => assert!(i18n::set_language("vi")),
                "no-gain" => {
                    doc.format.font_name = FONT_FAMILIES[3];
                    doc.format.font_size = crate::document::FontSizeState::Points(96.);
                }
                "dense-again" => {
                    doc.format.font_name = original_font;
                    doc.format.font_size = original_size;
                }
                _ => unreachable!("fixed variant test sequence"),
            }
            let _ = font_density_stale_picker_frame(ctx, doc, menu, time, (dims, scale), old_option);
            let out = balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale);
            assert_eq!(out.pixels_per_point, scale);
            let tree = dux1a_tree(out);
            let page = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual measured page after change"));
            assert!(!page.adaptive && page.balanced_paragraph.is_some());
            assert_eq!(page.scale, scale);
            assert_eq!(page.language, i18n::language());
            let current = current_font_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual current Font group"));
            let current_para = wide_para_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual current Paragraph group"));
            assert_eq!(current.dense_scope.is_some(), step != "no-gain");
            assert_eq!(page.dense_font.is_some(), step != "no-gain");
            assert_ne!(current.scope, old.scope);
            assert_ne!(current_para.balanced_scope, old_para.balanced_scope, "actual B1 shared scope epoch retired on this moved route");
            assert!(old.leaves.iter().all(|id| !current.leaves.contains(id)));
            assert!(!egui::ComboBox::is_open(ctx, old_combo));
            assert_eq!(doc.format.text_color, original_color);
            assert_eq!(status_input_trace(trace), before, "actual stale option did not mutate or leak backend at in-place transition");
            let font_index =
                ribbon_entries(RibbonTab::Home).iter().position(|e| e.label() == "Font").unwrap_or_else(|| panic!("actual Font registry"));
            let measured = ctx
                .data(|d| d.get_temp::<RibbonWidths>(egui::Id::unique(("ribbon-widths", &doc.session_id, RibbonTab::Home as u8))))
                .unwrap_or_else(|| panic!("actual measured vectors"));
            if step == "no-gain" {
                assert_eq!(measured.dense_font.unwrap_or_else(|| panic!("actual alternate measure")).1, page.widths[font_index]);
                assert!((current.rect.width() - page.widths[font_index]).abs() <= 1.);
            }
            if matches!(step, "no-gain" | "dense-again") {
                assert!((current.rect.left() - old.rect.left()).abs() <= 0.05);
                assert!(
                    ((current_para.rect.left() - old_para.rect.left()) - (current.rect.width() - old.rect.width())).abs() <= 0.05,
                    "actual downstream Paragraph moves by measured Font width change"
                );
            }
            // No open popup now: genuine actual visible canvas Focus is kept
            // against later retired dense options. Old legacy IDs deliberately
            // retain only their previous live-transition guarantee.
            let canvas =
                tree.nodes.iter().find(|(_, n)| n.label() == Some(i18n::t("Document canvas"))).unwrap_or_else(|| panic!("actual localized Canvas")).0;
            let _ = font_density_actual_at_frame(ctx, doc, menu, time, (dims, scale), (canvas, Action::Focus));
            let tree = dux1a_tree(balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale));
            assert_eq!(tree.focus, canvas);
            let before = status_input_trace(trace);
            if old.dense_scope.is_some() {
                let _ = font_density_actual_at_frame(ctx, doc, menu, time, (dims, scale), (old_option, Action::Focus));
                let tree = dux1a_tree(balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale));
                assert_eq!(tree.focus, canvas, "retired dense option cache cannot steal actual prior Canvas focus");
                assert_eq!(status_input_trace(trace), before);
            }
            let current_combo = current
                .pickers
                .iter()
                .find(|p| p.identity.kind == FontPickerKind::Color)
                .unwrap_or_else(|| panic!("actual new typed chooser"))
                .identity
                .combo;
            assert_ne!(current_combo, old_combo);
            let _ = font_density_actual_at_frame(ctx, doc, menu, time, (dims, scale), (current_combo.accesskit_id(), Action::Click));
            let tree = dux1a_tree(balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale));
            let (new_option, _, _) = wide_para_popup_node(ctx, current_combo, &tree, i18n::t(wanted));
            assert_ne!(new_option, old_option);
            assert_eq!(status_input_trace(trace), before);
            let _ = font_density_actual_at_frame(ctx, doc, menu, time, (dims, scale), (new_option, Action::Click));
            let _ = balanced_paragraph_matrix_frame(ctx, doc, menu, time, dims.x, dims.y, scale);
            let rows = wide_para_trace_observe(trace, before.len(), "density-persistent-current-localized-picker-positive");
            assert_eq!(rows.len(), 1);
            assert_eq!(wide_para_command_count(&rows, ".uno:FontColor"), 1);
            assert_eq!(doc.format.text_color, wanted);
            assert!(!egui::ComboBox::is_open(ctx, current_combo));
            println!(
                "FONT_DENSITY_PERSISTENT_EPOCH {step} actual_scale={scale} lang={} old_scope={:?} current_scope={:?} old_font_width={} current_font_width={} old_para={:?} new_para={:?}",
                page.language,
                old.dense_scope,
                current.dense_scope,
                old.rect.width(),
                current.rect.width(),
                old_para.rect,
                current_para.rect
            );
        }
    });
}

#[test]
fn font_controls_actual_whole_picker_targets_geometry_semantics_and_compact_choices() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("font-whole-picker-roles");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    // Fake source_bytes() is intentionally not a valid recovery package.
    // This long geometry matrix must not depend on the wall-clock AutoSave timer.
    ws.prefs.lock().unwrap_or_else(|poison|poison.into_inner()).autosave=false;
    let source = dir.user_doc("font-controls.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual doc"));
    assert!(!doc.autosave_enabled());
    let font_index = ribbon_entries(RibbonTab::Home).iter().position(|entry| entry.label() == "Font").unwrap_or_else(|| panic!("actual Font group"));
    for lang in ["en", "vi"] {
        assert!(i18n::set_language(lang));
        for theme_name in ["white", "black"] {
            for scale in [1.0, 1.25] {
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), true);
                ctx.set_pixels_per_point(scale);
                let mut time = 0.0;
                for width in [640., 900., 1100., 1920.] {
                    let mut tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                    for _ in 0..8 {
                        let page = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual page"));
                        if page.range.contains(&font_index) { break; }
                        let (next, _) = dux1b_named_node(&tree, "More ribbon groups").unwrap_or_else(|| panic!("actual pager"));
                        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(next, Action::Click)]);
                        tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                    }
                    let page = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual page"));
                    let (size_id, _) = page.combos.iter().find_map(|id| {
                        tree.nodes.iter().find(|(node, v)| *node == id.accesskit_id() && v.role() == Role::ComboBox && v.label() == Some(i18n::t("Font size"))).map(|(_,node)| (*id,node))
                    }).unwrap_or_else(|| panic!("actual disabled font size"));
                    let size_node = tree.nodes.iter().find(|(id,_)| *id == size_id.accesskit_id()).unwrap_or_else(|| panic!("size node"));
                    assert!(size_node.1.is_disabled());
                    assert_eq!(size_node.1.value(), Some(font_size_accessible(doc.format.font_size).as_str()));
                    let size_hit=ctx.widget_rect_last_pass(size_id).unwrap_or_else(||panic!("actual size rect")).interact_rect;
                    assert!((size_hit.width()-44.).abs()<=1.);
                    if lang=="en"&&theme_name=="white"&&scale==1.0 {
                        let before=status_input_trace(&trace);
                        status_input_click(&ctx,doc,&menu,width,&mut time,size_hit.center());
                        assert!(!egui::ComboBox::is_open(&ctx,size_id),"actual disabled size has no fake choices");
                        assert_eq!(status_input_trace(&trace),before,"disabled size cannot edit canvas");
                    }
                    for (picker, field, values) in [
                        (FontProbePicker::Family, "Font", FONT_FAMILIES.to_vec()),
                        (FontProbePicker::Color, "Font color", TEXT_COLORS.iter().map(|(label,_)| *label).collect()),
                        (FontProbePicker::Highlight, "Highlight color", HIGHLIGHTS.iter().map(|(label,_)| *label).collect()),
                    ] {
                        tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        let page = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual page"));
                        let combo = page.combos.iter().copied().find(|id| tree.nodes.iter().any(|(node,v)|*node==id.accesskit_id() && v.role()==Role::ComboBox && v.label()==Some(i18n::t(field)))).unwrap_or_else(||panic!("actual {field} {lang}/{theme_name}/{scale}/{width}"));
                        let node = &tree.nodes.iter().find(|(id,_)|*id==combo.accesskit_id()).unwrap_or_else(||panic!("actual picker node")).1;
                        let current = picker.current(doc);
                        let name = |label| if matches!(picker,FontProbePicker::Family) { label } else { i18n::t(label) };
                        assert_eq!(node.value(),Some(name(current)));
                        assert!(!node.is_disabled());
                        let hit = ctx.widget_rect_last_pass(combo).unwrap_or_else(||panic!("actual whole target")).interact_rect;
                        if matches!(picker,FontProbePicker::Family) {assert!(hit.width()>=120.-0.05);} else {assert!((hit.width()-42.).abs()<=1.);}
                        assert!(hit.height()>=24.-0.05 && hit.left()>=0. && hit.right()<=width);
                        let before = status_input_trace(&trace);
                        // Click the glyph side (not arrow) on the actual pointer route.
                        if lang=="en" && theme_name=="white" && scale==1.0 {
                            status_input_click(&ctx,doc,&menu,width,&mut time,egui::pos2(hit.left()+9.,hit.center().y));
                        } else {
                            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![dux1a_at(combo.accesskit_id(),Action::Click)]);
                        }
                        tree = dux1b_settled_tree(&ctx,doc,&menu,width,&mut time);
                        assert!(egui::ComboBox::is_open(&ctx,combo));
                        assert_eq!(status_input_trace(&trace),before,"opening real glyph target does not dispatch or leak");
                        let mut rows=Vec::new();
                        for value in values.iter().copied() {
                            let (option,pos,popup)=wide_para_popup_node(&ctx,combo,&tree,name(value));
                            let option_node=&tree.nodes.iter().find(|(id,_)|*id==option).unwrap_or_else(||panic!("actual row")).1;
                            assert_eq!(option_node.is_selected(),Some(current==value));
                            let b=option_node.bounds().unwrap_or_else(||panic!("actual row bounds"));
                            let rect=egui::Rect::from_min_max(egui::pos2(b.x0 as f32,b.y0 as f32),egui::pos2(b.x1 as f32,b.y1 as f32));
                            assert!(popup.contains_rect(rect));
                            if matches!(picker,FontProbePicker::Family) { assert!(rect.height()>=28.-0.05&&rect.width()>=268.-0.05); }
                            else if value=="None" { assert!(rect.height()>=28.-0.05&&rect.width()>=148.-0.05); }
                            else { assert!((rect.size()-egui::Vec2::splat(28.)).length()<=0.05); }
                            rows.push((value,option,pos,rect));
                        }
                        assert_eq!(rows.len(),5);
                        if matches!(picker,FontProbePicker::Family) {
                            assert!(rows.windows(2).all(|pair|pair[0].3.bottom()<=pair[1].3.top()+0.05));
                        } else {
                            let cells:Vec<_>=rows.iter().filter(|row|row.0!="None").collect();
                            assert!(cells.windows(2).all(|pair|pair[0].3.right()<=pair[1].3.left()+0.05 && (pair[0].3.top()-pair[1].3.top()).abs()<0.05));
                            if let Some(clear)=rows.iter().find(|row|row.0=="None") {
                                assert!(cells.iter().all(|cell|cell.3.bottom()<=clear.3.top()));
                            }
                            // Wait for the real popup area fade to complete;
                            // exact palette RGB must be tested at full opacity.
                            for _ in 0..6 { let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![]); }
                            let output=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![]);
                            let palette=if matches!(picker,FontProbePicker::Color) {&TEXT_COLORS[..]} else {&HIGHLIGHTS[..]};
                            for cell in cells {
                                let (_,value)=palette.iter().find(|(label,_)|*label==cell.0).unwrap_or_else(||panic!("actual color"));
                                assert!(output.shapes.iter().any(|cs|matches!(&cs.shape,egui::Shape::Rect(r) if (r.rect.size()-egui::Vec2::splat(24.)).length()<0.1 && r.fill==theme::palette_color(*value) && cell.3.contains_rect(r.rect))), "{lang}/{theme_name}/{scale}/{width}: {} {:?}; matching ink {:?}", cell.0, cell.3, output.shapes.iter().filter_map(|cs|if let egui::Shape::Rect(r)=&cs.shape { (r.fill==theme::palette_color(*value)).then_some(r.rect) } else {None}).collect::<Vec<_>>());
                            }
                        }
                        if lang=="en" && theme_name=="white" && scale==1.0 {
                            let (value,_,pos,_)=rows.iter().copied().find(|row|row.0!=current).unwrap_or_else(||panic!("different actual choice"));
                            status_input_click(&ctx,doc,&menu,width,&mut time,pos);
                            assert_eq!(picker.current(doc),value);
                            let trace_rows=wide_para_trace_observe(&trace,before.len(),"real-glyph-owned-choice");
                            assert_eq!(wide_para_command_count(&trace_rows,picker.command()),1);
                            assert_eq!(trace_rows.len(),1);
                        } else {
                            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![status_input_key(egui::Key::Escape,true,egui::Modifiers::NONE)]);
                            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![status_input_key(egui::Key::Escape,false,egui::Modifiers::NONE)]);
                            assert_eq!(status_input_trace(&trace),before);
                        }
                        assert!(!egui::ComboBox::is_open(&ctx,combo));
                    }
                }
            }
        }
    }
    assert!(doc.dialog.is_none()&&!doc.recovery_draft_exists());
    assert!(!fs::read_to_string(&trace).unwrap_or_else(|e|panic!("{e}")).lines().any(|line|line.starts_with("save|")),"geometry fixture must not request persistence");
    let _=i18n::set_language("en");
    assert_eq!(fs::read(source).unwrap_or_else(|e|panic!("{e}")),source_bytes());
}

#[test]
fn font_palette_actual_every_rgb_and_clear_dispatch_exact_existing_commands() {
    use egui::accesskit::Action;
    let dir = TestDir::new("font-palette-payloads");
    let (config, trace) = status_input_trace_config(&dir);
    let args_trace = dir.path().join("palette-arguments.log");
    let bridge = dir.path().join("fake_bridge.py");
    let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
    let marker = "    message = json.loads(payload)\n";
    assert_eq!(script.matches(marker).count(), 1);
    let replacement = format!(
        "{marker}    if message.get('type') == 'command':\n        with open({:?}, 'a', encoding='utf-8') as args_trace:\n            print(message.get('command'), message.get('args'), sep='|', file=args_trace)\n",
        args_trace.to_string_lossy()
    );
    fs::write(&bridge, script.replace(marker, &replacement)).unwrap_or_else(|e| panic!("{e}"));
    let mut ws = Workspace::new(None, Some(config));
    ws.prefs.lock().unwrap_or_else(|e| e.into_inner()).autosave = false;
    let source = dir.user_doc("font-palette.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("synthetic doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let _ = wide_para_scroll_page(&ctx, doc, &menu, &mut time);
    let mut expected = Vec::new();
    for (picker, values, property) in [
        (FontProbePicker::Color, &TEXT_COLORS[..], "FontColor"),
        (FontProbePicker::Highlight, &HIGHLIGHTS[..], "CharBackColor"),
    ] {
        // Put the real clear after every RGB so -1 actually retires an active highlight.
        for (index, &(label, value)) in values.iter().filter(|(_, value)| *value >= 0).chain(values.iter().filter(|(_, value)| *value < 0)).enumerate() {
            let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
            let (combo, hit) = picker.combo(&ctx, doc, &tree);
            let before = status_input_trace(&trace);
            status_input_click(&ctx, doc, &menu, 1920., &mut time, hit.center());
            let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
            assert_eq!(status_input_trace(&trace), before, "opening gallery sends no native input");
            let current_receipt = ctx.data(|d| d.get_temp::<WideFontRoute>(wide_font_input_id(doc))).and_then(|route| route.surface).and_then(|surface| surface.pickers.into_iter().find(|receipt| receipt.identity.combo == combo)).unwrap_or_else(|| panic!("live palette receipt"));
            assert!(current_receipt.popup_scope.is_some());
            assert_eq!(current_receipt.popup_leaves.len(), values.len(), "only real supported leaves, without fake Automatic/More Colors");
            let (leaf, point, popup) = wide_para_popup_node(&ctx, combo, &tree, label);
            assert!(current_receipt.popup_leaves.iter().any(|id| id.accesskit_id() == leaf));
            assert!(popup.contains(point));
            if index % 2 == 0 {
                status_input_click(&ctx, doc, &menu, 1920., &mut time, point);
            } else {
                let _ = font_probe_delivery(&ctx, doc, &menu, &mut time, 1920., (leaf, Action::Click), vec![dux1a_at(leaf, Action::Click)]);
            }
            let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
            assert!(!egui::ComboBox::is_open(&ctx, combo));
            assert_eq!(picker.current(doc), label);
            let rows = wide_para_trace_observe(&trace, before.len(), "actual palette leaf");
            assert_eq!(rows.len(), 1, "no duplicate or raw input from the real palette leaf");
            assert_eq!(wide_para_command_count(&rows, picker.command()), 1);
            expected.push(format!("{}|{}", picker.command(), crate::document::long_args(property, value)));
        }
    }
    assert_eq!(doc.format.highlight, "None");
    let actual = fs::read_to_string(args_trace).unwrap_or_else(|e| panic!("{e}")).lines().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(actual, expected, "only the exact supported RGB values and existing -1 clear command may be sent");
    assert_eq!(expected.len(), 10);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}
