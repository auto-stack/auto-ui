# Plan 273: AGE 2D Item & Consumable System, Player Vitals, Bamboo-Scroll Theme & Studio Item DB Editor

> **Status**: Done
> **Repo**: `d:\autostack\auto-ui` (`plan-273`)

## Deliverables
1. **Rich Item & Consumable Schema (`agp::gameplay2d::inventory`, `gameplay2d/mod.rs`)**:
   - Added `ItemCategory` (13 variants + labels), `ConsumableEffect2d` (`stamina_restore`, `hp_restore`, `quality_scales`, `buff_kind`, `buff_magnitude`, `buff_duration_sec`, `use_sfx`, `use_particles`).
   - Extended `ItemDef` with backwards-compatible `#[serde(default)]` fields (`category`, `description`, `buy_price`, `consumable`), `is_consumable()`, `effective_restore(quality)`.
   - Added `ItemRegistry::all_defs()`, `remove()`, `len()`, `is_empty()`.
2. **Vertical ProgressBar & `UiTheme2d::bamboo_scroll()` (`agp::gameplay2d::ui_layout`)**:
   - Added `vertical: bool` bottom-up rendering and optional `bg_style: Option<StyleBox2d>` NinePatch framing to `ControlKind2d::ProgressBar`.
   - Made `TextureRect` respect node `min_size`, added `UiTree2d::set_progress_with_max` and `set_button_state`.
   - Added `UiTheme2d::bamboo_scroll()` preset (`国风竹简/宣纸木雕风`).
3. **Runtime Player Vitals (Stamina + HP), `eat_item`/`use_item`, Pass-Out & Detail Card Sync (`window2d`, `bin/age-2d-window.rs`)**:
   - Added `initial_hp`, `player_hp`, `selected_bag_slot`, `items_consumed`, `pass_outs`.
   - Added `sync_vitals_ui`, `modify_stamina`, `modify_player_hp`, `trigger_pass_out`, `consume_item_at_slot`, `consume_item_by_id`.
   - Updated `resolve_enemy_strike` to reduce `player_hp` and `advance_overnight_world` to restore HP & stamina.
   - Added `select_bag`, `eat_item`/`use_item`, `add_hp`, `sync_vitals_ui`, `bag_to_hotbar`, `ship_selected` commands.
   - Bound `KeyU` and right-click in `age-2d-window` to `key_use_item`.
   - Enhanced `sync_inventory_slots` to populate `item_detail_icon`, `item_detail_name`, `item_detail_meta`, `item_detail_stats`, `item_detail_desc`, `btn_item_use`.
4. **Studio 2D Item & Consumable Database Editor (`studio2d/studio_ui.rs`, `studio2d/session.rs`)**:
   - Added `StudioViewMode::ItemDb` (`[Items]` button in `top_row2`, preserving `dock_top_h == 80.0`), category filters, item CRUD, consumable/buff sliders, theme preview switcher, live Item Detail Card preview, and `project.json` persistence.

## Verification
- `cargo test --manifest-path crates/autographics-prototype/Cargo.toml --lib inventory::`: 1 passed, 0 failed.
- `cargo test --manifest-path crates/autographics-prototype/Cargo.toml --lib ui_layout::`: 10 passed, 0 failed.
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib window2d::`: 33 passed, 0 failed (`p273_consumable_vitals_passout_and_detail_card_sync` passed).
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib studio2d::`: 31 passed, 0 failed (`p273_studio_item_db_editor_roundtrip_and_dock_height` passed).
- Zero new warnings in `autographics-auto-driver` (baseline 11).
