//! Secondary motion for the hair cards of the procedural groom. Each
//! cross-section follows a point on a guide curve. Root frames are fixed,
//! stretch is constrained and the curl returns towards its authored shape.
use super::{Mesh, Profile, Rig};
use glam::{vec3, Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Dynamics {
    /// Air velocity in world metres per second.
    pub wind: [f32; 3],
    pub stiffness: f32,
    pub damping: f32,
}
impl Default for Dynamics {
    fn default() -> Self {
        Self {
            wind: [1.8, 0.15, -2.4],
            stiffness: 0.62,
            damping: 0.48,
        }
    }
}
impl Dynamics {
    pub fn validate(self) -> Result<(), String> {
        if !self.wind.iter().all(|v| (-16.0..=16.).contains(v))
            || ![self.stiffness, self.damping]
                .iter()
                .all(|v| (0.0..=1.).contains(v))
        {
            return Err(
                "dynamics requires wind components in -16..=16 and stiffness/damping in 0..=1"
                    .into(),
            );
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Section {
    vertices: Range<usize>,
    center: Vec3,
    tangent: Vec3,
    outward: Vec3,
    clearance: f32,
    mobility: f32,
    length: f32,
}
#[derive(Debug)]
struct Guide {
    sections: Range<usize>,
    length: f32,
    phase: f32,
}
#[derive(Debug)]
pub(crate) struct Hair {
    first: usize,
    spec: Dynamics,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    sections: Vec<Section>,
    guides: Vec<Guide>,
}

// Project onto the matching horizontal skull section. A tangent plane at
// this sample bounds inward motion. Buried roots retain their rest depth.
fn clearance(profile: Profile, p: Vec3, outward: Vec3) -> f32 {
    let v = p * 1000.;
    let y = v.y.clamp(1542., 1790.);
    let s = profile.face.section(y);
    let x = v.x / s.x;
    let z = (2. * v.z - s.y - s.z) / (s.y - s.z);
    let radius = (x * x + z * z).sqrt().max(0.00001);
    let x = s.x * x / radius;
    let z = profile.face.depth(y, x, z / radius, s);
    let surface = vec3(x, y, z) * 0.001;
    let d = (profile.body.map(p) - profile.body.map(surface)).dot(outward);
    (d - 0.0012).clamp(0., 0.022)
}

pub(super) fn prepare(mesh: &Mesh, profile: Profile) -> Result<Option<Hair>, String> {
    let Some(spec) = profile.dynamics else {
        return Ok(None);
    };
    spec.validate()?;
    if profile.groom.is_none() {
        return Err("dynamics requires groom".into());
    }
    let span = mesh
        .hair
        .clone()
        .filter(|r| r.start < r.end && r.end <= mesh.p.len())
        .ok_or("dynamics requires a groom with hair cards")?;
    let positions: Vec<_> = mesh.p[span.clone()]
        .iter()
        .map(|&p| profile.body.map(p))
        .collect();
    let normals: Vec<_> = span
        .clone()
        .map(|i| profile.body.normal(mesh.p[i], mesh.n[i]))
        .collect();
    let uv = &mesh.uv[span.clone()];
    let mut guides = vec![];
    let mut sections: Vec<Section> = vec![];
    // Each contiguous ribbon consists of two or three vertices per row.
    // V is constant across a rib and starts again at the following root.
    let mut i = 0usize;
    while i < uv.len() {
        let start = sections.len();
        let mut length = 0.;
        let mut cols = 0;
        while i < uv.len() {
            let first = i;
            let row = uv[i][1];
            while i < uv.len() && uv[i][1] == row {
                i += 1;
            }
            if cols == 0 {
                cols = i - first;
            }
            if !(2..=3).contains(&cols) || i - first != cols {
                return Err("inconsistent hair card width".into());
            }
            let vertices = first..i;
            let center = positions[vertices.clone()].iter().copied().sum::<Vec3>() / (cols as f32);
            let outward = normals[vertices.clone()]
                .iter()
                .copied()
                .sum::<Vec3>()
                .normalize_or(Vec3::Y);
            let distance = if sections.len() == start {
                0.
            } else {
                center.distance(sections.last().unwrap().center)
            };
            length += distance;
            let gap = vertices
                .clone()
                .map(|j| clearance(profile, mesh.p[span.start + j], outward))
                .fold(0.022, f32::min);
            sections.push(Section {
                vertices,
                center,
                tangent: Vec3::ZERO,
                outward,
                clearance: gap,
                mobility: 0.,
                length: distance,
            });
            if i == uv.len() || uv[i][1] < row {
                break;
            }
        }
        let end = sections.len();
        if end - start < 2 || !length.is_finite() || length < 1e-6 {
            return Err("invalid hair guide length".into());
        }
        let mut distance = 0.;
        for k in start..end {
            let before = sections[k.saturating_sub(1).max(start)].center;
            let after = sections[(k + 1).min(end - 1)].center;
            let s = &mut sections[k];
            s.tangent = (after - before).normalize_or(Vec3::X);
            distance += s.length;
            s.mobility = (distance / length).powf(1.5);
        }
        guides.push(Guide {
            sections: start..end,
            length,
            phase: (guides.len() as f32 * 2.3999631) % std::f32::consts::TAU,
        });
    }
    Ok(Some(Hair {
        first: span.start,
        spec,
        positions,
        normals,
        sections,
        guides,
    }))
}

#[derive(Default)]
pub(crate) struct Motion {
    // Displacements and velocities are in the rest head frame. World-space
    // velocity history measures the acceleration of the rotating head.
    offset: Vec<Vec3>,
    velocity: Vec<Vec3>,
    previous_speed: Vec<Vec3>,
    previous: Option<(f32, Mat4)>,
}

impl Motion {
    pub(crate) fn step(
        &mut self,
        hair: &Hair,
        rig: &Rig,
        palette: &[Mat4],
        root: Mat4,
        time: f32,
    ) -> Result<(usize, Vec<[f32; 3]>, Vec<[f32; 3]>), String> {
        let head = rig
            .bone_index("head")
            .and_then(|i| palette.get(i))
            .copied()
            .ok_or("dynamics needs head joint")?;
        let world = root * head;
        if !time.is_finite()
            || time < 0.
            || !world.is_finite()
            || world.determinant() == 0.
            || head.determinant() == 0.
            || palette.len() != rig.bone_count()
        {
            return Err("invalid hair clock, transform or palette".into());
        }
        let inverse = world.inverse();
        if !inverse.is_finite() {
            return Err("singular hair frame".into());
        }
        let (stamp, last) = self.previous.unwrap_or((time, world));
        let dt = time - stamp;
        let count = hair.sections.len();
        if self.previous.is_some() && self.offset.len() == count && dt == 0. && world == last {
            return Ok(self.draw(hair, head));
        }
        let seek = self.previous.is_none()
            || self.offset.len() != count
            || !(0.000001..=0.25).contains(&dt)
            || (inverse * last).w_axis.truncate().length_squared() > 0.65 * 0.65;
        if seek {
            self.offset = vec![Vec3::ZERO; count];
            self.velocity = vec![Vec3::ZERO; count];
            self.previous_speed = vec![Vec3::ZERO; count];
        }
        let (steps, h) = if seek {
            (12, 1. / 120.)
        } else {
            let n = (dt * 120.).ceil().max(1.) as usize;
            (n, dt / n as f32)
        };
        let wind = inverse
            .transform_vector3(Vec3::from(hair.spec.wind))
            .clamp_length_max(22.);
        let mut forcing = vec![(Vec3::ZERO, Vec3::ZERO); count];
        for (i, s) in hair.sections.iter().enumerate() {
            if seek || s.mobility == 0. {
                continue;
            }
            let speed = (world.transform_point3(s.center) - last.transform_point3(s.center)) / dt;
            let acceleration = (speed - self.previous_speed[i]) / dt;
            self.previous_speed[i] = speed;
            forcing[i] = (
                inverse.transform_vector3(speed).clamp_length_max(8.),
                inverse
                    .transform_vector3(acceleration)
                    .clamp_length_max(42.),
            );
        }
        let mut old = self.offset.clone();
        for sub in 0..steps {
            let clock = time - (steps - 1 - sub) as f32 * h;
            old.copy_from_slice(&self.offset);
            for guide in &hair.guides {
                let strength = (guide.length * 8.).clamp(0.18, 1.);
                let omega = 13. + hair.spec.stiffness * 19. + (1. - strength) * 13.;
                let damping = 2. * omega * (0.22 + 0.78 * hair.spec.damping);
                let gust =
                    1. + 0.20 * (clock * 6.5 + guide.phase).sin() + 0.18 * (clock * 3.7).sin();
                let range = &guide.sections;
                for i in range.start + 1..range.end {
                    let (flow, accel) = forcing[i];
                    let air = wind * gust - flow - self.velocity[i];
                    let force = (air * (air.length() * 1.38) - accel).clamp_length_max(45.);
                    let a = force * hair.sections[i].mobility * strength
                        - self.offset[i] * omega * omega
                        - self.velocity[i] * damping;
                    self.velocity[i] = (self.velocity[i] + a * h).clamp_length_max(1.45);
                    self.offset[i] += self.velocity[i] * h;
                }
                for pass in 0..3 {
                    for j in range.start + 1..range.end {
                        let i = if pass == 1 {
                            range.end - (j - range.start)
                        } else {
                            j
                        };
                        let (a, b) = (&hair.sections[i - 1], &hair.sections[i]);
                        let d = (b.center + self.offset[i]) - (a.center + self.offset[i - 1]);
                        let len = d.length();
                        if len > 1e-7 {
                            let correction = d
                                * (0.8 * (len - b.length)
                                    / (len * (a.mobility + b.mobility).max(1e-7)));
                            self.offset[i - 1] += a.mobility * correction;
                            self.offset[i] -= b.mobility * correction;
                        }
                    }
                    for i in range.start + 1..range.end {
                        let s = &hair.sections[i];
                        let max_travel = guide.length.min(0.15) * 0.30 * s.mobility;
                        let d = self.offset[i].clamp_length_max(max_travel);
                        self.offset[i] = d - s.outward * (d.dot(s.outward) + s.clearance).min(0.);
                    }
                }
                for i in range.start + 1..range.end {
                    self.velocity[i] = ((self.offset[i] - old[i]) / h).clamp_length_max(1.45);
                    if !self.offset[i].is_finite() || !self.velocity[i].is_finite() {
                        self.previous = None;
                        return Err("unstable hair state".into());
                    }
                }
            }
        }
        self.previous = Some((time, world));
        Ok(self.draw(hair, head))
    }

    fn draw(&self, hair: &Hair, head: Mat4) -> (usize, Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let mut p = Vec::with_capacity(hair.positions.len());
        let mut n = Vec::with_capacity(hair.normals.len());
        let normal_matrix = Mat3::from_mat4(head).inverse().transpose();
        let point = |i: usize| hair.sections[i].center + self.offset[i];
        for guide in &hair.guides {
            for i in guide.sections.clone() {
                let s = &hair.sections[i];
                let turn = if i == guide.sections.start {
                    Quat::IDENTITY
                } else {
                    let tangent = (point((i + 1).min(guide.sections.end - 1)) - point(i - 1))
                        .normalize_or(s.tangent);
                    Quat::from_rotation_arc(s.tangent, tangent)
                };
                for j in s.vertices.clone() {
                    let q = if i == guide.sections.start {
                        hair.positions[j]
                    } else {
                        point(i) + turn * (hair.positions[j] - s.center)
                    };
                    p.push(head.transform_point3(q).to_array());
                    n.push(
                        (normal_matrix * (turn * hair.normals[j]))
                            .normalize_or(Vec3::Y)
                            .to_array(),
                    );
                }
            }
        }
        (hair.first, p, n)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        groom::{self, Groom},
        motion,
    };
    use super::*;

    fn setup(wind: [f32; 3]) -> (Hair, Rig) {
        let config = Groom {
            density: 0.25,
            ..Default::default()
        };
        let profile = Profile {
            groom: Some(config),
            dynamics: Some(Dynamics {
                wind,
                ..Default::default()
            }),
            ..Default::default()
        };
        let joints = motion::joints(profile.face);
        let mut mesh = Mesh::new(&joints);
        mesh.zone(1);
        groom::build(&mut mesh, profile.face, config, Default::default()).unwrap();
        mesh.region("face_skin", &["head", "jaw"]);
        mesh.compact();
        let hair = prepare(&mesh, profile).unwrap().unwrap();
        assert!(hair.first > 0);
        assert!(hair.first + hair.positions.len() < mesh.p.len());
        assert!(hair.guides.len() > 80);
        let points = joints.into_iter().map(|(name, _, p)| (name, p)).collect();
        let rig = motion::skeleton([[-1., 0., -1.], [1., 2., 1.]], &points).unwrap();
        (hair, rig)
    }

    #[test]
    fn missing_cards_and_invalid_settings_are_rejected() {
        let mut profile = Profile::default();
        let mesh = Mesh::new(&motion::joints(profile.face));
        assert!(prepare(&mesh, profile).unwrap().is_none());
        profile.dynamics = Some(Default::default());
        assert!(prepare(&mesh, profile).is_err());
        profile.groom = Some(Default::default());
        assert!(prepare(&mesh, profile).is_err());
        for spec in [
            Dynamics {
                wind: [16.1, 0., 0.],
                ..Default::default()
            },
            Dynamics {
                damping: -0.01,
                ..Default::default()
            },
            Dynamics {
                stiffness: f32::NAN,
                ..Default::default()
            },
        ] {
            assert!(spec.validate().is_err());
        }
        assert!(serde_json::from_str::<Dynamics>(r#"{"stiff":1}"#).is_err());
    }

    #[test]
    fn wind_keeps_roots_and_seeks_repeatable() {
        let (hair, rig) = setup([5., 1., -3.]);
        let palette = vec![Mat4::IDENTITY; rig.bone_count()];
        let mut sim = Motion::default();
        let first = sim.step(&hair, &rig, &palette, Mat4::IDENTITY, 0.).unwrap();
        let next = sim
            .step(&hair, &rig, &palette, Mat4::IDENTITY, 0.1)
            .unwrap();
        assert_eq!(hair.first, first.0);
        assert_eq!(next.1.len(), hair.positions.len());
        assert_eq!(next.2.len(), hair.normals.len());
        assert!(first
            .1
            .iter()
            .zip(&next.1)
            .any(|(a, b)| Vec3::from(*a).distance(Vec3::from(*b)) > 0.0002));
        assert!(first
            .2
            .iter()
            .zip(&next.2)
            .any(|(a, b)| Vec3::from(*a).distance(Vec3::from(*b)) > 0.0002));
        for guide in &hair.guides {
            let start = guide.sections.start;
            assert_eq!(sim.offset[start], Vec3::ZERO);
            for i in hair.sections[start].vertices.clone() {
                assert_eq!(next.1[i], hair.positions[i].to_array());
            }
            for i in guide.sections.clone() {
                let s = &hair.sections[i];
                assert!(sim.offset[i].dot(s.outward) + s.clearance >= -1e-6);
                assert!(sim.offset[i].length() <= 0.04501);
            }
        }
        assert_eq!(
            next,
            sim.step(&hair, &rig, &palette, Mat4::IDENTITY, 0.1)
                .unwrap()
        );
        let jump = sim.step(&hair, &rig, &palette, Mat4::IDENTITY, 3.).unwrap();
        assert_eq!(
            jump,
            Motion::default()
                .step(&hair, &rig, &palette, Mat4::IDENTITY, 3.)
                .unwrap()
        );
        assert_eq!(
            first,
            sim.step(&hair, &rig, &palette, Mat4::IDENTITY, 0.).unwrap()
        );
    }

    #[test]
    fn angular_acceleration_bends_hair_in_still_air() {
        let (hair, rig) = setup([0.; 3]);
        let mut palette = vec![Mat4::IDENTITY; rig.bone_count()];
        let mut sim = Motion::default();
        sim.step(&hair, &rig, &palette, Mat4::IDENTITY, 0.).unwrap();
        assert!(sim.offset.iter().all(|v| v.length() < 1e-6));
        let origin = vec3(0., 1.57, -0.018);
        let turn = Mat4::from_translation(origin)
            * Mat4::from_rotation_y(0.21)
            * Mat4::from_translation(-origin);
        palette[rig.bone_index("head").unwrap()] = turn;
        let (_, p, n) = sim
            .step(&hair, &rig, &palette, Mat4::IDENTITY, 0.04)
            .unwrap();
        assert!(sim.offset.iter().any(|v| v.length() > 0.0002));
        assert!(n
            .iter()
            .all(|v| (Vec3::from(*v).length() - 1.).abs() < 0.0001));
        for guide in &hair.guides {
            let first = hair.sections[guide.sections.start].vertices.start;
            assert!(
                turn.transform_point3(hair.positions[first])
                    .distance(Vec3::from(p[first]))
                    < 1e-6
            );
        }
        assert!(sim.step(&hair, &rig, &palette, Mat4::ZERO, 0.05).is_err());
    }
}
