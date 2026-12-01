//! Opaque metallic-roughness v1, sharing the scene's mesh and shadow owner.

use super::light::{shadow_vp_look_at, SHADOW_RADIUS_MAX};
use super::pipeline::{LightDef, MAX_INSTANCES};
use crate::renderer::error::RendererError;
use glam::{Mat4, Vec3};

pub const MAX_LIGHTS: usize = 4;
const LIGHT_BYTES: u64 = 16 * (3 + 2 * MAX_LIGHTS as u64);
const MATERIAL_BYTES: u64 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PbrError {
    Invalid(&'static str),
    Unsupported(&'static str),
    Budget(&'static str),
}

impl std::fmt::Display for PbrError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => write!(out, "invalid PBR: {reason}"),
            Self::Unsupported(reason) => write!(out, "unsupported PBR: {reason}"),
            Self::Budget(reason) => write!(out, "PBR resource limit: {reason}"),
        }
    }
}

impl std::error::Error for PbrError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PbrMaterial {
    base_color_linear: [f32; 3],
    metallic: f32,
    roughness: f32,
    emissive: [f32; 3],
}

impl PbrMaterial {
    pub fn admit(
        base_color_linear: [f32; 3],
        metallic: f32,
        roughness: f32,
        emissive: [f32; 3],
        alpha: f32,
    ) -> Result<Self, PbrError> {
        if !base_color_linear
            .into_iter()
            .chain(emissive)
            .chain([metallic, roughness, alpha])
            .all(f32::is_finite)
        {
            return Err(PbrError::Invalid("material fields must be finite"));
        }
        if alpha != 1.0 {
            return Err(PbrError::Unsupported("opaque materials require alpha 1"));
        }
        if !(0.0..=1.0).contains(&metallic) {
            return Err(PbrError::Unsupported("metallic must be in [0, 1]"));
        }
        if !(0.04..=1.0).contains(&roughness) {
            return Err(PbrError::Unsupported("roughness must be in [0.04, 1]"));
        }
        Ok(Self {
            base_color_linear,
            metallic,
            roughness,
            emissive,
        })
    }

