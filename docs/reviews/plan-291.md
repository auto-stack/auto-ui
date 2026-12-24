---
plan_id: PLAN-291
plan_revision: 2
review_scope: final
verdict: PASS
reviewed_commit: 787351bc82c92d586e6e1836ade4c3e7308d8761
prior_reviewed_commit: 89529c6679cce316f5cccc53a113536328a3c1f7
base_commit: 808a8d9b567470bd0d69d35457dfec4553ac6667
work_receipt_commit: cc16b87786b1c564ef18954333320045a5346f1d
branch: plan-291-dev
worktree: /home/zpm/.codex/worktrees/ui-291/auto-ui
date: 2026-12-24
reviewer: PLAN-291 independent final reviewer subagent (separate fresh context; read-only implementation audit with independent reruns and own counterexample probes; Round 2 is a focused re-review of the F-01 repair)
---

# PLAN-291 Review · M4 · AutoUI 组件编译接入 AACE 受检事件实参

## Verdict: PASS (Round 2, focused re-review of the F-01 repair)

Round 1 (`89529c66`, receipt `519d0d7c`) → `NEEDS_FIX` with one finding (F-01, Medium, AC-01/AC-02); all other contract areas verified — see the Round 1 body below. Round 2 binds to repair commit `787351bc82c92d586e6e1836ade4c3e7308d8761` (direct descendant of review commit `fcba2ad7`; work receipt `cc16b877`, docs-only §9) and closes F-01 with independent replays and new blind-spot counterexamples; no other contract area changed. Round 1 note: the finding was narrow and the fix local, exactly as anticipated.

## Round 2 Addendum · Focused Re-Review (Repair `787351bc`)

**Verdict: PASS** (`review_scope: final`, focused). Reviewer identity unchanged (separate subagent context, not a second human); implementation read-only; probe test target created for the re-review was removed afterwards; tree clean before and after. Machine idle at entry (occupancy checked); debug builds, `RUSTC_WRAPPER=""`, `--offline --locked` throughout.

### Repair Scope Audited (`fcba2ad7..787351bc`; receipt `787351bc..cc16b877` docs-only)

- `crates/auto-ui-compiler/src/ui_gen/rust.rs` (+23/−3 net): new `is_single_str_literal(s)` — len ≥ 2, starts/ends with `"`, scans the interior with escape-aware skipping (`\` skips 2 bytes) and rejects any inner unescaped `"`. The no-bindings `String` branch now reads `("String", s) if is_single_str_literal(s) => Ok(format!("{s}.to_string()"))`; everything else falls to the existing `_ => unrepresentable("not a literal of the payload type")` arm, which carries the argument's author range. Traced by hand: `"a\"b"` (escaped quote) true, `"a\\"` (escaped backslash) true, `""` true, `"a" + "b"` false at the inner quote, `"a\"` (unterminated) false via the exact end-position equality.
- `crates/auto-ui-tools/tests/m4_aace_component_event_arguments.rs` (+48): permanent `v03_reject_compound_string_argument` — mutates `.Direct("x", 1)` into `.Direct("a" + "b", 1)`, asserts the generation is refused with `m4.event/unrepresentable` at the argument's exact author bytes, nothing published, previous output untouched, producer exit **0** (refusal is the UI's), ≤10 s gate. This is the pre-fix red control for F-01 (the work receipt records the red run).
- No other files; SD-01 needs no edit (its 失败即拒绝 bullet already covers 复合表达式; the repaired behavior now matches it exactly).

### F-01 Closure (independent replay of the reviewer's own inputs)

| Input (from Round 1 scratch `plan-artifacts/ui-plan-291/review/f01/`) | Result at `787351bc` |
|---|---|
| `widget-str-concat.at` (`.Touch("a" + "b")`) | Refused `[emit/m4.event/unrepresentable] at bytes 209..218` ("not a literal of the payload type"); producer exit 0; nothing published; previous output untouched |
| `widget-str-concat-3chain.at` (`.Touch("a" + "b" + "c")`) | Refused at bytes 209..224, same code/stage; producer exit 0 |
| Literal sibling (`.Pick("d", 1)`) | Still emits `CalendarMsg::Pick("d".to_string(), 1)` |

