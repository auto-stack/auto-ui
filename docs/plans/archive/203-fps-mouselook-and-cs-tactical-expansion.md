# Plan 203: Fix FPS Mouse Look (360° Yaw + ±82° Pitch) & Counter-Strike Tactical FPS Expansion

- **Status**: Completed (Archived)
- **Scope**: `crates/autographics-auto-driver` (`lighting_env_scene`, `age-3d-window`, `age_3d_window/fps.rs`)
- **Companion Plan**: `age-examples/docs/plans/archived/061-fps-cs-verticality-and-mouselook-verify.md`

## Goals
1. Fix Windows `winit` FPS mouse-look deadlock (`CursorGrabMode::Confined` + `CursorMoved` early-return + missing `DeviceEvents::Always` + no center-warp + click-to-lock gating + per-move raycast overhead) so moving the mouse smoothly rotates 360° yaw and ±82° pitch across mouse, Precision Touchpad, and RDP.
2. Add `camera_fov_override` and `camera_eye_y_offset` to `LightingEnvSession` for authentic AWP scope zoom and CS crouching without breaking Wave 2/3 parity.
3. Expand `arena_fps_bot` HUD & mechanics with Counter-Strike capabilities: 4-slot CS arsenal (`[1]` AK-47 full-auto spray + camera recoil kick, `[2]` AWP 2-stage RMB scope zoom, `[3]` Deagle sidearm, `[4]` Knife + run-speed bonus, `Q` quick-switch, `[G]` HE Frag Grenade), Crouch (`Ctrl`/`C`) + Walk (`Shift`) + dynamic crosshair inaccuracy, top-right kill feed, directional damage indicator, economy `$`, Kevlar armor, kill streaks, `[Tab]` tactical scoreboard, `[`/`]` sensitivity & `I` invert-Y, plus arrow-key look fallback.
4. Add Rust unit tests covering all new camera, mouse-look fallback, weapon, scope, crouch, grenade, and recoil mechanics.

## Verification Outcomes
- `cargo test --bin age-3d-window`: **25 passed, 0 failed**, **0 warnings** in `age-3d-window` / `fps.rs` / `lighting_env_scene`.
- `verify_f2_fps_playable.py` (with `arena_fps_bot`):
  - Stage 1 AV: `VICTORY` 3/3 rounds, 9 kills, 8 headshots, `acc=100.0%`, `yaw=86.6°`, `pitch=45.5°`, `10.42ms` (~96 FPS).
  - Stage 1 AC: `VICTORY` 3/3 rounds, 9 kills, 8 headshots, `acc=100.0%`, `yaw=86.6°`, `pitch=45.5°`, `1.07ms`.
  - Stage 2 AV: `VICTORY` 4/4 rounds, 12 kills, 9 headshots, `acc=100.0%`, `yaw=99.8°`, `pitch=45.9°`, `7.04ms` (~142 FPS).
  - Stage 3 AV: `VICTORY` 5/5 rounds, 15 kills, 11 headshots, `acc=100.0%`, `yaw=129.9°`, `pitch=58.7°`, `6.97ms` (~143 FPS).
- `verify_wave2_gate.py --controls` paired `fps-*` states (`fps-idle`, `fps-clear`, `fps-launch`, `fps-bolt`, `fps-restart`): **0 pixel / 0 channel diff** across AV vs AC vs A2R.
