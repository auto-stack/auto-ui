# Plan 267: AGE 2D Phase 15 — Typed Script 3.0 FFI Host, Persistent State/Coro, LSP, DAP & Studio 8.5

> **Status**: Done
> **Design**: `d:\autostack\auto-ui\docs\design\autographics\age-2d-phase15-typed-script3-ffi-lsp-dap-design.md` (`D-2D-53`..`D-2D-57`)
> **Worktree**: `D:\autostack\auto-ui-p15` (`plan-267`)

## Goals
1. Implement `window2d/script3_host.rs`: `Script3RuntimeState`, `CoroWaitState`, `Script3WorldBridge` (`AgeGfxHost` for all 44 `node2d.*`, `vec2.*`, `state.*`, `phys2d.*`, `coro.*`, `fx2d.*` ops), RAII `Script3HostGuard`, and save/load serialization (`KvSave`/`KvLoad` + `SaveSlot`/`LoadSlot`).
2. Wire `typed_ffi: bool` on `NodeScript2dBinding`, `CAP_AGE2D_SCRIPT3` in `script_vm.rs`, per-frame coroutine stepping and bidirectional world sync in `Window2dSession`, plus `Game2dReport` Script 3.0 telemetry.
3. Implement real `Content-Length` JSON-RPC 2.0 LSP (`studio2d/script_lsp.rs`) and AutoVM `PausedRun` DAP (`studio2d/script_dap.rs`), and expose `--lsp` / `--dap` flags on `bin/age-2d-studio.rs`.
4. Upgrade `Studio 8.5` (`studio2d/{studio_ui.rs, workbench.rs, session.rs, mod.rs}`) with `StudioViewMode::ScriptIde`, script selector, inline code editor, live LSP diagnostics, breakpoint gutter, and DAP CallStack / Locals / State & Coroutine Inspector.
5. Add unit tests across `window2d::tests::` and `studio2d::`, verify zero failures and zero new warnings, build `--release` EXEs (`age-2d-window`, `age-2d-studio`), archive, and merge to `master`.

## Verification Outcomes
- `cargo test --manifest-path D:\autostack\auto-ui-p15\crates\autographics-auto-driver\Cargo.toml --lib studio2d::` → `27 passed; 0 failed` (`0` new warnings)
- `cargo test --manifest-path D:\autostack\auto-ui-p15\crates\autographics-auto-driver\Cargo.toml --lib window2d::tests:: -- --test-threads=1` → `30 passed; 0 failed` (`0` new warnings)
- `cargo build --manifest-path D:\autostack\auto-ui-p15\crates\autographics-auto-driver\Cargo.toml --release --bin age-2d-window --bin age-2d-studio` → Finished exit code `0` (`0` new warnings)
