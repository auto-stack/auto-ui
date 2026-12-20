//! Modular castings for the induction tool and the station's two service robots.
//! Local dimensions are in millimetres. All animation is relative to a rigid parent.
use super::{Draw, Finish, Shape};
use glam::{vec3, Mat4, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

type Point = [i32; 3];
type Color = [f32; 3];
type Part = (Shape, Finish);

const SHELL: Part = (Shape::Bevel, Finish::Paint);
const METAL: Part = (Shape::Bevel, Finish::Steel);
const PAD: Part = (Shape::Bevel, Finish::Rubber);
const SOFT: Part = (Shape::Sphere, Finish::Rubber);
const DISC: Part = (Shape::Cylinder, Finish::Steel);
const RIM: Part = (Shape::Ring, Finish::Steel);
const DOT: Part = (Shape::Sphere, Finish::Steel);
const LAMP: Part = (Shape::Bevel, Finish::Plain);
const WHITE: Color = [0.74, 0.68, 0.54];
const ORANGE: Color = [0.98, 0.18, 0.014];
const INK: Color = [0.015, 0.021, 0.027];
const SLATE: Color = [0.085, 0.113, 0.135];
const ALLOY: Color = [0.32, 0.36, 0.39];
const AQUA: Color = [0.035, 1.55, 1.95];
const OFF: Color = [0.0; 3];

fn pos(p: Point) -> Vec3 {
    Vec3::from_array(p.map(|v| v as f32))
}

fn rx(angle: f32) -> Quat {
    Quat::from_rotation_x(angle)
}

fn ry(angle: f32) -> Quat {
    Quat::from_rotation_y(angle)
}

fn rz(angle: f32) -> Quat {
    Quat::from_rotation_z(angle)
}

struct Rig<'a> {
    draw: &'a mut Draw,
    base: Mat4,
}

impl Rig<'_> {
    fn child(&mut self, p: Point, rotation: Quat) -> Rig<'_> {
        Rig {
            draw: self.draw,
            base: self.base * Mat4::from_rotation_translation(rotation, pos(p)),
        }
    }

    fn part(&mut self, (shape, finish): Part, p: Point, size: Point, color: Color, glow: Color) {
        let model = self.base * Mat4::from_translation(pos(p)) * Mat4::from_scale(pos(size));
        self.draw.part(shape, finish, model, color, glow);
    }

    fn add(&mut self, part: Part, p: Point, size: Point, color: Color) {
        self.part(part, p, size, color, OFF);
    }

    fn light(&mut self, p: Point, size: Point, glow: Color) {
        self.part(LAMP, p, size, INK, glow);
    }

    fn axial(&mut self, part: Part, z: i32, diameter: i32, depth: i32, color: Color) {
        self.child([0, 0, z], rx(FRAC_PI_2))
            .add(part, [0; 3], [diameter, depth, diameter], color);
    }

    fn span(&mut self, part: Part, a: Point, b: Point, width: i32, color: Color) {
        let delta = pos(b) - pos(a);
        let model = self.base
            * Mat4::from_scale_rotation_translation(
                vec3(width as f32, delta.length(), width as f32),
                Quat::from_rotation_arc(Vec3::Y, delta.normalize()),
                (pos(a) + pos(b)) * 0.5,
            );
        self.draw.part(part.0, part.1, model, color, OFF);
    }
}

