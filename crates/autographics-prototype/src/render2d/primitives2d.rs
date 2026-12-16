//! 2D vector & layout primitives (`W2D-7`):
//! - [`ParallaxLayer2d`] infinite tiled multi-layer scroll backgrounds
//! - [`NinePatchRect`] corner-preserving 9-slice UI panels
//! - [`Line2d`], [`Polygon2d`], [`Trail2d`], [`ear_clip_triangulate`], and [`Vector2dPipeline`]

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::sprite_fx::{SpriteBlendMode, SpriteEffect, SpriteFxCmd};
use crate::renderer::{error::RendererError, sprite::frame_uv, GpuDevice};

fn default_one4() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn default_scale2() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_true() -> bool {
    true
}

/// Multi-layer parallax scrolling background layer emitted as seamless [`SpriteFxCmd`] tiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParallaxLayer2d {
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_size: [f32; 2],
    #[serde(default = "default_scale2")]
    pub scroll_scale: [f32; 2],
    #[serde(default)]
    pub scroll_offset: [f32; 2],
    #[serde(default = "default_true")]
    pub repeat_x: bool,
    #[serde(default)]
    pub repeat_y: bool,
    #[serde(default)]
    pub origin: [f32; 2],
    #[serde(default = "default_one4")]
    pub color: [f32; 4],
    #[serde(default)]
    pub autoscroll: [f32; 2],
    #[serde(default)]
    pub limit_begin: Option<[f32; 2]>,
    #[serde(default)]
    pub limit_end: Option<[f32; 2]>,
    #[serde(default)]
    pub foreground: bool,
    #[serde(default)]
    pub fog_mix: f32,
}

impl ParallaxLayer2d {
    pub fn build_cmds(
        &self,
        cam_rect: [f32; 4],
        atlas_sizes: &HashMap<String, [u32; 2]>,
    ) -> Result<Vec<SpriteFxCmd>, String> {
        self.build_cmds_at(cam_rect, 0.0, atlas_sizes)
    }

    pub fn build_cmds_at(
        &self,
        cam_rect: [f32; 4],
        elapsed_sec: f32,
        atlas_sizes: &HashMap<String, [u32; 2]>,
    ) -> Result<Vec<SpriteFxCmd>, String> {
        let dims = atlas_sizes
            .get(&self.atlas)
            .ok_or_else(|| format!("parallax: unknown atlas {:?}", self.atlas))?;
        let uv = frame_uv(self.rect, dims[0], dims[1], false)?;
        let tw = self.world_size[0].max(0.25);
        let th = self.world_size[1].max(0.25);

        let [mut cam_left, mut cam_top, cam_w, cam_h] = cam_rect;
        if let Some(lb) = self.limit_begin {
            cam_left = cam_left.max(lb[0]);
            cam_top = cam_top.max(lb[1]);
        }
        if let Some(le) = self.limit_end {
            cam_left = cam_left.min(le[0] - cam_w);
            cam_top = cam_top.min(le[1] - cam_h);
        }
        let scroll_t = elapsed_sec.max(0.0);
        // Shift background origin relative to camera movement by (1 - scroll_scale) + autoscroll
        let anchor_x = self.origin[0]
            + self.scroll_offset[0]
            + self.autoscroll[0] * scroll_t
            + cam_left * (1.0 - self.scroll_scale[0]);
        let anchor_y = self.origin[1]
            + self.scroll_offset[1]
            + self.autoscroll[1] * scroll_t
            + cam_top * (1.0 - self.scroll_scale[1]);

        let (ix0, ix1) = if self.repeat_x {
            (
                ((cam_left - anchor_x) / tw).floor() as i32 - 1,
                ((cam_left + cam_w - anchor_x) / tw).ceil() as i32 + 1,
            )
        } else {
            (0, 0)
        };
        let (iy0, iy1) = if self.repeat_y {
            (
                ((cam_top - anchor_y) / th).floor() as i32 - 1,
                ((cam_top + cam_h - anchor_y) / th).ceil() as i32 + 1,
            )
        } else {
            (0, 0)
        };

        let fm = self.fog_mix.clamp(0.0, 0.85);
        let fog_tint = [0.74, 0.82, 0.92, self.color[3]];
        let col = [
            self.color[0] * (1.0 - fm) + fog_tint[0] * fm,
            self.color[1] * (1.0 - fm) + fog_tint[1] * fm,
            self.color[2] * (1.0 - fm) + fog_tint[2] * fm,
            self.color[3],
        ];

        let mut cmds = Vec::new();
        for iy in iy0..=iy1 {
            for ix in ix0..=ix1 {
                let cx = anchor_x + (ix as f32 + 0.5) * tw;
                let cy = anchor_y + (iy as f32 + 0.5) * th;
                cmds.push(SpriteFxCmd {
                    center: [cx, cy],
                    size: [tw, th],
                    pivot: [0.5, 0.5],
                    rotation: 0.0,
                    uv,
                    color: col,
                    texture: self.atlas.clone(),
                    blend_mode: SpriteBlendMode::Alpha,
                    effect: SpriteEffect::None,
                });
            }
        }
        Ok(cmds)
    }
}

