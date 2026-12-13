//! W1-3 / Plan-220 HDR offscreen target (`Rgba16Float`), 4-level Bloom mip chain,
//! Half-Res 12-Tap IGN SSAO + Separable Depth-Bilateral Blur, ACES/AgX ToneMapping,
//! Split-Tone Cinematic Grading, FXAA 3.11, Edge-Aware Sharpen, Film Grain & Dither.

use crate::renderer::error::RendererError;
use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;

pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const LDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const BLOOM_MIPS: usize = 4;
const UNIFORM_SLOT_STRIDE: u64 = 256;
const UNIFORM_BIND_BYTES: u64 = 160; // 10 * vec4<f32>
const MAX_UNIFORM_SLOTS: usize = 12; // 0..6 bloom, 7..9 ssao+blur, 10 composite, 11 final fxaa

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

/// Optional cinematic post-processing parameters layered on `PostFxDef`.
///
/// `Default::default()` is an identity no-op that preserves exact legacy output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostFxCinematicDef {
    pub agx_mix: f32,
    pub shadow_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
    pub contrast: f32,
    pub saturation: f32,
    pub vignette: f32,
    pub chromatic_aberration: f32,
    pub ads_blur: f32,
    pub damage_flash: f32,
    pub fxaa_enabled: bool,
    pub sharpen: f32,
    pub film_grain: f32,
    pub dither_enabled: bool,
    pub time_seconds: f32,
}

impl Default for PostFxCinematicDef {
    fn default() -> Self {
        Self {
            agx_mix: 0.0,
            shadow_tint: [1.0, 1.0, 1.0],
            highlight_tint: [1.0, 1.0, 1.0],
            contrast: 0.0,
            saturation: 1.0,
            vignette: 0.0,
            chromatic_aberration: 0.0,
            ads_blur: 0.0,
            damage_flash: 0.0,
            fxaa_enabled: false,
            sharpen: 0.0,
            film_grain: 0.0,
            dither_enabled: false,
            time_seconds: 0.0,
        }
    }
}

impl PostFxCinematicDef {
    /// CS2 / Saltline-inspired tactical filmic grading + FXAA 3.11 preset.
    pub fn fps_tactical() -> Self {
        Self {
            agx_mix: 0.25,
            shadow_tint: [0.88, 0.99, 1.08],
            highlight_tint: [1.06, 1.00, 0.92],
            contrast: 0.18,
            saturation: 1.06,
            vignette: 0.24,
            chromatic_aberration: 0.0010,
            ads_blur: 0.0,
            damage_flash: 0.0,
            fxaa_enabled: true,
            sharpen: 0.28,
            film_grain: 0.015,
            dither_enabled: true,
            time_seconds: 0.0,
        }
    }

