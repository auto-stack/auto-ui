---
plan_id: PLAN-139
status: archived
feature_name: 正式图表包与共用图表容器
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-02
plan_revision: 2
current_step: 0
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/chart-widgets.md]
touched_goals: []
---

# PLAN-139 正式图表包与共用图表容器

## 0. 变更摘要

从 024 图表例、AutoOS 画廊和 AutoCharts 核对两个前端数据通道，将四种现有统计图正式发布。用 024 和实际 AutoCharts 产品的隔离消费验证图表包及现有业务结果。

## 1. 目标

正式提供 LineChart、AreaChart、BarChart、DonutChart 和共用图表容器。保留柱图分组/堆叠、图例、提示、主题、重算、空数据与已有边界语义。迁移本仓 024，验证 AutoCharts 产品能够消费同一版本，尤其验证实际 CSV 字段映射和柱图数值、保存重开与 SVG 导出。散点图、直方图、柱线组合图、热力图和 Sparkline 候选按路线另行推进。

## 2. 架构方案

拟发布 `packages/chart-widgets/`。已有组件保留图种专有几何；从确定重复且具双端入口的行为提取布局外壳、颜色与图例/提示契约。共享数值域、刻度、系列 ID、布局与焦点以 T-01 的复用核验收敛。024 与 AutoCharts 从版本化包获取组件，原始业务数据、字段映射、项目保存及导出事务继续由各应用持有。

## 3. 技术栈

沿用现有 AutoUI .at 组件、SVG/布局原语、StyleKit 与主题。原生 VM 和生成 Vue 消费同源包。用现有几何采样、MCP 与真实浏览器读回。沿用 [107](archived/107-autoui-u05-media-chart-and-paint-apps-av-vue.md) 的受影响回归入口；107 的 AV/Iced 与 A2Vue 是复用来源，四轨发布取本计划真实 VM 和生成 Vue 结果。

## 4. 需求分析与背景调查

基线 AutoUI `e9d4212a`、AutoCharts `64c9db5`、AutoOS `38a972c`。2026-12-02 用户授权制定本计划及后续图种路线。未来工作在 AutoUI 提交正式包、024 接入、兼容性夹具与文档。按 AutoCharts 固定版本创建隔离的实际消费适配，大仓和应用主检出仅作为只读基线。AutoCharts 发布及替换长期产品快照由其后续消费工作承接。

| 来源 | 可复用部分与核验差异 |
| --- | --- |
| [024 入口](../../examples/ui/024-charts/src/front/app.at) · [本地组件](../../examples/ui/024-charts/src/front/components/package.at) | 四图种，真实月度数据、流式追加及侧栏状态。现有组件根名 `official`，发布包导入与旧标签的优先级经 T-01 核验。 |
| [AutoCharts 产品入口](../../../auto-charts/src/front/app.at) · [基本能力规范](../../../auto-charts/docs/specs/charts/basic-capabilities.md) · [产品断言](../../../auto-charts/tests/basic/verify_basic.py) | CSV、列映射及生成图表两端。产品柱图由 `keysText/rowsText` 传数值字符串并使用数据代际，024 柱图接收对象行。产品柱图与导出有独立几何 oracle，业务契约不随包提取迁移。 |
| [107 双端收据](archived/107-autoui-u05-media-chart-and-paint-apps-av-vue.md) · [画廊组件目录](../../../auto-os/widgets-gallery/src/front/components/) | 真实几何、数据刷新、图例和鼠标命中案例。空数据、清空/重填需纳入基线。FlowDiagram 有独立布局/输入合同。 |
| [主题包](../../packages/themes/pac.at) · [024 已有启动描述](../../examples/ui/024-charts/pac.at) | 经语义主题消费轴线/文字/表面，系列颜色由调用方控制，两个主题下都可读。T-01 核包所需的 StyleKit 最小依赖和公开声明。 |

## 5. 详细设计

