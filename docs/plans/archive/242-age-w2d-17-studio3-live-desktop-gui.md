# PLAN-242: Phase 4B (`W2D-17`) — `age-2d-studio` 3.0 Live Interactive Desktop GUI

> **Owner**: `auto-ui` (`crates/autographics-auto-driver`)  
> **Phase / Design**: Phase 4B (`W2D-17`), governed by [age-2d-phase4-scripting-studio-shipping-design.md](../design/autographics/age-2d-phase4-scripting-studio-shipping-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d17` (`branch: plan-242-w2d17`)  
> **Status**: `COMPLETED`

---

## 1. Objectives

1. **Upgrade `Studio2dUi` (`studio2d/studio_ui.rs`)**:
   - Add `StudioToolMode` (`SelectGizmo`, `PaintTile`, `EraseTile`), tool/gizmo/tile/zoom/node/export messages, and compact 2-row top workbench chrome (`150 px`).
2. **Add Project Loading & Workbench Actions (`studio2d/session.rs`)**:
   - `Studio2dSession::open_project(&mut self)` (loads `project.json` / `map.json` / `tileset.json` / `scene2d` + populates initial Scene2D nodes & baked debug shapes) and `apply_ui_msg(&mut self, StudioUiMsg)`.
   - Headless/workbench replay actions (`OpenProject`, `CaptureWorkbench`, `WorkbenchClick`, `WorkbenchDrag`, `WorkbenchWheel`, `WorkbenchTool`) + `workbench_captures` report field.
3. **Create Live Interactive Compositor & Desktop Window (`studio2d/workbench.rs`, `bin/age-2d-studio.rs`)**:
   - `Studio2dWorkbench` compositing live `IcedSurface` top chrome (`0..150`) and interactive `wgpu` `TileMapV2` + `Vector2dPipeline` (grid, baked physics, node diamonds, RGB Gizmo handles) viewport (`150..H`), with shared mouse/wheel/keyboard handlers.
   - Upgrade `age-2d-studio` binary to support `--window` (or `--project <dir>` without `--script`) launching a real `winit + wgpu + Iced` desktop editor window while keeping `--script` headless CI intact.

## 2. Acceptance Checklist

- [x] `studio2d` tests (`-- --test-threads=1`): **13/13 passed**, 0 warnings in `studio2d/*`.
- [x] `window2d` tests (`-- --test-threads=1`): **15/15 passed**, 0 warnings in modified files.
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 cleanly and synced to `crates/autographics-auto-driver/target/release/`.
- [x] Archived & merged `--no-ff` to `master`, worktree cleaned up.
