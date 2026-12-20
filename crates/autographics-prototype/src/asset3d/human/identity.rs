//! Expand a repeatable character identity once, before building either a
//! runtime mesh or an editable cage. Appearance streams are independent of
//! clothing, tessellation, animation and scene traversal order.
use super::{base::shapes::Shapes, smooth, Profile};
use crate::asset3d::{geometry::Geometry, recipe, CompiledScene};
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

fn full() -> f32 {
    1.
}

/// Weights control variation around the authored values. Zero disables an
/// entire stream, including its effect on texture seeds.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub seed: u32,
    #[serde(default = "full")]
    pub body: f32,
    #[serde(default = "full")]
    pub face: f32,
    #[serde(default = "full")]
    pub pigment: f32,
}
impl Identity {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            body: 1.,
            face: 1.,
            pigment: 1.,
        }
    }
    fn validate(self) -> Result<(), String> {
        if [self.body, self.face, self.pigment]
            .iter()
            .any(|x| !(0.0..=1.).contains(x))
        {
            return Err("identity body, face and pigment must be in 0..1".into());
        }
        Ok(())
    }
    // Use independent numbered lanes. Adding a trait must not change old
    // values, and a different material resolution must not change the face.
    fn bits(self, lane: u32) -> u32 {
        let mut n = self.seed ^ lane.wrapping_mul(0x9e3779b9);
        n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
        n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
        n ^ (n >> 16)
    }
    fn signed(self, lane: u32) -> f32 {
        (self.bits(lane) >> 8) as f32 / 8388608. - 1.
    }
}

/// Independent local sculptures in canonical HM08 coordinates. A supplied
/// value wins over the seeded value. Missing entries resolve to zero when
/// there is no seed. Neither side of a UV seam is treated separately.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Features {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cheeks: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chin: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nose_width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brow_ridge: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jaw_angle: Option<f32>,
}
impl Features {
    pub fn validate(self) -> Result<(), String> {
        let entries = [
            self.cheeks,
            self.chin,
            self.nose_width,
            self.bridge,
            self.brow_ridge,
            self.jaw_angle,
        ];
        if entries
            .into_iter()
            .flatten()
            .any(|v| !(-1.0..=1.).contains(&v))
        {
            return Err("features require values in -1..1".into());
        }
        Ok(())
    }
    fn seeded(mut self, id: Identity) -> Self {
        for (field, lane) in [
            (&mut self.cheeks, 31),
            (&mut self.chin, 32),
            (&mut self.nose_width, 33),
            (&mut self.bridge, 34),
            (&mut self.brow_ridge, 35),
            (&mut self.jaw_angle, 36),
        ] {
            field.get_or_insert(id.signed(lane) * id.face);
        }
        self
    }
    pub(super) fn apply(self, rest: Vec3, pos: Vec3) -> Vec3 {
        if rest.y < 1.537 || rest.y > 1.746 || rest.z < -0.05 || rest.x.abs() > 0.115 {
            return pos;
        }
        let [sx, y, z] = (rest * 1000.).to_array();
        let x = sx.abs();
        let bell =
            |c: f32, h: f32, w: f32, r: f32| (-((x - c) / w).powi(2) - ((y - h) / r).powi(2)).exp();
        let front = smooth(39., 77., z);
        let outer = smooth(0., 13., x);
        let taper = smooth(1537., 1553., y)
            * (1. - smooth(1711., 1746., y))
            * (1. - smooth(80., 115., x))
            * smooth(-50., -15., z);
        let cheeks =
            self.cheeks.unwrap_or_default() * bell(47., 1640., 22., 19.) * smooth(6., 54., z);
        let chin = self.chin.unwrap_or_default() * bell(0., 1560., 28., 20.) * front;
        let nose = self.nose_width.unwrap_or_default() * bell(12., 1629., 10., 12.) * front;
        let bridge = self.bridge.unwrap_or_default() * bell(0., 1657., 10., 22.) * front;
        let brow = self.brow_ridge.unwrap_or_default() * bell(32., 1695., 23., 13.) * front;
        let angle = self.jaw_angle.unwrap_or_default() * bell(53., 1590., 17., 26.);
        let dx = 4.8 * cheeks + 6.2 * angle + 2.6 * nose;
        let dy = 1.6 * cheeks - 3.8 * chin - 2.9 * angle;
        let dz = 4.9 * cheeks + 6.8 * chin + 4.5 * bridge + 2.6 * brow;
        pos + vec3(sx.signum() * dx * outer, dy, dz) * (0.001 * taper)
    }
}

