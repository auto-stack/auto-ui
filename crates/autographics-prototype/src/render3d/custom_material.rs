//! Controlled Custom WGSL Material System (`age3d.compute-custom-wgsl.v1`, W3-2).
//!
//! Compiles preset or author WGSL fragments inside a controlled vertex/fragment
//! template, validates with `wgpu::ErrorFilter::Validation`, and retains the last
//! valid compiled pipeline on compilation error (`compile_ok = false`,
//! `fallback_active = true`, non-empty `last_error`) instead of crashing.

use std::collections::HashMap;

use glam::Mat4;

use crate::renderer::UploadCounters;

use super::lighting_env::LightingEnvError;
use super::pipeline::GpuMesh;
use super::postfx::HDR_FORMAT;

pub const MAX_CUSTOM_WGSL_BYTES: usize = 16_384;
const UNIFORM_BYTES: u64 = 240; // model(64) + vp(64) + eye_time(16) + base_color(16) + light_dir(16) + 4*vec4(64)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CustomMaterialPreset {
    Custom,
    Toon,
    Water,
    Hologram,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomMaterialSpec {
    pub id: String,
    pub mesh: (String, String),
    pub model: Mat4,
    pub preset: CustomMaterialPreset,
    pub wgsl_fragment: String,
    pub color: [f32; 4],
    pub u0: [f32; 4],
    pub u1: [f32; 4],
    pub u2: [f32; 4],
    pub u3: [f32; 4],
    pub transparent: bool,
    pub double_sided: bool,
}

