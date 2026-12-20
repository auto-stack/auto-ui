//! Cut a fitted outer layer on the deformed HM08 surface. The section
//! curves, zip and bindings are cut through individual triangles. Every
//! intersection retains barycentrics on its source face, including at UV
//! splits. The source mesh, existing weights and vertex order stay intact.
use super::super::{smooth, wardrobe, Mesh, Profile};
use crate::assets::glb::VertexInfluence;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod casual;
pub(in crate::asset3d::human) use casual::bake_textile;

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Vest,
    Jacket,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Garment {
    pub style: Style,
    /// Lining clearance, fabric thickness and hem height in rest metres.
    pub ease: f32,
    pub thickness: f32,
    pub hem: f32,
    pub color: [f32; 3],
    pub yoke: [f32; 3],
    pub trim: [f32; 3],
}
impl Default for Garment {
    fn default() -> Self {
        Self {
            style: Style::Vest,
            ease: 0.011,
            thickness: 0.004,
            hem: 0.982,
            color: [0.54, 0.16, 0.044],
            yoke: [0.025, 0.052, 0.078],
            trim: [0.97, 0.65, 0.22],
        }
    }
}
impl Garment {
    pub fn validate(self) -> Result<(), String> {
        for (name, v, lo, hi) in [
            ("ease", self.ease, 0.003, 0.024),
            ("thickness", self.thickness, 0.001, 0.008),
            ("hem", self.hem, 0.93, 1.075),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("garment.{name} must be in {lo}..={hi}"));
            }
        }
        if ![self.color, self.yoke, self.trim]
            .iter()
            .flatten()
            .all(|c| (0.0..=1.).contains(c))
        {
            return Err("garment colors must be linear RGB in 0..=1".into());
        }
        Ok(())
    }
}

/// Measurements in the final rest pose. Clearance is measured along the
/// normal of each corresponding body sample, not a global collision test.
#[derive(Clone, Copy, Debug, Serialize, Default)]
pub struct Fit {
    pub samples: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub boundary_edges: usize,
    pub seam_vertices: usize,
    pub min_gap_mm: f32,
    pub mean_gap_mm: f32,
    pub max_gap_mm: f32,
    pub mean_thickness_mm: f32,
}

