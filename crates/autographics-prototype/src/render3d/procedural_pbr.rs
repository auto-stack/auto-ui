//! GPU multi-pass procedural PBR texture baker (`procedural_pbr.wgsl`).
//!
//! Synthesizes seamlessly tileable `Albedo` (sRGB), `ORM` (AO / Roughness / Metallic),
//! and `Normal` (Sobel tangent-space) `MaterialImage` sets for CS/Dust2/Saltline materials.

use crate::renderer::device::GpuDevice;
use crate::renderer::error::RendererError;

use super::lighting_env::{LightingEnvError, MaterialImage, MaterialMaps};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProceduralMaterialPreset {
    SandstoneBrick = 0,
    PaintedPlaster = 1,
    WeatheredConcrete = 2,
    AsphaltWet = 3,
    CorrugatedSteel = 4,
    WoodCrate = 5,
    GunmetalPhosphate = 6,
    TacticalPolymer = 7,
    KevlarFabric = 8,
    RustMetal = 9,
}

impl ProceduralMaterialPreset {
    pub fn id(self) -> u32 {
        self as u32
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::SandstoneBrick,
            Self::PaintedPlaster,
            Self::WeatheredConcrete,
            Self::AsphaltWet,
            Self::CorrugatedSteel,
            Self::WoodCrate,
            Self::GunmetalPhosphate,
            Self::TacticalPolymer,
            Self::KevlarFabric,
            Self::RustMetal,
        ]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::SandstoneBrick => "sandstone_brick",
            Self::PaintedPlaster => "painted_plaster",
            Self::WeatheredConcrete => "weathered_concrete",
            Self::AsphaltWet => "asphalt_wet",
            Self::CorrugatedSteel => "corrugated_steel",
            Self::WoodCrate => "wood_crate",
            Self::GunmetalPhosphate => "gunmetal_phosphate",
            Self::TacticalPolymer => "tactical_polymer",
            Self::KevlarFabric => "kevlar_fabric",
            Self::RustMetal => "rust_metal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProceduralPbrSpec {
    pub preset: ProceduralMaterialPreset,
    pub size: u32,
    pub seed: f32,
    pub bump_strength: f32,
    pub wear: f32,
    pub tint: [f32; 3],
}

impl ProceduralPbrSpec {
    pub fn preset(preset: ProceduralMaterialPreset) -> Self {
        Self {
            preset,
            size: 512,
            seed: 1.0,
            bump_strength: 1.2,
            wear: 0.35,
            tint: [1.0, 1.0, 1.0],
        }
    }

    pub fn admit(
        preset: ProceduralMaterialPreset,
        size: u32,
        seed: f32,
        bump_strength: f32,
        wear: f32,
        tint: [f32; 3],
    ) -> Result<Self, LightingEnvError> {
        if !(64..=1024).contains(&size) || !size.is_power_of_two() {
            return Err(LightingEnvError::Invalid(
                "procedural PBR size must be a power of two in 64..=1024",
            ));
        }
        if ![seed, bump_strength, wear]
            .into_iter()
            .chain(tint)
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid(
                "procedural PBR parameters must be finite",
            ));
        }
        if !(0.0..=8.0).contains(&bump_strength) || !(0.0..=1.0).contains(&wear) {
            return Err(LightingEnvError::Invalid(
                "procedural PBR bump_strength/wear out of domain",
            ));
        }
        if tint.into_iter().any(|c| !(0.0..=4.0).contains(&c)) {
            return Err(LightingEnvError::Invalid(
                "procedural PBR tint must be in [0, 4]",
            ));
        }
        Ok(Self {
            preset,
            size,
            seed,
            bump_strength,
            wear,
            tint,
        })
    }
}

pub struct ProceduralPbrBaker {
    surface_pipeline: wgpu::RenderPipeline,
    normal_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: wgpu::Buffer,
    dummy_height_view: wgpu::TextureView,
}

