---
id: 231
title: "AGE W2D-8: Cross-Genre 2D Physics (One-Way, Slopes, Moving Platforms, Masks/Joints/CCD/ShapeCast) & Spatial Audio"
status: done
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-231 — AGE W2D-8 Cross-Genre 2D Physics & Spatial Audio

## Scope
1. `crates/autographics-prototype/src/physics2d/{world.rs, platformer.rs, mod.rs}`:
   - Add 32-bit `CollisionLayerMask`, `add_body_ex(..., ccd_enabled)`, `Joint2dSpec` (`Pin`, `Spring`, `Prismatic`), `step_simulation`, `raycast_masked`, `shapecast_circle`.
   - Implement `OneWayPlatform2d`, `SlopeSurface2d`, `MovingPlatform2d`, `PlatformerConfig`, and `PlatformerBody2d` (coyote time, jump buffer, drop-through, slope snapping, moving-platform carry-over) + 6+ unit tests.
2. `crates/autographics-prototype/src/audio/{spatial2d.rs, mod.rs}`:
   - Add `AudioBus`, `BusEffectPreset` (`Dry`, `CaveReverb`, `UnderwaterLowpass`), `AudioListener2d`, `AudioStreamPlayer2d`, `SpatialMixSample`, bus volume/effect controls & `play_sfx_spatial` on `AudioEngine` + 3+ tests.
3. `crates/autographics-auto-driver/src/window2d.rs`:
   - Add optional platformer & spatial audio doc fields, vector rendering for slopes/platforms, `StepPlatformer` / `TriggerSpatialAudio` actions, report metrics, and GPU test.

## Verification
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-auto-driver/Cargo.toml window2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo build --jobs 4 --bin age-2d-window --release --manifest-path crates/autographics-auto-driver/Cargo.toml`
- Zero warnings on all new/modified modules.

## Results
- `agp --lib`: 118 passed; 0 failed; 0 ignored (`physics2d::platformer`, `physics2d::world`, `audio::spatial2d` all green).
- `autographics-auto-driver --lib window2d`: 8 passed; 0 failed (including `window2d_runs_platformer_slopes_oneway_moving_and_spatial_audio`).
- `cargo build --jobs 4 --bin age-2d-window --release`: exited 0 cleanly, zero warnings in modified/new files.
