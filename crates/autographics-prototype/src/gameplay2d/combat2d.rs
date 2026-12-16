//! Phase 11 Action Combat Core: Frame-level Hitbox/Hurtbox/Guardbox, Combo Cancel
//! Buffer, StatBlock/Crit/Armor/Status Damage Pipeline, Hitstop/TimeScale, Slash
//! Ribbon/Afterimage VFX, and Telegraphing Enemy Combat FSM (`D-2D-33..D-2D-36`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

fn default_one_f32() -> f32 {
    1.0
}

fn default_zero_vec2() -> [f32; 2] {
    [0.0, 0.0]
}

fn default_unit_vec2() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_arc_color() -> [f32; 4] {
    [1.0, 0.42, 0.25, 0.85]
}

/// Kind of geometric combat volume attached to a sprite/frame or move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatBoxKind {
    #[default]
    Hitbox,
    Hurtbox,
    Guardbox,
}

/// Frame-windowed 2D AABB box used for melee strikes, body hurtboxes, and guard arcs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CombatBox2d {
    pub id: String,
    #[serde(default)]
    pub kind: CombatBoxKind,
    #[serde(default = "default_zero_vec2")]
    pub offset: [f32; 2],
    #[serde(default = "default_unit_vec2")]
    pub size: [f32; 2],
    #[serde(default)]
    pub start_frame: usize,
    #[serde(default = "default_end_frame")]
    pub end_frame: usize,
    #[serde(default)]
    pub damage: i32,
    #[serde(default)]
    pub knockback: f32,
    #[serde(default)]
    pub hitstop_sec: f32,
    #[serde(default)]
    pub posture_damage: f32,
}

fn default_end_frame() -> usize {
    4
}

/// Computes world-space `[min_x, min_y, max_x, max_y]` AABB from entity origin and `CombatBox2d`.
pub fn combat_box_world_aabb(origin: [f32; 2], bx: &CombatBox2d, flip_x: bool) -> [f32; 4] {
    let ox = if flip_x { -bx.offset[0] } else { bx.offset[0] };
    let cx = origin[0] + ox;
    let cy = origin[1] + bx.offset[1];
    let hw = bx.size[0].abs() * 0.5;
    let hh = bx.size[1].abs() * 0.5;
    [cx - hw, cy - hh, cx + hw, cy + hh]
}

/// Returns `true` if two `[min_x, min_y, max_x, max_y]` world AABBs overlap.
pub fn aabb_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

/// Declarative action-move definition supporting cancel windows, i-frames, guard/parry, and combos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionMoveDef {
    pub id: String,
    #[serde(default = "default_move_dur")]
    pub duration_sec: f32,
    #[serde(default = "default_active_win")]
    pub active_window: [f32; 2],
    #[serde(default = "default_cancel_win")]
    pub cancel_window: [f32; 2],
    #[serde(default)]
    pub iframe_window: [f32; 2],
    #[serde(default)]
    pub guard_window: [f32; 2],
    #[serde(default)]
    pub parry_window: [f32; 2],
    #[serde(default)]
    pub hitboxes: Vec<CombatBox2d>,
    #[serde(default)]
    pub next_combos: BTreeMap<String, String>,
    #[serde(default)]
    pub stamina_cost: f32,
    #[serde(default)]
    pub lunge_vel: [f32; 2],
    #[serde(default = "default_arc_color")]
    pub arc_color: [f32; 4],
}

fn default_move_dur() -> f32 {
    0.36
}

fn default_active_win() -> [f32; 2] {
    [0.06, 0.22]
}

fn default_cancel_win() -> [f32; 2] {
    [0.16, 0.36]
}

/// Runtime player action state machine with 150ms input buffering & combo chains.
#[derive(Clone, Debug, Default)]
pub struct ActionCombatController {
    pub moves: BTreeMap<String, ActionMoveDef>,
    pub active_move: Option<String>,
    pub elapsed: f32,
    pub hit_targets: BTreeSet<String>,
    pub buffered_input: Option<(String, f32)>,
    pub guard_remaining: f32,
    pub parry_remaining: f32,
    pub iframe_remaining: f32,
    pub combo_count: usize,
    pub max_combo_count: usize,
    pub parry_count: usize,
    pub perfect_dodges: usize,
    pub facing_x: f32,
}

