use super::{ensure_prototype, flows_in_doc};
use crate::editor::hit;
use crate::geom::{Camera, Rect, V2, v2};
use crate::model::document::Document;
use crate::model::prototype::{
    ActionKind, DevicePreset, Easing, Interaction, LayerOverride, OverlayPosition, Pose, Prototype,
    ScreenTransition, Trigger, lerp_color, primary_solid_fill,
};
use crate::model::{Color, Node, NodeId, NodeKind, Paint};
use crate::theme::{self, Icon};
use egui::{
    Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect as ERect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

pub const PLAYER_BAR_H: f32 = 44.0;
const ACTIVE_NS: u64 = 0;
const OUTGOING_NS: u64 = 1 << 56;
const OVERLAY_BASE_NS: u64 = 2 << 56;
const BACKDROP_NS: u64 = 0xFE << 56;
const SYNTH_ROOT_ID: NodeId = NodeId(0xFF << 56);
const NS_MASK: u64 = 0xFF << 56;
const RAW_MASK: u64 = (1 << 56) - 1;
const HOTSPOT_FLASH_SECS: f64 = 0.55;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ZoomMode {
    #[default]
    Fit,
    Actual100,
}

#[derive(Clone)]
struct HistoryEntry {
    frame: NodeId,
    state: usize,
    scroll: V2,
    transition: ScreenTransition,
    duration_ms: u32,
    easing: Easing,
}

struct ScreenAnim {
    outgoing: Document,
    kind: ScreenTransition,
    started: f64,
    duration: f64,
    easing: Easing,
}

struct OverlayInstance {
    frame: NodeId,
    flow: Prototype,
    state: usize,
    position: OverlayPosition,
    backdrop: bool,
    close_on_outside: bool,
    transition: ScreenTransition,
    started: f64,
    duration: f64,
    closing: bool,
    poses: BTreeMap<NodeId, (Pose, Pose)>,
    pose_started: f64,
    pose_duration: f64,
    scroll: V2,
}

#[derive(Clone)]
enum HitTarget {
    Screen(NodeId),
    Overlay(usize, NodeId),
    Backdrop(usize),
}

pub struct Player {
    source: Arc<Document>,
    entry: NodeId,
    flows: Vec<(NodeId, String)>,
    frame: NodeId,
    flow: Prototype,
    base: Document,
    active_doc: Document,
    composed: Arc<Document>,
    base_state: usize,
    state: usize,
    scroll: V2,
    poses: BTreeMap<NodeId, (Pose, Pose)>,
    pose_started: f64,
    pose_duration: f64,
    pose_easing: Easing,
    state_entered_at: f64,
    fired_delays: BTreeSet<usize>,
    hovered_source: Option<(NodeId, usize)>,
    pressed_source: Option<(NodeId, usize)>,
    history: Vec<HistoryEntry>,
    screen_anim: Option<ScreenAnim>,
    overlays: Vec<OverlayInstance>,
    device_override: Option<DevicePreset>,
    zoom_mode: ZoomMode,
    show_hotspots: bool,
    hotspot_flash_until: f64,
}

fn ns_id(ns: u64, raw: NodeId) -> NodeId {
    NodeId(ns | (raw.0 & RAW_MASK))
}

fn split_ns(id: NodeId) -> (u64, NodeId) {
    (id.0 & NS_MASK, NodeId(id.0 & RAW_MASK))
}

fn extract_screen_base(source: &Document, frame: NodeId) -> Option<Document> {
    let node = source.get(frame)?;
    if !node.is_frame() || !node.visible || node.rect.w <= 0.0 || node.rect.h <= 0.0 {
        return None;
    }
    let mut base = Document {
        name: source.name.clone(),
        background: source.background,
        root: vec![frame],
        nodes: source
            .subtree(frame)
            .into_iter()
            .filter_map(|id| source.get(id).cloned().map(|node| (id, node)))
            .collect(),
        ..Document::default()
    };
    let root = base.nodes.get_mut(&frame)?;
    root.parent = None;
    root.rect = Rect::new(0.0, 0.0, node.rect.w, node.rect.h);
    root.kind = NodeKind::Frame { clip: false };
    for n in base.nodes.values_mut() {
        n.locked = false;
        n.prototype = None;
    }
    Some(base)
}

fn build_materialized(
    base: &Document,
    frame: NodeId,
    flow: &Prototype,
    state: usize,
    scroll: V2,
    apply_overrides: bool,
) -> Document {
    let mut doc = base.clone();
    if apply_overrides && let Some(st) = flow.states.get(state) {
        for (&id, ov) in &st.layers {
            if id == frame {
                continue;
            }
            if let (Some(base_n), Some(node)) = (base.get(id), doc.nodes.get_mut(&id)) {
                Pose::from_node(base_n, ov).apply(node, base_n);
            }
        }
    }
    // Reorder root children so fixed layers sit on top and unshifted while scrolling layers move.
    let children = doc
        .nodes
        .get(&frame)
        .map(|n| n.children.clone())
        .unwrap_or_default();
    let mut scrolling = Vec::with_capacity(children.len());
    let mut fixed = Vec::new();
    for cid in children {
        if flow.fixed_layers.contains(&cid) {
            fixed.push(cid);
        } else {
            if let Some(child) = doc.nodes.get_mut(&cid) {
                child.rect.x -= scroll.x;
                child.rect.y -= scroll.y;
            }
            scrolling.push(cid);
        }
    }
    scrolling.extend(fixed);
    if let Some(root) = doc.nodes.get_mut(&frame) {
        root.children = scrolling;
    }
    doc
}

fn apply_scroll_and_fixed(
    posed_doc: &Document,
    frame: NodeId,
    flow: &Prototype,
    scroll: V2,
) -> Document {
    let mut doc = posed_doc.clone();
    let children = doc
        .nodes
        .get(&frame)
        .map(|n| n.children.clone())
        .unwrap_or_default();
    let mut scrolling = Vec::with_capacity(children.len());
    let mut fixed = Vec::new();
    for cid in children {
        if flow.fixed_layers.contains(&cid) {
            fixed.push(cid);
        } else {
            if let Some(child) = doc.nodes.get_mut(&cid) {
                child.rect.x -= scroll.x;
                child.rect.y -= scroll.y;
            }
            scrolling.push(cid);
        }
    }
    scrolling.extend(fixed);
    if let Some(root) = doc.nodes.get_mut(&frame) {
        root.children = scrolling;
    }
    doc
}

fn mount_subtree(
    dst: &mut Document,
    parent_id: NodeId,
    src: &Document,
    src_root: NodeId,
    ns: u64,
    offset: V2,
    opacity_mul: f64,
) {
    if src.get(src_root).is_none() {
        return;
    }
    let ids = src.subtree(src_root);
    for id in ids {
        let Some(orig) = src.get(id) else { continue };
        let mut copy = orig.clone();
        copy.id = ns_id(ns, id);
        if id == src_root {
            copy.parent = Some(parent_id);
            copy.rect.x += offset.x;
            copy.rect.y += offset.y;
            copy.style.opacity = (copy.style.opacity * opacity_mul).clamp(0.0, 1.0);
        } else {
            copy.parent = orig.parent.map(|p| ns_id(ns, p));
        }
        copy.children = orig.children.iter().map(|&c| ns_id(ns, c)).collect();
        dst.nodes.insert(copy.id, copy);
    }
    let mounted_root = ns_id(ns, src_root);
    if let Some(p) = dst.nodes.get_mut(&parent_id) {
        p.children.push(mounted_root);
    }
}

fn named_occurrence_map(doc: &Document, root: NodeId) -> HashMap<(String, usize), NodeId> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut map = HashMap::new();
    for id in doc.subtree(root) {
        if id == root {
            continue;
        }
        if let Some(n) = doc.get(id) {
            let name = n.name.trim();
            if name.is_empty() {
                continue;
            }
            let occ = counts.entry(name.to_owned()).or_insert(0);
            map.insert((name.to_owned(), *occ), id);
            *occ += 1;
        }
    }
    map
}

