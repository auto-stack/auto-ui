# Plan 209: AGE CS Tactical FPS Engine & Mechanics

- **Status**: Completed (Archived)
- **Worktree**: `D:\autostack\auto-ui-plan-209` (`plan-209`)
- **Paired Plan**: `age-examples` `PLAN-068`
- **Design Doc**: `docs/design/autographics/age-cs-tactical-fps-architecture.md`

## Scope
1. Add non-invasive camera & view-space extensions to `autographics-prototype` (`InstancedLitBatch::set_view_space`) and `autographics-auto-driver` (`LightingEnvSession` setters, `apply_view_space_pose_map`, `apply_fps_tactical_camera`, `character_grounded`).
2. Extend `audio.rs` with `grenade`, `knife`, and `drop_weapon` SFX hooks.
3. Expand `age_3d_window/fps.rs`, `age-3d-window.rs`, and `fps_autopilot_step` with full CS mechanics:
   - Crouch-jump, 180° snap-turn (`X`), wall-hug cover (`F`), left/right corner peek (`Q`/`E`), 1P/3P toggle (`V`), ADS iron-sight & 2-stage AWP scope (`RMB`), animated reload (`R`), drop (`G`) & pickup/auto-pickup (`F`), visible 3D HE grenade bounces (`5`/`H`), 3P CT Police & 1P PBR viewmodel posing, and Shooting Range static/dynamic targets (`practice_range`).
4. Verify zero regressions in Wave 2 parity defaults and pass all Rust unit tests with 0 warnings.

## Verification Outcomes
- `cargo test --target-dir D:\autostack\auto-ui\crates\autographics-auto-driver\target --manifest-path crates\autographics-auto-driver\Cargo.toml --bin age-3d-window`: **33 passed, 0 failed**, 0 warnings in `age-3d-window`/`fps.rs`/`audio.rs`.
- `cargo test ... --lib lighting_env_scene`: **4 passed, 0 failed**.
- `cargo build --release --bin age-3d-window --bin age-scene-player`: exited 0.
- Wave 2 parity (`verify_wave2_gate.py --controls`): all `raycast-pick`, `vehicle-drive`, `skin-blend`, `fps-*`, `rally-*`, and `negative/*` cases passed; `regressions/verify_wave1_gate` only stopped in `verify_threejs_w1_1.py` due to pre-existing unrelated `2d: example.json missing`.
