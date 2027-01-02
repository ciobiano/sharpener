//! Comments in the window: pins that stay on the canvas (a preview card opens on hover),
//! the thread popover (replies, reactions, attachments, @mentions) and the Comments panel.

use crate::comments::{
    self, Attachment, Author, AuthorKind, Delivery, Draft, Pin, REACTIONS, Status, Thread,
};
use crate::editor::{AppRequest, Editor, Tool};
use crate::geom::V2;
use crate::model::NodeId;
use crate::project::now_ms;
use crate::theme::{self, Icon};
use egui::{
    Align2, Color32, CornerRadius, Id, Order, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use std::collections::HashMap;

/// Pin size. The pin's bottom-left corner is the point it marks.
const PIN: f32 = 28.0;
const POPOVER_W: f32 = 320.0;
const CARD_W: f32 = 260.0;

/// Pins and their preview cards share one shape: round, with the corner on the point left
/// sharp.
fn bubble(r: f32) -> CornerRadius {
    let r = r.round().clamp(0.0, 255.0) as u8;
    CornerRadius {
        nw: r,
        ne: r,
        se: r,
        sw: 3,
    }
}

fn shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(48),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    Open,
    Resolved,
    All,
}

impl Filter {
    fn shows(self, s: Status) -> bool {
        match self {
            Filter::Open => s == Status::Open,
            Filter::Resolved => s == Status::Resolved,
            Filter::All => true,
        }
    }
}

/// Text and files of a message being written.
#[derive(Debug, Default)]
pub struct Composer {
    pub text: String,
    pub files: Vec<Attachment>,
    /// The highlighted @mention suggestion.
    pick: usize,
}

impl Composer {
    fn take(&mut self) -> Draft {
        self.pick = 0;
        Draft {
            text: std::mem::take(&mut self.text),
            attachments: std::mem::take(&mut self.files),
        }
    }
    /// Throw the draft away, with the files already copied into the project.
    fn discard(&mut self, ed: &Editor) {
        if let Some(dir) = &ed.project_dir {
            comments::remove_files(dir, &self.files);
        }
        *self = Composer::default();
    }
}

#[derive(Debug)]
pub struct NewThread {
    pub pin: Pin,
    pub composer: Composer,
}

#[derive(Debug, Default)]
pub struct CommentsUi {
    /// Thread whose popover is open.
    pub open: Option<String>,
    /// Thread being started with the Comment tool.
    pub new: Option<NewThread>,
    /// Reply being written in the open thread.
    pub reply: Composer,
    pub filter: Filter,
    /// Pins are hidden on the canvas (Shift+C). The Comment tool and an open thread still
    /// show them.
    pub hidden: bool,
    /// Display name being edited in the panel.
    pub name_edit: Option<String>,
    /// Focus the name field on the next frame.
    name_focus: bool,
    /// Focus the composer on the next frame.
    focus: bool,
    /// Unsent reply text per thread, kept when its popover closes.
    drafts: HashMap<String, String>,
    /// The pin whose preview card is showing, and where the card was last frame.
    peek: Option<(String, Rect)>,
    /// Pins drawn in the last frame, with the screen point each one marks.
    pub drawn: Vec<(String, Pos2)>,
    /// The conversation is in the workspace sidebar instead of the pin popover.
    docked: bool,
    /// Show the "Connect an MCP agent" setup sheet.
    pub show_connect_mcp: bool,
}

impl CommentsUi {
    /// The Comment tool clicked the canvas: start a thread there.
    pub fn start(&mut self, ed: &mut Editor, node: Option<NodeId>, world: V2) {
        self.close(ed);
        let page = ed.active_page_id().to_string();
        self.new = Some(NewThread {
            pin: Pin::new(&ed.doc, &page, node, world),
            composer: Composer::default(),
        });
        self.focus = true;
    }

    /// Open a thread's popover.
    pub fn show(&mut self, ed: &mut Editor, id: &str) {
        self.docked = false;
        if self.open.as_deref() != Some(id) {
            self.close(ed);
            self.open = Some(id.to_string());
            self.reply.text = self.drafts.remove(id).unwrap_or_default();
            self.focus = true;
            self.peek = None;
        }
    }

    pub fn close(&mut self, ed: &Editor) {
        self.docked = false;
        if let Some(mut n) = self.new.take() {
            n.composer.discard(ed);
        }
        if let Some(id) = self.open.take() {
            let text = std::mem::take(&mut self.reply.text);
            if !text.trim().is_empty() {
                self.drafts.insert(id, text);
            }
        }
        self.reply.discard(ed);
    }

    /// A reply was started in this thread and not sent.
    pub fn has_draft(&self, id: &str) -> bool {
        self.drafts.contains_key(id)
    }
}

/// Avatar colours, picked per author. Each one keeps white initials readable.
const AVATAR_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xe5, 0x48, 0x4d),
    Color32::from_rgb(0xe8, 0x6a, 0x10),
    Color32::from_rgb(0x2b, 0x9a, 0x66),
    Color32::from_rgb(0x0d, 0x94, 0x88),
    Color32::from_rgb(0x25, 0x63, 0xeb),
    Color32::from_rgb(0x6e, 0x56, 0xcf),
    Color32::from_rgb(0xc0, 0x3a, 0x8f),
    Color32::from_rgb(0x02, 0x84, 0xc7),
];

/// A stable colour per author for pins and avatars. Agents use the accent colour.
fn author_color(a: &Author) -> Color32 {
    if a.kind == AuthorKind::Agent {
        return theme::accent();
    }
    let h =
        a.id.bytes()
            .fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b));
    AVATAR_COLORS[h as usize % AVATAR_COLORS.len()]
}

fn author(ed: &Editor, id: &str) -> Author {
    if id == ed.me.id {
        return ed.me.clone();
    }
    ed.comments
        .author(id)
        .cloned()
        .unwrap_or_else(|| Author::person(id, id))
}

/// A person's avatar is round; an agent's is a rounded square, so the two read apart
/// without relying on colour.
fn paint_avatar(p: &egui::Painter, r: Rect, a: &Author, alpha: f32) {
    let fill = author_color(a).gamma_multiply(alpha);
    if a.kind == AuthorKind::Agent {
        p.rect_filled(r, r.width() * 0.28, fill);
    } else {
        p.circle_filled(r.center(), r.width() / 2.0, fill);
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        a.initial(),
        theme::semibold(r.width() * 0.5),
        Color32::WHITE.gamma_multiply(alpha),
    );
}

fn avatar(ui: &mut Ui, a: &Author, size: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_avatar(ui.painter(), r, a, 1.0);
    resp
}

fn size_label(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{:.0} KB", n as f64 / 1024.0),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.0),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Message text with @mentions in the accent colour, wrapped at `width`, cut after
/// `rows` lines (0 = no limit).
fn rich_text(
    text: &str,
    known: &[Author],
    size: f32,
    color: Color32,
    width: f32,
    rows: usize,
) -> egui::text::LayoutJob {
    let plain = egui::TextFormat {
        font_id: egui::FontId::proportional(size),
        color,
        line_height: Some(size * 1.38),
        ..Default::default()
    };
    let mention = egui::TextFormat {
        font_id: theme::semibold(size),
        color: theme::accent(),
        line_height: Some(size * 1.38),
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    let mut at = 0;
    for r in comments::mention_spans(text, known) {
        job.append(&text[at..r.start], 0.0, plain.clone());
        job.append(&text[r.clone()], 0.0, mention.clone());
        at = r.end;
    }
    job.append(&text[at..], 0.0, plain);
    job.wrap.max_width = width;
    if rows > 0 {
        job.wrap.max_rows = rows;
        job.wrap.overflow_character = Some('…');
    }
    job
}

enum Act {
    React(String, String, String),
    DeleteMessage(String, String),
    DeleteThread(String),
    Status(String, Status),
    Reply(String),
    Post,
    Open(std::path::PathBuf),
    Show(String),
    Select(NodeId),
    SendPending,
    Close,
}

/// Add files the user picked to the composer that asked for them.
fn take_picked(ed: &mut Editor, st: &mut CommentsUi) {
    if ed.picked_files.is_empty() {
        return;
    }
    let files = std::mem::take(&mut ed.picked_files);
    let Some(dir) = ed.project_dir.clone() else {
        ed.status = "Attachments need a saved project".into();
        return;
    };
    let target = match &mut st.new {
        Some(n) => &mut n.composer,
        None => &mut st.reply,
    };
    for f in files {
        match comments::attach(&dir, &f) {
            Ok(a) => target.files.push(a),
            Err(e) => ed.status = e,
        }
    }
    st.focus = true;
}

/// How a pin looks.
struct Look {
    author: Author,
    resolved: bool,
    replies: usize,
}

/// Pins, the hover card, the Comment tool's ghost pin and the popover, over the canvas.
pub fn canvas(ctx: &egui::Context, ed: &mut Editor, st: &mut CommentsUi, canvas: Rect) {
    take_picked(ed, st);
    if st
        .open
        .as_deref()
        .is_some_and(|id| ed.comments.thread(id).is_none())
        || st
            .new
            .as_ref()
            .is_some_and(|n| n.pin.page != ed.active_page_id())
    {
        st.close(ed);
    }
    let page = ed.active_page_id().to_string();
    let to_screen = |w: V2, ed: &Editor| {
        let s = ed.camera.world_to_screen(w);
        canvas.min + vec2(s.x as f32, s.y as f32)
    };
    let commenting = ed.tool == Tool::Comment;
    let show_all = !st.hidden || commenting;
    let mut acts = Vec::new();
    st.drawn.clear();
    let pins: Vec<(String, Pos2, Look)> = ed
        .comments
        .threads
        .iter()
        .filter(|t| t.page == page && !t.messages.is_empty())
        // Resolved threads keep their pin (muted), so earlier discussions stay one click
        // away. The panel's filter only narrows the list.
        .filter(|t| show_all || (!st.docked && st.open.as_deref() == Some(&t.id)))
        .map(|t| {
            (
                t.id.clone(),
                to_screen(t.world_point(&ed.doc), ed),
                Look {
                    author: author(ed, t.author()),
                    resolved: t.status == Status::Resolved,
                    replies: t.messages.len() - 1,
                },
            )
        })
        .collect();
    let pointer = ctx.pointer_hover_pos();
    // Hover is worked out from geometry rather than egui's hover state, because the card
    // covers the pin it opened from. Nothing peeks from under a popover or a panel.
    let peek_layer = egui::LayerId::new(Order::Foreground, Id::new("comment-peek"));
    let free = pointer.filter(|p| {
        canvas.contains(*p)
            && ctx.layer_id_at(*p).is_none_or(|l| {
                matches!(l.order, Order::Background | Order::Middle) || l == peek_layer
            })
    });
    let mut peek = st
        .peek
        .take()
        .filter(|(_, r)| free.is_some_and(|p| r.expand(2.0).contains(p)))
        .map(|(id, _)| id);
    for (id, at, look) in &pins {
        if !canvas.expand(PIN).contains(*at) {
            continue;
        }
        st.drawn.push((id.clone(), *at));
        let open = st.open.as_deref() == Some(id.as_str());
        let r = pin(ctx, id, *at, look, open, false);
        if r.clicked() {
            if open {
                acts.push(Act::Close);
            } else {
                acts.push(Act::Show(id.clone()));
            }
        }
        let hit = Rect::from_min_max(*at - vec2(0.0, PIN), *at + vec2(PIN, 0.0));
        if peek.is_none() && !open && free.is_some_and(|p| hit.contains(p)) {
            peek = Some(id.clone());
        }
    }
    if let Some(id) = peek.filter(|id| st.open.as_deref() != Some(id.as_str()))
        && let Some(t) = ed.comments.thread(&id).cloned()
        && let Some((_, at, _)) = pins.iter().find(|(p, _, _)| *p == id)
    {
        let (clicked, rect) = peek_card(ctx, ed, &t, *at, canvas);
        if clicked {
            acts.push(Act::Show(id.clone()));
        } else {
            st.peek = Some((id, rect));
        }
    }
    // Where a click with the Comment tool will put the comment.
    if commenting
        && (st.new.is_none() || st.docked)
        && st.peek.is_none()
        && let Some(p) = pointer
        && canvas.contains(p)
        && ctx
            .layer_id_at(p)
            .is_none_or(|l| l.order == Order::Background)
    {
        let look = Look {
            author: ed.me.clone(),
            resolved: false,
            replies: 0,
        };
        pin(ctx, "ghost", p, &look, false, true);
    }
    if let Some(n) = &st.new
        && !st.docked
    {
        let at = to_screen(n.pin.point, ed);
        let look = Look {
            author: ed.me.clone(),
            resolved: false,
            replies: 0,
        };
        pin(ctx, "new", at, &look, true, false);
        popover(ctx, at, canvas, |ui| new_thread(ui, ed, st, &mut acts));
    } else if !st.docked
        && let Some(id) = st.open.clone()
        && let Some(t) = ed.comments.thread(&id).cloned()
    {
        let at = to_screen(t.world_point(&ed.doc), ed);
        popover(ctx, at, canvas, |ui| thread_view(ui, ed, st, &t, &mut acts));
    }
    send_bar(ctx, ed, st, canvas, &mut acts);
    if st.show_connect_mcp {
        connect_mcp_modal(ctx, ed, st, canvas);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            st.show_connect_mcp = false;
        }
    } else if !st.docked
        && (st.new.is_some() || st.open.is_some())
        && ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        acts.push(Act::Close);
    }
    apply(ed, st, acts);
}

