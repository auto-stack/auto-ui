# Report: PLAN-284 — M3.5 Spark A2R 多 Store、实例身份与值绑定

- **Status**: `archived` (merged onto `auto-ui` `master`)
- **Base / Commits**:
  - Base: `96173124` (`auto-ui` `master`)
  - Implementation: `f407129c5631da474cd7bb910b4fa44d6cf5d2b5` (`+1239 / -169`, 3 files)
  - Review fixes (`B-01`, `B-02`): `ae8c17182a24035b0a8d50abbd9c0843f7265c44` (`+97 / -1`, 2 files)
  - Review receipt & spec deltas (`SD-01`, `SD-02`): `61d296ddd1dbd4845c05e13efbd37f555e6895e1` (fast-forward merged onto `master`)
- **Review receipt**: [plan-284.md](../reviews/plan-284.md) (`verdict: pass` on `ae8c1718`)
- **Spec deltas applied**:
  - `SD-01`: [component-and-store-instances.md](../specs/runtime/component-and-store-instances.md) (§12)
  - `SD-02`: [native-codegen-semantics.md](../specs/runtime/native-codegen-semantics.md) (UI-284 subsection)

## Delivered Scope

- `crates/auto-ui-compiler/src/ui_gen/rust.rs`:
  - Multi-store isolation/propagation/reset (`WIDGET_STORES`, `clear_project_caches`, `child_store_sync_pairs`, `ensure_child_store_aliases`, `state_snapshot()` multi-store iteration, alias-scoped `store_field_rust_type_in`).
  - Call-site `key:` instance identity (`component_keeps_key_prop`, `"key"` strip at all 4 sites, `ChildCallSite.key_expr`, `__new_uninit`/`__init_after_sync`/`__sync_keyed_children`, generation guard `if __msg_gen == self.__gen_<field>`, keyed `view()`).
  - Value/event-arg/index coercions (`rewrite_if_event_arg`, checkbox `Expr::Index`/`Expr::Dot` bounds-safe `json::truthy`, `to_lower`/`to_upper`/`to_str`, `e.t_rows.len()` in conditions, String-keyed `Expr::Index`, nested `Value` loop vars, `is_null` on `Value`, `rhs_is_bool_call`, literal `View::select` style wrap).
- `crates/auto-ui-tools/src/rust_ui.rs`: `WIDGET_STORES` collection, `clear_project_caches()` at 3 project entrypoints, storeless multi-store fix (`if stores.len() == 1`).
- `crates/auto-ui-tools/tests/plan284_native_bindings.rs`: 5 tests covering V-01 (including B-01/B-02 scoped field typing, same-store sharing, unknown alias non-fallback), V-02, V-03, and UI-283/UI-179 callback regressions.

## Real-App Offline Check Progression (`t01-baseline` → `r3-check`)

| App | `emitter` | `source_sha256` | `t01` errors | `r1` | `r2` | `r3` | Notes |
|---|---|---|---|---|---|---|---|
| `config` | `rust-ui` | `c1f39e59e69b` | 325 | 291 | 246 | **201** | **-124 errors**; E0609 38→0, E0599 29→0, E0618 16→0, E0605 8→0, E0308 21→2, E0277 9→1, E0061 20→14, E0425 184→184 (181 `__auto_wait_*`) |
| `explorer` | `rust-ui` | `6c265a883c51` | 161 | 161 | 156 | **155** | Checkbox `item.sel`, `d_name[i]["contains"]`, `fenc["sub"]`, and `Value.iter()` 5→1 cleared |
| `launcher` | `rust-ui` | `4ecf2e7b1366` | 0 | 0 | 0 | **0** | `autonix-launcher` linked (53 warnings, no regression) |

## V-04 Verification Results & Timings

- `auto-ui-compiler --lib`: **1207 passed; 0 failed; 2 ignored** (`1.26s`).
- `plan271_spark_a2r_package`: **4 passed; 0 failed** (`0.17s`).
- `plan283_native_controls`: **5 passed; 0 failed** (`0.15s`).
- `plan284_native_bindings`: **5 passed; 0 failed** (`0.05s`).
- `auto-ui-tools --features linux-x11 --lib` (on `f407129c`): **266 passed; 10 failed; 4 ignored** (`13.15s`) — 7 exact subset of `plan-282.md` 11 baseline items + 3 parallel-race tests (`managed_vm_ports_join_the_assignment_check`, `delivery_foreign_sibling_dirs_preserved`, `test_incremental_parse_failure_semantics`), all passing **3/3** on isolated replay (`15.99s`). 4 baseline failures now pass.

## Handoff to UI-285

- Consume post-284 `auto-ui` `master` (`61d296dd`+) together with post-1413 `auto-lang` `master` (`73ed430ba`+).
- Remaining Config items (201 errors): 181 `__auto_wait_*`, 3 `List<SysDiskItem>`, 14 `TableCell`/`ApplyEntry`/`Apply` multi-arg `on_change` (`E0061`), `term_lines` (`Vec<Value>→Vec<String>`), `expanded.iter_mut()` (`&mut Value == String`), `first["id"]` (`i32→String`).
- Remaining Explorer items (155 errors): `fs`/`file` (addressed by `auto-lang` `73ed430ba`), `__auto_wait_*`, `image.thumb`, `process.*`, `FpDownloadProgress` discovery, and parallel-array / `Value` arithmetic coercions.
- Non-blocking follow-ups noted in [plan-284.md](../reviews/plan-284.md): lazy conditional-branch keyed child init, broader `rewrite_if_event_arg` syntax coverage, dynamic `View::select` style, and `ensure_child_store_aliases` per-widget scoping.
