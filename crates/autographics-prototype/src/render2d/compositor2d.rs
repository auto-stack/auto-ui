//! 2D Compositor Graph (`CanvasLayer2d`, `CanvasGroup2dPass`, `BackBufferCopy2d`)
//! and single-draw-call instanced `MultiMesh2dPipeline` (`W2D-12`).

use serde::{Deserialize, Serialize};

mod meadow;
mod wind;
pub use wind::{Wind2d, WindRegion2d};

/// Pick a stable atlas frame for a planted root without changing the public
/// MultiMesh instance format used by authored sprites and existing games.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoliageSpecies2d {
    #[default]
    Grass,
    Wildflower,
    Reed,
    Shrub,
}

impl FoliageSpecies2d {
    pub fn frame(self, pos: [f32; 2]) -> [f32; 4] {
        meadow::tuft_uv(pos, self as usize, default_uv())
    }
}

use super::postfx2d::SubViewport2d;
use crate::renderer::{error::RendererError, pipeline::pop_error_scope_blocking, sprite::SpriteStore, GpuDevice};

pub const MAX_MULTIMESH_2D_INSTANCES: usize = 32768;
const MULTIMESH_INSTANCE_STRIDE: usize = 64; // 4 x vec4<f32>

fn default_scale2() -> [f32; 2] {
    [1.0, 1.0]
}
fn default_true() -> bool {
    true
}
fn default_one() -> f32 {
    1.0
}
fn default_uv() -> [f32; 4] {
    [0.0, 0.0, 1.0, 1.0]
}
fn default_white4() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

/// Depth-ordered 2D canvas layer with independent parallax scale and viewport offset (`Godot CanvasLayer`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanvasLayer2d {
    pub id: String,
    #[serde(default)]
    pub layer: i32,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default = "default_scale2")]
    pub scale: [f32; 2],
    #[serde(default = "default_true")]
    pub follow_viewport: bool,
    #[serde(default = "default_one")]
    pub follow_viewport_scale: f32,
}

impl CanvasLayer2d {
    pub fn effective_camera_rect(&self, base_cam: [f32; 4]) -> [f32; 4] {
        let sx = self.scale[0].max(0.05);
        let sy = self.scale[1].max(0.05);
        let follow = if self.follow_viewport {
            self.follow_viewport_scale
        } else {
            0.0
        };
        [
            base_cam[0] * follow + self.offset[0],
            base_cam[1] * follow + self.offset[1],
            base_cam[2] / sx,
            base_cam[3] / sy,
        ]
    }
}

/// Deterministic layer ordering matching Godot `CanvasLayer.layer` ascending draw order.
pub fn sort_canvas_layers(layers: &mut [CanvasLayer2d]) {
    layers.sort_by(|a, b| a.layer.cmp(&b.layer).then_with(|| a.id.cmp(&b.id)));
}

/// Serializable config for [`CanvasGroup2dPass`] uniform-alpha offscreen subtree compositing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasGroup2dConfig {
    pub enabled: bool,
    pub modulate: [f32; 4],
}

impl Default for CanvasGroup2dConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            modulate: [1.0, 1.0, 1.0, 1.0],
        }
    }
}

const CANVAS_GROUP_COMPOSITE_SHADER: &str = r#"
@group(0) @binding(0)
var group_tex: texture_2d<f32>;

@group(0) @binding(1)
var group_sampler: sampler;

@group(0) @binding(2)
var<uniform> modulate: vec4<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    let x = f32((vi & 1u) << 2u) - 1.0;
    let y = f32((vi & 2u) << 1u) - 1.0;
    var out: VsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(group_tex, group_sampler, in.uv, 0.0);
    let a = texel.a * modulate.a;
    if a < 0.004 {
        discard;
    }
    return vec4<f32>(texel.rgb * modulate.rgb, a);
}
"#;

/// Offscreen subtree flattener (`Godot CanvasGroup`): renders child draw calls at full opacity
/// into an offscreen buffer, then composites ONCE onto the main framebuffer so overlapping
/// children never produce double-alpha seams.
pub struct CanvasGroup2dPass {
    target: SubViewport2d,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    modulate_buf: wgpu::Buffer,
    bg: wgpu::BindGroup,
}

