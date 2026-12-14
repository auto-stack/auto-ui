# PLAN-241: Phase 4A (`W2D-16`) — AutoLang (`.at`) ↔ AGE 2D Scripting Bridge

> **Owner**: `auto-ui` (`crates/autographics-auto-driver`)  
> **Phase / Design**: Phase 4A (`W2D-16`), governed by [age-2d-phase4-scripting-studio-shipping-design.md](../design/autographics/age-2d-phase4-scripting-studio-shipping-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d16` (`branch: plan-241-w2d16`)  
> **Status**: `COMPLETED`
> **Verification**: `window2d` **15/15 passed** (including `test_w2d16_autolang_script_bridge_in_pck_vfs`, 0 warnings in `window2d/*`), `studio2d` **12/12 passed** (0 warnings), plain `cargo build --release --bin age-2d-window --bin age-2d-studio` succeeded & synced cleanly.

---

## 1. Objectives

1. **Add `ace-lowering` & `AutoScript2dHost` (`window2d/script_vm.rs`)**:
   - Compile `.at` modules read directly from `&dyn AssetSource` (`DirAssetSource` or `PckAssetSource`) through `ace-core` -> `ace-lowering` -> `ace-av-core`.
   - Discover optional lifecycle hooks (`on_ready`, `on_update_dx`, `on_update_dy`, `on_interact`, `on_sensor_enter`, `on_signal`, `on_npc_patrol_x`, `on_npc_patrol_y`, `on_hud_score`, plus `extra_entries`).
2. **Integrate Script Bridge into `Window2dSession` (`window2d/{schema.rs,mod.rs,script.rs}`, `bin/age-2d-window.rs`)**:
   - Extend `Game2dProjectDoc` with `auto_scripts: Option<AutoScript2dConfig>`, `Game2dAction` with `ScriptStep` / `ScriptInteract` / `ScriptCall`, and `Game2dReport` with `script_*` telemetry.
   - Support script commands (`0..=4`, `>= 100`), `.pck` VFS loading, hot-reload recompilation preserving `script_state`, and `--window` keyboard `E` interaction / scripted movement.
3. **Add GPU + `.pck` Bridge Test (`window2d/tests.rs`)**:
   - `test_w2d16_autolang_script_bridge_in_pck_vfs` verifying pure `.at` game logic running strictly out of a packed `.pck` with zero loose source files.

## 2. Acceptance Checklist

- [x] `window2d` tests (`-- --test-threads=1`): **15/15 passed**, 0 warnings in `window2d/*`.
- [x] `studio2d` tests (`-- --test-threads=1`): **12/12 passed**, 0 warnings in `studio2d/*`.
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 cleanly and synced.
- [x] Archived & merged `--no-ff` to `master`, worktree cleaned up.
