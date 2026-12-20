//! Human v1. Author in a 1.80 m T pose, then warp the suit, landmarks and
//! attachment vertices with the same map. Topology and skin rows stay aligned.
pub mod action;
pub mod anatomy;
pub mod base;
mod body;
pub mod cloth;
pub mod complexion;
pub mod detail;
pub mod dynamics;
pub mod expression;
pub mod groom;
mod hands;
mod head;
pub mod identity;
pub mod look;
mod motion;
pub mod portrait;
mod robe;
mod wardrobe;
use super::{
    binding::{BindingHints, Region, SkinBinding},
    geometry::Geometry,
    rig::Rig,
    templates::BodyPlan,
};
use crate::assets::{glb::VertexInfluence, ModelData};
use glam::{vec3, Vec3};
pub use head::{Face, Hair};
pub use motion::FootIk;
pub(super) use motion::{apply_pose, skeleton, validate_ik};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, f32::consts::TAU};
pub use wardrobe::{Pants, Shoes, Top, Wardrobe};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outfit {
    #[default]
    Field,
    Transit,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Body {
    pub height: f32,
    pub shoulders: f32,
    pub arm_length: f32,
    pub waist: f32,
    pub depth: f32,
    pub leg_fraction: f32,
}
impl Default for Body {
    fn default() -> Self {
        Self {
            height: 1.80,
            shoulders: 1.,
            arm_length: 1.,
            waist: 1.,
            depth: 1.,
            leg_fraction: 0.52,
        }
    }
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub body: Body,
    pub face: Face,
    pub outfit: Outfit,
    #[serde(skip_serializing_if = "Wardrobe::is_default")]
    pub wardrobe: Wardrobe,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin_detail: Option<detail::SkinDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expressions: Option<expression::Expressions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lod: Option<super::lod::Lod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anatomy: Option<anatomy::Anatomy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portrait: Option<portrait::Portrait>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub performance: Option<expression::Performance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complexion: Option<complexion::Complexion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groom: Option<groom::Groom>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloth: Option<cloth::Cloth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_mesh: Option<base::BaseMesh>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<identity::Identity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<look::Look>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shapes: Option<base::shapes::Shapes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features: Option<identity::Features>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub garment: Option<base::garment::Garment>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub native_face: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<action::Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamics: Option<dynamics::Dynamics>,
}

impl Body {
    fn validate(self) -> Result<(), String> {
        for (name, value, min, max) in [
            ("height", self.height, 1.52, 2.08),
            ("shoulders", self.shoulders, 0.86, 1.16),
            ("arm_length", self.arm_length, 0.87, 1.14),
            ("waist", self.waist, 0.84, 1.2),
            ("depth", self.depth, 0.85, 1.18),
            ("leg_fraction", self.leg_fraction, 0.47, 0.56),
        ] {
            if !(min..=max).contains(&value) {
                return Err(format!("body.{name} must be in {min}..={max}"));
            }
        }
        Ok(())
    }
    fn map(self, p: Vec3) -> Vec3 {
        let s = self.height / 1.8;
        let head = smooth(1.48, 1.56, p.y) * (1. - smooth(0.082, 0.15, p.x.abs()));
        let waist = smooth(0.78, 1.05, p.y) * (1. - smooth(1.07, 1.34, p.y));
        let shoulder = smooth(1.07, 1.4, p.y);
        let x_scale =
            1. + (1. - head) * (shoulder * (self.shoulders - 1.) + waist * (self.waist - 1.));
        let trunk = p.x.clamp(-0.19, 0.19);
        let hip = self.leg_fraction * 1.8;
        let leg = p.y.min(0.936);
        let y = leg * (hip / 0.936) + (p.y - leg) * (1.8 - hip) / (1.8 - 0.936);
        let y = y + (p.y - y) * smooth(1.32, 1.545, p.y);
        // Avoid stretching the face as shoulder width and torso depth change.
        vec3(
            trunk * x_scale + (p.x - trunk) * self.arm_length,
            y,
            p.z * (1. + (1. - head) * (self.depth - 1. + 0.47 * waist * (self.waist - 1.))),
        ) * s
    }
    fn normal(self, p: Vec3, n: Vec3) -> Vec3 {
        // Cofactors of the Jacobian also account for the soft transitions
        // around the waist, neck and shoulders.
        let tangent = |a: Vec3| self.map(p + 0.0004 * a) - self.map(p - 0.0004 * a);
        let (x, y, z) = (tangent(Vec3::X), tangent(Vec3::Y), tangent(Vec3::Z));
        (y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z).normalize_or_zero()
    }
}
fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) struct Secondary {
    pub cloth: Option<cloth::Panel>,
    pub hair: Option<dynamics::Hair>,
}
pub(super) struct Built {
    pub garment_fit: Option<base::garment::Fit>,
    pub secondary: Secondary,
    pub model: ModelData,
    pub hints: BindingHints,
    pub skin: Skin,
}
pub(super) struct Skin {
    bones: Vec<String>,
    rows: Vec<VertexInfluence>,
    targets: Vec<crate::assets::glb::MorphTarget>,
}
impl Skin {
    pub fn bind(&self, rig: &Rig) -> Result<SkinBinding, String> {
        if self.bones.len() != rig.bone_count()
            || self
                .bones
                .iter()
                .enumerate()
                .any(|(i, b)| rig.bone_name(i) != Some(b.as_str()))
        {
            return Err(
                "human auto skin requires the matching human template and joint order".into(),
            );
        }
        let mut binding = SkinBinding::from_weights(rig.sample("", 0.)?, self.rows.clone())?;
        self.attach(&mut binding);
        Ok(binding)
    }
    pub(super) fn attach(&self, binding: &mut SkinBinding) {
        std::sync::Arc::make_mut(&mut binding.geometry)
            .targets
            .clone_from(&self.targets);
    }
}

