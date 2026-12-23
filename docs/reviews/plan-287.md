---
plan_id: PLAN-287
verdict: PASS
review_scope: final
reviewed_commit: 33a85b2b54421597d1c7f9deee2106d29f63bf65
rebased_commit: 3a709ab1279c86ad2e7642734e776c7f409873bb
base_commit: 7bc53e1a8bdae6df391aee650b62c8499e70702b
date: 2026-12-23
reviewer: UI-287 Independent Reviewer (read-only research subagent)
---

# PLAN-287 Review · M3.5 Spark A2R rust-ui 发射器与运行时缺口修复（Notes 与 Explorer）

## Verdict: PASS (r2 Focused Re-Review)

Bound to implementation commit `33a85b2b54421597d1c7f9deee2106d29f63bf65` (rebased onto `master@c1aec39f` as `3a709ab1279c86ad2e7642734e776c7f409873bb`, `git range-diff` byte-equivalent: `a7e5fd1a = 93e20a50`, `33a85b2b = 3a709ab1`) on branch `plan-287-dev` (base `7bc53e1a8bdae6df391aee650b62c8499e70702b` on `auto-ui/master`, dependency `auto-parser/main@e7a09b4ecd`, `auto-lang@4cfe1e5ff8`, `auto-down@c4c9e89cad`, `auto-web@f5ea2536d5`).

## Review History

- **r1 (`a7e5fd1a179290f1dcc0c41fcf2bc19eb0f1dda8`) → `NEEDS_FIX`**: 3 concrete blocking findings (`B-01`, `B-02`, `B-03`), 3 non-blocking improvements (`N-01`, `N-02`, `N-04`), and SD-01 wording discrepancies.
- **r2 (`33a85b2b54421597d1c7f9deee2106d29f63bf65`) → `PASS`**: All blocking items, non-blocking improvements, SD-01 alignment, `checked-a2r` negative controls, and on-disk ARM64 ELF64 binary receipts verified clean.

## Blocking Issues Resolution Audit (`git diff a7e5fd1a..33a85b2b`)

1. **B-01 (`crates/auto-ui-compiler/src/ui_gen/rust.rs`) — RESOLVED**:
   - `active_str_list_locals`, `active_value_locals`, `active_ref_loop_vars`, and `active_loop_var_collections` are now cleared on entry and exit of `widget.handlers` arms (`rust.rs:3321-3333`), `widget.lifecycle` arms (`rust.rs:3639-3651`), and `generate_handler_body` (`rust.rs:13815-13818`, `13844-13847`; verified non-recursive).
   - Rebinding cleanup added in `StoreKind::Let` (early `Expr::Index` branch `rust.rs:14181-14182` and normal branch `rust.rs:14300`), `StoreKind::Var` (`Expr::Index` branch `rust.rs:14399-14406`), and `_` local branch (`rust.rs:14565-14580`).
   - Verified new negative-control unit test `plan287_per_arm_isolation_active_value_and_str_list_locals` (`rust.rs:25208-25249`) covers both cross-arm counterexamples (`flag` bool condition and `.items[0]` `Vec<Value>` indexing).
2. **B-02 (`crates/auto-ui-tools/src/rust_ui.rs`) — RESOLVED**:
   - `has_top_level_widget_app` (`rust_ui.rs:5451-5511`) is now a UTF-8-safe ASCII-byte lexer state machine tracking `in_line_comment` (`//`), `in_block_comment` (`/* ... */`), `in_string` (`"..."` with `\"` escapes), `brace_depth`, and `line_has_code`.
   - Verified new unit test `plan287_has_top_level_widget_app_lexer_edges` (`rust_ui.rs:12508-12525`) covers `"dir/*"\nwidget App {`, inline `/* probe */ widget App {`, multiline string containing `widget App {`, block comment containing `widget App {`, prefix collision (`widget AppHeader`), and nested widgets (`brace_depth > 0`).
