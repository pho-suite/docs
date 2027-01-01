// The atlas is a rendered LOK tile coordinate space, not the paper shape.
// Derive its actual origin from a full ordered set of the resident image
// meshes in this frame, including when the first resident tile is not at (0,0).
fn sheet_rect_close(a: egui::Rect, b: egui::Rect) -> bool {
    (a.min - b.min).length() < 0.05 && (a.max - b.max).length() < 0.05
}

fn status_actual_atlas_shape(output: &egui::FullOutput, document: &DocumentWindow) -> (egui::Rect, egui::Rect) {
    let meshes: Vec<_> = output
        .shapes
        .iter()
        .enumerate()
        .filter_map(|(index, shape)| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() && mesh.vertices.len() == 4 && mesh.indices.len() == 6 => {
                Some((index, mesh.calc_bounds(), shape.clip_rect))
            }
            _ => None,
        })
        .collect();
    let first = document.tiles.first().unwrap_or_else(|| panic!("actual resident rendered tiles"));
    let zoom = document.zoom;
    let bounds = |origin: egui::Pos2, tile: &crate::document::RenderedTile| {
        egui::Rect::from_min_size(
            origin + egui::vec2(tile.x_px as f32, tile.y_px as f32) * zoom,
            egui::vec2(tile.width as f32, tile.height as f32) * zoom,
        )
    };
    let (width, height) = document.rendered_extent_px();
    let extent = egui::vec2(width as f32, height as f32) * zoom;
    let mut matches = Vec::new();
    for &(index, rect, clip) in &meshes {
        let origin = rect.min - egui::vec2(first.x_px as f32, first.y_px as f32) * zoom;
        if !sheet_rect_close(rect, bounds(origin, first)) {
            continue;
        }
        let atlas = egui::Rect::from_min_size(origin, extent);
        if !atlas.intersect(clip).is_positive() || !atlas.expand(0.05).contains_rect(clip) {
            continue;
        }
        let mut previous = index;
        let mut valid = true;
        for tile in &document.tiles[1..] {
            let expected = bounds(origin, tile);
            let Some(&(idx, _, _)) = meshes.iter().find(|(idx, actual, c)| *idx > previous && *c == clip && sheet_rect_close(*actual, expected))
            else {
                valid = false;
                break;
            };
            previous = idx;
        }
        if valid {
            // Every actual resident tile must align to this same document
            // origin and clip. Unlike the historical whole-atlas renderer,
            // do not equate the partial resident tile union with full extent.
            matches.push((atlas, clip));
        }
    }
    assert_eq!(matches.len(), 1, "exact resident tile mesh sequence and common atlas clip at zoom {zoom}");
    matches[0]
}

