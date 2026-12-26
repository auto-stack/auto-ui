---
plan_id: PLAN-296
plan_revision: 1
review_scope: final
verdict: pass
reviewed_commit: 12ed7d32369d6e6352d6395a6400e67351956fff
base_commit: 06c640991272b4ced69fbfd1905d7e746cea0b11
prior_reviewed_commit: 5abf779e90e6cb0e53093a1a975003f422ee664c
branch: plan-296-dev
worktree: /home/zpm/autostack/.wt/ui-296/auto-ui
auto_lang_commit: 692c796e74d29302ed208477c6db643e8f8f73e0
date: 2026-12-26
reviewer: PLAN-296 independent final reviewer subagent (T-05; separate context; read-only implementation audit with independent test replays)
---

# PLAN-296 Review · M6 B6 · 组件受检实参、跨代生成与保旧

## Verdict: PASS (Final — Re-Review After Bounded Repair)

Bound to frozen implementation commit `12ed7d32369d6e6352d6395a6400e67351956fff` on `plan-296-dev` (worktree `/home/zpm/autostack/.wt/ui-296/auto-ui`, parent base `master@06c640991272b4ced69fbfd1905d7e746cea0b11`, companion read-only `auto-lang@692c796e74d29302ed208477c6db643e8f8f73e0`). No production code, test code, `Cargo.lock`, Plan file, or sibling worktree was modified during review; only this review document is updated and committed separately as documentation-only.

Both blocking findings (`F-01`, `F-02`) and four hardening notes (`N-01`–`N-04`) from the initial review of `5abf779e90e6cb0e53093a1a975003f422ee664c` (`docs/reviews/plan-296.md@400d0a70`) are cleanly resolved in `12ed7d32369d6e6352d6395a6400e67351956fff` with zero regressions, zero compiler warnings in all 5 changed code files, zero lingering processes, and all 8 `m6_aace_component_session` tests passing well under the `<= 10.000s` per-case wall-time gate (`<= 6.895s` internal / `<= 7.45s` harness isolated `--exact --test-threads=1`, `8.97s` total parallel).

All four acceptance criteria (`AC-01`–`AC-04`) and all four verification groups (`V-01`–`V-04`) pass. Ready for T-06 merge (which owns SD-01 deposition into `docs/specs/runtime/native-codegen-semantics.md`, report publication, roadmap sync, SVC-14 handoff, and plan archiving).

## Reviewer Identity & Limits

- **Actual reviewer**: separately assigned T-05 final-reviewer subagent operating in an independent conversation context, read-only against frozen commits `5abf779e` (round 1) and `12ed7d32` (round 2 re-review) and prepared artifacts in `P=/home/zpm/autostack/plan-artifacts/plan-296/auto-ui`. It is **not** a second human reviewer, nor a Windows/Aunix or real IDE reviewer.
- **Independent verification performed**:
  - Round 1: full diff audit of `06c64099..5abf779e` across all 5 changed code files, cross-checked against PLAN-1475 (`service_session.rs`) and PLAN-1478 (`service_authority.rs`), plus full Section 6 test replays and isolated `--exact` timings on all 6 original tests.
  - Round 2: full line-by-line diff audit of `400d0a70..12ed7d32` (`checked_events.rs`, `m6_component_session.rs`, `m6_aace_component_session.rs`), `git diff --check`, `rustfmt --edition 2021 --check`, compiler warning check across all 5 changed code files, full replay of all 4 Section 6 test suites, isolated `--exact --test-threads=1` timings on both new negative tests (`v03_f01`, `v03_f02`), default `M6_AACE_UI`-unset replay (8/8), fail-closed `env -u M5PS_TOOL` check (exit `101`), lingering-process scan, and sibling worktree cleanliness verification.
- **Limits**: Spark Linux ARM64 (`aarch64-unknown-linux-gnu`) only; dev/debug (`test`) profile only (`--release` not used); headless `libauto_ui_runtime.rlib` execution only — real window/display rendering, view `for` loops in checked event arguments, closure-slot expansion, Windows/Aunix native selection, product default cutover (remains RACE), and real IDE integration remain explicitly out of scope.

## Resolution of Prior Findings (`400d0a70..12ed7d32`)

