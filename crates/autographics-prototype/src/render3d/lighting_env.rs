//! W1-2 Multi-light, Procedural Preetham Sky, Analytical IBL, and Fog/HeightFog
//! GPU pipeline (`age3d.lighting-env.v1`, PLAN-164 T-04).

use crate::renderer::error::RendererError;
use crate::renderer::UploadCounters;
use glam::{Mat4, Vec3};

use super::instancing::{MAX_INSTANCED_BATCH, MAX_SURFACE_INSTANCES};
use super::pipeline::{MeshStore, Render3dStats};

pub const MAX_DIR_LIGHTS: usize = 4;
pub const MAX_POINT_LIGHTS: usize = 16;
pub const MAX_SPOT_LIGHTS: usize = 8;
const INSTANCE_LIT_STRIDE_BYTES: usize = 112; // Mat4 (64) + color (16) + pbr (16) + emissive (16)
const UNIFORM_BYTES: u64 = 1664;
const SKY_UNIFORM_BYTES: u64 = 144;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LightingEnvError {
    Invalid(&'static str),
    Budget(&'static str),
    MissingMesh(String),
}

impl std::fmt::Display for LightingEnvError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(msg) => write!(out, "invalid lighting-env input: {msg}"),
            Self::Budget(msg) => write!(out, "lighting-env budget exceeded: {msg}"),
            Self::MissingMesh(key) => write!(out, "missing mesh in store: {key}"),
        }
    }
}

impl std::error::Error for LightingEnvError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HemisphereLightDef {
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub energy: f32,
}