### New Blind-Spot Counterexamples (this round's own probes; temporary target, deleted)

| Input | Expected | Observed |
|---|---|---|
| Escaped-quote literal `"a\"b"` | Emit a correct single literal | Emitted `"a\"b".to_string()`; compiled and ran; state received `a"b` |
| Literal containing `+` (`"a+b"`), parens/commas (`"a(b,c)"`) | Emit | Both emitted as literals; run received `a+b`, `a(b,c)` |
| Empty string `""` | Emit | `"".to_string()`; state received empty |
| Non-ASCII literal `"你好"` | Emit | Emitted; state received `你好` |
| Trailing escaped backslash `"a\\"` | Emit | Emitted; state received `a\` (one backslash) |
| Parenthesized compound `("a" + "b")` | Refusal, never uncompilable text | `parse_ui` refuses the argument form itself (pre-existing parser gate; never reaches producer or emitter) |
| Method call on a literal `"abc".trimmed()` | Refusal | Producer `typecheck/type.unresolved` at bytes 162..177 (exit 2) |
| Adjacent literals `"a" "b"` | Refusal | Producer `domain/source.age.component-event` at bytes 162..169 ("declares 1 payload slot(s), got 2") |

Every class either emits a correct single literal (verified by real compile+run, exit 0, exact values) or is refused with a source range (UI or producer) — no text that fails to compile reached any output. Six producer checks in the probe run; all under the same pinned tool/Gen1/identity.

### Measured Checks (Round 2)

Preparation: reused the Round 2 harness rlib (same scratch dir); occupancy checks idle. Timings (isolated `--exact --test-threads=1`, full wall incl. setup/cleanup):

| Case | Wall | Result |
|---|---|---|
| `v03_reject_compound_string_argument` (new) | 5.565 s | PASS (≤10 s gate; corroborates the receipt's 5.518–5.573 s ×3) |
| `v02_checked_arguments_compile_and_run` | 5.762 s | PASS |
| `v01_source_identity_binds_every_send` | 5.795 s | PASS |

Suites at `787351bc`: opt-in `m4_aace_component_event_arguments` **10 passed / 0 failed** (9.54 s wall); env-unset **10 passed in 0.08 s** with exactly **9 SKIP lines** + the default-path control; `auto-ui-compiler --lib` **1228 passed / 2 ignored** (1.04 s); `plan284_native_bindings` **5/5** (0.05 s); `auto-ui-dialect --lib` **89/89**; `auto-ui-tools --lib m4_checked_events` **2/2**. Warnings: no warning located in the repair's changed lines of `rust.rs` (line-range method as in Round 1; `is_single_str_literal` is warning-free).

### F-01 Closure Row

| Finding | Violated invariant | Applicable paths | Fix and permanent case | Current result / remaining gap |
|---|---|---|---|---|
| F-01 (Medium, AC-01/02) | Unrepresentable arg must be refused with author range; output must compile | Checked-path no-bindings `String` leaf (view closures and handler sends share it) | `is_single_str_literal` gate + `v03_reject_compound_string_argument` | Closed at `787351bc`: compound refused at author range (2-chain, 3-chain, paren/method/adjacent forms), literals incl. escapes/empty/non-ASCII emit and run; gap none |

Non-blocking Round 1 observations 1–5 (payload-type oracle, cache-hit identity re-check, handler-parameter forwarding boundary, per-check state dir removal, `publication=failed` semantics) are unchanged by this repair and remain recorded as limits/observations, not defects.

### Round 2 Verdict Basis

AC-01 PASS, AC-02 PASS (F-01 closed), AC-03 PASS (re-run: compiler lib, plan284, env-unset control), AC-04 PASS (this focused re-review: repair diff audited, own replays and blind-spot probes, timings, warnings), AC-05 PENDING (T-06 merge on frozen `787351bc`: §6 set, SD-01 publication, roadmap backfill, archive, cleanup). The §6 re-run set named for merge: opt-in 10-case suite, env-unset default, `auto-ui-compiler --lib`, `plan284_native_bindings` — all re-run green here on the frozen commit.

## Round 1 (history, bound to `89529c66`)

**Verdict at Round 1: NEEDS_FIX.** Bound to implementation commit `89529c6679cce316f5cccc53a113536328a3c1f7` on `plan-291-dev` (worktree `/home/zpm/.codex/worktrees/ui-291/auto-ui`, base `808a8d9b567470bd0d69d35457dfec4553ac6667` on `auto-ui/master`; work receipt `519d0d7ca275ee37833e0487612853ea2fc41c3c`, docs-only; clean worktree before and after review; probe files created for review were removed). One reproducible finding (F-01, Medium, AC-01/AC-02) blocked final pass; everything else in the acceptance contract verified, including all new-case timing gates, the fail-closed machinery, the default path, identity binding, and the SD-01 document.

## Reviewer Identity & Limits

Actual reviewer: a separately assigned final-reviewer subagent session in a fresh context, same host/worktree as the implementation. It is **not** a second human reviewer and not a Spark/Windows hardware reviewer. It did not trust the §9 receipt: it read the committed diff (18 files, +3075/−39), the new modules and tests, SD-01, and the producer guide, then re-ran the opt-in suite, timed all nine cases individually, ran the default-path and regression suites itself, and built **its own** counterexample probes (temporary test target, deleted afterwards) rather than replaying only the test's samples.

Limits: Spark Linux ARM64 only; Windows/Aunix not covered (M8.5-C, as documented). The headless harness stands in for the iced runtime surface (no real window); its two mirrored contracts were verified against `auto-ui-runtime/src/ui/view.rs` (`on_click` calls the closure at view-build time, view.rs:2156) and the desktop projector's write-then-dispatch input contract (`native_projector.rs:1232-1234`, `1245-1247`). View-level conditional nodes cannot compile+run in the harness (`View::Empty` missing from the stand-in) — binding for those was verified at generation level only. A fresh baseline warning build was not made (see Measured Checks §6 for the line-range method used instead). The full tools-lib baseline failure diff was not rerun; failure-set identity is corroborated by failure content and isolation reruns, with the receipt's baseline comparison reused as labeled evidence.

## Baseline, Dependencies & Inputs

- Approved semantic baseline: PLAN-291 revision 2 (§1–§9; M4 份工 §4A, UI 联合路线 §9, Design 78, producer guide `docs/guides/m4-checked-events.md` at `aace-dev@80670887db`).
- `git status --short` empty at entry and before verdict; branch `plan-291-dev`; `808a8d9b` is an ancestor of `89529c66`, which is an ancestor of docs-only `519d0d7c` (diff `89529c66..519d0d7c` touches only `docs/plans/291-…md` + `docs/plans/README.md`).
- Changed set (`808a8d9b..89529c66`): exactly the 18 files of the receipt — `auto-ui-dialect` (`ViewEvent.src` + `#[serde(default)]`, set in `grammar/view.rs::parse_event_value` from `cx.cur_pos().pos`; `None` at all six synthesized sites: `ast.rs` with-handler, `helpers.rs` modal-close, `widget.rs` ×4 mint sites), `aura/types.rs`+`aura/extract.rs` (`AuraEvent.src`), `a2ui/import.rs`+`export.rs` (`src: None`), `ui_gen/checked_events.rs` (new, 805), `ui_gen/rust.rs` (+640/−39), `ui_gen/mod.rs`, `auto-ui-tools` `m4_checked_events.rs` (new, 368), `tests/m4_aace_component_event_arguments.rs` (new, 971), `tests/m4_aace_component_event_arguments/harness/lib.rs` (new, 250), `scripts/m4_prepare_event_harness.sh`, `Cargo.lock` (+2 edges: `a2r-std → chrono`, `wry → sha2 0.10.9`; zero version changes — both edges are sibling-lock sync, not new dependencies of this Plan's code), SD-01 section in `docs/specs/runtime/native-codegen-semantics.md`.
- Sibling read-only worktrees verified clean at the pinned commits: `auto-lang` `86254dedd7` (mainline `auto_ape`), `auto-parser` `c72274ca6`, `auto-web` `f5ea2536d`, `auto-down` `c4c9e89ca` — all under `/home/zpm/.codex/worktrees/ui-291/`.
- Producer tree `/home/zpm/.codex/worktrees/ui-291-producer/auto-lang` detached `aace-dev@80670887db` (clean), tool `target/debug/examples/m4-checked-events`, Gen1 `/home/zpm/autostack/plan-artifacts/ui-plan-291/gen1`, identity `identity.json` = `{compiler 7a07eaf4…50dd5, package 7582693d…f364764, checker m4ce-event/1}` — matches §9.
- Machine occupancy: checked at entry and before each stage (`ps` for cargo/rustc/prepare-gen1/m4-checked-events) — idle throughout; no waits needed.

