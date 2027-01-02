//! CSS filter effects (`filter` and `backdrop-filter`): the color matrices from the Filter
//! Effects spec, the blur sigma, and the offscreen passes that apply a filter list to a texture.
//!
//! A layer with visible filters renders into its own texture (see `gpu.rs`). The passes here
//! then run over that texture: a separable Gaussian for blur, one affine color pass for each of
//! the other seven functions. Backdrop filters run the same passes over what is already drawn.

use super::mesh::Mesh;
use crate::geom::Rect;
use crate::model::{BlendMode, Filter, FilterKind};
use std::sync::Arc;
use wgpu::util::DeviceExt;

/// The visible filters of a list, in order.
pub fn visible(filters: &[Filter]) -> Vec<Filter> {
    filters.iter().copied().filter(|f| f.visible).collect()
}

/// How far (px, before zoom) the visible filters smear a layer beyond its box: three sigmas
/// of every blur.
pub fn reach(filters: &[Filter]) -> f64 {
    filters
        .iter()
        .filter(|f| f.visible && f.kind == FilterKind::Blur)
        .map(|f| f.value.max(0.0) * 1.5)
        .sum()
}

/// The blur's Gaussian sigma in device px: half the CSS radius, at the canvas zoom and the
/// device scale.
pub fn sigma_px(value: f64, zoom: f64, scale: f64) -> f32 {
    (value.max(0.0) * 0.5 * zoom * scale) as f32
}

/// A 4x5 row-major color matrix (rows R, G, B, A; the fifth column is the offset), applied to
/// straight (unpremultiplied) 0..1 color. None for blur.
pub fn color_matrix(kind: FilterKind, value: f64) -> Option<[f32; 20]> {
    let v = value as f32;
    let (rows, off): ([[f32; 3]; 3], [f32; 3]) = match kind {
        FilterKind::Blur => return None,
        FilterKind::Brightness => {
            let b = v.max(0.0) / 100.0;
            ([[b, 0.0, 0.0], [0.0, b, 0.0], [0.0, 0.0, b]], [0.0; 3])
        }
        FilterKind::Contrast => {
            let c = v.max(0.0) / 100.0;
            let o = 0.5 - 0.5 * c;
            ([[c, 0.0, 0.0], [0.0, c, 0.0], [0.0, 0.0, c]], [o; 3])
        }
        FilterKind::Invert => {
            let a = (v / 100.0).clamp(0.0, 1.0);
            let k = 1.0 - 2.0 * a;
            ([[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]], [a; 3])
        }
        FilterKind::Grayscale => {
            let s = 1.0 - (v / 100.0).clamp(0.0, 1.0);
            (
                [
                    [
                        0.2126 + 0.7874 * s,
                        0.7152 - 0.7152 * s,
                        0.0722 - 0.0722 * s,
                    ],
                    [
                        0.2126 - 0.2126 * s,
                        0.7152 + 0.2848 * s,
                        0.0722 - 0.0722 * s,
                    ],
                    [
                        0.2126 - 0.2126 * s,
                        0.7152 - 0.7152 * s,
                        0.0722 + 0.9278 * s,
                    ],
                ],
                [0.0; 3],
            )
        }
        FilterKind::Sepia => {
            let s = 1.0 - (v / 100.0).clamp(0.0, 1.0);
            (
                [
                    [0.393 + 0.607 * s, 0.769 - 0.769 * s, 0.189 - 0.189 * s],
                    [0.349 - 0.349 * s, 0.686 + 0.314 * s, 0.168 - 0.168 * s],
                    [0.272 - 0.272 * s, 0.534 - 0.534 * s, 0.131 + 0.869 * s],
                ],
                [0.0; 3],
            )
        }
        FilterKind::Saturate => {
            let s = v.max(0.0) / 100.0;
            (
                [
                    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
                    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
                    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
                ],
                [0.0; 3],
            )
        }
        FilterKind::HueRotate => {
            let (sin, cos) = v.to_radians().sin_cos();
            (
                [
                    [
                        0.213 + cos * 0.787 - sin * 0.213,
                        0.715 - cos * 0.715 - sin * 0.715,
                        0.072 - cos * 0.072 + sin * 0.928,
                    ],
                    [
                        0.213 - cos * 0.213 + sin * 0.143,
                        0.715 + cos * 0.285 + sin * 0.140,
                        0.072 - cos * 0.072 - sin * 0.283,
                    ],
                    [
                        0.213 - cos * 0.213 - sin * 0.787,
                        0.715 - cos * 0.715 + sin * 0.715,
                        0.072 + cos * 0.928 + sin * 0.072,
                    ],
                ],
                [0.0; 3],
            )
        }
    };
    let mut m = [0.0; 20];
    for r in 0..3 {
        m[r * 5..r * 5 + 3].copy_from_slice(&rows[r]);
        m[r * 5 + 4] = off[r];
    }
    m[18] = 1.0;
    Some(m)
}

