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
  - `HistogramChart` (`histogram.at`, v0.3.0, PLAN-148) — single-column frequency histogram consuming `keysText`/`rowsText` string cells (`valueKey`, `valueLabel`, `binMode` `"count"|"width"`, `binCount` 1…100, `binWidth` positive decimal, `datasetRevision`, `selectedId`, `instanceId`). Bins are derived by exact decimal fixed-point integer arithmetic (never by accumulating a binary float step): width mode starts at the sample minimum with uniform `binWidth` steps and a last bin that covers the maximum, count mode splits the domain `lo + k·span/n`; every bin is left-closed/right-open except the unique last bin, counts sum to the sample size, and equal-only samples use the `scatter_pad` expansion `max(1, abs(v)*0.01)`. Stable bin IDs `b_<idx>`, separated visual focus (`focusedId`) and business selection (`activeSelectedId`), revision-guarded `SelectBin("<id>@<rev>")` / `ClearSelection(<rev>)`, the `BinSelectionRequested(str)` message carrying `"<id>@<rev>"` (`"@<rev>"` = clear), keyboard arrows / `Enter` / `Escape`, named parameter errors (`paramError` / `errorText`), and `binsSummary` / `geomSummary` readback. Geometry: plot `x∈[56,536]`, `y∈[20,260]`, `y_max ∈ {4,8,20,40}·10^e`.
  - `Sparkline` (`sparkline.at`, v0.4.0, PLAN-149) — axisless compact trend sparkline with `pub type SparkSegment { isDot bool, cx str, cy str, lineD str, areaD str }`. Accepts either `samplesText: List` or compact `samplesSeries: str` (`t,val` semicolon-separated pairs where blank/`null`/`missing` represent missing samples cleanly separated from `0`), shared fixed or derived `[yMin, yMax]` domain, rolling `windowSpan` & bounded `maxSlots: int = 60`, `unit`, `color`, `showArea`, `selected`/`focused`/`selectable`, `cardId`, `instanceId`, `datasetRevision`, `emptyLabel` (`"暂无数据"`), and `unavailableLabel` (`"当前不可用"`). Splits disconnected runs across missing-value gaps into separate `SparkSegment` entries (single-point runs as dots), marks trailing missing sample with `unavailableLabel`, precomputes `cardActionId = "<cardId>@<activeRevision>"` on `Init`, and guards `SelectCard("<cardId>@<rev>")` / `CardSelectionRequested` / `ClearSelection(<rev>)` by `activeRevision` and `instanceId` isolation alongside `FocusCard` keyboard handling.
  - `chart_geom` (`chart_geom.at`) — shared `parse_decimal`, `in_set4`, `label_of_k`, `step_m_of`, `step_e_of`, `scatter_pad`, and `fmt_coord2` helpers, plus the PLAN-148 fixed-point set `dec_valid`, `dec_probe` (digits/scale/lead packed in one int), `dec_mant`, `pow10`, `pow10f`, `idiv`, `dec_edge_label`, and `fmt_scaled`.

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
- `examples/chart-widgets-histogram/` — dual-instance histogram scenario (width/count modes, `Narrow Bins` revision bump, `Toggle Empty`, `Exit`).
- `examples/chart-widgets-sparkline/` — dual-instance sparkline scenario (missing-gap disconnection, zero vs missing distinction, trailing `当前不可用`, topology revision bump rejecting stale actions, `Toggle Empty`, `Exit`).
- `auto-monitor` (`src/front/app.at`, `src/front/sys_store.at`, `vendor/chart_widgets/`) — first production consumer rendering per-core 60s/60-slot CPU Sparklines under shared `[0, 100]` `%` domain.

## Histogram Rules (PLAN-148 SD-01)

1. **Decimal-exact binning**: cell strings are probed once per row (`dec_probe`) and reduced to integer mantissas at a shared scale; bin index, edges and labels are integer/rational arithmetic truncated toward zero at 9 decimals. No `float` accumulation takes part in bin membership, so `0.1`, `0.3` and trailing-zero twins (`"0.30"` vs `"0.3"`) always land in the same bins.
2. **Named parameter errors precede data errors**: missing column (`数值列不存在`), empty / non-numeric / non-positive width (`箱宽不能为空` / `箱宽不是合法数值` / `箱宽必须为正数`), out-of-range count (`箱数须在 1 到 100 之间`), unknown mode (`分箱模式非法`), and more than 100 width-mode bins (`箱宽过小，需要 N 个箱，超过 100 上限`) each set `paramError` with an empty `binsSummary`; empty rows set `emptyData` without an error.
3. **Stable IDs and revision guard**: bin IDs are positional (`b_0…b_{n-1}`) for one `(rows, params)` revision; every selection action carries `@<datasetRevision>` and is silently ignored when stale or from another instance, so a re-binned chart never inherits a selection by ID.
4. **Fixed-point range limit**: integer part of 8+ digits (≥ 10,000,000) is the same value-range budget as `parse_decimal`; the shared scale is truncated (at most 6 decimals) only when the domain×bins product would exceed `2^29`.

## Sparkline Rules (PLAN-149 SD-01)

1. **Zero vs missing separation & disconnected segments**: `0` is plotted at the bottom of the domain (including a single-point dot or connected run) whereas missing samples (`null`, empty string, or `"missing"`/`"na"`/`"-"` tokens) split continuous segments into independent `SparkSegment` entries so gaps are never interpolated across. When the trailing sample is missing, the headline readout displays `unavailableLabel` (`当前不可用`) instead of reusing a stale value.
2. **Bounded sliding window & shared domain**: `windowSpan` + `maxSlots` (default `60`) retain only the active window in timestamp order, and explicit `yMin`/`yMax` keep sibling Sparkline cards comparable on a fixed domain (e.g. `0..100`%).
3. **Named record compatibility & stable action payloads**: `SparkSegment` is declared as a named `pub type` so `LazyStartup` and `SingleHandler` agree bit-for-bit; `cardActionId` is precomputed in `.Init` as `<cardId>@<activeRevision>` so keyboard Enter, visible button clicks, and MCP actions share the exact same revision-guarded path, ignoring stale revisions and cross-instance messages.

- Gates: `crates/auto-ui-tools/tests/chart_widgets_package.rs` (`v01..v12`, including `v11_sparkline_missing_gap_fixed_domain_and_window_oracle` and `v12_sparkline_dual_instance_selection_and_stale_revision_guard`) and `tests/product/verify_chart_widgets.py` (`sparkline-selection`, `sparkline-reopen-negative`, `histogram-selection`, `narrow-visual`).
