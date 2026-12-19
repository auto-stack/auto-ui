# PLAN-276: Per-Zone `postfx.water_regions` Isolation

> **Status**: Done
> **Repo**: `d:\autostack\auto-ui`
> **Scope**: `crates/autographics-auto-driver/src/window2d/{schema.rs,mod.rs,tests.rs}`

## Problem
`postfx.water_regions` was previously global across all zones inside `Window2dSession`. In multi-zone projects (e.g. WindRest Haven), switching from `farm` to `qingxi_town` or `bamboo_pasture` leaked `farm`'s river shimmer overlay (`x=24.12..26.88`) onto unrelated terrain, and stale `water_ripples` could persist across zone transitions.

## Plan Checklist
- [x] Add `#[serde(default)] pub water_regions: Option<Vec<agp::render2d::postfx2d::WaterReflectionRegion>>` to `Zone2dDoc` in `window2d/schema.rs`.
- [x] Import `WaterReflectionRegion`, store `default_water_regions` on `Window2dSession`, and add shared helper `resolve_zone_water_regions(zone_docs, zone_id, default_water_regions)` in `window2d/mod.rs`.
- [x] Apply `resolve_zone_water_regions` in `Window2dSession::load()` and `Window2dSession::switch_zone()`, clearing `self.water_ripples` and `self.water_ripple_cooldown` on zone switch.
- [x] Add unit test `plan276_per_zone_water_regions_switch_and_isolation` covering explicit per-zone regions, empty isolation when any zone specifies `water_regions`, ripple clearing, and legacy global fallback when no zone sets `water_regions`.
- [x] Verify `cargo test --lib window2d:: -- --test-threads=1` passes cleanly (`35 passed; 0 failed`, 0 new warnings, baseline 11 in `lib test`).
- [x] Build release `age-2d-studio` (`52,761,600 B`) and `age-2d-window` (`45,011,968 B`) (0 new warnings, baseline 10 in `lib`) and sync both binaries to `d:\autostack\auto-ui\crates\autographics-auto-driver\target\release\` and `d:\autostack\auto-ui\target\release\`.
- [x] Archive plan to `docs/plans/archive/276-per-zone-water-regions.md`, push to `origin/master`, and remove worktree/branch.
