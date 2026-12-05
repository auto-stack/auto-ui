# 137～140 界面参考图生成记录

2026-12-02 用内置 imagegen 分别生成四张界面参考图。每张图的状态、布局与一份实施计划对应。组件和消费者的真实数据、平台行为及发布门以各计划为准。

| 参考图 | 尺寸 | SHA-256 |
| --- | --- | --- |
| [137 ComboBox](137-combobox-reference-v1.png) | 1752×897 | `76c97f7f5385466357d406ca96cb78f119f97162949001cab1151cdb90dde1d6` |
| [138 FormField](138-form-field-reference-v1.png) | 1568×1003 | `bd078d1fde75bae004fffc3139b6b25cc73c9d25a3c55e792061f1510541b1af` |
| [139 正式图表包](139-chart-widgets-reference-v1.png) | 1752×897 | `09163f957ec34beb4aff098c0212efde16053fdd09ba00d7ee7057ed5695e55e` |
| [140 MapView](140-map-view-reference-v1.png) | 1752×897 | `e4768b7176790964f25f44d2829e5af0b01e90649004ea69b308a29a08710e57` |

## 137 ComboBox

```text
Use case: ui-mockup. Generate one original high fidelity AutoUI design reference sheet for PLAN-137 SearchableSelect (ComboBox), wide landscape, flat straight-on desktop screenshots, no device frame, no decorative numbering. Quiet AutoUI visual family: soft warm gray canvas, white surfaces, 1px cool gray borders, modest 6–8px radii, restrained indigo-blue focus and selection, clear sans typography and real-size controls, no gradients. Main large view on left: believable Chart Studio CSV column mapping panel with two fields, Category and Values, and a subdued data preview. Category has its open single-select popup clearly anchored under the field. Search input has magnifier and query City. Visible options with identical title City and separate, secondary text Column A and Column B. Column A is the saved selection with a check mark; Column B is focused with an indigo outline but no check mark. A third matching disabled option City with Column C in subdued gray, not focusable, and the popup stays compact. Show visible clear affordance on the saved input. On the right use a smaller independent example of the closed selected control and a separate narrow dark open example with the input query Airport and one plain message No matching columns. Keep all main elements visible and avoid multi-select chips, web navigation, modal backdrop, gradients, multiple open menus, excessive explanation or generic labels. Engineer-reference image, crisp English text, gentle whitespace.
```

## 138 FormField

```text
Use case: ui-mockup. One original high fidelity AutoUI design reference sheet for PLAN-138 FormFieldLayout. Wide landscape with two clearly separate desktop components on a light gray canvas, crisp sans typography, white surfaces with thin cool-gray outlines, 6–8px radii, calm indigo focus, restrained error red. Left: simple app modal named Rename item with a Name label and small required mark, a focused text input showing whitespace-free placeholder Enter a name, a short neutral explanatory line and an inline error Enter a name. Distinguish the focus ring from error border. Footer Cancel and Rename, invalid submission disabled. Right: Property Inspector panel with stacked fields, a normal Text field, a Width numeric field with compact increment/decrement controls displaying 96 px, a Date field and a Category searchable field, each with its own label and one useful hint where needed. Add a small independent dark-mode narrow state for the same Width field with an error Below minimum and visible focus, outside the light panels. Leave enough separation; error text adjacent to its own field, avoid labels that suggest full form builder, dashboard charts, long prose, gratuitous badges. Match a user-facing desktop app, not marketing.
```

## 139 正式图表包

```text
Use case: ui-mockup. One original high fidelity wide AutoUI engineering reference sheet for PLAN-139 official chart widgets. Flat straight-on product screenshots, clean data visualization, white surfaces, thin cool gray dividers, small 6–8px radii, neutral sans typography, indigo and teal series. Large left view: Chart Studio data preview. Header has compact chart tabs Line, Area, Bar, Donut, Bar selected. Main chart shows grouped columns from Categories A, B, C, with a true horizontal zero baseline, one small negative column for a series, and positive columns for the rest. Left y-axis has clear numeric ticks, simple x-axis labels. Above plot visible togglable legend Series A and Series B. A small anchored tooltip highlights Category B and its numeric values. Below chart show a thin action row with Inspect data button and one selected data value in a compact readout. Right side three small independent panels showing plain line chart, area chart and ring chart, each with compact legend; below or beside them a compact dark sample with No data. Keep clear separated states, no dashboard KPI tiles, no map, scatter, pie variant, extra visual clutter, chart artifacts, gradients, product logos or futuristic effects. Illustrative values, accurate chart grammar, legible core UI labels and clear selection/focus.
```

## 140 MapView

```text
Use case: ui-mockup. One original high fidelity AutoUI MapView design reference sheet for PLAN-140. Wide landscape flat desktop app screenshot with separate compact dark state on right, engineer reference. Main light view: AutoWeather city-list integration. Left narrow clean city list has Beijing, Qingdao and Shanghai, Qingdao selected in soft indigo shade and outlined city row, no extraneous weather modules. Center/right large offline vector map shows a simple recognizable north and east China coastal silhouette with pale ivory land, faint province lines, muted pale slate blue sea; three clear markers for Beijing, Qingdao and Shanghai in geographically plausible relative positions. Qingdao highlighted with indigo active marker and a succinct anchored info label Qingdao. Use a minimal foreground toolbar with accessible labelled or clearly iconified zoom in plus, zoom out minus, fit bounds and reset; a small scale and brief inline selected city summary, no logos or street tiles. The separate compact right dark view contains the same map component as a clean local empty state with text No locations and disabled locate action. Subtle off-white outer canvas, 1px borders, 6–8px radii, clean sans labels, no gradients, no navigation route, no heatmap, no 3D, no GPS tracking overlay, no regional data values. Diagrammatic geographic shapes and example cities are illustrative, interaction states clear.
```
