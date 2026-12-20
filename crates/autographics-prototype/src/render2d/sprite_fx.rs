//! Extended 2D sprite pipeline supporting pivot rotation, Alpha/Additive/Multiply
//! blend modes, and controlled 2D shader effects (`HitFlash`, `OutlineHighlight`,
//! `WindSway`, `WaterRipple`). Leaves [`crate::renderer::sprite::SpritePipeline`]
//! untouched to preserve M2 regression guarantees.

use std::cell::RefCell;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::renderer::{
    error::RendererError,
    sprite::{frame_uv, SpriteCmd, SpriteStore},
    GpuDevice,
};

pub const DEFAULT_SPRITE_FX_CAPACITY: usize = 8192;
const INSTANCE_STRIDE_BYTES: usize = 96; // 6 x vec4<f32>

fn default_shadow_softness() -> f32 {
    1.0
}

/// Blending equation applied per [`SpriteFxCmd`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpriteBlendMode {
    #[default]
    Alpha,
    Additive,
    Multiply,
}

/// Built-in controlled 2D shader effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SpriteEffect {
    #[default]
    None,
    /// Lerps texel RGB toward `color` by `amount` (`0.0..=1.0`), preserving alpha.
    HitFlash {
        amount: f32,
        color: [f32; 3],
    },
    /// Draws a 4-neighbor outer silhouette outline clamped to the sprite's UV rect.
    OutlineHighlight {
        color: [f32; 4],
        thickness_uv: f32,
    },
    /// Sways upper sprite vertices (`1 - corner.y`) horizontally in world space.
    WindSway {
        amplitude: f32,
        frequency: f32,
        phase: f32,
    },
    /// Applies horizontal sinusoidal UV ripple clamped within the sprite's UV rect.
    WaterRipple {
        amplitude: f32,
        frequency: f32,
        speed: f32,
    },
    /// Project sprite opacity onto the ground, using world displacement per unit height.
    SunShadow {
        direction: [f32; 2],
        foot_y: f32,
        #[serde(default = "default_shadow_softness")]
        softness: f32,
    },
    /// A short, feathered contact shadow sampled from the sprite's bottom edge.
    ContactShadow,
    /// A texture-independent oval, sized and tinted by the draw command.
    BlobShadow,
}

/// Rich 2D sprite draw command with pivot rotation, blending mode, and shader FX.
#[derive(Clone, Debug, PartialEq)]
pub struct SpriteFxCmd {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub pivot: [f32; 2],
    pub rotation: f32,
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub texture: String,
    pub blend_mode: SpriteBlendMode,
    pub effect: SpriteEffect,
}

impl SpriteFxCmd {
    pub fn simple(
        center: [f32; 2],
        size: [f32; 2],
        uv: [f32; 4],
        color: [f32; 4],
        texture: impl Into<String>,
    ) -> Self {
        Self {
            center,
            size,
            pivot: [0.5, 0.5],
            rotation: 0.0,
            uv,
            color,
            texture: texture.into(),
            blend_mode: SpriteBlendMode::Alpha,
            effect: SpriteEffect::None,
        }
    }

    pub fn from_atlas_rect(
        atlas: &str,
        atlas_dims: [u32; 2],
        rect: [u32; 4],
        center: [f32; 2],
        size: [f32; 2],
        flip_x: bool,
        color: [f32; 4],
    ) -> Result<Self, String> {
        let uv = frame_uv(rect, atlas_dims[0], atlas_dims[1], flip_x)?;
        Ok(Self::simple(center, size, uv, color, atlas))
    }
}

impl From<&SpriteCmd> for SpriteFxCmd {
    fn from(cmd: &SpriteCmd) -> Self {
        Self::simple(cmd.center, cmd.size, cmd.uv, cmd.color, cmd.texture.clone())
    }
}

