//! The Design inspector: macOS-style grouped sections for the selection's geometry, layout,
//! constraints, text, fills, stroke and layer properties. Edits are coalesced per field so a
//! drag on a number is one undo step, and edits inside instances become overrides.

use super::{UiState, c32, from32, title_text};
use crate::editor::vector_ops::BoolOp;
use crate::editor::{AppRequest, Editor};
use crate::geom::v2;
use crate::model::{
    Align, AutoLayout, BlendMode, Cap, Color, Constraint, Direction, ImageMode, Join, LineStyle,
    Node, NodeId, NodeKind, Outline, Paint, Shadow, Sizing, Stop, StrokeAlign, TextAlign,
};
use crate::theme;
use egui::{RichText, Ui};

mod effects;
mod filters;
mod guides;
mod other_styles;
mod picker;
pub mod reorder;
mod tokens;

const LABEL_W: f32 = 64.0;
const FIELD_PADDING: egui::Margin = egui::Margin::symmetric(6, 3);

/// Apply a property edit as a coalesced transaction keyed by field + selection.
pub fn apply(ed: &mut Editor, field: &str, ids: &[NodeId], f: impl Fn(&mut Node)) {
    let key = format!("{field}:{ids:?}");
    ed.begin_coalescing(&format!("Change {field}"), Some(&key));
    {
        let mut tx = ed.tx();
        for id in ids {
            if let Some(n) = tx.node_mut(*id) {
                f(n);
            }
        }
    }
    ed.mark_overrides(ids, field);
    for id in ids {
        ed.fit_text(*id);
    }
    ed.commit();
}

/// [`apply`], also dropping the design token links on `props` (camelCase CSS): a value set
/// by hand replaces the token's.
pub fn apply_unlinking(
    ed: &mut Editor,
    field: &str,
    ids: &[NodeId],
    props: &[&str],
    f: impl Fn(&mut Node),
) {
    apply(ed, field, ids, |n| {
        f(n);
        for p in props {
            crate::tokens::unlink(&mut n.tokens, p);
        }
    });
}

/// True when `f` gives different values across the selection, so the field shows "Mixed".
pub(super) fn mixed<T: PartialEq>(ed: &Editor, ids: &[NodeId], f: impl Fn(&Node) -> T) -> bool {
    let mut it = ids.iter().filter_map(|id| ed.doc.get(*id)).map(f);
    let Some(first) = it.next() else {
        return false;
    };
    it.any(|v| v != first)
}

/// The "Click to replace mixed …" row of a section whose lists differ across the selection.
/// Returns true when it is clicked.
fn replace_mixed(ui: &mut Ui, noun: &str) -> bool {
    let w = ui.available_width();
    action_button(ui, format!("Click to replace mixed {noun}"), w)
        .on_hover_text("Copy the first layer's list to every selected layer")
        .clicked()
}

fn seal_on_release(ed: &mut Editor, r: &egui::Response) {
    if r.drag_stopped() || r.lost_focus() {
        ed.history.seal();
    }
}

/// A row: secondary label on the left, controls on the right.
pub(super) fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let (r, _) = ui.allocate_exact_size(egui::vec2(LABEL_W, FIELD_H), egui::Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(theme::SECONDARY + 1.0),
            theme::pal(ui).secondary,
        );
        add(ui)
    })
    .inner
}

/// Field height, shared by number fields, dropdowns, chips and buttons in the panel.
pub(super) const FIELD_H: f32 = theme::COMPACT_ROW_HEIGHT;
/// Space between the columns and rows of the panel grid.
pub(super) const GAP: f32 = 6.0;
/// Uniform square slot width for trailing icon actions (`+`, `-`, eye, corners, tokens).
pub(super) const ACTION_W: f32 = FIELD_H;
/// Fixed width for the numeric box at the right of a compact slider.
const SLIDER_VAL_W: f32 = 54.0;

/// Divide `total` width across `N` columns separated by `GAP`, distributing any fractional
/// remainder pixels to the leading columns so the row fills `total` to the exact pixel.
pub(super) fn split_cols<const N: usize>(total: f32) -> [f32; N] {
    let mut out = [0.0; N];
    if N == 0 {
        return out;
    }
    let usable = (total - GAP * (N.saturating_sub(1) as f32))
        .max(0.0)
        .floor() as i32;
    let base = usable / N as i32;
    let rem = usable % N as i32;
    for (i, w) in out.iter_mut().enumerate() {
        *w = (base + i32::from((i as i32) < rem)).max(0) as f32;
    }
    out
}

/// Remaining width for a row's primary control(s) after reserving `trailing_actions` slots.
pub(super) fn row_main_w(ui: &Ui, trailing_actions: usize) -> f32 {
    (ui.available_width() - trailing_actions as f32 * (ACTION_W + GAP)).max(40.0)
}

/// A row laid out on the panel's column grid.
pub(super) fn grid_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        add(ui)
    })
    .inner
}

/// Rotate a chevron from pointing right (`0.0`) to pointing down (`FRAC_PI_2`) or
/// arbitrary radians around `rect.center()`.
pub(super) fn paint_chevron(
    painter: &egui::Painter,
    rect: egui::Rect,
    angle_rad: f32,
    color: egui::Color32,
) {
    let s = rect.width().min(rect.height()) / 12.0;
    let c = rect.center();
    let (sin, cos) = angle_rad.sin_cos();
    let rot =
        |x: f32, y: f32| egui::pos2(c.x + (x * cos - y * sin) * s, c.y + (x * sin + y * cos) * s);
    let stroke = egui::Stroke::new((1.35 * s).clamp(1.1, 1.6), color);
    painter.add(egui::Shape::line(
        vec![rot(-2.0, -3.7), rot(2.0, 0.0), rot(-2.0, 3.7)],
        stroke,
    ));
}

/// Smoothly animate a section body open and closed, caching its expanded height so
/// height and opacity transition together.
pub(super) fn animated_body(ui: &mut Ui, id: egui::Id, open: bool, body: impl FnOnce(&mut Ui)) {
    let dur = ui.style().animation_time.min(0.18);
    let raw_t = if dur <= 0.0 {
        f32::from(open)
    } else {
        ui.ctx()
            .animate_bool_with_time(id.with("fold-t"), open, dur)
    };
    let t = raw_t * raw_t * (3.0 - 2.0 * raw_t);
    if t <= 0.001 && !open {
        return;
    }
    let h_id = id.with("fold-h");
    if t >= 0.999 && open {
        let r = ui.scope(body);
        ui.data_mut(|d| d.insert_temp(h_id, r.response.rect.height()));
        return;
    }
    let cached_h = ui.data(|d| d.get_temp::<f32>(h_id));
    let full_h = match cached_h {
        Some(h) => h.max(0.0),
        None => {
            let measured = ui
                .scope_builder(egui::UiBuilder::new().sizing_pass().invisible(), body)
                .response
                .rect
                .height()
                .max(0.0);
            ui.data_mut(|d| d.insert_temp(h_id, measured));
            return;
        }
    };
    let vis_h = (full_h * t).max(0.0);
    let start = ui.available_rect_before_wrap().min;
    let width = ui.available_width();
    let clip = egui::Rect::from_min_size(start, egui::vec2(width, vis_h)).intersect(ui.clip_rect());
    let max_rect = egui::Rect::from_min_size(start, egui::vec2(width, full_h.max(vis_h)));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(max_rect)
            .layout(*ui.layout()),
    );
    child.set_clip_rect(clip);
    child.multiply_opacity(t);
    body(&mut child);
    let measured = child.min_rect().height();
    if measured > 0.0 {
        ui.data_mut(|d| d.insert_temp(h_id, measured));
    }
    ui.allocate_space(egui::vec2(width, vis_h));
}

/// Accordion header supporting optional empty-add behavior, trailing actions, and a
/// collapsed muted summary. Returns `(title_clicked_while_empty, open)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn accordion_header(
    ui: &mut Ui,
    id: egui::Id,
    title: &str,
    empty: bool,
    default_open: bool,
    force_open: bool,
    summary: Option<&str>,
    actions: impl FnOnce(&mut Ui),
) -> (bool, bool) {
    let mut open = if empty {
        false
    } else {
        ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(default_open)
    };
    if force_open && !open {
        open = true;
        ui.data_mut(|d| d.insert_temp(id, true));
    }
    let rect = egui::Rect::from_min_size(
        ui.available_rect_before_wrap().min,
        egui::vec2(ui.available_width(), FIELD_H),
    );
    // Registered before trailing buttons so they stay on top and keep their own clicks.
    let resp = ui.interact(rect, id.with("header"), egui::Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, theme::CONTROL_RADIUS, theme::pal(ui).hover);
    }
    let p = theme::pal(ui);
    let dur = ui.style().animation_time.min(0.18);
    let chev_t = if dur <= 0.0 {
        f32::from(open)
    } else {
        let raw = ui
            .ctx()
            .animate_bool_with_time(id.with("chev-t"), open, dur);
        raw * raw * (3.0 - 2.0 * raw)
    };
    if !empty {
        let chevron = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            egui::Vec2::splat(12.0),
        );
        paint_chevron(
            ui.painter(),
            chevron,
            chev_t * std::f32::consts::FRAC_PI_2,
            p.icon_muted,
        );
    }
    let galley =
        ui.painter()
            .layout_no_wrap(title.to_string(), theme::semibold(theme::BODY), p.text);
    ui.painter().galley(
        egui::pos2(rect.left() + 18.0, rect.center().y - galley.size().y * 0.5),
        galley,
        p.text,
    );
    ui.horizontal(|ui| {
        ui.set_min_height(FIELD_H);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            actions(ui);
            if !empty
                && !open
                && let Some(text) = summary
                && !text.is_empty()
            {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(text)
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
            }
        });
    });
    let clicked = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    if empty {
        if clicked || force_open {
            ui.data_mut(|d| d.insert_temp(id, true));
        }
        (clicked, false)
    } else {
        if clicked {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        (false, open)
    }
}

/// A collapsible section with an animated chevron, height/opacity fold transition,
/// optional trailing actions, and optional muted summary while collapsed.
#[allow(clippy::too_many_arguments)]
pub(super) fn accordion_section(
    ui: &mut Ui,
    id_salt: &str,
    title: &str,
    default_open: bool,
    force_open: bool,
    summary: Option<&str>,
    actions: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui),
) {
    let id = ui.id().with(("inspector-fold", id_salt));
    let (_, open) = accordion_header(
        ui,
        id,
        title,
        false,
        default_open,
        force_open,
        summary,
        actions,
    );
    animated_body(ui, id, open, body);
}

/// A collapsible section header with an optional muted summary while collapsed.
/// Setting `force_open` expands the section and persists the open state.
pub(super) fn collapsible_section(
    ui: &mut Ui,
    id_salt: &str,
    title: &str,
    default_open: bool,
    force_open: bool,
    summary: Option<&str>,
    body: impl FnOnce(&mut Ui),
) {
    accordion_section(
        ui,
        id_salt,
        title,
        default_open,
        force_open,
        summary,
        |_| {},
        body,
    );
}

/// A number field with its label inside on the left, like Figma's "X 120". Dragging the
/// label scrubs the value; clicking the value types a new one.
pub(super) fn num_field(
    ui: &mut Ui,
    ed: &mut Editor,
    prefix: &str,
    value: f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
) -> Option<f64> {
    num_input(ui, ed, prefix, "", value, speed, range, width)
}

/// [`num_field`] with a [`NumMode`].
#[allow(clippy::too_many_arguments)]
pub(super) fn num_field_with(
    ui: &mut Ui,
    ed: &mut Editor,
    prefix: &str,
    mode: NumMode,
    value: f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
) -> Option<f64> {
    num_input_with(ui, ed, prefix, "", mode, value, speed, range, width)
}

/// How a number field differs from the plain one.
#[derive(Clone, Copy, Default)]
pub(super) struct NumMode {
    /// The selection holds different values: show an empty field with a "Mixed" hint.
    pub mixed: bool,
    /// 0 reads "Auto", and typing "auto" sets 0 (line height).
    pub auto_zero: bool,
}

/// The text of a number as the field shows it: at most two decimals, "Auto" for 0 when asked.
pub(super) fn num_text(n: f64, auto_zero: bool) -> String {
    if auto_zero && n == 0.0 {
        return "Auto".into();
    }
    let t = format!("{n:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A number typed into a field: a trailing unit is ignored, and "auto" means 0 when asked.
pub(super) fn parse_num(s: &str, suffix: &str, auto_zero: bool) -> Option<f64> {
    let t = s.trim();
    if auto_zero && t.eq_ignore_ascii_case("auto") {
        return Some(0.0);
    }
    let t = t.strip_suffix(suffix.trim()).unwrap_or(t).trim();
    t.replace(',', ".").parse().ok()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn num_input(
    ui: &mut Ui,
    ed: &mut Editor,
    prefix: &str,
    suffix: &str,
    value: f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
) -> Option<f64> {
    num_input_with(
        ui,
        ed,
        prefix,
        suffix,
        NumMode::default(),
        value,
        speed,
        range,
        width,
    )
}

/// [`num_input`] with a [`NumMode`].
#[allow(clippy::too_many_arguments)]
pub(super) fn num_input_with(
    ui: &mut Ui,
    ed: &mut Editor,
    prefix: &str,
    suffix: &str,
    mode: NumMode,
    value: f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
) -> Option<f64> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, FIELD_H), egui::Sense::hover());
    let p = theme::pal(ui);
    let enabled = ui.is_enabled();
    let hovered = enabled && ui.rect_contains_pointer(rect);
    let fill = if hovered {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        p.control
    };
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        fill,
        egui::Stroke::new(1.0, p.control_border),
        egui::StrokeKind::Inside,
    );
    let mut v = value;
    let label = prefix.trim();
    let mut value_rect = rect.shrink2(egui::vec2(8.0, 0.0));
    let mut scrubbed = None;
    if !label.is_empty() {
        let label_color = if enabled { p.secondary } else { p.tertiary };
        let font = egui::FontId::proportional(theme::SECONDARY + 1.0);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), font, label_color);
        let lw = (8.0 + galley.size().x + 6.0).min(width * 0.55);
        let lrect = egui::Rect::from_min_size(rect.min, egui::vec2(lw, FIELD_H));
        ui.painter().galley(
            egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
            galley,
            label_color,
        );
        let id = ui.auto_id_with(("scrub", label));
        let sense = if enabled {
            egui::Sense::drag()
        } else {
            egui::Sense::hover()
        };
        let r = ui.interact(lrect, id, sense);
        if enabled && (r.hovered() || r.dragged()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let dx = r.drag_delta().x as f64;
        if dx != 0.0 {
            v = (v + dx * speed).clamp(*range.start(), *range.end());
        }
        value_rect.min.x = lrect.max.x;
        scrubbed = Some(r);
    }
    let centered = label.is_empty();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(value_rect).layout(
        egui::Layout::top_down(if centered {
            egui::Align::Center
        } else {
            egui::Align::Min
        }),
    ));
    child.visuals_mut().button_frame = false;
    child.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT;
    child.visuals_mut().text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
    child.visuals_mut().selection.stroke = egui::Stroke::NONE;
    child.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
    child.visuals_mut().widgets.hovered.bg_stroke = egui::Stroke::NONE;
    child.visuals_mut().widgets.hovered.weak_bg_fill = egui::Color32::TRANSPARENT;
    child.visuals_mut().widgets.active.bg_stroke = egui::Stroke::NONE;
    child.visuals_mut().widgets.active.weak_bg_fill = egui::Color32::TRANSPARENT;
    child.spacing_mut().interact_size = value_rect.size();
    child.spacing_mut().button_padding = egui::Vec2::ZERO;
    let mut typed = false;
    let r = if mode.mixed {
        // A mixed field has no number to drag from: an empty text field, whose entry sets
        // every layer.
        let id = child.auto_id_with("mixed");
        let mut buf = child
            .data_mut(|d| d.get_temp::<String>(id))
            .unwrap_or_default();
        let r = child.add(
            egui::TextEdit::singleline(&mut buf)
                .id(id)
                .frame(egui::Frame::NONE)
                .hint_text(RichText::new("Mixed").color(p.secondary))
                .horizontal_align(if centered {
                    egui::Align::Center
                } else {
                    egui::Align::Min
                })
                .vertical_align(egui::Align::Center)
                .min_size(egui::vec2(child.available_width(), FIELD_H))
                .desired_width(child.available_width()),
        );
        if r.has_focus() {
            child.data_mut(|d| d.insert_temp(id, buf.clone()));
        } else if r.lost_focus() {
            child.data_mut(|d| d.remove::<String>(id));
            let cancelled = child.input(|i| i.key_pressed(egui::Key::Escape));
            if !cancelled && let Some(n) = parse_num(&buf, suffix, mode.auto_zero) {
                v = n.clamp(*range.start(), *range.end());
                typed = true;
            }
        }
        r
    } else {
        let auto = mode.auto_zero;
        let sfx = suffix.to_string();
        let shown_suffix = if auto && value == 0.0 { "" } else { suffix };
        let mut dv = egui::DragValue::new(&mut v)
            .speed(speed)
            .range(range.clone())
            .max_decimals(2)
            .suffix(shown_suffix);
        if auto {
            dv = dv
                .custom_formatter(|n, _| num_text(n, true))
                .custom_parser(move |s| parse_num(s, &sfx, true));
        }
        child.add(dv)
    };
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect,
            theme::CONTROL_RADIUS,
            egui::Stroke::new(1.0, p.focus),
            egui::StrokeKind::Inside,
        );
    }
    seal_on_release(ed, &r);
    if let Some(s) = &scrubbed {
        seal_on_release(ed, s);
    }
    (typed || v != value).then_some(v)
}