/// One pin. `active` marks the open thread; a `ghost` pin follows the pointer and takes no
/// clicks.
fn pin(
    ctx: &egui::Context,
    key: &str,
    at: Pos2,
    look: &Look,
    active: bool,
    ghost: bool,
) -> egui::Response {
    let pad = 8.0;
    egui::Area::new(Id::new(("comment-pin", key)))
        .fixed_pos(at - vec2(pad, PIN + pad))
        .order(Order::Middle)
        .fade_in(false)
        .interactable(!ghost)
        .show(ctx, |ui| {
            let (outer, resp) =
                ui.allocate_exact_size(vec2(PIN + 2.0 * pad, PIN + 2.0 * pad), Sense::click());
            let grow = ctx.animate_bool_with_time(
                Id::new(("comment-pin-grow", key)),
                resp.hovered() || active,
                0.12,
            );
            let s = PIN + 4.0 * grow;
            // Grow up and to the right, so the marked point stays put.
            let r = Rect::from_min_size(pos2(outer.left() + pad, at.y - s), vec2(s, s));
            let shape = bubble(s / 2.0);
            let alpha = if ghost {
                0.7
            } else if look.resolved && !active {
                0.8
            } else {
                1.0
            };
            let p = ui.painter();
            if !ghost {
                p.add(shadow().as_shape(r, shape));
            }
            if active {
                p.rect_stroke(
                    r.expand(2.0),
                    bubble(s / 2.0 + 2.0),
                    Stroke::new(2.0, theme::accent()),
                    StrokeKind::Outside,
                );
            }
            let fill = if look.resolved {
                Color32::from_gray(150)
            } else {
                author_color(&look.author)
            };
            p.rect(
                r,
                shape,
                fill.gamma_multiply(alpha),
                Stroke::new(2.0, Color32::WHITE.gamma_multiply(alpha)),
                StrokeKind::Inside,
            );
            if look.resolved {
                theme::paint_icon(
                    p,
                    r.shrink(s * 0.27),
                    Icon::Check,
                    Color32::WHITE.gamma_multiply(alpha),
                );
            } else {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    look.author.initial(),
                    theme::semibold(s * 0.42),
                    Color32::WHITE.gamma_multiply(alpha),
                );
            }
            if look.replies > 0 {
                let c = r.right_top() + vec2(-1.0, 1.0);
                let n = if look.replies > 9 {
                    "9+".to_string()
                } else {
                    look.replies.to_string()
                };
                let w = if n.len() > 1 { 9.0 } else { 7.5 };
                let badge = Rect::from_center_size(c, vec2(w * 2.0, 15.0));
                p.rect(
                    badge,
                    7.5,
                    Color32::from_gray(28),
                    Stroke::new(1.5, Color32::WHITE),
                    StrokeKind::Outside,
                );
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    n,
                    theme::semibold(9.5),
                    Color32::WHITE,
                );
            }
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        })
        .inner
}

/// The preview a pin opens into on hover: who, when, the first lines and the reply count.
/// Returns whether it was clicked, and where it is.
fn peek_card(ctx: &egui::Context, ed: &Editor, t: &Thread, at: Pos2, canvas: Rect) -> (bool, Rect) {
    let a = author(ed, t.author());
    let known = ed.comments.mentionable(&ed.me);
    let now = now_ms();
    let r = egui::Area::new(Id::new("comment-peek"))
        .order(Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(at)
        .constrain_to(canvas.shrink(8.0))
        .sense(Sense::click())
        .show(ctx, |ui| {
            let p = theme::pal(ui);
            egui::Frame::NONE
                .fill(p.popover)
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(shadow())
                .corner_radius(bubble(f32::from(theme::PANEL_RADIUS)))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(CARD_W - 24.0);
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                    ui.horizontal(|ui| {
                        avatar(ui, &a, 20.0);
                        ui.label(RichText::new(&a.name).font(theme::semibold(theme::BODY)));
                        ui.label(
                            RichText::new(comments::ago(t.created, now))
                                .color(p.tertiary)
                                .size(theme::SECONDARY),
                        );
                        if t.status == Status::Resolved {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| tag(ui, "Resolved", p.secondary),
                            );
                        }
                    });
                    let first = &t.messages[0];
                    if !first.text.is_empty() {
                        ui.label(rich_text(
                            &first.text,
                            &known,
                            theme::BODY,
                            p.text,
                            CARD_W - 24.0,
                            3,
                        ));
                    }
                    let mut meta = Vec::new();
                    let replies = t.messages.len() - 1;
                    if replies > 0 {
                        meta.push(plural(replies, "reply", "replies"));
                    }
                    let files: usize = t.messages.iter().map(|m| m.attachments.len()).sum();
                    if files > 0 {
                        meta.push(plural(files, "file", "files"));
                    }
                    if let Some(n) = t.node_id().and_then(|id| ed.doc.get(id)) {
                        meta.push(format!("on {}", n.name));
                    }
                    if !meta.is_empty() {
                        ui.label(
                            RichText::new(meta.join("  ·  "))
                                .color(p.secondary)
                                .size(theme::SECONDARY),
                        );
                    }
                });
        });
    let resp = r.response.on_hover_cursor(egui::CursorIcon::PointingHand);
    (resp.clicked(), resp.rect)
}

/// A small rounded label, like "Agent" or "Resolved".
fn tag(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(color.gamma_multiply(0.14))
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::medium(10.0)).color(color));
        });
}

fn popover(ctx: &egui::Context, at: Pos2, canvas: Rect, body: impl FnOnce(&mut Ui)) {
    // Right of the pin, or left of it when the canvas has no room there, so it never covers
    // the pin it belongs to.
    let width = POPOVER_W + 16.0;
    let right = at.x + PIN + 14.0;
    let x = if right + width <= canvas.right() - 8.0 {
        right
    } else {
        at.x - width - 10.0
    };
    egui::Area::new("comment-popover".into())
        .fixed_pos(pos2(x, at.y - PIN - 4.0))
        .order(Order::Foreground)
        .constrain_to(canvas.shrink(8.0))
        .show(ctx, |ui| {
            let p = theme::pal(ui);
            egui::Frame::NONE
                .fill(p.popover)
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(40),
                })
                .corner_radius(theme::PANEL_RADIUS)
                .show(ui, |ui| {
                    ui.set_width(POPOVER_W);
                    ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                    body(ui)
                });
        });
}

/// A padded block of the popover.
fn section<R>(ui: &mut Ui, x: i8, y: i8, body: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(x, y))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        })
        .inner
}

fn rule(ui: &mut Ui) {
    let p = theme::pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, p.separator));
}

/// The layer a comment is pinned to; clicking selects it.
fn node_chip(ui: &mut Ui, ed: &Editor, node: Option<NodeId>, acts: &mut Vec<Act>) {
    let p = theme::pal(ui);
    let Some((id, name)) = node.and_then(|id| Some((id, ed.doc.get(id)?.name.clone()))) else {
        ui.label(
            RichText::new(ed.pages[ed.active_page].name.as_str())
                .color(p.secondary)
                .size(theme::SECONDARY),
        );
        return;
    };
    let r = ui.add(
        egui::Button::new(
            RichText::new(format!("◇ {name}"))
                .color(p.secondary)
                .size(theme::SECONDARY),
        )
        .fill(p.control)
        .stroke(Stroke::NONE)
        .corner_radius(theme::CONTROL_RADIUS)
        .min_size(vec2(0.0, 20.0)),
    );
    if r.on_hover_text("Select this layer").clicked() {
        acts.push(Act::Select(id));
    }
}

fn new_thread(ui: &mut Ui, ed: &mut Editor, st: &mut CommentsUi, acts: &mut Vec<Act>) {
    let node = st.new.as_ref().and_then(|n| n.pin.node);
    section(ui, 12, 10, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("New comment").font(theme::semibold(theme::BODY)));
            node_chip(ui, ed, node, acts);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, Icon::Close, 22.0, false)
                    .on_hover_text("Discard (Esc)")
                    .clicked()
                {
                    acts.push(Act::Close);
                }
            });
        });
    });
    let focus = std::mem::take(&mut st.focus);
    let autocomplete_known = ed.comments.autocomplete_mentionable(&ed.me);
    let can_attach = ed.project_dir.is_some();
    let me = ed.me.clone();
    let Some(n) = st.new.as_mut() else { return };
    section(ui, 12, 0, |ui| {
        let sent = composer(
            ui,
            ed,
            &mut n.composer,
            ComposerOpts {
                id: Id::new("comment-composer-new"),
                me: &me,
                known: &autocomplete_known,
                hint: "Add a comment. Type @ to mention someone",
                focus,
                can_attach,
                docked: false,
            },
        );
        if sent {
            acts.push(Act::Post);
        }
        ui.add_space(10.0);
    });
}

