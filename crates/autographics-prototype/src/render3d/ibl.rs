//! True Cubemap PMREM IBL & Split-Sum BRDF LUT (`pmrem.wgsl`).
//!
//! Bakes a 256x256 GGX Split-Sum BRDF integration LUT plus per-environment
//! prefiltered HDR specular cubemaps (5 roughness mips) and diffuse irradiance cubemaps.

use crate::renderer::device::GpuDevice;
use crate::renderer::error::RendererError;
use glam::Vec3;

use super::lighting_env::{EnvLightDef, EnvLightKind, LightingEnvError, SkyDef};
use super::postfx::HDR_FORMAT;

pub const IBL_BRDF_LUT_SIZE: u32 = 256;
pub const IBL_PREFILTER_MIPS: u32 = 5;
pub const IBL_DEFAULT_FACE_SIZE: u32 = 128;
pub const IBL_IRRADIANCE_SIZE: u32 = 32;

const UNIFORM_STRIDE: u64 = 256;
const UNIFORM_BYTES: u64 = 96;
const MAX_BAKE_SLOTS: usize = 48; // 6 env + 30 prefilter + 6 irradiance = 42

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IblBakeSpec {
    pub kind: EnvLightKind,
    pub face_size: u32,
    pub sky_color: [f32; 3],
    pub horizon_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub sun_direction: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
}

impl IblBakeSpec {
    #[allow(clippy::too_many_arguments)]
    pub fn admit(
        kind: EnvLightKind,
        face_size: u32,
        sky_color: [f32; 3],
        horizon_color: [f32; 3],
        ground_color: [f32; 3],
        sun_direction: [f32; 3],
        sun_color: [f32; 3],
        sun_intensity: f32,
    ) -> Result<Self, LightingEnvError> {
        if !(32..=512).contains(&face_size) || !face_size.is_power_of_two() {
            return Err(LightingEnvError::Invalid(
                "IBL cubemap face_size must be power of two in 32..=512",
            ));
        }
        let dir = Vec3::from_array(sun_direction);
        if !dir.is_finite()
            || !sky_color
                .into_iter()
                .chain(horizon_color)
                .chain(ground_color)
                .chain(sun_color)
                .chain([sun_intensity])
                .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("IBL bake spec fields must be finite"));
        }
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("IBL sun_direction must be non-zero"));
        }
        if !(0.0..=16.0).contains(&sun_intensity) {
            return Err(LightingEnvError::Invalid(
                "IBL sun_intensity must be in [0, 16]",
            ));
        }
        Ok(Self {
            kind,
            face_size,
            sky_color,
            horizon_color,
            ground_color,
            sun_direction: dir.normalize(),
            sun_color,
            sun_intensity,
        })
    }

    pub fn from_env_and_sky(env: &EnvLightDef, sky: Option<&SkyDef>) -> Self {
        let sun_dir = sky.map_or(Vec3::new(0.46, 0.76, 0.32).normalize(), |s| s.sun_direction);
        Self {
            kind: env.kind,
            face_size: IBL_DEFAULT_FACE_SIZE,
            sky_color: env.sky_color,
            horizon_color: env.horizon_color,
            ground_color: env.ground_color,
            sun_direction: sun_dir,
            sun_color: [1.0, 0.92, 0.78],
            sun_intensity: if env.kind == EnvLightKind::Sky { 1.4 } else { 0.8 },
        }
    }

    pub fn dust2_courtyard() -> Self {
        Self {
            kind: EnvLightKind::Sky,
            face_size: IBL_DEFAULT_FACE_SIZE,
            sky_color: [0.42, 0.62, 0.90],
            horizon_color: [0.80, 0.70, 0.56],
            ground_color: [0.28, 0.22, 0.16],
            sun_direction: Vec3::new(0.46, 0.76, 0.32).normalize(),
            sun_color: [1.0, 0.92, 0.76],
            sun_intensity: 1.5,
        }
    }

    pub fn cache_key(&self) -> [u32; 16] {
        [
            self.kind as u32,
            self.face_size,
            self.sky_color[0].to_bits(),
            self.sky_color[1].to_bits(),
            self.sky_color[2].to_bits(),
            self.horizon_color[0].to_bits(),
            self.horizon_color[1].to_bits(),
            self.horizon_color[2].to_bits(),
            self.ground_color[0].to_bits(),
            self.ground_color[1].to_bits(),
            self.ground_color[2].to_bits(),
            self.sun_direction.x.to_bits(),
            self.sun_direction.y.to_bits(),
            self.sun_direction.z.to_bits(),
            self.sun_color[0].to_bits() ^ self.sun_color[1].to_bits().rotate_left(11) ^ self.sun_color[2].to_bits().rotate_left(23),
            self.sun_intensity.to_bits(),
        ]
    }
}

