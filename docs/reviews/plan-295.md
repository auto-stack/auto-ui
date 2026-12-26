---
plan_id: PLAN-295
plan_revision: 1
review_scope: final
verdict: pass
reviewed_commit: f72ba22fdb14ae8902aa79ec3e02777530f46ab8
base_commit: 22a0b9660f86c31e0555c56eed6b57baa43f91b8
branch: plan-295-dev
worktree: /home/zpm/autostack/.wt/ui-295/auto-ui
auto_lang_commit: 1675ec11f6888258e429f03bea7b424b97291d2d
date: 2026-12-26
reviewer: PLAN-295 independent final reviewer subagent (T-05; separate context; read-only implementation audit with independent test replays)
---

# PLAN-295 Review · M6 B6 · AGE 采用已发布 ABC 与实例执行许可

## Verdict: PASS (Final)

Bound to frozen implementation commit `f72ba22fdb14ae8902aa79ec3e02777530f46ab8` on `plan-295-dev` (worktree `/home/zpm/autostack/.wt/ui-295/auto-ui`, parent `master@22a0b9660f86c31e0555c56eed6b57baa43f91b8`, companion read-only `auto-lang@1675ec11f6888258e429f03bea7b424b97291d2d`). No production code, test code, `Cargo.lock`, Plan file, or sibling worktree was modified during review; only this review document is created and committed separately as documentation-only.

All four acceptance criteria (`AC-01`..`AC-04`), all four verification groups (`V-01`..`V-04`), all independent protocol/provenance/authority/lifecycle security audits, and all timing and hygiene gates pass with zero blocking findings. Every one of the 8 new real-producer integration tests in `m6_aace_age_session` completes well below the `<= 10.000s` per-case wall-time gate (`<= 6.338s` isolated `--exact --test-threads=1`, `<= 6.401s` default threads, `<= 6.395s` `--test-threads=4`), with 0 compiler warnings in `age-ace-session`, 0 lingering processes, and 0 dirty files across all four sibling read-only worktrees.

## Reviewer Identity & Limits

- **Actual reviewer**: separately assigned T-05 final-reviewer subagent operating in an independent conversation context, read-only against frozen commit `f72ba22f` and prepared artifacts in `P=/home/zpm/autostack/plan-artifacts/plan-295/auto-ui`. It is **not** a second human reviewer, nor a Windows/Aunix or real IDE reviewer.
- **Independent verification performed**:
  - Full diff audit of `22a0b966..f72ba22f` across all 5 changed files (`Cargo.lock`, `crates/age-ace-session/Cargo.toml`, `crates/age-ace-session/src/lib.rs`, `crates/age-ace-session/src/m6_session.rs`, `crates/age-ace-session/tests/m6_aace_age_session.rs`).
  - End-to-end payload tracing from `M5PS/1` (`auto_host_runtime::service_session`) and `M4CE/1` (`m4-checked-events.rs`) through `artifact_from_m4ce_publication` and `InProcessServiceHost` (`auto_lang_ace_host::inprocess_service`, PLAN-1476) and `HostAuthorityRegistry` (`auto_host_runtime::service_authority`, PLAN-1478).
  - Independent verification of `rustfmt --edition 2021 --check`, `git diff --check`, symlink scan, `Cargo.lock` exact diff, compiler warnings in `age-ace-session`, sibling worktree cleanliness, prepared tool/frontend identities, all four Section 6 test commands, fail-closed `env -u M5PS_TOOL` check, and isolated `--exact --test-threads=1` plus `--test-threads=4` timings on all 8 `m6_aace_age_session` tests.
- **Limits**: Spark Linux ARM64 (`aarch64-unknown-linux-gnu`) only; dev/debug (`test`) profile only (`--release` not used); Windows/Aunix native selection, product default cutover (remains RACE), and real IDE extension interaction are out of scope (M8.5).

## Baseline, Dependencies & Inputs

