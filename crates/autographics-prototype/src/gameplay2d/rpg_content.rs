//! Phase 12 RPG Content Hub (`D-2D-38` .. `D-2D-41`):
//! - Branching Dialogue Graphs with conditions, effects, portrait emotions, camera/voice cues,
//!   static topology validation, and deterministic offline AI persona/bilingual polish (`D-2D-38`).
//! - Multi-stage branching Quest DAG with cycle detection and Minimap/world waypoints (`D-2D-39`).
//! - Declarative Skill Timelines with mana, cooldowns, projectile/AOE/status/hitstop tracks (`D-2D-40`).
//! - Equipment Slots, Affixes, Set Bonuses (`PaperDollRig` sync) & SplitMix64 Pity Loot Tables (`D-2D-41`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::gameplay2d::{StatBlock2d, StatusEffectKind};
use crate::render2d::{PaperDollRig, PaperDollSlot};

// ---------------------------------------------------------------------------
// D-2D-38: Dialogue Graph & AI Dialogue Assistant
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortraitEmotion {
    #[default]
    Neutral,
    Happy,
    Angry,
    Sad,
    Surprised,
    Thinking,
}

impl PortraitEmotion {
    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::Happy => "Happy",
            Self::Angry => "Angry",
            Self::Sad => "Sad",
            Self::Surprised => "Surprised",
            Self::Thinking => "Thinking",
        }
    }

    pub fn badge_color(self) -> [f32; 4] {
        match self {
            Self::Neutral => [0.78, 0.84, 0.94, 1.0],
            Self::Happy => [0.42, 0.92, 0.56, 1.0],
            Self::Angry => [0.98, 0.36, 0.32, 1.0],
            Self::Sad => [0.44, 0.68, 0.96, 1.0],
            Self::Surprised => [1.0, 0.82, 0.32, 1.0],
            Self::Thinking => [0.76, 0.62, 0.98, 1.0],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DialogueCondition {
    FlagSet { key: String },
    FlagEquals { key: String, value: String },
    MinGold { amount: u64 },
    HasItem { item: String, count: u32 },
    QuestStage { quest_id: String, stage_id: String },
}

impl DialogueCondition {
    pub fn evaluate(
        &self,
        flags: &BTreeMap<String, String>,
        gold: u64,
        items: &BTreeMap<String, u32>,
        quest_stages: &BTreeMap<String, String>,
    ) -> bool {
        match self {
            Self::FlagSet { key } => flags.contains_key(key),
            Self::FlagEquals { key, value } => flags.get(key) == Some(value),
            Self::MinGold { amount } => gold >= *amount,
            Self::HasItem { item, count } => items.get(item).copied().unwrap_or(0) >= *count,
            Self::QuestStage { quest_id, stage_id } => {
                quest_stages.get(quest_id) == Some(stage_id)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DialogueGraphEffect {
    SetFlag { key: String, value: String },
    AddGold { delta: i64 },
    GiveItem { item: String, count: u32 },
    StartQuest { quest_id: String },
    AdvanceQuest {
        quest_id: String,
        objective_id: String,
        delta: u32,
    },
    PlayVoice { clip: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DialogueGraphChoice {
    pub label: String,
    #[serde(default)]
    pub next_node: Option<String>,
    #[serde(default)]
    pub condition: Option<DialogueCondition>,
    #[serde(default)]
    pub effects: Vec<DialogueGraphEffect>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DialogueGraphNode {
    pub id: String,
    pub speaker: String,
    #[serde(default)]
    pub portrait_atlas: Option<String>,
    #[serde(default)]
    pub portrait_rect: Option<[u32; 4]>,
    #[serde(default)]
    pub emotion: PortraitEmotion,
    pub text: String,
    #[serde(default)]
    pub voice_clip: Option<String>,
    #[serde(default)]
    pub camera_focus: Option<[f32; 2]>,
    #[serde(default)]
    pub camera_zoom: Option<f32>,
    #[serde(default)]
    pub choices: Vec<DialogueGraphChoice>,
    #[serde(default)]
    pub next_node: Option<String>,
    #[serde(default)]
    pub pos_hint: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DialogueGraph2d {
    pub id: String,
    pub entry_node: String,
    #[serde(default)]
    pub nodes: BTreeMap<String, DialogueGraphNode>,
}

impl DialogueGraph2d {
    /// Validates graph integrity: entry existence, dangling targets, empty fields,
    /// unreachable orphan nodes, and exitless strongly connected / closed loops.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if !self.nodes.contains_key(&self.entry_node) {
            issues.push(format!(
                "dialogue '{}' missing entry_node '{}'",
                self.id, self.entry_node
            ));
            return issues;
        }

        for (nid, node) in &self.nodes {
            if node.speaker.trim().is_empty() {
                issues.push(format!("dialogue '{}' node '{}' has empty speaker", self.id, nid));
            }
            if node.text.trim().is_empty() {
                issues.push(format!("dialogue '{}' node '{}' has empty text", self.id, nid));
            }
            if let Some(next) = &node.next_node {
                if !self.nodes.contains_key(next) {
                    issues.push(format!(
                        "dialogue '{}' node '{}' references missing next_node '{}'",
                        self.id, nid, next
                    ));
                }
            }
            for (ci, ch) in node.choices.iter().enumerate() {
                if let Some(next) = &ch.next_node {
                    if !self.nodes.contains_key(next) {
                        issues.push(format!(
                            "dialogue '{}' node '{}' choice[{}] references missing target '{}'",
                            self.id, nid, ci, next
                        ));
                    }
                }
            }
        }

        // Reachability BFS from entry_node
        let mut visited = BTreeSet::new();
        let mut q = VecDeque::new();
        visited.insert(self.entry_node.clone());
        q.push_back(self.entry_node.clone());
        while let Some(cur) = q.pop_front() {
            if let Some(node) = self.nodes.get(&cur) {
                if let Some(n) = &node.next_node {
                    if self.nodes.contains_key(n) && visited.insert(n.clone()) {
                        q.push_back(n.clone());
                    }
                }
                for ch in &node.choices {
                    if let Some(n) = &ch.next_node {
                        if self.nodes.contains_key(n) && visited.insert(n.clone()) {
                            q.push_back(n.clone());
                        }
                    }
                }
            }
        }
        for nid in self.nodes.keys() {
            if !visited.contains(nid) {
                issues.push(format!(
                    "dialogue '{}' node '{}' is unreachable (orphan)",
                    self.id, nid
                ));
            }
        }

        // Exit reachability check (detect exitless infinite dialogue loops)
        let has_terminal_node = self.nodes.values().any(|n| {
            n.next_node.is_none()
                && (n.choices.is_empty() || n.choices.iter().any(|c| c.next_node.is_none()))
        });
        if !has_terminal_node {
            issues.push(format!(
                "dialogue '{}' has an exitless cycle (no terminal node or exit choice)",
                self.id
            ));
        }

        issues
    }
}

#[derive(Clone, Debug, Default)]
pub struct DialogueGraphRunner {
    pub graph_id: Option<String>,
    pub current_node_id: Option<String>,
    pub visited_nodes: usize,
    pub active_speaker: String,
    pub active_text: String,
    pub active_emotion: PortraitEmotion,
    pub last_voice: Option<String>,
    pub active_choices: Vec<(usize, DialogueGraphChoice)>,
    pub finished: bool,
}

impl DialogueGraphRunner {
    pub fn start(
        &mut self,
        graph: &DialogueGraph2d,
        flags: &BTreeMap<String, String>,
        gold: u64,
        items: &BTreeMap<String, u32>,
        quest_stages: &BTreeMap<String, String>,
    ) -> bool {
        if !graph.nodes.contains_key(&graph.entry_node) {
            return false;
        }
        self.graph_id = Some(graph.id.clone());
        self.finished = false;
        self.enter_node(graph, &graph.entry_node, flags, gold, items, quest_stages);
        true
    }

    fn enter_node(
        &mut self,
        graph: &DialogueGraph2d,
        node_id: &str,
        flags: &BTreeMap<String, String>,
        gold: u64,
        items: &BTreeMap<String, u32>,
        quest_stages: &BTreeMap<String, String>,
    ) {
        let Some(node) = graph.nodes.get(node_id) else {
            self.current_node_id = None;
            self.finished = true;
            return;
        };
        self.current_node_id = Some(node_id.to_string());
        self.visited_nodes += 1;
        self.active_speaker = node.speaker.clone();
        self.active_text = node.text.clone();
        self.active_emotion = node.emotion;
        if let Some(v) = &node.voice_clip {
            self.last_voice = Some(v.clone());
        }
        self.active_choices = self.available_choices(graph, flags, gold, items, quest_stages);
    }

    pub fn available_choices(
        &self,
        graph: &DialogueGraph2d,
        flags: &BTreeMap<String, String>,
        gold: u64,
        items: &BTreeMap<String, u32>,
        quest_stages: &BTreeMap<String, String>,
    ) -> Vec<(usize, DialogueGraphChoice)> {
        let Some(cur_id) = &self.current_node_id else {
            return Vec::new();
        };
        let Some(node) = graph.nodes.get(cur_id) else {
            return Vec::new();
        };
        node.choices
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.condition
                    .as_ref()
                    .is_none_or(|cond| cond.evaluate(flags, gold, items, quest_stages))
            })
            .map(|(i, c)| (i, c.clone()))
            .collect()
    }

    pub fn choose(
        &mut self,
        graph: &DialogueGraph2d,
        choice_idx: usize,
        flags: &BTreeMap<String, String>,
        gold: u64,
        items: &BTreeMap<String, u32>,
        quest_stages: &BTreeMap<String, String>,
    ) -> Vec<DialogueGraphEffect> {
        let Some(cur_id) = self.current_node_id.clone() else {
            return Vec::new();
        };
        let Some(node) = graph.nodes.get(&cur_id) else {
            self.finished = true;
            return Vec::new();
        };

        if node.choices.is_empty() {
            if let Some(next) = &node.next_node {
                self.enter_node(graph, next, flags, gold, items, quest_stages);
            } else {
                self.current_node_id = None;
                self.active_choices.clear();
                self.finished = true;
            }
            return Vec::new();
        }

        let avail = self.available_choices(graph, flags, gold, items, quest_stages);
        let picked = avail
            .get(choice_idx)
            .map(|(_, c)| c)
            .or_else(|| node.choices.get(choice_idx));
        let Some(ch) = picked else {
            return Vec::new();
        };
        if let Some(cond) = &ch.condition {
            if !cond.evaluate(flags, gold, items, quest_stages) {
                return Vec::new();
            }
        }
        let effects = ch.effects.clone();
        if let Some(next) = &ch.next_node {
            self.enter_node(graph, next, flags, gold, items, quest_stages);
        } else {
            self.current_node_id = None;
            self.active_choices.clear();
            self.finished = true;
        }
        effects
    }
}

/// Deterministic offline AI helper for persona expansion & EN/ZH dialogue polishing.
pub struct AiDialogueAssistant;

impl AiDialogueAssistant {
    pub fn expand_persona(
        speaker: &str,
        persona: &str,
        emotion: PortraitEmotion,
        base_text: &str,
    ) -> String {
        let opener = match persona.trim().to_ascii_lowercase().as_str() {
            "warm_elder" | "elder" => "Ah, young traveler—listen closely by the hearth.",
            "bold_knight" | "guardian" => "Steel holds steady! Hear my oath before the rift:",
            "mystic_smith" | "smith" => "By ember and starlight, the anvil remembers every blow.",
            _ => "Hear me well, friend:",
        };
        let beat = match emotion {
            PortraitEmotion::Happy => "(smiles warmly)",
            PortraitEmotion::Angry => "(narrows eyes sharply)",
            PortraitEmotion::Sad => "(lowers gaze quietly)",
            PortraitEmotion::Surprised => "(steps back in awe)",
            PortraitEmotion::Thinking => "(strokes chin thoughtfully)",
            PortraitEmotion::Neutral => "(nods calmly)",
        };
        format!("{speaker} {beat}: {opener} {base_text}")
    }

    pub fn polish_bilingual(
        speaker: &str,
        emotion: PortraitEmotion,
        base_en: &str,
    ) -> (String, String) {
        let en = format!("[{}] {}: \"{}\"", emotion.label(), speaker, base_en.trim());
        let zh_tag = match emotion {
            PortraitEmotion::Neutral => "平静",
            PortraitEmotion::Happy => "欣喜",
            PortraitEmotion::Angry => "怒意",
            PortraitEmotion::Sad => "低落",
            PortraitEmotion::Surprised => "惊叹",
            PortraitEmotion::Thinking => "沉思",
        };
        let zh = format!("[{zh_tag}] {speaker}：“{}”（星炉秘录润色）", base_en.trim());
        (en, zh)
    }
}

// ---------------------------------------------------------------------------
// D-2D-39: Multi-Stage Branching Quest DAG & Waypoints
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestObjectiveDef {
    pub id: String,
    pub label: String,
    #[serde(default = "default_one_u32")]
    pub target_count: u32,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub waypoint_pos: Option<[f32; 2]>,
}

fn default_one_u32() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestBranchRule {
    pub flag_key: String,
    pub flag_value: String,
    pub target_stage: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestStageDef {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub objectives: Vec<QuestObjectiveDef>,
    #[serde(default)]
    pub next_stage: Option<String>,
    #[serde(default)]
    pub branches: Vec<QuestBranchRule>,
    #[serde(default)]
    pub is_terminal: bool,
    #[serde(default)]
    pub reward_gold: u64,
    #[serde(default)]
    pub reward_items: Vec<(String, u32)>,
    #[serde(default)]
    pub waypoint_zone: Option<String>,
    #[serde(default)]
    pub waypoint_pos: Option<[f32; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QuestDagDef {
    pub id: String,
    pub title: String,
    pub entry_stage: String,
    #[serde(default)]
    pub stages: BTreeMap<String, QuestStageDef>,
}

impl QuestDagDef {
    /// Validates missing entry, broken stage references, and directed cycles via DFS.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if !self.stages.contains_key(&self.entry_stage) {
            issues.push(format!(
                "quest '{}' missing entry_stage '{}'",
                self.id, self.entry_stage
            ));
            return issues;
        }
        for (sid, st) in &self.stages {
            if let Some(next) = &st.next_stage {
                if !self.stages.contains_key(next) {
                    issues.push(format!(
                        "quest '{}' stage '{}' references missing next_stage '{}'",
                        self.id, sid, next
                    ));
                }
            }
            for br in &st.branches {
                if !self.stages.contains_key(&br.target_stage) {
                    issues.push(format!(
                        "quest '{}' stage '{}' branch references missing stage '{}'",
                        self.id, sid, br.target_stage
                    ));
                }
            }
        }

        // Cycle check via 3-color DFS (0=unvisited, 1=visiting, 2=done)
        let mut color: BTreeMap<String, u8> = BTreeMap::new();
        fn dfs(
            qid: &str,
            cur: &str,
            stages: &BTreeMap<String, QuestStageDef>,
            color: &mut BTreeMap<String, u8>,
            issues: &mut Vec<String>,
        ) {
            color.insert(cur.to_string(), 1);
            if let Some(st) = stages.get(cur) {
                let mut edges: Vec<&str> = Vec::new();
                if let Some(n) = &st.next_stage {
                    edges.push(n.as_str());
                }
                for br in &st.branches {
                    edges.push(br.target_stage.as_str());
                }
                for nxt in edges {
                    if !stages.contains_key(nxt) {
                        continue;
                    }
                    match color.get(nxt).copied().unwrap_or(0) {
                        1 => issues.push(format!(
                            "quest '{}' contains DAG cycle: '{}' -> '{}'",
                            qid, cur, nxt
                        )),
                        0 => dfs(qid, nxt, stages, color, issues),
                        _ => {}
                    }
                }
            }
            color.insert(cur.to_string(), 2);
        }
        dfs(&self.id, &self.entry_stage, &self.stages, &mut color, &mut issues);
        issues
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestDagState {
    pub quest_id: String,
    pub active_stage: String,
    pub objective_counts: BTreeMap<String, u32>,
    pub completed: bool,
    pub claimed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct QuestDagTracker {
    pub states: BTreeMap<String, QuestDagState>,
}

impl QuestDagTracker {
    pub fn start_quest(&mut self, def: &QuestDagDef) -> bool {
        if !def.stages.contains_key(&def.entry_stage) {
            return false;
        }
        if self.states.contains_key(&def.id) {
            return true;
        }
        self.states.insert(
            def.id.clone(),
            QuestDagState {
                quest_id: def.id.clone(),
                active_stage: def.entry_stage.clone(),
                objective_counts: BTreeMap::new(),
                completed: false,
                claimed: false,
            },
        );
        true
    }

    pub fn advance_objective(
        &mut self,
        def: &QuestDagDef,
        objective_id: &str,
        delta: u32,
        flags: &BTreeMap<String, String>,
    ) -> bool {
        let Some(state) = self.states.get_mut(&def.id) else {
            return false;
        };
        if state.completed {
            return false;
        }
        let Some(stage) = def.stages.get(&state.active_stage) else {
            return false;
        };
        let Some(obj) = stage.objectives.iter().find(|o| o.id == objective_id) else {
            return false;
        };
        let cur = state.objective_counts.entry(objective_id.to_string()).or_insert(0);
        *cur = (*cur + delta).min(obj.target_count);

        let all_req_done = stage.objectives.iter().all(|o| {
            o.optional
                || state.objective_counts.get(&o.id).copied().unwrap_or(0) >= o.target_count
        });
        if all_req_done {
            let branch_next = stage
                .branches
                .iter()
                .find(|br| flags.get(&br.flag_key) == Some(&br.flag_value))
                .map(|br| br.target_stage.clone());
            if let Some(next) = branch_next.or_else(|| stage.next_stage.clone()) {
                if let Some(next_def) = def.stages.get(&next) {
                    state.active_stage = next;
                    if next_def.is_terminal && next_def.objectives.is_empty() {
                        state.completed = true;
                    }
                } else {
                    state.completed = true;
                }
            } else {
                state.completed = true;
            }
        }
        true
    }

    pub fn apply_branch_flag(
        &mut self,
        def: &QuestDagDef,
        flag_key: &str,
        flag_val: &str,
    ) -> bool {
        let Some(state) = self.states.get_mut(&def.id) else {
            return false;
        };
        if state.completed {
            return false;
        }
        let Some(stage) = def.stages.get(&state.active_stage) else {
            return false;
        };
        let Some(br) = stage
            .branches
            .iter()
            .find(|b| b.flag_key == flag_key && b.flag_value == flag_val)
        else {
            return false;
        };
        if let Some(target_def) = def.stages.get(&br.target_stage) {
            state.active_stage = br.target_stage.clone();
            if target_def.is_terminal && target_def.objectives.is_empty() {
                state.completed = true;
            }
            return true;
        }
        false
    }

    pub fn claim_quest(&mut self, def: &QuestDagDef) -> Option<(u64, Vec<(String, u32)>)> {
        let state = self.states.get_mut(&def.id)?;
        if !state.completed || state.claimed {
            return None;
        }
        state.claimed = true;
        let st = def.stages.get(&state.active_stage)?;
        Some((st.reward_gold, st.reward_items.clone()))
    }

    pub fn active_waypoints(
        &self,
        defs: &BTreeMap<String, QuestDagDef>,
        zone: &str,
    ) -> Vec<(String, [f32; 2])> {
        let mut out = Vec::new();
        for (qid, state) in &self.states {
            if state.completed {
                continue;
            }
            let Some(def) = defs.get(qid) else {
                continue;
            };
            let Some(stage) = def.stages.get(&state.active_stage) else {
                continue;
            };
            let zone_ok = stage
                .waypoint_zone
                .as_deref()
                .is_none_or(|wz| wz == zone);
            if !zone_ok {
                continue;
            }
            let mut pushed = false;
            for obj in &stage.objectives {
                let done = state.objective_counts.get(&obj.id).copied().unwrap_or(0)
                    >= obj.target_count;
                if !done {
                    if let Some(pos) = obj.waypoint_pos {
                        out.push((format!("{qid}:{}", obj.id), pos));
                        pushed = true;
                        break;
                    }
                }
            }
            if !pushed {
                if let Some(pos) = stage.waypoint_pos {
                    out.push((qid.clone(), pos));
                }
            }
        }
        out
    }

    pub fn active_stage_map(&self) -> BTreeMap<String, String> {
        self.states
            .iter()
            .map(|(k, v)| (k.clone(), v.active_stage.clone()))
            .collect()
    }

    pub fn completed_count(&self) -> usize {
        self.states.values().filter(|s| s.completed).count()
    }
}

// ---------------------------------------------------------------------------
// D-2D-40: Declarative Skill Timeline Asset
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillEventKind {
    SpawnSlashArc {
        radius: f32,
        start_deg: f32,
        end_deg: f32,
        color: [f32; 4],
        damage: i32,
    },
    SpawnProjectile {
        speed: f32,
        radius: f32,
        damage: i32,
        color: [f32; 4],
        ttl_sec: f32,
    },
    AoeBurst {
        radius: f32,
        damage: i32,
        posture_damage: f32,
        color: [f32; 4],
    },
    ApplyStatus {
        status: StatusEffectKind,
        stacks: u32,
        dur_sec: f32,
    },
    Hitstop { sec: f32 },
    CameraShake { trauma: f32 },
    PlaySfx { clip: String },
    SpawnTelegraph { radius: f32, dur_sec: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillTimelineEvent {
    pub at_sec: f32,
    pub kind: SkillEventKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillTimelineDef {
    pub id: String,
    pub name: String,
    #[serde(default = "default_skill_cd")]
    pub cooldown_sec: f32,
    #[serde(default)]
    pub mana_cost: f32,
    #[serde(default)]
    pub stamina_cost: f32,
    #[serde(default = "default_skill_dur")]
    pub duration_sec: f32,
    #[serde(default)]
    pub events: Vec<SkillTimelineEvent>,
}

fn default_skill_cd() -> f32 {
    1.5
}

fn default_skill_dur() -> f32 {
    0.45
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSkillCast {
    pub skill_id: String,
    pub elapsed: f32,
    pub fired_indices: BTreeSet<usize>,
}

#[derive(Clone, Debug)]
pub struct SkillRuntimeState {
    pub mana: f32,
    pub max_mana: f32,
    pub mana_regen: f32,
    pub cooldowns: BTreeMap<String, f32>,
    pub active_casts: Vec<ActiveSkillCast>,
    pub casts_count: usize,
}

impl Default for SkillRuntimeState {
    fn default() -> Self {
        Self {
            mana: 100.0,
            max_mana: 100.0,
            mana_regen: 6.0,
            cooldowns: BTreeMap::new(),
            active_casts: Vec::new(),
            casts_count: 0,
        }
    }
}

impl SkillRuntimeState {
    pub fn can_cast(&self, def: &SkillTimelineDef) -> bool {
        let cd = self.cooldowns.get(&def.id).copied().unwrap_or(0.0);
        cd <= 0.001 && self.mana + 1e-4 >= def.mana_cost
    }

    pub fn cast(&mut self, def: &SkillTimelineDef) -> Result<(), String> {
        let cd = self.cooldowns.get(&def.id).copied().unwrap_or(0.0);
        if cd > 0.001 {
            return Err(format!("skill '{}' on cooldown ({cd:.2}s)", def.id));
        }
        if self.mana + 1e-4 < def.mana_cost {
            return Err(format!(
                "skill '{}' requires {:.1} mana (have {:.1})",
                def.id, def.mana_cost, self.mana
            ));
        }
        self.mana = (self.mana - def.mana_cost).max(0.0);
        self.cooldowns.insert(def.id.clone(), def.cooldown_sec.max(0.0));
        self.active_casts.push(ActiveSkillCast {
            skill_id: def.id.clone(),
            elapsed: 0.0,
            fired_indices: BTreeSet::new(),
        });
        self.casts_count += 1;
        Ok(())
    }

    pub fn step(
        &mut self,
        dt: f32,
        defs: &BTreeMap<String, SkillTimelineDef>,
    ) -> Vec<(String, SkillTimelineEvent)> {
        let step_dt = dt.max(0.0);
        self.mana = (self.mana + self.mana_regen * step_dt).min(self.max_mana);
        for cd in self.cooldowns.values_mut() {
            *cd = (*cd - step_dt).max(0.0);
        }

        let mut fired = Vec::new();
        for cast in &mut self.active_casts {
            cast.elapsed += step_dt;
            if let Some(def) = defs.get(&cast.skill_id) {
                for (idx, ev) in def.events.iter().enumerate() {
                    if !cast.fired_indices.contains(&idx) && cast.elapsed >= ev.at_sec {
                        cast.fired_indices.insert(idx);
                        fired.push((cast.skill_id.clone(), ev.clone()));
                    }
                }
            }
        }

        self.active_casts.retain(|cast| {
            defs.get(&cast.skill_id)
                .is_some_and(|d| cast.elapsed < d.duration_sec || cast.fired_indices.len() < d.events.len())
        });
        fired
    }
}

// ---------------------------------------------------------------------------
// D-2D-41: Equipment Slots, Affixes, Sets & Pity Loot Tables
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EquipSlot {
    Weapon,
    Head,
    Chest,
    Legs,
    Accessory,
}

impl EquipSlot {
    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "weapon" => Some(Self::Weapon),
            "head" => Some(Self::Head),
            "chest" => Some(Self::Chest),
            "legs" => Some(Self::Legs),
            "accessory" => Some(Self::Accessory),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemRarity {
    #[default]
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

impl ItemRarity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Legendary => "Legendary",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemAffix {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub attack_bonus: i32,
    #[serde(default)]
    pub defense_bonus: i32,
    #[serde(default)]
    pub max_hp_bonus: i32,
    #[serde(default)]
    pub crit_rate_bonus: f32,
    #[serde(default)]
    pub armor_pen_bonus: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EquipmentItemDef {
    pub id: String,
    pub name: String,
    pub slot: EquipSlot,
    #[serde(default)]
    pub rarity: ItemRarity,
    #[serde(default)]
    pub set_id: Option<String>,
    #[serde(default)]
    pub base_stats: StatBlock2d,
    #[serde(default)]
    pub affixes: Vec<ItemAffix>,
    #[serde(default)]
    pub paper_doll_tint: Option<[f32; 4]>,
    #[serde(default)]
    pub paper_doll_rect_offset: Option<[i32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetBonusDef {
    pub set_id: String,
    pub name: String,
    #[serde(default = "default_req_pieces")]
    pub required_pieces: usize,
    #[serde(default)]
    pub bonus_stats: StatBlock2d,
    pub bonus_tag: String,
}

fn default_req_pieces() -> usize {
    2
}

#[derive(Clone, Debug, Default)]
pub struct EquipmentLoadout2d {
    pub equipped: BTreeMap<EquipSlot, EquipmentItemDef>,
}

impl EquipmentLoadout2d {
    pub fn equip(&mut self, item: EquipmentItemDef) -> Option<EquipmentItemDef> {
        self.equipped.insert(item.slot, item)
    }

    pub fn unequip(&mut self, slot: EquipSlot) -> Option<EquipmentItemDef> {
        self.equipped.remove(&slot)
    }

    pub fn set_piece_counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for item in self.equipped.values() {
            if let Some(sid) = &item.set_id {
                *counts.entry(sid.clone()).or_insert(0) += 1;
            }
        }
        counts
    }

    pub fn active_set_bonuses(&self, sets: &[SetBonusDef]) -> Vec<String> {
        let counts = self.set_piece_counts();
        sets.iter()
            .filter(|s| counts.get(&s.set_id).copied().unwrap_or(0) >= s.required_pieces)
            .map(|s| s.bonus_tag.clone())
            .collect()
    }

    pub fn effective_stats(&self, base: &StatBlock2d, sets: &[SetBonusDef]) -> StatBlock2d {
        let mut out = base.clone();
        let add_block = |dst: &mut StatBlock2d, b: &StatBlock2d| {
            dst.max_hp += b.max_hp;
            dst.attack += b.attack;
            dst.defense += b.defense;
            dst.crit_rate = (dst.crit_rate + b.crit_rate).clamp(0.0, 1.0);
            dst.crit_mult += b.crit_mult;
            dst.armor_pen = (dst.armor_pen + b.armor_pen).clamp(0.0, 0.95);
            dst.poise_max += b.poise_max;
            dst.element_res = (dst.element_res + b.element_res).clamp(0.0, 0.9);
        };
        for item in self.equipped.values() {
            add_block(&mut out, &item.base_stats);
            for af in &item.affixes {
                out.attack += af.attack_bonus;
                out.defense += af.defense_bonus;
                out.max_hp += af.max_hp_bonus;
                out.crit_rate = (out.crit_rate + af.crit_rate_bonus).clamp(0.0, 1.0);
                out.armor_pen = (out.armor_pen + af.armor_pen_bonus).clamp(0.0, 0.95);
            }
        }
        let counts = self.set_piece_counts();
        for s in sets {
            if counts.get(&s.set_id).copied().unwrap_or(0) >= s.required_pieces {
                add_block(&mut out, &s.bonus_stats);
            }
        }
        out
    }

    pub fn apply_to_paper_doll(&self, rig: &mut PaperDollRig) {
        for (slot, item) in &self.equipped {
            let doll_slot = match slot {
                EquipSlot::Head => PaperDollSlot::Hat,
                EquipSlot::Chest => PaperDollSlot::Shirt,
                EquipSlot::Legs => PaperDollSlot::Pants,
                EquipSlot::Weapon => PaperDollSlot::Tool,
                EquipSlot::Accessory => PaperDollSlot::Hair,
            };
            for layer in &mut rig.layers {
                if layer.slot == doll_slot {
                    if let Some(tint) = item.paper_doll_tint {
                        layer.tint = tint;
                    }
                    if let Some(off) = item.paper_doll_rect_offset {
                        layer.rect_offset = off;
                    }
                    layer.visible = true;
                }
            }
        }
    }

    pub fn equipped_ids(&self) -> Vec<String> {
        self.equipped.values().map(|i| i.id.clone()).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LootEntry2d {
    pub item_id: String,
    pub weight: u32,
    #[serde(default)]
    pub rarity: ItemRarity,
    #[serde(default)]
    pub affix_rolls: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LootTable2d {
    pub id: String,
    #[serde(default)]
    pub entries: Vec<LootEntry2d>,
    #[serde(default = "default_pity_threshold")]
    pub pity_threshold: u32,
    #[serde(default = "default_pity_rarity")]
    pub pity_min_rarity: ItemRarity,
}

fn default_pity_threshold() -> u32 {
    5
}

fn default_pity_rarity() -> ItemRarity {
    ItemRarity::Rare
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LootDropResult {
    pub item_id: String,
    pub rarity: ItemRarity,
    pub is_pity: bool,
    pub affixes: Vec<ItemAffix>,
}

fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Clone, Debug, Default)]
pub struct LootRoller2d {
    pub pity_counters: BTreeMap<String, u32>,
    pub total_rolls: usize,
    pub pity_triggers: usize,
}

impl LootRoller2d {
    pub fn roll(
        &mut self,
        table: &LootTable2d,
        affix_pool: &[ItemAffix],
        seed: u64,
    ) -> Option<LootDropResult> {
        if table.entries.is_empty() {
            return None;
        }
        self.total_rolls += 1;
        let streak = self.pity_counters.entry(table.id.clone()).or_insert(0);
        let next_streak = *streak + 1;
        let mut prng = seed ^ ((self.total_rolls as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));

        let pity_candidates: Vec<&LootEntry2d> = table
            .entries
            .iter()
            .filter(|e| e.rarity >= table.pity_min_rarity && e.weight > 0)
            .collect();

        let (chosen, is_pity) =
            if table.pity_threshold > 0 && next_streak >= table.pity_threshold && !pity_candidates.is_empty() {
                let total_w: u64 = pity_candidates.iter().map(|e| u64::from(e.weight)).sum();
                let mut roll = (splitmix64_next(&mut prng) % total_w.max(1)) as u64;
                let mut picked = pity_candidates[0];
                for c in pity_candidates {
                    let w = u64::from(c.weight);
                    if roll < w {
                        picked = c;
                        break;
                    }
                    roll -= w;
                }
                (picked, true)
            } else {
                let total_w: u64 = table.entries.iter().map(|e| u64::from(e.weight.max(1))).sum();
                let mut roll = (splitmix64_next(&mut prng) % total_w.max(1)) as u64;
                let mut picked = &table.entries[0];
                for e in &table.entries {
                    let w = u64::from(e.weight.max(1));
                    if roll < w {
                        picked = e;
                        break;
                    }
                    roll -= w;
                }
                (picked, false)
            };

        if chosen.rarity >= table.pity_min_rarity {
            *streak = 0;
        } else {
            *streak = next_streak;
        }
        if is_pity {
            self.pity_triggers += 1;
        }

        let mut affixes = Vec::new();
        if !affix_pool.is_empty() && chosen.affix_rolls > 0 {
            for _ in 0..chosen.affix_rolls {
                let idx = (splitmix64_next(&mut prng) as usize) % affix_pool.len();
                affixes.push(affix_pool[idx].clone());
            }
        }

        Some(LootDropResult {
            item_id: chosen.item_id.clone(),
            rarity: chosen.rarity,
            is_pity,
            affixes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogue_graph_validator_catches_orphans_dangling_and_valid_flow() {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            "n0".into(),
            DialogueGraphNode {
                id: "n0".into(),
                speaker: "Elder Lin".into(),
                portrait_atlas: None,
                portrait_rect: None,
                emotion: PortraitEmotion::Thinking,
                text: "Bring the star shard.".into(),
                voice_clip: Some("sfx_voice_lin".into()),
                camera_focus: Some([4.0, 4.0]),
                camera_zoom: Some(1.15),
                choices: vec![DialogueGraphChoice {
                    label: "Show gold".into(),
                    next_node: Some("n1".into()),
                    condition: Some(DialogueCondition::MinGold { amount: 50 }),
                    effects: vec![DialogueGraphEffect::SetFlag {
                        key: "trust".into(),
                        value: "high".into(),
                    }],
                }],
                next_node: None,
                pos_hint: [0.0, 0.0],
            },
        );
        nodes.insert(
            "n1".into(),
            DialogueGraphNode {
                id: "n1".into(),
                speaker: "Elder Lin".into(),
                portrait_atlas: None,
                portrait_rect: None,
                emotion: PortraitEmotion::Happy,
                text: AiDialogueAssistant::expand_persona(
                    "Elder Lin",
                    "warm_elder",
                    PortraitEmotion::Happy,
                    "The forge awaits!",
                ),
                voice_clip: None,
                camera_focus: None,
                camera_zoom: None,
                choices: Vec::new(),
                next_node: None,
                pos_hint: [2.0, 0.0],
            },
        );
        let graph = DialogueGraph2d {
            id: "lin_intro".into(),
            entry_node: "n0".into(),
            nodes,
        };
        assert!(graph.validate().is_empty());

        let flags = BTreeMap::new();
        let items = BTreeMap::new();
        let qstages = BTreeMap::new();
        let mut runner = DialogueGraphRunner::default();
        assert!(runner.start(&graph, &flags, 10, &items, &qstages));
        assert!(runner.available_choices(&graph, &flags, 10, &items, &qstages).is_empty());
        let avail = runner.available_choices(&graph, &flags, 100, &items, &qstages);
        assert_eq!(avail.len(), 1);
        let eff = runner.choose(&graph, 0, &flags, 100, &items, &qstages);
        assert_eq!(eff.len(), 1);
        assert_eq!(runner.active_emotion, PortraitEmotion::Happy);
        let (en, zh) = AiDialogueAssistant::polish_bilingual("Elder Lin", PortraitEmotion::Happy, "Forge ahead");
        assert!(en.contains("[Happy]") && zh.contains("欣喜"));

        let mut broken = graph.clone();
        broken.nodes.insert(
            "orphan".into(),
            DialogueGraphNode {
                id: "orphan".into(),
                speaker: "Ghost".into(),
                portrait_atlas: None,
                portrait_rect: None,
                emotion: PortraitEmotion::Sad,
                text: "Nobody links here".into(),
                voice_clip: None,
                camera_focus: None,
                camera_zoom: None,
                choices: Vec::new(),
                next_node: Some("missing_target".into()),
                pos_hint: [0.0, 2.0],
            },
        );
        let issues = broken.validate();
        assert!(issues.iter().any(|s| s.contains("orphan")));
        assert!(issues.iter().any(|s| s.contains("missing_target")));
    }

    #[test]
    fn quest_dag_advances_branches_detects_cycles_and_queries_waypoints() {
        let mut stages = BTreeMap::new();
        stages.insert(
            "s1".into(),
            QuestStageDef {
                id: "s1".into(),
                title: "Gather Shards".into(),
                description: String::new(),
                objectives: vec![QuestObjectiveDef {
                    id: "collect".into(),
                    label: "Collect 2 shards".into(),
                    target_count: 2,
                    optional: false,
                    waypoint_pos: Some([7.5, 4.5]),
                }],
                next_stage: Some("s2".into()),
                branches: vec![QuestBranchRule {
                    flag_key: "route".into(),
                    flag_value: "secret".into(),
                    target_stage: "s_secret".into(),
                }],
                is_terminal: false,
                reward_gold: 0,
                reward_items: Vec::new(),
                waypoint_zone: Some("dojo".into()),
                waypoint_pos: None,
            },
        );
        stages.insert(
            "s2".into(),
            QuestStageDef {
                id: "s2".into(),
                title: "Standard Finale".into(),
                description: String::new(),
                objectives: Vec::new(),
                next_stage: None,
                branches: Vec::new(),
                is_terminal: true,
                reward_gold: 100,
                reward_items: Vec::new(),
                waypoint_zone: None,
                waypoint_pos: None,
            },
        );
        stages.insert(
            "s_secret".into(),
            QuestStageDef {
                id: "s_secret".into(),
                title: "Secret Finale".into(),
                description: String::new(),
                objectives: Vec::new(),
                next_stage: None,
                branches: Vec::new(),
                is_terminal: true,
                reward_gold: 250,
                reward_items: vec![("star_medal".into(), 1)],
                waypoint_zone: None,
                waypoint_pos: None,
            },
        );
        let dag = QuestDagDef {
            id: "q_star".into(),
            title: "Starforge".into(),
            entry_stage: "s1".into(),
            stages,
        };
        assert!(dag.validate().is_empty());

        let mut defs = BTreeMap::new();
        defs.insert(dag.id.clone(), dag.clone());
        let mut tracker = QuestDagTracker::default();
        assert!(tracker.start_quest(&dag));
        assert_eq!(tracker.active_waypoints(&defs, "dojo"), vec![("q_star:collect".into(), [7.5, 4.5])]);

        let mut flags = BTreeMap::new();
        flags.insert("route".into(), "secret".into());
        assert!(tracker.advance_objective(&dag, "collect", 2, &flags));
        assert_eq!(tracker.states["q_star"].active_stage, "s_secret");
        assert!(tracker.states["q_star"].completed);
        let reward = tracker.claim_quest(&dag).expect("reward");
        assert_eq!(reward.0, 250);

        let mut cyclic = dag.clone();
        cyclic.stages.get_mut("s2").unwrap().next_stage = Some("s1".into());
        assert!(cyclic.validate().iter().any(|s| s.contains("cycle")));
    }

    #[test]
    fn skill_timeline_fires_events_enforces_cooldown_and_regens_mana() {
        let def = SkillTimelineDef {
            id: "star_bolt".into(),
            name: "Star Bolt".into(),
            cooldown_sec: 1.0,
            mana_cost: 30.0,
            stamina_cost: 0.0,
            duration_sec: 0.4,
            events: vec![
                SkillTimelineEvent {
                    at_sec: 0.05,
                    kind: SkillEventKind::PlaySfx {
                        clip: "sfx_cast".into(),
                    },
                },
                SkillTimelineEvent {
                    at_sec: 0.15,
                    kind: SkillEventKind::SpawnProjectile {
                        speed: 9.0,
                        radius: 0.4,
                        damage: 32,
                        color: [0.4, 0.9, 1.0, 1.0],
                        ttl_sec: 1.2,
                    },
                },
            ],
        };
        let mut defs = BTreeMap::new();
        defs.insert(def.id.clone(), def.clone());
        let mut rt = SkillRuntimeState::default();
        rt.cast(&def).unwrap();
        assert!(rt.cast(&def).is_err());
        let ev1 = rt.step(0.06, &defs);
        assert_eq!(ev1.len(), 1);
        let ev2 = rt.step(0.12, &defs);
        assert_eq!(ev2.len(), 1);
        assert!(matches!(ev2[0].1.kind, SkillEventKind::SpawnProjectile { .. }));
        rt.step(1.0, &defs);
        assert!(rt.can_cast(&def));
    }

    #[test]
    fn equipment_set_bonus_syncs_paperdoll_and_loot_pity_triggers() {
        let sets = vec![SetBonusDef {
            set_id: "starforge".into(),
            name: "Starforge Set".into(),
            required_pieces: 2,
            bonus_stats: StatBlock2d {
                attack: 12,
                defense: 4,
                ..Default::default()
            },
            bonus_tag: "Starforge 2pc (+12 ATK/+4 DEF)".into(),
        }];
        let blade = EquipmentItemDef {
            id: "star_blade".into(),
            name: "Star Blade".into(),
            slot: EquipSlot::Weapon,
            rarity: ItemRarity::Rare,
            set_id: Some("starforge".into()),
            base_stats: StatBlock2d {
                attack: 10,
                ..Default::default()
            },
            affixes: vec![ItemAffix {
                id: "keen".into(),
                label: "Keen".into(),
                attack_bonus: 3,
                ..Default::default()
            }],
            paper_doll_tint: Some([0.3, 0.9, 1.0, 1.0]),
            paper_doll_rect_offset: None,
        };
        let helm = EquipmentItemDef {
            id: "star_helm".into(),
            name: "Star Helm".into(),
            slot: EquipSlot::Head,
            rarity: ItemRarity::Rare,
            set_id: Some("starforge".into()),
            base_stats: StatBlock2d {
                defense: 5,
                ..Default::default()
            },
            affixes: Vec::new(),
            paper_doll_tint: Some([0.95, 0.78, 0.28, 1.0]),
            paper_doll_rect_offset: Some([16, 0]),
        };

        let mut loadout = EquipmentLoadout2d::default();
        loadout.equip(blade);
        loadout.equip(helm);
        let eff = loadout.effective_stats(&StatBlock2d::default(), &sets);
        assert!(eff.attack >= 25);
        assert_eq!(loadout.active_set_bonuses(&sets).len(), 1);

        let mut rig = PaperDollRig {
            layers: vec![crate::render2d::PaperDollLayer {
                slot: PaperDollSlot::Hat,
                atlas: "hero".into(),
                rect_offset: [0, 0],
                tint: [1.0, 1.0, 1.0, 1.0],
                z_order: 2,
                visible: true,
            }],
        };
        loadout.apply_to_paper_doll(&mut rig);
        assert_eq!(rig.layers[0].rect_offset, [16, 0]);
        assert!((rig.layers[0].tint[0] - 0.95).abs() < 1e-4);

        let table = LootTable2d {
            id: "boss_chest".into(),
            entries: vec![
                LootEntry2d {
                    item_id: "scrap_iron".into(),
                    weight: 1000,
                    rarity: ItemRarity::Common,
                    affix_rolls: 0,
                },
                LootEntry2d {
                    item_id: "star_relic".into(),
                    weight: 1,
                    rarity: ItemRarity::Epic,
                    affix_rolls: 1,
                },
            ],
            pity_threshold: 3,
            pity_min_rarity: ItemRarity::Rare,
        };
        let mut roller = LootRoller2d::default();
        // Rolls with zero weight on epic only fail if rng >= 1000; force pure-common 0..2 then pity on 3
        let d1 = roller.roll(&table, &[], 1).unwrap();
        let d2 = roller.roll(&table, &[], 2).unwrap();
        let d3 = roller.roll(&table, &[], 3).unwrap();
        assert!(d1.rarity >= ItemRarity::Rare || d2.rarity >= ItemRarity::Rare || d3.is_pity);
        // Deterministic pure pity verify: common-only streak of 2 -> roll 3 forces epic
        let mut roller2 = LootRoller2d::default();
        roller2.pity_counters.insert("boss_chest".into(), 2);
        let forced = roller2.roll(&table, &[], 99).unwrap();
        assert!(forced.is_pity);
        assert_eq!(forced.item_id, "star_relic");
        assert_eq!(roller2.pity_triggers, 1);
    }
}
