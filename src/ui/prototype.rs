use super::inspector;
use crate::editor::{Editor, hit};
use crate::geom::{Camera, V2, v2};
use crate::model::document::Document;
use crate::model::prototype::{LayerOverride, Pose, Prototype, State, Transition};
use crate::model::{NodeId, NodeKind};
use egui::Ui;
use std::collections::BTreeMap;
use std::sync::Arc;

enum ClickAction {
    Morph(Transition),
    Navigate(NodeId),
}

pub struct Player {
    source: Arc<Document>,
    entry: NodeId,
    frame: NodeId,
    base: Document,
    pub doc: Arc<Document>,
    flow: Prototype,
    state: usize,
    poses: BTreeMap<NodeId, (Pose, Pose)>,
    started: f64,
    duration: f64,
}

impl Player {
    pub fn new(doc: &Document, frame: NodeId) -> Option<Self> {
        if !Self::can_start(doc, frame) {
            return None;
        }
        Self::screen(Arc::new(doc.clone()), frame, frame)
    }

    pub(super) fn can_start(doc: &Document, frame: NodeId) -> bool {
        doc.get(frame).is_some_and(|node| {
            node.is_frame()
                && node.visible
                && node.rect.w > 0.0
                && node.rect.h > 0.0
                && node
                    .prototype
                    .as_ref()
                    .is_some_and(|flow| flow.states.get(flow.start).is_some())
                && doc.world_rect(frame).is_some()
        })
    }

    fn screen(source: Arc<Document>, entry: NodeId, frame: NodeId) -> Option<Self> {
        let doc = &*source;
        let node = doc.get(frame)?;
        let flow = node.prototype.clone().unwrap_or_default();
        if !node.is_frame() || !node.visible || node.rect.w <= 0.0 || node.rect.h <= 0.0 {
            return None;
        }
        flow.states.get(flow.start)?;
        let mut base = Document {
            name: doc.name.clone(),
            background: doc.background,
            root: vec![frame],
            nodes: doc
                .subtree(frame)
                .into_iter()
                .filter_map(|id| doc.get(id).cloned().map(|node| (id, node)))
                .collect(),
            ..Document::default()
        };
        let bounds = doc.world_rect(frame)?;
        let root = base.nodes.get_mut(&frame)?;
        root.parent = None;
        root.rect = bounds;
        root.kind = NodeKind::Frame { clip: true };
        // Locking is an editor affordance. It must not disable a prototype hotspot.
        for node in base.nodes.values_mut() {
            node.locked = false;
            node.prototype = None;
        }
        let mut player = Self {
            source,
            entry,
            frame,
            doc: Arc::new(base.clone()),
            base,
            state: flow.start,
            flow,
            poses: BTreeMap::new(),
            started: 0.0,
            duration: 0.0,
        };
        player.transition(player.flow.start, 0.0, 0.0);
        Some(player)
    }

    pub fn viewport(&self, canvas: egui::Rect) -> (Camera, egui::Rect) {
        let bounds = self.base.nodes[&self.frame].rect;
        let center = canvas.center() - egui::vec2(0.0, 26.0);
        let width = (canvas.width() - 48.0).max(1.0) as f64;
        let height = (canvas.height() - 104.0).max(1.0) as f64;
        let zoom = (width / bounds.w).min(height / bounds.h).min(4.0);
        let size = egui::vec2((bounds.w * zoom) as f32, (bounds.h * zoom) as f32);
        (
            Camera {
                pan: bounds.min(),
                zoom,
            },
            egui::Rect::from_center_size(center, size),
        )
    }

    pub fn restart(&mut self, time: f64) {
        if self.frame == self.entry {
            self.transition(self.flow.start, time, 0.0);
        } else {
            self.navigate(self.entry);
        }
    }

    fn navigate(&mut self, frame: NodeId) {
        if let Some(screen) = Self::screen(self.source.clone(), self.entry, frame) {
            *self = screen;
        }
    }

    fn transition(&mut self, target: usize, time: f64, duration: f64) {
        self.advance(time);
        let from = &self.flow.states[self.state].layers;
        let to = &self.flow.states[target].layers;
        self.poses = from
            .keys()
            .chain(to.keys())
            .chain(self.poses.keys())
            .filter(|&&id| id != self.frame)
            .filter_map(|&id| {
                let node = self.doc.get(id)?;
                let base = self.base.get(id)?;
                let change = to.get(&id).copied().unwrap_or_default();
                let a = Pose::from_node(node, LayerOverride::default());
                let b = Pose::from_node(base, change);
                (a != b).then_some((id, (a, b)))
            })
            .collect();
        self.state = target;
        self.started = time;
        self.duration = duration;
        self.advance(time);
    }

