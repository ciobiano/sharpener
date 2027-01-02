//! Verification for rounded-corner frame clipping, true group/container opacity,
//! and all 16 CSS blend modes on the canvas.
//! Visual captures are saved under `.artifacts/rendering-upgrades/` (gitignored).

mod common;

use common::gpu;
use sharpener::editor::hit;
use sharpener::geom::{Rect, V2, v2};
use sharpener::io::{png, svg};
use sharpener::model::{BlendMode, Color, Document, Node, NodeId, NodeKind, Paint, Style};
use std::path::PathBuf;

const SCALE: f64 = 2.0;

fn add_root(
    doc: &mut Document,
    kind: NodeKind,
    rect: Rect,
    style: impl FnOnce(&mut Style),
) -> NodeId {
    let id = doc.alloc_id();
    let mut n = Node::new(id, kind, rect);
    style(&mut n.style);
    doc.nodes.insert(id, n);
    doc.root.push(id);
    id
}

fn add_child(
    doc: &mut Document,
    parent: NodeId,
    kind: NodeKind,
    rect: Rect,
    style: impl FnOnce(&mut Style),
) -> NodeId {
    let id = doc.alloc_id();
    let mut n = Node::new(id, kind, rect);
    style(&mut n.style);
    n.parent = Some(parent);
    doc.nodes.insert(id, n);
    doc.nodes.get_mut(&parent).unwrap().children.push(id);
    id
}

struct Shot {
    img: image::RgbaImage,
    origin: V2,
}

impl Shot {
    fn at(&self, x: f64, y: f64) -> [u8; 4] {
        let p = (v2(x, y) - self.origin) * SCALE;
        self.img.get_pixel(p.x as u32, p.y as u32).0
    }
}

fn artifact_name(base: &str) -> String {
    let phase = std::env::var("SHARPENER_PHASE").unwrap_or_else(|_| "after".into());
    format!("{base}-{phase}.png")
}

fn render(base: &str, doc: &Document, bg: Color) -> Shot {
    let g = gpu().expect("checked by caller");
    let b = svg::export_bounds(doc, &doc.root).unwrap();
    let img = png::render(g, doc, None, SCALE, Some(bg)).unwrap();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".artifacts/rendering-upgrades");
    std::fs::create_dir_all(&dir).unwrap();
    img.save(dir.join(artifact_name(base))).unwrap();
    Shot {
        img,
        origin: b.min(),
    }
}

fn near(actual: [u8; 4], expected: [u8; 4], tol: i32) -> bool {
    (0..4).all(|i| (actual[i] as i32 - expected[i] as i32).abs() <= tol)
}

