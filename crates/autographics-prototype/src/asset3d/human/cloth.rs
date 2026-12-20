//! Three independently cut gores stitched into a shoulder cape.
//! Only the simulation cage carries mass. The lining, welts and piping
//! follow its surface, so they cannot drift apart when a seam is stretched.
use super::{smooth, Mesh, Profile, Rig};
use glam::{vec3, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

type Rgb = [f32; 3];
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cloth {
    /// Full hem width and shoulder-to-hem drop in metres at the 1.80 m rest size.
    pub width: f32,
    pub length: f32,
    pub color: Rgb,
    pub lining: Rgb,
    pub trim: Rgb,
    pub stiffness: f32,
    pub damping: f32,
    /// World acceleration in -Y (m/s²) and air velocity (m/s).
    pub gravity: f32,
    pub wind: [f32; 3],
}
impl Default for Cloth {
    fn default() -> Self {
        Self {
            width: 0.78,
            length: 0.67,
            color: [0.035, 0.135, 0.22],
            lining: [0.018, 0.042, 0.075],
            trim: [0.95, 0.54, 0.16],
            stiffness: 0.66,
            damping: 0.32,
            gravity: 9.81,
            wind: [2.6, 0.3, -3.8],
        }
    }
}
impl Cloth {
    pub fn validate(self) -> Result<(), String> {
        for (name, v, lo, hi) in [
            ("width", self.width, 0.5, 0.94),
            ("length", self.length, 0.36, 0.82),
            ("stiffness", self.stiffness, 0., 1.),
            ("damping", self.damping, 0., 1.),
            ("gravity", self.gravity, 0., 24.),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("cloth.{name} must be in {lo}..={hi}"));
            }
        }
        if !self.wind.iter().all(|v| (-16.0..=16.).contains(v)) {
            return Err("cloth.wind components must be in -16..=16 m/s".into());
        }
        if ![self.color, self.lining, self.trim]
            .iter()
            .flatten()
            .all(|v| (0.0..=1.).contains(v))
        {
            return Err("cloth colors must be linear RGB in 0..=1".into());
        }
        Ok(())
    }
}

const PANELS: usize = 3;
const COLS: usize = 6;
const ROWS: usize = 18;
const STRIDE: usize = COLS + 1;
const PATCH: usize = STRIDE * (ROWS + 1);
const POINTS: usize = PATCH * PANELS;
const STEP: f32 = 1. / 90.;
const RELAX_STEPS: usize = 16;
const ITERATIONS: usize = 6;

fn id(g: usize, x: usize, y: usize) -> usize {
    g * PATCH + y * STRIDE + x
}
fn pinned(i: usize) -> bool {
    i % PATCH < STRIDE
}
fn tint(c: Rgb, s: f32) -> Rgb {
    c.map(|v| (v * s).clamp(0., 1.))
}

#[derive(Debug)]
struct Link {
    a: usize,
    b: usize,
    rest: f32,
    compliance: f32,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    a: usize,
    b: usize,
    t: f32,
    offset: f32,
    inner: bool,
}
impl Sample {
    fn at(self, p: &[Vec3], n: &[Vec3]) -> (Vec3, Vec3) {
        let normal = n[self.a]
            .lerp(n[self.b], self.t)
            .try_normalize()
            .unwrap_or(n[self.a]);
        let center = p[self.a].lerp(p[self.b], self.t);
        (
            center + normal * self.offset,
            if self.inner { -normal } else { normal },
        )
    }
}

#[derive(Debug)]
struct BonePoint {
    bone: &'static str,
    rest: Vec3,
}
#[derive(Debug)]
struct Collider {
    a: BonePoint,
    b: BonePoint,
    radius: f32,
}

#[derive(Debug)]
pub(crate) struct Panel {
    first: usize,
    spec: Cloth,
    rest: Vec<Vec3>,
    links: Vec<Link>,
    stitches: Vec<(usize, usize)>,
    reach: Vec<f32>,
    samples: Vec<Sample>,
    colliders: Vec<Collider>,
    scale: f32,
}

