//! Offscreen 2D `SubViewport2d` and multi-pass `PostFx2dPass` (`W2D-7`):
//! brightness extract -> separable 9-tap Gaussian Bloom -> mirrored wave WaterReflection
//! -> Vignette & Color Grading composite.

use serde::{Deserialize, Serialize};

use crate::renderer::{error::RendererError, target::OffscreenTarget, GpuDevice};

/// Standalone sampled offscreen render target suitable for minimaps, portals,
/// and multi-pass 2D post-processing chains.
pub struct SubViewport2d {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    pub resize_count: u64,
}

impl SubViewport2d {
    pub fn new(
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, RendererError> {
        let w = width.max(1);
        let h = height.max(1);
        let limit = gpu.device().limits().max_texture_dimension_2d;
        if w > limit || h > limit {
            return Err(RendererError::TextureTooLarge {
                width: w,
                height: h,
                limit,
            });
        }
        let texture = gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("agp subviewport2d"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self {
            width: w,
            height: h,
            format,
            texture,
            view,
            resize_count: 0,
        })
    }

    pub fn ensure_size(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<bool, RendererError> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return Ok(false);
        }
        let next = Self::new(gpu, self.format, w, h)?;
        let prev_resizes = self.resize_count;
        *self = next;
        self.resize_count = prev_resizes + 1;
        Ok(true)
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
}

/// Selectable atmospheric / cinematic color grading preset (`D-2D-28`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorGradePreset {
    #[default]
    None,
    WarmGolden,
    MistyJade,
    TwilightCinema,
    VintagePixel,
}

impl ColorGradePreset {
    pub fn as_u32(self) -> u32 {
        match self {
            Self::None => 0,
            Self::WarmGolden => 1,
            Self::MistyJade => 2,
            Self::TwilightCinema => 3,
            Self::VintagePixel => 4,
        }
    }

    pub fn from_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" | "default" => Some(Self::None),
            "warm" | "warm_golden" | "golden" => Some(Self::WarmGolden),
            "misty" | "misty_jade" | "jade" => Some(Self::MistyJade),
            "twilight" | "twilight_cinema" | "cinema" => Some(Self::TwilightCinema),
            "vintage" | "vintage_pixel" | "retro" => Some(Self::VintagePixel),
            _ => None,
        }
    }
}

/// Interactive expanding ring impulse on top of water regions (`x, y, age_sec, max_radius`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaterRippleImpulse {
    pub pos: [f32; 2],
    pub age_sec: f32,
    pub max_radius: f32,
}

/// World-space rectangle representing a reflective 2D water surface (pond/creek/river).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterReflectionRegion {
    pub min: [f32; 2],
    pub max: [f32; 2],
    #[serde(default = "default_water_tint")]
    pub tint: [f32; 4],
    #[serde(default = "default_wave_amp")]
    pub wave_amp: f32,
    #[serde(default = "default_wave_freq")]
    pub wave_freq: f32,
    #[serde(default = "default_wave_speed")]
    pub wave_speed: f32,
    #[serde(default = "default_reflect_alpha")]
    pub reflect_alpha: f32,
    #[serde(default)]
    pub foam_width: f32,
    #[serde(default)]
    pub caustic_strength: f32,
    #[serde(default)]
    pub deep_tint: Option<[f32; 3]>,
}

fn default_water_tint() -> [f32; 4] {
    [0.52, 0.78, 0.96, 0.32]
}

fn default_wave_amp() -> f32 {
    0.008
}

fn default_wave_freq() -> f32 {
    42.0
}

fn default_wave_speed() -> f32 {
    3.2
}

fn default_reflect_alpha() -> f32 {
    0.58
}

/// Serializable 2D PostFX configuration (Bloom, Vignette, Color Grading & WaterReflection).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostFx2dConfig {
    pub enabled: bool,
    pub bloom_enabled: bool,
    pub bloom_threshold: f32,
    pub bloom_intensity: f32,
    pub vignette_strength: f32,
    pub vignette_radius: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub temperature: f32,
    pub water_regions: Vec<WaterReflectionRegion>,
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    pub fog_height_falloff: f32,
    /// Amount of broken sunlight, anchored in world space. Zero skips sampling.
    pub canopy_light: f32,
    pub lut_preset: ColorGradePreset,
}

