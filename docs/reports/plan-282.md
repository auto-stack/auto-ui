---
plan_id: PLAN-282
status: delivered
implementation_commit: d00d849d13e1c9f7ceae530efe9ed71461f2652d
base_commit: 25257948
date: 2026-12-20
---

# PLAN-282 Delivery Report · M3.5 Spark A2R Codegen Fixes

## Summary

`PLAN-282` landed on `auto-ui` `master` at `d00d849d13e1c9f7ceae530efe9ed71461f2652d` (fast-forward merge from `plan-282-dev`). It synced `Cargo.lock` offline with `auto-lang@b7b4c0f26` (containing `PLAN-1411`), unblocked A2R emission for all three Spark flagship apps (`auto-launcher`, `auto-explorer`, `auto-os-config`), and brought `auto-launcher` to a full clean `cargo check` and `cargo build` binary link.

## What Landed

1. **`Cargo.lock`**: added local workspace path crate `ace-source-ast` (+5 lines) required by `ace-core`.
2. **`crates/auto-ui-compiler/src/ui_gen/rust.rs`**:
   - Byte-safe UTF-8 operator scan in `normalize_condition_compares` (`bytes.get(j..j + 2)`), eliminating Explorer's `'æ'` slice panic.
   - `Vec<serde_json::Value>` indexed assignment wrapping (`used[best] = 1` → `serde_json::json!(1)`).
   - Scoped `declared_locals` + `String` handler payload bindings in `rust_typed_bindings` (with `.to_int()` numeric guard), eliminating `PickCat(c)` shadowing by another arm's `Value` local.
   - Handler parameter seeding in `scan_handler_locals` and `"str_list"[i] → "str"` tracking in `scan_stmts_no_union`, fixing `HostSnapshot(payload)` nested `split`/`len`/index codegen.
3. **`crates/auto-ui-dialect/src/grammar/view.rs`**:
   - Event argument parsing support for `[index]` and `if <cond> { <then> } else { <else> }` expressions (`collection_browser.at` `Toggle`/`MsToggle`).
4. **`crates/auto-ui-tools/src/a2r_linux_pkg.rs`**:
   - `collect_front_at_files` ignores `package.at` and `pac.at` manifest files.
   - `should_auto_fallback_to_rust_ui` lets `LinuxAppEmitter::Auto` fall back to `RustUi` on `source.age.component-package-unresolved` and `a2r.emit: button ... references missing ACE handler` while keeping `CheckedA2r` strict.

## Real App Status (`--package-target spark-arm64-dev --emitter auto`)

| App | Emit | `cargo check --offline` | `cargo build --offline` | Notes |
|---|---|---|---|---|
| **Launcher** (`auto-launcher`) | PASS (`rc=0`, `rust-ui`) | **PASS (`rc=0`, 0 errors)** | **PASS (`rc=0`, linked `autonix-launcher`)** | 53 generated warnings; all 3 prior codegen blockers fixed. |
| **Explorer** (`auto-explorer`) | PASS (`rc=0`, `rust-ui`) | FAIL (`rc=101`, 196 errors) | N/A | Zero UTF-8 panic, zero `package::package` error; blocked by `PLAN-027` gates and missing runtime builtins (below). |
| **Config** (`auto-os-config/auto`) | PASS (`rc=0`, `rust-ui`) | FAIL (`rc=101`, 334 errors) | N/A | Zero `unsupported event argument 'if'`; blocked by `PLAN-027` gates and runtime/multi-store gaps (below). |

## Remaining Explicit Gaps (Follow-Up Work — Not Weakened Here)

No `PLAN-027` explicit rejection gates were weakened, and no fake `fs`/`file` runtime shims were introduced.

### Explorer (`emit-explorer`: 196 `cargo check` errors)
- **`PLAN-027` explicit rejection gates (17)**:
  - 15× `prop title not in the recognized vocabulary on <button>`
  - 1× `event onkeydown.up not in the recognized vocabulary on <col>`
  - 1× `prop disabled not in the recognized vocabulary on <button>`
- **Other categories (top counts)**:
  - Missing `fs`/`file` VM builtins and unresolved values/functions: 32× E0425 (`cannot find value`), 32× E0423 (`cannot find value`), 18× E0425 (`cannot find function`)
  - Type/cast/method mismatches: 31× E0308, 20× E0605, 15× E0599 (type), 5× E0599 (enum), 3× E0618, 3× E0277 (`+`), 3× E0277 (compare)

### Config (`emit-config`: 334 `cargo check` errors)
- **`PLAN-027` explicit rejection gates (12)**:
  - 6× `prop disabled not in the recognized vocabulary on <button>`
  - 3× `prop value not in the recognized vocabulary on <select>`
  - 2× `prop checked not in the recognized vocabulary on <input>`
  - 1× `prop text not in the recognized vocabulary on <col>`
- **Other categories (top counts)**:
  - 181× E0425 (`cannot find function`, including `__auto_wait_*` helpers such as `__auto_wait_system_info`, `__auto_wait_fetchModulesRaw`, `__auto_wait_term*`, `__auto_wait_setCellText`)
  - 36× E0609 (`no field X on type`, e.g. `key` on `DesktopPage`/`AutoTermPage`/`DaemonView`/`ConfigEditor`/`CollectionBrowser`)
  - 18× E0308 (cross-store type mismatches: `Modules` vs `DesktopCfg`/`Theme`/`Collection`/`AutoTerm`)
  - 16× E0618, 14×/12×/9× E0599 (including `.to_str()` on `i32`), 10×/4× E0061 (`api_client` arg mismatches), 8× E0277, 4× E0605, 3× E0425 (missing `List` type)

## Test Results

- `cargo test --locked --offline -p auto-ui-dialect --lib`: **89 passed, 0 failed**
- `cargo test --locked --offline -p auto-ui-compiler --lib`: **1207 passed, 0 failed, 2 ignored**
- `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan271_spark_a2r_package`: **4 passed, 0 failed**
- `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --lib`: **265 passed, 11 failed, 4 ignored** (2/2 new `a2r_linux_pkg::tests::*` pass; all 11 failures are pre-existing baseline failures outside touched files, enumerated in `docs/reviews/plan-282.md`).

## Next Steps

- Proceed to **Milestone 3 (`auto-explorer` PLAN-008)**: test real Explorer AV `Tick` with `auto-ui-tool` linked against `auto-lang@b7b4c0f26` (`PLAN-1411`) and record honest A2R status referencing this report's Explorer gaps.
- Plan follow-up `auto-ui` work for `PLAN-027` vocabulary additions (`title`/`disabled`/`value`/`checked`/`text`/`onkeydown.up`), `fs`/`file` A2R runtime builtins, and Config multi-store/`__auto_wait_*`/`api_client` lowering.
