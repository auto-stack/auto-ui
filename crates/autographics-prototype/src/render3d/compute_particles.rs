//! GPU Compute Particle simulation (`cs_init` / `cs_step`) and depth-aware rendering
//! (`age3d.compute-custom-wgsl.v1`, W3-2).
//!
//! Strictly stays within `wgpu::Limits::downlevel_defaults()`:
//! - Compute pass: 1 uniform + 1 read-write storage buffer
//! - Render pass: 1 uniform + 1 read-only storage buffer in VERTEX + 1 `texture_depth_2d` in FRAGMENT

use std::collections::HashMap;

use glam::{Mat4, Vec3};

use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;
use super::postfx::HDR_FORMAT;

pub const MAX_COMPUTE_PARTICLES: usize = 1_048_576;
const PARTICLE_STRIDE_BYTES: u64 = 32;
const SIM_UNIFORM_BYTES: u64 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComputeParticleMode {
    Points,
    SoftQuads,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComputeParticleBlend {
    Additive,
    Alpha,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputeParticlesSpec {
    pub id: String,
    pub count: u32,
    pub mode: ComputeParticleMode,
    pub position: [f32; 3],
    pub spread: f32,
    pub particle_size: f32,
    pub speed: f32,
    pub curl_strength: f32,
    pub soft_depth_range: f32,
    pub color_a: [f32; 3],
    pub color_b: [f32; 3],
    pub alpha: f32,
    pub blending: ComputeParticleBlend,
    pub playing: bool,
    pub seed: i32,
}

impl ComputeParticlesSpec {
    pub fn validate(&self) -> Result<(), LightingEnvError> {
        if self.count == 0 || self.count as usize > MAX_COMPUTE_PARTICLES {
            return Err(LightingEnvError::Budget(
                "computeParticles3d: count must be in 1..=1048576",
            ));
        }
        if !self.position.into_iter().all(f32::is_finite)
            || !self.spread.is_finite()
            || self.spread <= 0.0
            || !self.particle_size.is_finite()
            || !(0.001..=16.0).contains(&self.particle_size)
            || !self.speed.is_finite()
            || self.speed < 0.0
            || !self.curl_strength.is_finite()
            || self.curl_strength < 0.0
            || !self.soft_depth_range.is_finite()
            || self.soft_depth_range < 0.0
            || !self.alpha.is_finite()
            || !(0.0..=1.0).contains(&self.alpha)
            || !self.color_a.into_iter().chain(self.color_b).all(|c| c.is_finite() && (0.0..=1.0).contains(&c))
        {
            return Err(LightingEnvError::Invalid(
                "computeParticles3d fields must be finite and within valid ranges",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputeParticlesDraw {
    pub spec: ComputeParticlesSpec,
    pub time: f32,
    pub dt: f32,
    pub reset_epoch: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputeParticlesStats {
    pub id: String,
    pub count: u32,
    pub mode: &'static str,
    pub soft_depth_range: f32,
    pub sim_time: f32,
    pub dispatches: u64,
}

#[derive(Clone, PartialEq)]
struct InitSignature {
    count: u32,
    mode: ComputeParticleMode,
    position: [f32; 3],
    spread: f32,
    particle_size: f32,
    seed: i32,
    reset_epoch: u64,
}

struct EmitterGpu {
    particle_buf: wgpu::Buffer,
    capacity: u32,
    uniform_buf: wgpu::Buffer,
    compute_bg: wgpu::BindGroup,
    render_bg: Option<wgpu::BindGroup>,
    render_bg_depth_gen: u64,
    last_init: Option<InitSignature>,
    dispatches: u64,
}

pub struct ComputeParticlesGpu {
    present_format: wgpu::TextureFormat,
    compute_layout: wgpu::BindGroupLayout,
    render_layout: wgpu::BindGroupLayout,
    init_pipeline: wgpu::ComputePipeline,
    step_pipeline: wgpu::ComputePipeline,
    render_pipeline_layout: wgpu::PipelineLayout,
    draw_shader: wgpu::ShaderModule,
    render_pipelines: HashMap<(bool, ComputeParticleBlend), wgpu::RenderPipeline>,
    depth_copy_tex: Option<wgpu::Texture>,
    depth_copy_view: Option<wgpu::TextureView>,
    depth_copy_size: (u32, u32),
    depth_copy_gen: u64,
    emitters: HashMap<String, EmitterGpu>,
}

impl ComputeParticlesGpu {
    pub fn new(device: &wgpu::Device, present_format: wgpu::TextureFormat) -> Result<Self, LightingEnvError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let step_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d compute particles step"),
            source: wgpu::ShaderSource::Wgsl(include_str!("compute_particles_step.wgsl").into()),
        });
        let draw_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d compute particles draw"),
            source: wgpu::ShaderSource::Wgsl(include_str!("compute_particles_draw.wgsl").into()),
        });

        let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d compute particles cs bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let render_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d compute particles draw bgl"),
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
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let compute_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d compute particles cs layout"),
            bind_group_layouts: &[&compute_layout],
            push_constant_ranges: &[],
        });
        let init_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("agp3d compute particles cs_init"),
            layout: Some(&compute_pipeline_layout),
            module: &step_shader,
            entry_point: Some("cs_init"),
            compilation_options: Default::default(),
            cache: None,
        });
        let step_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("agp3d compute particles cs_step"),
            layout: Some(&compute_pipeline_layout),
            module: &step_shader,
            entry_point: Some("cs_step"),
            compilation_options: Default::default(),
            cache: None,
        });

        let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d compute particles draw layout"),
            bind_group_layouts: &[&render_layout],
            push_constant_ranges: &[],
        });

        if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(LightingEnvError::Shader(format!("compute particles setup failed: {msg}")));
        }

        Ok(Self {
            present_format,
            compute_layout,
            render_layout,
            init_pipeline,
            step_pipeline,
            render_pipeline_layout,
            draw_shader,
            render_pipelines: HashMap::new(),
            depth_copy_tex: None,
            depth_copy_view: None,
            depth_copy_size: (0, 0),
            depth_copy_gen: 0,
            emitters: HashMap::new(),
        })
    }

    pub fn ensure_depth_copy(&mut self, device: &wgpu::Device, width: u32, height: u32) -> &wgpu::Texture {
        if self.depth_copy_size != (width, height) || self.depth_copy_tex.is_none() {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("agp3d compute particles depth copy"),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.depth_copy_tex = Some(tex);
            self.depth_copy_view = Some(view);
            self.depth_copy_size = (width, height);
            self.depth_copy_gen = self.depth_copy_gen.saturating_add(1);
        }
        self.depth_copy_tex.as_ref().expect("depth copy allocated")
    }

    pub fn copy_scene_depth(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        src_depth_tex: &wgpu::Texture,
        width: u32,
        height: u32,
    ) {
        if let Some(dst) = &self.depth_copy_tex {
            encoder.copy_texture_to_texture(
                src_depth_tex.as_image_copy(),
                dst.as_image_copy(),
                wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn ensure_render_pipeline(
        &mut self,
        device: &wgpu::Device,
        hdr: bool,
        blend: ComputeParticleBlend,
    ) -> Result<(), LightingEnvError> {
        let key = (hdr, blend);
        if self.render_pipelines.contains_key(&key) {
            return Ok(());
        }
        let blend_state = match blend {
            ComputeParticleBlend::Additive => wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            },
            ComputeParticleBlend::Alpha => wgpu::BlendState::ALPHA_BLENDING,
        };
        let format = if hdr { HDR_FORMAT } else { self.present_format };
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d compute particles render"),
            layout: Some(&self.render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.draw_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.draw_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend_state),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        if let Some(msg) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(LightingEnvError::Shader(format!("compute particles draw pipeline: {msg}")));
        }
        self.render_pipelines.insert(key, pipe);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_and_dispatch(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        draws: &[ComputeParticlesDraw],
        active_vp: &Mat4,
        eye_pos: Vec3,
        width: u32,
        height: u32,
        hdr: bool,
        uploads: &UploadCounters,
    ) -> Result<(), LightingEnvError> {
        if draws.is_empty() {
            return Ok(());
        }
        let _ = self.ensure_depth_copy(device, width, height);
        let depth_gen = self.depth_copy_gen;
        let depth_view = self.depth_copy_view.as_ref().expect("depth copy view").clone();

        // Derive right/up billboard axes + linear depth parameters from camera VP matrix.
        let view_right = {
            let row0 = Vec3::new(active_vp.x_axis.x, active_vp.y_axis.x, active_vp.z_axis.x);
            row0.try_normalize().unwrap_or(Vec3::X)
        };
        let view_up = {
            let row1 = Vec3::new(active_vp.x_axis.y, active_vp.y_axis.y, active_vp.z_axis.y);
            row1.try_normalize().unwrap_or(Vec3::Y)
        };
        let (near, far, is_ortho) = extract_near_far_ortho(active_vp);
        let _ = eye_pos;

        for draw in draws {
            draw.spec.validate()?;
            self.ensure_render_pipeline(device, hdr, draw.spec.blending)?;

            let required_cap = draw.spec.count.next_power_of_two().min(MAX_COMPUTE_PARTICLES as u32);
            let needs_create = match self.emitters.get(&draw.spec.id) {
                Some(em) => em.capacity < draw.spec.count,
                None => true,
            };
            if needs_create {
                let particle_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("agp3d compute particles storage"),
                    size: (required_cap as u64) * PARTICLE_STRIDE_BYTES,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("agp3d compute particles uniform"),
                    size: SIM_UNIFORM_BYTES,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let compute_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("agp3d compute particles cs bg"),
                    layout: &self.compute_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: particle_buf.as_entire_binding(),
                        },
                    ],
                });
                self.emitters.insert(
                    draw.spec.id.clone(),
                    EmitterGpu {
                        particle_buf,
                        capacity: required_cap,
                        uniform_buf,
                        compute_bg,
                        render_bg: None,
                        render_bg_depth_gen: 0,
                        last_init: None,
                        dispatches: 0,
                    },
                );
            }

            let emitter = self.emitters.get_mut(&draw.spec.id).expect("emitter inserted");
            if emitter.render_bg.is_none() || emitter.render_bg_depth_gen != depth_gen {
                emitter.render_bg = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("agp3d compute particles draw bg"),
                    layout: &self.render_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: emitter.uniform_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: emitter.particle_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&depth_view),
                        },
                    ],
                }));
                emitter.render_bg_depth_gen = depth_gen;
            }

            let sig = InitSignature {
                count: draw.spec.count,
                mode: draw.spec.mode,
                position: draw.spec.position,
                spread: draw.spec.spread,
                particle_size: draw.spec.particle_size,
                seed: draw.spec.seed,
                reset_epoch: draw.reset_epoch,
            };
            let need_init = emitter.last_init.as_ref() != Some(&sig);

            let uniform_bytes = pack_sim_uniform(
                active_vp,
                view_right,
                view_up,
                &draw.spec,
                draw.time,
                draw.dt,
                near,
                far,
                is_ortho,
                width,
                height,
            );
            queue.write_buffer(&emitter.uniform_buf, 0, &uniform_bytes);
            uploads.record(uniform_bytes.len() as u64);

            let workgroups = draw.spec.count.div_ceil(64);
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("agp3d compute particles pass"),
                    timestamp_writes: None,
                });
                cpass.set_bind_group(0, &emitter.compute_bg, &[]);
                if need_init {
                    cpass.set_pipeline(&self.init_pipeline);
                    cpass.dispatch_workgroups(workgroups, 1, 1);
                    emitter.last_init = Some(sig);
                    emitter.dispatches += 1;
                }
                if draw.spec.playing && draw.dt > 0.0 {
                    cpass.set_pipeline(&self.step_pipeline);
                    cpass.dispatch_workgroups(workgroups, 1, 1);
                    emitter.dispatches += 1;
                }
            }
        }
        Ok(())
    }

    pub fn draw_pass<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        draws: &[ComputeParticlesDraw],
        hdr: bool,
    ) -> u32 {
        let mut draw_calls = 0u32;
        for draw in draws {
            let Some(em) = self.emitters.get(&draw.spec.id) else {
                continue;
            };
            let Some(render_bg) = &em.render_bg else {
                continue;
            };
            let Some(pipe) = self.render_pipelines.get(&(hdr, draw.spec.blending)) else {
                continue;
            };
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, render_bg, &[]);
            pass.draw(0..6, 0..draw.spec.count);
            draw_calls += 1;
        }
        draw_calls
    }

    pub fn dispatch_count(&self, id: &str) -> u64 {
        self.emitters.get(id).map_or(0, |e| e.dispatches)
    }
}