fn thread_view(ui: &mut Ui, ed: &mut Editor, st: &mut CommentsUi, t: &Thread, acts: &mut Vec<Act>) {
    let p = theme::pal(ui);
    let resolved = t.status == Status::Resolved;
    section(ui, 12, 10, |ui| {
        ui.horizontal(|ui| {
            node_chip(ui, ed, t.node_id(), acts);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if theme::icon_button(ui, Icon::Close, 22.0, false)
                    .on_hover_text("Close (Esc)")
                    .clicked()
                {
                    acts.push(Act::Close);
                }
                let more = theme::icon_button(ui, Icon::More, 22.0, false).on_hover_text("More");
                egui::Popup::menu(&more).show(|ui| {
                    if ui.button("Delete thread").clicked() {
                        acts.push(Act::DeleteThread(t.id.clone()));
                    }
                });
                ui.add_space(4.0);
                let (label, next, tip) = if resolved {
                    ("Reopen", Status::Open, "Move back to open comments")
                } else {
                    ("✓ Resolve", Status::Resolved, "Mark as done")
                };
                let b = egui::Button::new(
                    RichText::new(label)
                        .font(theme::medium(theme::SECONDARY))
                        .color(if resolved { p.text } else { Color32::WHITE }),
                )
                .fill(if resolved { p.control } else { theme::accent() })
                .stroke(Stroke::NONE)
                .corner_radius(theme::CONTROL_RADIUS)
                .min_size(vec2(0.0, 22.0));
                if ui.add(b).on_hover_text(tip).clicked() {
                    acts.push(Act::Status(t.id.clone(), next));
                }
            });
        });
        if resolved {
            ui.add_space(6.0);
            let by = t
                .resolved_by
                .as_deref()
                .map(|by| format!("Resolved by {}", author(ed, by).name))
                .unwrap_or_else(|| "Resolved".into());
            egui::Frame::NONE
                .fill(p.control)
                .corner_radius(theme::CONTROL_RADIUS)
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        theme::paint_icon(ui.painter(), r, Icon::Check, p.secondary);
                        ui.label(RichText::new(by).color(p.secondary).size(theme::SECONDARY));
                    });
                });
        }
    });
    rule(ui);
    let known = ed.comments.mentionable(&ed.me);
    let now = now_ms();
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .auto_shrink([false, true])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            section(ui, 12, 10, |ui| {
                for i in 0..t.messages.len() {
                    if i > 0 {
                        ui.add_space(12.0);
                    }
                    message(ui, ed, t, i, &known, now, acts);
                }
            });
        });
    rule(ui);
    let autocomplete_known = ed.comments.autocomplete_mentionable(&ed.me);
    let focus = std::mem::take(&mut st.focus);
    let can_attach = ed.project_dir.is_some();
    let me = ed.me.clone();
    section(ui, 12, 10, |ui| {
        let sent = composer(
            ui,
            ed,
            &mut st.reply,
            ComposerOpts {
                id: Id::new(("comment-composer", &t.id)),
                me: &me,
                known: &autocomplete_known,
                hint: if resolved {
                    "Reply to pick this up again"
                } else {
                    "Reply"
                },
                focus,
                can_attach,
                docked: false,
            },
        );
        if sent {
            acts.push(Act::Reply(t.id.clone()));
        }
    });
}

/// One message: avatar, name, time, text, files and reactions. Reacting and (for your own
/// messages) deleting sit at the end of the name row.
fn message(
    ui: &mut Ui,
    ed: &Editor,
    t: &Thread,
    i: usize,
    known: &[Author],
    now: u64,
    acts: &mut Vec<Act>,
) {
    let p = theme::pal(ui);
    let m = &t.messages[i];
    let a = author(ed, &m.author);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        avatar(ui, &a, 24.0);
        ui.vertical(|ui| {
            let width = ui.available_width();
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(RichText::new(&a.name).font(theme::semibold(theme::BODY)));
                if a.kind == AuthorKind::Agent {
                    tag(ui, "Agent", theme::accent());
                }
                let edited = if m.edited.is_some() { " · edited" } else { "" };
                ui.label(
                    RichText::new(format!("{}{edited}", comments::ago(m.created, now)))
                        .color(p.tertiary)
                        .size(theme::SECONDARY),
                )
                .on_hover_text(comments::iso(m.created));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if m.author == ed.me.id {
                        let more = small_icon(ui, Icon::More, "More");
                        egui::Popup::menu(&more).show(|ui| {
                            let label = if i == 0 {
                                "Delete thread"
                            } else {
                                "Delete reply"
                            };
                            if ui.button(label).clicked() {
                                acts.push(Act::DeleteMessage(t.id.clone(), m.id.clone()));
                            }
                        });
                    }
                    reaction_picker(ui, t, &m.id, acts);
                });
            });
            if !m.text.is_empty() {
                ui.label(rich_text(&m.text, known, theme::BODY, p.text, width, 0));
            }
            for f in &m.attachments {
                if attachment_chip(ui, f, None).clicked()
                    && let Some(path) = ed
                        .project_dir
                        .as_deref()
                        .and_then(|dir| comments::attachment_path(dir, &f.file))
                {
                    acts.push(Act::Open(path));
                }
            }
            if !m.reactions.is_empty() {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (emoji, who) in &m.reactions {
                        let mine = who.contains(&ed.me.id);
                        let names: Vec<String> = who.iter().map(|w| author(ed, w).name).collect();
                        let fill = if mine {
                            theme::accent().gamma_multiply(0.16)
                        } else {
                            p.control
                        };
                        let stroke = if mine {
                            Stroke::new(1.0, theme::accent())
                        } else {
                            Stroke::NONE
                        };
                        let r = ui.add(
                            egui::Button::new(
                                RichText::new(format!("{emoji} {}", who.len()))
                                    .size(13.0)
                                    .color(p.text),
                            )
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(theme::CONTROL_RADIUS)
                            .min_size(vec2(0.0, 22.0)),
                        );
                        if r.on_hover_text(names.join(", ")).clicked() {
                            acts.push(Act::React(t.id.clone(), m.id.clone(), emoji.clone()));
                        }
                    }
                });
            }
        });
    });
}

/// A quiet 20 px icon button.
fn small_icon(ui: &mut Ui, icon: Icon, tip: &str) -> egui::Response {
    let p = theme::pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::CONTROL_RADIUS, p.hover);
    }
    let color = if resp.hovered() { p.text } else { p.icon_muted };
    theme::paint_icon(ui.painter(), r.shrink(4.0), icon, color);
    resp.on_hover_text(tip)
}

fn reaction_picker(ui: &mut Ui, t: &Thread, message: &str, acts: &mut Vec<Act>) {
    let p = theme::pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::CONTROL_RADIUS, p.hover);
    }
    let color = if resp.hovered() { p.text } else { p.tertiary };
    paint_smiley(ui.painter(), r.shrink(4.0), color);
    let resp = resp.on_hover_text("Add reaction");
    egui::Popup::menu(&resp).show(|ui| {
        ui.horizontal(|ui| {
            for e in REACTIONS {
                if ui
                    .add(egui::Button::new(RichText::new(e).size(18.0)).frame(false))
                    .clicked()
                {
                    acts.push(Act::React(t.id.clone(), message.to_string(), e.to_string()));
                    ui.close();
                }
            }
        });
    });
}

fn paint_smiley(p: &egui::Painter, r: Rect, color: Color32) {
    let c = r.center();
    let rad = r.width() / 2.0;
    let s = Stroke::new(1.3, color);
    p.circle_stroke(c, rad, s);
    p.circle_filled(c + vec2(-rad * 0.35, -rad * 0.25), 1.0, color);
    p.circle_filled(c + vec2(rad * 0.35, -rad * 0.25), 1.0, color);
    let mouth: Vec<Pos2> = (0..=8)
        .map(|i| {
            let a = std::f32::consts::PI * (0.2 + 0.6 * i as f32 / 8.0);
            c + vec2(a.cos() * rad * 0.5, a.sin() * rad * 0.5)
        })
        .collect();
    p.add(egui::Shape::line(mouth, s));
}

/// A file: paperclip, name and size. With `remove`, an x button that sets it.
fn attachment_chip(ui: &mut Ui, f: &Attachment, remove: Option<&mut bool>) -> egui::Response {
    let p = theme::pal(ui);
    let r = egui::Frame::NONE
        .fill(p.control)
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                theme::paint_icon(ui.painter(), r, Icon::Attach, p.icon_muted);
                ui.add(
                    egui::Label::new(RichText::new(&f.name).size(theme::SECONDARY))
                        .truncate()
                        .selectable(false),
                );
                ui.label(
                    RichText::new(size_label(f.size))
                        .color(p.tertiary)
                        .size(theme::SECONDARY),
                );
                if let Some(remove) = remove
                    && small_icon(ui, Icon::Close, "Remove").clicked()
                {
                    *remove = true;
                }
            });
        })
        .response
        .interact(Sense::click());
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

struct ComposerOpts<'a> {
    id: Id,
    me: &'a Author,
    known: &'a [Author],
    hint: &'a str,
    focus: bool,
    can_attach: bool,
    docked: bool,
}

/// Names that complete the @word being typed at the end of the text, and where that @ is.
fn suggestions<'a>(text: &str, known: &'a [Author]) -> Option<(usize, Vec<&'a Author>)> {
    let at = text.rfind('@')?;
    let tail = &text[at + 1..];
    let starts_word = text[..at]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    if !starts_word || tail.len() > 24 || tail.contains('\n') {
        return None;
    }
    let q = tail.to_lowercase();
    let hits: Vec<&Author> = known
        .iter()
        .filter(|a| {
            let n = a.name.to_lowercase();
            n.starts_with(&q) && n != q
        })
        .take(6)
        .collect();
    (!hits.is_empty()).then_some((at, hits))
}

