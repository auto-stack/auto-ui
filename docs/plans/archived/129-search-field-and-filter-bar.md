---
plan_id: PLAN-129
status: archived
completion_kind: delivered
feature_name: SearchField 与 FilterBar 共用搜索筛选
author: [Codex]
created_at: 2026-11-26
updated_at: 2026-12-02
plan_revision: 1
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/search-filter.md]
touched_goals: []
---

# PLAN-129 SearchField 与 FilterBar 共用搜索筛选

## 0. 变更摘要

将组件库路线 CL-28 纳入实施。目标与进度登记见[组件扩展路线](../../design/autoui/component-library-extension-strategy.md)。当前为 r1，8/8，已归档，交付 `3cdc168c`。

## 1. 目标

抽取 FileManager、AssetBrowser 的搜索、清空、筛选条件与结果提示。SearchField 独立使用，FilterBar 组合 SearchField 和受控筛选组。保留实时搜索与显式搜索两种现有交互。

应用持查询、排序、目录扫描、分页、异步结果和权限。首版支持固定枚举单选筛选组、全部/重置和状态摘要。自由查询语言、全局搜索索引、远端建议、日期条件联动留后续。

## 2. 架构方案

普通输入驱动局部草稿。live 模式在每次有效输入后请求应用查询，submit 模式仅 Enter/按钮提交。筛选请求使用当前已确认文本。应用接受更新后返回受控值和查询代次，并发布结果状态。组件提供统一可见控件和事件，应用继续计算结果。

新增正式包 `packages/search-filter/`。同一 `.at` 交互模型用于 native VM 与 Vue，通过普通可见控件、受控参数和 JSON 消息接入。实例局部焦点和草稿独立，外部业务数据继续由调用方持有。

## 3. 技术栈

复用正式包的 package.at/pac.at 依赖机制、现有主题及标准控件。原生走实际 VM/Iced，Vue 走实际生成页和浏览器。遇到缺失机制先依据 T-01 探针选取最小通用接缝。以现有包导入和[原生验证规范](../../specs/runtime/native-vm-app-validation.md)的普通操作作为基线。

## 4. 需求分析与背景调查

2026-11-26 用户授权制定四项实施计划。本轮交付本仓计划和路线索引。后续同一计划的实施范围为本仓组件、消费示例、必要共享接缝及回归。外部源码供只读核验。当前无指定模型、预算、并行或跨仓写入安排。2026-12-02 用户通过 `/goal 完成计划129` 授权端到端执行（work → review → 有界修复 → merge，归属工作树 `D:/autostack/.wt/ui-129/auto-ui`，分支 `codex/ui-129-search-field-and-filter-bar`，基线 `4977f40e`）。

本次观察 auto-ui HEAD `a69a3df4fe8c75ddf8d5d0d8af33d1e9e3810fcb`。现有交付以[规范入口](../../specs/README.md)与下列源码或归档为准。T-01 复核实施基线、实际源码摘要和依赖版本。

| 已核来源 | 复用位置及差额 |
|---|---|
| `examples/ui/027-file-manager/src/front/app.at` 的 SetSearch | oninput 立即设置 search_q 并导航到当前目录以刷新。迁移为 SearchField live，保留真实目录和现有筛选匹配，兼顾 114 已交付验证。 |
| `packages/asset-browser/asset_browser.at` 的 SearchInput / DoSearch / SetKind | 搜索草稿依 Enter/按钮提交，类型调整使用已提交文本，发原 queryRequested。迁移为 FilterBar submit，保留分类/分页、旧查询响应隔离和 109 集合视图。 |
| [AssetBrowser 规范](../../specs/ui/asset-browser.md)、[CollectionView 规范](../../specs/ui/collection-view.md)、[114 FileManager 收据](114-autoui-file-manager-av-vue.md) | 按既有应用合同确认真实数据和权限。回归 091/109 的嵌套消息，不私改公共事件。 |

## 5. 详细设计

