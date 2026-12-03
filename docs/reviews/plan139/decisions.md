# PLAN-139 T-01 Decisions & Compatibility Matrix

1. **Sources audited**:
   - `examples/ui/024-charts/src/front/components/` (`line_chart.at`, `area_chart.at`, `donut_chart.at`, `bar_chart.at`, `chart_geom.at`).
   - `D:\autostack\auto-charts\src\front\components\` (`bar_chart.at`, `chart_geom.at`, `line_chart.at`, `area_chart.at`, `donut_chart.at`) — read-only baseline.

2. **Package & dependency closure**:
   - `packages/chart-widgets/` exports `LineChart`, `AreaChart`, `BarChart`, `DonutChart`, and `ChartFrame`.
   - Replaced `use stylekit.styles: hint_text, caption_text` with direct semantic Tailwind classes (`text-xs text-muted-foreground`, `text-xs font-medium`) so `packages/chart-widgets/` is 100% self-contained and relocatable without `examples/ui/stylekit`.

3. **Dual-channel `BarChart` compatibility**:
   - `keysText: List<str> = []` + `rowsText: List = []` (AutoCharts string-cell channel) AND `data: List = []` (024 object-row channel) are both supported in `packages/chart-widgets/bar_chart.at`.
   - Both channels parse values through `parse_decimal` (`[+-]?digits[.digits]`, invalid/missing -> `0.0`), preserving decimals (`-1.5`, `0`, `0.5`, `2.25`), signed `[vmin, vmax]` domain, zero baseline `barBaseY`, `{1,2,5}·10^k` ticks, grouped & stacked accumulation, and empty-data `"暂无数据"` state.

4. **Shared container & extension seam**:
   - `ChartFrame` provides shared title, subtitle, empty state, and `slot {}`.
   - Legend items expose accessible controls and `action_epoch` guards so stale actions across instances or data revisions cannot mutate another chart.
