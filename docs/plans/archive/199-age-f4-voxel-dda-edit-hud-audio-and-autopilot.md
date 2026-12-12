# PLAN-199: AGE F4 Voxel DDA Raycast Edit, Greedy Remesh, Night Lighting, HUD & Autopilot

**Date**: 2026-12-12  
**Status**: Completed  
**Companion Plan**: `age-examples/PLAN-057`

## Checklist
- [x] `lighting_env_scene/large_scene.rs`: Added `raycast_voxel`, `set_voxel`, `voxel_stats`, and `voxel_spec` helpers exposing live DDA raycasting + greedy dirty remesh + updated `mesh_key` re-upload.
- [x] `lighting_env_scene.rs` & `wave3.rs`: Added `night_factor` (`set_night_factor`) + `Wave3State::apply_night_mood` preserving base lighting energies while dimming day sky/sun and boosting clustered lanterns dynamically in `step_wave3`, plus `raycast_voxel` / `set_voxel` / `voxel_stats` / `voxel_spec` session forwarders.
- [x] `age_3d_window/audio.rs`: Added optional `mine`, `place`, and `slot` SFX channels (`play_mine`, `play_place`, `play_slot`).
- [x] `age_3d_window/voxel.rs` & `age-3d-window.rs`: Implemented `VoxelManifest`, `VoxelHudState`, focus-pan + DDA raycast cursor, LMB mining, RMB/`F` adjacent block placing (5 material slots: Grass/Stone/Timber/Crystal/Lantern), `[T]` Day/Night toggle, 2D `IcedSurface` Voxel Quest + Greedy Mesh telemetry HUD (`view_voxel`), `--smoke-voxel-autopilot`, and 3 unit tests.
- [x] Verified `cargo test --bin age-3d-window` (19/19 passed, zero warnings in `age-3d-window`), `cargo test --lib lighting_env_scene` (4/4 passed), and `--release` builds (`age-3d-window`, `age-scene-player`).
