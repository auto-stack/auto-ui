//! 2D per-pixel normal & specular-mapped sprite pipeline (`W2D-6`) with
//! Sobel normal/specular map generation and real-time `LightOccluder2D` shadow testing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::assets::ImageData;
use crate::renderer::{error::RendererError, sprite::SpriteStore, GpuDevice};

use super::lighting2d::{
    pack_light_inst, shadow_visibility_segments, LightBlendMode, LightOccluder2D, PointLight2d,
    DEFAULT_MAX_LIGHTS_2D, MAX_OCCLUDER_SEGMENTS_2D,
};

pub const DEFAULT_LIT_SPRITE_CAPACITY: usize = 2048;
const LIT_SPRITE_STRIDE: usize = 96; // 6 x vec4<f32>
const LIGHT_INST_STRIDE: usize = 96; // 6 x vec4<f32>
const SEG_STRIDE: usize = 32; // 2 x vec4<f32>

/// Draw command for a 2D normal/specular-lit sprite.
#[derive(Clone, Debug, PartialEq)]
pub struct LitSprite2dCmd {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub pivot: [f32; 2],
    pub rotation: f32,
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub diffuse_texture: String,
    pub normal_texture: Option<String>,
    pub specular_texture: Option<String>,
    pub normal_strength: f32,
    pub specular_strength: f32,
    pub shininess: f32,
    pub light_mask: u32,
    pub flip_x: bool,
}

impl LitSprite2dCmd {
    pub fn new(
        center: [f32; 2],
        size: [f32; 2],
        uv: [f32; 4],
        diffuse_texture: impl Into<String>,
    ) -> Self {
        Self {
            center,
            size,
            pivot: [0.5, 0.5],
            rotation: 0.0,
            uv,
            color: [1.0, 1.0, 1.0, 1.0],
            diffuse_texture: diffuse_texture.into(),
            normal_texture: None,
            specular_texture: None,
            normal_strength: 1.0,
            specular_strength: 0.65,
            shininess: 24.0,
            light_mask: 1,
            flip_x: false,
        }
    }
}

/// Deterministic Sobel tangent-space normal map generator from RGBA pixel data.
/// Coordinates follow 2D screen space (`+X` right, `+Y` down, `+Z` out toward viewer).
pub fn generate_normal_map_from_rgba(img: &ImageData, bump_strength: f32) -> ImageData {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut out = vec![0u8; w * h * 4];
    if w == 0 || h == 0 {
        return ImageData {
            width: img.width,
            height: img.height,
            rgba: out,
            source_sha256: format!("{}_normal", img.source_sha256),
        };
    }

    let sample_height = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, (w as isize) - 1) as usize;
        let cy = y.clamp(0, (h as isize) - 1) as usize;
        let idx = (cy * w + cx) * 4;
        let a = f32::from(img.rgba[idx + 3]) / 255.0;
        if a < 0.05 {
            return 0.0;
        }
        let lum = (0.299 * f32::from(img.rgba[idx])
            + 0.587 * f32::from(img.rgba[idx + 1])
            + 0.114 * f32::from(img.rgba[idx + 2]))
            / 255.0;
        a * (0.35 + 0.65 * lum)
    };

    let str_k = bump_strength.clamp(0.1, 8.0);
    for y in 0..h {
        for x in 0..w {
            let ix = x as isize;
            let iy = y as isize;
            let tl = sample_height(ix - 1, iy - 1);
            let tc = sample_height(ix, iy - 1);
            let tr = sample_height(ix + 1, iy - 1);
            let ml = sample_height(ix - 1, iy);
            let mr = sample_height(ix + 1, iy);
            let bl = sample_height(ix - 1, iy + 1);
            let bc = sample_height(ix, iy + 1);
            let br = sample_height(ix + 1, iy + 1);

            let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
            let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);

            let mut nx = -gx * str_k;
            let mut ny = -gy * str_k;
            let mut nz = 1.0_f32;
            let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
            nx /= len;
            ny /= len;
            nz /= len;

            let idx = (y * w + x) * 4;
            out[idx] = ((nx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx + 1] = ((ny * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx + 2] = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx + 3] = img.rgba[idx + 3];
        }
    }

    ImageData {
        width: img.width,
        height: img.height,
        rgba: out,
        source_sha256: format!("{}_normal", img.source_sha256),
    }
}

