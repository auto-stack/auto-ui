//! GPU Compute (`@compute @workgroup_size(64)`) 2D Particle System (`W2D-7`)
//! supporting up to 16,384 GPU-simulated particles with zero CPU per-particle readback
//! and Alpha / Additive instanced quad rendering.

use serde::{Deserialize, Serialize};

use super::sdf2d::GpuSdf2dPass;
use crate::renderer::{error::RendererError, GpuDevice};

pub const MAX_GPU_PARTICLES_2D: u32 = 16384;
const PARTICLE_STRIDE_BYTES: usize = 64; // 4 x vec4<f32>

/// Seasonal and combat VFX presets for [`GpuParticles2dSystem`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuParticlePreset {
    SpringPetals,
    SummerFireflies,
    AutumnLeaves,
    WinterSnow,
    ArcaneSparks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuParticles2dConfig {
    pub count: u32,
    pub origin: [f32; 2],
    pub box_extents: [f32; 2],
    pub vel_min: [f32; 2],
    pub vel_max: [f32; 2],
    pub gravity: [f32; 2],
    pub wind: [f32; 2],
    pub turbulence: f32,
    pub lifetime_range: [f32; 2],
    pub size_range: [f32; 2],
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    pub additive: bool,
    pub seed: u32,
    /// `0` = soft disc, `1` = petal, `2` = diamond spark, `3` = snowflake
    pub shape: u32,
    pub flipbook_cols: u32,
    pub flipbook_rows: u32,
    pub flipbook_fps: f32,
    pub trail_length: f32,
    pub collision_enabled: bool,
    pub collision_bounce: f32,
    pub collision_friction: f32,
    pub floor_y: Option<f32>,
    pub sub_emitter_burst: bool,
}

impl Default for GpuParticles2dConfig {
    fn default() -> Self {
        Self::preset(GpuParticlePreset::SpringPetals, [0.0, 0.0], [10.0, 6.0], 2048)
    }
}

impl GpuParticles2dConfig {
    pub fn preset(
        preset: GpuParticlePreset,
        origin: [f32; 2],
        box_extents: [f32; 2],
        count: u32,
    ) -> Self {
        let count = count.clamp(1, MAX_GPU_PARTICLES_2D);
        let mk = |vel_min, vel_max, gravity, wind, turbulence, lifetime_range, size_range, color_start, color_end, additive, seed, shape| Self {
            count,
            origin,
            box_extents,
            vel_min,
            vel_max,
            gravity,
            wind,
            turbulence,
            lifetime_range,
            size_range,
            color_start,
            color_end,
            additive,
            seed,
            shape,
            flipbook_cols: 1,
            flipbook_rows: 1,
            flipbook_fps: 0.0,
            trail_length: 0.0,
            collision_enabled: false,
            collision_bounce: 0.65,
            collision_friction: 0.15,
            floor_y: None,
            sub_emitter_burst: false,
        };
        match preset {
            GpuParticlePreset::SpringPetals => mk([0.4, 0.6], [1.6, 1.9], [0.0, 0.08], [0.65, 0.0], 1.1, [2.2, 4.6], [0.08, 0.16], [1.0, 0.72, 0.84, 0.92], [1.0, 0.88, 0.94, 0.0], false, 0x51A7, 1),
            GpuParticlePreset::SummerFireflies => mk([-0.45, -0.45], [0.45, 0.45], [0.0, -0.05], [0.1, -0.05], 1.6, [1.8, 3.8], [0.09, 0.19], [0.78, 1.0, 0.36, 0.95], [1.0, 0.94, 0.45, 0.0], true, 0xF1AE, 0),
            GpuParticlePreset::AutumnLeaves => mk([-0.6, 0.9], [1.2, 2.2], [0.0, 0.18], [0.85, 0.0], 1.4, [2.0, 4.2], [0.10, 0.18], [0.96, 0.52, 0.18, 0.95], [0.76, 0.24, 0.12, 0.0], false, 0xAEAF, 1),
            GpuParticlePreset::WinterSnow => mk([-0.5, 1.4], [0.5, 2.8], [0.0, 0.12], [0.25, 0.0], 0.9, [2.0, 4.0], [0.06, 0.14], [0.95, 0.98, 1.0, 0.95], [0.82, 0.92, 1.0, 0.0], false, 0x50FE, 3),
            GpuParticlePreset::ArcaneSparks => mk([-1.4, -1.8], [1.4, 0.6], [0.0, -0.35], [0.0, 0.0], 2.0, [0.9, 2.1], [0.08, 0.18], [0.42, 0.92, 1.0, 1.0], [0.68, 0.45, 1.0, 0.0], true, 0xA4CA, 2),
        }
    }
}

