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
    let original = include_bytes!("../../../sample/p0/hello.odt");
    let source = dir.user_doc("geometry.odt", original);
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
    assert_eq!(fs::read(&source).unwrap_or_default(), original);

    doc.send_command(".uno:TestGeometryFailSecondInput", None).unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.insert_text(&"x".repeat(4001)).is_err());
    assert!(doc.page_geometry.is_none() && doc.needs_paint, "partial IME failure cannot retain old geometry");
    assert!(doc.is_dirty(), "accepted first input must remain dirty despite later rejection");
    assert!(doc.last_edit.is_some(), "accepted first input schedules recovery");
    doc.refresh_tiles().unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.page_geometry.is_some());
    doc.save().unwrap_or_else(|e| panic!("save partial-input test baseline: {e}"));
    assert!(!doc.is_dirty() && doc.last_edit.is_none());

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
    assert_eq!(fs::read(source).unwrap_or_default(), original);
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

// Isolated fake Writer model: write only text whose Input received Accepted
// into a real ODT package. This tests recovery authority through real engine
// export/validation, not whether LibreOffice itself has completed composition.
fn partial_input_trace_config(dir: &TestDir, fail_event: &str, fail_number: usize) -> (EngineConfig, PathBuf) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine/tests/fixtures/fake_engine_bridge.py");
    let bridge = dir.path().join("fake_bridge.py");
    let trace = dir.path().join("status-input.log");
    let script = fs::read_to_string(fixture).unwrap_or_else(|e| panic!("fixture: {e}"));
    let trace_marker = "    message = json.loads(payload)\n";
    let trace_replacement = format!(
        "{trace_marker}    with open({:?}, 'a', encoding='utf-8') as trace:\n        print(message.get('type',''), message.get('event',''), message.get('command',''), message.get('x',''), message.get('y',''), message.get('text',''), message.get('button',''), message.get('key_code',''), sep='|', file=trace)\n",
        trace.to_string_lossy()
    );
    let setup = "session_dir = None\n";
    let setup_replacement = format!("{setup}import xml.etree.ElementTree as ET\naccepted_text = []\nseen = 0\n");
    let marker = "    elif mtype == \"ext_text_input\":\n";
    let replacement = format!(
        r#"{marker}        if message.get("event") == {fail_event:?}:
            seen += 1
            if seen == {fail_number}:
                send({{"type":"error","code":"input_failed","message":"synthetic predispatch refusal"}})
                continue
        if message.get("event") == "input":
            accepted_text.append(message["text"])
"#
    );
    let save = "        else:\n            shutil.copyfile(source, session_dir / name)\n";
    let save_replacement = r#"        elif fmt == "odt" and accepted_text:
            with zipfile.ZipFile(source) as original, zipfile.ZipFile(session_dir / name, "w") as out:
                for part in original.infolist():
                    content = original.read(part.filename)
                    if part.filename == "content.xml":
                        root = ET.fromstring(content)
                        body = root.find(".//{urn:oasis:names:tc:opendocument:xmlns:office:1.0}text")
                        paragraph = ET.SubElement(body, "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}p")
                        paragraph.text = "".join(accepted_text)
                        content = ET.tostring(root, encoding="utf-8", xml_declaration=True)
                        part.compress_type = zipfile.ZIP_STORED
                    out.writestr(part, content)
        else:
            shutil.copyfile(source, session_dir / name)
