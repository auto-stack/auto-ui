use agp::host::iced_surface::SurfaceElement;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::voxel::{VoxelHit, VoxelMeshStats};
use agp::render3d::Camera3d;
use glam::{Quat, Vec2, Vec3};
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Length};

use super::audio::SceneAudio;
use super::{hud_panel_style, LightingEnvSession};

fn default_chunk_id() -> String {
    "voxel_island".into()
}
fn default_cursor_node() -> String {
    "cursor_box".into()
}
fn default_quest_mine() -> u32 {
    8
}
fn default_quest_place() -> u32 {
    8
}
fn default_quest_lanterns() -> u32 {
    3
}
fn default_focus_start() -> [f32; 3] {
    [0.0, 2.2, 0.0]
}
fn default_island_radius() -> f32 {
    7.5
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct VoxelManifest {
    #[serde(default = "default_chunk_id")]
    pub chunk_id: String,
    #[serde(default = "default_cursor_node")]
    pub cursor_node: String,
    #[serde(default = "default_quest_mine")]
    pub quest_mine: u32,
    #[serde(default = "default_quest_place")]
    pub quest_place: u32,
    #[serde(default = "default_quest_lanterns")]
    pub quest_lanterns: u32,
    #[serde(default)]
    pub require_night: bool,
    #[serde(default = "default_focus_start")]
    pub focus_start: [f32; 3],
    #[serde(default = "default_island_radius")]
    pub island_radius: f32,
}

impl Default for VoxelManifest {
    fn default() -> Self {
        Self {
            chunk_id: default_chunk_id(),
            cursor_node: default_cursor_node(),
            quest_mine: default_quest_mine(),
            quest_place: default_quest_place(),
            quest_lanterns: default_quest_lanterns(),
            require_night: false,
            focus_start: default_focus_start(),
            island_radius: default_island_radius(),
        }
    }
}

#[derive(Clone)]
pub(super) struct VoxelHudState {
    pub manifest: VoxelManifest,
    pub stage_index: usize,
    pub stage_count: usize,
    pub stage_name: String,
    pub stage_difficulty: String,
    pub selected_block: u8,
    pub mined_count: u32,
    pub placed_count: u32,
    pub lanterns_placed: u32,
    pub night_mode: bool,
    pub night_toggled: bool,
    pub night_factor: f32,
    pub edit_cd: f32,
    pub victory: bool,
    pub time_elapsed: f32,
    pub score: u32,
    pub focus_pos: Vec3,
    pub hovered: Option<VoxelHit>,
    pub stats: Option<VoxelMeshStats>,
}

fn block_name(slot: u8) -> &'static str {
    match slot {
        1 => "GRASS",
        2 => "STONE",
        3 => "TIMBER",
        4 => "CRYSTAL",
        _ => "LANTERN",
    }
}

fn block_color(slot: u8) -> Color {
    match slot {
        1 => Color::from_rgb8(96, 198, 92),
        2 => Color::from_rgb8(152, 140, 124),
        3 => Color::from_rgb8(216, 178, 112),
        4 => Color::from_rgb8(82, 186, 245),
        _ => Color::from_rgb8(255, 166, 72),
    }
}

impl VoxelHudState {
    pub fn from_manifest(manifest: Option<&VoxelManifest>) -> Self {
        let m = manifest.cloned().unwrap_or_default();
        let focus_pos = Vec3::from_array(m.focus_start);
        Self {
            manifest: m,
            stage_index: 0,
            stage_count: 1,
            stage_name: "Sunlit Isle".into(),
            stage_difficulty: "Creative".into(),
            selected_block: 5,
            mined_count: 0,
            placed_count: 0,
            lanterns_placed: 0,
            night_mode: false,
            night_toggled: false,
            night_factor: 0.0,
            edit_cd: 0.0,
            victory: false,
            time_elapsed: 0.0,
            score: 0,
            focus_pos,
            hovered: None,
            stats: None,
        }
    }

    pub fn set_stage_meta(&mut self, index: usize, count: usize, name: &str, difficulty: &str) {
        self.stage_index = index;
        self.stage_count = count.max(1);
        self.stage_name = name.to_string();
        self.stage_difficulty = difficulty.to_string();
    }

