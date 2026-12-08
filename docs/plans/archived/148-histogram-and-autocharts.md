---
plan_id: PLAN-148
status: archived
feature_name: Histogram 直方图与 AutoCharts CSV 分布
author: [Codex]
created_at: 2026-12-07
updated_at: 2026-12-08
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [PLAN-139, PLAN-147]
supersedes_spec_components: [docs/specs/ui/chart-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-148 Histogram 直方图与 AutoCharts CSV 分布

## 0. 变更摘要

2026-12-07 r1。从组件库扩展路线建立实施合同，挂接已有的 ImageGen 参考图。当前 drafting 0/7。

## 1. 目标

在 AutoCharts 导入真实 CSV 后选一个数值列，按箱数或箱宽查看频数分布，可选箱并核对区间与计数。支持保存、删源重开及导出独立 SVG。

## 2. 架构方案

复用 147 的连续数值轴规则与十进制字符串通道、139 的图表框和矩形绘制思路。应用持有 CSV、分箱参数和工程，包提供直方图、可核验的分箱结果与受控选择。 Histogram 先于其余共享 AutoCharts 前后台写面的计划落地。

## 3. 技术栈

AutoLang `.at`、包严格解析、语义主题与 SVG，跨 Native VM 和生成的 Vue。复用现有图表和地图 runner 的准备、交互和收据方式。正式消费沿 AutoCharts 本地 VM HTTP 后端和现有读写边界。

## 4. 需求分析与背景调查

- 用户于 2026-12-07 授权为剩余图表立项及挂参考图。实施使用 AutoUI 和 auto-charts 两个仓库内的限定写面、例程和门禁。
- AutoUI 观察基线 `385d2f47` 已包含 139 及 147。147 的交付为 AutoUI `d74cf9c3`、AutoCharts `8897f2c`。在 AutoUI 复用 `ChartFrame`、`chart_geom`、`crates/auto-ui-tools/tests/chart_widgets_package.rs` 及 `tests/product/verify_chart_widgets.py`。147 记录了 Windows/Linux 各自的 Native MCP 和 Vue 双驱动环境。跟踪依赖和优先级见 [strategy §3.6](../design/autoui/component-library-extension-strategy.md#36-图表扩展顺序)。[ChartWidgets 正式规范](../specs/ui/chart-widgets.md) · [139](archived/139-official-chart-widgets.md) · [147](archived/147-scatter-chart-and-autocharts.md)
- AutoCharts `e68bd20`，147 接入版本 `8897f2c` 已在其主线。`src/front/app.at` 提供 CSV 与散点列映射，`src/back/chart_project.at` 的 `validate_scatter_rows`、`render_scatter_svg` 及 `write_with_backup` 是校验、出图和事务范例。沿用 `tests/basic/verify_basic.py`、`tests/basic/probe_scatter.py` 的实际前端和服务路径。 [AutoCharts 基础能力](../../../auto-charts/docs/specs/charts/basic-capabilities.md)

## 5. 详细设计

| 契约 | 首版行为 |
| --- | --- |
| 输入与分箱 | 沿原数值列校验和 10,000 行预算。空或非法数值按原行列错误拒绝，保留最后有效图。箱数与正箱宽互斥，箱数为 1…100。箱宽模式以有效样本最小值为起点，末箱覆盖最大值，超过 100 箱具名拒绝。普通箱左闭右开，唯一最后一箱含右边界。相同值以 147 的单值扩域规则生成可读域。每箱计数总和等于有效样本数。十进制边界使用规范化比较，避免二进制累加导致 0.3 一类值落错箱。 |
| 交互及持久化 | 稳定箱 ID 随数据/分箱修订变化，键盘与 MCP 读回箱界、端点归属及计数。新的直方图类型保留内嵌字符串单元及参数，旧 v1 柱图和 v2 散点项目继续原分支。后台 SVG 复用现有写入事务，频数与几何由独立校验对照屏幕/导出。 |
| 公共状态 | 数据由调用方提供，普通键盘、可见控件和 MCP 共用同一路径。动作和读回绑定实例、数据修订和业务 ID。有效清空、非法输入、重开和并行实例分别有可观察结果。保留现有图种输入和严格依赖解析。 |

新增 `packages/chart-widgets/histogram.at`。AutoCharts 接入 `src/front/app.at`、`src/back/api.at` 和 `src/back/chart_project.at`。 T-01 依据真实工具与接口冻结属性、事件、工件范围及资源边界。跨仓接入固定包版本和摘要，消费仓以发布源同步固定副本。

### 界面参考

[Histogram 界面参考图](../design/autoui/assets/chart-histogram-reference-v1.png)。参考连续区间、等宽相邻箱、选区提示及底部数据状态。图中的 Skipped rows 是视觉示意，产品首版对坏数值报告行列并保留上一张图。 以宽窗、420×560 窄窗及浅深主题实拍核对内容可读、焦点可见且操作可达。[图稿与生成提示](../design/autoui/assets/chart-extension-reference-prompts.md)

### 规范增量

| delta_id | 动作 | 规范目标 | 新合同 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | docs/specs/ui/chart-widgets.md | 登记单列频数与分箱参数、型别兼容和 SVG 事务。 | AC-01/02/03 |
| SD-02 | modify | auto-charts/docs/specs/charts/basic-capabilities.md | 登记单列频数与分箱参数、型别兼容和 SVG 事务。 | AC-04/05 |

合入时更新 strategy 中对应条目的交付版本和平台证据。规范增量由独立复审确认后沉淀。

## 6. 测试设计

以下是拟执行用例。独立校验从输入和预期公式计算结果，读取实际场景、几何或文件校验。

| 用例 | 工作任务与验收 | 入口与可观察判据 |
| --- | --- | --- |
| V-01 严格包与回归 | T-02 · AC-01 | 实际严格解析后生成并装载，缺依赖具名失败。运行 `cargo test -p auto-ui-tools --test chart_widgets_package`，核已有图种继续可用。 |
| V-02 边界与计数 | T-02 · AC-02 | 样本 `0, 0.1, 0.2, 0.3, 0.4`，域 `[0,0.4]`、箱宽 `0.2` 时计数 `[2,3]`。加入负数、全同值、空数据、非法参数、最大行数及最后一行扩域，独立 Decimal 校验每箱及总和。 |
| V-03 区间选择 | T-02/T-04 · AC-03 | 用键盘和 MCP 分别选中末箱，读到 `[0.2,0.4]` 和 `3`，换箱宽后旧 ID 不能改当前选中。 |
| V-04 产品往返 | T-03/T-04 · AC-04 | 真实 CSV→选列→保存→删 CSV→重开→SVG，逐箱核区间和高度。坏数值显示行列，导出失败保全原文件，旧 v1/v2 工程可重开。 |
| V-05 视觉与无人值守 | T-04 · AC-05 | 以真实界面、状态读回、窄窗主题截图及异常退出后的重开验收，核对本次会话的进程、端口与临时数据回收。 |

Windows Native VM 和 Linux Native VM 分别用 Native MCP。Windows Vue 和 Linux Vue 分别跑 Playwright 普通操作与浏览器 MCP。沿 147 的 WSL Ubuntu + Linux 显示会话、浏览器 MCP 和 runner 配方重新核工具身份与结果；四轨均以本计划的源和产物为准。

扩展 `tests/product/verify_chart_widgets.py`，沿 `--prepare` 钉住源码、依赖、输入和生成物。执行阶段用 `--backend native|vue` 与 `--case`，Vue 实测 `--driver playwright|mcp`，MCP 提供方通过 `--browser-mcp-config` 固定。用例由正常前台入口交互，MCP 发现并读回当前实例对外状态，独立核定数值或工件，截图作视觉证据。隔离各轨数据目录、前后台/MCP 端口、浏览器上下文与临时文件。构建和安装单独计时，每个测试目标用例的启动、操作、退出和清理延续 147 的 ≤10 秒门槛。缺 runner、MCP 提供方、超时、过期制品或空跑，记录具名原因，保持相应门开放。

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
| --- | --- | --- |
| AC-01 | work | 正式包可解析和渲染，异根或缺依赖控制符合预期，既有消费者保持兼容。V-01。 |
| AC-02 | work | 所有代表性合法及异常数据按 §5 独立对账，零、缺失、边界及错误各自可观察。V-02。 |
| AC-03 | work | 键盘与 MCP 可按稳定 ID 操作及读回，旧修订和跨实例动作可拒绝。V-03。 |
| AC-04 | work | 首个消费者通过实际入口走完目标流程，源数据及输出由测试独立核对。V-04。 |
| AC-05 | work | 四轨和 Vue 双驱动有实际结果，无人值守可以退出重开并验证无资源残留，视觉实拍符合 §5。V-05。 |
| AC-06 | review | 同树独立复审，证据绑定代码、工具、产品版本及拟议 SD，重放区别性正负例。 |
| AC-07 | merge | 落主、逐仓消费版本、规范、路线和归档可对账，记录清理收据。 |

## 8. 执行步骤

在 harness 有原生 TODO 时登记 T-01…07。拟使用 `D:/autostack/.wt/ui-148/auto-ui` 和同组 `auto-charts` 树，分支 `codex/plan-148-dev`。T-01 核实际基线。

- [x] T-01 核对包和真实入口
  - `owner_stage: work`。核对 §4 前置与公共文件归属，冻结 `chart_widgets` 0.3.0 快照、`HistogramChart` 定点整数分箱与 revision 门控契约、AutoCharts `schema_version=3` 工程及 `/api/v1/histogram/{validate,bins,save,export}` 端点契约；经 PLAN-154 解除 master ACE MCP 与 A2TS 回归阻塞。AC-01…05。
- [x] T-02 实现组件和独立校验
  - `owner_stage: work`。依赖 T-01。新增 `packages/chart-widgets/histogram.at`、扩展 `chart_geom.at`（`dec_probe`/`dec_mant`/`idiv` 倍增折半与 `< b*10` 快路径/`dec_edge_label`/`fmt_scaled`）、升级包版本至 `0.3.0`，修复 13 处 SVG 连字符属性并新增 `examples/chart-widgets-histogram` 与 `chart-widgets-narrow` Histogram 模式；`chart_widgets_package` 10/10 连续两次稳定通过（含 `v09` oracle、`v10` 双实例/过期 revision）。AC-01…03。
- [x] T-03 接入首个消费者
  - `owner_stage: work`。依赖 T-02。同步 `chart_widgets` 0.3.0（11 文件 SHA-256 逐字节一致）至 `auto-charts/vendor/chart_widgets/`；扩展 `src/back/{api.at,chart_project.at}` 与 `src/front/app.at`（修复 `histDraftMode` 与 `OpenProject` 缺省键校验）；`probe_histogram.py` PASS 17.402s、`probe_scatter.py` PASS 0.707s、`verify_basic.py --profile vue` 32/0 PASS（含 v1 柱图、v2 散点、v3 直方图往返、坏列/负宽/`err_too_many_bins` 保全及 SVG ±0.01px）。AC-04。
- [x] T-04 完成四轨产品验收
  - `owner_stage: work`。依赖 T-02/03。扩展 `verify_chart_widgets.py`（`histogram-selection`、`histogram-reopen-negative`、`narrow-visual`）、`prepare_autoui_linux.py`、`aunix_wayland_suite.py`：
    - **Win Native ACE + AutoUI MCP**：6/6 PASS（`histogram-selection` 2.858s、`histogram-reopen-negative` 6.223s、`narrow-visual` 4.037s、`scatter-selection` 2.842s、`four-charts` 4.138s、`exit` 3.643s，0 残留）。
    - **Win Vue A2TS（Playwright + `@playwright/mcp@0.0.86`）**：Playwright 4/4 PASS（1.527s–2.126s，420×560 浅/深无溢出）；Browser MCP 2/2 PASS（`histogram-selection` 6.283s、`narrow-visual` 4.812s）。
    - **Linux Native Wayland（Aunix `visus@192.168.29.131`，PLAN-153 Zig 交叉编译）**：`manifest_sha256=2e4ba3e7...`，`admit`/`elf`(0 X11)/`smoke`(1.484s)/`negative`(3/3)/`product` 10/10 PASS（0.576s–4.668s，0 残留）。
    - **Linux Vue（WSL Ubuntu-22.04，Zig glibc-2.35 `auto-ui-tool` + Playwright & `@playwright/mcp@0.0.86`）**：Playwright 2/2 PASS（1.782s–1.836s）；Browser MCP 2/2 PASS（3.992s–4.390s）。AC-03…05。
- [x] T-05 准备交接证据和规范
  - `owner_stage: work`。依赖 T-04。核对 SD-01（`docs/specs/ui/chart-widgets.md`）与 SD-02（`auto-charts/docs/specs/charts/basic-capabilities.md`），清理工作树临时目录并分别提交 `auto-ui@ccb8c1df`、`auto-charts@1d893e9`。AC-01…05。
- [x] T-06 独立复审
  - `owner_stage: review`。依赖 T-05。独立只读复审代理（`c9a46f54`）在 `auto-ui@ccb8c1df`、`auto-charts@1d893e9` 给出 `pass`：工作树全净、11 文件 SHA-256 逐字节一致、0 下划线 SVG 属性、AC-01..05 代码/单测/四轨收据/SD-01..02 全齐，零 workaround/TODO。AC-06。
- [x] T-07 合入并归档
  - `owner_stage: merge`。依赖 T-06 通过。`auto-ui` 变基到 `188c1589` 后 `--ff-only` 落地 `master@69547200`；`auto-charts` `--ff-only` 落地 `main@1d893e9`；更新 strategy §3.6/§7 并归档本计划至 `docs/plans/archived/148-histogram-and-autocharts.md`，清理 `D:/autostack/.wt/ui-148`、`plan-artifacts/plan-148` 及 WSL/Aunix 临时目录。AC-07。

## 9. 复审记录

2026-12-07 · stage: new · PLAN-148 r1 · outcome: pass（规划交接） · next: work / T-01。已核现有源码、参考图入口及任务/验收对应，产品测试待实施。
2026-12-08 · stage: review | plan_id: PLAN-148 | reviewer: 独立只读复审代理 (c9a46f54) | reviewed_commit: auto-ui@ccb8c1df, auto-charts@1d893e9 | outcome: pass | acceptance_results: AC-01..AC-06 pass | findings: 无 | next: merge / T-07。
2026-12-08 · stage: merge | plan_id: PLAN-148 | outcome: pass | landed: auto-ui master=69547200 (ff-only), auto-charts main=1d893e9 (ff-only) | archived: docs/plans/archived/148-histogram-and-autocharts.md | cleanup: D:/autostack/.wt/ui-148 & plan-artifacts/plan-148 removed。

## 10. 待澄清事项

- T-01 由 AutoUI 与 AutoCharts owner 冻结共享几何接缝、分箱参数字段和新类型工程存储分支，以旧项目兼容及边界用例为关闭条件。
- T-01 重新确认 147 的平台运行器与 MCP 提供方。实施人员记录具名缺口，AC-05 由实际四轨收据关闭。
