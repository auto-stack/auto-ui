//! 2D custom WGSL fragment material pipeline (`W2D-7` / decision `D-2D-05`)
//! with preset shaders (`Dissolve`, `OutlineGlow`, `WaterRipple`, `HologramShimmer`)
//! and developer-supplied WGSL fragment template injection.

use serde::{Deserialize, Serialize};

use super::sprite_fx::SpriteBlendMode;
use crate::renderer::{error::RendererError, pipeline::pop_error_scope_blocking, sprite::SpriteStore, GpuDevice};

pub const DEFAULT_CANVAS_MATERIAL_CAPACITY: usize = 1024;
const MAT_INSTANCE_STRIDE: usize = 144; // 9 x vec4<f32>

/// Built-in commercial 2D shader presets built atop [`CanvasMaterial2D`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasMaterialPreset {
    Dissolve,
    OutlineGlow,
    WaterRipple,
    HologramShimmer,
    ScreenRefraction,
}

/// Source selector for a [`CanvasMaterial2D`] pipeline.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CanvasMaterialSource {
    Preset { preset: CanvasMaterialPreset },
    CustomWgsl { wgsl: String },
}

impl CanvasMaterialSource {
    pub fn resolve_wgsl(&self) -> &str {
        match self {
            Self::Preset { preset } => preset.wgsl_snippet(),
            Self::CustomWgsl { wgsl } => wgsl.as_str(),
        }
    }
}

