//! Rest-shape and pose-space corrections for the authored 1.80 m T pose.
//! The same continuous field moves fabric, its seams, inserts and fastenings.
//! Keep the authored joint centres, wrist openings, boots and head untouched.
use super::{smooth, Mesh, Profile, Rig};
use crate::assets::glb::MorphTarget;
use glam::{vec3, Mat4, Vec3};
use serde::{Deserialize, Serialize};

pub const CHANNELS: [&str; 4] = ["left_elbow", "right_elbow", "left_knee", "right_knee"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Anatomy {
    /// Normalized artist controls, not a biological measurement.
    pub muscle: f32,
    pub body_fat: f32,
    /// Independent cross-section multipliers, applied away from joints.
    pub chest: f32,
    pub arms: f32,
    pub legs: f32,
    /// Surface relief of the individual muscle groups.
    pub definition: f32,
    /// Amplitude of the four bend-driven targets.
    pub correctives: f32,
}

impl Default for Anatomy {
    fn default() -> Self {
        Self {
            muscle: 0.58,
            body_fat: 0.28,
            chest: 1.,
            arms: 1.,
            legs: 1.,
            definition: 0.75,
            correctives: 1.,
        }
    }
}

impl Anatomy {
    pub fn validate(self) -> Result<(), String> {
        for (name, value, lo, hi) in [
            ("muscle", self.muscle, 0., 1.),
            ("body_fat", self.body_fat, 0., 1.),
            ("chest", self.chest, 0.82, 1.22),
            ("arms", self.arms, 0.82, 1.22),
            ("legs", self.legs, 0.82, 1.22),
            ("definition", self.definition, 0., 1.),
            ("correctives", self.correctives, 0., 1.),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("anatomy.{name} must be in {lo}..={hi}"));
            }
        }
        Ok(())
    }

    fn relief(self) -> f32 {
        self.definition * self.muscle * (1. - self.body_fat * 0.7)
    }

    // Authored in metres, mirrored about the sagittal plane.
    pub(super) fn rest(self, p: Vec3) -> Vec3 {
        let x = p.x.abs();
        let y = p.y;
        let z = p.z;
        let m = self.muscle;
        let fat = self.body_fat;
        let relief = self.relief();
        let mut d = Vec3::ZERO;
        if y > 0.76 && y < 1.54 && x < 0.29 {
            let envelope = band(y, 0.76, 0.94, 1.42, 1.54) * (1. - smooth(0.15, 0.29, x));
            let rib = hill(y, 1.32, 0.19);
            let waist = hill(y, 1.12, 0.155);
            let pelvis = hill(y, 0.93, 0.145);
            let bulk = (self.chest - 1. + 0.12 * (m - 0.38)) * rib;
            // Separate the paired pectorals at the sternum and leave a
            // shallow channel down the back between the scapulae.
            let front = smooth(0., 0.088, z);
            let back = smooth(0., 0.078, -z);
            let pec = hill(y, 1.340, 0.072) * hill(x, 0.082, 0.073);
            let scapula = hill(y, 1.37, 0.084) * hill(x, 0.096, 0.067);
            let lat = hill(y, 1.256, 0.098) * smooth(0.065, 0.157, x);
            let glute = hill(y, 0.935, 0.105) * hill(x, 0.078, 0.069);
            d.x += envelope
                * x
                * (bulk * (1. - smooth(1.29, 1.48, y)) * 0.64
                    + relief * 0.094 * lat
                    + (fat - 0.26) * (0.31 * waist + 0.13 * pelvis));
            d.z += envelope
                * (z * (bulk + (fat - 0.26) * (0.25 * waist + 0.1 * pelvis))
                    + front * ((fat - 0.26) * 0.024 * waist + relief * 0.026 * pec)
                    - back
                        * (relief * (0.014 * scapula + 0.010 * lat)
                            + (0.018 * m + 0.015 * fat) * glute));
        }
        if x > 0.135 && x < 0.70 && y > 1.295 {
            // The upper arm runs along X. Blend deltoid into the sleeve
            // socket without moving the pivot or scaling the hand.
            let sleeve = band(x, 0.135, 0.247, 0.61, 0.70) * smooth(1.295, 1.39, y);
            let yy = y - 1.456;
            let sh = hill(x, 0.227, 0.066);
            let upper = hill(x, 0.347, 0.092);
            let lower = hill(x, 0.556, 0.077);
            let tone = 0.17 * (m - 0.38) + 0.16 * (fat - 0.26);
            let gain = ((self.arms - 1.) + tone) * (0.35 + 0.65 * (upper + lower + 0.53 * sh));
            let biceps = upper * smooth(-0.025, 0.052, yy);
            let triceps = hill(x, 0.33, 0.106) * smooth(0.02, 0.065, -yy);
            let brachial = lower * smooth(-0.015, 0.042, z);
            d.y += sleeve * yy * (gain + relief * (0.23 * sh + 0.24 * biceps + 0.13 * triceps));
            d.z += sleeve * z * (gain + relief * (0.17 * sh + 0.12 * upper + 0.19 * brachial));
        }
        if y > 0.182 && y < 0.912 {
            let dx = x - 0.093;
            let dz = z - leg_axis(y);
            let span = band(y, 0.182, 0.285, 0.742, 0.912);
            let thigh = hill(y, 0.702, 0.142);
            let lower = hill(y, 0.363, 0.099);
            let gain = (self.legs - 1. + 0.16 * (m - 0.38) + 0.15 * (fat - 0.26))
                * (0.32 + 0.68 * (thigh + lower));
            let front = smooth(0., 0.067, dz);
            let back = smooth(0., 0.065, -dz);
            // The medial head of the quadriceps reaches closer to the
            // kneecap. Calf volume sits behind the shin, above the ankle.
            let medial = hill(y, 0.591, 0.064) * hill(dx, -0.042, 0.034);
            let lateral = hill(y, 0.68, 0.092) * hill(dx, 0.049, 0.043);
            let quad = hill(y, 0.695, 0.106) * hill(dx, 0., 0.045);
            let calf = lower * back;
            let side = span * dx * (gain + relief * (0.15 * lateral + 0.10 * medial + 0.12 * calf));
            // Taper the medial displacement at the centre line, including
            // the shared saddle, to keep the two trouser legs separate.
            d.x += side * smooth(0., 0.067, x);
            d.z += span
                * dz
                * (gain
                    + relief
                        * (front * (0.13 * quad + 0.17 * medial + 0.1 * lateral)
                            + 0.20 * calf
                            + 0.085 * thigh * back));
        }
        p + vec3(d.x * p.x.signum(), d.y, d.z)
    }
}

