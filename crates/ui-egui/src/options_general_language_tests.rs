fn options_form_members(tree: &egui::accesskit::TreeUpdate) -> Option<std::collections::HashSet<egui::accesskit::NodeId>> {
    let roots = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Dialog && node.label() == Some(i18n::t("Options")))
        .map(|(id, _)| *id)
        .collect::<Vec<_>>();
    if roots.is_empty() {
        return None;
    }
    assert_eq!(roots.len(), 1, "one actual Options modal");
    let mut todo = roots;
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = todo.pop() {
        if seen.insert(id)
            && let Some((_, node)) = tree.nodes.iter().find(|(node_id, _)| *node_id == id)
        {
            todo.extend(node.children());
        }
    }
    Some(seen)
}

fn options_form_node(
    tree: &egui::accesskit::TreeUpdate,
    label: &str,
    role: egui::accesskit::Role,
) -> (egui::accesskit::NodeId, egui::Rect, bool, bool) {
    let members = options_form_members(tree);
    let found = tree
        .nodes
        .iter()
        .filter_map(|(id, node)| {
            if members.as_ref().is_some_and(|members| !members.contains(id)) || node.role() != role {
                return None;
            }
            let labelled =
                node.labelled_by().iter().any(|label_id| tree.nodes.iter().any(|(nid, n)| nid == label_id && n.label().or(n.value()) == Some(label)));
            if node.label() != Some(label) && !labelled {
                return None;
            }
            let b = node.bounds()?;
            let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            Some((*id, rect, node.is_disabled(), node.toggled() == Some(egui::accesskit::Toggled::True) || node.is_selected() == Some(true)))
        })
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "unique actual Options {role:?} {label}: {found:?}");
    found[0]
}

