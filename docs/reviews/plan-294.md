---
plan_id: PLAN-294
plan_revision: 1
review_scope: final
verdict: needs_fix
reviewed_commit: 30d410daff2ac06d3f97b4d5f31625154d703dac
base_commit: 3e8727dcc0e20b16b98775a77be03c41cca4b77f
branch: plan-294-dev
worktree: /home/zpm/autostack/.wt/ui-294/auto-ui
auto_lang_commit: 1675ec11f6888258e429f03bea7b424b97291d2d
date: 2026-12-26
reviewer: PLAN-294 independent final reviewer subagent (T-05; separate context; read-only implementation audit with independent test replays)
---

# PLAN-294 Review · M6 B6 · LSP 长驻工程会话与诊断持有

## Verdict: NEEDS_FIX

Bound to frozen implementation commit `30d410daff2ac06d3f97b4d5f31625154d703dac` on `plan-294-dev` (worktree `/home/zpm/autostack/.wt/ui-294/auto-ui`, parent `3e8727dcc0e20b16b98775a77be03c41cca4b77f`, `master` base `054fe4b4638af8a74a3d0902b0bef375d4e460ca`, companion `auto-lang@1675ec11f6888258e429f03bea7b424b97291d2d`). No production code, test code, `Cargo.lock`, Plan file, or sibling worktree was modified during review; only this review document is written and committed separately as documentation-only.

**Summary**: All functional, protocol, security, mutual-exclusion, hold-lifecycle, process-tree reaping, and M4/RACE compatibility checks **passed** (`m6_aace_lsp_session` 7/7, `m5_session::tests` 3/3, `m4_aace_diagnostics` 10/10, `m5_aace_component_diagnostics` 7/7, `integration_test` 4/4, `lsp_protocol_test` 4/4, `--lib` 26/28 with the 2 pre-existing Windows-path `diagnostics::tests` failures). However, **two new integration test cases breach the mandatory `<= 10.000s` per-new-case timing gate** in dev/debug profile (`test-discipline.md`), driven in part by a real async-runtime performance defect in `crates/auto-lsp/src/backend.rs` (`config.validate_runtime()` synchronously reads and BLAKE3-hashes the 6.26 MB `session-driver` binary **twice per edit** on Tokio executor threads — 60× / ~375 MB across 30 rounds) and by sequential test packing (`F-01`, `F-02`).

## Reviewer Identity & Limits

- **Actual reviewer**: separately assigned T-05 final-reviewer subagent operating in an independent conversation context, read-only against the frozen implementation commit and prepared artifacts in `P=/home/zpm/autostack/plan-artifacts/plan-294/auto-ui`. It is **not** a second human reviewer, nor a Windows/Aunix or real IDE reviewer.
- **Independent verification performed**: audited the full diff (`3e8727dc..30d410da`), all 5 changed files (`Cargo.lock`, `crates/auto-lsp/src/{lib,backend,m5_session}.rs`, `crates/auto-lsp/tests/m6_aace_lsp_session.rs`), upstream `auto_host_runtime::service_session` (`auto-lang@1675ec11f6`), `docs/specs/runtime/aace-lsp-diagnostics.md`, artifact hashes and identities, `rustfmt`, `git diff --check`, compiler warnings, and independently re-ran all Section 6 commands plus negative fail-closed, env-unset skip, isolated `--test-threads=1`, and `--test-threads=4` replays.
- **Limits**: Spark Linux ARM64 (`aarch64-unknown-linux-gnu`) only; dev/debug (`test`) profile only (`--release` not used); Windows/Aunix native selection, product default cutover (remains RACE), and real IDE extension interaction are out of scope (M8.5).

## Baseline, Dependencies & Inputs

