# PLAN-247: Phase 5 P1 (`W2D-22`) — `age-2d-studio` 4.0 Four-Pane Docked IDE & Viewport Editors

> **Owner**: `auto-ui` (`crates/autographics-auto-driver/src/studio2d`)  
> **Phase / Design**: Phase 5 P1 (`W2D-22`), governed by [age-2d-phase5-p1-batching-studio4-design.md](../design/autographics/age-2d-phase5-p1-batching-studio4-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d22` (`branch: plan-247-w2d22`)  
> **Status**: `COMPLETED`

---

## 1. Objectives

1. **Viewport Editors, Timeline & Live Debugger (`studio2d/viewport_editors.rs`)**:
   - `PolygonLayerKind` (`Collision`, `NavMesh`, `Occluder`), `EditablePolygon2d`, `EditablePath2d` (`Curve2DPoint` + Bezier handles), `TimelineTrack2d`, `TimelineEditor2d`, and `LiveDebuggerState` (`script_exports` + debug layer flags + batch/chunk metrics) with unit tests.
2. **Four-Pane Docked IDE Chrome (`studio2d/studio_ui.rs`)**:
   - Refactor `Studio2dUi::view()` into full-window Top Toolbar + Left Dock (SceneTree + TileSet) / Transparent Center Viewport Slot / Right Dock (Inspector + `@export` controls + Live Debugger) / Bottom Dock (Animation Timeline + Profiler).
   - Add `EditPolygon` & `EditPath2d` tools (`Poly[P]`, `Path[C]`) and Studio 4.0 `StudioUiMsg` actions.
3. **Dock-Aware Workbench Compositor & Visual Overlays (`studio2d/workbench.rs`)**:
   - Replace single top-chrome split with `DockRects { top_h, bottom_h, left_w, right_w }`, `StudioSplitBlit` UV rect (`[u0, v0, u1, v1]`) + crisp viewport frame border, dock-aware pointer hit routing, and interactive rendering for Collision/NavMesh/Occluder polygons + vertices + curved `Path2d` handles + Gizmos.
4. **Session Wiring & GPU Gate (`studio2d/session.rs`, `studio2d/mod.rs`)**:
   - Add `Studio2dAction` ops (`AddPolygon`, `MovePolygonVertex`, `AddPath2d`, `MovePathPoint`, `AddTimelineKeyframe`, `ScrubTimeline`, `SetInspectorExport`, `SetLiveDebugger`, `CaptureWorkbench`), report fields, and GPU integration test `studio4_four_pane_ide_polygon_path_timeline_and_inspector`.

## 2. Acceptance Checklist

- [x] `cargo test -p autographics-auto-driver --lib studio2d -- --test-threads=1` passes (`17 passed; 0 failed`), **0 warnings** in `studio2d/*`.
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 & binaries synced (`d:\autostack\auto-ui\crates\autographics-auto-driver\target\release\age-2d-{window,studio}.exe`).
- [x] Archived & merged `--no-ff` onto `master`, worktree cleaned up.
