mod canvas;
mod panel;
mod player;

pub use canvas::canvas_overlay;
pub use panel::panel;
pub use player::{PLAYER_BAR_H, Player, ZoomMode};

use crate::editor::Editor;
use crate::model::document::Document;
use crate::model::prototype::Prototype;
use crate::model::{Node, NodeId};
use std::collections::BTreeSet;

/// Active UI state for Prototype authoring mode.
#[derive(Default)]
pub struct PrototypeUi {
    /// Currently edited state index on the selected frame.
    pub state_index: usize,
    /// Currently selected interaction row (source layer, interaction index).
    pub selected_interaction: Option<(NodeId, usize)>,
    /// Live drag state when pulling a new noodle from the selected node's `+` handle.
    pub dragging_from: Option<NodeId>,
    /// Cached root frame whose flow is being edited, used to clamp `state_index`.
    pub last_frame: Option<NodeId>,
}

/// Top-level root frame owning `id`, or `id` itself if it is a root frame.
pub fn root_frame_for(doc: &Document, mut id: NodeId) -> Option<NodeId> {
    let mut last_frame = None;
    while let Some(node) = doc.get(id) {
        if node.is_frame() {
            last_frame = Some(id);
        }
        match node.parent {
            Some(parent) => id = parent,
            None => return last_frame,
        }
    }
    last_frame
}

/// Nearest frame owning `id` that already has a prototype, else the enclosing root frame.
pub fn frame_for(doc: &Document, mut id: NodeId) -> Option<NodeId> {
    let start = id;
    loop {
        let node = doc.get(id)?;
        if node.is_frame() && (node.prototype.is_some() || node.parent.is_none()) {
            return Some(id);
        }
        match node.parent {
            Some(parent) => id = parent,
            None => return root_frame_for(doc, start),
        }
    }
}

/// All playable flows in `doc`, with designated `flow_start` frames listed first.
pub fn flows_in_doc(doc: &Document) -> Vec<(NodeId, String)> {
    let mut flows = Vec::new();
    let mut seen = BTreeSet::new();
    let push = |out: &mut Vec<(NodeId, String)>,
                seen: &mut BTreeSet<NodeId>,
                n: &Node,
                idx: usize| {
        if !n.is_frame() || !n.visible || n.rect.w <= 0.0 || n.rect.h <= 0.0 || !seen.insert(n.id) {
            return;
        }
        let name = n
            .prototype
            .as_ref()
            .map(|p| p.flow_name.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if n.name.trim().is_empty() {
                    format!("Flow {idx}")
                } else {
                    n.name.clone()
                }
            });
        out.push((n.id, name));
    };
    let mut idx = 1;
    for &id in &doc.root {
        if let Some(n) = doc.get(id)
            && n.prototype.as_ref().is_some_and(|p| p.flow_start)
        {
            push(&mut flows, &mut seen, n, idx);
            idx += 1;
        }
    }
    if flows.is_empty() {
        for &id in &doc.root {
            if let Some(n) = doc.get(id)
                && n.prototype
                    .as_ref()
                    .is_some_and(Prototype::has_interactions)
            {
                push(&mut flows, &mut seen, n, idx);
                idx += 1;
            }
        }
    }
    for &id in &doc.root {
        if let Some(n) = doc.get(id) {
            push(&mut flows, &mut seen, n, idx);
            idx += 1;
        }
    }
    flows
}

/// Return a frame's prototype config, falling back to `Prototype::default()`.
pub fn ensure_prototype(doc: &Document, frame: NodeId) -> Prototype {
    doc.get(frame)
        .and_then(|n| n.prototype.clone())
        .filter(|p| !p.states.is_empty())
        .unwrap_or_default()
}

/// Persist a frame's prototype config as a single undoable coalesced edit.
pub fn save(ed: &mut Editor, frame: NodeId, flow: Prototype) {
    save_with_exclusive(ed, frame, flow, false);
}

/// Persist a frame's prototype config, optionally clearing `flow_start` on other root frames.
pub fn save_with_exclusive(ed: &mut Editor, frame: NodeId, flow: Prototype, exclusive: bool) {
    let other_starts: Vec<_> = if exclusive && flow.flow_start {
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
    use crate::geom::{Rect, v2};
    use crate::model::prototype::{LayerOverride, State, Transition};
    use crate::model::{Node, NodeKind};
    use std::collections::BTreeMap;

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
        assert!(player.click_at_world(point, 1.0, 0.0, false));
        assert!(player.advance(0.11));
        assert!((player.active_node_width(sidebar).unwrap() - 60.0).abs() < 1e-6);

        assert!(player.click_at_world(point, 1.0, 0.11, false));
        assert!((player.active_node_width(sidebar).unwrap() - 60.0).abs() < 1e-6);
        assert!(player.advance(0.22));
        assert!((player.active_node_width(sidebar).unwrap() - 90.0).abs() < 1e-6);
        assert!(!player.advance(0.34));

        player.morph_to(1, 1.0, 0.0, crate::model::prototype::Easing::EaseInOut);
        assert_eq!(player.active_node_width(sidebar), Some(0.0));
        player.restart(2.0);
        assert_eq!(player.active_node_width(sidebar), Some(120.0));
        assert_eq!(source.nodes[&sidebar].rect.w, 120.0);
        assert_eq!(player.state(), 0);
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
        crate::theme::apply(&ctx);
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
        assert_eq!(st.player.unwrap().active_node_width(sidebar), Some(0.0));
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
        assert!(player.click_at_world(v2(12.0, 12.0), 1.0, 0.0, false));
        assert_eq!(player.frame(), destination);
        player.restart(1.0);
        assert_eq!(player.frame(), frame);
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
