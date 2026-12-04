---
plan_id: PLAN-147
status: archived
feature_name: ScatterChart 散点图与 AutoCharts CSV 双列映射
author: [Codex]
created_at: 2026-12-04
updated_at: 2026-12-04
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [PLAN-139]
supersedes_spec_components: [docs/specs/ui/chart-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-147 ScatterChart 散点图与 AutoCharts CSV 双列映射

## 0. 变更摘要

2026-12-04 r1。扩展 PLAN-139 的正式图表包。AutoCharts 以真实 CSV 导入、X/Y 数值列映射、图上数据点检查、保存重开与独立 SVG 导出作为首个产品接入。实施顺序和界面图见 §5。状态为 drafting 0/8。

## 1. 目标

用户从 AutoCharts 的普通入口导入 CSV，分别选择 X、Y 两个数值列，在连续坐标上看到每条记录。键盘和 MCP 可选择同一个数据点并读回其原始数值。保存后移走源 CSV 仍可重开，导出的 SVG 与屏幕按同一数值规则绘制。旧图种、旧工程和既有柱图导出保持兼容。直方图、Sparkline、柱线组合、热力图与 MapChart 在 [strategy](../design/autoui/component-library-extension-strategy.md#36-图表扩展顺序) 接续。

## 2. 架构方案

AutoUI 在 `packages/chart-widgets/` 发布 `ScatterChart`，复用 `ChartFrame`、`chart_geom` 十进制解析和刻度辅助、语义主题与 SVG 容器。沿 139 的字符串单元格通道处理十进制。AutoCharts 提供 CSV 解析、映射校验和工程/导出事务，通过固定正式包依赖渲染。共用坐标规则收在图表包内，应用端负责数据及写入。选点结果由应用读回，视觉焦点与业务选择分别可观察。

## 3. 技术栈

沿用 AutoLang `.at`、Native VM 与生成的 Vue、组件包严格解析、SVG。Native 使用现有 MCP surface，Vue 用 Playwright 做 DOM 与普通用户操作对照，另经浏览器 MCP 跑同一验收。AutoCharts 继续使用项目的本地 VM HTTP 后端。

## 4. 需求分析与背景调查

- **授权及写面**。本轮授权为建立 147、生成参考图与更新路线。后续实施范围为 AutoUI 正式包/示例/门禁与 AutoCharts 独立消费仓的最小接入、对应规范和测试。按实际需要采用现有发布方式或逐文件可核的固定快照，T-01 冻结方式。
- **AutoUI 基线**。`b0a4cb12` 上已包含 [139 正式交付](archived/139-official-chart-widgets.md)（`1af0ac8e`）。[ChartWidgets Spec](../specs/ui/chart-widgets.md) 明确 `ChartFrame`、四图种与双输入。现有 `crates/auto-ui-tools/tests/chart_widgets_package.rs`、`tests/product/verify_chart_widgets.py` 和 `examples/chart-widgets-autocharts/` 可复用。最后一项是隔离示例，其状态与导出标记不能作为正式产品写入证据。
- **AutoCharts 基线**。`64c9db54e75c016673733adfcfa8efd0cbbffc2e` 的 `pac.at` 尚未声明 `chart_widgets`，`src/front/components/` 内有原四图种。`src/front/app.at` 经 `/api/v1/validate|save|project_get|export` 走真实本地服务。后端 `src/back/api.at` 和 `chart_project.at` 持有校验、`schema_version=1` 工程、`render_bar_svg` 与事务写入；`src/back/csv.at` 持有 CSV 解码。参见 [数据与工程规范](../../../auto-charts/docs/specs/charts/basic-capabilities.md) · [独立运行规范](../../../auto-charts/docs/specs/charts/standalone-runtime.md)。
- **现有边界**。VM 应用到组件的对象小数可能丢失，产品验收走 `rows_frag` 的原始字符串，组件用 `parse_decimal`。保持旧 CSV 结构、拒绝式预算（10 MiB、10,000 行、64 列、数值绝对值小于 10,000,000）与单元格错误行列。DEBT-020 记录 Linux 两轨与 Vue 浏览器 MCP 未执行；其收据只作平台环境的排查输入。本计划的四轨需要实际结果。[DEBT-020](debts.md#debt-020-chartwidgets-的-linux-平台验收与-vue-浏览器-mcp-驱动)

## 5. 详细设计

| 面 | 首版合同与所有权 |
|---|---|
| 正式包和输入 | 在现有 `chart_widgets` 包新增组件。产品入口传字符串表头/列键及行，轴按去重后的稳定列键绑定。AutoCharts 提交两列且列键不同，可交换 X/Y。每一行生成一个点，数据集修订内用行 ID 识别，同 X 或同坐标均保留独立点。产品首版单系列，系列分组条件在有消费者时单独设计。 |
| 数值与几何 | 双轴使用连续线性投影，域默认取各轴数据最小/最大值，任一轴同值时以 `max(1, abs(value)×0.01)` 对称扩域。沿现有十进制规则显示轴标签和提示，非法或缺失数值由产品按原错误合同拒绝并反馈行列。组件可用合法空数据渲染空态。 |
| 交互与可访问性 | 可见点、键盘导航和 MCP 都走同一选择请求，携带组件实例、数据修订及点 ID。受控值回传后显示选中，清空可键盘/MCP 触发。重复坐标默认按稳定顺序命中，键盘/MCP 在重叠点之间仍能区分。数据替换或重开时重建动作身份，旧动作和跨实例动作失效。点提供可访问名称和原 X/Y 字符串，避免按像素或点的当前索引定位。 |
| 工程与导出 | 以现有 POST 入口加入散点的独立映射分支。旧 v1 文档按原柱图合同读写；散点工程持久化种类、两列稳定键和全量内嵌数据，T-01 冻结新版本字段及旧版读入分支。坏映射保留最后有效图和工程。SVG 沿现有后端写入事务与 XML 转义，绑定已验的当前图种和映射或相应保存快照。屏幕和导出优先共用纯几何，若构建接线需独立适配，则由同一几何合同和独立 oracle 同时核对两条产线。 |
| 适用规模 | 沿用现有产品 CSV 预算，末尾数据须参与值域；10000 行能力在 T-01 探针确定 SVG/MCP 的批量呈现及键盘/语义访问方式。不静默截断、合并或丢弃合法点。若已支持输入无法满足合同，记录实测边界，归依赖 owner 或由用户裁定范围，保持验收开放。 |

建议沿 `keysText` / `rowsText` 增添 `xKey`、`yKey`、`datasetRevision`、`selectedId`，两轴可读名称由列映射提供。选择请求建议命名 `pointSelectionRequested`，以空 ID 表示清除，用户动作和程序回灌分别传递。T-01 以严格包探针核实现有属性类型、事件和 MCP 适配，再冻结实际拼写。标记样式和内部几何表示为组件内部选择。

### 界面参考

[ScatterChart 界面参考图](../design/autoui/assets/147-scatter-chart-reference-v1.png)。左侧是 X/Y 双列映射，右侧是单系列连续坐标，重点参考数据点焦点环、原值提示，以及下方可读回并清除的选中详情。图稿数值用于示意，实际坐标按 V-02 校验。窄窗将列映射移至图上方，支持键盘操作和可读刻度。按 420×560、浅色和深色实拍核验，一并核无水平溢出。后续图稿见 [图表参考图与提示](../design/autoui/assets/chart-extension-reference-prompts.md) 及 strategy §3.6。

### 规范增量

| delta_id | 动作 | 目标 | 前后规则与理由 | 验收 |
|---|---|---|---|---|
| SD-01 | modify | docs/specs/ui/chart-widgets.md | 增加 ScatterChart 的对外输入、线性坐标、选择和平台接缝，记录图表包的适用版本。 | AC-01/02/03/05 |
| SD-02 | modify | auto-charts/docs/specs/charts/basic-capabilities.md | 登记双列映射、工程旧版兼容、新类型保存/重开及 SVG 合同与失败保全。 | AC-04/05 |

## 6. 测试设计

各用例待执行。以生产端入口、当前场景结果和落盘工件为证据。纯 Rust 或 HTTP 用例验证数值与错误分类，产品验收仍从普通前台操作进入。

| 用例 | 验收 / 工作任务 | 输入、操作与独立判据 |
|---|---|---|
| V-01 包入口与旧消费者 | AC-01 · T-02/T-05 | 严格解析正式包，异根重建和去依赖负控；139 的四图和真实旧工程继续接受原输入。运行现有 `cargo test -p auto-ui-tools --test chart_widgets_package` 与 139 相关用例。 |
| V-02 连续坐标 | AC-02 · T-02/T-05 | CSV 数值对 `(-0.5,2),(0.25,-1),(0.25,1),(1.5,0)` 经真实列映射，独立算出 X 归一坐标 `0,0.375,0.375,1`，Y 从顶部归一坐标 `0,1,1/3,2/3`。逐点核 SVG/场景几何、轴标题、原值与计数。增加非等距 X、同值轴、精确重叠、空态、负数和小数、置换轴将结果转置的控制。另在上限夹具末行放域极值，验证各数据都进入几何。屏幕容差使用 ≤1 逻辑像素、SVG ≤0.01 逻辑像素，沿 AutoCharts 原验法。 |
| V-03 普通操作与 MCP | AC-03 · T-03/T-05 | Tab 到图表，方向键选择顺序、Enter 提交、清空；MCP 从当前实例发现点 ID 并选择同一项。断言可见详情、选中状态和原始 X/Y。用同 X、完全同坐标、两实例、交换列之后和关闭重开后的旧动作做负控；旧动作不得改当前选中或业务状态。 |
| V-04 真实 AutoCharts 往返 | AC-04 · T-04/T-05 | 从独立数据根导入 Unicode/空格 CSV、使用真实设置 X/Y，保存 Unicode 工程、退出、移除源 CSV 再重开并导出独立 SVG。核项目文件内嵌原始两列和有效映射；用独立 XML/几何校验验证真实落盘结果。对坏 X、坏 Y、重复列、写入拒绝和修复重试分别断言分类、旧图/旧工件保全。打开旧 v1 柱图验证原数据、原 SVG 和工程写入语义。 |
| V-05 平台、视觉与无人值守 | AC-05 · T-05 | 逐轨从真正包和产品运行 V-01…04 的适用格，捕获宽窗、420×560 浅/深、选中及空态截图。核进程和端口回收、错误退出再开、缺少 runner 时明确不可通过。 |

| 验收轨 | 实际入口及操作面 |
|---|---|
| Windows Native VM | VM 窗口和真实本地服务，产品 launch 启用 `AUTO_VM_WITH_HTTP=1`，Native MCP 驱动。 |
| Windows Vue | 生成并启动真实浏览器与本地服务（`AUTO_BACKEND_IMPL=vm`），分别录制普通操作 Playwright 和浏览器 MCP。 |
| Linux Native VM | 项目 Linux 发行版的可显示会话，执行与 Windows Native 同一夹具和 Native MCP 结果；T-01 探明实测启动器。 |
| Linux Vue | 项目 Linux 发行版上运行真实浏览器、本地服务、Playwright 与浏览器 MCP，四轨分别出收据。 |

复用 `tests/product/verify_chart_widgets.py` 的准备、适配器与退出逻辑，以及 AutoCharts 的 `tests/basic/verify_basic.py --profile vm|vue` 和 `tests/basic/probe_api.py` 的实际产品启动和校验。新增散点场景由 T-05 冻结或扩展现有 runner，保留 `--prepare`、`--backend native|vue` 与 Vue `--driver playwright|mcp --browser-mcp-config` 的等价操作，记录实际工具版本与命令。测试用单独 `AUTO_CHARTS_DATA`、前后端端口、MCP 端口、浏览器上下文和显示会话。准备绑定源码、依赖、fixture 与工具版本；运行拒绝过期工件，不隐式构建。真实焦点/MCP 操作后读回，截图是附证。每个新增产品用例计时含启动、操作、退出与回收，沿路线 ≤10 秒，编译安装单独计时。用例收尾只回收自身资源，验证端口释放。缺 runner、无浏览器 MCP、超时或空跑记具名失败/`not_run`，保留发布门。

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
|---|---|---|
| AC-01 | work | 正式 `chart_widgets` 可异根消费，缺包有具名错误，原四图行为和规范有效。V-01。 |
| AC-02 | work | 两个连续轴的数值、舍入与几何通过独立计算，对重复或重合坐标保留数据点，对空/非法输入正确分流。V-02。 |
| AC-03 | work | 普通键盘与 MCP 用同样的稳定 ID 完成点选择、清除并读回真实数据，旧/跨实例动作失效。V-03。 |
| AC-04 | work | AutoCharts 的真实 CSV 双列流程、旧工程、散点保存重开、独立 SVG 和失败保全验收通过。V-04。 |
| AC-05 | work | 四个 Windows/Linux × Native/Vue 轨实际通过，Vue 两驱动均有结果。真实截图与退出复开可查，计时和隔离符合 §6。V-05。 |
| AC-06 | review | 在同一实施树独立复核版本、依赖、用例与可区分反例，确认 SD-01/02。 |
| AC-07 | merge | AutoUI 包与 AutoCharts 固定消费版本均进入各自主线，规范、路线和归档一致，交付与清理收据可追溯。 |

## 8. 执行步骤

在当前 harness 提供原生 TODO 时登记 T-01…08。意向实施树 `D:/autostack/.wt/ui-147/{auto-ui,auto-charts}`，两仓分支 `codex/plan-147-dev`，实际基线和工具身份由 T-01 记录。

- [x] T-01 固定包、平台和产品契约
  - `owner_stage: work`。已于 `D:/autostack/.wt/ui-147/{auto-ui,auto-charts}`（分支 `codex/plan-147-dev`，基线 `6540e53c` / `64c9db54`，只读依赖 worktree `auto-lang@837f778596`、`auto-web@5d97406`、`auto-down@680255b`）完成探针并冻结契约：`chart_widgets` 0.2.0 固定版本快照接入（`vendor/chart_widgets`）、`ScatterChart` 连续线性投影与 revision 门控选择契约、AutoCharts `/api/v1/scatter/*` 与 v2 工程/SVG 导出契约；139 基线 `cargo test -p auto-ui-tools --test chart_widgets_package` 5/5 通过。本机 Windows Playwright 可用，但缺少 Linux runner 与 Vue 浏览器 MCP 提供方（同 DEBT-020）。
- [x] T-02 新增 ScatterChart 与几何验证
  - `owner_stage: work`。依赖 T-01。新增 `packages/chart-widgets/scatter_chart.at`、扩展 `chart_geom.at`（`scatter_pad`、`fmt_coord2`）、升级包版本至 `0.2.0`；在 `crates/auto-ui-tools/tests/chart_widgets_package.rs` 新增 `v06_scatter_chart_continuous_geometry_and_edge_cases` 验证 `(-0.5,2),(0.25,-1),(0.25,1),(1.5,0)` 精确坐标（≤0.01）、置换轴转置、同值轴对称扩域、重合点保留与空态。commit `d10c35a8`。
- [x] T-03 接入点选择与无障碍操作
  - `owner_stage: work`。依赖 T-02。`ScatterChart` 实现视觉焦点（`focusedId`）与业务选中（`activeSelectedId`）分离、`FocusPrev`/`FocusNext`/`CommitFocus`/`SelectPoint("<id>@<rev>")`/`ClearSelection(<rev>)` 过期 revision 门控；`examples/chart-widgets-narrow/src/front/app.at` 接入窄窗 `Scatter` 模式；`v07_scatter_chart_selection_focus_stale_revision_and_dual_instance` 与 `v04` 异根生成通过。commit `d10c35a8`。
- [x] T-04 接入 AutoCharts 实际流程
  - `owner_stage: work`。依赖 T-01/02。同步 `chart_widgets` 0.2.0 快照至 `auto-charts/vendor/chart_widgets` 并在 `pac.at` 声明 `dep chart_widgets`；扩展 `src/back/chart_project.at` 与 `src/back/api.at` 新增 `/api/v1/scatter/{validate,save,export}`、`schema_version: 2` 散点工程与 `render_scatter_svg`（`get_project` 兼容 v1/v2）；`src/front/app.at` 接入 `scatter-chart` 与「交换 X/Y」；`v08_autocharts_consumer_vue_codegen_with_scatter_chart` 通过（`chart_widgets_package` 8/8 通过，30.63s）。同步 SD-01/SD-02。commit `e383965`。
- [x] T-05 跑通四轨无人值守验证
  - `owner_stage: work`。依赖 T-03/04。四轨与 Vue 双驱动全部实机通过，每例 ≤10s（`auto-ui@d4c3aa14`、`auto-charts@3c7a1f5`；制品 `D:/autostack/plan-artifacts/plan-147/`）。**Windows Native MCP**（`win-native/`）：`narrow-visual` PASS 2.569s、`scatter-selection` PASS 6.9s（`stale_after_swap_rejected: true` + 选中/空态截图）、`scatter-reopen-negative` PASS 7.883s（`closed_session_action_rejected: true`、`reopened_session_clean: true`）。**Windows Vue Playwright**（`win-vue/`，py-playwright 1.64.1）：`scatter-selection` PASS 3.42s（真实键盘 `ArrowRight`×2/`Enter`/`Escape`）、`narrow-visual` PASS 1.501s（420×560 浅 `6c47e9dcd14d0199`；深色截图哈希逐次运行不稳定，不作为比对依据；Scatter 窄屏无横向溢出）。**Windows Vue 浏览器 MCP**（`win-vue-mcp/`，Playwright MCP `@playwright/mcp@0.0.86` stdio、node v25.2.1）：`scatter-selection` PASS 5.09s（`a2a4be6ce859a3ef`）、`narrow-visual` PASS 4.084s（浅 `e8a9489af3c873ba` / 深 `33b3df11c0123c2e`）。**Linux Native VM**（WSL Ubuntu-22.04.5，`linux-native/`）：`narrow-visual` PASS 3.931s、`scatter-selection` PASS 6.756s。**Linux Vue Playwright**（`linux-vue/`，WSL 同发行版、py-playwright 1.65.3、Chrome headless shell 159.0.8154.6、node v22.14.0）：`scatter-selection` PASS 3.343s（`f23649ae8a9b255f`）、`narrow-visual` PASS 1.466s（浅 `63a83dfe1d9fd2bd` / 深 `c873c2a371293b49`）。**Linux Vue 浏览器 MCP**（同发行版、`@playwright/mcp@0.0.86`）：`scatter-selection` PASS 4.424s（`b258d390eb946ece`）、`narrow-visual` PASS 4.079s（浅 `99fcc96721e017ee` / 深 `b42dcceab568a6b1`）。**AutoCharts**：`probe_scatter.py` PASS 0.771s；`verify_basic.py --profile vue` 19 passed / 0 failed；`verify_basic.py --profile vm` 39 passed / 4 failed，与基线 `64c9db54` 逐项一致。Rust 门 `chart_widgets_package` 8/8。
  - 运行前提（复现用）：debug 版工具需 `RUST_MIN_STACK=16777216`；WSL 内 npm 需 `npm_config_registry=https://repo.huaweicloud.com/repository/npm/`，`npm install` 经 `CHART_WIDGETS_NPM_TIMEOUT` 放宽；浏览器 MCP 提供方配置为 `{"command": node, "args": [<node_modules/@playwright/mcp/cli.js>, "--headless", "--browser", "chromium", "--isolated", "--output-dir", <dir>]}`（Linux 以 `--executable-path` 指向已装 chromium）。Linux `auto-ui-tool` 为本工作树在 WSL 的 ELF 构建（sha256 前缀 `33e366519eba84b1`），Linux `auto` CLI 为既有 `p084-target/debug/auto`（2026-11-14 构建）。
  - 框架修正（`d4c3aa14`）：Vue MCP 分支此前不可执行（`BrowserMcp` 缺 `working_dir`、非上下文管理器、无 `initialize` 握手、`browser_evaluate` 返回值未按 `### Result` 解析）。新增 `ChartBrowserMcp` 适配、快照 ref 发现后点击、驱动无关的 `press_key`/`focus_first_tabindex`/`emulate_dark`/`evaluate`，MCP 驱动按用例设置 420×560 或 1280×800 视口。
- [x] T-06 完成工作阶段交接
  - `owner_stage: work`。AC-01…05 均有当前树证据（见 T-01…T-05）。遗留缺口与未决契约为空；统一回归门（冻结代码后的完整矩阵重放）由独立终审/合入持有。顺带修复的 AutoCharts 两处实机缺陷（`list_projects` 将 v2 散点工程判 `corrupt`、`SetScatterX/Y` 列切换死锁）已由 `verify_basic.py --profile vue` 散点往返用例覆盖。`DEBT-020` 的 139 六例 Linux 矩阵不在本计划范围，合入时更新其状态说明。
- [x] T-07 独立复审
  - `owner_stage: review`。两轮独立上下文复审（只读复审代理，同树 `D:/autostack/.wt/ui-147/{auto-ui,auto-charts}`）。R1（`auto-ui@d4c3aa14`、`auto-charts@3c7a1f5`）`needs_fix`：`F147-R1-01`（中，回归）收尾修复使 `SetScatterX/Y` 先应用后校验，坏映射会替换最后有效图，违反 V-04；另记 `F147-R6-06` 文档项（包 README 仍写 4 个组件、SD-01/02 遗漏、计划内深色截图哈希过期）、`F147-R2-02`（低，Native 负控以任意异常计为拒绝，建议收紧为匹配预期错误，范围外）、`F147-R3-03/R4-04/R5-05`（低，冷启动与并行负载下的门稳定性、探针 `--port` 无效旋钮）。R2（`auto-ui@af1b04dc`、`auto-charts@8897f2c`）`pass`：成对校验通过才更新图表键并重绑；目标列自身非法（`err_cell` 落在该列、列越界、重复列）时映射与图表均不变更；目标列合法而另一列非法时记为待定映射、图表保留最后有效图，不死锁。三项新回归断言屏幕圆点几何逐点不变与待定切换后出图；`verify_basic.py --profile vue` 23 passed / 0 failed，`probe_scatter.py` PASS 0.811s（`--port != 8080` 退出码 2），`chart_widgets_package` 8/8（44.16s），vendor 与包 README 逐字节一致。AC-01…06 通过。
- [x] T-08 合入、沉淀规范与归档
  - `owner_stage: merge`。auto-ui 开发分支变基到 `master@9b2c1d21`（`6540e53c..af1b04dc → 9b2c1d21..d74cf9c3`，10 个提交 `git range-diff` 全部 `=`，计划自有路径零差异）；在 `d74cf9c3` 上重建 `auto-ui-tool` 并刷新验证：`chart_widgets_package` 8/8（60.93s；一次并行冷启动下 `v02` 失败，同复审 `F147-R3-03`，重跑通过）、Native `scatter-selection` PASS 7.688s、Vue Playwright `scatter-selection` PASS 3.065s / `narrow-visual` PASS 6.281s、Vue 浏览器 MCP `narrow-visual` PASS 5.802s；AutoCharts `verify_basic.py --profile vm` 39 passed / 4 failed，仅既有 `ch03` 项，与基线一致。`wt-guard` 五个工作树均 clean（移除了工作树内 `gen/front/vue/node_modules` 中由 pnpm 创建的 358 个 junction）。`--ff-only` 落地：auto-ui `master@d74cf9c3`、auto-charts `main@8897f2c`。

## 9. 复审记录

2026-12-04 · stage: new · PLAN-147 r1 · outcome: pass（规划交接） · next: work / T-01。核对 139 包入口、现有 AutoCharts 数据/导出路径、视觉入口与 AC/V/T 对应。产品运行、跨平台/MCP 和性能验证均为实施项。
2026-12-04 · stage: work | plan_id: PLAN-147 | plan_revision: r1 | outcome: blocked | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | base_commit: auto-ui@6540e53c, auto-charts@64c9db54 | code_commit: auto-ui@d10c35a8, auto-charts@e383965 | dependency_revisions: auto-lang@837f778596, auto-web@5d97406, auto-down@680255b | task_ids: T-01..T-04 done; T-05..T-06 blocked | evidence: cargo test -p auto-ui-tools --test chart_widgets_package 8/8 pass (30.63s, 含 v06 连续坐标/边界、v07 焦点/选中/旧 revision/双实例、v08 auto-charts Vue 代码生成) | blockers: 缺少 VMware Linux runner 与 Vue 浏览器 MCP 提供方（同 DEBT-020），无法满足 AC-05 四轨实测通过门禁 | next_responsible_role: user
2026-12-04 · stage: goal | plan_id: PLAN-147 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | commit: auto-ui@d10c35a8, auto-charts@e383965 | next: user
2026-12-04 · stage: work | plan_id: PLAN-147 | plan_revision: r1 | outcome: blocked | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | base_commit: auto-ui@6540e53c, auto-charts@64c9db54 | code_commit: auto-ui@7378dfbf, auto-charts@fa0c138 | dependency_revisions: auto-lang@837f778596, auto-web@5d97406, auto-down@680255b | task_ids: T-01..T-04 done; T-05 三轨实机通过（Win Native MCP / Win Vue Playwright / Linux Native VM）+ V-04 probe_scatter.py 通过，仅剩 Linux Vue 与 Vue 浏览器 MCP | evidence: chart_widgets_package 8/8 PASS (28.69s); Win Native narrow-visual PASS (4.714s); Win Native scatter-selection PASS (9.662s, stale_after_swap_rejected=true + 选中/空态截图); Win Vue Playwright narrow-visual PASS (3.944s); Win Vue Playwright scatter-selection PASS (9.342s, 真实键盘 ArrowRight x2/Enter/Escape); Linux Native VM (WSL Ubuntu-22.04) narrow-visual PASS (3.931s, sha256=5bea62f6389cfda6); Linux Native VM scatter-selection PASS (6.756s, stale_after_swap_rejected=true, sha256=210c46ea95ac6890 / empty 827137b3cb053bf9); V-04 tests/basic/probe_scatter.py PASS (0.798s) | blockers: AC-05 中 Linux Vue（WSL 缺 Linux node/chromium/playwright）与 Vue 浏览器 MCP 提供方缺失（同 DEBT-020） | next_responsible_role: user
2026-12-04 · stage: work | plan_id: PLAN-147 | plan_revision: r1 | outcome: blocked | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | base_commit: auto-ui@6540e53c, auto-charts@64c9db54 | code_commit: auto-ui@22b4f030, auto-charts@3c7a1f5 | dependency_revisions: auto-lang@837f778596, auto-web@5d97406, auto-down@680255b | task_ids: T-01..T-04 done; T-05 不依赖裁定项全部实机通过，仅剩 Linux Vue 与 Vue 浏览器 MCP | evidence: AutoCharts verify_basic.py --profile vue 19/19 PASS（含散点前台导入/映射/保存/删源重开/导出 SVG ±0.01px，顺带修复 list_projects v2 工程判 corrupt 与 SetScatterX/Y 切换死锁两处实机缺陷）; Win Vue narrow-visual PASS (6.712s, 420x560 light sha256=6c47e9dcd14d0199 / dark sha256=d2279567c6c93520 + Scatter 窄屏无溢出); Win Native scatter-reopen-negative PASS (7.883s, closed_session_action_rejected=true, reopened_session_clean=true) | blockers: AC-05 中 Linux Vue（WSL 缺 Linux node/chromium/playwright）与 Vue 浏览器 MCP 提供方缺失（同 DEBT-020） | next_responsible_role: user

2026-12-04 · stage: work | plan_id: PLAN-147 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | base_commit: auto-ui@6540e53c, auto-charts@64c9db54 | code_commit: auto-ui@d4c3aa14, auto-charts@3c7a1f5 | dependency_revisions: auto-lang@837f778596, auto-web@5d97406, auto-down@680255b | task_ids: T-01..T-06 done | evidence: 四轨 × Vue 双驱动全部实机通过（Win Native MCP 3 例、Win Vue Playwright 2 例、Win Vue 浏览器 MCP 2 例、Linux Native VM 2 例、Linux Vue Playwright 2 例、Linux Vue 浏览器 MCP 2 例，每例 ≤10s，计时与截图哈希见 T-05）; AutoCharts probe_scatter.py PASS 0.771s、verify_basic --profile vue 19/0、--profile vm 39/4 与基线逐项一致; chart_widgets_package 8/8 | blockers: 无 | next: review / T-07

2026-12-04 · stage: review | review_scope: final | reviewer_identity: 独立上下文只读复审代理（非实现会话） | plan_id: PLAN-147 | plan_revision: r1 | round: 1 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | reviewed_commit: auto-ui@d4c3aa14, auto-charts@3c7a1f5 | base_commit: auto-ui@6540e53c, auto-charts@64c9db54 | dependency_revisions: auto-lang@837f778596, auto-web@5d97406, auto-down@680255b | acceptance_results: AC-01 pass, AC-02 pass, AC-03 pass, AC-04 partial, AC-05 pass(Linux 轨以制品核对), AC-06 fail | findings: F147-R1-01 中 回归 坏映射替换最后有效图; F147-R2-02 低 范围外; F147-R3-03/R4-04/R5-05 低 门稳定性; F147-R6-06 低 文档 | evidence: 重放 native scatter-selection 6.436s、scatter-reopen-negative 8.059s、vue-playwright scatter-selection 2.683s、narrow-visual 3.526s、vue-mcp narrow-visual 5.724s、probe_scatter.py 0.895s、chart_widgets_package 8/8 26.34s（首轮冷缓存并行下 v02 一次失败，隔离与重跑均通过） | next: work / 修复 F147-R1-01、F147-R6-06
2026-12-04 · stage: review | review_scope: final | reviewer_identity: 独立上下文只读复审代理（非实现会话） | plan_id: PLAN-147 | plan_revision: r1 | round: 2 | outcome: pass | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | reviewed_commit: auto-ui@af1b04dc, auto-charts@8897f2c | base_commit: auto-ui@6540e53c, auto-charts@64c9db54 | dependency_revisions: auto-lang@837f778596, auto-web@5d97406, auto-down@680255b | spec_inputs: docs/specs/ui/chart-widgets.md, auto-charts/docs/specs/charts/basic-capabilities.md | acceptance_results: AC-01…AC-06 pass | pending_closeout_gates: 冻结基线上的统一回归由合入持有；F147-R2-02 为范围外改进，不阻塞 | findings: 无未闭合项 | evidence: probe_scatter.py PASS 0.811s、--port 9999 退出码 2；verify_basic --profile vue 23/0；chart_widgets_package 8/8 44.16s | next: merge / T-08

2026-12-04 · stage: merge | plan_id: PLAN-147 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-147/{auto-ui,auto-charts} | branch: codex/plan-147-dev | prepared: reviewed_commit auto-ui@af1b04dc, auto-charts@8897f2c; auto-ui 变基映射 af1b04dc→d74cf9c3（range-diff 全等） | landed: auto-ui master=d74cf9c3（ff-only，无合并提交）, auto-charts main=8897f2c（ff-only） | canonical_verified: docs/specs/ui/chart-widgets.md sha256 前缀 811e6ab3a781d26c, auto-charts/docs/specs/charts/basic-capabilities.md 003c13ccf6759a44; vendor/chart_widgets 与 packages/chart-widgets 的 scatter_chart.at 同为 fbcc286082fbd6c4 | completion_kind: delivered | archived: docs/plans/archived/147-scatter-chart-and-autocharts.md | evidence: 变基后 chart_widgets_package 8/8 60.93s、native scatter-selection 7.688s、vue-playwright scatter-selection 3.065s 与 narrow-visual 6.281s、vue-mcp narrow-visual 5.802s、verify_basic vm 39/4（既有 ch03） | next: cleanup（worktree、分支与 plan-artifacts/plan-147）

2026-12-04 · stage: merge | PLAN-147:r1 | checkpoint: cleaned | outcome: pass | guard: wt-guard 对 auto-ui、auto-charts、auto-lang、auto-web、auto-down 五个工作树均 clean | removed: D:/autostack/.wt/ui-147 整组与分支 codex/plan-147-dev（两仓），构建中间件随工作树删除，未回收 | artifacts: D:/autostack/plan-artifacts/plan-147 已整体删除（证据已折叠进本文件），保留登记表已补 deleted-at-merge 条目；WSL 内计划专用目录 ~/plan147 已删除 | docs_commit: 79c17fbf（归档与索引）

## 10. 待澄清事项

- **AC-05 缺口已闭合（原阻塞项撤销）**：Linux Vue 与 Vue 浏览器 MCP 缺口未经裁定绕过，而是在本机实际补齐后通过。Linux Vue 在 WSL Ubuntu-22.04.5 以免 sudo 的用户目录 node/playwright/chromium 运行；浏览器 MCP 提供方采用固定版本 Playwright MCP（`@playwright/mcp@0.0.86`），Windows 与 Linux 各出收据，配置见 T-05 运行前提。
- **基线对照归属（已实证）**：`auto-charts/tests/basic/verify_basic.py --profile vm` 在 `codex/plan-147-dev`（`fa0c138`、`3c7a1f5`）与基线 `auto-charts@64c9db54` 上均产出逐项一致的 `39 passed, 4 failed`（`ch03 dec/tiny/sdec` 的 `tick labels verbatim` 与 `sdec baseline ±1px`），属 `auto-charts` 既有 `BarChart` 问题，PLAN-147 零回归。
- **工具身份差异（须知）**：Linux `auto` CLI 为既有 2026-11-14 构建，Linux `auto-ui-tool` 为本工作树 WSL ELF 构建；两侧 Linux Vue 结果在该组合下取得。

- **合入期遗留观察（不阻塞）**：`F147-R2-02` Native 负控以任意异常计为拒绝、`F147-R4-04` 冷启动下右实例初始化偶发超 5s、`F147-R5-05` Native 关闭顺序偶发遗留 `auto-ui-tool.exe`（本次 VM 套件结束后亦出现一次，已清理）——均为测试框架稳定性改进，未处理。
- **部署观察**：本次只做日常 debug 验证，未触发 release 构建或生产重启。
