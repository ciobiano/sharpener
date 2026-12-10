//! The default pencil ink stays readable on the dark canvas: strokes drawn with it render light
//! there and keep their stored color everywhere else.

mod common;

use common::*;

use sharpener::editor::{Editor, Tool};
use sharpener::geom::{Rect, V2, v2};
use sharpener::model::{Color, Node, NodeId, NodeKind};
use sharpener::render::scene::{self, SceneCache};

/// Average color of a node's triangles on the canvas, or `None` if it drew nothing.
fn drawn_rgb(ed: &Editor, cache: &mut SceneCache, id: NodeId, light_canvas: bool) -> Option<Color> {
    let frame = scene::workspace_canvas(ed, cache, V2::ZERO, false, false, light_canvas);
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for item in frame.items.iter().filter(|it| it.id == id) {
        for p in item.pieces.iter() {
            for v in &p.mesh.vertices {
                for (s, c) in sum.iter_mut().zip(v.color) {
                    *s += c;
                }
                n += 1.0;
            }
        }
    }
    (n > 0.0).then(|| {
        let c = |i: usize| (sum[i] / n * 255.0).round() as u8;
        Color::rgb(c(0), c(1), c(2))
    })
}

fn luma(c: Color) -> f32 {
    0.2126 * f32::from(c.r) + 0.7152 * f32::from(c.g) + 0.0722 * f32::from(c.b)
}

/// A pencil stroke on the bare canvas, one inside a white frame, and one in a picked color.
fn scene_with_strokes() -> (Editor, NodeId, NodeId, NodeId) {
    let mut e = editor(800.0, 400.0);
    e.add_node(
        Node::new(
            NodeId(0),
            NodeKind::Frame { clip: true },
            Rect::new(300.0, 20.0, 260.0, 200.0),
        ),
        None,
    );
    e.tool = Tool::Pencil;
    ev_drag(&mut e, v2(40.0, 80.0), v2(260.0, 80.0), 0.0, true);
    ev_drag(&mut e, v2(320.0, 80.0), v2(540.0, 80.0), 1000.0, true);
    e.ink_color = Color::rgb(0x2b, 0x7f, 0xff);
    ev_drag(&mut e, v2(40.0, 300.0), v2(260.0, 300.0), 2000.0, true);
    let stroke_at = |x: f64, y: f64| {
        e.doc
            .paint_order()
            .into_iter()
            .find(|id| {
                matches!(e.doc.get(*id).unwrap().kind, NodeKind::Stroke { .. })
                    && e.doc.world_rect(*id).unwrap().contains(v2(x, y))
            })
            .unwrap()
    };
    let (bare, framed, blue) = (
        stroke_at(150.0, 80.0),
        stroke_at(430.0, 80.0),
        stroke_at(150.0, 300.0),
    );
    (e, bare, framed, blue)
}

#[test]
fn default_ink_renders_light_on_the_dark_canvas() {
    let (e, bare, framed, blue) = scene_with_strokes();
    // The editor keeps storing the usual ink; only its rendering adapts.
    for id in [bare, framed] {
        assert_eq!(e.doc.get(id).unwrap().style.fill(), Some(Color::INK));
    }
    assert!(e.doc.get(framed).unwrap().parent.is_some());

    let mut cache = SceneCache::default();
    let dark_bare = drawn_rgb(&e, &mut cache, bare, false).unwrap();
    assert!(
        luma(dark_bare) > 200.0,
        "default ink on the dark canvas should be light, got {dark_bare:?}"
    );
    // Inside a white frame the backdrop is the frame, so the ink stays dark.
    let dark_framed = drawn_rgb(&e, &mut cache, framed, false).unwrap();
    assert_eq!(dark_framed, Color::INK);
    // A color the user picked is drawn as is.
    let dark_blue = drawn_rgb(&e, &mut cache, blue, false).unwrap();
    assert_eq!(dark_blue, Color::rgb(0x2b, 0x7f, 0xff));

    // Switching to the light canvas with the same cache brings the dark ink back.
    let light_bare = drawn_rgb(&e, &mut cache, bare, true).unwrap();
    assert_eq!(light_bare, Color::INK);
    assert_eq!(drawn_rgb(&e, &mut cache, framed, true).unwrap(), Color::INK);
}

#[test]
fn default_ink_follows_the_page_color() {
    let (mut e, bare, _, _) = scene_with_strokes();
    let mut cache = SceneCache::default();
    // A dark page color makes the ink light even with the light canvas on.
    e.doc.background = Some(Color::rgb(0x10, 0x18, 0x30));
    e.doc_stamp += 1;
    assert!(luma(drawn_rgb(&e, &mut cache, bare, true).unwrap()) > 200.0);
    // A light page color keeps it dark on the dark canvas.
    e.doc.background = Some(Color::rgb(0xfa, 0xf6, 0xe8));
    e.doc_stamp += 1;
    assert_eq!(drawn_rgb(&e, &mut cache, bare, false).unwrap(), Color::INK);
}

/// Renders land in the ignored `.artifacts/dark-ink/` folder for review.
fn save_evidence(img: &image::RgbaImage, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".artifacts/dark-ink");
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = img.save(dir.join(name));
    }
}

#[test]
fn default_ink_strokes_are_visible_on_the_dark_canvas_gpu() {
    let Some(g) = gpu() else { return };
    let (e, ..) = scene_with_strokes();
    let render = |light_canvas: bool| {
        let frame = scene::workspace_canvas(
            &e,
            &mut SceneCache::default(),
            V2::ZERO,
            true,
            false,
            light_canvas,
        );
        let size = [(e.viewport.x * SCALE) as u32, (e.viewport.y * SCALE) as u32];
        g.render_frame(&frame, size, SCALE as f32, [1.0; 4])
    };
    let is_light = |p: [u8; 4]| (p[0] as u32 + p[1] as u32 + p[2] as u32) > 600;
    let bare = Rect::new(40.0, 70.0, 220.0, 20.0);
    let framed = Rect::new(320.0, 70.0, 220.0, 20.0);

    let dark = render(false);
    save_evidence(&dark, "dark_canvas.png");
    let light_px = count(&dark, bare, is_light);
    assert!(
        light_px > 400,
        "stroke on the dark canvas: {light_px} light px"
    );
    assert!(count(&dark, framed, is_dark) > 400, "stroke in the frame");

    let light = render(true);
    save_evidence(&light, "light_canvas.png");
    assert!(
        count(&light, bare, is_dark) > 400,
        "stroke on the light canvas"
    );
}
