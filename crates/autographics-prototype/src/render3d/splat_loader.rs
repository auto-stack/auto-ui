//! 3D Gaussian Splatting asset loaders (`.splat`, `.ply`, `.spz`) and
//! deterministic procedural Gaussian clouds (`age3d.gaussian-splat.v1`, W3-4).

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;

use glam::{Quat, Vec3};

use super::lighting_env::LightingEnvError;

pub const MAX_SPLATS: usize = 524_288;
const SH_C0: f32 = 0.28209479177387814;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplatPreset {
    Bonsai,
    Garden,
    Ring,
    Sculpture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SplatSortMode {
    GpuRadix,
    None,
}

/// GPU-ready 64-byte splat record (4 x vec4<f32> matching WGSL storage layout).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawSplat {
    /// xyz = local position, w = opacity in [0, 1]
    pub pos_opacity: [f32; 4],
    /// xyz = 3D Gaussian standard deviations, w = 0
    pub scale_pad: [f32; 4],
    /// xyzw unit quaternion
    pub quat: [f32; 4],
    /// rgb = linear albedo/SH-DC color, w = 1
    pub color_pad: [f32; 4],
}

impl RawSplat {
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: RawSplat is #[repr(C)] of four [f32; 4] arrays with no padding.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const RawSplat) as *const u8,
                std::mem::size_of::<RawSplat>(),
            )
        }
    }
}

pub fn splats_as_bytes(splats: &[RawSplat]) -> &[u8] {
    // SAFETY: RawSplat is #[repr(C)] of [f32; 4] fields with no uninitialized padding.
    unsafe {
        std::slice::from_raw_parts(
            splats.as_ptr() as *const u8,
            std::mem::size_of_val(splats),
        )
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn validate_count(count: usize) -> Result<(), LightingEnvError> {
    if count == 0 {
        return Err(LightingEnvError::Invalid("splat cloud must contain at least 1 splat"));
    }
    if count > MAX_SPLATS {
        return Err(LightingEnvError::Budget(
            "splat3d: count exceeds MAX_SPLATS (524288)",
        ));
    }
    Ok(())
}

fn sanitize_quat(xyzw: [f32; 4]) -> [f32; 4] {
    let q = Quat::from_xyzw(xyzw[0], xyzw[1], xyzw[2], xyzw[3]);
    if !q.is_finite() || q.length_squared() < 1e-12 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        let q = q.normalize();
        [q.x, q.y, q.z, q.w]
    }
}

/// Load a `.splat`, `.ply`, or `.spz` file from disk.
pub fn load_splat_file(path: &Path) -> Result<Vec<RawSplat>, LightingEnvError> {
    let bytes = std::fs::read(path)
        .map_err(|_| LightingEnvError::Invalid("splat3d: failed to read source file"))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "splat" => parse_splat_bytes(&bytes),
        "ply" => parse_ply_bytes(&bytes),
        "spz" => parse_spz_bytes(&bytes),
        _ => Err(LightingEnvError::Invalid(
            "splat3d: unsupported source extension (expected .splat, .ply, or .spz)",
        )),
    }
}