// W3C Compositing and Blending Level 1 reference implementation.
fn w3c_blend(mode: BlendMode, src: [f32; 4], dst: [f32; 4]) -> [u8; 4] {
    let sa = src[3];
    let da = dst[3];
    let sc = [src[0], src[1], src[2]];
    let dc = [dst[0], dst[1], dst[2]];
    let lum = |c: [f32; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let sat = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    let clip_color = |c: [f32; 3]| {
        let l = lum(c);
        let lo = c[0].min(c[1]).min(c[2]);
        let hi = c[0].max(c[1]).max(c[2]);
        let mut out = c;
        if lo < 0.0 {
            for x in &mut out {
                *x = l + ((*x - l) * l) / (l - lo);
            }
        }
        if hi > 1.0 {
            for x in &mut out {
                *x = l + ((*x - l) * (1.0 - l)) / (hi - l);
            }
        }
        out
    };
    let set_lum = |c: [f32; 3], l: f32| {
        let d = l - lum(c);
        clip_color([c[0] + d, c[1] + d, c[2] + d])
    };
    let set_sat = |c: [f32; 3], s: f32| {
        let lo = c[0].min(c[1]).min(c[2]);
        let hi = c[0].max(c[1]).max(c[2]);
        if hi > lo {
            let k = s / (hi - lo);
            [(c[0] - lo) * k, (c[1] - lo) * k, (c[2] - lo) * k]
        } else {
            [0.0; 3]
        }
    };
    let sep = |f: &dyn Fn(f32, f32) -> f32| [f(dc[0], sc[0]), f(dc[1], sc[1]), f(dc[2], sc[2])];
    let hard_light = |cb: f32, cs: f32| {
        if cs <= 0.5 {
            cb * (2.0 * cs)
        } else {
            let s = 2.0 * cs - 1.0;
            cb + s - cb * s
        }
    };
    let soft_light = |cb: f32, cs: f32| {
        if cs <= 0.5 {
            cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
        } else {
            let d = if cb <= 0.25 {
                ((16.0 * cb - 12.0) * cb + 4.0) * cb
            } else {
                cb.sqrt()
            };
            cb + (2.0 * cs - 1.0) * (d - cb)
        }
    };
    let color_dodge = |cb: f32, cs: f32| {
        if cb <= 0.0 {
            0.0
        } else if cs >= 1.0 {
            1.0
        } else {
            (cb / (1.0 - cs)).min(1.0)
        }
    };
    let color_burn = |cb: f32, cs: f32| {
        if cb >= 1.0 {
            1.0
        } else if cs <= 0.0 {
            0.0
        } else {
            1.0 - ((1.0 - cb) / cs).min(1.0)
        }
    };
    let b = match mode {
        BlendMode::Normal => sc,
        BlendMode::Multiply => sep(&|cb, cs| cb * cs),
        BlendMode::Screen => sep(&|cb, cs| cb + cs - cb * cs),
        BlendMode::Overlay => sep(&|cb, cs| hard_light(cs, cb)),
        BlendMode::Darken => sep(&f32::min),
        BlendMode::Lighten => sep(&f32::max),
        BlendMode::ColorDodge => sep(&color_dodge),
        BlendMode::ColorBurn => sep(&color_burn),
        BlendMode::HardLight => sep(&hard_light),
        BlendMode::SoftLight => sep(&soft_light),
        BlendMode::Difference => sep(&|cb, cs| (cb - cs).abs()),
        BlendMode::Exclusion => sep(&|cb, cs| cb + cs - 2.0 * cb * cs),
        BlendMode::Hue => set_lum(set_sat(sc, sat(dc)), lum(dc)),
        BlendMode::Saturation => set_lum(set_sat(dc, sat(sc)), lum(dc)),
        BlendMode::Color => set_lum(sc, lum(dc)),
        BlendMode::Luminosity => set_lum(dc, lum(sc)),
    };
    let out_a = (sa + da * (1.0 - sa)).clamp(0.0, 1.0);
    let out = [0, 1, 2].map(|i| {
        let pm = sa * (1.0 - da) * sc[i] + da * (1.0 - sa) * dc[i] + sa * da * b[i];
        if out_a > 0.0 {
            (pm / out_a).clamp(0.0, 1.0)
        } else {
            0.0
        }
    });
    [
        (out[0] * 255.0).round() as u8,
        (out[1] * 255.0).round() as u8,
        (out[2] * 255.0).round() as u8,
        (out_a * 255.0).round() as u8,
    ]
}

#[test]
fn rounded_frame_clips_children_and_hit_testing() {
    let Some(_) = gpu() else { return };
    let bg = Color::rgb(0x1a, 0x1a, 0x24);
    let mut doc = Document::default();
    add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 200.0, 200.0),
        |s| {
            s.fills = vec![Paint::solid(bg)];
        },
    );
    let frame = add_root(
        &mut doc,
        NodeKind::Frame { clip: true },
        Rect::new(20.0, 20.0, 160.0, 160.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(0x30, 0x60, 0xc0))];
            s.corner_radius = 48.0;
        },
    );
    let child = add_child(
        &mut doc,
        frame,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 160.0, 160.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(0xe0, 0x30, 0x30))];
        },
    );
    // Second child inside the frame using Multiply blend against the red fill.
    add_child(
        &mut doc,
        frame,
        NodeKind::Rect,
        Rect::new(40.0, 40.0, 80.0, 80.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(0x80, 0xff, 0xff))];
            s.blend = BlendMode::Multiply;
        },
    );

    let shot = render("rounded-clip", &doc, bg);
    // Corner (24, 24) sits inside frame's AABB (20..180) but outside the 48px rounded corner arc.
    let corner = shot.at(24.0, 24.0);
    assert!(
        near(corner, [bg.r, bg.g, bg.b, 255], 3),
        "corner should show background, got {corner:?}"
    );
    // Edge inside rounded frame shows red child fill.
    let inside = shot.at(100.0, 35.0);
    assert!(
        near(inside, [0xe0, 0x30, 0x30, 255], 3),
        "inside edge should show red child, got {inside:?}"
    );
    // Center blends Multiply against red child fill: (0xe0*0x80/255, 0x30, 0x30).
    let blended = shot.at(100.0, 100.0);
    assert!(
        near(blended, [0x70, 0x30, 0x30, 255], 4),
        "center should multiply against red child, got {blended:?}"
    );
    // Hit testing respects the rounded clip.
    assert!(
        !hit::inside_ancestor_clips(&doc, child, v2(24.0, 24.0)),
        "corner outside rounded radius must be clipped for hit testing"
    );
    assert!(
        hit::inside_ancestor_clips(&doc, child, v2(100.0, 100.0)),
        "center inside rounded frame must pass clip hit test"
    );
    assert_eq!(hit::hit_test(&doc, v2(24.0, 24.0), 1.0), Some(frame));
    assert_eq!(hit::hit_test(&doc, v2(100.0, 35.0), 1.0), Some(child));
}