/// A single-line text field matching `num_input` geometry and border styling.
pub(super) fn text_input(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    text: &mut String,
    hint: &str,
    width: f32,
    monospace: bool,
    align: egui::Align,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, FIELD_H), egui::Sense::hover());
    let p = theme::pal(ui);
    let enabled = ui.is_enabled();
    let hovered = enabled && ui.rect_contains_pointer(rect);
    let fill = if hovered {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        p.control
    };
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        fill,
        egui::Stroke::new(1.0, p.control_border),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink2(egui::vec2(8.0, 0.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT;
    child.visuals_mut().text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
    child.visuals_mut().selection.stroke = egui::Stroke::NONE;
    let id = child.auto_id_with(id_salt);
    let mut edit = egui::TextEdit::singleline(text)
        .id(id)
        .frame(egui::Frame::NONE)
        .horizontal_align(align)
        .vertical_align(egui::Align::Center)
        .min_size(inner.size())
        .desired_width(inner.width());
    if !hint.is_empty() {
        edit = edit.hint_text(RichText::new(hint).color(p.secondary));
    }
    if monospace {
        edit = edit.font(egui::TextStyle::Monospace);
    }
    let resp = child.add(edit);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            theme::CONTROL_RADIUS,
            egui::Stroke::new(1.0, p.focus),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// Exact-width dropdown trigger button matching the panel's field chrome.
pub(super) fn dropdown_button(
    ui: &mut Ui,
    popup_id: egui::Id,
    label: &str,
    muted: bool,
    width: f32,
) -> egui::Response {
    let p = theme::pal(ui);
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, FIELD_H), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let fill = if open {
        ui.visuals().widgets.active.weak_bg_fill
    } else if enabled && resp.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        p.control
    };
    let border = if open || resp.has_focus() {
        p.focus
    } else {
        p.control_border
    };
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        fill,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let chevron_side = 12.0;
    let chevron = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 8.0 - chevron_side * 0.5, rect.center().y),
        egui::Vec2::splat(chevron_side),
    );
    let dur = ui.style().animation_time.min(0.14);
    let open_t = if dur <= 0.0 {
        f32::from(open)
    } else {
        let raw = ui
            .ctx()
            .animate_bool_with_time(popup_id.with("trigger-chev-t"), open, dur);
        raw * raw * (3.0 - 2.0 * raw)
    };
    paint_chevron(
        ui.painter(),
        chevron,
        std::f32::consts::FRAC_PI_2 + open_t * std::f32::consts::PI,
        if enabled { p.icon_muted } else { p.tertiary },
    );
    let text_w = (chevron.left() - rect.left() - 8.0 - 4.0).max(0.0);
    let fg = if !enabled {
        p.tertiary
    } else if muted {
        p.secondary
    } else {
        p.text
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        egui::FontId::proportional(theme::BODY),
        fg,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(
            egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    resp
}

/// Exact-width button with a centered, truncating label.
pub(super) fn action_button(ui: &mut Ui, label: impl Into<String>, width: f32) -> egui::Response {
    let label = label.into();
    let p = theme::pal(ui);
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, FIELD_H),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let fill = if enabled && resp.is_pointer_button_down_on() {
        ui.visuals().widgets.active.weak_bg_fill
    } else if enabled && resp.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        p.control
    };
    let border = if enabled && (resp.has_focus() || resp.is_pointer_button_down_on()) {
        p.focus
    } else {
        p.control_border
    };
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        fill,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let fg = if enabled { p.text } else { p.tertiary };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label,
        egui::FontId::proportional(theme::BODY),
        fg,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - 16.0).max(0.0));
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    resp
}

/// Exact-width toggle button with a centered semibold label.
pub(super) fn toggle_button(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    width: f32,
) -> egui::Response {
    let p = theme::pal(ui);
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, FIELD_H),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let fill = if selected {
        p.primary
    } else if enabled && resp.is_pointer_button_down_on() {
        ui.visuals().widgets.active.weak_bg_fill
    } else if enabled && resp.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        p.control
    };
    let border = if selected {
        p.primary
    } else if enabled && resp.has_focus() {
        p.focus
    } else {
        p.control_border
    };
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        fill,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let fg = if selected {
        p.primary_text
    } else if enabled {
        p.text
    } else {
        p.tertiary
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        theme::semibold(theme::CONTROL_LABEL),
        fg,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - 8.0).max(0.0));
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    resp
}

/// Paint a rounded swatch with clean corners, splitting vertically to show alpha when
/// `c.a < 255`.
pub(super) fn paint_swatch(
    painter: &egui::Painter,
    rect: egui::Rect,
    c: Color,
    radius: f32,
    border: egui::Color32,
) {
    let r = radius.round().clamp(0.0, 255.0) as u8;
    if c.a == 255 {
        painter.rect_filled(rect, r, c32(c));
    } else {
        let mid = rect.center().x;
        let left = egui::Rect::from_min_max(rect.min, egui::pos2(mid, rect.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(mid, rect.min.y), rect.max);
        let left_r = egui::CornerRadius {
            nw: r,
            sw: r,
            ne: 0,
            se: 0,
        };
        let right_r = egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: r,
            se: r,
        };
        painter.rect_filled(left, left_r, egui::Color32::from_rgb(c.r, c.g, c.b));
        painter.rect_filled(right, right_r, egui::Color32::from_gray(160));
        painter.rect_filled(right, right_r, c32(c));
    }
    painter.rect_stroke(
        rect,
        r,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
}

/// Single-field color swatch and editable hex value (`#RRGGBB`) with a picker popup.
#[allow(clippy::too_many_arguments)]
fn rgb_color_field(
    ui: &mut Ui,
    ed: &mut Editor,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    c: Color,
    width: f32,
    tip: &str,
    allow_alpha: bool,
) -> Option<Color> {
    let mut out = None;
    let p = theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, FIELD_H), egui::Sense::hover());
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        p.control,
        egui::Stroke::new(1.0, p.control_border),
        egui::StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(6.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 6.0;
    child.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT;
    child.visuals_mut().text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
    child.visuals_mut().selection.stroke = egui::Stroke::NONE;
    let (sw, resp) = child.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
    paint_swatch(child.painter(), sw, c, 2.0, p.control_border);
    let resp = resp.on_hover_text(tip);
    super::dropdown::Dropdown::new(&resp)
        .auto_width()
        .close_on_click_outside()
        .show_custom(ui, |ui| {
            let mut cc = c32(c);
            let alpha = if allow_alpha {
                egui::color_picker::Alpha::OnlyBlend
            } else {
                egui::color_picker::Alpha::Opaque
            };
            if egui::color_picker::color_picker_color32(ui, &mut cc, alpha) && from32(cc) != c {
                out = Some(from32(cc));
            }
            if ui.input(|i| i.pointer.any_released()) {
                ed.history.seal();
            }
        });
    let id = egui::Id::new(id_salt);
    let hex = format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b);
    let mut buf = if child.memory(|m| m.has_focus(id)) {
        child
            .data_mut(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| hex.clone())
    } else {
        hex
    };
    let r = child.add(
        egui::TextEdit::singleline(&mut buf)
            .id(id)
            .frame(egui::Frame::NONE)
            .char_limit(9)
            .font(egui::TextStyle::Monospace)
            .vertical_align(egui::Align::Center)
            .min_size(egui::vec2(child.available_width(), FIELD_H))
            .desired_width(child.available_width()),
    );
    if r.has_focus() {
        child.data_mut(|d| d.insert_temp(id, buf.clone()));
        ui.painter().rect_stroke(
            rect,
            theme::CONTROL_RADIUS,
            egui::Stroke::new(1.0, p.focus),
            egui::StrokeKind::Inside,
        );
    } else {
        child.data_mut(|d| d.remove::<String>(id));
    }
    let typed = buf.trim().trim_start_matches('#');
    if r.lost_focus()
        && let Some(mut nc) = Color::from_hex(&format!("#{typed}"))
    {
        if typed.len() == 6 || !allow_alpha {
            nc.a = if allow_alpha { c.a } else { 255 };
        }
        if nc != c {
            out = Some(nc);
        }
    }
    out
}

/// The width of the opacity field that ends a color row.
const ALPHA_W: f32 = 54.0;

/// Paint types a fill's swatch popup can switch between, as Figma's picker does.
const PAINT_KINDS: [(u8, &str); 4] = [(0, "Solid"), (1, "Linear"), (2, "Radial"), (3, "Image")];

/// What a color row changed.
#[derive(Default)]
pub(super) struct ColorEdit {
    pub color: Option<Color>,
    /// A paint type picked in the swatch popup (fills only).
    pub kind: Option<u8>,
}

/// A color row as in Figma: one field with a swatch and an editable hex value, then the
/// color's opacity in percent. `width` covers both. The swatch opens a picker; for fills
/// (`kind` set) the picker starts with the paint types.
pub(super) fn color_chip(
    ui: &mut Ui,
    ed: &mut Editor,
    c: Color,
    width: f32,
    kind: Option<u8>,
) -> ColorEdit {
    color_chip_with(ui, ed, c, width, kind, ChipMixed::default())
}

/// Which parts of a color row differ across the selection.
#[derive(Clone, Copy, Default)]
pub(super) struct ChipMixed {
    /// The color: a "Mixed" swatch and an empty hex field.
    pub color: bool,
    /// The opacity field.
    pub alpha: bool,
}

