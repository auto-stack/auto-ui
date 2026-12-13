# Plan 222: True Cubemap PMREM IBL & Split-Sum BRDF LUT (`ibl.rs` + `pmrem.wgsl`)

- **Status**: Completed (Archived)
- **Worktree**: `D:\autostack\auto-ui-plan-222` (`plan-222`)
- **Design Doc**: `docs/design/autographics/age-aaa-threejs-rendering-parity.md`

## Scope
1. Create `crates/autographics-prototype/src/render3d/pmrem.wgsl` implementing:
   - `fs_brdf_lut`: 256×256 Karis/Epic Split-Sum GGX BRDF integration LUT (`Rgba16Float`, 64 Hammersley samples).
   - `fs_env_face`: 6-face HDR sky/room/studio dome radiance synthesis (`Room`, `Sky` with crisp HDR solar disk + Mie horizon glow, `Studio` 3-point softbox dome).
   - `fs_prefilter_face`: 5-mip GGX importance-sampled specular prefiltering across cubemap faces (`textureSampleLevel`).
   - `fs_irradiance_face`: 6-face cosine-weighted hemisphere diffuse irradiance convolution.
2. Create `crates/autographics-prototype/src/render3d/ibl.rs` (`IblBakeSpec`, `IblEnvironment`, `IblGpu`, pure-Rust `f16_to_f32` + `readback_rgba16f`) and export in `render3d/mod.rs`.
3. Add headless GPU tests in `crates/autographics-prototype/tests/plan222_pmrem_ibl.rs`, verify all tests across `plan220`, `plan221`, `plan222`, and `cargo check --bin age-3d-window`.

## Verification Outcomes
- `cargo test --target-dir D:\autostack\auto-ui\crates\autographics-prototype\target --manifest-path crates\autographics-prototype\Cargo.toml --test plan222_pmrem_ibl --test plan221_procedural_pbr --test plan220_aaa_postfx`:
  - `plan220_aaa_postfx`: **4 passed, 0 failed**
  - `plan221_procedural_pbr`: **3 passed, 0 failed**
  - `plan222_pmrem_ibl`: **3 passed, 0 failed** (`v_brdf_lut_energy_conservation_and_grazing_fresnel`, `v_pmrem_sky_cubemap_roughness_progression_and_irradiance`, `v_ibl_spec_validation_rejects_invalid_inputs`)
- 0 compiler warnings in `procedural_pbr.rs`, `ibl.rs`, `postfx.rs`, `plan221_procedural_pbr.rs`, `plan222_pmrem_ibl.rs`.
- `cargo check --target-dir D:\autostack\auto-ui\crates\autographics-auto-driver\target --manifest-path crates\autographics-auto-driver\Cargo.toml --bin age-3d-window`: exited 0.