fn multiply_opacity_if_unmatched(
    doc: &mut Document,
    root: NodeId,
    matched: &BTreeSet<NodeId>,
    mul: f64,
) {
    for id in doc.subtree(root) {
        if id == root || matched.contains(&id) {
            continue;
        }
        if let Some(n) = doc.nodes.get_mut(&id) {
            n.style.opacity = (n.style.opacity * mul).clamp(0.0, 1.0);
        }
    }
}

fn smart_animate_docs(
    outgoing_src: &Document,
    incoming_src: &Document,
    eased: f64,
) -> (Document, Document, Option<Color>) {
    let mut out_doc = outgoing_src.clone();
    let mut in_doc = incoming_src.clone();
    let Some(&out_root) = out_doc.root.first() else {
        return (out_doc, in_doc, None);
    };
    let Some(&in_root) = in_doc.root.first() else {
        return (out_doc, in_doc, None);
    };

    let bg = match (
        out_doc.get(out_root).and_then(primary_solid_fill),
        in_doc.get(in_root).and_then(primary_solid_fill),
    ) {
        (Some(a), Some(b)) => Some(lerp_color(a, b, eased)),
        (_, Some(b)) => Some(b),
        (Some(a), None) => Some(a),
        _ => None,
    };

    let out_map = named_occurrence_map(&out_doc, out_root);
    let in_map = named_occurrence_map(&in_doc, in_root);
    let mut matched_out = BTreeSet::new();
    let mut matched_in = BTreeSet::new();
    let mut target_world: HashMap<NodeId, Rect> = HashMap::new();

    for (key, &in_id) in &in_map {
        let Some(&out_id) = out_map.get(key) else {
            continue;
        };
        let (Some(out_wr), Some(in_wr)) = (out_doc.world_rect(out_id), in_doc.world_rect(in_id))
        else {
            continue;
        };
        matched_out.insert(out_id);
        matched_in.insert(in_id);
        let mix = |a: f64, b: f64| a + (b - a) * eased;
        let wr = Rect::new(
            mix(out_wr.x, in_wr.x),
            mix(out_wr.y, in_wr.y),
            mix(out_wr.w, in_wr.w).max(0.0),
            mix(out_wr.h, in_wr.h).max(0.0),
        );
        target_world.insert(in_id, wr);
        if let Some(out_n) = out_doc.nodes.get_mut(&out_id) {
            out_n.visible = false;
        }
        let (out_op, out_r, out_fill) = {
            let n = &outgoing_src.nodes[&out_id];
            (
                n.style.opacity,
                n.style.corner_radius,
                primary_solid_fill(n),
            )
        };
        if let Some(in_n) = in_doc.nodes.get_mut(&in_id) {
            let base_in = &incoming_src.nodes[&in_id];
            in_n.style.opacity = mix(out_op, base_in.style.opacity).clamp(0.0, 1.0);
            in_n.style.corner_radius = mix(out_r, base_in.style.corner_radius).max(0.0);
            in_n.style.radii = None;
            if let (Some(a), Some(b)) = (out_fill, primary_solid_fill(base_in)) {
                let color = lerp_color(a, b, eased);
                if let Some(slot) = in_n
                    .style
                    .fills
                    .iter_mut()
                    .find(|p| matches!(p, Paint::Solid { .. }))
                {
                    *slot = Paint::Solid { color };
                } else {
                    in_n.style.fills.insert(0, Paint::Solid { color });
                }
            }
        }
    }

    // Apply interpolated world rects top-down so nested matched layers stay aligned.
    for id in in_doc.subtree(in_root) {
        let Some(&wr) = target_world.get(&id) else {
            continue;
        };
        let parent_origin = in_doc.parent_origin(in_doc.get(id).and_then(|n| n.parent));
        let local = Rect::new(wr.x - parent_origin.x, wr.y - parent_origin.y, wr.w, wr.h);
        if let Some(n) = in_doc.nodes.get_mut(&id) {
            let orig = &incoming_src.nodes[&id];
            if n.rect != local {
                n.rect = orig.rect;
                n.kind = orig.kind.clone();
                if orig.rect != local {
                    n.set_rect_scaling(local);
                }
            }
        }
    }

    let inv = (1.0 - eased).clamp(0.0, 1.0);
    let fwd = eased.clamp(0.0, 1.0);
    multiply_opacity_if_unmatched(&mut out_doc, out_root, &matched_out, inv);
    multiply_opacity_if_unmatched(&mut in_doc, in_root, &matched_in, fwd);
    // Keep the incoming root frame background faded by `fwd` (SYNTH_ROOT holds the blended bg).
    if let Some(r) = out_doc.nodes.get_mut(&out_root) {
        r.style.opacity = 1.0;
        r.style.fills.clear();
    }
    if let Some(r) = in_doc.nodes.get_mut(&in_root) {
        r.style.opacity = 1.0;
        r.style.fills.clear();
    }
    (out_doc, in_doc, bg)
}

fn max_scroll_for(base: &Document, frame: NodeId, flow: &Prototype, vp_w: f64, vp_h: f64) -> V2 {
    let Some(root) = base.get(frame) else {
        return V2::ZERO;
    };
    let mut right = root.rect.w;
    let mut bottom = root.rect.h;
    for &cid in &root.children {
        if flow.fixed_layers.contains(&cid) {
            continue;
        }
        if let Some(c) = base.get(cid)
            && c.visible
        {
            right = right.max(c.rect.right());
            bottom = bottom.max(c.rect.bottom());
        }
    }
    let mx = if flow.scroll.allows_x() {
        (right - vp_w).max(0.0)
    } else {
        0.0
    };
    let my = if flow.scroll.allows_y() {
        (bottom - vp_h).max(0.0)
    } else {
        0.0
    };
    v2(mx, my)
}

impl Player {
    pub fn new(doc: &Document, frame: NodeId) -> Option<Self> {
        if !Self::can_start(doc, frame) {
            return None;
        }
        let source = Arc::new(doc.clone());
        let flows = flows_in_doc(&source);
        Self::build(source, flows, frame, frame, None, 0.0, Vec::new())
    }

    pub fn can_start(doc: &Document, frame: NodeId) -> bool {
        doc.get(frame).is_some_and(|node| {
            node.is_frame()
                && node.visible
                && node.rect.w > 0.0
                && node.rect.h > 0.0
                && doc.world_rect(frame).is_some()
        })
    }

