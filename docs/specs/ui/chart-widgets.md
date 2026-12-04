# ChartWidgets (`packages/chart-widgets/`)

Canonical package specification for the official `@auto/chart-widgets` library delivered by PLAN-139.

## Package Layout

- `packages/chart-widgets/pac.at`: `name: "chart_widgets"`, `scene: "ui"`, `render: "vue"`, `title: "ChartWidgets"` (no `dep` block inside the package descriptor).
- `packages/chart-widgets/package.at`: `name: "chart-widgets"`, `namespace: "auto"`.
- Exports:
  - `ChartFrame` (`chart_frame.at`) — shared card shell (`title`, `subtitle`, `empty`, `emptyLabel`, `slot {}`) for chart panels and future chart extensions.
  - `BarChart` (`bar_chart.at`) — grouped / stacked bar chart with full signed `vmin..vmax` domain, `{1,2,5}·10^k` nice ticks, zero baseline `barBaseY`, dual input contract (`data: List` object rows OR `keysText`/`rowsText` string-cell rows), legend toggle, hover tooltip, and empty-data fallback (`暂无数据`).
  - `LineChart` (`line_chart.at`) — multi-series line chart (`linear` / `monotone`) with legend toggle, series emphasis, and hover points.
  - `AreaChart` (`area_chart.at`) — multi-series area chart (`linear` / `monotone`) with translucent fill and legend toggle.
  - `DonutChart` (`donut_chart.at`) — donut / ring chart with slice hover and legend toggle.
  - `ScatterChart` (`scatter_chart.at`, v0.2.0, PLAN-147) — continuous dual-axis linear scatter chart consuming `keysText`/`rowsText` string cells (`xKey`, `yKey`, `xLabel`, `yLabel`, `datasetRevision`, `selectedId`, `instanceId`), symmetric single-value expansion `max(1, abs(v)*0.01)`, per-row stable point IDs (`p_<idx>`) preserving overlapping coordinates, separated visual focus (`focusedId`) and business selection (`activeSelectedId`), revision-guarded `SelectPoint("<id>@<rev>")` / `ClearSelection(<rev>)`, the `PointSelectionRequested(str)` message carrying the same `"<id>@<rev>"` payload, keyboard arrows / `Enter` / `Escape` on a `tabindex: 0` container, and `pointsSummary` geometry readback.
  - `chart_geom` (`chart_geom.at`) — shared `parse_decimal`, `in_set4`, `label_of_k`, `step_m_of`, `step_e_of`, `scatter_pad`, and `fmt_coord2` helpers.

## Contract Rules

1. **Zero `stylekit` dependency**: All official chart components use direct semantic/Tailwind utility classes (`text-xs text-muted-foreground`, `text-xs font-medium`, `border-border`, `bg-card`) with no `use stylekit.styles:` import.
2. **Signed-domain zero baseline**: `BarChart` maps values via `y(v) = 260.0 - (v - vmin) / (vmax - vmin) * 240.0` where `vmin = min(0, min(values))` and `vmax = max(0, max(values))`, placing `barBaseY = y(0.0)` strictly inside `(20, 260)` whenever negative and positive values coexist.
3. **Responsive narrow-viewport clipping**: Chart plot wrappers use `flex-1 min-w-0` and `relative w-full overflow-hidden` so interactive hover overlay bands do not cause horizontal overflow on narrow viewports (`420x560`).
4. **Strict dependency resolution**: Consumers declare `dep chart_widgets { path: "..." }` in `pac.at` and `use { package: chart_widgets from "..." }` in `.at` sources; removing `packages/chart-widgets/` fails `strict` generation naming `chart_widgets`.

## Consumers & Verification

- `examples/ui/024-charts/` migrated to `packages/chart-widgets/`.
- `examples/chart-widgets-demo/` — 4-chart showcase (`ChartFrame` + `BarChart` + `LineChart` + `AreaChart` + `DonutChart`, grouped/stacked toggle, empty-state toggle).
- `examples/chart-widgets-narrow/` — `420x560` narrow-viewport verification.
- `examples/chart-widgets-autocharts/` — isolated AutoCharts consumer scenario (CSV string-cell mapping, save/reopen state round-trip, standalone SVG export trigger).
- Gates: `crates/auto-ui-tools/tests/chart_widgets_package.rs` and `tests/product/verify_chart_widgets.py`.