- **Approved semantic baseline**: PLAN-294 revision 1 (`docs/plans/294-m6-aace-lsp-session.md` §0–§10), `docs/specs/runtime/aace-lsp-diagnostics.md`, `auto-lang` PLAN-1470 & PLAN-1475 (`auto_host_runtime::{service_session,service_diagnostic}`).
- **Changed set (`3e8727dc..30d410da`, 5 files, +4610/−31)**:
  - `Cargo.lock` (+1 line: `"blake3"` added under `auto-host-runtime` dependencies, matching `auto-lang@1675ec11f6`)
  - `crates/auto-lsp/src/lib.rs` (+1 line: `pub mod m5_session;`)
  - `crates/auto-lsp/src/backend.rs` (+664/−31: unified `DiagnosticsSelection`, M5 scheduler/worker/delivery/shutdown)
  - `crates/auto-lsp/src/m5_session.rs` (new, 1777 lines: M5 config/selection/mutual-exclusion, `M5SessionManager`, `admit_m5_publication`, 3 unit tests)
  - `crates/auto-lsp/tests/m6_aace_lsp_session.rs` (new, 2167 lines: 7 real-process integration tests)
- **Hygiene & build checks**:
  - `git diff --check 3e8727dc..30d410da`: clean (exit 0).
  - `rustfmt --edition 2021 --check` on `backend.rs`, `m5_session.rs`, `m6_aace_lsp_session.rs`, and `lib.rs` (stdin): clean (`RUSTFMT_4_FILES_OK`).
  - Zero symlinks in `/home/zpm/autostack/.wt/ui-294/auto-ui` outside `target/`/`.git/`.
  - Compiler warnings in touched files: **0** (only 7 pre-existing warnings in untouched `crates/auto-lsp/src/semantic_tokens.rs`).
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

## Independent Code & Security Audit

1. **Real `auto-lsp` stdio & real `M5PS/1` service reuse**: Verified `m6_aace_lsp_session.rs` drives real `env!("CARGO_BIN_EXE_auto-lsp")` over stdio against real `$P/lang-target/debug/examples/m5-project-session` via `auto_host_runtime::service_session::ServiceSessionClient` (PLAN-1475). Confirmed via `/proc/<pid>/task/*/children` + `cmdline` that a single persistent `m5-project-session` PID is reused across all edits (`v01_ordinary`, `v01_component` 3 gens, `v03_thirty_round` 30 rounds), with constant `conn_gen`, constant `session_token`, strictly increasing `seq` (`1..=30`), and zero fallback to `M4PC/1` or RACE. Both ordinary and component suites cross-check exact normalized diagnostics against real `m4-project-check` (`M4PC/1`) oracles.
2. **Real UTF-16 conversion from held snapshot source**: Verified `admit_m5_publication` (`crates/auto-lsp/src/m5_session.rs:1424-1443`) computes 0-based UTF-16 ranges directly from the held snapshot source text `&doc.content` via `auto_host_runtime::service_diagnostic::byte_span_to_utf16_range`, cross-checks `utf16 == diag.utf16`, and verifies `doc.content.get(start..end) == Some(diag.slice.as_str())`. Never regex-parses error messages. Verified on `util.at` `(0,28)..(0,34)` (`nosuch`), CRLF + CJK + emoji `(1,28)..(1,34)`, cross-file `main.at` (`hello2`), EOF empty range (`source.fstr-syntax`), and component `SelectDay(.d, .s)` `(3,42)..(3,44)` / `(3,46)..(3,48)`.
3. **Locking, async safety & blocking I/O**:
   - All child-process session I/O (`submit_check`, `cancel_submitted`, `complete_and_hold`, `shutdown_all`) runs inside `tokio::task::spawn_blocking` off async document locks.
   - Lock hierarchy is acyclic (`diag_gate` -> `documents`/`workspace_root`/`open_epochs`/`debounce_handles`/`m5_sched`; `m5_manager` is only locked inside `spawn_blocking` with no other locks held).
   - `diag_gate` (`RwLock<()>`) prevents document mutations (`open_document`, `update_document`, `close_document`, `shutdown_m5`) from racing with live snapshot re-verification and atomic per-file publication inside `deliver_m5_result`. `did_close`, superseding edits, reopen epoch advancement, and `shutdown` cleanly cancel pending/in-flight checks without stale publishes.
   - **Defect found (part of `F-01`)**: `schedule_m5_check` (`crates/auto-lsp/src/backend.rs:1573`) and `m5_worker` (`crates/auto-lsp/src/backend.rs:1686`) BOTH call `config.validate_runtime()` synchronously on the async Tokio runtime thread on **every edit**. `validate_runtime()` invokes `PreparedM5psFrontend::load`, which executes `std::fs::read(&driver_path)` + `blake3::hash(&exe_bytes)` over the full 6.26 MB `session-driver` executable. Across 30 continuous edits, this performs 60 full-file reads and unoptimized debug BLAKE3 hashes (~375 MB) on the async executor thread, driving `v03_thirty_round` over the 10.000s gate.
