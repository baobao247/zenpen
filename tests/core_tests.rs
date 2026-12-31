use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use zenpen::config::{
    AppConfig, HotkeyAction, HotkeySpec, Language, SpotlightStyle, Strings, ThemePreset,
    MOD_CTRL_FLAG, MOD_SHIFT_FLAG,
};
use zenpen::geometry::{
    arrow_geometry, arrow_head_points, constrain_freehand_line, constrain_shape_end,
    item_hit_test, shape_exact_bounds, smooth_points,
};
use zenpen::renderer::canvas::{render_non_stacking_highlighter, render_shape_styled, LivePreview};
use zenpen::renderer::{
    copy_rgba_to_bgra_rect, draw_text_onto_pixmap, CanvasRenderer, GdiPlusGuard,
};
use zenpen::state::{AppState, BoardMode, DrawableItem, FadingStroke, ShapeKind, StrokePoint};
use zenpen::win32::shortcuts::write_ico_file;

#[test]
fn test_hotkey_format_and_parse_roundtrip() {
    let spec = HotkeySpec::new(MOD_CTRL_FLAG | MOD_SHIFT_FLAG, b'S' as u32);
    assert_eq!(spec.format(), "Ctrl+Shift+S");
    assert_eq!(HotkeySpec::parse("Ctrl+Shift+S"), Some(spec));
    assert_eq!(HotkeySpec::parse("ctrl + shift + s"), Some(spec));
    assert!(HotkeySpec::parse("").is_none());
    assert!(HotkeySpec::parse("Ctrl+").is_none());
    assert!(HotkeySpec::parse("Ctrl+S+X").is_none());

    let f8 = HotkeySpec::new(MOD_CTRL_FLAG, 0x77);
    assert_eq!(f8.format(), "Ctrl+F8");
    assert_eq!(HotkeySpec::parse("Ctrl+F8"), Some(f8));
}

