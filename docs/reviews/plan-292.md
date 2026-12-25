---
plan_id: PLAN-292
plan_revision: 1
review_scope: final
verdict: pass
reviewed_commit: a7d2748738d6d0fd10b4ca2b9853ea531a7c3469
base_commit: 0061b4b95a626ab6db5253aaecf6ddc37398f522
branch: plan-292-dev
worktree: /home/zpm/.codex/worktrees/ui-292/auto-ui
date: 2026-12-25
reviewer: PLAN-292 independent final reviewer subagent (separate session; read-only implementation audit with independent test replays)
---

# PLAN-292 Review · M5 · LSP 组件事件诊断常驻回归

## Verdict: PASS

Bound to implementation commit `a7d2748738d6d0fd10b4ca2b9853ea531a7c3469` on `plan-292-dev` (worktree `/home/zpm/.codex/worktrees/ui-292/auto-ui`, base `0061b4b95a626ab6db5253aaecf6ddc37398f522` on `auto-ui/master`; clean working tree before and after review). No production code, test code, `Cargo.lock`, or Plan scope was modified during review; this review document is committed separately as documentation-only.

## Reviewer Identity & Limits

- **Actual reviewer**: separately assigned final-reviewer subagent session in an independent context, operating read-only on the committed worktree and artifacts in `P=/home/zpm/autostack/plan-artifacts/plan-292/auto-ui`. It is **not** a second human reviewer, nor a Windows/Aunix or real IDE reviewer. It did not rely on executor claims: it audited the diff, all three touched test files, `crates/auto-lsp/src/backend.rs`, upstream C4 fixtures (`auto-lang`), artifact hashes, and independently replayed all AC-04 targets in dev/debug profile (`-j 4`).
- **Limits**: Spark Linux ARM64 only; dev/debug profile only (`--release` not used); Windows/Aunix native selection, real IDE extension interaction, product default switching (remains RACE), `M5PS/1` persistent sessions (PLAN-1462), and full 1450 `component-selectday` syntax beyond the locked C4 profile subset (`D-M4-1454-LOCKED-PROFILE-SUBSET`) are out of scope and remain unverified here.

## Baseline, Dependencies & Inputs

- **Approved semantic baseline**: PLAN-292 revision 1 (`docs/plans/292-m5-aace-lsp-component-diagnostics.md` §1–§8), `docs/specs/runtime/aace-lsp-diagnostics.md`, `docs/design/autoui/m3-linux-runtime-and-delivery.md#m5-lsp`, and `auto-lang/docs/reports/plan-1454.md` (C4).
- **Changed set (`0061b4b9..a7d27487`)**: 3 test-only files (+1581/−528):
  - `crates/auto-lsp/tests/m5_aace_component_diagnostics.rs` (new, 1017 lines, 7 tests)
  - `crates/auto-lsp/tests/support/mod.rs` (new, 547 lines, shared stdio LSP harness / UTF-16 oracle / preparation helper extracted verbatim from `m4_aace_diagnostics.rs` plus atomic `WORKSPACE_SEQ` and `any_publish_since`)
  - `crates/auto-lsp/tests/m4_aace_diagnostics.rs` (refactored to import `support`; all 10 test functions, assertions, budgets, and explicit-enable semantics preserved identically)
  - Zero production files modified (`crates/auto-lsp/src/` untouched), `Cargo.lock` untouched (sha256 `6f07ec9ccbb3ffb2375a906de8e28b798ffae9b285623fae78ef808369cb3894`, matching C4), zero symlinks in worktree, `rustfmt --edition 2021 --check` clean on all 3 files, `git diff --check` clean, zero compiler warnings in touched test targets (only 7 pre-existing warnings in untouched `crates/auto-lsp/src/semantic_tokens.rs`).
