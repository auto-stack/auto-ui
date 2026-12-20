//! A fixed-topology suited character. Profiles change dimensions, never vertex order.
//! Outfits append detail *after* the shared body. This is not an anatomy solver.
use super::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outfit {
    #[default]
    Survey,
    Rescue,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Body {
    pub height: f32,
    pub shoulders: f32,
    pub arm_length: f32,
    pub leg_fraction: f32,
    pub depth: f32,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            height: 1.8,
            shoulders: 1.,
            arm_length: 1.,
            leg_fraction: 0.51,
            depth: 1.,
        }
    }
}

impl Body {
    fn validate(self) -> Result<(), String> {
        for (key, x, low, high) in [
            ("height", self.height, 1.5, 2.1),
            ("shoulders", self.shoulders, 0.85, 1.15),
            ("arm_length", self.arm_length, 0.85, 1.15),
            ("leg_fraction", self.leg_fraction, 0.46, 0.55),
            ("depth", self.depth, 0.85, 1.2),
        ] {
            if !(low..=high).contains(&x) {
                return Err(format!("body.{key} must be in {low}..={high}"));
            }
        }
        Ok(())
    }

    // Piecewise rest-space map around the shoulder pivots and pelvis. The same
    // mapping is used for garment details and joint locations. Return the local
    // diagonal Jacobian as well, so normals use its inverse transpose.
    fn warp(self, p: Vec3) -> (Vec3, Vec3) {
        let scale = self.height / 1.8;
        let shoulder = p.x.clamp(-0.18, 0.18);
        let hip = p.y.min(0.918);
        let leg = self.leg_fraction / 0.51;
        let upper = (1. - self.leg_fraction) / 0.49;
        let pos = vec3(
            shoulder * self.shoulders + (p.x - shoulder) * self.arm_length,
            hip * leg + (p.y - hip) * upper,
            p.z * self.depth,
        );
        let jac = vec3(
            if p.x.abs() <= 0.18 {
                self.shoulders
            } else {
                self.arm_length
            },
            if p.y <= 0.918 { leg } else { upper },
            self.depth,
        );
        (pos * scale, jac * scale)
    }
}

impl Figure {
    pub(super) fn style(
        &mut self,
        body: Body,
        outfit: Outfit,
    ) -> Result<BTreeMap<String, [f32; 3]>, String> {
        body.validate()?;
        let bounds = super::super::binding::bounds(&self.positions)?;
        let base =
            super::super::templates::generate(BodyPlan::Humanoid, bounds, &Default::default())?;
        let joints = base
            .sample("", 0.)?
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                (
                    base.bone_name(i).unwrap().to_owned(),
                    body.warp(m.w_axis.truncate()).0.to_array(),
                )
            })
            .collect();
        let rescue = matches!(outfit, Outfit::Rescue);
        let accent = if rescue {
            [0.96, 0.135, 0.043]
        } else {
            [0.025, 0.58, 0.55]
        };
        let shell = if rescue {
            [0.825, 0.78, 0.64]
        } else {
            [0.75, 0.86, 0.89]
        };
        for c in &mut self.colors {
            let src = [c[0], c[1], c[2]];
            let rgb = if src == ORANGE {
                accent
            } else if src == WHITE {
                shell
            } else if src == SLATE && rescue {
                [0.32, 0.095, 0.058]
            } else if src == NAVY && !rescue {
                [0.025, 0.059, 0.09]
            } else {
                continue;
            };
            c[..3].copy_from_slice(&rgb);
        }

        // Both uniforms share the same base layout. Add solid trim, recessed
        // instrument panel, shoulder seams and glove reinforcements.
        self.pad([0, 1290, 137], [127, 48, 9], BLACK);
        self.pad([-28, 1290, 142], [49, 23, 4], ICE);
        for x in [12, 27, 42] {
            self.pad([x, 1290, 142], [7, 18, 4], shell);
        }
        for s in [-1, 1] {
            self.pad([128 * s, 1260, 141], [11, 88, 8], NAVY);
            self.pad([128 * s, 1282, 146], [10, 16, 4], shell);
            self.pad([110 * s, 1343, 146], [22, 15, 5], BLACK);
        }
        self.region("visor_panel", &["chest"]);
        for s in [-1, 1] {
            let side = if s == 1 { "left" } else { "right" };
            let arm = format!("{side}_upper_arm");
            for x in [319, 337] {
                self.oval([x * s, 1368, 0], [39, 150, 169], shell);
            }
            self.region(&format!("{side}_safety_bands"), &[&arm]);
            self.pad([s * 781, 1372, 54], [69, 42, 11], accent);
            for x in [759, 774, 789, 804] {
                self.pad([s * x, 1371, 62], [9, 32, 6], SLATE);
            }
            self.region(&format!("{side}_glove_trim"), &[&format!("{side}_hand")]);
        }
        if rescue {
            // Two back-mounted breathing canisters and a broad high-visibility yoke.
            for s in [-1, 1] {
                self.loft(
                    1,
                    &[
                        [s * 97, 1076, -164, 29, 25],
                        [s * 97, 1100, -164, 48, 45],
                        [s * 97, 1372, -164, 48, 45],
                        [s * 97, 1390, -164, 23, 21],
                    ],
                    shell,
                );
                for y in [1130, 1345] {
                    self.pad([s * 97, y, -164], [100, 18, 95], BLACK);
                }
                self.pad([81 * s, 1278, 141], [21, 165, 8], GOLD);
                self.pad([81 * s, 1232, 147], [22, 19, 4], WHITE);
            }
            self.region("rescue_pack", &["chest"]);
        } else {
            self.pad([0, 1447, -139], [177, 74, 68], NAVY);
            for x in [-57, -19, 19, 57] {
                self.pad([x, 1453, -175], [18, 36, 7], accent);
            }
            self.pad([0, 1415, -139], [214, 16, 81], shell);
            self.region("survey_pack", &["chest"]);
        }
        for (position, normal) in self.positions.iter_mut().zip(&mut self.normals) {
            let (p, scale) = body.warp((*position).into());
            *position = p.to_array();
            *normal = (Vec3::from_array(*normal) / scale).normalize().to_array();
        }
        self.atlas()?;
        Ok(joints)
    }

    /// Fixed cells in source vertex order. Every authored connected chart
    /// already has local UVs. Preserve intentional seams, including hard caps.
    /// Appending equipment never repacks the existing body.
    fn atlas(&mut self) -> Result<(), String> {
        fn root(map: &mut [usize], mut i: usize) -> usize {
            while map[i] != i {
                map[i] = map[map[i]];
                i = map[i];
            }
            i
        }
        let mut parents: Vec<_> = (0..self.uv.len()).collect();
        for tri in self.indices.chunks_exact(3) {
            let head = root(&mut parents, tri[0] as usize);
            for i in &tri[1..] {
                let other = root(&mut parents, *i as usize);
                parents[other] = head;
            }
        }
        let mut charts = BTreeMap::new();
        const SIDE: usize = 32;
        for (i, uv) in self.uv.iter_mut().enumerate() {
            let next = charts.len();
            let cell = *charts.entry(root(&mut parents, i)).or_insert(next);
            if cell >= SIDE * SIDE {
                return Err("technician UV atlas is full".into());
            }
            let origin = Vec2::new((cell % SIDE) as f32, (cell / SIDE) as f32);
            // Four texels of padding per border at 2K.
            *uv = ((origin + 0.0625 + Vec2::from_array(*uv) * 0.875) / SIDE as f32).to_array();
        }
        Ok(())
    }
}
