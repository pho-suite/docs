// Regression proof for the existing all-fit Home Paragraph surface.
// Uses real UI entry points and the unchanged synthetic fake bridge; no user files.
fn wide_para_snapshot(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
) -> (egui::accesskit::TreeUpdate, egui::Rect, egui::Rect) {
    for _ in 0..3 {
        let _ = dux1b_frame(ctx, doc, menu, 1920.0, time, vec![]);
    }
    let out = dux1b_frame(ctx, doc, menu, 1920.0, time, vec![]);
    let (page, clip) = status_actual_atlas_shape(&out, doc);
    let ribbon = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual wide ribbon state"));
    assert_eq!(doc.active_tab, RibbonTab::Home);
    assert!(ribbon.visible && !ribbon.adaptive && ribbon.range == (0..ribbon_entries(RibbonTab::Home).len()), "actual *all-fit* wide route");
    assert!(page.intersect(clip).is_positive(), "actual visible page");
    (dux1a_tree(out), page, clip)
}

fn wide_para_combo(ctx: &egui::Context, doc: &DocumentWindow, tree: &egui::accesskit::TreeUpdate) -> (egui::Id, egui::Rect) {
    let ribbon = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual ribbon"));
    let ids = ribbon
        .combos
        .iter()
        .filter_map(|id| {
            let node = tree.nodes.iter().find(|(nid, _)| *nid == id.accesskit_id())?.1.clone();
            let b = node.bounds()?;
            (node.role() == egui::accesskit::Role::ComboBox
                && node.value() == Some(doc.format.line_spacing.label())
                && !node.is_disabled()
                && node.supports_action(egui::accesskit::Action::Click))
            .then(|| (*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
        })
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1, "actual existing LineSpacing ComboBox ID");
    let surface = ctx
        .data(|d| d.get_temp::<WideParagraphRoute>(wide_paragraph_input_id(doc)))
        .and_then(|route| route.surface)
        .unwrap_or_else(|| panic!("actual Paragraph receipt"));
    assert_eq!(surface.combo, ids[0].0);
    assert!(surface.rect.contains_rect(ids[0].1));
    let group = ctx.widget_rect_last_pass(surface.scope).unwrap_or_else(|| panic!("actual group scope"));
    assert!(group.rect.contains_rect(surface.rect) && surface.rect.is_positive(), "actual Paragraph group scope/receipt");
    ids[0]
}

fn wide_para_popup_node(
    ctx: &egui::Context,
    combo: egui::Id,
    tree: &egui::accesskit::TreeUpdate,
    label: &str,
) -> (egui::accesskit::NodeId, egui::Pos2, egui::Rect) {
    assert!(egui::ComboBox::is_open(ctx, combo), "actual LineSpacing popup open");
    let popup = ctx.memory(|m| m.area_rect(combo.with("popup"))).unwrap_or_else(|| panic!("actual popup rect"));
    let candidates = tree
        .nodes
        .iter()
        .filter_map(|(id, n)| {
            let b = n.bounds()?;
            let pos = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
            ((n.label() == Some(label) || n.value() == Some(label))
                && !n.is_disabled()
                && n.supports_action(egui::accesskit::Action::Click)
                && popup.contains(pos))
            .then_some((*id, pos, popup))
        })
        .collect::<Vec<_>>();
    assert_eq!(candidates.len(), 1, "actual enabled option {label}, popup {popup:?}");
    candidates[0]
}

fn wide_para_trace_observe(path: &Path, before: usize, stage: &str) -> Vec<String> {
    let all = status_input_trace(path);
    assert!(all.len() >= before);
    let rows = all[before..].to_vec();
    let key = rows.iter().filter(|s| s.starts_with("key|")).count();
    let text = rows.iter().filter(|s| s.starts_with("ext_text_input|")).count();
    let mouse = rows.iter().filter(|s| s.starts_with("mouse|")).count();
    let command = rows.iter().filter(|s| s.starts_with("command|")).count();
    println!("WIDE_PARAGRAPH_TRACE stage={stage} key={key} text={text} mouse={mouse} command={command} rows={rows:?}");
    rows
}

fn wide_para_command_count(rows: &[String], command: &str) -> usize {
    rows.iter().filter(|s| s.starts_with("command|") && s.split('|').nth(2) == Some(command)).count()
}

fn wide_para_key_action(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64, key: egui::Key) {
    let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
    if key == egui::Key::Space {
        events.push(egui::Event::Text(" ".into()));
    }
    let _ = dux1b_frame(ctx, doc, menu, 1920.0, time, events);
    let _ = dux1b_frame(ctx, doc, menu, 1920.0, time, vec![status_input_key(key, false, egui::Modifiers::NONE)]);
}

fn wide_para_scroll_page(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
) -> (egui::accesskit::TreeUpdate, egui::Rect, egui::Rect) {
    doc.zoom_preset = None;
    doc.zoom = 2.0;
    let (_, page, clip) = wide_para_snapshot(ctx, doc, menu, time);
    let pos = page.intersect(clip).center();
    let _ = dux1b_frame(
        ctx,
        doc,
        menu,
        1920.0,
        time,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -380.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let (tree, scrolled, clip) = wide_para_snapshot(ctx, doc, menu, time);
    println!("WIDE_PARAGRAPH_PAGE original={page:?} scrolled={scrolled:?} clip={clip:?} zoom={}", doc.zoom);
    assert!(scrolled.top() < page.top() - 80.0, "genuine wheel scrolling");
    (tree, scrolled, clip)
}

#[test]
fn wide_paragraph_input_pointer_and_popup_choice() {
    let dir = TestDir::new("wide-paragraph-input-pointer");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let (tree, page, _) = wide_para_scroll_page(&ctx, doc, &menu, &mut time);
    let (combo, hit) = wide_para_combo(&ctx, doc, &tree);
    assert_eq!(doc.format.line_spacing, LineSpacing::Single);
    assert!(page.contains(hit.center()), "real scrolled page behind actual ribbon combo: {page:?} {hit:?}");
    let before = status_input_trace(&trace).len();
    status_input_click(&ctx, doc, &menu, 1920., &mut time, hit.center());
    let (tree, page, clip) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let open = wide_para_trace_observe(&trace, before, "pointer-open-existing-combo");
    assert!(open.is_empty(), "actual pointer opener cannot leak mouse or formatting: {open:?}");
    let (_, pos, popup) = wide_para_popup_node(&ctx, combo, &tree, "Double");
    println!("WIDE_PARAGRAPH_POINTER actual combo={hit:?} popup={popup:?} target={pos:?} full_page={page:?} clip={clip:?}");
    assert!(page.contains(pos), "actual full physical page behind real popup option");
    let before = status_input_trace(&trace).len();
    status_input_click(&ctx, doc, &menu, 1920., &mut time, pos);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before, "pointer-select-double");
    assert_eq!(doc.format.line_spacing, LineSpacing::Double, "actual selected spacing");
    assert_eq!(wide_para_command_count(&rows, LineSpacing::Double.command()), 1, "exact one real formatting request");
    assert_eq!(rows.len(), 1, "actual option pointer must not leak any raw mouse/key/text: {rows:?}");
    println!("WIDE_PARAGRAPH_POINTER popup_after_pointer_choice={}", egui::ComboBox::is_open(&ctx, combo));
    assert!(!egui::ComboBox::is_open(&ctx, combo), "actual pointer choice closes popup");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_keyboard_existing_leaves() {
    let dir = TestDir::new("wide-paragraph-input-keyboard");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    for (key, label, want) in [(egui::Key::Enter, "Center", Alignment::Center), (egui::Key::Space, "Right", Alignment::Right)] {
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let (target, hit) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual {label}"));
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(target, egui::accesskit::Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        assert_eq!(tree.focus, target, "actual {label} keyboard focus");
        println!("WIDE_PARAGRAPH_KEY_LEAF {key:?} actual focus={target:?} hit={hit:?}");
        let before = status_input_trace(&trace).len();
        wide_para_key_action(&ctx, doc, &menu, &mut time, key);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before, &format!("focused-leaf-{key:?}-{label}"));
        assert_eq!(doc.format.alignment, want, "actual local formatting result");
        assert_eq!(wide_para_command_count(&rows, want.command()), 1, "exact one real formatting request");
        assert_eq!(rows.len(), 1, "focused existing leaf must not leak raw input: {rows:?}");
    }
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_keyboard_popup() {
    let dir = TestDir::new("wide-paragraph-input-key-popup");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    for (open_key, choose_key, label, want) in
        [(egui::Key::Enter, egui::Key::Space, "Double", LineSpacing::Double), (egui::Key::Space, egui::Key::Enter, "Single", LineSpacing::Single)]
    {
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let (combo, hit) = wide_para_combo(&ctx, doc, &tree);
        assert!(!egui::ComboBox::is_open(&ctx, combo), "must begin with real closed popup");
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        assert_eq!(tree.focus, combo.accesskit_id(), "actual LineSpacing keyboard focus");
        let before = status_input_trace(&trace).len();
        wide_para_key_action(&ctx, doc, &menu, &mut time, open_key);
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before, &format!("combo-open-{open_key:?}"));
        assert!(rows.is_empty(), "keyboard opening picker cannot enter text or keys into canvas: {rows:?}");
        let (target, _, popup) = wide_para_popup_node(&ctx, combo, &tree, label);
        println!("WIDE_PARAGRAPH_KEY_POPUP opened={open_key:?} actual combo={hit:?} popup={popup:?} option={target:?}");
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(target, egui::accesskit::Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        assert_eq!(tree.focus, target, "actual popup option keyboard focus");
        let before = status_input_trace(&trace).len();
        wide_para_key_action(&ctx, doc, &menu, &mut time, choose_key);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before, &format!("combo-choose-{choose_key:?}-{label}"));
        assert_eq!(doc.format.line_spacing, want, "actual local popup choice");
        assert_eq!(wide_para_command_count(&rows, want.command()), 1, "exact one real formatting request");
        assert_eq!(rows.len(), 1, "keyboard picker choice must not forward raw input: {rows:?}");
        assert!(!egui::ComboBox::is_open(&ctx, combo), "accepted keyboard choice closes actual popup");
        println!("WIDE_PARAGRAPH_KEY_POPUP accepted={choose_key:?} closed=true");
    }
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_clickaway_escape_and_canvas_positive() {
    let dir = TestDir::new("wide-paragraph-input-dismiss");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let (tree, _, _) = wide_para_scroll_page(&ctx, doc, &menu, &mut time);
    let (combo, hit) = wide_para_combo(&ctx, doc, &tree);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click)]);
    let (tree, page, clip) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (old, _, popup) = wide_para_popup_node(&ctx, combo, &tree, "Double");
    let real = page.intersect(clip);
    let pos = real.center();
    assert!(real.contains(pos) && !popup.contains(pos), "genuine visible canvas click away {real:?} {popup:?}");
    let before = status_input_trace(&trace).len();
    status_input_click(&ctx, doc, &menu, 1920., &mut time, pos);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before, "click-away-popup-over-visible-canvas");
    assert!(!egui::ComboBox::is_open(&ctx, combo), "actual click-away closes");
    assert_eq!(doc.format.line_spacing, LineSpacing::Single, "no option selected during ordinary dismissal");
    assert!(rows.is_empty(), "popup-origin click-away must not click the document: {rows:?}");
    // Reopen the real picker and observe a delivered Escape with actual matching AT option.
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (combo, _) = wide_para_combo(&ctx, doc, &tree);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (target, _, _) = wide_para_popup_node(&ctx, combo, &tree, "Double");
    println!("WIDE_PARAGRAPH_ESCAPE first_option={old:?} actual_reopen_option={target:?}");
    let before = status_input_trace(&trace).len();
    // Same runtime, frame input, geometry and actual show_document as dux1b_frame.
    // Observe the input that Craft/egui actually delivers, without bypassing hooks.
    time += 0.045;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1032.0))),
        time: Some(time),
        events: vec![dux1a_at(target, egui::accesskit::Action::Click), status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)],
        ..Default::default()
    };
    let mut deliveries = Vec::new();
    let mut output = ctx.run_ui(input, |ui| {
        let actual = ui.input(|i| i.events.clone());
        let click = actual.iter().any(|event| {
            matches!(event, egui::Event::AccessKitActionRequest(req)
            if req.target_node == target && req.action == egui::accesskit::Action::Click)
        });
        let escape = actual.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
        println!(
            "WIDE_PARAGRAPH_DELIVERY frame={} pass={} target_click={click} escape_down={escape} actual={actual:?}",
            ctx.cumulative_frame_nr(),
            deliveries.len()
        );
        deliveries.push((click, escape));
        let _ = show_document(doc, ui, &menu);
    });
    output.textures_delta.clear();
    let same_pass = deliveries.iter().any(|(click, escape)| *click && *escape);
    println!("WIDE_PARAGRAPH_DELIVERY confirmed_same_pass={same_pass}");
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
    let (_, page, clip) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before, "escape-plus-actual-accessibility-option");
    assert!(rows.is_empty(), "same-pass Escape wins over stale actual option and its keydown/up: {rows:?}");
    assert_eq!(doc.format.line_spacing, LineSpacing::Single);
    println!("WIDE_PARAGRAPH_ESCAPE after={:?} popup_open={}", doc.format.line_spacing, egui::ComboBox::is_open(&ctx, combo));
    assert!(!egui::ComboBox::is_open(&ctx, combo), "actual Escape dismissal");
    // Positive genuine canvas drag across the ribbon (page physically extends behind it),
    // then an independent fresh canvas gesture and text. No test-only backend invocation.
    let real = page.intersect(clip);
    let start = real.center();
    let end = egui::pos2(hit.center().x, hit.center().y);
    assert!(
        page.contains(start) && clip.contains(start) && page.contains(end) && !clip.contains(end),
        "real canvas drag ending over ribbon/physical page"
    );
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(start), status_input_button(start, true)]);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(end)]);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_button(end, false)]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before, "genuine-canvas-origin-drag-into-ribbon-release");
    assert_eq!(rows.iter().filter(|l| l.starts_with("mouse|button_down|")).count(), 1, "genuine down");
    assert_eq!(rows.iter().filter(|l| l.starts_with("mouse|button_up|")).count(), 1, "genuine up");
    assert!(rows.iter().filter(|l| l.starts_with("mouse|move|")).count() >= 2, "genuine drag");
    assert_eq!(rows.iter().filter(|l| l.starts_with("command|")).count(), 0, "genuine canvas drag cannot activate ribbon");
    let before = status_input_trace(&trace).len();
    status_input_click(&ctx, doc, &menu, 1920., &mut time, start);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::Text("x".into())]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before, "genuine-fresh-canvas-click-type");
    assert_eq!(rows.iter().filter(|l| l.starts_with("mouse|button_down|")).count(), 1);
    assert_eq!(rows.iter().filter(|l| l.starts_with("mouse|button_up|")).count(), 1);
    // The real bridge protocol carries the text input and its terminating event.
    // Prove exactly one actual payload, not simply a loose count of both events.
    assert_eq!(rows.iter().filter(|l| l.as_str() == "ext_text_input|input||||x||").count(), 1);
    assert_eq!(rows.iter().filter(|l| l.as_str() == "ext_text_input|end||||||").count(), 1);
    assert_eq!(rows.iter().filter(|l| l.starts_with("ext_text_input|")).count(), 2);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    assert!(same_pass, "same-frame Escape and matching actual AT click must both reach one application pass");
}

