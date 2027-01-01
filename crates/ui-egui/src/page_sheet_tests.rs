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
