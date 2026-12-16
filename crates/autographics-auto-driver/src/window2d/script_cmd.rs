//! Bidirectional AutoLang 2.0 node-script host protocol (`W2D-20`).
//!
//! Formats deterministic node state contexts into `str` inputs for sandboxed
//! AutoVM `(ctx str) str` entries (`av.text-entry.str/1`) and parses/executes
//! returned host commands atomically against [`Window2dSession`].

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum HostScriptCmd {
    SetExport { key: String, value: f32 },
    AddExport { key: String, delta: f32 },
    MoveNode { node: String, dx: f32, dy: f32 },
    SetVisible { node: String, visible: bool },
    SpawnProp { id: String, atlas: String, x: f32, y: f32, w: f32, h: f32 },
    RemoveProp { id: String },
    SetTile { layer: usize, tx: i32, ty: i32, tile_id: u32 },
    EmitSignal { emitter: String, signal: String },
    PlaySfx { id: String },
    UiSetText { id: String, text: String },
    UiSetProgress { id: String, value: f32 },
    UiShow { id: String, visible: bool },
    SetBanner { text: String },
    AddGold { delta: i64 },
    WarpZone { zone: String, x: Option<f32>, y: Option<f32> },
    InvAdd { item: String, count: u32, quality: ItemQuality },
    InvRemove { item: String, count: u32 },
    InvCraft { recipe: String },
    AnimalFeedPet { target: String },
    AnimalCollect { target: String },
    ArtisanLoad { station_id: String },
    ArtisanAdvance { hours: f32 },
    ArtisanCollect { station_id: String },
    CookDish { recipe_id: String },
    FairSubmit {
        slot: usize,
        item: String,
        quality: ItemQuality,
        category: FairCategory,
        sell_price: u32,
    },
    FairFillBest,
    FairJudge { festival_id: String },
    SleepDay,
    SetBgm { layer: String, fade_sec: f32 },
    SetDusk { enabled: bool },
    SetSeason { season: String },
    AddStamina { delta: f32 },
    SaveSlot { slot: String },
    LoadSlot { slot: String },
}

fn fmt_scalar(v: f32) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.2}")
    }
}

/// Serializes node & session context into a deterministic key=value line.
pub fn format_node_ctx(
    node: &str,
    event: &str,
    arg: &str,
    px: f32,
    py: f32,
    gold: u64,
    tick: u64,
    exports: &BTreeMap<String, f32>,
) -> String {
    let mut out = format!(
        "event={event}:{arg};node={node};px={};py={};gold={gold};tick={tick};",
        fmt_scalar(px),
        fmt_scalar(py),
    );
    for (k, v) in exports {
        out.push_str(k);
        out.push('=');
        out.push_str(&fmt_scalar(*v));
        out.push(';');
    }
    out
}

