//! Shared dropdown and menu skeleton with concentric radii, uniform row rhythm,
//! composable header/body/footer slots, and a short open fade.

use crate::theme::{self, Icon};
use egui::{
    Align, Color32, FontId, Id, Layout, Margin, Rect, Response, Sense, Stroke, Ui, pos2, vec2,
};

pub const ROW_H: f32 = 28.0;
pub const ROW_GAP: f32 = 2.0;
pub const ROW_PAD_X: f32 = 10.0;
pub const MIN_W: f32 = 168.0;
pub const MAX_H: f32 = 280.0;
pub const CHECK_SLOT: f32 = 14.0;
pub const ANIM_SECS: f32 = 0.12;

/// Outer frame for dropdowns and popovers: `MENU_RADIUS = MENU_ITEM_RADIUS + MENU_PADDING`.
pub fn menu_frame(ui: &Ui) -> egui::Frame {
    let p = theme::pal(ui);
    egui::Frame::NONE
        .fill(p.popover)
        .stroke(Stroke::new(1.0, p.control_border))
        .corner_radius(theme::MENU_RADIUS)
        .inner_margin(Margin::same(theme::MENU_PADDING))
        .shadow(ui.visuals().popup_shadow)
}

/// Smooth open progress in `0.0..=1.0`, reset instantly when the popup closes so
/// every reopen glides in fresh. Returns `1.0` when animations are disabled.
fn open_opacity(ui: &Ui, id: Id) -> f32 {
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let anim_id = id.with("dropdown-open-fade");
    let dur = ui.style().animation_time.min(ANIM_SECS);
    if !open {
        let _ = ui.ctx().animate_bool_with_time(anim_id, false, 0.0);
        return 0.0;
    }
    if dur <= 0.0 {
        return 1.0;
    }
    let t = ui.ctx().animate_bool_with_time(anim_id, true, dur);
    t * t * (3.0 - 2.0 * t)
}

/// Paint a centered check mark inside `rect`.
pub fn paint_check(painter: &egui::Painter, rect: Rect, color: Color32) {
    let glyph = Rect::from_center_size(rect.center(), egui::Vec2::splat(12.0));
    theme::paint_icon(painter, glyph, Icon::Check, color);
}

/// Paint a centered submenu chevron inside `rect`.
pub fn paint_chevron(painter: &egui::Painter, rect: Rect, color: Color32) {
    let glyph = Rect::from_center_size(rect.center(), egui::Vec2::splat(12.0));
    theme::paint_icon(painter, glyph, Icon::ChevronRight, color);
}