/// [`color_chip`] for a selection whose colors may differ.
pub(super) fn color_chip_with(
    ui: &mut Ui,
    ed: &mut Editor,
    c: Color,
    width: f32,
    kind: Option<u8>,
    mix: ChipMixed,
) -> ColorEdit {
    let mut out = ColorEdit::default();
    ui.allocate_ui_with_layout(
        egui::vec2(width, FIELD_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let hex_w = (width - ALPHA_W - GAP).max(48.0);
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(hex_w, FIELD_H), egui::Sense::hover());
            let p = theme::pal(ui);
            ui.painter().rect(
                rect,
                theme::CONTROL_RADIUS,
                p.control,
                egui::Stroke::new(1.0, p.control_border),
                egui::StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(egui::vec2(6.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 6.0;
            child.visuals_mut().extreme_bg_color = egui::Color32::TRANSPARENT;
            child.visuals_mut().text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
            child.visuals_mut().selection.stroke = egui::Stroke::NONE;
            let (sw, resp) =
                child.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
            if mix.color {
                // A split swatch: two grays with a slash, since there is no single color to show.
                child.painter().rect_filled(sw, 2.0, p.control_border);
                child.painter().line_segment(
                    [sw.left_bottom(), sw.right_top()],
                    egui::Stroke::new(1.5, p.secondary),
                );
                child.painter().rect_stroke(
                    sw,
                    2.0,
                    egui::Stroke::new(1.0, p.control_border),
                    egui::StrokeKind::Inside,
                );
            } else {
                paint_swatch(child.painter(), sw, c, 2.0, p.control_border);
            }
            let resp = resp.on_hover_text("Edit color");
            super::dropdown::Dropdown::new(&resp)
                .auto_width()
                .close_on_click_outside()
                .show_custom(ui, |ui| {
                    if let Some(k) = kind {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (v, l) in PAINT_KINDS {
                                let selected = k == v;
                                let btn = egui::Button::new(
                                    RichText::new(l).size(theme::BODY).color(p.text),
                                )
                                .corner_radius(theme::MENU_ITEM_RADIUS)
                                .fill(if selected {
                                    p.selected
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .stroke(egui::Stroke::NONE);
                                if ui.add(btn).clicked() && k != v {
                                    out.kind = Some(v);
                                }
                            }
                        });
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width().max(24.0), 5.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().hline(
                            r.x_range(),
                            r.center().y,
                            egui::Stroke::new(1.0, p.separator),
                        );
                    }
                    let mut cc = c32(c);
                    if egui::color_picker::color_picker_color32(
                        ui,
                        &mut cc,
                        egui::color_picker::Alpha::OnlyBlend,
                    ) && from32(cc) != c
                    {
                        out.color = Some(from32(cc));
                    }
                    if ui.input(|i| i.pointer.any_released()) {
                        ed.history.seal();
                    }
                });
            // The hex text keeps what is typed while focused and applies it on Enter or blur.
            let id = child.auto_id_with("hex");
            // RGB only: the opacity field beside it shows the alpha.
            let hex = if mix.color {
                String::new()
            } else {
                format!("{:02X}{:02X}{:02X}", c.r, c.g, c.b)
            };
            let mut buf = if child.memory(|m| m.has_focus(id)) {
                child
                    .data_mut(|d| d.get_temp::<String>(id))
                    .unwrap_or_else(|| hex.clone())
            } else {
                hex
            };
            let r = child.add(
                egui::TextEdit::singleline(&mut buf)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .char_limit(9)
                    .hint_text(RichText::new("Mixed").color(p.secondary))
                    .vertical_align(egui::Align::Center)
                    .min_size(egui::vec2(child.available_width(), FIELD_H))
                    .desired_width(child.available_width()),
            );
            if r.has_focus() {
                child.data_mut(|d| d.insert_temp(id, buf.clone()));
                ui.painter().rect_stroke(
                    rect,
                    theme::CONTROL_RADIUS,
                    egui::Stroke::new(1.0, p.focus),
                    egui::StrokeKind::Inside,
                );
            }
            let typed = buf.trim().trim_start_matches('#');
            if r.lost_focus()
                && let Some(mut nc) = Color::from_hex(&format!("#{typed}"))
            {
                if typed.len() == 6 {
                    nc.a = c.a;
                }
                if nc != c {
                    out.color = Some(nc);
                }
            }
            let alpha = c.a as f64 / 255.0 * 100.0;
            let mode = NumMode {
                mixed: mix.alpha,
                ..Default::default()
            };
            if let Some(v) = num_input_with(
                ui,
                ed,
                "",
                "%",
                mode,
                alpha.round(),
                1.0,
                0.0..=100.0,
                ALPHA_W,
            ) {
                let mut nc = out.color.unwrap_or(c);
                nc.a = (v / 100.0 * 255.0).round() as u8;
                out.color = Some(nc);
            }
        },
    );
    out
}

pub(super) fn combo<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    current: T,
    options: &[(T, &str)],
    width: f32,
) -> Option<T> {
    combo_mixed(ui, id, current, options, width, false)
}

/// [`combo`] that reads "Mixed" when the selection differs. Picking any option sets every
/// layer, even the one that equals the first layer's value.
pub(super) fn combo_mixed<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    current: T,
    options: &[(T, &str)],
    width: f32,
    mixed: bool,
) -> Option<T> {
    let mut picked = None;
    let label = if mixed {
        "Mixed"
    } else {
        options
            .iter()
            .find(|(o, _)| *o == current)
            .map_or("—", |(_, l)| *l)
    };
    ui.push_id(id, |ui| {
        let popup_id = ui.id().with("popup");
        let resp = dropdown_button(ui, popup_id, label, mixed, width);
        super::dropdown::Dropdown::new(&resp)
            .id(popup_id)
            .min_width(width)
            .show(ui, |m| {
                for (o, l) in options {
                    if m.option(!mixed && *o == current, l) && (mixed || *o != current) {
                        picked = Some(*o);
                    }
                }
            });
    });
    picked
}

pub(super) fn separator(ui: &mut Ui) {
    ui.add_space(4.0);
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        r.x_range(),
        r.center().y,
        egui::Stroke::new(1.0, theme::pal(ui).separator),
    );
    ui.add_space(4.0);
}

fn icon_btn(ui: &mut Ui, icon: theme::Icon, on: bool, tip: &str) -> bool {
    theme::icon_button(ui, icon, FIELD_H, on)
        .on_hover_text(tip)
        .clicked()
}

fn icon_btn_sized(ui: &mut Ui, icon: theme::Icon, on: bool, tip: &str, size: egui::Vec2) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = theme::pal(ui);
        let enabled = ui.is_enabled();
        let fill = if on {
            p.primary
        } else if resp.is_pointer_button_down_on() {
            p.pressed
        } else if resp.hovered() && enabled {
            p.hover
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, theme::CONTROL_RADIUS, fill);
        let color = if on {
            p.primary_text
        } else if !enabled {
            p.tertiary
        } else if resp.hovered() {
            p.text
        } else {
            p.icon
        };
        let glyph = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(14.0));
        theme::paint_icon(ui.painter(), glyph, icon, color);
    }
    resp.on_hover_text(tip).clicked()
}

fn segmented_icons(ui: &mut Ui, width: f32, items: &[(theme::Icon, bool, &str)]) -> Option<usize> {
    let p = theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, FIELD_H), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, theme::TRACK_RADIUS, p.control);
    let inside = rect.shrink(theme::TAB_INSET);
    let seg_w = inside.width() / items.len().max(1) as f32;
    let mut clicked = None;
    for (i, (icon, on, tip)) in items.iter().enumerate() {
        let cell = egui::Rect::from_min_size(
            inside.min + egui::vec2(seg_w * i as f32, 0.0),
            egui::vec2(seg_w, inside.height()),
        );
        let resp = ui
            .interact(cell, ui.auto_id_with(("seg-icon", i)), egui::Sense::click())
            .on_hover_text(*tip);
        if *on {
            let thumb = cell.shrink(1.0);
            ui.painter()
                .rect_filled(thumb, theme::THUMB_RADIUS, p.inspector);
            ui.painter().rect_stroke(
                thumb,
                theme::THUMB_RADIUS,
                egui::Stroke::new(1.0, p.control_border),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(cell.shrink(1.0), theme::THUMB_RADIUS, p.hover);
        }
        let fg = if *on || resp.hovered() {
            p.text
        } else {
            p.icon_muted
        };
        theme::paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(cell.center(), egui::Vec2::splat(14.0)),
            *icon,
            fg,
        );
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

pub(super) fn tokens_panel(ui: &mut Ui, ed: &mut Editor) {
    egui::ScrollArea::vertical()
        .id_salt("workspace-tokens")
        .auto_shrink(false)
        .show(ui, |ui| {
            let spacing = ui.spacing_mut();
            spacing.item_spacing = egui::vec2(GAP, 6.0);
            spacing.interact_size.y = FIELD_H;
            tokens::section(ui, ed);
        });
}

pub fn panel(ui: &mut Ui, ed: &mut Editor, st: &mut UiState) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let spacing = ui.spacing_mut();
            spacing.item_spacing = egui::vec2(GAP, 6.0);
            spacing.interact_size.y = FIELD_H;
            spacing.button_padding = FIELD_PADDING.sum() * 0.5;
            let ids = ed.top_selection();
            if ids.is_empty() {
                page_section(ui, ed, st.uses_light_canvas(ui.ctx()));
                separator(ui);
                nothing_selected(ui, ed);
                separator(ui);
                tokens::section(ui, ed);
                separator(ui);
                export_section(ui, ed, st);
                return;
            }
            let first = ed.doc.get(ids[0]).cloned().unwrap();
            // Section order follows Figma's UI3 Design panel: header, Position, Layout
            // (auto layout included), Typography, Appearance, Fill, Stroke, then the tool-specific
            // sections and Export.
            header(ui, ed, &ids, &first);
            if ids.len() == 1 {
                super::prototype::section(ui, ed, first.id, &mut st.prototype_state);
            }
            separator(ui);
            position(ui, ed, &ids, &first);
            separator(ui);
            layout_section(ui, ed, &ids, &first);
            if matches!(first.kind, NodeKind::Text { .. }) {
                separator(ui);
                text_section(ui, ed, &ids, &first);
            }
            separator(ui);
            appearance(ui, ed, &ids, &first);
            let is_area = crate::render::draw::is_area(&first)
                && !matches!(first.kind, NodeKind::Stroke { .. });
            let is_text = matches!(first.kind, NodeKind::Text { .. });
            let is_group = matches!(first.kind, NodeKind::Group);
            if is_area {
                separator(ui);
                fills(ui, ed, &ids, &first);
            }
            if !matches!(
                first.kind,
                NodeKind::Text { .. } | NodeKind::Stroke { .. } | NodeKind::Group
            ) {
                separator(ui);
                stroke(ui, ed, &ids, &first);
            }
            if is_text {
                separator(ui);
                effects::text_stroke_section(ui, ed, &ids, &first);
            }
            // Outer shadow and filters stay visible; less-used sections appear when active or
            // when added from the More menu below.
            if is_area || is_text || is_group {
                separator(ui);
                shadow_section(ui, ed, &ids, &first, false);
            }
            separator(ui);
            filters::section(ui, ed, &ids, &first);
            if matches!(first.kind, NodeKind::Connector { .. }) {
                separator(ui);
                arrow_section(ui, ed, &ids, &first);
            }
            if matches!(first.kind, NodeKind::Sticky { .. }) {
                separator(ui);
                sticky_section(ui, ed, &ids, &first);
            }
            let can_outline = is_area;
            let show_outline = can_outline
                && (first.style.outline.is_some() || mixed(ed, &ids, |n| n.style.outline));
            let can_inner = is_area || is_text || is_group;
            let show_inner = can_inner
                && (first.style.shadows.iter().any(|s| s.inset)
                    || mixed(ed, &ids, |n| {
                        n.style
                            .shadows
                            .iter()
                            .copied()
                            .filter(|s| s.inset)
                            .collect::<Vec<_>>()
                    }));
            let can_sketch = !matches!(
                first.kind,
                NodeKind::Text { .. }
                    | NodeKind::Stroke { .. }
                    | NodeKind::Group
                    | NodeKind::Sticky { .. }
            );
            let show_sketch = can_sketch
                && (first.style.rough.is_some() || mixed(ed, &ids, |n| n.style.rough.is_some()));
            let can_guides = first.is_frame();
            let show_guides = can_guides
                && (!first.style.guides.is_empty() || mixed(ed, &ids, |n| n.style.guides.clone()));
            if show_outline {
                separator(ui);
                outline_section(ui, ed, &ids, &first);
            }
            if show_inner {
                separator(ui);
                shadow_section(ui, ed, &ids, &first, true);
            }
            if show_sketch {
                separator(ui);
                sketch_section(ui, ed, &ids, &first);
            }
            other_styles::section(ui, ed, &ids, &first);
            if show_guides {
                separator(ui);
                guides::section(ui, ed, &ids, &first);
            }
            let more_outline = can_outline && !show_outline;
            let more_inner = can_inner && !show_inner;
            let more_sketch = can_sketch && !show_sketch;
            let more_guides = can_guides && !show_guides;
            if more_outline || more_inner || more_sketch || more_guides {
                separator(ui);
                more_effects_row(
                    ui,
                    ed,
                    &ids,
                    more_outline,
                    more_inner,
                    more_sketch,
                    more_guides,
                );
            }
            separator(ui);
            let reveal = std::mem::take(&mut st.reveal_export);
            if reveal {
                ui.scroll_to_rect(
                    egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(ui.available_width(), FIELD_H),
                    ),
                    Some(egui::Align::TOP),
                );
            }
            let summary = export_summary(&st.export);
            collapsible_section(
                ui,
                "selected-export",
                "Export",
                false,
                reveal,
                Some(&summary),
                |ui| export_body(ui, ed, st),
            );
            // Video export of the selected layer, as in Paper's panel after Export.
            separator(ui);
            super::video::video_section(ui, ed, st);
        });
}

fn more_effects_row(
    ui: &mut Ui,
    ed: &mut Editor,
    ids: &[NodeId],
    outline: bool,
    inner_shadow: bool,
    hand_drawn: bool,
    guides: bool,
) {
    let popup_id = ui.id().with("more-effects-menu");
    let rect = egui::Rect::from_min_size(
        ui.available_rect_before_wrap().min,
        egui::vec2(ui.available_width(), FIELD_H),
    );
    let row_resp = ui.interact(rect, popup_id.with("row"), egui::Sense::click());
    let mut btn_resp = None;
    ui.horizontal(|ui| {
        ui.set_min_height(FIELD_H);
        let p = theme::pal(ui);
        let g =
            ui.painter()
                .layout_no_wrap("More".to_string(), theme::semibold(theme::BODY), p.text);
        ui.painter().galley(
            egui::pos2(rect.left() + 18.0, rect.center().y - g.size().y * 0.5),
            g,
            p.text,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            btn_resp = Some(
                theme::icon_button(ui, theme::Icon::Plus, FIELD_H, false)
                    .on_hover_text("Add optional styles"),
            );
        });
    });
    let btn_resp = btn_resp.unwrap();
    if row_resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        || btn_resp.clicked()
    {
        egui::Popup::toggle_id(ui.ctx(), popup_id);
    }
    super::dropdown::Dropdown::new(&btn_resp)
        .id(popup_id)
        .auto_width()
        .show(ui, |m| {
            if outline && m.action("Outline") {
                apply(ed, "outline", ids, |n| {
                    n.style.outline = Some(Outline::default());
                });
            }
            if inner_shadow && m.action("Inner shadow") {
                apply(ed, "shadows", ids, |n| {
                    n.style.shadows.insert(
                        0,
                        Shadow {
                            inset: true,
                            y: 2.0,
                            blur: 4.0,
                            ..Shadow::default()
                        },
                    );
                });
            }
            if hand_drawn && m.action("Hand-drawn") {
                apply(ed, "rough", ids, |n| {
                    n.style.rough = Some(crate::model::rough::Rough {
                        seed: (n.id.0 as u32).wrapping_mul(2654435761) | 1,
                        ..crate::model::rough::Rough::default()
                    });
                });
            }
            if guides && m.action("Layout guides") {
                apply(ed, "guides", ids, |n| {
                    n.style.guides.insert(0, crate::model::Guide::default());
                });
            }
        });
}

/// FigJam/Excalidraw-style sticky colours.
pub const STICKY_COLORS: [Color; 6] = [
    Color::rgb(0xff, 0xdf, 0x6b),
    Color::rgb(0xff, 0xb8, 0xa8),
    Color::rgb(0xb5, 0xe6, 0xa2),
    Color::rgb(0xa8, 0xd8, 0xff),
    Color::rgb(0xd7, 0xc2, 0xff),
    Color::rgb(0xe8, 0xe8, 0xec),
];

fn swatches(ui: &mut Ui, current: Color) -> Option<Color> {
    let mut out = None;
    let widths = split_cols::<6>(ui.available_width());
    grid_row(ui, |ui| {
        for (c, w) in STICKY_COLORS.into_iter().zip(widths) {
            let (slot, resp) = ui.allocate_exact_size(egui::vec2(w, FIELD_H), egui::Sense::click());
            let r = slot.shrink2(egui::vec2(0.0, 2.0));
            ui.painter().rect_filled(r, theme::CONTROL_RADIUS, c32(c));
            if c == current {
                ui.painter().rect_stroke(
                    r,
                    theme::CONTROL_RADIUS,
                    egui::Stroke::new(2.0, theme::accent()),
                    egui::StrokeKind::Inside,
                );
            } else {
                ui.painter().rect_stroke(
                    r,
                    theme::CONTROL_RADIUS,
                    egui::Stroke::new(1.0, theme::pal(ui).control_border),
                    egui::StrokeKind::Inside,
                );
            }
            if resp.clicked() {
                out = Some(c);
            }
        }
    });
    out
}

