use agp::host::iced_surface::SurfaceElement;
use agp::render3d::camera_controls::CameraControlInput;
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
        }
    }
}

#[derive(Clone)]
pub(super) struct ActionEnemy {
    pub node_name: String,
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
    pub is_boss: bool,
    pub attack_cd: f32,
    pub windup_timer: f32,
    pub hit_flash: f32,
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
    pub hp: f32,
    pub max_hp: f32,
    pub qi: f32,
    pub max_qi: f32,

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
    pub damage_flash_timer: f32,

    pub wave_active: bool,
    pub wave_pos: Vec3,
    pub wave_dir: Vec3,
    pub wave_ttl: f32,
    pub wave_hit_boss: bool,

    pub enemies: Vec<ActionEnemy>,
    pub lotuses: Vec<LotusPickup>,
    pub kills: u32,
    pub score: u32,
    pub time_elapsed: f32,
    pub boss_defeated: bool,
    pub victory: bool,
    pub defeated: bool,
    pub enemies_2d: Vec<([f32; 2], bool)>,
    pub hero_2d: [f32; 2],
}

impl ActionHudState {
    pub fn from_manifest(manifest: Option<&ActionManifest>) -> Self {
        let mf = manifest.cloned().unwrap_or_default();
        let mut s = Self {
            stage_name: "Xianxia Cloud Realm".into(),
            stage_difficulty: "Realm I".into(),
            stage_index: 0,
            stage_count: 1,
            hero_pos: Vec3::from_array(mf.spawn_position),
            hero_vel: Vec3::ZERO,
            hero_yaw: 0.0,
            grounded: true,
            gliding: false,
            hp: 100.0,
            max_hp: 100.0,
            qi: 100.0,
            max_qi: 100.0,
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
            damage_flash_timer: 0.0,
            wave_active: false,
            wave_pos: Vec3::ZERO,
            wave_dir: Vec3::NEG_Z,
            wave_ttl: 0.0,
            wave_hit_boss: false,
            enemies: Vec::new(),
            lotuses: Vec::new(),
            kills: 0,
            score: 0,
            time_elapsed: 0.0,
            boss_defeated: false,
            victory: false,
            defeated: false,
            enemies_2d: Vec::new(),
            hero_2d: [0.5, 0.8],
            manifest: mf,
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
        self.hp = self.max_hp;
        self.qi = self.max_qi;
        self.combo_step = 0;
        self.combo_count = 0;
        self.combo_reset_timer = 0.0;
        self.attack_cd = 0.0;
        self.slash_fx_timer = 0.0;
        self.qi_cd = 0.0;
        self.dash_cd = 0.0;
        self.dash_timer = 0.0;
        self.iframes_timer = 0.0;
        self.damage_flash_timer = 0.0;
        self.wave_active = false;
        self.wave_ttl = 0.0;
        self.kills = 0;
        self.score = 0;
        self.time_elapsed = 0.0;
        self.boss_defeated = false;
        self.victory = false;
        self.defeated = false;
        self.reset_entities();
    }

    fn reset_entities(&mut self) {
        self.enemies.clear();
        let minion_offsets = [
            Vec3::new(-6.8, 0.4, 2.2),
            Vec3::new(6.8, 0.4, 1.8),
            Vec3::new(0.0, 0.6, -2.8),
        ];
        for (i, node) in self.manifest.minion_nodes.iter().enumerate() {
            let offset = minion_offsets.get(i).copied().unwrap_or(Vec3::new(
                ((i as f32) - 1.0) * 5.5,
                0.4,
                -1.0,
            ));
            let base = Vec3::from_array(self.manifest.boss_spawn) * 0.35 + offset;
            self.enemies.push(ActionEnemy {
                node_name: node.clone(),
                pos: base,
                yaw: 0.0,
                hp: self.manifest.minion_hp,
                max_hp: self.manifest.minion_hp,
                alive: true,
                is_boss: false,
                attack_cd: 1.6 + i as f32 * 0.55,
                windup_timer: 0.0,
                hit_flash: 0.0,
            });
        }
        self.enemies.push(ActionEnemy {
            node_name: self.manifest.boss_node.clone(),
            pos: Vec3::from_array(self.manifest.boss_spawn),
            yaw: 0.0,
            hp: self.manifest.boss_max_hp,
            max_hp: self.manifest.boss_max_hp,
            alive: true,
            is_boss: true,
            attack_cd: 2.3,
            windup_timer: 0.0,
            hit_flash: 0.0,
        });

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
    }

    fn boss(&self) -> Option<&ActionEnemy> {
        self.enemies.iter().find(|e| e.is_boss)
    }

    pub fn melee_attack(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.attack_cd > 0.0 {
            return None;
        }
        let step = self.combo_step;
        self.combo_step = (step + 1) % 3;
        self.combo_reset_timer = 1.15;
        self.attack_cd = if step == 2 { 0.44 } else { 0.28 };
        self.slash_fx_timer = 0.22;
        self.slash_dir = if step % 2 == 0 { 1.0 } else { -1.0 };

        if let Some(a) = audio {
            a.play_slash(step == 2);
        }

        let dmg = match step {
            0 => 26.0,
            1 => 34.0,
            _ => 54.0,
        };
        let hero_fwd = Vec2::new(-self.hero_yaw.sin(), -self.hero_yaw.cos()).normalize_or_zero();
        let mut toast = None;
        let mut any_hit = false;

        for idx in 0..self.enemies.len() {
            if !self.enemies[idx].alive {
                continue;
            }
            let to = self.enemies[idx].pos - self.hero_pos;
            let flat = Vec2::new(to.x, to.z);
            let dist = flat.length();
            let reach = if self.enemies[idx].is_boss { 5.2 } else { 4.6 };
            if dist <= reach && to.y.abs() < 3.6 {
                let dir_ok = dist < 1.8 || flat.normalize_or_zero().dot(hero_fwd) > -0.25;
                if dir_ok {
                    any_hit = true;
                    self.enemies[idx].hp = (self.enemies[idx].hp - dmg).max(0.0);
                    self.enemies[idx].hit_flash = 0.20;
                    self.combo_count += 1;
                    self.qi = (self.qi + 14.0).min(self.max_qi);
                    self.score += if step == 2 { 90 } else { 45 };
                    if self.enemies[idx].hp <= 0.0 {
                        toast = self.on_enemy_killed(idx, audio);
                    }
                }
            }
        }
        if any_hit && toast.is_none() {
            if let Some(a) = audio {
                a.play_hit(step == 2);
            }
            if step == 2 {
                toast = Some((format!("HEAVENLY CLEAVE! {:.0} DMG", dmg), 0.75));
            }
        }
        toast
    }

    pub fn qi_wave(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.qi_cd > 0.0 || self.qi < 25.0 {
            return None;
        }
        self.qi -= 25.0;
        self.qi_cd = 0.95;
        self.slash_fx_timer = 0.22;

        // Soft lock aim toward nearest living enemy within 26m, else hero forward
        let mut aim_dir = Vec3::new(-self.hero_yaw.sin(), 0.0, -self.hero_yaw.cos()).normalize_or_zero();
        let mut best_d2 = 26.0 * 26.0;
        for enemy in &self.enemies {
            if !enemy.alive {
                continue;
            }
            let d2 = (enemy.pos - self.hero_pos).length_squared();
            if d2 < best_d2 && d2 > 0.2 {
                best_d2 = d2;
                aim_dir = (enemy.pos + Vec3::Y * 0.8 - (self.hero_pos + Vec3::Y * 1.1)).normalize_or_zero();
                self.hero_yaw = (-aim_dir.x).atan2(-aim_dir.z);
            }
        }
        self.wave_active = true;
        self.wave_pos = self.hero_pos + Vec3::Y * 1.1 + aim_dir * 1.2;
        self.wave_dir = aim_dir;
        self.wave_ttl = 1.15;
        self.wave_hit_boss = false;

        if let Some(a) = audio {
            a.play_qi_wave();
        }
        Some(("QI SWORD WAVE!".into(), 0.75))
    }

    pub fn spirit_dash(&mut self, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        if self.victory || self.defeated || self.dash_cd > 0.0 {
            return None;
        }
        self.dash_cd = 1.05;
        self.dash_timer = 0.22;
        self.iframes_timer = 0.45;
        let dir = Vec3::new(-self.hero_yaw.sin(), 0.0, -self.hero_yaw.cos()).normalize_or_zero();
        self.hero_vel.x = dir.x * 18.0;
        self.hero_vel.z = dir.z * 18.0;
        if let Some(a) = audio {
            a.play_dash();
        }
        Some(("SPIRIT STEP EVADE!".into(), 0.65))
    }

    fn on_enemy_killed(&mut self, idx: usize, audio: &mut Option<SceneAudio>) -> Option<(String, f32)> {
        self.enemies[idx].alive = false;
        self.kills += 1;
        let is_boss = self.enemies[idx].is_boss;
        self.score += if is_boss { 1200 } else { 250 };
        if is_boss {
            self.boss_defeated = true;
        }
        if let Some(a) = audio {
            a.play_hit(true);
        }
        if self.enemies.iter().all(|e| !e.alive) {
            self.victory = true;
            if let Some(a) = audio {
                a.play_victory();
            }
            return Some(("REALM ASCENDED — VICTORY!".into(), 4.5));
        }
        if is_boss {
            Some((format!("{} BANISHED!", self.manifest.boss_name), 1.8))
        } else {
            Some(("SHADOW SPIRIT PURGED +250".into(), 1.0))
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
        cam: &Camera3d,
        scene: &mut LightingEnvSession,
        audio: &mut Option<SceneAudio>,
    ) -> Option<(String, f32)> {
        let mut toast = None;
        if !self.victory && !self.defeated {
            self.time_elapsed += dt;
            self.qi = (self.qi + 13.0 * dt).min(self.max_qi);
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

        // Camera-relative movement on terrain / sword-flight glide
        if !self.victory && !self.defeated {
            let cam_fwd = Vec2::new(cam.target.x - cam.eye.x, cam.target.z - cam.eye.z).normalize_or_zero();
            let fwd2 = if cam_fwd.length_squared() > 0.01 {
                cam_fwd
            } else {
                Vec2::new(0.0, -1.0)
            };
            let right2 = Vec2::new(-fwd2.y, fwd2.x);
            let wish = fwd2 * forward + right2 * strafe;
            if wish.length_squared() > 0.04 && self.dash_timer <= 0.0 {
                let wish_dir = wish.normalize();
                self.hero_yaw = (-wish_dir.x).atan2(-wish_dir.y);
                let move_speed = if self.gliding {
                    13.8
                } else if sprint {
                    12.2
                } else {
                    8.6
                };
                self.hero_vel.x = wish_dir.x * move_speed;
                self.hero_vel.z = wish_dir.y * move_speed;
            } else if self.dash_timer <= 0.0 {
                let damp = (-12.0 * dt).exp();
                self.hero_vel.x *= damp;
                self.hero_vel.z *= damp;
            }

            if jump_just_pressed && self.grounded {
                self.hero_vel.y = 9.8;
                self.grounded = false;
            }

            self.gliding = !self.grounded && jump_held && self.hero_vel.y < 1.5;
            let grav = if self.gliding { -3.5 } else { -22.0 };
            self.hero_vel.y += grav * dt;
            if self.gliding && self.hero_vel.y < -1.2 {
                self.hero_vel.y = -1.2;
            }

            self.hero_pos += self.hero_vel * dt;
            let lim = self.manifest.arena_radius;
            let planar = Vec2::new(self.hero_pos.x, self.hero_pos.z);
            if planar.length() > lim {
                let clamped = planar.normalize() * lim;
                self.hero_pos.x = clamped.x;
                self.hero_pos.z = clamped.y;
            }

            let floor_y = scene
                .terrain_height_at(self.hero_pos.x, self.hero_pos.z)
                .unwrap_or(self.manifest.water_level)
                .max(self.manifest.water_level);
            if self.hero_pos.y <= floor_y {
                self.hero_pos.y = floor_y;
                if self.hero_vel.y < 0.0 {
                    self.hero_vel.y = 0.0;
                }
                self.grounded = true;
                self.gliding = false;
            } else {
                self.grounded = false;
            }
        }

        // Qi Wave projectile advance & collision
        if self.wave_active {
            self.wave_pos += self.wave_dir * 28.0 * dt;
            self.wave_ttl -= dt;
            for idx in 0..self.enemies.len() {
                if !self.enemies[idx].alive {
                    continue;
                }
                if self.enemies[idx].is_boss && self.wave_hit_boss {
                    continue;
                }
                let hit_r = if self.enemies[idx].is_boss { 2.8 } else { 2.2 };
                if (self.enemies[idx].pos + Vec3::Y * 0.9 - self.wave_pos).length() <= hit_r {
                    if self.enemies[idx].is_boss {
                        self.wave_hit_boss = true;
                    }
                    self.enemies[idx].hp = (self.enemies[idx].hp - 62.0).max(0.0);
                    self.enemies[idx].hit_flash = 0.24;
                    self.combo_count += 1;
                    self.combo_reset_timer = 1.25;
                    self.score += 110;
                    if let Some(a) = audio {
                        a.play_hit(true);
                    }
                    if self.enemies[idx].hp <= 0.0 {
                        toast = self.on_enemy_killed(idx, audio);
                    }
                }
            }
            if self.wave_ttl <= 0.0 {
                self.wave_active = false;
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
                && (self.lotuses[i].pos - self.hero_pos).length() < 2.6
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

        // Enemy & Boss AI + Telegraphed Crimson Nova
        for idx in 0..self.enemies.len() {
            if !self.enemies[idx].alive || self.victory || self.defeated {
                continue;
            }
            self.enemies[idx].hit_flash = (self.enemies[idx].hit_flash - dt).max(0.0);
            let to_hero = self.hero_pos - self.enemies[idx].pos;
            let flat = Vec2::new(to_hero.x, to_hero.z);
            let dist = flat.length();
            if dist > 0.2 {
                self.enemies[idx].yaw = (-flat.x).atan2(-flat.y);
            }

            let is_boss = self.enemies[idx].is_boss;
            let speed = if is_boss { 4.1 } else { 3.6 };
            let min_gap = if is_boss { 3.2 } else { 2.4 };
            if self.enemies[idx].windup_timer <= 0.0 && dist > min_gap && dist < 32.0 {
                let dir = flat.normalize_or_zero();
                self.enemies[idx].pos.x += dir.x * speed * dt;
                self.enemies[idx].pos.z += dir.y * speed * dt;
            }
            let e_floor = scene
                .terrain_height_at(self.enemies[idx].pos.x, self.enemies[idx].pos.z)
                .unwrap_or(self.manifest.water_level)
                .max(self.manifest.water_level);
            let bob = ((self.time_elapsed * 2.2 + idx as f32 * 1.3).sin()) * 0.28;
            self.enemies[idx].pos.y = e_floor + (if is_boss { 0.0 } else { 0.85 + bob });

            if self.enemies[idx].windup_timer > 0.0 {
                self.enemies[idx].windup_timer -= dt;
                if self.enemies[idx].windup_timer <= 0.0 {
                    // Detonate boss nova
                    if dist <= 5.4 && (self.hero_pos.y - self.enemies[idx].pos.y).abs() < 2.2 {
                        self.apply_hero_damage(20.0, audio);
                        toast = Some(("CRIMSON NOVA HIT!".into(), 0.9));
                    }
                    self.enemies[idx].attack_cd = 2.8;
                }
            } else {
                self.enemies[idx].attack_cd -= dt;
                if self.enemies[idx].attack_cd <= 0.0 {
                    if is_boss && dist < 6.4 {
                        self.enemies[idx].windup_timer = 0.85;
                        if let Some(a) = audio {
                            a.play_boss_warn();
                        }
                        toast = Some(("! DODGE [Q] OR JUMP — CRIMSON NOVA !".into(), 0.85));
                    } else if !is_boss && dist < 3.0 {
                        self.apply_hero_damage(8.0, audio);
                        self.enemies[idx].attack_cd = 2.6;
                    } else {
                        self.enemies[idx].attack_cd = 0.4;
                    }
                }
            }
        }

        self.sync_scene_poses(scene);
        self.update_minimap();
        toast
    }

    fn apply_hero_damage(&mut self, dmg: f32, audio: &mut Option<SceneAudio>) {
        if self.iframes_timer > 0.0 || self.victory || self.defeated {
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

        let hero_rot = Quat::from_rotation_y(self.hero_yaw);
        scene.set_node_pose(&self.manifest.hero_node, self.hero_pos, hero_rot, Vec3::ONE);

        // Flying sword: underfoot when gliding, floating shoulder guard otherwise, lunging during slash
        let (sword_pos, sword_rot) = if self.gliding {
            (
                self.hero_pos + Vec3::Y * 0.08,
                Quat::from_euler(glam::EulerRot::YXZ, self.hero_yaw, 0.0, 0.0),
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

        // Qi Wave crescent
        if self.wave_active {
            let w_yaw = (-self.wave_dir.x).atan2(-self.wave_dir.z);
            scene.set_node_pose(
                &self.manifest.qi_wave_node,
                self.wave_pos,
                Quat::from_rotation_y(w_yaw),
                Vec3::splat(1.25),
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
        for enemy in &self.enemies {
            if !enemy.alive {
                scene.set_node_pose(
                    &enemy.node_name,
                    Vec3::new(0.0, -40.0, 0.0),
                    Quat::IDENTITY,
                    Vec3::splat(0.001),
                );
                continue;
            }
            let pulse = if enemy.hit_flash > 0.0 { 1.12 } else { 1.0 };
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
        let realm_label = format!(
            "{}. {} [{}]",
            self.stage_index + 1,
            self.stage_name.to_uppercase(),
            self.stage_difficulty.to_uppercase()
        );
        let top_left = container(
            column![
                text(realm_label).size(13).color(jade),
                row![
                    text(format!("SCORE {:05}", self.score)).size(18).color(gold),
                    text(format!("SPIRITS LEFT {alive_minions}"))
                        .size(14)
                        .color(if alive_minions > 0 { sky } else { jade }),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
                if self.combo_count > 1 {
                    text(format!("{}x SWORD COMBO!", self.combo_count)).size(15).color(gold)
                } else {
                    text(if self.gliding { "SWORD FLIGHT ACTIVE" } else { "TACTICAL REALM VIEW" })
                        .size(12)
                        .color(slate)
                },
            ]
            .spacing(3),
        )
        .padding([8, 14])
        .style(move |_| hud_panel_style(jade));

        // Top-center Boss bar
        let boss_bar: SurfaceElement<'a, String> = if let Some(boss) = self.boss() {
            let pct = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
            let bar_w = 340.0_f32;
            let fill_w = pct * bar_w;
            let warn = if boss.windup_timer > 0.0 {
                "! TELEGRAPHING CRIMSON NOVA — PRESS [Q] DASH !"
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

        // Center Victory / Defeat / Toast banner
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
        } else if let Some((msg, _)) = toast {
            container(
                container(text(msg.clone()).size(16).color(gold))
                    .padding([7, 16])
                    .style(move |_| hud_panel_style(gold)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([12, 0])
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Top)
            .into()
        } else {
            Space::new().width(Length::Fill).height(Length::Fill).into()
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
                text("[WASD] Move · [SHIFT] Sprint · [SPACE] Jump/Glide · [LMB] Slash · [RMB/E] Qi Wave · [Q] Dash · [F1-F3] Realm")
                    .size(11)
                    .color(slate),
            ]
            .spacing(5),
        )
        .padding([10, 14])
        .style(move |_| hud_panel_style(jade));

        // Bottom-right Skill Pills
        let qi_ready = self.qi >= 25.0 && self.qi_cd <= 0.0;
        let dash_ready = self.dash_cd <= 0.0;
        let skills = container(
            row![
                text("[LMB] SWORD").size(13).color(jade),
                text(if qi_ready { "[RMB/E] QI WAVE READY" } else { "[RMB/E] CHARGING..." })
                    .size(13)
                    .color(if qi_ready { gold } else { slate }),
                text(if dash_ready { "[Q] DASH READY" } else { "[Q] COOLDOWN" })
                    .size(13)
                    .color(if dash_ready { sky } else { slate }),
            ]
            .spacing(14),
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

/// Pure keyboard/mouse Action RPG autopilot for closed-loop F3 victory verification.
#[allow(clippy::type_complexity)]
pub(super) fn action_autopilot_step(
    act: &ActionHudState,
    cam: &Camera3d,
    look_sensitivity: f32,
    dt: f32,
) -> (f32, f32, bool, bool, bool, bool, bool, bool, CameraControlInput) {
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
            CameraControlInput::default(),
        );
    }

    // Check urgent boss nova dodge first
    let boss_nova_danger = act
        .boss()
        .is_some_and(|b| b.alive && b.windup_timer > 0.0 && b.windup_timer < 0.42 && (b.pos - act.hero_pos).length() < 5.6);
    if boss_nova_danger && act.dash_cd <= 0.0 {
        return (
            -1.0,
            1.0,
            true,
            false,
            false,
            false,
            false,
            true,
            CameraControlInput::default(),
        );
    }

    // Pick lotus if injured, else nearest minion then boss
    let mut goal: Option<(Vec3, bool)> = None;
    if act.hp < 60.0 {
        if let Some(l) = act.lotuses.iter().find(|l| l.cooldown <= 0.0) {
            goal = Some((l.pos, false));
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
                goal = Some((enemy.pos, enemy.is_boss));
            }
        }
    }

    let Some((target_pos, is_boss)) = goal else {
        return (
            0.0,
            0.0,
            false,
            false,
            false,
            false,
            false,
            false,
            CameraControlInput::default(),
        );
    };

    let to = target_pos - act.hero_pos;
    let flat = Vec2::new(to.x, to.z);
    let dist = flat.length();

    // Rotate orbit camera smoothly to frame target behind hero
    let cur_fwd = Vec2::new(cam.target.x - cam.eye.x, cam.target.z - cam.eye.z).normalize_or_zero();
    let desired = flat.normalize_or_zero();
    let cur_yaw = (-cur_fwd.x).atan2(-cur_fwd.y);
    let want_yaw = (-desired.x).atan2(-desired.y);
    let yaw_err = (want_yaw - cur_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    let sens = look_sensitivity.max(0.0005);
    let max_turn = 3.2 * dt;
    let look_x = -(yaw_err.clamp(-max_turn, max_turn)) / sens;

    let cam_in = CameraControlInput {
        look: Vec2::new(look_x, 0.0),
        pointer_locked: true,
        ..Default::default()
    };

    let combat_range = if is_boss { 4.2 } else { 3.5 };
    let forward = if dist > combat_range { 1.0 } else { 0.0 };
    let strafe = if dist <= combat_range {
        if ((act.time_elapsed * 1.3) as u32) % 2 == 0 {
            0.65
        } else {
            -0.65
        }
    } else {
        0.0
    };
    let melee = dist <= (if is_boss { 4.9 } else { 4.4 }) && act.attack_cd <= 0.0;
    let qi_wave = act.qi >= 25.0 && act.qi_cd <= 0.0 && dist <= 20.0 && (dist > 3.2 || is_boss);
    let jump = boss_nova_danger && act.grounded;
    let glide = !act.grounded && (boss_nova_danger || dist > 8.0);

    (forward, strafe, true, glide, jump, melee, qi_wave, false, cam_in)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agp::render3d::Projection;

    #[test]
    fn action_manifest_and_enemy_spawn() {
        let state = ActionHudState::from_manifest(None);
        assert_eq!(state.enemies.len(), 4);
        assert_eq!(state.enemies.iter().filter(|e| e.is_boss).count(), 1);
        assert!(!state.victory);
    }

    #[test]
    fn action_combo_qi_wave_and_victory_trigger() {
        let mut state = ActionHudState::from_manifest(None);
        let mut audio = None;
        for i in 0..3 {
            state.enemies[i].alive = false;
        }
        state.hero_pos = state.enemies[3].pos + Vec3::new(0.0, 0.0, 2.5);
        state.hero_yaw = 0.0;
        let start_hp = state.enemies[3].hp;
        let _ = state.melee_attack(&mut audio);
        assert!(state.enemies[3].hp < start_hp);
        assert!(state.qi_wave(&mut audio).is_some());

        // Finishing blow marks boss_defeated + victory
        state.enemies[3].hp = 10.0;
        state.attack_cd = 0.0;
        let res = state.melee_attack(&mut audio);
        assert!(res.is_some());
        assert!(state.boss_defeated);
        assert!(state.victory);
    }

    #[test]
    fn action_autopilot_closes_and_dodges_nova() {
        let mut state = ActionHudState::from_manifest(None);
        let cam = Camera3d {
            eye: Vec3::new(0.0, 7.0, 22.0),
            target: state.hero_pos + Vec3::Y * 1.4,
            up: Vec3::Y,
            projection: Projection::Perspective {
                fov_y_deg: 60.0,
                aspect: 16.0 / 9.0,
                near: 0.1,
                far: 200.0,
            },
        };
        let (fwd, _, _, _, _, _, _, dash, _) = action_autopilot_step(&state, &cam, 0.0025, 1.0 / 60.0);
        assert!(fwd > 0.5);
        assert!(!dash);

        // Put boss nova danger right in front of hero
        state.hero_pos = state.enemies[3].pos + Vec3::new(0.0, 0.0, 3.0);
        state.enemies[3].windup_timer = 0.25;
        let (_, _, _, _, _, _, _, dodge, _) = action_autopilot_step(&state, &cam, 0.0025, 1.0 / 60.0);
        assert!(dodge);
    }
}