"#;
    for needle in [setup, marker, save, trace_marker] {
        assert_eq!(script.matches(needle).count(), 1, "exact fixture seam");
    }
    let script = script
        .replace(setup, &setup_replacement)
        .replace(marker, &replacement)
        .replace(save, save_replacement)
        .replace(trace_marker, &trace_replacement);
    // Only the awaited child writes the executable; a sibling test fork
    // cannot retain a writable descriptor to the inode we later execute.
    let input = dir.path().join("partial-input-fixture.input");
    fs::write(&input, script).unwrap_or_else(|e| panic!("fixture: {e}"));
    fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).unwrap_or_else(|e| panic!("chmod: {e}"));
    let status =
        std::process::Command::new("/bin/cp").args(["-T", "--"]).arg(&input).arg(&bridge).status().unwrap_or_else(|e| panic!("fixture copy: {e}"));
    assert!(status.success());
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap_or_else(|e| panic!("chmod: {e}"));
    fs::remove_file(input).unwrap_or_else(|e| panic!("fixture input cleanup: {e}"));
    let lo = dir.path().join("lo");
    fs::create_dir_all(lo.join("program")).unwrap_or_else(|e| panic!("lo program: {e}"));
    fs::create_dir_all(lo.join("share/fonts")).unwrap_or_else(|e| panic!("lo fonts: {e}"));
    fs::write(lo.join("share/fonts/pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|e| panic!("fontconfig: {e}"));
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap_or_else(|e| panic!("state: {e}"));
    (EngineConfig::new(state, bridge, lo.join("program")), trace)
}

#[test]
fn partial_input_acceptance_marks_dirty_and_arms_recovery() {
    use pho_docs_engine::RecoveryStore;

    for (failure, number, text, accepted, expected_events) in [
        ("input", 1, "rejected", "", vec!["input"]),
        ("end", 1, "accepted-first", "accepted-first", vec!["input", "end"]),
        ("input", 2, "", "", vec!["input", "end", "input"]),
        ("none", 0, "normal-success", "normal-success", vec!["input", "end"]),
    ] {
        let first_chunk = "a".repeat(4000);
        let multi = format!("{first_chunk}rejected-last");
        let (text, accepted) = if number == 2 { (multi.as_str(), first_chunk.as_str()) } else { (text, accepted) };
        let dir = TestDir::new("partial-input-authority");
        let (config, trace) = partial_input_trace_config(&dir, failure, number);
        let original = include_bytes!("../../../sample/p0/hello.odt");
        let source = dir.user_doc("partial.odt", original);
        let recovery = RecoveryStore::new(&config.state_root, config.recovery_limits);
        let key = RecoveryStore::key_for_path(&source);
        let prior = recovery.write_draft(&key, original, true).unwrap_or_else(|e| panic!("prior draft: {e}"));
        let before = fs::read(&prior).unwrap_or_else(|e| panic!("prior: {e}"));
        let mut ws = Workspace::new(None, Some(config));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("open: {e}"));
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.recovery_dialog = false;
        assert!(!doc.is_dirty() && doc.last_edit.is_none() && doc.autosave_enabled());
        assert!(doc.page_geometry.is_some());
        doc.generate_print_preview().unwrap_or_else(|e| panic!("preview: {e}"));
        assert!(doc.print_preview.as_ref().is_some_and(|preview| preview.is_current()));

        // Empty input stays clean and does not touch the actual bridge.
        let trace_before = status_input_trace(&trace);
        doc.insert_text("").unwrap_or_else(|e| panic!("empty: {e}"));
        assert_eq!(status_input_trace(&trace), trace_before);
        assert!(!doc.is_dirty() && doc.last_edit.is_none());

        let started = Instant::now();
        let result = doc.insert_text(text);
        let completed = Instant::now();
        if failure == "none" {
            assert!(result.is_ok());
        } else {
            assert!(matches!(result, Err(EngineError::Bridge { code, .. }) if code == "input_failed"));
        }
        // Check exact requests (including no orphan End after refused Input).
        let actual = status_input_trace(&trace).into_iter().skip(trace_before.len()).collect::<Vec<_>>();
        let events = actual.iter().map(|row| row.split('|').nth(1).unwrap_or_default()).collect::<Vec<_>>();
        assert_eq!(events, expected_events);
        assert_eq!(actual[0], format!("ext_text_input|input||||{}||", if number == 2 { first_chunk.as_str() } else { text }));
        if number == 2 {
            assert_eq!(actual[2], "ext_text_input|input||||rejected-last||");
        }
        assert!(doc.page_geometry.is_none() && doc.needs_paint);
        assert!(doc.print_preview.as_ref().is_some_and(|preview| preview.stale));
        assert!(!doc.core_crashed);
        assert_eq!(fs::read(&source).unwrap_or_default(), original);
        assert_eq!(fs::read(&prior).unwrap_or_default(), before, "no immediate replacement of prior recovery");

        if accepted.is_empty() {
            assert!(!doc.is_dirty() && doc.last_edit.is_none(), "predispatch rejection must remain clean");
            assert!(!doc.autosave_if_due(completed + AUTOSAVE_DELAY).unwrap_or_else(|e| panic!("clean timer: {e}")));
            assert_eq!(fs::read(&prior).unwrap_or_default(), before);
        } else {
            assert!(doc.is_dirty(), "an accepted Input is persistent even if End or a subsequent Input fails");
            assert_eq!(doc.window_title(), "partial.odt * — PHO Docs");
            let edit = doc.last_edit.unwrap_or_else(|| panic!("accepted input must arm recovery"));
            assert!(edit >= started && edit <= completed);
            assert!(!doc.autosave_if_due(edit).unwrap_or_else(|e| panic!("early timer: {e}")));
            assert_eq!(fs::read(&prior).unwrap_or_default(), before);
            assert!(doc.autosave_if_due(edit + AUTOSAVE_DELAY).unwrap_or_else(|e| panic!("due timer: {e}")));
            assert!(doc.is_dirty() && doc.last_edit.is_none() && doc.recovery_draft_exists());
            let saved = fs::read(recovery.draft_path(&key).unwrap_or_else(|| panic!("recovery draft"))).unwrap_or_default();
            assert!(saved.windows(accepted.len()).any(|window| window == accepted.as_bytes()), "accepted fake text exported in valid ODT");
            assert!(!saved.windows(b"rejected-last".len()).any(|window| window == b"rejected-last"));
            assert_eq!(fs::read(&source).unwrap_or_default(), original, "autosave never replaces source");
        }
    }
}

