# 图表扩展界面参考图

2026-12-04 使用 Codex 内置 ImageGen 生成。图稿指导布局、焦点和提示状态。真实图形、示例数据、键盘、MCP 与跨平台表现由对应实施计划的用例验收。

| 图稿 | 实施参考 |
| --- | --- |
| [ScatterChart](147-scatter-chart-reference-v1.png) | 左侧两列映射，右侧连续坐标和重复 X，焦点环、X/Y 提示及选中详情。 |
| [Histogram](chart-histogram-reference-v1.png) | 等宽相邻区间、焦点与区间读回。底部计数与跳过语义由实施计划冻结，图中数字用于排版。 |
| [Sparkline](chart-sparkline-reference-v1.png) | 每核最新值、共用值域、小图断线和焦点反馈，可用于表格与指标卡。 |
| [柱线组合图](chart-combo-reference-v1.png) | 同一水平轴、单一 Y 轴、共用图例和同一类别的两组读数。 |
| [Heatmap](chart-heatmap-reference-v1.png) | 由数值决定的配色、读回与缺失格纹理。颜色区间和边界按真实数据验证。 |
| [MapChart](chart-map-chart-reference-v1.png) | 区块选中与列表双向反馈、图例和缺失纹理。地理轮廓、色阶样本和数值为示意。 |

