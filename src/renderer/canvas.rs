use crate::config::{FadeStyle, LaserStyle};
use crate::geometry::{
    arrow_geometry, filter_points, sample_smooth_stroke, sample_smooth_timed_points,
};
use crate::renderer::text::{
    draw_multiline_text_styled, draw_text_onto_pixmap, draw_text_onto_pixmap_styled,
    measure_text_styled,
};
use crate::state::{
    AppState, BoardMode, BoundingBox, DrawableItem, FadingItem, FadingStroke, ShapeKind,
    StrokePoint,
};
use std::time::Instant;
use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, StrokeDash, Transform,
};

#[derive(Debug, Clone)]
pub enum LivePreview {
    Freehand {
        points: Vec<StrokePoint>,
        color: [u8; 3],
        width: f32,
        is_highlighter: bool,
        is_fading: bool,
    },
    Shape {
        kind: ShapeKind,
        start: (f32, f32),
        end: (f32, f32),
        color: [u8; 3],
        width: f32,
        filled: bool,
        dashed: bool,
        rounded: bool,
    },
}

#[derive(Debug, Clone)]
pub struct BrushRing {
    pub x: f32,
    pub y: f32,
    pub diameter: f32,
    pub color: [u8; 3],
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct CanvasToast {
    pub text: String,
    pub expires_at: Instant,
}

#[derive(Debug, Clone, Copy)]
pub struct CursorPreview {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: [u8; 3],
    pub is_eraser: bool,
}

/// High-efficiency two-layer CPU SIMD canvas renderer.
/// Eliminates the permanent 9+ MB full-screen scratch buffer by allocating compact tight-bbox
/// scratch pixmaps only while rasterizing non-stacking highlighter strokes.
pub struct CanvasRenderer {
    pub width: u32,
    pub height: u32,
    pub static_layer: Pixmap,
    pub composite: Pixmap,
    pub static_dirty: bool,
}

impl CanvasRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            static_layer: Pixmap::new(w, h).expect("allocate static_layer"),
            composite: Pixmap::new(w, h).expect("allocate composite"),
            static_dirty: true,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        *self = Self::new(w, h);
    }

    pub fn invalidate_static(&mut self) {
        self.static_dirty = true;
    }

    pub fn rebuild_static(&mut self, state: &AppState, highlighter_opacity: f32) {
        self.static_layer.fill(Color::TRANSPARENT);
        if !state.ink_hidden {
            for item in &state.items {
                render_item(&mut self.static_layer, item, highlighter_opacity);
            }
        }
        self.static_dirty = false;
    }

    fn backdrop_rgba(state: &AppState) -> [u8; 4] {
        match state.board_mode {
            BoardMode::Whiteboard => [248, 250, 252, 255],
            BoardMode::Blackboard => [17, 20, 27, 255],
            BoardMode::Transparent => {
                if state.tool.is_click_through() {
                    [0, 0, 0, 0]
                } else {
                    [0, 0, 0, 1] // invisible 1/255 alpha so Win32 intercepts 100% of clicks
                }
            }
        }
    }

    /// Renders either the full frame or ONLY a dirty rectangle `(x0, y0, x1, y1)`.
    /// Regional updates cut per-mouse-move frame time dramatically on HiDPI screens.
    #[allow(clippy::too_many_arguments)]
    pub fn render_frame_region(
        &mut self,
        state: &AppState,
        live: Option<&LivePreview>,
        brush_ring: Option<&BrushRing>,
        toast: Option<&CanvasToast>,
        highlighter_opacity: f32,
        now: Instant,
        dpi_scale: f32,
        dirty_clip: Option<(i32, i32, i32, i32)>,
        timer_pill: Option<(&str, bool)>,
    ) {
        if self.static_dirty {
            self.rebuild_static(state, highlighter_opacity);
        }

        let backdrop = Self::backdrop_rgba(state);
        let can_use_region = dirty_clip.is_some()
            && state.fading_strokes.is_empty()
            && state.fading_items.is_empty()
            && brush_ring.is_none()
            && toast.is_none()
            && timer_pill.is_none();

        if let (true, Some((rx0, ry0, rx1, ry1))) = (can_use_region, dirty_clip) {
            let w = self.width as usize;
            let x0 = rx0.clamp(0, self.width as i32) as usize;
            let y0 = ry0.clamp(0, self.height as i32) as usize;
            let x1 = rx1.clamp(0, self.width as i32) as usize;
            let y1 = ry1.clamp(0, self.height as i32) as usize;

            if x1 > x0 && y1 > y0 {
                // Fast row-slice composite of backdrop + static_layer ONLY inside dirty rect.
                let s_data = self.static_layer.data();
                let d_data = self.composite.data_mut();
                let bg_r = backdrop[0] as u32;
                let bg_g = backdrop[1] as u32;
                let bg_b = backdrop[2] as u32;
                let bg_a = backdrop[3] as u32;
                let bg_pre_r = (bg_r * bg_a + 127) / 255;
                let bg_pre_g = (bg_g * bg_a + 127) / 255;
                let bg_pre_b = (bg_b * bg_a + 127) / 255;

                for y in y0..y1 {
                    let start = (y * w + x0) * 4;
                    let end = (y * w + x1) * 4;
                    let s_row = &s_data[start..end];
                    let d_row = &mut d_data[start..end];
                    for (s, d) in s_row
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(d_row.as_chunks_mut::<4>().0.iter_mut())
                    {
                        let sa = s[3] as u32;
                        if sa == 0 {
                            d[0] = bg_pre_r as u8;
                            d[1] = bg_pre_g as u8;
                            d[2] = bg_pre_b as u8;
                            d[3] = bg_a as u8;
                        } else if sa == 255 || bg_a <= 1 {
                            d[0] = s[0];
                            d[1] = s[1];
                            d[2] = s[2];
                            d[3] = s[3];
                        } else {
                            let inv = 255 - sa;
                            d[0] = (s[0] as u32 + (bg_pre_r * inv + 127) / 255).min(255) as u8;
                            d[1] = (s[1] as u32 + (bg_pre_g * inv + 127) / 255).min(255) as u8;
                            d[2] = (s[2] as u32 + (bg_pre_b * inv + 127) / 255).min(255) as u8;
                            d[3] = (sa + (bg_a * inv + 127) / 255).min(255) as u8;
                        }
                    }
                }

                // Draw live preview on top of the updated dirty region.
                if let Some(preview) = live {
                    self.draw_live_preview(preview, highlighter_opacity, now);
                }
                return;
            }
        }

        // Full-frame path.
        self.composite.fill(Color::from_rgba8(
            backdrop[0],
            backdrop[1],
            backdrop[2],
            backdrop[3],
        ));
        let blit = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::SourceOver,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        self.composite.draw_pixmap(
            0,
            0,
            self.static_layer.as_ref(),
            &blit,
            Transform::identity(),
            None,
        );

        for stroke in &state.fading_strokes {
            if stroke.alpha_at(now) > 0.005 {
                render_timed_laser(&mut self.composite, stroke, now);
            }
        }

        for fi in &state.fading_items {
            if fi.alpha_at(now) > 0.005 {
                render_fading_item(&mut self.composite, fi, now, highlighter_opacity);
            }
        }

        if let Some(preview) = live {
            self.draw_live_preview(preview, highlighter_opacity, now);
        }

        if let Some(ring) = brush_ring {
            if now < ring.expires_at {
                render_brush_ring(&mut self.composite, ring, dpi_scale);
            }
        }

        if let Some(t) = toast {
            if now < t.expires_at {
                render_toast_pill(&mut self.composite, &t.text, dpi_scale);
            }
        }

        if let Some((txt, urgent)) = timer_pill {
            render_timer_pill(&mut self.composite, txt, urgent, dpi_scale);
        }
    }

    pub fn draw_cursor_preview(&mut self, preview: &CursorPreview, dpi_scale: f32) {
        render_cursor_preview(&mut self.composite, preview, dpi_scale);
    }

    pub fn draw_mode_badge(&mut self, text: &str, dpi_scale: f32) {
        render_mode_badge(&mut self.composite, text, dpi_scale);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        state: &AppState,
        live: Option<&LivePreview>,
        brush_ring: Option<&BrushRing>,
        toast: Option<&CanvasToast>,
        highlighter_opacity: f32,
        now: Instant,
        dpi_scale: f32,
    ) {
        self.render_frame_region(
            state,
            live,
            brush_ring,
            toast,
            highlighter_opacity,
            now,
            dpi_scale,
            None,
            None,
        );
    }

    fn draw_live_preview(&mut self, preview: &LivePreview, highlighter_opacity: f32, now: Instant) {
        match preview {
            LivePreview::Freehand {
                points,
                color,
                width,
                is_highlighter,
                is_fading,
            } => {
                if *is_fading {
                    let fs = FadingStroke::new(points.clone(), *color, *width, now, 1.0);
                    render_fading_stroke(&mut self.composite, &fs, 1.0);
                } else if *is_highlighter {
                    render_non_stacking_highlighter_tight(
                        &mut self.composite,
                        points,
                        *color,
                        *width,
                        highlighter_opacity,
                    );
                } else {
                    render_pen_stroke(&mut self.composite, points, *color, *width, 255);
                }
            }
            LivePreview::Shape {
                kind,
                start,
                end,
                color,
                width,
                filled,
                dashed,
                rounded,
            } => {
                render_shape_styled(
                    &mut self.composite,
                    *kind,
                    *start,
                    *end,
                    *color,
                    *width,
                    *filled,
                    *dashed,
                    *rounded,
                );
            }
        }
    }
}