struct Mesh {
    lookup: BTreeMap<String, u16>,
    skin: Skin,
    regions: Vec<Region>,
    p: Vec<Vec3>,
    n: Vec<Vec3>,
    uv: Vec<[f32; 2]>,
    rgb: Vec<[f32; 4]>,
    idx: Vec<u32>,
    chart_start: usize,
    hair: Option<std::ops::Range<usize>>,
    // Rows of the leading HM08 region, including every duplicate UV corner.
    // Never recover this mapping by rounding deformed coordinates.
    hm08: Vec<usize>,
    zone: usize,
    slot: usize,
}
impl Mesh {
    fn new(joints: &[(String, String, [f32; 3])]) -> Self {
        let bones: Vec<_> = joints.iter().map(|j| j.0.clone()).collect();
        Self {
            lookup: bones
                .iter()
                .enumerate()
                .map(|(i, b)| (b.clone(), i as u16))
                .collect(),
            skin: Skin {
                bones,
                rows: vec![],
                targets: vec![],
            },
            regions: vec![],
            p: vec![],
            n: vec![],
            uv: vec![],
            rgb: vec![],
            idx: vec![],
            chart_start: 0,
            hair: None,
            hm08: vec![],
            zone: 0,
            slot: 0,
        }
    }
    fn vertex(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], color: [f32; 3]) -> u32 {
        let id = self.p.len();
        self.p.push(p);
        self.n.push(n);
        self.uv.push(uv);
        self.rgb.push([color[0], color[1], color[2], 1.]);
        self.skin.rows.push(VertexInfluence {
            joints: [0; 4],
            weights: [0.; 4],
        });
        id as u32
    }
    fn weights(&mut self, i: u32, links: &[(&str, f32)]) {
        let mut values = [(0u16, 0f32); 4];
        for &(joint, w) in links {
            if w <= 0. {
                continue;
            }
            let j = self.lookup[joint];
            if let Some(slot) = values.iter_mut().find(|p| p.0 == j && p.1 > 0.) {
                slot.1 += w;
                continue;
            }
            let mut next = (j, w);
            for v in &mut values {
                if v.1 < next.1 {
                    std::mem::swap(v, &mut next);
                }
            }
        }
        let total = values.iter().map(|v| v.1).sum::<f32>();
        if total > 0. {
            self.skin.rows[i as usize] = VertexInfluence {
                joints: values.map(|v| v.0),
                weights: values.map(|v| v.1 / total),
            };
        }
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend([a, b, c]);
    }
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32, flip: bool) {
        if flip {
            self.tri(a, c, b);
            self.tri(a, d, c);
        } else {
            self.tri(a, b, c);
            self.tri(a, c, d);
        }
    }
    // A 2x2 sheet with separate space for the torso/limbs, head, hands and
    // garments. UVs on the large islands are independent of hair and outfit.
    fn zone(&mut self, zone: usize) {
        self.chart();
        self.zone = zone;
        self.slot = 0;
    }
    fn chart(&mut self) {
        if self.uv.len() == self.chart_start {
            return;
        }
        let slot = self.slot;
        let (x, y, w, h) = match (self.zone, slot) {
            (0, 0) => (0., 0., 0.5, 0.20),
            (0, 1..=4) => (
                ((slot - 1) % 2) as f32 * 0.25,
                0.20 + ((slot - 1) / 2) as f32 * 0.15,
                0.25,
                0.15,
            ),
            (1, 0) => (0.5, 0., 0.5, 0.30),
            (7, _) => (0.5, 0.88, 0.5, 0.087),
            // Shared UVs for the strands, globe and iris. Reserve a separate
            // strip for the oral cavity so wetness never leaks onto the skin.
            (4, _) => (0.5, 0.46, 0.5, 0.04),
            (5, 0) => (0.5, 0.42, 0.1, 0.04),
            (5, 1) => (0.6, 0.42, 0.1, 0.04),
            _ => {
                let (x, y, w, h, cols, rows, skip) = match self.zone {
                    1 => (0.5, 0.30, 0.5, 0.20, 24, 12, 1),
                    2 => (0., 0.50, 0.5, 0.50, 16, 16, 0),
                    3 => (0.5, 0.50, 0.5, 0.50, 16, 16, 0),
                    6 => (0.70, 0.42, 0.30, 0.04, 32, 4, 0),
                    _ => unreachable!("unexpected torso chart"),
                };
                let k = slot - skip;
                assert!(k < cols * rows, "too many human UV charts");
                let (u, v) = (w / cols as f32, h / rows as f32);
                (x + (k % cols) as f32 * u, y + (k / cols) as f32 * v, u, v)
            }
        };
        let pad = 2. / 2048.;
        for uv in &mut self.uv[self.chart_start..] {
            *uv = [
                x + pad + uv[0] * (w - 2. * pad),
                y + pad + uv[1] * (h - 2. * pad),
            ];
        }
        self.slot += 1;
        self.chart_start = self.uv.len();
    }
    fn region(&mut self, name: &str, bones: &[&str]) {
        self.chart();
        let first = self.regions.last().map_or(0, |r| r.first + r.count);
        let count = self.p.len() - first;
        if count == 0 {
            return;
        }
        for row in &mut self.skin.rows[first..] {
            if row.weights[0] == 0. {
                row.joints[0] = self.lookup[bones[0]];
                row.weights[0] = 1.;
            }
        }
        self.regions.push(Region {
            name: name.into(),
            first,
            count,
            bones: bones.iter().map(|s| s.to_string()).collect(),
        });
    }
    // Discard construction vertices inside the two sleeve openings and
    // duplicate pole samples that have no faces. Keep each region contiguous.
    fn compact(&mut self) {
        let mut used = vec![0u32; self.p.len() + 1];
        for &i in &self.idx {
            used[i as usize + 1] = 1;
        }
        for i in 1..used.len() {
            used[i] += used[i - 1];
        }
        for i in &mut self.idx {
            *i = used[*i as usize];
        }
        if let Some(r) = &mut self.hair {
            *r = used[r.start] as usize..used[r.end] as usize;
        }
        for region in &mut self.regions {
            let next = used[region.first + region.count] as usize;
            region.first = used[region.first] as usize;
            region.count = next - region.first;
        }
        fn pack<T>(v: &mut Vec<T>, used: &[u32]) {
            let mut at = 0;
            v.retain(|_| {
                at += 1;
                used[at] > used[at - 1]
            });
        }
        pack(&mut self.p, &used);
        pack(&mut self.n, &used);
        pack(&mut self.rgb, &used);
        pack(&mut self.uv, &used);
        pack(&mut self.skin.rows, &used);
        pack(&mut self.hm08, &used);
        self.chart_start = self.uv.len();
    }
    fn oval(&mut self, center: Vec3, radii: Vec3, color: [f32; 3], segments: u32, rings: u32) {
        self.chart();
        let start = self.p.len() as u32;
        for i in 0..=rings {
            let t = i as f32 / rings as f32;
            let (y, r) = ((t - 0.5) * TAU * 0.5).sin_cos();
            for j in 0..=segments {
                let u = j as f32 / segments as f32;
                let (s, c) = (TAU * (j % segments) as f32 / segments as f32).sin_cos();
                let v = if i == 0 {
                    -Vec3::Y
                } else if i == rings {
                    Vec3::Y
                } else {
                    vec3(s * r, y, c * r)
                };
                self.vertex(center + v * radii, (v / radii).normalize(), [u, t], color);
                let a = start + i * (segments + 1) + j;
                let b = a + segments + 1;
                if i < rings && j < segments {
                    if i > 0 {
                        self.tri(a, a + 1, b + 1);
                    }
                    if i + 1 < rings {
                        self.tri(a, b + 1, b);
                    }
                }
            }
        }
        self.chart();
    }
}