impl CanvasGroup2dPass {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let target = SubViewport2d::new(gpu, target_format, width.max(1), height.max(1))?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp canvas_group2d"),
            source: wgpu::ShaderSource::Wgsl(CANVAS_GROUP_COMPOSITE_SHADER.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp canvas_group2d bgl"),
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
            label: Some("agp canvas_group2d sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let modulate_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp canvas_group2d mod"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = Self::build_bg(device, &bgl, target.view(), &sampler, &modulate_buf);
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp canvas_group2d pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp canvas_group2d pipeline"),
            layout: Some(&pl),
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
        if let Some(message) = pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "canvas_group2d",
                message,
            });
        }
        Ok(Self {
            target,
            pipeline,
            bgl,
            sampler,
            modulate_buf,
            bg,
        })
    }

    fn build_bg(
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        modulate_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp canvas_group2d bg"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: modulate_buf.as_entire_binding(),
                },
            ],
        })
    }

    /// Ensures offscreen dimensions, clears to transparent `[0, 0, 0, 0]`, and returns the group view.
    pub fn begin_group(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
    ) -> Result<&wgpu::TextureView, RendererError> {
        if self.target.ensure_size(gpu, width.max(1), height.max(1))? {
            self.bg = Self::build_bg(
                gpu.device(),
                &self.bgl,
                self.target.view(),
                &self.sampler,
                &self.modulate_buf,
            );
        }
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp canvas_group2d clear"),
            });
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp canvas_group2d clear pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.target.view(),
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
            });
        }
        gpu.queue().submit([enc.finish()]);
        Ok(self.target.view())
    }

    /// Composites the flattened group buffer onto `dst_view` with uniform `modulate` (`RGBA`).
    pub fn composite_to(
        &self,
        gpu: &GpuDevice,
        dst_view: &wgpu::TextureView,
        modulate: [f32; 4],
    ) {
        let mut bytes = [0u8; 16];
        for (i, f) in modulate.iter().enumerate() {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.modulate_buf, 0, &bytes);
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp canvas_group2d composite"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp canvas_group2d comp pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst_view,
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
            pass.set_bind_group(0, &self.bg, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit([enc.finish()]);
    }
}

/// GPU framebuffer snapshot (`Godot BackBufferCopy`) exposing live screen contents
/// to `CanvasMaterial2D` `@group(1) @binding(2)` (`screen_tex`).
pub struct BackBufferCopy2d {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    copy_count: u64,
}

impl BackBufferCopy2d {
    pub fn new(
        gpu: &GpuDevice,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let (texture, view) = Self::alloc_tex(gpu.device(), format, w, h);
        Self {
            texture,
            view,
            format,
            width: w,
            height: h,
            copy_count: 0,
        }
    }

    fn alloc_tex(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp back_buffer_copy2d"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    /// Copies pixels (either full surface or clamped sub-rect `[x, y, w, h]`) from `src_tex`.
    pub fn copy_from_texture(
        &mut self,
        gpu: &GpuDevice,
        src_tex: &wgpu::Texture,
        width: u32,
        height: u32,
        region_px: Option<[u32; 4]>,
    ) -> Result<&wgpu::TextureView, RendererError> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width != w || self.height != h {
            let (tex, view) = Self::alloc_tex(gpu.device(), self.format, w, h);
            self.texture = tex;
            self.view = view;
            self.width = w;
            self.height = h;
        }
        let (origin, extent) = if let Some([rx, ry, rw, rh]) = region_px {
            let ox = rx.min(w.saturating_sub(1));
            let oy = ry.min(h.saturating_sub(1));
            let cw = rw.min(w - ox).max(1);
            let ch = rh.min(h - oy).max(1);
            (
                wgpu::Origin3d { x: ox, y: oy, z: 0 },
                wgpu::Extent3d {
                    width: cw,
                    height: ch,
                    depth_or_array_layers: 1,
                },
            )
        } else {
            (
                wgpu::Origin3d::ZERO,
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            )
        };
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp back_buffer_copy2d"),
            });
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: src_tex,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            extent,
        );
        gpu.queue().submit([enc.finish()]);
        self.copy_count += 1;
        Ok(&self.view)
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn copy_count(&self) -> u64 {
        self.copy_count
    }
}