4. **Mutual exclusion & fail-closed config**: Verified `DiagnosticsSelection::resolve` (`m5_session.rs:307-327`) rejects any simultaneous M4+M5 configuration (including partial/invalid combinations) with `m5.config/conflict`, launches 0 subprocesses (verified with executable sentinel in `v04`), and never falls back to RACE or M4. Incomplete M5 (`m5.config/incomplete`), config mismatch (`m5.config/frontend-config-mismatch`), and wrong/tampered identity (`m5.config/frontend-identity-mismatch`) fail closed. Verified `textDocument/documentSymbol`, `textDocument/completion`, `workspace/symbol`, and `textDocument/hover` never launch an M5 session or increment `executed`.
5. **Hold lifecycle & process-tree cleanup**: Verified every round of `v03_thirty_round` immediately releases the previous hold (`holds=1 results=1` across rounds 2–30), healthy shutdown achieves `final_stats=(sessions=0 results=0 holds=0 refs=0 rows=0 bytes=0)` with `exit_code=Some(0)`, `confirmed_releases=30`, `confirmed_closes=1`, `unreachable_releases=0`, `unreachable_closes=0`, `snap_removed=true`. Verified old `ResultHold` survives read-only across newer `check()` replacement, `close_session()`, and non-final local owner release, releasing remotely only on final local owner drop. Verified timeout (`m5.service/blocked`) and external SIGKILL (`m5.service/disconnected`) reap both service and grandchild process trees, reconnect with strictly increasing `conn_gen` (`1 -> 2 -> 3`), and leave 0 lingering processes and empty `$P/tmp` / `snap_base`.
6. **No execution privilege & no implicit builds**: Audited all `Command::new` / `spawn` calls in `crates/auto-lsp/src/` and `crates/auto-lsp/tests/m6_aace_lsp_session.rs`. Zero `cargo`/`rustc`/build fallbacks exist; zero user Auto execution paths exist (`v02` verifies side-effect marker file is never created).

## Findings

### F-01 (Blocking — `needs_fix`): `v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` exceeds `<= 10.000s` gate + redundant 6.26 MB `session-driver` hashing per edit on async runtime

- **Violated criterion / invariant**: `test-discipline.md` ("Every new test case must complete in `<=10.000` seconds"; review must return `needs_fix` for any new case exceeding 10s) and PLAN-294 §5.2 (avoid blocking I/O on async LSP handlers).
- **Affected case ID & source**:
  - `m6_aace_lsp_session::v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` (`crates/auto-lsp/tests/m6_aace_lsp_session.rs:1528-1727`)
  - `Backend::schedule_m5_check` (`crates/auto-lsp/src/backend.rs:1573`) & `Backend::m5_worker` (`crates/auto-lsp/src/backend.rs:1686`) -> `M5Config::validate_runtime` (`crates/auto-lsp/src/m5_session.rs:372-421`)
- **Baseline / profile / command**:
  - Commit `30d410daff2ac06d3f97b4d5f31625154d703dac`, `auto-lang@1675ec11f6`, dev/debug (`test`) profile, `--offline --locked -j 4`, `RUSTC_WRAPPER=""`.
  - Replay: `M6_AACE_UI=1 M5PS_TOOL="$M5PS_TOOL" ... cargo test -q --offline --locked -j 4 -p auto-lsp --test m6_aace_lsp_session v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources -- --nocapture --test-threads=1`
- **Expected vs actual duration**:
  - Expected: `<= 10.000s` (with comfortable margin in both isolated and 4-thread runs).
  - Actual: **`10.051s`** isolated (`--test-threads=1`), **`10.490s`** default parallel suite run, **`10.512s`** (`--test-threads=4`).
