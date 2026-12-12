# PLAN-208: Xianxia Training Sanctuary — Neutral Creatures & Practice Targets

- **Status**: Complete (Verified)
- **Worktree**: `D:\autostack\auto-ui-plan-208` (`plan-208`)
- **Paired Plan**: `age-examples` `PLAN-066`

## Scope
1. Extend `ActionManifest`, `ActionHudState`, `action_autopilot_step`, HUD, and tests in `crates/autographics-auto-driver/src/bin/age_3d_window/action.rs` to support `sandbox_mode`, wandering `NeutralCreature`s, and destructible/respawning ground + airborne `PracticeTarget`s with `LockTarget::{Enemy, Target}` lock-on and recoil animation.
2. Add `[F4]` stage switch, `[N]` stage advance from sandbox mode, and smoke telemetry (`action_sandbox_mode`, `action_target_hits`, `action_neutral_distance`) in `crates/autographics-auto-driver/src/bin/age-3d-window.rs`.
3. Verify `cargo test --bin age-3d-window` (all tests pass, 0 warnings) and `verify_f3_xianxia_playable.py` across Default Sanctuary AV/AC + 3 combat stages.
