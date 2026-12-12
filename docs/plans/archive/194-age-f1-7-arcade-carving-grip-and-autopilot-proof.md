# PLAN-194: AGE F1.7 Arcade Carving Grip, Keyboard Steering Tune & Autonomous 1st-Place Proof

**Date**: 2026-12-12  
**Status**: Completed & Verified  
**Companion Plan**: `age-examples/PLAN-052`

## Checklist
- [x] `physics3d/vehicle.rs`: GT-gated high-traction tire tuning, arcade carving lateral velocity alignment + speed-scaled yaw authority, aero speed cap (`49..51 m/s`), balanced downforce (`0.14`), early self-righting (`up.y < 0.85`), anti-launch clamp, and unit test `gt_arcade_carving_turns_tight_radius_at_high_speed_without_spinning`.
- [x] `age-3d-window.rs`: responsive non-twitchy keyboard steering curve, finish-line podium ranking freeze + home-straight wrap fix (`update_ranking` + `rally_finish_freezes_podium_place_against_trailing_rivals`), airtime-safe `offtrack` check, `--smoke-rally-autopilot` quantized digital-keyboard driver with physics curvature braking & bounded reverse recovery (`rally_autopilot_keys_steers_cleanly_toward_next_waypoint`).
- [x] Verified all `agp` (`6/6` + `8/8`) & `autographics-auto-driver` (`4/4` + `10/10`) tests and release build (`age-3d-window`, `age-scene-player`), plus full 3-stage 1st-place race wins (`S1=48.62s 1ST`, `S2=69.00s 1ST`, `S3=113.44s 1ST`, `0` respawns) and Wave 2 parity (`PASS Wave 2 gate: 15 paired states, max channel diff 0`).