- **Root cause**:
  1. On every edit, `backend.rs` calls `config.validate_runtime()` twice synchronously on the async Tokio executor (`schedule_m5_check` L1573 and `m5_worker` L1686). Each call runs `PreparedM5psFrontend::load`, which reads the entire 6.26 MB `session-driver` binary from disk and computes an unoptimized debug BLAKE3 hash (~60 full reads/hashes = ~375 MB across 30 rounds).
  2. `v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` packs two distinct scenarios sequentially into one test: Part A (30 continuous `auto-lsp` edits, ~9s) plus Part B (spawning a separate `ServiceSessionClient` for old `ResultHold` read-only survival across replacement & close, ~1s).
- **Minimal repair & follow-up check**:
  1. Avoid redundant full 6.26 MB `session-driver` re-hashing on every edit when a validated `PreparedM5psFrontend` is already live: run lightweight identity/manifest/metadata preflight (preserving mid-session `IDENTITY`/`MANIFEST`/file-change tamper detection and `m5.config/frontend-*` error reporting) and run full `validate_runtime()` off async executor threads (`spawn_blocking`) at startup, initial spawn, reconnect, or metadata change.
  2. Split Part B (`ResultHold` read-only survival across replacement & session close until last local owner release) into its own dedicated test function in `m6_aace_lsp_session.rs` without removing any rounds or assertions from Part A (keep all 30 rounds and every assertion).
  3. Re-run `m6_aace_lsp_session` in dev/debug (`-j 4`, both `--test-threads=1` for affected cases and full `--test-threads=4` suite) and verify every case finishes well below `10.000s`, plus verify `v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good` still catches mid-session `IDENTITY` tampering and `m5_session::tests::runtime_preflight_validates_tool_manifest_identity_config_and_driver` still catches tampered `session-driver` bytes.

### F-02 (Blocking — `needs_fix`): `v01_component_single_session_three_generations_and_m4pc_parity` exceeds `<= 10.000s` under `--test-threads=4`

- **Violated criterion / invariant**: `test-discipline.md` (`<= 10.000s` per new test case in dev/debug profile).
- **Affected case ID & source**:
  - `m6_aace_lsp_session::v01_component_single_session_three_generations_and_m4pc_parity` (`crates/auto-lsp/tests/m6_aace_lsp_session.rs:803-936`, specifically L872-878).
- **Baseline / profile / command**:
  - Commit `30d410daff2ac06d3f97b4d5f31625154d703dac`, `auto-lang@1675ec11f6`, dev/debug (`test`) profile, `--offline --locked -j 4`, `RUSTC_WRAPPER=""`.
  - Replay: `M6_AACE_UI=1 ... cargo test -q --offline --locked -j 4 -p auto-lsp --test m6_aace_lsp_session -- --nocapture --test-threads=4`
- **Expected vs actual duration**:
  - Expected: `<= 10.000s`.
  - Actual: **`9.863s`** default parallel run, **`9.877s`** isolated (`--test-threads=1`), **`10.089s`** (`--test-threads=4`).
- **Root cause**:
  - At `m6_aace_lsp_session.rs:872-878`, the test runs `oracle_m4pc_diagnostics` (one-shot `m4-project-check` for `rules-age-component-v1`, ~7.7s alone in dev/debug) synchronously in series between Gen 2 and Gen 3 of the 3-generation `m5-project-session` flow (~2.1s), instead of spawning the independent `M4PC/1` component oracle concurrently at the start of the test (as `v01_ordinary` already does with `std::thread::scope` for its 4 M4PC oracles).
- **Minimal repair & follow-up check**:
  1. Launch the independent `oracle_m4pc_diagnostics` thread (`rules-age-component-v1`, `COMP_SELECTDAY_BAD`) concurrently at the start of `v01_component_single_session_three_generations_and_m4pc_parity` and join it to assert `got_bad == oracle_bad` after Gen 2/Gen 3 completes — keeping the exact same single-session 3-generation `good -> bad -> repaired` LSP flow AND the exact same independent `M4PC/1` oracle check, cutting wall time from ~9.9–10.1s down to ~7.8s.
  2. Re-run `v01_component_single_session_three_generations_and_m4pc_parity` isolated (`--test-threads=1`) and full `m6_aace_lsp_session` (`--test-threads=4`) in dev/debug (`-j 4`), confirming `<= 10.000s`.

