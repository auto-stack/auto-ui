//! Reusable 2D in-game UI menu/focus, save slot summary, fishing mini-game,
//! NPC friendship/gifting, and quest log primitives (`W2D-18`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::world_sim::{load_verified, Season};

/// 2D grid focus cursor shared across keyboard/gamepad D-pad and mouse hover/click.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFocusNav {
    pub selected: usize,
    pub cols: usize,
    pub count: usize,
}

impl Default for UiFocusNav {
    fn default() -> Self {
        Self::new(0, 1)
    }
}

impl UiFocusNav {
    pub fn new(count: usize, cols: usize) -> Self {
        Self {
            selected: 0,
            cols: cols.max(1),
            count,
        }
    }

    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        if count == 0 {
            self.selected = 0;
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }

    pub fn select(&mut self, idx: usize) {
        if self.count == 0 {
            self.selected = 0;
        } else {
            self.selected = idx.min(self.count - 1);
        }
    }

    pub fn move_dir(&mut self, dx: i32, dy: i32) {
        if self.count == 0 {
            self.selected = 0;
            return;
        }
        let cols = self.cols.max(1) as i32;
        let count = self.count as i32;
        let step = dx + dy * cols;
        if step == 0 {
            return;
        }
        let next = (self.selected as i32 + step).rem_euclid(count);
        self.selected = next as usize;
    }
}

/// Active screen/modal state for a commercial 2D RPG / cozy sim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuScreenKind {
    Title,
    SaveSlots,
    InGame,
    Backpack,
    Shop,
    Crafting,
    QuestLog,
    Fishing,
    Cooking,
    FestivalFair,
    WorldMap,
    PastureBoard,
}

impl Default for MenuScreenKind {
    fn default() -> Self {
        Self::InGame
    }
}

/// Snapshot metadata for a save slot card (`slot_1.save.json` .. `slot_N.save.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSlotSummary {
    pub slot: usize,
    pub exists: bool,
    pub day: u32,
    pub season: Season,
    pub gold: u64,
    pub zone: String,
    pub label: String,
}

pub fn save_slot_path(save_dir: &Path, slot: usize) -> PathBuf {
    save_dir.join(format!("slot_{slot}.save.json"))
}

pub fn list_save_slots(save_dir: &Path, max_slots: usize) -> Vec<SaveSlotSummary> {
    let mut out = Vec::with_capacity(max_slots);
    for slot in 1..=max_slots {
        let p = save_slot_path(save_dir, slot);
        if let Ok(payload) = load_verified(&p) {
            let label = format!(
                "Slot {slot}: Day {} {:?} | {}g | {}",
                payload.clock.day, payload.clock.season, payload.gold, payload.current_map
            );
            out.push(SaveSlotSummary {
                slot,
                exists: true,
                day: payload.clock.day,
                season: payload.clock.season,
                gold: payload.gold,
                zone: payload.current_map,
                label,
            });
        } else {
            out.push(SaveSlotSummary {
                slot,
                exists: false,
                day: 1,
                season: Season::Spring,
                gold: 0,
                zone: String::new(),
                label: format!("Slot {slot}: Empty Slot"),
            });
        }
    }
    out
}

/// Phase lifecycle of the cozy creek fishing mini-game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FishingPhase {
    Idle,
    Casting,
    WaitingBite,
    BiteAlert,
    Reeling,
    Caught,
    Escaped,
}

impl Default for FishingPhase {
    fn default() -> Self {
        Self::Idle
    }
}

/// Stardew-style vertical tension bar fishing state machine (`W2D-18`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FishingMiniGame {
    pub phase: FishingPhase,
    pub bobber_pos: [f32; 2],
    pub timer: f32,
    pub bite_delay: f32,
    pub bar_pos: f32,
    pub bar_vel: f32,
    pub bar_height: f32,
    pub fish_pos: f32,
    pub fish_vel: f32,
    pub fish_id: String,
    pub progress: f32,
    pub rng_state: u64,
    pub last_caught: Option<String>,
}

impl Default for FishingMiniGame {
    fn default() -> Self {
        Self::new()
    }
}

impl FishingMiniGame {
    pub fn new() -> Self {
        Self {
            phase: FishingPhase::Idle,
            bobber_pos: [0.0, 0.0],
            timer: 0.0,
            bite_delay: 0.65,
            bar_pos: 0.35,
            bar_vel: 0.0,
            bar_height: 0.28,
            fish_pos: 0.45,
            fish_vel: 0.0,
            fish_id: "river_carp".into(),
            progress: 0.30,
            rng_state: 1,
            last_caught: None,
        }
    }

