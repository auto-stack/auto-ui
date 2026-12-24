---
plan_id: PLAN-289
plan_revision: 1
review_scope: final
verdict: PASS
reviewed_commit: b59daa2bd37d64f615492969863636bf66f384a8
prior_reviewed_commit: 072064126a5958df97a7f817c8b43b1da8f73e35
base_commit: 494d9777cae0aa989fa260c859669b4678dd9b6b
work_receipt_commit: fa2e1b8e0ced72ab461abdca6f759ab6238c3819
branch: plan-289-dev
worktree: /home/zpm/.codex/worktrees/ui-289/auto-ui
date: 2026-12-24
reviewer: PLAN-289 independent final reviewer subagent (separate session; read-only implementation audit with independent test reruns)
---

# PLAN-289 Review · M4 · LSP 接入 AACE 工程诊断

## Review History

- **Round 1 (`072064126a5958df97a7f817c8b43b1da8f73e35`, work receipt `9ce2e0af`, base `494d9777`) → `PASS`**: round-1 implementation audit, SD-01 check and independent reruns recorded below. Round-1 note: 5 s check budget left narrow headroom under shared-host load (two real cases timed out in the first loaded run; standalone rerun passed).
- **Round 2 (`b59daa2bd37d64f615492969863636bf66f384a8`, work receipt `fa2e1b8e`, direct descendant of `07206412`) → `PASS` (focused final re-review)**: repair addressed the timeout headroom and a concurrent-handler snapshot-sequence race; focused checks and SD-01 re-audit are in the Round 2 Addendum at the end of this document. Repair diff from `07206412` is 4 files (+59/−12); base remains `494d9777`.

## Verdict: PASS

Bound to implementation commit `072064126a5958df97a7f817c8b43b1da8f73e35` on `plan-289-dev` (worktree `/home/zpm/.codex/worktrees/ui-289/auto-ui`, base `494d9777cae0aa989fa260c859669b4678dd9b6b` on `auto-ui/master`; work receipt `9ce2e0af`; clean worktree before and after review). No implementation code, spec, or Plan scope was modified during review; subsequent commits are documentation-only.

## Reviewer Identity & Limits

Actual reviewer: a separately assigned final-reviewer subagent session in a fresh context, same host/worktree as work. It is **not** a second human reviewer and not a Spark/Windows hardware or IDE reviewer. It did not trust the work summary: it read the committed diff, source, tests and SD-01, then ran unit, real-process and env-unset default suites itself at the fixed commit.

Limits: Spark Linux ARM64 only; Windows/Aunix native selection, real IDE extension operation, and post-1432 event diagnostics were not tested (M8.5-C / M4 joint-freeze follow-ups, as documented). Windows-only `lsp_ace_diagnostics_971` is 0 tests on Linux. Full auto-lang group builds were not rerun; the sibling worktrees were verified read-only at the pinned commits. No `--release` or nextest run.

## Baseline, Dependencies & Inputs