/// Put the caret at the end of the text and keep the box focused.
fn caret_to_end(ctx: &egui::Context, id: Id, text: &str) {
    let mut s = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let end = egui::text::CCursor::new(text.chars().count());
    s.cursor
        .set_char_range(Some(egui::text::CCursorRange::one(end)));
    egui::TextEdit::store_state(ctx, id, s);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Replace the @word at `at` with the full name, then carry on typing after it.
fn complete(ctx: &egui::Context, id: Id, c: &mut Composer, at: usize, a: &Author) {
    c.text.truncate(at);
    c.text.push('@');
    c.text.push_str(&a.name);
    c.text.push(' ');
    c.pick = 0;
    caret_to_end(ctx, id, &c.text);
}

/// The message box: text, @mention suggestions (arrow keys, then Return or Tab, pick one),
/// attached files, and a row with attach, mention and send. Returns true when the message
/// should be sent (send button, or Return; Shift+Return adds a line).
fn composer(ui: &mut Ui, ed: &mut Editor, c: &mut Composer, o: ComposerOpts) -> bool {
    let p = theme::pal(ui);
    let ctx = ui.ctx().clone();
    let had_focus = ctx.memory(|m| m.has_focus(o.id));
    // Keys for the suggestion list, taken before the text box sees them.
    if had_focus && let Some((at, hits)) = suggestions(&c.text, o.known) {
        c.pick = c.pick.min(hits.len() - 1);
        let (down, up, pick) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
            )
        });
        if down {
            c.pick = (c.pick + 1) % hits.len();
        }
        if up {
            c.pick = (c.pick + hits.len() - 1) % hits.len();
        }
        if pick {
            let a = hits[c.pick].clone();
            complete(&ctx, o.id, c, at, &a);
        }
    }
    let border = if had_focus {
        theme::accent()
    } else {
        p.control_border
    };
    let mut sent = false;
    let mut remove = None;
    let frame_rect = egui::Frame::NONE
        .fill(p.field)
        .stroke(Stroke::new(if had_focus { 1.5 } else { 1.0 }, border))
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(egui::Margin {
            left: 10,
            right: 6,
            top: 8,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if !o.docked {
                    avatar(ui, o.me, 22.0);
                }
                let edit = egui::TextEdit::multiline(&mut c.text)
                    .id(o.id)
                    .hint_text(o.hint)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(0, 3))
                    .desired_rows(if o.docked { 3 } else { 1 })
                    .desired_width(f32::INFINITY)
                    .font(egui::FontId::proportional(theme::BODY))
                    .return_key(egui::KeyboardShortcut::new(
                        egui::Modifiers::SHIFT,
                        egui::Key::Enter,
                    ));
                let r = ui.add(edit);
                if o.focus {
                    r.request_focus();
                }
                sent = r.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift)
                    && !Draft::text(&c.text).is_empty();
            });
            for (i, f) in c.files.iter().enumerate() {
                let mut gone = false;
                attachment_chip(ui, f, Some(&mut gone));
                if gone {
                    remove = Some(i);
                }
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let attach = ui
                    .add_enabled_ui(o.can_attach, |ui| {
                        theme::icon_button(ui, Icon::Attach, 24.0, false)
                    })
                    .inner;
                let attach = if o.can_attach {
                    attach.on_hover_text("Attach files")
                } else {
                    attach.on_disabled_hover_text("Attachments need a saved project")
                };
                if attach.clicked() {
                    ed.requests.push(AppRequest::PickAttachments);
                }
                let mention = ui
                    .add(
                        egui::Button::new(
                            RichText::new("@").font(theme::medium(14.0)).color(p.text),
                        )
                        .frame(false)
                        .min_size(vec2(24.0, 24.0)),
                    )
                    .on_hover_text("Mention someone");
                if mention.clicked() {
                    if !(c.text.is_empty() || c.text.ends_with(char::is_whitespace)) {
                        c.text.push(' ');
                    }
                    c.text.push('@');
                    caret_to_end(&ctx, o.id, &c.text);
                }
                if had_focus {
                    ui.add_space(4.0);
                    ui.label(RichText::new("⇧↩ new line").color(p.tertiary).size(10.0));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ready = !(c.text.trim().is_empty() && c.files.is_empty());
                    if send_button(ui, ready, o.docked).clicked() && ready {
                        sent = true;
                    }
                });
            });
        })
        .response
        .rect;
    if let Some((at, hits)) = suggestions(&c.text, o.known).filter(|_| had_focus || o.focus) {
        c.pick = c.pick.min(hits.len() - 1);
        let mut chosen = None;
        let mut draw_list = |ui: &mut Ui| {
            egui::Frame::NONE
                .fill(p.popover)
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(shadow())
                .corner_radius(theme::CARD_RADIUS)
                .inner_margin(4.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, a) in hits.iter().enumerate() {
                        let (r, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                        if resp.hovered() {
                            c.pick = i;
                        }
                        if i == c.pick {
                            ui.painter().rect_filled(
                                r,
                                theme::CONTROL_RADIUS,
                                theme::accent().gamma_multiply(0.14),
                            );
                        }
                        let av = Rect::from_center_size(
                            pos2(r.left() + 16.0, r.center().y),
                            vec2(18.0, 18.0),
                        );
                        paint_avatar(ui.painter(), av, a, 1.0);
                        ui.painter().text(
                            pos2(r.left() + 32.0, r.center().y),
                            Align2::LEFT_CENTER,
                            &a.name,
                            theme::medium(theme::BODY),
                            p.text,
                        );
                        let note = if a.id == comments::ANY_AGENT {
                            if ed.comments.has_any_connected_agent() {
                                "any connected agent"
                            } else {
                                "any agent"
                            }
                        } else if let Some(conn) = ed.comments.connection_of(&a.id) {
                            match conn {
                                comments::AgentConnection::Push => "live push",
                                comments::AgentConnection::Mcp => "MCP connected",
                            }
                        } else if a.kind == AuthorKind::Agent {
                            "agent"
                        } else {
                            ""
                        };
                        ui.painter().text(
                            pos2(r.right() - 8.0, r.center().y),
                            Align2::RIGHT_CENTER,
                            note,
                            egui::FontId::proportional(theme::SECONDARY),
                            p.tertiary,
                        );
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            chosen = Some((*a).clone());
                        }
                    }
                });
        };
        if o.docked {
            egui::Area::new(o.id.with("mentions"))
                .order(Order::Foreground)
                .fade_in(false)
                .pivot(Align2::LEFT_BOTTOM)
                .fixed_pos(pos2(frame_rect.left(), frame_rect.top() - 4.0))
                .show(&ctx, |ui| {
                    ui.set_width(frame_rect.width());
                    draw_list(ui);
                });
        } else {
            ui.add_space(4.0);
            draw_list(ui);
        }
        if let Some(a) = chosen {
            complete(&ctx, o.id, c, at, &a);
        }
    }
    if let Some(i) = remove {
        let f = c.files.remove(i);
        if let Some(dir) = &ed.project_dir {
            comments::remove_files(dir, &[f]);
        }
    }
    sent
}

/// A round send button with an up arrow; grey until there is something to send.
fn send_button(ui: &mut Ui, ready: bool, docked: bool) -> egui::Response {
    let p = theme::pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ready, "Send"));
    if docked {
        let fill = if ready { p.primary } else { p.control };
        ui.painter().rect_filled(r, theme::CONTROL_RADIUS, fill);
        theme::paint_icon(
            ui.painter(),
            r.shrink(4.0),
            Icon::Send,
            if ready { p.primary_text } else { p.tertiary },
        );
        return resp.on_hover_text("Send (Return)");
    }
    let fill = if !ready {
        p.control
    } else if resp.hovered() {
        theme::blend(p.primary, Color32::from_black_alpha(30))
    } else {
        p.primary
    };
    let ink = if ready { p.primary_text } else { p.tertiary };
    let c = r.center();
    ui.painter().circle_filled(c, 13.0, fill);
    let s = Stroke::new(1.8, ink);
    ui.painter()
        .line_segment([c + vec2(0.0, 5.5), c + vec2(0.0, -5.0)], s);
    ui.painter()
        .line_segment([c + vec2(-4.5, -0.5), c + vec2(0.0, -5.0)], s);
    ui.painter()
        .line_segment([c + vec2(4.5, -0.5), c + vec2(0.0, -5.0)], s);
    let resp = if ready {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    resp.on_hover_text("Send (Return)")
}

fn capitalize(slug: &str) -> String {
    slug.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Agent ids as names people read: "Claude Code", "any agent".
fn agent_names(ed: &Editor, ids: &[String]) -> String {
    let names: Vec<String> = ids
        .iter()
        .map(|id| {
            if id == comments::ANY_AGENT {
                "any agent"
            } else {
                ed.comments.name(id)
            }
        })
        .map(|n| match n.strip_prefix("agent:") {
            // An agent the project has no record of: show its slug as words.
            Some(slug) => capitalize(slug),
            None => n.to_string(),
        })
        .collect();
    match names.as_slice() {
        [] => "agents".into(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The agents the waiting comments are for.
fn pending_recipients(ed: &Editor, pending: &[(String, String)]) -> Vec<String> {
    let mut who: Vec<String> = Vec::new();
    for (t, m) in pending {
        if let Some(th) = ed.comments.thread(t)
            && let Some(i) = th.messages.iter().position(|x| x.id == *m)
        {
            for r in ed.comments.recipients(t, i) {
                if !who.contains(&r) {
                    who.push(r);
                }
            }
        }
    }
    who
}

/// The person just posted the last message in `thread_id`. If it is for agents, hand it
/// over now ([`Delivery::Auto`]) or keep it until they press Send ([`Delivery::Hold`]).
fn route(ed: &mut Editor, thread_id: &str) {
    let Some(t) = ed.comments.thread(thread_id) else {
        return;
    };
    let Some(i) = t.messages.len().checked_sub(1) else {
        return;
    };
    let recipients = ed.comments.recipients(thread_id, i);
    if recipients.is_empty() {
        return;
    }
    let message_id = t.messages[i].id.clone();
    match ed.delivery {
        Delivery::Auto => ed.requests.push(AppRequest::CommentMention {
            recipients,
            thread_id: thread_id.to_owned(),
            message_id,
            also: Vec::new(),
        }),
        Delivery::Hold => {
            ed.comments.set_pending(thread_id, &message_id, true);
            let who = agent_names(ed, &recipients);
            ed.status = if recipients_connected(ed, &recipients) {
                format!("Kept for {who} until you press Send")
            } else if recipients_mcp_connected(ed, &recipients) {
                format!("Saved for {who}; ready for your agent to read via MCP")
            } else {
                format!("Saved for {who}; copy prompt or connect an MCP agent")
            };
        }
    }
}

fn recipients_connected(ed: &Editor, recipients: &[String]) -> bool {
    !recipients.is_empty()
        && !ed.comments.connected_agents.is_empty()
        && recipients.iter().all(|id| {
            id == comments::ANY_AGENT
                || ed
                    .comments
                    .connected_agents
                    .iter()
                    .any(|agent| &agent.id == id)
        })
}

fn recipients_mcp_connected(ed: &Editor, recipients: &[String]) -> bool {
    !recipients.is_empty()
        && !ed.comments.mcp_agents.is_empty()
        && recipients
            .iter()
            .all(|id| ed.comments.connection_of(id).is_some())
}

const GREEN_DOT: Color32 = Color32::from_rgb(72, 177, 96);

/// Build a ready-to-paste prompt describing the pending comments (or open comments when empty).
pub fn format_agent_prompt(ed: &Editor, pending: &[(String, String)]) -> String {
    if pending.is_empty() {
        return "Check open Sharpener comments with list_comment_threads, apply each requested change, and reply with reply_to_comment_thread (resolve: true).".into();
    }
    let mut s = if pending.len() == 1 {
        "Read and apply this Sharpener comment, then reply with reply_to_comment_thread (resolve: true). Call get_comment_thread for attachments or older replies.".to_string()
    } else {
        format!(
            "Read and apply these {} Sharpener comments, then reply in each thread with reply_to_comment_thread (resolve: true). Call get_comment_thread for attachments or older replies.",
            pending.len()
        )
    };
    for (i, (thread_id, message_id)) in pending.iter().enumerate() {
        if let Some(b) = crate::mcp::comments::brief(ed, thread_id, message_id) {
            let place = match (&b.node_name, &b.node_id) {
                (Some(name), Some(id)) => format!("on \"{name}\" (nodeId {id}) in {}", b.page),
                (None, Some(id)) => format!("on a deleted layer ({id}) in {}", b.page),
                _ => format!("on the canvas in {}", b.page),
            };
            s.push_str(&format!(
                "\n\n{}. {place}; commentThreadId {}",
                i + 1,
                b.thread_id
            ));
            s.push_str(&format!("\n   {}: {}", b.author, b.text));
            if !b.attachments.is_empty() {
                s.push_str(&format!("\n   Attached: {}", b.attachments.join(", ")));
            }
        } else {
            s.push_str(&format!(
                "\n\n{}. commentThreadId {thread_id}, messageId {message_id}",
                i + 1
            ));
        }
    }
    s
}

fn copy_prompt(ctx: &egui::Context, ed: &mut Editor, pending: &[(String, String)]) {
    ctx.copy_text(format_agent_prompt(ed, pending));
    ed.status = "Copied prompt for agent".into();
}

/// What [`send_pending`] did.
#[derive(Debug, Default, PartialEq)]
struct Sent {
    /// Comments that went out.
    sent: usize,
    /// Held comments with nobody to go to, no longer waiting.
    dropped: usize,
    /// Agents named by comments that stay waiting because none is listening as them.
    missing: Vec<String>,
}

/// Send the waiting comments: one message per connected listener, listing all of the
/// comments for it. A comment goes out only when every agent it is for is listening
/// (the bus starts new listeners at the latest event, so a comment sent to a name
/// nobody listens as would be lost); the rest stay waiting.
fn send_pending(ed: &mut Editor) -> Result<Sent, String> {
    let pending = ed.comments.pending();
    let mut done = Sent::default();
    if pending.is_empty() {
        return Ok(done);
    }
    // (thread, message, who it is for)
    let mut items: Vec<(String, String, Vec<String>)> = Vec::new();
    for (t, m) in &pending {
        let Some(i) = ed
            .comments
            .thread(t)
            .and_then(|th| th.messages.iter().position(|x| x.id == *m))
        else {
            continue;
        };
        let r = ed.comments.recipients(t, i);
        if r.is_empty() {
            ed.comments.set_pending(t, m, false);
            done.dropped += 1;
        } else {
            items.push((t.clone(), m.clone(), r));
        }
    }
    if items.is_empty() {
        return Ok(done);
    }
    if ed.comments.connected_agents.is_empty() {
        return Err(
            "No agent is listening, so the comments are still waiting. Start your \
                    agent with the Sharpener channel, or ask it to check the Sharpener comments."
                .into(),
        );
    }
    let listening = |id: &str| {
        id == comments::ANY_AGENT || ed.comments.connected_agents.iter().any(|a| a.id == id)
    };
    let mut go: Vec<(String, String, Vec<String>)> = Vec::new();
    for item in items {
        let absent: Vec<String> = item.2.iter().filter(|r| !listening(r)).cloned().collect();
        if absent.is_empty() {
            go.push(item);
        } else {
            for r in absent {
                let name = agent_names(ed, std::slice::from_ref(&r));
                if !done.missing.contains(&name) {
                    done.missing.push(name);
                }
            }
        }
    }
    // One message per listener, so an @agent comment and an @Claude Code comment reach
    // Claude Code together.
    let listeners: Vec<String> = ed
        .comments
        .connected_agents
        .iter()
        .map(|a| a.id.clone())
        .collect();
    let mut reached: Vec<(String, String)> = Vec::new();
    for l in listeners {
        let mut mine: Vec<(String, String)> = go
            .iter()
            .filter(|(.., r)| r.iter().any(|x| *x == l || x == comments::ANY_AGENT))
            .map(|(t, m, _)| (t.clone(), m.clone()))
            .collect();
        if mine.is_empty() {
            continue;
        }
        reached.extend(mine.iter().cloned());
        let (thread_id, message_id) = mine.remove(0);
        ed.requests.push(AppRequest::CommentMention {
            recipients: vec![l],
            thread_id,
            message_id,
            also: mine,
        });
    }
    reached.sort();
    reached.dedup();
    for (t, m) in &reached {
        ed.comments.set_pending(t, m, false);
    }
    done.sent = reached.len();
    Ok(done)
}

/// Floating bar over the top of the canvas while comments are waiting for agents.
fn send_bar(
    ctx: &egui::Context,
    ed: &mut Editor,
    st: &mut CommentsUi,
    canvas: Rect,
    acts: &mut Vec<Act>,
) {
    let pending = ed.comments.pending();
    let n = pending.len();
    if n == 0 {
        return;
    }
    let recipients = pending_recipients(ed, &pending);
    let who = agent_names(ed, &recipients);
    let has_push = !ed.comments.connected_agents.is_empty();
    let has_mcp = !ed.comments.mcp_agents.is_empty();
    let push_all = recipients_connected(ed, &recipients);
    let all_reachable = push_all || recipients_mcp_connected(ed, &recipients);
    egui::Area::new(Id::new("comment-send-bar"))
        .order(Order::Foreground)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(pos2(canvas.center().x, canvas.top() + 12.0))
        .show(ctx, |ui| {
            let p = theme::pal(ui);
            egui::Frame::NONE
                .fill(p.popover)
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(shadow())
                .corner_radius(theme::PANEL_RADIUS)
                .inner_margin(egui::Margin {
                    left: 14,
                    right: 6,
                    top: 6,
                    bottom: 6,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let dot_color = if has_push {
                            theme::accent()
                        } else if has_mcp {
                            GREEN_DOT
                        } else {
                            p.tertiary
                        };
                        let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, dot_color);
                        if has_push {
                            ui.label(
                                RichText::new(format!(
                                    "{} waiting for {who}",
                                    plural(n, "comment", "comments")
                                ))
                                .font(theme::medium(theme::BODY)),
                            );
                            if !push_all && !recipients.is_empty() {
                                ui.label(
                                    RichText::new(if all_reachable {
                                        "Some recipients pull-only"
                                    } else {
                                        "Some recipients offline"
                                    })
                                    .color(p.secondary),
                                );
                            }
                            let copy = egui::Button::new(
                                RichText::new("Copy prompt")
                                    .font(theme::medium(theme::BODY))
                                    .color(p.text),
                            )
                            .fill(p.control)
                            .stroke(Stroke::new(1.0, p.control_border))
                            .corner_radius(theme::CONTROL_RADIUS)
                            .min_size(vec2(0.0, 26.0));
                            if ui.add(copy).clicked() {
                                copy_prompt(ctx, ed, &pending);
                            }
                            let send = egui::Button::new(
                                RichText::new("Send")
                                    .font(theme::semibold(theme::BODY))
                                    .color(Color32::WHITE),
                            )
                            .fill(theme::accent())
                            .stroke(Stroke::NONE)
                            .corner_radius(theme::CONTROL_RADIUS)
                            .min_size(vec2(64.0, 26.0));
                            if ui
                                .add(send)
                                .on_hover_text("Offline recipients stay queued")
                                .clicked()
                            {
                                acts.push(Act::SendPending);
                            }
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{} saved for {who}",
                                    plural(n, "comment", "comments")
                                ))
                                .font(theme::medium(theme::BODY)),
                            );
                            ui.label(
                                RichText::new(if has_mcp {
                                    "Ready via MCP"
                                } else {
                                    "No agent connected"
                                })
                                .color(p.secondary),
                            );
                            let connect = egui::Button::new(
                                RichText::new(if has_mcp { "Connect" } else { "Connect MCP" })
                                    .font(theme::medium(theme::BODY))
                                    .color(p.text),
                            )
                            .fill(p.control)
                            .stroke(Stroke::new(1.0, p.control_border))
                            .corner_radius(theme::CONTROL_RADIUS)
                            .min_size(vec2(0.0, 26.0));
                            if ui.add(connect).clicked() {
                                st.show_connect_mcp = true;
                            }
                            let copy = egui::Button::new(
                                RichText::new("Copy prompt")
                                    .font(theme::semibold(theme::BODY))
                                    .color(Color32::WHITE),
                            )
                            .fill(theme::accent())
                            .stroke(Stroke::NONE)
                            .corner_radius(theme::CONTROL_RADIUS)
                            .min_size(vec2(0.0, 26.0));
                            if ui
                                .add(copy)
                                .on_hover_text("Copy these comments as a prompt for any MCP agent")
                                .clicked()
                            {
                                copy_prompt(ctx, ed, &pending);
                            }
                        }
                    });
                });
        });
}

