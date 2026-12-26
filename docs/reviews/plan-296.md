---
plan_id: PLAN-296
plan_revision: 1
review_scope: final
verdict: needs_fix
reviewed_commit: 5abf779e90e6cb0e53093a1a975003f422ee664c
base_commit: 06c640991272b4ced69fbfd1905d7e746cea0b11
branch: plan-296-dev
worktree: /home/zpm/autostack/.wt/ui-296/auto-ui
auto_lang_commit: 692c796e74d29302ed208477c6db643e8f8f73e0
date: 2026-12-26
reviewer: PLAN-296 independent final reviewer subagent (T-05; separate context; read-only implementation audit with independent test replays)
---

# PLAN-296 Review · M6 B6 · 组件受检实参、跨代生成与保旧

## Verdict: NEEDS_FIX (Final — Bounded Fix Required)

Bound to frozen implementation commit `5abf779e90e6cb0e53093a1a975003f422ee664c` on `plan-296-dev` (worktree `/home/zpm/autostack/.wt/ui-296/auto-ui`, parent `master@06c640991272b4ced69fbfd1905d7e746cea0b11`, companion read-only `auto-lang@692c796e74d29302ed208477c6db643e8f8f73e0`). No production code, test code, `Cargo.lock`, Plan file, or sibling worktree was modified during review; only this review document is created and committed separately as documentation-only.

The core architecture, dual-protocol `widget Calendar` provenance, strict half-open author span binding, pre-cache validation, isolated staging, atomic directory replacement, default RACE byte-for-byte parity, and all Section 6 test replays pass cleanly with every `m6_aace_component_session` test completing well under the `<= 10.000s` gate (`<= 6.255s` internal / `<= 7.07s` harness isolated `--exact --test-threads=1`).

However, independent security and lifecycle auditing of `crates/auto-ui-tools/src/m6_component_session.rs` uncovered **two concrete blocking defects (`F-01`, `F-02`)** in authorization target binding and session-close publish revocation that violate PLAN-296 §5.3, §5.4, and `AC-03`:

1. **`F-01` (Blocking — Authority Target Bypass)**: `M6ComponentHost::verify_and_publish_inner` (`m6_component_session.rs:1612-1750`) and `PublishedArtifact::run_authorized` (`m6_component_session.rs:442-485`) accept a caller-supplied `PermitVerifyTarget` and validate **only** `target.operation` and `target.candidate_artifact_digest` against the candidate/artifact — never verifying `holder`, `impl_choice`, `connection_gen`, `session_id`, `open_gen`, `instance_id`, `source_snapshot_hash`, or `published_result_gen` against `candidate.manifest` / `session.identity()` (and `verify_and_publish_inner` never checks `candidate.manifest.session_id == session_id`, while `PublishedArtifact::run_authorized` only compares `candidate_artifact_digest` instead of the full `PublishedManifest`). A caller holding a valid `(permit, target)` from a different session, instance, `open_gen`, snapshot, or `result_gen` matching `candidate_artifact_digest` bypasses PLAN-1478 scope enforcement.
2. **`F-02` (Blocking — Closed Session Can Still Execute and Atomically Publish)**: Unlike `generate_candidate_inner` (`m6_component_session.rs:1127`), `verify_and_publish_inner` (`m6_component_session.rs:1620-1665` and `1715-1750`) **never checks** `session.is_closed() || session.is_desynced()` and `M6ComponentHost::close_session` (`m6_component_session.rs:891-897`) never records the closed session ID as ineligible. Because `ServiceSessionClient::close_session` closes only that remote session without invalidating `ConnectionInvalidation`, closing a session after `prepare_candidate` (or during `before_publish_hook`) still allows the staged candidate to execute and atomically overwrite `published_dir`, directly violating PLAN-296 §5.4 ("关闭、替换或异常退出均撤销旧任务的提交资格、清理自有临时输出并释放持有").

Both fixes are small, localized to `crates/auto-ui-tools/src/m6_component_session.rs` plus targeted negative tests in `crates/auto-ui-tools/tests/m6_aace_component_session.rs`, and can be resolved cleanly in a single bounded repair pass followed by focused re-review.

