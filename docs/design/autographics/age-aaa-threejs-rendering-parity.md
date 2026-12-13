# AGE 3D AAA / Three.js (`saltline-fable-5.2`) Rendering Parity Architecture

## 1. Gap Analysis vs `saltline-fable-5.2`
`saltline-fable-5.2` achieves near-AAA browser FPS visuals on Three.js WebGL2 by combining:
1. 2048² PCF directional shadow maps + interior `CubeCamera` / PMREM environment lighting.
2. Full PBR textures (Albedo, Normal, ORM: AO/Roughness/Metallic) + GPU-baked procedural industrial materials (asphalt, concrete, brick, rust, gunmetal, polymer, wood, fabric) with world-space triplanar detail & ground grime/wetness.
3. Dedicated compressed-depth-range (`[0.0, 0.05]`) viewmodel pass with dynamic weapon flashes.
4. 14-pass HDR post-processing: half-res SSAO + bilateral blur, volumetric sun/fog rays, 6-level Bloom, ACES/AgX blend, split-tone color grading, S-curve contrast, chromatic aberration, vignette, FXAA 3.11, edge-aware sharpen, film grain, and anti-banding dither.

Note: Concurrent `PLAN-219` (`plan-219`) already implements the 2048² 3×3 PCF Directional Shadow Map and Full PBR GLB (`baseColor`, `normal`, `metallicRoughness`, `emissive`, `AlphaMode::Mask`, `doubleSided`) pipeline.

## 2. Five-Plan Execution Roadmap (Conflict-Isolated)
1. **PLAN-220 (Current — AAA Post-Processing Stack)**:
   - Upgrade `postfx.rs` & `postfx.wgsl` (`PostFxCinematicDef`, half-res 12-tap IGN-rotated SSAO + separable depth-bilateral 9-tap blur, ACES/AgX mix, split-tone grading, S-curve, saturation, vignette, chromatic aberration, ADS peripheral blur, damage pulse, FXAA 3.11, edge-aware sharpen, film grain, anti-banding dither).
   - Zero overlap with `plan-219`.
2. **PLAN-221 (GPU Procedural PBR Material Baker)**:
   - New standalone module `procedural_pbr.rs` + `procedural_pbr.wgsl`: GPU multi-pass/MRT baker generating tileable `Albedo` + `Normal` + `Roughness` + `Metallic` + `AO` maps for Dust2 sandstone, concrete, asphalt, brick, wood crate, gunmetal, polymer, fabric, and painted steel.
3. **PLAN-222 (True Cubemap PMREM IBL & Split-Sum BRDF LUT)**:
   - New standalone module `ibl.rs` + `pmrem.wgsl`: Three.js `PMREMGenerator`-style 2D BRDF integration LUT + 6-face 5-mip GGX prefiltered cubemap & diffuse irradiance from sky/studio/room domes.
4. **PLAN-223 (Post-`plan-219` Engine Integration)**:
   - Bind PMREM IBL into `lighting_env`, dedicated Viewmodel compressed depth-range (`[0.0, 0.05]`) pass, `COLOR_0` vertex AO + `occlusionTexture`, optional world-space grime/micro-detail shader hook, volumetric sun shafts, transient muzzle/explosion `PointLight` pool, surface decal quad batch, and enable shadows + `PostFxCinematicDef::fps_tactical()` in FPS runtime.
5. **PLAN-224 (`age-examples` Saltline-Grade Dust2 & Arsenal Overhaul)**:
   - Upgrade `arena_fps_bot` with Blender 5.3 high-detail beveled architecture/props, 1P gloved arms + detailed tactical firearms, baked 1K/2K PBR textures, decal/marking passes, and tuned lighting/postfx.
