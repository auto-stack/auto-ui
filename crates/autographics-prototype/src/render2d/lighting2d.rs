//! 2D day/night curves (`DayNightCurve2D`), `CanvasModulate`, real-time
//! `LightOccluder2D` hard/PCF soft shadows, additive/subtractive lights,
//! and offscreen lightmap compositor (`W2D-2A` + `W2D-6`).

use serde::{Deserialize, Serialize};

use crate::renderer::{error::RendererError, GpuDevice};

pub const DEFAULT_MAX_LIGHTS_2D: usize = 256;
pub const MAX_OCCLUDER_SEGMENTS_2D: usize = 1024;
const LIGHT_INSTANCE_STRIDE: usize = 96; // 6 x vec4<f32>
const SEG_STRIDE: usize = 32; // 2 x vec4<f32>

/// Shadow edge filter mode matching Godot `Light2D.shadow_filter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowFilter2D {
    #[default]
    None,
    Pcf5,
    Pcf13,
}

impl ShadowFilter2D {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Pcf5 => 1,
            Self::Pcf13 => 2,
        }
    }
}

/// Blending mode for 2D lights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightBlendMode {
    #[default]
    Add,
    Sub,
    Mix,
}

/// Polygon edge winding cull mode matching Godot `OccluderPolygon2D.cull_mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OccluderCullMode {
    #[default]
    Disabled,
    Clockwise,
    CounterClockwise,
}

impl OccluderCullMode {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Disabled => 0,
            Self::Clockwise => 1,
            Self::CounterClockwise => 2,
        }
    }
}

/// Individual world-space segment extracted from a [`LightOccluder2D`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowSegment2d {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub light_mask: u32,
    pub cull_mode: OccluderCullMode,
}

/// 2D polygon / box occluder blocking shadow-casting lights in [`Lighting2dPass`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightOccluder2D {
    pub id: String,
    pub polygon: Vec<[f32; 2]>,
    #[serde(default = "default_true")]
    pub closed: bool,
    #[serde(default)]
    pub cull_mode: OccluderCullMode,
    #[serde(default = "default_mask_one")]
    pub light_mask: u32,
}

fn default_true() -> bool {
    true
}

fn default_mask_one() -> u32 {
    1
}

impl LightOccluder2D {
    pub fn rect(id: impl Into<String>, min: [f32; 2], max: [f32; 2]) -> Self {
        Self {
            id: id.into(),
            polygon: vec![
                [min[0], min[1]],
                [max[0], min[1]],
                [max[0], max[1]],
                [min[0], max[1]],
            ],
            closed: true,
            cull_mode: OccluderCullMode::Disabled,
            light_mask: 1,
        }
    }

    pub fn polygon(id: impl Into<String>, polygon: Vec<[f32; 2]>) -> Self {
        Self {
            id: id.into(),
            polygon,
            closed: true,
            cull_mode: OccluderCullMode::Disabled,
            light_mask: 1,
        }
    }

    pub fn to_segments(&self) -> Vec<ShadowSegment2d> {
        let n = self.polygon.len();
        if n < 2 {
            return Vec::new();
        }
        let edge_count = if self.closed { n } else { n - 1 };
        let mut out = Vec::with_capacity(edge_count);
        for i in 0..edge_count {
            let a = self.polygon[i];
            let b = self.polygon[(i + 1) % n];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            if dx * dx + dy * dy > 1e-8 {
                out.push(ShadowSegment2d {
                    a,
                    b,
                    light_mask: self.light_mask,
                    cull_mode: self.cull_mode,
                });
            }
        }
        out
    }
}

/// Global ambient light multiplier for 2D scenes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanvasModulate {
    pub enabled: bool,
    pub ambient: [f32; 3],
}

impl Default for CanvasModulate {
    fn default() -> Self {
        Self {
            enabled: false,
            ambient: [1.0, 1.0, 1.0],
        }
    }
}

