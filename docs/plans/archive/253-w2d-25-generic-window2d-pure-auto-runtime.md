# Plan 253: W2D-25 — Generic `age-2d-window` Pure-Auto Full-Game Runtime

- **Wave**: `W2D-25`
- **Design Doc**: `docs/design/autographics/age-2d-phase6-pure-auto-windrest-design.md`
- **Target Repo**: `auto-ui` (`crates/autographics-auto-driver`)

## Scope & Checklist
1. `window2d/schema.rs`:
   - Add `Zone2dDoc`, `LivestockInitDoc`, `ArtisanStationDoc`.
   - Extend `NodeScript2dBinding` with `on_interact`.
   - Extend `Game2dProjectDoc` with `extra_atlases`, `zones`, `animal_defs`, `livestock`, `artisan_stations`, `cooking_recipes`, `festivals`, `item_categories`, `initial_stamina`, `initial_season`, `initial_day`.
   - Extend `Game2dAction` with `DispatchUiAction`, `TriggerNodeInteract`, `WarpZone`.
   - Extend `Game2dReport` with `zone_count`, `visited_zones`, `season`, `day`, `stamina`, `is_dusk`, `livestock_count`, `livestock_collected`, `artisan_station_count`, `artisan_collected`, `cooked_dishes_count`, `active_buff_speed_mult`, `last_fair_score`, `last_fair_rank`, `festival_star_tokens`.
2. `window2d/mod.rs`:
   - Load multi-zone maps/props/lights/extra_atlases cleanly and populate `LivestockBook`, `ArtisanWorkshop`, `CookingBook`, `BuffTracker2d`, `FestivalBook`, `item_categories`.
   - Implement `switch_zone`, `set_bgm_primary`, `ui_click`, `ui_focus_move`, `ui_confirm`, `dispatch_ui_action`, `trigger_node_interact`.
   - Apply `buff_tracker.speed_multiplier()`, `buff_tracker.step(dt)`, and `livestock.step_wander(dt, elapsed)` inside `step_player`.
3. `window2d/script_cmd.rs`:
   - Extend `HostScriptCmd` + parser + executor with all cozy-RPG bidirectional commands (`warp_zone`, `inv_add`, `inv_remove`, `inv_craft`, `animal_feed_pet`, `animal_collect`, `artisan_load`, `artisan_advance`, `artisan_collect`, `cook_dish`, `fair_submit`, `fair_fill_best`, `fair_judge`, `sleep_day`, `set_bgm`, `set_dusk`, `set_season`, `add_stamina`, `save_slot`, `load_slot`, `remove_prop`).
   - Extend `format_node_ctx` with zone/season/day/stamina/dusk/spd/animals/artisan/cooked/fair/inventory metadata while preserving the existing prefix.
4. `window2d/render.rs`:
   - Pre-register `atlas_images` (tilesets + `extra_atlases` + zone tilesets) into `TileMapV2Renderer`.
   - Render active-zone livestock sprites + ready badges and artisan ready stars cleanly in `fx_cmds`.
5. `window2d/script.rs` & `bin/age-2d-window.rs`:
   - Execute `DispatchUiAction`, `TriggerNodeInteract`, `WarpZone` and populate new `Game2dReport` fields.
   - Route desktop window mouse click, Enter/Tab/E/Space/hotkeys (`M/R/C/F/N/T/1..7/Esc`) to `Window2dSession` `.at` hooks.
6. `window2d/tests.rs` & Gates:
   - Add unit tests covering multi-zone persistence and pure-`.at` cozy-RPG loop.
   - Run `window2d` & `studio2d` unit tests + zero-warning plain `--release` build + binary sync.

## Final Verification Results
- `cargo test --jobs 1 --manifest-path D:\autostack\auto-ui-w2d25\crates\autographics-auto-driver\Cargo.toml --lib window2d -- --test-threads=1`: **20 passed; 0 failed** (0 warnings in `window2d/*`).
- `cargo test --jobs 1 --manifest-path D:\autostack\auto-ui-w2d25\crates\autographics-auto-driver\Cargo.toml --lib studio2d -- --test-threads=1`: **17 passed; 0 failed**.
- `cargo build --jobs 1 --manifest-path D:\autostack\auto-ui-w2d25\crates\autographics-auto-driver\Cargo.toml --release --bin age-2d-window --bin age-2d-studio`: **0 failed**, 0 warnings in touched files, EXEs synced to `crates/autographics-auto-driver/target/release/`.