/// The value on the physical display changes with the actual charge.
fn display(r: &mut Rig, energy: f32) {
    let mut panel = r.child([-5, 24, 95], ry(-0.38) * rx(-0.48));
    panel.add(METAL, [0, 0, -9], [102, 58, 34], SLATE);
    panel.add(PAD, [0, 0, 8], [96, 52, 9], INK);
    panel.add(METAL, [0, 0, 13], [78, 41, 2], [0.002, 0.009, 0.012]);
    for x in [-43, 43] {
        for y in [-19, 19] {
            panel
                .child([x, y, 12], Quat::IDENTITY)
                .axial(DISC, 1, 5, 2, ALLOY);
        }
    }
    let led = if energy < 0.21 {
        [2.4, 0.33, 0.01]
    } else {
        AQUA
    };
    let level = (energy * 100.0).round() as i32;
    const GLYPHS: [u8; 10] = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];
    for (i, unit) in [100, 10, 1].into_iter().enumerate() {
        if i == 0 && level < 100 {
            continue;
        }
        let bits = GLYPHS[((level / unit) % 10) as usize];
        for (bit, (x, y)) in [
            (0, 12),
            (7, 6),
            (7, -6),
            (0, -12),
            (-7, -6),
            (-7, 6),
            (0, 0),
        ]
        .into_iter()
        .enumerate()
        {
            if bits & (1 << bit) != 0 {
                let size = if x == 0 { [12, 2, 1] } else { [2, 10, 1] };
                panel.light([x + 20 * i as i32 - 23, y, 15], size, led);
            }
        }
    }
    for i in 0..7 {
        panel.light(
            [32, i * 5 - 15, 15],
            [7, 3, 1],
            if level * 7 > i * 100 {
                led
            } else {
                [0.006, 0.05, 0.06]
            },
        );
    }
}

fn glove(r: &mut Rig) {
    // Tapered fabric folds follow the supporting forearm, with a layered cuff.
    let sleeve = [0.076, 0.097, 0.091];
    let wrist = [-112, -60, -153];
    let elbow = [-432, -145, 115];
    let dir = Quat::from_rotation_arc(Vec3::Y, (pos(elbow) - pos(wrist)).normalize());
    let mut arm = r.child(wrist, dir);
    arm.add(SOFT, [0, 223, 0], [144, 541, 148], sleeve);
    for i in 0..8 {
        let w = 113 + 4 * i;
        arm.child([0, 66 + i * 26, 0], rx(0.17 * (i as f32 * 2.2).sin()))
            .add(SOFT, [0; 3], [w, 86, w + 5], sleeve);
    }
    arm.add(
        (Shape::Cylinder, Finish::Rubber),
        [0, 30, 0],
        [110, 63, 110],
        INK,
    );
    for (y, w, h, color) in [
        (8, 113, 7, SLATE),
        (34, 112, 4, ORANGE),
        (54, 118, 13, SLATE),
    ] {
        arm.add(RIM, [0, y, 0], [w, h, w], color);
    }
    for i in 0..15 {
        arm.child([0; 3], ry(i as f32 * TAU / 15.0))
            .add(PAD, [0, 20, 55], [17, 16, 6], SLATE);
    }
    r.add(SOFT, [-73, -46, -164], [109, 84, 132], INK);
    for i in 0..4 {
        let z = -200 + 25 * i;
        r.span(PAD, [-83, -53, z], [3, -74, z], 26, SLATE);
        r.add(SOFT, [-92, -44, z], [40, 51, 28], SLATE);
        r.span(PAD, [0, -74, z], [45, -41, z], 24, INK);
    }
    r.span(PAD, [-97, -39, -136], [-77, 0, -166], 41, INK);
    r.span(PAD, [-78, -2, -162], [-69, 3, -213], 35, SLATE);
    r.add(SOFT, [-70, 2, -211], [35, 35, 40], INK);
    r.add(PAD, [-78, 18, -182], [19, 6, 21], INK);
    r.add(SOFT, [35, -90, 37], [100, 116, 120], INK);
    r.span(PAD, [46, -109, 44], [180, -192, 188], 112, sleeve);
}