fn normals(p: &[Vec3], stitches: &[(usize, usize)]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; POINTS];
    for g in 0..PANELS {
        for y in 0..ROWS {
            for x in 0..COLS {
                let a = id(g, x, y);
                for [i, j, k] in [[a, a + 1, a + 1 + STRIDE], [a, a + 1 + STRIDE, a + STRIDE]] {
                    let f = (p[j] - p[i]).cross(p[k] - p[i]);
                    n[i] += f;
                    n[j] += f;
                    n[k] += f;
                }
            }
        }
    }
    for &(a, b) in stitches {
        let sum = n[a] + n[b];
        n[a] = sum;
        n[b] = sum;
    }
    for v in &mut n {
        *v = v.try_normalize().unwrap_or(Vec3::NEG_Z);
    }
    n
}

// The first row follows both clavicles. The remaining rows only use
// these weights for initialization and static skinned interchange.
fn anchor(i: usize) -> (&'static str, f32) {
    let x = i / PATCH * COLS + i % PATCH % STRIDE;
    let u = x as f32 / (PANELS * COLS) as f32 * 2. - 1.;
    (
        if u >= 0. {
            "left_clavicle"
        } else {
            "right_clavicle"
        },
        0.9 * smooth(0.16, 0.97, u.abs()),
    )
}

struct Tailor<'a> {
    mesh: &'a mut Mesh,
    panel: &'a mut Panel,
    p: Vec<Vec3>,
    n: Vec<Vec3>,
}

