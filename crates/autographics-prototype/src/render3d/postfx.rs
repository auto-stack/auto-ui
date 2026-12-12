//! W1-3 HDR offscreen target (`Rgba16Float`), 4-level Bloom mip chain, and
//! ToneMapping (`none` | `linear` | `reinhard` | `aces` | `agx`) (`age3d.materials-postfx.v1`).

use crate::renderer::error::RendererError;
use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;

pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const BLOOM_MIPS: usize = 4;
const UNIFORM_SLOT_STRIDE: u64 = 256;
const MAX_UNIFORM_SLOTS: usize = 8; // prefilter + 3 downsamples + 3 upsamples + composite

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneMapping {
    None = 0,
    Linear = 1,
    Reinhard = 2,
    Aces = 3,
    Agx = 4,
}

impl ToneMapping {
    pub fn parse(mode: &str) -> Result<Self, LightingEnvError> {
        match mode {
            "none" => Ok(Self::None),
            "linear" => Ok(Self::Linear),
            "reinhard" => Ok(Self::Reinhard),
            "aces" => Ok(Self::Aces),
            "agx" => Ok(Self::Agx),
            _ => Err(LightingEnvError::Invalid(
                "postfx3d tonemapping must be none, linear, reinhard, aces, or agx",
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostFxDef {
    pub tonemapping: ToneMapping,
    pub exposure: f32,
    pub bloom_enabled: bool,
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    pub bloom_radius: f32,
    pub ssao_enabled: bool,
    pub ssao_radius: f32,
    pub ssao_intensity: f32,
    pub dof_enabled: bool,
    pub dof_focus_distance: f32,
    pub dof_focus_range: f32,
    pub dof_bokeh_radius: f32,
}

impl PostFxDef {
    pub fn passthrough() -> Self {
        Self {
            tonemapping: ToneMapping::None,
            exposure: 1.0,
            bloom_enabled: false,
            bloom_threshold: 1.0,
            bloom_strength: 0.0,
            bloom_radius: 0.5,
            ssao_enabled: false,
            ssao_radius: 0.65,
            ssao_intensity: 1.2,
            dof_enabled: false,
            dof_focus_distance: 10.0,
            dof_focus_range: 6.0,
            dof_bokeh_radius: 2.5,
        }
    }

    pub fn admit(
        tonemapping: &str,
        exposure: f32,
        bloom_enabled: bool,
        bloom_threshold: f32,
        bloom_strength: f32,
        bloom_radius: f32,
    ) -> Result<Self, LightingEnvError> {
        let mode = ToneMapping::parse(tonemapping)?;
        if ![exposure, bloom_threshold, bloom_strength, bloom_radius]
            .into_iter()
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("postfx3d fields must be finite"));
        }
        if !(0.05..=8.0).contains(&exposure)
            || !(0.0..=10.0).contains(&bloom_threshold)
            || !(0.0..=4.0).contains(&bloom_strength)
            || !(0.0..=2.0).contains(&bloom_radius)
        {
            return Err(LightingEnvError::Invalid("postfx3d fields out of domain"));
        }
        Ok(Self {
            tonemapping: mode,
            exposure,
            bloom_enabled,
            bloom_threshold,
            bloom_strength,
            bloom_radius,
            ssao_enabled: false,
            ssao_radius: 0.65,
            ssao_intensity: 1.2,
            dof_enabled: false,
            dof_focus_distance: 10.0,
            dof_focus_range: 6.0,
            dof_bokeh_radius: 2.5,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_ssao_dof(
        mut self,
        ssao_enabled: bool,
        ssao_radius: f32,
        ssao_intensity: f32,
        dof_enabled: bool,
        dof_focus_distance: f32,
        dof_focus_range: f32,
        dof_bokeh_radius: f32,
    ) -> Result<Self, LightingEnvError> {
        if ![
            ssao_radius,
            ssao_intensity,
            dof_focus_distance,
            dof_focus_range,
            dof_bokeh_radius,
        ]
        .into_iter()
        .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("postfxAdvanced3d fields must be finite"));
        }
        self.ssao_enabled = ssao_enabled;
        self.ssao_radius = ssao_radius.clamp(0.05, 8.0);
        self.ssao_intensity = ssao_intensity.clamp(0.0, 4.0);
        self.dof_enabled = dof_enabled;
        self.dof_focus_distance = dof_focus_distance.clamp(0.2, 200.0);
        self.dof_focus_range = dof_focus_range.clamp(0.2, 100.0);
        self.dof_bokeh_radius = dof_bokeh_radius.clamp(0.0, 8.0);
        Ok(self)
    }
}

struct MipLevel {
    width: u32,
    height: u32,
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
    byte_size: u64,
}

pub(super) struct PostFxGpu {
    prefilter_pipeline: wgpu::RenderPipeline,
    downsample_pipeline: wgpu::RenderPipeline,
    upsample_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: wgpu::Buffer,
    hdr_target: Option<(u32, u32, wgpu::Texture, wgpu::TextureView, u64)>,
    depth_copy_target: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    dummy_depth_view: wgpu::TextureView,
    bloom_mips: Vec<MipLevel>,
}

impl PostFxGpu {
    pub(super) fn new(
        device: &wgpu::Device,
        present_format: wgpu::TextureFormat,
    ) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d postfx"),
            source: wgpu::ShaderSource::Wgsl(include_str!("postfx.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d postfx uniform"),
            size: UNIFORM_SLOT_STRIDE * (MAX_UNIFORM_SLOTS as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d postfx linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let dummy_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d postfx dummy depth"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_depth_view = dummy_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d postfx bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(64),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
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
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d postfx layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let make_pipe = |label: &str, fs_entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            crate::renderer::record_pipeline_creation();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipe_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs_entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };

        let prefilter_pipeline = make_pipe("agp3d postfx prefilter", "fs_prefilter", HDR_FORMAT, None);
        let downsample_pipeline = make_pipe("agp3d postfx downsample", "fs_downsample", HDR_FORMAT, None);
        let upsample_pipeline = make_pipe(
            "agp3d postfx upsample",
            "fs_upsample",
            HDR_FORMAT,
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            }),
        );
        let composite_pipeline = make_pipe("agp3d postfx composite", "fs_composite", present_format, None);

        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "postfx",
                message,
            });
        }