## Acceptance & Evidence Map

| AC | Status | Evidence |
|---|---|---|
| AC-01 | PASS (verified) | Real producer + real rustc + real run: `v02_checked_arguments_compile_and_run` re-ran green (5.829 s isolated). 7 argument-carrying sends (5 view: `event-binding`/`event-call`/`child-event`, 2 handler `direct-message`) each bound at its own author range; receipts equal producer kind/msg/range/arg-types; generated component compiled (rustc 186 ms) and ran (exit 0): branch-selected `SelectDay("no"/"yes", 7)`, named input carried `2024-02-02`, final state `selected=local` (shadowing), `idx=5` (last loop cell), `hits=6`, `dispatched 6`. Evaluation probes measured by this reviewer: one view build = `1=4,2=3,1002=1` (flag=false) / `1001=1` (flag=true); click/change evaluate nothing; handler sends `1=3,2=3`. |
| AC-02 | PARTIAL — F-01 | Producer rejections end generation with code/stage/author range and exit 2, publish nothing, keep previous output byte-identical (re-ran all five `v03_reject_*` cases green, 1.062–3.939 s each). Host refusals verified: wrong source, removed binding, swapped arg text (`v01`), missing/refusing producer (`v03_missing…`), `$event` on a button (`m4.event/unrepresentable`, own probe P9), `onmousemove` explicit args (`m4.event/unchecked-send` via the `convert_param_value_access` guard, own probe P8), arithmetic `1 + 2`, non-literal index `nums[1 + 1]`, comparison condition, handler-parameter forwarding (all refused with author range, own probes). **F-01**: one producer-accepted class — compound string expressions — is emitted as a "literal" and generates non-compiling Rust instead of a sourced refusal. |
| AC-03 | PASS (verified) | Default path byte-behavior kept: `default_path_without_opt_in_keeps_the_legacy_emission` is a real control (asserts the legacy artifacts `Touch("".to_string())`, `__at_idx(&(nums), (0) as i64).clone()`, `cell.clone()` loop emission ARE present when unchecked). `rewrite_if_event_arg`'s only caller remains `convert_param_value_access` (rust.rs:13711), which on the checked path returns at the guard before it. `enable_checked_events` has zero production callers. Regression suites re-ran green (below). |
| AC-04 | PARTIAL — this review | Independent re-check done: identity binding, failure counterexamples, default path, change boundary, warnings, documents — all verified except the F-01 counterexample above, which is exactly the AC-04-mandated class "producer accepts but UI cannot represent". No unhandled warnings, no silent fallback, no unexplained skips found besides F-01. |
| AC-05 | PENDING (merge) | Owned by T-06: frozen-version §6 set, SD-01 publication, roadmap backfill, archive, cleanup — after the F-01 repair. |

