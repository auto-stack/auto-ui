//! Jump-Flood GPU 2D Signed Distance Field (`D-2D-10` · `W2D-12`):
//! builds an `Rgba32Float` world-space field storing `(dist, grad_x, grad_y, valid)`
//! from [`LightOccluder2D`] segments in `O(log N)` compute dispatches.

use super::lighting2d::{LightOccluder2D, MAX_OCCLUDER_SEGMENTS_2D};
use crate::renderer::{error::RendererError, GpuDevice};

const SDF_SHADER: &str = r#"
struct SdfParams {
    bounds: vec4<f32>, // x0, y0, width, height
    cfg: vec4<u32>,    // grid_size, seg_count, jump_step, 0
};

struct SegData {
    a_b: vec4<f32>,
    seg_info: vec4<u32>,
};

@group(0) @binding(0)
var<uniform> params: SdfParams;

@group(0) @binding(1)
var<storage, read> segments: array<SegData>;

@group(0) @binding(2)
var dst_tex: texture_storage_2d<rgba32float, write>;

@group(0) @binding(3)
var src_tex: texture_2d<f32>;

fn texel_to_world(coord: vec2<u32>, grid: u32) -> vec2<f32> {
    let inv = 1.0 / max(f32(grid), 1.0);
    let uv = (vec2<f32>(coord) + vec2<f32>(0.5, 0.5)) * inv;
    return params.bounds.xy + uv * params.bounds.zw;
}

fn closest_point_on_seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let ab = b - a;
    let len2 = dot(ab, ab);
    if len2 <= 1e-8 {
        return a;
    }
    let t = clamp(dot(p - a, ab) / len2, 0.0, 1.0);
    return a + ab * t;
}

@compute @workgroup_size(8, 8, 1)
fn cs_seed(@builtin(global_invocation_id) gid: vec3<u32>) {
    let grid = params.cfg.x;
    if gid.x >= grid || gid.y >= grid {
        return;
    }
    let p = texel_to_world(gid.xy, grid);
    let cell = params.bounds.zw / max(f32(grid), 1.0);
    let seed_thresh = length(cell) * 1.45;

    var best_dist = 1e9;
    var best_q = vec2<f32>(0.0, 0.0);
    let scount = params.cfg.y;
    for (var i: u32 = 0u; i < scount; i = i + 1u) {
        let seg = segments[i];
        let q = closest_point_on_seg(p, seg.a_b.xy, seg.a_b.zw);
        let d = length(p - q);
        if d < best_dist {
            best_dist = d;
            best_q = q;
        }
    }

    if scount > 0u && best_dist <= seed_thresh {
        textureStore(dst_tex, vec2<i32>(gid.xy), vec4<f32>(best_q.x, best_q.y, best_dist, 1.0));
    } else {
        textureStore(dst_tex, vec2<i32>(gid.xy), vec4<f32>(0.0, 0.0, 1e6, 0.0));
    }
}

@compute @workgroup_size(8, 8, 1)
fn cs_jfa(@builtin(global_invocation_id) gid: vec3<u32>) {
    let grid = params.cfg.x;
    if gid.x >= grid || gid.y >= grid {
        return;
    }
    let p = texel_to_world(gid.xy, grid);
    let step_i = i32(params.cfg.z);
    let limit = i32(grid) - 1;

    var best = textureLoad(src_tex, vec2<i32>(gid.xy), 0);
    var best_d = select(1e9, length(p - best.xy), best.w > 0.5);

    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = clamp(i32(gid.x) + dx * step_i, 0, limit);
            let ny = clamp(i32(gid.y) + dy * step_i, 0, limit);
            let cand = textureLoad(src_tex, vec2<i32>(nx, ny), 0);
            if cand.w > 0.5 {
                let d = length(p - cand.xy);
                if d < best_d {
                    best_d = d;
                    best = vec4<f32>(cand.x, cand.y, d, 1.0);
                }
            }
        }
    }
    textureStore(dst_tex, vec2<i32>(gid.xy), best);
}

@compute @workgroup_size(8, 8, 1)
fn cs_finalize(@builtin(global_invocation_id) gid: vec3<u32>) {
    let grid = params.cfg.x;
    if gid.x >= grid || gid.y >= grid {
        return;
    }
    let p = texel_to_world(gid.xy, grid);
    let seed = textureLoad(src_tex, vec2<i32>(gid.xy), 0);
    if seed.w > 0.5 {
        let diff = p - seed.xy;
        let dist = length(diff);
        var grad = vec2<f32>(0.0, -1.0);
        if dist > 1e-5 {
            grad = diff / dist;
        }
        textureStore(dst_tex, vec2<i32>(gid.xy), vec4<f32>(dist, grad.x, grad.y, 1.0));
    } else {
        textureStore(dst_tex, vec2<i32>(gid.xy), vec4<f32>(999.0, 0.0, -1.0, 0.0));
    }
}
"#;