const SHADER_SRC: &str = r#"
struct Uniforms {
    camera: mat4x4<f32>,
    params: vec4<f32>, // x = time_sec
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

struct SpriteFx {
    center_size: vec4<f32>, // cx, cy, w, h
    uv_rect: vec4<f32>,     // u0, v0, u1, v1
    color: vec4<f32>,       // rgba tint
    xform: vec4<f32>,       // pivot_x, pivot_y, cos_r, sin_r
    fx_params: vec4<f32>,   // kind, p0, p1, p2
    fx_color: vec4<f32>,    // rgba effect color
};

@group(0) @binding(1)
var<storage, read> sprites: array<SpriteFx>;

@group(0) @binding(2)
var sprite_texture: texture_2d<f32>;

@group(0) @binding(3)
var sprite_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local_uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) fx_params: vec4<f32>,
    @location(4) fx_color: vec4<f32>,
    @location(5) uv_rect: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VertexOutput {
    let s = sprites[ii];
    var corner = vec2<f32>(
        f32((vi << 1u) & 2u),
        f32(vi & 2u),
    ) * 0.5;
    let pivot = s.xform.xy;
    let kind = i32(s.fx_params.x + 0.5);
    // Leave room outside the frame for the penumbra. Samples beyond the
    // frame are transparent, including when frames touch on the atlas.
    if kind == 5 {
        let pad = 0.02 * s.fx_color.y * vec2<f32>(1.0 + 1.65 * abs(s.fx_color.x), 1.65);
        corner = corner * (vec2<f32>(1.0) + 2.0 * pad) - pad;
    } else if kind == 6 {
        corner.x = corner.x * 1.24 - 0.12;
    }
    var local = (corner - pivot) * s.center_size.zw;

    // Kind 3 = WindSway (p0=amplitude, p1=frequency, p2=phase)
    if kind == 3 {
        let sway = sin(uniforms.params.x * s.fx_params.y + s.fx_params.z)
            * s.fx_params.x * 0.0 + sin(uniforms.params.x * s.fx_params.z + s.fx_params.w) * s.fx_params.y;
        // Wait: fx_params layout is (kind, p0=amp, p1=freq, p2=phase) -> y, z, w!
        let _unused = sway;
        let wind = sin(uniforms.params.x * s.fx_params.z + s.fx_params.w)
            * s.fx_params.y * (1.0 - corner.y);
        local.x = local.x + wind;
    }

    let c = s.xform.z;
    let sn = s.xform.w;
    let rot_local = vec2<f32>(
        local.x * c - local.y * sn,
        local.x * sn + local.y * c,
    );
    var world = vec3<f32>(s.center_size.xy + rot_local, 0.0);
    if kind == 5 {
        let foot = s.fx_params.w;
        world = vec3<f32>(vec2<f32>(world.x, foot) + (foot - world.y) * s.fx_params.yz, 0.0);
        // A purely sideways ray would collapse the quad to a single line.
        // Tilt its width axis slightly near the horizon to retain a footprint.
        let dir = s.fx_params.yz;
        let side = 1.0 - smoothstep(0.0, 0.32, abs(dir.y) / max(length(dir), 0.0001));
        let facing = select(-1.0, 1.0, dir.y >= 0.0);
        world.y -= rot_local.x * 0.24 * side * sign(dir.x) * facing;
    }

    var out: VertexOutput;
    out.position = uniforms.camera * vec4<f32>(world, 1.0);
    out.uv = vec2<f32>(
        s.uv_rect.x + corner.x * (s.uv_rect.z - s.uv_rect.x),
        s.uv_rect.y + corner.y * (s.uv_rect.w - s.uv_rect.y),
    );
    out.local_uv = corner;
    out.color = s.color;
    out.fx_params = s.fx_params;
    out.fx_color = s.fx_color;
    out.uv_rect = s.uv_rect;
    return out;
}

fn frame_alpha(rect: vec4<f32>, p: vec2<f32>) -> f32 {
    if any(p < vec2<f32>(0.0)) || any(p >= vec2<f32>(1.0)) {
        return 0.0;
    }
    // Flipped UVs start at the frame's exclusive upper bound. Always
    // sample within the first and last texel centres, including p == 0.
    let half_px = 0.5 / vec2<f32>(textureDimensions(sprite_texture));
    let uv = clamp(mix(rect.xy, rect.zw, p), min(rect.xy, rect.zw) + half_px,
                   max(rect.xy, rect.zw) - half_px);
    return textureSampleLevel(sprite_texture, sprite_sampler, uv, 0.0).a;
}

