use crate::state::{BoundingBox, DrawableItem, ShapeKind, StrokePoint};
use std::time::{Duration, Instant};

/// Filters jittery duplicate points and retains smooth path points.
pub fn filter_points(points: &[StrokePoint], min_dist: f32) -> Vec<StrokePoint> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let min_sq = min_dist * min_dist;
    let mut out = Vec::with_capacity(points.len());
    out.push(points[0]);
    for &p in &points[1..points.len() - 1] {
        let last = out[out.len() - 1];
        let dx = p.x - last.x;
        let dy = p.y - last.y;
        if dx * dx + dy * dy >= min_sq {
            out.push(p);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// Evaluates the exact quadratic midpoint Bézier curve used by `build_smooth_path`
/// and samples evenly spaced `StrokePoint`s (~4.5px apart) with smoothly interpolated pressure.
/// Guarantees identical geometry between drawn strokes and progressive head-to-tail fading!
pub fn sample_smooth_stroke(points: &[StrokePoint]) -> Vec<StrokePoint> {
    let filtered = filter_points(points, 1.5);
    match filtered.len() {
        0 => Vec::new(),
        1 => vec![filtered[0]],
        2 => {
            let p0 = filtered[0];
            let p1 = filtered[1];
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            let len = (dx * dx + dy * dy).sqrt();
            if len <= 5.5 {
                return vec![p0, p1];
            }
            let steps = (len / 5.0).ceil().clamp(2.0, 256.0) as usize;
            let mut out = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                out.push(StrokePoint::new(
                    p0.x + dx * t,
                    p0.y + dy * t,
                    p0.pressure + (p1.pressure - p0.pressure) * t,
                ));
            }
            out
        }
        _ => {
            let mut out = Vec::with_capacity(filtered.len() * 4);
            let mut prev = filtered[0];
            out.push(prev);
            for i in 1..filtered.len() - 1 {
                let ctrl = filtered[i];
                let next_src = filtered[i + 1];
                let next = StrokePoint::new(
                    (ctrl.x + next_src.x) * 0.5,
                    (ctrl.y + next_src.y) * 0.5,
                    (ctrl.pressure + next_src.pressure) * 0.5,
                );
                let l1 = ((ctrl.x - prev.x).powi(2) + (ctrl.y - prev.y).powi(2)).sqrt();
                let l2 = ((next.x - ctrl.x).powi(2) + (next.y - ctrl.y).powi(2)).sqrt();
                let steps = ((l1 + l2) / 4.5).ceil().clamp(2.0, 16.0) as usize;
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    let inv = 1.0 - t;
                    let x = inv * inv * prev.x + 2.0 * inv * t * ctrl.x + t * t * next.x;
                    let y = inv * inv * prev.y + 2.0 * inv * t * ctrl.y + t * t * next.y;
                    let p = inv * inv * prev.pressure + 2.0 * inv * t * ctrl.pressure + t * t * next.pressure;
                    out.push(StrokePoint::new(x, y, p));
                }
                prev = next;
            }
            let last = filtered[filtered.len() - 1];
            let rem_len = ((last.x - prev.x).powi(2) + (last.y - prev.y).powi(2)).sqrt();
            if rem_len > 5.5 {
                let steps = (rem_len / 5.0).ceil().clamp(2.0, 64.0) as usize;
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    out.push(StrokePoint::new(
                        prev.x + (last.x - prev.x) * t,
                        prev.y + (last.y - prev.y) * t,
                        prev.pressure + (last.pressure - prev.pressure) * t,
                    ));
                }
            } else {
                out.push(last);
            }
            out
        }
    }
}

fn lerp_instant(a: Instant, b: Instant, t: f32) -> Instant {
    let tc = t.clamp(0.0, 1.0);
    if b >= a {
        let dur = b.duration_since(a).as_secs_f64() * tc as f64;
        a + Duration::from_secs_f64(dur)
    } else {
        let dur = a.duration_since(b).as_secs_f64() * tc as f64;
        a.checked_sub(Duration::from_secs_f64(dur)).unwrap_or(b)
    }
}