## Measured Checks (this session; Spark Linux ARM64, `RUSTC_WRAPPER=""`, `--offline --locked`)

Preparation: harness script re-run into the review scratch dir `…/ui-plan-291/review/harness` — **0.074 s**, writes `libauto_ui_runtime.rlib` (247554 bytes). Cargo artifacts were reused from the work session's target dir (disclosed; rebuild at test start was a 0.35 s no-op freshness check). Occupancy checks recorded idle at entry; no resource-wait time.

1. **Opt-in suite** (all four `M4CE_*` + `M4_AACE_EVENTS=1` + `M4_EVENTS_HARNESS`, `--nocapture --test-threads=4`): **9 passed / 0 failed**, suite 8.75 s, wall 9.155 s.
2. **Per-case isolated** (`--exact <case> --test-threads=1`; full wall time incl. setup and cleanup, exit 0 each — the new-case ≤10 s gate):

   | New case ID | Measured wall | Result |
   |---|---|---|
   | `v02_checked_arguments_compile_and_run` | 5.829 s | PASS |
   | `v01_source_identity_binds_every_send` | 5.808 s | PASS |
   | `v03_reject_swapped_argument_types` | 3.939 s | PASS |
   | `v03_reject_wrong_argument_count` | 3.769 s | PASS |
   | `v03_reject_unknown_name` | 2.714 s | PASS |
   | `v03_reject_unknown_message` | 2.684 s | PASS |
   | `v03_reject_view_loop_variable_with_author_range` | 1.062 s | PASS |
   | `default_path_without_opt_in_keeps_the_legacy_emission` | 0.083 s | PASS |
   | `v03_missing_or_refusing_producer_fails_without_fallback` | 0.007 s | PASS |

   All ≤ 10 s, matching the receipt's numbers within noise. The nine cases were also run under load in parallel without timeout.
