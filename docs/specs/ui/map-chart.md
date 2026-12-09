# MapChart (`packages/map-chart/`)

Canonical package specification for the official `@auto/map-chart` offline GeoJSON + CSV choropleth widget delivered by PLAN-152 (SD-02).

## Package Layout

- `packages/map-chart/pac.at`: `name: "map_chart"`, `version: "0.1.0"`, `scene: "ui"`, `render: "vue"`, `title: "MapChart"` (package descriptors omit `dep` blocks; consumer apps declare `dep chart_widgets`, `dep map_view`, and `dep map_chart` in their own `pac.at`, while `map_chart.at` imports `use { package: map_view from "../map-view" }` and `use { package: chart_widgets from "../chart-widgets" }`).
- `packages/map-chart/package.at`: `name: "map-chart"`, `version: "0.1.0"`, `namespace: "auto"`.
- Exports:
  - `MapChart` (`map_chart.at`) — Composed offline choropleth chart widget (`MapView` 0.2.0 + `chart_widgets.color_scale`), exporting `MapRegionRow` and `MapLegendBin`.

## Props & Events

- **Inputs**: `instanceId`, `geojson`, `keysText: List<str>`, `rowsText: List`, `idKey`, `valueKey`, `breaksText: List<str>`, `colors: List<str>`, `unit`, `missingLabel` (default `"缺测"`), `missingColor` (default `"#e2e8f0"`), `centerLon`, `centerLat`, `zoom`, `selectedId`, `datasetRevision`, `title`, `emptyLabel`.
- **Outbound event**: `"regionSelectionRequested"(str)` with revision-stamped `"<feature_id>@<datasetRevision>"` (or `"@<datasetRevision>"` when cleared).

## Contract Rules

1. **Exact string ID matching**: Matches GeoJSON Feature string `id` against trimmed CSV `idKey` string values with exact case and leading-zero preservation (`"01" != "1"`).
2. **Discrete color scale & missing-vs-zero separation**: Reuses `chart_widgets.color_scale` (`[b_i, b_{i+1})` half-open intervals, closed last bin `[b_{k-1}, b_k]`, monotonic break validation). Legal `"0"` evaluates into `[0, 10)` fill (`#dbeafe`), while missing/unmatched rows or `""` / `"NA"` / `"-"` tokens render with `missingColor`, dashed polygon outline (`4 2`), `"—"` in list buttons, and `缺测 (无匹配记录)` readout.
3. **Unknown ID diagnostic & strict rejection**: CSV region IDs absent from GeoJSON remain counted and reported in `unknownIdCount` / `unknownSummary` (`未知 CSV 区域 ID: N 条 (...)`). Duplicate CSV region IDs, invalid numeric cells (`color_scale_bin == -2`), invalid color scales, missing columns, or invalid GeoJSON set `paramError = true`, `staleLock = true`, preserve the last valid geometry/fills/legend/revision (`activeRevision`), and ignore new selection actions until valid data restores.
4. **Bidirectional revision-gated selection & keyboard parity**: Map feature selection (`OnMapSelReq`), region list buttons (`RegionSelectionRequested`), `Up`/`Left`/`Down`/`Right`/`Enter`/`Escape` keyboard controls inside a `tabindex="0"` container, and external `selectedId` updates share a single `activeRevision`-gated path. Selection outlines (`#0f172a`, `stroke-width="3"`) never overwrite polygon statistical fill colors.
5. **Dual-instance isolation & responsive narrow layout**: Independent `instanceId` and button labels (`清除选择(<instanceId>)`), stacked legend + list panels cleanly inside `420x560` viewports without horizontal overflow.

## Consumers & Verification

- `examples/map-chart-demo/` — dual-instance choropleth showcase (`01`/`1`/`B`/`C`, donut hole, MultiPolygon, CSV swap, stale lock recovery, toggle empty).
- `examples/map-chart-narrow/` — `420x560` narrow-viewport light/dark showcase.
- `auto-charts` (`vendor/{chart-widgets,map-view,map-chart}`, `src/front/app.at`) — offline `"Map"` tab with local `POST /api/v1/map/geojson` loader.
- Gates: `crates/auto-ui-tools/tests/map_chart_package.rs` (`v01..v03`), `tests/product/verify_chart_widgets.py` (`map-chart-selection`, `map-chart-reopen-negative`, `map-chart-narrow`), `auto-charts/tests/basic/probe_map.py`.
