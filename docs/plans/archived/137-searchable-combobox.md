---
plan_id: PLAN-137
status: archived
feature_name: ComboBox 可搜索选择框
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-03
plan_revision: 2
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/searchable-select.md]
touched_goals: []
---

# PLAN-137 ComboBox 可搜索选择框

## 0. 变更摘要

交付可搜索的受控单选。用实际列映射检验选中的是指定稳定 ID，并为现有命令、过滤、标签与内置选择族保留原调用语义。

## 1. 目标

首版有输入筛选、打开与关闭、按 ID 选中、清空、禁用项、空结果、中文输入法和键盘。场景是从应用提供的选项中挑一项。多选、自由文本入库、远端搜索、树形选项与虚拟化留待具体需求。第一真实用法为 AutoCharts 的 CSV 类别列选择，作为隔离验证适配，并在 AutoUI 内提供可重复运行的列映射示例。

## 2. 架构方案

应用持有选项、已提交 ID 和业务用途，组件持有查询、活动选项、弹层与可交互状态。组件按现有打开、输入和列表能力组合，按受控绑定发送选择请求。原始 schema 标签与旧画廊调用继续由它们现有入口解析。

## 3. 技术栈

使用 AutoUI .at、正式包导入、受控消息和语义主题，复用 VM 与生成 Vue。浏览器组件资产可供调研。共享实现沿可验证的源级包路线发布。

## 4. 需求分析与背景调查

基线 AutoUI `e9d4212a`、AutoOS `38a972c`、AutoCharts `64c9db5`。用户于 2026-12-02 授权制定 ComboBox、FormField、正式图表包实施计划及路线。计划实施的写入范围为 AutoUI 本仓。AutoOS 与 AutoCharts 作为只读来源，允许于 AutoUI 计划材料目录下生成隔离的消费适配和测试夹具，正式产品迁移由 AutoCharts 自己交付。

- [内置 schema](../../crates/auto-ui-compiler/schema/aura.at) 已登记 select、combobox、autocomplete。Vue 有 [Combobox 组件资产](../../crates/auto-ui-tools/assets/shadcn-ui/combobox/Combobox.vue)，画廊的 [ComboBox 页](../../../auto-os/widgets-gallery/src/front/pages/combobox.at) 实际用 Popover + Command。其固定候选与回填是可复用的交互参考。
- [104](archived/104-autoui-u02-pages-and-forms-av-vue.md) 和 [131](archived/131-w1-av-missing-row-receipts.md) 提供画廊的双端基线。以交付收据、当前可执行探针区分内置 Vue 映射、原生回放和正式包的可复用程度。与 [136 的浮层焦点回退](archived/136-ace-gaps-and-overlay-focus-return.md) 对齐关闭行为。
- [CommandPalette](../specs/ui/command-palette.md) 提供活动 ID、禁用项、组合输入与旧动作的处理参考。[129](archived/129-search-field-and-filter-bar.md) 提供稳定测试入口及受控筛选。AutoCharts 在 [app.at](../../../auto-charts/src/front/app.at) 保存类别列与数值列映射。

## 5. 详细设计

- 拟建 `packages/searchable-select/`。在 T-01 验证注册优先级、连字符和大小写解析，公开组件按 ComboBox 语义命名，使用经真导入证明无冲突的 `SearchableSelect`；画廊旧标签能照常编译并运行。不得依赖同名遮蔽。
- 选项为 `id/label/detail/disabled`，ID 非空且唯一，允许显示名相同。输入按显示名和描述做固定的子串匹配，ASCII 大小写不敏感，中文保留原字；顺序由调用方选项序列决定。输入查询与提交字段分开。首版仅接收已有 ID 或清空请求。
- 方向键跳过禁用项，首尾停住。打开后焦点进入查询入口；Esc 放弃本次查询，恢复有效触发焦点；Tab 可离开弹层；调用方禁用或卸载时关闭并清理。Enter 在 IME 组合提交期间仅处理输入，组合结束后显式提交才选择。空状态、配置错误和禁用项得有可发现的语义。
- 选择请求采用与现有组件一致的受控消息形态，载荷包含实例身份、baseRevision、请求序号及目标 optionId。清空与正常选项提交可区分，空 ID 仅用于清空。应用拒绝时保留上次已接受的值，键盘活动项与已提交选项各自投影。即便外部 revision 不变，替换或重排实际候选集、改变禁用状态、关闭重开及卸载都必须废弃失效动作。
- 第一消费适配只换 CSV 类别列入口，保留映射、导入和选后图表更新逻辑。产品夹具使用不同合法表头及可区分的数据值，正常入口复核选中业务 key。示例单独验证同显示名异 ID。AutoUI 本仓示例覆盖可控异常，AutoCharts 隔离副本覆盖真实映射。未交付的 FormField 不作为本计划依赖。公开主触发器须可赋予可访问名称，并能以稳定实例身份作为字段焦点锚点，供 138 T-04 使用。T-01 记录触发器与打开后的查询输入分别由谁获得焦点。

