//! The playing field uses one source of truth for visuals, ray occlusion and movement.
use super::{game::Game, Draw, Finish, Shape};
use agp::render3d::PointLightDef;
use glam::{vec3, Mat4, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

type Color = [f32; 3];
const DARK: Color = [0.033, 0.046, 0.058];
const BEAM: Color = [0.18, 0.21, 0.215];
const ICE: Color = [0.66, 0.84, 0.85];
const AMBER: Color = [0.97, 0.38, 0.037];
const RUST: Color = [0.87, 0.145, 0.026];
const CYAN: Color = [0.08, 1.8, 2.7];
const WARM: Color = [5.8, 1.55, 0.32];
const OFF: Color = [0.; 3];

fn srt(p: Vec3, s: Vec3, q: Quat) -> Mat4 {
    Mat4::from_scale_rotation_translation(s, q, p)
}
fn block(d: &mut Draw, p: Vec3, s: Vec3, f: Finish, c: Color) {
    d.part(Shape::Box, f, srt(p, s, Quat::IDENTITY), c, OFF);
}
fn light(d: &mut Draw, p: Vec3, size: Vec3, glow: Color) {
    d.part(
        Shape::Box,
        Finish::Plain,
        srt(p, size, Quat::IDENTITY),
        DARK,
        glow,
    );
}
fn bar(d: &mut Draw, a: Vec3, b: Vec3, w: f32, c: Color) {
    d.part(
        Shape::Cylinder,
        Finish::Steel,
        srt(
            (a + b) * 0.5,
            vec3(w, a.distance(b), w),
            Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()),
        ),
        c,
        OFF,
    );
}
fn sign(d: &mut Draw, text: &'static str, p: Vec3, h: f32, yaw: f32, c: Color) {
    d.part(
        Shape::Panel,
        Finish::Sign(text),
        srt(
            p,
            vec3(h * 0.59 * text.len() as f32, h, 1.),
            Quat::from_rotation_y(yaw),
        ),
        c,
        c.map(|v| v * 0.12),
    );
}
fn hazard(d: &mut Draw, p: Vec3, length: f32) {
    block(d, p, vec3(length, 0.31, 0.075), Finish::Steel, DARK);
    for i in 0..(length / 0.32) as usize {
        d.part(
            Shape::Box,
            Finish::Paint,
            srt(
                p + vec3(i as f32 * 0.32 - length * 0.5 + 0.19, 0., 0.045),
                vec3(0.157, 0.284, 0.012),
                Quat::from_rotation_z(-0.51),
            ),
            AMBER,
            OFF,
        );
    }
}

fn freight(d: &mut Draw, p: Vec3, len: f32, c: Color) {
    // End doors face the main approach. Keep rods and hinge relief geometric.
    let half = len * 0.5;
    let front = p + Vec3::Z * (half + 0.01);
    block(d, p, vec3(2.5, 2.6, len), Finish::Rib, c);
    for side in [-1., 1.] {
        for end in [-1., 1.] {
            block(
                d,
                p + vec3(1.24 * side, 0., end * half),
                vec3(0.13, 2.64, 0.14),
                Finish::Paint,
                c,
            );
            for y in [-1.23, 1.23] {
                let corner = p + vec3(1.24 * side, y, end * half);
                block(d, corner, vec3(0.17, 0.19, 0.18), Finish::Steel, BEAM);
                block(
                    d,
                    corner + Vec3::Z * (0.097 * end),
                    vec3(0.08, 0.057, 0.02),
                    Finish::Plain,
                    DARK,
                );
            }
        }
        for y in [-1.21, 1.21] {
            block(
                d,
                p + vec3(1.252 * side, y, 0.),
                vec3(0.113, 0.16, len),
                Finish::Paint,
                c,
            );
            block(
                d,
                p + vec3(0., y, side * half),
                vec3(2.5, 0.16, 0.13),
                Finish::Paint,
                c,
            );
        }
        let face = front + Vec3::X * side * 0.585;
        block(d, face, vec3(1.14, 2.26, 0.046), Finish::Paint, c);
        for k in -3..=3 {
            block(
                d,
                face + vec3(0., k as f32 * 0.31, 0.026),
                vec3(0.97, 0.15, 0.032),
                Finish::Paint,
                c.map(|v| v * 0.61),
            );
        }
        for x in [0.2, 0.93] {
            let rod = front + vec3(side * x, 0., 0.094);
            bar(d, rod - Vec3::Y * 1.18, rod + Vec3::Y * 1.18, 0.043, ICE);
            for y in [-1.08, -0.37, 0.62, 1.09] {
                block(
                    d,
                    rod + Vec3::Y * y,
                    vec3(0.086, 0.08, 0.092),
                    Finish::Steel,
                    BEAM,
                );
            }
            block(
                d,
                rod + vec3(0.13 * side, -0.45, 0.04),
                vec3(0.32, 0.036, 0.05),
                Finish::Steel,
                ICE,
            );
        }
        let yaw = FRAC_PI_2 * side;
        sign(d, "TIDAL", p + vec3(side * 1.266, 0.12, 0.), 1.25, yaw, ICE);
        sign(
            d,
            "BW 041  07",
            p + vec3(side * 1.267, 0.92, half - 1.25),
            0.205,
            yaw,
            ICE,
        );
    }
    sign(d, "BW-07", front + vec3(0.56, 0.76, 0.058), 0.2, 0., ICE);
    sign(
        d,
        "2400 KG",
        front + vec3(0.56, 0.49, 0.058),
        0.135,
        0.,
        ICE,
    );
    hazard(d, front + vec3(-0.59, 0.54, 0.075), 0.68);
}