fn wide_para_route(ctx: &egui::Context, doc: &DocumentWindow) -> WideParagraphRoute {
    ctx.data(|d| d.get_temp::<WideParagraphRoute>(wide_paragraph_input_id(doc))).unwrap_or_else(|| panic!("actual Paragraph route"))
}

fn wide_para_focus_leaf(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    label: &'static str,
) -> (egui::accesskit::NodeId, egui::Rect) {
    let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
    let (target, hit) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual {label}"));
    let _ = dux1b_frame(ctx, doc, menu, 1920., time, vec![dux1a_at(target, egui::accesskit::Action::Focus)]);
    let (tree, _, _) = wide_para_snapshot(ctx, doc, menu, time);
    assert_eq!(tree.focus, target, "actual leaf focus");
    (target, hit)
}

#[test]
fn wide_paragraph_input_reopen_frame_and_discard_require_fresh_choice() {
    let dir = TestDir::new("wide-paragraph-input-reopen");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(2).unwrap());
    let mut time = 0.;
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (combo, _) = wide_para_combo(&ctx, doc, &tree);
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (old, _, _) = wide_para_popup_node(&ctx, combo, &tree, "Double");
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Escape);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert!(!egui::ComboBox::is_open(&ctx, combo));
    assert_eq!(status_input_trace(&trace), before);
    time += 0.045;
    let mut observations = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
            time: Some(time),
            events: vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click), dux1a_at(old, egui::accesskit::Action::Click)],
            ..Default::default()
        },
        |ui| {
            let raw = ui.input(|i| i.events.clone());
            let contains = |target| {
                raw.iter()
                    .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==egui::accesskit::Action::Click))
            };
            let _ = show_document(doc, ui, &menu);
            let route = wide_para_route(ui.ctx(), doc);
            let frame = ui.ctx().cumulative_frame_nr();
            observations.push((
                frame,
                contains(combo.accesskit_id()),
                contains(old),
                route.popup_open_frame,
                egui::ComboBox::is_open(ui.ctx(), combo),
            ));
            if ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("actual reopened LineSpacing frame probe");
            }
        },
    );
    let passes = out.platform_output.num_completed_passes;
    out.textures_delta.clear();
    println!("WIDE_PARAGRAPH_REOPEN_DISCARD actual={observations:?} passes={passes}");
    assert_eq!(observations.len(), 2);
    assert_eq!(passes, 2);
    assert!(observations.iter().any(|(_, opener, stale, _, _)| *opener && *stale), "actual delivered matching opener+stale option");
    assert!(
        observations.iter().all(|(frame, _, _, opened, open)| *open && *opened == Some(*frame)),
        "both actual passes retain same opening-frame receipt"
    );
    assert_eq!(observations[0].0, observations[1].0);
    assert_eq!(doc.format.line_spacing, LineSpacing::Single);
    assert_eq!(status_input_trace(&trace), before);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (fresh, _, _) = wide_para_popup_node(&ctx, combo, &tree, "Double");
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(fresh, egui::accesskit::Action::Click)]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before.len(), "fresh-next-real-frame-option");
    assert_eq!(wide_para_command_count(&rows, LineSpacing::Double.command()), 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(doc.format.line_spacing, LineSpacing::Double);
    assert!(!egui::ComboBox::is_open(&ctx, combo));
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_retired_held_release_and_abandoned_focus_restore() {
    let dir = TestDir::new("wide-paragraph-input-held");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(2).unwrap());
    let mut time = 0.;
    let (tree, _, _) = wide_para_scroll_page(&ctx, doc, &menu, &mut time);
    let (old, hit) = dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("actual Center"));
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(hit.center()), status_input_button(hit.center(), true)]);
    assert!(wide_para_route(&ctx, doc).buttons[0], "actual Paragraph raw hold");
    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![]);
    assert!(wide_para_route(&ctx, doc).surface.is_none());
    assert!(wide_para_route(&ctx, doc).fence_buttons[0], "actual retired UI hold");
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (restored, actual) = dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("actual reentered Center"));
    assert_ne!(restored, old, "actual retired balanced epoch never reuses the old ID");
    assert_eq!(actual, hit);
    assert!(wide_para_route(&ctx, doc).fence_buttons[0], "actual hold across reentry");
    time += 0.045;
    let mut counts = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
            time: Some(time),
            events: vec![status_input_button(hit.center(), false), dux1a_at(old, egui::accesskit::Action::Click)],
            ..Default::default()
        },
        |ui| {
            let _ = show_document(doc, ui, &menu);
            let route = wide_para_route(ui.ctx(), doc);
            counts.push((ui.ctx().cumulative_frame_nr(), route.fenced_frame, route.buttons[0]));
            if ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("actual held Paragraph release");
            }
        },
    );
    let passes = out.platform_output.num_completed_passes;
    out.textures_delta.clear();
    println!("WIDE_PARAGRAPH_HELD_DISCARD actual={counts:?} passes={passes}");
    assert_eq!(counts.len(), 2);
    assert_eq!(passes, 2);
    assert!(counts.iter().all(|(f, fenced, held)| *fenced == Some(*f) && !*held));
    assert_eq!(status_input_trace(&trace), before, "old release and stale AT cannot format or leak");
    assert_eq!(doc.format.alignment, Alignment::Left);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (fresh, hit) = dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("current Center"));
    assert_eq!(fresh, restored);
    status_input_click(&ctx, doc, &menu, 1920., &mut time, hit.center());
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before.len(), "fresh-pointer-after-retired-gesture");
    assert_eq!(wide_para_command_count(&rows, Alignment::Center.command()), 1);
    assert_eq!(rows.len(), 1);
    // An abandoned old raw hold is not a permanent UI disable.
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (_, right) = dux1b_named_node(&tree, "Right").unwrap_or_else(|| panic!("actual Right"));
    let before = status_input_trace(&trace);
    let _ =
        dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(right.center()), status_input_button(right.center(), true)]);
    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![]);
    assert!(wide_para_route(&ctx, doc).fence_buttons[0] && wide_para_route(&ctx, doc).buttons[0]);
    time += 0.045;
    let mut lost = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
            time: Some(time),
            focused: false,
            events: vec![egui::Event::PointerGone, egui::Event::WindowFocused(false)],
            ..Default::default()
        },
        |ui| {
            let _ = show_document(doc, ui, &menu);
        },
    );
    lost.textures_delta.clear();
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::WindowFocused(true)]);
    let (tree, page, clip) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let route = wide_para_route(&ctx, doc);
    assert!(route.buttons[0] && !route.fence_buttons[0], "raw tombstone survives but UI fence ends with actual focus loss");
    let (fresh, _) = dux1b_named_node(&tree, "Right").unwrap_or_else(|| panic!("current Right"));
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(fresh, egui::accesskit::Action::Click)]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert_eq!(doc.format.alignment, Alignment::Right, "fresh actual AT action despite missing old up");
    let rows = wide_para_trace_observe(&trace, before.len(), "fresh-after-focus-loss");
    assert_eq!(wide_para_command_count(&rows, Alignment::Right.command()), 1);
    assert_eq!(rows.len(), 1);
    let before = status_input_trace(&trace);
    let canvas = page.intersect(clip).center();
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, false)]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert_eq!(status_input_trace(&trace), before, "delayed old Paragraph release must not reach canvas");
    assert!(!wide_para_route(&ctx, doc).buttons[0]);
    status_input_click(&ctx, doc, &menu, 1920., &mut time, canvas);
    let rows = wide_para_trace_observe(&trace, before.len(), "fresh-canvas-after-delayed-release");
    assert_eq!(rows.iter().filter(|l| l.starts_with("mouse|button_down|")).count(), 1);
    assert_eq!(rows.iter().filter(|l| l.starts_with("mouse|button_up|")).count(), 1);
    assert!(rows.iter().all(|l| l.starts_with("mouse|")));
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_intentional_shortcuts_and_launcher_modal() {
    let dir = TestDir::new("wide-paragraph-input-shortcuts");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let _ = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Center");
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::B, true, egui::Modifiers::COMMAND)]);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::B, false, egui::Modifiers::COMMAND)]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before, "intentional-Ctrl-B");
    assert_eq!(wide_para_command_count(&rows, ".uno:Bold"), 1);
    assert_eq!(rows.len(), 1);
    let (stale, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Right");
    let before = status_input_trace(&trace);
    let alt = egui::Modifiers { alt: true, ..egui::Modifiers::NONE };
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![
            dux1a_at(stale, egui::accesskit::Action::Click),
            status_input_key(egui::Key::AltLeft, true, alt),
            status_input_key(egui::Key::I, true, alt),
        ],
    );
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![status_input_key(egui::Key::I, false, alt), status_input_key(egui::Key::AltLeft, false, egui::Modifiers::NONE)],
    );
    assert_eq!(doc.active_tab, RibbonTab::Insert, "actual key-tip switch");
    assert_eq!(status_input_trace(&trace), before);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    let (home, _) = dux1b_named_node(&tree, "Home").unwrap_or_else(|| panic!("actual Home tab"));
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(home, egui::accesskit::Action::Click)]);
    let (stale, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Center");
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![dux1a_at(stale, egui::accesskit::Action::Click), status_input_key(egui::Key::F, true, egui::Modifiers::COMMAND)],
    );
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::F, false, egui::Modifiers::COMMAND)]);
    assert!(doc.find_open, "real Ctrl+F from Paragraph focus");
    assert_eq!(status_input_trace(&trace), before, "new Find wins over stale Paragraph action");
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (_, right) = dux1b_named_node(&tree, "Right").unwrap_or_else(|| panic!("actual Right with existing Find"));
    status_input_click(&ctx, doc, &menu, 1920., &mut time, right.center());
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before.len(), "genuine-Paragraph-action-with-existing-Find");
    assert_eq!(wide_para_command_count(&rows, Alignment::Right.command()), 1);
    assert_eq!(rows.len(), 1);
    // Explicit fixture setup closes the unrelated Find for the following
    // independent shortcut; this is not asserted as a tested Find dismissal.
    doc.close_find();
    let (stale, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Center");
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![dux1a_at(stale, egui::accesskit::Action::Click), status_input_key(egui::Key::Q, true, alt)],
    );
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Q, false, alt)]);
    assert!(doc.command_search_open, "actual Alt+Q");
    assert_eq!(status_input_trace(&trace), before);
    // Another independent positive shortcut scenario, not a simulated Escape.
    doc.close_command_search();
    let (launcher, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Paragraph dialog launcher");
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(launcher, egui::accesskit::Action::Click)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    assert!(doc.paragraph_dialog, "actual live Paragraph dialog");
    assert!(wide_para_route(&ctx, doc).modal_from_paragraph, "actual accepted launcher provenance");
    // Baseline probes proved actual Craft topmost routing closes Paragraph
    // before the earlier Font overlay, even though the shell's fallback
    // Escape branch has a different internal ordering.
    doc.font_dialog = true;
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    assert!(doc.font_dialog && doc.paragraph_dialog);
    let before = status_input_trace(&trace);
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Escape);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    assert!(doc.font_dialog && !doc.paragraph_dialog, "actual topmost Paragraph closes first, matching measured baseline");
    assert!(!wide_para_route(&ctx, doc).modal_from_paragraph, "closed actual Paragraph has no remaining modal provenance");
    assert_eq!(status_input_trace(&trace), before);
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Escape);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert!(!doc.font_dialog && !doc.paragraph_dialog, "actual remaining unrelated Font closes");
    assert_eq!(status_input_trace(&trace), before, "unrelated actual Font dismissal retains baseline behavior");
    assert!(!wide_para_route(&ctx, doc).modal_from_paragraph);
    let (launcher, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Paragraph dialog launcher");
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(launcher, egui::accesskit::Action::Click)]);
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
    assert!(doc.paragraph_dialog && !doc.font_dialog && wide_para_route(&ctx, doc).modal_from_paragraph, "actual Paragraph-only launcher");
    let before = status_input_trace(&trace);
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Escape);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert!(!doc.paragraph_dialog, "actual Paragraph-only modal Escape closes");
    assert_eq!(status_input_trace(&trace), before, "actual launcher-owned modal Escape up stays out of canvas");
    assert!(!wide_para_route(&ctx, doc).modal_from_paragraph);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_accesskit_off_actual_pointer_focus() {
    let dir = TestDir::new("wide-paragraph-input-no-at");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = egui::Context::default();
    crate::install_runtime(&ctx, crate::decide_frame(), i18n::language());
    crate::icons::install();
    crate::theme::install(&ctx);
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    for _ in 0..4 {
        let out = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
        assert!(out.platform_output.accesskit_update.is_none(), "actual AT off");
    }
    let surface = wide_para_route(&ctx, doc).surface.unwrap_or_else(|| panic!("actual group"));
    let hit = ctx.widget_rect_last_pass(surface.combo).unwrap_or_else(|| panic!("actual combo widget")).interact_rect;
    assert!(surface.rect.contains_rect(hit));
    let before = status_input_trace(&trace);
    status_input_click(&ctx, doc, &menu, 1920., &mut time, hit.center());
    for _ in 0..3 {
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
    }
    assert!(egui::ComboBox::is_open(&ctx, surface.combo));
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Escape);
    for _ in 0..3 {
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
    }
    assert!(!egui::ComboBox::is_open(&ctx, surface.combo));
    assert_eq!(ctx.memory(|m| m.focused()), None, "baseline external pointer/Escape leaves no focus; don't force a new focus");
    assert_eq!(status_input_trace(&trace), before, "no leaked input from actual pointer opener/dismissal with AT disabled");
    // Independent real keyboard navigation. Measure only the scoped combo's
    // action after it has genuine focus, not unrelated preceding wide groups.
    let quick = qat_quick_actual_surface(&ctx, doc).trigger;
    let quick_rect = ctx.widget_rect_last_pass(quick.id).unwrap_or_else(|| panic!("actual QAT trigger geometry")).interact_rect;
    assert_eq!(quick_rect.size(), egui::vec2(28., 30.));
    assert!(quick_rect.bottom() <= 40. && quick_rect.left() >= 0.);
    let profile = ctx
        .data(|data| data.get_temp::<LocalProfileState>(local_profile_id(doc)))
        .and_then(|state| state.trigger)
        .unwrap_or_else(|| panic!("actual local Profile trigger"));
    let profile_rect = ctx.widget_rect_last_pass(profile).unwrap_or_else(|| panic!("actual Profile geometry")).interact_rect;
    assert_eq!(profile_rect.size(), egui::vec2(38., 32.));
    assert!(profile_rect.bottom() <= 40. && profile_rect.left() > quick_rect.right());
    let mut quick_stops = 0;
    let mut profile_stops = 0;
    let mut reached = None;
    for n in 0..120 {
        wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Tab);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
        if ctx.memory(|m| m.has_focus(quick.id)) {
            quick_stops += 1;
        }
        if ctx.memory(|m| m.has_focus(profile)) {
            profile_stops += 1;
        }
        if ctx.memory(|m| m.has_focus(surface.combo)) {
            reached = Some(n + 1);
            break;
        }
    }
    let actual = wide_para_route(&ctx, doc).surface.unwrap_or_else(|| panic!("actual current group"));
    // The three direct status preset stops now live in the existing More
    // menu (and remain direct on View). The closed-window traversal has
    // exactly three fewer stops in either frame family.
    // No confirmed selection in this caret-only fixture: the real disabled
    // Cut and Copy controls contribute no Tab stops either.
    assert_ne!(doc.clipboard_selection, ClipboardSelectionVisual::Text);
    for command in [CommandId::Cut, CommandId::Copy] {
        assert!(matches!(command_availability(command, CommandState::for_document(doc)), Availability::Disabled(_)));
    }
    // In Word row order, five enabled top-row tools and the four alignment
    // tools now precede Line Spacing. Disabled Sort and Multilevel do not add
    // tab stops. The removed redundant dialog icon followed the combo.
    assert_eq!(quick_stops, 1, "one actual QAT trigger Tab stop before Ribbon");
    // Local Profile replaces the three original focusable titlebar leaves
    // (Window, Help, placeholder). The one actual avatar is now the sole
    // tab stop for those routes: exactly two fewer preceding stops.
    assert_eq!(profile_stops, 1, "one actual Local Profile trigger Tab stop before Ribbon");
    let expected = (if office::has_integrated_frame(&ctx) { 64 } else { 38 }) - 3 - 2 + 9 + 1 - 2;
    println!("WIDE_PARAGRAPH_NO_AT real_Tab_steps={reached:?}, reference_word_row_order={expected}");
    assert_eq!(
        reached,
        Some(expected),
        "actual bounded traversal matches Word-row controls minus relocated presets, disabled clipboard controls and retired titlebar leaves"
    );
    assert_eq!(actual.combo, surface.combo);
    assert!(ctx.memory(|m| m.focused()).is_some_and(|id| actual.contains_focus(&ctx, id)), "actual real Tab-acquired group scope without AT");
    let before = status_input_trace(&trace);
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Enter);
    for _ in 0..3 {
        let out = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![]);
        assert!(out.platform_output.accesskit_update.is_none());
    }
    assert!(egui::ComboBox::is_open(&ctx, surface.combo), "actual keyboard reopened combo with no AT");
    assert_eq!(status_input_trace(&trace), before, "no raw Enter from genuine keyboard focused combo without AT");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_held_activation_key_and_canvas_origin_key_release() {
    let dir = TestDir::new("wide-paragraph-input-held-key");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    // Actual keyboard activation of both an ordinary leaf (Craft may consume
    // its down) and the existing egui LineSpacing combo. Neither may leak an up
    // after the original wide route has been retired and genuinely reentered.
    for leaf in [true, false] {
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let (combo, _) = wide_para_combo(&ctx, doc, &tree);
        let target = if leaf { dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("actual Center")).0 } else { combo.accesskit_id() };
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(target, egui::accesskit::Action::Focus)]);
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        assert_eq!(tree.focus, target);
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before.len(), if leaf { "actual-held-Enter-leaf" } else { "actual-held-Enter-combo" });
        if leaf {
            assert_eq!(wide_para_command_count(&rows, Alignment::Center.command()), 1);
            assert_eq!(rows.len(), 1);
        } else {
            assert!(egui::ComboBox::is_open(&ctx, combo));
            assert!(rows.is_empty());
        }
        let route = wide_para_route(&ctx, doc);
        let physical = ctx.input(|i| i.key_down(egui::Key::Enter));
        let craft_held = pho_ui::runtime::keys::held(&ctx).into_iter().map(|key| key.to_egui()).collect::<Vec<_>>();
        println!(
            "WIDE_PARAGRAPH_HELD_KEY leaf={leaf} egui_down={physical} raw_receipt={} Craft_held={craft_held:?}",
            route.keys.contains(&egui::Key::Enter)
        );
        assert!(craft_held.contains(&egui::Key::Enter), "actual framework physically held activation receipt");
        assert_eq!(physical, !leaf, "actual Craft leaf consumes raw down; native combo delivers raw down");
        assert_eq!(route.keys.contains(&egui::Key::Enter), !leaf, "raw ownership only for actually delivered raw key");
        assert_eq!(route.craft_activation.contains(&egui::Key::Enter), leaf, "only genuine accepted Craft activation establishes a UI-only receipt");
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![]);
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let (reentered_combo, _) = wide_para_combo(&ctx, doc, &tree);
        assert_ne!(reentered_combo, combo, "actual balanced chooser epoch retired");
        let current_target = if leaf {
            dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("actual current Center")).0
        } else {
            reentered_combo.accesskit_id()
        };
        assert_ne!(current_target, target, "actual balanced leaf identity retired");
        assert!(pho_ui::runtime::keys::held(&ctx).into_iter().any(|key| key.to_egui() == egui::Key::Enter), "actual Craft hold survives reentry");
        let route = wide_para_route(&ctx, doc);
        if leaf {
            assert!(route.craft_fence.contains(&egui::Key::Enter), "actual Craft-owned activation fences reentered route without a raw tombstone");
            assert!(!route.keys.contains(&egui::Key::Enter));
        } else {
            assert!(route.fence_keys.contains(&egui::Key::Enter), "native combo's actual raw-held activation fences reentered route");
            assert!(route.craft_fence.is_empty());
        }
        // Actual matching consumed Craft release vs delivered egui release;
        // a matching stale AT action is present on that same release frame.
        time += 0.045;
        let mut delivered = Vec::new();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
                time: Some(time),
                events: vec![
                    status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE),
                    dux1a_at(target, egui::accesskit::Action::Click),
                    dux1a_at(current_target, egui::accesskit::Action::Click),
                ],
                ..Default::default()
            },
            |ui| {
                let actual = ui.input(|i| i.events.clone());
                let up = actual.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: false, .. }));
                let stale = actual
                    .iter()
                    .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==target&&r.action==egui::accesskit::Action::Click));
                let current = actual.iter().any(
                    |e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==current_target&&r.action==egui::accesskit::Action::Click),
                );
                delivered.push((up, stale, current));
                let _ = show_document(doc, ui, &menu);
            },
        );
        output.textures_delta.clear();
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        println!("WIDE_PARAGRAPH_HELD_RELEASE leaf={leaf} actual={delivered:?}");
        assert!(delivered.iter().any(|(_, stale, current)| *stale && *current), "actual old and current AT actions delivered on the held release");
        assert_eq!(delivered.iter().any(|(up, _, _)| *up), !leaf, "actual Craft hides matching consumed release, egui combo delivers it");
        assert!(!pho_ui::runtime::keys::held(&ctx).into_iter().any(|key| key.to_egui() == egui::Key::Enter));
        let rows = wide_para_trace_observe(&trace, before.len(), "actual-held-key-release-with-stale-AT");
        assert!(rows.is_empty(), "retired activation release cannot format or inject raw keyup: {rows:?}");
        assert!(!egui::ComboBox::is_open(&ctx, combo));
        let route = wide_para_route(&ctx, doc);
        assert!(route.craft_activation.is_empty() && route.craft_fence.is_empty() && route.fence_keys.is_empty(), "release clears UI holds");
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let before = status_input_trace(&trace).len();
        if leaf {
            let (fresh, _) = dux1b_named_node(&tree, "Right").unwrap_or_else(|| panic!("actual fresh Right"));
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(fresh, egui::accesskit::Action::Click)]);
            let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
            let rows = wide_para_trace_observe(&trace, before, "fresh-leaf-after-Craft-release");
            assert_eq!(doc.format.alignment, Alignment::Right);
            assert_eq!(wide_para_command_count(&rows, Alignment::Right.command()), 1);
            assert_eq!(rows.len(), 1);
        } else {
            let (fresh_combo, _) = wide_para_combo(&ctx, doc, &tree);
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(fresh_combo.accesskit_id(), egui::accesskit::Action::Click)]);
            let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
            let (fresh, _, _) = wide_para_popup_node(&ctx, fresh_combo, &tree, "Double");
            let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(fresh, egui::accesskit::Action::Click)]);
            let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
            let rows = wide_para_trace_observe(&trace, before, "fresh-combo-after-native-release");
            assert_eq!(doc.format.line_spacing, LineSpacing::Double);
            assert_eq!(wide_para_command_count(&rows, LineSpacing::Double.command()), 1);
            assert_eq!(rows.len(), 1);
            assert!(!egui::ComboBox::is_open(&ctx, fresh_combo));
        }
    }
    let (_, page, clip) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    status_input_click(&ctx, doc, &menu, 1920., &mut time, page.intersect(clip).center());
    let before = status_input_trace(&trace).len();
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::ArrowLeft, true, egui::Modifiers::NONE)]);
    assert!(status_input_trace(&trace).last().is_some_and(|s| s.starts_with("key|key_input|")), "actual canvas-origin key down");
    let _ = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Right");
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::ArrowLeft, false, egui::Modifiers::NONE)]);
    let rows = wide_para_trace_observe(&trace, before, "genuine-canvas-origin-key-release-with-Paragraph-focus");
    assert_eq!(rows.iter().filter(|l| l.starts_with("key|key_input|")).count(), 1);
    assert_eq!(rows.iter().filter(|l| l.starts_with("key|key_up|")).count(), 1);
    assert_eq!(rows.len(), 2);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_open_picker_owns_shortcuts_but_real_keytip_can_retire() {
    let dir = TestDir::new("wide-paragraph-input-popup-shortcut");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (combo, _) = wide_para_combo(&ctx, doc, &tree);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (stale, _, _) = wide_para_popup_node(&ctx, combo, &tree, "Double");
    let before = status_input_trace(&trace);
    let alt = egui::Modifiers { alt: true, ..egui::Modifiers::NONE };
    for (key, modifiers) in [(egui::Key::B, egui::Modifiers::COMMAND), (egui::Key::Q, alt)] {
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(key, true, modifiers)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(key, false, modifiers)]);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        assert!(egui::ComboBox::is_open(&ctx, combo));
        assert!(!doc.command_search_open);
        assert_eq!(status_input_trace(&trace), before, "open LineSpacing owns unrelated shortcut");
    }
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![
            dux1a_at(stale, egui::accesskit::Action::Click),
            status_input_key(egui::Key::AltLeft, true, alt),
            status_input_key(egui::Key::I, true, alt),
        ],
    );
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![status_input_key(egui::Key::I, false, alt), status_input_key(egui::Key::AltLeft, false, egui::Modifiers::NONE)],
    );
    assert_eq!(doc.active_tab, RibbonTab::Insert, "actual deliberate keytip retires the exact popup");
    assert!(!egui::ComboBox::is_open(&ctx, combo));
    assert_eq!(doc.format.line_spacing, LineSpacing::Single);
    assert_eq!(status_input_trace(&trace), before, "no stale option mutation or raw key");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

