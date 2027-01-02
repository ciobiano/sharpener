//! Prototype MCP tools: `get_prototype`, `set_prototype`, and `set_prototype_interactions`.

use super::exec::{find_page, node_key, resolve};
use super::{Out, ToolResult};
use crate::editor::Editor;
use crate::model::prototype::{
    ActionKind, DevicePreset, Easing, Interaction, LayerOverride, OverlayPosition, Prototype,
    ScreenTransition, ScrollBehavior, State, Trigger,
};
use crate::model::{Color, NodeId};
use crate::ui::prototype::{ensure_prototype, root_frame_for};
use serde_json::{Map, Value, json};

fn text(v: Value) -> ToolResult {
    Ok(vec![Out::Text(
        serde_json::to_string_pretty(&v).unwrap_or_default(),
    )])
}

fn page_index(ed: &Editor, args: &Map<String, Value>) -> Result<usize, String> {
    match args.get("pageId").and_then(Value::as_str).map(str::trim) {
        Some(p) if !p.is_empty() => find_page(ed, p),
        _ => Ok(ed.active_page),
    }
}

fn parse_device(v: &Value) -> Result<DevicePreset, String> {
    if let Some(s) = v.as_str() {
        return DevicePreset::parse(s).ok_or_else(|| {
            format!("unknown device `{s}`; use fit-frame, iphone-16, ipad, or desktop")
        });
    }
    if let Some(obj) = v.as_object() {
        let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("custom");
        if kind.eq_ignore_ascii_case("custom") {
            let width = obj
                .get("width")
                .and_then(Value::as_f64)
                .ok_or("custom device requires numeric `width`")?;
            let height = obj
                .get("height")
                .and_then(Value::as_f64)
                .ok_or("custom device requires numeric `height`")?;
            if width <= 0.0 || height <= 0.0 {
                return Err("custom device width and height must be positive".into());
            }
            return Ok(DevicePreset::Custom { width, height });
        }
        return DevicePreset::parse(kind).ok_or_else(|| {
            format!(
                "unknown device kind `{kind}`; use fit-frame, iphone-16, ipad, desktop, or custom"
            )
        });
    }
    Err("`device` must be a preset string or { kind: \"custom\", width, height }".into())
}

fn parse_scroll(v: &Value) -> Result<ScrollBehavior, String> {
    let s = v.as_str().ok_or("`scroll` must be a string")?;
    ScrollBehavior::parse(s)
        .ok_or_else(|| format!("unknown scroll `{s}`; use none, vertical, horizontal, or both"))
}

fn parse_transition(v: Option<&Value>) -> Result<ScreenTransition, String> {
    let Some(v) = v.filter(|x| !x.is_null()) else {
        return Ok(ScreenTransition::Dissolve);
    };
    let s = v.as_str().ok_or("`transition` must be a string")?;
    ScreenTransition::parse(s).ok_or_else(|| {
        format!(
            "unknown transition `{s}`; use instant, dissolve, slide-left, slide-right, slide-up, slide-down, push-left, push-right, or smart-animate"
        )
    })
}

fn parse_easing(v: Option<&Value>) -> Result<Easing, String> {
    let Some(v) = v.filter(|x| !x.is_null()) else {
        return Ok(Easing::EaseInOut);
    };
    let s = v.as_str().ok_or("`easing` must be a string")?;
    Easing::parse(s).ok_or_else(|| {
        format!("unknown easing `{s}`; use ease-in-out, ease-out, linear, or spring")
    })
}

fn parse_overlay_position(v: Option<&Value>) -> Result<OverlayPosition, String> {
    let Some(v) = v.filter(|x| !x.is_null()) else {
        return Ok(OverlayPosition::Center);
    };
    let s = v.as_str().ok_or("`position` must be a string")?;
    OverlayPosition::parse(s).ok_or_else(|| {
        format!(
            "unknown overlay position `{s}`; use center, top, bottom, top-left, top-right, bottom-left, or bottom-right"
        )
    })
}

