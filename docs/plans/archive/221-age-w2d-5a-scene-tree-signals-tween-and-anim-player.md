---
id: 221
title: "AGE W2D-5A: agp::scene2d Hierarchy, Prefab2D, SignalBus2D, Tween2D, AnimationPlayer2D & age.game2d/2"
status: done
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-221 — AGE W2D-5A Scene Tree, Signals, Tween & AnimationPlayer Kernel

## Scope
Implement the engine runtime foundation for Godot-style hierarchical 2D scenes and general-purpose property animation in `auto-ui`:
1. `crates/autographics-prototype/src/scene2d/`:
   - `tree.rs`: Generational `NodeId`, `Transform2D`, `NodeKind2D` (`Node2D`, `Sprite2D`, `Timer2D`, `Area2D`, `PointLight2D`, `Camera2D`, `Marker2D`), `SceneNode2D`, `SceneDoc2D` (`age.scene2d/1`), `Prefab2D` (`age.prefab2d/1`) with `NodeOverride`, `SceneTree2D`.
   - `signals.rs`: `SignalPayload`, `SignalConnection`, `DispatchedSignal`, `SignalBus2D` (one-shot + automatic node disconnect on `queue_free`).
   - `tween.rs`: `TransitionType` (9) × `EaseType` (4), `TweenProp`, `TweenValue`, `Tween2D` (chain, parallel, interval, callback, loops), `TweenManager`.
   - `anim_player.rs`: `InterpolationMode`, `TrackValue` (`Float`, `Vec2`, `Color`, `SpriteRect`, `Bool`, `Method`), `AnimKeyframe`, `AnimTrack`, `AnimTrackClip`, `AnimationPlayer2D`.
   - `mod.rs`: Exports + 12+ unit tests.
2. `crates/autographics-auto-driver/src/window2d.rs`:
   - Support `"age.game2d/1"` and `"age.game2d/2"`, `scene2d` + `track_anims`, `SceneTree2D` Sprite rendering, and `InstantiatePrefab` / `TweenNode` / `PlayTrackAnim` / `EmitSignal` actions + report fields + unit tests.

## Verification
- `$env:CARGO_INCREMENTAL="0"; cargo test --manifest-path crates/autographics-prototype/Cargo.toml scene2d`
- `$env:CARGO_INCREMENTAL="0"; cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib window2d`
- `$env:CARGO_INCREMENTAL="0"; cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-2d-window --release`
- Zero warnings on `scene2d` and `window2d`.

## Verification Results
- `cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml scene2d`: 12 passed; 0 failed (0 warnings in `agp`).
- `cargo test --lib --manifest-path crates/autographics-auto-driver/Cargo.toml window2d`: 4 passed; 0 failed (0 warnings in `window2d.rs`).
- `cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-2d-window --release`: succeeded (0 warnings in `window2d.rs` / `age-2d-window.rs`).
