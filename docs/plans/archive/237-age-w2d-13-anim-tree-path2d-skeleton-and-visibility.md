# PLAN-237: AGE Wave 2D-13 — AnimationTree2D, Path2D/Curve2D, Skeleton2D Depth & Visibility Culling

> **Owner**: `auto-ui` (`autographics-prototype`, `autographics-auto-driver`)  
> **Phase / Design**: Phase 3 Wave 3 (`W2D-13`), governed by [age-2d-phase3-godot-deep-parity-design.md](../design/autographics/age-2d-phase3-godot-deep-parity-design.md)  
> **Worktree**: `D:\autostack\auto-ui-w2d13` (`branch: plan-237-w2d13`)  
> **Status**: `DONE`

---

## 1. Objectives

1. **`AnimationTree2D` (`scene2d/anim_tree.rs`)**: `BlendSpace1D`, `BlendSpace2D`, `AnimStateMachine2D` with crossfade transitions, `AnimBoneMask`, `OneShot`, `Add2`, `TimeScale`.
2. **`Path2D` / `Curve2D` (`scene2d/path2d.rs`)**: Cubic Bezier spline with arc-length LUT baking (`Curve2D::bake`) and `PathFollow2D` loop/tangent progression.
3. **Scene Visibility & Remote Transform (`scene2d/tree.rs`)**: `VisibleOnScreenNotifier2D`, `VisibleOnScreenEnabler2D`, `RemoteTransform2D`, `Bone2DNode`, plus `SceneTree2D::update_visibility_notifiers` & `sync_remote_transforms`.
4. **Skeleton Depth & GPU Skinning (`render2d/skeleton2d.rs`)**: `min_angle`/`max_angle` joint limits, `CcdIk2d`, `LookAtIk2d`, `JiggleChain2d` physics chains, and `SkinnedMesh2dPipeline` wgpu textured triangle-list renderer.
5. **Runtime & CLI (`window2d.rs`)**: Integrate all W2D-13 features into `Game2dProjectDoc`, `Game2dAction`, `Game2dReport`, `render_to_view`, and `test_w2d13_anim_tree_path_jiggle_and_visibility`.

---

## 2. File Plan

- `crates/autographics-prototype/src/scene2d/anim_tree.rs` *(NEW)*
- `crates/autographics-prototype/src/scene2d/path2d.rs` *(NEW)*
- `crates/autographics-prototype/src/scene2d/{mod.rs,tree.rs}`
- `crates/autographics-prototype/src/render2d/skeleton2d.rs`
- `crates/autographics-auto-driver/src/window2d.rs`

---

## 3. Acceptance Checklist & Verification

- [x] `agp` unit tests (`cargo test --lib -- --test-threads=1`): **153 passed; 0 failed**, 0 warnings in modified/new modules.
- [x] `window2d` unit tests (`cargo test --lib window2d -- --test-threads=1`): **12 passed; 0 failed**, 0 warnings in `window2d.rs`.
- [x] `age-2d-window --release` builds cleanly and syncs.
- [x] Plan archived to `docs/plans/archive/`, merged `--no-ff` to `master`, worktree removed.