/// Generates a specular mask highlighting bright / cool saturated crystals and metal pixels.
pub fn generate_specular_map_from_rgba(img: &ImageData, threshold: f32) -> ImageData {
    let mut out = vec![0u8; img.rgba.len()];
    let th = threshold.clamp(0.0, 0.98);
    for (src, dst) in img.rgba.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let a = src[3];
        if a < 16 {
            dst.copy_from_slice(&[0, 0, 0, a]);
            continue;
        }
        let r = f32::from(src[0]) / 255.0;
        let g = f32::from(src[1]) / 255.0;
        let b = f32::from(src[2]) / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = max_c - min_c;
        let spec = ((max_c * 0.65 + sat * 0.55 - th) / (1.0 - th)).clamp(0.0, 1.0);
        let v = (spec * 255.0).round() as u8;
        dst.copy_from_slice(&[v, v, v, a]);
    }
    ImageData {
        width: img.width,
        height: img.height,
        rgba: out,
        source_sha256: format!("{}_specular", img.source_sha256),
    }
}

/// Phase 12 PBR-2D Layered Material Pack generated deterministically from RGBA diffuse (`D-2D-42`).
#[derive(Clone, Debug)]
pub struct Pbr2dMaterialPack {
    pub normal: ImageData,
    pub height: ImageData,
    pub roughness: ImageData,
    pub emissive: ImageData,
}

/// Generates 4 PBR-2D auxiliary textures (`normal`, `height`, `roughness`, `emissive`)
/// from an RGBA sprite/tileset diffuse atlas.
pub fn generate_pbr2d_pack(
    diffuse: &ImageData,
    bump_strength: f32,
    emissive_luma_threshold: f32,
) -> Pbr2dMaterialPack {
    let normal = generate_normal_map_from_rgba(diffuse, bump_strength);
    let w = diffuse.width as usize;
    let h = diffuse.height as usize;
    let mut height_rgba = vec![0u8; w * h * 4];
    let mut rough_rgba = vec![0u8; w * h * 4];
    let mut emissive_rgba = vec![0u8; w * h * 4];
    let th = emissive_luma_threshold.clamp(0.05, 0.99);

    let luma_at = |x: isize, y: isize| -> (f32, f32) {
        if w == 0 || h == 0 {
            return (0.0, 0.0);
        }
        let cx = x.clamp(0, (w as isize) - 1) as usize;
        let cy = y.clamp(0, (h as isize) - 1) as usize;
        let i = (cy * w + cx) * 4;
        let a = f32::from(diffuse.rgba[i + 3]) / 255.0;
        let lum = (0.299 * f32::from(diffuse.rgba[i])
            + 0.587 * f32::from(diffuse.rgba[i + 1])
            + 0.114 * f32::from(diffuse.rgba[i + 2]))
            / 255.0;
        (lum, a)
    };

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let a_u8 = diffuse.rgba[idx + 3];
            let (lum, a) = luma_at(x as isize, y as isize);
            let h_val = if a < 0.05 {
                0
            } else {
                ((0.25 + 0.75 * lum) * a * 255.0).clamp(0.0, 255.0).round() as u8
            };
            height_rgba[idx..idx + 4].copy_from_slice(&[h_val, h_val, h_val, a_u8]);

            // Roughness rises cleanly on darker matte surfaces and drops on sharp edges/highlights
            let (lx0, _) = luma_at(x as isize - 1, y as isize);
            let (lx1, _) = luma_at(x as isize + 1, y as isize);
            let grad = (lx1 - lx0).abs();
            let rough = if a < 0.05 {
                255
            } else {
                ((0.88 - lum * 0.42 - grad * 0.35).clamp(0.08, 0.96) * 255.0).round() as u8
            };
            rough_rgba[idx..idx + 4].copy_from_slice(&[rough, rough, rough, a_u8]);

            // Emissive mask preserves chroma of pixels above luma threshold
            if a > 0.1 && lum >= th {
                let k = ((lum - th) / (1.0 - th)).clamp(0.0, 1.0);
                emissive_rgba[idx] = (f32::from(diffuse.rgba[idx]) * k).round() as u8;
                emissive_rgba[idx + 1] = (f32::from(diffuse.rgba[idx + 1]) * k).round() as u8;
                emissive_rgba[idx + 2] = (f32::from(diffuse.rgba[idx + 2]) * k).round() as u8;
                emissive_rgba[idx + 3] = a_u8;
            } else {
                emissive_rgba[idx..idx + 4].copy_from_slice(&[0, 0, 0, a_u8]);
            }
        }
    }

    Pbr2dMaterialPack {
        normal,
        height: ImageData {
            width: diffuse.width,
            height: diffuse.height,
            rgba: height_rgba,
            source_sha256: format!("{}_height", diffuse.source_sha256),
        },
        roughness: ImageData {
            width: diffuse.width,
            height: diffuse.height,
            rgba: rough_rgba,
            source_sha256: format!("{}_roughness", diffuse.source_sha256),
        },
        emissive: ImageData {
            width: diffuse.width,
            height: diffuse.height,
            rgba: emissive_rgba,
            source_sha256: format!("{}_emissive", diffuse.source_sha256),
        },
    }
}

