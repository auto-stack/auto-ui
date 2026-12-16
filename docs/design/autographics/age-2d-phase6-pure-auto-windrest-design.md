# AGE 2D Phase 6 Design: 《风栖桃源》全面纯 Auto 化 (Zero-Rust Pure AutoLang Game Migration)

> **Status**: Approved for Execution  
> **Waves**: `W2D-25` (`auto-ui` `PLAN-253`), `W2D-26` (`age-examples` `PLAN-111`)  
> **Target Goal**: True Godot-parity Engine / Game separation — zero project-specific Rust code required to run, script, or mod 《风栖桃源》 (`WindRest Haven`).

---

## 1. Motivation & Gap Solved

Through Phase 5 (`W2D-24`), 《风栖桃源》 (`age-examples/games/windrest-haven/`) showcased AGE 2D's full cozy-RPG capabilities (7 interconnected zones, AutoTile ground, livestock, artisan stations, hearth cooking + buffs, 9-slot moon festival fair, layered BGM, adaptive UI), but relied on a bespoke ~8.2k-line Rust crate (`games/windrest-haven/runner/`) wrapping `agp`. Meanwhile, AGE 2D already shipped:
- Generic headless & desktop executable `age-2d-window.exe` (`crates/autographics-auto-driver/src/bin/age-2d-window.rs`)
- Generic visual workbench & `.pck` exporter `age-2d-studio.exe`
- Adaptive layout UI (`UiTree2d`, `W2D-19`) and bidirectional `AutoLang Scripting 2.0` (`av.text-entry.str/1` hooks + `HostScriptCmd`, `W2D-20`)

Phase 6 completes the architectural leap so **`age-2d-window.exe --pck WindRestHavenAuto.pck`** runs the full 7-zone 《风栖桃源》 directly from pure AutoLang scripts (`scripts/*.at`) + declarative JSON (`project.json`, `ui/windrest_hud.json`, `zones/*.tilemap.json`) + binary assets, with **0 lines of project-specific Rust**.

---

## 2. Architecture of `W2D-25`: Generic `window2d` Pure-Auto Full-Game Runtime (`auto-ui`)

### 2.1 Multi-Zone World Management (`schema.rs`, `mod.rs`, `render.rs`)
All new fields in `Game2dProjectDoc` and `Game2dReport` use `#[serde(default)]` to maintain 100% backward compatibility with `age.game2d/1` & `age.game2d/v2` projects:
- `Zone2dDoc`: `{ tilemap, display_name, spawn, props, lights, ambient, clear_color, bgm_layer, camera_bounds, camera_zoom }`
- `extra_atlases: BTreeMap<String, String>`: Pre-registers standalone sprite/prop/livestock/FX atlases (`structures`, `props`, `pasture_festival`, `actors`, `ui`) into `TileMapV2Renderer` via `register_atlas_image` regardless of whether tile cells reference them.
- `Window2dSession::switch_zone(zone_id, spawn_override)`:
  - Persists edits to the outgoing zone's `TileMapV2` and `props`.
  - Swaps in the target zone's map, props, point lights, ambient/clear color, camera bounds/zoom, and rebuilds static solid-tile physics colliders around the player body at the new spawn point.
  - Resets `self.renderer = None` cleanly so chunk caches reload without cross-zone residue.
  - Crossfades layered BGM via `set_bgm_primary(layer, 0.8)` when configured.

### 2.2 Wiring `agp::gameplay2d` Subsystems into Generic `Window2dSession`
`Window2dSession` embeds the engine-standard `agp::gameplay2d` modules declaratively initialized from `project.json`:
- `LivestockBook` (`animal_defs` + `livestock`): animated grazing sprites rendered in active zone (`render.rs`) with produce-ready indicators.
- `ArtisanWorkshop` (`artisan_stations`): cheese press, tea roaster, etc. with ready-star badges in `render.rs`.
- `CookingBook` & `BuffTracker2d` (`cooking_recipes`): cooks dishes, restores stamina, applies timed buffs (e.g., `SpeedBoost` directly multiplying `step_player` movement velocity).
- `FestivalBook` (`festivals` + `item_categories`): 9-slot grange fair table evaluation with category diversity, quality multipliers, prize gold, and star tokens.
- `stamina`, `season`, `day`, `is_dusk`, and in-memory deterministic `save_slots_mem` (`save_slot` / `load_slot`) setting `save_verified = true`.