fn parse_duration_ms(v: Option<&Value>, default: u32) -> Result<u32, String> {
    let Some(v) = v.filter(|x| !x.is_null()) else {
        return Ok(default);
    };
    let n = v
        .as_u64()
        .ok_or("`durationMs` must be a non-negative integer")?;
    Ok(n.min(10_000) as u32)
}

fn parse_layer_override(obj: &Map<String, Value>) -> Result<LayerOverride, String> {
    let opt_f64 = |k: &str| obj.get(k).filter(|v| !v.is_null()).and_then(Value::as_f64);
    let fill = match obj.get("fill").filter(|v| !v.is_null()) {
        Some(v) => {
            let s = v
                .as_str()
                .ok_or("override `fill` must be a hex color string")?;
            Some(Color::from_hex(s).ok_or_else(|| format!("invalid hex color `{s}`"))?)
        }
        None => None,
    };
    let visible = obj
        .get("visible")
        .filter(|v| !v.is_null())
        .and_then(Value::as_bool);
    let text = obj
        .get("text")
        .filter(|v| !v.is_null())
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(LayerOverride {
        x: opt_f64("x"),
        y: opt_f64("y"),
        width: opt_f64("width"),
        height: opt_f64("height"),
        opacity: opt_f64("opacity").map(|o| o.clamp(0.0, 1.0)),
        radius: opt_f64("radius").map(|r| r.max(0.0)),
        fill,
        visible,
        text,
    })
}

fn parse_state_ref(flow: &Prototype, v: Option<&Value>) -> Result<usize, String> {
    let Some(v) = v.filter(|x| !x.is_null()) else {
        return Ok(0);
    };
    if let Some(i) = v.as_u64() {
        let idx = i as usize;
        if idx >= flow.states.len() {
            return Err(format!(
                "state index {idx} out of range (0..{})",
                flow.states.len()
            ));
        }
        return Ok(idx);
    }
    if let Some(name) = v.as_str() {
        let name = name.trim();
        return flow
            .states
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("state `{name}` not found"));
    }
    Err("`state` must be an index or state name".into())
}