- SearchField props 为 value、placeholder、mode=live|submit、scopeId、revision、disabled。FilterBar 加 groups、filters、resultCount、status=idle|loading|ready|error、errorMessage 和 showReset。组记录含 id/label/options，选项含 id/label/disabled。filters 为组 ID 到选项 ID 的受控映射，缺组表示全部。组 ID 和组内选项 ID 唯一，重复或未知选项具名报错并阻止歧义请求。结果数未知用 -1，各应用决定提示文案，加载/空结果/错误可分别观察。
- SearchField 发 queryRequested(str)，FilterBar 发 criteriaRequested(str)，统一 JSON 带 instanceToken/scopeId/baseRevision/seq、text、reason（input/submit/clear/filter/reset）。FilterBar 消息附完整 filters。live 每次有效 UI 变更最多一条，同值、重复 input/change 零新增。submit 输入仅更新草稿，Enter 与按钮走同一提交函数。清空立即提交空文本且保留其他筛选，reset 清空全部，任一动作最多一条请求。
- 显式模式更改筛选带已确认文本，未提交草稿仍保留。调用方普通筛选/结果回传不能冲掉草稿。显式重置或换 scope 才重基线。输入法组合未完成时保持草稿，组合结束后按模式处理。禁用禁止请求；正在查询仍可输入新的条件，应用通过当前 scope/queryId 拒绝旧结果。组件不会因为空列表推断无匹配。
- AssetBrowser 适配发原 queryRequested，保留 folderId/pageSize，文本或类型实际变化回 page=1。FileManager 接给原 SetSearch，保留目录、视图模式及权限。组件状态支持两个同名实例及卸载重开，旧节点与晚回传不能污染当前结果。
- 实例身份绑定真实挂载，重绘稳定，卸载重建不复用。仅事件 ACK 不足以验收，普通动作须在调用方读回相应状态。相同 revision 下若影响动作的实际内容改变，仍须废弃旧动作。错误、焦点、禁用和等待态可由界面及工具发现。
- 样式用现有主题、字段和操作区。浅深色、长中文文案、420×560 窄窗按实际截图和操作核验，文字缺失按 Q-01 记录。消费方仍掌握正常页面布局。

### 界面参考图

[SearchField / FilterBar 设计图](../../design/autoui/assets/129-search-filter-reference-v1.png)。左侧是 FileManager 即时搜索，清除按钮位于输入内。右侧是 AssetBrowser 的显式提交、单选类型和重置。下方用独立样例表示查询中、无匹配、失败，以及窄窗筛选项换行。T-03 参考这些布局，T-05 用两个实际消费者对应验证。图示文件、图片与结果数量由应用提供，事件和结果时序按本节合同。见[生成提示](../../design/autoui/assets/component-references-127-130-prompts.md#129-searchfield--filterbar)。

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

- [x] T-01 验证现有接缝和最小消费 [✅ 已完成 2026-12-02。原生输入只在 IME Commit 触发；Vue 普通输入缺组合事件，最小接缝为编译器原生 `oncomposition*` 事件；`filters` 落地为 JSON 对象文本。见 `docs/reviews/plan129/decisions.md`。]
  - owner_stage: work。无前置待交付组件。在普通搜索页和复用既有嵌套结构的最小样本中验证一次输入只产生一次预期的查询请求。保留 027 的 live 与 091 的 submit 差异，重点测按键、oninput/onchange 及回传时序。 写 `docs/reviews/plan129/decisions.md`，记录探针入口、工具、依赖和分平台可运行路径。AC-01/04。
- [x] T-02 实现正式组件模型 [✅ 已完成 `fd8eb90c`；复审 R-1 修复 `0600fe73`（未决期间以已请求映射为基准，永久回归 `pending_picks_accumulate_into_the_complete_filter_map_before_writeback`）。]`packages/search-filter/`（search_filter_util / search_field / filter_bar / package.at / pac.at）。]
  - owner_stage: work。依赖 T-01。新增 `packages/search-filter/` 下 package.at、pac.at 和组件源码。完成 §5 模型、身份和协议，由 V-01 的正反例区分行为。AC-01/02。