/// Parses semicolon/newline-separated `op|arg1|arg2...` commands from `.at` output.
pub fn parse_host_commands(raw: &str) -> Vec<HostScriptCmd> {
    let mut cmds = Vec::new();
    for segment in raw.split([';', '\n']) {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('|').collect();
        match parts.as_slice() {
            ["set_export", key, val] => {
                if let Ok(value) = val.trim().parse::<f32>() {
                    if !key.trim().is_empty() && value.is_finite() {
                        cmds.push(HostScriptCmd::SetExport {
                            key: key.trim().to_string(),
                            value,
                        });
                    }
                }
            }
            ["add_export", key, delta] => {
                if let Ok(d) = delta.trim().parse::<f32>() {
                    if !key.trim().is_empty() && d.is_finite() {
                        cmds.push(HostScriptCmd::AddExport {
                            key: key.trim().to_string(),
                            delta: d,
                        });
                    }
                }
            }
            ["move_node", node, dx, dy] => {
                if let (Ok(dx), Ok(dy)) = (dx.trim().parse::<f32>(), dy.trim().parse::<f32>()) {
                    if !node.trim().is_empty() && dx.is_finite() && dy.is_finite() {
                        cmds.push(HostScriptCmd::MoveNode {
                            node: node.trim().to_string(),
                            dx,
                            dy,
                        });
                    }
                }
            }
            ["set_visible", node, vis] => {
                if let Some(visible) = parse_bool_flag(vis.trim()) {
                    if !node.trim().is_empty() {
                        cmds.push(HostScriptCmd::SetVisible {
                            node: node.trim().to_string(),
                            visible,
                        });
                    }
                }
            }
            ["spawn_prop", id, atlas, x, y, w, h] => {
                if let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    w.trim().parse::<f32>(),
                    h.trim().parse::<f32>(),
                ) {
                    if !id.trim().is_empty() && w > 0.0 && h > 0.0 {
                        cmds.push(HostScriptCmd::SpawnProp {
                            id: id.trim().to_string(),
                            atlas: atlas.trim().to_string(),
                            x,
                            y,
                            w,
                            h,
                        });
                    }
                }
            }
            ["set_tile", layer, tx, ty, tile_id] => {
                if let (Ok(layer), Ok(tx), Ok(ty), Ok(tile_id)) = (
                    layer.trim().parse::<usize>(),
                    tx.trim().parse::<i32>(),
                    ty.trim().parse::<i32>(),
                    tile_id.trim().parse::<u32>(),
                ) {
                    cmds.push(HostScriptCmd::SetTile {
                        layer,
                        tx,
                        ty,
                        tile_id,
                    });
                }
            }
            ["emit_signal", emitter, signal] => {
                if !signal.trim().is_empty() {
                    cmds.push(HostScriptCmd::EmitSignal {
                        emitter: emitter.trim().to_string(),
                        signal: signal.trim().to_string(),
                    });
                }
            }
            ["play_sfx", id] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::PlaySfx {
                        id: id.trim().to_string(),
                    });
                }
            }
            ["ui_set_text", id, text] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::UiSetText {
                        id: id.trim().to_string(),
                        text: (*text).to_string(),
                    });
                }
            }
            ["ui_set_progress", id, val] => {
                if let Ok(value) = val.trim().parse::<f32>() {
                    if !id.trim().is_empty() && value.is_finite() {
                        cmds.push(HostScriptCmd::UiSetProgress {
                            id: id.trim().to_string(),
                            value,
                        });
                    }
                }
            }
            ["ui_show", id, vis] => {
                if let Some(visible) = parse_bool_flag(vis.trim()) {
                    if !id.trim().is_empty() {
                        cmds.push(HostScriptCmd::UiShow {
                            id: id.trim().to_string(),
                            visible,
                        });
                    }
                }
            }
            ["set_banner", text] => {
                cmds.push(HostScriptCmd::SetBanner {
                    text: (*text).to_string(),
                });
            }
            ["add_gold", delta] => {
                if let Ok(d) = delta.trim().parse::<i64>() {
                    cmds.push(HostScriptCmd::AddGold { delta: d });
                }
            }
            ["remove_prop", id] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::RemoveProp {
                        id: id.trim().to_string(),
                    });
                }
            }
            ["warp_zone", zone] => {
                if !zone.trim().is_empty() {
                    cmds.push(HostScriptCmd::WarpZone {
                        zone: zone.trim().to_string(),
                        x: None,
                        y: None,
                    });
                }
            }
            ["warp_zone", zone, x, y] => {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if !zone.trim().is_empty() && x.is_finite() && y.is_finite() {
                        cmds.push(HostScriptCmd::WarpZone {
                            zone: zone.trim().to_string(),
                            x: Some(x),
                            y: Some(y),
                        });
                    }
                }
            }
            ["inv_add", item, count] => {
                if let Ok(c) = count.trim().parse::<u32>() {
                    if !item.trim().is_empty() && c > 0 {
                        cmds.push(HostScriptCmd::InvAdd {
                            item: item.trim().to_string(),
                            count: c,
                            quality: ItemQuality::Normal,
                        });
                    }
                }
            }
            ["inv_add", item, count, qual] => {
                if let (Ok(c), Some(quality)) = (count.trim().parse::<u32>(), parse_quality(qual.trim())) {
                    if !item.trim().is_empty() && c > 0 {
                        cmds.push(HostScriptCmd::InvAdd {
                            item: item.trim().to_string(),
                            count: c,
                            quality,
                        });
                    }
                }
            }
            ["inv_remove", item, count] => {
                if let Ok(c) = count.trim().parse::<u32>() {
                    if !item.trim().is_empty() && c > 0 {
                        cmds.push(HostScriptCmd::InvRemove {
                            item: item.trim().to_string(),
                            count: c,
                        });
                    }
                }
            }
            ["inv_craft", recipe] => {
                if !recipe.trim().is_empty() {
                    cmds.push(HostScriptCmd::InvCraft {
                        recipe: recipe.trim().to_string(),
                    });
                }
            }
            ["animal_feed_pet", target] => {
                if !target.trim().is_empty() {
                    cmds.push(HostScriptCmd::AnimalFeedPet {
                        target: target.trim().to_string(),
                    });
                }
            }
            ["animal_collect", target] => {
                if !target.trim().is_empty() {
                    cmds.push(HostScriptCmd::AnimalCollect {
                        target: target.trim().to_string(),
                    });
                }
            }
            ["artisan_load", station_id] => {
                if !station_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::ArtisanLoad {
                        station_id: station_id.trim().to_string(),
                    });
                }
            }
            ["artisan_advance", hours] => {
                if let Ok(h) = hours.trim().parse::<f32>() {
                    if h.is_finite() && h > 0.0 {
                        cmds.push(HostScriptCmd::ArtisanAdvance { hours: h });
                    }
                }
            }
            ["artisan_collect", station_id] => {
                if !station_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::ArtisanCollect {
                        station_id: station_id.trim().to_string(),
                    });
                }
            }
            ["cook_dish", recipe_id] => {
                if !recipe_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::CookDish {
                        recipe_id: recipe_id.trim().to_string(),
                    });
                }
            }
            ["fair_submit", slot, item, qual, cat, price] => {
                if let (Ok(slot), Some(quality), Some(category), Ok(sell_price)) = (
                    slot.trim().parse::<usize>(),
                    parse_quality(qual.trim()),
                    parse_fair_category(cat.trim()),
                    price.trim().parse::<u32>(),
                ) {
                    if slot < 9 && !item.trim().is_empty() {
                        cmds.push(HostScriptCmd::FairSubmit {
                            slot,
                            item: item.trim().to_string(),
                            quality,
                            category,
                            sell_price,
                        });
                    }
                }
            }
            ["fair_fill_best"] => {
                cmds.push(HostScriptCmd::FairFillBest);
            }
            ["fair_judge", festival_id] => {
                if !festival_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::FairJudge {
                        festival_id: festival_id.trim().to_string(),
                    });
                }
            }
            ["sleep_day"] => {
                cmds.push(HostScriptCmd::SleepDay);
            }
            ["set_bgm", layer, fade_sec] => {
                if let Ok(fade) = fade_sec.trim().parse::<f32>() {
                    if !layer.trim().is_empty() && fade.is_finite() {
                        cmds.push(HostScriptCmd::SetBgm {
                            layer: layer.trim().to_string(),
                            fade_sec: fade.max(0.0),
                        });
                    }
                }
            }
            ["set_dusk", flag] => {
                if let Some(enabled) = parse_bool_flag(flag.trim()) {
                    cmds.push(HostScriptCmd::SetDusk { enabled });
                }
            }
            ["set_season", season] => {
                if !season.trim().is_empty() {
                    cmds.push(HostScriptCmd::SetSeason {
                        season: season.trim().to_string(),
                    });
                }
            }
            ["add_stamina", delta] => {
                if let Ok(d) = delta.trim().parse::<f32>() {
                    if d.is_finite() {
                        cmds.push(HostScriptCmd::AddStamina { delta: d });
                    }
                }
            }
            ["save_slot", slot] => {
                if !slot.trim().is_empty() {
                    cmds.push(HostScriptCmd::SaveSlot {
                        slot: slot.trim().to_string(),
                    });
                }
            }
            ["load_slot", slot] => {
                if !slot.trim().is_empty() {
                    cmds.push(HostScriptCmd::LoadSlot {
                        slot: slot.trim().to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    cmds
}

fn parse_bool_flag(raw: &str) -> Option<bool> {
    match raw {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn parse_quality(raw: &str) -> Option<ItemQuality> {
    match raw.to_ascii_lowercase().as_str() {
        "normal" => Some(ItemQuality::Normal),
        "silver" => Some(ItemQuality::Silver),
        "gold" => Some(ItemQuality::Gold),
        "iridium" => Some(ItemQuality::Iridium),
        _ => None,
    }
}

fn parse_fair_category(raw: &str) -> Option<FairCategory> {
    match raw.to_ascii_lowercase().as_str() {
        "crop" => Some(FairCategory::Crop),
        "animal_product" | "animalproduct" => Some(FairCategory::AnimalProduct),
        "artisan" => Some(FairCategory::Artisan),
        "fish" => Some(FairCategory::Fish),
        "mineral" => Some(FairCategory::Mineral),
        "cooking" => Some(FairCategory::Cooking),
        _ => None,
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct QuickSaveSnapshot {
    zone: String,
    day: u32,
    season: String,
    gold: u64,
    stamina: f32,
    is_dusk: bool,
    backpack: Container,
    livestock_collected: usize,
    artisan_collected: usize,
    cooked_dishes_count: usize,
    last_fair_score: u32,
    last_fair_rank: String,
}

impl Window2dSession {
    /// Builds full rich context including zone, livestock, artisan, cooking, fair & inventory counts.
    pub(super) fn format_full_node_ctx(
        &self,
        node: &str,
        event: &str,
        arg: &str,
        px: f32,
        py: f32,
        exports: &BTreeMap<String, f32>,
    ) -> String {
        let mut out = format_node_ctx(node, event, arg, px, py, self.gold, self.script_ticks, exports);
        let animals_zone = self.livestock.animals_in_zone(&self.current_map).len();
        let animals_ready = self
            .livestock
            .animals
            .iter()
            .filter(|a| a.ready_produce.is_some())
            .count();
        let artisan_ready = self
            .artisan_workshop
            .stations
            .iter()
            .filter(|s| s.machine.ready)
            .count();
        let inv_totals = self.backpack.item_totals();
        let inv_sum: u32 = inv_totals.values().copied().sum();
        out.push_str(&format!(
            "zone={};season={};day={};stamina={};dusk={};spd={:.2};animals={};animal_ready={};artisan_ready={};cooked={};fair={};fair_rank={};inv_total={};",
            self.current_map,
            self.season,
            self.day,
            fmt_scalar(self.stamina),
            u8::from(self.is_dusk),
            self.buff_tracker.speed_multiplier(),
            animals_zone,
            animals_ready,
            artisan_ready,
            self.cooked_dishes_count,
            self.last_fair_score,
            self.last_fair_rank,
            inv_sum,
        ));
        for (id, qty) in inv_totals {
            out.push_str(&format!("inv_{id}={qty};"));
        }
        out
    }

    /// Runs every matching `NodeScript2dBinding` hook for `event` (`ready | update | ui_action | signal | interact`).
    pub(super) fn dispatch_node_scripts(
        &mut self,
        event: &str,
        arg: &str,
        depth: u8,
    ) -> Result<(), String> {
        if depth >= 4 {
            return Ok(());
        }
        let Some(cfg) = &self.auto_script_cfg else {
            return Ok(());
        };
        if cfg.node_scripts.is_empty() {
            return Ok(());
        }
        let Some(host) = &self.auto_script else {
            return Ok(());
        };

        let fallback_script = cfg.modules.first().map(|m| m.path.clone());
        let mut pending: Vec<(String, String, String)> = Vec::new();
        for binding in &cfg.node_scripts {
            let hook_opt = match event {
                "ready" => binding.on_ready.as_ref(),
                "update" => binding.on_update.as_ref(),
                "signal" => binding.on_signal.as_ref(),
                "ui_action" => binding.on_ui_action.as_ref(),
                "interact" => binding.on_interact.as_ref(),
                _ => None,
            };
            let Some(hook_name) = hook_opt else {
                continue;
            };
            let Some(script_path) = binding.script.as_ref().or(fallback_script.as_ref()) else {
                continue;
            };
            let key = format!("{script_path}::{hook_name}");
            if host.has_text_entry(&key) {
                pending.push((binding.node_name.clone(), key, arg.to_string()));
            }
        }

        if pending.is_empty() {
            return Ok(());
        }

        for (node_name, key, hook_arg) in pending {
            let ppos = self.physics.body_pos(self.player_body).unwrap_or([0.0, 0.0]);
            let ctx = {
                let exports = self
                    .node_script_exports
                    .get(&node_name)
                    .cloned()
                    .unwrap_or_default();
                self.format_full_node_ctx(&node_name, event, &hook_arg, ppos[0], ppos[1], &exports)
            };
            let raw_out = {
                let Some(host) = &self.auto_script else {
                    break;
                };
                host.call_text(&key, &ctx)?
            };
            let cmds = parse_host_commands(&raw_out);
            self.apply_host_script_commands(&node_name, &cmds, depth)?;
        }
        Ok(())
    }

    fn apply_host_script_commands(
        &mut self,
        owner_node: &str,
        cmds: &[HostScriptCmd],
        depth: u8,
    ) -> Result<(), String> {
        let mut emitted_signals: Vec<String> = Vec::new();
        for cmd in cmds {
            match cmd {
                HostScriptCmd::SetExport { key, value } => {
                    self.node_script_exports
                        .entry(owner_node.to_string())
                        .or_default()
                        .insert(key.clone(), *value);
                }
                HostScriptCmd::AddExport { key, delta } => {
                    let entry = self
                        .node_script_exports
                        .entry(owner_node.to_string())
                        .or_default()
                        .entry(key.clone())
                        .or_insert(0.0);
                    *entry += *delta;
                }
                HostScriptCmd::MoveNode { node, dx, dy } => {
                    let target = self
                        .scene_tree
                        .find_by_path(node)
                        .or_else(|| {
                            self.scene_tree.iter_preorder().into_iter().find(|&id| {
                                self.scene_tree
                                    .get(id)
                                    .is_some_and(|n| n.name == *node)
                            })
                        });
                    if let Some(id) = target {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.local.position[0] += *dx;
                            n.local.position[1] += *dy;
                            self.scene_tree.mark_dirty_recursive(id);
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::SetVisible { node, visible } => {
                    let target = self
                        .scene_tree
                        .find_by_path(node)
                        .or_else(|| {
                            self.scene_tree.iter_preorder().into_iter().find(|&id| {
                                self.scene_tree
                                    .get(id)
                                    .is_some_and(|n| n.name == *node)
                            })
                        });
                    if let Some(id) = target {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.visible = *visible;
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::SpawnProp {
                    id,
                    atlas,
                    x,
                    y,
                    w,
                    h,
                } => {
                    self.props.push(PropDoc {
                        id: id.clone(),
                        atlas: atlas.clone(),
                        rect: [0, 0, 16, 16],
                        world_pos: [*x, *y],
                        size: [*w, *h],
                        foot_y: *y + *h,
                        autobump: None,
                        foot_ratio: None,
                        collider_height: None,
                        effect: None,
                        blend_mode: SpriteBlendMode::Alpha,
                        rotation: 0.0,
                        pivot: [0.5, 0.5],
                        normal_atlas: None,
                        specular_atlas: None,
                        auto_normal_strength: None,
                        specular_strength: None,
                        shininess: None,
                        occluder_box: None,
                        custom_material: None,
                        material_params: [[0.0; 4]; 4],
                    });
                }
                HostScriptCmd::SetTile {
                    layer,
                    tx,
                    ty,
                    tile_id,
                } => {
                    if *layer < self.map.layers().len() {
                        let _ = self.map.set_tile(*layer, *tx, *ty, TileCellV2::new(*tile_id));
                    }
                }
                HostScriptCmd::EmitSignal { emitter, signal } => {
                    let src_id = self
                        .scene_tree
                        .find_by_path(emitter)
                        .or_else(|| self.scene_tree.roots().first().copied())
                        .unwrap_or(NodeId::INVALID);
                    self.signal_bus.emit(
                        src_id,
                        signal.clone(),
                        SignalPayload::Str(owner_node.to_string()),
                    );
                    emitted_signals.push(signal.clone());
                }
                HostScriptCmd::PlaySfx { id } => {
                    self.node_script_sfx_played.push(id.clone());
                }
                HostScriptCmd::UiSetText { id, text } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_text(id, text.clone());
                    }
                }
                HostScriptCmd::UiSetProgress { id, value } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_progress(id, *value);
                    }
                }
                HostScriptCmd::UiShow { id, visible } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_visible(id, *visible);
                    }
                }
                HostScriptCmd::SetBanner { text } => {
                    self.node_script_banner = text.clone();
                }
                HostScriptCmd::AddGold { delta } => {
                    if *delta >= 0 {
                        self.gold = self.gold.saturating_add(*delta as u64);
                    } else {
                        self.gold = self.gold.saturating_sub(delta.unsigned_abs());
                    }
                }
                HostScriptCmd::RemoveProp { id } => {
                    self.props.retain(|p| p.id != *id);
                }
                HostScriptCmd::WarpZone { zone, x, y } => {
                    let spawn = x.zip(*y).map(|(px, py)| [px, py]);
                    self.switch_zone(zone, spawn)?;
                }
                HostScriptCmd::InvAdd { item, count, quality } => {
                    let _ = self
                        .backpack
                        .add_item(item, *count, *quality, &self.item_registry);
                }
                HostScriptCmd::InvRemove { item, count } => {
                    let _ = self.backpack.remove_item(item, *count);
                }
                HostScriptCmd::InvCraft { recipe } => {
                    let _ = self
                        .crafting_book
                        .craft(recipe, &mut self.backpack, &self.item_registry);
                }
                HostScriptCmd::AnimalFeedPet { target } => {
                    if target == "all" {
                        let ids: Vec<String> = self
                            .livestock
                            .animals_in_zone(&self.current_map)
                            .iter()
                            .map(|a| a.id.clone())
                            .collect();
                        for aid in ids {
                            let _ = self.livestock.feed_animal(&aid);
                            let _ = self.livestock.pet_animal(&aid);
                        }
                        self.livestock.graze_all_in_zone(&self.current_map, true);
                    } else {
                        let _ = self.livestock.feed_animal(target);
                        let _ = self.livestock.pet_animal(target);
                    }
                }
                HostScriptCmd::AnimalCollect { target } => {
                    let ids: Vec<String> = if target == "all" {
                        self.livestock
                            .animals_in_zone(&self.current_map)
                            .iter()
                            .map(|a| a.id.clone())
                            .collect()
                    } else {
                        vec![target.clone()]
                    };
                    for aid in ids {
                        if let Ok(Some(_)) = self.livestock.collect_produce(
                            &aid,
                            &mut self.backpack,
                            &self.item_registry,
                        ) {
                            self.livestock_collected += 1;
                        }
                    }
                }
                HostScriptCmd::ArtisanLoad { station_id } => {
                    let ids: Vec<String> = if station_id == "all" {
                        self.artisan_workshop
                            .stations_in_zone(&self.current_map)
                            .iter()
                            .map(|s| s.id.clone())
                            .collect()
                    } else {
                        vec![station_id.clone()]
                    };
                    for sid in ids {
                        let _ = self.artisan_workshop.load_station(&sid, &mut self.backpack);
                    }
                }
                HostScriptCmd::ArtisanAdvance { hours } => {
                    self.artisan_workshop.advance_hours(*hours);
                }
                HostScriptCmd::ArtisanCollect { station_id } => {
                    let ids: Vec<String> = if station_id == "all" {
                        self.artisan_workshop
                            .stations_in_zone(&self.current_map)
                            .iter()
                            .map(|s| s.id.clone())
                            .collect()
                    } else {
                        vec![station_id.clone()]
                    };
                    for sid in ids {
                        if let Ok(Some(_)) = self.artisan_workshop.collect_station(
                            &sid,
                            &mut self.backpack,
                            &self.item_registry,
                        ) {
                            self.artisan_collected += 1;
                        }
                    }
                }
                HostScriptCmd::CookDish { recipe_id } => {
                    if let Ok(outcome) =
                        self.cooking_book
                            .cook(recipe_id, &mut self.backpack, &self.item_registry)
                    {
                        self.stamina = (self.stamina + outcome.stamina_restore as f32)
                            .clamp(0.0, self.max_stamina);
                        if let Some(buff) = outcome.buff {
                            self.buff_tracker.apply_buff(buff);
                        }
                        self.cooked_dishes_count += 1;
                    }
                }
                HostScriptCmd::FairSubmit {
                    slot,
                    item,
                    quality,
                    category,
                    sell_price,
                } => {
                    let _ = self.festival_book.submit_display_slot(
                        *slot,
                        FairDisplaySlot {
                            item_id: item.clone(),
                            quality: *quality,
                            category: *category,
                            sell_price: *sell_price,
                        },
                    );
                }
                HostScriptCmd::FairFillBest => {
                    self.fill_best_festival_display();
                }
                HostScriptCmd::FairJudge { festival_id } => {
                    if let Ok(judgment) = self.festival_book.evaluate_fair(festival_id) {
                        self.gold = self.gold.saturating_add(judgment.gold_reward);
                        self.last_fair_score = judgment.total_score;
                        self.last_fair_rank = format!("{:?}", judgment.rank);
                    }
                }
                HostScriptCmd::SleepDay => {
                    self.day = self.day.saturating_add(1);
                    self.stamina = self.max_stamina;
                    self.set_dusk(false);
                    let _ = self.livestock.advance_day(&self.item_registry);
                    self.artisan_workshop.advance_hours(8.0);
                }
                HostScriptCmd::SetBgm { layer, fade_sec } => {
                    self.set_bgm_primary(layer, *fade_sec);
                }
                HostScriptCmd::SetDusk { enabled } => {
                    self.set_dusk(*enabled);
                }
                HostScriptCmd::SetSeason { season } => {
                    self.season = season.clone();
                }
                HostScriptCmd::AddStamina { delta } => {
                    self.stamina = (self.stamina + *delta).clamp(0.0, self.max_stamina);
                }
                HostScriptCmd::SaveSlot { slot } => {
                    let snap = QuickSaveSnapshot {
                        zone: self.current_map.clone(),
                        day: self.day,
                        season: self.season.clone(),
                        gold: self.gold,
                        stamina: self.stamina,
                        is_dusk: self.is_dusk,
                        backpack: self.backpack.clone(),
                        livestock_collected: self.livestock_collected,
                        artisan_collected: self.artisan_collected,
                        cooked_dishes_count: self.cooked_dishes_count,
                        last_fair_score: self.last_fair_score,
                        last_fair_rank: self.last_fair_rank.clone(),
                    };
                    if let Ok(json) = serde_json::to_string(&snap) {
                        self.save_slots_mem.insert(slot.clone(), json);
                    }
                }
                HostScriptCmd::LoadSlot { slot } => {
                    if let Some(raw) = self.save_slots_mem.get(slot).cloned() {
                        if let Ok(snap) = serde_json::from_str::<QuickSaveSnapshot>(&raw) {
                            let _ = self.switch_zone(&snap.zone, None);
                            self.day = snap.day;
                            self.season = snap.season;
                            self.gold = snap.gold;
                            self.stamina = snap.stamina;
                            self.set_dusk(snap.is_dusk);
                            self.backpack = snap.backpack;
                            self.livestock_collected = snap.livestock_collected;
                            self.artisan_collected = snap.artisan_collected;
                            self.cooked_dishes_count = snap.cooked_dishes_count;
                            self.last_fair_score = snap.last_fair_score;
                            self.last_fair_rank = snap.last_fair_rank;
                            self.save_verified = true;
                        }
                    }
                }
            }
            self.node_script_commands_executed += 1;
            self.script_commands_executed += 1;
        }
        for sig in emitted_signals {
            self.dispatch_node_scripts("signal", &sig, depth + 1)?;
        }
        Ok(())
    }

    fn fill_best_festival_display(&mut self) {
        let mut candidates: Vec<(FairDisplaySlot, u32)> = Vec::new();
        for stack in self.backpack.slots.iter().flatten() {
            let cat = self
                .item_categories
                .get(&stack.item_id)
                .copied()
                .unwrap_or(FairCategory::Crop);
            let sell_price = self
                .item_registry
                .get(&stack.item_id)
                .map(|d| d.sell_price)
                .unwrap_or(50);
            let q_bonus = match stack.quality {
                ItemQuality::Iridium => 400,
                ItemQuality::Gold => 300,
                ItemQuality::Silver => 200,
                ItemQuality::Normal => 100,
            };
            for _ in 0..stack.count.min(3) {
                candidates.push((
                    FairDisplaySlot {
                        item_id: stack.item_id.clone(),
                        quality: stack.quality,
                        category: cat,
                        sell_price,
                    },
                    q_bonus + sell_price,
                ));
            }
        }
        candidates.sort_by(|a, b| b.1.cmp(&a.1));

        self.festival_book.clear_display();
        let mut chosen: Vec<FairDisplaySlot> = Vec::new();
        let mut seen_cats: BTreeSet<FairCategory> = BTreeSet::new();
        let mut used_indices: BTreeSet<usize> = BTreeSet::new();

        // First pick one highest-scoring item per distinct FairCategory for diversity points.
        for (idx, (slot, _)) in candidates.iter().enumerate() {
            if chosen.len() >= 9 {
                break;
            }
            if seen_cats.insert(slot.category) {
                chosen.push(slot.clone());
                used_indices.insert(idx);
            }
        }
        // Fill remaining of the 9 fair slots with top quality/value items.
        for (idx, (slot, _)) in candidates.iter().enumerate() {
            if chosen.len() >= 9 {
                break;
            }
            if !used_indices.contains(&idx) {
                chosen.push(slot.clone());
            }
        }
        for (slot_idx, slot) in chosen.into_iter().enumerate() {
            let _ = self.festival_book.submit_display_slot(slot_idx, slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w2d20_format_ctx_and_parse_commands_roundtrip() {
        let mut exports = BTreeMap::new();
        exports.insert("boss_hp".into(), 100.0);
        exports.insert("step".into(), 0.25);
        let ctx = format_node_ctx("BossCtrl", "ui_action", "attack", 2.0, 3.5, 50, 7, &exports);
        assert!(ctx.contains("event=ui_action:attack;"));
        assert!(ctx.contains("node=BossCtrl;"));
        assert!(ctx.contains("gold=50;"));
        assert!(ctx.contains("boss_hp=100;"));
        assert!(ctx.contains("step=0.25;"));

        let parsed = parse_host_commands(
            "add_export|boss_hp|-40;ui_set_progress|boss_bar|60;\n\
             ui_set_text|status|[color=#FFD166]Hit![/color];emit_signal|BossCtrl|boss_hit;\
             play_sfx|sword_hit;set_tile|0|2|1|2;set_banner|Boss struck!;add_gold|25;invalid|line",
        );
        assert_eq!(parsed.len(), 8);
        assert_eq!(
            parsed[0],
            HostScriptCmd::AddExport {
                key: "boss_hp".into(),
                delta: -40.0
            }
        );
        assert_eq!(
            parsed[4],
            HostScriptCmd::PlaySfx {
                id: "sword_hit".into()
            }
        );
        assert_eq!(parsed[7], HostScriptCmd::AddGold { delta: 25 });
    }
}
