# MapView (`packages/map-view/`)

Canonical package specification for the official `@auto/map-view` offline GeoJSON vector map widget delivered by PLAN-140 and extended to v0.2.0 in PLAN-152.

## Package Layout

- `packages/map-view/pac.at`: `name: "map_view"`, `version: "0.2.0"`, `scene: "ui"`, `render: "vue"`, `title: "MapView"` (no `dep` block inside the package descriptor).
- `packages/map-view/package.at`: `name: "map-view"`, `version: "0.2.0"`, `namespace: "auto"`.
- Exports:
  - `MapView` (`map_view.at`) — Controlled offline GeoJSON vector map widget (`viewBox="0 0 560 320"`).
  - `map_geom` (`map_geom.at`) — Pure GeoJSON RFC 7946 validation (`mv_validate_geojson`), WGS84 equirectangular projection, controlled fill lookup & path builders (`mv_lookup_poly_style`, `mv_build_poly_paths`, `mv_build_point_markers`, `mv_poly_styles_summary`), hole-aware point-in-polygon hit-testing, and point-over-polygon priority.

## Contract Rules

1. **Offline GeoJSON RFC 7946 input**: Supports 2D WGS84 `[lon, lat]` `FeatureCollection` containing `Point`, `Polygon` (outer ring + optional hole rings), and `MultiPolygon`. Enforces `lon ∈ [-180, 180]`, `lat ∈ [-85, 85]`, closed polygon rings (`len >= 4`), non-empty unique string feature `id`, and budget `<= 200` features / `<= 4000` vertices. Zero external network or tile requests.
2. **Invalid replacement & empty collection**:
   - Valid empty `FeatureCollection` clears features and renders `emptyLabel`.
   - Invalid GeoJSON replacement retains the last valid rendered geometry, displays a named error banner, and sets `staleLock = true` (disabling selection until valid GeoJSON restores normal operation).
3. **Controlled viewport & events**: Application owns `centerLon`, `centerLat`, `zoom`, `selectedId`, `datasetId`, `datasetRevision`, and `baseRevision`. `MapView` emits `"viewRequested"(str)` and `"selectionRequested"(str)` JSON payloads carrying `instanceId`, `datasetId`, `datasetRevision`, `baseRevision`, `seq`, and `reason`. Both `watch` (reactive Checked AV & Vue prop sync) and `.Sync` keep child state synchronized when parent props update.
4. **Optional controlled polygon fills (v0.2.0, PLAN-152 SD-01)**:
   - Optional `polyFillsJson: str = ""` property accepts a JSON array `[{"id":"<feature_id>","fill":"<hex>","missing":<bool>}]`.
   - When `polyFillsJson == ""` (e.g., PLAN-140 demos and `auto-weather`), original default polygon fills (`#93c5fd` / `#2563eb` selected, `#3b82f6` / `#1d4ed8` stroke) remain completely unchanged.
   - When a polygon matches an entry in `polyFillsJson`, its statistical fill (`fill`) is preserved even when selected (`stroke="#0f172a"`, `stroke-width="3"`, `fill-opacity="0.85"`); `missing: true` renders with dashed stroke (`stroke="#94a3b8"`, `stroke-dasharray="4 2"`, `fill-opacity="0.55"`). `polyStylesSummary` exposes deterministic per-polygon style summaries for test verification.
5. **Epoch & multi-instance isolation**: Interactive toolbar (`Zoom In`, `Zoom Out`, `Fit`, `Left`, `Right`, `Clear`) and accessible feature list buttons pass `activeEpoch` so stale actions or cross-instance actions cannot mutate another `MapView`.
6. **Responsive narrow layout & zero `stylekit` dependency**: Uses `min-w-0 w-full overflow-hidden` and direct semantic Tailwind classes (`420x560` verified with zero horizontal overflow).

## Consumers & Verification

- `examples/map-view-demo/` — dual-instance showcase, invalid/empty recovery, hole & point-priority fixture.
- `examples/map-view-narrow/` — `420x560` narrow-viewport verification.
- `packages/map-chart/` (`MapChart` 0.1.0, PLAN-152) — passes discrete `color_scale` fills into `MapView.polyFillsJson`.
- `auto-weather` (`vendor/map-view/`, `pac.at`, `src/front/app.at`) — city list & `MapView` bidirectional sync sharing `cur_id` and persisting `last_id` via `settings_set` + `weather_report_at` (see `auto-weather/docs/specs/weather-app.md`).
- Gates: `crates/auto-ui-tools/tests/map_view_component.rs` (`v01..v05`), `tests/product/verify_map_view.py`.
