//! A scripted session in the real app: every frame runs sketch-rs's own egui UI and canvas
//! renderer offscreen, input goes in as the same events the window would send, and a drawn
//! pointer is laid over the frame before it is encoded.

use crate::cursor::{Cursor, Sprites};
use crate::encoder::Encoder;
use egui::{Pos2, Rect as ERect, pos2};
use serde_json::Value;
use sketch_rs::editor::{Button, InputEvent, Key, Modifiers};
use sketch_rs::geom::{Camera, V2, v2};
use sketch_rs::mcp::{Out, exec};
use sketch_rs::render::frame::{self, Painter};
use sketch_rs::render::gpu::{self, Headless};
use sketch_rs::ui::{self, UiState};
use std::path::Path;

pub const FPS: f64 = 30.0;
/// Window size in points.
pub const WINDOW: [f32; 2] = [1280.0, 800.0];
/// Points to pixels: 1920 x 1200.
pub const PPP: f32 = 1.5;

/// A control the accessibility tree reported in the last frame.
#[derive(Debug, Clone)]
pub struct Widget {
    pub role: String,
    pub label: String,
    pub rect: ERect,
}

pub struct Rec {
    pub h: exec::SessionHost,
    pub st: UiState,
    ctx: egui::Context,
    gpu: Headless,
    painter: Painter,
    tex: wgpu::Texture,
    size: [u32; 2],
    pub frame: u64,
    pub cursor: Pos2,
    pub kind: Cursor,
    sprites: Sprites,
    pressed: Option<bool>,
    canvas_drag: bool,
    /// First frame that goes into the video, set by the script once the UI has settled.
    pub start: u64,
    /// A picture following the pointer, like a file dragged in from Finder.
    pub ghost: Option<image::RgbaImage>,
    events: Vec<egui::Event>,
    pub widgets: Vec<Widget>,
    pub canvas: ERect,
    enc: Option<Encoder>,
    /// Frames to also save as PNG, by frame number.
    pub stills: Vec<(u64, std::path::PathBuf)>,
}