    pub fn cast(&mut self, bobber_pos: [f32; 2], seed: u64, fish_id: impl Into<String>) {
        self.phase = FishingPhase::Casting;
        self.bobber_pos = bobber_pos;
        self.timer = 0.0;
        self.bite_delay = 0.65;
        self.bar_pos = 0.35;
        self.bar_vel = 0.0;
        self.bar_height = 0.28;
        self.fish_pos = 0.45;
        self.fish_vel = 0.0;
        self.fish_id = fish_id.into();
        self.progress = 0.30;
        self.rng_state = seed.max(1);
        self.last_caught = None;
    }

    pub fn hook_bite(&mut self) -> bool {
        if self.phase == FishingPhase::BiteAlert {
            self.phase = FishingPhase::Reeling;
            self.timer = 0.0;
            true
        } else {
            false
        }
    }

    pub fn cancel(&mut self) {
        self.phase = FishingPhase::Idle;
        self.timer = 0.0;
        self.bar_vel = 0.0;
    }

    fn next_rand(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng_state >> 40) as u32) as f32 / ((1u32 << 24) as f32)
    }

    pub fn step(&mut self, dt: f32, hold_reel: bool) -> FishingPhase {
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return self.phase;
        }
        self.timer += dt;
        match self.phase {
            FishingPhase::Idle | FishingPhase::Caught | FishingPhase::Escaped => {}
            FishingPhase::Casting => {
                if self.timer >= 0.25 {
                    self.phase = FishingPhase::WaitingBite;
                    self.timer = 0.0;
                }
            }
            FishingPhase::WaitingBite => {
                if self.timer >= self.bite_delay {
                    self.phase = FishingPhase::BiteAlert;
                    self.timer = 0.0;
                }
            }
            FishingPhase::BiteAlert => {
                if hold_reel {
                    self.phase = FishingPhase::Reeling;
                    self.timer = 0.0;
                } else if self.timer >= 2.5 {
                    self.phase = FishingPhase::Escaped;
                }
            }
            FishingPhase::Reeling => {
                let accel = if hold_reel { 2.4 } else { -1.9 };
                self.bar_vel = (self.bar_vel + accel * dt).clamp(-1.8, 1.8);
                let max_bar = (1.0 - self.bar_height).max(0.0);
                self.bar_pos += self.bar_vel * dt;
                if self.bar_pos <= 0.0 {
                    self.bar_pos = 0.0;
                    self.bar_vel = self.bar_vel.max(0.0);
                } else if self.bar_pos >= max_bar {
                    self.bar_pos = max_bar;
                    self.bar_vel = self.bar_vel.min(0.0);
                }

                // Gentle bounded random walk centered around mid-track for approachable reel play.
                let r = self.next_rand() - 0.5;
                let center_pull = (0.45 - self.fish_pos) * 0.65;
                self.fish_vel = (self.fish_vel * 0.90 + (r * 0.9 + center_pull) * dt).clamp(-0.65, 0.65);
                self.fish_pos = (self.fish_pos + self.fish_vel * dt).clamp(0.05, 0.90);

                let in_bar =
                    self.fish_pos >= self.bar_pos && self.fish_pos <= self.bar_pos + self.bar_height;
                if in_bar {
                    self.progress += 0.36 * dt;
                } else {
                    self.progress -= 0.22 * dt;
                }
                if self.progress >= 1.0 {
                    self.progress = 1.0;
                    self.last_caught = Some(self.fish_id.clone());
                    self.phase = FishingPhase::Caught;
                } else if self.progress <= 0.0 {
                    self.progress = 0.0;
                    self.phase = FishingPhase::Escaped;
                }
            }
        }
        self.phase
    }
}

/// NPC reaction tier for a gifted item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GiftPreference {
    Loved,
    Liked,
    Neutral,
    Disliked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftResult {
    pub npc_id: String,
    pub item_id: String,
    pub preference: GiftPreference,
    pub delta_points: i32,
    pub total_points: i32,
    pub hearts: u8,
    pub already_gifted_today: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcRelationship {
    pub npc_id: String,
    pub display_name: String,
    pub points: i32,
    pub gifted_today: bool,
    pub loved: Vec<String>,
    pub liked: Vec<String>,
    pub disliked: Vec<String>,
}

/// NPC friendship points (0..=1000 -> 0..=10 hearts) and daily gift tracking.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendshipBook {
    pub npcs: BTreeMap<String, NpcRelationship>,
}

