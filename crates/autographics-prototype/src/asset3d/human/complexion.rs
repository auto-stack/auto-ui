//! Shared skin, cornea, mouth and hair texture layout. Values are baked into
//! the existing three maps. HM08 includes its fitted suit in the cache key.
use super::{detail::SkinDetail, head::EYE, Face, Mesh, Profile};
use crate::render3d::MaterialMaps;
use glam::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Complexion {
    pub diffusion: f32,
    pub transmission: f32,
    pub cornea: f32,
    pub moisture: f32,
    pub iris_detail: f32,
}
impl Default for Complexion {
    fn default() -> Self {
        Self {
            diffusion: 0.78,
            transmission: 0.68,
            cornea: 0.92,
            moisture: 0.64,
            iris_detail: 0.9,
        }
    }
}
impl Complexion {
    pub fn validate(self) -> Result<(), String> {
        if [
            self.diffusion,
            self.transmission,
            self.cornea,
            self.moisture,
            self.iris_detail,
        ]
        .iter()
        .all(|x| (0.0..=1.).contains(x))
        {
            Ok(())
        } else {
            Err("complexion values must be in 0..1".into())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SurfaceSpec {
    pub skin: SkinDetail,
    pub look: Option<Complexion>,
    pub hair: Option<u32>,
    pub suit: Option<[[f32; 3]; 5]>,
    pub casual: bool,
    pub outer: bool,
    pub robe: bool,
}
impl Profile {
    pub(crate) fn surface(self) -> Option<SurfaceSpec> {
        if self.skin_detail.is_none() && self.complexion.is_none() && self.groom.is_none() {
            return None;
        }
        Some(SurfaceSpec {
            casual: self.look.is_some(),
            outer: self.look.is_some() && self.garment.is_some(),
            robe: self.look.is_some_and(|l| l.robe),
            skin: self.skin_detail.unwrap_or_default(),
            look: self.complexion,
            hair: self.groom.map(|g| g.seed),
            suit: self.base_mesh.map(|_| {
                let w = self.wardrobe;
                [
                    w.top_color.unwrap_or([0.035, 0.17, 0.20]),
                    w.yoke_color.unwrap_or([0.024, 0.042, 0.061]),
                    w.accent_color.unwrap_or([0.92, 0.46, 0.09]),
                    w.pants_color.unwrap_or([0.034, 0.059, 0.073]),
                    self.face.skin,
                ]
            }),
        })
    }
}
impl SurfaceSpec {
    pub(crate) fn bake(self) -> Result<MaterialMaps, String> {
        self.skin.bake_layers(
            self.look,
            self.hair,
            self.suit,
            self.casual,
            self.outer,
            self.robe,
        )
    }
}

/// A curved dielectric cap with a darker limbus, radial stroma and a pupil.
/// Both eyes sample the same pair of atlas islands. Only lighting supplies
/// highlights, so a gaze change never rotates a painted catchlight.
pub(super) fn eye(m: &mut Mesh, face: Face, side: f32) {
    let (zone, slot) = (m.zone, m.slot);
    m.zone(5);
    let eye = face.eye(side);
    m.oval(
        eye * 0.001,
        Vec3::splat(EYE * 0.001),
        [0.67, 0.65, 0.605],
        48,
        32,
    );
    let start = m.p.len() as u32;
    let segments = 80u32;
    let radii = [
        0., 1.12, 2.36, 2.49, 2.63, 2.72, 2.92, 3.2, 3.6, 4.1, 4.7, 5.4, 5.7, 6.01, 6.15, 6.48,
        6.62, 6.75,
    ];
    let iris = Vec3::from_array(face.iris);
    for (i, &r) in radii.iter().enumerate() {
        for j in 0..segments {
            let angle = TAU * (j as f32) / (segments as f32);
            let (s, c) = angle.sin_cos();
            let x = c * r - side * 0.4;
            let y = s * r + 0.65;
            let z = (EYE * EYE - x * x - y * y).sqrt();
            let sag = 1. - (r / 6.75).powi(2);
            let n = vec3(x / z + 0.034 * c * r * sag, y / z + 0.034 * s * r * sag, 1.).normalize();
            let color = match i {
                0..=3 => vec3(0.002, 0.003, 0.004),
                4 => iris * 0.26,
                5..=8 => iris * 0.75 + vec3(0.105, 0.054, 0.016),
                9..=13 => iris * (1.11 - 0.42 * s),
                14..=16 => iris * 0.115 + Vec3::splat(0.006),
                _ => iris * 0.45 + Vec3::splat(0.13),
            };
            let at = m.vertex(
                (eye + vec3(x, y, z + 0.12 + 0.37 * sag * sag)) * 0.001,
                n,
                [0.5 + c * r / 13.5, 0.5 + s * r / 13.5],
                color.min(Vec3::ONE).to_array(),
            );
            if i > 0 {
                let next = start + (i as u32) * segments + (j + 1) % segments;
                m.tri(at - segments, at, next);
                if i > 1 {
                    m.tri(at - segments, next, next - segments);
                }
            }
        }
    }
    m.chart();
    m.zone = zone;
    m.slot = slot;
}
