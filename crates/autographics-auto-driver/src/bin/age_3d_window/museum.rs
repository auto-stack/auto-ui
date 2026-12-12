use agp::host::iced_surface::SurfaceElement;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::Camera3d;
use glam::{Quat, Vec2, Vec3};
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Color, Length};

use super::audio::SceneAudio;
use super::{hud_panel_style, LightingEnvSession};

fn default_splat_id() -> String {
    "star_relic".into()
}
fn default_beacon_node() -> String {
    "exhibit_beacon".into()
}
fn default_splat_scale() -> f32 {
    1.15
}
fn default_opacity_scale() -> f32 {
    1.0
}
fn default_hall_radius() -> f32 {
    5.8
}
fn default_exhibits() -> Vec<ExhibitSpec> {
    vec![
        ExhibitSpec {
            name: "STAR RELIC 3DGS".into(),
            subtitle: "32,768 GPU Radix-Sorted Gaussians".into(),
            position: [0.0, 1.15, 0.0],
        },
        ExhibitSpec {
            name: "REFRACTIVE VITRINE".into(),
            subtitle: "Chromatic Dispersion Glass (IOR 1.52)".into(),
            position: [-2.1, 1.15, 0.0],
        },
        ExhibitSpec {
            name: "CRYSTAL RIG STATUE".into(),
            subtitle: "Keyframe Blend + Morph Synthesis".into(),
            position: [2.2, 1.15, 0.0],
        },
    ]
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct ExhibitSpec {
    pub name: String,
    pub subtitle: String,
    pub position: [f32; 3],
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct MuseumManifest {
    #[serde(default = "default_splat_id")]
    pub splat_id: String,
    #[serde(default = "default_beacon_node")]
    pub beacon_node: String,
    #[serde(default = "default_splat_scale")]
    pub splat_scale: f32,
    #[serde(default = "default_opacity_scale")]
    pub opacity_scale: f32,
    #[serde(default)]
    pub require_night: bool,
    #[serde(default = "default_hall_radius")]
    pub hall_radius: f32,
    #[serde(default = "default_exhibits")]
    pub exhibits: Vec<ExhibitSpec>,
}

impl Default for MuseumManifest {
    fn default() -> Self {
        Self {
            splat_id: default_splat_id(),
            beacon_node: default_beacon_node(),
            splat_scale: default_splat_scale(),
            opacity_scale: default_opacity_scale(),
            require_night: false,
            hall_radius: default_hall_radius(),
            exhibits: default_exhibits(),
        }
    }
}

#[derive(Clone)]
pub(super) struct MuseumHudState {
    pub manifest: MuseumManifest,
    pub stage_index: usize,
    pub stage_count: usize,
    pub stage_name: String,
    pub stage_difficulty: String,
    pub focus_pos: Vec3,
    pub target_exhibit: Option<usize>,
    pub inspected: Vec<bool>,
    pub splat_scale: f32,
    pub opacity_scale: f32,
    pub gpu_sort: bool,
    pub depth_test: bool,
    pub tuned_params: bool,
    pub night_mode: bool,
    pub night_toggled: bool,
    pub night_factor: f32,
    pub splat_count: u32,
    pub inspect_cd: f32,
    pub victory: bool,
    pub time_elapsed: f32,
    pub score: u32,
}

impl MuseumHudState {
    pub fn from_manifest(manifest: Option<&MuseumManifest>) -> Self {
        let m = manifest.cloned().unwrap_or_default();
        let n = m.exhibits.len();
        let focus_pos = m
            .exhibits
            .first()
            .map(|e| Vec3::from_array(e.position))
            .unwrap_or(Vec3::new(0.0, 1.2, 0.0));
        Self {
            splat_scale: m.splat_scale,
            opacity_scale: m.opacity_scale,
            manifest: m,
            stage_index: 0,
            stage_count: 1,
            stage_name: "Star Rotunda".into(),
            stage_difficulty: "3DGS Core".into(),
            focus_pos,
            target_exhibit: None,
            inspected: vec![false; n],
            gpu_sort: true,
            depth_test: true,
            tuned_params: false,
            night_mode: false,
            night_toggled: false,
            night_factor: 0.0,
            splat_count: 0,
            inspect_cd: 0.0,
            victory: false,
            time_elapsed: 0.0,
            score: 0,
        }
    }

    pub fn set_stage_meta(&mut self, index: usize, count: usize, name: &str, difficulty: &str) {
        self.stage_index = index;
        self.stage_count = count.max(1);
        self.stage_name = name.to_string();
        self.stage_difficulty = difficulty.to_string();
    }

    pub fn reset(&mut self) {
        self.focus_pos = self
            .manifest
            .exhibits
            .first()
            .map(|e| Vec3::from_array(e.position))
            .unwrap_or(Vec3::new(0.0, 1.2, 0.0));
        self.target_exhibit = None;
        self.inspected.fill(false);
        self.splat_scale = self.manifest.splat_scale;
        self.opacity_scale = self.manifest.opacity_scale;
        self.gpu_sort = true;
        self.depth_test = true;
        self.tuned_params = false;
        self.night_mode = false;
        self.night_toggled = false;
        self.night_factor = 0.0;
        self.inspect_cd = 0.0;
        self.victory = false;
        self.time_elapsed = 0.0;
        self.score = 0;
    }

    pub fn inspected_count(&self) -> usize {
        self.inspected.iter().filter(|&&done| done).count()
    }

    pub fn focus_exhibit(
        &mut self,
        idx: usize,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        let ex = self.manifest.exhibits.get(idx)?;
        self.target_exhibit = Some(idx);
        if let Some(a) = audio {
            a.play_slot();
        }
        Some((format!("EXHIBIT {}: {}", idx + 1, ex.name), 1.1))
    }

    fn nearest_exhibit(&self) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (idx, ex) in self.manifest.exhibits.iter().enumerate() {
            let p = Vec3::from_array(ex.position);
            let d = Vec2::new(p.x - self.focus_pos.x, p.z - self.focus_pos.z).length();
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((idx, d));
            }
        }
        best
    }

    pub fn inspect_nearest(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.inspect_cd > 0.0 {
            return None;
        }
        let target_idx = if let Some((idx, d)) = self.nearest_exhibit() {
            if d <= 2.35 {
                Some(idx)
            } else {
                None
            }
        } else {
            None
        }?;
        if self.inspected.get(target_idx).copied().unwrap_or(true) {
            return Some((
                format!("ALREADY STAMPED: {}", self.manifest.exhibits[target_idx].name),
                0.8,
            ));
        }
        self.inspected[target_idx] = true;
        self.inspect_cd = 0.22;
        self.score += 250;
        if let Some(a) = audio {
            a.play_pickup();
        }
        let ex_name = self.manifest.exhibits[target_idx].name.clone();
        self.check_victory(audio)
            .or_else(|| Some((format!("STAMPED EXHIBIT: {ex_name} +250"), 1.35)))
    }

    fn apply_params(
        &mut self,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        let sort_mode = if self.gpu_sort { "gpu_radix" } else { "none" };
        if scene
            .set_splat_params(
                &self.manifest.splat_id,
                self.splat_scale,
                self.opacity_scale,
                sort_mode,
                self.depth_test,
            )
            .is_ok()
        {
            self.tuned_params = true;
        }
        if let Some(a) = audio {
            a.play_slot();
        }
        self.check_victory(audio)
    }

    pub fn adjust_splat_scale(
        &mut self,
        delta: f32,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        self.splat_scale = (self.splat_scale + delta).clamp(0.55, 1.80);
        self.apply_params(scene, audio)
            .or_else(|| Some((format!("3DGS SPLAT SCALE: {:.2}x", self.splat_scale), 0.85)))
    }

    pub fn adjust_opacity(
        &mut self,
        delta: f32,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        self.opacity_scale = (self.opacity_scale + delta).clamp(0.40, 1.00);
        self.apply_params(scene, audio)
            .or_else(|| Some((format!("3DGS OPACITY: {:.2}", self.opacity_scale), 0.85)))
    }

    pub fn toggle_sort_mode(
        &mut self,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        self.gpu_sort = !self.gpu_sort;
        let label = if self.gpu_sort { "GPU_RADIX" } else { "NONE" };
        self.apply_params(scene, audio)
            .or_else(|| Some((format!("3DGS SORT MODE: {label}"), 1.0)))
    }

    pub fn toggle_depth_test(
        &mut self,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        self.depth_test = !self.depth_test;
        let label = if self.depth_test { "ON" } else { "OFF" };
        self.apply_params(scene, audio)
            .or_else(|| Some((format!("3DGS DEPTH TEST: {label}"), 1.0)))
    }

    pub fn toggle_lighting(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        self.night_mode = !self.night_mode;
        if self.night_mode {
            self.night_toggled = true;
        }
        if let Some(a) = audio {
            a.play_slot();
        }
        self.check_victory(audio).or_else(|| {
            Some((
                if self.night_mode {
                    "TWILIGHT VAULT SPOTLIGHTS".into()
                } else {
                    "DAYLIGHT ATRIUM".into()
                },
                1.1,
            ))
        })
    }

    fn tour_complete(&self) -> bool {
        !self.inspected.is_empty()
            && self.inspected.iter().all(|&done| done)
            && self.tuned_params
            && (!self.manifest.require_night || self.night_toggled)
    }

    fn check_victory(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if !self.victory && self.tour_complete() {
            self.victory = true;
            self.score += 500;
            if let Some(a) = audio {
                a.play_victory();
            }
            return Some(("CURATOR TOUR COMPLETE — VICTORY!".into(), 4.5));
        }
        None
    }

    pub fn step_museum(
        &mut self,
        dt: f32,
        forward: f32,
        strafe: f32,
        cam: &Camera3d,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if !self.victory {
            self.time_elapsed += dt;
        }
        self.inspect_cd = (self.inspect_cd - dt).max(0.0);

        if self.splat_count == 0 {
            if let Some(count) = scene.splat_count(&self.manifest.splat_id) {
                self.splat_count = count;
            }
        }

        // Smooth gallery daylight / twilight transition
        let target_nf = if self.night_mode { 1.0 } else { 0.0 };
        self.night_factor += (target_nf - self.night_factor) * (dt * 2.5).min(1.0);
        scene.set_night_factor(self.night_factor);

        // Camera-relative walk or auto-glide to selected exhibit
        let cam_fwd =
            Vec2::new(cam.target.x - cam.eye.x, cam.target.z - cam.eye.z).normalize_or_zero();
        let fwd2 = if cam_fwd.length_squared() > 0.01 {
            cam_fwd
        } else {
            Vec2::new(0.0, -1.0)
        };
        let right2 = Vec2::new(-fwd2.y, fwd2.x);
        let manual = fwd2 * forward + right2 * strafe;
        if manual.length_squared() > 0.01 {
            self.target_exhibit = None;
            let dir = manual.normalize();
            self.focus_pos.x += dir.x * 4.2 * dt;
            self.focus_pos.z += dir.y * 4.2 * dt;
        } else if let Some(idx) = self.target_exhibit {
            if let Some(ex) = self.manifest.exhibits.get(idx) {
                let goal = Vec3::from_array(ex.position);
                let delta = goal - self.focus_pos;
                let dist = delta.length();
                if dist <= 0.12 {
                    self.focus_pos = goal;
                } else {
                    self.focus_pos += delta.normalize() * (5.2 * dt).min(dist);
                }
            }
        }

        let lim = self.manifest.hall_radius.max(2.5);
        self.focus_pos.x = self.focus_pos.x.clamp(-lim, lim);
        self.focus_pos.z = self.focus_pos.z.clamp(-lim, lim);
        scene.set_follow_target(Some(self.focus_pos));

        // Float golden exhibit beacon over next uninspected station
        if let Some(next_idx) = self.inspected.iter().position(|&done| !done) {
            let ex = &self.manifest.exhibits[next_idx];
            let p = Vec3::from_array(ex.position);
            let bob = (self.time_elapsed * 2.8).sin() * 0.14;
            scene.set_node_pose(
                &self.manifest.beacon_node,
                Vec3::new(p.x, p.y + 1.55 + bob, p.z),
                Quat::from_rotation_y(self.time_elapsed * 1.4),
                Vec3::ONE,
            );
        } else {
            scene.set_node_pose(
                &self.manifest.beacon_node,
                Vec3::new(0.0, -40.0, 0.0),
                Quat::IDENTITY,
                Vec3::splat(0.001),
            );
        }

        self.check_victory(audio)
    }

    pub fn view_museum<'a>(
        &'a self,
        fps_smooth: f32,
        toast: Option<&(String, f32)>,
        _win_w: f32,
        _win_h: f32,
    ) -> SurfaceElement<'a, String> {
        let jade = Color::from_rgb8(98, 240, 198);
        let gold = Color::from_rgb8(255, 214, 96);
        let amber = Color::from_rgb8(255, 174, 82);
        let sky = Color::from_rgb8(136, 214, 255);
        let slate = Color::from_rgb8(186, 206, 224);

        let stage_label = format!(
            "{}. {} [{}]",
            self.stage_index + 1,
            self.stage_name.to_uppercase(),
            self.stage_difficulty.to_uppercase()
        );

        let mut tour_col = column![
            text(stage_label).size(13).color(jade),
            text(format!(
                "CURATOR SCORE {:05} · EXHIBITS {}/{}",
                self.score,
                self.inspected_count(),
                self.inspected.len()
            ))
            .size(15)
            .color(gold),
        ]
        .spacing(3);
        for (i, ex) in self.manifest.exhibits.iter().enumerate() {
            let done = self.inspected.get(i).copied().unwrap_or(false);
            tour_col = tour_col.push(
                text(format!("{} [{}] {}", if done { "[OK]" } else { "[..]" }, i + 1, ex.name))
                    .size(12)
                    .color(if done { jade } else { Color::WHITE }),
            );
        }
        tour_col = tour_col.push(
            text(format!(
                "{} 3DGS INSPECTOR TUNED ([Z/X]/[C/V]/[M]/[G])",
                if self.tuned_params { "[OK]" } else { "[..]" }
            ))
            .size(11)
            .color(if self.tuned_params { jade } else { amber }),
        );
        if self.manifest.require_night {
            tour_col = tour_col.push(
                text(format!(
                    "{} VAULT SPOTLIGHT MODE ([T])",
                    if self.night_toggled { "[OK]" } else { "[..]" }
                ))
                .size(11)
                .color(if self.night_toggled { jade } else { amber }),
            );
        }

        let top_left = container(tour_col)
            .padding([8, 14])
            .style(move |_| hud_panel_style(jade));

        let top_right = container(
            column![
                row![
                    text(format!("TIME {:05.1}s", self.time_elapsed))
                        .size(13)
                        .color(Color::WHITE),
                    text(format!("{:.0} FPS", fps_smooth.clamp(0.0, 240.0)))
                        .size(12)
                        .color(jade),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                text(format!(
                    "3DGS {} SPLATS · SORT {} · DEPTH {}",
                    self.splat_count,
                    if self.gpu_sort { "GPU_RADIX" } else { "NONE" },
                    if self.depth_test { "ON" } else { "OFF" },
                ))
                .size(11)
                .color(sky),
                text(format!(
                    "SCALE {:.2}x · OPACITY {:.2} · {}",
                    self.splat_scale,
                    self.opacity_scale,
                    if self.night_mode { "TWILIGHT VAULT" } else { "DAYLIGHT ATRIUM" }
                ))
                .size(11)
                .color(slate),
            ]
            .spacing(3),
        )
        .padding([8, 12])
        .style(move |_| hud_panel_style(jade));

        let top_row = row![
            top_left,
            Space::new().width(Length::Fill),
            top_right,
        ]
        .align_y(Alignment::Start);

        let toast_banner: SurfaceElement<'a, String> = if let Some((msg, _)) = toast {
            container(text(msg.clone()).size(14).color(gold))
                .padding([6, 14])
                .style(move |_| hud_panel_style(gold))
                .into()
        } else {
            Space::new().height(0).into()
        };

        let center_modal: SurfaceElement<'a, String> = if self.victory {
            let next_hint = if self.stage_index + 1 < self.stage_count {
                "Press [N] Next Gallery   |   [R] Tour Again   |   [ESC] Quit"
            } else {
                "Press [R] Tour Again   |   [ESC] Quit"
            };
            container(
                column![
                    text("CURATOR TOUR COMPLETE!").size(26).color(gold),
                    text(format!(
                        "TIME {:.2}s   ·   SCORE {}   ·   {} SPLATS VERIFIED",
                        self.time_elapsed, self.score, self.splat_count
                    ))
                    .size(14)
                    .color(jade),
                    text(next_hint).size(13).color(Color::WHITE),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .padding([20, 30])
            .style(move |_| hud_panel_style(gold))
            .into()
        } else {
            Space::new().height(0).into()
        };

        let nearest_plaque: SurfaceElement<'a, String> = if let Some((idx, dist)) = self.nearest_exhibit() {
            let ex = &self.manifest.exhibits[idx];
            let done = self.inspected.get(idx).copied().unwrap_or(false);
            let prompt = if done {
                "STAMPED"
            } else if dist <= 2.35 {
                "PRESS [SPACE] OR [LMB] TO STAMP"
            } else {
                "APPROACH OR PRESS [1-3] TO FOCUS"
            };
            container(
                column![
                    text(format!("{} — {}", ex.name, prompt)).size(12).color(gold),
                    text(ex.subtitle.clone()).size(11).color(slate),
                ]
                .spacing(2),
            )
            .padding([6, 12])
            .style(move |_| hud_panel_style(gold))
            .into()
        } else {
            Space::new().width(0).into()
        };

        let controls = container(
            text("[WASD] Walk · [1-3] Exhibit · [Space/LMB] Stamp · [Z/X] Scale · [C/V] Opacity · [M] Sort · [G] Depth · [T] Vault · [F1-F3] Gallery")
                .size(11)
                .color(slate),
        )
        .padding([6, 12])
        .style(move |_| hud_panel_style(jade));

        let bottom_row = row![
            nearest_plaque,
            Space::new().width(Length::Fill),
            controls,
        ]
        .align_y(Alignment::End);

        let overlay = container(
            column![
                top_row,
                Space::new().height(12),
                row![Space::new().width(Length::Fill), toast_banner, Space::new().width(Length::Fill)],
                Space::new().height(Length::Fill),
                row![Space::new().width(Length::Fill), center_modal, Space::new().width(Length::Fill)],
                Space::new().height(Length::Fill),
                bottom_row,
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill);

        stack![overlay].into()
    }
}