/// Parse standard Antimatter15 `.splat` binary records (32 bytes per splat):
/// pos [f32;3], scale [f32;3], rgba [u8;4], rot_wxyz [u8;4].
pub fn parse_splat_bytes(bytes: &[u8]) -> Result<Vec<RawSplat>, LightingEnvError> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(32) {
        return Err(LightingEnvError::Invalid(
            "splat3d: .splat byte length must be a non-zero multiple of 32",
        ));
    }
    let count = bytes.len() / 32;
    validate_count(count)?;
    let mut out = Vec::with_capacity(count);
    for chunk in bytes.chunks_exact(32) {
        let x = f32::from_le_bytes(chunk[0..4].try_into().unwrap());
        let y = f32::from_le_bytes(chunk[4..8].try_into().unwrap());
        let z = f32::from_le_bytes(chunk[8..12].try_into().unwrap());
        let sx = f32::from_le_bytes(chunk[12..16].try_into().unwrap());
        let sy = f32::from_le_bytes(chunk[16..20].try_into().unwrap());
        let sz = f32::from_le_bytes(chunk[20..24].try_into().unwrap());
        if ![x, y, z, sx, sy, sz].into_iter().all(f32::is_finite) {
            return Err(LightingEnvError::Invalid("splat3d: non-finite values in .splat"));
        }
        let r = srgb_to_linear(chunk[24] as f32 / 255.0);
        let g = srgb_to_linear(chunk[25] as f32 / 255.0);
        let b = srgb_to_linear(chunk[26] as f32 / 255.0);
        let a = (chunk[27] as f32 / 255.0).clamp(0.0, 1.0);
        let qw = (chunk[28] as f32 - 128.0) / 128.0;
        let qx = (chunk[29] as f32 - 128.0) / 128.0;
        let qy = (chunk[30] as f32 - 128.0) / 128.0;
        let qz = (chunk[31] as f32 - 128.0) / 128.0;
        out.push(RawSplat {
            pos_opacity: [x, y, z, a],
            scale_pad: [sx.abs().clamp(1e-4, 16.0), sy.abs().clamp(1e-4, 16.0), sz.abs().clamp(1e-4, 16.0), 0.0],
            quat: sanitize_quat([qx, qy, qz, qw]),
            color_pad: [r, g, b, 1.0],
        });
    }
    Ok(out)
}

#[derive(Clone, Copy)]
enum PlyType {
    Char,
    UChar,
    Short,
    UShort,
    Int,
    UInt,
    Float,
    Double,
}

impl PlyType {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "char" | "int8" => Some(Self::Char),
            "uchar" | "uint8" => Some(Self::UChar),
            "short" | "int16" => Some(Self::Short),
            "ushort" | "uint16" => Some(Self::UShort),
            "int" | "int32" => Some(Self::Int),
            "uint" | "uint32" => Some(Self::UInt),
            "float" | "float32" => Some(Self::Float),
            "double" | "float64" => Some(Self::Double),
            _ => None,
        }
    }

    fn size(self) -> usize {
        match self {
            Self::Char | Self::UChar => 1,
            Self::Short | Self::UShort => 2,
            Self::Int | Self::UInt | Self::Float => 4,
            Self::Double => 8,
        }
    }

    fn read_le(self, bytes: &[u8]) -> f32 {
        match self {
            Self::Char => (bytes[0] as i8) as f32,
            Self::UChar => bytes[0] as f32 / 255.0,
            Self::Short => i16::from_le_bytes(bytes[0..2].try_into().unwrap()) as f32,
            Self::UShort => u16::from_le_bytes(bytes[0..2].try_into().unwrap()) as f32,
            Self::Int => i32::from_le_bytes(bytes[0..4].try_into().unwrap()) as f32,
            Self::UInt => u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as f32,
            Self::Float => f32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            Self::Double => f64::from_le_bytes(bytes[0..8].try_into().unwrap()) as f32,
        }
    }
}