fn render_item(dst: &mut Pixmap, item: &DrawableItem, highlighter_opacity: f32) {
    match item {
        DrawableItem::Freehand {
            points,
            color,
            width,
            is_highlighter,
            ..
        } => {
            if *is_highlighter {
                render_non_stacking_highlighter_tight(
                    dst,
                    points,
                    *color,
                    *width,
                    highlighter_opacity,
                );
            } else {
                render_pen_stroke(dst, points, *color, *width, 255);
            }
        }
        DrawableItem::Shape {
            kind,
            start,
            end,
            color,
            width,
            filled,
            dashed,
            rounded,
            ..
        } => render_shape_styled(dst, *kind, *start, *end, *color, *width, *filled, *dashed, *rounded),
        DrawableItem::StepBadge {
            x,
            y,
            number,
            color,
            radius,
            ..
        } => render_step_badge(dst, *x, *y, *number, *color, *radius),
        DrawableItem::Text {
            x,
            y,
            text,
            color,
            font_size,
            bold,
            has_pill,
            ..
        } => {
            draw_multiline_text_styled(
                dst,
                text,
                *x,
                *y,
                *font_size,
                [color[0], color[1], color[2], 255],
                "Segoe UI",
                *bold,
                *has_pill,
            );
        }
    }
}

fn build_smooth_path(points: &[StrokePoint]) -> Option<Path> {
    let pts = filter_points(points, 1.5);
    if pts.is_empty() {
        return None;
    }
    let mut pb = PathBuilder::new();
    if pts.len() == 1 {
        pb.move_to(pts[0].x, pts[0].y);
        pb.line_to(pts[0].x + 0.01, pts[0].y);
        return pb.finish();
    }
    if pts.len() == 2 {
        pb.move_to(pts[0].x, pts[0].y);
        pb.line_to(pts[1].x, pts[1].y);
        return pb.finish();
    }
    pb.move_to(pts[0].x, pts[0].y);
    for i in 1..pts.len() - 1 {
        let mid_x = (pts[i].x + pts[i + 1].x) * 0.5;
        let mid_y = (pts[i].y + pts[i + 1].y) * 0.5;
        pb.quad_to(pts[i].x, pts[i].y, mid_x, mid_y);
    }
    let last = pts[pts.len() - 1];
    pb.line_to(last.x, last.y);
    pb.finish()
}

pub fn render_pen_stroke(
    dst: &mut Pixmap,
    points: &[StrokePoint],
    color: [u8; 3],
    base_width: f32,
    alpha: u8,
) {
    render_pen_stroke_tf(dst, points, color, base_width, alpha, Transform::identity());
}