fn gate(d: &mut Draw) {
    for side in [-1., 1.] {
        let x = side * 4.3;
        let p = vec3(x, 3., -16.95);
        block(
            d,
            p,
            vec3(2.6, 6., 2.2),
            Finish::Concrete,
            [0.82, 0.87, 0.94],
        );
        block(
            d,
            p + vec3(0., 0.55, 1.11),
            vec3(2.5, 4.1, 0.11),
            Finish::Paint,
            RUST,
        );
        sign(d, "07", p + vec3(0., 0.55, 1.19), 1.68, 0., ICE);
        light(
            d,
            vec3(side * 2.98, 1.86, -15.77),
            vec3(0.085, 3.72, 0.153),
            CYAN,
        );
        for k in 0..7 {
            let y = 0.6 + 0.66 * k as f32;
            block(
                d,
                vec3(9.7 * side, y, -17.48),
                vec3(8.1, 0.57, 0.31),
                Finish::Steel,
                BEAM,
            );
        }
    }
    block(
        d,
        vec3(0., 5.65, -16.9),
        vec3(12.3, 1.25, 2.7),
        Finish::Paint,
        DARK,
    );
    sign(d, "BREAKWATER", vec3(0., 5.65, -15.53), 0.93, 0., ICE);
    hazard(d, vec3(0., 4.92, -15.54), 6.2);
    for x in -5..=5 {
        let x = x as f32;
        block(
            d,
            vec3(x, 6.85, -16.),
            vec3(0.04, 1.16, 0.04),
            Finish::Paint,
            AMBER,
        );
        if x.abs() < 3.0 {
            light(d, vec3(x, 4.65, -16.), vec3(0.78, 0.08, 0.3), CYAN);
        }
    }
    for y in [6.75, 7.4] {
        bar(d, vec3(-5., y, -16.), vec3(5., y, -16.), 0.05, AMBER);
    }
}

fn lamps() -> [(f32, f32, Color); 6] {
    [
        (-4.9, 7.2, WARM),
        (5.45, 6.2, CYAN),
        (4.9, -3.85, WARM),
        (-6., -7.4, CYAN),
        (-2.96, -15.3, CYAN),
        (2.96, -15.3, CYAN),
    ]
}

pub fn lighting() -> Vec<PointLightDef> {
    lamps()
        .into_iter()
        .map(|(x, z, c)| {
            PointLightDef::admit([x, 3.35, z], c.map(|v| v / c[0].max(c[2])), 56., 10., 2.).unwrap()
        })
        .collect()
}