// Actual stale focus reentry and stable keyboard traversal.
#[test]
fn wide_paragraph_input_stale_focus_reentry_and_fresh_tab_traversal() {
    let dir = TestDir::new("wide-paragraph-input-focus-reentry");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (old, _) = dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("old actual Center"));
    let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
    // Genuine canvas focus away from the now-absent wide Paragraph route.
    let canvas = egui::pos2(320., 300.);
    status_input_click(&ctx, doc, &menu, 640., &mut time, canvas);
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
    let canvas_node = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas"));
    assert_eq!(tree.focus, canvas_node.0, "actual canvas focus before wide reentry");
    let before = status_input_trace(&trace);
    time += 0.045;
    let mut delivered = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1032.))),
            time: Some(time),
            events: vec![dux1a_at(old, egui::accesskit::Action::Focus)],
            ..Default::default()
        },
        |ui| {
            let raw = ui.input(|i| i.events.clone());
            let stale = raw
                .iter()
                .any(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old&&r.action==egui::accesskit::Action::Focus));
            let _ = show_document(doc, ui, &menu);
            delivered.push((ui.ctx().cumulative_frame_nr(), stale));
        },
    );
    out.textures_delta.clear();
    let tree = dux1a_tree(out);
    assert!(delivered.iter().any(|(_, stale)| *stale), "actual delivered stale retired balanced Focus on first reentry");
    let (new, _) = dux1b_named_node(&tree, "Center").unwrap_or_else(|| panic!("actual current Center"));
    assert_ne!(new, old, "new balanced epoch cannot reuse stale Focus identity");
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let surface = wide_para_route(&ctx, doc).surface.unwrap_or_else(|| panic!("actual wide group"));
    assert!(
        !ctx.memory(|m| m.focused()).is_some_and(|id| surface.contains_focus(&ctx, id)),
        "old AT Focus must not acquire current Paragraph on reentry: {:?}",
        tree.focus
    );
    let restored = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual current canvas"));
    assert_eq!(tree.focus, restored.0, "restore the actual prior canvas focus, not an arbitrary historical ID");
    assert_eq!(status_input_trace(&trace), before);
    // Stable next-frame actual fresh focus and traversal must remain available.
    let (fresh, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, "Center");
    assert_eq!(fresh, new);
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Tab, true, egui::Modifiers::NONE)]);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Tab, false, egui::Modifiers::NONE)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (right, _) = dux1b_named_node(&tree, "Right").unwrap_or_else(|| panic!("actual Right"));
    assert_eq!(tree.focus, right, "actual Tab follows original Paragraph sequence");
    let shift = egui::Modifiers { shift: true, ..egui::Modifiers::NONE };
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Tab, true, shift)]);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(egui::Key::Tab, false, shift)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert_eq!(tree.focus, fresh, "actual Shift+Tab reverses to original Center");
    assert_eq!(status_input_trace(&trace), before, "ribbon traversal must not send canvas Tab down/up");
    wide_para_key_action(&ctx, doc, &menu, &mut time, egui::Key::Enter);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let rows = wide_para_trace_observe(&trace, before.len(), "fresh-focus-after-reentry-and-Tab-activation");
    assert_eq!(wide_para_command_count(&rows, Alignment::Center.command()), 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn wide_paragraph_input_canvas_activation_keys_are_not_adopted() {
    let dir = TestDir::new("wide-paragraph-canvas-activation-keys");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-wide.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    for (key, label, want) in [(egui::Key::Enter, "Center", Alignment::Center), (egui::Key::Space, "Right", Alignment::Right)] {
        let (_, page, clip) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        status_input_click(&ctx, doc, &menu, 1920., &mut time, page.intersect(clip).center());
        let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let canvas = tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual canvas"));
        assert_eq!(tree.focus, canvas.0, "actual canvas focus before origin key");
        let before = status_input_trace(&trace).len();
        let mut events = vec![status_input_key(key, true, egui::Modifiers::NONE)];
        if key == egui::Key::Space {
            events.push(egui::Event::Text(" ".into()));
        }
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, events);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before, &format!("actual-canvas-origin-{key:?}-down"));
        if key == egui::Key::Enter {
            assert_eq!(rows.len(), 1);
            assert_eq!(rows.iter().filter(|l| l.starts_with("key|key_input|")).count(), 1);
        } else {
            assert_eq!(rows.len(), 2);
            assert_eq!(rows.iter().filter(|l| l.as_str() == "ext_text_input|input|||| ||").count(), 1);
            assert_eq!(rows.iter().filter(|l| l.starts_with("ext_text_input|end|")).count(), 1);
        }
        let route = wide_para_route(&ctx, doc);
        assert!(pho_ui::runtime::keys::held(&ctx).into_iter().any(|k| k.to_egui() == key), "real public Craft hold");
        assert!(route.craft_seen.contains(&key), "actual prior route records the canvas-origin activation key");
        assert!(!route.keys.contains(&key) && !route.craft_activation.contains(&key), "canvas hold is not Paragraph input");
        let (target, _) = wide_para_focus_leaf(&ctx, doc, &menu, &mut time, label);
        let before_action = status_input_trace(&trace).len();
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(target, egui::accesskit::Action::Click)]);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before_action, &format!("actual-fresh-AT-with-held-canvas-{key:?}"));
        assert_eq!(doc.format.alignment, want);
        assert_eq!(wide_para_command_count(&rows, want.command()), 1);
        assert_eq!(rows.len(), 1);
        let route = wide_para_route(&ctx, doc);
        assert!(!route.craft_activation.contains(&key) && !route.craft_fence.contains(&key) && !route.keys.contains(&key));
        let before_up = status_input_trace(&trace).len();
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![status_input_key(key, false, egui::Modifiers::NONE)]);
        let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
        let rows = wide_para_trace_observe(&trace, before_up, &format!("genuine-canvas-{key:?}-up-after-Paragraph-focus"));
        if key == egui::Key::Enter {
            assert_eq!(rows.len(), 1, "canvas-origin physical Enter release must remain intact");
            assert_eq!(rows.iter().filter(|l| l.starts_with("key|key_up|")).count(), 1);
        } else {
            assert!(rows.is_empty(), "Space is a text protocol input, with no raw LOK key code");
        }
        assert!(!pho_ui::runtime::keys::held(&ctx).into_iter().any(|k| k.to_egui() == key));
    }
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

