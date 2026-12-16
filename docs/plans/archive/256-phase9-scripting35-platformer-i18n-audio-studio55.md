# Plan 256: Phase 9 Dynamic Scene Runtime 3.5, Side-Scroller Platformer Integration, Live i18n/AudioBus & AGE Studio 5.5

- **Status**: Done & Archived
- **Branch**: `plan-256` (worktree `D:\autostack\auto-ui-p9`)
- **Design Doc**: `docs/design/autographics/age-2d-phase9-dynamic-runtime-i18n-studio55-design.md`

## Checklist
1. [x] `window2d`: Add `Game2dReport` P9 telemetry fields (`schema.rs`, `script.rs`).
2. [x] `window2d`: Implement `NodeKinematics2d` projectiles, `Timer2D` timers, `Area2D` player overlaps, `dynamic_lights`, live `CharacterBody2d`/`PlatformerBody2d` physics in `step_player`/`jump`/`render.rs`, guarded `SignalBus2D`->`on_signal` bridge, and `{tr.<key>}` live i18n expansion (`mod.rs`, `script_cmd.rs`, `script_vm.rs`, `render.rs`).
3. [x] `window2d`: Add unit test `test_p9_scripting35_timers_areas_projectiles_lights_particles_audio_i18n_and_platformer` (`window2d/tests.rs`).
4. [x] `studio2d`: Rebrand to `AGE Studio 5.5` and implement `ValidateScripts` (`StudioScriptDiag`), `ReloadProject`, `SetLayerVisible`, `SavePrefab`, `InstantiatePrefab` (`tilemap_v2.rs`, `studio_ui.rs`, `session.rs`).
5. [x] `studio2d`: Add unit test `studio55_script_diagnostics_layer_visibility_prefab_and_reload` (`studio2d/mod.rs`).
6. [x] Verification:
   - `cargo test --lib window2d::tests::`: **25 passed; 0 failed**
   - `cargo test --lib studio2d::`: **19 passed; 0 failed**
   - `cargo build --release --bin age-2d-window --bin age-2d-studio`: Release binaries built and synced to `crates/autographics-auto-driver/target/release/`.