impl CanvasModulate {
    /// Computes smooth time-of-day ambient tint for normalized day fraction `t_01`
    /// (`0.0 = midnight, 0.25 = dawn, 0.5 = noon, 0.78 = dusk, 1.0 = midnight`).
    pub fn from_time_of_day(t_01: f32) -> Self {
        let sample = DayNightCurve2D::stardew_default().sample(t_01);
        Self {
            enabled: true,
            ambient: sample.ambient,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayNightKeyframe {
    pub t_01: f32,
    pub ambient: [f32; 3],
    pub sun_dir: [f32; 2],
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayNightSample {
    pub t_01: f32,
    pub ambient: [f32; 3],
    pub sun_dir: [f32; 2],
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
}

/// Cyclical 24-hour color & directional-sun curve for top-down 2D games.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayNightCurve2D {
    pub keyframes: Vec<DayNightKeyframe>,
}

impl Default for DayNightCurve2D {
    fn default() -> Self {
        Self::stardew_default()
    }
}

impl DayNightCurve2D {
    pub fn stardew_default() -> Self {
        Self {
            keyframes: vec![
                DayNightKeyframe {
                    t_01: 0.00,
                    ambient: [0.18, 0.22, 0.38],
                    sun_dir: [-0.25, 0.85],
                    sun_color: [0.35, 0.45, 0.82],
                    sun_intensity: 0.12,
                },
                DayNightKeyframe {
                    t_01: 0.25,
                    ambient: [0.82, 0.72, 0.68],
                    sun_dir: [0.85, -0.35],
                    sun_color: [1.00, 0.78, 0.56],
                    sun_intensity: 0.45,
                },
                DayNightKeyframe {
                    t_01: 0.50,
                    ambient: [1.00, 0.99, 0.96],
                    sun_dir: [0.12, -0.92],
                    sun_color: [1.00, 0.98, 0.92],
                    sun_intensity: 0.75,
                },
                DayNightKeyframe {
                    t_01: 0.78,
                    ambient: [0.42, 0.44, 0.68],
                    sun_dir: [-0.88, -0.32],
                    sun_color: [1.00, 0.58, 0.34],
                    sun_intensity: 0.48,
                },
                DayNightKeyframe {
                    t_01: 1.00,
                    ambient: [0.18, 0.22, 0.38],
                    sun_dir: [-0.25, 0.85],
                    sun_color: [0.35, 0.45, 0.82],
                    sun_intensity: 0.12,
                },
            ],
        }
    }

    pub fn sample(&self, t_01: f32) -> DayNightSample {
        if self.keyframes.is_empty() {
            return DayNightSample {
                t_01,
                ambient: [1.0, 1.0, 1.0],
                sun_dir: [0.0, -1.0],
                sun_color: [1.0, 1.0, 1.0],
                sun_intensity: 0.5,
            };
        }
        let mut keys = self.keyframes.clone();
        keys.sort_by(|a, b| a.t_01.total_cmp(&b.t_01));
        let t = t_01.rem_euclid(1.0);
        for win in keys.windows(2) {
            let a = &win[0];
            let b = &win[1];
            if t >= a.t_01 && t <= b.t_01 {
                let u = ((t - a.t_01) / (b.t_01 - a.t_01).max(1e-5)).clamp(0.0, 1.0);
                let mut sx = a.sun_dir[0] + (b.sun_dir[0] - a.sun_dir[0]) * u;
                let mut sy = a.sun_dir[1] + (b.sun_dir[1] - a.sun_dir[1]) * u;
                let slen = (sx * sx + sy * sy).sqrt().max(1e-5);
                sx /= slen;
                sy /= slen;
                return DayNightSample {
                    t_01: t,
                    ambient: lerp3(a.ambient, b.ambient, u),
                    sun_dir: [sx, sy],
                    sun_color: lerp3(a.sun_color, b.sun_color, u),
                    sun_intensity: a.sun_intensity + (b.sun_intensity - a.sun_intensity) * u,
                };
            }
        }
        let last = keys.last().expect("non-empty keys");
        DayNightSample {
            t_01: t,
            ambient: last.ambient,
            sun_dir: last.sun_dir,
            sun_color: last.sun_color,
            sun_intensity: last.sun_intensity,
        }
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], u: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

fn default_intensity() -> f32 {
    1.0
}

fn default_falloff() -> f32 {
    1.6
}

fn default_light_height() -> f32 {
    0.45
}

fn default_shadow_smooth() -> f32 {
    0.16
}

/// 2D radial point light or directional cone spotlight with optional real-time
/// `LightOccluder2D` shadow casting and normal-map height (`PLAN-201` + `PLAN-226`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointLight2d {
    pub position: [f32; 2],
    pub radius: f32,
    pub color: [f32; 3],
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    #[serde(default = "default_falloff")]
    pub falloff: f32,
    #[serde(default)]
    pub cone_dir: Option<[f32; 2]>,
    #[serde(default)]
    pub cone_cos_half_angle: f32,
    #[serde(default = "default_light_height")]
    pub height: f32,
    #[serde(default)]
    pub shadow_enabled: bool,
    #[serde(default)]
    pub shadow_filter: ShadowFilter2D,
    #[serde(default = "default_shadow_smooth")]
    pub shadow_smooth: f32,
    #[serde(default)]
    pub shadow_color: [f32; 4],
    #[serde(default = "default_mask_one")]
    pub light_mask: u32,
    #[serde(default)]
    pub blend_mode: LightBlendMode,
    /// `0` = smooth radial/cone, `1` = stained-glass radial ribs, `2` = concentric lantern rings,
    /// `3` = canopy leaf dapple cookie, `4` = diagonal volumetric god-ray shaft.
    #[serde(default)]
    pub pattern_mode: u32,
    #[serde(default)]
    pub flicker_amp: f32,
    #[serde(default)]
    pub flicker_speed: f32,
    #[serde(default = "default_z_min")]
    pub z_min: i32,
    #[serde(default = "default_z_max")]
    pub z_max: i32,
}

fn default_z_min() -> i32 {
    -1024
}

fn default_z_max() -> i32 {
    1024
}

impl PointLight2d {
    pub fn radial(position: [f32; 2], radius: f32, color: [f32; 3], intensity: f32) -> Self {
        Self {
            position,
            radius,
            color,
            intensity,
            falloff: 1.6,
            cone_dir: None,
            cone_cos_half_angle: 0.0,
            height: 0.45,
            shadow_enabled: false,
            shadow_filter: ShadowFilter2D::None,
            shadow_smooth: 0.16,
            shadow_color: [0.0, 0.0, 0.0, 0.0],
            light_mask: 1,
            blend_mode: LightBlendMode::Add,
            pattern_mode: 0,
            flicker_amp: 0.0,
            flicker_speed: 0.0,
            z_min: -1024,
            z_max: 1024,
        }
    }

    pub fn effective_intensity(&self, time_sec: f32) -> f32 {
        if self.flicker_amp.abs() <= 1e-4 || self.flicker_speed.abs() <= 1e-4 {
            return self.intensity;
        }
        let mod_v = 1.0 + (time_sec * self.flicker_speed).sin() * self.flicker_amp.clamp(0.0, 0.85);
        (self.intensity * mod_v).max(0.0)
    }

    pub fn radial_shadowed(
        position: [f32; 2],
        radius: f32,
        color: [f32; 3],
        intensity: f32,
        filter: ShadowFilter2D,
        smooth: f32,
    ) -> Self {
        let mut l = Self::radial(position, radius, color, intensity);
        l.shadow_enabled = true;
        l.shadow_filter = filter;
        l.shadow_smooth = smooth;
        l
    }

    pub fn contribution_at(&self, point: [f32; 2]) -> [f32; 3] {
        if self.radius <= 0.0 || self.intensity <= 0.0 {
            return [0.0; 3];
        }
        let dx = point[0] - self.position[0];
        let dy = point[1] - self.position[1];
        let dist = (dx * dx + dy * dy).sqrt();
        if dist >= self.radius {
            return [0.0; 3];
        }
        let radial = (1.0 - dist / self.radius)
            .clamp(0.0, 1.0)
            .powf(self.falloff.max(0.1));
        let cone_factor = if let Some(dir) = self.cone_dir {
            let dir_len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
            if dist > 1e-5 && dir_len > 1e-5 {
                let cos_a = (dx * dir[0] + dy * dir[1]) / (dist * dir_len);
                if cos_a >= self.cone_cos_half_angle {
                    ((cos_a - self.cone_cos_half_angle)
                        / (1.0 - self.cone_cos_half_angle).max(1e-3))
                    .clamp(0.0, 1.0)
                } else {
                    0.0
                }
            } else {
                1.0
            }
        } else {
            1.0
        };
        let gain = radial * cone_factor * self.intensity;
        [
            self.color[0] * gain,
            self.color[1] * gain,
            self.color[2] * gain,
        ]
    }
}

/// CPU exact segment occlusion test matching WGSL `ray_seg_hit`.
pub fn ray_segment_occluded(
    light_pos: [f32; 2],
    point: [f32; 2],
    seg: &ShadowSegment2d,
) -> bool {
    let rx = point[0] - light_pos[0];
    let ry = point[1] - light_pos[1];
    let sx = seg.b[0] - seg.a[0];
    let sy = seg.b[1] - seg.a[1];
    let denom = rx * sy - ry * sx;
    if denom.abs() < 1e-6 {
        return false;
    }
    match seg.cull_mode {
        OccluderCullMode::Disabled => {}
        OccluderCullMode::Clockwise => {
            if denom > 0.0 {
                return false;
            }
        }
        OccluderCullMode::CounterClockwise => {
            if denom < 0.0 {
                return false;
            }
        }
    }
    let qpx = seg.a[0] - light_pos[0];
    let qpy = seg.a[1] - light_pos[1];
    let t = (qpx * sy - qpy * sx) / denom;
    let u = (qpx * ry - qpy * rx) / denom;
    t > 0.002 && t < 0.996 && (0.0..=1.0).contains(&u)
}

fn visibility_single_ray(
    light_pos: [f32; 2],
    point: [f32; 2],
    light_mask: u32,
    segments: &[ShadowSegment2d],
) -> bool {
    for seg in segments {
        if seg.light_mask & light_mask != 0 && ray_segment_occluded(light_pos, point, seg) {
            return false;
        }
    }
    true
}

/// Evaluates `[0.0, 1.0]` shadow visibility factor matching WGSL `None / Pcf5 / Pcf13`.
pub fn shadow_visibility_at(
    light: &PointLight2d,
    point: [f32; 2],
    occluders: &[LightOccluder2D],
) -> f32 {
    if !light.shadow_enabled || occluders.is_empty() {
        return 1.0;
    }
    let mut segs = Vec::new();
    for occ in occluders {
        if occ.light_mask & light.light_mask != 0 {
            segs.extend(occ.to_segments());
        }
    }
    shadow_visibility_segments(light, point, &segs)
}

pub fn shadow_visibility_segments(
    light: &PointLight2d,
    point: [f32; 2],
    segments: &[ShadowSegment2d],
) -> f32 {
    if !light.shadow_enabled || segments.is_empty() {
        return 1.0;
    }
    let sm = light.shadow_smooth.max(0.02);
    match light.shadow_filter {
        ShadowFilter2D::None => {
            if visibility_single_ray(light.position, point, light.light_mask, segments) {
                1.0
            } else {
                0.0
            }
        }
        ShadowFilter2D::Pcf5 => {
            let offsets = [[0.0, 0.0], [sm, 0.0], [-sm, 0.0], [0.0, sm], [0.0, -sm]];
            let mut hits = 0.0;
            for o in offsets {
                if visibility_single_ray(
                    [light.position[0] + o[0], light.position[1] + o[1]],
                    point,
                    light.light_mask,
                    segments,
                ) {
                    hits += 1.0;
                }
            }
            hits / 5.0
        }
        ShadowFilter2D::Pcf13 => {
            let h = sm * 0.5;
            let d = sm * std::f32::consts::FRAC_1_SQRT_2;
            let offsets = [
                [0.0, 0.0],
                [h, 0.0],
                [-h, 0.0],
                [0.0, h],
                [0.0, -h],
                [sm, 0.0],
                [-sm, 0.0],
                [0.0, sm],
                [0.0, -sm],
                [d, d],
                [-d, d],
                [d, -d],
                [-d, -d],
            ];
            let mut hits = 0.0;
            for o in offsets {
                if visibility_single_ray(
                    [light.position[0] + o[0], light.position[1] + o[1]],
                    point,
                    light.light_mask,
                    segments,
                ) {
                    hits += 1.0;
                }
            }
            hits / 13.0
        }
    }
}

/// Evaluates clamped final RGB light multiplier (`ambient + sum(lights)`) without occluders.
pub fn evaluate_light_at(ambient: [f32; 3], lights: &[PointLight2d], point: [f32; 2]) -> [f32; 3] {
    evaluate_light_with_shadows(ambient, lights, &[], point)
}

/// Evaluates clamped final RGB light multiplier (`ambient + shadowed Add - Sub`) at `point`.
pub fn evaluate_light_with_shadows(
    ambient: [f32; 3],
    lights: &[PointLight2d],
    occluders: &[LightOccluder2D],
    point: [f32; 2],
) -> [f32; 3] {
    let mut segs = Vec::new();
    for occ in occluders {
        segs.extend(occ.to_segments());
    }
    let mut acc = ambient;
    for l in lights {
        let base = l.contribution_at(point);
        if base[0] <= 0.0 && base[1] <= 0.0 && base[2] <= 0.0 {
            continue;
        }
        let vis = shadow_visibility_segments(l, point, &segs);
        let sc = [
            l.shadow_color[0] * l.shadow_color[3],
            l.shadow_color[1] * l.shadow_color[3],
            l.shadow_color[2] * l.shadow_color[3],
        ];
        let contrib = [
            sc[0] + (base[0] - sc[0]) * vis,
            sc[1] + (base[1] - sc[1]) * vis,
            sc[2] + (base[2] - sc[2]) * vis,
        ];
        match l.blend_mode {
            LightBlendMode::Add => {
                acc[0] += contrib[0];
                acc[1] += contrib[1];
                acc[2] += contrib[2];
            }
            LightBlendMode::Sub => {
                acc[0] = (acc[0] - contrib[0]).max(0.0);
                acc[1] = (acc[1] - contrib[1]).max(0.0);
                acc[2] = (acc[2] - contrib[2]).max(0.0);
            }
            LightBlendMode::Mix => {
                let m = contrib[0].max(contrib[1]).max(contrib[2]).clamp(0.0, 1.0);
                for c in 0..3 {
                    acc[c] = acc[c] * (1.0 - m) + contrib[c];
                }
            }
        }
    }
    [
        acc[0].clamp(0.0, 1.0),
        acc[1].clamp(0.0, 1.0),
        acc[2].clamp(0.0, 1.0),
    ]
}

fn default_dir2() -> [f32; 2] {
    [0.35, 0.93]
}
fn default_white3() -> [f32; 3] {
    [1.0, 0.95, 0.85]
}
fn default_dir_shadow_dist() -> f32 {
    12.0
}

/// Global parallel directional 2D light (`Godot DirectionalLight2D`) casting parallel rays across the viewport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectionalLight2D {
    pub direction: [f32; 2],
    pub color: [f32; 3],
    pub intensity: f32,
    pub shadow_enabled: bool,
    pub shadow_max_distance: f32,
    pub shadow_filter: ShadowFilter2D,
    pub shadow_smooth: f32,
    pub shadow_color: [f32; 4],
    pub light_mask: u32,
    pub blend_mode: LightBlendMode,
}

impl Default for DirectionalLight2D {
    fn default() -> Self {
        Self {
            direction: default_dir2(),
            color: default_white3(),
            intensity: 0.75,
            shadow_enabled: true,
            shadow_max_distance: default_dir_shadow_dist(),
            shadow_filter: ShadowFilter2D::Pcf5,
            shadow_smooth: 0.08,
            shadow_color: [0.06, 0.08, 0.16, 0.72],
            light_mask: 1,
            blend_mode: LightBlendMode::Add,
        }
    }
}

const MAX_DIR_LIGHTS_2D: usize = 16;
const DIR_LIGHT_STRIDE: usize = 64; // 4 x vec4<f32>

const LIGHT_SHADER: &str = r#"
@group(0) @binding(0)
var<uniform> camera: mat4x4<f32>;

struct LightInst {
    pos_rad: vec4<f32>,    // x, y, radius, falloff
    color_int: vec4<f32>,  // r, g, b, intensity
    cone: vec4<f32>,       // dir_x, dir_y, cos_half_angle, has_cone
    shadow_cfg: vec4<f32>, // enabled (>0.5), filter (0/1/2), smooth, mask_f32
    shadow_col: vec4<f32>, // r, g, b, a
    extra: vec4<f32>,      // height, blend_mode (0=Add,1=Sub,2=Mix), pattern_mode, 0
};

@group(0) @binding(1)
var<storage, read> lights: array<LightInst>;

struct ShadowSeg {
    a_b: vec4<f32>,      // ax, ay, bx, by
    seg_meta: vec4<u32>, // mask, cull_mode, 0, 0
};

@group(0) @binding(2)
var<storage, read> segments: array<ShadowSeg>;

@group(0) @binding(3)
var<uniform> shadow_params: vec4<u32>; // x = seg_count

struct LightOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) falloff_int: vec2<f32>,
    @location(2) color: vec3<f32>,
    @location(3) cone: vec4<f32>,
    @location(4) world_pos: vec2<f32>,
    @location(5) light_pos: vec2<f32>,
    @location(6) shadow_cfg: vec4<f32>,
    @location(7) shadow_col: vec4<f32>,
    @location(8) extra: vec4<f32>,
};