const GPU_PARTICLES_COMPUTE_SHADER: &str = r#"
struct SimUniforms {
    origin_box: vec4<f32>,    // ox, oy, ex, ey
    vel_bounds: vec4<f32>,    // vmin_x, vmin_y, vmax_x, vmax_y
    forces: vec4<f32>,        // gx, gy, wx, wy
    life_size: vec4<f32>,     // lmin, lmax, smin, smax
    col_start: vec4<f32>,
    col_end: vec4<f32>,
    step_cfg: vec4<f32>,      // dt, turb, time_sec, count_f32
    u_cfg: vec4<u32>,         // count, seed, shape, sdf_grid
    sdf_bounds: vec4<f32>,    // x0, y0, inv_w, inv_h
    phys_cfg: vec4<f32>,      // bounce, friction, floor_y, trail_len
    u_cfg2: vec4<u32>,        // collision_flags (bit0=coll,bit1=sub), cols, rows, has_floor
};

struct Particle {
    pos_vel: vec4<f32>,       // x, y, vx, vy
    life_size: vec4<f32>,     // age, max_life, size, angle
    col_start: vec4<f32>,
    col_end: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> sim: SimUniforms;

@group(0) @binding(1)
var<storage, read_write> particles: array<Particle>;

@group(0) @binding(2)
var sdf_tex: texture_2d<f32>;

fn hash_u32(x: u32) -> u32 {
    var v = x * 747796405u + 2891336453u;
    v = ((v >> ((v >> 28u) + 4u)) ^ v) * 277803737u;
    return (v >> 22u) ^ v;
}

fn rand01(idx: u32, stream: u32) -> f32 {
    let h = hash_u32(idx * 17u + stream * 1013u + sim.u_cfg.y * 7919u);
    return f32(h & 0x00FFFFFFu) / 16777215.0;
}

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= sim.u_cfg.x {
        return;
    }

    var p = particles[idx];
    let dt = clamp(sim.step_cfg.x, 0.0, 0.1);
    p.life_size.x += dt;

    if p.life_size.y <= 0.001 || p.life_size.x >= p.life_size.y {
        let rx = rand01(idx, 1u) * 2.0 - 1.0;
        let ry = rand01(idx, 2u) * 2.0 - 1.0;
        let rvx = rand01(idx, 3u);
        let rvy = rand01(idx, 4u);
        let rl = rand01(idx, 5u);
        let rs = rand01(idx, 6u);
        let max_l = mix(sim.life_size.x, sim.life_size.y, rl);
        let init_age = select(0.0, rl * max_l * 0.9, p.life_size.y <= 0.001);
        p.pos_vel = vec4<f32>(
            sim.origin_box.x + rx * sim.origin_box.z,
            sim.origin_box.y + ry * sim.origin_box.w,
            mix(sim.vel_bounds.x, sim.vel_bounds.z, rvx),
            mix(sim.vel_bounds.y, sim.vel_bounds.w, rvy),
        );
        p.life_size = vec4<f32>(init_age, max_l, mix(sim.life_size.z, sim.life_size.w, rs), rand01(idx, 7u) * 6.28318);
        p.col_start = sim.col_start;
        p.col_end = sim.col_end;
    } else {
        let t = sim.step_cfg.z + f32(idx) * 0.13;
        let turb = sim.step_cfg.y;
        let sway = sin(t * 2.4) * turb * 0.35;
        p.pos_vel.z += (sim.forces.x + sway) * dt;
        p.pos_vel.w += sim.forces.y * dt;
        p.pos_vel.x += (p.pos_vel.z + sim.forces.z) * dt;
        p.pos_vel.y += (p.pos_vel.w + sim.forces.w) * dt;
        p.life_size.w += dt * (1.2 + turb * 0.5);

        if (sim.u_cfg2.x & 1u) != 0u {
            var bounced = false;
            if sim.u_cfg2.w == 1u && p.pos_vel.y >= sim.phys_cfg.z && p.pos_vel.w > 0.0 {
                p.pos_vel.y = sim.phys_cfg.z - 0.01;
                p.pos_vel.w = -abs(p.pos_vel.w) * sim.phys_cfg.x;
                p.pos_vel.z *= (1.0 - sim.phys_cfg.y);
                bounced = true;
            }
            if sim.u_cfg.w > 1u {
                let u = clamp((p.pos_vel.x - sim.sdf_bounds.x) * sim.sdf_bounds.z, 0.0, 0.999);
                let v = clamp((p.pos_vel.y - sim.sdf_bounds.y) * sim.sdf_bounds.w, 0.0, 0.999);
                let tx = i32(u * f32(sim.u_cfg.w));
                let ty = i32(v * f32(sim.u_cfg.w));
                let sample_sdf = textureLoad(sdf_tex, vec2<i32>(tx, ty), 0);
                if sample_sdf.w > 0.5 && sample_sdf.x < p.life_size.z * 1.4 {
                    let n = normalize(sample_sdf.yz + vec2<f32>(1e-5, -1e-5));
                    let vn = dot(p.pos_vel.zw, n);
                    if vn < 0.0 {
                        let refl = p.pos_vel.zw - (1.0 + sim.phys_cfg.x) * vn * n;
                        p.pos_vel.z = refl.x * (1.0 - sim.phys_cfg.y);
                        p.pos_vel.w = refl.y * (1.0 - sim.phys_cfg.y);
                        p.pos_vel.x += n.x * (p.life_size.z * 1.4 - sample_sdf.x + 0.02);
                        p.pos_vel.y += n.y * (p.life_size.z * 1.4 - sample_sdf.x + 0.02);
                        bounced = true;
                    }
                }
            }
            if bounced && (sim.u_cfg2.x & 2u) != 0u {
                p.col_start = vec4<f32>(1.0, 0.92, 0.55, 1.0);
                p.life_size.z *= 1.15;
            }
        }
    }

