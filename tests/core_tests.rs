use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use zenpen::config::{AppConfig, HotkeyAction, HotkeySpec, Language, Strings, MOD_CTRL_FLAG, MOD_SHIFT_FLAG};
use zenpen::geometry::{arrow_head_points, constrain_shape_end, item_hit_test, smooth_points};
use zenpen::renderer::canvas::render_non_stacking_highlighter;
use zenpen::renderer::{copy_rgba_to_bgra_rect, draw_text_onto_pixmap, GdiPlusGuard};
use zenpen::state::{AppState, BoardMode, DrawableItem, FadingStroke, ShapeKind, StrokePoint};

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
    let tmp = std::env::temp_dir().join("zenpen_test_config.toml");
    let cfg = AppConfig {
        language: Language::En,
        fading_duration_secs: 4.2,
        highlighter_opacity: 0.45,
        spotlight_radius: 36.0,
        ..AppConfig::default()
    };
    cfg.save_to(&tmp).expect("save config");

    let loaded = AppConfig::load_from(&tmp);
    assert_eq!(loaded.language, Language::En);
    assert!((loaded.fading_duration_secs - 4.2).abs() < 0.01);
    assert!((loaded.highlighter_opacity - 0.45).abs() < 0.01);
    assert!((loaded.spotlight_radius - 36.0).abs() < 0.01);

    // Corrupt file should gracefully fall back to sanitized defaults without panicking.
    std::fs::write(&tmp, "{{{{not valid toml!!!!").expect("write corrupt");
    let recovered = AppConfig::load_from(&tmp);
    assert_eq!(recovered.language, Language::Vi);
    assert!((recovered.fading_duration_secs - 2.5).abs() < 0.01);

    // Extreme values clamped safely.
    let mut extreme = AppConfig {
        fading_duration_secs: f32::NAN,
        highlighter_opacity: 999.0,
        spotlight_radius: -10.0,
        screenshot_dir: "   ".to_string(),
        ..AppConfig::default()
    };
    extreme.sanitize();
    assert!((extreme.fading_duration_secs - 2.5).abs() < 0.01);
    assert!(extreme.highlighter_opacity <= 0.70);
    assert!(extreme.spotlight_radius >= 16.0);
    assert!(!extreme.screenshot_dir.trim().is_empty());

    let _ = std::fs::remove_file(&tmp);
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
    }
}

#[test]
fn test_geometry_shift_snap_and_zero_length_arrow() {
    // 45° snap for line
    let snapped = constrain_shape_end(ShapeKind::Line, (0.0, 0.0), (100.0, 92.0), true);
    assert!((snapped.0 - snapped.1).abs() < 1.0);

    // Square snap for rectangle
    let sq = constrain_shape_end(ShapeKind::Rectangle, (10.0, 10.0), (110.0, 50.0), true);
    assert!(((sq.0 - 10.0).abs() - (sq.1 - 10.0).abs()).abs() < 0.01);

    // Negative direction square snap
    let nsq = constrain_shape_end(ShapeKind::Ellipse, (100.0, 100.0), (20.0, 60.0), true);
    assert_eq!(nsq, (20.0, 20.0));

    // Zero-length arrow must return None (never NaN/panic)
    assert!(arrow_head_points((50.0, 50.0), (50.0, 50.0), 6.0).is_none());
    let head = arrow_head_points((0.0, 0.0), (120.0, 0.0), 6.0).expect("valid arrow");
    assert_eq!(head[0], (120.0, 0.0));
    for v in head {
        assert!(v.0.is_finite() && v.1.is_finite());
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
fn test_eraser_hit_test_all_items() {
    let stroke = DrawableItem::new_freehand(
        vec![StrokePoint::new(10.0, 10.0, 1.0), StrokePoint::new(110.0, 10.0, 1.0)],
        [255, 0, 0],
        4.0,
        false,
    );
    assert!(item_hit_test(&stroke, 60.0, 12.0, 8.0));
    assert!(!item_hit_test(&stroke, 60.0, 50.0, 8.0));

    let rect = DrawableItem::new_shape(ShapeKind::Rectangle, (20.0, 20.0), (120.0, 100.0), [0, 255, 0], 4.0);
    assert!(item_hit_test(&rect, 70.0, 20.0, 6.0)); // top edge
    assert!(!item_hit_test(&rect, 70.0, 60.0, 6.0)); // hollow center

    let ellipse = DrawableItem::new_shape(ShapeKind::Ellipse, (200.0, 200.0), (300.0, 300.0), [0, 0, 255], 4.0);
    assert!(item_hit_test(&ellipse, 250.0, 200.0, 6.0)); // perimeter
    assert!(!item_hit_test(&ellipse, 250.0, 250.0, 6.0)); // hollow center

    let txt = DrawableItem::new_text(400.0, 300.0, "Hello".into(), [255, 255, 255], 24.0, 80.0, 30.0);
    assert!(item_hit_test(&txt, 430.0, 315.0, 4.0));
    assert!(!item_hit_test(&txt, 600.0, 315.0, 4.0));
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

    // Erase both in one gesture
    state.begin_erase_gesture();
    assert!(state.erase_at(25.0, 10.0, 18.0).is_some());
    state.end_erase_gesture();
    assert_eq!(state.items.len(), 0);

    // Undo erase restores both items
    assert!(state.undo());
    assert_eq!(state.items.len(), 2);

    // Clear all, then Undo Clear restores both items
    assert!(state.clear_all());
    assert_eq!(state.items.len(), 0);
    assert!(state.undo());
    assert_eq!(state.items.len(), 2);
    assert!(state.redo());
    assert_eq!(state.items.len(), 0);

    // Cycle board mode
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
    // Draw a stroke that doubles back over itself repeatedly; alpha at overlap MUST stay uniform (~0.36 * 255).
    let mut dst = Pixmap::new(200, 100).unwrap();
    let mut scratch = Pixmap::new(200, 100).unwrap();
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
fn test_bgra_swizzle_dirty_rect() {
    let mut pm = Pixmap::new(4, 4).unwrap();
    let d = pm.data_mut();
    // Pixel (2, 1): RGBA = (10, 20, 30, 255)
    let idx = (4 + 2) * 4;
    d[idx] = 10;
    d[idx + 1] = 20;
    d[idx + 2] = 30;
    d[idx + 3] = 255;

    let mut dst = vec![0u8; 4 * 4 * 4];
    copy_rgba_to_bgra_rect(d, &mut dst, 4, 4, 2, 1, 3, 2);
    assert_eq!(&dst[idx..idx + 4], &[30, 20, 10, 255]);
    // Outside dirty rect remains zero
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