### Non-Blocking Notes

1. **Strict `per_file_counts` inventory equality in `admit_m5_publication`**: `crates/auto-lsp/src/m5_session.rs:1390-1406` validates every `doc` in `current.docs` is present in `completed.per_file_counts` with matching count, and iterates only `current.docs` when building `publications`. Adding `if completed.per_file_counts.len() != current.docs.len()` would additionally reject any unexpected extra 0-count file entry returned by a buggy/malicious server.
2. **Unused public helper**: `M5SessionManager::release_active_hold_and_reset` (`m5_session.rs:1164`) is currently unused by `backend.rs` and tests (acceptable as part of the manager API, no compiler warning because it is `pub`).
3. **Plan §9 / frontmatter status**: `docs/plans/294-m6-aace-lsp-session.md` remains at its `drafting` revision on `plan-294-dev`; work/merge bookkeeping should update status/receipts cleanly when closing out.

## Acceptance & Evidence Map

| AC | Status | Verified Path & Evidence |
|---|---|---|
| AC-01 | **NEEDS_FIX** (`F-02`) | Functionally PASS: real `auto-lsp` + real `m5-project-session` continuous ordinary 2-file edits (bad `util.at` `(0,28)..(0,34)`, CRLF/CJK/emoji `(1,28)..(1,34)`, cross-file `main.at`, EOF empty range, final clear) and component 3-gen (`SelectDay(.d,.s)` `(3,42)..(3,44)` & `(3,46)..(3,48)` -> clear) match independent `M4PC/1` oracles with stable PID, constant `conn_gen`/`session_token`, increasing `seq`, untouched disk. Blocked by `F-02` (`v01_component` `10.089s > 10.000s` under `--test-threads=4`). |
| AC-02 | **PASS** | `v02_negative_controls_stale_reopen_same_version_bytes_cancel_and_no_exec` (4.352s) & `v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good` (6.498s) verify late stale gen (`rc=13`), close silent + same-version reopen epoch advancement & clear, same-version byte drift (`rc=18`), explicit cancel (`Cancelled`), wrong/tampered identity, cross-workspace rejection (`m5.request/cross-project`), separate per-workspace connections, corrupt header/BLAKE3 frame rejection + reconnect recovery, and zero user-code execution. |
| AC-03 | **NEEDS_FIX** (`F-01`) | Functionally PASS: 30-round continuous editing maintains `holds=1 results=1`, healthy shutdown yields `sessions=0 results=0 holds=0 refs=0 rows=0 bytes=0` (`exit_code=Some(0)`), old `ResultHold` survives read-only until final owner release, timeout/SIGKILL reap process trees (including grandchild `sleep 30`) and reconnect with advancing `conn_gen` (`1->2->3`), disconnected shutdown logs `responsive=false` with 0 lingering procs and empty `snap_base`. Blocked by `F-01` (`v03_thirty_round` `10.051s` isolated / `10.490s` default / `10.512s` 4-thread `> 10.000s`, plus redundant per-edit 6.26 MB driver hashing on async runtime). |
| AC-04 | **PASS** (pending T-06 merge) | Legacy `m4_aace_diagnostics` 10/10 PASS (9.26s), `m5_aace_component_diagnostics` 7/7 PASS (8.39s), default RACE `integration_test` 4/4 & `lsp_protocol_test` 4/4 PASS, `--lib` 26/28 (only the 2 pre-existing Windows-path `diagnostics::tests` failures), `v04` mutual exclusion/missing-fields/config-mismatch fail-closed with 0 subprocesses, index/completion/hover launch 0 sessions, `M6_AACE_UI=1` with `M5PS_TOOL` unset fails closed (`PREPARATION MISSING`, exit 101), `M6_AACE_UI` unset prints explicit `SKIP`. SD-01 publication owned by T-06 merge. |

## Measured Independent Replays (Session Report)

