# PLAN-140 T-01 Decisions & Compatibility Record

1. **Baselines**:
   - `auto-ui`: `24f9ff395695fb29d48bdadc77c77b372900554d` (`master` -> `codex/ui-140-map-view`)
   - `auto-weather`: `8c13952bec2cd93de846db4e476722ce9e059153` (`main` -> `codex/ui-140-map-view`)

2. **Offline rendering & projection**:
   - Pure-AutoUI SVG vector canvas (`viewBox="0 0 560 320"`), zero external tiles, zero network calls.
   - WGS84 equirectangular projection centered at `(centerLon, centerLat)` with zoom factor `z = clamp(zoom, 1, 16)`:
     - `x = 280.0 + (lon - centerLon) * (280.0 / 180.0) * z`
     - `y = 160.0 - (lat - centerLat) * (160.0 / 85.0) * z`
   - Supported GeoJSON (RFC 7946 2D WGS84 `[lon, lat]`): `FeatureCollection` containing `Point`, `Polygon` (outer ring + optional hole rings), and `MultiPolygon`.
   - Validation & budgets: `lon in [-180, 180]`, `lat in [-85, 85]`, finite numbers, closed polygon rings (`first == last`, `len >= 4`), non-empty unique string feature `id`, budget `<= 200` features / `<= 4000` vertices.
   - Hit testing: Point markers take priority over polygons; polygon holes are excluded (even-odd `point_in_ring`).

3. **Controlled state & stale-action protection**:
   - Application owns `centerLon`, `centerLat`, `zoom`, `selectedId`, `datasetId`, `datasetRevision`, `baseRevision`.
   - Invalid GeoJSON replacement retains the last valid rendered geometry, shows a named error banner, and disables selection on the stale render until valid GeoJSON restores normal operation.
   - Valid empty `FeatureCollection` clears all features and displays `emptyLabel`.
   - `action_epoch` / `datasetRevision` + `instanceId` guard stale selection/viewport actions and isolate multiple `MapView` instances.

4. **AutoWeather product backend & isolation**:
   - `auto-weather` uses `vendor/map-view/` (`dep map_view { path: "vendor/map-view" }`).
   - `auto-weather` VM backend persists `cities.json` and `settings.json` under `env.local_data_dir() + "/auto-weather"` (isolated via `LOCALAPPDATA` in tests).
   - `MapView` selection validates city ID membership and delegates to `.SelectCity(id)` without circular callbacks.