/// Apply a [`color_matrix`] to a straight RGBA color (0..1), clamping like CSS does after each
/// function. The CPU twin of the color shader, for tests.
pub fn apply_matrix(m: &[f32; 20], c: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0; 4];
    for (r, o) in out.iter_mut().enumerate() {
        let row = &m[r * 5..r * 5 + 5];
        *o = (row[0] * c[0] + row[1] * c[1] + row[2] * c[2] + row[3] * c[3] + row[4])
            .clamp(0.0, 1.0);
    }
    out
}

/// A layer that renders through offscreen passes: its filters, blend mode, group opacity,
/// rounded-corner clip mask, and backdrop filters that run first on what is already drawn.
#[derive(Debug)]
pub struct Scope {
    /// Visible `filter` functions.
    pub filters: Vec<Filter>,
    /// Visible `backdrop-filter` functions.
    pub backdrop: Vec<Filter>,
    /// The layer's shape (world space), where the filtered backdrop is drawn.
    pub mask: Mesh,
    /// World-space shape mask used to clip the offscreen composite (for rounded clipping frames).
    pub clip_mask: Option<Mesh>,
    /// Seed the offscreen target from the parent surface and write back with REPLACE through
    /// `clip_mask`, so children inside a rounded clip still blend against what is under them.
    pub copy_backdrop: bool,
    pub blend: BlendMode,
    /// World clip of the enclosing frames.
    pub clip: Option<Rect>,
    /// The opacity applied when the offscreen scope composites onto the parent surface.
    pub opacity: f64,
    /// World bounds of the layer and its descendants grown by the `filter` reach. None when the
    /// scope only runs backdrop filters or draws nothing.
    pub bounds: Option<Rect>,
    /// World bounds of `mask`, for the backdrop passes.
    pub mask_bounds: Option<Rect>,
}

impl Scope {
    /// Whether this scope needs an offscreen target for the layer or its children (beyond any
    /// backdrop filter pass).
    pub fn is_offscreen(&self) -> bool {
        !self.filters.is_empty()
            || self.opacity < 1.0
            || self.blend != BlendMode::Normal
            || self.clip_mask.is_some()
    }
}

/// Index matching `BlendMode::ALL` and the `fs_blend` shader switch.
pub fn blend_mode_index(mode: BlendMode) -> u32 {
    match mode {
        BlendMode::Normal => 0,
        BlendMode::Multiply => 1,
        BlendMode::Screen => 2,
        BlendMode::Overlay => 3,
        BlendMode::Darken => 4,
        BlendMode::Lighten => 5,
        BlendMode::ColorDodge => 6,
        BlendMode::ColorBurn => 7,
        BlendMode::HardLight => 8,
        BlendMode::SoftLight => 9,
        BlendMode::Difference => 10,
        BlendMode::Exclusion => 11,
        BlendMode::Hue => 12,
        BlendMode::Saturation => 13,
        BlendMode::Color => 14,
        BlendMode::Luminosity => 15,
    }
}

