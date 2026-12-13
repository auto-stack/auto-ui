# PLAN-227: Zero-Copy `MaterialImage.rgba` (`Arc<Vec<u8>>`)

**Status**: Completed  
**Worktree**: `D:\autostack\auto-ui-plan-227` (`branch: plan-227`)

## Objective

Eliminate per-frame CPU `memcpy` churn when `EffectsScene` / `InstancedLitBatch` clones `MaterialMaps` on textured deformable/animated 3D actors (`~65 MiB/frame` copied for 55 primitives -> `~46 ms/frame` overhead) by changing `MaterialImage::rgba` from `Vec<u8>` to `Arc<Vec<u8>>`.

## Checklist

- [x] Create `auto-ui-plan-227` worktree and `PLAN-227` doc.
- [x] Switch `MaterialImage::rgba` to `Arc<Vec<u8>>` in `crates/autographics-prototype/src/render3d/lighting_env.rs`.
- [x] Add unit test verifying `Arc::ptr_eq(&img.rgba, &img.clone().rgba)`.
- [x] Run prototype & `age-3d-window` tests, archive into `docs/plans/archive/`, bump `.next-id` -> `228`, merge `--no-ff`, remove worktree, rebuild `age-3d-window.exe`.

## Verification Results

- `cargo test --manifest-path crates/autographics-prototype/Cargo.toml --test plan225_mipmaps_and_anisotropy --test plan177_particles_and_skinning --test plan221_procedural_pbr`: exit 0 (all tests including `plan227_material_image_clone_is_zero_copy_arc` passed).
- `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-3d-window`: 48/48 passed, 0 failed.