### 界面参考

[界面参考图](../design/autoui/assets/137-combobox-reference-v1.png)。主图参考展开位置、查询入口、同名选项的补充说明，以及已提交选项的勾选与当前活动项的轮廓。右侧参考已选收起和无匹配状态。同名选项来自独立组件夹具，真实 CSV 验收使用可区分的合法表头与列值。窄窗按 420×560 实拍。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
| --- | --- | --- | --- | --- | --- |
| SD-01 | add | docs/specs/ui/searchable-select.md | 原有标签和局部组合 → 正式受控选择合同，包含焦点、过滤、身份和错误边界 | 支持应用共用可搜索选择 | AC-01…05 |

## 6. 测试设计

| Case | AC | 入口与输入 | 观察与判据 |
| --- | --- | --- | --- |
| V-01 | AC-02 | 独立示例用中文同名两项 `col-a/col-b`，中间为禁用项；先选 A，再打开并以方向键越过禁用项选择 B | A 与 B 的业务 ID 分别读回，B 恰发一次。失焦保留提交值；清空只发一次。 |
| V-02 | AC-02/03 | 打开后验证 Esc、Tab、无匹配和关闭后的可达焦点。Vue 复用 129 的 DOM 组合序列并插入一次组合期 Enter；原生走实际控件入字与提交边界 | 组合期 Enter、Esc 和无效候选零次选择，组合结束后的显式 Enter 恰一次。分别记录每端的输入形态，普通 MCP 中文输入另取合法读回。 |
| V-03 | AC-01/03 | 两实例，同 revision 替换或重新排序候选，另验禁用、卸载与重挂载，重放已失效节点 | 旧动作不得选择后来占同下标的候选，另一实例不变。当前节点仍能按正确 ID 选中。空/重复 ID 有具名反馈。 |
| V-04 | AC-04 | 隔离 AutoCharts 正常加载 CSV、打开类别列选择并选合法项；同一批数据更换映射 | 应用读回类别 key，图表标签变成被选列的真实记录值。其余列映射仍可操作。 |
| V-05 | AC-01/05 | 正式包移到第二绝对根，浅深主题、420×560、退出重开 | 无隐藏宿主依赖，焦点和空态可发现。清理进程与端口后以普通动作重开可选。旧画廊证明原标签正常解析。 |

拟新增 `crates/auto-ui-tools/tests/searchable_select_component.rs` 与 `tests/product/verify_searchable_select.py`。运行器由 T-05 建立，复用 [129 runner](../../tests/product/verify_search_field_and_filter_bar.py) 的准备清单、原生与浏览器 provider，CLI 提供 `--prepare`、`--backend native|vue`、`--case`、`--driver playwright|mcp`、`--browser-mcp-config`。T-01 使用现有入口先证明真实触发、选项和复合绑定。新增用例均待执行。

T-05 交付后，以 V-01 / 同名选择 为起点复跑。拟支持的命令形态如下，`<case>` 使用 runner 登记的单用例标识。执行与准备参数保持相同，四轨各用独立输出目录。

