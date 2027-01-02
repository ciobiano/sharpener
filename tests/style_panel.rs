//! Style panel behavior driven headlessly through egui events: "Mixed" values, line height
//! "Auto", hex entry, drag-to-reorder, and light/dark captures of the panel
//! (saved under `.artifacts/style-polish/`, ignored by git).

mod common;

use common::gpu;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect as ERect, vec2};
use sharpener::editor::Editor;
use sharpener::geom::Rect;
use sharpener::model::{
    AutoLayout, Color, Document, Node, NodeId, NodeKind, Paint, Shadow, TextAlign,
};
use sharpener::ui::UiState;
use sharpener::ui::inspector::{self, reorder};

const W: f32 = 320.0;
const H: f32 = 1500.0;

struct Panel {
    ctx: egui::Context,
    ed: Editor,
    st: UiState,
    t: f64,
    /// Every texture upload so far, for the capture's renderer.
    uploads: Vec<(egui::TextureId, egui::epaint::ImageDelta)>,
}

impl Panel {
    fn new(ed: Editor) -> Panel {
        let ctx = egui::Context::default();
        sharpener::ui::setup_style(&ctx);
        ctx.set_theme(egui::ThemePreference::Dark);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        Panel {
            ctx,
            ed,
            st: UiState::default(),
            t: 0.0,
            uploads: vec![],
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.t += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(ERect::from_min_size(Pos2::ZERO, vec2(W, H))),
            time: Some(self.t),
            events,
            ..Default::default()
        };
        let (ed, st) = (&mut self.ed, &mut self.st);
        let mut out = self.ctx.run_ui(raw, |ui| {
            let bg = sharpener::theme::pal(ui).inspector;
            ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
            inspector::panel(ui, ed, st);
        });
        for (id, deltas) in out.textures_delta.set.drain() {
            self.uploads.extend(deltas.into_iter().map(|d| (id, d)));
        }
        out.textures_delta.clear();
        out
    }

    /// Settle layout and focus.
    fn settle(&mut self) -> egui::FullOutput {
        self.frame(vec![]);
        self.frame(vec![])
    }

    fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        self.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
    }

    /// Select all in the focused field, type `text`, press Enter.
    fn type_and_enter(&mut self, text: &str) {
        let key = |k, pressed, m| Event::Key {
            key: k,
            physical_key: Some(k),
            pressed,
            repeat: false,
            modifiers: m,
        };
        self.frame(vec![
            key(egui::Key::A, true, Modifiers::COMMAND),
            key(egui::Key::A, false, Modifiers::COMMAND),
        ]);
        self.frame(vec![Event::Text(text.into())]);
        self.frame(vec![key(egui::Key::Enter, true, Modifiers::NONE)]);
        self.frame(vec![key(egui::Key::Enter, false, Modifiers::NONE)]);
        self.settle();
    }
}

