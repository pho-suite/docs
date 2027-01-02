fn qat_quick_actual_surface(ctx: &egui::Context, document: &DocumentWindow) -> QatQuickSurface {
    let surface = ctx
        .data(|d| d.get_temp::<QatQuickRoute>(qat_quick_id(document)))
        .and_then(|route| route.live)
        .unwrap_or_else(|| panic!("actual current QAT trigger surface"));
    for leaf in surface.leaves() {
        let widget = ctx.widget_rect_last_pass(leaf.id).unwrap_or_else(|| panic!("actual last-pass QAT layer/clip"));
        assert_eq!(widget.layer_id, leaf.layer);
        assert_eq!(widget.interact_rect, leaf.rect);
        assert_eq!(widget.enabled, leaf.enabled);
        assert!(widget.visible);
    }
    surface
}

fn qat_quick_actual_leaf(
    tree: &egui::accesskit::TreeUpdate,
    leaf: QatQuickLeaf,
    label: &'static str,
    role: egui::accesskit::Role,
) -> (egui::accesskit::NodeId, egui::Rect, bool, Option<egui::accesskit::Toggled>) {
    let matches = tree
        .nodes
        .iter()
        .filter(|(id, node)| *id == leaf.id.accesskit_id() && node.role() == role && node.label() == Some(i18n::t(label)))
        .collect::<Vec<_>>();
    assert_eq!(matches.len(), 1, "one actual scoped current QAT {label}");
    let (id, node) = matches[0];
    let b = node.bounds().unwrap_or_else(|| panic!("actual QAT bounds"));
    let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
    assert!(leaf.rect.intersects(rect) && node.is_disabled() != leaf.enabled);
    (*id, rect, node.is_disabled(), node.toggled())
}

fn qat_quick_actual_row(
    ctx: &egui::Context,
    doc: &DocumentWindow,
    tree: &egui::accesskit::TreeUpdate,
    command: CommandId,
) -> (egui::accesskit::NodeId, egui::Rect, bool, Option<egui::accesskit::Toggled>) {
    let surface = qat_quick_actual_surface(ctx, doc);
    assert!(surface.popup.is_some());
    let leaf = surface
        .rows
        .iter()
        .find(|row| matches!(row.choice, Some(QatQuickChoice::Toggle(actual, _)) if actual==command))
        .copied()
        .unwrap_or_else(|| panic!("real membership row {command:?}"));
    qat_quick_actual_leaf(tree, leaf, command_spec(command).label, egui::accesskit::Role::CheckBox)
}

fn qat_quick_actual_trigger(ctx: &egui::Context, doc: &DocumentWindow, tree: &egui::accesskit::TreeUpdate) -> (egui::accesskit::NodeId, egui::Rect) {
    let leaf = qat_quick_actual_surface(ctx, doc).trigger;
    let actual = qat_quick_actual_leaf(tree, leaf, "Customize Quick Access Toolbar", egui::accesskit::Role::Button);
    assert!(!actual.2 && (actual.1.width() - 28.).abs() < 0.2 && (actual.1.height() - 30.).abs() < 0.2);
    (actual.0, actual.1)
}

