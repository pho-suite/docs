// Actual native-pixel logical geometry and painted shapes, not a recreated
// reference mockup. The existing Search route tests continue exercising the
// real pointer/keyboard/AT/IME, focus and dismissal ownership.
fn search_visual_area(ctx: &egui::Context, document: &DocumentWindow) -> egui::Rect {
    egui::AreaState::load(ctx, command_search_area_id(document)).unwrap_or_else(|| panic!("actual Command Search area")).rect()
}

fn search_visual_node(
    tree: &egui::accesskit::TreeUpdate,
    area: egui::Rect,
    role: egui::accesskit::Role,
    label: &str,
) -> (egui::accesskit::NodeId, egui::Rect, bool) {
    let found = tree
        .nodes
        .iter()
        .filter_map(|(id, node)| {
            let b = node.bounds()?;
            let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            (node.role() == role
                && (node.label() == Some(label) || role == egui::accesskit::Role::Label && node.value() == Some(label))
                && area.expand(1.).contains_rect(rect))
            .then_some((*id, rect, node.is_disabled()))
        })
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "unique actual {role:?} {label} in measured area {area:?}: {found:?}");
    found[0]
}

fn search_visual_text(output: &egui::FullOutput, hit: egui::Rect, label: &str) -> Vec<(egui::Rect, egui::Rect)> {
    fn find(shape: &egui::Shape, clip: egui::Rect, hit: egui::Rect, label: &str, found: &mut Vec<(egui::Rect, egui::Rect)>) {
        match shape {
            egui::Shape::Text(text) if text.galley.text().trim() == label => {
                let ink = text.visual_bounding_rect();
                let line = text.galley.rect.translate(text.pos.to_vec2());
                if hit.expand(0.5).contains_rect(ink) && clip.expand(0.5).contains_rect(ink) {
                    found.push((ink, line));
                }
            }
            egui::Shape::Vec(children) => {
                for child in children {
                    find(child, clip, hit, label, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for shape in &output.shapes {
        find(&shape.shape, shape.clip_rect, hit, label, &mut found);
    }
    found
}

fn search_visual_rects(output: &egui::FullOutput, hit: egui::Rect, check: impl Fn(&egui::epaint::RectShape) -> bool) -> Vec<egui::Rect> {
    fn find(shape: &egui::Shape, clip: egui::Rect, hit: egui::Rect, check: &dyn Fn(&egui::epaint::RectShape) -> bool, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if hit.expand(0.5).contains_rect(rect.rect) && clip.expand(0.5).contains_rect(rect.rect) && check(rect) => {
                found.push(rect.rect)
            }
            egui::Shape::Vec(children) => {
                for child in children {
                    find(child, clip, hit, check, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for shape in &output.shapes {
        find(&shape.shape, shape.clip_rect, hit, &check, &mut found);
    }
    found
}

#[test]
fn command_search_actual_populated_visual_sections_center_and_paint_matrix() {
    use egui::accesskit::Role;
    let dir = TestDir::new("search-populated-visual");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("search.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    let before = status_input_trace(&trace);
    for lang in ["en", "vi"] {
        assert!(i18n::set_language(lang));
        for chrome in ["white", "black"] {
            for scale in [1., 1.25] {
                for (width, height) in [(640., 480.), (900., 600.), (1100., 800.), (1920., 1032.)] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(chrome), true);
                    let tokens = theme::Tokens::from_theme(theme::active_theme(&ctx), true, chrome == "black");
                    let dims = egui::vec2(width, height);
                    let mut time = 0.;
                    doc.open_command_search();
                    doc.command_search_query = "Bold".to_owned();
                    for _ in 0..4 {
                        let _ = status_geometry_frame(&ctx, doc, &menu, dims, scale, &mut time, vec![]);
                    }
                    // Pinned egui Areas fade in over the configured style
                    // animation time. Capture one deterministic mature frame
                    // so the exact theme RGB/alpha assertions below are not
                    // comparing an in-flight opacity multiplier.
                    time += f64::from(ctx.global_style().animation_time);
                    let out = status_geometry_frame(&ctx, doc, &menu, dims, scale, &mut time, vec![]);
                    let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual Search tree"));
                    let area = search_visual_area(&ctx, doc);
                    assert!(
                        (area.width() - 368.).abs() <= 2.
                            && (area.height() - 199.).abs() <= 8.
                            && area.left() >= 4.
                            && area.right() <= width - 4.
                            && area.bottom() <= height
                    );
                    let actual_label = format!("{} (Ctrl+B)", i18n::t("Bold"));
                    let (_, row, disabled) = search_visual_node(tree, area, Role::Button, &actual_label);
                    let (query, field, _) = search_visual_node(tree, area, Role::TextInput, i18n::t("Search commands and shortcuts"));
                    let (_, close, _) = search_visual_node(tree, area, Role::Button, i18n::t("Close command search"));
                    let (_, find, _) = search_visual_node(tree, area, Role::Button, &i18n::tf("Find text: {query}", &[("query", "Bold")]));
                    assert!(!disabled && tree.focus == query && (row.height() - 46.).abs() < 0.2 && (find.height() - 46.).abs() < 0.2);
                    assert!(!row.intersects(field) && !row.intersects(close) && !row.intersects(find) && !field.intersects(close));
                    let (_, best_heading, _) = search_visual_node(tree, area, Role::Label, i18n::t("Best Action"));
                    let (_, find_heading, _) = search_visual_node(tree, area, Role::Label, i18n::t("Find in Document"));
                    let best_paint = search_visual_text(&out, best_heading, i18n::t("Best Action"));
                    let find_paint = search_visual_text(&out, find_heading, i18n::t("Find in Document"));
                    assert_eq!(best_paint.len(), 1);
                    assert_eq!(find_paint.len(), 1);
                    // The compact fixed 34pt header centers its actual label
                    // line 17pt above the next real row, independent of font ink.
                    assert!((row.top() - best_paint[0].1.center().y - 17.).abs() <= 1.5, "actual header {best_heading:?} -> {row:?}");
                    assert!((find.top() - find_paint[0].1.center().y - 17.).abs() <= 1.5);
                    let wells = search_visual_rects(&out, row, |r| {
                        r.stroke.width == 1.
                            && r.stroke.color == tokens.text_secondary
                            && (r.rect.width() - 28.).abs() < 0.1
                            && (r.rect.height() - 28.).abs() < 0.1
                    });
                    assert_eq!(wells.len(), 1, "actual outlined Best Action glyph well");
                    assert!((wells[0].center() - egui::pos2(row.left() + 30., row.center().y)).length() <= 0.5);
                    let dividers = search_visual_rects(&out, area, |r| {
                        r.fill == tokens.border
                            && (r.rect.height() - 1.).abs() < 0.1
                            && r.rect.width() >= area.width() - 4.
                            && r.rect.top() >= row.bottom() - 0.5
                            && r.rect.bottom() <= find_heading.top() + 0.5
                    });
                    assert_eq!(dividers.len(), 1, "actual 1pt section divider {row:?} / {find_heading:?}");
                    let label_paint = search_visual_text(&out, row, i18n::t("Bold"));
                    let shortcut = search_visual_text(&out, row, "Ctrl+B");
                    assert_eq!(label_paint.len(), 1);
                    assert_eq!(shortcut.len(), 1);
                    assert!(label_paint[0].0.left() >= row.left() + 53. && label_paint[0].0.right() < shortcut[0].0.left());
                    let quote = search_visual_text(&out, find, "\"Bold\"");
                    let detail = search_visual_text(&out, find, i18n::t("Open text Find"));
                    assert_eq!(quote.len(), 1);
                    assert_eq!(detail.len(), 1);
                    assert!(quote[0].0.left() >= find.left() + 61. && quote[0].0.bottom() <= detail[0].0.top());
                    assert!(search_visual_text(&out, area, i18n::t("Ctrl+F finds document text.")).is_empty());
                    let centered = search_visual_text(&out, field, "Bold");
                    assert_eq!(centered.len(), 1, "actual query galley");
                    assert!(
                        (centered[0].1.center().y - field.center().y).abs() <= 1.,
                        "actual vertically centered Search query line {centered:?}/{field:?}"
                    );
                    doc.close_command_search();
                }
            }
        }
    }
    assert!(i18n::set_language("en"));
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}

#[test]
fn command_search_actual_empty_disabled_no_match_and_capped_results() {
    use egui::accesskit::Role;
    let dir = TestDir::new("search-visual-states");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("search.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    let before = status_input_trace(&trace);
    for lang in ["en", "vi"] {
        assert!(i18n::set_language(lang));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("black"), true);
        let dims = egui::vec2(640., 480.);
        let mut time = 0.;
        let settle = |doc: &mut DocumentWindow, time: &mut f64| {
            for _ in 0..4 {
                let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, time, vec![]);
            }
            status_geometry_frame(&ctx, doc, &menu, dims, 1.25, time, vec![])
        };
        doc.open_command_search();
        let out = settle(doc, &mut time);
        let area = search_visual_area(&ctx, doc);
        assert_eq!(
            search_visual_text(&out, area, i18n::t("Ctrl+F finds document text.")).len(),
            1,
            "empty query retains useful actual keyboard hint"
        );
        assert!(search_visual_text(&out, area, i18n::t("Find in Document")).is_empty());
        doc.command_search_query = "Format Painter".into();
        let out = settle(doc, &mut time);
        let area = search_visual_area(&ctx, doc);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual disabled tree"));
        let label = format!("{} — {}", i18n::t("Format Painter"), i18n::t("Unavailable"));
        let (_, row, disabled) = search_visual_node(tree, area, Role::Button, &label);
        assert!(disabled);
        assert_eq!(search_visual_text(&out, area, i18n::t("Commands")).len(), 1);
        assert!(search_visual_text(&out, area, i18n::t("Best Action")).is_empty());
        let tokens = theme::Tokens::from_theme(theme::active_theme(&ctx), true, true);
        assert!(
            search_visual_rects(&out, row, |r| r.stroke.width == 1.
                && r.stroke.color == tokens.text_secondary
                && (r.rect.width() - 28.).abs() < 0.1
                && (r.rect.height() - 28.).abs() < 0.1)
            .is_empty()
        );
        assert!(search_visual_text(&out, area, i18n::t("Ctrl+F finds document text.")).is_empty());
        doc.command_search_query = "qqq-xyz-nomatch".into();
        let out = settle(doc, &mut time);
        let area = search_visual_area(&ctx, doc);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual no-match tree"));
        assert!(search_commands(&doc.command_search_query).is_empty());
        assert_eq!(search_visual_text(&out, area, i18n::t("No matching commands.")).len(), 1);
        let (_, find, _) = search_visual_node(tree, area, Role::Button, &i18n::tf("Find text: {query}", &[("query", "qqq-xyz-nomatch")]));
        assert_eq!(search_visual_text(&out, find, "\"qqq-xyz-nomatch\"").len(), 1);
        assert!(search_visual_text(&out, area, i18n::t("Ctrl+F finds document text.")).is_empty());
        doc.command_search_query = "Ctrl+".into();
        let out = settle(doc, &mut time);
        let area = search_visual_area(&ctx, doc);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual capped tree"));
        let results = search_commands(&doc.command_search_query);
        assert!(results.len() > 12, "capped registry fixture must contain more than 12 real matches");
        let result_label = |id: CommandId| {
            let spec = command_spec(id);
            let label = i18n::t(spec.label);
            let shortcut = spec.shortcuts.first().map(|s| s.label()).unwrap_or_default();
            let label = if shortcut.is_empty() { label.to_owned() } else { format!("{label} ({shortcut})") };
            if command_search_action(doc, id).is_some() { label } else { format!("{label} — {}", i18n::t("Unavailable")) }
        };
        // Existing cap and registry order stay intact; visible rows derive
        // from the real AT tree, not a second painted or fabricated list.
        let expected = results.iter().take(12).map(|id| result_label(*id)).collect::<Vec<_>>();
        let excluded = results.iter().skip(12).map(|id| result_label(*id)).collect::<Vec<_>>();
        let visible_rows = |output: &egui::FullOutput, tree: &egui::accesskit::TreeUpdate, area: egui::Rect| {
            let mut rows = tree
                .nodes
                .iter()
                .filter_map(|(id, node)| {
                    let b = node.bounds()?;
                    let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                    let label = node.label()?;
                    let index = expected.iter().position(|expected| expected == label)?;
                    if node.role() != Role::Button || !area.contains_rect(rect) {
                        return None;
                    }
                    // Accessibility may retain an offscreen row beneath a pinned
                    // sibling; only a whole actual painted row inside its real
                    // clip is a valid physical wheel target. Use its paint rect.
                    let paint = search_visual_rects(output, rect.expand(1.), |shape| {
                        shape.stroke.width == 0.
                            && [tokens.raised, tokens.hover, tokens.pressed].contains(&shape.fill)
                            && (shape.rect.size() - rect.size()).length() <= 1.
                            && (shape.rect.center() - rect.center()).length() <= 1.
                    });
                    (paint.len() == 1).then(|| (index, *id, paint[0]))
                })
                .collect::<Vec<_>>();
            rows.sort_by(|a, b| a.2.top().total_cmp(&b.2.top()));
            rows
        };
        let visible = visible_rows(&out, tree, area);
        assert!(visible.len() >= 2, "actual fully painted registry rows remain reachable");
        assert!(visible.windows(2).all(|pair| pair[0].0 < pair[1].0), "actual visible registry order preserved");
        assert!(!tree.nodes.iter().any(|(_, n)| n.role() == Role::Button
            && n.label().is_some_and(|label| excluded.iter().any(|excluded| excluded == label))
            && n.bounds().is_some_and(|b| {
                area.contains_rect(egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
            })));
        let (_, close, _) = search_visual_node(tree, area, Role::Button, i18n::t("Close command search"));
        let (_, find, _) = search_visual_node(tree, area, Role::Button, &i18n::tf("Find text: {query}", &[("query", "Ctrl+")]));
        let anchor = visible[0].2.center();
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dims,
            1.25,
            &mut time,
            vec![
                egui::Event::PointerMoved(anchor),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -220.),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                },
            ],
        );
        let out = settle(doc, &mut time);
        let area = search_visual_area(&ctx, doc);
        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual scrolled tree"));
        let (_, after_close, _) = search_visual_node(tree, area, Role::Button, i18n::t("Close command search"));
        let (_, after_find, _) = search_visual_node(tree, area, Role::Button, &i18n::tf("Find text: {query}", &[("query", "Ctrl+")]));
        let scrolled = visible_rows(&out, tree, area);
        assert!(scrolled.len() >= 2 && scrolled.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(
            scrolled[0].0 > visible[0].0,
            "actual wheel over fully painted clipped row must change visible registry rows: {visible:?} -> {scrolled:?}"
        );
        assert_eq!(after_close, close);
        assert_eq!(after_find, find, "existing actual Find route stays pinned outside result scrolling");
        doc.close_command_search();
    }
    assert!(i18n::set_language("en"));
    assert_eq!(status_input_trace(&trace), before);
    assert!(!doc.is_dirty() && fs::read(source).unwrap_or_default() == source_bytes());
}
