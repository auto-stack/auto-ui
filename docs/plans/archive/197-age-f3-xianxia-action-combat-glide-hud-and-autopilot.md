# PLAN-197: AGE F3 Xianxia Action Combat, Wave 3 Dynamic Pose Hooks, Glide HUD & Autopilot

**Date**: 2026-12-12  
**Status**: Completed  
**Companion Plan**: `age-examples/PLAN-055`

## Checklist
- [x] `lighting_env_scene.rs`, `large_scene.rs`, `physics.rs` & `wave3.rs`: Added `dynamic_poses` (`set_node_pose` / `clear_node_poses`), `follow_target_override` (`set_follow_target`), unconditional `physics_visuals` recording in `build_interaction`, and `terrain_height_at(x, z)` sampling active Wave 3 `terrain3d` heightfields without altering `verify_wave3_gate.py` determinism or output (`58.421s`, 0 channel diff).
- [x] `age_3d_window/audio.rs`: Added Action SFX channels (`slash`, `qi_wave`, `dash`, `boss_warn`) reusing existing `hit`/`crit`/`pickup`/`damage`/`victory`/`defeat`.
- [x] `age_3d_window/action.rs` & `age-3d-window.rs`: Implemented `ActionManifest`, `ActionHudState`, third-person cultivator terrain + flying-sword glide controller, 3-hit melee combo (`LMB`), Qi Sword-Wave projectile (`RMB`/`E`), Spirit Dash dodge (`Q` with i-frames), boss Crimson Nova telegraph + minion AI, lotus heal pickup, crisp 2D `IcedSurface` Action-RPG HUD (`view_action`), `--smoke-action-autopilot`, and 3 unit tests.
- [x] Verified `cargo test --bin age-3d-window` (16/16 passed, zero warnings in `age-3d-window`), `cargo test --lib lighting_env_scene` (4/4 passed), and `--release` builds (`age-3d-window`, `age-scene-player`).