#[test]
fn group_and_frame_opacity_composite_children_once() {
    let Some(_) = gpu() else { return };
    let mut doc = Document::default();
    add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 320.0, 200.0),
        |s| {
            s.fills = vec![Paint::solid(Color::BLACK)];
        },
    );
    // Left: Group at 0.5 opacity with two overlapping opaque white children.
    let grp = add_root(
        &mut doc,
        NodeKind::Group,
        Rect::new(20.0, 20.0, 120.0, 120.0),
        |s| {
            s.opacity = 0.5;
        },
    );
    for r in [
        Rect::new(0.0, 0.0, 80.0, 80.0),
        Rect::new(30.0, 30.0, 80.0, 80.0),
    ] {
        add_child(&mut doc, grp, NodeKind::Rect, r, |s| {
            s.fills = vec![Paint::solid(Color::WHITE)];
        });
    }
    // Right: Frame at 0.5 opacity (no filters) with red + overlapping blue child.
    let frm = add_root(
        &mut doc,
        NodeKind::Frame { clip: false },
        Rect::new(170.0, 20.0, 120.0, 120.0),
        |s| {
            s.fills.clear();
            s.opacity = 0.5;
        },
    );
    add_child(
        &mut doc,
        frm,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 80.0, 80.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(255, 0, 0))];
        },
    );
    add_child(
        &mut doc,
        frm,
        NodeKind::Rect,
        Rect::new(30.0, 30.0, 80.0, 80.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(0, 0, 255))];
        },
    );
    // Bottom strip: nested translucent group (0.5 * 0.5 = 0.25) with overlapping white children.
    let outer = add_root(
        &mut doc,
        NodeKind::Group,
        Rect::new(20.0, 150.0, 270.0, 40.0),
        |s| {
            s.opacity = 0.5;
        },
    );
    let inner = add_child(
        &mut doc,
        outer,
        NodeKind::Group,
        Rect::new(0.0, 0.0, 270.0, 40.0),
        |s| {
            s.opacity = 0.5;
        },
    );
    for r in [
        Rect::new(0.0, 0.0, 160.0, 40.0),
        Rect::new(80.0, 0.0, 160.0, 40.0),
    ] {
        add_child(&mut doc, inner, NodeKind::Rect, r, |s| {
            s.fills = vec![Paint::solid(Color::WHITE)];
        });
    }

    let shot = render("group-opacity", &doc, Color::BLACK);
    let grp_one = shot.at(35.0, 35.0);
    let grp_both = shot.at(75.0, 75.0);
    assert!(
        near(grp_one, [128, 128, 128, 255], 4),
        "group single: {grp_one:?}"
    );
    assert!(
        near(grp_both, [128, 128, 128, 255], 4),
        "group overlap: {grp_both:?}"
    );

    let frm_overlap = shot.at(225.0, 75.0);
    assert!(
        near(frm_overlap, [0, 0, 128, 255], 4),
        "frame overlap should show pure blue at 50%, no red bleed: {frm_overlap:?}"
    );

    let nested = shot.at(120.0, 170.0);
    assert!(
        near(nested, [64, 64, 64, 255], 4),
        "nested translucent groups should composite at 25%: {nested:?}"
    );

    // SVG export writes opacity on the group <g>, not baked into the child fills.
    let s = svg::export(&doc, None, Some(Color::BLACK)).unwrap();
    assert!(
        s.contains(&format!("<g id=\"n{}\"", grp.0)) && s.contains("opacity=\"0.5\""),
        "SVG should emit opacity on container <g>:\n{s}"
    );
    assert!(
        !s.contains("fill-opacity=\"0.5\""),
        "SVG should not bake container opacity into child fills:\n{s}"
    );
}