实施顺序见 [组件库扩展路线](../component-library-extension-strategy.md#36-图表扩展顺序)。散点见 [147 归档](../../../plans/archived/147-scatter-chart-and-autocharts.md#界面参考)，其余图稿直接对应 [148 直方图](../../../plans/archived/148-histogram-and-autocharts.md#界面参考)、[149 Sparkline](../../../plans/archived/149-sparkline-and-automonitor.md#界面参考)、[150 柱线组合图](../../../plans/archived/150-combo-chart-and-autocharts.md)、[151 热力图](../../../plans/archived/151-heatmap-and-color-scale.md)和 [152 MapChart](../../../plans/archived/152-map-chart-and-autocharts.md#界面参考)。

## ImageGen 提示词

### ScatterChart

```text
Use case: ui-mockup. Create one raster product UI reference for the AutoUI component library, sharp front-on full canvas desktop render, landscape approximately 3:2, native desktop app styling with neutral off-white workspace, muted slate text, subtle one-pixel borders, compact professional font and spacing, restrained teal/blue with accessible contrast. Product-specific layout, no brand logos, no surrounding device, no perspective, no external annotations or decorative wording. Use only the requested UI labels and useful axis labels, with clean typography in English. Draw a technically coherent plot, with directly readable tick labels, no made-up dense text. AutoCharts CSV mapping with heading “Scatter plot”. Slim column-mapping pane on the left with “X axis” set to “Hours studied”, “Y axis” set to “Exam score”, and optional “Group” set to “Class”. Large central scatter plot with horizontal X and vertical Y linear axes, roughly twenty distinct points marked by two series with different shapes, including pairs with identical X and different Y. One point has a high-contrast keyboard focus ring and small tooltip “Class A” with “Hours studied 4” and “Exam score 72”; place it consistently with the axes. A small two-item series legend above the plot. A compact selection detail under the plot shows the selected row and a “Clear” action. Provide intentional gutters for long labels. The subject is the plot and column mapping.
```

定向修订使用首图作为输入。

```text
Use case: precise-object-edit. Edit this exact screenshot into the first-release AutoCharts scatter UI. Preserve typography, layout, axes and every point’s geometry, chart selection ring, existing X/Y column controls, selection and Clear controls, window and margins. Remove the Group (optional) label and selector completely without adding anything there. Convert all blue triangles to teal circles matching the other data points. Replace the two-series legend with exactly one teal-circle legend labeled “Data”. Remove “Class A” from the tooltip and remove “Class Class A” from the selected row details. Tooltip should read only “Hours studied 4” and “Exam score 72”. UI contains two mapping controls only, one series only. Same high-fidelity front-on UI reference with no added explanation.
```

### Histogram

```text
Use case: ui-mockup. Create one raster product UI reference for the AutoUI component library, sharp front-on full canvas desktop render, landscape approximately 3:2, native desktop app styling with neutral off-white workspace, muted slate text, subtle one-pixel borders, compact professional font and spacing, restrained teal/blue with accessible contrast. Product-specific layout, no brand logos, no surrounding device, no perspective, no external annotations or decorative wording. Use only the requested UI labels and useful axis labels, with clean typography in English. Draw a technically coherent plot, with directly readable tick labels, no made-up dense text. AutoCharts “Histogram” CSV distribution view. Left control group compactly shows “Value column: Response time”, “Bins: 8” and “Count”. Main plot is a histogram with exactly eight adjacent equal-width bins, ascending then tapering counts, continuous numerical x axis “Response time (ms)”, y axis “Count”. Include a focus outline on one bin and a small tooltip with its interval and count. Small footer presents “Valid rows” and “Skipped rows” as functional statistics. No gap between bars, no extra charts, no trend overlay.
```

### Sparkline

```text
Use case: ui-mockup. Create one raster product UI reference for the AutoUI component library, sharp front-on full canvas desktop render, landscape approximately 3:2, native desktop app styling with neutral off-white workspace, muted slate text, subtle one-pixel borders, compact professional font and spacing, restrained teal/blue with accessible contrast. Product-specific layout, no brand logos, no surrounding device, no perspective, no external annotations or decorative wording. Use only the requested UI labels and useful axis labels, with clean typography in English. Draw a technically coherent plot, with directly readable tick labels, no made-up dense text. AutoMonitor “CPU performance” panel featuring a neat two-by-three grid of six compact per-core KPI tiles. Each has “Core 1” through “Core 6”, a latest percentage and a thin line or light area sparkline using a consistent shared visual y range. One tile shows a visible gap for missing samples, another shows a keyboard-focused latest value. Use reasonably compact padding and enough room for the readings. No axis labels inside the small plots. One unobtrusive “Last 60 seconds” label at panel level.
```

定向修订使用首图作为输入。

```text
Use case: precise-object-edit. Keep the AutoMonitor title, timing, six CPU core labels and value labels, chart series and shared visual scales, gap in Core 5 and focus highlight in Core 6. Convert the six full charts into genuine compact sparklines: remove every Y-axis number and all axes, gridlines and tick marks from the mini plots. Reduce the height of each tile’s plot region so it reads as a compact at-a-glance metric card. Keep the six tiles in two rows. Do not add new content. Use the same crisp front-on UI reference style.
```

### 柱线组合图

```text
Use case: ui-mockup. Create one raster product UI reference for the AutoUI component library, sharp front-on full canvas desktop render, landscape approximately 3:2, native desktop app styling with neutral off-white workspace, muted slate text, subtle one-pixel borders, compact professional font and spacing, restrained teal/blue with accessible contrast. Product-specific layout, no brand logos, no surrounding device, no perspective, no external annotations or decorative wording. Use only the requested UI labels and useful axis labels, with clean typography in English. Draw a technically coherent plot, with directly readable tick labels, no made-up dense text. A native analytics view “Weekly output” with blue vertical bars “Actual” and a contrasting thin line with markers “Target” over the same ordered seven weekday labels, one left y-axis “Items” whose zero line is visible. Keep bar alignment and line positions consistent, and use a single unobtrusive grouped tooltip on Wednesday reporting both values. A two-item compact interactive legend, ample breathing room. No second axis, no giant headline, no decorative dashboard cards.
```

### Heatmap

```text
Use case: ui-mockup. Create one raster product UI reference for the AutoUI component library, sharp front-on full canvas desktop render, landscape approximately 3:2, native desktop app styling with neutral off-white workspace, muted slate text, subtle one-pixel borders, compact professional font and spacing, restrained teal/blue with accessible contrast. Product-specific layout, no brand logos, no surrounding device, no perspective, no external annotations or decorative wording. Use only the requested UI labels and useful axis labels, with clean typography in English. Draw a technically coherent plot, with directly readable tick labels, no made-up dense text. A test analytics view titled “Test duration”, ordered matrix of five suites down the left and seven days across the top, compact cells with a defined sequential color scale from cool pale blue to saturated navy; label the scale “Duration (s)”. Include a clearly different hatched no-data cell and a “No data” key. One cell has a visible focus outline with a small grounded tooltip naming suite, day, and numeric duration. Use high legibility for headers and enough label space. Show an actual discrete rectangular heatmap.
```

### MapChart

```text
Use case: ui-mockup. Create one raster product UI reference for the AutoUI component library, sharp front-on full canvas desktop render, landscape approximately 3:2, native desktop app styling with neutral off-white workspace, muted slate text, subtle one-pixel borders, compact professional font and spacing, restrained teal/blue with accessible contrast. Product-specific layout, no brand logos, no surrounding device, no perspective, no external annotations or decorative wording. Use only the requested UI labels and useful axis labels, with clean typography in English. Draw a technically coherent plot, with directly readable tick labels, no made-up dense text. A tidy regional analytics workspace titled “Regional totals”, a large flat choropleth map with original simplified contiguous fictional administrative regions, crisp shared borders, sequential blue fill legend titled “Total”, a distinct subtle neutral hatch for missing values, and one selected region highlighted by a crisp dark boundary. On the right, a short table with matching region labels and totals, selected row aligned with map highlight. Small zoom in/out and fit icon buttons. No web tiles, commercial map branding, terrain, route overlays or separate temperature markers.
```