- Approved semantic baseline: PLAN-289 revision 1 (§1–§7; M4 份工 §4A, UI 联合路线 §9, Design 78, `docs/guides/m4-project-check.md` at auto-lang `68a8f25d8`).
- Sibling worktrees read-only: `auto-lang` `68a8f25d8d2964b477ff3b16808a5d41f9bda2ff`, `auto-parser` `c72274ca65aeb6cad5f6ffbe3a600597f8321b4b`, `auto-web` `f5ea2536d59ec9147fb449eab28cabcbab81c5ae`, `auto-down` `c4c9e89cad5e355e86bc1f167b612e75b0823872`.
- Real tool: `/home/zpm/.codex/worktrees/ui-289/auto-lang/target/debug/examples/m4-project-check` sha256 `7ac7e32417e97a0346dee7109b2a3f5486231356abd4d1bbd8a8a5aa9f14e7b4`.
- Prepared frontend: `/home/zpm/autostack/plan-artifacts/ui-plan-289/frontend`, recorded identity `265a267636d6e39b32530e4b8870ba56e8d0f60aa6ad5497ee6cd58572185107`; file sha256 `IDENTITY` `5d9949883ae1ba350273865938b84bfebc23415bb90e54604c9be8ad51f5d79e`, `MANIFEST` `6b4b242fe4e5aeff88e37ec939a2bde6b907bfe0e73a1b83fb75057705e8f7e0`, `units.bin` `9de68224d9e06d62cef224528bad250bbd3da2722ad2b8b16763375139b3b591`.
- Config key `rules-v1`; `Cargo.lock` sha256 `9122728f83daac438b833dfc1e96a9ca0b1fbd51fce71c136b6e698ef51305a0`. Lock diff is only `blake3` added to `auto-lsp` plus `a2r-std` `chrono` removal, matching the pinned `auto-lang` lock; no version changes.
- Changed set (`494d9777..07206412`): 9 files, +5225/−24 — `crates/auto-lsp/src/m4_project.rs` (new), `backend.rs`, `diagnostics.rs`, `lib.rs`, `Cargo.toml`/`Cargo.lock`, `tests/m4_aace_diagnostics.rs` (new), `docs/specs/runtime/aace-lsp-diagnostics.md` (new), `docs/specs/README.md`. No other implementation files or cross-worktree writes.

## Independent Findings (Code Audit)

- **Selection/config**: `M4Selection::from_env`/`parse_env_selection` accepts all four required env values or nothing; partial, relative/invalid path, invalid identity/config key, missing tool/frontend files, or recorded-vs-directory identity mismatch yields `M4Selection::Invalid` or `m4.config/*` after `validate_runtime`; `initialized` and every trigger report via log + `window/showMessage`. `M4Selection::Disabled` keeps the original immediate-open/debounced-change path; `Invalid` and preflight failure never call `publish_diagnostics_for_uri` (no silent RACE/Ace fallback). Verified by source and `m4_lsp_invalid_config_reports_and_never_falls_back`.
- **Snapshot/request**: `ProjectSnapshot::from_documents` enforces absolute/announced root, direct-child plain `.at` names, 1:1 name/URI mapping with duplicate/cross-project/non-file/nested/illegal-path rejection, 1..=64 docs, 512 KiB per file, 4 MiB total, version/epoch ≥ 1, package token, entry present and first; `M4Request::encode` enforces 8 MiB body, escaping of `\\`, `\t`, `\n`, `\r`, and stable order. Unit `request_encoding_matches_m4pc1_and_escapes_free_text` and `snapshot_rejects_unsupported_paths_duplicates_and_limits` cover positives and negatives.
- **Open epoch / stale rules**: `open_document` bumps per-URI `open_epochs` high-water on every `didOpen` (including reopen after close); `didChange` keeps existing epoch; `didOpen`/`didChange`/`didClose` serialize through `m4_gate` against final admission/publication. `admit_delivery` checks cancel, complete frame/trailer/digest/exit match, request id/entry, full unique `affect` coverage, per-document version+epoch (entry mismatch `StaleEntry`, other `DocumentsChanged`), full content/URI/name/entry/package snapshot equality (same version+epoch content change still rejected), package/config/expected+actual frontend identity, and per-diagnostic range/slice/decl validity. Verified by `admission_rejects_stale_identity_changes_and_cancel`, `admission_rejects_forged_ranges_slices_files_and_bad_frames`, `m4_lsp_late_old_result_is_refused_after_new_result`, and `m4_lsp_real_same_version_reopen_uses_new_epoch` (captures `file util.at 2 2` vs `main.at 1 1`).
- **UTF-16/unloc/publication**: `byte_range_to_lsp`/`position_at` handles LF/CRLF/lone CR, HAN/non-BMP emoji UTF-16 units and legal EOF empty ranges; unit oracle and real CJK/CRLF/emoji (`(1,28)-(1,34)`) plus EOF real case verify. `aace` source, error severity, code, message slice; located publications, confirmed-empty clears, unloc-only neither fabricated nor cleared (logged with stage/code/file/reason). Failed/rejected/transport/invalid/cancel/timeout/stale/late paths publish or clear nothing.
- **Process/lifecycle/scheduler**: `execute_tool_with_timeout` creates a per-request private root, `kill_on_drop` + explicit `kill().await` reaps child on cancel/timeout/wait failure, `SnapCleanup` removes on all paths (Drop fallback); errors are named (`m4.tool/*`, `m4.snapshot/*`, `m4.transport`, `m4.payload/*`). Scheduler has one worker/one child at a time, coalesces pending to latest seq, cancels active on supersede/close/shutdown, pre-checks live snapshot before spawn and holds read gate through final admission+publication; `shutdown_m4` waits for worker exit. Unit cancel/timeout/spawn tests and integration close/shutdown/timeout cases check no live child and empty snapshot base; reviewer also observed no orphan `m4-project-check`/`auto-lsp` processes and empty snap base after runs.
- **Default path**: `Disabled` selection retains immediate `didOpen` and 150 ms debounced `didChange`; `open_epoch` was added only as a carried field to `DocumentSnapshot`, and backend mutations add only the gate/epoch bookkeeping. V-04 failures are the documented pre-existing Spark Linux assertions, not M4 regressions.

