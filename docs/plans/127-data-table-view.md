---
plan_id: PLAN-127
status: drafting
feature_name: DataTableView 通用数据表格
author: [Codex]
created_at: 2026-11-26
updated_at: 2026-11-26
plan_revision: 1
current_step: 0
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/data-table-view.md]
touched_goals: []
---

# PLAN-127 DataTableView 通用数据表格

## 0. 变更摘要

将组件库路线 CL-10 纳入实施。目标与进度登记见[组件扩展路线](../design/autoui/component-library-extension-strategy.md)。当前为 r1，0/8。

## 1. 目标

提供受控列、行、排序、单选、分页、加载/空/错误态。以 026 Database 的数据浏览表为首个真实消费者，沿 086 的 1-based 分页。包名 data-table-view，公开名 DataTableView，用以避开已有 datatable 的注册优先级。

SQL、CRUD、编辑权限、全量排序和数据查询继续由应用负责。首版显示文本单元格，允许数字/日期以应用格式化文本展示。列拖动、内联编辑、多选和变高虚拟行另议。

## 2. 架构方案

应用持列定义、结果集、排序、当前页与选择。DataTableView 渲染响应式表格和焦点，向父层发送排序、选中和翻页请求，复用正式 PaginationControl。分页模式只消费当前页结果。全量固定行高列表可按 T-01 结论适配已交付 VList，分页和虚拟化分别验证。

新增正式包 `packages/data-table-view/`。同一 `.at` 交互模型用于 native VM 与 Vue，通过普通可见控件、受控参数和 JSON 消息接入。实例局部焦点和草稿独立，外部业务数据继续由调用方持有。

## 3. 技术栈

复用正式包的 package.at/pac.at 依赖机制、现有主题及标准控件。原生走实际 VM/Iced，Vue 走实际生成页和浏览器。遇到缺失机制先依据 T-01 探针选取最小通用接缝。以现有包导入和[原生验证规范](../specs/runtime/native-vm-app-validation.md)的普通操作作为基线。

## 4. 需求分析与背景调查

2026-11-26 用户授权制定四项实施计划。本轮交付本仓计划和路线索引。后续同一计划的实施范围为本仓组件、消费示例、必要共享接缝及回归。外部源码供只读核验。当前无指定模型、预算、并行或跨仓写入安排。

本次观察 auto-ui HEAD `a69a3df4fe8c75ddf8d5d0d8af33d1e9e3810fcb`。现有交付以[规范入口](../specs/README.md)与下列源码或归档为准。T-01 复核实施基线、实际源码摘要和依赖版本。

| 已核来源 | 复用位置及差额 |
|---|---|
| `crates/auto-ui-compiler/schema/aura.at` 的 datatable/table 族 | datatable 已登记 Vue 组件映射，iced 标为 none。现有表格基础和 builtin 注册继续沿原入口。T-01 验证普通表格原语和命名解析。 |
| `examples/ui/026-database/src/front/app.at` 的 PageChanged、SortCol、activeRows | 已消费 PaginationControl。SortCol 当前倒转已有切片来模拟排序，适配层须在全量集合上按真实类型排序，再切分页。保持现有对象浏览、查询和编辑入口。 |
| [113 Database 交付](archived/113-autoui-database-av-vue.md) 与 auto-lang 只读 blueprint `packages/blueprints/data-display/data-table-crud/spec.md` | 用真实数据库及原页面行为作对照。Blueprint 作接口和交互参考，应用内 CRUD 不搬进包。 |
| [分页规范](../specs/ui/pagination.md)、[126 VList 交付](archived/126-autoui-virtualized-list-render.md) 与[虚拟列表规范](../specs/runtime/virtualized-list-rendering.md) | 086 正式交付。126 已交付 VM 固定行高窗口化（8e31cd0e）。T-01 核验可复用入口、滚动祖先和 Vue 对应能力。普通分页可独立落地，首版性能声明只覆盖实际验过的模式。 |

## 5. 详细设计