impl Default for PostFx2dConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bloom_enabled: true,
            bloom_threshold: 0.72,
            bloom_intensity: 0.65,
            vignette_strength: 0.25,
            vignette_radius: 0.78,
            saturation: 1.0,
            contrast: 1.0,
            temperature: 0.0,
            water_regions: Vec::new(),
            fog_color: [0.68, 0.80, 0.90],
            fog_density: 0.0,
            fog_height_falloff: 1.4,
            canopy_light: 0.0,
            lut_preset: ColorGradePreset::None,
        }
    }
}

const MAX_WATER_REGIONS: usize = 16;

const POSTFX_SHADER: &str = r#"
struct PostUniforms {
    cam_rect: vec4<f32>,      // left, top, width, height
    bloom_cfg: vec4<f32>,     // enabled(>0.5), threshold, intensity, time_sec
    grade_cfg: vec4<f32>,     // vig_strength, vig_radius, saturation, contrast
    extra_cfg: vec4<f32>,     // temperature, dir_x, dir_y, region_count_f32
    inv_size: vec4<f32>,      // 1/src_w, 1/src_h, 0, 0
    fog_cfg: vec4<f32>,       // fog_r, fog_g, fog_b, fog_density
    lut_cfg: vec4<f32>,       // fog_falloff, lut_id, ripple_count, canopy_light
    ripples: array<vec4<f32>, 8>, // world_x, world_y, age_sec, max_radius
};

struct WaterRegionGpu {
    bounds: vec4<f32>,        // min_x, min_y, max_x, max_y
    tint: vec4<f32>,          // r, g, b, tint_a
    waves: vec4<f32>,         // amp, freq, speed, reflect_alpha
    fx_extra: vec4<f32>,      // foam_width, caustic_strength, 0, 0
    deep_tint: vec4<f32>,     // deep_r, deep_g, deep_b, has_deep (>0.5)
};

@group(0) @binding(0)
var<uniform> post_u: PostUniforms;

@group(0) @binding(1)
var<storage, read> water_buf: array<WaterRegionGpu>;

@group(1) @binding(0)
var tex_main: texture_2d<f32>;

@group(1) @binding(1)
var tex_aux: texture_2d<f32>;

@group(1) @binding(2)
var post_sampler: sampler;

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
fn fs_bright(in: FsOut) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(tex_main, post_sampler, in.uv, 0.0).rgb;
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let thr = clamp(post_u.bloom_cfg.y, 0.05, 1.5);
    let soft = clamp((luma - thr) / max(1.0 - thr, 0.15), 0.0, 2.0);
    return vec4<f32>(c * soft, 1.0);
}

