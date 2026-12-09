# `@auto/map-view`

Official offline GeoJSON vector `MapView` widget package (`packages/map-view/`), delivered by PLAN-140.

## Exports

- `MapView` (`map_view.at`, v0.2.0) — Controlled offline vector map (`Point`, `Polygon` with holes, `MultiPolygon`) with WGS84 equirectangular projection (`viewBox="0 0 560 320"`), optional controlled polygon statistical coloring via `polyFillsJson` (PLAN-152, preserving fill color under selection outline), zoom/pan/fit-bounds toolbar, accessible feature list, invalid-replacement keep-last-render + stale selection lock, and `selectionRequested` / `viewRequested` events.
- `map_geom` (`map_geom.at`) — Pure GeoJSON RFC 7946 validation, coordinate projection, polygon style lookup & path builders, point-in-polygon hole-aware hit-testing, and point-over-polygon priority.

## Usage

In `pac.at`:

```auto
dep map_view { path: "../../packages/map-view" }
```

In `.at` view files:

```auto
use { package: map_view from "../../packages/map-view" }

map-view (
    instanceId: "main-map",
    geojson: .cities_geojson,
    datasetId: "cities",
    datasetRevision: .city_rev,
    centerLon: .map_lon,
    centerLat: .map_lat,
    zoom: .map_zoom,
    selectedId: .cur_id,
    onselectionRequested: .MapSelect,
    onviewRequested: .MapViewUpdate
) {}
```