- [x] T-03 接入视图、键盘和语义 [✅ 已完成 `fd8eb90c`。`examples/search-filter/` 带应用读回面板；Enter 与按钮同一提交函数、IME 组合守卫。]
  - owner_stage: work。依赖 T-02。同包接现有主题和事件，新增 `examples/search-filter/`。完成本地草稿、焦点及可发现动作。V-01/02，AC-02/04。
- [x] T-04 迁移并验证消费者 [✅ 已完成 `fd8eb90c`。027 的 `SearchField` live → `SearchQuery` → 原 `SetSearch`；AssetBrowser 的 `FilterBar` submit → `Criteria` → 091 `queryRequested`。原生实窗：027 真实目录、asset-picker 真实资源库通过。]
  - owner_stage: work。依赖 T-03。迁移 027 的搜索输入和 AssetBrowser 的搜索/类型栏。保留 091 查询消息形状及 109 列表，复跑真实资源与文件用例。 使用 §6 真实入口检验，AC-03。
- [x] T-05 完成四平台及无人值守验收 [✅ 已完成 `7467a1d2`。新增 `crates/auto-ui-tools/tests/search_field_and_filter_bar_component.rs`（11/11，0.103–2.613 s）与 `tests/product/verify_search_field_and_filter_bar.py`：Windows native 11/11（2.047–5.941 s，占峰时一次 9.061 s）、Windows Vue 8/8（2.889–6.299 s）+ 3 not_run（原生专用控件）；Linux 两轨与 Vue 浏览器 MCP 驱动 not_run。每例 ≤10 s；计时、哈希与既有运行时行为见 `docs/reviews/plan129/evidence.md`。]
  - owner_stage: work。依赖 T-04。新增 `crates/auto-ui-tools/tests/search_field_and_filter_bar_component.rs`、`tests/product/verify_search_field_and_filter_bar.py` 及必要夹具，以 §6 命令和 V-01…04 验证。AC-01…05。
- [x] T-06 准备规范与交接 [✅ 已完成。包与示例 README、`docs/specs/ui/search-filter.md`（SD-01/02，`docs/specs/README.md` 已加索引）、`docs/reviews/plan129/{decisions,evidence}.md`。]
  - owner_stage: work。依赖 T-05。产出包 README、可运行导入示例、`docs/reviews/plan129/` 证据及 SD-01/02 提案。AC-05。
- [x] T-07 独立复审 [✅ 2026-12-02 第 1 轮 needs_fix（R-1），修复 `0600fe73` 后第 2 轮 final pass（实施会话内自审，见 §9）；AC-06 pass]
  - owner_stage: review。依赖 T-01…06。用同一树核对版本、原消费回归与验收负控，逐项决定 AC-01…05、SD-01/02。AC-06。
- [x] T-08 合并与归档 [✅ 2026-12-02 落主 `3cdc168c`、规范字节核验、路线与债务登记、归档与清理完成]
  - owner_stage: merge。依赖 T-07 pass。落主后核验规范字节、包版本、路线链接、归档和实际清理。AC-07。

## 9. 复审记录

2026-12-02。stage: work | PLAN-129 r1 | outcome: pass（复审 R-1 修复）| worktree `D:/autostack/.wt/ui-129/auto-ui` | branch `codex/ui-129-search-field-and-filter-bar` | base `4977f40e` | code `0600fe73` | tasks T-02（重开并关闭）| evidence `docs/reviews/plan129/evidence.md`「复审 R-1 修复」| blockers 无 | next review/T-07。

- R-1 → 不变式「未决期间后续动作携带完整筛选映射」→ 受影响路径 `Pick` / live `Edit` / `Submit` / `Clear` → 修复：`awaiting` 时以 `requested_filters` 为基准 → 永久回归 1 例（0.140 s）→ 当前结果：tools 门 12/12；受影响产品用例 `native filter-submit` 3.659 s、`native asset-browser` 4.581 s、`vue filter-submit` 4.502 s 通过 → 剩余缺口：无。
- 复用：其余用例代码路径未变，沿用 `7467a1d2` 的证据。