@vertex
fn vs_light(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> LightOut {
    let l = lights[ii];
    let corner = vec2<f32>(
        f32((vi << 1u) & 2u),
        f32(vi & 2u),
    ) - vec2<f32>(1.0, 1.0);
    let world_xy = l.pos_rad.xy + corner * l.pos_rad.z;
    var out: LightOut;
    out.position = camera * vec4<f32>(world_xy, 0.0, 1.0);
    out.local = corner;
    out.falloff_int = vec2<f32>(max(l.pos_rad.w, 0.1), max(l.color_int.w, 0.0));
    out.color = l.color_int.xyz;
    out.cone = l.cone;
    out.world_pos = world_xy;
    out.light_pos = l.pos_rad.xy;
    out.shadow_cfg = l.shadow_cfg;
    out.shadow_col = l.shadow_col;
    out.extra = l.extra;
    return out;
}

fn ray_seg_occluded(lpos: vec2<f32>, p: vec2<f32>, seg: ShadowSeg) -> bool {
    let r = p - lpos;
    let s = seg.a_b.zw - seg.a_b.xy;
    let denom = r.x * s.y - r.y * s.x;
    if abs(denom) < 1e-6 {
        return false;
    }
    if seg.seg_meta.y == 1u && denom > 0.0 {
        return false;
    }
    if seg.seg_meta.y == 2u && denom < 0.0 {
        return false;
    }
    let qp = seg.a_b.xy - lpos;
    let t = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    return t > 0.002 && t < 0.996 && u >= 0.0 && u <= 1.0;
}

fn ray_visible(lpos: vec2<f32>, p: vec2<f32>, lmask: u32, seg_count: u32) -> f32 {
    for (var i: u32 = 0u; i < seg_count; i = i + 1u) {
        let seg = segments[i];
        if (seg.seg_meta.x & lmask) != 0u && ray_seg_occluded(lpos, p, seg) {
            return 0.0;
        }
    }
    return 1.0;
}

@fragment
fn fs_light(in: LightOut) -> @location(0) vec4<f32> {
    let d = length(in.local);
    if d >= 1.0 {
        discard;
    }
    var atten = pow(clamp(1.0 - d, 0.0, 1.0), in.falloff_int.x) * in.falloff_int.y;
    let pmode = u32(max(in.extra.z, 0.0) + 0.5);
    if pmode == 1u && d > 1e-4 {
        let ang = atan2(in.local.y, in.local.x);
        atten = atten * (0.55 + 0.45 * cos(ang * 12.0));
    } else if pmode == 2u {
        atten = atten * (0.65 + 0.35 * cos(d * 18.0));
    } else if pmode == 3u {
        let wp = in.world_pos;
        let dapple = 0.55
            + 0.45 * sin(wp.x * 3.4 + sin(wp.y * 2.1)) * cos(wp.y * 3.1 - cos(wp.x * 1.9));
        atten = atten * clamp(dapple, 0.15, 1.25);
    } else if pmode == 4u {
        let diag = abs((in.local.x * 0.72) - (in.local.y * 0.48));
        let shaft = clamp(1.0 - diag * 2.6, 0.0, 1.0);
        let rib = 0.65 + 0.35 * sin((in.local.x + in.local.y) * 10.0);
        atten = atten * pow(shaft, 1.3) * rib * 1.35;
    }
    if in.cone.w > 0.5 && d > 1e-4 {
        let dir = normalize(in.local);
        let c = dot(dir, in.cone.xy);
        if c < in.cone.z {
            atten = 0.0;
        } else {
            atten = atten * clamp((c - in.cone.z) / max(1.0 - in.cone.z, 1e-3), 0.0, 1.0);
        }
    }

    var vis = 1.0;
    let seg_count = shadow_params.x;
    if in.shadow_cfg.x > 0.5 && seg_count > 0u {
        let lmask = u32(max(in.shadow_cfg.w, 0.0) + 0.5);
        let filter_id = u32(in.shadow_cfg.y + 0.5);
        let sm = max(in.shadow_cfg.z, 0.02);
        if filter_id == 0u {
            vis = ray_visible(in.light_pos, in.world_pos, lmask, seg_count);
        } else if filter_id == 1u {
            var acc = ray_visible(in.light_pos, in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(sm, 0.0), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(-sm, 0.0), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(0.0, sm), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(0.0, -sm), in.world_pos, lmask, seg_count);
            vis = acc * 0.2;
        } else {
            let h = sm * 0.5;
            let o = sm * 0.70710677;
            var acc = ray_visible(in.light_pos, in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(h, 0.0), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(-h, 0.0), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(0.0, h), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(0.0, -h), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(sm, 0.0), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(-sm, 0.0), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(0.0, sm), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(0.0, -sm), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(o, o), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(-o, o), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(o, -o), in.world_pos, lmask, seg_count);
            acc += ray_visible(in.light_pos + vec2<f32>(-o, -o), in.world_pos, lmask, seg_count);
            vis = acc / 13.0;
        }
    }

    let lit = in.color * atten;
    let scol = in.shadow_col.rgb * in.shadow_col.a * clamp(atten, 0.0, 1.0);
    let final_rgb = mix(scol, lit, vis);
    let out_a = select(1.0, clamp(atten * vis, 0.0, 1.0), in.extra.y > 1.5);
    return vec4<f32>(final_rgb, out_a);
}
"#;

const DIR_LIGHT_SHADER: &str = r#"
struct DirLightInst {
    dir_dist: vec4<f32>,   // norm_dx, norm_dy, shadow_max_dist, intensity
    color_cfg: vec4<f32>,  // r, g, b, shadow_enabled (>0.5)
    shadow_cfg: vec4<f32>, // filter (0/1/2), smooth, mask_f32, blend_mix (>0.5)
    shadow_col: vec4<f32>, // r, g, b, a
};

struct ShadowSeg {
    a_b: vec4<f32>,
    seg_info: vec4<u32>,
};

@group(0) @binding(0)
var<uniform> cam_rect: vec4<f32>; // left, top, width, height

@group(0) @binding(1)
var<storage, read> dir_lights: array<DirLightInst>;

@group(0) @binding(2)
var<storage, read> segments: array<ShadowSeg>;

@group(0) @binding(3)
var<uniform> shadow_params: vec4<u32>; // x = seg_count

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) idx: u32,
};