fn parse_interaction(
    ed: &Editor,
    page: usize,
    flow: &Prototype,
    source: NodeId,
    raw: &Value,
) -> Result<Interaction, String> {
    let obj = raw
        .as_object()
        .ok_or("each interaction must be an object")?;
    let trigger = match obj.get("trigger").filter(|v| !v.is_null()) {
        None => Trigger::Click,
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "click" => Trigger::Click,
            "hover" => Trigger::Hover,
            "press" => Trigger::Press,
            "after-delay" | "delay" => Trigger::AfterDelay {
                delay_ms: parse_duration_ms(obj.get("delayMs"), 800)?,
            },
            other => {
                return Err(format!(
                    "unknown trigger `{other}`; use click, hover, press, or after-delay"
                ));
            }
        },
        Some(Value::Object(t)) => {
            let kind = t
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("click")
                .to_ascii_lowercase();
            match kind.as_str() {
                "click" => Trigger::Click,
                "hover" => Trigger::Hover,
                "press" => Trigger::Press,
                "after-delay" | "delay" => Trigger::AfterDelay {
                    delay_ms: parse_duration_ms(
                        t.get("delayMs").or_else(|| t.get("delay_ms")),
                        800,
                    )?,
                },
                other => {
                    return Err(format!(
                        "unknown trigger kind `{other}`; use click, hover, press, or after-delay"
                    ));
                }
            }
        }
        _ => return Err("`trigger` must be a string or object".into()),
    };

    let action_obj = obj.get("action").and_then(Value::as_object).unwrap_or(obj);
    let kind = action_obj
        .get("kind")
        .or_else(|| obj.get("action").filter(|v| v.is_string()))
        .and_then(Value::as_str)
        .ok_or(
            "interaction requires `action` (navigate, back, open-overlay, close-overlay, or morph)",
        )?
        .trim()
        .to_ascii_lowercase();

    let action = match kind.as_str() {
        "navigate" => {
            let key = action_obj
                .get("targetNodeId")
                .or_else(|| action_obj.get("target"))
                .and_then(Value::as_str)
                .ok_or("navigate action requires `targetNodeId`")?;
            let (tp, target) = resolve(ed, key, page)?;
            if tp != page {
                return Err("navigate target must be on the same page".into());
            }
            if !ed.page_doc(page).get(target).is_some_and(|n| n.is_frame()) {
                return Err(format!("navigate target `{key}` must be a frame"));
            }
            ActionKind::Navigate {
                target,
                transition: parse_transition(action_obj.get("transition"))?,
                duration_ms: parse_duration_ms(action_obj.get("durationMs"), 260)?,
                easing: parse_easing(action_obj.get("easing"))?,
                preserve_scroll: action_obj
                    .get("preserveScroll")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            }
        }
        "back" => ActionKind::Back {
            transition: action_obj
                .get("transition")
                .filter(|v| !v.is_null())
                .map(|v| parse_transition(Some(v)))
                .transpose()?,
            duration_ms: parse_duration_ms(action_obj.get("durationMs"), 260)?,
        },
        "open-overlay" | "overlay" => {
            let key = action_obj
                .get("targetNodeId")
                .or_else(|| action_obj.get("target"))
                .and_then(Value::as_str)
                .ok_or("open-overlay action requires `targetNodeId`")?;
            let (tp, target) = resolve(ed, key, page)?;
            if tp != page {
                return Err("overlay target must be on the same page".into());
            }
            if !ed.page_doc(page).get(target).is_some_and(|n| n.is_frame()) {
                return Err(format!("overlay target `{key}` must be a frame"));
            }
            ActionKind::OpenOverlay {
                target,
                position: parse_overlay_position(action_obj.get("position"))?,
                backdrop: action_obj
                    .get("backdrop")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                close_on_outside: action_obj
                    .get("closeOnOutside")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                transition: parse_transition(action_obj.get("transition"))?,
                duration_ms: parse_duration_ms(action_obj.get("durationMs"), 240)?,
            }
        }
        "close-overlay" | "close" => ActionKind::CloseOverlay,
        "morph" | "change-state" => {
            let target_state = parse_state_ref(
                flow,
                action_obj
                    .get("targetState")
                    .or_else(|| action_obj.get("state")),
            )?;
            ActionKind::Morph {
                target_state,
                duration_ms: parse_duration_ms(action_obj.get("durationMs"), 240)?,
                easing: parse_easing(action_obj.get("easing"))?,
            }
        }
        other => {
            return Err(format!(
                "unknown action `{other}`; use navigate, back, open-overlay, close-overlay, or morph"
            ));
        }
    };

    Ok(Interaction {
        source,
        trigger,
        action,
    })
}

fn interaction_json(ed: &Editor, page: usize, it: &Interaction) -> Value {
    let trigger = match it.trigger {
        Trigger::Click => json!({"kind": "click"}),
        Trigger::Hover => json!({"kind": "hover"}),
        Trigger::Press => json!({"kind": "press"}),
        Trigger::AfterDelay { delay_ms } => json!({"kind": "after-delay", "delayMs": delay_ms}),
    };
    let action = match &it.action {
        ActionKind::Navigate {
            target,
            transition,
            duration_ms,
            easing,
            preserve_scroll,
        } => json!({
            "kind": "navigate",
            "targetNodeId": node_key(ed, page, *target),
            "transition": transition.as_str(),
            "durationMs": duration_ms,
            "easing": easing.as_str(),
            "preserveScroll": preserve_scroll,
        }),
        ActionKind::Back {
            transition,
            duration_ms,
        } => json!({
            "kind": "back",
            "transition": transition.map(ScreenTransition::as_str),
            "durationMs": duration_ms,
        }),
        ActionKind::OpenOverlay {
            target,
            position,
            backdrop,
            close_on_outside,
            transition,
            duration_ms,
        } => json!({
            "kind": "open-overlay",
            "targetNodeId": node_key(ed, page, *target),
            "position": position.as_str(),
            "backdrop": backdrop,
            "closeOnOutside": close_on_outside,
            "transition": transition.as_str(),
            "durationMs": duration_ms,
        }),
        ActionKind::CloseOverlay => json!({"kind": "close-overlay"}),
        ActionKind::Morph {
            target_state,
            duration_ms,
            easing,
        } => json!({
            "kind": "morph",
            "targetState": target_state,
            "durationMs": duration_ms,
            "easing": easing.as_str(),
        }),
    };
    json!({
        "sourceNodeId": node_key(ed, page, it.source),
        "trigger": trigger,
        "action": action,
    })
}

