//! Indexed, UV-mapped unit meshes for instanced hard-surface details.

use super::procedural::{ProceduralError, MAX_PRIMITIVE_SEGMENTS};
use crate::assets::{textured::MeshVisual, MaterialDef, MeshData, ModelData};
use glam::{Mat4, Vec3};
use sha2::{Digest, Sha256};
use std::f32::consts::TAU;

#[derive(Default)]
struct Mesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Mesh {
    // The two increasing grid directions cross to the outward normal.
    fn grid(&mut self, w: u32, h: u32, sample: impl Fn(u32, u32) -> (Vec3, Vec3, [f32; 2])) {
        for j in 0..=h {
            for i in 0..=w {
                let a = self.positions.len() as u32;
                let (p, n, uv) = sample(i, j);
                self.positions.push(p.to_array());
                self.normals.push(n.to_array());
                self.uv.push(uv);
                if i < w && j < h {
                    let b = a + w + 1;
                    self.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
                }
            }
        }
    }

    fn finish(self, name: &str, radius: f32, segments: u32) -> ModelData {
        let key = format!(
            "age3d.hard_surface.v1:{name}:{}:{segments}",
            radius.to_bits()
        );
        ModelData {
            source_sha256: format!("{:x}", Sha256::digest(key.as_bytes())),
            meshes: vec![MeshData {
                name: name.into(),
                positions: self.positions,
                normals: self.normals,
                indices: self.indices,
                material: MaterialDef {
                    name: name.into(),
                    base_color: [1.0; 4],
                    metallic: 0.0,
                    roughness: 0.5,
                },
                visual: Some(MeshVisual {
                    uv: self.uv,
                    vertex_colors: None,
                    image: None,
                    normal_image: None,
                    normal_scale: 1.0,
                    metallic_roughness_image: None,
                    occlusion_in_mr: false,
                    emissive_image: None,
                    emissive_factor: [0.0; 3],
                    alpha_mode: Default::default(),
                    sampling: Default::default(),
                    double_sided: false,
                    node_index: 0,
                    mesh_index: 0,
                    primitive_index: 0,
                    world: Mat4::IDENTITY.to_cols_array_2d(),
                }),
            }],
        }
    }
}

/// Centered unit cube. Each face contributes `segments` strips per rounded edge
/// and a single flat center quad. Face seams share positions and normals.
pub fn rounded_box(radius: f32, segments: u32) -> Result<ModelData, ProceduralError> {
    if segments == 0 || !(radius > 0.0 && radius < 0.5) {
        return Err(ProceduralError::Invalid("rounded box radius or segments"));
    }
    if segments > (MAX_PRIMITIVE_SEGMENTS - 1) / 2 {
        return Err(ProceduralError::Budget("rounded box face segments"));
    }
    // Avoid coincident samples at f32 precision on the unit cube.
    if radius / segments as f32 <= f32::EPSILON || 0.5 - radius <= f32::EPSILON {
        return Err(ProceduralError::Invalid("rounded box feature too small"));
    }
    let mut mesh = Mesh::default();
    let steps = 2 * segments + 1;
    let coord = |i: u32| {
        let d = 0.5 - radius * i.min(steps - i) as f32 / segments as f32;
        if i <= segments {
            -d
        } else {
            d
        }
    };
    let core = Vec3::splat(0.5 - radius);
    for (u, v) in [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
        (Vec3::Z, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z),
        (Vec3::X, Vec3::Z),
    ] {
        mesh.grid(steps, steps, |i, j| {
            let (x, y) = (coord(i), coord(j));
            let p = u * x + v * y + u.cross(v) * 0.5;
            let q = p.clamp(-core, core);
            let n = (p - q).normalize();
            (q + n * radius, n, [0.5 + x, 0.5 - y])
        });
    }
    Ok(mesh.finish("primitive:rounded_box", radius, segments))
}