fn sticky_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    accordion_section(
        ui,
        "selected-sticky",
        "Sticky note",
        true,
        false,
        None,
        |_| {},
        |ui| {
            let cur = first.style.fill().unwrap_or(STICKY_COLORS[0]);
            if let Some(c) = swatches(ui, cur) {
                apply_unlinking(ed, "fill", ids, &["background"], |n| {
                    n.style.set_fill(Some(c))
                });
                ed.sticky_color = c;
            }
            if let NodeKind::Sticky { font_size, .. } = first.kind {
                row(ui, "Font size", |ui| {
                    let w = ui.available_width();
                    if let Some(v) = num_field(ui, ed, "", font_size, 0.5, 8.0..=200.0, w) {
                        apply_unlinking(ed, "font size", ids, &["fontSize"], |n| {
                            if let NodeKind::Sticky { font_size, .. } = &mut n.kind {
                                *font_size = v;
                            }
                        });
                    }
                });
            }
        },
    );
}

fn arrow_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    use crate::model::{Head, Route};
    let NodeKind::Connector {
        route,
        start_head,
        end_head,
        start,
        end,
        ..
    } = &first.kind
    else {
        return;
    };
    accordion_section(
        ui,
        "selected-arrow",
        "Arrow",
        true,
        false,
        None,
        |_| {},
        |ui| {
            let routes = [
                (Route::Straight, "Straight"),
                (Route::Curved, "Curved"),
                (Route::Elbow, "Elbow"),
            ];
            row(ui, "Type", |ui| {
                let w = ui.available_width();
                if let Some(v) = combo(ui, "route", *route, &routes, w) {
                    apply(ed, "route", ids, |n| {
                        if let NodeKind::Connector { route, points, .. } = &mut n.kind {
                            *route = v;
                            if v != Route::Elbow && points.len() > 2 && v == Route::Straight {
                                let (a, b) = (points[0], *points.last().unwrap());
                                *points = vec![a, b];
                            }
                        }
                    });
                    ed.arrow_route = v;
                    // Re-route through the binding logic.
                    ed.begin("Change route");
                    {
                        let mut tx = ed.tx();
                        for id in ids {
                            crate::editor::whiteboard::update_connector(&mut tx, *id);
                        }
                    }
                    ed.commit();
                }
            });
            let heads: Vec<(Head, &str)> = Head::ALL.iter().map(|h| (*h, h.label())).collect();
            row(ui, "Heads", |ui| {
                let [w1, w2] = split_cols::<2>(ui.available_width());
                if let Some(v) = combo(ui, "h-start", *start_head, &heads, w1) {
                    apply(ed, "heads", ids, |n| {
                        if let NodeKind::Connector { start_head, .. } = &mut n.kind {
                            *start_head = v;
                        }
                    });
                }
                if let Some(v) = combo(ui, "h-end", *end_head, &heads, w2) {
                    apply(ed, "heads", ids, |n| {
                        if let NodeKind::Connector { end_head, .. } = &mut n.kind {
                            *end_head = v;
                        }
                    });
                }
            });
            let bound = |b: &Option<crate::model::Binding>| {
                b.and_then(|b| ed.doc.get(b.node).map(|n| n.name.clone()))
                    .unwrap_or_else(|| "—".into())
            };
            ui.label(
                RichText::new(format!("Connects {} → {}", bound(start), bound(end)))
                    .size(theme::SECONDARY)
                    .color(theme::pal(ui).secondary),
            );
        },
    );
}

fn sketch_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    use crate::model::rough::{FillStyle, Rough};
    let Some(r) = first.style.rough else {
        accordion_section(
            ui,
            "selected-sketch",
            "Hand-drawn",
            true,
            false,
            None,
            |ui| {
                ui.add_space(5.0);
                let mut on = false;
                if ui
                    .checkbox(&mut on, "")
                    .on_hover_text("Sketchy rough.js-style lines (⌘⌥H)")
                    .changed()
                {
                    ed.toggle_sketch();
                }
            },
            |_| {},
        );
        return;
    };
    let id = ui.id().with(("inspector-fold", "selected-sketch"));
    let mut toggle = false;
    let (_, open) = accordion_header(ui, id, "Hand-drawn", false, true, false, None, |ui| {
        ui.add_space(5.0);
        let mut on = true;
        if ui
            .checkbox(&mut on, "")
            .on_hover_text("Sketchy rough.js-style lines (⌘⌥H)")
            .changed()
        {
            toggle = true;
        }
    });
    if toggle {
        ed.toggle_sketch();
    }
    animated_body(ui, id, open, |ui| {
        let levels = [(0u8, "Architect"), (1, "Artist"), (2, "Cartoonist")];
        let cur = r.roughness.round().clamp(0.0, 2.0) as u8;
        row(ui, "Sloppiness", |ui| {
            let w = ui.available_width();
            if let Some(v) = combo(ui, "rough", cur, &levels, w) {
                apply(ed, "rough", ids, |n| {
                    if let Some(r) = &mut n.style.rough {
                        r.roughness = v as f64;
                    }
                });
            }
        });
        let fills: Vec<(FillStyle, &str)> =
            FillStyle::ALL.iter().map(|f| (*f, f.label())).collect();
        row(ui, "Fill style", |ui| {
            let w = ui.available_width();
            if let Some(v) = combo(ui, "fillstyle", r.fill_style, &fills, w) {
                apply(ed, "rough", ids, |n| {
                    if let Some(r) = &mut n.style.rough {
                        r.fill_style = v;
                    }
                });
            }
        });
        if action_button(ui, "New wobble", ui.available_width())
            .on_hover_text("Re-roll the random seed")
            .clicked()
        {
            apply(ed, "rough", ids, |n| {
                if let Some(r) = &mut n.style.rough {
                    *r = Rough {
                        seed: r.seed.wrapping_mul(1103515245).wrapping_add(12345) | 1,
                        ..*r
                    };
                }
            });
        }
    });
}

fn export_summary(spec: &crate::io::export::Spec) -> String {
    use crate::io::export::Format;
    match spec.format {
        Format::Png => format!("PNG · {}x", spec.scale as u8),
        Format::Svg => "SVG".into(),
        Format::Pdf => "PDF".into(),
    }
}

/// Export settings and button, like Figma's Export section.
fn export_section(ui: &mut Ui, ed: &mut Editor, st: &mut UiState) {
    let reveal = std::mem::take(&mut st.reveal_export);
    if reveal {
        ui.scroll_to_rect(
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), FIELD_H)),
            Some(egui::Align::TOP),
        );
    }
    let summary = export_summary(&st.export);
    accordion_section(
        ui,
        "empty-export",
        "Export",
        true,
        reveal,
        Some(&summary),
        |_| {},
        |ui| export_body(ui, ed, st),
    );
}

fn export_body(ui: &mut Ui, ed: &mut Editor, st: &mut UiState) {
    use crate::io::export::{Format, Scope};
    let spec = &mut st.export;
    row(ui, "Format", |ui| {
        let fmts: Vec<(Format, &str)> = Format::ALL
            .iter()
            .map(|f| {
                (
                    *f,
                    match f {
                        Format::Png => "PNG",
                        Format::Svg => "SVG",
                        Format::Pdf => "PDF",
                    },
                )
            })
            .collect();
        if spec.format == Format::Png {
            let [w1, w2] = split_cols::<2>(ui.available_width());
            if let Some(v) = combo(ui, "exp-format", spec.format, &fmts, w1) {
                spec.format = v;
            }
            let scales = [(1u8, "1x"), (2, "2x"), (3, "3x"), (4, "4x")];
            if let Some(v) = combo(ui, "exp-scale", spec.scale as u8, &scales, w2) {
                spec.scale = v as f64;
            }
        } else {
            let w = ui.available_width();
            if let Some(v) = combo(ui, "exp-format", spec.format, &fmts, w) {
                spec.format = v;
            }
        }
    });
    let scopes: Vec<(Scope, &str)> = Scope::ALL.iter().map(|s| (*s, s.label())).collect();
    row(ui, "Scope", |ui| {
        let w = ui.available_width();
        if let Some(v) = combo(ui, "exp-scope", spec.scope, &scopes, w) {
            spec.scope = v;
        }
    });
    if spec.format != Format::Svg || spec.transparent {
        ui.checkbox(&mut spec.transparent, "Transparent background");
    }
    let what = match (spec.scope, ed.top_selection().len()) {
        (Scope::Selection, 0) => format!("page “{}”", ed.page_name()),
        (Scope::Selection, 1) => ed
            .doc
            .get(ed.top_selection()[0])
            .map_or("selection".into(), |n| format!("“{}”", n.name)),
        (Scope::Selection, n) => format!("{n} layers"),
        (Scope::Frames, _) => "each frame".into(),
        (Scope::Page, _) => format!("page “{}”", ed.page_name()),
        (Scope::AllPages, _) => format!("{} pages", ed.pages.len()),
    };
    if action_button(ui, format!("Export {what}…"), ui.available_width()).clicked() {
        ed.requests.push(AppRequest::Export(*spec));
    }
    grid_row(ui, |ui| {
        let [w1, w2] = split_cols::<2>(ui.available_width());
        if action_button(ui, "Copy as PNG", w1).clicked() {
            ed.run(crate::editor::shortcuts::Action::CopyAsPng);
        }
        if action_button(ui, "Copy as SVG", w2).clicked() {
            ed.run(crate::editor::shortcuts::Action::CopyAsSvg);
        }
    });
}

fn nothing_selected(ui: &mut Ui, ed: &mut Editor) {
    accordion_section(
        ui,
        "empty-new-shapes",
        "New shapes",
        true,
        false,
        None,
        |_| {},
        |ui| {
            let mut sketch = ed.sketch.is_some();
            if ui.checkbox(&mut sketch, "Hand-drawn style").changed() {
                ed.toggle_sketch();
            }
            let routes = [
                (crate::model::Route::Straight, "Straight"),
                (crate::model::Route::Curved, "Curved"),
                (crate::model::Route::Elbow, "Elbow"),
            ];
            row(ui, "Arrows", |ui| {
                let w = ui.available_width();
                if let Some(v) = combo(ui, "new-route", ed.arrow_route, &routes, w) {
                    ed.arrow_route = v;
                }
            });
            row(ui, "Sticky", |ui| {
                if let Some(c) = swatches(ui, ed.sticky_color) {
                    ed.sticky_color = c;
                }
            });
        },
    );
    separator(ui);
    accordion_section(
        ui,
        "empty-pencil",
        "Pencil",
        true,
        false,
        None,
        |_| {},
        |ui| {
            row(ui, "Width", |ui| {
                let mut width = ed.ink_width;
                compact_slider(ui, ed, "Width", &mut width, 0.5..=24.0, 0.1);
                ed.ink_width = width;
            });
            row(ui, "Smoothing", |ui| {
                let mut smoothing = ed.ink_smoothing;
                compact_slider(ui, ed, "Smoothing", &mut smoothing, 0.0..=1.0, 0.01);
                ed.ink_smoothing = smoothing;
            });
            row(ui, "Color", |ui| {
                let tip = if ed.ink_color == Color::INK {
                    "Default ink. It shows light on dark canvases."
                } else {
                    "Pencil ink color"
                };
                let w = ui.available_width();
                if let Some(c) =
                    rgb_color_field(ui, ed, "pencil-ink-hex", ed.ink_color, w, tip, true)
                {
                    ed.ink_color = c;
                }
            });
        },
    );
}

fn compact_slider(
    ui: &mut Ui,
    ed: &mut Editor,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
) {
    const THUMB: egui::Vec2 = egui::vec2(14.0, 10.0);
    let p = theme::pal(ui);
    let track_w = (ui.available_width() - SLIDER_VAL_W - GAP).max(40.0);
    let response = ui
        .scope(|ui| {
            let style = ui.style_mut();
            style.spacing.slider_width = track_w;
            style.spacing.slider_rail_height = 0.0;
            for visuals in [
                &mut style.visuals.widgets.inactive,
                &mut style.visuals.widgets.hovered,
                &mut style.visuals.widgets.active,
            ] {
                visuals.bg_fill = egui::Color32::TRANSPARENT;
                visuals.fg_stroke = egui::Stroke::NONE;
            }
            ui.add_sized(
                egui::vec2(track_w, FIELD_H),
                egui::Slider::new(value, range.clone())
                    .show_value(false)
                    .trailing_fill(false)
                    .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.0 }),
            )
        })
        .inner;
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), *value, label));
    let inset = THUMB.x * 0.5;
    let left = egui::pos2(response.rect.left() + inset, response.rect.center().y);
    let right = egui::pos2(
        (response.rect.right() - inset).max(left.x),
        response.rect.center().y,
    );
    let progress = ((*value - range.start()) / (range.end() - range.start())) as f32;
    let center = left.lerp(right, progress.clamp(0.0, 1.0));
    let painter = ui.painter();
    painter.line_segment([left, right], egui::Stroke::new(2.0, p.control_border));
    painter.line_segment([left, center], egui::Stroke::new(2.0, p.primary));
    painter.rect_filled(
        egui::Rect::from_center_size(center, THUMB),
        2.0,
        if response.has_focus() || response.dragged() {
            p.text
        } else {
            p.icon
        },
    );
    if let Some(v) = num_input(ui, ed, "", "", *value, speed, range, SLIDER_VAL_W) {
        *value = v;
    }
}

/// What a click on empty canvas shows: the page's name and canvas color.
fn page_section(ui: &mut Ui, ed: &mut Editor, light_canvas: bool) {
    let count = format!("{} layers", ed.doc.nodes.len());
    accordion_section(
        ui,
        "empty-page",
        "Page",
        true,
        false,
        None,
        |ui| {
            ui.label(
                RichText::new(&count)
                    .size(theme::SECONDARY)
                    .color(theme::pal(ui).secondary),
            );
        },
        |ui| {
            row(ui, "Name", |ui| {
                let mut name = ed.page_name().to_string();
                let w = ui.available_width();
                let r = text_input(
                    ui,
                    "page-name",
                    &mut name,
                    "Page name",
                    w,
                    false,
                    egui::Align::Min,
                );
                if r.changed() {
                    let i = ed.active_page;
                    ed.rename_page(i, &name);
                }
                seal_on_release(ed, &r);
            });
            row(ui, "Color", |ui| {
                let (shown, _) =
                    crate::render::scene::canvas_colors(ed.doc.background, light_canvas);
                let has_override = ed.doc.background.is_some();
                let reset_w = 52.0;
                let color_w = if has_override {
                    (ui.available_width() - reset_w - GAP).max(60.0)
                } else {
                    ui.available_width()
                };
                if let Some(c) = rgb_color_field(
                    ui,
                    ed,
                    "page-color-hex",
                    shown,
                    color_w,
                    "Canvas color for this page",
                    false,
                ) {
                    ed.set_page_background(Some(Color::rgb(c.r, c.g, c.b)));
                }
                if has_override
                    && action_button(ui, "Reset", reset_w)
                        .on_hover_text("Follow the app's canvas color")
                        .clicked()
                {
                    ed.set_page_background(None);
                    ed.history.seal();
                }
            });
        },
    );
}