fn render_pen_stroke_tf(
    dst: &mut Pixmap,
    points: &[StrokePoint],
    color: [u8; 3],
    base_width: f32,
    alpha: u8,
    tf: Transform,
) {
    if points.is_empty() || alpha == 0 {
        return;
    }
    let has_pressure = points.iter().any(|p| (p.pressure - 1.0).abs() > 0.05);

    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], alpha);
    paint.anti_alias = true;

    if !has_pressure || points.len() <= 2 {
        if let Some(path) = build_smooth_path(points) {
            let stroke = Stroke {
                width: base_width.max(1.0),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            dst.stroke_path(&path, &paint, &stroke, tf, None);
        }
        return;
    }

    let pts = sample_smooth_stroke(points);
    if pts.len() < 2 {
        return;
    }
    for w in pts.windows(2) {
        let avg_p = ((w[0].pressure + w[1].pressure) * 0.5).clamp(0.3, 1.75);
        let mut pb = PathBuilder::new();
        pb.move_to(w[0].x, w[0].y);
        pb.line_to(w[1].x, w[1].y);
        if let Some(seg) = pb.finish() {
            let stroke = Stroke {
                width: (base_width * avg_p).max(1.0),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            dst.stroke_path(&seg, &paint, &stroke, tf, None);
        }
    }
}

/// Memory-lean non-stacking highlighter: allocates ONLY a tight bounding-box scratch pixmap
/// (typically tens of KB instead of 9+ MB) and blends onto `dst` once at uniform `opacity`.
pub fn render_non_stacking_highlighter_tight(
    dst: &mut Pixmap,
    points: &[StrokePoint],
    color: [u8; 3],
    width: f32,
    opacity: f32,
) {
    if points.is_empty() || opacity <= 0.0 {
        return;
    }
    let pad = width + 8.0;
    let bb = BoundingBox::from_points(points, pad);
    let Some((x0, y0, x1, y1)) = bb.to_clamped_i32(dst.width(), dst.height()) else {
        return;
    };
    let bw = (x1 - x0) as u32;
    let bh = (y1 - y0) as u32;
    let Some(mut local) = Pixmap::new(bw, bh) else {
        return;
    };
    render_pen_stroke_tf(
        &mut local,
        points,
        color,
        width,
        255,
        Transform::from_translate(-(x0 as f32), -(y0 as f32)),
    );

    let op = opacity.clamp(0.05, 0.95);
    let dw = dst.width() as usize;
    let lw = bw as usize;
    let s_ref = local.data();
    let d_mut = dst.data_mut();
    for ly in 0..bh as usize {
        let dy = y0 as usize + ly;
        for lx in 0..lw {
            let si = (ly * lw + lx) * 4;
            let raw_sa = s_ref[si + 3];
            if raw_sa == 0 {
                continue;
            }
            let di = (dy * dw + (x0 as usize + lx)) * 4;
            let sa = (raw_sa as f32) * op;
            let sr = (s_ref[si] as f32) * op;
            let sg = (s_ref[si + 1] as f32) * op;
            let sb = (s_ref[si + 2] as f32) * op;
            let inv_a = 1.0 - (sa / 255.0);

            d_mut[di] = (sr + d_mut[di] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 1] = (sg + d_mut[di + 1] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 2] = (sb + d_mut[di + 2] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 3] = (sa + d_mut[di + 3] as f32 * inv_a).clamp(0.0, 255.0) as u8;
        }
    }
}

/// Compatibility helper kept for unit tests comparing uniform alpha invariance.
pub fn render_non_stacking_highlighter(
    dst: &mut Pixmap,
    _scratch: &mut Pixmap,
    points: &[StrokePoint],
    color: [u8; 3],
    width: f32,
    opacity: f32,
) {
    render_non_stacking_highlighter_tight(dst, points, color, width, opacity);
}

fn render_item_tf(
    dst: &mut Pixmap,
    item: &DrawableItem,
    highlighter_opacity: f32,
    ox: f32,
    oy: f32,
) {
    match item {
        DrawableItem::Freehand {
            points,
            color,
            width,
            is_highlighter,
            ..
        } => {
            let shifted: Vec<StrokePoint> = points
                .iter()
                .map(|p| StrokePoint::new(p.x - ox, p.y - oy, p.pressure))
                .collect();
            if *is_highlighter {
                render_non_stacking_highlighter_tight(
                    dst,
                    &shifted,
                    *color,
                    *width,
                    highlighter_opacity,
                );
            } else {
                render_pen_stroke(dst, &shifted, *color, *width, 255);
            }
        }
        DrawableItem::Shape {
            kind,
            start,
            end,
            color,
            width,
            filled,
            dashed,
            rounded,
            ..
        } => render_shape_styled(
            dst,
            *kind,
            (start.0 - ox, start.1 - oy),
            (end.0 - ox, end.1 - oy),
            *color,
            *width,
            *filled,
            *dashed,
            *rounded,
        ),
        DrawableItem::StepBadge {
            x,
            y,
            number,
            color,
            radius,
            ..
        } => render_step_badge(dst, x - ox, y - oy, *number, *color, *radius),
        DrawableItem::Text {
            x,
            y,
            text,
            color,
            font_size,
            bold,
            has_pill,
            ..
        } => {
            draw_multiline_text_styled(
                dst,
                text,
                x - ox,
                y - oy,
                *font_size,
                [color[0], color[1], color[2], 255],
                "Segoe UI",
                *bold,
                *has_pill,
            );
        }
    }
}

/// Renders ANY `DrawableItem` (Pen, Highlighter, Shapes, Arrows, Step Badges, Text) with smooth
/// fade alpha using a tight bounding-box scratch buffer during decay (zero permanent RAM cost).
/// Supports both `FadeStyle::HeadToTail` (bead-free max-coverage arc wipe for freehand strokes,
/// directional wipe for shapes/arrows/text/badges) and `FadeStyle::Uniform`.
pub fn render_fading_item(
    dst: &mut Pixmap,
    fi: &FadingItem,
    now: Instant,
    highlighter_opacity: f32,
) {
    let elapsed = now.saturating_duration_since(fi.created_at).as_secs_f32();
    if elapsed <= fi.hold_secs {
        render_item(dst, &fi.item, highlighter_opacity);
        return;
    }
    let overall = fi.alpha_at(now);
    if overall <= 0.005 {
        return;
    }

    if fi.fade_style == FadeStyle::Uniform {
        render_fading_item_uniform(dst, &fi.item, overall, highlighter_opacity);
        return;
    }

    match &fi.item {
        DrawableItem::Freehand {
            points,
            color,
            width,
            is_highlighter,
            ..
        } => {
            render_fading_freehand_head_to_tail(
                dst,
                fi,
                points,
                *color,
                *width,
                *is_highlighter,
                highlighter_opacity,
                now,
            );
        }
        other => {
            let bb = other.bounds().inflated(16.0);
            let Some((x0, y0, x1, y1)) = bb.to_clamped_i32(dst.width(), dst.height()) else {
                return;
            };
            let bw = (x1 - x0) as u32;
            let bh = (y1 - y0) as u32;
            let Some(mut local) = Pixmap::new(bw, bh) else {
                return;
            };
            render_item_tf(&mut local, other, highlighter_opacity, x0 as f32, y0 as f32);

            let bw_f = (bw as f32).max(1.0);
            let bh_f = (bh as f32).max(1.0);
            let data = local.data_mut();
            let lw = bw as usize;

            match other {
                DrawableItem::Shape { start, end, .. } => {
                    let sx = start.0 - x0 as f32;
                    let sy = start.1 - y0 as f32;
                    let dx = end.0 - start.0;
                    let dy = end.1 - start.1;
                    let len_sq = dx * dx + dy * dy;
                    for ly in 0..bh as usize {
                        let fy = ly as f32 - sy;
                        let row_off = ly * lw * 4;
                        let row = &mut data[row_off..row_off + lw * 4];
                        for (lx, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            if px[3] == 0 {
                                continue;
                            }
                            let u = if len_sq >= 1.0 {
                                ((lx as f32 - sx) * dx + fy * dy) / len_sq
                            } else {
                                lx as f32 / bw_f
                            };
                            let a = fi.segment_alpha_at(u, now);
                            if a >= 0.995 {
                                continue;
                            }
                            px[0] = ((px[0] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[1] = ((px[1] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[2] = ((px[2] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[3] = ((px[3] as f32) * a).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
                DrawableItem::Text { .. } => {
                    for ly in 0..bh as usize {
                        let row_off = ly * lw * 4;
                        let row = &mut data[row_off..row_off + lw * 4];
                        for (lx, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            if px[3] == 0 {
                                continue;
                            }
                            let u = lx as f32 / bw_f;
                            let a = fi.segment_alpha_at(u, now);
                            if a >= 0.995 {
                                continue;
                            }
                            px[0] = ((px[0] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[1] = ((px[1] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[2] = ((px[2] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[3] = ((px[3] as f32) * a).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
                DrawableItem::StepBadge { .. } => {
                    for ly in 0..bh as usize {
                        let uy = ly as f32 / bh_f;
                        let row_off = ly * lw * 4;
                        let row = &mut data[row_off..row_off + lw * 4];
                        for (lx, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            if px[3] == 0 {
                                continue;
                            }
                            let u = ((lx as f32 / bw_f) + uy) * 0.5;
                            let a = fi.segment_alpha_at(u, now);
                            if a >= 0.995 {
                                continue;
                            }
                            px[0] = ((px[0] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[1] = ((px[1] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[2] = ((px[2] as f32) * a).clamp(0.0, 255.0) as u8;
                            px[3] = ((px[3] as f32) * a).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
                DrawableItem::Freehand { .. } => unreachable!(),
            }

            let paint = PixmapPaint {
                opacity: 1.0,
                blend_mode: BlendMode::SourceOver,
                quality: tiny_skia::FilterQuality::Nearest,
            };
            dst.draw_pixmap(x0, y0, local.as_ref(), &paint, Transform::identity(), None);
        }
    }
}

fn render_fading_item_uniform(
    dst: &mut Pixmap,
    item: &DrawableItem,
    alpha: f32,
    highlighter_opacity: f32,
) {
    let bb = item.bounds().inflated(16.0);
    let Some((x0, y0, x1, y1)) = bb.to_clamped_i32(dst.width(), dst.height()) else {
        return;
    };
    let bw = (x1 - x0) as u32;
    let bh = (y1 - y0) as u32;
    let Some(mut local) = Pixmap::new(bw, bh) else {
        return;
    };
    render_item_tf(&mut local, item, highlighter_opacity, x0 as f32, y0 as f32);

    let paint = PixmapPaint {
        opacity: alpha.clamp(0.0, 1.0),
        blend_mode: BlendMode::SourceOver,
        quality: tiny_skia::FilterQuality::Nearest,
    };
    dst.draw_pixmap(x0, y0, local.as_ref(), &paint, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn render_fading_freehand_head_to_tail(
    dst: &mut Pixmap,
    fi: &FadingItem,
    points: &[StrokePoint],
    color: [u8; 3],
    width: f32,
    is_highlighter: bool,
    highlighter_opacity: f32,
    now: Instant,
) {
    let pts = sample_smooth_stroke(points);
    let mut cum = Vec::with_capacity(pts.len());
    let mut total_len = 0.0f32;
    if !pts.is_empty() {
        cum.push(0.0);
        for w in pts.windows(2) {
            let dx = w[1].x - w[0].x;
            let dy = w[1].y - w[0].y;
            total_len += (dx * dx + dy * dy).sqrt();
            cum.push(total_len);
        }
    }

    if pts.len() <= 1 || total_len < 1.0 {
        let a = fi.segment_alpha_at(0.5, now);
        if a > 0.005 {
            render_fading_item_uniform(dst, &fi.item, a, highlighter_opacity);
        }
        return;
    }

    let bb = fi.item.bounds().inflated(16.0);
    let Some((x0, y0, x1, y1)) = bb.to_clamped_i32(dst.width(), dst.height()) else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut mask = vec![0u8; bw * bh];

    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;

    let mut any_visible = false;
    for i in 0..pts.len() - 1 {
        let u = ((cum[i] + cum[i + 1]) * 0.5 / total_len).clamp(0.0, 1.0);
        let a = fi.segment_alpha_at(u, now);
        if a <= 0.005 {
            continue;
        }
        let p0 = pts[i];
        let p1 = pts[i + 1];
        let avg_p = ((p0.pressure + p1.pressure) * 0.5).clamp(0.3, 1.75);
        // Keep stroke width 100% locked during fade so geometry never pops or shifts when hold ends.
        let sw = (width * avg_p).max(1.0);
        let pad = sw * 0.5 + 3.0;

        let sx0 = (p0.x.min(p1.x) - pad).floor() as i32;
        let sy0 = (p0.y.min(p1.y) - pad).floor() as i32;
        let sx1 = (p0.x.max(p1.x) + pad).ceil() as i32;
        let sy1 = (p0.y.max(p1.y) + pad).ceil() as i32;

        let cx0 = sx0.clamp(x0, x1);
        let cy0 = sy0.clamp(y0, y1);
        let cx1 = sx1.clamp(x0, x1);
        let cy1 = sy1.clamp(y0, y1);
        if cx1 <= cx0 || cy1 <= cy0 {
            continue;
        }
        let seg_w = (cx1 - cx0) as u32;
        let seg_h = (cy1 - cy0) as u32;
        let Some(mut seg_pm) = Pixmap::new(seg_w, seg_h) else {
            continue;
        };

        let mut pb = PathBuilder::new();
        pb.move_to(p0.x, p0.y);
        pb.line_to(p1.x, p1.y);
        let Some(seg_path) = pb.finish() else {
            continue;
        };
        let stroke = Stroke {
            width: sw,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        seg_pm.stroke_path(
            &seg_path,
            &paint,
            &stroke,
            Transform::from_translate(-(cx0 as f32), -(cy0 as f32)),
            None,
        );

        let seg_data = seg_pm.data();
        let sw_usize = seg_w as usize;
        for ly in 0..seg_h as usize {
            let my = (cy0 - y0) as usize + ly;
            let s_row = &seg_data[ly * sw_usize * 4..(ly + 1) * sw_usize * 4];
            let m_off = my * bw + (cx0 - x0) as usize;
            for (lx, px) in s_row.as_chunks::<4>().0.iter().enumerate() {
                let cov = px[3];
                if cov == 0 {
                    continue;
                }
                let eff = ((cov as f32) * a).round().clamp(0.0, 255.0) as u8;
                let cell = &mut mask[m_off + lx];
                if eff > *cell {
                    *cell = eff;
                    any_visible = true;
                }
            }
        }
    }

    if !any_visible {
        return;
    }

    let op = if is_highlighter {
        highlighter_opacity.clamp(0.05, 0.95)
    } else {
        1.0
    };
    let dw = dst.width() as usize;
    let d_mut = dst.data_mut();
    for ly in 0..bh {
        let dy = y0 as usize + ly;
        let m_row = &mask[ly * bw..(ly + 1) * bw];
        for (lx, &m) in m_row.iter().enumerate() {
            if m == 0 {
                continue;
            }
            let sa = (m as f32) * op;
            let sa_norm = sa / 255.0;
            let sr = color[0] as f32 * sa_norm;
            let sg = color[1] as f32 * sa_norm;
            let sb = color[2] as f32 * sa_norm;
            let inv_a = 1.0 - sa_norm;
            let di = (dy * dw + (x0 as usize + lx)) * 4;

            d_mut[di] = (sr + d_mut[di] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 1] = (sg + d_mut[di + 1] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 2] = (sb + d_mut[di + 2] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 3] = (sa + d_mut[di + 3] as f32 * inv_a).clamp(0.0, 255.0) as u8;
        }
    }
}

fn laser_style_params(style: LaserStyle) -> (f32, f32, f32, f32) {
    // Returns (glow_mult, glow_opacity, core_mult, width_taper_base)
    match style {
        LaserStyle::NeonGlow => (2.5, 0.36, 0.78, 0.50),
        LaserStyle::CrispBeam => (1.55, 0.16, 0.86, 0.72),
        LaserStyle::CometTaper => (2.9, 0.42, 0.88, 0.18),
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_mask_onto(dst: &mut Pixmap, mask: &[u8], x0: i32, y0: i32, bw: usize, bh: usize, rgb: [u8; 3], opacity: f32) {
    let dw = dst.width() as usize;
    let d_mut = dst.data_mut();
    let op = opacity.clamp(0.0, 1.0);
    for ly in 0..bh {
        let dy = y0 as usize + ly;
        let m_row = &mask[ly * bw..(ly + 1) * bw];
        for (lx, &m) in m_row.iter().enumerate() {
            if m == 0 {
                continue;
            }
            let sa = (m as f32) * op;
            let sa_norm = sa / 255.0;
            let sr = rgb[0] as f32 * sa_norm;
            let sg = rgb[1] as f32 * sa_norm;
            let sb = rgb[2] as f32 * sa_norm;
            let inv_a = 1.0 - sa_norm;
            let di = (dy * dw + (x0 as usize + lx)) * 4;

            d_mut[di] = (sr + d_mut[di] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 1] = (sg + d_mut[di + 1] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 2] = (sb + d_mut[di + 2] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[di + 3] = (sa + d_mut[di + 3] as f32 * inv_a).clamp(0.0, 255.0) as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stamp_segment_into_mask(
    mask: &mut [u8],
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    bw: usize,
    p0: StrokePoint,
    p1: StrokePoint,
    sw: f32,
    alpha: f32,
    paint: &Paint,
) -> bool {
    let pad = sw * 0.5 + 3.0;
    let cx0 = ((p0.x.min(p1.x) - pad).floor() as i32).clamp(x0, x1);
    let cy0 = ((p0.y.min(p1.y) - pad).floor() as i32).clamp(y0, y1);
    let cx1 = ((p0.x.max(p1.x) + pad).ceil() as i32).clamp(x0, x1);
    let cy1 = ((p0.y.max(p1.y) + pad).ceil() as i32).clamp(y0, y1);
    if cx1 <= cx0 || cy1 <= cy0 {
        return false;
    }
    let seg_w = (cx1 - cx0) as u32;
    let seg_h = (cy1 - cy0) as u32;
    let Some(mut seg_pm) = Pixmap::new(seg_w, seg_h) else {
        return false;
    };
    let mut pb = PathBuilder::new();
    pb.move_to(p0.x, p0.y);
    pb.line_to(p1.x, p1.y);
    let Some(seg_path) = pb.finish() else {
        return false;
    };
    let stroke = Stroke {
        width: sw.max(1.0),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    seg_pm.stroke_path(
        &seg_path,
        paint,
        &stroke,
        Transform::from_translate(-(cx0 as f32), -(cy0 as f32)),
        None,
    );
    let seg_data = seg_pm.data();
    let sw_usize = seg_w as usize;
    let mut hit = false;
    for ly in 0..seg_h as usize {
        let my = (cy0 - y0) as usize + ly;
        let s_row = &seg_data[ly * sw_usize * 4..(ly + 1) * sw_usize * 4];
        let m_off = my * bw + (cx0 - x0) as usize;
        for (lx, px) in s_row.as_chunks::<4>().0.iter().enumerate() {
            let cov = px[3];
            if cov == 0 {
                continue;
            }
            let eff = ((cov as f32) * alpha).round().clamp(0.0, 255.0) as u8;
            let cell = &mut mask[m_off + lx];
            if eff > *cell {
                *cell = eff;
                hit = true;
            }
        }
    }
    hit
}

/// 100% dot-free seamless comet-tail laser renderer.
/// Uses quadratic midpoint Bézier smoothing + interpolated per-sample timestamps and
/// dual max-coverage alpha masks (glow + core) to eliminate all round-cap overlap dots.
pub fn render_timed_laser(dst: &mut Pixmap, stroke: &FadingStroke, now: Instant) {
    if stroke.points.is_empty() {
        return;
    }
    let (glow_mult, glow_op, core_mult, w_base) = laser_style_params(stroke.laser_style);
    let base_w = (stroke.width * stroke.laser_width_scale.clamp(0.6, 2.2)).max(1.5);
    let core_rgb = [
        stroke.color[0].saturating_add(75),
        stroke.color[1].saturating_add(75),
        stroke.color[2].saturating_add(75),
    ];

    if stroke.points.len() == 1 {
        let a = stroke.point_alpha_at(0, now);
        if a <= 0.01 {
            return;
        }
        let p = stroke.points[0];
        let w_scale = w_base + (1.0 - w_base) * a;
        let mut gp = Paint { anti_alias: true, ..Paint::default() };
        gp.set_color_rgba8(
            stroke.color[0],
            stroke.color[1],
            stroke.color[2],
            ((a * glow_op) * 255.0).round().clamp(0.0, 255.0) as u8,
        );
        let mut pb = PathBuilder::new();
        pb.push_circle(p.x, p.y, (base_w * glow_mult * w_scale * 0.5).max(1.5));
        if let Some(circle) = pb.finish() {
            dst.fill_path(&circle, &gp, FillRule::Winding, Transform::identity(), None);
        }
        let mut cp = Paint { anti_alias: true, ..Paint::default() };
        cp.set_color_rgba8(
            core_rgb[0],
            core_rgb[1],
            core_rgb[2],
            (a * 255.0).round().clamp(0.0, 255.0) as u8,
        );
        let mut pb2 = PathBuilder::new();
        pb2.push_circle(p.x, p.y, (base_w * core_mult * w_scale * 0.5).max(1.0));
        if let Some(circle) = pb2.finish() {
            dst.fill_path(&circle, &cp, FillRule::Winding, Transform::identity(), None);
        }
        return;
    }

    let samples = sample_smooth_timed_points(&stroke.points, &stroke.point_times);
    if samples.len() < 2 {
        return;
    }

    let pad = base_w * glow_mult + 10.0;
    let mut bb = BoundingBox::empty();
    let sample_alphas: Vec<f32> = samples
        .iter()
        .map(|(p, t)| {
            let elapsed = now.saturating_duration_since(*t).as_secs_f32();
            if elapsed >= stroke.duration_secs {
                0.0
            } else {
                bb.min_x = bb.min_x.min(p.x);
                bb.min_y = bb.min_y.min(p.y);
                bb.max_x = bb.max_x.max(p.x);
                bb.max_y = bb.max_y.max(p.y);
                let u = (1.0 - elapsed / stroke.duration_secs).clamp(0.0, 1.0);
                u.powf(1.45)
            }
        })
        .collect();

    if !bb.is_valid() {
        return;
    }
    let Some((x0, y0, x1, y1)) = bb.inflated(pad).to_clamped_i32(dst.width(), dst.height()) else {
        return;
    };
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut glow_mask = vec![0u8; bw * bh];
    let mut core_mask = vec![0u8; bw * bh];

    let mut white_paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    white_paint.set_color_rgba8(255, 255, 255, 255);

    let mut any_visible = false;
    for i in 0..samples.len() - 1 {
        let a = (sample_alphas[i] + sample_alphas[i + 1]) * 0.5;
        if a <= 0.01 {
            continue;
        }
        let p0 = samples[i].0;
        let p1 = samples[i + 1].0;
        let w_scale = w_base + (1.0 - w_base) * a;
        let gw = (base_w * glow_mult * w_scale).max(2.0);
        let cw = (base_w * core_mult * w_scale).max(1.2);
        any_visible |= stamp_segment_into_mask(&mut glow_mask, x0, y0, x1, y1, bw, p0, p1, gw, a, &white_paint);
        any_visible |= stamp_segment_into_mask(&mut core_mask, x0, y0, x1, y1, bw, p0, p1, cw, a, &white_paint);
    }

    if !any_visible {
        return;
    }
    composite_mask_onto(dst, &glow_mask, x0, y0, bw, bh, stroke.color, glow_op);
    composite_mask_onto(dst, &core_mask, x0, y0, bw, bh, core_rgb, 1.0);
}

pub fn render_fading_stroke(dst: &mut Pixmap, stroke: &FadingStroke, alpha: f32) {
    let outer_a = ((alpha * 0.34) * 255.0).round().clamp(0.0, 255.0) as u8;
    let core_a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    render_pen_stroke(dst, &stroke.points, stroke.color, stroke.width * 2.4, outer_a);
    let core_rgb = [
        stroke.color[0].saturating_add(70),
        stroke.color[1].saturating_add(70),
        stroke.color[2].saturating_add(70),
    ];
    render_pen_stroke(
        dst,
        &stroke.points,
        core_rgb,
        (stroke.width * 0.72).max(1.5),
        core_a,
    );
}

fn push_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.552_284_8;
    let x1 = x + w;
    let y1 = y + h;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    if r > 0.01 {
        pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    }
    pb.line_to(x1, y1 - r);
    if r > 0.01 {
        pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    }
    pb.line_to(x + r, y1);
    if r > 0.01 {
        pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    }
    pb.line_to(x, y + r);
    if r > 0.01 {
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    }
    pb.close();
    pb.finish()
}

pub fn render_shape(
    dst: &mut Pixmap,
    kind: ShapeKind,
    start: (f32, f32),
    end: (f32, f32),
    color: [u8; 3],
    width: f32,
) {
    render_shape_styled(dst, kind, start, end, color, width, false, false, true);
}

#[allow(clippy::too_many_arguments)]
pub fn render_shape_styled(
    dst: &mut Pixmap,
    kind: ShapeKind,
    start: (f32, f32),
    end: (f32, f32),
    color: [u8; 3],
    width: f32,
    filled: bool,
    dashed: bool,
    rounded: bool,
) {
    let w = width.max(1.5);
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;

    let dash = if dashed {
        StrokeDash::new(vec![(w * 2.8).max(8.0), (w * 1.9).max(6.0)], 0.0)
    } else {
        None
    };

    let stroke = Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        dash,
        ..Stroke::default()
    };

    match kind {
        ShapeKind::Line => {
            let mut pb = PathBuilder::new();
            pb.move_to(start.0, start.1);
            pb.line_to(end.0, end.1);
            if let Some(p) = pb.finish() {
                dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
        }
        ShapeKind::Arrow => {
            let Some(geom) = arrow_geometry(start, end, w) else {
                // Draw clean dot on tiny click.
                let mut dot = PathBuilder::new();
                dot.push_circle(start.0, start.1, w * 0.55);
                if let Some(p) = dot.finish() {
                    dst.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
                }
                return;
            };
            // Shaft stops cleanly inside arrowhead with Butt cap so tip is razor-sharp.
            let shaft_stroke = Stroke {
                width: w,
                line_cap: LineCap::Butt,
                line_join: LineJoin::Round,
                dash: stroke.dash.clone(),
                ..Stroke::default()
            };
            let mut spb = PathBuilder::new();
            spb.move_to(start.0, start.1);
            spb.line_to(geom.shaft_end.0, geom.shaft_end.1);
            if let Some(p) = spb.finish() {
                dst.stroke_path(&p, &paint, &shaft_stroke, Transform::identity(), None);
            }
            // Round cap dot on tail end only.
            if !dashed {
                let mut tail = PathBuilder::new();
                tail.push_circle(start.0, start.1, w * 0.5);
                if let Some(tp) = tail.finish() {
                    dst.fill_path(&tp, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
            // Modern 4-point barbed arrowhead.
            let [tip, left, notch, right] = geom.head;
            let mut hpb = PathBuilder::new();
            hpb.move_to(tip.0, tip.1);
            hpb.line_to(left.0, left.1);
            hpb.line_to(notch.0, notch.1);
            hpb.line_to(right.0, right.1);
            hpb.close();
            if let Some(hp) = hpb.finish() {
                dst.fill_path(&hp, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
        ShapeKind::Rectangle => {
            let x0 = start.0.min(end.0);
            let y0 = start.1.min(end.1);
            let rw = (end.0 - start.0).abs().max(1.0);
            let rh = (end.1 - start.1).abs().max(1.0);
            let rad = if rounded {
                (w * 1.15).clamp(5.0, 14.0)
            } else {
                0.0
            };
            let Some(p) = push_rounded_rect_path(x0, y0, rw, rh, rad) else {
                return;
            };
            if filled {
                let mut fpaint = Paint::default();
                fpaint.set_color_rgba8(color[0], color[1], color[2], 56);
                fpaint.anti_alias = true;
                dst.fill_path(&p, &fpaint, FillRule::Winding, Transform::identity(), None);
            }
            dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
        }
        ShapeKind::Ellipse => {
            let x0 = start.0.min(end.0);
            let y0 = start.1.min(end.1);
            let x1 = x0 + (end.0 - start.0).abs().max(1.0);
            let y1 = y0 + (end.1 - start.1).abs().max(1.0);
            let Some(rect) = Rect::from_ltrb(x0, y0, x1, y1) else {
                return;
            };
            let mut pb = PathBuilder::new();
            pb.push_oval(rect);
            let Some(p) = pb.finish() else {
                return;
            };
            if filled {
                let mut fpaint = Paint::default();
                fpaint.set_color_rgba8(color[0], color[1], color[2], 56);
                fpaint.anti_alias = true;
                dst.fill_path(&p, &fpaint, FillRule::Winding, Transform::identity(), None);
            }
            dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
        }
    }
}

/// Renders a crisp numbered tutorial callout badge (1, 2, 3...) with automatic contrast ink.
pub fn render_step_badge(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    number: u32,
    color: [u8; 3],
    radius: f32,
) {
    let r = radius.max(12.0);
    // Soft outer halo for legibility on busy screenshots.
    let mut shadow = PathBuilder::new();
    shadow.push_circle(x, y + 1.5, r + 2.0);
    if let Some(sp) = shadow.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 85);
        paint.anti_alias = true;
        dst.fill_path(&sp, &paint, FillRule::Winding, Transform::identity(), None);
    }

    let mut circle = PathBuilder::new();
    circle.push_circle(x, y, r);
    if let Some(cp) = circle.finish() {
        let mut fill = Paint::default();
        fill.set_color_rgba8(color[0], color[1], color[2], 255);
        fill.anti_alias = true;
        dst.fill_path(&cp, &fill, FillRule::Winding, Transform::identity(), None);

        let mut border = Paint::default();
        border.set_color_rgba8(255, 255, 255, 235);
        border.anti_alias = true;
        let st = Stroke {
            width: (r * 0.12).clamp(1.6, 2.8),
            ..Stroke::default()
        };
        dst.stroke_path(&cp, &border, &st, Transform::identity(), None);
    }

    // Automatic dark/light text contrast.
    let luma = 0.299 * color[0] as f32 + 0.587 * color[1] as f32 + 0.114 * color[2] as f32;
    let fg = if luma > 165.0 {
        [17, 24, 39, 255]
    } else {
        [255, 255, 255, 255]
    };
    let label = number.to_string();
    let fs = (r * (if label.len() > 2 { 0.85 } else if label.len() == 2 { 1.0 } else { 1.15 }))
        .max(10.0);
    let (tw, th) = measure_text_styled(&label, fs, "Segoe UI", true);
    draw_text_onto_pixmap_styled(
        dst,
        &label,
        x - tw * 0.5,
        y - th * 0.5,
        fs,
        fg,
        "Segoe UI",
        true,
    );
}

fn render_brush_ring(dst: &mut Pixmap, ring: &BrushRing, dpi_scale: f32) {
    let s = dpi_scale.max(1.0);
    let r = (ring.diameter * 0.5).max(3.5);
    let mut pb = PathBuilder::new();
    pb.push_circle(ring.x, ring.y, r);
    if let Some(p) = pb.finish() {
        let mut fill = Paint::default();
        fill.set_color_rgba8(ring.color[0], ring.color[1], ring.color[2], 62);
        fill.anti_alias = true;
        dst.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);

        let mut dark = Paint::default();
        dark.set_color_rgba8(15, 23, 42, 185);
        dark.anti_alias = true;
        dst.stroke_path(
            &p,
            &dark,
            &Stroke {
                width: 3.0 * s,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );

        let mut inner = Paint::default();
        inner.set_color_rgba8(255, 255, 255, 240);
        inner.anti_alias = true;
        dst.stroke_path(
            &p,
            &inner,
            &Stroke {
                width: 1.4 * s,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
    }

    // Compact live pixel-size badge offset cleanly beside the ring.
    let lbl = format!("{:.0} px", ring.diameter.max(1.0));
    let fs = 10.5 * s;
    let (tw, th) = measure_text_styled(&lbl, fs, "Segoe UI", true);
    let pw = tw + 10.0 * s;
    let ph = th + 4.0 * s;
    let px = (ring.x + r + 8.0 * s).min(dst.width() as f32 - pw - 4.0);
    let py = (ring.y - ph * 0.5).clamp(4.0, dst.height() as f32 - ph - 4.0);
    render_rounded_rect(
        dst,
        px,
        py,
        pw,
        ph,
        ph * 0.5,
        Color::from_rgba8(15, 23, 42, 224),
        Some((Color::from_rgba8(255, 255, 255, 95), 0.9 * s)),
    );
    draw_text_onto_pixmap_styled(
        dst,
        &lbl,
        px + 5.0 * s,
        py + 2.0 * s,
        fs,
        [248, 250, 252, 255],
        "Segoe UI",
        true,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_rounded_rect(
    dst: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    fill: Color,
    border: Option<(Color, f32)>,
) {
    if let Some(p) = push_rounded_rect_path(x, y, w, h, radius) {
        let mut paint = Paint::default();
        paint.set_color(fill);
        paint.anti_alias = true;
        dst.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        if let Some((bc, bw)) = border {
            let mut bpaint = Paint::default();
            bpaint.set_color(bc);
            bpaint.anti_alias = true;
            let st = Stroke {
                width: bw,
                ..Stroke::default()
            };
            dst.stroke_path(&p, &bpaint, &st, Transform::identity(), None);
        }
    }
}

fn render_toast_pill(dst: &mut Pixmap, text: &str, dpi_scale: f32) {
    let font_size = 14.0 * dpi_scale.max(1.0);
    let (tw, th) = crate::renderer::text::measure_text(text, font_size, "Segoe UI");
    let pad_x = 18.0 * dpi_scale.max(1.0);
    let pad_y = 9.0 * dpi_scale.max(1.0);
    let pw = tw + pad_x * 2.0;
    let ph = th + pad_y * 2.0;
    let px = (dst.width() as f32 - pw) * 0.5;
    let py = dst.height() as f32 - ph - 48.0 * dpi_scale.max(1.0);

    render_rounded_rect(
        dst,
        px,
        py,
        pw,
        ph,
        ph * 0.5,
        Color::from_rgba8(20, 22, 28, 236),
        Some((Color::from_rgba8(56, 189, 248, 125), 1.0 * dpi_scale.max(1.0))),
    );
    draw_text_onto_pixmap(
        dst,
        text,
        px + pad_x,
        py + pad_y,
        font_size,
        [248, 250, 252, 255],
        "Segoe UI",
    );
}

fn render_timer_pill(dst: &mut Pixmap, text: &str, urgent: bool, dpi_scale: f32) {
    let s = dpi_scale.max(1.0);
    let font_size = 18.0 * s;
    let (tw, th) = measure_text_styled(text, font_size, "Segoe UI", true);
    let pad_x = 20.0 * s;
    let pad_y = 8.0 * s;
    let pw = tw + pad_x * 2.0;
    let ph = th + pad_y * 2.0;
    let px = (dst.width() as f32 - pw) * 0.5;
    let py = 20.0 * s;

    let bg = if urgent {
        Color::from_rgba8(127, 29, 29, 238)
    } else {
        Color::from_rgba8(18, 21, 28, 236)
    };
    let border = if urgent {
        Color::from_rgba8(248, 113, 113, 210)
    } else {
        Color::from_rgba8(56, 189, 248, 150)
    };
    render_rounded_rect(dst, px, py, pw, ph, ph * 0.5, bg, Some((border, 1.3 * s)));
    draw_text_onto_pixmap_styled(
        dst,
        text,
        px + pad_x,
        py + pad_y,
        font_size,
        [248, 250, 252, 255],
        "Segoe UI",
        true,
    );
}

fn render_cursor_preview(dst: &mut Pixmap, preview: &CursorPreview, dpi_scale: f32) {
    let r = preview.radius.max(3.0);
    let mut pb = PathBuilder::new();
    pb.push_circle(preview.x, preview.y, r);
    if let Some(p) = pb.finish() {
        let s = dpi_scale.max(1.0);
        if preview.is_eraser {
            let mut dark = Paint {
                anti_alias: true,
                ..Paint::default()
            };
            dark.set_color_rgba8(15, 23, 42, 185);
            dst.stroke_path(
                &p,
                &dark,
                &Stroke {
                    width: 2.8 * s,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
            let mut light = Paint {
                anti_alias: true,
                ..Paint::default()
            };
            light.set_color_rgba8(248, 250, 252, 235);
            dst.stroke_path(
                &p,
                &light,
                &Stroke {
                    width: 1.3 * s,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        } else {
            let mut ring = Paint {
                anti_alias: true,
                ..Paint::default()
            };
            ring.set_color_rgba8(preview.color[0], preview.color[1], preview.color[2], 200);
            dst.stroke_path(
                &p,
                &ring,
                &Stroke {
                    width: 1.3 * s,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
}

fn render_mode_badge(dst: &mut Pixmap, text: &str, dpi_scale: f32) {
    let s = dpi_scale.max(1.0);
    let fs = 11.5 * s;
    let (tw, th) = measure_text_styled(text, fs, "Segoe UI", true);
    let pad_x = 11.0 * s;
    let pad_y = 5.0 * s;
    let pw = tw + pad_x * 2.0;
    let ph = th + pad_y * 2.0;
    let px = 18.0 * s;
    let py = dst.height() as f32 - ph - 18.0 * s;
    render_rounded_rect(
        dst,
        px,
        py,
        pw,
        ph,
        ph * 0.5,
        Color::from_rgba8(18, 21, 28, 212),
        Some((Color::from_rgba8(56, 189, 248, 120), 1.0 * s)),
    );
    draw_text_onto_pixmap_styled(
        dst,
        text,
        px + pad_x,
        py + pad_y,
        fs,
        [241, 245, 249, 255],
        "Segoe UI",
        true,
    );
}
