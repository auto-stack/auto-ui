---
plan_id: PLAN-283
status: delivered
implementation_commit: 3067026fb4ab793b1ca006d94eb29f277df3ef79
review_commit: 43ae4d4322ed470f09585002eee43ae0168342ab
base_commit: dc3ad6f1
date: 2026-12-20
---

# PLAN-283 Delivery Report · M3.5 Spark A2R 控件属性与键盘事件

## Summary

`PLAN-283` landed on `auto-ui` `master` via fast-forward merge from `codex/ui-283` (`3067026f` implementation, `43ae4d43` review & `SD-01` spec delta). All `PLAN-027` control and keyboard explicit rejection gates reported by `PLAN-282` for Explorer (`17`) and Config (`12`) are now **0**, Explorer's `self.self` E0609 in `checkbox` is fixed, and Launcher continues to emit, check, and link cleanly with zero regression.

## Delivered Changes

1. **`crates/auto-ui-compiler/src/ui_gen/vocab.rs`**: added `title` (`Str`) and `disabled` (`Bool`) to `view_prop_vocab("button")`.
2. **`crates/auto-ui-compiler/src/ui_gen/rust.rs`**:
   - Routed `input ("type": "checkbox")` to the `View::Checkbox` branch, accepting `onclick`/`onClick`/`on_click`/`onchange`/`onChange`, and fixed `Expr::Dot(Ident("." | "self"), field)` → `self.<field>` (eliminating `self.self["paste_conflict_apply_all"]` E0609 in Explorer).
   - Collected static and dynamic (`for`/`if`) `<option>` children for `<select>` when static `options: [...]` is absent, and emitted `.selected_value(...)` for `value:`.
   - Lowered `div (text: ...)` to a leading `View::text(...)` child while keeping bare `col (text: ...)` rejected by `PLAN-027`.
   - Added strict `normalize_col_keydown_key` + `wrap_col_focus_keys` (`View::FocusTarget`) for `col`/`div` `onkeydown.*` (8 Explorer navigation keys + modifiers), keeping `onfrobnicate` and illegal key names rejected by `PLAN-027` and preserving `terminal` shortcuts.
3. **`crates/auto-ui-runtime/src/ui/view.rs`**: added `ViewBuilder::disabled`, `ViewBuilder::title` (reusing `\u{EE03}` tooltip marker), and `View::selected_value`.
4. **`crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs` & `devtools.rs`**: guarded button right-click `mouse_area` and `extract_handler_from_view` with `!disabled`.
5. **`crates/auto-ui-runtime/src/ui/iced/focus_target.rs`**: added `PageUp`/`PageDown` and `scoped_key_binding_name(key, modifiers)`; enabled left-click focus acquisition when `!key_bindings.is_empty()`; ran child `update` first and skipped scoped dispatch if `shell.is_event_captured()`.
6. **`crates/auto-ui-tools/tests/plan283_native_controls.rs`**: 5 pure in-memory tests covering `AC-01`, `AC-02`, terminal shortcuts, and 5 `PLAN-027` negative controls.
7. **`docs/specs/runtime/native-codegen-semantics.md`**: deposited `SD-01` current contract.

## Frozen V-03 App Results (`3067026f` / `43ae4d43`, `--package-target spark-arm64-dev --emitter auto`)

| App | Baseline Errors (`PLAN-027`) | Frozen V-03 Errors (`PLAN-027`) | `self.self` E0609 | Build |
|---|---|---|---|---|
| **Explorer** (`auto-explorer`) | 195 (`17`) | **161 (`0`)** | 1 → **0** | Pending UI-284 / PLAN-1413 / UI-285 |
| **Config** (`auto-os-config/auto`) | 333 (`12`) | **325 (`0`)** | 0 → **0** | Pending UI-284 / PLAN-1413 / UI-285 |
| **Launcher** (`auto-launcher`) | 0 (`0`) | **0 (`0`)** | 0 → **0** | **`build rc=0` (`autonix-launcher`, 38.66s, 53 warnings)** |

## Test Results

- `cargo test --locked --offline -p auto-ui-compiler --lib`: **1207 passed, 0 failed, 2 ignored** (`1.09s`)
- `cargo test --locked --offline -p auto-ui-runtime --lib -- focus_target extract_handler_tests`: **6 passed, 0 failed** (`0.00s`)
- `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan271_spark_a2r_package`: **4 passed, 0 failed** (`0.16s`)
- `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan283_native_controls`: **5 passed, 0 failed** (`0.14s`)

## Remaining Follow-Ups & Handoffs

- Minor non-blocking follow-up from review (`docs/reviews/plan-283.md`): align `tab`/`delete`/`backspace` between `normalize_col_keydown_key` (`rust.rs`) and `scoped_key_name` (`focus_target.rs`).
- Remaining Config dynamic `Value` typing/indexing & multi-store errors (`Toggle`/`MsToggle`, `e.ms_checked[oi]`, `r[c["name"]]`, `.key` E0609) are handed off to **UI-284**.
- Remaining `fs`/`File`/`Env`/`json`/`http` backend errors belong to **PLAN-1413** and **UI-285**.
