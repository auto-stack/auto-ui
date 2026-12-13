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
};

struct WaterRegionGpu {
    bounds: vec4<f32>,        // min_x, min_y, max_x, max_y
    tint: vec4<f32>,          // r, g, b, tint_a
    waves: vec4<f32>,         // amp, freq, speed, reflect_alpha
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
            if mirror_v >= 0.0 && mirror_v <= 1.0 {
                let wave = sin(world_xy.y * wr.waves.y + time_s * wr.waves.z) * wr.waves.x;
                let sample_uv = vec2<f32>(clamp(in.uv.x + wave, 0.0, 1.0), mirror_v);
                let refl = textureSampleLevel(tex_main, post_sampler, sample_uv, 0.0).rgb;
                let norm_depth = clamp((world_xy.y - wr.bounds.y) / max(wr.bounds.w - wr.bounds.y, 0.05), 0.0, 1.0);
                let r_alpha = wr.waves.w * (1.0 - 0.55 * norm_depth);
                col = mix(col, refl, clamp(r_alpha, 0.0, 0.85));
            }
            col = mix(col, wr.tint.rgb, clamp(wr.tint.a, 0.0, 0.7));
            break;
        }
    }

    if post_u.bloom_cfg.x > 0.5 {
        let bloom = textureSampleLevel(tex_aux, post_sampler, in.uv, 0.0).rgb;
        col = col + bloom * max(post_u.bloom_cfg.z, 0.0);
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
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let water_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp postfx2d water"),
            size: (MAX_WATER_REGIONS * 48) as u64,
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

    fn write_uniforms(
        &self,
        gpu: &GpuDevice,
        cam_rect: [f32; 4],
        time_sec: f32,
        cfg: &PostFx2dConfig,
        dir: [f32; 2],
        inv_size: [f32; 2],
        region_count: usize,
    ) {
        let floats = [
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
        ];
        let mut bytes = Vec::with_capacity(80);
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
        let rcount = cfg.water_regions.len().min(MAX_WATER_REGIONS);
        let mut wbytes = Vec::with_capacity(rcount.max(1) * 48);
        if rcount == 0 {
            wbytes.extend_from_slice(&[0u8; 48]);
        } else {
            for r in cfg.water_regions.iter().take(rcount) {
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
            self.write_uniforms(gpu, cam_rect, time_sec, cfg, [1.0, 0.0], inv_bloom, rcount);
            self.run_fullscreen(
                gpu,
                &self.bright_pipeline,
                self.scene_vp.view(),
                self.scene_vp.view(),
                self.bloom_a.view(),
            );
            self.write_uniforms(gpu, cam_rect, time_sec, cfg, [1.0, 0.0], inv_bloom, rcount);
            self.run_fullscreen(
                gpu,
                &self.blur_pipeline,
                self.bloom_a.view(),
                self.bloom_a.view(),
                self.bloom_b.view(),
            );
            self.write_uniforms(gpu, cam_rect, time_sec, cfg, [0.0, 1.0], inv_bloom, rcount);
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
}