- **Profile & concurrency**: dev/debug (`test` profile `[unoptimized + debuginfo]`), `--offline --locked -j 4`, `RUSTC_WRAPPER=""`, `TMPDIR="$P/tmp"`.
- **Machine occupancy check**: Checked `ps aux` before replays; one concurrent build job from `plan-1481` (`rustc` on `/home/zpm/autostack/.wt/lang-1481/auto-lang`, ~1–2 cores on this 20-core host) was active during the runs; zero competing `auto-ui`, `auto-lsp`, `m5-project-session`, or `m4-project-check` processes existed. Post-run check confirmed `ZERO_LINGERING_PROCS` and empty `$P/tmp`.

### Module / Target Summary

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| Build check (`--no-run --lib --test m6_aace_lsp_session --test m4_aace_diagnostics --test m5_aace_component_diagnostics --test integration_test --test lsp_protocol_test`) | PASS (0 warnings in touched files; 7 pre-existing in `semantic_tokens.rs`) | unobserved (cached) | n/a | n/a | n/a | <1.0s |
| `m5_session::tests` (`--lib m5_session::tests`) | **PASS 3/3** (0 failed, 0 ignored, 25 filtered) | ~0.28s | included in tests | 0.26s | included in tests | 0.54s |
| `m6_aace_lsp_session` (`M6_AACE_UI=1`, default threads) | **PASS 7/7** (0 failed, 0 ignored; **1 case >10s**: `v03_thirty_round` `10.490s`) | ~0.30s | included in tests | 10.49s | included in tests | 10.79s |
| `m6_aace_lsp_session` (`M6_AACE_UI=1`, `--test-threads=4`) | **PASS 7/7** (0 failed, 0 ignored; **2 cases >10s**: `v01_component` `10.089s`, `v03_thirty_round` `10.512s`) | ~0.31s | included in tests | 14.83s | included in tests | 15.14s |
| `m6_aace_lsp_session` isolated `v03_thirty_round` (`--test-threads=1`) | **PASS 1/1** (6 filtered; **>10s**: `10.051s`) | unobserved | included in tests | 10.05s | included in tests | ~10.35s |
| `m6_aace_lsp_session` isolated `v01_component` (`--test-threads=1`) | **PASS 1/1** (6 filtered; `9.877s`) | unobserved | included in tests | 9.88s | included in tests | ~10.18s |
| `m6_aace_lsp_session` fail-closed (`M6_AACE_UI=1`, `M5PS_TOOL` unset, 1 case) | **EXPECTED FAIL 0/1** (`PREPARATION MISSING: M5PS_TOOL is unset`, exit 101; 6 filtered) | ~0.28s | included in tests | 0.00s | included in tests | 0.28s |
| `m6_aace_lsp_session` env-unset (`M6_AACE_UI` unset) | **PASS 7/7 explicit SKIP** (all 7 printed `SKIP`) | ~0.28s | included in tests | 0.00s | included in tests | 0.28s |
| `m4_aace_diagnostics` (`M4_AACE_LSP=1`, `rules-v1`) | **PASS 10/10** (0 failed, 0 ignored; max case `8.989s`) | ~0.27s | included in tests | 8.99s | included in tests | 9.26s |
| `m5_aace_component_diagnostics` (`M4_AACE_LSP=1`, `rules-age-component-v1`) | **PASS 7/7** (0 failed, 0 ignored; max case `8.125s`) | ~0.26s | included in tests | 8.13s | included in tests | 8.39s |
| Default RACE `--test integration_test --test lsp_protocol_test` (all M4/M5/M6 env unset) | **PASS 8/8** (`integration_test` 4/4, `lsp_protocol_test` 4/4) | ~0.26s | included in tests | 0.00s | included in tests | 0.26s |
| Default RACE `--lib` (all M4/M5/M6 env unset) | **26 passed, 2 pre-existing FAIL** (`diagnostics::tests::module_ids_are_relative_flattened_paths` & `synthetic_package_follows_the_root_directory_name`, Windows-path assertions documented in `docs/specs/runtime/aace-lsp-diagnostics.md` L69) | ~0.28s | included in tests | 0.51s | included in tests | 0.79s |