fn options_form_text_shapes(output: &egui::FullOutput, label: &str) -> Vec<(egui::Rect, egui::Rect, egui::Rect)> {
    fn find(shape: &egui::Shape, clip: egui::Rect, label: &str, found: &mut Vec<(egui::Rect, egui::Rect, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text().trim() == label => {
                let ink = t.visual_bounding_rect();
                if clip.expand(0.5).contains_rect(ink) {
                    found.push((ink, t.galley.rect.translate(t.pos.to_vec2()), clip));
                }
            }
            egui::Shape::Vec(children) => {
                for child in children {
                    find(child, clip, label, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for shape in &output.shapes {
        find(&shape.shape, shape.clip_rect, label, &mut found);
    }
    found
}

fn options_form_body_clip(output: &egui::FullOutput, labels: &[&'static str]) -> egui::Rect {
    // Craft labelled controls have a tight label-local clip; it is not
    // the scroll body's paint/scroll viewport. Select the broad actual
    // clip shared by the section labels, not the first visible text chip.
    labels
        .iter()
        .flat_map(|label| options_form_text_shapes(output, i18n::t(label)))
        .map(|(_, _, clip)| clip)
        .filter(|clip| clip.height() >= 160. && clip.is_positive())
        .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
        .unwrap_or_else(|| panic!("actual painted General body clip"))
}

// The pinned labelled Checkbox independently paints its logical label
// line (not the mark-only AT leaf). Glyph mesh positions are raster-snapped;
// the final glyph can extend less than one physical pixel past that logical
// edge. Check the exact visible line and tightly bounded mesh overhang, not
// relaxed clipping for any other field or arbitrary text.
fn options_paper_label_visible(output: &egui::FullOutput, mark: egui::Rect, body: egui::Rect) -> bool {
    fn find(shape: &egui::Shape, clip: egui::Rect, mark: egui::Rect, body: egui::Rect, pixel: f32) -> bool {
        match shape {
            egui::Shape::Text(text) if text.galley.text().trim() == i18n::t("Never change the document page color") => {
                let ink = text.visual_bounding_rect();
                let line = text.galley.rect.translate(text.pos.to_vec2());
                line.is_positive()
                    && body.contains_rect(line)
                    && body.contains_rect(ink)
                    && clip.expand(0.001).contains_rect(line)
                    && clip.expand(0.001).contains_rect(ink.intersect(line))
                    && ink.left() >= clip.left() - 0.001
                    && ink.top() >= clip.top() - 0.001
                    && ink.bottom() <= clip.bottom() + 0.001
                    && ink.right() <= clip.right() + pixel + 0.001
                    && line.left() >= mark.right()
                    && line.left() - mark.right() <= 8.
                    && (line.center().y - mark.center().y).abs() <= 1.5
            }
            egui::Shape::Vec(children) => children.iter().any(|child| find(child, clip, mark, body, pixel)),
            _ => false,
        }
    }
    output.shapes.iter().any(|shape| find(&shape.shape, shape.clip_rect, mark, body, 1. / output.pixels_per_point))
}

fn options_form_settle(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    dims: egui::Vec2,
    scale: f32,
    time: &mut f64,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = status_geometry_frame(ctx, doc, menu, dims, scale, time, vec![]);
    }
    status_geometry_frame(ctx, doc, menu, dims, scale, time, vec![])
}

// Acceptance explicitly republishes saved theme/language styles/fonts.
// Keep the shared status_geometry_frame's global-style invariance for all
// staged edits and Cancel; only the genuine OK frame takes this local route.
fn options_form_acceptance_frame(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    dims: egui::Vec2,
    scale: f32,
    time: &mut f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    *time += 0.045;
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, dims)),
        time: Some(*time),
        events,
        ..Default::default()
    };
    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root viewport")).native_pixels_per_point = Some(scale);
    let mut output = ctx.run_ui(input, |ui| { let _ = show_document(doc, ui, menu); });
    assert_eq!(output.pixels_per_point, scale, "actual native-pixel scale");
    assert_eq!(ctx.input(|i| i.content_rect().size()), dims, "actual logical viewport");
    output.textures_delta.clear();
    output
}

fn general_scroll_to_visible_appearance(
    ctx: &egui::Context,
    doc: &mut DocumentWindow,
    menu: &WindowMenu,
    dims: egui::Vec2,
    scale: f32,
    time: &mut f64,
    require_fixed_value_paint: bool,
) -> egui::FullOutput {
    use egui::accesskit::Role;
    let mut output = options_form_settle(ctx, doc, menu, dims, scale, time);
    let before = options_form_node(output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree")), i18n::t("OK"), Role::Button).1;
    let fixed_values = [
        ("ScreenTip style:", Role::ComboBox, "Show feature descriptions in ScreenTips"),
        ("User name:", Role::TextInput, "PHO Docs"),
        ("Initials:", Role::TextInput, "PD"),
    ];
    let mut fixed_painted = [false; 3];
    for _ in 0..9 {
        let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        let theme = options_form_node(tree, i18n::t("Office Theme:"), Role::ComboBox).1;
        let paper = options_form_node(tree, i18n::t("Never change the document page color"), Role::CheckBox).1;
        let footer = options_form_node(tree, i18n::t("OK"), Role::Button).1;
        assert_eq!(footer, before, "actual pinned footer through body scroll");
        let body = options_form_body_clip(
            &output,
            &[
                "General options for working with PHO Docs.",
                "User Interface options",
                "When using multiple displays",
                "Optimize for best appearance",
                "Show Mini Toolbar on selection",
                "Enable Live Preview",
                "ScreenTip style:",
                "Personalize your copy of PHO Docs",
                "User name:",
                "Initials:",
                "Office Background:",
                "Office Theme:",
                "Privacy Settings",
                "Start up options",
                "Local-first prototype: document processing runs through the bundled LibreOfficeKit core; no network access, accounts or automatic macros.",
            ],
        );
        if require_fixed_value_paint {
            for (index, (label, role, value)) in fixed_values.iter().enumerate() {
                let field = options_form_node(tree, i18n::t(label), *role);
                assert!(field.2, "fixed field must remain genuinely disabled: {label}");
                if body.expand(0.5).contains_rect(field.1) {
                    fixed_painted[index] |= options_form_text_shapes(&output, i18n::t(value)).iter().any(|(ink, galley, clip)| {
                        field.1.contains_rect(*ink)
                            && clip.contains_rect(*ink)
                            && field.1.expand(0.5).contains_rect(*galley)
                            && (galley.center().y - field.1.center().y).abs() <= 1.5
                    });
                }
            }
        }
        if body.expand(0.5).contains_rect(theme)
            && paper.bottom() < footer.top()
            && body.expand(0.5).contains_rect(paper)
            && options_paper_label_visible(&output, paper, body)
        {
            if require_fixed_value_paint {
                assert_eq!(
                    fixed_painted,
                    [true; 3],
                    "actual complete centered ScreenTip/identity text during body scroll: {fixed_values:?} at {dims:?}/{scale}"
                );
            }
            return output;
        }
        // Scroll only inside an actually painted local body clip, not an
        // un-clipped accessibility coordinate or the underlying editor.
        let visible = body.intersect(egui::Rect::from_min_size(egui::Pos2::ZERO, dims));
        // The modal body clip spans the rail too. The actual paper mark's
        // x identifies the content lane even before its y becomes visible.
        let anchor = egui::pos2((paper.left() + visible.right()) / 2., visible.center().y);
        assert!(visible.contains(anchor) && anchor.x > paper.left());
        let _ = status_geometry_frame(
            ctx,
            doc,
            menu,
            dims,
            scale,
            time,
            vec![
                egui::Event::PointerMoved(anchor),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -100.),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                },
            ],
        );
        output = options_form_settle(ctx, doc, menu, dims, scale, time);
    }
    panic!("compact actual Theme and paper option must be reachable")
}

#[test]
fn general_options_actual_aligned_compact_roles_and_disabled_truth() {
    use egui::accesskit::Role;
    let dir = TestDir::new("general-reference");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("general.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    let before = status_input_trace(&trace);
    for lang in ["en", "vi"] {
        assert!(i18n::set_language(lang));
        for chrome in ["white", "black"] {
            doc.prefs.lock().unwrap_or_else(|e| e.into_inner()).theme = Some(chrome.to_owned());
            for scale in [1., 1.25] {
                for (width, height) in [(640., 480.), (1100., 800.), (1920., 1032.)] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(chrome), true);
                    let dims = egui::vec2(width, height);
                    let mut time = 0.;
                    doc.open_options_dialog();
                    doc.options_page = OptionsPage::General;
                    let output = options_form_settle(&ctx, doc, &menu, dims, scale, &mut time);
                    let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                    let name = options_form_node(tree, i18n::t("User name:"), Role::TextInput);
                    let initials = options_form_node(tree, i18n::t("Initials:"), Role::TextInput);
                    let background = options_form_node(tree, i18n::t("Office Background:"), Role::ComboBox);
                    let theme = options_form_node(tree, i18n::t("Office Theme:"), Role::ComboBox);
                    let screen = options_form_node(tree, i18n::t("ScreenTip style:"), Role::ComboBox);
                    assert!(name.2 && initials.2 && background.2 && screen.2 && !theme.2);
                    for (_, rect, _, _) in [name, initials, background, theme] {
                        assert!(
                            (rect.left() - name.1.left()).abs() <= 1.,
                            "actual aligned column {lang}/{chrome}/{scale}/{width}: {rect:?}/{:?}",
                            name.1
                        );
                        assert!((rect.height() - 22.).abs() <= 1. && rect.left() > 0. && rect.right() < width);
                    }
                    assert!((screen.1.left() - name.1.left()).abs() <= 1. && screen.1.right() < width);
                    assert!(if width >= 1100. { (screen.1.height() - 22.).abs() <= 1. } else { (22.0..=38.).contains(&screen.1.height()) });
                    assert!(
                        (name.1.width() - 224.).abs() <= 1.
                            && (initials.1.width() - 70.).abs() <= 1.
                            && background.1.width() >= 126.
                            && theme.1.width() >= 126.
                    );
                    let appearance = options_form_node(tree, i18n::t("Optimize for best appearance"), Role::RadioButton);
                    let compatibility =
                        options_form_node(tree, i18n::t("Optimize for compatibility (application restart required)"), Role::RadioButton);
                    let mini = options_form_node(tree, i18n::t("Show Mini Toolbar on selection"), Role::CheckBox);
                    let paper = options_form_node(tree, i18n::t("Never change the document page color"), Role::CheckBox);
                    assert!(appearance.2 && compatibility.2 && mini.2 && !paper.2 && paper.3);
                    assert!(appearance.1.top() < compatibility.1.top() && compatibility.1.bottom() < mini.1.top());
                    let ok = options_form_node(tree, i18n::t("OK"), Role::Button).1;
                    let cancel = options_form_node(tree, i18n::t("Cancel"), Role::Button).1;
                    assert_eq!(ok.size(), egui::vec2(74., 24.));
                    assert_eq!(cancel.size(), ok.size());
                    assert!(ok.bottom() < height && cancel.bottom() < height);
                    if width >= 1100. {
                        assert!((theme.1.center().y - paper.1.center().y).abs() <= 2. && theme.1.right() < paper.1.left());
                    }
                    let output = general_scroll_to_visible_appearance(&ctx, doc, &menu, dims, scale, &mut time, true);
                    let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                    let curr = options_form_node(tree, i18n::t("Office Theme:"), Role::ComboBox).1;
                    let label = if chrome == "black" { i18n::t("Black") } else { i18n::t("White") };
                    assert!(
                        options_form_text_shapes(&output, label)
                            .iter()
                            .any(|(ink, _, clip)| curr.expand(0.5).contains_rect(*ink) && clip.contains_rect(*ink)),
                        "actual selected Theme text painted unclipped"
                    );
                    doc.cancel_options_dialog();
                }
            }
        }
    }
    assert!(i18n::set_language("en"));
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn general_options_actual_checkbox_staged_cancel_commit_and_competing_footer() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("general-live");
    let (config, trace) = status_input_trace_config(&dir);
    let state_root = config.state_root.clone();
    let original = UiPreferences { theme: Some("white".to_owned()), ..UiPreferences::default() };
    state::save_preferences(&state_root, &original).unwrap_or_else(|e| panic!("{e}"));
    let prefs_file = state_root.join("pho-docs/ui/preferences.txt");
    let original_bytes = fs::read(&prefs_file).unwrap_or_default();
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("general.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let dims = egui::vec2(640., 480.);
    let mut time = 0.;
    let before = status_input_trace(&trace);
    for accept in [false, true] {
        doc.open_options_dialog();
        doc.options_page = OptionsPage::General;
        let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        let disabled = options_form_node(tree, i18n::t("Optimize for compatibility (application restart required)"), Role::RadioButton);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(disabled.0, Action::Click)]);
        assert_eq!(doc.options_draft.as_ref(), Some(&original));
        let out = general_scroll_to_visible_appearance(&ctx, doc, &menu, dims, 1.25, &mut time, false);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        let theme = options_form_node(tree, i18n::t("Office Theme:"), Role::ComboBox);
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(theme.0, Action::Focus)]);
        let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        assert_eq!(tree.focus, theme.0);
        assert!(
            tree.nodes.iter().any(|(id, n)| *id == theme.0 && n.supports_action(Action::Click) && !n.is_disabled()),
            "actual supported Theme ComboBox; modal popup native proof separate"
        );
        let paper = options_form_node(tree, i18n::t("Never change the document page color"), Role::CheckBox);
        if accept {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(paper.0, Action::Focus)]);
            let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
            assert_eq!(out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree")).focus, paper.0);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dims,
                1.25,
                &mut time,
                vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".into())],
            );
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dims,
                1.25,
                &mut time,
                vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)],
            );
        } else {
            let point = paper.1.center();
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dims,
                1.25,
                &mut time,
                vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
            );
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![status_input_button(point, false)]);
        }
        assert!(doc.options_draft.as_ref().is_some_and(|draft| !draft.never_change_page_color));
        assert_eq!(*doc.prefs.lock().unwrap_or_else(|e| e.into_inner()), original);
        assert_eq!(fs::read(&prefs_file).unwrap_or_default(), original_bytes);
        assert_eq!(theme::active_theme(&ctx), theme::ThemeChoice::White);
        let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        let footer = options_form_node(tree, i18n::t(if accept { "OK" } else { "Cancel" }), Role::Button).0;
        if accept {
            let _ = options_form_acceptance_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(footer, Action::Click)]);
        } else {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(footer, Action::Click)]);
        }
        assert!(!doc.options_dialog);
        if !accept {
            assert_eq!(fs::read(&prefs_file).unwrap_or_default(), original_bytes);
        }
    }
    let saved = state::load_preferences(&state_root);
    assert_eq!(saved.theme.as_deref(), Some("white"));
    assert!(!saved.never_change_page_color);
    // Competing actual paper and OK receipts cannot publish an unseen new
    // draft choice. Existing previously accepted preference remains intact.
    let saved_bytes = fs::read(&prefs_file).unwrap_or_default();
    doc.open_options_dialog();
    doc.options_page = OptionsPage::General;
    let out = general_scroll_to_visible_appearance(&ctx, doc, &menu, dims, 1.25, &mut time, false);
    let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
    let paper = options_form_node(tree, i18n::t("Never change the document page color"), Role::CheckBox).0;
    let ok = options_form_node(tree, i18n::t("OK"), Role::Button).0;
    for reverse in [false, true] {
        let theme = options_form_node(tree, i18n::t("Office Theme:"), Role::ComboBox).0;
        let mut events = vec![dux1a_at(paper, Action::Click), dux1a_at(theme, Action::Focus)];
        if reverse {
            events.reverse();
        }
        let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, events);
        assert_eq!(doc.options_draft.as_ref(), Some(&saved));
        assert_eq!(fs::read(&prefs_file).unwrap_or_default(), saved_bytes);
    }
    let _ = status_geometry_frame(
        &ctx, doc, &menu, dims, 1.25, &mut time,
        vec![dux1a_at(paper, Action::Click), dux1a_at(paper, Action::Click)],
    );
    assert_eq!(doc.options_draft.as_ref(), Some(&saved));
    assert_eq!(fs::read(&prefs_file).unwrap_or_default(), saved_bytes);
    let _ = options_form_acceptance_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(paper, Action::Click), dux1a_at(ok, Action::Click)]);
    assert_eq!(state::load_preferences(&state_root), saved);
    assert_eq!(fs::read(&prefs_file).unwrap_or_default(), saved_bytes);
    if doc.options_dialog {
        assert_eq!(doc.options_draft.as_ref(), Some(&saved));
        doc.cancel_options_dialog();
    }
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn general_options_actual_start_theme_popup_and_immediate_persistence() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("general-start-live");
    let config = dir.config();
    let state_root = config.state_root.clone();
    let original = UiPreferences { theme: Some("white".to_owned()), ..UiPreferences::default() };
    state::save_preferences(&state_root, &original).unwrap_or_else(|e| panic!("{e}"));
    let mut ws = Workspace::new(None, Some(config));
    ws.backstage_page = BackstagePage::Options;
    ws.options_page = OptionsPage::General;
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let mut time = 0.;
    let width = 1920.;
    let tree = recent_root_tree(&ctx, &mut ws, width, &mut time);
    let theme = options_form_node(&tree, i18n::t("Office Theme:"), Role::ComboBox);
    assert!(!theme.2);
    let point = theme.1.center();
    let _ = recent_root_frame(&ctx, &mut ws, width, &mut time, vec![egui::Event::PointerMoved(point), status_input_button(point, true)]);
    let _ = recent_root_frame(&ctx, &mut ws, width, &mut time, vec![status_input_button(point, false)]);
    let tree = recent_root_tree(&ctx, &mut ws, width, &mut time);
    let labels = ["Use system setting", "White", "Dark Gray", "Black", "Colorful"];
    let mut popup_rows = Vec::new();
    for (id, node) in &tree.nodes {
        if node.role() != Role::ListBox {
            continue;
        }
        let mut todo = vec![*id];
        let mut seen = std::collections::HashSet::new();
        while let Some(child) = todo.pop() {
            if seen.insert(child)
                && let Some((_, n)) = tree.nodes.iter().find(|(id, _)| *id == child)
            {
                todo.extend(n.children());
            }
        }
        let rows = tree
            .nodes
            .iter()
            .filter(|(id, n)| {
                seen.contains(id)
                    && n.role() == Role::Button
                    && n.label().is_some_and(|label| labels.iter().any(|expected| i18n::t(expected) == label))
            })
            .collect::<Vec<_>>();
        if rows.len() == 5 {
            popup_rows.push(rows);
        }
    }
    assert_eq!(popup_rows.len(), 1, "one actual Theme popup with exactly five real existing choices");
    let rows = &popup_rows[0];
    let black = rows.iter().find(|(_, node)| node.label() == Some(i18n::t("Black"))).unwrap_or_else(|| panic!("actual Black choice")).0;
    assert_eq!(state::load_preferences(&state_root), original);
    let _ = recent_root_frame(&ctx, &mut ws, width, &mut time, vec![dux1a_at(black, Action::Click)]);
    assert_eq!(state::load_preferences(&state_root).theme.as_deref(), Some("black"));
    assert_eq!(theme::active_theme(&ctx), theme::ThemeChoice::Black);
    assert!(state::load_preferences(&state_root).never_change_page_color);
}

