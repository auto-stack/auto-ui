# PLAN-238: AGE Wave 2D-14 — Multi-Region Holed NavMesh, Standard ORCA & Streaming Audio DSP

> **Owner**: `auto-ui` (`autographics-prototype`, `autographics-auto-driver`)  
> **Phase / Design**: Phase 3 Wave 4 (`W2D-14`), governed by `D-2D-12` and Section 5 (`W2D-14`) in [age-2d-phase3-godot-deep-parity-design.md](../design/autographics/age-2d-phase3-godot-deep-parity-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d14` (`branch: plan-238-w2d14`)  
> **Status**: `COMPLETED`
> **Verification Results**:
> - `agp` unit tests (`cargo test --lib -- --test-threads=1`): **159 passed; 0 failed** (0 warnings).
> - `window2d` unit tests (`cargo test --lib window2d -- --test-threads=1`): **13 passed; 0 failed** (0 warnings in `window2d.rs`).
> - `age-2d-window --release` built cleanly and synced.

---

## 1. Objectives

1. **Multi-Region Holed NavMesh & Standard ORCA (`gameplay2d/navmesh2d.rs`)**:
   - `NavPolygon2d.holes` bridge-edge stitching (`stitch_polygon_holes`) before ear-clipping triangulation + `navigation_layers` bitmask.
   - `NavigationLink2D`, `NavigationObstacle2D`, `NavigationMap2d` multi-region edge welding + RDP path simplification (`simplify_path_rdp`).
   - Upgrade `RvoCrowd2d::step` to ORCA 2D half-plane linear program (`solve_orca_velocity`) avoiding both agents and `NavigationObstacle2D`s cleanly for 20+ crossing agents.
2. **Streaming Audio DSP Effects & Continuous Spatial Handles (`audio/dsp.rs`, `audio/mod.rs`, `audio/spatial2d.rs`)**:
   - `BiquadFilter` (LowPass/HighPass/PeakingEQ), `FreeverbReverb` (4 parallel combs + 2 series allpasses), `PeakLimiter`, `AudioBusGraph` hierarchical bus routing & `max_polyphony` enforcement.
   - `SpatialStreamHandle` continuous per-frame distance/pan/doppler updates + `AudioEngine::crossfade_bgm`.
3. **`window2d.rs` Integration & GPU Tests**:
   - Wire `nav_regions`, `nav_links`, `nav_obstacles`, `continuous_audio`, `StepSpatialAudio`, `ToggleNavObstacle`, `QueryNavMapPath`, rendering & `test_w2d14_holes_navmap_orca_and_audio_dsp`.

---

## 2. File Plan

- `crates/autographics-prototype/src/audio/dsp.rs` *(NEW)*
- `crates/autographics-prototype/src/audio/{mod.rs,spatial2d.rs}`
- `crates/autographics-prototype/src/gameplay2d/navmesh2d.rs`
- `crates/autographics-auto-driver/src/window2d.rs`

---

## 3. Acceptance Checklist & Verification

- [x] `agp` unit tests (`cargo test --lib -- --test-threads=1`): all pass (`>= 159`), 0 warnings in modified/new files.
- [x] `window2d` unit tests (`cargo test --lib window2d -- --test-threads=1`): all pass (`>= 13`), 0 warnings in `window2d.rs`.
- [x] `age-2d-window --release` builds cleanly and syncs.
- [x] Plan archived to `docs/plans/archive/`, merged `--no-ff` to `master`, worktree removed.