fn header(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let header_btn = |ui: &mut Ui, label: &str| {
        ui.add(egui::Button::new(label).min_size(egui::vec2(0.0, FIELD_H)))
    };
    if ids.len() > 1 {
        ui.label(title_text(format!("{} layers", ids.len())));
        ui.horizontal_wrapped(|ui| {
            for op in [
                BoolOp::Union,
                BoolOp::Subtract,
                BoolOp::Intersect,
                BoolOp::Exclude,
            ] {
                if header_btn(ui, op.label()).clicked() {
                    ed.boolean(op);
                }
            }
        });
        grid_row(ui, |ui| {
            let [w1, w2, w3] = split_cols::<3>(ui.available_width());
            if action_button(ui, "Group", w1).clicked() {
                ed.group_selection();
            }
            if action_button(ui, "Frame", w2).clicked() {
                ed.run(crate::editor::shortcuts::Action::WrapInFrame);
            }
            if action_button(ui, "Component", w3).clicked() {
                ed.create_component();
            }
        });
        return;
    }
    let kind = if first.component {
        "Component"
    } else if ed.is_instance_root(first.id) {
        "Instance"
    } else {
        first.kind.type_name()
    };
    ui.label(title_text(format!("{kind} · {}", first.name)));
    ui.horizontal_wrapped(|ui| {
        if first.component {
            if header_btn(ui, "Create instance").clicked() {
                ed.instance_of_selection();
            }
        } else if ed.is_instance_root(first.id) {
            if header_btn(ui, "Go to main").clicked() {
                ed.go_to_main();
            }
            if header_btn(ui, "Detach").clicked() {
                ed.detach_instance();
            }
        } else if (first.is_frame() || first.is_group())
            && header_btn(ui, "Create component").clicked()
        {
            ed.create_component();
        }
        if first.instance.is_some()
            && first
                .instance
                .as_ref()
                .is_some_and(|l| !l.overrides.is_empty())
            && header_btn(ui, "Reset overrides").clicked()
        {
            ed.reset_overrides();
        }
        if first.is_container() && !first.children.is_empty() && header_btn(ui, "Ungroup").clicked()
        {
            ed.ungroup_selection();
        }
        if !first.is_container()
            && !matches!(first.kind, NodeKind::Path { .. })
            && header_btn(ui, "Flatten").clicked()
        {
            ed.flatten_selection();
        }
        if matches!(first.kind, NodeKind::Path { .. }) && header_btn(ui, "Edit points").clicked() {
            ed.start_path_edit(first.id);
        }
    });
    if let Some(l) = &first.instance
        && !l.overrides.is_empty()
    {
        ui.label(
            RichText::new(format!("Overrides: {}", l.overrides.join(", ")))
                .size(theme::SECONDARY)
                .color(theme::pal(ui).secondary),
        );
    }
}

fn align_row(ui: &mut Ui, ed: &mut Editor) {
    use theme::Icon as I;
    let total = ui.available_width();
    let usable = (total - (8.0 * GAP + 1.0)).max(8.0 * 16.0).floor() as i32;
    let base = usable / 8;
    let rem = usable % 8;
    let mut idx = 0usize;
    let mut next_w = || {
        let w = (base + i32::from((idx as i32) < rem)) as f32;
        idx += 1;
        w
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let group = [
            (I::AlignLeft, 0, 0.0, "Align left (⌥A)"),
            (I::AlignHCenter, 0, 0.5, "Align horizontal centers (⌥H)"),
            (I::AlignRight, 0, 1.0, "Align right (⌥D)"),
            (I::AlignTop, 1, 0.0, "Align top (⌥W)"),
            (I::AlignVCenter, 1, 0.5, "Align vertical centers (⌥V)"),
            (I::AlignBottom, 1, 1.0, "Align bottom (⌥S)"),
        ];
        for (i, (icon, axis, to, tip)) in group.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(GAP);
            }
            if icon_btn_sized(ui, icon, false, tip, egui::vec2(next_w(), FIELD_H)) {
                ed.align(axis, to);
            }
        }
        let (div, _) =
            ui.allocate_exact_size(egui::vec2(GAP + 1.0 + GAP, FIELD_H), egui::Sense::hover());
        ui.painter().vline(
            div.center().x,
            div.y_range().shrink(6.0),
            egui::Stroke::new(1.0, theme::pal(ui).separator),
        );
        if icon_btn_sized(
            ui,
            I::DistributeH,
            false,
            "Distribute horizontal spacing (⌥⇧H)",
            egui::vec2(next_w(), FIELD_H),
        ) {
            ed.distribute(0);
        }
        ui.add_space(GAP);
        if icon_btn_sized(
            ui,
            I::DistributeV,
            false,
            "Distribute vertical spacing (⌥⇧V)",
            egui::vec2(next_w(), FIELD_H),
        ) {
            ed.distribute(1);
        }
    });
}

/// Position: alignment, X and Y, and the constraints a child of a frame resizes by.
fn position(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    accordion_section(
        ui,
        "selected-position",
        "Position",
        true,
        false,
        None,
        |_| {},
        |ui| {
            align_row(ui, ed);
            if ids.len() == 1 {
                let r = first.rect;
                grid_row(ui, |ui| {
                    let [w1, w2] = split_cols::<2>(ui.available_width());
                    if let Some(v) = num_field(ui, ed, "X", r.x, 1.0, f64::MIN..=f64::MAX, w1) {
                        apply(ed, "x", ids, |n| n.rect.x = v);
                    }
                    if let Some(v) = num_field(ui, ed, "Y", r.y, 1.0, f64::MIN..=f64::MAX, w2) {
                        apply(ed, "y", ids, |n| n.rect.y = v);
                    }
                });
            }
            grid_row(ui, |ui| {
                let [w1, w2] = split_cols::<2>(ui.available_width());
                if let Some(v) = num_input_with(
                    ui,
                    ed,
                    "R",
                    "°",
                    NumMode {
                        mixed: mixed(ed, ids, |n| n.rotation),
                        ..NumMode::default()
                    },
                    first.rotation,
                    1.0,
                    -3600.0..=3600.0,
                    w1,
                ) {
                    let deg = crate::geom::normalize_degrees(v);
                    apply(ed, "rotation", ids, |n| n.rotation = deg);
                }
                let [b1, b2] = split_cols::<2>(w2);
                if action_button(ui, "-90°", b1)
                    .on_hover_text("Rotate 90° counter-clockwise")
                    .clicked()
                {
                    apply(ed, "rotation", ids, |n| {
                        n.rotation = crate::geom::normalize_degrees(n.rotation - 90.0);
                    });
                    ed.history.seal();
                }
                if action_button(ui, "+90°", b2)
                    .on_hover_text("Rotate 90° clockwise")
                    .clicked()
                {
                    apply(ed, "rotation", ids, |n| {
                        n.rotation = crate::geom::normalize_degrees(n.rotation + 90.0);
                    });
                    ed.history.seal();
                }
            });
            let parent = first.parent.and_then(|p| ed.doc.get(p)).cloned();
            let in_auto = parent.as_ref().is_some_and(|p| p.layout.is_some());
            let constrained = parent.as_ref().is_some_and(|p| p.is_frame())
                && (!in_auto || first.layout_child.absolute);
            if constrained {
                let opts_h = [
                    (Constraint::Min, "Left"),
                    (Constraint::Max, "Right"),
                    (Constraint::Stretch, "Left & right"),
                    (Constraint::Center, "Center"),
                    (Constraint::Scale, "Scale"),
                ];
                let opts_v = [
                    (Constraint::Min, "Top"),
                    (Constraint::Max, "Bottom"),
                    (Constraint::Stretch, "Top & bottom"),
                    (Constraint::Center, "Center"),
                    (Constraint::Scale, "Scale"),
                ];
                caption(ui, "Constraints");
                grid_row(ui, |ui| {
                    let [w1, w2] = split_cols::<2>(ui.available_width());
                    if let Some(v) =
                        combo(ui, "con-h", first.layout_child.constraints.h, &opts_h, w1)
                    {
                        apply(ed, "layout", ids, |n| n.layout_child.constraints.h = v);
                    }
                    if let Some(v) =
                        combo(ui, "con-v", first.layout_child.constraints.v, &opts_v, w2)
                    {
                        apply(ed, "layout", ids, |n| n.layout_child.constraints.v = v);
                    }
                });
            }
        },
    );
}

/// A small secondary caption above a row, for controls without room for an inline label.
pub(super) fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(theme::SECONDARY)
            .color(theme::pal(ui).secondary),
    );
}

/// Layout, as in Figma UI3: auto layout (direction, alignment, gap, padding) when the frame
/// has it, then size, resizing, shape parameters and clipping. "+" adds auto layout to any
/// selection (a frame gets it directly; other layers are wrapped in a new frame).
fn layout_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let auto = (ids.len() == 1).then_some(first.layout).flatten();
    let title = if auto.is_some() {
        "Auto layout"
    } else {
        "Layout"
    };
    let id = ui.id().with(("inspector-fold", "selected-layout"));
    let mut toggle_auto = false;
    let (_, open) = accordion_header(ui, id, title, false, true, false, None, |ui| {
        if auto.is_some() {
            if add_remove(ui, false, "Remove auto layout (⌥⇧A)") {
                toggle_auto = true;
            }
        } else if add_remove(ui, true, "Add auto layout (⇧A)") {
            toggle_auto = true;
        }
    });
    if toggle_auto {
        if auto.is_some() {
            ed.remove_auto_layout();
        } else {
            ed.add_auto_layout();
        }
    }
    animated_body(ui, id, open, |ui| {
        if let Some(l) = auto {
            auto_layout_direction(ui, ed, ids, &l);
        }
        if ids.len() == 1 {
            let r = first.rect;
            grid_row(ui, |ui| {
                let [w1, w2] = split_cols::<2>(ui.available_width());
                if let Some(v) = num_field(ui, ed, "W", r.w, 1.0, 0.0..=1e6, w1) {
                    resize(ed, ids[0], v2(v, r.h));
                }
                let text = matches!(first.kind, NodeKind::Text { .. });
                ui.add_enabled_ui(!text, |ui| {
                    if let Some(v) = num_field(ui, ed, "H", r.h, 1.0, 0.0..=1e6, w2) {
                        resize(ed, ids[0], v2(r.w, v));
                    }
                });
            });
        }
        child_layout(ui, ed, ids, first);
        match first.kind {
            NodeKind::Polygon { sides } => {
                grid_row(ui, |ui| {
                    let [w, _] = split_cols::<2>(ui.available_width());
                    if let Some(v) = num_field(ui, ed, "Sides", sides as f64, 0.1, 3.0..=60.0, w) {
                        apply(ed, "sides", ids, |n| {
                            if let NodeKind::Polygon { sides } = &mut n.kind {
                                *sides = v.round() as u32;
                            }
                        });
                    }
                });
            }
            NodeKind::Star { points, inner } => {
                grid_row(ui, |ui| {
                    let [w1, w2] = split_cols::<2>(ui.available_width());
                    if let Some(v) = num_field(ui, ed, "Points", points as f64, 0.1, 3.0..=60.0, w1)
                    {
                        apply(ed, "points", ids, |n| {
                            if let NodeKind::Star { points, .. } = &mut n.kind {
                                *points = v.round() as u32;
                            }
                        });
                    }
                    if let Some(v) =
                        num_input(ui, ed, "Ratio", "%", inner * 100.0, 0.5, 1.0..=100.0, w2)
                    {
                        apply(ed, "ratio", ids, |n| {
                            if let NodeKind::Star { inner, .. } = &mut n.kind {
                                *inner = v / 100.0;
                            }
                        });
                    }
                });
            }
            _ => {}
        }
        if let Some(l) = auto {
            auto_layout(ui, ed, ids, first, &l);
        }
        if let NodeKind::Frame { clip } = first.kind {
            let mut c = clip;
            if ui.checkbox(&mut c, "Clip content").changed() {
                apply(ed, "clip", ids, |n| n.kind = NodeKind::Frame { clip: c });
            }
        }
    });
}

/// Resize through the layout engine so constraints and auto layout follow.
fn resize(ed: &mut Editor, id: NodeId, size: crate::geom::V2) {
    let key = format!("size:{id:?}");
    ed.begin_coalescing("Resize", Some(&key));
    {
        let mut tx = ed.tx();
        let tx = &mut tx;
        let old = tx.doc().get(id).unwrap().rect;
        let new = crate::geom::Rect::new(old.x, old.y, size.x.max(0.0), size.y.max(0.0));
        let n = tx.node_mut(id).unwrap();
        n.set_rect_scaling(new);
        if (new.w - old.w).abs() > 1e-9 {
            n.layout_child.sizing[0] = Sizing::Fixed;
        }
        if (new.h - old.h).abs() > 1e-9 {
            n.layout_child.sizing[1] = Sizing::Fixed;
        }
        crate::layout::resize_children(tx, id, old, new);
    }
    ed.mark_overrides(&[id], "size");
    ed.fit_text(id);
    ed.commit();
}

/// Fixed / Hug / Fill per axis, and whether the layer opts out of its parent's auto layout.
fn child_layout(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let parent = first.parent.and_then(|p| ed.doc.get(p)).cloned();
    let in_auto = parent.as_ref().is_some_and(|p| p.layout.is_some());
    let mut opts = vec![(Sizing::Fixed, "Fixed")];
    if first.layout.is_some() || matches!(first.kind, NodeKind::Text { .. }) {
        opts.push((Sizing::Hug, "Hug"));
    }
    if in_auto && !first.layout_child.absolute {
        opts.push((Sizing::Fill, "Fill"));
    }
    let show_sizing = first.layout.is_some() || (in_auto && !first.layout_child.absolute);
    if show_sizing {
        caption(ui, "Resizing");
        grid_row(ui, |ui| {
            let widths = split_cols::<2>(ui.available_width());
            for (axis, w) in widths.into_iter().enumerate() {
                let axis_opts: Vec<(Sizing, String)> = opts
                    .iter()
                    .map(|(s, l)| (*s, format!("{} {l}", ["W", "H"][axis])))
                    .collect();
                let axis_opts: Vec<(Sizing, &str)> =
                    axis_opts.iter().map(|(s, l)| (*s, l.as_str())).collect();
                if let Some(v) = combo(
                    ui,
                    &format!("sizing{axis}"),
                    first.layout_child.sizing[axis],
                    &axis_opts,
                    w,
                ) {
                    apply(ed, "layout", ids, |n| {
                        n.layout_child.sizing[axis] = v;
                        if let NodeKind::Text { auto_width, .. } = &mut n.kind
                            && axis == 0
                        {
                            *auto_width = v == Sizing::Hug;
                        }
                    });
                }
            }
        });
    }
    if in_auto {
        let mut abs = first.layout_child.absolute;
        if ui.checkbox(&mut abs, "Ignore auto layout").changed() {
            apply(ed, "layout", ids, |n| n.layout_child.absolute = abs);
        }
    }
}

