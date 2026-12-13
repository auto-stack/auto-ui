use agp::host::iced_surface::SurfaceElement;
use agp::render3d::camera_controls::CameraControlInput;
use agp::render3d::lighting_env::DirectionalShadowDef;
use agp::render3d::Camera3d;
use glam::{Quat, Vec2, Vec3};
use iced::widget::{column, container, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Length};

use super::audio::SceneAudio;
use super::{hud_panel_style, LightingEnvSession};

fn default_hero_node() -> String {
    "hero".into()
}
fn default_sword_node() -> String {
    "flying_sword".into()
}
fn default_slash_arc_node() -> String {
    "slash_arc".into()
}
fn default_qi_wave_node() -> String {
    "qi_wave".into()
}
fn default_boss_node() -> String {
    "realm_boss".into()
}
fn default_telegraph_node() -> String {
    "boss_ring".into()
}
fn default_minion_nodes() -> Vec<String> {
    vec!["wisp_1".into(), "wisp_2".into(), "wisp_3".into()]
}
fn default_lotus_nodes() -> Vec<String> {
    vec!["lotus_1".into(), "lotus_2".into()]
}
fn default_boss_name() -> String {
    "CRIMSON DEMON GUARDIAN".into()
}
fn default_boss_hp() -> f32 {
    480.0
}
fn default_minion_hp() -> f32 {
    90.0
}
fn default_spawn() -> [f32; 3] {
    [0.0, 2.5, 16.0]
}
fn default_boss_spawn() -> [f32; 3] {
    [0.0, 3.0, -9.0]
}
fn default_arena_radius() -> f32 {
    24.0
}
fn default_water_level() -> f32 {
    1.55
}

#[derive(Clone, serde::Deserialize)]
pub(super) struct ActionManifest {
    #[serde(default = "default_hero_node")]
    pub hero_node: String,
    #[serde(default = "default_sword_node")]
    pub sword_node: String,
    #[serde(default = "default_slash_arc_node")]
    pub slash_arc_node: String,
    #[serde(default = "default_qi_wave_node")]
    pub qi_wave_node: String,
    #[serde(default = "default_boss_node")]
    pub boss_node: String,
    #[serde(default = "default_telegraph_node")]
    pub telegraph_node: String,
    #[serde(default = "default_minion_nodes")]
    pub minion_nodes: Vec<String>,
    #[serde(default = "default_lotus_nodes")]
    pub lotus_nodes: Vec<String>,
    #[serde(default = "default_boss_name")]
    pub boss_name: String,
    #[serde(default = "default_boss_hp")]
    pub boss_max_hp: f32,
    #[serde(default = "default_minion_hp")]
    pub minion_hp: f32,
    #[serde(default = "default_spawn")]
    pub spawn_position: [f32; 3],
    #[serde(default = "default_boss_spawn")]
    pub boss_spawn: [f32; 3],
    #[serde(default = "default_arena_radius")]
    pub arena_radius: f32,
    #[serde(default = "default_water_level")]
    pub water_level: f32,
    #[serde(default)]
    pub lotus_positions: Vec<[f32; 3]>,
    #[serde(default)]
    pub sandbox_mode: bool,
    #[serde(default)]
    pub neutral_nodes: Vec<String>,
    #[serde(default)]
    pub neutral_positions: Vec<[f32; 3]>,
    #[serde(default)]
    pub target_nodes: Vec<String>,
    #[serde(default)]
    pub target_positions: Vec<[f32; 3]>,
}

impl Default for ActionManifest {
    fn default() -> Self {
        Self {
            hero_node: default_hero_node(),
            sword_node: default_sword_node(),
            slash_arc_node: default_slash_arc_node(),
            qi_wave_node: default_qi_wave_node(),
            boss_node: default_boss_node(),
            telegraph_node: default_telegraph_node(),
            minion_nodes: default_minion_nodes(),
            lotus_nodes: default_lotus_nodes(),
            boss_name: default_boss_name(),
            boss_max_hp: default_boss_hp(),
            minion_hp: default_minion_hp(),
            spawn_position: default_spawn(),
            boss_spawn: default_boss_spawn(),
            arena_radius: default_arena_radius(),
            water_level: default_water_level(),
            lotus_positions: vec![[-11.5, 2.6, 5.5], [11.5, 2.6, -2.5]],
            sandbox_mode: false,
            neutral_nodes: Vec::new(),
            neutral_positions: Vec::new(),
            target_nodes: Vec::new(),
            target_positions: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionSpellKind {
    QiBolt,
    HomingBarrage,
    SkybreakerLance,
}

impl ActionSpellKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::QiBolt => "CELESTIAL BOLT",
            Self::HomingBarrage => "SWORD BARRAGE",
            Self::SkybreakerLance => "SKYBREAKER LANCE",
        }
    }

    pub fn qi_cost(self) -> f32 {
        match self {
            Self::QiBolt => 12.0,
            Self::HomingBarrage => 26.0,
            Self::SkybreakerLance => 38.0,
        }
    }

