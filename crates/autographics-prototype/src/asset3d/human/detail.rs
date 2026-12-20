//! Seeded skin modulation atlas. Vertex colors hold the person's base pigment.
//! Only the main head chart receives dermal detail. HM08 uses the left half for fabric.
use crate::render3d::{MaterialImage, MaterialMaps};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkinDetail {
    pub size: u32,
    pub seed: u32,
    pub pores: f32,
    pub freckles: f32,
    pub blush: f32,
    pub roughness: f32,
    pub scatter: f32,
}
impl Default for SkinDetail {
    fn default() -> Self {
        Self {
            size: 2048,
            seed: 17,
            pores: 0.55,
            freckles: 0.34,
            blush: 0.48,
            roughness: 0.78,
            scatter: 0.6,
        }
    }
}

fn hash(seed: u32, x: i32, y: i32) -> f32 {
    let mut v = seed ^ (x as u32).wrapping_mul(0x9e3779b1) ^ (y as u32).wrapping_mul(0x85ebca77);
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    ((v ^ (v >> 16)) >> 8) as f32 / 16777216.
}
fn noise(seed: u32, x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let u = super::smooth(0., 1., x - i as f32);
    let v = super::smooth(0., 1., y - j as f32);
    let line = |j| hash(seed, i, j) * (1. - u) + hash(seed, i + 1, j) * u;
    line(j) * (1. - v) + line(j + 1) * v
}
fn unit(v: f32) -> u8 {
    (255. * v.clamp(0., 1.) + 0.5) as u8
}
impl SkinDetail {
    pub fn validate(self) -> Result<(), String> {
        if !matches!(self.size, 512 | 1024 | 2048 | 4096)
            || ![
                self.pores,
                self.freckles,
                self.blush,
                self.roughness,
                self.scatter,
            ]
            .iter()
            .all(|v| (0.0..=1.).contains(v))
        {
            return Err("skin_detail requires size 512/1024/2048/4096 and values in 0..1".into());
        }
        Ok(())
    }
    pub fn bake(self) -> Result<MaterialMaps, String> {
        self.bake_layers(None, None, None, false, false, false)
    }
    pub(super) fn bake_layers(
        self,
        look: Option<super::complexion::Complexion>,
        hair: Option<u32>,
        suit: Option<[[f32; 3]; 5]>,
        casual: bool,
        outer: bool,
        robe: bool,
    ) -> Result<MaterialMaps, String> {
        self.validate()?;
        let n = self.size as usize;
        let mut albedo = vec![255; n * n * 4];
        let mut normal = [128, 128, 255, 255].repeat(n * n);
        let mut orm = [255, 255, 0, 0].repeat(n * n);
        let seed = self.seed;
        let pad = 2. / 2048.;
        let columns: Vec<_> = (n / 2..n)
            .map(|col| {
                let u = ((col as f32 + 0.5) / n as f32 - 0.5 - pad) / (0.5 - 2. * pad);
                let a = u * TAU - PI;
                let (s, c) = (a - 0.62 * a.sin()).sin_cos();
                (75. * s, super::smooth(0.0, 0.65, c))
            })
            .collect();
        for row in 0..(n * 3 / 10) {
            let v = ((row as f32 + 0.5) / n as f32 - pad) / (0.30 - 2. * pad);
            let y = super::Face::chart_y(v.clamp(0., 1.));
            for (j, &(x, mask)) in columns.iter().enumerate() {
                if mask == 0. {
                    continue;
                }
                let k = (row * n + n / 2 + j) * 4;
                let falloff = |cx: f32, cy: f32, rx: f32, ry: f32| {
                    (-((x.abs() - cx) / rx).powi(2) - ((y - cy) / ry).powi(2)).exp()
                };
                let cheek = falloff(42., 1646., 24., 22.);
                let nose = falloff(0., 1641., 14., 32.);
                let oil = nose + 0.7 * falloff(0., 1706., 42., 21.);
                let broad = noise(seed, x / 7., y / 7.);
                let grain = noise(seed ^ 31, x / 1.1, y / 1.1);
                // Jittered spots in millimetres, stable when rebaking at a different size.
                let (ix, iy) = ((x / 3.).floor() as i32, (y / 3.).floor() as i32);
                let radius = hash(seed ^ 13, ix, iy);
                let dx = x - 3. * ix as f32 - 0.8 - 1.4 * hash(seed ^ 19, ix, iy);
                let dy = y - 3. * iy as f32 - 0.8 - 1.4 * hash(seed ^ 41, ix, iy);
                let spot = (1. - super::smooth(0., 0.13 + 0.49 * radius, dx * dx + dy * dy))
                    * super::smooth(0.49, 0.94, radius)
                    * self.freckles
                    * (cheek + 0.7 * nose);
                let pore = |a, b| noise(seed ^ 71, a, b);
                let (u, v) = (x * 3.2, y * 3.2);
                let depth = pore(u, v);
                let strength = mask * self.pores * (0.62 + 0.38 * oil);
                let bump = glam::vec3(
                    (pore(u + 0.4, v) - depth) * strength,
                    (pore(u, v + 0.4) - depth) * strength,
                    1.,
                )
                .normalize();
                let blush = self.blush * (cheek + nose * 0.55) * (0.65 + 0.6 * broad);
                let pigment = 0.022 * broad + 0.021 * grain + 0.055 * depth * self.pores;
                let tint = |s, b| unit(1. - mask * (pigment + spot * s + blush * b));
                albedo[k..k + 4].copy_from_slice(&[
                    tint(0.35, 0.02),
                    tint(0.48, 0.125),
                    tint(0.53, 0.11),
                    255,
                ]);
                normal[k..k + 4].copy_from_slice(&[
                    unit(0.5 + 0.5 * bump.x),
                    unit(0.5 + 0.5 * bump.y),
                    unit(0.5 + 0.5 * bump.z),
                    255,
                ]);
                let rough = self.roughness - 0.21 * oil
                    + 0.11 * (grain - 0.5)
                    + strength * (depth - 0.5) * 0.25;
                orm[k..k + 4].copy_from_slice(&[
                    unit(1. - strength * depth * 0.1),
                    unit(1. + mask * (rough - 1.)),
                    0,
                    unit(mask * self.scatter * (0.6 + 0.4 * cheek)),
                ]);
                if let Some(c) = look {
                    // Non-metal human materials reserve B for thin-region
                    // transmission. G and A are roughness and diffusion.
                    let thin =
                        0.08 + 0.7 * nose + 0.38 * cheek + 0.74 * falloff(33., 1671., 18., 8.);
                    orm[k + 2] = unit(mask * thin * c.transmission);
                    orm[k + 3] = unit(c.diffusion * mask * (0.76 + 0.24 * cheek));
                }
            }
        }
        if let Some(c) = look {
            for row in n * 42 / 100..(n * 46).div_ceil(100) {
                for j in n / 2..n {
                    let k = (row * n + j) * 4;
                    let u = (j as f32 + 0.5) / n as f32;
                    if u < 0.7 {
                        let iris = u >= 0.60;
                        let x = ((u - if iris { 0.6 } else { 0.5 }) - pad) / (0.10 - 2. * pad);
                        let y = ((row as f32 + 0.5) / n as f32 - 0.42 - pad) / (0.04 - 2. * pad);
                        if iris {
                            let (a, b) = (x - 0.5, y - 0.5);
                            let r = 2. * a.hypot(b);
                            let angle = b.atan2(a);
                            let fiber = (angle * 83. + 4. * r + (11. * angle).sin()).sin();
                            let cloud =
                                noise(seed ^ 87, angle.cos() * 31., angle.sin() * 31. + r * 3.);
                            let m = unit(
                                1. - c.iris_detail
                                    * (0.19 + fiber * 0.09 + 0.20 * (cloud - 0.5))
                                    * super::smooth(0.31, 0.47, r),
                            );
                            albedo[k..k + 3].fill(m);
                        }
                        orm[k + 1] = unit(0.42 - 0.245 * c.cornea);
                        orm[k + 3] = unit(c.cornea);
                    } else {
                        orm[k + 1] = unit(0.88 - 0.57 * c.moisture);
                        orm[k + 3] = unit(c.moisture);
                    }
                }
            }
        }
        if let Some(h) = hair {
            for row in n * 46 / 100..n / 2 {
                let v = (((row as f32 + 0.5) / n as f32 - 0.46 - pad) / (0.04 - 2. * pad))
                    .clamp(0., 1.);
                for col in n / 2..n {
                    let k = (row * n + col) * 4;
                    let u = ((col as f32 + 0.5) / n as f32 - 0.5 - pad) / (0.5 - 2. * pad);
                    let x = u * 136. + 0.65 * (6. * v + 11. * u).sin();
                    let strand = noise(h, x, 0.);
                    let wisps = noise(h ^ 93, x * 2.7, 2. * v);
                    let edge = (u - 0.5).abs() * 2.;
                    let width =
                        0.82 - 0.48 * v.powi(5) + 0.42 * (strand - 0.4) + 0.33 * (wisps - 0.5);
                    let coverage = 1. - super::smooth(width - 0.04, width + 0.04, edge);
                    let value = unit(0.63 + 0.24 * strand + 0.11 * wisps + 0.08 * v);
                    albedo[k..k + 4].copy_from_slice(&[value, value, value, unit(coverage)]);
                    let side = (strand - 0.5) * 0.44;
                    normal[k..k + 4].copy_from_slice(&[
                        unit(0.5 + 0.5 * side),
                        128,
                        unit(0.5 + 0.5 * (1. - side * side).sqrt()),
                        255,
                    ]);
                    orm[k + 1] = unit(0.66 + 0.2 * wisps);
                    orm[k + 3] = unit(strand);
                }
            }
        }
        if let Some(colors) = suit {
            super::base::suit::bake(colors, n, &mut albedo, &mut normal, &mut orm, casual);
        }
        if outer {
            super::base::garment::bake_textile(n, &mut albedo, &mut normal, &mut orm);
        }
        if robe {
            super::robe::brocade(n, &mut albedo, &mut normal, &mut orm);
        }
        let admit = |pixels, srgb| {
            MaterialImage::admit(self.size, self.size, pixels, srgb)
                .map(Some)
                .map_err(|e| e.to_string())
        };
        Ok(MaterialMaps {
            albedo: admit(albedo, true)?,
            normal: admit(normal, false)?,
            roughness: admit(orm, false)?,
            ao_in_roughness_r: true,
            ..Default::default()
        })
    }
}