| ID | Status | Verified Resolution at `12ed7d32` |
|---|---|---|
| **F-01** | **RESOLVED** | Added `validate_target_against_manifest` (`m6_component_session.rs:471-565`) validating every PLAN-1478 scope axis (`operation`, `holder`, `impl_choice`, `connection_gen`, `session_id`, `open_gen`, `instance_id`, `source_snapshot_hash`, `published_result_gen`, `candidate_artifact_digest`). `verify_and_publish_inner` (`m6_component_session.rs:1740-1885`) now verifies `candidate.manifest.session_id == active_session_id` (`session.cross-owner`), verifies full `staged_snap.manifest == candidate.manifest`, derives `expected_target = candidate.verify_target(&sess_id)`, validates `target` via `validate_target_against_manifest` and `target == &expected_target`, and passes `&expected_target` to both `authority.consume` and `authority.verify_for_publish`. `PublishedArtifact::run_authorized` (`m6_component_session.rs:442-468`) now enforces full `fresh.manifest == self.manifest` (`m6.artifact-changed`) plus `validate_target_against_manifest` before `authority.consume`. Verified end-to-end by `v03_f01_target_binding_blocks_foreign_session_and_mismatched_snapshot` (cross-session candidate handoff, foreign-session `(permit, target)`, mismatched-snapshot `(permit, target)`, and reopened `run_authorized` rejections — 0 runs, 0 publishes, 0 staging dirs). |
| **F-02** | **RESOLVED** | Added `closed_sessions: BTreeSet<String>` on `M6ComponentHost` (`m6_component_session.rs:866`), inserted in `close_session` (`:973-975`, before remote close) and `close_session_by_identity` (`:983-986`), and cleared on `reconnect` (`:1005`). Enforced `session.is_closed() || session.is_desynced() || self.closed_sessions.contains(...)` across `generate_candidate_inner` (`:1216-1220`), `verify_and_publish_inner` pre-execution gate (`:1751-1764`, `m6.session-closed`), and `verify_and_publish_inner` post-run pre-publish gate (`:1854-1867`, `m6.session-closed-before-publish`). Verified end-to-end by `v03_f02_closed_session_revokes_pre_exec_and_mid_flight_publish` (pre-exec close -> 0 runs / 0 publishes / 0 staging dirs; mid-flight hook close -> 0 publishes / Gen 1 preserved byte-for-byte / 0 staging dirs). |
| **N-01** | **RESOLVED** | In `verify_and_publish_inner` (`m6_component_session.rs:1902-1912`), `latest_published_generation`, `latest_published_result_gen`, `published_artifact`, and `atomic_publications` are updated immediately after `atomic_replace_dir` + `PublishedArtifact::reopen`, before releasing `candidate.result_hold`; `verify_and_publish_candidate_with_hook` (`:1700-1702`) guards `preserved_on_failure` on `!candidate.promoted`. |
| **N-02** | **RESOLVED** | Added `latest_published_result_gen: u64` (`m6_component_session.rs:864`) and tightened both pre-execution (`:1780-1782`) and pre-publish (`:1880-1882`) staleness gates to reject `module_generation < latest_gen || (module_generation == latest_gen && result_gen < latest_result_gen)`. |
| **N-03** | **RESOLVED** | Added `hold.request() != &pub_check.request` (`m6_component_session.rs:1240`) to pre-cache hold validation. |
| **N-04** | **RESOLVED** | `CheckedReport::from_response_for_package` (`checked_events.rs:667-670`) now verifies `str_field(result, "component")? == expected.component`. |

*(Informational note `N-05` — optionally running a second live package name in `v03` Control 5 in addition to `m6.package-mismatch` — remains non-blocking.)*

## Independent Code, Protocol & Security Audit (Summary at `12ed7d32`)

1. **Real dual-protocol `widget Calendar` & honest UI-291 boundary**:
   - `WIDGET_G1_GOOD` (`m6_aace_component_session.rs:48-85`, 856 bytes) is a genuine `widget Calendar` (NOT a `node`) with 5 argument-carrying sends across view event bindings/calls and handler direct messages (`if .flag` branching), accepted identically by `M5PS/1` (`rules-age-component-v1`), `M4CE/1`, and `RustGenerator`, compiled with `rustc` against `libauto_ui_runtime.rlib`, and executed headlessly with exact single-evaluation `__m4_eval_probe` receipts (`probes render-init 1=3,2=1`, `probes click-direct`, `probes click-branch-false 1=1,2=1`, `probes click-branch-true 1=1,2=1`, `dispatched 4`).
   - Original UI-291 7-send `Calendar` remains 10/10 green in `m4_aace_component_event_arguments`, and its locked 1429 `age-component` grammar refusal in `M5PS/1` (`rc=16`) is verified and honestly documented in `v01`.
