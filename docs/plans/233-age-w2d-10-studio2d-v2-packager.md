---
id: 233
title: "AGE W2D-10: age-2d-studio 2.0 (SceneEditor2D, Gizmos, DebugOverlay, FrameProfiler2D, PckPackager) & Roadmap Delivery"
status: in_progress
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-233 — AGE W2D-10 `age-2d-studio` 2.0, Packager & Roadmap Sign-Off

## Scope
1. `crates/autographics-auto-driver/src/studio2d/scene_editor.rs`:
   - `Gizmo2dMode` (`Translate`, `Rotate`, `Scale`), `SceneEditor2d` wrapping `SceneTree2D` + `AnimationPlayer2D` + `SignalBus2D` with selection, undo/redo transform commands, inspector property editing (`visible`, `z_index`, `modulate`, `transform`), signal binding edits, and animation track keyframe editing.
2. `crates/autographics-auto-driver/src/studio2d/debug_profiler.rs`:
   - `DebugOverlayFlags` (colliders, navmesh, light_bounds, gizmos), `DebugOverlay2d` rendering vector debug overlays & selected gizmo axes to RGBA PNG, and `FrameProfiler2d` tracking frame/draw/pass timings and exporting profiler JSON summaries.
3. `crates/autographics-auto-driver/src/studio2d/packager.rs`:
   - `ExportPlatform` (`DesktopWin64`, `WebWasm`), `PckEntry`, `ExportManifest`, `PckPackager::pack_dir` (`AGEPCK01` header + deterministic sorted entries + SHA-256 verification) and `verify_pck`.
4. `crates/autographics-auto-driver/src/studio2d/{mod.rs, session.rs, studio_ui.rs}`:
   - Export new modules, wire W2D-10 actions/metrics/tabs (`Scene2d`, `Profiler`), add 6+ unit tests.
5. `docs/design/autographics/age-2d-godot-parity-roadmap.md`:
   - Append Phase-2 completion ledger marking W2D-5 through W2D-10 complete with Plan IDs and verified artifacts.