/// Positions of every painted text equal to `s`.
fn texts(out: &egui::FullOutput, s: &str) -> Vec<Pos2> {
    fn walk(shape: &egui::epaint::Shape, s: &str, found: &mut Vec<Pos2>) {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == s => {
                found.push(t.pos + t.galley.size() * 0.5)
            }
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, s, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for c in &out.shapes {
        walk(&c.shape, s, &mut found);
    }
    found
}

fn all_texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
    fn walk(shape: &egui::epaint::Shape, found: &mut Vec<(String, Pos2)>) {
        match shape {
            egui::epaint::Shape::Text(t) => found.push((t.galley.text().to_string(), t.pos)),
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for c in &out.shapes {
        walk(&c.shape, &mut found);
    }
    found
}

fn doc_with(nodes: Vec<Node>) -> (Editor, Vec<NodeId>) {
    let mut ed = Editor::new(Document::default());
    let ids: Vec<NodeId> = nodes.into_iter().map(|n| ed.add_node(n, None)).collect();
    ed.select(ids.clone());
    (ed, ids)
}

fn rect(radius: f64) -> Node {
    let mut n = Node::new(NodeId(0), NodeKind::Rect, Rect::new(0.0, 0.0, 80.0, 60.0));
    n.style.fills = vec![Paint::solid(Color::rgb(0x33, 0x66, 0x99))];
    n.style.corner_radius = radius;
    n
}

fn text_node() -> Node {
    Node::new(
        NodeId(0),
        NodeKind::Text {
            text: "Hello".into(),
            font_size: 16.0,
            auto_width: true,
            align: TextAlign::Left,
        },
        Rect::new(0.0, 0.0, 80.0, 20.0),
    )
}

#[test]
fn mixed_radius_shows_mixed_and_typing_sets_every_layer() {
    let (ed, ids) = doc_with(vec![rect(4.0), rect(8.0)]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let mixed = texts(&out, "Mixed");
    assert_eq!(mixed.len(), 1, "only the radius differs");
    let radius = texts(&out, "Radius")[0];
    assert!(
        (mixed[0].y - radius.y).abs() < 6.0,
        "{mixed:?} vs {radius:?}: {:?}",
        all_texts(&out)
    );

    p.click(mixed[0]);
    p.type_and_enter("6");
    for id in &ids {
        assert_eq!(p.ed.doc.get(*id).unwrap().style.corner_radius, 6.0);
    }
    assert!(texts(&p.settle(), "Mixed").is_empty());
}

#[test]
fn equal_radii_do_not_show_mixed() {
    let (ed, _) = doc_with(vec![rect(4.0), rect(4.0)]);
    let mut p = Panel::new(ed);
    assert!(texts(&p.settle(), "Mixed").is_empty());
}

#[test]
fn mixed_fill_lists_offer_to_replace_them_with_the_first_layers() {
    let mut b = rect(0.0);
    b.style.fills = vec![Paint::solid(Color::rgb(255, 0, 0))];
    let (ed, ids) = doc_with(vec![rect(0.0), b]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let btn = texts(&out, "Click to replace mixed fills");
    assert_eq!(btn.len(), 1);
    p.click(btn[0]);
    p.settle();
    let want = vec![Paint::solid(Color::rgb(0x33, 0x66, 0x99))];
    for id in &ids {
        assert_eq!(p.ed.doc.get(*id).unwrap().style.fills, want);
    }
    assert!(texts(&p.settle(), "Click to replace mixed fills").is_empty());
}

#[test]
fn mixed_shadow_lists_offer_to_replace_them() {
    let mut a = rect(0.0);
    a.style.shadows = vec![Shadow::default()];
    let (ed, ids) = doc_with(vec![a, rect(0.0)]);
    let mut p = Panel::new(ed);
    let btn = texts(&p.settle(), "Click to replace mixed shadows");
    assert_eq!(btn.len(), 1);
    p.click(btn[0]);
    p.settle();
    for id in &ids {
        assert_eq!(p.ed.doc.get(*id).unwrap().style.shadows.len(), 1);
    }
}

#[test]
fn hex_field_takes_typed_text_and_enter() {
    let (ed, ids) = doc_with(vec![rect(0.0)]);
    let mut p = Panel::new(ed);
    let hex = texts(&p.settle(), "336699");
    assert!(!hex.is_empty(), "the fill's hex is shown");
    p.click(hex[0]);
    p.type_and_enter("2B7FFF");
    let n = p.ed.doc.get(ids[0]).unwrap();
    assert_eq!(n.style.fill().unwrap().to_hex().to_lowercase(), "#2b7fff");
    assert_eq!(n.style.fills.len(), 1);
}

#[test]
fn line_height_zero_reads_auto_and_auto_sets_zero() {
    let (ed, ids) = doc_with(vec![text_node()]);
    let mut p = Panel::new(ed);
    let auto = texts(&p.settle(), "Auto");
    assert_eq!(auto.len(), 1, "line height 0 reads Auto");
    p.click(auto[0]);
    p.type_and_enter("150");
    assert_eq!(
        p.ed.doc.get(ids[0]).unwrap().text_style.line_height,
        Some(1.5)
    );
    let out = p.settle();
    let shown = texts(&out, "150");
    if shown.is_empty() {
        eprintln!("TEXTS {:?}", all_texts(&out));
    }
    assert_eq!(shown.len(), 1, "now shows 150 (and % beside it)");
    p.click(shown[0]);
    p.type_and_enter("auto");
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().text_style.line_height, None);
    assert_eq!(texts(&p.settle(), "Auto").len(), 1);
}

/// Drag the grip of `from` to the lower half of the row of grip `to`.
fn drag_grip(p: &mut Panel, scope: &str, from: usize, to: usize, drop_dy: f32) {
    let center = |p: &Panel, i: usize| {
        p.ctx
            .read_response(reorder::grip_id(scope, i))
            .expect("grip drawn")
            .rect
            .center()
    };
    let (a, b) = (center(p, from), center(p, to));
    let target = b + vec2(60.0, drop_dy);
    p.frame(vec![Event::PointerMoved(a)]);
    p.frame(vec![Event::PointerButton {
        pos: a,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let steps = 6;
    for s in 1..=steps {
        let q = a + (target - a) * (s as f32 / steps as f32);
        p.frame(vec![Event::PointerMoved(q)]);
    }
    p.frame(vec![Event::PointerMoved(target)]);
    p.frame(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    p.settle();
}

#[test]
fn dragging_a_fill_grip_reorders_the_fills() {
    let mut n = rect(0.0);
    let (r, g, b) = (
        Color::rgb(255, 0, 0),
        Color::rgb(0, 255, 0),
        Color::rgb(0, 0, 255),
    );
    n.style.fills = vec![Paint::solid(r), Paint::solid(g), Paint::solid(b)];
    let (ed, ids) = doc_with(vec![n]);
    let mut p = Panel::new(ed);
    p.settle();
    let fills = |p: &Panel| p.ed.doc.get(ids[0]).unwrap().style.fills.clone();
    // Rows show the top fill first: blue's row is the top one. Drop red on its upper half:
    // red becomes the top fill.
    drag_grip(&mut p, "fills", 0, 2, -9.0);
    assert_eq!(
        fills(&p),
        vec![Paint::solid(g), Paint::solid(b), Paint::solid(r)]
    );
    // Drop the top fill (red, now index 2) on the lower half of the bottom row (green):
    // red goes underneath green.
    drag_grip(&mut p, "fills", 2, 0, 9.0);
    assert_eq!(
        fills(&p),
        vec![Paint::solid(r), Paint::solid(g), Paint::solid(b)]
    );
    // One undo per drop.
    p.ed.undo();
    assert_eq!(
        fills(&p),
        vec![Paint::solid(g), Paint::solid(b), Paint::solid(r)]
    );
}

#[test]
fn dragging_a_shadow_grip_reorders_the_shadows() {
    let sh = |x: f64| Shadow {
        x,
        ..Shadow::default()
    };
    let mut n = rect(0.0);
    n.style.shadows = vec![sh(1.0), sh(2.0), sh(3.0)];
    let (ed, ids) = doc_with(vec![n]);
    let mut p = Panel::new(ed);
    p.settle();
    // A shadow row has three lines; its lower half starts about 40px below the grip.
    drag_grip(&mut p, "shadows", 0, 2, 60.0);
    let xs: Vec<f64> =
        p.ed.doc
            .get(ids[0])
            .unwrap()
            .style
            .shadows
            .iter()
            .map(|s| s.x)
            .collect();
    assert_eq!(xs, vec![2.0, 3.0, 1.0]);
}

/// A frame that exercises every kind of control in the panel.
fn showcase() -> Editor {
    let mut n = Node::new(
        NodeId(0),
        NodeKind::Frame { clip: false },
        Rect::new(0.0, 0.0, 240.0, 160.0),
    );
    n.style.fills = vec![
        Paint::solid(Color::rgb(0x2b, 0x7f, 0xff)),
        Paint::solid(Color::rgba(0xff, 0xff, 0xff, 128)),
    ];
    n.style.stroke = Some(Color::rgb(0x20, 0x20, 0x20));
    n.style.corner_radius = 12.0;
    n.style.shadows = vec![
        Shadow {
            y: 4.0,
            blur: 12.0,
            ..Shadow::default()
        },
        Shadow {
            inset: true,
            y: 2.0,
            blur: 4.0,
            ..Shadow::default()
        },
    ];
    n.layout = Some(AutoLayout::default());
    doc_with(vec![n]).0
}

fn capture(g: &sharpener::render::gpu::Headless, p: &mut Panel, light: bool) -> image::RgbaImage {
    p.ctx.set_theme(if light {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });
    p.settle();
    let out = p.settle();
    let ppp = out.pixels_per_point;
    let size = [(W * ppp) as u32, (H * ppp) as u32];
    let mut r = egui_wgpu::Renderer::new(
        &g.device,
        sharpener::render::gpu::OFFSCREEN_FORMAT,
        egui_wgpu::RendererOptions::default(),
    );
    for (id, d) in &p.uploads {
        r.update_texture(&g.device, &g.queue, *id, d);
    }
    let prims = p.ctx.tessellate(out.shapes, ppp);
    let sd = egui_wgpu::ScreenDescriptor {
        size_in_pixels: size,
        pixels_per_point: ppp,
    };
    let tex = g.target(size);
    let view = tex.create_view(&Default::default());
    let mut enc = g.device.create_command_encoder(&Default::default());
    let extra = r.update_buffers(&g.device, &g.queue, &mut enc, &prims, &sd);
    {
        let mut pass = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("panel"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        r.render(&mut pass, &prims, &sd);
    }
    g.queue.submit(extra.into_iter().chain([enc.finish()]));
    g.read(&tex)
}

#[test]
fn light_and_dark_captures_of_the_style_panel() {
    let Some(g) = gpu() else { return };
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".artifacts/style-polish");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, light) in [
        ("style-panel-dark.png", false),
        ("style-panel-light.png", true),
    ] {
        let mut p = Panel::new(showcase());
        let img = capture(g, &mut p, light);
        img.save(dir.join(name)).unwrap();
        // The panel background follows the theme.
        let bg = img.get_pixel(2, 2).0;
        let lum = bg[0] as u32 + bg[1] as u32 + bg[2] as u32;
        assert_eq!(lum > 384, light, "{name}: background {bg:?}");
    }
}

#[test]
fn picking_drop_shadow_in_the_mode_menu_sets_drop_and_clears_spread() {
    let mut a = rect(0.0);
    a.style.shadows = vec![Shadow {
        spread: 6.0,
        ..Shadow::default()
    }];
    let (ed, ids) = doc_with(vec![a]);
    let mut p = Panel::new(ed);
    let menu = texts(&p.settle(), "Box shadow");
    assert_eq!(menu.len(), 1, "the mode menu shows the current mode");
    p.click(menu[0]);
    let drop = texts(&p.settle(), "Drop shadow");
    assert_eq!(drop.len(), 1, "the open menu lists Drop shadow");
    p.click(drop[0]);
    let out = p.settle();
    let n = p.ed.doc.get(ids[0]).unwrap();
    assert!(n.style.shadows[0].drop);
    assert_eq!(
        n.style.shadows[0].spread, 0.0,
        "drop shadows have no spread"
    );
    assert_eq!(
        texts(&out, "Drop shadow").len(),
        1,
        "the menu now reads Drop shadow"
    );
}

#[test]
fn adding_a_filter_and_picking_invert_from_its_menu() {
    use sharpener::model::FilterKind;
    let (ed, ids) = doc_with(vec![rect(0.0)]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let header = texts(&out, "Filters");
    assert_eq!(header.len(), 1);
    // The header's "+" is the last control on the header row, at the panel's right edge.
    let plus = (0..60)
        .map(|i| Pos2::new(W - 4.0 - i as f32, header[0].y))
        .find(|pos| {
            let mut probe = Panel::new(doc_with(vec![rect(0.0)]).0);
            probe.settle();
            probe.click(*pos);
            probe.settle();
            probe
                .ed
                .doc
                .get(probe.ed.selection[0])
                .unwrap()
                .style
                .filters
                .len()
                == 1
        })
        .expect("a + button on the Filters header");
    p.click(plus);
    let out = p.settle();
    let n = p.ed.doc.get(ids[0]).unwrap();
    assert_eq!(
        n.style.filters.len(),
        1,
        "clicking the empty section adds a filter"
    );
    assert_eq!(n.style.filters[0].kind, FilterKind::Blur);
    let blur = texts(&out, "Blur");
    assert!(!blur.is_empty());
    p.click(*blur.last().unwrap());
    let invert = texts(&p.settle(), "Invert");
    assert_eq!(invert.len(), 1, "the open menu lists Invert");
    p.click(invert[0]);
    p.settle();
    let f = &p.ed.doc.get(ids[0]).unwrap().style.filters[0];
    assert_eq!(f.kind, FilterKind::Invert);
    assert_eq!(f.value, 100.0, "switching type takes that type's default");
}

/// A click on a section's title, found by its painted text.
fn click_title(p: &mut Panel, title: &str) {
    let out = p.settle();
    let at = *texts(&out, title)
        .first()
        .unwrap_or_else(|| panic!("no {title} title: {:?}", all_texts(&out)));
    p.click(at);
    p.settle();
}

#[test]
fn clicking_the_empty_filters_title_adds_one_blur_and_only_once() {
    let (ed, ids) = doc_with(vec![rect(0.0)]);
    let mut p = Panel::new(ed);
    click_title(&mut p, "Filters");
    let f = p.ed.doc.get(ids[0]).unwrap().style.filters.clone();
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0], sharpener::model::Filter::default());
    click_title(&mut p, "Filters");
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().style.filters.len(), 1);
}

#[test]
fn clicking_the_empty_shadow_title_adds_one_shadow_and_only_once() {
    let (ed, ids) = doc_with(vec![rect(0.0)]);
    let mut p = Panel::new(ed);
    click_title(&mut p, "Shadow");
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().style.shadows.len(), 1);
    click_title(&mut p, "Shadow");
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().style.shadows.len(), 1);
}

#[test]
fn clicking_the_empty_fill_title_adds_one_fill_and_only_once() {
    let mut n = rect(0.0);
    n.style.fills.clear();
    let (ed, ids) = doc_with(vec![n]);
    let mut p = Panel::new(ed);
    click_title(&mut p, "Fill");
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().style.fills.len(), 1);
    click_title(&mut p, "Fill");
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().style.fills.len(), 1);
}

