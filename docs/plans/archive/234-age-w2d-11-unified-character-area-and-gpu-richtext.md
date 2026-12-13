# PLAN-234: AGE Wave 2D-11 — Unified CharacterBody2D, Area2D Physics Fields & Dynamic GPU RichText

> **Owner**: `auto-ui` (`autographics-prototype`, `autographics-auto-driver`)  
> **Phase / Design**: Phase 3 Wave 1 (`W2D-11`), governed by `D-2D-09` & `D-2D-11` in [age-2d-phase3-godot-deep-parity-design.md](../design/autographics/age-2d-phase3-godot-deep-parity-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d11` (`branch: plan-234-w2d11`)  
> **Status**: `DONE` (verified & archived)

---

## 1. Objectives

1. **Unified 2D Physics (`D-2D-09`)**:
   - Unify `CharacterBody2d` backed by `PhysicsWorld2d` (`rapier2d`) swept shape queries:
     - `MotionMode2d::{Grounded, Floating}` (supports both side-view platformers & top-down RPGs)
     - `floor_max_angle`, `floor_constant_speed`, `floor_stop_on_slope`, `floor_snap_length`, `up_direction`, `max_slides`, `PlatformOnLeave2d::{AddVelocity, AddUpwardVelocity, DoNothing}`, moving-platform velocity transfer, wall/ceiling contact normals, and `FixedStepInterpolator2d`.
     - Preserve `PlatformerBody2d` for backwards compatibility with `W2D-8..10`.
   - Extend `PhysicsWorld2d`:
     - `Joint2dSpec::Groove { anchor_a, groove_start, groove_end }`
     - `ColliderShape2d::ConcavePolygon { points }` via `ear_clip_triangulate_2d` + `SharedShape::compound`
     - `PhysicsArea2d` (`SpaceOverrideMode2d`, directional/point gravity override, `linear_damp_override`, `audio_bus_override`, `evaluate_space_at`, deterministic `step_area_overlaps` enter/exit events).
2. **Real GPU `RichText` & CJK Dynamic Glyph Atlas (`D-2D-11`)**:
   - Add `DynamicTextRenderer` in `render2d/text.rs`:
     - Runtime dynamic shelf-packing `1024x1024` R8 GPU glyph atlas supporting Latin + CJK (`fontdue` primary + fallback fonts + crisp fallback glyph box), stroke outline & drop shadow quads, `[url]` underline quads, and `Dirty` GPU texture upload.
   - Extend `gameplay2d/richtext_i18n.rs`:
     - `I18nTable::tr_n(key_one, key_other, count, vars)` pluralization.
     - `[url=meta]...[/url]` and `[img=key:WxH]` BBCode tags.
     - `layout_rich_text(...)` returning wrapped CJK/Latin lines, inline image rects, animated `[wave]`/`[shake]` glyph offsets, and `[url]` clickable `UrlHitRect`s.
   - Wire `CharacterBody2d`, `PhysicsArea2d`, concave polygons, `GrooveJoint2D`, and real GPU `DynamicTextRenderer` into `autographics-auto-driver/src/window2d.rs` (replacing vector colored placeholder bars).

---

## 2. File Plan

- `crates/autographics-prototype/src/physics2d/world.rs`: `Groove` joint, `ConcavePolygon` + `ear_clip_triangulate_2d`, `PhysicsArea2d` override & overlap APIs, `cast_body_shape` & body velocity helpers.
- `crates/autographics-prototype/src/physics2d/character.rs` *(NEW)*: `CharacterBody2d`, `CharacterBody2dConfig`, `MotionMode2d`, `PlatformOnLeave2d`, `SlideCollision2d`, `FixedStepInterpolator2d`, unit tests.
- `crates/autographics-prototype/src/physics2d/mod.rs` & `src/lib.rs`: re-export new `physics2d` & `render2d::text` types.
- `crates/autographics-prototype/src/gameplay2d/richtext_i18n.rs`: `tr_n`, `[url]`/`[img]`, `layout_rich_text`, unit tests.
- `crates/autographics-prototype/src/render2d/text.rs`: `DynamicTextRenderer`, `RichTextRenderStyle`, CJK+Latin atlas test.
- `crates/autographics-auto-driver/src/window2d.rs`: scene fields, `StepCharacterBody` / `ClickRichText` actions, real GPU RichText pass & report fields, GPU test.

---

## 3. Acceptance Checklist & Verification

- [x] `agp` unit tests (`cargo test --lib` in `crates/autographics-prototype`): **138/138 passed, 0 failed, 0 warnings** (`CharacterBody2d` x3, `PhysicsArea2d` x2, `Groove` joint, `ConcavePolygon` ear-clip, `DynamicTextRenderer` CJK+Latin GPU pack, `RichTextLayout` & `tr_n` x3).
- [x] `window2d` unit tests (`cargo test --lib window2d` in `crates/autographics-auto-driver`): **10/10 passed, 0 failed, 0 warnings in `window2d.rs`** (including `test_w2d11_character_area_and_gpu_richtext`).
- [x] `age-2d-window --release` built cleanly (`CARGO_BUILD_JOBS=2`) and verified end-to-end with `examples/2d/character_area_richtext_2d` (`floor=True, bus=CaveReverb, enters=4, glyphs=434, lines=2, url=quest:elder`).
- [x] Plan archived to `docs/plans/archive/`, merged `--no-ff` to `master`, worktree removed.
