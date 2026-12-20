//! World clock (seasons/weather/time), multi-map Warp portals, NPC daily
//! schedules following `AStarGrid2d`, branching dialogue trees, and atomic
//! SHA-256 verified Save v2 snapshots.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::astar::AStarGrid2d;
use super::inventory::{Container, MachineInstance};
use crate::renderer::capture::sha256_hex;

pub const SAVE_V2_SCHEMA: &str = "age.save2d/2";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    #[default]
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn next(self) -> Self {
        match self {
            Self::Spring => Self::Summer,
            Self::Summer => Self::Autumn,
            Self::Autumn => Self::Winter,
            Self::Winter => Self::Spring,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    #[default]
    Sunny,
    Rain,
    Breeze,
    Snow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    #[default]
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    pub fn from_day(day: u32) -> Self {
        match (day.saturating_sub(1)) % 7 {
            0 => Self::Mon,
            1 => Self::Tue,
            2 => Self::Wed,
            3 => Self::Thu,
            4 => Self::Fri,
            5 => Self::Sat,
            _ => Self::Sun,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldClock {
    #[serde(default = "default_year")]
    pub year: u32,
    #[serde(default)]
    pub season: Season,
    #[serde(default = "default_day")]
    pub day: u32,
    #[serde(default = "default_start_minute")]
    pub minutes_of_day: u32,
    #[serde(default)]
    pub weather: Weather,
}

fn default_year() -> u32 {
    1
}

fn default_day() -> u32 {
    1
}

fn default_start_minute() -> u32 {
    360 // 06:00
}

impl Default for WorldClock {
    fn default() -> Self {
        Self {
            year: 1,
            season: Season::Spring,
            day: 1,
            minutes_of_day: 360,
            weather: Weather::Sunny,
        }
    }
}

impl WorldClock {
    pub fn weekday(&self) -> Weekday {
        Weekday::from_day(self.day)
    }

    pub fn advance_minutes(&mut self, delta: u32) {
        self.minutes_of_day += delta;
        while self.minutes_of_day >= 1440 {
            self.minutes_of_day -= 1440;
            self.advance_one_day(self.day as u64 * 17 + self.year as u64);
        }
    }

    fn advance_one_day(&mut self, weather_seed: u64) {
        self.day += 1;
        if self.day > 28 {
            self.day = 1;
            let next_season = self.season.next();
            if next_season == Season::Spring {
                self.year += 1;
            }
            self.season = next_season;
        }
        self.weather = match (self.season, weather_seed % 4) {
            (Season::Winter, 0) => Weather::Snow,
            (Season::Winter, _) => Weather::Breeze,
            (_, 0) => Weather::Rain,
            (_, 1) => Weather::Breeze,
            _ => Weather::Sunny,
        };
    }

    /// Sleeps until `06:00` the next day, returning elapsed night minutes (for machines/crops).
    pub fn sleep_to_next_day(&mut self, weather_seed: u64) -> u32 {
        let rem = if self.minutes_of_day <= 1440 {
            1440 - self.minutes_of_day
        } else {
            0
        };
        self.minutes_of_day = 360;
        self.advance_one_day(weather_seed);
        rem + 360
    }

    /// Normalized `[0.0..1.0)` fraction of day aligned with [`crate::render2d::CanvasModulate`].
    pub fn time_of_day_01(&self) -> f32 {
        (self.minutes_of_day % 1440) as f32 / 1440.0
    }

    pub fn formatted_time(&self) -> String {
        let h = (self.minutes_of_day / 60) % 24;
        let m = self.minutes_of_day % 60;
        format!("Y{} {} D{:02} {:02}:{:02}", self.year, self.season.label(), self.day, h, m)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarpPortal {
    pub id: String,
    pub from_map: String,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub to_map: String,
    pub target_pos: [f32; 2],
}

pub fn check_warp<'a>(
    portals: &'a [WarpPortal],
    current_map: &str,
    pos: [f32; 2],
) -> Option<&'a WarpPortal> {
    portals.iter().find(|p| {
        p.from_map == current_map
            && pos[0] >= p.min[0]
            && pos[0] <= p.max[0]
            && pos[1] >= p.min[1]
            && pos[1] <= p.max[1]
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpcScheduleEntry {
    pub start_minute: u32,
    pub map_id: String,
    pub target_cell: [i32; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpcAgent {
    pub id: String,
    pub name: String,
    pub atlas: String,
    pub rect: [u32; 4],
    #[serde(default = "default_size_npc")]
    pub size: [f32; 2],
    pub map_id: String,
    pub pos: [f32; 2],
    #[serde(default = "default_npc_speed")]
    pub speed: f32,
    #[serde(default)]
    pub friendship: i32,
    #[serde(default)]
    pub schedule: Vec<NpcScheduleEntry>,
    #[serde(skip)]
    pub current_path: Vec<[i32; 2]>,
    #[serde(skip)]
    path_cursor: usize,
    #[serde(skip)]
    active_goal: Option<(String, [i32; 2])>,
}

fn default_size_npc() -> [f32; 2] {
    [1.0, 1.4]
}

fn default_npc_speed() -> f32 {
    2.4
}

impl NpcAgent {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        atlas: impl Into<String>,
        rect: [u32; 4],
        map_id: impl Into<String>,
        pos: [f32; 2],
        speed: f32,
        schedule: Vec<NpcScheduleEntry>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            atlas: atlas.into(),
            rect,
            size: default_size_npc(),
            map_id: map_id.into(),
            pos,
            speed,
            friendship: 0,
            schedule,
            current_path: Vec::new(),
            path_cursor: 0,
            active_goal: None,
        }
    }

    pub fn active_schedule(&self, clock: &WorldClock) -> Option<&NpcScheduleEntry> {
        self.schedule
            .iter()
            .filter(|e| e.start_minute <= clock.minutes_of_day)
            .max_by_key(|e| e.start_minute)
            .or_else(|| self.schedule.first())
    }

    pub fn step_schedule(
        &mut self,
        clock: &WorldClock,
        grids: &BTreeMap<String, AStarGrid2d>,
        dt: f32,
    ) {
        let Some(entry) = self.active_schedule(clock).cloned() else {
            return;
        };
        if entry.map_id != self.map_id {
            self.map_id = entry.map_id.clone();
            self.pos = [
                entry.target_cell[0] as f32 + 0.5,
                entry.target_cell[1] as f32 + 0.5,
            ];
            self.current_path.clear();
            self.path_cursor = 0;
            self.active_goal = Some((entry.map_id, entry.target_cell));
            return;
        }
        let goal_key = (entry.map_id.clone(), entry.target_cell);
        if self.active_goal.as_ref() != Some(&goal_key) {
            self.active_goal = Some(goal_key);
            self.path_cursor = 0;
            self.current_path.clear();
            if let Some(grid) = grids.get(&self.map_id) {
                let start = [self.pos[0].floor() as i32, self.pos[1].floor() as i32];
                if let Some(path) = grid.find_path(start, entry.target_cell) {
                    self.current_path = path;
                    self.path_cursor = usize::from(self.current_path.len() > 1);
                }
            }
        }

        if self.path_cursor >= self.current_path.len() {
            return;
        }
        let mut budget = self.speed.max(0.0) * dt.max(0.0);
        while budget > 1e-5 && self.path_cursor < self.current_path.len() {
            let cell = self.current_path[self.path_cursor];
            let target = [cell[0] as f32 + 0.5, cell[1] as f32 + 0.5];
            let dx = target[0] - self.pos[0];
            let dy = target[1] - self.pos[1];
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= budget {
                self.pos = target;
                budget -= dist;
                self.path_cursor += 1;
            } else {
                self.pos[0] += dx / dist * budget;
                self.pos[1] += dy / dist * budget;
                budget = 0.0;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DialogueEffect {
    SetFlag { flag: String },
    FriendshipDelta { delta: i32 },
    GiveItem { item_id: String, count: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueChoice {
    pub text: String,
    #[serde(default)]
    pub next_node: Option<String>,
    #[serde(default)]
    pub require_flag: Option<String>,
    #[serde(default)]
    pub effects: Vec<DialogueEffect>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueNode {
    pub id: String,
    pub speaker: String,
    pub text: String,
    #[serde(default)]
    pub choices: Vec<DialogueChoice>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueTree {
    pub root: String,
    pub nodes: BTreeMap<String, DialogueNode>,
}

#[derive(Clone, Debug)]
pub struct DialogueSession {
    pub npc_id: String,
    pub tree: DialogueTree,
    pub current_node: String,
    pub active: bool,
}

impl DialogueSession {
    pub fn start(npc_id: impl Into<String>, tree: DialogueTree) -> Self {
        let root = tree.root.clone();
        let active = tree.nodes.contains_key(&root);
        Self {
            npc_id: npc_id.into(),
            tree,
            current_node: root,
            active,
        }
    }

    pub fn node(&self) -> Option<&DialogueNode> {
        if !self.active {
            return None;
        }
        self.tree.nodes.get(&self.current_node)
    }

    pub fn available_choices<'a>(&'a self, flags: &BTreeSet<String>) -> Vec<&'a DialogueChoice> {
        let Some(node) = self.node() else {
            return Vec::new();
        };
        node.choices
            .iter()
            .filter(|c| match &c.require_flag {
                Some(f) => flags.contains(f),
                None => true,
            })
            .collect()
    }

    pub fn choose(
        &mut self,
        choice_idx: usize,
        flags: &mut BTreeSet<String>,
    ) -> Result<Vec<DialogueEffect>, String> {
        let choices = self
            .available_choices(flags)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let chosen = choices
            .get(choice_idx)
            .ok_or_else(|| format!("dialogue choice {choice_idx} out of range"))?;
        for eff in &chosen.effects {
            if let DialogueEffect::SetFlag { flag } = eff {
                flags.insert(flag.clone());
            }
        }
        if let Some(next) = &chosen.next_node {
            if self.tree.nodes.contains_key(next) {
                self.current_node = next.clone();
            } else {
                self.active = false;
            }
        } else {
            self.active = false;
        }
        Ok(chosen.effects.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveV2Payload {
    pub clock: WorldClock,
    pub gold: u64,
    pub current_map: String,
    pub player_pos: [f32; 2],
    pub backpack: Container,
    pub shipping_bin: Container,
    #[serde(default)]
    pub machines: Vec<MachineInstance>,
    #[serde(default)]
    pub dialogue_flags: BTreeSet<String>,
    #[serde(default)]
    pub npc_friendship: BTreeMap<String, i32>,
    #[serde(default)]
    pub npc_positions: BTreeMap<String, [f32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveV2Doc {
    pub schema: String,
    pub sha256: String,
    pub payload: SaveV2Payload,
    /// Optional game-specific state included in the world checksum.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, String>,
}

fn save_digest(payload: &SaveV2Payload, ext: &BTreeMap<String, String>) -> Result<String, String> {
    // Preserve the exact byte representation of every pre-extension save.
    let raw = if ext.is_empty() {
        serde_json::to_vec(payload)
    } else {
        serde_json::to_vec(&(payload, ext))
    }
    .map_err(|e| format!("save_v2 serialize payload: {e}"))?;
    Ok(sha256_hex(&raw))
}

/// Atomically writes a checksummed [`SaveV2Doc`] (`write .tmp` -> replace target).
pub fn save_atomic(path: &Path, payload: &SaveV2Payload) -> Result<String, String> {
    save_atomic_extended(path, payload, BTreeMap::new())
}

pub fn save_atomic_extended(
    path: &Path,
    payload: &SaveV2Payload,
    extensions: BTreeMap<String, String>,
) -> Result<String, String> {
    let sha = save_digest(payload, &extensions)?;
    let doc = SaveV2Doc {
        extensions,
        schema: SAVE_V2_SCHEMA.to_string(),
        sha256: sha.clone(),
        payload: payload.clone(),
    };
    let doc_bytes = serde_json::to_vec_pretty(&doc).map_err(|e| format!("save_v2 doc: {e}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("save_v2 mkdir: {e}"))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, &doc_bytes).map_err(|e| format!("save_v2 write tmp: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path).map_err(|e| format!("save_v2 rename: {e}"))?;
    Ok(sha)
}

/// Reads and SHA-256 validates a [`SaveV2Doc`], rejecting any corrupted or tampered payload.
pub fn load_verified(path: &Path) -> Result<SaveV2Payload, String> {
    Ok(load_verified_extended(path)?.payload)
}

pub fn load_verified_extended(path: &Path) -> Result<SaveV2Doc, String> {
    let raw = fs::read(path).map_err(|e| format!("load_v2 read {}: {e}", path.display()))?;
    let doc: SaveV2Doc =
        serde_json::from_slice(&raw).map_err(|e| format!("load_v2 parse: {e}"))?;
    if doc.schema != SAVE_V2_SCHEMA {
        return Err(format!(
            "load_v2 schema mismatch: expected {SAVE_V2_SCHEMA}, got {}",
            doc.schema
        ));
    }
    let actual_sha = save_digest(&doc.payload, &doc.extensions)?;
    if actual_sha != doc.sha256 {
        return Err(format!(
            "load_v2 checksum mismatch: expected {}, got {actual_sha}",
            doc.sha256
        ));
    }
    Ok(doc)
}
