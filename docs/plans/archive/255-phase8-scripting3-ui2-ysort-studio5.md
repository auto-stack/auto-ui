# Plan 255: AGE 2D Phase 8 Unified Engine Runtime (Scripting 3.0, UI 2.0, Unified Y-Sort & Minimap, Studio 5.0)

- **Design Doc**: `docs/design/autographics/age-2d-phase8-godot-engine-parity-design.md`
- **Target Repo**: `auto-ui` (`crates/autographics-prototype`, `crates/autographics-auto-driver`)

## Scope & Checklist
1. **UI 2.0 & Text Scaling (`agp`)**:
   - `ui_layout.rs`: `ScrollContainer`, `Slider`, `CheckBox`, `LineEdit`, `TabContainer`, `ControlNode2d::{font_scale, tooltip}`, `StyleBox2d` NinePatch atlas support, compact button/progress `min_size`, Drag & Drop between `ItemSlot`s, hover tooltip, `scroll_wheel`, `input_char`/`input_backspace`, clip rects, unit tests.
   - `render2d/text.rs`: `DynamicTextRenderer::build_rich_quads_scaled` (per-control scale & clip rect culling).
2. **Scripting 3.0 + Unified Y-Sort + Minimap (`window2d`)**:
   - `schema.rs`: `Minimap2dConfig`, `sandbox_scripts`, `initial_kv`, UI 2.0 `Game2dAction`s & `Game2dReport` telemetry.
   - `mod.rs` + `script_cmd.rs`: `script_kv`, `kv_set/kv_add/kv_save/kv_load`, `node_spawn/move/set_pos/set_rot/set_modulate/tween/free`, `physics_raycast`, `cam_shake`, `ui_set_slider/tab/line_edit`, `{kv.*}` template expansion, script crash sandbox (`last_script_error`), `step_fixed` 60Hz accumulator, `ui_drag_drop` backpack swap.
   - `render.rs`: Unified Y-Sort queue across crops/enemies/drops/SceneTree2D sprites, scaled+clipped UI text, clipped UI sprites, live SubViewport Minimap overlay, crash-sandbox HUD alert.
   - `age-2d-window.rs`: `step_fixed`, pointer down/move/up drag & hover, scroll wheel routing to ScrollContainer, character/backspace input to focused LineEdit.
3. **Studio 5.0 WYSIWYG (`studio2d`)**:
   - `studio_ui.rs`, `session.rs`, `workbench.rs`: `UiLayout` + `Assets` tabs, `EditUi` tool mode (load/select/move/resize/add_child/save `UiTree2d` + live viewport overlay), `ScanAssets`, collider/nav/occluder debug overlays, `ExportWebBundle` (`.pck` + `manifest.json` + WebGPU `index.html`).
4. **Gates**: `agp::gameplay2d::ui_layout`, `window2d` (incl. P8-A & P8-B unit tests), `studio2d` (incl. Studio 5.0 unit test), plain `--release` build & binary sync.

## Verification Results (Completed)
- `agp::gameplay2d::ui_layout`: **9 passed; 0 failed** (`ui_layout_p8_controls_scroll_slider_checkbox_lineedit_tabs_drag_and_tooltip` + all 8 existing layout/focus tests).
- `autographics-auto-driver` `window2d`: **25 passed; 0 failed** (`test_p8a_generic_kv_scene_nodes_raycast_and_sandbox`, `test_p8b_ui2_controls_drag_drop_minimap_and_unified_ysort`, + all 23 existing tests).
- `autographics-auto-driver` `studio2d`: **18 passed; 0 failed** (`studio5_ui_editor_asset_browser_debug_overlays_and_web_export` + all 17 existing tests).
- Release build (`cargo build --release --bin age-2d-window --bin age-2d-studio`): **Finished** (`0` warnings in modified modules), binaries synced to `crates/autographics-auto-driver/target/release/`.