    fn build(
        source: Arc<Document>,
        flows: Vec<(NodeId, String)>,
        entry: NodeId,
        frame: NodeId,
        device_override: Option<DevicePreset>,
        time: f64,
        history: Vec<HistoryEntry>,
    ) -> Option<Self> {
        let base = extract_screen_base(&source, frame)?;
        let flow = ensure_prototype(&source, frame);
        let start = flow.start.min(flow.states.len().saturating_sub(1));
        let active_doc = build_materialized(&base, frame, &flow, start, V2::ZERO, true);
        let empty = Arc::new(Document::default());
        let mut player = Self {
            source,
            entry,
            flows,
            frame,
            flow,
            base,
            active_doc,
            composed: empty,
            base_state: start,
            state: start,
            scroll: V2::ZERO,
            poses: BTreeMap::new(),
            pose_started: time,
            pose_duration: 0.0,
            pose_easing: Easing::EaseInOut,
            state_entered_at: time,
            fired_delays: BTreeSet::new(),
            hovered_source: None,
            pressed_source: None,
            history,
            screen_anim: None,
            overlays: Vec::new(),
            device_override,
            zoom_mode: ZoomMode::Fit,
            show_hotspots: false,
            hotspot_flash_until: 0.0,
        };
        player.apply_state_immediate(start);
        player.rebuild_composed(time);
        Some(player)
    }

    fn apply_state_immediate(&mut self, state: usize) {
        let mut doc = self.base.clone();
        if let Some(st) = self.flow.states.get(state) {
            for (&id, ov) in &st.layers {
                if id == self.frame {
                    continue;
                }
                if let (Some(base_n), Some(node)) = (self.base.get(id), doc.nodes.get_mut(&id)) {
                    Pose::from_node(base_n, ov).apply(node, base_n);
                }
            }
        }
        self.active_doc = doc;
        self.poses.clear();
        self.state = state;
    }

    pub fn effective_device(&self) -> DevicePreset {
        self.device_override.unwrap_or(self.flow.device)
    }

    pub fn viewport_size(&self) -> (f64, f64) {
        let rect = self
            .base
            .get(self.frame)
            .map_or(Rect::new(0.0, 0.0, 390.0, 844.0), |n| n.rect);
        let device = self.effective_device();
        let (vp_w, vp_h) = if self.device_override.is_some() {
            device.size(rect, self.flow.scroll, None, None)
        } else {
            device.size(
                rect,
                self.flow.scroll,
                self.flow.viewport_width,
                self.flow.viewport_height,
            )
        };
        (vp_w, vp_h)
    }

    pub fn viewport(&self, canvas: ERect) -> (Camera, ERect) {
        let (vp_w, vp_h) = self.viewport_size();
        let stage = ERect::from_min_max(
            pos2(
                canvas.left(),
                (canvas.top() + PLAYER_BAR_H).min(canvas.bottom()),
            ),
            canvas.max,
        );
        let zoom = match self.zoom_mode {
            ZoomMode::Actual100 => 1.0,
            ZoomMode::Fit => {
                let width = (stage.width() - 72.0).max(1.0) as f64;
                let height = (stage.height() - 56.0).max(1.0) as f64;
                (width / vp_w).min(height / vp_h).min(2.0)
            }
        };
        let size = vec2((vp_w * zoom) as f32, (vp_h * zoom) as f32);
        (
            Camera {
                pan: v2(0.0, 0.0),
                zoom,
            },
            ERect::from_center_size(stage.center(), size),
        )
    }

    pub fn composed_doc(&self) -> Arc<Document> {
        self.composed.clone()
    }

    pub fn frame(&self) -> NodeId {
        self.frame
    }