#[test]
fn qat_quick_actual_membership_geometry_keyboard_and_persistence() {
    use egui::accesskit::{Action, Role, Toggled};
    for (width, lang, chrome, scale) in [(1920., "en", "white", 1.), (1100., "vi", "black", 1.25)] {
        let dir = TestDir::new("qat-quick-live");
        let (config, trace) = status_input_trace_config(&dir);
        let state_root = config.state_root.clone();
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("qat.odt", source_bytes());
        let window = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(window).unwrap_or_else(|| panic!("doc"));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some(chrome), false);
        assert!(i18n::set_language(lang));
        let dims = egui::vec2(width, 800.);
        let mut time = 0.;
        let frame = |doc: &mut DocumentWindow, time: &mut f64, events| status_geometry_frame(&ctx, doc, &menu, dims, scale, time, events);
        let settle = |doc: &mut DocumentWindow, time: &mut f64| {
            for _ in 0..3 {
                let _ = frame(doc, time, vec![]);
            }
            dux1a_tree(frame(doc, time, vec![]))
        };
        let click = |doc: &mut DocumentWindow, time: &mut f64, pos| {
            let _ = frame(doc, time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
            let _ = frame(doc, time, vec![status_input_button(pos, false)]);
        };
        let before = status_input_trace(&trace);
        let defaults = doc.qat_commands();
        let tree = settle(doc, &mut time);
        let (_, trigger) = qat_quick_actual_trigger(&ctx, doc, &tree);
        click(doc, &mut time, trigger.center());
        let _ = settle(doc, &mut time);
        let output = frame(doc, &mut time, vec![egui::Event::PointerMoved(egui::pos2(1., 1.))]);
        let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual popup access tree"));
        assert!(qat_quick_menu_open(doc, &ctx));
        let surface = qat_quick_actual_surface(&ctx, doc);
        let popup = surface.popup.unwrap_or_else(|| panic!("actual popup"));
        assert!(popup.width() >= 204. && popup.left() >= 0. && popup.right() <= width && popup.bottom() <= dims.y);
        fn complete_paint(shape: &egui::Shape, clip: egui::Rect, hit: egui::Rect, label: &str) -> usize {
            match shape {
                egui::Shape::Text(text) if text.galley.text().trim() == label => usize::from(
                    hit.expand(0.5).contains_rect(text.visual_bounding_rect()) && clip.expand(0.5).contains_rect(text.visual_bounding_rect()),
                ),
                egui::Shape::Vec(children) => children.iter().map(|shape| complete_paint(shape, clip, hit, label)).sum(),
                _ => 0,
            }
        }
        let paint =
            |hit: egui::Rect, label: &str| output.shapes.iter().map(|shape| complete_paint(&shape.shape, shape.clip_rect, hit, label)).sum::<usize>();
        let mut previous = None::<egui::Rect>;
        for command in QAT_QUICK_COMMANDS {
            let (_, rect, disabled, toggled) = qat_quick_actual_row(&ctx, doc, tree, command);
            assert_eq!(paint(rect, i18n::t(command_spec(command).label)), 1, "actual unclipped membership label");
            assert_eq!(toggled, Some(if defaults.contains(&command) { Toggled::True } else { Toggled::False }));
            assert!(!disabled && (rect.height() - 28.).abs() < 0.2 && popup.expand(1.).contains_rect(rect));
            if let Some(previous) = previous {
                assert!((rect.top() - previous.bottom()).abs() < 0.2);
            }
            previous = Some(rect);
        }
        let more_leaf = surface.rows.iter().find(|leaf| leaf.choice == Some(QatQuickChoice::More)).unwrap_or_else(|| panic!("actual More"));
        assert_eq!(paint(more_leaf.rect, i18n::t("More Commands...")), 1);
        assert_eq!(paint(popup, i18n::t("Customize Quick Access Toolbar")), 1);
        let print = qat_quick_actual_row(&ctx, doc, tree, CommandId::PrintPreview);
        click(doc, &mut time, print.1.center());
        let tree = settle(doc, &mut time);
        let mut added = defaults.clone();
        added.push(CommandId::PrintPreview);
        assert_eq!(doc.qat_commands(), added);
        assert_eq!(state::load_preferences(&state_root).qat, added);
        assert!(!qat_quick_menu_open(doc, &ctx));
        let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let _ = frame(doc, &mut time, vec![dux1a_at(trigger, Action::Click)]);
        let tree = settle(doc, &mut time);
        let first = qat_quick_actual_row(&ctx, doc, &tree, CommandId::NewBlank);
        assert_eq!(tree.focus, first.0, "actual keyboard/AT open focuses first enabled row");
        let _ = frame(
            doc,
            &mut time,
            vec![
                status_input_key(egui::Key::ArrowDown, true, egui::Modifiers::NONE),
                status_input_key(egui::Key::ArrowDown, false, egui::Modifiers::NONE),
            ],
        );
        let tree = settle(doc, &mut time);
        assert_eq!(tree.focus, qat_quick_actual_row(&ctx, doc, &tree, CommandId::Save).0);
        let print = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview);
        assert_eq!(print.3, Some(Toggled::True));
        let _ = frame(doc, &mut time, vec![dux1a_at(print.0, Action::Focus)]);
        let tree = settle(doc, &mut time);
        assert_eq!(tree.focus, print.0);
        let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)]);
        assert_eq!(doc.qat_commands(), defaults);
        let _ = frame(doc, &mut time, vec![egui::Event::Text(" ".into()), status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        let tree = settle(doc, &mut time);
        assert_eq!(state::load_preferences(&state_root).qat, defaults);
        assert!(!qat_quick_menu_open(doc, &ctx));
        let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let _ = frame(doc, &mut time, vec![dux1a_at(trigger, Action::Click)]);
        let tree = settle(doc, &mut time);
        let surface = qat_quick_actual_surface(&ctx, doc);
        let more = surface.rows.iter().find(|row| row.choice == Some(QatQuickChoice::More)).copied().unwrap_or_else(|| panic!("More row"));
        let more = qat_quick_actual_leaf(&tree, more, "More Commands...", Role::Button);
        let _ = frame(doc, &mut time, vec![dux1a_at(more.0, Action::Click)]);
        let _ = settle(doc, &mut time);
        assert!(doc.options_dialog && doc.options_page == OptionsPage::Keyboard);
        assert!(doc.options_draft.as_ref().is_some_and(|draft| draft.qat == defaults));
        doc.cancel_options_dialog();
        let _ = settle(doc, &mut time);
        let compact = status_geometry_frame(&ctx, doc, &menu, egui::vec2(640., 800.), scale, &mut time, vec![]);
        let tree = dux1a_tree(compact);
        if let Some((_, rect)) = dux1b_named_node(&tree, "Customize Quick Access Toolbar") {
            assert!(rect.left() >= 0. && rect.right() <= 640.);
        } else {
            assert!(dux1b_named_node(&tree, "File").is_some());
        }
        assert_eq!(status_input_trace(&trace), before, "membership/More never issues an editor command or raw input");
        assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
    }
    assert!(i18n::set_language("en"));
}