/// W3C Compositing and Blending Level 1 formula on straight RGBA (0..1).
/// The CPU twin of `fs_blend`, for tests.
pub fn apply_blend(mode: BlendMode, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
    let sa = src[3].clamp(0.0, 1.0);
    let da = dst[3].clamp(0.0, 1.0);
    let sc = [
        src[0].clamp(0.0, 1.0),
        src[1].clamp(0.0, 1.0),
        src[2].clamp(0.0, 1.0),
    ];
    let dc = [
        dst[0].clamp(0.0, 1.0),
        dst[1].clamp(0.0, 1.0),
        dst[2].clamp(0.0, 1.0),
    ];
    let lum = |c: [f32; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let sat = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    let clip_color = |c: [f32; 3]| {
        let l = lum(c);
        let lo = c[0].min(c[1]).min(c[2]);
        let hi = c[0].max(c[1]).max(c[2]);
        let mut out = c;
        if lo < 0.0 && l > lo {
            for x in &mut out {
                *x = l + ((*x - l) * l) / (l - lo);
            }
        }
        if hi > 1.0 && hi > l {
            for x in &mut out {
                *x = l + ((*x - l) * (1.0 - l)) / (hi - l);
            }
        }
        out.map(|x| x.clamp(0.0, 1.0))
    };
    let set_lum = |c: [f32; 3], l: f32| {
        let d = l - lum(c);
        clip_color([c[0] + d, c[1] + d, c[2] + d])
    };
    let set_sat = |c: [f32; 3], s: f32| {
        let lo = c[0].min(c[1]).min(c[2]);
        let hi = c[0].max(c[1]).max(c[2]);
        if hi > lo {
            let k = s / (hi - lo);
            [(c[0] - lo) * k, (c[1] - lo) * k, (c[2] - lo) * k]
        } else {
            [0.0; 3]
        }
    };
    let hard_light = |cb: f32, cs: f32| {
        if cs <= 0.5 {
            cb * (2.0 * cs)
        } else {
            let s = 2.0 * cs - 1.0;
            cb + s - cb * s
        }
    };
    let soft_light = |cb: f32, cs: f32| {
        if cs <= 0.5 {
            cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
        } else {
            let d = if cb <= 0.25 {
                ((16.0 * cb - 12.0) * cb + 4.0) * cb
            } else {
                cb.max(0.0).sqrt()
            };
            cb + (2.0 * cs - 1.0) * (d - cb)
        }
    };
    let color_dodge = |cb: f32, cs: f32| {
        if cb <= 0.0 {
            0.0
        } else if cs >= 1.0 {
            1.0
        } else {
            (cb / (1.0 - cs)).min(1.0)
        }
    };
    let color_burn = |cb: f32, cs: f32| {
        if cb >= 1.0 {
            1.0
        } else if cs <= 0.0 {
            0.0
        } else {
            1.0 - ((1.0 - cb) / cs).min(1.0)
        }
    };
    let sep = |f: &dyn Fn(f32, f32) -> f32| [f(dc[0], sc[0]), f(dc[1], sc[1]), f(dc[2], sc[2])];
    let b = match mode {
        BlendMode::Normal => sc,
        BlendMode::Multiply => sep(&|cb, cs| cb * cs),
        BlendMode::Screen => sep(&|cb, cs| cb + cs - cb * cs),
        BlendMode::Overlay => sep(&|cb, cs| hard_light(cs, cb)),
        BlendMode::Darken => sep(&f32::min),
        BlendMode::Lighten => sep(&f32::max),
        BlendMode::ColorDodge => sep(&color_dodge),
        BlendMode::ColorBurn => sep(&color_burn),
        BlendMode::HardLight => sep(&hard_light),
        BlendMode::SoftLight => sep(&soft_light),
        BlendMode::Difference => sep(&|cb, cs| (cb - cs).abs()),
        BlendMode::Exclusion => sep(&|cb, cs| cb + cs - 2.0 * cb * cs),
        BlendMode::Hue => set_lum(set_sat(sc, sat(dc)), lum(dc)),
        BlendMode::Saturation => set_lum(set_sat(dc, sat(sc)), lum(dc)),
        BlendMode::Color => set_lum(sc, lum(dc)),
        BlendMode::Luminosity => set_lum(dc, lum(sc)),
    };
    let out_a = (sa + da * (1.0 - sa)).clamp(0.0, 1.0);
    if out_a <= 0.0 {
        return [0.0; 4];
    }
    let out = [0, 1, 2].map(|i| {
        let pm = sa * (1.0 - da) * sc[i] + da * (1.0 - sa) * dc[i] + sa * da * b[i];
        (pm / out_a).clamp(0.0, 1.0)
    });
    [out[0], out[1], out[2], out_a]
}

/// World bounds of a mesh's vertices.
pub fn mesh_bounds(m: &Mesh) -> Option<Rect> {
    let mut it = m.vertices.iter();
    let first = it.next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.pos[0], first.pos[1], first.pos[0], first.pos[1]);
    for v in it {
        x0 = x0.min(v.pos[0]);
        y0 = y0.min(v.pos[1]);
        x1 = x1.max(v.pos[0]);
        y1 = y1.max(v.pos[1]);
    }
    Some(Rect::new(
        x0 as f64,
        y0 as f64,
        (x1 - x0) as f64,
        (y1 - y0) as f64,
    ))
}

