# AGE 3D AAA / Three.js (`saltline-fable-5.2`) Rendering Parity & Asset Pipeline Architecture

## 1. Gap Analysis vs `saltline-fable-5.2` & Modern COD/CS2 FPS Standards
`saltline-fable-5.2` achieves near-AAA browser FPS visuals on Three.js WebGL2 by combining:
1. 2048² PCF directional shadow maps + PMREM cubemap / Split-Sum BRDF environment lighting.
2. Full 4-channel PBR textures (`Albedo`, `Normal`, `Roughness`, `Metallic`, `Emissive`) with mipmaps + anisotropic filtering, GPU-baked procedural industrial materials, world-space triplanar detail, and ground-contact grime.
3. Dedicated compressed-depth-range (`[0.0, 0.02]`) viewmodel pass + dynamic muzzle/explosion `PointLight` flashes.
4. Multi-pass HDR post-processing: half-res 12-tap SSAO + depth-bilateral blur, 6-level Bloom, ACES/AgX blend, split-tone grading, S-curve contrast, vignette, chromatic aberration, ADS peripheral blur, damage pulse, FXAA 3.11, edge-aware sharpen, film grain, and anti-banding dither.
5. High-detail CAD-beveled modular architecture, hard-surface precision weapons, gloved first-person arms, industrial decals/signage, and skeletal-animated characters/units.

---

## 2. Completed Engine Milestones (`auto-ui`)
- **PLAN-219**: 2048² 3×3 PCF Directional Shadow Maps + full PBR GLB loader (`baseColor`, `normal`, `metallicRoughness`, `emissive`, `AlphaMode::Mask/Blend`, `doubleSided`).
- **PLAN-220**: AAA HDR PostFX stack (`PostFxCinematicDef`: half-res 12-tap IGN SSAO + separable depth-bilateral blur, ACES/AgX mix, split-tone grading, vignette, CA, ADS blur, damage flash, FXAA 3.11, edge-aware sharpen, film grain, dither).
- **PLAN-221**: GPU Procedural PBR Material Baker (`procedural_pbr.rs` + 10 tileable 2-pass MRT/Sobel presets).
- **PLAN-222**: True Cubemap PMREM IBL & 256×256 Split-Sum GGX BRDF LUT (`ibl.rs` + `pmrem.wgsl`).
- **PLAN-223**: PMREM IBL binding in `lighting_env`, clip-proof `[0.0, 0.02]` viewmodel depth pass with SSAO depth guard, world-space weathering & ground grime, transient muzzle/grenade point lights, and live FPS AAA integration.

---

## 3. Engine Final Polish (`PLAN-225` in `auto-ui`)
1. **PBR Texture Mipmap Chains & 8× Anisotropic Filtering (`lighting_env.rs`)**:
   - Eliminates distance moiré / shimmering on 2K PBR brick, concrete, asphalt, wood, and firearm textures via linear-space sRGB box downsampling, unit-length tangent-space normal mip generation, linear ORM mips, and `anisotropy_clamp: 8`.
2. **Full 4-Channel PBR & Runtime Control on Skinned GLBs (`effects.rs` + `lighting_env_scene.rs`)**:
   - Exposes `normal`, `metallic_roughness`, `emissive`, `normal_scale`, `alpha_mode`, and `double_sided` on `DeformModel` meshes alongside `albedo`.
   - Connects skeletal `DeformModel` actors to `dynamic_poses`, `view_space_poses` (for animated 1P weapon+arm rigs), and live `set_deform_actor_clip` transitions.
3. **Surface Impact Decals (`lighting_env_scene.rs` + `wave2.rs` + `fps.rs`)**:
   - Instanced `BulletHole` and `BlastScorch` normal-aligned surface decals spawned on world raycast impacts and grenade detonations.

---

## 4. COD / Saltline-Grade Asset, Auto-LOD, Rigging & Animation Pipeline Roadmap (`age-examples`)
Once `PLAN-225` lands, all engine rendering capabilities are ready. Next plans execute sequentially in `D:\autostack\age-examples`:

1. **`PLAN-078`: Standardized 3D Asset, Auto-LOD, Rigging & Animation Tooling (`tools/asset_pipeline/`)**
   - Unified Blender 5.3 + Python pipeline scripts:
     - `age_asset_doctor.py`: Automated GLB compliance inspector against AGE hard limits (`<= 262k` verts, `<= 786k` indices, `<= 2048x2048` images, `<= 24 MiB` scene / `<= 8 MiB` item, `<= 128` joints, valid `NORMAL`/`TEXCOORD_0`, up to `16` animation clips).
     - `age_auto_lod.py`: Automated `Decimate` LOD0/LOD1/LOD2 generator + high-to-low normal/AO baking helper (solves the `spirit_deer_hd` 379k-poly overflow pattern cleanly across all demos).
     - `age_pbr_painter.py`: High-contrast weathering, edge wear, panel lines, industrial typography stencils (`Canvas`/`PIL`/`SVG`), and Cycles/shader 2K ORM + Tangent Normal baker.
     - `age_rig_anim_kit.py`: Standardized humanoid CT/Terrorist armature + heat-weighted skinning + FPS clip library (`idle`, `walk`, `run`, `crouch`, `aim_fire`, `reload`, `death`) and rigid/layered 1P weapon+arm rig animation generator (`idle`, `fire`, `reload`, `equip`, `inspect`), plus automated 4-view turnaround renderer (`Preivew/Front/Back/Profile`).
2. **`PLAN-079`: AAA First-Person Firearms & Tactical Gloved Arms (`arena_fps_bot`)**
   - Nano Banana concept/4-view plates + Blender 5.3 CAD modeling (`Bevel`, `Boolean`, `Lathe`, Picatinny arrays) + 2K PBR maps + rigged animations for **AK-47**, **AWP Sniper**, **Desert Eagle**, **Tactical Knife**, **HE Grenade**, and **Tactical Gloved CT Forearms/Hands**.
3. **`PLAN-080`: Rigged & Animated CT Swar / Terrorist Characters (`arena_fps_bot`)**
   - 2K-textured tactical characters (<= 22k tris/actor, <= 32 bones, full 4-channel PBR + skeletal animations wired into `fps.rs` AI & 3P camera states).
4. **`PLAN-081`: Dust2 Architectural Overhaul, Props, 2K PBR Ground & Visual Gate (`arena_fps_bot`)**
   - CAD-beveled sandstone arches/buttresses/stairways, plaster-peeling exposed brick facades, 2K multi-material Dust2 asphalt/cobble/sand ground with drainage grates & expansion joints, stenciled wood/metal tactical crates, barrels, sandbags, electrical cabinets, signage (`A` / `B` site, industrial warnings), and full visual & >= 60 FPS gate vs `saltline-fable-5.2`.
