//! Independent expression targets in millimetres on the neutral head.
//! The skin and lip seam share the same warp, including the copied UV row.
use super::super::{
    head::{bell, ramp},
    portrait::{oral_part, OralPart},
    Mesh, Profile,
};
use glam::{vec3, Vec3};

#[derive(Clone, Copy)]
struct Warp {
    channel: usize,
    side: f32,
    eye: f32,
    brow: f32,
    width: f32,
    smile: f32,
}
impl Warp {
    fn delta(self, p: Vec3, part: OralPart) -> Vec3 {
        let Vec3 { x, y, z } = p;
        let side_x = self.side * x;
        if self.channel < 4 {
            let outer = self.channel >= 2;
            let center = self.eye + if outer { 12. } else { -10. };
            let arch = 1690. + 4.7 * self.brow;
            let weight = bell(side_x - center, if outer { 12.5 } else { 11.6 })
                * bell(y - arch, 13.)
                * ramp(1677., 1686., y)
                * ramp(2., 13., side_x)
                * ramp(31., 69., z);
            return vec3(
                self.side * if outer { 1.9 } else { -0.85 },
                if outer { 6.8 } else { 7.45 },
                -0.56,
            ) * weight;
        }
        if self.channel == 10 {
            if !matches!(part, OralPart::Tongue) {
                return Vec3::ZERO;
            }
            let tip = ramp(54., 76., z) * bell(x, 12.);
            return vec3(-0.20 * x, 4.65, 4.85) * tip;
        }
        let OralPart::Surface { upper, ring } = part else {
            return Vec3::ZERO;
        };
        let q = x / self.width;
        let a = q.abs();
        let line = 1598. + (1.48 + 7.4 * self.smile) * q.powi(2) - 0.62 * bell(q, 0.22);
        let d = y - line;
        let support =
            ramp(46., 78., z) * (1. - ramp(1., 1.83, a)) * if ring == 6 { 0.57 } else { 1. };
        let center = (1. - ramp(0.25, 1., a)) * support;
        let soft = bell(d, 13.);
        let weight = center * soft;
        match self.channel {
            4 | 5 => {
                let corner =
                    bell(side_x - self.width, 14.) * bell(d, 14.) * ramp(1., 16., side_x) * support;
                let cheek = bell(side_x - 37., 15.)
                    * bell(y - 1632., 18.)
                    * ramp(60., 80., z)
                    * ramp(5., 20., side_x);
                vec3(self.side * 2.95, 7.85, -1.23) * corner
                    + vec3(self.side * 0.34, 1.71, 1.5) * cheek
            }
            6 => vec3(5.25 * q, -0.10 * d, -1.56 * a) * soft * support,
            7 => vec3(-0.033 * x, -0.32 * d, -1.8) * weight,
            8 => {
                let advance = vec3(-0.215 * x, 0., 4.9) * soft * support;
                advance + vec3(0., if upper { 1.77 } else { -2.8 }, 1.82) * weight
            }
            9 if !upper => vec3(0., -5.9, -1.11) * weight,
            11 if !upper => {
                // Roll the lower lip in towards the upper incisors without
                // moving the dental arcade through the upper lip.
                vec3(0., 0.67, -6.45) * weight
            }
            11 => vec3(0., 1.5, 0.43) * weight,
            _ => Vec3::ZERO,
        }
    }
}

/// Apply one additional bind-space target to an uncompacted head mesh.
/// Sample the deformation Jacobian along two tangents for stable normals on
/// hair ribbons, hidden seam copies and all pressure-dependent lip loops.
pub(in crate::asset3d::human) fn deform(
    mesh: &mut Mesh,
    profile: Profile,
    channel: usize,
) -> Result<(), String> {
    if channel >= super::CHANNELS.len() {
        return Err("invalid portrait target index".into());
    }
    let portrait = profile.portrait.ok_or("action requires portrait")?;
    let face = profile.face;
    let warp = Warp {
        channel,
        side: if channel % 2 == 0 { 1. } else { -1. },
        eye: 500. * face.eye_spacing,
        brow: face.brow,
        width: portrait.half_mouth(face),
        smile: face.smile,
    };
    let region = mesh
        .regions
        .iter()
        .find(|p| p.name == "face_skin")
        .ok_or("missing face_skin")?;
    for i in region.first..region.first + region.count {
        let p = mesh.p[i] * 1000.;
        if channel < 4 {
            if p.z < 31. || p.y < 1677. || p.y > 1733. || p.x * warp.side < 2. {
                continue;
            }
        } else if p.z < 35. || !(1544.0..=1665.).contains(&p.y) || p.x.abs() > 65. {
            continue;
        }
        let part = oral_part(i - region.first);
        let delta = warp.delta(p, part);
        if delta.length_squared() < 1e-9 {
            continue;
        }
        let n = mesh.n[i];
        let tangent = n
            .cross(if n.x.abs() < 0.8 { Vec3::X } else { Vec3::Y })
            .normalize();
        let derive = |v: Vec3| {
            let step = v * 0.04;
            2. * step + warp.delta(p + step, part) - warp.delta(p - step, part)
        };
        let normal = derive(tangent)
            .cross(derive(n.cross(tangent)))
            .normalize_or_zero();
        if !delta.is_finite() || !normal.is_normalized() {
            return Err(format!(
                "invalid portrait deformation in {}",
                super::CHANNELS[channel]
            ));
        }
        mesh.p[i] += delta * 0.001;
        mesh.n[i] = normal;
    }
    Ok(())
}