### Added New Cases Inventory (10 new cases: 3 unit + 7 integration)

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / `<=10s` gate |
|---|---|---|---|---|
| `m5_session::tests::selection_parses_disabled_valid_invalid_and_mutual_exclusion` | Env parsing for disabled/incomplete/relative/bad-identity/bad-timeout/valid M5 config and `DiagnosticsSelection::resolve` M4+M5 mutual exclusion (`m5.config/conflict`). | dev/debug | `<0.01s` (3-test lib subset total `0.26s`) | PASS (`<= 10.000s`) |
| `m5_session::tests::runtime_preflight_validates_tool_manifest_identity_config_and_driver` | `M5Config::validate_runtime` accepts valid synthetic prepared frontend and rejects wrong identity, wrong config, and tampered `session-driver` bytes. | dev/debug | `<0.01s` (3-test lib subset total `0.26s`) | PASS (`<= 10.000s`) |
| `m5_session::tests::mock_blocked_and_disconnected_service_reap_and_invalidate` | Hanging mock service (`sleep 30` grandchild) times out (`Blocked { reaped: true }`) and reaps grandchild PID; exiting mock yields `Disconnected { reaped: true }`; snaps cleaned. | dev/debug | `~0.25s` (3-test lib subset total `0.26s`) | PASS (`<= 10.000s`) |
| `m6_aace_lsp_session::v01_ordinary_two_file_continuous_edits_utf16_and_m4pc_parity` | Real `auto-lsp` + persistent `m5-project-session` (`rules-v1`): 6 continuous steps (`util.at` `(0,28)..(0,34)`, CRLF/CJK/emoji `(1,28)..(1,34)`, cross-file `main.at`, EOF `source.fstr-syntax`, repair clear), stable PID/`conn_gen`/`session_token`, increasing `seq`, parallel 4-step `M4PC/1` oracle parity, untouched disk, zero-stats shutdown. | dev/debug | `7.283s` (default) / `7.366s` (`-t 4`) | PASS (`<= 10.000s`) |
| `m6_aace_lsp_session::v01_component_single_session_three_generations_and_m4pc_parity` | Real `auto-lsp` + persistent `m5-project-session` (`rules-age-component-v1`): single-session 3 gens (`GOOD -> BAD SelectDay(.d,.s) (3,42)..(3,44) & (3,46)..(3,48) -> GOOD clear`), `M4PC/1` oracle parity, stable PID, increasing `seq`, zero-stats shutdown. | dev/debug | `9.863s` (default) / `9.877s` (isolated) / **`10.089s`** (`-t 4`) | **NEEDS_FIX (`F-02`)** |
| `m6_aace_lsp_session::v02_negative_controls_stale_reopen_same_version_bytes_cancel_and_no_exec` | Real `auto-lsp` close silent + same-version reopen recovery + same-version byte change + no side-effect execution; direct `M5SessionManager` + `admit_m5_publication` stale gen (`rc=13`), byte drift (`rc=18`), cancel (`Cancelled`), reopened epoch, wrong frontend. | dev/debug | `4.352s` (default) / `4.313s` (`-t 4`) | PASS (`<= 10.000s`) |
| `m6_aace_lsp_session::v02_wrong_identity_cross_workspace_and_corrupted_response_preserve_last_good` | Startup wrong identity (0 procs, no fallback); cross-workspace refusal (`m5.request/cross-project`); mid-session `IDENTITY` tamper + restore; 2-workspace isolated connections; relay-injected `corrupt-header` & `corrupt-digest` preserving last good + reconnect recovery. | dev/debug | `6.498s` (default) / `6.736s` (`-t 4`) | PASS (`<= 10.000s`) |
| `m6_aace_lsp_session::v03_thirty_round_continuous_editing_holds_and_zero_terminal_resources` | 30 continuous `good->bad->repaired` rounds over real `auto-lsp` + single persistent PID (`holds=1 results=1`, `confirmed_releases=30`, `final_stats=0`, `exit_code=Some(0)`) + separate `ServiceSessionClient` old `ResultHold` read-only survival across replacement & session close until last local owner release. | dev/debug | **`10.490s`** (default) / **`10.051s`** (isolated) / **`10.512s`** (`-t 4`) | **NEEDS_FIX (`F-01`)** |
| `m6_aace_lsp_session::v03_timeout_crash_reconnect_invalidation_and_process_tree_reap` | Relay-injected timeout + grandchild `sleep 30` reap (`m5.service/blocked`), reconnect (`conn_gen 1->2`), external SIGKILL disconnect (`m5.service/disconnected`) + zombie reap + reconnect (`conn_gen 2->3`), disconnected shutdown (`responsive=false`, 0 descendants), explicit `invalidate_and_reconnect`. | dev/debug | `5.262s` (default) / `5.295s` (`-t 4`) | PASS (`<= 10.000s`) |
| `m6_aace_lsp_session::v04_config_mutual_exclusion_missing_fields_and_index_completion_no_session` | Mutual exclusion M4+M5 (`m5.config/conflict`), missing fields (`m5.config/incomplete`), config mismatch (`m5.config/frontend-config-mismatch`) with sentinel proving 0 subprocesses & no RACE fallback; live session `completion`/`documentSymbol`/`workspace/symbol`/`hover` spawn 0 sessions & trigger 0 checks. | dev/debug | `2.516s` (default) / `2.590s` (`-t 4`) | PASS (`<= 10.000s`) |