## Acceptance & Evidence Map

| AC | Status | Evidence |
|---|---|---|
| AC-01 | PASS | Real `m4-project-check` + real `auto-lsp` process: unsaved `util.at` dependency edit yields `bind.unresolved` on `nosuch` (`source=aace`), disk text unchanged, main cleared; real UTF-16/CRLF/emoji and EOF cases; invalid config reports and produces no RACE/Ace publish. |
| AC-02 | PASS | Real/receiver checks: per-URI `version` and UTF-16 range checked against independent oracle; repair `return 1` clears both affected docs; unloc-only payload never fabricates/clears; same-version reopen advances only that document's epoch (`2 2` vs `1 1`). |
| AC-03 | PASS | Injected failed/rejected/exit-mismatch/bad-header/truncated cases preserve previous visible diagnostics and publish/clear nothing; timeout/close/shutdown cancel+reap+cleanup; late old result refused; unit config/package/frontend/epoch/content/range forgery rejected. Default disabled suite rerun below keeps existing behavior. |
| AC-04 | PASS | Independent diff/source/SD-01/evidence audit above: no unresolved new warnings, no silent fallback, skipped real cases explicitly preparation-gated. |
| AC-05 | PENDING (merge) | Owned by T-06 merge: frozen-version §6 set, SD-01/README landing, roadmap/auto-lang §4A backfill, archive/cleanup. |

## Measured Checks

1. **Unit (`m4_project::tests`)** at HEAD `9ce2e0af` (implementation unchanged from `07206412`):
   `RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-lsp --lib m4_project::tests -- --nocapture`
   → **11 passed, 0 failed**, test body `0.51s`, wall `4.95s` (incremental compile). Warnings are pre-existing `semantic_tokens.rs`/`stdlib_index.rs`/unused-dependency only; none in new files.
2. **Real M4 LSP suite** with `M4_AACE_LSP=1`, `M4PC_TOOL`, `M4PC_FRONTEND`, `M4PC_IDENTITY`, `M4PC_CONFIG=rules-v1`, `--test-threads=4 --nocapture`:
   → **10 passed, 0 failed**, suite `9.26s`, wall `9.53s`. Per-case: unsaved dependency+repair `8.728s`; same-version reopen+epoch `8.564s`; injected failures `4.253s`; UTF-16 CRLF/emoji `4.167s`; EOF empty range `1.907s`; timeout `5.010s`; close/shutdown cancel+cleanup `0.195s`; invalid config `0.309s`; pure unloc/late `0.00s`. All < 10 s; snap base empty; no orphan processes; disk unchanged.
   - **Load-distinguishing rerun**: the first run, concurrent with a heavy sibling `ace-aac-frontend` nextest group (load average ≈6.8 on 20 cores), failed two real cases with `m4.tool/timeout` at the 5 s budget (`m4_lsp_real_utf16_crlf_emoji_range`, `m4_lsp_real_same_version_reopen_uses_new_epoch`; suite `12.86s`). After sibling group ended, the standalone rerun above passed 10/10. This matches the intended timeout/report/non-publish behavior and indicates limited headroom (tool check ~4.1 s vs 5 s budget under CPU contention), not a stale-publish or fallback defect.