```text
python tests/product/verify_searchable_select.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case> --prepare
python tests/product/verify_searchable_select.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <out> --backend <native|vue> --case <case>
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
| AC-01 | work | 正式包两端导入与移根通过，旧标签仍可调用。配置错误在真实可见树中具名。 |
| AC-02 | work | 同名与禁用夹具能按 ID 唯一提交、正确清空，实际中文输入与键盘的正负控通过。 |
| AC-03 | work | Esc、Tab、IME、选项改版与卸载组合满足 V-02/03，具备焦点读回和单次事件证据。 |
| AC-04 | work | 隔离 AutoCharts 真实 CSV 的类别映射和图表结果读回通过 V-04。 |
| AC-05 | work | V-01…05 四轨的普通交互、MCP、真实截图、起停与回收证据齐全。 |
| AC-06 | review | 候选提交的 AC-01…05、测试时间与 SD-01 有独立复审结果。 |
| AC-07 | merge | 规范及正式包落主，路线指向实际交付，计划归档与工作树清理可核验。 |

## 8. 执行步骤

执行环境提供任务列表时，开工前登记以下任务 ID。

- [x] T-01 核验组合、注册与四轨入口
  - owner_stage: work。先以两个同名候选作 104/131 原页对照，从第二绝对根的最小包走实际 VM 和 Vue 导入，确认触发器、普通选项和 ID 回填。记录组件名、原生/浏览器组合输入可观测层、提供方配置与 138 所需的命名/焦点接缝。若最小组合无正例，先定位标签、输入或事件边界，再选等价原语。AC-01/03/05。
- [x] T-02 实现并验证受控选项模型
  - owner_stage: work。依赖 T-01。新增包、数据与请求闭包，按 V-01/V-03 验证同名、禁用、清空与现有代际。AC-01/02/03。
- [x] T-03 接入弹层、可访问状态与键盘
  - owner_stage: work。依赖 T-02。用正式新示例验证 IME、空态、可发现焦点与关闭路径。AC-02/03。
- [x] T-04 验证真实 CSV 列映射
  - owner_stage: work。依赖 T-02/03。隔离适配 AutoCharts 类别列，核对选中 key 与实际图表标签。AC-04。
- [x] T-05 固化四轨操作与生命周期
  - owner_stage: work。依赖 T-03/04。新增工具/产品门，按 V-01…05 记录源指纹、截图、四轨时间和收尾。AC-01…05。
- [x] T-06 准备规范和消费者入口
  - owner_stage: work。依赖 T-05。整理包 README、导入示例及 SD-01，说明与 CommandPalette、TagInput、SearchField 的使用边界。AC-01…05。
- [x] T-07 复审交付
  - owner_stage: review。依赖 T-01…06。检查实际候选提交、事件负控与 SD-01。AC-06。
- [x] T-08 合并与归档
  - owner_stage: merge。依赖 T-07 通过。落主、核验正式规范与路线、归档并清理。AC-07。

## 9. 复审记录

2026-12-02。stage: new | plan_id: PLAN-137 | plan_revision: r1 | outcome: pass | tasks: T-01…08 | acceptance: AC-01…07 | spec_delta: SD-01 | next: work / T-01。拟工作树 `D:/autostack/.wt/ui-137/auto-ui`，分支 `codex/ui-137-searchable-combobox`。本次仅静态核对合同与源码。

2026-12-02。stage: new | plan_id: PLAN-137 | plan_revision: r2 | outcome: pass | next: work / T-01。基于 AutoUI `a2bcffde` 静态复核，补充受控清空、同 revision 失效与 138 的可访问焦点接缝。将 V-01…03/05 的身份、焦点及 IME 正负控绑定到现有可复用入口，并补参考图。维持既定四轨发布门和 0/8，产品用例待执行。

2026-12-03。stage: goal | plan_id: PLAN-137 | plan_revision: r2 | round: 1 | from: drafting | to: executing | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-137/auto-ui | commit: 9757f98a | next: work / T-01。用户通过 `/goal 逐个完成计划137， 138， 139， 140` 授权顺序执行；开工并创建工作树。

2026-12-03。stage: work | plan_id: PLAN-137 | plan_revision: r2 | outcome: pass | worktree: D:/autostack/.wt/ui-137/auto-ui | branch: codex/ui-137-searchable-combobox | base: 9757f98a | code: d7668f7ad2b8e8f8a68797929dd1402568f4ba9b | tasks: T-01…06 | evidence: docs/reviews/plan137/{decisions,evidence}.md | next: review / T-07。cargo test searchable_select_component 5/5 (3.18s)；Windows Native VM 8/8 (2.919–4.962s)；Windows Vue Playwright 8/8 (1.022–1.555s)；Linux 两轨与 Vue Browser MCP 记 not_run。

2026-12-03。stage: review | review_scope: final | plan_id: PLAN-137 | plan_revision: r2 | outcome: pass | reviewed_commit: d7668f7ad2b8e8f8a68797929dd1402568f4ba9b | spec: docs/specs/ui/searchable-select.md | next: merge / T-08。独立复审子代理验证 AC-01..05、负控、≤10s 预算、SD-01 一致性及 AutoCharts 隔离性，无未关闭发现。

2026-12-03。stage: merge | plan_id: PLAN-137 | plan_revision: r2 | outcome: pass | delivery_commit: d7668f7ad2b8e8f8a68797929dd1402568f4ba9b | spec: docs/specs/ui/searchable-select.md | archived: docs/plans/archived/137-searchable-combobox.md | next: done。已 `--ff-only` 合入 master，更新组件路线与平台债务，归档计划并清理工作树与临时产物。

## 10. 待澄清事项

T-01 核实现有原生输入和浏览器适配器可观察的组合阶段。普通 MCP 输入提交的中文只证明完成文本的读回，组合期 Enter 的结论须绑定真实宿主输入边界上的可重复证据。缺该观察能力时记录影响与待实现接缝，四轨各自保留状态。