    particles[idx] = p;
}
"#;

const GPU_PARTICLES_RENDER_SHADER: &str = r#"
struct RenderUniforms {
    camera: mat4x4<f32>,
    cfg_u32: vec4<u32>, // shape, cols, rows, 0
    cfg_f32: vec4<f32>, // trail_length, flipbook_fps, time_sec, 0
};

struct Particle {
    pos_vel: vec4<f32>,
    life_size: vec4<f32>,
    col_start: vec4<f32>,
    col_end: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: RenderUniforms;

@group(0) @binding(1)
var<storage, read> particles: array<Particle>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) angle: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let p = particles[ii];
    let corner = vec2<f32>(
        f32((vi << 1u) & 2u) - 1.0,
        f32(vi & 2u) - 1.0,
    );
    var world = p.pos_vel.xy;
    if uniforms.cfg_f32.x > 0.001 && length(p.pos_vel.zw) > 0.05 {
        let dir = normalize(p.pos_vel.zw);
        let perp = vec2<f32>(-dir.y, dir.x);
        let streak = length(p.pos_vel.zw) * uniforms.cfg_f32.x;
        world = p.pos_vel.xy + dir * (corner.x * (p.life_size.z + streak * 0.5)) + perp * (corner.y * p.life_size.z);
    } else {
        let ang = p.life_size.w;
        let c = cos(ang);
        let s = sin(ang);
        let r = vec2<f32>(corner.x * c - corner.y * s, corner.x * s + corner.y * c) * p.life_size.z;
        world = p.pos_vel.xy + r;
    }
    let age_t = clamp(p.life_size.x / max(p.life_size.y, 0.001), 0.0, 1.0);
    let col = mix(p.col_start, p.col_end, age_t);

    var out: VsOut;
    out.position = uniforms.camera * vec4<f32>(world, 0.0, 1.0);
    out.local = corner;
    out.color = col;
    out.angle = p.life_size.w;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let shape = uniforms.cfg_u32.x;
    var mask = 0.0;
    if shape == 0u {
        let d = length(in.local);
        mask = 1.0 - smoothstep(0.35, 1.0, d);
    } else if shape == 1u {
        // Petal / leaf oval
        let q = vec2<f32>(in.local.x * 0.9, in.local.y * 1.45);
        mask = 1.0 - smoothstep(0.65, 1.0, length(q));
    } else if shape == 2u {
        // Sharp diamond spark
        let d = abs(in.local.x) + abs(in.local.y);
        mask = 1.0 - smoothstep(0.55, 1.0, d);
    } else {
        // Crisp 4-point snowflake star
        let d = length(in.local);
        let arms = min(abs(in.local.x), abs(in.local.y));
        let star = (1.0 - smoothstep(0.25, 0.95, d)) * (1.0 - smoothstep(0.18, 0.45, arms));
        mask = clamp(star + (1.0 - smoothstep(0.15, 0.5, d)), 0.0, 1.0);
    }
    let a = in.color.a * mask;
    if a < 0.01 {
        discard;
    }
    return vec4<f32>(in.color.rgb, a);
}
"#;

