use crate::state::{DrawableItem, ShapeKind, StrokePoint};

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

/// Generates smooth polyline points via quadratic midpoint subdivision.
/// Useful for both rendering and fast accurate hit-testing.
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

/// Returns triangle vertices `[tip, left_wing, right_wing]` for an arrowhead,
/// or `None` if the vector length is effectively zero.
pub fn arrow_head_points(
    start: (f32, f32),
    end: (f32, f32),
    stroke_width: f32,
) -> Option<[(f32, f32); 3]> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 1e-3 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;

    let head_len = (stroke_width * 3.4 + 10.0).clamp(14.0, 48.0).min(len * 0.75);
    let head_half_w = head_len * 0.48;

    let base_x = end.0 - ux * head_len;
    let base_y = end.1 - uy * head_len;
    let left = (base_x + px * head_half_w, base_y + py * head_half_w);
    let right = (base_x - px * head_half_w, base_y - py * head_half_w);
    Some([end, left, right])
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
                let d_sq = point_to_segment_distance_sq((x, y), (w[0].x, w[0].y), (w[1].x, w[1].y));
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
                    (dist - 1.0).abs() <= norm_tol.max(0.08)
                }
            }
        }
        DrawableItem::Text { bounds, .. } => {
            x >= bounds.min_x - eraser_radius
                && x <= bounds.max_x + eraser_radius
                && y >= bounds.min_y - eraser_radius
                && y <= bounds.max_y + eraser_radius
        }
    }
}