#[test]
fn test_config_roundtrip_and_corrupt_recovery() {
    let tmp = std::env::temp_dir().join("zenpen_test_config_v2.toml");
    let cfg = AppConfig {
        language: Language::En,
        theme: ThemePreset::Nordic,
        custom_accent: Some([251, 113, 133]),
        toolbar_opacity: 0.85,
        toolbar_scale: 1.15,
        spotlight_style: SpotlightStyle::StageDim,
        fading_duration_secs: 4.2,
        highlighter_opacity: 0.45,
        spotlight_radius: 36.0,
        shape_rounded_rect: false,
        ..AppConfig::default()
    };
    cfg.save_to(&tmp).expect("save config");

    let loaded = AppConfig::load_from(&tmp);
    assert_eq!(loaded.language, Language::En);
    assert_eq!(loaded.theme, ThemePreset::Nordic);
    assert_eq!(loaded.custom_accent, Some([251, 113, 133]));
    assert_eq!(loaded.spotlight_style, SpotlightStyle::StageDim);
    assert!(!loaded.shape_rounded_rect);
    assert!((loaded.toolbar_opacity - 0.85).abs() < 0.01);
    assert!((loaded.toolbar_scale - 1.15).abs() < 0.01);
    assert!((loaded.fading_duration_secs - 4.2).abs() < 0.01);
    assert!((loaded.highlighter_opacity - 0.45).abs() < 0.01);
    assert!((loaded.spotlight_radius - 36.0).abs() < 0.01);

    // Backward-compatibility: v1.0 TOML without new v2.0 fields loads cleanly.
    std::fs::write(&tmp, "language = \"En\"\nfading_duration_secs = 3.0\n").expect("write v1");
    let v1 = AppConfig::load_from(&tmp);
    assert_eq!(v1.language, Language::En);
    assert_eq!(v1.theme, ThemePreset::Obsidian);
    assert!(v1.shape_rounded_rect);
    assert_eq!(v1.spotlight_style, SpotlightStyle::Halo);

    // Corrupt file should gracefully fall back to sanitized defaults without panicking.
    std::fs::write(&tmp, "{{{{not valid toml!!!!").expect("write corrupt");
    let recovered = AppConfig::load_from(&tmp);
    assert_eq!(recovered.language, Language::Vi);
    assert!((recovered.fading_duration_secs - 2.0).abs() < 0.01);

    // Extreme values clamped safely.
    let mut extreme = AppConfig {
        fading_duration_secs: f32::NAN,
        highlighter_opacity: 999.0,
        spotlight_radius: -10.0,
        toolbar_opacity: 0.01,
        toolbar_scale: 99.0,
        screenshot_dir: "   ".to_string(),
        ..AppConfig::default()
    };
    extreme.sanitize();
    assert!((extreme.fading_duration_secs - 2.0).abs() < 0.01);
    assert!(extreme.highlighter_opacity <= 0.70);
    assert!(extreme.spotlight_radius >= 16.0);
    assert!(extreme.toolbar_opacity >= 0.68);
    assert!(extreme.toolbar_scale <= 1.25);
    assert!(!extreme.screenshot_dir.trim().is_empty());

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_theme_presets_and_custom_accent_override() {
    for preset in ThemePreset::ALL {
        let cfg = AppConfig {
            theme: preset,
            ..AppConfig::default()
        };
        let p = cfg.resolved_theme();
        assert_eq!(p.accent, preset.base_palette().accent);
        assert!(!preset.name().is_empty());
    }
    let custom = AppConfig {
        theme: ThemePreset::FrostedLight,
        custom_accent: Some([251, 191, 36]),
        toolbar_opacity: 0.80,
        ..AppConfig::default()
    };
    let resolved = custom.resolved_theme();
    assert!(resolved.is_light);
    assert_eq!(resolved.accent, [251, 191, 36]);
    assert_eq!(resolved.toolbar_alpha, (0.80f32 * 255.0).round() as u8);
}

#[test]
fn test_i18n_completeness() {
    for lang in [Language::Vi, Language::En] {
        let s = Strings::for_lang(lang);
        for action in HotkeyAction::ALL {
            assert!(!s.action_label(action).trim().is_empty());
        }
        assert!(!s.tray_tooltip.is_empty());
        assert!(!s.snip_hint.is_empty());
        assert!(!s.btn_create_shortcuts.is_empty());
    }
}

#[test]
fn test_geometry_barbed_arrow_and_exact_bounds() {
    // 45° snap for line
    let snapped = constrain_shape_end(ShapeKind::Line, (0.0, 0.0), (100.0, 92.0), true);
    assert!((snapped.0 - snapped.1).abs() < 1.0);

    // 15° snap for Shift freehand line
    let fl = constrain_freehand_line((0.0, 0.0), (100.0, 3.0));
    assert!(fl.1.abs() < 1.0);

    // Square snap for rectangle
    let sq = constrain_shape_end(ShapeKind::Rectangle, (10.0, 10.0), (110.0, 50.0), true);
    assert!(((sq.0 - 10.0).abs() - (sq.1 - 10.0).abs()).abs() < 0.01);

    // Zero-length arrow must return None (never NaN/panic)
    assert!(arrow_head_points((50.0, 50.0), (50.0, 50.0), 6.0).is_none());
    assert!(arrow_geometry((50.0, 50.0), (50.0, 50.0), 6.0).is_none());

    // Shaft must stop strictly BEFORE the tip across multiple angles!
    for deg in (0..360).step_by(30) {
        let rad = (deg as f32).to_radians();
        let start = (100.0, 100.0);
        let end = (100.0 + 140.0 * rad.cos(), 100.0 + 140.0 * rad.sin());
        let g = arrow_geometry(start, end, 6.0).expect("valid arrow");
        let len_full = ((end.0 - start.0).powi(2) + (end.1 - start.1).powi(2)).sqrt();
        let len_shaft =
            ((g.shaft_end.0 - start.0).powi(2) + (g.shaft_end.1 - start.1).powi(2)).sqrt();
        assert!(
            len_shaft < len_full,
            "shaft poked past tip at {deg} deg: {len_shaft} >= {len_full}"
        );
        let bb = shape_exact_bounds(ShapeKind::Arrow, start, end, 6.0);
        for v in g.head {
            assert!(v.0.is_finite() && v.1.is_finite());
            assert!(
                v.0 >= bb.min_x && v.0 <= bb.max_x && v.1 >= bb.min_y && v.1 <= bb.max_y,
                "arrowhead vertex {v:?} outside exact bounds {bb:?}"
            );
        }
    }
}

#[test]
fn test_smooth_points_and_stress_10k() {
    assert!(smooth_points(&[]).is_empty());
    assert_eq!(smooth_points(&[StrokePoint::new(5.0, 7.0, 1.0)]).len(), 1);

    let pts: Vec<StrokePoint> = (0..10_000)
        .map(|i| StrokePoint::new(-500.0 + i as f32 * 0.25, (i as f32 * 0.05).sin() * 120.0, 1.0))
        .collect();
    let smoothed = smooth_points(&pts);
    assert!(!smoothed.is_empty());
    assert!(smoothed.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
}

#[test]
fn test_eraser_hit_test_all_items_including_filled_and_badge() {
    let stroke = DrawableItem::new_freehand(
        vec![StrokePoint::new(10.0, 10.0, 1.0), StrokePoint::new(110.0, 10.0, 1.0)],
        [255, 0, 0],
        4.0,
        false,
    );
    assert!(item_hit_test(&stroke, 60.0, 12.0, 8.0));
    assert!(!item_hit_test(&stroke, 60.0, 50.0, 8.0));

    let rect_hollow =
        DrawableItem::new_shape(ShapeKind::Rectangle, (20.0, 20.0), (120.0, 100.0), [0, 255, 0], 4.0);
    assert!(item_hit_test(&rect_hollow, 70.0, 20.0, 6.0));
    assert!(!item_hit_test(&rect_hollow, 70.0, 60.0, 6.0));

    let rect_filled = DrawableItem::new_shape_styled(
        ShapeKind::Rectangle,
        (20.0, 20.0),
        (120.0, 100.0),
        [0, 255, 0],
        4.0,
        true,
        false,
        true,
    );
    assert!(item_hit_test(&rect_filled, 70.0, 60.0, 4.0));

    let badge = DrawableItem::new_step_badge(200.0, 200.0, 1, [56, 189, 248], 18.0);
    assert!(item_hit_test(&badge, 205.0, 205.0, 4.0));
    assert!(!item_hit_test(&badge, 260.0, 260.0, 4.0));
}

#[test]
fn test_step_badge_counter_and_undo_redo() {
    let mut state = AppState::new();
    assert_eq!(state.step_counter, 1);
    state.place_step_badge(50.0, 50.0, 1.0);
    state.place_step_badge(100.0, 50.0, 1.0);
    assert_eq!(state.step_counter, 3);
    assert_eq!(state.items.len(), 2);

    assert!(state.undo());
    assert_eq!(state.step_counter, 2);
    assert!(state.redo());
    assert_eq!(state.step_counter, 3);

    assert!(state.clear_all());
    assert_eq!(state.step_counter, 1);
    assert!(state.undo());
    assert_eq!(state.step_counter, 3);
}

#[test]
fn test_undo_redo_including_clear_and_erase_batch() {
    let mut state = AppState::new();
    let s1 = DrawableItem::new_freehand(
        vec![StrokePoint::new(0.0, 0.0, 1.0), StrokePoint::new(50.0, 0.0, 1.0)],
        [255, 0, 0],
        4.0,
        false,
    );
    let s2 = DrawableItem::new_freehand(
        vec![StrokePoint::new(0.0, 20.0, 1.0), StrokePoint::new(50.0, 20.0, 1.0)],
        [0, 255, 0],
        4.0,
        false,
    );
    state.push_item(s1);
    state.push_item(s2);
    assert_eq!(state.items.len(), 2);

    state.begin_erase_gesture();
    assert!(state.erase_at(25.0, 10.0, 18.0).is_some());
    state.end_erase_gesture();
    assert_eq!(state.items.len(), 0);

    assert!(state.undo());
    assert_eq!(state.items.len(), 2);

    assert!(state.clear_all());
    assert_eq!(state.items.len(), 0);
    assert!(state.undo());
    assert_eq!(state.items.len(), 2);
    assert!(state.redo());
    assert_eq!(state.items.len(), 0);

    assert_eq!(state.cycle_board_mode(), BoardMode::Whiteboard);
    assert_eq!(state.cycle_board_mode(), BoardMode::Blackboard);
    assert_eq!(state.cycle_board_mode(), BoardMode::Transparent);
}

#[test]
fn test_fading_stroke_lifecycle() {
    let mut state = AppState::new();
    let t0 = Instant::now();
    state.fading_strokes.push(FadingStroke::new(
        vec![StrokePoint::new(10.0, 10.0, 1.0), StrokePoint::new(40.0, 40.0, 1.0)],
        [255, 60, 60],
        5.0,
        t0,
        1.5,
    ));
    assert!(state.prune_fading_strokes(t0 + Duration::from_millis(500)));
    assert_eq!(state.fading_strokes.len(), 1);
    assert!(!state.prune_fading_strokes(t0 + Duration::from_millis(1600)));
    assert!(state.fading_strokes.is_empty());
}

#[test]
fn test_non_stacking_highlighter_alpha_invariance() {
    let mut dst = Pixmap::new(200, 100).unwrap();
    let mut scratch = Pixmap::new(1, 1).unwrap();
    let pts = vec![
        StrokePoint::new(20.0, 50.0, 1.0),
        StrokePoint::new(160.0, 50.0, 1.0),
        StrokePoint::new(20.0, 50.0, 1.0),
        StrokePoint::new(160.0, 50.0, 1.0),
    ];
    let opacity = 0.36;
    render_non_stacking_highlighter(&mut dst, &mut scratch, &pts, [255, 214, 10], 24.0, opacity);

    let center_idx = (50 * 200 + 90) * 4;
    let alpha = dst.data()[center_idx + 3];
    let expected = (255.0 * opacity).round() as i32;
    assert!(
        (alpha as i32 - expected).abs() <= 2,
        "expected uniform alpha ~{expected}, got {alpha}"
    );
}

#[test]
fn test_regional_compositing_matches_full_frame() {
    let mut state = AppState::new();
    state.tool = zenpen::state::Tool::Pen;
    state.push_item(DrawableItem::new_shape_styled(
        ShapeKind::Rectangle,
        (20.0, 20.0),
        (140.0, 100.0),
        [56, 189, 248],
        4.0,
        true,
        true,
        true,
    ));

    let live = LivePreview::Shape {
        kind: ShapeKind::Arrow,
        start: (40.0, 150.0),
        end: (200.0, 180.0),
        color: [255, 59, 92],
        width: 5.0,
        filled: false,
        dashed: false,
        rounded: true,
    };

    let now = Instant::now();
    let mut r_full = CanvasRenderer::new(260, 220);
    r_full.render_frame(&state, Some(&live), None, None, 0.36, now, 1.0);

    let mut r_reg = CanvasRenderer::new(260, 220);
    // First populate base frame, then perform regional update.
    r_reg.render_frame(&state, None, None, None, 0.36, now, 1.0);
    r_reg.render_frame_region(
        &state,
        Some(&live),
        None,
        None,
        0.36,
        now,
        1.0,
        Some((10, 110, 250, 215)),
        None,
    );

    assert_eq!(r_full.composite.data(), r_reg.composite.data());
}

#[test]
fn test_styled_shapes_and_badge_render_pixels() {
    let _guard = GdiPlusGuard::init().expect("GdiPlus init");
    let mut pm = Pixmap::new(320, 180).unwrap();
    render_shape_styled(
        &mut pm,
        ShapeKind::Arrow,
        (20.0, 40.0),
        (160.0, 40.0),
        [255, 59, 92],
        5.0,
        false,
        false,
        true,
    );
    let lit = pm.data().as_chunks::<4>().0.iter().filter(|p| p[3] > 20).count();
    assert!(lit > 400, "expected rendered arrow pixels, got {lit}");
}

#[test]
fn test_bgra_swizzle_dirty_rect() {
    let mut pm = Pixmap::new(4, 4).unwrap();
    let d = pm.data_mut();
    let idx = (4 + 2) * 4;
    d[idx] = 10;
    d[idx + 1] = 20;
    d[idx + 2] = 30;
    d[idx + 3] = 255;

    let mut dst = vec![0u8; 4 * 4 * 4];
    copy_rgba_to_bgra_rect(d, &mut dst, 4, 4, 2, 1, 3, 2);
    assert_eq!(&dst[idx..idx + 4], &[30, 20, 10, 255]);
    assert_eq!(&dst[0..4], &[0, 0, 0, 0]);
}

#[test]
fn test_gdiplus_vietnamese_text_renders_pixels() {
    let _guard = GdiPlusGuard::init().expect("GdiPlus init");
    let mut pm = Pixmap::new(420, 96).unwrap();
    let (mw, mh) = draw_text_onto_pixmap(
        &mut pm,
        "Tiếng Việt ệ ữ ắ Đ",
        16.0,
        16.0,
        28.0,
        [255, 255, 255, 255],
        "Segoe UI",
    );
    assert!(mw > 80.0 && mh > 20.0, "unexpected measure: {mw}x{mh}");
    let lit_pixels = pm
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 32)
        .count();
    assert!(lit_pixels > 200, "expected rendered text pixels, got {lit_pixels}");
}

#[test]
fn test_ico_generation_valid_header() {
    let tmp = std::env::temp_dir().join("zenpen_test_icon.ico");
    write_ico_file(&tmp).expect("write ico");
    let bytes = std::fs::read(&tmp).expect("read ico");
    assert!(bytes.len() > 2000, "ico too small: {}", bytes.len());
    assert_eq!(&bytes[0..4], &[0, 0, 1, 0]); // valid ICONDIR header
    assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 4); // 4 icon sizes
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_multi_page_scratchpad_isolation() {
    let mut state = AppState::new();
    assert_eq!(state.active_page, 0);
    state.place_step_badge(10.0, 10.0, 1.0);
    state.place_step_badge(20.0, 20.0, 1.0);
    assert_eq!(state.page_item_counts(), [2, 0, 0]);

    // Switch to page 2: starts empty with step counter 1.
    assert_eq!(state.next_page(), 1);
    assert_eq!(state.items.len(), 0);
    assert_eq!(state.step_counter, 1);
    state.place_step_badge(50.0, 50.0, 1.0);
    assert_eq!(state.page_item_counts(), [2, 1, 0]);

    // Undo on page 2 must NOT touch page 1.
    assert!(state.undo());
    assert_eq!(state.page_item_counts(), [2, 0, 0]);

    // Back to page 1: items & step counter preserved!
    assert_eq!(state.prev_page(), 0);
    assert_eq!(state.items.len(), 2);
    assert_eq!(state.step_counter, 3);
}

#[test]
fn test_betatest001_config_magnifier_and_timer() {
    let tmp = std::env::temp_dir().join("zenpen_test_betatest001.toml");
    let cfg = AppConfig {
        spotlight_style: SpotlightStyle::Magnifier,
        magnifier_zoom: 3.0,
        countdown_minutes: 15,
        ..AppConfig::default()
    };
    cfg.save_to(&tmp).expect("save");
    let loaded = AppConfig::load_from(&tmp);
    assert_eq!(loaded.spotlight_style, SpotlightStyle::Magnifier);
    assert!((loaded.magnifier_zoom - 3.0).abs() < 0.01);
    assert_eq!(loaded.countdown_minutes, 15);
    assert_eq!(SpotlightStyle::Halo.next(), SpotlightStyle::StageDim);
    assert_eq!(SpotlightStyle::StageDim.next(), SpotlightStyle::Magnifier);
    assert_eq!(SpotlightStyle::Magnifier.next(), SpotlightStyle::Halo);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_universal_auto_fade_item_lifecycle() {
    use zenpen::state::FadingItem;
    let t0 = Instant::now();
    let item = DrawableItem::new_shape(
        ShapeKind::Arrow,
        (10.0, 10.0),
        (120.0, 40.0),
        [56, 189, 248],
        4.0,
    );
    let fi = FadingItem::new(item, t0, 1.5, 1.0);
    assert!((fi.alpha_at(t0 + Duration::from_millis(500)) - 1.0).abs() < 0.001);
    let mid = fi.alpha_at(t0 + Duration::from_millis(2000));
    assert!(mid > 0.1 && mid < 0.9, "expected mid fade alpha, got {mid}");
    assert_eq!(fi.alpha_at(t0 + Duration::from_millis(2600)), 0.0);

    let mut state = AppState::new();
    state.auto_fade_mode = true;
    let badge = DrawableItem::new_step_badge(50.0, 50.0, 1, [255, 59, 92], 16.0);
    assert!(state.push_or_fade_item(badge, 1.0, 1.0));
    assert_eq!(state.items.len(), 0);
    assert_eq!(state.fading_items.len(), 1);
    assert!(!state.prune_fading_strokes(Instant::now() + Duration::from_secs(5)));
    assert!(state.fading_items.is_empty());
}

#[test]
fn test_timed_laser_comet_tail_aging() {
    let t0 = Instant::now();
    let pts = vec![
        StrokePoint::new(0.0, 0.0, 1.0),
        StrokePoint::new(50.0, 0.0, 1.0),
        StrokePoint::new(100.0, 0.0, 1.0),
    ];
    let times = vec![
        t0,
        t0 + Duration::from_millis(800),
        t0 + Duration::from_millis(1600),
    ];
    let fs = FadingStroke::from_timed_points(pts, times, [255, 60, 60], 5.0, 1.5);
    let check_now = t0 + Duration::from_millis(1700);
    assert_eq!(fs.point_alpha_at(0, check_now), 0.0);
    assert!(fs.point_alpha_at(1, check_now) > 0.1);
    assert!(fs.point_alpha_at(2, check_now) > fs.point_alpha_at(1, check_now));
    assert!(fs.alpha_at(check_now) > 0.8);
}

#[test]
fn test_multiline_vietnamese_text_with_bold_and_pill() {
    use zenpen::renderer::text::{draw_multiline_text_styled, measure_multiline_text};
    let _guard = GdiPlusGuard::init().expect("GdiPlus init");
    let (single_w, single_h) = measure_multiline_text("Xin chào", 24.0, "Segoe UI", true);
    let (multi_w, multi_h) = measure_multiline_text("Xin chào\nTiếng Việt ệ ữ ắ", 24.0, "Segoe UI", true);
    assert!(multi_h > single_h * 1.8, "multiline height too small: {multi_h} vs {single_h}");
    assert!(multi_w >= single_w);

    let mut pm = Pixmap::new(420, 140).unwrap();
    draw_multiline_text_styled(
        &mut pm,
        "Dòng 1: Đậm\nDòng 2: Tiếng Việt",
        24.0,
        24.0,
        24.0,
        [248, 250, 252, 255],
        "Segoe UI",
        true,
        true,
    );
    let lit = pm.data().as_chunks::<4>().0.iter().filter(|p| p[3] > 180).count();
    assert!(lit > 3000, "expected rendered pill + text pixels, got {lit}");
}

#[test]
fn test_betatest002_config_fields() {
    let tmp = std::env::temp_dir().join("zenpen_test_betatest002.toml");
    let cfg = AppConfig {
        auto_fade_mode: true,
        auto_fade_hold_secs: 3.2,
        natural_pen_physics: false,
        text_bold_default: true,
        text_pill_default: true,
        ..AppConfig::default()
    };
    cfg.save_to(&tmp).expect("save");
    let loaded = AppConfig::load_from(&tmp);
    assert!(loaded.auto_fade_mode);
    assert!((loaded.auto_fade_hold_secs - 3.2).abs() < 0.01);
    assert!(!loaded.natural_pen_physics);
    assert!(loaded.text_bold_default);
    assert!(loaded.text_pill_default);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_head_to_tail_progressive_fade_math() {
    use zenpen::config::FadeStyle;
    use zenpen::state::FadingItem;

    let t0 = Instant::now();
    let item = DrawableItem::new_freehand(
        vec![StrokePoint::new(10.0, 50.0, 1.0), StrokePoint::new(210.0, 50.0, 1.0)],
        [56, 189, 248],
        5.0,
        false,
    );

    let fi = FadingItem::with_style(item.clone(), t0, 1.0, 2.0, FadeStyle::HeadToTail);
    // During hold period, every segment is fully opaque.
    let during_hold = t0 + Duration::from_millis(500);
    assert!((fi.segment_alpha_at(0.0, during_hold) - 1.0).abs() < 0.001);
    assert!((fi.segment_alpha_at(0.5, during_hold) - 1.0).abs() < 0.001);
    assert!((fi.segment_alpha_at(1.0, during_hold) - 1.0).abs() < 0.001);

    // Mid-fade: head (u=0.0) has dissolved strictly before tail (u=1.0).
    let mid = t0 + Duration::from_millis(2000); // t = 0.5
    let a_head = fi.segment_alpha_at(0.0, mid);
    let a_mid = fi.segment_alpha_at(0.5, mid);
    let a_tail = fi.segment_alpha_at(1.0, mid);
    assert!(a_head <= a_mid && a_mid <= a_tail, "not monotonic: {a_head}, {a_mid}, {a_tail}");
    assert!(a_head < 0.05 && a_tail > 0.95, "expected clear head-to-tail wipe: {a_head} vs {a_tail}");

    // At end of fade, everything is gone.
    let ended = t0 + Duration::from_millis(3100);
    assert_eq!(fi.segment_alpha_at(0.0, ended), 0.0);
    assert_eq!(fi.segment_alpha_at(1.0, ended), 0.0);

    // Uniform style returns identical alpha across all u.
    let fi_u = FadingItem::with_style(item, t0, 1.0, 2.0, FadeStyle::Uniform);
    assert!((fi_u.segment_alpha_at(0.0, mid) - fi_u.segment_alpha_at(1.0, mid)).abs() < 0.0001);
}

#[test]
fn test_head_to_tail_render_freehand_and_arrow() {
    use zenpen::config::FadeStyle;
    use zenpen::renderer::canvas::render_fading_item;
    use zenpen::state::FadingItem;

    let t0 = Instant::now();
    let mid = t0 + Duration::from_millis(2000); // hold=1.0, fade=2.0 -> t=0.5

    // Freehand horizontal stroke from x=20 to x=220.
    let stroke = DrawableItem::new_freehand(
        vec![StrokePoint::new(20.0, 50.0, 1.0), StrokePoint::new(220.0, 50.0, 1.0)],
        [255, 59, 92],
        10.0,
        false,
    );
    let fi_stroke = FadingItem::with_style(stroke, t0, 1.0, 2.0, FadeStyle::HeadToTail);
    let mut pm_stroke = Pixmap::new(260, 100).unwrap();
    render_fading_item(&mut pm_stroke, &fi_stroke, mid, 0.32);

    let head_a = pm_stroke.data()[(50 * 260 + 30) * 4 + 3];
    let tail_a = pm_stroke.data()[(50 * 260 + 210) * 4 + 3];
    assert!(
        head_a < 30 && tail_a > 200,
        "expected freehand head faded ({head_a}) & tail bright ({tail_a})"
    );

    // Arrow from x=20 to x=220.
    let arrow = DrawableItem::new_shape(
        ShapeKind::Arrow,
        (20.0, 50.0),
        (220.0, 50.0),
        [56, 189, 248],
        8.0,
    );
    let fi_arrow = FadingItem::with_style(arrow, t0, 1.0, 2.0, FadeStyle::HeadToTail);
    let mut pm_arrow = Pixmap::new(260, 100).unwrap();
    render_fading_item(&mut pm_arrow, &fi_arrow, mid, 0.32);

    let arrow_head_start_a = pm_arrow.data()[(50 * 260 + 30) * 4 + 3];
    let arrow_tip_a = pm_arrow.data()[(50 * 260 + 205) * 4 + 3];
    assert!(
        arrow_head_start_a < 30 && arrow_tip_a > 200,
        "expected arrow start faded ({arrow_head_start_a}) & tip bright ({arrow_tip_a})"
    );

    // Degenerate single-point freehand and zero-length shape must never panic.
    let single = DrawableItem::new_freehand(vec![StrokePoint::new(50.0, 50.0, 1.0)], [255, 255, 255], 6.0, false);
    let fi_single = FadingItem::with_style(single, t0, 1.0, 2.0, FadeStyle::HeadToTail);
    render_fading_item(&mut pm_stroke, &fi_single, mid, 0.32);
}

#[test]
fn test_betatest003_optimal_defaults_and_fade_style_roundtrip() {
    use zenpen::config::FadeStyle;
    let d = AppConfig::default();
    assert_eq!(d.toolbar_x, -1);
    assert_eq!(d.toolbar_y, -1);
    assert_eq!(d.fade_style, FadeStyle::HeadToTail);
    assert!(d.text_bold_default);
    assert!(d.text_pill_default);
    assert!((d.spotlight_radius - 34.0).abs() < 0.01);
    assert!((d.highlighter_opacity - 0.32).abs() < 0.01);
    assert!((d.auto_fade_hold_secs - 1.4).abs() < 0.01);
    assert!((d.fading_duration_secs - 2.0).abs() < 0.01);
    assert!((d.toolbar_opacity - 0.95).abs() < 0.01);

    let tmp = std::env::temp_dir().join("zenpen_test_betatest003.toml");
    let cfg = AppConfig {
        fade_style: FadeStyle::Uniform,
        ..AppConfig::default()
    };
    cfg.save_to(&tmp).expect("save");
    let loaded = AppConfig::load_from(&tmp);
    assert_eq!(loaded.fade_style, FadeStyle::Uniform);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_betatest004_dot_free_laser_styles() {
    use zenpen::config::LaserStyle;
    use zenpen::renderer::canvas::render_timed_laser;

    let t0 = Instant::now();
    let pts = vec![
        StrokePoint::new(20.0, 60.0, 1.0),
        StrokePoint::new(80.0, 30.0, 1.0),
        StrokePoint::new(150.0, 90.0, 1.0),
        StrokePoint::new(220.0, 50.0, 1.0),
    ];
    let times = vec![
        t0,
        t0 + Duration::from_millis(200),
        t0 + Duration::from_millis(400),
        t0 + Duration::from_millis(600),
    ];
    let now = t0 + Duration::from_millis(700);

    for style in [LaserStyle::NeonGlow, LaserStyle::CrispBeam, LaserStyle::CometTaper] {
        let fs = FadingStroke::from_timed_points_styled(
            pts.clone(),
            times.clone(),
            [255, 59, 92],
            5.0,
            2.0,
            style,
            1.2,
        );
        let mut pm = Pixmap::new(260, 130).unwrap();
        render_timed_laser(&mut pm, &fs, now);
        let lit = pm.data().as_chunks::<4>().0.iter().filter(|p| p[3] > 20).count();
        assert!(lit > 500, "expected seamless laser pixels for {style:?}, got {lit}");

        // 1-point and empty strokes must never panic.
        let one = FadingStroke::from_timed_points_styled(
            vec![StrokePoint::new(50.0, 50.0, 1.0)],
            vec![t0],
            [56, 189, 248],
            5.0,
            2.0,
            style,
            1.0,
        );
        render_timed_laser(&mut pm, &one, now);
        let empty = FadingStroke::from_timed_points_styled(
            vec![],
            vec![],
            [56, 189, 248],
            5.0,
            2.0,
            style,
            1.0,
        );
        render_timed_laser(&mut pm, &empty, now);
    }
}

#[test]
fn test_zero_pop_smooth_stroke_continuity() {
    use zenpen::config::FadeStyle;
    use zenpen::geometry::sample_smooth_stroke;
    use zenpen::renderer::canvas::render_fading_item;
    use zenpen::state::FadingItem;

    let raw = vec![
        StrokePoint::new(20.0, 50.0, 0.8),
        StrokePoint::new(100.0, 20.0, 1.1),
        StrokePoint::new(220.0, 50.0, 0.9),
    ];
    let sampled = sample_smooth_stroke(&raw);
    assert!(sampled.len() > 20, "expected smooth subdivided spline, got {}", sampled.len());
    assert!(sampled.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.pressure.is_finite()));

    let t0 = Instant::now();
    let item = DrawableItem::new_freehand(raw, [56, 189, 248], 8.0, false);
    let fi = FadingItem::with_style(item, t0, 1.0, 1.8, FadeStyle::HeadToTail);

    let mut pm_hold = Pixmap::new(260, 100).unwrap();
    let mut pm_fade_start = Pixmap::new(260, 100).unwrap();
    render_fading_item(&mut pm_hold, &fi, t0 + Duration::from_millis(1000), 0.32);
    render_fading_item(&mut pm_fade_start, &fi, t0 + Duration::from_millis(1002), 0.32);

    // At the exact tail pixel, alpha must be virtually identical (zero visual pop!).
    let tail_hold = pm_hold.data()[(50 * 260 + 215) * 4 + 3] as i32;
    let tail_start = pm_fade_start.data()[(50 * 260 + 215) * 4 + 3] as i32;
    assert!(
        (tail_hold - tail_start).abs() <= 2,
        "expected zero pop at fade start: hold={tail_hold} vs start={tail_start}"
    );
}

#[test]
fn test_betatest004_config_roundtrip() {
    use zenpen::config::LaserStyle;
    let tmp = std::env::temp_dir().join("zenpen_test_betatest004.toml");
    let cfg = AppConfig {
        laser_style: LaserStyle::CometTaper,
        laser_width_scale: 1.6,
        auto_fade_duration_secs: 2.8,
        screenshot_save_file: false,
        screenshot_include_ink: false,
        screenshot_delay_secs: 3,
        ..AppConfig::default()
    };
    cfg.save_to(&tmp).expect("save");
    let loaded = AppConfig::load_from(&tmp);
    assert_eq!(loaded.laser_style, LaserStyle::CometTaper);
    assert!((loaded.laser_width_scale - 1.6).abs() < 0.01);
    assert!((loaded.auto_fade_duration_secs - 2.8).abs() < 0.01);
    assert!(!loaded.screenshot_save_file);
    assert!(!loaded.screenshot_include_ink);
    assert_eq!(loaded.screenshot_delay_secs, 3);

    let mut invalid = AppConfig {
        laser_width_scale: 99.0,
        auto_fade_duration_secs: 0.01,
        screenshot_delay_secs: 7,
        ..AppConfig::default()
    };
    invalid.sanitize();
    assert!((invalid.laser_width_scale - 2.2).abs() < 0.01);
    assert!((invalid.auto_fade_duration_secs - 0.6).abs() < 0.01);
    assert_eq!(invalid.screenshot_delay_secs, 0);
    let _ = std::fs::remove_file(&tmp);
}