    pub(super) fn words(self) -> [[f32; 4]; 2] {
        [
            word(self.base_color_linear, self.metallic),
            word(self.emissive, self.roughness),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLight {
    direction: Vec3,
    color: [f32; 3],
    energy: f32,
}

impl DirectionalLight {
    pub fn admit(direction: [f32; 3], color: [f32; 3], energy: f32) -> Result<Self, PbrError> {
        let direction = Vec3::from_array(direction);
        if !direction.is_finite() || !color.into_iter().chain([energy]).all(f32::is_finite) {
            return Err(PbrError::Invalid("light fields must be finite"));
        }
        let magnitude = direction.abs().max_element();
        if magnitude == 0.0 {
            return Err(PbrError::Invalid("direction must be nonzero"));
        }
        if !(0.0..=4.0).contains(&energy) {
            return Err(PbrError::Unsupported("energy must be in [0, 4]"));
        }
        let [x, y, z] = direction.to_array();
        let direction = Vec3::new(x / magnitude, y / magnitude, z / magnitude).normalize();
        Ok(Self {
            direction,
            color,
            energy,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DirectionalSet {
    lights: Vec<DirectionalLight>,
    ambient: [f32; 3],
    eye: [f32; 3],
    caster: Option<usize>,
    shadow_vp: Mat4,
}

impl DirectionalSet {
    /// Shadow bounds are the scene center and the radius of its enclosing sphere.
    pub fn admit(
        lights: Vec<DirectionalLight>,
        caster: Option<usize>,
        ambient: [f32; 3],
        eye: [f32; 3],
        shadow_bounds: (Vec3, f32),
    ) -> Result<Self, PbrError> {
        if !(1..=MAX_LIGHTS).contains(&lights.len()) {
            return Err(PbrError::Unsupported(
                "one to four directional lights are required",
            ));
        }
        if !ambient.into_iter().chain(eye).all(f32::is_finite) {
            return Err(PbrError::Invalid("ambient and eye must be finite"));
        }
        let shadow_vp = if let Some(index) = caster {
            let direction = lights
                .get(index)
                .ok_or(PbrError::Unsupported(
                    "shadow caster index is outside the light set",
                ))?
                .direction;
            let (center, radius) = shadow_bounds;
            if !center.is_finite() || !radius.is_finite() {
                return Err(PbrError::Invalid("shadow bounds must be finite"));
            }
            if !(0.0..=SHADOW_RADIUS_MAX).contains(&radius) || radius == 0.0 {
                return Err(PbrError::Unsupported("shadow radius must be in (0, 32]"));
            }
            shadow_vp_look_at(direction, center, radius, 1.0, 160.0)
                .map_err(|_| PbrError::Invalid("invalid shadow view-projection"))?
        } else {
            Mat4::IDENTITY
        };
        Ok(Self {
            lights,
            ambient,
            eye,
            caster,
            shadow_vp,
        })
    }

    pub(super) fn shadow(&self) -> Option<LightDef> {
        self.caster.map(|index| {
            let caster = self.lights[index];
            LightDef {
                dir_to_light: caster.direction,
                color: caster.color,
                energy: caster.energy,
                shadow_vp: self.shadow_vp,
                shadow_bias: 0.0005,
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpaquePbrFrame {
    pub(super) lighting: DirectionalSet,
    pub(super) materials: Vec<PbrMaterial>,
}

impl OpaquePbrFrame {
    /// Materials are indexed in the same order as the scene's mesh instances.
    pub fn admit(lighting: DirectionalSet, materials: Vec<PbrMaterial>) -> Result<Self, PbrError> {
        if materials.len() > MAX_INSTANCES {
            return Err(PbrError::Budget("draw material buffer"));
        }
        Ok(Self {
            lighting,
            materials,
        })
    }

    pub fn has_shadow_caster(&self) -> bool {
        self.lighting.caster.is_some()
    }

    pub fn update_shadow_bounds(&mut self, bounds: (Vec3, f32)) -> Result<(), PbrError> {
        self.lighting = DirectionalSet::admit(
            self.lighting.lights.clone(), self.lighting.caster,
            self.lighting.ambient, self.lighting.eye, bounds,
        )?;
        Ok(())
    }
}

pub(super) struct PbrGpu {
    pipelines: [wgpu::RenderPipeline; 8],
    pub(super) binding: wgpu::BindGroup,
    light: wgpu::Buffer,
    materials: wgpu::Buffer,
}

impl PbrGpu {
    pub(super) fn new(
        device: &wgpu::Device,
        common_shader: &str,
        scene_layout: &wgpu::BindGroupLayout,
        texture_layout: &wgpu::BindGroupLayout,
        target: wgpu::TextureFormat,
    ) -> Result<Self, RendererError> {
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let light = buffer(
            "opaque PBR lights",
            LIGHT_BYTES,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let materials = buffer(
            "opaque PBR materials",
            MATERIAL_BYTES * MAX_INSTANCES as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let binding_entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            count: None,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("opaque PBR values"),
            entries: &[
                binding_entry(0, wgpu::BufferBindingType::Uniform),
                binding_entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
            ],
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("opaque PBR values"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: light.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: materials.as_entire_binding(),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("opaque PBR v1"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{common_shader}\n{}", include_str!("pbr.wgsl")).into(),
            ),
        });
        let plain = [scene_layout, &layout];
        let textured = [scene_layout, &layout, texture_layout];
        let layouts = [plain.as_slice(), textured.as_slice()].map(|layouts| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("opaque PBR pipeline layout"),
                bind_group_layouts: layouts,
                push_constant_ranges: &[],
            })
        });
        let attributes = [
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
        let pipelines = std::array::from_fn(|i| {
            let textured = usize::from(i & 2 != 0);
            crate::renderer::record_pipeline_creation();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("opaque PBR color"),
                layout: Some(&layouts[textured]),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(["vs_pbr", "vs_pbr_textured"][textured]),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: 40 + 8 * textured as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attributes[..2 + textured],
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(["fs_pbr", "fs_pbr_textured"][textured]),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    front_face: if i & 4 == 0 {
                        wgpu::FrontFace::Ccw
                    } else {
                        wgpu::FrontFace::Cw
                    },
                    cull_mode: if i & 1 == 0 {
                        Some(wgpu::Face::Back)
                    } else {
                        None
                    },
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
                stage: "opaque PBR",
                message,
            });
        }
        Ok(Self {
            pipelines,
            binding,
            light,
            materials,
        })
    }

    pub(super) fn pipeline(&self, kind: usize, flipped: bool) -> &wgpu::RenderPipeline {
        &self.pipelines[kind + 4 * usize::from(flipped)]
    }

    pub(super) fn owned_bytes(&self) -> u64 {
        self.light.size() + self.materials.size()
    }

    pub(super) fn write(
        &self,
        queue: &wgpu::Queue,
        frame: &OpaquePbrFrame,
        materials: &[[[f32; 4]; 2]],
    ) -> u64 {
        let mut words = [[0.0; 4]; 3 + 2 * MAX_LIGHTS];
        let lighting = &frame.lighting;
        words[0] = word(lighting.eye, 0.0);
        words[1] = word(lighting.ambient, 0.0);
        for (index, light) in lighting.lights.iter().enumerate() {
            words[2 + index * 2] = word(light.direction.to_array(), 0.0);
            words[3 + index * 2] = word(light.color, light.energy);
        }
        words[2 + 2 * MAX_LIGHTS] = [
            lighting.lights.len() as f32,
            lighting.caster.map_or(-1., |index| index as f32),
            0.,
            0.,
        ];
        queue.write_buffer(&self.light, 0, &f32_bytes(words.into_iter().flatten()));
        if !materials.is_empty() {
            queue.write_buffer(
                &self.materials,
                0,
                &f32_bytes(materials.iter().flatten().flatten().copied()),
            );
        }
        LIGHT_BYTES + materials.len() as u64 * MATERIAL_BYTES
    }
}

fn word([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
    [x, y, z, w]
}

fn f32_bytes(values: impl Iterator<Item = f32>) -> Vec<u8> {
    values.flat_map(f32::to_ne_bytes).collect()
}