/// Same quadratic midpoint Bézier smoothing as `sample_smooth_stroke`, while interpolating
/// per-sample timestamps so laser trails remain silky smooth with continuous comet aging.
pub fn sample_smooth_timed_points(
    points: &[StrokePoint],
    times: &[Instant],
) -> Vec<(StrokePoint, Instant)> {
    if points.is_empty() {
        return Vec::new();
    }
    let fallback = times.last().copied().unwrap_or_else(Instant::now);
    let get_t = |i: usize| times.get(i).copied().unwrap_or(fallback);

    // Filter jitter while preserving paired timestamps.
    let mut filtered: Vec<(StrokePoint, Instant)> = Vec::with_capacity(points.len());
    filtered.push((points[0], get_t(0)));
    if points.len() > 2 {
        let min_sq = 1.5f32 * 1.5f32;
        for (i, &p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
            let last = filtered[filtered.len() - 1].0;
            let dx = p.x - last.x;
            let dy = p.y - last.y;
            if dx * dx + dy * dy >= min_sq {
                filtered.push((p, get_t(i)));
            }
        }
    }
    if points.len() >= 2 {
        let li = points.len() - 1;
        filtered.push((points[li], get_t(li)));
    }

    match filtered.len() {
        0 => Vec::new(),
        1 => filtered,
        2 => {
            let (p0, t0) = filtered[0];
            let (p1, t1) = filtered[1];
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            let len = (dx * dx + dy * dy).sqrt();
            if len <= 5.5 {
                return filtered;
            }
            let steps = (len / 5.0).ceil().clamp(2.0, 256.0) as usize;
            let mut out = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let u = s as f32 / steps as f32;
                out.push((
                    StrokePoint::new(p0.x + dx * u, p0.y + dy * u, 1.0),
                    lerp_instant(t0, t1, u),
                ));
            }
            out
        }
        _ => {
            let mut out = Vec::with_capacity(filtered.len() * 4);
            let (mut prev, mut prev_t) = filtered[0];
            out.push((prev, prev_t));
            for i in 1..filtered.len() - 1 {
                let (ctrl, ctrl_t) = filtered[i];
                let (next_src, next_src_t) = filtered[i + 1];
                let next = StrokePoint::new(
                    (ctrl.x + next_src.x) * 0.5,
                    (ctrl.y + next_src.y) * 0.5,
                    1.0,
                );
                let next_t = lerp_instant(ctrl_t, next_src_t, 0.5);
                let l1 = ((ctrl.x - prev.x).powi(2) + (ctrl.y - prev.y).powi(2)).sqrt();
                let l2 = ((next.x - ctrl.x).powi(2) + (next.y - ctrl.y).powi(2)).sqrt();
                let steps = ((l1 + l2) / 4.5).ceil().clamp(2.0, 16.0) as usize;
                for s in 1..=steps {
                    let u = s as f32 / steps as f32;
                    let inv = 1.0 - u;
                    let x = inv * inv * prev.x + 2.0 * inv * u * ctrl.x + u * u * next.x;
                    let y = inv * inv * prev.y + 2.0 * inv * u * ctrl.y + u * u * next.y;
                    out.push((StrokePoint::new(x, y, 1.0), lerp_instant(prev_t, next_t, u)));
                }
                prev = next;
                prev_t = next_t;
            }
            let (last, last_t) = filtered[filtered.len() - 1];
            let rem_len = ((last.x - prev.x).powi(2) + (last.y - prev.y).powi(2)).sqrt();
            if rem_len > 5.5 {
                let steps = (rem_len / 5.0).ceil().clamp(2.0, 64.0) as usize;
                for s in 1..=steps {
                    let u = s as f32 / steps as f32;
                    out.push((
                        StrokePoint::new(
                            prev.x + (last.x - prev.x) * u,
                            prev.y + (last.y - prev.y) * u,
                            1.0,
                        ),
                        lerp_instant(prev_t, last_t, u),
                    ));
                }
            } else {
                out.push((last, last_t));
            }
            out
        }
    }
}

/// Generates smooth polyline points via quadratic midpoint subdivision.
pub fn smooth_points(points: &[StrokePoint]) -> Vec<(f32, f32)> {
    let filtered = filter_points(points, 1.5);
    match filtered.len() {
        0 => Vec::new(),
        1 => vec![(filtered[0].x, filtered[0].y)],
        2 => vec![(filtered[0].x, filtered[0].y), (filtered[1].x, filtered[1].y)],
        _ => {
            let mut out = Vec::with_capacity(filtered.len() * 4);
            out.push((filtered[0].x, filtered[0].y));
            let mut prev = (filtered[0].x, filtered[0].y);
            for i in 1..filtered.len() - 1 {
                let ctrl = (filtered[i].x, filtered[i].y);
                let next = (
                    (filtered[i].x + filtered[i + 1].x) * 0.5,
                    (filtered[i].y + filtered[i + 1].y) * 0.5,
                );
                let segs = 3;
                for s in 1..=segs {
                    let t = s as f32 / segs as f32;
                    let inv = 1.0 - t;
                    let x = inv * inv * prev.0 + 2.0 * inv * t * ctrl.0 + t * t * next.0;
                    let y = inv * inv * prev.1 + 2.0 * inv * t * ctrl.1 + t * t * next.1;
                    out.push((x, y));
                }
                prev = next;
            }
            let last = filtered[filtered.len() - 1];
            out.push((last.x, last.y));
            out
        }
    }
}