fn set_layout(ed: &mut Editor, ids: &[NodeId], f: impl Fn(&mut AutoLayout)) {
    apply(ed, "layout", ids, |n| {
        if let Some(l) = &mut n.layout {
            f(l);
        }
    });
}

/// Gap and padding can follow spacing tokens; a value typed by hand unlinks them.
fn set_layout_linked(ed: &mut Editor, ids: &[NodeId], prop: &str, f: impl Fn(&mut AutoLayout)) {
    apply_unlinking(ed, "layout", ids, &[prop], |n| {
        if let Some(l) = &mut n.layout {
            f(l);
        }
    });
}

/// Flow direction and wrapping, the first row of an auto layout frame.
fn auto_layout_direction(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], l: &AutoLayout) {
    let vertical = l.direction == Direction::Vertical;
    let picked = segmented_icons(
        ui,
        ui.available_width(),
        &[
            (theme::Icon::ArrowDown, vertical, "Vertical layout"),
            (
                theme::Icon::ArrowRight,
                !vertical && !l.wrap,
                "Horizontal layout",
            ),
            (theme::Icon::Wrap, !vertical && l.wrap, "Wrap"),
        ],
    );
    match picked {
        Some(0) => set_layout(ed, ids, |l| l.direction = Direction::Vertical),
        Some(1) => set_layout(ed, ids, |l| {
            l.direction = Direction::Horizontal;
            l.wrap = false;
        }),
        Some(2) => set_layout(ed, ids, |l| {
            l.direction = Direction::Horizontal;
            l.wrap = true;
        }),
        _ => {}
    }
}

/// Alignment, gap and padding of an auto layout frame.
fn auto_layout(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node, l: &AutoLayout) {
    let l = *l;
    // Alignment grid on the left; gap and row gap stacked on the right.
    grid_row(ui, |ui| {
        let grid_w = ALIGN_GRID;
        if let Some((main, cross)) = align_grid(ui, &l, grid_w) {
            set_layout(ed, ids, |l| {
                l.align_main = main;
                l.align_cross = cross;
            });
        }
        let right_w = ui.available_width().max(80.0);
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.spacing_mut().item_spacing.y = GAP;
            let main_w = (right_w - ACTION_W - GAP).max(40.0);
            grid_row(ui, |ui| {
                ui.add_enabled_ui(!l.gap_auto, |ui| {
                    picker::field(ui, ed, ids, first, "gap", main_w, |ui, ed, fw| {
                        if let Some(v) = num_field(ui, ed, "Gap", l.gap, 0.5, -1e4..=1e4, fw) {
                            set_layout_linked(ed, ids, "gap", |l| l.gap = v);
                        }
                    });
                });
                if icon_btn(
                    ui,
                    theme::Icon::SpaceBetween,
                    l.gap_auto,
                    "Space between (auto gap)",
                ) {
                    set_layout(ed, ids, |l| l.gap_auto = !l.gap_auto);
                }
            });
            if l.wrap
                && let Some(v) = num_field(ui, ed, "Rows", l.cross_gap, 0.5, -1e4..=1e4, main_w)
            {
                set_layout(ed, ids, |l| l.cross_gap = v);
            }
        });
    });
    // Padding: horizontal and vertical pairs, or a 2x2 grid for all four sides.
    let [t, r, b, lf] = l.padding;
    let split_id = ui.id().with(("pad-split", first.id));
    let split = ui
        .data(|d| d.get_temp::<bool>(split_id))
        .unwrap_or(t != b || r != lf);
    let padding_linked = crate::tokens::link_for(&first.tokens, "padding").is_some();
    caption(ui, "Padding");
    let main_w = row_main_w(ui, 1);
    let [w1, w2] = split_cols::<2>((main_w - ACTION_W - GAP).max(32.0));
    grid_row(ui, |ui| {
        picker::field(ui, ed, ids, first, "padding", main_w, |ui, ed, fw| {
            let [pw1, pw2] = split_cols::<2>(fw);
            if split {
                for (i, p, w) in [(0, "T", pw1), (1, "R", pw2)] {
                    if let Some(v) = num_field(ui, ed, p, l.padding[i], 0.5, 0.0..=1e4, w) {
                        set_layout_linked(ed, ids, "padding", |l| l.padding[i] = v);
                    }
                }
            } else {
                if let Some(v) = num_field(ui, ed, "H", lf, 0.5, 0.0..=1e4, pw1) {
                    set_layout_linked(ed, ids, "padding", |l| {
                        l.padding[1] = v;
                        l.padding[3] = v;
                    });
                }
                if let Some(v) = num_field(ui, ed, "V", t, 0.5, 0.0..=1e4, pw2) {
                    set_layout_linked(ed, ids, "padding", |l| {
                        l.padding[0] = v;
                        l.padding[2] = v;
                    });
                }
            }
        });
        if icon_btn(ui, theme::Icon::Corners, split, "Padding per side") {
            ui.data_mut(|d| d.insert_temp(split_id, !split));
        }
    });
    if split && !padding_linked {
        grid_row(ui, |ui| {
            for (i, p, w) in [(2, "B", w1), (3, "L", w2)] {
                if let Some(v) = num_field(ui, ed, p, l.padding[i], 0.5, 0.0..=1e4, w) {
                    set_layout_linked(ed, ids, "padding", |l| l.padding[i] = v);
                }
            }
        });
    }
}

/// Side of the square alignment box: two field rows and the space between them.
const ALIGN_GRID: f32 = FIELD_H * 2.0 + GAP;

/// Figma's 3×3 alignment box. Columns are horizontal alignment and rows vertical, mapped to
/// the main and cross axes by the flow direction. Returns the picked (main, cross).
fn align_grid(ui: &mut Ui, l: &AutoLayout, width: f32) -> Option<(Align, Align)> {
    const ALIGNS: [Align; 3] = [Align::Start, Align::Center, Align::End];
    let h = ALIGN_GRID;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
    let p = theme::pal(ui);
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        p.control,
        egui::Stroke::new(1.0, p.control_border),
        egui::StrokeKind::Inside,
    );
    let vertical = l.direction == Direction::Vertical;
    let idx = |a: Align| ALIGNS.iter().position(|x| *x == a).unwrap_or(0);
    let (sel_x, sel_y) = if vertical {
        (idx(l.align_cross), idx(l.align_main))
    } else {
        (idx(l.align_main), idx(l.align_cross))
    };
    let inner = rect.shrink(4.0);
    let cw = inner.width() / 3.0;
    let ch = inner.height() / 3.0;
    let mut out = None;
    for (y, ay) in ALIGNS.into_iter().enumerate() {
        for (x, ax) in ALIGNS.into_iter().enumerate() {
            let cell = egui::Rect::from_min_size(
                inner.min + egui::vec2(cw * x as f32, ch * y as f32),
                egui::vec2(cw, ch),
            );
            let id = ui.id().with(("align-cell", x, y));
            let r = ui.interact(cell, id, egui::Sense::click());
            // With space between, the main axis position is set by the gap, so a whole
            // line of cells is selected.
            let on = if l.gap_auto {
                if vertical { x == sel_x } else { y == sel_y }
            } else {
                x == sel_x && y == sel_y
            };
            let c = cell.center();
            if on {
                // Bars hint at the children's arrangement, like Figma's picker.
                let (bw, bh) = if vertical { (8.0, 2.5) } else { (2.5, 8.0) };
                for k in [-1.0f32, 0.0, 1.0] {
                    let off = if vertical {
                        egui::vec2(0.0, k * 3.5)
                    } else {
                        egui::vec2(k * 3.5, 0.0)
                    };
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(c + off, egui::vec2(bw, bh)),
                        1.0,
                        theme::accent(),
                    );
                }
            } else {
                let col = if r.hovered() { p.text } else { p.tertiary };
                ui.painter().circle_filled(c, 1.5, col);
            }
            let r = r.on_hover_text(match (y, x) {
                (0, 0) => "Top left",
                (0, 1) => "Top center",
                (0, 2) => "Top right",
                (1, 0) => "Left",
                (1, 1) => "Center",
                (1, 2) => "Right",
                (2, 0) => "Bottom left",
                (2, 1) => "Bottom center",
                _ => "Bottom right",
            });
            if r.clicked() {
                out = Some(if vertical { (ay, ax) } else { (ax, ay) });
            }
        }
    }
    out
}

/// The "+" / "−" button at the right of a section header.
pub(super) fn add_remove(ui: &mut Ui, add: bool, tip: &str) -> bool {
    let icon = if add {
        theme::Icon::Plus
    } else {
        theme::Icon::Minus
    };
    theme::icon_button(ui, icon, FIELD_H, false)
        .on_hover_text(tip)
        .clicked()
}

fn text_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let NodeKind::Text {
        font_size, align, ..
    } = &first.kind
    else {
        return;
    };
    let editing_range = ed.text_selection().is_some();
    accordion_section(
        ui,
        "selected-typography",
        "Typography",
        true,
        false,
        None,
        |ui| {
            if editing_range {
                ui.label(
                    RichText::new("selection")
                        .size(theme::SECONDARY)
                        .color(theme::pal(ui).secondary),
                );
            }
        },
        |ui| {
            let cs = ed.current_char_style();
            let cur_family = first
                .text_style
                .font_family
                .as_deref()
                .and_then(|css| crate::fonts::families(css).next())
                .unwrap_or("Inter");
            let family_mixed = mixed(ed, ids, |n| {
                n.text_style
                    .font_family
                    .as_deref()
                    .and_then(|css| crate::fonts::families(css).next())
                    .unwrap_or("Inter")
                    .to_ascii_lowercase()
            });
            grid_row(ui, |ui| {
                let w = ui.available_width();
                picker::field(ui, ed, ids, first, "fontFamily", w, |ui, ed, fw| {
                    let popup_id = ui.id().with("font-family-popup");
                    let query_id = popup_id.with("query");
                    let search_id = popup_id.with("search");
                    let label = if family_mixed { "Mixed" } else { cur_family };
                    let resp = dropdown_button(ui, popup_id, label, family_mixed, fw)
                        .on_hover_text("Font family");
                    if !egui::Popup::is_id_open(ui.ctx(), popup_id) {
                        ui.data_mut(|d| d.remove::<String>(query_id));
                    }
                    super::dropdown::Dropdown::new(&resp)
                        .id(popup_id)
                        .min_width(fw.max(200.0))
                        .max_height(240.0)
                        .close_on_click_outside()
                        .show_skeleton(
                            ui,
                            |ui| {
                                let mut query = ui
                                    .data(|d| d.get_temp::<String>(query_id))
                                    .unwrap_or_default();
                                let edit = super::dropdown::search_input(
                                    ui,
                                    search_id,
                                    &mut query,
                                    "Search fonts…",
                                );
                                if edit.changed() || !query.is_empty() {
                                    ui.data_mut(|d| d.insert_temp(query_id, query.clone()));
                                } else {
                                    ui.data_mut(|d| d.remove::<String>(query_id));
                                }
                                ui.add_space(4.0);
                            },
                            |m| {
                                let needle = m
                                    .ui()
                                    .data(|d| d.get_temp::<String>(query_id))
                                    .unwrap_or_default()
                                    .trim()
                                    .to_ascii_lowercase();
                                let mut any = false;
                                for fam in crate::fonts::installed_families() {
                                    if !needle.is_empty()
                                        && !fam.to_ascii_lowercase().contains(&needle)
                                    {
                                        continue;
                                    }
                                    any = true;
                                    let selected =
                                        !family_mixed && fam.eq_ignore_ascii_case(cur_family);
                                    if m.option(selected, fam) {
                                        let val = (!fam.eq_ignore_ascii_case("inter"))
                                            .then(|| fam.clone());
                                        ed.set_font_family(ids, val);
                                        m.ui().data_mut(|d| d.remove::<String>(query_id));
                                    }
                                }
                                if !any {
                                    m.empty("No matching fonts");
                                }
                            },
                            |_| {},
                        );
                });
            });
            grid_row(ui, |ui| {
                let w = ui.available_width();
                let cur_weight = first.text_style.weight();
                let weight_mixed =
                    ed.text_edit.is_none() && mixed(ed, ids, |n| n.text_style.weight());
                picker::field(ui, ed, ids, first, "fontWeight", w, |ui, ed, fw| {
                    let popup_id = ui.id().with("font-weight-popup");
                    let label = if weight_mixed {
                        "Mixed".to_string()
                    } else {
                        crate::fonts::weight_label(cur_weight).into_owned()
                    };
                    let resp = dropdown_button(ui, popup_id, &label, weight_mixed, fw)
                        .on_hover_text("Font weight");
                    super::dropdown::Dropdown::new(&resp)
                        .id(popup_id)
                        .min_width(fw)
                        .show(ui, |m| {
                            for w_val in crate::fonts::weights(cur_family) {
                                let text =
                                    format!("{} ({w_val})", crate::fonts::weight_label(w_val));
                                if m.option(!weight_mixed && cur_weight == w_val, &text) {
                                    ed.set_font_weight(ids, w_val);
                                }
                            }
                        });
                });
            });
            grid_row(ui, |ui| {
                let w = ui.available_width();
                let c = cs.map(|c| c.color).unwrap_or(Color::INK);
                // Across layers there is no one color; inside a text edit the caret's style rules.
                let across = ed.text_edit.is_none();
                let top = |n: &Node| n.style.fills.last().map(|p| p.preview_color());
                let mix = ChipMixed {
                    color: across && mixed(ed, ids, |n| top(n).map(|c| (c.r, c.g, c.b))),
                    alpha: across && mixed(ed, ids, |n| top(n).map(|c| c.a)),
                };
                picker::field(ui, ed, ids, first, "color", w, |ui, ed, fw| {
                    if let Some(nc) = color_chip_with(ui, ed, c, fw, None, mix).color {
                        ed.style_text("color", |s| s.color = Some(nc));
                    }
                });
            });
            grid_row(ui, |ui| {
                let [w1, w2] = split_cols::<2>(ui.available_width());
                let size = cs.map_or(*font_size, |c| c.size);
                picker::field(ui, ed, ids, first, "fontSize", w1, |ui, ed, fw| {
                    let mode = NumMode {
                        mixed: ed.text_edit.is_none() && mixed(ed, ids, |n| n.kind.font_size()),
                        ..Default::default()
                    };
                    if let Some(v) =
                        num_field_with(ui, ed, "Size", mode, size, 0.5, 1.0..=1000.0, fw)
                    {
                        ed.style_text("font size", |s| s.size = Some(v));
                    }
                });
                let lh = first.text_style.line_height.unwrap_or(0.0) * 100.0;
                let mode = NumMode {
                    mixed: mixed(ed, ids, |n| n.text_style.line_height),
                    auto_zero: true,
                };
                if let Some(v) =
                    num_input_with(ui, ed, "Line", "%", mode, lh, 1.0, 0.0..=1000.0, w2)
                {
                    apply(ed, "line height", ids, |n| {
                        n.text_style.line_height = (v > 0.0).then_some(v / 100.0)
                    });
                }
            });
            grid_row(ui, |ui| {
                let [w1, w2] = split_cols::<2>(ui.available_width());
                let mode = NumMode {
                    mixed: mixed(ed, ids, |n| n.text_style.letter_spacing),
                    ..Default::default()
                };
                if let Some(v) = num_field_with(
                    ui,
                    ed,
                    "Letter",
                    mode,
                    first.text_style.letter_spacing,
                    0.1,
                    -50.0..=200.0,
                    w1,
                ) {
                    apply(ed, "letter spacing", ids, |n| {
                        n.text_style.letter_spacing = v
                    });
                }
                let align_opts = [
                    (TextAlign::Left, theme::Icon::AlignLeft, "Align left"),
                    (TextAlign::Center, theme::Icon::AlignHCenter, "Align center"),
                    (TextAlign::Right, theme::Icon::AlignRight, "Align right"),
                ];
                if let Some(idx) = segmented_icons(
                    ui,
                    w2,
                    &align_opts.map(|(a, ic, tip)| (ic, *align == a, tip)),
                ) {
                    let a = align_opts[idx].0;
                    apply(ed, "align", ids, |n| {
                        if let NodeKind::Text { align, .. } = &mut n.kind {
                            *align = a;
                        }
                    });
                }
            });
            grid_row(ui, |ui| {
                let [wb, wi, wu, ws] = split_cols::<4>(ui.available_width());
                if toggle_button(ui, "B", cs.is_some_and(|c| c.bold), wb)
                    .on_hover_text("Bold (⌘B)")
                    .clicked()
                {
                    ed.toggle_bold();
                }
                if toggle_button(ui, "I", cs.is_some_and(|c| c.italic), wi)
                    .on_hover_text("Italic (⌘I)")
                    .clicked()
                {
                    ed.toggle_italic();
                }
                if toggle_button(ui, "U", cs.is_some_and(|c| c.underline), wu)
                    .on_hover_text("Underline (⌘U)")
                    .clicked()
                {
                    ed.toggle_underline();
                }
                if toggle_button(ui, "S", cs.is_some_and(|c| c.strike), ws)
                    .on_hover_text("Strikethrough (⌘⇧X)")
                    .clicked()
                {
                    ed.toggle_strike();
                }
            });
            if ids.len() == 1 && ed.text_edit.is_none() {
                let NodeKind::Text { text, .. } = &first.kind else {
                    return;
                };
                let mut t = text.clone();
                let r = ui.add(
                    egui::TextEdit::multiline(&mut t)
                        .desired_rows(2)
                        .margin(FIELD_PADDING)
                        .horizontal_align(egui::Align::Center)
                        .vertical_align(egui::Align::Center)
                        .desired_width(f32::INFINITY),
                );
                if r.changed() {
                    apply(ed, "text", ids, |n| {
                        if let NodeKind::Text { text, .. } = &mut n.kind {
                            *text = t.clone();
                        }
                        n.text_style.spans.retain(|s| s.end <= t.chars().count());
                    });
                }
                seal_on_release(ed, &r);
            }
        },
    );
}

