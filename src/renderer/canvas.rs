use crate::geometry::{arrow_head_points, filter_points};
use crate::renderer::text::draw_text_onto_pixmap;
use crate::state::{
    AppState, BoardMode, BoundingBox, DrawableItem, FadingStroke, ShapeKind, StrokePoint,
};
use std::time::Instant;
use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, Transform,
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

pub struct CanvasRenderer {
    pub width: u32,
    pub height: u32,
    pub static_layer: Pixmap,
    pub scratch: Pixmap,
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
            scratch: Pixmap::new(w, h).expect("allocate scratch"),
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
                render_item(
                    &mut self.static_layer,
                    &mut self.scratch,
                    item,
                    highlighter_opacity,
                );
            }
        }
        self.static_dirty = false;
    }

    /// Renders full composite frame (backdrop + static annotations + fading ink + live stroke + optional brush ring / toast).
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
        if self.static_dirty {
            self.rebuild_static(state, highlighter_opacity);
        }

        // 1. Backdrop (alpha = 1/255 in transparent drawing mode so Win32 captures 100% of clicks!).
        let backdrop = match state.board_mode {
            BoardMode::Whiteboard => Color::from_rgba8(248, 250, 252, 255),
            BoardMode::Blackboard => Color::from_rgba8(17, 20, 27, 255),
            BoardMode::Transparent => {
                if state.tool.is_click_through() {
                    Color::from_rgba8(0, 0, 0, 0)
                } else {
                    Color::from_rgba8(0, 0, 0, 1)
                }
            }
        };
        self.composite.fill(backdrop);

        // 2. Blit static layer via raw source-over memcpy optimization when empty/opaque or PixmapPaint.
        let blit = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::SourceOver,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        self.composite
            .draw_pixmap(0, 0, self.static_layer.as_ref(), &blit, Transform::identity(), None);

        // 3. Fading / Laser strokes.
        for stroke in &state.fading_strokes {
            let alpha = stroke.alpha_at(now);
            if alpha > 0.005 {
                render_fading_stroke(&mut self.composite, stroke, alpha);
            }
        }

        // 4. Live rubber-band preview.
        if let Some(preview) = live {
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
                        render_non_stacking_highlighter(
                            &mut self.composite,
                            &mut self.scratch,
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
                } => {
                    render_shape(&mut self.composite, *kind, *start, *end, *color, *width);
                }
            }
        }

        // 5. Subtle mouse-wheel brush size indicator ring.
        if let Some(ring) = brush_ring {
            if now < ring.expires_at {
                render_brush_ring(&mut self.composite, ring, dpi_scale);
            }
        }

        // 6. Subtle bottom-center toast pill.
        if let Some(t) = toast {
            if now < t.expires_at {
                render_toast_pill(&mut self.composite, &t.text, dpi_scale);
            }
        }
    }
}

