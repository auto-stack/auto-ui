---
plan_id: PLAN-152
status: archived
feature_name: MapChart 地理统计地图与 AutoCharts 区域值
author: [Codex]
created_at: 2026-12-07
updated_at: 2026-12-09
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [PLAN-139, PLAN-140, PLAN-150, PLAN-151]
supersedes_spec_components: [docs/specs/ui/map-view.md]
new_spec_components: [docs/specs/ui/map-chart.md]
touched_goals: []
---

# PLAN-152 MapChart 地理统计地图与 AutoCharts 区域值

## 0. 变更摘要

2026-12-09 · r1 -> reviewing (6/7)。完成 `packages/map-view` 0.2.0 受控多边形填色接缝、`packages/map-chart` 0.1.0 离线地理统计组件、`examples/map-chart-{demo,narrow}/`、`auto-charts` 离线 GeoJSON 导入与 `"Map"` 页签接入，以及四轨与 Rust/AutoCharts 实测收据；待 T-06 独立复审与 T-07 落主清理。

## 1. 目标

在 AutoCharts 加载本地 GeoJSON 区域及 CSV 数据，按区域 ID 关联指标并着色。地图和数值列表可双向选中，图例可解释颜色与缺测。

## 2. 架构方案

MapChart 组合 MapView 地理视口与 `chart-widgets` 的图表壳、151 色阶及提示，建议以附加包 `packages/map-chart/` 持有双依赖。MapView 仅补按要素 ID 受控着色的接缝，投影和 hit-test 沿用现有实现。 139/140 已交，须等 151 的共享色阶和 150 的 AutoCharts 导入写面落地。

## 3. 技术栈

AutoLang `.at`、包严格解析、语义主题与 SVG，跨 Native VM 和生成的 Vue。复用现有图表和地图 runner 的准备、交互和收据方式。正式消费沿 AutoCharts 本地 VM HTTP 后端和现有读写边界。

## 4. 需求分析与背景调查

