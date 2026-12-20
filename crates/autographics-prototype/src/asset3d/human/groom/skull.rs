//! Polar distance field in the HM08 rest space. Project the existing body
//! triangles once, then sample the fitted skull at arbitrary comb directions.
use super::super::{vec3, Mesh, Vec3, PI, TAU};

const N: usize = 72;
const M: usize = 27;
const MIN: f32 = -1.0;
const STEP: f32 = (PI * 0.5 - MIN) / M as f32;
const CENTER: Vec3 = vec3(0., 1694., -11.);
pub(super) struct Skull {
    scale: Vec3,
    radii: Vec<[f32; N]>,
}
pub(super) fn polar(a: f32, lat: f32) -> Vec3 {
    let (s, c) = lat.sin_cos();
    vec3(a.sin() * c, s, a.cos() * c)
}
impl Skull {
    pub(super) fn fit(mesh: &Mesh) -> Result<Self, String> {
        let region = mesh
            .regions
            .iter()
            .find(|r| r.name == "hm08_body")
            .ok_or("styled groom needs the fitted HM08 head")?;
        let span = region.first..region.first + region.count;
        let body = &mesh.p[span.clone()];
        let width = body
            .iter()
            .filter(|v| (1.697..1.736).contains(&v.y))
            .map(|v| v.x.abs() * 1000.)
            .fold(0., f32::max)
            .clamp(58., 100.);
        let top = body.iter().map(|p| p.y * 1000.).fold(0., f32::max);
        let scale = vec3(width, (top - CENTER.y).clamp(86., 108.), 94.);
        let sample = |i: u32| (mesh.p[i as usize] * 1000. - CENTER) / scale;
        // Barycentric ray tests in scaled head space. Ignore oral cavities
        // and the lower face, and keep each ear outside the scalp.
        let mut patches = Vec::new();
        for tri in mesh.idx.chunks_exact(3) {
            if !span.contains(&(tri[0] as usize)) {
                continue;
            }
            let (a, b, c) = (sample(tri[0]), sample(tri[1]), sample(tri[2]));
            let mid = (a + b + c) / 3.;
            if mid.y < -1.12 || (mid.z > 0.15 && mid.y < -0.13) {
                continue;
            }
            let det = a.dot(b.cross(c));
            if det.abs() < 1e-7 {
                continue;
            }
            patches.push((
                mid.normalize_or_zero(),
                b.cross(c) / det,
                c.cross(a) / det,
                a.cross(b) / det,
            ));
        }
        let mut radii = vec![[1.; N]; M + 1];
        for (j, row) in radii.iter_mut().enumerate() {
            for (i, r) in row.iter_mut().enumerate() {
                let d = polar(i as f32 * TAU / N as f32, MIN + j as f32 * STEP);
                let mut best = 0f32;
                for &(mid, a, b, c) in &patches {
                    if mid.dot(d) < 0.9 {
                        continue;
                    }
                    let q = vec3(a.dot(d), b.dot(d), c.dot(d));
                    if q.min_element() >= -1e-5 {
                        best = best.max(1. / q.element_sum());
                    }
                }
                let ear = d.y < 0.02 && d.x.abs() > 0.8 && d.z.abs() < 0.26;
                if best > 0. {
                    *r = best.clamp(0.84, if ear { 0.97 } else { 1.24 });
                }
            }
        }
        Ok(Self { scale, radii })
    }
    pub(super) fn width(&self) -> f32 {
        self.scale.x
    }
    pub(super) fn point(&self, d: Vec3, h: f32) -> (Vec3, Vec3) {
        let d = d.normalize_or(Vec3::Y);
        let a = d.x.atan2(d.z).rem_euclid(TAU) * N as f32 / TAU;
        let lat = ((d.y.clamp(-1., 1.).asin() - MIN) / STEP).clamp(0., M as f32);
        let i = a as usize % N;
        let j = (lat as usize).min(M - 1);
        let lerp = |row: &[f32; N]| row[i] + (row[(i + 1) % N] - row[i]) * a.fract();
        let radius = lerp(&self.radii[j])
            + (lerp(&self.radii[j + 1]) - lerp(&self.radii[j])) * (lat - j as f32);
        let normal = (d / self.scale).normalize();
        (CENTER + d * self.scale * radius + normal * h, normal)
    }
}
