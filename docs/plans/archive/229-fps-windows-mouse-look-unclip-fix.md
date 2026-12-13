# PLAN-229: Fix Windows FPS Mouse Look Freeze (`winit` 1x1 `ClipCursor` Trap)

## Status
- State: `done`
- Repo: `D:\autostack\auto-ui`
- Branch / Worktree: `plan-229` (`D:\autostack\auto-ui-plan-229`)

## Root Cause
1. In `winit-0.30.13` (`src/platform_impl/windows/window_state.rs:487-516`), both `CursorGrabMode::Locked` and `CursorGrabMode::Confined` + `set_cursor_visible(false)` apply Win32 `ClipCursor` with a 1x1 pixel rectangle, stopping `WM_MOUSEMOVE` / `WindowEvent::CursorMoved` completely.
2. Meanwhile, `winit-0.30.13` (`src/platform_impl/windows/event_loop.rs:2569`) emits `DeviceEvent::MouseMotion` with `0..65535` absolute coordinates under RDP/ToDesk/Sunlogin/Parsec/VMs/virtual mice because `MOUSE_MOVE_RELATIVE == 0`.
3. Under `PLAN-218`, `lock_pointer()` immediately entered `CursorGrabMode::Locked`. When raw motion was rejected as `AbsoluteRejected` or absent (touchpad/`WM_MOUSEMOVE`-only), `CursorGrabMode::Locked` kept the 1x1 `ClipCursor` active and suppressed all `CursorMoved` events — freezing the camera.
4. Additionally, calling `set_cursor_grab(Locked)` before `set_cursor_position(center)` trapped the 1x1 clip rect off-center, and `FALLBACK_WARP_MATCH_SQ = 16.0` was too tight for vertical recenter warps.

## Implementation Scope
- Update `crates/autographics-auto-driver/src/bin/age-3d-window.rs`:
  - Only engage `CursorGrabMode::Locked` when `raw_mouse_mode == RawMouseMode::RelativeConfirmed`, using `CursorGrabMode::None` + `set_cursor_visible(false)` otherwise so `CursorMoved` + recenter warps run without `ClipCursor`.
  - Add `raw_relative_streak` on `WindowHost` and `last_raw_motion_at` on `WindowInteraction` to prevent double-counting while confirming relative raw input and to recover cleanly on `AbsoluteRejected`, `CursorLeft`, and `release_pointer`.
  - Always center the cursor before `set_cursor_grab(CursorGrabMode::Locked)`.
  - Loosen warp-landing absorption (`FALLBACK_WARP_MATCH_SQ = 144.0`, `FALLBACK_WARP_NEAR_RADIUS = 32.0`, `FALLBACK_WARP_JUMP_MIN = 100.0`, `FALLBACK_WARP_EXPIRE_MS = 120`) and add `AGE_DEBUG_MOUSE` diagnostic logging.
  - Expand `interaction_tests` to cover grab mode selection, streak confirmation, double-count suppression, vertical warp landing absorption, and warp expiry.

## Verification Checklist
- [x] `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-3d-window` passes (`53 passed; 0 failed`, 0.03s).
- [ ] Release `age-3d-window.exe` rebuilt and copied to `D:\autostack\age-examples\showcases\ai-3d-games\arena_fps_bot\arena-fps-bot.exe`.
- [ ] `verify_f2_fps_playable.py` passes all 4 stages at >= 60 FPS.