    pub fn state(&self) -> usize {
        self.state
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub fn overlay_count(&self) -> usize {
        self.overlays.len()
    }

    pub fn scroll(&self) -> V2 {
        self.scroll
    }

    pub fn max_scroll(&self) -> V2 {
        let (vp_w, vp_h) = self.viewport_size();
        max_scroll_for(&self.base, self.frame, &self.flow, vp_w, vp_h)
    }

    pub fn set_scroll(&mut self, scroll: V2) {
        let max = self.max_scroll();
        self.scroll = v2(scroll.x.clamp(0.0, max.x), scroll.y.clamp(0.0, max.y));
        self.rebuild_composed(self.state_entered_at);
    }

    pub fn scroll_by(&mut self, delta: V2, time: f64) -> bool {
        let max = self.max_scroll();
        let next = v2(
            (self.scroll.x + delta.x).clamp(0.0, max.x),
            (self.scroll.y + delta.y).clamp(0.0, max.y),
        );
        if (next - self.scroll).len() < 1e-4 {
            return false;
        }
        self.scroll = next;
        self.rebuild_composed(time);
        true
    }

    pub fn device(&self) -> DevicePreset {
        self.effective_device()
    }

    pub fn set_device(&mut self, device: Option<DevicePreset>, time: f64) {
        self.device_override = device;
        let max = self.max_scroll();
        self.scroll = v2(
            self.scroll.x.clamp(0.0, max.x),
            self.scroll.y.clamp(0.0, max.y),
        );
        self.rebuild_composed(time);
    }

    pub fn show_hotspots(&self) -> bool {
        self.show_hotspots
    }

    pub fn set_show_hotspots(&mut self, on: bool) {
        self.show_hotspots = on;
    }

    pub fn active_node_width(&self, id: NodeId) -> Option<f64> {
        self.active_doc.get(id).map(|n| n.rect.w)
    }

    pub fn active_node(&self, id: NodeId) -> Option<&Node> {
        self.active_doc.get(id)
    }

    pub fn composed_node(&self, id: NodeId) -> Option<&Node> {
        self.composed.get(id)
    }

    pub fn restart(&mut self, time: f64) {
        if self.frame == self.entry {
            self.history.clear();
            self.overlays.clear();
            self.screen_anim = None;
            self.hovered_source = None;
            self.pressed_source = None;
            self.scroll = V2::ZERO;
            self.fired_delays.clear();
            self.base_state = self
                .flow
                .start
                .min(self.flow.states.len().saturating_sub(1));
            self.apply_state_immediate(self.base_state);
            self.state_entered_at = time;
            self.rebuild_composed(time);
        } else if let Some(rebuilt) = Self::build(
            self.source.clone(),
            self.flows.clone(),
            self.entry,
            self.entry,
            self.device_override,
            time,
            Vec::new(),
        ) {
            let show_hotspots = self.show_hotspots;
            let zoom_mode = self.zoom_mode;
            *self = rebuilt;
            self.show_hotspots = show_hotspots;
            self.zoom_mode = zoom_mode;
        }
    }

    pub fn switch_flow(&mut self, frame: NodeId, time: f64) {
        if let Some(rebuilt) = Self::build(
            self.source.clone(),
            self.flows.clone(),
            frame,
            frame,
            self.device_override,
            time,
            Vec::new(),
        ) {
            let show_hotspots = self.show_hotspots;
            let zoom_mode = self.zoom_mode;
            *self = rebuilt;
            self.show_hotspots = show_hotspots;
            self.zoom_mode = zoom_mode;
        }
    }

    pub fn morph_to(&mut self, target: usize, time: f64, duration: f64, easing: Easing) {
        if target >= self.flow.states.len() {
            return;
        }
        self.advance_poses(time);
        let from_layers = &self.flow.states[self.state].layers;
        let to_layers = &self.flow.states[target].layers;
        let mut keys: BTreeSet<NodeId> = BTreeSet::new();
        keys.extend(from_layers.keys().copied());
        keys.extend(to_layers.keys().copied());
        keys.extend(self.poses.keys().copied());
        self.poses = keys
            .into_iter()
            .filter(|&id| id != self.frame)
            .filter_map(|id| {
                let node = self.active_doc.get(id)?;
                let base = self.base.get(id)?;
                let change = to_layers.get(&id).cloned().unwrap_or_default();
                let a = Pose::from_node(node, &LayerOverride::default());
                let b = Pose::from_node(base, &change);
                (a != b).then_some((id, (a, b)))
            })
            .collect();
        self.state = target;
        self.pose_started = time;
        self.pose_duration = duration;
        self.pose_easing = easing;
        self.state_entered_at = time;
        self.fired_delays.clear();
        self.advance_poses(time);
        self.rebuild_composed(time);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn navigate_to(
        &mut self,
        target: NodeId,
        transition: ScreenTransition,
        duration: f64,
        easing: Easing,
        preserve_scroll: bool,
        time: f64,
    ) {
        if target == self.frame || !Self::can_start(&self.source, target) {
            return;
        }
        self.advance(time);
        let outgoing =
            apply_scroll_and_fixed(&self.active_doc, self.frame, &self.flow, self.scroll);
        let duration_ms = (duration * 1000.0).round().max(0.0) as u32;
        self.history.push(HistoryEntry {
            frame: self.frame,
            state: self.state,
            scroll: self.scroll,
            transition,
            duration_ms,
            easing,
        });
        let prev_scroll = self.scroll;
        let Some(new_base) = extract_screen_base(&self.source, target) else {
            return;
        };
        self.frame = target;
        self.flow = ensure_prototype(&self.source, target);
        self.base = new_base;
        self.base_state = self
            .flow
            .start
            .min(self.flow.states.len().saturating_sub(1));
        self.hovered_source = None;
        self.pressed_source = None;
        self.overlays.clear();
        self.fired_delays.clear();
        self.state_entered_at = time;
        self.apply_state_immediate(self.base_state);
        if preserve_scroll {
            let max = self.max_scroll();
            self.scroll = v2(
                prev_scroll.x.clamp(0.0, max.x),
                prev_scroll.y.clamp(0.0, max.y),
            );
        } else {
            self.scroll = V2::ZERO;
        }
        if transition != ScreenTransition::Instant && duration > 0.0 {
            self.screen_anim = Some(ScreenAnim {
                outgoing,
                kind: transition,
                started: time,
                duration,
                easing,
            });
        } else {
            self.screen_anim = None;
        }
        self.rebuild_composed(time);
    }

    pub fn go_back(&mut self, time: f64, reduced_motion: bool) {
        let Some(entry) = self.history.pop() else {
            return;
        };
        if !Self::can_start(&self.source, entry.frame) {
            return;
        }
        self.advance(time);
        let outgoing =
            apply_scroll_and_fixed(&self.active_doc, self.frame, &self.flow, self.scroll);
        let Some(new_base) = extract_screen_base(&self.source, entry.frame) else {
            return;
        };
        self.frame = entry.frame;
        self.flow = ensure_prototype(&self.source, entry.frame);
        self.base = new_base;
        self.base_state = entry.state.min(self.flow.states.len().saturating_sub(1));
        self.hovered_source = None;
        self.pressed_source = None;
        self.overlays.clear();
        self.fired_delays.clear();
        self.state_entered_at = time;
        self.apply_state_immediate(self.base_state);
        let max = self.max_scroll();
        self.scroll = v2(
            entry.scroll.x.clamp(0.0, max.x),
            entry.scroll.y.clamp(0.0, max.y),
        );
        let rev = entry.transition.reverse();
        let duration = if reduced_motion {
            0.0
        } else {
            f64::from(entry.duration_ms) / 1000.0
        };
        if rev != ScreenTransition::Instant && duration > 0.0 {
            self.screen_anim = Some(ScreenAnim {
                outgoing,
                kind: rev,
                started: time,
                duration,
                easing: entry.easing,
            });
        } else {
            self.screen_anim = None;
        }
        self.rebuild_composed(time);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_overlay(
        &mut self,
        target: NodeId,
        position: OverlayPosition,
        backdrop: bool,
        close_on_outside: bool,
        transition: ScreenTransition,
        duration: f64,
        time: f64,
    ) {
        if !Self::can_start(&self.source, target) {
            return;
        }
        let flow = ensure_prototype(&self.source, target);
        let state = flow.start.min(flow.states.len().saturating_sub(1));
        self.overlays.push(OverlayInstance {
            frame: target,
            flow,
            state,
            position,
            backdrop,
            close_on_outside,
            transition,
            started: time,
            duration,
            closing: false,
            poses: BTreeMap::new(),
            pose_started: time,
            pose_duration: 0.0,
            scroll: V2::ZERO,
        });
        self.rebuild_composed(time);
    }

    pub fn close_overlay(&mut self, time: f64, reduced_motion: bool) {
        if let Some(ov) = self.overlays.last_mut().filter(|o| !o.closing) {
            if reduced_motion || ov.duration <= 0.0 || ov.transition == ScreenTransition::Instant {
                self.overlays.pop();
            } else {
                ov.closing = true;
                ov.started = time;
            }
            self.rebuild_composed(time);
        }
    }

    fn advance_poses(&mut self, time: f64) -> bool {
        if self.poses.is_empty() {
            return false;
        }
        let raw_t = if self.pose_duration > 0.0 {
            ((time - self.pose_started) / self.pose_duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eased = self.pose_easing.sample(raw_t);
        for (&id, (from, to)) in &self.poses {
            if let (Some(node), Some(base)) =
                (self.active_doc.nodes.get_mut(&id), self.base.get(id))
            {
                from.interpolate(to, eased).apply(node, base);
            }
        }
        if raw_t >= 1.0 {
            self.poses.clear();
            return false;
        }
        true
    }

    pub fn advance(&mut self, time: f64) -> bool {
        let mut animating = self.advance_poses(time);

        if let Some(anim) = &self.screen_anim {
            let t = if anim.duration > 0.0 {
                ((time - anim.started) / anim.duration).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if t >= 1.0 {
                self.screen_anim = None;
            } else {
                animating = true;
            }
        }

        let mut finished_overlays = Vec::new();
        for (i, ov) in self.overlays.iter_mut().enumerate() {
            let t = if ov.duration > 0.0 {
                ((time - ov.started) / ov.duration).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if ov.closing && t >= 1.0 {
                finished_overlays.push(i);
            } else if t < 1.0 {
                animating = true;
            }
            if !ov.poses.is_empty() {
                let pt = if ov.pose_duration > 0.0 {
                    ((time - ov.pose_started) / ov.pose_duration).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if pt < 1.0 {
                    animating = true;
                } else {
                    ov.poses.clear();
                }
            }
        }
        for i in finished_overlays.into_iter().rev() {
            self.overlays.remove(i);
        }

        self.rebuild_composed(time);
        animating
    }

    /// Fire any `AfterDelay` interactions whose delay has elapsed; returns seconds until the next due delay.
    pub fn tick_delays(&mut self, time: f64, reduced_motion: bool) -> Option<f64> {
        if !self.overlays.is_empty() {
            return None;
        }
        let elapsed_ms = ((time - self.state_entered_at).max(0.0)) * 1000.0;
        let interactions = self
            .flow
            .states
            .get(self.state)
            .map(|s| s.effective_interactions())
            .unwrap_or_default();
        let mut next_wait_ms: Option<f64> = None;
        let mut fire: Option<Interaction> = None;
        for (idx, item) in interactions.into_iter().enumerate() {
            let Trigger::AfterDelay { delay_ms } = item.trigger else {
                continue;
            };
            if self.fired_delays.contains(&idx) {
                continue;
            }
            if elapsed_ms >= f64::from(delay_ms) {
                self.fired_delays.insert(idx);
                fire = Some(item);
                break;
            } else {
                let rem = f64::from(delay_ms) - elapsed_ms;
                next_wait_ms = Some(next_wait_ms.map_or(rem, |m| m.min(rem)));
            }
        }
        if let Some(item) = fire {
            self.execute_action(item.action, time, reduced_motion, false);
            return Some(0.0);
        }
        next_wait_ms.map(|ms| ms / 1000.0)
    }

    fn rebuild_composed(&mut self, time: f64) {
        let (vp_w, vp_h) = self.viewport_size();
        let mut doc = Document {
            name: self.source.name.clone(),
            background: self.source.background,
            root: vec![SYNTH_ROOT_ID],
            next_id: 1,
            nodes: HashMap::new(),
        };
        let mut root = Node::new(
            SYNTH_ROOT_ID,
            NodeKind::Frame { clip: true },
            Rect::new(0.0, 0.0, vp_w, vp_h),
        );
        root.style.fills.clear();
        if let Some(bg) = self.active_doc.get(self.frame).and_then(primary_solid_fill) {
            root.style.fills.push(Paint::Solid { color: bg });
        }
        doc.nodes.insert(SYNTH_ROOT_ID, root);

        let scrolled_active =
            apply_scroll_and_fixed(&self.active_doc, self.frame, &self.flow, self.scroll);

        if let Some(anim) = &self.screen_anim {
            let raw_t = if anim.duration > 0.0 {
                ((time - anim.started) / anim.duration).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let eased = anim.easing.sample(raw_t);
            let out_root = anim.outgoing.root.first().copied();
            match anim.kind {
                ScreenTransition::Instant => {
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        V2::ZERO,
                        1.0,
                    );
                }
                ScreenTransition::Dissolve => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            V2::ZERO,
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        V2::ZERO,
                        eased,
                    );
                }
                ScreenTransition::SlideLeft => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            V2::ZERO,
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        v2(vp_w * (1.0 - eased), 0.0),
                        1.0,
                    );
                }
                ScreenTransition::SlideRight => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            V2::ZERO,
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        v2(-vp_w * (1.0 - eased), 0.0),
                        1.0,
                    );
                }
                ScreenTransition::SlideUp => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            V2::ZERO,
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        v2(0.0, vp_h * (1.0 - eased)),
                        1.0,
                    );
                }
                ScreenTransition::SlideDown => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            V2::ZERO,
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        v2(0.0, -vp_h * (1.0 - eased)),
                        1.0,
                    );
                }
                ScreenTransition::PushLeft => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            v2(-vp_w * eased, 0.0),
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        v2(vp_w * (1.0 - eased), 0.0),
                        1.0,
                    );
                }
                ScreenTransition::PushRight => {
                    if let Some(or) = out_root {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &anim.outgoing,
                            or,
                            OUTGOING_NS,
                            v2(vp_w * eased, 0.0),
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &scrolled_active,
                        self.frame,
                        ACTIVE_NS,
                        v2(-vp_w * (1.0 - eased), 0.0),
                        1.0,
                    );
                }
                ScreenTransition::SmartAnimate => {
                    let (out_sa, in_sa, bg) =
                        smart_animate_docs(&anim.outgoing, &scrolled_active, eased);
                    if let Some(color) = bg
                        && let Some(r) = doc.nodes.get_mut(&SYNTH_ROOT_ID)
                    {
                        r.style.fills = vec![Paint::Solid { color }];
                    }
                    if let Some(or) = out_sa.root.first().copied() {
                        mount_subtree(
                            &mut doc,
                            SYNTH_ROOT_ID,
                            &out_sa,
                            or,
                            OUTGOING_NS,
                            V2::ZERO,
                            1.0,
                        );
                    }
                    mount_subtree(
                        &mut doc,
                        SYNTH_ROOT_ID,
                        &in_sa,
                        self.frame,
                        ACTIVE_NS,
                        V2::ZERO,
                        1.0,
                    );
                }
            }
        } else {
            mount_subtree(
                &mut doc,
                SYNTH_ROOT_ID,
                &scrolled_active,
                self.frame,
                ACTIVE_NS,
                V2::ZERO,
                1.0,
            );
        }

        for (idx, ov) in self.overlays.iter().enumerate() {
            let Some(ov_base) = extract_screen_base(&self.source, ov.frame) else {
                continue;
            };
            let ov_doc =
                build_materialized(&ov_base, ov.frame, &ov.flow, ov.state, ov.scroll, true);
            let Some(ov_rect) = ov_base.get(ov.frame).map(|n| n.rect) else {
                continue;
            };
            let raw_t = if ov.duration > 0.0 {
                ((time - ov.started) / ov.duration).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let eased = if ov.closing { 1.0 - raw_t } else { raw_t };
            if ov.backdrop {
                let bid = NodeId(BACKDROP_NS | (idx as u64));
                let mut bg_rect = Node::new(bid, NodeKind::Rect, Rect::new(0.0, 0.0, vp_w, vp_h));
                bg_rect.parent = Some(SYNTH_ROOT_ID);
                bg_rect.style.fills = vec![Paint::Solid {
                    color: Color::rgba(0, 0, 0, (110.0 * eased.clamp(0.0, 1.0)).round() as u8),
                }];
                doc.nodes.insert(bid, bg_rect);
                if let Some(r) = doc.nodes.get_mut(&SYNTH_ROOT_ID) {
                    r.children.push(bid);
                }
            }
            let (ox, oy) = ov.position.origin(vp_w, vp_h, ov_rect.w, ov_rect.h);
            let (dx, dy, op) = match ov.transition {
                ScreenTransition::Instant => (0.0, 0.0, 1.0),
                ScreenTransition::SlideUp => (0.0, (vp_h - oy) * (1.0 - eased), 1.0),
                ScreenTransition::SlideDown => (0.0, -(oy + ov_rect.h) * (1.0 - eased), 1.0),
                ScreenTransition::SlideLeft => ((vp_w - ox) * (1.0 - eased), 0.0, 1.0),
                ScreenTransition::SlideRight => (-(ox + ov_rect.w) * (1.0 - eased), 0.0, 1.0),
                _ => (0.0, 0.0, eased.clamp(0.0, 1.0)),
            };
            let ns = OVERLAY_BASE_NS.saturating_add((idx as u64).min(240) << 56);
            mount_subtree(
                &mut doc,
                SYNTH_ROOT_ID,
                &ov_doc,
                ov.frame,
                ns,
                v2(ox + dx, oy + dy),
                op,
            );
        }

        self.composed = Arc::new(doc);
    }

    fn hit_target(&self, p: V2, zoom: f64) -> Option<HitTarget> {
        let id = hit::hit_test(&self.composed, p, zoom)?;
        if id == SYNTH_ROOT_ID {
            return None;
        }
        let (ns, raw) = split_ns(id);
        if ns == BACKDROP_NS {
            return Some(HitTarget::Backdrop(raw.0 as usize));
        }
        if ns == OUTGOING_NS {
            return None;
        }
        if ns >= OVERLAY_BASE_NS {
            let idx = ((ns - OVERLAY_BASE_NS) >> 56) as usize;
            return Some(HitTarget::Overlay(idx, raw));
        }
        Some(HitTarget::Screen(raw))
    }

    fn find_interaction(
        &self,
        target: &HitTarget,
        trigger: Trigger,
    ) -> Option<(NodeId, Interaction, bool)> {
        match *target {
            HitTarget::Backdrop(_) => None,
            HitTarget::Overlay(idx, mut id) => {
                let ov = self.overlays.get(idx)?;
                let st = ov.flow.states.get(ov.state)?;
                let list = st.effective_interactions();
                while let Some(node) = self.source.get(id) {
                    if let Some(hit) = list
                        .iter()
                        .find(|it| it.source == id && it.trigger == trigger)
                    {
                        return Some((id, hit.clone(), true));
                    }
                    if id == ov.frame {
                        break;
                    }
                    id = node.parent?;
                }
                None
            }
            HitTarget::Screen(mut id) => {
                if !self.overlays.is_empty() {
                    return None;
                }
                let st = self.flow.states.get(self.state)?;
                let list = st.effective_interactions();
                while let Some(node) = self.base.get(id) {
                    if let Some(hit) = list
                        .iter()
                        .find(|it| it.source == id && it.trigger == trigger)
                    {
                        return Some((id, hit.clone(), false));
                    }
                    if id == self.frame {
                        break;
                    }
                    id = node.parent?;
                }
                None
            }
        }
    }

    fn execute_action(
        &mut self,
        action: ActionKind,
        time: f64,
        reduced_motion: bool,
        in_overlay: bool,
    ) {
        match action {
            ActionKind::Navigate {
                target,
                transition,
                duration_ms,
                easing,
                preserve_scroll,
            } => {
                let dur = if reduced_motion {
                    0.0
                } else {
                    f64::from(duration_ms) / 1000.0
                };
                self.navigate_to(target, transition, dur, easing, preserve_scroll, time);
            }
            ActionKind::Back { .. } => {
                if in_overlay {
                    self.close_overlay(time, reduced_motion);
                } else {
                    self.go_back(time, reduced_motion);
                }
            }
            ActionKind::OpenOverlay {
                target,
                position,
                backdrop,
                close_on_outside,
                transition,
                duration_ms,
            } => {
                let dur = if reduced_motion {
                    0.0
                } else {
                    f64::from(duration_ms) / 1000.0
                };
                self.open_overlay(
                    target,
                    position,
                    backdrop,
                    close_on_outside,
                    transition,
                    dur,
                    time,
                );
            }
            ActionKind::CloseOverlay => self.close_overlay(time, reduced_motion),
            ActionKind::Morph {
                target_state,
                duration_ms,
                easing,
            } => {
                let dur = if reduced_motion {
                    0.0
                } else {
                    f64::from(duration_ms) / 1000.0
                };
                if in_overlay {
                    if let Some(ov) = self.overlays.last_mut()
                        && target_state < ov.flow.states.len()
                    {
                        ov.state = target_state;
                    }
                    self.rebuild_composed(time);
                } else {
                    self.base_state = target_state;
                    self.morph_to(target_state, time, dur, easing);
                }
            }
        }
    }

    pub fn click_at_world(
        &mut self,
        world: V2,
        zoom: f64,
        time: f64,
        reduced_motion: bool,
    ) -> bool {
        let Some(hit) = self.hit_target(world, zoom) else {
            if let Some(top) = self.overlays.last()
                && top.close_on_outside
            {
                self.close_overlay(time, reduced_motion);
                return true;
            }
            return false;
        };
        if let HitTarget::Backdrop(idx) = hit {
            if self.overlays.get(idx).is_some_and(|o| o.close_on_outside) {
                self.close_overlay(time, reduced_motion);
                return true;
            }
            return false;
        }
        if let Some((_, item, in_overlay)) = self.find_interaction(&hit, Trigger::Click) {
            self.execute_action(item.action, time, reduced_motion, in_overlay);
            return true;
        }
        if matches!(hit, HitTarget::Screen(_))
            && let Some(top) = self.overlays.last()
            && top.close_on_outside
        {
            self.close_overlay(time, reduced_motion);
            return true;
        }
        false
    }

    pub fn hover_at_world(
        &mut self,
        world: Option<V2>,
        zoom: f64,
        time: f64,
        reduced_motion: bool,
    ) -> bool {
        let found = world
            .and_then(|w| self.hit_target(w, zoom))
            .and_then(|h| self.find_interaction(&h, Trigger::Hover));
        let next_src = found.as_ref().map(|(src, _, _)| *src);
        let cur_src = self.hovered_source.map(|(src, _)| src);
        if next_src == cur_src {
            return found.is_some();
        }
        if let Some((_, prev_state)) = self.hovered_source.take() {
            let dur = if reduced_motion { 0.0 } else { 0.16 };
            self.morph_to(prev_state, time, dur, Easing::EaseOut);
        }
        if let Some((src, item, in_overlay)) = found {
            if !in_overlay
                && let ActionKind::Morph {
                    target_state,
                    duration_ms,
                    easing,
                } = item.action
            {
                let prev = self.state;
                self.hovered_source = Some((src, prev));
                let dur = if reduced_motion {
                    0.0
                } else {
                    f64::from(duration_ms) / 1000.0
                };
                self.morph_to(target_state, time, dur, easing);
            }
            return true;
        }
        false
    }

    pub fn press_at_world(
        &mut self,
        world: Option<V2>,
        zoom: f64,
        time: f64,
        reduced_motion: bool,
    ) {
        let found = world
            .and_then(|w| self.hit_target(w, zoom))
            .and_then(|h| self.find_interaction(&h, Trigger::Press));
        let next_src = found.as_ref().map(|(src, _, _)| *src);
        let cur_src = self.pressed_source.map(|(src, _)| src);
        if next_src == cur_src {
            return;
        }
        if let Some((_, prev_state)) = self.pressed_source.take() {
            let dur = if reduced_motion { 0.0 } else { 0.12 };
            self.morph_to(prev_state, time, dur, Easing::EaseOut);
        }
        if let Some((src, item, in_overlay)) = found
            && !in_overlay
            && let ActionKind::Morph {
                target_state,
                duration_ms,
                easing,
            } = item.action
        {
            let prev = self.state;
            self.pressed_source = Some((src, prev));
            let dur = if reduced_motion {
                0.0
            } else {
                f64::from(duration_ms) / 1000.0
            };
            self.morph_to(target_state, time, dur, easing);
        }
    }

    fn hotspot_rects(&self) -> Vec<Rect> {
        let mut rects = Vec::new();
        if let Some(ov) = self.overlays.last() {
            let idx = self.overlays.len() - 1;
            let ns = OVERLAY_BASE_NS.saturating_add((idx as u64).min(240) << 56);
            if let Some(st) = ov.flow.states.get(ov.state) {
                for item in st.effective_interactions() {
                    if let Some(wr) = self.composed.world_rect(ns_id(ns, item.source)) {
                        rects.push(wr);
                    }
                }
            }
            return rects;
        }
        if let Some(st) = self.flow.states.get(self.state) {
            for item in st.effective_interactions() {
                if let Some(wr) = self.composed.world_rect(ns_id(ACTIVE_NS, item.source)) {
                    rects.push(wr);
                }
            }
        }
        rects
    }

    fn draw_stage_header(&mut self, ui: &mut Ui, canvas: ERect, time: f64) -> bool {
        let mut keep_open = true;
        let bar = ERect::from_min_size(canvas.min, vec2(canvas.width(), PLAYER_BAR_H));
        let p = theme::pal(ui);
        let painter = ui.painter();
        painter.rect_filled(bar, 0.0, p.sidebar);
        painter.hline(
            bar.x_range(),
            bar.bottom() - 0.5,
            Stroke::new(1.0, p.separator),
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(12.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let back_btn = egui::Button::new(RichText::new("← Back").size(theme::BODY))
                    .min_size(vec2(0.0, 26.0))
                    .corner_radius(theme::CONTROL_RADIUS);
                if ui
                    .add_enabled(!self.history.is_empty(), back_btn)
                    .on_hover_text("Go back (Backspace / Alt+Left)")
                    .clicked()
                {
                    self.go_back(time, false);
                }

                if self.flows.len() > 1 {
                    let current_label = self
                        .flows
                        .iter()
                        .find(|(id, _)| *id == self.entry)
                        .map_or("Flow", |(_, name)| name.as_str())
                        .to_owned();
                    let mut chosen = self.entry;
                    egui::ComboBox::from_id_salt("player-flow-picker")
                        .selected_text(current_label)
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for (id, name) in &self.flows {
                                ui.selectable_value(&mut chosen, *id, name);
                            }
                        });
                    if chosen != self.entry {
                        self.switch_flow(chosen, time);
                    }
                }

                let frame_name = self
                    .source
                    .get(self.frame)
                    .map_or("Screen", |n| n.name.as_str());
                ui.label(
                    RichText::new(frame_name)
                        .font(theme::semibold(theme::BODY))
                        .color(p.text),
                );
                if self.flow.states.len() > 1
                    && let Some(st) = self.flow.states.get(self.state)
                {
                    egui::Frame::NONE
                        .fill(p.control)
                        .corner_radius(theme::CONTROL_RADIUS)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&st.name)
                                    .size(theme::SECONDARY)
                                    .color(p.secondary),
                            );
                        });
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Exit").size(theme::BODY))
                                .min_size(vec2(0.0, 26.0))
                                .corner_radius(theme::CONTROL_RADIUS),
                        )
                        .on_hover_text("Exit prototype (Esc)")
                        .clicked()
                    {
                        keep_open = false;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Restart").size(theme::BODY))
                                .min_size(vec2(0.0, 26.0))
                                .corner_radius(theme::CONTROL_RADIUS),
                        )
                        .on_hover_text("Restart flow (R)")
                        .clicked()
                    {
                        self.restart(time);
                    }
                    let hotspot_btn =
                        egui::Button::new(RichText::new("Hotspots").size(theme::BODY).color(
                            if self.show_hotspots {
                                Color32::WHITE
                            } else {
                                p.text
                            },
                        ))
                        .fill(if self.show_hotspots {
                            theme::accent()
                        } else {
                            p.control
                        })
                        .min_size(vec2(0.0, 26.0))
                        .corner_radius(theme::CONTROL_RADIUS);
                    if ui
                        .add(hotspot_btn)
                        .on_hover_text("Show interactive hotspots (H)")
                        .clicked()
                    {
                        self.show_hotspots = !self.show_hotspots;
                    }

                    let zoom_label = match self.zoom_mode {
                        ZoomMode::Fit => "Fit",
                        ZoomMode::Actual100 => "100%",
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(zoom_label).size(theme::BODY))
                                .min_size(vec2(48.0, 26.0))
                                .corner_radius(theme::CONTROL_RADIUS),
                        )
                        .on_hover_text("Toggle Fit / 100%")
                        .clicked()
                    {
                        self.zoom_mode = match self.zoom_mode {
                            ZoomMode::Fit => ZoomMode::Actual100,
                            ZoomMode::Actual100 => ZoomMode::Fit,
                        };
                    }

                    let current_dev = self.effective_device();
                    let mut picked_dev = current_dev;
                    egui::ComboBox::from_id_salt("player-device-preset")
                        .selected_text(current_dev.label())
                        .width(96.0)
                        .show_ui(ui, |ui| {
                            for preset in DevicePreset::PRESETS {
                                ui.selectable_value(&mut picked_dev, preset, preset.label());
                            }
                        });
                    if picked_dev != current_dev {
                        self.set_device(Some(picked_dev), time);
                    }
                });
            },
        );
        keep_open
    }

    pub fn interact(&mut self, ui: &mut Ui, canvas: ERect, reduced_motion: bool) -> bool {
        let time = ui.input(|input| input.time);
        let animating = self.advance(time);
        let delay_wait = self.tick_delays(time, reduced_motion);

        // Stage header bar.
        if !self.draw_stage_header(ui, canvas, time) {
            return false;
        }

        // Keyboard shortcuts while playing.
        if !ui.ctx().egui_wants_keyboard_input() {
            let (esc, restart, back, toggle_hotspots) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::R),
                    i.key_pressed(egui::Key::Backspace)
                        || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft)),
                    i.key_pressed(egui::Key::H),
                )
            });
            if esc {
                if !self.overlays.is_empty() {
                    self.close_overlay(time, reduced_motion);
                } else {
                    return false;
                }
            }
            if restart {
                self.restart(time);
            }
            if back {
                self.go_back(time, reduced_motion);
            }
            if toggle_hotspots {
                self.show_hotspots = !self.show_hotspots;
            }
        }

        let (camera, viewport) = self.viewport(canvas);
        let radius = self.effective_device().corner_radius();
        let p = theme::pal(ui);
        let painter = ui.painter();

        // Mask the square canvas corners with the stage background so rounded device bezels
        // clip cleanly without touching the editor's clip pipeline.
        let stage_bg = if ui.visuals().dark_mode {
            Color32::from_rgb(0x16, 0x16, 0x18)
        } else {
            Color32::from_rgb(0xe8, 0xe8, 0xec)
        };
        let max_r = (viewport.width().min(viewport.height()) * 0.5).max(0.0);
        let r_px = radius.min(max_r);
        if r_px > 0.5 {
            paint_corner_masks(painter, viewport, r_px, stage_bg);
        }

        // Subtle framed viewport chrome around the clipped prototype screen.
        let is_device = matches!(
            self.effective_device(),
            DevicePreset::IPhone16 | DevicePreset::IPad
        );
        painter.rect_stroke(
            viewport,
            CornerRadius::same(r_px.round().clamp(0.0, 255.0) as u8),
            Stroke::new(
                if is_device { 6.0 } else { 1.0 },
                if is_device {
                    Color32::from_gray(0x28)
                } else {
                    p.separator
                },
            ),
            StrokeKind::Outside,
        );

        let response = ui.interact(
            viewport,
            ui.id().with("prototype-screen"),
            Sense::click_and_drag(),
        );

        // Scroll wheel inside viewport.
        let pointer_in_vp = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pos| viewport.contains(pos));
        if pointer_in_vp {
            let wheel = ui.input(|i| i.smooth_scroll_delta);
            if wheel.length_sq() > 0.01 {
                let d = v2(-wheel.x as f64 / camera.zoom, -wheel.y as f64 / camera.zoom);
                if self.scroll_by(d, time) {
                    ui.ctx().request_repaint();
                }
            }
        }

        let world_pos = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .map(|pos| {
                let local = pos - viewport.min;
                camera.screen_to_world(v2(local.x as f64, local.y as f64))
            });

        // Hover trigger & pointing cursor.
        let hovering_trigger = self.hover_at_world(world_pos, camera.zoom, time, reduced_motion);
        let clickable = world_pos.is_some_and(|w| {
            self.hit_target(w, camera.zoom).is_some_and(|hit| {
                self.find_interaction(&hit, Trigger::Click).is_some()
                    || matches!(hit, HitTarget::Backdrop(_))
            })
        });
        if hovering_trigger || clickable {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // Press trigger.
        if response.is_pointer_button_down_on() {
            self.press_at_world(world_pos, camera.zoom, time, reduced_motion);
        } else if self.pressed_source.is_some() {
            self.press_at_world(None, camera.zoom, time, reduced_motion);
        }

        // Click trigger.
        if response.clicked()
            && let Some(w) = world_pos
        {
            if !self.click_at_world(w, camera.zoom, time, reduced_motion) {
                self.hotspot_flash_until = time + HOTSPOT_FLASH_SECS;
            }
            ui.ctx().request_repaint();
        }

        // Scrollbar indicators when content overflows.
        let (vp_w, vp_h) = self.viewport_size();
        let max_s = self.max_scroll();
        if max_s.y > 0.5 {
            let content_h = vp_h + max_s.y;
            let track = ERect::from_min_max(
                pos2(viewport.right() - 7.0, viewport.top() + 8.0),
                pos2(viewport.right() - 3.0, viewport.bottom() - 8.0),
            );
            let frac = (vp_h / content_h).clamp(0.08, 1.0) as f32;
            let thumb_h = track.height() * frac;
            let travel = (track.height() - thumb_h).max(0.0);
            let top = track.top() + travel * (self.scroll.y / max_s.y).clamp(0.0, 1.0) as f32;
            painter.rect_filled(
                ERect::from_min_size(pos2(track.left(), top), vec2(4.0, thumb_h)),
                2.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 96),
            );
        }
        if max_s.x > 0.5 {
            let content_w = vp_w + max_s.x;
            let track = ERect::from_min_max(
                pos2(viewport.left() + 8.0, viewport.bottom() - 7.0),
                pos2(viewport.right() - 8.0, viewport.bottom() - 3.0),
            );
            let frac = (vp_w / content_w).clamp(0.08, 1.0) as f32;
            let thumb_w = track.width() * frac;
            let travel = (track.width() - thumb_w).max(0.0);
            let left = track.left() + travel * (self.scroll.x / max_s.x).clamp(0.0, 1.0) as f32;
            painter.rect_filled(
                ERect::from_min_size(pos2(left, track.top()), vec2(thumb_w, 4.0)),
                2.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 96),
            );
        }

        // Hotspot hints (toggled on or briefly flashed after clicking empty space).
        let flash_alpha = if self.show_hotspots {
            1.0
        } else if time < self.hotspot_flash_until {
            ((self.hotspot_flash_until - time) / HOTSPOT_FLASH_SECS).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        if flash_alpha > 0.0 {
            let fill = theme::accent().gamma_multiply(0.18 * flash_alpha);
            let stroke = Stroke::new(1.5, theme::accent().gamma_multiply(0.85 * flash_alpha));
            let clipped = painter.with_clip_rect(viewport);
            for wr in self.hotspot_rects() {
                let sr = camera.world_rect_to_screen(&wr);
                let r = ERect::from_min_size(
                    viewport.min + vec2(sr.x as f32, sr.y as f32),
                    vec2(sr.w as f32, sr.h as f32),
                );
                clipped.rect(r, 4.0, fill, stroke, StrokeKind::Inside);
            }
            if !self.show_hotspots {
                ui.ctx().request_repaint();
            }
        }

        // Subtle hint at the bottom of the stage when no interactions are wired on the frame.
        if !self.flow.has_interactions() && self.overlays.is_empty() && self.history.is_empty() {
            egui::Area::new(egui::Id::new("player-empty-hint"))
                .order(egui::Order::Foreground)
                .interactable(false)
                .pivot(Align2::CENTER_BOTTOM)
                .fixed_pos(pos2(canvas.center().x, canvas.bottom() - 10.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(p.popover.gamma_multiply(0.92))
                        .stroke(Stroke::new(1.0, p.separator))
                        .corner_radius(theme::CONTROL_RADIUS)
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let (ir, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                theme::paint_icon(ui.painter(), ir, Icon::Play, p.secondary);
                                ui.label(
                                    RichText::new("No interactions wired yet · Switch to Prototype tab to add links")
                                        .size(theme::SECONDARY)
                                        .color(p.secondary),
                                );
                            });
                        });
                });
        }

        if animating {
            ui.ctx().request_repaint();
        } else if let Some(wait_s) = delay_wait {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(wait_s.max(0.01)));
        }
        true
    }
}