#[test]
fn all_sixteen_blend_modes_match_w3c_on_canvas() {
    let Some(_) = gpu() else { return };
    let dst_color = Color::rgb(0x4a, 0x88, 0xd4);
    let src_color = Color::rgb(0xe8, 0x5c, 0x3a);
    let src_opacity = 0.85;
    let cell = 64.0;
    let gap = 8.0;
    let pad = 12.0;
    let total = pad * 2.0 + cell * 4.0 + gap * 3.0;

    let mut doc = Document::default();
    add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, total, total),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(0x18, 0x18, 0x1c))];
        },
    );

    for (idx, mode) in BlendMode::ALL.iter().enumerate() {
        let col = (idx % 4) as f64;
        let row = (idx / 4) as f64;
        let x = pad + col * (cell + gap);
        let y = pad + row * (cell + gap);
        add_root(&mut doc, NodeKind::Rect, Rect::new(x, y, cell, cell), |s| {
            s.fills = vec![Paint::solid(dst_color)];
        });
        add_root(
            &mut doc,
            NodeKind::Rect,
            Rect::new(x + 12.0, y + 12.0, cell - 24.0, cell - 24.0),
            |s| {
                s.fills = vec![Paint::solid(src_color)];
                s.opacity = src_opacity;
                s.blend = *mode;
            },
        );
    }

    let shot = render("blend-modes", &doc, Color::rgb(0x18, 0x18, 0x1c));
    let dst = [
        dst_color.r as f32 / 255.0,
        dst_color.g as f32 / 255.0,
        dst_color.b as f32 / 255.0,
        1.0,
    ];
    let src = [
        src_color.r as f32 / 255.0,
        src_color.g as f32 / 255.0,
        src_color.b as f32 / 255.0,
        src_opacity as f32,
    ];
    let mut failures = Vec::new();
    for (idx, mode) in BlendMode::ALL.iter().enumerate() {
        let col = (idx % 4) as f64;
        let row = (idx / 4) as f64;
        let cx = pad + col * (cell + gap) + cell * 0.5;
        let cy = pad + row * (cell + gap) + cell * 0.5;
        let actual = shot.at(cx, cy);
        let cpu = sharpener::render::filters::apply_blend(*mode, src, dst);
        let expected = cpu.map(|v| (v * 255.0).round() as u8);
        let local_expected = w3c_blend(*mode, src, dst);
        assert_eq!(expected, local_expected, "{mode:?} cpu ref mismatch");
        if !near(actual, expected, 4) {
            failures.push(format!(
                "{mode:?}: actual {actual:?}, expected {expected:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "blend mode mismatches:\n{}",
        failures.join("\n")
    );
}

#[test]
fn group_difference_blend_composites_children_before_blending() {
    let Some(_) = gpu() else { return };
    let mut doc = Document::default();
    add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 120.0, 120.0),
        |s| {
            s.fills = vec![Paint::solid(Color::WHITE)];
        },
    );
    let grp = add_root(
        &mut doc,
        NodeKind::Group,
        Rect::new(20.0, 20.0, 80.0, 80.0),
        |s| {
            s.blend = BlendMode::Difference;
        },
    );
    add_child(
        &mut doc,
        grp,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 60.0, 60.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(255, 0, 0))];
        },
    );
    add_child(
        &mut doc,
        grp,
        NodeKind::Rect,
        Rect::new(20.0, 20.0, 60.0, 60.0),
        |s| {
            s.fills = vec![Paint::solid(Color::rgb(0, 255, 0))];
        },
    );
    let shot = render("group-blend", &doc, Color::WHITE);
    // White - Green = Magenta (255, 0, 255); red underneath must not bleed into the difference.
    let overlap = shot.at(55.0, 55.0);
    assert!(
        near(overlap, [255, 0, 255, 255], 3),
        "group difference overlap: {overlap:?}"
    );
}