3. **Default path (env unset)**: 9 passed in 0.07 s; exactly **8 `SKIP` lines** + the default-path control — matches §6.
4. **Daily tests do not build**: verified by reading the reachable call path — `setup()`/`configured()` fail (named error/panic) when the tool, Gen1, identity, or rlib is missing; test bodies invoke only the prepared producer binary and `rustc` on the generated component (the Plan's explicit integration lane) plus `blake3` hashing in-process. No cargo/rustc build of prerequisites inside any test body, including the cache-miss path (`run_check` never compiles).
5. **Regression re-runs**: `auto-ui-compiler --lib` **1228 passed / 2 ignored** (1.05 s; incl. `test_inline_lambda_event_rust_codegen`, `test_codegen_rejects_unknown_prop_and_event`, `p060_named_input_dispatch_stages_text_for_input_handler`); `auto-ui-dialect --lib` **89/89** (0.01 s); `plan284_native_bindings` **5/5** (0.05 s); `auto-ui-tools --lib m4_checked_events` **2/2**; compiler-lib `checked_events` unit filter **6/6** (`from_response` identity matrix ×12 mismatches + rejection passthrough + `bind` counterexamples).
6. **Shared-structure consumer** `auto-ui-tools --features linux-x11 --lib`: two full parallel runs → 268 passed/16 failed/4 ignored and 269/15/4 (10.80 s / 10.79 s). The two extra failures are exactly the receipt's documented parallel flakies (`vue::tests::test_incremental_parse_failure_semantics`, `rust_ui::tests::native_backend_build_publishes_its_image_and_rejects_stale_success`) — both **pass in isolation** (0.31 s / 0.26 s, re-ran by this reviewer). The stable failing set (13) is delivery/path-closure/code-editor/plan064/display-reader cases, all in areas untouched by this diff; none touches `m4_*` or event emission. The receipt's baseline-vs-head comparison (13 identical on `808a8d9b`) is reused as labeled evidence, not re-executed.
7. **Warnings (AC-04)**: HEAD `cargo check` of the three changed crates captured; every warning located in a changed file (13 in `ui_gen/rust.rs`, 2 in `aura/extract.rs`: unused imports/variables/doc comments, unreachable pattern, never-constructed variant, unnecessary parens) was mapped against the diff's new-line hunk ranges — **all sit on unchanged lines**; both new source files (`checked_events.rs`, `m4_checked_events.rs`) produce **zero warnings**; `view.rs`/`ast.rs`/`helpers.rs`/`widget.rs`/`types.rs`/`a2ui/*` zero. No new warnings in changed files (confirmed by line-range method; a fresh base build was not made). Note: the work's own `warn-before.txt` capture in plan-artifacts is empty, so it is not usable evidence; this review's capture replaces it.
8. **Producer identity replay** (§2 corroboration): `m4-checked-events-consumer replay` of `component-selectday` with the pinned tool/Gen1/identity → exit 0 in 5.098 s, event `status=ok`, `publication=failed` (direct-message sample) — matches §2/§10.

Session phases (wall time, this reviewer): baseline/dependency verification + diff/source/document reading (discovery) ≈ 35 min; preparation (harness rlib + occupancy checks) < 1 s + 2 s; product test execution (items 1–6, 8 + unit filters) ≈ 2.5 min total; counterexample probes (temporary target build ≈ 90 s once, then 25.5 s / 12.9 s / 2.8 s / 9.4 s runs) ≈ 4 min; cleanup (probe file and probe scratch removal, tree-clean verification) < 5 s. Probe timings are review instrumentation, not Plan-added test cases; the ≤10 s gate applies to the nine Plan cases in item 2, all green.

## Independent Counterexamples (own probes; temporary test target, deleted after review)

| # | Input | Expected | Observed | Class |
|---|---|---|---|---|
| P1 | Two identical-text sends `.Touch("same")` in one view | Each `AuraEvent` binds its own range; both emitted; both dispatch | 2 receipts at (155,169)/(215,229), distinct ranges, correct args; compiled and ran, exit 0 | Correct emission |
| P2 | Non-ASCII (`你好`, `选择`) and special chars (`a,b(c){d}`) in args, before later sends | Byte-exact binding; verbatim runtime values | Ranges exactly equal `str::find` byte offsets; args split correctly; compiled and ran: `selected` received `a,b(c){d}你好` / `选择` / `z`, `idx=3` — verbatim | Correct emission (byte-vs-char attack fails to shift) |
| P3 | Same widget source with CRLF endings | Byte-exact binding | Bound at (164,178) = exact `find()` offset on the CRLF bytes | Correct emission |
| P4 | Event on deeply nested view node and inside a view-level `if` | Bind own ranges | Both bound (233,247)/(353,368); compile+run not possible in harness (`View::Empty` missing in stand-in — harness limit) | Correct binding |
| P5a | Producer-accepted arithmetic `1 + 2` (int slot) | Refusal with author range | `m4.event/unrepresentable` at bytes 213..218 "not an integer literal"; generation fails | Correct refusal |
| P5b | Producer-accepted str concat `"a" + "b"` | Refusal with author range | **Generation returns Ok; emits `CalendarMsg::Touch("a" + "b".to_string())`; rustc E0369 — component does not compile** | **F-01, defect** |
| P5b2 | `"a" + "b" + "c"` | Refusal | Same shape emitted; E0369 | F-01 |
| P5c | Non-literal index `nums[1 + 1]`; also handler-parameter forward `.Pick(s, …)` | Refusal | `m4.event/unrepresentable` "a non-literal index" at 320..331; `s` binds to `parameter` → refused (`checked_binding_expr` has no representation for `parameter`) | Correct refusal |
| P5d | Method call `.Touch(.selected.trimmed())` | Refusal | Producer rejects `typecheck/type.unresolved` at author range (exit 2) | Correct refusal |
| P6 | Comparison condition `if .idx > 3 {…}` + single-bool-name control | Refusal / control accepted | Refused `m4.event/unrepresentable` "the condition is not a single bound name" at 189..227; control accepted | Correct refusal + control |
| P7 | Multi-widget file, both widgets generated from the same file source | Each binds only its own sends | One→(150,163), Two→(421,434); both generations Ok, receipts disjoint | Correct emission |
| P8 | `mouse-area` `onmousemove` with explicit args in a checked generation | Refused as unchecked, never string-emitted | 2 × `m4.event/unchecked-send` recorded by the `convert_param_value_access` guard; generation fails | Correct refusal (fail-closed at the real bypass site) |
| P9 | `$event` on a button click (non-input variant) | Refusal | `m4.event/unrepresentable` "`$event` is only carried by input and textarea events" at author range | Correct refusal |

## Findings

### F-01 · Compound string expression emitted as a string literal; generated component does not compile — Medium, AC-01/AC-02 (existing requirement failure)

- **Violated rule**: Plan §5.3 ("无法表示时返回有来源的错误，拒绝以默认值猜测或退回旧解释"), §5.4 (生成失败不得发布半成品), SD-01 失败即拒绝 bullet (which itself lists 运算 among refused shapes). AC-01 requires the generated component to compile; AC-02 requires sourced refusal for unrepresentable input.
- **Baseline**: `89529c6679cce316f5cccc53a113536328a3c1f7`, clean tree, real producer at `aace-dev@80670887db` + Gen1 + identity as pinned above.
- **Replay**: durable inputs at `/home/zpm/autostack/plan-artifacts/ui-plan-291/review/f01/` (`widget-str-concat.at`, `widget-str-concat-3chain.at`, `observed.txt`): widget with `msg Touch(str)`, `button (onclick: .Touch("a" + "b"))`; run the opt-in generation (`enable_checked_events` + real producer; producer returns `status=ok`, arg kind `expression`, ty `str`, bindings `[]`, slice `"a" + "b"`).
- **Expected**: generation refused with `m4.event/unrepresentable` and author range — same as the sibling classes `1 + 2` (P5a), `nums[1 + 1]` (P5c), comparison condition (P6), which this commit refuses correctly.
- **Observed**: `generate_rust` returns **Ok**; the emitted view line is `…on_click(|_| CalendarMsg::Touch("a" + "b".to_string()))`; `rustc` fails with **E0369** (`cannot add … &str …`; rustc's own suggestion confirms the operand types). The 3-literal chain `"a" + "b" + "c"` produces the same non-compiling shape. A build step that publishes the generation would write uncompilable code (the failure surfaces only at the downstream compile).
- **Root cause**: `crates/auto-ui-compiler/src/ui_gen/rust.rs:26543` — the no-bindings `String` branch `("String", s) if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 => Ok(format!("{s}.to_string()"))` treats any quote-delimited slice as a literal; compound expressions that happen to start and end with `"` are misclassified. The producer accepts such expressions (str + chains are in its profile), so the class is reachable.
- **Severity**: Medium — fail-loud downstream (compile error, never a wrong value at runtime), opt-in path only, no production caller today, narrow input class; but a direct AC-01/AC-02 violation on the checked path and inside the AC-04-mandated counterexample class.
- **Minimal follow-up**: in that branch, accept only a slice that is exactly one string literal (e.g. a single quoted literal with no unquoted top-level content, or reuse the dialect's literal check) and otherwise return `unrepresentable("not a string literal")`; keep the author range. Add a permanent V-03-style case for a producer-accepted compound str expression; re-run `v02`, the F-01 replay, and the §6 set afterwards. SD-01 needs no wording change for this fix (its 失败即拒绝 bullet already covers 复合表达式; optionally enumerate 字符串拼接 explicitly).

### Non-blocking observations (no verdict change)

1. The UI-side `m4.event/payload-type` guard (`checked_render_args`) has no distinguishing test — it is only reachable when the producer's slot types and the UI's `message_variants` disagree; the producer's own typecheck is the primary gate and both derive from the same source. Defensive code without a red control; acceptable, but record it as such (verification contract: oracle sensitivity not established).
2. `M4CheckedEvents::check` cache-hit path returns the cached report **before** re-checking `expected.identity != self.identity` and the file byte-length echo (m4_checked_events.rs:251-259). Reachable only if one client instance is reused with two different `CheckedEventInput.identity` values for identical (component, source); the cached report is still the genuine producer result for those exact bytes and `bind()` still validates all text. Test-only scenario today; tighten when a production caller appears.
3. Handler-body sends that forward the handler's own parameters (e.g. `.Remove(id)` inside `.Delete(id) -> {…}`) are refused: the producer binds them with target kind `parameter`, and `checked_binding_expr` accepts only `global-var`/`local-let` (probe P5c first arg). Fail-closed with author range — a supported-profile boundary like the view-loop-variable one; the Plan's §5/§6 sample set does not include it, so it is a limit to record, not a defect. The default path still emits these (string inference), so adoption narrows this shape until a representation exists.
4. The client removes each check's state directory on drop (`scopeguard`), so the producer's cross-generation persistent state (`stale/stale-generation`, `result.json` retention) never accumulates across UI checks; generation identity is enforced per-request via the echo and snapshot checks instead. Consistent with the Plan's per-generation model; noted so the producer's state-recovery features are not assumed in use.
5. Producer-side `publication` remains `failed` for direct-message component samples (§2/§10, re-observed in the replay) — event facts stay readable; correctly not treated as a UI failure.

## SD-01 Audit & Frozen Document Delta

`docs/specs/runtime/native-codegen-semantics.md` SD-01 section (12 lines) was checked clause-by-clause against the code and measured behavior: explicit `enable_checked_events` opt-in and byte-identical default path; source identity chain (`ViewEvent.src` → `AuraEvent.src`, `Call.pos` closing paren for handler sends, byte-range + slice equality with `sends[]`/`args[]`, `m4.event/source-identity` codes); `from_response` echo rules (request_id/component/generation/files/identity, `rejected` passthrough with code/stage/range, `failed`/`stale` refusal) plus the client's blake3 snapshot recompute; per-argument emission rules (`global-var` → `self.X`, `local-let` → local name with shadowing, author-order field/index steps, str ownership `.to_string()`/`.clone()`, by-reference loop deref, `m4.event/payload-type`); conditional emission (single bound bool name, selected branch only, Rust left-to-right once, `eval_probe`); named-input `$event` (input/textarea only, runtime injection via `store_input_text` → dispatch → `last_input_text()`, typed constant, refusal elsewhere); failure-is-refusal (unchecked-send, unrepresentable classes, producer refusal, no partial output/overwrite/fallback, view-loop `bind.unresolved` boundary). All verified against actual behavior — except that the 失败即拒绝 bullet's "运算" refusal has the F-01 gap for the string-concat subclass; the fix above restores the documented contract without needing an SD-01 edit.

Frozen delta for merge: the SD-01 section as committed at `89529c66` (optionally adding 字符串拼接 to the enumerated unrepresentable shapes after the repair). Merge also backfills UI roadmap §9 and auto-lang M4 §4A adoption/scope/unverified notes and preserves independent joint-freeze sign-off (1454).

## Plan r2 Accuracy

§2 (开工核对, producer/GUID/replay identity), §4 (real extraction path `parse_event_value`; `Call.pos` closing-paren; lock +2 edges zero version changes), §6 (env contract, 8-skip/1-run default behavior, fail on missing producer/rlib), §9 receipts and numbers — all re-verified by this review: timings match within noise (§9 5.816/5.834/3.954/… vs this run's 5.829/5.808/3.939/…), probe counts match (`1=4,2=3`, branch probes, `1=3,2=3`), state/dispatch assertions match, suites match (1228/2, 89, 5/5, 2/2), producer replay 5.067→5.098 s. Two accuracy notes: (a) the shared-structure consumer counts vary run-to-run with the documented flakies (receipt 270/14/4; this review 268/16 and 269/15 — same stable set, flakies pass isolated); (b) the work's `warn-before.txt` artifact is empty and must not be cited as baseline-warning evidence (this review's line-range capture replaces it). No overstatement found that changes the contract.

## Limits (stated explicitly, not findings)

- The harness stands in for the iced runtime surface (no real window, no rendering); its two contracts mirror `view.rs::on_click` and the projector's write-then-dispatch input path (both verified in source). View-level conditional nodes cannot compile+run in the harness (`View::Empty` absent) — binding verified at generation level only.
- View-level `for` loop variables are refused by the producer (`bind.unresolved`) — known joint boundary, kept as a producer-side item (1454).
- Closure-slot `$event` refusal and handler-body statements (e.g. `let cell = …`) remain out of the checked scope, as documented.
- Handler-parameter forwarding inside handler-body sends is refused (observation 3) — newly recorded boundary.
- Windows/Aunix not covered; M4 joint sign-off (1454) pending; no `--release`/nextest run; debug/test profile only.
- Unverified by fresh execution: baseline-side warnings build and baseline-side tools-lib failure diff (methods stated above; receipt's baseline comparison reused as labeled evidence).

## Round 1 Pending Closeout Gates (superseded — see the Round 2 gate list in the Addendum)

- ~~Repair F-01 on `plan-291-dev` (work stage), re-run the affected cases (`v02`, F-01 replay, new permanent compound-str case) and the §6 set on the frozen repaired commit; record the closure row in §9 with the prior replay linked.~~ Done in `787351bc` / `cc16b877`; closed by the Round 2 Addendum above.
- Remaining (T-06 merge on frozen `787351bc`): apply frozen SD-01 (the spec file already exists on master's set; README unchanged this round) to `auto-ui/master`; update UI roadmap §9 and auto-lang M4 §4A adoption/scope/unverified notes; archive PLAN-291; clean worktree and `plan-artifacts/ui-plan-291`; verify AC-05 and commit the landing record. Windows/Aunix and M4 joint-freeze items must not be claimed as verified.