pub fn view(d: &mut Draw, time: f32, stride: f32, pulse: f32, zoom: f32, energy: f32) {
    let free = 1.0 - zoom;
    let walk = time * 8.0;
    let swing = stride * walk.sin() * free;
    let breath = (time * 2.1).sin() * 0.002 + stride * (2.0 * walk).cos() * 0.006;
    let center = vec3(
        0.175 * free + swing * 0.010,
        -0.115 - 0.039 * free + breath,
        -0.426 - 0.04 * zoom + pulse * 0.031,
    );
    let angle = ry(0.14 * free) * rx(0.031 + 0.046 * pulse) * rz(-0.095 * free + swing * 0.025);
    let mut r = Rig {
        draw: d,
        base: Mat4::from_scale_rotation_translation(Vec3::splat(0.001), angle, center),
    };
    let flux = AQUA.map(|c| c * (0.32 + energy * 0.38 + pulse * 3.0));
    r.axial(DISC, -37, 114, 247, SLATE);
    for (z, w, h, color) in [
        (-163, 128, 66, INK),
        (-128, 130, 7, ALLOY),
        (-102, 125, 41, WHITE),
        (-80, 125, 4, ORANGE),
        (55, 129, 14, INK),
        (71, 134, 16, SLATE),
        (81, 127, 5, ALLOY),
    ] {
        r.axial(DISC, z, w, h, color);
    }
    // Open induction cage with a counter-rotating central hoop.
    r.axial(DISC, -234, 67, 126, SLATE);
    for i in 0..3 {
        let z = -215 - 43 * i;
        let spin = if i == 1 { -1.0 } else { 1.0 } * (time * 0.42 + pulse * 0.57);
        let mut rotor = r.child([0, 0, z], rz(spin));
        rotor.axial(RIM, 0, 141, 15, if i == 1 { ALLOY } else { SLATE });
        rotor.child([0, 0, 9], rx(FRAC_PI_2)).part(
            (Shape::Ring, Finish::Plain),
            [0; 3],
            [136, 3, 136],
            INK,
            flux,
        );
        for j in 0..6 {
            let mut fin = rotor.child([0; 3], rz(j as f32 * TAU / 6.0));
            fin.add(
                SHELL,
                [0, 69, 0],
                [33, 14, 22],
                if j == 0 { ORANGE } else { WHITE },
            );
            fin.add(METAL, [0, 76, 0], [17, 2, 6], INK);
        }
    }
    for i in 0..6 {
        let mut arc = r.child([0; 3], rz(i as f32 * TAU / 6.0));
        arc.light([0, 34, -248], [12, 4, 99], flux);
        arc.add(
            SHELL,
            [0, 56, -21],
            [55, 23, 124],
            if i == 0 { SLATE } else { WHITE },
        );
        arc.add(METAL, [0, 67, -38], [44, 4, 74], INK);
        for j in 0..6 {
            arc.child([0, 70, -67 + j * 11], ry(-0.17))
                .add(METAL, [0; 3], [38, 4, 6], SLATE);
        }
        arc.add(SHELL, [0, 68, 6], [52, 3, 7], ORANGE);
        for x in [-18, 18] {
            arc.add(DISC, [x, 68, 28], [8, 3, 8], INK);
            arc.add(DISC, [x, 70, 28], [5, 2, 5], ALLOY);
        }
    }
    r.add(METAL, [0, 66, -104], [44, 17, 48], SLATE);
    r.light([0, 75, -107], [5, 2, 31], flux);
    r.add(PAD, [0, -93, 22], [57, 114, 77], INK);
    glove(&mut r);
    display(&mut r, energy);
}

fn turbines(r: &mut Rig, time: f32, alarm: Color) {
    r.add(DOT, [0; 3], [674, 563, 581], SLATE);
    r.add(
        (Shape::Sphere, Finish::Paint),
        [0, 79, -12],
        [669, 477, 582],
        WHITE,
    );
    r.add(METAL, [0, -235, 0], [281, 137, 298], INK);
    r.add(RIM, [0, -292, 0], [234, 56, 234], ALLOY);
    r.light([0, -321, 0], [137, 11, 137], alarm);
    for sign in [-1, 1] {
        let s = sign as f32;
        r.add(METAL, [sign * 323, 36, 0], [247, 102, 124], SLATE);
        r.span(
            DISC,
            [sign * 174, -182, 0],
            [sign * 256, -351, 47],
            40,
            ALLOY,
        );
        r.add(PAD, [sign * 256, -355, 45], [64, 48, 180], INK);
        let mut fan = r.child(
            [sign * 491, 77, 0],
            rx(-0.39) * rz(s * (0.14 + 0.08 * time.sin())),
        );
        fan.add(RIM, [0; 3], [415, 105, 415], SLATE);
        fan.add(
            (Shape::Ring, Finish::Paint),
            [0, 28, 0],
            [423, 71, 423],
            WHITE,
        );
        fan.add(
            (Shape::Ring, Finish::Paint),
            [0, -17, 0],
            [426, 11, 426],
            ORANGE,
        );
        fan.add(DISC, [0; 3], [93, 110, 93], INK);
        for i in 0..5 {
            fan.child(
                [0; 3],
                ry(time * 29.0 * s + TAU * i as f32 / 5.0) * rz(0.18),
            )
            .add(METAL, [0, 0, 95], [63, 13, 125], ALLOY);
        }
        fan.light([0, 25, 211], [65, 18, 12], alarm);
    }
}

