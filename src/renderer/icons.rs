use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Cursor,
    Pen,
    Highlighter,
    Eraser,
    Arrow,
    Line,
    Rect,
    Ellipse,
    StepBadge,
    Text,
    Laser,
    Board,
    Spotlight,
    Undo,
    Redo,
    EyeOpen,
    EyeClosed,
    Trash,
    Camera,
    Settings,
    Collapse,
    Expand,
    FlipOrient,
    DragGrip,
    Palette,
    Sliders,
    Keyboard,
    Monitor,
    Close,
}

fn make_stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// Draws a crisp geometric vector icon inside a square `(cx - size/2, cy - size/2)` region
/// using normalized 24×24 coordinates.
pub fn draw_icon(
    pixmap: &mut Pixmap,
    kind: IconKind,
    cx: f32,
    cy: f32,
    size: f32,
    color: Color,
) {
    let scale = size / 24.0;
    let tf = Transform::from_scale(scale, scale).post_translate(cx - size * 0.5, cy - size * 0.5);

    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;

    let stroke = make_stroke(1.9);
    let thin = make_stroke(1.65);

    let stroke_path = |pb: PathBuilder, pm: &mut Pixmap, st: &Stroke| {
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &paint, st, tf, None);
        }
    };
    let fill_path = |pb: PathBuilder, pm: &mut Pixmap| {
        if let Some(p) = pb.finish() {
            pm.fill_path(&p, &paint, FillRule::Winding, tf, None);
        }
    };

    match kind {
        IconKind::Cursor => {
            let mut pb = PathBuilder::new();
            pb.move_to(6.0, 3.5);
            pb.line_to(6.0, 19.5);
            pb.line_to(10.6, 15.2);
            pb.line_to(13.8, 20.6);
            pb.line_to(16.2, 19.3);
            pb.line_to(13.0, 13.8);
            pb.line_to(18.6, 13.4);
            pb.close();
            stroke_path(pb, pixmap, &thin);
        }
        IconKind::Pen => {
            let mut pb = PathBuilder::new();
            pb.move_to(15.2, 4.2);
            pb.line_to(19.8, 8.8);
            pb.line_to(8.8, 19.8);
            pb.line_to(4.0, 20.2);
            pb.line_to(4.4, 15.2);
            pb.close();
            stroke_path(pb, pixmap, &stroke);

            let mut nib = PathBuilder::new();
            nib.move_to(13.0, 6.4);
            nib.line_to(17.6, 11.0);
            stroke_path(nib, pixmap, &thin);
        }
        IconKind::Highlighter => {
            let mut pb = PathBuilder::new();
            pb.move_to(10.2, 14.8);
            pb.line_to(17.8, 7.2);
            pb.line_to(20.6, 10.0);
            pb.line_to(13.0, 17.6);
            pb.close();
            stroke_path(pb, pixmap, &stroke);

            let mut tip = PathBuilder::new();
            tip.move_to(10.2, 14.8);
            tip.line_to(5.4, 18.6);
            tip.line_to(8.6, 20.2);
            tip.line_to(13.0, 17.6);
            fill_path(tip, pixmap);

            let mut base = PathBuilder::new();
            base.move_to(4.0, 20.6);
            base.line_to(12.2, 20.6);
            stroke_path(base, pixmap, &thin);
        }
        IconKind::Eraser => {
            let mut pb = PathBuilder::new();
            pb.move_to(8.2, 19.5);
            pb.line_to(4.2, 15.5);
            pb.line_to(14.5, 5.2);
            pb.line_to(20.0, 10.7);
            pb.line_to(11.2, 19.5);
            pb.close();
            stroke_path(pb, pixmap, &stroke);

            let mut div = PathBuilder::new();
            div.move_to(9.6, 10.2);
            div.line_to(15.0, 15.6);
            stroke_path(div, pixmap, &thin);

            let mut line = PathBuilder::new();
            line.move_to(12.0, 19.5);
            line.line_to(20.2, 19.5);
            stroke_path(line, pixmap, &thin);
        }
        IconKind::Arrow => {
            let mut pb = PathBuilder::new();
            pb.move_to(4.5, 19.5);
            pb.line_to(16.0, 8.0);
            stroke_path(pb, pixmap, &stroke);

            let mut head = PathBuilder::new();
            head.move_to(19.6, 4.4);
            head.line_to(10.2, 6.2);
            head.line_to(14.0, 10.0);
            head.line_to(17.8, 13.8);
            head.close();
            fill_path(head, pixmap);
        }
        IconKind::Line => {
            let mut pb = PathBuilder::new();
            pb.move_to(4.5, 19.5);
            pb.line_to(19.5, 4.5);
            stroke_path(pb, pixmap, &make_stroke(2.2));
        }
        IconKind::Rect => {
            let mut pb = PathBuilder::new();
            if let Some(r) = tiny_skia::Rect::from_ltrb(4.5, 5.5, 19.5, 18.5) {
                pb.push_rect(r);
            }
            stroke_path(pb, pixmap, &stroke);
        }
        IconKind::Ellipse => {
            let mut pb = PathBuilder::new();
            pb.push_oval(tiny_skia::Rect::from_ltrb(4.0, 5.5, 20.0, 18.5).unwrap());
            stroke_path(pb, pixmap, &stroke);
        }
        IconKind::StepBadge => {
            let mut ring = PathBuilder::new();
            ring.push_circle(12.0, 12.0, 8.8);
            stroke_path(ring, pixmap, &stroke);
            // Crisp numeral "1" inside the badge.
            let mut one = PathBuilder::new();
            one.move_to(10.0, 9.4);
            one.line_to(12.4, 7.6);
            one.line_to(12.4, 16.4);
            one.move_to(9.8, 16.4);
            one.line_to(14.8, 16.4);
            stroke_path(one, pixmap, &make_stroke(2.0));
        }
        IconKind::Text => {
            let mut pb = PathBuilder::new();
            pb.move_to(5.0, 6.2);
            pb.line_to(19.0, 6.2);
            pb.move_to(12.0, 6.2);
            pb.line_to(12.0, 19.2);
            pb.move_to(8.8, 19.2);
            pb.line_to(15.2, 19.2);
            stroke_path(pb, pixmap, &make_stroke(2.1));
        }
        IconKind::Laser => {
            let mut pb = PathBuilder::new();
            pb.push_circle(12.0, 12.0, 3.0);
            fill_path(pb, pixmap);

            let mut rays = PathBuilder::new();
            for &(x0, y0, x1, y1) in &[
                (12.0, 3.5, 12.0, 6.5),
                (12.0, 17.5, 12.0, 20.5),
                (3.5, 12.0, 6.5, 12.0),
                (17.5, 12.0, 20.5, 12.0),
                (6.0, 6.0, 8.2, 8.2),
                (15.8, 15.8, 18.0, 18.0),
                (18.0, 6.0, 15.8, 8.2),
                (8.2, 15.8, 6.0, 18.0),
            ] {
                rays.move_to(x0, y0);
                rays.line_to(x1, y1);
            }
            stroke_path(rays, pixmap, &thin);
        }
        IconKind::Board => {
            let mut pb = PathBuilder::new();
            if let Some(r) = tiny_skia::Rect::from_ltrb(3.5, 4.5, 20.5, 16.5) {
                pb.push_rect(r);
            }
            stroke_path(pb, pixmap, &stroke);
            let mut legs = PathBuilder::new();
            legs.move_to(8.0, 16.5);
            legs.line_to(6.2, 20.5);
            legs.move_to(16.0, 16.5);
            legs.line_to(17.8, 20.5);
            legs.move_to(12.0, 16.5);
            legs.line_to(12.0, 19.5);
            stroke_path(legs, pixmap, &thin);
        }
        IconKind::Spotlight => {
            let mut outer = PathBuilder::new();
            outer.push_circle(12.0, 12.0, 8.0);
            stroke_path(outer, pixmap, &thin);
            let mut inner = PathBuilder::new();
            inner.push_circle(12.0, 12.0, 3.2);
            fill_path(inner, pixmap);
        }
        IconKind::Undo => {
            let mut pb = PathBuilder::new();
            pb.move_to(8.0, 5.5);
            pb.line_to(3.8, 9.5);
            pb.line_to(8.0, 13.5);
            stroke_path(pb, pixmap, &stroke);

            let mut curve = PathBuilder::new();
            curve.move_to(4.2, 9.5);
            curve.line_to(14.0, 9.5);
            curve.cubic_to(18.5, 9.5, 19.8, 12.2, 19.8, 14.5);
            curve.cubic_to(19.8, 17.5, 17.2, 19.2, 13.5, 19.2);
            stroke_path(curve, pixmap, &stroke);
        }
        IconKind::Redo => {
            let mut pb = PathBuilder::new();
            pb.move_to(16.0, 5.5);
            pb.line_to(20.2, 9.5);
            pb.line_to(16.0, 13.5);
            stroke_path(pb, pixmap, &stroke);

            let mut curve = PathBuilder::new();
            curve.move_to(19.8, 9.5);
            curve.line_to(10.0, 9.5);
            curve.cubic_to(5.5, 9.5, 4.2, 12.2, 4.2, 14.5);
            curve.cubic_to(4.2, 17.5, 6.8, 19.2, 10.5, 19.2);
            stroke_path(curve, pixmap, &stroke);
        }
        IconKind::EyeOpen => {
            let mut pb = PathBuilder::new();
            pb.move_to(2.8, 12.0);
            pb.quad_to(12.0, 4.0, 21.2, 12.0);
            pb.quad_to(12.0, 20.0, 2.8, 12.0);
            pb.close();
            stroke_path(pb, pixmap, &stroke);
            let mut pupil = PathBuilder::new();
            pupil.push_circle(12.0, 12.0, 2.8);
            fill_path(pupil, pixmap);
        }
        IconKind::EyeClosed => {
            let mut pb = PathBuilder::new();
            pb.move_to(2.8, 12.0);
            pb.quad_to(12.0, 4.5, 21.2, 12.0);
            pb.quad_to(12.0, 19.5, 2.8, 12.0);
            pb.close();
            stroke_path(pb, pixmap, &thin);
            let mut slash = PathBuilder::new();
            slash.move_to(4.0, 4.0);
            slash.line_to(20.0, 20.0);
            stroke_path(slash, pixmap, &stroke);
        }
        IconKind::Trash => {
            let mut pb = PathBuilder::new();
            pb.move_to(4.5, 7.0);
            pb.line_to(19.5, 7.0);
            pb.move_to(9.0, 7.0);
            pb.line_to(9.8, 4.2);
            pb.line_to(14.2, 4.2);
            pb.line_to(15.0, 7.0);
            pb.move_to(6.5, 7.0);
            pb.line_to(7.5, 19.8);
            pb.line_to(16.5, 19.8);
            pb.line_to(17.5, 7.0);
            pb.move_to(10.4, 10.6);
            pb.line_to(10.6, 16.5);
            pb.move_to(13.6, 10.6);
            pb.line_to(13.4, 16.5);
            stroke_path(pb, pixmap, &thin);
        }
        IconKind::Camera => {
            let mut pb = PathBuilder::new();
            pb.move_to(3.8, 8.2);
            pb.line_to(7.5, 8.2);
            pb.line_to(9.2, 5.2);
            pb.line_to(14.8, 5.2);
            pb.line_to(16.5, 8.2);
            pb.line_to(20.2, 8.2);
            pb.line_to(20.2, 18.8);
            pb.line_to(3.8, 18.8);
            pb.close();
            stroke_path(pb, pixmap, &stroke);
            let mut lens = PathBuilder::new();
            lens.push_circle(12.0, 13.4, 3.2);
            stroke_path(lens, pixmap, &thin);
        }
        IconKind::Settings => {
            let mut outer = PathBuilder::new();
            outer.push_circle(12.0, 12.0, 3.4);
            stroke_path(outer, pixmap, &stroke);
            let mut teeth = PathBuilder::new();
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let x0 = 12.0 + 6.2 * a.cos();
                let y0 = 12.0 + 6.2 * a.sin();
                let x1 = 12.0 + 9.2 * a.cos();
                let y1 = 12.0 + 9.2 * a.sin();
                teeth.move_to(x0, y0);
                teeth.line_to(x1, y1);
            }
            stroke_path(teeth, pixmap, &make_stroke(2.4));
        }
        IconKind::Collapse => {
            let mut pb = PathBuilder::new();
            pb.move_to(6.0, 14.5);
            pb.line_to(12.0, 8.5);
            pb.line_to(18.0, 14.5);
            stroke_path(pb, pixmap, &stroke);
        }
        IconKind::Expand => {
            let mut pb = PathBuilder::new();
            pb.move_to(6.0, 9.5);
            pb.line_to(12.0, 15.5);
            pb.line_to(18.0, 9.5);
            stroke_path(pb, pixmap, &stroke);
        }
        IconKind::FlipOrient => {
            let mut pb = PathBuilder::new();
            pb.move_to(4.5, 9.0);
            pb.line_to(18.0, 9.0);
            pb.move_to(14.5, 5.5);
            pb.line_to(18.5, 9.0);
            pb.line_to(14.5, 12.5);
            pb.move_to(19.5, 15.5);
            pb.line_to(6.0, 15.5);
            pb.move_to(9.5, 12.0);
            pb.line_to(5.5, 15.5);
            pb.line_to(9.5, 19.0);
            stroke_path(pb, pixmap, &thin);
        }
        IconKind::DragGrip => {
            let mut pb = PathBuilder::new();
            for &y in &[8.5, 15.5] {
                for &x in &[7.0, 12.0, 17.0] {
                    pb.push_circle(x, y, 1.45);
                }
            }
            fill_path(pb, pixmap);
        }
        IconKind::Palette => {
            let mut c = PathBuilder::new();
            c.push_circle(12.0, 12.0, 8.5);
            stroke_path(c, pixmap, &stroke);
            let mut dots = PathBuilder::new();
            for &(dx, dy) in &[(9.0, 9.0), (14.5, 8.8), (15.5, 13.8), (9.5, 15.0)] {
                dots.push_circle(dx, dy, 1.4);
            }
            fill_path(dots, pixmap);
        }
        IconKind::Sliders => {
            let mut lines = PathBuilder::new();
            lines.move_to(4.0, 7.5);
            lines.line_to(20.0, 7.5);
            lines.move_to(4.0, 12.5);
            lines.line_to(20.0, 12.5);
            lines.move_to(4.0, 17.5);
            lines.line_to(20.0, 17.5);
            stroke_path(lines, pixmap, &thin);
            let mut knobs = PathBuilder::new();
            knobs.push_circle(9.0, 7.5, 2.1);
            knobs.push_circle(15.5, 12.5, 2.1);
            knobs.push_circle(11.0, 17.5, 2.1);
            fill_path(knobs, pixmap);
        }
        IconKind::Keyboard => {
            let mut pb = PathBuilder::new();
            if let Some(r) = tiny_skia::Rect::from_ltrb(3.0, 6.0, 21.0, 18.0) {
                pb.push_rect(r);
            }
            stroke_path(pb, pixmap, &stroke);
            let mut keys = PathBuilder::new();
            for &kx in &[6.5, 10.2, 13.8, 17.5] {
                keys.push_circle(kx, 10.0, 1.0);
            }
            keys.move_to(7.0, 14.5);
            keys.line_to(17.0, 14.5);
            stroke_path(keys, pixmap, &thin);
        }
        IconKind::Monitor => {
            let mut pb = PathBuilder::new();
            if let Some(r) = tiny_skia::Rect::from_ltrb(3.2, 4.5, 20.8, 16.0) {
                pb.push_rect(r);
            }
            stroke_path(pb, pixmap, &stroke);
            let mut stand = PathBuilder::new();
            stand.move_to(12.0, 16.0);
            stand.line_to(12.0, 19.5);
            stand.move_to(8.0, 19.5);
            stand.line_to(16.0, 19.5);
            stroke_path(stand, pixmap, &stroke);
        }
        IconKind::Close => {
            let mut pb = PathBuilder::new();
            pb.move_to(6.5, 6.5);
            pb.line_to(17.5, 17.5);
            pb.move_to(17.5, 6.5);
            pb.line_to(6.5, 17.5);
            stroke_path(pb, pixmap, &make_stroke(2.0));
        }
    }
}