fn text_of_size(size: f64) -> Node {
    let mut n = text_node();
    if let NodeKind::Text { font_size, .. } = &mut n.kind {
        *font_size = size;
    }
    n
}

#[test]
fn mixed_font_size_shows_mixed_and_typing_sets_every_text() {
    let (ed, ids) = doc_with(vec![text_of_size(12.0), text_of_size(16.0)]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let mixed = texts(&out, "Mixed");
    let size = texts(&out, "Size")[0];
    let at = mixed
        .iter()
        .find(|m| (m.y - size.y).abs() < 6.0)
        .unwrap_or_else(|| panic!("{mixed:?} vs {size:?}"));
    p.click(*at);
    p.type_and_enter("20");
    for id in &ids {
        let n = p.ed.doc.get(*id).unwrap();
        assert_eq!(n.kind.font_size(), Some(20.0));
    }
}

#[test]
fn mixed_text_colors_show_a_mixed_color_field() {
    let mut a = text_node();
    a.style.fills = vec![Paint::solid(Color::rgb(255, 0, 0))];
    let mut b = text_node();
    b.style.fills = vec![Paint::solid(Color::rgb(0, 0, 255))];
    let (ed, _) = doc_with(vec![a, b]);
    let mut p = Panel::new(ed);
    // The hex field is empty with a "Mixed" hint, so no hex text shows.
    let out = p.settle();
    assert!(texts(&out, "FF0000").is_empty() && texts(&out, "0000FF").is_empty());
    assert!(!texts(&out, "Mixed").is_empty());
}

#[test]
fn mixed_independent_corner_radius_shows_mixed_and_typing_sets_every_layer() {
    let mut a = rect(0.0);
    a.style.radii = Some([4.0; 4]);
    let mut b = rect(0.0);
    b.style.radii = Some([8.0; 4]);
    let (ed, ids) = doc_with(vec![a, b]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let tl = texts(&out, "TL")[0];
    let at = *texts(&out, "Mixed")
        .iter()
        .find(|m| (m.y - tl.y).abs() < 6.0)
        .unwrap_or_else(|| panic!("{:?}", all_texts(&out)));
    p.click(at);
    p.type_and_enter("6");
    for id in &ids {
        assert_eq!(
            p.ed.doc.get(*id).unwrap().style.corner_radii()[0],
            6.0,
            "top-left corner"
        );
    }
}

#[test]
fn mixed_side_border_widths_show_mixed() {
    let mk = |w: f64| {
        let mut n = rect(0.0);
        n.style.stroke = Some(Color::INK);
        n.style.stroke_sides = Some([w, 1.0, 1.0, 1.0]);
        n
    };
    let (ed, ids) = doc_with(vec![mk(2.0), mk(5.0)]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let t = texts(&out, "T")[0];
    let at = *texts(&out, "Mixed")
        .iter()
        .find(|m| (m.y - t.y).abs() < 6.0)
        .unwrap_or_else(|| panic!("{:?}", all_texts(&out)));
    p.click(at);
    p.type_and_enter("3");
    for id in &ids {
        assert_eq!(
            p.ed.doc.get(*id).unwrap().style.stroke_sides.unwrap()[0],
            3.0
        );
    }
}

fn render_sized(
    ed: Editor,
    width: f32,
    height: f32,
    margin: f32,
    light: bool,
) -> (Panel, egui::FullOutput) {
    let ctx = egui::Context::default();
    sharpener::ui::setup_style(&ctx);
    ctx.set_theme(if light {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let mut panel = Panel {
        ctx,
        ed,
        st: UiState::default(),
        t: 0.0,
        uploads: vec![],
    };
    let run = |panel: &mut Panel| {
        panel.t += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(ERect::from_min_size(Pos2::ZERO, vec2(width, height))),
            time: Some(panel.t),
            events: vec![],
            ..Default::default()
        };
        let (ed, st) = (&mut panel.ed, &mut panel.st);
        let mut out = panel.ctx.run_ui(raw, |ui| {
            let bg = sharpener::theme::pal(ui).inspector;
            ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(margin as i8))
                .show(ui, |ui| {
                    inspector::panel(ui, ed, st);
                });
        });
        for (id, deltas) in out.textures_delta.set.drain() {
            panel.uploads.extend(deltas.into_iter().map(|d| (id, d)));
        }
        out.textures_delta.clear();
        out
    };
    let _ = run(&mut panel);
    let out = run(&mut panel);
    (panel, out)
}

fn assert_no_horizontal_overflow(out: &egui::FullOutput, width: f32, label: &str) {
    fn walk(shape: &egui::epaint::Shape, clip: ERect, width: f32, label: &str) {
        if let egui::epaint::Shape::Vec(v) = shape {
            for s in v {
                walk(s, clip, width, label);
            }
            return;
        }
        let b = shape.visual_bounding_rect().intersect(clip);
        if b.is_positive() {
            assert!(
                b.right() <= width + 1.0 && b.left() >= -1.0,
                "{label}: shape bounds {b:?} overflow 0..={width}"
            );
        }
    }
    for c in &out.shapes {
        walk(&c.shape, c.clip_rect, width, label);
    }
}

fn horizontal_rules(out: &egui::FullOutput) -> Vec<f32> {
    fn walk(shape: &egui::epaint::Shape, ys: &mut Vec<f32>) {
        match shape {
            egui::epaint::Shape::LineSegment { points, .. }
                if (points[0].y - points[1].y).abs() < 0.5
                    && (points[1].x - points[0].x).abs() > 80.0 =>
            {
                ys.push(points[0].y);
            }
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, ys)),
            _ => {}
        }
    }
    let mut ys = vec![];
    for c in &out.shapes {
        walk(&c.shape, &mut ys);
    }
    ys
}

fn rich_frame() -> Editor {
    use sharpener::model::{Filter, Guide};
    let mut n = Node::new(
        NodeId(0),
        NodeKind::Frame { clip: false },
        Rect::new(0.0, 0.0, 240.0, 160.0),
    );
    n.style.fills = vec![
        Paint::solid(Color::rgb(0x2b, 0x7f, 0xff)),
        Paint::solid(Color::rgba(0xff, 0xff, 0xff, 128)),
    ];
    n.style.stroke = Some(Color::rgb(0x20, 0x20, 0x20));
    n.style.stroke_sides = Some([1.0, 2.0, 3.0, 4.0]);
    n.style.stroke_side_colors = Some([
        Color::rgb(0xe5, 0x48, 0x4d),
        Color::rgb(0x2b, 0x9a, 0x66),
        Color::rgb(0x25, 0x63, 0xeb),
        Color::rgb(0xe8, 0x6a, 0x10),
    ]);
    n.style.radii = Some([4.0, 8.0, 12.0, 16.0]);
    n.style.shadows = vec![Shadow {
        y: 4.0,
        blur: 12.0,
        ..Shadow::default()
    }];
    n.style.filters = vec![Filter::default()];
    n.style.guides = vec![Guide::default()];
    n.layout = Some(AutoLayout {
        padding: [8.0, 12.0, 16.0, 20.0],
        wrap: true,
        ..AutoLayout::default()
    });
    doc_with(vec![n]).0
}

fn linked_text_editor() -> Editor {
    use sharpener::tokens::{TokenRef, TokenType};
    let mut n = text_node();
    n.style.fills = vec![Paint::solid(Color::rgb(0x2b, 0x7f, 0xff))];
    n.tokens.insert(
        "color".into(),
        TokenRef {
            raw: "var(--accent)".into(),
            applied: "#2b7fff".into(),
            base: None,
        },
    );
    n.tokens.insert(
        "fontSize".into(),
        TokenRef {
            raw: "var(--size-lg)".into(),
            applied: "24px".into(),
            base: None,
        },
    );
    let mut ed = doc_with(vec![n]).0;
    let _ = ed
        .tokens
        .create(TokenType::Color, "--accent", "#2b7fff", "");
    let _ = ed
        .tokens
        .create(TokenType::FontSize, "--size-lg", "24px", "");
    ed
}

fn capture_sized(
    g: &sharpener::render::gpu::Headless,
    panel: &Panel,
    out: egui::FullOutput,
    width: f32,
    height: f32,
) -> image::RgbaImage {
    let ppp = out.pixels_per_point;
    let size = [(width * ppp) as u32, (height * ppp) as u32];
    let mut r = egui_wgpu::Renderer::new(
        &g.device,
        sharpener::render::gpu::OFFSCREEN_FORMAT,
        egui_wgpu::RendererOptions::default(),
    );
    for (id, d) in &panel.uploads {
        r.update_texture(&g.device, &g.queue, *id, d);
    }
    let prims = panel.ctx.tessellate(out.shapes, ppp);
    let sd = egui_wgpu::ScreenDescriptor {
        size_in_pixels: size,
        pixels_per_point: ppp,
    };
    let tex = g.target(size);
    let view = tex.create_view(&Default::default());
    let mut enc = g.device.create_command_encoder(&Default::default());
    let extra = r.update_buffers(&g.device, &g.queue, &mut enc, &prims, &sd);
    {
        let mut pass = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("panel-sized"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        r.render(&mut pass, &prims, &sd);
    }
    g.queue.submit(extra.into_iter().chain([enc.finish()]));
    g.read(&tex)
}

#[test]
fn empty_selection_panel_aligns_rows_and_separates_tokens_from_export() {
    for (label, width) in [("wide", 312.0), ("compact", 232.0)] {
        let (_, out) = render_sized(Editor::default(), width, 900.0, 8.0, false);
        assert_no_horizontal_overflow(&out, width, label);
        let tokens_y = texts(&out, "Tokens")[0].y;
        let export_y = texts(&out, "Export")[0].y;
        let rules = horizontal_rules(&out);
        assert!(
            rules.iter().any(|&y| y > tokens_y && y < export_y),
            "{label}: missing separator between Tokens ({tokens_y}) and Export ({export_y}): {rules:?}"
        );
    }
}

#[test]
fn selected_panel_has_no_overflow_at_compact_and_wide_widths() {
    for (label, width) in [("wide", 312.0), ("compact", 232.0)] {
        let (_, frame_out) = render_sized(rich_frame(), width, 2100.0, 8.0, false);
        assert_no_horizontal_overflow(&frame_out, width, &format!("frame-{label}"));
        let (_, text_out) = render_sized(linked_text_editor(), width, 1200.0, 8.0, false);
        assert_no_horizontal_overflow(&text_out, width, &format!("text-{label}"));
    }
}

#[test]
fn capture_after_style_panels() {
    let Some(g) = gpu() else { return };
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".artifacts/page-icon-style-panel/after");
    std::fs::create_dir_all(&dir).unwrap();
    struct CaptureSpec {
        name: &'static str,
        build: fn() -> Editor,
        width: f32,
        height: f32,
        light: bool,
    }
    let specs = [
        CaptureSpec {
            name: "empty-panel-dark.png",
            build: Editor::default,
            width: 312.0,
            height: 780.0,
            light: false,
        },
        CaptureSpec {
            name: "empty-panel-light.png",
            build: Editor::default,
            width: 312.0,
            height: 780.0,
            light: true,
        },
        CaptureSpec {
            name: "style-panel-dark.png",
            build: showcase,
            width: 312.0,
            height: 1680.0,
            light: false,
        },
        CaptureSpec {
            name: "style-panel-light.png",
            build: showcase,
            width: 312.0,
            height: 1680.0,
            light: true,
        },
        CaptureSpec {
            name: "style-panel-compact-dark.png",
            build: rich_frame,
            width: 232.0,
            height: 2050.0,
            light: false,
        },
        CaptureSpec {
            name: "text-linked-dark.png",
            build: linked_text_editor,
            width: 312.0,
            height: 1050.0,
            light: false,
        },
    ];
    for spec in specs {
        let (panel, out) = render_sized((spec.build)(), spec.width, spec.height, 8.0, spec.light);
        let img = capture_sized(g, &panel, out, spec.width, spec.height);
        img.save(dir.join(spec.name)).unwrap();
    }
}

fn plain_rect_editor() -> Editor {
    doc_with(vec![rect(8.0)]).0
}

fn plain_text_editor() -> Editor {
    doc_with(vec![text_node()]).0
}

#[test]
fn font_family_and_weight_pickers_update_text_style_and_bold() {
    let (ed, ids) = doc_with(vec![text_node()]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    let family = texts(&out, "Inter");
    assert_eq!(family.len(), 1, "Typography shows Inter family picker");
    let weight = texts(&out, "Regular");
    assert_eq!(weight.len(), 1, "Typography shows Regular weight picker");

    // Open weight menu and select Medium (500).
    p.click(weight[0]);
    let med = texts(&p.settle(), "Medium (500)");
    assert_eq!(med.len(), 1, "weight menu lists Medium (500)");
    p.click(med[0]);
    let out = p.settle();
    let n = p.ed.doc.get(ids[0]).unwrap();
    assert_eq!(n.text_style.font_weight, Some(500));
    assert!(!n.text_style.bold);
    assert_eq!(texts(&out, "Medium").len(), 1);

    // Select Bold (700) and verify `bold` stays aligned.
    p.click(texts(&out, "Medium")[0]);
    let bold = texts(&p.settle(), "Bold (700)");
    assert_eq!(bold.len(), 1);
    p.click(bold[0]);
    p.settle();
    let n = p.ed.doc.get(ids[0]).unwrap();
    assert_eq!(n.text_style.font_weight, Some(700));
    assert!(n.text_style.bold);

    // Undo restores Medium (500).
    p.ed.undo();
    let n = p.ed.doc.get(ids[0]).unwrap();
    assert_eq!(n.text_style.font_weight, Some(500));
    assert!(!n.text_style.bold);

    // Opening family menu lists Inter and keeps popup interactive.
    let inter = texts(&p.settle(), "Inter")[0];
    p.click(inter);
    let out = p.settle();
    assert!(texts(&out, "Inter").len() >= 2);
}

#[test]
fn calmer_style_panel_hides_inactive_optional_sections_under_more_and_collapses_export_and_video() {
    let (ed, ids) = doc_with(vec![rect(8.0)]);
    let mut p = Panel::new(ed);
    let out = p.settle();
    assert!(texts(&out, "Outline").is_empty());
    assert!(texts(&out, "Inner shadow").is_empty());
    assert!(texts(&out, "Hand-drawn").is_empty());
    assert!(texts(&out, "Guides").is_empty());
    assert_eq!(texts(&out, "More").len(), 1);
    assert!(
        texts(&out, "Copy as PNG").is_empty(),
        "Export starts collapsed"
    );
    assert!(texts(&out, "Record").is_empty(), "Video starts collapsed");

    // Clicking More and choosing Outline reveals the Outline section.
    p.click(texts(&out, "More")[0]);
    let out = p.settle();
    let opt = texts(&out, "Outline");
    assert_eq!(opt.len(), 1);
    p.click(opt[0]);
    let out = p.settle();
    assert!(p.ed.doc.get(ids[0]).unwrap().style.outline.is_some());
    assert!(!texts(&out, "Outline").is_empty());

    // Clicking Export and Video expands them.
    p.click(texts(&out, "Export")[0]);
    let out = p.settle();
    assert!(!texts(&out, "Copy as PNG").is_empty());
    p.click(texts(&out, "Video")[0]);
    let out = p.settle();
    assert!(!texts(&out, "Record").is_empty());
}

#[test]
fn capture_ui_workflow_pack_panels() {
    let Some(g) = gpu() else { return };
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".artifacts/ui-workflow-pack/after");
    std::fs::create_dir_all(&dir).unwrap();
    struct CaptureSpec {
        name: &'static str,
        build: fn() -> Editor,
        width: f32,
        height: f32,
        light: bool,
    }
    let specs = [
        CaptureSpec {
            name: "style-panel-plain-rect-dark.png",
            build: plain_rect_editor,
            width: 312.0,
            height: 780.0,
            light: false,
        },
        CaptureSpec {
            name: "style-panel-dark.png",
            build: showcase,
            width: 312.0,
            height: 1320.0,
            light: false,
        },
        CaptureSpec {
            name: "text-typography-dark.png",
            build: plain_text_editor,
            width: 312.0,
            height: 1050.0,
            light: false,
        },
        CaptureSpec {
            name: "text-linked-dark.png",
            build: linked_text_editor,
            width: 312.0,
            height: 1050.0,
            light: false,
        },
    ];
    for spec in specs {
        let (panel, out) = render_sized((spec.build)(), spec.width, spec.height, 8.0, spec.light);
        let img = capture_sized(g, &panel, out, spec.width, spec.height);
        img.save(dir.join(spec.name)).unwrap();
    }
}

#[test]
fn rotation_controls_rotate_single_and_mixed_selection() {
    let mut n1 = Node::new(NodeId(0), NodeKind::Rect, Rect::new(0.0, 0.0, 100.0, 60.0));
    n1.rotation = 0.0;
    let mut n2 = Node::new(
        NodeId(0),
        NodeKind::Rect,
        Rect::new(140.0, 0.0, 100.0, 60.0),
    );
    n2.rotation = 30.0;
    let (ed, ids) = doc_with(vec![n1, n2]);
    let mut p = Panel::new(ed);
    p.ed.select(vec![ids[0]]);
    let out = p.settle();
    assert!(!texts(&out, "R").is_empty(), "missing R label");
    assert!(!texts(&out, "°").is_empty(), "missing degree suffix");
    let plus90 = texts(&out, "+90°")[0];
    p.click(plus90);
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().rotation, 90.0);
    let minus90 = texts(&p.settle(), "-90°")[0];
    p.click(minus90);
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().rotation, 0.0);

    // Multi-selection with different angles displays Mixed and rotates both layers.
    p.ed.select(ids.clone());
    let out = p.settle();
    assert!(!texts(&out, "Mixed").is_empty(), "expected Mixed rotation");
    let plus90 = texts(&out, "+90°")[0];
    p.click(plus90);
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().rotation, 90.0);
    assert_eq!(p.ed.doc.get(ids[1]).unwrap().rotation, 120.0);

    if let Some(g) = gpu() {
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".artifacts/layer-rotation");
        std::fs::create_dir_all(&dir).unwrap();
        let (panel, out) = render_sized(plain_rect_editor(), 312.0, 780.0, 8.0, false);
        let img = capture_sized(g, &panel, out, 312.0, 780.0);
        img.save(dir.join("style-panel-rotation.png")).unwrap();
    }
}

