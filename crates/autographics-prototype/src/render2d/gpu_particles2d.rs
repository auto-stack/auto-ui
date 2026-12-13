//! GPU Compute (`@compute @workgroup_size(64)`) 2D Particle System (`W2D-7`)
//! supporting up to 16,384 GPU-simulated particles with zero CPU per-particle readback
//! and Alpha / Additive instanced quad rendering.

use serde::{Deserialize, Serialize};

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
        match preset {
            GpuParticlePreset::SpringPetals => Self {
                count,
                origin,
                box_extents,
                vel_min: [0.4, 0.6],
                vel_max: [1.6, 1.9],
                gravity: [0.0, 0.08],
                wind: [0.65, 0.0],
                turbulence: 1.1,
                lifetime_range: [2.2, 4.6],
                size_range: [0.08, 0.16],
                color_start: [1.0, 0.72, 0.84, 0.92],
                color_end: [1.0, 0.88, 0.94, 0.0],
                additive: false,
                seed: 0x51A7,
                shape: 1,
            },
            GpuParticlePreset::SummerFireflies => Self {
                count,
                origin,
                box_extents,
                vel_min: [-0.45, -0.45],
                vel_max: [0.45, 0.45],
                gravity: [0.0, -0.05],
                wind: [0.1, -0.05],
                turbulence: 1.6,
                lifetime_range: [1.8, 3.8],
                size_range: [0.09, 0.19],
                color_start: [0.78, 1.0, 0.36, 0.95],
                color_end: [1.0, 0.94, 0.45, 0.0],
                additive: true,
                seed: 0xF1AE,
                shape: 0,
            },
            GpuParticlePreset::AutumnLeaves => Self {
                count,
                origin,
                box_extents,
                vel_min: [-0.6, 0.9],
                vel_max: [1.2, 2.2],
                gravity: [0.0, 0.18],
                wind: [0.85, 0.0],
                turbulence: 1.4,
                lifetime_range: [2.0, 4.2],
                size_range: [0.10, 0.18],
                color_start: [0.96, 0.52, 0.18, 0.95],
                color_end: [0.76, 0.24, 0.12, 0.0],
                additive: false,
                seed: 0xAEAF,
                shape: 1,
            },
            GpuParticlePreset::WinterSnow => Self {
                count,
                origin,
                box_extents,
                vel_min: [-0.5, 1.4],
                vel_max: [0.5, 2.8],
                gravity: [0.0, 0.12],
                wind: [0.25, 0.0],
                turbulence: 0.9,
                lifetime_range: [2.0, 4.0],
                size_range: [0.06, 0.14],
                color_start: [0.95, 0.98, 1.0, 0.95],
                color_end: [0.82, 0.92, 1.0, 0.0],
                additive: false,
                seed: 0x50FE,
                shape: 3,
            },
            GpuParticlePreset::ArcaneSparks => Self {
                count,
                origin,
                box_extents,
                vel_min: [-1.4, -1.8],
                vel_max: [1.4, 0.6],
                gravity: [0.0, -0.35],
                wind: [0.0, 0.0],
                turbulence: 2.0,
                lifetime_range: [0.9, 2.1],
                size_range: [0.08, 0.18],
                color_start: [0.42, 0.92, 1.0, 1.0],
                color_end: [0.68, 0.45, 1.0, 0.0],
                additive: true,
                seed: 0xA4CA,
                shape: 2,
            },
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
    u_cfg: vec4<u32>,         // count, seed, shape, 0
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
        // Stagger initial spawn phase slightly if never initialized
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
    }

    particles[idx] = p;
}
"#;

const GPU_PARTICLES_RENDER_SHADER: &str = r#"
struct RenderUniforms {
    camera: mat4x4<f32>,
    cfg_u32: vec4<u32>, // shape, 0, 0, 0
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
    let ang = p.life_size.w;
    let c = cos(ang);
    let s = sin(ang);
    let r = vec2<f32>(corner.x * c - corner.y * s, corner.x * s + corner.y * c) * p.life_size.z;
    let world = p.pos_vel.xy + r;
    let age_t = clamp(p.life_size.x / max(p.life_size.y, 0.001), 0.0, 1.0);
    let col = mix(p.col_start, p.col_end, age_t);

    var out: VsOut;
    out.position = uniforms.camera * vec4<f32>(world, 0.0, 1.0);
    out.local = corner;
    out.color = col;
    out.angle = ang;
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
            size: 128,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let render_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp gpu_particles2d ren_u"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let particle_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp gpu_particles2d storage"),
            size: (capacity as usize * PARTICLE_STRIDE_BYTES) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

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
        self.elapsed_sec += dt.max(0.0);
        let count = self.active_count();
        let cfg = &self.config;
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
        let mut sbytes = Vec::with_capacity(128);
        for f in floats {
            sbytes.extend_from_slice(&f.to_ne_bytes());
        }
        for u in [count, cfg.seed, cfg.shape, 0u32] {
            sbytes.extend_from_slice(&u.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.sim_buf, 0, &sbytes);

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
            pass.set_bind_group(0, &self.compute_bg, &[]);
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
        let mut rbytes = Vec::with_capacity(80);
        for f in cam {
            rbytes.extend_from_slice(&f.to_ne_bytes());
        }
        for u in [self.config.shape, 0u32, 0u32, 0u32] {
            rbytes.extend_from_slice(&u.to_ne_bytes());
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
}
