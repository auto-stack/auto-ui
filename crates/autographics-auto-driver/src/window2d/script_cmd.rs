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
    TryWarpZone { zone: String },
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
    FarmInteract,
    FarmHoe,
    FarmPlant { crop_id: String },
    FarmWater,
    FarmHarvest,
    ShipItem { item: String, count: u32 },
    SelectHotbar { slot: usize },
    SelectBagSlot { slot: usize },
    EatItem { target: String },
    AddHp { delta: i32 },
    SyncVitalsUi,
    BagToHotbar,
    ShipSelected,
    SyncInventoryUi,
    UiSetTexture { id: String, atlas: String, rect: [u32; 4] },
    SpawnFloatText { text: String, color: [f32; 4] },
    PlayActionAnim { clip: String, dur: f32 },
    SetWeather { weather: Weather },
    FadeWarp { zone: String, x: Option<f32>, y: Option<f32> },
    NpcTalk { npc_id: String },
    DialogueChoose { choice_idx: usize },
    NpcGift { npc_id: String, item_id: String },
    ShopBuy { item_id: String, count: u32 },
    ShopSell { item_id: String, count: u32 },
    QuestAdvance { quest_id: String, delta: u32 },
    QuestClaim { quest_id: String },
    FishCast { fish_id: String },
    FishReel { hold: bool },
    FishCancel,
    MeleeSwing { damage: i32, range: f32 },
    MineDescend,
    KvSet { key: String, value: String },
    KvAdd { key: String, delta: f64 },
    KvSave { slot: String },
    KvLoad { slot: String },
    NodeSpawn {
        name: String,
        atlas: String,
        rect: [u32; 4],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        z_index: i32,
    },
    NodeMove { name: String, dx: f32, dy: f32 },
    NodeSetPos { name: String, x: f32, y: f32 },
    NodeSetRot { name: String, rad: f32 },
    NodeSetModulate { name: String, color: [f32; 4] },
    NodeTween { name: String, target_x: f32, target_y: f32, dur: f32 },
    NodeFree { name: String },
    PhysicsRaycast {
        tag: String,
        ox: f32,
        oy: f32,
        dx: f32,
        dy: f32,
        max_dist: f32,
    },
    CamShake { trauma: f32 },
    SetMinimap { enabled: bool },
    UiSetSlider { id: String, value: f32 },
    UiSetTab { id: String, index: usize },
    UiSetCheckbox { id: String, checked: bool },
    UiSetLineEdit { id: String, text: String },
    NodeVel { name: String, vx: f32, vy: f32, ttl: Option<f32> },
    TimerStart { id: String, seconds: f32 },
    AreaSpawn { id: String, x: f32, y: f32, half_w: f32, half_h: f32 },
    LightSpawn { id: String, x: f32, y: f32, radius: f32, r: f32, g: f32, b: f32, intensity: f32 },
    LightMove { id: String, x: f32, y: f32 },
    LightRemove { id: String },
    ParticlesBurst { id: String, x: f32, y: f32, count: usize, preset: String },
    NavFindPath { sx: f32, sy: f32, gx: f32, gy: f32 },
    AudioBusVol { bus: AudioBus, volume: f64 },
    PlaySfxAt { id: String, x: f32, y: f32 },
    SetLocale { locale: String },
    WaterRipple { x: f32, y: f32, strength: f32 },
    FoliageScatter {
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        count: usize,
        seed: u64,
    },
    PostfxGrade {
        lut: ColorGradePreset,
        fog_density: Option<f32>,
    },
    SfxRand { pool: String },
    SfxSurface { surface: String },
    BgmDuck { factor: f64, hold_sec: f32 },
    BgmStinger {
        clip: String,
        duck_factor: f64,
        hold_sec: f32,
    },
    CombatAction { move_id: String },
    CombatGuard { guard_sec: f32, parry_sec: f32 },
    CombatDash { dx: f32, dy: f32, iframe_sec: f32 },
    CombatHitstop { sec: f32 },
    CombatTimeScale { scale: f32, dur_sec: f32 },
    CombatStatus {
        target: String,
        kind: StatusEffectKind,
        stacks: u32,
        dur_sec: f32,
    },
    CombatTelegraph {
        id: String,
        x: f32,
        y: f32,
        radius: f32,
        dur_sec: f32,
    },
    CombatSlash {
        x: f32,
        y: f32,
        radius: f32,
        start_deg: f32,
        end_deg: f32,
        color: [f32; 4],
    },
    CombatEnemyStrike { enemy_id: String },
    DlgGraphStart { graph_id: String },
    DlgGraphChoose { choice_idx: usize },
    QuestDagStart { quest_id: String },
    QuestDagAdvance {
        quest_id: String,
        objective_id: String,
        delta: u32,
    },
    QuestDagBranch {
        quest_id: String,
        flag_key: String,
        flag_val: String,
    },
    QuestDagClaim { quest_id: String },
    SkillCast { skill_id: String },
    EquipItem { item_id: String },
    UnequipSlot { slot: EquipSlot },
    LootRoll { table_id: String, seed: u64 },
    CurveEval { curve_id: String, x: f32, kv_key: String },
    SimCombat { preset_id: String, trials: u32 },
    SimEconomy { preset_id: String, days: u32 },
    IkSetTarget {
        skeleton_id: String,
        constraint_id: String,
        x: f32,
        y: f32,
        weight: Option<f32>,
    },
    ActionClipPlay {
        clip_id: String,
        facing_x: f32,
    },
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
            ["try_warp_zone", zone] if !zone.trim().is_empty() => {
                cmds.push(HostScriptCmd::TryWarpZone { zone: zone.trim().to_string() });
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
            ["farm_interact"] => cmds.push(HostScriptCmd::FarmInteract),
            ["farm_hoe"] => cmds.push(HostScriptCmd::FarmHoe),
            ["farm_plant", crop] => {
                if !crop.trim().is_empty() {
                    cmds.push(HostScriptCmd::FarmPlant {
                        crop_id: crop.trim().to_string(),
                    });
                }
            }
            ["farm_water"] => cmds.push(HostScriptCmd::FarmWater),
            ["farm_harvest"] => cmds.push(HostScriptCmd::FarmHarvest),
            ["ship_item", item, count] => {
                if let Ok(c) = count.trim().parse::<u32>() {
                    if !item.trim().is_empty() && c > 0 {
                        cmds.push(HostScriptCmd::ShipItem {
                            item: item.trim().to_string(),
                            count: c,
                        });
                    }
                }
            }
            ["select_hotbar", slot] => {
                if let Ok(s) = slot.trim().parse::<usize>() {
                    cmds.push(HostScriptCmd::SelectHotbar { slot: s.min(8) });
                }
            }
            ["select_bag", slot] => {
                if let Ok(s) = slot.trim().parse::<usize>() {
                    cmds.push(HostScriptCmd::SelectBagSlot { slot: s });
                }
            }
            ["eat_item"] | ["use_item"] => {
                cmds.push(HostScriptCmd::EatItem {
                    target: "selected".into(),
                });
            }
            ["eat_item", target] | ["use_item", target] => {
                cmds.push(HostScriptCmd::EatItem {
                    target: target.trim().to_string(),
                });
            }
            ["add_hp", delta] => {
                if let Ok(d) = delta.trim().parse::<i32>() {
                    cmds.push(HostScriptCmd::AddHp { delta: d });
                }
            }
            ["sync_vitals_ui"] => cmds.push(HostScriptCmd::SyncVitalsUi),
            ["bag_to_hotbar"] => cmds.push(HostScriptCmd::BagToHotbar),
            ["ship_selected"] => cmds.push(HostScriptCmd::ShipSelected),
            ["sync_inv_ui"] => cmds.push(HostScriptCmd::SyncInventoryUi),
            ["ui_set_tex", id, atlas, x, y, w, h] => {
                if let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
                    x.trim().parse::<u32>(),
                    y.trim().parse::<u32>(),
                    w.trim().parse::<u32>(),
                    h.trim().parse::<u32>(),
                ) {
                    if !id.trim().is_empty() && !atlas.trim().is_empty() {
                        cmds.push(HostScriptCmd::UiSetTexture {
                            id: id.trim().to_string(),
                            atlas: atlas.trim().to_string(),
                            rect: [x, y, w, h],
                        });
                    }
                }
            }
            ["float_text", text, hex] => {
                if !text.trim().is_empty() {
                    cmds.push(HostScriptCmd::SpawnFloatText {
                        text: text.trim().to_string(),
                        color: parse_hex_color(hex.trim()),
                    });
                }
            }
            ["play_anim", clip, dur] => {
                if let Ok(d) = dur.trim().parse::<f32>() {
                    if !clip.trim().is_empty() && d.is_finite() {
                        cmds.push(HostScriptCmd::PlayActionAnim {
                            clip: clip.trim().to_string(),
                            dur: d.max(0.05),
                        });
                    }
                }
            }
            ["set_weather", w] => {
                let parsed = match w.trim().to_ascii_lowercase().as_str() {
                    "sunny" => Some(Weather::Sunny),
                    "rain" | "rainy" => Some(Weather::Rain),
                    "breeze" | "windy" => Some(Weather::Breeze),
                    "snow" | "snowy" => Some(Weather::Snow),
                    _ => None,
                };
                if let Some(weather) = parsed {
                    cmds.push(HostScriptCmd::SetWeather { weather });
                }
            }
            ["fade_warp", zone] => {
                if !zone.trim().is_empty() {
                    cmds.push(HostScriptCmd::FadeWarp {
                        zone: zone.trim().to_string(),
                        x: None,
                        y: None,
                    });
                }
            }
            ["fade_warp", zone, x, y] => {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if !zone.trim().is_empty() && x.is_finite() && y.is_finite() {
                        cmds.push(HostScriptCmd::FadeWarp {
                            zone: zone.trim().to_string(),
                            x: Some(x),
                            y: Some(y),
                        });
                    }
                }
            }
            ["npc_talk", npc_id] => {
                if !npc_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::NpcTalk {
                        npc_id: npc_id.trim().to_string(),
                    });
                }
            }
            ["dialogue_choose", idx] => {
                if let Ok(choice_idx) = idx.trim().parse::<usize>() {
                    cmds.push(HostScriptCmd::DialogueChoose { choice_idx });
                }
            }
            ["npc_gift", npc_id, item_id] => {
                if !npc_id.trim().is_empty() && !item_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::NpcGift {
                        npc_id: npc_id.trim().to_string(),
                        item_id: item_id.trim().to_string(),
                    });
                }
            }
            ["shop_buy", item_id, count] => {
                if let Ok(c) = count.trim().parse::<u32>() {
                    if !item_id.trim().is_empty() && c > 0 {
                        cmds.push(HostScriptCmd::ShopBuy {
                            item_id: item_id.trim().to_string(),
                            count: c,
                        });
                    }
                }
            }
            ["shop_sell", item_id, count] => {
                if let Ok(c) = count.trim().parse::<u32>() {
                    if !item_id.trim().is_empty() && c > 0 {
                        cmds.push(HostScriptCmd::ShopSell {
                            item_id: item_id.trim().to_string(),
                            count: c,
                        });
                    }
                }
            }
            ["quest_advance", quest_id, delta] => {
                if let Ok(d) = delta.trim().parse::<u32>() {
                    if !quest_id.trim().is_empty() && d > 0 {
                        cmds.push(HostScriptCmd::QuestAdvance {
                            quest_id: quest_id.trim().to_string(),
                            delta: d,
                        });
                    }
                }
            }
            ["quest_claim", quest_id] => {
                if !quest_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::QuestClaim {
                        quest_id: quest_id.trim().to_string(),
                    });
                }
            }
            ["fish_cast", fish_id] => {
                if !fish_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::FishCast {
                        fish_id: fish_id.trim().to_string(),
                    });
                }
            }
            ["fish_reel", flag] => {
                if let Some(hold) = parse_bool_flag(flag.trim()) {
                    cmds.push(HostScriptCmd::FishReel { hold });
                }
            }
            ["fish_cancel"] => cmds.push(HostScriptCmd::FishCancel),
            ["melee_swing", dmg, range] => {
                if let (Ok(damage), Ok(range)) = (dmg.trim().parse::<i32>(), range.trim().parse::<f32>()) {
                    if range.is_finite() && range > 0.0 {
                        cmds.push(HostScriptCmd::MeleeSwing { damage, range });
                    }
                }
            }
            ["mine_descend"] => cmds.push(HostScriptCmd::MineDescend),
            ["kv_set", key, value] => {
                if !key.trim().is_empty() {
                    cmds.push(HostScriptCmd::KvSet {
                        key: key.trim().to_string(),
                        value: value.trim().to_string(),
                    });
                }
            }
            ["kv_add", key, delta] => {
                if let Ok(d) = delta.trim().parse::<f64>() {
                    if !key.trim().is_empty() && d.is_finite() {
                        cmds.push(HostScriptCmd::KvAdd {
                            key: key.trim().to_string(),
                            delta: d,
                        });
                    }
                }
            }
            ["kv_save", slot] => {
                if !slot.trim().is_empty() {
                    cmds.push(HostScriptCmd::KvSave {
                        slot: slot.trim().to_string(),
                    });
                }
            }
            ["kv_load", slot] => {
                if !slot.trim().is_empty() {
                    cmds.push(HostScriptCmd::KvLoad {
                        slot: slot.trim().to_string(),
                    });
                }
            }
            ["node_spawn", name, atlas, rx, ry, rw, rh, x, y, z] => {
                if let (Ok(rx), Ok(ry), Ok(rw), Ok(rh), Ok(x), Ok(y), Ok(z_index)) = (
                    rx.trim().parse::<u32>(),
                    ry.trim().parse::<u32>(),
                    rw.trim().parse::<u32>(),
                    rh.trim().parse::<u32>(),
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    z.trim().parse::<i32>(),
                ) {
                    if !name.trim().is_empty() {
                        cmds.push(HostScriptCmd::NodeSpawn {
                            name: name.trim().to_string(),
                            atlas: atlas.trim().to_string(),
                            rect: [rx, ry, rw, rh],
                            x,
                            y,
                            w: 1.0,
                            h: 1.0,
                            z_index,
                        });
                    }
                }
            }
            ["node_spawn", name, atlas, rx, ry, rw, rh, x, y, w, h, z] => {
                if let (
                    Ok(rx),
                    Ok(ry),
                    Ok(rw),
                    Ok(rh),
                    Ok(x),
                    Ok(y),
                    Ok(w),
                    Ok(h),
                    Ok(z_index),
                ) = (
                    rx.trim().parse::<u32>(),
                    ry.trim().parse::<u32>(),
                    rw.trim().parse::<u32>(),
                    rh.trim().parse::<u32>(),
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    w.trim().parse::<f32>(),
                    h.trim().parse::<f32>(),
                    z.trim().parse::<i32>(),
                ) {
                    if !name.trim().is_empty() && w > 0.0 && h > 0.0 {
                        cmds.push(HostScriptCmd::NodeSpawn {
                            name: name.trim().to_string(),
                            atlas: atlas.trim().to_string(),
                            rect: [rx, ry, rw, rh],
                            x,
                            y,
                            w,
                            h,
                            z_index,
                        });
                    }
                }
            }
            ["node_move", name, dx, dy] => {
                if let (Ok(dx), Ok(dy)) = (dx.trim().parse::<f32>(), dy.trim().parse::<f32>()) {
                    if !name.trim().is_empty() && dx.is_finite() && dy.is_finite() {
                        cmds.push(HostScriptCmd::NodeMove {
                            name: name.trim().to_string(),
                            dx,
                            dy,
                        });
                    }
                }
            }
            ["node_set_pos", name, x, y] => {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if !name.trim().is_empty() && x.is_finite() && y.is_finite() {
                        cmds.push(HostScriptCmd::NodeSetPos {
                            name: name.trim().to_string(),
                            x,
                            y,
                        });
                    }
                }
            }
            ["node_set_rot", name, rad] => {
                if let Ok(rad) = rad.trim().parse::<f32>() {
                    if !name.trim().is_empty() && rad.is_finite() {
                        cmds.push(HostScriptCmd::NodeSetRot {
                            name: name.trim().to_string(),
                            rad,
                        });
                    }
                }
            }
            ["node_set_modulate", name, hex] => {
                if !name.trim().is_empty() {
                    cmds.push(HostScriptCmd::NodeSetModulate {
                        name: name.trim().to_string(),
                        color: parse_hex_color(hex.trim()),
                    });
                }
            }
            ["node_tween", name, tx, ty, dur] => {
                if let (Ok(target_x), Ok(target_y), Ok(dur)) = (
                    tx.trim().parse::<f32>(),
                    ty.trim().parse::<f32>(),
                    dur.trim().parse::<f32>(),
                ) {
                    if !name.trim().is_empty() && dur >= 0.0 {
                        cmds.push(HostScriptCmd::NodeTween {
                            name: name.trim().to_string(),
                            target_x,
                            target_y,
                            dur,
                        });
                    }
                }
            }
            ["node_free", name] => {
                if !name.trim().is_empty() {
                    cmds.push(HostScriptCmd::NodeFree {
                        name: name.trim().to_string(),
                    });
                }
            }
            ["physics_raycast", tag, ox, oy, dx, dy, max_dist] => {
                if let (Ok(ox), Ok(oy), Ok(dx), Ok(dy), Ok(max_dist)) = (
                    ox.trim().parse::<f32>(),
                    oy.trim().parse::<f32>(),
                    dx.trim().parse::<f32>(),
                    dy.trim().parse::<f32>(),
                    max_dist.trim().parse::<f32>(),
                ) {
                    if !tag.trim().is_empty() && max_dist > 0.0 {
                        cmds.push(HostScriptCmd::PhysicsRaycast {
                            tag: tag.trim().to_string(),
                            ox,
                            oy,
                            dx,
                            dy,
                            max_dist,
                        });
                    }
                }
            }
            ["cam_shake", trauma] => {
                if let Ok(trauma) = trauma.trim().parse::<f32>() {
                    if trauma.is_finite() && trauma > 0.0 {
                        cmds.push(HostScriptCmd::CamShake { trauma });
                    }
                }
            }
            ["set_minimap", flag] => {
                if let Some(enabled) = parse_bool_flag(flag.trim()) {
                    cmds.push(HostScriptCmd::SetMinimap { enabled });
                }
            }
            ["ui_set_slider", id, val] => {
                if let Ok(value) = val.trim().parse::<f32>() {
                    if !id.trim().is_empty() && value.is_finite() {
                        cmds.push(HostScriptCmd::UiSetSlider {
                            id: id.trim().to_string(),
                            value,
                        });
                    }
                }
            }
            ["ui_set_tab", id, idx] => {
                if let Ok(index) = idx.trim().parse::<usize>() {
                    if !id.trim().is_empty() {
                        cmds.push(HostScriptCmd::UiSetTab {
                            id: id.trim().to_string(),
                            index,
                        });
                    }
                }
            }
            ["ui_set_checkbox", id, flag] => {
                if let Some(checked) = parse_bool_flag(flag.trim()) {
                    if !id.trim().is_empty() {
                        cmds.push(HostScriptCmd::UiSetCheckbox {
                            id: id.trim().to_string(),
                            checked,
                        });
                    }
                }
            }
            ["ui_set_line_edit", id, text] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::UiSetLineEdit {
                        id: id.trim().to_string(),
                        text: text.to_string(),
                    });
                }
            }
            ["node_vel", name, vx, vy] => {
                if let (Ok(vx), Ok(vy)) = (vx.trim().parse::<f32>(), vy.trim().parse::<f32>()) {
                    if !name.trim().is_empty() && vx.is_finite() && vy.is_finite() {
                        cmds.push(HostScriptCmd::NodeVel {
                            name: name.trim().to_string(),
                            vx,
                            vy,
                            ttl: None,
                        });
                    }
                }
            }
            ["node_vel", name, vx, vy, ttl] => {
                if let (Ok(vx), Ok(vy), Ok(ttl)) = (
                    vx.trim().parse::<f32>(),
                    vy.trim().parse::<f32>(),
                    ttl.trim().parse::<f32>(),
                ) {
                    if !name.trim().is_empty() && vx.is_finite() && vy.is_finite() && ttl > 0.0 {
                        cmds.push(HostScriptCmd::NodeVel {
                            name: name.trim().to_string(),
                            vx,
                            vy,
                            ttl: Some(ttl),
                        });
                    }
                }
            }
            ["timer_start", id, sec] => {
                if let Ok(seconds) = sec.trim().parse::<f32>() {
                    if !id.trim().is_empty() && seconds.is_finite() && seconds >= 0.0 {
                        cmds.push(HostScriptCmd::TimerStart {
                            id: id.trim().to_string(),
                            seconds,
                        });
                    }
                }
            }
            ["area_spawn", id, x, y, hw, hh] => {
                if let (Ok(x), Ok(y), Ok(half_w), Ok(half_h)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    hw.trim().parse::<f32>(),
                    hh.trim().parse::<f32>(),
                ) {
                    if !id.trim().is_empty() && half_w > 0.0 && half_h > 0.0 {
                        cmds.push(HostScriptCmd::AreaSpawn {
                            id: id.trim().to_string(),
                            x,
                            y,
                            half_w,
                            half_h,
                        });
                    }
                }
            }
            ["light_spawn", id, x, y, rad, r, g, b] => {
                if let (Ok(x), Ok(y), Ok(radius), Ok(r), Ok(g), Ok(b)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    rad.trim().parse::<f32>(),
                    r.trim().parse::<f32>(),
                    g.trim().parse::<f32>(),
                    b.trim().parse::<f32>(),
                ) {
                    if !id.trim().is_empty() && radius > 0.0 {
                        cmds.push(HostScriptCmd::LightSpawn {
                            id: id.trim().to_string(),
                            x,
                            y,
                            radius,
                            r,
                            g,
                            b,
                            intensity: 1.0,
                        });
                    }
                }
            }
            ["light_spawn", id, x, y, rad, r, g, b, intensity] => {
                if let (Ok(x), Ok(y), Ok(radius), Ok(r), Ok(g), Ok(b), Ok(intensity)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    rad.trim().parse::<f32>(),
                    r.trim().parse::<f32>(),
                    g.trim().parse::<f32>(),
                    b.trim().parse::<f32>(),
                    intensity.trim().parse::<f32>(),
                ) {
                    if !id.trim().is_empty() && radius > 0.0 && intensity >= 0.0 {
                        cmds.push(HostScriptCmd::LightSpawn {
                            id: id.trim().to_string(),
                            x,
                            y,
                            radius,
                            r,
                            g,
                            b,
                            intensity,
                        });
                    }
                }
            }
            ["light_move", id, x, y] => {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if !id.trim().is_empty() && x.is_finite() && y.is_finite() {
                        cmds.push(HostScriptCmd::LightMove {
                            id: id.trim().to_string(),
                            x,
                            y,
                        });
                    }
                }
            }
            ["light_remove", id] => {
                if !id.trim().is_empty() {
                    cmds.push(HostScriptCmd::LightRemove {
                        id: id.trim().to_string(),
                    });
                }
            }
            ["particles_burst", id, x, y, count] => {
                if let (Ok(x), Ok(y), Ok(count)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    count.trim().parse::<usize>(),
                ) {
                    if !id.trim().is_empty() && count > 0 {
                        cmds.push(HostScriptCmd::ParticlesBurst {
                            id: id.trim().to_string(),
                            x,
                            y,
                            count,
                            preset: "fireflies".to_string(),
                        });
                    }
                }
            }
            ["particles_burst", id, x, y, count, preset] => {
                if let (Ok(x), Ok(y), Ok(count)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    count.trim().parse::<usize>(),
                ) {
                    if !id.trim().is_empty() && count > 0 {
                        cmds.push(HostScriptCmd::ParticlesBurst {
                            id: id.trim().to_string(),
                            x,
                            y,
                            count,
                            preset: preset.trim().to_string(),
                        });
                    }
                }
            }
            ["nav_find_path", sx, sy, gx, gy] => {
                if let (Ok(sx), Ok(sy), Ok(gx), Ok(gy)) = (
                    sx.trim().parse::<f32>(),
                    sy.trim().parse::<f32>(),
                    gx.trim().parse::<f32>(),
                    gy.trim().parse::<f32>(),
                ) {
                    if sx.is_finite() && sy.is_finite() && gx.is_finite() && gy.is_finite() {
                        cmds.push(HostScriptCmd::NavFindPath { sx, sy, gx, gy });
                    }
                }
            }
            ["audio_bus_vol", bus, vol] => {
                if let (Some(bus), Ok(volume)) = (parse_audio_bus(bus), vol.trim().parse::<f64>()) {
                    if volume.is_finite() {
                        cmds.push(HostScriptCmd::AudioBusVol {
                            bus,
                            volume: volume.clamp(0.0, 2.0),
                        });
                    }
                }
            }
            ["play_sfx_at", id, x, y] => {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if !id.trim().is_empty() && x.is_finite() && y.is_finite() {
                        cmds.push(HostScriptCmd::PlaySfxAt {
                            id: id.trim().to_string(),
                            x,
                            y,
                        });
                    }
                }
            }
            ["set_locale", locale] => {
                if !locale.trim().is_empty() {
                    cmds.push(HostScriptCmd::SetLocale {
                        locale: locale.trim().to_string(),
                    });
                }
            }
            ["water_ripple", x, y] => {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if x.is_finite() && y.is_finite() {
                        cmds.push(HostScriptCmd::WaterRipple {
                            x,
                            y,
                            strength: 1.0,
                        });
                    }
                }
            }
            ["water_ripple", x, y, strength] => {
                if let (Ok(x), Ok(y), Ok(s)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    strength.trim().parse::<f32>(),
                ) {
                    if x.is_finite() && y.is_finite() && s.is_finite() {
                        cmds.push(HostScriptCmd::WaterRipple {
                            x,
                            y,
                            strength: s.clamp(0.1, 4.0),
                        });
                    }
                }
            }
            ["foliage_scatter", min_x, min_y, max_x, max_y, count, seed] => {
                if let (Ok(x0), Ok(y0), Ok(x1), Ok(y1), Ok(cnt), Ok(sd)) = (
                    min_x.trim().parse::<f32>(),
                    min_y.trim().parse::<f32>(),
                    max_x.trim().parse::<f32>(),
                    max_y.trim().parse::<f32>(),
                    count.trim().parse::<usize>(),
                    seed.trim().parse::<u64>(),
                ) {
                    if x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite() && cnt > 0 {
                        cmds.push(HostScriptCmd::FoliageScatter {
                            min_x: x0,
                            min_y: y0,
                            max_x: x1,
                            max_y: y1,
                            count: cnt.min(20_000),
                            seed: sd,
                        });
                    }
                }
            }
            ["postfx_grade", lut] => {
                if let Some(preset) = parse_lut_preset(lut.trim()) {
                    cmds.push(HostScriptCmd::PostfxGrade {
                        lut: preset,
                        fog_density: None,
                    });
                }
            }
            ["postfx_grade", lut, fog] => {
                if let (Some(preset), Ok(fd)) = (parse_lut_preset(lut.trim()), fog.trim().parse::<f32>()) {
                    if fd.is_finite() {
                        cmds.push(HostScriptCmd::PostfxGrade {
                            lut: preset,
                            fog_density: Some(fd.clamp(0.0, 1.0)),
                        });
                    }
                }
            }
            ["sfx_rand", pool] => {
                if !pool.trim().is_empty() {
                    cmds.push(HostScriptCmd::SfxRand {
                        pool: pool.trim().to_string(),
                    });
                }
            }
            ["sfx_surface", surface] => {
                if !surface.trim().is_empty() {
                    cmds.push(HostScriptCmd::SfxSurface {
                        surface: surface.trim().to_string(),
                    });
                }
            }
            ["bgm_duck", val] => {
                if let Some(en) = parse_bool_flag(&val.trim().to_ascii_lowercase()) {
                    cmds.push(HostScriptCmd::BgmDuck {
                        factor: if en { 0.35 } else { 1.0 },
                        hold_sec: if en { 1.5 } else { 0.0 },
                    });
                } else if let Ok(f) = val.trim().parse::<f64>() {
                    if f.is_finite() {
                        cmds.push(HostScriptCmd::BgmDuck {
                            factor: f.clamp(0.05, 1.0),
                            hold_sec: 1.5,
                        });
                    }
                }
            }
            ["bgm_duck", factor, hold] => {
                if let (Ok(f), Ok(h)) = (factor.trim().parse::<f64>(), hold.trim().parse::<f32>()) {
                    if f.is_finite() && h.is_finite() {
                        cmds.push(HostScriptCmd::BgmDuck {
                            factor: f.clamp(0.05, 1.0),
                            hold_sec: h.max(0.0),
                        });
                    }
                }
            }
            ["bgm_stinger", clip, hold] => {
                if let Ok(h) = hold.trim().parse::<f32>() {
                    if !clip.trim().is_empty() && h.is_finite() {
                        cmds.push(HostScriptCmd::BgmStinger {
                            clip: clip.trim().to_string(),
                            duck_factor: 0.25,
                            hold_sec: h.max(0.1),
                        });
                    }
                }
            }
            ["bgm_stinger", clip, factor, hold] => {
                if let (Ok(f), Ok(h)) = (factor.trim().parse::<f64>(), hold.trim().parse::<f32>()) {
                    if !clip.trim().is_empty() && f.is_finite() && h.is_finite() {
                        cmds.push(HostScriptCmd::BgmStinger {
                            clip: clip.trim().to_string(),
                            duck_factor: f.clamp(0.05, 1.0),
                            hold_sec: h.max(0.1),
                        });
                    }
                }
            }
            ["combat_action", move_id] => {
                if !move_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::CombatAction {
                        move_id: move_id.trim().to_string(),
                    });
                }
            }
            ["combat_guard", guard_sec] => {
                if let Ok(gs) = guard_sec.trim().parse::<f32>() {
                    if gs.is_finite() {
                        let g = gs.clamp(0.05, 3.0);
                        cmds.push(HostScriptCmd::CombatGuard {
                            guard_sec: g,
                            parry_sec: (g * 0.35).min(0.22),
                        });
                    }
                }
            }
            ["combat_guard", guard_sec, parry_sec] => {
                if let (Ok(gs), Ok(ps)) = (guard_sec.trim().parse::<f32>(), parry_sec.trim().parse::<f32>()) {
                    if gs.is_finite() && ps.is_finite() {
                        cmds.push(HostScriptCmd::CombatGuard {
                            guard_sec: gs.clamp(0.05, 3.0),
                            parry_sec: ps.clamp(0.02, 1.0),
                        });
                    }
                }
            }
            ["combat_dash", dx, dy, iframe_sec] => {
                if let (Ok(dx), Ok(dy), Ok(ifr)) = (
                    dx.trim().parse::<f32>(),
                    dy.trim().parse::<f32>(),
                    iframe_sec.trim().parse::<f32>(),
                ) {
                    if dx.is_finite() && dy.is_finite() && ifr.is_finite() {
                        cmds.push(HostScriptCmd::CombatDash {
                            dx: dx.clamp(-6.0, 6.0),
                            dy: dy.clamp(-6.0, 6.0),
                            iframe_sec: ifr.clamp(0.05, 1.5),
                        });
                    }
                }
            }
            ["combat_hitstop", sec] => {
                if let Ok(s) = sec.trim().parse::<f32>() {
                    if s.is_finite() {
                        cmds.push(HostScriptCmd::CombatHitstop {
                            sec: s.clamp(0.01, 0.5),
                        });
                    }
                }
            }
            ["combat_timescale", scale, dur_sec] => {
                if let (Ok(sc), Ok(d)) = (scale.trim().parse::<f32>(), dur_sec.trim().parse::<f32>()) {
                    if sc.is_finite() && d.is_finite() {
                        cmds.push(HostScriptCmd::CombatTimeScale {
                            scale: sc.clamp(0.08, 1.0),
                            dur_sec: d.clamp(0.05, 4.0),
                        });
                    }
                }
            }
            ["combat_status", target, kind_s, stacks, dur_sec] => {
                if let (Some(kind), Ok(st), Ok(d)) = (
                    StatusEffectKind::from_name(kind_s),
                    stacks.trim().parse::<u32>(),
                    dur_sec.trim().parse::<f32>(),
                ) {
                    if !target.trim().is_empty() && d.is_finite() {
                        cmds.push(HostScriptCmd::CombatStatus {
                            target: target.trim().to_string(),
                            kind,
                            stacks: st.clamp(1, 20),
                            dur_sec: d.clamp(0.1, 30.0),
                        });
                    }
                }
            }
            ["combat_telegraph", id, x, y, radius, dur_sec] => {
                if let (Ok(x), Ok(y), Ok(r), Ok(d)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    radius.trim().parse::<f32>(),
                    dur_sec.trim().parse::<f32>(),
                ) {
                    if !id.trim().is_empty() && x.is_finite() && y.is_finite() && r.is_finite() && d.is_finite() {
                        cmds.push(HostScriptCmd::CombatTelegraph {
                            id: id.trim().to_string(),
                            x,
                            y,
                            radius: r.clamp(0.25, 10.0),
                            dur_sec: d.clamp(0.1, 5.0),
                        });
                    }
                }
            }
            ["combat_slash", x, y, radius, start_deg, end_deg, col_hex] => {
                if let (Ok(x), Ok(y), Ok(r), Ok(sdeg), Ok(edeg)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    radius.trim().parse::<f32>(),
                    start_deg.trim().parse::<f32>(),
                    end_deg.trim().parse::<f32>(),
                ) {
                    if x.is_finite() && y.is_finite() && r.is_finite() && sdeg.is_finite() && edeg.is_finite() {
                        cmds.push(HostScriptCmd::CombatSlash {
                            x,
                            y,
                            radius: r.clamp(0.25, 6.0),
                            start_deg: sdeg,
                            end_deg: edeg,
                            color: parse_hex_color(col_hex),
                        });
                    }
                }
            }
            ["combat_enemy_strike", enemy_id] => {
                if !enemy_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::CombatEnemyStrike {
                        enemy_id: enemy_id.trim().to_string(),
                    });
                }
            }
            ["dlg_graph_start", graph_id] => {
                if !graph_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::DlgGraphStart {
                        graph_id: graph_id.trim().to_string(),
                    });
                }
            }
            ["dlg_graph_choose", idx] => {
                if let Ok(choice_idx) = idx.trim().parse::<usize>() {
                    cmds.push(HostScriptCmd::DlgGraphChoose { choice_idx });
                }
            }
            ["quest_dag_start", quest_id] => {
                if !quest_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::QuestDagStart {
                        quest_id: quest_id.trim().to_string(),
                    });
                }
            }
            ["quest_dag_advance", quest_id, objective_id, delta] => {
                if let Ok(d) = delta.trim().parse::<u32>() {
                    if !quest_id.trim().is_empty() && !objective_id.trim().is_empty() {
                        cmds.push(HostScriptCmd::QuestDagAdvance {
                            quest_id: quest_id.trim().to_string(),
                            objective_id: objective_id.trim().to_string(),
                            delta: d,
                        });
                    }
                }
            }
            ["quest_dag_branch", quest_id, flag_key, flag_val] => {
                if !quest_id.trim().is_empty() && !flag_key.trim().is_empty() {
                    cmds.push(HostScriptCmd::QuestDagBranch {
                        quest_id: quest_id.trim().to_string(),
                        flag_key: flag_key.trim().to_string(),
                        flag_val: flag_val.trim().to_string(),
                    });
                }
            }
            ["quest_dag_claim", quest_id] => {
                if !quest_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::QuestDagClaim {
                        quest_id: quest_id.trim().to_string(),
                    });
                }
            }
            ["skill_cast", skill_id] => {
                if !skill_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::SkillCast {
                        skill_id: skill_id.trim().to_string(),
                    });
                }
            }
            ["equip_item", item_id] => {
                if !item_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::EquipItem {
                        item_id: item_id.trim().to_string(),
                    });
                }
            }
            ["unequip_slot", slot] => {
                if let Some(eq_slot) = EquipSlot::parse_str(slot) {
                    cmds.push(HostScriptCmd::UnequipSlot { slot: eq_slot });
                }
            }
            ["loot_roll", table_id, seed] => {
                if let Ok(s) = seed.trim().parse::<u64>() {
                    if !table_id.trim().is_empty() {
                        cmds.push(HostScriptCmd::LootRoll {
                            table_id: table_id.trim().to_string(),
                            seed: s,
                        });
                    }
                }
            }
            ["curve_eval", curve_id, x, kv_key] => {
                if let Ok(xv) = x.trim().parse::<f32>() {
                    if !curve_id.trim().is_empty() && !kv_key.trim().is_empty() && xv.is_finite() {
                        cmds.push(HostScriptCmd::CurveEval {
                            curve_id: curve_id.trim().to_string(),
                            x: xv,
                            kv_key: kv_key.trim().to_string(),
                        });
                    }
                }
            }
            ["sim_combat", preset_id, trials] => {
                if let Ok(tr) = trials.trim().parse::<u32>() {
                    if !preset_id.trim().is_empty() {
                        cmds.push(HostScriptCmd::SimCombat {
                            preset_id: preset_id.trim().to_string(),
                            trials: tr,
                        });
                    }
                }
            }
            ["sim_economy", preset_id, days] => {
                if let Ok(d) = days.trim().parse::<u32>() {
                    if !preset_id.trim().is_empty() {
                        cmds.push(HostScriptCmd::SimEconomy {
                            preset_id: preset_id.trim().to_string(),
                            days: d,
                        });
                    }
                }
            }
            ["ik_set_target", skel, cid, x, y] => {
                if let (Ok(px), Ok(py)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    if px.is_finite() && py.is_finite() {
                        cmds.push(HostScriptCmd::IkSetTarget {
                            skeleton_id: skel.trim().to_string(),
                            constraint_id: cid.trim().to_string(),
                            x: px,
                            y: py,
                            weight: None,
                        });
                    }
                }
            }
            ["ik_set_target", skel, cid, x, y, w] => {
                if let (Ok(px), Ok(py), Ok(wt)) = (
                    x.trim().parse::<f32>(),
                    y.trim().parse::<f32>(),
                    w.trim().parse::<f32>(),
                ) {
                    if px.is_finite() && py.is_finite() && wt.is_finite() {
                        cmds.push(HostScriptCmd::IkSetTarget {
                            skeleton_id: skel.trim().to_string(),
                            constraint_id: cid.trim().to_string(),
                            x: px,
                            y: py,
                            weight: Some(wt),
                        });
                    }
                }
            }
            ["action_clip_play", clip_id] => {
                if !clip_id.trim().is_empty() {
                    cmds.push(HostScriptCmd::ActionClipPlay {
                        clip_id: clip_id.trim().to_string(),
                        facing_x: 1.0,
                    });
                }
            }
            ["action_clip_play", clip_id, facing_x] => {
                if let Ok(fx) = facing_x.trim().parse::<f32>() {
                    if !clip_id.trim().is_empty() && fx.is_finite() {
                        cmds.push(HostScriptCmd::ActionClipPlay {
                            clip_id: clip_id.trim().to_string(),
                            facing_x: fx,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    cmds
}

fn parse_lut_preset(raw: &str) -> Option<ColorGradePreset> {
    ColorGradePreset::from_name(raw).or_else(|| match raw.to_ascii_lowercase().as_str() {
        "warmgolden" => Some(ColorGradePreset::WarmGolden),
        "mistyjade" => Some(ColorGradePreset::MistyJade),
        "twilightcinema" => Some(ColorGradePreset::TwilightCinema),
        "vintagepixel" => Some(ColorGradePreset::VintagePixel),
        _ => None,
    })
}

fn parse_hex_color(raw: &str) -> [f32; 4] {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            let a = if hex.len() >= 8 {
                u8::from_str_radix(&hex[6..8], 16).unwrap_or(255)
            } else {
                255
            };
            return [
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a as f32 / 255.0,
            ];
        }
    }
    [1.0, 0.88, 0.35, 1.0]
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

fn parse_audio_bus(raw: &str) -> Option<AudioBus> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "master" => Some(AudioBus::Master),
        "music" | "bgm" => Some(AudioBus::Bgm),
        "sfx" => Some(AudioBus::Sfx),
        "ambience" => Some(AudioBus::Ambience),
        "voice" => Some(AudioBus::Voice),
        _ => None,
    }
}

fn parse_particle_preset(raw: &str) -> ParticlePreset {
    match raw.trim().to_ascii_lowercase().as_str() {
        "rain" => ParticlePreset::Rain,
        "snow" => ParticlePreset::Snow,
        "petals" => ParticlePreset::Petals,
        "soil" | "soil_burst" => ParticlePreset::SoilBurst,
        "water" | "water_splash" => ParticlePreset::WaterSplash,
        _ => ParticlePreset::Fireflies,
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
    #[serde(default)]
    trades: trades::Progress,
    zone: String,
    day: u32,
    season: String,
    gold: u64,
    stamina: f32,
    #[serde(default)]
    player_hp: i32,
    is_dusk: bool,
    backpack: Container,
    livestock_collected: usize,
    artisan_collected: usize,
    cooked_dishes_count: usize,
    last_fair_score: u32,
    last_fair_rank: String,
    #[serde(default)]
    script3_state: Option<Script3RuntimeState>,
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
        let [fx, fy] = self.facing_tile();
        let w_str = match self.clock.weather {
            Weather::Sunny => "sunny",
            Weather::Rain => "rain",
            Weather::Breeze => "breeze",
            Weather::Snow => "snow",
        };
        let near_npc = self.nearest_npc_in_zone(3.0).unwrap_or_else(|| "none".into());
        let dlg_open = self.active_dialogue.as_ref().is_some_and(|d| d.active);
        let enemies_alive = self
            .enemies
            .iter()
            .filter(|e| e.alive && e.doc.zone == self.current_map && e.doc.floor == self.mine_floor)
            .count();
        out.push_str(&format!(
            "zone={};season={};day={};stamina={};max_stamina={};hp={};max_hp={};selected_bag={};dusk={};spd={:.2};animals={};animal_ready={};artisan_ready={};cooked={};fair={};fair_rank={};inv_total={};face_tx={};face_ty={};weather={};clock={};hotbar={};ship_val={};nearest_npc={};dialogue_open={};quests_done={};fishing={:?};mine_floor={};enemies_alive={};",
            self.current_map,
            self.season,
            self.day,
            fmt_scalar(self.stamina),
            fmt_scalar(self.max_stamina),
            self.player_hp,
            self.player_max_hp(),
            self.selected_bag_slot,
            u8::from(self.is_dusk),
            self.buff_tracker.speed_multiplier(),
            animals_zone,
            animals_ready,
            artisan_ready,
            self.cooked_dishes_count,
            self.last_fair_score,
            self.last_fair_rank,
            inv_sum,
            fx,
            fy,
            w_str,
            self.clock.formatted_time(),
            self.hotbar_slot,
            self.shipping_bin_value(),
            near_npc,
            u8::from(dlg_open),
            self.quest_log.completed_count(),
            self.fishing.phase,
            self.mine_floor,
            enemies_alive,
        ));
        for (id, qty) in inv_totals {
            out.push_str(&format!("inv_{id}={qty};"));
        }
        for (k, v) in &self.script_kv {
            if self.trades.is_some() && k.starts_with("trade.") {
                continue;
            }
            out.push_str(&format!("kv.{k}={v};"));
        }
        out.push_str(&format!("locale={};", self.i18n.active_locale));
        if let Some(cb) = &self.character_body {
            out.push_str(&format!(
                "on_floor={};vx={};vy={};",
                u8::from(cb.on_floor),
                fmt_scalar(cb.velocity[0]),
                fmt_scalar(cb.velocity[1]),
            ));
        } else if let Some(pb) = &self.platformer_body {
            out.push_str(&format!(
                "on_floor={};vx={};vy={};",
                u8::from(pb.on_floor),
                fmt_scalar(pb.vel[0]),
                fmt_scalar(pb.vel[1]),
            ));
        }
        if !self.last_nav_path_str.is_empty() {
            out.push_str(&format!("nav_path={};", self.last_nav_path_str));
        }
        if let Some(tree) = &self.ui_tree {
            append_ui_widget_ctx(&tree.root, &mut out);
        }
        out
    }

    fn build_script3_shared(
        &mut self,
        self_node: &str,
    ) -> std::rc::Rc<std::cell::RefCell<script3_host::Script3BridgeShared>> {
        use std::cell::RefCell;
        use std::rc::Rc;

        let self_id = self.script3_state.ensure_node_id(self_node);
        let mut nodes: Vec<script3_host::Script3NodeRecord> = Vec::new();
        let mut seen_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

        let scene_ids: Vec<NodeId> = self.scene_tree.iter_preorder();
        for id in scene_ids {
            if let Some(n) = self.scene_tree.get(id) {
                let sid = self.script3_state.ensure_node_id(&n.name);
                let vel = self
                    .node_kinematics
                    .get(&n.name)
                    .map(|k| k.vel)
                    .unwrap_or([0.0, 0.0]);
                seen_names.insert(n.name.clone());
                nodes.push(script3_host::Script3NodeRecord {
                    id: sid,
                    name: n.name.clone(),
                    tag: "scene_node".into(),
                    x: n.local.position[0],
                    y: n.local.position[1],
                    vx: vel[0],
                    vy: vel[1],
                    rot: n.local.rotation,
                    hp: 100,
                    anim: String::new(),
                    visible: n.visible,
                    dirty_pos: false,
                    dirty_vel: false,
                    dirty_rot: false,
                    dirty_hp: false,
                    dirty_anim: false,
                    dirty_visible: false,
                });
            }
        }

        if let Some(ppos) = self.active_player_pos() {
            if !seen_names.contains("Player") {
                let pid = self.script3_state.ensure_node_id("Player");
                seen_names.insert("Player".into());
                nodes.push(script3_host::Script3NodeRecord {
                    id: pid,
                    name: "Player".into(),
                    tag: "player".into(),
                    x: ppos[0],
                    y: ppos[1],
                    vx: 0.0,
                    vy: 0.0,
                    rot: 0.0,
                    hp: self.player_stats.max_hp,
                    anim: self
                        .anim_graph
                        .as_ref()
                        .map(|g| g.state.clone())
                        .unwrap_or_default(),
                    visible: true,
                    dirty_pos: false,
                    dirty_vel: false,
                    dirty_rot: false,
                    dirty_hp: false,
                    dirty_anim: false,
                    dirty_visible: false,
                });
            }
        }

        for e in &self.enemies {
            if !seen_names.contains(&e.doc.id) {
                let eid = self.script3_state.ensure_node_id(&e.doc.id);
                seen_names.insert(e.doc.id.clone());
                nodes.push(script3_host::Script3NodeRecord {
                    id: eid,
                    name: e.doc.id.clone(),
                    tag: "enemy".into(),
                    x: e.pos[0],
                    y: e.pos[1],
                    vx: 0.0,
                    vy: 0.0,
                    rot: 0.0,
                    hp: e.hp,
                    anim: String::new(),
                    visible: e.alive,
                    dirty_pos: false,
                    dirty_vel: false,
                    dirty_rot: false,
                    dirty_hp: false,
                    dirty_anim: false,
                    dirty_visible: false,
                });
            }
        }

        for npc in &self.npcs {
            if !seen_names.contains(&npc.id) {
                let nid = self.script3_state.ensure_node_id(&npc.id);
                seen_names.insert(npc.id.clone());
                nodes.push(script3_host::Script3NodeRecord {
                    id: nid,
                    name: npc.id.clone(),
                    tag: "npc".into(),
                    x: npc.pos[0],
                    y: npc.pos[1],
                    vx: 0.0,
                    vy: 0.0,
                    rot: 0.0,
                    hp: 100,
                    anim: String::new(),
                    visible: true,
                    dirty_pos: false,
                    dirty_vel: false,
                    dirty_rot: false,
                    dirty_hp: false,
                    dirty_anim: false,
                    dirty_visible: false,
                });
            }
        }

        if !seen_names.contains(self_node) {
            nodes.push(script3_host::Script3NodeRecord {
                id: self_id,
                name: self_node.to_string(),
                tag: "script_node".into(),
                x: 0.0,
                y: 0.0,
                vx: 0.0,
                vy: 0.0,
                rot: 0.0,
                hp: 100,
                anim: String::new(),
                visible: true,
                dirty_pos: false,
                dirty_vel: false,
                dirty_rot: false,
                dirty_hp: false,
                dirty_anim: false,
                dirty_visible: false,
            });
        }

        let mut colliders = Vec::new();
        for p in &self.props {
            if p.autobump.is_some() || p.collider_height.unwrap_or(0.0) > 0.0 {
                let hx = p.size[0].max(0.5) * 0.5;
                let hy = p.size[1].max(0.5) * 0.5;
                colliders.push(script3_host::Script3ColliderAabb {
                    tag: p.id.clone(),
                    min_x: p.world_pos[0] - hx,
                    min_y: p.world_pos[1] - hy,
                    max_x: p.world_pos[0] + hx,
                    max_y: p.world_pos[1] + hy,
                });
            }
        }
        let ([min_cx, min_cy], [max_cx, max_cy]) = find_occupied_bounds(&self.map);
        for (layer_idx, _) in self.map.layers().iter().enumerate() {
            for ty in min_cy..=max_cy {
                for tx in min_cx..=max_cx {
                    if let Some(cell) = self.map.get_tile(layer_idx, tx, ty) {
                        if let Some(def) = self.map.tileset().tile(cell.tile_id) {
                            if def.solid {
                                colliders.push(script3_host::Script3ColliderAabb {
                                    tag: format!("tile_{tx}_{ty}"),
                                    min_x: tx as f32,
                                    min_y: ty as f32,
                                    max_x: tx as f32 + 1.0,
                                    max_y: ty as f32 + 1.0,
                                });
                            }
                        }
                    }
                }
            }
        }

        Rc::new(RefCell::new(script3_host::Script3BridgeShared {
            self_id,
            nodes,
            colliders,
            state: self.script3_state.clone(),
            emitted_signals: Vec::new(),
            fx_events: Vec::new(),
            calls_executed: 0,
        }))
    }

    fn apply_script3_shared(
        &mut self,
        shared: std::rc::Rc<std::cell::RefCell<script3_host::Script3BridgeShared>>,
        depth: u8,
    ) -> Result<(), String> {
        let data = shared.borrow().clone();
        self.script3_state = data.state;
        self.script3_calls_executed += data.calls_executed;

        let mut any_tree_dirty = false;
        let id_to_name: BTreeMap<i32, String> = data
            .nodes
            .iter()
            .map(|n| (n.id, n.name.clone()))
            .collect();

        for n in &data.nodes {
            if n.dirty_pos || n.dirty_rot || n.dirty_visible {
                if let Some(sid) = find_scene_node_id(&self.scene_tree, &n.name) {
                    if let Some(sc) = self.scene_tree.get_mut(sid) {
                        if n.dirty_pos {
                            sc.local.position = [n.x, n.y];
                        }
                        if n.dirty_rot {
                            sc.local.rotation = n.rot;
                        }
                        if n.dirty_visible {
                            sc.visible = n.visible;
                        }
                        self.scene_tree.mark_dirty_recursive(sid);
                        any_tree_dirty = true;
                    }
                } else if n.name == "Player" && n.dirty_pos {
                    let _ = self.physics.set_body_pos(self.player_body, [n.x, n.y]);
                } else if let Some(e) = self.enemies.iter_mut().find(|e| e.doc.id == n.name) {
                    if n.dirty_pos {
                        e.pos = [n.x, n.y];
                    }
                } else if let Some(npc) = self.npcs.iter_mut().find(|np| np.id == n.name) {
                    if n.dirty_pos {
                        npc.pos = [n.x, n.y];
                    }
                }
            }
            if n.dirty_vel {
                let entry = self
                    .node_kinematics
                    .entry(n.name.clone())
                    .or_insert(NodeKinematics2d {
                        vel: [0.0, 0.0],
                        ttl: None,
                        hit_count: 0,
                    });
                entry.vel = [n.vx, n.vy];
            }
            if n.dirty_hp {
                if n.name == "Player" {
                    self.player_stats.max_hp = n.hp.max(1);
                } else if let Some(e) = self.enemies.iter_mut().find(|e| e.doc.id == n.name) {
                    e.hp = n.hp.max(0);
                    if e.hp == 0 {
                        e.alive = false;
                    }
                }
            }
            if n.dirty_anim && !n.anim.is_empty() {
                if let Some(g) = &mut self.anim_graph {
                    g.set_state(&n.anim, None);
                }
            }
        }
        if any_tree_dirty {
            self.scene_tree.propagate_transforms();
        }

        for fx in data.fx_events {
            match fx {
                script3_host::Script3FxEvent::SpawnBurst { x, y, preset, count } => {
                    let target_em = if self.emitters.contains_key(&preset) {
                        self.emitters.get_mut(&preset)
                    } else {
                        self.emitters.values_mut().next()
                    };
                    if let Some(em) = target_em {
                        em.config.origin = [x, y];
                        em.burst(count.max(1) as usize);
                    } else if let Some((atlas_name, dims)) = self
                        .atlas_images
                        .get(&self.player_doc.atlas)
                        .map(|img| (self.player_doc.atlas.clone(), [img.width, img.height]))
                        .or_else(|| {
                            self.atlas_images
                                .iter()
                                .next()
                                .map(|(k, img)| (k.clone(), [img.width, img.height]))
                        })
                    {
                        let rw = dims[0].min(16).max(1);
                        let rh = dims[1].min(16).max(1);
                        let p = parse_particle_preset(&preset);
                        let mut cfg = ParticleEmitterConfig::preset(p, atlas_name, [0, 0, rw, rh], [x, y]);
                        cfg.rate = 0.0;
                        let mut em = ParticleEmitter2d::new(cfg);
                        em.burst(count.max(1) as usize);
                        let key = if preset.is_empty() {
                            "script3_fx".to_string()
                        } else {
                            preset
                        };
                        self.emitters.insert(key, em);
                    }
                }
                script3_host::Script3FxEvent::CameraShake { amp, .. } => {
                    self.camera_fx_enabled = true;
                    self.camera2d.add_trauma(amp.max(0.0));
                }
                script3_host::Script3FxEvent::PlaySfx { cue, .. } => {
                    if !cue.is_empty() {
                        self.node_script_sfx_played.push(cue);
                    }
                }
                script3_host::Script3FxEvent::FlashTint { id, hex_rgb, sec } => {
                    let rgba = script3_host::parse_hex_rgba(&hex_rgb);
                    if let Some(name) = id_to_name.get(&id) {
                        if let Some(sid) = find_scene_node_id(&self.scene_tree, name) {
                            if let Some(sc) = self.scene_tree.get_mut(sid) {
                                sc.modulate = rgba;
                            }
                        } else if name == "Player" {
                            self.player_hit_flash = Some((sec.max(0.05), [rgba[0], rgba[1], rgba[2]]));
                        } else if let Some(e) = self.enemies.iter_mut().find(|e| e.doc.id == *name) {
                            e.hit_flash = sec.max(0.05);
                        }
                    }
                }
            }
        }

        for (id, sig) in data.emitted_signals {
            self.signals_bridged_to_scripts += 1;
            let src_id = id_to_name
                .get(&id)
                .and_then(|nm| find_scene_node_id(&self.scene_tree, nm))
                .or_else(|| self.scene_tree.roots().first().copied())
                .unwrap_or(NodeId::INVALID);
            self.signal_bus
                .emit(src_id, sig.clone(), SignalPayload::Int(id as i64));
            if depth + 1 < 4 {
                self.dispatch_node_scripts("signal", &sig, depth + 1)?;
            }
        }
        Ok(())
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
        let mut pending: Vec<(String, String, String, bool)> = Vec::new();
        for binding in &cfg.node_scripts {
            let hook_opt = match event {
                "ready" => binding.on_ready.as_ref(),
                "update" => binding.on_update.as_ref(),
                "signal" => binding.on_signal.as_ref(),
                "ui_action" => binding.on_ui_action.as_ref(),
                "tile_click" => binding.on_tile_click.as_ref(),
                "interact" => binding.on_interact.as_ref(),
                "timer" => binding.on_timer.as_ref(),
                "area_enter" => binding.on_area_enter.as_ref(),
                "area_exit" => binding.on_area_exit.as_ref(),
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
                pending.push((binding.node_name.clone(), key, arg.to_string(), binding.typed_ffi));
            }
        }

        if pending.is_empty() {
            return Ok(());
        }

        for (node_name, key, hook_arg, typed_ffi) in pending {
            let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
            let ctx = {
                let exports = self
                    .node_script_exports
                    .get(&node_name)
                    .cloned()
                    .unwrap_or_default();
                self.format_full_node_ctx(&node_name, event, &hook_arg, ppos[0], ppos[1], &exports)
            };
            if typed_ffi {
                let shared = self.build_script3_shared(&node_name);
                let guard = script3_host::Script3HostGuard::install(shared.clone());
                let raw_res = {
                    let Some(host) = &self.auto_script else {
                        drop(guard);
                        break;
                    };
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        host.call_typed_ffi(&key, &ctx)
                    })) {
                        Ok(r) => r,
                        Err(_) => Err(format!("AutoVM panic in {key}")),
                    }
                };
                drop(guard);
                let Some(raw_out) = self.trap_script_result(raw_res)? else {
                    continue;
                };
                self.apply_script3_shared(shared, depth)?;
                if !raw_out.trim().is_empty() {
                    let cmds = parse_host_commands(&raw_out);
                    self.apply_host_script_commands(&node_name, &cmds, depth)?;
                }
            } else {
                let raw_res = {
                    let Some(host) = &self.auto_script else {
                        break;
                    };
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        host.call_text(&key, &ctx)
                    })) {
                        Ok(r) => r,
                        Err(_) => Err(format!("AutoVM panic in {key}")),
                    }
                };
                let Some(raw_out) = self.trap_script_result(raw_res)? else {
                    continue;
                };
                let cmds = parse_host_commands(&raw_out);
                self.apply_host_script_commands(&node_name, &cmds, depth)?;
            }
        }
        Ok(())
    }

    fn emit_node_signal(&mut self, owner: &str, emitter: &str, name: &str) {
        let src = self.scene_tree.find_by_path(emitter)
            .or_else(|| self.scene_tree.roots().first().copied())
            .unwrap_or(NodeId::INVALID);
        self.signal_bus.emit(src, name.to_owned(), SignalPayload::Str(owner.to_owned()));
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
                        occlusion_fade: false,
                        cast_sun_shadow: false,
                        shadow: None,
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
                    self.emit_node_signal(owner_node, emitter, signal);
                    emitted_signals.push(signal.clone());
                }
                HostScriptCmd::PlaySfx { id } => {
                    self.node_script_sfx_played.push(id.clone());
                    let _ = self.audio_engine.play_sfx(id, 0.85, 1.0);
                }
                HostScriptCmd::UiSetText { id, text } => {
                    let expanded = if display_strings::compact(&self.i18n) {
                        text.clone()
                    } else {
                        self.expand_ui_template(text)
                    };
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_text(id, expanded);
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
                    self.node_script_banner = self.expand_ui_template(text);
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
                HostScriptCmd::TryWarpZone { zone } => {
                    // Deliver the result through the existing bounded signal
                    // queue, after the requesting callback has finished.
                    let name = if self.switch_zone(zone, None).is_ok() {
                        "zone_entered"
                    } else {
                        "zone_failed"
                    };
                    self.emit_node_signal(owner_node, owner_node, name);
                    emitted_signals.push(name.to_owned());
                }
                HostScriptCmd::InvAdd { item, count, quality } => {
                    let _ = self
                        .backpack
                        .add_item(item, *count, *quality, &self.item_registry);
                    self.sync_inventory_slots();
                }
                HostScriptCmd::InvRemove { item, count } => {
                    let _ = self.backpack.remove_item(item, *count);
                    self.sync_inventory_slots();
                }
                HostScriptCmd::InvCraft { recipe } => {
                    let _ = self
                        .crafting_book
                        .craft(recipe, &mut self.backpack, &self.item_registry);
                    self.sync_inventory_slots();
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
                        self.modify_stamina(outcome.stamina_restore as f32);
                        self.modify_player_hp(outcome.hp_restore);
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
                    let _ = self.advance_overnight_world();
                    self.sync_inventory_slots();
                }
                HostScriptCmd::SetBgm { layer, fade_sec } => {
                    self.set_bgm_primary(layer, *fade_sec);
                }
                HostScriptCmd::SetDusk { enabled } => {
                    self.set_dusk(*enabled);
                }
                HostScriptCmd::SetSeason { season } => {
                    if let Some(value) = world_art::parse_season(season) {
                        self.set_season(value);
                    }
                }
                HostScriptCmd::AddStamina { delta } => {
                    self.modify_stamina(*delta);
                }
                HostScriptCmd::AddHp { delta } => {
                    self.modify_player_hp(*delta);
                }
                HostScriptCmd::SyncVitalsUi => {
                    self.sync_vitals_ui();
                }
                HostScriptCmd::SelectBagSlot { slot } => {
                    self.selected_bag_slot = (*slot).min(self.backpack.slots.len().saturating_sub(1));
                    self.sync_inventory_slots();
                }
                HostScriptCmd::EatItem { target } => {
                    let res = match target.as_str() {
                        "selected" | "" => self.consume_item_at_slot(self.selected_bag_slot),
                        "hotbar" => self.consume_item_at_slot(self.hotbar_slot),
                        s if s.starts_with("slot:") => s[5..]
                            .parse::<usize>()
                            .map_err(|_| format!("invalid slot {s}"))
                            .and_then(|idx| self.consume_item_at_slot(idx)),
                        item_id => self.consume_item_by_id(item_id),
                    };
                    if let Err(err) = res {
                        self.spawn_floating_text(err, [0.95, 0.72, 0.32, 1.0]);
                    }
                }
                HostScriptCmd::BagToHotbar => {
                    let src = self.selected_bag_slot;
                    let dst = self.hotbar_slot.min(8);
                    if src != dst && self.backpack.slots.len() > src && self.backpack.slots.len() > dst {
                        self.backpack.swap_slots(src, dst);
                        self.selected_bag_slot = dst;
                        self.sync_inventory_slots();
                        self.spawn_floating_text("已放入快捷栏", [0.98, 0.85, 0.36, 1.0]);
                    }
                }
                HostScriptCmd::ShipSelected => {
                    let idx = self.selected_bag_slot;
                    if let Some(Some(st)) = self.backpack.slots.get(idx).cloned() {
                        if self.shipping_bin.add_item(&st.item_id, 1, st.quality, &self.item_registry) == 0 {
                            if let Some(Some(cur)) = self.backpack.slots.get_mut(idx) {
                                if cur.count <= 1 {
                                    self.backpack.slots[idx] = None;
                                } else {
                                    cur.count -= 1;
                                }
                            }
                            self.sync_inventory_slots();
                            let label = display_strings::value(&self.i18n, "notice.shipped", "已出货");
                            let name = self.display_item_name(&st.item_id);
                            self.spawn_floating_text(format!("{label} 1× {name}"), [1.0, 0.85, 0.35, 1.0]);
                        }
                    }
                }
                HostScriptCmd::SaveSlot { slot } => {
                    let snap = QuickSaveSnapshot {
                        trades: self.trade_state.clone(),
                        zone: self.current_map.clone(),
                        day: self.day,
                        season: self.season.clone(),
                        gold: self.gold,
                        stamina: self.stamina,
                        player_hp: self.player_hp,
                        is_dusk: self.is_dusk,
                        backpack: self.backpack.clone(),
                        livestock_collected: self.livestock_collected,
                        artisan_collected: self.artisan_collected,
                        cooked_dishes_count: self.cooked_dishes_count,
                        last_fair_score: self.last_fair_score,
                        last_fair_rank: self.last_fair_rank.clone(),
                        script3_state: Some(self.script3_state.clone()),
                    };
                    if let Ok(json) = serde_json::to_string(&snap) {
                        self.save_slots_mem.insert(slot.clone(), json);
                    }
                    if let Some(dir) = &self.save_dir {
                        let safe_name: String = slot
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                            .collect();
                        let fname = if safe_name.is_empty() {
                            "slot_1.save.json".to_string()
                        } else {
                            format!("{safe_name}.save.json")
                        };
                        let p = dir.join(fname);
                        let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
                        let payload = SaveV2Payload {
                            clock: self.clock.clone(),
                            gold: self.gold,
                            current_map: self.current_map.clone(),
                            player_pos: ppos,
                            backpack: self.backpack.clone(),
                            shipping_bin: self.shipping_bin.clone(),
                            machines: self.machines.clone(),
                            dialogue_flags: self.dialogue_flags.clone(),
                            npc_friendship: self.friendship_book.points_map(),
                            npc_positions: self.npcs.iter().map(|n| (n.id.clone(), n.pos)).collect(),
                        };
                        if agp::gameplay2d::world_sim::save_atomic_extended(&p, &payload, self.trade_save_data()?).is_ok() {
                            self.disk_save_path = Some(p.to_string_lossy().into_owned());
                        }
                        let s3_name = if safe_name.is_empty() {
                            "slot_1.script3.json".to_string()
                        } else {
                            format!("{safe_name}.script3.json")
                        };
                        if let Ok(s3_json) = serde_json::to_string_pretty(&self.script3_state) {
                            let _ = std::fs::write(dir.join(s3_name), s3_json);
                        }
                    }
                }
                HostScriptCmd::LoadSlot { slot } => {
                    let mut loaded_from_disk = false;
                    let save_dir_opt = self.save_dir.clone();
                    if let Some(dir) = &save_dir_opt {
                        let safe_name: String = slot
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                            .collect();
                        let fname = if safe_name.is_empty() {
                            "slot_1.save.json".to_string()
                        } else {
                            format!("{safe_name}.save.json")
                        };
                        let p = dir.join(fname);
                        if let Ok(saved) = agp::gameplay2d::world_sim::load_verified_extended(&p) {
                            self.load_trade_data(&saved.extensions)?;
                            let payload = saved.payload;
                            let _ = self.switch_zone(&payload.current_map, Some(payload.player_pos));
                            self.clock = payload.clock;
                            self.day = self.clock.day;
                            self.season = self.clock.season.label().to_string();
                            self.gold = payload.gold;
                            self.backpack = payload.backpack;
                            self.shipping_bin = payload.shipping_bin;
                            self.machines = payload.machines;
                            self.dialogue_flags = payload.dialogue_flags;
                            self.friendship_book.apply_points_map(&payload.npc_friendship);
                            self.disk_save_path = Some(p.to_string_lossy().into_owned());
                            self.save_verified = true;
                            loaded_from_disk = true;
                        }
                        let s3_name = if safe_name.is_empty() {
                            "slot_1.script3.json".to_string()
                        } else {
                            format!("{safe_name}.script3.json")
                        };
                        if let Ok(s3_raw) = std::fs::read_to_string(dir.join(s3_name)) {
                            if let Ok(s3_state) = serde_json::from_str::<Script3RuntimeState>(&s3_raw) {
                                self.script3_state = s3_state;
                            }
                        }
                    }
                    if let Some(raw) = self.save_slots_mem.get(slot).cloned() {
                        if let Ok(snap) = serde_json::from_str::<QuickSaveSnapshot>(&raw) {
                            if !loaded_from_disk {
                                let _ = self.switch_zone(&snap.zone, None);
                                self.day = snap.day;
                                self.clock.day = snap.day;
                                if let Some(season) = world_art::parse_season(&snap.season) {
                                    self.set_season(season);
                                }
                                self.gold = snap.gold;
                                self.backpack = snap.backpack;
                                self.trade_state = snap.trades;
                                self.save_verified = true;
                                if let Some(s3) = snap.script3_state {
                                    self.script3_state = s3;
                                }
                            }
                            self.stamina = snap.stamina;
                            if snap.player_hp > 0 {
                                self.player_hp = snap.player_hp.min(self.player_max_hp());
                            }
                            self.sync_vitals_ui();
                            self.set_dusk(snap.is_dusk);
                            self.livestock_collected = snap.livestock_collected;
                            self.artisan_collected = snap.artisan_collected;
                            self.cooked_dishes_count = snap.cooked_dishes_count;
                            self.last_fair_score = snap.last_fair_score;
                            self.last_fair_rank = snap.last_fair_rank;
                        }
                    }
                    self.sync_vitals_ui();
                    self.sync_inventory_slots();
                }
                HostScriptCmd::FarmInteract => {
                    let [fx, fy] = self.facing_tile();
                    let outcome = self.farm_interact_at(fx, fy);
                    if let Some(clip) = self.world_art.interactions.get(outcome) {
                        if let Some(graph) = &mut self.anim_graph {
                            graph.set_state(clip, Some("idle".into()));
                        }
                    }
                    self.sync_vitals_ui();
                    self.sync_inventory_slots();
                }
                HostScriptCmd::FarmHoe => {
                    let [fx, fy] = self.facing_tile();
                    if self.farm_hoe_at(fx, fy) {
                        self.spawn_floating_text("已开垦土地", [0.88, 0.72, 0.45, 1.0]);
                    } else {
                        self.spawn_floating_text("此处不可开垦", [0.92, 0.56, 0.48, 1.0]);
                    }
                }
                HostScriptCmd::FarmPlant { crop_id } => {
                    let [fx, fy] = self.facing_tile();
                    if self.farm_plant_at(fx, fy, crop_id) {
                        let label = display_strings::value(&self.i18n, "notice.planted", "Planted");
                        let name = self.crop_defs.get(crop_id)
                            .map(|crop| self.display_item_name(&crop.harvest_item))
                            .unwrap_or(crop_id.as_str());
                        self.spawn_floating_text(format!("{label} {name}"), [0.58, 0.92, 0.56, 1.0]);
                    }
                }
                HostScriptCmd::FarmWater => {
                    let [fx, fy] = self.facing_tile();
                    if self.farm_water_at(fx, fy) {
                        self.spawn_floating_text("已浇水", [0.45, 0.85, 1.0, 1.0]);
                    } else {
                        self.spawn_floating_text("需先开垦土地", [0.92, 0.68, 0.36, 1.0]);
                    }
                }
                HostScriptCmd::FarmHarvest => {
                    let [fx, fy] = self.facing_tile();
                    let _ = self.farm_harvest_near(fx, fy);
                }
                HostScriptCmd::ShipItem { item, count } => {
                    let have = self.backpack.count_of(item).min(*count);
                    if have > 0 && self.backpack.remove_item(item, have) > 0 {
                        let _ = self.shipping_bin.add_item(
                            item,
                            have,
                            ItemQuality::Gold,
                            &self.item_registry,
                        );
                        self.sync_inventory_slots();
                        let label = display_strings::value(&self.i18n, "notice.shipped", "Shipped");
                        let name = self.display_item_name(item);
                        self.spawn_floating_text(format!("{label} {have}× {name}"), [1.0, 0.85, 0.35, 1.0]);
                    }
                }
                HostScriptCmd::SelectHotbar { slot } => {
                    self.select_hotbar(*slot);
                }
                HostScriptCmd::SyncInventoryUi => {
                    self.sync_inventory_slots();
                }
                HostScriptCmd::UiSetTexture { id, atlas, rect } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_texture(id, atlas.clone(), *rect);
                    }
                }
                HostScriptCmd::SpawnFloatText { text, color } => {
                    let expanded = self.expand_ui_template(text);
                    self.spawn_floating_text(expanded, *color);
                }
                HostScriptCmd::PlayActionAnim { clip, dur } => {
                    let _ = dur;
                    if clip == "action_attack" && self.trade_clip("combat").is_some() {
                        self.play_trade("combat", self.facing_dir);
                    } else if let Some(g) = &mut self.anim_graph {
                        g.set_state(clip, Some("idle".into()));
                    }
                }
                HostScriptCmd::SetWeather { weather } => {
                    self.set_weather(*weather);
                }
                HostScriptCmd::FadeWarp { zone, x, y } => {
                    let sp = x.zip(*y).map(|(px, py)| [px, py]);
                    self.trigger_fade_warp(zone, sp);
                }
                HostScriptCmd::NpcTalk { npc_id } => {
                    if let Some(tree) = self.dialogues.get(npc_id).cloned() {
                        self.active_dialogue = Some(DialogueSession::start(npc_id.clone(), tree));
                        self.dialogue_lines_shown += 1;
                        self.sync_dialogue_ui();
                        let _ = self.audio_engine.play_sfx("sfx_talk_open", 0.8, 1.0);
                    }
                }
                HostScriptCmd::DialogueChoose { choice_idx } => {
                    let mut effects = Vec::new();
                    let mut npc_id_opt = None;
                    if let Some(ds) = self.active_dialogue.as_mut() {
                        npc_id_opt = Some(ds.npc_id.clone());
                        if let Ok(effs) = ds.choose(*choice_idx, &mut self.dialogue_flags) {
                            effects = effs;
                        }
                        if ds.active {
                            self.dialogue_lines_shown += 1;
                        }
                    }
                    for eff in effects {
                        match eff {
                            DialogueEffect::SetFlag { flag } => {
                                self.dialogue_flags.insert(flag);
                            }
                            DialogueEffect::FriendshipDelta { delta } => {
                                if let Some(nid) = &npc_id_opt {
                                    if let Some(rel) = self.friendship_book.npcs.get_mut(nid) {
                                        rel.points = (rel.points + delta).clamp(0, 1000);
                                    }
                                }
                            }
                            DialogueEffect::GiveItem { item_id, count } => {
                                let _ = self.backpack.add_item(
                                    &item_id,
                                    count,
                                    ItemQuality::Normal,
                                    &self.item_registry,
                                );
                                self.sync_inventory_slots();
                            }
                        }
                    }
                    self.sync_dialogue_ui();
                }
                HostScriptCmd::NpcGift { npc_id, item_id } => {
                    if self.backpack.count_of(item_id) > 0 && self.backpack.remove_item(item_id, 1) > 0 {
                        self.sync_inventory_slots();
                    }
                    if let Ok(res) = self.friendship_book.give_gift(npc_id, item_id) {
                        let name = self.friendship_book.npcs.get(npc_id)
                            .map(|npc| npc.display_name.as_str())
                            .unwrap_or(npc_id.as_str());
                        let name = display_strings::source(&self.i18n, name);
                        let hearts = display_strings::value(&self.i18n, "notice.hearts", "Hearts");
                        self.spawn_floating_text(
                            format!("{name} {:+}  ·  {hearts} {}", res.delta_points, res.hearts),
                            [1.0, 0.56, 0.72, 1.0],
                        );
                        let _ = self.audio_engine.play_sfx("sfx_gift", 0.9, 1.0);
                    }
                }
                HostScriptCmd::ShopBuy { item_id, count } => {
                    if let Some(entry) = self.shop_catalog.get(item_id).cloned() {
                        let cost = entry.buy_price.saturating_mul(*count as u64);
                        if self.gold >= cost {
                            self.gold -= cost;
                            let _ = self.backpack.add_item(
                                item_id,
                                *count,
                                ItemQuality::Normal,
                                &self.item_registry,
                            );
                            self.shop_transactions += 1;
                            self.sync_inventory_slots();
                            self.spawn_floating_text(
                                format!("-{cost}g  +{count} {}", self.display_item_name(item_id)),
                                [1.0, 0.85, 0.35, 1.0],
                            );
                        }
                    }
                }
                HostScriptCmd::ShopSell { item_id, count } => {
                    let have = self.backpack.count_of(item_id).min(*count);
                    if have > 0 && self.backpack.remove_item(item_id, have) > 0 {
                        let unit = self
                            .shop_catalog
                            .get(item_id)
                            .map(|s| s.sell_price)
                            .filter(|&p| p > 0)
                            .unwrap_or_else(|| {
                                self.item_registry
                                    .get(item_id)
                                    .map(|d| d.sell_price as u64)
                                    .unwrap_or(25)
                            });
                        let gain = unit.saturating_mul(have as u64);
                        self.gold = self.gold.saturating_add(gain);
                        self.shop_transactions += 1;
                        self.sync_inventory_slots();
                        self.spawn_floating_text(
                            format!("+{gain}g  -{have} {}", self.display_item_name(item_id)),
                            [0.45, 0.96, 0.56, 1.0],
                        );
                    }
                }
                HostScriptCmd::QuestAdvance { quest_id, delta } => {
                    let _ = self.quest_log.advance(quest_id, *delta);
                }
                HostScriptCmd::QuestClaim { quest_id } => {
                    if let Some(reward) = self.quest_log.claim(quest_id) {
                        self.gold = self.gold.saturating_add(reward);
                        self.quests_claimed += 1;
                        self.spawn_floating_text(
                            format!("Quest +{reward}g!"),
                            [1.0, 0.88, 0.32, 1.0],
                        );
                        let _ = self.audio_engine.play_sfx("sfx_gift", 0.9, 1.0);
                    }
                }
                HostScriptCmd::FishCast { fish_id } => {
                    let ppos = self.active_player_pos().unwrap_or([0.0, 0.0]);
                    let bob = [ppos[0], ppos[1] + 1.4];
                    self.fishing.cast(bob, self.day as u64 * 13 + 7, fish_id.clone());
                    if self.trade_clip("fishing").is_some() {
                        self.fishing.bar_height = [0.28, 0.40, 0.48, 0.56][self.trade_tier("fishing")];
                    }
                    let _ = self.audio_engine.play_sfx("sfx_fish_cast", 0.85, 1.0);
                }
                HostScriptCmd::FishReel { hold } => {
                    self.fishing_hold_reel = *hold;
                    if self.fishing.phase == FishingPhase::BiteAlert && *hold {
                        let _ = self.fishing.hook_bite();
                    }
                }
                HostScriptCmd::FishCancel => {
                    self.fishing.cancel();
                    self.fishing_hold_reel = false;
                }
                HostScriptCmd::MeleeSwing { damage, range } => {
                    let _ = self.melee_swing(*damage, *range);
                }
                HostScriptCmd::MineDescend => {
                    self.mine_descend();
                }
                HostScriptCmd::KvSet { key, value } => {
                    self.script_kv.insert(key.clone(), value.clone());
                }
                HostScriptCmd::KvAdd { key, delta } => {
                    let cur = self
                        .script_kv
                        .get(key)
                        .and_then(|s| s.parse::<f64>().ok())
                        .unwrap_or(0.0);
                    let next = cur + *delta;
                    let fmt = if (next - next.round()).abs() < 1e-4 {
                        format!("{}", next.round() as i64)
                    } else {
                        format!("{next:.2}")
                    };
                    self.script_kv.insert(key.clone(), fmt);
                }
                HostScriptCmd::KvSave { slot } => {
                    #[derive(serde::Serialize)]
                    struct KvSavePayload<'a> {
                        gold: u64,
                        kv: &'a BTreeMap<String, String>,
                        script3_state: &'a Script3RuntimeState,
                    }
                    if let Ok(json) = serde_json::to_string_pretty(&KvSavePayload {
                        gold: self.gold,
                        kv: &self.script_kv,
                        script3_state: &self.script3_state,
                    }) {
                        let slot_key = format!("kv_{slot}");
                        self.save_slots_mem.insert(slot_key.clone(), json.clone());
                        if let Some(dir) = &self.save_dir {
                            let _ = std::fs::create_dir_all(dir);
                            let tmp = dir.join(format!("{slot_key}.json.tmp"));
                            let dst = dir.join(format!("{slot_key}.json"));
                            if std::fs::write(&tmp, &json).is_ok()
                                && std::fs::rename(&tmp, &dst).is_ok()
                            {
                                self.disk_save_path = Some(dst.display().to_string());
                            }
                        }
                        self.save_verified = true;
                    }
                }
                HostScriptCmd::KvLoad { slot } => {
                    #[derive(serde::Deserialize)]
                    struct KvLoadPayload {
                        #[serde(default)]
                        gold: Option<u64>,
                        #[serde(default)]
                        kv: BTreeMap<String, String>,
                        #[serde(default)]
                        script3_state: Option<Script3RuntimeState>,
                    }
                    let slot_key = format!("kv_{slot}");
                    let json_opt = self.save_slots_mem.get(&slot_key).cloned().or_else(|| {
                        self.save_dir
                            .as_ref()
                            .and_then(|d| std::fs::read_to_string(d.join(format!("{slot_key}.json"))).ok())
                    });
                    if let Some(json) = json_opt {
                        if let Ok(loaded) = serde_json::from_str::<KvLoadPayload>(&json) {
                            self.script_kv = loaded.kv;
                            if let Some(g) = loaded.gold {
                                self.gold = g;
                            }
                            if let Some(s3) = loaded.script3_state {
                                self.script3_state = s3;
                            }
                            self.save_verified = true;
                        }
                    }
                }
                HostScriptCmd::NodeSpawn {
                    name,
                    atlas,
                    rect,
                    x,
                    y,
                    w,
                    h,
                    z_index,
                } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.local.position = [*x, *y];
                            n.z_index = *z_index;
                            if let NodeKind2D::Sprite2D {
                                atlas: a,
                                rect: r,
                                size: s,
                                ..
                            } = &mut n.kind
                            {
                                *a = atlas.clone();
                                *r = *rect;
                                *s = [*w, *h];
                            }
                            self.scene_tree.mark_dirty_recursive(id);
                        }
                        self.scene_tree.propagate_transforms();
                    } else {
                        if let Ok(id) = self.scene_tree.spawn(
                            name.clone(),
                            None,
                            agp::scene2d::Transform2D::from_pos(*x, *y),
                            NodeKind2D::Sprite2D {
                                atlas: atlas.clone(),
                                rect: *rect,
                                size: [*w, *h],
                                pivot: [0.5, 0.5],
                                flip_h: false,
                                flip_v: false,
                            },
                        ) {
                            if let Some(n) = self.scene_tree.get_mut(id) {
                                n.z_index = *z_index;
                                n.y_sort_enabled = true;
                            }
                            self.scene_tree.propagate_transforms();
                        }
                    }
                }
                HostScriptCmd::NodeMove { name, dx, dy } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.local.position[0] += *dx;
                            n.local.position[1] += *dy;
                            self.scene_tree.mark_dirty_recursive(id);
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::NodeSetPos { name, x, y } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.local.position = [*x, *y];
                            self.scene_tree.mark_dirty_recursive(id);
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::NodeSetRot { name, rad } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.local.rotation = *rad;
                            self.scene_tree.mark_dirty_recursive(id);
                        }
                        self.scene_tree.propagate_transforms();
                    }
                }
                HostScriptCmd::NodeSetModulate { name, color } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        if let Some(n) = self.scene_tree.get_mut(id) {
                            n.modulate = *color;
                        }
                    }
                }
                HostScriptCmd::NodeTween {
                    name,
                    target_x,
                    target_y,
                    dur,
                } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        let tw = self.tween_mgr.create_tween(id);
                        tw.tween_property(
                            id,
                            agp::scene2d::TweenProp::Position,
                            None,
                            agp::scene2d::TweenValue::Vec2([*target_x, *target_y]),
                            *dur,
                            agp::scene2d::TransitionType::Cubic,
                            agp::scene2d::EaseType::Out,
                        );
                    }
                }
                HostScriptCmd::NodeFree { name } => {
                    if let Some(id) = find_scene_node_id(&self.scene_tree, name) {
                        self.scene_tree.queue_free(id);
                        let _ = self.scene_tree.flush_freed(&mut self.signal_bus);
                    }
                }
                HostScriptCmd::PhysicsRaycast {
                    tag,
                    ox,
                    oy,
                    dx,
                    dy,
                    max_dist,
                } => {
                    let hit = self.physics.raycast(
                        [*ox, *oy],
                        [*dx, *dy],
                        *max_dist,
                        self.player_elev.z,
                        Some(self.player_body),
                    );
                    if let Some(h) = hit {
                        self.script_kv.insert(format!("ray.{tag}.hit"), "1".into());
                        self.script_kv
                            .insert(format!("ray.{tag}.x"), format!("{:.2}", h.point[0]));
                        self.script_kv
                            .insert(format!("ray.{tag}.y"), format!("{:.2}", h.point[1]));
                        self.script_kv
                            .insert(format!("ray.{tag}.toi"), format!("{:.2}", h.toi));
                        self.raycast_hits.push(Some(RaycastHitRecord {
                            tag: tag.clone(),
                            point: h.point,
                            toi: h.toi,
                        }));
                    } else {
                        self.script_kv.insert(format!("ray.{tag}.hit"), "0".into());
                        self.raycast_hits.push(None);
                    }
                }
                HostScriptCmd::CamShake { trauma } => {
                    self.camera_fx_enabled = true;
                    self.camera2d.add_trauma(*trauma);
                }
                HostScriptCmd::SetMinimap { enabled } => {
                    let cfg = self.minimap_cfg.get_or_insert_with(Minimap2dConfig::default);
                    cfg.enabled = *enabled;
                }
                HostScriptCmd::UiSetSlider { id, value } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_slider(id, *value);
                    }
                }
                HostScriptCmd::UiSetTab { id, index } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_tab(id, *index);
                    }
                }
                HostScriptCmd::UiSetCheckbox { id, checked } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_checkbox(id, *checked);
                    }
                }
                HostScriptCmd::UiSetLineEdit { id, text } => {
                    if let Some(tree) = self.ui_tree.as_mut() {
                        let _ = tree.set_line_edit(id, text.clone());
                    }
                }
                HostScriptCmd::NodeVel { name, vx, vy, ttl } => {
                    self.node_kinematics.insert(
                        name.clone(),
                        NodeKinematics2d {
                            vel: [*vx, *vy],
                            ttl: *ttl,
                            hit_count: 0,
                        },
                    );
                }
                HostScriptCmd::TimerStart { id, seconds } => {
                    self.script_timers.insert(id.clone(), (*seconds).max(0.001));
                }
                HostScriptCmd::AreaSpawn {
                    id,
                    x,
                    y,
                    half_w,
                    half_h,
                } => {
                    self.script_areas.insert(
                        id.clone(),
                        ScriptArea2d {
                            center: [*x, *y],
                            half_size: [half_w.abs().max(0.05), half_h.abs().max(0.05)],
                            inside: false,
                        },
                    );
                }
                HostScriptCmd::LightSpawn {
                    id,
                    x,
                    y,
                    radius,
                    r,
                    g,
                    b,
                    intensity,
                } => {
                    self.lighting_enabled = true;
                    self.dynamic_lights.insert(
                        id.clone(),
                        PointLight2d::radial([*x, *y], radius.max(0.1), [*r, *g, *b], *intensity),
                    );
                }
                HostScriptCmd::LightMove { id, x, y } => {
                    if let Some(l) = self.dynamic_lights.get_mut(id) {
                        l.position = [*x, *y];
                    }
                }
                HostScriptCmd::LightRemove { id } => {
                    self.dynamic_lights.remove(id);
                }
                HostScriptCmd::ParticlesBurst {
                    id,
                    x,
                    y,
                    count,
                    preset,
                } => {
                    if let Some(em) = self.emitters.get_mut(id) {
                        em.config.origin = [*x, *y];
                        em.burst(*count);
                    } else if let Some((atlas_name, dims)) = self
                        .atlas_images
                        .get(&self.player_doc.atlas)
                        .map(|img| (self.player_doc.atlas.clone(), [img.width, img.height]))
                        .or_else(|| {
                            self.atlas_images
                                .iter()
                                .next()
                                .map(|(k, img)| (k.clone(), [img.width, img.height]))
                        })
                    {
                        let rw = dims[0].min(16).max(1);
                        let rh = dims[1].min(16).max(1);
                        let p = parse_particle_preset(preset);
                        let mut cfg = ParticleEmitterConfig::preset(
                            p,
                            atlas_name,
                            [0, 0, rw, rh],
                            [*x, *y],
                        );
                        cfg.rate = 0.0;
                        let mut em = ParticleEmitter2d::new(cfg);
                        em.burst(*count);
                        self.emitters.insert(id.clone(), em);
                    }
                }
                HostScriptCmd::NavFindPath { sx, sy, gx, gy } => {
                    let mut pts: Vec<[f32; 2]> = Vec::new();
                    if let Some(nmap) = &self.nav_map {
                        if !nmap.regions.is_empty() {
                            pts = nmap.find_path([*sx, *sy], [*gx, *gy], 0xFFFF_FFFF);
                        }
                    }
                    if pts.is_empty() {
                        if let Some(grid) = self.nav_grids.get(&self.current_map) {
                            if let Some(cells) = grid.find_path(
                                [sx.round() as i32, sy.round() as i32],
                                [gx.round() as i32, gy.round() as i32],
                            ) {
                                pts = cells.into_iter().map(|c| [c[0] as f32, c[1] as f32]).collect();
                            }
                        }
                    }
                    self.queried_nav_map_path = pts.clone();
                    self.last_nav_path_str = pts
                        .iter()
                        .take(8)
                        .map(|p| format!("{:.1},{:.1}", p[0], p[1]))
                        .collect::<Vec<_>>()
                        .join(",");
                    self.script_kv
                        .insert("nav.len".into(), pts.len().to_string());
                    if let Some(next) = pts.get(1).or_else(|| pts.first()) {
                        self.script_kv
                            .insert("nav.next_x".into(), format!("{:.2}", next[0]));
                        self.script_kv
                            .insert("nav.next_y".into(), format!("{:.2}", next[1]));
                    }
                }
                HostScriptCmd::AudioBusVol { bus, volume } => {
                    self.audio_engine.set_bus_volume(*bus, *volume);
                    self.script_kv.insert(
                        format!("audio.bus.{bus:?}").to_ascii_lowercase(),
                        format!("{volume:.2}"),
                    );
                }
                HostScriptCmd::PlaySfxAt { id, x, y } => {
                    let lpos = self.active_player_pos().unwrap_or([0.0, 0.0]);
                    let emitter = AudioStreamPlayer2d {
                        id: format!("sfx_at_{id}"),
                        sound_key: id.clone(),
                        position: [*x, *y],
                        max_distance: 14.0,
                        attenuation_exp: 1.5,
                        base_volume: 0.85,
                        bus: AudioBus::Sfx,
                    };
                    let listener = AudioListener2d {
                        position: lpos,
                        pan_range: 10.0,
                    };
                    if let Ok(sample) = self.audio_engine.play_sfx_spatial(&emitter, listener, 1.0)
                    {
                        self.spatial_audio_samples
                            .push((id.clone(), sample.volume, sample.pan));
                    } else {
                        let sample = agp::audio::evaluate_spatial_2d(
                            &emitter,
                            listener,
                            self.audio_engine.effective_bus_gain(AudioBus::Sfx),
                            self.audio_engine.bus_effect(AudioBus::Sfx),
                        );
                        self.spatial_audio_samples
                            .push((id.clone(), sample.volume, sample.pan));
                    }
                    self.node_script_sfx_played.push(id.clone());
                    self.spatial_sfx_played += 1;
                }
                HostScriptCmd::SetLocale { locale } => {
                    if self.i18n.set_locale(locale.clone()).is_ok() {
                        self.sync_inventory_slots();
                        self.sync_vitals_ui();
                    }
                }
                HostScriptCmd::WaterRipple { x, y, strength } => {
                    if self.water_ripples.len() >= 16 {
                        self.water_ripples.remove(0);
                    }
                    self.water_ripples.push([*x, *y, 0.0, *strength]);
                }
                HostScriptCmd::FoliageScatter {
                    min_x,
                    min_y,
                    max_x,
                    max_y,
                    count,
                    seed,
                } => {
                    let added =
                        scatter_foliage_grid([*min_x, *min_y], [*max_x, *max_y], *count, *seed, 0.14);
                    if self.multimesh_atlas.is_some() {
                        self.multimesh_instances.extend(added);
                    } else {
                        let patch = self.zone_foliage.entry(self.current_map.clone()).or_default();
                        patch.extend(added);
                        self.rebuild_meadow();
                    }
                }
                HostScriptCmd::PostfxGrade { lut, fog_density } => {
                    self.postfx_cfg.enabled = true;
                    self.postfx_cfg.lut_preset = *lut;
                    if let Some(fd) = fog_density {
                        self.postfx_cfg.fog_density = *fd;
                    }
                }
                HostScriptCmd::SfxRand { pool } => {
                    if let Some(p) = self.sfx_pools.get_mut(pool) {
                        if let Ok(Some(key)) = self.audio_engine.play_sfx_randomized(p, 1.0) {
                            self.node_script_sfx_played.push(key);
                            self.randomized_sfx_played += 1;
                        }
                    }
                }
                HostScriptCmd::SfxSurface { surface } => {
                    let target = self
                        .surface_audio
                        .get(surface)
                        .cloned()
                        .unwrap_or_else(|| surface.clone());
                    if let Some(p) = self.sfx_pools.get_mut(&target) {
                        if let Ok(Some(key)) = self.audio_engine.play_sfx_randomized(p, 0.9) {
                            self.node_script_sfx_played.push(key);
                            self.surface_sfx_played += 1;
                        }
                    } else {
                        let _ = self
                            .audio_engine
                            .play_sfx(&target, self.audio_engine.effective_bus_gain(AudioBus::Sfx), 1.0);
                        self.node_script_sfx_played.push(target);
                        self.surface_sfx_played += 1;
                    }
                }
                HostScriptCmd::BgmDuck { factor, hold_sec } => {
                    self.audio_engine.set_bgm_ducking(*factor, *hold_sec);
                }
                HostScriptCmd::BgmStinger {
                    clip,
                    duck_factor,
                    hold_sec,
                } => {
                    let _ = self.audio_engine.trigger_stinger(clip, *duck_factor, *hold_sec);
                }
                HostScriptCmd::CombatAction { move_id } => {
                    self.trigger_combat_action(move_id);
                }
                HostScriptCmd::CombatGuard {
                    guard_sec,
                    parry_sec,
                } => {
                    self.combat_ctrl.start_guard(*guard_sec, *parry_sec);
                }
                HostScriptCmd::CombatDash {
                    dx,
                    dy,
                    iframe_sec,
                } => {
                    self.perform_combat_dash(*dx, *dy, *iframe_sec);
                }
                HostScriptCmd::CombatHitstop { sec } => {
                    self.combat_time.trigger_hitstop(*sec);
                }
                HostScriptCmd::CombatTimeScale { scale, dur_sec } => {
                    self.combat_time.trigger_slowmo(*scale, *dur_sec);
                }
                HostScriptCmd::CombatStatus {
                    target,
                    kind,
                    stacks,
                    dur_sec,
                } => {
                    self.apply_combat_status(target, *kind, *stacks, *dur_sec);
                }
                HostScriptCmd::CombatTelegraph {
                    id,
                    x,
                    y,
                    radius,
                    dur_sec,
                } => {
                    self.telegraphs.push(Telegraph2d {
                        id: id.clone(),
                        enemy_id: id.clone(),
                        origin: [*x, *y],
                        shape: TelegraphShape::Circle { radius: *radius },
                        age: 0.0,
                        duration: *dur_sec,
                        damage: 14,
                        executed: false,
                    });
                    self.telegraphs_shown += 1;
                }
                HostScriptCmd::CombatSlash {
                    x,
                    y,
                    radius,
                    start_deg,
                    end_deg,
                    color,
                } => {
                    self.slash_arcs.push(SlashArc2d {
                        origin: [*x, *y],
                        inner_radius: radius * 0.45,
                        outer_radius: *radius,
                        start_rad: start_deg.to_radians(),
                        end_rad: end_deg.to_radians(),
                        color: *color,
                        age: 0.0,
                        max_age: 0.26,
                    });
                    self.slash_arcs_spawned += 1;
                }
                HostScriptCmd::CombatEnemyStrike { enemy_id } => {
                    self.resolve_enemy_strike(enemy_id);
                }
                HostScriptCmd::DlgGraphStart { graph_id } => {
                    if let Some(graph) = self.dialogue_graphs.get(graph_id).cloned() {
                        let items = self.inventory_counts_map();
                        let qstages = self.quest_dag_tracker.active_stage_map();
                        if self.dialogue_runner.start(
                            &graph,
                            &self.script_kv,
                            self.gold,
                            &items,
                            &qstages,
                        ) {
                            if let Some(v) = self.dialogue_runner.last_voice.clone() {
                                let _ = self.audio_engine.play_sfx(&v, 0.9, 1.0);
                            }
                            if let Some(nid) = &self.dialogue_runner.current_node_id {
                                if let Some(gn) = graph.nodes.get(nid) {
                                    if let Some(cf) = gn.camera_focus {
                                        self.cam.left = cf[0] - self.cam.width * 0.5;
                                        self.cam.top = cf[1] - self.cam.height * 0.5;
                                    }
                                }
                            }
                            self.dialogue_lines_shown += 1;
                        }
                    }
                }
                HostScriptCmd::DlgGraphChoose { choice_idx } => {
                    if let Some(gid) = self.dialogue_runner.graph_id.clone() {
                        if let Some(graph) = self.dialogue_graphs.get(&gid).cloned() {
                            let items = self.inventory_counts_map();
                            let qstages = self.quest_dag_tracker.active_stage_map();
                            let effects = self.dialogue_runner.choose(
                                &graph,
                                *choice_idx,
                                &self.script_kv,
                                self.gold,
                                &items,
                                &qstages,
                            );
                            self.apply_dialogue_graph_effects(&effects);
                            if let Some(nid) = &self.dialogue_runner.current_node_id {
                                if let Some(gn) = graph.nodes.get(nid) {
                                    if let Some(v) = &gn.voice_clip {
                                        let _ = self.audio_engine.play_sfx(v, 0.9, 1.0);
                                    }
                                    if let Some(cf) = gn.camera_focus {
                                        self.cam.left = cf[0] - self.cam.width * 0.5;
                                        self.cam.top = cf[1] - self.cam.height * 0.5;
                                    }
                                }
                            }
                            self.dialogue_lines_shown += 1;
                        }
                    }
                }
                HostScriptCmd::QuestDagStart { quest_id } => {
                    if let Some(def) = self.quest_dag_defs.get(quest_id) {
                        if self.quest_dag_tracker.start_quest(def) {
                            let title = def.title.clone();
                            self.spawn_floating_text(
                                format!("Quest: {title}"),
                                [1.0, 0.86, 0.30, 1.0],
                            );
                        }
                    }
                }
                HostScriptCmd::QuestDagAdvance {
                    quest_id,
                    objective_id,
                    delta,
                } => {
                    if let Some(def) = self.quest_dag_defs.get(quest_id).cloned() {
                        if self.quest_dag_tracker.advance_objective(
                            &def,
                            objective_id,
                            *delta,
                            &self.script_kv,
                        ) {
                            if let Some(st) = self.quest_dag_tracker.states.get(quest_id) {
                                if st.completed {
                                    self.spawn_floating_text(
                                        format!("Completed: {}", def.title),
                                        [0.45, 0.95, 0.58, 1.0],
                                    );
                                }
                            }
                        }
                    }
                }
                HostScriptCmd::QuestDagBranch {
                    quest_id,
                    flag_key,
                    flag_val,
                } => {
                    self.script_kv.insert(flag_key.clone(), flag_val.clone());
                    if let Some(def) = self.quest_dag_defs.get(quest_id).cloned() {
                        let _ = self
                            .quest_dag_tracker
                            .apply_branch_flag(&def, flag_key, flag_val);
                    }
                }
                HostScriptCmd::QuestDagClaim { quest_id } => {
                    if let Some(def) = self.quest_dag_defs.get(quest_id).cloned() {
                        if let Some((rgold, ritems)) = self.quest_dag_tracker.claim_quest(&def) {
                            self.gold += rgold;
                            for (iid, cnt) in ritems {
                                let _ = self.backpack.add_item(
                                    &iid,
                                    cnt,
                                    ItemQuality::Normal,
                                    &self.item_registry,
                                );
                            }
                            self.sync_inventory_slots();
                            self.quests_claimed += 1;
                            self.spawn_floating_text(
                                format!("Claimed +{rgold}g"),
                                [1.0, 0.86, 0.25, 1.0],
                            );
                        }
                    }
                }
                HostScriptCmd::SkillCast { skill_id } => {
                    if let Some(def) = self.skill_defs.get(skill_id).cloned() {
                        if self.skill_runtime.cast(&def).is_ok() {
                            self.spawn_floating_text(def.name.clone(), [0.45, 0.90, 1.0, 1.0]);
                        }
                    }
                }
                HostScriptCmd::EquipItem { item_id } => {
                    if let Some(item) = self.equipment_catalog.get(item_id).cloned() {
                        let prev_sets = self
                            .equipment_loadout
                            .active_set_bonuses(&self.equipment_sets);
                        self.equipment_loadout.equip(item.clone());
                        if let Some(rig) = &mut self.paper_doll {
                            self.equipment_loadout.apply_to_paper_doll(rig);
                        }
                        let new_sets = self
                            .equipment_loadout
                            .active_set_bonuses(&self.equipment_sets);
                        if new_sets.len() > prev_sets.len() {
                            if let Some(tag) = new_sets.last() {
                                self.spawn_floating_text(tag.clone(), [1.0, 0.86, 0.26, 1.0]);
                            }
                        } else {
                            self.spawn_floating_text(
                                format!("Equipped {}", item.name),
                                [0.55, 0.92, 1.0, 1.0],
                            );
                        }
                    }
                }
                HostScriptCmd::UnequipSlot { slot } => {
                    let _ = self.equipment_loadout.unequip(*slot);
                }
                HostScriptCmd::LootRoll { table_id, seed } => {
                    if let Some(table) = self.loot_tables.get(table_id).cloned() {
                        if let Some(drop_res) =
                            self.loot_roller.roll(&table, &self.affix_pool, *seed)
                        {
                            self.loot_dropped_items.push(drop_res.item_id.clone());
                            let _ = self.backpack.add_item(
                                &drop_res.item_id,
                                1,
                                ItemQuality::Normal,
                                &self.item_registry,
                            );
                            self.sync_inventory_slots();
                            if !drop_res.affixes.is_empty() {
                                if let Some(eq) = self.equipment_catalog.get_mut(&drop_res.item_id) {
                                    eq.affixes = drop_res.affixes.clone();
                                }
                            }
                            if drop_res.is_pity {
                                self.spawn_floating_text(
                                    format!("PITY DROP: {}!", drop_res.item_id),
                                    [1.0, 0.86, 0.20, 1.0],
                                );
                            } else {
                                self.spawn_floating_text(
                                    format!("Loot: {}", drop_res.item_id),
                                    [0.72, 0.92, 0.98, 1.0],
                                );
                            }
                        }
                    }
                }
                HostScriptCmd::CurveEval { curve_id, x, kv_key } => {
                    if let Some(curve) = self.balance_curves.get(curve_id) {
                        let y = curve.evaluate(*x);
                        self.script_kv.insert(kv_key.clone(), format!("{y:.2}"));
                        self.balance_curves_evaluated += 1;
                    }
                }
                HostScriptCmd::SimCombat { preset_id, trials } => {
                    if let Some(mut cfg) = self.combat_sim_presets.get(preset_id).cloned() {
                        if *trials > 0 {
                            cfg.trials = *trials;
                        }
                        let rep = run_combat_monte_carlo(&cfg);
                        let badge = if rep.alerts.is_empty() {
                            format!("MC {}x: {:.0}% WIN", rep.trials, rep.win_rate * 100.0)
                        } else {
                            format!("MC ALERT: {:.0}% WIN", rep.win_rate * 100.0)
                        };
                        let col = if rep.alerts.is_empty() {
                            [0.45, 0.95, 0.62, 1.0]
                        } else {
                            [1.0, 0.36, 0.34, 1.0]
                        };
                        self.last_combat_sim = Some(rep);
                        self.spawn_floating_text(badge, col);
                    }
                }
                HostScriptCmd::SimEconomy { preset_id, days } => {
                    if let Some(mut cfg) = self.economy_sim_presets.get(preset_id).cloned() {
                        if *days > 0 {
                            cfg.days = *days;
                        }
                        let rep = run_economy_sim(&cfg, &self.balance_curves);
                        let badge = if rep.alerts.is_empty() {
                            format!("Econ {}d: {:.0}g OK", rep.days, rep.final_gold)
                        } else {
                            format!("ECON ALERT: {:.0}g", rep.final_gold)
                        };
                        let col = if rep.alerts.is_empty() {
                            [0.45, 0.92, 1.0, 1.0]
                        } else {
                            [1.0, 0.36, 0.34, 1.0]
                        };
                        self.last_economy_sim = Some(rep);
                        self.spawn_floating_text(badge, col);
                    }
                }
                HostScriptCmd::IkSetTarget {
                    skeleton_id,
                    constraint_id,
                    x,
                    y,
                    weight,
                } => {
                    self.set_ik_target_and_solve(skeleton_id, constraint_id, [*x, *y], *weight);
                }
                HostScriptCmd::ActionClipPlay { clip_id, facing_x } => {
                    self.start_action_clip(clip_id, *facing_x);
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

    fn inventory_counts_map(&self) -> BTreeMap<String, u32> {
        let mut counts = BTreeMap::new();
        for stack in self.backpack.slots.iter().flatten() {
            *counts.entry(stack.item_id.clone()).or_insert(0) += stack.count;
        }
        counts
    }

    fn apply_dialogue_graph_effects(&mut self, effects: &[DialogueGraphEffect]) {
        for eff in effects {
            match eff {
                DialogueGraphEffect::SetFlag { key, value } => {
                    self.script_kv.insert(key.clone(), value.clone());
                }
                DialogueGraphEffect::AddGold { delta } => {
                    if *delta >= 0 {
                        self.gold += *delta as u64;
                    } else {
                        self.gold = self.gold.saturating_sub(delta.unsigned_abs());
                    }
                }
                DialogueGraphEffect::GiveItem { item, count } => {
                    let _ = self.backpack.add_item(
                        item,
                        *count,
                        ItemQuality::Normal,
                        &self.item_registry,
                    );
                    self.sync_inventory_slots();
                }
                DialogueGraphEffect::StartQuest { quest_id } => {
                    if let Some(def) = self.quest_dag_defs.get(quest_id) {
                        let _ = self.quest_dag_tracker.start_quest(def);
                    }
                }
                DialogueGraphEffect::AdvanceQuest {
                    quest_id,
                    objective_id,
                    delta,
                } => {
                    if let Some(def) = self.quest_dag_defs.get(quest_id).cloned() {
                        let _ = self.quest_dag_tracker.advance_objective(
                            &def,
                            objective_id,
                            *delta,
                            &self.script_kv,
                        );
                    }
                }
                DialogueGraphEffect::PlayVoice { clip } => {
                    let _ = self.audio_engine.play_sfx(clip, 0.9, 1.0);
                    self.dialogue_runner.last_voice = Some(clip.clone());
                }
            }
        }
    }

    pub(super) fn sync_dialogue_ui(&mut self) {
        let Some(ds) = self.active_dialogue.clone() else {
            return;
        };
        let node_opt = ds.node().cloned();
        let choices = ds.available_choices(&self.dialogue_flags);
        let c0 = choices.first().map(|c| c.text.clone()).unwrap_or_else(|| "Continue".into());
        let c1 = choices.get(1).map(|c| c.text.clone()).unwrap_or_else(|| "Close".into());
        let portrait = self.npc_portraits.get(&ds.npc_id).cloned();
        if let Some(tree) = self.ui_tree.as_mut() {
            if let Some(dn) = node_opt {
                let _ = tree.set_visible("panel_dialogue", true);
                if self.trades.is_some() {
                    tree.set_visible("b_dlg_gift", ds.npc_id == "elder_li");
                    tree.set_visible("b_dlg_rice", ds.npc_id == "merchant_su");
                    tree.set_visible("b_dlg_1", choices.len() > 1);
                }
                let _ = tree.set_text("dlg_speaker", format!("[b][color=#FFD166]{}[/color][/b]", dn.speaker));
                let _ = tree.set_text("dlg_text", dn.text);
                let _ = tree.set_text("b_dlg_0", c0);
                let _ = tree.set_text("b_dlg_1", c1);
                if let Some((atlas, rect)) = portrait {
                    let _ = tree.set_texture("dlg_portrait", atlas, rect);
                }
            } else {
                let _ = tree.set_visible("panel_dialogue", false);
            }
        }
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

pub(super) fn find_scene_node_id(tree: &SceneTree2D, name: &str) -> Option<agp::scene2d::NodeId> {
    tree.find_by_path(name).or_else(|| {
        tree.iter_preorder()
            .into_iter()
            .find(|&id| tree.get(id).is_some_and(|n| n.name == name))
    })
}

fn append_ui_widget_ctx(node: &agp::gameplay2d::ControlNode2d, out: &mut String) {
    match &node.kind {
        agp::gameplay2d::ControlKind2d::Slider { value, .. } => {
            out.push_str(&format!("slider.{}={:.2};", node.id, value));
        }
        agp::gameplay2d::ControlKind2d::CheckBox { checked, .. } => {
            out.push_str(&format!("checkbox.{}={};", node.id, u8::from(*checked)));
        }
        agp::gameplay2d::ControlKind2d::LineEdit { text, .. } => {
            out.push_str(&format!("line_edit.{}={};", node.id, text));
        }
        agp::gameplay2d::ControlKind2d::TabContainer { active_tab, .. } => {
            out.push_str(&format!("tab.{}={};", node.id, active_tab));
        }
        _ => {}
    }
    for c in &node.children {
        append_ui_widget_ctx(c, out);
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
