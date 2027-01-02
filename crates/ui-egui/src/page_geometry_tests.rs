// Actual page geometry cache/Fit integration with the synthetic bridge. The
// native ignored test below uses the separately pinned real mixed fixtures.
fn geometry_query_count(trace: &Path) -> usize {
    fs::read_to_string(trace)
        .unwrap_or_else(|e| panic!("trace: {e}"))
        .lines()
        .filter(|line| line.starts_with("page_geometry|"))
        .count()
}

#[test]
fn page_geometry_cache_is_independent_of_viewport_and_rejects_stale_optional_snapshots() {
    use crate::document::TileRegion;
    let dir = TestDir::new("geometry-cache");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("geometry.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("open: {e}"));
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    assert_eq!(geometry_query_count(&trace), 1);
    let original = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("initial geometry")).clone();
    doc.refresh_tiles().unwrap_or_else(|e| panic!("stationary: {e}"));
    // A non-layout repaint (selection/caret/style callbacks) alone is not a
    // new physical-geometry generation.
    doc.needs_paint = true;
    doc.refresh_tiles().unwrap_or_else(|e| panic!("paint: {e}"));
    assert_eq!(geometry_query_count(&trace), 1);
    assert_eq!(doc.page_geometry.as_ref(), Some(&original));

    for (command, expected_width) in [
        (".uno:TestMixedGeometry", 16838),
        (".uno:TestMixedGeometrySameExtent", 8391),
        (".uno:TestGeometrySamePixelExtent", 8391),
    ] {
        let before = geometry_query_count(&trace);
        doc.send_command(command, None).unwrap_or_else(|e| panic!("command: {e}"));
        assert!(doc.page_geometry.is_none(), "stale snapshot immediately withdrawn");
        doc.refresh_tiles().unwrap_or_else(|e| panic!("geometry paint: {e}"));
        let actual = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("fresh geometry"));
        assert_eq!(actual.page_count, 3);
        assert_eq!(actual.pages[0].width, expected_width);
        if command == ".uno:TestGeometrySamePixelExtent" {
            assert_eq!(actual.width_twips, 17407);
            assert_eq!(doc.document_width_px, 1161, "same ceil-rounded pixel extent");
        }
        doc.refresh_tiles().unwrap_or_else(|e| panic!("stationary: {e}"));
        assert_eq!(geometry_query_count(&trace), before + 1);
    }

    for command in [".uno:TestGeometryWrongExactExtent", ".uno:TestGeometryMissing", ".uno:TestGeometryInvalid"] {
        let before = geometry_query_count(&trace);
        doc.send_command(command, None).unwrap_or_else(|e| panic!("command: {e}"));
        doc.refresh_tiles().unwrap_or_else(|e| panic!("optional response: {e}"));
        assert!(doc.page_geometry.is_none());
        assert!(!doc.core_crashed && !doc.is_dirty(), "optional typed invalid/unsupported is not a document crash");
        doc.reset_zoom();
        doc.set_zoom_preset(ZoomPreset::WholePage);
        assert_eq!(doc.zoom_preset, None);
        assert_eq!(doc.zoom, 1.0, "unavailable geometry must never fabricate a Fit scale");
        doc.refresh_tiles().unwrap_or_else(|e| panic!("stationary: {e}"));
        assert_eq!(geometry_query_count(&trace), before + 1, "unavailable generation is cached");
    }

    let before = geometry_query_count(&trace);
    doc.send_command(".uno:TestGeometryQueryInvalidatesOnce", None).unwrap_or_else(|e| panic!("command: {e}"));
    doc.refresh_tiles().unwrap_or_else(|e| panic!("defer: {e}"));
    assert!(doc.page_geometry.is_none() && doc.tiles.is_empty() && doc.needs_paint, "callback-invalidated query and staged pixels must not publish");
    assert_eq!(geometry_query_count(&trace), before + 1);
    doc.refresh_tiles().unwrap_or_else(|e| panic!("fresh generation: {e}"));
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("fresh geometry")).page_count, 3);
    assert!(!doc.tiles.is_empty() && !doc.needs_paint);
    assert_eq!(geometry_query_count(&trace), before + 2);

    // A long two-column tile atlas at 10% exceeds the visible tile budget,
    // without making a complete authoritative 24-page geometry invalid.
    doc.send_command(".uno:TestLongGeometry", None).unwrap_or_else(|e| panic!("command: {e}"));
    doc.zoom = 0.1;
    let (w, h) = doc.rendered_extent_px();
    let atlas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32) * doc.zoom);
    let clip = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 900.0));
    let before = geometry_query_count(&trace);
    doc.refresh_viewport_tiles(TileRegion::from_viewport(atlas, clip, doc.zoom)).unwrap_or_else(|e| panic!("long cap: {e}"));
    assert!(doc.tile_truncated && doc.tiles.len() == 12);
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry independent of cap")).page_count, 24);
    let new_clip = clip.translate(egui::vec2(0.0, 300.0));
    doc.refresh_viewport_tiles(TileRegion::from_viewport(atlas, new_clip, doc.zoom)).unwrap_or_else(|e| panic!("pure scroll: {e}"));
    assert_eq!(geometry_query_count(&trace), before + 1, "new visible tiles must not re-query physical geometry");
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry retained")).page_count, 24);
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
}