## Reviewer Identity & Limits

- **Actual reviewer**: separately assigned T-05 final-reviewer subagent operating in an independent conversation context, read-only against frozen commit `5abf779e90e6cb0e53093a1a975003f422ee664c` and prepared artifacts in `P=/home/zpm/autostack/plan-artifacts/plan-296/auto-ui`. It is **not** a second human reviewer, nor a Windows/Aunix or real IDE reviewer.
- **Independent verification performed**:
  - Full diff audit of `06c64099..5abf779e` across all 5 changed files (`crates/auto-ui-compiler/src/ui_gen/checked_events.rs`, `crates/auto-ui-tools/src/lib.rs`, `crates/auto-ui-tools/src/m4_checked_events.rs`, `crates/auto-ui-tools/src/m6_component_session.rs`, `crates/auto-ui-tools/tests/m6_aace_component_session.rs`).
  - Cross-verification against PLAN-1475 (`auto-host-runtime/src/service_session.rs`) and PLAN-1478 (`auto-host-runtime/src/service_authority.rs`) in companion `auto-lang@692c796e74`.
  - Independent verification of `git diff --check`, `rustfmt --edition 2021 --check`, compiler warnings in all 5 changed files, `auto-ui-compiler` process-spawn audit, symlink scan, sibling worktree cleanliness, prepared tool/frontend SHA-256 & identities, all 4 Section 6 test suites, fail-closed `env -u M5PS_TOOL` check, default `M6_AACE_UI`-unset replay, and isolated `--exact --test-threads=1` timings across all 6 `m6_aace_component_session` tests.
- **Limits**: Spark Linux ARM64 (`aarch64-unknown-linux-gnu`) only; dev/debug (`test`) profile only (`--release` not used); headless `libauto_ui_runtime.rlib` execution only — real window/display rendering, view `for` loops in checked event arguments, closure-slot expansion, Windows/Aunix native selection, product default cutover (remains RACE), and real IDE integration remain explicitly out of scope.

## Blocking Findings

### F-01 · Caller-Supplied `PermitVerifyTarget` Bypass in `verify_and_publish_inner` & `PublishedArtifact::run_authorized` (AC-03 / §5.3)

- **Locations**:
  - `crates/auto-ui-tools/src/m6_component_session.rs:1633-1695` (`M6ComponentHost::verify_and_publish_inner`)
  - `crates/auto-ui-tools/src/m6_component_session.rs:442-485` (`PublishedArtifact::run_authorized`)
- **What is wrong**:
  1. `verify_and_publish_inner` accepts `target: &PermitVerifyTarget` from the caller and only checks `target.operation == PermitOperation::ComponentVerifyProduct` (line 1675) and `target.candidate_artifact_digest == Some(candidate.manifest.candidate_artifact_digest)` (line 1683), before passing the caller-supplied `target` directly to `self.authority.consume(permit, target)` (line 1695) and `self.authority.verify_for_publish(permit, target)` (line 1749).
  2. It never verifies `candidate.manifest.session_id == format!("{}:{}", sess_id.owner, sess_id.wire_token)` and never verifies `target == &candidate.verify_target(&sess_id)` (`holder`, `impl_choice`, `connection_gen`, `session_id`, `open_gen`, `instance_id`, `source_snapshot_hash`, `published_result_gen`).
  3. Consequently, a caller passing a foreign-session, foreign-instance, or stale-snapshot `(permit, target)` whose `candidate_artifact_digest` matches `candidate.candidate_artifact_digest()` passes both `consume` and `verify_for_publish` without any PLAN-1478 scope mismatch error. Similarly, a candidate staged under Session A can be submitted with Session B's `SessionHandle`.
  4. `PublishedArtifact::run_authorized` has the same gap: it only checks `fresh.manifest.candidate_artifact_digest == self.manifest.candidate_artifact_digest` (ignoring whether `fresh.manifest` changed `module_generation`, `result_gen`, `source_snapshot_hash`, `session_id`, or `request_id`), and only checks `target.operation` and `target.candidate_artifact_digest`, ignoring `target.connection_gen`, `target.session_id`, `target.open_gen`, `target.instance_id`, `target.source_snapshot_hash`, and `target.published_result_gen` against `self.manifest`.