pub fn build(d: &mut Draw) -> Vec<(Vec3, Vec3)> {
    let mut walls = Vec::new();
    let mut collider = |p: Vec3, s: Vec3| walls.push((p - s * 0.5, p + s * 0.5));
    block(
        d,
        vec3(0., -0.16, 0.),
        vec3(35., 0.32, 39.),
        Finish::Asphalt,
        [0.85, 0.91, 1.],
    );
    // Expansion cuts, edge drains, broken lane markings and painted parking bays.
    for i in -5..=5 {
        let z = i as f32 * 3.5;
        block(
            d,
            vec3(0., 0.001, z),
            vec3(30., 0.002, 0.021),
            Finish::Plain,
            DARK,
        );
        for side in [-1., 1.] {
            block(
                d,
                vec3(side * 2.8, 0.003, z),
                vec3(0.117, 0.003, 1.64),
                Finish::Paint,
                AMBER,
            );
            let p = vec3(side * 3.43, 0.006, z);
            block(d, p, vec3(0.31, 0.008, 3.48), Finish::Plain, DARK);
            for j in -8..=8 {
                block(
                    d,
                    p + vec3(0., 0.005, j as f32 * 0.202),
                    vec3(0.3, 0.005, 0.042),
                    Finish::Steel,
                    BEAM,
                );
            }
            block(
                d,
                vec3(5.46 * side, 0.003, z),
                vec3(3.6, 0.004, 0.065),
                Finish::Paint,
                ICE,
            );
        }
    }
    for side in [-1., 1.] {
        for x in [3.22, 3.63] {
            block(
                d,
                vec3(side * x, 0.01, 0.),
                vec3(0.04, 0.02, 36.),
                Finish::Steel,
                BEAM,
            );
        }
        let p = vec3(side * 15., 0.73, 0.);
        block(d, p, vec3(0.6, 1.46, 37.), Finish::Concrete, ICE);
        for z in -8..=8 {
            let end = vec3(side * 14.9, 1.3, z as f32 * 2.);
            bar(d, end, end + Vec3::Y, 0.064, BEAM);
        }
        for y in [1.89, 2.3] {
            bar(
                d,
                vec3(side * 14.9, y, -16.),
                vec3(side * 14.9, y, 16.),
                0.068,
                AMBER,
            );
        }
        collider(vec3(side * 4.3, 3., -16.95), vec3(2.6, 6., 2.4));
        collider(vec3(side * 9.7, 2.4, -17.48), vec3(8.1, 4.8, 0.31));
    }
    for (x, z, len, c, upper) in [
        (-6.7, 4., 8., RUST, true),
        (7.2, 2.6, 6.2, [0.065, 0.49, 0.62], false),
        (-5.1, -4.1, 6.5, [0.11, 0.34, 0.45], false),
        (6.54, -8.44, 7., RUST, true),
        (-10.2, -10.3, 9., AMBER, true),
        (11.8, 8., 9., RUST, true),
        (-11.8, 10.2, 7., [0.12, 0.29, 0.47], false),
        (12.3, -3.8, 6.4, ICE, false),
    ] {
        let p = vec3(x, 1.32, z);
        freight(d, p, len, c);
        if upper {
            freight(d, p + Vec3::Y * 2.66, len, [0.28, 0.34, 0.38]);
        }
        let h = if upper { 5.3 } else { 2.65 };
        collider(vec3(x, h * 0.5, z), vec3(2.64, h, len + 0.24));
    }
    for (x, z) in [
        (-4.6, 5.),
        (4.74, 1.5),
        (-4.55, -10.8),
        (9.9, 6.),
        (-10., -2.),
    ] {
        for n in -1..=1 {
            let p = vec3(x, 0.56, z + n as f32 * 0.96);
            d.part(
                Shape::Cylinder,
                Finish::Paint,
                srt(p, vec3(0.85, 1.12, 0.85), Quat::IDENTITY),
                if n == 0 { AMBER } else { RUST },
                OFF,
            );
            for y in [-0.51, -0.26, 0.26, 0.51] {
                d.part(
                    Shape::Ring,
                    Finish::Steel,
                    srt(p + Vec3::Y * y, vec3(0.89, 0.048, 0.89), Quat::IDENTITY),
                    DARK,
                    OFF,
                );
            }
            sign(d, "!  7", p + Vec3::Z * 0.436, 0.19, 0., ICE);
        }
        collider(vec3(x, 0.56, z), vec3(0.88, 1.12, 2.8));
    }
    gate(d);
    for (x, z, c) in lamps().into_iter().take(4) {
        let p = vec3(x, 0., z);
        let top = p + Vec3::Y * 4.52;
        let end = top - Vec3::X * x.signum() * 0.69;
        bar(d, p, top, 0.094, BEAM);
        bar(d, top, end, 0.08, BEAM);
        bar(d, top - Vec3::Y * 0.67, end, 0.044, BEAM);
        block(d, end, vec3(0.72, 0.24, 0.39), Finish::Steel, DARK);
        light(d, end + vec3(0., -0.082, 0.08), vec3(0.64, 0.14, 0.29), c);
        light(d, p + Vec3::Y * 1.17, vec3(0.12, 0.12, 0.12), c);
        collider(p + Vec3::Y * 2., vec3(0.13, 4., 0.13));
    }
    // Roof-height service cables with a gravity sag.
    for k in 0..3 {
        let pos = |u: f32| {
            vec3(
                u * 17. - 8.,
                6.24 + (u - 0.5).powi(2) * 4. - k as f32 * 0.27,
                -8.6 + u * 1.8 + k as f32 * 0.12,
            )
        };
        for j in 0..22 {
            bar(
                d,
                pos(j as f32 / 22.),
                pos((j + 1) as f32 / 22.),
                0.049,
                DARK,
            );
        }
        bar(d, pos(0.), vec3(-8., 0., -8.6), 0.12, BEAM);
        bar(d, pos(1.), vec3(9., 0., -6.8), 0.12, BEAM);
    }
    for i in -4..=4 {
        hazard(d, vec3(i as f32 * 3.15, 1.1, 16.4), 3.13);
    }
    block(
        d,
        vec3(0., 0.66, 16.6),
        vec3(30., 1.32, 0.32),
        Finish::Concrete,
        ICE,
    );
    sign(d, "04", vec3(0., 0.8, 16.417), 0.98, PI, ICE);
    walls
}