2. **Pre-cache validation & no cache bypass**:
   - `m4_checked_events.rs:397-508` validates `expected.component`, `expected.identity`, live on-disk `identity.json` (`verify_current_identity()`), `module_generation`, and file inventory metadata BEFORE consulting `self.cache`, re-verifies on cache hit, and passes `cache_validates_identity_and_generation_before_hit`.
   - `m6_component_session.rs:1183-1445` validates connection invalidation, `connection_gen`, session closed/desynced state (including `closed_sessions`), `impl_choice`/`wire_impl_id`, hold ownership/request/`result_ref`, clean terminal status, config (`rules-age-component-v1`), frontend identity, `request_id`, cancellation set, `package`, `entry`, `module_generation`, exact per-file `(name, version, epoch, byte_len, blake3)` inventory, and `M4CE` identity (plus live on-disk `verify_current_identity()`) BEFORE checking `checked_cache`, and re-verifies on cache hit. Pre-warmed cache hit cannot bypass permit revocation (`v03` Control 1: `authority.revoked`, 0 runs).
3. **Strict half-open author span binding & tool-free compiler**:
   - `checked_events.rs:358-749, 766-827` validates package/entry/component identity, rejects empty/inverted (`m4.event/invalid-span`), out-of-order (`m4.event/out-of-order-span`), overlapping (`m4.event/overlapping-span`), and cross-file module spans (`m4.event/cross-file-span`) with zero string fallback.
   - Zero production `Command::new` / external tool spawns exist in `crates/auto-ui-compiler/src/`.
4. **Isolated staging, PLAN-1478 `ComponentVerifyProduct` binding, atomic publish, reopen & zero-resource teardown**:
   - Candidate files are staged exclusively in `staging/cand-<seq>-<req>` and promoted via same-parent sibling rename (`atomic_replace_dir`) with backup rollback; pure generation executes 0 verification runs.
   - `verify_and_publish_inner` enforces full manifest + session + `PermitVerifyTarget` binding (`F-01`) and pre-run + pre-publish closed-session revocation (`F-02`), executes only after `authority.consume(permit, &expected_target)`, re-verifies currency + closed-session + `authority.verify_for_publish(permit, &expected_target)` before atomic swap, and preserves prior published manifest + per-file SHA-256 byte-for-byte with 0 staging dirs on every failure path (Gen 2 swapped-arg diagnostics `364..368` / `370..379`, injected generation/compile/run failures, wrong op `ComponentExecute`, swapped `candidate_artifact_digest`, foreign-session/mismatched-snapshot target, mid-flight revocation, mid-flight session close, cancel+late `rc=5`, disconnect/reconnect).
   - `PublishedArtifact::reopen` independently re-runs Gen 1 under valid Gen 1 permit, refuses after revocation (`authority.revoked`), refuses mismatched target (`authority.holder-mismatch` / `authority.snapshot-mismatch`), and refuses once Gen 3 supersedes disk (`m6.artifact-changed`).
   - Teardown confirms `stats.is_zero_resources() == true`, `active_staging_dirs() == 0`, `disk_staging_entries() == 0`, `exit_code == Some(0)`, and `ZERO_LINGERING_PROCS`.
5. **Default RACE byte-identical parity & SD-01 readiness**:
   - `v04` proves byte-for-byte parity with `RustGenerator::new()` baseline on both `WIDGET_G1_GOOD` and `UI291_FULL_CALENDAR_SRC` with 0 session/event tools invoked, plus fail-closed `PREPARATION MISSING` / `PREPARATION STALE`.
   - `docs/specs/runtime/native-codegen-semantics.md:132-143` is clean and ready for T-06 merge to deposit the PLAN-296 SD-01 subsection.

## Baseline, Hygiene & Prepared Artifact Identities

- **Cumulative code diff (`06c64099..12ed7d32`, 5 code files, +4,612 / −71)**:
  - `crates/auto-ui-compiler/src/ui_gen/checked_events.rs` (+349 / −71 net lines in hunks)
  - `crates/auto-ui-tools/src/lib.rs` (+1)
  - `crates/auto-ui-tools/src/m4_checked_events.rs` (+493)
  - `crates/auto-ui-tools/src/m6_component_session.rs` (+2,143)
  - `crates/auto-ui-tools/tests/m6_aace_component_session.rs` (+1,697)