impl CanvasMaterialPreset {
    pub fn wgsl_snippet(self) -> &'static str {
        match self {
            Self::Dissolve => r#"
    let albedo = textureSampleLevel(diffuse_tex, mat_sampler, in.uv, 0.0) * in.color;
    if albedo.a < 0.01 {
        discard;
    }
    let thr = clamp(in.p0.x, 0.0, 1.0);
    let edge_w = max(in.p0.y, 0.04);
    let nscale = select(in.p0.z, 8.0, in.p0.z <= 0.0);
    let edge_col = select(in.p1.rgb, vec3<f32>(1.0, 0.55, 0.15), length(in.p1.rgb) < 0.001);
    let cell = floor(in.uv_local * nscale * 4.0);
    let n_hash = fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    if n_hash < thr {
        discard;
    }
    let rim = 1.0 - smoothstep(thr, thr + edge_w, n_hash);
    let final_rgb = mix(albedo.rgb, edge_col * 1.35, clamp(rim * step(0.001, thr), 0.0, 1.0));
    return vec4<f32>(final_rgb, albedo.a);
"#,
            Self::OutlineGlow => r#"
    let base = textureSampleLevel(diffuse_tex, mat_sampler, in.uv, 0.0) * in.color;
    let rad = select(in.p0.x, 1.5, in.p0.x <= 0.0);
    let speed = select(in.p0.y, 4.0, in.p0.y <= 0.0);
    let a_thr = select(in.p0.z, 0.18, in.p0.z <= 0.0);
    let glow_col = select(in.p1, vec4<f32>(1.0, 0.88, 0.35, 1.0), in.p1.a < 0.001);
    let step_uv = vec2<f32>(rad / max(in.tex_size.x, 1.0), rad / max(in.tex_size.y, 1.0));
    let a_l = textureSampleLevel(diffuse_tex, mat_sampler, in.uv - vec2<f32>(step_uv.x, 0.0), 0.0).a;
    let a_r = textureSampleLevel(diffuse_tex, mat_sampler, in.uv + vec2<f32>(step_uv.x, 0.0), 0.0).a;
    let a_u = textureSampleLevel(diffuse_tex, mat_sampler, in.uv - vec2<f32>(0.0, step_uv.y), 0.0).a;
    let a_d = textureSampleLevel(diffuse_tex, mat_sampler, in.uv + vec2<f32>(0.0, step_uv.y), 0.0).a;
    let neighbor = max(max(a_l, a_r), max(a_u, a_d));
    if base.a >= a_thr {
        return base;
    }
    if neighbor >= a_thr {
        let pulse = 0.72 + 0.28 * sin(in.time * speed);
        return vec4<f32>(glow_col.rgb, glow_col.a * pulse);
    }
    discard;
"#,
            Self::WaterRipple => r#"
    let amp = select(in.p0.x, 0.016, in.p0.x <= 0.0);
    let freq = select(in.p0.y, 18.0, in.p0.y <= 0.0);
    let spd = select(in.p0.z, 3.0, in.p0.z <= 0.0);
    let tint = select(in.p1, vec4<f32>(0.76, 0.92, 1.0, 0.95), in.p1.a < 0.001);
    let w1 = sin(in.uv_local.y * freq + in.time * spd);
    let w2 = cos(in.uv_local.x * freq * 0.7 - in.time * spd * 1.2);
    let duv = vec2<f32>(w1 * amp * 0.5, w2 * amp * 0.35);
    let uv_min = min(in.uv_bounds.xy, in.uv_bounds.zw);
    let uv_max = max(in.uv_bounds.xy, in.uv_bounds.zw);
    let su = clamp(in.uv + duv * (uv_max - uv_min), uv_min, uv_max);
    let texel = textureSampleLevel(diffuse_tex, mat_sampler, su, 0.0) * in.color * tint;
    if texel.a < 0.01 {
        discard;
    }
    let caustic = max(0.0, w1 * w2) * 0.14;
    return vec4<f32>(clamp(texel.rgb + vec3<f32>(caustic * 0.6, caustic * 0.85, caustic), vec3<f32>(0.0), vec3<f32>(1.0)), texel.a);
"#,
            Self::HologramShimmer => r#"
    let sfreq = select(in.p0.x, 48.0, in.p0.x <= 0.0);
    let glitch = select(in.p0.y, 0.012, in.p0.y <= 0.0);
    let holo_col = select(in.p1, vec4<f32>(0.38, 0.92, 1.0, 0.85), in.p1.a < 0.001);
    let band = step(0.86, fract(in.uv_local.y * 5.0 - in.time * 0.9));
    let dx = band * sin(in.time * 27.0) * glitch;
    let span = in.uv_bounds.zw - in.uv_bounds.xy;
    let sample_uv = in.uv + vec2<f32>(dx * span.x, 0.0);
    let base = textureSampleLevel(diffuse_tex, mat_sampler, sample_uv, 0.0) * in.color;
    if base.a < 0.02 {
        discard;
    }
    let scan = 0.72 + 0.28 * sin(in.uv_local.y * sfreq + in.time * 8.0);
    let rgb = mix(base.rgb, holo_col.rgb * (0.65 + 0.55 * base.rgb), 0.65) * scan;
    return vec4<f32>(rgb, base.a * holo_col.a);
"#,
            Self::ScreenRefraction => r#"
    let base = textureSampleLevel(diffuse_tex, mat_sampler, in.uv, 0.0) * in.color;
    if base.a < 0.02 {
        discard;
    }
    let amp = select(in.p0.x, 0.035, in.p0.x <= 0.0);
    let freq = select(in.p0.y, 18.0, in.p0.y <= 0.0);
    let spd = select(in.p0.z, 3.2, in.p0.z <= 0.0);
    let tint = select(in.p1, vec4<f32>(0.62, 0.90, 1.0, 0.28), in.p1.a <= 0.001);
    let wave = vec2<f32>(
        sin(in.uv_local.y * freq + in.time * spd),
        cos(in.uv_local.x * freq * 0.8 - in.time * spd * 1.1)
    ) * amp;
    let suv = clamp(in.screen_uv + wave, vec2<f32>(0.002), vec2<f32>(0.998));
    let bg = textureSampleLevel(screen_tex, mat_sampler, suv, 0.0).rgb;
    let edge = smoothstep(0.32, 0.50, length(in.uv_local - vec2<f32>(0.5)));
    let refracted = mix(bg, tint.rgb, clamp(tint.a + edge * 0.22, 0.0, 0.85));
    return vec4<f32>(clamp(refracted, vec3<f32>(0.0), vec3<f32>(1.0)), base.a);
"#,
        }
    }
}

