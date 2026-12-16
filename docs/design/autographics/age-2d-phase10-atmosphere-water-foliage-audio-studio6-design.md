# AGE 2D Phase 10 Design: Atmosphere, Stylized Water, Interactive Massive Foliage, Dynamic Audio 2.0 & AGE Studio 6.0

- **Status**: Approved / Executing
- **Date**: 2026-12-16
- **Scope**: `auto-ui` (`crates/autographics-prototype`, `crates/autographics-auto-driver`, `PLAN-257`) + `age-examples` (`PLAN-121`, `PLAN-122`, `PLAN-123`)
- **Predecessors**: Phase 9 (`age-2d-phase9-dynamic-runtime-i18n-studio55-design.md`, `PLAN-256`, `PLAN-118..120`)
- **Godot 4 & Commercial 2D Benchmark**: `D:\github\godot\scene\2d\light_2d.h`, `parallax_2d.h`, `multimesh_instance_2d.h`, HD-2D foliage interaction & stylized water/atmosphere pipelines

---

## 1. Gap Audit & Design Motivation

Following Phase 9 (Dynamic Runtime 3.5, Side-Scroller Platformer Bridge, Live EN/ZH i18n, `AudioBus` controls, and `AGE Studio 5.5`), an audit against Godot 4 `scene/2d` and commercial HD-2D / pixel-RPG benchmarks identified 5 visual, spatial, and audio polish gaps addressed in **Phase 10**:

1. **Lighting Cookies, Flicker & Depth Range (`D-2D-28`)**: `PointLight2d` only offered smooth radial/cone, stained-glass ribs, and concentric lantern patterns without mottled foliage/canopy shadows, diagonal volumetric shafts, flicker modulation, or `z_min/z_max` filtering.
2. **Stylized Interactive Water, Atmospheric Fog & Color Grading LUTs (`D-2D-28`)**: `PostFx2dPass` supported basic mirror reflections without shoreline foam, animated water caustics, depth tinting, live world-space ripple rings, atmospheric height fog, or selectable color grading presets.
3. **Interactive Massive Foliage with Camera Culling & Y-Sort (`D-2D-29`)**: `MultiMesh2dPipeline` submitted all grass/flower instances statically without camera frustum culling, trampler displacement when characters/skills walk through tall grass, or player Y-sort split.
4. **Enhanced `Parallax2D`, Foregrounds & 2.5D Occlusion Fade / Sun Shadows (`D-2D-30`)**: `ParallaxLayer2d` lacked `autoscroll`, `limit_begin/limit_end`, `fog_mix`, and `foreground` layers rendered over world sprites; `PropDoc` lacked automatic canopy/roof `occlusion_fade` and skewed `cast_sun_shadow` contact projections.
5. **Dynamic Audio 2.0 & `AGE Studio 6.0` (`D-2D-31`, `D-2D-32`)**: `AudioEngine` lacked non-repeating `SfxRandomizerPool`, tile-surface SFX mapping, smooth BGM sidechain ducking (`set_bgm_ducking`), beat-quantized stem fades, and stingers; `studio2d` lacked interactive foliage scatter brushing, LUT/fog/time-of-day preview, and live mixer bus controls.

---

## 2. Decisions (`D-2D-28 .. D-2D-32`)

### `D-2D-28` — Atmosphere, Water 2.0 & Lighting Cookies (`agp::render2d`)
- **`PointLight2d`** (`lighting2d.rs`):
  - Add `flicker_amp: f32`, `flicker_speed: f32`, `z_min: i32` (default `-1024`), `z_max: i32` (default `1024`), and `effective_intensity(time_sec)`.
  - Extend `LIGHTING2D_SHADER` `pattern_mode`: `3u` = Canopy Leaf Dapple cookie, `4u` = Diagonal Volumetric God-Ray shaft.
