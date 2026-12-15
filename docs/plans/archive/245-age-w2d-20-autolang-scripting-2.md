# PLAN-245: Phase 5 P0 (`W2D-20`) — AutoLang Scripting 2.0: Node Scripts, `@export` Preservation & Bidirectional Host Command Stream

> **Owner**: `auto-ui` (`crates/autographics-auto-driver/src/window2d`)  
> **Phase / Design**: Phase 5 P0 (`W2D-20`), governed by [age-2d-phase5-p0-scripting-ui-design.md](../design/autographics/age-2d-phase5-p0-scripting-ui-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d20` (`branch: plan-245-w2d20`)  
> **Status**: `COMPLETED`

---

## 1. Objectives

1. **Schema & Report Extensions (`window2d/schema.rs`)**:
   - Add `NodeScript2dBinding` (`node_name`, `script`, `on_ready`, `on_update`, `on_signal`, `on_ui_action`, `exports`), add `node_scripts: Vec<NodeScript2dBinding>` to `AutoScript2dConfig`, and expose `node_script_exports`, `node_script_commands_executed`, `node_script_sfx_played`, and `node_script_banner` on `Game2dReport`.
2. **`str -> str` Text Entry Compilation & Execution (`window2d/script_vm.rs`)**:
   - Compile `node_scripts` hooks accepting `(ctx str) str` through `ace-core::source::adapter::compile_language_source` -> `ace-lowering::lower_checked_auto_language` (`TEXT_STR_ENTRY_CAPABILITY`) -> `ace-av-core::av::execute_entry_text`, alongside existing numeric hooks.
3. **Host Command Protocol & Execution (`window2d/script_cmd.rs`, `mod.rs`, `script.rs`)**:
   - Format deterministic context lines (`format_node_ctx`), parse commands (`set_export`, `add_export`, `move_node`, `set_visible`, `spawn_prop`, `set_tile`, `emit_signal`, `play_sfx`, `ui_set_text`, `ui_set_progress`, `ui_show`, `set_banner`, `add_gold`), preserve `@export` values across `HotReload`, and execute node hooks on ready/update/ui_action/signal.
4. **Tests (`window2d/tests.rs` + `script_cmd.rs`)**:
   - Unit tests for `format_node_ctx` / `parse_host_commands` and GPU+VM integration test `test_w2d20_node_scripts_bidirectional_commands_ui_and_hot_reload_exports`.

## 2. Acceptance Checklist

- [x] `cargo test -p autographics-auto-driver --lib window2d -- --test-threads=1` passes (`18 passed; 0 failed`), **0 warnings** in `window2d/*`.
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 & binaries synced.
- [x] Archived & merged `--no-ff` onto `master`, worktree cleaned up.