- **Required fix**:
  1. In `verify_and_publish_inner`:
     - Verify `candidate.manifest.session_id == format!("{}:{}", sess_id.owner, sess_id.wire_token)` (reject cross-session candidate handoff before execution).
     - Derive `let expected_target = candidate.verify_target(&sess_id);` and require `target == &expected_target` (or validate every scope field against `expected_target` and pass `&expected_target` to both `self.authority.consume` and `self.authority.verify_for_publish`).
  2. In `PublishedArtifact::run_authorized`:
     - Require `fresh.manifest == self.manifest` (not just `candidate_artifact_digest`) so any superseded manifest on disk fails closed (`m6.artifact-changed`).
     - Validate `target.connection_gen == self.manifest.connection_gen`, `target.session_id == self.manifest.session_id`, `target.open_gen == self.manifest.open_gen`, `target.instance_id == self.manifest.instance_id`, `target.source_snapshot_hash == self.manifest.source_snapshot_hash`, and `target.published_result_gen == self.manifest.result_gen` (in addition to `operation` and `candidate_artifact_digest`) before calling `authority.consume(permit, target)`.
  3. Add negative integration tests in `m6_aace_component_session.rs` proving that:
     - Passing a foreign-session or mismatched-snapshot `(permit, target)` matching `candidate_artifact_digest` to `verify_and_publish_candidate` is rejected with 0 executions, 0 publications, and prior published artifact preserved;
     - Passing a mismatched-session/snapshot `(permit, target)` to `PublishedArtifact::run_authorized` is rejected with 0 executions.

### F-02 · Closing a Session Does Not Revoke Staged or In-Flight Candidate Execution/Publication (AC-03 / §5.4)

- **Locations**:
  - `crates/auto-ui-tools/src/m6_component_session.rs:891-897` (`M6ComponentHost::close_session`)
  - `crates/auto-ui-tools/src/m6_component_session.rs:1612-1750` (`M6ComponentHost::verify_and_publish_inner`)
- **What is wrong**:
  1. `M6ComponentHost::generate_candidate_inner` (line 1127) properly rejects closed/desynced sessions (`if session.is_closed() || session.is_desynced()`), but `verify_and_publish_inner` omits this check both before execution (lines 1620-1665) and after execution / before `atomic_replace_dir` (lines 1715-1750).
  2. `M6ComponentHost::close_session` delegates to `self.session_client.close_session(session)` — which sets `session.closed = true` and closes the remote session slot on `M5PS/1` WITHOUT invalidating `ConnectionInvalidation` — and does not record the closed session in `M6ComponentHost`.
  3. Therefore, if a session is closed after `prepare_candidate` (or closed mid-flight via `before_publish_hook`), `verify_and_publish_candidate` still passes `invalidation().is_valid()`, `authority.consume`, executes the binary, passes `authority.verify_for_publish`, and **atomically overwrites `self.published_dir`** from a closed session!
- **Required fix**:
  1. Track `closed_sessions: BTreeSet<String>` in `M6ComponentHost` (inserting `format!("{}:{}", id.owner, id.wire_token)` on `close_session`, cleared/pruned appropriately on `reconnect`).
  2. In `verify_and_publish_inner`, check BOTH `session.is_closed() || session.is_desynced()` AND `self.closed_sessions.contains(&candidate.manifest.session_id)` at **both** the pre-execution gate (before `authority.consume`) and the post-run pre-publish gate (after `before_publish_hook`, before `atomic_replace_dir`), returning `ComponentSessionError::CancelledOrStale` (with 0 executions on pre-run close, 0 publications on mid-flight close, staging dir cleaned up, and hold released).
  3. Add negative integration tests in `m6_aace_component_session.rs` covering both pre-execution `close_session` (0 runs, 0 publications, 0 staging dirs) and mid-flight `close_session` inside `before_publish_hook` (0 publications, prior published artifact preserved byte-for-byte, 0 staging dirs).