#[test]
fn language_options_actual_list_geometry_paint_and_states() {
    use egui::accesskit::Role;
    let dir = TestDir::new("language-reference-geometry");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("language.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    let before = status_input_trace(&trace);
    for lang in ["en", "vi"] {
        assert!(i18n::set_language(lang));
        for chrome in ["white", "black"] {
            for scale in [1., 1.25] {
                for (width, height) in [(640., 480.), (1100., 800.), (1920., 1032.)] {
                    doc.open_options_dialog();
                    doc.options_page = OptionsPage::Language;
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(chrome), true);
                    let palette = theme::Tokens::from_theme(theme::active_theme(&ctx), true, chrome == "black");
                    let dims = egui::vec2(width, height);
                    let mut time = 0.;
                    let output = options_form_settle(&ctx, doc, &menu, dims, scale, &mut time);
                    let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                    let rows = ["System", "English", "Tiếng Việt"].map(|label| options_form_node(tree, i18n::t(label), Role::Button));
                    let authoring = options_form_node(tree, i18n::t("Office authoring languages and proofing"), Role::CheckBox);
                    let footer = options_form_node(tree, i18n::t("OK"), Role::Button).1;
                    assert!(rows.iter().all(|row| !row.2) && authoring.2 && rows.iter().filter(|row| row.3).count() == 1);
                    assert!(
                        rows.windows(2)
                            .all(|pair| (pair[0].1.bottom() - pair[1].1.top()).abs() <= 1. && (pair[0].1.width() - pair[1].1.width()).abs() <= 1.)
                    );
                    for (label, row) in ["System", "English", "Tiếng Việt"].into_iter().zip(rows) {
                        assert!((row.1.height() - 24.).abs() <= 1. && row.1.right() < width && row.1.bottom() < footer.top());
                        let paint = options_form_text_shapes(&output, i18n::t(label));
                        assert!(paint.iter().any(|(ink, line, clip)| row.1.expand(0.5).contains_rect(*ink)
                            && clip.contains_rect(*ink)
                            && (line.center().y - row.1.center().y).abs() <= 1.));
                    }
                    let frame = output
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(r)
                                if r.fill == palette.options_inset
                                    && r.stroke == egui::Stroke::new(1., palette.options_edge)
                                    && rows.iter().all(|row| r.rect.contains_rect(row.1)) =>
                            {
                                Some(r.rect)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("actual Language inset"));
                    assert!((frame.height() - if width >= 1100. { 184. } else { 82. }).abs() <= 2.);
                    if width >= 1100. {
                        assert!((rows[0].1.width() - 472.).abs() <= 1. && frame.width() >= 475.);
                    }
                    doc.cancel_options_dialog();
                }
            }
        }
    }
    assert!(i18n::set_language("en"));
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn language_options_actual_pointer_arrow_at_conflicts_cancel_commit() {
    use egui::accesskit::{Action, Role};
    let dir = TestDir::new("language-reference-live");
    let (config, trace) = status_input_trace_config(&dir);
    let state_root = config.state_root.clone();
    let original = UiPreferences { language: Some("en".to_owned()), ..UiPreferences::default() };
    state::save_preferences(&state_root, &original).unwrap_or_else(|e| panic!("{e}"));
    let prefs_file = state_root.join("pho-docs/ui/preferences.txt");
    let original_bytes = fs::read(&prefs_file).unwrap_or_default();
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("language.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
    assert!(i18n::set_language("en"));
    let ctx = dux1a_context();
    let dims = egui::vec2(640., 480.);
    let mut time = 0.;
    let before = status_input_trace(&trace);
    for commit in [false, true] {
        doc.open_options_dialog();
        doc.options_page = OptionsPage::Language;
        let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        let en = options_form_node(tree, i18n::t("English"), Role::Button);
        let vi = options_form_node(tree, i18n::t("Tiếng Việt"), Role::Button);
        let system = options_form_node(tree, i18n::t("System"), Role::Button);
        assert!(en.3 && !vi.3);
        for reverse in [false, true] {
            let mut events = vec![dux1a_at(system.0, Action::Click), dux1a_at(vi.0, Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, events);
            assert_eq!(doc.options_draft.as_ref(), Some(&original));
        }
        let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        let en = options_form_node(tree, i18n::t("English"), Role::Button);
        let vi = options_form_node(tree, i18n::t("Tiếng Việt"), Role::Button);
        if commit {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(en.0, Action::Focus)]);
            let _ = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dims,
                1.25,
                &mut time,
                vec![status_input_key(egui::Key::ArrowDown, true, egui::Modifiers::NONE)],
            );
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dims,
                1.25,
                &mut time,
                vec![status_input_key(egui::Key::ArrowDown, false, egui::Modifiers::NONE)],
            );
            let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
            assert_eq!(out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree")).focus, vi.0);
        } else {
            let pos = vi.1.center();
            let _ =
                status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![status_input_button(pos, false)]);
            let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
            assert_eq!(out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree")).focus, vi.0);
        }
        let out = options_form_settle(&ctx, doc, &menu, dims, 1.25, &mut time);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
        assert!(options_form_node(tree, i18n::t("Tiếng Việt"), Role::Button).3);
        assert!(doc.options_draft.as_ref().is_some_and(|draft| draft.language.as_deref() == Some("vi")));
        assert_eq!(state::load_preferences(&state_root), original);
        assert_eq!(fs::read(&prefs_file).unwrap_or_default(), original_bytes);
        assert_eq!(i18n::t("Cancel"), "Cancel");
        let footer = options_form_node(tree, i18n::t(if commit { "OK" } else { "Cancel" }), Role::Button).0;
        if commit {
            let _ = options_form_acceptance_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(footer, Action::Click)]);
        } else {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![dux1a_at(footer, Action::Click)]);
        }
        assert!(!doc.options_dialog);
        if !commit {
            assert_eq!(fs::read(&prefs_file).unwrap_or_default(), original_bytes);
        }
    }
    let mut expected = original.clone();
    expected.language = Some("vi".to_owned());
    assert_eq!(state::load_preferences(&state_root), expected);
    assert_eq!(
        fs::read_to_string(&prefs_file).unwrap_or_default(),
        String::from_utf8(original_bytes).unwrap_or_default().replace("language=en\n", "language=vi\n")
    );
    assert_ne!(i18n::t("Cancel"), "Cancel");
    assert!(i18n::set_language("en"));
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