@vertex
fn vs_dir(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let x = f32((vi & 1u) << 2u) - 1.0;
    let y = f32((vi & 2u) << 1u) - 1.0;
    var out: VsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    out.idx = ii;
    return out;
}

fn dir_ray_occluded(lpos: vec2<f32>, p: vec2<f32>, seg: ShadowSeg) -> bool {
    let r = p - lpos;
    let s = seg.a_b.zw - seg.a_b.xy;
    let denom = r.x * s.y - r.y * s.x;
    if abs(denom) < 1e-6 {
        return false;
    }
    if seg.seg_info.y == 1u && denom > 0.0 {
        return false;
    }
    if seg.seg_info.y == 2u && denom < 0.0 {
        return false;
    }
    let qp = seg.a_b.xy - lpos;
    let t = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    return t > 0.002 && t < 0.996 && u >= 0.0 && u <= 1.0;
}

fn dir_visible(lpos: vec2<f32>, p: vec2<f32>, lmask: u32, scount: u32) -> f32 {
    for (var i: u32 = 0u; i < scount; i = i + 1u) {
        let seg = segments[i];
        if (seg.seg_info.x & lmask) != 0u && dir_ray_occluded(lpos, p, seg) {
            return 0.0;
        }
    }
    return 1.0;
}

