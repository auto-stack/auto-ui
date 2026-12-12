# PLAN-192: AGE F1.5 Rally Performance Caching, GLB Textures & Arcade Driving Physics

**Status**: Completed & Verified  
**Target Repo**: `auto-ui` (`D:\autostack\auto-ui-plan-192`, branch `plan-192`)  
**Paired Plan**: `age-examples/PLAN-050`  
**Design Ref**: [age-3d-flagship-playability-overhaul.md](../../design/autographics/age-3d-flagship-playability-overhaul.md)

## Scope
1. **Cross-Frame Primitive & Texture Caching + GLB Embedded Texture Wiring (`lighting_env_scene.rs`)**
   - Cache generated procedural primitives (`primitive_cache`) and validated disk textures (`texture_cache`) across frames in `ProjectedLightingEnv`.
   - Extract embedded `baseColorTexture` (`MaterialMaps`) once per loaded `SceneAsset` and bind it to `InstancedLitBatch` in `build_projected` (`#uv` mesh key).
   - Clear caches on `LightingEnvSession::close()`.
   - Dynamically scale perspective camera `far` plane from `fog.far * 2.5` (clamped `[200, 1200]`) so large circuits render without clipping while leaving existing scenes unchanged.
2. **Steering Sign Fix & Arcade Driving Physics (`physics.rs`, `vehicle.rs`, `age-3d-window.rs`)**
   - Negate `input.strafe` -> `-input.strafe` in `PhysicsScene::input_commands` for vehicle drive so `D` turns right and `A` turns left.
   - Fix drift yaw assist sign (`+steer`) in `vehicle.rs`.
   - Add always-on chassis anti-rollover & emergency self-righting stabilizer, high-speed downforce, and forward/reverse/boost speed caps in `vehicle.rs`.
   - Implement clean brake-before-reverse state machine, smooth steering ramp + speed-sensitive steering attenuation, and auto-cached native `ac` module directory support + `avg_frame_ms` benchmark telemetry in `age-3d-window.rs`.

## Verification Gates
- `cargo test -p agp --lib physics3d::vehicle`: **3 passed; 0 failed** (`drift_boost_and_reset_vehicle_behave_deterministically`, `anti_roll_stabilizer_prevents_high_speed_flip`, `reverse_drive_reaches_brisk_reverse_speed`)
- `cargo test -p agp --test plan176_rapier3d_physics`: **8 passed; 0 failed**
- `cargo test -p autographics-auto-driver --lib lighting_env_scene`: **3 passed; 0 failed** (including `material_map_cache_reuses_decoded_image_and_checks_escapes`)
- `cargo test -p autographics-auto-driver --bin age-3d-window`: **6 passed; 0 failed** (including `rally_brake_transitions_cleanly_to_reverse` and `rally_steering_smooths_and_attenuates_with_speed`)
- `cargo build -p autographics-auto-driver --release --bin age-3d-window --bin age-scene-player`: **Completed cleanly** (`0` errors)
- Paired `verify_f1_rally_playable.py`: **`PASS F1 Rally playable: backend=av, fps=159.0 (6.29ms/f), peak=125.6 km/h, drift_peak=0.09, sector=1, place=1/4`**
- Paired `verify_wave2_gate.py --controls`: **`PASS Wave 2 gate: 15 paired states, max channel diff 0, 331.883s`**