- **Hygiene verified at `12ed7d32`**:
  - `git diff --check 06c64099..12ed7d32`: clean (exit 0).
  - `rustfmt --edition 2021 --check` on `checked_events.rs`, `m4_checked_events.rs`, `m6_component_session.rs`, `m6_aace_component_session.rs`: clean (`HYGIENE_OK`; `lib.rs` only adds `+pub mod m6_component_session;`).
  - Compiler warnings in all 5 changed code files: **0** (`ZERO_WARNINGS_IN_5_CHANGED_FILES`).
  - Symlinks in `/home/zpm/autostack/.wt/ui-296/auto-ui` (excluding `target/`/`.git/`): **0**.
  - Lingering processes post-run: **0** (`ZERO_LINGERING_PROCS`).
- **Sibling read-only worktrees under `/home/zpm/autostack/.wt/ui-296/` (all verified 0-dirty clean)**:
  - `auto-lang`: `692c796e74d29302ed208477c6db643e8f8f73e0` (`dirty=0`)
  - `auto-down`: `ec81459e1beb996235032d3f077124276cb858ab` (`dirty=0`)
  - `auto-web`: `f5ea2536d59ec9147fb449eab28cabcbab81c5ae` (`dirty=0`)
  - `auto-parser`: `1f0973b43a43837f3229ef71b751ac5a1a14ff1c` (`dirty=0`)
- **Prepared tools & frontends (`P=/home/zpm/autostack/plan-artifacts/plan-296/auto-ui`)**:
  - `M5PS_TOOL` (`$P/lang-target/debug/examples/m5-project-session`): sha256 `457ed8af66f8f349f36b4088a2a4eae2742ec4ac21730af1651fa99376d7ccea`
  - `M4CE_TOOL` (`$P/lang-target/debug/examples/m4-checked-events`): sha256 `c79def8ec73ffe9dacd559876a3331bd5673037740ac6d7a48ebf1f5a0855260`
  - `M5PS_COMPONENT_FRONTEND` (`rules-age-component-v1`): identity `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456`, exe blake3 `acf21a267b28d5bd848e57a44c7b88d4b0e8d21e82dbcac74fd566a1af823a97` (6,182,040 bytes)
  - `M4CE_IDENTITY` (`$P/m4ce-identity.json`): `protocol=M4CE/1`, `checker=m4ce-event/1`, `compiler=28f1aeb38d77668c3ce0f210ccbaa82bf7d97ee1bf870ffc46674df78711ea2c`, `package=591db9e8338c3586b8c7e430922d43c92d3435f5c7c35f918b7c7713c8b89a8c`

## Acceptance & Evidence Map

| AC | Status | Verified Path & Evidence (`12ed7d32`) |
|---|---|---|
| AC-01 | **PASS** | `v01_dual_protocol_widget_compile_run_and_original_calendar_boundary` (`2.344s` iso / `3.165s` par) verifies dual-protocol `widget Calendar` (5 sends, exact half-open spans), real `M5PS/1` + `M4CE/1` + `RustGenerator` + headless compile/run, order/values/branches/single-eval; UI-291 7-send Calendar 10/10 PASS in `m4_aace_component_event_arguments` with `M5PS/1` `rc=16` boundary documented. |
| AC-02 | **PASS** | `v02_three_generations_bad_preserves_reopen_rerun_and_repair` (`6.255s` iso / `7.247s` par) and `v02_injected_generation_compile_and_run_failures_preserve_last_good` (`3.547s` iso / `4.614s` par) verify Gen 2 dual diagnostics (`CHECK event 2`, `364..368` `.idx`, `370..379` `.selected`), byte-for-byte Gen 1 preservation, `PublishedArtifact::reopen` rerun + revocation/supersession refusal, Gen 3 independent output, and injected gen/compile/run rollback. |
| AC-03 | **PASS** | `v03_cache_identity_package_generation_request_and_cross_file_span_controls` (`5.481s` iso / `7.433s` par), `v03_authority_hold_separation_digest_swap_disconnect_cancel_late_and_recovery` (`6.052s` iso / `8.676s` par), `v03_f01_target_binding_blocks_foreign_session_and_mismatched_snapshot` (`5.125s` iso / `6.251s` par), and `v03_f02_closed_session_revokes_pre_exec_and_mid_flight_publish` (`6.895s` iso / `7.475s` par) verify pre-cache/on-hit validation, cache-hit revocation, cross-file spans, wrong op/digest/session/snapshot targets, pre-exec & mid-flight session close revocation, cancel+late `rc=5`, disconnect/reconnect recovery, and zero-resource teardown. |
| AC-04 | **PASS** (T-06 merge owns closeout) | `v04_default_race_byte_identical_zero_tools_and_fail_closed_config` (`0.354s` iso / `0.648s` par), `m4_aace_component_event_arguments` 10/10 PASS, `auto-ui-compiler --lib` 1231/1231 PASS, `auto-ui-tools --lib m4_checked_events` 3/3 PASS, default `M6_AACE_UI`-unset 8/8 PASS (7 explicit `SKIP` + `v04` live), fail-closed `env -u M5PS_TOOL` exit `101`. SD-01 deposition & SVC-14 handoff owned by T-06 merge. |

