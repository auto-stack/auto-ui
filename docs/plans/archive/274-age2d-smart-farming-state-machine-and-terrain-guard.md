# Plan 274: AGE 2D Smart Farming State Machine & Terrain Guard

> **Status**: Done
> **Repo**: `d:\autostack\auto-ui` (`plan-274`)

## Root Cause
1. `farm_hoe_at` / `farm_water_at` / `farm_plant_at` in `window2d/mod.rs` lacked terrain validation — `farm_water_at` stamped `soil_wet_0` onto arbitrary stone/grass/water tiles even without an existing `FarmPlotRuntime`.
2. `games/windrest-haven/scripts/world_ctrl.at` `on_interact` hardcoded `farm_harvest;farm_water;inv_add|golden_pumpkin;add_gold|45;add_stamina|-8`, causing `E` on any tile to create wet farmland (`Watered`) and grant free pumpkins/gold.

## Deliverables
- `is_tile_tillable(tx, ty)`: rejects solid tiles, `stone*`, `water*`, `wood*`, `door_mat*`, `cave*`, `interior*`, `soil*`, and tiles covered by props.
- Guarded `farm_hoe_at`, `farm_water_at`, `farm_plant_at` (return `bool`; never corrupt untiled or non-tillable tiles).
- Added `farm_harvest_at(tx, ty)` and contextual `farm_interact_at(tx, ty)` state machine:
  - Mature plot → harvest (`harvested`)
  - Empty tilled plot → plant held seed or first available seed (`planted`, preserves dry/wet state)
  - Planted dry plot → water (`watered`)
  - Planted watered plot → non-destructive notice (`growing`)
  - Untiled tillable land → till dry soil only when holding hoe (`hoed` / `need_hoe`)
  - Non-tillable land → reject (`blocked`, 0 stamina cost, terrain untouched)
- Added `HostScriptCmd::FarmInteract` (`farm_interact`) and accurate guarded feedback on `FarmHoe`/`FarmWater`.

## Verification
- `cargo test --lib window2d:: -- --test-threads=1`: **34 passed, 0 failed** (including `p274_smart_farm_interact_state_machine_and_terrain_guard` and `test_p7a_ui_icons_grid_farming_rain_disk_save_and_fade_warp`), 0 new warnings (baseline 11).