fn options_language_row(tree: &egui::accesskit::TreeUpdate, label: &'static str) -> (egui::accesskit::NodeId, egui::Rect, bool, bool) {
    let members = options_form_members(tree);
    let found = tree.nodes.iter().filter_map(|(id,node)| {
        let b = node.bounds()?;
        let r = egui::Rect::from_min_max(egui::pos2(b.x0 as f32,b.y0 as f32),egui::pos2(b.x1 as f32,b.y1 as f32));
        (node.role()==egui::accesskit::Role::Button
            && node.label()==Some(i18n::t(label))
            && members.as_ref().is_none_or(|members|members.contains(id))
            && r.top() >= theme::size::TOP_BAR
            && (r.height()-24.).abs() <= 1.)
            .then_some((*id,r,node.is_disabled(),node.toggled()==Some(egui::accesskit::Toggled::True)||node.is_selected()==Some(true)))
    }).collect::<Vec<_>>();
    assert_eq!(found.len(),1,"unique actual Options language row {label}: {found:?}");
    found[0]
}

fn options_language_authority_frame(
    ctx: &egui::Context,
    ws: &mut Workspace,
    document: Option<WindowId>,
    time: &mut f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    if let Some(id) = document {
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual modal window"));
        status_geometry_frame(ctx, doc, &menu, egui::vec2(640., 480.), 1.25, time, events)
    } else {
        recent_root_frame(ctx, ws, 1100., time, events)
    }
}