fn band(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    smooth(a, b, v) * (1. - smooth(c, d, v))
}

fn hill(v: f32, center: f32, width: f32) -> f32 {
    (-((v - center) / width).powi(2)).exp()
}

// Follow the slightly forward knee of the base trouser pattern.
fn leg_axis(y: f32) -> f32 {
    -0.024 + 0.053 * smooth(0.255, 0.505, y) - 0.037 * smooth(0.505, 0.806, y)
}

// Apply the cofactor of the local Jacobian to authored normals, retaining
// intentional sharp seams and smoothing on both sides of duplicated UV rows.
fn warp(p: Vec3, n: Vec3, map: impl Fn(Vec3) -> Vec3) -> Result<(Vec3, Vec3), String> {
    let tangent = |axis: Vec3| (map(p + 0.0004 * axis) - map(p - 0.0004 * axis)) / 0.0008;
    let (x, y, z) = (tangent(Vec3::X), tangent(Vec3::Y), tangent(Vec3::Z));
    let normal = y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z;
    let new_p = map(p);
    if !new_p.is_finite() || x.dot(y.cross(z)) <= 0. {
        return Err("anatomy field folds at an extreme body profile".into());
    }
    Ok((
        new_p,
        normal.try_normalize().ok_or("invalid anatomy normal")?,
    ))
}

