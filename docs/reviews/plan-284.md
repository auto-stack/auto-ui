---
plan_id: PLAN-284
verdict: pass
review_scope: final
reviewed_commit: ae8c17182a24035b0a8d50abbd9c0843f7265c44
prior_reviewed_commit: f407129c5631da474cd7bb910b4fa44d6cf5d2b5
base_commit: 96173124
date: 2026-12-20
reviewer: Independent Read-Only Review Subagent
---

# PLAN-284 Review · M3.5 Spark A2R 多 Store、实例身份与值绑定

## Verdict: `pass`

Bound to repair commit `ae8c17182a24035b0a8d50abbd9c0843f7265c44` (direct descendant of `f407129c5631da474cd7bb910b4fa44d6cf5d2b5`, base `96173124`, clean worktree). Review was read-only (no `cargo` execution, no file edits by reviewer).

## Findings History

- **B-01 (Resolved in `ae8c1718`)**: `ast_expr_is_string` previously validated `STORE_NAMES.contains_key(store_alias)` and called unscoped `self.store_field_rust_type(field.as_str())`, risking non-deterministic `HashMap` iteration order when two stores share a field name with different types. Fixed with alias-scoped `store_field_rust_type_in(&self, store_alias: &str, field: &str) -> Option<String>`.
- **B-02 (Resolved in `ae8c1718`)**: Added `v01_scoped_store_field_type_same_store_sharing_and_unknown_alias` covering `AlphaStore.val: i32` vs `BetaStore.val: String` scoped typing, same-store sharing across `ChildOne`/`ChildTwo`, and unknown store alias non-fallback. Persisted all V-04 logs under `plan-artifacts/plan-284/auto-ui/v04-tests/`.

## Scope & Diff Audit

Modified files (`3 files changed`):
- `crates/auto-ui-compiler/src/ui_gen/rust.rs` (`f407129c` +886/-169, `ae8c1718` +15/-1): `WIDGET_STORES`, `clear_project_caches`, `child_store_sync_pairs`, `ensure_child_store_aliases`, `state_snapshot()` multi-store iteration, `component_keeps_key_prop` + 4 `"key"` strip sites, `ChildCallSite.key_expr`, `__new_uninit`/`__init_after_sync`/`__sync_keyed_children`, generation guard in `on()`, keyed `view()`, `rewrite_if_event_arg`, checkbox `Expr::Index`/`Expr::Dot` bounds-safe `json::truthy`, `to_lower`/`to_upper`/`to_str`, `e.t_rows.len()` in conditions, String-keyed `Expr::Index`, nested `Value` loop vars, alias-scoped `store_field_rust_type_in` in `ast_expr_is_string`, `is_null` on `Value`, `rhs_is_bool_call`, `View::select` style wrap.
- `crates/auto-ui-tools/src/rust_ui.rs` (+34): `WIDGET_STORES` collection in `collect_route_store_bindings`, `clear_project_caches()` at 3 project entrypoints, storeless multi-store fix (`if stores.len() == 1`) in `compile_at_file`.
- `crates/auto-ui-tools/tests/plan284_native_bindings.rs` (+570): V-01/V-02/V-03 codegen + behavioral tests with no implicit `cargo` builds (0.05s).

Confirmed: zero weakened `PLAN-027` gates (`compile_error!`), zero new debug prints, zero unintended changes, clean working tree.

## Verification Evidence

1. **Real app emit & offline check (`t01-baseline` → `r3-check`)**:
   - Config (`c1f39e59e69b`, `rust-ui`): **325 → 201** errors (0 new distinct errors; E0609 38→0, E0599 29→0, E0618 16→0, E0605 8→0, E0308 21→2, E0277 9→1, E0061 20→14, E0425 184→184).
   - Explorer (`6c265a883c51`, `rust-ui`): **161 → 155** errors (0 new distinct errors).
   - Launcher (`4ecf2e7b1366`, `rust-ui`): **0 → 0** errors; `r3-check/launcher/target/debug/autonix-launcher` verified present on disk.
2. **Test suite reconciliation (all logs persisted in `v04-tests/`)**:
   - `compiler-lib.log`: `auto-ui-compiler --lib`: **1207 passed; 0 failed; 2 ignored** (`1.26s`).
   - `integration-tests.log`:
     - `plan271_spark_a2r_package`: **4 passed; 0 failed** (`0.17s`).
     - `plan283_native_controls`: **5 passed; 0 failed** (`0.15s`).
     - `plan284_native_bindings`: **5 passed; 0 failed** (`0.05s`).
   - `tools-lib.log` (bound to `f407129c`): `auto-ui-tools --features linux-x11 --lib`: **266 passed; 10 failed; 4 ignored** (`13.15s`) — 7 exact subset of `plan-282.md` 11 baseline failures + 3 parallel-race failures (`managed_vm_ports_join_the_assignment_check`, `delivery_foreign_sibling_dirs_preserved`, `test_incremental_parse_failure_semantics`). 4 baseline failures now pass.
   - `tools-lib-replay.log`: **3 passed; 0 failed** (`15.99s`; isolated replay of the 3 parallel-race items).

## Non-Blocking Notes

- `plan284_native_bindings.rs` uses fast in-process simulation structs (`AppSim`/`Host`/`Child`) rather than compiling/running emitted Rust inside the test (Config/Explorer/Launcher crates are checked in `r3-check`).
- `__sync_keyed_children()` (`rust.rs:2512-2564`; Config `main.rs:393-450`) eagerly initializes all dynamic keyed children when `active_id` changes, causing hidden `CollectionBrowser::Init` to invoke `Collection.Init(.module_id)` even for `file` modules.
- `rewrite_if_event_arg` (`rust.rs:12975`): narrow handling for nested `e.a.b` paths, compound `&&`/`||` conditions, and `"a" + "b"` string branch quoting.
- `View::select` (`rust.rs:8096-8125`) silently drops dynamic `style`/`class` expressions.
- `ensure_child_store_aliases` (`rust.rs:578`) mutates thread-local `STORE_NAMES` (pre-existing pattern; can leak aliases across multiple widgets in the same `.at` file).
- Residual Config `r3-check` non-API errors (all pre-existing from `t01-baseline`): `src/main.rs:689` E0308 (`term_lines`), `:1092/:1667` 14× E0061 (`on_change` stubs), `:2401` E0277 (`expanded.iter_mut()`), `:2433` E0308 (`first["id"]`).

## Spec Deltas (Applied on Merge)

- `SD-01` (`docs/specs/runtime/component-and-store-instances.md`): §12 added.
- `SD-02` (`docs/specs/runtime/native-codegen-semantics.md`): UI-284 subsection added.