fn agent_status_summary(ed: &Editor) -> (String, bool) {
    let entries = ed.comments.connected_agent_entries();
    match entries.as_slice() {
        [] => ("No agent connected".into(), false),
        [(a, conn)] => {
            let mode = match conn {
                comments::AgentConnection::Push => "Live push",
                comments::AgentConnection::Mcp => "MCP",
            };
            (format!("{} · {mode}", a.name), true)
        }
        many => (format!("{} agents connected", many.len()), true),
    }
}

fn snippet_box(ui: &mut Ui, ed: &mut Editor, label: &str, text: &str, copy_label: &str) {
    let p = theme::pal(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::medium(theme::SECONDARY))
                .color(p.secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn = egui::Button::new(
                RichText::new(copy_label)
                    .font(theme::medium(theme::SECONDARY))
                    .color(p.text),
            )
            .fill(p.control)
            .stroke(Stroke::new(1.0, p.control_border))
            .corner_radius(theme::CONTROL_RADIUS)
            .min_size(vec2(0.0, 22.0));
            if ui.add(btn).clicked() {
                ui.ctx().copy_text(text.to_owned());
                ed.status = format!("Copied {label}");
            }
        });
    });
    egui::Frame::NONE
        .fill(p.field)
        .stroke(Stroke::new(1.0, p.control_border))
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .monospace()
                        .size(theme::SECONDARY)
                        .color(p.text),
                )
                .wrap(),
            );
        });
}

fn connect_mcp_modal(ctx: &egui::Context, ed: &mut Editor, st: &mut CommentsUi, canvas: Rect) {
    let width = 460.0_f32.min((canvas.width() - 32.0).max(280.0));
    let port = ed.mcp_port.unwrap_or_else(crate::mcp::port);
    let url = crate::mcp::url(port);
    let http_json =
        format!("{{\n  \"mcpServers\": {{\n    \"sharpener\": {{ \"url\": \"{url}\" }}\n  }}\n}}");
    let stdio_json =
        "{\n  \"mcpServers\": {\n    \"sharpener\": { \"command\": \"sharpener-mcp\" }\n  }\n}";
    let override_cmd = "SHARPENER_AGENT_NAME=\"My Agent\" sharpener-mcp";
    let deliver_cmd = "sharpener-mcp --deliver-mentions MyAgent -- <command>";
    let entries = ed.comments.connected_agent_entries();

    egui::Area::new(Id::new("connect-mcp-modal"))
        .order(Order::Foreground)
        .fade_in(false)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(canvas.center())
        .show(ctx, |ui| {
            let p = theme::pal(ui);
            egui::Frame::NONE
                .fill(p.popover)
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(shadow())
                .corner_radius(theme::PANEL_RADIUS)
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Connect an MCP agent")
                                .font(theme::semibold(theme::DOCUMENT_TITLE))
                                .color(p.text),
                        );
                        ui.add_space(4.0);
                        let (badge, badge_color) = match ed.mcp_port {
                            Some(port) => (format!("Listening on :{port}"), GREEN_DOT),
                            None => ("Server inactive".into(), p.tertiary),
                        };
                        tag(ui, &badge, badge_color);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, Icon::Close, 22.0, false)
                                .on_hover_text("Close (Esc)")
                                .clicked()
                            {
                                st.show_connect_mcp = false;
                            }
                        });
                    });
                    rule(ui);
                    ui.label(
                        RichText::new("Connected agents")
                            .font(theme::semibold(theme::BODY))
                            .color(p.text),
                    );
                    if entries.is_empty() {
                        ui.label(
                            RichText::new("No agents connected yet. Sharpener detects the harness or model name and pushes new comments to stateful HTTP and stdio MCP clients.")
                                .size(theme::SECONDARY)
                                .color(p.secondary),
                        );
                    } else {
                        for (agent, conn) in &entries {
                            ui.horizontal(|ui| {
                                avatar(ui, agent, 20.0);
                                ui.label(
                                    RichText::new(&agent.name)
                                        .font(theme::medium(theme::BODY))
                                        .color(p.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (label, color) = match conn {
                                            comments::AgentConnection::Push => {
                                                ("Live push", theme::accent())
                                            }
                                            comments::AgentConnection::Mcp => {
                                                ("MCP connected", GREEN_DOT)
                                            }
                                        };
                                        tag(ui, label, color);
                                    },
                                );
                            });
                        }
                    }
                    rule(ui);
                    ui.label(
                        RichText::new("Setup snippets")
                            .font(theme::semibold(theme::BODY))
                            .color(p.text),
                    );
                    ui.label(
                        RichText::new("Both HTTP and stdio MCP clients receive live comment push and automatic harness/model naming.")
                            .size(theme::SECONDARY)
                            .color(p.secondary),
                    );
                    snippet_box(ui, ed, "HTTP MCP endpoint", &url, "Copy URL");
                    snippet_box(ui, ed, "HTTP MCP config", &http_json, "Copy JSON");
                    snippet_box(ui, ed, "Stdio bridge config (auto-detect + live push)", stdio_json, "Copy JSON");
                    snippet_box(ui, ed, "Override detected name (optional)", override_cmd, "Copy");
                    snippet_box(
                        ui,
                        ed,
                        "External command push (optional)",
                        deliver_cmd,
                        "Copy",
                    );
                });
        });
}