/// Evaluates exact CPU segment distance & outward unit gradient for unit testing & CPU queries.
pub fn evaluate_sdf_cpu(point: [f32; 2], occluders: &[LightOccluder2D]) -> (f32, [f32; 2]) {
    let mut best_dist = f32::MAX;
    let mut best_grad = [0.0f32, -1.0f32];
    for occ in occluders {
        for seg in occ.to_segments() {
            let abx = seg.b[0] - seg.a[0];
            let aby = seg.b[1] - seg.a[1];
            let len2 = abx * abx + aby * aby;
            let q = if len2 <= 1e-8 {
                seg.a
            } else {
                let t = (((point[0] - seg.a[0]) * abx + (point[1] - seg.a[1]) * aby) / len2)
                    .clamp(0.0, 1.0);
                [seg.a[0] + abx * t, seg.a[1] + aby * t]
            };
            let dx = point[0] - q[0];
            let dy = point[1] - q[1];
            let d = (dx * dx + dy * dy).sqrt();
            if d < best_dist {
                best_dist = d;
                best_grad = if d > 1e-5 {
                    [dx / d, dy / d]
                } else {
                    [0.0, -1.0]
                };
            }
        }
    }
    if best_dist == f32::MAX {
        (999.0, [0.0, -1.0])
    } else {
        (best_dist, best_grad)
    }
}

/// GPU Compute Jump-Flood 2D SDF generator (`Rgba32Float` `(dist, grad_x, grad_y, valid)`).
pub struct GpuSdf2dPass {
    grid_size: u32,
    world_bounds: [f32; 4],
    seed_pipeline: wgpu::ComputePipeline,
    jfa_pipeline: wgpu::ComputePipeline,
    finalize_pipeline: wgpu::ComputePipeline,
    params_buf: wgpu::Buffer,
    seg_buf: wgpu::Buffer,
    bgl: wgpu::BindGroupLayout,
    seed_a: wgpu::Texture,
    seed_b: wgpu::Texture,
    sdf_tex: wgpu::Texture,
    sdf_view: wgpu::TextureView,
    bg_seed_a: wgpu::BindGroup,
    bg_a_to_b: wgpu::BindGroup,
    bg_b_to_a: wgpu::BindGroup,
    bg_a_to_fin: wgpu::BindGroup,
    bg_b_to_fin: wgpu::BindGroup,
    last_is_b: bool,
}