/// Draw command submitted to a compiled [`CanvasMaterial2D`].
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasMaterialCmd {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub pivot: [f32; 2],
    pub rotation: f32,
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub diffuse_texture: String,
    pub params: [[f32; 4]; 4],
    pub flip_x: bool,
}

impl CanvasMaterialCmd {
    pub fn new(
        center: [f32; 2],
        size: [f32; 2],
        uv: [f32; 4],
        diffuse_texture: impl Into<String>,
    ) -> Self {
        Self {
            center,
            size,
            pivot: [0.5, 0.5],
            rotation: 0.0,
            uv,
            color: [1.0, 1.0, 1.0, 1.0],
            diffuse_texture: diffuse_texture.into(),
            params: [[0.0; 4]; 4],
            flip_x: false,
        }
    }
}

const TEMPLATE_HEADER: &str = r#"
struct Uniforms {
    camera: mat4x4<f32>,
    time_vp: vec4<f32>, // time, cam_left, cam_top, cam_w
};

struct MatSpriteInst {
    center_size: vec4<f32>, // cx, cy, sx, sy
    pivot_rot: vec4<f32>,   // px, py, rot, flip_x
    uv_rect: vec4<f32>,     // u0, v0, u1, v1
    color: vec4<f32>,
    tex_size: vec4<f32>,    // w, h, 0, 0
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
    p3: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(0) @binding(1)
var<storage, read> sprites: array<MatSpriteInst>;

@group(1) @binding(0)
var diffuse_tex: texture_2d<f32>;

@group(1) @binding(1)
var mat_sampler: sampler;

@group(1) @binding(2)
var screen_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) uv_local: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) world_pos: vec2<f32>,
    @location(4) tex_size: vec2<f32>,
    @location(5) uv_bounds: vec4<f32>,
    @location(6) p0: vec4<f32>,
    @location(7) p1: vec4<f32>,
    @location(8) p2: vec4<f32>,
    @location(9) p3: vec4<f32>,
};

struct CanvasFragIn {
    uv: vec2<f32>,
    uv_local: vec2<f32>,
    screen_uv: vec2<f32>,
    color: vec4<f32>,
    world_pos: vec2<f32>,
    time: f32,
    tex_size: vec2<f32>,
    uv_bounds: vec4<f32>,
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
    p3: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let s = sprites[ii];
    let corner = vec2<f32>(
        f32((vi << 1u) & 2u) * 0.5,
        f32(vi & 2u) * 0.5,
    );
    let local = (corner - s.pivot_rot.xy) * s.center_size.zw;
    let c = cos(s.pivot_rot.z);
    let sn = sin(s.pivot_rot.z);
    let world = s.center_size.xy + vec2<f32>(local.x * c - local.y * sn, local.x * sn + local.y * c);
    let uv_x = select(corner.x, 1.0 - corner.x, s.pivot_rot.w > 0.5);
    let uv_local = vec2<f32>(uv_x, corner.y);

    var out: VsOut;
    out.position = uniforms.camera * vec4<f32>(world, 0.0, 1.0);
    out.uv = mix(s.uv_rect.xy, s.uv_rect.zw, corner);
    out.uv_local = uv_local;
    out.color = s.color;
    out.world_pos = world;
    out.tex_size = s.tex_size.xy;
    out.uv_bounds = s.uv_rect;
    out.p0 = s.p0;
    out.p1 = s.p1;
    out.p2 = s.p2;
    out.p3 = s.p3;
    return out;
}

fn canvas_fragment(in: CanvasFragIn) -> vec4<f32> {
"#;

const TEMPLATE_FOOTER: &str = r#"
}