- **Sibling checkouts under `/home/zpm/.codex/worktrees/ui-292/` (read-only)**:
  - `auto-lang`: `7f98e9c2a6839ae13bae692f6db83c4b490b60e4` (post-1455/1458 mainline; vs C4 UI-build `86254dedd7` & C4 producer `a62544e3e8`)
  - `auto-parser`: `c72274ca65aeb6cad5f6ffbe3a600597f8321b4b` (matches C4)
  - `auto-web`: `f5ea2536d59ec9147fb449eab28cabcbab81c5ae` (matches C4)
  - `auto-down`: `ec81459e1beb996235032d3f077124276cb858ab` (vs C4 `c4c9e89`)
- **Prepared tool & frontends (`P=/home/zpm/autostack/plan-artifacts/plan-292/auto-ui`)**:
  - Real tool: `$P/lang-mainline-target/debug/examples/m4-project-check` sha256 `8fd21ad4b661c1920ab9d77a85153213f38b21b9cbd9c27db2c47390e3a41bda`
  - `ordinary` (`rules-v1`): identity `d7aba38612bd0ff7c4a90e70ebbb66281cd5728c0744e01bffa6aca7d61a9e17` (exact match to C4 `d7aba386…`), `MANIFEST` `config=rules-v1`, sha256 `IDENTITY` `97388e76…` / `MANIFEST` `edbe6a49…` / `units.bin` `044b6c0a…` (`$P/rebuild2/ordinary` byte-identical)
  - `component` (`rules-age-component-v1`): identity `1da2f35d68ba6a0fc4635781c6f5276d4ea380203f3aabc769c017ea7ab2f124` (exact match to C4 `1da2f35d…`), `MANIFEST` `config=rules-age-component-v1`, sha256 `IDENTITY` `16e11873…` / `MANIFEST` `6e585235…` / `units.bin` `4becba19…` (`$P/rebuild2/component` byte-identical)

## Independent Code & Oracle Audit