pub struct IblEnvironment {
    pub prefiltered_tex: wgpu::Texture,
    pub prefiltered_cube_view: wgpu::TextureView,
    pub irradiance_tex: wgpu::Texture,
    pub irradiance_cube_view: wgpu::TextureView,
    pub face_size: u32,
    pub mip_count: u32,
    pub byte_size: u64,
}

pub struct IblGpu {
    brdf_lut_pipeline: wgpu::RenderPipeline,
    env_face_pipeline: wgpu::RenderPipeline,
    prefilter_pipeline: wgpu::RenderPipeline,
    irradiance_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: wgpu::Buffer,
    brdf_lut_tex: wgpu::Texture,
    brdf_lut_view: wgpu::TextureView,
    dummy_cube_view: wgpu::TextureView,
}

impl IblGpu {
    pub fn new(gpu: &GpuDevice) -> Result<Self, RendererError> {
        Self::new_from_device(gpu.device(), gpu.queue())
    }

    pub fn new_from_device(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d pmrem ibl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("pmrem.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d pmrem ibl uniform"),
            size: UNIFORM_STRIDE * (MAX_BAKE_SLOTS as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp3d pmrem linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let dummy_cube = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d pmrem dummy cube"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_cube_view = dummy_cube.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        let brdf_lut_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d pmrem brdf lut"),
            size: wgpu::Extent3d {
                width: IBL_BRDF_LUT_SIZE,
                height: IBL_BRDF_LUT_SIZE,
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
        let brdf_lut_view = brdf_lut_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d pmrem ibl bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_BYTES),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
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
            label: Some("agp3d pmrem ibl pipe layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let make_pipe = |label: &str, entry: &str| {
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
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend: None,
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

        let brdf_lut_pipeline = make_pipe("agp3d ibl brdf lut", "fs_brdf_lut");
        let env_face_pipeline = make_pipe("agp3d ibl env face", "fs_env_face");
        let prefilter_pipeline = make_pipe("agp3d ibl prefilter", "fs_prefilter_face");
        let irradiance_pipeline = make_pipe("agp3d ibl irradiance", "fs_irradiance_face");

        // Bake the 256x256 Split-Sum BRDF LUT once on initialization
        let lut_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d ibl brdf lut bg"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &uniform_buf,
                        offset: 0,
                        size: wgpu::BufferSize::new(UNIFORM_BYTES),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&dummy_cube_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp3d ibl brdf lut encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d ibl brdf lut pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &brdf_lut_view,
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
            pass.set_pipeline(&brdf_lut_pipeline);
            pass.set_bind_group(0, &lut_bg, &[0]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);

        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "ibl",
                message,
            });
        }

        Ok(Self {
            brdf_lut_pipeline,
            env_face_pipeline,
            prefilter_pipeline,
            irradiance_pipeline,
            layout,
            sampler,
            uniform_buf,
            brdf_lut_tex,
            brdf_lut_view,
            dummy_cube_view,
        })
    }

    pub fn brdf_lut_texture(&self) -> &wgpu::Texture {
        &self.brdf_lut_tex
    }

    pub fn brdf_lut_view(&self) -> &wgpu::TextureView {
        &self.brdf_lut_view
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }

    pub fn dummy_cube_view(&self) -> &wgpu::TextureView {
        &self.dummy_cube_view
    }

    pub fn bake_environment(
        &self,
        gpu: &GpuDevice,
        spec: &IblBakeSpec,
    ) -> Result<IblEnvironment, LightingEnvError> {
        self.bake_from_device(gpu.device(), gpu.queue(), spec)
    }

    pub fn bake_from_device(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        spec: &IblBakeSpec,
    ) -> Result<IblEnvironment, LightingEnvError> {
        let face_size = spec.face_size;
        let mip_count = IBL_PREFILTER_MIPS;

        let make_cube = |label: &str, size: u32, mips: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 6,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };

        let env_tex = make_cube("agp3d ibl source env", face_size, 1);
        let env_cube_view = env_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        let prefiltered_tex = make_cube("agp3d ibl prefiltered", face_size, mip_count);
        let prefiltered_cube_view = prefiltered_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        let irradiance_tex = make_cube("agp3d ibl irradiance", IBL_IRRADIANCE_SIZE, 1);
        let irradiance_cube_view = irradiance_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        let mut uniforms = vec![0u8; (UNIFORM_STRIDE as usize) * MAX_BAKE_SLOTS];
        let mut slot = 0usize;
        let mut write_slot = |face: u32, roughness: f32, sample_count: u32, size: u32| -> u32 {
            let cur = slot;
            slot += 1;
            let base = cur * (UNIFORM_STRIDE as usize);
            let words: [f32; 24] = [
                spec.kind as u32 as f32,
                face as f32,
                roughness,
                sample_count as f32,
                spec.sky_color[0],
                spec.sky_color[1],
                spec.sky_color[2],
                spec.sun_intensity,
                spec.horizon_color[0],
                spec.horizon_color[1],
                spec.horizon_color[2],
                size as f32,
                spec.ground_color[0],
                spec.ground_color[1],
                spec.ground_color[2],
                0.0,
                spec.sun_direction.x,
                spec.sun_direction.y,
                spec.sun_direction.z,
                0.0,
                spec.sun_color[0],
                spec.sun_color[1],
                spec.sun_color[2],
                0.0,
            ];
            for (idx, w) in words.iter().enumerate() {
                uniforms[base + idx * 4..base + idx * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
            (cur as u32) * (UNIFORM_STRIDE as u32)
        };

        let mut env_offsets = [0u32; 6];
        for (face, out) in env_offsets.iter_mut().enumerate() {
            *out = write_slot(face as u32, 0.0, 1, face_size);
        }

        let mut pre_offsets = Vec::with_capacity((mip_count as usize) * 6);
        for mip in 0..mip_count {
            let roughness = (mip as f32) / ((mip_count - 1).max(1) as f32);
            let mip_size = (face_size >> mip).max(1);
            for face in 0..6u32 {
                pre_offsets.push((mip, face, write_slot(face, roughness, 32, mip_size)));
            }
        }

        let mut irr_offsets = [0u32; 6];
        for (face, out) in irr_offsets.iter_mut().enumerate() {
            *out = write_slot(face as u32, 1.0, 64, IBL_IRRADIANCE_SIZE);
        }

        queue.write_buffer(&self.uniform_buf, 0, &uniforms);

        let make_bg = |cube_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp3d pmrem ibl bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.uniform_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(UNIFORM_BYTES),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(cube_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };

        let render_face = |encoder: &mut wgpu::CommandEncoder,
                           label: &str,
                           tex: &wgpu::Texture,
                           mip: u32,
                           face: u32,
                           pipe: &wgpu::RenderPipeline,
                           bg: &wgpu::BindGroup,
                           dyn_off: u32| {
            let view = tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_mip_level: mip,
                mip_level_count: Some(1),
                base_array_layer: face,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bg, &[dyn_off]);
            pass.draw(0..3, 0..1);
        };

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp3d pmrem ibl bake encoder"),
        });

        let env_bg = make_bg(&self.dummy_cube_view);
        for (face, &off) in env_offsets.iter().enumerate() {
            render_face(
                &mut encoder,
                "agp3d ibl env face",
                &env_tex,
                0,
                face as u32,
                &self.env_face_pipeline,
                &env_bg,
                off,
            );
        }

        let sample_env_bg = make_bg(&env_cube_view);
        for &(mip, face, off) in &pre_offsets {
            render_face(
                &mut encoder,
                "agp3d ibl prefilter face",
                &prefiltered_tex,
                mip,
                face,
                &self.prefilter_pipeline,
                &sample_env_bg,
                off,
            );
        }

        for (face, &off) in irr_offsets.iter().enumerate() {
            render_face(
                &mut encoder,
                "agp3d ibl irradiance face",
                &irradiance_tex,
                0,
                face as u32,
                &self.irradiance_pipeline,
                &sample_env_bg,
                off,
            );
        }

        queue.submit([encoder.finish()]);
        let _ = device.poll(wgpu::PollType::wait_indefinitely());

        let mut pre_bytes = 0u64;
        for mip in 0..mip_count {
            let s = u64::from((face_size >> mip).max(1));
            pre_bytes += 6 * s * s * 8;
        }
        let irr_bytes = 6 * u64::from(IBL_IRRADIANCE_SIZE) * u64::from(IBL_IRRADIANCE_SIZE) * 8;

        Ok(IblEnvironment {
            prefiltered_tex,
            prefiltered_cube_view,
            irradiance_tex,
            irradiance_cube_view,
            face_size,
            mip_count,
            byte_size: pre_bytes + irr_bytes,
        })
    }

    pub fn brdf_lut_pipeline(&self) -> &wgpu::RenderPipeline {
        &self.brdf_lut_pipeline
    }
}

