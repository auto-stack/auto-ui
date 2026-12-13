# PLAN-225: Engine AAA Polish — PBR Mipmaps + 8x Anisotropy, Skinned 4-Channel PBR & Anim Control, Surface Impact Decals

**Status**: Complete  
**Worktree**: `D:\autostack\auto-ui-plan-225` (`branch: plan-225`, merged `--no-ff` into `master`)  
**Parent Design**: `docs/design/autographics/age-aaa-threejs-rendering-parity.md`

---

## Objective

Close the final small engine gaps before executing the Blender 5.3 COD/Saltline-grade asset pipeline in `age-examples`:
1. Generate full **Mipmap Chains** (sRGB LUT box filter for albedo/emissive, tangent-space normalized box filter for normals, linear for roughness/metallic) and enable **8x Anisotropic Filtering** on PBR material samplers.
2. Connect **full 4-channel PBR** (`normal`, `roughness`, `metallic`, `emissive`, `normal_scale`, `alpha_mode`, `double_sided`) plus **live pose, view-space, and clip switching control** on deformable/skinned GLBs (`effects.rs` + `lighting_env_scene.rs` + `wave2.rs`).
3. Add **Instanced Surface Impact Decals** (`BulletHole`, `BlastScorch`) and wire live world raycast bullet holes and grenade scorch marks in `fps.rs`.
4. Update [age-aaa-threejs-rendering-parity.md](../../design/autographics/age-aaa-threejs-rendering-parity.md) with the complete roadmap (`PLAN-078`..`PLAN-081` in `age-examples`).

---

## Checklist

- [x] **Step 1**: Create sibling worktree `D:\autostack\auto-ui-plan-225`, update `age-aaa-threejs-rendering-parity.md`, and write PLAN-225 doc.
- [x] **Step 2**: Implement `build_rgba8_mip_chain`, multi-mip upload in `ensure_material_bg`, and `anisotropy_clamp: 8` + `mipmap_filter: Linear` on `mat_sampler` in `lighting_env.rs`.
- [x] **Step 3**: Expose full 4-channel PBR + material flags + `dynamic_poses` / `view_space_poses` / `set_deform_actor_clip` on `DeformModel` in `effects.rs`, `lighting_env_scene.rs`, and `wave2.rs`.
- [x] **Step 4**: Implement `SurfaceDecal` / `SurfaceDecalKind` instanced rendering in `lighting_env_scene.rs` & `wave2.rs` and spawn world bullet-hole & blast-scorch decals in `fps.rs`.
- [x] **Step 5**: Add GPU tests (`plan225_mipmaps_and_anisotropy.rs`) + driver tests (`fps_surface_decals_ring_buffer_caps_at_48`), run all `plan165..225` + `age-3d-window` tests (0 warnings in touched files), build release executable, sync `arena-fps-bot.exe`, run `verify_f2_fps_playable.py`, and visually inspect screenshots (`combat_dust2_3p.png`, `combat_stage1.png`, `range_stage2_preview.png`, `victory_stage1_av.png`).
- [x] **Step 6**: Independent review gate, bump `.next-id` -> `226`, archive plan into `docs/plans/archive/`, merge `--no-ff`, remove worktree & branch.

---

## Verification Record

- **GPU Rendering Tests** (`crates/autographics-prototype`):
  - `plan165_materials_postfx`: 6 passed
  - `plan188_advanced_sim_render`: 2 passed
  - `plan220_aaa_postfx`: 4 passed
  - `plan221_procedural_pbr`: 3 passed
  - `plan222_pmrem_ibl`: 3 passed
  - `plan223_ibl_viewmodel_weathering`: 3 passed
  - `plan225_mipmaps_and_anisotropy`: 2 passed (`pbr_texture_mipmaps_reduce_high_frequency_aliasing_at_distance`, `normal_map_mip_chain_and_npot_textures_render_cleanly`)
- **Driver Unit Tests** (`cargo test --bin age-3d-window`): 41 passed, 0 failed.
- **FPS End-to-End Verification** (`python D:\autostack\age-examples\tools\verify_f2_fps_playable.py`):
  - `combat_dust2_3p`: `avg_ms=12.21`
  - `combat_stage1`: `avg_ms=9.96`
  - `Stage 1 AV`: `waves=3/3 kills=9 headshots=7 acc=100.0% (10.92ms)`
  - `Stage 1 AC`: `waves=3/3 kills=9 headshots=7 acc=100.0% (1.25ms)`
  - `range_stage2_preview`: `avg_ms=12.46`
  - `Stage 2 Range AV`: `static=6 moving=6 streak=12 drop=1 pick=1 reload=1 (6.53ms)`
  - `Stage 2 Range AC`: `static=6 moving=6 (1.23ms)`
  - `Stage 3 AV`: `waves=4/4 kills=12 headshots=9 acc=100.0% (8.07ms)`
  - `Stage 4 AV`: `waves=5/5 kills=15 headshots=14 acc=79.2% (9.77ms)`
  - Visual screenshot review confirmed clean mipmapped filtering and flush `BlastScorch` ground decal on `victory_stage1_av.png` with zero z-fighting.