1. **No implicit builds (including cache-miss & error paths)**: Inspected all `Command::new` and shell-wrapper call sites across `m5_aace_component_diagnostics.rs`, `m4_aace_diagnostics.rs`, and `support/mod.rs`. Zero invocations of `cargo`, `rustc`, or any build/rebuild fallback exist. Only pre-built `M4PC_TOOL`, Cargo-provided `env!("CARGO_BIN_EXE_auto-lsp")`, and `kill -0` (existing `m4` PID liveness check) are spawned. Missing/stale/mismatched preparation panics immediately with `PREPARATION MISSING` / `PREPARATION STALE` / `PREPARATION CONFIG MISMATCH`.
2. **Independent UTF-16 oracle & C4 locked syntax**: `COMP_SELECTDAY_GOOD` and `COMP_SELECTDAY_BAD` match `auto-lang/tests/aac-syntax/examples/m4-project-check.rs` L2405–L2420 byte-for-byte. `expected_swapped_ranges()` derives byte ranges directly from `COMP_SELECTDAY_BAD` via `byte_range_after` + `position_oracle` (never reverse-engineered from diagnostic messages), cross-checks `(3,42)-(3,44)` and `(3,46)-(3,48)`, and `assert_swapped_selectday_diagnostics()` asserts `diagnostics.len() == 2`, `source == "aace"`, `code == "source.type-mismatch"`, `severity == 1`, exact UTF-16 ranges, and `range_slice(COMP_SELECTDAY_BAD, &diag["range"])` slicing back to `.d` and `.s`.
3. **V-02 / §5.3 multi-step flow audit (important physical-gate analysis)**:
   - An isolated single `rules-age-component-v1` check in dev/debug profile takes **`7.734s`** on this host (matching C4's `7.52s`/`7.75s`/`7.55s` per step). Executing 2 sequential awaited real checks (`didOpen(BAD)` -> wait -> `didChange(GOOD)` -> wait, ~15.5s) or 3 sequential awaited real checks (`didOpen(GOOD)` -> wait -> `didChange(BAD)` -> wait -> `didChange(GOOD)` -> wait, ~23.2s) inside one test case is physically incompatible with the mandatory `<= 10.000s` per-new-case gate in dev/debug profile while `M4PC/1` is one-shot.
   - The suite handles this without weakening the 10s gate or switching to `--release` by covering all three real-process phases in separate single-check real tests (`open_good` 7.546s, `unsaved_swapped_args` 7.980s, `unsaved_repair` 8.001s), covering the real-LSP multi-step `didOpen(v1, BAD) [2 real spans] -> didChange(v2/v3/v4 rejected, v1 preserved) -> didClose -> shutdown` flow in `m5_lsp_component_config_failures_preserve_prior_visible_diagnostics` (8.022s), covering the `v2 bad -> v3 repair clear -> late v2 bad refused` transition in `m5_lsp_component_repair_clears_prior_errors_and_refuses_late_bad_result` (0.001s), and retaining `m4_aace_diagnostics::m4_lsp_real_unsaved_dependency_and_repair` (9.010s) on the untouched shared `auto-lsp` backend.
   - **Residual limit (non-blocking; handed to PLAN-1462)**: In `m5_lsp_component_unsaved_repair_clears_diagnostics_and_preserves_disk`, `didOpen(v1, BAD)` and `didChange(v2, GOOD)` are sent without awaiting `v1`, so single-flight cancels `v1` and runs one real check on `v2`; it proves unsaved repair over a broken disk file publishes `v2: []` without touching disk, rather than awaiting prior v1 real diagnostics before clearing in the same `rules-age-component-v1` process. Full single-session `open(GOOD) -> change(BAD) -> change(GOOD)` under `<= 10.000s` requires `M5PS/1` persistent sessions (PLAN-1462).
4. **M4 regression preservation**: Diff audit confirmed all 10 `m4_*` test functions, assertions, timing assertions, and explicit-enable semantics in `m4_aace_diagnostics.rs` are preserved verbatim.
5. **SD delta**: PLAN-292 declares **无 SD 项** (`supersedes_spec_components: []`, `new_spec_components: []`, `touched_goals: []`). Confirmed zero production code or `docs/specs/` changes and zero writes to legacy `specs.json`.

## Acceptance & Evidence Map

| AC | Status | Verified Path & Evidence |
|---|---|---|
| AC-01 | PASS | `rules-v1` (`d7aba386…`) and `rules-age-component-v1` (`1da2f35d…`) verified independently with matching C4 identities and byte-identical `rebuild2` copies; `m4_aace_diagnostics` 10/10 PASS; `M4_AACE_LSP=1` with missing `M4PC_TOOL` fails explicitly (`PREPARATION MISSING`, exit 101) on both `m5` and `m4`; `M4_AACE_LSP` unset explicitly prints `SKIP` on real cases. |
| AC-02 | PASS | Real `auto-lsp` + real `m4-project-check` (`rules-age-component-v1`): clean open publishes `[]` (`v1`); unsaved swapped `SelectDay(.d, .s)` publishes exactly 2 `source=aace`, `code=source.type-mismatch`, `severity=1` diagnostics at `(3,42)-(3,44)` (`.d`) and `(3,46)-(3,48)` (`.s`) on `v2` without modifying disk; unsaved repair over broken disk publishes `[]` on `v2` without modifying disk; pure protocol confirms `v2 bad -> v3 clear -> late v2 refused`. (See non-blocking single-check split note above.) |
| AC-03 | PASS | Direct real producer rejects `config-mismatch` and `config-unknown` (exit 2, zero materialization), `wrong-identity` (`frontend-unknown`, exit 2, zero materialization), and `prepare --config rules-unknown-bogus` (`config-unknown`, no output dir); real `auto-lsp` rejects all three without publishing or falling back to RACE; hold-last-good preserves prior real `v1` component diagnostics across `config-mismatch`, `config-unknown`, and mutated `IDENTITY`; `didClose` silent, `shutdown` clean, snapshot base empty, zero `/tmp` residue and zero orphan processes; default RACE path (`M4_AACE_LSP`/`M4PC_*` unset) shows zero regressions. |
| AC-04 | PASS | Independent final review and replays executed at frozen commit `a7d27487` in dev/debug profile (`-j 4`), including first loaded failure record, clean idle replay, missing-tool failure replay, env-unset default RACE replay, and per-case `<= 10.000s` gate audit. |
| AC-05 | PENDING (merge) | Owned by T-06 merge: frozen affected test union on `plan-292-dev`, merge to `auto-ui/master`, `docs/reports/plan-292.md`, roadmap §9 / plan index backfill (including 1462 handoff & unverified scope), archive & worktree cleanup. |

## Measured Independent Replays (Session Report)

- **Profile & concurrency**: dev/debug (`test` profile `[unoptimized + debuginfo]`), `--offline --locked -j 4`, `RUSTC_WRAPPER=""`.
- **Machine occupancy check**: Checked `ps` before replays.
  - First run (Replay A + Replay B): a competing host build (`auto-ui-tool gen-vue ... auto-todo` + `lang-1460` `m5-ace-impl`) started concurrently right as the batch launched. Replay A (`m5_aace_component_diagnostics`) still passed 7/7 in `8.47s` (`8.729s` wall), while Replay B (`m4_aace_diagnostics`) hit CPU contention (`PUBLISH 83` slowed from ~4.1s to 6.1–6.7s) and failed 3/10 (`m4_lsp_injected_failures_preserve_previous_diagnostics` and `m4_lsp_real_unsaved_dependency_and_repair` timed out at `PUBLISH_WAIT=8s`; `m4_lsp_real_same_version_reopen_uses_new_epoch` finished in `11.822s` > `10s` gate). Retained transparently below.
  - Second run (after confirming zero competing `cargo`/`rustc`/`nextest`/`m4-project-check`/`auto-lsp` processes): Replay B (clean), C1, C2, D1, D2, D3 and isolated single-check floor check all ran cleanly.

### Module / Target Summary

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---|---|---|---|---|
| Build check (`--no-run --test m5_aace_component_diagnostics --test m4_aace_diagnostics`) | PASS (0 warnings in touched targets; 7 pre-existing in `semantic_tokens.rs`) | 0.26s | n/a | n/a | 0.04s | 0.297s |
| `m5_aace_component_diagnostics` (`M4_AACE_LSP=1`, `rules-age-component-v1`, `--test-threads=4`) | **PASS 7/7** (0 failed, 0 ignored) | 0.22s | included in tests | 8.47s | included in tests | 8.729s |
| `m5_aace_component_diagnostics` isolated single-case floor (`m5_lsp_component_open_good_publishes_empty`, `--test-threads=1`) | **PASS 1/1** (6 filtered out) | unobserved (<0.25s) | included in tests | 7.73s | included in tests | ~7.98s |
| `m4_aace_diagnostics` (`M4_AACE_LSP=1`, `rules-v1`, `--test-threads=4`) — **Attempt 1 (under concurrent host builds)** | **FAIL 7/10** (3 failed due to host contention: 2× 8s `PUBLISH_WAIT` timeout, 1× 11.822s > 10s) | 0.32s | included in tests | 12.06s | included in tests | 12.426s |
| `m4_aace_diagnostics` (`M4_AACE_LSP=1`, `rules-v1`, `--test-threads=4`) — **Attempt 2 (idle host)** | **PASS 10/10** (0 failed, 0 ignored; max case 9.201s) | 0.23s | included in tests | 9.40s | included in tests | 9.675s |
| Explicit-enable missing `M4PC_TOOL` (`m5_aace_component_diagnostics`, `m5_lsp_component_open_good_publishes_empty`) | **EXPECTED FAIL 0/1** (`PREPARATION MISSING: M4PC_TOOL is unset`, exit 101; 6 filtered) | 0.24s | included in tests | 0.00s | included in tests | 0.289s |
| Explicit-enable missing `M4PC_TOOL` (`m4_aace_diagnostics`, `m4_lsp_real_eof_empty_range`) | **EXPECTED FAIL 0/1** (`PREPARATION MISSING: M4PC_TOOL is unset`, exit 101; 9 filtered) | 0.23s | included in tests | 0.00s | included in tests | 0.276s |
| Default RACE `--lib` (`M4_AACE_LSP` & `M4PC_*` unset) | **23 passed, 2 pre-existing FAIL** (`diagnostics::tests::synthetic_package_follows_the_root_directory_name` & `module_ids_are_relative_flattened_paths` Windows-path assertions documented in `docs/specs/runtime/aace-lsp-diagnostics.md` L69) | 0.22s | included in tests | 0.51s | included in tests | 0.763s |
| Default RACE `--test integration_test --test lsp_protocol_test` (env unset) | **PASS 8/8** (`integration_test` 4/4, `lsp_protocol_test` 4/4) | 0.24s | included in tests | 0.00s | included in tests | 0.292s |
| Env-unset explicit-skip check (`m4_aace_diagnostics` + `m5_aace_component_diagnostics`, env unset) | **PASS 17/17** (`m4`: 5 real printed `SKIP` + 5 pure/fake ran in 0.51s; `m5`: 6 real printed `SKIP` + 1 pure ran in 0.00s) | 0.24s | included in tests | 0.51s | included in tests | 0.801s |

### Added New Cases (`m5_aace_component_diagnostics`, all `<= 10.000s`)

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / `<=10s` gate |
|---|---|---|---|---|
| `m5_lsp_component_open_good_publishes_empty` | Real `auto-lsp` + real `m4-project-check` (`rules-age-component-v1`): `didOpen(v1, COMP_SELECTDAY_GOOD)` publishes `[]` on `v1`, `source=aace` invariant, disk unchanged, `didClose` silent, `shutdown` clean, snap base empty. | dev/debug | 7.546s (isolated: 7.734s) | PASS (`<= 10.000s`) |
| `m5_lsp_component_unsaved_swapped_args_locates_both_spans` | Real `auto-lsp` + real `m4-project-check`: disk holds `GOOD`; unsaved `didChange(v2, COMP_SELECTDAY_BAD)` publishes exactly 2 `source=aace` / `code=source.type-mismatch` / `severity=1` diagnostics matching independent UTF-16 oracle `(3,42)-(3,44)` (`.d`) and `(3,46)-(3,48)` (`.s`) on `v2`; disk unchanged; `didClose` silent; snap empty. | dev/debug | 7.980s | PASS (`<= 10.000s`) |
| `m5_lsp_component_unsaved_repair_clears_diagnostics_and_preserves_disk` | Real `auto-lsp` + real `m4-project-check`: disk holds `BAD`; unsaved `didChange(v2, COMP_SELECTDAY_GOOD)` publishes `[]` on `v2`; disk still holds `BAD`; `didClose` silent; snap empty. | dev/debug | 8.001s | PASS (`<= 10.000s`) |
| `m5_lsp_component_repair_clears_prior_errors_and_refuses_late_bad_result` | Pure `admit_delivery` protocol oracle: `v2 BAD` applies 2 diagnostics at `(3,42)-(3,44)` & `(3,46)-(3,48)`, `v3 GOOD` applies explicit empty clear `[]`, and late `v2 BAD` is refused (`StaleEntry \| DocumentsChanged`). | dev/debug | 0.001s | PASS (`<= 10.000s`) |
| `m5_producer_rejects_config_mismatch_unknown_and_wrong_identity_without_materializing` | Direct real `m4-project-check check` rejects `config-mismatch` (`rules-v1`), `config-unknown` (`rules-unknown-bogus`), and wrong identity (`frontend-unknown`) with exit 2 and empty snap root; `prepare --config rules-unknown-bogus` fails with `config-unknown` and creates no output dir. | dev/debug | 0.015s | PASS (`<= 10.000s`) |
| `m5_lsp_component_bad_config_and_wrong_identity_never_publish_or_fallback` | Real `auto-lsp` + real `m4-project-check`: `config-mismatch` (`m4.tool/rejected` + `config-mismatch`), `config-unknown` (`m4.tool/rejected` + `config-unknown`), and wrong identity (`m4.config/frontend-identity-mismatch` + `recorded identity`) report via `window/showMessage`, publish zero diagnostics (no RACE fallback), preserve disk, and leave snap base empty. | dev/debug | 0.488s | PASS (`<= 10.000s`) |
| `m5_lsp_component_config_failures_preserve_prior_visible_diagnostics` | Real `auto-lsp` + real `m4-project-check`: establishes real visible `v1` swapped-arg diagnostics, then triggers real producer `config-mismatch` (`v2`), real producer `config-unknown` (`v3`), and mutated on-disk `IDENTITY` preflight mismatch (`v4`); asserts every failure reports `window/showMessage`, publishes nothing, preserves `v1` diagnostics, preserves disk, and cleans snaps on `didClose`/`shutdown`. | dev/debug | 8.022s | PASS (`<= 10.000s`) |

*(Reused legacy `m4_aace_diagnostics` idle per-case timings for reference: `m4_lsp_real_same_version_reopen_uses_new_epoch` 9.201s, `m4_lsp_real_unsaved_dependency_and_repair` 9.010s, `m4_lsp_real_utf16_crlf_emoji_range` 4.370s, `m4_lsp_injected_failures_preserve_previous_diagnostics` 4.284s, `m4_lsp_real_eof_empty_range` 2.026s, `m4_lsp_timeout_reports_and_never_publishes` 0.526s, `m4_lsp_invalid_config_reports_and_never_falls_back` 0.323s, `m4_lsp_close_and_shutdown_cancel_inflight_children_and_clean_snapshots` 0.197s, pure unloc/late <0.005s.)*

## Findings & Non-Blocking Notes

**无阻塞性发现（No blocking findings）。**

Non-blocking notes for merge (T-06) and PLAN-1462 handoff:
1. **Single-check timing budget vs single-session 3-step flow**: Because one dev/debug `M4PC/1` `rules-age-component-v1` check takes `~7.5–8.0s` (`7.734s` isolated), a single Rust test awaiting 2 or 3 sequential real checks would take `~15.5s` or `~23.2s` and violate the `<= 10.000s` new-case rule. The current suite splits the 3 real phases across 3 single-check tests plus pure protocol clear/stale coverage and real hold-last-good coverage. Once PLAN-1462 lands `M5PS/1` persistent sessions, add a single-session `initialize -> didOpen(GOOD) -> didChange(BAD) -> didChange(GOOD) -> didClose -> shutdown` real-LSP test within `<= 10.000s`.
2. **Host-load sensitivity**: Under heavy concurrent builds on the shared Spark host, `m4_aace_diagnostics` hit `PUBLISH_WAIT` (8s) / `10s` gate (Attempt 1 above), and `m5` real cases sit at `7.5–8.0s` against the `10.000s` gate (~2s headroom). T-06 merge verification should check machine occupancy and run on an idle host (recording any wait separately).
3. **Plan §9 / frontmatter status**: In the reviewed worktree, `docs/plans/292-m5-aace-lsp-component-diagnostics.md` remains at its `master@0061b4b9` revision; T-06 merge/bookkeeping should fold the work and review receipts cleanly when archiving and delivering the Plan.

## Frozen Document Delta

- **Specification delta**: None (`无 SD 项`; `docs/specs/runtime/aace-lsp-diagnostics.md` unchanged; `supersedes_spec_components: []`, `new_spec_components: []`, `touched_goals: []`).
- **Delivery docs owned by T-06 merge**: `docs/reports/plan-292.md`, `docs/design/autoui/m3-linux-runtime-and-delivery.md#m5-lsp`, `docs/plans/README.md`, and archiving `docs/plans/292-m5-aace-lsp-component-diagnostics.md` with explicit 1462 handoff (rebuild commands, C4 vs mainline dependency/tool/package matrix, single-check split note, and unverified scope).

## Pending Closeout Gates (T-06 merge)

- Verify frozen commit `a7d2748738d6d0fd10b4ca2b9853ea531a7c3469` (plus docs-only review commit) passes the full affected test union on an idle host in dev/debug profile (`-j 4`), including `m5_aace_component_diagnostics`, `m4_aace_diagnostics`, and env-unset default RACE checks.
- Land onto `auto-ui/master`, write `docs/reports/plan-292.md`, update `docs/design/autoui/m3-linux-runtime-and-delivery.md#m5-lsp` and `docs/plans/README.md`, archive PLAN-292, and clean worktree + artifacts per repository guardrails.
