//! Unrigged samples in millimetres. Body and equipment regions are recorded
//! while building the mesh, before vertex ranges are lost in batching.
mod technician;
use super::binding::{BindingHints, Region};
use super::{geometry::Geometry, templates::BodyPlan};
use crate::assets::{MeshData, ModelData};
use glam::{vec3, Quat, Vec3};
use sha2::{Digest, Sha256};
use std::f32::consts::TAU;
pub use technician::{Body, Outfit};

type Point = [i32; 3];
type Rgb = [f32; 3];
const BLACK: Rgb = [0.014, 0.021, 0.032];
const NAVY: Rgb = [0.038, 0.078, 0.119];
const SLATE: Rgb = [0.109, 0.168, 0.198];
const WHITE: Rgb = [0.78, 0.81, 0.74];
const ICE: Rgb = [0.16, 0.87, 0.91];
const TEAL: Rgb = [0.018, 0.39, 0.38];
const ORANGE: Rgb = [0.95, 0.205, 0.022];
const GOLD: Rgb = [1.0, 0.60, 0.045];
const GLASS: Rgb = [0.015, 0.095, 0.142];
const BOX: usize = 0;
const BEVEL: usize = 1;
const BALL: usize = 2;

fn v(p: Point) -> Vec3 {
    Vec3::from_array(p.map(|a| a as f32))
}

struct Figure {
    regions: Vec<Region>,
    shapes: [MeshData; 3],
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

pub fn build(plan: BodyPlan) -> Result<ModelData, String> {
    Ok(assemble(plan, None)?.0)
}

pub(super) fn assemble(
    plan: BodyPlan,
    profile: Option<(Body, Outfit)>,
) -> Result<(ModelData, Option<BindingHints>), String> {
    let primitive = |g: Geometry| Ok::<_, String>(g.build()?.meshes.remove(0));
    let mut f = Figure {
        regions: vec![],
        shapes: [
            primitive(Geometry::Box {})?,
            primitive(Geometry::Bevel {
                radius: 0.18,
                segments: 1,
            })?,
            primitive(Geometry::Sphere { segments: 16 })?,
        ],
        positions: vec![],
        normals: vec![],
        colors: vec![],
        uv: vec![],
        indices: vec![],
    };
    let name = match plan {
        BodyPlan::Human => {
            let built = super::human::build(Default::default())?;
            return Ok((built.model, Some(built.hints)));
        }
        BodyPlan::Humanoid => {
            f.technician();
            "technician"
        }
        BodyPlan::Quadruped => {
            f.rescue_dog();
            "rescue_dog"
        }
        BodyPlan::Vehicle => {
            f.rover();
            "rover"
        }
    };
    let landmarks = if let Some((body, outfit)) = profile {
        f.style(body, outfit)?
    } else {
        Default::default()
    };
    let hints = (!f.regions.is_empty()).then_some(BindingHints {
        plan,
        regions: f.regions,
        landmarks,
    });
    // Keep the neutral white material and identity transform of the unit box.
    let [mut mesh, _, _] = f.shapes;
    mesh.name = name.into();
    mesh.material.name = name.into();
    mesh.material.roughness = 0.52;
    mesh.positions = f.positions;
    mesh.normals = f.normals;
    mesh.indices = f.indices;
    let visual = mesh.visual.as_mut().ok_or("missing primitive UV layout")?;
    visual.uv = f.uv;
    visual.vertex_colors = Some(f.colors);
    let mut sha = Sha256::new();
    sha.update(b"age3d.figure.v1");
    sha.update(name.as_bytes());
    for x in mesh
        .positions
        .iter()
        .flatten()
        .chain(mesh.normals.iter().flatten())
        .chain(visual.uv.iter().flatten())
        .chain(visual.vertex_colors.iter().flatten().flatten())
    {
        sha.update(x.to_le_bytes());
    }
    for i in &mesh.indices {
        sha.update(i.to_le_bytes());
    }
    Ok((
        ModelData {
            source_sha256: format!("{:x}", sha.finalize()),
            meshes: vec![mesh],
        },
        hints,
    ))
}

impl Figure {
    fn vertex(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], [r, g, b]: Rgb) {
        self.positions.push((p / 1000.).to_array());
        self.normals.push(n.to_array());
        self.uv.push(uv);
        self.colors.push([r, g, b, 1.]);
    }

