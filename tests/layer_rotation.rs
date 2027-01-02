//! Layer rotation tests covering serde, GPU rendering, rotated clipping, hit-testing,
//! interactive rotate/resize gestures, group normalization, exports, Excalidraw import, and MCP.

mod common;

use common::gpu;
use serde_json::json;
use sharpener::editor::{Button, Editor, InputEvent, Modifiers, hit};
use sharpener::geom::{Camera, Rect, Transform, V2, v2};
use sharpener::io::{excalidraw, pdf, png, svg};
use sharpener::mcp::{Out, exec};
use sharpener::model::{Color, Document, Node, NodeId, NodeKind, Paint, Style, TextAlign};
use sharpener::project::Store;
use sharpener::render::scene::{SceneCache, canvas};
use std::path::PathBuf;

const SCALE: f64 = 2.0;

fn add_root(
    doc: &mut Document,
    kind: NodeKind,
    rect: Rect,
    rot: f64,
    style: impl FnOnce(&mut Style),
) -> NodeId {
    let id = doc.alloc_id();
    let mut n = Node::new(id, kind, rect);
    n.rotation = rot;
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
    rot: f64,
    style: impl FnOnce(&mut Style),
) -> NodeId {
    let id = doc.alloc_id();
    let mut n = Node::new(id, kind, rect);
    n.rotation = rot;
    style(&mut n.style);
    n.parent = Some(parent);
    doc.nodes.insert(id, n);
    doc.nodes.get_mut(&parent).unwrap().children.push(id);
    id
}

fn near(actual: [u8; 4], expected: [u8; 4], tol: i32) -> bool {
    (0..4).all(|i| (actual[i] as i32 - expected[i] as i32).abs() <= tol)
}

fn artifacts_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".artifacts/layer-rotation");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn serde_rotation_is_backward_compatible() {
    let n = Node::new(NodeId(1), NodeKind::Rect, Rect::new(0.0, 0.0, 100.0, 50.0));
    let s = serde_json::to_string(&n).unwrap();
    assert!(
        !s.contains("rotation"),
        "zero rotation should be omitted: {s}"
    );
    let back: Node = serde_json::from_str(&s).unwrap();
    assert_eq!(back.rotation, 0.0);

    let mut rot_n = n.clone();
    rot_n.rotation = 33.5;
    let rs = serde_json::to_string(&rot_n).unwrap();
    assert!(rs.contains("33.5"), "{rs}");
    let rback: Node = serde_json::from_str(&rs).unwrap();
    assert_eq!(rback.rotation, 33.5);
}

