# PLAN-200: AGE F5 Splat Museum Hybrid 3DGS Inspector HUD, Walk & Autopilot

**Date**: 2026-12-12  
**Status**: Completed  
**Companion Plan**: `age-examples/PLAN-058`

## Checklist
- [x] `lighting_env_scene/gaussian_splat.rs` & `lighting_env_scene.rs`: Added `set_params` / `set_splat_params` and `splat_count` helpers exposing live runtime control over `splat_scale`, `opacity_scale`, `sort_mode`, `depth_test`, and splat budget metrics on active `Wave3` / `GaussianSplat` sessions.
- [x] `age_3d_window/museum.rs` & `age-3d-window.rs`: Implemented `ExhibitSpec`, `MuseumManifest`, `MuseumHudState` (`WASD` walk + `[1-3]` exhibit focus glide + `[Space/LMB]` plaque stamp + `[Z/X]` scale + `[C/V]` opacity + `[M]` GPU/None sort + `[G]` depth test + `[T]` Twilight Vault mood + `[F1-F3]` gallery switch), floating emissive beacon pose tracking, 2D `IcedSurface` Curator Tour & 3DGS Inspector HUD (`view_museum`), `--smoke-museum-autopilot`, and 3 unit tests.
- [x] Verified `cargo test --bin age-3d-window` (22/22 passed, zero warnings in `age-3d-window`), `cargo test --lib lighting_env_scene` (4/4 passed), and `--release` builds (`age-3d-window`, `age-scene-player`).
