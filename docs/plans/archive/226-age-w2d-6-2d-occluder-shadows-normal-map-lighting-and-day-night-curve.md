---
id: 226
title: "AGE W2D-6: Commercial 2D Real-Time Shadows (LightOccluder2D), Normal/Specular LitSprites & DayNightCurve2D"
status: done
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-226 — AGE W2D-6 Real-Time 2D Shadows & Normal/Specular Lighting

## Scope
1. `crates/autographics-prototype/src/render2d/lighting2d.rs`:
   - `LightOccluder2D`, `ShadowFilter2D` (`None`, `Pcf5`, `Pcf13`), `LightBlendMode` (`Add`, `Sub`), `OccluderCullMode`, `DayNightCurve2D`.
   - Extend `PointLight2d` with `#[serde(default)]` shadow/mask/blend/height fields (full backward compatibility).
   - CPU exact shadow oracle (`shadow_visibility_at`, `evaluate_light_with_shadows`) + GPU ray-segment 2D shadow casting & subtractive light pass (`apply_with_occluders`) + 8+ unit tests.
2. `crates/autographics-prototype/src/render2d/lit_sprite2d.rs`:
   - `LitSprite2dCmd`, Sobel normal & specular map generators (`generate_normal_map_from_rgba`, `generate_specular_map_from_rgba`), CPU oracle (`evaluate_lit_surface`), `LitSprite2dPipeline` + 5+ unit tests.
3. `crates/autographics-auto-driver/src/window2d.rs`:
   - `occluders` / `day_night_curve` in `LightingDoc`, normal/specular props in `PropDoc`, `SetLightPos` / `SetShadowFilter` actions, report metrics, and GPU test.

## Verification
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml lighting2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml lit_sprite2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-auto-driver/Cargo.toml window2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-2d-window --release`
- Zero warnings on all new/modified modules.

## Results
- `agp` (`--lib`): 96 passed, 0 failed (including `lighting2d` 6/6 and `lit_sprite2d` 4/4).
- `autographics-auto-driver` (`--lib window2d`): 6 passed, 0 failed (including `window2d_renders_occluder_shadows_and_normal_lit_sprites`).
- `cargo build --bin age-2d-window --release`: clean build, 0 warnings across `lighting2d.rs`, `lit_sprite2d.rs`, `render2d/mod.rs`, and `window2d.rs`.
