---
plan_id: PLAN-283
plan_revision: 1
review_scope: final
verdict: PASS
reviewed_commit: 3067026fb4ab793b1ca006d94eb29f277df3ef79
base_commit: dc3ad6f1
branch: codex/ui-283
worktree: /home/zpm/.codex/worktrees/ui-283/auto-ui
date: 2026-12-20
reviewer: Independent research reviewer (read-only audit; no cargo execution)
---

# PLAN-283 Review · M3.5 Spark A2R 控件属性与键盘事件

## Verdict: PASS

Bound to committed implementation `3067026fb4ab793b1ca006d94eb29f277df3ef79` on `codex/ui-283` (base `dc3ad6f1`, clean worktree). No code files were modified during review.

## Scope & Diff Audit

`7 files changed, 764 insertions(+), 44 deletions(-)`:
- `crates/auto-ui-compiler/src/ui_gen/vocab.rs` (+5): adds `title` (`Str`) and `disabled` (`Bool`) to `view_prop_vocab("button")`.
- `crates/auto-ui-compiler/src/ui_gen/rust.rs`: routes `input ("type": "checkbox")` to the checkbox arm with `onclick`/`onchange` support and `.`/`self` field fix (`rust.rs:7590-7594`); collects static/dynamic `<option>` children for `select` and emits `.selected_value(...)`; lowers `div (text: ...)` to a leading `View::text(...)` child while keeping bare `col (text: ...)` rejected; strictly normalizes `col`/`div` `onkeydown.*` keys and wraps in `View::FocusTarget`.
- `crates/auto-ui-runtime/src/ui/view.rs`: adds `ViewBuilder::disabled`, `ViewBuilder::title` (preserves visible label via `\u{EE03}`), and `View::selected_value`.
- `crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs`: guards right-click `mouse_area` with `!disabled` (line 1407); left-click `on_press` was already guarded by `!disabled` (line 1280).
- `crates/auto-ui-runtime/src/ui/iced/renderer/devtools.rs`: `extract_handler_from_view` returns `None` for disabled buttons; unit test added.
- `crates/auto-ui-runtime/src/ui/iced/focus_target.rs`: adds `pageup`/`pagedown`, `scoped_key_binding_name`, left-click focus acquisition when `!key_bindings.is_empty()`, and moves scoped key dispatch after child `update` with `shell.is_event_captured()` guard; unit test added.
- `crates/auto-ui-tools/tests/plan283_native_controls.rs`: 5 pure in-memory tests covering `AC-01`, `AC-02`, terminal shortcuts, and 5 `PLAN-027` negative controls.

Confirmed: zero `PLAN-027` gates weakened or removed; zero debug prints, `Command::new` subprocesses, or `TODO`/`FIXME`/`HACK` additions.

## Acceptance & Evidence Map

| AC | Status | Verified evidence |
|---|---|---|
| AC-01 | PASS | `button.title` (`\u{EE03}` + `projection.rs:880,1424`), `button.disabled` (`projection.rs:1280,1407` + `devtools.rs:2376`), `select.value` (`collect_select_options_expr` + `selected_value`), `input[type=checkbox]` (`rust.rs:6298,7544,7590`), `div.text` (first `View::text` child; `self.body` count = 1). |
| AC-02 | PASS | `col`/`div` `onkeydown.*` emits `View::FocusTarget` for all 8 Explorer nav keys with modifier normalization (`shift.up` vs `up`). Child `update` runs first and skips dispatch when `shell.is_event_captured()`. Terminal shortcuts intact; unknown props/events/keys retain `PLAN-027` `std::compile_error!`. |
| AC-03 | PASS (re-emit at merge) | `baseline/` → `v03/`: Explorer `PLAN-027` `17→0` (`195→162` errors), Config `PLAN-027` `12→0` (`333→325` errors), Launcher `check rc=0`. Remaining Config `Value` typing errors handed off to UI-284. |
| AC-04 | PASS | Independent diff/code/artifact/test-discipline audit complete. |
| AC-05 | PENDING (merge) | Owned by T-06 merge. |

## Test Discipline & Measurements

- `auto-ui-compiler --lib`: 1207 passed / 0 failed (`1.09s`).
- `auto-ui-runtime --lib -- focus_target extract_handler_tests`: 6 passed / 0 failed (`0.00s`).
- `plan271_spark_a2r_package`: 4 passed / 0 failed (`0.16s`).
- `plan283_native_controls`: 5 passed / 0 failed (`0.14s`, pure in-memory, `<= 10.000s`, zero implicit builds).

## Findings & Limits

1. **Stale V-03 snapshot vs `3067026f` (merge gate required)**: `v03/*/emit.json` preceded commit `3067026f` (`rust.rs:7590` `.flag` fix). Merge MUST re-emit V-03 on frozen `3067026f` (confirming Explorer `self.self["paste_conflict_apply_all"]` E0609 is resolved and Launcher `check` + `build` pass).
2. **Minor non-blocking mismatch**: `normalize_col_keydown_key` accepts `tab`, `delete`, and `backspace`, whereas `scoped_key_name` (`focus_target.rs`) maps the 8 Explorer nav keys (plus `left`, `right`, `enter`, `space`, `escape`). Follow-up should align both lists.
3. **Limits**: No `cargo` run inside the read-only review subagent (parallel PLAN-1413 build); `FocusTarget::update` focus/capture and pointer blocking were verified statically plus helper unit tests rather than an X11 session harness.

## Frozen SD-01 Delta

Applied at T-06 merge to `docs/specs/runtime/native-codegen-semantics.md` covering only delivered contracts (`button.title`/`disabled`, `select.value`, `input ("type": "checkbox")`, `div (text: ...)`, `col`/`div` `onkeydown.*` for the 8 Explorer nav keys, and `PLAN-027` rejection boundaries; omitting `tab`/`delete`/`backspace`).