/// Cover the four square corners of a clipped viewport rect with `bg` so rounded device
/// bezels sit cleanly against the stage background.
fn paint_corner_masks(painter: &egui::Painter, rect: ERect, r: f32, bg: Color32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let steps = 12;
    let corners = [
        (
            rect.left_top(),
            pos2(rect.left() + r, rect.top() + r),
            PI,
            PI + FRAC_PI_2,
        ),
        (
            rect.right_top(),
            pos2(rect.right() - r, rect.top() + r),
            PI + FRAC_PI_2,
            2.0 * PI,
        ),
        (
            rect.right_bottom(),
            pos2(rect.right() - r, rect.bottom() - r),
            0.0,
            FRAC_PI_2,
        ),
        (
            rect.left_bottom(),
            pos2(rect.left() + r, rect.bottom() - r),
            FRAC_PI_2,
            PI,
        ),
    ];
    for (outer, center, a0, a1) in corners {
        let mut prev = pos2(center.x + r * a0.cos(), center.y + r * a0.sin());
        for i in 1..=steps {
            let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
            let next = pos2(center.x + r * a.cos(), center.y + r * a.sin());
            painter.add(egui::Shape::convex_polygon(
                vec![outer, prev, next],
                bg,
                Stroke::NONE,
            ));
            prev = next;
        }
    }
}

/// Draw a small flow badge icon helper if needed by sibling modules.
pub(super) fn draw_play_triangle(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.55;
    let w = size * 0.5;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(center.x - w * 0.55, center.y - h),
            pos2(center.x + w, center.y),
            pos2(center.x - w * 0.55, center.y + h),
        ],
        color,
        Stroke::NONE,
    ));
}
