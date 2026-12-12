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
    PulseRifle,
    IonRailgun,
}

impl FpsWeaponKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::PulseRifle => "PULSE-X7",
            Self::IonRailgun => "RAIL-9",
        }
    }

    pub fn mag_size(self) -> u32 {
        match self {
            Self::PulseRifle => 24,
            Self::IonRailgun => 4,
        }
    }

    pub fn cooldown(self) -> f32 {
        match self {
            Self::PulseRifle => 0.11,
            Self::IonRailgun => 0.50,
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::PulseRifle => 28.0,
            Self::IonRailgun => 92.0,
        }
    }

    pub fn crit_damage(self) -> f32 {
        match self {
            Self::PulseRifle => 52.0,
            Self::IonRailgun => 145.0,
        }
    }

    pub fn reload_seconds(self) -> f32 {
        match self {
            Self::PulseRifle => 1.05,
            Self::IonRailgun => 1.35,
        }
    }

    pub fn equip_msg(self) -> &'static str {
        match self {
            Self::PulseRifle => "WeaponPulse",
            Self::IonRailgun => "WeaponRail",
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
    pub kill_msg: String,
    pub hp: f32,
    pub alive: bool,
    pub is_boss: bool,
    pub fire_timer: f32,
    pub last_pos: Vec3,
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
    pub weapon: FpsWeaponKind,
    pub ammo: [u32; 2],
    pub fire_cooldown: f32,
    pub reload_timer: f32,
    pub cross_spread: f32,
    pub hitmarker_timer: f32,
    pub hitmarker_kind: HitmarkerKind,
    pub kills: u32,
    pub headshots: u32,
    pub shots_fired: u32,
    pub shots_hit: u32,
    pub score: u64,
    pub time_elapsed: f32,
    pub victory: bool,
    pub defeated: bool,
    pub bots: Vec<FpsBotState>,
    pub player_pos: Vec3,
    pub player_yaw: f32,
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
            shield: 50.0,
            max_shield: 50.0,
            no_damage_timer: 0.0,
            damage_flash_timer: 0.0,
            weapon: FpsWeaponKind::PulseRifle,
            ammo: [
                FpsWeaponKind::PulseRifle.mag_size(),
                FpsWeaponKind::IonRailgun.mag_size(),
            ],
            fire_cooldown: 0.0,
            reload_timer: 0.0,
            cross_spread: 0.0,
            hitmarker_timer: 0.0,
            hitmarker_kind: HitmarkerKind::Hit,
            kills: 0,
            headshots: 0,
            shots_fired: 0,
            shots_hit: 0,
            score: 0,
            time_elapsed: 0.0,
            victory: false,
            defeated: false,
            bots: Vec::new(),
            player_pos: spawn,
            player_yaw: 0.0,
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
        self.weapon = FpsWeaponKind::PulseRifle;
        self.ammo = [
            FpsWeaponKind::PulseRifle.mag_size(),
            FpsWeaponKind::IonRailgun.mag_size(),
        ];
        self.fire_cooldown = 0.0;
        self.reload_timer = 0.0;
        self.cross_spread = 0.0;
        self.hitmarker_timer = 0.0;
        self.kills = 0;
        self.headshots = 0;
        self.shots_fired = 0;
        self.shots_hit = 0;
        self.score = 0;
        self.time_elapsed = 0.0;
        self.victory = false;
        self.defeated = false;
        self.player_pos = Vec3::from_array(self.manifest.spawn_position);
        self.player_yaw = 0.0;
        self.medkit_cooldown = 0.0;
        self.shield_cooldown = 0.0;
        self.event_cursor = 0;
        self.auto_strafe_timer = 0.0;
        self.auto_jump_timer = 0.0;
        self.spawn_wave_bots(1);
    }

    fn spawn_wave_bots(&mut self, wave: u32) {
        self.bots.clear();
        let base_hp = 75.0 + (wave.saturating_sub(1) as f32) * 18.0;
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
            self.bots.push(FpsBotState {
                node_name: node,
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
        match self.weapon {
            FpsWeaponKind::PulseRifle => 0,
            FpsWeaponKind::IonRailgun => 1,
        }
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
        self.weapon = weapon;
        self.reload_timer = 0.0;
        self.fire_cooldown = 0.14;
        let _ = scene.send(runtime, weapon.equip_msg());
        if let Some(a) = audio {
            a.play_reload();
        }
        Some(weapon.name())
    }

    pub fn start_reload(&mut self, audio: &mut Option<SceneAudio>) -> bool {
        if self.victory || self.defeated || self.reload_timer > 0.0 {
            return false;
        }
        let idx = self.weapon_index();
        if self.ammo[idx] >= self.weapon.mag_size() {
            return false;
        }
        self.reload_timer = self.weapon.reload_seconds();
        if let Some(a) = audio {
            a.play_reload();
        }
        true
    }

    pub fn fire_center(
        &mut self,
        scene: &mut LightingEnvSession,
        runtime: &mut SurfaceRuntime,
        audio: &mut Option<SceneAudio>,
        screen_center: Vec2,
        scale_factor: f32,
    ) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.fire_cooldown > 0.0 || self.reload_timer > 0.0 {
            return None;
        }
        let idx = self.weapon_index();
        if self.ammo[idx] == 0 {
            let _ = self.start_reload(audio);
            return Some(("RELOADING...".into(), 0.9));
        }
        self.ammo[idx] -= 1;
        self.fire_cooldown = self.weapon.cooldown();
        self.cross_spread = (self.cross_spread + 0.45).min(1.0);
        self.shots_fired += 1;

        if let Some(a) = audio {
            a.fire(matches!(self.weapon, FpsWeaponKind::IonRailgun));
        }

        let mut toast = None;
        if let Ok(hit) = scene.pointer_event(runtime, PointerPhase3d::Down, screen_center, scale_factor) {
            if hit.hit {
                toast = self.apply_damage_to_node(
                    &hit.node_id,
                    Vec3::from_array(hit.point),
                    self.weapon.damage(),
                    self.weapon.crit_damage(),
                    false,
                    scene,
                    runtime,
                    audio,
                );
            }
        }
        if self.ammo[idx] == 0 {
            let _ = self.start_reload(audio);
        }
        toast
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_damage_to_node(
        &mut self,
        node_id: &str,
        hit_point: Vec3,
        base_dmg: f32,
        crit_dmg: f32,
        force_splash: bool,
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
        self.shots_hit += 1;
        let is_crit = hit_point.y - self.bots[i].last_pos.y > 0.32;
        let dmg = if is_crit { crit_dmg } else { base_dmg };
        self.bots[i].hp = (self.bots[i].hp - dmg).max(0.0);
        let killed = self.bots[i].hp <= 0.0;
        self.hitmarker_timer = 0.22;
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
            let was_boss = self.bots[i].is_boss;
            self.bots[i].alive = false;
            self.kills += 1;
            let _ = scene.send(runtime, &kill_msg);
            if let Some(msg) = self.advance_wave_if_cleared(scene, runtime, audio) {
                return Some(msg);
            }
            return Some((
                if was_boss {
                    "JUGGERNAUT ELIMINATED! +350".into()
                } else if is_crit {
                    "HEADSHOT KILL! +350".into()
                } else {
                    "HOSTILE ELIMINATED +250".into()
                },
                1.2,
            ));
        }
        None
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
            self.shield = (self.shield + 20.0).min(self.max_shield);
            self.spawn_wave_bots(self.wave);
            let _ = scene.send(runtime, &self.manifest.respawn_wave_msg);
            if let Some(a) = audio {
                a.play_pickup();
            }
            Some((
                format!("WAVE {}/{} — HOSTILES INBOUND!", self.wave, self.total_waves),
                2.0,
            ))
        } else {
            self.victory = true;
            if let Some(a) = audio {
                a.play_victory();
            }
            Some(("SECTOR SECURED — VICTORY!".into(), 4.0))
        }
    }

    fn next_rand(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng_state >> 32) as u32) as f32 / (u32::MAX as f32)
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
            return None;
        }
        let mut toast = None;
        self.time_elapsed += dt;
        self.fire_cooldown = (self.fire_cooldown - dt).max(0.0);
        self.cross_spread = (self.cross_spread - 2.6 * dt).max(0.0);
        self.hitmarker_timer = (self.hitmarker_timer - dt).max(0.0);
        self.damage_flash_timer = (self.damage_flash_timer - dt).max(0.0);
        self.medkit_cooldown = (self.medkit_cooldown - dt).max(0.0);
        self.shield_cooldown = (self.shield_cooldown - dt).max(0.0);
        self.no_damage_timer += dt;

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
        self.player_yaw = (-fwd.x).atan2(-fwd.z);
        self.player_2d = self.norm_2d(eye);

        // Pickups (Medkit & Shield Cell)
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
                self.shield = (self.shield + 40.0).min(self.max_shield);
                self.shield_cooldown = 12.0;
                if let Some(a) = audio {
                    a.play_pickup();
                }
                toast = Some(("SHIELD CELL +40".into(), 1.1));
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
                    // External Wave 2 Hit/Kill (e.g., 3 hits in main.at) eliminated this bot
                    self.bots[idx].hp = 0.0;
                    self.bots[idx].alive = false;
                    self.kills += 1;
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
                        // Active movement & cover dodging strongly lowers hit chance
                        let base_acc = if is_boss { 0.48 } else { 0.34 };
                        let hit_chance = if player_moving {
                            base_acc * 0.52
                        } else {
                            base_acc
                        };
                        if self.next_rand() < hit_chance {
                            let dmg = if is_boss { 12.0 } else { 7.0 };
                            self.apply_player_damage(dmg, audio);
                            if self.defeated {
                                toast = Some(("SYSTEM CRITICAL — DEFEATED".into(), 4.0));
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

    fn apply_player_damage(&mut self, mut dmg: f32, audio: &mut Option<SceneAudio>) {
        self.no_damage_timer = 0.0;
        self.damage_flash_timer = 0.35;
        if self.shield > 0.0 {
            let absorbed = self.shield.min(dmg);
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
        let top_left = container(
            column![
                text(header).size(13).color(cyan),
                row![
                    text(format!("WAVE {} / {}", self.wave, self.total_waves))
                        .size(21)
                        .color(gold),
                    text(format!("HOSTILES {alive_bots}")).size(17).color(if alive_bots > 0 { coral } else { emerald }),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
                text(format!(
                    "SCORE {:05}   KILLS {}   HEADSHOTS {}",
                    self.score, self.kills, self.headshots
                ))
                .size(12)
                .color(slate),
            ]
            .spacing(3),
        )
        .padding([10, 16])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)));

        // Tactical radar card (136x104)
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
        let radar = stack(map_layers).width(map_w).height(map_h);

        let mins = (self.time_elapsed / 60.0).floor() as u32;
        let secs = self.time_elapsed % 60.0;
        let top_right = container(
            column![
                row![
                    text(format!("TIME {mins:02}:{secs:05.2}"))
                        .size(16)
                        .color(Color::WHITE),
                    text(format!("{:.0} FPS", fps_smooth.round()))
                        .size(13)
                        .color(slate),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                text(format!("ACC {:.0}%   TRACK {}/{}", self.accuracy_pct(), self.stage_index + 1, self.stage_count))
                    .size(12)
                    .color(gold),
                radar,
            ]
            .spacing(4)
            .align_x(Alignment::End),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)));

        let top_bar = row![top_left, Space::new().width(Length::Fill), top_right]
            .align_y(Alignment::Start)
            .width(Length::Fill);

        // Center crosshair / podium overlay
        let center_overlay: SurfaceElement<'a, String> = if self.victory || self.defeated {
            let (title, accent) = if self.victory {
                ("VICTORY — SECTOR SECURED!", gold)
            } else {
                ("SIGNAL LOST — DEFEATED", coral)
            };
            container(
                container(
                    column![
                        text(title).size(30).color(accent),
                        text(format!(
                            "TIME {mins:02}:{secs:05.2}   ·   SCORE {:05}",
                            self.score
                        ))
                        .size(18)
                        .color(cyan),
                        text(format!(
                            "KILLS {}   ·   HEADSHOTS {}   ·   ACC {:.0}%",
                            self.kills,
                            self.headshots,
                            self.accuracy_pct()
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
        } else {
            let spread = 6.0 + self.cross_spread * 10.0;
            let ret_color = if self.hitmarker_timer > 0.0 {
                match self.hitmarker_kind {
                    HitmarkerKind::Kill | HitmarkerKind::Crit => coral,
                    HitmarkerKind::Hit => gold,
                }
            } else if self.damage_flash_timer > 0.0 {
                coral
            } else {
                cyan
            };
            let hit_badge = if self.hitmarker_timer > 0.0 {
                match self.hitmarker_kind {
                    HitmarkerKind::Kill => "ELIMINATED!",
                    HitmarkerKind::Crit => "CRITICAL!",
                    HitmarkerKind::Hit => "HIT",
                }
            } else if self.reload_timer > 0.0 {
                "RELOADING..."
            } else if self.damage_flash_timer > 0.0 {
                "! TAKING FIRE !"
            } else {
                ""
            };
            let cx = (win_w * 0.5).max(100.0);
            let cy = (win_h * 0.5).max(80.0) - 96.0;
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
                    text(hit_badge).size(13).color(ret_color)
                } else {
                    text("").size(12)
                },
            ]
            .spacing(2)
            .align_x(Alignment::Center);

            let _ = (cx, cy);
            let toast_banner: SurfaceElement<'a, String> = if let Some((msg, _)) = toast {
                container(text(msg.clone()).size(16).color(gold))
                    .padding([7, 16])
                    .style(move |_| hud_panel_style(gold))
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
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };

        // Bottom-left: HP / Shield + controls
        let bar_w = 152.0_f32;
        let hp_fill = ((self.hp / self.max_hp) * bar_w).clamp(0.0, bar_w);
        let sh_fill = ((self.shield / self.max_shield) * bar_w).clamp(0.0, bar_w);
        let hp_color = if self.hp <= 35.0 { coral } else { emerald };
        let vitals_card = container(
            column![
                row![
                    text(format!("HP {:03.0}", self.hp)).size(14).color(hp_color).width(58),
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
                    text(format!("SHD {:02.0}", self.shield)).size(13).color(cyan).width(58),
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
                text("[WASD] Move · [SHIFT] Sprint · [SPACE] Jump · [LMB/RMB] Fire · [R] Reload · [1/2] Weapon · [F1-F3] Arena")
                    .size(11)
                    .color(slate),
            ]
            .spacing(5),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.45)));

        // Bottom-right: Weapon & Ammo
        let cur_ammo = self.current_ammo();
        let mag_sz = self.weapon.mag_size();
        let ammo_color = if cur_ammo == 0 {
            coral
        } else if cur_ammo * 3 <= mag_sz {
            gold
        } else {
            Color::WHITE
        };
        let weapon_card = container(
            column![
                row![
                    text(self.weapon.name()).size(15).color(cyan),
                    text(format!("{:02} / {:02}", cur_ammo, mag_sz))
                        .size(28)
                        .color(ammo_color),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
                row![
                    text("[1] PULSE-X7")
                        .size(12)
                        .color(if matches!(self.weapon, FpsWeaponKind::PulseRifle) { gold } else { slate }),
                    text("[2] RAIL-9")
                        .size(12)
                        .color(if matches!(self.weapon, FpsWeaponKind::IonRailgun) { gold } else { slate }),
                ]
                .spacing(12),
            ]
            .spacing(4)
            .align_x(Alignment::End),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(Color::from_rgba8(86, 226, 248, 0.55)));

        let bottom_bar = row![vitals_card, Space::new().width(Length::Fill), weapon_card]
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

/// Pure mouse/keyboard tactical FPS autopilot for closed-loop 3-stage victory verification.
pub(super) fn fps_autopilot_step(
    fps: &mut FpsHudState,
    cam: &Camera3d,
    look_sensitivity: f32,
    dt: f32,
    scene: Option<&LightingEnvSession>,
) -> (f32, f32, bool, bool, CameraControlInput, bool, Option<FpsWeaponKind>) {
    fps.auto_strafe_timer += dt;
    fps.auto_jump_timer += dt;

    let mut target_pos: Option<(Vec3, bool)> = None;
    let mut best_d2 = f32::MAX;
    for bot in &fps.bots {
        if !bot.alive {
            continue;
        }
        let d2 = (bot.last_pos - cam.eye).length_squared();
        if d2 < best_d2 {
            best_d2 = d2;
            target_pos = Some((bot.last_pos + Vec3::Y * 0.35, bot.is_boss));
        }
    }

    let Some((aim_pt, is_boss)) = target_pos else {
        return (
            0.0,
            0.0,
            false,
            false,
            CameraControlInput::default(),
            false,
            None,
        );
    };

    // Aim using finite mouse look deltas (respects CameraController3d pointer_lock sign convention)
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
    let max_step = 4.2 * dt;
    let look_x = -(yaw_err.clamp(-max_step, max_step)) / sens;
    let look_y = -(pitch_err.clamp(-max_step, max_step)) / sens;

    let dist = to_aim.length();
    let want_weapon = if is_boss || dist > 16.0 {
        FpsWeaponKind::IonRailgun
    } else {
        FpsWeaponKind::PulseRifle
    };
    let switch_weapon = if fps.weapon != want_weapon {
        Some(want_weapon)
    } else {
        None
    };

    // Tactical strafing + medkit seek when low HP + spacing control
    let mut forward = if dist > 11.5 {
        1.0
    } else if dist < 5.5 {
        -1.0
    } else {
        0.0
    };
    let mut strafe = if ((fps.auto_strafe_timer / 1.4) as u32) % 2 == 0 {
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
    if !los_clear {
        // Peek laterally around cover and close distance smoothly
        forward = if dist > 6.5 { 0.85 } else { 0.0 };
    }
    let fire = los_clear && aim_angle < 0.095 && fps.reload_timer <= 0.0;

    let cam_in = CameraControlInput {
        look: Vec2::new(look_x, look_y),
        pointer_locked: true,
        ..Default::default()
    };
    (forward, strafe, jump, true, cam_in, fire, switch_weapon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::render3d::Projection;

    #[test]
    fn fps_manifest_and_multistage_parsing() {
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
    }

    #[test]
    fn fps_autopilot_aims_and_fires_at_nearest_bot() {
        let mut fps = FpsHudState::from_manifest(None);
        fps.bots[0].last_pos = Vec3::new(4.0, 1.0, -6.0);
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
        let (_, _, _, _, look_off, fire_off, _) = fps_autopilot_step(&mut fps, &cam_off, 0.0029, 1.0 / 60.0, None);
        // Target is to the RIGHT (+X) while camera looks along -Z => look.x > 0 turns yaw negative (+X)
        assert!(look_off.look.x > 0.0, "look_off={:?}", look_off.look);
        assert!(!fire_off);

        // Aligned camera aims straight at bot and fires
        let aim_pt = fps.bots[0].last_pos + Vec3::Y * 0.35;
        let cam_aligned = Camera3d {
            eye: Vec3::new(0.0, 1.46, 8.4),
            target: aim_pt,
            up: Vec3::Y,
            projection: cam_off.projection,
        };
        let (_, _, _, _, _, fire_on, _) = fps_autopilot_step(&mut fps, &cam_aligned, 0.0029, 1.0 / 60.0, None);
        assert!(fire_on);
    }

    #[test]
    fn fps_weapon_damage_crit_and_player_shield_absorb() {
        let mut fps = FpsHudState::from_manifest(None);
        assert_eq!(fps.hp, 100.0);
        assert_eq!(fps.shield, 50.0);

        let mut no_audio = None;
        fps.apply_player_damage(30.0, &mut no_audio);
        assert_eq!(fps.shield, 20.0);
        assert_eq!(fps.hp, 100.0);

        fps.apply_player_damage(35.0, &mut no_audio);
        assert_eq!(fps.shield, 0.0);
        assert_eq!(fps.hp, 85.0);
        assert!(!fps.defeated);
    }
}