## Measured Independent Replays (`12ed7d32`)

- **Profile & concurrency**: dev/debug (`test` profile `[unoptimized + debuginfo]`), `--offline --locked -j 4`, `CARGO_BUILD_JOBS=4`, `RUSTC_WRAPPER=""`, `TMPDIR="$P/tmp"`.

### Suite Summary

| Test command / target | Result & counts | Harness time |
|---|---|---|
| `cargo test --offline --locked -j 4 -p auto-ui-compiler --lib` | **PASS 1231/1231** (0 failed, 2 pre-existing ignored, 0 filtered) | 1.79s |
| `cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --lib m4_checked_events` | **PASS 3/3** (0 failed, 0 ignored, 287 filtered) | 0.00s |
| `M4_AACE_EVENTS=1 cargo test ... --test m4_aace_component_event_arguments` | **PASS 10/10** (0 failed, 0 ignored, 0 filtered) | 0.76s |
| `M6_AACE_UI=1 cargo test ... --test m6_aace_component_session` (all 8, default threads) | **PASS 8/8** (0 failed, 0 ignored, 0 filtered; max case `8.676s <= 10.000s`) | 8.97s |
| `env -u M6_AACE_UI cargo test ... --test m6_aace_component_session` | **PASS 8/8** (7 explicit `SKIP`, `v04` live PASS) | 0.37s |
| `M6_AACE_UI=1 env -u M5PS_TOOL cargo test ... -- v01 --exact` (fail-closed) | **EXPECTED FAIL 0/1** (`fail-closed config: \`M5PS_TOOL\` is not set`, exit `101`) | 0.00s |

### Per-Case Timings (`M6_AACE_UI=1`, Gate `<= 10.000s`)

| Test case | Parallel (`12ed7d32`, 8-way) | Isolated (`--exact --test-threads=1`) | Isolated harness | Gate (`<= 10.000s`) |
|---|---:|---:|---:|---|
| `v01_dual_protocol_widget_compile_run_and_original_calendar_boundary` | 3.165s | 2.344s *(r1)* | 2.56s *(r1)* | PASS |
| `v02_three_generations_bad_preserves_reopen_rerun_and_repair` | 7.247s | 6.255s *(r1)* | 7.07s *(r1)* | PASS |
| `v02_injected_generation_compile_and_run_failures_preserve_last_good` | 4.614s | 3.547s *(r1)* | 3.76s *(r1)* | PASS |
| `v03_cache_identity_package_generation_request_and_cross_file_span_controls` | 7.433s | 5.481s *(r1)* | 5.93s *(r1)* | PASS |
| `v03_authority_hold_separation_digest_swap_disconnect_cancel_late_and_recovery` | 8.676s | 6.052s *(r1)* | 6.25s *(r1)* | PASS |
| `v03_f01_target_binding_blocks_foreign_session_and_mismatched_snapshot` | 6.251s | **5.125s** *(r2)* | **5.32s** *(r2)* | PASS |
| `v03_f02_closed_session_revokes_pre_exec_and_mid_flight_publish` | 7.475s | **6.895s** *(r2)* | **7.45s** *(r2)* | PASS |
| `v04_default_race_byte_identical_zero_tools_and_fail_closed_config` | 0.648s | 0.354s *(r1)* | 0.35s *(r1)* | PASS |

## Next Action

- Proceed to **T-06 merge** on `auto-ui` (`master`): merge `plan-296-dev`, deposit SD-01 into `docs/specs/runtime/native-codegen-semantics.md`, publish `docs/reports/plan-296.md`, sync the M6 B6 roadmap & ledger, record SVC-14 handoff for `auto-lang`, and archive `docs/plans/296-m6-aace-component-session.md`.