fn sun_mask(rect: vec4<f32>, p: vec2<f32>, shear: f32, softness: f32) -> f32 {
    // A tent filter in the projected plane. Counter the shear so an
    // increase in softness doesn't turn the tree crown into diagonal streaks.
    let height = clamp(1.0 - p.y, 0.0, 1.0);
    let falloff = mix(1.0, 0.72, height);
    if softness <= 0.0 {
        return frame_alpha(rect, p) * falloff;
    }
    let radius = mix(0.0025, 0.010, height) * softness;
    var sum = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let dy = f32(y) * radius * 1.65;
            let offset = vec2<f32>(f32(x) * radius + dy * shear, dy);
            let weight = f32((3 - abs(x)) * (3 - abs(y)));
            sum += weight * frame_alpha(rect, p + offset);
        }
    }
    return sum / 81.0 * falloff;
}

fn contact_mask(rect: vec4<f32>, p: vec2<f32>) -> f32 {
    // Sample the footprint instead of assuming the trunk is as wide as the crown.
    var sum = 0.0;
    for (var i = -6; i <= 6; i++) {
        let u = p.x + f32(i) * 0.02;
        let a = frame_alpha(rect, vec2<f32>(u, 0.985));
        let b = frame_alpha(rect, vec2<f32>(u, 0.945));
        sum += f32(7 - abs(i)) * max(a, b);
    }
    let d = abs(p.y * 2.0 - 1.0);
    return sum / 49.0 * (1.0 - smoothstep(0.0, 1.0, d));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let kind = i32(in.fx_params.x + 0.5);
    if kind == 5 {
        let a = sun_mask(in.uv_rect, in.local_uv, in.fx_color.x, in.fx_color.y);
        return vec4<f32>(in.color.rgb, in.color.a * a);
    }
    if kind == 6 {
        let a = contact_mask(in.uv_rect, in.local_uv);
        return vec4<f32>(in.color.rgb, in.color.a * a);
    }
    if kind == 7 {
        let d = length(in.local_uv * 2.0 - vec2<f32>(1.0));
        return vec4<f32>(in.color.rgb, in.color.a * (1.0 - smoothstep(0.28, 1.0, d)));
    }
    let u_min = min(in.uv_rect.x, in.uv_rect.z);
    let u_max = max(in.uv_rect.x, in.uv_rect.z);
    let v_min = min(in.uv_rect.y, in.uv_rect.w);
    let v_max = max(in.uv_rect.y, in.uv_rect.w);

    var sample_uv = in.uv;
    if kind == 4 {
        // WaterRipple: p0=amp, p1=freq, p2=speed
        let wave = sin(in.local_uv.y * in.fx_params.z + uniforms.params.x * in.fx_params.w)
            * in.fx_params.y;
        sample_uv.x = clamp(sample_uv.x + wave * (u_max - u_min), u_min, u_max);
    }

    var texel = textureSampleLevel(sprite_texture, sprite_sampler, sample_uv, 0.0) * in.color;

    if kind == 1 {
        // HitFlash: p0=amount
        let amt = clamp(in.fx_params.y, 0.0, 1.0);
        texel = vec4<f32>(mix(texel.rgb, in.fx_color.rgb, amt), texel.a);
    } else if kind == 2 {
        // OutlineHighlight: p0=thickness_uv
        let t = max(in.fx_params.y, 0.0);
        if texel.a < 0.1 && t > 0.0 {
            let a_l = textureSampleLevel(sprite_texture, sprite_sampler, vec2<f32>(clamp(sample_uv.x - t, u_min, u_max), sample_uv.y), 0.0).a;
            let a_r = textureSampleLevel(sprite_texture, sprite_sampler, vec2<f32>(clamp(sample_uv.x + t, u_min, u_max), sample_uv.y), 0.0).a;
            let a_u = textureSampleLevel(sprite_texture, sprite_sampler, vec2<f32>(sample_uv.x, clamp(sample_uv.y - t, v_min, v_max)), 0.0).a;
            let a_d = textureSampleLevel(sprite_texture, sprite_sampler, vec2<f32>(sample_uv.x, clamp(sample_uv.y + t, v_min, v_max)), 0.0).a;
            if max(max(a_l, a_r), max(a_u, a_d)) > 0.1 {
                texel = in.fx_color;
            }
        }
    }

    return texel;
}