3. **Default selection disabled** (`M4_AACE_LSP`/`M4PC_*` unset; `--no-fail-fast`):
   `RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-lsp --no-fail-fast` → `lib` 23/25 (two pre-existing Windows-path assertions `diagnostics::tests::synthetic_package_follows_the_root_directory_name` and `module_ids_are_relative_flattened_paths`; untouched logic, only `open_epoch: 1` test helper field added), `bin` 0, `integration_test` 4/4, `lsp_ace_diagnostics_971` 0 (Windows-only `cfg`), `lsp_cli_roundtrip_971` 1/2 (`p971_lsp_cli_real_binary_roundtrip` default `ace.host/unavailable`, Windows-only ACE host, same failure shape as pre-review evidence), `lsp_protocol_test` 4/4, `m4_aace_diagnostics` 10 passed `5.01s` (5 real-tool cases return early via explicit `prepared_or_skip`; 5 pure/fake cases run). Total wall `10.95s`; exit 101 only from the pre-existing failures.
4. **Hygiene**: `git diff --check 494d9777..07206412` clean; no orphan `m4-project-check`/`auto-lsp`; plan-artifacts `snap/` empty; no private `auto-lsp-m4-*`/`m4pc-*` residue. Empty `/tmp/ui-289-pure-unloc-*` dirs dated 12:14–12:19 predate this review (earlier work-session test iterations); the reviewed test cleans its `group` directory and this review's runs left no new entries. Repository-wide/package `rustfmt --check` is already non-clean at base (e.g. untouched `completion.rs`) and new files are not rustfmt-clean; formatting is not an AC-04 warning/behavior item, though merge may optionally run a style-only cleanup.

## SD-01 Audit & Frozen Document Delta

`docs/specs/runtime/aace-lsp-diagnostics.md` (new, 70 lines at `07206412`) and `docs/specs/README.md` link were checked clause-by-clause against `m4_project.rs`, `backend.rs`, the real M4PC/1 guide, and measured behavior: explicit four-env selection and named invalid state/no RACE fallback; snapshot plain-name/limit/1:1 rules; `auto-lsp-m4-<pid>-<seq>` private root cleanup; single-flight/cancel/timeout/5 s budget; full frame/exit rules; affect/version/epoch/content/package/config/frontend admission; UTF-16/EOF and unloc rules; publish/clear/no-publish rules; verified Spark Linux ARM64 scope and unverified Windows/Aunix/IDE/post-1432 gaps. No substantive discrepancy or overclaim found. Frozen delta for merge: add `docs/specs/runtime/aace-lsp-diagnostics.md` and the `docs/specs/README.md` entry as committed at `07206412` (spec commit `07206412`), with no wording changes required; merge also backfills UI roadmap §9 and auto-lang M4 §4A adoption/scope/unverified notes and preserves independent joint-freeze sign-off.

## Findings

**无阻塞性发现。** 实现与提交满足 AC-01–AC-03 与 AC-04，未发现静默回退、错误发布/误清空、孤儿进程或私有快照残留。