impl Tailor<'_> {
    fn vertex(&mut self, s: Sample, uv: [f32; 2], color: Rgb) -> u32 {
        let (p, n) = s.at(&self.p, &self.n);
        let v = self.mesh.vertex(p, n, uv, color);
        let (clavicle, w) = anchor(s.a);
        let shoulder = w * smooth(1.29, 1.47, p.y);
        let chest = smooth(1.08, 1.30, p.y);
        let hip = 1. - smooth(0.93, 1.095, p.y);
        self.mesh.weights(
            v,
            &[
                (clavicle, shoulder),
                ("chest", chest - shoulder),
                ("spine", 1. - chest - hip),
                ("pelvis", hip),
            ],
        );
        self.panel.samples.push(s);
        v
    }

    fn face(&mut self, g: usize, inside: bool) {
        let base = self.mesh.p.len() as u32;
        let spec = self.panel.spec;
        let color = if inside { spec.lining } else { spec.color };
        for y in 0..=ROWS {
            for x in 0..=COLS {
                let a = id(g, x, y);
                let u = x as f32 / COLS as f32;
                let v = y as f32 / ROWS as f32;
                let shade = if x == 0 || x == COLS {
                    0.74
                } else if g == 1 {
                    1.12
                } else {
                    1.
                };
                let trim = if y == 0 {
                    0.60
                } else if y == ROWS {
                    0.8
                } else {
                    1.
                };
                // Six cut faces occupy separate rectangles in the cloth strip.
                let uv = [
                    (g as f32 + 0.008 + 0.984 * u) / 3.,
                    if inside { 0.45 + 0.43 * v } else { 0.43 * v },
                ];
                self.vertex(
                    Sample {
                        a,
                        b: a,
                        t: 0.,
                        offset: if inside { -0.0015 } else { 0.0015 },
                        inner: inside,
                    },
                    uv,
                    tint(color, shade * trim),
                );
                if x > 0 && y > 0 {
                    let d = base + (y * STRIDE + x) as u32;
                    self.mesh
                        .quad(d - STRIDE as u32 - 1, d - STRIDE as u32, d, d - 1, inside);
                }
            }
        }
    }

    // Two narrow rows around an edge. Set wall=true to join the outer
    // surface and lining across the hem with a physical thickness.
    fn tape(
        &mut self,
        edge: impl Iterator<Item = (usize, usize)>,
        span: [f32; 2],
        color: Rgb,
        flip: bool,
        wall: bool,
    ) {
        let start = self.mesh.p.len() as u32;
        for (k, (a, b)) in edge.enumerate() {
            for (j, &t) in span.iter().enumerate() {
                let offset = if wall {
                    if j == 0 {
                        0.0015
                    } else {
                        -0.0015
                    }
                } else {
                    0.0026
                };
                let uv = [k as f32 / ROWS as f32, 0.92 + 0.075 * j as f32];
                self.vertex(
                    Sample {
                        a,
                        b,
                        t,
                        offset,
                        inner: wall && j == 1,
                    },
                    uv,
                    tint(color, if j == 0 { 1. } else { 0.83 }),
                );
            }
            if k > 0 {
                let d = start + (k * 2) as u32;
                self.mesh.quad(d - 2, d - 1, d + 1, d, flip);
            }
        }
    }

    fn trim(&mut self) {
        let spec = self.panel.spec;
        for g in 0..PANELS {
            for x in [0, COLS] {
                let edge = || {
                    (0..=ROWS).map(|y| (id(g, x, y), id(g, if x == 0 { 1 } else { COLS - 1 }, y)))
                };
                let outer = (g == 0 && x == 0) || (g == PANELS - 1 && x == COLS);
                if outer {
                    self.tape(edge(), [0., 0.], spec.lining, x == 0, true);
                    self.tape(edge(), [0., 0.24], spec.trim, x != 0, false);
                    self.tape(edge(), [0.35, 0.405], spec.trim, x != 0, false);
                } else {
                    self.tape(edge(), [0., 0.060], tint(spec.trim, 0.60), x != 0, false);
                }
            }
            let hem = || (0..=COLS).map(|x| (id(g, x, ROWS), id(g, x, ROWS - 1)));
            self.tape(hem(), [0., 0.], spec.lining, true, true);
            self.tape(hem(), [0., 0.26], spec.trim, false, false);
            self.tape(hem(), [0.4, 0.48], spec.trim, false, false);
            self.tape(
                (0..=COLS).map(|x| (id(g, x, 0), id(g, x, 1))),
                [0., 0.],
                spec.lining,
                false,
                true,
            );
        }
    }
}

