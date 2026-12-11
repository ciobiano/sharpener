//! The storyboard: kainé's portfolio site, sketched by hand, noted, designed, extended by an
//! agent and exported, all on one page of one project.
//!
//! Chapters and their start times go to `chapters.json` beside the video, for the page's
//! chapter bar.

use crate::cursor::Cursor;
use crate::rec::{Rec, id_of};
use egui::{Pos2, pos2};
use serde_json::json;
use sharpener::editor::{Key, Modifiers};
use sharpener::geom::{V2, v2};
use sharpener::model::NodeId;
use std::path::{Path, PathBuf};

/// Average bit rate of the encoded video, in bits per second.
pub const BITRATE: i64 = 700_000;

/// Where things sit on the page, in world points.
const SKETCH: [f64; 4] = [0.0, 0.0, 720.0, 450.0];
const NOTE: V2 = V2 { x: 770.0, y: 40.0 };
const HOME: [f64; 4] = [1100.0, 0.0, 1440.0, 900.0];
const PROJECTS: [f64; 4] = [2700.0, 0.0, 1440.0, 1180.0];

const INK: &str = "#111111";
const MUTED: &str = "#6e6e73";

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/kaine")
}

fn img(name: &str) -> String {
    assets().join(format!("{name}.jpg")).display().to_string()
}

/// Height for `w` that keeps the image's own aspect.
fn img_h(name: &str, w: f64) -> f64 {
    let (iw, ih) = image::image_dimensions(assets().join(format!("{name}.jpg"))).unwrap();
    (w * ih as f64 / iw as f64).round()
}

fn node(key: &str) -> NodeId {
    NodeId(key.rsplit(':').next().unwrap().parse().unwrap())
}

/// The project as it is when the video starts: three pages, nothing drawn yet, and an agent
/// that has worked on the project before, so the Agent panel can @mention it.
pub fn setup(r: &mut Rec) {
    let info = r.mcp("get_basic_info", json!({}));
    let page = info["pages"][0]["id"].as_str().unwrap().to_string();
    r.mcp(
        "rename_pages",
        json!({"updates": [{"pageId": page, "name": "Home"}]}),
    );
    r.mcp("create_page", json!({"name": "Projects"}));
    r.mcp("create_page", json!({"name": "Journal"}));
    // Claude Code is connected over MCP and gets each message as it is posted.
    let agent = sharpener::comments::Author::agent(Some("claude-code"));
    r.ed().comments.touch_author(&agent);
    r.ed().comments.connected_agents = vec![agent];
    r.ed().delivery = sharpener::comments::Delivery::Auto;
}

// ---------------------------------------------------------------------------- drawing

fn screen_path(r: &Rec, pts: &[V2]) -> Vec<Pos2> {
    pts.iter().map(|p| r.screen(*p)).collect()
}

/// One pencil stroke through world points.
fn stroke(r: &mut Rec, pts: &[V2], secs: f64) {
    let path = screen_path(r, pts);
    r.move_to(path[0], 0.14);
    r.down();
    r.trace(&path[1..], secs);
    r.up();
}

/// A slightly wobbly hand-drawn rectangle, starting near its top-left corner.
fn rough_rect(x: f64, y: f64, w: f64, h: f64, wob: f64) -> Vec<V2> {
    let c = [
        v2(x + wob, y),
        v2(x + w, y + wob * 0.6),
        v2(x + w - wob * 0.4, y + h),
        v2(x - wob * 0.3, y + h - wob * 0.5),
        v2(x + wob * 1.4, y + wob * 0.2),
    ];
    let mut out = Vec::new();
    for s in c.windows(2) {
        for i in 0..12 {
            let t = i as f64 / 12.0;
            let bow = (t * std::f64::consts::PI).sin() * wob * 0.35;
            let d = s[1] - s[0];
            let n = v2(-d.y, d.x) * (1.0 / d.len().max(1.0));
            out.push(s[0] + d * t + n * bow);
        }
    }
    out.push(c[4]);
    out
}