impl FriendshipBook {
    pub fn hearts(points: i32) -> u8 {
        (points.clamp(0, 1000) / 100) as u8
    }

    pub fn register_npc(
        &mut self,
        npc_id: impl Into<String>,
        display_name: impl Into<String>,
        loved: &[&str],
        liked: &[&str],
        disliked: &[&str],
    ) {
        let id = npc_id.into();
        self.npcs.insert(
            id.clone(),
            NpcRelationship {
                npc_id: id,
                display_name: display_name.into(),
                points: 0,
                gifted_today: false,
                loved: loved.iter().map(|s| (*s).to_string()).collect(),
                liked: liked.iter().map(|s| (*s).to_string()).collect(),
                disliked: disliked.iter().map(|s| (*s).to_string()).collect(),
            },
        );
    }

    pub fn give_gift(&mut self, npc_id: &str, item_id: &str) -> Result<GiftResult, String> {
        let npc = self
            .npcs
            .get_mut(npc_id)
            .ok_or_else(|| format!("friendship: unknown npc {npc_id:?}"))?;
        let pref = if npc.loved.iter().any(|x| x == item_id) {
            GiftPreference::Loved
        } else if npc.liked.iter().any(|x| x == item_id) {
            GiftPreference::Liked
        } else if npc.disliked.iter().any(|x| x == item_id) {
            GiftPreference::Disliked
        } else {
            GiftPreference::Neutral
        };
        if npc.gifted_today {
            return Ok(GiftResult {
                npc_id: npc_id.to_string(),
                item_id: item_id.to_string(),
                preference: pref,
                delta_points: 0,
                total_points: npc.points,
                hearts: Self::hearts(npc.points),
                already_gifted_today: true,
            });
        }
        let delta = match pref {
            GiftPreference::Loved => 100,
            GiftPreference::Liked => 50,
            GiftPreference::Neutral => 20,
            GiftPreference::Disliked => -20,
        };
        npc.points = (npc.points + delta).clamp(0, 1000);
        npc.gifted_today = true;
        Ok(GiftResult {
            npc_id: npc_id.to_string(),
            item_id: item_id.to_string(),
            preference: pref,
            delta_points: delta,
            total_points: npc.points,
            hearts: Self::hearts(npc.points),
            already_gifted_today: false,
        })
    }

    pub fn reset_daily_gifts(&mut self) {
        for npc in self.npcs.values_mut() {
            npc.gifted_today = false;
        }
    }

    pub fn hearts_of(&self, npc_id: &str) -> u8 {
        self.npcs
            .get(npc_id)
            .map(|n| Self::hearts(n.points))
            .unwrap_or(0)
    }

    pub fn points_map(&self) -> BTreeMap<String, i32> {
        self.npcs
            .iter()
            .map(|(k, v)| (k.clone(), v.points))
            .collect()
    }

    pub fn apply_points_map(&mut self, pts: &BTreeMap<String, i32>) {
        for (k, &v) in pts {
            if let Some(n) = self.npcs.get_mut(k) {
                n.points = v.clamp(0, 1000);
            }
        }
    }
}

/// Single trackable village task with counter progress and gold reward.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestEntry {
    pub id: String,
    pub title: String,
    pub description: String,
    pub goal_count: u32,
    pub progress: u32,
    pub reward_gold: u64,
    pub claimed: bool,
}