/// CPU exact oracle evaluating Lambert diffuse + Blinn-Phong specular + 2D shadow occlusion.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_lit_surface(
    albedo: [f32; 3],
    normal: [f32; 3],
    spec_intensity: f32,
    shininess: f32,
    world_pos: [f32; 2],
    ambient: [f32; 3],
    lights: &[PointLight2d],
    occluders: &[LightOccluder2D],
) -> [f32; 3] {
    let mut segs = Vec::new();
    for occ in occluders {
        segs.extend(occ.to_segments());
    }
    let nlen = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
        .sqrt()
        .max(1e-5);
    let n = [normal[0] / nlen, normal[1] / nlen, normal[2] / nlen];

    let mut diff_acc = ambient;
    let mut spec_acc = [0.0_f32; 3];

    for l in lights {
        let base = l.contribution_at(world_pos);
        if base[0] <= 0.0 && base[1] <= 0.0 && base[2] <= 0.0 {
            continue;
        }
        let vis = shadow_visibility_segments(l, world_pos, &segs);
        let dx = l.position[0] - world_pos[0];
        let dy = l.position[1] - world_pos[1];
        let dz = l.height.max(0.08);
        let l_len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-5);
        let lx = dx / l_len;
        let ly = dy / l_len;
        let lz = dz / l_len;

        let ndotl = (n[0] * lx + n[1] * ly + n[2] * lz).max(0.0);
        // Blinn-Phong with viewer along +Z (0, 0, 1)
        let mut hx = lx;
        let mut hy = ly;
        let mut hz = lz + 1.0;
        let h_len = (hx * hx + hy * hy + hz * hz).sqrt().max(1e-5);
        hx /= h_len;
        hy /= h_len;
        hz /= h_len;
        let ndoth = (n[0] * hx + n[1] * hy + n[2] * hz).max(0.0);
        let spec_f = if spec_intensity > 0.0 && ndotl > 0.0 {
            ndoth.powf(shininess.max(1.0)) * spec_intensity
        } else {
            0.0
        };

        let sign = if l.blend_mode == LightBlendMode::Sub { -1.0 } else { 1.0 };
        for c in 0..3 {
            let scaled = base[c] * vis * sign;
            diff_acc[c] = (diff_acc[c] + scaled * ndotl).max(0.0);
            spec_acc[c] = (spec_acc[c] + scaled * spec_f).max(0.0);
        }
    }

    [
        (albedo[0] * diff_acc[0] + spec_acc[0]).clamp(0.0, 1.0),
        (albedo[1] * diff_acc[1] + spec_acc[1]).clamp(0.0, 1.0),
        (albedo[2] * diff_acc[2] + spec_acc[2]).clamp(0.0, 1.0),
    ]
}

const LIT_SPRITE_SHADER: &str = r#"
struct Uniforms {
    camera: mat4x4<f32>,
    ambient: vec4<f32>,      // r, g, b, _
    cfg_u32: vec4<u32>,      // light_count, seg_count, normal_srgb, spec_srgb
};

struct SpriteInst {
    center_size: vec4<f32>,  // cx, cy, sx, sy
    pivot_rot: vec4<f32>,    // px, py, rot, _
    uv_rect: vec4<f32>,      // u0, v0, u1, v1
    color: vec4<f32>,
    lit_params: vec4<f32>,   // normal_str, spec_str, shininess, flip_x
    mask_pad: vec4<f32>,     // mask_f32, 0, 0, 0
};

struct LightInst {
    pos_rad: vec4<f32>,
    color_int: vec4<f32>,
    cone: vec4<f32>,
    shadow_cfg: vec4<f32>,
    shadow_col: vec4<f32>,
    extra: vec4<f32>,
};