pub(super) fn append(mesh: &mut Mesh, profile: Profile) -> Result<Option<Panel>, String> {
    let Some(spec) = profile.cloth else {
        return Ok(None);
    };
    spec.validate()?;
    let body = profile.body;
    let scale = body.height / 1.8;
    // Measure the back of the already shaped garment in each body band.
    // Exclude hair and the head, which are separate regions.
    let end = mesh
        .regions
        .iter()
        .find(|r| r.name == "face_skin")
        .map_or(mesh.p.len(), |r| r.first);
    let depth = |lo: f32, hi: f32| {
        mesh.p[..end]
            .iter()
            .chain(
                mesh.regions
                    .iter()
                    .filter(|r| r.name.starts_with("garment"))
                    .flat_map(|r| &mesh.p[r.first..r.first + r.count]),
            )
            .filter(|p| p.x.abs() < 0.155 && p.y >= lo && p.y <= hi)
            .map(|p| -p.z)
            .fold(0.09, f32::max)
    };
    let collar = depth(1.458, 1.515);
    let shoulder = depth(1.22, 1.458);
    let waist = depth(1.04, 1.22);
    let hip = depth(0.85, 1.04);
    let point = |bone, p| BonePoint {
        bone,
        rest: body.map(p),
    };
    let mut colliders = Vec::new();
    let mut capsule = |a, b, radius| colliders.push(Collider { a, b, radius });
    let chest = || point("chest", vec3(0., 1.35, 0.016));
    let ribs = || point("chest", vec3(0., 1.22, 0.016));
    let belt = || point("spine", vec3(0., 1.04, 0.016));
    let pelvis = || point("pelvis", vec3(0., 0.91, 0.016));
    let posterior = |d: f32| (d + 0.027) * scale * body.depth;
    capsule(chest(), ribs(), posterior(shoulder));
    capsule(ribs(), belt(), posterior(waist.max(shoulder * 0.91)));
    capsule(
        belt(),
        pelvis(),
        posterior(hip.max(waist)) * (1. + (body.waist - 1.) * 0.47),
    );
    let anatomy = profile.anatomy.unwrap_or_default();
    for (s, upper, fore, thigh) in [
        (1., "left_upper_arm", "left_forearm", "left_thigh"),
        (-1., "right_upper_arm", "right_forearm", "right_thigh"),
    ] {
        let arm_scale = scale * body.depth.max(1.) * anatomy.arms.max(1.);
        let allowance = profile.garment.map_or(0., |g| g.ease + g.thickness);
        let elbow = vec3(s * 0.477, 1.456, 0.);
        capsule(
            point(upper, vec3(s * 0.190, 1.456, 0.)),
            point(upper, elbow),
            (0.092 + allowance) * arm_scale,
        );
        capsule(
            point(fore, elbow),
            point(fore, vec3(s * 0.737, 1.456, 0.)),
            (0.064 + allowance) * arm_scale,
        );
        capsule(
            point(thigh, vec3(s * 0.093, 0.90, 0.)),
            point(thigh, vec3(s * 0.093, 0.56, 0.022)),
            0.114 * scale * body.depth * anatomy.legs.max(1.),
        );
    }
    let mut p = Vec::with_capacity(POINTS);
    let mut stitches = Vec::new();
    for g in 0..PANELS {
        for y in 0..=ROWS {
            let v = y as f32 / ROWS as f32;
            if g > 0 {
                stitches.push((id(g - 1, COLS, y), id(g, 0, y)));
            }
            for x in 0..=COLS {
                let u = (g * COLS + x) as f32 / (PANELS * COLS) as f32 * 2. - 1.;
                let flare = 0.19 + v * (0.5 * spec.width - 0.19);
                let top = 1.499 - 0.019 * u * u;
                let drop = v * spec.length * (1. - 0.115 * u * u * v * v);
                let arch = collar + 0.006 - 0.012 * u * u;
                let low = shoulder.max(waist).max(hip) + 0.043 + 0.095 * v;
                let folds = 0.016 * v.sqrt() * (TAU * 3. * u + 0.65 * v).cos();
                let back = arch + (low - arch) * smooth(0., 0.16, drop) + folds;
                p.push(vec3(u * flare, top - drop, -back));
            }
        }
    }
    let rest: Vec<_> = p.iter().map(|&p| body.map(p)).collect();
    let mut reach = vec![0.; POINTS];
    let mut links = Vec::new();
    let k = 1. - spec.stiffness;
    let mut link = |a: usize, b: usize, c: f32| {
        links.push(Link {
            a,
            b,
            rest: rest[a].distance(rest[b]),
            compliance: c,
        });
    };
    for g in 0..PANELS {
        for y in 0..=ROWS {
            for x in 0..=COLS {
                let a = id(g, x, y);
                if x > 0 {
                    link(a, a - 1, 0.000001 + 0.000008 * k);
                }
                if y > 0 {
                    reach[a] = reach[a - STRIDE] + rest[a].distance(rest[a - STRIDE]);
                    link(a, a - STRIDE, 0.000001 + 0.000008 * k);
                    if x > 0 {
                        link(a, a - STRIDE - 1, 0.00002 + 0.00007 * k);
                    }
                    if x < COLS {
                        link(a, a - STRIDE + 1, 0.00002 + 0.00007 * k);
                    }
                }
                if y > 1 {
                    link(a, a - 2 * STRIDE, 0.00014 + 0.003 * k * k);
                }
                if x > 1 {
                    link(a, a - 2, 0.00014 + 0.003 * k * k);
                }
                // A cross-seam bend link stops a stitched edge becoming a hinge.
                if g > 0 && x == 0 {
                    link(a + 1, id(g - 1, COLS - 1, y), 0.00016 + 0.003 * k * k);
                }
            }
        }
    }
    let n = normals(&p, &stitches);
    let mut panel = Panel {
        first: mesh.p.len(),
        spec,
        rest,
        links,
        stitches,
        reach,
        samples: vec![],
        colliders,
        scale,
    };
    mesh.zone(7);
    let mut tailor = Tailor {
        mesh,
        panel: &mut panel,
        p,
        n,
    };
    for g in 0..PANELS {
        tailor.face(g, false);
        tailor.face(g, true);
    }
    tailor.trim();
    mesh.region(
        "cape",
        &[
            "chest",
            "spine",
            "pelvis",
            "left_clavicle",
            "right_clavicle",
        ],
    );
    Ok(Some(panel))
}
#[derive(Clone, Copy, PartialEq)]
struct Capsule {
    a: Vec3,
    b: Vec3,
    r: f32,
}
impl Capsule {
    fn closest(self, p: Vec3) -> Vec3 {
        let ab = self.b - self.a;
        self.a + ab * ((p - self.a).dot(ab) / ab.length_squared().max(1e-10)).clamp(0., 1.)
    }
    fn project(self, p: &mut Vec3) {
        let q = self.closest(*p);
        let d = *p - q;
        if d.length_squared() < self.r * self.r {
            let axis = (self.b - self.a).normalize_or_zero();
            let rear = Vec3::NEG_Z + axis.z * axis;
            let fallback = if rear.length_squared() > 0.001 {
                rear
            } else {
                Vec3::X - axis.x * axis
            };
            *p = q + d.try_normalize().unwrap_or_else(|| fallback.normalize()) * self.r;
        }
    }
}