#[test]
fn qat_quick_actual_capacity_stale_revalidation_and_failed_persistence() {
    use egui::accesskit::{Action, Toggled};
    let dir = TestDir::new("qat-quick-capacity");
    let (config, trace) = status_input_trace_config(&dir);
    let state_root = config.state_root.clone();
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("qat.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    assert!(i18n::set_language("en"));
    let mut time = 0.;
    let width = 3200.;
    let before = status_input_trace(&trace);
    let mut full = UiPreferences::default();
    for spec in crate::commands::COMMAND_SPECS {
        if !matches!(spec.id, CommandId::NewBlank | CommandId::PrintPreview) {
            let _ = full.add_qat(spec.id);
        }
    }
    assert_eq!(full.qat.len(), state::MAX_QAT);
    state::save_preferences(&state_root, &full).unwrap_or_else(|e| panic!("{e}"));
    *doc.prefs.lock().unwrap_or_else(|e| e.into_inner()) = full.clone();
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(trigger, Action::Click)]);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    for command in [CommandId::NewBlank, CommandId::PrintPreview] {
        let row = qat_quick_actual_row(&ctx, doc, &tree, command);
        assert!(row.2 && row.3 == Some(Toggled::False));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(row.0, Action::Click)]);
        assert_eq!(doc.qat_commands(), full.qat);
    }
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let save = qat_quick_actual_row(&ctx, doc, &tree, CommandId::Save);
    assert!(!save.2 && save.3 == Some(Toggled::True));
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(save.0, Action::Click)]);
    let mut expected = full.clone();
    assert!(expected.remove_qat(CommandId::Save));
    assert_eq!(doc.qat_commands(), expected.qat);
    assert_eq!(state::load_preferences(&state_root).qat, expected.qat);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(trigger, Action::Click)]);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let stale = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview);
    assert!(!stale.2 && stale.3 == Some(Toggled::False));
    // Simulate a shared committed preference update after this actual menu
    // painted (not a native second-window test). The old unchecked receipt
    // cannot remove the newly committed row.
    assert!(expected.add_qat(CommandId::PrintPreview));
    state::save_preferences(&state_root, &expected).unwrap_or_else(|e| panic!("{e}"));
    *doc.prefs.lock().unwrap_or_else(|e| e.into_inner()) = expected.clone();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(stale.0, Action::Click)]);
    assert_eq!(doc.qat_commands(), expected.qat);
    assert_eq!(state::load_preferences(&state_root).qat, expected.qat);
    // A fresh actual checked choice must preserve shared/disk preferences if
    // the existing private persistence authority refuses the write.
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    if !qat_quick_menu_open(doc, &ctx) {
        let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(trigger, Action::Click)]);
    }
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let current = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview);
    assert_eq!(current.3, Some(Toggled::True));
    let root = doc.file_root.take();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(current.0, Action::Click)]);
    doc.file_root = root;
    assert_eq!(doc.qat_commands(), expected.qat);
    assert_eq!(state::load_preferences(&state_root).qat, expected.qat);
    assert!(doc.status.as_ref().is_some_and(|status| status.contains("private state directory")));
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn qat_quick_actual_escape_discard_competing_at_retired_epoch_and_canvas_release() {
    use egui::accesskit::Action;
    let dir = TestDir::new("qat-quick-ownership");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("qat.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    assert!(i18n::set_language("en"));
    let width = 1920.;
    let mut time = 0.;
    let defaults = doc.qat_commands();
    let before = status_input_trace(&trace);
    doc.open_find(false);
    for reverse in [false, true] {
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(trigger, Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let print = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview).0;
        let escape = status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE);
        let at = dux1a_at(print, Action::Click);
        let mut events = vec![escape.clone(), at.clone()];
        if reverse {
            events.reverse();
        }
        time += 0.045;
        let mut actual_escape = false;
        let mut actual_at = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                actual_escape |= ui.input(|i| i.events.contains(&escape))
                    || FocusEscapeBatch::actual(doc, &ctx).is_some_and(|batch| batch.edges.iter().any(|edge| edge.fresh && edge.plain));
                actual_at |= ui.input(|i| i.events.contains(&at));
                if reverse && ctx.current_pass_index() == 0 {
                    ctx.request_discard("actual QAT dismissal across discard");
                }
                let _ = show_document(doc, ui, &menu);
            },
        );
        if reverse {
            assert!(out.platform_output.num_completed_passes >= 2);
        }
        out.textures_delta.clear();
        assert!(actual_escape && actual_at);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!qat_quick_menu_open(doc, &ctx) && doc.find_open);
        assert_eq!(doc.qat_commands(), defaults);
        assert_eq!(status_input_trace(&trace), before, "Escape/AT dismissal wins and matching release must not reach editor");
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(trigger, Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let current = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview).0;
        assert_ne!(current, print, "fresh actual menu epoch");
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(print, Action::Click)]);
        assert_eq!(doc.qat_commands(), defaults, "retired actual menu receipt cannot modify membership");
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let current = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview).0;
        let save = dux1b_named_node(&tree, "Save").unwrap_or_else(|| panic!("real background Save command")).0;
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(current, Action::Click), dux1a_at(save, Action::Click)]);
        assert_eq!(doc.qat_commands(), defaults);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let current = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview).0;
        let bold = dux1b_named_node(&tree, "Bold").unwrap_or_else(|| panic!("actual background Bold")).0;
        let initial_bold = doc.format.bold;
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(current, Action::Click), dux1a_at(bold, Action::Click)]);
        assert_eq!(doc.qat_commands(), defaults);
        assert_eq!(doc.format.bold, initial_bold);
        assert_eq!(status_input_trace(&trace), before, "competing AT cannot run either menu or background command");
        // Actual click-away on visible canvas closes the popup and owns its
        // paired release. A subsequent independent click reaches the editor.
        let canvas = ctx
            .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
            .unwrap_or_else(|| panic!("actual document canvas"));
        status_input_click(&ctx, doc, &menu, width, &mut time, canvas.visible.center());
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!qat_quick_menu_open(doc, &ctx));
        assert_eq!(status_input_trace(&trace), before);
    }
    doc.close_find();
    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    let point = canvas.visible.center();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(point), status_input_button(point, true)]);
    assert!(doc.canvas_primary_active());
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(trigger, Action::Click)]);
    assert!(!qat_quick_menu_open(doc, &ctx) && doc.canvas_primary_active());
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_button(point, false)]);
    assert!(!doc.canvas_primary_active());
    let after = status_input_trace(&trace);
    assert_eq!(after[before.len()..].iter().filter(|row| row.starts_with("mouse|button_down|")).count(), 1);
    assert_eq!(after[before.len()..].iter().filter(|row| row.starts_with("mouse|button_up|")).count(), 1);
    assert_eq!(doc.qat_commands(), defaults);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn qat_quick_actual_pre_craft_clipboard_conflict_and_retired_resize() {
    use egui::accesskit::Action;
    let dir = TestDir::new("qat-quick-pre-conflict");
    let (config, trace) = status_input_trace_config(&dir);
    let state_root = config.state_root.clone();
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("qat.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pho-docs-test-root-paste-observe"), true));
    assert!(i18n::set_language("en"));
    let width = 1920.;
    let mut time = 0.;
    let before = status_input_trace(&trace);
    let defaults = doc.qat_commands();
    // The installed Craft runtime treats a prior foreign popup or its raw egui
    // focus as a clipboard recipient. Before the popup exists, with no foreign
    // focus, it takes these events as app chords. Exercise BOTH actual routes.
    for reverse in [false, true] {
        for conflict in [egui::Event::Paste("synthetic stripped clipboard".into()), egui::Event::Cut] {
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(!qat_quick_menu_open(doc, &ctx));
            assert!(ctx.memory(|m| m.focused()).is_none(), "fresh closed popup has no foreign focus");
            let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
            let at = dux1a_at(trigger, Action::Click);
            let mut events = vec![at.clone(), conflict.clone()];
            if reverse { events.reverse(); }
            time += 0.045;
            let mut pre = false;
            let mut raw = false;
            let mut actual_at = false;
            let mut out = ctx.run_ui(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.))),
                time: Some(time), events, ..Default::default()
            }, |ui| {
                pre |= ActivationBatch::actual(doc, &ctx).is_some_and(|batch| batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::ClipboardConflict)));
                raw |= ui.input(|input| input.events.contains(&conflict));
                actual_at |= ui.input(|input| input.events.contains(&at));
                let _ = show_document(doc, ui, &menu);
            });
            out.textures_delta.clear();
            assert!(pre && actual_at && !raw, "actual initial nonforeign trigger pre-only clipboard conflict: pre={pre} raw={raw} at={actual_at}");
            assert!(!qat_quick_menu_open(doc, &ctx), "stripped companion cannot open initial QAT popup");
            assert_eq!(doc.qat_commands(), defaults);
            assert_eq!(state::load_preferences(&state_root).qat, defaults);
            assert_eq!(status_input_trace(&trace), before, "stripped companion cannot replay into editor");
            assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
        }
    }
    let open = |doc: &mut DocumentWindow, time: &mut f64| {
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, time);
        if !qat_quick_menu_open(doc, &ctx) {
            let (trigger, _) = qat_quick_actual_trigger(&ctx, doc, &tree);
            let _ = dux1b_frame(&ctx, doc, &menu, width, time, vec![dux1a_at(trigger, Action::Click)]);
        }
        dux1b_settled_tree(&ctx, doc, &menu, width, time)
    };
    for reverse in [false, true] {
        for conflict in [egui::Event::Paste("synthetic blocked clipboard".into()), egui::Event::Cut, egui::Event::Text("synthetic conflict".into())] {
            let tree = open(doc, &mut time);
            let row = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(row.0, Action::Focus)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(tree.focus, row.0);
            let at = dux1a_at(row.0, Action::Click);
            let mut events = vec![at.clone(), conflict.clone()];
            if reverse {
                events.reverse();
            }
            time += 0.045;
            let mut pre = false;
            let mut raw = false;
            let mut actual_at = false;
            let clipboard = matches!(conflict, egui::Event::Paste(_) | egui::Event::Cut);
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    pre |= ActivationBatch::actual(doc, &ctx).is_some_and(|batch| {
                        batch.edges.iter().any(|edge| {
                            if clipboard { matches!(edge, ActivationEdge::ClipboardConflict) } else { matches!(edge, ActivationEdge::Boundary) }
                        })
                    });
                    raw |= ui.input(|input| input.events.contains(&conflict));
                    actual_at |= ui.input(|input| input.events.contains(&at));
                    let _ = show_document(doc, ui, &menu);
                },
            );
            out.textures_delta.clear();
            assert!(pre && actual_at, "actual pre-Craft conflict and actual local AT receipt");
            if clipboard {
                assert!(raw, "actual live foreign egui QAT popup retains native clipboard before Docs local ownership");
            }
            assert_eq!(doc.qat_commands(), defaults);
            assert_eq!(state::load_preferences(&state_root).qat, defaults);
            assert_eq!(status_input_trace(&trace), before, "live popup never replays payload or dispatches a native command");
            assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
        }
    }
    let tree = open(doc, &mut time);
    let row = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview);
    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(row.0, Action::Click)]);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
    assert!(dux1b_named_node(&tree, "Customize Quick Access Toolbar").is_none());
    assert!(!qat_quick_menu_open(doc, &ctx) && dux1b_named_node(&tree, "File").is_some());
    assert_eq!(doc.qat_commands(), defaults);
    assert_eq!(state::load_preferences(&state_root).qat, defaults);
    assert_eq!(status_input_trace(&trace), before, "retired resized popup cannot adopt stale AT");
    let tree = open(doc, &mut time);
    let current = qat_quick_actual_row(&ctx, doc, &tree, CommandId::PrintPreview);
    assert_ne!(current.0, row.0, "fresh epoch after resize");
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(current.0, Action::Click)]);
    let mut expected = defaults;
    expected.push(CommandId::PrintPreview);
    assert_eq!(doc.qat_commands(), expected);
    assert_eq!(state::load_preferences(&state_root).qat, expected);
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
    let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
    let canvas = ctx
        .data(|d| d.get_temp::<RootPasteTestCanvas>(root_paste_test_canvas_key(egui::ViewportId::ROOT)))
        .unwrap_or_else(|| panic!("actual canvas"));
    status_input_click(&ctx, doc, &menu, width, &mut time, canvas.visible.center());
    let n = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Text("x".into())]);
    assert_eq!(
        &status_input_trace(&trace)[n..],
        ["ext_text_input|input||||x||", "ext_text_input|end||||||"],
        "fresh genuine canvas text authority unaffected"
    );
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
}

