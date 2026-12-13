use agp::host::iced_surface::SurfaceElement;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::lighting_env::{DirectionalShadowDef, PointLightDef};
use agp::render3d::postfx::{PostFxCinematicDef, PostFxDef};
use agp::render3d::Camera3d;
use glam::{EulerRot, Quat, Vec2, Vec3};
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Length, Padding};

use super::audio::SceneAudio;
use super::{hud_panel_style, LightingEnvSession, PointerPhase3d, SurfaceRuntime};
use autographics_auto_driver::lighting_env_scene::{SurfaceDecal, SurfaceDecalKind};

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

fn default_target_motion() -> String {
    "static".into()
}

fn default_target_speed() -> f32 {
    1.8
}

#[derive(Clone, Debug, serde::Deserialize)]
pub(super) struct FpsDropPoolNode {
    pub kind: String,
    pub node: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub(super) struct FpsInitialPickup {
    pub kind: String,
    pub position: [f32; 3],
    #[serde(default)]
    pub ammo: Option<u32>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub(super) struct FpsRangeTargetSpec {
    pub visual_node: String,
    pub hitbox_node: String,
    pub position: [f32; 3],
    #[serde(default = "default_target_motion")]
    pub motion: String,
    #[serde(default)]
    pub amplitude: f32,
    #[serde(default = "default_target_speed")]
    pub speed: f32,
    #[serde(default)]
    pub phase: f32,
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
    #[serde(default)]
    pub practice_range: bool,
    #[serde(default)]
    pub terrorist_theme: bool,
    #[serde(default)]
    pub player_body_node: Option<String>,
    #[serde(default)]
    pub vm_nodes: [Option<String>; 5],
    #[serde(default)]
    pub tp_weapon_nodes: [Option<String>; 4],
    #[serde(default)]
    pub grenade_nodes: Vec<String>,
    #[serde(default)]
    pub drop_pool_nodes: Vec<FpsDropPoolNode>,
    #[serde(default)]
    pub initial_pickups: Vec<FpsInitialPickup>,
    #[serde(default)]
    pub range_targets: Vec<FpsRangeTargetSpec>,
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

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag.to_ascii_lowercase().as_str() {
            "ak" | "ak47" | "rifle" | "m4" => Some(Self::AkRifle),
            "awp" | "sniper" => Some(Self::AwpSniper),
            "deagle" | "pistol" => Some(Self::DeaglePistol),
            "knife" => Some(Self::TacticalKnife),
            _ => None,
        }
    }

    pub fn cycle(self, delta: i32) -> Self {
        let idx = (self.slot() as i32 + delta).rem_euclid(4) as usize;
        Self::from_slot(idx)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::AkRifle => "AK-47 CARBINE",
            Self::AwpSniper => "AWP MAGNUM",
            Self::DeaglePistol => "DESERT EAGLE",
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

    pub fn supports_ads(self) -> bool {
        matches!(self, Self::AkRifle | Self::DeaglePistol)
    }

    pub fn droppable(self) -> bool {
        !self.is_melee()
    }

    pub fn mag_size(self) -> u32 {
        match self {
            Self::AkRifle => 30,
            Self::AwpSniper => 5,
            Self::DeaglePistol => 7,
            Self::TacticalKnife => 0,
        }
    }

    pub fn default_reserve(self) -> u32 {
        match self {
            Self::AkRifle => 90,
            Self::AwpSniper => 20,
            Self::DeaglePistol => 35,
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

    pub fn ads_fov(self) -> Option<f32> {
        match self {
            Self::AkRifle => Some(54.0),
            Self::DeaglePistol => Some(58.0),
            Self::AwpSniper | Self::TacticalKnife => None,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RangeMotion {
    Static,
    Horizontal,
    Peek,
    Vertical,
}

impl RangeMotion {
    fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "horizontal" | "strafe" => Self::Horizontal,
            "peek" => Self::Peek,
            "vertical" | "popup" => Self::Vertical,
            _ => Self::Static,
        }
    }

    pub fn is_dynamic(self) -> bool {
        !matches!(self, Self::Static)
    }
}

#[derive(Clone, Debug)]
pub(super) struct RangeTargetState {
    pub visual_node: String,
    pub hitbox_node: String,
    pub base_pos: Vec3,
    pub current_pos: Vec3,
    pub motion: RangeMotion,
    pub amplitude: f32,
    pub speed: f32,
    pub phase: f32,
    pub knocked_timer: f32,
    pub hit_recoil: f32,
    pub hits: u32,
    pub headshots: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct WallContact {
    pub left: bool,
    pub right: bool,
    pub front: bool,
    pub back: bool,
}

impl WallContact {
    pub fn any(self) -> bool {
        self.left || self.right || self.front || self.back
    }
}

#[derive(Clone, Debug)]
pub(super) struct DroppedWeapon {
    pub kind: FpsWeaponKind,
    pub ammo: u32,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub grounded: bool,
    pub pool_node: Option<String>,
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
    pub spin: f32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct FpsAutopilotCommand {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub crouch: bool,
    pub walk: bool,
    pub lean_input: f32,
    pub toggle_cover: bool,
    pub toggle_third_person: bool,
    pub turn_180: bool,
    pub drop_weapon: bool,
    pub pickup_weapon: bool,
    pub reload: bool,
    pub cam_input: CameraControlInput,
    pub fire: bool,
    pub want_scope: bool,
    pub ads_active: bool,
    pub throw_grenade: bool,
    pub switch_weapon: Option<FpsWeaponKind>,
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
    pub muzzle_flash_timer: f32,
    pub muzzle_flash_pos: Vec3,
    pub blast_light_timer: f32,
    pub blast_light_pos: Vec3,
    pub surface_decals: Vec<SurfaceDecal>,
    pub weapon: FpsWeaponKind,
    pub last_weapon: FpsWeaponKind,
    pub owned: [bool; 4],
    pub ammo: [u32; 4],
    pub reserve_ammo: [u32; 4],
    pub grenades: u32,
    pub active_grenades: Vec<ActiveGrenade>,
    pub dropped_weapons: Vec<DroppedWeapon>,
    pub range_targets: Vec<RangeTargetState>,
    pub fire_cooldown: f32,
    pub reload_timer: f32,
    pub reload_duration: f32,
    pub equip_timer: f32,
    pub knife_swing_timer: f32,
    pub knife_heavy: bool,
    pub grenade_throw_timer: f32,
    pub vm_recoil_kick: f32,
    pub walk_bob_phase: f32,
    pub scope_level: u8,
    pub ads_active: bool,
    pub ads_blend: f32,
    pub crouching: bool,
    pub crouch_blend: f32,
    pub crouch_jump_active: bool,
    pub walking: bool,
    pub grounded: bool,
    pub airborne_timer: f32,
    pub lean_input: f32,
    pub lean_blend: f32,
    pub wall_contact: WallContact,
    pub cover_hug: bool,
    pub third_person: bool,
    pub saved_third_person_before_scope: bool,
    pub turn_180_remaining: f32,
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
    pub player_eye: Vec3,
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
    pub auto_peek_timer: f32,
    pub auto_turn_done: bool,
    pub auto_drop_done: bool,
    pub auto_3p_frames: u32,
    pub min_yaw_rad: f32,
    pub max_yaw_rad: f32,
    pub min_pitch_rad: f32,
    pub max_pitch_rad: f32,
    pub yaw_accum_unwrapped: f32,
    pub prev_yaw_sample: Option<f32>,
    pub scoped_frames: u32,
    pub crouch_frames: u32,
    pub peek_frames: u32,
    pub third_person_frames: u32,
    pub wall_hug_frames: u32,
    pub ads_frames: u32,
    pub reloads_completed: u32,
    pub weapons_dropped: u32,
    pub weapons_picked_up: u32,
    pub turns_180: u32,
    pub range_static_hits: u32,
    pub range_moving_hits: u32,
    pub range_streak: u32,
    pub range_best_streak: u32,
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
            practice_range: false,
            terrorist_theme: false,
            player_body_node: None,
            vm_nodes: Default::default(),
            tp_weapon_nodes: Default::default(),
            grenade_nodes: Vec::new(),
            drop_pool_nodes: Vec::new(),
            initial_pickups: Vec::new(),
            range_targets: Vec::new(),
        });
        let total_waves = mf.total_waves.max(1);
        let spawn = Vec3::from_array(mf.spawn_position);
        let mut s = Self {
            manifest: mf.clone(),
            stage_name: if mf.practice_range {
                "CS Shooting Range".into()
            } else if mf.terrorist_theme {
                "Dust2: Long A".into()
            } else {
                "Signal Bastion".into()
            },
            stage_difficulty: if mf.practice_range {
                "Practice Range".into()
            } else {
                "Training".into()
            },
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
            muzzle_flash_timer: 0.0,
            muzzle_flash_pos: Vec3::ZERO,
            blast_light_timer: 0.0,
            blast_light_pos: Vec3::ZERO,
            surface_decals: Vec::new(),
            weapon: FpsWeaponKind::AkRifle,
            last_weapon: FpsWeaponKind::DeaglePistol,
            owned: [true, true, true, true],
            ammo: [
                FpsWeaponKind::AkRifle.mag_size(),
                FpsWeaponKind::AwpSniper.mag_size(),
                FpsWeaponKind::DeaglePistol.mag_size(),
                0,
            ],
            reserve_ammo: [
                FpsWeaponKind::AkRifle.default_reserve(),
                FpsWeaponKind::AwpSniper.default_reserve(),
                FpsWeaponKind::DeaglePistol.default_reserve(),
                0,
            ],
            grenades: if mf.practice_range { 3 } else { 2 },
            active_grenades: Vec::new(),
            dropped_weapons: Vec::new(),
            range_targets: Vec::new(),
            fire_cooldown: 0.0,
            reload_timer: 0.0,
            reload_duration: 0.0,
            equip_timer: 0.0,
            knife_swing_timer: 0.0,
            knife_heavy: false,
            grenade_throw_timer: 0.0,
            vm_recoil_kick: 0.0,
            walk_bob_phase: 0.0,
            scope_level: 0,
            ads_active: false,
            ads_blend: 0.0,
            crouching: false,
            crouch_blend: 0.0,
            crouch_jump_active: false,
            walking: false,
            grounded: true,
            airborne_timer: 0.0,
            lean_input: 0.0,
            lean_blend: 0.0,
            wall_contact: WallContact::default(),
            cover_hug: false,
            third_person: false,
            saved_third_person_before_scope: false,
            turn_180_remaining: 0.0,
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
            player_eye: spawn + Vec3::Y * 0.56,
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
            auto_peek_timer: 0.0,
            auto_turn_done: false,
            auto_drop_done: false,
            auto_3p_frames: 0,
            min_yaw_rad: 0.0,
            max_yaw_rad: 0.0,
            min_pitch_rad: 0.0,
            max_pitch_rad: 0.0,
            yaw_accum_unwrapped: 0.0,
            prev_yaw_sample: None,
            scoped_frames: 0,
            crouch_frames: 0,
            peek_frames: 0,
            third_person_frames: 0,
            wall_hug_frames: 0,
            ads_frames: 0,
            reloads_completed: 0,
            weapons_dropped: 0,
            weapons_picked_up: 0,
            turns_180: 0,
            range_static_hits: 0,
            range_moving_hits: 0,
            range_streak: 0,
            range_best_streak: 0,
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
        s.init_pickups_and_targets();
        if !mf.practice_range {
            s.spawn_wave_bots(1);
        }
        s
    }

    fn init_pickups_and_targets(&mut self) {
        self.dropped_weapons.clear();
        for p in &self.manifest.initial_pickups {
            if let Some(kind) = FpsWeaponKind::from_tag(&p.kind) {
                let pool_node = self.claim_drop_pool_node(kind);
                self.dropped_weapons.push(DroppedWeapon {
                    kind,
                    ammo: p.ammo.unwrap_or_else(|| kind.mag_size()),
                    pos: Vec3::from_array(p.position),
                    vel: Vec3::ZERO,
                    yaw: 0.35,
                    grounded: true,
                    pool_node,
                });
            }
        }
        self.range_targets = self
            .manifest
            .range_targets
            .iter()
            .map(|spec| {
                let base_pos = Vec3::from_array(spec.position);
                RangeTargetState {
                    visual_node: spec.visual_node.clone(),
                    hitbox_node: spec.hitbox_node.clone(),
                    base_pos,
                    current_pos: base_pos,
                    motion: RangeMotion::from_str(&spec.motion),
                    amplitude: spec.amplitude,
                    speed: spec.speed.max(0.2),
                    phase: spec.phase,
                    knocked_timer: 0.0,
                    hit_recoil: 0.0,
                    hits: 0,
                    headshots: 0,
                }
            })
            .collect();
    }

    fn claim_drop_pool_node(&self, kind: FpsWeaponKind) -> Option<String> {
        let wanted = match kind {
            FpsWeaponKind::AkRifle => "ak",
            FpsWeaponKind::AwpSniper => "awp",
            FpsWeaponKind::DeaglePistol => "deagle",
            FpsWeaponKind::TacticalKnife => return None,
        };
        for entry in &self.manifest.drop_pool_nodes {
            if entry.kind.eq_ignore_ascii_case(wanted)
                && !self
                    .dropped_weapons
                    .iter()
                    .any(|d| d.pool_node.as_deref() == Some(entry.node.as_str()))
            {
                return Some(entry.node.clone());
            }
        }
        None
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
        self.muzzle_flash_timer = 0.0;
        self.muzzle_flash_pos = Vec3::ZERO;
        self.blast_light_timer = 0.0;
        self.blast_light_pos = Vec3::ZERO;
        self.surface_decals.clear();
        self.weapon = FpsWeaponKind::AkRifle;
        self.last_weapon = FpsWeaponKind::DeaglePistol;
        self.owned = [true, true, true, true];
        self.ammo = [
            FpsWeaponKind::AkRifle.mag_size(),
            FpsWeaponKind::AwpSniper.mag_size(),
            FpsWeaponKind::DeaglePistol.mag_size(),
            0,
        ];
        self.reserve_ammo = [
            FpsWeaponKind::AkRifle.default_reserve(),
            FpsWeaponKind::AwpSniper.default_reserve(),
            FpsWeaponKind::DeaglePistol.default_reserve(),
            0,
        ];
        self.grenades = if self.manifest.practice_range { 3 } else { 2 };
        self.active_grenades.clear();
        self.fire_cooldown = 0.0;
        self.reload_timer = 0.0;
        self.reload_duration = 0.0;
        self.equip_timer = 0.0;
        self.knife_swing_timer = 0.0;
        self.knife_heavy = false;
        self.grenade_throw_timer = 0.0;
        self.vm_recoil_kick = 0.0;
        self.walk_bob_phase = 0.0;
        self.scope_level = 0;
        self.ads_active = false;
        self.ads_blend = 0.0;
        self.crouching = false;
        self.crouch_blend = 0.0;
        self.crouch_jump_active = false;
        self.walking = false;
        self.grounded = true;
        self.airborne_timer = 0.0;
        self.lean_input = 0.0;
        self.lean_blend = 0.0;
        self.wall_contact = WallContact::default();
        self.cover_hug = false;
        self.third_person = false;
        self.saved_third_person_before_scope = false;
        self.turn_180_remaining = 0.0;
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
        let spawn = Vec3::from_array(self.manifest.spawn_position);
        self.player_pos = spawn;
        self.player_eye = spawn + Vec3::Y * 0.56;
        self.player_yaw = 0.0;
        self.player_pitch = 0.0;
        self.medkit_cooldown = 0.0;
        self.shield_cooldown = 0.0;
        self.event_cursor = 0;
        self.auto_strafe_timer = 0.0;
        self.auto_jump_timer = 0.0;
        self.auto_crouch_timer = 0.0;
        self.auto_peek_timer = 0.0;
        self.auto_turn_done = false;
        self.auto_drop_done = false;
        self.auto_3p_frames = 0;
        self.min_yaw_rad = 0.0;
        self.max_yaw_rad = 0.0;
        self.min_pitch_rad = 0.0;
        self.max_pitch_rad = 0.0;
        self.yaw_accum_unwrapped = 0.0;
        self.prev_yaw_sample = None;
        self.scoped_frames = 0;
        self.crouch_frames = 0;
        self.peek_frames = 0;
        self.third_person_frames = 0;
        self.wall_hug_frames = 0;
        self.ads_frames = 0;
        self.reloads_completed = 0;
        self.weapons_dropped = 0;
        self.weapons_picked_up = 0;
        self.turns_180 = 0;
        self.range_static_hits = 0;
        self.range_moving_hits = 0;
        self.range_streak = 0;
        self.range_best_streak = 0;
        self.weapons_used_mask = 1;
        self.grenades_thrown = 0;
        self.init_pickups_and_targets();
        if !self.manifest.practice_range {
            self.spawn_wave_bots(1);
        } else {
            self.bots.clear();
        }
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
            let display_name = if self.manifest.terrorist_theme {
                if is_boss {
                    "T-COMMANDER".to_owned()
                } else {
                    format!("TERRORIST-{}", idx + 1)
                }
            } else if is_boss {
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

    pub fn current_reserve(&self) -> u32 {
        self.reserve_ammo[self.weapon_index()]
    }

    pub fn accuracy_pct(&self) -> f32 {
        if self.shots_fired == 0 {
            100.0
        } else {
            (self.shots_hit as f32 / self.shots_fired as f32) * 100.0
        }
    }

    pub fn reload_progress(&self) -> Option<f32> {
        if self.reload_timer <= 0.0 || self.reload_duration <= 0.0 {
            None
        } else {
            Some((1.0 - self.reload_timer / self.reload_duration).clamp(0.0, 1.0))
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

    pub fn desired_fov_override(&self) -> Option<f32> {
        if let Some(fov) = self.scope_fov() {
            return Some(fov);
        }
        if self.ads_blend > 0.01 {
            if let Some(target_fov) = self.weapon.ads_fov() {
                let base_fov = 72.0_f32;
                return Some(base_fov + (target_fov - base_fov) * self.ads_blend);
            }
        }
        None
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
            _ if self.ads_blend > 0.25 => 0.72,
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
        self.crouch_jump_active = crouching && !self.grounded;
    }

    pub fn set_lean_input(&mut self, lean: f32) {
        self.lean_input = lean.clamp(-1.0, 1.0);
    }

    pub fn set_ads(&mut self, active: bool) {
        self.ads_active = active && self.weapon.supports_ads() && self.reload_timer <= 0.0;
    }

    pub fn notify_jump(&mut self) {
        self.airborne_timer = 0.52;
        self.grounded = false;
    }

    pub fn trigger_turn_180(&mut self) -> (String, f32) {
        if self.turn_180_remaining.abs() < 0.05 {
            self.turn_180_remaining = std::f32::consts::PI;
            self.turns_180 += 1;
        }
        ("180° TACTICAL TURN".into(), 0.7)
    }

    pub fn toggle_third_person(&mut self, scene: &mut LightingEnvSession) -> (String, f32) {
        if self.scope_level > 0 {
            self.clear_scope(scene);
        }
        self.third_person = !self.third_person;
        self.saved_third_person_before_scope = false;
        self.apply_camera_tactical_overrides(scene);
        (
            if self.third_person {
                "CAMERA: THIRD-PERSON (OTS)".into()
            } else {
                "CAMERA: FIRST-PERSON".into()
            },
            0.9,
        )
    }

    pub fn toggle_wall_hug(&mut self) -> Option<(String, f32)> {
        if !self.wall_contact.any() && !self.cover_hug {
            return Some(("NO COVER WALL NEARBY".into(), 0.8));
        }
        self.cover_hug = !self.cover_hug;
        Some((
            if self.cover_hug {
                "WALL COVER: BRACED ([Q/E] PEEK)".into()
            } else {
                "WALL COVER: RELEASED".into()
            },
            0.9,
        ))
    }

    pub fn movement_speed_scale(&self) -> f32 {
        if self.crouching {
            0.38
        } else if self.scope_level > 0 {
            0.46
        } else if self.ads_blend > 0.35 || self.cover_hug {
            0.54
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
        let ads_mult = 1.0 - 0.42 * self.ads_blend;
        let cover_mult = if self.cover_hug {
            0.78
        } else if self.wall_contact.any() {
            0.88
        } else {
            1.0
        };
        ((base + move_pen + air_pen) * stance_mult * ads_mult * cover_mult).clamp(0.0, 32.0)
    }

    fn apply_camera_tactical_overrides(&self, scene: &mut LightingEnvSession) {
        let peek_reach = if self.cover_hug { 0.60 } else { 0.50 };
        scene.set_camera_lateral_offset(self.lean_blend * peek_reach);
        scene.set_camera_roll_rad(-self.lean_blend * 0.13);
        let effective_tp = self.third_person && self.scope_level == 0;
        if effective_tp {
            scene.set_camera_third_person(Some(3.1), Vec3::new(0.52, 0.28, 0.0));
        } else {
            scene.set_camera_third_person(None, Vec3::ZERO);
        }
        scene.set_hide_view_space(effective_tp || self.scope_level > 0);
        scene.set_camera_fov_override(self.desired_fov_override());
    }

    pub fn clear_scope(&mut self, scene: &mut LightingEnvSession) {
        if self.scope_level != 0 {
            self.scope_level = 0;
            if self.saved_third_person_before_scope {
                self.third_person = true;
                self.saved_third_person_before_scope = false;
            }
            self.apply_camera_tactical_overrides(scene);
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
        if self.scope_level == 0 && self.third_person {
            self.saved_third_person_before_scope = true;
            self.third_person = false;
        }
        self.scope_level = (self.scope_level + 1) % 3;
        if self.scope_level == 0 && self.saved_third_person_before_scope {
            self.third_person = true;
            self.saved_third_person_before_scope = false;
        }
        self.apply_camera_tactical_overrides(scene);
        if let Some(a) = audio {
            a.play_reload();
        }
        match self.scope_zoom_label() {
            Some(zoom) => Some((format!("AWP OPTIC {zoom}"), 0.8)),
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
        if !self.owned[weapon.slot()] {
            return None;
        }
        self.clear_scope(scene);
        self.ads_active = false;
        self.ads_blend = 0.0;
        self.last_weapon = self.weapon;
        self.weapon = weapon;
        self.reload_timer = 0.0;
        self.reload_duration = 0.0;
        self.equip_timer = 0.24;
        self.spray_count = 0;
        self.fire_cooldown = 0.14;
        self.weapons_used_mask |= 1u8 << weapon.slot();
        self.apply_camera_tactical_overrides(scene);
        let _ = scene.send(runtime, weapon.equip_msg());
        if let Some(a) = audio {
            a.play_reload();
        }
        Some(weapon.name())
    }

    pub fn cycle_owned_weapon(&self, delta: i32) -> FpsWeaponKind {
        let mut cur = self.weapon;
        for _ in 0..4 {
            cur = cur.cycle(delta);
            if self.owned[cur.slot()] {
                return cur;
            }
        }
        FpsWeaponKind::TacticalKnife
    }

    pub fn quick_switch(
        &mut self,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<&'static str> {
        let target = if self.last_weapon != self.weapon && self.owned[self.last_weapon.slot()] {
            self.last_weapon
        } else {
            self.cycle_owned_weapon(1)
        };
        self.select_weapon(target, scene, runtime, audio)
    }

    fn best_fallback_weapon(&self) -> FpsWeaponKind {
        for kind in [
            FpsWeaponKind::AkRifle,
            FpsWeaponKind::AwpSniper,
            FpsWeaponKind::DeaglePistol,
            FpsWeaponKind::TacticalKnife,
        ] {
            if self.owned[kind.slot()] {
                return kind;
            }
        }
        FpsWeaponKind::TacticalKnife
    }

    pub fn drop_current_weapon(
        &mut self,
        cam: &Camera3d,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated {
            return None;
        }
        let kind = self.weapon;
        if !kind.droppable() {
            return Some(("CANNOT DROP TACTICAL KNIFE".into(), 0.9));
        }
        let slot = kind.slot();
        if !self.owned[slot] {
            return None;
        }
        self.clear_scope(scene);
        self.ads_active = false;
        self.ads_blend = 0.0;
        self.reload_timer = 0.0;
        self.reload_duration = 0.0;
        let saved_ammo = self.ammo[slot];
        self.owned[slot] = false;
        self.ammo[slot] = 0;
        self.weapons_dropped += 1;

        let fwd = (cam.target - cam.eye).normalize_or_zero();
        let drop_pos = self.player_pos + fwd * 0.72 + Vec3::Y * 0.18;
        let drop_vel = fwd * 6.2 + Vec3::Y * 2.1;
        let pool_node = self.claim_drop_pool_node(kind);
        self.dropped_weapons.push(DroppedWeapon {
            kind,
            ammo: saved_ammo,
            pos: drop_pos,
            vel: drop_vel,
            yaw: self.player_yaw + 0.6,
            grounded: false,
            pool_node,
        });

        let fallback = self.best_fallback_weapon();
        self.weapon = fallback;
        self.equip_timer = 0.22;
        self.fire_cooldown = 0.14;
        self.weapons_used_mask |= 1u8 << fallback.slot();
        self.apply_camera_tactical_overrides(scene);
        let _ = scene.send(runtime, fallback.equip_msg());
        if let Some(a) = audio {
            a.play_drop();
        }
        Some((format!("DROPPED {} — [F] PICK UP", kind.short_tag()), 1.2))
    }

    pub fn nearest_pickup_index(&self, max_dist: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (i, d) in self.dropped_weapons.iter().enumerate() {
            let horiz = Vec2::new(d.pos.x - self.player_pos.x, d.pos.z - self.player_pos.z).length();
            let vert = (d.pos.y - (self.player_pos.y - 0.55)).abs();
            if horiz <= max_dist && vert <= 1.8 && best.is_none_or(|(_, bd)| horiz < bd) {
                best = Some((i, horiz));
            }
        }
        best.map(|(i, _)| i)
    }

    pub fn pickup_nearest_weapon(
        &mut self,
        cam: &Camera3d,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated {
            return None;
        }
        let idx = self.nearest_pickup_index(2.85)?;
        let picked = self.dropped_weapons.swap_remove(idx);
        let slot = picked.kind.slot();
        if self.owned[slot] {
            let old_ammo = self.ammo[slot];
            let fwd = (cam.target - cam.eye).normalize_or_zero();
            let pool_node = self.claim_drop_pool_node(picked.kind);
            self.dropped_weapons.push(DroppedWeapon {
                kind: picked.kind,
                ammo: old_ammo,
                pos: self.player_pos + fwd * 0.65 + Vec3::Y * 0.15,
                vel: fwd * 3.8 + Vec3::Y * 1.4,
                yaw: self.player_yaw + 0.5,
                grounded: false,
                pool_node,
            });
        }
        self.owned[slot] = true;
        self.ammo[slot] = picked.ammo.min(picked.kind.mag_size());
        if self.reserve_ammo[slot] < picked.kind.mag_size() {
            self.reserve_ammo[slot] = picked.kind.default_reserve();
        }
        self.weapons_picked_up += 1;
        if self.weapon != picked.kind {
            self.last_weapon = self.weapon;
        }
        self.weapon = picked.kind;
        self.reload_timer = 0.0;
        self.reload_duration = 0.0;
        self.equip_timer = 0.24;
        self.clear_scope(scene);
        self.ads_active = false;
        self.ads_blend = 0.0;
        self.weapons_used_mask |= 1u8 << slot;
        self.apply_camera_tactical_overrides(scene);
        let _ = scene.send(runtime, picked.kind.equip_msg());
        if let Some(a) = audio {
            a.play_pickup();
        }
        Some((
            format!("PICKED UP {} ({}/{})", picked.kind.short_tag(), self.ammo[slot], picked.kind.mag_size()),
            1.2,
        ))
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
        if !self.owned[idx] || self.ammo[idx] >= self.weapon.mag_size() {
            return false;
        }
        if !self.manifest.practice_range && self.reserve_ammo[idx] == 0 {
            return false;
        }
        self.ads_active = false;
        self.ads_blend = 0.0;
        if let Some(scene) = scene {
            self.clear_scope(scene);
            self.apply_camera_tactical_overrides(scene);
        } else {
            self.scope_level = 0;
        }
        self.spray_count = 0;
        let dur = self.weapon.reload_seconds();
        self.reload_timer = dur;
        self.reload_duration = dur;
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
        self.grenade_throw_timer = 0.34;
        let fwd = (cam.target - cam.eye).normalize_or_zero();
        let launch_pos = self.player_eye + fwd * 0.72 + Vec3::Y * 0.08;
        let launch_vel = fwd * 15.8 + Vec3::Y * 4.4;
        self.active_grenades.push(ActiveGrenade {
            pos: launch_pos,
            vel: launch_vel,
            fuse: 1.25,
            spin: 0.0,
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
        self.knife_swing_timer = if heavy { 0.36 } else { 0.24 };
        self.knife_heavy = heavy;
        self.cross_spread = (self.cross_spread + 0.35).min(1.0);
        self.shots_fired += 1;
        if let Some(a) = audio {
            a.play_knife(heavy);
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
            if hit.hit && hit.distance <= 3.6 {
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
        let idx = self.weapon_index();
        if !self.owned[idx] {
            return None;
        }
        if self.weapon.is_melee() {
            return self.knife_slash(false, scene, runtime, audio, screen_center, scale_factor);
        }
        if self.ammo[idx] == 0 {
            if self.start_reload(Some(scene), audio) {
                return Some(("RELOADING...".into(), 0.9));
            }
            return Some(("NO RESERVE AMMO — [F] PICK UP WEAPON".into(), 1.0));
        }
        self.ammo[idx] -= 1;
        self.fire_cooldown = self.weapon.cooldown();
        self.spray_count = (self.spray_count + 1).min(15);
        self.spray_reset_timer = 0.34;
        self.cross_spread = (self.cross_spread + 0.45).min(1.0);
        self.vm_recoil_kick = 1.0;
        self.muzzle_flash_timer = 0.065;
        let cam_rot = Quat::from_euler(EulerRot::YXZ, self.player_yaw, self.player_pitch, 0.0);
        self.muzzle_flash_pos = self.player_eye + cam_rot * Vec3::new(0.14, -0.08, -0.85);
        self.shots_fired += 1;

        if let Some(a) = audio {
            a.fire(matches!(self.weapon, FpsWeaponKind::AwpSniper));
        }

        let inacc = self.dynamic_inaccuracy_px(moving);
        let aim_px = if inacc > 2.2 {
            let jx = (self.next_rand() - 0.5) * inacc * 0.65;
            let jy = (self.next_rand() - 0.5) * inacc * 0.65;
            Vec2::new(screen_center.x + jx, screen_center.y + jy)
        } else {
            screen_center
        };

        let cover_k = if self.cover_hug {
            0.72
        } else if self.wall_contact.any() {
            0.84
        } else {
            1.0
        };
        let ads_k = 1.0 - 0.25 * self.ads_blend;
        let (kick_pitch, kick_yaw) = match self.weapon {
            FpsWeaponKind::AkRifle => {
                let crouch_k = if self.crouching { 0.62 } else { 1.0 };
                let s = self.spray_count as f32;
                let pitch = (0.017 + (s * 0.0022).min(0.014)) * crouch_k * cover_k * ads_k;
                let yaw = if self.spray_count >= 4 {
                    let sign = if ((self.spray_count / 3) % 2) == 0 { 1.0 } else { -1.0 };
                    sign * 0.011 * crouch_k * cover_k * ads_k
                } else {
                    0.0
                };
                (pitch, yaw)
            }
            FpsWeaponKind::AwpSniper => (0.042 * cover_k, 0.0),
            FpsWeaponKind::DeaglePistol => (0.032 * cover_k * ads_k, (self.next_rand() - 0.5) * 0.010),
            FpsWeaponKind::TacticalKnife => (0.0, 0.0),
        };
        self.pending_recoil_pitch += kick_pitch;
        self.pending_recoil_yaw += kick_yaw;
        self.recoil_accum_pitch = (self.recoil_accum_pitch + kick_pitch).min(0.24);

        let mut toast = None;
        let mut hit_actor = false;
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
                hit_actor = toast.is_some()
                    || hit.node_id.starts_with("sentinel")
                    || hit.node_id.starts_with("target");
            } else if self.manifest.practice_range {
                self.range_streak = 0;
            }
        }
        if !hit_actor {
            let cam = scene.camera();
            let aim_dir = (cam.target - cam.eye).normalize_or_zero();
            if aim_dir.length_squared() > 0.5 {
                if let Ok(Some(phys_hit)) = scene.physics_raycast(cam.eye + aim_dir * 0.45, aim_dir, 90.0) {
                    if phys_hit.body.name != "player"
                        && !phys_hit.body.name.starts_with("sentinel")
                        && !phys_hit.body.name.starts_with("target")
                    {
                        let n = phys_hit.normal.normalize_or_zero();
                        if n.length_squared() > 0.5 {
                            let hit_pos = cam.eye + aim_dir * (0.45 + phys_hit.distance);
                            let spin = self.next_rand() * std::f32::consts::TAU;
                            let size = 0.16 + self.next_rand() * 0.08;
                            self.push_surface_decal(SurfaceDecal {
                                kind: SurfaceDecalKind::BulletHole,
                                position: hit_pos,
                                normal: n,
                                size,
                                rotation: spin,
                                alpha: 0.92,
                            });
                        }
                    }
                }
            }
        }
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
        if self.turn_180_remaining > 1e-4 {
            let step = (std::f32::consts::PI * (dt / 0.18).min(1.0)).min(self.turn_180_remaining);
            self.turn_180_remaining -= step;
            yaw_delta += step;
        }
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
        Vec2::new(yaw_delta / sens, -pitch_delta / sens)
    }

    fn try_hit_range_target(
        &mut self,
        node_id: &str,
        hit_point: Vec3,
        base_dmg: f32,
        weapon_tag: &str,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        let idx = self
            .range_targets
            .iter()
            .position(|t| t.hitbox_node == node_id || t.visual_node == node_id)?;
        if weapon_tag != "HE" {
            self.shots_hit += 1;
        }
        let target = &mut self.range_targets[idx];
        let is_bullseye = hit_point.y - target.current_pos.y > 1.28;
        let dmg = if is_bullseye { base_dmg * 2.5 } else { base_dmg };
        self.damage_dealt += dmg;
        target.hits += 1;
        if is_bullseye {
            target.headshots += 1;
            self.headshots += 1;
        }
        target.hit_recoil = 1.0;
        target.knocked_timer = 0.65;
        let is_dynamic = target.motion.is_dynamic();
        if is_dynamic {
            self.range_moving_hits += 1;
        } else {
            self.range_static_hits += 1;
        }
        self.range_streak += 1;
        self.range_best_streak = self.range_best_streak.max(self.range_streak);
        self.score += if is_bullseye { 150 } else { 75 };
        self.hitmarker_timer = 0.24;
        self.hitmarker_kind = if is_bullseye {
            HitmarkerKind::Crit
        } else {
            HitmarkerKind::Hit
        };
        if let Some(a) = audio {
            a.play_hit(is_bullseye);
        }
        let kind_lbl = if is_dynamic { "MOVING" } else { "STATIC" };
        let zone_lbl = if is_bullseye { "BULLSEYE" } else { "HIT" };
        Some((
            format!("{kind_lbl} {zone_lbl}! STREAK {} ({:.0} DMG)", self.range_streak, dmg),
            0.9,
        ))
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
        if let Some(range_msg) =
            self.try_hit_range_target(node_id, hit_point, base_dmg, weapon_tag, audio)
        {
            return Some(range_msg);
        }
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
            let drop_origin = self.bots[i].last_pos;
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
            if let Some(pool_node) = self.claim_drop_pool_node(FpsWeaponKind::AkRifle) {
                let drop_yaw = self.next_rand() * std::f32::consts::TAU;
                self.dropped_weapons.push(DroppedWeapon {
                    kind: FpsWeaponKind::AkRifle,
                    ammo: 24,
                    pos: Vec3::new(drop_origin.x, (drop_origin.y - 0.80).max(0.18), drop_origin.z),
                    vel: Vec3::new(0.0, 1.4, 0.0),
                    yaw: drop_yaw,
                    grounded: false,
                    pool_node: Some(pool_node),
                });
            }
            let _ = scene.send(runtime, &kill_msg);
            if let Some(msg) = self.advance_wave_if_cleared(scene, runtime, audio) {
                return Some(msg);
            }
            let streak_msg = match self.kill_streak {
                2 => "DOUBLE KILL!",
                3 => "TRIPLE KILL!",
                4.. => "DOMINATING!",
                _ if was_boss => "T-COMMANDER ELIMINATED!",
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
        if self.manifest.practice_range || self.bots.iter().any(|b| b.alive) {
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
            Some(("COUNTER-TERRORISTS WIN — SITE SECURED!".into(), 4.0))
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
        self.blast_light_timer = 0.32;
        self.blast_light_pos = pos + Vec3::Y * 0.7;
        let (scorch_pos, scorch_normal) = match scene.physics_raycast(pos + Vec3::Y * 0.45, -Vec3::Y, 1.5) {
            Ok(Some(hit)) if hit.body.name != "player" => (
                pos + Vec3::Y * (0.45 - hit.distance),
                hit.normal.normalize_or(Vec3::Y),
            ),
            _ => (Vec3::new(pos.x, 0.01, pos.z), Vec3::Y),
        };
        let scorch_spin = self.next_rand() * std::f32::consts::TAU;
        self.push_surface_decal(SurfaceDecal {
            kind: SurfaceDecalKind::BlastScorch,
            position: scorch_pos,
            normal: scorch_normal,
            size: 2.6,
            rotation: scorch_spin,
            alpha: 0.88,
        });
        if let Some(a) = audio {
            a.play_grenade();
            a.play_hit(true);
        }
        let mut toast = None;
        let radius = 6.2_f32;
        if self.manifest.practice_range {
            let targets: Vec<(String, Vec3)> = self
                .range_targets
                .iter()
                .map(|t| (t.hitbox_node.clone(), t.current_pos))
                .collect();
            for (hnode, tpos) in targets {
                if (tpos - pos).length() <= radius {
                    if let Some(msg) = self.try_hit_range_target(&hnode, tpos + Vec3::Y * 1.1, 110.0, "HE", audio) {
                        toast = Some(msg);
                    }
                }
            }
            return toast.or_else(|| Some(("HE DETONATED!".into(), 0.8)));
        }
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

    fn update_wall_contact(&mut self, scene: &LightingEnvSession) {
        let fwd = Vec3::new(-self.player_yaw.sin(), 0.0, -self.player_yaw.cos()).normalize_or_zero();
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let origin = self.player_pos + Vec3::Y * 0.25;
        let probe = |dir: Vec3| -> bool {
            let start = origin + dir * 0.36;
            matches!(
                scene.physics_raycast(start, dir, 0.72),
                Ok(Some(hit)) if hit.body.name != "player" && !hit.body.name.starts_with("sentinel")
            )
        };
        self.wall_contact = WallContact {
            left: probe(-right),
            right: probe(right),
            front: probe(fwd),
            back: probe(-fwd),
        };
        if !self.wall_contact.any() {
            self.cover_hug = false;
        }
    }

    fn sync_visual_actors(
        &mut self,
        scene: &mut LightingEnvSession,
        player_moving: bool,
    ) {
        let hide_pose = (Vec3::new(0.0, -30.0, 0.0), Quat::IDENTITY, Vec3::ZERO);
        let effective_tp = self.third_person && self.scope_level == 0;

        // 1) Third-person CT Police avatar & held weapon
        if let Some(body_node) = &self.manifest.player_body_node {
            if effective_tp {
                let feet_pos = Vec3::new(self.player_pos.x, self.player_pos.y - 0.80, self.player_pos.z);
                let bob_y = if player_moving && self.grounded {
                    (self.walk_bob_phase * 2.0).sin().abs() * 0.035
                } else {
                    0.0
                };
                let body_rot = Quat::from_euler(
                    EulerRot::YXZ,
                    self.player_yaw,
                    0.0,
                    -self.lean_blend * 0.22,
                );
                let body_scale = Vec3::new(1.0, 1.0 - 0.26 * self.crouch_blend, 1.0);
                scene.set_node_pose(body_node, feet_pos + Vec3::Y * bob_y, body_rot, body_scale);
            } else {
                scene.set_node_pose(body_node, hide_pose.0, hide_pose.1, hide_pose.2);
            }
        }
        for (slot, maybe_node) in self.manifest.tp_weapon_nodes.iter().enumerate() {
            if let Some(node) = maybe_node {
                if effective_tp && self.weapon.slot() == slot {
                    let feet_pos = Vec3::new(self.player_pos.x, self.player_pos.y - 0.80, self.player_pos.z);
                    let yaw_q = Quat::from_rotation_y(self.player_yaw);
                    let hand_local = Vec3::new(
                        0.32 + self.lean_blend * 0.08,
                        1.08 - 0.30 * self.crouch_blend,
                        -0.44,
                    );
                    let wpos = feet_pos + yaw_q * hand_local;
                    let wrot = Quat::from_euler(
                        EulerRot::YXZ,
                        self.player_yaw,
                        self.player_pitch * 0.65,
                        -self.lean_blend * 0.16,
                    );
                    scene.set_node_pose(node, wpos, wrot, Vec3::ONE);
                } else {
                    scene.set_node_pose(node, hide_pose.0, hide_pose.1, hide_pose.2);
                }
            }
        }

        // 2) First-person PBR GLB Viewmodel (camera view-space)
        scene.clear_view_space_poses();
        let active_vm_idx = if self.grenade_throw_timer > 0.0 && self.manifest.vm_nodes[4].is_some() {
            4
        } else {
            self.weapon.slot()
        };
        let show_vm = !effective_tp && self.scope_level == 0;
        let bob_x = if player_moving && self.grounded {
            self.walk_bob_phase.cos() * 0.011 * (1.0 - 0.7 * self.ads_blend)
        } else {
            0.0
        };
        let bob_y = if player_moving && self.grounded {
            (self.walk_bob_phase * 2.0).sin().abs() * 0.010 * (1.0 - 0.7 * self.ads_blend)
        } else {
            0.0
        };
        let reload_p = self.reload_progress().unwrap_or(0.0);
        let (rel_y, rel_z, rel_pitch, rel_roll) = if self.reload_timer > 0.0 {
            if reload_p < 0.40 {
                let k = reload_p / 0.40;
                (-0.11 * k, 0.04 * k, -0.35 * k, 0.48 * k)
            } else if reload_p < 0.75 {
                let k = ((reload_p - 0.40) / 0.35 * std::f32::consts::PI).sin();
                (-0.11 + 0.03 * k, 0.03, -0.28, 0.42 - 0.15 * k)
            } else {
                let k = 1.0 - (reload_p - 0.75) / 0.25;
                (-0.11 * k, 0.02 * k, -0.25 * k, 0.25 * k)
            }
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        let equip_drop = if self.equip_timer > 0.0 {
            (self.equip_timer / 0.24) * 0.14
        } else {
            0.0
        };
        let (knife_dx, knife_dz, knife_yaw, knife_pitch) = if self.knife_swing_timer > 0.0 {
            let k = (self.knife_swing_timer / if self.knife_heavy { 0.36 } else { 0.24 } * std::f32::consts::PI).sin();
            (-0.14 * k, -0.18 * k, 0.85 * k, -0.45 * k)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        let gren_dz = if self.grenade_throw_timer > 0.0 {
            -(0.34 - self.grenade_throw_timer) * 0.65
        } else {
            0.0
        };

        for (idx, maybe_vm) in self.manifest.vm_nodes.iter().enumerate() {
            let Some(vm_node) = maybe_vm else { continue };
            if show_vm && idx == active_vm_idx {
                let base = match idx {
                    0 => Vec3::new(0.22, -0.19, -0.48), // AK-47
                    1 => Vec3::new(0.23, -0.19, -0.52), // AWP
                    2 => Vec3::new(0.20, -0.17, -0.43), // Deagle
                    3 => Vec3::new(0.22, -0.18, -0.42), // Knife
                    _ => Vec3::new(0.18, -0.18, -0.42), // HE Grenade
                };
                let ads_shift = if idx == 0 {
                    Vec3::new(-0.22 * self.ads_blend, 0.024 * self.ads_blend, 0.05 * self.ads_blend)
                } else if idx == 2 {
                    Vec3::new(-0.20 * self.ads_blend, 0.020 * self.ads_blend, 0.04 * self.ads_blend)
                } else {
                    Vec3::ZERO
                };
                let pos = base
                    + ads_shift
                    + Vec3::new(
                        bob_x + knife_dx,
                        bob_y + rel_y - equip_drop - self.vm_recoil_kick * 0.014,
                        rel_z + knife_dz + gren_dz + self.vm_recoil_kick * 0.052,
                    );
                let rot = Quat::from_euler(
                    EulerRot::YXZ,
                    knife_yaw,
                    rel_pitch + knife_pitch + self.vm_recoil_kick * 0.08,
                    rel_roll - self.lean_blend * 0.08,
                );
                scene.set_view_space_pose(vm_node, pos, rot, Vec3::ONE);
            } else {
                scene.set_node_pose(vm_node, hide_pose.0, hide_pose.1, hide_pose.2);
            }
        }

        // 3) Active HE grenades in 3D world
        for (i, node) in self.manifest.grenade_nodes.iter().enumerate() {
            if let Some(g) = self.active_grenades.get(i) {
                let rot = Quat::from_euler(EulerRot::XYZ, g.spin, g.spin * 0.7, 0.0);
                scene.set_node_pose(node, g.pos, rot, Vec3::ONE);
            } else {
                scene.set_node_pose(node, hide_pose.0, hide_pose.1, hide_pose.2);
            }
        }

        // 4) Dropped weapon pickups in 3D world
        for entry in &self.manifest.drop_pool_nodes {
            if let Some(dw) = self
                .dropped_weapons
                .iter()
                .find(|d| d.pool_node.as_deref() == Some(entry.node.as_str()))
            {
                let rot = Quat::from_euler(EulerRot::YXZ, dw.yaw, 0.0, std::f32::consts::FRAC_PI_2 * 0.85);
                scene.set_node_pose(&entry.node, dw.pos, rot, Vec3::ONE);
            } else {
                scene.set_node_pose(&entry.node, hide_pose.0, hide_pose.1, hide_pose.2);
            }
        }

        // 5) Shooting range targets (visual + pickable hitbox synced!)
        for target in &self.range_targets {
            let tilt_x = if target.knocked_timer > 0.0 {
                -1.38
            } else {
                -target.hit_recoil * 0.35
            };
            let rot = Quat::from_rotation_x(tilt_x);
            scene.set_node_pose(&target.visual_node, target.current_pos, rot, Vec3::ONE);
            let hb_pos = if target.knocked_timer > 0.0 {
                Vec3::new(target.current_pos.x, -25.0, target.current_pos.z)
            } else {
                target.current_pos + Vec3::Y * 0.95
            };
            scene.set_node_pose(&target.hitbox_node, hb_pos, Quat::IDENTITY, Vec3::ONE);
        }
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
            self.ads_active = false;
            self.ads_blend = 0.0;
            return None;
        }
        let mut toast = None;
        self.time_elapsed += dt;
        self.fire_cooldown = (self.fire_cooldown - dt).max(0.0);
        self.equip_timer = (self.equip_timer - dt).max(0.0);
        self.knife_swing_timer = (self.knife_swing_timer - dt).max(0.0);
        self.grenade_throw_timer = (self.grenade_throw_timer - dt).max(0.0);
        self.vm_recoil_kick = (self.vm_recoil_kick - 7.5 * dt).max(0.0);
        if player_moving && self.grounded {
            self.walk_bob_phase += dt * (if self.walking { 7.5 } else { 11.5 });
        }
        self.cross_spread = (self.cross_spread - 2.6 * dt).max(0.0);
        self.hitmarker_timer = (self.hitmarker_timer - dt).max(0.0);
        self.damage_flash_timer = (self.damage_flash_timer - dt).max(0.0);
        self.damage_dir_timer = (self.damage_dir_timer - dt).max(0.0);
        self.explosion_flash_timer = (self.explosion_flash_timer - dt).max(0.0);
        self.muzzle_flash_timer = (self.muzzle_flash_timer - dt).max(0.0);
        self.blast_light_timer = (self.blast_light_timer - dt).max(0.0);
        if let Some(grounded) = scene.character_grounded() {
            self.grounded = grounded;
        }
        if !self.grounded {
            self.airborne_timer = self.airborne_timer.max(0.08);
        } else {
            self.airborne_timer = (self.airborne_timer - dt).max(0.0);
        }
        self.crouch_jump_active = self.crouching && !self.grounded;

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

        // Smooth stance, ADS, and corner peek transitions
        let crouch_target = if self.crouching { 1.0 } else { 0.0 };
        self.crouch_blend += (crouch_target - self.crouch_blend) * (10.0 * dt).min(1.0);
        scene.set_camera_eye_y_offset(-0.38 * self.crouch_blend);

        let ads_target = if self.ads_active && self.weapon.supports_ads() && self.reload_timer <= 0.0 {
            1.0
        } else {
            0.0
        };
        self.ads_blend += (ads_target - self.ads_blend) * (14.0 * dt).min(1.0);
        self.lean_blend += (self.lean_input - self.lean_blend) * (12.0 * dt).min(1.0);

        if self.crouching {
            self.crouch_frames += 1;
        }
        if self.scope_level > 0 {
            self.scoped_frames += 1;
        }
        if self.ads_blend > 0.25 {
            self.ads_frames += 1;
        }
        if self.lean_blend.abs() > 0.25 {
            self.peek_frames += 1;
        }
        if self.third_person {
            self.third_person_frames += 1;
        }
        if self.cover_hug {
            self.wall_hug_frames += 1;
        }

        if self.reload_timer > 0.0 {
            self.reload_timer = (self.reload_timer - dt).max(0.0);
            if self.reload_timer == 0.0 {
                let idx = self.weapon_index();
                let mag = self.weapon.mag_size();
                if self.manifest.practice_range {
                    self.ammo[idx] = mag;
                } else {
                    let need = mag.saturating_sub(self.ammo[idx]);
                    let take = need.min(self.reserve_ammo[idx]);
                    self.ammo[idx] += take;
                    self.reserve_ammo[idx] -= take;
                }
                self.reloads_completed += 1;
                toast = Some(("RELOADED".into(), 0.8));
            }
        }
        if self.manifest.practice_range && self.grenades == 0 && self.active_grenades.is_empty() {
            self.grenades = 3;
        }

        if self.no_damage_timer >= 3.0 && self.shield < self.max_shield {
            self.shield = (self.shield + 14.0 * dt).min(self.max_shield);
        }

        let cam = scene.camera().clone();
        let fwd = (cam.target - cam.eye).normalize_or_zero();
        let proxy_pos = scene
            .node_world_position("player_proxy")
            .unwrap_or(cam.eye - Vec3::Y * (0.56 - 0.38 * self.crouch_blend));
        self.player_pos = proxy_pos;
        let eye = proxy_pos + Vec3::Y * (0.56 - 0.38 * self.crouch_blend);
        self.player_eye = eye;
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
        self.player_2d = self.norm_2d(proxy_pos);

        self.update_wall_contact(scene);
        self.apply_camera_tactical_overrides(scene);

        // Advance active HE grenades with surface-normal raycast bounces
        let [min_x, max_x, min_z, max_z] = self.manifest.arena_bounds;
        let mut detonated = Vec::new();
        for g in &mut self.active_grenades {
            g.fuse -= dt;
            g.spin += dt * 9.5;
            g.vel.y -= 14.5 * dt;
            let step = g.vel * dt;
            let step_len = step.length();
            if step_len > 1e-4 {
                let dir = step / step_len;
                if let Ok(Some(hit)) = scene.physics_raycast(g.pos, dir, step_len + 0.14) {
                    if hit.body.name != "player" {
                        let n = hit.normal.normalize_or_zero();
                        let move_dist = (hit.distance - 0.12).max(0.0);
                        g.pos += dir * move_dist;
                        if n.length_squared() > 0.5 && g.vel.dot(n) < 0.0 {
                            let restitution = if n.y > 0.6 { 0.44 } else { 0.62 };
                            g.vel = g.vel - (1.0 + restitution) * g.vel.dot(n) * n;
                            if n.y > 0.6 {
                                g.vel.x *= 0.78;
                                g.vel.z *= 0.78;
                            }
                        }
                    } else {
                        g.pos += step;
                    }
                } else {
                    g.pos += step;
                }
            }
            if g.pos.y < 0.22 {
                g.pos.y = 0.22;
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

        // Advance dropped world weapons & auto-pickup for unowned slots
        for dw in &mut self.dropped_weapons {
            if !dw.grounded {
                dw.vel.y -= 15.0 * dt;
                dw.pos += dw.vel * dt;
                if dw.pos.y <= 0.14 {
                    dw.pos.y = 0.14;
                    if dw.vel.y.abs() < 1.2 {
                        dw.vel = Vec3::ZERO;
                        dw.grounded = true;
                    } else {
                        dw.vel.y = -dw.vel.y * 0.35;
                        dw.vel.x *= 0.6;
                        dw.vel.z *= 0.6;
                    }
                }
                dw.pos.x = dw.pos.x.clamp(min_x + 0.4, max_x - 0.4);
                dw.pos.z = dw.pos.z.clamp(min_z + 0.4, max_z - 0.4);
            }
        }
        if let Some(auto_idx) = self.dropped_weapons.iter().position(|dw| {
            !self.owned[dw.kind.slot()]
                && Vec2::new(dw.pos.x - proxy_pos.x, dw.pos.z - proxy_pos.z).length() <= 1.35
                && (dw.pos.y - (proxy_pos.y - 0.55)).abs() <= 1.6
        }) {
            let picked = self.dropped_weapons.swap_remove(auto_idx);
            let slot = picked.kind.slot();
            self.owned[slot] = true;
            self.ammo[slot] = picked.ammo.min(picked.kind.mag_size());
            if self.reserve_ammo[slot] < picked.kind.mag_size() {
                self.reserve_ammo[slot] = picked.kind.default_reserve();
            }
            self.weapons_picked_up += 1;
            if let Some(a) = audio {
                a.play_pickup();
            }
            toast = Some((format!("AUTO-EQUIPPED {}", picked.kind.short_tag()), 1.0));
        }

        // Advance Shooting Range targets (static + dynamic moving/peeking/vertical)
        for t in &mut self.range_targets {
            t.hit_recoil = (t.hit_recoil - 5.5 * dt).max(0.0);
            if t.knocked_timer > 0.0 {
                t.knocked_timer = (t.knocked_timer - dt).max(0.0);
            }
            let wave_t = self.time_elapsed * t.speed + t.phase;
            t.current_pos = match t.motion {
                RangeMotion::Static => t.base_pos,
                RangeMotion::Horizontal => {
                    t.base_pos + Vec3::X * (wave_t.sin() * t.amplitude)
                }
                RangeMotion::Peek => {
                    let s = wave_t.sin().clamp(-0.15, 1.0).max(0.0);
                    t.base_pos + Vec3::X * (s * t.amplitude)
                }
                RangeMotion::Vertical => {
                    let pop = ((wave_t.sin() + 0.35) * 0.8).clamp(0.0, 1.0);
                    t.base_pos + Vec3::Y * ((pop - 0.5) * t.amplitude)
                }
            };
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

        // Sync live bot positions, minimap markers & LOS return fire (disabled in practice_range)
        if !self.manifest.practice_range {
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
                            let cover_mult = if self.cover_hug { 0.72 } else { 1.0 };
                            let hit_chance = if player_moving {
                                base_acc * 0.50 * crouch_mult * cover_mult
                            } else {
                                base_acc * crouch_mult * cover_mult
                            };
                            if self.next_rand() < hit_chance {
                                let dmg = if is_boss { 12.0 } else { 7.0 };
                                let attacker_pos = self.bots[idx].last_pos;
                                self.apply_player_damage_from(dmg, Some(attacker_pos), audio);
                                if self.defeated {
                                    toast = Some(("TERRORISTS WIN — CT ELIMINATED".into(), 4.0));
                                }
                            }
                        }
                    }
                }
            }
        }

        self.bots_2d = if self.manifest.practice_range {
            self.range_targets
                .iter()
                .map(|t| (self.norm_2d(t.current_pos), t.knocked_timer <= 0.0, t.motion.is_dynamic()))
                .collect()
        } else {
            self.bots
                .iter()
                .filter(|b| b.alive)
                .map(|b| (self.norm_2d(b.last_pos), true, b.is_boss))
                .collect()
        };

        self.sync_visual_actors(scene, player_moving);
        self.apply_aaa_rendering_overrides(scene);
        toast
    }

    pub fn apply_aaa_rendering_overrides(&self, scene: &mut LightingEnvSession) {
        let shadow_center = Vec3::new(
            (self.player_pos.x * 2.0).round() * 0.5,
            1.0,
            (self.player_pos.z * 2.0).round() * 0.5,
        );
        if let Ok(shadow) = DirectionalShadowDef::admit(shadow_center, 22.0, 0.0009, 0.90) {
            scene.set_directional_shadow(Some(shadow));
        }
        scene.set_pmrem_ibl(true);
        scene.set_world_weathering(0.30);
        let view_fov = 54.0 - self.ads_blend * 8.0;
        scene.set_camera_view_fov_override(Some(view_fov));
        scene.set_primitive_triplanar_scale(0.36);

        let blast_boost = (self.explosion_flash_timer / 0.35).clamp(0.0, 1.0);
        let exposure = 1.06 + 0.22 * blast_boost;
        if let Ok(base_pf) = PostFxDef::admit("aces", exposure, true, 1.85, 0.14, 0.40) {
            let mut cinematic = PostFxCinematicDef::fps_tactical();
            cinematic.ads_blur = (self.ads_blend * 0.45)
                .max(if self.scope_level > 0 { 0.35 } else { 0.0 });
            cinematic.damage_flash = (self.damage_flash_timer / 0.35).clamp(0.0, 1.0) * 0.75;
            cinematic.time_seconds = self.time_elapsed;
            if let Ok(pf) = base_pf
                .with_ssao_dof(true, 0.55, 1.55, false, 10.0, 6.0, 2.5)
                .and_then(|p| p.with_cinematic(cinematic))
            {
                scene.set_postfx_override(Some(pf));
            }
        }

        let mut lights = Vec::with_capacity(2);
        if self.muzzle_flash_timer > 0.0 {
            let energy = 9.5 * (self.muzzle_flash_timer / 0.065).clamp(0.0, 1.0);
            if let Ok(pl) = PointLightDef::admit(
                self.muzzle_flash_pos.to_array(),
                [1.0, 0.68, 0.28],
                energy,
                11.0,
                2.0,
            ) {
                lights.push(pl);
            }
        }
        if self.blast_light_timer > 0.0 {
            let k = (self.blast_light_timer / 0.32).clamp(0.0, 1.0);
            let energy = 26.0 * k * k;
            if let Ok(pl) = PointLightDef::admit(
                self.blast_light_pos.to_array(),
                [1.0, 0.52, 0.16],
                energy,
                18.0,
                1.8,
            ) {
                lights.push(pl);
            }
        }
        scene.set_dynamic_point_lights(lights);
        scene.set_surface_decals(self.surface_decals.clone());
    }

    pub fn push_surface_decal(&mut self, decal: SurfaceDecal) {
        const MAX_FPS_SURFACE_DECALS: usize = 48;
        if self.surface_decals.len() >= MAX_FPS_SURFACE_DECALS {
            let overflow = self.surface_decals.len() + 1 - MAX_FPS_SURFACE_DECALS;
            self.surface_decals.drain(..overflow);
        }
        self.surface_decals.push(decal);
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
        if self.manifest.practice_range {
            return;
        }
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
        let mut stance_tags: Vec<&str> = Vec::new();
        if self.crouch_jump_active {
            stance_tags.push("CROUCH-JUMP");
        } else if self.crouching {
            stance_tags.push("CROUCH");
        } else if !self.grounded {
            stance_tags.push("AIR");
        } else if self.walking {
            stance_tags.push("WALK");
        } else {
            stance_tags.push("STAND");
        }
        if self.scope_level > 0 {
            stance_tags.push("SCOPED");
        } else if self.ads_blend > 0.35 {
            stance_tags.push("ADS");
        }
        if self.cover_hug {
            stance_tags.push("WALL-HUG");
        } else if self.wall_contact.any() {
            stance_tags.push("WALL-NEAR");
        }
        if self.lean_blend < -0.25 {
            stance_tags.push("PEEK-L");
        } else if self.lean_blend > 0.25 {
            stance_tags.push("PEEK-R");
        }
        stance_tags.push(if self.third_person { "3P" } else { "1P" });
        let stance = stance_tags.join(" · ");

        let top_left = if self.manifest.practice_range {
            container(
                column![
                    text(header).size(13).color(cyan),
                    row![
                        text("SHOOTING RANGE — LIVE DRILL").size(18).color(gold),
                        text(format!("STATIC {}", self.range_static_hits))
                            .size(14)
                            .color(emerald),
                        text(format!("MOVING {}", self.range_moving_hits))
                            .size(14)
                            .color(cyan),
                        text(format!("STREAK {}", self.range_streak))
                            .size(14)
                            .color(gold),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(format!(
                        "CT OPERATOR · {} · BEST STREAK {} · [N] DUST2 COMBAT",
                        stance, self.range_best_streak
                    ))
                    .size(11)
                    .color(slate),
                ]
                .spacing(3),
            )
            .padding([10, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)))
        } else {
            let enemy_lbl = if self.manifest.terrorist_theme {
                format!("TERRORISTS {alive_bots}")
            } else {
                format!("HOSTILES {alive_bots}")
            };
            container(
                column![
                    text(header).size(13).color(cyan),
                    row![
                        text(format!("ROUND {}/{}", self.wave, self.total_waves))
                            .size(20)
                            .color(gold),
                        text(enemy_lbl)
                            .size(16)
                            .color(if alive_bots > 0 { coral } else { emerald }),
                        text(format!("${}", self.cash)).size(16).color(emerald),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(format!(
                        "CT SWAT · {} · K {} · HS {} · SENS {:.2}x",
                        stance, self.kills, self.headshots, self.mouse_sens
                    ))
                    .size(11)
                    .color(slate),
                ]
                .spacing(3),
            )
            .padding([10, 14])
            .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)))
        };

        let radar = self.view_radar(cyan, emerald, gold, coral);
        let mins = (self.time_elapsed / 60.0).floor() as u32;
        let secs = self.time_elapsed % 60.0;

        let mut feed_rows: Vec<SurfaceElement<'a, String>> = Vec::new();
        for kf in &self.kill_feed {
            let is_hs = kf.headshot;
            let hs_tag = if is_hs { " [HS]" } else { "" };
            feed_rows.push(
                container(
                    text(format!("CT [{}]{hs_tag} {} +${}", kf.weapon_tag, kf.victim, kf.reward))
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
                        "ACC {:.0}% · DMG {:.0} · STAGE {}/{}",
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
                ("COUNTER-TERRORISTS WIN — SITE SECURED!", gold)
            } else {
                ("TERRORISTS WIN — CT ELIMINATED", coral)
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
                            "Press [N] Next Map   |   [R] Play Again   |   [ESC] Quit"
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
                        text(format!("TACTICAL SCOREBOARD — {} ({})", self.stage_name.to_uppercase(), stance)).size(17).color(gold),
                        row![
                            text("OPERATOR").size(12).color(cyan).width(150),
                            text("KILLS").size(12).color(cyan).width(65),
                            text("HS%").size(12).color(cyan).width(65),
                            text("ACC%").size(12).color(cyan).width(65),
                            text("DMG").size(12).color(cyan).width(70),
                            text("CASH").size(12).color(cyan).width(70),
                        ],
                        row![
                            text("CT POLICE").size(14).color(Color::WHITE).width(150),
                            text(format!("{}", self.kills)).size(14).color(emerald).width(65),
                            text(format!("{hs_pct:.0}%")).size(14).color(gold).width(65),
                            text(format!("{:.0}%", self.accuracy_pct())).size(14).color(Color::WHITE).width(65),
                            text(format!("{:.0}", self.damage_dealt)).size(14).color(Color::WHITE).width(70),
                            text(format!("${}", self.cash)).size(14).color(emerald).width(70),
                        ],
                        Space::new().height(6),
                        text(if self.manifest.practice_range {
                            format!("RANGE TARGETS: STATIC {} / MOVING {}", self.range_static_hits, self.range_moving_hits)
                        } else {
                            format!("ROUND {}/{} TERRORISTS", self.wave, self.total_waves)
                        }).size(12).color(coral),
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
            } else if self.ads_blend > 0.4 {
                gold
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
            let reload_bar: SurfaceElement<'a, String> = if let Some(p) = self.reload_progress() {
                let fill = (p * 92.0).clamp(2.0, 92.0);
                container(row![
                    container(Space::new().width(fill).height(4.0)).style(move |_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(gold)),
                            border: Border { radius: 2.0.into(), ..Default::default() },
                            ..Default::default()
                        }
                    }),
                    Space::new().width(Length::Fill),
                ])
                .width(92.0)
                .height(4.0)
                .style(|_| iced::widget::container::Style {
                    background: Some(Background::Color(Color::from_rgba8(18, 28, 42, 0.85))),
                    border: Border { radius: 2.0.into(), ..Default::default() },
                    ..Default::default()
                })
                .into()
            } else {
                Space::new().height(0).into()
            };
            let pickup_prompt: SurfaceElement<'a, String> = if let Some(idx) = self.nearest_pickup_index(2.85) {
                let kind = self.dropped_weapons[idx].kind;
                container(
                    text(format!("[F] PICK UP {} ({})", kind.short_tag(), self.dropped_weapons[idx].ammo))
                        .size(12)
                        .color(gold),
                )
                .padding([4, 10])
                .style(move |_| hud_panel_style(gold))
                .into()
            } else if self.wall_contact.any() && !self.cover_hug {
                container(text("[F] BRACE WALL COVER  |  [Q/E] PEEK").size(11).color(cyan))
                    .padding([3, 8])
                    .style(move |_| hud_panel_style(cyan))
                    .into()
            } else {
                Space::new().height(0).into()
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
                reload_bar,
                pickup_prompt,
            ]
            .spacing(3)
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
                    text("CLICK VIEW TO LOCK MOUSE  |  [V] 1P/3P  |  [Q/E] PEEK  |  [F] WALL/PICKUP  |  [G] DROP  |  [X] 180°")
                        .size(11)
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
                text("[WASD] Move · [CTRL] Crouch · [SPACE] Jump · [Q/E] Peek · [F] Wall/Pick · [G] Drop · [V] 1P/3P · [X] 180° · [RMB] ADS/Scope")
                    .size(10)
                    .color(slate),
            ]
            .spacing(5),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.45)));

        // Bottom-right: CS Weapon Slots & Ammo
        let cur_ammo = self.current_ammo();
        let cur_res = self.current_reserve();
        let mag_sz = self.weapon.mag_size();
        let ammo_str = if self.weapon.is_melee() {
            "INF".to_owned()
        } else if self.manifest.practice_range {
            format!("{cur_ammo:02} / INF")
        } else {
            format!("{cur_ammo:02} / {cur_res:02}")
        };
        let ammo_color = if !self.weapon.is_melee() && cur_ammo == 0 {
            coral
        } else if !self.weapon.is_melee() && cur_ammo * 3 <= mag_sz {
            gold
        } else {
            Color::WHITE
        };
        let slot_color = |slot_w: FpsWeaponKind| {
            if self.weapon == slot_w {
                gold
            } else if !self.owned[slot_w.slot()] {
                Color::from_rgba8(95, 108, 125, 0.6)
            } else {
                slate
            }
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
                    text("[1] AK").size(11).color(slot_color(FpsWeaponKind::AkRifle)),
                    text("[2] AWP").size(11).color(slot_color(FpsWeaponKind::AwpSniper)),
                    text("[3] DEAGLE").size(11).color(slot_color(FpsWeaponKind::DeaglePistol)),
                    text("[4] KNIFE").size(11).color(slot_color(FpsWeaponKind::TacticalKnife)),
                    text(format!("[5/H] HE x{}", self.grenades))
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

/// Pure mouse/keyboard tactical FPS autopilot for closed-loop combat & shooting range verification.
pub(super) fn fps_autopilot_step(
    fps: &mut FpsHudState,
    cam: &Camera3d,
    look_sensitivity: f32,
    dt: f32,
    scene: Option<&LightingEnvSession>,
) -> FpsAutopilotCommand {
    fps.auto_strafe_timer += dt;
    fps.auto_jump_timer += dt;
    fps.auto_crouch_timer += dt;
    fps.auto_peek_timer += dt;

    if fps.manifest.practice_range {
        return range_autopilot_step(fps, cam, look_sensitivity, dt);
    }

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
        return FpsAutopilotCommand::default();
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
    let use_awp = (is_boss || dist > 11.0 || (aim_pt.y - cam.eye.y).abs() > 1.25)
        && fps.owned[FpsWeaponKind::AwpSniper.slot()];
    let want_weapon = if use_awp {
        FpsWeaponKind::AwpSniper
    } else if fps.owned[FpsWeaponKind::AkRifle.slot()] {
        FpsWeaponKind::AkRifle
    } else {
        fps.best_fallback_weapon()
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

    let want_scope = switch_weapon.is_none()
        && fps.weapon == FpsWeaponKind::AwpSniper
        && fps.scope_level == 0
        && fps.fire_cooldown <= 0.0
        && fps.reload_timer <= 0.0
        && los_clear
        && aim_angle < 0.30;

    let ads_active = switch_weapon.is_none()
        && fps.weapon == FpsWeaponKind::AkRifle
        && los_clear
        && dist > 8.0
        && aim_angle < 0.25;

    let crouch = (fps.weapon == FpsWeaponKind::AwpSniper && los_clear && aim_angle < 0.22)
        || (fps.auto_crouch_timer % 5.0 > 3.6);

    let throw_grenade = fps.grenades > 0
        && fps.time_elapsed > 1.5
        && dist < 14.5
        && aim_angle < 0.16
        && fps.active_grenades.is_empty();

    let lean_input = if fps.auto_peek_timer % 4.5 > 3.2 {
        1.0
    } else if fps.auto_peek_timer % 4.5 > 2.2 && fps.auto_peek_timer % 4.5 <= 3.0 {
        -1.0
    } else {
        0.0
    };

    // Exercise 3P toggle briefly & 180 turn & manual reload in extended runs
    let toggle_third_person = fps.manifest.player_body_node.is_some()
        && ((fps.time_elapsed > 0.6 && fps.time_elapsed < 0.7 && !fps.third_person && fps.third_person_frames == 0)
            || (fps.third_person && fps.third_person_frames >= 18));
    let turn_180 = !fps.auto_turn_done && fps.time_elapsed > 0.9 && fps.turns_180 == 0;
    if turn_180 {
        fps.auto_turn_done = true;
    }
    let reload = fps.reloads_completed == 0
        && fps.reload_timer <= 0.0
        && fps.weapon == FpsWeaponKind::AkRifle
        && fps.current_ammo() <= 24;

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

    FpsAutopilotCommand {
        forward,
        strafe,
        jump,
        crouch,
        walk: false,
        lean_input,
        toggle_cover: false,
        toggle_third_person,
        turn_180,
        drop_weapon: false,
        pickup_weapon: false,
        reload,
        cam_input: CameraControlInput {
            look: Vec2::new(look_x, look_y),
            pointer_locked: true,
            ..Default::default()
        },
        fire,
        want_scope,
        ads_active,
        throw_grenade,
        switch_weapon,
    }
}

fn range_autopilot_step(
    fps: &mut FpsHudState,
    cam: &Camera3d,
    look_sensitivity: f32,
    dt: f32,
) -> FpsAutopilotCommand {
    // Pick un-knocked target; alternate static and dynamic so both are thoroughly hit
    let prefer_dynamic = fps.range_static_hits > fps.range_moving_hits;
    let mut best: Option<&RangeTargetState> = None;
    let mut best_score = f32::MAX;
    for t in &fps.range_targets {
        if t.knocked_timer > 0.0 {
            continue;
        }
        let d = (t.current_pos - cam.eye).length();
        let bias = if t.motion.is_dynamic() == prefer_dynamic { 0.0 } else { 25.0 };
        if d + bias < best_score {
            best_score = d + bias;
            best = Some(t);
        }
    }

    let aim_pt = best
        .map(|t| t.current_pos + Vec3::Y * 1.15)
        .unwrap_or(Vec3::new(0.0, 1.3, -10.0));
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
    let max_step = 5.0 * dt;
    let look_x = -(yaw_err.clamp(-max_step, max_step)) / sens;
    let look_y = -(pitch_err.clamp(-max_step, max_step)) / sens;
    let aim_angle = cur_fwd.dot(aim_dir).clamp(-1.0, 1.0).acos();

    let drop_weapon = !fps.auto_drop_done && fps.time_elapsed > 1.2 && fps.weapon.droppable();
    if drop_weapon {
        fps.auto_drop_done = true;
    }
    let pickup_weapon = fps.auto_drop_done && fps.weapons_picked_up == 0 && fps.nearest_pickup_index(2.85).is_some();
    let toggle_third_person = (fps.time_elapsed > 0.5 && fps.time_elapsed < 0.6 && !fps.third_person && fps.third_person_frames == 0)
        || (fps.third_person && fps.third_person_frames >= 25);
    let reload = fps.reloads_completed == 0 && fps.reload_timer <= 0.0 && fps.current_ammo() < fps.weapon.mag_size();
    let lean_input = if fps.auto_peek_timer % 3.0 > 1.5 { 1.0 } else { -1.0 };
    let crouch = fps.auto_crouch_timer % 3.2 > 2.0;
    let jump = if fps.auto_jump_timer >= 2.0 {
        fps.auto_jump_timer = 0.0;
        true
    } else {
        false
    };
    let fire = best.is_some() && aim_angle < 0.075 && fps.reload_timer <= 0.0 && !drop_weapon;

    FpsAutopilotCommand {
        forward: 0.0,
        strafe: if ((fps.auto_strafe_timer / 1.2) as u32) % 2 == 0 { 0.45 } else { -0.45 },
        jump,
        crouch,
        walk: false,
        lean_input,
        toggle_cover: false,
        toggle_third_person,
        turn_180: false,
        drop_weapon,
        pickup_weapon,
        reload,
        cam_input: CameraControlInput {
            look: Vec2::new(look_x, look_y),
            pointer_locked: true,
            ..Default::default()
        },
        fire,
        want_scope: false,
        ads_active: fps.weapon.supports_ads() && aim_angle < 0.25,
        throw_grenade: fps.time_elapsed > 2.0 && fps.grenades_thrown == 0,
        switch_weapon: None,
    }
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
            "boss_final_wave": true,
            "terrorist_theme": true
        }"#;
        let mf: FpsManifest = serde_json::from_str(json).unwrap();
        assert_eq!(mf.total_waves, 5);
        assert_eq!(mf.jump_pads.len(), 2);
        assert!(mf.boss_final_wave);
        assert!(mf.terrorist_theme);
        let state = FpsHudState::from_manifest(Some(&mf));
        assert_eq!(state.bots.len(), 3);
        assert_eq!(state.bots[0].display_name, "TERRORIST-1");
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

        fps.ads_blend = 1.0;
        let ads_crouch_ak = fps.dynamic_inaccuracy_px(false);
        assert!(ads_crouch_ak < crouch_ak);
        assert!(fps.desired_fov_override().unwrap() < 60.0);

        fps.ads_blend = 0.0;
        fps.weapon = FpsWeaponKind::AwpSniper;
        fps.scope_level = 2;
        assert_eq!(fps.scope_fov(), Some(16.0));
        assert!(fps.effective_mouse_sens_mult() < 0.3);
        assert_eq!(fps.dynamic_inaccuracy_px(false), 0.0);
    }

    #[test]
    fn fps_recoil_kick_and_recovery_and_turn_180_work() {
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

        let _ = fps.trigger_turn_180();
        assert_eq!(fps.turns_180, 1);
        let mut total_yaw_rad = 0.0;
        for _ in 0..20 {
            let look = fps.take_camera_recoil_look(0.016, 0.003);
            total_yaw_rad += look.x * 0.003;
        }
        assert!((total_yaw_rad - std::f32::consts::PI).abs() < 0.02);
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
        let cmd_off = fps_autopilot_step(&mut fps, &cam_off, 0.0029, 1.0 / 60.0, None);
        assert!(cmd_off.cam_input.look.x > 0.0, "expected +X yaw look, got {:?}", cmd_off.cam_input.look);
        assert!(cmd_off.cam_input.look.y < 0.0, "expected upward pitch look (<0), got {:?}", cmd_off.cam_input.look);
        assert!(!cmd_off.fire);
        assert_eq!(cmd_off.switch_weapon, Some(FpsWeaponKind::AwpSniper));

        fps.weapon = FpsWeaponKind::AwpSniper;
        let aim_pt = fps.bots[0].last_pos + Vec3::Y * 0.36;
        let cam_aligned = Camera3d {
            eye: Vec3::new(0.0, 1.46, 8.4),
            target: aim_pt,
            up: Vec3::Y,
            projection: cam_off.projection,
        };
        let cmd_scoping = fps_autopilot_step(&mut fps, &cam_aligned, 0.0029, 1.0 / 60.0, None);
        assert!(cmd_scoping.want_scope);
        assert!(!cmd_scoping.fire);
        assert!(cmd_scoping.crouch);

        fps.scope_level = 1;
        let cmd_fire = fps_autopilot_step(&mut fps, &cam_aligned, 0.0029, 1.0 / 60.0, None);
        assert!(!cmd_fire.want_scope);
        assert!(cmd_fire.fire);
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
        assert!((fps.shield - 74.0).abs() < 0.01);
        assert!((fps.hp - 86.0).abs() < 0.01);
        assert!(fps.damage_dir_timer > 0.5);
        assert!(fps.damage_dir_rel_yaw < 0.0);
        assert!(!fps.defeated);
    }

    #[test]
    fn fps_shooting_range_static_and_dynamic_targets() {
        let json = r#"{
            "practice_range": true,
            "range_targets": [
                {"visual_node": "t_stat", "hitbox_node": "h_stat", "position": [0.0, 0.0, -10.0], "motion": "static"},
                {"visual_node": "t_mov", "hitbox_node": "h_mov", "position": [4.0, 0.0, -14.0], "motion": "horizontal", "amplitude": 3.0, "speed": 2.0}
            ]
        }"#;
        let mf: FpsManifest = serde_json::from_str(json).unwrap();
        let mut fps = FpsHudState::from_manifest(Some(&mf));
        assert_eq!(fps.bots.len(), 0);
        assert_eq!(fps.range_targets.len(), 2);

        let mut no_audio = None;
        fps.apply_player_damage_from(999.0, None, &mut no_audio);
        assert_eq!(fps.hp, 100.0);
        assert!(!fps.defeated);

        let msg1 = fps.try_hit_range_target("h_stat", Vec3::new(0.0, 1.4, -10.0), 36.0, "AK-47", &mut no_audio);
        assert!(msg1.is_some());
        assert_eq!(fps.range_static_hits, 1);
        assert_eq!(fps.headshots, 1);
        assert_eq!(fps.range_streak, 1);
        assert!(fps.range_targets[0].knocked_timer > 0.5);

        let msg2 = fps.try_hit_range_target("h_mov", Vec3::new(4.0, 0.8, -14.0), 36.0, "AK-47", &mut no_audio);
        assert!(msg2.is_some());
        assert_eq!(fps.range_moving_hits, 1);
        assert_eq!(fps.range_streak, 2);
        assert_eq!(fps.range_best_streak, 2);
    }

    #[test]
    fn fps_reload_progress_and_reserve_transfer() {
        let mut fps = FpsHudState::from_manifest(None);
        fps.ammo[0] = 12;
        fps.reserve_ammo[0] = 30;
        let mut no_audio = None;
        assert!(fps.start_reload(None, &mut no_audio));
        assert!(fps.reload_progress().is_some());
        fps.reload_timer = 0.01;
        // Complete reload manually matching sync_scene logic
        fps.reload_timer = 0.0;
        let need = FpsWeaponKind::AkRifle.mag_size() - fps.ammo[0];
        let take = need.min(fps.reserve_ammo[0]);
        fps.ammo[0] += take;
        fps.reserve_ammo[0] -= take;
        assert_eq!(fps.ammo[0], 30);
        assert_eq!(fps.reserve_ammo[0], 12);
    }

    #[test]
    fn fps_wall_hug_crouch_jump_and_peek_state() {
        let mut fps = FpsHudState::from_manifest(None);
        assert!(fps.toggle_wall_hug().is_some());
        assert!(!fps.cover_hug);

        fps.wall_contact.left = true;
        let msg = fps.toggle_wall_hug().unwrap();
        assert!(msg.0.contains("BRACED"));
        assert!(fps.cover_hug);

        fps.grounded = false;
        fps.set_crouch_and_walk(true, false);
        assert!(fps.crouch_jump_active);
        fps.set_lean_input(-1.0);
        assert_eq!(fps.lean_input, -1.0);
    }

    #[test]
    fn fps_drop_and_pickup_and_knife_protection() {
        let mut fps = FpsHudState::from_manifest(None);
        assert!(fps.owned[0]);
        fps.weapon = FpsWeaponKind::TacticalKnife;
        assert!(!FpsWeaponKind::TacticalKnife.droppable());
        assert_eq!(fps.cycle_owned_weapon(1), FpsWeaponKind::AkRifle);
        fps.owned[0] = false;
        assert_eq!(fps.best_fallback_weapon(), FpsWeaponKind::AwpSniper);
    }

    #[test]
    fn fps_surface_decals_ring_buffer_caps_at_48() {
        let mut fps = FpsHudState::from_manifest(None);
        for i in 0..60 {
            fps.push_surface_decal(SurfaceDecal {
                kind: if i % 2 == 0 {
                    SurfaceDecalKind::BulletHole
                } else {
                    SurfaceDecalKind::BlastScorch
                },
                position: Vec3::new(i as f32, 0.5, 0.0),
                normal: Vec3::Z,
                size: 0.2,
                rotation: 0.0,
                alpha: 0.9,
            });
        }
        assert_eq!(fps.surface_decals.len(), 48);
        assert!((fps.surface_decals[0].position.x - 12.0).abs() < 1e-4);
        assert!((fps.surface_decals[47].position.x - 59.0).abs() < 1e-4);
        fps.reset();
        assert!(fps.surface_decals.is_empty());
    }
}