fn flow_json(ed: &Editor, page: usize, id: NodeId) -> Option<Value> {
    let doc = ed.page_doc(page);
    let node = doc.get(id)?;
    let flow = node.prototype.clone().unwrap_or_default();
    let device = match flow.device {
        DevicePreset::Custom { width, height } => {
            json!({"kind": "custom", "width": width, "height": height})
        }
        other => json!(other.as_str()),
    };
    let fixed: Vec<String> = flow
        .fixed_layers
        .iter()
        .map(|&fid| node_key(ed, page, fid))
        .collect();
    let states: Vec<Value> = flow
        .states
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let layers: Map<String, Value> = s
                .layers
                .iter()
                .map(|(&lid, ov)| {
                    let mut m = Map::new();
                    if let Some(v) = ov.x {
                        m.insert("x".into(), json!(v));
                    }
                    if let Some(v) = ov.y {
                        m.insert("y".into(), json!(v));
                    }
                    if let Some(v) = ov.width {
                        m.insert("width".into(), json!(v));
                    }
                    if let Some(v) = ov.height {
                        m.insert("height".into(), json!(v));
                    }
                    if let Some(v) = ov.opacity {
                        m.insert("opacity".into(), json!(v));
                    }
                    if let Some(v) = ov.radius {
                        m.insert("radius".into(), json!(v));
                    }
                    if let Some(v) = ov.fill {
                        m.insert("fill".into(), json!(v.to_hex()));
                    }
                    if let Some(v) = ov.visible {
                        m.insert("visible".into(), json!(v));
                    }
                    if let Some(v) = &ov.text {
                        m.insert("text".into(), json!(v));
                    }
                    (node_key(ed, page, lid), Value::Object(m))
                })
                .collect();
            let interactions: Vec<Value> = s
                .effective_interactions()
                .iter()
                .map(|it| interaction_json(ed, page, it))
                .collect();
            json!({
                "index": i,
                "name": s.name,
                "layers": layers,
                "interactions": interactions,
            })
        })
        .collect();
    Some(json!({
        "nodeId": node_key(ed, page, id),
        "name": node.name,
        "flowStart": flow.flow_start,
        "flowName": flow.flow_name,
        "device": device,
        "scroll": flow.scroll.as_str(),
        "viewportWidth": flow.viewport_width,
        "viewportHeight": flow.viewport_height,
        "fixedLayerIds": fixed,
        "startState": flow.start,
        "states": states,
    }))
}

pub fn get_prototype(ed: &Editor, args: &Map<String, Value>) -> ToolResult {
    let page = page_index(ed, args)?;
    let flows = if let Some(key) = args
        .get("nodeId")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        let (p, id) = resolve(ed, key, page)?;
        let root = root_frame_for(ed.page_doc(p), id)
            .ok_or_else(|| format!("node `{key}` is not inside a frame"))?;
        flow_json(ed, p, root).into_iter().collect::<Vec<_>>()
    } else {
        ed.page_doc(page)
            .root
            .iter()
            .copied()
            .filter(|&id| ed.page_doc(page).get(id).is_some_and(|n| n.is_frame()))
            .filter_map(|id| flow_json(ed, page, id))
            .collect()
    };
    text(json!({
        "pageId": ed.pages[page].id,
        "flows": flows,
    }))
}

