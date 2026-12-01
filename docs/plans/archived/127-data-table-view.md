---
plan_id: PLAN-127
status: archived
feature_name: DataTableView 通用数据表格
author: [Codex]
created_at: 2026-11-26
updated_at: 2026-12-01
plan_revision: 4
current_step: 13
total_steps: 13
supersedes_spec_components: [docs/specs/ui/data-table-view.md, docs/specs/ui/pagination.md]
new_spec_components: []
touched_goals: []
---

# PLAN-127 DataTableView 通用数据表格

## 0. 变更摘要

将组件库路线 CL-10 纳入实施。r3 发布门为 Windows 原生 VM 与 Windows Vue。Linux 原生 VM 和 Linux Vue 交给统一 Linux 验收。目标见[组件扩展路线](../../design/autoui/component-library-extension-strategy.md)。

### Phase 2 · 表格布局与窄窗复验（r4）

2026-12-01 用户授权恢复 PLAN-127 并追加定向修复。r3 的交付与复审记录保留在 §9。Phase 2 对齐设计图中的表头和单元格、隔离长文本与相邻列，保证窄窗仍能访问表格和分页。Windows VM 与 Vue 使用相同的正式包入口验证。

## 1. 目标

提供受控列、行、排序、单选、分页、加载/空/错误态。以 026 Database 的数据浏览表为首个真实消费者，沿 086 的 1-based 分页。包名 data-table-view，公开名 DataTableView，用以避开已有 datatable 的注册优先级。

SQL、CRUD、编辑权限、全量排序和数据查询继续由应用负责。首版显示文本单元格，允许数字/日期以应用格式化文本展示。列拖动、内联编辑、多选和变高虚拟行另议。

## 2. 架构方案

应用持列定义、结果集、排序、当前页与选择。DataTableView 渲染响应式表格和焦点，向父层发送排序、选中和翻页请求，复用正式 PaginationControl。分页模式只消费当前页结果。全量固定行高列表可按 T-01 结论适配已交付 VList，分页和虚拟化分别验证。

新增正式包 `packages/data-table-view/`。同一 `.at` 交互模型用于 native VM 与 Vue，通过普通可见控件、受控参数和 JSON 消息接入。实例局部焦点和草稿独立，外部业务数据继续由调用方持有。

## 3. 技术栈

复用正式包的 package.at/pac.at 依赖机制、现有主题及标准控件。原生走实际 VM/Iced，Vue 走实际生成页和浏览器。遇到缺失机制先依据 T-01 探针选取最小通用接缝。以现有包导入和[原生验证规范](../../specs/runtime/native-vm-app-validation.md)的普通操作作为基线。

## 4. 需求分析与背景调查

2026-12-01 用户以「请完成计划127」授权完成 r4 的复审、约定范围内修复、快进落主、归档与清理。保留已确认的 Windows 发布门和 DEBT-014。