fn fills(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let fills = first.style.fills.clone();
    let add_fill = |ed: &mut Editor| {
        let c = fills
            .last()
            .map_or(Color::rgb(0xd9, 0xd9, 0xd9), |p| p.preview_color());
        apply_unlinking(ed, "fills", ids, &["background"], |n| {
            n.style.fills.push(Paint::solid(c))
        });
    };
    let is_mixed = mixed(ed, ids, |n| n.style.fills.clone());
    let summary = if is_mixed {
        Some("Mixed".to_string())
    } else {
        match fills.len() {
            0 => None,
            1 => Some("1 fill".to_string()),
            n => Some(format!("{n} fills")),
        }
    };
    let id = ui.id().with(("inspector-fold", "selected-fill"));
    let mut add = false;
    let (title, open) = accordion_header(
        ui,
        id,
        "Fill",
        fills.is_empty() && !is_mixed,
        true,
        false,
        summary.as_deref(),
        |ui| {
            add = add_remove(ui, true, "Add fill");
        },
    );
    if add || title {
        ui.data_mut(|d| d.insert_temp(id, true));
        add_fill(ed);
    }
    if fills.is_empty() && !is_mixed {
        return;
    }
    animated_body(ui, id, open || add, |ui| {
        if is_mixed {
            if replace_mixed(ui, "fills") {
                apply_unlinking(ed, "fills", ids, &["background"], |n| {
                    n.style.fills = fills.clone()
                });
            }
            return;
        }
        // Top fill first, as in Figma, so a drop on a row's upper half lands above it in paint
        // order (a higher slot).
        let mut moved = None;
        for i in (0..fills.len()).rev() {
            let p = fills[i].clone();
            ui.push_id(i, |ui| {
                reorder::row(
                    ui,
                    "fills",
                    i,
                    (i + 1, i),
                    fills.len() > 1,
                    &mut moved,
                    |ui, grip| fill_row(ui, ed, ids, first, i, &p, grip),
                )
            });
        }
        if let Some((from, slot)) = moved {
            apply_unlinking(ed, "fills", ids, &["background"], |n| {
                reorder::move_to_slot(&mut n.style.fills, from, slot)
            });
            ed.history.seal();
        }
    });
}

fn fill_row(
    ui: &mut Ui,
    ed: &mut Editor,
    ids: &[NodeId],
    first: &Node,
    i: usize,
    p: &Paint,
    grip: &reorder::Grip,
) {
    // Any fill edit by hand replaces a color token link (`backgroundColor`, `background`).
    let set = |ed: &mut Editor, np: Paint| {
        apply_unlinking(ed, "fills", ids, &["background"], |n| {
            if let Some(slot) = n.style.fills.get_mut(i) {
                *slot = np.clone();
            }
        });
    };
    grid_row(ui, |ui| {
        grip.show(ui);
        let main_w = row_main_w(ui, 1);
        let kinds = [("Solid", 0u8), ("Linear", 1), ("Radial", 2), ("Image", 3)];
        let cur = match p {
            Paint::Solid { .. } => 0,
            Paint::Linear { .. } => 1,
            Paint::Radial { .. } => 2,
            Paint::Image { .. } => 3,
        };
        let opts: Vec<(u8, &str)> = kinds.iter().map(|(l, k)| (*k, *l)).collect();
        let mut picked = None;
        if let Paint::Solid { color } = p {
            // A color token sets the whole fill list, so it is offered for a single fill.
            let token = first.style.fills.len() == 1;
            let mut solid = |ui: &mut Ui, ed: &mut Editor, fw: f32| {
                let e = color_chip(ui, ed, *color, fw, Some(cur));
                if let Some(c) = e.color {
                    set(ed, Paint::solid(c));
                }
                picked = e.kind;
            };
            if token {
                picker::field(ui, ed, ids, first, "backgroundColor", main_w, &mut solid);
            } else {
                solid(ui, ed, main_w);
            }
        } else if let Paint::Image {
            mode,
            opacity,
            asset,
        } = p
        {
            let [k_w, m_w] = split_cols::<2>(main_w);
            picked = combo(ui, "kind", cur, &opts, k_w);
            let modes = [
                (ImageMode::Fill, "Fill"),
                (ImageMode::Fit, "Fit"),
                (ImageMode::Stretch, "Stretch"),
                (ImageMode::Tile, "Tile"),
            ];
            if let Some(m) = combo(ui, "mode", *mode, &modes, m_w) {
                set(
                    ed,
                    Paint::Image {
                        asset: asset.clone(),
                        mode: m,
                        opacity: *opacity,
                    },
                );
            }
        } else {
            picked = combo(ui, "kind", cur, &opts, main_w);
        }
        if let Some(k) = picked {
            let c = p.preview_color();
            let np = match k {
                0 => Paint::solid(c),
                1 => Paint::linear(c, Color::rgba(c.r, c.g, c.b, 0)),
                2 => Paint::radial(c, Color::rgba(c.r, c.g, c.b, 0)),
                _ => {
                    ed.requests.push(AppRequest::ImageFill(ids.to_vec(), i));
                    return;
                }
            };
            set(ed, np);
            return;
        }
        if add_remove(ui, false, "Remove fill") {
            apply_unlinking(ed, "fills", ids, &["background"], |n| {
                if i < n.style.fills.len() {
                    n.style.fills.remove(i);
                }
            });
        }
    });
    if matches!(p, Paint::Image { .. }) {
        grid_row(ui, |ui| {
            if action_button(ui, "Replace…", ui.available_width()).clicked() {
                ed.requests.push(AppRequest::ImageFill(ids.to_vec(), i));
            }
        });
    }
    // Gradient stops and geometry.
    if let Paint::Linear { stops, from, to }
    | Paint::Radial {
        stops,
        center: from,
        radius: to,
    } = p
    {
        let linear = matches!(p, Paint::Linear { .. });
        let rebuild = |stops: Vec<Stop>, a: crate::geom::V2, b: crate::geom::V2| {
            if linear {
                Paint::Linear {
                    stops,
                    from: a,
                    to: b,
                }
            } else {
                Paint::Radial {
                    stops,
                    center: a,
                    radius: b,
                }
            }
        };
        for (si, s) in stops.iter().enumerate() {
            grid_row(ui, |ui| {
                let removable = stops.len() > 2;
                let main_w = if removable {
                    row_main_w(ui, 1)
                } else {
                    ui.available_width()
                };
                let pct_w = ALPHA_W;
                let color_w = (main_w - pct_w - GAP).max(60.0);
                if let Some(c) = rgb_color_field(
                    ui,
                    ed,
                    ("stop-color", i, si),
                    s.color,
                    color_w,
                    "Stop color",
                    true,
                ) {
                    let mut ns = stops.clone();
                    ns[si].color = c;
                    set(ed, rebuild(ns, *from, *to));
                }
                if let Some(v) = num_input(ui, ed, "", "%", s.pos * 100.0, 0.5, 0.0..=100.0, pct_w)
                {
                    let mut ns = stops.clone();
                    ns[si].pos = v / 100.0;
                    set(ed, rebuild(ns, *from, *to));
                }
                if removable && add_remove(ui, false, "Remove stop") {
                    let mut ns = stops.clone();
                    ns.remove(si);
                    set(ed, rebuild(ns, *from, *to));
                }
            });
        }
        grid_row(ui, |ui| {
            let [w1, w2] = split_cols::<2>(ui.available_width());
            if action_button(ui, "+ Stop", w1).clicked() {
                let mut ns = stops.clone();
                let c = ns.last().map_or(Color::BLACK, |s| s.color);
                ns.push(Stop { pos: 0.5, color: c });
                ns.sort_by(|a, b| a.pos.total_cmp(&b.pos));
                set(ed, rebuild(ns, *from, *to));
            }
            if linear {
                let d = *to - *from;
                let ang = d.y.atan2(d.x).to_degrees();
                if let Some(v) = num_input(ui, ed, "Angle", "°", ang, 1.0, -360.0..=360.0, w2) {
                    let a = v.to_radians();
                    let half = v2(a.cos(), a.sin()) * 0.5;
                    let c = v2(0.5, 0.5);
                    set(ed, rebuild(stops.clone(), c - half, c + half));
                }
            } else if let Some(v) =
                num_input(ui, ed, "Radius", "%", to.x * 100.0, 0.5, 1.0..=400.0, w2)
            {
                set(ed, rebuild(stops.clone(), *from, v2(v / 100.0, v / 100.0)));
            }
        });
    }
}

fn stroke(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let s = &first.style;
    // Boxes get CSS border vocabulary, as in Paper; other shapes keep "Stroke".
    let boxy = matches!(first.kind, NodeKind::Rect | NodeKind::Frame { .. });
    let id = ui.id().with(("inspector-fold", "selected-stroke"));
    let summary = s
        .stroke
        .map(|_| format!("{}px", num_text(s.stroke_width, false)));
    let mut add = false;
    let mut remove = false;
    let (title, open) = accordion_header(
        ui,
        id,
        if boxy { "Border" } else { "Stroke" },
        s.stroke.is_none(),
        true,
        false,
        summary.as_deref(),
        |ui| {
            if s.stroke.is_some() {
                remove = add_remove(ui, false, "Remove stroke");
            } else {
                add = add_remove(ui, true, "Add stroke");
            }
        },
    );
    if remove {
        apply(ed, "stroke", ids, |n| {
            n.style.stroke = None;
            n.style.stroke_side_colors = None;
        });
    } else if add || title {
        ui.data_mut(|d| d.insert_temp(id, true));
        apply(ed, "stroke", ids, |n| n.style.stroke = Some(Color::INK));
    }
    let Some(c) = s.stroke else { return };
    animated_body(ui, id, open || add, |ui| {
        grid_row(ui, |ui| {
            let w = ui.available_width();
            let mix = ChipMixed {
                color: mixed(ed, ids, |n| n.style.stroke.map(|c| (c.r, c.g, c.b))),
                alpha: mixed(ed, ids, |n| n.style.stroke.map(|c| c.a)),
            };
            if let Some(nc) = color_chip_with(ui, ed, c, w, None, mix).color {
                apply(ed, "stroke", ids, |n| n.style.stroke = Some(nc));
            }
        });
        if let Some(sw) = s.stroke_sides {
            border_widths(ui, ed, ids, first, sw);
        } else {
            grid_row(ui, |ui| {
                let main_w = if boxy {
                    row_main_w(ui, 1)
                } else {
                    ui.available_width()
                };
                let [w1, w2] = split_cols::<2>(main_w);
                let mode = NumMode {
                    mixed: mixed(ed, ids, |n| n.style.stroke_width),
                    ..Default::default()
                };
                if let Some(v) =
                    num_field_with(ui, ed, "Weight", mode, s.stroke_width, 0.1, 0.0..=500.0, w1)
                {
                    apply(ed, "stroke width", ids, |n| n.style.stroke_width = v);
                }
                let al = [
                    (StrokeAlign::Inside, "Inside"),
                    (StrokeAlign::Center, "Center"),
                    (StrokeAlign::Outside, "Outside"),
                ];
                if let Some(v) = combo(ui, "salign", s.stroke_align, &al, w2) {
                    apply(ed, "stroke align", ids, |n| n.style.stroke_align = v);
                }
                if boxy && icon_btn(ui, theme::Icon::Corners, false, "Set each side's width") {
                    apply(ed, "stroke width", ids, |n| {
                        n.style.stroke_sides = Some([n.style.stroke_width; 4]);
                        n.style.stroke_align = StrokeAlign::Inside;
                    });
                }
            });
        }
        grid_row(ui, |ui| {
            let [w1, w2, w3] = split_cols::<3>(ui.available_width());
            let dash_kind = match s.dash.as_slice() {
                [] => 0u8,
                [a, _] if *a <= 2.0 => 2,
                _ => 1,
            };
            let dashes = [(0u8, "Solid"), (1, "Dashed"), (2, "Dotted")];
            if let Some(k) = combo(ui, "dash", dash_kind, &dashes, w1) {
                let sw = s.stroke_width.max(1.0);
                apply(ed, "dash", ids, |n| {
                    n.style.dash = match k {
                        0 => vec![],
                        1 => vec![sw * 4.0, sw * 3.0],
                        _ => vec![sw.min(2.0), sw * 2.5],
                    };
                    if k == 2 {
                        n.style.cap = Cap::Round;
                    }
                });
            }
            let caps = [
                (Cap::Butt, "Butt"),
                (Cap::Round, "Round"),
                (Cap::Square, "Square"),
            ];
            if let Some(v) = combo(ui, "cap", s.cap, &caps, w2) {
                apply(ed, "cap", ids, |n| n.style.cap = v);
            }
            let joins = [
                (Join::Miter, "Miter"),
                (Join::Round, "Round"),
                (Join::Bevel, "Bevel"),
            ];
            if let Some(v) = combo(ui, "join", s.join, &joins, w3) {
                apply(ed, "join", ids, |n| n.style.join = v);
            }
        });
        effects::side_colors(ui, ed, ids, first);
    });
}

