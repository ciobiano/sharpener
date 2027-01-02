//! Hit testing in world space.

use crate::geom::{Rect, V2};
use crate::ink;
use crate::model::{Document, NodeId, NodeKind};
use crate::render::draw;

/// Tolerance for thin geometry, in screen pixels.
const HIT_SLOP_PX: f64 = 4.0;

/// Whether `p` (world) is inside the clip regions of all of the node's ancestors.
pub fn inside_ancestor_clips(doc: &Document, id: NodeId, p: V2) -> bool {
    doc.ancestors(id).into_iter().all(|a| {
        let n = doc.get(a).unwrap();
        if !matches!(n.kind, NodeKind::Frame { clip: true }) {
            return true;
        }
        let Some(inv) = doc.node_transform(a).and_then(|xf| xf.inverse()) else {
            return false;
        };
        let lp = inv.apply(p);
        let lr = n.local_rect();
        if !lr.contains(lp) {
            return false;
        }
        let radii = n.style.corner_radii();
        !radii.iter().any(|&x| x > 0.0)
            || crate::vector::rounded_rect(lr, radii).contains(lp, false, 0.25)
    })
}

/// Shape test for a single node, ignoring children and clipping.
pub fn node_contains(doc: &Document, id: NodeId, p: V2, zoom: f64) -> bool {
    let Some(n) = doc.get(id) else { return false };
    let Some(inv) = doc.node_transform(id).and_then(|xf| xf.inverse()) else {
        return false;
    };
    let lp = inv.apply(p);
    let r = n.local_rect();
    let slop = HIT_SLOP_PX / zoom;
    match &n.kind {
        NodeKind::Frame { .. } | NodeKind::Rect | NodeKind::Text { .. } => r.contains(lp),
        NodeKind::Group => false,
        NodeKind::Stroke {
            points,
            width,
            thinning,
        } => {
            if !r.inflate(slop).contains(lp) {
                return false;
            }
            let max_r = ink::radius(*width, *thinning, 1.0);
            ink::distance_to_polyline(points, lp) <= max_r + slop
        }
        _ => {
            if !draw::draw_bounds(n, r).inflate(slop).contains(lp) {
                return false;
            }
            let Some(path) = draw::shape_path(n, r) else {
                return false;
            };
            let tol = 0.25 / zoom;
            let even_odd = matches!(
                n.kind,
                NodeKind::Path {
                    fill_rule: crate::model::FillRule::EvenOdd,
                    ..
                }
            );
            // Tiny shapes are easier to grab by their box.
            if r.w.min(r.h) * zoom < 8.0 && draw::is_area(n) && r.inflate(slop).contains(lp) {
                return true;
            }
            let filled =
                draw::is_area(n) && (!n.style.fills.is_empty() || n.style.stroke.is_none());
            (filled && path.contains(lp, even_odd, tol))
                || path.distance(lp, tol) <= n.style.stroke_width * 0.5 + slop
        }
    }
}

/// Topmost visible, unlocked node under `p`, deepest first.
pub fn hit_test(doc: &Document, p: V2, zoom: f64) -> Option<NodeId> {
    doc.paint_order().into_iter().rev().find(|id| {
        doc.is_effectively_visible(*id)
            && !doc.is_effectively_locked(*id)
            && node_contains(doc, *id, p, zoom)
            && inside_ancestor_clips(doc, *id, p)
    })
}

/// Screen-space rectangle of a top-level frame's name label.
pub fn frame_label_rect(frame_screen: &Rect) -> Rect {
    Rect::new(
        frame_screen.x,
        frame_screen.y - 29.0,
        frame_screen.w.max(26.0),
        24.0,
    )
}

fn bilerp_quad(corners: [V2; 4], hx: f64, hy: f64) -> V2 {
    let top = corners[0].lerp(corners[1], hx);
    let bot = corners[3].lerp(corners[2], hx);
    top.lerp(bot, hy)
}

fn point_in_quad(corners: [V2; 4], p: V2) -> bool {
    let mut pos = false;
    let mut neg = false;
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross > 0.0 {
            pos = true;
        } else if cross < 0.0 {
            neg = true;
        }
        if pos && neg {
            return false;
        }
    }
    true
}

/// Which of the 8 resize handles (fractions of the oriented quad) is under the screen point.
pub fn handle_at_oriented(corners_screen: [V2; 4], p: V2) -> Option<(f64, f64)> {
    const R: f64 = 7.0;
    let min_side = corners_screen[0]
        .dist(corners_screen[1])
        .min(corners_screen[1].dist(corners_screen[2]));
    let mut best: Option<((f64, f64), f64)> = None;
    for (hx, hy) in HANDLES {
        let hp = bilerp_quad(corners_screen, hx, hy);
        let d = (hp.x - p.x).abs().max((hp.y - p.y).abs());
        if (hx == 0.5 || hy == 0.5) && min_side < 24.0 {
            continue;
        }
        if d <= R && best.is_none_or(|(_, bd)| d < bd) {
            best = Some(((hx, hy), d));
        }
    }
    best.map(|b| b.0)
}

/// Which corner triggers rotation: outside the oriented box, outside the 7px resize handle,
/// and within 18 screen px of one of the 4 corners.
pub fn rotate_handle_at_oriented(corners_screen: [V2; 4], p: V2) -> Option<(f64, f64)> {
    const R: f64 = 18.0;
    if point_in_quad(corners_screen, p) || handle_at_oriented(corners_screen, p).is_some() {
        return None;
    }
    let corners = [
        ((0.0, 0.0), corners_screen[0]),
        ((1.0, 0.0), corners_screen[1]),
        ((1.0, 1.0), corners_screen[2]),
        ((0.0, 1.0), corners_screen[3]),
    ];
    let mut best: Option<((f64, f64), f64)> = None;
    for (h, c) in corners {
        let d = c.dist(p);
        if d <= R && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((h, d));
        }
    }
    best.map(|b| b.0)
}

/// Which of the 8 resize handles (fractions of the bounds) is under the screen point.
pub fn handle_at(bounds_screen: &Rect, p: V2) -> Option<(f64, f64)> {
    handle_at_oriented(crate::geom::Transform::rect_corners(*bounds_screen), p)
}

pub const HANDLES: [(f64, f64); 8] = [
    (0.0, 0.0),
    (0.5, 0.0),
    (1.0, 0.0),
    (1.0, 0.5),
    (1.0, 1.0),
    (0.5, 1.0),
    (0.0, 1.0),
    (0.0, 0.5),
];