    pub fn cooldown(self) -> f32 {
        match self {
            Self::QiBolt => 0.34,
            Self::HomingBarrage => 0.85,
            Self::SkybreakerLance => 1.35,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EnemyArchetype {
    AerialWisp,
    LeapingStalker,
    SkyBoss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LockTarget {
    Enemy(usize),
    Target(usize),
}

#[derive(Clone)]
pub(super) struct ActiveSpell {
    pub kind: ActionSpellKind,
    pub pos: Vec3,
    pub dir: Vec3,
    pub speed: f32,
    pub damage: f32,
    pub ttl: f32,
    pub homing_target: Option<LockTarget>,
    pub piercing: bool,
    pub hit_mask: u32,
    pub target_hit_mask: u32,
}

#[derive(Clone)]
pub(super) struct NeutralCreature {
    pub node_name: String,
    pub pos: Vec3,
    pub home: Vec3,
    pub waypoint: Vec3,
    pub yaw: f32,
    pub speed: f32,
    pub idle_timer: f32,
    pub walk_phase: f32,
    pub seed: f32,
    pub step_counter: u32,
}

#[derive(Clone)]
pub(super) struct PracticeTarget {
    pub node_name: String,
    pub display_name: String,
    pub pos: Vec3,
    pub base_pos: Vec3,
    pub airborne: bool,
    pub moving: bool,
    pub hp: f32,
    pub max_hp: f32,
    pub hits: u32,
    pub respawn_timer: f32,
    pub hit_flash: f32,
    pub recoil_timer: f32,
    pub phase: f32,
}

#[derive(Clone)]
pub(super) struct EnemyProjectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub ttl: f32,
    pub damage: f32,
}

#[derive(Clone)]
pub(super) struct ActionEnemy {
    pub node_name: String,
    pub display_name: String,
    pub archetype: EnemyArchetype,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
    pub is_boss: bool,
    pub grounded: bool,
    pub airborne_alt: f32,
    pub attack_cd: f32,
    pub jump_cd: f32,
    pub dive_timer: f32,
    pub windup_timer: f32,
    pub stagger_timer: f32,
    pub hit_flash: f32,
    pub boss_aerial_announced: bool,
}

#[derive(Clone)]
pub(super) struct LotusPickup {
    pub node_name: String,
    pub pos: Vec3,
    pub cooldown: f32,
}

#[derive(Clone)]
pub(super) struct ActionHudState {
    pub manifest: ActionManifest,
    pub stage_name: String,
    pub stage_difficulty: String,
    pub stage_index: usize,
    pub stage_count: usize,

    pub hero_pos: Vec3,
    pub hero_vel: Vec3,
    pub hero_yaw: f32,
    pub grounded: bool,
    pub gliding: bool,
    pub flying: bool,
    pub jumps_remaining: u8,
    pub hp: f32,
    pub max_hp: f32,
    pub qi: f32,
    pub max_qi: f32,

    pub selected_spell: ActionSpellKind,
    pub ots_aiming: bool,
    pub ots_distance: f32,
    pub locked_target: Option<LockTarget>,
    pub mouse_sens: f32,
    pub invert_y: bool,
    pub mouse_locked: bool,

    pub combo_step: u8,
    pub combo_count: u32,
    pub combo_reset_timer: f32,
    pub attack_cd: f32,
    pub slash_fx_timer: f32,
    pub slash_dir: f32,
    pub qi_cd: f32,
    pub dash_cd: f32,
    pub dash_timer: f32,
    pub iframes_timer: f32,
    pub hitstop_timer: f32,
    pub damage_flash_timer: f32,

    pub active_spells: Vec<ActiveSpell>,
    pub enemy_projectiles: Vec<EnemyProjectile>,
    pub wave_active: bool,
    pub wave_pos: Vec3,
    pub wave_dir: Vec3,

    pub enemies: Vec<ActionEnemy>,
    pub neutrals: Vec<NeutralCreature>,
    pub targets: Vec<PracticeTarget>,
    pub lotuses: Vec<LotusPickup>,
    pub kills: u32,
    pub score: u32,
    pub time_elapsed: f32,
    pub boss_defeated: bool,
    pub victory: bool,
    pub defeated: bool,
    pub enemies_2d: Vec<([f32; 2], bool)>,
    pub neutrals_2d: Vec<[f32; 2]>,
    pub targets_2d: Vec<([f32; 2], bool)>,
    pub hero_2d: [f32; 2],
    pub target_hits: u32,
    pub neutral_walk_distance: f32,

    // OTS & 3D telemetry
    pub player_yaw: f32,
    pub player_pitch: f32,
    pub min_yaw_rad: f32,
    pub max_yaw_rad: f32,
    pub min_pitch_rad: f32,
    pub max_pitch_rad: f32,
    pub yaw_accum_unwrapped: f32,
    pub prev_yaw_sample: Option<f32>,
    pub peak_altitude: f32,
    pub flight_frames: u32,
    pub spells_cast: u32,
    pub lockon_frames: u32,
    pub aerial_hits: u32,
}

impl ActionHudState {
    pub fn from_manifest(manifest: Option<&ActionManifest>) -> Self {
        let mf = manifest.cloned().unwrap_or_default();
        let spawn = Vec3::from_array(mf.spawn_position);
        let mut s = Self {
            stage_name: "Xianxia Cloud Realm".into(),
            stage_difficulty: "Realm I".into(),
            stage_index: 0,
            stage_count: 1,
            hero_pos: spawn,
            hero_vel: Vec3::ZERO,
            hero_yaw: 0.0,
            grounded: true,
            gliding: false,
            flying: false,
            jumps_remaining: 2,
            hp: 100.0,
            max_hp: 100.0,
            qi: 100.0,
            max_qi: 100.0,
            selected_spell: ActionSpellKind::QiBolt,
            ots_aiming: false,
            ots_distance: 4.3,
            locked_target: None,
            mouse_sens: 1.0,
            invert_y: false,
            mouse_locked: false,
            combo_step: 0,
            combo_count: 0,
            combo_reset_timer: 0.0,
            attack_cd: 0.0,
            slash_fx_timer: 0.0,
            slash_dir: 1.0,
            qi_cd: 0.0,
            dash_cd: 0.0,
            dash_timer: 0.0,
            iframes_timer: 0.0,
            hitstop_timer: 0.0,
            damage_flash_timer: 0.0,
            active_spells: Vec::new(),
            enemy_projectiles: Vec::new(),
            wave_active: false,
            wave_pos: Vec3::ZERO,
            wave_dir: Vec3::NEG_Z,
            enemies: Vec::new(),
            neutrals: Vec::new(),
            targets: Vec::new(),
            lotuses: Vec::new(),
            kills: 0,
            score: 0,
            time_elapsed: 0.0,
            boss_defeated: false,
            victory: false,
            defeated: false,
            enemies_2d: Vec::new(),
            neutrals_2d: Vec::new(),
            targets_2d: Vec::new(),
            hero_2d: [0.5, 0.8],
            target_hits: 0,
            neutral_walk_distance: 0.0,
            manifest: mf,
            player_yaw: 0.0,
            player_pitch: -0.15,
            min_yaw_rad: 0.0,
            max_yaw_rad: 0.0,
            min_pitch_rad: -0.15,
            max_pitch_rad: -0.15,
            yaw_accum_unwrapped: 0.0,
            prev_yaw_sample: None,
            peak_altitude: spawn.y,
            flight_frames: 0,
            spells_cast: 0,
            lockon_frames: 0,
            aerial_hits: 0,
        };
        s.reset_entities();
        s
    }

    pub fn set_stage_meta(&mut self, index: usize, count: usize, name: &str, difficulty: &str) {
        self.stage_index = index;
        self.stage_count = count.max(1);
        self.stage_name = name.to_owned();
        self.stage_difficulty = difficulty.to_owned();
    }

    pub fn reset(&mut self) {
        self.hero_pos = Vec3::from_array(self.manifest.spawn_position);
        self.hero_vel = Vec3::ZERO;
        self.hero_yaw = 0.0;
        self.grounded = true;
        self.gliding = false;
        self.flying = false;
        self.jumps_remaining = 2;
        self.hp = self.max_hp;
        self.qi = self.max_qi;
        self.selected_spell = ActionSpellKind::QiBolt;
        self.ots_aiming = false;
        self.ots_distance = 4.3;
        self.locked_target = None;
        self.combo_step = 0;
        self.combo_count = 0;
        self.combo_reset_timer = 0.0;
        self.attack_cd = 0.0;
        self.slash_fx_timer = 0.0;
        self.qi_cd = 0.0;
        self.dash_cd = 0.0;
        self.dash_timer = 0.0;
        self.iframes_timer = 0.0;
        self.hitstop_timer = 0.0;
        self.damage_flash_timer = 0.0;
        self.active_spells.clear();
        self.enemy_projectiles.clear();
        self.wave_active = false;
        self.kills = 0;
        self.score = 0;
        self.time_elapsed = 0.0;
        self.boss_defeated = false;
        self.victory = false;
        self.defeated = false;
        self.min_yaw_rad = 0.0;
        self.max_yaw_rad = 0.0;
        self.min_pitch_rad = self.player_pitch;
        self.max_pitch_rad = self.player_pitch;
        self.yaw_accum_unwrapped = 0.0;
        self.prev_yaw_sample = None;
        self.peak_altitude = self.hero_pos.y;
        self.flight_frames = 0;
        self.spells_cast = 0;
        self.lockon_frames = 0;
        self.aerial_hits = 0;
        self.target_hits = 0;
        self.neutral_walk_distance = 0.0;
        self.reset_entities();
    }

    fn reset_entities(&mut self) {
        self.enemies.clear();
        self.neutrals.clear();
        self.targets.clear();

        if !self.manifest.sandbox_mode {
            let minion_offsets = [
                Vec3::new(-7.4, 5.2, 2.2),
                Vec3::new(7.4, 6.4, 1.4),
                Vec3::new(0.0, 0.4, -2.5),
            ];
            for (i, node) in self.manifest.minion_nodes.iter().enumerate() {
                let archetype = if i < 2 {
                    EnemyArchetype::AerialWisp
                } else {
                    EnemyArchetype::LeapingStalker
                };
                let offset = minion_offsets.get(i).copied().unwrap_or(Vec3::new(
                    ((i as f32) - 1.0) * 5.5,
                    if matches!(archetype, EnemyArchetype::AerialWisp) { 5.4 } else { 0.4 },
                    -1.0,
                ));
                let base = Vec3::from_array(self.manifest.boss_spawn) * 0.35 + offset;
                let alt = match archetype {
                    EnemyArchetype::AerialWisp => 4.8 + (i as f32) * 1.4,
                    EnemyArchetype::LeapingStalker | EnemyArchetype::SkyBoss => 0.0,
                };
                let display_name = match archetype {
                    EnemyArchetype::AerialWisp => format!("SKY WISP {}", i + 1),
                    EnemyArchetype::LeapingStalker => format!("SHADOW LEAPER {}", i + 1),
                    EnemyArchetype::SkyBoss => self.manifest.boss_name.clone(),
                };
                self.enemies.push(ActionEnemy {
                    node_name: node.clone(),
                    display_name,
                    archetype,
                    pos: Vec3::new(base.x, base.y + alt, base.z),
                    vel: Vec3::ZERO,
                    yaw: 0.0,
                    hp: self.manifest.minion_hp,
                    max_hp: self.manifest.minion_hp,
                    alive: true,
                    is_boss: false,
                    grounded: alt == 0.0,
                    airborne_alt: alt,
                    attack_cd: 1.5 + i as f32 * 0.5,
                    jump_cd: 2.2 + i as f32 * 0.4,
                    dive_timer: 0.0,
                    windup_timer: 0.0,
                    stagger_timer: 0.0,
                    hit_flash: 0.0,
                    boss_aerial_announced: false,
                });
            }
            self.enemies.push(ActionEnemy {
                node_name: self.manifest.boss_node.clone(),
                display_name: self.manifest.boss_name.clone(),
                archetype: EnemyArchetype::SkyBoss,
                pos: Vec3::from_array(self.manifest.boss_spawn),
                vel: Vec3::ZERO,
                yaw: 0.0,
                hp: self.manifest.boss_max_hp,
                max_hp: self.manifest.boss_max_hp,
                alive: true,
                is_boss: true,
                grounded: true,
                airborne_alt: 0.0,
                attack_cd: 2.2,
                jump_cd: 3.4,
                dive_timer: 0.0,
                windup_timer: 0.0,
                stagger_timer: 0.0,
                hit_flash: 0.0,
                boss_aerial_announced: false,
            });
        }

        let neutral_fallback = [[-11.0, 2.6, 7.0], [11.5, 2.6, 4.5], [-5.0, 2.6, -11.0]];
        for (i, node) in self.manifest.neutral_nodes.iter().enumerate() {
            let raw = self
                .manifest
                .neutral_positions
                .get(i)
                .copied()
                .unwrap_or(neutral_fallback[i % neutral_fallback.len()]);
            let home = Vec3::from_array(raw);
            let angle = (i as f32 + 1.0) * 2.1;
            let waypoint = home + Vec3::new(angle.cos() * 6.0, 0.0, angle.sin() * 6.0);
            self.neutrals.push(NeutralCreature {
                node_name: node.clone(),
                pos: home,
                home,
                waypoint,
                yaw: angle,
                speed: 2.0 + (i as f32 % 3.0) * 0.3,
                idle_timer: 0.2 + i as f32 * 0.4,
                walk_phase: i as f32 * 1.1,
                seed: i as f32 + 1.0,
                step_counter: 0,
            });
        }

        let target_fallback = [
            [-7.5, 2.6, 5.5],
            [0.0, 2.6, 2.0],
            [7.5, 2.6, 5.5],
            [-8.5, 7.2, -3.0],
            [0.0, 9.6, -6.5],
            [8.5, 7.8, -2.5],
        ];
        let mut sky_idx = 0usize;
        let mut ground_idx = 0usize;
        for (i, node) in self.manifest.target_nodes.iter().enumerate() {
            let raw = self
                .manifest
                .target_positions
                .get(i)
                .copied()
                .unwrap_or(target_fallback[i % target_fallback.len()]);
            let base = Vec3::from_array(raw);
            let airborne = node.contains("sky") || base.y >= 5.0;
            let (display_name, max_hp, moving) = if airborne {
                sky_idx += 1;
                (format!("SKY TARGET {sky_idx}"), 120.0, sky_idx == 2)
            } else {
                ground_idx += 1;
                (format!("GROUND TARGET {ground_idx}"), 150.0, false)
            };
            self.targets.push(PracticeTarget {
                node_name: node.clone(),
                display_name,
                pos: base,
                base_pos: base,
                airborne,
                moving,
                hp: max_hp,
                max_hp,
                hits: 0,
                respawn_timer: 0.0,
                hit_flash: 0.0,
                recoil_timer: 0.0,
                phase: i as f32 * 1.35,
            });
        }

        self.lotuses.clear();
        let fallback = [[-11.5, 2.6, 5.5], [11.5, 2.6, -2.5]];
        for (i, node) in self.manifest.lotus_nodes.iter().enumerate() {
            let raw = self
                .manifest
                .lotus_positions
                .get(i)
                .copied()
                .unwrap_or(fallback[i % fallback.len()]);
            self.lotuses.push(LotusPickup {
                node_name: node.clone(),
                pos: Vec3::from_array(raw),
                cooldown: 0.0,
            });
        }
        self.update_minimap();
    }

    fn norm_2d(&self, pos: Vec3) -> [f32; 2] {
        let r = self.manifest.arena_radius.max(10.0);
        [
            ((pos.x + r) / (2.0 * r)).clamp(0.05, 0.95),
            ((pos.z + r) / (2.0 * r)).clamp(0.05, 0.95),
        ]
    }

    fn update_minimap(&mut self) {
        self.hero_2d = self.norm_2d(self.hero_pos);
        self.enemies_2d = self
            .enemies
            .iter()
            .filter(|e| e.alive)
            .map(|e| (self.norm_2d(e.pos), e.is_boss))
            .collect();
        self.neutrals_2d = self
            .neutrals
            .iter()
            .map(|n| self.norm_2d(n.pos))
            .collect();
        self.targets_2d = self
            .targets
            .iter()
            .filter(|t| t.respawn_timer <= 0.0)
            .map(|t| (self.norm_2d(t.pos), t.airborne))
            .collect();
    }

    fn lock_target_info(&self, target: LockTarget) -> Option<(Vec3, &str, f32)> {
        match target {
            LockTarget::Enemy(idx) => self.enemies.get(idx).filter(|e| e.alive).map(|e| {
                (
                    e.pos + Vec3::Y * if e.is_boss { 1.35 } else { 0.85 },
                    e.display_name.as_str(),
                    e.hp,
                )
            }),
            LockTarget::Target(idx) => self
                .targets
                .get(idx)
                .filter(|t| t.respawn_timer <= 0.0)
                .map(|t| (t.pos + Vec3::Y * 0.9, t.display_name.as_str(), t.hp)),
        }
    }

    fn boss(&self) -> Option<&ActionEnemy> {
        self.enemies.iter().find(|e| e.is_boss)
    }

    pub fn effective_mouse_sens_mult(&self) -> f32 {
        if self.ots_aiming {
            self.mouse_sens * 0.56
        } else {
            self.mouse_sens
        }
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

    pub fn adjust_ots_distance(&mut self, scroll_y: f32) {
        self.ots_distance = (self.ots_distance - scroll_y * 0.55).clamp(3.2, 10.5);
    }

    pub fn select_spell(&mut self, kind: ActionSpellKind, audio: &mut Option<SceneAudio>) -> (String, f32) {
        self.selected_spell = kind;
        if let Some(a) = audio {
            a.play_pickup();
        }
        (format!("SPELL: {} ({:.0} QI)", kind.name(), kind.qi_cost()), 1.0)
    }

    pub fn toggle_flight(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated {
            return None;
        }
        self.flying = !self.flying;
        self.gliding = false;
        if self.flying {
            self.grounded = false;
            self.hero_vel.y = self.hero_vel.y.max(6.2);
            if let Some(a) = audio {
                a.play_dash();
            }
            Some(("SWORD FLIGHT ACTIVATED! [SPACE] ASCEND · [C/CTRL] DESCEND".into(), 1.4))
        } else {
            Some(("SWORD FLIGHT DISENGAGED".into(), 0.9))
        }
    }

    pub fn toggle_lock_on(&mut self, cam: &Camera3d, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated {
            return None;
        }
        if self.locked_target.is_some() {
            self.locked_target = None;
            return Some(("LOCK-ON RELEASED".into(), 0.7));
        }
        let cam_fwd = (cam.target - cam.eye).normalize_or_zero();
        let mut best: Option<(LockTarget, f32)> = None;
        for (idx, e) in self.enemies.iter().enumerate() {
            if !e.alive {
                continue;
            }
            let to = e.pos + Vec3::Y * 0.8 - cam.eye;
            let dist = to.length();
            if dist > 45.0 || dist < 0.5 {
                continue;
            }
            let align = cam_fwd.dot(to / dist);
            let score = dist * (1.4 - align.clamp(-1.0, 1.0));
            if best.is_none_or(|(_, bs)| score < bs) {
                best = Some((LockTarget::Enemy(idx), score));
            }
        }
        for (idx, t) in self.targets.iter().enumerate() {
            if t.respawn_timer > 0.0 {
                continue;
            }
            let to = t.pos + Vec3::Y * 0.9 - cam.eye;
            let dist = to.length();
            if dist > 45.0 || dist < 0.5 {
                continue;
            }
            let align = cam_fwd.dot(to / dist);
            let score = dist * (1.4 - align.clamp(-1.0, 1.0));
            if best.is_none_or(|(_, bs)| score < bs) {
                best = Some((LockTarget::Target(idx), score));
            }
        }
        if let Some((target, _)) = best {
            self.locked_target = Some(target);
            if let Some(a) = audio {
                a.play_pickup();
            }
            let label = self
                .lock_target_info(target)
                .map(|(_, name, _)| name.to_owned())
                .unwrap_or_else(|| "TARGET".into());
            Some((format!("LOCKED: {label}"), 1.0))
        } else {
            None
        }
    }

    pub fn lock_on_camera_look(&self, cam: &Camera3d, look_sensitivity: f32, dt: f32) -> Vec2 {
        let Some(target) = self.locked_target else {
            return Vec2::ZERO;
        };
        let Some((aim_pt, _, _)) = self.lock_target_info(target) else {
            return Vec2::ZERO;
        };
        let to_aim = aim_pt - cam.eye;
        if to_aim.length_squared() < 0.25 {
            return Vec2::ZERO;
        }
        let aim_dir = to_aim.normalize();
        let cur_fwd = (cam.target - cam.eye).normalize_or_zero();
        let desired_yaw = (-aim_dir.x).atan2(-aim_dir.z);
        let cur_yaw = (-cur_fwd.x).atan2(-cur_fwd.z);
        let yaw_err = (desired_yaw - cur_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        let desired_pitch = aim_dir.y.clamp(-0.96, 0.96).asin();
        let cur_pitch = cur_fwd.y.clamp(-0.96, 0.96).asin();
        let pitch_err = desired_pitch - cur_pitch;

        let sens = look_sensitivity.max(0.0005);
        let max_step = 4.0 * dt;
        Vec2::new(
            -(yaw_err * (7.5 * dt).min(1.0)).clamp(-max_step, max_step) / sens,
            -(pitch_err * (7.5 * dt).min(1.0)).clamp(-max_step, max_step) / sens,
        )
    }

    pub fn camera_ots_params(&self) -> (Vec3, f32, Option<f32>, f32) {
        if self.ots_aiming {
            (Vec3::new(1.12, 0.28, 0.0), 2.85, Some(45.0), 0.72)
        } else if self.flying {
            (Vec3::new(1.02, 0.36, 0.0), (self.ots_distance + 0.85).min(11.0), Some(66.0), 0.72)
        } else {
            (Vec3::new(1.05, 0.34, 0.0), self.ots_distance, None, 0.72)
        }
    }

    pub fn apply_camera_overrides(&self, scene: &mut LightingEnvSession) {
        let (ots_off, dist, fov, clearance) = self.camera_ots_params();
        scene.set_camera_ots_offset(ots_off);
        scene.set_camera_distance_override(Some(dist));
        scene.set_camera_fov_override(fov);
        scene.set_camera_terrain_clearance(clearance);
        scene.set_directional_shadow(
            DirectionalShadowDef::admit(self.hero_pos, 32.0, 0.0022, 0.68).ok(),
        );
        scene.set_stylized_cel_rim(0.62);
    }

    fn compute_ots_spell_ray(&self, cam: &Camera3d) -> (Vec3, Vec3, Option<LockTarget>) {
        let cam_fwd = (cam.target - cam.eye).normalize_or_zero();
        let right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
        let origin = self.hero_pos + Vec3::Y * 1.25 + right * 0.42 + cam_fwd * 0.75;

        if let Some(target) = self.locked_target {
            if let Some((aim_pt, _, _)) = self.lock_target_info(target) {
                return (origin, (aim_pt - origin).normalize_or_zero(), Some(target));
            }
        }

        // Converge spell from shoulder/sword toward crosshair 3D point or closest enemy/target along ray
        let mut target_pt = cam.eye + cam_fwd * 32.0;
        let mut hit_target = None;
        let mut best_t = 42.0_f32;
        for (idx, e) in self.enemies.iter().enumerate() {
            if !e.alive {
                continue;
            }
            let center = e.pos + Vec3::Y * if e.is_boss { 1.25 } else { 0.8 };
            let rel = center - cam.eye;
            let t = rel.dot(cam_fwd);
            if t > 1.5 && t < best_t {
                let perp = (rel - cam_fwd * t).length();
                let rad = if e.is_boss { 2.4 } else { 1.65 };
                if perp <= rad {
                    best_t = t;
                    target_pt = center;
                    hit_target = Some(LockTarget::Enemy(idx));
                }
            }
        }
        for (idx, trg) in self.targets.iter().enumerate() {
            if trg.respawn_timer > 0.0 {
                continue;
            }
            let center = trg.pos + Vec3::Y * 0.9;
            let rel = center - cam.eye;
            let t = rel.dot(cam_fwd);
            if t > 1.5 && t < best_t {
                let perp = (rel - cam_fwd * t).length();
                if perp <= 1.85 {
                    best_t = t;
                    target_pt = center;
                    hit_target = Some(LockTarget::Target(idx));
                }
            }
        }
        (origin, (target_pt - origin).normalize_or_zero(), hit_target)
    }

    pub fn melee_attack(&mut self, cam: &Camera3d, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.attack_cd > 0.0 {
            return None;
        }
        let step = self.combo_step;
        self.combo_step = (step + 1) % 3;
        self.combo_reset_timer = 1.20;
        self.attack_cd = if step == 2 { 0.42 } else { 0.26 };
        self.slash_fx_timer = 0.22;
        self.slash_dir = if step % 2 == 0 { 1.0 } else { -1.0 };

        if let Some(a) = audio {
            a.play_slash(step == 2);
        }

        // Face crosshair / locked enemy & give subtle 3D aerial lunge when airborne
        let cam_fwd = (cam.target - cam.eye).normalize_or_zero();
        let flat_fwd = Vec2::new(cam_fwd.x, cam_fwd.z).normalize_or_zero();
        if flat_fwd.length_squared() > 0.01 {
            self.hero_yaw = (-flat_fwd.x).atan2(-flat_fwd.y);
        }
        if !self.grounded {
            if let Some((aim_pt, _, _)) = self.locked_target.and_then(|t| self.lock_target_info(t)) {
                let to_e = (aim_pt - self.hero_pos).normalize_or_zero();
                self.hero_vel += to_e * 3.8;
            } else {
                self.hero_vel.y = self.hero_vel.y.max(2.2);
            }
        }

        let dmg = match step {
            0 => 28.0,
            1 => 36.0,
            _ => 58.0,
        };
        let mut toast = None;
        let mut any_hit = false;

        for idx in 0..self.enemies.len() {
            if !self.enemies[idx].alive {
                continue;
            }
            let center = self.enemies[idx].pos + Vec3::Y * 0.8;
            let to = center - (self.hero_pos + Vec3::Y * 0.9);
            let dist3 = to.length();
            let reach = if self.enemies[idx].is_boss { 5.6 } else { 5.0 };
            if dist3 <= reach {
                let dir_ok = dist3 < 2.2 || (to / dist3.max(0.1)).dot(cam_fwd) > -0.25;
                if dir_ok {
                    any_hit = true;
                    if !self.enemies[idx].grounded || !self.grounded {
                        self.aerial_hits += 1;
                    }
                    self.enemies[idx].hp = (self.enemies[idx].hp - dmg).max(0.0);
                    self.enemies[idx].hit_flash = 0.22;
                    self.combo_count += 1;
                    self.qi = (self.qi + 15.0).min(self.max_qi);
                    self.score += if step == 2 { 95 } else { 50 };
                    if !self.enemies[idx].grounded && step == 2 {
                        self.enemies[idx].stagger_timer = 1.0;
                    }
                    if self.enemies[idx].hp <= 0.0 {
                        toast = self.on_enemy_killed(idx, audio);
                    }
                }
            }
        }
        for idx in 0..self.targets.len() {
            if self.targets[idx].respawn_timer > 0.0 {
                continue;
            }
            let center = self.targets[idx].pos + Vec3::Y * 0.9;
            let to = center - (self.hero_pos + Vec3::Y * 0.9);
            let dist3 = to.length();
            if dist3 <= 5.0 && (dist3 < 2.2 || (to / dist3.max(0.1)).dot(cam_fwd) > -0.25) {
                any_hit = true;
                if let Some(t) = self.hit_practice_target(idx, dmg, step == 2, false) {
                    toast = Some(t);
                }
            }
        }
        if any_hit && toast.is_none() {
            if let Some(a) = audio {
                a.play_hit(step == 2);
            }
            if step == 2 {
                toast = Some((
                    format!(
                        "{} {:.0} DMG",
                        if !self.grounded { "SKY CLEAVE!" } else { "HEAVENLY CLEAVE!" },
                        dmg
                    ),
                    0.75,
                ));
            }
        }
        toast
    }

    pub fn cast_spell(&mut self, cam: &Camera3d, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        let kind = self.selected_spell;
        if self.victory || self.defeated || self.qi_cd > 0.0 || self.qi < kind.qi_cost() {
            return None;
        }
        self.qi -= kind.qi_cost();
        self.qi_cd = kind.cooldown();
        self.slash_fx_timer = 0.22;
        self.spells_cast += 1;

        let (origin, dir, homing_target) = self.compute_ots_spell_ray(cam);
        self.hero_yaw = (-dir.x).atan2(-dir.z);
        let right = dir.cross(Vec3::Y).normalize_or_zero();

        match kind {
            ActionSpellKind::QiBolt => {
                self.active_spells.push(ActiveSpell {
                    kind,
                    pos: origin,
                    dir,
                    speed: 35.0,
                    damage: 56.0,
                    ttl: 1.45,
                    homing_target,
                    piercing: false,
                    hit_mask: 0,
                    target_hit_mask: 0,
                });
            }
            ActionSpellKind::HomingBarrage => {
                for spread in [-0.22_f32, 0.0, 0.22] {
                    let sdir = (dir + right * spread + Vec3::Y * spread.abs() * 0.14).normalize_or_zero();
                    self.active_spells.push(ActiveSpell {
                        kind,
                        pos: origin + right * (spread * 1.4),
                        dir: sdir,
                        speed: 29.0,
                        damage: 34.0,
                        ttl: 1.65,
                        homing_target,
                        piercing: false,
                        hit_mask: 0,
                        target_hit_mask: 0,
                    });
                }
            }
            ActionSpellKind::SkybreakerLance => {
                self.active_spells.push(ActiveSpell {
                    kind,
                    pos: origin,
                    dir,
                    speed: 44.0,
                    damage: 108.0,
                    ttl: 1.25,
                    homing_target: None,
                    piercing: true,
                    hit_mask: 0,
                    target_hit_mask: 0,
                });
            }
        }
        if let Some(head) = self.active_spells.first() {
            self.wave_active = true;
            self.wave_pos = head.pos;
            self.wave_dir = head.dir;
        }
        if let Some(a) = audio {
            a.play_qi_wave();
        }
        Some((format!("{}!", kind.name()), 0.75))
    }

    pub fn spirit_dash(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.dash_cd > 0.0 {
            return None;
        }
        let near_danger = self.enemies.iter().any(|e| {
            e.alive
                && ((e.windup_timer > 0.0 && e.windup_timer < 0.48 && (e.pos - self.hero_pos).length() < 6.4)
                    || (e.dive_timer > 0.0 && (e.pos - self.hero_pos).length() < 5.5))
        }) || self
            .enemy_projectiles
            .iter()
            .any(|p| (p.pos - (self.hero_pos + Vec3::Y * 1.0)).length() < 4.5);

        self.dash_cd = 0.95;
        self.dash_timer = 0.22;
        self.iframes_timer = if near_danger { 0.75 } else { 0.45 };
        let dir = Vec3::new(-self.hero_yaw.sin(), 0.0, -self.hero_yaw.cos()).normalize_or_zero();
        self.hero_vel.x = dir.x * 19.0;
        self.hero_vel.z = dir.z * 19.0;
        if let Some(a) = audio {
            a.play_dash();
        }
        if near_danger {
            self.hitstop_timer = 0.08;
            self.qi = (self.qi + 30.0).min(self.max_qi);
            self.score += 150;
            Some(("PERFECT EVADE! +30 QI".into(), 0.95))
        } else {
            Some(("SPIRIT STEP EVADE!".into(), 0.65))
        }
    }

    fn hit_practice_target(
        &mut self,
        idx: usize,
        dmg: f32,
        finisher_or_spell: bool,
        from_spell: bool,
    ) -> Option<(String, f32)> {
        self.targets[idx].hp = (self.targets[idx].hp - dmg).max(0.0);
        self.targets[idx].hit_flash = 0.25;
        self.targets[idx].recoil_timer = 0.35;
        self.targets[idx].hits += 1;
        self.target_hits += 1;
        self.combo_count += 1;
        self.combo_reset_timer = 1.25;
        if self.targets[idx].airborne || !self.grounded {
            self.aerial_hits += 1;
        }
        if !from_spell {
            self.qi = (self.qi + 18.0).min(self.max_qi);
        }
        if self.targets[idx].hp <= 0.0 {
            self.targets[idx].respawn_timer = 3.0;
            if self.locked_target == Some(LockTarget::Target(idx)) {
                self.locked_target = None;
            }
            self.score += 150;
            Some((
                format!("{} SHATTERED! +150 (RESPAWNS IN 3s)", self.targets[idx].display_name),
                1.1,
            ))
        } else {
            self.score += if finisher_or_spell { 85 } else { 45 };
            if finisher_or_spell || from_spell {
                Some((format!("HIT {} · {:.0} DMG", self.targets[idx].display_name, dmg), 0.75))
            } else {
                None
            }
        }
    }

    fn on_enemy_killed(&mut self, idx: usize, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        self.enemies[idx].alive = false;
        if self.locked_target == Some(LockTarget::Enemy(idx)) {
            self.locked_target = None;
        }
        self.kills += 1;
        let is_boss = self.enemies[idx].is_boss;
        self.score += if is_boss { 1200 } else { 250 };
        if is_boss {
            self.boss_defeated = true;
        }
        if let Some(a) = audio {
            a.play_hit(true);
        }
        if !self.manifest.sandbox_mode && !self.enemies.is_empty() && self.enemies.iter().all(|e| !e.alive) {
            self.victory = true;
            self.flying = false;
            self.ots_aiming = false;
            if let Some(a) = audio {
                a.play_victory();
            }
            return Some(("REALM ASCENDED — VICTORY!".into(), 4.5));
        }
        if is_boss {
            Some((format!("{} BANISHED!", self.manifest.boss_name), 1.8))
        } else {
            Some((format!("{} PURGED +250", self.enemies[idx].display_name), 1.0))
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_action(
        &mut self,
        dt: f32,
        forward: f32,
        strafe: f32,
        sprint: bool,
        jump_held: bool,
        jump_just_pressed: bool,
        descend_held: bool,
        cam: &Camera3d,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        let mut toast = None;
        if self.hitstop_timer > 0.0 {
            self.hitstop_timer = (self.hitstop_timer - dt).max(0.0);
        }
        let sim_dt = if self.hitstop_timer > 0.0 { dt * 0.28 } else { dt };

        if !self.victory && !self.defeated {
            self.time_elapsed += dt;
            let regen_rate = if self.manifest.sandbox_mode { 35.0 } else { 15.0 };
            self.qi = (self.qi + regen_rate * dt).min(self.max_qi);
        }
        self.attack_cd = (self.attack_cd - dt).max(0.0);
        self.slash_fx_timer = (self.slash_fx_timer - dt).max(0.0);
        self.qi_cd = (self.qi_cd - dt).max(0.0);
        self.dash_cd = (self.dash_cd - dt).max(0.0);
        self.dash_timer = (self.dash_timer - dt).max(0.0);
        self.iframes_timer = (self.iframes_timer - dt).max(0.0);
        self.damage_flash_timer = (self.damage_flash_timer - dt).max(0.0);
        if self.combo_reset_timer > 0.0 {
            self.combo_reset_timer -= dt;
            if self.combo_reset_timer <= 0.0 {
                self.combo_step = 0;
                self.combo_count = 0;
            }
        }

        // Track OTS camera yaw/pitch/flight telemetry
        let cam_fwd3 = (cam.target - cam.eye).normalize_or_zero();
        let yaw = (-cam_fwd3.x).atan2(-cam_fwd3.z);
        let pitch = cam_fwd3.y.clamp(-0.99, 0.99).asin();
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
        if self.flying {
            self.flight_frames += 1;
        }
        if self.locked_target.is_some() {
            self.lockon_frames += 1;
        }

        // Camera-relative 3D ground movement + double jump + Sword Flight
        if !self.victory && !self.defeated {
            let floor_y = scene
                .terrain_height_at(self.hero_pos.x, self.hero_pos.z)
                .unwrap_or(self.manifest.water_level)
                .max(self.manifest.water_level);

            let flat_fwd = Vec2::new(cam_fwd3.x, cam_fwd3.z).normalize_or_zero();
            let fwd2 = if flat_fwd.length_squared() > 0.01 {
                flat_fwd
            } else {
                Vec2::new(0.0, -1.0)
            };
            let right2 = Vec2::new(-fwd2.y, fwd2.x);

            if self.flying {
                let right3 = cam_fwd3.cross(Vec3::Y).normalize_or_zero();
                let vert = f32::from(u8::from(jump_held)) - f32::from(u8::from(descend_held));
                let wish3 = cam_fwd3 * forward + right3 * strafe + Vec3::Y * vert;
                let fly_speed = if sprint { 17.0 } else { 12.2 };
                if wish3.length_squared() > 0.02 && self.dash_timer <= 0.0 {
                    let wdir = wish3.normalize();
                    let target_vel = wdir * fly_speed;
                    self.hero_vel = self.hero_vel.lerp(target_vel, (9.0 * dt).min(1.0));
                    let fdir = Vec2::new(wdir.x, wdir.z);
                    if fdir.length_squared() > 0.02 {
                        self.hero_yaw = (-fdir.x).atan2(-fdir.y);
                    }
                } else if self.dash_timer <= 0.0 {
                    let damp = (-6.5 * dt).exp();
                    self.hero_vel *= damp;
                }
                self.hero_pos += self.hero_vel * dt;
                self.hero_pos.y = self.hero_pos.y.min(floor_y + 28.0);
                if self.hero_pos.y <= floor_y + 0.05 && descend_held {
                    self.hero_pos.y = floor_y;
                    self.hero_vel.y = 0.0;
                    self.flying = false;
                    self.grounded = true;
                    self.jumps_remaining = 2;
                } else if self.hero_pos.y < floor_y + 0.35 && !descend_held {
                    self.hero_pos.y = floor_y + 0.35;
                    self.hero_vel.y = self.hero_vel.y.max(0.0);
                    self.grounded = false;
                } else {
                    self.grounded = false;
                }
            } else {
                let wish = fwd2 * forward + right2 * strafe;
                if wish.length_squared() > 0.04 && self.dash_timer <= 0.0 {
                    let wish_dir = wish.normalize();
                    self.hero_yaw = (-wish_dir.x).atan2(-wish_dir.y);
                    let move_speed = if self.gliding {
                        14.2
                    } else if sprint {
                        13.0
                    } else if self.ots_aiming {
                        6.8
                    } else {
                        9.0
                    };
                    self.hero_vel.x = wish_dir.x * move_speed;
                    self.hero_vel.z = wish_dir.y * move_speed;
                } else if self.dash_timer <= 0.0 {
                    let damp = (-12.0 * dt).exp();
                    self.hero_vel.x *= damp;
                    self.hero_vel.z *= damp;
                }

                if jump_just_pressed {
                    if self.grounded {
                        self.hero_vel.y = 10.6;
                        self.grounded = false;
                        self.jumps_remaining = 1;
                    } else if self.jumps_remaining > 0 {
                        self.hero_vel.y = 10.8;
                        self.jumps_remaining = 0;
                        if let Some(a) = audio {
                            a.play_dash();
                        }
                        toast = Some(("CLOUD STEP DOUBLE JUMP!".into(), 0.75));
                    }
                }

                self.gliding = !self.grounded && jump_held && self.hero_vel.y < 1.5;
                let grav = if self.gliding { -3.5 } else { -22.0 };
                self.hero_vel.y += grav * dt;
                if self.gliding && self.hero_vel.y < -1.2 {
                    self.hero_vel.y = -1.2;
                }

                self.hero_pos += self.hero_vel * dt;
                let new_floor = scene
                    .terrain_height_at(self.hero_pos.x, self.hero_pos.z)
                    .unwrap_or(self.manifest.water_level)
                    .max(self.manifest.water_level);
                if self.hero_pos.y <= new_floor {
                    self.hero_pos.y = new_floor;
                    if self.hero_vel.y < 0.0 {
                        self.hero_vel.y = 0.0;
                    }
                    self.grounded = true;
                    self.gliding = false;
                    self.jumps_remaining = 2;
                } else {
                    self.grounded = false;
                }
            }

            let lim = self.manifest.arena_radius;
            let planar = Vec2::new(self.hero_pos.x, self.hero_pos.z);
            if planar.length() > lim {
                let clamped = planar.normalize() * lim;
                self.hero_pos.x = clamped.x;
                self.hero_pos.z = clamped.y;
            }
            self.peak_altitude = self.peak_altitude.max(self.hero_pos.y);
        }

        // Advance active 3D omnidirectional player spells
        let mut s_idx = 0;
        while s_idx < self.active_spells.len() {
            self.active_spells[s_idx].ttl -= sim_dt;
            if let Some(target) = self.active_spells[s_idx].homing_target {
                if let Some((aim_pt, _, _)) = self.lock_target_info(target) {
                    let desired = (aim_pt - self.active_spells[s_idx].pos).normalize_or_zero();
                    let cur = self.active_spells[s_idx].dir;
                    self.active_spells[s_idx].dir = cur.lerp(desired, (6.5 * sim_dt).min(0.85)).normalize_or_zero();
                }
            }
            let step = self.active_spells[s_idx].dir * self.active_spells[s_idx].speed * sim_dt;
            self.active_spells[s_idx].pos += step;

            let mut consumed = false;
            for idx in 0..self.enemies.len() {
                if !self.enemies[idx].alive {
                    continue;
                }
                let bit = 1u32 << (idx.min(30));
                if (self.active_spells[s_idx].hit_mask & bit) != 0 {
                    continue;
                }
                let hit_r = if self.enemies[idx].is_boss { 3.0 } else { 2.3 };
                let center = self.enemies[idx].pos + Vec3::Y * 0.85;
                if (center - self.active_spells[s_idx].pos).length() <= hit_r {
                    self.active_spells[s_idx].hit_mask |= bit;
                    let dmg = self.active_spells[s_idx].damage;
                    let skind = self.active_spells[s_idx].kind;
                    if !self.enemies[idx].grounded || !self.grounded {
                        self.aerial_hits += 1;
                    }
                    self.enemies[idx].hp = (self.enemies[idx].hp - dmg).max(0.0);
                    self.enemies[idx].hit_flash = 0.25;
                    self.combo_count += 1;
                    self.combo_reset_timer = 1.25;
                    self.score += 115;
                    if matches!(skind, ActionSpellKind::SkybreakerLance) {
                        self.enemies[idx].stagger_timer = 1.6;
                        if !self.enemies[idx].grounded {
                            self.enemies[idx].vel.y = -9.0;
                            toast = Some(("SKYBREAKER DOWNED FLYER!".into(), 0.9));
                        }
                    }
                    if let Some(a) = audio {
                        a.play_hit(true);
                    }
                    if self.enemies[idx].hp <= 0.0 {
                        toast = self.on_enemy_killed(idx, audio);
                    }
                    if !self.active_spells[s_idx].piercing {
                        consumed = true;
                        break;
                    }
                }
            }
            if !consumed {
                for idx in 0..self.targets.len() {
                    if self.targets[idx].respawn_timer > 0.0 {
                        continue;
                    }
                    let bit = 1u32 << (idx.min(30));
                    if (self.active_spells[s_idx].target_hit_mask & bit) != 0 {
                        continue;
                    }
                    let center = self.targets[idx].pos + Vec3::Y * 0.9;
                    if (center - self.active_spells[s_idx].pos).length() <= 2.4 {
                        self.active_spells[s_idx].target_hit_mask |= bit;
                        let dmg = self.active_spells[s_idx].damage;
                        if let Some(a) = audio {
                            a.play_hit(true);
                        }
                        if let Some(t) = self.hit_practice_target(idx, dmg, true, true) {
                            toast = Some(t);
                        }
                        if !self.active_spells[s_idx].piercing {
                            consumed = true;
                            break;
                        }
                    }
                }
            }

            if consumed || self.active_spells[s_idx].ttl <= 0.0 {
                self.active_spells.swap_remove(s_idx);
            } else {
                s_idx += 1;
            }
        }
        if let Some(head) = self.active_spells.first() {
            self.wave_active = true;
            self.wave_pos = head.pos;
            self.wave_dir = head.dir;
        } else {
            self.wave_active = false;
        }

        // Advance enemy 3D ranged projectiles
        let mut p_idx = 0;
        while p_idx < self.enemy_projectiles.len() {
            self.enemy_projectiles[p_idx].ttl -= sim_dt;
            let pstep = self.enemy_projectiles[p_idx].vel * sim_dt;
            self.enemy_projectiles[p_idx].pos += pstep;
            let d = (self.enemy_projectiles[p_idx].pos - (self.hero_pos + Vec3::Y * 1.0)).length();
            if d < 1.55 {
                let dmg = self.enemy_projectiles[p_idx].damage;
                self.enemy_projectiles.swap_remove(p_idx);
                self.apply_hero_damage(dmg, audio);
                if self.iframes_timer <= 0.0 {
                    toast = Some(("SPIRIT ORB HIT!".into(), 0.7));
                }
                continue;
            }
            if self.enemy_projectiles[p_idx].ttl <= 0.0 {
                self.enemy_projectiles.swap_remove(p_idx);
            } else {
                p_idx += 1;
            }
        }

        // Lotus pickups
        for i in 0..self.lotuses.len() {
            if self.lotuses[i].cooldown > 0.0 {
                self.lotuses[i].cooldown = (self.lotuses[i].cooldown - dt).max(0.0);
            }
            let ground = scene
                .terrain_height_at(self.lotuses[i].pos.x, self.lotuses[i].pos.z)
                .unwrap_or(self.manifest.water_level)
                .max(self.manifest.water_level);
            self.lotuses[i].pos.y = ground + 0.75;
            if self.lotuses[i].cooldown <= 0.0
                && !self.victory
                && !self.defeated
                && self.hp < self.max_hp
                && (self.lotuses[i].pos - self.hero_pos).length() < 2.8
            {
                self.hp = (self.hp + 45.0).min(self.max_hp);
                self.qi = (self.qi + 35.0).min(self.max_qi);
                self.lotuses[i].cooldown = 14.0;
                if let Some(a) = audio {
                    a.play_pickup();
                }
                toast = Some(("SPIRIT LOTUS +45 HP +35 QI".into(), 1.2));
            }
        }

        // Neutral creatures wander serenely around the sanctuary
        let safe_lim = (self.manifest.arena_radius - 2.5).max(8.0);
        for n in &mut self.neutrals {
            let to_hero = Vec2::new(n.pos.x - self.hero_pos.x, n.pos.z - self.hero_pos.z);
            let hero_dist_xz = to_hero.length();
            if hero_dist_xz < 3.4 {
                n.idle_timer = 0.0;
                let away = if hero_dist_xz > 0.05 {
                    to_hero / hero_dist_xz
                } else {
                    Vec2::new(1.0, 0.0)
                };
                let mut cand = Vec2::new(n.pos.x, n.pos.z) + away * 7.5;
                if cand.length() > safe_lim {
                    cand = cand.normalize() * safe_lim;
                }
                n.waypoint = Vec3::new(cand.x, n.home.y, cand.y);
            }

            if n.idle_timer > 0.0 {
                n.idle_timer = (n.idle_timer - dt).max(0.0);
            } else {
                let to_wp = Vec2::new(n.waypoint.x - n.pos.x, n.waypoint.z - n.pos.z);
                let dist = to_wp.length();
                if dist <= 0.85 {
                    n.step_counter = n.step_counter.wrapping_add(1);
                    n.idle_timer = 1.2 + ((n.seed * 3.7 + self.time_elapsed).sin().abs() * 1.4);
                    let ang = 2.399_963_1 * (n.seed + n.step_counter as f32);
                    let rad = 5.0 + ((n.seed * 1.9 + n.step_counter as f32).sin().abs() * 7.0);
                    let mut cand = Vec2::new(n.home.x + ang.cos() * rad, n.home.z + ang.sin() * rad);
                    if cand.length() > safe_lim {
                        cand = cand.normalize() * safe_lim;
                    }
                    n.waypoint = Vec3::new(cand.x, n.home.y, cand.y);
                } else {
                    let dir = to_wp / dist;
                    let step_len = (n.speed * dt).min(dist);
                    n.pos.x += dir.x * step_len;
                    n.pos.z += dir.y * step_len;
                    self.neutral_walk_distance += step_len;
                    let target_yaw = (-dir.x).atan2(-dir.y);
                    let yaw_diff = (target_yaw - n.yaw + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    n.yaw += yaw_diff * (6.0 * dt).min(1.0);
                    n.walk_phase += dt * 7.2;
                }
            }
            let ground = scene
                .terrain_height_at(n.pos.x, n.pos.z)
                .unwrap_or(self.manifest.water_level)
                .max(self.manifest.water_level);
            let bob = if n.idle_timer <= 0.0 {
                n.walk_phase.sin().abs() * 0.08
            } else {
                0.0
            };
            n.pos.y = ground + bob;
        }

        // Practice targets (ground & floating sky targets, recoil + auto-respawn)
        for t in &mut self.targets {
            t.hit_flash = (t.hit_flash - dt).max(0.0);
            t.recoil_timer = (t.recoil_timer - dt).max(0.0);
            if t.respawn_timer > 0.0 {
                t.respawn_timer = (t.respawn_timer - dt).max(0.0);
                if t.respawn_timer <= 0.0 {
                    t.hp = t.max_hp;
                    t.hit_flash = 0.25;
                }
            }
            if t.airborne {
                t.pos.y = t.base_pos.y + (self.time_elapsed * 1.6 + t.phase).sin() * 0.55;
                if t.moving {
                    t.pos.x = t.base_pos.x + (self.time_elapsed * 0.75 + t.phase).sin() * 4.5;
                }
            } else {
                let ground = scene
                    .terrain_height_at(t.base_pos.x, t.base_pos.z)
                    .unwrap_or(self.manifest.water_level)
                    .max(self.manifest.water_level);
                t.pos = Vec3::new(t.base_pos.x, ground, t.base_pos.z);
            }
        }

        // 3D Enemy & Boss AI (Flying Wisps, Leaping Stalkers & Phase-2 Aerial Boss)
        for idx in 0..self.enemies.len() {
            if !self.enemies[idx].alive || self.victory || self.defeated {
                continue;
            }
            self.enemies[idx].hit_flash = (self.enemies[idx].hit_flash - sim_dt).max(0.0);
            self.enemies[idx].stagger_timer = (self.enemies[idx].stagger_timer - sim_dt).max(0.0);
            self.enemies[idx].dive_timer = (self.enemies[idx].dive_timer - sim_dt).max(0.0);

            let to_hero = self.hero_pos + Vec3::Y * 0.9 - (self.enemies[idx].pos + Vec3::Y * 0.6);
            let flat = Vec2::new(to_hero.x, to_hero.z);
            let dist_xz = flat.length();
            let dist3 = to_hero.length();
            if dist_xz > 0.2 {
                self.enemies[idx].yaw = (-flat.x).atan2(-flat.y);
            }

            let e_floor = scene
                .terrain_height_at(self.enemies[idx].pos.x, self.enemies[idx].pos.z)
                .unwrap_or(self.manifest.water_level)
                .max(self.manifest.water_level);

            match self.enemies[idx].archetype {
                EnemyArchetype::AerialWisp => {
                    let phase = self.time_elapsed * 1.4 + idx as f32 * 2.1;
                    let orbit_r = 7.5;
                    let desired_alt = if self.enemies[idx].stagger_timer > 0.0 {
                        1.4
                    } else if self.enemies[idx].dive_timer > 0.0 {
                        (self.hero_pos.y - e_floor + 0.9).max(1.2)
                    } else {
                        self.enemies[idx].airborne_alt + phase.sin() * 1.6
                    };
                    let target_xz = Vec2::new(
                        self.hero_pos.x + phase.cos() * orbit_r,
                        self.hero_pos.z + phase.sin() * orbit_r,
                    );
                    let target_pos = Vec3::new(target_xz.x, e_floor + desired_alt, target_xz.y);
                    let to_t = if self.enemies[idx].dive_timer > 0.0 {
                        self.hero_pos + Vec3::Y * 0.8 - self.enemies[idx].pos
                    } else {
                        target_pos - self.enemies[idx].pos
                    };
                    let speed: f32 = if self.enemies[idx].dive_timer > 0.0 { 11.5 } else { 5.8 };
                    if to_t.length_squared() > 0.1 {
                        self.enemies[idx].pos += to_t.normalize() * speed.min(to_t.length() * 3.0) * sim_dt;
                    }
                    self.enemies[idx].grounded = self.enemies[idx].pos.y <= e_floor + 0.3;

                    self.enemies[idx].attack_cd -= sim_dt;
                    if self.enemies[idx].attack_cd <= 0.0 && dist3 < 34.0 {
                        if dist3 < 10.5 && self.enemies[idx].dive_timer <= 0.0 && (idx % 2 == 0) {
                            self.enemies[idx].dive_timer = 0.95;
                            self.enemies[idx].attack_cd = 2.8;
                        } else {
                            let shot_origin = self.enemies[idx].pos + Vec3::Y * 0.6;
                            let shot_dir = (self.hero_pos + Vec3::Y * 0.95 - shot_origin).normalize_or_zero();
                            self.enemy_projectiles.push(EnemyProjectile {
                                pos: shot_origin,
                                vel: shot_dir * 18.0,
                                ttl: 2.5,
                                damage: 9.0,
                            });
                            self.enemies[idx].attack_cd = 2.4;
                        }
                    }
                    if self.enemies[idx].dive_timer > 0.0 && dist3 < 2.5 {
                        self.apply_hero_damage(10.0, audio);
                        self.enemies[idx].dive_timer = 0.0;
                    }
                }
                EnemyArchetype::LeapingStalker => {
                    self.enemies[idx].jump_cd -= sim_dt;
                    if self.enemies[idx].grounded
                        && self.enemies[idx].jump_cd <= 0.0
                        && dist_xz < 18.0
                        && (dist_xz > 4.0 || self.hero_pos.y > self.enemies[idx].pos.y + 1.5)
                    {
                        self.enemies[idx].vel.y = 11.8;
                        let leap_dir = flat.normalize_or_zero();
                        self.enemies[idx].vel.x = leap_dir.x * 9.5;
                        self.enemies[idx].vel.z = leap_dir.y * 9.5;
                        self.enemies[idx].grounded = false;
                        self.enemies[idx].jump_cd = 2.7;
                    } else if self.enemies[idx].grounded && dist_xz > 2.4 {
                        let dir = flat.normalize_or_zero();
                        self.enemies[idx].vel.x = dir.x * 4.8;
                        self.enemies[idx].vel.z = dir.y * 4.8;
                    } else if self.enemies[idx].grounded {
                        self.enemies[idx].vel.x *= (-8.0 * sim_dt).exp();
                        self.enemies[idx].vel.z *= (-8.0 * sim_dt).exp();
                    }
                    self.enemies[idx].vel.y -= 21.0 * sim_dt;
                    let e_vel = self.enemies[idx].vel;
                    self.enemies[idx].pos += e_vel * sim_dt;
                    if self.enemies[idx].pos.y <= e_floor {
                        self.enemies[idx].pos.y = e_floor;
                        self.enemies[idx].vel.y = 0.0;
                        self.enemies[idx].grounded = true;
                    }
                    self.enemies[idx].attack_cd -= sim_dt;
                    if self.enemies[idx].attack_cd <= 0.0 && dist3 < 2.9 {
                        self.apply_hero_damage(10.0, audio);
                        self.enemies[idx].attack_cd = 2.2;
                    }
                }
                EnemyArchetype::SkyBoss => {
                    let boss_phase2 = self.enemies[idx].hp < self.enemies[idx].max_hp * 0.62
                        && self.enemies[idx].stagger_timer <= 0.0;
                    if boss_phase2 && !self.enemies[idx].boss_aerial_announced {
                        self.enemies[idx].boss_aerial_announced = true;
                        toast = Some(("! GUARDIAN ASCENDS — SWORD FLIGHT OR AIM UP !".into(), 1.8));
                    }

                    if boss_phase2 {
                        let bphase = self.time_elapsed * 0.95;
                        let target_pos = Vec3::new(
                            bphase.sin() * 9.0,
                            e_floor + 6.6 + (bphase * 1.7).cos() * 1.4,
                            bphase.cos() * 9.0,
                        );
                        let delta = target_pos - self.enemies[idx].pos;
                        if delta.length_squared() > 0.05 {
                            self.enemies[idx].pos += delta.normalize() * 6.5_f32.min(delta.length() * 2.5) * sim_dt;
                        }
                        self.enemies[idx].grounded = false;
                    } else {
                        self.enemies[idx].jump_cd -= sim_dt;
                        if self.enemies[idx].windup_timer <= 0.0 {
                            if self.enemies[idx].grounded
                                && self.enemies[idx].jump_cd <= 0.0
                                && dist_xz > 5.0
                            {
                                self.enemies[idx].vel.y = 11.2;
                                let dir = flat.normalize_or_zero();
                                self.enemies[idx].vel.x = dir.x * 8.2;
                                self.enemies[idx].vel.z = dir.y * 8.2;
                                self.enemies[idx].grounded = false;
                                self.enemies[idx].jump_cd = 3.8;
                            } else if self.enemies[idx].grounded && dist_xz > 3.2 {
                                let dir = flat.normalize_or_zero();
                                self.enemies[idx].vel.x = dir.x * 4.4;
                                self.enemies[idx].vel.z = dir.y * 4.4;
                            } else if self.enemies[idx].grounded {
                                self.enemies[idx].vel.x *= (-8.0 * sim_dt).exp();
                                self.enemies[idx].vel.z *= (-8.0 * sim_dt).exp();
                            }
                        }
                        self.enemies[idx].vel.y -= 20.0 * sim_dt;
                        let e_vel = self.enemies[idx].vel;
                        self.enemies[idx].pos += e_vel * sim_dt;
                        if self.enemies[idx].pos.y <= e_floor {
                            self.enemies[idx].pos.y = e_floor;
                            self.enemies[idx].vel.y = 0.0;
                            self.enemies[idx].grounded = true;
                        }
                    }

                    if self.enemies[idx].windup_timer > 0.0 {
                        self.enemies[idx].windup_timer -= sim_dt;
                        if self.enemies[idx].windup_timer <= 0.0 {
                            if dist3 <= 6.2 {
                                self.apply_hero_damage(18.0, audio);
                                toast = Some(("CRIMSON NOVA HIT!".into(), 0.9));
                            }
                            self.enemies[idx].attack_cd = 2.8;
                        }
                    } else {
                        self.enemies[idx].attack_cd -= sim_dt;
                        if self.enemies[idx].attack_cd <= 0.0 {
                            if boss_phase2 {
                                let shot_origin = self.enemies[idx].pos + Vec3::Y * 1.1;
                                let shot_dir = (self.hero_pos + Vec3::Y * 0.9 - shot_origin).normalize_or_zero();
                                self.enemy_projectiles.push(EnemyProjectile {
                                    pos: shot_origin,
                                    vel: shot_dir * 20.0,
                                    ttl: 2.6,
                                    damage: 14.0,
                                });
                                self.enemies[idx].attack_cd = 2.0;
                            } else if dist_xz < 6.4 {
                                self.enemies[idx].windup_timer = 0.85;
                                if let Some(a) = audio {
                                    a.play_boss_warn();
                                }
                                toast = Some(("! DODGE [Q] OR JUMP — CRIMSON NOVA !".into(), 0.85));
                            } else {
                                self.enemies[idx].attack_cd = 0.45;
                            }
                        }
                    }
                }
            }

            let arena_lim = self.manifest.arena_radius - 1.0;
            let ep = Vec2::new(self.enemies[idx].pos.x, self.enemies[idx].pos.z);
            if ep.length() > arena_lim {
                let c = ep.normalize() * arena_lim;
                self.enemies[idx].pos.x = c.x;
                self.enemies[idx].pos.z = c.y;
            }
        }

        self.sync_scene_poses(scene);
        self.update_minimap();
        toast
    }

    pub fn yaw_span_deg(&self) -> f32 {
        (self.max_yaw_rad - self.min_yaw_rad).to_degrees()
    }

    pub fn pitch_span_deg(&self) -> f32 {
        (self.max_pitch_rad - self.min_pitch_rad).to_degrees()
    }

    fn apply_hero_damage(&mut self, dmg: f32, audio: &mut Option<SceneAudio>) {
        if self.manifest.sandbox_mode || self.iframes_timer > 0.0 || self.victory || self.defeated {
            return;
        }
        self.hp = (self.hp - dmg).max(0.0);
        self.damage_flash_timer = 0.35;
        self.iframes_timer = 0.30;
        if self.hp <= 0.0 {
            self.defeated = true;
            if let Some(a) = audio {
                a.play_defeat();
            }
        } else if let Some(a) = audio {
            a.play_damage();
        }
    }

    fn sync_scene_poses(&self, scene: &mut LightingEnvSession) {
        scene.set_follow_target(Some(self.hero_pos + Vec3::Y * 1.45));
        self.apply_camera_overrides(scene);

        let hero_rot = Quat::from_rotation_y(self.hero_yaw);
        scene.set_node_pose(&self.manifest.hero_node, self.hero_pos, hero_rot, Vec3::ONE);

        // Flying sword: underfoot when flying/gliding, floating shoulder guard otherwise, lunging during slash
        let (sword_pos, sword_rot) = if self.flying || self.gliding {
            let climb_pitch = (self.hero_vel.y * 0.04).clamp(-0.35, 0.35);
            (
                self.hero_pos + Vec3::Y * 0.08,
                Quat::from_euler(glam::EulerRot::YXZ, self.hero_yaw, climb_pitch, 0.0),
            )
        } else if self.slash_fx_timer > 0.0 {
            let sweep = (1.0 - self.slash_fx_timer / 0.22) * 2.2 - 1.1;
            let fwd = hero_rot * Vec3::NEG_Z;
            (
                self.hero_pos + Vec3::Y * 1.15 + fwd * 1.65,
                hero_rot * Quat::from_rotation_y(sweep * self.slash_dir) * Quat::from_rotation_x(1.3),
            )
        } else {
            let side = hero_rot * Vec3::new(0.85, 1.35 + (self.time_elapsed * 2.4).sin() * 0.12, 0.25);
            (
                self.hero_pos + side,
                hero_rot * Quat::from_rotation_x(-0.35),
            )
        };
        scene.set_node_pose(&self.manifest.sword_node, sword_pos, sword_rot, Vec3::ONE);

        // Slash arc crescent
        if self.slash_fx_timer > 0.0 {
            let fwd = hero_rot * Vec3::NEG_Z;
            let prog = 1.0 - (self.slash_fx_timer / 0.22);
            scene.set_node_pose(
                &self.manifest.slash_arc_node,
                self.hero_pos + Vec3::Y * 1.1 + fwd * 1.9,
                hero_rot * Quat::from_rotation_y((prog - 0.5) * 1.8 * self.slash_dir),
                Vec3::splat(1.0 + prog * 0.45),
            );
        } else {
            scene.set_node_pose(
                &self.manifest.slash_arc_node,
                Vec3::new(0.0, -40.0, 0.0),
                Quat::IDENTITY,
                Vec3::splat(0.001),
            );
        }

        // Qi Wave / Spell visual orientation (pitch + yaw aligned to 3D velocity!)
        if self.wave_active {
            let w_yaw = (-self.wave_dir.x).atan2(-self.wave_dir.z);
            let w_pitch = self.wave_dir.y.clamp(-0.98, 0.98).asin();
            scene.set_node_pose(
                &self.manifest.qi_wave_node,
                self.wave_pos,
                Quat::from_euler(glam::EulerRot::YXZ, w_yaw, w_pitch, 0.0),
                Vec3::splat(1.35),
            );
        } else {
            scene.set_node_pose(
                &self.manifest.qi_wave_node,
                Vec3::new(0.0, -40.0, 0.0),
                Quat::IDENTITY,
                Vec3::splat(0.001),
            );
        }

        // Enemies, Boss, and Telegraph Ring
        let mut show_ring = false;
        for (idx, enemy) in self.enemies.iter().enumerate() {
            if !enemy.alive {
                scene.set_node_pose(
                    &enemy.node_name,
                    Vec3::new(0.0, -40.0, 0.0),
                    Quat::IDENTITY,
                    Vec3::splat(0.001),
                );
                continue;
            }
            let locked_pulse = if self.locked_target == Some(LockTarget::Enemy(idx)) {
                1.08 + (self.time_elapsed * 6.0).sin() * 0.04
            } else {
                1.0
            };
            let pulse = if enemy.hit_flash > 0.0 { 1.15 } else { locked_pulse };
            scene.set_node_pose(
                &enemy.node_name,
                enemy.pos,
                Quat::from_rotation_y(enemy.yaw),
                Vec3::splat(pulse),
            );
            if enemy.is_boss && enemy.windup_timer > 0.0 {
                show_ring = true;
                let grow = (1.0 - (enemy.windup_timer / 0.85)).clamp(0.15, 1.0);
                scene.set_node_pose(
                    &self.manifest.telegraph_node,
                    enemy.pos + Vec3::Y * 0.25,
                    Quat::IDENTITY,
                    Vec3::new(grow * 5.2, 1.0, grow * 5.2),
                );
            }
        }
        if !show_ring {
            scene.set_node_pose(
                &self.manifest.telegraph_node,
                Vec3::new(0.0, -40.0, 0.0),
                Quat::IDENTITY,
                Vec3::splat(0.001),
            );
        }

        // Neutral creatures
        for n in &self.neutrals {
            scene.set_node_pose(
                &n.node_name,
                n.pos,
                Quat::from_rotation_y(n.yaw),
                Vec3::ONE,
            );
        }

        // Practice targets (ground + sky targets with hit flash, lock pulse & recoil tilt)
        for (idx, trg) in self.targets.iter().enumerate() {
            if trg.respawn_timer > 0.0 {
                scene.set_node_pose(
                    &trg.node_name,
                    Vec3::new(0.0, -40.0, 0.0),
                    Quat::IDENTITY,
                    Vec3::splat(0.001),
                );
                continue;
            }
            let locked_pulse = if self.locked_target == Some(LockTarget::Target(idx)) {
                1.06 + (self.time_elapsed * 6.0).sin() * 0.04
            } else {
                1.0
            };
            let pulse = if trg.hit_flash > 0.0 { 1.12 } else { locked_pulse };
            let to_hero = Vec2::new(self.hero_pos.x - trg.pos.x, self.hero_pos.z - trg.pos.z);
            let yaw = if to_hero.length_squared() > 0.04 {
                (-to_hero.x).atan2(-to_hero.y)
            } else {
                0.0
            };
            let tilt = (trg.recoil_timer / 0.35).clamp(0.0, 1.0) * 0.38;
            let spin = if trg.airborne { self.time_elapsed * 0.9 } else { yaw };
            scene.set_node_pose(
                &trg.node_name,
                trg.pos,
                Quat::from_rotation_y(spin) * Quat::from_rotation_x(tilt),
                Vec3::splat(pulse),
            );
        }

        // Spirit Lotus pickups
        for lotus in &self.lotuses {
            if lotus.cooldown <= 0.0 {
                scene.set_node_pose(
                    &lotus.node_name,
                    lotus.pos,
                    Quat::from_rotation_y(self.time_elapsed * 1.8),
                    Vec3::ONE,
                );
            } else {
                scene.set_node_pose(
                    &lotus.node_name,
                    Vec3::new(0.0, -40.0, 0.0),
                    Quat::IDENTITY,
                    Vec3::splat(0.001),
                );
            }
        }
    }

    pub fn view_action<'a>(
        &'a self,
        fps_smooth: f32,
        toast: Option<&(String, f32)>,
        _win_w: f32,
        _win_h: f32,
    ) -> SurfaceElement<'a, String> {
        let jade = Color::from_rgb8(82, 238, 198);
        let gold = Color::from_rgb8(255, 214, 92);
        let crimson = Color::from_rgb8(255, 92, 92);
        let sky = Color::from_rgb8(116, 206, 255);
        let slate = Color::from_rgb8(184, 204, 224);

        let alive_minions = self.enemies.iter().filter(|e| !e.is_boss && e.alive).count();
        let ready_targets = self.targets.iter().filter(|t| t.respawn_timer <= 0.0).count();
        let total_targets = self.targets.len();
        let realm_label = format!(
            "{}. {} [{}]",
            self.stage_index + 1,
            self.stage_name.to_uppercase(),
            self.stage_difficulty.to_uppercase()
        );
        let flight_state = if self.flying {
            format!("SWORD FLIGHT · ALT {:.1}m", self.hero_pos.y)
        } else if !self.grounded {
            format!("AERIAL · ALT {:.1}m", self.hero_pos.y)
        } else {
            format!("OTS ACTION · SENS {:.2}x", self.mouse_sens)
        };
        let status_label = if self.manifest.sandbox_mode {
            format!("TARGETS HIT {} · READY {ready_targets}/{total_targets}", self.target_hits)
        } else {
            format!("SPIRITS LEFT {alive_minions}")
        };
        let top_left = container(
            column![
                text(realm_label).size(13).color(jade),
                row![
                    text(format!("SCORE {:05}", self.score)).size(18).color(gold),
                    text(status_label)
                        .size(14)
                        .color(if self.manifest.sandbox_mode || alive_minions == 0 { jade } else { sky }),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
                if self.combo_count > 1 {
                    text(format!("{}x SWORD COMBO! · {flight_state}", self.combo_count)).size(13).color(gold)
                } else {
                    text(flight_state).size(12).color(if self.flying { sky } else { slate })
                },
            ]
            .spacing(3),
        )
        .padding([8, 14])
        .style(move |_| hud_panel_style(jade));

        // Top-center Boss bar or Peaceful Sanctuary Banner
        let boss_bar: SurfaceElement<'a, String> = if self.manifest.sandbox_mode {
            container(
                column![
                    text("CLOUD SANCTUARY — FREE PRACTICE (NO ENEMIES)")
                        .size(13)
                        .color(jade),
                    text("[F2] Emerald Peaks · [F3] Lotus Temple · [F4] Demon Spire · [N] Enter Combat")
                        .size(11)
                        .color(gold),
                ]
                .spacing(3)
                .align_x(Alignment::Center),
            )
            .padding([7, 16])
            .style(move |_| hud_panel_style(jade))
            .into()
        } else if let Some(boss) = self.boss() {
            let pct = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
            let bar_w = 340.0_f32;
            let fill_w = pct * bar_w;
            let warn = if boss.windup_timer > 0.0 {
                "! TELEGRAPHING CRIMSON NOVA — PRESS [Q] DASH !"
            } else if boss.boss_aerial_announced && boss.alive {
                "AERIAL PHASE — AIM UP OR FLY [F]!"
            } else {
                ""
            };
            container(
                column![
                    row![
                        text(self.manifest.boss_name.clone()).size(13).color(crimson),
                        Space::new().width(Length::Fill),
                        text(format!("{:.0} / {:.0}", boss.hp, boss.max_hp)).size(12).color(Color::WHITE),
                    ]
                    .width(bar_w),
                    container(row![
                        container(Space::new().width(fill_w).height(9.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(if boss.windup_timer > 0.0 {
                                    gold
                                } else {
                                    crimson
                                })),
                                border: Border { radius: 4.5.into(), ..Default::default() },
                                ..Default::default()
                            }
                        }),
                        Space::new().width(Length::Fill),
                    ])
                    .width(bar_w)
                    .height(9.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(28, 18, 24, 0.92))),
                        border: Border { radius: 4.5.into(), ..Default::default() },
                        ..Default::default()
                    }),
                    if !warn.is_empty() {
                        text(warn).size(12).color(gold)
                    } else {
                        text("").size(1)
                    },
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .padding([8, 14])
            .style(move |_| hud_panel_style(crimson))
            .into()
        } else {
            Space::new().width(0).into()
        };

        // Top-right: Time, FPS, Minimap
        let map_w = 104.0_f32;
        let map_h = 96.0_f32;
        let mut pins: Vec<SurfaceElement<'a, String>> = vec![container(Space::new().width(map_w).height(map_h))
            .style(|_| iced::widget::container::Style {
                background: Some(Background::Color(Color::from_rgba8(8, 16, 22, 0.78))),
                border: Border {
                    color: Color::from_rgba8(82, 238, 198, 0.45),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
            .into()];
        for &(pos, is_boss) in &self.enemies_2d {
            let dot_sz = if is_boss { 8.0 } else { 6.0 };
            let col = if is_boss { crimson } else { gold };
            pins.push(
                container(container(Space::new().width(dot_sz).height(dot_sz)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(col)),
                        border: Border { radius: (dot_sz * 0.5).into(), ..Default::default() },
                        ..Default::default()
                    }
                }))
                .width(map_w)
                .height(map_h)
                .padding(iced::Padding {
                    top: (pos[1] * map_h - dot_sz * 0.5).max(0.0),
                    left: (pos[0] * map_w - dot_sz * 0.5).max(0.0),
                    right: 0.0,
                    bottom: 0.0,
                })
                .into(),
            );
        }
        for &pos in &self.neutrals_2d {
            let dot_sz = 5.0_f32;
            let col = Color::from_rgb8(218, 250, 245);
            pins.push(
                container(container(Space::new().width(dot_sz).height(dot_sz)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(col)),
                        border: Border { radius: 2.5.into(), ..Default::default() },
                        ..Default::default()
                    }
                }))
                .width(map_w)
                .height(map_h)
                .padding(iced::Padding {
                    top: (pos[1] * map_h - dot_sz * 0.5).max(0.0),
                    left: (pos[0] * map_w - dot_sz * 0.5).max(0.0),
                    right: 0.0,
                    bottom: 0.0,
                })
                .into(),
            );
        }
        for &(pos, airborne) in &self.targets_2d {
            let dot_sz = 6.0_f32;
            let col = if airborne { sky } else { gold };
            pins.push(
                container(container(Space::new().width(dot_sz).height(dot_sz)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(col)),
                        border: Border { radius: 3.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                }))
                .width(map_w)
                .height(map_h)
                .padding(iced::Padding {
                    top: (pos[1] * map_h - dot_sz * 0.5).max(0.0),
                    left: (pos[0] * map_w - dot_sz * 0.5).max(0.0),
                    right: 0.0,
                    bottom: 0.0,
                })
                .into(),
            );
        }
        pins.push(
            container(container(Space::new().width(8.0).height(8.0)).style(move |_| {
                iced::widget::container::Style {
                    background: Some(Background::Color(jade)),
                    border: Border {
                        color: Color::WHITE,
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }
            }))
            .width(map_w)
            .height(map_h)
            .padding(iced::Padding {
                top: (self.hero_2d[1] * map_h - 4.0).max(0.0),
                left: (self.hero_2d[0] * map_w - 4.0).max(0.0),
                right: 0.0,
                bottom: 0.0,
            })
            .into(),
        );
        let top_right = container(
            column![
                row![
                    text(format!("TIME {:05.1}s", self.time_elapsed)).size(14).color(Color::WHITE),
                    text(format!("{:02.0} FPS", fps_smooth.clamp(1.0, 240.0))).size(12).color(jade),
                ]
                .spacing(10),
                stack(pins).width(map_w).height(map_h),
            ]
            .spacing(6)
            .align_x(Alignment::End),
        )
        .padding([8, 12])
        .style(move |_| hud_panel_style(jade));

        let top_bar = row![
            top_left,
            Space::new().width(Length::Fill),
            boss_bar,
            Space::new().width(Length::Fill),
            top_right,
        ]
        .align_y(Alignment::Start)
        .width(Length::Fill);

        // Center Victory / Defeat / OTS Aim Reticle & Lock-On Badge
        let center_overlay: SurfaceElement<'a, String> = if self.victory || self.defeated {
            let title = if self.victory {
                "VICTORY — REALM ASCENDED!"
            } else {
                "CULTIVATOR FALLEN"
            };
            let accent = if self.victory { gold } else { crimson };
            container(
                container(
                    column![
                        text(title).size(30).color(accent),
                        text(format!(
                            "TIME {:.2}s   ·   SCORE {}   ·   SPIRITS PURGED {}",
                            self.time_elapsed, self.score, self.kills
                        ))
                        .size(16)
                        .color(jade),
                        text(if self.victory && self.stage_index + 1 < self.stage_count {
                            "Press [N] Next Realm   |   [R] Play Again   |   [ESC] Quit"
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
        } else {
            let ret_col = if self.locked_target.is_some() {
                gold
            } else if self.ots_aiming {
                jade
            } else {
                Color::from_rgba8(220, 248, 240, 0.85)
            };
            let lock_tag = if let Some(target) = self.locked_target {
                if let Some((_, name, hp)) = self.lock_target_info(target) {
                    format!("LOCK: {name} ({hp:.0} HP)")
                } else {
                    String::new()
                }
            } else if self.ots_aiming {
                format!("OTS AIM [{}]", self.selected_spell.name())
            } else {
                String::new()
            };
            let ret_gap = if self.ots_aiming { 4.0 } else { 7.0 };
            let reticle = column![
                container(Space::new().width(2.0).height(6.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(ret_col)),
                        ..Default::default()
                    }
                }),
                row![
                    container(Space::new().width(6.0).height(2.0)).style(move |_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(ret_col)),
                            ..Default::default()
                        }
                    }),
                    Space::new().width(ret_gap * 2.0),
                    container(Space::new().width(6.0).height(2.0)).style(move |_| {
                        iced::widget::container::Style {
                            background: Some(Background::Color(ret_col)),
                            ..Default::default()
                        }
                    }),
                ]
                .align_y(Alignment::Center),
                container(Space::new().width(2.0).height(6.0)).style(move |_| {
                    iced::widget::container::Style {
                        background: Some(Background::Color(ret_col)),
                        ..Default::default()
                    }
                }),
                if !lock_tag.is_empty() {
                    container(text(lock_tag).size(11).color(ret_col))
                        .padding([2, 8])
                        .style(move |_| hud_panel_style(ret_col))
                        .into()
                } else {
                    SurfaceElement::from(Space::new().height(0))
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
                    text("CLICK VIEW TO LOCK OTS MOUSE AIM  |  ESC: RELEASE/QUIT  |  ARROWS: LOOK BACKUP  |  [ / ]: SENS")
                        .size(12)
                        .color(gold),
                )
                .padding([6, 12])
                .style(move |_| hud_panel_style(Color::from_rgba8(255, 214, 92, 0.72)))
                .into()
            } else {
                Space::new().height(0).into()
            };

            stack![
                container(toast_banner)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([10, 0])
                    .align_x(Alignment::Center)
                    .align_y(iced::alignment::Vertical::Top),
                container(reticle)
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

        // Bottom-left Vitals + Controls
        let bar_w = 158.0_f32;
        let hp_fill = ((self.hp / self.max_hp) * bar_w).clamp(0.0, bar_w);
        let qi_fill = ((self.qi / self.max_qi) * bar_w).clamp(0.0, bar_w);
        let vitals = container(
            column![
                row![
                    text(format!("HP {:03.0}", self.hp)).size(14).color(jade).width(58),
                    container(row![
                        container(Space::new().width(hp_fill).height(8.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(if self.hp < 35.0 { crimson } else { jade })),
                                border: Border { radius: 4.0.into(), ..Default::default() },
                                ..Default::default()
                            }
                        }),
                        Space::new().width(Length::Fill),
                    ])
                    .width(bar_w)
                    .height(8.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(20, 32, 34, 0.92))),
                        border: Border { radius: 4.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(format!("QI {:03.0}", self.qi)).size(13).color(sky).width(58),
                    container(row![
                        container(Space::new().width(qi_fill).height(7.0)).style(move |_| {
                            iced::widget::container::Style {
                                background: Some(Background::Color(sky)),
                                border: Border { radius: 3.5.into(), ..Default::default() },
                                ..Default::default()
                            }
                        }),
                        Space::new().width(Length::Fill),
                    ])
                    .width(bar_w)
                    .height(7.0)
                    .style(|_| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgba8(20, 32, 44, 0.92))),
                        border: Border { radius: 3.5.into(), ..Default::default() },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text("[WASD] Move · [SPACE/C] Jump/Flight Alt · [F] Sword Flight · [LMB] Slash · [RMB] Aim · [E] Cast · [Q] Evade · [TAB] Lock · [F1-F4] Realms")
                    .size(10)
                    .color(slate),
            ]
            .spacing(5),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(jade));

        // Bottom-right OTS Spells & Flight Pills
        let qi_ready = self.qi >= self.selected_spell.qi_cost() && self.qi_cd <= 0.0;
        let dash_ready = self.dash_cd <= 0.0;
        let skills = container(
            column![
                row![
                    text("[1] BOLT")
                        .size(11)
                        .color(if matches!(self.selected_spell, ActionSpellKind::QiBolt) { gold } else { slate }),
                    text("[2] BARRAGE")
                        .size(11)
                        .color(if matches!(self.selected_spell, ActionSpellKind::HomingBarrage) { gold } else { slate }),
                    text("[3] LANCE")
                        .size(11)
                        .color(if matches!(self.selected_spell, ActionSpellKind::SkybreakerLance) { gold } else { slate }),
                ]
                .spacing(12),
                row![
                    text(if self.flying { "[F] FLYING" } else { "[F] FLIGHT" })
                        .size(12)
                        .color(if self.flying { sky } else { jade }),
                    text(if qi_ready { "[E/RMB] SPELL" } else { "[E] CHARGING" })
                        .size(12)
                        .color(if qi_ready { gold } else { slate }),
                    text(if dash_ready { "[Q] EVADE" } else { "[Q] CD" })
                        .size(12)
                        .color(if dash_ready { jade } else { slate }),
                ]
                .spacing(12),
            ]
            .spacing(4)
            .align_x(Alignment::End),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(sky));

        let bottom_bar = row![vitals, Space::new().width(Length::Fill), skills]
            .align_y(Alignment::End)
            .width(Length::Fill);

        container(
            column![top_bar, center_overlay, bottom_bar]
                .spacing(4)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

/// Pure keyboard/mouse OTS 3D Action RPG autopilot for closed-loop F3 victory verification.
#[allow(clippy::type_complexity)]
pub(super) fn action_autopilot_step(
    act: &ActionHudState,
    cam: &Camera3d,
    look_sensitivity: f32,
    dt: f32,
) -> (
    f32,
    f32,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
    Option<ActionSpellKind>,
    CameraControlInput,
) {
    if act.victory || act.defeated {
        return (
            0.0,
            0.0,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
            CameraControlInput::default(),
        );
    }

    // Urgent nova / dive dodge check
    let danger = act
        .boss()
        .is_some_and(|b| b.alive && b.windup_timer > 0.0 && b.windup_timer < 0.42 && (b.pos - act.hero_pos).length() < 6.0);
    if danger && act.dash_cd <= 0.0 {
        return (
            -1.0,
            1.0,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            true,
            false,
            false,
            None,
            CameraControlInput::default(),
        );
    }

    let mut goal: Option<(Vec3, bool, bool)> = None;
    if act.hp < 55.0 {
        if let Some(l) = act.lotuses.iter().find(|l| l.cooldown <= 0.0) {
            goal = Some((l.pos, false, false));
        }
    }
    if goal.is_none() && act.manifest.sandbox_mode {
        let mut best_d2 = f32::MAX;
        let prefer_sky = act.aerial_hits == 0;
        for trg in &act.targets {
            if trg.respawn_timer > 0.0 {
                continue;
            }
            if prefer_sky && !trg.airborne && act.targets.iter().any(|t| t.airborne && t.respawn_timer <= 0.0) {
                continue;
            }
            let d2 = (trg.pos - act.hero_pos).length_squared();
            if d2 < best_d2 {
                best_d2 = d2;
                goal = Some((trg.pos + Vec3::Y * 0.9, false, trg.airborne));
            }
        }
    }
    if goal.is_none() {
        let mut best_d2 = f32::MAX;
        for enemy in &act.enemies {
            if !enemy.alive {
                continue;
            }
            let d2 = (enemy.pos - act.hero_pos).length_squared();
            if d2 < best_d2 {
                best_d2 = d2;
                goal = Some((enemy.pos + Vec3::Y * if enemy.is_boss { 1.2 } else { 0.8 }, enemy.is_boss, !enemy.grounded));
            }
        }
    }

    let Some((target_pos, is_boss, target_airborne)) = goal else {
        return (
            0.0,
            0.0,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
            CameraControlInput::default(),
        );
    };

    let to = target_pos - act.hero_pos;
    let flat = Vec2::new(to.x, to.z);
    let dist_xz = flat.length();
    let dist3 = to.length();

    // Rotate OTS camera in full 3D (both Yaw & Pitch!) toward target
    let to_aim = target_pos - cam.eye;
    let aim_dir = to_aim.normalize_or_zero();
    let cur_fwd = (cam.target - cam.eye).normalize_or_zero();
    let desired_yaw = (-aim_dir.x).atan2(-aim_dir.z);
    let cur_yaw = (-cur_fwd.x).atan2(-cur_fwd.z);
    let yaw_err = (desired_yaw - cur_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    let desired_pitch = aim_dir.y.clamp(-0.96, 0.96).asin();
    let cur_pitch = cur_fwd.y.clamp(-0.96, 0.96).asin();
    let pitch_err = desired_pitch - cur_pitch;

    let sens = look_sensitivity.max(0.0005);
    let max_turn = 4.2 * dt;
    let look_x = -(yaw_err.clamp(-max_turn, max_turn)) / sens;
    let look_y = -(pitch_err.clamp(-max_turn, max_turn)) / sens;

    let cam_in = CameraControlInput {
        look: Vec2::new(look_x, look_y),
        pointer_locked: true,
        ..Default::default()
    };

    // Engage Sword Flight when chasing high-flying enemies / Phase-2 Aerial Boss!
    let want_air_duel = target_airborne && target_pos.y > act.hero_pos.y + 2.2;
    let toggle_flight = (!act.flying && (want_air_duel || (act.time_elapsed > 1.0 && act.flight_frames == 0)))
        || (act.flying && !target_airborne && target_pos.y + 1.8 < act.hero_pos.y && dist3 < 5.0);

    let toggle_lock = act.locked_target.is_none() && act.time_elapsed > 0.3;

    let switch_spell = if target_airborne && act.qi >= ActionSpellKind::SkybreakerLance.qi_cost() {
        (act.selected_spell != ActionSpellKind::SkybreakerLance).then_some(ActionSpellKind::SkybreakerLance)
    } else if act.qi >= ActionSpellKind::HomingBarrage.qi_cost() && !target_airborne {
        (act.selected_spell != ActionSpellKind::HomingBarrage).then_some(ActionSpellKind::HomingBarrage)
    } else {
        (act.selected_spell != ActionSpellKind::QiBolt).then_some(ActionSpellKind::QiBolt)
    };

    let combat_range = if is_boss { 4.4 } else { 3.8 };
    let forward = if dist3 > combat_range { 1.0 } else { 0.0 };
    let strafe = if dist3 <= combat_range {
        if ((act.time_elapsed * 1.4) as u32) % 2 == 0 {
            0.7
        } else {
            -0.7
        }
    } else {
        0.0
    };
    let jump_held = if act.flying {
        target_pos.y > act.hero_pos.y + 0.6
    } else {
        !act.grounded && (danger || dist_xz > 8.0)
    };
    let descend_held = act.flying && target_pos.y < act.hero_pos.y - 1.2;
    let jump_just = danger && act.grounded;
    let melee = dist3 <= (if is_boss { 5.4 } else { 4.8 }) && act.attack_cd <= 0.0;
    let aim_angle = cur_fwd.dot(aim_dir).clamp(-1.0, 1.0).acos();
    let cast_spell = act.qi >= act.selected_spell.qi_cost()
        && act.qi_cd <= 0.0
        && dist3 <= 36.0
        && (aim_angle < 0.35 || act.locked_target.is_some());
    let ots_aim = cast_spell || (target_airborne && dist3 > 7.0);

    (
        forward,
        strafe,
        true,
        jump_held,
        jump_just,
        descend_held,
        ots_aim,
        melee,
        cast_spell,
        false,
        toggle_flight,
        toggle_lock,
        switch_spell,
        cam_in,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::render3d::Projection;

    #[test]
    fn action_manifest_and_3d_enemy_archetypes_spawn() {
        let state = ActionHudState::from_manifest(None);
        assert_eq!(state.enemies.len(), 4);
        assert_eq!(state.enemies.iter().filter(|e| e.is_boss).count(), 1);
        assert_eq!(
            state.enemies.iter().filter(|e| matches!(e.archetype, EnemyArchetype::AerialWisp)).count(),
            2
        );
        assert!(!state.victory);
    }

    #[test]
    fn action_omnidirectional_spell_fires_upward_at_aerial_target() {
        let mut state = ActionHudState::from_manifest(None);
        let mut audio = None;
        state.enemies[0].pos = Vec3::new(0.0, 10.0, 2.0);
        let cam = Camera3d {
            eye: Vec3::new(0.8, 3.8, 12.0),
            target: state.enemies[0].pos + Vec3::Y * 0.8,
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        assert!(state.cast_spell(&cam, &mut audio).is_some());
        assert_eq!(state.active_spells.len(), 1);
        assert!(state.active_spells[0].dir.y > 0.35, "expected upward 3D spell dir, got {:?}", state.active_spells[0].dir);
        assert_eq!(state.spells_cast, 1);
    }

    #[test]
    fn action_sword_flight_and_ots_camera_params_work() {
        let mut state = ActionHudState::from_manifest(None);
        let mut audio = None;
        assert!(state.toggle_flight(&mut audio).is_some());
        assert!(state.flying);
        state.ots_aiming = true;
        let (off, dist, fov, clearance) = state.camera_ots_params();
        assert!(off.x > 0.7 && dist < 3.5 && fov == Some(45.0) && clearance > 0.5);
    }

    #[test]
    fn action_combo_spell_and_victory_trigger() {
        let mut state = ActionHudState::from_manifest(None);
        let mut audio = None;
        for i in 0..3 {
            state.enemies[i].alive = false;
        }
        state.hero_pos = state.enemies[3].pos + Vec3::new(0.0, 0.0, 2.5);
        state.hero_yaw = 0.0;
        let cam = Camera3d {
            eye: state.hero_pos + Vec3::new(0.8, 1.8, 4.5),
            target: state.enemies[3].pos + Vec3::Y * 0.8,
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        let start_hp = state.enemies[3].hp;
        let _ = state.melee_attack(&cam, &mut audio);
        assert!(state.enemies[3].hp < start_hp);
        assert!(state.cast_spell(&cam, &mut audio).is_some());

        // Finishing blow marks boss_defeated + victory
        state.enemies[3].hp = 10.0;
        state.attack_cd = 0.0;
        let res = state.melee_attack(&cam, &mut audio);
        assert!(res.is_some());
        assert!(state.boss_defeated);
        assert!(state.victory);
    }

    #[test]
    fn action_autopilot_closes_aims_3d_and_dodges_nova() {
        let mut state = ActionHudState::from_manifest(None);
        let cam = Camera3d {
            eye: Vec3::new(0.8, 4.8, 20.0),
            target: state.hero_pos + Vec3::Y * 1.4,
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        let (fwd, _, _, _, _, _, _, _, _, dash, _, _, _, _) =
            action_autopilot_step(&state, &cam, 0.0025, 1.0 / 60.0);
        assert!(fwd > 0.5);
        assert!(!dash);

        // Put boss nova danger right in front of hero
        state.hero_pos = state.enemies[3].pos + Vec3::new(0.0, 0.0, 3.0);
        state.enemies[3].windup_timer = 0.25;
        let (_, _, _, _, _, _, _, _, _, dodge, _, _, _, _) =
            action_autopilot_step(&state, &cam, 0.0025, 1.0 / 60.0);
        assert!(dodge);
    }

    #[test]
    fn action_sandbox_spawns_neutrals_and_targets_with_no_enemies() {
        let mf = ActionManifest {
            sandbox_mode: true,
            neutral_nodes: vec!["deer_1".into(), "deer_2".into(), "deer_3".into()],
            neutral_positions: vec![[-11.0, 2.6, 7.0], [11.5, 2.6, 4.5], [-5.0, 2.6, -11.0]],
            target_nodes: vec![
                "target_ground_1".into(),
                "target_ground_2".into(),
                "target_sky_1".into(),
                "target_sky_2".into(),
            ],
            target_positions: vec![
                [-7.5, 2.6, 5.5],
                [7.5, 2.6, 5.5],
                [-8.5, 7.2, -3.0],
                [0.0, 9.6, -6.5],
            ],
            ..Default::default()
        };
        let mut state = ActionHudState::from_manifest(Some(&mf));
        assert!(state.enemies.is_empty(), "sandbox mode must have zero enemies");
        assert_eq!(state.neutrals.len(), 3);
        assert_eq!(state.targets.len(), 4);
        assert_eq!(state.targets.iter().filter(|t| t.airborne).count(), 2);

        // Hero cannot take damage in sandbox mode
        let mut audio = None;
        state.apply_hero_damage(50.0, &mut audio);
        assert_eq!(state.hp, 100.0);
        assert!(!state.defeated);
    }

    #[test]
    fn action_sandbox_target_hit_recoil_respawn_and_lockon() {
        let mf = ActionManifest {
            sandbox_mode: true,
            target_nodes: vec!["target_sky_1".into()],
            target_positions: vec![[0.0, 7.0, 6.0]],
            ..Default::default()
        };
        let mut state = ActionHudState::from_manifest(Some(&mf));
        let mut audio = None;
        let cam = Camera3d {
            eye: Vec3::new(0.8, 3.8, 15.0),
            target: state.targets[0].pos + Vec3::Y * 0.9,
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        assert!(state.toggle_lock_on(&cam, &mut audio).is_some());
        assert_eq!(state.locked_target, Some(LockTarget::Target(0)));

        // Shatter the target via SkybreakerLance + spell follow-up
        let hit_msg = state.hit_practice_target(0, 120.0, true, true);
        assert!(hit_msg.is_some());
        assert_eq!(state.target_hits, 1);
        assert!(state.targets[0].respawn_timer > 2.5);
        assert_eq!(state.locked_target, None);
        assert!(!state.victory);
    }
}