## Non-Blocking Notes (Recommended Hardening While Fixing F-01/F-02)

1. **N-01 · Hold release ordering after atomic publish (`m6_component_session.rs:1752-1763`)**: `hold.release()?` runs after `atomic_replace_dir` and before updating `self.latest_published_generation` / `self.published_artifact`. If `hold.release()` ever returned an error after the directory swap, `verify_and_publish_candidate_with_hook` would increment `preserved_on_failure` and leave `self.published_artifact` stale relative to disk. Update `self.latest_published_generation` / `self.published_artifact` / `atomic_publications` immediately after `atomic_replace_dir` + `PublishedArtifact::reopen`, then release `candidate.result_hold` cleanly.
2. **N-02 · Same-generation newer `result_gen` supersession (`m6_component_session.rs:1656, 1740`)**: Tracking `(latest_published_generation, latest_published_result_gen)` and rejecting candidates with `module_generation < latest_gen || (module_generation == latest_gen && result_gen < latest_result_gen)` also blocks older `result_gen` candidates within the same `module_generation` while still permitting retries of the current `(module_generation, result_gen)`.
3. **N-03 · `hold.request()` equality check (`m6_component_session.rs:1146-1161`)**: Adding `hold.request() != &pub_check.request` strengthens the pre-cache check against two sessions sharing the same `owner` string.
4. **N-04 · `result.component` consistency in `checked_events.rs:668`**: Pre-existing from UI-291; asserting `str_field(result, "component")? == expected.component` ensures `result.component` cannot disagree with top-level `response.component`.
5. **N-05 · `v03` Control 5 two-package live check (`m6_aace_component_session.rs:954-964`)**: Control 5 currently verifies `m6.package-mismatch` against the `"app"` bound check before cache lookup; adding a live check with a second package name (if accepted by `M5PS/1` / `M4CE/1`) would additionally demonstrate distinct cache/snapshot isolation end-to-end.

## Independent Audit of Passing Areas

1. **Real dual-protocol `widget Calendar` & honest UI-291 boundary (PASS)**:
   - `WIDGET_G1_GOOD` (`m6_aace_component_session.rs:48-85`, 856 bytes) is a genuine `widget Calendar` (NOT a `node`) with 5 argument-carrying sends across view event bindings/calls and handler direct messages (`if .flag` branching), accepted identically by `M5PS/1` (`rules-age-component-v1`), `M4CE/1`, and `RustGenerator`, compiled with `rustc` against `libauto_ui_runtime.rlib`, and executed headlessly with exact single-evaluation `__m4_eval_probe` receipts (`probes render-init 1=3,2=1`, `probes click-direct`, `probes click-branch-false 1=1,2=1`, `probes click-branch-true 1=1,2=1`, `dispatched 4`).
   - Original UI-291 7-send `Calendar` remains 10/10 green in `m4_aace_component_event_arguments`, and its locked 1429 `age-component` grammar refusal in `M5PS/1` (`rc=16`) is verified and honestly documented in `v01`.
2. **Pre-cache validation & no cache bypass (PASS)**:
   - `m4_checked_events.rs:397-508` validates `expected.component`, `expected.identity`, live on-disk `identity.json` (`verify_current_identity()`), `module_generation`, and file inventory metadata BEFORE consulting `self.cache`, re-verifies `verify_current_identity()` + report binding on cache hit, and verifies unit test `cache_validates_identity_and_generation_before_hit` (including on-disk `identity.json` mutation invalidating cached hits).
   - `m6_component_session.rs:1094-1348` validates connection invalidation, `connection_gen`, session closed/desynced state, `impl_choice`/`wire_impl_id`, hold ownership & `result_ref`, clean terminal status, config (`rules-age-component-v1`), frontend identity, `request_id`, cancellation set, `package`, `entry`, `module_generation`, exact per-file `(name, version, epoch, byte_len, blake3)` inventory, and `M4CE` identity (plus live on-disk `verify_current_identity()`) BEFORE checking `checked_cache`, and re-verifies on cache hit. Pre-warmed cache hit cannot bypass permit revocation (`v03` Control 1: `authority.revoked`, 0 runs).