#[test]
fn actual_mixed_page_sheet_chrome_is_under_unchanged_viewport_atlas_and_fails_closed() {
    let dir = TestDir::new("actual-sheet-chrome");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("sheet.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    let pages = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry")).pages.clone();
    let page_twips = [(284, 284, 8391, 11906), (284, 12474, 16838, 11906), (284, 24664, 16838, 11906)];
    assert_eq!(pages.iter().map(|p| (p.x, p.y, p.width, p.height)).collect::<Vec<_>>(), page_twips);
    let before = status_input_trace(&trace);
    for (width, height, dpi, lang, theme_name, zoom, choice) in [
        (640., 480., 1., "en", "white", 0.1, theme::ThemeChoice::White),
        (1100., 800., 1.25, "vi", "black", 0.2, theme::ThemeChoice::Black),
        (1920., 1032., 1.5, "en", "white", 0.25, theme::ThemeChoice::White),
    ] {
        assert!(i18n::set_language(lang));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some(theme_name), true);
        let tokens = theme::Tokens::from_theme(choice, true, theme_name == "black");
        doc.reset_zoom();
        doc.zoom = zoom;
        let dimensions = egui::vec2(width, height);
        let mut time = 0.;
        for _ in 0..4 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, dpi, &mut time, vec![]);
        }
        let output = status_geometry_frame(&ctx, doc, &menu, dimensions, dpi, &mut time, vec![]);
        let (atlas, clip) = status_actual_atlas_shape(&output, doc);
        let first_tile = doc.tiles.first().unwrap_or_else(|| panic!("resident tile"));
        let tile_rect = egui::Rect::from_min_size(
            atlas.min + egui::vec2(first_tile.x_px as f32, first_tile.y_px as f32) * zoom,
            egui::vec2(first_tile.width as f32, first_tile.height as f32) * zoom,
        );
        let first_mesh = output.shapes.iter().position(|s| matches!(&s.shape, egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() && sheet_rect_close(mesh.calc_bounds(),tile_rect) && s.clip_rect==clip)).unwrap_or_else(|| panic!("actual first tile mesh"));
        let scale = zoom / TWIPS_PER_PIXEL as f32;
        let rects = page_twips.map(|(x, y, w, h)| {
            egui::Rect::from_min_size(atlas.min + egui::vec2(x as f32, y as f32) * scale, egui::vec2(w as f32, h as f32) * scale)
        });
        let mut visible_count = 0;
        for sheet in rects {
            if !sheet.intersect(clip).is_positive() {
                continue;
            }
            visible_count += 1;
            let fill = output.shapes.iter().position(|shape| matches!(&shape.shape, egui::Shape::Rect(r) if r.fill == tokens.page && sheet_rect_close(r.rect,sheet) && r.corner_radius == egui::CornerRadius::ZERO)).unwrap_or_else(|| panic!("actual sheet fill {sheet:?}"));
            let edge = output.shapes.iter().position(|shape| matches!(&shape.shape, egui::Shape::Rect(r) if r.stroke==egui::Stroke::new(1.,tokens.page_border) && r.stroke_kind==egui::StrokeKind::Outside && sheet_rect_close(r.rect,sheet) && r.corner_radius==egui::CornerRadius::ZERO)).unwrap_or_else(|| panic!("actual outside sheet edge {sheet:?}"));
            assert!(fill < edge && edge < first_mesh, "paper chrome must not cover edge content or the native selection tiles");
        }
        assert!(visible_count >= 1);
        if width >= 1100. {
            assert_eq!(visible_count, 3, "all three authoritative sheets");
        }
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if sheet_rect_close(r.rect,atlas) && (r.fill==tokens.page || r.stroke==egui::Stroke::new(1.,tokens.page_border)))));
        assert!(rects[0].width() < rects[1].width() && rects[0].bottom() < rects[1].top(), "gaps and mixed physical widths");
        assert!(!doc.is_dirty());
    }
    // Measure again with only the lower viewport tiles resident, proving that
    // sheet/atlas origins are not guessed from the first cached tile.
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    doc.reset_zoom();
    let dimensions = egui::vec2(1920., 1032.);
    let mut time = 0.;
    for _ in 0..3 {
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
    }
    let output = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
    let (initial_atlas, initial_clip) = status_actual_atlas_shape(&output, doc);
    let pointer = initial_atlas.intersect(initial_clip).center();
    let queries = geometry_query_count(&trace);
    for _ in 0..8 {
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dimensions,
            1.,
            &mut time,
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., -600.),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    for _ in 0..6 {
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
    }
    let output = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
    let (atlas, clip) = status_actual_atlas_shape(&output, doc);
    assert!(doc.tiles.first().unwrap_or_else(|| panic!("lower resident tile")).y_px >= 1024);
    assert!(atlas.top() < initial_atlas.top() && (atlas.size() - initial_atlas.size()).length() < 0.05);
    let third = egui::Rect::from_min_size(atlas.min + egui::vec2(284., 24664.) / 15., egui::vec2(16838., 11906.) / 15.);
    assert!(third.intersect(clip).is_positive());
    let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Rect(r) if r.fill==tokens.page && sheet_rect_close(r.rect,third))));
    assert_eq!(geometry_query_count(&trace), queries, "physical geometry cache independent of missing resident tiles");
    assert_eq!(status_input_trace(&trace), before, "pure physical chrome and viewport scroll emit no document input");
    doc.send_command(".uno:TestGeometryMissing", None).unwrap_or_else(|e| panic!("{e}"));
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_none());
    let ctx = dux1a_context();
    theme::apply_preference(&ctx, Some("white"), true);
    let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
    doc.reset_zoom();
    doc.zoom = 0.2;
    let mut time = 0.;
    let dimensions = egui::vec2(1920., 1032.);
    for _ in 0..3 {
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
    }
    let output = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
    let (atlas, _) = status_actual_atlas_shape(&output, doc);
    let scale = doc.zoom / TWIPS_PER_PIXEL as f32;
    let mut forbidden = page_twips
        .map(|(x, y, w, h)| egui::Rect::from_min_size(atlas.min + egui::vec2(x as f32, y as f32) * scale, egui::vec2(w as f32, h as f32) * scale))
        .to_vec();
    forbidden.push(atlas);
    assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Rect(r) if forbidden.iter().any(|p|sheet_rect_close(r.rect,*p)) && (r.fill==tokens.page || r.stroke==egui::Stroke::new(1.,tokens.page_border)))),"unknown physical geometry must not invent page chrome; actual atlas remains rendered");
    assert!(!doc.is_dirty() && !doc.core_crashed);
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
}