fn options_language_authority_tree(
    ctx: &egui::Context,
    ws: &mut Workspace,
    document: Option<WindowId>,
    time: &mut f64,
) -> egui::accesskit::TreeUpdate {
    for _ in 0..3 {
        let _ = options_language_authority_frame(ctx, ws, document, time, vec![]);
    }
    dux1a_tree(options_language_authority_frame(ctx, ws, document, time, vec![]))
}

#[test]
fn language_options_actual_start_and_modal_arrow_requires_prior_focus_and_unique_edges() {
    use egui::accesskit::Action;
    for modal in [false, true] {
        let dir = TestDir::new(if modal { "language-arrow-modal" } else { "language-arrow-start" });
        let (config, trace) = status_input_trace_config(&dir);
        let state_root = config.state_root.clone();
        let original = UiPreferences { language: Some("en".to_owned()), ..UiPreferences::default() };
        state::save_preferences(&state_root, &original).unwrap_or_else(|e| panic!("{e}"));
        let prefs_file = state_root.join("pho-docs/ui/preferences.txt");
        let bytes = fs::read(&prefs_file).unwrap_or_default();
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("language-authority.odt", source_bytes());
        let document = if modal {
            let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
            let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual modal"));
            doc.open_options_dialog();
            doc.options_page = OptionsPage::Language;
            Some(id)
        } else {
            ws.backstage_page = BackstagePage::Options;
            ws.options_page = OptionsPage::Language;
            None
        };
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        // Start Options intentionally has no open document or bridge;
        // assert there was no trace at all. Modal retains the exact native
        // synthetic bridge request trace guard.
        let before = if document.is_some() {
            Some(status_input_trace(&trace))
        } else {
            assert!(!trace.exists());
            None
        };
        let unchanged = |ws: &Workspace| {
            assert_eq!(state::load_preferences(&state_root), original);
            assert_eq!(fs::read(&prefs_file).unwrap_or_default(), bytes);
            assert_eq!(i18n::t("Cancel"), "Cancel");
            if let Some(id) = document {
                assert_eq!(ws.windows.get(id).unwrap_or_else(|| panic!("doc")).options_draft.as_ref(), Some(&original));
            }
        };
        let arrow = |pressed| status_input_key(egui::Key::ArrowDown, pressed, egui::Modifiers::NONE);
        for reverse in [false, true] {
            let tree = options_language_authority_tree(&ctx, &mut ws, document, &mut time);
            let system = options_language_row(&tree, "System").0;
            let en = options_language_row(&tree, "English").0;
            let vi = options_language_row(&tree, "Tiếng Việt").0;
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![dux1a_at(system, Action::Focus)]);
            let tree = options_language_authority_tree(&ctx, &mut ws, document, &mut time);
            assert_eq!(tree.focus, system, "actual different prior focus");
            let mut events = vec![dux1a_at(en, Action::Focus), arrow(true)];
            if reverse { events.reverse(); }
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, events);
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![arrow(false)]);
            unchanged(&ws);
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![dux1a_at(en, Action::Focus)]);
            let tree = options_language_authority_tree(&ctx, &mut ws, document, &mut time);
            assert_eq!(tree.focus, en, "actual prior English focus");
            let mut events = vec![arrow(true), dux1a_at(system, Action::Click)];
            if reverse { events.reverse(); }
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, events);
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![arrow(false)]);
            unchanged(&ws);
            let mut events = vec![dux1a_at(vi, Action::Click), dux1a_at(system, Action::Focus)];
            if reverse { events.reverse(); }
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, events);
            unchanged(&ws);
            let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![dux1a_at(vi, Action::Click), dux1a_at(vi, Action::Click)]);
            unchanged(&ws);
        }
        let tree = options_language_authority_tree(&ctx, &mut ws, document, &mut time);
        let en = options_language_row(&tree, "English").0;
        let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![dux1a_at(en, Action::Focus)]);
        let tree = options_language_authority_tree(&ctx, &mut ws, document, &mut time);
        assert_eq!(tree.focus, en);
        // A real prior focus plus one fresh separate physical Arrow remains
        // positive; no synthetic preference assignment or command dispatch.
        let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![arrow(true)]);
        let _ = options_language_authority_frame(&ctx, &mut ws, document, &mut time, vec![arrow(false)]);
        let tree = options_language_authority_tree(&ctx, &mut ws, document, &mut time);
        let vi = options_language_row(&tree, "Tiếng Việt");
        assert!(vi.3);
        if let Some(id) = document {
            assert_eq!(tree.focus, vi.0);
            let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("actual modal"));
            assert!(doc.options_draft.as_ref().is_some_and(|draft| draft.language.as_deref() == Some("vi")));
            assert_eq!(state::load_preferences(&state_root), original);
            assert_eq!(fs::read(&prefs_file).unwrap_or_default(), bytes);
            assert_eq!(i18n::t("Cancel"), "Cancel");
            doc.cancel_options_dialog();
        } else {
            assert_eq!(state::load_preferences(&state_root).language.as_deref(), Some("vi"));
            assert_ne!(i18n::t("Cancel"), "Cancel");
        }
        assert!(i18n::set_language("en"));
        if let Some(before) = before {
            assert_eq!(status_input_trace(&trace), before);
        } else {
            assert!(!trace.exists(), "Start preferences must not launch a document bridge");
        }
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }
}