mod ext_text_fault {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../engine/tests/fixtures/ext_text_fault.rs"));
}

#[test]
fn ext_text_input_uncertainty_does_not_automatically_reopen_older_document() {
    let mut violations = Vec::new();
    for (fault, fail_at, prior_present, untitled) in [
        ("eof", 1, false, false),
        ("partial", 2, false, false),
        ("eof", 2, true, false),
        ("state", 2, true, false),
        ("generic", 1, true, false),
        ("case", 3, true, false),
        ("eof", 1, false, true),
    ] {
        let dir = TestDir::new("uncertain-text-ui");
        let mut config = dir.config();
        let trace = dir.path().join("text-fault-trace");
        let base = fs::read_to_string(&config.bridge).expect("fixture");
        let script = ext_text_fault::inject(&base, &trace, fail_at, fault);
        let input = dir.path().join("text-fault.input");
        let bridge = dir.path().join("text-fault.py");
        fs::write(&input, script).expect("nonexecutable fixture");
        fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).expect("mode");
        assert!(std::process::Command::new("/bin/cp").args(["-T", "--"]).arg(&input).arg(&bridge).status().expect("fixture copy").success());
        fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).expect("executable");
        fs::remove_file(input).expect("remove input");
        config.bridge = bridge;
        let original = include_bytes!("../../../sample/p0/hello.odt");
        let prior = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
        let named_source = (!untitled).then(|| dir.user_doc("uncertain.odt", original));
        let recovery = pho_docs_engine::RecoveryStore::new(&config.state_root, config.recovery_limits);
        if prior_present {
            let key = pho_docs_engine::RecoveryStore::key_for_path(named_source.as_ref().expect("named prior draft"));
            let draft = recovery.draft_path(&key).expect("valid key");
            assert_eq!(recovery.write_draft(&key, prior, true).expect("valid prior draft"), draft);
        }
        let state = config.state_root.clone();
        let mut ws = Workspace::new(None, Some(config));
        let id = if let Some(source) = &named_source { ws.open_path_from_root(source).expect("open") } else { ws.open_blank().expect("new untitled") };
        let doc = ws.windows.get_mut(id).expect("document");
        assert_eq!(doc.is_untitled(), untitled);
        let source = doc.destination_path().to_owned();
        let original = fs::read(&source).expect("actual saved source or private blank seed");
        if let Some(named) = named_source {
            assert_eq!(source, named);
            assert_eq!(original, include_bytes!("../../../sample/p0/hello.odt"));
        }
        let draft = recovery.draft_path(&pho_docs_engine::RecoveryStore::key_for_path(&source)).expect("valid key");
        doc.recovery_dialog = false;
        assert!(!doc.is_dirty() && doc.last_edit.is_none());
        let lang = if fault == "case" { "vi" } else { "en" };
        assert!(i18n::set_language(lang));
        let private = state.join("pho-docs/session").join(&doc.session_id).join(if untitled { "source.rtf" } else { "source.odt" });
        assert_eq!(fs::read(&private).expect("private source"), original);
        doc.generate_print_preview().expect("prior preview");
        assert!(doc.print_preview.as_ref().is_some_and(|preview| preview.is_current()));
        let text = if fail_at == 3 { format!("{}later", "a".repeat(4000)) } else { "first".to_owned() };
        let result = doc.insert_text(&text);
        let notice = match result {
            Ok(()) => "false success".to_owned(),
            Err(error) => {
                assert!(matches!(error, EngineError::TextInputCompletionUncertain));
                doc.handle_error(error).title
            },
        };
        let events = fs::read_to_string(&trace).expect("trace");
        let opened = events.lines().filter(|l| l.starts_with("open|")).collect::<Vec<_>>();
        let posts = events.lines().filter(|l| l.starts_with("post|")).count();
        assert!(posts >= fail_at, "fault requested post occurred before reply");
        let old_cache_reopened = opened.len() > 1 && opened[0].split('|').next_back() != opened[opened.len()-1].split('|').next_back();
        assert_eq!(fs::read(&source).expect("source"), original);
        assert!(if prior_present { fs::read(&draft).ok().as_deref() == Some(prior) } else { !draft.exists() });
        let fenced = doc.core_crashed && doc.is_dirty() && doc.save_authority_warning() && doc.last_edit.is_none() && opened.len() == 1 && posts == fail_at;
        println!("P03D_UI fault={fault} fail_at={fail_at} prior={prior_present} untitled={untitled} notice={notice:?} open_count={} reopened_different_cache={old_cache_reopened} posts={posts} core_stopped={} dirty={} fenced={fenced}", opened.len(), doc.core_crashed, doc.is_dirty());
        if !fenced {
            violations.push(format!("{fault}/{fail_at}/{prior_present}/{untitled}"));
            continue;
        }
        assert!(doc.text_input_completion_uncertain() && !doc.ordered_command_completion_uncertain());
        assert!(!doc.can_create_snapshot() && !doc.save_authority_status().can_snapshot(false, false));
        assert_eq!(notice, i18n::t("Text input completion uncertain"));
        let dialog = doc.dialog.as_ref().expect("actual notice");
        assert_eq!(dialog.body, i18n::t("The last text input may not have completed. The document core has been stopped. Recent typing and other unsaved edits may not be recoverable. Saving and automatic recovery are paused; any previous recovery drafts were kept. Close the document after checking recovery. If it was previously saved, reopen it to choose recovery. A new unsaved document may not be recoverable."));
        assert!(doc.print_preview.as_ref().is_some_and(|preview| preview.stale));
        assert_eq!(fs::read(&private).expect("private source unchanged"), original);
        // The actual autosave timer remains paused rather than publishing from
        // an older core, even with autosave configured.
        assert!(!doc.autosave_if_due(Instant::now() + AUTOSAVE_DELAY).expect("paused autosave"));
        let target = dir.path().join("new.odt");
        let pdf = dir.path().join("new.pdf");
        if untitled {
            assert!(matches!(doc.save(), Err(EngineError::InvalidDocument(_))), "untitled requires Save As");
        } else {
            assert!(matches!(doc.save(), Err(EngineError::TextInputCompletionUncertain)));
        }
        assert!(matches!(doc.save_as(&target, None), Err(EngineError::TextInputCompletionUncertain)));
        assert!(matches!(doc.export_pdf(&pdf, None), Err(EngineError::TextInputCompletionUncertain)));
        assert!(matches!(doc.generate_print_preview(), Err(EngineError::TextInputCompletionUncertain)));
        assert!(matches!(doc.restore_recovery_draft(), Err(EngineError::TextInputCompletionUncertain)));
        assert!(matches!(doc.discard_draft(), Err(EngineError::TextInputCompletionUncertain)));
        assert!(!target.exists() && !pdf.exists());
        assert_eq!(fs::read_to_string(&trace).expect("no further dispatch"), events);
        assert_eq!(fs::read(&source).expect("source"), original);
        assert_eq!(fs::read(&private).expect("private source unchanged"), original);
        assert!(if prior_present { fs::read(&draft).ok().as_deref() == Some(prior) } else { !draft.exists() });
    }
    assert!(i18n::set_language("en"));
    println!("P03D_UI_SUMMARY violations={}", violations.len());
    assert!(violations.is_empty(), "typing ambiguity must stop automatic reopen: {violations:?}");
}