### 2.3 Bidirectional AutoLang 2.0 Host Protocol (`script_cmd.rs`)
- Preserves existing `format_node_ctx` prefix (`event=...;arg=...;node=...;px=...;py=...;gold=...;tick=...;`) and appends cozy-RPG state (`zone=...;season=...;day=...;stamina=...;dusk=...;spd=...;animals=...;animal_ready=...;artisan_ready=...;cooked=...;fair=...;fair_rank=...;inv_total=...;inv_<id>=<qty>;`).
- Adds `on_interact` hook to `NodeScript2dBinding`.
- Extends `HostScriptCmd` with declarative verbs parsed from semicolon/newline `.at` return strings:
  - `warp_zone|zone[|x|y]`
  - `inv_add|item|count[|quality]`, `inv_remove|item|count`, `inv_craft|recipe_id`
  - `animal_feed_pet|all|<id>`, `animal_collect|all|<id>`
  - `artisan_load|all|<id>`, `artisan_advance|<hours>`, `artisan_collect|all|<id>`
  - `cook_dish|<recipe_id>`, `fair_submit|...`, `fair_fill_best`, `fair_judge|<festival_id>`
  - `sleep_day`, `set_bgm|<layer>|<fade_sec>`, `set_dusk|<0|1>`, `set_season|<season>`, `add_stamina|<delta>`
  - `save_slot|<slot>`, `load_slot|<slot>`, `remove_prop|<id>`

### 2.4 Interactive Desktop Window (`age-2d-window.rs`) & Headless Actions (`script.rs`)
- Desktop `--window` tracks cursor coordinates (`CursorMoved`), routes left-clicks through stretch-aware `Window2dSession::ui_click`, maps `E`/`Space` to `trigger_node_interact`, `Enter` to `ui_confirm`, `Tab` to `ui_focus_move`, and hotkeys (`M`/`R`/`C`/`F`/`N`/`T`/`1..7`/`Esc`) to `dispatch_ui_action` handled entirely in `.at` scripts.
- Headless `Game2dAction` gains `DispatchUiAction`, `TriggerNodeInteract`, and `WarpZone`.

---

## 3. Architecture of `W2D-26`: Zero-Rust Pure-Auto 《风栖桃源》 (`age-examples`)

1. **Asset Reuse & Deterministic Zone Export**: `games/windrest-haven/tools/sync_auto_zones.py` converts all 7 zones from `assets/world_maps.json` into standalone `zones/*.tilemap.json` + `project.json` referencing existing 64px HD atlases (`terrain_autotile.png`, `structures.png`, `props.png`, `pasture_festival.png`, `actors.png`, `ui.png`) and WAV audio tracks.
2. **100% Pure AutoLang Logic (`scripts/*.at`)**:
   - `scripts/world_ctrl.at` (lifecycle, interactions, zone warps, save/load, HUD updates)
   - `scripts/ranch_ctrl.at` (livestock care, sleep overnight cycle, produce collection, artisan stations)
   - `scripts/festival_ctrl.at` (hearth cooking + speed buff, dusk ambiance, 9-slot fair exhibit & judging)
   - `scripts/ui_ctrl.at` (modal panel routing & HUD status sync)
3. **Adaptive HUD (`ui/windrest_hud.json`)**: `1280x720` `Keep`-stretched `UiTree2d` top bar, bottom banner, and 4 centered modals (World Map, Ranch Board, Hearth Kitchen, Moon Festival Fair).
4. **Launcher & Deprecation**: `launch.cmd` boots pure-Auto `age-2d-window.exe --pck WindRestHavenAuto.pck --window`; `launch_legacy_rust.cmd` preserves historical `WindRestHaven.exe` strictly for legacy regression checks (`verify_w2d_15.py`, `verify_w2d_18.py`, `verify_w2d_23.py`).
5. **Grand Gate (`examples/2d/verify_w2d_25.py`)**: Packs a clean zero-Rust `WindRestHavenAuto.pck` (asserting 0 `.rs` / `Cargo.toml` entries), boots ONLY `age-2d-window.exe --pck` in an empty isolated temp folder, plays all 7 zones + full cozy-RPG loop driven 100% by `.at`, captures & verifies 6 distinct HD screenshots + stretch letterboxing + save/load roundtrip.