impl HemisphereLightDef {
    pub fn admit(
        sky_color: [f32; 3],
        ground_color: [f32; 3],
        energy: f32,
    ) -> Result<Self, LightingEnvError> {
        if !sky_color
            .into_iter()
            .chain(ground_color)
            .chain([energy])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("hemisphere light fields must be finite"));
        }
        if !(0.0..=8.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("hemisphere light energy must be in [0, 8]"));
        }
        Ok(Self {
            sky_color,
            ground_color,
            energy,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirLightDef {
    pub dir_to_light: Vec3,
    pub color: [f32; 3],
    pub energy: f32,
}

impl DirLightDef {
    pub fn admit(direction: [f32; 3], color: [f32; 3], energy: f32) -> Result<Self, LightingEnvError> {
        let dir = Vec3::from_array(direction);
        if !dir.is_finite() || !color.into_iter().chain([energy]).all(f32::is_finite) {
            return Err(LightingEnvError::Invalid("directional light fields must be finite"));
        }
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("directional light direction must be non-zero"));
        }
        if !(0.0..=8.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("directional light energy must be in [0, 8]"));
        }
        Ok(Self {
            dir_to_light: dir.normalize(),
            color,
            energy,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLightDef {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub energy: f32,
    pub distance: f32,
    pub decay: f32,
}

impl PointLightDef {
    pub fn admit(
        position: [f32; 3],
        color: [f32; 3],
        energy: f32,
        distance: f32,
        decay: f32,
    ) -> Result<Self, LightingEnvError> {
        if !position
            .into_iter()
            .chain(color)
            .chain([energy, distance, decay])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("point light fields must be finite"));
        }
        if !(0.0..=100.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("point light energy must be in [0, 100]"));
        }
        if distance < 0.0 || !(0.0..=4.0).contains(&decay) {
            return Err(LightingEnvError::Invalid("point light distance/decay out of domain"));
        }
        Ok(Self {
            position,
            color,
            energy,
            distance,
            decay,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpotLightDef {
    pub position: [f32; 3],
    pub dir_from_light: Vec3,
    pub color: [f32; 3],
    pub energy: f32,
    pub distance: f32,
    pub decay: f32,
    pub cos_inner: f32,
    pub cos_outer: f32,
}

impl SpotLightDef {
    #[allow(clippy::too_many_arguments)]
    pub fn admit(
        position: [f32; 3],
        target: [f32; 3],
        color: [f32; 3],
        energy: f32,
        distance: f32,
        decay: f32,
        angle: f32,
        penumbra: f32,
    ) -> Result<Self, LightingEnvError> {
        if !position
            .into_iter()
            .chain(target)
            .chain(color)
            .chain([energy, distance, decay, angle, penumbra])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("spot light fields must be finite"));
        }
        let dir = Vec3::from_array(target) - Vec3::from_array(position);
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("spot light target must differ from position"));
        }
        if !(0.0..=100.0).contains(&energy) {
            return Err(LightingEnvError::Invalid("spot light energy must be in [0, 100]"));
        }
        if distance < 0.0 || !(0.0..=4.0).contains(&decay) {
            return Err(LightingEnvError::Invalid("spot light distance/decay out of domain"));
        }
        if !(0.001..=1.569).contains(&angle) || !(0.0..=1.0).contains(&penumbra) {
            return Err(LightingEnvError::Invalid("spot light angle/penumbra out of domain"));
        }
        let cos_outer = angle.cos();
        let cos_inner = (angle * (1.0 - penumbra)).cos();
        Ok(Self {
            position,
            dir_from_light: dir.normalize(),
            color,
            energy,
            distance,
            decay,
            cos_inner,
            cos_outer,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyDef {
    pub sun_direction: Vec3,
    pub turbidity: f32,
    pub rayleigh: f32,
    pub mie_coefficient: f32,
    pub mie_directional_g: f32,
    pub exposure: f32,
}

impl SkyDef {
    pub fn admit(
        sun_direction: [f32; 3],
        turbidity: f32,
        rayleigh: f32,
        mie_coefficient: f32,
        mie_directional_g: f32,
        exposure: f32,
    ) -> Result<Self, LightingEnvError> {
        let dir = Vec3::from_array(sun_direction);
        if !dir.is_finite()
            || ![turbidity, rayleigh, mie_coefficient, mie_directional_g, exposure]
                .into_iter()
                .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("sky fields must be finite"));
        }
        if dir.length_squared() <= 1e-8 {
            return Err(LightingEnvError::Invalid("sky sun_direction must be non-zero"));
        }
        if !(1.0..=20.0).contains(&turbidity)
            || !(0.0..=10.0).contains(&rayleigh)
            || !(0.0..=0.1).contains(&mie_coefficient)
            || !(0.0..=0.999).contains(&mie_directional_g)
            || !(0.01..=4.0).contains(&exposure)
        {
            return Err(LightingEnvError::Invalid("sky parameters out of domain"));
        }
        Ok(Self {
            sun_direction: dir.normalize(),
            turbidity,
            rayleigh,
            mie_coefficient,
            mie_directional_g,
            exposure,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvLightKind {
    Room = 1,
    Sky = 2,
    Studio = 3,
}

impl EnvLightKind {
    pub fn parse(kind: &str) -> Result<Self, LightingEnvError> {
        match kind {
            "room" => Ok(Self::Room),
            "sky" => Ok(Self::Sky),
            "studio" => Ok(Self::Studio),
            _ => Err(LightingEnvError::Invalid("envLight kind must be room, sky, or studio")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvLightDef {
    pub kind: EnvLightKind,
    pub intensity: f32,
    pub sky_color: [f32; 3],
    pub horizon_color: [f32; 3],
    pub ground_color: [f32; 3],
}

impl EnvLightDef {
    pub fn admit(
        kind: &str,
        intensity: f32,
        sky_color: [f32; 3],
        horizon_color: [f32; 3],
        ground_color: [f32; 3],
    ) -> Result<Self, LightingEnvError> {
        let kind = EnvLightKind::parse(kind)?;
        if !sky_color
            .into_iter()
            .chain(horizon_color)
            .chain(ground_color)
            .chain([intensity])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("envLight fields must be finite"));
        }
        if !(0.0..=4.0).contains(&intensity) {
            return Err(LightingEnvError::Invalid("envLight intensity must be in [0, 4]"));
        }
        Ok(Self {
            kind,
            intensity,
            sky_color,
            horizon_color,
            ground_color,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogMode {
    Linear = 1,
    Exp2 = 2,
    Height = 3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogDef {
    pub mode: FogMode,
    pub color: [f32; 3],
    pub param_a: f32, // near or height_min
    pub param_b: f32, // far or height_max
    pub density: f32,
}

impl FogDef {
    pub fn admit(
        mode: &str,
        color: [f32; 3],
        near: f32,
        far: f32,
        density: f32,
        height_min: f32,
        height_max: f32,
    ) -> Result<Self, LightingEnvError> {
        if !color
            .into_iter()
            .chain([near, far, density, height_min, height_max])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("fog fields must be finite"));
        }
        let mode_enum = match mode {
            "linear" => FogMode::Linear,
            "exp2" => FogMode::Exp2,
            "height" => FogMode::Height,
            _ => return Err(LightingEnvError::Invalid("fog mode must be linear, exp2, or height")),
        };
        if !(0.0..=2.0).contains(&density) {
            return Err(LightingEnvError::Invalid("fog density must be in [0, 2]"));
        }
        match mode_enum {
            FogMode::Linear => {
                if near < 0.0 || near >= far {
                    return Err(LightingEnvError::Invalid("linear fog requires 0 <= near < far"));
                }
                Ok(Self {
                    mode: mode_enum,
                    color,
                    param_a: near,
                    param_b: far,
                    density,
                })
            }
            FogMode::Exp2 => Ok(Self {
                mode: mode_enum,
                color,
                param_a: near,
                param_b: far,
                density,
            }),
            FogMode::Height => {
                if height_min >= height_max {
                    return Err(LightingEnvError::Invalid("height fog requires height_min < height_max"));
                }
                Ok(Self {
                    mode: mode_enum,
                    color,
                    param_a: height_min,
                    param_b: height_max,
                    density,
                })
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstancedLitItem {
    pub model: Mat4,
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
}

impl InstancedLitItem {
    pub fn admit(
        model: Mat4,
        color: [f32; 4],
        metallic: f32,
        roughness: f32,
        emissive: [f32; 3],
    ) -> Result<Self, LightingEnvError> {
        if !model
            .to_cols_array()
            .into_iter()
            .chain(color)
            .chain(emissive)
            .chain([metallic, roughness])
            .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid("instance fields must be finite"));
        }
        if !(0.0..=1.0).contains(&color[3])
            || !(0.0..=1.0).contains(&metallic)
            || !(0.04..=1.0).contains(&roughness)
        {
            return Err(LightingEnvError::Invalid("instance alpha/metallic/roughness out of range"));
        }
        Ok(Self {
            model,
            color,
            metallic,
            roughness,
            emissive,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstancedLitBatch {
    pub mesh: (String, String),
    pub items: Vec<InstancedLitItem>,
}

impl InstancedLitBatch {
    pub fn admit(
        mesh: (String, String),
        items: Vec<InstancedLitItem>,
    ) -> Result<Self, LightingEnvError> {
        if items.is_empty() {
            return Err(LightingEnvError::Invalid("instanced batch cannot be empty"));
        }
        if items.len() > MAX_INSTANCED_BATCH {
            return Err(LightingEnvError::Budget("instanced batch exceeds 16384 instances"));
        }
        Ok(Self { mesh, items })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightingEnvFrame {
    pub eye_pos: Vec3,
    pub camera_vp: Option<Mat4>,
    pub hemisphere: Option<HemisphereLightDef>,
    pub directionals: Vec<DirLightDef>,
    pub points: Vec<PointLightDef>,
    pub spots: Vec<SpotLightDef>,
    pub sky: Option<SkyDef>,
    pub env: Option<EnvLightDef>,
    pub fog: Option<FogDef>,
    pub batches: Vec<InstancedLitBatch>,
    pub total_instances: usize,
}

impl LightingEnvFrame {
    #[allow(clippy::too_many_arguments)]
    pub fn admit(
        eye_pos: Vec3,
        camera_vp: Option<Mat4>,
        hemisphere: Option<HemisphereLightDef>,
        directionals: Vec<DirLightDef>,
        points: Vec<PointLightDef>,
        spots: Vec<SpotLightDef>,
        sky: Option<SkyDef>,
        env: Option<EnvLightDef>,
        fog: Option<FogDef>,
        batches: Vec<InstancedLitBatch>,
    ) -> Result<Self, LightingEnvError> {
        if !eye_pos.is_finite() {
            return Err(LightingEnvError::Invalid("camera eye must be finite"));
        }
        if let Some(vp) = &camera_vp {
            if !vp.to_cols_array().into_iter().all(f32::is_finite) {
                return Err(LightingEnvError::Invalid("camera_vp must be finite"));
            }
        }
        if directionals.len() > MAX_DIR_LIGHTS {
            return Err(LightingEnvError::Budget("directional lights exceed 4"));
        }
        if points.len() > MAX_POINT_LIGHTS {
            return Err(LightingEnvError::Budget("point lights exceed 16"));
        }
        if spots.len() > MAX_SPOT_LIGHTS {
            return Err(LightingEnvError::Budget("spot lights exceed 8"));
        }
        let mut total = 0usize;
        for batch in &batches {
            if batch.items.is_empty() {
                return Err(LightingEnvError::Invalid("instanced batch cannot be empty"));
            }
            if batch.items.len() > MAX_INSTANCED_BATCH {
                return Err(LightingEnvError::Budget("instanced batch exceeds 16384 instances"));
            }
            total = total
                .checked_add(batch.items.len())
                .filter(|n| *n <= MAX_SURFACE_INSTANCES)
                .ok_or(LightingEnvError::Budget("surface instances exceed 65536"))?;
        }
        Ok(Self {
            eye_pos,
            camera_vp,
            hemisphere,
            directionals,
            points,
            spots,
            sky,
            env,
            fog,
            batches,
            total_instances: total,
        })
    }
}

pub(super) struct LightingEnvGpu {
    pipelines: [wgpu::RenderPipeline; 4],
    sky_pipeline: wgpu::RenderPipeline,
    scene_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    sky_bind_group: wgpu::BindGroup,
    uniform_buf: wgpu::Buffer,
    sky_uniform_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    instance_capacity: usize,
}

impl LightingEnvGpu {
    pub(super) fn new(
        device: &wgpu::Device,
        target: wgpu::TextureFormat,
        texture_layout: &wgpu::BindGroupLayout,
    ) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d lighting env"),
            source: wgpu::ShaderSource::Wgsl(include_str!("lighting_env.wgsl").into()),
        });
        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp3d procedural sky"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sky.wgsl").into()),
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d lighting env uniform"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d sky uniform"),
            size: SKY_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_cap = 256usize;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d lighting env storage"),
            size: (initial_cap * INSTANCE_LIT_STRIDE_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d lighting env bgl"),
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
            ],
        });
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d sky bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = make_scene_bg(device, &scene_layout, &uniform_buf, &instance_buf);
        let sky_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d sky bg"),
            layout: &sky_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sky_uniform_buf.as_entire_binding(),
            }],
        });

        let plain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d lighting env plain layout"),
            bind_group_layouts: &[&scene_layout],
            push_constant_ranges: &[],
        });
        let textured_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d lighting env textured layout"),
            bind_group_layouts: &[&scene_layout, texture_layout],
            push_constant_ranges: &[],
        });
        let sky_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d sky layout"),
            bind_group_layouts: &[&sky_layout],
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
                label: Some("agp3d lighting env pipeline"),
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

        crate::renderer::record_pipeline_creation();
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp3d sky pipeline"),
            layout: Some(&sky_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: Some("vs_sky"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &targets,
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

        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "lighting_env",
                message,
            });
        }

        Ok(Self {
            pipelines,
            sky_pipeline,
            scene_layout,
            bind_group,
            sky_bind_group,
            uniform_buf,
            sky_uniform_buf,
            instance_buf,
            instance_capacity: initial_cap,
        })
    }

    pub(super) fn buffer_bytes(&self) -> u64 {
        self.uniform_buf.size() + self.sky_uniform_buf.size() + self.instance_buf.size()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        clear: [f32; 4],
        default_vp: &Mat4,
        store: &MeshStore,
        frame: &LightingEnvFrame,
        uploads: &UploadCounters,
    ) -> Result<Render3dStats, LightingEnvError> {
        let mut resolved = Vec::with_capacity(frame.batches.len());
        let mut first = 0u32;
        for batch in &frame.batches {
            let Some(mesh) = store.get(&batch.mesh.0, &batch.mesh.1) else {
                return Err(LightingEnvError::MissingMesh(format!(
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
            return Err(LightingEnvError::Budget("surface instances exceed 65536"));
        }

        if total > self.instance_capacity {
            let next_cap = total.next_power_of_two().min(MAX_SURFACE_INSTANCES);
            self.instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("agp3d lighting env storage"),
                size: (next_cap * INSTANCE_LIT_STRIDE_BYTES) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.bind_group =
                make_scene_bg(device, &self.scene_layout, &self.uniform_buf, &self.instance_buf);
            self.instance_capacity = next_cap;
        }

        let active_vp = frame.camera_vp.as_ref().unwrap_or(default_vp);
        let uniform_bytes = pack_scene_uniform(active_vp, frame);
        queue.write_buffer(&self.uniform_buf, 0, &uniform_bytes);
        uploads.record(uniform_bytes.len() as u64);

        if let Some(sky) = &frame.sky {
            let sky_bytes = pack_sky_uniform(active_vp, frame.eye_pos, sky, frame.fog.as_ref());
            queue.write_buffer(&self.sky_uniform_buf, 0, &sky_bytes);
            uploads.record(sky_bytes.len() as u64);
        }

        if total > 0 {
            let mut inst_bytes = Vec::with_capacity(total * INSTANCE_LIT_STRIDE_BYTES);
            for batch in &frame.batches {
                for item in &batch.items {
                    push_f32s(&mut inst_bytes, &item.model.to_cols_array());
                    push_f32s(&mut inst_bytes, &item.color);
                    push_f32s(&mut inst_bytes, &[item.metallic, item.roughness, 0.0, 0.0]);
                    push_f32s(
                        &mut inst_bytes,
                        &[item.emissive[0], item.emissive[1], item.emissive[2], 0.0],
                    );
                }
            }
            queue.write_buffer(&self.instance_buf, 0, &inst_bytes);
            uploads.record(inst_bytes.len() as u64);
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("agp3d lighting env frame"),
        });
        let mut draw_calls = 0u32;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp3d lighting env pass"),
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
            if frame.sky.is_some() {
                pass.set_pipeline(&self.sky_pipeline);
                pass.set_bind_group(0, &self.sky_bind_group, &[]);
                pass.draw(0..3, 0..1);
                draw_calls += 1;
            }
        }
        queue.submit([encoder.finish()]);
        Ok(Render3dStats {
            draw_calls,
            instances: total as u32,
            shadow_enabled: false,
        })
    }
}

fn push_f32s(out: &mut Vec<u8>, words: &[f32]) {
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn push_u32s(out: &mut Vec<u8>, words: &[u32; 4]) {
    for w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn pack_scene_uniform(vp: &Mat4, frame: &LightingEnvFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity(UNIFORM_BYTES as usize);
    push_f32s(&mut out, &vp.to_cols_array());
    push_f32s(&mut out, &[frame.eye_pos.x, frame.eye_pos.y, frame.eye_pos.z, 1.0]);
    push_u32s(
        &mut out,
        &[
            frame.directionals.len() as u32,
            frame.points.len() as u32,
            frame.spots.len() as u32,
            u32::from(frame.hemisphere.is_some()),
        ],
    );
    if let Some(h) = &frame.hemisphere {
        push_f32s(
            &mut out,
            &[h.sky_color[0], h.sky_color[1], h.sky_color[2], h.energy],
        );
        push_f32s(
            &mut out,
            &[h.ground_color[0], h.ground_color[1], h.ground_color[2], 0.0],
        );
    } else {
        push_f32s(&mut out, &[0.0; 8]);
    }

    if let Some(e) = &frame.env {
        push_f32s(&mut out, &[e.kind as u32 as f32, e.intensity, 0.0, 0.0]);
        push_f32s(&mut out, &[e.sky_color[0], e.sky_color[1], e.sky_color[2], 0.0]);
        push_f32s(
            &mut out,
            &[e.horizon_color[0], e.horizon_color[1], e.horizon_color[2], 0.0],
        );
        push_f32s(
            &mut out,
            &[e.ground_color[0], e.ground_color[1], e.ground_color[2], 0.0],
        );
    } else {
        push_f32s(&mut out, &[0.0; 16]);
    }

    if let Some(f) = &frame.fog {
        push_f32s(&mut out, &[f.color[0], f.color[1], f.color[2], f.mode as u32 as f32]);
        push_f32s(&mut out, &[f.param_a, f.param_b, f.density, 0.0]);
    } else {
        push_f32s(&mut out, &[0.0; 8]);
    }

    if let Some(s) = &frame.sky {
        push_f32s(
            &mut out,
            &[s.sun_direction.x, s.sun_direction.y, s.sun_direction.z, s.turbidity],
        );
        push_f32s(
            &mut out,
            &[s.rayleigh, s.mie_coefficient, s.mie_directional_g, s.exposure],
        );
    } else {
        push_f32s(&mut out, &[0.3, 0.4, -0.85, 4.0, 2.0, 0.005, 0.8, 0.5]);
    }

    for i in 0..MAX_DIR_LIGHTS {
        if let Some(d) = frame.directionals.get(i) {
            push_f32s(
                &mut out,
                &[d.dir_to_light.x, d.dir_to_light.y, d.dir_to_light.z, 0.0],
            );
            push_f32s(&mut out, &[d.color[0], d.color[1], d.color[2], d.energy]);
        } else {
            push_f32s(&mut out, &[0.0; 8]);
        }
    }
    for i in 0..MAX_POINT_LIGHTS {
        if let Some(p) = frame.points.get(i) {
            push_f32s(&mut out, &[p.position[0], p.position[1], p.position[2], p.distance]);
            push_f32s(&mut out, &[p.color[0], p.color[1], p.color[2], p.energy]);
            push_f32s(&mut out, &[p.decay, 0.0, 0.0, 0.0]);
        } else {
            push_f32s(&mut out, &[0.0; 12]);
        }
    }
    for i in 0..MAX_SPOT_LIGHTS {
        if let Some(sp) = frame.spots.get(i) {
            push_f32s(
                &mut out,
                &[sp.position[0], sp.position[1], sp.position[2], sp.distance],
            );
            push_f32s(
                &mut out,
                &[
                    sp.dir_from_light.x,
                    sp.dir_from_light.y,
                    sp.dir_from_light.z,
                    sp.cos_inner,
                ],
            );
            push_f32s(&mut out, &[sp.color[0], sp.color[1], sp.color[2], sp.energy]);
            push_f32s(&mut out, &[sp.decay, sp.cos_outer, 0.0, 0.0]);
        } else {
            push_f32s(&mut out, &[0.0; 16]);
        }
    }
    debug_assert_eq!(out.len(), UNIFORM_BYTES as usize);
    out
}

fn pack_sky_uniform(vp: &Mat4, eye_pos: Vec3, sky: &SkyDef, fog: Option<&FogDef>) -> Vec<u8> {
    let mut out = Vec::with_capacity(SKY_UNIFORM_BYTES as usize);
    let inv_vp = vp.inverse();
    push_f32s(&mut out, &inv_vp.to_cols_array());
    push_f32s(&mut out, &[eye_pos.x, eye_pos.y, eye_pos.z, 1.0]);
    push_f32s(
        &mut out,
        &[
            sky.sun_direction.x,
            sky.sun_direction.y,
            sky.sun_direction.z,
            sky.turbidity,
        ],
    );
    push_f32s(
        &mut out,
        &[sky.rayleigh, sky.mie_coefficient, sky.mie_directional_g, sky.exposure],
    );
    if let Some(f) = fog {
        push_f32s(&mut out, &[f.color[0], f.color[1], f.color[2], f.mode as u32 as f32]);
        push_f32s(&mut out, &[f.param_a, f.param_b, f.density, 0.0]);
    } else {
        push_f32s(&mut out, &[0.0; 8]);
    }
    debug_assert_eq!(out.len(), SKY_UNIFORM_BYTES as usize);
    out
}

fn make_scene_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    instance_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("agp3d lighting env bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: instance_buf.as_entire_binding(),
            },
        ],
    })
}