impl Profile {
    /// Resolve optional seed to editable authored values. The return value
    /// contains no identity, so repeating this call cannot scale the body
    /// twice. Base-mesh ratios are applied later, exactly once.
    pub fn resolve_identity(mut self) -> Result<Self, String> {
        if let Some(look) = self.look {
            look.validate()?;
            if self.base_mesh.is_none() || !self.native_face || self.groom.is_none() {
                return Err("look requires HM08, native_face and groom".into());
            }
            if look.robe && self.garment.is_some() {
                return Err("robe and garment are alternate outer layers".into());
            }
        }
        if self.base_mesh.is_none()
            && (self.identity.is_some()
                || self.shapes.is_some()
                || self.features.is_some()
                || self.garment.is_some()
                || self.native_face)
        {
            return Err(
                "identity, shapes, features, garment and native_face require base_mesh hm08".into(),
            );
        }
        if self.native_face && self.portrait.is_some() {
            return Err("select native_face or portrait, not both".into());
        }
        if (self.identity.is_some() || self.features.is_some()) && super::base::uses_portrait(self)
        {
            return Err("HM08 identity and features need the original head; use native_face for animation and omit portrait".into());
        }
        if let Some(s) = self.shapes {
            s.validate()?;
        }
        if let Some(f) = self.features {
            f.validate()?;
        }
        if let Some(g) = self.garment {
            g.validate()?;
        }
        let Some(id) = self.identity.take() else {
            return Ok(self);
        };
        id.validate()?;
        // Only vary within the legal interval shared by the original and
        // the base-mesh-scaled values. Invalid input must still be rejected.
        let original = super::base::apply_ratios(self)?;
        let vary = |x: f32, mapped: f32, delta: f32, lo: f32, hi: f32| {
            let lower = lo * (x / mapped).max(1.);
            let upper = hi * (x / mapped).min(1.);
            if delta > 0. {
                x + delta.min((upper - x).max(0.) * 0.99)
            } else {
                x + delta.max((lower - x).min(0.) * 0.99)
            }
        };
        if id.body > 0. {
            let noise = |lane| id.signed(lane) * id.body;
            let b = &mut self.body;
            b.height = vary(b.height, original.body.height, 0.145 * noise(1), 1.52, 2.08);
            b.shoulders = vary(
                b.shoulders,
                original.body.shoulders,
                0.101 * noise(2),
                0.86,
                1.16,
            );
            b.waist = vary(b.waist, b.waist, 0.083 * noise(3), 0.84, 1.2);
            b.depth = vary(b.depth, b.depth, 0.058 * noise(4), 0.85, 1.18);
            b.arm_length = vary(b.arm_length, b.arm_length, 0.057 * noise(5), 0.87, 1.14);
            b.leg_fraction = vary(b.leg_fraction, b.leg_fraction, 0.023 * noise(6), 0.47, 0.56);
            if self.shapes.is_none() {
                let mut w = [0.; 5];
                let first = (id.bits(7) % 5) as usize;
                let second = (first + 1 + (id.bits(8) % 4) as usize) % 5;
                w[first] = id.body * (0.62 + 0.19 * id.signed(9));
                w[second] = id.body * 0.16;
                self.shapes = Some(Shapes {
                    athletic: w[0],
                    stocky: w[1],
                    slender: w[2],
                    curvy: w[3],
                    broad: w[4],
                });
            }
        }
        let f = &mut self.face;
        if id.face > 0. {
            let noise = |lane| id.signed(lane) * id.face;
            f.width = vary(f.width, original.face.width, 0.075 * noise(21), 0.9, 1.12);
            f.jaw = vary(f.jaw, original.face.jaw, 0.165 * noise(22), 0.75, 1.25);
            f.nose = vary(f.nose, original.face.nose, 0.22 * noise(23), 0.65, 1.35);
            f.eye_spacing = vary(
                f.eye_spacing,
                f.eye_spacing,
                0.004 * noise(24),
                0.056,
                0.071,
            );
            self.features = Some(self.features.unwrap_or_default().seeded(id));
        }
        if id.pigment > 0. {
            let tone = id.signed(41);
            let warmth = id.signed(42);
            let tint = |rgb: [f32; 3], change: Vec3| {
                (Vec3::from(rgb) * (Vec3::ONE + change * id.pigment))
                    .clamp(Vec3::ZERO, Vec3::ONE)
                    .to_array()
            };
            let light = tone * if tone < 0. { 0.61 } else { 0.23 };
            f.skin = tint(f.skin, Vec3::splat(light) + vec3(0.04, 0., -0.082) * warmth);
            f.hair_color = tint(
                f.hair_color,
                Vec3::splat(0.76 * id.signed(43)) + vec3(0.11, 0., -0.11) * id.signed(44),
            );
            let iris = vec3(id.signed(45), id.signed(46), id.signed(47));
            f.iris = tint(f.iris, iris * 0.75);
            if let Some(ref mut skin) = self.skin_detail {
                skin.seed ^= id.bits(48);
            }
        }
        Ok(self)
    }
}

/// Return a standalone source with exactly one identity made explicit. Keep
/// all modules and authoring references, including the fitted human rig.
pub fn resolve_recipe(path: &Path, name: &str) -> Result<Value, String> {
    let mut doc = recipe::load(path)?;
    let source = recipe::Recipe::decode(&doc)?;
    let human = source
        .meshes
        .get(name)
        .and_then(Geometry::human_profile)
        .ok_or("resolve-human expects a human mesh")?;
    if human.identity.is_none() {
        return Err("resolve-human expects a seeded identity".into());
    }
    let avatar = Geometry::Avatar(human.resolve_identity()?);
    let bytes = serde_json::to_vec(&avatar).map_err(|e| e.to_string())?;
    doc["meshes"][name] = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    CompiledScene::from_slice(&serde_json::to_vec(&doc).map_err(|e| e.to_string())?)?;
    Ok(doc)
}