fn balanced_paragraph_matrix_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    time: &mut f64,
    width: f32,
    height: f32,
    scale: f32,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = status_geometry_frame(ctx, doc, menu, egui::vec2(width, height), scale, time, vec![]);
    }
    status_geometry_frame(ctx, doc, menu, egui::vec2(width, height), scale, time, vec![])
}

fn balanced_paragraph_actual_geometry(
    ctx: &egui::Context,
    doc: &DocumentWindow,
    out: &egui::FullOutput,
    width: f32,
    height: f32,
    scale: f32,
    _theme_name: &str,
) -> (bool, f32, f32) {
    let page = ctx.data(|d| d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(|| panic!("actual current RibbonPage"));
    assert!(page.visible && page.tab == RibbonTab::Home);
    let original = page.widths.iter().sum::<f32>() + page.gap * page.widths.len().saturating_sub(1) as f32;
    let actual_full_fit = original <= page.row && page.widths.iter().all(|w| *w <= page.row);
    assert_eq!(!page.adaptive, actual_full_fit, "original exact whole-group threshold");
    assert_eq!(
        page.balanced_paragraph.is_some(),
        actual_full_fit,
        "supported layout uses balanced only when original fits (both measured layouts fit)"
    );
    let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual AT tree"));
    let physical = status_actual_atlas_shape(out, doc);
    assert!(physical.0.intersect(physical.1).is_positive());
    assert_eq!(doc.zoom, 1.0);
    assert_eq!(status_input_surface(ctx, doc).rect.bottom(), height);
    assert_eq!(out.pixels_per_point, scale);
    if !actual_full_fit {
        assert!(wide_para_route(ctx, doc).surface.is_none(), "adaptive route remains original");
        println!("BALANCED_PARAGRAPH_MATRIX width={width} scale={scale} original={original} row={} adaptive=true range={:?}", page.row, page.range);
        return (false, original, width - page.row);
    }
    let surface = wide_para_route(ctx, doc).surface.unwrap_or_else(|| panic!("actual balanced group"));
    assert_eq!(surface.balanced_scope, Some(surface.scope), "actual explicit balanced epoch group");
    assert_eq!(surface.leaves.len(), 15, "one existing combo, 13 genuine icons, one real dialog launcher");
    let group = ctx.widget_rect_last_pass(surface.scope).unwrap_or_else(|| panic!("actual group scope"));
    assert!(surface.rect.is_positive() && group.rect.contains_rect(surface.rect));
    let measured = page.balanced_paragraph.unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    let para_idx = ribbon_entries(RibbonTab::Home)
        .iter()
        .position(|e| e.label() == "Paragraph")
        .unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert!((measured - page.widths[para_idx]).abs() <= 1.0, "same actual row content measured for full and adaptive pages: {measured} vs {}", page.widths[para_idx]);
    assert!(
        (surface.rect.width() - measured).abs() <= 1.0,
        "actual balanced group width matches measured cursor delta: {:?} vs {measured}",
        surface.rect
    );
    assert!(surface.rect.width() >= 190.0 && surface.rect.width() <= 250.0, "bounded two rows of intact controls without unavailable split arrows {:?}", surface.rect);
    let (combo, combo_rect) = wide_para_combo(ctx, doc, tree);
    assert_eq!(combo, surface.combo);
    let declaration =
        ribbon_groups(RibbonTab::Home).find(|g| g.label == "Paragraph").unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    let commands = declaration.commands.iter().copied().filter(|id| !is_combo_command(*id)).collect::<Vec<_>>();
    assert_eq!(commands.len(), 13);
    let rects = surface.leaves[..13]
        .iter()
        .zip(commands)
        .map(|(id, command)| {
            let node =
                tree.nodes.iter().find(|(nid, _)| *nid == id.accesskit_id()).unwrap_or_else(|| panic!("actual Paragraph leaf {command:?}")).1.clone();
            assert_eq!(node.role(), egui::accesskit::Role::Button);
            assert_eq!(node.label(), Some(i18n::t(command_spec(command).label)));
            let hit = ctx.widget_rect_last_pass(*id).unwrap_or_else(|| panic!("actual leaf widget")).interact_rect;
            assert!(
                surface.rect.contains_rect(hit) && hit.width() >= 24.0 - 0.05 && hit.height() >= 24.0 - 0.05,
                "actual intact leaf {command:?} {hit:?}"
            );
            hit
        })
        .collect::<Vec<_>>();
    let launcher = *surface.leaves.last().unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    let launch = ctx.widget_rect_last_pass(launcher).unwrap_or_else(|| panic!("actual launcher widget")).interact_rect;
    assert!(surface.rect.contains_rect(launch) && (launch.width() - 16.0).abs() <= 0.05 && (launch.height() - 16.0).abs() <= 0.05);
    let launch_node = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == launcher.accesskit_id())
        .unwrap_or_else(|| panic!("actual required geometry/focus fixture"))
        .1
        .clone();
    assert_eq!(launch_node.label(), Some(i18n::t("Paragraph dialog launcher")));
    for rect in &rects[..7] {
        assert!((rect.center().y - rects[0].center().y).abs() <= 0.05 && rect.bottom() < combo_rect.top(), "top lists/indent/sort/marks row {rect:?}");
    }
    for rect in &rects[7..] {
        assert!((rect.center().y - combo_rect.center().y).abs() <= 2.0, "bottom align/spacing/shading/borders row {rect:?}");
    }
    assert!(rects[10].right() <= combo_rect.left() && combo_rect.right() <= rects[11].left(), "spacing between alignment and shading");
    for (index, rect) in rects.iter().enumerate() {
        assert!(!rect.intersects(combo_rect) && !rect.intersects(launch), "no combo/launcher overlap");
        assert!(rects.iter().enumerate().all(|(other, r)| other == index || !rect.intersects(*r)), "actual distinct hit bounds");
    }
    assert!(
        rects[..7].windows(2).all(|pair| pair[0].right() <= pair[1].left()) && rects[7..].windows(2).all(|pair| pair[0].right() <= pair[1].left()),
        "actual Word row reading order"
    );
    let caption = i18n::t("Paragraph");
    let caption_visual = out
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == caption && surface.rect.contains_rect(t.visual_bounding_rect()) => {
                Some((t.visual_bounding_rect(), t.galley.size()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(caption_visual.len(), 1, "actual painted single group caption");
    let (caption_rect, natural_size) = caption_visual[0];
    let caption_id = surface.balanced_caption.unwrap_or_else(|| panic!("actual caption response ID"));
    let caption_widget = ctx.widget_rect_last_pass(caption_id).unwrap_or_else(|| panic!("actual caption WidgetRect"));
    let caption_node =
        tree.nodes.iter().find(|(id, _)| *id == caption_id.accesskit_id()).unwrap_or_else(|| panic!("actual caption AT node")).1.clone();
    let bounds = caption_node.bounds().unwrap_or_else(|| panic!("actual caption AT bounds"));
    let caption_at = egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32));
    assert_eq!(caption_node.role(), egui::accesskit::Role::Label);
    assert_eq!(caption_node.value(), Some(caption));
    assert!(
        (caption_widget.rect.size() - natural_size).length() <= 1.0,
        "natural text hit, not whole lane: {:?} {natural_size:?}",
        caption_widget.rect
    );
    assert_eq!(caption_at, caption_widget.rect, "actual Label bounds correspond to AT");
    assert!(surface.rect.contains_rect(caption_widget.interact_rect) && !caption_widget.interact_rect.intersects(launch));
    assert!(
        (caption_widget.rect.center().x - surface.rect.center().x).abs() <= 1.0 && (caption_widget.rect.center().y - launch.center().y).abs() <= 1.0
    );
    assert!(
        (caption_rect.center().x - surface.rect.center().x).abs() <= 2.0
            && caption_rect.bottom() <= surface.rect.bottom()
            && caption_rect.top() >= rects[12].bottom(),
        "actual centered caption {caption_rect:?} group {:?}",
        surface.rect
    );
    assert!(!caption_rect.intersects(launch), "actual caption disjoint launcher");
    println!(
        "BALANCED_PARAGRAPH_MATRIX width={width} scale={scale} original={original} row={} old_group={} measured={measured} actual={:?} caption={caption_rect:?} launch={launch:?}",
        page.row, page.widths[para_idx], surface.rect
    );
    (true, original, width - page.row)
}

#[test]
fn balanced_paragraph_geometry_threshold_all_fit_matrix() {
    let dir = TestDir::new("balanced-paragraph-geometry-matrix");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-balanced.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    doc.zoom_preset = None;
    doc.zoom = 1.0;
    let before = status_input_trace(&trace);
    let mut profiles = 0;
    for lang in ["en", "vi"] {
        for theme_name in ["white", "black"] {
            for scale in [1.0, 1.25] {
                assert!(i18n::set_language(lang));
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), true);
                let mut time = 0.;
                let wide = balanced_paragraph_matrix_frame(&ctx, doc, &menu, &mut time, 3200., 1032., scale);
                let (balanced, total, offset) = balanced_paragraph_actual_geometry(&ctx, doc, &wide, 3200., 1032., scale, theme_name);
                assert!(balanced);
                profiles += 1;
                let threshold = total + offset;
                // Both sides of the original actual all-fit threshold and all supported
                // sample sizes; never derive compact threshold from recovered width.
                for (width, height) in [
                    (640., 480.),
                    (900., 600.),
                    (1100., 800.),
                    (1366., 768.),
                    (1920., 1032.),
                    ((threshold - 2.0).floor(), 1032.),
                    ((threshold + 2.0).ceil(), 1032.),
                ] {
                    let out = balanced_paragraph_matrix_frame(&ctx, doc, &menu, &mut time, width, height, scale);
                    let (actual, t, off) = balanced_paragraph_actual_geometry(&ctx, doc, &out, width, height, scale, theme_name);
                    assert!((t - total).abs() <= 0.05 && (off - offset).abs() <= 0.05, "original measured threshold unchanged with width");
                    assert_eq!(actual, width > threshold, "actual baseline all-fit-only alternate");
                    // A smaller measured Clipboard group can now fit Vietnamese at
                    // 1920px. The real measured threshold above, including probes on
                    // both sides, remains the source of truth for adaptive routing.
                    profiles += 1;
                }
            }
        }
    }
    assert_eq!(profiles, 64);
    assert_eq!(status_input_trace(&trace), before, "inert measure/layout cannot dispatch fake backend actions");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    println!("BALANCED_PARAGRAPH actual geometry/threshold profiles={profiles}");
}

