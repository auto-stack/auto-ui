# Plan 254: Phase 7 Engine (`P7-A + P7-B + P7-C`) — Visual HUD Icons, Grid Farming, Real Audio/Disk Save, Town NPCs/Shop/Quests, Fishing & Cave Combat

- **Waves**: `P7-A` (`W2D-27A`) + `P7-B` (`W2D-27B`) + `P7-C` (`W2D-27C`) unified engine release
- **Design Doc**: `docs/design/autographics/age-2d-phase7-stardew-parity-design.md`
- **Target Repo**: `auto-ui` (`crates/autographics-prototype`, `crates/autographics-auto-driver`)

## Scope & Checklist
1. `agp::gameplay2d::ui_layout`:
   - Add `UiSpriteDraw`, `ControlKind2d::TextureRect`, `ControlKind2d::ItemSlot`.
   - Add `UiTree2d::build_draw_list_with_sprites`, `UiTree2d::set_texture`, `UiTree2d::set_item_slot`, click/focus routing for `ItemSlot`, and unit tests.
2. `window2d` (`P7-A` + `P7-B` + `P7-C` generic runtime):
   - `schema.rs`: `sound_assets`, `item_icons`, `crop_defs`, `initial_plots`, `Zone2dDoc::warps`, `save_dir`, `shop_catalog`, `npc_friendships`, `quests`, `enemies`, `Game2dAction::{SelectHotbar, StepWeather, TriggerFadeWarp, StepFishing, MeleeSwing}`, `Game2dReport` P7-A/B/C telemetry fields.
   - `mod.rs`: `enable_hardware_audio`, `expand_ui_template`, `sync_inventory_slots`, `FarmPlotRuntime`, `FloatingText2d`, `Enemy2dRuntime`, `LootDrop2d`, `FriendshipBook`, `QuestLog`, `FishingMiniGame`, clock/weather/fade/warp/NPC/fishing/enemy/loot step in `step_player`, directional + action anim selection, `melee_swing`, `mine_descend`.
   - `script_cmd.rs`: P7-A/B/C `HostScriptCmd` verbs (`farm_*`, `ship_item`, `select_hotbar`, `sync_inv_ui`, `ui_set_tex`, `float_text`, `play_anim`, `set_weather`, `fade_warp`, `npc_talk`, `dialogue_choose`, `npc_gift`, `shop_buy`, `shop_sell`, `quest_advance`, `quest_claim`, `fish_cast`, `fish_reel`, `fish_cancel`, `melee_swing`, `mine_descend`), real `PlaySfx`, real disk `save_atomic`/`load_verified` with `friendship_book`, and `SleepDay`.
   - `render.rs`: dynamic `farm_plots`, alive `enemies` with hit-flash & HP bars, bobbing `loot_drops`, vertical fishing tension bar overlay, weather rain/snow overlay, `FloatingText2d`, `UiSpriteDraw` UI sprites, and fade overlay.
   - `age-2d-window.rs`: `enable_hardware_audio()`, `MouseWheel` hotbar cycle, `KeyB`/`KeyI`/`KeyG`/`KeyX`/`KeyL`/`KeyQ`/`KeyP` and hold-to-reel Space/MouseLeft.
3. Gates:
   - `agp::gameplay2d::ui_layout` unit tests: **8 passed, 0 failed** (0 warnings).
   - `window2d` unit tests: **23 passed, 0 failed** (0 warnings in `window2d/*`), covering `test_p7a_ui_icons_grid_farming_rain_disk_save_and_fade_warp`, `test_p7b_npc_dialogue_gifting_shop_and_quests`, and `test_p7c_fishing_minigame_and_cave_combat`.
   - `studio2d` unit tests: **17 passed, 0 failed**.
   - Plain `cargo build --release --bin age-2d-window --bin age-2d-studio`: succeeded (`0` errors, `0` warnings in `window2d/*`), binaries synced to `crates/autographics-auto-driver/target/release/`.
