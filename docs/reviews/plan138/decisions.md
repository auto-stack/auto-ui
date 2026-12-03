# PLAN-138 T-01 Decisions & Seam Verification

1. **Public widget name & built-in tag compatibility**:
   - `crates/auto-ui-compiler/schema/aura.at` registers `form`, `form_field`, `form_label`, `form_description`, `form_message`, `form_item`, `form_control`.
   - `packages/form-field/` exports `FormFieldLayout` (`pac.at` `name: "form_field"`, `package.at` `name: "form-field"`).
   - `FormFieldLayout` does not collide with any built-in schema tag; existing `form_field` / `form_label` / `form_message` tags remain untouched.

2. **Slot composition & focus anchor**:
   - `FormFieldLayout` wraps arbitrary child controls (`input`, `NumericField`, `DatePicker`, `SearchableSelect`) via `slot {}`.
   - Each field has independent `fieldId`, `formId`, `recordId`, `targetId`, `label`, `description`, `errorMessage`, `required`, and `disabled`.
   - Label, description, and error nodes carry instance-scoped IDs (`ff-${instance_token}-label`, `ff-${instance_token}-help`, `ff-${instance_token}-err`) so duplicate display labels across adjacent fields remain cleanly isolated.
   - Validation focus routing: `focusRequest` JSON `{ formId, recordId, fieldId, seq }` is deduplicated by signature/seq and only fires `ui.focus(f"[id='${.targetId}']")` + `"focusHandled"` when the field is mounted, enabled (`!disabled`), has a non-empty `errorMessage`, no config error, and matches `fieldId` / `formId` / `recordId`.

3. **Consumers & dependency closure**:
   - `packages/prompt-dialog/prompt_dialog.at` wraps its input in `FormFieldLayout` while keeping `pending`, rejection, and single-submit contracts.
   - `packages/property-inspector/property_inspector.at` wraps `string` and `integer`/`number` (`NumericField`) fields in `FormFieldLayout` (`compact: true`) while preserving revision, undo/reset, and independent field submission.
   - `packages/prompt-dialog/pac.at` and `packages/property-inspector/pac.at` keep no `dep` block (PLAN-092 D-3); consumer `pac.at` files (`examples/prompt-dialog/pac.at`, `examples/ui/027-file-manager/pac.at`, `examples/settings-inspector/pac.at`) declare `dep form_field`.