@fragment
fn fs_dir(in: VsOut) -> @location(0) vec4<f32> {
    let dl = dir_lights[in.idx];
    let world_p = cam_rect.xy + in.uv * cam_rect.zw;
    let sun_origin = world_p - dl.dir_dist.xy * max(dl.dir_dist.z, 1.0);
    var vis = 1.0;
    let scount = shadow_params.x;
    if dl.color_cfg.w > 0.5 && scount > 0u {
        let lmask = u32(max(dl.shadow_cfg.z, 0.0) + 0.5);
        let fid = u32(dl.shadow_cfg.x + 0.5);
        let perp = vec2<f32>(-dl.dir_dist.y, dl.dir_dist.x) * max(dl.shadow_cfg.y, 0.02);
        if fid == 0u {
            vis = dir_visible(sun_origin, world_p, lmask, scount);
        } else {
            var acc = dir_visible(sun_origin, world_p, lmask, scount);
            acc += dir_visible(sun_origin + perp, world_p, lmask, scount);
            acc += dir_visible(sun_origin - perp, world_p, lmask, scount);
            acc += dir_visible(sun_origin + perp * 0.5, world_p, lmask, scount);
            acc += dir_visible(sun_origin - perp * 0.5, world_p, lmask, scount);
            vis = acc * 0.2;
        }
    }
    let lit = dl.color_cfg.rgb * max(dl.dir_dist.w, 0.0);
    let scol = dl.shadow_col.rgb * dl.shadow_col.a;
    let final_rgb = mix(scol, lit, vis);
    let out_a = select(1.0, clamp(dl.dir_dist.w * vis, 0.0, 1.0), dl.shadow_cfg.w > 0.5);
    return vec4<f32>(final_rgb, out_a);
}
"#;

const COMPOSITE_SHADER: &str = r#"
@group(0) @binding(0)
var lightmap_tex: texture_2d<f32>;

@group(0) @binding(1)
var lightmap_sampler: sampler;