    pub fn reset(&mut self) {
        self.selected_block = 5;
        self.mined_count = 0;
        self.placed_count = 0;
        self.lanterns_placed = 0;
        self.night_mode = false;
        self.night_toggled = false;
        self.night_factor = 0.0;
        self.edit_cd = 0.0;
        self.victory = false;
        self.time_elapsed = 0.0;
        self.score = 0;
        self.focus_pos = Vec3::from_array(self.manifest.focus_start);
        self.hovered = None;
    }

    pub fn select_block(&mut self, slot: u8, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        let clamped = slot.clamp(1, 5);
        if self.selected_block != clamped {
            self.selected_block = clamped;
            if let Some(a) = audio {
                a.play_slot();
            }
        }
        Some((format!("BLOCK: {}", block_name(clamped)), 0.75))
    }

    pub fn toggle_day_night(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        self.night_mode = !self.night_mode;
        if self.night_mode {
            self.night_toggled = true;
        }
        if let Some(a) = audio {
            a.play_slot();
        }
        Some((
            if self.night_mode {
                "TWILIGHT LANTERN MODE".into()
            } else {
                "SUNLIT DAY MODE".into()
            },
            1.1,
        ))
    }

    pub fn mine_voxel(
        &mut self,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.edit_cd > 0.0 {
            return None;
        }
        let hit = self.hovered.clone()?;
        let changed = scene
            .set_voxel(
                &self.manifest.chunk_id,
                hit.voxel[0],
                hit.voxel[1],
                hit.voxel[2],
                0,
            )
            .ok()?;
        if !changed {
            return None;
        }
        self.edit_cd = 0.11;
        self.mined_count += 1;
        self.score += 35;
        self.stats = scene.voxel_stats(&self.manifest.chunk_id);
        if let Some(a) = audio {
            a.play_mine();
        }
        self.check_victory(audio)
            .or_else(|| Some((format!("MINED [{},{},{}]", hit.voxel[0], hit.voxel[1], hit.voxel[2]), 0.65)))
    }

    pub fn place_voxel(
        &mut self,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.edit_cd > 0.0 {
            return None;
        }
        let hit = self.hovered.clone()?;
        let spec = scene.voxel_spec(&self.manifest.chunk_id)?;
        let tx = hit.voxel[0] as i32 + hit.normal[0];
        let ty = hit.voxel[1] as i32 + hit.normal[1];
        let tz = hit.voxel[2] as i32 + hit.normal[2];
        if tx < 0
            || ty < 0
            || tz < 0
            || tx >= spec.dim_x as i32
            || ty >= spec.dim_y as i32
            || tz >= spec.dim_z as i32
        {
            return None;
        }
        let changed = scene
            .set_voxel(
                &self.manifest.chunk_id,
                tx as u32,
                ty as u32,
                tz as u32,
                self.selected_block,
            )
            .ok()?;
        if !changed {
            return None;
        }
        self.edit_cd = 0.11;
        self.placed_count += 1;
        if self.selected_block == 5 {
            self.lanterns_placed += 1;
        }
        self.score += if self.selected_block == 5 { 65 } else { 45 };
        self.stats = scene.voxel_stats(&self.manifest.chunk_id);
        if let Some(a) = audio {
            a.play_place(self.selected_block == 5);
        }
        self.check_victory(audio)
            .or_else(|| Some((format!("PLACED {}", block_name(self.selected_block)), 0.65)))
    }

    fn quest_complete(&self) -> bool {
        self.mined_count >= self.manifest.quest_mine
            && self.placed_count >= self.manifest.quest_place
            && self.lanterns_placed >= self.manifest.quest_lanterns
            && (!self.manifest.require_night || self.night_toggled)
    }