struct ShadowSeg {
    a_b: vec4<f32>,
    seg_meta: vec4<u32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(0) @binding(1)
var<storage, read> sprites: array<SpriteInst>;

@group(0) @binding(2)
var<storage, read> lights: array<LightInst>;

@group(0) @binding(3)
var<storage, read> segments: array<ShadowSeg>;

@group(1) @binding(0)
var diffuse_tex: texture_2d<f32>;

@group(1) @binding(1)
var sprite_sampler: sampler;

@group(1) @binding(2)
var normal_tex: texture_2d<f32>;

@group(1) @binding(3)
var spec_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world_pos: vec2<f32>,
    @location(3) lit_params: vec4<f32>,
    @location(4) rot_mask: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let s = sprites[ii];
    let corner = vec2<f32>(
        f32((vi << 1u) & 2u) * 0.5,
        f32(vi & 2u) * 0.5,
    );
    let local = (corner - s.pivot_rot.xy) * s.center_size.zw;
    let c = cos(s.pivot_rot.z);
    let sn = sin(s.pivot_rot.z);
    let world = s.center_size.xy + vec2<f32>(local.x * c - local.y * sn, local.x * sn + local.y * c);

    var out: VsOut;
    out.position = uniforms.camera * vec4<f32>(world, 0.0, 1.0);
    out.uv = mix(s.uv_rect.xy, s.uv_rect.zw, corner);
    out.color = s.color;
    out.world_pos = world;
    out.lit_params = s.lit_params;
    out.rot_mask = vec2<f32>(s.pivot_rot.z, s.mask_pad.x);
    return out;
}

fn ray_seg_occluded(lpos: vec2<f32>, p: vec2<f32>, seg: ShadowSeg) -> bool {
    let r = p - lpos;
    let s = seg.a_b.zw - seg.a_b.xy;
    let denom = r.x * s.y - r.y * s.x;
    if abs(denom) < 1e-6 {
        return false;
    }
    if seg.seg_meta.y == 1u && denom > 0.0 {
        return false;
    }
    if seg.seg_meta.y == 2u && denom < 0.0 {
        return false;
    }
    let qp = seg.a_b.xy - lpos;
    let t = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    return t > 0.002 && t < 0.996 && u >= 0.0 && u <= 1.0;
}

fn ray_visible(lpos: vec2<f32>, p: vec2<f32>, lmask: u32, seg_count: u32) -> f32 {
    for (var i: u32 = 0u; i < seg_count; i = i + 1u) {
        let seg = segments[i];
        if (seg.seg_meta.x & lmask) != 0u && ray_seg_occluded(lpos, p, seg) {
            return 0.0;
        }
    }
    return 1.0;
}