fn render_item(
    dst: &mut Pixmap,
    scratch: &mut Pixmap,
    item: &DrawableItem,
    highlighter_opacity: f32,
) {
    match item {
        DrawableItem::Freehand {
            points,
            color,
            width,
            is_highlighter,
            ..
        } => {
            if *is_highlighter {
                render_non_stacking_highlighter(
                    dst,
                    scratch,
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
            ..
        } => render_shape(dst, *kind, *start, *end, *color, *width),
        DrawableItem::Text {
            x,
            y,
            text,
            color,
            font_size,
            ..
        } => {
            draw_text_onto_pixmap(
                dst,
                text,
                *x,
                *y,
                *font_size,
                [color[0], color[1], color[2], 255],
                "Segoe UI",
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
    if points.is_empty() || alpha == 0 {
        return;
    }

    // Check if stylus pressure varies meaningfully (Windows Ink tablet support).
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
            dst.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
        return;
    }

    // Pressure-modulated smooth segments.
    let pts = filter_points(points, 1.5);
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
            dst.stroke_path(&seg, &paint, &stroke, Transform::identity(), None);
        }
    }
}

/// Renders a highlighter stroke at full opacity into an isolated scratch region,
/// then composites onto `dst` once at `opacity` so overlapping bends NEVER self-darken.
pub fn render_non_stacking_highlighter(
    dst: &mut Pixmap,
    scratch: &mut Pixmap,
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
    let w = scratch.width() as i32;
    let h = scratch.height() as i32;
    let x0 = (bb.min_x.floor() as i32).clamp(0, w);
    let y0 = (bb.min_y.floor() as i32).clamp(0, h);
    let x1 = (bb.max_x.ceil() as i32).clamp(0, w);
    let y1 = (bb.max_y.ceil() as i32).clamp(0, h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    // Clear ONLY the bounding box inside scratch (ultra-fast!).
    let sdata = scratch.data_mut();
    let sw = w as usize;
    for y in y0 as usize..y1 as usize {
        let start = (y * sw + x0 as usize) * 4;
        let end = (y * sw + x1 as usize) * 4;
        sdata[start..end].fill(0);
    }

    // Draw stroke solid opaque onto scratch.
    render_pen_stroke(scratch, points, color, width, 255);

    // Source-over blend only the dirty bbox onto dst at uniform `opacity`.
    let op = opacity.clamp(0.05, 0.95);
    let s_ref = scratch.data();
    let d_mut = dst.data_mut();
    for y in y0 as usize..y1 as usize {
        for x in x0 as usize..x1 as usize {
            let i = (y * sw + x) * 4;
            let raw_sa = s_ref[i + 3];
            if raw_sa == 0 {
                continue;
            }
            let sa = (raw_sa as f32) * op;
            let sr = (s_ref[i] as f32) * op;
            let sg = (s_ref[i + 1] as f32) * op;
            let sb = (s_ref[i + 2] as f32) * op;
            let inv_a = 1.0 - (sa / 255.0);

            d_mut[i] = (sr + d_mut[i] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[i + 1] = (sg + d_mut[i + 1] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[i + 2] = (sb + d_mut[i + 2] as f32 * inv_a).clamp(0.0, 255.0) as u8;
            d_mut[i + 3] = (sa + d_mut[i + 3] as f32 * inv_a).clamp(0.0, 255.0) as u8;
        }
    }
}

pub fn render_fading_stroke(dst: &mut Pixmap, stroke: &FadingStroke, alpha: f32) {
    let outer_a = ((alpha * 0.34) * 255.0).round().clamp(0.0, 255.0) as u8;
    let core_a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    render_pen_stroke(dst, &stroke.points, stroke.color, stroke.width * 2.4, outer_a);
    // Bright white-tinted inner core for a crisp laser-pointer feel.
    let core_rgb = [
        stroke.color[0].saturating_add(70),
        stroke.color[1].saturating_add(70),
        stroke.color[2].saturating_add(70),
    ];
    render_pen_stroke(dst, &stroke.points, core_rgb, (stroke.width * 0.72).max(1.5), core_a);
}

pub fn render_shape(
    dst: &mut Pixmap,
    kind: ShapeKind,
    start: (f32, f32),
    end: (f32, f32),
    color: [u8; 3],
    width: f32,
) {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;

    let stroke = Stroke {
        width: width.max(1.5),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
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
            let mut pb = PathBuilder::new();
            pb.move_to(start.0, start.1);
            pb.line_to(end.0, end.1);
            if let Some(p) = pb.finish() {
                dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
            if let Some([tip, left, right]) = arrow_head_points(start, end, width) {
                let mut hpb = PathBuilder::new();
                hpb.move_to(tip.0, tip.1);
                hpb.line_to(left.0, left.1);
                hpb.line_to(right.0, right.1);
                hpb.close();
                if let Some(hp) = hpb.finish() {
                    dst.fill_path(&hp, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
        }
        ShapeKind::Rectangle => {
            let Some(rect) = Rect::from_ltrb(
                start.0.min(end.0),
                start.1.min(end.1),
                start.0.max(end.0),
                start.1.max(end.1),
            ) else {
                return;
            };
            let mut pb = PathBuilder::new();
            pb.push_rect(rect);
            if let Some(p) = pb.finish() {
                dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
        }
        ShapeKind::Ellipse => {
            let Some(rect) = Rect::from_ltrb(
                start.0.min(end.0),
                start.1.min(end.1),
                start.0.max(end.0),
                start.1.max(end.1),
            ) else {
                return;
            };
            let mut pb = PathBuilder::new();
            pb.push_oval(rect);
            if let Some(p) = pb.finish() {
                dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
        }
    }
}

fn render_brush_ring(dst: &mut Pixmap, ring: &BrushRing, dpi_scale: f32) {
    let r = (ring.diameter * 0.5).max(3.0);
    let mut pb = PathBuilder::new();
    pb.push_circle(ring.x, ring.y, r);
    if let Some(p) = pb.finish() {
        let mut fill = Paint::default();
        fill.set_color_rgba8(ring.color[0], ring.color[1], ring.color[2], 70);
        fill.anti_alias = true;
        dst.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);

        let mut border = Paint::default();
        border.set_color_rgba8(255, 255, 255, 235);
        border.anti_alias = true;
        let st = Stroke {
            width: 1.5 * dpi_scale.max(1.0),
            ..Stroke::default()
        };
        dst.stroke_path(&p, &border, &st, Transform::identity(), None);
    }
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
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.552_284_8;
    let x1 = x + w;
    let y1 = y + h;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();

    if let Some(p) = pb.finish() {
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
    let font_size = 14.5 * dpi_scale.max(1.0);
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
        Color::from_rgba8(20, 22, 28, 232),
        Some((Color::from_rgba8(56, 189, 248, 120), 1.0 * dpi_scale.max(1.0))),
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