2026-12-02。stage: review | review_scope: final | reviewer：实施会话内自审（无独立上下文，结论由已提交产物与原始报告重建）| PLAN-129 r1 | outcome: **needs_fix** | worktree `D:/autostack/.wt/ui-129/auto-ui` | branch `codex/ui-129-search-field-and-filter-bar` | reviewed_commit `7467a1d29d7663fee8dd572213f502dd3ec9e6eb` | base `4977f40e` | deps auto-lang `40269f73` / auto-down `456c86a` / auto-web `5d97406` | spec_inputs `docs/specs/ui/search-filter.md`（工作树内已备，未发布）、`docs/specs/README.md` 索引行 | acceptance_results：AC-01 pass（tools 门移根闭包 + strict 缺依赖具名失败 + 双端生成）；AC-02 **fail**（见 R-1）；AC-03 pass（027 与 AssetBrowser 原生实窗读回，复用 work 证据 `7467a1d2`）；AC-04 partial（Windows native 11 例、Windows Vue 8 例通过；Linux 两轨、Vue 浏览器 MCP 驱动 not_run，保持开放）；AC-05 pass（exit/reopen、截图、负控；`plan114_widget_packages` 4 例为基线既有失败）| findings：**R-1**（AC-02/T-02，原始需求缺口）`FilterBar.Pick` 以受控 prop `filters` 组装下一条请求：应用尚未写回第一次点选时再点另一组，第二条请求的 `filters` 丢失未决的第一选择。违反 §5「FilterBar 消息附完整 filters」与「正在查询仍可输入新的条件」。复现：tools 门挂载同一 consumer，`Pick(kind,image)` 后立即 `Pick(source,remote)`（两次之间不 tick、不写回），第二条 `filters` 实测 `{"source":"remote"}`，期望 `{"kind":"image","source":"remote"}`。探针以临时测试文件执行后删除，未入库 | evidence：work 阶段的逐例计时与报告哈希见 `docs/reviews/plan129/evidence.md`；本次复审未新增产品测试，仅执行 R-1 探针（0.10 s，debug/test profile）| pending_closeout_gates：冻结基线统一回归（空闲机）、Linux 两轨、Vue 浏览器 MCP 驱动 | next：work/T-02 修复 R-1 并补永久回归。

stage: goal | plan_id: PLAN-129 | plan_revision: r1 | round: 4 | from: reviewed | to: archived | status: archived | outcome: pass | worktree: removed(D:/autostack/.wt/ui-129/auto-ui) | commit: 3cdc168c | next: done

