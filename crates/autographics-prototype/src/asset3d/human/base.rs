//! HM08 cage + original UV corners and rest weights. This is data, not a
//! runtime dependency on MakeHuman. See HM08.md for origin and reproduction.
mod beauty;
mod cage;
pub mod garment;
pub(super) mod native;
pub mod shapes;
pub(super) mod suit;
use super::{complexion, groom, motion, smooth, Mesh, Profile};
use crate::assets::glb::VertexInfluence;
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fmt::Write, path::Path, sync::OnceLock};
pub const SHA256: &str = "5aa5556e0ee951fff6599c06d7565f623c030ab31d022dd072622b51f9262972";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Hm08,
}
fn one() -> f32 {
    1.
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseMesh {
    pub kind: Kind,
    #[serde(default = "one")]
    pub blend: f32,
    #[serde(default = "one")]
    pub stature: f32,
    #[serde(default = "one")]
    pub shoulders: f32,
    #[serde(default = "one")]
    pub pelvis: f32,
    #[serde(default)]
    pub mass: f32,
    #[serde(default)]
    pub tone: f32,
    #[serde(default = "one")]
    pub face_width: f32,
    #[serde(default = "one")]
    pub jaw: f32,
    #[serde(default = "one")]
    pub nose: f32,
    #[serde(default)]
    pub subdivide: bool,
}
impl Default for BaseMesh {
    fn default() -> Self {
        Self {
            kind: Kind::Hm08,
            blend: 1.,
            stature: 1.,
            shoulders: 1.,
            pelvis: 1.,
            mass: 0.,
            tone: 0.,
            face_width: 1.,
            jaw: 1.,
            nose: 1.,
            subdivide: false,
        }
    }
}
impl BaseMesh {
    pub fn validate(self) -> Result<(), String> {
        for (name, x, a, b) in [
            ("blend", self.blend, 0., 1.),
            ("stature", self.stature, 0.88, 1.12),
            ("shoulders", self.shoulders, 0.82, 1.18),
            ("pelvis", self.pelvis, 0.82, 1.18),
            ("mass", self.mass, -1., 1.),
            ("tone", self.tone, -1., 1.),
            ("face_width", self.face_width, 0.88, 1.12),
            ("jaw", self.jaw, 0.82, 1.18),
            ("nose", self.nose, 0.75, 1.25),
        ] {
            if !(a..=b).contains(&x) {
                return Err(format!("base_mesh.{name} outside {a}..={b}"));
            }
        }
        Ok(())
    }
    fn ratio(self, x: f32) -> f32 {
        1. + self.blend * (x - 1.)
    }
    // Joint centers and skin must go through the identical pelvic transform.
    fn hips(self, p: Vec3) -> Vec3 {
        let m = smooth(0.34, 0.88, p.y) * (1. - smooth(0.95, 1.19, p.y));
        vec3(p.x * (1. + (self.ratio(self.pelvis) - 1.) * m), p.y, p.z)
    }
    fn form(self, mut p: Vec3, face: super::Face) -> Vec3 {
        let h = p.y;
        let t = self.tone * self.blend;
        let mass = self.mass * self.blend;
        let s = p.x.signum();
        let x = p.x.abs();
        let bell = |v: f32, a: f32, w: f32| (-((v - a) / w).powi(2)).exp();
        let arm = smooth(0.164, 0.253, x) * smooth(1.2, 1.372, h) * (1. - smooth(0.63, 0.738, x));
        let leg = (1. - smooth(0.756, 0.936, h)) * smooth(0.1, 0.193, h);
        // A fading sleeve is not a return to the torso. Keep wrists, hands
        // and their joint centres invariant under muscle and mass edits.
        let core =
            smooth(0.73, 0.975, h) * (1. - smooth(1.405, 1.53, h)) * (1. - smooth(0.164, 0.253, x));
        let abs = bell(h, 1.075, 0.202);
        let chest = bell(h, 1.314, 0.129);
        let muscle = bell(x, 0.33, 0.095) + 0.61 * bell(x, 0.565, 0.066);
        let calf = bell(h, 0.335, 0.106);
        let thigh = bell(h, 0.703, 0.142);
        let torso = core * (mass * (0.102 + 0.13 * abs) + t * (0.14 * chest - 0.056 * abs));
        let limb = leg * (0.14 * mass + t * (0.16 * thigh + 0.18 * calf));
        let sleeve = arm * (0.19 * mass + 0.24 * t * muscle);
        p.x += p.x * torso + (p.x - s * 0.093) * limb * smooth(0., 0.067, x);
        p.y += (h - 1.456) * sleeve;
        p.z += (p.z - 0.03) * torso + (p.z - 0.016) * limb + p.z * sleeve;
        p.z += core * (0.019 * mass * abs + 0.013 * t * chest) * smooth(0.03, 0.12, p.z);
        p = self.hips(p);
        // Shoes flatten to a common contact plane, including after subdivision.
        p.y = (p.y - 0.00651 * (1. - smooth(0.025, 0.091, h))).max(0.);
        let head = smooth(1.526, 1.58, h) * (1. - smooth(0.123, 0.18, x));
        let sockets = bell(h, 1.672, 0.024) * bell(x, 0.031, 0.018);
        let jaw = bell(h, 1.574, 0.04);
        // Compensate the change from the source's forward-leaning neck
        // to the upright AGE rest pose without moving the dental arches.
        p.z -= 0.038
            * (1. - smooth(1.542, 1.594, h))
            * smooth(1.515, 1.548, h)
            * smooth(0.01, 0.065, p.z);
        p.x += s * (face.eye_spacing * 0.5 - 0.0315) * sockets * smooth(0.01, 0.045, p.z);
        let occiput = smooth(1.595, 1.718, h) * (1. - smooth(0.105, 0.15, x));
        p.z += 0.014 * occiput * (1. - smooth(-0.085, -0.02, p.z));
        p.y -= 0.006 * smooth(1.723, 1.792, h);
        p.x *= 1. + head * ((face.width - 1.) * (1. - sockets) + jaw * (face.jaw - 1.) * 0.68);
        p.z += head
            * bell(h, 1.64, 0.023)
            * bell(x, 0., 0.016)
            * (face.nose - 1.)
            * 0.036
            * smooth(0.04, 0.08, p.z);
        let front = head * smooth(0.04, 0.075, p.z);
        let lips = bell(h, 1.599, 0.018) * bell(x, 0.021, 0.014);
        p.y += front
            * (0.006 * lips * face.smile
                + 0.003 * face.brow * bell(h, 1.695, 0.012) * bell(x, 0.033, 0.023));
        p.x += s * front * 0.002 * lips * face.smile * smooth(0., 0.01, x);
        let lid = front
            * (1. - smooth(0.008, 0.019, (h - 1.672).abs()))
            * (1. - smooth(0.012, 0.022, (x - 0.031).abs()))
            * face.blink;
        p.y += (1.671 - h) * lid * 0.982;
        p.z += lid * 0.002;
        p
    }
}
pub(super) fn resolved(p: Profile) -> Result<Profile, String> {
    apply_ratios(p.resolve_identity()?)
}
pub(super) fn apply_ratios(mut p: Profile) -> Result<Profile, String> {
    if let Some(s) = p.base_mesh {
        s.validate()?;
        p.body.validate()?;
        p.face.validate()?;
        p.body.height *= s.ratio(s.stature);
        p.body.shoulders *= 1. + (s.ratio(s.shoulders) - 1.) * 0.77;
        p.face.width *= 1. + (s.ratio(s.face_width) - 1.) * 0.82;
        p.face.jaw *= s.ratio(s.jaw);
        p.face.nose *= s.ratio(s.nose);
        p.body.validate()?;
        p.face.validate()?;
    }
    Ok(p)
}
pub(super) fn uses_portrait(p: Profile) -> bool {
    !p.native_face && (p.portrait.is_some() || p.expressions.is_some())
}
pub(super) fn fit_joints(j: &mut [(String, String, [f32; 3])], s: BaseMesh) {
    let cage = cage::source(false);
    for (i, (name, _, p)) in j.iter_mut().enumerate() {
        if i >= 30 {
            let mut q = cage.digits[(i - 30) % 20];
            if name.ends_with("_tip") {
                q = q.lerp(cage.digits[(i - 31) % 20], 0.12);
            }
            *p = [if name.starts_with("left_") { q.x } else { -q.x }, q.y, q.z];
        } else {
            *p = s.hips(Vec3::from_array(*p)).to_array();
        }
    }
}
pub(super) fn native_eyes(j: &mut [(String, String, [f32; 3])], p: Profile) {
    if p.base_mesh.is_some() && !uses_portrait(p) {
        for (name, _, xyz) in j {
            if name.ends_with("_eye") {
                xyz[2] = 0.0505;
            }
            if let Some(style) = p.look {
                *xyz = style.skeleton(Vec3::from_array(*xyz)).to_array();
            }
        }
    }
}
// Invert the analytic skin atlas in detail::bake_layers. Sample in rest
// space so a change of expression or face width doesn't slide the pigment.
fn facial_uv(v: Vec3) -> [f32; 2] {
    // Fade into the neutral edge of the atlas as the temple turns away
    // from the camera. Otherwise the projecting cheek ends in a hard seam.
    let x = v.x.abs() / 0.075;
    let edge = (1. - smooth(0.012, 0.045, v.z)) * smooth(0.035, 0.058, v.x.abs());
    let a = v.x.signum() * (x + (1. - x) * edge).min(0.99999).asin();
    let mut theta = a * 1.55;
    for _ in 0..5 {
        theta -= (theta - 0.62 * theta.sin() - a) / (1. - 0.62 * theta.cos());
    }
    let (mut low, mut high) = (0., 1.);
    for _ in 0..17 {
        let t = 0.5 * (low + high);
        if super::Face::chart_y(t) < 1000. * v.y {
            low = t;
        } else {
            high = t;
        }
    }
    let pad = 2. / 2048.;
    [
        0.75 + theta / std::f32::consts::TAU * (0.5 - 2. * pad),
        pad + low * (0.3 - 2. * pad),
    ]
}
fn fitted(p: Profile, s: BaseMesh) -> (Vec<Vec3>, Vec<Vec3>) {
    let m = cage::source(s.subdivide);
    let shaped = p.shapes.map(|set| set.deform(s.subdivide));
    let input = shaped.as_deref().unwrap_or(&m.p);
    let mut points: Vec<_> = input
        .iter()
        .map(|&v| {
            let pos = s.form(v, p.face);
            let pos = p.features.map_or(pos, |traits| traits.apply(v, pos));
            p.look
                .map_or(pos, |style| beauty::sculpt(v, style.body(pos), p))
        })
        .collect();
    if p.look.is_some() {
        beauty::seal(&mut points, p, s);
    }
    let normals = m.normals(&points);
    (points, normals)
}

// The runtime view uses a fitted technical suit. Split only the render rows
// at UV/material seams, never the control vertices or the skin weights.
fn shade(v: Vec3, p: Profile) -> [f32; 3] {
    let x = v.x.abs();
    let y = v.y;
    let w = p.wardrobe;
    let top = Vec3::from(w.top_color.unwrap_or([0.035, 0.17, 0.20]));
    let yoke = Vec3::from(w.yoke_color.unwrap_or([0.024, 0.042, 0.061]));
    let trim = Vec3::from(w.accent_color.unwrap_or([0.92, 0.46, 0.09]));
    let pants = Vec3::from(w.pants_color.unwrap_or([0.034, 0.059, 0.073]));
    let skin = Vec3::from(p.face.skin);
    let band = |x: f32, center: f32, r: f32| 1. - smooth(r * 0.3, r, (x - center).abs());
    if y > 1.515 && x < 0.122 {
        let mut rgb = skin;
        let lip = band(y, 1.599 + 0.002 * (x / 0.022).powi(2), 0.008)
            * (1. - smooth(0.014, 0.026, x))
            * smooth(0.053, 0.075, v.z);
        let socket = band(y, 1.674, 0.021) * band(x, 0.031, 0.023) * smooth(0.035, 0.065, v.z);
        let cheek = band(y, 1.638, 0.028) * band(x, 0.045, 0.032) * smooth(0.03, 0.065, v.z);
        rgb = rgb.lerp(skin * vec3(0.84, 0.44, 0.53), lip);
        rgb *= 1. - 0.29 * socket;
        rgb *= Vec3::ONE - vec3(0., 0.085, 0.075) * cheek;
        return rgb.to_array();
    }
    let ink = vec3(0.011, 0.018, 0.025);
    if y > 1.25 && x > 0.21 {
        let mut col = yoke.lerp(top, smooth(0.288, 0.349, x));
        col = col.lerp(yoke, smooth(0.585, 0.694, x));
        col = col.lerp(
            trim,
            band(x, 0.326, 0.023).max(band(x, 0.679, 0.012)) * 0.92,
        );
        col = col.lerp(ink, smooth(0.689, 0.705, x));
        return col.lerp(skin, smooth(0.724, 0.743, x)).to_array();
    }
    let mut col = pants.lerp(top, smooth(0.928, 0.99, y));
    let bib = 1.322 + 0.43 * x;
    col = col.lerp(yoke, smooth(bib - 0.024, bib + 0.026, y));
    col = col.lerp(yoke, smooth(0.114, 0.17, x) * (1. - smooth(1.29, 1.432, y)));
    col = col.lerp(
        trim,
        band(y, bib, 0.019) * smooth(0.01, 0.035, x) * (1. - smooth(0.138, 0.17, x)),
    );
    col = col.lerp(
        ink,
        band(x, 0., 0.012) * smooth(0.95, 1.05, y) * smooth(0.04, 0.092, v.z),
    );
    col = col.lerp(ink, band(y, 0.951, 0.042));
    col = col.lerp(
        pants * 0.43,
        band(y, 0.521, 0.077) * smooth(0.033, 0.078, v.z),
    );
    col = col.lerp(skin, smooth(1.488, 1.516, y));
    col.to_array()
}
pub(super) fn append(f: &mut Mesh, p: Profile, s: BaseMesh) -> Result<(), String> {
    let cage = cage::source(s.subdivide);
    let (mut points, mut normals) = fitted(p, s);
    let split = uses_portrait(p);
    // Collapse the top of the neck into the interior of the portrait head,
    // never into the lip opening. Only the portrait path trims the upper cap.
    if split {
        for v in &mut points {
            let k = smooth(1.514, 1.561, v.y) * (1. - smooth(0.104, 0.182, v.x.abs()));
            v.z = v.z * (1. - 0.46 * k) - 0.019 * k;
            v.x *= 1. - 0.23 * k;
        }
        normals = cage.normals(&points);
    }
    let textured = p.surface().is_some();
    let mut remap = BTreeMap::new();

    for (quad, uvs) in cage.faces.iter().zip(&cage.uv) {
        let center = quad.iter().map(|&k| cage.p[k]).sum::<Vec3>() * 0.25;
        if split && center.y > 1.577 && center.x.abs() < 0.125 {
            continue;
        }
        if center.y < 0.088 {
            continue;
        }
        // Omit only the covered body triangles, leaving the editable cage
        // and the attachment rows of the boots, neck and hands unchanged.
        if p.look.is_some_and(|s| s.robe)
            && center.y > 0.201
            && center.y < 1.44
            && center.x.abs() < 0.59
        {
            continue;
        }
        let native_face = !split && center.y > 1.54 && center.x.abs() < 0.089 && center.z > 0.012;
        let face = std::array::from_fn::<_, 4, _>(|i| {
            let k = quad[i];
            let [u, v] = uvs[i];
            let uv = if native_face {
                facial_uv(cage.p[k])
            } else {
                [0.002 + 0.496 * u, 0.002 + 0.996 * (1. - v)]
            };
            let key = (k, uv.map(f32::to_bits));
            *remap.entry(key).or_insert_with(|| {
                let mut pos = points[k];
                // Garment ease tapers at cuffs so the fitted material follows
                // the same vertices and never creates an open colour seam.
                let ease = (1. - smooth(1.457, 1.52, pos.y))
                    * (1. - smooth(0.645, 0.738, pos.x.abs()))
                    * smooth(0.018, 0.11, pos.y);
                pos += normals[k] * (0.006 * ease);
                if let Some(style) = p.look {
                    pos = style.trouser(pos, normals[k]);
                }
                let color = if textured && !native_face {
                    [1.; 3]
                } else if p.look.is_some() && native_face {
                    beauty::tint(cage.p[k], points[k], p, shade(cage.p[k], p))
                } else {
                    shade(cage.p[k], p)
                };
                let i = f.vertex(pos, normals[k], uv, color);
                debug_assert_eq!(i as usize, f.hm08.len());
                f.hm08.push(k);
                let mut r = cage.rows[k];
                // Keep joint pivots independent of the source file's twist bones.
                cage::support(&mut r, pos);
                f.skin.rows[i as usize] = r;

                i
            })
        });
        let [a, b, c, d] = face;
        if (cage.p[quad[0]] - cage.p[quad[2]]).length_squared()
            < (cage.p[quad[1]] - cage.p[quad[3]]).length_squared()
        {
            f.tri(a, b, c);
            f.tri(a, c, d);
        } else {
            f.tri(b, c, d);
            f.tri(b, d, a);
        }
    }
    f.chart_start = f.p.len();
    f.region(
        "hm08_body",
        &[
            "pelvis",
            "spine",
            "chest",
            "neck",
            "head",
            "left_upper_arm",
            "right_upper_arm",
            "left_forearm",
            "right_forearm",
            "left_thigh",
            "right_thigh",
            "left_shin",
            "right_shin",
            "left_foot",
            "right_foot",
        ],
    );
    super::body::base_accessories(f, p);
    if !split {
        f.zone(1);
        f.slot = 1;
        let start = f.p.len();
        if let (Some(style), Some(g)) = (p.look, p.groom) {
            groom::styled(f, p.face, g, style.hair)?;
        } else if let Some(g) = p.groom {
            groom::build(f, p.face, g, Default::default())?;
        } else if !matches!(p.face.hair, super::Hair::Shaved) {
            p.face.haircut(f);
        }
        // Attach the groom to the source skull instead of using portrait
        // depth. Brows and lashes follow the local orbital surface.
        let locks = f.hair.clone().unwrap_or(start..start);
        for i in start..f.p.len() {
            if p.look.is_some() && i < locks.end {
                continue;
            }
            let v = f.p[i];
            if i >= locks.end && p.groom.is_some() && v.z > 0.047 && v.y < 1.705 {
                let x = v.x.abs();
                let bx = 0.082 - 5.8 * x * x;
                if v.y > 1.684 {
                    f.p[i].y += 0.003 * p.face.brow;
                    f.p[i].z = bx + 0.001 + (v.z - 0.08) * 0.06;
                } else {
                    let eye = p.face.eye_spacing * 0.5;
                    f.p[i].x = v.x.signum() * (eye + (x - eye) * 0.84);
                    f.p[i].z = 0.068 - 0.23 * (x - eye) + 0.17 * (v.z - 0.082);
                }
            } else if v.z < 0. {
                f.p[i].z -= 0.011 * smooth(0., 0.072, -v.z);
            }
            if p.native_face && i < locks.end {
                // HM08 is fuller above the ears and over the occipital bone.
                // Carry the cap and the ribbon roots together. Blend towards
                // the old hairline on the forehead and at the nape.
                let skull = smooth(1.67, 1.712, v.y) * (1. - smooth(-0.013, 0.062, v.z));
                let normal = vec3(v.x, v.y - 1.69, v.z + 0.017).normalize_or_zero();
                f.p[i] += normal * (0.0046 * skull);
                if i < locks.start {
                    let front = smooth(0.035, 0.075, v.z) * (1. - smooth(1.728, 1.759, v.y));
                    f.p[i].z -= 0.006 * front;
                    f.p[i].y += 0.004 * front;
                }
            }
            if p.native_face && locks.contains(&i) {
                // Comb free locks behind the pinna as they approach its top.
                let ear = smooth(0.055, 0.072, v.x.abs())
                    * (1. - smooth(1.655, 1.696, v.y))
                    * (1. - smooth(0.018, 0.045, (v.z + 0.012).abs()));
                f.p[i].z -= ear * 0.022;
                f.p[i].x *= 1. - 0.13 * ear;
            }
        }
        f.region("face_skin", &["head"]);
        for (name, side) in [("left_eye", 1.), ("right_eye", -1.)] {
            let start = f.p.len();
            complexion::eye(f, p.face, side);
            let center = p.face.eye(side) * 0.001;
            for v in &mut f.p[start..] {
                let rel = *v - center;
                *v = center + rel * 0.805 - Vec3::Z * 0.0145;
            }
            f.region(name, &[name]);
        }
        if p.native_face {
            if p.look.is_some() {
                beauty::finish(f, p);
            }
            native::mouth(f, p)?;
        }
    }
    Ok(())
}
// A smooth envelope sampled from the HM08 skull. Fit the high-resolution
// portrait hull while leaving its eyelid, nostril and mouth loops anchored.
// Changes are constrained to the cheek, temple and jaw silhouette.
fn section(y: f32) -> [f32; 2] {
    static TABLE: OnceLock<[[f32; 2]; 26]> = OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let src = cage::source(true);
        std::array::from_fn(|i| {
            let y = 1.55 + 0.01 * i as f32;
            let mut rx = 0f32;
            let mut rz = 0f32;
            for v in src
                .p
                .iter()
                .filter(|v| (v.y - y).abs() < 0.012 && v.x.abs() < 0.1)
            {
                if v.z > -0.024 {
                    rx = rx.max(v.x.abs());
                }
                if (0.022..0.051).contains(&v.x.abs()) {
                    rz = rz.max(v.z);
                }
            }
            [rx, rz]
        })
    });
    let k = ((y - 1.55) * 100.).clamp(0., 24.99);
    let i = k as usize;
    std::array::from_fn(|j| t[i][j] + (t[i + 1][j] - t[i][j]) * k.fract())
}
pub(super) fn fit_portrait(f: &mut Mesh, p: Profile) {
    let Some(s) = p.base_mesh else {
        return;
    };
    if s.blend == 0. {
        return;
    }
    let Some(region) = f.regions.iter().find(|r| r.name == "face_skin") else {
        return;
    };
    let warp = |v: Vec3| {
        let x = v.x.abs();
        let [rx, rz] = section(v.y);
        let k = s.blend
            * smooth(1.55, 1.571, v.y)
            * (1. - smooth(1.634, 1.662, v.y))
            * smooth(-0.018, 0.027, v.z);
        let side = smooth(0.026, 0.056, x);
        let dx = (rx * p.face.width - x).clamp(-0.009, 0.009);
        let dz = (rz - v.z).clamp(-0.009, 0.009);
        v + vec3(
            v.x.signum() * dx * side * 0.39,
            0.,
            dz * smooth(0.023, 0.041, x) * (1. - smooth(0.045, 0.069, x)) * 0.31,
        ) * k
    };
    for i in region.first..region.first + region.count {
        if f.uv[i][1] > 0.30 {
            continue;
        }
        let v = f.p[i];
        let n = f.n[i];
        if !(1.55..1.662).contains(&v.y) {
            continue;
        }
        let delta = |a: Vec3| warp(v + 0.0002 * a) - warp(v - 0.0002 * a);
        let (x, y, z) = (delta(Vec3::X), delta(Vec3::Y), delta(Vec3::Z));
        f.n[i] = (y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z)
            .try_normalize()
            .unwrap_or(n);
        f.p[i] = warp(v);
    }
}