- 用户于 2026-12-07 授权为剩余图表立项及挂参考图。实施使用 AutoUI 和 auto-charts 两个仓库内的限定写面、例程和门禁。
- AutoUI 观察基线已包含 139–140 及 147–151（`chart_widgets` 0.6.0 / `color_scale.at`、`map_view` 0.1.0）。在 AutoUI 复用 `color_scale`、`crates/auto-ui-tools/tests/{chart_widgets_package,map_view_component}.rs` 及 `tests/product/{verify_chart_widgets,verify_map_view}.py`。跟踪依赖和优先级见 [strategy §3.6](../../design/autoui/component-library-extension-strategy.md#36-图表扩展顺序)。[ChartWidgets 正式规范](../../specs/ui/chart-widgets.md) · [139](139-official-chart-widgets.md) · [147](147-scatter-chart-and-autocharts.md) · [140](140-map-view-and-autoweather.md) · [150](150-combo-chart-and-autocharts.md) · [151](151-heatmap-and-color-scale.md)
- MapView 0.2.0 扩展可选 `polyFillsJson` 与 `polyStylesSummary`，保留原投影、孔洞命中与多面几何；AutoCharts 在 `vendor/{chart-widgets,map-view,map-chart}` 同步 21 个 `.at` 文件并在 `src/back/csv.at`、`src/back/chart_project.at`、`src/back/api.at` 及 `src/front/app.at` 完成离线本地 GeoJSON 导入与 `"Map"` 页签。[AutoCharts 基础能力](../../../../auto-charts/docs/specs/charts/basic-capabilities.md) · [MapView 规范](../../specs/ui/map-view.md) · [MapChart 规范](../../specs/ui/map-chart.md)

## 5. 详细设计

| 契约 | 首版行为 |
| --- | --- |
| 离线与关联 | 首版用 Polygon/MultiPolygon 区域，沿 140 的 WGS84 与要素/顶点预算。以 CSV 文本 ID 与 GeoJSON Feature ID 精确关联（保留大小写和前导零）。重复有效 ID 拒绝并保留最后有效视图，未知 CSV ID 给出数量诊断，缺行显示缺失，合法 `0` 按色阶绘制。GeoJSON 与 CSV 只使用本地资料，测试禁止外网并记录请求。 |
| 展示与动作 | 图例和列表来自同一指标和色阶，区域选中用描边，保持统计填色。列表、MCP 与地图点击走同一受控选择，平移、缩放、适应范围沿 140。无效替换按 MapView staleLock 拒绝旧操作。首个接入完成导入映射、选择和布局；地理工程持久化、SVG 和在线图层作为后续产品工作。 |
| 公共状态 | 数据由调用方提供，普通键盘、可见控件和 MCP 共用同一路径。动作和读回绑定实例、数据修订和业务 ID。有效清空、非法输入、重开和并行实例分别有可观察结果。保留现有图种输入和严格依赖解析。 |

新增 `packages/map-chart/`（`map_chart` 0.1.0，依赖 `map_view` 与 `chart_widgets`）、`examples/map-chart-demo/`、`examples/map-chart-narrow/` 及 `crates/auto-ui-tools/tests/map_chart_package.rs`。`packages/map-view/map_view.at` 升至 0.2.0 添加可选 `polyFillsJson` 受控着色接缝；AutoCharts 在 `src/back/{csv,chart_project,api}.at` 与 `src/front/app.at` 接入离线 `"Map"` 页签与 `POST /api/v1/map/geojson`。

### 界面参考

[MapChart 界面参考图](../../design/autoui/assets/chart-map-chart-reference-v1.png)。[图稿与生成提示](../../design/autoui/assets/chart-extension-reference-prompts.md)

### 规范增量

| delta_id | 动作 | 规范目标 | 新合同 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | docs/specs/ui/map-view.md | 加入仅影响多边形展示的可选受控填色入口 `polyFillsJson`（v0.2.0），保持原选择、投影和缺测恢复合同。 | AC-01/02/03 |
| SD-02 | add | docs/specs/ui/map-chart.md | 记录离线区域统计包 `map_chart` 0.1.0、151 色阶依赖、ID 精确关联与受控操作。 | AC-01/02/03 |
| SD-03 | modify | auto-charts/docs/specs/charts/basic-capabilities.md | 登记 AutoCharts 离线地理统计入口 `"Map"` 页签、`POST /api/v1/map/geojson`、文本 ID 映射、缺测和错误。 | AC-04/05 |

## 6. 测试设计与实测收据

| 用例 / 门 | 实测命令与结果 |
| --- | --- |
| V-01/02/03 Rust 组件与包门 | `cargo test -p auto-ui-tools --test map_view_component -- --test-threads=4`: **5/5 passed** (`3.07s`)；`cargo test -p auto-ui-tools --test map_chart_package -- --test-threads=4`: **3/3 passed** (`22.30s`)；`cargo test -p auto-ui-tools --test chart_widgets_package -- --test-threads=4`: **16/16 passed** (`100.54s`)。 |
| V-04 AutoCharts 离线消费与回归 | 21 `.at` vendor 文件 SHA-256 逐字节一致（`checked=21, mismatches=0`）；`python tests/basic/probe_map.py --rebuild-vue`: **pass** (`38.461s`, `vue_e2e: true`, `external_requests: 0`)；`python tests/ace_acceptance.py`（solo, `AUTO_UI_TOOL_BIN`）: **5/5 OK** (`60.606s`)。 |
| Track 1 Win Native VM & PLAN-140 兼容 | `verify_chart_widgets.py --backend native`: `map-chart-selection` **pass** (`7.933s`), `map-chart-reopen-negative` **pass** (`8.516s`), `map-chart-narrow` **pass** (`6.052s`)；`verify_map_view.py --backend native`: `geojson-oracle` **pass** (`3.134s`), `invalid-and-empty` **pass** (`4.195s`), `dual-map-viewport` **pass** (`4.216s`)。全部截图经视觉审阅。 |
| Track 2 Win Vue (PW + MCP) | `verify_chart_widgets.py --backend vue`: Playwright `map-chart-selection` (`1.518s`, `external_requests: 0`), `map-chart-reopen-negative` (`1.500s`), `map-chart-narrow` (`1.485s`)；MCP `map-chart-selection` (`4.720s`, `external_requests: 0`), `map-chart-reopen-negative` (`4.138s`), `map-chart-narrow` (`3.110s`) 全过；宽/窄/深浅截图已审阅。 |
| Track 3 Linux Native (Aunix Wayland) | `aunix_wayland_suite.py --stage all`: 117 文件清单校验通过，`x11_needed: 0`，`lingering_processes: 0`，`map-chart-selection` **pass** (`3.57s`), `map-chart-reopen-negative` **pass** (`4.099s`), `map-chart-narrow` **pass** (`1.476s`) 及全部既存 `chart_widgets` / `file_dialog` 用例全过。 |
| Track 4 Linux Vue (WSL Ubuntu-22.04 PW + MCP) | `verify_chart_widgets.py --backend vue`: Playwright `map-chart-selection` (`1.584s`, `external_requests: 0`), `map-chart-reopen-negative` (`1.637s`), `map-chart-narrow` (`1.394s`)；MCP `map-chart-selection` (`4.202s`, `external_requests: 0`), `map-chart-reopen-negative` (`3.373s`), `map-chart-narrow` (`2.358s`) 全过；截图已审阅。 |

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
| --- | --- | --- |
| AC-01 | work | 正式包可解析和渲染，异根或缺依赖控制符合预期，既有消费者保持兼容。V-01（已关闭）。 |
| AC-02 | work | 所有代表性合法及异常数据按 §5 独立对账，零、缺失、边界及错误各自可观察。V-02（已关闭）。 |
| AC-03 | work | 键盘与 MCP 可按稳定 ID 操作及读回，旧修订和跨实例动作可拒绝。V-03（已关闭）。 |
| AC-04 | work | 首个消费者通过实际入口走完目标流程，源数据及输出由测试独立核对。V-04（已关闭）。 |
| AC-05 | work | 四轨和 Vue 双驱动有实际结果，无人值守可以退出重开并验证无资源残留，视觉实拍符合 §5。V-05（已关闭）。 |
| AC-06 | review | 同树独立复审，证据绑定代码、工具、产品版本及拟议 SD，重放区别性正负例。 |
| AC-07 | merge | 落主、逐仓消费版本、规范、路线和归档可对账，记录清理收据。 |

## 8. 执行步骤

使用 `D:/autostack/.wt/ui-152/{auto-ui,auto-charts}` 工作树（分支 `codex/plan-152-dev`）。

- [x] T-01 核对包和真实入口
- [x] T-02 实现组件和独立校验
- [x] T-03 接入首个消费者
- [x] T-04 完成四轨产品验收
- [x] T-05 准备交接证据和规范
- [x] T-06 独立复审
- [x] T-07 合入并归档

## 9. 复审记录

- 2026-12-07 · stage: new · PLAN-152 r1 · outcome: pass（规划交接） · next: work / T-01。
- 2026-12-09 · stage: work · T-01..T-05 完成，四轨实测与 Rust/AutoCharts 门全绿；准备 T-06 同树独立复审。
- 2026-12-09 · stage: review · PLAN-152 r1 (`auto-ui@a2d7d6ff`, `auto-charts@2c2b53d2`) · outcome: pass · T-06 独立复审通过（修复 SD-02 包依赖说明与 `v05` 重复 loop 后复审 pass） · next: T-07 合入归档与主干落地复验。
- 2026-12-09 · stage: rebase · 变基到 `auto-ui/master@6a6a49cb`（Plan 1316 已退役旧 `DynamicComponent` 单元测试与 `serve-back`）；`map_chart_package.rs` 保留重定位 Vue 生成与严格缺包门，运行时交互/状态对齐由 ACE 原生 VM 与 Vue E2E 实测复验覆盖。