    fn check_victory(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if !self.victory && self.quest_complete() {
            self.victory = true;
            self.score += 500;
            if let Some(a) = audio {
                a.play_victory();
            }
            return Some(("ISLAND SANCTUARY COMPLETE — VICTORY!".into(), 4.5));
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_voxel(
        &mut self,
        dt: f32,
        forward: f32,
        strafe: f32,
        vertical: f32,
        cam: &Camera3d,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if !self.victory {
            self.time_elapsed += dt;
        }
        self.edit_cd = (self.edit_cd - dt).max(0.0);

        // Smooth day/night transition
        let target_nf = if self.night_mode { 1.0 } else { 0.0 };
        let step_nf = (dt * 2.4).min(1.0);
        self.night_factor += (target_nf - self.night_factor) * step_nf;
        scene.set_night_factor(self.night_factor);

        // Camera-relative focus pan on the voxel island
        let cam_fwd = Vec2::new(cam.target.x - cam.eye.x, cam.target.z - cam.eye.z).normalize_or_zero();
        let fwd2 = if cam_fwd.length_squared() > 0.01 {
            cam_fwd
        } else {
            Vec2::new(0.0, -1.0)
        };
        let right2 = Vec2::new(-fwd2.y, fwd2.x);
        let planar = fwd2 * forward + right2 * strafe;
        let pan_speed = 6.5;
        if planar.length_squared() > 0.01 {
            let dir = planar.normalize();
            self.focus_pos.x += dir.x * pan_speed * dt;
            self.focus_pos.z += dir.y * pan_speed * dt;
        }
        if vertical.abs() > 0.01 {
            self.focus_pos.y += vertical * 4.5 * dt;
        }
        let lim = self.manifest.island_radius.max(3.0);
        self.focus_pos.x = self.focus_pos.x.clamp(-lim, lim);
        self.focus_pos.z = self.focus_pos.z.clamp(-lim, lim);
        self.focus_pos.y = self.focus_pos.y.clamp(0.4, 8.5);
        scene.set_follow_target(Some(self.focus_pos));

        // DDA raycast along camera sightline through chunk
        let ray_dir = (cam.target - cam.eye).normalize_or_zero();
        self.hovered = if ray_dir.length_squared() > 0.1 {
            scene.raycast_voxel(&self.manifest.chunk_id, cam.eye, ray_dir, 0.25, 64.0)
        } else {
            None
        };
        if self.stats.is_none() {
            self.stats = scene.voxel_stats(&self.manifest.chunk_id);
        }

        // Update 3D wireframe/emissive cursor highlight box
        if let (Some(hit), Some(spec)) = (&self.hovered, scene.voxel_spec(&self.manifest.chunk_id)) {
            let vs = spec.voxel_size;
            let origin = Vec3::from_array(spec.position);
            let center = origin
                + Vec3::new(
                    (hit.voxel[0] as f32 + 0.5) * vs,
                    (hit.voxel[1] as f32 + 0.5) * vs,
                    (hit.voxel[2] as f32 + 0.5) * vs,
                );
            scene.set_node_pose(&self.manifest.cursor_node, center, Quat::IDENTITY, Vec3::ONE);
        } else {
            scene.set_node_pose(
                &self.manifest.cursor_node,
                Vec3::new(0.0, -40.0, 0.0),
                Quat::IDENTITY,
                Vec3::splat(0.001),
            );
        }

        self.check_victory(audio)
    }

    pub fn view_voxel<'a>(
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
        let mine_done = self.mined_count >= self.manifest.quest_mine;
        let place_done = self.placed_count >= self.manifest.quest_place;
        let lantern_done = self.lanterns_placed >= self.manifest.quest_lanterns;
        let night_row = if self.manifest.require_night {
            text(format!(
                "{} TWILIGHT [T]: {}",
                if self.night_toggled { "[OK]" } else { "[..]" },
                if self.night_toggled { "ACTIVE" } else { "PRESS T" }
            ))
            .size(12)
            .color(if self.night_toggled { jade } else { amber })
        } else {
            text(format!(
                "LIGHTING [T]: {}",
                if self.night_mode { "TWILIGHT" } else { "SUNLIT" }
            ))
            .size(12)
            .color(sky)
        };

        let mesh_info = if let Some(st) = &self.stats {
            format!(
                "VOXELS {} · GREEDY {} QUADS (-{:.0}%)",
                st.solid_voxels,
                st.emitted_quads,
                st.reduction_ratio * 100.0
            )
        } else {
            "GREEDY VOXEL ENGINE READY".into()
        };

        let top_left = container(
            column![
                text(stage_label).size(13).color(jade),
                text(format!("SCORE {:05}", self.score)).size(17).color(gold),
                text(format!(
                    "{} MINE: {} / {}   {} PLACE: {} / {}",
                    if mine_done { "[OK]" } else { "[..]" },
                    self.mined_count.min(self.manifest.quest_mine),
                    self.manifest.quest_mine,
                    if place_done { "[OK]" } else { "[..]" },
                    self.placed_count.min(self.manifest.quest_place),
                    self.manifest.quest_place,
                ))
                .size(12)
                .color(if mine_done && place_done { jade } else { Color::WHITE }),
                text(format!(
                    "{} LANTERNS [5]: {} / {}",
                    if lantern_done { "[OK]" } else { "[..]" },
                    self.lanterns_placed.min(self.manifest.quest_lanterns),
                    self.manifest.quest_lanterns,
                ))
                .size(12)
                .color(if lantern_done { jade } else { amber }),
                night_row,
                text(mesh_info).size(11).color(slate),
            ]
            .spacing(3),
        )
        .padding([8, 14])
        .style(move |_| hud_panel_style(jade));

        let hover_text = if let Some(hit) = &self.hovered {
            format!(
                "AIM [{},{},{}] · FACE ({:+},{:+},{:+}) · {:.1}m",
                hit.voxel[0], hit.voxel[1], hit.voxel[2], hit.normal[0], hit.normal[1], hit.normal[2], hit.distance
            )
        } else {
            "ORBIT OR PAN OVER VOXEL ISLAND TO AIM".into()
        };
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
                text(hover_text).size(11).color(sky),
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
                "Press [N] Next Island   |   [R] Rebuild   |   [ESC] Quit"
            } else {
                "Press [R] Rebuild   |   [ESC] Quit"
            };
            container(
                column![
                    text("ISLAND SANCTUARY COMPLETE!").size(26).color(gold),
                    text(format!(
                        "TIME {:.2}s   ·   SCORE {}   ·   MINED {}   ·   PLACED {}",
                        self.time_elapsed, self.score, self.mined_count, self.placed_count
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
            container(text("+").size(20).color(Color::from_rgba8(220, 250, 240, 0.85))).into()
        };

        // Bottom 5-slot hotbar + controls
        let slots: Vec<SurfaceElement<'a, String>> = (1_u8..=5)
            .map(|slot| {
                let active = self.selected_block == slot;
                let accent = block_color(slot);
                container(
                    text(format!("[{slot}] {}", block_name(slot)))
                        .size(12)
                        .color(if active { accent } else { slate }),
                )
                .padding([5, 10])
                .style(move |_| iced::widget::container::Style {
                    background: Some(Background::Color(Color::from_rgba8(
                        12,
                        20,
                        30,
                        if active { 0.90 } else { 0.65 },
                    ))),
                    border: Border {
                        color: if active {
                            accent
                        } else {
                            Color::from_rgba8(110, 140, 165, 0.35)
                        },
                        width: if active { 1.8 } else { 1.0 },
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                })
                .into()
            })
            .collect();

        let hotbar = row(slots).spacing(6).align_y(Alignment::Center);

        let controls = container(
            text("[WASD] Pan · [Q/E] Elev · [LMB] Mine · [RMB/F] Place · [1-5] Block · [T] Day/Night · [F1-F3] Island")
                .size(11)
                .color(slate),
        )
        .padding([6, 12])
        .style(move |_| hud_panel_style(jade));

        let bottom_row = row![
            controls,
            Space::new().width(Length::Fill),
            hotbar,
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

/// Deterministic voxel builder autopilot for headless & visual F4 smoke verification.
/// Returns `(forward, strafe, vertical, mine, place, select_slot, toggle_night, camera_input)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn voxel_autopilot_step(
    vox: &VoxelHudState,
    _cam: &Camera3d,
    dt: f32,
) -> (
    f32,
    f32,
    f32,
    bool,
    bool,
    Option<u8>,
    bool,
    CameraControlInput,
) {
    if vox.victory {
        return (
            0.0,
            0.0,
            0.0,
            false,
            false,
            None,
            false,
            CameraControlInput::default(),
        );
    }

    let need_mine = vox.mined_count < vox.manifest.quest_mine;
    let need_lanterns = vox.lanterns_placed < vox.manifest.quest_lanterns;
    let need_place = vox.placed_count < vox.manifest.quest_place;
    let toggle_night = vox.manifest.require_night && !vox.night_toggled && !need_place;

    let select_slot = if !need_mine && need_lanterns && vox.selected_block != 5 {
        Some(5)
    } else if !need_mine && !need_lanterns && need_place && vox.selected_block == 5 {
        Some(4)
    } else {
        None
    };

    // Orbit gently so camera sees carved reliefs + newly placed glowing towers
    let t = vox.time_elapsed;
    let cam_in = CameraControlInput {
        look: Vec2::new(65.0 * dt, 0.0),
        pointer_locked: true,
        ..Default::default()
    };

    let high_hit = vox
        .hovered
        .as_ref()
        .is_some_and(|h| h.voxel[1] >= 10 && h.normal[1] > 0);
    let forward = if high_hit { 0.8 } else { (t * 1.4).sin() * 0.45 };
    let strafe = if high_hit { 0.5 } else { (t * 1.1).cos() * 0.45 };
    let vertical = if vox.hovered.is_none() || high_hit { -0.5 } else { 0.0 };

    let can_act = vox.hovered.is_some() && vox.edit_cd <= 0.0;
    let mine = can_act && need_mine;
    let place = can_act && !need_mine && (need_lanterns || need_place);

    (
        forward,
        strafe,
        vertical,
        mine,
        place,
        select_slot,
        toggle_night,
        cam_in,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::render3d::Projection;

    fn test_cam() -> Camera3d {
        Camera3d {
            eye: Vec3::new(6.0, 7.0, 8.0),
            target: Vec3::new(0.0, 2.2, 0.0),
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
    fn voxel_manifest_defaults() {
        let state = VoxelHudState::from_manifest(None);
        assert_eq!(state.manifest.chunk_id, "voxel_island");
        assert_eq!(state.manifest.quest_mine, 8);
        assert_eq!(state.manifest.quest_place, 8);
        assert_eq!(state.selected_block, 5);
        assert!(!state.victory);
    }

    #[test]
    fn voxel_quest_completion_and_hotbar() {
        let mut state = VoxelHudState::from_manifest(Some(&VoxelManifest {
            require_night: true,
            ..Default::default()
        }));
        let mut audio = None;
        state.select_block(4, &mut audio);
        assert_eq!(state.selected_block, 4);
        state.mined_count = state.manifest.quest_mine;
        state.placed_count = state.manifest.quest_place;
        state.lanterns_placed = state.manifest.quest_lanterns;
        assert!(!state.quest_complete());
        state.toggle_day_night(&mut audio);
        assert!(state.night_mode && state.night_toggled);
        assert!(state.check_victory(&mut audio).is_some());
        assert!(state.victory);
    }

    #[test]
    fn voxel_autopilot_drives_mine_and_place() {
        let mut state = VoxelHudState::from_manifest(None);
        state.hovered = Some(VoxelHit {
            voxel: [4, 5, 4],
            normal: [0, 1, 0],
            block: 1,
            point: [0.0, 2.5, 0.0],
            distance: 9.0,
        });
        let cam = test_cam();
        let (_, _, _, mine, place, _, _, _) = voxel_autopilot_step(&state, &cam, 1.0 / 60.0);
        assert!(mine);
        assert!(!place);

        state.mined_count = state.manifest.quest_mine;
        let (_, _, _, mine2, place2, _, _, _) = voxel_autopilot_step(&state, &cam, 1.0 / 60.0);
        assert!(!mine2);
        assert!(place2);
    }
}