pub(super) fn shape(mesh: &mut Mesh, profile: Profile) -> Result<(), String> {
    let Some(spec) = profile.anatomy else {
        return Ok(());
    };
    spec.validate()?;
    for region in &mesh.regions {
        if region.name == "face_skin" {
            break;
        }
        if region.name.ends_with("_boot") {
            continue;
        }
        for i in region.first..region.first + region.count {
            (mesh.p[i], mesh.n[i]) = warp(mesh.p[i], mesh.n[i], |p| spec.rest(p))?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Bend {
    elbow: bool,
    side: f32,
}

impl Bend {
    fn active(self, p: Vec3) -> bool {
        let x = p.x * self.side;
        if self.elbow {
            x > 0.23 && x < 0.67 && p.y > 1.30
        } else {
            x > 0. && p.y > 0.275 && p.y < 0.812
        }
    }

    // Compensate for the residual radial shrink after the template's
    // half-angle support joint. Relief is independent from joint support.
    fn flex(self, p: Vec3, spec: Anatomy) -> Vec3 {
        let x = self.side * p.x;
        let tone = spec.relief();
        if self.elbow {
            let y = p.y - 1.456;
            let active = band(x, 0.235, 0.31, 0.597, 0.662);
            let radial = hill(x, 0.477, 0.051);
            let peak = hill(x, 0.357, 0.065) * smooth(-0.016, 0.055, y);
            let roll = hill(x, 0.546, 0.048) * smooth(-0.015, 0.052, p.z);
            let gain = active * (0.107 * radial + 0.059 * peak * tone);
            p + vec3(
                0.,
                y * gain + 0.023 * tone * peak * active,
                p.z * gain + 0.007 * tone * roll * active,
            )
        } else {
            let y = p.y;
            let dx = x - 0.093;
            let dz = p.z - leg_axis(y);
            let active = band(y, 0.279, 0.363, 0.712, 0.805) * smooth(0., 0.042, x);
            let knee = hill(y, 0.505, 0.047);
            let quad = hill(y, 0.616, 0.078) * smooth(-0.009, 0.062, dz);
            let calf = hill(y, 0.382, 0.074) * smooth(0., 0.06, -dz);
            let gain = active * (0.074 * knee + 0.057 * quad * tone);
            p + vec3(
                self.side * dx * gain,
                0.,
                dz * gain + active * tone * (0.014 * quad - 0.008 * calf),
            )
        }
    }
}

pub(super) fn targets(mesh: &Mesh, profile: Profile) -> Result<Vec<MorphTarget>, String> {
    let Some(spec) = profile.anatomy else {
        return Ok(vec![]);
    };
    let body = profile.body;
    let mut out = Vec::with_capacity(CHANNELS.len());
    for k in 0..CHANNELS.len() {
        let bend = Bend {
            elbow: k < 2,
            side: if k % 2 == 0 { 1. } else { -1. },
        };
        let mut positions = vec![[0.; 3]; mesh.p.len()];
        let mut normals = vec![[0.; 3]; mesh.p.len()];
        let mut face = false;
        for region in &mesh.regions {
            face |= region.name == "face_skin";
            if face && !region.name.starts_with("garment") {
                continue;
            }
            for i in region.first..region.first + region.count {
                let (p, n) = (mesh.p[i], mesh.n[i]);
                if !bend.active(p) {
                    continue;
                }
                let (q, r) = warp(p, n, |v| bend.flex(v, spec))?;
                positions[i] = (body.map(q) - body.map(p)).to_array();
                normals[i] = (body.normal(q, r) - body.normal(p, n)).to_array();
            }
        }
        out.push(MorphTarget {
            positions: Some(positions),
            normals: Some(normals),
        });
    }
    Ok(out)
}

/// Sample from joint world matrices after IK and any actor overrides. Use
/// the child's long axis in parent space so rigid motion, wrist roll and
/// non-uniform actor scale do not spuriously drive muscle contractions.
pub(crate) fn weights(rig: &Rig, pose: &[Mat4], spec: Anatomy) -> Result<[f32; 4], String> {
    spec.validate()?;
    if pose.len() != rig.bone_count() {
        return Err("anatomy pose/bone count mismatch".into());
    }
    let lookup = |name: &str| {
        rig.bone_index(name)
            .map(|i| pose[i])
            .ok_or_else(|| format!("anatomy requires human joint '{name}'"))
    };
    let mut values = [0.; 4];
    for (i, (parent, child, axis)) in [
        ("left_upper_arm", "left_forearm", Vec3::X),
        ("right_upper_arm", "right_forearm", Vec3::X),
        ("left_thigh", "left_shin", Vec3::Y),
        ("right_thigh", "right_shin", Vec3::Y),
    ]
    .into_iter()
    .enumerate()
    {
        let from = lookup(parent)?;
        let to = lookup(child)?;
        if !from.is_finite() || !to.is_finite() || from.determinant() == 0. {
            return Err("invalid joint matrix for anatomy".into());
        }
        let dir = (from.inverse() * to)
            .transform_vector3(axis)
            .try_normalize()
            .ok_or("degenerate bend axis")?;
        let cos = axis.dot(dir).clamp(-1., 1.);
        // The radial loss of a linear blend grows with half-angle cosine.
        // Leave small movements at rest and saturate near a deep bend.
        let loss = 1. - ((1. + cos) * 0.5).sqrt();
        values[i] = spec.correctives * ((loss - 0.006) / 0.35).clamp(0., 1.);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::super::{body, motion, Top, Wardrobe};
    use super::*;
    use glam::Quat;
    use std::collections::BTreeMap;

    fn suit(profile: Profile) -> Mesh {
        let mut mesh = Mesh::new(&motion::joints(profile.face));
        body::build(&mut mesh, profile);
        mesh.compact();
        mesh
    }

    fn humanoid() -> Rig {
        let landmarks = motion::joints(Default::default())
            .into_iter()
            .map(|(name, _, p)| (name, p))
            .collect();
        motion::skeleton([[-1., 0., -1.], [1., 2., 1.]], &landmarks).unwrap()
    }

    #[test]
    fn optional_field_and_controls_are_validated() {
        let legacy = Profile::default();
        let mut original = suit(legacy);
        let before = original.p.clone();
        shape(&mut original, legacy).unwrap();
        assert_eq!(original.p, before);
        assert!(targets(&original, legacy).unwrap().is_empty());
        for invalid in [
            Anatomy {
                muscle: 1.1,
                ..Default::default()
            },
            Anatomy {
                body_fat: -0.1,
                ..Default::default()
            },
            Anatomy {
                legs: f32::NAN,
                ..Default::default()
            },
            Anatomy {
                arms: 0.,
                ..Default::default()
            },
            Anatomy {
                chest: 2.,
                ..Default::default()
            },
            Anatomy {
                correctives: f32::INFINITY,
                ..Default::default()
            },
        ] {
            assert!(invalid.validate().is_err());
        }
        assert!(serde_json::from_str::<Anatomy>(r#"{"leg":0.85}"#).is_err());
    }

    #[test]
    fn body_field_moves_clothing_and_preserves_identical_seams() {
        for (muscle, body_fat, width) in [
            (0., 0., 0.82),
            (1., 1., 1.22),
            (1., 0., 1.22),
            (0., 1., 0.82),
        ] {
            let profile = Profile {
                anatomy: Some(Anatomy {
                    muscle,
                    body_fat,
                    chest: width,
                    arms: width,
                    legs: width,
                    definition: 1.,
                    correctives: 1.,
                }),
                wardrobe: Wardrobe {
                    top: Some(Top::Parka),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut mesh = suit(profile);
            let before = mesh.p.clone();
            let uv = mesh.uv.clone();
            let rows = mesh.skin.rows.clone();
            shape(&mut mesh, profile).unwrap();
            assert_eq!(uv, mesh.uv);
            assert_eq!(rows, mesh.skin.rows);
            let mut seams = BTreeMap::new();
            let mut matches = 0;
            for (i, p) in before.iter().enumerate() {
                assert!(mesh.p[i].is_finite() && (mesh.n[i].length() - 1.).abs() < 0.0001);
                if let Some(other) = seams.insert(p.to_array().map(f32::to_bits), mesh.p[i]) {
                    matches += 1;
                    assert_eq!(other, mesh.p[i]);
                }
                if p.x.abs() > 0.7 || p.y <= 0.18 {
                    assert_eq!(*p, mesh.p[i]);
                }
            }
            assert!(matches > 100);
            for name in [
                "parka_shell",
                "parka_fastening",
                "left_kneepad",
                "right_cargo",
            ] {
                let r = mesh.regions.iter().find(|r| r.name == name).unwrap();
                assert!(
                    (r.first..r.first + r.count).any(|i| before[i].distance(mesh.p[i]) > 0.0002),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn bend_drivers_are_local_and_independent() {
        let rig = humanoid();
        let spec = Anatomy::default();
        let mut pose = rig.sample("", 0.).unwrap();
        assert_eq!(weights(&rig, &pose, spec).unwrap(), [0.; 4]);
        let forearm = rig.bone_index("left_forearm").unwrap();
        pose[forearm] *= Mat4::from_rotation_x(1.6);
        assert_eq!(weights(&rig, &pose, spec).unwrap(), [0.; 4]);
        pose[forearm] *= Mat4::from_rotation_y(1.67);
        let a = weights(&rig, &pose, spec).unwrap();
        assert!(a[0] > 0.85);
        assert_eq!(a[1..], [0.; 3]);
        let transform = Mat4::from_scale_rotation_translation(
            vec3(0.8, 1.2, 2.),
            Quat::from_rotation_y(2.1),
            vec3(4., 1., 3.),
        );
        for p in &mut pose {
            *p = transform * *p;
        }
        let b = weights(&rig, &pose, spec).unwrap();
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.00001));
        assert!(weights(&rig, &pose[1..], spec).is_err());
        let w = weights(&rig, &rig.sample("squat", 1.).unwrap(), spec).unwrap();
        assert!(w[2] > 0.62 && w[3] > 0.62, "{w:?}");
        assert_eq!(
            weights(
                &rig,
                &pose,
                Anatomy {
                    correctives: 0.,
                    ..spec
                }
            )
            .unwrap(),
            [0.; 4]
        );
    }

    #[test]
    fn flex_restores_the_skinned_elbow_and_knee_diameters() {
        let spec = Anatomy::default();
        let profile = Profile {
            anatomy: Some(spec),
            ..Default::default()
        };
        let mut mesh = suit(profile);
        shape(&mut mesh, profile).unwrap();
        let corrections = targets(&mesh, profile).unwrap();
        assert_eq!(corrections.len(), 4);
        for (k, target) in corrections.iter().enumerate() {
            let dp = target.positions.as_ref().unwrap();
            let dn = target.normals.as_ref().unwrap();
            assert_eq!(dp.len(), mesh.p.len());
            assert_eq!(dn.len(), mesh.n.len());
            assert!(dp.iter().any(|p| Vec3::from(*p).length() > 0.002));
            assert!(dn.iter().any(|n| Vec3::from(*n).length() > 0.002));
            for (i, p) in mesh.p.iter().enumerate() {
                if p.x * (if k % 2 == 0 { 1. } else { -1. }) <= 0. {
                    assert_eq!(dp[i], [0.; 3]);
                    assert_eq!(dn[i], [0.; 3]);
                }
            }
        }
        let rig = humanoid();
        // Measure opposing points on the joint-centred fabric ring in
        // the plane that actually bends in each authored clip.
        let binding = mesh.skin.bind(&rig).unwrap();
        for (clip, seconds, k, axial, station, radial) in [
            ("wave", 0.125, 0, 0, 0.477, 1),
            ("squat", 1., 2, 1, 0.505, 2),
        ] {
            let pose = rig.sample(clip, seconds).unwrap();
            let alpha = weights(&rig, &pose, spec).unwrap()[k];
            let palette = binding.palette(&pose).unwrap();
            let delta = corrections[k].positions.as_ref().unwrap();
            let ring = (0..mesh.regions[0].count)
                .filter(|&i| mesh.p[i].x > 0. && (mesh.p[i][axial] - station).abs() < 0.0001);
            let compare = |&i: &usize, &j: &usize| mesh.p[i][radial].total_cmp(&mesh.p[j][radial]);
            let a = ring.clone().max_by(compare).unwrap();
            let b = ring.min_by(compare).unwrap();
            let point = |i: usize, t: f32| {
                let p = profile.body.map(mesh.p[i]) + t * Vec3::from(delta[i]);
                let row = mesh.skin.rows[i];
                row.joints
                    .into_iter()
                    .zip(row.weights)
                    .map(|(bone, w)| palette[bone as usize].transform_point3(p) * w)
                    .sum::<Vec3>()
            };
            let span = |t| point(a, t).distance(point(b, t));
            let rest = profile
                .body
                .map(mesh.p[a])
                .distance(profile.body.map(mesh.p[b]));
            eprintln!(
                "{} diameter (m) rest {rest:.5}, LBS {:.5}, corrected {:.5}",
                CHANNELS[k],
                span(0.),
                span(alpha)
            );
            assert!(alpha > 0.6 && span(0.) < rest * 0.97);
            assert!((span(alpha) - rest).abs() < (span(0.) - rest).abs());
        }
    }
}