/// Parse standard 3DGS `.ply` (ASCII 1.0 or `binary_little_endian 1.0`).
pub fn parse_ply_bytes(bytes: &[u8]) -> Result<Vec<RawSplat>, LightingEnvError> {
    let header_end = find_ply_header_end(bytes)
        .ok_or(LightingEnvError::Invalid("splat3d: missing end_header in .ply"))?;
    let header = std::str::from_utf8(&bytes[..header_end])
        .map_err(|_| LightingEnvError::Invalid("splat3d: non-UTF8 .ply header"))?;
    let body = &bytes[header_end..];

    let mut lines = header.lines();
    if lines.next().map(str::trim) != Some("ply") {
        return Err(LightingEnvError::Invalid("splat3d: invalid .ply magic"));
    }
    let mut is_ascii = false;
    let mut is_binary_le = false;
    let mut vertex_count: Option<usize> = None;
    let mut in_vertex = false;
    let mut props: Vec<(String, PlyType)> = Vec::new();

    for raw_line in lines {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("comment") || line.starts_with("obj_info") {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["format", "ascii", _] => is_ascii = true,
            ["format", "binary_little_endian", _] => is_binary_le = true,
            ["format", ..] => {
                return Err(LightingEnvError::Invalid("splat3d: unsupported .ply format"));
            }
            ["element", "vertex", n] => {
                in_vertex = true;
                vertex_count = n.parse::<usize>().ok();
            }
            ["element", ..] => {
                in_vertex = false;
            }
            ["property", "list", ..] if in_vertex => {
                return Err(LightingEnvError::Invalid(
                    "splat3d: list properties in vertex element are unsupported",
                ));
            }
            ["property", ty, name] if in_vertex => {
                let pty = PlyType::from_str(ty)
                    .ok_or(LightingEnvError::Invalid("splat3d: unknown .ply property type"))?;
                props.push(((*name).to_string(), pty));
            }
            ["end_header"] => break,
            _ => {}
        }
    }

    if !is_ascii && !is_binary_le {
        return Err(LightingEnvError::Invalid("splat3d: missing format in .ply header"));
    }
    let count = vertex_count.ok_or(LightingEnvError::Invalid("splat3d: missing vertex count in .ply"))?;
    validate_count(count)?;

    let mut idx_map = HashMap::with_capacity(props.len());
    let mut offsets = Vec::with_capacity(props.len());
    let mut stride = 0usize;
    for (i, (name, pty)) in props.iter().enumerate() {
        idx_map.insert(name.as_str(), i);
        offsets.push(stride);
        stride += pty.size();
    }

    let get_idx = |name: &str| idx_map.get(name).copied();
    let ix = get_idx("x").ok_or(LightingEnvError::Invalid("splat3d: .ply missing x"))?;
    let iy = get_idx("y").ok_or(LightingEnvError::Invalid("splat3d: .ply missing y"))?;
    let iz = get_idx("z").ok_or(LightingEnvError::Invalid("splat3d: .ply missing z"))?;
    let if0 = get_idx("f_dc_0");
    let if1 = get_idx("f_dc_1");
    let if2 = get_idx("f_dc_2");
    let ir = get_idx("red");
    let ig = get_idx("green");
    let ib = get_idx("blue");
    let iop = get_idx("opacity");
    let is0 = get_idx("scale_0");
    let is1 = get_idx("scale_1");
    let is2 = get_idx("scale_2");
    let ir0 = get_idx("rot_0");
    let ir1 = get_idx("rot_1");
    let ir2 = get_idx("rot_2");
    let ir3 = get_idx("rot_3");

    let build_splat = |vals: &[f32]| -> Result<RawSplat, LightingEnvError> {
        let x = vals[ix];
        let y = vals[iy];
        let z = vals[iz];
        if ![x, y, z].into_iter().all(f32::is_finite) {
            return Err(LightingEnvError::Invalid("splat3d: non-finite .ply position"));
        }
        let (r, g, b) = match (if0, if1, if2) {
            (Some(a), Some(c), Some(d)) => (
                srgb_to_linear((0.5 + SH_C0 * vals[a]).clamp(0.0, 1.0)),
                srgb_to_linear((0.5 + SH_C0 * vals[c]).clamp(0.0, 1.0)),
                srgb_to_linear((0.5 + SH_C0 * vals[d]).clamp(0.0, 1.0)),
            ),
            _ => match (ir, ig, ib) {
                (Some(a), Some(c), Some(d)) => (
                    srgb_to_linear(vals[a]),
                    srgb_to_linear(vals[c]),
                    srgb_to_linear(vals[d]),
                ),
                _ => (0.8, 0.8, 0.8),
            },
        };
        let alpha = iop.map_or(0.95, |i| sigmoid(vals[i]).clamp(0.0, 1.0));
        let (sx, sy, sz) = match (is0, is1, is2) {
            (Some(a), Some(c), Some(d)) => (
                vals[a].exp().clamp(1e-4, 16.0),
                vals[c].exp().clamp(1e-4, 16.0),
                vals[d].exp().clamp(1e-4, 16.0),
            ),
            _ => (0.03, 0.03, 0.03),
        };
        let quat = match (ir0, ir1, ir2, ir3) {
            (Some(w), Some(qx), Some(qy), Some(qz)) => {
                sanitize_quat([vals[qx], vals[qy], vals[qz], vals[w]])
            }
            _ => [0.0, 0.0, 0.0, 1.0],
        };
        Ok(RawSplat {
            pos_opacity: [x, y, z, alpha],
            scale_pad: [sx, sy, sz, 0.0],
            quat,
            color_pad: [r, g, b, 1.0],
        })
    };

    let mut out = Vec::with_capacity(count);
    if is_binary_le {
        let required = count
            .checked_mul(stride)
            .ok_or(LightingEnvError::Invalid("splat3d: .ply byte size overflow"))?;
        if body.len() < required {
            return Err(LightingEnvError::Invalid("splat3d: truncated binary .ply body"));
        }
        let mut vals = vec![0.0f32; props.len()];
        for row in 0..count {
            let base = row * stride;
            for (i, (_, pty)) in props.iter().enumerate() {
                let off = base + offsets[i];
                let raw = pty.read_le(&body[off..off + pty.size()]);
                vals[i] = raw;
            }
            out.push(build_splat(&vals)?);
        }
    } else {
        let body_str = std::str::from_utf8(body)
            .map_err(|_| LightingEnvError::Invalid("splat3d: non-UTF8 ASCII .ply body"))?;
        let mut vals = vec![0.0f32; props.len()];
        let mut parsed_rows = 0usize;
        for line in body_str.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let tokens: Vec<&str> = trimmed.split_whitespace().collect();
            if tokens.len() < props.len() {
                return Err(LightingEnvError::Invalid("splat3d: short vertex row in ASCII .ply"));
            }
            for (i, (_, pty)) in props.iter().enumerate() {
                let mut v = tokens[i]
                    .parse::<f32>()
                    .map_err(|_| LightingEnvError::Invalid("splat3d: invalid number in ASCII .ply"))?;
                if matches!(pty, PlyType::UChar) {
                    v /= 255.0;
                }
                vals[i] = v;
            }
            out.push(build_splat(&vals)?);
            parsed_rows += 1;
            if parsed_rows == count {
                break;
            }
        }
        if parsed_rows < count {
            return Err(LightingEnvError::Invalid("splat3d: truncated ASCII .ply vertices"));
        }
    }
    Ok(out)
}