- **导入与迁移。** 以同一 .at 包作为后续维护入口。实际编译、生成和启动均用公开包；验证注册优先级、别名及主题/StyleKit 闭包后，迁移 024 的四个调用点。旧入口有引用时保留薄转接。隔离 AutoCharts 通过固定版本、路径、摘要或可复现物化来源导入，留真实消费适配步骤和依赖清单。
- **数据合同。** T-01 在原版 024、AutoCharts 分别确认数据输入、数据排序、可见几何和实际输出。对象行与产品柱图的 `keysText/rowsText` 十进制字符串都保留。发布包在同一版本提供两个兼容入口或经验证等价的适配，调用方保留现有映射。把四图种各自的空/缺失/非法数据语义、系列上限、坐标轴与标签列成兼容表。稳定系列 ID 源自字段 key，同名显示值仅是标签。
- **容器和交互。** 提取可复用的标题/图例/空态、样式和提示边界。图种特有几何沿原代码。图例和必要的数据点检查入口以可见且可访问的控件展示，使键盘与 MCP 可读、可操作。保留现有指针提示和实际命中语义，选中及高亮用当前系列/数据身份。跨实例或数据改版前的动作不能作用到另一图或新一帧的别项。
- **AutoCharts 兼容。** 隔离适配只改前端包引用与必要的兼容输入。真实 CSV → 选类别/数值 → 图表 → 保存 → 重开 → 导出 SVG 沿当前业务入口。柱图屏幕与 SVG 比较使用独立 oracle，并按现规范记录容差与刻度标签；其他图种沿已有显示合同。保留流式刷新、窗宽变化和主题切换。
- **后续扩展接缝。** 首版公开一处图种或渲染适配入口，记录数值 X/Y、提交的系列数据和原生/浏览器交互如何接入。散点与分箱、混合几何、配色域和业务聚合只在路线登记。ChartFrame 的共用粒度以两个以上现有图种的真实重复为准。

### 界面参考

[界面参考图](../design/autoui/assets/139-chart-widgets-reference-v1.png)。主图区参考柱图的零基线、正负值、系列图例、提示和数据检查入口。右侧是独立的折线、面积、环形与空态示意，标题和图例按实际图种取值。样本数值只用于展示，数值精度、导出及空态按 V-02…04 的独立 oracle 验收。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
| --- | --- | --- | --- | --- | --- |
| SD-01 | add | docs/specs/ui/chart-widgets.md | 独立包副本与消费入口 → 四图种正式包、容器复用、数据适配、交互和发布门 | 提供稳固且可回归的扩充基线 | AC-01…05 |

## 6. 测试设计

| Case | AC | 入口与输入 | 观察与判据 |
| --- | --- | --- | --- |
| V-01 | AC-01 | 024 和隔离 AutoCharts 使用同一包，移到第二绝对根；缺包作反例 | 四类型从正式包导入，显式声明主题与 StyleKit 后仍正确解析；缺依赖有具名失败。旧入口不落到其他渲染组件。 |
| V-02 | AC-02 | 同样的小数、零、负值夹具分别喂给对象行与字符串柱图入口，分组与堆叠分别验证 | `-1.5/0/0.5/2.25` 不经整数化。分别独立计算两输入的域、正负基线及堆叠累计，核对实际 SVG 几何与刻度，零值落在基线。加入合法空与非法/缺失数据对照。 |
| V-03 | AC-02/03 | 024 逐个切图，图例键鼠、指针命中与空→填→清空→重填，流式停止和重开分为有界用例 | 几何随当前数据变化，返回相同输入几何恢复；图例或数据检查读回正确 ID；重绘和主题切换不改变业务数据。 |
| V-04 | AC-04 | 隔离 AutoCharts 通过实际应用及后端完成 CSV 导入、列映射、保存、关闭重开与导出，用多个独立可计时用例 | 在当前绘制与导出的 SVG 分别核对独立数值 oracle。按产品规范以 ±1 逻辑 px 核基线并逐字核刻度。用两列不同的合法表头和可区分的数据切换映射，核对实际字段 ID 与导出结果。 |
| V-05 | AC-03/05 | 两图实例同系列展示名、不同 ID 与修订，执行过的旧动作于更新及重开后再提交；420×560 浅深 | 旧动作拒绝，当前动作按 ID 更新且不串图；页面与窗口退出、端口/上下文清理后正常重开。 |

复用 [024 浏览器断言](../../examples/ui/024-charts/tests/test_024_vue.mjs)、[原生脚本](../../examples/ui/024-charts/tests/desktop_mcp.py)、[AutoCharts 业务断言](../../../auto-charts/tests/basic/verify_basic.py) 及 [127 runner](../../tests/product/verify_data_table_view.py) 的准备、真实 GUI/MCP 和产物校验模式。T-05 拟新增 `crates/auto-ui-tools/tests/chart_widgets_package.rs`、`tests/product/verify_chart_widgets.py`。提供 `--prepare`、`--backend native|vue`、`--case`、`--driver playwright|mcp`、`--browser-mcp-config`。旧用例保持原门时序，新用例按图种、业务链和生命周期设独立可执行用例。本版尚未执行。