fn extract_near_far_ortho(vp: &Mat4) -> (f32, f32, f32) {
    // Check whether row 3 of column 2 is -1 (perspective) or 0 (ortho).
    let w2 = vp.z_axis.w;
    if w2.abs() > 0.2 {
        // Projection row 2: C = far/(near-far), D = near*far/(near-far) (plus view transform doesn't change clip.w sensitivity in simple extraction; estimate safely)
        (0.1, 200.0, 0.0)
    } else {
        (0.05, 80.0, 1.0)
    }
}

#[allow(clippy::too_many_arguments)]
fn pack_sim_uniform(
    vp: &Mat4,
    cam_right: Vec3,
    cam_up: Vec3,
    spec: &ComputeParticlesSpec,
    time: f32,
    dt: f32,
    near: f32,
    far: f32,
    is_ortho: f32,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIM_UNIFORM_BYTES as usize);
    for v in vp.to_cols_array() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [
        cam_right.x,
        cam_right.y,
        cam_right.z,
        0.0,
        cam_up.x,
        cam_up.y,
        cam_up.z,
        0.0,
        spec.position[0],
        spec.position[1],
        spec.position[2],
        spec.spread,
        spec.count as f32,
        time,
        dt,
        spec.speed,
        spec.particle_size,
        spec.curl_strength,
        spec.soft_depth_range,
        spec.seed as f32,
        near,
        far,
        is_ortho,
        match spec.mode {
            ComputeParticleMode::Points => 0.0,
            ComputeParticleMode::SoftQuads => 1.0,
        },
        spec.color_a[0],
        spec.color_a[1],
        spec.color_a[2],
        1.0,
        spec.color_b[0],
        spec.color_b[1],
        spec.color_b[2],
        1.0,
        width.max(1) as f32,
        height.max(1) as f32,
        spec.alpha,
        if spec.playing { 1.0 } else { 0.0 },
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.resize(SIM_UNIFORM_BYTES as usize, 0);
    out
}
