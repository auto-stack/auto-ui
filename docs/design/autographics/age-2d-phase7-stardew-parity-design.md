# AGE 2D Phase 7 Design: 星露谷深度对齐 — 通用 2D 引擎升级与纯 Auto 《风栖桃源》三波演进

> **Status**: Approved for Sequential Execution (`P7-A` → `P7-B` → `P7-C`)  
> **Architecture Principle**: Strict Godot-parity Engine / Game separation — every new capability in `auto-ui` (`agp` + `window2d`) is generic to *all* 2D RPG/sim projects; *all* 《风栖桃源》 gameplay lives purely in `age-examples/games/windrest-haven/` (`.at` + `.json` + `.pck`, 0 project-specific Rust lines).

---

## 1. Wave P7-A (`W2D-27A`): 视觉图标 UI、网格农耕、真音频、天气与原子存档

### 1.1 `agp::gameplay2d::UiTree2d` 图形化控件 (`ui_layout.rs`)
- 新增 `UiSpriteDraw { node_id, atlas, rect, dst_px, color }` 与 `UiTree2d::build_draw_list_with_sprites(&layout)`（旧 `build_draw_list` 保留委托兼容）。
- 新增两种通用控件变体：
  - `ControlKind2d::TextureRect { atlas, rect, tint }`：支持人物立绘、小图标与头像展示，配套 `UiTree2d::set_texture`。
  - `ControlKind2d::ItemSlot { atlas, rect, count, quality_color, selected, action_id, hotkey_hint }`：绘制槽位背景、选中金框、物品精灵、品质角标与数量角标，配套 `UiTree2d::set_item_slot`；支持点击与焦点确认分发 `action_id`。

### 1.2 `window2d` 通用农耕/天气/真音频/磁盘存档与模板插值
- **动态模板插值**：`ui_set_text` 与 `set_banner` 自动展开 `{gold}`、`{day}`、`{season}`、`{weather}`、`{clock}`、`{stamina}`、`{zone}`、`{zone_name}`、`{hotbar}`、`{ship_value}`、`{buff_spd}`、`{fair_score}`、`{fair_rank}` 与 `{inv:<item_id>}`。
- **真实音频输出**：`Window2dSession` 通过 `sound_assets` 从 `AssetSource`（目录或 `.pck`）加载音频字节；`age-2d-window --window` 调用 `enable_hardware_audio()` 切换至 `AudioEngine::new_default()` 真实播放 BGM 与 `play_sfx`。
- **原子磁盘存档**：`save_slot` / `load_slot` 在配置 `save_dir` 时调用 `save_atomic` / `load_verified` 真实落盘与校验，同时保持无头内存快照兼容。
- **网格农耕 & 天气时钟**：`CropDefDoc` + `FarmPlotRuntime` + `farm_hoe / farm_plant / farm_water / farm_harvest` + `ship_item` + 过夜出货结算 + 雨天自动浇水与降雨/降雪屏幕粒子；4 向动画选择与 `FloatingText2d`、`WarpPortal` 渐黑过场淡入淡出。

---

## 2. Wave P7-B (`W2D-27B`): 小镇生命力 — NPC 日程、立绘对话、好感度、商店与委托板

- 将 `agp::gameplay2d` 既有子系统完整暴露至 `Window2dSession` + `HostScriptCmd`：
  - `FriendshipBook`（`npc_gift|npc|item` 消耗物品、涨心、飘文字）
  - `DialogueTree` + 立绘 `TextureRect`（`npc_talk|npc`、`dialogue_choose|idx`）
  - `NpcAgent` 巡逻日程步进（`step_player` 驱动当前区域 NPC 走动）
  - `QuestLog`（`quest_advance`、`quest_claim`）
  - 通用 `ShopItemDoc` 目录（`shop_buy`、`shop_sell`）
- 《风栖桃源》新增 `scripts/town_ctrl.at` 与 `panel_dialogue` / `panel_shop` / `panel_quests` 自适应界面。

---

## 3. Wave P7-C (`W2D-27C`): 灵魂副玩法 — 钓鱼拉条与矿洞多层战斗

- **通用钓鱼接入**：将 `FishingMiniGame` 接入 `Window2dSession`（`fish_cast`、`fish_reel`、`fish_cancel`、`Game2dAction::StepFishing`、桌面空格/左键长按拉杆、垂直水柱/绿条/鱼影/进度条与浮漂渲染、上钩自动入包与飘字）。
- **通用轻量 2D 战斗（`Combat2d`）**：`Enemy2dDoc` / `Enemy2dRuntime`（跨区域与 `mine_floor` 层巡逻追踪、血条渲染、受击闪白）+ `melee_swing|damage|range`（面朝扇形/近战击退与伤害飘字）+ `LootDrop2d`（磁吸靠近自动拾取）+ `mine_descend`（矿洞下探换层）。
- 《风栖桃源》新增 `scripts/adventure_ctrl.at` 驱动溪畔垂钓与灵晶矿洞 1–2 层史莱姆战斗探索。