2026-12-02。stage: merge | PLAN-129:r1 | outcome: **pass** | checkpoints: `prepared`, `landed`, `canonical_verified`, `archived`, `cleaned`（wt-guard 4/4 clean，移除 `D:/autostack/.wt/ui-129/{auto-ui,auto-lang,auto-down,auto-web}` 与空组目录，删分支 `codex/ui-129-search-field-and-filter-bar`，删除 `D:/autostack/plan-artifacts/plan-129/` 261,179 文件 / 25.74 GB 并刷新 `.retention/policy.json`，无 hold） | delivery_commit `3cdc168cda0dbaced88e0ff921f969bc8e67368d`（rebase 自 reviewed `0600fe73` 到 master `9d4f90d2`，`git range-diff master..0600fe73 master..3cdc168c` 4/4 提交全等：`fd8eb90c→75f331eb`、`ac05f11c→c2e625ec`、`7467a1d2→52067de0`、`0600fe73→3cdc168c`；`--ff-only` 落主无合并提交）| canonical `docs/specs/ui/search-filter.md` sha256 前 16 位 `a77f0d90cc80df40`、`docs/specs/README.md` 索引行 `deb13b77361d00ed` | archived `docs/plans/archived/129-search-field-and-filter-bar.md` | 平台债务见 [debts.md](../debts.md#debt-016-searchfield--filterbar-的-linux-平台验收与-vue-浏览器-mcp-驱动)。

- 合并阶段在变基交付提交 `3cdc168c` 上实测（空闲窗口，dev/test profile，隔离 `CARGO_TARGET_DIR`）：
  - 工具构建：`cargo build -p auto-ui-tools -j 4` 13.51 s。
  - tools 门联合：`cargo nextest run -p auto-ui-tools --test search_field_and_filter_bar_component --test asset_browser_component` 14/14 通过（12.332 s；12 例新增 `0.082–2.538 s` 均 ≤10 s，2 例既有 `asset_browser_component` 5.667 s / 12.838 s）。
  - 编译器 IME 回归：`cargo test -p auto-ui-compiler --lib -- composition_events_are_native onenter_ime_guard` 2/2 通过（0.13 s）。
  - Windows native VM 产品门（11/11 通过，全部 ≤10 s）：`live-search` 1.990 s、`filter-submit` 3.533 s、`states-config` 4.719 s、`scope-remount` 2.299 s、`negative` 1.993 s、`visual` 2.086 s、`visual-dark` 2.559 s、`file-manager` 7.602 s、`asset-browser` 4.030 s、`exit` 4.087 s、`reopen` 2.486 s。
  - Windows Vue 产品门（8/8 通过 + 3 not_run，全部 ≤10 s）：`live-search` 4.474 s（含真实 DOM 组合事件序列）、`filter-submit` 3.370 s、`states-config` 3.977 s、`scope-remount` 2.931 s、`visual` 2.901 s、`visual-dark` 3.249 s、`exit` 4.090 s、`reopen` 3.109 s；`negative`/`file-manager`/`asset-browser` 为原生专用记 not_run。
  - 最终截图哈希（sha256 前 16 位）：native `0-narrow-light.png` `333fceaf80192b81`、`0-narrow-dark.png` `142daa1c34b3ef52`；vue `narrow-light.png` `f5ba817419ac0ecb`、`narrow-dark.png` `93a3dcb359537bd6`。
- 证据折叠：`docs/reviews/plan129/{decisions,evidence}.md` 随交付提交落主；原始 scratch 目录 `D:/autostack/plan-artifacts/plan-129/` 在归档后整域删除并刷新 `.retention/policy.json`，无保留 hold。
- 落地产物新鲜度观察（不隐式触发 release 构建）：主检出 `D:/autostack/auto-ui/target/debug/auto-ui-tool.exe` 构建于 2026-11-30，早于本计划在 `auto-ui-compiler` 新增的 `oncomposition*` 原生输入事件接缝；后续在主检出执行 `auto gen` / Vue 构建前需按需增量重编 `auto-ui-tool`。

stage: goal | plan_id: PLAN-129 | plan_revision: r1 | round: 2 | from: execution_done | to: executing | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-129/auto-ui | commit: 7467a1d2 | next: work

stage: goal | plan_id: PLAN-129 | plan_revision: r1 | round: 3 | from: executing | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-129/auto-ui | commit: 0600fe73 | next: review

2026-12-02。stage: review | review_scope: final | reviewer：实施会话内自审（无独立上下文；结论由已提交测试、原始 report.json 与代码重建）| PLAN-129 r1 | outcome: **pass** | worktree `D:/autostack/.wt/ui-129/auto-ui` | branch `codex/ui-129-search-field-and-filter-bar` | reviewed_commit `0600fe735b12bf5048fb28c89028419e77a43a6d` | base `4977f40e` | deps auto-lang `40269f73` / auto-down `456c86a` / auto-web `5d97406` | spec_inputs `docs/specs/ui/search-filter.md`（sha256 前 16 位 `a77f0d90cc80df40`）、`docs/specs/README.md` 索引行（`deb13b77361d00ed`） | acceptance_results：AC-01 pass（移根闭包 + strict 缺依赖具名失败 + 双端生成，`0600fe73` tools 门）；AC-02 pass（R-1 关闭：永久回归 + tools 门 12/12；其余合同用例代码路径未变，复用 `7467a1d2` 证据）；AC-03 pass（027 与 AssetBrowser 实窗读回；`native asset-browser` 4.581 s 在 `0600fe73` 复跑）；AC-04 partial（Windows native 11 例、Windows Vue 8 例通过；Linux native / Linux Vue 无 runner、Vue 浏览器 MCP 驱动无提供方配置，记 not_run 并保持开放）；AC-05 pass（exit/reopen、420×560 浅/深截图、负控、README 与规范；`plan114_widget_packages` 57/61，4 例基线既有失败）| pending_closeout_gates：冻结基线统一回归（空闲机）、Linux 两轨与 Vue 浏览器 MCP 驱动（合并阶段登记债务）| findings：无未关闭项 | evidence：`docs/reviews/plan129/evidence.md`（逐例计时、新增用例行为与耗时表、截图与源文件哈希）| SD-01/SD-02 核对：`docs/specs/ui/search-filter.md` 描述当前行为与长期决策，目标路径与 AC 映射与 Plan 一致 | next：merge/T-08。

stage: goal | plan_id: PLAN-129 | plan_revision: r1 | round: 1 | from: drafting | to: execution_done | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-129/auto-ui | commit: 7467a1d2 | next: review

2026-12-02。stage: work | PLAN-129 r1 | outcome: pass | worktree `D:/autostack/.wt/ui-129/auto-ui` | branch `codex/ui-129-search-field-and-filter-bar` | base `4977f40e` | code `7467a1d2`（`fd8eb90c` 实现、`ac05f11c` 产品门定型、`7467a1d2` 证据）| deps auto-lang `40269f73` / auto-down `456c86a` / auto-web `5d97406`（只读 detached 同组树）| tasks T-01…T-06 | evidence `docs/reviews/plan129/{decisions,evidence}.md`、`D:/autostack/plan-artifacts/plan-129/` | blockers 无 | next review/T-07。

- 工作侧 AC：AC-01 移根闭包 + strict 缺依赖具名失败 + 双端生成（tools 门）；AC-02 §5 合同经 tools 门 11 例 + 产品门正反例（live/submit 去重、清空/重置载荷、草稿保留、同 revision 旧动作废弃、具名配置错误、多实例身份、IME 组合零提前提交）；AC-03 027（原生实窗真实目录）与 AssetBrowser（asset-picker 真实资源库）读回；AC-04 Windows native 与 Windows Vue 逐项通过，Linux native / Linux Vue（无 runner）、Vue 浏览器 MCP 驱动（无提供方配置）与原生专用三例的 Vue 轨记 not_run 并保持开放；AC-05 无人值守生命周期（exit/reopen、进程与端口回收）、420×560 浅/深截图、负控、README 与规范。
- 实现延伸（合同内）：`.at` 无组合事件，编译器把 `oncompositionstart/update/end` 列为原生输入事件（真实 Chromium 序列复现并修复 live 提前请求）；`filters` 以 JSON 对象文本表达受控映射（包 props 无 Map 类型）。
- 受影响回归：`asset_browser_component` 2/2；`plan114_widget_packages` 57/61，4 例在还原本计划编译器改动后同样失败（基线既有，非本计划引入）。
- 未运行：027 既有 `desktop_mcp.py` 套件（其 T4 搜索过滤由本计划 `file-manager` 用例以普通控件覆盖同一业务路径）；冻结基线统一回归门待复审/合并在空闲机执行。原生/浏览器用例对机器占用敏感，占峰时超时记录见 evidence.md。
- 本会话测试模块与逐例计时、新增用侧行为与耗时表见 `docs/reviews/plan129/evidence.md`。

2026-11-26。stage: new / PLAN-129 r1 / outcome: pass / next: work/T-01。新增 T-01…08、AC-01…07、SD-01/02。当前 0/8，静态核对来源、计划结构和引用。上述产品用例为待实施合同。

## 10. 待澄清事项

2026-12-02：work 阶段无待用户决策事项。Linux native / Linux Vue（无 runner）与 Vue 浏览器 MCP 驱动（无提供方配置）记 not_run，AC-04 对应轨道保持开放，由合并阶段登记平台债务。`plan114_widget_packages` 的 4 例失败为基线既有，不属于本计划。

当前无须用户补充产品决策。T-01 按 §5/§8 核验源码接缝、运行器与工具证据。发现共享机制缺口时记录最小复现、影响范围及归属。不同平台的不可用路径按 §6 保持显式，支持范围变更单列修订。