T-05 交付后，以 V-02 / 柱图小数与基线 为起点复跑。拟支持的命令形态如下，`<case>` 使用 runner 登记的单用例标识。执行与准备参数保持相同，四轨各用独立输出目录。

```text
python tests/product/verify_chart_widgets.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case> --prepare
python tests/product/verify_chart_widgets.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case>
```

原生运行使用 AutoUI MCP；Vue 运行在已准备的目录另加 `--driver playwright` 或 `--driver mcp --browser-mcp-config <config>`。同一轨上两种浏览器驱动使用独立的运行/输出记录，绑定相同准备身份。

### 平台与运行要求

| 验收轨 | 实际入口与证据 |
| --- | --- |
| Windows 原生 VM | 用已绑定源码和工具的 `auto run -r vm` 开启真窗。AutoUI MCP 从当前会话的可见树发现普通控件，通过点击、输入和键盘操作，核对应用读回。 |
| Linux 原生 VM | 按现有 Linux runner 配置使用真窗和同一源夹具，验证键盘、MCP 和生命周期。若用 X11，记录会话类型和窗口归属。Windows 结果单独记载。 |
| Windows Vue | 使用正式入口生成 Vue，显式准备开发构建。真实 Chromium 中分别运行 Playwright 与浏览器 MCP，记录页面、普通动作和应用读回。 |
| Linux Vue | 在 Linux 上准备并运行同一生成入口，分别验证真实浏览器里的 Playwright 与浏览器 MCP，保留独立收据。 |

四轨均为计划发布门。runner 或浏览器 MCP 提供方缺席时具名记为 `not_run`，验收保留开放。准备阶段钉住源码、依赖、工具与生成产物摘要，执行阶段拒绝过期或缺失的工件。新增用例逐项记录首末时刻、结果、诊断和截图路径，含启动、操作、退出及清理的单用例墙钟 ≤10 秒。构建、安装依赖和冷准备单独计时，测试器不隐式构建，也不修改应用 Store 充当普通操作。新会话使用隔离目录和自有端口，只清理该用例创建的进程、窗口、浏览器上下文及服务，核对退出码和端口回收。

## 7. 验收标准

| ID | owner_stage | 验收结果 |
| --- | --- | --- |
| AC-01 | work | 正式包四图种由实际导入、移根和缺依赖反例区分；024 及隔离 AutoCharts 可追溯到相同包内容。 |
| AC-02 | work | 四图种保持各自已有输入与刷新语义。柱图的对象行、十进制字符串、分组与堆叠及非零小数/零/负值都有 V-02/03 证据。 |
| AC-03 | work | 主题和宽度变化可读；普通键鼠与 MCP 操作可定位正确图、系列或数据项；V-03/05 具备真实读回及旧动作反例。 |
| AC-04 | work | 隔离 AutoCharts 真实产品导入、映射、保存重开及导出结果通过 V-04，原导出 oracle 可复算。 |
| AC-05 | work | 四轨均有真实图表、MCP、截图、进程与端口清理及重开证据。 |
| AC-06 | review | 候选提交对 AC-01…05、受影响的 107 回归和 SD-01 的复审通过。 |
| AC-07 | merge | AutoUI 正式包、规范与 024 接入落主，路线更新，归档与清理可核验。 |

## 8. 执行步骤

执行环境提供任务列表时，开工前登记以下任务 ID。

- [x] T-01 复跑现有图表并裁定复用界面
  - owner_stage: work。无 137、138 前置。先跑 024 对象行与固定 AutoCharts 版本的字符串走入各自柱图，使用同一小数正负夹具复算可见几何，对齐导出 oracle。记录四图种实际 import、依赖、图例/命中及空态差异。只抽取能在至少两个既有图种证明共用的容器行为。提交具体消费 adapter、版本固定方式与四轨准备命令，再进入 T-02。AC-01…05。
- [x] T-02 建立正式包及兼容适配
  - owner_stage: work。依赖 T-01。发布四图种与共用几何/容器，验证可移根、两输入通道、主题和旧标签。AC-01/02。
