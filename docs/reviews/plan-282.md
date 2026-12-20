---
plan_id: PLAN-282
verdict: PASS
reviewed_commit: d00d849d13e1c9f7ceae530efe9ed71461f2652d
base_commit: 25257948
date: 2026-12-20
reviewer: Antigravity
---

# PLAN-282 Review · M3.5 Spark A2R Codegen Fixes

## Verdict: PASS

Bound to implementation commit `d00d849d13e1c9f7ceae530efe9ed71461f2652d` on `auto-ui` `master` (fast-forward merged from `plan-282-dev`, base `25257948`).

## Scope & Diff Audit

Modified files (`4 files changed, 430 insertions(+), 20 deletions(-)`):
- `Cargo.lock` (+5 lines): offline sync only adds local workspace path crate `ace-source-ast` (dependency of `ace-core` from `auto-lang@b7b4c0f26`). Zero external crate version changes.
- `crates/auto-ui-compiler/src/ui_gen/rust.rs`:
  - `normalize_condition_compares` uses byte-safe `bytes.get(j..j + 2)` instead of slicing `out[j..(j + 2).min(out.len())]` across UTF-8 character boundaries.
  - Indexed assignment (`used[best] = 1`) wraps non-Value RHS in `serde_json::json!(...)` when indexing into `Vec<serde_json::Value>` (`array_locals` or `state_types`).
  - Handler arm generation saves/restores `declared_locals`, removes the dead duplicate `generate_handler_body(payload)` call, includes `StrFixed(_)|StrOwned|StrSlice` in `rust_typed_bindings`, and guards `.to_int()` numeric casts against `declared_locals[name] == "str"`.
  - `scan_handler_locals` temporarily seeds arm payload parameter types into `declared_locals` before scanning payloads, and `scan_stmts_no_union` marks `Expr::Index` into `"str_list"` as `"str"` (removing from `value_locals`).
  - Unit tests: `normalize_condition_compares_handles_multibyte_utf8_near_eq`, `launcher_codegen_fixes_json_index_asn_string_binding_and_nested_split`.
- `crates/auto-ui-dialect/src/grammar/view.rs`:
  - `parse_event_arg` supports `TokenKind::LSquare`/`RSquare` (`[index]`) and `TokenKind::If` (`if <cond> { <then> } else { <else> }`).
  - Unit test: `event_arg_if_else_and_index_parse`.
- `crates/auto-ui-tools/src/a2r_linux_pkg.rs`:
  - `collect_front_at_files` skips `package.at` and `pac.at`.
  - Extracted `should_auto_fallback_to_rust_ui(err)` used solely by `LinuxAppEmitter::Auto` to also fall back on `source.age.component-package-unresolved` and `a2r.emit: button ... references missing ACE handler` (`LinuxAppEmitter::CheckedA2r` remains strict).
  - Unit tests: `collect_front_at_files_skips_package_manifests`, `auto_fallback_matches_expected_checked_a2r_diagnostics`.

Confirmed:
- Zero `PLAN-027` explicit rejection gates (`std::compile_error!`) were weakened or removed.
- Zero debug prints or stray files.
- No changes outside `auto-ui`.

## Verification Evidence

1. **Tool build**:
   - `cargo build --locked --offline -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app` → **PASS** (`24.90s`, exit 0).
2. **Real app emit (`--package-target spark-arm64-dev --emitter auto --workspace /home/zpm/autostack/.wt/ui-282/auto-ui`)**:
   - Launcher (`/home/zpm/autostack/auto-launcher`): `rc=0` (`rust-ui`).
   - Explorer (`/home/zpm/autostack/auto-explorer`): `rc=0` (`rust-ui`, zero UTF-8 panic, zero `package::package` error).
   - Config (`/home/zpm/autostack/auto-os-config/auto`): `rc=0` (`rust-ui`, zero `unsupported event argument 'if'`).
3. **Offline compilation of emitted crates**:
   - Launcher `cargo check --offline`: **PASS** (`rc=0`, 0 errors).
   - Launcher `cargo build --offline`: **PASS** (`rc=0`, `autonix-launcher` binary linked, 53 warnings).
   - Explorer `cargo check --offline`: `rc=101`, 196 errors (17 `PLAN-027` gates + missing `fs`/`file` VM builtins + type/method gaps — documented in `docs/reports/plan-282.md`).
   - Config `cargo check --offline`: `rc=101`, 334 errors (12 `PLAN-027` gates + `__auto_wait_*` missing functions + multi-store type mismatches + missing `List` type + `api_client` arg mismatches — documented in `docs/reports/plan-282.md`).
4. **Test suites**:
   - `cargo test --locked --offline -p auto-ui-dialect --lib`: **89 passed, 0 failed**.
   - `cargo test --locked --offline -p auto-ui-compiler --lib`: **1207 passed, 0 failed, 2 ignored**.
   - `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan271_spark_a2r_package`: **4 passed, 0 failed**.
   - `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --lib`: **265 passed, 11 failed, 4 ignored**.
     - Both new `a2r_linux_pkg::tests::*` tests **PASS**.
     - All 11 failures are pre-existing/unrelated baseline failures outside touched files:
       1. `project_display_reader_tests::display_reader_v01_managed_corpus_matches_frozen_oracle`
       2. `run_vm::plan064_ace_entry_tests::ace_entry_without_ace_lane_is_named_refusal`
       3. `run_vm::plan1134_launcher_tests::topology_selection_is_explicit_and_named`
       4. `rust_ui::tests::delivery_crates_path_closure_is_complete`
       5. `rust_ui::tests::delivery_redelivery_failure_preserves_old`
       6. `rust_ui::tests::delivery_sidecar_external_path_rejected`
       7. `rust_ui::tests::ensure_workspace_lands_project_local`
       8. `rust_ui::tests::native_backend_build_publishes_its_image_and_rejects_stale_success`
       9. `rust_ui::tests::p060_coalesced_indices_execute_safe_fallbacks`
       10. `rust_ui::tests::plan842_installed_ui_source_requires_owned_and_matching_files`
       11. `vue::test_plan609_unresolved_dep_import_guard`

## Acceptance Criteria Check

- **AC-01**: PASS (`Cargo.lock` +5 lines local path crate `ace-source-ast`, `--locked --offline` build PASS).
- **AC-02**: PASS (all new tests PASS; `auto-ui-dialect` 89/89, `auto-ui-compiler` 1207/1207, `plan271` 4/4, `a2r_linux_pkg` 2/2; 11 pre-existing `auto-ui-tools` failures documented outside scope).
- **AC-03**: PASS (Launcher emit + `cargo check` + `cargo build` PASS; Explorer & Config emit PASS with exact remaining `PLAN-027`/runtime gaps honestly recorded).
- **AC-04**: PASS (diff audited, zero debug output, zero weakened `PLAN-027` gates).
- **AC-05**: Merged ff-only into `master`, archived with review and delivery report, cleanup executed in Step 4.