@fragment
fn fs_main(vs: VsOut) -> @location(0) vec4<f32> {
    var fin: CanvasFragIn;
    fin.uv = vs.uv;
    fin.uv_local = vs.uv_local;
    let sdims = max(vec2<f32>(textureDimensions(screen_tex)), vec2<f32>(1.0));
    fin.screen_uv = vs.position.xy / sdims;
    fin.color = vs.color;
    fin.world_pos = vs.world_pos;
    fin.time = uniforms.time_vp.x;
    fin.tex_size = vs.tex_size;
    fin.uv_bounds = vs.uv_bounds;
    fin.p0 = vs.p0;
    fin.p1 = vs.p1;
    fin.p2 = vs.p2;
    fin.p3 = vs.p3;
    return canvas_fragment(fin);
}
"#;

/// Compiled custom WGSL 2D material pipeline.
pub struct CanvasMaterial2D {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    sprite_buf: wgpu::Buffer,
    global_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    _fallback_screen_tex: wgpu::Texture,
    fallback_screen_view: wgpu::TextureView,
    capacity: usize,
}

impl CanvasMaterial2D {
    /// Builds full WGSL module source from a user fragment body or complete function.
    pub fn build_wgsl_source(fragment_snippet: &str) -> String {
        let mut s = String::with_capacity(TEMPLATE_HEADER.len() + fragment_snippet.len() + TEMPLATE_FOOTER.len());
        s.push_str(TEMPLATE_HEADER);
        s.push_str(fragment_snippet);
        s.push_str(TEMPLATE_FOOTER);
        s
    }

