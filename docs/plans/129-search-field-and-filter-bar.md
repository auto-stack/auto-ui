---
plan_id: PLAN-129
status: drafting
feature_name: SearchField 与 FilterBar 共用搜索筛选
author: [Codex]
created_at: 2026-11-26
updated_at: 2026-11-26
plan_revision: 1
current_step: 0
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/search-filter.md]
touched_goals: []
---

# PLAN-129 SearchField 与 FilterBar 共用搜索筛选

## 0. 变更摘要

将组件库路线 CL-28 纳入实施。目标与进度登记见[组件扩展路线](../design/autoui/component-library-extension-strategy.md)。当前为 r1，0/8。

## 1. 目标

抽取 FileManager、AssetBrowser 的搜索、清空、筛选条件与结果提示。SearchField 独立使用，FilterBar 组合 SearchField 和受控筛选组。保留实时搜索与显式搜索两种现有交互。

应用持查询、排序、目录扫描、分页、异步结果和权限。首版支持固定枚举单选筛选组、全部/重置和状态摘要。自由查询语言、全局搜索索引、远端建议、日期条件联动留后续。

## 2. 架构方案

普通输入驱动局部草稿。live 模式在每次有效输入后请求应用查询，submit 模式仅 Enter/按钮提交。筛选请求使用当前已确认文本。应用接受更新后返回受控值和查询代次，并发布结果状态。组件提供统一可见控件和事件，应用继续计算结果。

新增正式包 `packages/search-filter/`。同一 `.at` 交互模型用于 native VM 与 Vue，通过普通可见控件、受控参数和 JSON 消息接入。实例局部焦点和草稿独立，外部业务数据继续由调用方持有。

## 3. 技术栈

复用正式包的 package.at/pac.at 依赖机制、现有主题及标准控件。原生走实际 VM/Iced，Vue 走实际生成页和浏览器。遇到缺失机制先依据 T-01 探针选取最小通用接缝。以现有包导入和[原生验证规范](../specs/runtime/native-vm-app-validation.md)的普通操作作为基线。

## 4. 需求分析与背景调查

2026-11-26 用户授权制定四项实施计划。本轮交付本仓计划和路线索引。后续同一计划的实施范围为本仓组件、消费示例、必要共享接缝及回归。外部源码供只读核验。当前无指定模型、预算、并行或跨仓写入安排。

本次观察 auto-ui HEAD `a69a3df4fe8c75ddf8d5d0d8af33d1e9e3810fcb`。现有交付以[规范入口](../specs/README.md)与下列源码或归档为准。T-01 复核实施基线、实际源码摘要和依赖版本。

| 已核来源 | 复用位置及差额 |
|---|---|
| `examples/ui/027-file-manager/src/front/app.at` 的 SetSearch | oninput 立即设置 search_q 并导航到当前目录以刷新。迁移为 SearchField live，保留真实目录和现有筛选匹配，兼顾 114 已交付验证。 |
| `packages/asset-browser/asset_browser.at` 的 SearchInput / DoSearch / SetKind | 搜索草稿依 Enter/按钮提交，类型调整使用已提交文本，发原 queryRequested。迁移为 FilterBar submit，保留分类/分页、旧查询响应隔离和 109 集合视图。 |
| [AssetBrowser 规范](../specs/ui/asset-browser.md)、[CollectionView 规范](../specs/ui/collection-view.md)、[114 FileManager 收据](archived/114-autoui-file-manager-av-vue.md) | 按既有应用合同确认真实数据和权限。回归 091/109 的嵌套消息，不私改公共事件。 |

## 5. 详细设计

- SearchField props 为 value、placeholder、mode=live|submit、scopeId、revision、disabled。FilterBar 加 groups、filters、resultCount、status=idle|loading|ready|error、errorMessage 和 showReset。组记录含 id/label/options，选项含 id/label/disabled。filters 为组 ID 到选项 ID 的受控映射，缺组表示全部。组 ID 和组内选项 ID 唯一，重复或未知选项具名报错并阻止歧义请求。结果数未知用 -1，各应用决定提示文案，加载/空结果/错误可分别观察。
- SearchField 发 queryRequested(str)，FilterBar 发 criteriaRequested(str)，统一 JSON 带 instanceToken/scopeId/baseRevision/seq、text、reason（input/submit/clear/filter/reset）。FilterBar 消息附完整 filters。live 每次有效 UI 变更最多一条，同值、重复 input/change 零新增。submit 输入仅更新草稿，Enter 与按钮走同一提交函数。清空立即提交空文本且保留其他筛选，reset 清空全部，任一动作最多一条请求。
- 显式模式更改筛选带已确认文本，未提交草稿仍保留。调用方普通筛选/结果回传不能冲掉草稿。显式重置或换 scope 才重基线。输入法组合未完成时保持草稿，组合结束后按模式处理。禁用禁止请求；正在查询仍可输入新的条件，应用通过当前 scope/queryId 拒绝旧结果。组件不会因为空列表推断无匹配。
- AssetBrowser 适配发原 queryRequested，保留 folderId/pageSize，文本或类型实际变化回 page=1。FileManager 接给原 SetSearch，保留目录、视图模式及权限。组件状态支持两个同名实例及卸载重开，旧节点与晚回传不能污染当前结果。
- 实例身份绑定真实挂载，重绘稳定，卸载重建不复用。仅事件 ACK 不足以验收，普通动作须在调用方读回相应状态。相同 revision 下若影响动作的实际内容改变，仍须废弃旧动作。错误、焦点、禁用和等待态可由界面及工具发现。
- 样式用现有主题、字段和操作区。浅深色、长中文文案、420×560 窄窗按实际截图和操作核验，文字缺失按 Q-01 记录。消费方仍掌握正常页面布局。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/search-filter.md | 局部实现或已有基础标签 → 统一组件、受控数据、事件和失败语义 | 一个正式包供多个应用复用 | AC-01,AC-02 |
| SD-02 | add | docs/specs/ui/search-filter.md | 分散消费 → 真实应用接入、运行矩阵和自动验收 | 固定可交付范围与运行证据 | AC-03,AC-04,AC-05 |