fn find_ply_header_end(bytes: &[u8]) -> Option<usize> {
    let needle_lf = b"end_header\n";
    let needle_crlf = b"end_header\r\n";
    let search_len = bytes.len().min(64 * 1024);
    let slice = &bytes[..search_len];
    if let Some(pos) = slice.windows(needle_crlf.len()).position(|w| w == needle_crlf) {
        return Some(pos + needle_crlf.len());
    }
    slice
        .windows(needle_lf.len())
        .position(|w| w == needle_lf)
        .map(|pos| pos + needle_lf.len())
}

/// Parse Niantic `.spz` (`NGSP` 16-byte header + packed splat attributes).
/// Note: raw uncompressed `NGSP` streams are decoded directly; gzip-wrapped
/// streams are rejected cleanly without external compression dependencies unless
/// stored-only deflate blocks are used.
pub fn parse_spz_bytes(bytes: &[u8]) -> Result<Vec<RawSplat>, LightingEnvError> {
    let payload = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        return Err(LightingEnvError::Invalid(
            "splat3d: gzip-compressed .spz requires raw NGSP payload in offline runtime",
        ));
    } else {
        bytes
    };

    if payload.len() < 16 {
        return Err(LightingEnvError::Invalid("splat3d: truncated .spz header"));
    }
    let magic = u32::from_le_bytes(payload[0..4].try_into().unwrap());
    if magic != 0x5053_474e {
        return Err(LightingEnvError::Invalid("splat3d: invalid .spz NGSP magic"));
    }
    let version = u32::from_le_bytes(payload[4..8].try_into().unwrap());
    if !(1..=3).contains(&version) {
        return Err(LightingEnvError::Invalid("splat3d: unsupported .spz version"));
    }
    let num_points = u32::from_le_bytes(payload[8..12].try_into().unwrap()) as usize;
    validate_count(num_points)?;
    let _sh_degree = payload[12];
    let fractional_bits = payload[13].min(24);
    let pos_scale = 1.0f32 / (1u32 << fractional_bits) as f32;

    // Layout: positions (9 bytes per splat i24x3), alphas (1B), colors (3B),
    // scales (3B), rotations (3B).
    let pos_len = num_points * 9;
    let alpha_len = num_points;
    let color_len = num_points * 3;
    let scale_len = num_points * 3;
    let rot_len = num_points * 3;
    let min_bytes = 16 + pos_len + alpha_len + color_len + scale_len + rot_len;
    if payload.len() < min_bytes {
        return Err(LightingEnvError::Invalid("splat3d: truncated .spz attribute payload"));
    }

    let pos_slice = &payload[16..16 + pos_len];
    let alpha_slice = &payload[16 + pos_len..16 + pos_len + alpha_len];
    let color_slice = &payload[16 + pos_len + alpha_len..16 + pos_len + alpha_len + color_len];
    let scale_slice =
        &payload[16 + pos_len + alpha_len + color_len..16 + pos_len + alpha_len + color_len + scale_len];
    let rot_slice = &payload[16 + pos_len + alpha_len + color_len + scale_len
        ..16 + pos_len + alpha_len + color_len + scale_len + rot_len];

    let decode_i24 = |b: &[u8]| -> f32 {
        let mut raw = (b[0] as i32) | ((b[1] as i32) << 8) | ((b[2] as i32) << 16);
        if (raw & 0x0080_0000) != 0 {
            raw |= !0x00FF_FFFF;
        }
        raw as f32 * pos_scale
    };

    let mut out = Vec::with_capacity(num_points);
    for i in 0..num_points {
        let p = &pos_slice[i * 9..i * 9 + 9];
        let x = decode_i24(&p[0..3]);
        let y = decode_i24(&p[3..6]);
        let z = decode_i24(&p[6..9]);
        let alpha = (alpha_slice[i] as f32 / 255.0).clamp(0.0, 1.0);
        let c = &color_slice[i * 3..i * 3 + 3];
        let r = srgb_to_linear(((c[0] as f32 / 255.0 - 0.5) / 0.15 * SH_C0 + 0.5).clamp(0.0, 1.0));
        let g = srgb_to_linear(((c[1] as f32 / 255.0 - 0.5) / 0.15 * SH_C0 + 0.5).clamp(0.0, 1.0));
        let b = srgb_to_linear(((c[2] as f32 / 255.0 - 0.5) / 0.15 * SH_C0 + 0.5).clamp(0.0, 1.0));
        let s = &scale_slice[i * 3..i * 3 + 3];
        let sx = (s[0] as f32 / 16.0 - 10.0).exp().clamp(1e-4, 16.0);
        let sy = (s[1] as f32 / 16.0 - 10.0).exp().clamp(1e-4, 16.0);
        let sz = (s[2] as f32 / 16.0 - 10.0).exp().clamp(1e-4, 16.0);
        let rt = &rot_slice[i * 3..i * 3 + 3];
        let qx = rt[0] as f32 / 127.5 - 1.0;
        let qy = rt[1] as f32 / 127.5 - 1.0;
        let qz = rt[2] as f32 / 127.5 - 1.0;
        let qw = (1.0 - qx * qx - qy * qy - qz * qz).max(0.0).sqrt();
        out.push(RawSplat {
            pos_opacity: [x, y, z, alpha],
            scale_pad: [sx, sy, sz, 0.0],
            quat: sanitize_quat([qx, qy, qz, qw]),
            color_pad: [r, g, b, 1.0],
        });
    }
    Ok(out)
}