- **Approved semantic baseline**: PLAN-295 revision 1 (`docs/plans/295-m6-aace-age-session.md` §0–§10), `docs/specs/runtime/age-checked-events.md`, `auto-lang` PLAN-1470 / PLAN-1475 / PLAN-1476 / PLAN-1478.
- **Code diff (`22a0b966..f72ba22f`, 5 files, +4,130 / −0)**:
  - `Cargo.lock` (+2 lines: `"auto-host-runtime"` and `"auto-lang-ace-host"` added under `age-ace-session` dependencies; zero unrelated lock changes).
  - `crates/age-ace-session/Cargo.toml` (+3 lines: path deps on `../../../auto-lang/crates/auto-host-runtime` and `../../../auto-lang/crates/auto-lang-ace-host`).
  - `crates/age-ace-session/src/lib.rs` (+1 line: `pub mod m6_session;`; `age_session_core.rs` and `checked_events.rs` 100% untouched).
  - `crates/age-ace-session/src/m6_session.rs` (+2,893 lines: `M6AgeProducerConfig`, `AgeM6Module`, `compute_author_inventory_digest`, `compute_m4ce_snapshot_digest`, `M6ExpectedM4ceRequest`, `verify_and_admit_m4ce_response`, `AgeM6Session`, explicit `AgeSession::open_m6` / `AgeSession::open_m6_modules`).
  - `crates/age-ace-session/tests/m6_aace_age_session.rs` (+1,231 lines: 8 real-producer integration tests covering V-01..V-04 / AC-01..AC-04).
- **Hygiene & build checks (verified at `f72ba22f`)**:
  - `git diff --check 22a0b966..f72ba22f`: clean (exit 0).
  - `rustfmt --edition 2021 --check` on `crates/age-ace-session/src/lib.rs`, `src/m6_session.rs`, `tests/m6_aace_age_session.rs`: clean (`RUSTFMT_OK`).
  - Zero symlinks in `/home/zpm/autostack/.wt/ui-295/auto-ui` outside `target/`/`.git/`.
  - Compiler warnings in `age-ace-session`: **0** (`ZERO_AGE_ACE_SESSION_WARNINGS`; only pre-existing upstream warnings in untouched `auto-lang` crates).
  - Zero `ProgramSnapshot`, `AvValue`, or `unsafe` usage in `crates/age-ace-session/src/m6_session.rs` and `lib.rs` (only doc comments stating the boundary).
- **Sibling read-only worktrees under `/home/zpm/autostack/.wt/ui-295/` (all verified 0-dirty clean)**:
  - `auto-lang`: `1675ec11f6888258e429f03bea7b424b97291d2d` (dirty=0)
  - `auto-down`: `ec81459e1beb996235032d3f077124276cb858ab` (dirty=0)
  - `auto-web`: `f5ea2536d59ec9147fb449eab28cabcbab81c5ae` (dirty=0)
  - `auto-parser`: `1f0973b43a43837f3229ef71b751ac5a1a14ff1c` (dirty=0)
- **Prepared tools & frontends (`P=/home/zpm/autostack/plan-artifacts/plan-295/auto-ui`)**:
  - `M5PS_TOOL` (`$P/lang-target/debug/examples/m5-project-session`): sha256 `e6eddd3554d1fad933ce3d3fc5721040249cfdfd6be6d47e9f61c3c03b5b45bb`
  - `M4CE_TOOL` (`$P/lang-target/debug/examples/m4-checked-events`): sha256 `5b0d1cb4b25a6a324ef9d3fd6a1299abdfd39679ebe56b0403feda4520ea2639`
  - `M5PS_COMPONENT_FRONTEND` (`rules-age-component-v1`): identity `f434e255aa035a48f7f38b8b04d171ed0ece11da54b0d68eef2876bd87ba9456`
  - `M5PS_PACKAGE_FRONTEND` (`rules-age-package-v1`): identity `bc0fdb7c2597c8fa45d7aabcfa1c647684c4ba4b190b689b26254a8d5fd0e7e5`
  - `M4CE_IDENTITY` (`$P/m4ce-identity.json`): `protocol=M4CE/1`, `checker=m4ce-event/1`, `compiler=708a646a6541265baf5ed2f25f63f57181e59c6023d6438e22224f676d604dad`, `package=591db9e8338c3586b8c7e430922d43c92d3435f5c7c35f918b7c7713c8b89a8c`

