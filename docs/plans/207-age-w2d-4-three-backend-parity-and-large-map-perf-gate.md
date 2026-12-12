---
id: 207
title: "AGE 2D W2D-4: Tri-Backend AV/AC/A2R Parity & 120x120x6 60fps Performance Gate"
status: drafting
parent_design: docs/design/autographics/age-2d-enhancement-roadmap.md
sibling_plan: ../age-examples/docs/plans/065-age-w2d-4-windrest-haven-complete-edition-and-final-gate.md
---

# PLAN-207 — AGE 2D W2D-4: Tri-Backend AV/AC/A2R Parity & Large-Map 60fps Gate

## Goal
Prove zero-diff 3-backend (`AV == AC == A2R`) runtime & Cold-Load parity for 2D TileMap + `graphics_tick` callbacks, deterministic Wave 2D-1..2 GPU + simulation parity, and sustained `>= 60fps` (`<= 16.67 ms/frame` in `--release`) on a `120x120` 6-layer tilemap with 120 Y-sorted entities, 200 particles, and 16 2D point lights.

## Tasks
- **T1 (`tests/plan207_w2d_4_three_backend_and_perf_gate.rs`)**: Implement `w2d_4_av_ac_a2r_2d_tilemap_and_graphics_hook_parity` verifying 0-channel diff across AV, AC (fresh & cold reload), and A2R (fresh & cold reload).
- **T2**: Implement `w2d_4_wave2d_runtime_systems_deterministic_parity` verifying deterministic GPU + simulation SHA-256 parity across `TileMapV2`, `AutoTile`, `AutoBump`, `PhysicsWorld2d`, `Lighting2dPass`, `ParticleEmitter2d`, `AStarGrid2d`, `Container` + `CraftingBook`, and `SaveV2Payload`.
- **T3**: Implement `w2d_4_large_map_120x120x6_100_entities_lighting_60fps_gate` measuring 60 panning frames over 86,400 tile cells + 120 entities + 200 particles + 16 point lights (`rebuilt_chunks_delta == 0`, `--release` `avg_ms <= 16.67`).
- **T4 (Verify)**: Run `plan207_w2d_4_three_backend_and_perf_gate --release -- --nocapture` (3/3, 0 warnings), `studio2d` (4/4), and `window2d` (3/3).
- **T5 (Archive & Merge)**: Archive `PLAN-207`, merge `--no-ff` into `auto-ui` `master`, remove `auto-ui-plan-207`, and update `age-2d-enhancement-roadmap.md`.