/// Cursive-looking loops along a line: how a hand scribbles a word it isn't writing out.
fn scribble(x: f64, y: f64, len: f64, h: f64, loops: usize) -> Vec<V2> {
    let n = loops * 24;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let a = t * loops as f64 * std::f64::consts::TAU;
            v2(
                x + t * len - a.sin() * h * 0.28,
                y - (1.0 - a.cos()) * h * 0.5,
            )
        })
        .collect()
}

fn circle(c: V2, rad: f64) -> Vec<V2> {
    (0..=28)
        .map(|i| {
            let a = i as f64 / 26.0 * std::f64::consts::TAU - 1.9;
            c + v2(a.cos(), a.sin()) * rad
        })
        .collect()
}

// ---------------------------------------------------------------------------- chapters

pub fn run(r: &mut Rec, out: &Path, dark: bool) {
    setup(r);
    if dark {
        // The default ink is near black, which disappears on the dark canvas.
        r.ed().ink_color = sharpener::model::Color::rgb(236, 236, 240);
    }
    let mut chapters: Vec<(&str, f64)> = Vec::new();
    // Start framed on the sketch area, with room below for the tool bar. The first frames
    // let the tool bar fade in and stay out of the video, so its loop has no seam.
    r.tick();
    let cam = r.fit([-40.0, -60.0, 1020.0, 600.0], 24.0);
    r.ed().camera = cam;
    r.ed().revision += 1;
    r.cursor = pos2(620.0, 560.0);
    r.wait(0.8);
    r.start = r.frame;
    r.wait(0.3);

    // 1. Sketch ------------------------------------------------------------------------
    chapters.push(("Sketch", r.video_ms()));
    r.click_widget(Some("Button"), "More tools", 0.45);
    r.wait(0.15);
    let pencil = r
        .widget_where(|w| w.role == "Button" && w.label.starts_with("Pencil"))
        .expect("Pencil in More tools");
    r.move_to(pencil.center(), 0.3);
    r.click();
    r.kind = Cursor::Cross;
    let [sx, sy, sw, sh] = SKETCH;
    stroke(r, &rough_rect(sx, sy, sw, sh, 6.0), 0.75);
    // Nav: the name, three links, the menu button.
    stroke(r, &scribble(sx + 28.0, sy + 40.0, 58.0, 16.0, 4), 0.3);
    stroke(
        r,
        &[
            v2(sx + 270.0, sy + 34.0),
            v2(sx + 304.0, sy + 35.0),
            v2(sx + 318.0, sy + 34.0),
            v2(sx + 452.0, sy + 35.0),
        ],
        0.22,
    );
    stroke(r, &circle(v2(sx + sw - 34.0, sy + 34.0), 12.0), 0.2);
    // The wordmark.
    stroke(r, &scribble(sx + 190.0, sy + 262.0, 340.0, 92.0, 5), 0.8);
    // Image cards scattered around it, two of them crossed out as placeholders.
    let cards = [
        [sx + 46.0, sy + 78.0, 130.0, 96.0],
        [sx + 520.0, sy + 70.0, 140.0, 104.0],
        [sx + 30.0, sy + 300.0, 120.0, 110.0],
        [sx + 548.0, sy + 296.0, 136.0, 100.0],
    ];
    for (i, c) in cards.iter().enumerate() {
        stroke(r, &rough_rect(c[0], c[1], c[2], c[3], 3.0), 0.3);
        if i % 2 == 0 {
            stroke(
                r,
                &[
                    v2(c[0] + 6.0, c[1] + 6.0),
                    v2(c[0] + c[2] - 6.0, c[1] + c[3] - 6.0),
                ],
                0.1,
            );
        }
    }
    r.wait(0.3);

    // 2. Note --------------------------------------------------------------------------
    chapters.push(("Note", r.video_ms()));
    r.kind = Cursor::Arrow;
    r.click_widget(Some("Button"), "More tools", 0.45);
    r.wait(0.15);
    let sticky = r
        .widget_where(|w| w.role == "Button" && w.label.starts_with("Sticky"))
        .expect("Sticky note in More tools");
    r.move_to(sticky.center(), 0.3);
    r.click();
    let at = r.screen(NOTE);
    r.move_to(at, 0.45);
    r.click();
    r.kind = Cursor::Text;
    r.wait(0.2);
    r.type_canvas("Big wordmark. Cards float around it.", 30.0);
    r.wait(0.4);
    r.key_canvas(Key::Escape, Modifiers::default());
    r.kind = Cursor::Arrow;
    r.wait(0.3);

    // 3. Design ------------------------------------------------------------------------
    chapters.push(("Design", r.video_ms()));
    let [hx, hy, hw, hh] = HOME;
    let cam = r.fit([hx - 40.0, hy - 70.0, hw + 80.0, hh + 150.0], 16.0);
    r.camera_to(cam, 0.9);
    r.click_widget(Some("Button"), "Frame (F)", 0.4);
    r.kind = Cursor::Cross;
    let a = r.screen(v2(hx, hy));
    let b = r.screen(v2(hx + hw, hy + hh));
    r.move_to(a, 0.35);
    r.drag(b, 0.7);
    r.kind = Cursor::Arrow;
    // The drag snaps to whole points; set the exact size and the name the export uses.
    let frame_id = *r.ed().selection.first().expect("the new frame");
    let frame_key = format!("{}", frame_id.0);
    r.mcp(
        "update_styles",
        json!({"updates": [{"nodeIds": [frame_key], "styles": {
            "left": format!("{hx}px"), "top": format!("{hy}px"),
            "width": format!("{hw}px"), "height": format!("{hh}px"),
            "backgroundColor": "#ffffff", "overflow": "hidden"}}]}),
    );
    r.mcp(
        "rename_nodes",
        json!({"updates": [{"nodeId": frame_key, "name": "Home"}]}),
    );
    r.mcp("finish_working_on_nodes", json!({}));
    r.wait(0.3);
    // Nav and scroll hint, pasted in from the last version of the site.
    r.mcp(
        "write_html",
        json!({"targetNodeId": frame_key, "mode": "insert-children", "html": format!(r##"
<p layer-name="Logo" style="position:absolute; left:36px; top:30px; font-size:22px; font-weight:600; letter-spacing:-0.3px; color:{INK}">kainé</p>
<div layer-name="Links" style="position:absolute; left:552px; top:34px; display:flex; gap:40px">
  <p style="font-size:15px; color:{INK}">Projects</p><p style="font-size:15px; color:{INK}">About</p>
  <p style="font-size:15px; color:{INK}">Journal</p><p style="font-size:15px; color:{INK}">Contact</p>
</div>
<div layer-name="Menu" style="position:absolute; left:1360px; top:22px; width:46px; height:46px; border-radius:23px; background:{INK}; display:flex; flex-direction:column; justify-content:center; align-items:center; gap:4px">
  <div style="width:16px; height:2px; background:#ffffff"></div><div style="width:16px; height:2px; background:#ffffff"></div><div style="width:16px; height:2px; background:#ffffff"></div>
</div>
<p layer-name="Scroll" style="position:absolute; left:697px; top:850px; font-size:14px; color:{INK}">Scroll</p>"##)}),
    );
    r.mcp("finish_working_on_nodes", json!({}));
    r.wait(0.3);
    // The wordmark, typed with the Text tool, then set large in the Style panel.
    r.click_widget(Some("Button"), "Text (T)", 0.4);
    r.kind = Cursor::Text;
    let at = r.screen(v2(hx + 560.0, hy + 400.0));
    r.move_to(at, 0.35);
    r.click();
    r.type_canvas("Kainé", 9.0);
    r.key_canvas(Key::Escape, Modifiers::default());
    r.kind = Cursor::Arrow;
    if let Some(id) = r.ed().selection.first().copied() {
        r.mcp(
            "rename_nodes",
            json!({"updates": [{"nodeId": format!("{}", id.0), "name": "Kainé"}]}),
        );
    }
    r.wait(0.2);
    if r.find(Some("Button"), "Style").is_some() {
        let style = r.widget(Some("Button"), "Style");
        if r.find(Some("Label"), "Typography").is_none() {
            r.move_to(style.center(), 0.4);
            r.click();
            r.wait(0.2);
        }
    }
    let typo = r.widget(Some("Label"), "Typography");
    let size = r
        .widget_where(|w| {
            w.role == "SpinButton" && w.rect.min.y > typo.max.y + 30.0 && w.rect.max.x < 1100.0
        })
        .expect("font size field");
    r.move_to(size.center(), 0.45);
    r.click();
    r.wait(0.15);
    r.chord_ui(egui::Key::A, egui::Modifiers::COMMAND);
    r.type_ui("300", 8.0);
    r.key_ui(egui::Key::Enter);
    r.wait(0.3);
    // Drag the wordmark to the middle of the page.
    let text_id = *r.ed().selection.first().expect("the wordmark");
    let tr = r.ed().doc.world_rect(text_id).expect("wordmark bounds");
    let from = r.screen(tr.center());
    let to = r.screen(v2(hx + hw / 2.0, hy + hh / 2.0 + 10.0));
    r.move_to(from, 0.4);
    r.drag(to, 0.5);
    r.wait(0.2);
    // Project images, dragged in from a Finder window on the left.
    let drops: [(&str, f64, f64, f64); 5] = [
        ("archiving-history-collage", 56.0, 104.0, 170.0),
        ("photography-education-magazine", 470.0, 96.0, 230.0),
        ("digital-designer-portfolio-ui", 1180.0, 110.0, 210.0),
        ("street-fashion-orange", 80.0, 600.0, 180.0),
        ("red-macrame-bag", 1210.0, 560.0, 170.0),
    ];
    let mut first_card = None;
    for (name, x, y, w) in drops {
        let h = img_h(name, w);
        let centre = r.screen(v2(hx + x + w / 2.0, hy + y + h / 2.0));
        r.cursor = pos2(2.0, 520.0);
        let thumb = image::open(assets().join(format!("{name}.jpg")))
            .unwrap()
            .to_rgba8();
        let tw = 150u32;
        let th = tw * thumb.height() / thumb.width();
        r.ghost = Some(image::imageops::resize(
            &thumb,
            tw,
            th,
            image::imageops::FilterType::Triangle,
        ));
        r.move_to(centre, 0.45);
        r.ghost = None;
        let v = r.mcp(
            "write_html",
            json!({"targetNodeId": frame_key, "mode": "insert-children", "html": format!(
                r#"<img layer-name="{name}" src="{}" style="position:absolute; left:{x}px; top:{y}px; width:{w}px; height:{h}px" />"#,
                img(name))}),
        );
        r.mcp("finish_working_on_nodes", json!({}));
        first_card.get_or_insert(id_of(&v));
        r.wait(0.1);
    }
    // Make the first card bigger: select it, then Shift-drag its corner.
    let card = node(first_card.as_ref().unwrap());
    let cr = r.ed().doc.world_rect(card).unwrap();
    r.move_to(r.screen(cr.center()), 0.4);
    r.click();
    r.wait(0.15);
    let corner = r.screen(v2(cr.x + cr.w, cr.y + cr.h));
    r.move_to(corner, 0.3);
    r.hold(Modifiers {
        shift: true,
        ..Default::default()
    });
    let grow = r.screen(v2(cr.x + cr.w + 50.0, cr.y + cr.h + 62.0));
    r.drag(grow, 0.5);
    r.hold(Modifiers::default());
    r.ed().select(vec![]);
    r.wait(0.3);
    r.stills.push((r.frame, out.join(poster_name(dark))));
    r.wait(0.4);

    // 4. Agent -------------------------------------------------------------------------
    chapters.push(("Agent", r.video_ms()));
    r.click_widget(Some("Button"), "Agent", 0.5);
    r.wait(0.15);
    let input = r
        .widget_where(|w| w.role == "MultilineTextInput" && w.rect.min.x > r.canvas.max.x)
        .expect("agent composer");
    r.move_to(input.center(), 0.4);
    r.click();
    r.kind = Cursor::Text;
    r.type_ui("@Cla", 10.0);
    r.wait(0.3);
    r.key_ui(egui::Key::Enter);
    r.type_ui("make the Projects page in this style", 30.0);
    r.wait(0.25);
    r.key_ui(egui::Key::Enter);
    r.kind = Cursor::Arrow;
    r.move_to(pos2(880.0, 600.0), 0.4);
    let [px, py, pw, ph] = PROJECTS;
    let cam = r.fit([hx + 600.0, py - 70.0, pw + 1000.0, ph + 140.0], 16.0);
    r.camera_to(cam, 0.9);
    agent_builds_projects(r, [px, py, pw, ph]);
    let thread = r.st.comments.open.clone();
    if let Some(t) = thread {
        let by = sharpener::comments::Author::agent(Some("claude-code"));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        r.ed()
            .comments
            .reply(
                &t,
                &by,
                sharpener::comments::Draft::text(
                    "Added a Projects frame in the hero's style: the big heading, filter chips and three case cards with your images.",
                ),
                now,
            )
            .unwrap();
    }
    r.wait(1.3);

    // 5. Export ------------------------------------------------------------------------
    chapters.push(("Export", r.video_ms()));
    let cam = r.fit([hx - 40.0, hy - 70.0, hw + 80.0, hh + 150.0], 16.0);
    r.camera_to(cam, 0.8);
    // The frame's name label sits just above its top-left corner.
    let label = r.screen(v2(hx, hy)) + egui::vec2(18.0, -9.0);
    r.move_to(label, 0.45);
    r.click();
    r.wait(0.15);
    r.click_widget(Some("Button"), "Style", 0.4);
    r.wait(0.15);
    let panel = pos2(1120.0, 520.0);
    r.move_to(panel, 0.3);
    r.scroll(900.0, 0.6);
    r.wait(0.15);
    let export = r
        .widget_where(|w| w.role == "Button" && w.label.starts_with("Export “Home”"))
        .expect("Export button");
    r.move_to(export.center(), 0.4);
    r.click();
    r.ed().status = "Exported Home.png".into();
    r.wait(1.8);

    let json = serde_json::to_string_pretty(&json!({
        "fps": crate::rec::FPS,
        "duration": r.video_ms().round(),
        "chapters": chapters.iter().map(|(l, t)| json!({"label": l, "t": t.round()})).collect::<Vec<_>>(),
    }))
    .unwrap();
    std::fs::write(out.join("chapters.json"), json + "\n").unwrap();
}

pub fn poster_name(dark: bool) -> &'static str {
    if dark {
        "demo-dark.png"
    } else {
        "demo-light.png"
    }
}

/// What the agent does over MCP: a frame, then one section at a time.
fn agent_builds_projects(r: &mut Rec, [px, py, pw, ph]: [f64; 4]) {
    let step = |r: &mut Rec| r.wait(0.36);
    let ab = id_of(&r.mcp(
        "create_artboard",
        json!({"name": "Projects", "styles": {
            "width": format!("{pw}px"), "height": format!("{ph}px"),
            "left": format!("{px}px"), "top": format!("{py}px"),
            "backgroundColor": "#ffffff", "display": "flex", "flexDirection": "column",
            "padding": "30px 36px 40px 36px", "gap": "28px"}}),
    ));
    step(r);
    let html = |r: &mut Rec, html: String| {
        r.mcp(
            "write_html",
            json!({"targetNodeId": ab, "mode": "insert-children", "html": html}),
        );
    };
    html(
        r,
        format!(
            r##"<div layer-name="Nav" style="display:flex; justify-content:space-between; align-items:center; height:46px">
  <p style="font-size:22px; font-weight:600; letter-spacing:-0.3px; color:{INK}">kainé</p>
  <div style="display:flex; gap:40px"><p style="font-size:15px; color:{INK}">Projects</p><p style="font-size:15px; color:{INK}">About</p><p style="font-size:15px; color:{INK}">Journal</p><p style="font-size:15px; color:{INK}">Contact</p></div>
  <div style="width:46px; height:46px; border-radius:23px; background:{INK}; display:flex; flex-direction:column; justify-content:center; align-items:center; gap:4px"><div style="width:16px; height:2px; background:#ffffff"></div><div style="width:16px; height:2px; background:#ffffff"></div><div style="width:16px; height:2px; background:#ffffff"></div></div>
</div>"##
        ),
    );
    step(r);
    html(
        r,
        format!(
            r#"<p layer-name="Heading" style="font-size:236px; line-height:236px; letter-spacing:-10px; color:{INK}">Projects</p>"#
        ),
    );
    step(r);
    html(
        r,
        format!(
            r#"<div layer-name="Intro" style="display:flex; justify-content:flex-end"><p style="width:470px; font-size:19px; line-height:27px; color:{INK}">Work I've designed and built. These are sample projects for now, while I put together the full case studies.</p></div>"#
        ),
    );
    step(r);
    let chip = |label: &str, on: bool| {
        if on {
            format!(
                r#"<span style="padding:6px 13px; border-radius:16px; background:{INK}; color:#ffffff; font-size:13px">{label}</span>"#
            )
        } else {
            format!(
                r#"<span style="padding:5px 12px; border-radius:16px; border:1px solid {INK}; color:{INK}; font-size:13px">{label}</span>"#
            )
        }
    };
    let chips: String = std::iter::once(chip("Show all", true))
        .chain(
            [
                "Branding",
                "Graphic Design",
                "Editorial",
                "Packaging",
                "Content",
                "Web",
                "Product",
            ]
            .iter()
            .map(|l| chip(l, false)),
        )
        .collect();
    html(
        r,
        format!(
            r#"<div layer-name="Filter" style="display:flex; flex-direction:column; gap:12px"><p style="font-size:15px; color:{MUTED}">Filter</p><div style="display:flex; gap:8px">{chips}</div></div>"#
        ),
    );
    step(r);
    let cards = r.mcp(
        "write_html",
        json!({"targetNodeId": ab, "mode": "insert-children", "html":
            r#"<div layer-name="Cards" style="display:flex; gap:24px"></div>"#}),
    );
    let row = id_of(&cards);
    let w = (pw - 72.0 - 48.0) / 3.0;
    let h = (w * 0.75).round();
    for (name, title, tags) in [
        (
            "caribou-coffee-branding",
            "Coffee Roaster Identity",
            "Branding · Packaging",
        ),
        (
            "solar-energy-dashboard-ui",
            "Solar Energy Dashboard",
            "Product · Web",
        ),
        (
            "mighty-killers-hoodie-mockup",
            "Streetwear Label",
            "Branding · Graphic Design",
        ),
    ] {
        r.mcp(
            "write_html",
            json!({"targetNodeId": row, "mode": "insert-children", "html": format!(
                r#"<div layer-name="{title}" style="display:flex; flex-direction:column; gap:12px; width:{w}px">
  <img src="{}" style="width:{w}px; height:{h}px; object-fit:cover; border-radius:8px" />
  <p style="font-size:19px; color:{INK}">{title}</p>
  <p style="font-size:14px; color:{MUTED}">{tags}</p>
</div>"#, img(name))}),
        );
        step(r);
    }
    r.mcp("finish_working_on_nodes", json!({}));
    let _ = ph;
}

// ---------------------------------------------------------------------------- probe

fn dump(r: &Rec, title: &str) {
    println!("== {title}  canvas {:?}", r.canvas);
    for w in &r.widgets {
        if !w.label.is_empty() {
            println!(
                "{:<18} {:<36} {:?}",
                w.role,
                format!("{:?}", w.label),
                w.rect
            );
        }
    }
}

pub fn probe(r: &mut Rec, out: &Path) {
    setup(r);
    r.wait(0.1);
    r.click_widget(Some("Button"), "More tools", 0.2);
    r.wait(0.2);
    r.stills.push((r.frame, out.join("probe-more.png")));
    r.tick();
    dump(r, "more tools open");
}