#[derive(Clone, Copy)]
struct Source {
    ids: [usize; 3],
    weights: [f32; 3],
}
impl Source {
    fn mix(a: Self, b: Self, t: f32) -> Self {
        let mut out = Self {
            ids: [a.ids[0]; 3],
            weights: [0.; 3],
        };
        for (s, factor) in [(a, 1. - t), (b, t)] {
            for (id, w) in s.ids.into_iter().zip(s.weights) {
                if w == 0. {
                    continue;
                }
                // All split points remain on a single source triangle.
                let i = (0..3)
                    .find(|&i| out.ids[i] == id || out.weights[i] == 0.)
                    .unwrap();
                out.ids[i] = id;
                out.weights[i] += w * factor;
            }
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Point {
    pos: Vec3,
    normal: Vec3,
    uv: Vec2,
    source: Source,
    // Distance to the pattern boundary, centre zip, yoke and welt pockets.
    field: [f32; 5],
}
impl Point {
    fn on_mesh(m: &Mesh, i: usize, g: Garment) -> Self {
        let pos = m.p[i];
        let (x, y, z) = (pos.x.abs(), pos.y, pos.z);
        let collar = 1.487 + 0.061 * smooth(0.052, 0.152, x) - 0.008 * smooth(0.01, 0.08, z) - y;
        let hem = y - g.hem - 0.018 * smooth(0.072, 0.165, x) + 0.028 * smooth(0., 0.095, -z);
        let cuff = match g.style {
            Style::Vest => {
                0.188 + 0.025 * smooth(1.37, 1.495, y) + 0.21 * (1. - smooth(1.265, 1.395, y)) - x
            }
            Style::Jacket => 0.668 - x + 0.095 * z,
        };
        let border = collar.min(hem).min(cuff);
        // Keep thin features signed until after clipping. Sampling abs()
        // first loses both crossings whenever a source edge spans a strip.
        let zip = pos.x;
        let shoulder = y - 1.336 - 0.255 * x + 0.138 * smooth(0.13, 0.232, x);
        let yoke = shoulder.min(0.318 - x + 0.17 * z);
        let pocket = (y - g.hem - 0.085 - 0.79 * (x - 0.092).clamp(-0.063, 0.063)) * 0.785;
        let ends = (x - 0.092)
            .abs()
            .max((y - g.hem - 0.085).abs() - 0.042)
            .max(0.089 - z);
        Self {
            pos,
            normal: m.n[i],
            uv: m.uv[i].into(),
            source: Source {
                ids: [i; 3],
                weights: [1., 0., 0.],
            },
            field: [border, zip, yoke, pocket, ends],
        }
    }

    fn interpolate(self, b: Self, t: f32) -> Self {
        Self {
            pos: self.pos.lerp(b.pos, t),
            normal: self.normal.lerp(b.normal, t),
            uv: self.uv.lerp(b.uv, t),
            source: Source::mix(self.source, b.source, t),
            field: std::array::from_fn(|i| self.field[i] + (b.field[i] - self.field[i]) * t),
        }
    }
}

// Every incident face sees identical cuts in the same order. Splitting the
// field at two thresholds produces sharp piping independent of mesh density.
const CUTS: [(usize, f32); 14] = [
    (0, 0.),
    (0, 0.005),
    (0, 0.019),
    (1, -0.012),
    (1, -0.0025),
    (1, 0.0025),
    (1, 0.012),
    (2, -0.006),
    (2, 0.006),
    (3, -0.0085),
    (3, -0.0035),
    (3, 0.0035),
    (3, 0.0085),
    (4, 0.03),
];
const SNAP: f32 = 0.000001;

struct Pattern {
    p: Vec<Point>,
    cuts: BTreeMap<(usize, usize, usize), usize>,
    faces: Vec<Vec<usize>>,
}

impl Pattern {
    fn cut(&mut self, face: Vec<usize>, level: usize) {
        if face.len() < 3 {
            return;
        }
        if level == CUTS.len() {
            self.faces.push(face);
            return;
        }
        let (channel, bias) = CUTS[level];
        let mut pos = false;
        let mut neg = false;
        for &i in &face {
            let d = self.p[i].field[channel] - bias;
            pos |= d > SNAP;
            neg |= d < -SNAP;
        }
        if !neg {
            self.cut(face, level + 1);
            return;
        }
        if !pos {
            if level != 0 {
                self.cut(face, level + 1);
            }
            return;
        }
        let mut inside = Vec::with_capacity(face.len() + 1);
        let mut outside = Vec::with_capacity(face.len() + 1);
        for j in 0..face.len() {
            let a = face[j];
            let b = face[(j + 1) % face.len()];
            let da = self.p[a].field[channel] - bias;
            let db = self.p[b].field[channel] - bias;
            if da >= -SNAP {
                inside.push(a);
            }
            if da <= SNAP {
                outside.push(a);
            }
            if (da > SNAP && db < -SNAP) || (da < -SNAP && db > SNAP) {
                let key = (a.min(b), a.max(b), level);
                let k = *self.cuts.entry(key).or_insert_with(|| {
                    let (mut u, mut v) = (self.p[a], self.p[b]);
                    // Resolve a UV split in the same geometric direction.
                    if u.pos.to_array() > v.pos.to_array() {
                        std::mem::swap(&mut u, &mut v);
                    }
                    let t = (bias - u.field[channel]) / (v.field[channel] - u.field[channel]);
                    let mut p = u.interpolate(v, t);
                    p.field[channel] = bias;
                    self.p.push(p);
                    self.p.len() - 1
                });
                inside.push(k);
                outside.push(k);
            }
        }
        self.cut(inside, level + 1);
        if level != 0 {
            self.cut(outside, level + 1);
        }
    }
}

// A separate point cache unifies physical positions across UV and colour
// splits, while the render cache still keeps each distinct texture row.
type Key = [i32; 3];
fn key(p: Vec3) -> Key {
    (p * 1e6).round().as_ivec3().to_array()
}
#[derive(Clone, Copy)]
struct Pair {
    inner: Vec3,
    outer: Vec3,
    normal: Vec3,
    skin: VertexInfluence,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fabric {
    Lining,
    Shell,
    Yoke,
    Accent,
    Zip,
    Binding,
    Inset,
}

fn fabric([edge, zip, yoke, pocket, ends]: [f32; 5], front: bool) -> Fabric {
    if front && zip.abs() < 0.0025 {
        Fabric::Zip
    } else if front && zip.abs() < 0.012 {
        Fabric::Inset
    } else if edge < 0.005 {
        Fabric::Accent
    } else if edge < 0.019 {
        Fabric::Yoke
    } else if ends < 0.03 && pocket.abs() < 0.0035 {
        Fabric::Inset
    } else if ends < 0.03 && pocket.abs() < 0.0085 {
        Fabric::Binding
    } else if yoke.abs() < 0.006 {
        Fabric::Accent
    } else if yoke > 0. {
        Fabric::Yoke
    } else {
        Fabric::Shell
    }
}
fn color(g: Garment, f: Fabric) -> [f32; 3] {
    let y = Vec3::from(g.yoke);
    let a = Vec3::from(g.trim);
    let rgb = match f {
        Fabric::Lining => y * 0.48,
        Fabric::Shell => g.color.into(),
        Fabric::Yoke => y,
        Fabric::Accent => a,
        Fabric::Zip => a.lerp(Vec3::splat(0.46), 0.48),
        Fabric::Binding => y.lerp(a, 0.18),
        Fabric::Inset => y * 0.29,
    };
    rgb.to_array()
}

// Smooth support curve fitted to the measured front of the body. The
// jacket spans local hollows instead of tracing every convexity of the chest.
struct Drape([f32; 17], casual::Outline);
impl Drape {
    fn fit(points: &[Point]) -> Self {
        let mut z = [0f32; 17];
        for p in points {
            let v = p.pos;
            if v.x.abs() > 0.115 || !(0.85..1.54).contains(&v.y) || v.z < 0.04 {
                continue;
            }
            for (i, top) in z.iter_mut().enumerate() {
                let y = 0.88 + i as f32 * 0.04;
                let center = v.z + 1.22 * v.x * v.x;
                *top = top.max(center - 0.68 * (v.y - y).abs());
            }
        }
        Self(
            std::array::from_fn(|i| {
                0.25 * z[i.saturating_sub(1)] + 0.5 * z[i] + 0.25 * z[(i + 1).min(16)]
            }),
            casual::Outline::fit(points),
        )
    }
    fn at(&self, v: Vec3) -> (f32, Vec3) {
        let row = ((v.y - 0.88) / 0.04).clamp(1., 14.9999);
        let i = row as usize;
        let t = row - i as f32;
        let [a, b, c, d] = [self.0[i - 1], self.0[i], self.0[i + 1], self.0[i + 2]];
        let depth = b + (c - b) * t;
        let slope = ((c - a) * (1. - t) + (d - b) * t) / 0.08;
        let normal = Vec3::new(2.44 * v.x, -slope, 1.).normalize();
        (depth - 1.22 * v.x * v.x, normal)
    }
}

fn attach(
    m: &mut Mesh,
    p: Point,
    profile: Profile,
    g: Garment,
    stats: &mut Fit,
    drape: &Drape,
) -> Pair {
    let n = p.normal.normalize_or(Vec3::Z);
    let [d, x, _, pocket, ends] = p.field;
    let front = smooth(0.035, 0.084, p.pos.z);
    let placket = front * (1. - smooth(0.017, 0.070, x.abs()));
    let chest = front
        * smooth(1.05, 1.19, p.pos.y)
        * (1. - smooth(1.366, 1.466, p.pos.y))
        * (1. - smooth(0.092, 0.153, x.abs()));
    let (depth, contour) = drape.at(p.pos);
    let bridge = chest.max(placket);
    let fill = (depth + 0.003 - p.pos.z).clamp(0., 0.015) * bridge;
    let lift = fill
        + 0.002 * (1. - smooth(0., 0.019, d))
        + 0.0015 * front * (1. - smooth(0.003, 0.012, x.abs()))
        + 0.001 * (1. - smooth(0.026, 0.038, ends)) * (1. - smooth(0.003, 0.009, pocket.abs()));
    let mut axis = n.lerp(contour, bridge * 0.78);
    axis.x *= 1. - placket;
    // Retain measured clearance even where the outward axis changes
    // direction. Flatten lateral displacement at the placket so its two
    // edges retain constant spacing around the sternum and abdomen.
    let axis = axis.normalize_or(n);
    let cosine = axis.dot(n);
    let (axis, cosine) = if cosine > 0.62 {
        (axis, cosine)
    } else {
        (n, 1.)
    };
    let inner = p.pos + axis * ((g.ease + lift) / cosine);
    let outer = inner + axis * g.thickness;
    let visual = n.lerp(contour, 0.97 * bridge).normalize_or(n);
    let (inner, outer, visual) = if let Some(look) = profile.look {
        casual::fit(p, g, drape, look.frame)
    } else {
        (inner, outer, visual)
    };
    // The source face is already in final bind space when the GPU draws
    // it. Map the three endpoints individually for the gap measurement.
    let body = profile.body;
    let surface = p
        .source
        .ids
        .into_iter()
        .zip(p.source.weights)
        .map(|(i, w)| body.map(m.p[i]) * w)
        .sum::<Vec3>();
    let a = body.map(inner);
    let gap = 1000. * (a - surface).dot(body.normal(p.pos, n));
    stats.min_gap_mm = stats.min_gap_mm.min(gap);
    stats.max_gap_mm = stats.max_gap_mm.max(gap);
    stats.mean_gap_mm += gap;
    stats.mean_thickness_mm += 1000. * a.distance(body.map(outer));
    stats.samples += 1;
    // Use the same top-four joint merge as the other tailored garments.
    let skin = if p.source.weights[0] == 1. {
        m.skin.rows[p.source.ids[0]]
    } else {
        let i = m.skin.rows.len();
        m.skin.rows.push(VertexInfluence {
            joints: [0; 4],
            weights: [0.; 4],
        });
        wardrobe::transfer(m, i, p.source.ids, p.source.weights);
        m.skin.rows.pop().unwrap()
    };
    Pair {
        inner,
        outer,
        normal: visual,
        skin,
    }
}

pub(in crate::asset3d::human) fn append(
    m: &mut Mesh,
    profile: Profile,
) -> Result<Option<Fit>, String> {
    let Some(g) = profile.garment else {
        return Ok(None);
    };
    g.validate()?;
    let region = m
        .regions
        .iter()
        .find(|r| r.name == "hm08_body")
        .ok_or("garment requires an HM08 body")?;
    let span = region.first..region.first + region.count;
    let mut pattern = Pattern {
        p: span
            .clone()
            .map(|i| {
                let mut p = Point::on_mesh(m, i, g);
                if let Some(look) = profile.look {
                    casual::cut(&mut p, g, look.frame);
                }
                p
            })
            .collect(),
        cuts: BTreeMap::new(),
        faces: Vec::new(),
    };
    for tri in m.idx.chunks_exact(3) {
        if !tri.iter().all(|&i| span.contains(&(i as usize))) {
            continue;
        }
        let indices = [tri[0], tri[1], tri[2]].map(|i| i as usize - span.start);
        if indices.iter().all(|&i| pattern.p[i].field[0] <= 0.) {
            continue;
        }
        pattern.cut(indices.to_vec(), 0);
    }
    if pattern.faces.is_empty() {
        return Err("no triangles in HM08 garment pattern".into());
    }
    let first = m.p.len();
    let first_index = m.idx.len();
    let mut stats = Fit {
        min_gap_mm: f32::INFINITY,
        ..Default::default()
    };
    let mut physical = BTreeMap::<Key, Pair>::new();
    let drape = Drape::fit(&pattern.p[..span.len()]);
    let textured = profile.surface().is_some();
    let mut render = BTreeMap::<(usize, Fabric), u32>::new();
    let mut borders = BTreeMap::new();
    let mut seen = vec![false; pattern.p.len()];
    for face in &pattern.faces {
        let field = std::array::from_fn(|k| {
            face.iter().map(|&i| pattern.p[i].field[k]).sum::<f32>() / face.len() as f32
        });
        let front = pattern.p[face[0]].pos.z > 0.026;
        let outside = fabric(field, front);
        let mut rows = Vec::with_capacity(face.len());
        for (j, &i) in face.iter().enumerate() {
            let v = pattern.p[i];
            let a = key(v.pos);
            let b = key(pattern.p[face[(j + 1) % face.len()]].pos);
            if a != b {
                let edge = (a.min(b), a.max(b));
                if borders.remove(&edge).is_none() {
                    borders.insert(edge, (a, b));
                }
            }
            if !seen[i] {
                if physical.contains_key(&a) {
                    stats.seam_vertices += 1;
                }
                seen[i] = true;
            }
            let pair = *physical
                .entry(a)
                .or_insert_with(|| attach(m, v, profile, g, &mut stats, &drape));
            let ids = [outside, Fabric::Lining].map(|fabric| {
                *render.entry((i, fabric)).or_insert_with(|| {
                    let inner = fabric == Fabric::Lining;
                    let (p, n, u) = if inner {
                        (pair.inner, -pair.normal, 0.744)
                    } else {
                        (pair.outer, pair.normal, 0.503)
                    };
                    let (uv, rgb) = if profile.look.is_some() {
                        (casual::uv(fabric, v), casual::dye(g, fabric, v, textured))
                    } else {
                        (
                            [u + 0.476 * v.uv.x, 0.544 + 0.325 * v.uv.y],
                            color(g, fabric),
                        )
                    };
                    let vertex = m.vertex(p, n, uv, rgb);
                    m.skin.rows[vertex as usize] = pair.skin;
                    vertex
                })
            });
            rows.push(ids);
        }
        for i in 1..rows.len() - 1 {
            let [a, b, c] = [rows[0], rows[i], rows[i + 1]];
            let [u, v, w] = [a[0], b[0], c[0]].map(|k| m.p[k as usize]);
            if u == v || v == w || w == u {
                continue;
            }
            m.tri(a[0], b[0], c[0]);
            m.tri(a[1], c[1], b[1]);
        }
    }
    // Match borders in physical space, not UV space. The only remaining
    // edges are the actual neck, sleeves and hem. Bridge the two shells.
    stats.boundary_edges = borders.len();
    for (i, &(a, b)) in borders.values().enumerate() {
        let a = physical[&a];
        let b = physical[&b];
        let n = (b.outer - a.outer)
            .cross(a.normal + b.normal)
            .normalize_or(a.normal);
        let first = m.p.len() as u32;
        let u = i as f32 / stats.boundary_edges as f32;
        let v = (i + 1) as f32 / stats.boundary_edges as f32;
        for (p, w, t, s) in [
            (a.outer, a.skin, u, 0.),
            (a.inner, a.skin, u, 1.),
            (b.inner, b.skin, v, 1.),
            (b.outer, b.skin, v, 0.),
        ] {
            let j = m.vertex(p, n, [0.987 + 0.009 * s, 0.544 + 0.325 * t], g.yoke);
            m.skin.rows[j as usize] = w;
        }
        m.quad(first, first + 1, first + 2, first + 3, false);
    }
    m.chart_start = m.p.len();
    m.region(
        match g.style {
            Style::Vest => "garment_vest",
            Style::Jacket => "garment_jacket",
        },
        &[
            "pelvis",
            "spine",
            "chest",
            "neck",
            "left_clavicle",
            "right_clavicle",
            "left_upper_arm",
            "right_upper_arm",
            "left_forearm",
            "right_forearm",
            "left_elbow_support",
            "right_elbow_support",
            "left_forearm_twist",
            "right_forearm_twist",
        ],
    );
    stats.vertices = m.p.len() - first;
    stats.triangles = (m.idx.len() - first_index) / 3;
    stats.mean_gap_mm /= stats.samples as f32;
    stats.mean_thickness_mm /= stats.samples as f32;
    Ok(Some(stats))
}

#[cfg(test)]
mod tests {
    use super::super::super::{anatomy, base, motion};
    use super::*;
    use glam::vec3;

    #[test]
    fn bounds_and_required_geometry() {
        let mut mesh = Mesh::new(&motion::joints(Default::default()));
        assert!(append(&mut mesh, Profile::default()).unwrap().is_none());
        assert!(append(
            &mut mesh,
            Profile {
                garment: Some(Default::default()),
                ..Default::default()
            }
        )
        .is_err());
        for bad in [
            Garment {
                ease: 0.,
                ..Default::default()
            },
            Garment {
                thickness: 0.02,
                ..Default::default()
            },
            Garment {
                trim: [1., 0., f32::NAN],
                ..Default::default()
            },
            Garment {
                hem: 1.6,
                ..Default::default()
            },
        ] {
            assert!(bad.validate().is_err());
        }
        assert!(serde_json::from_str::<Garment>(r#"{"style":"coat"}"#).is_err());
    }

    #[test]
    fn cut_samples_interpolate_all_three_skin_rows() {
        let mut mesh = Mesh::new(&motion::joints(Default::default()));
        let spec = Garment::default();
        for (x, joint) in [(0.03, "chest"), (0.08, "neck"), (0.15, "spine")] {
            let id = mesh.vertex(vec3(x, 1.20, 0.1), Vec3::Z, [0.; 2], [1.; 3]);
            mesh.weights(id, &[(joint, 1.)]);
        }
        let [a, b, c] = [0, 1, 2].map(|i| Point::on_mesh(&mesh, i, spec));
        let v = a.interpolate(b, 0.5).interpolate(c, 0.25);
        let pair = attach(
            &mut mesh,
            v,
            Profile::default(),
            spec,
            &mut Fit::default(),
            &Drape::fit(&[a, b, c]),
        );
        for (name, w) in [("chest", 0.375), ("neck", 0.375), ("spine", 0.25)] {
            let id = mesh.lookup[name];
            let value = pair
                .skin
                .joints
                .iter()
                .zip(pair.skin.weights)
                .find(|(&j, _)| j == id)
                .unwrap()
                .1;
            assert!((value - w).abs() < 1e-6);
        }
        assert_eq!(mesh.p.len(), mesh.skin.rows.len());
        assert!((pair.outer.distance(pair.inner) - spec.thickness).abs() < 1e-6);
    }

    #[test]
    fn fitted_shell_preserves_source_and_closes_seams() {
        for (style, subdivide, mass, tone) in [
            (Style::Vest, false, -0.55, 0.3),
            (Style::Jacket, true, 0.68, 0.75),
        ] {
            let spec = Garment {
                style,
                ..Default::default()
            };
            let cage = base::BaseMesh {
                subdivide,
                mass,
                tone,
                ..Default::default()
            };
            let profile = base::resolved(Profile {
                base_mesh: Some(cage),
                garment: Some(spec),
                anatomy: Some(Default::default()),
                ..Default::default()
            })
            .unwrap();
            let mut joints = motion::joints(profile.face);
            base::fit_joints(&mut joints, cage);
            let mut m = Mesh::new(&joints);
            base::append(&mut m, profile, cage).unwrap();
            m.compact();
            anatomy::shape(&mut m, profile).unwrap();
            let (p, uv, idx, rows) = (
                m.p.clone(),
                m.uv.clone(),
                m.idx.clone(),
                m.skin.rows.clone(),
            );
            let fit = append(&mut m, profile).unwrap().unwrap();
            eprintln!("{style:?} {fit:?}");
            assert!(fit.samples > 500 && fit.boundary_edges > 20 && fit.seam_vertices > 0);
            assert!(fit.min_gap_mm >= 1000. * spec.ease - 0.1 && fit.mean_gap_mm > fit.min_gap_mm);
            assert!(fit.max_gap_mm < 31.);
            assert!((fit.mean_thickness_mm - 1000. * spec.thickness).abs() < 0.02);
            assert_eq!(m.p[..p.len()], p);
            assert_eq!(m.idx[..idx.len()], idx);
            assert_eq!(m.uv[..uv.len()], uv);
            assert_eq!(m.skin.rows[..rows.len()], rows);
            let r = m.regions.last().unwrap();
            assert!(r.name.starts_with("garment_"));
            assert_eq!((r.first, r.count), (p.len(), fit.vertices));
            let max_x = m.p[r.first..].iter().map(|p| p.x.abs()).fold(0., f32::max);
            if style == Style::Vest {
                assert!(max_x < 0.27);
            } else {
                assert!(max_x > 0.64);
            }
            let mut skin = BTreeMap::new();
            for i in r.first..m.p.len() {
                let row = m.skin.rows[i];
                assert!((row.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
                assert!(row.weights.iter().all(|v| v.is_finite() && *v >= 0.));
                assert!(m.n[i].is_finite() && (m.n[i].length() - 1.).abs() < 1e-4);
                assert!((0.5..=1.).contains(&m.uv[i][0]) && (0.535..=0.88).contains(&m.uv[i][1]));
                if let Some(prior) = skin.insert(m.p[i].to_array().map(f32::to_bits), row) {
                    assert_eq!(prior, row);
                }
            }
            let mut incidence = BTreeMap::<_, usize>::new();
            for f in m.idx[idx.len()..].chunks_exact(3) {
                let [a, b, c] =
                    [f[0], f[1], f[2]].map(|i| m.p[i as usize].to_array().map(f32::to_bits));
                for (a, b) in [(a, b), (b, c), (c, a)] {
                    assert_ne!(a, b);
                    *incidence.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
            assert!(
                incidence.values().all(|&count| count == 2),
                "open edge or unpaired binding"
            );
        }
    }
}