@fragment
fn fs_multiply(in: VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSampleLevel(sprite_texture, sprite_sampler, in.uv, 0.0) * in.color;
    // Preserve destination when alpha is zero so Multiply sprites don't black out transparent margins.
    return vec4<f32>(mix(vec3<f32>(1.0, 1.0, 1.0), sampled.rgb, sampled.a), 1.0);
}
"#;

/// GPU instanced pipeline for [`SpriteFxCmd`] batches.
pub struct SpriteFxPipeline {
    alpha_pipeline: wgpu::RenderPipeline,
    additive_pipeline: wgpu::RenderPipeline,
    multiply_pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    capacity: usize,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    groups: RefCell<HashMap<String, wgpu::BindGroup>>,
}

impl SpriteFxPipeline {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat) -> Result<Self, RendererError> {
        Self::new_with_capacity(gpu, target_format, DEFAULT_SPRITE_FX_CAPACITY)
    }

    pub fn new_with_capacity(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        capacity: usize,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let limit = u64::from(device.limits().max_storage_buffer_binding_size)
            .min(device.limits().max_buffer_size);
        let buf_size = capacity
            .checked_mul(INSTANCE_STRIDE_BYTES)
            .filter(|&s| s > 0 && (s as u64) <= limit)
            .ok_or_else(|| RendererError::ReportIo("sprite_fx instance capacity".into()))?
            as u64;

        let clean_shader_src = SHADER_SRC.replace(
            "        let sway = sin(uniforms.params.x * s.fx_params.y + s.fx_params.z)\n            * s.fx_params.x * 0.0 + sin(uniforms.params.x * s.fx_params.z + s.fx_params.w) * s.fx_params.y;\n        // Wait: fx_params layout is (kind, p0=amp, p1=freq, p2=phase) -> y, z, w!\n        let _unused = sway;\n",
            "",
        );

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp sprite_fx shader"),
            source: wgpu::ShaderSource::Wgsl(clean_shader_src.into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp sprite_fx uniforms"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp sprite_fx instances"),
            size: buf_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp sprite_fx bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp sprite_fx sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp sprite_fx layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let mk_pipeline = |label: &str, entry: &str, blend: wgpu::BlendState| {
            crate::renderer::record_pipeline_creation();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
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
        };

        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let alpha_pipeline = mk_pipeline(
            "agp sprite_fx alpha",
            "fs_main",
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let additive_pipeline = mk_pipeline(
            "agp sprite_fx additive",
            "fs_main",
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
            },
        );
        let multiply_pipeline = mk_pipeline(
            "agp sprite_fx multiply",
            "fs_multiply",
            wgpu::BlendState {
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
            },
        );
        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "sprite_fx",
                message,
            });
        }

        Ok(Self {
            alpha_pipeline,
            additive_pipeline,
            multiply_pipeline,
            uniform_buf,
            instance_buf,
            capacity,
            layout,
            sampler,
            groups: RefCell::new(HashMap::new()),
        })
    }

    pub fn invalidate_bind_groups(&self) {
        self.groups.borrow_mut().clear();
    }

    pub fn set_ortho_camera_with(
        &self,
        queue: &wgpu::Queue,
        left: f32,
        right: f32,
        bottom: f32,
        top: f32,
        time_sec: f32,
    ) {
        let w = right - left;
        let h = bottom - top;
        let arr: [f32; 20] = [
            2.0 / w,
            0.0,
            0.0,
            0.0,
            0.0,
            -2.0 / h,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            -(right + left) / w,
            (bottom + top) / h,
            0.0,
            1.0,
            time_sec,
            0.0,
            0.0,
            0.0,
        ];
        let mut bytes = Vec::with_capacity(80);
        for f in arr {
            bytes.extend_from_slice(&f.to_ne_bytes());
        }
        queue.write_buffer(&self.uniform_buf, 0, &bytes);
    }

    pub fn render_with(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        commands: &[SpriteFxCmd],
        store: &SpriteStore,
    ) -> Result<(), RendererError> {
        if commands.is_empty() {
            return Ok(());
        }
        if commands.len() > self.capacity {
            return Err(RendererError::ReportIo("sprite_fx command capacity".into()));
        }
        let mut bytes: Vec<u8> = Vec::with_capacity(commands.len() * INSTANCE_STRIDE_BYTES);
        for cmd in commands {
            if store.get(&cmd.texture).is_none() {
                return Err(RendererError::ReportIo(format!(
                    "sprite_fx texture missing at draw time: {}",
                    cmd.texture
                )));
            }
            let (sin_r, cos_r) = cmd.rotation.sin_cos();
            let (fx_params, fx_color) = match cmd.effect {
                SpriteEffect::None => ([0.0, 0.0, 0.0, 0.0], [0.0; 4]),
                SpriteEffect::HitFlash { amount, color } => (
                    [1.0, amount, 0.0, 0.0],
                    [color[0], color[1], color[2], 1.0],
                ),
                SpriteEffect::OutlineHighlight {
                    color,
                    thickness_uv,
                } => ([2.0, thickness_uv, 0.0, 0.0], color),
                SpriteEffect::WindSway {
                    amplitude,
                    frequency,
                    phase,
                } => ([3.0, amplitude, frequency, phase], [0.0; 4]),
                SpriteEffect::WaterRipple {
                    amplitude,
                    frequency,
                    speed,
                } => ([4.0, amplitude, frequency, speed], [0.0; 4]),
                SpriteEffect::SunShadow { direction: [dx, dy], foot_y, softness } => (
                    [5.0, dx, dy, foot_y],
                    [dx * cmd.size[1] / cmd.size[0].max(0.001), softness.clamp(0.0, 3.0), 0.0, 0.0],
                ),
                SpriteEffect::ContactShadow => ([6.0, 0.0, 0.0, 0.0], [0.0; 4]),
                SpriteEffect::BlobShadow => ([7.0, 0.0, 0.0, 0.0], [0.0; 4]),
            };
            let floats = [
                cmd.center[0],
                cmd.center[1],
                cmd.size[0],
                cmd.size[1],
                cmd.uv[0],
                cmd.uv[1],
                cmd.uv[2],
                cmd.uv[3],
                cmd.color[0],
                cmd.color[1],
                cmd.color[2],
                cmd.color[3],
                cmd.pivot[0],
                cmd.pivot[1],
                cos_r,
                sin_r,
                fx_params[0],
                fx_params[1],
                fx_params[2],
                fx_params[3],
                fx_color[0],
                fx_color[1],
                fx_color[2],
                fx_color[3],
            ];
            for f in floats {
                if !f.is_finite() {
                    return Err(RendererError::ReportIo("sprite_fx command is not finite".into()));
                }
                bytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
        queue.write_buffer(&self.instance_buf, 0, &bytes);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp sprite_fx frame"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp sprite_fx pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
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
            let mut index = 0;
            let mut current_blend: Option<SpriteBlendMode> = None;
            while index < commands.len() {
                let key = &commands[index].texture;
                let blend = commands[index].blend_mode;
                let mut end = index + 1;
                while end < commands.len()
                    && &commands[end].texture == key
                    && commands[end].blend_mode == blend
                {
                    end += 1;
                }
                if current_blend != Some(blend) {
                    let pipe = match blend {
                        SpriteBlendMode::Alpha => &self.alpha_pipeline,
                        SpriteBlendMode::Additive => &self.additive_pipeline,
                        SpriteBlendMode::Multiply => &self.multiply_pipeline,
                    };
                    pass.set_pipeline(pipe);
                    current_blend = Some(blend);
                }
                let texture = store.get(key).expect("checked");
                let mut groups = self.groups.borrow_mut();
                if !groups.contains_key(key) {
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("agp sprite_fx bg"),
                        layout: &self.layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: self.uniform_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: self.instance_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: wgpu::BindingResource::TextureView(&texture.view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: wgpu::BindingResource::Sampler(&self.sampler),
                            },
                        ],
                    });
                    groups.insert(key.clone(), group);
                }
                pass.set_bind_group(0, &groups[key], &[]);
                pass.draw(0..4, index as u32..end as u32);
                index = end;
            }
        }
        queue.submit([encoder.finish()]);
        Ok(())
    }
}