## Frozen Document Delta (SD-01 Readiness)

- **Proposed specification delta**: `SD-01` (`modify` `docs/specs/runtime/aace-lsp-diagnostics.md`, `supersedes_spec_components: [docs/specs/runtime/aace-lsp-diagnostics.md]`, `new_spec_components: []`, `touched_goals: []`).
- **Readiness assessment**: `docs/specs/runtime/aace-lsp-diagnostics.md` is untouched in the work commit (publication belongs to T-06 merge). Its existing section layout cleanly accommodates adding the `M5PS/1` persistent session contract:
  1. Explicit startup configuration `AUTO_LSP_M5_PROJECT_SESSION_{TOOL,FRONTEND,IDENTITY,CONFIG,SNAP_ROOT,TIMEOUT_MS}` (default 15s, `1..=30000` ms) and M4/M5 mutual exclusion (`m5.config/conflict`, 0 subprocesses, no RACE/M4 fallback).
  2. Per-`(workspace_root, config, frontend_dir, frontend_identity)` persistent session separation, `ServiceHealth` (`Responsive`/`Blocked`/`Disconnected`), and connection invalidation/reconnect with strictly increasing `connection_gen`.
  3. Publication admission identity (`conn_gen`, invalidation liveness, `AceImplChoice::Auto` / `aace`, `session_token`, monotonic `seq`, `request_id`, full document set/versions/open epochs/bytes, package/config/frontend identity, `auto.service-diagnostic/1` correlation, `PublishIntent`, and held-source UTF-16 span projection).
  4. Result hold immediate replacement release, read-only survival until last local owner release, `didClose`/cancel/shutdown invalidation, process-tree reaping, and zero-resource healthy shutdown accounting.
- No writes to legacy `specs.json` exist.

## Next Action & Pending Closeout Gates

1. **Bounded repair (`work`)**: Resolve `F-01` and `F-02` on `plan-294-dev` (eliminate redundant per-edit 6.26 MB `session-driver` hashing on async Tokio threads, split `v03` Part B hold-survival into its own test case, and run `v01_component`'s independent `M4PC/1` oracle concurrently with the 3-generation `M5PS/1` session flow).
2. **Focused re-review (`review`)**: Independently verify the repair diff, re-run affected cases (`--test-threads=1` and full `m6_aace_lsp_session` with `--test-threads=4`), verify mid-session tamper & driver corruption negative controls remain intact, and verify all new cases complete comfortably `<= 10.000s`.
3. **Merge closeout (`T-06 merge`, pending final `pass`)**: Full affected test union on an idle host, land onto `auto-ui/master`, publish `SD-01` into `docs/specs/runtime/aace-lsp-diagnostics.md`, write `docs/reports/plan-294.md`, update `docs/design/autoui/m3-linux-runtime-and-delivery.md` M6 B6 table and `docs/plans/README.md`, hand off adoption commit to `auto-lang` SVC-14, archive PLAN-294, and clean worktree + artifacts.