fn apply(ed: &mut Editor, st: &mut CommentsUi, acts: Vec<Act>) {
    let now = now_ms();
    let me = ed.me.clone();
    let mut changed = false;
    for act in acts {
        let r: Result<(), String> = match act {
            Act::Close => {
                st.close(ed);
                Ok(())
            }
            Act::Show(id) => {
                st.show(ed, &id);
                Ok(())
            }
            Act::SendPending => send_pending(ed).map(|r| {
                if r.sent + r.dropped > 0 {
                    changed = true;
                }
                let mut say = Vec::new();
                if r.sent > 0 {
                    say.push(format!("Sent {}", plural(r.sent, "comment", "comments")));
                }
                if r.dropped > 0 {
                    say.push(format!(
                        "dropped {} with no agent to go to",
                        plural(r.dropped, "comment", "comments")
                    ));
                }
                if !r.missing.is_empty() {
                    say.push(format!(
                        "still waiting: no agent is listening as {}",
                        r.missing.join(", ")
                    ));
                }
                if !say.is_empty() {
                    let mut s = say.join("; ");
                    if let Some(c) = s.get_mut(..1) {
                        c.make_ascii_uppercase();
                    }
                    ed.status = s;
                }
            }),
            Act::Select(id) => {
                ed.selection = vec![id];
                ed.revision += 1;
                Ok(())
            }
            Act::Post => {
                if let Some(mut n) = st.new.take() {
                    let draft = n.composer.take();
                    let id = ed.comments.add_thread(&me, &n.pin, draft, &ed.doc, now);
                    route(ed, &id);
                    st.open = Some(id);
                    st.focus = true;
                    changed = true;
                }
                Ok(())
            }
            Act::Reply(t) => {
                let draft = st.reply.take();
                changed = true;
                ed.comments
                    .reply(&t, &me, draft, now)
                    .map(|_| route(ed, &t))
            }
            Act::React(t, m, e) => {
                changed = true;
                ed.comments.react(&t, Some(&m), &e, &me, None).map(|_| ())
            }
            Act::Status(t, s) => {
                changed = true;
                if s == Status::Resolved {
                    // A closed thread has nothing left to send.
                    ed.comments.drop_pending(&t);
                }
                ed.comments.set_status(&t, s, &me, now)
            }
            Act::DeleteMessage(t, m) => {
                changed = true;
                ed.comments.delete_message(&t, &m).map(|gone| {
                    if let Some(dir) = &ed.project_dir {
                        comments::remove_files(dir, &gone);
                    }
                })
            }
            Act::DeleteThread(t) => {
                changed = true;
                st.open = None;
                st.drafts.remove(&t);
                ed.comments.delete_thread(&t).map(|gone| {
                    if let Some(dir) = &ed.project_dir {
                        comments::remove_files(dir, &gone);
                    }
                })
            }
            Act::Open(path) => {
                ed.requests.push(AppRequest::OpenFile(path));
                Ok(())
            }
        };
        if let Err(e) = r {
            ed.status = e;
        }
    }
    if changed {
        ed.meta_dirty = true;
        ed.revision += 1;
    }
}

/// Agent conversations are project comment threads and use the same delivery and drafts.
pub(super) fn agent_panel(ui: &mut Ui, ed: &mut Editor, st: &mut CommentsUi) {
    let p = theme::pal(ui);
    let known = ed.comments.mentionable(&ed.me);
    let autocomplete_known = ed.comments.autocomplete_mentionable(&ed.me);
    let (status_label, any_connected) = agent_status_summary(ed);
    egui::Frame::NONE
        .fill(p.control)
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    3.5,
                    if any_connected { GREEN_DOT } else { p.tertiary },
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(status_label)
                            .font(theme::medium(theme::SECONDARY))
                            .color(if any_connected { p.text } else { p.secondary }),
                    )
                    .truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = egui::Button::new(
                        RichText::new("Connect MCP")
                            .font(theme::medium(theme::SECONDARY))
                            .color(p.text),
                    )
                    .fill(p.popover)
                    .stroke(Stroke::new(1.0, p.control_border))
                    .corner_radius(theme::CONTROL_RADIUS)
                    .min_size(vec2(0.0, 22.0));
                    if ui.add(btn).clicked() {
                        st.show_connect_mcp = !st.show_connect_mcp;
                    }
                });
            });
        });
    ui.add_space(6.0);
    let mut threads: Vec<_> = ed
        .comments
        .threads
        .iter()
        .filter(|thread| {
            ed.pages.iter().any(|page| page.id == thread.page)
                && thread.messages.iter().any(|message| {
                    std::iter::once(&message.author)
                        .chain(&message.mentions)
                        .any(|id| {
                            known
                                .iter()
                                .any(|author| author.kind == AuthorKind::Agent && &author.id == id)
                        })
                })
        })
        .map(|thread| {
            (
                thread.id.clone(),
                conversation_title(thread),
                thread.updated,
            )
        })
        .collect();
    threads.sort_by_key(|(_, _, updated)| std::cmp::Reverse(*updated));

    if st.docked
        && (st
            .open
            .as_ref()
            .is_some_and(|id| ed.comments.thread(id).is_none())
            || st
                .new
                .as_ref()
                .is_some_and(|draft| draft.pin.page != ed.active_page_id()))
    {
        st.close(ed);
    }
    if st.open.is_none() && st.new.is_none() {
        if let Some((id, _, _)) = threads.first() {
            st.show(ed, id);
            st.docked = true;
            st.focus = false;
        } else {
            start_conversation(ed, st, None);
            st.focus = false;
        }
    }

    ui.horizontal(|ui| {
        let current = st.open.clone().filter(|_| st.docked);
        let label = threads
            .iter()
            .find(|(id, _, _)| Some(id.as_str()) == current.as_deref())
            .map_or("New conversation", |(_, title, _)| title);
        let choose = ui.add_sized(
            [
                (ui.available_width() - theme::CONTROL_HEIGHT - theme::ICON_GAP).max(0.0),
                theme::CONTROL_HEIGHT,
            ],
            super::workspace::disclosure_button(ui, RichText::new(label)).truncate(),
        );
        egui::Popup::menu(&choose).show(|ui| {
            if threads.is_empty() {
                ui.label(RichText::new("No agent conversations yet").weak());
            }
            for (id, title, _) in &threads {
                if ui
                    .selectable_label(current.as_deref() == Some(id), title)
                    .clicked()
                {
                    st.show(ed, id);
                    st.docked = true;
                    ui.close();
                }
            }
        });
        let plus = theme::icon_button(ui, Icon::Plus, theme::CONTROL_HEIGHT, false)
            .on_hover_text("New agent conversation");
        egui::Popup::menu(&plus).show(|ui| {
            if ui.button("New conversation (@agent)").clicked() {
                start_conversation(ed, st, Some(comments::ANY_AGENT));
                ui.close();
            }
            let connected = ed.comments.connected_agent_entries();
            if !connected.is_empty() {
                ui.separator();
                for (agent, conn) in connected {
                    let mode = match conn {
                        comments::AgentConnection::Push => "Live push",
                        comments::AgentConnection::Mcp => "MCP",
                    };
                    if ui.button(format!("{} · {mode}", agent.name)).clicked() {
                        start_conversation(ed, st, Some(&agent.name));
                        ui.close();
                        break;
                    }
                }
            }
        });
    });
    ui.add_space(theme::SECTION_GAP);
    if !st.docked {
        ui.label(RichText::new("Choose a conversation to read it here.").weak());
        return;
    }
    take_picked(ed, st);
    let thread = st
        .open
        .as_deref()
        .and_then(|id| ed.comments.thread(id))
        .cloned();
    let mut acts = Vec::new();
    let has_pending_bar = thread.as_ref().is_some_and(|t| {
        ed.comments.connected_agents.is_empty() && t.messages.iter().any(|m| m.pending)
    });
    let base_h = if has_pending_bar { 130.0 } else { 100.0 };
    let composer_max = (ui.available_height() * 0.48).max(base_h);
    egui::Panel::bottom(Id::new("agent-composer"))
        .default_size(base_h)
        .size_range(base_h..=composer_max)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("agent-composer-scroll")
                .max_height(composer_max)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let focus = std::mem::take(&mut st.focus);
                    let me = ed.me.clone();
                    let can_attach = ed.project_dir.is_some();
                    if let Some(draft) = &mut st.new {
                        let sent = composer(
                            ui,
                            ed,
                            &mut draft.composer,
                            ComposerOpts {
                                id: Id::new("agent-compose-new"),
                                me: &me,
                                known: &autocomplete_known,
                                hint: "Ask about this design…",
                                focus,
                                can_attach,
                                docked: true,
                            },
                        );
                        if sent {
                            let has_agent_mention =
                                comments::parse_mentions(&draft.composer.text, &known)
                                    .iter()
                                    .any(|id| {
                                        known
                                            .iter()
                                            .any(|a| &a.id == id && a.kind == AuthorKind::Agent)
                                    });
                            if !has_agent_mention {
                                draft.composer.text = format!("@agent {}", draft.composer.text);
                            }
                            acts.push(Act::Post);
                        }
                    } else if let Some(t) = &thread {
                        let thread_pending: Vec<(String, String)> = t
                            .messages
                            .iter()
                            .filter(|m| m.pending)
                            .map(|m| (t.id.clone(), m.id.clone()))
                            .collect();
                        if !thread_pending.is_empty() && ed.comments.connected_agents.is_empty() {
                            ui.horizontal(|ui| {
                                let label = if ed.comments.has_any_connected_agent() {
                                    "Saved · Ready via MCP"
                                } else {
                                    "Saved for agent"
                                };
                                ui.label(
                                    RichText::new(label)
                                        .size(theme::SECONDARY)
                                        .color(p.secondary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Copy prompt").clicked() {
                                            copy_prompt(ui.ctx(), ed, &thread_pending);
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                        }
                        if composer(
                            ui,
                            ed,
                            &mut st.reply,
                            ComposerOpts {
                                id: Id::new(("agent-compose-reply", &t.id)),
                                me: &me,
                                known: &autocomplete_known,
                                hint: "Ask about this design…",
                                focus,
                                can_attach,
                                docked: true,
                            },
                        ) {
                            acts.push(Act::Reply(t.id.clone()));
                        }
                    }
                });
        });
    if let Some(t) = &thread {
        egui::ScrollArea::vertical()
            .id_salt(&t.id)
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let now = now_ms();
                if let Some(page) = ed.pages.iter().position(|page| page.id == t.page)
                    && ui
                        .button(format!("Show on {}", ed.pages[page].name))
                        .clicked()
                {
                    reveal(ed, st, page, &t.id);
                    st.docked = true;
                }
                for (index, m) in t.messages.iter().enumerate() {
                    ui.add_space(7.0);
                    let fill = if author(ed, &m.author).kind != AuthorKind::Agent {
                        p.control
                    } else {
                        Color32::TRANSPARENT
                    };
                    egui::Frame::NONE
                        .fill(fill)
                        .corner_radius(theme::CARD_RADIUS)
                        .inner_margin(theme::SIDEBAR_INSET)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            message(ui, ed, t, index, &known, now, &mut acts);
                        });
                }
            });
    } else {
        egui::Frame::NONE
            .fill(p.control)
            .corner_radius(theme::CARD_RADIUS)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                let (heading, body) = if !ed.comments.connected_agents.is_empty() {
                    (
                        "Live push connected",
                        "Messages sent here go straight to your listening agent. Use @agent to reach any connected agent.",
                    )
                } else if !ed.comments.mcp_agents.is_empty() {
                    (
                        "MCP agent connected",
                        "Messages are saved and ready for your agent to read over MCP. You can also copy a prompt at any time.",
                    )
                } else {
                    (
                        "Connect an MCP agent",
                        "Write feedback with @agent now, then connect Claude Code, Codex, Gemini, Cursor, Antigravity, DeepSeek, or any MCP client.",
                    )
                };
                ui.label(RichText::new(heading).font(theme::semibold(theme::BODY)));
                ui.label(
                    RichText::new(body)
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                if ui.button("Connect MCP").clicked() {
                    st.show_connect_mcp = true;
                }
            });
    }
    apply(ed, st, acts);
}

fn conversation_title(thread: &Thread) -> String {
    let first = thread
        .messages
        .first()
        .map_or("", |m| m.text.lines().next().unwrap_or(""));
    let mut chars = first.chars();
    let mut short: String = chars.by_ref().take(38).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    if short.trim().is_empty() {
        "Conversation".into()
    } else {
        short
    }
}

