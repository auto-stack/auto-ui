# Plan 206: Xianxia OTS 3D Action RPG — Phase 1 (Over-the-Shoulder Camera, Sword Flight & Omnidirectional Aerial Combat)

- **Status**: Completed (Archived)
- **Design Doc**: [age-xianxia-ots-action-rpg-architecture.md](../../docs/design/autographics/age-xianxia-ots-action-rpg-architecture.md)
- **Scope**: `crates/autographics-auto-driver` (`lighting_env_scene`, `age-3d-window`, `age_3d_window/action.rs`)
- **Companion Plan**: `age-examples/docs/plans/archived/064-xianxia-phase1-ots-aerial-verify.md`

## Goals
1. Add non-breaking OTS spring-arm camera overrides (`camera_ots_offset`, `camera_distance_override`, `camera_terrain_clearance`, plus reuse of `camera_fov_override`) to `LightingEnvSession` and `wave3.rs`.
2. Upgrade Action mode in `age-3d-window.rs` to true OTS mouse-look (pointer lock + dual-path `MouseMotion`/`CursorMoved` center-warp fallback, RMB OTS spell aim zoom, MMB/Tab 3D target lock-on, `F` sword flight, `1/2/3` spell select, `Q` perfect dodge, arrow-key look backup, `[`/`]` sensitivity, `I` invert-Y).
3. Upgrade `action.rs` from planar XZ combat to 3D aerial & ground Xianxia combat: double jump + 3D Sword Flight (`W/S` moves along 3D camera forward, `Space` ascend, `Ctrl/C` descend), 3 omnidirectional 3D spells fired along crosshair ray (`QiBolt`, `HomingBarrage`, `SkybreakerLance` that knocks flyers down), 3D aerial melee sphere & lunge, perfect dodge hitstop/reward, and true 3D leaping/flying enemy + Boss Phase 2 aerial ascension AI.
4. Upgrade Action HUD, telemetry (`yaw_span`, `pitch_span`, `peak_altitude`, `flight_frames`, `spells_cast`, `lockon_frames`, `aerial_hits`), autopilot, and unit tests.

## Verification Outcomes
- `cargo test --bin age-3d-window`: **27 passed, 0 failed**, **0 warnings** in `age-3d-window` / `action.rs` / `lighting_env_scene`.
- `verify_f3_xianxia_playable.py`:
  - `combat_stage1`: kills=3, `yaw=197.1°`, `pitch=107.8°`, `alt=12.1m`, `1.09ms`
  - `Stage 1 AV PASS`: `Emerald Cloud Peaks`, 4 kills, `yaw=576.9°`, `pitch=107.8°`, `alt=12.1m`, 5 spells, 17 air hits, `0.42ms`
  - `Stage 1 AC PASS`: `Emerald Cloud Peaks`, 4 kills, `yaw=576.9°`, `pitch=107.8°`, `alt=12.1m`, 5 spells, 17 air hits, `0.34ms`
  - `Stage 2 AV PASS`: `Jade Lotus Temple`, 4 kills, `yaw=439.9°`, `pitch=90.3°`, `alt=12.7m`, 7 spells, 33 air hits, `0.26ms`
  - `Stage 3 AV PASS`: `Celestial Demon Spire`, 4 kills, `yaw=445.9°`, `pitch=85.7°`, `alt=12.6m`, 8 spells, 38 air hits, `0.29ms`
