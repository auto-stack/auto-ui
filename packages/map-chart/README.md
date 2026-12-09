# `@auto/map-chart`

Official offline GeoJSON + CSV choropleth `MapChart` widget package (`packages/map-chart/`), delivered by PLAN-152.

## Exports

- `MapChart` (`map_chart.at`, `v0.1.0`) — Composes `@auto/map-view` (`0.2.0` controlled `polyFillsJson` polygon coloring + `selectionRequested` / `viewRequested`) and `@auto/chart-widgets` (`color_scale` discrete decimal scale validation, binning, edge saturation, and missing separation).

## Usage

In consumer `pac.at`, declare the complete closed dependency chain:

```auto
dep chart_widgets { path: "../../packages/chart-widgets" }
dep map_view      { path: "../../packages/map-view" }
dep map_chart     { path: "../../packages/map-chart" }
```

In `.at` view files:

```auto
use { package: map_chart from "../../packages/map-chart" }

MapChart (
    instanceId: "regions",
    geojson: .geojsonStr,
    keysText: .keys,
    rowsText: .rows,
    idKey: "region_id",
    valueKey: "total",
    breaksText: ["0", "10", "30"],
    colors: ["#dbeafe", "#2563eb"],
    unit: "t",
    datasetRevision: .rev
) {}
```
