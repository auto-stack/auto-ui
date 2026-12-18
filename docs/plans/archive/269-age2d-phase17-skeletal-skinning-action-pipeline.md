# Plan 269: AGE 2D Phase 17 — 骨骼蒙皮与商业级动作管线增强 (`AGE Studio 9.5`, `D-2D-63`..`D-2D-67`)

> **Status**: Done
> **Repo**: `d:\autostack\auto-ui` (`plan-269`)
> **Design**: [age-2d-phase17-skeletal-skinning-action-pipeline-design.md](../../design/autographics/age-2d-phase17-skeletal-skinning-action-pipeline-design.md)

## Scope & Deliverables
1. **`D-2D-63` & `D-2D-64` (`autographics-prototype/src/render2d/skeleton2d.rs`)**:
   - `SkinVertex4d` & `SkinnedMeshAsset2d`: 4-bone weighted skinning, subdivided quad & `Polygon2D` (`ear_clip_triangulate`) auto-mesh generation, capsule distance auto weight binding, interactive `paint_weight`, heatmap color helper.
   - `TwoBoneIk2d::apply_to_skeleton_clamped`, `FabrikIk2d::apply_to_chain_clamped`, serializable `IkConstraintStack2d` (`TwoBone`, `Fabrik`, `Ccd`, `LookAt`) with blend weights & joint limit enforcement.
2. **`D-2D-65`..`D-2D-67` (`autographics-prototype/src/gameplay2d/action_timeline.rs`)**:
   - `CombatBoxTrack2d` / `BoxKeyframe2d` frame-level `Hitbox`/`Hurtbox`/`Guardbox` with active interpolation, `iframe_ranges` / `cancel_ranges` / `parry_ranges`.
   - `BonePoseTrack2d`, `RootMotionTrack2d` (with loop-wrap & `facing_x` delta extraction), `ActionVfxCue2d` (`Afterimage`, `SlashRibbon`, `WeaponTrail`), `ActionTimelineClip2d`, and `ActionTimelinePlayer2d`.
3. **Runtime Integration (`autographics-auto-driver/src/window2d/`)**:
   - Backward-compatible `SkinnedMesh2dDoc` (`auto_grid`, `auto_polygon`, up to 4 bone weights), `ik_stacks`, `action_clips`, collision-safe Root Motion consumer, weapon trail rendering, `SetIkTarget` / `PlayActionClip` actions & `HostScriptCmd` verbs.
4. **`AGE Studio 9.5` Rig & Action Workbench (`autographics-auto-driver/src/studio2d/`)**:
   - `RigActionEditor2d` (`rig_action_editor.rs`), `StudioViewMode::RigAction` (`Rig9.5` button in `top_row2`, `dock_top_h == 80.0` preserved), weight heatmap + bone + IK crosshair + Hitbox/Hurtbox/Guardbox + RootMotion trajectory + SlashRibbon viewport overlays, `.action.json` save, and scripted `Studio2dAction` + `Studio2dReport` telemetry.

## Verification Outcome
- `cargo test --manifest-path ... --lib skeleton2d::`: `7 passed; 0 failed` (`0` warnings).
- `cargo test --manifest-path ... --lib action_timeline::`: `1 passed; 0 failed` (`0` warnings).
- `cargo test --manifest-path ... --lib window2d::tests::test_p17`: `1 passed; 0 failed` (`0` new warnings).
- `cargo test --manifest-path ... --lib studio2d::`: `29 passed; 0 failed` (`0` new warnings).
- `cargo build --release --bin age-2d-studio --bin age-2d-window`: exited `0` (synced to both release dirs).
