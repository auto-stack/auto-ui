# PLAN-219: Xianxia Phase 2 — Full PBR `.glb` Pipeline, Real-Time Shadow Map & Stylized Cel/Rim

- **Status**: Complete
- **Worktree**: `D:\autostack\auto-ui-plan-219` (`plan-219`)
- **Paired Plan**: `age-examples` `PLAN-075`

## Verification Summary
- `plan164_lighting_env`: 5 passed, 0 failed (`cargo test --manifest-path crates/autographics-prototype/Cargo.toml --test plan164_lighting_env`)
- `plan165_materials_postfx`: 6 passed, 0 failed (including `v_directional_shadow_and_stylized_cel_rim`)
- `textured_models`: 4 passed, 0 failed
- `age-3d-window`: 36 passed, 0 failed (`cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-3d-window`)
- End-to-end showcase gate (`verify_f3_xianxia_playable.py`): PASS across Default Sanctuary AV (2.47ms), Default Sanctuary AC (2.42ms), Stage 2 AV/AC (1.77ms/1.44ms), Stage 3 AV (0.90ms), Stage 4 AV (1.66ms) with `shadow_enabled == True` and zero warnings in modified Rust files.
- Slope-scaled normal offset + bias eliminated terrain grazing-angle shadow acne, and passive `hud.is_action()` smoke sync ensures `shadow_enabled == True` on initial frames (`sanctuary_phase2.png`, 3.30ms).

## Scope
1. `autographics-prototype`:
   - Enable `jpeg` feature in `image` crate and add `preflight_image` / `decode_image_bytes` supporting PNG + JPEG up to 4K with auto-downscale to <= 2048px.
   - Extend `MeshVisual` with `normal_image`, `normal_scale`, `metallic_roughness_image`, `emissive_image`, `emissive_factor`, and `alpha_mode`.
   - Extend `LightingEnvGpu` + `lighting_env.wgsl` with 2048×2048 3×3 PCF directional shadow map pass (`DirectionalShadowDef`), uniform-control-flow shadow sampling, Genshin-style `stylized_cel_rim` lighting, `double_sided`, and `AlphaMode::Mask` discard.
2. `autographics-auto-driver`:
   - Unlock full PBR GLB materials (`baseColorTexture`, `normalTexture`, `metallicRoughnessTexture`, `emissiveTexture`, `emissiveFactor`, `doubleSided`, `alphaMode`), PNG/JPEG embedded+external textures, benign extensions, and higher per-scene-asset limits (`<= 32` images, `<= 64` primitives, `24 MiB` raw / `128 MiB` geometry) for `scene_asset == true`.
   - Wire all 5 `MaterialMaps` slots + emissive + doubleSided + alphaMode into `LightingEnvSession::build_projected`.
   - Enable directional shadows + Genshin cel/rim in Xianxia Action mode, expose `shadow_enabled` in smoke JSON, and fix `age_3d_window_ac_cache` fingerprinting to include showcase assets.