    fn part(&mut self, kind: usize, p: Vec3, size: Vec3, rot: Quat, rgb: Rgb) {
        let base = self.positions.len() as u32;
        let shape = &self.shapes[kind];
        let uv = &shape.visual.as_ref().unwrap().uv;
        for (i, &point) in shape.positions.iter().enumerate() {
            let n = (Vec3::from_array(shape.normals[i]) / size).normalize();
            self.positions
                .push(((p + rot * (Vec3::from_array(point) * size)) / 1000.).to_array());
            self.normals.push((rot * n).to_array());
            self.uv.push(uv[i]);
            self.colors.push([rgb[0], rgb[1], rgb[2], 1.]);
        }
        self.indices.extend(shape.indices.iter().map(|i| base + i));
    }

    fn pad(&mut self, p: Point, size: Point, rgb: Rgb) {
        self.part(BEVEL, v(p), v(size), Quat::IDENTITY, rgb);
    }
    fn oval(&mut self, p: Point, size: Point, rgb: Rgb) {
        self.part(BALL, v(p), v(size), Quat::IDENTITY, rgb);
    }
    fn bar(&mut self, a: Point, b: Point, width: i32, rgb: Rgb) {
        let (a, b, w) = (v(a), v(b), width as f32);
        let q = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize());
        self.part(BOX, (a + b) * 0.5, vec3(w, a.distance(b), w), q, rgb);
    }

    // Connected elliptical sections [x,y,z,r1,r2]. Axis X uses YZ radii,
    // Y uses XZ, Z uses XY. Mirrored limbs keep outward-facing triangles.
    fn loft(&mut self, axis: usize, rings: &[[i32; 5]], rgb: Rgb) {
        const N: u32 = 24;
        let last = rings.len() - 1;
        let (u, mut w) = [
            (Vec3::Y, Vec3::Z),
            (Vec3::X, Vec3::NEG_Z),
            (Vec3::X, Vec3::Y),
        ][axis];
        if rings[0][axis] > rings[last][axis] {
            w = -w;
        }
        let circle = |i: u32| (TAU * (i % N) as f32 / N as f32).sin_cos();
        let point = |k: usize, s: f32, c: f32| {
            let [x, y, z, a, b] = rings[k];
            v([x, y, z]) + u * (a as f32 * c) + w * (b as f32 * s)
        };
        for k in 0..=last {
            for j in 0..=N {
                let (s, c) = circle(j);
                let p = point(k, s, c);
                let prev = point(k.saturating_sub(1), s, c);
                let next = point((k + 1).min(last), s, c);
                let along = (p - prev).normalize_or_zero() + (next - p).normalize_or_zero();
                let around = w * (rings[k][4] as f32 * c) - u * (rings[k][3] as f32 * s);
                let a = self.positions.len() as u32;
                self.vertex(
                    p,
                    around.cross(along).normalize(),
                    [j as f32 / N as f32, k as f32 / last as f32],
                    rgb,
                );
                if k < last && j < N {
                    let b = a + N + 1;
                    self.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
                }
            }
        }
        // Hard caps get their own planar UVs and normals.
        for k in [0, last] {
            let n = u.cross(w) * if k == 0 { -1. } else { 1. };
            let center = self.positions.len() as u32;
            self.vertex(point(k, 0., 0.), n, [0.5; 2], rgb);
            for i in 0..N {
                let (s, c) = circle(i);
                self.vertex(point(k, s, c), n, [0.5 + 0.5 * c, 0.5 + 0.5 * s], rgb);
                let (a, b) = (center + 1 + i, center + 1 + (i + 1) % N);
                self.indices.extend(if k == 0 {
                    [center, b, a]
                } else {
                    [center, a, b]
                });
            }
        }
    }

    fn region(&mut self, name: &str, bones: &[&str]) {
        let first = self.regions.last().map_or(0, |r| r.first + r.count);
        self.regions.push(Region {
            name: name.into(),
            first,
            count: self.positions.len() - first,
            bones: bones.iter().map(|s| s.to_string()).collect(),
        });
    }
    fn technician(&mut self) {
        // Pressure suit, segmented chest guard, service pack, neck seal and visor.
        self.loft(
            1,
            &[
                [0, 832, 0, 142, 88],
                [0, 916, 0, 182, 125],
                [0, 1020, 0, 163, 103],
                [0, 1110, 0, 143, 104],
                [0, 1250, 0, 180, 121],
                [0, 1368, 0, 205, 106],
                [0, 1421, 0, 169, 89],
                [0, 1460, 0, 73, 72],
            ],
            NAVY,
        );
        self.region("torso", &["pelvis", "spine", "chest"]);
        self.pad([0, 1253, -128], [240, 309, 82], SLATE);
        self.pad([0, 1264, -160], [192, 235, 30], ORANGE);
        self.pad([0, 1280, 99], [298, 172, 72], ORANGE);
        self.pad([0, 1231, 136], [220, 37, 9], BLACK);
        self.pad([0, 1231, 142], [136, 10, 5], ICE);
        self.region("chest_pack", &["chest"]);
        self.pad([0, 996, 0], [346, 81, 217], BLACK);
        self.region("belt", &["pelvis"]);
        self.pad([0, 996, 116], [91, 54, 28], GOLD);
        self.region("belt_buckle", &["pelvis"]);
        self.loft(
            1,
            &[
                [0, 1420, 0, 99, 90],
                [0, 1480, 0, 109, 99],
                [0, 1560, 0, 81, 77],
            ],
            BLACK,
        );
        self.region("neck_seal", &["chest", "neck", "head"]);
        self.oval([0, 1660, 0], [245, 280, 253], WHITE);
        self.oval([0, 1664, 53], [249, 179, 202], BLACK);
        self.oval([0, 1668, 68], [235, 139, 191], GLASS);
        self.pad([0, 1683, 161], [106, 9, 9], ICE);
        self.pad([0, 1571, 98], [131, 62, 53], SLATE);
        self.region("helmet", &["head"]);
        for s in [-1, 1] {
            let side = if s == 1 { "left" } else { "right" };
            let name = |label: &str| format!("{side}_{label}");
            self.pad([128 * s, 1642, 0], [41, 129, 92], ORANGE);
            self.pad([146 * s, 1642, 0], [16, 66, 53], BLACK);
            self.region(&name("earpiece"), &["head"]);
            self.pad([110 * s, 1352, 122], [35, 75, 41], WHITE);
            self.region(&name("strap"), &["chest"]);
            self.pad([123 * s, 978, 86], [82, 109, 64], SLATE);
            self.region(&name("pouch"), &["pelvis"]);
            let x = 99 * s;
            // Knees at 513, elbows at 477. Extra rings straddle each hinge.
            self.loft(
                1,
                &[
                    [x, 71, -35, 56, 60],
                    [x, 169, -28, 61, 68],
                    [x, 289, -19, 72, 85],
                    [x, 391, -5, 68, 76],
                    [x, 455, 6, 59, 65],
                    [x, 488, 11, 62, 66],
                    [x, 513, 14, 66, 69],
                    [x, 538, 13, 66, 71],
                    [x, 578, 10, 68, 75],
                    [x, 682, 6, 85, 95],
                    [x, 814, 0, 94, 109],
                    [x, 924, 0, 87, 94],
                ],
                SLATE,
            );
            self.region(
                &name("trouser"),
                &["pelvis", &name("thigh"), &name("shin"), &name("foot")],
            );
            self.pad([x, 512, 74], [117, 126, 51], BLACK);
            self.pad([x, 526, 98], [99, 81, 24], WHITE);
            self.region(&name("knee_plate"), &[&name("shin")]);
            self.pad([169 * s, 749, 5], [58, 158, 128], NAVY);
            self.pad([195 * s, 792, 5], [13, 39, 109], ORANGE);
            self.region(&name("leg_pouch"), &[&name("thigh")]);
            self.pad([x, 304, 48], [119, 161, 45], NAVY);
            self.pad([x, 341, 71], [105, 22, 6], GOLD);
            self.region(&name("greave"), &[&name("shin")]);
            self.pad([x, 137, -33], [146, 160, 156], BLACK);
            self.region(&name("boot_cuff"), &[&name("shin"), &name("foot")]);
            self.pad([x, 68, 38], [155, 96, 274], NAVY);
            self.pad([x, 17, 39], [158, 34, 272], BLACK);
            self.pad([x, 67, 128], [155, 81, 91], SLATE);
            self.region(&name("boot"), &[&name("foot")]);
            self.loft(
                0,
                &[
                    [123 * s, 1368, 0, 68, 73],
                    [200 * s, 1368, 0, 86, 92],
                    [264 * s, 1368, 0, 75, 79],
                    [366 * s, 1368, 0, 66, 68],
                    [415 * s, 1368, 0, 55, 57],
                    [451 * s, 1368, 0, 49, 54],
                    [477 * s, 1368, 0, 53, 55],
                    [503 * s, 1368, 0, 52, 54],
                    [545 * s, 1368, 0, 56, 61],
                    [628 * s, 1368, 0, 48, 54],
                    [701 * s, 1368, 0, 39, 46],
                    [757 * s, 1368, 0, 32, 41],
                ],
                SLATE,
            );
            self.region(
                &name("sleeve"),
                &["chest", &name("upper_arm"), &name("forearm"), &name("hand")],
            );
            self.oval([227 * s, 1406, 0], [182, 136, 200], ORANGE);
            self.region(&name("pauldron"), &[&name("upper_arm")]);
            self.pad([475 * s, 1368, -44], [89, 83, 52], BLACK);
            self.region(&name("elbow_pad"), &[&name("forearm")]);
            self.pad([602 * s, 1406, 0], [139, 49, 108], WHITE);
            self.region(&name("terminal"), &[&name("forearm")]);
            self.pad([617 * s, 1431, 0], [77, 9, 64], GLASS);
            self.region(&name("glass"), &[&name("forearm")]);
            self.pad([704 * s, 1368, 0], [44, 91, 104], ORANGE);
            self.region(&name("wrist_band"), &[&name("forearm")]);
            self.pad([775 * s, 1368, 0], [98, 63, 111], BLACK);
            self.pad([775 * s, 1392, 0], [69, 23, 91], NAVY);
            for (z, len) in [(-39, 56), (-13, 74), (13, 80), (39, 72)] {
                self.pad([(820 + len / 2) * s, 1368, z], [len, 28, 23], BLACK);
            }
            self.oval([778 * s, 1353, 63], [79, 31, 40], BLACK);
            self.region(&name("glove"), &[&name("hand")]);
        }
    }

    fn rescue_dog(&mut self) {
        const COAT: Rgb = [0.56, 0.218, 0.069];
        const RUSSET: Rgb = [0.26, 0.076, 0.021];
        const CREAM: Rgb = [0.87, 0.67, 0.43];
        self.loft(
            2,
            &[
                [0, 572, -510, 71, 83],
                [0, 552, -448, 127, 152],
                [0, 543, -378, 146, 175],
                [0, 563, -262, 140, 148],
                [0, 589, -145, 124, 132],
                [0, 580, -29, 153, 161],
                [0, 569, 122, 169, 202],
                [0, 560, 241, 165, 208],
                [0, 568, 343, 138, 194],
                [0, 592, 430, 102, 132],
            ],
            COAT,
        );
        self.loft(
            1,
            &[
                [0, 526, 339, 109, 121],
                [0, 632, 376, 129, 155],
                [0, 692, 435, 109, 115],
                [0, 757, 493, 88, 104],
                [0, 829, 553, 82, 89],
            ],
            COAT,
        );
        self.oval([0, 623, 477], [159, 239, 114], CREAM);
        self.oval([0, 827, 575], [225, 212, 229], COAT);
        self.oval([0, 778, 663], [134, 94, 187], BLACK);
        self.oval([0, 797, 673], [150, 92, 179], CREAM);
        self.oval([0, 819, 748], [87, 52, 54], BLACK);
        self.loft(
            2,
            &[
                [0, 593, -442, 46, 46],
                [0, 650, -501, 49, 56],
                [0, 674, -560, 43, 54],
                [0, 671, -618, 38, 53],
                [0, 680, -691, 29, 45],
                [0, 706, -741, 20, 26],
                [0, 740, -775, 5, 7],
            ],
            RUSSET,
        );
        // A fitted rescue harness leaves both scapulae free.
        self.oval([0, 675, 35], [368, 231, 412], TEAL);
        self.loft(1, &[[0, 690, 435, 119, 137], [0, 731, 466, 111, 126]], NAVY);
        self.pad([0, 700, 572], [67, 55, 24], GOLD);
        self.pad([0, 803, 40], [40, 32, 180], BLACK);
        for s in [-1, 1] {
            self.loft(
                1,
                &[
                    [68 * s, 873, 543, 52, 50],
                    [79 * s, 917, 538, 44, 35],
                    [96 * s, 973, 519, 19, 19],
                    [98 * s, 1000, 509, 5, 6],
                ],
                RUSSET,
            );
            self.oval([82 * s, 925, 560], [45, 91, 16], BLACK);
            self.oval([70 * s, 843, 647], [61, 57, 35], RUSSET);
            self.oval([69 * s, 841, 660], [38, 34, 24], BLACK);
            self.oval([66 * s, 847, 671], [10, 9, 7], WHITE);
            self.oval([68 * s, 879, 639], [48, 22, 29], CREAM);
            self.pad([198 * s, 601, 46], [82, 215, 316], NAVY);
            self.pad([221 * s, 619, 46], [50, 158, 254], TEAL);
            for z in [-51, 142] {
                self.pad([238 * s, 595, z], [24, 183, 28], GOLD);
            }
            self.pad([244 * s, 621, 62], [12, 44, 103], WHITE);
            self.pad([244 * s, 621, 0], [12, 44, 17], ICE);
            let x = 150 * s;
            self.loft(
                1,
                &[
                    [x, 67, 318, 40, 42],
                    [x, 131, 302, 32, 33],
                    [x, 229, 273, 35, 40],
                    [x, 287, 257, 41, 49],
                    [x, 325, 248, 49, 59],
                    [x, 364, 258, 52, 70],
                    [x, 435, 282, 63, 83],
                    [x, 514, 298, 68, 97],
                    [x, 587, 310, 67, 95],
                    [x, 687, 314, 36, 55],
                ],
                COAT,
            );
            self.loft(
                1,
                &[
                    [x, 69, -434, 43, 46],
                    [x, 151, -439, 35, 41],
                    [x, 213, -400, 44, 50],
                    [x, 263, -343, 54, 63],
                    [x, 292, -315, 60, 66],
                    [x, 320, -302, 65, 74],
                    [x, 356, -314, 74, 91],
                    [x, 410, -345, 90, 117],
                    [x, 514, -386, 94, 123],
                    [x, 581, -403, 79, 101],
                    [x, 680, -396, 38, 60],
                ],
                COAT,
            );
            for z in [318, -434] {
                self.oval([x, 73, z], [96, 107, 104], CREAM);
                self.oval([x, 45, z + 39], [113, 90, 167], CREAM);
                for dx in [-33, 0, 33] {
                    self.oval([x + dx, 31, z + 100], [38, 53, 59], RUSSET);
                }
            }
        }
    }

    fn rover(&mut self) {
        self.pad([0, 512, 0], [978, 429, 3170], BLACK);
        self.pad([0, 792, 0], [1620, 349, 3680], ORANGE);
        self.pad([0, 903, 1270], [1490, 190, 1100], ORANGE);
        self.pad([0, 962, 1250], [695, 117, 729], NAVY);
        // Sloped safety glass and contrasting pillars.
        for s in [-1, 1] {
            let z = if s > 0 { 950 } else { -1560 };
            let roof = if s > 0 { 545 } else { -1380 };
            self.window([
                [-746 * s, 930, z],
                [746 * s, 930, z],
                [659 * s, 1408, roof],
                [-659 * s, 1408, roof],
            ]);
            self.window([
                [746 * s, 930, -305 + s * 1255],
                [746 * s, 930, -305 - s * 1255],
                [659 * s, 1408, if s > 0 { -1380 } else { 545 }],
                [659 * s, 1408, if s > 0 { 545 } else { -1380 }],
            ]);
            for (a, b) in [(950, 545), (-285, -338), (-1100, -1050), (-1560, -1380)] {
                self.bar([746 * s, 928, a], [659 * s, 1418, b], 67, NAVY);
            }
            self.pad([777 * s, 1077, 627], [164, 117, 265], BLACK);
            self.pad([810 * s, 1088, 633], [113, 78, 252], ORANGE);
            self.pad([818 * s, 630, 0], [102, 149, 1460], BLACK);
            self.pad([772 * s, 500, 0], [193, 101, 1430], SLATE);
            self.pad([810 * s, 735, 0], [43, 57, 3390], WHITE);
            for end in [-640, 49] {
                self.pad([813 * s, 868, end], [49, 49, 228], NAVY);
            }
            self.pad([573 * s, 1479, -385], [75, 95, 1651], BLACK);
            for f in [-1, 1] {
                self.pad([824 * s, 741, 1120 * f], [120, 112, 908], NAVY);
                self.pad([646 * s, 802, 1836 * f], [279, 169, 117], BLACK);
                let lamp = if f == 1 { ICE } else { [0.90, 0.035, 0.008] };
                self.pad([644 * s, 831, 1894 * f], [214, 53, 26], lamp);
                self.pad([705 * s, 764, 1894 * f], [92, 30, 26], GOLD);
                self.wheel(s, 1120 * f);
            }
            self.pad([0, 521, 1817 * s], [1720, 237, 346], NAVY);
            for k in [-1, 1] {
                self.pad([539 * k, 479, 1961 * s], [124, 107, 78], GOLD);
            }
        }
        self.pad([0, 1431, -419], [1430, 96, 2050], WHITE);
        for z in [-1105, 311] {
            self.pad([0, 1525, z], [1311, 50, 83], SLATE);
        }
        self.pad([0, 816, 1827], [972, 213, 101], BLACK);
        for i in -4..=4 {
            self.bar([i * 99, 740, 1884], [i * 99, 889, 1884], 23, SLATE);
        }
        self.pad([0, 812, -1844], [512, 164, 58], WHITE);
        self.pad([0, 1489, 497], [873, 86, 115], BLACK);
        for i in -3..=3 {
            self.pad([i * 115, 1489, 553], [92, 55, 16], WHITE);
        }
    }

    fn window(&mut self, corners: [Point; 4]) {
        let [a, b, c, d] = corners.map(v);
        let n = (b - a).cross(c - a).normalize();
        let base = self.positions.len() as u32;
        self.vertex(a, n, [0., 1.], BLACK);
        self.vertex(b, n, [1., 1.], BLACK);
        self.vertex(c, n, [1., 0.], GLASS);
        self.vertex(d, n, [0., 0.], GLASS);
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn wheel(&mut self, side: i32, z: i32) {
        // Every rotating piece is detached from the chassis. The tread,
        // spokes and hub are all centred around the same local X axis.
        let ring = |x, r| [side * x, 310, z, r, r];
        self.loft(
            0,
            &[
                ring(490, 230),
                ring(523, 286),
                ring(565, 299),
                ring(806, 299),
                ring(847, 286),
                ring(869, 236),
            ],
            BLACK,
        );
        self.loft(0, &[ring(863, 207), ring(875, 206)], SLATE);
        self.loft(0, &[ring(874, 165), ring(880, 165)], BLACK);
        self.loft(0, &[ring(874, 66), ring(900, 53)], ORANGE);
        for i in 0..24 {
            let rot = Quat::from_rotation_x(i as f32 * TAU / 24.);
            let point = |x: f32, r: f32| vec3(side as f32 * x, 310., z as f32) + rot * Vec3::Y * r;
            self.part(BOX, point(686., 302.), vec3(300., 16., 46.), rot, NAVY);
            if i % 4 == 0 {
                self.part(BOX, point(884., 111.), vec3(16., 118., 44.), rot, WHITE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figure_rest_bounds_and_vertex_layout() {
        for (plan, width, height, depth) in [
            (BodyPlan::Humanoid, 1.80, 1.80, 0.35),
            (BodyPlan::Quadruped, 0.50, 1.00, 1.55),
            (BodyPlan::Vehicle, 1.80, 1.55, 4.00),
        ] {
            let model = build(plan).unwrap();
            assert_eq!(model.meshes.len(), 1);
            let mesh = &model.meshes[0];
            let visual = mesh.visual.as_ref().unwrap();
            assert_eq!(
                mesh.positions.len(),
                visual.vertex_colors.as_ref().unwrap().len()
            );
            assert_eq!(mesh.positions.len(), visual.uv.len());
            assert_eq!(mesh.positions.len(), mesh.normals.len());
            assert!(mesh.indices.len() < 3 * 20_000);
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for &p in &mesh.positions {
                lo = lo.min(p.into());
                hi = hi.max(p.into());
            }
            assert!(
                lo.abs_diff_eq(vec3(-width / 2., 0., -depth / 2.), 1e-5),
                "{plan:?} {lo:?}"
            );
            assert!(
                hi.abs_diff_eq(vec3(width / 2., height, depth / 2.), 1e-5),
                "{plan:?} {hi:?}"
            );
            for face in mesh.indices.chunks_exact(3) {
                let ids = [face[0], face[1], face[2]].map(|i| i as usize);
                let [a, b, c] = ids.map(|i| Vec3::from_array(mesh.positions[i]));
                let n = (b - a).cross(c - a);
                assert!(
                    ids.iter().all(|&i| n.dot(mesh.normals[i].into()) > 0.),
                    "{plan:?} {ids:?}"
                );
            }
        }
    }
}