#[test]
fn balanced_paragraph_retired_popup_epoch_stale_actions() {
    let dir = TestDir::new("balanced-paragraph-retired-popup");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-balanced.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (old_combo, _) = wide_para_combo(&ctx, doc, &tree);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(old_combo.accesskit_id(), egui::accesskit::Action::Click)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (old_option, _, _) = wide_para_popup_node(&ctx, old_combo, &tree, "Double");
    let old_surface = wide_para_route(&ctx, doc).surface.unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert!(old_surface.balanced_scope.is_some() && old_surface.popup_leaves.iter().any(|id| id.accesskit_id() == old_option));
    let before = status_input_trace(&trace);
    // Old actual option Focus and Click on the retiring frame. Verify delivery
    // and life-cycle, not only phase setup.
    time += 0.045;
    let mut delivered = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
            time: Some(time),
            events: vec![dux1a_at(old_option, egui::accesskit::Action::Focus), dux1a_at(old_option, egui::accesskit::Action::Click)],
            ..Default::default()
        },
        |ui| {
            let raw = ui.input(|i| i.events.clone());
            delivered.push(raw.iter().filter(|e| matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old_option)).count());
            let _ = show_document(doc, ui, &menu);
        },
    );
    out.textures_delta.clear();
    assert!(delivered.contains(&2), "actual retired option Focus+Click delivered together");
    assert_eq!(doc.format.line_spacing, LineSpacing::Single);
    assert!(!egui::ComboBox::is_open(&ctx, old_combo));
    assert!(wide_para_route(&ctx, doc).surface.is_none());
    assert_eq!(status_input_trace(&trace), before);
    status_input_click(&ctx, doc, &menu, 640., &mut time, egui::pos2(320., 300.));
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
    let canvas =
        tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert_eq!(tree.focus, canvas.0, "actual fresh canvas focus after retirement");
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(
        &ctx,
        doc,
        &menu,
        1920.,
        &mut time,
        vec![
            dux1a_at(old_option, egui::accesskit::Action::Focus),
            dux1a_at(old_option, egui::accesskit::Action::Click),
            dux1a_at(old_combo.accesskit_id(), egui::accesskit::Action::Click),
        ],
    );
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (new_combo, _) = wide_para_combo(&ctx, doc, &tree);
    let current = wide_para_route(&ctx, doc).surface.unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert_ne!(current.balanced_scope, old_surface.balanced_scope);
    assert_ne!(new_combo, old_combo);
    let canvas =
        tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert_eq!(tree.focus, canvas.0, "stale retired popup/chooser cannot steal actual canvas focus");
    assert!(!egui::ComboBox::is_open(&ctx, new_combo));
    assert_eq!(doc.format.line_spacing, LineSpacing::Single);
    assert_eq!(status_input_trace(&trace), before);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(new_combo.accesskit_id(), egui::accesskit::Action::Click)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let (new_option, _, _) = wide_para_popup_node(&ctx, new_combo, &tree, "Double");
    assert_ne!(new_option, old_option);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(new_option, egui::accesskit::Action::Click)]);
    let _ = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert_eq!(doc.format.line_spacing, LineSpacing::Double);
    assert!(!egui::ComboBox::is_open(&ctx, new_combo));
    let rows = wide_para_trace_observe(&trace, before.len(), "balanced-fresh-new-epoch-picker");
    assert_eq!(wide_para_command_count(&rows, LineSpacing::Double.command()), 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}

