//! GPU InstancedMesh pipeline (`age3d.procedural-instancing.v1`, PLAN-163 T-04).

use crate::renderer::error::RendererError;
use crate::renderer::UploadCounters;
use glam::Mat4;

use super::pipeline::{LightDef, MeshStore, Render3dStats};

pub const MAX_INSTANCED_BATCH: usize = 16_384;
pub const MAX_SURFACE_INSTANCES: usize = 65_536;
const INSTANCE_STRIDE_BYTES: usize = 80; // mat4x4<f32> (64) + vec4<f32> (16)

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstancingError {
    Invalid(&'static str),
    Budget(&'static str),
    MissingMesh(String),
}

impl std::fmt::Display for InstancingError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(msg) => write!(out, "invalid instancing input: {msg}"),
            Self::Budget(msg) => write!(out, "instancing budget exceeded: {msg}"),
            Self::MissingMesh(key) => write!(out, "missing mesh in store: {key}"),
        }
    }
}

impl std::error::Error for InstancingError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstancedItem {
    pub model: Mat4,
    pub color: [f32; 4],
}

impl InstancedItem {
    pub fn admit(model: Mat4, color: [f32; 4]) -> Result<Self, InstancingError> {
        if !model.to_cols_array().into_iter().all(f32::is_finite) {
            return Err(InstancingError::Invalid("instance model matrix must be finite"));
        }
        if !color.into_iter().all(f32::is_finite) {
            return Err(InstancingError::Invalid("instance color must be finite"));
        }
        if !(0.0..=1.0).contains(&color[3]) {
            return Err(InstancingError::Invalid("instance alpha must be in [0, 1]"));
        }
        Ok(Self { model, color })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstancedBatch {
    pub mesh: (String, String),
    pub items: Vec<InstancedItem>,
}

impl InstancedBatch {
    pub fn admit(mesh: (String, String), items: Vec<InstancedItem>) -> Result<Self, InstancingError> {
        if items.is_empty() {
            return Err(InstancingError::Invalid("instanced batch cannot be empty"));
        }
        if items.len() > MAX_INSTANCED_BATCH {
            return Err(InstancingError::Budget("instanced batch exceeds 16384 instances"));
        }
        Ok(Self { mesh, items })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstancedFrame {
    pub batches: Vec<InstancedBatch>,
    pub total_instances: usize,
}

impl InstancedFrame {
    pub fn admit(batches: Vec<InstancedBatch>) -> Result<Self, InstancingError> {
        let mut total = 0usize;
        for batch in &batches {
            if batch.items.is_empty() {
                return Err(InstancingError::Invalid("instanced batch cannot be empty"));
            }
            if batch.items.len() > MAX_INSTANCED_BATCH {
                return Err(InstancingError::Budget("instanced batch exceeds 16384 instances"));
            }
            total = total
                .checked_add(batch.items.len())
                .filter(|n| *n <= MAX_SURFACE_INSTANCES)
                .ok_or(InstancingError::Budget("surface instances exceed 65536"))?;
        }
        Ok(Self {
            batches,
            total_instances: total,
        })
    }
}

pub(super) struct InstancedGpu {
    pipelines: [wgpu::RenderPipeline; 4],
    scene_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    camera_buf: wgpu::Buffer,
    light_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    instance_capacity: usize,
}

impl InstancedGpu {
    pub(super) fn new(
        device: &wgpu::Device,
        target: wgpu::TextureFormat,
        texture_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d instancing"),
            source: wgpu::ShaderSource::Wgsl(include_str!("instancing.wgsl").into()),
        });
        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d instancing camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d instancing light"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_cap = 1024usize;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d instancing storage"),
            size: (initial_cap * INSTANCE_STRIDE_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d instancing bgl"),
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
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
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
        let bind_group = make_bind_group(device, &scene_layout, &camera_buf, &light_buf, &instance_buf);

        let plain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d instancing plain layout"),
            bind_group_layouts: &[&scene_layout],
            push_constant_ranges: &[],
        });
        let textured_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d instancing textured layout"),
            bind_group_layouts: &[&scene_layout, texture_layout],
            push_constant_ranges: &[],
        });
        let attrs = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 40,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x2,
            },
        ];
        let targets = [Some(wgpu::ColorTargetState {
            format: target,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipelines = std::array::from_fn(|kind| {
            let textured = kind >= 2;
            let double_sided = kind % 2 == 1;
            crate::renderer::record_pipeline_creation();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("agp3d instancing pipeline"),
                layout: Some(if textured { &textured_layout } else { &plain_layout }),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(if textured { "vs_textured" } else { "vs_plain" }),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: if textured { 48 } else { 40 },
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: if textured { &attrs[..4] } else { &attrs[..3] },
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if textured { "fs_textured" } else { "fs_plain" }),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: if double_sided { None } else { Some(wgpu::Face::Back) },
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        });
        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "instancing",
                message,
            });
        }
        Ok(Self {
            pipelines,
            scene_layout,
            bind_group,
            camera_buf,
            light_buf,
            instance_buf,
            instance_capacity: initial_cap,
        })
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        self.camera_buf.size() + self.light_buf.size() + self.instance_buf.size()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        clear: [f32; 4],
        camera_vp: &Mat4,
        light: &LightDef,
        ambient: [f32; 3],
        store: &MeshStore,
        frame: &InstancedFrame,
        uploads: &UploadCounters,
    ) -> Result<Render3dStats, InstancingError> {
        let mut resolved = Vec::with_capacity(frame.batches.len());
        let mut first = 0u32;
        for batch in &frame.batches {
            let Some(mesh) = store.get(&batch.mesh.0, &batch.mesh.1) else {
                return Err(InstancingError::MissingMesh(format!(
                    "{}:{}",
                    batch.mesh.0, batch.mesh.1
                )));
            };
            let count = batch.items.len() as u32;
            resolved.push((mesh, first, count));
            first += count;
        }

        let total = first as usize;
        if total > MAX_SURFACE_INSTANCES {
            return Err(InstancingError::Budget("surface instances exceed 65536"));
        }

        if total > self.instance_capacity {
            let next_cap = total.next_power_of_two().min(MAX_SURFACE_INSTANCES);
            self.instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("agp3d instancing storage"),
                size: (next_cap * INSTANCE_STRIDE_BYTES) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.bind_group = make_bind_group(
                device,
                &self.scene_layout,
                &self.camera_buf,
                &self.light_buf,
                &self.instance_buf,
            );
            self.instance_capacity = next_cap;
        }

        let cam_arr = camera_vp.to_cols_array();
        let cam_bytes: [u8; 64] = unsafe { std::mem::transmute(cam_arr) };
        queue.write_buffer(&self.camera_buf, 0, &cam_bytes);
        uploads.record(64);

        let dir = light.dir_to_light.normalize_or_zero();
        let light_words = [
            dir.x,
            dir.y,
            dir.z,
            0.0,
            light.color[0],
            light.color[1],
            light.color[2],
            light.energy,
            ambient[0],
            ambient[1],
            ambient[2],
            1.0,
        ];
        let light_bytes: [u8; 48] = unsafe { std::mem::transmute(light_words) };
        queue.write_buffer(&self.light_buf, 0, &light_bytes);
        uploads.record(48);

        if total > 0 {
            let mut inst_bytes = Vec::with_capacity(total * INSTANCE_STRIDE_BYTES);
            for batch in &frame.batches {
                for item in &batch.items {
                    let cols = item.model.to_cols_array();
                    let col_bytes: [u8; 64] = unsafe { std::mem::transmute(cols) };
                    let color_bytes: [u8; 16] = unsafe { std::mem::transmute(item.color) };
                    inst_bytes.extend_from_slice(&col_bytes);
                    inst_bytes.extend_from_slice(&color_bytes);
                }
            }
            queue.write_buffer(&self.instance_buf, 0, &inst_bytes);
            uploads.record(inst_bytes.len() as u64);
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp3d instancing frame"),
        });
        let mut draw_calls = 0u32;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d instancing pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0] as f64,
                            g: clear[1] as f64,
                            b: clear[2] as f64,
                            a: clear[3] as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            for (mesh, first, count) in resolved {
                let kind = usize::from(mesh.texture_bind_group.is_some()) * 2
                    + usize::from(mesh.double_sided);
                pass.set_pipeline(&self.pipelines[kind]);
                if let Some(tex_bg) = &mesh.texture_bind_group {
                    pass.set_bind_group(1, tex_bg, &[]);
                }
                pass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
                pass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
                pass.draw_indexed(0..mesh.index_count, 0, first..first + count);
                draw_calls += 1;
            }
        }
        queue.submit([encoder.finish()]);
        Ok(Render3dStats {
            draw_calls,
            instances: total as u32,
            active_particles: 0,
            shadow_enabled: false,
        })
    }
}

fn make_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    camera_buf: &wgpu::Buffer,
    light_buf: &wgpu::Buffer,
    instance_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("agp3d instancing bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: light_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: instance_buf.as_entire_binding(),
            },
        ],
    })
}
