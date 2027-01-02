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
use egui::Ui;

enum Pick {
    Link(String),
    Unlink,
}

/// The tokens of type `kind`, with `current` ticked, and an Unlink item when `linked`.
fn show_menu(
    ui: &Ui,
    trigger: &egui::Response,
    ed: &Editor,
    kind: TokenType,
    current: Option<&str>,
    linked: bool,
) -> Option<Pick> {
    let mut out = None;
    let mut unlink = false;
    let body_pick = crate::ui::dropdown::Dropdown::new(trigger)
        .min_width(216.0)
        .show_skeleton(
            ui,
            |_| {},
            |m| {
                let mut picked = None;
                let list: Vec<_> = ed.tokens.iter().filter(|t| t.kind == kind).collect();
                if list.is_empty() {
                    m.empty(&format!(
                        "No {} tokens yet. Deselect everything to add them in the Tokens section.",
                        kind.as_str()
                    ));
                }
                for t in list {
                    let value = ed.tokens.resolve(&t.name).unwrap_or_else(|e| e);
                    let on = current == Some(t.name.as_str());
                    let p = theme::pal(m.ui());
                    let (resp, _) = m.custom_row(on, |ui, content| {
                        let mut x = content.left();
                        let check_rect = egui::Rect::from_center_size(
                            egui::pos2(
                                x + crate::ui::dropdown::CHECK_SLOT * 0.5,
                                content.center().y,
                            ),
                            egui::Vec2::splat(crate::ui::dropdown::CHECK_SLOT),
                        );
                        if on {
                            crate::ui::dropdown::paint_check(ui.painter(), check_rect, p.text);
                        }
                        x = check_rect.right() + 6.0;
                        if kind == TokenType::Color {
                            let sw = egui::Rect::from_center_size(
                                egui::pos2(x + 6.0, content.center().y),
                                egui::vec2(12.0, 12.0),
                            );
                            if let Some(c) = css::color(&value) {
                                super::paint_swatch(ui.painter(), sw, c, 2.0, p.control_border);
                            }
                            x = sw.right() + 8.0;
                        }
                        let vg = ui.painter().layout_no_wrap(
                            value.clone(),
                            egui::FontId::monospace(theme::SECONDARY),
                            p.secondary,
                        );
                        let max_name_w = (content.right() - vg.size().x - 10.0 - x).max(40.0);
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            t.name.clone(),
                            egui::FontId::monospace(theme::BODY),
                            p.text,
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(max_name_w);
                        let ng = ui.painter().layout_job(job);
                        ui.painter().galley(
                            egui::pos2(x, content.center().y - ng.size().y * 0.5),
                            ng,
                            p.text,
                        );
                        ui.painter().galley(
                            egui::pos2(
                                content.right() - vg.size().x,
                                content.center().y - vg.size().y * 0.5,
                            ),
                            vg,
                            p.secondary,
                        );
                    });
                    if resp.clicked() {
                        if !on {
                            picked = Some(Pick::Link(t.name.clone()));
                        }
                        m.close();
                    }
                }
                picked
            },
            |m| {
                if linked {
                    m.separator();
                    if m.action("Unlink") {
                        unlink = true;
                    }
                }
            },
        )
        .flatten();
    if unlink {
        out = Some(Pick::Unlink);
    } else if body_pick.is_some() {
        out = body_pick;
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
                super::paint_swatch(ui.painter(), sw, c, 2.0, p.control_border);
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
            show_menu(ui, &resp, ed, kind, name, true)
        }
        None => {
            let inner_w = (total_width - ACTION_W - GAP).max(32.0);
            field(ui, ed, inner_w);
            let resp = theme::icon_button(ui, theme::Icon::Diamond, ACTION_W, false)
                .on_hover_text("Use a design token");
            show_menu(ui, &resp, ed, kind, None, false)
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