#[test]
fn page_geometry_unsupported_is_cached_for_core_lifetime_and_layout_attempts_withdraw() {
    let dir = TestDir::new("geometry-capability");
    let (config, trace) = status_input_trace_config(&dir);
    let source = dir.user_doc("geometry.odt", source_bytes());
    let mut ws = Workspace::new(None, Some(config));
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));

    doc.send_command(".uno:TestMixedGeometry", None).unwrap_or_else(|e| panic!("{e}"));
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry")).pages[0].width, 16838);
    let before = geometry_query_count(&trace);
    doc.send_command(".uno:Orientation", None).unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_none() && doc.needs_paint);
    assert!(doc.is_dirty(), "accepted orientation is a persistent page mutation");
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    let fresh = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("geometry"));
    assert_eq!(fresh.width_twips, 17406);
    assert_eq!(fresh.height_twips, 36854);
    assert_eq!(fresh.pages[0].width, 8391, "same extent, no callback, true shape change");
    assert_eq!(geometry_query_count(&trace), before + 1);

    // Continue the original partial-input/failure assertions from a clean
    // baseline after the newly recognized document mutation. The fake bridge
    // copies its source on Save; this tests dirty authority, not native bytes.
    doc.save().unwrap_or_else(|e| panic!("save orientation test baseline: {e}"));
    assert!(!doc.is_dirty());
    assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());

    doc.send_command(".uno:TestGeometryFailSecondInput", None).unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.insert_text(&"x".repeat(4001)).is_err());
    assert!(doc.page_geometry.is_none() && doc.needs_paint, "partial IME failure cannot retain old geometry");
    assert!(!doc.is_dirty(), "preserve existing partial-input dirty policy");
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_some());

    doc.send_command(".uno:TestGeometryFailReplace", None).unwrap_or_else(|e| panic!("{e}"));
    doc.find_query = "fake".to_owned();
    doc.find_replacement = "replacement".to_owned();
    assert!(doc.replace_all().is_err());
    assert!(doc.page_geometry.is_none() && doc.needs_paint, "failed layout mutation cannot retain old geometry");
    assert!(!doc.is_dirty());
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_some());

    let before = geometry_query_count(&trace);
    doc.send_command(".uno:TestGeometryUnsupported", None).unwrap_or_else(|e| panic!("{e}"));
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_none());
    for command in [".uno:TestMixedGeometry", ".uno:TestMixedGeometrySameExtent", ".uno:TestGeometryMissing"] {
        doc.send_command(command, None).unwrap_or_else(|e| panic!("{e}"));
        doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
        assert!(doc.page_geometry.is_none());
    }
    assert_eq!(geometry_query_count(&trace), before + 1, "old bridge queried only once even after real layout invalidation");
    assert!(!doc.core_crashed && !doc.is_dirty());

    // The fake replacement process supports the query at startup. Capability
    // state belongs to the process, not the document path or user preference.
    let before_restart = geometry_query_count(&trace);
    let error = doc.send_command(".uno:TestCrash", None).err().unwrap_or_else(|| panic!("fake process must exit"));
    let _ = doc.handle_error(error);
    assert!(!doc.core_crashed && !doc.is_dirty());
    assert_eq!(geometry_query_count(&trace), before_restart + 1);
    assert_eq!(doc.page_geometry.as_ref().unwrap_or_else(|| panic!("fresh core geometry")).page_count, 1);
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
}

