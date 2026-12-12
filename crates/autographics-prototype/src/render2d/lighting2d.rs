//! 2D day/night `CanvasModulate` + offscreen linear `PointLight2d` lightmap
//! and multiply-blend scene compositor.

use serde::{Deserialize, Serialize};

use crate::renderer::{error::RendererError, GpuDevice};

pub const DEFAULT_MAX_LIGHTS_2D: usize = 256;
const LIGHT_INSTANCE_STRIDE: usize = 64; // 4 x vec4<f32>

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
        let t = t_01.rem_euclid(1.0);
        const KEYS: [(f32, [f32; 3]); 5] = [
            (0.00, [0.18, 0.22, 0.38]), // midnight cool blue
            (0.25, [0.82, 0.72, 0.68]), // dawn warm rose
            (0.50, [1.00, 0.99, 0.96]), // bright noon
            (0.78, [0.42, 0.44, 0.68]), // dusk twilight
            (1.00, [0.18, 0.22, 0.38]), // wrap to midnight
        ];
        for win in KEYS.windows(2) {
            let (t0, c0) = win[0];
            let (t1, c1) = win[1];
            if t >= t0 && t <= t1 {
                let u = ((t - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
                return Self {
                    enabled: true,
                    ambient: [
                        c0[0] + (c1[0] - c0[0]) * u,
                        c0[1] + (c1[1] - c0[1]) * u,
                        c0[2] + (c1[2] - c0[2]) * u,
                    ],
                };
            }
        }
        Self {
            enabled: true,
            ambient: [1.0, 1.0, 1.0],
        }
    }
}

/// 2D radial point light or directional cone spotlight accumulated into [`Lighting2dPass`].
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
}

fn default_intensity() -> f32 {
    1.0
}

fn default_falloff() -> f32 {
    1.6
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
        }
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
        let radial = (1.0 - dist / self.radius).clamp(0.0, 1.0).powf(self.falloff.max(0.1));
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

/// Evaluates clamped final RGB light multiplier (`ambient + sum(lights)`) at a world point.
pub fn evaluate_light_at(ambient: [f32; 3], lights: &[PointLight2d], point: [f32; 2]) -> [f32; 3] {
    let mut acc = ambient;
    for l in lights {
        let c = l.contribution_at(point);
        acc[0] += c[0];
        acc[1] += c[1];
        acc[2] += c[2];
    }
    [
        acc[0].clamp(0.0, 1.0),
        acc[1].clamp(0.0, 1.0),
        acc[2].clamp(0.0, 1.0),
    ]
}

const LIGHT_SHADER: &str = r#"
@group(0) @binding(0)
var<uniform> camera: mat4x4<f32>;

struct LightInst {
    pos_rad: vec4<f32>,   // x, y, radius, falloff
    color_int: vec4<f32>, // r, g, b, intensity
    cone: vec4<f32>,      // dir_x, dir_y, cos_half_angle, has_cone
    pad: vec4<f32>,
};

@group(0) @binding(1)
var<storage, read> lights: array<LightInst>;

struct LightOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) falloff_int: vec2<f32>,
    @location(2) color: vec3<f32>,
    @location(3) cone: vec4<f32>,
};

@vertex
fn vs_light(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> LightOut {
    let l = lights[ii];
    let corner = vec2<f32>(
        f32((vi << 1u) & 2u),
        f32(vi & 2u),
    ) - vec2<f32>(1.0, 1.0);
    let world = vec3<f32>(l.pos_rad.xy + corner * l.pos_rad.z, 0.0);
    var out: LightOut;
    out.position = camera * vec4<f32>(world, 1.0);
    out.local = corner;
    out.falloff_int = vec2<f32>(max(l.pos_rad.w, 0.1), max(l.color_int.w, 0.0));
    out.color = l.color_int.xyz;
    out.cone = l.cone;
    return out;
}

@fragment
fn fs_light(in: LightOut) -> @location(0) vec4<f32> {
    let d = length(in.local);
    if d >= 1.0 {
        discard;
    }
    var atten = pow(clamp(1.0 - d, 0.0, 1.0), in.falloff_int.x) * in.falloff_int.y;
    if in.cone.w > 0.5 && d > 1e-4 {
        let dir = normalize(in.local);
        let c = dot(dir, in.cone.xy);
        if c < in.cone.z {
            atten = 0.0;
        } else {
            atten = atten * clamp((c - in.cone.z) / max(1.0 - in.cone.z, 1e-3), 0.0, 1.0);
        }
    }
    return vec4<f32>(in.color * atten, 1.0);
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

/// Offscreen lightmap renderer and multiply compositor for 2D scenes.
pub struct Lighting2dPass {
    light_pipeline: wgpu::RenderPipeline,
    multiply_pipeline: wgpu::RenderPipeline,
    fade_pipeline: wgpu::RenderPipeline,
    camera_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    fade_buf: wgpu::Buffer,
    light_bg: wgpu::BindGroup,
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
        let comp_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp light2d comp pl"),
            bind_group_layouts: &[&composite_bgl],
            push_constant_ranges: &[],
        });

        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let light_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp light2d accum"),
            layout: Some(&light_pl_layout),
            vertex: wgpu::VertexState {
                module: &light_shader,
                entry_point: Some("vs_light"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &light_shader,
                entry_point: Some("fs_light"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::OVER,
                    }),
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
            multiply_pipeline,
            fade_pipeline,
            camera_buf,
            instance_buf,
            fade_buf,
            light_bg,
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
        cam_rect: [f32; 4], // [left, top, width, height]
        modulate: &CanvasModulate,
        lights: &[PointLight2d],
        fade: Option<([f32; 3], f32)>,
    ) -> Result<(), RendererError> {
        let queue = gpu.queue();
        let device = gpu.device();

        if modulate.enabled || !lights.is_empty() {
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

            let count = lights.len().min(self.capacity);
            let mut lbytes = Vec::with_capacity(count * LIGHT_INSTANCE_STRIDE);
            for l in lights.iter().take(count) {
                let (cx, cy, ccos, has_cone) = if let Some(d) = l.cone_dir {
                    let len = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-5);
                    (d[0] / len, d[1] / len, l.cone_cos_half_angle, 1.0)
                } else {
                    (1.0, 0.0, 0.0, 0.0)
                };
                for f in [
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
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ] {
                    lbytes.extend_from_slice(&f.to_ne_bytes());
                }
            }
            if !lbytes.is_empty() {
                queue.write_buffer(&self.instance_buf, 0, &lbytes);
            }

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
                if count > 0 {
                    lpass.set_pipeline(&self.light_pipeline);
                    lpass.set_bind_group(0, &self.light_bg, &[]);
                    lpass.draw(0..4, 0..count as u32);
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