#[test]
fn gpu_renders_rotated_layers_clips_and_overlay() {
    let Some(g) = gpu() else { return };
    let bg = Color::rgb(0x1e, 0x1e, 0x26);
    let mut doc = Document::default();
    add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(0.0, 0.0, 420.0, 260.0),
        0.0,
        |s| s.fills = vec![Paint::solid(bg)],
    );
    // 1. 45-degree rotated rectangle.
    let rect_id = add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(40.0, 60.0, 100.0, 60.0),
        45.0,
        |s| s.fills = vec![Paint::solid(Color::rgb(0xe8, 0x5d, 0x4a))],
    );
    // 2. 30-degree rotated clipping frame with a full-bleed overflowing child.
    let frame = add_root(
        &mut doc,
        NodeKind::Frame { clip: true },
        Rect::new(220.0, 40.0, 120.0, 100.0),
        30.0,
        |s| s.fills = vec![Paint::solid(Color::rgb(0x3a, 0x6e, 0xc8))],
    );
    let child = add_child(
        &mut doc,
        frame,
        NodeKind::Rect,
        Rect::new(-40.0, -40.0, 200.0, 180.0),
        15.0,
        |s| s.fills = vec![Paint::solid(Color::rgb(0x4a, 0xc8, 0x7e))],
    );
    // 3. Rotated text layer.
    add_root(
        &mut doc,
        NodeKind::Text {
            text: "Rotated".into(),
            font_size: 20.0,
            auto_width: true,
            align: TextAlign::Left,
        },
        Rect::new(60.0, 190.0, 90.0, 26.0),
        -15.0,
        |s| s.fills = vec![Paint::solid(Color::WHITE)],
    );

    let b = svg::export_bounds(&doc, &doc.root).unwrap();
    let img = png::render(g, &doc, None, SCALE, Some(bg)).unwrap();
    img.save(artifacts_dir().join("rotation-scene.png"))
        .unwrap();
    let at = |x: f64, y: f64| {
        let p = (v2(x, y) - b.min()) * SCALE;
        img.get_pixel(p.x as u32, p.y as u32).0
    };

    // Unrotated top-left corner of rect_id is outside the 45-degree rotated rect -> background.
    assert!(
        near(at(42.0, 62.0), [bg.r, bg.g, bg.b, 255], 3),
        "unrotated AABB corner should be background: {:?}",
        at(42.0, 62.0)
    );
    // Center of rect_id is red.
    assert!(
        near(at(90.0, 90.0), [0xe8, 0x5d, 0x4a, 255], 3),
        "center of rotated rect: {:?}",
        at(90.0, 90.0)
    );
    // Inside the 30-degree clipping frame -> green child.
    let fxf = doc.node_transform(frame).unwrap();
    let inside_pt = fxf.apply(v2(60.0, 50.0));
    assert!(
        near(at(inside_pt.x, inside_pt.y), [0x4a, 0xc8, 0x7e, 255], 3),
        "inside rotated clip frame: {:?}",
        at(inside_pt.x, inside_pt.y)
    );
    // Just outside the rotated frame's edge (where the unclipped child extends) -> background.
    let outside_pt = fxf.apply(v2(60.0, -12.0));
    assert!(
        near(at(outside_pt.x, outside_pt.y), [bg.r, bg.g, bg.b, 255], 3),
        "outside rotated clip frame should show bg: {:?}",
        at(outside_pt.x, outside_pt.y)
    );

    // Hit-testing matches rendered geometry.
    assert_eq!(hit::hit_test(&doc, v2(42.0, 62.0), 1.0), Some(doc.root[0]));
    assert_eq!(hit::hit_test(&doc, v2(90.0, 90.0), 1.0), Some(rect_id));
    assert!(!hit::inside_ancestor_clips(&doc, child, outside_pt));
    assert!(hit::inside_ancestor_clips(&doc, child, inside_pt));
    assert_eq!(hit::hit_test(&doc, outside_pt, 1.0), Some(doc.root[0]));
    assert_eq!(hit::hit_test(&doc, inside_pt, 1.0), Some(child));

    // Render selection overlay over the rotated rect for visual inspection.
    let mut ed = Editor::new(doc);
    ed.viewport = v2(420.0, 260.0);
    ed.camera = Camera {
        pan: V2::ZERO,
        zoom: 1.0,
    };
    ed.select(vec![rect_id]);
    let mut cache = SceneCache::default();
    let frame_draw = canvas(&ed, &mut cache, V2::ZERO, false);
    let overlay_img = g.render_frame(
        &frame_draw,
        [(420.0 * SCALE) as u32, (260.0 * SCALE) as u32],
        SCALE as f32,
        [
            bg.r as f64 / 255.0,
            bg.g as f64 / 255.0,
            bg.b as f64 / 255.0,
            1.0,
        ],
    );
    overlay_img
        .save(artifacts_dir().join("rotation-overlay.png"))
        .unwrap();
}

