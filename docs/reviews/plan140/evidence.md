# PLAN-140 Verification Evidence (`packages/map-view/` & `auto-weather`)

## 1. Rust Tools & VM/Codegen Gate

Command:
```powershell
$env:CARGO_TARGET_DIR="D:/autostack/plan-artifacts/shared-target"
Set-Location D:/autostack/.wt/ui-140/auto-ui
cargo test -p auto-ui-tools --test map_view_component
```

Result: **PASS (4/4 passed, 0 failed, 1.77s)**
- `v01_geojson_projection_hole_and_point_priority` — ok (hole excluded, point-over-polygon priority verified)
- `v02_invalid_replacement_empty_collection_and_recovery` — ok (invalid keeps last render + `staleLock=true`, empty clears, recovery restores selection)
- `v03_dual_map_isolation_viewport_and_stale_epoch` — ok (dual `MapView` isolation + stale epoch rejection)
- `v04_relocated_vue_codegen_and_strict_missing_dep` — ok (second-root relocation for `map-view-demo` and `map-view-narrow`, strict missing dep names `map_view`)

## 2. Product Verification Tracks (`tests/product/verify_map_view.py`)

### Track 1: Windows Native VM (`--backend native`)
- `geojson-oracle` (`examples/map-view-demo`): **pass** (`1.943s`, Beijing oracle `cx=284.36, cy=130.26`)
- `invalid-and-empty` (`examples/map-view-demo`): **pass** (`4.928s`)
- `dual-map-viewport` (`examples/map-view-demo`): **pass** (`2.358s`)
- `narrow-visual` (`examples/map-view-narrow`): **pass** (`5.264s`, `0-native-narrow-visual.png` sha256 `e001c726b008441e`)
- `autoweather-city-sync` (`auto-weather` with isolated `AUTO_WEATHER_DATA_DIR` & `AUTO_WEATHER_OFFLINE=1`): **pass** (`4.411s`, clicked `City Map`'s `Shanghai`, verified `last_id="31.23_121.47"` persisted in `settings.json`)
- `exit` (`examples/map-view-demo`): **pass** (`1.781s`, clean `Process.exit(0)`)

### Track 2: Windows Vue Playwright (`--backend vue --driver playwright`)
- `geojson-oracle`: **pass** (`2.545s`, DOM SVG `<circle>` matched Beijing oracle `<= 1.0` logic px)
- `invalid-and-empty`: **pass** (`1.473s`)
- `dual-map-viewport`: **pass** (`1.48s`)
- `narrow-visual`: **pass** (`1.488s`, zero horizontal overflow at `420x560`, `vue-narrow-visual.png` sha256 `1dbc5bb2e71c577b`)
- `exit`: **pass** (`1.527s`)
- `autoweather-city-sync` (Vue `vue-tsc` pre-existing `.get()` limitation in `auto-weather/src/front/app.at`): `auto gen` succeeded with `RUST_MIN_STACK=16777216`; `vue-tsc` fails on pre-existing `auto-weather` `.get()` calls (`DEBT-021`).

### Track 3 & 4: Unavailable Tracks
- **Windows Vue Browser MCP (`--backend vue --driver mcp`)**: **not_run** (exit code `2`, `{"status": "not_run", "reason": "missing --browser-mcp-config"}`), tracked under `DEBT-021`.
- **Linux Native VM & Linux Vue**: **not_run** (Windows host execution environment), tracked under `DEBT-021`.

## 3. Visual Inspection
- Inspected `0-native-narrow-visual.png` and `vue-narrow-visual.png`: `MapView` header, toolbar (`Zoom In`, `Zoom Out`, `Fit`, `Left`, `Right`, `Clear`), SVG vector map (`Beijing`, `Shanghai`), and feature buttons render cleanly at `420x560` with zero clipping or horizontal overflow.