fn start_conversation(ed: &Editor, st: &mut CommentsUi, agent: Option<&str>) {
    let node = (ed.selection.len() == 1).then(|| ed.selection[0]);
    let world = node.and_then(|id| ed.doc.world_rect(id)).map_or_else(
        || ed.camera.screen_to_world(ed.viewport * 0.5),
        |r| r.center(),
    );
    st.close(ed);
    st.new = Some(NewThread {
        pin: Pin::new(&ed.doc, ed.active_page_id(), node, world),
        composer: Composer {
            text: agent.map_or_else(String::new, |name| format!("@{name} ")),
            ..Composer::default()
        },
    });
    st.docked = true;
    st.focus = true;
}

/// A row of options, one selected, on a sunken track.
fn segmented<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, String)]) {
    let p = theme::pal(ui);
    egui::Frame::NONE
        .fill(p.control)
        .corner_radius(theme::TRACK_RADIUS)
        .inner_margin(2.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let on = *value == *v;
                    let b = egui::Button::new(
                        RichText::new(label)
                            .font(if on {
                                theme::semibold(theme::SECONDARY)
                            } else {
                                theme::medium(theme::SECONDARY)
                            })
                            .color(if on { p.text } else { p.secondary }),
                    )
                    .fill(if on { p.popover } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(theme::THUMB_RADIUS)
                    .min_size(vec2(0.0, 20.0));
                    if ui.add(b).clicked() {
                        *value = *v;
                    }
                }
            });
        });
}

/// The Comments panel: a status filter, every thread in the project as a card, and who you
/// comment as.
pub fn panel(ui: &mut Ui, ed: &mut Editor, st: &mut CommentsUi) {
    let p = theme::pal(ui);
    let live = |t: &&Thread| !t.messages.is_empty() && ed.pages.iter().any(|p| p.id == t.page);
    let open = ed
        .comments
        .threads
        .iter()
        .filter(live)
        .filter(|t| t.status == Status::Open)
        .count();
    let resolved = ed
        .comments
        .threads
        .iter()
        .filter(live)
        .filter(|t| t.status == Status::Resolved)
        .count();
    ui.horizontal(|ui| {
        segmented(
            ui,
            &mut st.filter,
            &[
                (Filter::Open, format!("Open {open}")),
                (Filter::Resolved, format!("Resolved {resolved}")),
                (Filter::All, "All".into()),
            ],
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (icon, tip) = if st.hidden {
                (Icon::EyeSlash, "Show comments on the canvas (Shift+C)")
            } else {
                (Icon::Eye, "Hide comments on the canvas (Shift+C)")
            };
            if theme::icon_button(ui, icon, 24.0, false)
                .on_hover_text(tip)
                .clicked()
            {
                st.hidden = !st.hidden;
            }
        });
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new("Send comments to agents")
            .color(p.secondary)
            .size(theme::SECONDARY),
    );
    ui.horizontal(|ui| {
        let mut d = ed.delivery;
        segmented(
            ui,
            &mut d,
            &[
                (Delivery::Hold, "When I send".into()),
                (Delivery::Auto, "Right away".into()),
            ],
        );
        if d != ed.delivery {
            ed.delivery = d;
            comments::save_local_delivery(d);
        }
    });
    ui.label(
        RichText::new(match ed.delivery {
            Delivery::Hold => {
                "Comments for agents wait until you press Send, so you can leave several first."
            }
            Delivery::Auto => {
                "Each comment reaches the agent as you post it, and replies in its threads keep the conversation going."
            }
        })
        .color(p.tertiary)
        .size(theme::SECONDARY),
    );
    let pending = ed.comments.pending();
    if !pending.is_empty() {
        let names = agent_names(ed, &pending_recipients(ed, &pending));
        if !ed.comments.connected_agents.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(format!(
                        "Send {} to {names}",
                        plural(pending.len(), "comment", "comments"),
                    ))
                    .clicked()
                {
                    let mut acts = vec![Act::SendPending];
                    apply(ed, st, std::mem::take(&mut acts));
                }
                if ui.button("Copy prompt").clicked() {
                    copy_prompt(ui.ctx(), ed, &pending);
                }
            });
        } else {
            ui.label(
                RichText::new(if !ed.comments.mcp_agents.is_empty() {
                    format!("Saved and ready for {names} via MCP")
                } else {
                    format!(
                        "{} saved for {names}",
                        plural(pending.len(), "comment", "comments")
                    )
                })
                .color(p.secondary)
                .size(theme::SECONDARY),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copy prompt for agent").clicked() {
                    copy_prompt(ui.ctx(), ed, &pending);
                }
                if ui.button("Connect MCP").clicked() {
                    st.show_connect_mcp = true;
                }
            });
        }
    }
    ui.add_space(6.0);
    let mut threads: Vec<(usize, &Thread)> = ed
        .comments
        .threads
        .iter()
        .filter(|t| st.filter.shows(t.status) && !t.messages.is_empty())
        .filter_map(|t| Some((ed.pages.iter().position(|p| p.id == t.page)?, t)))
        .collect();
    threads.sort_by(|(pa, a), (pb, b)| pa.cmp(pb).then(b.updated.cmp(&a.updated)));
    let footer_h = 40.0;
    let list_h = (ui.available_height() - footer_h).max(60.0);
    let mut go = None;
    let mut comment_tool = false;
    if threads.is_empty() {
        let (title, body) = match st.filter {
            Filter::Open if resolved > 0 => (
                "All caught up",
                "Every comment is resolved. Press C and click the canvas to add another.",
            ),
            Filter::Open | Filter::All => (
                "No comments yet",
                "Press C, then click the canvas to pin a comment. Mention @agent to hand it to an AI agent.",
            ),
            Filter::Resolved => (
                "Nothing resolved yet",
                "Resolved comments move here, so you can look back at them.",
            ),
        };
        ui.allocate_ui(vec2(ui.available_width(), list_h), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                theme::paint_icon(ui.painter(), r, Icon::Comment, p.tertiary);
                ui.add_space(8.0);
                ui.label(RichText::new(title).font(theme::semibold(theme::BODY)));
                ui.add_space(2.0);
                ui.label(
                    RichText::new(body)
                        .color(p.secondary)
                        .size(theme::SECONDARY),
                );
                if st.filter != Filter::Resolved {
                    ui.add_space(10.0);
                    if ui.button("Add a comment").clicked() {
                        comment_tool = true;
                    }
                }
            });
        });
    } else {
        let known = ed.comments.mentionable(&ed.me);
        let now = now_ms();
        egui::ScrollArea::vertical()
            .max_height(list_h)
            .min_scrolled_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut last_page = None;
                for (page, t) in &threads {
                    if last_page != Some(*page) && ed.pages.len() > 1 {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(&ed.pages[*page].name)
                                .font(theme::semibold(theme::SECONDARY))
                                .color(p.secondary),
                        );
                        last_page = Some(*page);
                    }
                    let selected = st.open.as_deref() == Some(t.id.as_str());
                    if card(ui, ed, st, t, &known, now, selected).clicked() {
                        go = Some((*page, t.id.clone()));
                    }
                }
            });
    }
    // Who you comment as.
    ui.add_space(4.0);
    rule(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let me = ed.me.clone();
        avatar(ui, &me, 20.0);
        match &mut st.name_edit {
            Some(name) => {
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(130.0));
                if std::mem::take(&mut st.name_focus) {
                    r.request_focus();
                }
                if r.lost_focus() {
                    let n = name.trim().to_string();
                    st.name_edit = None;
                    if !n.is_empty() && n != ed.me.name {
                        ed.me.name = n;
                        comments::save_local_author(&ed.me);
                        if ed.comments.author(&ed.me.id).is_some() {
                            let me = ed.me.clone();
                            ed.comments.touch_author(&me);
                            ed.meta_dirty = true;
                        }
                    }
                }
            }
            None => {
                ui.label(RichText::new(&me.name).font(theme::semibold(theme::SECONDARY)));
                ui.label(
                    RichText::new("(you)")
                        .color(p.tertiary)
                        .size(theme::SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let rename = egui::Button::new(
                        RichText::new("Rename")
                            .color(p.secondary)
                            .size(theme::SECONDARY),
                    )
                    .frame(false);
                    if ui
                        .add(rename)
                        .on_hover_text("Change the name others see on your comments")
                        .clicked()
                    {
                        st.name_edit = Some(ed.me.name.clone());
                        st.name_focus = true;
                    }
                });
            }
        }
    });
    if comment_tool {
        ed.run(crate::editor::shortcuts::Action::Tool(Tool::Comment));
    }
    if let Some((page, id)) = go {
        reveal(ed, st, page, &id);
    }
}

