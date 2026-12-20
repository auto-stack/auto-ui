//! Opt-in gathering, tool progression, recipes and ordered village requests.
//! Source IDs refer to map props. Only progress is saved; art and rewards
//! remain editable in the project. Time, inventory and currency are shared.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Words = [String; 2];
const SAVE_KEY: &str = "trades/v1";
const MAX_TIERS: usize = 4;

/// An ephemeral render sample. Never serialized as part of player progression.
pub(super) struct Preview {
    key: String,
    tier: usize,
    direction: FacingDir,
    time: f32,
}

fn cardinal(face: FacingDir) -> FacingDir {
    match face {
        FacingDir::NorthWest | FacingDir::NorthEast => FacingDir::North,
        FacingDir::SouthWest | FacingDir::SouthEast => FacingDir::South,
        other => other,
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    jobs: BTreeMap<String, Job>,
    sources: BTreeMap<String, Source>,
    recipes: Vec<Recipe>,
    quests: Vec<Request>,
}

#[derive(Clone, Debug, Deserialize)]
struct Job {
    name: Words,
    tools: Vec<Words>,
    icons: Vec<ItemIconDoc>,
    hint: Words,
    effect: Words,
    zone: String,
    station: Option<[f32; 2]>,
    material: String,
    price: u64,
    stamina: u32,
    clips: Vec<String>,
    #[serde(default)]
    upgrades: Vec<Upgrade>,
}

#[derive(Clone, Debug, Deserialize)]
struct Upgrade {
    uses: u32,
    amount: u32,
    price: u64,
    effect: Words,
}

impl Job {
    fn tier(&self, progress: &Progress, key: &str) -> usize {
        progress.tier(key).min(self.tools.len() - 1)
    }

    fn next_upgrade(&self, current: usize) -> Option<Upgrade> {
        if current + 1 >= self.tools.len() {
            None
        } else if self.upgrades.is_empty() {
            // Older two-tool projects only specify the first price and effect.
            Some(Upgrade {
                uses: 1,
                amount: 1,
                price: self.price,
                effect: self.effect.clone(),
            })
        } else {
            self.upgrades.get(current).cloned()
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct Source {
    job: String,
    item: String,
    depleted: Option<ItemIconDoc>,
    bonus: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct Recipe {
    item: String,
    ingredients: BTreeMap<String, u32>,
    effect: Words,
}

#[derive(Clone, Debug, Deserialize)]
struct Request {
    id: String,
    mentor: String,
    title: Words,
    objective: Words,
    goal: String,
    count: u32,
    gold: u64,
    zone: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Progress {
    selected: String,
    actions: BTreeMap<String, u32>,
    // Keep the v1 membership flag for Jade. Higher ranks use one-based values.
    improved: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    ranks: BTreeMap<String, usize>,
    claimed: BTreeSet<String>,
    recipe: usize,
    harvested_day: [u32; 2],
    harvested: BTreeSet<String>,
}

impl Progress {
    fn count(&self, key: &str) -> u32 {
        if key == "upgrade" {
            self.improved.iter().map(|id| self.tier(id) as u32).sum()
        } else {
            self.actions.get(key).copied().unwrap_or(0)
        }
    }
    fn skill(&self, key: &str) -> (u32, u32) {
        let n = self.count(key);
        ((1 + n / 3).min(10), if n >= 27 { 3 } else { n % 3 })
    }
    fn tier(&self, key: &str) -> usize {
        self.ranks
            .get(key)
            .copied()
            .map(|rank| rank.clamp(1, MAX_TIERS) - 1)
            .unwrap_or_else(|| usize::from(self.improved.contains(key)))
    }
    fn promote(&mut self, key: &str, new_tier: usize) {
        self.improved.insert(key.to_owned());
        if new_tier > 1 {
            self.ranks.insert(key.to_owned(), new_tier + 1);
        }
    }
    fn record(&mut self, key: &str) {
        let count = self.actions.entry(key.to_owned()).or_default();
        *count = count.saturating_add(1);
    }
    fn next<'a>(&self, data: &'a Catalog) -> Option<&'a Request> {
        data.quests.iter().find(|q| !self.claimed.contains(&q.id))
    }
}

impl Catalog {
    pub(super) fn validate(
        &self,
        clips: &BTreeMap<String, world_art::ClipArt>,
    ) -> Result<(), String> {
        if self.recipes.is_empty() || self.jobs.is_empty() {
            return Err("trades: empty jobs or recipes".into());
        }
        for (name, job) in &self.jobs {
            let count = job.tools.len();
            let old_pair = count == 2 && job.upgrades.is_empty();
            if !(2..=MAX_TIERS).contains(&count)
                || job.clips.len() != count
                || job.icons.len() != count
                || (!old_pair && job.upgrades.len() + 1 != count)
                || job.upgrades.iter().any(|u| u.uses == 0 || u.amount == 0)
                || job.upgrades.windows(2).any(|u| u[0].uses >= u[1].uses)
            {
                return Err(format!("trades: invalid tool progression for {name}"));
            }
            for clip in &job.clips {
                if !clips.contains_key(clip) {
                    return Err(format!("trades: unknown clip {clip} for {name}"));
                }
            }
        }
        for source in self.sources.values() {
            if !self.jobs.contains_key(&source.job) {
                return Err(format!("trades: unknown profession {}", source.job));
            }
        }
        let mut ids = BTreeSet::new();
        for q in &self.quests {
            if q.count == 0 || !ids.insert(&q.id) {
                return Err(format!("trades: invalid request {}", q.id));
            }
        }
        Ok(())
    }
}

impl Window2dSession {
    pub(super) fn trade_save_data(&self) -> Result<BTreeMap<String, String>, String> {
        let mut ext = BTreeMap::new();
        if self.trades.is_some() {
            let data = serde_json::to_string(&(&self.trade_state, self.stamina, self.player_hp))
                .map_err(|e| format!("save professions: {e}"))?;
            ext.insert(SAVE_KEY.into(), data);
        }
        Ok(ext)
    }
    pub(super) fn load_trade_data(&mut self, ext: &BTreeMap<String, String>) -> Result<(), String> {
        if self.trades.is_none() {
            return Ok(());
        }
        if let Some(s) = ext.get(SAVE_KEY) {
            let (state, stamina, hp): (Progress, f32, i32) =
                serde_json::from_str(s).map_err(|e| format!("load professions: {e}"))?;
            self.trade_state = state;
            self.stamina = stamina.clamp(0., self.max_stamina);
            self.player_hp = hp.clamp(0, self.player_max_hp());
        } else {
            self.trade_state = Progress::default();
        }
        self.trade_cooldown = 0.;
        self.trade_impact = None;
        self.fishing.cancel();
        self.trade_feedback.clear();
        Ok(())
    }
    fn lang(&self) -> usize {
        usize::from(self.i18n.active_locale != "zh_CN")
    }
    pub(super) fn say<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        [zh, en][self.lang()]
    }
    fn feedback(&mut self, message: String, success: bool) {
        self.trade_feedback = message.clone();
        let modal = self
            .ui_tree
            .as_ref()
            .is_some_and(|t| t.active_modal().is_some());
        if !modal {
            self.spawn_floating_text(
                &message,
                if success {
                    [1., 0.89, 0.46, 1.]
                } else {
                    [1., 0.71, 0.49, 1.]
                },
            );
            if let Some(t) = self.ui_tree.as_mut() {
                t.set_text("banner_lbl", format!("[color=#FFECB9]{message}[/color]"));
            }
        }
    }

    fn close_trade_book(&mut self) {
        if let Some(t) = self.ui_tree.as_mut() {
            t.set_visible("panel_trades", false);
            t.set_visible("panel_apprentice", false);
        }
    }

    pub(super) fn refresh_trades(&mut self) {
        let Some(data) = &self.trades else { return };
        let day = [self.clock.year, self.clock.day];
        if self.trade_state.harvested_day != day {
            self.trade_state.harvested.clear();
            self.trade_state.harvested_day = day;
        }
        let st = &mut self.trade_state;
        if !data.jobs.contains_key(&st.selected) {
            st.selected = if data.jobs.contains_key("lumber") {
                "lumber".into()
            } else {
                data.jobs.keys().next().unwrap().clone()
            };
        }
        st.recipe %= data.recipes.len();
        let st = &self.trade_state;
        let lang = self.lang();
        let selected = &st.selected;
        let job = &data.jobs[selected];
        let tier = job.tier(st, selected);
        let upgrade = job.next_upgrade(tier);
        let next_tier = (tier + 1).min(job.tools.len() - 1);
        let (level, xp) = st.skill(selected);
        let dish = &data.recipes[st.recipe];
        let quest = st.next(data);
        let mut labels = BTreeMap::new();
        let mut put = |key: &str, text: String| {
            labels.insert(format!("trade.{key}"), text);
        };
        for (key, trade) in &data.jobs {
            put(&format!("count.{key}"), st.count(key).to_string());
            put(
                &format!("tier.{key}"),
                (1 + trade.tier(st, key)).to_string(),
            );
        }
        put("claimed", st.claimed.len().to_string());
        put("depleted", st.harvested.len().to_string());
        put("selected", selected.clone());
        put("name", job.name[lang].clone());
        put("tool", job.tools[tier][lang].clone());
        put("next", job.tools[next_tier][lang].clone());
        put("ranks", job.tools.len().to_string());
        for (i, names) in job.tools.iter().enumerate() {
            let rank = i + 1;
            let tag = if i == tier {
                self.say("已装备", "Equipped").to_string()
            } else if i == tier + 1 {
                self.say("下一阶", "Next").to_string()
            } else if lang == 0 {
                format!("第 {rank} 阶")
            } else {
                format!("Tier {rank}")
            };
            put(&format!("tag.{rank}"), tag);
            put(&format!("tool.{rank}"), names[lang].clone());
        }
        put("level", level.to_string());
        put("tier", (tier + 1).to_string());
        put("xp", format!("{xp} / 3"));
        let uses = st.count(selected);
        if let Some(u) = &upgrade {
            put("effect", u.effect[lang].clone());
            put(
                "cost",
                format!(
                    "{} {}/{}   ·   {} {}/{}   ·   {}g",
                    self.say("成功使用", "Uses"),
                    uses,
                    u.uses,
                    self.display_item_name(&job.material),
                    self.backpack.count_of(&job.material),
                    u.amount,
                    u.price,
                ),
            );
        } else {
            put("effect", job.effect[lang].clone());
            put(
                "cost",
                format!(
                    "{}   ·   {} {uses}",
                    self.say("已升至最高品阶", "Fully upgraded"),
                    self.say("累计成功使用", "Total uses"),
                ),
            );
        }
        put(
            "where",
            display_strings::value(&self.i18n, &format!("zone.{}", job.zone), &job.zone).into(),
        );
        put("hint", job.hint[lang].clone());
        put(
            "message",
            if self.trade_feedback.is_empty() {
                self.say(
                    "每三次成功操作升一级，熟练后更省体力。资源隔日再生。",
                    "Level up every 3 uses to save stamina. Gather again tomorrow.",
                )
                .into()
            } else {
                self.trade_feedback.clone()
            },
        );
        put("dish", self.display_item_name(&dish.item).into());
        put(
            "ingredients",
            dish.ingredients
                .iter()
                .map(|(key, n)| {
                    format!(
                        "{} {}/{}",
                        self.display_item_name(key),
                        self.backpack.count_of(key),
                        n
                    )
                })
                .collect::<Vec<_>>()
                .join("  ·  "),
        );
        put("dish_effect", dish.effect[lang].clone());
        let total = data.quests.len();
        put(
            "quest_index",
            format!("{} / {}", (st.claimed.len() + 1).min(total), total),
        );
        if let Some(q) = quest {
            let name = self
                .npcs
                .iter()
                .find(|n| n.id == q.mentor)
                .map(|n| n.name.as_str())
                .unwrap_or(&q.mentor);
            put(
                "mentor",
                display_strings::source(&self.i18n, name).into_owned(),
            );
            put("quest", q.title[lang].clone());
            put("objective", q.objective[lang].clone());
            put(
                "quest_progress",
                format!("{} / {}", st.count(&q.goal).min(q.count), q.count),
            );
            put(
                "reward",
                format!("{}  +{}g", self.say("奖励", "Reward"), q.gold),
            );
        } else {
            put("mentor", self.say("乡亲们", "The villagers").into());
            put(
                "quest",
                self.say("百艺初成", "Village feast complete").into(),
            );
            put(
                "objective",
                self.say(
                    "学徒委托已全部完成，欢迎常回村里看看。",
                    "All lessons complete. Come visit the village any time!",
                )
                .into(),
            );
            put("quest_progress", self.say("已完成", "Complete").into());
            put("reward", String::new());
        }
        self.script_kv.extend(labels);
        if let Some(t) = self.ui_tree.as_mut() {
            for (key, j) in &data.jobs {
                let ic = &j.icons[j.tier(st, key)];
                t.set_texture(&format!("trade_icon_{key}"), &ic.atlas, ic.rect);
                t.set_visible(&format!("trade_mark_{key}"), key == selected);
            }
            for (node, ic) in [
                ("trade_tool", &job.icons[tier]),
                ("trade_equipped", &job.icons[tier]),
                ("trade_improved", &job.icons[next_tier]),
            ] {
                t.set_texture(node, &ic.atlas, ic.rect);
            }
            for (i, ic) in job.icons.iter().enumerate() {
                let rank = i + 1;
                t.set_texture(&format!("trade_rank_icon_{rank}"), &ic.atlas, ic.rect);
                t.set_visible(&format!("trade_rank_active_{rank}"), i == tier);
                t.set_visible(&format!("trade_rank_next_{rank}"), i == tier + 1);
            }
            if let Some(icon) = self.item_icons.get(&dish.item) {
                t.set_texture("trade_dish", &icon.atlas, icon.rect);
            }
            if let Some((atlas, rect)) = quest.and_then(|q| self.npc_portraits.get(&q.mentor)) {
                t.set_texture("trade_portrait", atlas, *rect);
            }
            t.set_progress_with_max("trade_progress", xp as f32, 3.);
            t.set_button_state("trade_upgrade", None, Some(upgrade.is_none()));
            t.set_button_state("trade_claim", None, Some(quest.is_none()));
            t.set_button_state("trade_task_travel", None, Some(quest.is_none()));
        }
    }

    fn upgrade_tool(&mut self) {
        let st = &self.trade_state;
        let key = st.selected.clone();
        let job = &self.trades.as_ref().unwrap().jobs[&key];
        let tier = job.tier(st, &key);
        let Some(u) = job.next_upgrade(tier) else {
            return self.feedback(self.say("已升至最高品阶", "Fully upgraded").into(), false);
        };
        if st.count(&key) < u.uses {
            let left = u.uses - st.count(&key);
            return self.feedback(
                if self.lang() == 0 {
                    format!("还需成功使用 {left} 次，才能升级这件道具。")
                } else {
                    format!("Successful uses still needed to upgrade  ·  {left}")
                },
                false,
            );
        }
        if self.gold < u.price || self.backpack.count_of(&job.material) < u.amount {
            return self.feedback(
                self.say(
                    "所需材料或铜钱不足。",
                    "Gather the listed material and coins first.",
                )
                .into(),
                false,
            );
        }
        self.backpack.remove_item(&job.material, u.amount);
        self.gold -= u.price;
        let tool = job.tools[tier + 1][self.lang()].clone();
        self.trade_state.promote(&key, tier + 1);
        self.sync_inventory_slots();
        self.feedback(
            format!("{}  ·  {tool}", self.say("升级成功", "Upgraded")),
            true,
        );
        let _ = self.audio_engine.play_sfx("sfx_gift", 0.8, 1.);
    }

    fn claim_request(&mut self) {
        let Some(q) = self.trade_state.next(self.trades.as_ref().unwrap()) else {
            return;
        };
        if self.trade_state.count(&q.goal) < q.count {
            return self.feedback(
                self.say("先完成这一项委托。", "Finish this lesson before claiming.")
                    .into(),
                false,
            );
        }
        let value = q.gold;
        self.trade_state.claimed.insert(q.id.clone());
        self.gold = self.gold.saturating_add(value);
        self.feedback(
            format!("{}  +{value}g", self.say("委托完成", "Lesson complete")),
            true,
        );
        let _ = self.audio_engine.play_sfx("sfx_gift", 0.8, 1.);
    }

    pub(super) fn trade_depleted(&self, id: &str) -> bool {
        self.trade_state.harvested_day == [self.clock.year, self.clock.day]
            && self.trade_state.harvested.contains(id)
    }

    pub(super) fn spent_sprite(&self, prop: &PropDoc) -> Option<TileMapV2Entity> {
        // Inventory and depletion commit together, but keep the resource intact
        // through the windup. The first strike pose starts at 48% of the clip.
        if self.trade_impact.as_deref() == Some(&prop.id) || !self.trade_depleted(&prop.id) {
            return None;
        }
        let src = self.trades.as_ref()?.sources.get(&prop.id)?;
        let (atlas, rect, size, alpha) = if let Some(icon) = src.depleted.as_ref() {
            let w = prop.size[0] * 0.46;
            (icon.atlas.clone(), icon.rect, [w, w * 0.65], 1.)
        } else if src.job == "fruit" {
            (prop.atlas.clone(), prop.rect, prop.size, 0.52)
        } else {
            (
                prop.atlas.clone(),
                prop.rect,
                [prop.size[0] * 0.48, prop.size[1] * 0.33],
                0.42,
            )
        };
        Some(TileMapV2Entity {
            atlas,
            rect,
            size,
            world_pos: [prop.world_pos[0], prop.foot_y - size[1] * 0.5],
            foot_y: prop.foot_y,
            flip_x: false,
            color: [0.66, 0.7, 0.74, alpha],
        })
    }

    fn nearest_source(&self, job: Option<&str>) -> Option<(String, Source, f32, FacingDir)> {
        let pos = self.active_player_pos()?;
        let data = self.trades.as_ref()?;
        self.props
            .iter()
            .filter_map(|p| {
                let source = data.sources.get(&p.id)?;
                if job.is_some_and(|k| k != source.job) || self.trade_depleted(&p.id) {
                    return None;
                }
                let dx = p.world_pos[0] - pos[0];
                let dy = p.foot_y - pos[1];
                let d = dx.hypot(dy);
                if d > 2.3 {
                    return None;
                }
                let dir = FacingDir::from_delta(dx, dy, false).unwrap_or(cardinal(self.facing_dir));
                Some((p, source, d, dir))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(p, s, d, dir)| (p.id.clone(), s.clone(), d, dir))
    }

    fn talk_nearby(&mut self, npc: &str) -> bool {
        let Some(tree) = self.dialogues.get(npc).cloned() else {
            return false;
        };
        self.active_dialogue = Some(DialogueSession::start(npc.to_owned(), tree));
        self.dialogue_lines_shown += 1;
        self.trade_state.record(&format!("talk:{npc}"));
        self.sync_dialogue_ui();
        let _ = self.audio_engine.play_sfx("sfx_talk_open", 0.8, 1.);
        true
    }

    pub(super) fn trade_interact(&mut self) -> Result<bool, String> {
        if self
            .ui_tree
            .as_ref()
            .is_some_and(|t| t.active_modal().is_some())
            || self.fishing.phase != FishingPhase::Idle
        {
            return Ok(true);
        }
        let nearest = self.nearest_source(None);
        let r = nearest.as_ref().map_or(2.25, |n| n.2.max(1.5));
        if let Some(id) = self.nearest_npc_in_zone(r) {
            if self.talk_nearby(&id) {
                return Ok(true);
            }
        }
        if let Some((_, node, _, _)) = nearest {
            self.use_trade(&node.job, false)?;
            return Ok(true);
        }
        // Preserve the farm, livestock, stove and fair interactions. In zones with
        // gatherable resources a spent node must never fall through to free loot.
        if self
            .props
            .iter()
            .any(|p| self.trades.as_ref().unwrap().sources.contains_key(&p.id))
        {
            self.feedback(
                self.say(
                    "走近未采过的资源，明日会再生。",
                    "Move closer to fresh supplies. They regrow tomorrow.",
                )
                .into(),
                false,
            );
            return Ok(true);
        }
        Ok(false)
    }

    fn work_cost(&self, key: &str) -> f32 {
        let st = &self.trade_state;
        let reduction = (st.skill(key).0 - 1) / 2 + self.trade_tier(key) as u32;
        self.trades.as_ref().unwrap().jobs[key]
            .stamina
            .saturating_sub(reduction)
            .max(1) as f32
    }

    pub(super) fn play_trade(&mut self, key: &str, facing: FacingDir) {
        let Some(art) = self.trade_clip(key) else {
            return;
        };
        let clip = art.to_owned();
        if let Some(g) = self.anim_graph.as_mut() {
            g.facing = cardinal(facing);
            self.facing_dir = g.facing;
            g.set_state(&clip, Some("idle".into()));
            if key != "combat" {
                self.trade_cooldown = g.clip_duration().unwrap_or(0.55);
            }
        }
    }

    pub(super) fn preview_trade(
        &mut self,
        key: &str,
        rank: usize,
        direction: FacingDir,
        time: f32,
    ) -> Result<(), String> {
        let job = self
            .trades
            .as_ref()
            .and_then(|c| c.jobs.get(key))
            .ok_or_else(|| format!("preview_trade: unknown job {key}"))?;
        if !(1..=job.tools.len()).contains(&rank)
            || cardinal(direction) != direction
            || !(0.0..=1.0).contains(&time)
        {
            return Err(
                "preview_trade requires a valid tier, cardinal direction and time 0..1".into(),
            );
        }
        let tier = rank - 1;
        let icon = &job.icons[tier];
        self.trade_preview = Some(Preview {
            key: key.to_owned(),
            tier,
            direction,
            time,
        });
        self.script_kv
            .insert("trade.tool".into(), job.tools[tier][self.lang()].clone());
        if let Some(ui) = &mut self.ui_tree {
            ui.set_texture("trade_equipped", &icon.atlas, icon.rect);
        }
        Ok(())
    }

    pub(super) fn end_trade_preview(&mut self) {
        if self.trade_preview.take().is_some() {
            self.refresh_trades();
        }
    }

    pub(super) fn trade_pose(&self) -> Option<(&str, usize, FacingDir, f32)> {
        let data = self.trades.as_ref()?;
        if let Some(p) = &self.trade_preview {
            return Some((&p.key, p.tier, p.direction, p.time));
        }
        let graph = self.anim_graph.as_ref()?;
        let face = cardinal(graph.facing);
        let fishing = match self.fishing.phase {
            FishingPhase::Casting => Some(0.12),
            FishingPhase::WaitingBite => Some(0.35),
            FishingPhase::BiteAlert | FishingPhase::Reeling => Some(0.65),
            _ => None,
        };
        if let Some(t) = fishing {
            return Some(("fishing", self.trade_tier("fishing"), face, t));
        }
        graph.return_state.as_ref()?;
        let (key, tier) = data.jobs.iter().find_map(|(name, job)| {
            job.clips
                .iter()
                .position(|c| c == &graph.state)
                .map(|i| (name.as_str(), i))
        })?;
        Some((
            key,
            tier,
            face,
            (graph.elapsed / graph.clip_duration()?).clamp(0., 1.),
        ))
    }

    pub(super) fn trade_clip_at(&self, key: &str, tier: usize) -> Option<&str> {
        self.trades
            .as_ref()?
            .jobs
            .get(key)?
            .clips
            .get(tier)
            .map(String::as_str)
    }
    pub(super) fn trade_clip(&self, key: &str) -> Option<&str> {
        let job = self.trades.as_ref()?.jobs.get(key)?;
        Some(job.clips[job.tier(&self.trade_state, key)].as_str())
    }
    pub(super) fn trade_tier(&self, key: &str) -> usize {
        self.trades
            .as_ref()
            .and_then(|c| c.jobs.get(key))
            .map_or(0, |job| job.tier(&self.trade_state, key))
    }
    pub(super) fn award_trade(&mut self, key: &str) {
        if !self
            .trades
            .as_ref()
            .is_some_and(|data| data.jobs.contains_key(key))
        {
            return;
        }
        self.trade_state.record(key);
        self.trade_state.selected = key.to_owned();
        self.refresh_trades();
    }

    fn cast_direction(&self) -> Option<FacingDir> {
        let [x, y] = self.active_player_pos()?;
        // Match the sprite's float offset to the local shore, including piers.
        let distance = |px: f32, py: f32| {
            self.postfx_cfg
                .water_regions
                .iter()
                .map(|r| {
                    let dx = (r.min[0] - px).max(px - r.max[0]).max(0.);
                    let dy = (r.min[1] - py).max(py - r.max[1]).max(0.);
                    dx.hypot(dy)
                })
                .fold(f32::INFINITY, f32::min)
        };
        if distance(x, y) > 3.1 {
            return None;
        }
        // Use the nearest viable cast. Prefer the player's direction along
        // corners where two neighbouring banks are equally close.
        let preferred = cardinal(self.facing_dir);
        [
            (FacingDir::East, distance(x + 1.6, y - 0.18)),
            (FacingDir::West, distance(x - 1.6, y - 0.18)),
            (FacingDir::North, distance(x, y - 1.6)),
            (FacingDir::South, distance(x, y + 1.6)),
        ]
        .into_iter()
        .min_by(|(a, d), (b, e)| {
            d.total_cmp(e)
                .then_with(|| (*b == preferred).cmp(&(*a == preferred)))
        })
        .map(|(face, _)| face)
    }

    fn use_trade(&mut self, key: &str, portable: bool) -> Result<(), String> {
        if self.fishing.phase != FishingPhase::Idle || (self.trade_cooldown > 0. && key != "combat")
        {
            self.feedback(
                self.say("请先完成手头的动作。", "Finish the current action first.")
                    .into(),
                false,
            );
            return Ok(());
        }
        let job = self.trades.as_ref().unwrap().jobs[key].clone();
        let cost = self.work_cost(key);
        if self.stamina < cost {
            self.feedback(
                self.say("体力不足，吃点东西或休息吧。", "Low stamina. Eat or rest.")
                    .into(),
                false,
            );
            return Ok(());
        }
        if key == "fishing" || key == "combat" {
            if key == "fishing" {
                let Some(face) = self.cast_direction() else {
                    self.feedback(
                        self.say("请到河岸、海边或栈桥上抛竿。", "Cast from a bank or pier.")
                            .into(),
                        false,
                    );
                    return Ok(());
                };
                if let Some(graph) = &mut self.anim_graph {
                    graph.facing = face;
                }
                self.facing_dir = face;
            }
            self.close_trade_book();
            self.trade_state.selected = key.to_owned();
            let act = if key == "fishing" {
                "key_fish"
            } else {
                "key_attack"
            };
            self.dispatch_node_scripts("ui_action", act, 0)?;
            self.modify_stamina(-cost);
            return Ok(());
        }
        let mut next_bag = self.backpack.clone();
        let tier = self.trade_tier(key) as u32;
        let (item, amount, facing, source, bonus) = if key == "cook" {
            if !portable && job.zone != self.current_map {
                self.feedback(
                    self.say(
                        "请到农舍灶台，或在手册食谱页烹饪。",
                        "Use the cottage or cook from the recipe page.",
                    )
                    .into(),
                    false,
                );
                return Ok(());
            }
            let recipe = &self.trades.as_ref().unwrap().recipes[self.trade_state.recipe];
            for (item, n) in &recipe.ingredients {
                if next_bag.remove_item(item, *n) != *n {
                    self.feedback(
                        format!(
                            "{}  {}",
                            self.say("缺少", "Missing"),
                            self.display_item_name(item)
                        ),
                        false,
                    );
                    return Ok(());
                }
            }
            (recipe.item.clone(), 1 + tier, self.facing_dir, None, None)
        } else {
            let Some((id, node, _, side)) = self.nearest_source(Some(key)) else {
                self.feedback(job.hint[self.lang()].clone(), false);
                return Ok(());
            };
            let bonus = if tier > 0 { node.bonus } else { None };
            (node.item, 2 + tier, side, Some(id), bonus)
        };
        let add = |bag: &mut Container, id: &str, n: u32| {
            bag.add_item(id, n, ItemQuality::Normal, &self.item_registry) == 0
        };
        if !add(&mut next_bag, &item, amount)
            || bonus.as_ref().is_some_and(|i| !add(&mut next_bag, i, tier))
        {
            self.feedback(
                self.say("行囊已满，请先腾出空位。", "Make room in your bag first.")
                    .into(),
                false,
            );
            return Ok(());
        }
        self.backpack = next_bag;
        if let Some(id) = source {
            if self.trade_state.harvested_day != [self.clock.year, self.clock.day] {
                self.trade_state.harvested.clear();
                self.trade_state.harvested_day = [self.clock.year, self.clock.day];
            }
            self.trade_impact = Some(id.clone());
            self.trade_state.harvested.insert(id);
        } else {
            self.cooked_dishes_count += 1;
        }
        self.trade_state.selected = key.to_owned();
        self.trade_state.record(key);
        self.close_trade_book();
        self.modify_stamina(-cost);
        self.play_trade(key, facing);
        self.sync_inventory_slots();
        let mut msg = format!("{} ×{amount}", self.display_item_name(&item));
        if let Some(b) = bonus {
            msg.push_str(&format!("  +{tier} {}", self.display_item_name(&b)));
        }
        self.feedback(msg, true);
        let _ = self
            .audio_engine
            .play_sfx("sfx_harvest", 0.76, 1.0 + 0.15 * f64::from(tier));
        Ok(())
    }

    pub(super) fn trade_action(&mut self, action: &str) -> Result<bool, String> {
        if action == "key_esc" {
            self.active_dialogue = None;
            self.fishing.cancel();
            self.fishing_hold_reel = false;
            return Ok(false);
        }
        if let Some(key) = action.strip_prefix("trade_select_") {
            if self.trades.as_ref().unwrap().jobs.contains_key(key) {
                self.trade_state.selected = key.to_owned();
                self.trade_feedback.clear();
            }
            return Ok(true);
        }
        match action {
            "trade_upgrade" => self.upgrade_tool(),
            "trade_claim" => self.claim_request(),
            "trade_prev_recipe" | "trade_next_recipe" => {
                let len = self.trades.as_ref().unwrap().recipes.len();
                self.trade_state.recipe = (self.trade_state.recipe
                    + if action == "trade_prev_recipe" {
                        len - 1
                    } else {
                        1
                    })
                    % len;
                self.trade_feedback.clear();
            }
            "trade_travel" | "trade_task_travel" => {
                let data = self.trades.as_ref().unwrap();
                let job = &data.jobs[&self.trade_state.selected];
                let (zone, pos) = if action == "trade_task_travel" {
                    let Some(q) = self.trade_state.next(data) else {
                        return Ok(true);
                    };
                    (
                        q.zone.clone(),
                        data.jobs
                            .get(&q.goal)
                            .filter(|j| j.zone == q.zone)
                            .and_then(|j| j.station),
                    )
                } else {
                    (job.zone.clone(), job.station)
                };
                self.close_trade_book();
                self.switch_zone(&zone, pos)?;
                if let Some(music) = self.zone_docs.get(&zone).and_then(|z| z.bgm_layer.clone()) {
                    self.set_bgm_primary(&music, 0.45);
                }
                let title =
                    display_strings::value(&self.i18n, &format!("zone.{zone}"), &zone).to_owned();
                self.feedback(title, true);
            }
            "trade_use" | "trade_cook" | "key_attack" | "key_fish" => {
                let key = match action {
                    "trade_cook" => "cook",
                    "key_attack" => "combat",
                    "key_fish" => "fishing",
                    _ => self.trade_state.selected.as_str(),
                }
                .to_owned();
                if !self.trades.as_ref().unwrap().jobs.contains_key(&key) {
                    return Ok(false);
                }
                self.use_trade(&key, action == "trade_cook")?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_tracks_completed_actions_and_caps_at_ten() {
        let mut state = Progress::default();
        assert_eq!(state.skill("lumber"), (1, 0));
        for _ in 0..3 {
            state.record("lumber");
        }
        assert_eq!(state.skill("lumber"), (2, 0));
        assert_eq!(state.skill("fruit"), (1, 0));
        for _ in 0..30 {
            state.record("lumber");
        }
        assert_eq!(state.skill("lumber"), (10, 3));
        assert_eq!(state.count("lumber"), 33);
    }

    #[test]
    fn progress_restores_the_tool_and_resource_ids_without_duplicate_upgrades() {
        let mut state: Progress = serde_json::from_str("{}").unwrap();
        state.selected = "mining".into();
        state.record("mining");
        state.improved.insert("mining".into());
        state.improved.insert("mining".into());
        state.harvested_day = [2, 4];
        state.harvested.insert("rock_7".into());
        state.claimed.insert("tutorial".into());
        let data = serde_json::to_string(&state).unwrap();
        let loaded: Progress = serde_json::from_str(&data).unwrap();
        assert_eq!(loaded.tier(&loaded.selected), 1);
        assert_eq!(loaded.count("upgrade"), 1);
        assert_eq!(loaded.harvested_day, [2, 4]);
        assert!(loaded.harvested.contains("rock_7"));
        assert!(loaded.claimed.contains("tutorial"));
    }

    #[test]
    fn jade_saves_can_progress_to_ember_and_frost_per_profession() {
        let mut st: Progress = serde_json::from_str(
            r#"{"selected":"mining","improved":["mining","cook"],"actions":{"mining":6}}"#,
        )
        .unwrap();
        assert_eq!(st.tier("mining"), 1);
        assert_eq!(st.tier("lumber"), 0);
        assert_eq!(st.count("upgrade"), 2);
        for tier in [2, 3] {
            st.promote("mining", tier);
            st = serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
            assert_eq!(st.tier("mining"), tier);
            assert_eq!(st.tier("cook"), 1);
            assert_eq!(st.count("mining"), 6);
            assert_eq!(st.count("upgrade"), tier as u32 + 1);
        }
    }

    #[test]
    fn two_tool_projects_retain_the_old_upgrade_and_cap_new_save_ranks() {
        let old: Job = serde_json::from_str(
            r#"{
                "name":["A","A"], "tools":[["a","a"],["b","b"]],
                "icons":[{"atlas":"a","rect":[0,0,1,1]},{"atlas":"a","rect":[1,0,1,1]}],
                "hint":["",""], "effect":["",""], "zone":"farm", "material":"wood",
                "price":55, "stamina":3, "clips":["ax1","ax2"]
            }"#,
        )
        .unwrap();
        let step = old.next_upgrade(0).unwrap();
        assert_eq!((step.uses, step.amount, step.price), (1, 1, 55));
        let mut state = Progress::default();
        state.promote("lumber", 3);
        assert_eq!(old.tier(&state, "lumber"), 1);
        assert!(old.next_upgrade(1).is_none());
    }

    #[test]
    fn extended_save_checks_tools_and_accepts_the_original_payload_checksum() {
        use agp::gameplay2d::world_sim::*;
        let dir = std::env::temp_dir().join(format!("trade-save-test-{}", std::process::id()));
        let path = dir.join("slot.json");
        let world = SaveV2Payload {
            clock: WorldClock::default(),
            gold: 200,
            current_map: "town".into(),
            player_pos: [0., 1.],
            backpack: Container::new(9),
            shipping_bin: Container::new(3),
            machines: vec![],
            dialogue_flags: BTreeSet::new(),
            npc_friendship: BTreeMap::new(),
            npc_positions: BTreeMap::new(),
        };
        let old_sha = save_atomic(&path, &world).unwrap();
        assert_eq!(old_sha, sha256_hex(&serde_json::to_vec(&world).unwrap()));
        assert!(load_verified_extended(&path).unwrap().extensions.is_empty());
        save_atomic_extended(
            &path,
            &world,
            BTreeMap::from([(SAVE_KEY.into(), "basic".into())]),
        )
        .unwrap();
        let mut save = load_verified_extended(&path).unwrap();
        save.extensions.insert(SAVE_KEY.into(), "upgraded".into());
        std::fs::write(&path, serde_json::to_vec(&save).unwrap()).unwrap();
        assert!(load_verified(&path).unwrap_err().contains("checksum"));
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