/// Search field styled to sit in a [`Dropdown::show_skeleton`] header slot.
pub fn search_input(ui: &mut Ui, id: Id, query: &mut String, hint: &str) -> Response {
    let p = theme::pal(ui);
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::hover());
    let has_focus = ui.memory(|m| m.has_focus(id));
    let border = if has_focus { p.focus } else { p.control_border };
    ui.painter().rect(
        rect,
        theme::MENU_ITEM_RADIUS,
        p.field,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + 14.0, rect.center().y),
        egui::Vec2::splat(13.0),
    );
    theme::paint_icon(ui.painter(), icon_rect, Icon::Search, p.icon_muted);
    let edit_rect = Rect::from_min_max(
        pos2(rect.left() + 26.0, rect.top()),
        pos2(rect.right() - 8.0, rect.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(edit_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
    child.visuals_mut().text_edit_bg_color = Some(Color32::TRANSPARENT);
    child.visuals_mut().selection.stroke = Stroke::NONE;
    child.add(
        egui::TextEdit::singleline(query)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint_text(hint)
            .vertical_align(Align::Center)
            .min_size(vec2(child.available_width(), ROW_H))
            .desired_width(child.available_width()),
    )
}

/// Configurable dropdown builder layered over `egui::Popup::menu`.
pub struct Dropdown<'a> {
    trigger: &'a Response,
    id: Id,
    min_width: f32,
    max_height: f32,
    close_behavior: egui::PopupCloseBehavior,
    scrollable: bool,
    gap: f32,
}

impl<'a> Dropdown<'a> {
    pub fn new(trigger: &'a Response) -> Self {
        Self {
            trigger,
            id: egui::Popup::default_response_id(trigger),
            min_width: trigger.rect.width().max(MIN_W),
            max_height: MAX_H,
            close_behavior: egui::PopupCloseBehavior::CloseOnClick,
            scrollable: true,
            gap: 4.0,
        }
    }

    pub fn id(mut self, id: Id) -> Self {
        self.id = id;
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width.max(MIN_W);
        self
    }

    pub fn exact_min_width(mut self, width: f32) -> Self {
        self.min_width = width.max(0.0);
        self
    }

    pub fn auto_width(mut self) -> Self {
        self.min_width = 0.0;
        self
    }

    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = height.max(ROW_H * 2.0);
        self
    }

    pub fn close_on_click_outside(mut self) -> Self {
        self.close_behavior = egui::PopupCloseBehavior::CloseOnClickOutside;
        self
    }

    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    fn popup(self, ui: &Ui) -> (egui::Popup<'a>, Id, f32, f32, bool, f32) {
        let opacity = open_opacity(ui, self.id);
        let open = egui::Popup::is_id_open(ui.ctx(), self.id);
        let width_id = self.id.with("menu-w");
        if !open {
            ui.data_mut(|d| d.remove::<f32>(width_id));
        }
        let pad = f32::from(theme::MENU_PADDING) * 2.0;
        let inner_min_w = (self.min_width - pad).max(0.0);
        let popup = egui::Popup::menu(self.trigger)
            .id(self.id)
            .gap(self.gap)
            .frame(menu_frame(ui))
            .close_behavior(self.close_behavior);
        (
            popup,
            width_id,
            opacity,
            inner_min_w,
            self.scrollable,
            self.max_height,
        )
    }

    /// Show a standard list menu inside the shared skeleton.
    pub fn show<R>(self, ui: &Ui, body: impl FnOnce(&mut MenuUi<'_>) -> R) -> Option<R> {
        self.show_skeleton(ui, |_| {}, body, |_| {})
    }

    /// Show a dropdown with optional `header`, scrollable `body`, and `footer` slots.
    pub fn show_skeleton<R>(
        self,
        ui: &Ui,
        header: impl FnOnce(&mut Ui),
        body: impl FnOnce(&mut MenuUi<'_>) -> R,
        footer: impl FnOnce(&mut MenuUi<'_>),
    ) -> Option<R> {
        let (popup, width_id, opacity, inner_min_w, scrollable, max_h) = self.popup(ui);
        popup
            .show(|ui| {
                let max_w_cap = (ui.ctx().content_rect().width() - 24.0).max(MIN_W);
                let prev_w = ui.data(|d| d.get_temp::<f32>(width_id)).unwrap_or(0.0);
                let target_w = prev_w.max(inner_min_w).min(max_w_cap);
                if target_w > 0.0 {
                    ui.set_min_width(target_w);
                }
                ui.multiply_opacity(opacity);
                ui.spacing_mut().item_spacing = vec2(6.0, ROW_GAP);
                let header_w = if target_w > 0.0 {
                    target_w
                } else {
                    inner_min_w.max(MIN_W)
                };
                ui.allocate_ui(vec2(header_w, 0.0), header);
                let mut measured_w = inner_min_w;
                let out = if scrollable {
                    egui::ScrollArea::vertical()
                        .max_height(max_h)
                        .auto_shrink([true, true])
                        .show(ui, |ui| {
                            let (res, w) = MenuUi::run_measured(ui, target_w, max_w_cap, body);
                            measured_w = measured_w.max(w);
                            res
                        })
                        .inner
                } else {
                    let (res, w) = MenuUi::run_measured(ui, target_w, max_w_cap, body);
                    measured_w = measured_w.max(w);
                    res
                };
                let (_, footer_w) = MenuUi::run_measured(ui, target_w, max_w_cap, footer);
                measured_w = measured_w.max(footer_w).min(max_w_cap);
                if measured_w > 0.0 {
                    ui.data_mut(|d| d.insert_temp(width_id, measured_w));
                    if (measured_w - prev_w).abs() > 0.5 {
                        ui.ctx().request_repaint();
                    }
                }
                out
            })
            .map(|r| r.inner)
    }

    /// Show arbitrary popover content (color pickers, emoji strips) inside the same
    /// concentric shell, gap, and open fade.
    pub fn show_custom<R>(self, ui: &Ui, body: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let (popup, _, opacity, inner_min_w, _, _) = self.popup(ui);
        popup
            .show(|ui| {
                if inner_min_w > 0.0 {
                    ui.set_min_width(inner_min_w);
                }
                ui.multiply_opacity(opacity);
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                body(ui)
            })
            .map(|r| r.inner)
    }
}

/// Interior builder for rows inside a [`Dropdown`], submenu, or context menu.
pub struct MenuUi<'a> {
    ui: &'a mut Ui,
    target_w: f32,
    max_w_cap: f32,
    max_w: f32,
}

impl<'a> MenuUi<'a> {
    fn run_measured<R>(
        ui: &mut Ui,
        target_w: f32,
        max_w_cap: f32,
        f: impl FnOnce(&mut MenuUi<'_>) -> R,
    ) -> (R, f32) {
        ui.spacing_mut().item_spacing = vec2(6.0, ROW_GAP);
        let mut menu = MenuUi {
            ui,
            target_w,
            max_w_cap,
            max_w: 0.0,
        };
        let out = f(&mut menu);
        (out, menu.max_w)
    }

    /// Wrap an existing menu/submenu/context-menu `Ui` with the shared row rhythm.
    pub fn inside_ui<R>(ui: &'a mut Ui, f: impl FnOnce(&mut MenuUi<'_>) -> R) -> R {
        let width_id = ui.id().with("menu-w");
        let max_w_cap = (ui.ctx().content_rect().width() - 24.0).max(MIN_W);
        let prev_w = ui.data(|d| d.get_temp::<f32>(width_id)).unwrap_or(0.0);
        let target_w = prev_w.min(max_w_cap);
        let (out, measured_w) = Self::run_measured(ui, target_w, max_w_cap, f);
        if measured_w > 0.0 {
            ui.data_mut(|d| d.insert_temp(width_id, measured_w));
            if (measured_w - prev_w).abs() > 0.5 {
                ui.ctx().request_repaint();
            }
        }
        out
    }

    fn row_width(&mut self, min_w: f32) -> f32 {
        let w = self.target_w.max(min_w).min(self.max_w_cap);
        self.max_w = self.max_w.max(w);
        w
    }

    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    pub fn close(&mut self) {
        self.ui.close();
    }

    fn row_fill(&self, selected: bool, resp: &Response) -> Color32 {
        let p = theme::pal(self.ui);
        if resp.is_pointer_button_down_on() {
            if selected {
                theme::blend(p.selected, p.pressed)
            } else {
                p.pressed
            }
        } else if resp.hovered() {
            if selected {
                theme::blend(p.selected, p.hover)
            } else {
                p.hover
            }
        } else if selected {
            p.selected
        } else {
            Color32::TRANSPARENT
        }
    }

    /// A selectable option with a reserved check-mark slot so labels stay aligned.
    pub fn option(&mut self, selected: bool, label: &str) -> bool {
        self.option_with(selected, label, None)
    }

    /// A selectable option with optional muted trailing text (hint, shortcut, or value).
    pub fn option_with(&mut self, selected: bool, label: &str, trailing: Option<&str>) -> bool {
        let p = theme::pal(self.ui);
        let label_font = FontId::proportional(theme::BODY);
        let trail_font = FontId::proportional(theme::SECONDARY);
        let label_galley = self
            .ui
            .painter()
            .layout_no_wrap(label.to_string(), label_font, p.text);
        let trail_galley = trailing.map(|t| {
            self.ui
                .painter()
                .layout_no_wrap(t.to_string(), trail_font, p.secondary)
        });
        let trail_w = trail_galley.as_ref().map_or(0.0, |g| g.size().x + 12.0);
        let min_w = ROW_PAD_X + CHECK_SLOT + 6.0 + label_galley.size().x + trail_w + ROW_PAD_X;
        let w = self.row_width(min_w);
        let (rect, resp) = self.ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        if self.ui.is_rect_visible(rect) {
            let fill = self.row_fill(selected, &resp);
            if fill != Color32::TRANSPARENT {
                self.ui
                    .painter()
                    .rect_filled(rect, theme::MENU_ITEM_RADIUS, fill);
            }
            if selected {
                let check = Rect::from_center_size(
                    pos2(rect.left() + ROW_PAD_X + CHECK_SLOT * 0.5, rect.center().y),
                    vec2(CHECK_SLOT, CHECK_SLOT),
                );
                paint_check(self.ui.painter(), check, p.text);
            }
            let text_x = rect.left() + ROW_PAD_X + CHECK_SLOT + 6.0;
            let max_label_w = (rect.right() - ROW_PAD_X - trail_w - text_x).max(0.0);
            let label_rect = Rect::from_min_max(
                pos2(text_x, rect.top()),
                pos2((text_x + max_label_w).max(text_x), rect.bottom()),
            );
            self.ui
                .painter()
                .with_clip_rect(label_rect.intersect(self.ui.clip_rect()))
                .galley(
                    pos2(text_x, rect.center().y - label_galley.size().y * 0.5),
                    label_galley,
                    p.text,
                );
            if let Some(tg) = trail_galley {
                self.ui.painter().galley(
                    pos2(
                        rect.right() - ROW_PAD_X - tg.size().x,
                        rect.center().y - tg.size().y * 0.5,
                    ),
                    tg,
                    p.secondary,
                );
            }
        }
        let clicked = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        if clicked {
            self.ui.close();
        }
        clicked
    }

    /// A plain action row that closes the menu on click.
    pub fn action(&mut self, label: &str) -> bool {
        self.action_inner(None, label, None)
    }

    /// An action row with a right-aligned shortcut string.
    pub fn action_shortcut(&mut self, label: &str, shortcut: &str) -> bool {
        self.action_inner(None, label, (!shortcut.is_empty()).then_some(shortcut))
    }

    /// An action row with a leading icon and optional right-aligned shortcut string.
    pub fn action_icon(&mut self, icon: Icon, label: &str, shortcut: Option<&str>) -> bool {
        self.action_inner(Some(icon), label, shortcut.filter(|s| !s.is_empty()))
    }

    fn action_inner(&mut self, icon: Option<Icon>, label: &str, shortcut: Option<&str>) -> bool {
        let p = theme::pal(self.ui);
        let label_font = FontId::proportional(theme::BODY);
        let sc_font = FontId::proportional(theme::SECONDARY);
        let label_galley = self
            .ui
            .painter()
            .layout_no_wrap(label.to_string(), label_font, p.text);
        let sc_galley = shortcut.map(|s| {
            self.ui
                .painter()
                .layout_no_wrap(s.to_string(), sc_font, p.secondary)
        });
        let lead = if icon.is_some() {
            CHECK_SLOT + 8.0
        } else {
            0.0
        };
        let trail_w = sc_galley.as_ref().map_or(0.0, |g| g.size().x + 16.0);
        let min_w = ROW_PAD_X + lead + label_galley.size().x + trail_w + ROW_PAD_X;
        let w = self.row_width(min_w);
        let (rect, resp) = self.ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        if self.ui.is_rect_visible(rect) {
            let fill = self.row_fill(false, &resp);
            if fill != Color32::TRANSPARENT {
                self.ui
                    .painter()
                    .rect_filled(rect, theme::MENU_ITEM_RADIUS, fill);
            }
            if let Some(icon) = icon {
                let icon_rect = Rect::from_center_size(
                    pos2(rect.left() + ROW_PAD_X + CHECK_SLOT * 0.5, rect.center().y),
                    vec2(14.0, 14.0),
                );
                theme::paint_icon(
                    self.ui.painter(),
                    icon_rect,
                    icon,
                    if resp.hovered() { p.text } else { p.icon_muted },
                );
            }
            let text_x = rect.left() + ROW_PAD_X + lead;
            self.ui.painter().galley(
                pos2(text_x, rect.center().y - label_galley.size().y * 0.5),
                label_galley,
                p.text,
            );
            if let Some(sg) = sc_galley {
                self.ui.painter().galley(
                    pos2(
                        rect.right() - ROW_PAD_X - sg.size().x,
                        rect.center().y - sg.size().y * 0.5,
                    ),
                    sg,
                    p.secondary,
                );
            }
        }
        let clicked = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        if clicked {
            self.ui.close();
        }
        clicked
    }

    /// A boolean toggle row rendered with the same check-mark alignment as [`Self::option`].
    pub fn toggle(&mut self, checked: &mut bool, label: &str) -> bool {
        if self.option(*checked, label) {
            *checked = !*checked;
            true
        } else {
            false
        }
    }

    /// A submenu row with a trailing chevron and concentric submenu panel.
    pub fn submenu(&mut self, label: &str, body: impl FnOnce(&mut MenuUi<'_>)) {
        let p = theme::pal(self.ui);
        let label_galley = self.ui.painter().layout_no_wrap(
            label.to_string(),
            FontId::proportional(theme::BODY),
            p.text,
        );
        let min_w = ROW_PAD_X + label_galley.size().x + 12.0 + CHECK_SLOT + ROW_PAD_X;
        let w = self.row_width(min_w);
        let (rect, resp) = self.ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        let sub_id = egui::containers::menu::SubMenu::id_from_widget_id(resp.id);
        let open = egui::Popup::is_id_open(self.ui.ctx(), sub_id);
        if self.ui.is_rect_visible(rect) {
            let fill = self.row_fill(open, &resp);
            if fill != Color32::TRANSPARENT {
                self.ui
                    .painter()
                    .rect_filled(rect, theme::MENU_ITEM_RADIUS, fill);
            }
            self.ui.painter().galley(
                pos2(
                    rect.left() + ROW_PAD_X,
                    rect.center().y - label_galley.size().y * 0.5,
                ),
                label_galley,
                p.text,
            );
            let chev = Rect::from_center_size(
                pos2(rect.right() - ROW_PAD_X - 5.0, rect.center().y),
                vec2(CHECK_SLOT, CHECK_SLOT),
            );
            paint_chevron(self.ui.painter(), chev, p.icon_muted);
        }
        egui::containers::menu::SubMenu::new().show(self.ui, &resp, |ui| {
            let inner_min_w = (MIN_W - f32::from(theme::MENU_PADDING) * 2.0).max(0.0);
            ui.set_min_width(inner_min_w);
            MenuUi::inside_ui(ui, body);
        });
    }

    /// A muted section heading above a group of options (for example `Layer` / `Backdrop`).
    pub fn section(&mut self, title: &str) {
        let p = theme::pal(self.ui);
        let g = self.ui.painter().layout_no_wrap(
            title.to_string(),
            theme::semibold(theme::SECONDARY),
            p.secondary,
        );
        let min_w = (ROW_PAD_X + g.size().x + ROW_PAD_X).max(80.0);
        let w = self.row_width(min_w);
        let (rect, _) = self.ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
        if self.ui.is_rect_visible(rect) {
            self.ui.painter().galley(
                pos2(
                    rect.left() + ROW_PAD_X,
                    rect.center().y - g.size().y * 0.5 + 1.0,
                ),
                g,
                p.secondary,
            );
        }
    }

    /// Hairline separator inset cleanly inside the menu shell.
    pub fn separator(&mut self) {
        let p = theme::pal(self.ui);
        let w = self.target_w.max(24.0).min(self.max_w_cap);
        let (rect, _) = self.ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
        if self.ui.is_rect_visible(rect) {
            let inset = 4.0;
            self.ui.painter().hline(
                (rect.left() + inset)..=(rect.right() - inset),
                rect.center().y,
                Stroke::new(1.0, p.separator),
            );
        }
    }

    /// Muted empty-state copy aligned with menu rows.
    pub fn empty(&mut self, text: &str) {
        let p = theme::pal(self.ui);
        egui::Frame::NONE
            .inner_margin(Margin::symmetric(ROW_PAD_X as i8, 8))
            .show(self.ui, |ui| {
                ui.label(
                    egui::RichText::new(text)
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
            });
    }

    /// Custom row inheriting concentric hover/selected chrome and horizontal padding.
    pub fn custom_row<R>(
        &mut self,
        selected: bool,
        add: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> (Response, R) {
        let min_w = MIN_W - f32::from(theme::MENU_PADDING) * 2.0;
        let w = self.row_width(min_w);
        let (rect, resp) = self.ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        let fill = self.row_fill(selected, &resp);
        if fill != Color32::TRANSPARENT {
            self.ui
                .painter()
                .rect_filled(rect, theme::MENU_ITEM_RADIUS, fill);
        }
        let content = rect.shrink2(vec2(ROW_PAD_X, 0.0));
        let mut child = self.ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let out = add(&mut child, content);
        (resp.on_hover_cursor(egui::CursorIcon::PointingHand), out)
    }
}