/// One thread in the panel.
fn card(
    ui: &mut Ui,
    ed: &Editor,
    st: &CommentsUi,
    t: &Thread,
    known: &[Author],
    now: u64,
    selected: bool,
) -> egui::Response {
    let p = theme::pal(ui);
    let first = &t.messages[0];
    let a = author(ed, &first.author);
    let resolved = t.status == Status::Resolved;
    let id = ui.id().with(("comment-card", &t.id));
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let fill = if selected {
        theme::accent().gamma_multiply(0.12)
    } else if hovered {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    let text_color = if resolved { p.secondary } else { p.text };
    let r = egui::Frame::NONE
        .fill(fill)
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(egui::Margin::symmetric(8, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                avatar(ui, &a, 20.0);
                ui.label(
                    RichText::new(&a.name)
                        .font(theme::semibold(theme::SECONDARY))
                        .color(text_color),
                );
                ui.label(
                    RichText::new(comments::ago(t.updated, now))
                        .color(p.tertiary)
                        .size(theme::SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if resolved {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        theme::paint_icon(ui.painter(), r, Icon::Check, p.secondary);
                    } else if t.messages.iter().any(|m| m.pending) {
                        tag(ui, "Not sent", theme::accent());
                    } else if st.has_draft(&t.id) {
                        tag(ui, "Draft", p.secondary);
                    }
                });
            });
            let width = ui.available_width();
            ui.label(rich_text(
                &first.text,
                known,
                theme::SECONDARY + 1.0,
                text_color,
                width,
                2,
            ));
            let replies = t.messages.len() - 1;
            let files: usize = t.messages.iter().map(|m| m.attachments.len()).sum();
            let node = t
                .node_id()
                .and_then(|id| ed.doc.get(id))
                .map(|n| n.name.clone());
            // Everyone else in the thread, as overlapping avatars.
            let others: Vec<Author> = t
                .participants()
                .into_iter()
                .filter(|id| *id != first.author)
                .take(3)
                .map(|id| author(ed, id))
                .collect();
            if replies > 0 || files > 0 || node.is_some() || !others.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if !others.is_empty() {
                        let w = 16.0 + 10.0 * (others.len() - 1) as f32;
                        let (r, _) = ui.allocate_exact_size(vec2(w, 16.0), Sense::hover());
                        for (i, o) in others.iter().enumerate() {
                            let c = Rect::from_min_size(
                                pos2(r.left() + 10.0 * i as f32, r.top()),
                                vec2(16.0, 16.0),
                            );
                            ui.painter().circle_filled(c.center(), 9.5, p.sidebar);
                            paint_avatar(ui.painter(), c, o, 1.0);
                        }
                    }
                    let mut meta = Vec::new();
                    if replies > 0 {
                        meta.push(plural(replies, "reply", "replies"));
                    }
                    if files > 0 {
                        meta.push(plural(files, "file", "files"));
                    }
                    if let Some(n) = node {
                        meta.push(format!("on {n}"));
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(meta.join("  ·  "))
                                .color(p.secondary)
                                .size(theme::SECONDARY),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
            }
        })
        .response;
    let r = ui.interact(r.rect, id, Sense::click());
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Switch to the thread's page, centre its pin and open it.
pub fn reveal(ed: &mut Editor, st: &mut CommentsUi, page: usize, id: &str) {
    if page != ed.active_page {
        st.close(ed);
        ed.switch_page(page);
    }
    if let Some(t) = ed.comments.thread(id) {
        let w = t.world_point(&ed.doc);
        ed.camera.pan = w - ed.viewport * (0.5 / ed.camera.zoom);
        ed.revision += 1;
    }
    st.show(ed, id);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The requests a test editor has queued for the app, as (recipients, message ids).
    fn sent(ed: &mut Editor) -> Vec<(Vec<String>, Vec<String>)> {
        std::mem::take(&mut ed.requests)
            .into_iter()
            .filter_map(|r| match r {
                AppRequest::CommentMention {
                    recipients,
                    message_id,
                    also,
                    ..
                } => Some((
                    recipients,
                    std::iter::once(message_id)
                        .chain(also.into_iter().map(|(_, m)| m))
                        .collect(),
                )),
                _ => None,
            })
            .collect()
    }

    fn post(ed: &mut Editor, st: &mut CommentsUi, text: &str) -> String {
        st.start(ed, None, crate::geom::v2(1.0, 2.0));
        st.new.as_mut().unwrap().composer.text = text.into();
        apply(ed, st, vec![Act::Post]);
        st.open.clone().unwrap()
    }

    fn reply(ed: &mut Editor, st: &mut CommentsUi, thread: &str, text: &str) -> String {
        st.reply.text = text.into();
        apply(ed, st, vec![Act::Reply(thread.into())]);
        ed.comments
            .thread(thread)
            .unwrap()
            .messages
            .last()
            .unwrap()
            .id
            .clone()
    }

    #[test]
    fn right_away_sends_each_comment_and_keeps_the_conversation_going() {
        let mut ed = Editor::default();
        ed.delivery = Delivery::Auto;
        let mut st = CommentsUi::default();
        let thread = post(&mut ed, &mut st, "@Claude Code check the title");
        let first = ed.comments.thread(&thread).unwrap().messages[0].id.clone();
        assert_eq!(
            sent(&mut ed),
            vec![(vec![comments::CLAUDE_CODE.to_string()], vec![first])]
        );
        // A plain reply in a thread with an agent in it goes to that agent: no new @.
        let follow_up = reply(&mut ed, &mut st, &thread, "bigger, please");
        assert_eq!(
            sent(&mut ed),
            vec![(vec![comments::CLAUDE_CODE.to_string()], vec![follow_up])]
        );
        // Naming an agent sends to exactly that agent.
        ed.comments
            .connected_agents
            .push(Author::agent(Some("Codex")));
        let codex = reply(&mut ed, &mut st, &thread, "@Codex only");
        assert_eq!(
            sent(&mut ed),
            vec![(vec!["agent:codex".to_string()], vec![codex])]
        );
        // A thread with no agent in it sends nothing.
        let people = post(&mut ed, &mut st, "note to self");
        reply(&mut ed, &mut st, &people, "still a note");
        assert!(sent(&mut ed).is_empty());
        assert!(ed.comments.pending().is_empty());
    }

    #[test]
    fn when_i_send_holds_comments_until_send() {
        let mut ed = Editor::default();
        assert_eq!(ed.delivery, Delivery::Hold, "holding is the default");
        let mut st = CommentsUi::default();
        // Comments on three frames: nothing goes out yet.
        let a = post(&mut ed, &mut st, "@Claude Code tighten the header");
        let b = post(&mut ed, &mut st, "@Claude Code darker button");
        let c = post(&mut ed, &mut st, "@agent swap the icon");
        post(&mut ed, &mut st, "no agent here");
        assert!(sent(&mut ed).is_empty());
        assert_eq!(ed.comments.pending().len(), 3);
        // With nobody listening, Send keeps them and says why.
        apply(&mut ed, &mut st, vec![Act::SendPending]);
        assert!(sent(&mut ed).is_empty());
        assert_eq!(ed.comments.pending().len(), 3);
        assert!(ed.status.contains("No agent is listening"), "{}", ed.status);
        // Send: one message per listener, in the order the comments were written.
        ed.comments
            .connected_agents
            .push(Author::agent(Some("claude-code")));
        apply(&mut ed, &mut st, vec![Act::SendPending]);
        let out = sent(&mut ed);
        let first = |t: &str| ed.comments.thread(t).unwrap().messages[0].id.clone();
        let want = vec![(
            vec![comments::CLAUDE_CODE.to_string()],
            vec![first(&a), first(&b), first(&c)],
        )];
        assert_eq!(out, want);
        assert!(ed.comments.pending().is_empty());
        // Replies in an agent's thread wait for Send too.
        reply(&mut ed, &mut st, &a, "and the logo");
        assert!(sent(&mut ed).is_empty());
        assert_eq!(ed.comments.pending().len(), 1);
        // If the agent picks the thread up itself, it is no longer waiting.
        assert!(ed.comments.clear_pending(&a, "agent:claude-code"));
        assert!(ed.comments.pending().is_empty());
    }

    fn first_id(ed: &Editor, t: &str) -> String {
        ed.comments.thread(t).unwrap().messages[0].id.clone()
    }

    #[test]
    fn send_keeps_comments_for_agents_nobody_listens_as() {
        let mut ed = Editor::default();
        let mut st = CommentsUi::default();
        ed.comments
            .connected_agents
            .push(Author::agent(Some("claude-code")));
        ed.comments
            .connected_agents
            .push(Author::agent(Some("Codex")));
        let codex = post(&mut ed, &mut st, "@Codex swap the icon");
        let claude = post(&mut ed, &mut st, "@Claude Code darker button");
        // Codex's listener goes away before Send.
        ed.comments.connected_agents.retain(|a| a.name != "Codex");
        apply(&mut ed, &mut st, vec![Act::SendPending]);
        assert_eq!(
            sent(&mut ed),
            vec![(
                vec![comments::CLAUDE_CODE.to_string()],
                vec![first_id(&ed, &claude)]
            )]
        );
        assert_eq!(
            ed.comments.pending(),
            vec![(codex.clone(), first_id(&ed, &codex))]
        );
        assert!(ed.status.contains("Codex"), "{}", ed.status);
        assert!(ed.status.contains("Sent 1 comment"), "{}", ed.status);
    }

    #[test]
    fn send_counts_only_what_went_out() {
        let mut ed = Editor::default();
        let mut st = CommentsUi::default();
        ed.comments
            .connected_agents
            .push(Author::agent(Some("claude-code")));
        // A held comment that no agent is for (its recipients are gone).
        let orphan = post(&mut ed, &mut st, "just a note");
        let m = first_id(&ed, &orphan);
        ed.comments.set_pending(&orphan, &m, true);
        apply(&mut ed, &mut st, vec![Act::SendPending]);
        assert!(sent(&mut ed).is_empty());
        assert!(ed.comments.pending().is_empty(), "no longer waiting");
        assert!(!ed.status.contains("Sent 1"), "{}", ed.status);
    }

    #[test]
    fn resolving_a_thread_drops_its_held_comments() {
        let mut ed = Editor::default();
        let mut st = CommentsUi::default();
        let t = post(&mut ed, &mut st, "@Claude Code darker button");
        assert_eq!(ed.comments.pending().len(), 1);
        apply(&mut ed, &mut st, vec![Act::Status(t, Status::Resolved)]);
        assert!(ed.comments.pending().is_empty());
    }

    #[test]
    fn a_plain_reply_goes_to_the_listener_that_matches_the_agent_in_the_thread() {
        let mut ed = Editor::default();
        ed.delivery = Delivery::Auto;
        let mut st = CommentsUi::default();
        ed.comments
            .connected_agents
            .push(Author::agent(Some("Codex")));
        let t = post(&mut ed, &mut st, "@Codex swap the icon");
        sent(&mut ed);
        // Codex's MCP client names itself differently from its listener.
        let me = Author::agent(Some("codex-mcp-client"));
        ed.comments.reply(&t, &me, Draft::text("done"), 5).unwrap();
        let f = reply(&mut ed, &mut st, &t, "bigger please");
        assert_eq!(
            sent(&mut ed),
            vec![(vec!["agent:codex".to_string()], vec![f])]
        );
    }

    #[test]
    fn a_batch_for_one_listener_is_one_message() {
        let mut ed = Editor::default();
        let mut st = CommentsUi::default();
        ed.comments
            .connected_agents
            .push(Author::agent(Some("claude-code")));
        let a = post(&mut ed, &mut st, "@Claude Code tighten the header");
        let b = post(&mut ed, &mut st, "@agent swap the icon");
        apply(&mut ed, &mut st, vec![Act::SendPending]);
        assert_eq!(
            sent(&mut ed),
            vec![(
                vec![comments::CLAUDE_CODE.to_string()],
                vec![first_id(&ed, &a), first_id(&ed, &b)]
            )]
        );
    }

    #[test]
    fn closing_a_draft_forgets_it() {
        let mut ed = Editor::default();
        let mut st = CommentsUi::default();
        st.start(&mut ed, None, crate::geom::v2(10.0, 10.0));
        assert!(st.new.is_some());
        st.close(&ed);
        assert!(st.new.is_none() && st.open.is_none());
    }

    #[test]
    fn an_unsent_reply_comes_back_when_the_thread_reopens() {
        let mut ed = Editor::default();
        let mut st = CommentsUi::default();
        st.show(&mut ed, "t1");
        st.reply.text = "half a thought".into();
        st.close(&ed);
        assert!(st.has_draft("t1"));
        st.show(&mut ed, "t2");
        assert!(st.reply.text.is_empty());
        st.show(&mut ed, "t1");
        assert_eq!(st.reply.text, "half a thought");
        assert!(!st.has_draft("t1"));
    }

    #[test]
    fn suggestions_complete_the_last_at_word() {
        let known = vec![
            Author::person("agent", "agent"),
            Author::person("u1", "Ann"),
            Author::agent(Some("claude-code")),
        ];
        let (at, hits) = suggestions("hi @c", &known).unwrap();
        assert_eq!(at, 3);
        assert_eq!(hits[0].name, "Claude Code");
        assert!(suggestions("mail@ann", &known).is_none());
        assert_eq!(suggestions("@", &known).unwrap().1.len(), 3);
        assert!(suggestions("@Ann", &known).is_none(), "already complete");
    }

    #[test]
    fn format_agent_prompt_lists_pending_comment_details() {
        let mut ed = Editor::default();
        assert!(format_agent_prompt(&ed, &[]).contains("list_comment_threads"));
        let node = ed.add_node(
            crate::model::Node::new(
                crate::model::NodeId(0),
                crate::model::NodeKind::Rect,
                crate::geom::Rect::new(0.0, 0.0, 100.0, 40.0),
            ),
            None,
        );
        let page = ed.active_page_id().to_string();
        let pin = Pin::new(&ed.doc, &page, Some(node), crate::geom::v2(10.0, 10.0));
        let me = ed.me.clone();
        let tid = ed.comments.add_thread(
            &me,
            &pin,
            Draft::text("@agent widen this button"),
            &ed.doc,
            1_000,
        );
        let mid = ed.comments.thread(&tid).unwrap().messages[0].id.clone();
        ed.comments.set_pending(&tid, &mid, true);
        let prompt = format_agent_prompt(&ed, &[(tid.clone(), mid)]);
        assert!(prompt.contains(&tid), "{prompt}");
        assert!(prompt.contains("nodeId"), "{prompt}");
        assert!(prompt.contains("Page 1"), "{prompt}");
        assert!(prompt.contains(&me.name), "{prompt}");
        assert!(prompt.contains("widen this button"), "{prompt}");
    }
}