2026-12-01，用户以 `/goal 完成计划127` 授权在本计划范围内执行、独立复审、有界修复与合并归档。同日先后明确延后 Linux 原生和 Linux Vue，并授权修订后继续完成和合并。本版以 §6、§7 界定发布门，Linux 两轨统一补验见 [DEBT-014](../debts.md#debt-014-datatableview-的-linux-平台验收)。

2026-11-26 用户授权制定四项实施计划。本轮交付本仓计划和路线索引。后续同一计划的实施范围为本仓组件、消费示例、必要共享接缝及回归。外部源码供只读核验。当前无指定模型、预算、并行或跨仓写入安排。

本次观察 auto-ui HEAD `a69a3df4fe8c75ddf8d5d0d8af33d1e9e3810fcb`。现有交付以[规范入口](../../specs/README.md)与下列源码或归档为准。T-01 复核实施基线、实际源码摘要和依赖版本。

| 已核来源 | 复用位置及差额 |
|---|---|
| `crates/auto-ui-compiler/schema/aura.at` 的 datatable/table 族 | datatable 已登记 Vue 组件映射，iced 标为 none。现有表格基础和 builtin 注册继续沿原入口。T-01 验证普通表格原语和命名解析。 |
| `examples/ui/026-database/src/front/app.at` 的 PageChanged、SortCol、activeRows | 已消费 PaginationControl。SortCol 当前倒转已有切片来模拟排序，适配层须在全量集合上按真实类型排序，再切分页。保持现有对象浏览、查询和编辑入口。 |
| [113 Database 交付](113-autoui-database-av-vue.md) 与 auto-lang 只读 blueprint `packages/blueprints/data-display/data-table-crud/spec.md` | 用真实数据库及原页面行为作对照。Blueprint 作接口和交互参考，应用内 CRUD 不搬进包。 |
| [分页规范](../../specs/ui/pagination.md)、[126 VList 交付](126-autoui-virtualized-list-render.md) 与[虚拟列表规范](../../specs/runtime/virtualized-list-rendering.md) | 086 正式交付。126 已交付 VM 固定行高窗口化（8e31cd0e）。T-01 核验可复用入口、滚动祖先和 Vue 对应能力。普通分页可独立落地，首版性能声明只覆盖实际验过的模式。 |

## 5. 详细设计

- props 为 columns、rows、selectedId、sortKey、sortDirection、page、pageSize、total、status、errorMessage、revision、scopeId。列记录含 key/label/align/sortable。行记录含 id、cells（按列 key 的可显示文本）、disabled。重复或空行 ID、重复列键具名配置错误。缺单元格显示占位，未知列不得成为排序目标。
- 公开消息 sortRequested、selectionRequested、pageRequested（str JSON）。公共字段为 instanceToken/scopeId/baseRevision/seq，分别加 key/direction、rowId、page/pageSize。点击可排序列首次升序，同列再次切换方向。应用确认后同时发布表头排序、总量和结果，搜索/换表/改排序按 026 适配回第 1 页。等值排序由应用用稳定业务 ID 打破平局。
- 当前行按选中 ID 投影，跨页是否保存选择由应用决定。当前页找不到选中 ID 时无高亮。表头和行可被键鼠和 MCP 独立操作，焦点与选择分开。重排、换表、分页和 revision 刷新后核对 owner 与真实 ID，旧节点零误写。不同页面局部索引不可充当 ID。
- 验收固定夹具含数字 2、10、20、3 及同名行。pageSize=2 时升序第 1 页为 2、3，第 2 页为 10、20，降序反向。026 的非默认列按真实字段类型适配，至少验证数字排序和文本排序，以及选择/打开原业务记录。关闭本地示例后仍能用 app 的普通入口重开。
- 实例身份绑定真实挂载，重绘稳定，卸载重建不复用。仅事件 ACK 不足以验收，普通动作须在调用方读回相应状态。相同 revision 下若影响动作的实际内容改变，仍须废弃旧动作。错误、焦点、禁用和等待态可由界面及工具发现。
- 样式用现有主题、字段和操作区。浅深色、长中文文案、420×560 窄窗按实际截图和操作核验，文字缺失按 Q-01 记录。消费方仍掌握正常页面布局。

### Phase 2 视觉参考与修复边界

[DataTableView 界面设计图](../../design/autoui/assets/127-datatable-view-reference-v1.png)供后续视觉改进参考。左侧展示 Database Studio 数据页中的列对齐、排序方向、选中底色、独立键盘焦点轮廓及分页布局。右侧分别展示深色、空态和加载失败。字段、示例数据、页数及截图上的视觉装饰可按应用调整，正式分页继续用 PaginationControl。

参考图生成于 r3 交付之后。独立示例与 026 的首次对拍证据在 `D:/autostack/plan-artifacts/127-visual-comparison-2026-12-01/`。原生竖排行为使用早于 r3 的本机工具拍得。r3 源已将 table-row 接入可展开动态子节点的横排转换，Phase 2 先重建已绑定源码的工具核验。Vue 复现长文本越列、数值与表头错位、420×560 时每页条数不可见。表格处理列内截断及必要的横向滚动，翻页独立于表格滚动。用既有主题、控件与状态流核验中文表头、焦点、浅深色及窄窗。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/data-table-view.md | 局部实现或已有基础标签 → 统一组件、受控数据、事件和失败语义 | 一个正式包供多个应用复用 | AC-01,AC-02 |
| SD-02 | add | docs/specs/ui/data-table-view.md | 分散消费 → 真实应用接入、运行矩阵和自动验收 | 固定可交付范围与运行证据 | AC-03,AC-04,AC-05 |
| SD-03 | modify | docs/specs/ui/data-table-view.md、docs/specs/ui/pagination.md | 补充列内容边界、窄窗表格滚动、独立分页及可选换行 | 防止可见控件仍无法有效读取或操作 | AC-08,AC-09 |

拟实施树 `D:/autostack/.wt/ui-127/auto-ui`，分支 `codex/ui-127-data-table-view`。执行和复审使用同一树。T-01 产出新增 `docs/reviews/plan127/decisions.md`，记录最小夹具、实际依赖、命令、失败边界及下一可执行任务。

## 6. 测试设计

以下为定向工具测试及产品用例。实施、自检、独立评审按阶段接续，实际命令及受测版本写入收据。

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01,AC-02 | 独立表格，两真实后端中排序、同名行单选、重复列/行 ID 负控 | 表头、数据和事件一致，重复 ID 不给可操作歧义行，移根可运行。 |
| V-02 | AC-02,AC-03 | 026 数据浏览视图，V-01 夹具变体跨两页、换表及旧动作 | 独立排序 oracle 与两页 ID 相等。晚到节点不命中新行。失败/空状态不沿用错误表名。保留原业务查询入口和 113 受影响验收。 |
| V-03 | AC-01,AC-04 | 分页与可选固定行高场景，滚动/尾项或退出重开 | 分页无丢行和重复事件。如实际启用 VList，以 126 的计数/滚动和尾行选择做对照，记录原生与 Vue 各自入口。 |
| V-04 | AC-01,AC-04,AC-05 | 正式包从第二绝对根导入运行，缺依赖对照，各发布门的操作及启动/关闭/重开 | 正常包闭包可复现，缺包具名失败。工具实际调用、应用读回、截图、拥有进程与端口回收齐备。 |

执行命令。产品用例先以相同参数加 `--prepare` 准备，再按对应后端与驱动执行。

```text
cargo test -p auto-ui-tools --test data_table_view_component
python tests/product/verify_data_table_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <native-proof> --backend native --case <case>
python tests/product/verify_data_table_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --case <case> --driver playwright
python tests/product/verify_data_table_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --case <case> --driver mcp --browser-mcp-config <config>
```

- Windows native VM 和 Windows Vue 为必需发布门并各自留证。native 使用 `auto run -r vm` 与应用实际后端，按本轮窗口和非空 MCP 树归属操作。Vue 启动真实生成页，以普通浏览器输入及已有浏览器 MCP 提供方操作。Playwright 和 MCP 结果各自记录。若启用 VList，支持矩阵增加该可选执行路径的独立结果。普通分页照常验证。
- Linux native VM 与 Linux Vue 当前记 `deferred / not_run`，由 AutoUI 统一 Linux 验收按 [DEBT-014](../debts.md#debt-014-datatableview-的-linux-平台验收) 在自研发行版 VMware 客户机补跑 §6 适用用例。两项状态随发布收据记录。
- 由当前 live 树发现实际节点，走当前会话普通 action/type/keyboard，在应用状态或正常持久层读取结果。旧节点和失败用例配当前有效正例。原生通过正常工具操作，无系统前台焦点前置。驱动不使用直接改状态或调用内部 handler 模拟用户成功。
- 无人值守脚本用隔离数据、独立端口/浏览器配置和有限等待。正常退出后验证本轮拥有的进程与端口释放，重开并触发一次有效动作。失败保留最后树、日志与截图并清理自有进程。每格 report.json 记录实际命令、程序与包版本摘要、断言、失败负控、视觉和重开。已关闭端口的 MCP 负控要求有界连接拒绝。缺运行或实际业务读回不得汇总为通过。

Phase 2 定向验收复用现有 `visual` 与 `database` 产品入口。应用包与工具单独准备，运行阶段核对指纹。先验证旧工具与当前源码工具的原生布局差异，再在同一发布门上核对实际几何和应用读回。Vue 使用 Playwright 检查 026 的 1150×820、420×560，保留独立示例的浅深色视觉回归。Linux 两轨延续 DEBT-014 的跟踪。

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
|---|---|---|
| AC-01 | work | 正式包两端可导入、运行和移根。对比缺依赖及现有注册入口。 |
| AC-02 | work | §5 组件状态、身份、键盘和消息合同经 §6 正反例实测，合法操作与调用方读回一致。 |
| AC-03 | work | 真实消费者接入正式包，原业务路径和本计划目标均有应用读回。 |
| AC-04 | work | Windows 原生 VM 与 Windows Vue 逐项通过普通操作、MCP、业务结果及负控。Linux 两轨的 `deferred / not_run` 状态及统一补验入口可追踪。 |
| AC-05 | work | 无人值守生命周期、实际截图、受影响回归、正式包用法和增量提案可复核。 |
| AC-06 | review | 独立复审按实际实现提交核对 AC-01…05 与 SD，必需条件均有证据。 |
| AC-07 | merge | 以评审版本落主，沉淀正式规范及路线、归档和清理收据。 |
| AC-08 | work | 使用绑定当前源码的 Windows VM 工具，独立示例与 026 中同条记录的单元格确实横排，宽窗数据与表头对应。用窗口渲染几何与截图核验，用 MCP 普通操作读回排序、选择及下一页。 |
| AC-09 | work | 生成 Vue 宽窗同列数值和表头对齐，长文本限定在各自单元格。在 420×560 下，可查看各列，分页和每页条数控件可达，操作后的页面和行 ID 正确。用真实 DOM 布局断言和截图复验，保留选择与焦点的可区分性。 |
| AC-10 | review | 以候选提交独立复审 Phase 2 的 AC-08/09、SD-03 及受影响回归。 |
| AC-11 | merge | 以通过复审的提交落主并归档，收据明确 r3 与 Phase 2 的验证边界。 |

## 8. 执行步骤

若执行环境提供任务列表，实施前登记以下任务 ID。

- [x] T-01 验证现有接缝和最小消费
  - owner_stage: work。无前置待交付组件。在真窗口和生成 Vue 中验证两列、同名不同 ID、表头排序事件及嵌套 PaginationControl 到应用读回。另用显式固定行高受控列表对勘 VList 能力，记录哪些能力进入可选接入以及对应证据。若没有可复用的双端虚拟化入口，保留分页，记录独立后续项。 写 `docs/reviews/plan127/decisions.md`，记录探针入口、工具、依赖和分平台可运行路径。AC-01/04。
- [x] T-02 实现正式组件模型
  - owner_stage: work。依赖 T-01。新增 `packages/data-table-view/` 下 package.at、pac.at 和组件源码。完成 §5 模型、身份和协议，由 V-01 的正反例区分行为。AC-01/02。
- [x] T-03 接入视图、键盘和语义
  - owner_stage: work。依赖 T-02。同包接现有主题和事件，新增 `examples/data-table-view/`。完成本地草稿、焦点及可发现动作。V-01/02，AC-02/04。
- [x] T-04 迁移并验证消费者
  - owner_stage: work。依赖 T-03。迁移 026 的数据浏览表，保留业务查询、SQL 结果页、编辑/权限及已有分页读回。经 T-01 核验可行时再接可选 VList 场景。 使用 §6 真实入口检验，AC-03。
- [x] T-05 完成 Windows 发布门及无人值守验收
  - owner_stage: work。依赖 T-04。使用 `crates/auto-ui-tools/tests/data_table_view_component.rs`、`tests/product/verify_data_table_view.py` 和 §6 的 V-01…04 核验发布门并记录 Linux 两轨补验交接。AC-01…05。
- [x] T-06 准备规范与交接
  - owner_stage: work。依赖 T-05。产出包 README、可运行导入示例、`docs/reviews/plan127/` 证据及 SD-01/02 提案。AC-05。
- [x] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。用同一树核对版本、原消费回归与验收负控，逐项决定 AC-01…05、SD-01/02。AC-06。
- [x] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 pass。落主后核验规范字节、包版本、路线链接、归档和实际清理。AC-07。

### Phase 2 · 定向修复

- [x] T-09 绑定 Windows 工具并复现两端基线
  - owner_stage: work。用 r3 源和钉版依赖重建 debug 工具并取得指纹。比较旧工具截图、当前工具正常窗口与源码。原生实现出现剩余布局错误时，定位到共享转换或组件并修复。AC-08。
- [x] T-10 修复列对齐、长文本与窄窗分页
  - owner_stage: work。复用 DataTableView、026 和 PaginationControl。修复长文本越列、数值列对齐和窄窗分页控件的可达性。保持受控行、排序与翻页事件兼容。AC-08/09。
- [x] T-11 复拍并运行定向回归
  - owner_stage: work。对拍 026 宽窗和 420×560 窄窗及独立示例。用真实窗口的渲染几何及生成 Vue 的 DOM 几何断言同排、列内边界、分页可见和普通操作读回。检查排序、选择与焦点及空/错误态。AC-08/09。
- [x] T-12 复审 Phase 2
  - owner_stage: review。按本阶段候选提交核对 AC-08/09 及 SD-03。AC-10。
- [x] T-13 合并与归档 Phase 2
  - owner_stage: merge。落主并更新路线、规范和归档收据。AC-11。

## 9. 复审记录

2026-11-26。stage: new / PLAN-127 r1 / outcome: pass / next: work/T-01。新增 T-01…08、AC-01…07、SD-01/02。当前 0/8，静态核对来源、计划结构和引用。上述产品用例为待实施合同。

2026-12-01，工作阶段启动，T-01 进行中。授权见 §4。AutoUI 基线 e3aca9f7，工作树 D:/autostack/.wt/ui-127/auto-ui，分支 codex/ui-127-data-table-view。主检出只存在其他任务文档改动。

2026-12-01，T-01 完成。提交 403165ccd80aabe5698837e62c3bb1793b83fa16，依据 docs/reviews/plan127/decisions.md。Windows VM 窗口通过普通 MCP 操作读回排序键、同名行 ID r2 与页码 2（2.09 秒，关闭和端口回收通过）。Windows Vue 页面 Playwright 独立读回三项（1.672 秒）。固定行高 300 条夹具在 VM 只证明初始窗口 256 条，Vue 渲染全部 300 条，选择首版普通分页。Linux 自研发行版 VMware 入口待取证。下一任务 T-02。

2026-12-01，T-02、T-03 实现检查点，3/8。组件提交 a75b8056d7b81e28fa00a3c027029bc12b4efdc3。普通 VM 与生成 Vue 共用语义表格、折行表头、受控事件和 PaginationControl。分页的事件上下文跟随绑定，普通使用者延续原 page/pageSize 载荷。VM 对动态单元格复用横排布局，Vue 输出表头排序和选择按钮的 ARIA 属性。正式包及依赖移根由同一程序生成，Vue 缺 pagination 对照 Vite exit 1，错误具名 PaginationControl.vue。

Windows 工作证据为已准备 debug 工具和隔离的产品用例。原生成正常序、同 revision 旧行和旧翻页、键盘、配置负控、同页重挂载与关窗重开分别耗时 2.789 / 3.073 / 2.789 / 4.895 / 2.701 / 6.915 秒。生成 Vue 的 Playwright 同一组六项分别 3.048 / 3.000 / 3.000 / 3.247 / 2.998 / 3.940 秒。浏览器 MCP 已观察到排序、旧节点拒绝、键盘、重挂载、跨会话身份，平台总门和视觉新版报告仍在 T-05。记录位置 D:/autostack/plan-artifacts/plan-127/verify-native-*/report.json 及 verify-vue-reports/。原生旧动作报告 SHA-256 1dd6b5410a361e35bb651dee47f17f4c6fdf9417d148a1a026627eac8c711c52，浏览器 MCP 对照 794e771ca7d72fb74b2263ba562b58566141276b129c0650ff1086283450fcb3。T-04 继续核 026 原有业务和 PLAN-113 入口。

2026-12-01 工作检查点。冻结候选 b7168e85（026 与树控件提交 65be0d39），工作树干净。AutoUI 基线 e3aca9f7，AutoLang 65153b7c、AutoDown 456c86ac、AutoWeb 5d974063 为组内只读依赖。并行产品运行均使用已准备的 debug 工具与隔离根。Vue 通过目录依赖闭包正式生成。Native 移根缺件命令 exit 1，具名 Declared local dependency 'pagination' does not exist（0.374 秒）。Vue 缺件 Vite exit 1，具名 PaginationControl.vue（Vite 1.00 秒）。

| Windows 实际产品用例 | VM MCP 秒 | Vue Playwright 秒 | Vue 浏览器 MCP 秒 |
|---|---:|---:|---:|
| sort，数值升降序各两页 | 2.789 | 3.048 | 8.030 |
| identity，同 revision 旧行与旧翻页拒绝，当前节点读回 | 3.073 | 3.000 | 6.031 |
| keyboard，方向键移动焦点，Enter 更新应用选择 | 2.789 | 3.000 | 4.146 |
| statuses，重复配置诊断及加载、错误、空态 | 3.977 | 3.340 | 5.630 |
| visual，420×560 浅深色截图与中文表头 | 3.352 | 2.942 | 4.081 |
| remount，夹具卸载重挂载后 token 改变 | 2.701 | 2.998 | 7.410 |
| reopen，正常退出、端口回收、重开和新 token | 6.915 | 3.940 | 5.989 |
| database，026 数值与文本按真实 ID 跨页，打开记录读回 | 4.777 | 3.428 | 9.875 |
| database-scope，换表旧节点拒绝、错误和新表读回 | 3.526 | 3.186 | 6.318 |
| business，026 Schema、SQL 成功/错误、添加与提交及退出 | 6.001 | 3.398 | 9.000 |

命令为 tests/product/verify_data_table_view.py 的上述 --case，Vue 分别 --driver playwright/mcp。每格为运行阶段端到端耗时，包含准备指纹核对、打开、操作及关闭，独立 --prepare 不计入用例墙钟，分阶段子耗时未全量采集。首次 Windows 启动、过慢 MCP 快照、窗口关闭失败及修复前的记录保留在 plan-127 下。浏览器 MCP 状态用例改为在提供方内批量走普通 Playwright 点击与界面断言。VM 026 使用应用的 Exit Database 退出路径。

定向 Cargo 已准备后分模块执行，data_table_view_component 2/2（3.455 秒，原生发射与 Vue 移根用例分别实测 2.428 / 1.367 秒），pagination_component 2/2（2.401 秒），tree_view_component 2/2（4.773 秒）。Windows UI 工具首次 debug 编译 145.983 秒。最近定向编译 22.500 秒。PLAN-113 A2Vue 浏览器回归 18 项断言通过，6.684 秒，日志 SHA-256 0df43790ec4e9b23c4abf601d67ccbc2c56f11bfa60040e473aa801ee72a12b3。PLAN-113 SQLite 宿主桥现候选未进入窗口，源码装载 source.age.structure 拒绝视图数据列表（0.672 秒，退出 101）。用同一可执行文件及 SQLite 参数直接比较基线，基线也在装载阶段退出 4，错误 verify.local-type，当前 profile 不接受 text 局部。两个错误不同，保留 AC-03/05 对宿主桥的开放项。日志 SHA-256 候选 ff0cf05feb940a82baf3705a904fd1a04da1327ce4518c2800f00bf2786973b1，基线 79c830bbae78e41cbb3d8274008a9e525bd2262a2a368348e527768bdef38cb0。未以 Windows VM 模拟业务 readback 替代该真实 SQLite 门。

关键证据根 D:/autostack/plan-artifacts/plan-127。final-native-database/report.json SHA-256 4b53a70df72fa7a4f173c0ea3aa48501ffc753afbd6d684b9799be8918802e6a，final-native-business/report.json cfc841887233a71787c097ab74c27ea987aab06847b099d2dd1b63428e0b1b82，verify-vue-reports/mcp-business.json 452df2a71e977a94e08d1d469b65d34b058f1d10a0eb52439a78bf75b65e59dd，verify-vue-reports/mcp-statuses.json 1b1b47e973f61a519d37d9abc117d61afac64718bbdea035320fb9868e8e4b8d。规范提案在 docs/reviews/plan127/spec-delta-proposal.md。

stage: work | plan_id: PLAN-127 | plan_revision: r1 | outcome: blocked | worktree_path: D:/autostack/.wt/ui-127/auto-ui | branch: codex/ui-127-data-table-view | base_commit: e3aca9f7 | code_commit: b7168e85 | task_ids: T-01…03 已完成，T-04…06 未关闭 | blockers: Linux 客户机登录及测试执行入口，PLAN-113 SQLite 宿主桥源码装载 | next_responsible_role: work

stage: goal | plan_id: PLAN-127 | plan_revision: r1 | round: 1 | from: work | to: work | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-127/auto-ui | commit: b7168e85 | next: user

2026-12-01 T-04 收口。`498b3fad` 将 026 的排序、搜索和 SQL 字符串比较函数放在其本地模块，保留条目顺序和临时库读写映射。`PublishRows` 使用 AV 组件面支持的等价分支写法。永久 SQLite 回归同步迁移后的按钮、输入编号，并核对被点击按钮的消息名。依赖版本沿用本节首轮钉版。

#### PLAN-113 受影响回归

- 显式准备 `cargo --config 'build.rustc-wrapper=""' test -p auto-ui-runtime --features ace-bridge --test plan113_026_sqlite_bridge --test plan113_026_vue_browser --no-run`，debug 增量 2.586 秒。单窗口 `p113_026_sqlite_host_bridge_realdb` 6.690 秒通过。真实查询返回 15 行，错误诊断 `no such table: non_existing_table`，提交和回滚成功。独立连接核对总数 16、已提交内容、回滚缺席和未涉表，进程退出后可清理测试库。`module-helper/plan113-av-retry.log` SHA-256 `ad3ce562a6204bcb327e506d394576415f26e3581ff1787fb8eb93ad4793aa48`。
- `p113_026_vue_browser_evidence` 8.790 秒通过，18 项真实浏览器断言。`module-helper/plan113-browser.log` SHA-256 `ad321343c5307c74aba36f4957a9fa6c14213e5f0ee50d94bc429af1b3b3f707`。
- 原基线在同一运行器中因注入的 `contains` 帮助函数形参 `str` 失败。隔离的 `Str` 诊断副本复跑成功，文件库读回 16 行。候选通过普通源码入口和正式回归。分支解析、基线和候选诊断保留在 `av-diagnostic/`。

#### Windows 产品复验

`a84ad037` 通过现有浏览器 MCP 提供方批量执行普通页面操作和判别断言，保留过期节点的实际工具拒绝，并在提供方支持 `browser_close` 时主动关闭自有会话。实际运行工件位于 `D:/autostack/plan-artifacts/plan-127/module-helper/`。

| 026 用例 | native VM（秒） | Vue Playwright（秒） | Vue MCP（秒） |
|---|---:|---:|---:|
| database | 8.451 | 7.495 | 5.008 |
| database-scope | 3.880 | 3.576 | 6.056 |
| business | 5.878 | 3.540 | 6.827 |

浏览器 MCP 七个独立表格用例也逐一复验通过，耗时为 3.993–8.965 秒。首次复跑的并行负载、浏览器超时和非正常退出保留在失败收据，表中为成功复跑。浏览器 MCP 当前版本 10/10 有成功收据。Linux 两门未运行，四平台验收仍开放。

stage: work | plan_id: PLAN-127 | plan_revision: r1 | outcome: blocked | worktree_path: D:/autostack/.wt/ui-127/auto-ui | branch: codex/ui-127-data-table-view | base_commit: e3aca9f7 | code_commit: a84ad037 | task_ids: T-01…04 已完成，T-05…06 未关闭 | blocker: Linux 客户机可执行测试入口 | next_responsible_role: work

stage: goal | plan_id: PLAN-127 | plan_revision: r1 | round: 2 | from: work | to: work | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-127/auto-ui | commit: a84ad037 | next: user

stage: goal | plan_id: PLAN-127 | plan_revision: r1 | round: 3 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-127/auto-ui | commit: a84ad037 | next: user

2026-12-01 stage: new | plan_id: PLAN-127 | plan_revision: r2 | outcome: pass | changed: §6 V-04 与发布矩阵，§7 AC-04，T-05 | authorization: 用户明确延后 Linux 原生并要求继续完成和合并 | evidence: 保留 r1 已完成的 T-01…04 与版本绑定的 Windows 和 PLAN-113 证据，Linux Vue 仍待执行 | deferred: DEBT-014 | baseline: `a84ad037`，既有实施树 | next: work

2026-12-01 stage: new | plan_id: PLAN-127 | plan_revision: r3 | outcome: pass | changed: §6 发布矩阵，§7 AC-04，T-05 | authorization: 用户另明确延后 Linux Vue | evidence: 保留 Windows 两门与 PLAN-113 结果，转 DEBT-014 记录 Linux 两轨 | baseline: `c0d61d7b`，既有实施树 | next: work

#### r3 Windows 验收与移根负控

实施树 rebase 到 AutoUI `a47d2615481c035b670b97740f7cc9b56f6cc73d`。`git range-diff e3aca9f7..2a4ff194 master..4915027f` 的 8 个补丁均等价。AutoLang 改用 PLAN-1172 在主线交付的 `22625092bdd12aad2098c38c0edc4e662f632915`，重新构建解决原钉版缺 `acmod_host`/`HostBinding` 的 9 处错误。其余依赖为 AutoDown `456c86ac`、AutoWeb `5d974063`、AutoMan CLI `30891a5e`。工具 SHA-256 为 `auto` `eddb2cce50fd8afe08cd26959c2fe52e090eb833b5c8b9a3f27538b28d947fcf`，`auto-ui-tool` `34b7e51971a7795373539ab9db923d8b2d9c55b3dcc7e2161a3d49b6d1f1f8e3`。

独立 `--prepare` 后执行 30 次产品入口，验核实际报告中源码和工具摘要与候选一致。初轮复用原生工作目录，截图输出改变了源目录指纹，remount/reopen 被验收脚本具名拒绝。改用按用例隔离的目录，两例通过。视觉对照确认第一张暗色截图采在过渡中，稳定后同一组件的前景和背景对比度为 18.425:1，浅色为 20.006:1。`e6d1db7b` 等待颜色过渡并检查首列按钮和普通文本，两种浏览器驱动都通过。报告摘要清单 SHA-256 `db98c74bc1aaae95532775fe4deb0c25d4e6758f09e13c47d85074961e036201`。

| 用例 | Windows 原生（秒） | Windows Vue Playwright（秒） | Windows Vue MCP（秒） |
|---|---:|---:|---:|
| sort | 2.879 | 4.630 | 9.600 |
| identity | 2.823 | 3.461 | 7.093 |
| keyboard | 3.070 | 5.091 | 5.303 |
| statuses | 4.101 | 4.275 | 4.317 |
| visual | 2.579 | 3.290 | 5.255 |
| remount | 2.606 | 4.095 | 7.669 |
| reopen | 6.765 | 4.013 | 7.315 |
| database | 4.919 | 7.269 | 5.818 |
| database-scope | 3.721 | 4.108 | 6.045 |
| business | 6.310 | 4.417 | 5.130 |

移根缺包对照中，`auto run -r vm` 0.358 秒退出 1 并指名 `pagination`。Vue 生成报告 `pagination` 缺失，后续 `pnpm exec vite build --mode development --minify false` 1.622 秒退出 1 并指名 `PaginationControl.vue`。正例从隔离根生成、操作、退出并回收端口。

定向 debug 增量准备均在测试前。`auto-ui-tool` 62.706 秒，AV 示例 121.570 秒，工具测试 11.335 秒，PLAN-113 测试 4.867 秒。定向测试进程墙钟为 data_table_view_component 2/2、2.792 秒（两例独立为 1.666、1.277 秒），pagination_component 2/2、1.652 秒，tree_view_component 2/2、3.097 秒。PLAN-113 SQLite AV 5.796 秒，A2Vue 真浏览器 7.366 秒，两条通过。正式产品用例在工具和生成包准备后执行，一例覆盖操作、断言与清理，表中墙钟包含这些阶段。另等待过主机上的 PLAN-1074、PLAN-1061 等编译。Linux 两轨为 `deferred / not_run`。

stage: work | plan_id: PLAN-127 | plan_revision: r3 | outcome: pass | worktree_path: D:/autostack/.wt/ui-127/auto-ui | branch: codex/ui-127-data-table-view | code_commit: e6d1db7b634ac3c5e543e06f5d64ce8bb6d651c4 | task_ids: T-01…06 | pending: final review and merge | next: review

#### r3 最终复审

同会话从 Git diff、实际断言和运行工件重建结论。核查包注册和依赖闭包、`DataTableView` 实例与世代约束、026 在切页前做字段类型排序、选择与业务读回、旧操作伴随当前动作正例、退出重开和失败清理。对比初轮与重跑的视觉工件以及源码摘要，确认视觉检查改动只触及测试执行和采样。实现树、提交和依赖复核通过。新增 Spec 路径为 `docs/specs/ui/data-table-view.md`，项目级既有分页和原生验证规范为约束源。

| 验收 | 复审结果 |
|---|---|
| AC-01 | pass。正式包、两端导入移根、`datatable` 注册正例，缺分页依赖负控。 |
| AC-02 | pass。排序翻页的逐页 ID、同名行、键盘焦点和选择、重绘和卸载、重复配置与失效动作。 |
| AC-03 | pass。026 数值/文本排序、打开记录、换表错误/正例、Schema、SQL 和新增提交，PLAN-113 SQLite 真实独立连接与 A2Vue 浏览器回归。 |
| AC-04 | pass。r3 的 Windows 原生和 Vue 发布门各项通过。Linux 两轨交接 DEBT-014。 |
| AC-05 | pass。两态截图、端口/会话回收、受影响回归、包说明和可运行示例，定向测试和 30 产品报告符合成本线。 |

SD-01 和 SD-02 通过。冻结 `docs/reviews/plan127/spec-delta-proposal.md` SHA-256 `c5608c09006e8ff171a979d27e4191689460f387403c2439797c650b91acc38b`。参考规范 SHA-256 `36f71c9e0750f42e9ee28cf993c5e7c1a979549d36d52e18b84306b6c2b65e17`（PaginationControl）和 `a20e599f2d2494badc3eb88486ec86bb8912b88e7bf9e25e97747b52be5953e2`（原生 VM 验证）。

stage: review | review_scope: final | reviewer_identity: 同会话工件重建 | plan_id: PLAN-127 | plan_revision: r3 | outcome: pass | worktree_path: D:/autostack/.wt/ui-127/auto-ui | branch: codex/ui-127-data-table-view | reviewed_commit: e6d1db7b634ac3c5e543e06f5d64ce8bb6d651c4 | base_commit: a47d2615481c035b670b97740f7cc9b56f6cc73d | dependencies: AutoLang 22625092bd / AutoDown 456c86ac / AutoWeb 5d974063 / AutoMan CLI 30891a5e | acceptance_results: AC-01…05, SD-01…02 pass | findings: 过渡期视觉采样问题已关闭 | pending_closeout_gates: 规范发布、快进及落地主检冒烟、归档和清理 | next: merge

2026-12-01 stage: merge | plan_id: PLAN-127 | plan_revision: r3 | checkpoint: prepared, landed, canonical_verified | reviewed: `e6d1db7b634ac3c5e543e06f5d64ce8bb6d651c4` | delivery_commit: `7c468fda46c70d68375aa6600c888a13af036699` | landing: `git merge --ff-only codex/ui-127-data-table-view`，master 从 `a47d2615` 快进 | canonical: `docs/specs/ui/data-table-view.md` Git blob `5a06453adf853954fe988066b5b7a4b35d2024f1`，SHA-256 `7bd1bdf80cd5658e00905f57b16ed8fc54a4724d34a3abc261412f731d1298ca` | package: `data-table-view` 0.1.0 | 主检出复用已绑定的 debug 工具和隔离包，native database-scope 通过 4.076 秒，Vue Playwright database 通过 4.132 秒 | next: archive

2026-12-01 stage: merge | plan_id: PLAN-127 | plan_revision: r3 | checkpoint: archived | completion_kind: delivered | archive: `docs/plans/archived/127-data-table-view.md` | navigation: 计划入口、CL-10 和正式规范 | pending: 工作树、分支和材料清理 | next: clean

2026-12-01 stage: merge | plan_id: PLAN-127 | plan_revision: r3 | outcome: pass | completion_kind: delivered | delivery_commit: `7c468fda46c70d68375aa6600c888a13af036699` | archive_commit: `f8357bb193cc47d95b1f811be75d29d1d44a9e2f` | checkpoint: cleaned | cleanup: 四个计划 worktree 均经 `wt-guard.ps1` 通过后移除，已合并分支与组目录移除，临时 WSL 源码副本和 Live 探针密钥移除。验收材料折入本计划后删除其专用目录，登记表更新为 `deleted-at-merge`，共 285189 个普通文件、8252819945 逻辑字节，hold 为空 | deferred: DEBT-014 两轨，`deferred / not_run` | deployment: 交付为仓库源码，检查时两个本地 release 可执行文件路径均无产物 | next: done

stage: goal | plan_id: PLAN-127 | plan_revision: r3 | round: 4 | from: merge | to: done | status: archived | outcome: pass | commit: 7c468fda | next: done

2026-12-01。stage: new / PLAN-127 r4 / outcome: pass / next: work/T-09。按用户本轮授权恢复原编号。旧步骤和收据保留，新增 T-09…13、AC-08…10、SD-03。Phase 2 以 auto-ui `158ed12e` 为基线，复用原工作树路径和分支名。当前 8/13。

2026-12-01，T-09 完成。auto-ui `158ed12e`、auto-lang `65153b7c`、auto-down `456c86ac`、auto-web `5d974063`。debug 工具构建 138.466 秒，SHA-256 `7938cd7cad83a30f04438f27d9a9017e6f7c712c00cf6069e4e4dcc3a86bfcd5`。复用 r3 记录中的 auto CLI 工具。新工具与原 r3 源配对，独立示例 2.779 秒、026 5.454 秒，实际渲染快照的表头和记录列横坐标相同。026 翻页后观察到 ID 8、9，两个进程树均退出。旧工具竖排截图、重新绑定源码的实拍与几何分别保存在首次对拍目录和本轮 `plan-127/baseline-native-*`。

### Phase 2 · 定向修复完成记录

2026-12-01，T-10/T-11 完成。组件与 026 在 Vue 端保留固定表头列宽，对可显示长文本在单元格内省略并提供完整 hover 文本，数值单元格和表头对齐。窄窗将表格滚动与分页分离，026 的搜索和摘要按窗口宽度重排。DataTableView 启用 PaginationControl 的可选换行，原分页组件调用默认保持单行。选中底色在鼠标悬停时保留，键盘焦点仍可独立移动。共享原生行转换由 T-09 证明无需改动，组件样式在 Windows VM 上复拍。

- AC-08 通过。独立示例浅色与深色各断言三列表头与正文同排。026 六列头和记录的 x 依次为 217、393、569、745、920、1096，逐列宽度一致。通过真实 MCP 操作排序、翻页、选择并打开记录。独立示例验证方向键改变焦点和 Enter 更新选中。
- AC-09 通过。026 Vue 在 1150×820 两个数值列文字右边缘误差均为 0 CSS px。原对拍构建的负控分别偏离 102.922 和 79.125 px，未限制长文本溢出。候选的长名称省略、完整 tooltip、选中 ID 3 与聚焦 ID 1 均可读回。在 420×560 下视口为 258 px、表格为 576 px，用鼠标水平滚动读取末列。7 个分页控件均在视口内，下一页读回 ID 8、9，切 25 条后显示 12 条，切回 10 条继续原排序及分页操作。
- 本阶段新增断言落在既有的 VM visual、VM database、Vue Playwright database 三个用例，依次用时 3.547、5.711、3.831 秒。各自检查真实横排与列边界、真实数据库布局与操作、Vue 实际文本边界和响应式分页。没有新增独立测试入口。初跑保留了原生帧尚未发布几何、Playwright 多个同名按钮及颜色过渡中间帧的失败收据，最终等待渲染帧和过渡完成，按分页按钮作用域操作。

| Windows 实际范围 | 结果 | 独立准备秒 | 端到端秒 |
| --- | --- | ---: | ---: |
| VM MCP visual / statuses / keyboard / database | 4/4 | 0.381（共用 demo）/ 0.346（keyboard）/ 0.301（026） | 3.547 / 4.383 / 2.706 / 5.711 |
| Vue Playwright visual / statuses / database | 3/3 | 15.641（共用 demo）/ 19.944（026） | 3.258 / 3.619 / 3.831 |
| Vue 浏览器 MCP database | 1/1 | 复用 026 构建 | 5.525 |
| auto-ui-tools data_table_view_component / pagination_component | 4/4 | 10.906（共用 debug 测试二进制） | 3.515 / 1.981 |
| r3 旧 Vue 构建对几何断言的负控 | 1/1 命中会越列的基线 | 复用首次对拍构建 | 1.432 |

表内端到端值包含用例自己的发现与清理，子阶段未单独采时。Linux 两轨仍记在 DEBT-014，统一回归及独立复审待续。收据及实拍在 `D:/autostack/plan-artifacts/plan-127/`。

- `final-native-database/report.json`，SHA-256 `60062ef7d4a7af6566ab49cfbae857606e91ebc944584c4ec95dc0b05e15eb8e`。
- `final-vue-database/report-playwright.json`，SHA-256 `7706c392f8e8d43f29e4df3b5614c98925a07486ab46359c38632eedb55187ff`。
- `final-vue-database/report.json`，SHA-256 `7706c392f8e8d43f29e4df3b5614c98925a07486ab46359c38632eedb55187ff`。
- `vue-old-layout-red.json`，SHA-256 `b367a92a27dad8f67363dde8808b2c1b7fc5d580c876428c87f2e174068d4d99`。

stage: work | plan_id: PLAN-127 | plan_revision: r4 | outcome: pass | worktree_path: D:/autostack/.wt/ui-127/auto-ui | branch: codex/ui-127-data-table-view | base_commit: 158ed12e | code_commit: a7d48e069877268bf149857ed44a759abe3d6a3f | dependency_revisions: auto-lang 65153b7c / auto-down 456c86ac / auto-web 5d974063 | task_ids: T-09…11 | evidence: AC-08/09、SD-03 | blockers: 无 | next_responsible_role: review/T-12

### r4 终审

沿同一工作树重新核对冻结提交及准备物指纹，审查为同会话独立重建证据，未指派另一位复审者。基础 AutoUI `158ed12ee45ac3746f19a9d6bf1db8c0255fe190`，审查 `a7d48e069877268bf149857ed44a759abe3d6a3f`。依赖 AutoLang `65153b7c`、AutoDown `456c86ac`、AutoWeb `5d974063`。运行的 debug 工具 SHA-256 沿用 T-09，构建生成的预备 Vue bundle 在测试启动时按 source/tools/bundle manifest 复核。两个模块规范的冻结增量 SHA-256 `34b522e3c88e976a964594130351293e89d64021e1a52d70b5abd2ea0324ef37`，基线源 SHA-256 为 DataTableView `7bd1bdf80cd5658e00905f57b16ed8fc54a4724d34a3abc261412f731d1298ca`、PaginationControl `36f71c9e0750f42e9ee28cf993c5e7c1a979549d36d52e18b84306b6c2b65e17`。

| 复审范围 | 结果 | 端到端秒 |
| --- | --- | --- |
| Win VM database / business / database-scope / identity | 4/4 | 8.346 / 6.693 / 3.548 / 3.053 |
| Vue Playwright database / business / database-scope / identity | 4/4 | 2.362 / 2.060 / 1.625 / 1.569 |
| Vue 浏览器 MCP database | 1/1 | 4.154 |
| 既有 PaginationControl 普通模式矩阵 VM / Vue（另验窄窗单排与 Vue compact） | 2/2 | 8.899 / 9.570 |
| auto-ui-tools data_table_view_component / pagination_component | 4/4 | 3.095 / 1.732 |

用例运行计时含发现与清理，细项未单独采时。DataTableView 使用准备好的 debug 二进制和 Vue bundle，原生独立准备每次小于 0.5 秒，Vue 使用同一构建复制并重新核对指纹。PaginationControl 已有夹具的生成与 Vite debug 准备为 8.288 秒。旧浏览器探针缺调试标记，点击内层 checkbox 还会同时触发该夹具的 v-model；按真实可见标签操作后原矩阵通过。此处没有新增测试入口。新增几何断言的既有 VM visual、VM database、Vue database 分别由当前有效凭证覆盖 3.547（复用）、8.346、2.362 秒。

- AC-01/02/03/04/05 的变化受 §5 样式、应用容器和可选分页布局限定。测试正式包闭包，另外重跑消费方原业务、换表旧 ID 拒绝、同 revision 旧行和分页行为。其余原计划验证按原收据保留。Linux 两轨维持 DEBT-014。
- AC-08 通过。VM 真窗口的头、身容器几何同排同列，排序、翻页、打开真实应用记录读回。在同一代码与 prepared identity 下复用独立示例的浅深色实际几何。
- AC-09 通过。浏览器实际布局的两个数值列均为 0 CSS px 偏差，长文本省略与 title 可见。420×560 窄窗表格可滚至末列，7 个分页按钮可见，25 条选项和第 2 页结果均有消费方读回。浏览器 MCP 再验证实际排序、翻页及记录打开。工作记录里 final-vue-database/report.json 曾被 Playwright 重跑覆盖，本轮浏览器 MCP 收据独立保存于 review-vue-database/report.json（SHA-256 `3820d51ad9998936ce2882bc26d949eaababfa60542d31866f23dcd8f3a563fc`）。
- AC-10 和 SD-03 通过。规范只补充已经验证的列宽、滚动、控件和可选换行规则。原计划 SD-01/02 保留历史。无代码问题待修。

stage: review | review_scope: final | reviewer_identity: 同会话重新核对冻结实现与实测 | plan_id: PLAN-127 | plan_revision: r4 | outcome: pass | worktree_path: D:/autostack/.wt/ui-127/auto-ui | branch: codex/ui-127-data-table-view | reviewed_commit: a7d48e069877268bf149857ed44a759abe3d6a3f | base_commit: 158ed12ee45ac3746f19a9d6bf1db8c0255fe190 | dependency_revisions: AutoLang 65153b7c / AutoDown 456c86ac / AutoWeb 5d974063 | acceptance_results: AC-08/09/10 与 SD-03 pass，受影响 AC-01…05 回归通过 | pending_closeout_gates: guarded fast-forward、主检出烟测、规范核验、归档和清理 | findings: 无 | next: merge

stage: goal | plan_id: PLAN-127 | plan_revision: r4 | round: 1 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-127/auto-ui | commit: a7d48e069877268bf149857ed44a759abe3d6a3f | next: merge

### r4 落主与归档核验

`master` 经 `git merge --ff-only codex/ui-127-data-table-view` 从 `158ed12e` 线性前进到已复审提交 `a7d48e069877268bf149857ed44a759abe3d6a3f`。工作树 `wt-guard.ps1` 返回 0，rebase 无改写。规范的落主字节和冻结评审目标一致。设计参考图纳入版本控制，SHA-256 `81cb3a4c30fbaec00a3d5c9caf41d6a4037dd27638555848e5fb29613aa9fa1e`。

- `docs/specs/ui/data-table-view.md` Git blob `7afdc2f0e300eed4f90d55f55e59a082871944d1`，SHA-256 `8290d7377f7457e5ba06da6d269b0aa2d6c8e97d8ea3e274d04f05558c863683`。
- `docs/specs/ui/pagination.md` Git blob `7fcfc14b40f20758097b55f1886cc145750ae972`，SHA-256 `db6190e254242b208381a6611b0d5a32657c8fc5a6109217b72c1835f17dd0ce`。

| 主检出烟测 | 结果 | 端到端秒 |
| --- | --- | --- |
| VM MCP database-scope，切换失败表和打开新表记录 | 1/1 | 3.541 |
| 生成 Vue Playwright database，列布局、滚动、分页、跨页排序与打开记录 | 1/1 | 2.199 |

复用已绑定来源的 debug 工具及冻结的 Vue bundle。Windows 路径显式准备，与启动发现、截图、关闭及资源清理区分，子阶段用时未单独计量。无新增测试。

stage: merge | plan_id: PLAN-127 | plan_revision: r4 | checkpoint: prepared, landed, canonical_verified | reviewed_commit: a7d48e069877268bf149857ed44a759abe3d6a3f | delivery_commit: a7d48e069877268bf149857ed44a759abe3d6a3f | landing: master fast-forward 158ed12e → a7d48e06 | canonical_targets: docs/specs/ui/data-table-view.md, docs/specs/ui/pagination.md | next: archive

stage: merge | plan_id: PLAN-127 | plan_revision: r4 | checkpoint: archived | completion_kind: delivered | delivery_commit: a7d48e069877268bf149857ed44a759abe3d6a3f | archive: docs/plans/archived/127-data-table-view.md | navigation: 计划入口、CL-10、设计索引和正式规范均定位本计划及其规范 | pending: 工作树、分支和材料清理 | next: clean

### r4 清理与交付收据

归档与 127 参考图提交 `ca64a0ea2cc6a25baac3b2ea7c40a520871ba63f`。归档时校验计划 ID、实际路径、引用、复审版本与 12/13 状态。随后在 `wt-guard.ps1` 对两个真实工作树均返回 0 后，移除 AutoUI 与 AutoLang 临时检出；已合并分支及空组目录已移除。两个只读依赖映射按目录联接本身解除，原 AutoDown 和 AutoWeb 仓库的 Git 数据均验存。

证据摘要折入正文，已登记的 `plan-artifacts/plan-127` 目录按句柄边界清理，登记表状态为 `deleted-at-merge`、r4、holds 为空。清理 103781 个文件、11733 个目录和 2884 个重解析点，回收 65715533 字节非共享文件数据，用时 48.619 秒。清理前后核对分支、工作树、专用证据目录和主检出的正式规范。受影响的产品与包回归见本轮终审及主检出烟测。这次交付为仓库源码，主检出已有 debug 工具仍是 2026-11-30 15:46:04 构建，检查时主检出无对应 release 二进制和 026 的部署用 Vue bundle。

stage: merge | plan_id: PLAN-127 | plan_revision: r4 | outcome: pass | completion_kind: delivered | checkpoint: cleaned | delivery_commit: a7d48e069877268bf149857ed44a759abe3d6a3f | archive_commit: ca64a0ea2cc6a25baac3b2ea7c40a520871ba63f | cleanup: guarded worktrees, merged branch, empty group and registered scratch scope verified removed | deferred: DEBT-014 Linux VM / Vue | next: done

stage: goal | plan_id: PLAN-127 | plan_revision: r4 | round: 2 | from: merge | to: done | status: archived | outcome: pass | commit: a7d48e069877268bf149857ed44a759abe3d6a3f | next: done

## 10. 待澄清事项

当前无须用户补充产品决策。T-01 按 §5/§8 核验源码接缝、运行器与工具证据。发现共享机制缺口时记录最小复现、影响范围及归属。不同平台的不可用路径按 §6 保持显式，支持范围变更单列修订。

Linux 原生和 Linux Vue 均为 `deferred / not_run`，统一补验见 [DEBT-014](../debts.md#debt-014-datatableview-的-linux-平台验收)。已安装 VMware 客户机的 SSH 探针超时。独立 AutoOS Live 探针修正 PCIe 拓扑后启动并取得 NAT 租约，未进入产品用例。
