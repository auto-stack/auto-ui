# PLAN-244: Phase 5 P0 (`W2D-19`) — Resolution-Independent 2D Game UI Layout & Theme Engine

> **Owner**: `auto-ui` (`crates/autographics-prototype/src/gameplay2d` + `crates/autographics-auto-driver/src/window2d`)  
> **Phase / Design**: Phase 5 P0 (`W2D-19`), governed by [age-2d-phase5-p0-scripting-ui-design.md](../design/autographics/age-2d-phase5-p0-scripting-ui-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d19` (`branch: plan-244-w2d19`)  
> **Status**: `COMPLETED`

---

## 1. Objectives

1. **Create `agp::gameplay2d::ui_layout` (`crates/autographics-prototype/src/gameplay2d/ui_layout.rs`)**:
   - `AnchorPreset`, `SizeFlags2d`, `FocusMode2d`, `TextAlign2d`, `StyleBox2d`, `UiTheme2d` (`cozy_wood`, `dark_slate`).
   - `ControlKind2d` (`Panel`, `MarginContainer`, `VBoxContainer`, `HBoxContainer`, `GridContainer`, `Label`, `Button`, `ProgressBar`, `Spacer`), `ControlNode2d`, `UiRect2d`, `UiTextDraw`, `UiLayoutResult`, `UiTree2d`.
   - Godot-equivalent anchor/offset expansion, `ExpandFill` space distribution, spatial 2D focus routing (`move_focus`), mouse hit-testing (`hit_test`, `click_at`), runtime mutations (`set_text`, `set_visible`, `set_progress`), and `build_draw_list` emission (`>= 7` unit tests).
2. **Integrate `UiTree2d` into `Window2dSession` (`window2d/{schema,mod,script,render,tests}.rs`)**:
   - Load inline `doc.ui_tree` or `doc.ui_tree_file` via `AssetSource` (works seamlessly inside `.pck`).
   - Handle `UiFocusMove`, `UiConfirm`, `UiClick`, `UiSetText`, `UiSetProgress`, `UiSetVisible`, and `SetViewport` actions in `run_script`.
   - Render `UiTree2d` overlays post-PostFX using `Vector2dPipeline` + `DynamicTextRenderer` + add GPU multi-resolution test (`1280x720` & `800x480`).

## 2. Acceptance Checklist

- [x] `cargo test -p agp --lib -- --test-threads=1` passes (`176 passed; 0 failed`), **0 warnings** in `agp`.
- [x] `cargo test -p autographics-auto-driver --lib window2d -- --test-threads=1` passes (`16 passed; 0 failed`), **0 warnings** in modified `window2d/*` modules.
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 & binaries synced.
- [x] Archived & merged `--no-ff` onto `master`, worktree cleaned up.
