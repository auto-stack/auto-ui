//! Optional Wave2 character viewer, configured alongside main.at.
use super::*;
#[derive(serde::Deserialize)]
struct Config {
    actor: String,
    radius: f32,
    obstacles: Vec<[f32; 3]>,
    #[serde(default)]
    start_follow: bool,
}
pub struct Viewer {
    config: Config,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    facing: f32,
    distance: f32,
    follow: bool,
    spin: bool,
    jump: f32,
    pose: usize,
    clip: &'static str,
    from: &'static str,
    blend: f32,
    hidden: bool,
}
impl Viewer {
    pub fn open(project: &Path) -> Result<Option<Self>, String> {
        let path = project.join("actor_view.json");
        if !path.is_file() {
            return Ok(None);
        }
        let config: Config = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if config.radius <= 0.0 || config.obstacles.iter().any(|p| p[2] <= 0.0) {
            return Err("invalid actor_view radius".into());
        }
        let mut v = Self {
            config,
            pos: Vec3::ZERO,
            yaw: 0.,
            pitch: 0.13,
            facing: 2.14,
            distance: 4.15,
            follow: false,
            spin: false,
            jump: 0.,
            pose: 0,
            clip: "Idle",
            from: "Idle",
            blend: 1.,
            hidden: false,
        };
        if v.config.start_follow {
            v.press(KeyCode::Tab);
        }
        Ok(Some(v))
    }
    pub fn press(&mut self, key: KeyCode) {
        use KeyCode::*;
        match key {
            Tab => {
                self.follow = !self.follow;
                self.spin = false;
                self.jump = 0.;
                self.pose = 0;
                if self.follow {
                    self.facing = self.yaw;
                    self.pitch = 0.17;
                    self.distance = 5.18;
                } else {
                    self.yaw = self.facing - 2.14;
                    self.pitch = 0.13;
                    self.distance = 4.15;
                }
            }
            KeyH => self.hidden = !self.hidden,
            KeyR => {
                self.pos = Vec3::ZERO;
                self.facing = 2.14;
                self.yaw = 0.;
                self.pitch = 0.13;
                self.distance = 4.15;
                self.pose = 0;
                self.jump = 0.;
                self.follow = false;
                self.spin = false;
            }
            Space if self.jump <= 0. => self.jump = 1.405,
            KeyF if !self.follow => self.spin = !self.spin,
            Digit1 => self.pose = 0,
            Digit2 => self.pose = 1,
            Digit3 => self.pose = 2,
            Digit4 => self.pose = 3,
            _ => {}
        }
    }
    // Exercise the real controller for reproducible renderer captures.
    pub fn smoke_step(
        &mut self,
        f: u32,
        dt: f32,
        scene: &mut LightingEnvSession,
    ) -> Result<(), String> {
        use KeyCode::*;
        let mut held = HashSet::new();
        if f == 30 && !self.follow {
            self.press(Tab);
        }
        if (30..365).contains(&f) {
            held.insert(KeyW);
        }
        if (70..365).contains(&f) {
            held.insert(ShiftLeft);
        }
        if f == 260 {
            self.press(Space);
        }
        if f == 370 {
            self.press(KeyR);
        }
        let mut input = CameraControlInput::default();
        if (370..610).contains(&f) {
            input.look.x = std::f32::consts::TAU / (240.0 * 0.005);
        }
        self.update(dt, input, &held, scene)
    }
    pub fn label(&self) -> (&'static str, &'static str) {
        if self.hidden {
            return ("", "");
        }
        if self.follow {
            ("JADE GROVE    /    TRAIL","TAB   Orbit      WASD   Move      SHIFT   Run      SPACE   Leap      Drag   Look      R   Reset      H   Hide")
        } else {
            ("JADE GROVE    /    ORBIT","TAB   Explore      Drag   Orbit      Wheel   Zoom      F   Auto      1–4   Poses      SPACE   Leap      H   Hide")
        }
    }
    fn walk(&mut self, offset: Vec3) {
        let mut p = (self.pos + offset).clamp_length_max(self.config.radius);
        for &[x, z, r] in &self.config.obstacles {
            let c = Vec3::new(x, 0., z);
            let d = p - c;
            if d.length_squared() < (r + 0.38).powi(2) {
                p = c + d.normalize_or(Vec3::X) * (r + 0.38);
            }
        }
        self.pos = p.clamp_length_max(self.config.radius);
    }
    pub fn update(
        &mut self,
        dt: f32,
        input: CameraControlInput,
        held: &HashSet<KeyCode>,
        scene: &mut LightingEnvSession,
    ) -> Result<(), String> {
        use KeyCode::*;
        let axis = |a, b| i32::from(held.contains(&a)) as f32 - i32::from(held.contains(&b)) as f32;
        let dt = dt.min(0.08);
        if input.look.length_squared() > 0.0 {
            self.spin = false
        }
        self.yaw += input.look.x * if self.follow { -0.005 } else { 0.005 }
            + dt * (axis(ArrowLeft, ArrowRight) * 1.6 + if self.spin { 0.34 } else { 0. });
        self.pitch =
            (self.pitch + input.look.y * 0.004 + axis(ArrowUp, ArrowDown) * dt).clamp(-0.2, 1.25);
        self.distance = (self.distance * (-input.wheel * 0.105).exp()).clamp(1.25, 8.5);
        let forward = Vec3::new(self.yaw.sin(), 0., self.yaw.cos());
        let right = forward.cross(Vec3::Y);
        let dir = (forward * axis(KeyW, KeyS) + right * axis(KeyD, KeyA)).normalize_or_zero();
        let mut next = ["Idle", "Walk", "Run", "Graze"][self.pose];
        if self.follow {
            next = "Idle";
            if dir != Vec3::ZERO {
                let run = held.contains(&ShiftLeft) || held.contains(&ShiftRight);
                let old = self.pos;
                self.walk(dir * dt * if run { 3.6 } else { 1.2 });
                if self.pos.distance_squared(old) > 1e-9 {
                    next = if run { "Run" } else { "Walk" };
                }
                let diff = dir.x.atan2(dir.z) - self.facing;
                self.facing += diff.sin().atan2(diff.cos()) * (1. - (-dt * 14.).exp());
            }
        }
        if self.jump > 0. {
            next = "Jump";
            self.jump -= dt;
        }
        let changed = next != self.clip;
        if changed {
            self.from = self.clip;
            self.clip = next;
            self.blend = if next == "Jump" || self.from == "Jump" {
                1.
            } else {
                0.
            };
        }
        self.blend = (self.blend + dt * 5.5).min(1.);
        let (base, to) = if self.blend < 1. {
            (self.from, Some(next))
        } else {
            (next, None)
        };
        if !scene.set_deform_actor_clip(
            &self.config.actor,
            Some(base),
            to,
            self.blend,
            next != "Jump",
            changed && next == "Jump",
        ) {
            return Err(format!("missing deform actor {}", self.config.actor));
        }
        let pos = self.pos
            + Vec3::Y
                * if self.pos.length() < 3.3 {
                    0.042
                } else {
                    0.006
                };
        scene.set_node_pose(
            &self.config.actor,
            pos,
            glam::Quat::from_rotation_y(self.facing),
            Vec3::ONE,
        );
        let focus = pos
            + Vec3::Y
                * (if self.follow { 1.37 } else { 1.27 } + if next == "Jump" { 0.32 } else { 0. });
        let mut target = focus
            + if self.follow {
                right * 0.82 + forward * 0.57
            } else {
                Vec3::ZERO
            };
        let mut eye =
            target + (Vec3::Y * self.pitch.sin() - forward * self.pitch.cos()) * self.distance;
        // Clip against trunks and columns before they can obscure the subject.
        let ray = eye - focus;
        for &[x, z, r] in &self.config.obstacles {
            let to = Vec3::new(x, focus.y, z) - focus;
            let flat = Vec3::new(ray.x, 0., ray.z);
            let t = (to.dot(flat) / flat.length_squared().max(1e-5)).clamp(0., 1.);
            let h = (r + 0.14).powi(2) - (flat * t - to).length_squared();
            if h > 0. {
                let f = (t - h.sqrt() / flat.length().max(0.01)).max(0.17);
                if f * ray.length() < eye.distance(focus) {
                    eye = focus + ray * f;
                    target = focus;
                }
            }
        }
        eye.y = eye.y.max(0.32);
        scene.set_camera_pose_override(Some((eye, target)));
        scene.set_directional_shadow(DirectionalShadowDef::admit(self.pos, 20., 0.0011, 0.65).ok());
        scene.set_stylized_cel_rim(0.56);
        Ok(())
    }
}
pub fn overlay(labels: (&'static str, &'static str)) -> SurfaceElement<'static, String> {
    if labels.0.is_empty() {
        return Space::new().into();
    }
    let tag = |msg: &'static str, size| {
        container(text(msg).size(size).color(Color::from_rgb8(255, 249, 219)))
            .padding([9, 16])
            .style(|_| iced::widget::container::Style {
                background: Some(Background::Color(Color::from_rgba8(12, 43, 45, 0.79))),
                border: Border {
                    radius: 16.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
    };
    container(
        iced::widget::column![
            tag(labels.0, 14),
            Space::new().height(Length::Fill),
            container(tag(labels.1, 14))
                .width(Length::Fill)
                .align_x(Alignment::Center)
        ]
        .height(Length::Fill),
    )
    .padding(22)
    .into()
}