/// The device-px rectangle an offscreen pass covers: `screen` (logical px) clamped to the
/// viewport and the target, rounded outward with one px of margin. None when nothing is left.
/// Returns `[x, y, width, height]`.
pub fn pass_rect(screen: Rect, viewport: Rect, scale: f64, size: [u32; 2]) -> Option<[u32; 4]> {
    let r = screen.intersection(&viewport)?;
    let clamp = |v: f64, max: u32| v.clamp(0.0, max as f64);
    let x0 = clamp((r.x * scale).floor() - 1.0, size[0]);
    let y0 = clamp((r.y * scale).floor() - 1.0, size[1]);
    let x1 = clamp((r.right() * scale).ceil() + 1.0, size[0]);
    let y1 = clamp((r.bottom() * scale).ceil() + 1.0, size[1]);
    (x1 > x0 && y1 > y0).then_some([x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32])
}

pub type SharedScope = Arc<Scope>;

// ---------------------------------------------------------------------------------- GPU

const SHADER: &str = r#"
struct P {
    m: mat4x4<f32>,
    b: vec4<f32>,
    dir: vec2<f32>,
    sigma: f32,
    step: f32,
    taps: i32,
};
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
@group(0) @binding(2) var<uniform> p: P;

struct V {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var o: V;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}

@fragment
fn fs_blur(v: V) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(t));
    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var i = -p.taps; i <= p.taps; i = i + 1) {
        let d = f32(i) * p.step;
        let w = exp(-0.5 * d * d / (p.sigma * p.sigma));
        // `b` is the uv box the blur may read: the whole texture, or a backdrop's layer box.
        let uv = clamp(v.uv + p.dir * d / size, p.b.xy, p.b.zw);
        acc = acc + w * textureSampleLevel(t, s, uv, 0.0);
        wsum = wsum + w;
    }
    return acc / wsum;
}

@fragment
fn fs_color(v: V) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(t, s, v.uv, 0.0);
    var rgb = vec3<f32>(0.0);
    if (c.a > 0.0) {
        rgb = c.rgb / c.a;
    }
    let o = clamp(p.m * vec4<f32>(rgb, c.a) + p.b, vec4<f32>(0.0), vec4<f32>(1.0));
    return vec4<f32>(o.rgb * o.a, o.a);
}
"#;

const BLEND_SHADER: &str = r#"
struct BlendParams {
    mode: u32,
    opacity: f32,
    _pad0: u32,
    _pad1: u32,
};
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var dst_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> bp: BlendParams;

struct V {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var o: V;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}

fn lum(c: vec3<f32>) -> f32 {
    return 0.3 * c.r + 0.59 * c.g + 0.11 * c.b;
}

fn sat(c: vec3<f32>) -> f32 {
    return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
}

fn clip_color(c: vec3<f32>) -> vec3<f32> {
    let l = lum(c);
    let lo = min(c.r, min(c.g, c.b));
    let hi = max(c.r, max(c.g, c.b));
    var o = c;
    if (lo < 0.0 && l > lo) {
        o = vec3<f32>(l) + (o - vec3<f32>(l)) * (l / (l - lo));
    }
    if (hi > 1.0 && hi > l) {
        o = vec3<f32>(l) + (o - vec3<f32>(l)) * ((1.0 - l) / (hi - l));
    }
    return clamp(o, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    let d = l - lum(c);
    return clip_color(c + vec3<f32>(d));
}

fn set_sat(c: vec3<f32>, s: f32) -> vec3<f32> {
    let lo = min(c.r, min(c.g, c.b));
    let hi = max(c.r, max(c.g, c.b));
    if (hi > lo) {
        return (c - vec3<f32>(lo)) * (s / (hi - lo));
    }
    return vec3<f32>(0.0);
}

fn hard_light_ch(cb: f32, cs: f32) -> f32 {
    if (cs <= 0.5) {
        return cb * (2.0 * cs);
    }
    let s = 2.0 * cs - 1.0;
    return cb + s - cb * s;
}

fn soft_light_ch(cb: f32, cs: f32) -> f32 {
    if (cs <= 0.5) {
        return cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb);
    }
    var d = sqrt(max(cb, 0.0));
    if (cb <= 0.25) {
        d = ((16.0 * cb - 12.0) * cb + 4.0) * cb;
    }
    return cb + (2.0 * cs - 1.0) * (d - cb);
}