pub fn set_prototype(ed: &mut Editor, args: &Map<String, Value>) -> ToolResult {
    let default_page = page_index(ed, args)?;
    let key = args
        .get("nodeId")
        .and_then(Value::as_str)
        .ok_or("missing required string argument `nodeId`")?;
    let (page, node_id) = resolve(ed, key, default_page)?;
    let frame = root_frame_for(ed.page_doc(page), node_id)
        .ok_or_else(|| format!("node `{key}` must be a frame or inside a frame"))?;
    let mut flow = ensure_prototype(ed.page_doc(page), frame);

    if let Some(v) = args.get("flowStart").and_then(Value::as_bool) {
        flow.flow_start = v;
    }
    if let Some(v) = args.get("flowName").and_then(Value::as_str) {
        flow.flow_name = v.trim().to_owned();
    }
    if let Some(v) = args.get("device").filter(|v| !v.is_null()) {
        flow.device = parse_device(v)?;
    }
    if let Some(v) = args.get("scroll").filter(|v| !v.is_null()) {
        flow.scroll = parse_scroll(v)?;
    }
    if let Some(v) = args.get("viewportWidth") {
        flow.viewport_width = if v.is_null() {
            None
        } else {
            Some(
                v.as_f64()
                    .ok_or("`viewportWidth` must be a number or null")?,
            )
        };
    }
    if let Some(v) = args.get("viewportHeight") {
        flow.viewport_height = if v.is_null() {
            None
        } else {
            Some(
                v.as_f64()
                    .ok_or("`viewportHeight` must be a number or null")?,
            )
        };
    }
    if let Some(list) = args.get("fixedLayerIds").and_then(Value::as_array) {
        let mut fixed = std::collections::BTreeSet::new();
        for entry in list {
            let k = entry
                .as_str()
                .ok_or("`fixedLayerIds` entries must be node id strings")?;
            let (fp, fid) = resolve(ed, k, page)?;
            if fp != page {
                return Err("fixed layers must be on the same page".into());
            }
            fixed.insert(fid);
        }
        flow.fixed_layers = fixed;
    }
    if let Some(raw_states) = args.get("states").and_then(Value::as_array) {
        if raw_states.is_empty() {
            return Err("`states` must have at least one entry".into());
        }
        let mut new_states = Vec::with_capacity(raw_states.len());
        for (i, rs) in raw_states.iter().enumerate() {
            let sobj = rs.as_object().ok_or("each state must be an object")?;
            let name = sobj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("State {}", i + 1));
            let mut layers = std::collections::BTreeMap::new();
            if let Some(raw_layers) = sobj.get("layers").and_then(Value::as_object) {
                for (lk, lv) in raw_layers {
                    let (lp, lid) = resolve(ed, lk, page)?;
                    if lp != page {
                        return Err("state override layers must be on the same page".into());
                    }
                    let ov_obj = lv
                        .as_object()
                        .ok_or("each layer override must be an object")?;
                    let ov = parse_layer_override(ov_obj)?;
                    if !ov.is_empty() {
                        layers.insert(lid, ov);
                    }
                }
            }
            // Preserve existing interactions for matching index if caller didn't overwrite them.
            let prev = flow.states.get(i);
            let mut state = State {
                name,
                layers,
                clicks: prev.map(|s| s.clicks.clone()).unwrap_or_default(),
                links: prev.map(|s| s.links.clone()).unwrap_or_default(),
                interactions: prev.map(|s| s.interactions.clone()).unwrap_or_default(),
            };
            if let Some(raw_ints) = sobj.get("interactions").and_then(Value::as_array) {
                state.links.clear();
                state.clicks.clear();
                state.interactions.clear();
                for ri in raw_ints {
                    let src_key = ri
                        .get("sourceNodeId")
                        .and_then(Value::as_str)
                        .ok_or("state interaction requires `sourceNodeId`")?;
                    let (sp, src) = resolve(ed, src_key, page)?;
                    if sp != page {
                        return Err("interaction source must be on the same page".into());
                    }
                    state
                        .interactions
                        .push(parse_interaction(ed, page, &flow, src, ri)?);
                }
            }
            new_states.push(state);
        }
        flow.states = new_states;
    }
    if let Some(v) = args.get("startState").filter(|v| !v.is_null()) {
        flow.start = parse_state_ref(&flow, Some(v))?;
    } else {
        flow.start = flow.start.min(flow.states.len().saturating_sub(1));
    }

    let exclusive = args
        .get("exclusiveFlowStart")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let other_starts: Vec<NodeId> = if exclusive && flow.flow_start {
        ed.page_doc(page)
            .root
            .iter()
            .copied()
            .filter(|&id| {
                id != frame
                    && ed
                        .page_doc(page)
                        .get(id)
                        .and_then(|n| n.prototype.as_ref())
                        .is_some_and(|p| p.flow_start)
            })
            .collect()
    } else {
        Vec::new()
    };

    let flow_to_save = flow.clone();
    if page == ed.active_page {
        ed.edit("Set prototype", |tx| {
            for oid in &other_starts {
                if let Some(p) = tx.node_mut(*oid).and_then(|n| n.prototype.as_mut()) {
                    p.flow_start = false;
                }
            }
            if let Some(n) = tx.node_mut(frame) {
                n.prototype = Some(flow_to_save);
            }
        });
    } else {
        ed.with_page(page, |e| {
            e.edit("Set prototype", |tx| {
                for oid in &other_starts {
                    if let Some(p) = tx.node_mut(*oid).and_then(|n| n.prototype.as_mut()) {
                        p.flow_start = false;
                    }
                }
                if let Some(n) = tx.node_mut(frame) {
                    n.prototype = Some(flow_to_save);
                }
            });
        });
    }
    text(flow_json(ed, page, frame).unwrap_or_else(|| json!({"ok": true})))
}