/// Applies Shift-key constraints to shape endpoints:
/// - Line / Arrow: snaps angle to 45° increments.
/// - Rectangle / Ellipse: locks to square / circle aspect ratio.
pub fn constrain_shape_end(
    kind: ShapeKind,
    start: (f32, f32),
    end: (f32, f32),
    shift: bool,
) -> (f32, f32) {
    if !shift {
        return end;
    }
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return end;
    }
    match kind {
        ShapeKind::Line | ShapeKind::Arrow => {
            let step = std::f32::consts::FRAC_PI_4; // 45 deg
            let angle = dy.atan2(dx);
            let snapped = (angle / step).round() * step;
            (start.0 + len * snapped.cos(), start.1 + len * snapped.sin())
        }
        ShapeKind::Rectangle | ShapeKind::Ellipse => {
            let side = dx.abs().max(dy.abs());
            let sx = if dx < 0.0 { -1.0 } else { 1.0 };
            let sy = if dy < 0.0 { -1.0 } else { 1.0 };
            (start.0 + side * sx, start.1 + side * sy)
        }
    }
}

/// Snaps a straight freehand Shift-line to clean 15° increments.
pub fn constrain_freehand_line(start: (f32, f32), end: (f32, f32)) -> (f32, f32) {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return end;
    }
    let step = std::f32::consts::PI / 12.0; // 15 deg
    let angle = dy.atan2(dx);
    let snapped = (angle / step).round() * step;
    (start.0 + len * snapped.cos(), start.1 + len * snapped.sin())
}

/// Studio-grade barbed arrowhead geometry.
/// `shaft_end` terminates cleanly INSIDE the arrowhead so a round line cap never pokes past the tip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowGeom {
    pub shaft_end: (f32, f32),
    /// `[tip, left_wing, inner_notch, right_wing]`
    pub head: [(f32, f32); 4],
}

pub fn arrow_geometry(
    start: (f32, f32),
    end: (f32, f32),
    stroke_width: f32,
) -> Option<ArrowGeom> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 1.5 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;

    let head_len = (stroke_width * 3.1 + 13.0)
        .clamp(16.0, 52.0)
        .min(len * 0.72);
    let head_half_w = head_len * 0.44;
    let notch_back = head_len * 0.74;
    let shaft_back = head_len * 0.68;

    let base_x = end.0 - ux * head_len;
    let base_y = end.1 - uy * head_len;
    let left = (base_x + px * head_half_w, base_y + py * head_half_w);
    let right = (base_x - px * head_half_w, base_y - py * head_half_w);
    let notch = (end.0 - ux * notch_back, end.1 - uy * notch_back);
    let shaft_end = (end.0 - ux * shaft_back, end.1 - uy * shaft_back);

    Some(ArrowGeom {
        shaft_end,
        head: [end, left, notch, right],
    })
}

/// Returns triangle vertices `[tip, left_wing, right_wing]` for compatibility,
/// or `None` if vector length is effectively zero.
pub fn arrow_head_points(
    start: (f32, f32),
    end: (f32, f32),
    stroke_width: f32,
) -> Option<[(f32, f32); 3]> {
    arrow_geometry(start, end, stroke_width).map(|g| [g.head[0], g.head[1], g.head[3]])
}

/// Computes exact bounding box covering the entire shape, including all 4 barbed arrowhead vertices.
pub fn shape_exact_bounds(
    kind: ShapeKind,
    start: (f32, f32),
    end: (f32, f32),
    width: f32,
) -> BoundingBox {
    let pad = (width * 1.4 + 10.0).max(12.0);
    let mut bb = BoundingBox::from_rect(start.0, start.1, end.0, end.1, pad);
    if matches!(kind, ShapeKind::Arrow) {
        if let Some(geom) = arrow_geometry(start, end, width) {
            for v in geom.head {
                bb.min_x = bb.min_x.min(v.0 - 8.0);
                bb.min_y = bb.min_y.min(v.1 - 8.0);
                bb.max_x = bb.max_x.max(v.0 + 8.0);
                bb.max_y = bb.max_y.max(v.1 + 8.0);
            }
        }
    }
    bb
}