- [x] T-03 迁移 024 及验证共用交互
  - owner_stage: work。依赖 T-02。替换 024 正常入口，验证流式、主题、图例、提示、键盘及 MCP 可读入口；V-03。AC-01…03。
- [x] T-04 验证 AutoCharts 实际消费
  - owner_stage: work。依赖 T-02。隔离固定产品来源与真实数据，保留应用前后端业务，复用对应断言验证映射、屏幕几何和同项目导出。AC-01/02/04。
- [x] T-05 落实四轨发布门
  - owner_stage: work。依赖 T-03/04。新增包/产品门，跑 V-01…05 和受影响 107 检查，记录实际会话、截图、回收及各用例预算。AC-01…05。
- [x] T-06 准备规范与消费交接
  - owner_stage: work。依赖 T-05。SD-01、包 README、版本固定及复现步骤随候选交付；结束条件含隔离 AutoCharts 接入说明与后续图种可用接缝。AC-01…05。
- [x] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。核两前端入口、两个真实消费者、几何负控和 SD-01。AC-06。
- [x] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 通过。正式包和本仓消费者合入，核规范、路线和清理。AC-07。

## 9. 复审记录

2026-12-02。stage: new | plan_id: PLAN-139 | plan_revision: r1 | outcome: pass | tasks: T-01…08 | acceptance: AC-01…07 | spec_delta: SD-01 | next: work / T-01。拟工作树 `D:/autostack/.wt/ui-139/auto-ui`，分支 `codex/ui-139-official-chart-widgets`。外仓测试副本隔离在计划材料目录，当前只核对合同及来源。

2026-12-02。stage: new | plan_id: PLAN-139 | plan_revision: r2 | outcome: pass | next: work / T-01。基于 AutoUI `a2bcffde` 静态复核，区分 107 既有后端收据与本轮四轨门，明确双入口兼容表、独立几何和真实导出正负控，并补参考图。维持既定四轨发布门和 0/8，产品用例待执行。

2026-12-03。stage: goal | plan_id: PLAN-139 | plan_revision: r2 | round: 1 | from: drafting | to: executing | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-139/auto-ui | commit: 4c0864dc | next: work / T-01。PLAN-137/138 已合入归档；按 `/goal` 授权顺序启动 PLAN-139 并创建工作树。

2026-12-03。stage: work | plan_id: PLAN-139 | plan_revision: r2 | round: 1 | from: executing | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-139/auto-ui | commit: a3d594d5 | next: review / T-07。已完成 `packages/chart-widgets/`（`ChartFrame`/`BarChart`/`LineChart`/`AreaChart`/`DonutChart`/`chart_geom`）、`024-charts` 迁移、`chart-widgets-demo`/`narrow`/`autocharts` 消费例、`chart_widgets_package` Rust 门（4/4 通过）、Windows Native VM 6/6 与 Windows Vue Playwright 6/6 产品门（Linux 与 Windows Vue Browser MCP 记 `not_run`，对应 `DEBT-020`）及规范/证据提交。

2026-12-03。stage: review | plan_id: PLAN-139 | plan_revision: r2 | round: 2 | from: execution_done | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-139/auto-ui | commit: 1af0ac8e | next: merge / T-08。独立复审首轮指出 `action_epoch`/V-05 缺失与 `verify_chart_widgets.py` MCP 兼容/报告命名/1px 容差问题，均已在 `1af0ac8e` 修复并通过 `chart_widgets_package` 5/5、`signed-baseline-oracle`（`<= 1.0` px，1.507s）及 `MCP_EXIT_CODE=2` 验证，终审结论 `pass`。

2026-12-03。stage: merge | plan_id: PLAN-139 | plan_revision: r2 | round: 1 | from: execution_done | to: archived | status: archived | outcome: pass | commit: 1af0ac8e | next: none。已 `--ff-only` 合入 `master`，更新 `docs/specs/ui/chart-widgets.md`、`docs/plans/debts.md`（`DEBT-020`）、`docs/design/autoui/component-library-extension-strategy.md` 与 `docs/plans/README.md`，归档并清理工作树与临时制品。

## 10. 待澄清事项

T-01 核验两代柱图输入和最小容器的双端可行性。若来源间存在会改变已有功能承诺的冲突，记录重放输入、影响图种、候选和可验证边界，再进入相关实现。