/// One GPU-instanced quad in [`MultiMesh2dPipeline`] (grass blade, flower, pebble, firefly tuft).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiMesh2dInstance {
    pub pos: [f32; 2],
    pub size: [f32; 2],
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "default_uv")]
    pub uv_rect: [f32; 4],
    #[serde(default = "default_white4")]
    pub color: [f32; 4],
    #[serde(default)]
    pub wind_phase: f32,
}

const MULTIMESH2D_SHADER: &str = r#"
struct Uniforms {
    camera: mat4x4<f32>,
    wind_cfg: vec4<f32>, // time_sec, gust (<0 for custom sprites), speed, trampler_count
    tramplers: array<vec4<f32>, 8>, // world_x, world_y, radius, strength
    meadow_tone: vec4<f32>, // dry foliage, frost coverage
};

struct MeshInst {
    pos_size: vec4<f32>,  // cx, cy, sx, sy
    rot_phase: vec4<f32>, // rotation, phase, local wind X/Y
    uv_rect: vec4<f32>,   // u0, v0, u1, v1
    color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(0) @binding(1)
var<storage, read> instances: array<MeshInst>;

@group(1) @binding(0)
var mesh_tex: texture_2d<f32>;

@group(1) @binding(1)
var mesh_sampler: sampler;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let m = instances[ii];
    let meadow = uniforms.wind_cfg.y >= 0.0;
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u) / select(1.0, 3.0, meadow));
    // Three strips bend the upper leaves while keeping roots firmly planted.
    let top = 1.0 - corner.y;
    let top_weight = select(top, top * top, meadow);
    let time = uniforms.wind_cfg.x * uniforms.wind_cfg.z;
    let velocity = m.rot_phase.zw;
    var sway = velocity.x * sin(time + m.rot_phase.y) * top_weight;
    var lift = 0.0;
    if meadow {
        let dir = velocity / max(length(velocity), 0.001);
        let along = dot(m.pos_size.xy, dir);
        let phase = time - along * 1.38;
        let gust = 1.0 + uniforms.wind_cfg.y * sin(time * 0.57 - along * 0.63);
        let wave = (0.32 + 0.67 * sin(phase) + 0.20 * sin(time * 2.1 + m.rot_phase.y)) * gust;
        let bend = wave * m.pos_size.w * top_weight;
        sway = velocity.x * bend;
        lift = velocity.y * bend * 0.55 + abs(sway) * 0.12;
    }
    var trample_y = 0.0;
    let tcount = u32(max(uniforms.wind_cfg.w, 0.0) + 0.5);
    for (var ti: u32 = 0u; ti < tcount; ti = ti + 1u) {
        let tr = uniforms.tramplers[ti];
        let diff = m.pos_size.xy - tr.xy;
        let dist = length(diff);
        let rad = max(tr.z, 0.05);
        if dist < rad {
            let push = (1.0 - smoothstep(0.0, rad, dist)) * tr.w * top_weight;
            sway += diff.x / max(dist, rad * 0.18) * push;
            trample_y += push * 0.45;
        }
    }
    let local = vec2<f32>(
        (corner.x - 0.5) * m.pos_size.z + sway,
        (corner.y - 1.0) * m.pos_size.w + min(trample_y, m.pos_size.w * 0.38 * top_weight) + lift,
    );
    let c = cos(m.rot_phase.x);
    let s = sin(m.rot_phase.x);
    let world = m.pos_size.xy + vec2<f32>(local.x * c - local.y * s, local.x * s + local.y * c);

    var out: VsOut;
    out.position = uniforms.camera * vec4<f32>(world, 0.0, 1.0);
    out.uv = mix(m.uv_rect.xy, m.uv_rect.zw, corner);
    out.local = corner;
    out.color = m.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(mesh_tex, mesh_sampler, in.uv, 0.0);
    var col = texel * in.color;
    if col.a < 0.02 {
        discard;
    }
    // Preserve the folds and individual pixel highlights of the original blades.
    if uniforms.meadow_tone.x + uniforms.meadow_tone.y > 0.0 {
        let light = dot(texel.rgb, vec3<f32>(0.22, 0.68, 0.10));
        let straw = mix(vec3<f32>(0.044,0.024,0.021), vec3<f32>(1.0,0.67,0.125),
                        clamp(light*1.27, 0.0, 1.0));
        let snow = mix(vec3<f32>(0.055,0.09,0.13), vec3<f32>(0.92,0.99,1.0),
                       smoothstep(0.05, 0.68, light + (0.56 - in.local.y)*0.37));
        let dry = mix(col.rgb, straw, uniforms.meadow_tone.x);
        col = vec4<f32>(mix(dry, snow, uniforms.meadow_tone.y), col.a);
    }
    return col;
}
"#;

