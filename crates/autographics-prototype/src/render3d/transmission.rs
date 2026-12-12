//! W3-3 Physical Transmission Material (`ior`, `transmission`, `thickness`,
//! `roughness`, chromatic `dispersion`, Beer-Lambert absorption) sampled from HDR backdrop.

use std::collections::HashMap;

use glam::Mat4;

use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;
use super::pipeline::GpuMesh;
use super::postfx::HDR_FORMAT;

pub const MAX_TRANSMISSION_SURFACES: usize = 32;
const UNIFORM_BYTES: u64 = 208; // 2*64 + 5*16

#[derive(Debug, Clone, PartialEq)]
pub struct TransmissionSpec {
    pub id: String,
    pub mesh: (String, String),
    pub model: Mat4,
    pub ior: f32,
    pub transmission: f32,
    pub thickness: f32,
    pub roughness: f32,
    pub dispersion: f32,
    pub attenuation_color: [f32; 3],
    pub color: [f32; 3],
    pub double_sided: bool,
}

impl TransmissionSpec {
    pub fn validate(&self) -> Result<(), LightingEnvError> {
        if !self.model.to_cols_array().into_iter().all(f32::is_finite)
            || ![self.ior, self.transmission, self.thickness, self.roughness, self.dispersion]
                .into_iter()
                .chain(self.attenuation_color)
                .chain(self.color)
                .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("transmissionMaterial3d must be finite"));
        }
        Ok(())
    }
}

struct SurfaceSlot {
    uniform_buf: wgpu::Buffer,
    bind_group: Option<wgpu::BindGroup>,
    bg_gen: u64,
}

pub struct TransmissionGpu {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    pipelines: HashMap<(bool, bool), wgpu::RenderPipeline>,
    bg_copy_tex: Option<wgpu::Texture>,
    bg_copy_view: Option<wgpu::TextureView>,
    bg_copy_size: (u32, u32),
    bg_gen: u64,
    slots: HashMap<String, SurfaceSlot>,
}

impl TransmissionGpu {
    pub fn new(device: &wgpu::Device) -> Result<Self, LightingEnvError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d transmission"),
            source: wgpu::ShaderSource::Wgsl(include_str!("transmission.wgsl").into()),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d transmission backdrop"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d transmission bgl"),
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d transmission layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(LightingEnvError::Shader(format!("transmission setup failed: {msg}")));
        }
        Ok(Self {
            layout,
            pipeline_layout,
            shader,
            sampler,
            pipelines: HashMap::new(),
            bg_copy_tex: None,
            bg_copy_view: None,
            bg_copy_size: (0, 0),
            bg_gen: 0,
            slots: HashMap::new(),
        })
    }

    pub fn ensure_backdrop(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.bg_copy_size != (w, h) || self.bg_copy_tex.is_none() {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("agp3d transmission backdrop"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.bg_copy_tex = Some(tex);
            self.bg_copy_view = Some(view);
            self.bg_copy_size = (w, h);
            self.bg_gen = self.bg_gen.saturating_add(1);
        }
    }

    pub fn copy_backdrop(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        src_hdr_tex: &wgpu::Texture,
        width: u32,
        height: u32,
    ) {
        if let Some(dst) = &self.bg_copy_tex {
            encoder.copy_texture_to_texture(
                src_hdr_tex.as_image_copy(),
                dst.as_image_copy(),
                wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn ensure_pipeline(
        &mut self,
        device: &wgpu::Device,
        has_uv: bool,
        double_sided: bool,
    ) -> Result<(), LightingEnvError> {
        let key = (has_uv, double_sided);
        if self.pipelines.contains_key(&key) {
            return Ok(());
        }
        let attrs = [
            wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x3 },
            wgpu::VertexAttribute { offset: 12, shader_location: 1, format: wgpu::VertexFormat::Float32x3 },
            wgpu::VertexAttribute { offset: 24, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 40, shader_location: 3, format: wgpu::VertexFormat::Float32x2 },
        ];
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d transmission pipeline"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some(if has_uv { "vs_uv" } else { "vs_plain" }),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: if has_uv { 48 } else { 40 },
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: if has_uv { &attrs[..4] } else { &attrs[..3] },
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: if double_sided { None } else { Some(wgpu::Face::Back) },
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(LightingEnvError::Shader(format!("transmission pipeline: {msg}")));
        }
        self.pipelines.insert(key, pipe);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        spec: &TransmissionSpec,
        mesh: &GpuMesh,
        active_vp: &Mat4,
        eye_pos: [f32; 3],
        width: u32,
        height: u32,
        light_dir_energy: [f32; 4],
        uploads: &UploadCounters,
    ) -> Result<(), LightingEnvError> {
        spec.validate()?;
        self.ensure_backdrop(device, width, height);
        self.ensure_pipeline(device, mesh.has_uv, spec.double_sided)?;
        let bg_gen = self.bg_gen;
        let bg_view = self.bg_copy_view.as_ref().expect("backdrop allocated").clone();

        let slot = self.slots.entry(spec.id.clone()).or_insert_with(|| {
            let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("agp3d transmission uniform"),
                size: UNIFORM_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            SurfaceSlot {
                uniform_buf,
                bind_group: None,
                bg_gen: 0,
            }
        });
        if slot.bind_group.is_none() || slot.bg_gen != bg_gen {
            slot.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp3d transmission bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: slot.uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&bg_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            }));
            slot.bg_gen = bg_gen;
        }
        let bytes = pack_uniform(spec, active_vp, eye_pos, width, height, light_dir_energy);
        queue.write_buffer(&slot.uniform_buf, 0, &bytes);
        uploads.record(bytes.len() as u64);
        Ok(())
    }

    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        spec: &TransmissionSpec,
        mesh: &'a GpuMesh,
    ) -> bool {
        let Some(slot) = self.slots.get(&spec.id) else {
            return false;
        };
        let Some(bg) = &slot.bind_group else {
            return false;
        };
        let Some(pipe) = self.pipelines.get(&(mesh.has_uv, spec.double_sided)) else {
            return false;
        };
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, bg, &[]);
        pass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
        pass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        true
    }
}

fn pack_uniform(
    spec: &TransmissionSpec,
    active_vp: &Mat4,
    eye_pos: [f32; 3],
    width: u32,
    height: u32,
    light_dir_energy: [f32; 4],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(UNIFORM_BYTES as usize);
    for v in spec.model.to_cols_array() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in active_vp.to_cols_array() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [
        eye_pos[0],
        eye_pos[1],
        eye_pos[2],
        width.max(1) as f32,
        spec.ior,
        spec.transmission,
        spec.thickness,
        spec.roughness,
        spec.color[0],
        spec.color[1],
        spec.color[2],
        spec.dispersion,
        spec.attenuation_color[0],
        spec.attenuation_color[1],
        spec.attenuation_color[2],
        height.max(1) as f32,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in light_dir_energy {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}
