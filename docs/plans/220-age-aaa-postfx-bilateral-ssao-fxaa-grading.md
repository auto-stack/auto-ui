# Plan 220: AAA Post-Processing Stack (Bilateral Half-Res SSAO, Cinematic Grading, FXAA 3.11, Sharpen, Grain & Dither)

- **Status**: Completed (Archived)
- **Worktree**: `D:\autostack\auto-ui-plan-220` (`plan-220`)
- **Design Doc**: `docs/design/autographics/age-aaa-threejs-rendering-parity.md`
- **Conflict Isolation**: Touches ONLY `postfx.rs`, `postfx.wgsl`, `render3d/mod.rs` export, `tests/plan220_aaa_postfx.rs`, and docs (strictly avoids all files touched by `plan-219`).

## Scope
1. Add `PostFxCinematicDef` (`agx_mix`, `shadow_tint`, `highlight_tint`, `contrast`, `saturation`, `vignette`, `chromatic_aberration`, `ads_blur`, `damage_flash`, `fxaa_enabled`, `sharpen`, `film_grain`, `dither_enabled`, `time_seconds`) to `postfx.rs` & `render3d/mod.rs` with identity defaults and `PostFxCinematicDef::fps_tactical()`.
2. Upgrade `PostFxGpu` & `postfx.wgsl` with half-res 12-tap IGN-rotated SSAO (`fs_ssao`) + separable 9-tap depth-bilateral blur (`fs_ssao_blur`), ACES/AgX blending, split-tone grading, S-curve, saturation, vignette, CA, ADS peripheral blur, damage pulse, and optional `fs_composite_ldr` -> `fs_final_fxaa` (FXAA 3.11 + edge-aware sharpen + luminance film grain + anti-banding dither).
3. Add headless GPU tests in `crates/autographics-prototype/tests/plan220_aaa_postfx.rs` and verify `plan220_aaa_postfx`, `plan165_materials_postfx`, and `plan188_advanced_sim_render`.

## Verification Outcomes
- `cargo test --manifest-path crates\autographics-prototype\Cargo.toml --test plan220_aaa_postfx --test plan165_materials_postfx --test plan188_advanced_sim_render`:
  - `plan165_materials_postfx`: **5 passed, 0 failed**
  - `plan188_advanced_sim_render`: **2 passed, 0 failed**
  - `plan220_aaa_postfx`: **4 passed, 0 failed** (`v_bilateral_ssao_darkens_concave_corner_cleanly`, `v_fxaa_smooths_diagonal_edge_without_washing_flat_fill`, `v_cinematic_split_tone_vignette_and_dither_work`, `v_passthrough_and_default_cinematic_preserve_legacy_output`)
- `cargo check --target-dir D:\autostack\auto-ui\crates\autographics-auto-driver\target --manifest-path crates\autographics-auto-driver\Cargo.toml --bin age-3d-window`: exited 0.
- `git status`: zero file overlap with concurrent `plan-219`.
