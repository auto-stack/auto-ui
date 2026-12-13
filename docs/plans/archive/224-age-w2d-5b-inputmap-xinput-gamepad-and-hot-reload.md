---
id: 224
title: "AGE W2D-5B: agp::input2d InputMap, Windows XInput Gamepad, Input Buffer, HotReloadWatcher & age-2d-window"
status: done
design: ../design/autographics/age-2d-godot-parity-roadmap.md
---

# PLAN-224 — AGE W2D-5B InputMap, Gamepad & Hot Reload

## Scope
1. `crates/autographics-prototype/src/input2d/`:
   - `gamepad.rs`: `GamepadBtn`, `GamepadAxis`, `GamepadSnapshot`, `GamepadBackend`, `MockGamepadBackend`, `#[cfg(windows)] XInputGamepadBackend` (dynamic `LoadLibraryA` `xinput1_4.dll` -> `xinput9_1_0.dll` FFI, zero extra crates), `#[cfg(not(windows))] NullGamepadBackend`, `default_gamepad_backend()`.
   - `map.rs`: `InputBinding`, `InputMapDoc` (`age.inputmap/1`), `InputState2D` (`pressed`, `just_pressed`, `just_released`, `get_axis`, `get_vector`, configurable 120ms input buffer, runtime rebind + JSON roundtrip).
   - `mod.rs`: Re-exports + 10+ unit tests.
2. `crates/autographics-prototype/src/core/hot_reload.rs`:
   - `HotReloadWatcher` (`len + mtime + sha256`) returning `ReloadDelta { changed_scripts, changed_json, changed_textures }` + unit tests.
3. `crates/autographics-auto-driver/src/window2d.rs` + `src/bin/age-2d-window.rs`:
   - Wire `input_map: Option<String>`, `hot_reload: bool`, `InjectInput` / `InjectGamepad` / `TriggerHotReload`, XInput polling in window loop, and `F6` hot reload trigger.

## Verification
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml input2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml hot_reload`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo test --lib --manifest-path crates/autographics-auto-driver/Cargo.toml window2d`
- `$env:CARGO_INCREMENTAL="0"; $env:RUSTC_WRAPPER=""; cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-2d-window --release`
- Zero warnings on all new/modified modules.

## Verification Results
- `cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml input2d`: 7 passed; 0 failed (0 warnings in `agp`).
- `cargo test --lib --manifest-path crates/autographics-prototype/Cargo.toml hot_reload`: 1 passed; 0 failed (0 warnings in `agp`).
- `cargo test --lib --manifest-path crates/autographics-auto-driver/Cargo.toml window2d`: 5 passed; 0 failed (0 warnings in `window2d.rs`).
- `cargo build --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-2d-window --release`: succeeded cleanly (0 warnings in `window2d.rs` / `age-2d-window.rs`).