pub fn weather(d: &mut Draw, g: &Game) {
    let mut seed = 93454u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let q = Quat::from_rotation_z(0.16);
    let tile = |v: f32, eye: f32| (v - eye + 11.).rem_euclid(22.) - 11. + eye;
    for _ in 0..4300 {
        let speed = 10. + random() * 7.;
        let x = tile(random() * 22. + g.time * speed * 0.16, g.eye.x);
        let z = tile(random() * 22., g.eye.z);
        let y = (random() * 9. - g.time * speed).rem_euclid(9.);
        let streak = random();
        if vec3(x, y, z).distance_squared(g.eye) < 1.8 {
            continue;
        }
        let size = vec3(0.008, 0.086 + streak * 0.15, 0.008);
        d.part(
            Shape::Box,
            Finish::Rain,
            srt(vec3(x, y, z), size, q),
            DARK,
            [0.34, 0.4, 0.48],
        );
    }
    if g.spark_time > 0.0 {
        let t = g.spark_duration;
        let elapsed = t - g.spark_time;
        for _ in 0..46 {
            let dir = vec3(random() - 0.5, random() - 0.31, random() - 0.5).normalize_or_zero();
            let velocity = dir * (2.1 + random() * 5.7);
            let p = g.impact + dir * 0.29 + velocity * elapsed - Vec3::Y * 6.7 * elapsed * elapsed;
            if p.y < 0.0 {
                continue;
            }
            let q =
                Quat::from_rotation_arc(Vec3::Y, (velocity - Vec3::Y * 13.4 * elapsed).normalize());
            d.part(
                Shape::Box,
                Finish::Plain,
                srt(p, vec3(0.012, 0.03 + random() * 0.14, 0.012), q),
                DARK,
                [11., 2.15, 0.18].map(|v| v * g.spark_time / t),
            );
        }
    }
    if g.bots.is_empty() {
        for i in 0..3 {
            let h = (g.time * 0.5 + i as f32 / 3.).fract();
            d.part(
                Shape::Ring,
                Finish::Plain,
                srt(
                    vec3(0., 0.04 + h * 0.7, -15.),
                    vec3(2.2, 0.034, 2.2),
                    Quat::IDENTITY,
                ),
                DARK,
                CYAN,
            );
        }
    }
}