    pub fn advance(&mut self, time: f64) -> bool {
        if self.poses.is_empty() {
            return false;
        }
        let t = if self.duration > 0.0 {
            ((time - self.started) / self.duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eased = t * t * (3.0 - 2.0 * t);
        let doc = Arc::make_mut(&mut self.doc);
        for (&id, &(from, to)) in &self.poses {
            from.interpolate(to, eased)
                .apply(doc.nodes.get_mut(&id).unwrap(), &self.base.nodes[&id]);
        }
        if t == 1.0 {
            self.poses.clear();
        }
        t < 1.0
    }

    fn action_at(&self, p: V2, zoom: f64) -> Option<ClickAction> {
        let mut id = hit::hit_test(&self.doc, p, zoom);
        while let Some(current) = id {
            if let Some(&target) = self.flow.states[self.state].links.get(&current)
                && target != self.frame
                && self.source.get(target).is_some_and(|node| {
                    node.is_frame() && node.visible && node.rect.w > 0.0 && node.rect.h > 0.0
                })
            {
                return Some(ClickAction::Navigate(target));
            }
            if let Some(action) = self.flow.states[self.state].clicks.get(&current)
                && action.target != self.state
                && action.target < self.flow.states.len()
            {
                return Some(ClickAction::Morph(*action));
            }
            id = self.doc.get(current)?.parent;
        }
        None
    }

    pub fn interact(&mut self, ui: &mut Ui, canvas: egui::Rect, reduced_motion: bool) {
        let time = ui.input(|input| input.time);
        let (camera, viewport) = self.viewport(canvas);
        let response = ui.interact(
            viewport,
            ui.id().with("prototype-screen"),
            egui::Sense::click(),
        );
        let animating = self.advance(time);
        if let Some(p) = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
        {
            let pos = p - viewport.min;
            let world = camera.screen_to_world(v2(pos.x as f64, pos.y as f64));
            if let Some(action) = self.action_at(world, camera.zoom) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    match action {
                        ClickAction::Navigate(target) => self.navigate(target),
                        ClickAction::Morph(action) => {
                            let duration = if reduced_motion {
                                0.0
                            } else {
                                f64::from(action.duration_ms) / 1000.0
                            };
                            self.transition(action.target, time, duration);
                        }
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
        if animating {
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn frame_for(doc: &Document, mut id: NodeId) -> Option<NodeId> {
    loop {
        let node = doc.get(id)?;
        if node.is_frame() && (node.prototype.is_some() || node.parent.is_none()) {
            return Some(id);
        }
        id = node.parent?;
    }
}

pub(super) fn section(ui: &mut Ui, ed: &mut Editor, selected: NodeId, state_index: &mut usize) {
    let Some(frame) = frame_for(&ed.doc, selected) else {
        return;
    };
    let existing = ed.doc.nodes[&frame].prototype.clone();
    let mut flow = existing.clone().unwrap_or_default();
    if flow.states.is_empty() {
        flow = Prototype::default();
    }
    *state_index = (*state_index).min(flow.states.len() - 1);
    flow.start = flow.start.min(flow.states.len() - 1);
    egui::CollapsingHeader::new("Prototype").show(ui, |ui| {
        if existing.is_none() {
            if inspector::action_button(ui, "Create prototype", ui.available_width()).clicked() {
                save(ed, frame, flow);
            }
            return;
        }
        let mut changed = ed.doc.root.contains(&frame)
            && ui
                .checkbox(&mut flow.flow_start, "Start playback here")
                .changed();
        inspector::row(ui, "Start", |ui| {
            let w = ui.available_width();
            changed |= pick_state(
                ui,
                "prototype-start",
                &flow.states,
                &mut flow.start,
                None,
                w,
            );
        });
        inspector::row(ui, "Edit", |ui| {
            let w = inspector::row_main_w(ui, 1);
            pick_state(ui, "prototype-edit", &flow.states, state_index, None, w);
            if inspector::add_remove(ui, true, "Add state") {
                flow.states.push(State {
                    name: format!("State {}", flow.states.len() + 1),
                    ..State::default()
                });
                *state_index = flow.states.len() - 1;
                changed = true;
            }
        });
        let index = *state_index;
        let mut name = flow.states[index].name.clone();
        inspector::row(ui, "Name", |ui| {
            let w = ui.available_width();
            if inspector::text_input(
                ui,
                ("prototype-state-name", index),
                &mut name,
                "State name",
                w,
                false,
                egui::Align::Min,
            )
            .changed()
            {
                flow.states[index].name = name;
                changed = true;
            }
        });
        if selected != frame {
            let node = &ed.doc.nodes[&selected];
            let (base_rect, base_opacity, base_radius) =
                (node.rect, node.style.opacity, node.style.corner_radius);
            let previous = flow.states[index]
                .layers
                .get(&selected)
                .copied()
                .unwrap_or_default();
            let mut layer = previous;
            inspector::caption(ui, "Layer overrides");
            inspector::grid_row(ui, |ui| {
                let [w1, w2] = inspector::split_cols::<2>(ui.available_width());
                override_field(ui, ed, "X", &mut layer.x, base_rect.x, 1.0, -1e6..=1e6, w1);
                override_field(ui, ed, "Y", &mut layer.y, base_rect.y, 1.0, -1e6..=1e6, w2);
            });
            inspector::grid_row(ui, |ui| {
                let [w1, w2] = inspector::split_cols::<2>(ui.available_width());
                override_field(
                    ui,
                    ed,
                    "W",
                    &mut layer.width,
                    base_rect.w,
                    1.0,
                    0.0..=1e6,
                    w1,
                );
                override_field(
                    ui,
                    ed,
                    "H",
                    &mut layer.height,
                    base_rect.h,
                    1.0,
                    0.0..=1e6,
                    w2,
                );
            });
            inspector::grid_row(ui, |ui| {
                let [w1, w2] = inspector::split_cols::<2>(ui.available_width());
                override_field(
                    ui,
                    ed,
                    "Opacity",
                    &mut layer.opacity,
                    base_opacity,
                    0.01,
                    0.0..=1.0,
                    w1,
                );
                override_field(
                    ui,
                    ed,
                    "Radius",
                    &mut layer.radius,
                    base_radius,
                    0.5,
                    0.0..=1e6,
                    w2,
                );
            });
            if layer != previous {
                if layer == LayerOverride::default() {
                    flow.states[index].layers.remove(&selected);
                } else {
                    flow.states[index].layers.insert(selected, layer);
                }
                changed = true;
            }
        }
        let previous_link = flow.states[index].links.get(&selected).copied();
        let mut link = previous_link;
        inspector::row(ui, "On click", |ui| {
            let w = ui.available_width();
            let selected_label = link
                .and_then(|id| ed.doc.get(id))
                .map_or("Navigate to frame…", |node| node.name.as_str());
            let popup_id = ui.id().with("prototype-frame-target-popup");
            let resp = inspector::dropdown_button(ui, popup_id, selected_label, link.is_none(), w);
            egui::Popup::menu(&resp)
                .id(popup_id)
                .width(w.max(140.0))
                .show(|ui| {
                    if ui.selectable_value(&mut link, None, "None").clicked() {
                        ui.close();
                    }
                    for &id in &ed.doc.root {
                        if id != frame
                            && let Some(node) = ed.doc.get(id).filter(|node| node.is_frame())
                            && ui
                                .selectable_value(&mut link, Some(id), &node.name)
                                .clicked()
                        {
                            ui.close();
                        }
                    }
                });
        });
        if link != previous_link {
            if let Some(target) = link {
                flow.states[index].links.insert(selected, target);
                flow.states[index].clicks.remove(&selected);
            } else {
                flow.states[index].links.remove(&selected);
            }
            changed = true;
        }
        if link.is_some() {
            if changed {
                save(ed, frame, flow);
            }
            return;
        }
        let previous = flow.states[index].clicks.get(&selected).copied();
        let mut target = previous.map_or(flow.states.len(), |a| a.target);
        inspector::row(ui, "State", |ui| {
            let w = ui.available_width();
            pick_state(
                ui,
                "prototype-target",
                &flow.states,
                &mut target,
                Some(index),
                w,
            );
        });
        let action = if target < flow.states.len() && target != index {
            let mut duration = previous.map_or(220, |a| a.duration_ms);
            inspector::row(ui, "Morph", |ui| {
                let w = ui.available_width();
                if let Some(v) = inspector::num_input(
                    ui,
                    ed,
                    "",
                    " ms",
                    f64::from(duration),
                    5.0,
                    0.0..=5000.0,
                    w,
                ) {
                    duration = v.round() as u32;
                }
            });
            Some(Transition {
                target,
                duration_ms: duration,
            })
        } else {
            None
        };
        if action != previous {
            if let Some(action) = action {
                flow.states[index].clicks.insert(selected, action);
            } else {
                flow.states[index].clicks.remove(&selected);
            }
            changed = true;
        }
        if changed {
            save(ed, frame, flow);
        }
    });
}

fn pick_state(
    ui: &mut Ui,
    id: &str,
    states: &[State],
    index: &mut usize,
    exclude: Option<usize>,
    width: f32,
) -> bool {
    let before = *index;
    ui.push_id(id, |ui| {
        let popup_id = ui.id().with("popup");
        let label = states.get(*index).map_or("None", |s| s.name.as_str());
        let resp =
            inspector::dropdown_button(ui, popup_id, label, states.get(*index).is_none(), width);
        egui::Popup::menu(&resp)
            .id(popup_id)
            .width(width.max(120.0))
            .show(|ui| {
                if exclude.is_some() && ui.selectable_value(index, states.len(), "None").clicked() {
                    ui.close();
                }
                for (i, state) in states.iter().enumerate() {
                    if exclude != Some(i) && ui.selectable_value(index, i, &state.name).clicked() {
                        ui.close();
                    }
                }
            });
    });
    *index != before
}

#[allow(clippy::too_many_arguments)]
fn override_field(
    ui: &mut Ui,
    ed: &mut Editor,
    label: &str,
    value: &mut Option<f64>,
    base: f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
) {
    let displayed = value.unwrap_or(base);
    if let Some(next) = inspector::num_field(ui, ed, label, displayed, speed, range, width) {
        *value = ((next - base).abs() > 1e-9).then_some(next);
    }
}

fn save(ed: &mut Editor, frame: NodeId, flow: Prototype) {
    let other_starts: Vec<_> = if flow.flow_start {
        ed.doc
            .root
            .iter()
            .copied()
            .filter(|&id| {
                id != frame
                    && ed
                        .doc
                        .get(id)
                        .and_then(|node| node.prototype.as_ref())
                        .is_some_and(|prototype| prototype.flow_start)
            })
            .collect()
    } else {
        Vec::new()
    };
    ed.edit_coalescing("Edit prototype", "prototype", |tx| {
        for id in other_starts {
            if let Some(prototype) = tx.node_mut(id).and_then(|node| node.prototype.as_mut()) {
                prototype.flow_start = false;
            }
        }
        if let Some(node) = tx.node_mut(frame) {
            node.prototype = Some(flow);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::model::Node;

    fn fixture() -> (Document, NodeId, NodeId, NodeId) {
        let mut ed = Editor::default();
        let frame = ed.add_node(
            Node::new(
                NodeId(0),
                NodeKind::Frame { clip: false },
                Rect::new(0.0, 0.0, 400.0, 300.0),
            ),
            None,
        );
        let sidebar = ed.add_node(
            Node::new(
                NodeId(0),
                NodeKind::Rect,
                Rect::new(0.0, 40.0, 120.0, 260.0),
            ),
            Some(frame),
        );
        let toggle = ed.add_node(
            Node::new(NodeId(0), NodeKind::Rect, Rect::new(4.0, 4.0, 32.0, 32.0)),
            Some(frame),
        );
        let mut flow = Prototype::default();
        flow.states[0].clicks.insert(
            toggle,
            Transition {
                target: 1,
                duration_ms: 220,
            },
        );
        flow.states.push(State {
            name: "Layers closed".into(),
            layers: BTreeMap::from([(
                sidebar,
                LayerOverride {
                    width: Some(0.0),
                    ..LayerOverride::default()
                },
            )]),
            clicks: BTreeMap::from([(
                toggle,
                Transition {
                    target: 0,
                    duration_ms: 220,
                },
            )]),
            ..State::default()
        });
        save(&mut ed, frame, flow);
        (ed.doc, frame, sidebar, toggle)
    }

    #[test]
    fn click_reverses_from_current_pose_and_restart_resets() {
        let (source, frame, sidebar, _) = fixture();
        let mut player = Player::new(&source, frame).expect("authored frame should play");
        let point = v2(12.0, 12.0);
        let ClickAction::Morph(action) = player.action_at(point, 1.0).unwrap() else {
            panic!("expected morph")
        };
        player.transition(action.target, 0.0, 0.22);
        assert!(player.advance(0.11));
        assert_eq!(player.doc.nodes[&sidebar].rect.w, 60.0);

        let ClickAction::Morph(action) = player.action_at(point, 1.0).unwrap() else {
            panic!("expected morph")
        };
        player.transition(action.target, 0.11, 0.22);
        assert_eq!(player.doc.nodes[&sidebar].rect.w, 60.0);
        assert!(player.advance(0.22));
        assert_eq!(player.doc.nodes[&sidebar].rect.w, 90.0);
        assert!(!player.advance(0.34));

        player.transition(1, 1.0, 0.0);
        assert_eq!(player.doc.nodes[&sidebar].rect.w, 0.0);
        player.restart(2.0);
        assert_eq!(player.doc.nodes[&sidebar].rect.w, 120.0);
        assert_eq!(source.nodes[&sidebar].rect.w, 120.0);
        assert_eq!(player.state, 0);
    }

    #[test]
    fn preview_canvas_accepts_clicks_and_respects_reduced_motion() {
        let (source, frame, sidebar, _) = fixture();
        let mut ed = Editor::new(source);
        let mut st = crate::ui::UiState {
            preview: true,
            player: Player::new(&ed.doc, frame),
            reduced_motion: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
        let input = |time, events| egui::RawInput {
            screen_rect: Some(canvas),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut initial = crate::render::frame::layout(&ctx, input(0.0, vec![]), &mut ed, &mut st);
        initial.output.textures_delta.clear();
        let (camera, screen) = st.player.as_ref().unwrap().viewport(initial.canvas);
        let point = camera.world_to_screen(v2(12.0, 12.0));
        let pos = screen.min + egui::vec2(point.x as f32, point.y as f32);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for (time, events) in [
            (0.1, vec![egui::Event::PointerMoved(pos), button(true)]),
            (0.2, vec![button(false)]),
        ] {
            let mut layout =
                crate::render::frame::layout(&ctx, input(time, events), &mut ed, &mut st);
            layout.output.textures_delta.clear();
        }
        assert_eq!(st.player.unwrap().doc.nodes[&sidebar].rect.w, 0.0);
        assert_eq!(ed.doc.nodes[&sidebar].rect.w, 120.0);
    }

    #[test]
    fn navigation_uses_destination_state_and_restarts_at_entry() {
        let (doc, frame, _, toggle) = fixture();
        let mut ed = Editor::new(doc);
        let destination = ed.add_node(
            Node::new(
                NodeId(0),
                NodeKind::Frame { clip: true },
                Rect::new(500.0, 0.0, 200.0, 300.0),
            ),
            None,
        );
        let mut flow = ed.doc.nodes[&frame].prototype.clone().unwrap();
        flow.states[0].links.insert(toggle, destination);
        save(&mut ed, frame, flow);
        let mut player = Player::new(&ed.doc, frame).unwrap();
        let Some(ClickAction::Navigate(target)) = player.action_at(v2(12.0, 12.0), 1.0) else {
            panic!("expected frame link");
        };
        player.navigate(target);
        assert_eq!(player.doc.root, vec![destination]);
        player.restart(1.0);
        assert_eq!(player.doc.root, vec![frame]);
        assert_eq!(ed.doc.root, vec![frame, destination]);
    }

    #[test]
    fn prototype_survives_save_and_layer_id_remap() {
        let (doc, frame, sidebar, toggle) = fixture();
        let json = serde_json::to_string(&doc).unwrap();
        let restored: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, doc);
        let mut flow = restored.nodes[&frame].prototype.clone().unwrap();
        let new_sidebar = NodeId(100);
        let new_toggle = NodeId(101);
        flow.remap_layers(&[(sidebar, new_sidebar), (toggle, new_toggle)].into(), true);
        assert_eq!(flow.states[0].clicks[&new_toggle].target, 1);
        assert_eq!(flow.states[1].layers[&new_sidebar].width, Some(0.0));
    }
}