#[test]
fn interactive_rotate_snaps_and_undoes_in_one_step_and_resize_pins_anchor() {
    let mut doc = Document::default();
    let id = add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(100.0, 100.0, 120.0, 60.0),
        0.0,
        |s| s.fills = vec![Paint::solid(Color::rgb(0x30, 0x80, 0xe0))],
    );
    let mut ed = Editor::new(doc);
    ed.viewport = v2(400.0, 400.0);
    ed.select(vec![id]);

    // Press just outside the top-right corner (220, 100) to enter Gesture::Rotate.
    let start = v2(230.0, 90.0);
    let center = v2(160.0, 130.0);
    ed.handle(InputEvent::Modifiers(Modifiers::NONE));
    ed.handle(InputEvent::PointerDown {
        pos: start,
        button: Button::Primary,
        pressure: None,
        time_ms: 0.0,
    });
    // Drag ~47 degrees clockwise with Shift held -> snaps to 45 degrees.
    let target = start.rotate_about(center, 47f64.to_radians());
    ed.handle(InputEvent::Modifiers(Modifiers {
        shift: true,
        ..Modifiers::NONE
    }));
    ed.handle(InputEvent::PointerMove {
        pos: target,
        pressure: None,
        time_ms: 10.0,
    });
    assert_eq!(ed.active_rotation_deg(), Some(45.0));
    ed.handle(InputEvent::PointerUp {
        pos: target,
        button: Button::Primary,
        time_ms: 20.0,
    });
    ed.handle(InputEvent::Modifiers(Modifiers::NONE));
    assert_eq!(ed.doc.get(id).unwrap().rotation, 45.0);

    // One undo restores 0.0; one redo restores 45.0.
    ed.undo();
    assert_eq!(ed.doc.get(id).unwrap().rotation, 0.0);
    ed.redo();
    assert_eq!(ed.doc.get(id).unwrap().rotation, 45.0);

    // Resize the right-edge handle of the 45-degree rotated rect; left-edge anchor must not move.
    let xf0 = ed.doc.node_transform(id).unwrap();
    let anchor_before = xf0.apply(v2(0.0, 30.0));
    let right_handle = xf0.apply(v2(120.0, 30.0));
    let drag_to = xf0.apply(v2(160.0, 30.0));
    ed.handle(InputEvent::PointerDown {
        pos: right_handle,
        button: Button::Primary,
        pressure: None,
        time_ms: 25.0,
    });
    ed.handle(InputEvent::PointerMove {
        pos: drag_to,
        pressure: None,
        time_ms: 30.0,
    });
    ed.handle(InputEvent::PointerUp {
        pos: drag_to,
        button: Button::Primary,
        time_ms: 40.0,
    });
    let n = ed.doc.get(id).unwrap();
    assert!((n.rect.w - 160.0).abs() < 1e-6, "width: {}", n.rect.w);
    assert!((n.rect.h - 60.0).abs() < 1e-6, "height: {}", n.rect.h);
    let anchor_after = ed.doc.node_transform(id).unwrap().apply(v2(0.0, 30.0));
    assert!(
        anchor_after.dist(anchor_before) < 1e-6,
        "opposite edge moved from {anchor_before:?} to {anchor_after:?}"
    );
}

#[test]
fn normalize_rotated_group_preserves_child_world_positions() {
    let mut doc = Document::default();
    let g = add_root(
        &mut doc,
        NodeKind::Group,
        Rect::new(100.0, 100.0, 100.0, 100.0),
        30.0,
        |_| {},
    );
    let c = add_child(
        &mut doc,
        g,
        NodeKind::Rect,
        Rect::new(20.0, 30.0, 40.0, 20.0),
        15.0,
        |s| s.fills = vec![Paint::solid(Color::WHITE)],
    );
    let before = doc.world_corners(c).unwrap();
    let mut rec = sharpener::history::Recording::new("norm", &doc);
    let mut tx = sharpener::history::Tx::new(&mut doc, &mut rec);
    assert!(sharpener::layout::normalize_group(&mut tx, g));
    let after = doc.world_corners(c).unwrap();
    for (a, b) in before.iter().zip(&after) {
        assert!(a.dist(*b) < 1e-6, "corner moved: {a:?} -> {b:?}");
    }
}

