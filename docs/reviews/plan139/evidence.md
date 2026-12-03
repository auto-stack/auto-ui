# PLAN-139 Verification Evidence (`packages/chart-widgets/`)

## 1. Rust Tools & VM/Codegen Gate

Command:
```powershell
$env:CARGO_TARGET_DIR="D:/autostack/plan-artifacts/shared-target"
Set-Location D:/autostack/.wt/ui-139/auto-ui
cargo test -p auto-ui-tools --test chart_widgets_package
```

Result: **PASS (5/5 passed, 0 failed, 39.86s)**
- `v01_shared_chart_frame_and_four_charts_mount` — ok
- `v02_signed_domain_and_bar_geometry_baseline` — ok
- `v03_legend_toggle_and_hover_interactions` — ok
- `v04_relocated_vue_codegen_and_strict_missing_dep` — ok (including relocated second-root codegen for `chart-widgets-demo`, `chart-widgets-narrow`, `chart-widgets-autocharts`, and migrated `024-charts`, plus strict missing-dep error naming `chart_widgets`)
- `v05_stale_action_epoch_rejected_and_dual_chart_isolation` — ok (dual `BarChart` instances with `action_epoch`, stale `ToggleGuarded` ignored, cross-instance isolation verified)

## 2. Product Verification Tracks (`tests/product/verify_chart_widgets.py`)

### Track 1: Windows Native VM (`--backend native`)
- `four-charts` (`examples/chart-widgets-demo`): **pass** (`6.222s`)
- `signed-baseline-oracle` (`examples/chart-widgets-demo`): **pass** (`2.05s`, Python oracle `vmin=-18.0, vmax=88.0, step=50.0, y0=219.25`)
- `migrated-024-charts` (`examples/ui/024-charts`): **pass** (`2.202s`)
- `autocharts-consumer` (`examples/chart-widgets-autocharts`): **pass** (`4.823s`)
- `narrow-visual` (`examples/chart-widgets-narrow`, re-run post final layout edit): **pass** (`3.833s`, `0-native-narrow-visual.png` sha256 `d6b741314d3dd866`)
- `exit` (`examples/chart-widgets-demo`): **pass** (`2.013s`, clean `Process.exit(0)`)

### Track 2: Windows Vue Playwright (`--backend vue --driver playwright`)
- `four-charts`: **pass** (`1.498s`)
- `signed-baseline-oracle`: **pass** (DOM SVG `<line>` baseline matched Python oracle `y0=219.25` within `<= 1.0` logic px)
- `migrated-024-charts`: **pass** (`1.5s`)
- `autocharts-consumer`: **pass** (`1.484s`)
- `narrow-visual`: **pass** (`1.933s`, zero horizontal overflow at `420x560`, `vue-narrow-visual.png` sha256 `e9f5e57078918e2a`)
- `exit`: **pass** (`1.502s`)

### Track 3 & 4: Unavailable Tracks
- **Windows Vue Browser MCP (`--backend vue --driver mcp`)**: **not_run** (exit code `2`, `{"status": "not_run", "reason": "missing --browser-mcp-config"}`), tracked under `DEBT-020`.
- **Linux Native VM & Linux Vue**: **not_run** (Windows host execution environment), tracked under `DEBT-020`.

## 3. Visual Inspection
- Inspected `0-native-narrow-visual.png` and `vue-narrow-visual.png`: `ChartFrame` card header (`Narrow Viewport`, `420x560`), legend (`A`, `B`), bars (`Q1`–`Q3`), axes, and buttons (`Bar`, `Line`, `Exit`) render cleanly with zero clipping or overlap.