3. **Strict half-open author span binding & tool-free compiler (PASS)**:
   - `checked_events.rs:358-745, 766-827` validates package/entry identity, rejects empty/inverted spans (`m4.event/invalid-span`), out-of-order argument spans (`m4.event/out-of-order-span`), overlapping send/argument spans (`m4.event/overlapping-span`), and cross-file module spans (`m4.event/cross-file-span`) at both `from_response_for_package` and `bind`, with zero string fallback.
   - `grep` over `crates/auto-ui-compiler/src/` confirms zero production `Command::new` / external tool spawns (the only two `Command::new("cargo")` calls in `rust.rs:23086,23504` are inside `#[cfg(test)]`).
4. **Isolated staging, 3-generation lifecycle, rollback & teardown (PASS except F-01/F-02)**:
   - Candidate files are staged exclusively under `staging/cand-<seq>-<req>` and promoted via same-parent sibling rename (`atomic_replace_dir`, `m6_component_session.rs:1944-1994`) with backup rollback.
   - Pure generation runs 0 verification executions (`verifications_executed == 0`).
   - Gen 2 bad edit (`WIDGET_G2_BAD`, swapping `.selected` and `.idx`) publishes 2 `source.type-mismatch` diagnostics (`CHECK event 2`, bytes `364..368` `.idx` and `370..379` `.selected`), preserves Gen 1 manifest + per-file SHA-256 byte-for-byte, and leaves 0 staging dirs.
   - Injected generation, compile, and run failures all preserve Gen 1 byte-for-byte with 0 staging dirs.
   - Gen 3 repair (`WIDGET_G3_REPAIRED`) changes visible parameters (`fri-g3`, `23`, `yes-g3`, `no-g3`), rejects Gen 1 permit (`authority.snapshot-mismatch`), publishes distinct digest and stdout, rejects stale Gen 1 candidate (`m6.stale-candidate`), and causes reopened Gen 1 handle to refuse running Gen 3 (`m6.artifact-changed`).
   - `v03` verifies `ComponentExecute` rejection (`authority.operation-mismatch`, 0 runs), swapped `candidate_artifact_digest` rejection (`authority.candidate-artifact-mismatch`, 0 runs), mid-flight revocation before publish (`authority.revoked`, Gen 1 preserved), cancel+late arrival (`m5ps.locally-revoked`, `rc=5`, `Cancelled`), disconnect/reconnect (`connection_gen` bump invalidating old holds & permits) with clean recovery, zero server resources (`stats.is_zero_resources()`), clean exit `Some(0)`, and `ZERO_LINGERING_PROCS`.
5. **Default RACE byte-for-byte parity & fail-closed config (PASS)**:
   - `v04` verifies byte-for-byte parity against `RustGenerator::new()` baseline on both `WIDGET_G1_GOOD` and `UI291_FULL_CALENDAR_SRC` with 0 session/event tools invoked, plus fail-closed `PREPARATION MISSING` and `PREPARATION STALE` (`rules-v1` rejected for `rules-age-component-v1`).
6. **SD-01 Readiness (`docs/specs/runtime/native-codegen-semantics.md`)**:
   - `docs/specs/runtime/native-codegen-semantics.md:132-143` currently holds the UI-291 section (`原生组件事件的 AACE 受检实参（UI-291，SD-01）`). It is clean and ready for T-06 merge to append the PLAN-296 SD-01 subsection (cross-generation session provenance, pre-cache/on-hit identity re-verification, `ComponentVerifyProduct` permit + `candidate_artifact_digest` verification execution, isolated staging, atomic publication, last-good preservation, and closed-session/disconnect revocation) once F-01 and F-02 are fixed and re-verified.

## Baseline, Hygiene & Prepared Artifact Identities