pub(super) fn build(profile: Profile) -> Result<Built, String> {
    let input = profile.resolve_identity()?;
    if let Some(a) = profile.action {
        a.validate()?;
        if profile.portrait.is_none() && !profile.native_face {
            return Err("action requires portrait or native_face".into());
        }
    }
    if let Some(c) = profile.cloth {
        c.validate()?;
    }
    if let Some(d) = profile.dynamics {
        d.validate()?;
        if profile.groom.is_none() || matches!(profile.face.hair, Hair::Shaved) {
            return Err("dynamics requires a groom with hair".into());
        }
    }
    let profile = base::apply_ratios(input)?;
    profile.body.validate()?;
    if let Some(a) = profile.anatomy {
        a.validate()?;
    }
    if let Some(p) = profile.portrait {
        p.validate()?;
    }
    if let Some(g) = profile.groom {
        g.validate()?;
    }
    if let Some(c) = profile.complexion {
        c.validate()?;
    }
    if let Some(p) = profile.performance {
        p.validate()?;
        if profile.portrait.is_none() && !profile.native_face {
            return Err("performance requires portrait or native_face".into());
        }
    }
    profile.wardrobe.validate()?;
    if let Some(s) = profile.skin_detail {
        s.validate()?;
    }
    if let Some(s) = profile.expressions {
        s.validate()?;
    }
    if let Some(s) = profile.lod {
        s.validate()?;
    }
    let mut joints = motion::joints(profile.face);
    if let Some(spec) = profile.base_mesh {
        base::fit_joints(&mut joints, spec);
        base::native_eyes(&mut joints, profile);
    }
    let mut f = Mesh::new(&joints);
    if let Some(spec) = profile.base_mesh {
        base::append(&mut f, profile, spec)?;
    } else {
        body::build(&mut f, profile);
    }
    if profile.base_mesh.is_none() || base::uses_portrait(profile) {
        f.zone(1);
        head::build_profile(&mut f, profile, Default::default())?;
        base::fit_portrait(&mut f, profile);
    }
    if profile.base_mesh.is_none() {
        f.zone(2);
        hands::build(&mut f, profile.face.skin)?;
    }
    f.chart();
    f.compact();
    if profile.anatomy.is_some() {
        anatomy::shape(&mut f, profile)?;
    }
    let garment_fit = base::garment::append(&mut f, profile)?;
    if garment_fit.is_some() {
        f.chart();
    }
    if profile.look.is_some_and(|x| x.robe) {
        robe::dress(&mut f, profile);
    }
    let secondary = Secondary {
        hair: dynamics::prepare(&f, profile)?,
        cloth: cloth::append(&mut f, profile)?,
    };
    if profile.native_face {
        f.skin.targets = base::native::targets(&f, profile)?;
    } else if profile.expressions.is_some() || profile.portrait.is_some() {
        f.skin.targets = expression::targets(&f, profile)?;
    }
    if profile.anatomy.is_some() {
        let correction = anatomy::targets(&f, profile)?;
        f.skin.targets.extend(correction);
    }
    if f.skin.targets.len() != expression::channels(profile).len() {
        return Err("human morph channel mismatch".into());
    }
    let body = profile.body;
    let landmarks = joints
        .into_iter()
        .map(|(name, _, p)| (name, body.map(p.into()).to_array()))
        .collect();
    let hints = BindingHints {
        plan: BodyPlan::Human,
        regions: f.regions,
        landmarks,
    };
    if f.skin.rows.iter().any(|r| {
        r.weights.iter().any(|v| !v.is_finite())
            || (r.weights.iter().sum::<f32>() - 1.).abs() > 1e-5
    }) || f.p.iter().any(|p| !p.is_finite())
        || f.n
            .iter()
            .any(|n| !n.is_finite() || n.length_squared() < 1e-8)
        || f.uv.iter().flatten().any(|&v| !(0.0..=1.).contains(&v))
    {
        return Err("invalid generated human UV or skin weight".into());
    }
    let mut model = Geometry::Box {}.build()?;
    let mesh = &mut model.meshes[0];
    mesh.name = "human".to_owned();
    mesh.material.name = mesh.name.clone();
    mesh.material.roughness = 0.71;
    mesh.positions = f.p.iter().map(|&p| body.map(p).to_array()).collect();
    mesh.normals =
        f.p.iter()
            .zip(f.n)
            .map(|(&p, n)| body.normal(p, n).to_array())
            .collect();
    mesh.indices = f.idx;
    let visual = mesh.visual.as_mut().ok_or("missing visual")?;
    visual.uv = f.uv;
    visual.vertex_colors = Some(f.rgb);
    let mut sha = Sha256::new();
    sha.update(b"age3d.human.v1");
    sha.update(serde_json::to_vec(&input).map_err(|e| e.to_string())?);
    if input.base_mesh.is_some() {
        sha.update(base::SHA256);
    }
    if input.shapes.is_some() {
        sha.update(base::shapes::SHA256);
    }
    model.source_sha256 = format!("{:x}", sha.finalize());
    Ok(Built {
        garment_fit,
        secondary,
        model,
        hints,
        skin: f.skin,
    })
}