#[inline]
fn next_rng(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let top = ((*state >> 32) as u32) & 0x00FF_FFFF;
    top as f32 / 16_777_216.0
}

fn orient_tangent(tangent: Vec3) -> [f32; 4] {
    let t = tangent.try_normalize().unwrap_or(Vec3::X);
    let q = Quat::from_rotation_arc(Vec3::X, t);
    [q.x, q.y, q.z, q.w]
}

fn hsv_to_linear(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = (h.fract() + 1.0).fract() * 6.0;
    let f = h6.fract();
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match h6 as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)]
}

/// Deterministically synthesize a procedural cloud of anisotropic 3D Gaussians.
pub fn generate_procedural_cloud(
    preset: SplatPreset,
    count: u32,
    seed: i32,
) -> Result<Vec<RawSplat>, LightingEnvError> {
    let count_usize = count as usize;
    validate_count(count_usize)?;
    let mut rng = (seed as i64 as u64) ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = Vec::with_capacity(count_usize);

    match preset {
        SplatPreset::Sculpture => {
            // Anisotropic trefoil knot + orbiting aureole halo, richly chromatic for
            // visible depth sorting and alpha compositing tests.
            for i in 0..count_usize {
                let u = i as f32 / count_usize as f32;
                let t = u * TAU;
                let (center, tangent, color, sx, syz, opacity) = if i % 6 == 0 {
                    // Inner shimmering core
                    let phi = t * 5.0;
                    let theta = (next_rng(&mut rng) - 0.5) * 1.4;
                    let r = 0.65 + 0.18 * (phi * 2.0).cos();
                    let p = Vec3::new(
                        r * theta.cos() * phi.cos(),
                        1.45 + r * theta.sin(),
                        r * theta.cos() * phi.sin(),
                    );
                    let tan = Vec3::new(-phi.sin(), 0.35, phi.cos());
                    let col = hsv_to_linear(0.08 + u * 0.45, 0.85, 0.98);
                    (p, tan, col, 0.085, 0.026, 0.78)
                } else {
                    // Trefoil knot ribbon
                    let cx = t.sin() + 2.0 * (2.0 * t).sin();
                    let cy = t.cos() - 2.0 * (2.0 * t).cos();
                    let cz = -(3.0 * t).sin();
                    let dx = t.cos() + 4.0 * (2.0 * t).cos();
                    let dy = -t.sin() + 4.0 * (2.0 * t).sin();
                    let dz = -3.0 * (3.0 * t).cos();
                    let jitter = Vec3::new(
                        (next_rng(&mut rng) - 0.5) * 0.28,
                        (next_rng(&mut rng) - 0.5) * 0.28,
                        (next_rng(&mut rng) - 0.5) * 0.28,
                    );
                    let p = Vec3::new(cx * 0.56, 1.45 + cz * 0.62, cy * 0.56) + jitter;
                    let tan = Vec3::new(dx * 0.56, dz * 0.62, dy * 0.56);
                    let col = hsv_to_linear(u + (next_rng(&mut rng) - 0.5) * 0.05, 0.82, 0.94);
                    (p, tan, col, 0.11, 0.032, 0.84)
                };
                out.push(RawSplat {
                    pos_opacity: [center.x, center.y, center.z, opacity],
                    scale_pad: [sx, syz, syz * 0.85, 0.0],
                    quat: orient_tangent(tangent),
                    color_pad: [color[0], color[1], color[2], 1.0],
                });
            }
        }
        SplatPreset::Bonsai => {
            for i in 0..count_usize {
                let u = i as f32 / count_usize as f32;
                let (pos, tan, col, sx, sy, opacity) = if u < 0.24 {
                    // Mossy soil mound
                    let r = next_rng(&mut rng).sqrt() * 1.65;
                    let ang = next_rng(&mut rng) * TAU;
                    let h = 0.08 + 0.22 * (1.0 - r / 1.75) + (next_rng(&mut rng) - 0.5) * 0.06;
                    let p = Vec3::new(r * ang.cos(), h, r * ang.sin());
                    let col = hsv_to_linear(0.28 + next_rng(&mut rng) * 0.07, 0.72, 0.45 + 0.25 * next_rng(&mut rng));
                    (p, Vec3::new(-ang.sin(), 0.2, ang.cos()), col, 0.09, 0.038, 0.88)
                } else if u < 0.46 {
                    // Gnarled trunk + boughs
                    let s = (u - 0.24) / 0.22;
                    let sway = (s * 4.2).sin() * 0.35;
                    let twist = s * 3.0;
                    let rad = (1.0 - s * 0.75) * 0.22;
                    let a = next_rng(&mut rng) * TAU;
                    let p = Vec3::new(
                        sway + rad * a.cos(),
                        0.15 + s * 2.1,
                        (twist * 0.7).cos() * 0.25 + rad * a.sin(),
                    );
                    let col = hsv_to_linear(0.075, 0.52, 0.34 + 0.14 * next_rng(&mut rng));
                    (p, Vec3::new((s * 4.2).cos() * 0.4, 1.0, 0.1), col, 0.095, 0.042, 0.92)
                } else {
                    // 3 foliage cloud tiers
                    let tier = i % 3;
                    let centers = [
                        Vec3::new(0.45, 2.25, 0.15),
                        Vec3::new(-0.72, 1.85, -0.35),
                        Vec3::new(0.15, 1.65, 0.65),
                    ];
                    let radii = [Vec3::new(0.95, 0.45, 0.75), Vec3::new(0.75, 0.36, 0.62), Vec3::new(0.68, 0.34, 0.58)];
                    let dir = Vec3::new(
                        next_rng(&mut rng) * 2.0 - 1.0,
                        next_rng(&mut rng) * 2.0 - 1.0,
                        next_rng(&mut rng) * 2.0 - 1.0,
                    );
                    let shell = next_rng(&mut rng).powf(0.38);
                    let p = centers[tier] + dir.normalize_or_zero() * radii[tier] * shell;
                    let hue = if tier == 0 { 0.33 } else { 0.29 };
                    let col = hsv_to_linear(hue + (next_rng(&mut rng) - 0.5) * 0.06, 0.78, 0.55 + 0.38 * (1.0 - shell * 0.4));
                    (p, dir + Vec3::Y * 0.2, col, 0.075, 0.032, 0.76)
                };
                out.push(RawSplat {
                    pos_opacity: [pos.x, pos.y, pos.z, opacity],
                    scale_pad: [sx, sy, sy * 0.9, 0.0],
                    quat: orient_tangent(tan),
                    color_pad: [col[0], col[1], col[2], 1.0],
                });
            }
        }
        SplatPreset::Garden => {
            for i in 0..count_usize {
                let ring_idx = i % 4;
                let ang = next_rng(&mut rng) * TAU;
                let radial_jitter = (next_rng(&mut rng) - 0.5) * 0.45;
                let r = 0.6 + ring_idx as f32 * 0.58 + radial_jitter;
                let height = 0.12 + 0.55 * (1.0 - ring_idx as f32 / 4.0) + (next_rng(&mut rng) - 0.5) * 0.22;
                let pos = Vec3::new(r * ang.cos(), height, r * ang.sin());
                let tan = Vec3::new(-ang.sin(), 0.25, ang.cos());
                let hue = 0.22 + ring_idx as f32 * 0.17 + next_rng(&mut rng) * 0.06;
                let col = hsv_to_linear(hue, 0.80, 0.85);
                out.push(RawSplat {
                    pos_opacity: [pos.x, pos.y, pos.z, 0.82],
                    scale_pad: [0.085, 0.034, 0.034, 0.0],
                    quat: orient_tangent(tan),
                    color_pad: [col[0], col[1], col[2], 1.0],
                });
            }
        }
        SplatPreset::Ring => {
            for i in 0..count_usize {
                let u = i as f32 / count_usize as f32;
                let theta = u * TAU;
                let phi = next_rng(&mut rng) * TAU;
                let major = 1.65;
                let minor = 0.38 * next_rng(&mut rng).sqrt();
                let x = (major + minor * phi.cos()) * theta.cos();
                let z = (major + minor * phi.cos()) * theta.sin();
                let y = 1.35 + minor * phi.sin() + 0.22 * (theta * 3.0).sin();
                let tan = Vec3::new(-theta.sin(), 0.3 * (theta * 3.0).cos(), theta.cos());
                let col = hsv_to_linear(u * 0.9 + 0.55, 0.86, 0.96);
                out.push(RawSplat {
                    pos_opacity: [x, y, z, 0.84],
                    scale_pad: [0.105, 0.030, 0.030, 0.0],
                    quat: orient_tangent(tan),
                    color_pad: [col[0], col[1], col[2], 1.0],
                });
            }
        }
    }
    Ok(out)
}