        Ok(Self {
            prefilter_pipeline,
            downsample_pipeline,
            upsample_pipeline,
            composite_pipeline,
            layout,
            sampler,
            uniform_buf,
            hdr_target: None,
            depth_copy_target: None,
            dummy_depth_view,
            bloom_mips: Vec::new(),
        })
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        let hdr_bytes = self.hdr_target.as_ref().map_or(0, |(_, _, _, _, b)| *b);
        let mip_bytes: u64 = self.bloom_mips.iter().map(|m| m.byte_size).sum();
        self.uniform_buf.size() + hdr_bytes + mip_bytes
    }

    pub(super) fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        let needs_rebuild = match &self.hdr_target {
            Some((tw, th, _, _, _)) => *tw != w || *th != h || self.bloom_mips.len() != BLOOM_MIPS,
            None => true,
        };
        if needs_rebuild {
            let hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("agp3d postfx hdr"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let hdr_view = hdr_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let hdr_bytes = u64::from(w) * u64::from(h) * 8;
            self.hdr_target = Some((w, h, hdr_tex, hdr_view, hdr_bytes));

            self.bloom_mips.clear();
            let mut mw = (w / 2).max(1);
            let mut mh = (h / 2).max(1);
            for i in 0..BLOOM_MIPS {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(&format!("agp3d bloom mip {i}")),
                    size: wgpu::Extent3d {
                        width: mw,
                        height: mh,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HDR_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                self.bloom_mips.push(MipLevel {
                    width: mw,
                    height: mh,
                    _tex: tex,
                    view,
                    byte_size: u64::from(mw) * u64::from(mh) * 8,
                });
                mw = (mw / 2).max(1);
                mh = (mh / 2).max(1);
            }
        }
        let needs_depth_copy = !matches!(&self.depth_copy_target, Some((dw, dh, _, _)) if *dw == w && *dh == h);
        if needs_depth_copy {
            let dtex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("agp3d postfx depth copy"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let dview = dtex.create_view(&wgpu::TextureViewDescriptor::default());
            self.depth_copy_target = Some((w, h, dtex, dview));
        }
    }

    pub(super) fn hdr_view(&self) -> Option<&wgpu::TextureView> {
        self.hdr_target.as_ref().map(|t| &t.3)
    }

    pub(super) fn hdr_texture(&self) -> Option<&wgpu::Texture> {
        self.hdr_target.as_ref().map(|t| &t.2)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        present_view: &wgpu::TextureView,
        depth_tex: Option<&wgpu::Texture>,
        postfx: &PostFxDef,
        uploads: &UploadCounters,
    ) -> u32 {
        let Some((hdr_w, hdr_h, _, hdr_view, _)) = &self.hdr_target else {
            return 0;
        };
        if self.bloom_mips.len() < BLOOM_MIPS {
            return 0;
        }
        let mut depth_view_for_comp = &self.dummy_depth_view;
        if postfx.ssao_enabled || postfx.dof_enabled {
            if let (Some(src_depth), Some((_, _, dst_depth, dst_view))) =
                (depth_tex, &self.depth_copy_target)
            {
                encoder.copy_texture_to_texture(
                    src_depth.as_image_copy(),
                    dst_depth.as_image_copy(),
                    wgpu::Extent3d {
                        width: (*hdr_w).max(1),
                        height: (*hdr_h).max(1),
                        depth_or_array_layers: 1,
                    },
                );
                depth_view_for_comp = dst_view;
            }
        }
        let mut uniforms = vec![0u8; (UNIFORM_SLOT_STRIDE as usize) * MAX_UNIFORM_SLOTS];
        let write_slot = |buf: &mut [u8], slot: usize, tw: u32, th: u32| {
            let base = slot * (UNIFORM_SLOT_STRIDE as usize);
            let words = [
                postfx.tonemapping as u32 as f32,
                postfx.exposure,
                if postfx.bloom_enabled { 1.0 } else { 0.0 },
                postfx.bloom_threshold,
                postfx.bloom_strength,
                postfx.bloom_radius,
                1.0 / (tw.max(1) as f32),
                1.0 / (th.max(1) as f32),
                if postfx.ssao_enabled { 1.0 } else { 0.0 },
                postfx.ssao_radius,
                postfx.ssao_intensity,
                *hdr_w as f32,
                if postfx.dof_enabled { 1.0 } else { 0.0 },
                postfx.dof_focus_distance,
                postfx.dof_focus_range,
                postfx.dof_bokeh_radius,
            ];
            for (idx, w) in words.iter().enumerate() {
                buf[base + idx * 4..base + idx * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
        };

        let make_bg = |src: &wgpu::TextureView, bloom: &wgpu::TextureView, dview: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp3d postfx bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.uniform_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(64),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(src),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(bloom),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(dview),
                    },
                ],
            })
        };

        let mut draws = 0u32;
        if postfx.bloom_enabled {
            // Slot 0: prefilter hdr -> mip[0]
            write_slot(&mut uniforms, 0, *hdr_w, *hdr_h);
            // Slots 1..=3: downsample mip[i] -> mip[i+1]
            for i in 0..(BLOOM_MIPS - 1) {
                write_slot(&mut uniforms, 1 + i, self.bloom_mips[i].width, self.bloom_mips[i].height);
            }
            // Slots 4..=6: upsample mip[i] -> mip[i-1]
            for (k, i) in (1..BLOOM_MIPS).rev().enumerate() {
                write_slot(&mut uniforms, 4 + k, self.bloom_mips[i].width, self.bloom_mips[i].height);
            }
        }
        // Slot 7: composite hdr + mip[0] -> present_view
        write_slot(&mut uniforms, 7, *hdr_w, *hdr_h);
        queue.write_buffer(&self.uniform_buf, 0, &uniforms);
        uploads.record(uniforms.len() as u64);

        if postfx.bloom_enabled {
            let pre_bg = make_bg(hdr_view, hdr_view, &self.dummy_depth_view);
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp3d bloom prefilter"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.bloom_mips[0].view,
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
                pass.set_pipeline(&self.prefilter_pipeline);
                pass.set_bind_group(0, &pre_bg, &[0]);
                pass.draw(0..3, 0..1);
                draws += 1;
            }
            for i in 0..(BLOOM_MIPS - 1) {
                let bg = make_bg(&self.bloom_mips[i].view, &self.bloom_mips[i].view, &self.dummy_depth_view);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp3d bloom down"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.bloom_mips[i + 1].view,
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
                pass.set_pipeline(&self.downsample_pipeline);
                pass.set_bind_group(0, &bg, &[((1 + i) as u32) * (UNIFORM_SLOT_STRIDE as u32)]);
                pass.draw(0..3, 0..1);
                draws += 1;
            }
            for (k, i) in (1..BLOOM_MIPS).rev().enumerate() {
                let bg = make_bg(&self.bloom_mips[i].view, &self.bloom_mips[i].view, &self.dummy_depth_view);
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp3d bloom up"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.bloom_mips[i - 1].view,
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
                pass.set_pipeline(&self.upsample_pipeline);
                pass.set_bind_group(0, &bg, &[((4 + k) as u32) * (UNIFORM_SLOT_STRIDE as u32)]);
                pass.draw(0..3, 0..1);
                draws += 1;
            }
        }

        let comp_bg = make_bg(hdr_view, &self.bloom_mips[0].view, depth_view_for_comp);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d postfx composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: present_view,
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
            pass.set_pipeline(&self.composite_pipeline);
            pass.set_bind_group(0, &comp_bg, &[7u32 * (UNIFORM_SLOT_STRIDE as u32)]);
            pass.draw(0..3, 0..1);
            draws += 1;
        }
        draws
    }
}
