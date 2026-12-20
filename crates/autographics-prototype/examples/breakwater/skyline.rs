//! Non-playable docks. Distances are in metres, RGB values are linear.
use super::{Draw, Finish, Shape};
use glam::{vec3, Mat4, Quat, Vec3};
use std::f32::consts::FRAC_PI_2;

type Rgb = [f32; 3];
const INK: Rgb = [0.022, 0.037, 0.052];
const IRON: Rgb = [0.077, 0.112, 0.138];
const ZINC: Rgb = [0.26, 0.32, 0.34];
const BONE: Rgb = [0.55, 0.52, 0.43];
const AMBER: Rgb = [5.4, 1.53, 0.23];
const ICE: Rgb = [0.64, 2.62, 3.2];
const RED: Rgb = [6.8, 0.072, 0.008];

pub fn build(d: &mut Draw) {
    Dock::at(d, -18.5, -12.5, 0.19, 1.).crane([0.74, 0.105, 0.023]);
    Dock::at(d, 28., -33., 2.69, 1.17).crane([0.28, 0.14, 0.065]);
    Dock::at(d, -11., 34., -0.58, 0.91).crane([0.25, 0.095, 0.034]);
    for (x, z, angle, scale) in [
        (23., -7., -1.2, 1.12),
        (30., -16., -1.1, 0.93),
        (25., 7., -1.95, 0.81),
        (-29., 13., 1.9, 1.32),
    ] {
        Dock::at(d, x, z, angle, scale).tank();
    }
    Dock::at(d, -26., 2., FRAC_PI_2, 1.).refinery();
    Dock::at(d, 17., 28., -2.72, 1.17).refinery();
    Dock::at(d, -12., -35., 0.08, 0.72).refinery();
    Dock::at(d, 16.95, -2., 0., 1.).pipe_rack();
    for side in 0..4 {
        Dock::at(d, 0., 0., side as f32 * FRAC_PI_2, 1.).waterfront(side);
    }
}

struct Dock<'a> {
    d: &'a mut Draw,
    space: Mat4,
}