    pub fn admit(mut self) -> Result<Self, LightingEnvError> {
        let scalars = [
            self.agx_mix,
            self.contrast,
            self.saturation,
            self.vignette,
            self.chromatic_aberration,
            self.ads_blur,
            self.damage_flash,
            self.sharpen,
            self.film_grain,
            self.time_seconds,
        ];
        if !scalars
            .into_iter()
            .chain(self.shadow_tint)
            .chain(self.highlight_tint)
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid(
                "postfx cinematic fields must be finite",
            ));
        }
        self.agx_mix = self.agx_mix.clamp(0.0, 1.0);
        for c in &mut self.shadow_tint {
            *c = c.clamp(0.25, 2.0);
        }
        for c in &mut self.highlight_tint {
            *c = c.clamp(0.25, 2.0);
        }
        self.contrast = self.contrast.clamp(0.0, 1.0);
        self.saturation = self.saturation.clamp(0.0, 2.0);
        self.vignette = self.vignette.clamp(0.0, 1.5);
        self.chromatic_aberration = self.chromatic_aberration.clamp(0.0, 0.02);
        self.ads_blur = self.ads_blur.clamp(0.0, 1.0);
        self.damage_flash = self.damage_flash.clamp(0.0, 1.0);
        self.sharpen = self.sharpen.clamp(0.0, 1.0);
        self.film_grain = self.film_grain.clamp(0.0, 0.2);
        Ok(self)
    }

    pub fn needs_final_pass(&self) -> bool {
        self.fxaa_enabled
            || self.sharpen > 1e-4
            || self.film_grain > 1e-4
            || self.dither_enabled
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
    pub cinematic: PostFxCinematicDef,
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
            cinematic: PostFxCinematicDef::default(),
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
            cinematic: PostFxCinematicDef::default(),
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

    pub fn with_cinematic(
        mut self,
        cinematic: PostFxCinematicDef,
    ) -> Result<Self, LightingEnvError> {
        self.cinematic = cinematic.admit()?;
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

fn create_target_level(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    bytes_per_pixel: u64,
) -> MipLevel {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    MipLevel {
        width,
        height,
        _tex: tex,
        view,
        byte_size: u64::from(width) * u64::from(height) * bytes_per_pixel,
    }
}

pub(super) struct PostFxGpu {
    prefilter_pipeline: wgpu::RenderPipeline,
    downsample_pipeline: wgpu::RenderPipeline,
    upsample_pipeline: wgpu::RenderPipeline,
    ssao_pipeline: wgpu::RenderPipeline,
    ssao_blur_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    composite_ldr_pipeline: wgpu::RenderPipeline,
    final_fxaa_pipeline: wgpu::RenderPipeline,
    present_is_srgb: bool,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buf: wgpu::Buffer,
    hdr_target: Option<(u32, u32, wgpu::Texture, wgpu::TextureView, u64)>,
    depth_copy_target: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    dummy_depth_view: wgpu::TextureView,
    dummy_ao_view: wgpu::TextureView,
    bloom_mips: Vec<MipLevel>,
    ao_a: Option<MipLevel>,
    ao_b: Option<MipLevel>,
    ldr_target: Option<MipLevel>,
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
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_depth_view =
            dummy_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let dummy_ao_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp3d postfx dummy ao"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_ao_view = dummy_ao_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let tex_2d_float = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d postfx bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_BIND_BYTES),
                    },
                    count: None,
                },
                tex_2d_float(1),
                tex_2d_float(2),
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
                tex_2d_float(5),
            ],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d postfx layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let make_pipe =
            |label: &str, fs_entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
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

        let prefilter_pipeline =
            make_pipe("agp3d postfx prefilter", "fs_prefilter", HDR_FORMAT, None);
        let downsample_pipeline =
            make_pipe("agp3d postfx downsample", "fs_downsample", HDR_FORMAT, None);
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
        let ssao_pipeline = make_pipe("agp3d postfx ssao", "fs_ssao", HDR_FORMAT, None);
        let ssao_blur_pipeline =
            make_pipe("agp3d postfx ssao blur", "fs_ssao_blur", HDR_FORMAT, None);
        let composite_pipeline =
            make_pipe("agp3d postfx composite", "fs_composite", present_format, None);
        let composite_ldr_pipeline = make_pipe(
            "agp3d postfx composite ldr",
            "fs_composite_ldr",
            LDR_FORMAT,
            None,
        );
        let final_fxaa_pipeline =
            make_pipe("agp3d postfx final fxaa", "fs_final_fxaa", present_format, None);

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
            ssao_pipeline,
            ssao_blur_pipeline,
            composite_pipeline,
            composite_ldr_pipeline,
            final_fxaa_pipeline,
            present_is_srgb: present_format.is_srgb(),
            layout,
            sampler,
            uniform_buf,
            hdr_target: None,
            depth_copy_target: None,
            dummy_depth_view,
            dummy_ao_view,
            bloom_mips: Vec::new(),
            ao_a: None,
            ao_b: None,
            ldr_target: None,
        })
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        let hdr_bytes = self.hdr_target.as_ref().map_or(0, |(_, _, _, _, b)| *b);
        let mip_bytes: u64 = self.bloom_mips.iter().map(|m| m.byte_size).sum();
        let ao_bytes = self.ao_a.as_ref().map_or(0, |m| m.byte_size)
            + self.ao_b.as_ref().map_or(0, |m| m.byte_size);
        let ldr_bytes = self.ldr_target.as_ref().map_or(0, |m| m.byte_size);
        self.uniform_buf.size() + hdr_bytes + mip_bytes + ao_bytes + ldr_bytes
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
                self.bloom_mips.push(create_target_level(
                    device,
                    &format!("agp3d bloom mip {i}"),
                    mw,
                    mh,
                    HDR_FORMAT,
                    8,
                ));
                mw = (mw / 2).max(1);
                mh = (mh / 2).max(1);
            }

            let half_w = (w / 2).max(1);
            let half_h = (h / 2).max(1);
            self.ao_a = Some(create_target_level(
                device,
                "agp3d postfx ao a",
                half_w,
                half_h,
                HDR_FORMAT,
                8,
            ));
            self.ao_b = Some(create_target_level(
                device,
                "agp3d postfx ao b",
                half_w,
                half_h,
                HDR_FORMAT,
                8,
            ));
            self.ldr_target = Some(create_target_level(
                device,
                "agp3d postfx ldr",
                w,
                h,
                LDR_FORMAT,
                4,
            ));
        }
        let needs_depth_copy =
            !matches!(&self.depth_copy_target, Some((dw, dh, _, _)) if *dw == w && *dh == h);
        if needs_depth_copy {
            let dtex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("agp3d postfx depth copy"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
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
        let (Some((hdr_w, hdr_h, _, hdr_view, _)), Some(ao_a), Some(ao_b), Some(ldr)) =
            (&self.hdr_target, &self.ao_a, &self.ao_b, &self.ldr_target)
        else {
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
        let cin = postfx.cinematic;
        let aspect = (*hdr_w).max(1) as f32 / (*hdr_h).max(1) as f32;
        let write_slot = |buf: &mut [u8], slot: usize, tw: u32, th: u32, blur_dir: [f32; 2]| {
            let base = slot * (UNIFORM_SLOT_STRIDE as usize);
            let words: [f32; 40] = [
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
                cin.agx_mix,
                cin.contrast,
                cin.saturation,
                cin.vignette,
                cin.shadow_tint[0],
                cin.shadow_tint[1],
                cin.shadow_tint[2],
                cin.chromatic_aberration,
                cin.highlight_tint[0],
                cin.highlight_tint[1],
                cin.highlight_tint[2],
                cin.ads_blur,
                cin.damage_flash,
                if cin.fxaa_enabled { 1.0 } else { 0.0 },
                cin.sharpen,
                cin.film_grain,
                if cin.dither_enabled { 1.0 } else { 0.0 },
                cin.time_seconds,
                if self.present_is_srgb { 1.0 } else { 0.0 },
                blur_dir[0],
                blur_dir[1],
                aspect,
                *hdr_h as f32,
                0.0,
            ];
            for (idx, w) in words.iter().enumerate() {
                buf[base + idx * 4..base + idx * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
        };

        let make_bg = |src: &wgpu::TextureView,
                       bloom: &wgpu::TextureView,
                       dview: &wgpu::TextureView,
                       ao_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp3d postfx bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BufferBinding {
                            buffer: &self.uniform_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(UNIFORM_BIND_BYTES),
                        }
                        .into_resource(),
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
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(ao_view),
                    },
                ],
            })
        };

        let run_quad = |encoder: &mut wgpu::CommandEncoder,
                        label: &str,
                        dst: &wgpu::TextureView,
                        clear: bool,
                        pipe: &wgpu::RenderPipeline,
                        bg: &wgpu::BindGroup,
                        slot: usize| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bg, &[((slot as u32) * (UNIFORM_SLOT_STRIDE as u32))]);
            pass.draw(0..3, 0..1);
        };

        let need_ads_soft = !postfx.bloom_enabled && cin.ads_blur > 1e-4;
        if postfx.bloom_enabled {
            write_slot(&mut uniforms, 0, *hdr_w, *hdr_h, [0.0, 0.0]);
            for i in 0..(BLOOM_MIPS - 1) {
                write_slot(
                    &mut uniforms,
                    1 + i,
                    self.bloom_mips[i].width,
                    self.bloom_mips[i].height,
                    [0.0, 0.0],
                );
            }
            for (k, i) in (1..BLOOM_MIPS).rev().enumerate() {
                write_slot(
                    &mut uniforms,
                    4 + k,
                    self.bloom_mips[i].width,
                    self.bloom_mips[i].height,
                    [0.0, 0.0],
                );
            }
        } else if need_ads_soft {
            write_slot(&mut uniforms, 0, *hdr_w, *hdr_h, [0.0, 0.0]);
        }

        if postfx.ssao_enabled {
            write_slot(&mut uniforms, 7, ao_a.width, ao_a.height, [0.0, 0.0]);
            write_slot(
                &mut uniforms,
                8,
                ao_a.width,
                ao_a.height,
                [1.0 / (ao_a.width.max(1) as f32), 0.0],
            );
            write_slot(
                &mut uniforms,
                9,
                ao_b.width,
                ao_b.height,
                [0.0, 1.0 / (ao_b.height.max(1) as f32)],
            );
        }

        let need_final = cin.needs_final_pass();
        write_slot(&mut uniforms, 10, *hdr_w, *hdr_h, [0.0, 0.0]);
        if need_final {
            write_slot(&mut uniforms, 11, *hdr_w, *hdr_h, [0.0, 0.0]);
        }
        queue.write_buffer(&self.uniform_buf, 0, &uniforms);
        uploads.record(uniforms.len() as u64);

        let mut draws = 0u32;
        if postfx.bloom_enabled {
            let pre_bg = make_bg(hdr_view, hdr_view, &self.dummy_depth_view, &self.dummy_ao_view);
            run_quad(
                encoder,
                "agp3d bloom prefilter",
                &self.bloom_mips[0].view,
                true,
                &self.prefilter_pipeline,
                &pre_bg,
                0,
            );
            draws += 1;
            for i in 0..(BLOOM_MIPS - 1) {
                let bg = make_bg(
                    &self.bloom_mips[i].view,
                    &self.bloom_mips[i].view,
                    &self.dummy_depth_view,
                    &self.dummy_ao_view,
                );
                run_quad(
                    encoder,
                    "agp3d bloom down",
                    &self.bloom_mips[i + 1].view,
                    true,
                    &self.downsample_pipeline,
                    &bg,
                    1 + i,
                );
                draws += 1;
            }
            for (k, i) in (1..BLOOM_MIPS).rev().enumerate() {
                let bg = make_bg(
                    &self.bloom_mips[i].view,
                    &self.bloom_mips[i].view,
                    &self.dummy_depth_view,
                    &self.dummy_ao_view,
                );
                run_quad(
                    encoder,
                    "agp3d bloom up",
                    &self.bloom_mips[i - 1].view,
                    false,
                    &self.upsample_pipeline,
                    &bg,
                    4 + k,
                );
                draws += 1;
            }
        } else if need_ads_soft {
            let ads_bg = make_bg(hdr_view, hdr_view, &self.dummy_depth_view, &self.dummy_ao_view);
            run_quad(
                encoder,
                "agp3d ads soft downsample",
                &self.bloom_mips[0].view,
                true,
                &self.downsample_pipeline,
                &ads_bg,
                0,
            );
            draws += 1;
        }

        if postfx.ssao_enabled {
            let ssao_bg = make_bg(hdr_view, hdr_view, depth_view_for_comp, &self.dummy_ao_view);
            run_quad(
                encoder,
                "agp3d postfx ssao",
                &ao_a.view,
                true,
                &self.ssao_pipeline,
                &ssao_bg,
                7,
            );
            let blur_h_bg = make_bg(
                &ao_a.view,
                hdr_view,
                &self.dummy_depth_view,
                &self.dummy_ao_view,
            );
            run_quad(
                encoder,
                "agp3d postfx ssao blur h",
                &ao_b.view,
                true,
                &self.ssao_blur_pipeline,
                &blur_h_bg,
                8,
            );
            let blur_v_bg = make_bg(
                &ao_b.view,
                hdr_view,
                &self.dummy_depth_view,
                &self.dummy_ao_view,
            );
            run_quad(
                encoder,
                "agp3d postfx ssao blur v",
                &ao_a.view,
                true,
                &self.ssao_blur_pipeline,
                &blur_v_bg,
                9,
            );
            draws += 3;
        }

        let comp_ao_view = if postfx.ssao_enabled {
            &ao_a.view
        } else {
            &self.dummy_ao_view
        };
        let comp_bg = make_bg(
            hdr_view,
            &self.bloom_mips[0].view,
            depth_view_for_comp,
            comp_ao_view,
        );
        if need_final {
            run_quad(
                encoder,
                "agp3d postfx composite ldr",
                &ldr.view,
                true,
                &self.composite_ldr_pipeline,
                &comp_bg,
                10,
            );
            let final_bg = make_bg(
                &ldr.view,
                &self.bloom_mips[0].view,
                &self.dummy_depth_view,
                &self.dummy_ao_view,
            );
            run_quad(
                encoder,
                "agp3d postfx final fxaa",
                present_view,
                true,
                &self.final_fxaa_pipeline,
                &final_bg,
                11,
            );
            draws += 2;
        } else {
            run_quad(
                encoder,
                "agp3d postfx composite",
                present_view,
                true,
                &self.composite_pipeline,
                &comp_bg,
                10,
            );
            draws += 1;
        }
        draws
    }
}

trait IntoBindingResource<'a> {
    fn into_resource(self) -> wgpu::BindingResource<'a>;
}

impl<'a> IntoBindingResource<'a> for wgpu::BufferBinding<'a> {
    fn into_resource(self) -> wgpu::BindingResource<'a> {
        wgpu::BindingResource::Buffer(self)
    }
}