/// Appearance, as in Figma UI3: opacity and blend mode, then corner radius.
fn appearance(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    accordion_section(
        ui,
        "selected-appearance",
        "Appearance",
        true,
        false,
        None,
        |_| {},
        |ui| {
            grid_row(ui, |ui| {
                let [w1, w2] = split_cols::<2>(ui.available_width());
                let op = first.style.opacity * 100.0;
                let mode = NumMode {
                    mixed: mixed(ed, ids, |n| n.style.opacity),
                    ..Default::default()
                };
                if let Some(v) =
                    num_input_with(ui, ed, "Opacity", "%", mode, op, 0.5, 0.0..=100.0, w1)
                {
                    apply(ed, "opacity", ids, |n| n.style.opacity = v / 100.0);
                }
                let opts: Vec<(BlendMode, &str)> =
                    BlendMode::ALL.iter().map(|b| (*b, b.label())).collect();
                let blend_mixed = mixed(ed, ids, |n| n.style.blend);
                if let Some(v) = combo_mixed(ui, "blend", first.style.blend, &opts, w2, blend_mixed)
                {
                    apply(ed, "blend", ids, |n| n.style.blend = v);
                }
            });
            if !matches!(
                first.kind,
                NodeKind::Rect
                    | NodeKind::Frame { .. }
                    | NodeKind::Polygon { .. }
                    | NodeKind::Star { .. }
            ) {
                return;
            }
            let corners_btn = matches!(first.kind, NodeKind::Rect | NodeKind::Frame { .. });
            let per_corner = first.style.radii.is_some();
            grid_row(ui, |ui| {
                let main_w = if corners_btn {
                    row_main_w(ui, 1)
                } else {
                    ui.available_width()
                };
                ui.add_enabled_ui(!per_corner, |ui| {
                    picker::field(ui, ed, ids, first, "borderRadius", main_w, |ui, ed, fw| {
                        let mode = NumMode {
                            mixed: mixed(ed, ids, |n| n.style.corner_radius),
                            ..Default::default()
                        };
                        if let Some(v) = num_field_with(
                            ui,
                            ed,
                            "Radius",
                            mode,
                            first.style.corner_radius,
                            0.5,
                            0.0..=1e4,
                            fw,
                        ) {
                            apply_unlinking(ed, "radius", ids, &["borderRadius"], |n| {
                                n.style.corner_radius = v
                            });
                        }
                    });
                });
                if corners_btn
                    && icon_btn(ui, theme::Icon::Corners, per_corner, "Independent corners")
                {
                    apply_unlinking(ed, "radius", ids, &["borderRadius"], |n| {
                        n.style.radii = if n.style.radii.is_some() {
                            None
                        } else {
                            Some([n.style.corner_radius; 4])
                        }
                    });
                }
            });
            if per_corner {
                let rr = first.style.corner_radii();
                for pair in [[(0, "TL"), (1, "TR")], [(3, "BL"), (2, "BR")]] {
                    grid_row(ui, |ui| {
                        let widths = split_cols::<2>(ui.available_width());
                        for ((i, p), w) in pair.into_iter().zip(widths) {
                            let mode = NumMode {
                                mixed: mixed(ed, ids, |n| n.style.corner_radii()[i]),
                                ..Default::default()
                            };
                            if let Some(v) =
                                num_field_with(ui, ed, p, mode, rr[i], 0.5, 0.0..=1e4, w)
                            {
                                apply_unlinking(ed, "radius", ids, &["borderRadius"], |n| {
                                    let mut r = n.style.corner_radii();
                                    r[i] = v;
                                    n.style.radii = Some(r);
                                });
                            }
                        }
                    });
                }
            }
        },
    );
}

/// Per-side border widths for boxes: a 2x2 grid for top, right, bottom and left
/// (CSS `border-*-width`).
fn border_widths(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node, sw: [f64; 4]) {
    let _ = first;
    let main_w = row_main_w(ui, 1);
    let [w1, w2] = split_cols::<2>(main_w);
    grid_row(ui, |ui| {
        for ((i, p), w) in [(0, "T"), (1, "R")].into_iter().zip([w1, w2]) {
            let mode = NumMode {
                mixed: mixed(ed, ids, |n| {
                    n.style.stroke_sides.map_or(n.style.stroke_width, |a| a[i])
                }),
                ..Default::default()
            };
            if let Some(v) = num_field_with(ui, ed, p, mode, sw[i], 0.1, 0.0..=500.0, w) {
                apply(ed, "stroke width", ids, |n| {
                    let mut a = n.style.stroke_sides.unwrap_or([n.style.stroke_width; 4]);
                    a[i] = v;
                    n.style.stroke_sides = Some(a);
                });
            }
        }
        if icon_btn(ui, theme::Icon::Corners, true, "Same width on every side") {
            apply(ed, "stroke width", ids, |n| {
                if let Some(a) = n.style.stroke_sides.take() {
                    n.style.stroke_width = a.iter().copied().fold(0.0, f64::max);
                }
            });
        }
    });
    grid_row(ui, |ui| {
        for ((i, p), w) in [(2, "B"), (3, "L")].into_iter().zip([w1, w2]) {
            let mode = NumMode {
                mixed: mixed(ed, ids, |n| {
                    n.style.stroke_sides.map_or(n.style.stroke_width, |a| a[i])
                }),
                ..Default::default()
            };
            if let Some(v) = num_field_with(ui, ed, p, mode, sw[i], 0.1, 0.0..=500.0, w) {
                apply(ed, "stroke width", ids, |n| {
                    let mut a = n.style.stroke_sides.unwrap_or([n.style.stroke_width; 4]);
                    a[i] = v;
                    n.style.stroke_sides = Some(a);
                });
            }
        }
    });
}

/// The eye toggle that hides a row without removing it, as in Paper.
pub(super) fn visibility(ui: &mut Ui, visible: bool) -> bool {
    let icon = if visible {
        theme::Icon::Eye
    } else {
        theme::Icon::EyeSlash
    };
    theme::icon_button(ui, icon, FIELD_H, false)
        .on_hover_text(if visible { "Hide" } else { "Show" })
        .clicked()
}

const LINE_STYLES: [(LineStyle, &str); 3] = [
    (LineStyle::Solid, "Solid"),
    (LineStyle::Dashed, "Dashed"),
    (LineStyle::Dotted, "Dotted"),
];

/// CSS outline: a line outside the box that takes no layout space.
fn outline_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let o = first.style.outline;
    let set = |ed: &mut Editor, f: &dyn Fn(&mut Outline)| {
        apply(ed, "outline", ids, |n| {
            if let Some(o) = &mut n.style.outline {
                f(o);
                // Editing a hidden outline shows it again.
                o.visible = true;
            }
        });
    };
    let id = ui.id().with(("inspector-fold", "selected-outline"));
    let summary = o.map(|o| format!("{}px", num_text(o.width, false)));
    let mut add = false;
    let mut remove = false;
    let (title, open) = accordion_header(
        ui,
        id,
        "Outline",
        o.is_none(),
        true,
        false,
        summary.as_deref(),
        |ui| {
            if o.is_some() {
                remove = add_remove(ui, false, "Remove outline");
            } else {
                add = add_remove(ui, true, "Add outline");
            }
        },
    );
    if remove {
        apply(ed, "outline", ids, |n| n.style.outline = None);
    } else if add || title {
        ui.data_mut(|d| d.insert_temp(id, true));
        apply(ed, "outline", ids, |n| {
            n.style.outline = Some(Outline::default())
        });
    }
    let Some(o) = o else { return };
    animated_body(ui, id, open || add, |ui| {
        if mixed(ed, ids, |n| n.style.outline) {
            if replace_mixed(ui, "outlines") {
                apply(ed, "outline", ids, |n| n.style.outline = Some(o));
            }
            return;
        }
        grid_row(ui, |ui| {
            let w = row_main_w(ui, 1);
            if let Some(c) = color_chip(ui, ed, o.color, w, None).color {
                set(ed, &|o| o.color = c);
            }
            if visibility(ui, o.visible) {
                apply(ed, "outline", ids, |n| {
                    if let Some(o) = &mut n.style.outline {
                        o.visible = !o.visible;
                    }
                });
            }
        });
        grid_row(ui, |ui| {
            let [w1, w2] = split_cols::<2>(ui.available_width());
            if let Some(v) = num_field(ui, ed, "Width", o.width, 0.1, 0.0..=500.0, w1) {
                set(ed, &|o| o.width = v);
            }
            if let Some(v) = num_field(ui, ed, "Offset", o.offset, 0.1, -500.0..=500.0, w2) {
                set(ed, &|o| o.offset = v);
            }
        });
        grid_row(ui, |ui| {
            let [w, _] = split_cols::<2>(ui.available_width());
            if let Some(v) = combo(ui, "outline-style", o.style, &LINE_STYLES, w) {
                set(ed, &|o| o.style = v);
            }
        });
    });
}

/// Shadow (outer) or Inner shadow: CSS `box-shadow` entries, listed top first.
fn shadow_section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node, inset: bool) {
    let (title, noun, salt) = if inset {
        ("Inner shadow", "inner shadow", "selected-inner-shadow")
    } else {
        ("Shadow", "shadow", "selected-shadow")
    };
    let list: Vec<(usize, Shadow)> = first
        .style
        .shadows
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, s)| s.inset == inset)
        .collect();
    let of_kind = |n: &Node| -> Vec<Shadow> {
        n.style
            .shadows
            .iter()
            .copied()
            .filter(|s| s.inset == inset)
            .collect()
    };
    let is_mixed = mixed(ed, ids, of_kind);
    let summary = if is_mixed {
        Some("Mixed".to_string())
    } else {
        match list.len() {
            0 => None,
            1 => Some(format!("1 {noun}")),
            n => Some(format!("{n} {noun}s")),
        }
    };
    let id = ui.id().with(("inspector-fold", salt));
    let mut add = false;
    let (title_clicked, open) = accordion_header(
        ui,
        id,
        title,
        list.is_empty() && !is_mixed,
        true,
        false,
        summary.as_deref(),
        |ui| {
            add = add_remove(ui, true, &format!("Add {noun}"));
        },
    );
    if add || title_clicked {
        ui.data_mut(|d| d.insert_temp(id, true));
        apply(ed, "shadows", ids, |n| {
            let s = if inset {
                Shadow {
                    inset: true,
                    y: 2.0,
                    blur: 4.0,
                    ..Shadow::default()
                }
            } else {
                Shadow::default()
            };
            // New entries go on top, like a new fill.
            n.style.shadows.insert(0, s);
        });
    }
    if list.is_empty() && !is_mixed {
        return;
    }
    animated_body(ui, id, open || add, |ui| {
        if is_mixed {
            if replace_mixed(ui, &format!("{noun}s")) {
                let mine: Vec<Shadow> = list.iter().map(|(_, s)| *s).collect();
                apply(ed, "shadows", ids, |n| {
                    n.style.shadows.retain(|s| s.inset != inset);
                    n.style.shadows.extend(mine.iter().copied());
                });
            }
            return;
        }
        let scope = if inset { "shadows-inner" } else { "shadows" };
        let many = list.len() > 1;
        let mut moved = None;
        for (i, sh) in list {
            ui.push_id(("shadow", inset, i), |ui| {
                reorder::row(ui, scope, i, (i, i + 1), many, &mut moved, |ui, grip| {
                    shadow_row(ui, ed, ids, i, &sh, noun, grip)
                })
            });
        }
        if let Some((from, slot)) = moved {
            apply(ed, "shadows", ids, |n| {
                reorder::move_to_slot(&mut n.style.shadows, from, slot)
            });
            ed.history.seal();
        }
    });
}

fn shadow_row(
    ui: &mut Ui,
    ed: &mut Editor,
    ids: &[NodeId],
    i: usize,
    sh: &Shadow,
    noun: &str,
    grip: &reorder::Grip,
) {
    let set = |ed: &mut Editor, f: &dyn Fn(&mut Shadow)| {
        apply(ed, "shadows", ids, |n| {
            if let Some(s) = n.style.shadows.get_mut(i) {
                f(s);
                s.visible = true;
            }
        });
    };
    grid_row(ui, |ui| {
        grip.show(ui);
        let w = row_main_w(ui, 2);
        if let Some(c) = color_chip(ui, ed, sh.color, w, None).color {
            set(ed, &|s| s.color = c);
        }
        if visibility(ui, sh.visible) {
            apply(ed, "shadows", ids, |n| {
                if let Some(s) = n.style.shadows.get_mut(i) {
                    s.visible = !s.visible;
                }
            });
        }
        if add_remove(ui, false, &format!("Remove {noun}")) {
            apply(ed, "shadows", ids, |n| {
                if i < n.style.shadows.len() {
                    n.style.shadows.remove(i);
                }
            });
        }
    });
    effects::shadow_mode_row(ui, ed, ids, i, sh);
    grid_row(ui, |ui| {
        let [w1, w2] = split_cols::<2>(ui.available_width());
        if let Some(v) = num_field(ui, ed, "X", sh.x, 0.5, -1e4..=1e4, w1) {
            set(ed, &|s| s.x = v);
        }
        if let Some(v) = num_field(ui, ed, "Y", sh.y, 0.5, -1e4..=1e4, w2) {
            set(ed, &|s| s.y = v);
        }
    });
    grid_row(ui, |ui| {
        let [w1, w2] = split_cols::<2>(ui.available_width());
        if let Some(v) = num_field(ui, ed, "Blur", sh.blur, 0.5, 0.0..=250.0, w1) {
            set(ed, &|s| s.blur = v);
        }
        // Drop shadows have no spread.
        if !sh.drop
            && let Some(v) = num_field(ui, ed, "Spread", sh.spread, 0.5, -250.0..=250.0, w2)
        {
            set(ed, &|s| s.spread = v);
        }
    });
}
