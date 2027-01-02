use super::{Player, ensure_prototype, root_frame_for, save};
use crate::editor::Editor;
use crate::geom::v2;
use crate::model::NodeId;
use crate::model::prototype::{ActionKind, Easing, Interaction, ScreenTransition, Trigger};
use crate::theme;
use crate::ui::UiState;
use egui::epaint::CubicBezierShape;
use egui::{Align2, Color32, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

const OVERLAY_COLOR: Color32 = Color32::from_rgb(0x93, 0x33, 0xea);
const BACK_COLOR: Color32 = Color32::from_rgb(0x64, 0x74, 0x8b);

fn to_screen(ed: &Editor, canvas: Rect, x: f64, y: f64) -> Pos2 {
    let s = ed.camera.world_to_screen(v2(x, y));
    canvas.min + vec2(s.x as f32, s.y as f32)
}

fn rect_to_screen(ed: &Editor, canvas: Rect, r: crate::geom::Rect) -> Rect {
    Rect::from_min_max(
        to_screen(ed, canvas, r.x, r.y),
        to_screen(ed, canvas, r.right(), r.bottom()),
    )
}

fn bezier_points(a: Pos2, b: Pos2) -> [Pos2; 4] {
    let dx = (b.x - a.x).abs();
    let dir = if b.x >= a.x { 1.0 } else { -1.0 };
    let pull = (dx * 0.45).clamp(42.0, 180.0);
    [
        a,
        pos2(a.x + pull * dir, a.y),
        pos2(b.x - pull * dir, b.y),
        b,
    ]
}

fn eval_cubic(pts: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let b0 = u * u * u;
    let b1 = 3.0 * u * u * t;
    let b2 = 3.0 * u * t * t;
    let b3 = t * t * t;
    pos2(
        b0 * pts[0].x + b1 * pts[1].x + b2 * pts[2].x + b3 * pts[3].x,
        b0 * pts[0].y + b1 * pts[1].y + b2 * pts[2].y + b3 * pts[3].y,
    )
}

fn dist_to_bezier(pts: [Pos2; 4], p: Pos2) -> f32 {
    let mut best = f32::INFINITY;
    for i in 0..=20 {
        let q = eval_cubic(pts, i as f32 / 20.0);
        best = best.min(q.distance(p));
    }
    best
}

fn draw_arrowhead(painter: &egui::Painter, tip: Pos2, from: Pos2, color: Color32) {
    let v = tip - from;
    let len = v.length().max(0.001);
    let dir = v / len;
    let perp = vec2(-dir.y, dir.x);
    let back = tip - dir * 8.0;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, back + perp * 4.5, back - perp * 4.5],
        color,
        Stroke::NONE,
    ));
}

fn draw_dashed_hline(painter: &egui::Painter, x0: f32, x1: f32, y: f32, stroke: Stroke) {
    let mut x = x0;
    let dash = 6.0;
    let gap = 4.0;
    while x < x1 {
        let end = (x + dash).min(x1);
        painter.line_segment([pos2(x, y), pos2(end, y)], stroke);
        x += dash + gap;
    }
}

