# PLAN-248: Phase 5 P2 (`W2D-23`) — Livestock, Cooking/Buffs, Artisan Workshop & Festival Systems

> **Owner**: `auto-ui` (`crates/autographics-prototype/src/gameplay2d`)  
> **Phase / Design**: Phase 5 P2 (`W2D-23`), governed by [age-2d-phase5-p2-stardew-complete-design.md](../design/autographics/age-2d-phase5-p2-stardew-complete-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d23` (`branch: plan-248-w2d23`)  
> **Status**: `COMPLETED`

---

## 1. Objectives

1. **`agp::gameplay2d::livestock`**:
   - `AnimalSpecies`, `AnimalDef`, `AnimalInstance`, `PetResult`, `LivestockBook` supporting feeding, daily petting friendship/mood, outdoor grazing, day advance quality roll & deluxe item upgrade, wander stepping, and collect into `Container`.
2. **`agp::gameplay2d::cooking_buffs`**:
   - `BuffKind2d`, `ActiveBuff2d`, `CookingRecipe`, `CookingBook`, `BuffTracker2d`, `ArtisanStation`, `ArtisanWorkshop` supporting ingredient consumption, stamina/HP restore + timed buffs, multiplier queries, and zone-scoped artisan stations with quality preservation.
3. **`agp::gameplay2d::festival`**:
   - `FestivalDef`, `FairCategory`, `FairDisplaySlot`, `FairRank`, `FairJudgment`, `FestivalBook` supporting seasonal calendar lookup, 9-slot grange fair display, diversity + quality/value scoring, and tiered rewards.
4. **`ui_menu.rs` & `gameplay2d/mod.rs`**:
   - Extend `MenuScreenKind` with `Cooking`, `FestivalFair`, `WorldMap`, `PastureBoard` and re-export all new modules cleanly.

## 2. Acceptance Checklist

- [x] `cargo test -p autographics-prototype --lib -- --test-threads=1` passes (`188 passed; 0 failed`, **0 warnings**).
- [x] `cargo test -p autographics-auto-driver --lib window2d -- --test-threads=1` (`19 passed; 0 failed`) & `--lib studio2d` (`17 passed; 0 failed`) pass (0 warnings in `window2d/*` / `studio2d/*`).
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` exits 0 & binaries synced.
- [x] Archived & merged `--no-ff` onto `master`, worktree cleaned up.