- **Diff (`06c64099..5abf779e`, 5 files, +4,163 / −70)**:
  - `crates/auto-ui-compiler/src/ui_gen/checked_events.rs` (+343 / −70)
  - `crates/auto-ui-tools/src/lib.rs` (+1)
  - `crates/auto-ui-tools/src/m4_checked_events.rs` (+493 / −0 net diff in hunks)
  - `crates/auto-ui-tools/src/m6_component_session.rs` (+1,994)
  - `crates/auto-ui-tools/tests/m6_aace_component_session.rs` (+1,402)
- **Hygiene verified at `5abf779e`**:
  - `git diff --check 06c64099..5abf779e`: clean (exit 0).
  - `rustfmt --edition 2021 --check` on `checked_events.rs`, `m4_checked_events.rs`, `m6_component_session.rs`, `m6_aace_component_session.rs`: clean (exit 0). (`crates/auto-ui-tools/src/lib.rs` had only `+pub mod m6_component_session;`; the pre-existing `pub mod resources; pub mod a2r_linux_pkg;` ordering on lines 25-26 is inherited from `master@06c64099`.)
  - Compiler warnings in all 5 changed files: **0** (only pre-existing warnings in untouched upstream `auto-lang` and other `auto-ui-tools` modules).
  - Symlinks in `/home/zpm/autostack/.wt/ui-296/auto-ui` (excluding `target/`/`.git/`): **0**.
  - Lingering `m5-project-session` / `m4-checked-events` / `m6_component` / `session-driver` processes post-run: **0** (`ZERO_LINGERING_PROCS`).
- **Sibling read-only worktrees under `/home/zpm/autostack/.wt/ui-296/` (all verified 0-dirty clean)**:
  - `auto-lang`: `692c796e74d29302ed208477c6db643e8f8f73e0` (dirty=0)
  - `auto-down`: `ec81459e1beb996235032d3f077124276cb858ab` (dirty=0)
  - `auto-web`: `f5ea2536d59ec9147fb449eab28cabcbab81c5ae` (dirty=0)
  - `auto-parser`: `1f0973b43a43837f3229ef71b751ac5a1a14ff1c` (dirty=0)
- **Prepared tools & frontends (`P=/home/zpm/autostack/plan-artifacts/plan-296/auto-ui`)**:
  - `M5PS_TOOL` (`$P/lang-target/debug/examples/m5-project-session`): sha256 `457ed8af66f8f349f36b4088a2a4eae2742ec4ac21730af1651fa99376d7ccea`
  - `M4CE_TOOL` (`$P/lang-target/debug/examples/m4-checked-events`): sha256 `c79def8ec73ffe9dacd559876a3331bd5673037740ac6d7a48ebf1f5a0855260`
  - `M5PS_COMPONENT_FRONTEND` (`rules-age-component-v1`): identity `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456`, exe blake3 `acf21a267b28d5bd848e57a44c7b88d4b0e8d21e82dbcac74fd566a1af823a97` (6,182,040 bytes)
  - `M4CE_IDENTITY` (`$P/m4ce-identity.json`): `protocol=M4CE/1`, `checker=m4ce-event/1`, `compiler=28f1aeb38d77668c3ce0f210ccbaa82bf7d97ee1bf870ffc46674df78711ea2c`, `package=591db9e8338c3586b8c7e430922d43c92d3435f5c7c35f918b7c7713c8b89a8c`

## Acceptance & Evidence Map