/// Closed Y-axis tube, height 1 and outer radius 0.5. The walls unwrap at +X.
/// The annular end faces have planar UVs and separate, flat normals.
pub fn tube(inner_radius: f32, segments: u32) -> Result<ModelData, ProceduralError> {
    if segments < 3 || !(inner_radius > f32::EPSILON && 0.5 - inner_radius > f32::EPSILON) {
        return Err(ProceduralError::Invalid("tube inner radius or segments"));
    }
    if segments > MAX_PRIMITIVE_SEGMENTS {
        return Err(ProceduralError::Budget("tube segments"));
    }
    let mut mesh = Mesh::default();
    for sign in [1.0, -1.0] {
        let radial = |i: u32| {
            let u = i as f32 / segments as f32;
            let (s, c) = if i == segments {
                (0.0, 1.0)
            } else {
                (-TAU * u).sin_cos()
            };
            (u, Vec3::new(c, 0.0, s))
        };
        mesh.grid(segments, 1, |i, j| {
            let (u, d) = radial(i);
            let r = if sign > 0.0 { 0.5 } else { inner_radius };
            let y = (j as f32 - 0.5) * sign;
            (d * r + Vec3::Y * y, d * sign, [u, 1.0 - j as f32])
        });
        mesh.grid(segments, 1, |i, j| {
            let (_, d) = radial(i);
            let r = if (j == 0) == (sign > 0.0) {
                0.5
            } else {
                inner_radius
            };
            let n = Vec3::Y * sign;
            let p = d * r + n * 0.5;
            (p, n, [0.5 + p.x, 0.5 + sign * p.z])
        });
    }
    Ok(mesh.finish("primitive:tube", inner_radius, segments))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(model: &ModelData) {
        assert_eq!(model.meshes.len(), 1);
        let m = &model.meshes[0];
        let uv = &m.visual.as_ref().unwrap().uv;
        assert_eq!(uv.len(), m.positions.len());
        assert_eq!(m.normals.len(), m.positions.len());
        assert!(uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        for &n in &m.normals {
            assert!((Vec3::from_array(n).length() - 1.0).abs() < 1e-5);
        }
        for tri in m.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            let [p, q, r] = [a, b, c].map(|i| Vec3::from_array(m.positions[i]));
            let face = (q - p).cross(r - p);
            for i in [a, b, c] {
                assert!(face.dot(Vec3::from_array(m.normals[i])) > 0.0);
            }
            let [x, y, z] = [a, b, c].map(|i| glam::Vec2::from_array(uv[i]));
            assert!((y - x).perp_dot(z - x).abs() > 0.0);
        }
    }

    #[test]
    fn rounded_box_winding_uv_and_extent() {
        let model = rounded_box(0.1, 3).unwrap();
        check(&model);
        let m = &model.meshes[0];
        assert_eq!(m.indices.len(), 6 * 7 * 7 * 6);
        for axis in 0..3 {
            for edge in [-0.5, 0.5] {
                assert!(m.positions.iter().any(|p| p[axis] == edge));
            }
        }
        for (&p, &n) in m.positions.iter().zip(&m.normals) {
            let p = Vec3::from_array(p);
            let core = Vec3::splat(0.4);
            assert!((p - p.clamp(-core, core) - Vec3::from_array(n) * 0.1).length() < 1e-6);
        }
    }

    #[test]
    fn tube_winding_uv_and_open_center() {
        let model = tube(0.35, 24).unwrap();
        check(&model);
        let m = &model.meshes[0];
        assert_eq!(m.indices.len(), 4 * 24 * 6);
        for (&[x, y, z], &[nx, ny, nz]) in m.positions.iter().zip(&m.normals) {
            assert_eq!(y.abs(), 0.5);
            let r = x.hypot(z);
            assert!((r - 0.35).abs() < 1e-6 || (r - 0.5).abs() < 1e-6);
            if ny == 0.0 {
                assert_eq!(x * nx + z * nz > 0.0, r > 0.4);
            } else {
                assert_eq!(ny, y * 2.0);
            }
        }
    }

    #[test]
    fn invalid_inputs_and_mesh_cache_identity() {
        for r in [f32::NAN, 0.0, 0.5, 1.0] {
            assert!(rounded_box(r, 1).is_err() && tube(r, 3).is_err());
        }
        assert!(rounded_box(0.1, 0).is_err() && tube(0.1, 2).is_err());
        assert!(rounded_box(0.1, u32::MAX).is_err() && tube(0.1, u32::MAX).is_err());
        let id = tube(0.2, 8).unwrap().source_sha256;
        assert_eq!(id, tube(0.2, 8).unwrap().source_sha256);
        assert_ne!(id, tube(0.3, 8).unwrap().source_sha256);
        assert_ne!(id, tube(0.2, 9).unwrap().source_sha256);
        assert_ne!(id, rounded_box(0.2, 8).unwrap().source_sha256);
    }
}
