# `@auto/chart-widgets`

Official AutoUI chart widget library (`packages/chart-widgets/`), providing shared charting containers and 5 production chart components with unified geometry, signed-domain support, interactive legend toggle, and hover tooltips.

## Exports

- `ChartFrame` (`chart_frame.at`) — Shared card shell (`title`, `subtitle`, `empty`, `emptyLabel`, `slot {}`) for chart panels and future chart extensions.
- `BarChart` (`bar_chart.at`) — Grouped / stacked bar chart supporting both object-list `data` and string-cell `keysText` / `rowsText`, signed `vmin..vmax` domain, `{1,2,5}·10^k` nice ticks, zero baseline `barBaseY`, and empty-data fallback.
- `LineChart` (`line_chart.at`) — Multi-series line chart (`linear` / `monotone`) with series emphasis & hover points.
- `AreaChart` (`area_chart.at`) — Multi-series area chart (`linear` / `monotone`) with translucent fill & series emphasis.
- `DonutChart` (`donut_chart.at`) — Donut / ring chart with slice hover & legend toggle.
- `ScatterChart` (`scatter_chart.at`, v0.2.0) — Continuous dual-axis scatter chart over string cells (`keysText` / `rowsText`, `xKey`, `yKey`), with keyboard navigation, revision-guarded point selection (`SelectPoint`, `ClearSelection`, `PointSelectionRequested`) and stable per-row point IDs.
- `chart_geom` (`chart_geom.at`) — Shared decimal parser (`parse_decimal`), label/step helpers, and `scatter_pad` / `fmt_coord2` for continuous axes.

## Usage

In consumer `pac.at`:

```auto
dep chart_widgets { path: "../../packages/chart-widgets" }
```

In `.at` view/app files:

```auto
use { package: chart_widgets from "../packages/chart-widgets" }

chart-frame (title: "Quarterly Revenue", subtitle: "2026 Q1-Q4") {
    bar-chart (data: .sales, index: "q", fields: ["a", "b"], type: "grouped") {}
}
```