| AC | Status | Summary |
|---|---|---|
| AC-01 | **PASS** | Dual-protocol `widget Calendar` (5 sends, exact half-open spans), real `M5PS/1` + `M4CE/1` + `RustGenerator` + headless compile/run, order/values/branches/single-eval verified; UI-291 7-send Calendar 10/10 green in `m4_aace_component_event_arguments` with `M5PS/1` `rc=16` boundary documented. |
| AC-02 | **PASS** | Gen 2 swapped-arg edit locates both errors (`CHECK event 2`, `364..368` `.idx`, `370..379` `.selected`) and preserves Gen 1 manifest + per-file SHA-256 byte-for-byte; `PublishedArtifact::reopen` reruns Gen 1 and refuses after revocation/supersession; Gen 3 produces independent output; injected gen/compile/run failures all preserve Gen 1. |
| AC-03 | **NEEDS_FIX** | Pre-cache validation, cache-hit revocation, cross-file span, wrong op/digest, cancel+late, disconnect/reconnect, and zero-resource teardown pass, **but `F-01` (caller-supplied `PermitVerifyTarget` bypass in `verify_and_publish_inner` & `PublishedArtifact::run_authorized`) and `F-02` (`close_session` does not revoke staged/in-flight execution & atomic publish) block acceptance.** |
| AC-04 | **PASS** (pending F-01/F-02 + T-06 closeout) | Default RACE byte-identical (0 tools), single-shot UI-291 10/10 PASS, compiler lib 1231/1231 PASS, fail-closed `env -u M5PS_TOOL` exit 101; SD-01 deposition and SVC-14 handoff owned by T-06 merge after re-review pass. |

## Measured Independent Replays

- **Profile & concurrency**: dev/debug (`test` profile `[unoptimized + debuginfo]`), `--offline --locked -j 4`, `CARGO_BUILD_JOBS=4`, `RUSTC_WRAPPER=""`, `TMPDIR="$P/tmp"`.

### Suite Summary

| Test command / target | Result & counts | Harness time |
|---|---|---|
| `cargo test --offline --locked -j 4 -p auto-ui-compiler --lib` | **PASS 1231/1231** (0 failed, 2 pre-existing ignored, 0 filtered) | 0.96s |
| `cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --lib m4_checked_events` | **PASS 3/3** (0 failed, 0 ignored, 287 filtered) | 0.00s |
| `M4_AACE_EVENTS=1 cargo test ... --test m4_aace_component_event_arguments` | **PASS 10/10** (0 failed, 0 ignored, 0 filtered) | 0.60s |
| `M6_AACE_UI=1 cargo test ... --test m6_aace_component_session` (default threads) | **PASS 6/6** (0 failed, 0 ignored, 0 filtered) | 7.10s |
| `env -u M6_AACE_UI cargo test ... --test m6_aace_component_session` | **PASS 6/6** (5 explicit `SKIP`, `v04` live PASS) | 0.36s |
| `M6_AACE_UI=1 env -u M5PS_TOOL cargo test ... -- v01 --exact` (fail-closed) | **EXPECTED FAIL 0/1** (`fail-closed config: \`M5PS_TOOL\` is not set`, exit `101`) | 0.00s |

### Isolated Per-Case Timings (`M6_AACE_UI=1 ... --exact --test-threads=1`, Gate `<= 10.000s`)

| Test case | Parallel (`--nocapture`) | Isolated internal | Isolated harness | Gate (`<= 10.000s`) |
|---|---:|---:|---:|---|
| `v01_dual_protocol_widget_compile_run_and_original_calendar_boundary` | 2.386s | 2.344s | 2.56s | PASS |
| `v02_three_generations_bad_preserves_reopen_rerun_and_repair` | 6.306s | 6.255s | 7.07s | PASS |
| `v02_injected_generation_compile_and_run_failures_preserve_last_good` | 3.577s | 3.547s | 3.76s | PASS |
| `v03_cache_identity_package_generation_request_and_cross_file_span_controls` | 5.493s | 5.481s | 5.93s | PASS |
| `v03_authority_hold_separation_digest_swap_disconnect_cancel_late_and_recovery` | 6.063s | 6.052s | 6.25s | PASS |
| `v04_default_race_byte_identical_zero_tools_and_fail_closed_config` | 0.348s | 0.354s | 0.35s | PASS |

## Next Action

- **Hand off to `work` (bounded repair)** to fix **F-01** and **F-02** (and optionally fold **N-01..N-04**) on `plan-296-dev`, add targeted negative tests for both findings, re-run all Section 6 commands + `--exact` timings (`<= 10.000s`), and return for focused T-05 re-review.