拟实施树 `D:/autostack/.wt/ui-129/auto-ui`，分支 `codex/ui-129-search-field-and-filter-bar`。执行和复审使用同一树。T-01 产出新增 `docs/reviews/plan129/decisions.md`，记录最小夹具、实际依赖、命令、失败边界及下一可执行任务。

## 6. 测试设计

以下是尚待实施的用例。T-05 使定向工具测试和产品脚本可运行。实施、自检、独立评审按阶段接续，实际命令及受测版本写入收据。

| Case | AC | 真实入口与输入 | 可区分的结果 |
|---|---|---|---|
| V-01 | AC-01,AC-02 | live/submit 对照、两输入同名、组合输入、清空/重置 | live 在有效输入时一次请求，submit 等普通提交，清空/reset 载荷正确，组合未结束零提前提交。 |
| V-02 | AC-02,AC-03 | 027 真目录与 AssetBrowser 查询，先打草稿再切类型、快速 A→B | AssetBrowser 类型仍查已提交文本，页码正确，后到 A 不覆盖 B。027 即时列表精确匹配且不改变路径。 |
| V-03 | AC-03,AC-04 | 普通浏览器和原生 MCP，空/错/恢复、禁用、旧节点、重开 | 两真实应用读回，点击/输入不双发，无权限变化。输入法事件另以适配层复验，普通 MCP type 只证明最终文本。 |
| V-04 | AC-01,AC-04,AC-05 | 正式包从第二绝对根导入运行，缺依赖对照，四平台操作及启动/关闭/重开 | 正常包闭包可复现，缺包具名失败。工具实际调用、应用读回、截图、拥有进程与端口回收齐备。 |

拟议命令。T-01 找到可用工具及实际启动配置，T-05 新增下列入口并沿现有产品门的 runner、端口和会话设施。

```text
cargo test -p auto-ui-tools --test search_field_and_filter_bar_component
python tests/product/verify_search_field_and_filter_bar.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <native-proof> --backend native
python tests/product/verify_search_field_and_filter_bar.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --browser-mcp-config <config>
```

- Windows native VM、Linux native VM、Windows Vue、Linux Vue 各自留证。native 使用 `auto run -r vm` 与应用实际后端，按本轮窗口和非空 MCP 树归属操作。Vue 启动真实生成页，以普通浏览器输入及已有浏览器 MCP 提供方操作。Playwright 回放和 MCP 结果各自记录。Linux 按路线现有 VMware 方案，环境或提供方缺失记 not_run，保持对应验收开放。Vue 使用真实 composition 事件序列。原生在既有输入桥验证 preedit/commit，另跑普通文字 MCP，不用整串替换结果推断输入法行为。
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
  - owner_stage: work。无前置待交付组件。在普通搜索页和复用既有嵌套结构的最小样本中验证一次输入只产生一次预期的查询请求。保留 027 的 live 与 091 的 submit 差异，重点测按键、oninput/onchange 及回传时序。 写 `docs/reviews/plan129/decisions.md`，记录探针入口、工具、依赖和分平台可运行路径。AC-01/04。
- [ ] T-02 实现正式组件模型
  - owner_stage: work。依赖 T-01。新增 `packages/search-filter/` 下 package.at、pac.at 和组件源码。完成 §5 模型、身份和协议，由 V-01 的正反例区分行为。AC-01/02。
- [ ] T-03 接入视图、键盘和语义
  - owner_stage: work。依赖 T-02。同包接现有主题和事件，新增 `examples/search-filter/`。完成本地草稿、焦点及可发现动作。V-01/02，AC-02/04。
- [ ] T-04 迁移并验证消费者
  - owner_stage: work。依赖 T-03。迁移 027 的搜索输入和 AssetBrowser 的搜索/类型栏。保留 091 查询消息形状及 109 列表，复跑真实资源与文件用例。 使用 §6 真实入口检验，AC-03。
- [ ] T-05 完成四平台及无人值守验收
  - owner_stage: work。依赖 T-04。新增 `crates/auto-ui-tools/tests/search_field_and_filter_bar_component.rs`、`tests/product/verify_search_field_and_filter_bar.py` 及必要夹具，以 §6 命令和 V-01…04 验证。AC-01…05。
- [ ] T-06 准备规范与交接
  - owner_stage: work。依赖 T-05。产出包 README、可运行导入示例、`docs/reviews/plan129/` 证据及 SD-01/02 提案。AC-05。
- [ ] T-07 独立复审
  - owner_stage: review。依赖 T-01…06。用同一树核对版本、原消费回归与验收负控，逐项决定 AC-01…05、SD-01/02。AC-06。
- [ ] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 pass。落主后核验规范字节、包版本、路线链接、归档和实际清理。AC-07。

## 9. 复审记录

2026-11-26。stage: new / PLAN-129 r1 / outcome: pass / next: work/T-01。新增 T-01…08、AC-01…07、SD-01/02。当前 0/8，静态核对来源、计划结构和引用。上述产品用例为待实施合同。

## 10. 待澄清事项

当前无须用户补充产品决策。T-01 按 §5/§8 核验源码接缝、运行器与工具证据。发现共享机制缺口时记录最小复现、影响范围及归属。不同平台的不可用路径按 §6 保持显式，支持范围变更单列修订。
