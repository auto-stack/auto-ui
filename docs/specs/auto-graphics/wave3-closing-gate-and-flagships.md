# AGE Wave 3 Closing Gate & Flagships Spec (`PLAN-190` / `PLAN-048`)

- **Upstream Plans**: `auto-ui/PLAN-190`, `age-examples/PLAN-048`
- **Capability Super-Set (`WAVE3_CAPABILITIES`)**: Wave 1 + Wave 2 (`age3d.rapier-physics.v1`, `age3d.particles-skinning.v1`) + Wave 3 (`age3d.large-scene-perf.v1`, `age3d.compute-custom-wgsl.v1`, `age3d.advanced-sim-render.v1`, `age3d.gaussian-splat.v1`).

## 1. Three-Backend Parity (`age-ace-session`, `ac_asset`, `a2r_asset`)

1. **`AgeSession::open_wave3_modules`**: Opens multi-module `.at` scenes against `WAVE3_CAPABILITIES`.
2. **`AssetProfile::Wave3`**: Extends `AcAssetModule` and `A2rAssetModule` with `is_wave2_or_3()`, reusing the Wave 2 candidate/receipt ABI (`acmod` / `a2rmod` + `.wave2-textures.json`), prebuilt signature verification, and tamper/missing-dir rejection without duplicating code.
3. **`lighting_env_scene/wave3.rs`**:
   - Composes flat (`from_compiled_flat`) `LargeSceneState`, `ComputeShaderState`, `AdvancedSimState`, and `GaussianSplatState` inside `Wave3State` with zero duplicate batch emission.
   - `PreparedWave3::prepare_av` & `PreparedWave3::prepare_module` support AV, AC, and A2R across all five Wave 3 player profiles (`--wave3`, `--large-scene`, `--compute-shader`, `--advanced-sim`, `--gaussian-splat`).
   - `LightingEnvSession` routes `self.wave3` ahead of legacy fallbacks so `send("Restart")`, `step_camera`, `resize`, `raycast3d`/`pointer_event`, and all four Wave 3 `--*-command` protocols work identically across AV, AC, and A2R.

## 2. Track B Flagship Showcases (`age-examples/showcases/ai-3d-games/`)

1. **`xianxia_cloud_realm` (`Stage 3B`)**: Heightmap terrain + frustum-culled LOD bamboo grove + WGSL `water`/`toon` shaders + Compute particles + NavMesh A* + CCD sword IK + SSAO PostFX.
2. **`voxel_sunlit_sandbox` (`Stage 4`)**: Greedy-meshed AO voxel island (`SetVoxel` interactive build/mine) + 64 Clustered point lights + WGSL `water` shader + Preetham sky, Exp2 fog, ACES Bloom PostFX.
3. **`splat_museum_hybrid` (`3DGS × Mesh`)**: 32,768 anisotropic Gaussians (GPU Radix Sort + shared `Depth32Float` occlusion with marble plinth & front blocker column) + chromatic dispersion glass vitrine + keyframe Morph statue + Clustered gallery lighting.
