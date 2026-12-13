---
id: 232
title: "AGE W2D-9: 2D Skeletal/IK + Polygon NavMesh/RVO Crowd + RichText BBCode/I18n"
status: in_progress
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-232 — AGE W2D-9 2D Skeletal/IK, NavMesh/RVO, RichText & I18n

## Scope
1. `crates/autographics-prototype/src/render2d/skeleton2d.rs` (exported via `render2d/mod.rs`):
   - `Bone2d`, `Skeleton2d` (FK hierarchical world transforms), `TwoBoneIk2d::solve` (law-of-cosines closed-form 2-bone IK), `FabrikIk2d::solve` (multi-link N-bone chain), `SkeletonMeshDeformer2d` (linear-blend vertex skinning) + 3+ tests.
2. `crates/autographics-prototype/src/gameplay2d/navmesh2d.rs` (exported via `gameplay2d/mod.rs`):
   - `NavPolygon2d`, `NavigationRegion2d` (ear-clip polygon triangulation, shared-edge portal graph, A* triangle search, funnel string-pulling shortest path), `RvoAgent2d`, `RvoCrowd2d` (velocity-obstacle & separation crowd avoidance guaranteeing minimum inter-agent clearance) + 3+ tests.
3. `crates/autographics-prototype/src/gameplay2d/richtext_i18n.rs` (exported via `gameplay2d/mod.rs`):
   - BBCode tokenizer (`[b]`, `[i]`, `[color=#RRGGBB]`, `[wave]`, `[shake]`, `[speed=N]`), `RichTextSpan`, `RichTextLabelState` (typewriter character reveal, `step(dt)`, `is_complete()`, `skip()`), `I18nTable` (`load_locale`, `set_locale`, `tr`, `tr_fmt` with default-locale fallback) + 3+ tests.
4. `crates/autographics-auto-driver/src/window2d.rs`:
   - Add optional `skeletons`, `nav_region`, `rvo_crowd`, `i18n`, `rich_text` doc fields, `StepSkeletonIk` / `StepNavCrowd` / `AdvanceRichText` / `SetLocale` actions, vector/HUD rendering for bones, polygons/paths, RVO circles, and RichText banner, report fields, and GPU unit test.
