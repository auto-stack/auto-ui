use agp::host::iced_surface::SurfaceElement;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::Camera3d;
use glam::{Vec2, Vec3};
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Length, Padding};

use super::audio::SceneAudio;
use super::{hud_panel_style, LightingEnvSession, PointerPhase3d, SurfaceRuntime};

fn default_total_waves() -> u32 {
    3
}

fn default_fps_bot_nodes() -> Vec<String> {
    vec![
        "target_proxy".into(),
        "target_proxy_2".into(),
        "target_proxy_3".into(),
    ]
}

fn default_fps_kill_msgs() -> Vec<String> {
    vec!["KillBot1".into(), "KillBot2".into(), "KillBot3".into()]
}

fn default_respawn_wave_msg() -> String {
    "RespawnWave".into()
}

fn default_fps_spawn() -> [f32; 3] {
    [0.0, 0.90, 8.4]
}

fn default_arena_bounds() -> [f32; 4] {
    [-11.5, 11.5, -13.0, 14.0]
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct FpsManifest {
    #[serde(default = "default_total_waves")]
    pub total_waves: u32,
    #[serde(default = "default_fps_bot_nodes")]
    pub bot_nodes: Vec<String>,
    #[serde(default = "default_fps_kill_msgs")]
    pub bot_kill_msgs: Vec<String>,
    #[serde(default = "default_respawn_wave_msg")]
    pub respawn_wave_msg: String,
    #[serde(default = "default_fps_spawn")]
    pub spawn_position: [f32; 3],
    #[serde(default = "default_arena_bounds")]
    pub arena_bounds: [f32; 4],
    #[serde(default)]
    pub jump_pads: Vec<[f32; 3]>,
    #[serde(default)]
    pub medkit_pos: Option<[f32; 3]>,
    #[serde(default)]
    pub shield_pos: Option<[f32; 3]>,
    #[serde(default)]
    pub boss_final_wave: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FpsWeaponKind {
    AkRifle,
    AwpSniper,
    DeaglePistol,
    TacticalKnife,
}

impl FpsWeaponKind {
    pub fn slot(self) -> usize {
        match self {
            Self::AkRifle => 0,
            Self::AwpSniper => 1,
            Self::DeaglePistol => 2,
            Self::TacticalKnife => 3,
        }
    }

    pub fn from_slot(slot: usize) -> Self {
        match slot % 4 {
            0 => Self::AkRifle,
            1 => Self::AwpSniper,
            2 => Self::DeaglePistol,
            _ => Self::TacticalKnife,
        }
    }

    pub fn cycle(self, delta: i32) -> Self {
        let idx = (self.slot() as i32 + delta).rem_euclid(4) as usize;
        Self::from_slot(idx)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::AkRifle => "AK-47 PULSE",
            Self::AwpSniper => "AWP-ION",
            Self::DeaglePistol => "DEAGLE-7",
            Self::TacticalKnife => "TACTICAL KNIFE",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::AkRifle => "AK-47",
            Self::AwpSniper => "AWP",
            Self::DeaglePistol => "DEAGLE",
            Self::TacticalKnife => "KNIFE",
        }
    }

    pub fn is_auto(self) -> bool {
        matches!(self, Self::AkRifle)
    }

    pub fn is_melee(self) -> bool {
        matches!(self, Self::TacticalKnife)
    }

    pub fn mag_size(self) -> u32 {
        match self {
            Self::AkRifle => 30,
            Self::AwpSniper => 5,
            Self::DeaglePistol => 7,
            Self::TacticalKnife => 0,
        }
    }

    pub fn cooldown(self) -> f32 {
        match self {
            Self::AkRifle => 0.105,
            Self::AwpSniper => 1.15,
            Self::DeaglePistol => 0.25,
            Self::TacticalKnife => 0.40,
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::AkRifle => 36.0,
            Self::AwpSniper => 115.0,
            Self::DeaglePistol => 54.0,
            Self::TacticalKnife => 48.0,
        }
    }

    pub fn crit_damage(self) -> f32 {
        match self {
            Self::AkRifle => 144.0,
            Self::AwpSniper => 320.0,
            Self::DeaglePistol => 180.0,
            Self::TacticalKnife => 115.0,
        }
    }

    pub fn reload_seconds(self) -> f32 {
        match self {
            Self::AkRifle => 1.65,
            Self::AwpSniper => 2.10,
            Self::DeaglePistol => 1.30,
            Self::TacticalKnife => 0.0,
        }
    }

    pub fn kill_reward(self) -> u32 {
        match self {
            Self::AkRifle => 300,
            Self::AwpSniper => 100,
            Self::DeaglePistol => 300,
            Self::TacticalKnife => 1500,
        }
    }

    pub fn move_speed_scale(self) -> f32 {
        match self {
            Self::AkRifle => 0.86,
            Self::AwpSniper => 0.78,
            Self::DeaglePistol => 0.92,
            Self::TacticalKnife => 1.00,
        }
    }

    pub fn equip_msg(self) -> &'static str {
        match self {
            Self::AwpSniper => "WeaponRail",
            Self::AkRifle | Self::DeaglePistol | Self::TacticalKnife => "WeaponPulse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HitmarkerKind {
    Hit,
    Crit,
    Kill,
}

#[derive(Clone)]
pub(super) struct FpsBotState {
    pub node_name: String,
    pub display_name: String,
    pub kill_msg: String,
    pub hp: f32,
    pub alive: bool,
    pub is_boss: bool,
    pub fire_timer: f32,
    pub last_pos: Vec3,
}

#[derive(Clone)]
pub(super) struct FpsKillFeedEntry {
    pub weapon_tag: String,
    pub victim: String,
    pub headshot: bool,
    pub reward: u32,
    pub age: f32,
}

#[derive(Clone)]
pub(super) struct ActiveGrenade {
    pub pos: Vec3,
    pub vel: Vec3,
    pub fuse: f32,
}

#[derive(Clone)]
pub(super) struct FpsHudState {
    pub manifest: FpsManifest,
    pub stage_name: String,
    pub stage_difficulty: String,
    pub stage_index: usize,
    pub stage_count: usize,
    pub wave: u32,
    pub total_waves: u32,
    pub hp: f32,
    pub max_hp: f32,
    pub shield: f32,
    pub max_shield: f32,
    pub no_damage_timer: f32,
    pub damage_flash_timer: f32,
    pub damage_dir_timer: f32,
    pub damage_dir_rel_yaw: f32,
    pub explosion_flash_timer: f32,
    pub weapon: FpsWeaponKind,
    pub last_weapon: FpsWeaponKind,
    pub ammo: [u32; 4],
    pub grenades: u32,
    pub active_grenades: Vec<ActiveGrenade>,
    pub fire_cooldown: f32,
    pub reload_timer: f32,
    pub scope_level: u8,
    pub crouching: bool,
    pub crouch_blend: f32,
    pub walking: bool,
    pub airborne_timer: f32,
    pub spray_count: u32,
    pub spray_reset_timer: f32,
    pub pending_recoil_pitch: f32,
    pub pending_recoil_yaw: f32,
    pub recoil_accum_pitch: f32,
    pub cross_spread: f32,
    pub hitmarker_timer: f32,
    pub hitmarker_kind: HitmarkerKind,
    pub kills: u32,
    pub headshots: u32,
    pub kill_streak: u32,
    pub kill_streak_timer: f32,
    pub cash: u32,
    pub damage_dealt: f32,
    pub shots_fired: u32,
    pub shots_hit: u32,
    pub score: u64,
    pub time_elapsed: f32,
    pub victory: bool,
    pub defeated: bool,
    pub bots: Vec<FpsBotState>,
    pub kill_feed: Vec<FpsKillFeedEntry>,
    pub scoreboard_open: bool,
    pub mouse_sens: f32,
    pub invert_y: bool,
    pub mouse_locked: bool,
    pub player_pos: Vec3,
    pub player_yaw: f32,
    pub player_pitch: f32,
    pub player_2d: [f32; 2],
    pub bots_2d: Vec<([f32; 2], bool, bool)>,
    pub pads_2d: Vec<[f32; 2]>,
    pub medkit_2d: Option<[f32; 2]>,
    pub shield_2d: Option<[f32; 2]>,
    pub medkit_cooldown: f32,
    pub shield_cooldown: f32,
    pub event_cursor: u64,
    pub rng_state: u64,
    pub auto_strafe_timer: f32,
    pub auto_jump_timer: f32,
    pub auto_crouch_timer: f32,
    pub min_yaw_rad: f32,
    pub max_yaw_rad: f32,
    pub min_pitch_rad: f32,
    pub max_pitch_rad: f32,
    pub yaw_accum_unwrapped: f32,
    pub prev_yaw_sample: Option<f32>,
    pub scoped_frames: u32,
    pub crouch_frames: u32,
    pub weapons_used_mask: u8,
    pub grenades_thrown: u32,
}

impl FpsHudState {
    pub fn from_manifest(manifest: Option<&FpsManifest>) -> Self {
        let mf = manifest.cloned().unwrap_or_else(|| FpsManifest {
            total_waves: default_total_waves(),
            bot_nodes: default_fps_bot_nodes(),
            bot_kill_msgs: default_fps_kill_msgs(),
            respawn_wave_msg: default_respawn_wave_msg(),
            spawn_position: default_fps_spawn(),
            arena_bounds: default_arena_bounds(),
            jump_pads: vec![[4.65, 0.10, 4.4]],
            medkit_pos: Some([-7.5, 0.6, 5.5]),
            shield_pos: Some([7.5, 0.6, -5.5]),
            boss_final_wave: false,
        });
        let total_waves = mf.total_waves.max(1);
        let spawn = Vec3::from_array(mf.spawn_position);
        let mut s = Self {
            manifest: mf.clone(),
            stage_name: "Signal Bastion".into(),
            stage_difficulty: "Training".into(),
            stage_index: 0,
            stage_count: 1,
            wave: 1,
            total_waves,
            hp: 100.0,
            max_hp: 100.0,
            shield: 100.0,
            max_shield: 100.0,
            no_damage_timer: 0.0,
            damage_flash_timer: 0.0,
            damage_dir_timer: 0.0,
            damage_dir_rel_yaw: 0.0,
            explosion_flash_timer: 0.0,
            weapon: FpsWeaponKind::AkRifle,
            last_weapon: FpsWeaponKind::DeaglePistol,
            ammo: [
                FpsWeaponKind::AkRifle.mag_size(),
                FpsWeaponKind::AwpSniper.mag_size(),
                FpsWeaponKind::DeaglePistol.mag_size(),
                0,
            ],
            grenades: 2,
            active_grenades: Vec::new(),
            fire_cooldown: 0.0,
            reload_timer: 0.0,
            scope_level: 0,
            crouching: false,
            crouch_blend: 0.0,
            walking: false,
            airborne_timer: 0.0,
            spray_count: 0,
            spray_reset_timer: 0.0,
            pending_recoil_pitch: 0.0,
            pending_recoil_yaw: 0.0,
            recoil_accum_pitch: 0.0,
            cross_spread: 0.0,
            hitmarker_timer: 0.0,
            hitmarker_kind: HitmarkerKind::Hit,
            kills: 0,
            headshots: 0,
            kill_streak: 0,
            kill_streak_timer: 0.0,
            cash: 800,
            damage_dealt: 0.0,
            shots_fired: 0,
            shots_hit: 0,
            score: 0,
            time_elapsed: 0.0,
            victory: false,
            defeated: false,
            bots: Vec::new(),
            kill_feed: Vec::new(),
            scoreboard_open: false,
            mouse_sens: 1.0,
            invert_y: false,
            mouse_locked: false,
            player_pos: spawn,
            player_yaw: 0.0,
            player_pitch: 0.0,
            player_2d: [0.5, 0.8],
            bots_2d: Vec::new(),
            pads_2d: Vec::new(),
            medkit_2d: None,
            shield_2d: None,
            medkit_cooldown: 0.0,
            shield_cooldown: 0.0,
            event_cursor: 0,
            rng_state: 0x5EED_CAFE_1234_5678,
            auto_strafe_timer: 0.0,
            auto_jump_timer: 0.0,
            auto_crouch_timer: 0.0,
            min_yaw_rad: 0.0,
            max_yaw_rad: 0.0,
            min_pitch_rad: 0.0,
            max_pitch_rad: 0.0,
            yaw_accum_unwrapped: 0.0,
            prev_yaw_sample: None,
            scoped_frames: 0,
            crouch_frames: 0,
            weapons_used_mask: 1,
            grenades_thrown: 0,
        };
        s.pads_2d = mf
            .jump_pads
            .iter()
            .map(|p| s.norm_2d(Vec3::from_array(*p)))
            .collect();
        s.medkit_2d = mf.medkit_pos.map(|p| s.norm_2d(Vec3::from_array(p)));
        s.shield_2d = mf.shield_pos.map(|p| s.norm_2d(Vec3::from_array(p)));
        s.spawn_wave_bots(1);
        s
    }

    pub fn set_stage_meta(&mut self, index: usize, count: usize, name: &str, difficulty: &str) {
        self.stage_index = index;
        self.stage_count = count.max(1);
        self.stage_name = name.to_owned();
        self.stage_difficulty = difficulty.to_owned();
    }

    pub fn reset(&mut self) {
        self.wave = 1;
        self.hp = self.max_hp;
        self.shield = self.max_shield;
        self.no_damage_timer = 0.0;
        self.damage_flash_timer = 0.0;
        self.damage_dir_timer = 0.0;
        self.damage_dir_rel_yaw = 0.0;
        self.explosion_flash_timer = 0.0;
        self.weapon = FpsWeaponKind::AkRifle;
        self.last_weapon = FpsWeaponKind::DeaglePistol;
        self.ammo = [
            FpsWeaponKind::AkRifle.mag_size(),
            FpsWeaponKind::AwpSniper.mag_size(),
            FpsWeaponKind::DeaglePistol.mag_size(),
            0,
        ];
        self.grenades = 2;
        self.active_grenades.clear();
        self.fire_cooldown = 0.0;
        self.reload_timer = 0.0;
        self.scope_level = 0;
        self.crouching = false;
        self.crouch_blend = 0.0;
        self.walking = false;
        self.airborne_timer = 0.0;
        self.spray_count = 0;
        self.spray_reset_timer = 0.0;
        self.pending_recoil_pitch = 0.0;
        self.pending_recoil_yaw = 0.0;
        self.recoil_accum_pitch = 0.0;
        self.cross_spread = 0.0;
        self.hitmarker_timer = 0.0;
        self.kills = 0;
        self.headshots = 0;
        self.kill_streak = 0;
        self.kill_streak_timer = 0.0;
        self.cash = 800;
        self.damage_dealt = 0.0;
        self.shots_fired = 0;
        self.shots_hit = 0;
        self.score = 0;
        self.time_elapsed = 0.0;
        self.victory = false;
        self.defeated = false;
        self.kill_feed.clear();
        self.scoreboard_open = false;
        self.player_pos = Vec3::from_array(self.manifest.spawn_position);
        self.player_yaw = 0.0;
        self.player_pitch = 0.0;
        self.medkit_cooldown = 0.0;
        self.shield_cooldown = 0.0;
        self.event_cursor = 0;
        self.auto_strafe_timer = 0.0;
        self.auto_jump_timer = 0.0;
        self.auto_crouch_timer = 0.0;
        self.min_yaw_rad = 0.0;
        self.max_yaw_rad = 0.0;
        self.min_pitch_rad = 0.0;
        self.max_pitch_rad = 0.0;
        self.yaw_accum_unwrapped = 0.0;
        self.prev_yaw_sample = None;
        self.scoped_frames = 0;
        self.crouch_frames = 0;
        self.weapons_used_mask = 1;
        self.grenades_thrown = 0;
        self.spawn_wave_bots(1);
    }

    fn spawn_wave_bots(&mut self, wave: u32) {
        self.bots.clear();
        let base_hp = 78.0 + (wave.saturating_sub(1) as f32) * 18.0;
        let is_final = wave >= self.total_waves;
        let count = self.manifest.bot_nodes.len();
        for idx in 0..count {
            let node = self.manifest.bot_nodes[idx].clone();
            let kill_msg = self
                .manifest
                .bot_kill_msgs
                .get(idx)
                .cloned()
                .unwrap_or_else(|| format!("KillBot{}", idx + 1));
            let is_boss = self.manifest.boss_final_wave && is_final && idx == 0;
            let hp = if is_boss {
                (base_hp * 2.2).max(240.0)
            } else {
                base_hp
            };
            let display_name = if is_boss {
                "JUGGERNAUT".to_owned()
            } else {
                format!("SENTINEL-{}", idx + 1)
            };
            self.bots.push(FpsBotState {
                node_name: node,
                display_name,
                kill_msg,
                hp,
                alive: true,
                is_boss,
                fire_timer: 1.45 + idx as f32 * 0.55,
                last_pos: Vec3::new((idx as f32 - 1.0) * 5.0, 1.0, -4.0),
            });
        }
    }

    fn norm_2d(&self, pos: Vec3) -> [f32; 2] {
        let [min_x, max_x, min_z, max_z] = self.manifest.arena_bounds;
        let span_x = (max_x - min_x).max(4.0);
        let span_z = (max_z - min_z).max(4.0);
        [
            ((pos.x - min_x) / span_x).clamp(0.04, 0.96),
            ((pos.z - min_z) / span_z).clamp(0.04, 0.96),
        ]
    }

    pub fn weapon_index(&self) -> usize {
        self.weapon.slot()
    }

    pub fn current_ammo(&self) -> u32 {
        self.ammo[self.weapon_index()]
    }

    pub fn accuracy_pct(&self) -> f32 {
        if self.shots_fired == 0 {
            100.0
        } else {
            (self.shots_hit as f32 / self.shots_fired as f32) * 100.0
        }
    }

    pub fn scope_fov(&self) -> Option<f32> {
        if self.weapon != FpsWeaponKind::AwpSniper {
            return None;
        }
        match self.scope_level {
            1 => Some(32.0),
            2 => Some(16.0),
            _ => None,
        }
    }

    pub fn scope_zoom_label(&self) -> Option<&'static str> {
        match self.scope_level {
            1 => Some("2.2x"),
            2 => Some("4.2x"),
            _ => None,
        }
    }

    pub fn effective_mouse_sens_mult(&self) -> f32 {
        let scope_mult = match self.scope_level {
            1 => 0.48,
            2 => 0.26,
            _ => 1.0,
        };
        self.mouse_sens * scope_mult
    }

    pub fn adjust_sensitivity(&mut self, delta: f32) -> (String, f32) {
        self.mouse_sens = (self.mouse_sens + delta).clamp(0.25, 3.0);
        (format!("MOUSE SENS: {:.2}x", self.mouse_sens), 1.1)
    }

    pub fn toggle_invert_y(&mut self) -> (String, f32) {
        self.invert_y = !self.invert_y;
        (
            if self.invert_y {
                "Y-AXIS: INVERTED".into()
            } else {
                "Y-AXIS: NORMAL".into()
            },
            1.1,
        )
    }

    pub fn set_crouch_and_walk(&mut self, crouching: bool, walking: bool) {
        self.crouching = crouching;
        self.walking = walking && !crouching;
    }

    pub fn notify_jump(&mut self) {
        self.airborne_timer = 0.52;
    }

    pub fn movement_speed_scale(&self) -> f32 {
        if self.crouching {
            0.38
        } else if self.scope_level > 0 {
            0.46
        } else if self.walking {
            0.52
        } else {
            self.weapon.move_speed_scale()
        }
    }

    pub fn dynamic_inaccuracy_px(&self, moving: bool) -> f32 {
        if self.weapon.is_melee() {
            return 0.0;
        }
        let base = match self.weapon {
            FpsWeaponKind::AkRifle => 1.6 + self.spray_count as f32 * 2.1,
            FpsWeaponKind::AwpSniper => {
                if self.scope_level > 0 && !moving && self.airborne_timer <= 0.0 {
                    0.0
                } else if self.scope_level > 0 {
                    7.5
                } else {
                    15.0
                }
            }
            FpsWeaponKind::DeaglePistol => 1.3 + self.spray_count as f32 * 3.4,
            FpsWeaponKind::TacticalKnife => 0.0,
        };
        let move_pen = if !moving {
            0.0
        } else if self.walking {
            1.4
        } else {
            7.2
        };
        let air_pen = if self.airborne_timer > 0.0 { 14.0 } else { 0.0 };
        let stance_mult = if self.crouching {
            0.56
        } else if self.walking {
            0.74
        } else {
            1.0
        };
        ((base + move_pen + air_pen) * stance_mult).clamp(0.0, 32.0)
    }

    pub fn clear_scope(&mut self, scene: &mut LightingEnvSession) {
        if self.scope_level != 0 {
            self.scope_level = 0;
            scene.set_camera_fov_override(None);
        }
    }

    pub fn toggle_scope(
        &mut self,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.reload_timer > 0.0 {
            return None;
        }
        if self.weapon != FpsWeaponKind::AwpSniper {
            return None;
        }
        self.scope_level = (self.scope_level + 1) % 3;
        scene.set_camera_fov_override(self.scope_fov());
        if let Some(a) = audio {
            a.play_reload();
        }
        match self.scope_zoom_label() {
            Some(zoom) => Some((format!("AWP SCOPE {zoom}"), 0.8)),
            None => Some(("SCOPE OFF".into(), 0.7)),
        }
    }

    pub fn select_weapon(
        &mut self,
        weapon: FpsWeaponKind,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<&'static str> {
        if self.weapon == weapon || self.victory || self.defeated {
            return None;
        }
        self.clear_scope(scene);
        self.last_weapon = self.weapon;
        self.weapon = weapon;
        self.reload_timer = 0.0;
        self.spray_count = 0;
        self.fire_cooldown = 0.14;
        self.weapons_used_mask |= 1u8 << weapon.slot();
        let _ = scene.send(runtime, weapon.equip_msg());
        if let Some(a) = audio {
            a.play_reload();
        }
        Some(weapon.name())
    }

    pub fn quick_switch(
        &mut self,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<&'static str> {
        let target = if self.last_weapon != self.weapon {
            self.last_weapon
        } else {
            self.weapon.cycle(1)
        };
        self.select_weapon(target, scene, runtime, audio)
    }

    pub fn start_reload(
        &mut self,
        scene: Option<&mut LightingEnvSession>,
        audio: &mut Option<SceneAudio>,
    ) -> bool {
        if self.victory || self.defeated || self.reload_timer > 0.0 || self.weapon.is_melee() {
            return false;
        }
        let idx = self.weapon_index();
        if self.ammo[idx] >= self.weapon.mag_size() {
            return false;
        }
        if let Some(scene) = scene {
            self.clear_scope(scene);
        } else {
            self.scope_level = 0;
        }
        self.spray_count = 0;
        self.reload_timer = self.weapon.reload_seconds();
        if let Some(a) = audio {
            a.play_reload();
        }
        true
    }

    pub fn throw_grenade(
        &mut self,
        cam: &Camera3d,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.grenades == 0 {
            return None;
        }
        self.grenades -= 1;
        self.grenades_thrown += 1;
        let fwd = (cam.target - cam.eye).normalize_or_zero();
        let launch_pos = cam.eye + fwd * 0.75 + Vec3::Y * 0.1;
        let launch_vel = fwd * 15.8 + Vec3::Y * 4.4;
        self.active_grenades.push(ActiveGrenade {
            pos: launch_pos,
            vel: launch_vel,
            fuse: 1.25,
        });
        if let Some(a) = audio {
            a.play_boost();
        }
        Some((format!("FIRE IN THE HOLE! (HE x{})", self.grenades), 1.1))
    }

    pub fn knife_slash(
        &mut self,
        heavy: bool,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
        screen_center: Vec2,
        scale_factor: f32,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.fire_cooldown > 0.0 {
            return None;
        }
        self.fire_cooldown = if heavy { 0.72 } else { 0.40 };
        self.cross_spread = (self.cross_spread + 0.35).min(1.0);
        self.shots_fired += 1;
        if let Some(a) = audio {
            a.fire(false);
        }
        let cam = scene.camera();
        let eye = cam.eye;
        let fwd = (cam.target - cam.eye).normalize_or_zero();
        let mut best_bot: Option<(usize, f32, Vec3)> = None;
        for (i, bot) in self.bots.iter().enumerate() {
            if !bot.alive {
                continue;
            }
            let target_pt = bot.last_pos + Vec3::Y * 0.45;
            let to_bot = target_pt - eye;
            let dist = to_bot.length();
            if dist <= 3.1 && dist > 0.05 {
                let dir = to_bot / dist;
                if fwd.dot(dir) >= 0.68 && best_bot.is_none_or(|(_, bd, _)| dist < bd) {
                    best_bot = Some((i, dist, target_pt));
                }
            }
        }
        let dmg = if heavy {
            FpsWeaponKind::TacticalKnife.crit_damage()
        } else {
            FpsWeaponKind::TacticalKnife.damage()
        };
        if let Some((idx, _, pt)) = best_bot {
            let name = self.bots[idx].node_name.clone();
            return self.apply_damage_to_node(
                &name,
                pt,
                dmg,
                dmg * 1.4,
                false,
                FpsWeaponKind::TacticalKnife.short_tag(),
                FpsWeaponKind::TacticalKnife.kill_reward(),
                scene,
                runtime,
                audio,
            );
        }
        if let Ok(hit) = scene.pointer_event(runtime, PointerPhase3d::Down, screen_center, scale_factor) {
            if hit.hit && hit.distance <= 3.2 {
                return self.apply_damage_to_node(
                    &hit.node_id,
                    Vec3::from_array(hit.point),
                    dmg,
                    dmg * 1.4,
                    false,
                    FpsWeaponKind::TacticalKnife.short_tag(),
                    FpsWeaponKind::TacticalKnife.kill_reward(),
                    scene,
                    runtime,
                    audio,
                );
            }
        }
        None
    }

    pub fn fire_center(
        &mut self,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
        screen_center: Vec2,
        scale_factor: f32,
        moving: bool,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.fire_cooldown > 0.0 || self.reload_timer > 0.0 {
            return None;
        }
        if self.weapon.is_melee() {
            return self.knife_slash(false, scene, runtime, audio, screen_center, scale_factor);
        }
        let idx = self.weapon_index();
        if self.ammo[idx] == 0 {
            let _ = self.start_reload(Some(scene), audio);
            return Some(("RELOADING...".into(), 0.9));
        }
        self.ammo[idx] -= 1;
        self.fire_cooldown = self.weapon.cooldown();
        self.spray_count = (self.spray_count + 1).min(15);
        self.spray_reset_timer = 0.34;
        self.cross_spread = (self.cross_spread + 0.45).min(1.0);
        self.shots_fired += 1;

        if let Some(a) = audio {
            a.fire(matches!(self.weapon, FpsWeaponKind::AwpSniper));
        }

        // Apply dynamic CS movement/spray jitter before shooting
        let inacc = self.dynamic_inaccuracy_px(moving);
        let aim_px = if inacc > 2.2 {
            let jx = (self.next_rand() - 0.5) * inacc * 0.65;
            let jy = (self.next_rand() - 0.5) * inacc * 0.65;
            Vec2::new(screen_center.x + jx, screen_center.y + jy)
        } else {
            screen_center
        };

        // Apply CS camera recoil kick (upward pitch + spray horizontal sway)
        let (kick_pitch, kick_yaw) = match self.weapon {
            FpsWeaponKind::AkRifle => {
                let crouch_k = if self.crouching { 0.62 } else { 1.0 };
                let s = self.spray_count as f32;
                let pitch = (0.017 + (s * 0.0022).min(0.014)) * crouch_k;
                let yaw = if self.spray_count >= 4 {
                    let sign = if ((self.spray_count / 3) % 2) == 0 { 1.0 } else { -1.0 };
                    sign * 0.011 * crouch_k
                } else {
                    0.0
                };
                (pitch, yaw)
            }
            FpsWeaponKind::AwpSniper => (0.042, 0.0),
            FpsWeaponKind::DeaglePistol => (0.032, (self.next_rand() - 0.5) * 0.010),
            FpsWeaponKind::TacticalKnife => (0.0, 0.0),
        };
        self.pending_recoil_pitch += kick_pitch;
        self.pending_recoil_yaw += kick_yaw;
        self.recoil_accum_pitch = (self.recoil_accum_pitch + kick_pitch).min(0.24);

        let mut toast = None;
        if let Ok(hit) = scene.pointer_event(runtime, PointerPhase3d::Down, aim_px, scale_factor) {
            if hit.hit {
                toast = self.apply_damage_to_node(
                    &hit.node_id,
                    Vec3::from_array(hit.point),
                    self.weapon.damage(),
                    self.weapon.crit_damage(),
                    false,
                    self.weapon.short_tag(),
                    self.weapon.kill_reward(),
                    scene,
                    runtime,
                    audio,
                );
            }
        }
        // Bolt-action AWP unscopes during bolt cycle just like CS
        if self.weapon == FpsWeaponKind::AwpSniper && self.scope_level > 0 {
            self.clear_scope(scene);
        }
        if self.ammo[idx] == 0 {
            let _ = self.start_reload(Some(scene), audio);
        }
        toast
    }

    pub fn take_camera_recoil_look(&mut self, dt: f32, look_sensitivity: f32) -> Vec2 {
        let sens = look_sensitivity.max(0.0005);
        let mut pitch_delta = 0.0;
        let mut yaw_delta = 0.0;
        if self.pending_recoil_pitch.abs() > 1e-5 || self.pending_recoil_yaw.abs() > 1e-5 {
            pitch_delta += self.pending_recoil_pitch;
            yaw_delta += self.pending_recoil_yaw;
            self.pending_recoil_pitch = 0.0;
            self.pending_recoil_yaw = 0.0;
        } else if self.spray_reset_timer <= 0.0 && self.recoil_accum_pitch > 0.0005 {
            let recover = (self.recoil_accum_pitch * (6.5 * dt).min(1.0)).min(self.recoil_accum_pitch);
            self.recoil_accum_pitch -= recover;
            pitch_delta -= recover * 0.72;
        }
        // CameraController3d: look.x > 0 turns right (yaw -), look.y < 0 tilts pitch up (+)
        Vec2::new(yaw_delta / sens, -pitch_delta / sens)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_damage_to_node(
        &mut self,
        node_id: &str,
        hit_point: Vec3,
        base_dmg: f32,
        crit_dmg: f32,
        force_splash: bool,
        weapon_tag: &str,
        kill_reward: u32,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        let mut hit_idx = None;
        for (i, bot) in self.bots.iter().enumerate() {
            if bot.alive
                && (node_id == bot.node_name
                    || (force_splash && node_id.starts_with("sentinel") && (hit_point - bot.last_pos).length() < 2.2))
            {
                hit_idx = Some(i);
                break;
            }
        }
        let i = hit_idx?;
        if weapon_tag != "HE" {
            self.shots_hit += 1;
        }
        let is_crit = hit_point.y - self.bots[i].last_pos.y > 0.30;
        let dmg = if is_crit { crit_dmg } else { base_dmg };
        self.damage_dealt += dmg;
        self.bots[i].hp = (self.bots[i].hp - dmg).max(0.0);
        let killed = self.bots[i].hp <= 0.0;
        self.hitmarker_timer = 0.24;
        self.hitmarker_kind = if killed {
            HitmarkerKind::Kill
        } else if is_crit {
            HitmarkerKind::Crit
        } else {
            HitmarkerKind::Hit
        };
        if is_crit {
            self.headshots += 1;
        }
        self.score += if killed {
            250 + if is_crit { 100 } else { 0 }
        } else if is_crit {
            60
        } else {
            30
        };
        if let Some(a) = audio {
            a.play_hit(is_crit || killed);
        }
        if killed {
            let kill_msg = self.bots[i].kill_msg.clone();
            let victim = self.bots[i].display_name.clone();
            let was_boss = self.bots[i].is_boss;
            self.bots[i].alive = false;
            self.kills += 1;
            self.kill_streak = if self.kill_streak_timer > 0.0 {
                self.kill_streak + 1
            } else {
                1
            };
            self.kill_streak_timer = 4.2;
            let reward = kill_reward + if was_boss { 500 } else { 0 };
            self.cash += reward;
            self.push_kill_feed(weapon_tag, &victim, is_crit, reward);
            let _ = scene.send(runtime, &kill_msg);
            if let Some(msg) = self.advance_wave_if_cleared(scene, runtime, audio) {
                return Some(msg);
            }
            let streak_msg = match self.kill_streak {
                2 => "DOUBLE KILL!",
                3 => "TRIPLE KILL!",
                4.. => "DOMINATING!",
                _ if was_boss => "JUGGERNAUT ELIMINATED!",
                _ if is_crit => "HEADSHOT!",
                _ => "ELIMINATED",
            };
            return Some((format!("{streak_msg} +${reward}"), 1.2));
        }
        None
    }

    fn push_kill_feed(&mut self, weapon_tag: &str, victim: &str, headshot: bool, reward: u32) {
        self.kill_feed.insert(
            0,
            FpsKillFeedEntry {
                weapon_tag: weapon_tag.to_owned(),
                victim: victim.to_owned(),
                headshot,
                reward,
                age: 0.0,
            },
        );
        self.kill_feed.truncate(4);
    }

    pub fn advance_wave_if_cleared(
        &mut self,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.bots.iter().any(|b| b.alive) {
            return None;
        }
        if self.wave < self.total_waves {
            self.wave += 1;
            self.shield = (self.shield + 35.0).min(self.max_shield);
            self.grenades = (self.grenades + 1).min(2);
            self.cash += 350;
            self.spawn_wave_bots(self.wave);
            let _ = scene.send(runtime, &self.manifest.respawn_wave_msg);
            if let Some(a) = audio {
                a.play_pickup();
            }
            Some((
                format!(
                    "ROUND {}/{} — +$350 +1 HE GRENADE!",
                    self.wave, self.total_waves
                ),
                2.0,
            ))
        } else {
            self.victory = true;
            self.clear_scope(scene);
            if let Some(a) = audio {
                a.play_victory();
            }
            Some(("COUNTER-TERRORISTS WIN — SECTOR SECURED!".into(), 4.0))
        }
    }

    fn next_rand(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng_state >> 32) as u32) as f32 / (u32::MAX as f32)
    }

    fn detonate_grenade(
        &mut self,
        pos: Vec3,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        self.explosion_flash_timer = 0.35;
        if let Some(a) = audio {
            a.play_enemy_fire();
            a.play_hit(true);
        }
        let mut toast = None;
        let radius = 6.2_f32;
        let targets: Vec<(String, Vec3)> = self
            .bots
            .iter()
            .filter(|b| b.alive)
            .map(|b| (b.node_name.clone(), b.last_pos))
            .collect();
        for (name, bpos) in targets {
            let dist = (bpos - pos).length();
            if dist <= radius {
                let falloff = (1.0 - (dist / radius).powf(1.2)).max(0.25);
                let dmg = 115.0 * falloff;
                if let Some(msg) = self.apply_damage_to_node(
                    &name,
                    bpos,
                    dmg,
                    dmg,
                    false,
                    "HE",
                    300,
                    scene,
                    runtime,
                    audio,
                ) {
                    toast = Some(msg);
                }
            }
        }
        toast.or_else(|| Some(("HE DETONATED!".into(), 0.8)))
    }

    pub fn sync_scene(
        &mut self,
        dt: f32,
        player_moving: bool,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated {
            self.clear_scope(scene);
            return None;
        }
        let mut toast = None;
        self.time_elapsed += dt;
        self.fire_cooldown = (self.fire_cooldown - dt).max(0.0);
        self.cross_spread = (self.cross_spread - 2.6 * dt).max(0.0);
        self.hitmarker_timer = (self.hitmarker_timer - dt).max(0.0);
        self.damage_flash_timer = (self.damage_flash_timer - dt).max(0.0);
        self.damage_dir_timer = (self.damage_dir_timer - dt).max(0.0);
        self.explosion_flash_timer = (self.explosion_flash_timer - dt).max(0.0);
        self.airborne_timer = (self.airborne_timer - dt).max(0.0);
        self.kill_streak_timer = (self.kill_streak_timer - dt).max(0.0);
        if self.kill_streak_timer <= 0.0 {
            self.kill_streak = 0;
        }
        self.spray_reset_timer = (self.spray_reset_timer - dt).max(0.0);
        if self.spray_reset_timer <= 0.0 {
            self.spray_count = 0;
        }
        self.medkit_cooldown = (self.medkit_cooldown - dt).max(0.0);
        self.shield_cooldown = (self.shield_cooldown - dt).max(0.0);
        self.no_damage_timer += dt;

        for entry in &mut self.kill_feed {
            entry.age += dt;
        }
        self.kill_feed.retain(|e| e.age < 4.5);

        // Smooth CS crouch eye-height transition
        let crouch_target = if self.crouching { 1.0 } else { 0.0 };
        self.crouch_blend += (crouch_target - self.crouch_blend) * (10.0 * dt).min(1.0);
        scene.set_camera_eye_y_offset(-0.38 * self.crouch_blend);
        if self.crouching {
            self.crouch_frames += 1;
        }
        if self.scope_level > 0 {
            self.scoped_frames += 1;
        }

        if self.reload_timer > 0.0 {
            self.reload_timer = (self.reload_timer - dt).max(0.0);
            if self.reload_timer == 0.0 {
                let idx = self.weapon_index();
                self.ammo[idx] = self.weapon.mag_size();
                toast = Some(("RELOADED".into(), 0.8));
            }
        }

        if self.no_damage_timer >= 3.0 && self.shield < self.max_shield {
            self.shield = (self.shield + 14.0 * dt).min(self.max_shield);
        }

        let cam = scene.camera();
        let eye = cam.eye;
        let fwd = (cam.target - cam.eye).normalize_or_zero();
        self.player_pos = eye;
        let yaw = (-fwd.x).atan2(-fwd.z);
        let pitch = fwd.y.clamp(-0.99, 0.99).asin();
        self.player_yaw = yaw;
        self.player_pitch = pitch;
        if let Some(prev_y) = self.prev_yaw_sample {
            let dy = (yaw - prev_y + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.yaw_accum_unwrapped += dy;
        } else {
            self.yaw_accum_unwrapped = 0.0;
            self.min_yaw_rad = 0.0;
            self.max_yaw_rad = 0.0;
            self.min_pitch_rad = pitch;
            self.max_pitch_rad = pitch;
        }
        self.prev_yaw_sample = Some(yaw);
        self.min_yaw_rad = self.min_yaw_rad.min(self.yaw_accum_unwrapped);
        self.max_yaw_rad = self.max_yaw_rad.max(self.yaw_accum_unwrapped);
        self.min_pitch_rad = self.min_pitch_rad.min(pitch);
        self.max_pitch_rad = self.max_pitch_rad.max(pitch);
        self.player_2d = self.norm_2d(eye);

        // Advance active HE grenades and detonate expired fuses
        let [min_x, max_x, min_z, max_z] = self.manifest.arena_bounds;
        let mut detonated = Vec::new();
        for g in &mut self.active_grenades {
            g.fuse -= dt;
            g.vel.y -= 14.5 * dt;
            g.pos += g.vel * dt;
            if g.pos.y < 0.25 {
                g.pos.y = 0.25;
                g.vel.y = (-g.vel.y * 0.44).max(0.0);
                g.vel.x *= 0.76;
                g.vel.z *= 0.76;
            }
            if g.pos.x < min_x || g.pos.x > max_x {
                g.pos.x = g.pos.x.clamp(min_x, max_x);
                g.vel.x = -g.vel.x * 0.65;
            }
            if g.pos.z < min_z || g.pos.z > max_z {
                g.pos.z = g.pos.z.clamp(min_z, max_z);
                g.vel.z = -g.vel.z * 0.65;
            }
        }
        let mut i = 0;
        while i < self.active_grenades.len() {
            if self.active_grenades[i].fuse <= 0.0 {
                let g = self.active_grenades.swap_remove(i);
                detonated.push(g.pos);
            } else {
                i += 1;
            }
        }
        for dpos in detonated {
            if let Some(msg) = self.detonate_grenade(dpos, scene, runtime, audio) {
                toast = Some(msg);
            }
        }

        // Pickups (Medkit & Armor/Shield Cell)
        if let Some(pos_arr) = self.manifest.medkit_pos {
            let mpos = Vec3::from_array(pos_arr);
            if self.medkit_cooldown <= 0.0 && self.hp < self.max_hp && (eye - mpos).length() < 1.8 {
                self.hp = (self.hp + 40.0).min(self.max_hp);
                self.medkit_cooldown = 12.0;
                if let Some(a) = audio {
                    a.play_pickup();
                }
                toast = Some(("MEDKIT +40 HP".into(), 1.1));
            }
        }
        if let Some(pos_arr) = self.manifest.shield_pos {
            let spos = Vec3::from_array(pos_arr);
            if self.shield_cooldown <= 0.0 && self.shield < self.max_shield && (eye - spos).length() < 1.8 {
                self.shield = (self.shield + 50.0).min(self.max_shield);
                self.shield_cooldown = 12.0;
                if let Some(a) = audio {
                    a.play_pickup();
                }
                toast = Some(("KEVLAR +50 ARMOR".into(), 1.1));
            }
        }

        // Physics trigger events (plasma bolts hitting targets & jump pads)
        let (next_cursor, events) = scene.physics_events_since(self.event_cursor);
        self.event_cursor = next_cursor;
        let mut bolt_hit_pos: Option<(String, Vec3)> = None;
        for ev in &events {
            if ev.kind == "TriggerEnter" {
                if ev.first.name == "plasma_bolt" && ev.second.name.starts_with("sentinel") {
                    let target_node = match ev.second.name.as_str() {
                        "sentinel_target" => "target_proxy",
                        "sentinel_target_2" => "target_proxy_2",
                        "sentinel_target_3" => "target_proxy_3",
                        other => other,
                    };
                    let hit_pos = scene.node_world_position(target_node).unwrap_or(eye);
                    bolt_hit_pos = Some((target_node.to_owned(), hit_pos));
                } else if ev.first.name.starts_with("launch_zone") && ev.second.name == "player" {
                    self.airborne_timer = 0.9;
                    if let Some(a) = audio {
                        a.play_boost();
                    }
                    toast = Some(("JUMP PAD BOOST!".into(), 0.9));
                }
            }
        }
        if let Some((bname, bpos)) = bolt_hit_pos {
            if let Some(msg) = self.apply_damage_to_node(
                &bname,
                bpos,
                95.0,
                145.0,
                true,
                "PLASMA",
                300,
                scene,
                runtime,
                audio,
            ) {
                toast = Some(msg);
            }
        }

        // Sync live bot positions, minimap markers & LOS return fire
        for idx in 0..self.bots.len() {
            let name = self.bots[idx].node_name.clone();
            if let Some(pos) = scene.node_world_position(&name) {
                self.bots[idx].last_pos = pos;
                if pos.y < -2.5 && self.bots[idx].alive {
                    self.bots[idx].hp = 0.0;
                    self.bots[idx].alive = false;
                    self.kills += 1;
                    self.cash += 300;
                    if let Some(msg) = self.advance_wave_if_cleared(scene, runtime, audio) {
                        toast = Some(msg);
                    }
                }
            }
            if !self.bots[idx].alive {
                continue;
            }
            self.bots[idx].fire_timer -= dt;
            if self.bots[idx].fire_timer <= 0.0 {
                let is_boss = self.bots[idx].is_boss;
                let base_cd = if is_boss {
                    1.25
                } else {
                    (2.05 - self.wave as f32 * 0.14).max(1.25)
                };
                self.bots[idx].fire_timer = base_cd + self.next_rand() * 0.65;

                let bot_eye = self.bots[idx].last_pos + Vec3::Y * 0.55;
                let to_player = eye - bot_eye;
                let dist = to_player.length();
                if dist > 1.2 && dist < 34.0 {
                    let dir = to_player / dist;
                    let origin = bot_eye + dir * 0.85;
                    let check_dist = (dist - 1.2).max(0.2);
                    let los_clear = match scene.physics_raycast(origin, dir, check_dist) {
                        Ok(Some(hit)) => hit.body.name == "player" || hit.body.name.starts_with("sentinel"),
                        _ => true,
                    };
                    if los_clear {
                        if let Some(a) = audio {
                            a.play_enemy_fire();
                        }
                        let _ = scene.send(runtime, "BotFire");
                        let base_acc = if is_boss { 0.48 } else { 0.34 };
                        let crouch_mult = if self.crouching { 0.78 } else { 1.0 };
                        let hit_chance = if player_moving {
                            base_acc * 0.50 * crouch_mult
                        } else {
                            base_acc * crouch_mult
                        };
                        if self.next_rand() < hit_chance {
                            let dmg = if is_boss { 12.0 } else { 7.0 };
                            let attacker_pos = self.bots[idx].last_pos;
                            self.apply_player_damage_from(dmg, Some(attacker_pos), audio);
                            if self.defeated {
                                toast = Some(("TERRORISTS WIN — ELIMINATED".into(), 4.0));
                            }
                        }
                    }
                }
            }
        }

        self.bots_2d = self
            .bots
            .iter()
            .filter(|b| b.alive)
            .map(|b| (self.norm_2d(b.last_pos), true, b.is_boss))
            .collect();

        toast
    }

    pub fn yaw_span_deg(&self) -> f32 {
        (self.max_yaw_rad - self.min_yaw_rad).to_degrees()
    }

    pub fn pitch_span_deg(&self) -> f32 {
        (self.max_pitch_rad - self.min_pitch_rad).to_degrees()
    }

    pub fn weapons_used_count(&self) -> u32 {
        self.weapons_used_mask.count_ones()
    }

    fn apply_player_damage_from(
        &mut self,
        mut dmg: f32,
        attacker_pos: Option<Vec3>,
        audio: &mut Option<SceneAudio>,
    ) {
        self.no_damage_timer = 0.0;
        self.damage_flash_timer = 0.35;
        if let Some(apos) = attacker_pos {
            let to_atk = apos - self.player_pos;
            let atk_yaw = (-to_atk.x).atan2(-to_atk.z);
            let rel = (atk_yaw - self.player_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.damage_dir_rel_yaw = rel;
            self.damage_dir_timer = 0.85;
        }
        if self.shield > 0.0 {
            let absorbed = (self.shield.min(dmg * 0.65)).min(self.shield);
            self.shield -= absorbed;
            dmg -= absorbed;
        }
        if dmg > 0.0 {
            self.hp = (self.hp - dmg).max(0.0);
        }
        if self.hp <= 0.0 {
            self.defeated = true;
            if let Some(a) = audio {
                a.play_defeat();
            }
        } else if let Some(a) = audio {
            a.play_damage();
        }
    }

    fn view_radar<'a>(&self, cyan: Color, emerald: Color, gold: Color, coral: Color) -> SurfaceElement<'a, String> {
        let map_w = 136.0_f32;
        let map_h = 104.0_f32;
        let mut map_layers: Vec<SurfaceElement<'a, String>> = vec![container(
            Space::new().width(map_w).height(map_h),
        )
        .style(|_| iced::widget::container::Style {
            background: Some(Background::Color(Color::from_rgba8(8, 16, 28, 0.74))),
            border: Border {
                color: Color::from_rgba8(86, 226, 248, 0.42),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        })
        .into()];
        for [px, py] in &self.pads_2d {
            let lx = (px * (map_w - 10.0) + 2.0).max(0.0);
            let ty = (py * (map_h - 10.0) + 2.0).max(0.0);
            map_layers.push(
                container(container(Space::new().width(6.0).height(6.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(cyan)),
                        border: Border { radius: 3.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                }))
                .padding(Padding { top: ty, left: lx, right: 0.0, bottom: 0.0 })
                .into(),
            );
        }
        if let Some([mx, my]) = self.medkit_2d {
            let lx = (mx * (map_w - 10.0) + 2.0).max(0.0);
            let ty = (my * (map_h - 10.0) + 2.0).max(0.0);
            map_layers.push(
                container(container(Space::new().width(6.0).height(6.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(emerald)),
                        border: Border { radius: 2.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                }))
                .padding(Padding { top: ty, left: lx, right: 0.0, bottom: 0.0 })
                .into(),
            );
        }
        for &([bx, by], alive, is_boss) in &self.bots_2d {
            if !alive {
                continue;
            }
            let sz = if is_boss { 9.0 } else { 7.0 };
            let col = if is_boss { gold } else { coral };
            let lx = (bx * (map_w - 10.0) + 1.0).max(0.0);
            let ty = (by * (map_h - 10.0) + 1.0).max(0.0);
            map_layers.push(
                container(container(Space::new().width(sz).height(sz)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(col)),
                        border: Border {
                            color: Color::WHITE,
                            width: 1.0,
                            radius: (sz * 0.5).into(),
                        },
                        ..Default::default()
                    }
                }))
                .padding(Padding { top: ty, left: lx, right: 0.0, bottom: 0.0 })
                .into(),
            );
        }
        let plx = (self.player_2d[0] * (map_w - 10.0) + 1.0).max(0.0);
        let ply = (self.player_2d[1] * (map_h - 10.0) + 1.0).max(0.0);
        map_layers.push(
            container(container(Space::new().width(8.0).height(8.0)).style(move |_| {
                iced::widget::container::Style {
                    background: Some(Background::Color(Color::WHITE)),
                    border: Border {
                        color: cyan,
                        width: 1.5,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }
            }))
            .padding(Padding { top: ply, left: plx, right: 0.0, bottom: 0.0 })
            .into(),
        );
        stack(map_layers).width(map_w).height(map_h).into()
    }

    fn view_scope_overlay<'a>(&self, win_w: f32, win_h: f32, zoom_label: &str) -> SurfaceElement<'a, String> {
        let dark = Color::from_rgba8(4, 7, 12, 0.88);
        let scope_ring = (win_h * 0.72).clamp(240.0, 560.0);
        let side_w = ((win_w - scope_ring) * 0.5).max(32.0);
        let bar_h = ((win_h - scope_ring) * 0.5).max(20.0);
        let black_line = Color::from_rgba8(10, 12, 16, 0.94);
        let red_dot = Color::from_rgb8(255, 64, 64);

        let mask = column![
            container(Space::new().width(Length::Fill).height(bar_h))
                .style(move |_| iced::widget::container::Style {
                    background: Some(Background::Color(dark)),
                    ..Default::default()
                }),
            row![
                container(Space::new().width(side_w).height(scope_ring))
                    .style(move |_| iced::widget::container::Style {
                        background: Some(Background::Color(dark)),
                        ..Default::default()
                    }),
                container(Space::new().width(scope_ring).height(scope_ring))
                    .style(|_| iced::widget::container::Style {
                        background: None,
                        border: Border {
                            color: Color::from_rgba8(20, 26, 36, 0.96),
                            width: 10.0,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    }),
                container(Space::new().width(side_w).height(scope_ring))
                    .style(move |_| iced::widget::container::Style {
                        background: Some(Background::Color(dark)),
                        ..Default::default()
                    }),
            ]
            .height(scope_ring),
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .style(move |_| iced::widget::container::Style {
                    background: Some(Background::Color(dark)),
                    ..Default::default()
                }),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let lines = stack![
            container(container(Space::new().width(Length::Fill).height(1.5)).style(move |_| {
                iced::widget::container::Style {
                    background: Some(Background::Color(black_line)),
                    ..Default::default()
                }
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center),
            container(container(Space::new().width(1.5).height(Length::Fill)).style(move |_| {
                iced::widget::container::Style {
                    background: Some(Background::Color(black_line)),
                    ..Default::default()
                }
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center),
            container(container(Space::new().width(5.0).height(5.0)).style(move |_| {
                iced::widget::container::Style {
                    background: Some(Background::Color(red_dot)),
                    border: Border { radius: 2.5.into(), ..Default::default() },
                    ..Default::default()
                }
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
            container(text(format!("AWP OPTIC {zoom_label}")).size(13).color(Color::from_rgb8(255, 96, 96)))
                .padding([24, 0])
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(iced::alignment::Vertical::Bottom),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        stack![mask, lines]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    pub fn view_fps<'a>(
        &self,
        fps_smooth: f32,
        toast: Option<&(String, f32)>,
        win_w: f32,
        win_h: f32,
    ) -> SurfaceElement<'a, String> {
        let cyan = Color::from_rgb8(86, 226, 248);
        let gold = Color::from_rgb8(255, 212, 78);
        let coral = Color::from_rgb8(255, 96, 96);
        let emerald = Color::from_rgb8(88, 232, 158);
        let cs_green = Color::from_rgb8(76, 255, 118);
        let slate = Color::from_rgb8(178, 200, 224);

        let alive_bots = self.bots.iter().filter(|b| b.alive).count();
        let header = if self.stage_difficulty.is_empty() {
            format!("{}. {}", self.stage_index + 1, self.stage_name.to_uppercase())
        } else {
            format!(
                "{}. {} [{}]",
                self.stage_index + 1,
                self.stage_name.to_uppercase(),
                self.stage_difficulty.to_uppercase()
            )
        };
        let stance = if self.crouching {
            "CROUCH"
        } else if self.scope_level > 0 {
            "SCOPED"
        } else if self.walking {
            "WALK"
        } else {
            "STAND"
        };
        let top_left = container(
            column![
                text(header).size(13).color(cyan),
                row![
                    text(format!("ROUND {}/{}", self.wave, self.total_waves))
                        .size(20)
                        .color(gold),
                    text(format!("HOSTILES {alive_bots}"))
                        .size(16)
                        .color(if alive_bots > 0 { coral } else { emerald }),
                    text(format!("${}", self.cash)).size(16).color(emerald),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                text(format!(
                    "SCORE {:05} · K {} · HS {} · {} · SENS {:.2}x",
                    self.score, self.kills, self.headshots, stance, self.mouse_sens
                ))
                .size(11)
                .color(slate),
            ]
            .spacing(3),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)));

        let radar = self.view_radar(cyan, emerald, gold, coral);
        let mins = (self.time_elapsed / 60.0).floor() as u32;
        let secs = self.time_elapsed % 60.0;

        let mut feed_rows: Vec<SurfaceElement<'a, String>> = Vec::new();
        for kf in &self.kill_feed {
            let is_hs = kf.headshot;
            let hs_tag = if is_hs { " [HS]" } else { "" };
            feed_rows.push(
                container(
                    text(format!("YOU [{}]{hs_tag} {} +${}", kf.weapon_tag, kf.victim, kf.reward))
                        .size(11)
                        .color(if is_hs { gold } else { Color::WHITE }),
                )
                .padding([3, 8])
                .style(move |_| iced::widget::container::Style {
                    background: Some(Background::Color(Color::from_rgba8(14, 22, 34, 0.82))),
                    border: Border {
                        color: if is_hs { gold } else { coral },
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                })
                .into(),
            );
        }

        let top_right = column![
            container(
                column![
                    row![
                        text(format!("TIME {mins:02}:{secs:05.2}"))
                            .size(15)
                            .color(Color::WHITE),
                        text(format!("{:.0} FPS", fps_smooth.round()))
                            .size(13)
                            .color(slate),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(format!(
                        "ACC {:.0}% · DMG {:.0} · TRACK {}/{}",
                        self.accuracy_pct(),
                        self.damage_dealt,
                        self.stage_index + 1,
                        self.stage_count
                    ))
                    .size(11)
                    .color(gold),
                    radar,
                ]
                .spacing(4)
                .align_x(Alignment::End),
            )
            .padding([10, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55))),
            column(feed_rows).spacing(3).align_x(Alignment::End),
        ]
        .spacing(6)
        .align_x(Alignment::End);

        let top_bar = row![top_left, Space::new().width(Length::Fill), top_right]
            .align_y(Alignment::Start)
            .width(Length::Fill);

        // Center crosshair / scope / scoreboard / victory overlay
        let center_overlay: SurfaceElement<'a, String> = if self.victory || self.defeated {
            let (title, accent) = if self.victory {
                ("COUNTER-TERRORISTS WIN — SECTOR SECURED!", gold)
            } else {
                ("SIGNAL LOST — ELIMINATED", coral)
            };
            container(
                container(
                    column![
                        text(title).size(28).color(accent),
                        text(format!(
                            "TIME {mins:02}:{secs:05.2}   ·   SCORE {:05}   ·   CASH ${}",
                            self.score, self.cash
                        ))
                        .size(17)
                        .color(cyan),
                        text(format!(
                            "KILLS {}   ·   HEADSHOTS {}   ·   ACC {:.0}%   ·   DMG {:.0}",
                            self.kills,
                            self.headshots,
                            self.accuracy_pct(),
                            self.damage_dealt
                        ))
                        .size(14)
                        .color(slate),
                        text(if self.victory && self.stage_index + 1 < self.stage_count {
                            "Press [N] Next Arena   |   [R] Play Again   |   [ESC] Quit"
                        } else {
                            "Press [R] Play Again   |   [ESC] Quit"
                        })
                        .size(15)
                        .color(Color::WHITE),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .padding([24, 36])
                .style(move |_| hud_panel_style(accent)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else if self.scoreboard_open {
            let hs_pct = if self.kills == 0 {
                0.0
            } else {
                (self.headshots as f32 / self.kills as f32) * 100.0
            };
            let mut bot_lines: Vec<SurfaceElement<'a, String>> = Vec::new();
            for b in &self.bots {
                let status = if b.alive {
                    format!("ACTIVE  {:.0} HP", b.hp)
                } else {
                    "ELIMINATED".to_owned()
                };
                bot_lines.push(
                    row![
                        text(b.display_name.clone()).size(13).color(if b.is_boss { gold } else { coral }).width(150),
                        text(status).size(13).color(if b.alive { slate } else { emerald }),
                    ]
                    .into(),
                );
            }
            container(
                container(
                    column![
                        text(format!("TACTICAL SCOREBOARD — {} ({})", self.stage_name.to_uppercase(), stance)).size(18).color(gold),
                        row![
                            text("OPERATOR").size(12).color(cyan).width(150),
                            text("KILLS").size(12).color(cyan).width(65),
                            text("HS%").size(12).color(cyan).width(65),
                            text("ACC%").size(12).color(cyan).width(65),
                            text("DMG").size(12).color(cyan).width(70),
                            text("CASH").size(12).color(cyan).width(70),
                        ],
                        row![
                            text("PLAYER (CT)").size(14).color(Color::WHITE).width(150),
                            text(format!("{}", self.kills)).size(14).color(emerald).width(65),
                            text(format!("{hs_pct:.0}%")).size(14).color(gold).width(65),
                            text(format!("{:.0}%", self.accuracy_pct())).size(14).color(Color::WHITE).width(65),
                            text(format!("{:.0}", self.damage_dealt)).size(14).color(Color::WHITE).width(70),
                            text(format!("${}", self.cash)).size(14).color(emerald).width(70),
                        ],
                        Space::new().height(6),
                        text(format!("ROUND {}/{} HOSTILES", self.wave, self.total_waves)).size(12).color(coral),
                        column(bot_lines).spacing(3),
                    ]
                    .spacing(6),
                )
                .padding([18, 26])
                .style(move |_| hud_panel_style(cyan)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        } else {
            let spread = 4.0 + self.dynamic_inaccuracy_px(false) * 0.42 + self.cross_spread * 7.0;
            let ret_color = if self.hitmarker_timer > 0.0 {
                match self.hitmarker_kind {
                    HitmarkerKind::Kill => coral,
                    HitmarkerKind::Crit => gold,
                    HitmarkerKind::Hit => Color::WHITE,
                }
            } else if self.damage_flash_timer > 0.0 {
                coral
            } else {
                cs_green
            };
            let hit_badge = if self.hitmarker_timer > 0.0 {
                match self.hitmarker_kind {
                    HitmarkerKind::Kill => "KILL!",
                    HitmarkerKind::Crit => "HEADSHOT!",
                    HitmarkerKind::Hit => "HIT",
                }
            } else if self.reload_timer > 0.0 {
                "RELOADING..."
            } else if self.damage_dir_timer > 0.0 {
                let rel = self.damage_dir_rel_yaw;
                if rel.abs() < std::f32::consts::FRAC_PI_4 {
                    "^ INCOMING FRONT ^"
                } else if rel.abs() > 3.0 * std::f32::consts::FRAC_PI_4 {
                    "v INCOMING REAR v"
                } else if rel > 0.0 {
                    "< INCOMING LEFT <"
                } else {
                    "> INCOMING RIGHT >"
                }
            } else {
                ""
            };
            let crosshair_box = column![
                container(Space::new().width(2.0).height(8.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(ret_color)),
                        ..Default::default()
                    }
                }),
                row![
                    container(Space::new().width(8.0).height(2.0)).style(move |_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(ret_color)),
                            ..Default::default()
                        }
                    }),
                    Space::new().width(spread * 2.0),
                    container(Space::new().width(8.0).height(2.0)).style(move |_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(ret_color)),
                            ..Default::default()
                        }
                    }),
                ]
                .align_y(Alignment::Center),
                container(Space::new().width(2.0).height(8.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(ret_color)),
                        ..Default::default()
                    }
                }),
                if !hit_badge.is_empty() {
                    text(hit_badge).size(13).color(if self.damage_dir_timer > 0.0 && self.hitmarker_timer <= 0.0 { coral } else { ret_color })
                } else {
                    text("").size(12)
                },
            ]
            .spacing(2)
            .align_x(Alignment::Center);

            let toast_banner: SurfaceElement<'a, String> = if let Some((msg, _)) = toast {
                container(text(msg.clone()).size(16).color(gold))
                    .padding([7, 16])
                    .style(move |_| hud_panel_style(gold))
                    .into()
            } else {
                Space::new().height(0).into()
            };

            let lock_hint: SurfaceElement<'a, String> = if !self.mouse_locked {
                container(
                    text("CLICK VIEW TO LOCK MOUSE AIM  |  ESC: RELEASE/QUIT  |  ARROWS: LOOK BACKUP  |  [ / ]: SENS")
                        .size(12)
                        .color(gold),
                )
                .padding([6, 12])
                .style(move |_| hud_panel_style(Color::from_rgba8(255, 212, 78, 0.7)))
                .into()
            } else {
                Space::new().height(0).into()
            };

            stack![
                container(toast_banner)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([8, 0])
                    .align_x(Alignment::Center)
                    .align_y(iced::alignment::Vertical::Top),
                container(crosshair_box)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                container(lock_hint)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([8, 0])
                    .align_x(Alignment::Center)
                    .align_y(iced::alignment::Vertical::Bottom),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };

        // Bottom-left: HP / Kevlar Armor + CS controls
        let bar_w = 152.0_f32;
        let hp_fill = ((self.hp / self.max_hp) * bar_w).clamp(0.0, bar_w);
        let sh_fill = ((self.shield / self.max_shield) * bar_w).clamp(0.0, bar_w);
        let hp_color = if self.hp <= 35.0 { coral } else { emerald };
        let vitals_card = container(
            column![
                row![
                    text(format!("HP {:03.0}", self.hp)).size(14).color(hp_color).width(62),
                    container(row![
                        container(Space::new().width(hp_fill).height(8.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(hp_color)),
                                border: Border { radius: 4.0.into(), ..Default::default() },
                                ..Default::default()
                            }
                        }),
                        Space::new().width(Length::Fill),
                    ])
                    .width(bar_w)
                    .height(8.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(24, 36, 52, 0.9))),
                        border: Border { radius: 4.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(format!("ARM {:03.0}", self.shield)).size(13).color(cyan).width(62),
                    container(row![
                        container(Space::new().width(sh_fill).height(7.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(cyan)),
                                border: Border { radius: 3.5.into(), ..Default::default() },
                                ..Default::default()
                            }
                        }),
                        Space::new().width(Length::Fill),
                    ])
                    .width(bar_w)
                    .height(7.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(24, 36, 52, 0.9))),
                        border: Border { radius: 3.5.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text("[WASD] Move · [CTRL/C] Crouch · [SHIFT] Walk · [SPACE] Jump · [G] HE · [RMB] Scope/Stab · [Q] Switch · [TAB] Board")
                    .size(10)
                    .color(slate),
            ]
            .spacing(5),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.45)));

        // Bottom-right: CS Weapon Slots & Ammo
        let cur_ammo = self.current_ammo();
        let mag_sz = self.weapon.mag_size();
        let ammo_str = if self.weapon.is_melee() {
            "INF".to_owned()
        } else {
            format!("{cur_ammo:02} / {mag_sz:02}")
        };
        let ammo_color = if !self.weapon.is_melee() && cur_ammo == 0 {
            coral
        } else if !self.weapon.is_melee() && cur_ammo * 3 <= mag_sz {
            gold
        } else {
            Color::WHITE
        };
        let weapon_card = container(
            column![
                row![
                    text(self.weapon.name()).size(15).color(cyan),
                    text(ammo_str).size(26).color(ammo_color),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
                row![
                    text("[1] AK")
                        .size(11)
                        .color(if matches!(self.weapon, FpsWeaponKind::AkRifle) { gold } else { slate }),
                    text("[2] AWP")
                        .size(11)
                        .color(if matches!(self.weapon, FpsWeaponKind::AwpSniper) { gold } else { slate }),
                    text("[3] DEAGLE")
                        .size(11)
                        .color(if matches!(self.weapon, FpsWeaponKind::DeaglePistol) { gold } else { slate }),
                    text("[4] KNIFE")
                        .size(11)
                        .color(if matches!(self.weapon, FpsWeaponKind::TacticalKnife) { gold } else { slate }),
                    text(format!("[G] HE x{}", self.grenades))
                        .size(11)
                        .color(if self.grenades > 0 { emerald } else { slate }),
                ]
                .spacing(10),
            ]
            .spacing(4)
            .align_x(Alignment::End),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)));

        let bottom_bar = row![vitals_card, Space::new().width(Length::Fill), weapon_card]
            .align_y(Alignment::End)
            .width(Length::Fill);

        let base_hud = container(
            column![top_bar, center_overlay, bottom_bar]
                .spacing(4)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill);

        if let (Some(zoom_label), false, false) = (self.scope_zoom_label(), self.victory, self.defeated) {
            stack![self.view_scope_overlay(win_w, win_h, zoom_label), base_hud]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            base_hud.into()
        }
    }
}

