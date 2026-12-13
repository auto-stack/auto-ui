---
id: 228
title: "AGE W2D-7: CanvasMaterial2D (WGSL), PostFx2dPass, Vector/Parallax/NinePatch Primitives & GPUParticles2D"
status: done
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-228 — AGE W2D-7 Custom WGSL 2D Shaders, PostFX, Primitives & GPU Compute Particles

## Scope
1. `crates/autographics-prototype/src/render2d/canvas_material2d.rs`:
   - `CanvasMaterialPreset` (`Dissolve`, `OutlineGlow`, `WaterRipple`, `HologramShimmer`), `CanvasMaterialSource` (`Preset` | `CustomWgsl`), `CanvasMaterialCmd`, `CanvasMaterial2D` (template WGSL injector + `wgpu` validation error capture returning `RendererError::BadShader` + 4 GPU unit tests).
2. `crates/autographics-prototype/src/render2d/postfx2d.rs`:
   - `SubViewport2d`, `WaterReflectionRegion`, `PostFx2dConfig`, `PostFx2dPass` (offscreen scene capture, bright extract, separable 9-tap Gaussian bloom, mirrored ripple water reflection, vignette & color grading + 3 GPU unit tests).
3. `crates/autographics-prototype/src/render2d/primitives2d.rs`:
   - `ParallaxLayer2d` / `Parallax2d`, `NinePatchRect`, `Line2d`, `Polygon2d`, `Trail2d`, `ear_clip_triangulate`, `Vector2dPipeline` (+ 5 CPU/GPU unit tests).
4. `crates/autographics-prototype/src/render2d/gpu_particles2d.rs`:
   - `GpuParticlePreset` (`SpringPetals`, `SummerFireflies`, `AutumnLeaves`, `WinterSnow`, `ArcaneSparks`), `GpuParticles2dConfig`, `GpuParticles2dSystem` (WGSL compute simulation up to 16,384 particles + instanced quad alpha/additive renderer + 3 unit tests).
5. `crates/autographics-auto-driver/src/window2d.rs`:
   - Integrate `CanvasMaterial2D`, `PostFx2dPass`, `ParallaxLayer2d`, `NinePatchRect`, `Line2d`/`Polygon2d`/`Trail2d`, and `GpuParticles2dSystem` into `age.game2d/2`, add report fields, actions, and GPU test.

## Verification
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-auto-driver/Cargo.toml window2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo build --bin age-2d-window --release --manifest-path crates/autographics-auto-driver/Cargo.toml`
- Zero warnings on all new/modified modules.

## Results
- `agp` (`--lib`): 111 passed, 0 failed (28 in `render2d::`, including 15 new W2D-7 tests).
- `autographics-auto-driver` (`--lib window2d`): 7 passed, 0 failed.
- `age-2d-window --release`: clean build, 0 warnings in `canvas_material2d.rs`, `postfx2d.rs`, `primitives2d.rs`, `gpu_particles2d.rs`, `render2d/mod.rs`, and `window2d.rs`.
