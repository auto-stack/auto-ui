//! Modular clothing, authored on the unscaled human rest mesh. A missing
//! choice inherits its own slot from the outfit, independently of other slots.
use super::{
    body::{armhole, grid, smooth_normals, tint, N},
    smooth, vec3, Mesh, Vec3, TAU,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Top {
    Field,
    Transit,
    Parka,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pants {
    Cargo,
    Work,
    Straight,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shoes {
    Boots,
    Trail,
}

/// Overrides for a single character. All colours are linear RGB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wardrobe {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<Top>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pants: Option<Pants>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shoes: Option<Shoes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_color: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yoke_color: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pants_color: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shoes_color: Option<Rgb>,
}
impl Wardrobe {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        for (name, color) in [
            ("top_color", self.top_color),
            ("yoke_color", self.yoke_color),
            ("accent_color", self.accent_color),
            ("pants_color", self.pants_color),
            ("shoes_color", self.shoes_color),
        ] {
            if let Some(c) = color {
                if !c.iter().all(|v| (0.0..=1.0).contains(v)) {
                    return Err(format!("wardrobe.{name} needs linear RGB in 0..=1"));
                }
            }
        }
        Ok(())
    }
}

// Multiple corners often share the same joints. Merge first, then select the
// strongest four so a split contribution cannot displace an important joint.
pub(super) fn transfer(m: &mut Mesh, i: usize, ids: [usize; 3], bary: [f32; 3]) {
    let mut sums = BTreeMap::<u16, f32>::new();
    for (j, t) in ids.into_iter().zip(bary) {
        let row = m.skin.rows[j];
        for (k, w) in row.joints.into_iter().zip(row.weights) {
            if w > 0. {
                *sums.entry(k).or_default() += t * w;
            }
        }
    }
    let mut values: Vec<_> = sums.into_iter().filter(|(_, w)| *w > 0.).collect();
    values.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total = values.iter().take(4).map(|v| v.1).sum::<f32>();
    for (k, (bone, w)) in values.into_iter().take(4).enumerate() {
        m.skin.rows[i].joints[k] = bone;
        m.skin.rows[i].weights[k] = w / total;
    }
}

// Coordinates in the base torso's sewing pattern. The first grid diagonal is
// lower-left to upper-right (body::grid); offsets are in rest millimetres.
// Evaluating on the actual triangle vertices keeps the body and all its
// layers on the same side of each joint when the profile is resized.
struct Stitch {
    col: f32,
    row: f32,
    radial: f32,
    lift: f32,
    color: Rgb,
}
impl Stitch {
    fn sew(self, m: &mut Mesh, uv: [f32; 2]) {
        let col = self.col.rem_euclid(N as f32);
        let a = self.row as usize * (N + 1) + col as usize;
        let (x, y) = (col.fract(), self.row.fract());
        let (ids, bary) = if x >= y {
            ([a, a + 1, a + N + 2], [1. - x, x - y, y])
        } else {
            ([a, a + N + 2, a + N + 1], [1. - y, x, y - x])
        };
        let (s, c) = (TAU * col / N as f32).sin_cos();
        let offset = vec3(s * self.radial, self.lift, c * self.radial) * 0.001;
        let base = ids
            .into_iter()
            .zip(bary)
            .map(|(i, w)| m.p[i] * w)
            .sum::<Vec3>();
        let id = m.vertex(base + offset, Vec3::ZERO, uv, self.color);
        transfer(m, id as usize, ids, bary);
    }
}

// Every pattern piece owns its vertices, seam normals and UV island. The
// coat uses half-step samples of the rest mesh and its exact armhole cutouts.
fn piece(
    m: &mut Mesh,
    cols: usize,
    rows: usize,
    armholes: bool,
    sample: impl Fn(f32, f32) -> Stitch,
) {
    let (start, index) = (m.p.len(), m.idx.len());
    for k in 0..=rows {
        for j in 0..=cols {
            let u = j as f32 / cols as f32;
            let v = k as f32 / rows as f32;
            sample(u, v).sew(m, [u, v]);
            if armholes && armhole(k, j, 2) {
                continue;
            }
            grid(m, start as u32, k, j, cols, false);
        }
    }
    smooth_normals(m, start, index);
    m.chart();
    if armholes {
        // Garment atlas rows 4..12 are reserved for the coat's main panel.
        // Hardware occupies the first four rows and extra cargo uses row 15.
        let pad = 2. / 2048.;
        for (i, uv) in m.uv[start..].iter_mut().enumerate() {
            let u = (i % (cols + 1)) as f32 / cols as f32;
            let v = (i / (cols + 1)) as f32 / rows as f32;
            *uv = [
                0.5 + pad + u * (0.5 - 2. * pad),
                0.625 + pad + v * (0.25 - 2. * pad),
            ];
        }
    }
}

pub(super) fn parka(m: &mut Mesh, cloth: Rgb, yoke: Rgb, accent: Rgb) {
    let shade = tint(yoke, 0.44);
    let panel = |col: f32, row: f32, stand: f32, color: Rgb| {
        let angle = col.rem_euclid(N as f32) * TAU / N as f32;
        let flare = 1. - smooth(0., 11., row);
        let ripple = (angle * 12. + row * 0.23).cos();
        // A dropped back hem, ease at the waist and a snug shoulder.
        let radial = 9. + flare * (9. + 2.2 * ripple) - 4. * smooth(15., 21., row) + stand;
        let lift = (2. + 24. * angle.cos()) * (1. - row).max(0.) + 6. * smooth(19., 22., row);
        Stitch {
            col,
            row,
            radial,
            lift,
            color,
        }
    };
    let columns = N * 2;
    piece(m, columns, 44, true, |u, v| {
        let row = (v * 44.).round() * 0.5;
        let col = (u * columns as f32).round() * 0.5;
        let base = if row >= 16. || row == 0. { yoke } else { cloth };
        let light = 0.94 + 0.06 * (u * TAU * 12. + row * 0.23).cos();
        panel(col, row, 0., tint(base, light))
    });
    m.region(
        "parka_shell",
        &[
            "pelvis",
            "spine",
            "chest",
            "neck",
            "left_clavicle",
            "right_clavicle",
            "left_upper_arm",
            "right_upper_arm",
        ],
    );

    // A shaped storm flap with a narrow contrasting welt around the chest
    // and back. Stop before the side openings where the sleeves join.
    piece(m, columns, 8, false, |u, v| {
        let low = 13.96 + 1.18 * (TAU * u).sin().abs();
        let row = low + (16. - low) * v;
        let color = if v < 0.1 {
            shade
        } else if v < 0.30 {
            accent
        } else {
            yoke
        };
        panel(u * N as f32, row, 2.6 + 2.4 * (1. - v), color)
    });
    // Rolled stand collar. The front dips below the chin, with a taller
    // padded back and a return into the neckline.
    let collar = [
        (21.5, 6., 7., 0., yoke),
        (21.85, 14., 14., 5., yoke),
        (22.25, 22., 30., 17., yoke),
        (22.32, 22., 49., 31., yoke),
        (22.42, 20., 54., 34., accent),
        (22.54, 16., 56., 35., accent),
        (22.72, 10., 56., 35., shade),
        (22.95, 5., 48., 30., shade),
        (23.32, 3., 7., 2., shade),
    ];
    piece(m, columns, collar.len() - 1, false, |u, v| {
        let (row, radial, height, dip, color) =
            collar[(v * (collar.len() - 1) as f32).round() as usize];
        Stitch {
            col: u * N as f32,
            row,
            radial,
            lift: height - dip * (TAU * u).cos(),
            color,
        }
    });
    m.region(
        "parka_yoke",
        &[
            "spine",
            "chest",
            "neck",
            "left_clavicle",
            "right_clavicle",
            "left_upper_arm",
            "right_upper_arm",
        ],
    );

    // Centre zip, edge binding and three horizontal toggle closures.
    piece(m, 8, 44, false, |u, v| {
        let x = 2. * u - 1.;
        let color = if x == 0. {
            accent
        } else if x.abs() >= 0.75 {
            shade
        } else {
            yoke
        };
        panel(0.70 * x, 22. * v, 8.5 - 1.8 * x.abs(), color)
    });
    for row in [11.65, 12.87, 14.03] {
        piece(m, 16, 4, false, |u, v| {
            let x = 2. * u - 1.;
            let w = 1. - (2. * v - 1.).powi(2);
            let c = if x.abs() > 0.73 {
                yoke
            } else if x.abs() < 0.49 {
                accent
            } else {
                shade
            };
            panel(
                x * (1.76 + 0.11 * w),
                row + (v - 0.5) * 0.41,
                11. + 3. * w - 1.2 * x * x,
                c,
            )
        });
    }
    m.region("parka_fastening", &["pelvis", "spine", "chest", "neck"]);

    for (side, sign) in [("left", 1.), ("right", -1.)] {
        // The welt pockets and vertical seams follow the waist during bends.
        piece(m, 6, 14, false, |u, v| {
            let x = 2. * u - 1.;
            let col = sign * (5.72 - 1.95 * v) + x * 0.48;
            let color = if v == 0. || v == 1. {
                accent
            } else if x.abs() < 0.3 {
                shade
            } else {
                yoke
            };
            panel(col, 8.5 + 3.56 * v, 4.8 - 2.5 * x * x, color)
        });
        piece(m, 4, 28, false, |u, v| {
            let col = sign * (7.42 - 1.18 * v) + (u - 0.5) * 0.21;
            panel(
                col,
                14. * v,
                2.8,
                if u == 0.5 { cloth } else { tint(cloth, 0.53) },
            )
        });
        m.region(
            &format!("{side}_parka_pocket"),
            &[
                "pelvis",
                "spine",
                "chest",
                "left_clavicle",
                "right_clavicle",
                "left_upper_arm",
                "right_upper_arm",
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::{body, motion, Outfit, Profile};
    use super::*;

    fn dress(outfit: Outfit, wardrobe: Wardrobe) -> Mesh {
        let profile = Profile {
            outfit,
            wardrobe,
            ..Profile::default()
        };
        let mut mesh = Mesh::new(&motion::joints(profile.face));
        body::build(&mut mesh, profile);
        mesh
    }
    fn part(mesh: &Mesh, name: &str) -> std::ops::Range<usize> {
        let r = mesh.regions.iter().find(|r| r.name == name).unwrap();
        r.first..r.first + r.count
    }

    #[test]
    fn sparse_overrides_and_original_outfits() {
        let w: Wardrobe = serde_json::from_str(r#"{"shoes":"trail"}"#).unwrap();
        assert_eq!(w.shoes, Some(Shoes::Trail));
        assert_eq!(serde_json::to_string(&w).unwrap(), r#"{"shoes":"trail"}"#);
        assert!(serde_json::from_str::<Wardrobe>(r#"{"coat":"parka"}"#).is_err());
        assert!(Wardrobe {
            top_color: Some([1.1; 3]),
            ..w
        }
        .validate()
        .is_err());
        for (outfit, top, pants) in [
            (Outfit::Field, Top::Field, Pants::Cargo),
            (Outfit::Transit, Top::Transit, Pants::Work),
        ] {
            let a = dress(outfit, Default::default());
            let b = dress(
                outfit,
                Wardrobe {
                    top: Some(top),
                    pants: Some(pants),
                    shoes: Some(Shoes::Boots),
                    ..Default::default()
                },
            );
            assert!(a.idx == b.idx && a.p == b.p && a.uv == b.uv && a.rgb == b.rgb);
            assert!(a.regions == b.regions && a.skin.rows == b.skin.rows);
        }
    }

    #[test]
    fn swapping_trousers_preserves_coat_and_shoes() {
        let w = Wardrobe {
            top: Some(Top::Parka),
            shoes: Some(Shoes::Trail),
            ..Default::default()
        };
        for outfit in [Outfit::Transit, Outfit::Field] {
            let cargo = dress(
                outfit,
                Wardrobe {
                    pants: Some(Pants::Cargo),
                    ..w
                },
            );
            let straight = dress(
                outfit,
                Wardrobe {
                    pants: Some(Pants::Straight),
                    ..w
                },
            );
            assert!(cargo.regions.iter().any(|r| r.name == "left_cargo"));
            assert!(!straight.regions.iter().any(|r| r.name == "left_kneepad"));
            for name in ["parka_shell", "parka_fastening", "left_boot", "right_boot"] {
                let a = part(&cargo, name);
                let b = part(&straight, name);
                assert!(cargo.p[a.clone()] == straight.p[b.clone()]);
                assert!(cargo.rgb[a.clone()] == straight.rgb[b.clone()]);
                assert!(cargo.uv[a.clone()] == straight.uv[b.clone()]);
                assert!(cargo.skin.rows[a] == straight.skin.rows[b]);
            }
        }
    }

    #[test]
    fn parka_inherits_interpolated_skin_and_owns_its_faces() {
        let mut m = dress(
            Outfit::Field,
            Wardrobe {
                top: Some(Top::Parka),
                ..Default::default()
            },
        );
        // Halfway between torso stations 12 and 13 at the centre front.
        let start = part(&m, "parka_shell").start;
        let i = start + 25 * (2 * N + 1);
        let (a, b) = (12 * (N + 1), 13 * (N + 1));
        let expected = (m.p[a] + m.p[b]) * 0.5 + Vec3::Z * 0.009;
        assert!(m.p[i].abs_diff_eq(expected, 1e-6));
        let chest = |j: usize| {
            let row = m.skin.rows[j];
            row.joints
                .into_iter()
                .zip(row.weights)
                .filter(|&(joint, _)| joint == m.lookup["chest"])
                .map(|(_, w)| w)
                .sum::<f32>()
        };
        assert!(chest(i) > 0. && (chest(i) - 0.5 * (chest(a) + chest(b))).abs() < 1e-6);
        m.compact();
        let start = part(&m, "parka_shell").start;
        for tri in m.idx.chunks_exact(3).filter(|t| t[0] as usize >= start) {
            assert!(tri.iter().all(|&j| j as usize >= start));
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|j| m.p[j as usize]);
            assert!((b - a).cross(c - a).length_squared() > 0.);
        }
        for i in start..m.p.len() {
            assert!(m.n[i].is_normalized());
            assert!(m.uv[i].iter().all(|&v| v > 0.5 && v < 1.));
            assert!((m.skin.rows[i].weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
        }
    }
}