impl<'a> Dock<'a> {
    fn at(d: &'a mut Draw, x: f32, z: f32, yaw: f32, scale: f32) -> Self {
        let space = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_y(yaw),
            vec3(x, 0., z),
        );
        Self { d, space }
    }

    fn block(&mut self, p: Vec3, size: Vec3, color: Rgb) {
        let m = self.space * Mat4::from_translation(p) * Mat4::from_scale(size);
        self.d.part(Shape::Box, Finish::Plain, m, color, [0.; 3]);
    }

    fn lamp(&mut self, p: Vec3, size: Vec3, light: Rgb) {
        let m = self.space * Mat4::from_translation(p) * Mat4::from_scale(size);
        self.d.part(Shape::Box, Finish::Plain, m, BONE, light);
    }

    fn drum(&mut self, p: Vec3, diameter: f32, height: f32, color: Rgb) {
        let size = vec3(diameter, height, diameter);
        let m = self.space * Mat4::from_translation(p) * Mat4::from_scale(size);
        self.d
            .part(Shape::Cylinder, Finish::Paint, m, color, [0.; 3]);
    }

    fn beam(&mut self, a: Vec3, b: Vec3, width: f32, color: Rgb) {
        let axis = b - a;
        let m = Mat4::from_scale_rotation_translation(
            vec3(width, axis.length(), width),
            Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
            (a + b) * 0.5,
        );
        self.d
            .part(Shape::Box, Finish::Plain, self.space * m, color, [0.; 3]);
    }

    fn crane(&mut self, paint: Rgb) {
        // The gantry straddles the quay rails. A single slewing platform carries the cab and jib.
        for s in [-1., 1.] {
            self.block(vec3(1.88 * s, 0.13, 0.), vec3(0.26, 0.26, 7.), INK);
            for k in [-1., 1.] {
                let foot = vec3(1.88 * s, 0.6, 2.36 * k);
                self.block(foot, vec3(0.83, 0.84, 1.9), IRON);
                self.beam(foot, vec3(0.95 * s, 7.4, 1.2 * k), 0.56, paint);
                self.beam(foot, vec3(-0.95 * s, 6.7, 1.2 * k), 0.17, paint);
            }
            self.block(vec3(1.5 * s, 3.65, 0.), vec3(0.38, 0.43, 4.), paint);
        }
        self.block(vec3(0., 7.15, 0.), vec3(3.7, 0.68, 3.6), paint);
        self.drum(vec3(0., 7.8, 0.), 3.2, 0.69, INK);
        self.block(vec3(-0.95, 8.29, 0.), vec3(7.5, 0.58, 3.48), paint);
        self.block(vec3(-2.72, 9.58, 0.), vec3(3.7, 2.04, 3.14), IRON);
        for i in 0..6 {
            self.block(
                vec3(-4.1 + i as f32 * 0.42, 9.48, 1.6),
                vec3(0.18, 1.39, 0.12),
                INK,
            );
        }
        self.block(vec3(1.64, 9.33, 0.71), vec3(2.16, 1.5, 2.16), BONE);
        self.block(vec3(1.64, 9.6, 0.71), vec3(2.22, 0.8, 2.22), INK);
        for i in 0..3 {
            self.lamp(
                vec3(0.97 + i as f32 * 0.66, 9.56, 1.83),
                vec3(0.53, 0.52, 0.05),
                [0.5, 0.89, 0.88],
            );
        }
        self.lamp(vec3(2.25, 7.94, 1.45), vec3(0.85, 0.16, 0.32), AMBER);
        for s in [-1., 1.] {
            let crown = vec3(-0.86, 16.42, 0.47 * s);
            self.beam(crown, vec3(0.71, 10.7, 0.91 * s), 0.31, paint);
            self.beam(crown, vec3(-3.62, 10.7, 0.91 * s), 0.31, paint);
            self.beam(crown, vec3(-4.62, 8.56, 1.4 * s), 0.084, INK);
            for x in [8.1, 18.92] {
                self.beam(crown, vec3(x, 12.15, 0.7 * s), 0.067, INK);
            }
            let z = 0.77 * s;
            for y in [10.8, 12.08] {
                self.block(vec3(7.3, y, z), vec3(23.66, 0.21, 0.22), paint);
            }
            for i in 0..18 {
                let x = -4.4 + i as f32 * 1.3;
                let dy = if i % 2 == 0 { 0.64 } else { -0.64 };
                self.beam(
                    vec3(x, 11.44 + dy, z),
                    vec3(x + 1.3, 11.44 - dy, z),
                    0.124,
                    paint,
                );
                if i % 3 == 0 {
                    self.block(vec3(x, 11.44, z), vec3(0.14, 1.3, 0.19), paint);
                }
            }
        }
        for i in 0..10 {
            self.block(
                vec3(-4.4 + 2.6 * i as f32, 10.8, 0.),
                vec3(0.18, 0.15, 1.6),
                IRON,
            );
        }
        self.block(vec3(-0.86, 16.42, 0.), vec3(0.65, 0.48, 1.42), IRON);
        self.block(vec3(19., 11.44, 0.), vec3(0.49, 1.56, 1.84), BONE);
        self.lamp(vec3(-0.86, 16.81, 0.), Vec3::splat(0.26), RED);
        self.lamp(vec3(19., 12.36, 0.), Vec3::splat(0.24), RED);
        // A suspended, striped spreader gives the distant truss a readable scale.
        self.block(vec3(12.4, 10.52, 0.), vec3(2.4, 0.53, 1.96), IRON);
        for s in [-1., 1.] {
            for k in [-1., 1.] {
                self.beam(
                    vec3(12.4 + s, 10.43, 0.63 * k),
                    vec3(12.4 + 1.39 * s, 6.61, 0.5 * k),
                    0.047,
                    INK,
                );
            }
        }
        self.block(
            vec3(12.4, 6.55, 0.),
            vec3(3.84, 0.41, 1.41),
            [0.83, 0.38, 0.035],
        );
        for i in 0..5 {
            self.block(
                vec3(10.81 + 0.79 * i as f32, 6.55, 0.),
                vec3(0.31, 0.44, 1.45),
                INK,
            );
        }
    }

    fn tank(&mut self) {
        self.drum(vec3(0., 3.5, 0.), 8., 7., ZINC);
        for h in [0.4, 2.2, 4.4, 6.92] {
            self.drum(vec3(0., h, 0.), 8.14, 0.13, IRON);
        }
        self.drum(vec3(0., 5.71, 0.), 8.05, 0.84, [0.09, 0.23, 0.24]);
        self.drum(vec3(0., 7.2, 0.), 2., 0.39, IRON);
        self.drum(vec3(0., 7.93, 0.), 0.6, 1.3, ZINC);
        for x in [-0.38, 0.38] {
            self.block(vec3(x, 3.93, 4.08), vec3(0.09, 7.86, 0.09), INK);
        }
        for i in 0..17 {
            self.block(
                vec3(0., i as f32 * 0.4 + 0.38, 4.08),
                vec3(0.78, 0.067, 0.06),
                INK,
            );
        }
        self.block(vec3(0., 7., 4.), vec3(2.18, 0.14, 1.55), IRON);
        self.lamp(vec3(0., 6.84, 4.65), vec3(1.2, 0.17, 0.16), ICE);
    }

    fn refinery(&mut self) {
        self.block(vec3(0., 3.24, 0.), vec3(15., 6.48, 8.4), IRON);
        self.block(vec3(0., 6.48, 0.), vec3(15.46, 0.42, 8.8), INK);
        for x in -5..=5 {
            self.block(
                vec3(x as f32 * 1.33, 4.61, 4.3),
                vec3(0.25, 3.45, 0.35),
                ZINC,
            );
            self.lamp(
                vec3(x as f32 * 1.33, 2.64, 4.29),
                vec3(0.62, 0.18, 0.29),
                AMBER,
            );
        }
        for (x, h, r) in [(-4.6, 18., 2.4), (-1.4, 14.8, 1.64), (4.1, 11.4, 3.75)] {
            self.drum(vec3(x, h * 0.5, 0.), r, h, ZINC);
            for (dh, band) in [(0., INK), (1.4, [0.49, 0.097, 0.035]), (3.2, IRON)] {
                self.drum(vec3(x, h - dh, 0.), r + 0.1, 0.7, band);
            }
            self.drum(vec3(x, h - 4.7, 0.), r + 0.68, 0.31, INK);
            self.lamp(vec3(x, h + 0.53, 0.), Vec3::splat(0.32), RED);
        }
    }

    fn pipe_rack(&mut self) {
        for (x, color) in [(-0.46, ZINC), (0., IRON), (0.46, [0.51, 0.19, 0.029])] {
            let m = Mat4::from_scale_rotation_translation(
                vec3(0.39, 33., 0.39),
                Quat::from_rotation_x(FRAC_PI_2),
                vec3(x, 4., 0.),
            );
            self.d.part(
                Shape::Cylinder,
                Finish::Steel,
                self.space * m,
                color,
                [0.; 3],
            );
        }
        for i in -3..=3 {
            let z = i as f32 * 5.3;
            self.block(vec3(0., 1.82, z), vec3(0.43, 3.68, 0.55), IRON);
            self.block(vec3(0., 3.68, z), vec3(1.7, 0.29, 0.67), INK);
            self.block(vec3(0., 4., z), vec3(1.52, 0.54, 0.22), IRON);
            if i % 2 == 0 {
                self.lamp(vec3(-0.84, 3.67, z), vec3(0.17, 0.19, 0.49), AMBER);
            }
        }
    }

    fn waterfront(&mut self, side: u32) {
        // Each bank has its own stable layout. Lower roofs preserve the opening over the channel.
        let mut seed = 7919 + 631 * side;
        let mut rand = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.
        };
        if side % 2 == 0 {
            self.block(vec3(0., -1.66, -42.), vec3(130., 3.38, 46.), IRON);
        } else {
            self.block(vec3(0., -1.66, -40.25), vec3(38., 3.38, 49.5), IRON);
        }
        for i in 0..13 {
            let x = (i as f32 - 6.) * 8.5 + 2. * rand();
            let z = -39. - rand() * 21.;
            let height = if side == 0 && x.abs() < 14. { 7. } else { 27. };
            let h = 5. + rand().powi(2) * height;
            let w = 4. + 4. * rand();
            let shade = 0.35 + 0.97 * rand();
            self.block(vec3(x, h * 0.5, z), vec3(w, h, 7.), IRON.map(|c| c * shade));
            self.block(
                vec3(x + w * 0.17, h + 0.76, z),
                vec3(0.47 * w, 1.56, 4.7),
                INK,
            );
            self.block(
                vec3(x - w * 0.38, h * 0.5, z + 3.64),
                vec3(0.61, h, 0.44),
                INK,
            );
            if rand() < 0.39 {
                self.block(vec3(x, h + 3., z), vec3(0.16, 3.4, 0.16), IRON);
                self.lamp(vec3(x, h + 4.8, z), Vec3::splat(0.32), RED);
            }
            let glow = if rand() < 0.38 { AMBER } else { ICE };
            for j in 0..((h - 2.) / 1.55) as i32 {
                for k in -1..=1 {
                    if rand() < 0.36 {
                        let p = vec3(
                            x + w * (0.08 + 0.24 * k as f32),
                            h - 1.21 - 1.55 * j as f32,
                            z + 3.55,
                        );
                        let power = 0.08 + 0.46 * rand();
                        self.lamp(p, vec3(w * 0.16, 0.39, 0.16), glow.map(|c| c * power));
                    }
                }
            }
        }
    }
}
