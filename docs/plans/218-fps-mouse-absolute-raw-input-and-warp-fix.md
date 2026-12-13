# Plan 218: Fix Mouse Look Freeze from winit `MOUSE_MOVE_ABSOLUTE` Bug & Make Cursor Fallback RDP-Safe

- **Status**: Completed (Archived)
- **Worktree**: `D:\autostack\auto-ui-plan-218` (`plan-218`)

## Scope
1. Work around `winit 0.30.13`'s Windows `MOUSE_MOVE_RELATIVE == 0` bitmask bug (where `MOUSE_MOVE_ABSOLUTE` packets in `0..65535` are emitted as `DeviceEvent::MouseMotion`) by introducing `RawMouseMode` (`Unknown` -> `RelativeConfirmed` or `AbsoluteRejected`) and `process_raw_mouse_motion`.
2. Make `process_locked_cursor_moved` non-destructive & RDP-safe: never overwrite `cursor = Some(center)` before a warp echo arrives, apply `WARP_COOLDOWN_MS`, and keep fallback active when raw motion is rejected.
3. Add comprehensive unit tests (`fps_absolute_raw_input_rejects_and_falls_back_to_cursor_moved` etc.), rebuild `age-3d-window.exe`, sync `arena-fps-bot.exe`, and verify `verify_f2_fps_playable.py`.

## Verification Outcomes
- `cargo test --target-dir D:\autostack\auto-ui\crates\autographics-auto-driver\target --manifest-path crates\autographics-auto-driver\Cargo.toml --bin age-3d-window`: **36 passed, 0 failed** (0 warnings in `age-3d-window.rs`), including `fps_locked_cursor_fallback_and_warp_suppression_work`, `fps_raw_mouse_sanitization_and_cs_scaling_work`, and `fps_absolute_raw_input_rejects_and_falls_back_to_cursor_moved`.
- `cargo build --release --bin age-3d-window`: exited 0; synced to `D:\autostack\age-examples\showcases\ai-3d-games\arena_fps_bot\arena-fps-bot.exe`.
- `python tools/verify_f2_fps_playable.py --out C:\Users\zhaop\AppData\Local\Temp\f2-mouse218-verify`: exited 0 (`PASS F2 Dust2 Tactical Strike 4-stage + Shooting Range playable verification (all >= 60 FPS)`, `avg_ms` 0.88ms–12.63ms).