struct Frame {
    time: f32,
    root: Mat4,
    anchors: Vec<Vec3>,
    capsules: Vec<Capsule>,
}
impl Frame {
    fn rebase(&mut self, m: Mat4) {
        for p in &mut self.anchors {
            *p = m.transform_point3(*p);
        }
        for c in &mut self.capsules {
            c.a = m.transform_point3(c.a);
            c.b = m.transform_point3(c.b);
        }
    }
}

#[derive(Default)]
pub(crate) struct Simulation {
    points: Vec<Vec3>,
    velocity: Vec<Vec3>,
    previous: Option<Frame>,
}

impl Simulation {
    /// Advance one actor. Input palettes map rest positions to the current
    /// mesh-local pose. Carry inertia across root motion, but leave rendering
    /// in local space so the host applies the root exactly once.
    pub(crate) fn step(
        &mut self,
        panel: &Panel,
        rig: &Rig,
        palette: &[Mat4],
        root: Mat4,
        time: f32,
    ) -> Result<(usize, Vec<[f32; 3]>, Vec<[f32; 3]>), String> {
        if !root.is_finite()
            || root.determinant() == 0.
            || !time.is_finite()
            || time < 0.
            || palette.len() != rig.bone_count()
            || palette.iter().any(|m| !m.is_finite())
        {
            return Err("invalid cloth transform, clock or palette".into());
        }
        let inverse = root.inverse();
        if !inverse.is_finite() {
            return Err("singular cloth root".into());
        }
        let joint = |name: &str| {
            rig.bone_index(name)
                .and_then(|i| palette.get(i))
                .copied()
                .ok_or_else(|| format!("cloth requires human joint '{name}'"))
        };
        let (chest, spine, hip) = (joint("chest")?, joint("spine")?, joint("pelvis")?);
        let mut anchors = Vec::with_capacity(PANELS * STRIDE);
        for g in 0..PANELS {
            for x in 0..=COLS {
                let i = id(g, x, 0);
                let (bone, w) = anchor(i);
                let p = panel.rest[i];
                anchors.push(
                    chest
                        .transform_point3(p)
                        .lerp(joint(bone)?.transform_point3(p), w),
                );
            }
        }
        let mut capsules = Vec::with_capacity(panel.colliders.len());
        for c in &panel.colliders {
            capsules.push(Capsule {
                a: joint(c.a.bone)?.transform_point3(c.a.rest),
                b: joint(c.b.bone)?.transform_point3(c.b.rest),
                r: c.radius,
            });
        }
        let frame = Frame {
            time,
            root,
            anchors,
            capsules,
        };
        if let Some(old) = &self.previous {
            if old.time == time
                && old.root == root
                && old.anchors == frame.anchors
                && old.capsules == frame.capsules
            {
                return Ok(self.draw(panel));
            }
        }
        let mut previous = self.previous.take();
        let dt = previous.as_ref().map_or(0., |p| time - p.time);
        // A seek has no intervening poses to integrate. Recreate a settled
        // state from the supplied pose instead of extrapolating stale speeds.
        let mut reset = !(0.000001..=0.25).contains(&dt);
        if !reset {
            if let Some(old) = &mut previous {
                let transform = inverse * old.root;
                old.rebase(transform);
                reset = old
                    .anchors
                    .iter()
                    .zip(&frame.anchors)
                    .any(|(a, b)| a.distance_squared(*b) > 0.65 * 0.65);
                if !reset {
                    for (p, v) in self.points.iter_mut().zip(&mut self.velocity) {
                        *p = transform.transform_point3(*p);
                        *v = transform.transform_vector3(*v);
                    }
                }
            }
        }
        let (count, h) = if reset {
            self.points.clear();
            for (i, &p) in panel.rest.iter().enumerate() {
                let v = (i % PATCH / STRIDE) as f32 / ROWS as f32;
                let q = chest
                    .transform_point3(p)
                    .lerp(spine.transform_point3(p), smooth(0.15, 0.60, v))
                    .lerp(hip.transform_point3(p), smooth(0.60, 0.95, v));
                self.points.push(q);
            }
            self.velocity = vec![Vec3::ZERO; POINTS];
            (RELAX_STEPS, STEP)
        } else {
            let n = (dt / STEP).ceil().max(1.) as usize;
            (n, dt / n as f32)
        };
        let before = if reset {
            &frame
        } else {
            previous.as_ref().unwrap()
        };
        let mut contacts = frame.capsules.clone();
        let mut pins = frame.anchors.clone();
        let mut lambda = vec![0.; panel.links.len()];
        let gravity = inverse
            .transform_vector3(Vec3::NEG_Y * panel.spec.gravity)
            .clamp_length_max(48.);
        let wind = inverse
            .transform_vector3(Vec3::from(panel.spec.wind))
            .clamp_length_max(24.);
        let retention = (-h * (0.4 + panel.spec.damping * 10.)).exp();
        let mut old = vec![Vec3::ZERO; POINTS];
        for sub in 0..count {
            let f = (sub + 1) as f32 / count as f32;
            let clock = time - (count - 1 - sub) as f32 * h;
            for (i, c) in contacts.iter_mut().enumerate() {
                c.a = before.capsules[i].a.lerp(frame.capsules[i].a, f);
                c.b = before.capsules[i].b.lerp(frame.capsules[i].b, f);
            }
            for (i, p) in pins.iter_mut().enumerate() {
                *p = before.anchors[i].lerp(frame.anchors[i], f);
            }
            old.copy_from_slice(&self.points);
            let n = normals(&old, &panel.stitches);
            for i in 0..POINTS {
                if pinned(i) {
                    self.points[i] = pins[i / PATCH * STRIDE + i % PATCH];
                    continue;
                }
                let gust = 1.
                    + 0.23 * (clock * 5.7 + old[i].x * 4. + old[i].y * 5.).sin()
                    + 0.16 * (clock * 2.4 + 1.).cos();
                let air = wind * gust - self.velocity[i];
                let speed = air.dot(n[i]);
                let drag = (n[i] * (speed * speed.abs() * 0.58) + air * 0.33).clamp_length_max(42.);
                self.points[i] += self.velocity[i] * h + (gravity + drag) * h * h;
            }
            lambda.fill(0.);
            for iteration in 0..ITERATIONS {
                let len = panel.links.len();
                for j in 0..len {
                    let k = if iteration % 2 == 0 { j } else { len - 1 - j };
                    let link = &panel.links[k];
                    let (a, b) = (link.a, link.b);
                    let d = self.points[a] - self.points[b];
                    let length = d.length();
                    if length < 1e-7 {
                        continue;
                    }
                    let wa = if pinned(a) { 0. } else { 1. };
                    let wb = if pinned(b) { 0. } else { 1. };
                    let alpha = link.compliance / (h * h);
                    let dl = (-(length - link.rest) - alpha * lambda[k]) / (wa + wb + alpha);
                    lambda[k] += dl;
                    let change = d * (dl / length);
                    self.points[a] += change * wa;
                    self.points[b] -= change * wb;
                }
                for &(a, b) in &panel.stitches {
                    let joined = (self.points[a] + self.points[b]) * 0.5;
                    self.points[a] = joined;
                    self.points[b] = joined;
                }
                for (i, p) in self.points.iter_mut().enumerate() {
                    if pinned(i) {
                        continue;
                    }
                    let top = pins[i / PATCH * STRIDE + i % STRIDE];
                    *p = top + (*p - top).clamp_length_max(panel.reach[i] * 1.09 + 0.008);
                    for &c in &contacts {
                        c.project(p);
                    }
                }
            }
            for i in 0..POINTS {
                self.velocity[i] =
                    ((self.points[i] - old[i]) * (retention / h)).clamp_length_max(4.5);
                if !self.points[i].is_finite() || !self.velocity[i].is_finite() {
                    return Err("invalid cloth simulation state".into());
                }
            }
        }
        self.previous = Some(frame);
        Ok(self.draw(panel))
    }