impl ProceduralPbrBaker {
    pub fn new(device: &wgpu::Device) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d procedural_pbr"),
            source: wgpu::ShaderSource::Wgsl(include_str!("procedural_pbr.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d procedural_pbr uniform"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d procedural_pbr repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let dummy_height_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d procedural_pbr dummy height"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_height_view =
            dummy_height_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d procedural_pbr bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(48),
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
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d procedural_pbr layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let target_state = || {
            Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        crate::renderer::record_pipeline_creation();
        let surface_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d procedural_pbr surface"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_bake_surface"),
                compilation_options: Default::default(),
                targets: &[target_state(), target_state(), target_state()],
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
        });
        crate::renderer::record_pipeline_creation();
        let normal_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d procedural_pbr normal"),
            layout: Some(&pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_height_to_normal"),
                compilation_options: Default::default(),
                targets: &[target_state()],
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
        });

        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "procedural_pbr",
                message,
            });
        }

        Ok(Self {
            surface_pipeline,
            normal_pipeline,
            layout,
            sampler,
            uniform_buf,
            dummy_height_view,
        })
    }

    /// Bake seamless Albedo (`srgb: true`), Normal, packed ORM (`roughness` in `.g`,
    /// `metallic` in `.b`), and standalone linear AO (`r = g = b = ao`) `MaterialImage`s.
    pub fn bake_with_ao(
        &self,
        gpu: &GpuDevice,
        spec: &ProceduralPbrSpec,
    ) -> Result<(MaterialMaps, MaterialImage), LightingEnvError> {
        let device = gpu.device();
        let queue = gpu.queue();
        let size = spec.size;

        let make_tex = |label: &str| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };

        let (albedo_tex, albedo_view) = make_tex("agp3d bake albedo");
        let (orm_tex, orm_view) = make_tex("agp3d bake orm");
        let (_height_tex, height_view) = make_tex("agp3d bake height");
        let (normal_tex, normal_view) = make_tex("agp3d bake normal");

        let words: [f32; 12] = [
            spec.preset.id() as f32,
            spec.seed,
            spec.bump_strength,
            spec.wear,
            spec.tint[0],
            spec.tint[1],
            spec.tint[2],
            1.0 / (size as f32),
            size as f32,
            0.0,
            0.0,
            0.0,
        ];
        let mut ubytes = [0u8; 48];
        for (i, w) in words.iter().enumerate() {
            ubytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        queue.write_buffer(&self.uniform_buf, 0, &ubytes);

        let make_bg = |hview: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp3d procedural_pbr bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(hview),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };

        let unpadded = size * 4;
        let padded = (unpadded + 255) & !255;
        let buf_size = u64::from(padded) * u64::from(size);
        let make_staging = |label: &str| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: buf_size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let albedo_buf = make_staging("agp3d bake read albedo");
        let orm_buf = make_staging("agp3d bake read orm");
        let normal_buf = make_staging("agp3d bake read normal");

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp3d procedural_pbr encoder"),
        });

        let surf_bg = make_bg(&self.dummy_height_view);
        {
            let color_attach = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d bake surface mrt"),
                color_attachments: &[
                    color_attach(&albedo_view),
                    color_attach(&orm_view),
                    color_attach(&height_view),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.surface_pipeline);
            pass.set_bind_group(0, &surf_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        let norm_bg = make_bg(&height_view);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d bake normal"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &normal_view,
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
            pass.set_pipeline(&self.normal_pipeline);
            pass.set_bind_group(0, &norm_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        let copy_tex = |encoder: &mut wgpu::CommandEncoder, tex: &wgpu::Texture, buf: &wgpu::Buffer| {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded),
                        rows_per_image: Some(size),
                    },
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
            );
        };
        copy_tex(&mut encoder, &albedo_tex, &albedo_buf);
        copy_tex(&mut encoder, &orm_tex, &orm_buf);
        copy_tex(&mut encoder, &normal_tex, &normal_buf);
        queue.submit([encoder.finish()]);

        albedo_buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        orm_buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        normal_buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());

        let extract_rgba = |buf: &wgpu::Buffer| {
            let mapped = buf.slice(..).get_mapped_range();
            let mut raw = Vec::with_capacity((unpadded * size) as usize);
            for y in 0..size {
                let start = (y * padded) as usize;
                raw.extend_from_slice(&mapped[start..start + (unpadded as usize)]);
            }
            drop(mapped);
            buf.unmap();
            raw
        };

        let albedo_rgba = extract_rgba(&albedo_buf);
        let orm_rgba = extract_rgba(&orm_buf);
        let normal_rgba = extract_rgba(&normal_buf);

        let mut ao_rgba = Vec::with_capacity(orm_rgba.len());
        for px in orm_rgba.chunks_exact(4) {
            ao_rgba.extend_from_slice(&[px[0], px[0], px[0], 255]);
        }

        let albedo = MaterialImage::admit(size, size, albedo_rgba, true)?;
        let normal = MaterialImage::admit(size, size, normal_rgba, false)?;
        let roughness = MaterialImage::admit(size, size, orm_rgba.clone(), false)?;
        let metallic = MaterialImage::admit(size, size, orm_rgba, false)?;
        let ao = MaterialImage::admit(size, size, ao_rgba, false)?;

        Ok((
            MaterialMaps {
                albedo: Some(albedo),
                normal: Some(normal),
                roughness: Some(roughness),
                metallic: Some(metallic),
                emissive: None,
                ao_in_roughness_r: true,
            },
            ao,
        ))
    }

    pub fn bake(
        &self,
        gpu: &GpuDevice,
        spec: &ProceduralPbrSpec,
    ) -> Result<MaterialMaps, LightingEnvError> {
        Ok(self.bake_with_ao(gpu, spec)?.0)
    }
}