impl GpuSdf2dPass {
    pub fn new(gpu: &GpuDevice, grid_size: u32) -> Result<Self, RendererError> {
        let n = grid_size.clamp(64, 512).next_power_of_two();
        let device = gpu.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp sdf2d jfa"),
            source: wgpu::ShaderSource::Wgsl(SDF_SHADER.into()),
        });
        let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp sdf2d params"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let seg_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp sdf2d segs"),
            size: (MAX_OCCLUDER_SEGMENTS_2D * 32) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mk_tex = |label: &'static str, extra: wgpu::TextureUsages| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: n,
                    height: n,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::STORAGE_BINDING
                    | extra,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let (seed_a, view_a) = mk_tex("agp sdf2d seed_a", wgpu::TextureUsages::empty());
        let (seed_b, view_b) = mk_tex("agp sdf2d seed_b", wgpu::TextureUsages::empty());
        let (sdf_tex, sdf_view) = mk_tex("agp sdf2d final", wgpu::TextureUsages::COPY_SRC);

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp sdf2d bgl"),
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
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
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

        let mk_bg = |dst_v: &wgpu::TextureView, src_v: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp sdf2d bg"),
                layout: &bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: seg_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(dst_v),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(src_v),
                    },
                ],
            })
        };

        let bg_seed_a = mk_bg(&view_a, &view_b);
        let bg_a_to_b = mk_bg(&view_b, &view_a);
        let bg_b_to_a = mk_bg(&view_a, &view_b);
        let bg_a_to_fin = mk_bg(&sdf_view, &view_a);
        let bg_b_to_fin = mk_bg(&sdf_view, &view_b);

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp sdf2d pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let mk_cp = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let seed_pipeline = mk_cp("cs_seed");
        let jfa_pipeline = mk_cp("cs_jfa");
        let finalize_pipeline = mk_cp("cs_finalize");

        Ok(Self {
            grid_size: n,
            world_bounds: [0.0, 0.0, 10.0, 10.0],
            seed_pipeline,
            jfa_pipeline,
            finalize_pipeline,
            params_buf,
            seg_buf,
            bgl,
            seed_a,
            seed_b,
            sdf_tex,
            sdf_view,
            bg_seed_a,
            bg_a_to_b,
            bg_b_to_a,
            bg_a_to_fin,
            bg_b_to_fin,
            last_is_b: false,
        })
    }

    pub fn grid_size(&self) -> u32 {
        self.grid_size
    }

    pub fn world_bounds(&self) -> [f32; 4] {
        self.world_bounds
    }

    pub fn sdf_view(&self) -> &wgpu::TextureView {
        &self.sdf_view
    }

    pub fn sdf_texture(&self) -> &wgpu::Texture {
        &self.sdf_tex
    }

    fn write_params(&self, gpu: &GpuDevice, bounds: [f32; 4], seg_count: u32, jump: u32) {
        let mut pbytes = Vec::with_capacity(32);
        for f in bounds {
            pbytes.extend_from_slice(&f.to_ne_bytes());
        }
        for u in [self.grid_size, seg_count, jump, 0u32] {
            pbytes.extend_from_slice(&u.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.params_buf, 0, &pbytes);
    }

    /// Rebuilds the world-space SDF over `world_bounds` (`[x0, y0, width, height]`) from `occluders`.
    pub fn rebuild(
        &mut self,
        gpu: &GpuDevice,
        world_bounds: [f32; 4],
        occluders: &[LightOccluder2D],
    ) {
        self.world_bounds = [
            world_bounds[0],
            world_bounds[1],
            world_bounds[2].max(0.25),
            world_bounds[3].max(0.25),
        ];
        let mut segs = Vec::new();
        for occ in occluders {
            for s in occ.to_segments() {
                if segs.len() >= MAX_OCCLUDER_SEGMENTS_2D {
                    break;
                }
                segs.push(s);
            }
        }
        let scount = segs.len() as u32;
        if !segs.is_empty() {
            let mut sbytes = Vec::with_capacity(segs.len() * 32);
            for s in &segs {
                for f in [s.a[0], s.a[1], s.b[0], s.b[1]] {
                    sbytes.extend_from_slice(&f.to_ne_bytes());
                }
                for u in [s.light_mask, s.cull_mode.as_u32(), 0u32, 0u32] {
                    sbytes.extend_from_slice(&u.to_ne_bytes());
                }
            }
            gpu.queue().write_buffer(&self.seg_buf, 0, &sbytes);
        }

        let wg = self.grid_size.div_ceil(8);
        let dispatch_stage = |pipe: &wgpu::ComputePipeline, bg: &wgpu::BindGroup, jump: u32| {
            self.write_params(gpu, self.world_bounds, scount, jump);
            let mut enc = gpu
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("agp sdf2d stage"),
                });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("agp sdf2d pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, bg, &[]);
                pass.dispatch_workgroups(wg, wg, 1);
            }
            gpu.queue().submit([enc.finish()]);
        };

        dispatch_stage(&self.seed_pipeline, &self.bg_seed_a, 0);
        let mut read_from_a = true;
        let mut jump = self.grid_size / 2;
        while jump >= 1 {
            let bg = if read_from_a {
                &self.bg_a_to_b
            } else {
                &self.bg_b_to_a
            };
            dispatch_stage(&self.jfa_pipeline, bg, jump);
            read_from_a = !read_from_a;
            jump /= 2;
        }
        let fin_bg = if read_from_a {
            &self.bg_a_to_fin
        } else {
            &self.bg_b_to_fin
        };
        dispatch_stage(&self.finalize_pipeline, fin_bg, 0);
        self.last_is_b = !read_from_a;
        let _ = (&self.bgl, &self.seed_a, &self.seed_b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_sdf2d_jfa_matches_cpu_distance_and_normal() {
        let gpu = GpuDevice::new().expect("gpu");
        let mut sdf = GpuSdf2dPass::new(&gpu, 64).expect("sdf2d");
        let wall = LightOccluder2D::rect("wall", [4.0, 4.0], [6.0, 6.0]);
        let bounds = [0.0, 0.0, 10.0, 10.0];
        sdf.rebuild(&gpu, bounds, &[wall.clone()]);

        // Read back row at iy = 16 (y = 2.578)
        let n = sdf.grid_size();
        let row_bytes = (n * 16).next_multiple_of(256);
        let readback = gpu.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp sdf2d readback"),
            size: (row_bytes * n) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: sdf.sdf_texture(),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: Some(n),
                },
            },
            wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue().submit([enc.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = gpu.device().poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range();

        // Check probe outside wall: ix = 32, iy = 16 -> x = 5.078, y = 2.578 (closest to y=4.0 top edge)
        let ix = 32usize;
        let iy = 16usize;
        let off = iy * row_bytes as usize + ix * 16;
        let gpu_dist = f32::from_ne_bytes(data[off..off + 4].try_into().unwrap());
        let gpu_gx = f32::from_ne_bytes(data[off + 4..off + 8].try_into().unwrap());
        let gpu_gy = f32::from_ne_bytes(data[off + 8..off + 12].try_into().unwrap());
        let world_p = [
            bounds[0] + (ix as f32 + 0.5) / n as f32 * bounds[2],
            bounds[1] + (iy as f32 + 0.5) / n as f32 * bounds[3],
        ];
        let (cpu_dist, cpu_grad) = evaluate_sdf_cpu(world_p, &[wall]);
        let cell_diag = (bounds[2] / n as f32) * 1.5;
        assert!(
            (gpu_dist - cpu_dist).abs() <= cell_diag,
            "gpu_dist={gpu_dist}, cpu_dist={cpu_dist}"
        );
        assert!(
            gpu_gx * cpu_grad[0] + gpu_gy * cpu_grad[1] > 0.90,
            "expected aligned normal gpu=({gpu_gx},{gpu_gy}), cpu={cpu_grad:?}"
        );
    }
}
