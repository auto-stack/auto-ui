# PLAN-137 T-01 Decisions & Seam Verification

1. **Public widget name & schema compatibility**:
   - Built-in `crates/auto-ui-compiler/schema/aura.at` registers `select`, `combobox`, and `autocomplete` (plus sub-elements `combobox_trigger`, `combobox_input`, etc.).
   - Official package `packages/searchable-select/` exports `SearchableSelect` (`name: "searchable_select"` in `pac.at`, `name: "searchable-select"` in `package.at`).
   - Exact name matching leaves all built-in schema tags (`combobox`, `select`, `autocomplete`) and gallery pages untouched.

2. **Focus & PLAN-138 FormField anchor seam**:
   - Trigger button exposes `triggerId` prop (defaulting to `ss-${instance_token}-trigger`) and accessible `title: .field_label`.
   - Opening the dropdown focuses the query input via `ui.focus(f"[id='${.input_id}']")`.
   - Pressing Esc (`Close(..., "escape")`) or picking an option returns focus to the trigger via `ui.focus(f"[id='${.trig_id}']")`.
   - Minimal runtime seam: `crates/auto-ui-runtime/src/ui/aura_view_builder/tags_controls.rs` (`convert_input` navigation key filter) and `crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs` now admit `"escape"` in `AbstractView::Input.navigation` without attaching `on_arrow_navigation`, so `onkeydown.escape.self.prevent` on the query input works in VM MCP as well as Vue.

3. **IME composition boundary**:
   - Vue track: `oncompositionstart: .CompStart`, `oncompositionend: .CompEnd`, and `onenter: .CommitActive(.action_epoch)` use `Input.vue`'s `v-model` + compiler's `isComposing/keyCode===229` Enter guard (from PLAN-129), plus `.composing` state guard in `SearchableSelect`.
   - Native VM track: `iced` `text_input` emits `on_input` only on IME Commit (Preedit does not emit); `CompStart`/`CompEnd` and `CommitActive` guards are also verified in `DynamicComponent` unit tests.

4. **AutoCharts isolated CSV category column adaptation**:
   - Read-only `D:\autostack\auto-charts\src\front\app.at` remains untouched.
   - `examples/searchable-select-autocharts/` isolates the CSV category column selector replacement using `SearchableSelect` while preserving CSV loading, value-column toggles, `indexKey`, and `bar-chart` rendering.
