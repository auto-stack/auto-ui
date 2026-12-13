# Plan 217: Stabilize FPS Mouse Look (CS Raw-Input Algorithm + Sensitivity Calibration)

- **Status**: Completed (Archived)
- **Worktree**: `D:\autostack\auto-ui-plan-217` (`plan-217`)

## Scope
1. Eliminate the `CursorMoved` 50ms raw-motion timeout + `SetCursorPos` feedback spin loop by separating sticky `raw_mouse_seen` (`WM_INPUT` / `DeviceEvent::MouseMotion`) from the software cursor-warp fallback.
2. Calibrate FPS/Action raw mouse scaling (`RAW_MOUSE_BASE_SCALE = 0.28`, yielding ~0.0465°/count matching CS `m_yaw 0.022 × sens 2.1`) and add per-event spike discard (`>400` counts / non-finite), flick clamping (`±180`), window focus guard, lock-in warmup grace (`40ms`), and unified `lock_pointer()` path.
3. Expand `interaction_tests` in `age-3d-window.rs`, rebuild `age-3d-window.exe`, sync `arena-fps-bot.exe`, and pass `cargo test --bin age-3d-window` + `verify_f2_fps_playable.py`.

## Verification Outcomes
- `cargo test --target-dir D:\autostack\auto-ui\crates\autographics-auto-driver\target --manifest-path crates\autographics-auto-driver\Cargo.toml --bin age-3d-window`: **35 passed, 0 failed** (0 warnings in `age-3d-window.rs`), including `fps_locked_cursor_fallback_and_warp_suppression_work` and `fps_raw_mouse_sanitization_and_cs_scaling_work`.
- `cargo build --release --bin age-3d-window`: exited 0; synced to `D:\autostack\age-examples\showcases\ai-3d-games\arena_fps_bot\arena-fps-bot.exe`.
- `python tools/verify_f2_fps_playable.py --out C:\Users\zhaop\AppData\Local\Temp\f2-mouse-verify`: exited 0 (`PASS F2 Dust2 Tactical Strike 4-stage + Shooting Range playable verification (all >= 60 FPS)`, `avg_ms` 0.88ms–10.37ms).
