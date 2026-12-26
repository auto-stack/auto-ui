---
plan_id: PLAN-294
plan_revision: 1
review_scope: final
verdict: pass
reviewed_commit: 05733f3413eb034eb94f9affda5c1a4c70e0366d
prior_reviewed_commit: 30d410daff2ac06d3f97b4d5f31625154d703dac
prior_review_commit: 88e6faf5194d46e8fc88f9f0f216025f35cc6671
base_commit: 3e8727dcc0e20b16b98775a77be03c41cca4b77f
branch: plan-294-dev
worktree: /home/zpm/autostack/.wt/ui-294/auto-ui
auto_lang_commit: 1675ec11f6888258e429f03bea7b424b97291d2d
date: 2026-12-26
reviewer: PLAN-294 independent final reviewer subagent (T-05; separate context; read-only implementation audit with independent test replays)
---

# PLAN-294 Review · M6 B6 · LSP 长驻工程会话与诊断持有

## Verdict: PASS (Final Re-Review)

Bound to frozen implementation commit `05733f3413eb034eb94f9affda5c1a4c70e0366d` on `plan-294-dev` (worktree `/home/zpm/autostack/.wt/ui-294/auto-ui`, parent review doc commit `88e6faf5194d46e8fc88f9f0f216025f35cc6671`, initial implementation commit `30d410daff2ac06d3f97b4d5f31625154d703dac`, plan base `3e8727dcc0e20b16b98775a77be03c41cca4b77f`, `master` base `054fe4b4638af8a74a3d0902b0bef375d4e460ca`, companion `auto-lang@1675ec11f6888258e429f03bea7b424b97291d2d`). No production code, test code, `Cargo.lock`, Plan file, or sibling worktree was modified during review; only this review document is updated and committed separately as documentation-only.

**Review History**:
- **Review #1 (`30d410da` -> docs commit `88e6faf5`)**: `needs_fix` — all functional/security/protocol checks passed, but two blocking findings (`F-01`, `F-02`) breached the mandatory `<= 10.000s` per-new-case gate (`v03_thirty_round`: `10.051s` isolated / `10.490s` default / `10.512s` `-t 4`, caused by redundant synchronous 6.26 MB `session-driver` BLAKE3 hashing twice per edit on Tokio async threads + Part A/B sequential packing; `v01_component`: `9.877s` isolated / `10.089s` `-t 4`, caused by running the ~7.7s `M4PC/1` component oracle sequentially inside the 3-gen test).
- **Focused Re-Review #2 (`88e6faf5..05733f34`)**: **`pass`** — `F-01`, `F-02`, and non-blocking note #1 are cleanly resolved. All 8 integration tests in `m6_aace_lsp_session` pass `<= 8.430s` (max `8.205s` default, `8.430s` `--test-threads=4`, `5.210s` isolated for 30-round continuous editing, `1.404s` isolated for old-hold read-only survival, `8.084s` isolated for 3-gen component + `M4PC/1` oracle parity), all 3 unit tests in `m5_session::tests` pass in `0.26s` (including new cache-reuse and mid-session tamper assertions), zero new compiler warnings, `rustfmt` & `git diff --check` clean, zero lingering processes, and all prior unaffected M4/M5-component/RACE/fail-closed evidence remains valid.

## Reviewer Identity & Limits