    /// Compiles a WGSL snippet into a reusable 2D material pipeline.
    /// Rejects invalid WGSL cleanly with `RendererError::BadShader` instead of panicking.
    pub fn compile(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        fragment_snippet: &str,
        blend_mode: SpriteBlendMode,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let queue = gpu.queue();
        let capacity = DEFAULT_CANVAS_MATERIAL_CAPACITY;
        let wgsl_src = Self::build_wgsl_source(fragment_snippet);

        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp canvas_material2d"),
            source: wgpu::ShaderSource::Wgsl(wgsl_src.into()),
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp canvas_mat uniforms"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sprite_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp canvas_mat sprites"),
            size: (capacity * MAT_INSTANCE_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let global_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp canvas_mat global bgl"),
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
            ],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp canvas_mat tex bgl"),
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp canvas_mat global bg"),
            layout: &global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: sprite_buf.as_entire_binding(),
                },
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp canvas_mat sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let fallback_screen_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp canvas_mat fallback screen"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &fallback_screen_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[0, 0, 0, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let fallback_screen_view =
            fallback_screen_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp canvas_mat layout"),
            bind_group_layouts: &[&global_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });

        let blend = match blend_mode {
            SpriteBlendMode::Alpha => wgpu::BlendState::ALPHA_BLENDING,
            SpriteBlendMode::Additive => wgpu::BlendState {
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
            SpriteBlendMode::Multiply => wgpu::BlendState {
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
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp canvas_mat pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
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
        });

        if let Some(message) = pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "canvas_material2d",
                message,
            });
        }

        Ok(Self {
            pipeline,
            uniform_buf,
            sprite_buf,
            global_bg,
            tex_bgl,
            sampler,
            _fallback_screen_tex: fallback_screen_tex,
            fallback_screen_view,
            capacity,
        })
    }

    pub fn from_source(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        source: &CanvasMaterialSource,
        blend_mode: SpriteBlendMode,
    ) -> Result<Self, RendererError> {
        Self::compile(gpu, target_format, source.resolve_wgsl(), blend_mode)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_with(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        cmds: &[CanvasMaterialCmd],
        store: &SpriteStore,
        screen_view: Option<&wgpu::TextureView>,
    ) -> Result<(), RendererError> {
        if cmds.is_empty() {
            return Ok(());
        }
        let draw_count = cmds.len().min(self.capacity);
        let [left, top, cw, ch] = cam_rect;
        let right = left + cw.max(1e-4);
        let bottom = top + ch.max(1e-4);
        let w = right - left;
        let h = bottom - top;

        let u_floats: [f32; 20] = [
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
            left,
            top,
            cw,
        ];
        let mut ubytes = Vec::with_capacity(80);
        for f in u_floats {
            ubytes.extend_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.uniform_buf, 0, &ubytes);

        let mut sbytes = Vec::with_capacity(draw_count * MAT_INSTANCE_STRIDE);
        let mut tex_views: Vec<&wgpu::TextureView> = Vec::with_capacity(draw_count);
        for cmd in cmds.iter().take(draw_count) {
            let tex = store
                .get(&cmd.diffuse_texture)
                .ok_or_else(|| RendererError::ResourceReleased {
                    key: cmd.diffuse_texture.clone(),
                })?;
            tex_views.push(&tex.view);
            let tw = tex.width.max(1) as f32;
            let th = tex.height.max(1) as f32;
            let floats = [
                cmd.center[0],
                cmd.center[1],
                cmd.size[0],
                cmd.size[1],
                cmd.pivot[0],
                cmd.pivot[1],
                cmd.rotation,
                if cmd.flip_x { 1.0 } else { 0.0 },
                cmd.uv[0],
                cmd.uv[1],
                cmd.uv[2],
                cmd.uv[3],
                cmd.color[0],
                cmd.color[1],
                cmd.color[2],
                cmd.color[3],
                tw,
                th,
                0.0,
                0.0,
                cmd.params[0][0],
                cmd.params[0][1],
                cmd.params[0][2],
                cmd.params[0][3],
                cmd.params[1][0],
                cmd.params[1][1],
                cmd.params[1][2],
                cmd.params[1][3],
                cmd.params[2][0],
                cmd.params[2][1],
                cmd.params[2][2],
                cmd.params[2][3],
                cmd.params[3][0],
                cmd.params[3][1],
                cmd.params[3][2],
                cmd.params[3][3],
            ];
            for f in floats {
                sbytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
        gpu.queue().write_buffer(&self.sprite_buf, 0, &sbytes);

        let sv = screen_view.unwrap_or(&self.fallback_screen_view);
        let mut bgs = Vec::with_capacity(draw_count);
        for dv in &tex_views {
            bgs.push(gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp canvas_mat tex bg"),
                layout: &self.tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(dv),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(sv),
                    },
                ],
            }));
        }

        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp canvas_mat pass"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp canvas_mat draw"),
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.global_bg, &[]);
            for (i, bg) in bgs.iter().enumerate() {
                pass.set_bind_group(1, bg, &[]);
                pass.draw(0..4, (i as u32)..((i + 1) as u32));
            }
        }
        gpu.queue().submit([enc.finish()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::ImageData;
    use crate::renderer::{capture::capture_png, target::OffscreenTarget};

    fn clear_target(gpu: &GpuDevice, target: &OffscreenTarget) {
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
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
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
    fn invalid_wgsl_returns_bad_shader_error() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let err = CanvasMaterial2D::compile(
            &gpu,
            OffscreenTarget::FORMAT,
            "return broken_syntax_here(;",
            SpriteBlendMode::Alpha,
        );
        assert!(matches!(err, Err(RendererError::BadShader { .. })));
    }

    #[test]
    fn dissolve_preset_erodes_sprite_pixels_as_threshold_increases() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let mat = CanvasMaterial2D::from_source(
            &gpu,
            OffscreenTarget::FORMAT,
            &CanvasMaterialSource::Preset {
                preset: CanvasMaterialPreset::Dissolve,
            },
            SpriteBlendMode::Alpha,
        )
        .unwrap();

        let img = ImageData {
            width: 8,
            height: 8,
            rgba: [220u8, 220, 240, 255].repeat(64),
            source_sha256: "solid8".into(),
        };
        let mut store = SpriteStore::default();
        store.get_or_upload(&gpu, "solid8", &img).unwrap();

        let count_lit = |thr: f32| -> usize {
            clear_target(&gpu, &target);
            let mut cmd = CanvasMaterialCmd::new([2.0, 2.0], [2.0, 2.0], [0.0, 0.0, 1.0, 1.0], "solid8");
            cmd.params[0] = [thr, 0.08, 8.0, 0.0];
            mat.render_with(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0], 0.5, &[cmd], &store, None)
                .unwrap();
            let (png, _) = capture_png(&gpu, &target).unwrap();
            let im = image::load_from_memory(&png).unwrap().to_rgba8();
            im.pixels().filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40).count()
        };

        let n_low = count_lit(0.05);
        let n_high = count_lit(0.85);
        assert!(
            n_low > n_high + 200,
            "dissolve thr=0.05 ({n_low} px) must keep far more visible pixels than thr=0.85 ({n_high} px)"
        );
    }

    #[test]
    fn outline_glow_draws_colored_halo_around_centered_silhouette() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        clear_target(&gpu, &target);
        let mat = CanvasMaterial2D::from_source(
            &gpu,
            OffscreenTarget::FORMAT,
            &CanvasMaterialSource::Preset {
                preset: CanvasMaterialPreset::OutlineGlow,
            },
            SpriteBlendMode::Alpha,
        )
        .unwrap();

        let mut rgba = vec![0u8; 16 * 16 * 4];
        for y in 4..12 {
            for x in 4..12 {
                let idx = (y * 16 + x) * 4;
                rgba[idx..idx + 4].copy_from_slice(&[60, 140, 230, 255]);
            }
        }
        let img = ImageData {
            width: 16,
            height: 16,
            rgba,
            source_sha256: "box16".into(),
        };
        let mut store = SpriteStore::default();
        store.get_or_upload(&gpu, "box16", &img).unwrap();

        let mut cmd = CanvasMaterialCmd::new([2.0, 2.0], [4.0, 4.0], [0.0, 0.0, 1.0, 1.0], "box16");
        cmd.params[0] = [1.5, 4.0, 0.2, 0.0];
        cmd.params[1] = [1.0, 0.9, 0.1, 1.0];
        mat.render_with(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0], 0.25, &[cmd], &store, None)
            .unwrap();

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        // Border pixel at x=14 (inside UV x~3.5/16 -> adjacent to x=4 solid) should glow warm yellow (R > B)
        let halo_px = im.get_pixel(13, 32);
        assert!(
            halo_px[0] > 140 && halo_px[0] > halo_px[2] + 60,
            "expected warm yellow outline halo pixel, got {halo_px:?}"
        );
    }

    #[test]
    fn custom_wgsl_snippet_compiles_and_renders_cleanly() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        clear_target(&gpu, &target);
        let custom = CanvasMaterialSource::CustomWgsl {
            wgsl: "return vec4<f32>(in.uv_local.x, 0.25, 0.9, 1.0);".into(),
        };
        let mat = CanvasMaterial2D::from_source(&gpu, OffscreenTarget::FORMAT, &custom, SpriteBlendMode::Alpha)
            .unwrap();
        let img = ImageData {
            width: 2,
            height: 2,
            rgba: [255u8; 16].to_vec(),
            source_sha256: "px".into(),
        };
        let mut store = SpriteStore::default();
        store.get_or_upload(&gpu, "px", &img).unwrap();

        let cmd = CanvasMaterialCmd::new([2.0, 2.0], [4.0, 4.0], [0.0, 0.0, 1.0, 1.0], "px");
        mat.render_with(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0], 0.0, &[cmd], &store, None)
            .unwrap();
        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        assert!(im.get_pixel(54, 32)[0] > im.get_pixel(8, 32)[0] + 100);
    }
}