3. **B-03 (`crates/auto-ui-tools/src/rust_ui.rs`) — RESOLVED**:
   - `rewrite_route_a_json_list_binding` (`rust_ui.rs:1901-1960`) clears `list_vars` at `pub fn ` / `fn ` / `pub async fn ` / `async fn ` boundaries and deduplicates pushed names.
   - `find_matching_bracket_close_paren` (`rust_ui.rs:1853-1899`) tracks bracket depth and string literals/escapes (bounds-checked), preventing premature truncation on nested `])` expressions.
   - Verified updated unit test `plan287_rewrite_route_a_json_list_binding_and_module_fn_vec_value` (`rust_ui.rs:12528-12554`) covers both nested `names[f(idx[0])]` and cross-function `f1`/`f2` isolation.

## Non-Blocking Notes

1. **N-01, N-02, N-04 — RESOLVED**: `Expr::If` `else_body` (`rust.rs:18923-18937`) now symmetrically clones non-`Copy` `self.<field>`; `already_int` (`rust.rs:18112-18116`) checks `!t.starts_with("__at_idx(")` first; `bare_fn_sig` `bool` parameter coercion (`rust.rs:18578-18583`) checks `active_value_locals`.
2. **Minor note on `StoreKind::Var` non-index fallback (`rust.rs:14491-14539`)**: Does not clear `active_value_locals`/`active_str_list_locals` if the exact same `var` name is re-declared twice inside one arm (negligible since cross-arm/lifecycle/fn isolation and `let`/index rebinding are all covered).
3. **`launcher`/`term` under `--emitter auto`**: Pre-existing `checked-a2r` rejections (`verify.ownership-required` on `l1` in `launcher`; `source.age.structure` on `List<int>` in `auto-term/app/src/front/app.at:39`) occur before `should_auto_fallback_to_rust_ui`; both pass 0 errors under `--emitter rust-ui` (consistent with OS-110). Not broadened inside PLAN-287.

## Scope & Safety Audit

- **Changed files (`git diff 7bc53e1a..33a85b2b --name-status`)**: Strictly 3 files:
  - `crates/auto-ui-compiler/src/ui_gen/rust.rs`
  - `crates/auto-ui-tools/src/rust_ui.rs`
  - `docs/specs/runtime/native-codegen-semantics.md`
- **Out-of-scope isolation**: Zero edits to product `.at` files, `auto-lang`/`auto-parser`/`auto-down`/`auto-web` sibling worktrees, `specs.json`, `a2r_linux_pkg.rs`, `CheckedA2r`, `should_auto_fallback_to_rust_ui`, or `PLAN-027` `compile_error!` gates. Zero app-name/filename-specific special-casing or stray debug prints. Zero symlinks under `/home/zpm/autostack/.wt/ui-287`.
- **RefCell borrow safety**: All `.borrow()` / `.borrow_mut()` calls on `active_ref_loop_vars`, `active_loop_var_collections`, `active_str_list_locals`, and `active_value_locals` are short-lived temporaries dropped before any recursive call.

## SD-01 Spec Delta Audit (`docs/specs/runtime/native-codegen-semantics.md:116-122`)

All 4 bullets accurately match `33a85b2b`: recursive scan + char/byte-level lexer state machine, per-function Route A rewriting + balanced bracket matching, `StoreKind::Let`/`Var`/`Op::Asn` `json::parse` `.as_array()`, `active_value_locals` in `bare_fn_sig`, `!t.starts_with("__at_idx(")` guard order, `.to_codepoint()` on `int`/unknown receivers, per-arm/lifecycle/`generate_handler_body` isolation, and symmetric `Expr::If` `then_body`/`else_body` `.clone()`.

## Verification Evidence (`verify-r2`)