- props 为 columns、rows、selectedId、sortKey、sortDirection、page、pageSize、total、status、errorMessage、revision、scopeId。列记录含 key/label/align/sortable。行记录含 id、cells（按列 key 的可显示文本）、disabled。重复或空行 ID、重复列键具名配置错误。缺单元格显示占位，未知列不得成为排序目标。
- 公开消息 sortRequested、selectionRequested、pageRequested（str JSON）。公共字段为 instanceToken/scopeId/baseRevision/seq，分别加 key/direction、rowId、page/pageSize。点击可排序列首次升序，同列再次切换方向。应用确认后同时发布表头排序、总量和结果，搜索/换表/改排序按 026 适配回第 1 页。等值排序由应用用稳定业务 ID 打破平局。
- 当前行按选中 ID 投影，跨页是否保存选择由应用决定。当前页找不到选中 ID 时无高亮。表头和行可被键鼠和 MCP 独立操作，焦点与选择分开。重排、换表、分页和 revision 刷新后核对 owner 与真实 ID，旧节点零误写。不同页面局部索引不可充当 ID。
- 验收固定夹具含数字 2、10、20、3 及同名行。pageSize=2 时升序第 1 页为 2、3，第 2 页为 10、20，降序反向。026 的非默认列按真实字段类型适配，至少验证数字排序和文本排序，以及选择/打开原业务记录。关闭本地示例后仍能用 app 的普通入口重开。
- 实例身份绑定真实挂载，重绘稳定，卸载重建不复用。仅事件 ACK 不足以验收，普通动作须在调用方读回相应状态。相同 revision 下若影响动作的实际内容改变，仍须废弃旧动作。错误、焦点、禁用和等待态可由界面及工具发现。
- 样式用现有主题、字段和操作区。浅深色、长中文文案、420×560 窄窗按实际截图和操作核验，文字缺失按 Q-01 记录。消费方仍掌握正常页面布局。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/data-table-view.md | 局部实现或已有基础标签 → 统一组件、受控数据、事件和失败语义 | 一个正式包供多个应用复用 | AC-01,AC-02 |
| SD-02 | add | docs/specs/ui/data-table-view.md | 分散消费 → 真实应用接入、运行矩阵和自动验收 | 固定可交付范围与运行证据 | AC-03,AC-04,AC-05 |

拟实施树 `D:/autostack/.wt/ui-127/auto-ui`，分支 `codex/ui-127-data-table-view`。执行和复审使用同一树。T-01 产出新增 `docs/reviews/plan127/decisions.md`，记录最小夹具、实际依赖、命令、失败边界及下一可执行任务。

## 6. 测试设计

以下是尚待实施的用例。T-05 使定向工具测试和产品脚本可运行。实施、自检、独立评审按阶段接续，实际命令及受测版本写入收据。

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01,AC-02 | 独立表格，两真实后端中排序、同名行单选、重复列/行 ID 负控 | 表头、数据和事件一致，重复 ID 不给可操作歧义行，移根可运行。 |
| V-02 | AC-02,AC-03 | 026 数据浏览视图，V-01 夹具变体跨两页、换表及旧动作 | 独立排序 oracle 与两页 ID 相等。晚到节点不命中新行。失败/空状态不沿用错误表名。保留原业务查询入口和 113 受影响验收。 |
| V-03 | AC-01,AC-04 | 分页与可选固定行高场景，滚动/尾项或退出重开 | 分页无丢行和重复事件。如实际启用 VList，以 126 的计数/滚动和尾行选择做对照，记录原生与 Vue 各自入口。 |
| V-04 | AC-01,AC-04,AC-05 | 正式包从第二绝对根导入运行，缺依赖对照，四平台操作及启动/关闭/重开 | 正常包闭包可复现，缺包具名失败。工具实际调用、应用读回、截图、拥有进程与端口回收齐备。 |

拟议命令。T-01 找到可用工具及实际启动配置，T-05 新增下列入口并沿现有产品门的 runner、端口和会话设施。

```text
cargo test -p auto-ui-tools --test data_table_view_component
python tests/product/verify_data_table_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <native-proof> --backend native
python tests/product/verify_data_table_view.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --browser-mcp-config <config>
```

