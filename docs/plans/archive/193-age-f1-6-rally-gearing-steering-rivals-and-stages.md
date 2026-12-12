# PLAN-193: AGE F1.6 Rally Gearing, Progressive Steering, Rival Colliders & Multi-Stage Switching

**Date**: 2026-12-12  
**Status**: Completed  
**Companion Plan**: `age-examples/PLAN-051`  
**Design Doc**: `docs/design/autographics/age-3d-flagship-playability-overhaul.md`

## Checklist
- [x] `physics3d/vehicle.rs`: 5-gear `arcade_gear_curve` (gated for GT/rally engines `max_engine_force >= 400.0`), higher cruise (`42.5..46.0 m/s`) & boost (`54.0 m/s`) caps, banked `road_up` alignment, straight-line yaw stability damping, and unit tests.
- [x] `lighting_env_scene/physics.rs`: extend `authored_poses_can_change` to track `"yaw" | "pitch"` and add kinematic rival collision unit test.
- [x] `age_3d_window/audio.rs`: add `drive_geared(speed, gear, rpm_norm)` 5-gear sawtooth pitch modulation.
- [x] `age-3d-window.rs`: progressive non-linear steering (`2.7/s` ramp, `|s|^1.6` curve, speed attenuation), RPM tachometer bar, per-rival lap-wrap ranking, multi-stage manifest & live `[1]/[2]/[3]` / `[N]` switching, `--stage` CLI flag, and unit tests.
- [x] Verified all unit/integration tests and release build (`age-3d-window`, `age-scene-player`).

## Verification Results
- `agp` (`physics3d::vehicle`): **5/5 passed** (`five_gear_curve_reaches_high_cruise_speed_and_boost_exceeds_it`, `straight_line_yaw_damping_stabilizes_exit`, `anti_roll_stabilizer_prevents_high_speed_flip`, `drift_boost_and_reset_vehicle_behave_deterministically`, `reverse_drive_reaches_brisk_reverse_speed`).
- `agp` (`plan176_rapier3d_physics`): **8/8 passed**.
- `autographics-auto-driver` (`lighting_env_scene`): **4/4 passed** (including `kinematic_rival_collision_emits_event_and_deflects_car`).
- `autographics-auto-driver` (`age-3d-window`): **8/8 passed** (including `rally_rival_lap_wrap_updates_ranking_fairly`, `parse_multistage_manifest_and_stage_selection`).
- Cross-repo gates (`age-examples/PLAN-051`): `verify_threejs_w2_2.py --controls` (`PASS 5.799s`), `verify_f1_rally_playable.py` (`S1=201.8fps/210.0kmh, S2=193.5fps/195.9kmh, S3=193.5fps/168.5kmh, AC=489.2fps`), `verify_wave2_gate.py --controls` (`PASS 15 paired states, max channel diff 0, 267.967s`).
