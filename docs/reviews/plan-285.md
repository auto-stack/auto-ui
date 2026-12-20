---
plan_id: PLAN-285
verdict: PASS
reviewed_commit: 0cff70ea
base_commit: bf7b0578
date: 2026-12-20
reviewer: UI-285 Independent Reviewer (read-only research subagent)
---

# PLAN-285 Review · M3.5 Spark A2R API 等待适配与双应用编译验收

## Verdict: PASS

Bound to implementation commit `0cff70ea` on branch `codex/ui-285` (base `bf7b0578` on `auto-ui` `master`; earlier planning baseline in §4 was `auto-ui` `a257c045`, `auto-lang` `05360e463`, actual execution used `auto-lang` `73ed430ba`, `auto-down` `48cd962`, `auto-web` `10db131`).

## Blocking Issues

*(none)*

## Non-Blocking Notes

1. **Stale pre-final `v01/*-rust-ui` emits**: `v01/explorer-rust-ui` and `v01/config-rust-ui` predated `v01/tool-build-final.log` (`tool_sha256=0f120813f237c20ab049cbca7b9074ddd5516fa8c6d2e1119480170e72dfff35`). Refreshed in T-06 freeze step to verify exact `auto` == `rust-ui` parity.
2. **Endpoint-name-specific rewrites**: `crates/auto-ui-tools/src/rust_ui.rs` (`download_cards`) and `crates/auto-ui-compiler/src/ui_gen/rust.rs` (`groupOfModule`, `fs_delete`) contain targeted patches keyed by endpoint name. Safe and non-masking; follow-up candidate for generalization.
3. **`native_term.rs` helper doc alignment**: `image_thumb` returns `String::new()` (Explorer guards calls with `Env.track() == "vm"`); `process_spawn` calls `.spawn()` and returns `0` immediately rather than waiting for exit status. Documented accurately in SD-01.
4. **Parallel `auto-ui-tools --lib` env/cwd flakiness**: In parallel execution (263 passed, 13 failed, 4 ignored), `test_gen_015_notes_rust` hit a leaked `AUTO_DELIVERY_SOURCE_ROOT` from a concurrent test. All 5 non-baseline failures pass individually on replay (0 new regressions).
5. **Baseline vs actual revisions**: §4 cites `auto-ui` `a257c045` / `auto-lang` `05360e463`; actual execution sits on `auto-ui` `bf7b0578` (`0cff70ea`) / `auto-lang` `73ed430ba` (PLAN-1413). Both recorded here and in `docs/reports/plan-285.md`.

## Scope & Safety Audit

- Files modified (strictly inside `auto-ui`, `5 files changed, 2711 insertions(+), 95 deletions(-)`):
  - `crates/auto-ui-compiler/src/ui_gen/rust.rs`
  - `crates/auto-ui-runtime/src/lib.rs`
  - `crates/auto-ui-runtime/src/native_term.rs` (new)
  - `crates/auto-ui-tools/src/rust_ui.rs`
  - `crates/auto-ui-tools/tests/plan285_native_api.rs` (new)
- Zero weakened `PLAN-027` `compile_error!` rejection gates; zero changes to `LinuxAppEmitter::CheckedA2r` strict refusal.
- Zero stray `eprintln!`/`println!`/`dbg!`/`format!("{...:?}")` hacks in production diff.
- `native_term.rs` fails closed (`0`/`false`/`-1`/`true`/empty `Vec`) when no external engine library or provider is installed or handle is invalid/freed.
- Read-only repos verified clean: `auto-explorer@9324b65`, `auto-get@0b49579`, `auto-os-config@ffb8f9b`, `auto-launcher@326fd8b`, `auto-lang@73ed430ba`, worktree `auto-lang@73ed430ba`.
- Zero symlinks under `/home/zpm/.codex/worktrees/ui-285`.

## Verification Evidence

- **V-01**: All 5 fresh-dir builds (`explorer-auto`, `config-auto`, `launcher-auto`, `explorer-rust-ui`, `config-rust-ui`) passed `emit` (0 `route A inactive` markers), `cargo check --offline` (0 errors), `cargo build --locked --offline`, `readelf -h` (`ELF64 / DYN / AArch64`), and `sha256sum` verification (`a2r_lib_rs_sha256` == `src/main.rs`). Negative controls: Explorer & Config `--emitter checked-a2r` refused (`rc=1`, zero fallback); `002-counter --emitter checked-a2r` succeeded (`checked-a2r`); backend-mutation freshness (`"alpha"` → `"beta"`) changed `source_sha256` (`bb167371...` → `6ffdbb98...`) and `a2r_lib_rs_sha256` (`51ccd97c...` → `43f5ed15...`).
- **V-02**: Compiled-and-executed probe (`v02/run3.log`) passed: freshness `alpha -> beta`, Explorer `fs_list`/`fs_text` with single-eval Chinese args (`tags 17, 29`), Explorer missing `AUTO_GET_DAEMON` (`{"ok":false,"error":"service_unconfigured","message":""}`), Config `setCellText` targeted JSON mutation, `system_info`/`fetchModulesRaw` error distinction, and Config `termSpawn` fail-closed (`h=0`) + live provider lifecycle (`termSpawn`/`termRows`/`termFree`, `h=1`).
- **V-03**:
  - `auto-ui-compiler --lib`: **1207 passed, 0 failed, 2 ignored** (1.26s).
  - Integration tests: `plan271` **4/4**, `plan283` **5/5**, `plan284` **5/5**, `plan285` **5/5**.
  - `rust_ui::tests::merged_api_client_route_a_wins_for_scalar_contract`: **1/1** (retest).
  - `auto-ui-tools --features linux-x11 --lib`: 3 of `plan-282.md`'s 11 baseline failures now PASS; 8 remain baseline; 5 parallel-only failures (`merged_api_client_route_a_wins_for_scalar_contract`, `review738_r5_lock_binding_state_machine`, `review751_empty_lock_identity_matrix`, `test_gen_015_notes_rust`, `test_incremental_parse_failure_semantics`) all PASS individually.

## Acceptance Criteria

- **AC-01**: PASS
- **AC-02**: PASS
- **AC-03**: PASS
- **AC-04**: PASS (SD-01 & SD-02 aligned with verified code and evidence)
- **AC-05**: Pending freeze parity refresh (`*-rust-ui`), ff-only merge, report, archive, S5b roadmap update, and guarded cleanup.
