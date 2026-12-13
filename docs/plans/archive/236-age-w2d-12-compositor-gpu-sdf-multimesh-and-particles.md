# PLAN-236: AGE Wave 2D-12 — 2D Compositor Graph, GPU 2D SDF, MultiMesh2D & Particle Enhancements

> **Owner**: `auto-ui` (`autographics-prototype`, `autographics-auto-driver`)  
> **Phase / Design**: Phase 3 Wave 2 (`W2D-12`), governed by `D-2D-10` and Section 5 (`W2D-12`) in [age-2d-phase3-godot-deep-parity-design.md](../design/autographics/age-2d-phase3-godot-deep-parity-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d12` (`branch: plan-236-w2d12`)  
> **Status**: `DONE`

---

## 1. Objectives

1. **2D Compositor Graph & Instanced Foliage (`compositor2d.rs`, `postfx2d.rs`, `canvas_material2d.rs`)**:
   - `CanvasLayer2d`: parallax scale/offset/follow-viewport ordering.
   - `CanvasGroup2dPass`: offscreen transparent group flattening + single alpha-modulated composite pass (no double-alpha overlap seams).
   - `BackBufferCopy2d`: live framebuffer snapshot bound into `CanvasMaterial2D` `@group(1) @binding(2)` (`screen_tex`) paired with new `CanvasMaterialPreset::ScreenRefraction` (`screen_uv`).
   - `MultiMesh2dPipeline`: GPU storage-buffer instanced quad renderer (`MAX_MULTIMESH_2D_INSTANCES = 32768`) with vertex wind sway.
2. **Jump-Flood GPU 2D SDF (`sdf2d.rs` · `D-2D-10`)**:
   - Compute Jump-Flood pass (`cs_seed` -> `cs_jfa` -> `cs_finalize`) generating an `Rgba32Float` world-space distance + normal field from `LightOccluder2D` segments.
3. **2D Lighting & GPU Particle Depth Upgrades (`lighting2d.rs`, `gpu_particles2d.rs`, `window2d.rs`)**:
   - `DirectionalLight2D` parallel shadows, `LightBlendMode::Mix`, radial/stained-glass `pattern_mode` for spotlights.
   - `GpuParticles2dSystem` flipbook UV slicing, velocity-stretched trails, sub-emitter flash boost, and `sdf_tex` compute collision bounce (`step_with_sdf`).
   - Full `window2d.rs` integration + GPU unit tests.

---

## 2. File Plan

- `crates/autographics-prototype/src/render2d/compositor2d.rs` *(NEW)*
- `crates/autographics-prototype/src/render2d/sdf2d.rs` *(NEW)*
- `crates/autographics-prototype/src/render2d/postfx2d.rs`
- `crates/autographics-prototype/src/render2d/canvas_material2d.rs`
- `crates/autographics-prototype/src/render2d/lighting2d.rs`
- `crates/autographics-prototype/src/render2d/gpu_particles2d.rs`
- `crates/autographics-prototype/src/render2d/mod.rs`
- `crates/autographics-auto-driver/src/window2d.rs`

---

## 3. Acceptance Checklist & Verification

- [x] `agp` unit tests (`cargo test --manifest-path D:\autostack\auto-ui-w2d12\crates\autographics-prototype\Cargo.toml --lib -- --test-threads=1`): **146 passed; 0 failed** (including `compositor2d` 4/4, `sdf2d` 1/1, `directional_light2d` 1/1, `light_blend_mode_mix` 1/1, `gpu_particles2d_sdf_collision` 1/1), 0 warnings in modified/new modules.
- [x] `window2d` unit tests (`cargo test --manifest-path D:\autostack\auto-ui-w2d12\crates\autographics-auto-driver\Cargo.toml --lib window2d -- --test-threads=1`): **11 passed; 0 failed** (`test_w2d12_compositor_sdf_multimesh_and_particles` verified live capture + telemetry), 0 warnings in `window2d.rs`.
- [x] `age-2d-window --release` built cleanly (`Finished release profile [optimized]`).
- [x] Plan archived to `docs/plans/archive/`, merged `--no-ff` to `master`, worktree removed.
