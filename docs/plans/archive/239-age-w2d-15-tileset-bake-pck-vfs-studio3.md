# PLAN-239: AGE Wave 2D-15 — AssetSource `.pck` VFS, TileSet Baking & Studio 3.0

> **Owner**: `auto-ui` (`autographics-prototype`, `autographics-auto-driver`)  
> **Phase / Design**: Phase 3 Wave 5 (`W2D-15`), governed by `D-2D-13` and Section 5 (`W2D-15`) in [age-2d-phase3-godot-deep-parity-design.md](../design/autographics/age-2d-phase3-godot-deep-parity-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d15` (`branch: plan-239-w2d15`)  
> **Status**: `COMPLETED`
> **Verification**: `agp` lib **163/163** passed (0 warnings), `window2d` **14/14** passed (0 warnings in `window2d.rs`), `studio2d` **12/12** passed (0 warnings in `studio2d/*`), `--release` `age-2d-window.exe` & `age-2d-studio.exe` built cleanly and synced.

---

## 1. Objectives

1. **P0 — Virtual File System (`assets/vfs.rs`)**:
   - `AssetSource` trait + `DirAssetSource` + `PckAssetSource` matching `AGEPCK01` format in `studio2d/packager.rs` (zero disk unpacking).
2. **P1 — TileSet v2 Baked Polygons, `TileAlternative`, `ScenesCollectionSource` & Multi-Atlas Batching (`render2d/{tileset.rs,tilemap_v2.rs}`)**:
   - Add `physics_polygons`, `nav_polygons`, `occluder_polygons`, `alternatives: Vec<TileAlternative>` to `TileDef`; `scene_collection: Vec<SceneTileDef>` to `TileSetDoc`/`TileSetV2`; `alternative_id: u16` to `TileCellV2`.
   - Implement `TileSetV2::load_from_source` / `TileMapV2::load_from_source`, `bake_physics_polygons`, `bake_nav_polygons`, `bake_occluder_polygons`, `collect_scene_instances`, and multi-atlas sprite batching + `TileAlternative` transforms.
3. **P2 — `age-2d-window --pck <file.pck>` (`window2d.rs`, `bin/age-2d-window.rs`)**:
   - `Window2dSession::load_from_source` & `Window2dSession::load_pck`, CLI `--pck` flag, baked polygon telemetry + debug overlay rendering, and GPU test `test_w2d15_pck_vfs_and_tileset_baking`.
4. **P3 — Studio 3.0 Interactive Viewport, Gizmo/Vertex/Keyframe Drag & `.scene2d.json`/`.pck` Round-Trip (`studio2d/{scene_editor.rs,session.rs,studio_ui.rs}`)**:
   - Interactive viewport pan/zoom/snap + hit-picking (`pick_node_at`), pointer drag state machine (`begin_gizmo_drag`/`update_gizmo_drag`/`end_gizmo_drag`), polygon vertex drag, keyframe drag, and `.scene2d.json` + `.pck` round-trip.

## 2. Acceptance Checklist

- [x] `agp` unit tests (`-- --test-threads=1`): all pass (`163/163`), 0 warnings.
- [x] `window2d` & `studio2d` tests (`-- --test-threads=1`): all pass (`window2d 14/14`, `studio2d 12/12`), 0 warnings in modified/new files.
- [x] `age-2d-window --release` & `age-2d-studio --release` built cleanly and synced.
- [x] Archived & merged `--no-ff` to `master`, worktree cleaned up.