fn ease(t: f64) -> f64 {
    // Ease in-out cubic: the pointer accelerates out of rest and settles on its target.
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

impl Rec {
    pub fn new(h: exec::SessionHost, st: UiState, out: Option<&Path>, bitrate: i64) -> Rec {
        let gpu = Headless::new().expect("no GPU adapter");
        let ctx = egui::Context::default();
        ui::setup_style(&ctx);
        ctx.enable_accesskit();
        let size = [
            (WINDOW[0] * PPP).round() as u32,
            (WINDOW[1] * PPP).round() as u32,
        ];
        let painter = Painter::new(&gpu.device, gpu::OFFSCREEN_FORMAT);
        let tex = gpu.target(size);
        let enc = out.map(|p| Encoder::create(p, size[0], size[1], bitrate).expect("encoder"));
        Rec {
            h,
            st,
            ctx,
            gpu,
            painter,
            tex,
            size,
            frame: 0,
            cursor: pos2(WINDOW[0] * 0.5, WINDOW[1] * 0.62),
            kind: Cursor::Arrow,
            sprites: Sprites::new(PPP),
            pressed: None,
            canvas_drag: false,
            start: u64::MAX,
            ghost: None,
            events: Vec::new(),
            widgets: Vec::new(),
            canvas: ERect::NOTHING,
            enc,
            stills: Vec::new(),
        }
    }

    pub fn ms(&self) -> f64 {
        self.frame as f64 * 1000.0 / FPS
    }

    pub fn ed(&mut self) -> &mut sketch_rs::editor::Editor {
        &mut self.h.ed
    }

    /// Render and encode one frame.
    pub fn tick(&mut self) {
        let t = self.frame as f64 / FPS;
        self.h.ed.tick(t * 1000.0);
        let mut events = std::mem::take(&mut self.events);
        events.insert(0, egui::Event::PointerMoved(self.cursor));
        let input = egui::RawInput {
            screen_rect: Some(ERect::from_min_size(
                Pos2::ZERO,
                egui::vec2(WINDOW[0], WINDOW[1]),
            )),
            viewports: std::iter::once((
                egui::ViewportId::ROOT,
                egui::ViewportInfo {
                    native_pixels_per_point: Some(PPP),
                    focused: Some(true),
                    ..Default::default()
                },
            ))
            .collect(),
            time: Some(t),
            predicted_dt: (1.0 / FPS) as f32,
            focused: true,
            events,
            ..Default::default()
        };
        let mut l = frame::layout(&self.ctx, input, &mut self.h.ed, &mut self.st);
        if let Some(update) = l.output.platform_output.accesskit_update.take() {
            self.widgets = update
                .nodes
                .iter()
                .filter_map(|(_, n)| {
                    let b = n.bounds()?;
                    let label = n
                        .label()
                        .or_else(|| n.value())
                        .unwrap_or_default()
                        .to_string();
                    Some(Widget {
                        role: format!("{:?}", n.role()),
                        label,
                        rect: ERect::from_min_max(
                            pos2(b.x0 as f32, b.y0 as f32),
                            pos2(b.x1 as f32, b.y1 as f32),
                        ),
                    })
                })
                .collect();
        }
        self.canvas = l.canvas;
        let view = self.tex.create_view(&Default::default());
        let grid = !self.st.show_grid_off;
        self.painter.paint(
            &self.gpu.device,
            &self.gpu.queue,
            &view,
            self.size,
            &self.ctx,
            l,
            &self.h.ed,
            grid,
        );
        let mut img = self.gpu.read(&self.tex);
        crate::cursor::traffic_lights(&mut img, PPP);
        if let Some(g) = &self.ghost {
            let at = self.cursor * PPP
                + egui::vec2(-0.5, -0.5) * egui::vec2(g.width() as f32, g.height() as f32);
            crate::cursor::blend(&mut img, g, at, 0.82);
        }
        self.sprites.draw(
            &mut img,
            self.kind,
            self.cursor,
            self.pressed.unwrap_or(false),
        );
        if let Some((_, path)) = self.stills.iter().find(|(f, _)| *f == self.frame) {
            img.save(path).unwrap();
        }
        // DEMO_REVIEW=DIR:N saves every Nth frame, small, for checking the storyboard.
        if let Some((dir, every)) = std::env::var("DEMO_REVIEW")
            .ok()
            .and_then(|v| {
                v.split_once(':')
                    .map(|(d, n)| (d.to_string(), n.parse::<u64>().ok()))
            })
            .and_then(|(d, n)| Some((d, n?)))
            && self.frame.is_multiple_of(every)
        {
            let small =
                image::imageops::resize(&img, 960, 600, image::imageops::FilterType::Triangle);
            small
                .save(Path::new(&dir).join(format!("{:05}.png", self.frame)))
                .unwrap();
        }
        if let Some(enc) = &mut self.enc
            && self.frame >= self.start
        {
            let pts = (self.frame - self.start) as f64 * 1000.0 / FPS;
            enc.append(&img, pts.round() as i64).unwrap();
        }
        self.frame += 1;
    }

    /// Time into the video, which starts at `start`.
    pub fn video_ms(&self) -> f64 {
        self.frame.saturating_sub(self.start) as f64 * 1000.0 / FPS
    }

    pub fn finish(self) {
        let end = self.video_ms().round() as i64;
        if let Some(enc) = self.enc {
            enc.finish(end).unwrap();
        }
    }

    pub fn wait(&mut self, secs: f64) {
        for _ in 0..(secs * FPS).round() as u64 {
            self.tick();
        }
    }

    // ------------------------------------------------------------------ pointer

    /// The app's rule: the canvas gets the pointer unless egui (a panel, the tool bar, a
    /// popup) is under it.
    fn in_canvas(&self, p: Pos2) -> bool {
        self.canvas.contains(p) && !self.ctx.is_pointer_over_egui()
    }

    fn canvas_pos(&self, p: Pos2) -> V2 {
        v2(
            (p.x - self.canvas.min.x) as f64,
            (p.y - self.canvas.min.y) as f64,
        )
    }

    /// Screen point (points) of a world point on the canvas.
    pub fn screen(&self, w: V2) -> Pos2 {
        let s = self.h.ed.camera.world_to_screen(w);
        pos2(
            self.canvas.min.x + s.x as f32,
            self.canvas.min.y + s.y as f32,
        )
    }

    fn pointer_to(&mut self, p: Pos2) {
        self.cursor = p;
        if self.in_canvas(p) || self.canvas_drag {
            let pos = self.canvas_pos(p);
            let time_ms = self.ms();
            self.h.ed.handle(InputEvent::PointerMove {
                pos,
                pressure: None,
                time_ms,
            });
        }
    }

    /// Glide the pointer to `to` over `secs`.
    pub fn move_to(&mut self, to: Pos2, secs: f64) {
        let from = self.cursor;
        let n = (secs * FPS).round().max(1.0) as u64;
        for i in 1..=n {
            let k = ease(i as f64 / n as f64) as f32;
            self.pointer_to(from + (to - from) * k);
            self.tick();
        }
    }

    /// Move along a path of screen points at an even speed, e.g. a pencil stroke.
    pub fn trace(&mut self, path: &[Pos2], secs: f64) {
        let lens: Vec<f32> = path.windows(2).map(|w| w[0].distance(w[1])).collect();
        let total: f32 = lens.iter().sum::<f32>().max(1.0);
        let n = (secs * FPS).round().max(1.0) as usize;
        // Several pointer events per frame, like a 120 Hz trackpad.
        let sub = 4;
        for i in 1..=n {
            for s in 1..=sub {
                let d = total * ((i - 1) * sub + s) as f32 / (n * sub) as f32;
                let mut acc = 0.0;
                let mut p = *path.last().unwrap();
                for (j, l) in lens.iter().enumerate() {
                    if acc + l >= d {
                        let k = if *l > 0.0 { (d - acc) / l } else { 0.0 };
                        p = path[j] + (path[j + 1] - path[j]) * k;
                        break;
                    }
                    acc += l;
                }
                self.pointer_to(p);
            }
            self.tick();
        }
    }

    fn egui_button(&mut self, pressed: bool) {
        self.events.push(egui::Event::PointerButton {
            pos: self.cursor,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
    }

    pub fn down(&mut self) {
        let p = self.cursor;
        self.pressed = Some(true);
        self.egui_button(true);
        if self.in_canvas(p) {
            self.canvas_drag = true;
            let pos = self.canvas_pos(p);
            let time_ms = self.ms();
            self.h.ed.handle(InputEvent::PointerDown {
                pos,
                button: Button::Primary,
                pressure: None,
                time_ms,
            });
        }
    }

    pub fn up(&mut self) {
        let p = self.cursor;
        self.pressed = Some(false);
        self.egui_button(false);
        if std::mem::take(&mut self.canvas_drag) {
            let pos = self.canvas_pos(p);
            let time_ms = self.ms();
            self.h.ed.handle(InputEvent::PointerUp {
                pos,
                button: Button::Primary,
                time_ms,
            });
        }
    }

    pub fn click(&mut self) {
        self.down();
        self.tick();
        self.tick();
        self.up();
        self.tick();
    }

    /// Press, glide to `to`, release.
    pub fn drag(&mut self, to: Pos2, secs: f64) {
        self.down();
        self.tick();
        self.move_to(to, secs);
        self.up();
        self.tick();
    }

    // ------------------------------------------------------------------ widgets

    pub fn find(&self, role: Option<&str>, label: &str) -> Option<ERect> {
        self.widgets
            .iter()
            .filter(|w| role.is_none_or(|r| w.role == r) && w.label == label)
            .map(|w| w.rect)
            .next()
    }

    pub fn widget(&self, role: Option<&str>, label: &str) -> ERect {
        self.find(role, label).unwrap_or_else(|| {
            for w in &self.widgets {
                eprintln!("  {:<14} {:?} {:?}", w.role, w.label, w.rect);
            }
            panic!("no widget {role:?} {label:?} in the last frame")
        })
    }

    /// Glide to a control and click it.
    pub fn click_widget(&mut self, role: Option<&str>, label: &str, secs: f64) {
        let r = self.widget(role, label);
        self.move_to(r.center(), secs);
        self.click();
    }

    /// The first control matching `pred`, by reading order.
    pub fn widget_where(&self, pred: impl Fn(&Widget) -> bool) -> Option<ERect> {
        let mut v: Vec<&Widget> = self.widgets.iter().filter(|w| pred(w)).collect();
        v.sort_by(|a, b| {
            (a.rect.min.y, a.rect.min.x)
                .partial_cmp(&(b.rect.min.y, b.rect.min.x))
                .unwrap()
        });
        v.first().map(|w| w.rect)
    }

    /// Scroll the panel under the pointer by `dy` points over `secs`.
    pub fn scroll(&mut self, dy: f32, secs: f64) {
        let n = (secs * FPS).round().max(1.0) as u64;
        for i in 1..=n {
            let k0 = ease((i - 1) as f64 / n as f64) as f32;
            let k1 = ease(i as f64 / n as f64) as f32;
            self.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -dy * (k1 - k0)),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
            });
            self.tick();
        }
    }

    /// Hold modifier keys for the canvas (e.g. Shift while resizing).
    pub fn hold(&mut self, mods: Modifiers) {
        self.h.ed.handle(InputEvent::Modifiers(mods));
    }

    // ------------------------------------------------------------------ keyboard

    /// Type into the canvas (a text layer or sticky being edited).
    pub fn type_canvas(&mut self, text: &str, cps: f64) {
        let per = FPS / cps;
        let mut due = 0.0;
        for ch in text.chars() {
            self.h.ed.handle(InputEvent::Text(ch.to_string()));
            due += per;
            while due >= 1.0 {
                self.tick();
                due -= 1.0;
            }
        }
        self.tick();
    }

    pub fn key_canvas(&mut self, key: Key, mods: Modifiers) {
        self.h.ed.handle(InputEvent::Modifiers(mods));
        self.h.ed.handle(InputEvent::KeyDown {
            key: key.clone(),
            repeat: false,
        });
        self.h.ed.handle(InputEvent::KeyUp { key });
        self.h
            .ed
            .handle(InputEvent::Modifiers(Modifiers::default()));
        self.tick();
    }

    /// Type into the focused egui text field.
    pub fn type_ui(&mut self, text: &str, cps: f64) {
        let per = FPS / cps;
        let mut due = 0.0;
        for ch in text.chars() {
            self.events.push(egui::Event::Text(ch.to_string()));
            due += per;
            while due >= 1.0 {
                self.tick();
                due -= 1.0;
            }
        }
        self.tick();
    }

    pub fn key_ui(&mut self, key: egui::Key) {
        self.chord_ui(key, egui::Modifiers::NONE);
    }

    pub fn chord_ui(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
            self.tick();
        }
    }

    // ------------------------------------------------------------------ camera, agent

    /// Ease the camera to `to` over `secs`.
    pub fn camera_to(&mut self, to: Camera, secs: f64) {
        let from = self.h.ed.camera;
        let n = (secs * FPS).round().max(1.0) as u64;
        // Interpolate zoom in log space so the move feels even.
        let (z0, z1) = (from.zoom.ln(), to.zoom.ln());
        // Keep the viewport centre on a straight world path.
        let vp = self.h.ed.viewport;
        let c0 = from.pan + vp * (0.5 / from.zoom);
        let c1 = to.pan + vp * (0.5 / to.zoom);
        for i in 1..=n {
            let k = ease(i as f64 / n as f64);
            let zoom = (z0 + (z1 - z0) * k).exp();
            let c = c0 + (c1 - c0) * k;
            self.h.ed.camera = Camera {
                pan: c - vp * (0.5 / zoom),
                zoom,
            };
            self.h.ed.revision += 1;
            self.tick();
        }
    }

    /// The camera that fits world rect `r` (x, y, w, h) into the canvas with `pad` points.
    pub fn fit(&self, r: [f64; 4], pad: f64) -> Camera {
        let vp = self.h.ed.viewport;
        let zoom = ((vp.x - pad * 2.0) / r[2]).min((vp.y - pad * 2.0) / r[3]);
        let c = v2(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        Camera {
            pan: c - vp * (0.5 / zoom),
            zoom,
        }
    }

    /// Call an MCP tool the way an agent would, and return its JSON reply.
    pub fn mcp(&mut self, name: &str, args: Value) -> Value {
        match exec::call(&mut self.h, name, &args) {
            Ok(outs) => match outs.into_iter().next() {
                Some(Out::Text(t)) => serde_json::from_str(&t).unwrap_or(Value::String(t)),
                _ => Value::Null,
            },
            Err(e) => panic!("{name} failed: {e}"),
        }
    }
}

pub fn id_of(v: &Value) -> String {
    v["id"]
        .as_str()
        .or_else(|| v["createdNodeIds"][0].as_str())
        .unwrap_or_else(|| panic!("no id in {v}"))
        .to_string()
}
