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
    target: egui::accesskit::NodeId,
    action: egui::accesskit::Action,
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
                        combo.accesskit_id(),
                        Action::Click,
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
                    let _ = font_probe_delivery(ctx, doc, menu, time, 1920., target, Action::Click, vec![dux1a_at(target, Action::Click)]);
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
                target,
                Action::Click,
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
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., id, Action::Click, vec![dux1a_at(id, Action::Click)]);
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
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., launcher, Action::Click, vec![dux1a_at(launcher, Action::Click)]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 1920., time);
        assert!(doc.font_dialog, "actual AT launcher opens Font dialog");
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
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., right, Action::Click, vec![dux1a_at(right, Action::Click)]);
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
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., plus, Action::Click, vec![dux1a_at(plus, Action::Click)]);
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
        let _ = font_probe_delivery(ctx, doc, menu, time, 640., option, Action::Click, vec![dux1a_at(option, Action::Click)]);
        let _ = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let route = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual compact route"));
        assert!(route.adaptive, "actual collapsed layout");
        let rows = font_probe_trace(trace, before, "Font-old-picker-AT-option-on-compact-transition");
        assert!(rows.is_empty());
        assert_eq!(doc.format.font_name, "Noto Sans");
        assert!(!egui::ComboBox::is_open(ctx, combo));
        println!("FONT_RESIZE compact choice={:?} old_open={}", doc.format.font_name, egui::ComboBox::is_open(ctx, combo));
        let out = dux1b_frame(ctx, doc, menu, 640., time, vec![]);
        let (w, h) = doc.rendered_extent_px();
        let size = egui::vec2(w as f32 * doc.zoom, h as f32 * doc.zoom);
        let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
        let visible = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == tokens.page && (r.rect.size() - size).length() < 0.05 => Some(r.rect.intersect(cs.clip_rect)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("actual compact visible canvas page"));
        assert!(visible.is_positive());
        let before = status_input_trace(trace).len();
        status_input_click(ctx, doc, menu, 640., time, visible.center());
        let compact = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let canvas = compact.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual compact canvas"));
        let _ = font_probe_trace(trace, before, "Font-resize-genuine-compact-canvas-click");
        assert_eq!(compact.focus, canvas.0, "actual compact canvas focus before stale wide reentry");
        println!("FONT_RESIZE prior_actual_canvas={:?} visible={visible:?}", canvas.0);
        let before = status_input_trace(trace).len();
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., bold, Action::Focus, vec![dux1a_at(bold, Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let _ = font_probe_trace(trace, before, "Font-old-Bold-AT-focus-first-wide-reentry");
        let actual_canvas =
            tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual reentered canvas"));
        println!("FONT_RESIZE wide_focus={:?} old_bold={bold:?} current_actual_canvas={:?}", tree.focus, actual_canvas.0);
        assert_eq!(tree.focus, actual_canvas.0, "stale same-ID Font AT Focus cannot steal genuine current canvas focus");
        let (current, _, _) = font_probe_node(&tree, "Bold");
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
                let _ = font_probe_delivery(ctx, doc, menu, time, 1920., italic, Action::Click, vec![dux1a_at(italic, Action::Click)]);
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
                let _ = font_probe_delivery(ctx, doc, menu, time, 1920., choice, Action::Click, vec![dux1a_at(choice, Action::Click)]);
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
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., target, Action::Click, vec![dux1a_at(target, Action::Click)]);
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
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., red, Action::Click, vec![dux1a_at(red, Action::Click)]);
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
        let _ = font_probe_delivery(ctx, doc, menu, time, 1920., italic, Action::Click, vec![dux1a_at(italic, Action::Click)]);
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
            let (w, h) = doc.rendered_extent_px();
            let size = egui::vec2(w as f32 * doc.zoom, h as f32 * doc.zoom);
            let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
            out.shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r) if r.fill == tokens.page && (r.rect.size() - size).length() < 0.05 => Some(r.rect.intersect(cs.clip_rect)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("actual visible canvas geometry"))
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
            receipts.iter().any(|(stale, press, prior, after)| *stale && *press && *prior == Some(old) && *after != Some(old)),
            "actual same-pass stale Focus is rejected while competing press is delivered"
        );
        let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![status_input_button(canvas, false)]);
        let clicked = ctx.interaction_snapshot(|snapshot| snapshot.clicked).unwrap_or_else(|| panic!("actual previously hit canvas release clicked"));
        let response = ctx.read_response(clicked).unwrap_or_else(|| panic!("actual clicked response"));
        assert!(response.clicked() && response.interact_rect.contains(canvas));
        let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
        let canvas_id = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas")).0;
        assert_eq!(tree.focus, canvas_id, "actual fresh competing canvas gesture can focus canvas");
        assert_eq!(clicked.accesskit_id(), canvas_id, "actual matching release clicked the real canvas, not another widget");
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
    let (w, h) = doc.rendered_extent_px();
    let size = egui::vec2(w as f32 * doc.zoom, h as f32 * doc.zoom);
    let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
    let (page, clip) = out
        .shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == tokens.page && (r.rect.size() - size).length() < 0.05 => Some((r.rect, cs.clip_rect)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("actual scrolled page"));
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
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., italic, Action::Click, vec![dux1a_at(italic, Action::Click)]);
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
            assert_eq!(bold, old_bold, "existing same wide ID");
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
                    events: vec![dux1a_at(bold, Action::Focus), dux1a_at(target, Action::Click), status_input_button(pos, false)],
                    ..Default::default()
                },
                |ui| {
                    let actual = ui.input(|i| i.events.clone());
                    let stale =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==bold&&r.action==Action::Focus));
                    let live =
                        actual.iter().any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==Action::Click));
                    let up =
                        actual.iter().any(|e| matches!(e, egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. }));
                    let _ = show_document(doc, ui, menu);
                    observations.push((stale, live, up, ctx.memory(|m| m.focused())));
                },
            );
            out.textures_delta.clear();
            assert!(
                observations.iter().any(|(stale, live, up, _)| *stale && *live && *up),
                "actual stale Focus/current other AT/matching up same pass"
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
            assert_ne!(tree.focus, bold, "delivered stale Font Focus rejected");
            assert!(
                observations.iter().any(|(stale, live, up, focus)| *stale && *live && *up && focus.is_none_or(|id| id.accesskit_id() != canvas)),
                "competing current AT action must not synthesize historical Canvas restore"
            );
            println!("FONT_COMPETING_CURRENT_AT paragraph={paragraph} observations={observations:?} actual_focus={:?}", tree.focus);
            let (italic, _, _) = font_probe_node(&tree, "Italic");
            let before = status_input_trace(trace).len();
            let _ = font_probe_delivery(ctx, doc, menu, time, 1920., italic, Action::Click, vec![dux1a_at(italic, Action::Click)]);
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