#[test]
fn svg_pdf_excalidraw_and_mcp_handle_rotation() {
    let mut doc = Document::default();
    let id = add_root(
        &mut doc,
        NodeKind::Rect,
        Rect::new(50.0, 50.0, 100.0, 40.0),
        30.0,
        |s| s.fills = vec![Paint::solid(Color::rgb(0x22, 0x66, 0xcc))],
    );
    // SVG export includes transform="rotate(...)".
    let s = svg::export(&doc, None, Some(Color::WHITE)).unwrap();
    assert!(s.contains("transform=\"rotate(30 100 70)\""), "{s}");
    let b = svg::export_bounds(&doc, &doc.root).unwrap();
    let expected_b = Transform::rotate_about(v2(100.0, 70.0), 30f64.to_radians())
        .map_rect_bounds(Rect::new(50.0, 50.0, 100.0, 40.0));
    assert!(b.x <= expected_b.x + 1e-6 && b.right() >= expected_b.right() - 1e-6);

    // PDF export includes cm matrix inside the FlateDecode-compressed content stream.
    let pdf_bytes = pdf::export(&pdf::pages_for(&doc, None, false, Some(Color::WHITE)));
    let mut pdf_streams = String::new();
    let mut i = 0;
    let find = |h: &[u8], n: &[u8], from: usize| {
        h[from..]
            .windows(n.len())
            .position(|w| w == n)
            .map(|p| p + from)
    };
    while let Some(st) = find(&pdf_bytes, b"stream\n", i) {
        let start = st + 7;
        let Some(en) = find(&pdf_bytes, b"\nendstream", start) else {
            break;
        };
        if let Ok(dec) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf_bytes[start..en]) {
            pdf_streams.push_str(&String::from_utf8_lossy(&dec));
        }
        i = en + 10;
    }
    assert!(
        pdf_streams.contains("0.866 0.5 -0.5 0.866") && pdf_streams.contains(" cm"),
        "missing PDF rotation cm matrix:\n{pdf_streams}"
    );

    // Excalidraw import preserves editable rotation on rect and text.
    let exc = r##"{
        "type": "excalidraw",
        "elements": [
            {"id":"r1","type":"rectangle","x":10,"y":20,"width":100,"height":50,"angle":0.7853981633974483,"strokeColor":"#000","backgroundColor":"#f00"},
            {"id":"t1","type":"text","x":10,"y":90,"width":80,"height":24,"angle":-0.5235987755982988,"text":"Hi","fontSize":20,"strokeColor":"#000"}
        ]
    }"##;
    let edoc = excalidraw::import_scene(exc).unwrap();
    let rect_n = edoc
        .nodes
        .values()
        .find(|n| matches!(n.kind, NodeKind::Rect))
        .expect("rotated rect should stay a Rect, not baked Path");
    assert!((rect_n.rotation - 45.0).abs() < 1e-3, "{}", rect_n.rotation);
    let text_n = edoc
        .nodes
        .values()
        .find(|n| matches!(n.kind, NodeKind::Text { .. }))
        .expect("rotated text should exist");
    assert!(
        (text_n.rotation - (-30.0)).abs() < 1e-3,
        "{}",
        text_n.rotation
    );

    // MCP update_styles / get_computed_styles round-trip transform: rotate(...).
    let store =
        Store::open(std::env::temp_dir().join(format!("sharpener-rot-{:016x}", fastrand::u64(..))))
            .unwrap();
    let mut host = exec::SessionHost::new(store);
    host.ed = Editor::new(doc);
    let key = exec::node_key(&host.ed, 0, id);
    let run = |h: &mut exec::SessionHost, name: &str, args: serde_json::Value| {
        let outs = exec::call(h, name, &args).unwrap();
        match outs.into_iter().next() {
            Some(Out::Text(t)) => serde_json::from_str::<serde_json::Value>(&t)
                .unwrap_or(serde_json::Value::String(t)),
            _ => serde_json::Value::Null,
        }
    };
    let up = run(
        &mut host,
        "update_styles",
        json!({"updates": [{"nodeIds": [key], "styles": {"transform": "rotate(-45deg)"}}]}),
    );
    assert!(up.get("ignoredStyles").is_none(), "{up}");
    assert_eq!(host.ed.doc.get(id).unwrap().rotation, -45.0);
    let cs = run(&mut host, "get_computed_styles", json!({"nodeIds": [key]}));
    assert!(cs.to_string().contains("rotate(-45deg)"), "{cs}");
}