/// Single-draw-call GPU instanced 2D mesh/foliage pipeline (`MAX_MULTIMESH_2D_INSTANCES = 32768`).
pub struct MultiMesh2dPipeline {
    /// Dry-grass and frost weights, in [0,1]. Only affects procedural meadows.
    pub meadow_tone: [f32; 2],
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    inst_buf: wgpu::Buffer,
    global_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    _fallback_tex: wgpu::Texture,
    fallback_bg: wgpu::BindGroup,
    capacity: usize,
}

impl MultiMesh2dPipeline {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let capacity = MAX_MULTIMESH_2D_INSTANCES;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp multimesh2d"),
            source: wgpu::ShaderSource::Wgsl(MULTIMESH2D_SHADER.into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp multimesh2d uniforms"),
            size: 224,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp multimesh2d instances"),
            size: (capacity * MULTIMESH_INSTANCE_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let global_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp multimesh2d global bgl"),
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
            label: Some("agp multimesh2d tex bgl"),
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
            ],
        });
        let global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp multimesh2d global bg"),
            layout: &global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: inst_buf.as_entire_binding(),
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp multimesh2d sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let atlas_size = wgpu::Extent3d {
            width: meadow::WIDTH as u32,
            height: meadow::HEIGHT as u32,
            depth_or_array_layers: 1,
        };
        let fallback_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp multimesh2d fallback"),
            size: atlas_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &fallback_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &meadow::atlas(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas_size.width * 4),
                rows_per_image: Some(atlas_size.height),
            },
            atlas_size,
        );
        let fb_view = fallback_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let fallback_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp multimesh2d fb bg"),
            layout: &tex_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&fb_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp multimesh2d pl"),
            bind_group_layouts: &[&global_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp multimesh2d pipeline"),
            layout: Some(&pl),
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
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
                stage: "multimesh2d",
                message,
            });
        }
        Ok(Self {
            pipeline,
            uniform_buf,
            inst_buf,
            global_bg,
            tex_bgl,
            sampler,
            _fallback_tex: fallback_tex,
            fallback_bg,
            meadow_tone: [0.; 2],
            capacity,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        wind_strength: f32,
        wind_speed: f32,
        instances: &[MultiMesh2dInstance],
        store: Option<&SpriteStore>,
        texture_key: Option<&str>,
    ) -> Result<usize, RendererError> {
        self.render_interactive(
            gpu,
            target_view,
            cam_rect,
            time_sec,
            wind_strength,
            wind_speed,
            instances,
            store,
            texture_key,
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_interactive(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        wind_strength: f32,
        wind_speed: f32,
        instances: &[MultiMesh2dInstance],
        store: Option<&SpriteStore>,
        texture_key: Option<&str>,
        tramplers: &[[f32; 4]],
    ) -> Result<usize, RendererError> {
        self.render_batch(
            gpu, target_view, cam_rect, time_sec, wind_strength, wind_speed,
            instances, store, texture_key, tramplers, None,
        )
    }

    /// Instances already contain the selected species UVs in the meadow atlas.
    #[allow(clippy::too_many_arguments)]
    pub fn render_meadow(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        wind: &Wind2d,
        instances: &[MultiMesh2dInstance],
        tramplers: &[[f32; 4]],
    ) -> Result<usize, RendererError> {
        // A broad brush at overview zoom can fill several instance buffers.
        // Keep the original draw order instead of dropping the front rows.
        let mut count = 0;
        for batch in instances.chunks(self.capacity) {
            count += self.render_batch(
                gpu, target_view, cam_rect, time_sec, wind.strength, wind.speed,
                batch, None, None, tramplers, Some(wind),
            )?;
        }
        Ok(count)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_batch(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        time_sec: f32,
        wind_strength: f32,
        wind_speed: f32,
        instances: &[MultiMesh2dInstance],
        store: Option<&SpriteStore>,
        texture_key: Option<&str>,
        tramplers: &[[f32; 4]],
        wind: Option<&Wind2d>,
    ) -> Result<usize, RendererError> {
        if instances.is_empty() {
            return Ok(0);
        }
        let [left, top, cw, ch] = cam_rect;
        let w = cw.max(1e-4);
        let h = ch.max(1e-4);
        let right = left + w;
        let bottom = top + h;
        let visible: Vec<&MultiMesh2dInstance> = instances
            .iter()
            .filter(|inst| {
                let cull_margin = inst.size[1].max(2.0);
                inst.pos[0] >= left - cull_margin
                    && inst.pos[0] <= right + cull_margin
                    && inst.pos[1] >= top - cull_margin
                    && inst.pos[1] <= bottom + cull_margin
            })
            .take(self.capacity)
            .collect();
        let draw_count = visible.len();
        if draw_count == 0 {
            return Ok(0);
        }

        let meadow = store.is_none() || texture_key.is_none();
        let gust = if meadow {
            wind.map_or(0.0, |w| w.gust.clamp(0.0, 1.0))
        } else {
            -1.0
        };
        let tcount = tramplers.len().min(8);
        let mut u_floats = Vec::with_capacity(56);
        u_floats.extend_from_slice(&[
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
            gust,
            wind_speed,
            tcount as f32,
        ]);
        for i in 0..8 {
            u_floats.extend_from_slice(&tramplers.get(i).copied().unwrap_or([0.0; 4]));
        }
        let [dry, frost] = if wind.is_some() { self.meadow_tone } else { [0.; 2] };
        u_floats.extend_from_slice(&[dry.clamp(0., 1.), frost.clamp(0., 1.), 0., 0.]);
        let mut ubytes = [0u8; 224];
        for (i, f) in u_floats.iter().enumerate() {
            ubytes[i * 4..i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.uniform_buf, 0, &ubytes);

        let mut ibytes = Vec::with_capacity(draw_count * MULTIMESH_INSTANCE_STRIDE);
        for inst in &visible {
            let uv = if meadow && wind.is_none() {
                meadow::tuft_uv(inst.pos, 0, inst.uv_rect)
            } else {
                inst.uv_rect
            };
            let [wx, wy] = wind.map_or([wind_strength, 0.0], |w| w.velocity_at(inst.pos));
            for f in [
                inst.pos[0],
                inst.pos[1],
                inst.size[0],
                inst.size[1],
                inst.rotation,
                inst.wind_phase,
                wx,
                wy,
                uv[0],
                uv[1],
                uv[2],
                uv[3],
                inst.color[0],
                inst.color[1],
                inst.color[2],
                inst.color[3],
            ] {
                ibytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
        gpu.queue().write_buffer(&self.inst_buf, 0, &ibytes);

        let custom_bg = match (store, texture_key) {
            (Some(s), Some(k)) => {
                let tex = s
                    .get(k)
                    .ok_or_else(|| RendererError::ReportIo(format!("unknown multimesh texture {k:?}")))?;
                Some(gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("agp multimesh2d custom tex bg"),
                    layout: &self.tex_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&tex.view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                }))
            }
            _ => None,
        };
        let tex_bg = custom_bg.as_ref().unwrap_or(&self.fallback_bg);

        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp multimesh2d draw"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp multimesh2d pass"),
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
            pass.set_bind_group(1, tex_bg, &[]);
            pass.draw(0..if meadow { 8 } else { 4 }, 0..draw_count as u32);
        }
        gpu.queue().submit([enc.finish()]);
        Ok(draw_count)
    }
}

/// Deterministically scatters instanced grass/flower quads across `[min..max]` for runtime & Studio brush.
pub fn scatter_foliage_grid(
    min: [f32; 2],
    max: [f32; 2],
    count: usize,
    seed: u64,
    color_jitter: f32,
) -> Vec<MultiMesh2dInstance> {
    let x0 = min[0].min(max[0]);
    let y0 = min[1].min(max[1]);
    let w = (max[0] - min[0]).abs().max(0.25);
    let h = (max[1] - min[1]).abs().max(0.25);
    let mut state = seed.max(1) ^ 0x9E37_79B9_7F4A_7C15;
    let mut next_u01 = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 40) as f32) / 16777215.0
    };
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let u = next_u01();
        let v = next_u01();
        let jit = (next_u01() * 2.0 - 1.0) * color_jitter.clamp(0.0, 0.35);
        let pos = [x0 + u * w, y0 + v * h];
        // Vary height in patches and taper the perimeter of the brush.
        let edge = (u.min(1.0 - u) * w).min(v.min(1.0 - v) * h);
        let patch = (pos[0] * 2.7 + pos[1]).sin() * (pos[1] * 3.1).sin();
        let scale = (0.82 + next_u01() * 0.47 + patch * 0.18) * (0.68 + edge.min(0.64) * 0.5);
        out.push(MultiMesh2dInstance {
            pos,
            size: [0.88 * scale, 0.90 * scale],
            rotation: (next_u01() - 0.5) * 0.10,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color: [0.94 + 1.4 * jit, 0.96 + jit, 0.91 - jit, 1.0],
            wind_phase: next_u01() * std::f32::consts::TAU,
        });
    }
    out.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render2d::canvas_material2d::{CanvasMaterial2D, CanvasMaterialCmd, CanvasMaterialPreset};
    use crate::render2d::primitives2d::{Polygon2d, Vector2dPipeline};
    use crate::render2d::sprite_fx::SpriteBlendMode;
    use crate::renderer::{capture::capture_png, sprite::SpriteStore, target::OffscreenTarget};

    #[test]
    fn canvas_layer_sorting_and_parallax_camera_rect() {
        let mut layers = vec![
            CanvasLayer2d {
                id: "hud".into(),
                layer: 10,
                offset: [0.0, 0.0],
                scale: [1.0, 1.0],
                follow_viewport: false,
                follow_viewport_scale: 0.0,
            },
            CanvasLayer2d {
                id: "sky".into(),
                layer: -2,
                offset: [1.0, 0.0],
                scale: [2.0, 2.0],
                follow_viewport: true,
                follow_viewport_scale: 0.25,
            },
        ];
        sort_canvas_layers(&mut layers);
        assert_eq!(layers[0].id, "sky");
        assert_eq!(layers[1].id, "hud");
        assert_eq!(layers[0].effective_camera_rect([8.0, 4.0, 10.0, 6.0]), [3.0, 1.0, 5.0, 3.0]);
        assert_eq!(layers[1].effective_camera_rect([8.0, 4.0, 10.0, 6.0]), [0.0, 0.0, 10.0, 6.0]);
    }

    #[test]
    fn canvas_group_composites_overlapping_shapes_at_uniform_alpha() {
        let gpu = GpuDevice::new().expect("gpu");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let vp = Vector2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
        let mut grp = CanvasGroup2dPass::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();

        // Clear main target to dark blue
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

        // Render two overlapping solid white boxes inside CanvasGroup at 50% opacity
        let gview = grp.begin_group(&gpu, 64, 64).unwrap();
        let p1 = Polygon2d {
            points: vec![[0.5, 0.5], [2.5, 0.5], [2.5, 2.5], [0.5, 2.5]],
            fill_color: [1.0, 1.0, 1.0, 1.0],
            outline_width: 0.0,
            outline_color: [1.0; 4],
        };
        let p2 = Polygon2d {
            points: vec![[1.5, 1.5], [3.5, 1.5], [3.5, 3.5], [1.5, 3.5]],
            fill_color: [1.0, 1.0, 1.0, 1.0],
            outline_width: 0.0,
            outline_color: [1.0; 4],
        };
        vp.render(&gpu, gview, [0.0, 0.0, 4.0, 4.0], &[], &[p1, p2], &[]);
        grp.composite_to(&gpu, target.view(), [1.0, 1.0, 1.0, 0.5]);

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let single_px = im.get_pixel(16, 16)[0]; // inside p1 only
        let overlap_px = im.get_pixel(32, 32)[0]; // inside p1 ^ p2 overlap
        assert!(single_px > 90 && overlap_px > 90, "expected visible group pixels: {single_px} {overlap_px}");
        assert!(
            (single_px as i32 - overlap_px as i32).abs() <= 4,
            "CanvasGroup overlap must have uniform alpha without seam: single={single_px}, overlap={overlap_px}"
        );
    }

    #[test]
    fn back_buffer_copy_captures_live_screen_pixels_for_refraction() {
        let gpu = GpuDevice::new().expect("gpu");
        let scene = SubViewport2d::new(&gpu, OffscreenTarget::FORMAT, 64, 64).unwrap();
        let out = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let vp = Vector2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
        let mut store = SpriteStore::default();
        let white_img = crate::assets::ImageData {
            width: 4,
            height: 4,
            rgba: vec![255u8; 4 * 4 * 4],
            source_sha256: "white4x4".into(),
        };
        store.get_or_upload(&gpu, "white", &white_img).unwrap();

        // Draw high-contrast red stripe on left half, cyan on right half
        let left_half = Polygon2d {
            points: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 4.0], [0.0, 4.0]],
            fill_color: [1.0, 0.0, 0.0, 1.0],
            outline_width: 0.0,
            outline_color: [0.0; 4],
        };
        let right_half = Polygon2d {
            points: vec![[2.0, 0.0], [4.0, 0.0], [4.0, 4.0], [2.0, 4.0]],
            fill_color: [0.0, 0.95, 1.0, 1.0],
            outline_width: 0.0,
            outline_color: [0.0; 4],
        };
        vp.render(&gpu, scene.view(), [0.0, 0.0, 4.0, 4.0], &[], &[left_half, right_half], &[]);

        let mut bbc = BackBufferCopy2d::new(&gpu, OffscreenTarget::FORMAT, 64, 64);
        bbc.copy_from_texture(&gpu, scene.texture(), 64, 64, None).unwrap();
        assert_eq!(bbc.copy_count(), 1);

        let refract = CanvasMaterial2D::compile(
            &gpu,
            OffscreenTarget::FORMAT,
            CanvasMaterialPreset::ScreenRefraction.wgsl_snippet(),
            SpriteBlendMode::Alpha,
        )
        .unwrap();
        let mut cmd = CanvasMaterialCmd::new([2.0, 2.0], [2.5, 2.5], [0.0, 0.0, 1.0, 1.0], "white");
        cmd.params[0] = [0.12, 14.0, 2.0, 0.0];
        cmd.params[1] = [0.6, 0.9, 1.0, 0.05];
        refract
            .render_with(&gpu, out.view(), [0.0, 0.0, 4.0, 4.0], 0.4, &[cmd], &store, Some(bbc.view()))
            .unwrap();

        let (png, _) = capture_png(&gpu, &out).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let red_lit = im.pixels().filter(|p| p[0] > 160 && p[2] < 130).count();
        let cyan_lit = im.pixels().filter(|p| p[2] > 160 && p[0] < 120).count();
        assert!(red_lit > 30 && cyan_lit > 30, "expected refracted red & cyan bg pixels, got {red_lit}, {cyan_lit}");
    }

    #[test]
    fn multimesh2d_renders_2048_instanced_blades_in_single_draw() {
        let gpu = GpuDevice::new().expect("gpu");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let mm = MultiMesh2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
        let mut instances = Vec::with_capacity(2048);
        for i in 0..2048usize {
            let x = (i % 64) as f32 * 0.15 + 0.1;
            let y = (i / 64) as f32 * 0.28 + 0.3;
            instances.push(MultiMesh2dInstance {
                pos: [x, y],
                size: [0.22, 0.36],
                rotation: 0.0,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
                color: [0.28, 0.86, 0.36, 1.0],
                wind_phase: i as f32 * 0.25,
            });
        }
        let drawn = mm
            .render(&gpu, target.view(), [0.0, 0.0, 10.0, 10.0], 0.7, 0.08, 3.0, &instances, None, None)
            .unwrap();
        assert_eq!(drawn, 2048);
        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let green = im.pixels().filter(|p| p[1] > 100).count();
        assert!(green > 200, "expected >=200 grass pixels from 2048 instances, got {green}");

        let culled = mm
            .render_interactive(
                &gpu,
                target.view(),
                [50.0, 50.0, 10.0, 10.0],
                0.7,
                0.08,
                3.0,
                &instances,
                None,
                None,
                &[[2.0, 2.0, 1.2, 0.5]],
            )
            .unwrap();
        assert_eq!(culled, 0, "expected frustum cull to skip out-of-view foliage");
    }
}