fn dodge_ch(cb: f32, cs: f32) -> f32 {
    if (cb <= 0.0) {
        return 0.0;
    }
    if (cs >= 1.0) {
        return 1.0;
    }
    return min(1.0, cb / (1.0 - cs));
}

fn burn_ch(cb: f32, cs: f32) -> f32 {
    if (cb >= 1.0) {
        return 1.0;
    }
    if (cs <= 0.0) {
        return 0.0;
    }
    return 1.0 - min(1.0, (1.0 - cb) / cs);
}

fn blend_rgb(mode: u32, cb: vec3<f32>, cs: vec3<f32>) -> vec3<f32> {
    switch (mode) {
        case 1u: { return cb * cs; }
        case 2u: { return cb + cs - cb * cs; }
        case 3u: {
            return vec3<f32>(
                hard_light_ch(cs.r, cb.r),
                hard_light_ch(cs.g, cb.g),
                hard_light_ch(cs.b, cb.b),
            );
        }
        case 4u: { return min(cb, cs); }
        case 5u: { return max(cb, cs); }
        case 6u: {
            return vec3<f32>(
                dodge_ch(cb.r, cs.r),
                dodge_ch(cb.g, cs.g),
                dodge_ch(cb.b, cs.b),
            );
        }
        case 7u: {
            return vec3<f32>(
                burn_ch(cb.r, cs.r),
                burn_ch(cb.g, cs.g),
                burn_ch(cb.b, cs.b),
            );
        }
        case 8u: {
            return vec3<f32>(
                hard_light_ch(cb.r, cs.r),
                hard_light_ch(cb.g, cs.g),
                hard_light_ch(cb.b, cs.b),
            );
        }
        case 9u: {
            return vec3<f32>(
                soft_light_ch(cb.r, cs.r),
                soft_light_ch(cb.g, cs.g),
                soft_light_ch(cb.b, cs.b),
            );
        }
        case 10u: { return abs(cb - cs); }
        case 11u: { return cb + cs - 2.0 * cb * cs; }
        case 12u: { return set_lum(set_sat(cs, sat(cb)), lum(cb)); }
        case 13u: { return set_lum(set_sat(cb, sat(cs)), lum(cb)); }
        case 14u: { return set_lum(cs, lum(cb)); }
        case 15u: { return set_lum(cb, lum(cs)); }
        default: { return cs; }
    }
}

