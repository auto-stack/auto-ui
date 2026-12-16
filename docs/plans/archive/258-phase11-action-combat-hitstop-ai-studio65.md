# Plan 258: Phase 11 Action Combat, Hitstop/Juice, Enemy Telegraph AI & AGE Studio 6.5

- **Status**: Complete
- **Branch**: `plan-258` (worktree `D:\autostack\auto-ui-p11`)
- **Design Doc**: `docs/design/autographics/age-2d-phase11-action-combat-hitstop-ai-studio65-design.md`

## Checklist
1. [x] `agp::gameplay2d::combat2d`: Frame-level `CombatBox2d` (`Hitbox`/`Hurtbox`/`Guardbox`), `ActionMoveDef`, `ActionCombatController` (150ms combo cancel buffer, guard/parry/i-frame), `StatBlock2d` + `StatusEffectInstance` + `resolve_damage`, `CombatTimeController` (hitstop + slow-mo), `EnemyAiState` + `Telegraph2d` + `step_enemy_combat_ai`, `SlashArc2d` + `Afterimage2d`, and unit tests.
2. [x] `window2d`: Integrated `combat2d` (`schema.rs`, `script_cmd.rs` 9 `combat_*` commands, `mod.rs` runtime collision/hitstop/parry/status/AI stepping, `render.rs` afterimages/slash ribbons/telegraph rings/stagger bars, `script.rs` 12 P11 telemetry fields, `tests.rs` `test_p11_action_combat_combo_parry_hitstop_telegraph_and_status`).
3. [x] `studio2d`: Rebranded `AGE Studio 6.5` + `AddCombatBox` (`Hitbox`/`Hurtbox`/`Guardbox`), `SetSpriteSocket`, `SaveCombatBoxesJson`, viewport box/crosshair overlays, and `studio65_combat_hitbox_hurtbox_socket_editor`.
4. [x] Verified:
   - `agp` (`gameplay2d::combat2d::`): 2 passed, 0 failed.
   - `autographics-auto-driver` (`window2d::tests:: studio2d::`): 48 passed, 0 failed (0 new warnings in touched files).
   - Release build: `age-2d-window.exe` and `age-2d-studio.exe` built cleanly and synced.