@fragment
fn fs_blur(in: FsOut) -> @location(0) vec4<f32> {
    let step_uv = post_u.extra_cfg.yz * post_u.inv_size.xy;
    let w0 = 0.22702703;
    let w1 = 0.19459459;
    let w2 = 0.12162162;
    let w3 = 0.05405405;
    let w4 = 0.01621622;
    var acc = textureSampleLevel(tex_main, post_sampler, in.uv, 0.0).rgb * w0;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv + step_uv * 1.0, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w1;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv - step_uv * 1.0, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w1;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv + step_uv * 2.0, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w2;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv - step_uv * 2.0, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w2;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv + step_uv * 3.2, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w3;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv - step_uv * 3.2, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w3;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv + step_uv * 4.5, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w4;
    acc += textureSampleLevel(tex_main, post_sampler, clamp(in.uv - step_uv * 4.5, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * w4;
    return vec4<f32>(acc, 1.0);
}

fn leaf_seed(cell: vec2<f32>) -> f32 {
    var q = fract(cell.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += vec3<f32>(dot(q, q.yzx + vec3<f32>(33.33)));
    return fract((q.x + q.y) * q.z);
}

fn leaf_noise(p: vec2<f32>) -> f32 {
    let ij = floor(p);
    let v = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(p));
    let a = mix(leaf_seed(ij), leaf_seed(ij + vec2<f32>(1.,0.)), v.x);
    let b = mix(leaf_seed(ij + vec2<f32>(0.,1.)), leaf_seed(ij + vec2<f32>(1.,1.)), v.x);
    return mix(a, b, v.y);
}

@fragment
fn fs_composite(in: FsOut) -> @location(0) vec4<f32> {
    var col = textureSampleLevel(tex_main, post_sampler, in.uv, 0.0).rgb;
    let world_xy = post_u.cam_rect.xy + in.uv * post_u.cam_rect.zw;
    let time_s = post_u.bloom_cfg.w;
    let rcount = u32(max(post_u.extra_cfg.w, 0.0) + 0.5);

    for (var i: u32 = 0u; i < rcount; i = i + 1u) {
        let wr = water_buf[i];
        if world_xy.x >= wr.bounds.x && world_xy.x <= wr.bounds.z && world_xy.y >= wr.bounds.y && world_xy.y <= wr.bounds.w {
            let depth_world = max(world_xy.y - wr.bounds.y, 0.02);
            let mirror_world_y = wr.bounds.y - depth_world * 0.92;
            let mirror_v = (mirror_world_y - post_u.cam_rect.y) / max(post_u.cam_rect.w, 1e-4);
            let wave = sin(world_xy.y * wr.waves.y + time_s * wr.waves.z) * wr.waves.x;
            if mirror_v >= 0.0 && mirror_v <= 1.0 {
                let sample_uv = vec2<f32>(clamp(in.uv.x + wave, 0.0, 1.0), mirror_v);
                let refl = textureSampleLevel(tex_main, post_sampler, sample_uv, 0.0).rgb;
                let norm_depth = clamp((world_xy.y - wr.bounds.y) / max(wr.bounds.w - wr.bounds.y, 0.05), 0.0, 1.0);
                let r_alpha = wr.waves.w * (1.0 - 0.55 * norm_depth);
                col = mix(col, refl, clamp(r_alpha, 0.0, 0.85));
            }
            let norm_depth = clamp((world_xy.y - wr.bounds.y) / max(wr.bounds.w - wr.bounds.y, 0.05), 0.0, 1.0);
            var water_rgb = wr.tint.rgb;
            if wr.deep_tint.w > 0.5 {
                water_rgb = mix(wr.tint.rgb, wr.deep_tint.rgb, norm_depth);
            }
            col = mix(col, water_rgb, clamp(wr.tint.a, 0.0, 0.72));

            if wr.fx_extra.y > 0.005 {
                let c1 = sin(world_xy.x * 5.2 + time_s * 1.9 + sin(world_xy.y * 3.1));
                let c2 = cos(world_xy.y * 5.8 - time_s * 1.5 + cos(world_xy.x * 2.7));
                let caust = pow(clamp(0.5 + 0.5 * (c1 * c2), 0.0, 1.0), 3.0) * wr.fx_extra.y;
                col = col + vec3<f32>(caust * 0.55, caust * 0.85, caust * 1.0);
            }

            if wr.fx_extra.x > 0.005 {
                let dx_edge = min(world_xy.x - wr.bounds.x, wr.bounds.z - world_xy.x);
                let dy_edge = min(world_xy.y - wr.bounds.y, wr.bounds.w - world_xy.y);
                let edge_d = min(dx_edge, dy_edge) + 0.05 * sin(world_xy.x * 7.0 + time_s * 2.4);
                let foam = 1.0 - smoothstep(0.0, wr.fx_extra.x, max(edge_d, 0.0));
                col = mix(col, vec3<f32>(0.92, 0.98, 1.0), clamp(foam * 0.78, 0.0, 0.85));
            }

            let rip_cnt = u32(max(post_u.lut_cfg.z, 0.0) + 0.5);
            for (var ri: u32 = 0u; ri < rip_cnt; ri = ri + 1u) {
                let rp = post_u.ripples[ri];
                let d_rp = length(world_xy - rp.xy);
                let ring_r = rp.z * 2.2;
                let max_r = max(rp.w, 0.5);
                if rp.z >= 0.0 && ring_r <= max_r {
                    let ring = exp(-pow((d_rp - ring_r) * 7.5, 2.0));
                    let fade = clamp(1.0 - ring_r / max_r, 0.0, 1.0);
                    col = col + vec3<f32>(0.65, 0.90, 1.0) * ring * fade * 0.42;
                }
            }
            break;
        }
    }

    if post_u.bloom_cfg.x > 0.5 {
        let bloom = textureSampleLevel(tex_aux, post_sampler, in.uv, 0.0).rgb;
        col = col + bloom * max(post_u.bloom_cfg.z, 0.0);
    }

    if post_u.lut_cfg.w > 0.0 {
        // Quantize at the ground atlas pitch. Broad pools of cool shade and
        // small, warmer sun flecks move with the breeze, never with the camera.
        let p = floor(world_xy * 32.0) / 32.0;
        let drift = vec2<f32>(0.075, 0.037) * sin(0.63 * time_s + p.y * 0.71);
        let canopy = leaf_noise(p * 0.36 + vec2<f32>(9.5, 27.0) + drift * 0.22);
        let branch = leaf_noise((p + drift) * vec2<f32>(1.8, 2.5));
        let gaps = leaf_noise((p + drift * 0.4) * vec2<f32>(6.2, 9.0));
        let shade = smoothstep(0.49, 0.79, canopy * 0.65 + branch * 0.35);
        let sparkle = smoothstep(0.68, 0.81, branch * 0.35 + gaps * 0.65) * smoothstep(0.23,0.56,canopy);
        let filtered = col * (vec3<f32>(1.0) - shade * vec3<f32>(0.55,0.38,0.12)
            + sparkle * vec3<f32>(0.66,0.42,0.15));
        col = mix(col, filtered, post_u.lut_cfg.w);
    }

    // Atmospheric upper-horizon height fog
    if post_u.fog_cfg.w > 0.002 {
        let fog_f = clamp(post_u.fog_cfg.w * exp(-in.uv.y * max(post_u.lut_cfg.x, 0.25)), 0.0, 0.72);
        col = mix(col, post_u.fog_cfg.rgb, fog_f);
    }

    // LUT preset grading before temperature/saturation/contrast
    let lut_id = u32(max(post_u.lut_cfg.y, 0.0) + 0.5);
    if lut_id == 1u {
        col = vec3<f32>(col.r * 1.08 + 0.02, col.g * 1.02 + 0.01, col.b * 0.88);
    } else if lut_id == 2u {
        col = vec3<f32>(col.r * 0.88, col.g * 1.06 + 0.015, col.b * 1.02 + 0.02);
    } else if lut_id == 3u {
        col = vec3<f32>(col.r * 0.94 + 0.02, col.g * 0.90, col.b * 1.12 + 0.03);
    } else if lut_id == 4u {
        col = mix(col, floor(col * 24.0) / 24.0, 0.35) * vec3<f32>(1.04, 1.00, 0.92);
    }

    // Color grading: temperature, saturation, contrast
    let temp = post_u.extra_cfg.x;
    col = col + vec3<f32>(temp * 0.08, temp * 0.02, -temp * 0.08);
    let lum = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = mix(vec3<f32>(lum), col, max(post_u.grade_cfg.z, 0.0));
    col = (col - vec3<f32>(0.5)) * max(post_u.grade_cfg.w, 0.1) + vec3<f32>(0.5);

    // Vignette
    let vig_str = clamp(post_u.grade_cfg.x, 0.0, 1.0);
    let vig_rad = clamp(post_u.grade_cfg.y, 0.1, 1.4);
    let centered = (in.uv - vec2<f32>(0.5)) * 1.41421356;
    let vig = smoothstep(vig_rad, vig_rad - 0.55, length(centered));
    col = col * mix(1.0, vig, vig_str);

    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

/// Complete 2D post-processing pass owning an offscreen [`SubViewport2d`] scene buffer
/// plus half-res separable Gaussian bloom buffers.
pub struct PostFx2dPass {
    scene_vp: SubViewport2d,
    bloom_a: SubViewport2d,
    bloom_b: SubViewport2d,
    bright_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    water_buf: wgpu::Buffer,
    global_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl PostFx2dPass {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, RendererError> {
        let w = width.max(1);
        let h = height.max(1);
        let scene_vp = SubViewport2d::new(gpu, target_format, w, h)?;
        let bw = (w / 2).max(1);
        let bh = (h / 2).max(1);
        let bloom_a = SubViewport2d::new(gpu, OffscreenTarget::FORMAT, bw, bh)?;
        let bloom_b = SubViewport2d::new(gpu, OffscreenTarget::FORMAT, bw, bh)?;

        let device = gpu.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp postfx2d shader"),
            source: wgpu::ShaderSource::Wgsl(POSTFX_SHADER.into()),
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp postfx2d uniforms"),
            size: 240,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let water_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp postfx2d water"),
            size: (MAX_WATER_REGIONS * 80) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let global_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp postfx2d global bgl"),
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
            ],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp postfx2d tex bgl"),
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
            ],
        });

        let global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp postfx2d global bg"),
            layout: &global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: water_buf.as_entire_binding(),
                },
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp postfx2d sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp postfx2d layout"),
            bind_group_layouts: &[&global_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });

        let mk = |label: &'static str, fs_entry: &'static str, fmt: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs_entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: fmt,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let bright_pipeline = mk("agp postfx bright", "fs_bright", OffscreenTarget::FORMAT);
        let blur_pipeline = mk("agp postfx blur", "fs_blur", OffscreenTarget::FORMAT);
        let composite_pipeline = mk("agp postfx composite", "fs_composite", target_format);

        Ok(Self {
            scene_vp,
            bloom_a,
            bloom_b,
            bright_pipeline,
            blur_pipeline,
            composite_pipeline,
            uniform_buf,
            water_buf,
            global_bg,
            tex_bgl,
            sampler,
        })
    }

    pub fn ensure_size(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<(), RendererError> {
        let w = width.max(1);
        let h = height.max(1);
        self.scene_vp.ensure_size(gpu, w, h)?;
        let bw = (w / 2).max(1);
        let bh = (h / 2).max(1);
        self.bloom_a.ensure_size(gpu, bw, bh)?;
        self.bloom_b.ensure_size(gpu, bw, bh)?;
        Ok(())
    }

    pub fn scene_view(&self) -> &wgpu::TextureView {
        self.scene_vp.view()
    }

    pub fn scene_texture(&self) -> &wgpu::Texture {
        self.scene_vp.texture()
    }

    pub fn scene_size(&self) -> [u32; 2] {
        [self.scene_vp.width, self.scene_vp.height]
    }

    #[allow(clippy::too_many_arguments)]
    fn write_uniforms(
        &self,
        gpu: &GpuDevice,
        cam_rect: [f32; 4],
        time_sec: f32,
        cfg: &PostFx2dConfig,
        dir: [f32; 2],
        inv_size: [f32; 2],
        region_count: usize,
        ripples: &[[f32; 4]],
    ) {
        let rip_cnt = ripples.len().min(8);
        let mut floats = Vec::with_capacity(60);
        floats.extend_from_slice(&[
            cam_rect[0],
            cam_rect[1],
            cam_rect[2].max(1e-4),
            cam_rect[3].max(1e-4),
            if cfg.bloom_enabled { 1.0 } else { 0.0 },
            cfg.bloom_threshold,
            cfg.bloom_intensity,
            time_sec,
            cfg.vignette_strength,
            cfg.vignette_radius,
            cfg.saturation,
            cfg.contrast,
            cfg.temperature,
            dir[0],
            dir[1],
            region_count as f32,
            inv_size[0],
            inv_size[1],
            0.0,
            0.0,
            cfg.fog_color[0],
            cfg.fog_color[1],
            cfg.fog_color[2],
            cfg.fog_density,
            cfg.fog_height_falloff,
            cfg.lut_preset.as_u32() as f32,
            rip_cnt as f32,
            cfg.canopy_light.clamp(0.0, 1.0),
        ]);
        for i in 0..8 {
            let rp = ripples.get(i).copied().unwrap_or([0.0, 0.0, -1.0, 1.0]);
            floats.extend_from_slice(&rp);
        }
        let mut bytes = Vec::with_capacity(240);
        for f in floats {
            bytes.extend_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.uniform_buf, 0, &bytes);
    }

    fn run_fullscreen(
        &self,
        gpu: &GpuDevice,
        pipeline: &wgpu::RenderPipeline,
        tex0: &wgpu::TextureView,
        tex1: &wgpu::TextureView,
        out_view: &wgpu::TextureView,
    ) {
        let tex_bg = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp postfx2d tex bg"),
            layout: &self.tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(tex0),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(tex1),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp postfx2d pass"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp postfx2d draw"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: out_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.global_bg, &[]);
            pass.set_bind_group(1, &tex_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit([enc.finish()]);
    }

    pub fn composite_to(
        &self,
        gpu: &GpuDevice,
        final_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        cfg: &PostFx2dConfig,
    ) -> Result<(), RendererError> {
        self.composite_with_ripples(gpu, final_view, cam_rect, time_sec, cfg, &[])
    }

    pub fn composite_with_ripples(
        &self,
        gpu: &GpuDevice,
        final_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        cfg: &PostFx2dConfig,
        ripples: &[[f32; 4]],
    ) -> Result<(), RendererError> {
        let rcount = cfg.water_regions.len().min(MAX_WATER_REGIONS);
        let mut wbytes = Vec::with_capacity(rcount.max(1) * 80);
        if rcount == 0 {
            wbytes.extend_from_slice(&[0u8; 80]);
        } else {
            for r in cfg.water_regions.iter().take(rcount) {
                let dtint = r.deep_tint.unwrap_or([0.0, 0.0, 0.0]);
                for f in [
                    r.min[0].min(r.max[0]),
                    r.min[1].min(r.max[1]),
                    r.min[0].max(r.max[0]),
                    r.min[1].max(r.max[1]),
                    r.tint[0],
                    r.tint[1],
                    r.tint[2],
                    r.tint[3],
                    r.wave_amp,
                    r.wave_freq,
                    r.wave_speed,
                    r.reflect_alpha,
                    r.foam_width,
                    r.caustic_strength,
                    0.0,
                    0.0,
                    dtint[0],
                    dtint[1],
                    dtint[2],
                    if r.deep_tint.is_some() { 1.0 } else { 0.0 },
                ] {
                    wbytes.extend_from_slice(&f.to_ne_bytes());
                }
            }
        }
        gpu.queue().write_buffer(&self.water_buf, 0, &wbytes);

        let inv_bloom = [
            1.0 / self.bloom_a.width.max(1) as f32,
            1.0 / self.bloom_a.height.max(1) as f32,
        ];

        if cfg.bloom_enabled {
            self.write_uniforms(gpu, cam_rect, time_sec, cfg, [1.0, 0.0], inv_bloom, rcount, ripples);
            self.run_fullscreen(
                gpu,
                &self.bright_pipeline,
                self.scene_vp.view(),
                self.scene_vp.view(),
                self.bloom_a.view(),
            );
            self.write_uniforms(gpu, cam_rect, time_sec, cfg, [1.0, 0.0], inv_bloom, rcount, ripples);
            self.run_fullscreen(
                gpu,
                &self.blur_pipeline,
                self.bloom_a.view(),
                self.bloom_a.view(),
                self.bloom_b.view(),
            );
            self.write_uniforms(gpu, cam_rect, time_sec, cfg, [0.0, 1.0], inv_bloom, rcount, ripples);
            self.run_fullscreen(
                gpu,
                &self.blur_pipeline,
                self.bloom_b.view(),
                self.bloom_b.view(),
                self.bloom_a.view(),
            );
        }

        self.write_uniforms(
            gpu,
            cam_rect,
            time_sec,
            cfg,
            [0.0, 0.0],
            [
                1.0 / self.scene_vp.width.max(1) as f32,
                1.0 / self.scene_vp.height.max(1) as f32,
            ],
            rcount,
            ripples,
        );
        self.run_fullscreen(
            gpu,
            &self.composite_pipeline,
            self.scene_vp.view(),
            self.bloom_a.view(),
            final_view,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render2d::primitives2d::{Polygon2d, Vector2dPipeline};
    use crate::renderer::capture::capture_png;

    fn clear_view(gpu: &GpuDevice, view: &wgpu::TextureView, color: wgpu::Color) {
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
        gpu.queue().submit([enc.finish()]);
    }

    #[test]
    fn subviewport2d_resizes_only_when_dimensions_change() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let mut vp = SubViewport2d::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
        assert!(!vp.ensure_size(&gpu, 64, 64).unwrap());
        assert_eq!(vp.resize_count, 0);
        assert!(vp.ensure_size(&gpu, 128, 96).unwrap());
        assert_eq!(vp.resize_count, 1);
        assert_eq!([vp.width, vp.height], [128, 96]);
    }

    #[test]
    fn postfx2d_bloom_brightens_halo_around_hot_emitter() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let postfx = PostFx2dPass::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
        let vp = Vector2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();

        clear_view(&gpu, postfx.scene_view(), wgpu::Color::BLACK);
        let bright = Polygon2d {
            points: vec![[28.0, 28.0], [36.0, 28.0], [36.0, 36.0], [28.0, 36.0]],
            fill_color: [1.0, 0.95, 0.85, 1.0],
            outline_width: 0.0,
            outline_color: [1.0; 4],
        };
        vp.render(
            &gpu,
            postfx.scene_view(),
            [0.0, 0.0, 64.0, 64.0],
            &[],
            &[bright],
            &[],
        );

        let cfg = PostFx2dConfig {
            enabled: true,
            bloom_enabled: true,
            bloom_threshold: 0.55,
            bloom_intensity: 1.35,
            vignette_strength: 0.0,
            ..Default::default()
        };
        postfx
            .composite_to(&gpu, target.view(), [0.0, 0.0, 64.0, 64.0], 0.0, &cfg)
            .unwrap();

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        // Pixel just outside [28..36] quad at (24, 32) receives blurred bloom light.
        let halo = im.get_pixel(24, 32);
        assert!(halo[0] > 35, "expected visible bloom halo >35, got {halo:?}");
    }

    #[test]
    fn postfx2d_water_reflection_mirrors_upper_bank_pixels_and_vignette_darkens_corner() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let postfx = PostFx2dPass::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
        let vp = Vector2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();

        clear_view(
            &gpu,
            postfx.scene_view(),
            wgpu::Color {
                r: 0.04,
                g: 0.06,
                b: 0.10,
                a: 1.0,
            },
        );
        // Warm gold beacon just above the water line y=3.8 (world box [2.5..5.5, 2.4..3.7]).
        let beacon = Polygon2d {
            points: vec![[2.5, 2.4], [5.5, 2.4], [5.5, 3.7], [2.5, 3.7]],
            fill_color: [1.0, 0.72, 0.15, 1.0],
            outline_width: 0.0,
            outline_color: [1.0; 4],
        };
        vp.render(
            &gpu,
            postfx.scene_view(),
            [0.0, 0.0, 8.0, 7.0],
            &[],
            &[beacon],
            &[],
        );

        let cfg = PostFx2dConfig {
            enabled: true,
            bloom_enabled: false,
            vignette_strength: 0.6,
            vignette_radius: 0.8,
            water_regions: vec![WaterReflectionRegion {
                min: [0.0, 3.8],
                max: [8.0, 7.0],
                tint: [0.2, 0.5, 0.85, 0.2],
                wave_amp: 0.0,
                wave_freq: 10.0,
                wave_speed: 0.0,
                reflect_alpha: 0.85,
                foam_width: 0.0,
                caustic_strength: 0.0,
                deep_tint: None,
            }],
            ..Default::default()
        };
        postfx
            .composite_to(&gpu, target.view(), [0.0, 0.0, 8.0, 7.0], 0.0, &cfg)
            .unwrap();

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let refl_px = im.get_pixel(32, 41);
        let far_water = im.get_pixel(4, 60);
        assert!(
            refl_px[0] > far_water[0] + 45,
            "expected mirrored golden reflection ({refl_px:?}) brighter in R than corner ({far_water:?})"
        );
    }

    #[test]
    fn p10_stylized_water_foam_caustics_ripples_fog_and_lut_render_cleanly() {
        let gpu = GpuDevice::new().expect("gpu");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let postfx = PostFx2dPass::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
        clear_view(&gpu, postfx.scene_view(), wgpu::Color { r: 0.14, g: 0.34, b: 0.48, a: 1.0 });
        let cfg = PostFx2dConfig {
            enabled: true,
            bloom_enabled: false,
            fog_color: [0.75, 0.85, 0.95],
            fog_density: 0.25,
            fog_height_falloff: 1.5,
            lut_preset: ColorGradePreset::WarmGolden,
            water_regions: vec![WaterReflectionRegion {
                min: [1.0, 2.0],
                max: [7.0, 6.0],
                tint: [0.22, 0.65, 0.78, 0.35],
                wave_amp: 0.01,
                wave_freq: 14.0,
                wave_speed: 2.0,
                reflect_alpha: 0.5,
                foam_width: 0.35,
                caustic_strength: 0.28,
                deep_tint: Some([0.08, 0.22, 0.45]),
            }],
            ..Default::default()
        };
        postfx
            .composite_with_ripples(
                &gpu,
                target.view(),
                [0.0, 0.0, 8.0, 8.0],
                0.8,
                &cfg,
                &[[4.0, 4.0, 0.3, 2.5]],
            )
            .unwrap();
        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let unique = im.pixels().collect::<std::collections::HashSet<_>>().len();
        assert!(unique >= 12, "expected rich stylized water + foam + fog pixels, got {unique}");
    }
}