#[test]
fn balanced_paragraph_screen_reader_caption_retired_focus() {
    let dir = TestDir::new("balanced-paragraph-reader-caption");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("synthetic-balanced.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    ctx.options_mut(|o| o.screen_reader = true);
    let mut time = 0.;
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let old = wide_para_route(&ctx, doc)
        .surface
        .unwrap_or_else(|| panic!("actual required geometry/focus fixture"))
        .balanced_caption
        .unwrap_or_else(|| panic!("actual balanced caption ID"));
    let old_node =
        tree.nodes.iter().find(|(id, _)| *id == old.accesskit_id()).unwrap_or_else(|| panic!("actual required geometry/focus fixture")).1.clone();
    println!(
        "BALANCED_READER_CAPTION role={:?} label={:?} value={:?} focus={} click={}",
        old_node.role(),
        old_node.label(),
        old_node.value(),
        old_node.supports_action(egui::accesskit::Action::Focus),
        old_node.supports_action(egui::accesskit::Action::Click)
    );
    // Exact baseline5d and candidate comparative probes found the same
    // inherited selectable Label semantics: focusable text, Click/Drag for
    // selection, and actual delivered Click never invokes backend actions.
    assert_eq!(old_node.role(), egui::accesskit::Role::Label);
    assert_eq!(old_node.value(), Some("Paragraph"));
    assert!(old_node.supports_action(egui::accesskit::Action::Focus));
    assert!(old_node.supports_action(egui::accesskit::Action::Click));
    let old_widget = ctx.widget_rect_last_pass(old).unwrap_or_else(|| panic!("actual caption widget"));
    assert!(
        old_widget.sense.is_focusable() && old_widget.sense.senses_click() && old_widget.sense.senses_drag(),
        "actual legacy selectable caption sense"
    );
    assert!(
        (old_widget.rect.width() - 53.8).abs() <= 1.0 && (old_widget.rect.height() - 13.0).abs() <= 1.0,
        "measured EN actual natural hit size, not broad lane: {:?}",
        old_widget.rect
    );
    let before = status_input_trace(&trace);
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(old.accesskit_id(), egui::accesskit::Action::Focus)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert_eq!(tree.focus, old.accesskit_id(), "genuine prior screen-reader caption focus");
    assert_eq!(status_input_trace(&trace), before);
    time += 0.045;
    let mut click_receipt = Vec::new();
    let mut click_out=ctx.run_ui(egui::RawInput {screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1920.,1032.))),time:Some(time),events:vec![dux1a_at(old.accesskit_id(),egui::accesskit::Action::Click)],..Default::default()},|ui|{
        let actual=ui.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old.accesskit_id()&&r.action==egui::accesskit::Action::Click)));
        let _=show_document(doc,ui,&menu);
        click_receipt.push((actual,ui.ctx().read_response(old).is_some_and(|response|response.clicked())));
    });
    click_out.textures_delta.clear();
    assert!(click_receipt.iter().any(|(delivered, clicked)| *delivered && *clicked), "actual inherited selectable caption Click");
    println!("BALANCED_READER_CAPTION_CLICK {click_receipt:?}");
    assert_eq!(status_input_trace(&trace), before, "caption selectable click must not send backend input/command");
    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(old.accesskit_id(), egui::accesskit::Action::Focus)]);
    assert!(wide_para_route(&ctx, doc).surface.is_none());
    status_input_click(&ctx, doc, &menu, 640., &mut time, egui::pos2(320., 300.));
    let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
    let canvas =
        tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert_eq!(tree.focus, canvas.0);
    let before = status_input_trace(&trace);
    time += 0.045;
    let mut delivered = false;
    let mut out=ctx.run_ui(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1920.,1032.))),time:Some(time),events:vec![dux1a_at(old.accesskit_id(),egui::accesskit::Action::Focus)],..Default::default()},|ui|{
        delivered|=ui.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::AccessKitActionRequest(r) if r.target_node==old.accesskit_id()&&r.action==egui::accesskit::Action::Focus)));
        let _=show_document(doc,ui,&menu);
    });
    out.textures_delta.clear();
    assert!(delivered, "actual retired caption Focus request delivered");
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    let canvas =
        tree.nodes.iter().find(|(_, n)| n.label() == Some("Document canvas")).unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert_eq!(tree.focus, canvas.0, "old caption cannot steal current real canvas focus");
    let fresh = wide_para_route(&ctx, doc)
        .surface
        .unwrap_or_else(|| panic!("actual required geometry/focus fixture"))
        .balanced_caption
        .unwrap_or_else(|| panic!("actual required geometry/focus fixture"));
    assert_ne!(fresh, old, "never reuse retired balanced caption epoch");
    let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(fresh.accesskit_id(), egui::accesskit::Action::Focus)]);
    let (tree, _, _) = wide_para_snapshot(&ctx, doc, &menu, &mut time);
    assert_eq!(tree.focus, fresh.accesskit_id(), "valid current caption remains screen-reader focusable");
    assert_eq!(status_input_trace(&trace), before, "caption focus never invokes document action");
    assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
}