非阻塞观察（不改变 PASS）：
1. 5 s 检查预算与本机真实工具约 4.1 s 的耗时余量很小；共享主机重载并发时可触发具名 `m4.tool/timeout`（见上）。合并期应避免其他重构建/group 同时运行，并在冻结版本上复跑 §6 集合；该行为本身符合“超时报告且不发布/不清空”。
2. `SnapCleanup::cleanup` 在 `remove_dir_all` 非 `NotFound` 失败时将 `armed=false` 且只报告 `m4.snapshot/cleanup-failed`（不发布），不重试；这是安全失败路径，不是孤儿进程或误发布，属于后续可选加固。
3. `didClose` 在取得写门并关闭文档后才取消在途请求；发布读门内的已决结果若先于关闭完成会按顺序先发布再关闭。测试路径与门顺序一致，未观察到误发布/误清空；属并发边界说明。

## Pending Closeout Gates (T-06 merge)

- Apply frozen SD-01 + README link to `auto-ui/master`; update UI roadmap §9 and auto-lang M4 §4A adoption/scope/unverified notes; archive PLAN-289; clean worktree and `plan-artifacts/ui-plan-289` (and optional stale `/tmp/ui-289-pure-unloc-*` empty dirs).
- Re-run the frozen-version §6 applicable set (unit `m4_project::tests`, real `m4_aace_diagnostics` with fresh/exact prepared inputs, env-unset auto-lsp suite documented exclusions) without concurrent heavy load; verify AC-05 and commit/landing record. Windows/Aunix/IDE and post-1432 event samples remain M8.5-C/M4 freeze follow-ups and must not be claimed as verified.

## Round 2 Addendum · Focused Final Re-Review (Repair `b59daa2b`)

**Verdict: PASS** (`review_scope: final`, focused re-review). Bound to repair commit `b59daa2bd37d64f615492969863636bf66f384a8` (direct descendant of reviewed `07206412`; work receipt `fa2e1b8e0ced72ab461abdca6f759ab6238c3819`; base `494d9777cae0aa989fa260c859669b4678dd9b6b`; branch `plan-289-dev`). Reviewer remains the separately assigned final-reviewer subagent session (not a second human/Spark reviewer); implementation and spec were read-only during this review, and review docs/Plan receipt are committed separately docs-only.

### Repair Scope Audited (`07206412..b59daa2b`; docs `e0482268..fa2e1b8e`)

- `crates/auto-lsp/src/m4_project.rs` (+50/−4 net): default check budget changed from 5 s to `DEFAULT_CHECK_TIMEOUT = 15s`; added optional `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS` (`1..=30000`, default `15000`; empty/non-digit/0/>30000/non-UTF-8 become named `m4.config/invalid-*`, never a fallback). `M4Config.timeout` is parsed in `parse_env_selection` and used by `execute_tool`; `execute_tool_with_timeout` remains explicit for negative tests. SD-01 and module docs updated; `backend.rs` timeout error uses `config.timeout` instead of the removed `CHECK_TIMEOUT`; default RACE path still uses its original 5 s budget.
- `crates/auto-lsp/src/backend.rs` (+5/−2): `schedule_m4_check` reserves `m4_seq` before `snapshot_documents`/`world_root`/`ProjectSnapshot::from_documents`, so a concurrently scheduled handler cannot give an older snapshot a newer sequence and overwrite a newer pending job; worker pre-spawn and delivery snapshot checks remain intact. Request ids remain in-process monotonic unique.
- `crates/auto-lsp/tests/m4_aace_diagnostics.rs` (+7/−4): timeout negative case sets `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS=500` and waits up to 3 s for `m4.tool/timeout`; real positive cases run with the default 15 s (env unset). Test case elapsed gates remain `<10s`.
- `docs/specs/runtime/aace-lsp-diagnostics.md` (+3/−1): env table adds optional timeout row (`1..=30000`, default `15000`); lifecycle paragraph replaces "existing 5 s budget" with default 15 s rationale (real Spark check ≈4.1 s, shared-host headroom), override bounds, and short-budget negative test. `docs/specs/README.md` link unchanged.

### Focused Checks at `b59daa2b` (HEAD `fa2e1b8e` is docs-only)