## Independent Code, Protocol & Security Audit

1. **Real published ABC execution with zero RACE fallback**:
   - `AgeM6Session` (`m6_session.rs`) never imports or calls `AgeSession::open`, `compile_age_package_with_scenario`, `ace-av` directly, or any local compiler (`local_race_compiles == 0` structurally).
   - `AgeSession::open_m6` / `open_m6_modules` run real `M5PS/1` (`ServiceSessionClient::spawn` -> `open_session` -> `check` -> `hold`) and real `M4CE/1` (`m4-checked-events check`), convert `publication` via `artifact_from_m4ce_publication`, admit via `InProcessServiceHost::admit_artifact` (which verifies ABC decode, owner scope `app::<component>`, globals, inits, exports vs decoded MIR, unit re-verification, and dry-link), verify `unit.abc_blake3() == published_abc_blake3`, and instantiate isolated instances via `InProcessServiceHost::instantiate`.
   - `InProcessServiceHost::dispatch` executes verified ABC in-process with `external_process_spawns_on_dispatch == 0`, recording real `export_def_id` (`d142` for `Panel::Add`), strictly monotonic `av_execution_seq`, and `published_abc_blake3 == loaded_abc_blake3`.
   - Verified across `Panel` (`rules-age-component-v1` and `rules-age-package-v1`) and `Counter` (`age-counter/main.at`).
2. **Independent dual-protocol provenance verification**:
   - `M5PS/1` and `M4CE/1` snapshot digests are never compared directly across protocols (explicitly confirmed distinct in `ui295_v01_panel_dual_instance_published_abc_and_zero_spawns`).
   - Both protocol requests are derived from the exact same `AgeM6Module` inventory (tracked by canonical `author_inventory_blake3` over module id, filename, and exact UTF-8 bytes).
   - `M5PS/1` responses are verified by PLAN-1475 `ServiceSessionClient::check` -> `apply_verified_reply` (wire BLAKE3 frame, pinned frontend identity, `request_id`, `seq`, entry/config/frontend/package, exact bytes/versions/open_epochs, per-file publish inventory, spans/slices) plus `AgeM6Session` requiring `ServiceTerminalKind::Success`, `PublishIntent::PublishCleanClear`, and non-empty snapshot.
   - `M4CE/1` responses are verified by `verify_and_admit_m4ce_response` (`m6_session.rs:777-1187`): `status == "ok"`, `protocol`, `request_id`, `package`, `entry`, `component`, `instance`, `module_generation == body_generation`, publisher `identity` (`compiler`/`package`/`checker`), every echoed `files[]` row (`name`, `inventory`, `version`, `epoch`, `bytes`), independent `compute_m4ce_snapshot_digest` matching `m4-checked-events.rs:427-441` (`m4ce-snapshot/1\n` BLAKE3, catching same-length byte swaps), full `result.component`/`messages`/`handlers` (rejecting partial echoes), mandatory `publication.status == "ok"` (rejecting check-only / missing / failed ABC), and `InProcessServiceHost::admit_artifact` (rejecting corrupted `abc_hex` / digest mismatches).
