# PLAN-230: Stage 1 Rendering Upgrade — `aoMap` + World Triplanar PBR + Vogel Soft Shadows + Viewmodel `view_vp`

## Status
- State: `done`
- Repo: `D:\autostack\auto-ui`
- Branch / Worktree: `plan-230` (`D:\autostack\auto-ui-plan-230`)

## Scope
1. **`autographics-prototype` (`lighting_env.rs`, `lighting_env.wgsl`)**:
   - `MaterialMaps::ao_in_roughness_r` (`flags |= 1024`) + ORM.r `aoMap` sampling and Frostbite specular occlusion (`spec_ao`).
   - `InstancedLitItem::uv_scale` and `triplanar_scale` (`INSTANCE_LIT_STRIDE_BYTES = 128`, `uv_params: vec4<f32>`), uniformity-safe top-level `dpdx`/`dpdy` + `textureSampleGrad` World-Space Triplanar PBR + Toksvig normal AA.
   - 16-tap IGN-rotated Vogel-disk soft PCF in `sample_directional_shadow` with tighter contact offset (`0.015 + 0.045 * slope_factor`).
   - `LightingEnvFrame::view_vp: Option<Mat4>` (`UNIFORM_BYTES = 1808`) so `view_space` viewmodels project with dedicated `54°` FOV without distorting weapon proportions.
2. **`autographics-auto-driver` (`textured_models.rs`, `effects.rs`, `lighting_env_scene.rs`, `wave2.rs`, `wave3.rs`, `fps.rs`)**:
   - Auto-enable `ao_in_roughness_r` on glTF materials with `occlusionTexture` + MR/ORM textures and `primitive3d` `*orm*` paths.
   - Detect large world `primitive3d` batches (`>= 2.2m`, non-crate/target/decal) as `triplanar_eligible` and drive `primitive_triplanar_scale(0.36)`.
   - Wire `camera_view_fov_override(Some(54.0 - ads_blend * 8.0))` in FPS AAA overrides.

## Verification Checklist
- [x] `plan230_stage1_aomap_triplanar_viewfov` (4/4 pass) & `plan225_mipmaps_and_anisotropy` (3/3 pass) on real GPU with zero WGSL/naga validation errors.
- [x] `cargo test --bin age-3d-window` passes cleanly (`54 passed; 0 failed`, 0 new warnings).
- [x] Plan archived & merged to `master`, worktree removed.