- Windows native VM、Linux native VM、Windows Vue、Linux Vue 各自留证。native 使用 `auto run -r vm` 与应用实际后端，按本轮窗口和非空 MCP 树归属操作。Vue 启动真实生成页，以普通浏览器输入及已有浏览器 MCP 提供方操作。Playwright 回放和 MCP 结果各自记录。Linux 按路线现有 VMware 方案，环境或提供方缺失记 not_run，保持对应验收开放。若启用 VList，支持矩阵增加该可选执行路径的独立结果。普通分页照常验证。
- 由当前 live 树发现实际节点，走当前会话普通 action/type/keyboard，在应用状态或正常持久层读取结果。旧节点和失败用例配当前有效正例。原生通过正常工具操作，无系统前台焦点前置。驱动不使用直接改状态或调用内部 handler 模拟用户成功。
- 无人值守脚本用隔离数据、独立端口/浏览器配置和有限等待。正常退出后验证本轮拥有的进程与端口释放，重开并触发一次有效动作。失败保留最后树、日志与截图并清理自有进程。每格 report.json 记录实际命令、程序与包版本摘要、断言、失败负控、视觉和重开。已关闭端口的 MCP 负控要求有界连接拒绝。缺运行或实际业务读回不得汇总为通过。

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
|---|---|---|
| AC-01 | work | 正式包两端可导入、运行和移根。对比缺依赖及现有注册入口。 |
| AC-02 | work | §5 组件状态、身份、键盘和消息合同经 §6 正反例实测，合法操作与调用方读回一致。 |
| AC-03 | work | 真实消费者接入正式包，原业务路径和本计划目标均有应用读回。 |
| AC-04 | work | 四平台逐项验证普通操作、MCP、业务结果及负控。平台/提供方验收缺失单列。 |
| AC-05 | work | 无人值守生命周期、实际截图、受影响回归、正式包用法和增量提案可复核。 |
| AC-06 | review | 独立复审按实际实现提交核对 AC-01…05 与 SD，必需条件均有证据。 |
| AC-07 | merge | 以评审版本落主，沉淀正式规范及路线、归档和清理收据。 |

## 8. 执行步骤

若执行环境提供任务列表，实施前登记以下任务 ID。

- [ ] T-01 验证现有接缝和最小消费
  - owner_stage: work。无前置待交付组件。在真窗口和生成 Vue 中验证两列、同名不同 ID、表头排序事件及嵌套 PaginationControl 到应用读回。另用显式固定行高受控列表对勘 VList 能力，记录哪些能力进入可选接入以及对应证据。若没有可复用的双端虚拟化入口，保留分页，记录独立后续项。 写 `docs/reviews/plan127/decisions.md`，记录探针入口、工具、依赖和分平台可运行路径。AC-01/04。
- [ ] T-02 实现正式组件模型
  - owner_stage: work。依赖 T-01。新增 `packages/data-table-view/` 下 package.at、pac.at 和组件源码。完成 §5 模型、身份和协议，由 V-01 的正反例区分行为。AC-01/02。
- [ ] T-03 接入视图、键盘和语义
  - owner_stage: work。依赖 T-02。同包接现有主题和事件，新增 `examples/data-table-view/`。完成本地草稿、焦点及可发现动作。V-01/02，AC-02/04。
- [ ] T-04 迁移并验证消费者
  - owner_stage: work。依赖 T-03。迁移 026 的数据浏览表，保留业务查询、SQL 结果页、编辑/权限及已有分页读回。经 T-01 核验可行时再接可选 VList 场景。 使用 §6 真实入口检验，AC-03。
- [ ] T-05 完成四平台及无人值守验收
  - owner_stage: work。依赖 T-04。新增 `crates/auto-ui-tools/tests/data_table_view_component.rs`、`tests/product/verify_data_table_view.py` 及必要夹具，以 §6 命令和 V-01…04 验证。AC-01…05。
- [ ] T-06 准备规范与交接
  - owner_stage: work。依赖 T-05。产出包 README、可运行导入示例、`docs/reviews/plan127/` 证据及 SD-01/02 提案。AC-05。
- [ ] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。用同一树核对版本、原消费回归与验收负控，逐项决定 AC-01…05、SD-01/02。AC-06。
- [ ] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 pass。落主后核验规范字节、包版本、路线链接、归档和实际清理。AC-07。

## 9. 复审记录

2026-11-26。stage: new / PLAN-127 r1 / outcome: pass / next: work/T-01。新增 T-01…08、AC-01…07、SD-01/02。当前 0/8，静态核对来源、计划结构和引用。上述产品用例为待实施合同。

## 10. 待澄清事项

当前无须用户补充产品决策。T-01 按 §5/§8 核验源码接缝、运行器与工具证据。发现共享机制缺口时记录最小复现、影响范围及归属。不同平台的不可用路径按 §6 保持显式，支持范围变更单列修订。
