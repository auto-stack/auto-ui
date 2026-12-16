# AGE 2D Phase 9 Design: Dynamic Scene Runtime 3.5, Side-Scroller Platformer Bridge, Live i18n/AudioBus & AGE Studio 5.5

- **Status**: Approved / Executing
- **Date**: 2026-12-16
- **Scope**: `auto-ui` (`crates/autographics-auto-driver`, `PLAN-256`) + `age-examples` (`PLAN-118`, `PLAN-119`, `PLAN-120`)
- **Predecessors**: Phase 8 (`age-2d-phase8-godot-engine-parity-design.md`, `PLAN-255`, `PLAN-115/116/117`)
- **Godot 4 Benchmark**: `D:\github\godot\scene\2d\` (`CharacterBody2D`, `Area2D`, `Timer`, `PointLight2D`, `GPUParticles2D`, `NavigationAgent2D`), `D:\github\godot\servers\audio_server.h`, `D:\github\godot\core\string\translation_server.cpp`

---

## 1. Gap Audit vs Godot 4 (`scene/2d`) & Motivation

Phase 8 wired core Godot-parity structs into `autographics-prototype` (`agp`) and `Game2dProjectDoc`: `CharacterBody2d`, `PhysicsWorld2d` (one-way platforms, slopes, moving platforms, `Area2d` triggers), `SignalBus2D`, `TweenManager2D`, `TrackAnimationPlayer`, `NavGrid2d`, `TranslationServer`, `AudioBus`, `Prefab2D`, `TileMapLayerV2`, and `ParticleSystem`.

However, live Pure-Auto runtime scripts (`.at` executed through `window2d`) and the visual editor (`studio2d`) still had 4 runtime/editor gaps preventing zero-Rust side-scrolling platformers, reactive signal/timer/area scripting, dynamic VFX/lighting/i18n/audio mixing, and live script diagnostics in the IDE:

1. **Gap 1 — Dual-Genre Player & Runtime Nodes (`D-2D-24`)**: `Game2dProjectDoc.character_body` existed in data and in the headless `StepCharacterBody` test script command, but `window2d` `step_player` / `jump` / `render.rs` always drove top-down tile collision instead of `CharacterBody2d::move_and_slide`, leaving Pure-Auto side-scrolling platformers unplayable interactively. Moreover, Pure-Auto `.at` scripts lacked projectile/node kinematics (`NodeKinematics2d`), `Timer2D` countdowns, `Area2D` player overlap triggers, and dynamic `SignalBus2D -> on_signal` script dispatch.
2. **Gap 2 — Reactive VFX, Navigation, Spatial Audio & Live i18n (`D-2D-25`)**: `particles`, `lighting`, `nav_grid`, `AudioBus`, and `TranslationServer` lacked runtime `.at` command hooks (`light_spawn`/`move`/`remove`, `particles_burst`, `nav_find_path`, `audio_bus_vol`, `play_sfx_at`, `set_locale`) and live `{tr.<key>}` HUD template expansion.
3. **Gap 3 — `SignalBus2D` Backwards-Compatibility Guard (`D-2D-26`)**: Unconditionally calling `signal_bus.drain_dispatched()` inside `step_player` would consume signals queued for Rust unit tests (`scene_tween_anim`) when no AutoLang `on_signal` script hook is registered.
4. **Gap 4 — `AGE Studio 5.5` Live IDE Parity (`D-2D-27`)**: `studio2d` (5.0) lacked real-time `.at` script diagnostics (`ValidateScripts` -> `StudioScriptDiag`), project hot-reload (`ReloadProject`), per-layer visibility toggles (`SetLayerVisible`), and prefab save/instantiate workflows (`SavePrefab` / `InstantiatePrefab`).

---

## 2. Architecture & Design Decisions

### `D-2D-24` — Dynamic Scene Runtime 3.5 (`window2d` + Platformer Loop)
- **CharacterBody2d Dual-Genre Integration**: When `doc.character_body.is_some()` (and `window2d` holds active `self.character_body`), `step_player` drives horizontal input + `MotionMode2d::Floating` vertical velocity through `CharacterBody2d::move_and_slide(&mut self.physics, dt)`, syncs `camera2d` follow when `camera_fx_enabled`, steps `physics.step_area_overlaps()`, and `render.rs` sources the player render position directly from `character_body.pos`. Player `jump()` calls `cb.queue_jump()` in platformer mode (`is_on_floor()` grounded check / coyote support).
- **Dynamic Node Kinematics & Projectiles (`NodeKinematics2d`)**: `script_cmd::node_vel:<node_id>:<vx>:<vy>[:<ttl>]` gives any `SceneTree2D` node live velocity, optional TTL auto-despawn, and solid-box / wall collision termination with telemetry (`node_kinematics_hits`).
- **One-Shot / Repeating Timers (`Timer2D`)**: `script_cmd::timer_start:<id>:<seconds>` registers countdown timers inside `window2d`; expiry triggers AutoLang hook `on_timer(<id>)`.
- **Scriptable `Area2D` Overlaps (`area_spawn`)**: `script_cmd::area_spawn:<id>:<x>:<y>:<half_w>:<half_h>` registers runtime overlap zones tested each frame against the active player position, firing `on_area_enter(<id>)` / `on_area_exit(<id>)` on edge transitions.

### `D-2D-25` — Reactive Lights, Particles, Pathfinding, Audio Mixing & Live `{tr.*}` i18n
- **Dynamic Lights**: `light_spawn:<id>:<x>:<y>:<radius>:<r>:<g>:<b>[:<intensity>]`, `light_move:<id>:<x>:<y>`, `light_remove:<id>` stored in `dynamic_lights: BTreeMap<String, PointLight2D>` and merged into `render.rs` lighting pass alongside static scene lights.
- **Particle Bursts**: `particles_burst:<id>:<x>:<y>:<count>[:<preset>]` spawns transient bursts through existing emitter / `ParticleSystem` runtime.
- **Runtime NavGrid Pathfinding**: `nav_find_path:<sx>:<sy>:<gx>:<gy>` queries `NavGrid2d` and exports concise waypoint results into `format_full_node_ctx`.
- **AudioBus Gain & Spatial SFX**: `audio_bus_vol:<Master|Music|Sfx|Voice|Ambience>:<0..1>` calls `AudioEngine::set_bus_volume`; `play_sfx_at:<sfx_id>:<x>:<y>` triggers spatial attenuation relative to camera/player listener.
- **Live Locale & HUD `{tr.*}` Expansion**: `set_locale:<locale>` updates `TranslationServer` and sets active locale; `expand_ui_template` resolves `{tr.<key>}` dynamically before widget layout so HUD controls switch between EN/ZH without restarting.

### `D-2D-26` — Guarded `SignalBus2D` -> AutoLang `on_signal` Bridge
- Inside `step_player`, check whether `auto_script_cfg` actually binds an `on_signal` entry (either explicit `"on_signal"` handler key or active signal hook). Only when bound does `step_player` call `self.signal_bus.drain_dispatched()` and invoke `on_signal` with `{ seq, source, signal, target, handler }`. When unbound, `signal_bus` queue remains untouched for Rust callers.

### `D-2D-27` — `AGE Studio 5.5` Live Script Diagnostics, Layer Visibility, Prefabs & Reload
- Rebrand workbench header to `AGE Studio 5.5`.
- Add `StudioCommand::ValidateScripts`, `ReloadProject`, `SetLayerVisible`, `SavePrefab`, and `InstantiatePrefab` across `studio_ui.rs`, `session.rs`, and `workbench.rs`.
- Expose telemetry (`script_diag_count`, `script_error_count`, `reload_count`, `hidden_layer_count`, `prefab_count`) in studio snapshots/reports for automated verification.

---

## 3. Execution Plan Ledger

| Repo | Plan ID | Scope | Target Branch / Verification |
| :--- | :--- | :--- | :--- |
| `auto-ui` | `PLAN-256` | Runtime 3.5 (`window2d`) + `AGE Studio 5.5` (`studio2d`) + release build & EXE sync | `plan-256` -> `master` (`window2d` + `studio2d` unit tests + release EXEs) |
| `age-examples` | `PLAN-118` | Wave P9-A: Pure-Auto side-scrolling platformer `examples/2d/p9a_pure_auto_platformer/` (*"Skyline Spire"*) | `plan-118` -> `master` (`verify_p9a.py` + 4 PNG inspections + `verify_p8c.py`) |
| `age-examples` | `PLAN-119` | Wave P9-B: Upgrade `games/windrest-haven/` with EN/ZH `{tr.*}`, Music `AudioBus` slider, particle & light VFX | `plan-119` -> `master` (`verify_p9b.py` + 5 PNG inspections + chain tests) |
| `age-examples` | `PLAN-120` | Wave P9-C: `verify_p9c.py` E2E verification of `AGE Studio 5.5` + exported `game.pck` + full suite on `master` | `plan-120` -> `master` (`verify_p9c.py` + 4 PNG inspections + full chain) |
