# PLAN-138 Evidence Summary

## 1. Rust Tools Gate

- Command: `cargo test -p auto-ui-tools --test form_field_component` (`CARGO_TARGET_DIR=D:/autostack/plan-artifacts/shared-target`)
- Result: **4/4 passed** (8.34s): `v01_same_label_fields_keep_independent_help_and_errors`, `v02_focus_routing_positive_and_negative_controls`, `v03_v04_consumers_and_composite_demo_compile_both_tracks`, `v05_relocation_codegen_strict_missing_dep_and_builtin_compat`.

## 2. Four-Track Product Gate (`tests/product/verify_form_field.py`)

### Windows Native VM (`--backend native`, AutoUI MCP)
| Case | Status | Wall-clock (s) | Notes / Screenshot sha256 (16 hex) |
| --- | --- | --- | --- |
| `same-label-fields` | pass | 2.742 | Same label "名称" on A/B, independent help & error, edit A |
| `validation-focus` | pass | 3.221 | Submit focuses B once; wrong recordId, dup seq, disabled B ignored; retry succeeds |
| `prompt-dialog-consumer` | pass | 3.242 | Migrated `PromptDialog` renders label, required `*`, description, cancel |
| `property-inspector-consumer` | pass | 6.312 | Migrated `PropertyInspector` in `settings-inspector` |
| `composite-controls` | pass | 3.926 | `NumericField` increment + `SearchableSelect` (`cat-1`) inside `FormFieldLayout` |
| `visual-light` | pass | 2.541 | `13616644cae39a81` (420x560 narrow light) |
| `visual-dark` | pass | 2.749 | `e0d0bd44f665c6ec` (420x560 narrow dark) |
| `exit` | pass | 3.013 | Clean `Process.exit(0)`, port & window reclaimed |
| `reopen` | pass | 2.828 | Fresh session reopen & edit |

### Windows Vue Playwright (`--backend vue --driver playwright`, Chromium `156.0.8078.4`)
| Case | Status | Wall-clock (s) | Notes / Screenshot sha256 (16 hex) |
| --- | --- | --- | --- |
| `same-label-fields` | pass | 1.944 | Independent help & error, edit A |
| `validation-focus` | pass | 1.666 | `document.activeElement.id` verified on `ff-input-b`, `ff-input-a`, and negative controls |
| `prompt-dialog-consumer` | pass | 1.391 | Migrated `PromptDialog` open, label/description, cancel |
| `property-inspector-consumer` | pass | 1.051 | Migrated `PropertyInspector` in `settings-inspector` |
| `composite-controls` | pass | 1.091 | `NumericField` increment + `SearchableSelect` (`cat-1`) inside `FormFieldLayout` |
| `visual-light` | pass | 0.970 | `68dc7c785e020a3e` (420x560 narrow light) |
| `visual-dark` | pass | 1.221 | `d518b53efb287d56` (420x560 narrow dark) |
| `exit` | pass | 1.036 | Clean session & HTTP port cleanup |
| `reopen` | pass | 1.040 | Fresh session reopen & edit |

### Other Tracks
- **Windows Vue Browser MCP** (`--backend vue --driver mcp`): `not_run` (exit 2: `missing --browser-mcp-config`).
- **Linux Native VM**: `not_run` (no Linux GUI runner configured).
- **Linux Vue**: `not_run` (no Linux runner configured).