/// Pure mouse/keyboard tactical FPS autopilot for closed-loop 3-stage victory verification.
pub(super) fn fps_autopilot_step(
    fps: &mut FpsHudState,
    cam: &Camera3d,
    look_sensitivity: f32,
    dt: f32,
    scene: Option<&LightingEnvSession>,
) -> (f32, f32, bool, bool, bool, CameraControlInput, bool, bool, bool, Option<FpsWeaponKind>) {
    fps.auto_strafe_timer += dt;
    fps.auto_jump_timer += dt;
    fps.auto_crouch_timer += dt;

    let mut target_pos: Option<(Vec3, bool)> = None;
    let mut best_d2 = f32::MAX;
    for bot in &fps.bots {
        if !bot.alive {
            continue;
        }
        let d2 = (bot.last_pos - cam.eye).length_squared();
        if d2 < best_d2 {
            best_d2 = d2;
            target_pos = Some((bot.last_pos + Vec3::Y * 0.36, bot.is_boss));
        }
    }

    let Some((aim_pt, is_boss)) = target_pos else {
        return (
            0.0,
            0.0,
            false,
            false,
            false,
            CameraControlInput::default(),
            false,
            false,
            false,
            None,
        );
    };

    let to_aim = aim_pt - cam.eye;
    let aim_dir = to_aim.normalize_or_zero();
    let cur_fwd = (cam.target - cam.eye).normalize_or_zero();
    let desired_yaw = (-aim_dir.x).atan2(-aim_dir.z);
    let cur_yaw = (-cur_fwd.x).atan2(-cur_fwd.z);
    let yaw_err = (desired_yaw - cur_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;

    let desired_pitch = aim_dir.y.clamp(-0.98, 0.98).asin();
    let cur_pitch = cur_fwd.y.clamp(-0.98, 0.98).asin();
    let pitch_err = desired_pitch - cur_pitch;

    let sens = look_sensitivity.max(0.0005);
    let max_step = 4.4 * dt;
    let look_x = -(yaw_err.clamp(-max_step, max_step)) / sens;
    let look_y = -(pitch_err.clamp(-max_step, max_step)) / sens;

    let dist = to_aim.length();
    let use_awp = is_boss || dist > 11.0 || (aim_pt.y - cam.eye.y).abs() > 1.25;
    let want_weapon = if use_awp {
        FpsWeaponKind::AwpSniper
    } else {
        FpsWeaponKind::AkRifle
    };
    let switch_weapon = if fps.weapon != want_weapon {
        Some(want_weapon)
    } else {
        None
    };

    let aim_angle = cur_fwd.dot(aim_dir).clamp(-1.0, 1.0).acos();
    let los_clear = match scene {
        Some(s) if dist > 1.2 => {
            let check_dist = (dist - 1.0).max(0.2);
            match s.physics_raycast(cam.eye + aim_dir * 0.65, aim_dir, check_dist) {
                Ok(Some(hit)) => hit.body.name.starts_with("sentinel"),
                _ => true,
            }
        }
        _ => true,
    };

    // Use CS AWP scope zoom when engaged at long range / elevated perch; settle 1+ frame before firing
    let want_scope = switch_weapon.is_none()
        && fps.weapon == FpsWeaponKind::AwpSniper
        && fps.scope_level == 0
        && fps.fire_cooldown <= 0.0
        && fps.reload_timer <= 0.0
        && los_clear
        && aim_angle < 0.30;

    // Crouch for precision AWP shot or close-in AK spray burst
    let crouch = (fps.weapon == FpsWeaponKind::AwpSniper && los_clear && aim_angle < 0.22)
        || (fps.auto_crouch_timer % 5.0 > 3.6);

    let throw_grenade = fps.grenades > 0
        && fps.time_elapsed > 1.5
        && dist < 14.5
        && aim_angle < 0.16
        && fps.active_grenades.is_empty();

    let mut forward = if fps.weapon == FpsWeaponKind::AwpSniper && los_clear {
        if dist > 15.5 { 0.8 } else { 0.0 }
    } else if dist > 11.5 {
        1.0
    } else if dist < 5.5 {
        -1.0
    } else {
        0.0
    };
    let mut strafe = if fps.weapon == FpsWeaponKind::AwpSniper && fps.scope_level > 0 {
        0.0
    } else if ((fps.auto_strafe_timer / 1.4) as u32) % 2 == 0 {
        1.0
    } else {
        -1.0
    };
    if fps.hp < 55.0 && fps.medkit_cooldown <= 0.0 {
        if let Some(mpos) = fps.manifest.medkit_pos {
            let to_med = Vec2::new(mpos[0] - cam.eye.x, mpos[2] - cam.eye.z).normalize_or_zero();
            let fwd2 = Vec2::new(cur_fwd.x, cur_fwd.z).normalize_or_zero();
            let right2 = Vec2::new(-fwd2.y, fwd2.x);
            forward = to_med.dot(fwd2).clamp(-1.0, 1.0);
            strafe = to_med.dot(right2).clamp(-1.0, 1.0);
        }
    }

    let jump = if fps.auto_jump_timer >= 2.2 {
        fps.auto_jump_timer = 0.0;
        true
    } else {
        false
    };

    if !los_clear {
        forward = if dist > 6.5 { 0.85 } else { 0.0 };
    }
    let fire = !want_scope && los_clear && aim_angle < 0.085 && fps.reload_timer <= 0.0;

    let cam_in = CameraControlInput {
        look: Vec2::new(look_x, look_y),
        pointer_locked: true,
        ..Default::default()
    };
    (
        forward,
        strafe,
        jump,
        crouch,
        false,
        cam_in,
        fire,
        want_scope,
        throw_grenade,
        switch_weapon,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::render3d::Projection;

    #[test]
    fn fps_manifest_and_cs_arsenal_specs() {
        let json = r#"{
            "total_waves": 5,
            "bot_nodes": ["target_proxy", "target_proxy_2", "target_proxy_3"],
            "jump_pads": [[6.0, 0.1, 6.0], [-6.0, 0.1, 6.0]],
            "boss_final_wave": true
        }"#;
        let mf: FpsManifest = serde_json::from_str(json).unwrap();
        assert_eq!(mf.total_waves, 5);
        assert_eq!(mf.jump_pads.len(), 2);
        assert!(mf.boss_final_wave);
        let state = FpsHudState::from_manifest(Some(&mf));
        assert_eq!(state.bots.len(), 3);
        assert_eq!(state.total_waves, 5);
        assert_eq!(state.grenades, 2);
        assert_eq!(state.cash, 800);
        assert_eq!(FpsWeaponKind::AkRifle.mag_size(), 30);
        assert!(FpsWeaponKind::AkRifle.is_auto());
        assert!(!FpsWeaponKind::AwpSniper.is_auto());
        assert!(FpsWeaponKind::TacticalKnife.is_melee());
        assert!(FpsWeaponKind::TacticalKnife.move_speed_scale() > FpsWeaponKind::AwpSniper.move_speed_scale());
    }

    #[test]
    fn fps_cs_crouch_walk_and_scope_accuracy_math() {
        let mut fps = FpsHudState::from_manifest(None);
        let still_ak = fps.dynamic_inaccuracy_px(false);
        let run_ak = fps.dynamic_inaccuracy_px(true);
        assert!(run_ak > still_ak);

        fps.set_crouch_and_walk(false, true);
        let walk_ak = fps.dynamic_inaccuracy_px(true);
        assert!(walk_ak < run_ak && walk_ak > still_ak);

        fps.set_crouch_and_walk(true, false);
        let crouch_ak = fps.dynamic_inaccuracy_px(false);
        assert!(crouch_ak < still_ak);
        assert!(fps.movement_speed_scale() < 0.45);

        fps.weapon = FpsWeaponKind::AwpSniper;
        fps.scope_level = 2;
        assert_eq!(fps.scope_fov(), Some(16.0));
        assert!(fps.effective_mouse_sens_mult() < 0.3);
        assert_eq!(fps.dynamic_inaccuracy_px(false), 0.0);
    }

    #[test]
    fn fps_recoil_kick_and_recovery_work() {
        let mut fps = FpsHudState::from_manifest(None);
        fps.pending_recoil_pitch = 0.03;
        fps.pending_recoil_yaw = 0.01;
        fps.recoil_accum_pitch = 0.03;
        let kick = fps.take_camera_recoil_look(1.0 / 60.0, 0.003);
        assert!(kick.y < 0.0, "upward pitch kick must produce negative look.y, got {kick:?}");
        assert!(kick.x > 0.0);

        fps.spray_reset_timer = 0.0;
        let recover = fps.take_camera_recoil_look(0.05, 0.003);
        assert!(recover.y > 0.0, "recoil recovery must pitch downward, got {recover:?}");
    }

    #[test]
    fn fps_autopilot_aims_upward_at_elevated_bot_and_uses_scope() {
        let mut fps = FpsHudState::from_manifest(None);
        fps.bots[0].last_pos = Vec3::new(4.0, 4.2, -9.0);
        fps.bots[1].alive = false;
        fps.bots[2].alive = false;

        let cam_off = Camera3d {
            eye: Vec3::new(0.0, 1.46, 8.4),
            target: Vec3::new(0.0, 1.46, 7.4),
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 71.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        let (_, _, _, _, _, look_off, fire_off, _, _, switch_w) =
            fps_autopilot_step(&mut fps, &cam_off, 0.0029, 1.0 / 60.0, None);
        assert!(look_off.look.x > 0.0, "expected +X yaw look, got {:?}", look_off.look);
        assert!(look_off.look.y < 0.0, "expected upward pitch look (<0), got {:?}", look_off.look);
        assert!(!fire_off);
        assert_eq!(switch_w, Some(FpsWeaponKind::AwpSniper));

        fps.weapon = FpsWeaponKind::AwpSniper;
        let aim_pt = fps.bots[0].last_pos + Vec3::Y * 0.36;
        let cam_aligned = Camera3d {
            eye: Vec3::new(0.0, 1.46, 8.4),
            target: aim_pt,
            up: Vec3::Y,
            projection: cam_off.projection,
        };
        let (_, _, _, crouch, _, _, fire_scoping, want_scope, _, _) =
            fps_autopilot_step(&mut fps, &cam_aligned, 0.0029, 1.0 / 60.0, None);
        assert!(want_scope);
        assert!(!fire_scoping);
        assert!(crouch);

        fps.scope_level = 1;
        let (_, _, _, _, _, _, fire_on, want_scope_2, _, _) =
            fps_autopilot_step(&mut fps, &cam_aligned, 0.0029, 1.0 / 60.0, None);
        assert!(!want_scope_2);
        assert!(fire_on);
    }

    #[test]
    fn fps_weapon_damage_crit_and_player_armor_absorb() {
        let mut fps = FpsHudState::from_manifest(None);
        assert_eq!(fps.hp, 100.0);
        assert_eq!(fps.shield, 100.0);

        let mut no_audio = None;
        fps.player_pos = Vec3::ZERO;
        fps.player_yaw = 0.0;
        fps.apply_player_damage_from(40.0, Some(Vec3::new(5.0, 0.0, 0.0)), &mut no_audio);
        // Armor absorbs 65% of damage (26) and HP takes remaining 14
        assert!((fps.shield - 74.0).abs() < 0.01);
        assert!((fps.hp - 86.0).abs() < 0.01);
        assert!(fps.damage_dir_timer > 0.5);
        assert!(fps.damage_dir_rel_yaw < 0.0, "attacker on +X right side => negative rel yaw");
        assert!(!fps.defeated);
    }
}
