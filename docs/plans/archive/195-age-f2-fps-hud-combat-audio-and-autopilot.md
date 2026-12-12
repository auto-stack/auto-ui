# PLAN-195: AGE F2 FPS Runtime, Viewmodel/Audio Channels, 2D Combat HUD & Autopilot

**Date**: 2026-12-12  
**Status**: Completed  
**Companion Plan**: `age-examples/PLAN-053`

## Checklist
- [x] `lighting_env_scene/physics.rs`: Agile character run/sprint speed scaling via `input.boost` (`4.0 -> 8.5 m/s` while preserving `4.0 m/s` when `boost == 0.0`).
- [x] `age_3d_window/audio.rs`: Extended multi-channel FPS audio (`hit`, `crit`, `reload`, `damage`, `pickup`, `enemy_fire`, `victory`, `defeat`).
- [x] `age_3d_window/fps.rs` & `age-3d-window.rs`: `FpsManifest`, `GameHudKind::Fps`, dual weapons (`PULSE-X7` + `RAIL-9`), headshot crit detection, wave progression, bot LOS return fire, HP/shield/pickups, 2D `IcedSurface` FPS HUD (`view_fps`), `--smoke-fps-autopilot`, and 3 unit tests.
- [x] Verified `agp --lib physics3d` (6/6 pass), `autographics-auto-driver --lib lighting_env_scene`, `age-3d-window` tests (13/13 pass, zero warnings), and release `age-3d-window` + `age-scene-player` builds.
