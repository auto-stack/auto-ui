# PLAN-243: Phase 4C (`W2D-18`) — Reusable 2D In-Game UI Menu, Save Slots, Fishing, Friendship & Quest Primitives

> **Owner**: `auto-ui` (`crates/autographics-prototype/src/gameplay2d`)  
> **Phase / Design**: Phase 4C (`W2D-18`), governed by [age-2d-phase4-scripting-studio-shipping-design.md](../design/autographics/age-2d-phase4-scripting-studio-shipping-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d18` (`branch: plan-243-w2d18`)  
> **Status**: `IN_PROGRESS`

---

## 1. Objectives

1. Create `crates/autographics-prototype/src/gameplay2d/ui_menu.rs` and re-export from `gameplay2d/mod.rs`:
   - `UiFocusNav`: keyboard/gamepad D-pad + mouse-selectable 2D grid focus navigation.
   - `MenuScreenKind`: `Title`, `SaveSlots`, `InGame`, `Backpack`, `Shop`, `Crafting`, `QuestLog`, `Fishing`.
   - `SaveSlotSummary` + `save_slot_path` / `list_save_slots` reading `SaveV2Doc` safely via `load_verified`.
   - `FishingPhase` & `FishingMiniGame`: deterministic cast → bite → reel tension bar → catch/escape state machine.
   - `GiftPreference`, `GiftResult`, `NpcRelationship`, `FriendshipBook`: loved/liked/neutral/disliked gifting, daily limit reset, 0..=10 heart conversion.
   - `QuestEntry` & `QuestLog`: progress tracking and gold reward claiming.
2. Add `>= 6` unit tests in `ui_menu.rs` covering all 5 primitives with **0 warnings**.

## 2. Acceptance Checklist

- [ ] `cargo test -p agp --lib -- --test-threads=1` passes (`>= 169 passed; 0 failed`), 0 warnings.
- [ ] Archived & merged `--no-ff` onto `master`, worktree cleaned up.
