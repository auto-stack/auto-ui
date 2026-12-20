//! GPU multi-pass procedural PBR texture baker (`procedural_pbr.wgsl`).
//!
//! Synthesizes seamlessly tileable `Albedo` (sRGB), `ORM` (AO / Roughness / Metallic),
//! and `Normal` (Sobel tangent-space) `MaterialImage` sets for CS/Dust2/Saltline materials.

use crate::renderer::device::GpuDevice;
use crate::renderer::error::RendererError;

use super::lighting_env::{LightingEnvError, MaterialImage, MaterialMaps};

const MAX_SIZE: u32 = 4096;
const TILE_SIZE: u32 = 1024;

fn rgba_storage(bytes: usize) -> Result<Vec<u8>, LightingEnvError> {
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(bytes)
        .map_err(|_| LightingEnvError::Budget("insufficient memory for PBR map"))?;
    Ok(rgba)
}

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
    /// Square texture edge in pixels, a power of two from 64 through 4096.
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
        if !(64..=MAX_SIZE).contains(&size) || !size.is_power_of_two() {
            return Err(LightingEnvError::Invalid(
                "procedural PBR size must be a power of two in 64..=4096",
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
            uniform_buf,
            dummy_height_view,
        })
    }

    /// Also expand the packed red channel into a standalone linear grayscale AO image.
    pub fn bake_with_ao(
        &self,
        gpu: &GpuDevice,
        spec: &ProceduralPbrSpec,
    ) -> Result<(MaterialMaps, MaterialImage), LightingEnvError> {
        let maps = self.bake(gpu, spec)?;
        let orm = maps
            .roughness
            .as_ref()
            .expect("bake always produces packed ORM");
        let mut ao_rgba = rgba_storage(orm.rgba.len())?;
        for px in orm.rgba.chunks_exact(4) {
            ao_rgba.extend_from_slice(&[px[0], px[0], px[0], 255]);
        }
        let ao = MaterialImage::admit(orm.width, orm.height, ao_rgba, false)?;
        Ok((maps, ao))
    }

    /// Bake sRGB albedo, tangent-space normal and packed linear ORM (R = AO,
    /// G = roughness, B = metallic). The GPU results are read back synchronously.
    pub fn bake(
        &self,
        gpu: &GpuDevice,
        spec: &ProceduralPbrSpec,
    ) -> Result<MaterialMaps, LightingEnvError> {
        // The spec has public fields, so check edits before allocating GPU resources.
        ProceduralPbrSpec::admit(
            spec.preset,
            spec.size,
            spec.seed,
            spec.bump_strength,
            spec.wear,
            spec.tint,
        )?;
        let tile = if spec.size > 2048 {
            TILE_SIZE
        } else {
            spec.size
        };
        self.bake_tiles(gpu, spec, tile)
    }

    fn bake_tiles(
        &self,
        gpu: &GpuDevice,
        spec: &ProceduralPbrSpec,
        tile: u32,
    ) -> Result<MaterialMaps, LightingEnvError> {
        let (device, queue) = (gpu.device(), gpu.queue());
        let size = spec.size;
        debug_assert_eq!(size % tile, 0);
        debug_assert_eq!((tile * 4) % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
        let halo = u32::from(tile < size);
        let edge = tile + 2 * halo;
        let tile_bytes = u64::from(tile).pow(2) * 4;
        let limits = device.limits();
        // Check the final texture too: the host must be able to upload the maps.
        if size.max(edge) > limits.max_texture_dimension_2d {
            return Err(LightingEnvError::Budget(
                "PBR size exceeds device texture limit",
            ));
        }
        if tile_bytes * 3 > limits.max_buffer_size {
            return Err(LightingEnvError::Budget(
                "PBR readback exceeds device buffer limit",
            ));
        }

        // Three RGBA8 outputs. No full-sized intermediate per channel at 4K.
        let bytes = (size * size * 4) as usize;
        let mut images = [
            rgba_storage(bytes)?,
            rgba_storage(bytes)?,
            rgba_storage(bytes)?,
        ];
        for image in &mut images {
            image.resize(bytes, 0);
        }
        device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let make_tex = |label: &str, usage| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: edge,
                    height: edge,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let (albedo_tex, albedo_view) =
            make_tex("agp3d bake albedo", wgpu::TextureUsages::COPY_SRC);
        let (orm_tex, orm_view) = make_tex("agp3d bake orm", wgpu::TextureUsages::COPY_SRC);
        let (_height_tex, height_view) =
            make_tex("agp3d bake height", wgpu::TextureUsages::TEXTURE_BINDING);
        let (normal_tex, normal_view) =
            make_tex("agp3d bake normal", wgpu::TextureUsages::COPY_SRC);
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d bake readback"),
            size: tile_bytes * 3,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let validation = crate::renderer::pipeline::pop_error_scope_blocking(device);
        let memory = crate::renderer::pipeline::pop_error_scope_blocking(device);
        if memory.is_some() {
            return Err(LightingEnvError::Budget("insufficient memory for PBR tile"));
        }
        if let Some(message) = validation {
            return Err(LightingEnvError::Shader(message));
        }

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
                ],
            })
        };
        let surface_bg = make_bg(&self.dummy_height_view);
        let normal_bg = make_bg(&height_view);
        let encode_tile = || {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp3d procedural_pbr encoder"),
            });
            let color = |view| {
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
            let surface = [color(&albedo_view), color(&orm_view), color(&height_view)];
            let normal = [color(&normal_view)];
            for (label, attachments, pipeline, bg) in [
                (
                    "agp3d bake surface mrt",
                    &surface[..],
                    &self.surface_pipeline,
                    &surface_bg,
                ),
                (
                    "agp3d bake normal",
                    &normal[..],
                    &self.normal_pipeline,
                    &normal_bg,
                ),
            ] {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: attachments,
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..3, 0..1);
            }
            for (i, tex) in [&albedo_tex, &normal_tex, &orm_tex].into_iter().enumerate() {
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: halo,
                            y: halo,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &staging,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: tile_bytes * i as u64,
                            bytes_per_row: Some(tile * 4),
                            rows_per_image: Some(tile),
                        },
                    },
                    wgpu::Extent3d {
                        width: tile,
                        height: tile,
                        depth_or_array_layers: 1,
                    },
                );
            }
            encoder.finish()
        };

        // 4K uses 16 tiles, one set of four 1026² render targets and one 12 MiB
        // readback buffer. Only the interior 1024² samples of each tile survive.
        for y in (0..size).step_by(tile as usize) {
            for x in (0..size).step_by(tile as usize) {
                let words = [
                    spec.preset.id() as f32,
                    spec.seed,
                    spec.bump_strength,
                    spec.wear,
                    spec.tint[0],
                    spec.tint[1],
                    spec.tint[2],
                    1.0 / size as f32,
                    size as f32,
                    x as f32 - halo as f32,
                    y as f32 - halo as f32,
                    halo as f32,
                ];
                let mut uniform = [0u8; 48];
                for (dst, value) in uniform.chunks_exact_mut(4).zip(words) {
                    dst.copy_from_slice(&value.to_le_bytes());
                }
                queue.write_buffer(&self.uniform_buf, 0, &uniform);
                queue.submit([encode_tile()]);
                let (tx, rx) = std::sync::mpsc::channel();
                staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    let _ = tx.send(r);
                });
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|e| LightingEnvError::Shader(format!("PBR readback poll: {e}")))?;
                rx.try_recv()
                    .map_err(|_| LightingEnvError::Shader("PBR map callback missing".into()))?
                    .map_err(|e| LightingEnvError::Shader(format!("PBR readback map: {e}")))?;
                let mapped = staging.slice(..).get_mapped_range();
                for (out, src) in images
                    .iter_mut()
                    .zip(mapped.chunks_exact(tile_bytes as usize))
                {
                    for (j, row) in src.chunks_exact(tile as usize * 4).enumerate() {
                        let start = ((y as usize + j) * size as usize + x as usize) * 4;
                        out[start..start + row.len()].copy_from_slice(row);
                    }
                }
                drop(mapped);
                staging.unmap();
            }
        }
        let [albedo_rgba, normal_rgba, orm_rgba] = images;

        let albedo = MaterialImage::admit(size, size, albedo_rgba, true)?;
        let normal = MaterialImage::admit(size, size, normal_rgba, false)?;
        let orm = MaterialImage::admit(size, size, orm_rgba, false)?;

        // Both slots share one Arc-backed CPU pixel buffer and one hash calculation.
        Ok(MaterialMaps {
            albedo: Some(albedo),
            normal: Some(normal),
            roughness: Some(orm.clone()),
            metallic: Some(orm),
            emissive: None,
            ao_in_roughness_r: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_bake_matches_full_image_including_wrapped_sobel_edges() {
        let gpu = GpuDevice::new().expect("headless GPU adapter available");
        let baker = ProceduralPbrBaker::new(gpu.device()).unwrap();
        let mut spec = ProceduralPbrSpec::preset(ProceduralMaterialPreset::WeatheredConcrete);
        spec.size = 256;
        let full = baker.bake(&gpu, &spec).unwrap();
        let tiled = baker.bake_tiles(&gpu, &spec, 64).unwrap();
        for (a, b) in [
            (full.albedo, tiled.albedo),
            (full.normal, tiled.normal),
            (full.roughness, tiled.roughness),
        ] {
            assert_eq!(a.unwrap().sha256, b.unwrap().sha256);
        }
    }
}