    fn draw(&self, panel: &Panel) -> (usize, Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let n = normals(&self.points, &panel.stitches);
        let mut positions = Vec::with_capacity(panel.samples.len());
        let mut normals = Vec::with_capacity(panel.samples.len());
        for &sample in &panel.samples {
            let (p, n) = Sample {
                offset: sample.offset * panel.scale,
                ..sample
            }
            .at(&self.points, &n);
            positions.push(p.to_array());
            normals.push(n.to_array());
        }
        (panel.first, positions, normals)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{body, motion, Top, Wardrobe};
    use super::*;

    fn setup() -> (Mesh, Panel, Rig) {
        let profile = Profile {
            cloth: Some(Default::default()),
            anatomy: Some(Default::default()),
            wardrobe: Wardrobe {
                top: Some(Top::Parka),
                ..Default::default()
            },
            ..Default::default()
        };
        let joints = motion::joints(profile.face);
        let mut m = Mesh::new(&joints);
        body::build(&mut m, profile);
        m.compact();
        super::super::anatomy::shape(&mut m, profile).unwrap();
        let panel = append(&mut m, profile).unwrap().unwrap();
        let points = joints
            .into_iter()
            .map(|(name, _, p)| (name, profile.body.map(p.into()).to_array()))
            .collect();
        let rig = motion::skeleton([[-1., 0., -1.], [1., 2., 1.]], &points).unwrap();
        (m, panel, rig)
    }

    fn palette(rig: &Rig, clip: &str, t: f32) -> Vec<Mat4> {
        rig.sample(clip, t)
            .unwrap()
            .into_iter()
            .zip(rig.sample("", 0.).unwrap())
            .map(|(a, b)| a * b.inverse())
            .collect()
    }

    #[test]
    fn cape_is_opt_in_and_bounded() {
        let mut m = Mesh::new(&motion::joints(Default::default()));
        assert!(append(&mut m, Profile::default()).unwrap().is_none() && m.p.is_empty());
        for spec in [
            Cloth {
                wind: [0., 17., 0.],
                ..Default::default()
            },
            Cloth {
                width: f32::NAN,
                ..Default::default()
            },
            Cloth {
                length: 2.,
                ..Default::default()
            },
            Cloth {
                stiffness: -1.,
                ..Default::default()
            },
            Cloth {
                lining: [2., 0., 0.],
                ..Default::default()
            },
        ] {
            assert!(spec.validate().is_err());
        }
        assert!(serde_json::from_str::<Cloth>(r#"{"winds":3}"#).is_err());
    }

    #[test]
    fn stitched_pattern_includes_lining_and_normalized_static_skin() {
        let (mesh, panel, _) = setup();
        assert_eq!(panel.first + panel.samples.len(), mesh.p.len());
        assert_eq!(panel.stitches.len(), (ROWS + 1) * (PANELS - 1));
        for &(a, b) in &panel.stitches {
            assert_eq!(panel.rest[a], panel.rest[b]);
        }
        assert!(panel.samples.len() > 2 * POINTS);
        for i in panel.first..mesh.p.len() {
            let [u, v] = mesh.uv[i];
            assert!((0.5..=1.).contains(&u) && (0.88..=1.).contains(&v));
            assert!((mesh.skin.rows[i].weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
        }
        let i = panel.first;
        assert!(mesh.n[i].dot(mesh.n[i + PATCH]) < -0.99);
        assert!(mesh.p[i].distance(mesh.p[i + PATCH]) > 0.002);
    }

    #[test]
    fn pose_collision_pins_and_clock_reset() {
        let (_, panel, rig) = setup();
        let mut sim = Simulation::default();
        let p = palette(&rig, "wave", 0.18);
        let first = sim.step(&panel, &rig, &p, Mat4::IDENTITY, 0.).unwrap();
        assert_eq!(first.0, panel.first);
        assert_eq!(first.1.len(), panel.samples.len());
        let next = sim.step(&panel, &rig, &p, Mat4::IDENTITY, 0.1).unwrap();
        assert!(first
            .1
            .iter()
            .zip(&next.1)
            .any(|(a, b)| Vec3::from(*a).distance(Vec3::from(*b)) > 0.001));
        assert_eq!(
            sim.step(&panel, &rig, &p, Mat4::IDENTITY, 0.1).unwrap(),
            next
        );
        let frame = sim.previous.as_ref().unwrap();
        for &(a, b) in &panel.stitches {
            assert!(sim.points[a].distance(sim.points[b]) < 1e-5);
        }
        for (i, point) in sim.points.iter().enumerate() {
            if pinned(i) {
                let k = i / PATCH * STRIDE + i % STRIDE;
                assert!(frame.anchors[k].distance(*point) < 1e-5);
            } else {
                for &contact in &frame.capsules {
                    assert!(contact.closest(*point).distance(*point) >= contact.r - 0.002);
                }
            }
        }
        let squat = palette(&rig, "squat", 1.);
        let root = Mat4::from_translation(Vec3::X * 3.);
        let jump = sim.step(&panel, &rig, &squat, root, 1.).unwrap();
        let again = Simulation::default()
            .step(&panel, &rig, &squat, root, 1.)
            .unwrap();
        assert_eq!(jump, again);
        assert!(jump
            .2
            .iter()
            .all(|n| (Vec3::from(*n).length() - 1.).abs() < 0.0001));
        assert_eq!(
            first,
            sim.step(&panel, &rig, &p, Mat4::IDENTITY, 0.).unwrap()
        );
        assert!(sim.step(&panel, &rig, &p, Mat4::ZERO, 0.1).is_err());
        assert!(sim.step(&panel, &rig, &[], Mat4::IDENTITY, 0.1).is_err());
    }
}