/// Deterministic museum curator autopilot for headless & visual F5 verification.
/// Returns `(forward, strafe, focus_idx, stamp, tune_scale, toggle_night, cam_in)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn museum_autopilot_step(
    mus: &MuseumHudState,
    _cam: &Camera3d,
    dt: f32,
) -> (
    f32,
    f32,
    Option<usize>,
    bool,
    bool,
    bool,
    CameraControlInput,
) {
    if mus.victory {
        return (
            0.0,
            0.0,
            None,
            false,
            false,
            false,
            CameraControlInput::default(),
        );
    }

    let cam_in = CameraControlInput {
        look: Vec2::new(72.0 * dt, 0.0),
        pointer_locked: true,
        ..Default::default()
    };

    let tune_scale = !mus.tuned_params && mus.time_elapsed >= 0.45;
    let toggle_night = mus.manifest.require_night && !mus.night_toggled && mus.time_elapsed >= 0.9;

    if let Some(next_idx) = mus.inspected.iter().position(|&done| !done) {
        let goal = Vec3::from_array(mus.manifest.exhibits[next_idx].position);
        let dist = Vec2::new(goal.x - mus.focus_pos.x, goal.z - mus.focus_pos.z).length();
        let focus_idx = if mus.target_exhibit != Some(next_idx) {
            Some(next_idx)
        } else {
            None
        };
        let stamp = dist <= 1.2 && mus.inspect_cd <= 0.0;
        return (0.0, 0.0, focus_idx, stamp, tune_scale, toggle_night, cam_in);
    }

    (0.0, 0.0, None, false, tune_scale, toggle_night, cam_in)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::render3d::Projection;

    fn test_cam() -> Camera3d {
        Camera3d {
            eye: Vec3::new(0.0, 3.0, 7.0),
            target: Vec3::new(0.0, 1.2, 0.0),
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        }
    }

    #[test]
    fn museum_manifest_defaults() {
        let state = MuseumHudState::from_manifest(None);
        assert_eq!(state.manifest.splat_id, "star_relic");
        assert_eq!(state.manifest.exhibits.len(), 3);
        assert!(!state.victory);
    }

    #[test]
    fn museum_tour_and_param_completion() {
        let mut state = MuseumHudState::from_manifest(Some(&MuseumManifest {
            require_night: true,
            ..Default::default()
        }));
        let mut audio = None;
        for idx in 0..3 {
            state.focus_pos = Vec3::from_array(state.manifest.exhibits[idx].position);
            state.inspect_cd = 0.0;
            assert!(state.inspect_nearest(&mut audio).is_some());
        }
        assert_eq!(state.inspected_count(), 3);
        assert!(!state.victory);
        state.tuned_params = true;
        assert!(!state.victory);
        assert!(state.toggle_lighting(&mut audio).is_some());
        assert!(state.victory);
    }

    #[test]
    fn museum_autopilot_tours_exhibits() {
        let mut state = MuseumHudState::from_manifest(None);
        let cam = test_cam();
        let (_, _, focus, stamp, _, _, _) = museum_autopilot_step(&state, &cam, 1.0 / 60.0);
        assert_eq!(focus, Some(0));
        assert!(stamp);

        state.inspected[0] = true;
        let (_, _, focus2, _, _, _, _) = museum_autopilot_step(&state, &cam, 1.0 / 60.0);
        assert_eq!(focus2, Some(1));
    }
}
