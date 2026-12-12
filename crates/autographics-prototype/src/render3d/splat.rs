//! GPU 3D Gaussian Splatting renderer: compute frustum culling & 2D covariance
//! projection, 4-pass 4-bit GPU Radix Sort, and shared-depth instanced ellipse draw
//! (`age3d.gaussian-splat.v1`, W3-4).
//!
//! Strictly stays within `wgpu::Limits::downlevel_defaults()` (`<= 4` storage
//! buffers per stage, `<= 128 MiB` storage binding).

use std::collections::HashMap;
use std::future::Future;
use std::num::NonZeroU64;
use std::path::PathBuf;

use glam::{EulerRot, Mat4, Vec3};

use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;
use super::postfx::HDR_FORMAT;
use super::splat_loader::{
    generate_procedural_cloud, load_splat_file, splats_as_bytes, SplatPreset, SplatSortMode,
    MAX_SPLATS,
};

const PROJECT_UNIFORM_BYTES: u64 = 256;
const SORT_SLOT_BYTES: u64 = 256;
const SORT_UNIFORM_BYTES: u64 = SORT_SLOT_BYTES * 4;

#[derive(Debug, Clone, PartialEq)]
pub struct SplatSpec {
    pub id: String,
    pub source: Option<PathBuf>,
    pub preset: SplatPreset,
    pub count: u32,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: f32,
    pub splat_scale: f32,
    pub opacity_scale: f32,
    pub sh_degree: u8,
    pub sort_mode: SplatSortMode,
    pub depth_test: bool,
    pub seed: i32,
}

impl Default for SplatSpec {
    fn default() -> Self {
        Self {
            id: "splat".to_string(),
            source: None,
            preset: SplatPreset::Sculpture,
            count: 16_384,
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: 1.0,
            splat_scale: 1.0,
            opacity_scale: 1.0,
            sh_degree: 0,
            sort_mode: SplatSortMode::GpuRadix,
            depth_test: true,
            seed: 42,
        }
    }
}

impl SplatSpec {
    pub fn validate(&self) -> Result<(), LightingEnvError> {
        if self.source.is_none() && (self.count == 0 || self.count as usize > MAX_SPLATS) {
            return Err(LightingEnvError::Budget(
                "splat3d: count must be in 1..=524288",
            ));
        }
        if !self.position.into_iter().all(f32::is_finite)
            || !self.rotation.into_iter().all(f32::is_finite)
            || !self.scale.is_finite()
            || !(0.001..=256.0).contains(&self.scale)
            || !self.splat_scale.is_finite()
            || !(0.01..=32.0).contains(&self.splat_scale)
            || !self.opacity_scale.is_finite()
            || !(0.0..=4.0).contains(&self.opacity_scale)
            || self.sh_degree > 3
        {
            return Err(LightingEnvError::Invalid(
                "splat3d transform/scale/opacity fields must be finite and within valid ranges",
            ));
        }
        Ok(())
    }

    pub fn model_matrix(&self) -> Mat4 {
        Mat4::from_translation(Vec3::from_array(self.position))
            * Mat4::from_euler(
                EulerRot::YXZ,
                self.rotation[1],
                self.rotation[0],
                self.rotation[2],
            )
            * Mat4::from_scale(Vec3::splat(self.scale))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplatStats {
    pub id: String,
    pub splat_count: u32,
    pub sort_mode: &'static str,
    pub depth_test: bool,
    pub radix_passes: u32,
}

#[derive(Clone, PartialEq, Eq)]
struct CloudSignature {
    source: Option<PathBuf>,
    preset: SplatPreset,
    count: u32,
    seed: i32,
}

struct CloudGpu {
    signature: CloudSignature,
    splat_count: u32,
    wg_count: u32,
    _raw_buf: wgpu::Buffer,
    _proj_buf: wgpu::Buffer,
    _pairs_a_buf: wgpu::Buffer,
    _pairs_b_buf: wgpu::Buffer,
    _hist_buf: wgpu::Buffer,
    _bucket_offsets_buf: wgpu::Buffer,
    project_uniform_buf: wgpu::Buffer,
    sort_uniform_buf: wgpu::Buffer,
    project_bg: wgpu::BindGroup,
    hist_bg_a: wgpu::BindGroup,
    hist_bg_b: wgpu::BindGroup,
    prefix_bg: wgpu::BindGroup,
    scatter_bg_ab: wgpu::BindGroup,
    scatter_bg_ba: wgpu::BindGroup,
    draw_bg: wgpu::BindGroup,
    radix_dispatches: u32,
}

fn storage_entry(binding: u32, visibility: wgpu::ShaderStages, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages, has_dynamic_offset: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset,
            min_binding_size: has_dynamic_offset.then(|| NonZeroU64::new(16).unwrap()),
        },
        count: None,
    }
}