#[test]
fn qat_quick_actual_spare_title_budget_long_document() {
    let dir = TestDir::new("qat-quick-long-title");
    let mut ws = Workspace::new(None, Some(dir.config()));
    let name = format!("{}.odt", "Long title with meaningful visible document name ".repeat(3));
    let source = dir.user_doc(&name, source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    let mut time = 0.;
    assert!(i18n::set_language("en"));
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
    assert!(dux1b_named_node(&tree, "Customize Quick Access Toolbar").is_none(), "do not displace actual long title for quick menu");
    assert!(dux1b_named_node(&tree, "Search").is_some() && dux1b_named_node(&tree, "File").is_some());
    assert!(tree.nodes.iter().any(|(_, node)| node.role() == egui::accesskit::Role::Label
        && node.value().is_some_and(|value| value.starts_with("Long title"))
        && node.bounds().is_some()));
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn qat_quick_actual_deferred_primary_trigger_membership_and_more() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("qat-quick-deferred-primary");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("qat-burst.odt", source_bytes());
    let window = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(window).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    assert!(i18n::set_language("en"));
    let width = 1920.;
    let mut time = 0.;
    let original = doc.qat_commands();
    let before = status_input_trace(&trace);
    let settle = |doc: &mut DocumentWindow, time: &mut f64| dux1b_settled_tree(&ctx, doc, &menu, width, time);
    let run = |doc: &mut DocumentWindow, time: &mut f64, events| dux1b_frame(&ctx, doc, &menu, width, time, events);
    let burst = |doc: &mut DocumentWindow, time: &mut f64, rect: egui::Rect, hover: bool, before_more: Vec<CommandId>| {
        let point = rect.center();
        if hover {
            let _ = run(doc, time, vec![egui::Event::PointerMoved(point)]);
        }
        let _ = run(doc, time, vec![egui::Event::PointerMoved(point), status_input_button(point, true), status_input_button(point, false)]);
        assert_eq!(doc.qat_commands(), before_more, "Craft holds actual Up until the next frame");
        let receipt = ctx.data(|data| data.get_temp::<ScopedPrimaryRelease>(ScopedPrimaryRelease::id(qat_quick_id(doc))));
        assert!(receipt.is_some_and(|receipt| receipt.up == point && receipt.interact_rect.contains(point)), "actual owned held leaf receipt");
        let _ = run(doc, time, vec![]);
        let _ = settle(doc, time);
        assert!(ctx.data(|data| data.get_temp::<ScopedPrimaryRelease>(ScopedPrimaryRelease::id(qat_quick_id(doc)))).is_none());
    };
    for hover in [false, true] {
        let tree = settle(doc, &mut time);
        let (_, trigger) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let current = doc.qat_commands();
        burst(doc, &mut time, trigger, hover, current.clone());
        assert!(qat_quick_menu_open(doc, &ctx), "actual QAT burst trigger");
        let tree = settle(doc, &mut time);
        let (_, row, disabled, _) = qat_quick_actual_row(&ctx, doc, &tree, CommandId::NewBlank);
        assert!(!disabled);
        let contained = current.contains(&CommandId::NewBlank);
        burst(doc, &mut time, row, hover, current);
        assert!(!qat_quick_menu_open(doc, &ctx));
        assert_ne!(doc.qat_commands().contains(&CommandId::NewBlank), contained, "exact actual row changes membership once");
    }
    assert_eq!(doc.qat_commands(), original);
    // Copy in the original held tail, and unsupported AT in the release
    // frame, both veto even if Craft removes the competing raw event.
    for conflict in [1, 2] {
        let tree = settle(doc, &mut time);
        let (trigger, rect) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let point = rect.center();
        let mut events = vec![egui::Event::PointerMoved(point), status_input_button(point, true), status_input_button(point, false)];
        if conflict == 1 {
            events.push(egui::Event::Copy);
        }
        let _ = run(doc, &mut time, events);
        let receipt = ctx.data(|data| data.get_temp::<ScopedPrimaryRelease>(ScopedPrimaryRelease::id(qat_quick_id(doc))));
        assert_eq!(receipt.is_some(), conflict == 2);
        let next = if conflict == 2 { vec![dux1a_at(trigger, Action::ScrollIntoView)] } else { vec![] };
        let _ = run(doc, &mut time, next);
        let _ = settle(doc, &mut time);
        assert!(!qat_quick_menu_open(doc, &ctx));
        assert_eq!(doc.qat_commands(), original);
    }
    let tree = settle(doc, &mut time);
    let (_, trigger) = qat_quick_actual_trigger(&ctx, doc, &tree);
    burst(doc, &mut time, trigger, false, original.clone());
    let tree = settle(doc, &mut time);
    let surface = qat_quick_actual_surface(&ctx, doc);
    let more = surface.rows.iter().find(|leaf| leaf.choice == Some(QatQuickChoice::More)).copied().unwrap_or_else(|| panic!("actual More Commands"));
    let (_, rect, disabled, _) = qat_quick_actual_leaf(&tree, more, "More Commands...", Role::Button);
    assert!(!disabled);
    burst(doc, &mut time, rect, false, original.clone());
    assert!(doc.options_dialog && doc.options_page == OptionsPage::Keyboard);
    assert_eq!(doc.qat_commands(), original);
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
}

#[test]
fn qat_quick_deferred_primary_discard_reconfirms_only_same_visible_leaf() {
    let dir = TestDir::new("qat-quick-deferred-discard");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("qat-discard.odt", source_bytes());
    let window = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(window).unwrap_or_else(|| panic!("doc"));
    let ctx = dux1a_context();
    ctx.options_mut(|options| options.max_passes = std::num::NonZeroUsize::new(2).unwrap());
    assert!(i18n::set_language("en"));
    let width = 1920.;
    let mut time = 0.;
    let before = status_input_trace(&trace);
    for retire in [false, true] {
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let (_, rect) = qat_quick_actual_trigger(&ctx, doc, &tree);
        let point = rect.center();
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(point)]);
        let owner = qat_quick_id(doc);
        let mut first = None;
        let mut passes = 0;
        time += 0.045;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1032.))),
                time: Some(time),
                events: vec![status_input_button(point, true), status_input_button(point, false)],
                ..Default::default()
            },
            |ui| {
                passes += 1;
                if passes == 2 && retire {
                    doc.backstage = Some(BackstagePage::Home);
                }
                let _ = show_document(doc, ui, &menu);
                let receipt = ctx.data(|data| data.get_temp::<ScopedPrimaryRelease>(ScopedPrimaryRelease::id(owner)));
                if passes == 1 {
                    first = receipt;
                    ctx.request_discard("real QAT held pointer discard");
                } else if retire {
                    assert!(receipt.is_none(), "hidden QAT owner retired exact gesture authority");
                } else {
                    assert!(receipt.is_some_and(|r| first.is_some_and(|old: ScopedPrimaryRelease| r.pass == old.pass + 1
                        && r.leaf == old.leaf
                        && r.interact_rect == old.interact_rect)));
                }
            },
        );
        out.textures_delta.clear();
        assert_eq!(passes, 2);
        assert!(first.is_some());
        doc.backstage = None;
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(qat_quick_menu_open(doc, &ctx), !retire, "only exact continuously visible owner can accept delayed release");
        if !retire {
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        }
        assert!(!qat_quick_menu_open(doc, &ctx));
    }
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
}