#[test]
fn line_spacing_actual_icon_dropdown_geometry_semantics_and_all_choices() {
    let dir=TestDir::new("line-spacing-role");let (config,trace)=status_input_trace_config(&dir);
    let mut ws=Workspace::new(None,Some(config));
    // Fake source_bytes() is intentionally not a valid recovery package.
    // This long geometry matrix must not depend on the wall-clock AutoSave timer.
    ws.prefs.lock().unwrap_or_else(|poison|poison.into_inner()).autosave=false;
    let source=dir.user_doc("line-spacing.odt",source_bytes());
    let id=ws.open_path_from_root(&source).unwrap_or_else(|e|panic!("{e}"));let menu=ws.window_menu();let doc=ws.windows.get_mut(id).unwrap_or_else(||panic!("doc"));
    assert!(!doc.autosave_enabled());
    let paragraph_index=ribbon_entries(RibbonTab::Home).iter().position(|entry|entry.label()=="Paragraph").unwrap_or_else(||panic!("paragraph"));
    for lang in ["en","vi"] {assert!(i18n::set_language(lang));for theme_name in ["white","black"] {for scale in [1.,1.25] {let ctx=dux1a_context();theme::apply_preference(&ctx,Some(theme_name),true);ctx.set_pixels_per_point(scale);let mut time=0.;for width in [640.,900.,1100.,1920.] {
        let mut tree=dux1b_settled_tree(&ctx,doc,&menu,width,&mut time);
        for _ in 0..8 {
            let page=ctx.data(|d|d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(||panic!("actual page"));
            if page.range.contains(&paragraph_index){break;}
            let (next,_)=dux1b_named_node(&tree,"More ribbon groups").unwrap_or_else(||panic!("actual pager"));
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![dux1a_at(next,egui::accesskit::Action::Click)]);
            tree=dux1b_settled_tree(&ctx,doc,&menu,width,&mut time);
        }
        let page=ctx.data(|d|d.get_temp::<RibbonPage>(ribbon_page_id(doc))).unwrap_or_else(||panic!("actual page"));
        let combo=page.combos.iter().copied().find(|combo|tree.nodes.iter().any(|(id,node)|*id==combo.accesskit_id()&&node.role()==egui::accesskit::Role::ComboBox&&node.label()==Some(i18n::t("Line spacing"))&&node.value()==Some(doc.format.line_spacing.label()))).unwrap_or_else(||panic!("line spacing {lang}/{theme_name}/{scale}/{width}"));
        let hit=ctx.widget_rect_last_pass(combo).unwrap_or_else(||panic!("actual combo hit")).interact_rect;
        assert!((hit.width()-38.).abs()<=2.&&hit.height()>=24.-0.05,"actual small role {hit:?}");
        // Independently enumerate the Word reference order, not the registry
        // (which is the implementation). Verify actual AT roles and bounds
        // even on compact pages where the wide observed route is absent.
        let reference_rows = [
            [CommandId::Bullet, CommandId::Numbering, CommandId::MultilevelList, CommandId::IndentDecrease, CommandId::IndentIncrease, CommandId::Sort, CommandId::FormattingMarks],
            [CommandId::AlignLeft, CommandId::AlignCenter, CommandId::AlignRight, CommandId::AlignJustify, CommandId::LineSpacing, CommandId::Shading, CommandId::Borders],
        ];
        let actual_rows = reference_rows.map(|commands| commands.map(|command| {
            if command == CommandId::LineSpacing { return hit; }
            let label=i18n::t(command_spec(command).label);
            let matches=tree.nodes.iter().filter(|(_,node)|node.role()==egui::accesskit::Role::Button&&node.label()==Some(label)).collect::<Vec<_>>();
            assert_eq!(matches.len(),1,"one actual control {label}: {lang}/{theme_name}/{scale}/{width}");
            let node=&matches[0].1;
            assert_eq!(node.is_disabled(),!matches!(command_availability(command,CommandState::for_document(doc)),Availability::Enabled));
            let b=node.bounds().unwrap_or_else(||panic!("actual {label} bounds"));
            let rect=egui::Rect::from_min_max(egui::pos2(b.x0 as f32,b.y0 as f32),egui::pos2(b.x1 as f32,b.y1 as f32));
            assert!(rect.width()>=24.-0.05&&rect.height()>=24.-0.05&&rect.left()>=0.&&rect.right()<=width,"actual unclipped {label} target {rect:?}");
            rect
        }));
        for row in actual_rows {
            assert!(row.windows(2).all(|pair|pair[0].right()<=pair[1].left()&&(pair[0].center().y-pair[1].center().y).abs()<=2.),"actual reference row {row:?}");
        }
        assert!(actual_rows[0].iter().all(|rect|rect.bottom()<actual_rows[1][0].top()),"two distinct actual rows {actual_rows:?}");
        let launcher=tree.nodes.iter().filter(|(_,node)|node.role()==egui::accesskit::Role::Button&&node.label()==Some(i18n::t("Paragraph dialog launcher"))).collect::<Vec<_>>();
        assert_eq!(launcher.len(),1,"one real launcher");
        let launcher_id=launcher[0].0;
        let launch_bounds=launcher[0].1.bounds().unwrap_or_else(||panic!("actual launcher bounds"));
        let caption=tree.nodes.iter().filter(|(_,node)|node.role()==egui::accesskit::Role::Label&&node.value()==Some(i18n::t("Paragraph"))).collect::<Vec<_>>();
        assert_eq!(caption.len(),1,"one actual centered caption");
        let caption_bounds=caption[0].1.bounds().unwrap_or_else(||panic!("actual caption bounds"));
        let group_left=actual_rows[0][0].left().min(actual_rows[1][0].left());
        assert!(((caption_bounds.x0+caption_bounds.x1)/2. - (group_left as f64+launch_bounds.x1)/2.).abs()<=1.5);
        assert!(caption_bounds.x1<launch_bounds.x0&&caption_bounds.y0>=actual_rows[1][0].bottom() as f64);
        assert!(!tree.nodes.iter().any(|(_,node)|node.role()==egui::accesskit::Role::Button&&node.label()==Some(i18n::t(command_spec(CommandId::ParagraphDialog).label))),"no duplicate dialog ribbon icon");
        let before=status_input_trace(&trace);
        let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![dux1a_at(combo.accesskit_id(),egui::accesskit::Action::Click)]);
        tree=dux1b_settled_tree(&ctx,doc,&menu,width,&mut time);
        let mut rows=Vec::new();
        for spacing in LineSpacing::ALL {
            let (option,_,popup)=wide_para_popup_node(&ctx,combo,&tree,spacing.label());
            let node=tree.nodes.iter().find(|(id,_)|*id==option).unwrap_or_else(||panic!("option")).1.clone();
            let b=node.bounds().unwrap_or_else(||panic!("option bounds"));let rect=egui::Rect::from_min_max(egui::pos2(b.x0 as f32,b.y0 as f32),egui::pos2(b.x1 as f32,b.y1 as f32));
            assert!(popup.contains_rect(rect)&&rect.width()>=120.&&rect.height()>=25.,"actual row {rect:?} popup {popup:?}");
            assert_eq!(node.is_selected(),Some(spacing==doc.format.line_spacing));
            rows.push(rect);
        }
        assert!(rows.windows(2).all(|pair|pair[0].bottom()<=pair[1].top()+0.05));
        // Every one of the four existing options is actually selected in the
        // EN/White/100% matrix at each width; other cases test open/dismiss.
        if lang=="en"&&theme_name=="white"&&scale==1.0 {
            let spacing=match width as i32 {640=>LineSpacing::OneAndFifteen,900=>LineSpacing::OneAndHalf,1100=>LineSpacing::Double,_=>LineSpacing::Single};
            let (option,_,_)=wide_para_popup_node(&ctx,combo,&tree,spacing.label());
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![dux1a_at(option,egui::accesskit::Action::Click)]);
            assert_eq!(doc.format.line_spacing,spacing);
            let rows=wide_para_trace_observe(&trace,before.len(),"actual-small-spacing-choice");
            assert_eq!(wide_para_command_count(&rows,spacing.command()),1);
            assert!(rows.iter().all(|row|!row.starts_with("key|")&&!row.starts_with("ext_text_input|")&&!row.starts_with("mouse|")));
        } else {
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![status_input_key(egui::Key::Escape,true,egui::Modifiers::NONE)]);
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![status_input_key(egui::Key::Escape,false,egui::Modifiers::NONE)]);
            assert_eq!(status_input_trace(&trace),before);
        }
        assert!(!egui::ComboBox::is_open(&ctx,combo));
        if lang=="en"&&theme_name=="white"&&scale==1.0 {
            let before=status_input_trace(&trace);
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![dux1a_at(launcher_id,egui::accesskit::Action::Click)]);
            let _=dux1b_settled_tree(&ctx,doc,&menu,width,&mut time);
            assert!(doc.paragraph_dialog,"real launcher opens dialog at {width}");
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![status_input_key(egui::Key::Escape,true,egui::Modifiers::NONE)]);
            let _=dux1b_frame(&ctx,doc,&menu,width,&mut time,vec![status_input_key(egui::Key::Escape,false,egui::Modifiers::NONE)]);
            assert!(!doc.paragraph_dialog,"real Escape closes dialog at {width}");
            assert_eq!(status_input_trace(&trace),before,"launcher and Escape do not leak raw editor events");
        }
    }}}}
    assert!(doc.dialog.is_none()&&!doc.recovery_draft_exists());
    assert!(!fs::read_to_string(&trace).unwrap_or_else(|e|panic!("{e}")).lines().any(|line|line.starts_with("save|")),"geometry fixture must not request persistence");
    let _=i18n::set_language("en");assert_eq!(fs::read(&source).unwrap_or_else(|e|panic!("source: {e}")),source_bytes());
}