impl ActionCombatController {
    pub fn new(moves: BTreeMap<String, ActionMoveDef>) -> Self {
        Self {
            moves,
            facing_x: 1.0,
            ..Default::default()
        }
    }

    pub fn is_invulnerable(&self) -> bool {
        if self.iframe_remaining > 0.0 {
            return true;
        }
        if let Some(m) = self.active_def() {
            let [s, e] = m.iframe_window;
            return e > s && self.elapsed >= s && self.elapsed <= e;
        }
        false
    }

    pub fn is_parrying(&self) -> bool {
        if self.parry_remaining > 0.0 {
            return true;
        }
        if let Some(m) = self.active_def() {
            let [s, e] = m.parry_window;
            return e > s && self.elapsed >= s && self.elapsed <= e;
        }
        false
    }

    pub fn is_guarding(&self) -> bool {
        if self.guard_remaining > 0.0 {
            return true;
        }
        if let Some(m) = self.active_def() {
            let [s, e] = m.guard_window;
            return e > s && self.elapsed >= s && self.elapsed <= e;
        }
        false
    }

    pub fn active_def(&self) -> Option<&ActionMoveDef> {
        self.active_move.as_ref().and_then(|id| self.moves.get(id))
    }

    /// Starts `input` immediately if idle or inside `cancel_window` (following `next_combos`),
    /// otherwise buffers `input` for 150ms. Returns the started move ID if switched now.
    pub fn trigger_or_buffer(&mut self, input: &str) -> Option<String> {
        if let Some(cur_id) = self.active_move.clone() {
            if let Some(cur) = self.moves.get(&cur_id).cloned() {
                let target_id = cur
                    .next_combos
                    .get(input)
                    .cloned()
                    .unwrap_or_else(|| input.to_string());
                if !self.moves.contains_key(&target_id) {
                    return None;
                }
                let in_cancel =
                    self.elapsed >= cur.cancel_window[0] && self.elapsed <= cur.cancel_window[1];
                if in_cancel {
                    self.start_move_internal(&target_id, true);
                    return Some(target_id);
                }
                self.buffered_input = Some((input.to_string(), 0.15));
                return None;
            }
        }
        if self.moves.contains_key(input) {
            self.start_move_internal(input, false);
            return Some(input.to_string());
        }
        None
    }

    fn start_move_internal(&mut self, move_id: &str, is_combo_chain: bool) {
        self.active_move = Some(move_id.to_string());
        self.elapsed = 0.0;
        self.hit_targets.clear();
        self.buffered_input = None;
        if is_combo_chain {
            self.combo_count = self.combo_count.saturating_add(1).max(2);
        } else {
            self.combo_count = 1;
        }
        self.max_combo_count = self.max_combo_count.max(self.combo_count);
    }

    pub fn start_guard(&mut self, guard_sec: f32, parry_sec: f32) {
        self.guard_remaining = self.guard_remaining.max(guard_sec.max(0.0));
        self.parry_remaining = self.parry_remaining.max(parry_sec.max(0.0));
    }

    pub fn start_dash_iframe(&mut self, iframe_sec: f32) {
        self.iframe_remaining = self.iframe_remaining.max(iframe_sec.max(0.0));
    }

    /// Advances active move & timers; returns newly triggered buffered combo move ID if any.
    pub fn step(&mut self, dt: f32) -> Option<String> {
        let dt = dt.max(0.0);
        self.guard_remaining = (self.guard_remaining - dt).max(0.0);
        self.parry_remaining = (self.parry_remaining - dt).max(0.0);
        self.iframe_remaining = (self.iframe_remaining - dt).max(0.0);

        if let Some((buf_inp, rem)) = self.buffered_input.take() {
            let next_rem = rem - dt;
            if next_rem > 0.0 {
                self.buffered_input = Some((buf_inp, next_rem));
            }
        }

        let mut chained_move = None;
        if let Some(cur_id) = self.active_move.clone() {
            if let Some(cur) = self.moves.get(&cur_id).cloned() {
                self.elapsed += dt;
                if let Some((buf_inp, _)) = self.buffered_input.clone() {
                    if self.elapsed >= cur.cancel_window[0] && self.elapsed <= cur.cancel_window[1] {
                        let target_id = cur
                            .next_combos
                            .get(&buf_inp)
                            .cloned()
                            .unwrap_or(buf_inp);
                        if self.moves.contains_key(&target_id) {
                            self.start_move_internal(&target_id, true);
                            chained_move = Some(target_id);
                        }
                    }
                }
                if chained_move.is_none() && self.elapsed >= cur.duration_sec.max(0.01) {
                    self.active_move = None;
                    self.elapsed = 0.0;
                    self.hit_targets.clear();
                }
            } else {
                self.active_move = None;
            }
        }
        chained_move
    }