- **`PostFx2dPass` & `WaterReflectionRegion`** (`postfx2d.rs`):
  - Add `ColorGradePreset`: `None`, `WarmGolden`, `MistyJade`, `TwilightCinema`, `VintagePixel`.
  - Add `foam_width`, `caustic_strength`, `deep_tint` on `WaterReflectionRegion`, and `fog_color`, `fog_density`, `fog_height_falloff`, `lut_preset` on `PostFx2dConfig`.
  - Add `WaterRippleImpulse` + `PostFx2dPass::apply_with_ripples(..., ripples: &[[f32; 4]])` (up to 8 active world-space concentric ring impulses) and upgrade `fs_composite` with shoreline foam, dual-sine caustics, depth tint, height fog, and preset grading.

### `D-2D-29` — Interactive Frustum-Culled Massive Foliage (`compositor2d.rs` & `render.rs`)
- Expand `MultiMesh2dPipeline` uniform buffer to include `tramplers: array<vec4<f32>, 8>` (`world_x, world_y, radius, strength`, count in `wind_cfg.w`).
- Displace foliage tops radially away from nearby tramplers inside `MULTIMESH2D_SHADER::vs_main`.
- Cull instances against `cam_rect` (+ margin) before GPU upload in `render_interactive(..., tramplers)`.
- Add deterministic `scatter_foliage_grid(min, max, count, seed, color_jitter)`.
- Split `MultiMesh2d` draw in `window2d/render.rs` around player `foot_y` so tall grass Y-sorts in front of and behind the character.

### `D-2D-30` — Enhanced `Parallax2D` + 2.5D Occlusion Fade & Sun Shadows
- Extend `ParallaxLayer2d` (`primitives2d.rs`) with `autoscroll`, `limit_begin`, `limit_end`, `foreground`, `fog_mix`, and `build_cmds_at(cam_rect, elapsed_sec, atlas_sizes)`.
- Extend `PropDoc` with `occlusion_fade` (fades canopy/roof alpha to `0.38` when player passes behind `foot_y`) and `cast_sun_shadow` (renders skewed shadow polygon along `sun_shadow_dir`).

### `D-2D-31` — Dynamic Audio 2.0 & Pure-Auto Command Surface
- Add `SfxRandomizerPool`, `SurfaceAudioMap`, `AudioEngine::play_sfx_randomized`, `set_bgm_ducking`, `step_audio_dynamics`, `trigger_stinger`, and `LayeredBgmMixer::queue_beat_transition`.
- Expose 7 Pure-Auto `.at` commands in `script_cmd.rs`: `water_ripple`, `foliage_scatter`, `postfx_grade`, `sfx_rand`, `sfx_surface`, `bgm_duck`, `bgm_stinger`.

### `D-2D-32` — `AGE Studio 6.0`
- Rebrand header to `AGE Studio 6.0 · {}`, add `ScatterFoliage`, `SetAtmospherePreview`, `SetAudioBusVolume`, and `SaveFoliageJson` actions/UI controls, live viewport foliage scatter preview, and Studio telemetry fields.

---

## 3. Execution Plan Ledger

| Repo | Plan ID | Scope | Target / Verification |
| :--- | :--- | :--- | :--- |
| `auto-ui` | `PLAN-257` | `agp` (`render2d` + `audio`) + `window2d` P10 + `AGE Studio 6.0` | `plan-257` -> `master` (`render2d`, `audio`, `window2d`, `studio2d` tests + release EXEs) |
| `age-examples` | `PLAN-121` | Wave P10-A: *Whispering Lake & Meadow* (`examples/2d/p10a_atmosphere_foliage_water/`) | `plan-121` -> `master` (`verify_p10a.py` + 4 PNGs + chain `verify_p9c`) |
| `age-examples` | `PLAN-122` | Wave P10-B: *WindRest Haven* P10 atmosphere, water, grass & audio upgrade | `plan-122` -> `master` (`verify_p10b.py` + 5 PNGs + chains) |
| `age-examples` | `PLAN-123` | Wave P10-C: *AGE Studio 6.0* E2E gate (`verify_p10c.py`) + full regression suite | `plan-123` -> `master` (`verify_p10c.py` + 4 PNGs + full suite) |