impl CustomMaterialSpec {
    pub fn validate(&self) -> Result<(), LightingEnvError> {
        if self.wgsl_fragment.len() > MAX_CUSTOM_WGSL_BYTES {
            return Err(LightingEnvError::Budget(
                "customMaterial3d: wgsl_fragment exceeds 16384 bytes",
            ));
        }
        if !self.model.to_cols_array().into_iter().all(f32::is_finite)
            || !self
                .color
                .into_iter()
                .chain(self.u0)
                .chain(self.u1)
                .chain(self.u2)
                .chain(self.u3)
                .all(f32::is_finite)
        {
            return Err(LightingEnvError::Invalid(
                "customMaterial3d transforms and uniforms must be finite",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomMaterialCompileStatus {
    pub id: String,
    pub preset: &'static str,
    pub compile_ok: bool,
    pub fallback_active: bool,
    pub compile_attempts: u64,
    pub compile_errors: u64,
    pub last_error: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct PipelineSignature {
    preset: CustomMaterialPreset,
    wgsl_fragment: String,
    hdr: bool,
    transparent: bool,
    double_sided: bool,
    has_uv: bool,
}

struct MaterialSlot {
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    last_sig: PipelineSignature,
    compile_ok: bool,
    fallback_active: bool,
    compile_attempts: u64,
    compile_errors: u64,
    last_error: Option<String>,
}

pub struct CustomMaterialGpu {
    present_format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    slots: HashMap<String, MaterialSlot>,
}

impl CustomMaterialGpu {
    pub fn new(device: &wgpu::Device, present_format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp3d custom material bgl"),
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp3d custom material layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        Self {
            present_format,
            layout,
            pipeline_layout,
            slots: HashMap::new(),
        }
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        spec: &CustomMaterialSpec,
        mesh: &GpuMesh,
        active_vp: &Mat4,
        eye_pos: [f32; 3],
        time: f32,
        light_dir_energy: [f32; 4],
        hdr: bool,
        uploads: &UploadCounters,
    ) -> Result<(), LightingEnvError> {
        spec.validate()?;
        let sig = PipelineSignature {
            preset: spec.preset,
            wgsl_fragment: spec.wgsl_fragment.clone(),
            hdr,
            transparent: spec.transparent,
            double_sided: spec.double_sided,
            has_uv: mesh.has_uv,
        };

        if let Some(slot) = self.slots.get_mut(&spec.id) {
            if slot.last_sig != sig {
                slot.compile_attempts += 1;
                match compile_custom_pipeline(device, &self.pipeline_layout, self.present_format, &sig) {
                    Ok(pipe) => {
                        slot.pipeline = pipe;
                        slot.last_sig = sig;
                        slot.compile_ok = true;
                        slot.fallback_active = false;
                        slot.last_error = None;
                    }
                    Err(err) => {
                        // Retain previously valid pipeline (`保旧回退`) while recording the error.
                        slot.last_sig = sig;
                        slot.compile_ok = false;
                        slot.fallback_active = true;
                        slot.compile_errors += 1;
                        slot.last_error = Some(err);
                    }
                }
            }
            let uniform_bytes = pack_uniform(spec, active_vp, eye_pos, time, light_dir_energy);
            queue.write_buffer(&slot.uniform_buf, 0, &uniform_bytes);
            uploads.record(uniform_bytes.len() as u64);
            return Ok(());
        }

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp3d custom material uniform"),
            size: UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp3d custom material bg"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let (pipeline, compile_ok, fallback_active, compile_errors, last_error) =
            match compile_custom_pipeline(device, &self.pipeline_layout, self.present_format, &sig) {
                Ok(pipe) => (pipe, true, false, 0, None),
                Err(err) => {
                    let fallback_sig = PipelineSignature {
                        preset: CustomMaterialPreset::Toon,
                        wgsl_fragment: String::new(),
                        hdr,
                        transparent: false,
                        double_sided: spec.double_sided,
                        has_uv: mesh.has_uv,
                    };
                    let fallback_pipe = compile_custom_pipeline(
                        device,
                        &self.pipeline_layout,
                        self.present_format,
                        &fallback_sig,
                    )
                    .map_err(LightingEnvError::Shader)?;
                    (fallback_pipe, false, true, 1, Some(err))
                }
            };

        let uniform_bytes = pack_uniform(spec, active_vp, eye_pos, time, light_dir_energy);
        queue.write_buffer(&uniform_buf, 0, &uniform_bytes);
        uploads.record(uniform_bytes.len() as u64);

        self.slots.insert(
            spec.id.clone(),
            MaterialSlot {
                uniform_buf,
                bind_group,
                pipeline,
                last_sig: sig,
                compile_ok,
                fallback_active,
                compile_attempts: 1,
                compile_errors,
                last_error,
            },
        );
        Ok(())
    }

    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        id: &str,
        mesh: &'a GpuMesh,
    ) -> bool {
        let Some(slot) = self.slots.get(id) else {
            return false;
        };
        pass.set_pipeline(&slot.pipeline);
        pass.set_bind_group(0, &slot.bind_group, &[]);
        pass.set_vertex_buffer(0, mesh.vertex_buf.slice(..));
        pass.set_index_buffer(mesh.index_buf.slice(..), mesh.index_format);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        true
    }

    pub fn status(&self, id: &str, preset: CustomMaterialPreset) -> Option<CustomMaterialCompileStatus> {
        self.slots.get(id).map(|slot| CustomMaterialCompileStatus {
            id: id.to_string(),
            preset: match preset {
                CustomMaterialPreset::Custom => "custom",
                CustomMaterialPreset::Toon => "toon",
                CustomMaterialPreset::Water => "water",
                CustomMaterialPreset::Hologram => "hologram",
            },
            compile_ok: slot.compile_ok,
            fallback_active: slot.fallback_active,
            compile_attempts: slot.compile_attempts,
            compile_errors: slot.compile_errors,
            last_error: slot.last_error.clone(),
        })
    }
}

fn compile_custom_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    present_format: wgpu::TextureFormat,
    sig: &PipelineSignature,
) -> Result<wgpu::RenderPipeline, String> {
    let wgsl = build_wgsl_source(sig.preset, &sig.wgsl_fragment, sig.has_uv);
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
    let target_format = if sig.hdr { HDR_FORMAT } else { present_format };
    let blend = sig.transparent.then_some(wgpu::BlendState::ALPHA_BLENDING);

    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("agp3d custom material"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    crate::renderer::record_pipeline_creation();
    let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("agp3d custom material pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: if sig.has_uv { 48 } else { 40 },
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: if sig.has_uv { &attrs[..4] } else { &attrs[..3] },
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: if sig.double_sided || sig.transparent {
                None
            } else {
                Some(wgpu::Face::Back)
            },
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: !sig.transparent,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    if let Some(err) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
        return Err(err);
    }
    Ok(pipe)
}

fn build_wgsl_source(preset: CustomMaterialPreset, custom_body: &str, has_uv: bool) -> String {
    let vs_inputs = if has_uv {
        "@location(0) position: vec3<f32>,\n    @location(1) normal: vec3<f32>,\n    @location(2) color: vec4<f32>,\n    @location(3) uv: vec2<f32>,"
    } else {
        "@location(0) position: vec3<f32>,\n    @location(1) normal: vec3<f32>,\n    @location(2) color: vec4<f32>,"
    };
    let vs_uv_expr = if has_uv {
        "in.uv"
    } else {
        "in.position.xz * 0.5 + vec2<f32>(0.5, 0.5)"
    };
    let wave_disp = if preset == CustomMaterialPreset::Water {
        "let wave = sin(in.position.x * 3.0 + time * 2.2) * cos(in.position.z * 2.6 - time * 1.7) * 0.08 * max(mat.u0.x, 0.2);\n    pos.y = pos.y + wave;"
    } else {
        ""
    };

    let frag_body = if preset == CustomMaterialPreset::Custom && !custom_body.trim().is_empty() {
        custom_body.to_string()
    } else {
        match preset {
            CustomMaterialPreset::Toon | CustomMaterialPreset::Custom => TOON_BODY.to_string(),
            CustomMaterialPreset::Water => WATER_BODY.to_string(),
            CustomMaterialPreset::Hologram => HOLOGRAM_BODY.to_string(),
        }
    };

    format!(
        r#"struct CustomMatUniform {{
    model: mat4x4<f32>,
    vp: mat4x4<f32>,
    eye_time: vec4<f32>,
    base_color: vec4<f32>,
    light_dir_energy: vec4<f32>,
    u0: vec4<f32>,
    u1: vec4<f32>,
    u2: vec4<f32>,
    u3: vec4<f32>,
}};

@group(0) @binding(0) var<uniform> mat: CustomMatUniform;

struct VertexIn {{
    {vs_inputs}
}};

struct CustomVarying {{
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) local_pos: vec3<f32>,
}};

fn safe_norm(v: vec3<f32>) -> vec3<f32> {{
    let l2 = dot(v, v);
    if l2 > 1e-8 {{
        return v * inverseSqrt(l2);
    }}
    return vec3<f32>(0.0, 1.0, 0.0);
}}

@vertex
fn vs_main(in: VertexIn) -> CustomVarying {{
    let time = mat.eye_time.w;
    var pos = in.position;
    {wave_disp}
    let world = mat.model * vec4<f32>(pos, 1.0);
    let n_world = safe_norm((mat.model * vec4<f32>(in.normal, 0.0)).xyz);
    var out: CustomVarying;
    out.clip = mat.vp * world;
    out.world_pos = world.xyz;
    out.normal = n_world;
    out.uv = {vs_uv_expr};
    out.local_pos = pos;
    return out;
}}

fn eval_custom_fragment(in: CustomVarying) -> vec4<f32> {{
    let time = mat.eye_time.w;
    let eye_pos = mat.eye_time.xyz;
    let base_color = mat.base_color;
    let light_dir = safe_norm(mat.light_dir_energy.xyz);
    let u0 = mat.u0;
    let u1 = mat.u1;
    let u2 = mat.u2;
    let u3 = mat.u3;
    {frag_body}
}}

@fragment
fn fs_main(in: CustomVarying) -> @location(0) vec4<f32> {{
    return eval_custom_fragment(in);
}}
"#
    )
}

const TOON_BODY: &str = r#"
    let n = safe_norm(in.normal);
    let v = safe_norm(eye_pos - in.world_pos);
    let ndl = max(dot(n, light_dir), 0.0);
    let bands = select(select(0.28, 0.62, ndl > 0.25), 1.0, ndl > 0.65);
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.35;
    let tint = mix(base_color.rgb, u0.rgb, clamp(u0.a, 0.0, 1.0));
    return vec4<f32>(tint * bands + vec3<f32>(rim), base_color.a);
"#;

const WATER_BODY: &str = r#"
    let n = safe_norm(in.normal + vec3<f32>(
        sin(in.world_pos.x * 4.0 + time * 2.5) * 0.14,
        0.0,
        cos(in.world_pos.z * 3.8 - time * 2.1) * 0.14
    ));
    let v = safe_norm(eye_pos - in.world_pos);
    let h = safe_norm(light_dir + v);
    let fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.5);
    let spec = pow(max(dot(n, h), 0.0), 48.0) * 0.85;
    let deep = mix(base_color.rgb, vec3<f32>(0.08, 0.42, 0.62), 0.5);
    let crest = vec3<f32>(0.68, 0.92, 1.0);
    let col = mix(deep, crest, fresnel * 0.75) + vec3<f32>(spec);
    return vec4<f32>(col, clamp(base_color.a * (0.65 + 0.35 * fresnel), 0.25, 0.96));
"#;

const HOLOGRAM_BODY: &str = r#"
    let n = safe_norm(in.normal);
    let v = safe_norm(eye_pos - in.world_pos);
    let fresnel = pow(1.0 - abs(dot(n, v)), 2.2);
    let scan = 0.55 + 0.45 * sin(in.world_pos.y * 18.0 - time * 6.0);
    let col = mix(base_color.rgb, u0.rgb, 0.5) * (0.45 + 0.95 * fresnel) * scan;
    let alpha = clamp((0.28 + 0.68 * fresnel) * scan * base_color.a, 0.15, 0.95);
    return vec4<f32>(col, alpha);
"#;

fn pack_uniform(
    spec: &CustomMaterialSpec,
    active_vp: &Mat4,
    eye_pos: [f32; 3],
    time: f32,
    light_dir_energy: [f32; 4],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(UNIFORM_BYTES as usize);
    for v in spec.model.to_cols_array() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in active_vp.to_cols_array() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [eye_pos[0], eye_pos[1], eye_pos[2], time] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in spec.color {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in light_dir_energy {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in spec.u0.into_iter().chain(spec.u1).chain(spec.u2).chain(spec.u3) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}