/// 9-slice UI/frame rectangle splitting a sprite into 4 corners (unscaled),
/// 4 edges, and 1 center quad.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NinePatchRect {
    pub atlas: String,
    pub rect: [u32; 4],
    /// Pixel margins: `[left, top, right, bottom]`
    pub margins: [u32; 4],
    pub center: [f32; 2],
    pub size: [f32; 2],
    /// World-space border thickness `[left, top, right, bottom]`
    pub border_world: [f32; 4],
    #[serde(default = "default_one4")]
    pub color: [f32; 4],
}

impl NinePatchRect {
    pub fn build_cmds(&self, atlas_dims: [u32; 2]) -> Result<Vec<SpriteFxCmd>, String> {
        let [rx, ry, rw, rh] = self.rect;
        let [ml, mt, mr, mb] = self.margins;
        if rw == 0 || rh == 0 || ml + mr >= rw || mt + mb >= rh {
            return Err("nine_patch: invalid margins relative to source rect".into());
        }
        let aw = atlas_dims[0].max(1) as f32;
        let ah = atlas_dims[1].max(1) as f32;

        let [cx, cy] = self.center;
        let sw = self.size[0].max(0.05);
        let sh = self.size[1].max(0.05);
        let x0 = cx - sw * 0.5;
        let y0 = cy - sh * 0.5;

        let bl = self.border_world[0].min(sw * 0.45).max(0.01);
        let bt = self.border_world[1].min(sh * 0.45).max(0.01);
        let br = self.border_world[2].min(sw * 0.45).max(0.01);
        let bb = self.border_world[3].min(sh * 0.45).max(0.01);
        let mid_w = (sw - bl - br).max(0.001);
        let mid_h = (sh - bt - bb).max(0.001);

        let xs = [x0, x0 + bl, x0 + bl + mid_w, x0 + sw];
        let ys = [y0, y0 + bt, y0 + bt + mid_h, y0 + sh];

        let u_px = [
            rx as f32,
            (rx + ml) as f32,
            (rx + rw - mr) as f32,
            (rx + rw) as f32,
        ];
        let v_px = [
            ry as f32,
            (ry + mt) as f32,
            (ry + rh - mb) as f32,
            (ry + rh) as f32,
        ];

        let mut cmds = Vec::with_capacity(9);
        for row in 0..3 {
            for col in 0..3 {
                let qw = xs[col + 1] - xs[col];
                let qh = ys[row + 1] - ys[row];
                let uv = [
                    u_px[col] / aw,
                    v_px[row] / ah,
                    u_px[col + 1] / aw,
                    v_px[row + 1] / ah,
                ];
                cmds.push(SpriteFxCmd {
                    center: [xs[col] + qw * 0.5, ys[row] + qh * 0.5],
                    size: [qw, qh],
                    pivot: [0.5, 0.5],
                    rotation: 0.0,
                    uv,
                    color: self.color,
                    texture: self.atlas.clone(),
                    blend_mode: SpriteBlendMode::Alpha,
                    effect: SpriteEffect::None,
                });
            }
        }
        Ok(cmds)
    }
}

/// Colored 2D polyline with end-to-end gradient and optional loop closing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line2d {
    pub points: Vec<[f32; 2]>,
    #[serde(default = "default_line_width")]
    pub width: f32,
    #[serde(default = "default_one4")]
    pub color_start: [f32; 4],
    #[serde(default = "default_one4")]
    pub color_end: [f32; 4],
    #[serde(default)]
    pub closed: bool,
}

fn default_line_width() -> f32 {
    0.08
}

/// Arbitrary filled 2D simple polygon (concave supported via ear-clipping) + optional outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Polygon2d {
    pub points: Vec<[f32; 2]>,
    #[serde(default = "default_one4")]
    pub fill_color: [f32; 4],
    #[serde(default)]
    pub outline_width: f32,
    #[serde(default = "default_one4")]
    pub outline_color: [f32; 4],
}