fn to_srgb_channel(x: f32) -> f32 {
    if x <= 0.0031308 {
        return x * 12.92;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let albedo = textureSampleLevel(diffuse_tex, sprite_sampler, in.uv, 0.0) * in.color;
    if albedo.a < 0.01 {
        discard;
    }

    var ns = textureSampleLevel(normal_tex, sprite_sampler, in.uv, 0.0).xyz;
    if uniforms.cfg_u32.z != 0u {
        ns = vec3<f32>(to_srgb_channel(ns.x), to_srgb_channel(ns.y), to_srgb_channel(ns.z));
    }
    let n_raw = ns * 2.0 - vec3<f32>(1.0);
    let n_str = in.lit_params.x;
    let flip_sign = select(1.0, -1.0, in.lit_params.w > 0.5);
    let nx = n_raw.x * n_str * flip_sign;
    let ny = n_raw.y * n_str;
    let cr = cos(in.rot_mask.x);
    let sr = sin(in.rot_mask.x);
    let rnx = nx * cr - ny * sr;
    let rny = nx * sr + ny * cr;
    let n = normalize(vec3<f32>(rnx, rny, max(n_raw.z, 0.08)));

    var sp_s = textureSampleLevel(spec_tex, sprite_sampler, in.uv, 0.0).r;
    if uniforms.cfg_u32.w != 0u {
        sp_s = to_srgb_channel(sp_s);
    }
    let spec_intensity = sp_s * in.lit_params.y;
    let shininess = max(in.lit_params.z, 1.0);
    let sprite_mask = u32(max(in.rot_mask.y, 0.0) + 0.5);

    var diff_acc = uniforms.ambient.rgb;
    var spec_acc = vec3<f32>(0.0, 0.0, 0.0);

    let lcount = uniforms.cfg_u32.x;
    let seg_count = uniforms.cfg_u32.y;

    for (var i: u32 = 0u; i < lcount; i = i + 1u) {
        let l = lights[i];
        let lmask = u32(max(l.shadow_cfg.w, 0.0) + 0.5);
        if (lmask & sprite_mask) == 0u {
            continue;
        }
        let dxy = in.world_pos - l.pos_rad.xy;
        let dist = length(dxy);
        if dist >= l.pos_rad.z || l.pos_rad.z <= 0.0 {
            continue;
        }
        var atten = pow(clamp(1.0 - dist / l.pos_rad.z, 0.0, 1.0), max(l.pos_rad.w, 0.1)) * max(l.color_int.w, 0.0);
        if l.cone.w > 0.5 && dist > 1e-4 {
            let dir = normalize(dxy);
            let ca = dot(dir, l.cone.xy);
            if ca < l.cone.z {
                atten = 0.0;
            } else {
                atten = atten * clamp((ca - l.cone.z) / max(1.0 - l.cone.z, 1e-3), 0.0, 1.0);
            }
        }
        if atten <= 0.0 {
            continue;
        }

        var vis = 1.0;
        if l.shadow_cfg.x > 0.5 && seg_count > 0u {
            vis = ray_visible(l.pos_rad.xy, in.world_pos, lmask, seg_count);
        }

        let dz = max(l.extra.x, 0.08);
        let lvec = normalize(vec3<f32>(l.pos_rad.x - in.world_pos.x, l.pos_rad.y - in.world_pos.y, dz));
        let ndotl = max(dot(n, lvec), 0.0);
        let hvec = normalize(lvec + vec3<f32>(0.0, 0.0, 1.0));
        let spec_f = select(0.0, pow(max(dot(n, hvec), 0.0), shininess) * spec_intensity, ndotl > 0.0 && spec_intensity > 0.0);

        let sign = select(1.0, -1.0, l.extra.y > 0.5);
        let lrgb = l.color_int.xyz * atten * vis * sign;
        diff_acc = max(diff_acc + lrgb * ndotl, vec3<f32>(0.0));
        spec_acc = max(spec_acc + lrgb * spec_f, vec3<f32>(0.0));
    }

    let lit_rgb = clamp(albedo.rgb * diff_acc + spec_acc, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(lit_rgb, albedo.a);
}
"#;

/// GPU instanced normal + specular-mapped 2D sprite renderer with shadow occlusion.
pub struct LitSprite2dPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    sprite_buf: wgpu::Buffer,
    light_buf: wgpu::Buffer,
    seg_buf: wgpu::Buffer,
    global_bg: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    linear_textures: RefCell<HashMap<String, Arc<wgpu::TextureView>>>,
    _flat_normal_tex: wgpu::Texture,
    flat_normal_view: wgpu::TextureView,
    _flat_spec_tex: wgpu::Texture,
    flat_spec_view: wgpu::TextureView,
    capacity: usize,
    camera: [f32; 16],
}

impl LitSprite2dPipeline {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat) -> Result<Self, RendererError> {
        let device = gpu.device();
        let queue = gpu.queue();
        let capacity = DEFAULT_LIT_SPRITE_CAPACITY;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("agp lit_sprite2d shader"),
            source: wgpu::ShaderSource::Wgsl(LIT_SPRITE_SHADER.into()),
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp lit_sprite2d uniforms"),
            size: 96, // mat4 + vec4 + vec4<u32>
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sprite_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp lit_sprite2d sprites"),
            size: (capacity * LIT_SPRITE_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp lit_sprite2d lights"),
            size: (DEFAULT_MAX_LIGHTS_2D * LIGHT_INST_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let seg_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("agp lit_sprite2d segs"),
            size: (MAX_OCCLUDER_SEGMENTS_2D * SEG_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let global_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp lit_sprite2d global bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("agp lit_sprite2d global bg"),
            layout: &global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: sprite_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: light_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: seg_buf.as_entire_binding(),
                },
            ],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("agp lit_sprite2d tex bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("agp lit_sprite2d sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let (_flat_normal_tex, flat_normal_view) =
            Self::create_1x1_linear(device, queue, "flat_normal", [128, 128, 255, 255]);
        let (_flat_spec_tex, flat_spec_view) =
            Self::create_1x1_linear(device, queue, "flat_spec", [0, 0, 0, 255]);

        let pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("agp lit_sprite2d pl"),
            bind_group_layouts: &[&global_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });

        device.push_error_scope(wgpu::ErrorFilter::Validation);
        crate::renderer::record_pipeline_creation();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("agp lit_sprite2d"),
            layout: Some(&pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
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
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        if let Some(message) = crate::renderer::pipeline::pop_error_scope_blocking(device) {
            return Err(RendererError::BadShader {
                stage: "lit_sprite2d",
                message,
            });
        }

        let identity = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];

        Ok(Self {
            pipeline,
            uniform_buf,
            sprite_buf,
            light_buf,
            seg_buf,
            global_bg,
            tex_bgl,
            sampler,
            linear_textures: RefCell::new(HashMap::new()),
            _flat_normal_tex,
            flat_normal_view,
            _flat_spec_tex,
            flat_spec_view,
            capacity,
            camera: identity,
        })
    }

    fn create_1x1_linear(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        rgba: [u8; 4],
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    /// Uploads a linear-space normal or specular texture (`Rgba8Unorm`) so values
    /// such as `(128, 128, 255)` decode without sRGB gamma distortion.
    pub fn register_linear_texture(
        &self,
        gpu: &GpuDevice,
        key: &str,
        image: &ImageData,
    ) -> Result<(), RendererError> {
        let tex = gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: Some(key),
            size: wgpu::Extent3d {
                width: image.width.max(1),
                height: image.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            wgpu::Extent3d {
                width: image.width.max(1),
                height: image.height.max(1),
                depth_or_array_layers: 1,
            },
        );
        let view = Arc::new(tex.create_view(&wgpu::TextureViewDescriptor::default()));
        self.linear_textures
            .borrow_mut()
            .insert(key.to_string(), view);
        Ok(())
    }

    pub fn has_linear_texture(&self, key: &str) -> bool {
        self.linear_textures.borrow().contains_key(key)
    }

    pub fn set_ortho_camera(&mut self, left: f32, right: f32, bottom: f32, top: f32) {
        let w = if (right - left).abs() < 1e-4 {
            1e-4
        } else {
            right - left
        };
        let h = if (bottom - top).abs() < 1e-4 {
            1e-4
        } else {
            bottom - top
        };
        self.camera = [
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
    }

    pub fn render_with(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        sprites: &[LitSprite2dCmd],
        ambient: [f32; 3],
        lights: &[PointLight2d],
        occluders: &[LightOccluder2D],
        store: &SpriteStore,
    ) -> Result<(), RendererError> {
        if sprites.is_empty() {
            return Ok(());
        }
        let device = gpu.device();
        let queue = gpu.queue();

        let lcount = lights.len().min(DEFAULT_MAX_LIGHTS_2D);
        if lcount > 0 {
            let mut lbytes = Vec::with_capacity(lcount * LIGHT_INST_STRIDE);
            for l in lights.iter().take(lcount) {
                for f in pack_light_inst(l) {
                    lbytes.extend_from_slice(&f.to_ne_bytes());
                }
            }
            queue.write_buffer(&self.light_buf, 0, &lbytes);
        }

        let mut segs = Vec::new();
        for occ in occluders {
            for seg in occ.to_segments() {
                if segs.len() >= MAX_OCCLUDER_SEGMENTS_2D {
                    break;
                }
                segs.push(seg);
            }
        }
        let scount = segs.len();
        if scount > 0 {
            let mut sbytes = Vec::with_capacity(scount * SEG_STRIDE);
            for s in &segs {
                for f in [s.a[0], s.a[1], s.b[0], s.b[1]] {
                    sbytes.extend_from_slice(&f.to_ne_bytes());
                }
                for u in [s.light_mask, s.cull_mode.as_u32(), 0u32, 0u32] {
                    sbytes.extend_from_slice(&u.to_ne_bytes());
                }
            }
            queue.write_buffer(&self.seg_buf, 0, &sbytes);
        }

        let draw_count = sprites.len().min(self.capacity);
        let mut sbytes = Vec::with_capacity(draw_count * LIT_SPRITE_STRIDE);
        for s in sprites.iter().take(draw_count) {
            for f in [
                s.center[0],
                s.center[1],
                s.size[0],
                s.size[1],
                s.pivot[0],
                s.pivot[1],
                s.rotation,
                0.0,
                s.uv[0],
                s.uv[1],
                s.uv[2],
                s.uv[3],
                s.color[0],
                s.color[1],
                s.color[2],
                s.color[3],
                s.normal_strength,
                s.specular_strength,
                s.shininess,
                if s.flip_x { 1.0 } else { 0.0 },
                (s.light_mask & 0xFFFF) as f32,
                0.0,
                0.0,
                0.0,
            ] {
                sbytes.extend_from_slice(&f.to_ne_bytes());
            }
        }
        queue.write_buffer(&self.sprite_buf, 0, &sbytes);

        let linear_map = self.linear_textures.borrow();

        for (i, s) in sprites.iter().take(draw_count).enumerate() {
            let diff_tex = store
                .get(&s.diffuse_texture)
                .ok_or_else(|| RendererError::ResourceReleased {
                    key: s.diffuse_texture.clone(),
                })?;

            let mut norm_srgb = 0u32;
            let norm_view: &wgpu::TextureView = if let Some(nk) = s.normal_texture.as_deref() {
                if let Some(lv) = linear_map.get(nk) {
                    lv.as_ref()
                } else if let Some(st) = store.get(nk) {
                    norm_srgb = 1;
                    &st.view
                } else {
                    &self.flat_normal_view
                }
            } else {
                &self.flat_normal_view
            };

            let mut spec_srgb = 0u32;
            let spec_view: &wgpu::TextureView = if let Some(sk) = s.specular_texture.as_deref() {
                if let Some(lv) = linear_map.get(sk) {
                    lv.as_ref()
                } else if let Some(st) = store.get(sk) {
                    spec_srgb = 1;
                    &st.view
                } else {
                    &self.flat_spec_view
                }
            } else {
                &self.flat_spec_view
            };

            let mut ubytes = Vec::with_capacity(96);
            for f in self.camera {
                ubytes.extend_from_slice(&f.to_ne_bytes());
            }
            for f in [ambient[0], ambient[1], ambient[2], 1.0] {
                ubytes.extend_from_slice(&f.to_ne_bytes());
            }
            for u in [lcount as u32, scount as u32, norm_srgb, spec_srgb] {
                ubytes.extend_from_slice(&u.to_ne_bytes());
            }
            queue.write_buffer(&self.uniform_buf, 0, &ubytes);

            let tex_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("agp lit_sprite2d tex bg"),
                layout: &self.tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&diff_tex.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(norm_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(spec_view),
                    },
                ],
            });

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("agp lit_sprite2d encode"),
            });
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("agp lit_sprite2d pass"),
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
                rpass.set_pipeline(&self.pipeline);
                rpass.set_bind_group(0, &self.global_bg, &[]);
                rpass.set_bind_group(1, &tex_bg, &[]);
                rpass.draw(0..4, i as u32..(i as u32 + 1));
            }
            queue.submit([encoder.finish()]);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{capture::capture_png, target::OffscreenTarget};

    #[test]
    fn sobel_normal_map_points_toward_bright_center_slope() {
        // Vertical dark left half -> bright right half (dh/dx > 0 -> nx < 0, R < 128)
        let mut rgba = vec![0u8; 8 * 8 * 4];
        for y in 0..8 {
            for x in 0..8 {
                let v = if x < 4 { 40u8 } else { 220u8 };
                let idx = (y * 8 + x) * 4;
                rgba[idx..idx + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let img = ImageData {
            width: 8,
            height: 8,
            rgba,
            source_sha256: "step".into(),
        };
        let norm = generate_normal_map_from_rgba(&img, 1.5);
        // At x=3..4 boundary, dh/dx > 0 so normal tilts -X => R < 128
        let r_edge = norm.rgba[(4 * 8 + 4) * 4];
        assert!(r_edge < 110, "expected left-tilting normal R<110, got {r_edge}");
        // Flat interior at x=1 stays neutral (~128)
        let r_flat = norm.rgba[(4 * 8 + 1) * 4];
        assert!((i32::from(r_flat) - 128).abs() <= 2);
    }

    #[test]
    fn specular_map_highlights_bright_saturated_pixels() {
        let mut rgba = vec![0u8; 2 * 2 * 4];
        rgba[0..4].copy_from_slice(&[40, 40, 40, 255]); // matte dark stone
        rgba[4..8].copy_from_slice(&[90, 220, 255, 255]); // bright cyan crystal
        let img = ImageData {
            width: 2,
            height: 2,
            rgba,
            source_sha256: "crystal".into(),
        };
        let spec = generate_specular_map_from_rgba(&img, 0.35);
        assert!(spec.rgba[4] > spec.rgba[0] + 100);
    }

    #[test]
    fn cpu_lit_surface_matches_directional_diffuse_specular_and_shadows() {
        let mut l_left = PointLight2d::radial([1.0, 5.0], 8.0, [1.0, 1.0, 1.0], 1.2);
        l_left.height = 0.35;
        let left_bevel_normal = [-0.8, 0.0, 0.6];
        let right_bevel_normal = [0.8, 0.0, 0.6];

        let lit_left_bevel = evaluate_lit_surface(
            [0.8, 0.8, 0.8],
            left_bevel_normal,
            0.5,
            24.0,
            [3.0, 5.0],
            [0.1, 0.1, 0.1],
            std::slice::from_ref(&l_left),
            &[],
        );
        let lit_right_bevel = evaluate_lit_surface(
            [0.8, 0.8, 0.8],
            right_bevel_normal,
            0.5,
            24.0,
            [3.0, 5.0],
            [0.1, 0.1, 0.1],
            std::slice::from_ref(&l_left),
            &[],
        );
        assert!(lit_left_bevel[0] > lit_right_bevel[0] + 0.3);

        // Add occluder blocking l_left -> [3.0, 5.0] drops to ambient * albedo
        l_left.shadow_enabled = true;
        let wall = LightOccluder2D::rect("blocker", [2.0, 4.0], [2.4, 6.0]);
        let shadowed = evaluate_lit_surface(
            [0.8, 0.8, 0.8],
            left_bevel_normal,
            0.5,
            24.0,
            [3.0, 5.0],
            [0.1, 0.1, 0.1],
            &[l_left],
            &[wall],
        );
        assert!(shadowed[0] < 0.12);
    }

    #[test]
    fn gpu_lit_sprite2d_responds_to_light_direction() {
        let gpu = GpuDevice::new().expect("GpuDevice");
        let target = OffscreenTarget::new(&gpu, 64, 64).expect("OffscreenTarget");
        let mut pipe = LitSprite2dPipeline::new(&gpu, OffscreenTarget::FORMAT).unwrap();
        pipe.set_ortho_camera(0.0, 4.0, 4.0, 0.0);

        let diffuse = ImageData {
            width: 2,
            height: 2,
            rgba: vec![200, 200, 200, 255].repeat(4),
            source_sha256: "diff".into(),
        };
        // Left pixel normal points LEFT (-X => R=25), right pixel normal points RIGHT (+X => R=230)
        let normal = ImageData {
            width: 2,
            height: 2,
            rgba: vec![
                25, 128, 220, 255, 230, 128, 220, 255,
                25, 128, 220, 255, 230, 128, 220, 255,
            ],
            source_sha256: "norm".into(),
        };
        let mut store = SpriteStore::default();
        store.get_or_upload(&gpu, "diff", &diffuse).unwrap();
        pipe.register_linear_texture(&gpu, "norm", &normal).unwrap();

        let mut cmd = LitSprite2dCmd::new([2.0, 2.0], [2.0, 2.0], [0.0, 0.0, 1.0, 1.0], "diff");
        cmd.normal_texture = Some("norm".into());
        cmd.normal_strength = 1.0;

        // Clear target dark first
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

        // Light placed strictly on the LEFT side (x=0.5, y=2.0)
        let mut light = PointLight2d::radial([0.5, 2.0], 6.0, [1.0, 1.0, 1.0], 1.5);
        light.height = 0.25;

        pipe.render_with(
            &gpu,
            target.view(),
            &[cmd],
            [0.08, 0.08, 0.1],
            &[light],
            &[],
            &store,
        )
        .unwrap();

        let (png_bytes, _) = capture_png(&gpu, &target).unwrap();
        let im = image::load_from_memory(&png_bytes).unwrap().to_rgba8();
        // Left bevel pixel x=20,y=32 vs Right bevel pixel x=44,y=32
        let p_left = im.get_pixel(20, 32)[0];
        let p_right = im.get_pixel(44, 32)[0];
        assert!(
            p_left > p_right + 60,
            "left light must make left-facing bevel ({p_left}) much brighter than right-facing ({p_right})"
        );
    }

    #[test]
    fn pbr2d_pack_generates_four_consistent_maps() {
        let mut rgba = vec![0u8; 8 * 8 * 4];
        for y in 0..8 {
            for x in 0..8 {
                let i = (y * 8 + x) * 4;
                if x >= 5 && y >= 5 {
                    rgba[i..i + 4].copy_from_slice(&[250, 235, 160, 255]);
                } else {
                    rgba[i..i + 4].copy_from_slice(&[60 + (x as u8) * 15, 70, 95, 255]);
                }
            }
        }
        let img = ImageData {
            width: 8,
            height: 8,
            rgba,
            source_sha256: "pbr_src".into(),
        };
        let pack = generate_pbr2d_pack(&img, 1.5, 0.72);
        assert_eq!((pack.normal.width, pack.normal.height), (8, 8));
        assert_eq!((pack.height.width, pack.height.height), (8, 8));
        assert_eq!((pack.roughness.width, pack.roughness.height), (8, 8));
        assert_eq!((pack.emissive.width, pack.emissive.height), (8, 8));
        // Emissive center pixel (6,6) must glow while matte pixel (1,1) stays 0
        let glow_i = (6 * 8 + 6) * 4;
        let dark_i = (1 * 8 + 1) * 4;
        assert!(pack.emissive.rgba[glow_i] > 100);
        assert_eq!(pack.emissive.rgba[dark_i], 0);
        assert!(pack.roughness.rgba[dark_i] > pack.roughness.rgba[glow_i]);
    }
}