/// Interactive prototype overlay rendered over the editor canvas while in Prototype mode.
pub fn canvas_overlay(ctx: &egui::Context, ed: &mut Editor, st: &mut UiState, canvas: Rect) {
    if !st.workspace.is_prototype_mode() || st.preview || !canvas.is_positive() {
        st.prototype.dragging_from = None;
        return;
    }

    let mut launch: Option<NodeId> = None;
    let mut select_source: Option<(NodeId, usize)> = None;
    let mut wire_new: Option<(NodeId, NodeId)> = None;

    egui::Area::new(Id::new("prototype-canvas-overlay"))
        .order(Order::Middle)
        .fade_in(false)
        .fixed_pos(canvas.min)
        .show(ctx, |ui| {
            ui.set_clip_rect(canvas);
            ui.allocate_rect(canvas, Sense::hover());
            let painter = ui.painter().with_clip_rect(canvas);
            let roots = ed.doc.root.clone();

            // 1. Scroll fold guides and flow start badges.
            let mut flow_num = 1;
            for &rid in &roots {
                let Some(node) = ed.doc.get(rid) else {
                    continue;
                };
                if !node.is_frame() || !node.visible {
                    continue;
                }
                let Some(wr) = ed.doc.world_rect(rid) else {
                    continue;
                };
                let sr = rect_to_screen(ed, canvas, wr);

                if let Some(proto) = &node.prototype {
                    if proto.scroll.allows_y() {
                        let (_, vp_h) = proto.device.size(
                            wr,
                            proto.scroll,
                            proto.viewport_width,
                            proto.viewport_height,
                        );
                        if vp_h + 1.0 < wr.h {
                            let y = to_screen(ed, canvas, wr.x, wr.y + vp_h).y;
                            let stroke = Stroke::new(1.0, theme::accent().gamma_multiply(0.7));
                            draw_dashed_hline(&painter, sr.left(), sr.right(), y, stroke);
                            let label_rect = Rect::from_min_size(
                                pos2(sr.left() + 6.0, y - 16.0),
                                vec2(58.0, 14.0),
                            );
                            painter.rect_filled(
                                label_rect,
                                3.0,
                                theme::accent().gamma_multiply(0.9),
                            );
                            painter.text(
                                label_rect.center(),
                                Align2::CENTER_CENTER,
                                "Scroll fold",
                                egui::FontId::proportional(9.5),
                                Color32::WHITE,
                            );
                        }
                    }

                    if proto.flow_start {
                        let label = if proto.flow_name.trim().is_empty() {
                            format!("Flow {flow_num}")
                        } else {
                            proto.flow_name.clone()
                        };
                        flow_num += 1;
                        let font = theme::semibold(10.5);
                        let galley = painter.layout_no_wrap(label, font, Color32::WHITE);
                        let pill_w = galley.size().x + 24.0;
                        let pill = Rect::from_min_size(
                            pos2(sr.left(), sr.top() - 50.0),
                            vec2(pill_w, 20.0),
                        );
                        let resp =
                            ui.interact(pill, Id::new(("proto-flow-badge", rid)), Sense::click());
                        let fill = if resp.hovered() {
                            theme::blend(theme::accent(), Color32::from_white_alpha(28))
                        } else {
                            theme::accent()
                        };
                        painter.rect_filled(pill, 4.0, fill);
                        super::player::draw_play_triangle(
                            &painter,
                            pos2(pill.left() + 10.0, pill.center().y),
                            7.0,
                            Color32::WHITE,
                        );
                        painter.galley(
                            pos2(pill.left() + 18.0, pill.center().y - galley.size().y * 0.5),
                            galley,
                            Color32::WHITE,
                        );
                        if resp.on_hover_text("Play this flow").clicked() {
                            launch = Some(rid);
                        }
                    }
                }
            }

            // 2. Bezier interaction noodles across frames.
            let pointer_pos = ui.input(|i| i.pointer.hover_pos());
            let clicked = ui.input(|i| i.pointer.primary_clicked());
            for &rid in &roots {
                let Some(proto) = ed.doc.get(rid).and_then(|n| n.prototype.as_ref()) else {
                    continue;
                };
                for st_def in &proto.states {
                    for (idx, item) in st_def.effective_interactions().into_iter().enumerate() {
                        let Some(src_wr) = ed.doc.world_rect(item.source) else {
                            continue;
                        };
                        let src_sr = rect_to_screen(ed, canvas, src_wr);
                        let selected = st.prototype.selected_interaction
                            == Some((item.source, idx))
                            || ed.selection.first() == Some(&item.source);
                        match item.action {
                            ActionKind::Navigate { target, .. }
                            | ActionKind::OpenOverlay { target, .. } => {
                                let Some(dst_wr) = ed.doc.world_rect(target) else {
                                    continue;
                                };
                                let dst_sr = rect_to_screen(ed, canvas, dst_wr);
                                let start = if dst_sr.center().x >= src_sr.center().x {
                                    src_sr.right_center()
                                } else {
                                    src_sr.left_center()
                                };
                                let end = if dst_sr.center().x >= src_sr.center().x {
                                    pos2(
                                        dst_sr.left(),
                                        dst_sr
                                            .center()
                                            .y
                                            .clamp(dst_sr.top() + 18.0, dst_sr.bottom() - 18.0),
                                    )
                                } else {
                                    pos2(
                                        dst_sr.right(),
                                        dst_sr
                                            .center()
                                            .y
                                            .clamp(dst_sr.top() + 18.0, dst_sr.bottom() - 18.0),
                                    )
                                };
                                let base_color =
                                    if matches!(item.action, ActionKind::OpenOverlay { .. }) {
                                        OVERLAY_COLOR
                                    } else {
                                        theme::accent()
                                    };
                                let pts = bezier_points(start, end);
                                let hovered =
                                    pointer_pos.is_some_and(|p| dist_to_bezier(pts, p) <= 8.0);
                                let stroke_w = if selected || hovered { 2.6 } else { 1.7 };
                                let color = if selected || hovered {
                                    base_color
                                } else {
                                    base_color.gamma_multiply(0.8)
                                };
                                painter.circle_filled(start, 3.5, color);
                                painter.add(CubicBezierShape::from_points_stroke(
                                    pts,
                                    false,
                                    Color32::TRANSPARENT,
                                    Stroke::new(stroke_w, color),
                                ));
                                let pre = eval_cubic(pts, 0.94);
                                draw_arrowhead(&painter, end, pre, color);
                                if hovered && clicked && st.prototype.dragging_from.is_none() {
                                    select_source = Some((item.source, idx));
                                }
                            }
                            ActionKind::Back { .. } => {
                                let badge = Rect::from_center_size(
                                    pos2(src_sr.right() + 14.0, src_sr.center().y),
                                    vec2(20.0, 16.0),
                                );
                                painter.rect_filled(badge, 4.0, BACK_COLOR);
                                painter.text(
                                    badge.center(),
                                    Align2::CENTER_CENTER,
                                    "←",
                                    theme::semibold(10.0),
                                    Color32::WHITE,
                                );
                            }
                            ActionKind::CloseOverlay | ActionKind::Morph { .. } => {}
                        }
                    }
                }
            }

            // 3. Draggable `+` wiring handle on the single selected node.
            if ed.selection.len() == 1
                && let Some(&sel_id) = ed.selection.first()
                && let Some(sel_wr) = ed.doc.world_rect(sel_id)
                && root_frame_for(&ed.doc, sel_id).is_some()
            {
                let sel_sr = rect_to_screen(ed, canvas, sel_wr);
                let handle_center = pos2(sel_sr.right() + 18.0, sel_sr.center().y);
                let handle_rect = Rect::from_center_size(handle_center, vec2(18.0, 18.0));
                let resp = ui.interact(
                    handle_rect,
                    Id::new(("proto-wire-handle", sel_id)),
                    Sense::click_and_drag(),
                );
                let active_drag = st.prototype.dragging_from == Some(sel_id);
                let fill = if resp.hovered() || active_drag {
                    theme::accent()
                } else {
                    Color32::WHITE
                };
                let stroke = Stroke::new(1.5, theme::accent());
                let ink = if resp.hovered() || active_drag {
                    Color32::WHITE
                } else {
                    theme::accent()
                };
                painter.circle(handle_center, 7.5, fill, stroke);
                painter.line_segment(
                    [
                        handle_center + vec2(-3.5, 0.0),
                        handle_center + vec2(3.5, 0.0),
                    ],
                    Stroke::new(1.5, ink),
                );
                painter.line_segment(
                    [
                        handle_center + vec2(0.0, -3.5),
                        handle_center + vec2(0.0, 3.5),
                    ],
                    Stroke::new(1.5, ink),
                );
                if resp.drag_started() {
                    st.prototype.dragging_from = Some(sel_id);
                }
                let _ = resp.on_hover_text("Drag to another frame to link on click");
            }

            // 4. Live drag noodle and target highlight.
            if let Some(src_id) = st.prototype.dragging_from {
                let src_root = root_frame_for(&ed.doc, src_id);
                let start = ed
                    .doc
                    .world_rect(src_id)
                    .map(|wr| rect_to_screen(ed, canvas, wr).right_center())
                    .unwrap_or(canvas.center());
                let end = ui
                    .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()))
                    .unwrap_or(start);
                let hovered_target = roots.iter().copied().find(|&rid| {
                    Some(rid) != src_root
                        && ed.doc.get(rid).is_some_and(|n| n.is_frame() && n.visible)
                        && ed
                            .doc
                            .world_rect(rid)
                            .is_some_and(|wr| rect_to_screen(ed, canvas, wr).contains(end))
                });
                if let Some(tid) = hovered_target
                    && let Some(twr) = ed.doc.world_rect(tid)
                {
                    let tsr = rect_to_screen(ed, canvas, twr);
                    painter.rect_stroke(
                        tsr,
                        4.0,
                        Stroke::new(2.5, theme::accent()),
                        StrokeKind::Outside,
                    );
                }
                let pts = bezier_points(start, end);
                painter.add(CubicBezierShape::from_points_stroke(
                    pts,
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(2.0, theme::accent()),
                ));
                let pre = eval_cubic(pts, 0.92);
                draw_arrowhead(&painter, end, pre, theme::accent());

                if ui.input(|i| i.pointer.any_released()) {
                    st.prototype.dragging_from = None;
                    if let Some(tid) = hovered_target {
                        wire_new = Some((src_id, tid));
                    }
                }
            }
        });

    if let Some((src, idx)) = select_source {
        ed.selection = vec![src];
        st.prototype.selected_interaction = Some((src, idx));
        ed.revision += 1;
    }
    if let Some((src, target)) = wire_new
        && let Some(root) = root_frame_for(&ed.doc, src)
    {
        let mut flow = ensure_prototype(&ed.doc, root);
        let any_start = ed.doc.root.iter().any(|&id| {
            ed.doc
                .get(id)
                .and_then(|n| n.prototype.as_ref())
                .is_some_and(|p| p.flow_start)
        });
        if !any_start {
            flow.flow_start = true;
        }
        let st_idx = st
            .prototype
            .state_index
            .min(flow.states.len().saturating_sub(1));
        flow.states[st_idx].migrate_legacy();
        flow.states[st_idx].interactions.push(Interaction {
            source: src,
            trigger: Trigger::Click,
            action: ActionKind::Navigate {
                target,
                transition: ScreenTransition::Dissolve,
                duration_ms: 260,
                easing: Easing::EaseInOut,
                preserve_scroll: false,
            },
        });
        save(ed, root, flow);
        ed.selection = vec![src];
        ed.status = "Linked interaction".into();
    }
    if let Some(frame) = launch
        && let Some(player) = Player::new(&ed.doc, frame)
    {
        st.player = Some(player);
        st.preview = true;
    }
}