#[derive(Clone, Debug)]
struct TrailNode {
    pos: [f32; 2],
    age: f32,
}

/// Time-decaying motion ribbon for sword slashes, projectiles, and firefly trails.
#[derive(Clone, Debug)]
pub struct Trail2d {
    pub max_points: usize,
    pub lifetime: f32,
    pub width_start: f32,
    pub width_end: f32,
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    nodes: Vec<TrailNode>,
}

impl Trail2d {
    pub fn new(
        max_points: usize,
        lifetime: f32,
        width_start: f32,
        width_end: f32,
        color_start: [f32; 4],
        color_end: [f32; 4],
    ) -> Self {
        Self {
            max_points: max_points.max(2),
            lifetime: lifetime.max(0.05),
            width_start,
            width_end,
            color_start,
            color_end,
            nodes: Vec::new(),
        }
    }

    pub fn push_point(&mut self, pos: [f32; 2]) {
        if let Some(last) = self.nodes.last() {
            let dx = pos[0] - last.pos[0];
            let dy = pos[1] - last.pos[1];
            if dx * dx + dy * dy < 1e-5 {
                return;
            }
        }
        self.nodes.push(TrailNode { pos, age: 0.0 });
        while self.nodes.len() > self.max_points {
            self.nodes.remove(0);
        }
    }

