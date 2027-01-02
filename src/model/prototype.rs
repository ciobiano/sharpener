use super::{Color, Node, NodeId, Paint};
use crate::geom::Rect;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollBehavior {
    #[default]
    None,
    Vertical,
    Horizontal,
    Both,
}

impl ScrollBehavior {
    pub const ALL: [ScrollBehavior; 4] = [
        ScrollBehavior::None,
        ScrollBehavior::Vertical,
        ScrollBehavior::Horizontal,
        ScrollBehavior::Both,
    ];

    pub fn is_none(&self) -> bool {
        *self == Self::None
    }

    pub fn allows_x(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }

    pub fn allows_y(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No scrolling",
            Self::Vertical => "Vertical",
            Self::Horizontal => "Horizontal",
            Self::Both => "Both axes",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
            Self::Both => "both",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" => Some(Self::None),
            "vertical" | "y" => Some(Self::Vertical),
            "horizontal" | "x" => Some(Self::Horizontal),
            "both" | "xy" => Some(Self::Both),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DevicePreset {
    #[default]
    FitFrame,
    #[serde(rename = "iphone-16")]
    IPhone16,
    #[serde(rename = "ipad")]
    IPad,
    Desktop,
    Custom {
        width: f64,
        height: f64,
    },
}

impl DevicePreset {
    pub const PRESETS: [DevicePreset; 4] = [
        DevicePreset::FitFrame,
        DevicePreset::IPhone16,
        DevicePreset::IPad,
        DevicePreset::Desktop,
    ];

    pub fn is_fit(&self) -> bool {
        matches!(self, Self::FitFrame)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FitFrame => "Fit frame",
            Self::IPhone16 => "iPhone 16",
            Self::IPad => "iPad",
            Self::Desktop => "Desktop",
            Self::Custom { .. } => "Custom",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::FitFrame => "fit-frame",
            Self::IPhone16 => "iphone-16",
            Self::IPad => "ipad",
            Self::Desktop => "desktop",
            Self::Custom { .. } => "custom",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fit-frame" | "fit" | "frame" | "none" => Some(Self::FitFrame),
            "iphone-16" | "iphone16" | "iphone" | "mobile" => Some(Self::IPhone16),
            "ipad" | "tablet" => Some(Self::IPad),
            "desktop" | "web" => Some(Self::Desktop),
            _ => None,
        }
    }

    pub fn corner_radius(self) -> f32 {
        match self {
            Self::IPhone16 => 36.0,
            Self::IPad => 20.0,
            Self::Desktop | Self::Custom { .. } | Self::FitFrame => 10.0,
        }
    }

    /// Compute the effective viewport dimensions for a frame under this preset and scroll settings.
    pub fn size(
        self,
        frame: Rect,
        scroll: ScrollBehavior,
        vp_w: Option<f64>,
        vp_h: Option<f64>,
    ) -> (f64, f64) {
        let (base_w, base_h) = match self {
            Self::IPhone16 => (390.0, 844.0),
            Self::IPad => (820.0, 1180.0),
            Self::Desktop => (1440.0, 900.0),
            Self::Custom { width, height } => (width.max(1.0), height.max(1.0)),
            Self::FitFrame => {
                let w = vp_w.unwrap_or(frame.w);
                let h = if let Some(explicit) = vp_h {
                    explicit
                } else if scroll.allows_y() {
                    if frame.w <= 480.0 && frame.h > 900.0 {
                        844.0
                    } else if frame.h > 1000.0 {
                        900.0
                    } else {
                        frame.h
                    }
                } else {
                    frame.h
                };
                (w, h)
            }
        };
        let w = vp_w.filter(|&v| v > 1.0).unwrap_or(base_w).max(1.0);
        let h = vp_h.filter(|&v| v > 1.0).unwrap_or(base_h).max(1.0);
        (w, h)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Trigger {
    #[default]
    Click,
    Hover,
    Press,
    AfterDelay {
        #[serde(default = "default_delay_ms")]
        delay_ms: u32,
    },
}

fn default_delay_ms() -> u32 {
    800
}

impl Trigger {
    pub fn label(self) -> String {
        match self {
            Self::Click => "On click".into(),
            Self::Hover => "While hovering".into(),
            Self::Press => "While pressing".into(),
            Self::AfterDelay { delay_ms } => format!("After {delay_ms} ms"),
        }
    }

    pub fn kind_str(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Hover => "hover",
            Self::Press => "press",
            Self::AfterDelay { .. } => "after-delay",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScreenTransition {
    #[default]
    Instant,
    Dissolve,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    PushLeft,
    PushRight,
    SmartAnimate,
}

impl ScreenTransition {
    pub const ALL: [ScreenTransition; 9] = [
        ScreenTransition::Instant,
        ScreenTransition::Dissolve,
        ScreenTransition::SlideLeft,
        ScreenTransition::SlideRight,
        ScreenTransition::SlideUp,
        ScreenTransition::SlideDown,
        ScreenTransition::PushLeft,
        ScreenTransition::PushRight,
        ScreenTransition::SmartAnimate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Instant => "Instant",
            Self::Dissolve => "Dissolve",
            Self::SlideLeft => "Slide left",
            Self::SlideRight => "Slide right",
            Self::SlideUp => "Slide up",
            Self::SlideDown => "Slide down",
            Self::PushLeft => "Push left",
            Self::PushRight => "Push right",
            Self::SmartAnimate => "Smart animate",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::Dissolve => "dissolve",
            Self::SlideLeft => "slide-left",
            Self::SlideRight => "slide-right",
            Self::SlideUp => "slide-up",
            Self::SlideDown => "slide-down",
            Self::PushLeft => "push-left",
            Self::PushRight => "push-right",
            Self::SmartAnimate => "smart-animate",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "instant" => Some(Self::Instant),
            "dissolve" | "fade" => Some(Self::Dissolve),
            "slide-left" | "slideleft" => Some(Self::SlideLeft),
            "slide-right" | "slideright" => Some(Self::SlideRight),
            "slide-up" | "slideup" => Some(Self::SlideUp),
            "slide-down" | "slidedown" => Some(Self::SlideDown),
            "push-left" | "pushleft" => Some(Self::PushLeft),
            "push-right" | "pushright" => Some(Self::PushRight),
            "smart-animate" | "smartanimate" | "smart" => Some(Self::SmartAnimate),
            _ => None,
        }
    }

    pub fn reverse(self) -> Self {
        match self {
            Self::SlideLeft => Self::SlideRight,
            Self::SlideRight => Self::SlideLeft,
            Self::SlideUp => Self::SlideDown,
            Self::SlideDown => Self::SlideUp,
            Self::PushLeft => Self::PushRight,
            Self::PushRight => Self::PushLeft,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Easing {
    #[default]
    EaseInOut,
    EaseOut,
    Linear,
    Spring,
}

impl Easing {
    pub const ALL: [Easing; 4] = [
        Easing::EaseInOut,
        Easing::EaseOut,
        Easing::Linear,
        Easing::Spring,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::EaseInOut => "Ease in and out",
            Self::EaseOut => "Ease out",
            Self::Linear => "Linear",
            Self::Spring => "Spring",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::EaseInOut => "ease-in-out",
            Self::EaseOut => "ease-out",
            Self::Linear => "linear",
            Self::Spring => "spring",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ease-in-out" | "easeinout" | "smooth" => Some(Self::EaseInOut),
            "ease-out" | "easeout" => Some(Self::EaseOut),
            "linear" => Some(Self::Linear),
            "spring" | "bouncy" => Some(Self::Spring),
            _ => None,
        }
    }

    pub fn sample(self, t: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => t,
            Self::EaseOut => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOut => t * t * (3.0 - 2.0 * t),
            Self::Spring => {
                // Critically slightly underdamped spring curve hitting 0 at t=0 and 1 at t=1.
                let raw = 1.0 - (-7.0 * t).exp() * (9.5 * t).cos();
                let end = 1.0 - (-7.0_f64).exp() * 9.5_f64.cos();
                (raw / end).clamp(-0.08, 1.08)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayPosition {
    #[default]
    Center,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl OverlayPosition {
    pub const ALL: [OverlayPosition; 7] = [
        OverlayPosition::Center,
        OverlayPosition::Top,
        OverlayPosition::Bottom,
        OverlayPosition::TopLeft,
        OverlayPosition::TopRight,
        OverlayPosition::BottomLeft,
        OverlayPosition::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Center => "Center",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::TopLeft => "Top left",
            Self::TopRight => "Top right",
            Self::BottomLeft => "Bottom left",
            Self::BottomRight => "Bottom right",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Center => "center",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "center" => Some(Self::Center),
            "top" | "top-center" => Some(Self::Top),
            "bottom" | "bottom-center" => Some(Self::Bottom),
            "top-left" => Some(Self::TopLeft),
            "top-right" => Some(Self::TopRight),
            "bottom-left" => Some(Self::BottomLeft),
            "bottom-right" => Some(Self::BottomRight),
            _ => None,
        }
    }

    pub fn origin(self, vp_w: f64, vp_h: f64, ov_w: f64, ov_h: f64) -> (f64, f64) {
        match self {
            Self::Center => ((vp_w - ov_w) * 0.5, (vp_h - ov_h) * 0.5),
            Self::Top => ((vp_w - ov_w) * 0.5, 0.0),
            Self::Bottom => ((vp_w - ov_w) * 0.5, vp_h - ov_h),
            Self::TopLeft => (0.0, 0.0),
            Self::TopRight => (vp_w - ov_w, 0.0),
            Self::BottomLeft => (0.0, vp_h - ov_h),
            Self::BottomRight => (vp_w - ov_w, vp_h - ov_h),
        }
    }
}

fn default_duration_ms() -> u32 {
    260
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ActionKind {
    Navigate {
        target: NodeId,
        #[serde(default)]
        transition: ScreenTransition,
        #[serde(default = "default_duration_ms")]
        duration_ms: u32,
        #[serde(default)]
        easing: Easing,
        #[serde(default)]
        preserve_scroll: bool,
    },
    Back {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transition: Option<ScreenTransition>,
        #[serde(default = "default_duration_ms")]
        duration_ms: u32,
    },
    OpenOverlay {
        target: NodeId,
        #[serde(default)]
        position: OverlayPosition,
        #[serde(default = "yes")]
        backdrop: bool,
        #[serde(default = "yes")]
        close_on_outside: bool,
        #[serde(default)]
        transition: ScreenTransition,
        #[serde(default = "default_duration_ms")]
        duration_ms: u32,
    },
    CloseOverlay,
    Morph {
        target_state: usize,
        #[serde(default = "default_duration_ms")]
        duration_ms: u32,
        #[serde(default)]
        easing: Easing,
    },
}

impl ActionKind {
    pub fn target_frame(&self) -> Option<NodeId> {
        match self {
            Self::Navigate { target, .. } | Self::OpenOverlay { target, .. } => Some(*target),
            Self::Back { .. } | Self::CloseOverlay | Self::Morph { .. } => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Navigate { .. } => "Navigate to frame",
            Self::Back { .. } => "Go back",
            Self::OpenOverlay { .. } => "Open overlay",
            Self::CloseOverlay => "Close overlay",
            Self::Morph { .. } => "Change state",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interaction {
    pub source: NodeId,
    #[serde(default)]
    pub trigger: Trigger,
    pub action: ActionKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prototype {
    pub states: Vec<State>,
    pub start: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flow_start: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flow_name: String,
    #[serde(default, skip_serializing_if = "ScrollBehavior::is_none")]
    pub scroll: ScrollBehavior,
    #[serde(default, skip_serializing_if = "DevicePreset::is_fit")]
    pub device: DevicePreset,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport_height: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub fixed_layers: BTreeSet<NodeId>,
}

impl Prototype {
    pub fn remap_layers(
        &mut self,
        ids: &std::collections::HashMap<NodeId, NodeId>,
        same_page: bool,
    ) {
        self.flow_start = false;
        self.fixed_layers = std::mem::take(&mut self.fixed_layers)
            .into_iter()
            .filter_map(|id| ids.get(&id).copied())
            .collect();
        for state in &mut self.states {
            state.interactions = std::mem::take(&mut state.interactions)
                .into_iter()
                .filter_map(|mut interaction| {
                    interaction.source = *ids.get(&interaction.source)?;
                    match &mut interaction.action {
                        ActionKind::Navigate { target, .. }
                        | ActionKind::OpenOverlay { target, .. } => {
                            *target = ids.get(target).copied().or(same_page.then_some(*target))?;
                        }
                        ActionKind::Back { .. }
                        | ActionKind::CloseOverlay
                        | ActionKind::Morph { .. } => {}
                    }
                    Some(interaction)
                })
                .collect();
            state.links = std::mem::take(&mut state.links)
                .into_iter()
                .filter_map(|(id, target)| {
                    let source = *ids.get(&id)?;
                    let destination = ids.get(&target).copied().or(same_page.then_some(target))?;
                    Some((source, destination))
                })
                .collect();
            state.layers = std::mem::take(&mut state.layers)
                .into_iter()
                .filter_map(|(id, value)| ids.get(&id).map(|&new| (new, value)))
                .collect();
            state.clicks = std::mem::take(&mut state.clicks)
                .into_iter()
                .filter_map(|(id, value)| ids.get(&id).map(|&new| (new, value)))
                .collect();
        }
    }

    pub fn has_interactions(&self) -> bool {
        self.states
            .iter()
            .any(|s| !s.interactions.is_empty() || !s.links.is_empty() || !s.clicks.is_empty())
    }
}

impl Default for Prototype {
    fn default() -> Self {
        Self {
            states: vec![State {
                name: "Default".into(),
                ..State::default()
            }],
            start: 0,
            flow_start: false,
            flow_name: String::new(),
            scroll: ScrollBehavior::None,
            device: DevicePreset::FitFrame,
            viewport_width: None,
            viewport_height: None,
            fixed_layers: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layers: BTreeMap<NodeId, LayerOverride>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clicks: BTreeMap<NodeId, Transition>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<NodeId, NodeId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<Interaction>,
}

impl State {
    /// Returns all interactions on this state, merging legacy `links` and `clicks` when no
    /// explicit `Click` interaction already exists for the same source node.
    pub fn effective_interactions(&self) -> Vec<Interaction> {
        let mut out = self.interactions.clone();
        let has_click = |src: NodeId, list: &[Interaction]| {
            list.iter()
                .any(|item| item.source == src && item.trigger == Trigger::Click)
        };
        for (&source, &target) in &self.links {
            if !has_click(source, &out) {
                out.push(Interaction {
                    source,
                    trigger: Trigger::Click,
                    action: ActionKind::Navigate {
                        target,
                        transition: ScreenTransition::Instant,
                        duration_ms: 0,
                        easing: Easing::EaseInOut,
                        preserve_scroll: false,
                    },
                });
            }
        }
        for (&source, &t) in &self.clicks {
            if !has_click(source, &out) {
                out.push(Interaction {
                    source,
                    trigger: Trigger::Click,
                    action: ActionKind::Morph {
                        target_state: t.target,
                        duration_ms: t.duration_ms,
                        easing: Easing::EaseInOut,
                    },
                });
            }
        }
        out
    }

    /// Materialize legacy `links` and `clicks` into `interactions` and clear the legacy maps.
    pub fn migrate_legacy(&mut self) {
        if self.links.is_empty() && self.clicks.is_empty() {
            return;
        }
        self.interactions = self.effective_interactions();
        self.links.clear();
        self.clicks.clear();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LayerOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl LayerOverride {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub target: usize,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    pub bounds: Rect,
    pub opacity: f64,
    pub radius: f64,
    pub fill: Option<Color>,
    pub visible: bool,
    pub text: Option<String>,
}

pub fn primary_solid_fill(node: &Node) -> Option<Color> {
    node.style.fills.iter().find_map(|p| match p {
        Paint::Solid { color } => Some(*color),
        _ => None,
    })
}

pub fn lerp_color(a: Color, b: Color, t: f64) -> Color {
    let f = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * f).round() as u8;
    Color::rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}

impl Pose {
    pub fn from_node(node: &Node, change: &LayerOverride) -> Self {
        let bounds = node.rect;
        let visible = change.visible.unwrap_or(node.visible);
        let opacity = if visible {
            change.opacity.unwrap_or(node.style.opacity)
        } else {
            0.0
        };
        let fill = change.fill.or_else(|| primary_solid_fill(node));
        let text = change.text.clone().or_else(|| node.kind.text().cloned());
        Self {
            bounds: Rect::new(
                change.x.unwrap_or(bounds.x),
                change.y.unwrap_or(bounds.y),
                change.width.unwrap_or(bounds.w),
                change.height.unwrap_or(bounds.h),
            ),
            opacity,
            radius: change.radius.unwrap_or(node.style.corner_radius),
            fill,
            visible,
            text,
        }
    }

    pub fn interpolate(&self, to: &Self, fraction: f64) -> Self {
        let blend = |a, b| a + (b - a) * fraction;
        let fill = match (self.fill, to.fill) {
            (Some(a), Some(b)) => Some(lerp_color(a, b, fraction)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let text = if fraction >= 0.5 {
            to.text.clone()
        } else {
            self.text.clone()
        };
        let visible = if fraction >= 1.0 {
            to.visible
        } else {
            self.visible || to.visible
        };
        Self {
            bounds: Rect::new(
                blend(self.bounds.x, to.bounds.x),
                blend(self.bounds.y, to.bounds.y),
                blend(self.bounds.w, to.bounds.w).max(0.0),
                blend(self.bounds.h, to.bounds.h).max(0.0),
            ),
            opacity: blend(self.opacity, to.opacity).clamp(0.0, 1.0),
            radius: blend(self.radius, to.radius).max(0.0),
            fill,
            visible,
            text,
        }
    }

    pub fn apply(&self, node: &mut Node, base: &Node) {
        if node.rect != self.bounds {
            node.rect = base.rect;
            node.kind = base.kind.clone();
            if base.rect != self.bounds {
                node.set_rect_scaling(self.bounds);
            }
        }
        node.style.opacity = self.opacity;
        node.style.corner_radius = self.radius;
        node.style.radii = if self.radius == base.style.corner_radius {
            base.style.radii
        } else {
            None
        };
        node.visible = self.visible;
        if let Some(color) = self.fill
            && primary_solid_fill(node) != Some(color)
        {
            if let Some(slot) = node
                .style
                .fills
                .iter_mut()
                .find(|p| matches!(p, Paint::Solid { .. }))
            {
                *slot = Paint::Solid { color };
            } else {
                node.style.fills.insert(0, Paint::Solid { color });
            }
        }
        if let Some(text) = &self.text
            && let Some(dst) = node.kind.text_mut()
            && dst != text
        {
            *dst = text.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NodeKind;

    #[test]
    fn legacy_prototype_json_deserializes_and_yields_effective_interactions() {
        let json = r#"{
            "states": [
                {
                    "name": "Default",
                    "clicks": { "2": { "target": 1, "duration_ms": 220 } },
                    "links": { "3": 10 }
                },
                {
                    "name": "Open",
                    "layers": { "4": { "width": 0.0, "opacity": 0.25 } }
                }
            ],
            "start": 0,
            "flow_start": true
        }"#;
        let flow: Prototype = serde_json::from_str(json).unwrap();
        assert!(flow.flow_start);
        assert_eq!(flow.scroll, ScrollBehavior::None);
        assert_eq!(flow.device, DevicePreset::FitFrame);
        let eff = flow.states[0].effective_interactions();
        assert_eq!(eff.len(), 2);
        assert!(matches!(
            eff[0],
            Interaction {
                source: NodeId(3),
                trigger: Trigger::Click,
                action: ActionKind::Navigate {
                    target: NodeId(10),
                    transition: ScreenTransition::Instant,
                    duration_ms: 0,
                    ..
                },
            }
        ));
        assert!(matches!(
            eff[1],
            Interaction {
                source: NodeId(2),
                trigger: Trigger::Click,
                action: ActionKind::Morph {
                    target_state: 1,
                    duration_ms: 220,
                    ..
                },
            }
        ));
    }

    #[test]
    fn cross_page_copy_drops_unmapped_links_and_remaps_interactions_and_fixed() {
        let mut flow = Prototype {
            flow_start: true,
            fixed_layers: BTreeSet::from([NodeId(1), NodeId(9)]),
            ..Prototype::default()
        };
        flow.states[0]
            .links
            .extend([(NodeId(1), NodeId(3)), (NodeId(2), NodeId(4))]);
        flow.states[0].interactions.push(Interaction {
            source: NodeId(1),
            trigger: Trigger::Click,
            action: ActionKind::OpenOverlay {
                target: NodeId(3),
                position: OverlayPosition::Bottom,
                backdrop: true,
                close_on_outside: true,
                transition: ScreenTransition::SlideUp,
                duration_ms: 260,
            },
        });
        flow.remap_layers(
            &[
                (NodeId(1), NodeId(11)),
                (NodeId(2), NodeId(12)),
                (NodeId(3), NodeId(13)),
            ]
            .into(),
            false,
        );
        assert_eq!(flow.states[0].links, [(NodeId(11), NodeId(13))].into());
        assert_eq!(flow.fixed_layers, BTreeSet::from([NodeId(11)]));
        assert_eq!(flow.states[0].interactions.len(), 1);
        assert_eq!(flow.states[0].interactions[0].source, NodeId(11));
        assert_eq!(
            flow.states[0].interactions[0].action.target_frame(),
            Some(NodeId(13))
        );
        assert!(!flow.flow_start);
    }

    #[test]
    fn easing_curves_hit_exact_endpoints() {
        for easing in Easing::ALL {
            assert_eq!(easing.sample(0.0), 0.0, "{easing:?}");
            assert_eq!(easing.sample(1.0), 1.0, "{easing:?}");
            assert_eq!(easing.sample(-0.2), 0.0, "{easing:?}");
            assert_eq!(easing.sample(1.4), 1.0, "{easing:?}");
        }
        assert!((Easing::Linear.sample(0.5) - 0.5).abs() < 1e-9);
        assert!(Easing::EaseOut.sample(0.5) > 0.5);
        assert_eq!(
            ScreenTransition::SlideLeft.reverse(),
            ScreenTransition::SlideRight
        );
        assert_eq!(
            ScreenTransition::PushRight.reverse(),
            ScreenTransition::PushLeft
        );
    }

    #[test]
    fn pose_interpolates_fill_visibility_and_text() {
        let mut node = Node::new(
            NodeId(1),
            NodeKind::Text {
                text: "Start".into(),
                font_size: 16.0,
                auto_width: true,
                align: Default::default(),
            },
            Rect::new(0.0, 0.0, 100.0, 30.0),
        );
        node.style.fills = vec![Paint::solid(Color::rgb(0, 0, 0))];
        let from = Pose::from_node(&node, &LayerOverride::default());
        let to = Pose::from_node(
            &node,
            &LayerOverride {
                fill: Some(Color::rgb(200, 100, 50)),
                visible: Some(false),
                text: Some("Done".into()),
                ..LayerOverride::default()
            },
        );
        assert_eq!(to.opacity, 0.0);
        let mid = from.interpolate(&to, 0.5);
        assert_eq!(mid.fill, Some(Color::rgb(100, 50, 25)));
        assert_eq!(mid.text.as_deref(), Some("Done"));
        assert!(mid.visible);
        assert!((mid.opacity - 0.5).abs() < 1e-9);

        let base = node.clone();
        mid.apply(&mut node, &base);
        assert_eq!(primary_solid_fill(&node), Some(Color::rgb(100, 50, 25)));
        assert_eq!(node.kind.text().map(String::as_str), Some("Done"));
        assert!(node.visible);

        let end = from.interpolate(&to, 1.0);
        end.apply(&mut node, &base);
        assert!(!node.visible);
    }
}