- **All 6 A2R targets (`errors=0`, `0` `route A inactive`, `0` `compile_error!`, single `App`/`AppMsg`)**:
  - `notes` (`4e3d47e302`, `--emitter auto` → `rust-ui`): `emit_rc=0`, `check_rc=0`, `build_rc=0` (`1m 33s`). On-disk `autonix-notes`: `ELF 64-bit LSB pie executable, ARM aarch64`, SHA-256 `00295a9d064277f92e6f8f684ffdfb67a14a2ca5197fd94d527cf4a6d6519951` (`main.rs` `594183b171c9417c0d00c9f9b03ecef74cd246dd7caa533e638a7664d3c92573`, `Cargo.lock` `67a96d25113e4eb9d94409f17397a1727732267ada0acef962cf854f0e883e19`).
  - `explorer-origin` (`origin/main@6d99e2f13a`, `--emitter auto` → `rust-ui`): `emit_rc=0` (11 files parsed, both `plan013_*_probe.at` excluded, 0 `plan013` refs), `check_rc=0`, `build_rc=0` (`35.48s`). On-disk `autonix-explorer`: `ELF 64-bit LSB pie executable, ARM aarch64`, SHA-256 `33d61c47b73263e32bedee5dcac7047aeeb05fdb8f9b6c25d887860999d58671` (`main.rs` `b310a20f1f8bb8c980545a5487020a676db0d119469d5d24f827fb55ee9c1276`, `Cargo.lock` `b9b858c7e6727d4f24ee9563d5f8358cbb67392905e7109a3d30224cf652872a`).
  - `explorer-base` (`33bdf18296`, `--emitter auto` → `rust-ui`): `emit_rc=0`, `check_rc=0`.
  - `config` (`ebdc161c34`, `--emitter auto` → `rust-ui`): `emit_rc=0`, `check_rc=0`.
  - `launcher` (`ca9de3b285`, `--emitter rust-ui`): `emit_rc=0`, `check_rc=0`.
  - `term` (`80aabc1835`, `--emitter rust-ui`): `emit_rc=0`, `check_rc=0`.
- **Negative controls (`--emitter checked-a2r`)**:
  - `neg_notes_checked_a2r_rc=1` (`source.unsupported: view is not part of this source profile`).
  - `neg_explorer_checked_a2r_rc=1` (`source.age.component-package-unresolved: missing project component package official`).
- **Pre-commit unit tests on `33a85b2b`**:
  - `auto-ui-compiler --lib`: 1,218 passed / 0 failed / 2 ignored (`1.37s`, wall `8.75s`).
  - `auto-ui-tools --lib -- plan287 test_collect_at_files_skips_pac`: 4 passed / 0 failed (`0.04s`, wall `25.25s`).
  - `auto-ui-tools --test plan285_native_api`: 5 passed / 0 failed (`0.17s`, wall `18.67s`).
  - `auto-ui-runtime --lib -- surface_client clipboard file_drop file_hover autodown_editor`: 16 passed / 0 failed (`0.07s`, wall `31.71s`).

## Acceptance Criteria

- **AC-01**: PASS — `notes` and `explorer-base` 0 errors; persisted `autonix-notes` ARM64 ELF64 verified on disk.
- **AC-02**: PASS — `explorer-origin` closes all 5 `OS108` gaps with 0 errors; persisted `autonix-explorer` ARM64 ELF64 verified on disk; B-01..B-03 resolved.
- **AC-03**: PASS — `config`, `launcher`, `term` 0 errors; unit test suites clean on `33a85b2b`.
- **AC-04**: PASS — Independent static, diff, SD-01, negative-control, and on-disk ELF64 receipt audit passed with zero blocking issues.

## Reviewer Identity & Limits

Read-only independent static code, diff, spec-delta, negative-control, and on-disk ELF64 receipt audit conducted by `UI-287 Independent Reviewer` subagent. Merge gate (`/auto-plan:merge`) re-runs the 4 fast offline unit test suites post-rebase on the landed `master` commit.
