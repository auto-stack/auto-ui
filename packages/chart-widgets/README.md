# `@auto/chart-widgets`

Official AutoUI chart widget library (`packages/chart-widgets/`), providing shared charting containers and 6 production chart components with unified geometry, signed-domain support, interactive legend toggle, and hover tooltips.

## Exports

- `ChartFrame` (`chart_frame.at`) — Shared card shell (`title`, `subtitle`, `empty`, `emptyLabel`, `slot {}`) for chart panels and future chart extensions.
- `BarChart` (`bar_chart.at`) — Grouped / stacked bar chart supporting both object-list `data` and string-cell `keysText` / `rowsText`, signed `vmin..vmax` domain, `{1,2,5}·10^k` nice ticks, zero baseline `barBaseY`, and empty-data fallback.
- `LineChart` (`line_chart.at`) — Multi-series line chart (`linear` / `monotone`) with series emphasis & hover points.
- `AreaChart` (`area_chart.at`) — Multi-series area chart (`linear` / `monotone`) with translucent fill & series emphasis.
- `DonutChart` (`donut_chart.at`) — Donut / ring chart with slice hover & legend toggle.
- `ScatterChart` (`scatter_chart.at`, v0.2.0) — Continuous dual-axis scatter chart over string cells (`keysText` / `rowsText`, `xKey`, `yKey`), with keyboard navigation, revision-guarded point selection (`SelectPoint`, `ClearSelection`, `PointSelectionRequested`) and stable per-row point IDs.
- `HistogramChart` (`histogram.at`, v0.3.0) — Single-column frequency histogram over string cells (`keysText` / `rowsText`, `valueKey`) with mutually exclusive bin parameters (`binMode: "count"` + `binCount` 1…100, or `binMode: "width"` + positive `binWidth`), exact fixed-point binning (left-closed bins, last bin includes the right edge, symmetric single-value domain expansion), named parameter errors (`paramError` / `errorText`), revision-guarded selection (`SelectBin`, `ClearSelection`, `BinSelectionRequested`) and stable bin IDs (`b_0…`). Readback: `binsSummary` (`b_k:[lo,hi):count`), `totalCount`, `loStr` / `hiStr` / `widthStr`, `selectedRange` / `selectedCount`.
- `Sparkline` (`sparkline.at`, v0.4.0) — Compact axis-free trend sparkline over ordered `[time, value]` string-cell samples (`samplesText`), with shared fixed (`yMin`/`yMax`) or auto domain, bounded rolling time window (`windowSpan`, `maxSlots`), segmented SVG line/area paths splitting cleanly at missing gaps, trailing-missing `当前不可用` readback, and revision-guarded card selection (`SelectCard`, `CardSelectionRequested`, `ClearSelection`).
- `ComboChart` (`combo_chart.at`, v0.5.0) — Ordered-category bar + line combo chart over string cells (`keysText` / `rowsText`, `indexKey`, `barKey`, `lineKey`) with single shared signed Y domain covering zero (`[vmin, vmax]`, preserved when toggling either series), center-aligned bars and line points (`bx + bw/2 == cx`), duplicate-label isolation by stable row ID (`r_<idx>`), legend toggles, both-hidden empty-series context notice, revision-guarded row selection (`SelectRow`, `RowSelectionRequested`, `ClearSelection`), and keyboard navigation.
- `chart_geom` (`chart_geom.at`) — Shared decimal parser (`parse_decimal`), label/step helpers, `scatter_pad` / `fmt_coord2` for continuous axes, and the exact fixed-point helpers used by `HistogramChart` (`dec_probe`, `dec_mant`, `idiv`, `dec_edge_label`, `fmt_scaled`).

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