pub fn set_prototype_interactions(ed: &mut Editor, args: &Map<String, Value>) -> ToolResult {
    let default_page = page_index(ed, args)?;
    let key = args
        .get("nodeId")
        .and_then(Value::as_str)
        .ok_or("missing required string argument `nodeId`")?;
    let (page, source) = resolve(ed, key, default_page)?;
    let frame = root_frame_for(ed.page_doc(page), source)
        .ok_or_else(|| format!("node `{key}` must be inside a frame"))?;
    let mut flow = ensure_prototype(ed.page_doc(page), frame);
    let state_idx = parse_state_ref(&flow, args.get("state"))?;
    let mode = args
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("replace")
        .trim()
        .to_ascii_lowercase();

    flow.states[state_idx].migrate_legacy();
    match mode.as_str() {
        "clear" => {
            flow.states[state_idx]
                .interactions
                .retain(|it| it.source != source);
        }
        "replace" | "add" => {
            let raw_list = args
                .get("interactions")
                .and_then(Value::as_array)
                .ok_or("missing required array argument `interactions`")?;
            let mut parsed = Vec::with_capacity(raw_list.len());
            for item in raw_list {
                parsed.push(parse_interaction(ed, page, &flow, source, item)?);
            }
            if mode == "replace" {
                flow.states[state_idx]
                    .interactions
                    .retain(|it| it.source != source);
            }
            flow.states[state_idx].interactions.extend(parsed);
        }
        other => {
            return Err(format!(
                "unknown mode `{other}`; use replace, add, or clear"
            ));
        }
    }

    let any_start = ed.page_doc(page).root.iter().any(|&id| {
        ed.page_doc(page)
            .get(id)
            .and_then(|n| n.prototype.as_ref())
            .is_some_and(|p| p.flow_start)
    });
    if !any_start && mode != "clear" {
        flow.flow_start = true;
    }

    let flow_to_save = flow.clone();
    if page == ed.active_page {
        ed.edit("Set prototype interactions", |tx| {
            if let Some(n) = tx.node_mut(frame) {
                n.prototype = Some(flow_to_save);
            }
        });
    } else {
        ed.with_page(page, |e| {
            e.edit("Set prototype interactions", |tx| {
                if let Some(n) = tx.node_mut(frame) {
                    n.prototype = Some(flow_to_save);
                }
            });
        });
    }
    text(flow_json(ed, page, frame).unwrap_or_else(|| json!({"ok": true})))
}