/// Export an editable fitted quad control surface with one UV index per
/// corner. Rendering attachments, simulation and oral layers belong to GLB.
pub fn export(path: &Path, name: &str) -> Result<(Vec<u8>, Value), String> {
    let r = crate::asset3d::recipe::Recipe::decode(&crate::asset3d::recipe::load(path)?)?;
    let input = r
        .meshes
        .get(name)
        .and_then(|g| g.human_profile())
        .ok_or("base-mesh requires a human mesh")?;
    let p = resolved(input)?;
    let spec = p.base_mesh.ok_or("missing base_mesh")?;
    let m = cage::source(spec.subdivide);
    let (mut positions, _) = fitted(p, spec);
    if let Some(a) = p.anatomy {
        a.validate()?;
        for v in &mut positions {
            *v = a.rest(*v);
        }
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut obj =
        String::from("# AGE HM08 fitted control cage, derived from MakeHuman CC0 data\no hm08\n");
    for v in &mut positions {
        let [r, g, b] = shade(*v, p);
        *v = p.body.map(*v);
        lo = lo.min(*v);
        hi = hi.max(*v);
        writeln!(
            obj,
            "v {:.7} {:.7} {:.7} {r:.5} {g:.5} {b:.5}",
            v.x, v.y, v.z
        )
        .unwrap();
    }
    let mut edges = BTreeMap::<(usize, usize), (usize, i32)>::new();
    let mut degenerate = 0;
    let mut tex = BTreeMap::<[u32; 2], usize>::new();
    let mut quads = String::new();
    for (q, t) in m.faces.iter().zip(&m.uv) {
        let [a, b, c, d] = q.map(|i| positions[i]);
        if (c - a).cross(d - b).length_squared() < 1e-22 {
            degenerate += 1;
        }
        quads.push('f');
        for i in 0..4 {
            let (u, v) = (q[i], q[(i + 1) % 4]);
            let edge = edges.entry((u.min(v), u.max(v))).or_default();
            edge.0 += 1;
            edge.1 += if u < v { 1 } else { -1 };
            let ix = tex.len() + 1;
            let id = tex.entry(t[i].map(f32::to_bits)).or_insert_with(|| {
                writeln!(obj, "vt {:.8} {:.8}", t[i][0], t[i][1]).unwrap();
                ix
            });
            write!(quads, " {}/{}", u + 1, id).unwrap();
        }
        quads.push('\n');
    }
    obj.push_str("s 1\n");
    obj.push_str(&quads);
    let mut joints = motion::joints(p.face);
    fit_joints(&mut joints, spec);
    native_eyes(&mut joints, p);
    let landmarks: BTreeMap<_, _> = joints
        .into_iter()
        .map(|(n, _, v)| (n, p.body.map(v.into()).to_array()))
        .collect();
    let report = json!({"format":"age.base.v1","source":"MakeHuman HM08","license":"CC0-1.0","data_sha256":SHA256,
        "vertices":positions.len(),"quads":m.faces.len(),"edges":edges.len(),"uv_coordinates":tex.len(),
        "scope":"complete quad control surface, excludes runtime accessory trims and attachments",
        "runtime_body_uv":{"scale":[0.496,-0.996],"offset":[0.002,0.998],"exceptions":["front face","boots","collar","groom","cloth"]},
        "runtime_render_surface_closed":false,
        "boundary_edges":edges.values().filter(|x|x.0==1).count(),
        "non_manifold_edges":edges.values().filter(|x|x.0>2).count(),
        "orientation_conflicts":edges.values().filter(|x|x.0==2&&x.1!=0).count(),
        "degenerate_quads":degenerate,"subdivided":spec.subdivide,"landmarks":landmarks,"bounds":[lo.to_array(),hi.to_array()],
        "look":p.look, "runtime_head":if uses_portrait(p){"fitted_portrait"}else{"hm08"},
        "native_face":p.native_face,"shapes":p.shapes,"shapes_sha256":p.shapes.map(|_|shapes::SHA256),"features":p.features,
        "identity_seed": input.identity.map(|id|id.seed), "garment":p.garment});
    Ok((obj.into_bytes(), report))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extremes_keep_hands_and_leg_midline() {
        let neutral = BaseMesh::default();
        let face = super::super::Face::default();
        for subdivide in [false, true] {
            let cage = cage::source(subdivide);
            for (mass, tone) in [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)] {
                let shape = BaseMesh {
                    mass,
                    tone,
                    ..neutral
                };
                for &v in &cage.p {
                    let q = shape.form(v, face);
                    if v.x.abs() >= 0.738 {
                        assert_eq!(q, neutral.form(v, face));
                    }
                    if v.y < 0.95 {
                        assert!(q.x * v.x >= 0., "leg crossed midline at {v:?}");
                    }
                }
            }
        }
    }
}