/// Pure-Rust IEEE 754 binary16 -> binary32 decoder.
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from((bits >> 15) & 1) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x03FF);
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let mut m = mant;
        let mut e = 127 - 14;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        let frac = (m & 0x03FF) << 13;
        return f32::from_bits(sign | ((e as u32) << 23) | frac);
    }
    if exp == 31 {
        let frac = mant << 13;
        return f32::from_bits(sign | (0xFF << 23) | frac);
    }
    let e = exp + (127 - 15);
    let frac = mant << 13;
    f32::from_bits(sign | (e << 23) | frac)
}

/// Synchronously read back one `(mip_level, array_layer)` face of an `Rgba16Float` texture.
pub fn readback_rgba16f(
    gpu: &GpuDevice,
    tex: &wgpu::Texture,
    mip_level: u32,
    array_layer: u32,
    width: u32,
    height: u32,
) -> Result<Vec<[f32; 4]>, RendererError> {
    let device = gpu.device();
    let queue = gpu.queue();
    let unpadded = width * 8;
    let padded = (unpadded + 255) & !255;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("agp3d ibl readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("agp3d ibl readback encoder"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: array_layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    let mapped = buffer.slice(..).get_mapped_range();
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let row = (y * padded) as usize;
        for x in 0..width {
            let off = row + (x * 8) as usize;
            let r = f16_to_f32(u16::from_le_bytes([mapped[off], mapped[off + 1]]));
            let g = f16_to_f32(u16::from_le_bytes([mapped[off + 2], mapped[off + 3]]));
            let b = f16_to_f32(u16::from_le_bytes([mapped[off + 4], mapped[off + 5]]));
            let a = f16_to_f32(u16::from_le_bytes([mapped[off + 6], mapped[off + 7]]));
            out.push([r, g, b, a]);
        }
    }
    drop(mapped);
    buffer.unmap();
    Ok(out)
}