pub struct SplatGpu {
    present_format: wgpu::TextureFormat,
    project_bgl: wgpu::BindGroupLayout,
    hist_bgl: wgpu::BindGroupLayout,
    prefix_bgl: wgpu::BindGroupLayout,
    scatter_bgl: wgpu::BindGroupLayout,
    draw_bgl: wgpu::BindGroupLayout,
    project_pipeline: wgpu::ComputePipeline,
    hist_pipeline: wgpu::ComputePipeline,
    prefix_pipeline: wgpu::ComputePipeline,
    scatter_pipeline: wgpu::ComputePipeline,
    draw_pipeline_layout: wgpu::PipelineLayout,
    draw_shader: wgpu::ShaderModule,
    draw_pipelines: HashMap<(bool, bool), wgpu::RenderPipeline>,
    clouds: HashMap<String, CloudGpu>,
}

impl SplatGpu {
    pub fn new(device: &wgpu::Device, present_format: wgpu::TextureFormat) -> Result<Self, LightingEnvError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let project_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d splat project"),
            source: wgpu::ShaderSource::Wgsl(include_str!("splat_project.wgsl").into()),
        });
        let sort_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d splat sort"),
            source: wgpu::ShaderSource::Wgsl(include_str!("splat_sort.wgsl").into()),
        });
        let draw_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d splat draw"),
            source: wgpu::ShaderSource::Wgsl(include_str!("splat_draw.wgsl").into()),
        });

        let project_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d splat project bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::COMPUTE, false),
                storage_entry(1, wgpu::ShaderStages::COMPUTE, true),
                storage_entry(2, wgpu::ShaderStages::COMPUTE, false),
                storage_entry(3, wgpu::ShaderStages::COMPUTE, false),
            ],
        });
        let hist_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d splat hist bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::COMPUTE, true),
                storage_entry(1, wgpu::ShaderStages::COMPUTE, true),
                storage_entry(3, wgpu::ShaderStages::COMPUTE, false),
            ],
        });
        let prefix_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d splat prefix bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::COMPUTE, true),
                storage_entry(3, wgpu::ShaderStages::COMPUTE, false),
                storage_entry(4, wgpu::ShaderStages::COMPUTE, false),
            ],
        });
        let scatter_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d splat scatter bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::COMPUTE, true),
                storage_entry(1, wgpu::ShaderStages::COMPUTE, true),
                storage_entry(2, wgpu::ShaderStages::COMPUTE, false),
                storage_entry(3, wgpu::ShaderStages::COMPUTE, false),
                storage_entry(4, wgpu::ShaderStages::COMPUTE, false),
            ],
        });
        let draw_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d splat draw bgl"),
            entries: &[
                storage_entry(0, wgpu::ShaderStages::VERTEX, true),
                storage_entry(1, wgpu::ShaderStages::VERTEX, true),
            ],
        });

        let make_cs = |label: &str, bgl: &wgpu::BindGroupLayout, module: &wgpu::ShaderModule, entry: &str| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[bgl],
                push_constant_ranges: &[],
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        let project_pipeline = make_cs("agp3d splat cs_project", &project_bgl, &project_shader, "cs_project");
        let hist_pipeline = make_cs("agp3d splat cs_histogram", &hist_bgl, &sort_shader, "cs_histogram");
        let prefix_pipeline = make_cs("agp3d splat cs_prefix_sum", &prefix_bgl, &sort_shader, "cs_prefix_sum");
        let scatter_pipeline = make_cs("agp3d splat cs_scatter", &scatter_bgl, &sort_shader, "cs_scatter");

        let draw_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d splat draw layout"),
            bind_group_layouts: &[&draw_bgl],
            push_constant_ranges: &[],
        });

        let mut this = Self {
            present_format,
            project_bgl,
            hist_bgl,
            prefix_bgl,
            scatter_bgl,
            draw_bgl,
            project_pipeline,
            hist_pipeline,
            prefix_pipeline,
            scatter_pipeline,
            draw_pipeline_layout,
            draw_shader,
            draw_pipelines: HashMap::new(),
            clouds: HashMap::new(),
        };
        this.ensure_draw_pipeline(device, false, true);
        if let Some(err) = pollster_block_on_pop(device) {
            return Err(LightingEnvError::Shader(err));
        }
        Ok(this)
    }

    fn ensure_draw_pipeline(&mut self, device: &wgpu::Device, hdr: bool, depth_test: bool) {
        let key = (hdr, depth_test);
        if self.draw_pipelines.contains_key(&key) {
            return;
        }
        let target_format = if hdr { HDR_FORMAT } else { self.present_format };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d splat render pipeline"),
            layout: Some(&self.draw_pipeline_layout),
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
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: if depth_test {
                    wgpu::CompareFunction::LessEqual
                } else {
                    wgpu::CompareFunction::Always
                },
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        self.draw_pipelines.insert(key, pipeline);
    }

    fn ensure_cloud(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        spec: &SplatSpec,
        uploads: &UploadCounters,
    ) -> Result<(), LightingEnvError> {
        let sig = CloudSignature {
            source: spec.source.clone(),
            preset: spec.preset,
            count: spec.count,
            seed: spec.seed,
        };
        let needs_rebuild = match self.clouds.get(&spec.id) {
            Some(existing) => existing.signature != sig,
            None => true,
        };
        if !needs_rebuild {
            return Ok(());
        }

        let splats = if let Some(path) = &spec.source {
            load_splat_file(path)?
        } else {
            generate_procedural_cloud(spec.preset, spec.count, spec.seed)?
        };
        let splat_count = splats.len() as u32;
        let wg_count = splat_count.div_ceil(64).max(1);

        let raw_bytes = splats_as_bytes(&splats);
        let raw_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat raw"),
            size: raw_bytes.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&raw_buf, 0, raw_bytes);
        uploads.record(raw_bytes.len() as u64);

        let proj_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat projected"),
            size: (splat_count as u64) * 64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let pairs_a_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat pairs_a"),
            size: (splat_count as u64) * 8,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let pairs_b_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat pairs_b"),
            size: (splat_count as u64) * 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let hist_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat histograms"),
            size: (wg_count as u64) * 16 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let bucket_offsets_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat bucket_offsets"),
            size: 16 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let project_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat project uniform"),
            size: PROJECT_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sort_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d splat sort uniform"),
            size: SORT_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let project_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat project bg"),
            layout: &self.project_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: project_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: raw_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: proj_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: pairs_a_buf.as_entire_binding(),
                },
            ],
        });

        let sort_uniform_slice = wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &sort_uniform_buf,
            offset: 0,
            size: Some(NonZeroU64::new(16).unwrap()),
        });
        let hist_bg_a = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat hist bg a"),
            layout: &self.hist_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_uniform_slice.clone(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pairs_a_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: hist_buf.as_entire_binding(),
                },
            ],
        });
        let hist_bg_b = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat hist bg b"),
            layout: &self.hist_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_uniform_slice.clone(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pairs_b_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: hist_buf.as_entire_binding(),
                },
            ],
        });
        let prefix_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat prefix bg"),
            layout: &self.prefix_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_uniform_slice.clone(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: hist_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: bucket_offsets_buf.as_entire_binding(),
                },
            ],
        });
        let scatter_bg_ab = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat scatter bg ab"),
            layout: &self.scatter_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_uniform_slice.clone(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pairs_a_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: pairs_b_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: hist_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: bucket_offsets_buf.as_entire_binding(),
                },
            ],
        });
        let scatter_bg_ba = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat scatter bg ba"),
            layout: &self.scatter_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sort_uniform_slice,
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pairs_b_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: pairs_a_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: hist_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: bucket_offsets_buf.as_entire_binding(),
                },
            ],
        });
        let draw_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d splat draw bg"),
            layout: &self.draw_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: proj_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: pairs_a_buf.as_entire_binding(),
                },
            ],
        });

        self.clouds.insert(
            spec.id.clone(),
            CloudGpu {
                signature: sig,
                splat_count,
                wg_count,
                _raw_buf: raw_buf,
                _proj_buf: proj_buf,
                _pairs_a_buf: pairs_a_buf,
                _pairs_b_buf: pairs_b_buf,
                _hist_buf: hist_buf,
                _bucket_offsets_buf: bucket_offsets_buf,
                project_uniform_buf,
                sort_uniform_buf,
                project_bg,
                hist_bg_a,
                hist_bg_b,
                prefix_bg,
                scatter_bg_ab,
                scatter_bg_ba,
                draw_bg,
                radix_dispatches: 0,
            },
        );
        Ok(())
    }

    pub fn prepare_and_dispatch(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        batches: &[SplatSpec],
        view_proj: Mat4,
        width: u32,
        height: u32,
        hdr: bool,
        uploads: &UploadCounters,
    ) -> Result<(), LightingEnvError> {
        if batches.is_empty() {
            return Ok(());
        }
        for spec in batches {
            spec.validate()?;
            self.ensure_draw_pipeline(device, hdr, spec.depth_test);
            self.ensure_cloud(device, queue, spec, uploads)?;

            let cloud = self.clouds.get_mut(&spec.id).unwrap();
            let model_mat = spec.model_matrix();
            let proj_bytes = encode_project_uniform(
                view_proj,
                model_mat,
                width as f32,
                height as f32,
                spec.splat_scale,
                spec.opacity_scale,
                cloud.splat_count,
            );
            queue.write_buffer(&cloud.project_uniform_buf, 0, &proj_bytes);
            uploads.record(PROJECT_UNIFORM_BYTES);

            if spec.sort_mode == SplatSortMode::GpuRadix {
                let sort_bytes = encode_sort_uniforms(cloud.splat_count, cloud.wg_count);
                queue.write_buffer(&cloud.sort_uniform_buf, 0, &sort_bytes);
                uploads.record(SORT_UNIFORM_BYTES);
            }
        }

        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("agp3d splat project & radix sort"),
            timestamp_writes: None,
        });
        for spec in batches {
            let cloud = self.clouds.get_mut(&spec.id).unwrap();
            cpass.set_pipeline(&self.project_pipeline);
            cpass.set_bind_group(0, &cloud.project_bg, &[]);
            cpass.dispatch_workgroups(cloud.wg_count, 1, 1);

            if spec.sort_mode == SplatSortMode::GpuRadix {
                for pass_idx in 0u32..4u32 {
                    let dyn_off = pass_idx * (SORT_SLOT_BYTES as u32);
                    let (hist_bg, scatter_bg) = if pass_idx % 2 == 0 {
                        (&cloud.hist_bg_a, &cloud.scatter_bg_ab)
                    } else {
                        (&cloud.hist_bg_b, &cloud.scatter_bg_ba)
                    };
                    cpass.set_pipeline(&self.hist_pipeline);
                    cpass.set_bind_group(0, hist_bg, &[dyn_off]);
                    cpass.dispatch_workgroups(cloud.wg_count, 1, 1);

                    cpass.set_pipeline(&self.prefix_pipeline);
                    cpass.set_bind_group(0, &cloud.prefix_bg, &[dyn_off]);
                    cpass.dispatch_workgroups(1, 1, 1);

                    cpass.set_pipeline(&self.scatter_pipeline);
                    cpass.set_bind_group(0, scatter_bg, &[dyn_off]);
                    cpass.dispatch_workgroups(cloud.wg_count, 1, 1);
                }
                cloud.radix_dispatches += 1;
            }
        }
        Ok(())
    }

    pub fn draw_pass<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        batches: &[SplatSpec],
        hdr: bool,
    ) -> u32 {
        let mut draws = 0u32;
        for spec in batches {
            let Some(cloud) = self.clouds.get(&spec.id) else {
                continue;
            };
            let Some(pipeline) = self.draw_pipelines.get(&(hdr, spec.depth_test)) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &cloud.draw_bg, &[]);
            pass.draw(0..6, 0..cloud.splat_count);
            draws += 1;
        }
        draws
    }

    pub fn stats_for(&self, batches: &[SplatSpec]) -> Vec<SplatStats> {
        batches
            .iter()
            .filter_map(|spec| {
                let cloud = self.clouds.get(&spec.id)?;
                Some(SplatStats {
                    id: spec.id.clone(),
                    splat_count: cloud.splat_count,
                    sort_mode: match spec.sort_mode {
                        SplatSortMode::GpuRadix => "gpu_radix",
                        SplatSortMode::None => "none",
                    },
                    depth_test: spec.depth_test,
                    radix_passes: cloud.radix_dispatches,
                })
            })
            .collect()
    }

    pub fn splat_count(&self, id: &str) -> u32 {
        self.clouds.get(id).map_or(0, |c| c.splat_count)
    }

    pub fn radix_dispatches(&self, id: &str) -> u32 {
        self.clouds.get(id).map_or(0, |c| c.radix_dispatches)
    }
}