impl QuestEntry {
    pub fn is_complete(&self) -> bool {
        self.progress >= self.goal_count
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestLog {
    pub entries: Vec<QuestEntry>,
}

impl QuestLog {
    pub fn add(&mut self, entry: QuestEntry) {
        self.entries.push(entry);
    }

    pub fn advance(&mut self, id: &str, delta: u32) -> bool {
        let Some(q) = self.entries.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        let next = (q.progress.saturating_add(delta)).min(q.goal_count);
        let changed = next != q.progress;
        q.progress = next;
        changed
    }

    pub fn claim(&mut self, id: &str) -> Option<u64> {
        let q = self.entries.iter_mut().find(|e| e.id == id)?;
        if q.is_complete() && !q.claimed {
            q.claimed = true;
            Some(q.reward_gold)
        } else {
            None
        }
    }

    pub fn completed_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_complete()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay2d::{save_atomic, Container, SaveV2Payload, WorldClock};
    use std::collections::BTreeSet;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn ui_focus_nav_wraps_2d_and_clamps() {
        let mut nav = UiFocusNav::new(6, 3);
        nav.move_dir(1, 0);
        assert_eq!(nav.selected, 1);
        nav.move_dir(0, 1);
        assert_eq!(nav.selected, 4);
        nav.move_dir(-2, -1);
        assert_eq!(nav.selected, 5);
        nav.select(99);
        assert_eq!(nav.selected, 5);
        nav.set_count(3);
        assert_eq!(nav.selected, 2);
    }

    #[test]
    fn save_slots_list_reads_verified_slot_and_reports_empty() {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("agp_ui_menu_slots_{stamp}"));
        std::fs::create_dir_all(&dir).unwrap();

        let payload = SaveV2Payload {
            clock: WorldClock {
                year: 1,
                season: Season::Autumn,
                day: 5,
                minutes_of_day: 540,
                weather: super::super::Weather::Sunny,
            },
            gold: 420,
            current_map: "farm".into(),
            player_pos: [10.0, 12.0],
            backpack: Container::new(27),
            shipping_bin: Container::new(12),
            machines: Vec::new(),
            dialogue_flags: BTreeSet::new(),
            npc_friendship: BTreeMap::new(),
            npc_positions: BTreeMap::new(),
        };
        save_atomic(&save_slot_path(&dir, 2), &payload).unwrap();

        let slots = list_save_slots(&dir, 3);
        assert_eq!(slots.len(), 3);
        assert!(!slots[0].exists);
        assert!(slots[1].exists);
        assert_eq!(slots[1].day, 5);
        assert_eq!(slots[1].season, Season::Autumn);
        assert_eq!(slots[1].gold, 420);
        assert!(!slots[2].exists);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fishing_minigame_cast_bite_and_catch_flow() {
        let mut fg = FishingMiniGame::new();
        fg.cast([25.0, 12.0], 7, "golden_koi");
        assert_eq!(fg.phase, FishingPhase::Casting);
        for _ in 0..4 {
            fg.step(0.1, false);
        }
        assert_eq!(fg.phase, FishingPhase::WaitingBite);
        for _ in 0..8 {
            fg.step(0.1, false);
        }
        assert_eq!(fg.phase, FishingPhase::BiteAlert);
        assert!(fg.hook_bite());
        assert_eq!(fg.phase, FishingPhase::Reeling);
        for _ in 0..80 {
            let hold = fg.bar_pos + fg.bar_height * 0.5 < fg.fish_pos;
            if fg.step(0.05, hold) == FishingPhase::Caught {
                break;
            }
        }
        assert_eq!(fg.phase, FishingPhase::Caught);
        assert_eq!(fg.last_caught.as_deref(), Some("golden_koi"));
    }

    #[test]
    fn fishing_minigame_times_out_or_escapes_if_unattended() {
        let mut fg = FishingMiniGame::new();
        fg.cast([1.0, 1.0], 3, "river_carp");
        for _ in 0..45 {
            fg.step(0.1, false);
        }
        assert_eq!(fg.phase, FishingPhase::Escaped);
    }

    #[test]
    fn friendship_book_tiers_daily_limit_and_reset() {
        let mut book = FriendshipBook::default();
        book.register_npc("elder", "Lin Bo", &["golden_koi"], &["radish"], &["slime_gel"]);

        let r1 = book.give_gift("elder", "golden_koi").unwrap();
        assert_eq!(r1.preference, GiftPreference::Loved);
        assert_eq!(r1.delta_points, 100);
        assert_eq!(r1.hearts, 1);

        let r_dup = book.give_gift("elder", "radish").unwrap();
        assert!(r_dup.already_gifted_today);
        assert_eq!(r_dup.delta_points, 0);

        book.reset_daily_gifts();
        let r2 = book.give_gift("elder", "slime_gel").unwrap();
        assert_eq!(r2.preference, GiftPreference::Disliked);
        assert_eq!(r2.total_points, 80);
        assert_eq!(book.hearts_of("elder"), 0);
    }

    #[test]
    fn quest_log_advances_and_claims_reward_once() {
        let mut log = QuestLog::default();
        log.add(QuestEntry {
            id: "catch_fish".into(),
            title: "Creek Angler".into(),
            description: "Catch 2 fish".into(),
            goal_count: 2,
            progress: 0,
            reward_gold: 150,
            claimed: false,
        });
        assert!(log.claim("catch_fish").is_none());
        assert!(log.advance("catch_fish", 1));
        assert_eq!(log.completed_count(), 0);
        assert!(log.advance("catch_fish", 5));
        assert_eq!(log.completed_count(), 1);
        assert_eq!(log.claim("catch_fish"), Some(150));
        assert_eq!(log.claim("catch_fish"), None);
    }
}