fn rect_with_shadow_and_filter() -> Editor {
    use sharpener::model::Filter;
    let mut n = rect(8.0);
    n.style.shadows = vec![Shadow {
        y: 4.0,
        blur: 12.0,
        ..Shadow::default()
    }];
    n.style.filters = vec![Filter::default()];
    doc_with(vec![n]).0
}

#[test]
fn capture_accordions_and_dropdowns() {
    let Some(g) = gpu() else { return };
    let phase = std::env::var("SHARPENER_PHASE").unwrap_or_else(|_| "after".into());
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".artifacts/accordions-and-dropdowns")
        .join(&phase);
    std::fs::create_dir_all(&dir).unwrap();
    let save_crop = |img: image::RgbaImage, name: &str, h: u32| {
        let ch = h.min(img.height());
        let cropped = image::imageops::crop_imm(&img, 0, 0, img.width(), ch).to_image();
        cropped.save(dir.join(name)).unwrap();
    };

    // 1. Populated Shadow + Filters panel (dark).
    {
        let mut p = Panel::new(rect_with_shadow_and_filter());
        let out = p.settle();
        let img = capture_sized(g, &p, out, W, H);
        save_crop(img, "panel-shadow-filters-dark.png", 980);
    }
    // 2. Open Blend mode dropdown (dark).
    {
        let mut p = Panel::new(rect_with_shadow_and_filter());
        let out = p.settle();
        let trigger = texts(&out, "Normal")[0];
        p.click(trigger);
        let out = p.settle();
        let img = capture_sized(g, &p, out, W, H);
        save_crop(img, "dropdown-blend-dark.png", 980);
    }
    // 3. Open Filters kind dropdown (dark).
    {
        let mut p = Panel::new(rect_with_shadow_and_filter());
        let out = p.settle();
        let trigger = *texts(&out, "Blur").last().unwrap();
        p.click(trigger);
        let out = p.settle();
        let img = capture_sized(g, &p, out, W, H);
        save_crop(img, "dropdown-filters-dark.png", 1080);
    }
    // 4. Open Font family dropdown (dark).
    {
        let mut p = Panel::new(plain_text_editor());
        let out = p.settle();
        let trigger = texts(&out, "Inter")[0];
        p.click(trigger);
        let out = p.settle();
        let img = capture_sized(g, &p, out, W, H);
        save_crop(img, "dropdown-font-dark.png", 980);
    }
    if phase == "after" {
        for (light, name) in [
            (false, "accordion-collapsed-and-open-dark.png"),
            (true, "accordion-collapsed-and-open-light.png"),
        ] {
            let mut p = Panel::new(rect_with_shadow_and_filter());
            if light {
                p.ctx.set_theme(egui::ThemePreference::Light);
            }
            click_title(&mut p, "Shadow");
            let out = p.settle();
            let img = capture_sized(g, &p, out, W, H);
            save_crop(img, name, 900);
        }
    }
}