pub fn point_to_segment_distance_sq(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let abx = b.0 - a.0;
    let aby = b.1 - a.1;
    let apx = p.0 - a.0;
    let apy = p.1 - a.1;
    let ab_sq = abx * abx + aby * aby;
    if ab_sq <= 1e-6 {
        return apx * apx + apy * apy;
    }
    let t = ((apx * abx + apy * aby) / ab_sq).clamp(0.0, 1.0);
    let cx = a.0 + t * abx;
    let cy = a.1 + t * aby;
    let dx = p.0 - cx;
    let dy = p.1 - cy;
    dx * dx + dy * dy
}

/// Fast, accurate hit-testing for the smart stroke eraser.
pub fn item_hit_test(item: &DrawableItem, x: f32, y: f32, eraser_radius: f32) -> bool {
    let bb = item.bounds();
    if x < bb.min_x - eraser_radius
        || x > bb.max_x + eraser_radius
        || y < bb.min_y - eraser_radius
        || y > bb.max_y + eraser_radius
    {
        return false;
    }

    match item {
        DrawableItem::Freehand { points, width, .. } => {
            if points.is_empty() {
                return false;
            }
            let thresh = eraser_radius + width * 0.5;
            let thresh_sq = thresh * thresh;
            if points.len() == 1 {
                let dx = x - points[0].x;
                let dy = y - points[0].y;
                return dx * dx + dy * dy <= thresh_sq;
            }
            for w in points.windows(2) {
                let d_sq =
                    point_to_segment_distance_sq((x, y), (w[0].x, w[0].y), (w[1].x, w[1].y));
                if d_sq <= thresh_sq {
                    return true;
                }
            }
            false
        }
        DrawableItem::Shape {
            kind,
            start,
            end,
            width,
            filled,
            ..
        } => {
            let thresh = eraser_radius + width * 0.5;
            let thresh_sq = thresh * thresh;
            match kind {
                ShapeKind::Line | ShapeKind::Arrow => {
                    point_to_segment_distance_sq((x, y), *start, *end) <= thresh_sq
                }
                ShapeKind::Rectangle => {
                    let min_x = start.0.min(end.0);
                    let max_x = start.0.max(end.0);
                    let min_y = start.1.min(end.1);
                    let max_y = start.1.max(end.1);
                    if *filled
                        && x >= min_x - eraser_radius
                        && x <= max_x + eraser_radius
                        && y >= min_y - eraser_radius
                        && y <= max_y + eraser_radius
                    {
                        return true;
                    }
                    let edges = [
                        ((min_x, min_y), (max_x, min_y)),
                        ((max_x, min_y), (max_x, max_y)),
                        ((max_x, max_y), (min_x, max_y)),
                        ((min_x, max_y), (min_x, min_y)),
                    ];
                    edges
                        .iter()
                        .any(|(a, b)| point_to_segment_distance_sq((x, y), *a, *b) <= thresh_sq)
                }
                ShapeKind::Ellipse => {
                    let cx = (start.0 + end.0) * 0.5;
                    let cy = (start.1 + end.1) * 0.5;
                    let rx = ((end.0 - start.0).abs() * 0.5).max(1.0);
                    let ry = ((end.1 - start.1).abs() * 0.5).max(1.0);
                    let nx = (x - cx) / rx;
                    let ny = (y - cy) / ry;
                    let dist = (nx * nx + ny * ny).sqrt();
                    let norm_tol = thresh / rx.min(ry);
                    if *filled {
                        dist <= 1.0 + norm_tol.max(0.08)
                    } else {
                        (dist - 1.0).abs() <= norm_tol.max(0.08)
                    }
                }
            }
        }
        DrawableItem::StepBadge {
            x: bx,
            y: by,
            radius,
            ..
        } => {
            let r = radius + eraser_radius;
            let dx = x - bx;
            let dy = y - by;
            dx * dx + dy * dy <= r * r
        }
        DrawableItem::Text { bounds, .. } => {
            x >= bounds.min_x - eraser_radius
                && x <= bounds.max_x + eraser_radius
                && y >= bounds.min_y - eraser_radius
                && y <= bounds.max_y + eraser_radius
        }
    }
}
