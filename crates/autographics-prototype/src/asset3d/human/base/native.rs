//! Native HM08 facial targets. Vertex groups are sampled on the original
//! quad cage, with shared position/normal deltas on every material/UV copy.
//! The mouth cavity and orbital rims are the original HM08 topology.
use super::super::head::{bell, shell, Sample};
use super::{cage, fitted, smooth, Mesh, Profile};
use crate::assets::glb::MorphTarget;
use glam::{vec3, Quat, Vec3};
use std::{ops::Range, sync::OnceLock};

mod oral;
mod rim;
pub(super) use rim::brows;
#[cfg(test)]
mod tests;

fn region(m: &Mesh, name: &str) -> Option<Range<usize>> {
    m.regions
        .iter()
        .find(|r| r.name == name)
        .map(|r| r.first..r.first + r.count)
}

struct FaceRows {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    // Pairs of render and control indices. A UV seam has multiple render rows.
    rows: Vec<(usize, usize)>,
}
impl FaceRows {
    fn collect(mesh: &Mesh, p: Profile) -> Result<Self, String> {
        let s = p.base_mesh.ok_or("native_face requires HM08")?;
        let (positions, normals) = fitted(p, s);
        let mut rows = vec![];
        for i in region(mesh, "hm08_body").ok_or("native_face requires HM08 body")? {
            let k = *mesh
                .hm08
                .get(i)
                .ok_or("missing native HM08 control index")?;
            let v = positions
                .get(k)
                .ok_or("invalid native HM08 control index")?;
            if (1.54..1.736).contains(&v.y) && v.z > 0.003 && v.x.abs() < 0.09 {
                rows.push((i, k));
            }
        }
        if rows.len() < 500 {
            return Err("cannot locate native HM08 face on fitted cage".into());
        }
        Ok(Self {
            positions,
            normals,
            rows,
        })
    }
}

pub(in crate::asset3d::human) fn mouth(mesh: &mut Mesh, p: Profile) -> Result<(), String> {
    let face = FaceRows::collect(mesh, p)?;
    let s = p.base_mesh.ok_or("native_face requires HM08")?;
    oral::shade(mesh, &face.rows, s.subdivide);
    rim::attach(mesh, p, &face.positions);
    oral::append(mesh, &face.positions);
    Ok(())
}

#[derive(Clone, Copy)]
struct Site {
    raw: Vec3, // undeformed cage coordinates, in mm
    jaw: f32,  // authored mandible influence
}
impl Site {
    fn delta(self, channel: usize, point: Vec3, p: Profile) -> Vec3 {
        let v = self.raw;
        let x = v.x.abs();
        let y = v.y;
        let side = v.x.signum();
        let j = self.jaw;
        let g = |cx: f32, cy: f32, sx: f32, sy: f32| bell(x - cx, sx) * bell(y - cy, sy);
        let front = smooth(22., 63., v.z);
        if matches!(channel, 0 | 6 | 9 | 10) {
            let amount = match channel {
                6 => 0.59,
                9 if side < 0. => 0.,
                10 if side > 0. => 0.,
                _ => 1.,
            };
            let mut d = rim::blink(v, point) * amount;
            if channel == 6 {
                d += vec3(0., 1.83, 1.51) * g(38., 1657., 20., 10.) * front;
            }
            return d;
        }
        if matches!(channel, 2 | 11 | 12..=15) {
            let inner = matches!(channel, 12 | 13);
            let offset = if inner { -10. } else { 11. };
            let center = 31.5 + offset;
            let raise = match channel {
                2 => 5.8 * (1. - p.face.brow),
                11 => -5.5 * (1. + p.face.brow),
                _ if (channel % 2 == 0) != (v.x > 0.) => 0.,
                _ => 7.7 * bell(x - center, 12.8),
            };
            let influence =
                g(31., 1694., 27., 16.) * front * smooth(1678., 1688., y) * smooth(3., 13., x);
            let dy = raise * influence;
            return vec3(
                side * dy * if inner { -0.14 } else { 0.077 },
                dy,
                -0.13 * dy,
            );
        }

        let q = (x / 24.5).min(1.);
        let lip = smooth(42., 72., v.z) * (1. - smooth(23., 38., x)) * bell(y - 1600.6, 13.2);
        let center = lip * (1. - smooth(10., 24., x));
        // Source rows along the commissures interpolate between jaw and
        // maxilla. Follow their actual weights, not a horizontal clip plane.
        let lower = (j / 0.87).min(1.);
        let corner = g(23., 1601., 14., 14.) * front;
        let cheek = g(39., 1632., 21., 19.) * front;
        let side_fade = smooth(0., 15., x);
        match channel {
            1 | 16 | 17 => {
                if channel == 16 && side < 0. || channel == 17 && side > 0. {
                    return Vec3::ZERO;
                }
                let t = if channel == 1 { 1. - p.face.smile } else { 1. };
                (vec3(side * 2.6, 7.85, -1.48) * corner + vec3(side * 0.56, 2.15, 1.73) * cheek)
                    * side_fade
                    * t
            }
            3 => {
                let pull = oral::jaw(point, lower);
                pull + vec3(0., 3.6, 0.42) * (1. - lower) * center
                    - vec3(side * 0.93, 0., 0.) * corner * side_fade
            }
            4 => {
                vec3(
                    -0.36 * v.x,
                    0.64 + 0.94 * (lower - 0.48) * q,
                    7.35 - 2.43 * q,
                ) * lip
            }
            5 => {
                vec3(-side * 1.2, -7.45, -0.46) * corner * side_fade
                    + vec3(0., -1.29, 0.32) * g(9., 1581., 17., 12.) * front
            }
            7 => {
                vec3(side * 0.75, 3.9, 1.42) * g(13., 1629., 8., 10.) * front
                    + vec3(0., 5.85, -0.48) * center * (1. - lower)
            }
            8 => vec3(side * 5.24, 0.74, 6.1) * g(41., 1622., 15., 22.) * front,
            18 => vec3(0.204 * v.x, 0., -1.21 * q) * lip,
            19 => vec3(-0.026 * v.x, -0.31 * (v.y - 1600.7), -1.55) * center,
            20 => vec3(-0.19 * v.x, 0., 4.54) * lip + vec3(0., 2.8 - 6.5 * lower, 1.55) * center,
            21 => vec3(0., -6.47, -1.27) * center * lower,
            23 => vec3(0., 1.8 - 1.29 * lower, 0.55 - 6.82 * lower) * center,
            _ => Vec3::ZERO,
        }
    }
}

