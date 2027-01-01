//! The design token picker beside inspector fields. A field linked to a token shows the
//! token's name as a chip spanning the exact same width and height as the unlinked field
//! plus its token button; its menu switches to another token of the same type or unlinks.
//!
//! Links are the same per-property `var(--name)` references agents write
//! (`mcp::tokens::link`), so a layer linked here follows token changes like any other.

use super::{ACTION_W, FIELD_H, GAP};
use crate::editor::Editor;
use crate::mcp::{css, tokens as mcp_tokens};
use crate::model::{Node, NodeId};
use crate::theme;
use crate::tokens::{self, TokenType};
use crate::ui::c32;
use egui::{RichText, Ui};

enum Pick {
    Link(String),
    Unlink,
}

/// The tokens of type `kind`, with `current` ticked, and an Unlink item when `linked`.
fn menu(
    ui: &mut Ui,
    ed: &Editor,
    kind: TokenType,
    current: Option<&str>,
    linked: bool,
) -> Option<Pick> {
    let mut out = None;
    ui.set_min_width(180.0);
    let list: Vec<_> = ed.tokens.iter().filter(|t| t.kind == kind).collect();
    if list.is_empty() {
        ui.label(
            RichText::new(format!(
                "No {} tokens yet. Deselect everything to add them in the Tokens section.",
                kind.as_str()
            ))
            .size(theme::SECONDARY)
            .color(theme::pal(ui).secondary),
        );
    }
    for t in list {
        let value = ed.tokens.resolve(&t.name).unwrap_or_else(|e| e);
        let on = current == Some(t.name.as_str());
        let r = ui
            .horizontal(|ui| {
                if kind == TokenType::Color {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    if let Some(c) = css::color(&value) {
                        ui.painter().rect_filled(rect, 3.0, c32(c));
                    }
                }
                let r = ui.selectable_label(on, RichText::new(&t.name).monospace());
                ui.label(RichText::new(&value).monospace().weak());
                r
            })
            .inner;
        if r.clicked() && !on {
            out = Some(Pick::Link(t.name.clone()));
        }
    }
    if linked {
        ui.separator();
        if ui
            .button("Unlink")
            .on_hover_text("Keep the current value without the token")
            .clicked()
        {
            out = Some(Pick::Unlink);
        }
    }
    out
}

/// The control for property `prop` (camelCase CSS) of the selection, occupying exact
/// `total_width` horizontally. When `first` has a token link on it, a chip with the token
/// name stands in for the field; otherwise `field` receives the inner width left after
/// reserving the trailing token button.
pub(super) fn field(
    ui: &mut Ui,
    ed: &mut Editor,
    ids: &[NodeId],
    first: &Node,
    prop: &str,
    total_width: f32,
    field: impl FnOnce(&mut Ui, &mut Editor, f32),
) {
    let Some(kind) = mcp_tokens::picker_type(prop) else {
        field(ui, ed, total_width);
        return;
    };
    let link = tokens::link_for(&first.tokens, prop).map(|(_, r)| r.clone());
    let pick = match &link {
        Some(r) => {
            let label = tokens::link_label(r);
            let name = (label.starts_with("--")).then_some(label.as_str());
            let p = theme::pal(ui);
            let swatch = (kind == TokenType::Color)
                .then(|| css::color(&r.applied))
                .flatten();
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(total_width, FIELD_H), egui::Sense::click());
            let fill = if resp.hovered() {
                theme::accent().gamma_multiply(0.26)
            } else {
                theme::accent().gamma_multiply(0.18)
            };
            ui.painter().rect(
                rect,
                theme::CONTROL_RADIUS,
                fill,
                egui::Stroke::new(1.0, theme::accent().gamma_multiply(0.6)),
                egui::StrokeKind::Inside,
            );
            let mut text_left = rect.left() + 8.0;
            if let Some(c) = swatch {
                let sw = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 6.0 + 7.0, rect.center().y),
                    egui::Vec2::splat(14.0),
                );
                egui::color_picker::show_color_at(ui.painter(), c32(c), sw);
                ui.painter().rect_stroke(
                    sw,
                    3.0,
                    egui::Stroke::new(1.0, p.control_border),
                    egui::StrokeKind::Inside,
                );
                text_left = sw.right() + 6.0;
            }
            let text_w = (rect.right() - 8.0 - text_left).max(0.0);
            let mut job = egui::text::LayoutJob::simple_singleline(
                label.clone(),
                egui::FontId::monospace(theme::SECONDARY + 1.0),
                p.text,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
            let galley = ui.painter().layout_job(job);
            ui.painter()
                .with_clip_rect(rect.intersect(ui.clip_rect()))
                .galley(
                    egui::pos2(text_left, rect.center().y - galley.size().y * 0.5),
                    galley,
                    p.text,
                );
            let resp = resp.on_hover_text(format!("{} = {}", r.raw, r.applied));
            egui::Popup::menu(&resp)
                .show(|ui| menu(ui, ed, kind, name, true))
                .and_then(|i| i.inner)
        }
        None => {
            let inner_w = (total_width - ACTION_W - GAP).max(32.0);
            field(ui, ed, inner_w);
            let resp = theme::icon_button(ui, theme::Icon::Diamond, ACTION_W, false)
                .on_hover_text("Use a design token");
            egui::Popup::menu(&resp)
                .show(|ui| menu(ui, ed, kind, None, false))
                .and_then(|i| i.inner)
        }
    };
    match pick {
        Some(Pick::Link(name)) => match mcp_tokens::link(ed, ids, prop, &name) {
            Ok(0) => ed.status = format!("{name} doesn't apply to the selection"),
            Ok(_) => ed.status = format!("Linked {name}"),
            Err(e) => ed.status = e,
        },
        Some(Pick::Unlink) => {
            mcp_tokens::unlink(ed, ids, prop);
            ed.status = "Unlinked token".into();
        }
        None => {}
    }
}