- **Actual reviewer**: separately assigned T-05 final-reviewer subagent operating in an independent conversation context, read-only against the frozen implementation commits (`30d410da` in Review #1; `05733f34` in Re-Review #2) and prepared artifacts in `P=/home/zpm/autostack/plan-artifacts/plan-294/auto-ui`. It is **not** a second human reviewer, nor a Windows/Aunix or real IDE reviewer.
- **Independent verification performed**:
  - Review #1: full diff `3e8727dc..30d410da`, all 5 changed files, upstream `auto_host_runtime::service_session` (`auto-lang@1675ec11f6`), `docs/specs/runtime/aace-lsp-diagnostics.md`, artifact hashes/identities, `rustfmt`, `git diff --check`, warnings, and all Section 6 commands + negative fail-closed & skip replays.
  - Re-Review #2: full repair diff `88e6faf5..05733f34` (3 files, +233/−31), `ValidatedFrontendCache` tamper-invalidation audit, `rustfmt --edition 2021 --check` on all 4 `.rs` files, `git diff --check`, compiler warnings audit, `m5_session::tests`, isolated `--exact --test-threads=1` runs of all 3 modified/split tests, full `m6_aace_lsp_session` in both default and `--test-threads=4` modes, post-run lingering process & `$P/tmp` check, and `.wt/ui-294/auto-lang` clean check.
- **Limits**: Spark Linux ARM64 (`aarch64-unknown-linux-gnu`) only; dev/debug (`test`) profile only (`--release` not used); Windows/Aunix native selection, product default cutover (remains RACE), and real IDE extension interaction are out of scope (M8.5).

## Baseline, Dependencies & Inputs

- **Approved semantic baseline**: PLAN-294 revision 1 (`docs/plans/294-m6-aace-lsp-session.md` §0–§10), `docs/specs/runtime/aace-lsp-diagnostics.md`, `auto-lang` PLAN-1470 & PLAN-1475 (`auto_host_runtime::{service_session,service_diagnostic}`).
- **Cumulative code diff (`3e8727dc..05733f34`, excluding `docs/reviews/plan-294.md`)**:
  - `Cargo.lock` (+1 line: `"blake3"` added under `auto-host-runtime` dependencies, matching `auto-lang@1675ec11f6`)
  - `crates/auto-lsp/src/lib.rs` (+1 line: `pub mod m5_session;`)
  - `crates/auto-lsp/src/backend.rs` (unified `DiagnosticsSelection`, M5 scheduler/worker/delivery/shutdown, `spawn_blocking` startup & Phase-1 `validate_and_submit_check` off Tokio async threads)
  - `crates/auto-lsp/src/m5_session.rs` (M5 config/selection/mutual-exclusion, `FileStamp` + `ValidatedFrontendCache` + `validate_or_reuse_frontend`, `M5SessionManager`, `admit_m5_publication` with strict `per_file_counts.len() == current.docs.len()`, 3 unit tests)
  - `crates/auto-lsp/tests/m6_aace_lsp_session.rs` (8 real-process integration tests)
- **Hygiene & build checks (verified at `05733f34`)**:
  - `git diff --check 88e6faf5..05733f34`: clean (exit 0).
  - `rustfmt --edition 2021 --check` on `backend.rs`, `m5_session.rs`, `m6_aace_lsp_session.rs`, and `lib.rs` (stdin): clean (`RUSTFMT_OK`).
  - Zero symlinks in `/home/zpm/autostack/.wt/ui-294/auto-ui` outside `target/`/`.git/`.
  - Compiler warnings in touched files: **0** (only pre-existing warnings in untouched `crates/auto-lsp/src/semantic_tokens.rs` and `stdlib_index.rs` test import).
- **Sibling read-only worktrees under `/home/zpm/autostack/.wt/ui-294/` (all verified 0-dirty clean)**:
  - `auto-lang`: `1675ec11f6888258e429f03bea7b424b97291d2d` (0 dirty)
  - `auto-down`: `ec81459e1beb996235032d3f077124276cb858ab` (0 dirty)
  - `auto-web`: `f5ea2536d59ec9147fb449eab28cabcbab81c5ae` (0 dirty)
  - `auto-parser`: `1f0973b43a43837f3229ef71b751ac5a1a14ff1c` (0 dirty)
- **Prepared tools & frontends (`P=/home/zpm/autostack/plan-artifacts/plan-294/auto-ui`)**:
  - `M5PS_TOOL` (`$P/lang-target/debug/examples/m5-project-session`): sha256 `48c86140fd71080f1a3fddd67c59e0c03bcf30fa7383d045154b7228b07e5d8e`
  - `M4PC_TOOL` (`$P/lang-target/debug/examples/m4-project-check`): sha256 `556c4533807c3201c13ea3e716ff53f11ec121511f54957a9a8a65b0467c042f`
  - `M5PS_FRONTEND` (`rules-v1`): identity `4b38015fd11b4257bc96d8532992e506ec2f44bb63f570d641bced7ee6ffe07c`, `session-driver` 6,260,112 bytes (`d1150fd4…`)
  - `M5PS_COMPONENT_FRONTEND` (`rules-age-component-v1`): identity `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456`, `session-driver` 6,182,040 bytes (`acf21a26…`)
  - `ORD_DIR` (`m4pc-frontend`, `rules-v1`): identity `d7aba38612bd0ff7c4a90e70ebbb66281cd5728c0744e01bffa6aca7d61a9e17`
  - `COMP_DIR` (`m4pc-frontend-component`, `rules-age-component-v1`): identity `1da2f35d68ba6a0fc4635781c6f5276d4ea380203f3aabc769c017ea7ab2f124`

## Independent Code, Repair & Security Audit

1. **Repair verification (`F-01` resolved)**:
   - `crates/auto-lsp/src/backend.rs`: removed both synchronous `config.validate_runtime()` calls from async Tokio handlers (`initialized`, `schedule_m5_check`, `m5_worker`). `initialized()` now runs `validate_or_reuse_frontend` inside `tokio::task::spawn_blocking`, and `m5_worker` Phase 1 runs `validate_and_submit_check` inside `tokio::task::spawn_blocking` off both async and document locks.
   - `crates/auto-lsp/src/m5_session.rs`: `ValidatedFrontendCache` records `(frontend_dir, config, expected_identity, tool_path, tool_stamp, identity_bytes, manifest_bytes, driver_stamp, prepared)` where `FileStamp` checks `(len, modified, ino, dev)` on Unix. On every edit, `validate_or_reuse_frontend` verifies exact bytes of `IDENTITY` and `MANIFEST` plus `FileStamp` of `tool` and `session-driver`. Any mismatch — or any reconnect (`validate_and_submit_check` clears `frontend_cache = None` when `needs_reconnect` is true) or `invalidate_and_reconnect` — invalidates the cache and performs a full `config.validate_runtime()` (including full BLAKE3 hash of `session-driver`).
   - Mid-session tamper resistance confirmed in both unit tests (`m5_session::tests::runtime_preflight_validates_tool_manifest_identity_config_and_driver` catches both `IDENTITY` and `session-driver` tampering with `m5.config/frontend-corrupt`) and real LSP integration (`v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good` catches mid-session `IDENTITY` tampering and recovers after restore).
   - `crates/auto-lsp/tests/m6_aace_lsp_session.rs`: `v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` retains all 30 continuous rounds and every assertion (`5.210s` isolated, `6.164s` default, `5.805s` `-t 4`), while Part B is cleanly separated into `v03_old_hold_read_only_survival_across_replace_and_close` (`1.404s` isolated, `1.451s` default, `1.483s` `-t 4`).
2. **Repair verification (`F-02` resolved)**:
   - `v01_component_single_session_three_generations_and_m4pc_parity` (`m6_aace_lsp_session.rs:816-925`) spawns the independent `M4PC/1` component oracle (`oracle_m4pc_diagnostics` on `rules-age-component-v1`, `COMP_SELECTDAY_BAD`) on a background thread at test entry and joins it after Gen 3 to assert `got_bad == oracle_bad`, preserving the exact 3-generation single-session `GOOD -> BAD -> GOOD` LSP flow, stable PID, constant `conn_gen`/`session_token`, increasing `seq` (`1,2,3`), untouched disk, and zero-stats shutdown. Elapsed time dropped to `8.084s` isolated / `8.205s` default / `8.430s` `--test-threads=4`.
3. **Non-blocking note #1 resolved**:
   - `admit_m5_publication` (`m5_session.rs:1514-1520`) now enforces `completed.per_file_counts.len() == current.docs.len()`, rejecting any unexpected extra file entry from the service.
4. **Core invariants (verified in Review #1 and unchanged/strengthened in Re-Review #2)**:
   - Real `auto-lsp` stdio <-> real persistent `m5-project-session` via `auto_host_runtime::service_session` (stable PID, constant `conn_gen`/`session_token`, monotonic `seq`, zero fallback to `M4PC/1` or RACE).
   - Real UTF-16 span conversion from held snapshot source via `byte_span_to_utf16_range` + exact slice verification.
   - Acyclic lock hierarchy (`diag_gate` -> document/scheduler locks; `m5_manager` only inside `spawn_blocking`); zero stale publishes across edits, `didClose`, reopen, or `shutdown`.
   - Mutual exclusion (`m5.config/conflict`), fail-closed config, zero subprocesses on invalid/conflict, zero sessions launched by index/completion/hover, zero implicit builds, and zero user-code execution privilege.

## Findings Resolution Summary

| ID | Review #1 (`30d410da`) | Re-Review #2 (`05733f34`) |
|---|---|---|
| `F-01` | Blocking (`v03_thirty_round` `10.051s` isolated / `10.490s` default / `10.512s` `-t 4` + redundant 6.26 MB `session-driver` hashing twice per edit on async runtime) | **CLOSED / VERIFIED**: `ValidatedFrontendCache` + `spawn_blocking` off async runtime + Part B split into `v03_old_hold_read_only_survival_across_replace_and_close`; `v03_thirty_round` now **`5.210s`** isolated / **`6.164s`** default / **`5.805s`** `-t 4`; `v03_old_hold` now **`1.404s`** isolated / **`1.451s`** default / **`1.483s`** `-t 4`. |
| `F-02` | Blocking (`v01_component` `9.877s` isolated / `10.089s` `-t 4`, synchronous `M4PC/1` oracle in series) | **CLOSED / VERIFIED**: independent `M4PC/1` component oracle runs concurrently with 3-gen `M5PS/1` LSP session; `v01_component` now **`8.084s`** isolated / **`8.205s`** default / **`8.430s`** `-t 4`. |
| Note #1 | Non-blocking (`per_file_counts.len() == current.docs.len()`) | **CLOSED / VERIFIED** (`m5_session.rs:1514-1520`). |

Remaining non-blocking notes for T-06 merge:
1. `M5SessionManager::release_active_hold_and_reset` (`m5_session.rs`) remains an unused `pub` helper method (zero warnings, acceptable public manager API).
2. `docs/plans/294-m6-aace-lsp-session.md` remains at its `drafting` revision on `plan-294-dev`; T-06 merge/bookkeeping should fold work/review receipts cleanly when delivering and archiving.

## Acceptance & Evidence Map

| AC | Status | Verified Path & Evidence |
|---|---|---|
| AC-01 | **PASS** | `v01_ordinary_two_file_continuous_edits_utf16_and_m4pc_parity` (`6.917s` / `6.738s` `-t 4`) & `v01_component_single_session_three_generations_and_m4pc_parity` (`8.084s` isolated / `8.205s` default / `8.430s` `-t 4`) verify real `auto-lsp` + persistent `m5-project-session` continuous ordinary 2-file edits (`util.at` `(0,28)..(0,34)`, CRLF/CJK/emoji `(1,28)..(1,34)`, cross-file `main.at`, EOF empty range, repair clear) and component 3-gen (`SelectDay(.d,.s)` `(3,42)..(3,44)` & `(3,46)..(3,48)` -> clear) with independent `M4PC/1` oracle parity, stable PID, constant `conn_gen`/`session_token`, increasing `seq`, untouched disk, and zero-stats shutdown. |
| AC-02 | **PASS** | `v02_negative_controls_stale_reopen_same_version_bytes_cancel_and_no_exec` (`3.903s` / `4.002s` `-t 4`) & `v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good` (`5.953s` / `5.782s` `-t 4`) verify late stale gen (`rc=13`), silent `didClose` + same-version reopen epoch advancement & clear, same-version byte drift (`rc=18`), explicit cancel (`Cancelled`), startup wrong identity & mid-session `IDENTITY` tamper + restore, cross-workspace refusal (`m5.request/cross-project`), isolated per-workspace connections, corrupt header/BLAKE3 frame rejection + reconnect recovery, and zero user-code execution. |
| AC-03 | **PASS** | `v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` (`5.210s` isolated / `6.164s` default / `5.805s` `-t 4`), `v03_old_hold_read_only_survival_across_replace_and_close` (`1.404s` isolated / `1.451s` default / `1.483s` `-t 4`), and `v03_timeout_crash_reconnect_invalidation_and_process_tree_reap` (`4.866s` / `4.485s` `-t 4`) verify 30-round continuous editing (`holds=1 results=1`, `confirmed_releases=30`, `final_stats=0`, `exit_code=Some(0)`), old `ResultHold` read-only survival until final owner release, timeout/SIGKILL process-tree reaping (including grandchild `sleep 30`), reconnect `conn_gen` advancement (`1->2->3`), disconnected shutdown (`responsive=false`), zero lingering procs, and empty `snap_base`/`$P/tmp`. |
| AC-04 | **PASS** (T-06 merge owns closeout) | `v04_config_mutual_exclusion_missing_fields_and_index_completion_no_session` (`2.525s` / `2.357s` `-t 4`) + `m5_session::tests` (`3/3`, `0.26s`) verify mutual exclusion (`m5.config/conflict`), missing fields, config/identity/driver tamper rejection with 0 subprocesses & no RACE fallback, and index/completion/hover launching 0 sessions. Unaffected Review #1 (`30d410da`) evidence retained: `m4_aace_diagnostics` 10/10 PASS (`9.26s`), `m5_aace_component_diagnostics` 7/7 PASS (`8.39s`), default RACE `integration_test` 4/4 & `lsp_protocol_test` 4/4 (`0.26s`), `--lib` 26/28 (only the 2 pre-existing Windows-path `diagnostics::tests` failures), fail-closed missing `M5PS_TOOL` (exit 101), and env-unset explicit `SKIP`. SD-01 publication owned by T-06 merge. |

## Measured Independent Replays (Session Report)

- **Profile & concurrency**: dev/debug (`test` profile `[unoptimized + debuginfo]`), `--offline --locked -j 4`, `RUSTC_WRAPPER=""`, `TMPDIR="$P/tmp"`.
- **Machine occupancy check**: Checked `ps aux` before both Review #1 and Re-Review #2; one competing `plan-1481` `rustc` process (~1 core on this 20-core host) was active during both runs; zero competing `auto-ui`, `auto-lsp`, `m5-project-session`, or `m4-project-check` processes existed. Post-run check confirmed `ZERO_LINGERING_PROCS` and empty `$P/tmp`.

### Module / Target Summary

| Test module / actual scope | Baseline | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|---|
| Build check (`--no-run --lib --test m6_aace_lsp_session`) | **`05733f34` (Re-Review #2)** | PASS (0 warnings in touched files; pre-existing warnings only in untouched `semantic_tokens.rs` / `stdlib_index.rs`) | 0.26s | n/a | n/a | n/a | ~0.30s |
| `m5_session::tests` (`--lib m5_session::tests`) | **`05733f34` (Re-Review #2)** | **PASS 3/3** (0 failed, 0 ignored, 25 filtered) | ~0.27s | included in tests | 0.26s | included in tests | 0.53s |
| `m6_aace_lsp_session` isolated `--exact` (`v03_thirty_round`, `-t 1`) | **`05733f34` (Re-Review #2)** | **PASS 1/1** (7 filtered; **`5.210s <= 10.000s`**) | unobserved | included in tests | 5.21s | included in tests | ~5.50s |
| `m6_aace_lsp_session` isolated `--exact` (`v03_old_hold`, `-t 1`) | **`05733f34` (Re-Review #2)** | **PASS 1/1** (7 filtered; **`1.404s <= 10.000s`**) | unobserved | included in tests | 1.40s | included in tests | ~1.70s |
| `m6_aace_lsp_session` isolated `--exact` (`v01_component`, `-t 1`) | **`05733f34` (Re-Review #2)** | **PASS 1/1** (7 filtered; **`8.084s <= 10.000s`**) | unobserved | included in tests | 8.08s | included in tests | ~8.38s |
| `m6_aace_lsp_session` (`M6_AACE_UI=1`, default threads) | **`05733f34` (Re-Review #2)** | **PASS 8/8** (0 failed, 0 ignored; max case **`8.205s <= 10.000s`**) | ~0.28s | included in tests | 8.21s | included in tests | 8.49s |
| `m6_aace_lsp_session` (`M6_AACE_UI=1`, `--test-threads=4`) | **`05733f34` (Re-Review #2)** | **PASS 8/8** (0 failed, 0 ignored; max case **`8.430s <= 10.000s`**) | ~0.31s | included in tests | 11.29s | included in tests | 11.60s |
| `m6_aace_lsp_session` (`M6_AACE_UI=1`, default & `-t 4` — **prior Review #1 retained**) | `30d410da` (Review #1) | PASS 7/7 functionally; **2 cases >10s** (`v03_thirty_round` `10.051s` iso / `10.490s` def / `10.512s` `-t 4`; `v01_component` `10.089s` `-t 4`) -> `F-01`/`F-02` | ~0.30s | included in tests | 10.49s / 14.83s | included in tests | 10.79s / 15.14s |
| `m6_aace_lsp_session` fail-closed (`M6_AACE_UI=1`, `M5PS_TOOL` unset) | `30d410da` (reused, unaffected) | **EXPECTED FAIL 0/1** (`PREPARATION MISSING: M5PS_TOOL is unset`, exit 101) | ~0.28s | included in tests | 0.00s | included in tests | 0.28s |
| `m6_aace_lsp_session` env-unset (`M6_AACE_UI` unset) | `30d410da` (reused, unaffected) | **PASS 7/7 explicit SKIP** (all printed `SKIP`) | ~0.28s | included in tests | 0.00s | included in tests | 0.28s |
| `m4_aace_diagnostics` (`M4_AACE_LSP=1`, `rules-v1`) | `30d410da` (reused, unaffected) | **PASS 10/10** (0 failed, 0 ignored; max case `8.989s`) | ~0.27s | included in tests | 8.99s | included in tests | 9.26s |
| `m5_aace_component_diagnostics` (`M4_AACE_LSP=1`, `rules-age-component-v1`) | `30d410da` (reused, unaffected) | **PASS 7/7** (0 failed, 0 ignored; max case `8.125s`) | ~0.26s | included in tests | 8.13s | included in tests | 8.39s |
| Default RACE `--test integration_test --test lsp_protocol_test` (env unset) | `30d410da` (reused, unaffected) | **PASS 8/8** (`integration_test` 4/4, `lsp_protocol_test` 4/4) | ~0.26s | included in tests | 0.00s | included in tests | 0.26s |
| Default RACE `--lib` (env unset) | `30d410da` (reused, unaffected) | **26 passed, 2 pre-existing FAIL** (`diagnostics::tests` Windows-path assertions documented in `docs/specs/runtime/aace-lsp-diagnostics.md` L69) | ~0.28s | included in tests | 0.51s | included in tests | 0.79s |

### Added New Cases Inventory at `05733f34` (11 new cases: 3 unit + 8 integration — ALL `<= 10.000s`)

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds (`05733f34`) | Result / `<=10s` gate |
|---|---|---|---|---|
| `m5_session::tests::selection_parses_disabled_valid_invalid_and_mutual_exclusion` | Env parsing for disabled/incomplete/relative/bad-identity/bad-timeout/valid M5 config and `DiagnosticsSelection::resolve` M4+M5 mutual exclusion (`m5.config/conflict`). | dev/debug | `<0.01s` (3-test subset total `0.26s`) | **PASS** (`<= 10.000s`) |
| `m5_session::tests::runtime_preflight_validates_tool_manifest_identity_config_and_driver` | `M5Config::validate_runtime` and `M5SessionManager::validate_or_reuse_frontend` cache hit, wrong identity/config, and mid-session `IDENTITY` & `session-driver` tamper rejection (`m5.config/frontend-corrupt`). | dev/debug | `<0.01s` (3-test subset total `0.26s`) | **PASS** (`<= 10.000s`) |
| `m5_session::tests::mock_blocked_and_disconnected_service_reap_and_invalidate` | Hanging mock service (`sleep 30` grandchild) times out (`Blocked { reaped: true }`) and reaps grandchild PID; exiting mock yields `Disconnected { reaped: true }`; snaps cleaned. | dev/debug | `~0.25s` (3-test subset total `0.26s`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v01_ordinary_two_file_continuous_edits_utf16_and_m4pc_parity` | Real `auto-lsp` + persistent `m5-project-session` (`rules-v1`): 6 continuous steps (`util.at` `(0,28)..(0,34)`, CRLF/CJK/emoji `(1,28)..(1,34)`, cross-file `main.at`, EOF `source.fstr-syntax`, repair clear), stable PID/`conn_gen`/`session_token`, increasing `seq`, parallel 4-step `M4PC/1` oracle parity, untouched disk, zero-stats shutdown. | dev/debug | `6.917s` (default) / `6.738s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v01_component_single_session_three_generations_and_m4pc_parity` | Real `auto-lsp` + persistent `m5-project-session` (`rules-age-component-v1`): single-session 3 gens (`GOOD -> BAD SelectDay(.d,.s) (3,42)..(3,44) & (3,46)..(3,48) -> GOOD clear`), concurrent independent `M4PC/1` oracle parity, stable PID, increasing `seq` (`1,2,3`), untouched disk, zero-stats shutdown. | dev/debug | `8.084s` (isolated) / `8.205s` (default) / `8.430s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v02_negative_controls_stale_reopen_same_version_bytes_cancel_and_no_exec` | Real `auto-lsp` silent `didClose` + same-version reopen recovery + same-version byte change + no side-effect execution; direct `M5SessionManager` + `admit_m5_publication` stale gen (`rc=13`), byte drift (`rc=18`), cancel (`Cancelled`), reopened epoch, wrong frontend. | dev/debug | `3.903s` (default) / `4.002s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good` | Startup wrong identity (0 procs, no fallback); cross-workspace refusal (`m5.request/cross-project`); mid-session `IDENTITY` tamper + restore; 2-workspace isolated connections; relay-injected `corrupt-header` & `corrupt-digest` preserving last good + reconnect recovery. | dev/debug | `5.953s` (default) / `5.782s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` | 30 continuous `good->bad->repaired` rounds over real `auto-lsp` + single persistent PID (`holds=1 results=1`, `confirmed_releases=30`, `confirmed_closes=1`, `remote_checks=30`, `final_stats=0`, `exit_code=Some(0)`, `snap_removed=true`). | dev/debug | `5.210s` (isolated) / `6.164s` (default) / `5.805s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v03_old_hold_read_only_survival_across_replace_and_close` | Direct `ServiceSessionClient` old `ResultHold` read-only survival across newer `check()` replacement, `close_session()`, and first local owner release (`LocalOwnerReleased`), releasing remotely only on final local owner release (`RemoteReleased`) with zero final stats. | dev/debug | `1.404s` (isolated) / `1.451s` (default) / `1.483s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v03_timeout_crash_reconnect_invalidation_and_process_tree_reap` | Relay-injected timeout + grandchild `sleep 30` reap (`m5.service/blocked`), reconnect (`conn_gen 1->2`), external SIGKILL disconnect (`m5.service/disconnected`) + zombie reap + reconnect (`conn_gen 2->3`), disconnected shutdown (`responsive=false`, 0 descendants), explicit `invalidate_and_reconnect`. | dev/debug | `4.866s` (default) / `4.485s` (`-t 4`) | **PASS** (`<= 10.000s`) |
| `m6_aace_lsp_session::v04_config_mutual_exclusion_missing_fields_and_index_completion_no_session` | Mutual exclusion M4+M5 (`m5.config/conflict`), missing fields (`m5.config/incomplete`), config mismatch (`m5.config/frontend-config-mismatch`) with sentinel proving 0 subprocesses & no RACE fallback; live session `completion`/`documentSymbol`/`workspace/symbol`/`hover` spawn 0 sessions & trigger 0 checks. | dev/debug | `2.525s` (default) / `2.357s` (`-t 4`) | **PASS** (`<= 10.000s`) |

## Frozen Document Delta (SD-01 Readiness)

- **Proposed specification delta**: `SD-01` (`modify` `docs/specs/runtime/aace-lsp-diagnostics.md`, `supersedes_spec_components: [docs/specs/runtime/aace-lsp-diagnostics.md]`, `new_spec_components: []`, `touched_goals: []`).
- **Readiness assessment**: Ready for T-06 merge publication. `docs/specs/runtime/aace-lsp-diagnostics.md` cleanly supports adding the `M5PS/1` persistent session contract covering:
  1. Explicit startup configuration `AUTO_LSP_M5_PROJECT_SESSION_{TOOL,FRONTEND,IDENTITY,CONFIG,SNAP_ROOT,TIMEOUT_MS}` (default 15s, `1..=30000` ms) and M4/M5 mutual exclusion (`m5.config/conflict`, 0 subprocesses, no RACE/M4 fallback).
  2. Per-`(workspace_root, config, frontend_dir, frontend_identity)` persistent session separation, metadata-validated frontend reuse (`ValidatedFrontendCache` with full re-hash on any metadata/content tamper or reconnect), `ServiceHealth` (`Responsive`/`Blocked`/`Disconnected`), and connection invalidation/reconnect with strictly increasing `connection_gen`.
  3. Publication admission identity (`conn_gen`, invalidation liveness, `AceImplChoice::Auto` / `aace`, `session_token`, monotonic `seq`, `request_id`, full document set/versions/open epochs/bytes, strict `per_file_counts` inventory match, package/config/frontend identity, `auto.service-diagnostic/1` correlation, `PublishIntent`, and held-source UTF-16 span projection).
  4. Result hold immediate replacement release, read-only survival until last local owner release, `didClose`/cancel/shutdown invalidation, process-tree reaping, and zero-resource healthy shutdown accounting.
- Zero writes to legacy `specs.json`.

## Pending Closeout Gates (T-06 merge)

- Verify frozen commit `05733f3413eb034eb94f9affda5c1a4c70e0366d` (plus docs-only final review commit) passes the full affected test union (`m6_aace_lsp_session`, `m4_aace_diagnostics`, `m5_aace_component_diagnostics`, default RACE `--lib`/`integration_test`/`lsp_protocol_test`) on an idle host in dev/debug profile (`-j 4`).
- Land onto `auto-ui/master`, publish `SD-01` into `docs/specs/runtime/aace-lsp-diagnostics.md`, write `docs/reports/plan-294.md`, update `docs/design/autoui/m3-linux-runtime-and-delivery.md` M6 B6 table and `docs/plans/README.md`, hand off adoption commit to `auto-lang` SVC-14, archive PLAN-294, and clean worktree + artifacts per repository guardrails.