    pub fn active_hitboxes(&self) -> Vec<&CombatBox2d> {
        let Some(cur) = self.active_def() else {
            return Vec::new();
        };
        let [s, e] = cur.active_window;
        if self.elapsed < s || self.elapsed > e {
            return Vec::new();
        }
        let frac = ((self.elapsed - s) / (e - s).max(1e-4)).clamp(0.0, 1.0);
        let cur_frame = (frac * 8.0).floor() as usize;
        cur.hitboxes
            .iter()
            .filter(|b| {
                b.kind == CombatBoxKind::Hitbox
                    && cur_frame >= b.start_frame
                    && cur_frame <= b.end_frame.max(b.start_frame)
            })
            .collect()
    }

    /// Marks `target_id` as hit during the current active move, returning `true` if first hit.
    pub fn mark_hit_target(&mut self, target_id: &str) -> bool {
        self.hit_targets.insert(target_id.to_string())
    }
}

/// Core combat stat block shared by players, companions, and enemies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatBlock2d {
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub crit_rate: f32,
    pub crit_mult: f32,
    pub armor_pen: f32,
    pub poise_max: f32,
    pub element_res: f32,
}

impl Default for StatBlock2d {
    fn default() -> Self {
        Self {
            max_hp: 100,
            attack: 18,
            defense: 4,
            crit_rate: 0.20,
            crit_mult: 1.65,
            armor_pen: 0.15,
            poise_max: 40.0,
            element_res: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusEffectKind {
    Burn,
    Freeze,
    Bleed,
    Stun,
    Shield,
    Haste,
}

impl StatusEffectKind {
    pub fn from_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "burn" => Some(Self::Burn),
            "freeze" => Some(Self::Freeze),
            "bleed" => Some(Self::Bleed),
            "stun" => Some(Self::Stun),
            "shield" => Some(Self::Shield),
            "haste" => Some(Self::Haste),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatusEffectInstance {
    pub kind: StatusEffectKind,
    #[serde(default = "default_one_u32")]
    pub stacks: u32,
    #[serde(default)]
    pub dps: f32,
    #[serde(default = "default_one_f32")]
    pub remaining_sec: f32,
}

fn default_one_u32() -> u32 {
    1
}

#[derive(Clone, Debug)]
pub struct DamageRequest<'a> {
    pub attacker: &'a StatBlock2d,
    pub defender: &'a StatBlock2d,
    pub base_damage: i32,
    pub posture_damage: f32,
    pub is_elemental: bool,
    pub is_staggered: bool,
    pub roll_seed: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DamageResult {
    pub final_damage: i32,
    pub is_crit: bool,
    pub posture_damage: f32,
}

/// Resolves deterministic combat damage with armor penetration, crits, stagger bonus, & elemental resistance.
pub fn resolve_damage(req: &DamageRequest<'_>) -> DamageResult {
    let raw = (req.base_damage.max(0) + req.attacker.attack.max(0)) as f32;
    let eff_def = req.defender.defense.max(0) as f32 * (1.0 - req.attacker.armor_pen.clamp(0.0, 0.95));
    let mut dmg = (raw - eff_def * 0.6).max(1.0);

    let hash = req.roll_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let roll = ((hash >> 40) as f32) / 16777215.0;
    let is_crit = roll < req.attacker.crit_rate.clamp(0.0, 1.0);
    if is_crit {
        dmg *= req.attacker.crit_mult.max(1.0);
    }
    if req.is_staggered {
        dmg *= 1.35;
    }
    if req.is_elemental {
        dmg *= (1.0 - req.defender.element_res.clamp(-0.5, 0.85)).max(0.15);
    }
    DamageResult {
        final_damage: dmg.round().max(1.0) as i32,
        is_crit,
        posture_damage: req.posture_damage.max(0.0),
    }
}

/// Manages freeze-frame hitstop and slow-motion `time_scale` independent of UI/render timers.
#[derive(Clone, Debug)]
pub struct CombatTimeController {
    pub hitstop_remaining: f32,
    pub time_scale: f32,
    pub slowmo_remaining: f32,
    pub slowmo_target: f32,
    pub hitstop_triggers: usize,
}

impl Default for CombatTimeController {
    fn default() -> Self {
        Self {
            hitstop_remaining: 0.0,
            time_scale: 1.0,
            slowmo_remaining: 0.0,
            slowmo_target: 1.0,
            hitstop_triggers: 0,
        }
    }
}

impl CombatTimeController {
    pub fn trigger_hitstop(&mut self, sec: f32) {
        let s = sec.clamp(0.0, 0.6);
        if s > 0.001 {
            self.hitstop_remaining = self.hitstop_remaining.max(s);
            self.hitstop_triggers += 1;
        }
    }

    pub fn trigger_slowmo(&mut self, scale: f32, dur_sec: f32) {
        self.slowmo_target = scale.clamp(0.08, 1.0);
        self.slowmo_remaining = self.slowmo_remaining.max(dur_sec.max(0.0));
        if self.slowmo_remaining > 0.0 {
            self.time_scale = self.slowmo_target;
        }
    }

    /// Returns `(effective_world_dt, is_hitstop_frozen)`.
    pub fn step(&mut self, raw_dt: f32) -> (f32, bool) {
        let dt = raw_dt.max(0.0);
        if self.hitstop_remaining > 0.0 {
            self.hitstop_remaining = (self.hitstop_remaining - dt).max(0.0);
            return (0.0, true);
        }
        if self.slowmo_remaining > 0.0 {
            self.slowmo_remaining = (self.slowmo_remaining - dt).max(0.0);
            self.time_scale = self.slowmo_target;
        } else if (self.time_scale - 1.0).abs() > 1e-3 {
            self.time_scale = (self.time_scale + dt * 3.5).min(1.0);
        } else {
            self.time_scale = 1.0;
        }
        (dt * self.time_scale, false)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnemyAiState {
    #[default]
    Idle,
    Patrol,
    Chase,
    Windup,
    Attack,
    Recover,
    Staggered,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum TelegraphShape {
    Circle { radius: f32 },
    Rect { size: [f32; 2] },
    Cone {
        radius: f32,
        angle_rad: f32,
        half_spread_rad: f32,
    },
}

/// Expanding danger zone telegraph rendered on the ground during enemy `Windup`.
#[derive(Clone, Debug, PartialEq)]
pub struct Telegraph2d {
    pub id: String,
    pub enemy_id: String,
    pub origin: [f32; 2],
    pub shape: TelegraphShape,
    pub age: f32,
    pub duration: f32,
    pub damage: i32,
    pub executed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnemyCombatProfile {
    pub windup_sec: f32,
    pub recover_sec: f32,
    pub stagger_sec: f32,
    pub attack_range: f32,
    pub attack_damage: i32,
    pub telegraph_radius: f32,
}

impl Default for EnemyCombatProfile {
    fn default() -> Self {
        Self {
            windup_sec: 0.65,
            recover_sec: 0.55,
            stagger_sec: 1.4,
            attack_range: 2.2,
            attack_damage: 14,
            telegraph_radius: 1.75,
        }
    }
}

/// Steps one enemy AI FSM; returns `Some(Telegraph2d)` when entering `Windup` and `bool` when strike lands.
pub fn step_enemy_combat_ai(
    enemy_id: &str,
    enemy_pos: &mut [f32; 2],
    player_pos: [f32; 2],
    speed: f32,
    aggro_radius: f32,
    profile: &EnemyCombatProfile,
    state: &mut EnemyAiState,
    timer: &mut f32,
    dt: f32,
) -> (Option<Telegraph2d>, bool) {
    let dx = player_pos[0] - enemy_pos[0];
    let dy = player_pos[1] - enemy_pos[1];
    let dist = dx.hypot(dy);
    let mut spawned_tele = None;
    let mut strike_now = false;
    *timer = (*timer - dt).max(0.0);

    match *state {
        EnemyAiState::Staggered => {
            if *timer <= 0.0 {
                *state = EnemyAiState::Chase;
            }
        }
        EnemyAiState::Idle | EnemyAiState::Patrol => {
            if dist <= aggro_radius {
                *state = EnemyAiState::Chase;
            }
        }
        EnemyAiState::Chase => {
            if dist <= profile.attack_range {
                *state = EnemyAiState::Windup;
                *timer = profile.windup_sec.max(0.15);
                spawned_tele = Some(Telegraph2d {
                    id: format!("tele_{enemy_id}"),
                    enemy_id: enemy_id.to_string(),
                    origin: *enemy_pos,
                    shape: TelegraphShape::Circle {
                        radius: profile.telegraph_radius,
                    },
                    age: 0.0,
                    duration: *timer,
                    damage: profile.attack_damage,
                    executed: false,
                });
            } else if dist <= aggro_radius && dist > 1e-4 {
                enemy_pos[0] += (dx / dist) * speed * dt;
                enemy_pos[1] += (dy / dist) * speed * dt;
            } else {
                *state = EnemyAiState::Idle;
            }
        }
        EnemyAiState::Windup => {
            if *timer <= 0.0 {
                *state = EnemyAiState::Attack;
                *timer = 0.08;
                strike_now = true;
            }
        }
        EnemyAiState::Attack => {
            if *timer <= 0.0 {
                *state = EnemyAiState::Recover;
                *timer = profile.recover_sec.max(0.2);
            }
        }
        EnemyAiState::Recover => {
            if *timer <= 0.0 {
                *state = EnemyAiState::Chase;
            }
        }
    }
    (spawned_tele, strike_now)
}

/// Glowing curved weapon swing ribbon rendered via `Vector2dPipeline`.
#[derive(Clone, Debug, PartialEq)]
pub struct SlashArc2d {
    pub origin: [f32; 2],
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub start_rad: f32,
    pub end_rad: f32,
    pub color: [f32; 4],
    pub age: f32,
    pub max_age: f32,
}

impl SlashArc2d {
    pub fn to_polygon_points(&self, segments: usize) -> Vec<[f32; 2]> {
        let segs = segments.max(3);
        let mut pts = Vec::with_capacity((segs + 1) * 2);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let a = self.start_rad + (self.end_rad - self.start_rad) * t;
            pts.push([
                self.origin[0] + a.cos() * self.outer_radius,
                self.origin[1] + a.sin() * self.outer_radius,
            ]);
        }
        for i in (0..=segs).rev() {
            let t = i as f32 / segs as f32;
            let a = self.start_rad + (self.end_rad - self.start_rad) * t;
            pts.push([
                self.origin[0] + a.cos() * self.inner_radius,
                self.origin[1] + a.sin() * self.inner_radius,
            ]);
        }
        pts
    }
}

/// Fading ghost silhouette spawned during dashes and finishers.
#[derive(Clone, Debug, PartialEq)]
pub struct Afterimage2d {
    pub atlas: String,
    pub rect: [u32; 4],
    pub world_pos: [f32; 2],
    pub size: [f32; 2],
    pub color: [f32; 4],
    pub age: f32,
    pub max_age: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_combo_moves() -> BTreeMap<String, ActionMoveDef> {
        let m1 = ActionMoveDef {
            id: "slash_1".into(),
            duration_sec: 0.30,
            active_window: [0.05, 0.20],
            cancel_window: [0.14, 0.30],
            iframe_window: [0.0, 0.0],
            guard_window: [0.0, 0.0],
            parry_window: [0.0, 0.0],
            hitboxes: vec![CombatBox2d {
                id: "hb1".into(),
                kind: CombatBoxKind::Hitbox,
                offset: [0.8, 0.0],
                size: [1.4, 1.2],
                start_frame: 0,
                end_frame: 8,
                damage: 20,
                knockback: 0.6,
                hitstop_sec: 0.06,
                posture_damage: 18.0,
            }],
            next_combos: BTreeMap::from([("slash_1".into(), "slash_2".into())]),
            stamina_cost: 0.0,
            lunge_vel: [0.2, 0.0],
            arc_color: [1.0, 0.5, 0.2, 0.9],
        };
        let mut m2 = m1.clone();
        m2.id = "slash_2".into();
        m2.next_combos.clear();
        BTreeMap::from([("slash_1".into(), m1), ("slash_2".into(), m2)])
    }

    #[test]
    fn p11_combo_cancel_buffer_parry_iframe_and_hitboxes() {
        let mut ctrl = ActionCombatController::new(sample_combo_moves());
        assert_eq!(ctrl.trigger_or_buffer("slash_1").as_deref(), Some("slash_1"));
        assert_eq!(ctrl.combo_count, 1);

        // Input before cancel_window gets buffered and auto-chains when reaching cancel_window
        ctrl.step(0.08);
        assert!(!ctrl.active_hitboxes().is_empty());
        assert!(ctrl.mark_hit_target("boss"));
        assert!(!ctrl.mark_hit_target("boss"));
        assert!(ctrl.trigger_or_buffer("slash_1").is_none());

        let chained = ctrl.step(0.08);
        assert_eq!(chained.as_deref(), Some("slash_2"));
        assert_eq!(ctrl.combo_count, 2);
        assert_eq!(ctrl.max_combo_count, 2);

        ctrl.start_guard(0.4, 0.14);
        assert!(ctrl.is_guarding() && ctrl.is_parrying());
        ctrl.step(0.18);
        assert!(ctrl.is_guarding() && !ctrl.is_parrying());

        ctrl.start_dash_iframe(0.20);
        assert!(ctrl.is_invulnerable());
        let a = combat_box_world_aabb([2.0, 2.0], &ctrl.active_hitboxes()[0], false);
        assert!(aabb_overlap(a, [2.2, 1.5, 3.0, 2.5]));
    }

    #[test]
    fn p11_stat_damage_hitstop_time_enemy_telegraph_and_slash_ribbon() {
        let atk = StatBlock2d {
            attack: 30,
            crit_rate: 1.0,
            crit_mult: 2.0,
            armor_pen: 0.5,
            ..Default::default()
        };
        let def = StatBlock2d {
            defense: 10,
            element_res: 0.2,
            ..Default::default()
        };
        let res = resolve_damage(&DamageRequest {
            attacker: &atk,
            defender: &def,
            base_damage: 20,
            posture_damage: 25.0,
            is_elemental: true,
            is_staggered: true,
            roll_seed: 123,
        });
        assert!(res.is_crit);
        assert!(res.final_damage > 80);

        let mut tm = CombatTimeController::default();
        tm.trigger_hitstop(0.08);
        let (dt1, frozen) = tm.step(0.04);
        assert!(frozen && dt1 == 0.0);
        tm.trigger_slowmo(0.25, 0.5);
        let (dt2, frozen2) = tm.step(0.05);
        assert!(frozen2 && dt2 == 0.0); // finishes hitstop cleanly on this frame
        let (dt3, frozen3) = tm.step(0.04);
        assert!(!frozen3 && (dt3 - 0.01).abs() < 1e-3);

        let mut epos = [4.0, 2.0];
        let mut st = EnemyAiState::Chase;
        let mut timer = 0.0;
        let prof = EnemyCombatProfile::default();
        let (tele, strike0) = step_enemy_combat_ai(
            "golem",
            &mut epos,
            [2.8, 2.0],
            1.5,
            6.0,
            &prof,
            &mut st,
            &mut timer,
            0.05,
        );
        assert!(tele.is_some() && !strike0 && st == EnemyAiState::Windup);
        let (_, strike1) = step_enemy_combat_ai(
            "golem",
            &mut epos,
            [2.8, 2.0],
            1.5,
            6.0,
            &prof,
            &mut st,
            &mut timer,
            0.70,
        );
        assert!(strike1 && st == EnemyAiState::Attack);

        let arc = SlashArc2d {
            origin: [1.0, 1.0],
            inner_radius: 0.6,
            outer_radius: 1.6,
            start_rad: -0.8,
            end_rad: 0.8,
            color: [1.0, 0.4, 0.2, 0.9],
            age: 0.0,
            max_age: 0.25,
        };
        assert_eq!(arc.to_polygon_points(6).len(), 14);
    }
}
