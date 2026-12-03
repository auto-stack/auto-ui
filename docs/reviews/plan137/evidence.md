# PLAN-137 Evidence Summary

## 1. Rust Tools Gate

- Command: `cargo test -p auto-ui-tools --test searchable_select_component` (isolated `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-137/target`)
- Result: **5/5 passed** (`v01_duplicate_labels_skip_disabled_clear_and_reject`, `v02_esc_empty_match_and_ime_guard`, `v03_two_instances_same_rev_stale_epoch_and_config_errors`, `v04_autocharts_isolated_category_mapping_compiles_and_updates`, `v05_relocation_codegen_strict_missing_dep_and_combobox_compat`).

## 2. Four-Track Product Gate (`tests/product/verify_searchable_select.py`)

### Windows Native VM (`--backend native`, AutoUI MCP)
| Case | Status | Wall-clock (s) | Notes / Screenshot sha256 (16 hex) |
| --- | --- | --- | --- |
| `duplicate-select` | pass | 4.962 | Chinese duplicate labels `col-a`/`col-b`, skip disabled, clear once |
| `keyboard-ime` | pass | 4.148 | Empty match, close & reset, filter by detail, select |
| `instances-stale-errors` | pass | 2.919 | Empty/duplicate ID named errors, restore, reorder, 2-instance isolation |
| `autocharts-csv` | pass | 3.825 | Isolated AutoCharts CSV `region` -> `quarter`, `chartLabels=Q1,Q2,Q3`, value col toggle |
| `visual-light` | pass | 3.193 | `0a2dcf5f3e4c1a6d` (420x560 narrow light) |
| `visual-dark` | pass | 3.071 | `f4c09c17089c6c3f` (420x560 narrow dark) |
| `exit` | pass | 3.742 | Clean `Process.exit(0)`, port & window reclaimed |
| `reopen` | pass | 3.580 | Fresh session reopen & selection |

### Windows Vue Playwright (`--backend vue --driver playwright`, Chromium `156.0.8078.4`)
| Case | Status | Wall-clock (s) | Notes / Screenshot sha256 (16 hex) |
| --- | --- | --- | --- |
| `duplicate-select` | pass | 1.511 | `col-a`, `ArrowDown` skips disabled -> `col-b`, clear once |
| `keyboard-ime` | pass | 1.555 | Real DOM `CompositionEvent` + Enter zero-commit guard + Esc focus return to `demo-primary-trigger` |
| `instances-stale-errors` | pass | 1.462 | Named config errors, restore, reorder, 2-instance isolation |
| `autocharts-csv` | pass | 1.154 | Isolated AutoCharts CSV `region` -> `quarter`, `chartLabels=Q1,Q2,Q3`, value col toggle |
| `visual-light` | pass | 1.022 | `ca0ba1584b11c0e9` (420x560 narrow light) |
| `visual-dark` | pass | 1.249 | `09891780aeb203ad` (420x560 narrow dark) |
| `exit` | pass | 1.083 | Clean session & HTTP server port cleanup |
| `reopen` | pass | 1.082 | Fresh session reopen & selection |

### Other Tracks
- **Windows Vue Browser MCP** (`--backend vue --driver mcp`): `not_run` (exit 2: `missing --browser-mcp-config`, no browser MCP provider configured).
- **Linux Native VM**: `not_run` (no Linux GUI runner configured in this environment).
- **Linux Vue**: `not_run` (no Linux runner configured in this environment).