fn legs(r: &mut Rig, time: f32) {
    r.add(METAL, [0, -25, -40], [581, 383, 709], SLATE);
    r.add(SHELL, [0, 130, -46], [586, 157, 701], WHITE);
    for i in 0..6 {
        r.add(METAL, [0, 207, -283 + i * 74], [330, 16, 37], INK);
    }
    for side in [-1, 1] {
        for end in [-1, 1] {
            let phase = time * 6.2;
            let gait = (side * end) as f32;
            let lift = (phase.sin() * gait).max(0.0);
            let step = (-phase.cos() * gait * 102.0) as i32;
            let hip = [side * 307, 12, 237 * end];
            let knee = [side * 497, 34 + (lift * 57.0) as i32, 405 * end + step / 3];
            let foot = [side * 567, -551 + (lift * 127.0) as i32, 323 * end + step];
            r.add(DOT, hip, [210, 228, 228], INK);
            r.span(METAL, hip, knee, 163, ALLOY);
            r.add(SHELL, knee, [201, 202, 216], WHITE);
            r.child(knee, rx(FRAC_PI_2))
                .add(DISC, [0, 102, 0], [126, 38, 126], SLATE);
            r.span(DISC, knee, foot, 89, ALLOY);
            let ankle = [
                side * 541,
                -345 + (lift * 101.0) as i32,
                348 * end + step * 3 / 4,
            ];
            r.span(SHELL, knee, ankle, 132, WHITE);
            r.span(METAL, ankle, foot, 74, INK);
            r.add(SHELL, ankle, [136, 49, 135], ORANGE);
            r.add(PAD, foot, [171, 98, 232], INK);
        }
    }
}

pub fn bot(d: &mut Draw, root: Mat4, time: f32, air: bool, hit: f32) {
    let alarm = [4.2 + hit * 6.0, 0.15 + hit * 1.7, 0.012 + hit * 0.4];
    let base = root * Mat4::from_scale(Vec3::splat(0.001));
    let mut r = Rig { draw: d, base };
    if air {
        r.base *=
            Mat4::from_rotation_z(0.08 * (time * 2.5).sin()) * Mat4::from_rotation_x(-hit * 0.27);
        turbines(&mut r, time, alarm);
    } else {
        legs(&mut r, time);
    }
    let depth = if air { 226 } else { 309 };
    let mut head = r.child(
        [0, 0, depth],
        ry((time * 1.7).sin() * 0.13) * rx(-hit * 0.4),
    );
    head.add(PAD, [0; 3], [484, 275, 187], INK);
    head.add(SHELL, [0, 126, 12], [492, 58, 211], WHITE);
    head.axial(DISC, 93, 229, 91, ALLOY);
    head.axial(DISC, 124, 195, 58, INK);
    head.child([0, 0, 153], rx(FRAC_PI_2)).part(
        (Shape::Ring, Finish::Plain),
        [0; 3],
        [165, 13, 165],
        INK,
        alarm,
    );
    head.part(
        (Shape::Sphere, Finish::Plain),
        [0, 0, 163],
        [89, 89, 41],
        ORANGE,
        alarm,
    );
    for side in [-1, 1] {
        head.add(SHELL, [side * 212, 0, 85], [78, 201, 87], WHITE);
        for i in 0..3 {
            head.light([side * (129 + 16 * i), 0, 95], [9, 38 - 8 * i, 12], alarm);
        }
    }
}