#[test]
fn authoritative_mixed_geometry_actual_fit_and_manual_zoom() {
    let dir = TestDir::new("real-page-fit");
    let (config, trace) = status_input_trace_config(&dir);
    let mut ws = Workspace::new(None, Some(config));
    let source = dir.user_doc("geometry.odt", source_bytes());
    let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
    let menu = ws.window_menu();
    let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
    doc.send_command(".uno:TestMixedGeometrySameExtent", None).unwrap_or_else(|e| panic!("{e}"));
    paint_if_needed(doc);
    let geometry = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("actual geometry")).clone();
    assert_eq!(geometry.pages[0].width, 8391);
    assert_eq!(geometry.pages[1].width, 16838);
    let before = status_input_trace(&trace);
    let queries = geometry_query_count(&trace);
    for (lang, theme_name, scale) in [("en", "white", 1.0), ("vi", "black", 1.25)] {
        assert!(i18n::set_language(lang));
        for (width, height) in [(640., 480.), (1100., 800.), (1920., 1032.)] {
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some(theme_name), true);
            let dimensions = egui::vec2(width, height);
            doc.reset_zoom();
            doc.viewport_page_index = 0;
            doc.active_tab = RibbonTab::View;
            let mut time = 0.0;
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            let popup = status_open_preset_menu(&ctx, doc, &menu, dimensions, scale, &mut time);
            let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("preset popup"));
            let (target, _) = status_menu_preset_node(&popup, i18n::t("Fit Page"), area);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![dux1a_at(target, egui::accesskit::Action::Click)]);
            let output = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            assert_eq!(doc.zoom_preset, Some(ZoomPreset::WholePage));
            assert_eq!(doc.zoom_target_page, 0);
            let fit = canvas_fit_size(
                egui::vec2(width, height - theme::size::TOP_BAR - theme::size::TAB_BAR - theme::size::RIBBON - theme::size::STATUS_BAR),
                false,
                false,
                ctx.global_style().spacing.scroll,
            );
            let actual = geometry.pages[0];
            let whole_atlas = preset_zoom(ZoomPreset::WholePage, doc.document_width_px as f32, doc.document_height_px as f32, fit.x, fit.y);
            assert!(doc.zoom > whole_atlas + 0.02, "fit uses physical page at {width}, not the whole atlas");
            assert!(actual.height as f32 / TWIPS_PER_PIXEL as f32 * doc.zoom < height - 175.0);
            if width == 640. {
                assert!(doc.zoom > MIN_ZOOM && doc.zoom < 0.5);
            }
            let tree = dux1a_tree(output);
            let sliders: Vec<_> = tree.nodes.iter().filter_map(|(_, n)| {
                (n.role() == egui::accesskit::Role::Slider && n.label() == Some(i18n::t("Zoom"))).then_some(n)
            }).collect();
            assert_eq!(sliders.len(), 1);
            assert_eq!(sliders[0].min_numeric_value(), Some(MIN_ZOOM_PERCENT));
            assert_eq!(sliders[0].max_numeric_value(), Some(MAX_ZOOM_PERCENT));
            // Real viewport wheel reaches page two at manual scale.
            doc.reset_zoom();
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            for _ in 0..12 {
                if doc.viewport_page_index == 1 { break; }
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![
                    egui::Event::PointerMoved(egui::pos2(width / 2.0, height / 2.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -220.),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            }
            assert_eq!(doc.viewport_page_index, 1, "actual visible landscape page at {width}");
            doc.set_zoom_preset(ZoomPreset::WholePage);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            assert_eq!(doc.zoom_target_page, 1);
            assert!(doc.canvas_scroll_offset.y > 100.0, "second-page Fit aligns its actual offset");
            // A later wheel does not silently retarget the explicitly latched Fit.
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![
                egui::Event::PointerMoved(egui::pos2(width / 2.0, height / 2.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0., -120.),
                    phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            assert_eq!(doc.zoom_target_page, 1);
            for zoom in [0.1, 0.2, 0.25] {
                doc.clear_zoom_preset();
                doc.zoom = zoom;
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
                assert_eq!(doc.zoom, zoom, "manual low zoom independent of Fit");
                assert_eq!(doc.page_geometry.as_ref(), Some(&geometry));
            }
            assert!(!doc.is_dirty());
        }
    }
    assert_eq!(status_input_trace(&trace), before, "Fit and viewport scrolling must not send document input");
    assert_eq!(geometry_query_count(&trace), queries, "Fit and pure scroll must not churn geometry");
    assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    assert!(i18n::set_language("en"));
}

#[test]
#[ignore = "Requires pinned native LibreOffice runtime and current bridge"]
fn native_mixed_page_fit_uses_real_geometry_without_mutating_source() {
    let bridge = std::env::var("PHO_LEGACY_CORE").unwrap_or_else(|e| panic!("{e}"));
    let program = std::env::var("PHO_LEGACY_LO").unwrap_or_else(|e| panic!("{e}"));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/doc-fidelity");
    for format in ["odt", "docx"] {
        let dir = TestDir::new("native-page-fit");
        let original = fs::read(fixtures.join(format!("sections-layout.{format}"))).unwrap_or_else(|e| panic!("{e}"));
        let path = dir.user_doc(&format!("mixed.{format}"), &original);
        let config = EngineConfig::new(dir.path().join("state"), bridge.clone(), program.clone());
        let mut ws = Workspace::new(None, Some(config));
        let id = ws.open_path_from_root(&path).unwrap_or_else(|e| panic!("native open: {e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let ctx = dux1a_context();
        assert!(i18n::set_language("en"));
        theme::apply_preference(&ctx, Some("white"), true);
        let dimensions = egui::vec2(1920., 1032.);
        let mut time = 0.;
        for _ in 0..3 {
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
        }
        let geometry = doc.page_geometry.as_ref().unwrap_or_else(|| panic!("native geometry after paint")).clone();
        assert_eq!((geometry.width_twips, geometry.height_twips, geometry.page_count), (17406, 41786, 3));
        assert_eq!(geometry.pages[0], pho_docs_protocol::PageRect {x:284,y:284,width:11906,height:16838});
        assert_eq!(geometry.pages[1], pho_docs_protocol::PageRect {x:284,y:17406,width:16838,height:11906});
        doc.set_zoom_preset(ZoomPreset::WholePage);
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
        assert_eq!(doc.zoom_target_page, 0);
        let portrait_zoom = doc.zoom;
        doc.reset_zoom();
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
        for _ in 0..12 {
            if doc.viewport_page_index == 1 { break; }
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![
                egui::Event::PointerMoved(egui::pos2(960., 516.)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0., -220.),
                    phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
        }
        assert_eq!(doc.viewport_page_index, 1, "native visible page two");
        doc.set_zoom_preset(ZoomPreset::WholePage);
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1., &mut time, vec![]);
        assert_eq!(doc.zoom_target_page, 1);
        assert!(doc.zoom > portrait_zoom + 0.05, "native landscape Fit differs from portrait");
        assert!(doc.canvas_scroll_offset.y > 100.);
        println!("native {format} portrait-fit={portrait_zoom:.4} landscape-fit={:.4} anchor={:?}", doc.zoom, doc.canvas_scroll_offset);
        assert!(!doc.is_dirty() && !doc.core_crashed);
        assert_eq!(doc.page_geometry.as_ref(), Some(&geometry));
        assert_eq!(fs::read(&path).unwrap_or_default(), original);
        drop(ws);
    }
}
