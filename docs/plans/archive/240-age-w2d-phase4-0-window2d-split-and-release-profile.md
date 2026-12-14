# PLAN-240: Phase 4 Step 0 — Split `window2d.rs` & Stabilize Default `--release` Profile

> **Owner**: `auto-ui` (`crates/autographics-auto-driver`)  
> **Phase / Design**: Phase 4 Step 0 (Engineering Hygiene), governed by [age-2d-phase4-scripting-studio-shipping-design.md](../design/autographics/age-2d-phase4-scripting-studio-shipping-design.md)  
> **Worktree**: `D:\autostack\auto-ui-p240` (`branch: plan-240-hygiene`)  
> **Status**: `COMPLETED`
> **Verification**: `window2d` **14/14 passed** (0 warnings in `window2d/*`), `studio2d` **12/12 passed** (0 warnings in `studio2d/*`), plain `cargo build --release --bin age-2d-window --bin age-2d-studio` (no `--config` flags) succeeded and synced cleanly.

---

## 1. Objectives

1. **Modular Split (`crates/autographics-auto-driver/src/window2d/`)**:
   - Split 5,444-line monolithic `src/window2d.rs` into focused submodules with zero public API or runtime behavior changes:
     - `window2d/schema.rs` — JSON project/action/report schemas (`GAME2D_*`, `*Doc`, `Game2dAction`, `Game2dReport`, `RaycastHitRecord`)
     - `window2d/mod.rs` — `Window2dSession` struct, constructors (`load`, `load_pck`, `load_from_source`), stepping & entity building
     - `window2d/render.rs` — `render_to_view` & GPU/compositor/baked-overlay rendering logic
     - `window2d/script.rs` — `run_script` deterministic action runner
     - `window2d/tests.rs` — all 14 `window2d` unit & GPU tests
2. **Release Build Stability (`crates/autographics-auto-driver/Cargo.toml`)**:
   - Add per-package `[profile.release.package.agp]` and `[profile.release.package.autographics-auto-driver]` (`opt-level = 1`), keeping top-level release dependencies at `opt-level = 3`, so plain `cargo build --release` completes reliably without `rustc` `0x80000003`.

## 2. Acceptance Checklist

- [x] `window2d` tests (`-- --test-threads=1`): **14/14 passed**, 0 warnings in `window2d/*`.
- [x] `studio2d` tests (`-- --test-threads=1`): **12/12 passed**, 0 warnings in `studio2d/*`.
- [x] Plain `cargo build --release --bin age-2d-window --bin age-2d-studio` (no `--config` overrides) exits 0 and binaries synced.
- [x] Archived & merged `--no-ff` to `master`, worktree cleaned up.