fn encode_project_uniform(
    view_proj: Mat4,
    model_mat: Mat4,
    width: f32,
    height: f32,
    splat_scale: f32,
    opacity_scale: f32,
    count: u32,
) -> [u8; PROJECT_UNIFORM_BYTES as usize] {
    let mut out = [0u8; PROJECT_UNIFORM_BYTES as usize];
    for (i, f) in view_proj.to_cols_array().iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    let m_off = 64;
    for (i, f) in model_mat.to_cols_array().iter().enumerate() {
        out[m_off + i * 4..m_off + i * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    let v_off = 128;
    for (i, f) in [width, height, splat_scale, opacity_scale].iter().enumerate() {
        out[v_off + i * 4..v_off + i * 4 + 4].copy_from_slice(&f.to_le_bytes());
    }
    let c_off = 144;
    out[c_off..c_off + 4].copy_from_slice(&count.to_le_bytes());
    out
}

fn encode_sort_uniforms(count: u32, wg_count: u32) -> [u8; SORT_UNIFORM_BYTES as usize] {
    let mut out = [0u8; SORT_UNIFORM_BYTES as usize];
    for pass in 0..4usize {
        let base = pass * (SORT_SLOT_BYTES as usize);
        let shift = (pass as u32) * 4;
        out[base..base + 4].copy_from_slice(&count.to_le_bytes());
        out[base + 4..base + 8].copy_from_slice(&shift.to_le_bytes());
        out[base + 8..base + 12].copy_from_slice(&wg_count.to_le_bytes());
    }
    out
}

fn pollster_block_on_pop(device: &wgpu::Device) -> Option<String> {
    let fut = device.pop_error_scope();
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let mut pinned = std::pin::pin!(fut);
    loop {
        match pinned.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(err) => return err.map(|e| e.to_string()),
            std::task::Poll::Pending => std::thread::yield_now(),
        }
    }
}