@group(0) @binding(2)
var<uniform> fade_rgba: vec4<f32>;

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FsOut {
    let x = f32((vi & 1u) << 2u) - 1.0;
    let y = f32((vi & 2u) << 1u) - 1.0;
    var out: FsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_multiply_light(in: FsOut) -> @location(0) vec4<f32> {
    let l = textureSampleLevel(lightmap_tex, lightmap_sampler, in.uv, 0.0);
    return vec4<f32>(clamp(l.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

@fragment
fn fs_fade_overlay(in: FsOut) -> @location(0) vec4<f32> {
    return fade_rgba;
}
"#;

pub(crate) fn pack_light_inst(l: &PointLight2d) -> [f32; 24] {
    let (cx, cy, ccos, has_cone) = if let Some(d) = l.cone_dir {
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-5);
        (d[0] / len, d[1] / len, l.cone_cos_half_angle, 1.0)
    } else {
        (1.0, 0.0, 0.0, 0.0)
    };
    let mask_f = (l.light_mask & 0xFFFF) as f32;
    [
        l.position[0],
        l.position[1],
        l.radius,
        l.falloff,
        l.color[0],
        l.color[1],
        l.color[2],
        l.intensity,
        cx,
        cy,
        ccos,
        has_cone,
        if l.shadow_enabled { 1.0 } else { 0.0 },
        l.shadow_filter.as_u32() as f32,
        l.shadow_smooth,
        mask_f,
        l.shadow_color[0],
        l.shadow_color[1],
        l.shadow_color[2],
        l.shadow_color[3],
        l.height,
        match l.blend_mode {
            LightBlendMode::Add => 0.0,
            LightBlendMode::Sub => 1.0,
            LightBlendMode::Mix => 2.0,
        },
        l.pattern_mode as f32,
        0.0,
    ]
}

fn pack_dir_light_inst(dl: &DirectionalLight2D) -> [f32; 16] {
    let len = (dl.direction[0] * dl.direction[0] + dl.direction[1] * dl.direction[1])
        .sqrt()
        .max(1e-5);
    let nx = dl.direction[0] / len;
    let ny = dl.direction[1] / len;
    [
        nx,
        ny,
        dl.shadow_max_distance.max(1.0),
        dl.intensity.max(0.0),
        dl.color[0],
        dl.color[1],
        dl.color[2],
        if dl.shadow_enabled { 1.0 } else { 0.0 },
        dl.shadow_filter.as_u32() as f32,
        dl.shadow_smooth,
        (dl.light_mask & 0xFFFF) as f32,
        if dl.blend_mode == LightBlendMode::Mix { 1.0 } else { 0.0 },
        dl.shadow_color[0],
        dl.shadow_color[1],
        dl.shadow_color[2],
        dl.shadow_color[3],
    ]
}

/// GPU 2D lighting pass with `LightOccluder2D` real-time shadow casting,
/// Add/Sub/Mix blending, parallel `DirectionalLight2D`, lightmap multiply composition, and screen fade.
pub struct Lighting2dPass {
    light_pipeline: wgpu::RenderPipeline,
    sub_light_pipeline: wgpu::RenderPipeline,
    mix_light_pipeline: wgpu::RenderPipeline,
    dir_add_pipeline: wgpu::RenderPipeline,
    dir_mix_pipeline: wgpu::RenderPipeline,
    multiply_pipeline: wgpu::RenderPipeline,
    fade_pipeline: wgpu::RenderPipeline,
    camera_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    dir_cam_buf: wgpu::Buffer,
    dir_buf: wgpu::Buffer,
    seg_buf: wgpu::Buffer,
    shadow_params_buf: wgpu::Buffer,
    fade_buf: wgpu::Buffer,
    light_bg: wgpu::BindGroup,
    dir_bg: wgpu::BindGroup,
    composite_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    lightmap_tex: wgpu::Texture,
    lightmap_view: wgpu::TextureView,
    composite_bg: wgpu::BindGroup,
    width: u32,
    height: u32,
    capacity: usize,
}

impl Lighting2dPass {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let w = width.max(1);
        let h = height.max(1);
        let capacity = DEFAULT_MAX_LIGHTS_2D;

        let light_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp light2d shader"),
            source: wgpu::ShaderSource::Wgsl(LIGHT_SHADER.into()),
        });
        let comp_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp light2d composite"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITE_SHADER.into()),
        });
        let dir_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp light2d dir"),
            source: wgpu::ShaderSource::Wgsl(DIR_LIGHT_SHADER.into()),
        });

        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d instances"),
            size: (capacity * LIGHT_INSTANCE_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let dir_cam_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d dir cam"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let dir_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d dirs"),
            size: (MAX_DIR_LIGHTS_2D * DIR_LIGHT_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let seg_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d occluders"),
            size: (MAX_OCCLUDER_SEGMENTS_2D * SEG_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d shadow params"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fade_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp light2d fade"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let light_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp light2d bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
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
        let light_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp light2d bg"),
            layout: &light_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: instance_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: seg_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: shadow_params_buf.as_entire_binding(),
                },
            ],
        });
        let dir_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp light2d dir bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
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
        let dir_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp light2d dir bg"),
            layout: &dir_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: dir_cam_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: dir_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: seg_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: shadow_params_buf.as_entire_binding(),
                },
            ],
        });

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp light2d composite bgl"),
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp light2d sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let (lightmap_tex, lightmap_view, composite_bg) =
            Self::create_lightmap(device, &composite_bgl, &sampler, &fade_buf, w, h);

        let light_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp light2d pl"),
            bind_group_layouts: &[&light_bgl],
            push_constant_ranges: &[],
        });
        let dir_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp light2d dir pl"),
            bind_group_layouts: &[&dir_bgl],
            push_constant_ranges: &[],
        });
        let comp_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp light2d comp pl"),
            bind_group_layouts: &[&composite_bgl],
            push_constant_ranges: &[],
        });

        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let light_pipeline = Self::build_light_pipeline(
            device,
            &light_pl_layout,
            &light_shader,
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            "agp light2d accum",
        );
        let sub_light_pipeline = Self::build_light_pipeline(
            device,
            &light_pl_layout,
            &light_shader,
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::ReverseSubtract,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            "agp light2d sub",
        );
        let mix_light_pipeline = Self::build_light_pipeline(
            device,
            &light_pl_layout,
            &light_shader,
            wgpu::BlendState::ALPHA_BLENDING,
            "agp light2d mix",
        );
        let dir_add_pipeline = Self::build_dir_pipeline(
            device,
            &dir_pl_layout,
            &dir_shader,
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            "agp light2d dir add",
        );
        let dir_mix_pipeline = Self::build_dir_pipeline(
            device,
            &dir_pl_layout,
            &dir_shader,
            wgpu::BlendState::ALPHA_BLENDING,
            "agp light2d dir mix",
        );

        crate::renderer::record_pipeline_creation();
        let multiply_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp light2d multiply"),
            layout: Some(&comp_pl_layout),
            vertex: wgpu::VertexState {
                module: &comp_shader,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_shader,
                entry_point: Some("fs_multiply_light"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Dst,
                            dst_factor: wgpu::BlendFactor::Zero,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        crate::renderer::record_pipeline_creation();
        let fade_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp light2d fade"),
            layout: Some(&comp_pl_layout),
            vertex: wgpu::VertexState {
                module: &comp_shader,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_shader,
                entry_point: Some("fs_fade_overlay"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "lighting2d",
                message,
            });
        }

        Ok(Self {
            light_pipeline,
            sub_light_pipeline,
            mix_light_pipeline,
            dir_add_pipeline,
            dir_mix_pipeline,
            multiply_pipeline,
            fade_pipeline,
            camera_buf,
            instance_buf,
            dir_cam_buf,
            dir_buf,
            seg_buf,
            shadow_params_buf,
            fade_buf,
            light_bg,
            dir_bg,
            composite_bgl,
            sampler,
            lightmap_tex,
            lightmap_view,
            composite_bg,
            width: w,
            height: h,
            capacity,
        })
    }

    fn build_light_pipeline(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        blend: wgpu::BlendState,
        label: &str,
    ) -> wgpu::RenderPipeline {
        crate::renderer::record_pipeline_creation();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_light"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_light"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }

    fn build_dir_pipeline(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        blend: wgpu::BlendState,
        label: &str,
    ) -> wgpu::RenderPipeline {
        crate::renderer::record_pipeline_creation();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_dir"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_dir"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }

    fn create_lightmap(
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        fade_buf: &wgpu::Buffer,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp light2d map"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp light2d composite bg"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: fade_buf.as_entire_binding(),
                },
            ],
        });
        (tex, view, bg)
    }

    pub fn ensure_size(&mut self, gpu: &GpuDevice, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return;
        }
        let (tex, view, bg) = Self::create_lightmap(
            gpu.device(),
            &self.composite_bgl,
            &self.sampler,
            &self.fade_buf,
            w,
            h,
        );
        self.lightmap_tex = tex;
        self.lightmap_view = view;
        self.composite_bg = bg;
        self.width = w;
        self.height = h;
    }

    /// Accumulates `modulate` + `lights` into the internal lightmap and
    /// multiply-composites it onto `target_view`, followed by optional `fade`.
    pub fn apply(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        modulate: &CanvasModulate,
        lights: &[PointLight2d],
        fade: Option<([f32; 3], f32)>,
    ) -> Result<(), RendererError> {
        self.apply_with_occluders(gpu, target_view, cam_rect, modulate, lights, &[], fade)
    }

    /// Accumulates `modulate` + `lights` with real-time [`LightOccluder2D`]
    /// hard/PCF soft shadow casting and Add/Sub/Mix light blending.
    pub fn apply_with_occluders(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4], // [left, top, width, height]
        modulate: &CanvasModulate,
        lights: &[PointLight2d],
        occluders: &[LightOccluder2D],
        fade: Option<([f32; 3], f32)>,
    ) -> Result<(), RendererError> {
        self.apply_full(gpu, target_view, cam_rect, modulate, lights, &[], occluders, fade)
    }

    /// Accumulates `modulate` + radial/spot `point_lights` (Add/Sub/Mix) + parallel
    /// `dir_lights` (`DirectionalLight2D`) with real-time `LightOccluder2D` shadows.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_full(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        modulate: &CanvasModulate,
        point_lights: &[PointLight2d],
        dir_lights: &[DirectionalLight2D],
        occluders: &[LightOccluder2D],
        fade: Option<([f32; 3], f32)>,
    ) -> Result<(), RendererError> {
        let queue = gpu.queue();
        let device = gpu.device();

        if modulate.enabled || !point_lights.is_empty() || !dir_lights.is_empty() {
            let [left, top, cw, ch] = cam_rect;
            let right = left + cw;
            let bottom = top + ch;
            let arr: [f32; 16] = [
                2.0 / cw,
                0.0,
                0.0,
                0.0,
                0.0,
                -2.0 / ch,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                -(right + left) / cw,
                (bottom + top) / ch,
                0.0,
                1.0,
            ];
            let mut cam_bytes = Vec::with_capacity(64);
            for f in arr {
                cam_bytes.extend_from_slice(&f.to_ne_bytes());
            }
            queue.write_buffer(&self.camera_buf, 0, &cam_bytes);

            let mut dcam_bytes = Vec::with_capacity(16);
            for f in [left, top, cw.max(1e-4), ch.max(1e-4)] {
                dcam_bytes.extend_from_slice(&f.to_ne_bytes());
            }
            queue.write_buffer(&self.dir_cam_buf, 0, &dcam_bytes);

            let mut add_lights = Vec::new();
            let mut sub_lights = Vec::new();
            let mut mix_lights = Vec::new();
            for l in point_lights.iter().take(self.capacity) {
                match l.blend_mode {
                    LightBlendMode::Add => add_lights.push(l),
                    LightBlendMode::Sub => sub_lights.push(l),
                    LightBlendMode::Mix => mix_lights.push(l),
                }
            }
            let add_count = add_lights.len();
            let sub_end = add_count + sub_lights.len();
            let mix_end = sub_end + mix_lights.len();
            let mut lbytes = Vec::with_capacity(mix_end * LIGHT_INSTANCE_STRIDE);
            for l in add_lights
                .into_iter()
                .chain(sub_lights)
                .chain(mix_lights)
            {
                for f in pack_light_inst(l) {
                    lbytes.extend_from_slice(&f.to_ne_bytes());
                }
            }
            if !lbytes.is_empty() {
                queue.write_buffer(&self.instance_buf, 0, &lbytes);
            }

            let mut dir_add = Vec::new();
            let mut dir_mix = Vec::new();
            for dl in dir_lights.iter().take(MAX_DIR_LIGHTS_2D) {
                if dl.blend_mode == LightBlendMode::Mix {
                    dir_mix.push(dl);
                } else {
                    dir_add.push(dl);
                }
            }
            let dir_add_count = dir_add.len();
            let dir_total = dir_add_count + dir_mix.len();
            let mut dl_bytes = Vec::with_capacity(dir_total * DIR_LIGHT_STRIDE);
            for dl in dir_add.into_iter().chain(dir_mix) {
                for f in pack_dir_light_inst(dl) {
                    dl_bytes.extend_from_slice(&f.to_ne_bytes());
                }
            }
            if !dl_bytes.is_empty() {
                queue.write_buffer(&self.dir_buf, 0, &dl_bytes);
            }

            let mut segs = Vec::new();
            for occ in occluders {
                for seg in occ.to_segments() {
                    if segs.len() >= MAX_OCCLUDER_SEGMENTS_2D {
                        break;
                    }
                    segs.push(seg);
                }
            }
            let seg_count = segs.len() as u32;
            if !segs.is_empty() {
                let mut sbytes = Vec::with_capacity(segs.len() * SEG_STRIDE);
                for s in &segs {
                    for f in [s.a[0], s.a[1], s.b[0], s.b[1]] {
                        sbytes.extend_from_slice(&f.to_ne_bytes());
                    }
                    for u in [s.light_mask, s.cull_mode.as_u32(), 0u32, 0u32] {
                        sbytes.extend_from_slice(&u.to_ne_bytes());
                    }
                }
                queue.write_buffer(&self.seg_buf, 0, &sbytes);
            }
            let mut pbytes = Vec::with_capacity(16);
            for u in [seg_count, 0u32, 0u32, 0u32] {
                pbytes.extend_from_slice(&u.to_ne_bytes());
            }
            queue.write_buffer(&self.shadow_params_buf, 0, &pbytes);

            let amb = if modulate.enabled {
                modulate.ambient
            } else {
                [1.0, 1.0, 1.0]
            };
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp light2d encode"),
            });
            {
                let mut lpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp light2d lightmap pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.lightmap_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: f64::from(amb[0].clamp(0.0, 1.0)),
                                g: f64::from(amb[1].clamp(0.0, 1.0)),
                                b: f64::from(amb[2].clamp(0.0, 1.0)),
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if add_count > 0 {
                    lpass.set_pipeline(&self.light_pipeline);
                    lpass.set_bind_group(0, &self.light_bg, &[]);
                    lpass.draw(0..4, 0..add_count as u32);
                }
                if sub_end > add_count {
                    lpass.set_pipeline(&self.sub_light_pipeline);
                    lpass.set_bind_group(0, &self.light_bg, &[]);
                    lpass.draw(0..4, add_count as u32..sub_end as u32);
                }
                if mix_end > sub_end {
                    lpass.set_pipeline(&self.mix_light_pipeline);
                    lpass.set_bind_group(0, &self.light_bg, &[]);
                    lpass.draw(0..4, sub_end as u32..mix_end as u32);
                }
                if dir_add_count > 0 {
                    lpass.set_pipeline(&self.dir_add_pipeline);
                    lpass.set_bind_group(0, &self.dir_bg, &[]);
                    lpass.draw(0..3, 0..dir_add_count as u32);
                }
                if dir_total > dir_add_count {
                    lpass.set_pipeline(&self.dir_mix_pipeline);
                    lpass.set_bind_group(0, &self.dir_bg, &[]);
                    lpass.draw(0..3, dir_add_count as u32..dir_total as u32);
                }
            }
            {
                let mut cpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp light2d multiply pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                cpass.set_pipeline(&self.multiply_pipeline);
                cpass.set_bind_group(0, &self.composite_bg, &[]);
                cpass.draw(0..3, 0..1);
            }
            queue.submit([encoder.finish()]);
        }

        if let Some((rgb, alpha)) = fade {
            if alpha > 0.001 {
                let mut fbytes = Vec::with_capacity(16);
                for f in [rgb[0], rgb[1], rgb[2], alpha.clamp(0.0, 1.0)] {
                    fbytes.extend_from_slice(&f.to_ne_bytes());
                }
                queue.write_buffer(&self.fade_buf, 0, &fbytes);
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("agp light2d fade encode"),
                });
                {
                    let mut fpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("agp light2d fade pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    fpass.set_pipeline(&self.fade_pipeline);
                    fpass.set_bind_group(0, &self.composite_bg, &[]);
                    fpass.draw(0..3, 0..1);
                }
                queue.submit([encoder.finish()]);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{capture::capture_png, target::OffscreenTarget};

    #[test]
    fn hard_shadow_occludes_behind_wall_and_illuminates_front() {
        let light = PointLight2d::radial_shadowed(
            [2.0, 4.0],
            8.0,
            [1.0, 0.9, 0.7],
            1.2,
            ShadowFilter2D::None,
            0.0,
        );
        let wall = LightOccluder2D::rect("wall", [4.0, 3.0], [5.0, 5.0]);
        let vis_front = shadow_visibility_at(&light, [3.0, 4.0], std::slice::from_ref(&wall));
        let vis_behind = shadow_visibility_at(&light, [6.5, 4.0], std::slice::from_ref(&wall));
        assert!((vis_front - 1.0).abs() < 1e-5);
        assert!(vis_behind.abs() < 1e-5);
    }

    #[test]
    fn pcf5_and_pcf13_produce_smooth_penumbra_gradient_at_edge() {
        let wall = LightOccluder2D::rect("pillar", [4.0, 3.0], [5.0, 4.0]);
        let mut l5 = PointLight2d::radial_shadowed(
            [2.0, 3.5],
            8.0,
            [1.0, 1.0, 1.0],
            1.0,
            ShadowFilter2D::Pcf5,
            0.25,
        );
        // Point on the geometric upper shadow boundary edge (y=4.50 at x=6.0)
        let vis5 = shadow_visibility_at(&l5, [6.0, 4.50], std::slice::from_ref(&wall));
        assert!(vis5 > 0.0 && vis5 < 1.0, "expected PCF5 penumbra, got {vis5}");

        l5.shadow_filter = ShadowFilter2D::Pcf13;
        let vis13 = shadow_visibility_at(&l5, [6.0, 4.50], &[wall]);
        assert!(vis13 > 0.0 && vis13 < 1.0, "expected PCF13 penumbra, got {vis13}");
    }

    #[test]
    fn light_mask_and_cull_mode_filter_occlusion_cleanly() {
        let mut wall = LightOccluder2D::rect("wall", [4.0, 3.0], [5.0, 5.0]);
        wall.light_mask = 0b0010;
        let light = PointLight2d::radial_shadowed(
            [2.0, 4.0],
            8.0,
            [1.0, 1.0, 1.0],
            1.0,
            ShadowFilter2D::None,
            0.0,
        );
        // light has mask 0b0001 -> wall (0b0010) does not shadow it
        assert!((shadow_visibility_at(&light, [6.5, 4.0], std::slice::from_ref(&wall)) - 1.0).abs() < 1e-5);

        wall.light_mask = 0b0001;
        wall.cull_mode = OccluderCullMode::CounterClockwise;
        assert!(shadow_visibility_at(&light, [6.5, 4.0], &[wall]) < 0.5);
    }

    #[test]
    fn subtractive_light_and_colored_shadow_work_on_cpu_oracle() {
        let mut dark = PointLight2d::radial([5.0, 5.0], 4.0, [0.4, 0.4, 0.4], 1.0);
        dark.blend_mode = LightBlendMode::Sub;
        let res = evaluate_light_with_shadows([0.8, 0.8, 0.8], &[dark], &[], [5.0, 5.0]);
        assert!(res[0] < 0.45);

        let mut colored = PointLight2d::radial_shadowed(
            [2.0, 4.0],
            8.0,
            [1.0, 1.0, 1.0],
            1.0,
            ShadowFilter2D::None,
            0.0,
        );
        colored.shadow_color = [0.2, 0.1, 0.6, 0.5];
        let wall = LightOccluder2D::rect("w", [4.0, 3.0], [5.0, 5.0]);
        let behind = evaluate_light_with_shadows([0.1, 0.1, 0.1], &[colored], &[wall], [6.5, 4.0]);
        assert!(behind[2] > behind[0] + 0.1);
    }

    #[test]
    fn day_night_curve_samples_midnight_dawn_noon_dusk() {
        let curve = DayNightCurve2D::stardew_default();
        let midnight = curve.sample(0.0);
        let dawn = curve.sample(0.25);
        let noon = curve.sample(0.5);
        let dusk = curve.sample(0.78);
        assert!(midnight.ambient[2] > midnight.ambient[0]);
        assert!(dawn.sun_dir[0] > 0.5);
        assert!(noon.ambient[0] > 0.95 && noon.sun_intensity > 0.7);
        assert!(dusk.sun_color[0] > dusk.sun_color[2]);
    }

    #[test]
    fn gpu_lighting2d_pass_casts_visible_shadow_behind_occluder() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 128, 128).expect("OffscreenTarget");
        let pass = Lighting2dPass::new(&gpu, OffscreenTarget::FORMAT, 128, 128).unwrap();

        // Clear target to bright white before applying multiply lightmap
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        gpu.queue().submit([enc.finish()]);

        let modulate = CanvasModulate {
            enabled: true,
            ambient: [0.1, 0.1, 0.15],
        };
        let light = PointLight2d::radial_shadowed(
            [2.0, 4.0],
            7.0,
            [1.0, 0.95, 0.85],
            1.2,
            ShadowFilter2D::Pcf5,
            0.12,
        );
        let wall = LightOccluder2D::rect("wall", [4.0, 3.0], [5.0, 5.0]);
        pass.apply_with_occluders(
            &gpu,
            target.view(),
            [0.0, 0.0, 8.0, 8.0],
            &modulate,
            &[light],
            &[wall],
            None,
        )
        .unwrap();

        let (png_bytes, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png_bytes).unwrap().to_rgba8();
        // Front pixel ~(2.8, 4.0) => x=45, y=64; Behind wall ~(6.5, 4.0) => x=104, y=64
        let front = im.get_pixel(45, 64);
        let shadow = im.get_pixel(104, 64);
        assert!(
            front[0] > shadow[0] + 60,
            "expected illuminated front ({front:?}) much brighter than occluded shadow ({shadow:?})"
        );
    }

    #[test]
    fn directional_light2d_casts_parallel_shadow_behind_occluder() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 128, 128).expect("OffscreenTarget");
        let pass = Lighting2dPass::new(&gpu, OffscreenTarget::FORMAT, 128, 128).unwrap();

        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        gpu.queue().submit([enc.finish()]);

        let modulate = CanvasModulate {
            enabled: true,
            ambient: [0.15, 0.15, 0.22],
        };
        let sun = DirectionalLight2D {
            direction: [1.0, 0.0],
            color: [1.0, 0.85, 0.65],
            intensity: 0.9,
            shadow_enabled: true,
            shadow_max_distance: 8.0,
            shadow_filter: ShadowFilter2D::Pcf5,
            shadow_smooth: 0.05,
            shadow_color: [0.05, 0.05, 0.1, 0.8],
            light_mask: 1,
            blend_mode: LightBlendMode::Add,
        };
        let wall = LightOccluder2D::rect("pillar", [3.5, 2.5], [4.5, 5.5]);
        pass.apply_full(&gpu, target.view(), [0.0, 0.0, 8.0, 8.0], &modulate, &[], &[sun], &[wall], None)
            .unwrap();

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let lit_px = im.get_pixel(24, 64); // left of wall (sunlit)
        let shadow_px = im.get_pixel(96, 64); // right of wall (parallel shadow)
        assert!(lit_px[0] > shadow_px[0] + 50, "expected sunlit {lit_px:?} > shadow {shadow_px:?}");
    }

    #[test]
    fn light_blend_mode_mix_and_pattern_spotlight_render_cleanly() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).expect("OffscreenTarget");
        let pass = Lighting2dPass::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        gpu.queue().submit([enc.finish()]);

        let modulate = CanvasModulate {
            enabled: true,
            ambient: [0.25, 0.25, 0.30],
        };
        let mut spot = PointLight2d::radial([4.0, 4.0], 3.5, [0.3, 0.85, 1.0], 1.1);
        spot.blend_mode = LightBlendMode::Mix;
        spot.pattern_mode = 1;
        pass.apply_full(&gpu, target.view(), [0.0, 0.0, 8.0, 8.0], &modulate, &[spot], &[], &[], None)
            .unwrap();
        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let center = im.get_pixel(32, 32);
        assert!(center[2] > 140, "expected cyan Mix pattern light center, got {center:?}");
    }
}