#[test]
fn actual_mixed_sheet_selection_fragments_stay_above_each_resident_tile_in_both_black_modes() {
    // Use a fresh document/texture context per theme. An actual callback places
    // one selection across both 1024px tile axes, wholly inside physical page 2.
    // Each of its four clipped fragments must paint after its own image mesh
    // (not after unrelated later meshes) and after every physical paper edge.
    for keep_white in [true, false] {
        let dir = TestDir::new("actual-sheet-selection-chrome");
        let (config, trace) = status_input_trace_config(&dir);
        let bridge = dir.path().join("fake_bridge.py");
        let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
        let marker = r#"        command = message.get("command")"#;
        assert_eq!(script.matches(marker).count(), 1);
        let hook = format!(
            r#"{marker}
        if command == ".uno:TestSheetSelectionAcrossTile":
            send({{"type":"callback","kind":"LOK_CALLBACK_TEXT_SELECTION","payload":"15000,15000,720,720"}},kind=2)
            send({{"type":"accepted","operation":"command"}},kind=1)
            continue"#
        );
        fs::write(&bridge, script.replace(marker, &hook)).unwrap_or_else(|e| panic!("{e}"));
        let source = dir.user_doc("sheet-selection.odt", source_bytes());
        let mut ws = Workspace::new(None, Some(config));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
        paint_if_needed(doc);
        doc.send_command(".uno:TestSheetSelectionAcrossTile", None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(doc.selection_rectangles, [[15000, 15000, 720, 720]], "actual bridge selection callback");
        let before = status_input_trace(&trace);
        let ctx = dux1a_context();
        assert!(i18n::set_language("en"));
        theme::apply_preference(&ctx, Some("black"), keep_white);
        let tokens = theme::Tokens::from_theme(theme::ThemeChoice::Black, keep_white, true);
        assert_eq!(tokens.page_recolor, !keep_white, "actual black keep-white/recolored distinction");
        doc.zoom = 0.2;
        let dims = egui::vec2(1920., 1032.);
        let mut time = 0.;
        for _ in 0..4 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![]);
        }
        let output = status_geometry_frame(&ctx, doc, &menu, dims, 1.25, &mut time, vec![]);
        let (atlas, clip) = status_actual_atlas_shape(&output, doc);
        let scale = doc.zoom / TWIPS_PER_PIXEL as f32;
        let sheets = [(284., 284., 8391., 11906.), (284., 12474., 16838., 11906.), (284., 24664., 16838., 11906.)]
            .map(|(x, y, w, h)| egui::Rect::from_min_size(atlas.min + egui::vec2(x, y) * scale, egui::vec2(w, h) * scale));
        let selection = egui::Rect::from_min_size(atlas.min + egui::vec2(15000., 15000.) * scale, egui::vec2(720., 720.) * scale);
        assert!(sheets[1].contains_rect(selection) && clip.contains_rect(selection));
        let last_paper_edge = sheets.iter().map(|sheet| {
            let fill = output.shapes.iter().position(|shape| matches!(&shape.shape, egui::Shape::Rect(r) if r.fill == tokens.page && sheet_rect_close(r.rect,*sheet))).unwrap_or_else(|| panic!("actual sheet fill"));
            let edge = output.shapes.iter().position(|shape| matches!(&shape.shape, egui::Shape::Rect(r) if r.stroke==egui::Stroke::new(1.,tokens.page_border) && r.stroke_kind==egui::StrokeKind::Outside && sheet_rect_close(r.rect,*sheet))).unwrap_or_else(|| panic!("actual paper edge"));
            assert!(fill < edge);
            edge
        }).max().unwrap_or_else(|| panic!("paper edges"));
        let mut fragments = Vec::new();
        let mut previous_mesh = None;
        let mut previous_fragment = None;
        let selection_fill = tokens.text_secondary.gamma_multiply(0.26);
        for tile in &doc.tiles {
            let tile_rect = egui::Rect::from_min_size(
                atlas.min + egui::vec2(tile.x_px as f32, tile.y_px as f32) * doc.zoom,
                egui::vec2(tile.width as f32, tile.height as f32) * doc.zoom,
            );
            let mesh_idx = output.shapes.iter().enumerate().find_map(|(idx, shape)| {
                (previous_mesh.is_none_or(|prev| idx > prev) && shape.clip_rect==clip && matches!(&shape.shape, egui::Shape::Mesh(mesh) if mesh.texture_id!=egui::TextureId::default() && sheet_rect_close(mesh.calc_bounds(),tile_rect))).then_some(idx)
            }).unwrap_or_else(|| panic!("actual ordered resident tile mesh"));
            previous_mesh = Some(mesh_idx);
            if let Some(fragment_idx) = previous_fragment.take() {
                assert!(fragment_idx < mesh_idx, "the previous matching selection fragment must precede the next tile mesh");
            }
            assert!(last_paper_edge < mesh_idx, "all physical paper edges below actual tile mesh");
            let fragment = selection.intersect(tile_rect).intersect(clip);
            if fragment.is_positive() {
                let mut matches =
                    output.shapes.iter().enumerate().filter(
                        |(_, shape)| matches!(&shape.shape, egui::Shape::Rect(r) if r.fill==selection_fill && sheet_rect_close(r.rect,fragment)),
                    );
                let (selection_idx, shape) = matches.next().unwrap_or_else(|| panic!("actual clipped selection fragment {fragment:?}"));
                assert!(matches.next().is_none(), "unique fragment, no duplicate tint");
                assert!(mesh_idx < selection_idx, "fragment stays above its matching tile");
                previous_fragment = Some(selection_idx);
                assert_eq!(shape.clip_rect, clip);
                assert!(sheets[1].contains_rect(fragment));
                fragments.push(fragment);
            }
        }
        assert_eq!(fragments.len(), 4, "actual selection crosses both resident tile axes");
        let gap1 = egui::Rect::from_min_max(egui::pos2(atlas.left(), sheets[0].bottom()), egui::pos2(atlas.right(), sheets[1].top()));
        let gap2 = egui::Rect::from_min_max(egui::pos2(atlas.left(), sheets[1].bottom()), egui::pos2(atlas.right(), sheets[2].top()));
        let rendered: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(r) if r.fill == selection_fill && shape.clip_rect == clip && r.rect.intersect(atlas).is_positive() => Some(r.rect),
                _ => None,
            })
            .collect();
        assert_eq!(rendered.len(), fragments.len(), "no extra selection paint across atlas or gaps");
        assert!(rendered.iter().all(|paint| fragments.iter().any(|expected| sheet_rect_close(*paint, *expected))
            && !paint.intersect(gap1).is_positive()
            && !paint.intersect(gap2).is_positive()));
        assert_eq!(status_input_trace(&trace), before, "pure paint emits no document input");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }
}