- `RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-lsp --lib m4_project::tests -- --nocapture` → **11 passed, 0 failed**, test body `0.51s`, wall `0.82s`; no new warnings in new/changed files (pre-existing `auto-lsp` warnings only).
- Real suite with fresh prepared frontend `/home/zpm/autostack/plan-artifacts/ui-plan-289/merge-frontend` (identity `265a267636d6e39b32530e4b8870ba56e8d0f60aa6ad5497ee6cd58572185107`; `IDENTITY`/`MANIFEST`/`units.bin` sha256 `5d994988…`/`6b4b242f…`/`9de68224…`, identical to `frontend`), same tool sha256 `7ac7e324…`, `M4PC_CONFIG=rules-v1`, default timeout env unset, `--test-threads=4 --nocapture` → **10 passed, 0 failed**, suite `9.03s`, wall `9.31s`. Per-case: timeout negative `515ms` (500 ms override), close/shutdown `197ms`, invalid config `311ms`, EOF `1937ms`, injected failures `4192ms`, UTF-16 CRLF/emoji `4286ms`, same-version reopen `8548ms`, unsaved dependency+repair `8718ms`; pure unloc/late `~0`. All <10 s. No orphan `m4-project-check`/`auto-lsp` processes; `snap/` empty; no `/tmp/auto-lsp-m4-*` or `m4pc-*` residue; workspace disk unchanged by the real cases. This run completed while a sibling `lang-1442` nextest job was active (load ≈5.3 on 20 cores), with no 5 s timeout under the new 15 s budget.
- Targeted env-bound probe with the built `target/debug/auto-lsp` initialize handshake (valid tool/frontend/identity/config): `TIMEOUT_MS=0` and `30001` each produce `window/showMessage` `m4.config/invalid-timeout: ... must be in 1..=30000 ms` (no publish/fallback); `30000` is accepted with no config error.
- `git diff --check 07206412..b59daa2b` exit 0; worktree clean before review edits; Plan remains at `docs/plans/289-m4-aace-lsp-project-diagnostics.md`.

### Round 2 Findings / Residual Notes

**无阻塞性发现。** The repair resolves the round-1 load-headroom note and closes the stale-sequence overwrite window without weakening cancel/stale/failure non-publication or cleanup.

Non-blocking notes:
1. Timeout error text formats `config.timeout.as_secs_f64()` as `{:.0}s`; sub-second overrides (e.g. 500 ms) report `exceeded 0s` while the stable code is `m4.tool/timeout` (default 15 s reports `15s`). Cosmetic log wording; optional follow-up to format milliseconds/fractional seconds.
2. Plan §5 item 3 still says "核 `backend.rs` 现有 5 秒超时"; SD-01 and the §9 repair receipt record the superseding 15 s default/override. Merge/plan owner should reconcile that sentence's wording in the closeout record; it does not change AC-01–AC-04 behavior.
3. No dedicated unit test exercises invalid `TIMEOUT_MS` values; bounds were verified by code audit plus the targeted real-server initialize probe above. Real cases still assert `<10s` wall gates; extreme shared-host contention can exceed those test harness gates even though the 15 s check budget no longer times out — merge gate should avoid concurrent heavy groups or record the environment.
4. Round-1 non-blocking observations (snapshot cleanup no retry on removal failure, snapshot umask, close-gate publication ordering) are unchanged and not affected by this repair.

### Round 2 SD-01 & Delta

SD-01 at `b59daa2b` matches actual behavior: optional timeout key `1..=30000` default `15000`; lifecycle default 15 s rationale and short-budget negative test; no other contract clause changed. Frozen delta for merge remains `docs/specs/runtime/aace-lsp-diagnostics.md` + `docs/specs/README.md` link at `b59daa2b` (superseding the round-1 5 s wording). AC-01–AC-03 remain PASS (unchanged behavior revalidated), AC-04 PASS for this focused round, AC-05 pending T-06 merge. Pending merge gates are unchanged from the Round 1 list, plus merging `b59daa2b` as the frozen repaired revision and re-running the §6 set on it.