@fragment
fn fs_blend(v: V) -> @location(0) vec4<f32> {
    let s = textureSampleLevel(src_tex, samp, v.uv, 0.0) * bp.opacity;
    let d = textureSampleLevel(dst_tex, samp, v.uv, 0.0);
    if (s.a <= 0.0) {
        return d;
    }
    let cs = clamp(s.rgb / s.a, vec3<f32>(0.0), vec3<f32>(1.0));
    var cb = vec3<f32>(0.0);
    if (d.a > 0.0) {
        cb = clamp(d.rgb / d.a, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let b = blend_rgb(bp.mode, cb, cs);
    let out_a = s.a + d.a * (1.0 - s.a);
    let out_rgb = s.a * (1.0 - d.a) * cs + d.a * (1.0 - s.a) * cb + s.a * d.a * b;
    return vec4<f32>(clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(out_a, 0.0, 1.0));
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BlendParams {
    mode: u32,
    opacity: f32,
    _pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    m: [f32; 16],
    b: [f32; 4],
    dir: [f32; 2],
    sigma: f32,
    step: f32,
    taps: i32,
    _pad: [i32; 3],
}

/// Most taps per side of a blur; wider kernels skip texels (the linear sampler fills in).
const MAX_TAPS: i32 = 96;

pub struct FilterPipes {
    layout: wgpu::BindGroupLayout,
    blend_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    blur: wgpu::RenderPipeline,
    color: wgpu::RenderPipeline,
    blend_pipe: wgpu::RenderPipeline,
}

impl FilterPipes {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> FilterPipes {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("filters"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let blend_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blend"),
            source: wgpu::ShaderSource::Wgsl(BLEND_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("filters"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let blend_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blend"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("filters"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("filters"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let blend_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blend"),
            bind_group_layouts: &[Some(&blend_layout)],
            immediate_size: 0,
        });
        let pipeline = |label: &str,
                        mod_ref: &wgpu::ShaderModule,
                        pl_ref: &wgpu::PipelineLayout,
                        entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(pl_ref),
                vertex: wgpu::VertexState {
                    module: mod_ref,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: mod_ref,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        FilterPipes {
            blur: pipeline("filters", &module, &pl, "fs_blur"),
            color: pipeline("filters", &module, &pl, "fs_color"),
            blend_pipe: pipeline("blend", &blend_module, &blend_pl, "fs_blend"),
            layout,
            blend_layout,
            sampler,
        }
    }

    /// Composite premultiplied `src` over `dst` using any of the 16 W3C blend modes into `out`,
    /// scissored to `rect` (device px).
    #[allow(clippy::too_many_arguments)]
    pub fn blend(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::TextureView,
        dst: &wgpu::TextureView,
        out: &wgpu::TextureView,
        mode: BlendMode,
        opacity: f32,
        rect: [u32; 4],
    ) {
        let params = BlendParams {
            mode: blend_mode_index(mode),
            opacity,
            _pad: [0; 2],
        };
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("blend params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blend"),
            layout: &self.blend_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(dst),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: buf.as_entire_binding(),
                },
            ],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("blend"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.blend_pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.set_scissor_rect(rect[0], rect[1], rect[2], rect[3]);
        pass.draw(0..3, 0..1);
    }

    #[allow(clippy::too_many_arguments)]
    fn pass(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        src: &wgpu::TextureView,
        dst: &wgpu::TextureView,
        params: Params,
        rect: [u32; 4],
    ) {
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("filter params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("filter"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: buf.as_entire_binding(),
                },
            ],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("filter"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.set_scissor_rect(rect[0], rect[1], rect[2], rect[3]);
        pass.draw(0..3, 0..1);
    }

    /// Run `filters` over `src` (a full-size texture), ping-ponging through the two `scratch`
    /// views. Returns the view holding the result (`src` itself when nothing needed drawing) and
    /// the index of a `scratch` view that does not alias it.
    /// `px` is device px per world unit, for the blur radius. Every pass draws only inside
    /// `rect` (device px, see [`pass_rect`]); with `confine`, blurs read only inside it too, so
    /// a backdrop filter sees only the area under its layer.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &self,
        device: &wgpu::Device,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::TextureView,
        src_size: [u32; 2],
        scratch: [&wgpu::TextureView; 2],
        filters: &[Filter],
        px: f64,
        rect: [u32; 4],
        confine: bool,
    ) -> (wgpu::TextureView, usize) {
        let size = [src_size[0] as f32, src_size[1] as f32];
        let read = if confine {
            [
                (rect[0] as f32 + 0.5) / size[0],
                (rect[1] as f32 + 0.5) / size[1],
                ((rect[0] + rect[2]) as f32 - 0.5) / size[0],
                ((rect[1] + rect[3]) as f32 - 0.5) / size[1],
            ]
        } else {
            [0.0, 0.0, 1.0, 1.0]
        };
        let mut cur = src.clone();
        let mut next = 0usize;
        let mut step = |cur: &mut wgpu::TextureView,
                        pipeline: &wgpu::RenderPipeline,
                        params: Params,
                        enc: &mut wgpu::CommandEncoder| {
            let dst = scratch[next];
            self.pass(device, enc, pipeline, cur, dst, params, rect);
            *cur = dst.clone();
            next ^= 1;
        };
        let base = Params {
            m: [0.0; 16],
            b: [0.0; 4],
            dir: [0.0; 2],
            sigma: 1.0,
            step: 1.0,
            taps: 0,
            _pad: [0; 3],
        };
        for f in filters.iter().filter(|f| f.visible) {
            if f.kind == FilterKind::Blur {
                let sigma = sigma_px(f.value, px, 1.0);
                if sigma < 0.05 {
                    continue;
                }
                let want = (sigma * 3.0).ceil() as i32;
                let taps = want.clamp(1, MAX_TAPS);
                let stride = (want as f32 / taps as f32).max(1.0);
                for dir in [[1.0, 0.0], [0.0, 1.0]] {
                    let p = Params {
                        b: read,
                        dir,
                        sigma,
                        step: stride,
                        taps,
                        ..base
                    };
                    step(&mut cur, &self.blur, p, enc);
                }
            } else if let Some(m) = color_matrix(f.kind, f.value) {
                // Columns of the 3x3 colour block; the alpha row stays the identity.
                let mut cols = [0.0f32; 16];
                for r in 0..4 {
                    for c in 0..4 {
                        cols[c * 4 + r] = m[r * 5 + c];
                    }
                }
                let p = Params {
                    m: cols,
                    b: [m[4], m[9], m[14], m[19]],
                    ..base
                };
                step(&mut cur, &self.color, p, enc);
            }
        }
        (cur, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    #[test]
    fn matrices_follow_the_filter_effects_spec() {
        let m = |k, v| color_matrix(k, v).unwrap();
        let red = [1.0, 0.0, 0.0, 1.0];
        let gray = apply_matrix(&m(FilterKind::Grayscale, 100.0), red);
        assert!(close(gray, [0.2126, 0.2126, 0.2126, 1.0]), "{gray:?}");
        let half = apply_matrix(&m(FilterKind::Grayscale, 50.0), red);
        assert!(close(half, [0.6063, 0.1063, 0.1063, 1.0]), "{half:?}");
        let inv = apply_matrix(&m(FilterKind::Invert, 100.0), [1.0, 1.0, 1.0, 1.0]);
        assert!(close(inv, [0.0, 0.0, 0.0, 1.0]));
        let bright = apply_matrix(&m(FilterKind::Brightness, 150.0), [0.4, 0.4, 0.4, 1.0]);
        assert!(close(bright, [0.6, 0.6, 0.6, 1.0]));
        let contrast = apply_matrix(&m(FilterKind::Contrast, 200.0), [0.25, 0.5, 0.75, 1.0]);
        assert!(close(contrast, [0.0, 0.5, 1.0, 1.0]), "{contrast:?}");
        let sep = apply_matrix(&m(FilterKind::Sepia, 100.0), [1.0, 1.0, 1.0, 1.0]);
        assert!(close(sep, [1.0, 1.0, 0.937, 1.0]), "{sep:?}");
        let sat0 = apply_matrix(&m(FilterKind::Saturate, 0.0), red);
        assert!(close(sat0, [0.213, 0.213, 0.213, 1.0]));
        let hue = apply_matrix(&m(FilterKind::HueRotate, 120.0), red);
        // Red rotated by 120 degrees lands on green-dominant.
        assert!(hue[1] > hue[0] && hue[1] > hue[2], "{hue:?}");
        // Identity values leave the color alone.
        for (k, v) in [
            (FilterKind::Brightness, 100.0),
            (FilterKind::Contrast, 100.0),
            (FilterKind::Saturate, 100.0),
            (FilterKind::Grayscale, 0.0),
            (FilterKind::Invert, 0.0),
            (FilterKind::Sepia, 0.0),
            (FilterKind::HueRotate, 0.0),
        ] {
            let c = [0.3, 0.6, 0.9, 1.0];
            assert!(close(apply_matrix(&m(k, v), c), c), "{k:?}");
        }
        assert!(color_matrix(FilterKind::Blur, 4.0).is_none());
    }

    #[test]
    fn blur_sigma_is_half_the_radius_at_zoom() {
        assert_eq!(sigma_px(8.0, 1.0, 1.0), 4.0);
        assert_eq!(sigma_px(8.0, 2.0, 2.0), 16.0);
        assert_eq!(sigma_px(-3.0, 1.0, 1.0), 0.0);
    }

    #[test]
    fn blend_cpu_reference_handles_all_modes_and_edges() {
        let src = [0.8, 0.3, 0.2, 0.6];
        let dst = [0.2, 0.5, 0.9, 0.8];
        for (i, mode) in BlendMode::ALL.iter().enumerate() {
            assert_eq!(blend_mode_index(*mode), i as u32);
            let out = apply_blend(*mode, src, dst);
            assert!(out.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        }
        // Edge divisions for dodge, burn, soft light and HSL modes.
        for s in [
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0, 1.0],
        ] {
            for d in [
                [0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ] {
                for mode in BlendMode::ALL {
                    let out = apply_blend(mode, s, d);
                    assert!(
                        out.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
                        "{mode:?} {s:?} {d:?}"
                    );
                }
            }
        }
    }
}