3. **Real PLAN-1478 execution permits & stage separation**:
   - Checking never mints a permit; `AgeM6Session` holds no `HostAuthorityRegistry` and only constructs read-only `PermitGrantRequest` descriptors (`permit_grant_request`) bound to live `SessionIdentity` (`owner`, `wire_token`, `connection_gen`, `impl_choice`, `ConnectionInvalidation`), `open_gen`, `instance_id`, `active_m4ce_snapshot`, and `body_generation`.
   - Read-only `ResultHold` (`hold_published_result` / `read_hold`) never grants execution authority.
   - Pre-enqueue gate (`validate_pre_enqueue`, `m6_session.rs:1856-2029`) rejects with `AgeM6RejectStage::PreEnqueue`, 0 enqueued, and 0 dispatches: closed session, foreign-session/stale-connection/stale-generation/stale-instance tickets, wrong component, unknown instance, unknown message, unsupported lifecycle message (`Tick`), missing handler, arity mismatch, type mismatch (`str`/`bool`), `i64` outside `i32`, and runtime-unsupported arg lane (`SelectDay(str, int)`).
   - In-flight gate (`execute_queued_event` + `InProcessServiceHost::dispatch`, `m6_session.rs:2092-2258`) rejects with `AgeM6RejectStage::InFlight`, 0 new executions, and 0 commits: closed session, invalidated connection, stale queued ticket/generation/instance epoch, `CompileTimeEval` permit (`authority.operation-mismatch`), foreign registry permit (`authority.foreign-registry`), wrong-instance permit (`authority.instance-mismatch`), revoked permit (`authority.revoked`), and stale-gen unrevoked permit (`authority.snapshot-mismatch` / `authority.published-gen-mismatch`). `InProcessServiceHost::dispatch` additionally re-verifies permits with `verify_for_publish` before atomic commit.
4. **Zero-arg sends & unsupported messages**:
   - `enqueue_unit_event` / `dispatch_unit_event` route through the exact same pre-enqueue ticket gate and in-flight permit gate (`Reset` rejects stale ticket pre-enqueue with 0 enqueued, executes with valid ticket + permit; `Tick` is explicitly rejected pre-enqueue as `age.m6.message-unsupported-lifecycle`; `SelectDay(str, int)` is explicitly rejected pre-enqueue as `age.m6.message-unsupported-runtime-arg`).
5. **Atomic generation swap, reconnect, and zero-resource teardown**:
   - Bad edit (`gen2_bad_swapped.at`) publishes 2 `source.type-mismatch` diagnostics (`SourceDiagnostic` / `PublishDiagnostics`) while preserving Gen 1 live; Gen 1 continues handling events only while its Gen 1 permit stays valid and stops immediately upon permit revocation (`authority.revoked`).
   - Repaired edit (`gen3_repaired.at`, `.count += delta + 1`) freezes independent expectations (`[6, 0, 5]`, `[11, 0, 4]`) prior to running, swaps atomically to Gen 2 with a distinct ABC digest (`published_abc_blake3 == loaded_abc_blake3 != gen1_abc`), resets instances to `[0, 0, 0]`, invalidates old Gen 1 tickets (pre-enqueue) and unrevoked Gen 1 permits (in-flight), and serves the new behavior with fresh Gen 2 permit + ticket.
   - Queued-then-revoked, queued-across-swap, and queued-across-same-name-recreate all produce 0 executions/commits.
   - `reconnect()` bumps `connection_gen`, invalidates old `ResultHold` (`session.cross-connection`), old queued events (`age.m6.in-flight-stale-generation`), and old permits (`authority.connection-invalidated`).
   - `close()` + `shutdown()` stop accepting new work, clear pending queue, reap all in-process instances/leases/views/bytes to `0`, release internal hold once, close remote session once, keep external cloned `ResultHold` readable until final local owner release (`LocalOwnerReleased` -> `RemoteReleased`), verify `m5ps_stats().is_zero_resources() == true`, exit cleanly (`Some(0)`, `reaped_process_tree == true`), and leave zero lingering processes.