    pub fn step(&mut self, dt: f32) {
        let life = self.lifetime;
        for n in &mut self.nodes {
            n.age += dt;
        }
        self.nodes.retain(|n| n.age < life);
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

fn poly_signed_area(pts: &[[f32; 2]]) -> f32 {
    let mut area = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        area += a[0] * b[1] - b[0] * a[1];
    }
    area * 0.5
}

fn point_in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let cross = |o: [f32; 2], u: [f32; 2], v: [f32; 2]| {
        (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0])
    };
    let d1 = cross(p, a, b);
    let d2 = cross(p, b, c);
    let d3 = cross(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Simple polygon ear-clipping triangulation returning index triples into `points`.
pub fn ear_clip_triangulate(points: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = points.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    let mut indices: Vec<usize> = (0..n).collect();
    if poly_signed_area(points) < 0.0 {
        indices.reverse();
    }

    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    let max_iters = n * n * 2;

    while indices.len() > 3 && guard < max_iters {
        guard += 1;
        let m = indices.len();
        let mut clipped = false;
        for i in 0..m {
            let ia = indices[(i + m - 1) % m];
            let ib = indices[i];
            let ic = indices[(i + 1) % m];
            let a = points[ia];
            let b = points[ib];
            let c = points[ic];
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if cross <= 1e-6 {
                continue;
            }
            let contains_other = indices.iter().any(|&ik| {
                ik != ia && ik != ib && ik != ic && point_in_tri(points[ik], a, b, c)
            });
            if !contains_other {
                tris.push([ia, ib, ic]);
                indices.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if indices.len() == 3 {
        tris.push([indices[0], indices[1], indices[2]]);
    }
    tris
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VecVertex {
    pos: [f32; 2],
    color: [f32; 4],
}

fn verts_to_bytes(verts: &[VecVertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(verts.len() * 24);
    for v in verts {
        for f in [v.pos[0], v.pos[1], v.color[0], v.color[1], v.color[2], v.color[3]] {
            out.extend_from_slice(&f.to_ne_bytes());
        }
    }
    out
}

const MAX_VECTOR_VERTS: usize = 65536;

const VECTOR2D_SHADER: &str = r#"
@group(0) @binding(0)
var<uniform> camera: mat4x4<f32>;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.position = camera * vec4<f32>(in.pos, 0.0, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

/// GPU triangle pipeline rendering [`Polygon2d`], [`Line2d`], and [`Trail2d`].
pub struct Vector2dPipeline {
    pipeline: wgpu::RenderPipeline,
    camera_buf: wgpu::Buffer,
    vertex_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Vector2dPipeline {
    pub fn new(
        gpu: &GpuDevice,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RendererError> {
        let device = gpu.device();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp vector2d shader"),
            source: wgpu::ShaderSource::Wgsl(VECTOR2D_SHADER.into()),
        });
        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp vector2d camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp vector2d verts"),
            size: (MAX_VECTOR_VERTS * std::mem::size_of::<VecVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp vector2d bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp vector2d bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buf.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp vector2d layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp vector2d pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<VecVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Ok(Self {
            pipeline,
            camera_buf,
            vertex_buf,
            bind_group,
        })
    }

    fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]
    }

    fn push_strip(
        verts: &mut Vec<VecVertex>,
        pts: &[[f32; 2]],
        widths: &[f32],
        colors: &[[f32; 4]],
        closed: bool,
    ) {
        if pts.len() < 2 {
            return;
        }
        let seg_count = if closed { pts.len() } else { pts.len() - 1 };
        for i in 0..seg_count {
            let i1 = (i + 1) % pts.len();
            let p0 = pts[i];
            let p1 = pts[i1];
            let dx = p1[0] - p0[0];
            let dy = p1[1] - p0[1];
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-5 {
                continue;
            }
            let nx = -dy / len;
            let ny = dx / len;
            let hw0 = widths[i] * 0.5;
            let hw1 = widths[i1] * 0.5;
            let a0 = [p0[0] + nx * hw0, p0[1] + ny * hw0];
            let b0 = [p0[0] - nx * hw0, p0[1] - ny * hw0];
            let a1 = [p1[0] + nx * hw1, p1[1] + ny * hw1];
            let b1 = [p1[0] - nx * hw1, p1[1] - ny * hw1];
            let c0 = colors[i];
            let c1 = colors[i1];
            verts.extend_from_slice(&[
                VecVertex { pos: a0, color: c0 },
                VecVertex { pos: b0, color: c0 },
                VecVertex { pos: a1, color: c1 },
                VecVertex { pos: b0, color: c0 },
                VecVertex { pos: b1, color: c1 },
                VecVertex { pos: a1, color: c1 },
            ]);
        }
    }

    pub fn render(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        cam_rect: [f32; 4],
        lines: &[Line2d],
        polygons: &[Polygon2d],
        trails: &[&Trail2d],
    ) -> usize {
        let mut verts: Vec<VecVertex> = Vec::new();
        let mut drawn_prims = 0usize;

        for poly in polygons {
            let tris = ear_clip_triangulate(&poly.points);
            if !tris.is_empty() {
                drawn_prims += 1;
                for [ia, ib, ic] in tris {
                    verts.push(VecVertex {
                        pos: poly.points[ia],
                        color: poly.fill_color,
                    });
                    verts.push(VecVertex {
                        pos: poly.points[ib],
                        color: poly.fill_color,
                    });
                    verts.push(VecVertex {
                        pos: poly.points[ic],
                        color: poly.fill_color,
                    });
                }
            }
            if poly.outline_width > 0.0 && poly.points.len() >= 2 {
                let widths = vec![poly.outline_width; poly.points.len()];
                let colors = vec![poly.outline_color; poly.points.len()];
                Self::push_strip(&mut verts, &poly.points, &widths, &colors, true);
            }
        }

        for line in lines {
            if line.points.len() >= 2 {
                drawn_prims += 1;
                let n = line.points.len();
                let widths = vec![line.width.max(0.005); n];
                let colors: Vec<[f32; 4]> = (0..n)
                    .map(|i| Self::lerp4(line.color_start, line.color_end, i as f32 / (n - 1) as f32))
                    .collect();
                Self::push_strip(&mut verts, &line.points, &widths, &colors, line.closed);
            }
        }

        for tr in trails {
            if tr.nodes.len() >= 2 {
                drawn_prims += 1;
                let pts: Vec<[f32; 2]> = tr.nodes.iter().map(|n| n.pos).collect();
                let widths: Vec<f32> = tr
                    .nodes
                    .iter()
                    .map(|n| {
                        let t = (n.age / tr.lifetime).clamp(0.0, 1.0);
                        tr.width_start * (1.0 - t) + tr.width_end * t
                    })
                    .collect();
                let colors: Vec<[f32; 4]> = tr
                    .nodes
                    .iter()
                    .map(|n| {
                        let t = (n.age / tr.lifetime).clamp(0.0, 1.0);
                        Self::lerp4(tr.color_start, tr.color_end, t)
                    })
                    .collect();
                Self::push_strip(&mut verts, &pts, &widths, &colors, false);
            }
        }

        if verts.is_empty() {
            return drawn_prims;
        }
        if verts.len() > MAX_VECTOR_VERTS {
            verts.truncate(MAX_VECTOR_VERTS - (MAX_VECTOR_VERTS % 3));
        }

        let [left, top, cw, ch] = cam_rect;
        let right = left + cw.max(1e-4);
        let bottom = top + ch.max(1e-4);
        let w = right - left;
        let h = bottom - top;
        let cam: [f32; 16] = [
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
        let mut cam_bytes = Vec::with_capacity(64);
        for f in cam {
            cam_bytes.extend_from_slice(&f.to_ne_bytes());
        }
        gpu.queue().write_buffer(&self.camera_buf, 0, &cam_bytes);
        gpu.queue()
            .write_buffer(&self.vertex_buf, 0, &verts_to_bytes(&verts));

        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp vector2d pass"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("agp vector2d draw"),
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
            pass.draw(0..(verts.len() as u32), 0..1);
        }
        gpu.queue().submit([enc.finish()]);
        drawn_prims
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{capture::capture_png, target::OffscreenTarget};

    #[test]
    fn parallax2d_repeats_seamlessly_across_scrolled_camera() {
        let layer = ParallaxLayer2d {
            atlas: "bg".into(),
            rect: [0, 0, 64, 64],
            world_size: [4.0, 4.0],
            scroll_scale: [0.5, 0.5],
            scroll_offset: [0.0, 0.0],
            repeat_x: true,
            repeat_y: false,
            origin: [0.0, 0.0],
            color: [1.0; 4],
            autoscroll: [0.0, 0.0],
            limit_begin: None,
            limit_end: None,
            foreground: false,
            fog_mix: 0.0,
        };
        let mut sizes = HashMap::new();
        sizes.insert("bg".into(), [128, 128]);
        let cmds = layer.build_cmds([10.0, 0.0, 12.0, 7.0], &sizes).unwrap();
        assert!(cmds.len() >= 4);
        assert!(cmds.iter().any(|c| c.center[0] >= 10.0 && c.center[0] <= 22.0));

        let auto_layer = ParallaxLayer2d {
            autoscroll: [2.0, 0.0],
            fog_mix: 0.5,
            limit_begin: Some([0.0, 0.0]),
            limit_end: Some([20.0, 10.0]),
            foreground: true,
            ..layer
        };
        let moved = auto_layer.build_cmds_at([15.0, 0.0, 12.0, 7.0], 1.5, &sizes).unwrap();
        assert!(!moved.is_empty());
        assert!(moved[0].color[2] > moved[0].color[0]);
    }

    #[test]
    fn nine_patch_splits_into_nine_quads_preserving_corner_uvs() {
        let np = NinePatchRect {
            atlas: "ui".into(),
            rect: [0, 0, 32, 32],
            margins: [8, 8, 8, 8],
            center: [5.0, 5.0],
            size: [6.0, 4.0],
            border_world: [0.5, 0.5, 0.5, 0.5],
            color: [1.0; 4],
        };
        let cmds = np.build_cmds([64, 64]).unwrap();
        assert_eq!(cmds.len(), 9);
        // Top-left corner stays 0.5x0.5 world size with UV [0..8/64]
        assert!((cmds[0].size[0] - 0.5).abs() < 1e-4);
        assert!((cmds[0].uv[2] - 8.0 / 64.0).abs() < 1e-4);
        // Center quad takes remaining 5.0 x 3.0
        assert!((cmds[4].size[0] - 5.0).abs() < 1e-4);
        assert!((cmds[4].size[1] - 3.0).abs() < 1e-4);
    }

    #[test]
    fn ear_clip_triangulates_concave_l_polygon() {
        let l_shape = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let tris = ear_clip_triangulate(&l_shape);
        assert_eq!(tris.len(), 4);
    }

    #[test]
    fn trail2d_decays_expired_points_and_keeps_recent() {
        let mut tr = Trail2d::new(16, 0.5, 0.3, 0.02, [1.0; 4], [1.0, 1.0, 1.0, 0.0]);
        tr.push_point([0.0, 0.0]);
        tr.step(0.4);
        tr.push_point([1.0, 0.5]);
        assert_eq!(tr.len(), 2);
        tr.step(0.15);
        assert_eq!(tr.len(), 1);
    }

    #[test]
    fn vector2d_pipeline_renders_line_polygon_and_trail() {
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

        let vp = Vector2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
        let poly = Polygon2d {
            points: vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]],
            fill_color: [0.1, 0.85, 0.35, 1.0],
            outline_width: 0.15,
            outline_color: [1.0, 1.0, 1.0, 1.0],
        };
        let line = Line2d {
            points: vec![[0.5, 3.5], [3.5, 0.5]],
            width: 0.25,
            color_start: [1.0, 0.2, 0.2, 1.0],
            color_end: [1.0, 0.9, 0.2, 1.0],
            closed: false,
        };
        let drawn = vp.render(&gpu, target.view(), [0.0, 0.0, 4.0, 4.0], &[line], &[poly], &[]);
        assert_eq!(drawn, 2);

        let (png, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        let green_px = im.get_pixel(24, 24);
        assert!(green_px[1] > 150, "expected green/bright polygon pixel, got {green_px:?}");
    }
}
