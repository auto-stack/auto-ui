# PLAN-223: True PMREM IBL Binding, Clip-Proof Viewmodel Depth Range, World Weathering & AAA FPS Integration

**Status**: Complete  
**Worktree**: `D:\autostack\auto-ui-plan-223` (`branch: plan-223`, merged `--no-ff` into `master`)  
**Parent Design**: `docs/design/autographics/age-aaa-threejs-rendering-parity.md`  
**Depends On**: `plan-219`, `plan-220`, `plan-222`

---

## Objective

Close the remaining engine rendering gap between AGE 3D and Three.js / Saltline by:
1. Binding **True Split-Sum PMREM IBL** (`IblGpu`: 256×256 GGX BRDF LUT + 128×128×6 5-mip prefiltered specular cubemap + 32×32×6 diffuse irradiance cubemap) directly into `LightingEnvGpu` and `lighting_env.wgsl`.
2. Implementing a **Clip-Proof Compressed Depth Range (`[0.0, 0.02]`) Viewmodel Pass** in `LightingEnvGpu` while preserving world depth (`[0.02, 1.0]`) for SSAO (with SSAO viewmodel-depth guard in `postfx.wgsl`).
3. Adding opt-in **World-Space Procedural Weathering & Ground-Contact Grime** in `lighting_env.wgsl` (skipped on `view_space` viewmodels and disabled by default).
4. Integrating **PLAN-219 + 220 + 222 + 223** into the live **FPS showcase** (`age_3d_window/fps.rs` & `age-3d-window.rs`): 2048² 3×3 PCF directional shadows, PMREM IBL, bilateral SSAO + ACES + FXAA + tactical grading, live ADS blur & damage flash, and transient muzzle/grenade dynamic point lights.

---

## Checklist

- [x] **Step 1**: Create sibling worktree `D:\autostack\auto-ui-plan-223` and PLAN-223 document.
- [x] **Step 2**: Expose `IblBakeSpec::cache_key`, `IblGpu::new_from_device`, `IblGpu::bake_from_device`, and texture/sampler getters in `render3d/ibl.rs`.
- [x] **Step 3**: Add `pmrem_ibl` & `world_weathering` to `LightingEnvFrame`, bind IBL textures into `@group(0) bindings 8..11`, implement `[0.0, 0.02]` viewmodel depth pass, add weathering + Split-Sum PMREM IBL in `lighting_env.wgsl`, and guard SSAO against `[0.0, 0.021]` depth in `postfx.wgsl`.
- [x] **Step 4**: Add session overrides (`set_pmrem_ibl`, `set_world_weathering`, `set_postfx_override`, `set_dynamic_point_lights`) in `lighting_env_scene.rs` (`wave2.rs` & `wave3.rs`) and wire AAA FPS visuals + muzzle/explosion point lights in `fps.rs` & `age-3d-window.rs`.
- [x] **Step 5**: Add GPU tests (`plan223_ibl_viewmodel_weathering.rs`), verify `plan220..plan223` + `plan165` + `plan188` + `age-3d-window` tests (0 warnings in touched files), build release executable, sync `arena-fps-bot.exe`, run `verify_f2_fps_playable.py`, and visually inspect screenshots (`combat_dust2_3p.png`, `combat_stage1.png`, `range_stage2_preview.png`).
- [x] **Step 6**: Independent review gate, update `.next-id` -> `224`, archive plan into `docs/plans/archive/`, merge `--no-ff`, remove worktree & branch.

---

## Verification Record

- **Prototype GPU Tests** (`cargo test --target-dir D:\autostack\auto-ui\crates\autographics-prototype\target`):
  - `plan165_materials_postfx`: 6 passed
  - `plan188_advanced_sim_render`: 2 passed
  - `plan220_aaa_postfx`: 4 passed
  - `plan221_procedural_pbr`: 3 passed
  - `plan222_pmrem_ibl`: 3 passed
  - `plan223_ibl_viewmodel_weathering`: 3 passed (PMREM metallic specular reflections + legacy parity off; `[0.0, 0.02]` clip-proof viewmodel depth + preserved SSAO corner darkening; world-space weathering & ground grime without viewmodel leakage)
- **Driver Unit Tests** (`cargo test --bin age-3d-window`): 40 passed, 0 failed.
- **End-to-End FPS Showcase Verification** (`python D:\autostack\age-examples\tools\verify_f2_fps_playable.py`):
  - `combat_dust2_3p`: `avg_ms=11.73`
  - `combat_stage1`: `kills=2 avg_ms=10.85`
  - `Stage 1 AV`: `waves=3/3 kills=9 headshots=7 acc=100.0% (10.04ms)`
  - `Stage 1 AC`: `waves=3/3 kills=9 headshots=7 acc=100.0% (1.26ms)`
  - `Stage 2 Range AV`: `static=6 moving=6 streak=12 drop=1 pick=1 reload=1 (7.71ms)`
  - `Stage 2 Range AC`: `static=6 moving=6 (1.26ms)`
  - `Stage 3 AV`: `waves=4/4 kills=12 headshots=9 acc=100.0% (7.08ms)`
  - `Stage 4 AV`: `waves=5/5 kills=15 headshots=12 acc=81.8% (6.97ms)`
  - Visual screenshot review confirmed 2048² PCF directional shadows, PMREM specular highlights on weapons/SWAT armor, bilateral SSAO, crisp FXAA + ACES grading (bloom threshold tuned to `1.85` / strength `0.14` to avoid sandstone crate halo), world weathering & ground grime, and zero weapon wall-clipping.