6. **Boundary & compatibility**:
   - `M6AgeProducerConfig::new` rejects non-AGE `rules-v1` (`age.m6.config-unsupported`), cross-profile substitution (component frontend loaded as `rules-age-package-v1` -> `PREPARATION STALE`), missing tools (`PREPARATION MISSING`), and non-absolute `M4CE_GEN1_DIR` (`PREPARATION CORRUPT`).
   - Default RACE `AgeSession::open` (`race/ace-av`), UI-290 `m4_aace_checked_events` (10/10), and all legacy tests pass unchanged.

### Non-Blocking Notes (Informational for T-06 / Future Hardening)

1. In `AgeM6Session::update_modules` (`crates/age-ace-session/src/m6_session.rs:2405-2416`), `self.active_hold` is swapped and the previous hold released immediately before `install_admitted_candidate`. Because `InProcessServiceHost::admit_artifact` already ran the identical deterministic `link_snapshot` + `unit_binding_complete()` during Step 2, `replace_instance` does not fail in practice; releasing `old_hold` after `install_admitted_candidate` returns `Ok` would be slightly tighter defensively.
2. In `run_m5ps_clean_check` (`m6_session.rs:2763-2820`), `ServiceSessionClient::check` already verifies every requested file appears in `per_file_counts` (`session.missing-publish-file`); additionally asserting `pub_check.per_file_counts.len() == modules.len()` (as in PLAN-294's `admit_m5_publication`) would also reject any unexpected extra publish rows from a misbehaving server.
3. `docs/plans/295-m6-aace-age-session.md` remains at `status: drafting` on `plan-295-dev`; T-06 merge should fold work/review receipts cleanly when landing and archiving.

## Acceptance & Evidence Map

| AC | Status | Verified Path & Evidence |
|---|---|---|
| AC-01 | **PASS** | `ui295_v01_panel_dual_instance_published_abc_and_zero_spawns` (`3.531s` iso / `3.646s` def / `3.555s` `-t 4`) & `ui295_v01_counter_zero_arg_reset_requires_ticket_and_permit` (`3.100s` iso / `3.230s` def / `3.117s` `-t 4`) verify real `Panel` (`[0,0,0] -> Add(7) [7,0,7] -> Add(5) [12,0,5]`, `panel-b` `[0,0,0]`, `panel-a` 2 / `panel-b` 0 dispatches, `export_def_id=d142`) and `Counter` (`Add(7) [7,7] -> Add(5) [12,5] -> Reset [0,0]`, `counter-b` `[0,0]`), `published_abc_blake3 == loaded_abc_blake3`, `external_process_spawns_on_dispatch == 0`, `local_race_compiles == 0`, plus `rules-age-package-v1` Panel verification in `v04`. |
| AC-02 | **PASS** | `ui295_v02_payload_provenance_tamper_missing_abc_and_old_payload_rejected` (`5.752s` iso / `5.897s` def / `5.810s` `-t 4`) & `ui295_v02_pre_enqueue_and_authority_revocation_stages` (`3.586s` iso / `3.720s` def / `3.626s` `-t 4`) verify rejection of same-length byte swap, wrong version, wrong snapshot digest, wrong instance, wrong publisher identity, missing/failed ABC publication, partial echo, cross-request payload, corrupted `abc_hex`, pre-enqueue message/arity/type/range/unsupported/unknown-instance (0 enqueued), read-only `ResultHold` without permit, foreign registry, `CompileTimeEval` permit, wrong-instance permit, and revoked permit (0 executions/commits). |
| AC-03 | **PASS** | `ui295_v03_bad_edit_keeps_old_repaired_swaps_and_invalidates_old_ticket` (`6.338s` iso / `6.401s` def / `6.395s` `-t 4`), `ui295_v03_queued_then_revoked_and_queued_across_swap_rejected` (`6.106s` iso / `6.149s` def / `5.999s` `-t 4`), & `ui295_v03_disconnect_reconnect_instance_reuse_late_close_and_zero_resources` (`6.154s` iso / `6.191s` def / `6.116s` `-t 4`) verify bad edit keeping Gen 1 live only while Gen 1 permit stays valid, atomic Gen 2 swap (`[6,0,5]` / `[11,0,4]`) invalidating old tickets and unrevoked Gen 1 permits, queued-then-revoked / queued-across-swap / queued-across-recreate 0 commits, reconnect `connection_gen` bump invalidating old holds & permits, last-owner `ResultHold` release, zero terminal resources, clean exit `0`, and `ZERO_LINGERING_PROCS`. |
| AC-04 | **PASS** (T-06 merge owns closeout) | `ui295_v04_config_boundary_and_default_race_untouched` (`3.648s` iso / `3.681s` def / `3.622s` `-t 4`), `m4_aace_checked_events` 10/10 PASS (`6.93s`), legacy 3-target suite 32/32 PASS (`0.32s`), full default `age-ace-session` (AACE env cleared) 79/79 PASS (including explicit skip notices for M4 & M6), fail-closed `env -u M5PS_TOOL` (exit `101`). SD-01 publication & SVC-14 handoff owned by T-06 merge. |

## Measured Independent Replays (Session Report)

- **Profile & concurrency**: dev/debug (`test` profile `[unoptimized + debuginfo]`), `--offline --locked -j 4`, `RUSTC_WRAPPER=""`, `TMPDIR="$P/tmp"`.
- **Machine occupancy check**: Checked `ps aux` before test execution; one competing `plan-1481` `rustc` process (~1 core on this 20-core host) was active; zero competing `auto-ui`, `age-ace-session`, `m5-project-session`, or `m4-checked-events` processes existed. Post-run check confirmed `ZERO_LINGERING_PROCS` and no new temporary directories left behind in `$P/tmp`.

### Module / Target Summary

| Test module / actual scope | Result and executed/excluded counts | Tests time |
|---|---|---|
| Build check (`--tests --no-run -p age-ace-session`) | **PASS** (0 warnings in `age-ace-session`) | n/a |
| `AUTO_UI_M4_AACE=1` `--test m4_aace_checked_events` | **PASS 10/10** (0 failed, 0 ignored, 0 filtered) | 6.93s |
| `M6_AACE_UI=1` `--test m6_aace_age_session` (default threads) | **PASS 8/8** (0 failed, 0 ignored; max case **`6.401s <= 10.000s`**) | 6.40s |
| `M6_AACE_UI=1` `--test m6_aace_age_session` (`--test-threads=4`) | **PASS 8/8** (0 failed, 0 ignored; max case **`6.395s <= 10.000s`**) | 9.67s |
| `M6_AACE_UI=1` `--test m6_aace_age_session` (all 8 `--exact --test-threads=1`) | **PASS 8/8** (each 1/1, 7 filtered; max case **`6.338s <= 10.000s`**) | 38.22s sum |
| Fail-closed `M6_AACE_UI=1 env -u M5PS_TOOL` (`v01_panel --exact`) | **EXPECTED FAIL 0/1** (`PREPARATION MISSING: M6_AACE_UI=1 requires M5PS_TOOL`, exit `101`) | 0.00s |
| Legacy 3-target (`legacy_ui_events_and_lifecycle_1297` + `legacy_ui_reload_and_diagnostics_1297` + `s3`) | **PASS 32/32** (`15 + 14 + 3`, 0 failed) | 0.32s |
| Default `-p age-ace-session` (all AACE env vars cleared) | **PASS 79/79** (`--lib` 0, `legacy_events` 15, `legacy_reload` 14, `legacy_state` 15, `m4` 10 explicit skip, `m6` 8 explicit skip, `s1` 4, `s3` 3, `s4` 10, doc-tests 0) | 0.65s |

### Added New Cases Inventory at `f72ba22f` (8 integration cases — ALL `<= 10.000s`)

| New case ID | What behavior and oracle it tests | Profile | Isolated (`-t 1`) | Default | `-t 4` | Result / `<=10s` gate |
|---|---|---|---|---|---|---|
| `ui295_v01_panel_dual_instance_published_abc_and_zero_spawns` | Real `Panel` 2 instances (`panel-a`/`panel-b`), `Add(7)` -> `[7,0,7]`, `Add(5)` -> `[12,0,5]`, B stays `[0,0,0]`, `published_abc_blake3 == loaded_abc_blake3`, distinct `M5PS/1` vs `M4CE/1` snapshots, A=2 / B=0 dispatches, `export_def_id=d142`, 0 spawns/event, 0 local RACE compiles, zero-resource close/shutdown. | dev/test | `3.531s` | `3.646s` | `3.555s` | **PASS** (`<= 10.000s`) |
| `ui295_v01_counter_zero_arg_reset_requires_ticket_and_permit` | Real `Counter` 2 instances (`Add(7)` -> `[7,7]`, `Add(5)` -> `[12,5]`, B `[0,0]`), zero-arg `Reset` rejects stale ticket pre-enqueue (`age.m6.dispatch-stale-generation`), `Tick` rejected pre-enqueue (`age.m6.message-unsupported-lifecycle`), authorized `Reset` -> `[0,0]`, 0 spawns/event, 0 local compiles. | dev/test | `3.100s` | `3.230s` | `3.117s` | **PASS** (`<= 10.000s`) |
| `ui295_v02_payload_provenance_tamper_missing_abc_and_old_payload_rejected` | Real `M4CE/1` gen-2 probe: untampered admits, while same-length byte swap (`.Add(7)`->`.Add(8)`), wrong version, wrong snapshot digest, wrong instance, wrong compiler identity, missing `publication`, `status=failed` check-only, partial echo, cross-request valid payload, and corrupted `abc_hex` are all rejected at `Verification` leaving live Gen 1 untouched. | dev/test | `5.752s` | `5.897s` | `5.810s` | **PASS** (`<= 10.000s`) |
| `ui295_v02_pre_enqueue_and_authority_revocation_stages` | Pre-enqueue rejections (`NoSuch`, arity 0/2, `str`/`bool` type mismatch, `i64::MAX` range, runtime-unsupported `SelectDay(str, int)`, unknown instance) with 0 enqueued; read-only `ResultHold` without permit, foreign registry, `CompileTimeEval` permit, wrong-instance permit, and revoked permit rejected `InFlight` with 0 executions/commits. | dev/test | `3.586s` | `3.720s` | `3.626s` | **PASS** (`<= 10.000s`) |
| `ui295_v03_bad_edit_keeps_old_repaired_swaps_and_invalidates_old_ticket` | Bad edit (`gen2_bad_swapped.at`) publishes 2 `source.type-mismatch` diagnostics while keeping Gen 1 live until Gen 1 permit revocation; repaired edit (`gen3_repaired.at`) swaps atomically to Gen 2 (new ABC digest), invalidates old ticket (pre-enqueue) and unrevoked Gen 1 permit (in-flight), executes `[6,0,5]` then `[11,0,4]` with fresh Gen 2 permit. | dev/test | `6.338s` | `6.401s` | `6.395s` | **PASS** (`<= 10.000s`) |
| `ui295_v03_queued_then_revoked_and_queued_across_swap_rejected` | Enqueued event whose permit is revoked before dequeue (`authority.revoked`) and enqueued Gen 1 event dequeued after Gen 2 swap (`age.m6.in-flight-stale-generation`) both produce 0 new executions/commits. | dev/test | `6.106s` | `6.149s` | `5.999s` | **PASS** (`<= 10.000s`) |
| `ui295_v03_disconnect_reconnect_instance_reuse_late_close_and_zero_resources` | Same-name instance recreate (`instance_epoch` bump + stale queued/ticket rejection), disconnect/reconnect (`connection_gen` bump + old hold `session.cross-connection` + old queued/permit rejection), cloned external `ResultHold` last-owner release (`LocalOwnerReleased` -> `RemoteReleased`), late post-close arrivals rejected, all M5PS/in-process resources == 0, clean exit `0`. | dev/test | `6.154s` | `6.191s` | `6.116s` | **PASS** (`<= 10.000s`) |
| `ui295_v04_config_boundary_and_default_race_untouched` | Default RACE `AgeSession::open` (`race/ace-av`), rejection of `rules-v1` (`age.m6.config-unsupported`), cross-profile substitution (`PREPARATION STALE`), missing tool (`PREPARATION MISSING`), relative `M4CE_GEN1_DIR` (`PREPARATION CORRUPT`), plus real `Panel` open/dispatch under `rules-age-package-v1` (`M5PS_PACKAGE_FRONTEND`). | dev/test | `3.648s` | `3.681s` | `3.622s` | **PASS** (`<= 10.000s`) |

## Frozen Document Delta (SD-01 Readiness)

- **Proposed specification delta**: `SD-01` (`modify` `docs/specs/runtime/age-checked-events.md`, `supersedes_spec_components: [docs/specs/runtime/age-checked-events.md]`, `new_spec_components: []`, `touched_goals: []`).
- **Readiness assessment**: Ready for T-06 merge publication. `docs/specs/runtime/age-checked-events.md` cleanly supports extending the existing UI-290 contract with the explicit M6 `AgeM6Session` (`AgeSession::open_m6` / `open_m6_modules`, backend `aace-m6/inprocess-abc`) covering:
  1. Pinned producer configuration (`M6AgeProducerConfig`, restricted strictly to `rules-age-component-v1` or `rules-age-package-v1`, fail-closed preparation, zero local RACE fallback).
  2. Independent dual-protocol provenance verification (`M5PS/1` persistent `ServiceSessionClient` + `ResultHold` and `M4CE/1` full file/version/epoch/bytes/recomputed-snapshot/identity/publication verification mapped to the same canonical `AgeM6Module` inventory, never comparing protocol-specific snapshots directly).
  3. Separation of pre-enqueue validation (`PreEnqueue`, 0 enqueued, covering tickets, targets, declared messages, zero-arg `Reset`, explicit rejection of `Tick` and runtime-unsupported `SelectDay(str, int)`, arity, type, and `i32` bounds) from host-owned PLAN-1478 execution permits (`HostAuthorityRegistry` / `ServiceExecPermit`, verified pre-dispatch and pre-commit inside PLAN-1476 `InProcessServiceHost::dispatch`, with checking and `ResultHold` never granting execution).
  4. Atomic candidate swap on verified `M5PS/1` + `M4CE/1` + admitted ABC (bad edit publishing diagnostics while keeping live old generation only while its permit remains valid; repaired edit invalidating old tickets & permits), same-name instance epoch invalidation, reconnect `connection_gen` invalidation, and strict teardown order yielding zero lingering instances/leases/views/bytes/holds/sessions/processes.
- Zero writes to legacy `specs.json`.

## Pending Closeout Gates (T-06 merge)

- Verify frozen commit `f72ba22fdb14ae8902aa79ec3e02777530f46ab8` (plus docs-only final review commit) passes the full Section 6 test union on an idle host in dev/debug profile (`-j 4`).
- Land onto `auto-ui/master`, publish `SD-01` into `docs/specs/runtime/age-checked-events.md`, write `docs/reports/plan-295.md`, update `docs/design/autoui/m3-linux-runtime-and-delivery.md` M6 B6 table and `docs/plans/README.md`, hand off the actual adoption commit to `auto-lang` SVC-14, archive PLAN-295, and clean worktree + artifacts per repository guardrails.