#[test]
fn populated_accordions_collapse_reopen_and_animate() {
    let (ed, ids) = doc_with(vec![
        rect_with_shadow_and_filter()
            .doc
            .get(rect_with_shadow_and_filter().selection[0])
            .unwrap()
            .clone(),
    ]);
    let mut p = Panel::new(ed);
    p.ctx.all_styles_mut(|s| s.animation_time = 0.18);
    let out = p.settle();
    let filters_open_y = texts(&out, "Filters")[0].y;
    assert_eq!(texts(&out, "Box shadow").len(), 1);
    assert!(texts(&out, "1 shadow").is_empty());

    // Click Shadow title to collapse and sample a mid-transition frame (50ms < 180ms).
    let shadow_pos = texts(&out, "Shadow")[0];
    p.frame(vec![Event::PointerMoved(shadow_pos)]);
    p.frame(vec![Event::PointerButton {
        pos: shadow_pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let mid = p.frame(vec![Event::PointerButton {
        pos: shadow_pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    let mid2 = p.frame(vec![]);
    let filters_mid_y = texts(&mid2, "Filters")[0].y;
    let _ = mid;
    // Settle completely closed.
    let mut closed = mid2;
    for _ in 0..8 {
        closed = p.frame(vec![]);
    }
    let filters_closed_y = texts(&closed, "Filters")[0].y;
    assert!(
        filters_closed_y < filters_open_y - 40.0,
        "Filters moves up after Shadow collapses: open={filters_open_y}, closed={filters_closed_y}"
    );
    assert!(
        filters_mid_y < filters_open_y && filters_mid_y > filters_closed_y,
        "expected animated midpoint: open={filters_open_y}, mid={filters_mid_y}, closed={filters_closed_y}"
    );
    assert!(texts(&closed, "Box shadow").is_empty());
    assert_eq!(texts(&closed, "1 shadow").len(), 1);

    // Clicking Shadow title again reopens it cleanly.
    p.click(texts(&closed, "Shadow")[0]);
    let mut reopened = p.frame(vec![]);
    for _ in 0..8 {
        reopened = p.frame(vec![]);
    }
    assert_eq!(texts(&reopened, "Box shadow").len(), 1);
    assert!(texts(&reopened, "1 shadow").is_empty());

    // Collapse Filters and verify summary + reopen.
    p.click(texts(&reopened, "Filters")[0]);
    let mut f_closed = p.frame(vec![]);
    for _ in 0..8 {
        f_closed = p.frame(vec![]);
    }
    assert_eq!(texts(&f_closed, "1 filter").len(), 1);
    assert_eq!(
        texts(&f_closed, "Blur").len(),
        1,
        "only Shadow's Blur label remains"
    );
    p.click(texts(&f_closed, "Filters")[0]);
    let mut f_open = p.frame(vec![]);
    for _ in 0..8 {
        f_open = p.frame(vec![]);
    }
    assert!(texts(&f_open, "1 filter").is_empty());
    assert!(texts(&f_open, "Blur").len() >= 2);

    // Clicking + on a collapsed Shadow section adds a shadow and forces it open.
    p.click(texts(&f_open, "Shadow")[0]);
    let mut s_closed = p.frame(vec![]);
    for _ in 0..8 {
        s_closed = p.frame(vec![]);
    }
    assert_eq!(texts(&s_closed, "1 shadow").len(), 1);
    let sy = texts(&s_closed, "Shadow")[0].y;
    let plus = Pos2::new(W - 14.0, sy);
    p.click(plus);
    let mut after_plus = p.frame(vec![]);
    for _ in 0..8 {
        after_plus = p.frame(vec![]);
    }
    assert_eq!(p.ed.doc.get(ids[0]).unwrap().style.shadows.len(), 2);
    assert!(texts(&after_plus, "Box shadow").len() >= 2);
}

#[test]
fn dropdown_foundation_uses_concentric_geometry_and_roomy_rows() {
    use sharpener::theme;
    use sharpener::ui::dropdown;

    assert_eq!(
        theme::MENU_RADIUS,
        theme::MENU_ITEM_RADIUS + theme::MENU_PADDING as u8
    );
    assert_eq!(theme::MENU_PADDING, 6);
    assert_eq!(theme::MENU_ITEM_RADIUS, 6);
    assert_eq!(theme::MENU_RADIUS, 12);
    assert_eq!(dropdown::ROW_H, 28.0);
    assert_eq!(dropdown::ROW_PAD_X, 10.0);

    let ctx = egui::Context::default();
    sharpener::ui::setup_style(&ctx);
    for th in [egui::Theme::Light, egui::Theme::Dark] {
        let style = ctx.style_of(th);
        assert_eq!(style.animation_time, 0.18);
        assert_eq!(style.spacing.menu_margin, egui::Margin::same(6));
        assert_eq!(
            style.visuals.menu_corner_radius,
            egui::CornerRadius::same(12)
        );
    }

    let mut p = Panel::new(rect_with_shadow_and_filter());
    let out = p.settle();
    let trigger = texts(&out, "Normal")[0];
    p.click(trigger);
    let open = p.settle();
    fn find_menu_rect(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::epaint::RectShape> {
        fn walk(s: &egui::epaint::Shape, found: &mut Option<egui::epaint::RectShape>) {
            match s {
                egui::epaint::Shape::Rect(r)
                    if r.corner_radius == egui::CornerRadius::same(theme::MENU_RADIUS)
                        && r.rect.width() >= dropdown::MIN_W - 1.0 =>
                {
                    *found = Some(r.clone());
                }
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, found)),
                _ => {}
            }
        }
        let mut found = None;
        for c in shapes {
            walk(&c.shape, &mut found);
        }
        found
    }
    let menu = find_menu_rect(&open.shapes).expect("open menu uses concentric MENU_RADIUS");
    assert!(menu.rect.width() >= dropdown::MIN_W - 1.0);
    let multiply = texts(&open, "Multiply")[0];
    p.click(multiply);
    let after = p.settle();
    assert_eq!(
        p.ed.doc.get(p.ed.selection[0]).unwrap().style.blend,
        sharpener::model::BlendMode::Multiply
    );
    assert!(
        find_menu_rect(&after.shapes).is_none(),
        "picking closes menu"
    );
}