/// GPU Compute-simulated + Instanced Quad 2D particle system (`MAX_GPU_PARTICLES_2D = 16384`).
pub struct GpuParticles2dSystem {
    compute_pipeline: wgpu::ComputePipeline,
    alpha_pipeline: wgpu::RenderPipeline,
    additive_pipeline: wgpu::RenderPipeline,
    sim_buf: wgpu::Buffer,
    render_buf: wgpu::Buffer,
    particle_buf: wgpu::Buffer,
    compute_bgl: wgpu::BindGroupLayout,
    _dummy_sdf_tex: wgpu::Texture,
    compute_bg: wgpu::BindGroup,
    render_bg: wgpu::BindGroup,
    pub config: GpuParticles2dConfig,
    capacity: u32,
    elapsed_sec: f32,
}

impl GpuParticles2dSystem {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
        config: GpuParticles2dConfig,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let capacity = MAX_GPU_PARTICLES_2D;

        let cs_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp gpu_particles2d compute"),
            source: wgpu::ShaderSource::Wgsl(GPU_PARTICLES_COMPUTE_SHADER.into()),
        });
        let rs_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp gpu_particles2d render"),
            source: wgpu::ShaderSource::Wgsl(GPU_PARTICLES_RENDER_SHADER.into()),
        });

        let sim_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp gpu_particles2d sim_u"),
            size: 192,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let render_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp gpu_particles2d ren_u"),
            size: 96,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let particle_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp gpu_particles2d storage"),
            size: (capacity as usize * PARTICLE_STRIDE_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let dummy_sdf_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("agp gpu_particles2d dummy sdf"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut init_px = [0u8; 16];
        for (i, f) in [999.0f32, 0.0, -1.0, 0.0].iter().enumerate() {
            init_px[i * 4..i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &dummy_sdf_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &init_px,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(16),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_sdf_view = dummy_sdf_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let compute_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp gpu_particles2d compute bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let compute_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp gpu_particles2d compute bg"),
            layout: &compute_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sim_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: particle_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&dummy_sdf_view),
                },
            ],
        });

        let render_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp gpu_particles2d render bgl"),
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
        let render_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp gpu_particles2d render bg"),
            layout: &render_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: render_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: particle_buf.as_entire_binding(),
                },
            ],
        });

        let c_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp gpu_particles2d c_layout"),
            bind_group_layouts: &[&compute_bgl],
            push_constant_ranges: &[],
        });
        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("agp gpu_particles2d cs"),
            layout: Some(&c_layout),
            module: &cs_mod,
            entry_point: Some("cs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });

        let r_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp gpu_particles2d r_layout"),
            bind_group_layouts: &[&render_bgl],
            push_constant_ranges: &[],
        });

        let mk_render = |label: &'static str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&r_layout),
                vertex: wgpu::VertexState {
                    module: &rs_mod,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &rs_mod,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let alpha_pipeline = mk_render("agp gpu_particles2d alpha", wgpu::BlendState::ALPHA_BLENDING);
        let additive_pipeline = mk_render(
            "agp gpu_particles2d add",
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
            },
        );

        let mut cfg = config;
        cfg.count = cfg.count.clamp(1, capacity);

        Ok(Self {
            compute_pipeline,
            alpha_pipeline,
            additive_pipeline,
            sim_buf,
            render_buf,
            particle_buf,
            compute_bgl,
            _dummy_sdf_tex: dummy_sdf_tex,
            compute_bg,
            render_bg,
            config: cfg,
            capacity,
            elapsed_sec: 0.0,
        })
    }

    pub fn active_count(&self) -> u32 {
        self.config.count.clamp(1, self.capacity)
    }

    pub fn reset_buffer(&self, gpu: &GpuDevice) {
        let count = self.active_count() as usize;
        let zeros = vec![0u8; count * PARTICLE_STRIDE_BYTES];
        gpu.queue().write_buffer(&self.particle_buf, 0, &zeros);
    }

    pub fn step(&mut self, gpu: &GpuDevice, dt: f32) {
        self.step_with_sdf(gpu, dt, None);
    }

    /// Advances compute particle simulation by `dt`, colliding and bouncing against `sdf`
    /// (plus optional `floor_y`) when `config.collision_enabled` is true.
    pub fn step_with_sdf(&mut self, gpu: &GpuDevice, dt: f32, sdf: Option<&GpuSdf2dPass>) {
        self.elapsed_sec += dt.max(0.0);
        let count = self.active_count();
        let cfg = &self.config;
        let (sdf_grid, sdf_bounds) = if let Some(s) = sdf {
            let b = s.world_bounds();
            (s.grid_size(), [b[0], b[1], 1.0 / b[2].max(1e-4), 1.0 / b[3].max(1e-4)])
        } else {
            (0u32, [0.0, 0.0, 1.0, 1.0])
        };
        let floats = [
            cfg.origin[0],
            cfg.origin[1],
            cfg.box_extents[0],
            cfg.box_extents[1],
            cfg.vel_min[0],
            cfg.vel_min[1],
            cfg.vel_max[0],
            cfg.vel_max[1],
            cfg.gravity[0],
            cfg.gravity[1],
            cfg.wind[0],
            cfg.wind[1],
            cfg.lifetime_range[0],
            cfg.lifetime_range[1],
            cfg.size_range[0],
            cfg.size_range[1],
            cfg.color_start[0],
            cfg.color_start[1],
            cfg.color_start[2],
            cfg.color_start[3],
            cfg.color_end[0],
            cfg.color_end[1],
            cfg.color_end[2],
            cfg.color_end[3],
            dt,
            cfg.turbulence,
            self.elapsed_sec,
            count as f32,
        ];
        let mut sbytes = Vec::with_capacity(192);
        for f in floats {
            sbytes.extend_from_slice(&f.to_ne_bytes());
        }
        for u in [count, cfg.seed, cfg.shape, sdf_grid] {
            sbytes.extend_from_slice(&u.to_ne_bytes());
        }
        for f in sdf_bounds {
            sbytes.extend_from_slice(&f.to_ne_bytes());
        }
        for f in [
            cfg.collision_bounce.clamp(0.0, 1.2),
            cfg.collision_friction.clamp(0.0, 1.0),
            cfg.floor_y.unwrap_or(0.0),
            cfg.trail_length.max(0.0),
        ] {
            sbytes.extend_from_slice(&f.to_ne_bytes());
        }
        let coll_flags = u32::from(cfg.collision_enabled) | (u32::from(cfg.sub_emitter_burst) << 1);
        let has_floor = u32::from(cfg.floor_y.is_some());
        for u in [
            coll_flags,
            cfg.flipbook_cols.max(1),
            cfg.flipbook_rows.max(1),
            has_floor,
        ] {
            sbytes.extend_from_slice(&u.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.sim_buf, 0, &sbytes);

        let dynamic_bg = sdf.map(|s| {
            gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp gpu_particles2d sdf bg"),
                layout: &self.compute_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.sim_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.particle_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(s.sdf_view()),
                    },
                ],
            })
        });
        let bg = dynamic_bg.as_ref().unwrap_or(&self.compute_bg);

        let wg = count.div_ceil(64);
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp gpu_particles2d step"),
            });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("agp gpu_particles2d cs"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.compute_pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.dispatch_workgroups(wg, 1, 1);
        }
        gpu.queue().submit([enc.finish()]);
    }

    pub fn render(&self, gpu: &GpuDevice, target_view: &wgpu::TextureView, cam_rect: [f32; 4]) {
        let count = self.active_count();
        let [left, top, cw, ch] = cam_rect;
        let right = left + cw.max(1e-4);
        let bottom = top + ch.max(1e-4);
        let w = right - left;
        let h = bottom - top;
        let cam = [
            2.0 / w,
            0.0,
            0.0,
            0.0,
            0.0,
            -2.0 / h,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            -(right + left) / w,
            (bottom + top) / h,
            0.0,
            1.0,
        ];
        let mut rbytes = Vec::with_capacity(96);
        for f in cam {
            rbytes.extend_from_slice(&f.to_ne_bytes());
        }
        for u in [
            self.config.shape,
            self.config.flipbook_cols.max(1),
            self.config.flipbook_rows.max(1),
            0u32,
        ] {
            rbytes.extend_from_slice(&u.to_ne_bytes());
        }
        for f in [
            self.config.trail_length.max(0.0),
            self.config.flipbook_fps.max(0.0),
            self.elapsed_sec,
            0.0,
        ] {
            rbytes.extend_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.render_buf, 0, &rbytes);

        let pipe = if self.config.additive {
            &self.additive_pipeline
        } else {
            &self.alpha_pipeline
        };
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp gpu_particles2d draw"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp gpu_particles2d render"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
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
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &self.render_bg, &[]);
            pass.draw(0..4, 0..count);
        }
        gpu.queue().submit([enc.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{capture::capture_png, target::OffscreenTarget};

    #[test]
    fn gpu_particle_presets_have_distinct_visual_signatures() {
        let spring = GpuParticles2dConfig::preset(GpuParticlePreset::SpringPetals, [0.0, 0.0], [5.0, 5.0], 1024);
        let fireflies = GpuParticles2dConfig::preset(GpuParticlePreset::SummerFireflies, [0.0, 0.0], [5.0, 5.0], 1024);
        let snow = GpuParticles2dConfig::preset(GpuParticlePreset::WinterSnow, [0.0, 0.0], [5.0, 5.0], 1024);
        assert_ne!(spring.shape, fireflies.shape);
        assert!(fireflies.additive);
        assert!(!snow.additive);
        assert_eq!(snow.shape, 3);
    }

    #[test]
    fn gpu_particles2d_compute_step_and_render_4096_particles() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let _ = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view(),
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
        }
        gpu.queue().submit([enc.finish()]);

        let cfg = GpuParticles2dConfig::preset(
            GpuParticlePreset::ArcaneSparks,
            [2.0, 2.0],
            [1.6, 1.6],
            4096,
        );
        let mut sys = GpuParticles2dSystem::new(&gpu, OffscreenTarget::FORMAT, cfg).unwrap();
        sys.step(&gpu, 0.016);
        sys.step(&gpu, 0.016);
        sys.render(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0]);

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let lit = im.pixels().filter(|p| p[2] > 60 || p[1] > 60).count();
        assert!(lit > 100, "expected >=100 lit GPU particle pixels, got {lit}");
    }

    #[test]
    fn gpu_particles2d_stress_16384_dispatch_succeeds() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let cfg = GpuParticles2dConfig::preset(
            GpuParticlePreset::WinterSnow,
            [2.0, 2.0],
            [2.0, 2.0],
            MAX_GPU_PARTICLES_2D,
        );
        let mut sys = GpuParticles2dSystem::new(&gpu, OffscreenTarget::FORMAT, cfg).unwrap();
        assert_eq!(sys.active_count(), 16384);
        sys.step(&gpu, 0.016);
        sys.render(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0]);
    }

    #[test]
    fn gpu_particles2d_sdf_collision_bounces_sparks_and_trails_render() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let mut sdf = GpuSdf2dPass::new(&gpu, 64).unwrap();
        let floor_wall = crate::render2d::lighting2d::LightOccluder2D::rect("floor", [0.0, 2.8], [4.0, 3.6]);
        sdf.rebuild(&gpu, [0.0, 0.0, 4.0, 4.0], &[floor_wall]);

        let mut cfg = GpuParticles2dConfig::preset(
            GpuParticlePreset::ArcaneSparks,
            [2.0, 1.5],
            [0.8, 0.3],
            1024,
        );
        cfg.gravity = [0.0, 8.0];
        cfg.vel_min = [-0.5, 1.5];
        cfg.vel_max = [0.5, 3.0];
        cfg.collision_enabled = true;
        cfg.collision_bounce = 0.75;
        cfg.floor_y = Some(2.8);
        cfg.trail_length = 0.14;
        cfg.sub_emitter_burst = true;

        let mut sys = GpuParticles2dSystem::new(&gpu, OffscreenTarget::FORMAT, cfg).unwrap();
        for _ in 0..20 {
            sys.step_with_sdf(&gpu, 0.03, Some(&sdf));
        }
        sys.render(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0]);
        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let lit = im.pixels().filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40).count();
        assert!(lit > 40, "expected visible trailed/bounced spark pixels, got {lit}");
    }
}
