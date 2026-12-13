# Plan 221: GPU Procedural PBR Material Baker (`procedural_pbr.rs` + `procedural_pbr.wgsl`)

- **Status**: Completed (Archived)
- **Worktree**: `D:\autostack\auto-ui-plan-221` (`plan-221`)
- **Design Doc**: `docs/design/autographics/age-aaa-threejs-rendering-parity.md`

## Scope
1. Create `crates/autographics-prototype/src/render3d/procedural_pbr.wgsl` with seamless periodic noise (`hash2`, `vnoise_tile`, `fbm_tile`, `voronoi_tile`), Pass 1 (`fs_bake_surface` 3-attachment MRT generating sRGB Albedo, ORM `[AO, Roughness, Metallic]`, and Height for 10 Dust2/CS/Saltline industrial presets), and Pass 2 (`fs_height_to_normal` 3×3 Sobel normal generation).
2. Create `crates/autographics-prototype/src/render3d/procedural_pbr.rs` (`ProceduralMaterialPreset`, `ProceduralPbrSpec`, `ProceduralPbrBaker::bake` / `bake_with_ao`) and export in `render3d/mod.rs`.
3. Add headless GPU tests in `crates/autographics-prototype/tests/plan221_procedural_pbr.rs` covering all 10 presets, tiling continuity, deterministic SHA-256 baking, and `LightingEnvFrame` rendering.

## Verification Outcomes
- `cargo test --target-dir D:\autostack\auto-ui\crates\autographics-prototype\target --manifest-path crates\autographics-prototype\Cargo.toml --test plan221_procedural_pbr`: **3 passed, 0 failed**, 0 compiler warnings (`v_all_presets_bake_valid_pbr_maps_and_seam_continuity`, `v_baker_is_deterministic_and_renders_with_lighting_env`, `v_spec_validation_rejects_invalid_sizes_and_nonfinite`).