struct Output<'a> {
    mesh: &'a Mesh,
    p: Profile,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}
impl Output<'_> {
    fn row(&mut self, i: usize, v: Vec3, n: Vec3) {
        let b = self.p.body;
        let m = self.mesh;
        if v == m.p[i] && n == m.n[i] {
            return;
        }
        self.positions[i] = (b.map(v) - b.map(m.p[i])).to_array();
        self.normals[i] = (b.normal(v, n) - b.normal(m.p[i], m.n[i])).to_array();
    }
}

pub(in crate::asset3d::human) fn targets(
    mesh: &Mesh,
    p: Profile,
) -> Result<Vec<MorphTarget>, String> {
    let face = FaceRows::collect(mesh, p)?;
    let spec = p.base_mesh.ok_or("native_face requires HM08")?;
    let model = cage::source(spec.subdivide);
    let jaw = mesh.lookup["jaw"];
    let sites: Vec<_> = model
        .p
        .iter()
        .enumerate()
        .filter(|(k, _)| {
            let v = face.positions[*k];
            (1.54..1.736).contains(&v.y) && v.x.abs() < 0.09 && v.z > 0.003
        })
        .map(|(k, &v)| {
            let r = model.rows[k];
            let w = r
                .joints
                .iter()
                .position(|&id| id == jaw)
                .map_or(0., |i| r.weights[i]);
            (
                k,
                Site {
                    raw: v * 1000.,
                    jaw: w,
                },
            )
        })
        .collect();
    let count = if p.action.is_some() {
        24
    } else if p.native_face || p.portrait.is_some() {
        12
    } else {
        3
    };
    let mut result = Vec::with_capacity(count);
    let mut shape = face.positions.clone();
    for channel in 0..count {
        let mut out = Output {
            mesh,
            p,
            positions: vec![[0.; 3]; mesh.p.len()],
            normals: vec![[0.; 3]; mesh.p.len()],
        };
        for &(k, site) in &sites {
            let point = face.positions[k];
            shape[k] = point + site.delta(channel, point * 1000., p) * 0.001;
        }
        let normals = model.normals(&shape);
        for &(i, k) in &face.rows {
            let delta = normals[k] - face.normals[k];
            let n = if delta == Vec3::ZERO {
                mesh.n[i]
            } else {
                (mesh.n[i] + delta).normalize_or(mesh.n[i])
            };
            out.row(i, shape[k], n);
        }
        rim::animate(&mut out, channel, &face.positions, &shape);
        oral::animate(&mut out, channel);
        if !out
            .positions
            .iter()
            .chain(&out.normals)
            .flatten()
            .all(|v| v.is_finite())
        {
            return Err(format!(
                "native HM08 produced a non-finite facial target {channel}"
            ));
        }
        result.push(MorphTarget {
            positions: Some(out.positions),
            normals: Some(out.normals),
        });
    }
    Ok(result)
}
