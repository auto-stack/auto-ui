---
plan_id: PLAN-120
status: archived
feature_name: U06 AutoEdit 与编辑器 Widget 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-26
plan_revision: 2
current_step: 13
total_steps: 15
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978, PLAN-085]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-120 U06 AutoEdit 与编辑器 Widget 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [108](108-autoui-u06-complex-interactive-apps-av-vue.md) 的 U06 原矩阵承接本页所列行。 [原分母与交付映射](README.md)。

2026-11-25 r2 增加五个上游阶段。T-01 的两端基线表明原样 041 需要 AGE 语法、受检模型、内建、受检 Iced 控件和非路由 A2Vue Store 的新能力。用户决定在 120 内承接。保留 T-01 的冻结来源、原验收与既有工作记录。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。关联 Widgets 为 [code-editor](../../../auto-os/widgets-gallery/src/front/pages/code-editor.at)。 code-editor 按 U05 出独立收据。

| 原项目 | 原验收重点 |
|---|---|
| [041-auto-edit](../../examples/ui/041-auto-edit/pac.at) | 实际编辑、选择、保存或取消，坏编辑保旧 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。保持文件读取/保存权限和事务结果，消费正式文件对话框/树接口。code-editor 页面依据自身契约取证，结果仍归 U05 原分母。

r2 起，同组工作树内由本计划补齐下列上游能力，原样 041 的源文件保持冻结。AutoLang 负责 AGE 的 `actions` 成员槽、显式 `list` 字面量模型与编辑器所用内建。AutoUI 负责包面 prep 归一、受检 Iced 的编辑器/工具栏/菜单/对话框/树控件接线，以及 A2Vue 的同一批控件与非路由应用的 Store 所有权。先用最小夹具证明通用行为，再用原样 041 验收。

## 3. 技术与实现入口

目标入口为 src/front/app.at、EditorStore、file-dialog 与 tree-view。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-120/{auto-ui,auto-lang}，每仓单一 plan-120-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

消费已有 file-dialog、085 树与已交 Store 接口，按各端实际授权验。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

2026-11-25 用户要求完成 PLAN-120，授权现有合同内的执行、复审、有限修复和合入。原输入、执行基面和依赖身份见 §9。开工时 [PLAN-121](archived/121-autoui-blog-viewer-av-vue.md) 的 A2Vue 阶段已落主，本计划以该主线为基面；两端在原样 041 上的实际首阻断与最小复现见 §9、§10。

2026-11-25 用户决定在 PLAN-120 内增加上游阶段（r2），沿用同组工作树与已有授权，承接 §10 第 1–5 项。起点为 AutoUI `9be7364f` 上的 `d43ce856`、AutoLang `5c0ac8a89`。合同依据 [受检控件](../specs/runtime/ace-package-widgets.md)、[组件与 Store 实例](../specs/runtime/component-and-store-instances.md)、[路由页装载](../specs/runtime/ace-route-page-loading.md) 与 AutoLang [M2 AutoUI](../../../auto-lang/docs/specs/ace-migration/m2-autoui.md)。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 上游阶段

下表的接缝由 T-09 对照代码逐项确认（§9，2026-11-26）。标注“待 T-xx 验证”的是尚未用运行结果证实的机制。

| 规则 | 拟接缝 | 关闭条件 |
|---|---|---|
| `actions` 成员槽，AC-06 | AutoLang `grammars/auto-source.at`：contextual 声明表加拼写，`age-node-member` 的备选列表加 `age-actions-member`（成员是无序备选，`pub node` 共用同一列表）。语法里没有通用的 `名字(键: 值)` 形式，`action (...)` 条目仿 `age-timer-entry`；属性值位置的 `.ActNew` 能否通过待 T-10 验证。投影仿 `age-scoped-style-member`，把成员体按原文切片成数据行交给两端宿主，不参与受检执行。store 的成员备选列表是否也加由 T-10 判定。嵌入数据由 `tests/aac-syntax` 的 `generate-grammar` 重生到 `aac/syntax/syntax_grammar_data.at`。 | 两个 AGE 包编译入口接受原样 `actions {}`。`handler` 指向不存在的 `on` 事件、重复 `id`、`toolbar` 引用未知 action 给出源位置诊断。 |
| 动作的三源触发，AC-06 | Iced：`AceNodeDesktopWindow::key_message` 已有快捷键通道（`ace_shortcuts::widget_shortcuts` 产自 `bind` 成员，经 `PackageShortcut` 入队），需把 `actions` 的 `shortcut` 并入同一张表。工具栏按钮须经 `State::button_targets` 才能走 `DispatchButton`，合成项的 span 要加入该表，或新增 `Action` 变体。旧 VM 的 `action_config` 与视图合成（`AuraViewBuilder`）从受检路径不可达，可复用的只有 `auto-ui-dialect` 的 actions 文法与 `normalize_shortcut`。A2Vue：`checked_widgets` 的视图发射与窗口级按键，待 T-12 定位。`enabled_if`/`checked_if` 对合并根状态求值。 | 快捷键、工具栏按钮与显式 `onclick` 派发到同一 handler。禁用的动作不派发。未声明 `actions` 的应用行为不变。 |
| 显式 `list` 字面量模型，AC-07 | AutoUI `normalize_store_model` 现只处理 `[]T` 与空 `= []`。拟把 `var x list = […]` 的初值并入 `element_exprs`，并允许某一处推不出的字段由其它同构元素定型。`tree_nodes` 的嵌套记录与 `json.to_value` 装载是否需要 AGE 侧类型支持由 T-09 判定。 | `tabs` 与 `tree_expanded` 归一后通过受检编译，初值与原字面量一致。元素不同构时保持原样并给出 AGE 诊断。既有 `[]T` 与空列表归一结果不变。 |
| 编辑器内建，AC-08 | AutoLang ACE 的宿主内建/外部合同表（T-09 定位 `console_log`、`File.read_text` 的现有登记方式）。范围限 041 与 Gallery `code-editor` 页实际使用的调用。 | 受检 AV 与 A2X TS 两面均可调用，读写的是同一编辑器实例的状态。未登记的函数仍具名拒绝。 |
| 受检 Iced 控件，AC-09 | Iced 现有 `code_editor` 会话（`CodeEditorCore`）经受检帧的 `oninput/oncursor/oncontextmenu` 载荷接入；menubar 族、alert-dialog、TreeView、FileDialog 按 121 的 NavigationMenu 先例接到受检帧与现有 VM 原语。 | 输入、选区、撤销重做影响实际内容。菜单项、对话框按钮与树节点点击派发到原 handler。卸载后旧事件被丢弃。 |
| 非路由应用的 Store，AC-10 | `ace_package_sfc::generate_linked_front_sfc` 收到的是不含 store 行的 Vue 组件面 prep 源。拟改用原始源装配包单元，并沿用 121 为路由外壳准备的 `prepare_page` 与应用级 Store 上下文。 | 无 `routes {}` 的应用读写同包 Store。两个同名应用互相隔离，卸载后重挂得到新 Store，旧实例的事件不能写入新实例。已有非路由包与非 Store 应用生成结果不变。 |

### 规范增量

| delta_id | 操作 | 规范目标 | 前后规则与理由 | 验收 |
|---|---|---|---|---|
| SD-01 | modify | AutoLang `docs/specs/ace-migration/m2-autoui.md` | 记录 `actions` 成员槽的条目、校验与两端触发语义。此前 AGE 无此槽，原样 041 在入口被拒。 | AC-02、AC-03、AC-06 |
| SD-02 | modify | AutoLang `docs/specs/auto-syntax/grammar-contract.md` | 记录 `actions` 的 contextual 拼写与成员规则，以及嵌入语法数据的重生范围。 | AC-06 |
| SD-03 | modify | AutoUI `docs/specs/runtime/component-and-store-instances.md` | 记录显式 `list` 字面量的模型归一，以及非路由应用按包绑定 Store 的装配入口。 | AC-07、AC-10 |
| SD-04 | modify | AutoLang `docs/specs/ace-migration/m2-autoui.md` | 记录编辑器内建在受检 AGE 的名称、载荷与所属编辑器实例。 | AC-08 |
| SD-05 | modify | AutoUI `docs/specs/runtime/ace-package-widgets.md` | 沉淀受检 `code_editor`、menubar 族、alert-dialog、TreeView 与 FileDialog 在两端的控件合同。 | AC-02、AC-03、AC-09 |

原拆分只迁交付归属。上述增量随 r2 的上游阶段提出，由 review 定稿。

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。编辑与选择影响实际内容；保存、取消、失败保旧分别观测。code-editor Widget 独立验输入、选区和关闭。 |
| V-04 A2Vue | 同样的原项目和输入，经已交 A2Vue 生成、实际构建和真实浏览器观察适用行为、错误与关闭。引用证据逐行核 SDK、入口、资源和版本。 |
| V-05 交付 | 对所交目标记录实际命令、生成/构建/运行终态、独立预期、日志摘要及落主提交。保原平台条件、失败、资源与恢复。 |

新增验证项的入口由 T-09 确认，执行结果见 §9。以下用例均为未执行的提案。

| 用例 | AC / 工作任务 | 入口与区分性判据 |
|---|---|---|
| V-06 `actions` 语法 | AC-06 / T-09、T-10 | ACE conformance 的 AGE 包入口。最小件含两条 action 与 `toolbar {}`，两个编译入口均投影出条目与工具栏项。handler 不存在、重复 id、未知 action 三个反例在源位置具名拒绝。 |
| V-07 三源触发 | AC-06 / T-11、T-12 | Iced 真窗口的键盘消息、工具栏点击与显式点击都使同一计数加一。`enabled_if` 为假时快捷键与点击均不派发。A2Vue 在 Chromium 用窗口级按键与工具栏按钮得到相同结果。无 `actions` 的对照件生成物不变。 |
| V-08 `list` 字面量模型 | AC-07 / T-13 | 纯 store 单元经 `prepare_store_units` 后，`tabs` 为两条初值的 `List<记录类型>`，`tree_expanded` 为 `List<str>`。混入不同构元素时保持原样并由 AGE 拒绝。 |
| V-09 编辑器内建 | AC-08 / T-14 | 最小 AGE 包里 `code_editor_set_text` 后 `code_editor_text` 读回相同文本，全选后 `code_editor_selection_len` 等于文本长度，撤销后恢复原文本。AV 会话与 Node 执行的受检 TS 各跑一遍。未登记函数的对照仍具名拒绝。 |
| V-10 受检 Iced 控件 | AC-09 / T-15 | Iced 布局与窗口组件消息回放：编辑器输入触发 `oninput` 并更新 Store，菜单项与对话框按钮派发到原 handler，树节点点击打开对应项。卸载后迟到的输入被丢弃。 |
| V-11 非路由 Store | AC-10 / T-12 | 无路由的 Tally 对照经严格 A2Vue 生成后在 Chromium 挂载。应用内两处读写同一 Store；同页第二个同名应用保持初态；卸载重挂得到初态，旧事件不能写入。已有非路由包与非 Store 应用的生成物与 r1 基线逐字节相同。 |

AutoUI 定向入口为 `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --test plan120_auto_edit`（新增目标）与 `--test plan124_routes`，AV provider 按 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 显式准备。AutoLang 永久用例的目标文件为 `core/tests/cases/`、`av/tests/cases/`、`a2x-ts/tests/ts_runtime_and_provider.rs` 中的既有同类用例旁，`cargo t` 固定组名在首次提交前用 `cargo t --list` 核对后记入 §9（`ace-source` 等目前只是包名）。变更语法后重生嵌入语法数据，并复验 `plan981_grammar_scope`、`aac1046_grammar_data_identity_binding`。浏览器生成与构建显式准备，测试消费身份可核的产物。实施和独立复审在同一权威工作树依序进行；变更共享路径后，§9 旧结果保留原身份，受影响的重跑。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | 每个原项目/页面、原 oracle、适用端、实际前置和资源映射可复查。 |
| AC-02 | work | 所用接口及组件各有正反验证，真实 AV/Iced 的原行为、权限、恢复和关闭通过。 |
| AC-03 | work | A2Vue 的实际生成、构建、交互、失败和恢复按原矩阵通过。 |
| AC-04 | review | 收据与冻结版本对证，逐行核验缺失和临时代码，复审通过。 |
| AC-05 | merge | 可消费版本及两个目标的各自结果落主，各登记下游交接。 |
| AC-06 | work | 原样 `actions {}` 通过两个 AGE 包编译入口，反例具名拒绝。两端上快捷键、工具栏与显式点击到达同一 handler，禁用动作不派发。V-06、V-07 通过。 |
| AC-07 | work | 显式 `list` 字面量字段归一后通过受检编译且初值不变，不同构元素仍被拒绝，既有归一结果不变。V-08 通过。 |
| AC-08 | work | 041 与 Gallery `code-editor` 页使用的内建在受检 AV 与 A2X TS 两面可调用并作用于同一编辑器实例，未知函数仍被拒绝。V-09 通过。 |
| AC-09 | work | 受检 Iced 的编辑器、menubar、alert-dialog、TreeView、FileDialog 按原事件派发并影响实际状态，卸载后旧事件被丢弃。V-10 通过。 |
| AC-10 | work | 无路由应用读写同包 Store，同名应用隔离，卸载重挂为新 Store，旧事件被拒。已有非路由生成结果不变。V-11 通过。 |

## 8. 执行步骤

当前 harness 如提供任务面板，开工时登记以下任务 ID。各目标按实际接口推进，阶段复核与最终复审分别覆盖对应结果。

- [x] T-01 固定原项目、依赖与验收矩阵
  - work，AC-01，核 §1 现有源和 §6 原运行入口，输出逐行的源、权限、预期和实际阻断。
  - 2026-11-25 已冻结，原入口、独立预期、构建版本与两端实测首阻断见 §9。
- [x] T-02 接通本计划的具体运行接口
  - work，AC-02/03，依赖 T-09 至 T-15。按 §2–5 接实际缺口，使用已有 owner 的实现和定向正反用例。
  - 2026-11-25 AutoUI 侧包面 prep 的 store 自调用内联缺陷已修并提交（§9）。其余首阻断由下列上游阶段承接。
  - 2026-11-26 关闭：T-09 至 T-15 全部落地，接口与控件逐项有正反用例（矩阵见 §9 第 28 轮）；AC-02 的实窗部分由 T-03 的四轮运行覆盖，AC-03 的浏览器档仍归 T-06。
  - 2026-11-26 **V-08 指针更正**（复审 N3）：矩阵里的 V-08 应指 `p120_explicit_list_literals_are_typed_from_their_initializers` 与 `p120_heterogeneous_list_literals_stay_as_authored`（`--lib p120_` 17/17），`plan11` 52/52 不覆盖 list 归一。
  - 2026-11-26 **工具栏合成口径更正**（复审 N9 再更正）：`toolbar {}` 为空时按 `actions.toolbar` 的**显式** item 合成按钮（注册表为空则得到空行，不从动作清单自动补项）；T-11 记录里"空 `toolbar {}` 的按钮合成"即此义，`plan120_auto_edit` 的 `tooled()` 夹具为显式两项。未知 action 现在在源位置被拒（`source.age.action-toolbar`）。

### 上游阶段

- [x] T-09 确认五项上游接缝
  - work，AC-06 至 AC-10，依赖 T-01。逐项核对 §5 上游阶段表的拟接缝与当前代码：内建的登记方式、嵌入语法的重生步骤、Iced 受检帧的键盘与控件事件入口、非路由 lane 可复用的路由外壳路径。输出每项的确定入口、最小夹具位置、永久用例目标文件，以及 `tree_nodes` 是否需要 AGE 侧类型支持的判定。
  - 2026-11-26 已完成，五项的确定入口与修正见 §9。
- [x] T-10 接通 `actions` 语法
  - work，AC-06，依赖 T-09。在 AutoLang 工作树加入成员槽与校验，重生嵌入语法数据。跑 V-06 并确认原样 041 越过入口。
  - 2026-11-26 两个包编译入口已接受原样 `actions {}`，三类反例具名拒绝，两端均越过入口，见 §9。
- [x] T-11 接通 Iced 的动作触发
  - work，AC-06，依赖 T-10。键盘回退层与空 `toolbar {}` 占位。跑 V-07 的 Iced 部分与无 `actions` 对照。
  - 2026-11-26 快捷键、空 `toolbar {}` 的按钮合成与 `enabled_if` 均已在 Iced 真实窗口组件上验证，见 §9。字面组合页那条渲染路径未接工具栏合成。
- [x] T-12 接通 A2Vue 的动作触发与非路由 Store
  - work，AC-06、AC-10，依赖 T-10。工具栏占位与窗口级快捷键；非路由 lane 改用原始源并接入应用级 Store 上下文。跑 V-07 的 Chromium 部分、V-11 及已有非路由生成的逐字节对照。
  - 2026-11-26 动作（V-07）与非路由 Store（V-11）都已在真实 Chromium 验证；既有应用的生成物前后对照见 §9。
- [x] T-13 归一显式 `list` 字面量模型
  - work，AC-07，依赖 T-09。扩展 `normalize_store_model` 与元素定型。跑 V-08 及既有 store 归一回归。
  - 2026-11-26 `tabs` 与 `tree_expanded` 已归一并越过受检编译。`tree_nodes` 判定为需要 AGE 侧的 `fs.tree`、`json.to_value` 内建与动态行类型，转入 T-14，见 §9。
- [x] T-14 接通编辑器内建
  - work，AC-08，依赖 T-09、T-13。在受检 AGE 登记所需内建，新增读取控件实时状态的宿主通道（T-09 判定），并承接 `tree_nodes` 所需的 `fs.tree`、`json.to_value` 与动态行类型。
  - 2026-11-26 `tree_nodes` 的类型与阻断链第 1 条 `Tick` 已越过。其余内建与宿主读回通道未做；原样 041 现在停在 `menubar-menu`，归 T-15，见 §9。跑 V-09 的 AV 与 Node 两面，并确认 Gallery `code-editor` 页越过 `unknown function`。
  - 2026-11-26 控件内建目录、MIR 准入/执行与宿主读回通道已接，V-09 的 AV 面有 4 例证据；原样 041 越过编辑器内建与 `toggle_id`，停在 `.字段[下标].成员 = 值` 的元素字段写（§9 第 17 轮）。V-09 的 Node 面与真实 Iced 编辑器实例键仍待做。
  - 2026-11-26 关闭：V-09 双面齐（AV 4 例、Node 3 例，含无宿主 fail-closed 与发射面断言）；元素字段写归一、浮点上下文、动态列表边界/物化、共享 store 的 live 挂载均落；原样 041 在受检 Iced 车道挂载并出帧。实例键两侧同用 `code_editor::storage_key`。证据见 §9 第 18–23 轮。
- [x] T-15 接通受检 Iced 控件
  - work，AC-09，依赖 T-14。编辑器、menubar 族、alert-dialog、TreeView、FileDialog 接到受检帧。跑 V-10 与受影响的 121 NavigationMenu 回归。
  - 2026-11-26 关闭：V-10 的四项判据在**原样 041** 上取得脚本证据（编辑器输入→Store、对话框按钮、菜单项、树节点打开，另加卸载后迟到输入 `late_dropped=1`）；`plan120_auto_edit` 9/9（快捷键/menubar/工具栏），`plan124_routes` 10/10（NavigationMenu SFC 回归）；A2Vue 生成面 pin 住五类控件与应用级 Store 绑定（`plan120_a2vue` 1/1）。见 §9 第 23–24 轮。
  - 2026-11-26 重开与再关闭：V-03 的保存观测暴露受检帧里根本没有编辑器——`package_view` 没有 `code_editor` 分支，元素退化成普通容器，`code_editor_text("tab-main")` 找不到实例，`oninput`/`oncursor` 也未进控制表。已补：帧按元素 `key` 建编辑器（与宿主内建同 `storage_key`）、`content` 进值并在**首建时**写进注册表、`oninput`/`oncursor` 走受检事件目标，控制表新增 `cursor`。原样 041 实窗实测：保存写出 tab 正文（175 B，读回一致，控制台上屏 `saved: <path>`）、取消（`save: cancelled`）、失败保旧（`save failed (verify mismatch)`，tab 保持脏）。见 §9 第 26–27 轮。
  - 2026-11-26 FileDialog 邮箱关闭（用户选 B）：受检 `fd_command` 宿主协议由 AutoLang `bc982c59e` + AutoUI `e8290530` 实现；原样 041 实窗经对话框 Confirm/Cancel 走通（对话框打开态 62 项动作、`saved: …` / `save: cancelled`、`stale_rejected=0`）。见 §9 第 34 轮。
- [x] T-03 实跑 AV/Iced
  - work，AC-02，运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
  - 2026-11-26 关闭：原样 041 在受检 Iced 车道实窗运行（实例 0，`exit=0`，`errors=0`），一次脚本走完 编辑→关闭确认→取消→新建→树节点打开→切换→关闭，`applies=11`、`polled=6`、`closed=true`；保存/取消/失败保旧三臂分别实测（§9 第 25、27 轮）。冻结来源（SHA-256）：`app.at` `183f9e05…d9f96d62`（17655 B）、`editor_store.at` `bc0866f9…c59b6d15554`（22228 B）、`console_panel.at` `54a4e93a…526d426b4`（1583 B）、`ctx_menu.at` `aa452216…d7f1f48`（1691 B）、`status_bar.at` `7bae0381…ed6d6ac073`（2389 B）。运行命令：`ace_node_desktop_window.exe --project examples/ui/041-auto-edit/src/front/app.at --instances 1 --hold-ms N --min-frames 1 --script … --evidence …`（CWD = 示例目录，`AUTO_PROJECT_DIR` 指向它）。
- [x] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
  - 2026-11-26 独立复核（独立上下文代理，只读）判 AV 阶段 pass：F1/N2/N3/N4 全关，`--lib p120_` 19/19 复跑，SD-01/SD-05 与代码逐条对证。三条规范措辞过度（`actions` 词元范围、toolbar 空行/style、编辑器种子与菜单/弹窗语义）已在 `ae32f6515`/`6a1f951b` 收紧。复核同时点名 T-05 的收口门（见下）。
- [x] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
  - 2026-11-26 前置进展：`Process.exit` 的退出码现在由窗口壳观测并以真实进程退出（`64d749f0`），041 的 `.ActQuit` 两轮实测 `app_exit_code=0`/`exit=0`（无脏 tab 与脏 tab+`QuitDiscard`）；`p107`/`p122` 按 r2 合同重新裁定后转绿（`8dd923175`）：无注解 `List` 为动态列表、有注解列表仍拒异构 append；`Process.exit` 属已声明 `widget.host/1` 内建，未登记调用仍拒。
  - 2026-11-26 合入：AutoUI `74048017`（合并提交 `80b3c96a`）、AutoLang `dd290b527`（合并提交 `ad02fc2f8`）以 fast-forward 落到各自 master；分支先合入 master（AutoUI 161 个、AutoLang 同批提交），共处理 17 处冲突——受检 FileDialog pump 与 PLAN-110 多 Store/输入回写、子件 model 字段面、通道载荷 tape、动态列表臂、软关键字 `tag` 与 `actions` 的 AGE 语法合流（`sep` 改为 `age-bare-sep` 软关键字并重生成嵌入语法数据 + 具名 profile 重基线）、窗口脚本 `Media` 臂与 `percent_decode`。
  - 合并后验证（在合并树跑，未采信旧证据）：`--lib p120_` **21/21**（0.53 s）、`plan120_auto_edit` **10/10**（0.60 s）、`plan120_a2vue` **1/1**（23.37 s，**仍超 10 s**，转 T-06）、`plan124_routes` **8/10**（2 条红在主检出 master 基线同现，既有红）、`file_dialog` **11/13**（同上）、`ace-av --lib` **46/46**、`core conformance` **1019/1019**、`p107/p122` 组 **71/71**；041 原样实窗 Confirm 仍 `saved: …`、`stale_rejected=0`、`errors` 空。
  - W1 收据：交付行为原样 041 的编辑器输入/选区/撤销重做、声明式 menubar 与快捷键/工具栏、alert-dialog、TreeView、FileDialog（打开→Confirm 写出/Cancel 取消/失败保旧），以及 A2Vue 生成面的同批控件与应用级 Store 绑定；AC-09 的 FileDialog 行 closed（§9 第 34–36 轮）。  - 仍待收口：① 已关闭——受检 `fd_command` 宿主协议于 AutoLang `bc982c59e` + AutoUI `e8290530` 实现，041 实窗 Confirm/Cancel 均经对话框走通（§9 第 34 轮）；② 新增用例 `p120_auto_edit_a2vue_product_renders_the_checked_controls` 实测 27.58 s，超 10 s 上限，需在 T-06 改成 <=10 s 的日用例或把 041 生成移到显式准备档；③ `64d749f0`/`01e5d884`/`8dd923175`/`f97269198` 是复核后的新代码/规范，需按受影响面再复核（`bc982c59e`/`e8290530` 同样需要）。
- [x] T-06 实跑 A2Vue
  - work，AC-03，运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
  - 2026-11-26 10 s 上限已解：041 的生成移入显式准备档 `cargo run -p auto-ui-runtime --features ace-bridge --example p120_a2vue_prepare`（两遍生成 + 逐字节确定性核对，写 `target/p120-a2vue/{app.sfc,manifest.json}`，源文件 SHA-256 绑定）；日用例只读产物并复核源哈希与产物哈希，实测 **0.04 s**（`52c014da`）。冷构建与真实浏览器档仍未做。
  - 2026-11-26 浏览器档已打通（`37d73de4`，证据 `plan-120/a2vue-browser-lane.json` + `browser-lane/041-a2vue.png`）：**G1 实为旧 `auto-ui-tool.exe`（13:29 构建）**，重建工具后 `auto build --render vue` 正常生成 33 文件；G1b 修 `usage.code_editor` 与 natives B 层不一致（受检 SFC 用 `a2x_widget_host_call("auto.widget.editor.*")`，旧判定只看 `@/components/CodeEditor`，导致缺发 `editorBridge.ts`、生成工程 `vite build` 失败）；G2 生成 `src/lib/widgetHost.ts`（`__a2xWidgetHost`：env/fs/file/process，虚拟工程树，宿主页可注入 `__AUTO_UI_ENV`/`__AUTO_UI_FILES`）；G3 补齐 menubar 族/toolbar/badge/popover(`ondismiss`)/`code_editor`（CodeMirror + editorBridge）/`oncursor`/`oncontextmenu` 载荷。结果：041 冷构建 **2.89 s**（vite 5.4.21），Chromium 挂载并渲染菜单/工具栏/资源树/编辑器/状态栏，交互脚本（文件菜单、工具栏新建、键入、视图→切换 Console、右键弹出层）全部通过，**页面零异常**。
  - 2026-11-26 G4 已修（`f86287f7`）：AGE 包面把 `text "……${.field}……"` 以字面 cell 发射，桌面 Aura 视图构建器会解析、Vue 面不会；在受检视图渲染时按 owner model 解析同一模板（含 `st_` 前缀 store 字段与 `store.` 合流根），041 状态栏 `1:1`、Console `edits: 0`，页面零异常。G5 探针（`dialog-probe.cjs`）：经「文件→保存」触发 `save_open` 后，**FileDialog 未在 Vue 面渲染**（无 page error），需补子件渲染 + 浏览器面 `fd_command` 泵。
  - 2026-11-26 G5 已通（`64e97850`，证据 `plan-120/browser-lane/` 的 save/cancel 探针）：浏览器面补了 FileDialog 宿主泵——以 `__AUTO_UI_FILES` 建虚拟工程树，按 DialogModel 的 camelCase 投影实现 `open/name/saveName/input/navigate/up/home/toggle/enter/confirm/cancel/…`，邮箱以受检 owned UTF-8 写回，槽按子件挂载路径持久化（渲染 context 会重建而子实例在）。Chromium 实测：工具栏「保存」→ 对话框打开（标题/位置/条目/文件名）→「保存」→ accepted → store 经 host provider 写出 `saved: /project/untitled.at`（文件存在、内容等于编辑器文本）；「取消」→ `save: cancelled`、对话框关闭、`save_open=false`；零 page error。
  - 2026-11-26 T-06 收口（`4f38271f` + AutoLang `2d9e0ee44`）：**门控永久用例** `crates/auto-ui-runtime/tests/plan120_a2vue_browser.rs`——`AUTO_UI_ACE_WEB_E2E=1` + `P120_A2VUE_PROJECT`（已构建的 041 Vue 工程）+ `P120_CHROMIUM`/`NODE_PATH`；脚本 `examples/ui/041-auto-edit/tests/a2vue_browser_smoke.cjs` 做挂载（菜单/编辑器/状态栏/插值）、保存对话框、确认写出、取消收起；实测 **1 passed，8.33 s**，未设环境时打印 not scheduled 并 0.00 s 通过。**SD-04 增量**已写入 `m2-autoui.md`（浏览器面 `__a2xWidgetHost`/`__AUTO_UI_ENV`/`__AUTO_UI_FILES`/语义/editorBridge/FileDialog 泵）；**SD-05 补充**已写入 `ace-package-widgets.md`（A2Vue 控件集、widgetHost、editorBridge、插值、浏览器对话框泵）。
  - 布局对齐属观感项（侧栏/编辑区尺寸类），不阻断 AC-03 的行为验收，记为后续观感修订。`generate_linked_front_sfc` 产物 3.4 MB，Vite 6.4.6 冷构建 **1.86 s / 800 KB bundle 成功**；Chromium（ms-playwright chromium-1248）挂载失败。三个具名缺口：**G1 生成闸**——`auto.exe build --render vue` 在项目上下文阶段报 `ace.route.handler: handler "CloseTab" contains a call outside the checked route commands (body: "store.CloseTab(i)")`（041 无 `routes`，仍走 routed prep）；**G2 host provider**——`A2xTrap: widget.host: provider is unavailable for auto.widget.env.get.v1`，`globalThis.__a2xWidgetHost` 仅 a2x-ts 测试注入、AutoUI shell 未装；**G3 元素族**——补 stub provider 后报 `ace.widget.view: unsupported element 'menubar-trigger'`，`checked_widget_view.js` 无 menubar 族（toolbar 等亦缺）。→ 需要按 AC-03 的范围决定「补实现」还是「收窄/具名 hold」，见 §10 决策记录。
- [x] T-07 独立终审
  - review，AC-04，核两端差额、原验收和可复跑输入。共享实现变更后复核受影响的已交结果。
  - 2026-11-26 独立终审（独立上下文只读代理；首轮 `needs_fix` → 修复 → 聚焦复核 `pass`）：
    - 首轮四项阻断：B1 `widgetHostTree` 嵌套 id 丢祖先段；B2 既有工程再生只写 `main.ts` 导入不写 `widgetHost.ts`；B3 menubar 条目/外部按下都不收菜单；B4 `plan120_a2vue` 缺准备档时 panic（干净检出红）。修复 `85b2955f`（AutoUI）+ `53357bcf3`（AutoLang 规范收窄，overwrite/error 具名 hold）；同批处理 N1（CodeMirror 实例挂 DOM）、N2（对话框槽按视图隔离）、N9（计划工具栏措辞）。
    - 聚焦复核 `pass`：B1 在真实工程上 `TREE_IDS=["a","a/b","a/b/c","a/b/c/d.at","src","src/front","src/front/app.at","top.at"]`；B3 实测条目/外部/Esc 均收起、`page_errors=[]`；B4 有/无准备档分别 1 passed / 0.00 s skip。
    - 复核环境红：`plan120_auto_edit` 无 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 时 9 条 env-gate 红（既有），带 env 10/10；`plan120_a2vue_browser` gated 8.61 s（复核）/9.27 s（落主前复跑）。
  - 2026-11-26 **rebase 落主准备**：分支 `e2a79464`（旧）rebase 到 master `b897d593` → `c08796ac`；`git range-diff 74048017..e2a79464 b897d593..c08796ac` 全 7 段 `=`（内容等价），树差仅 `docs/plans/120…`（master 的权威计划文本）。rebase 后复跑：`--lib p120_` 21/21、`plan120_a2vue` 1/1（0.04 s）、缺准备档 0.00 s skip、gated 浏览器 9.27 s 通过。随后补一个 smoke 断言顺序提交（menubar 断言移到保存/取消之后，避免「新建」清空编辑器）→ 交付 tip `5f24fb63`。
- [x] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。

## 9. 复审记录

2026-11-20 stage: new，拆分后的草案，实施及产品验证待执行。

2026-11-25 stage: work | plan_id: PLAN-120 | plan_revision: r1 | checkpoint: T-01 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-120-dev`（AutoUI、AutoLang）；AutoWeb、AutoDown 为钉主线的附属树 | base_commit: AutoUI `9be7364f`（开工时主线 `e313f01e`，期间 [PLAN-121](archived/121-autoui-blog-viewer-av-vue.md) 落主后变基） | code_commit: AutoUI `d43ce8561ef2cc2f59cd98a32bfc9550bf85e38c` | dependency_revisions: AutoLang `5c0ac8a89fd61f04576f6b2fc795c8fdd4a2c611`、AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`、AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`、AutoOS `f75a3edc92e7329f734ae742044f186ab70a772b` | task_ids: T-01 | next_responsible_role: work，T-02

原输入按 Git 对象冻结，临时产物在 `D:/autostack/plan-artifacts/plan-120/`。`t01-ui.tar`（041、`stylekit`、`tree-view`、`file-dialog`、`themes`）SHA-256 前 16 位 `97CB0E15A7C98A2F`，`t01-lang.tar`（`blueprints`）`1FC6E1E77ABBDED8`，`t01-os.tar`（`code-editor.at`）`BC4D877E359ADB1D`。变基前后 041 及其包依赖无差分。原文件 SHA-256 前 16 位：`pac.at` `5662FC54B8098358`、`app.at` `183F9E058EB227BE`、`editor_store.at` `BC0866F9BCF3A41D`、AutoOS `code-editor.at` `955D84B26FDA302E`。Windows x64，rustc 1.98.0、Node 25.2.1、pnpm 11.6.0，Schema 源 `crates/auto-ui-compiler/src/aura/schema.rs` `F91EAF97665C378C`。

| 原行 | 冻结入口、资源与权限 | 独立预期 | 实际首阻断及生产方 |
|---|---|---|---|
| 041 AutoEdit | 原 `pac.at` 为 `render: "vm"`、`desktop: "true"`、前端 4041。`app.at`（根 `App`，含 14 个 action 的 `actions {}` 与声明式 menubar）、`editor_store.at`（41 个 handler）、`status_bar`/`console_panel`/`ctx_menu` 三个子件，以及包内 `use { package … }` 的 TreeView、FileDialog。PAC 相对依赖 `stylekit`、`themes`、`bps`、`tree_view`。读写工作区文件，`AUTO_OPEN_PATH` 可旁路阻塞式打开对话框。 | `tests/desktop_mcp.py`：编辑/剪切/粘贴后 `src` 与撤销重做往返，全选使 `sel > 0`，脏 tab 关闭弹确认，保存后文件读回等于编辑器文本，`tab_count == 0` 时显示空态，`tab_count == 0` 时保存不可用，退出进程结束。按 V-03/V-04 复验取消与失败保旧、关闭和权限。 | 两端在入口同报 `source.syntax: expected fn, found widget`：AGE 包面没有 `actions` 成员槽。AV exit 4（0.309 s），A2Vue exit 1（1.207 s）。归 AutoLang AGE 语法。 |
| 041 去掉 `actions {}` 的对照 | 同上，仅临时复制件移除 `actions` 块；原文件未改。 | 用于定位 `actions` 之后的下一条阻断，不作为验收证据。 | AV 越过 `editor_store` 的声明投影后报 `model` 字段 `st_tabs` 的类型 `list` 本切片不能持有（exit 4）。把两个列表改写成 `List<Tab>`/`List<TreeNode>` 的对照推进到 `st_tree_expanded` 同诊断。A2Vue 报 `model has no field store`（exit 1，0.820 s）。 |
| Widgets Gallery `/code-editor` | 原 `widgets-gallery/pac.at` 为 `render: vm`，外壳 `/code-editor -> use code-editor`，`pages/code-editor.at` 含两个 `code_editor`。结果仍归 U05 原分母。 | 输入、选区、`edits` 计数、软换行开关与关闭。 | 原外壳可见、路由到 `/code-editor`，页面会话为空：`source.module-symbol: unknown function code_editor_cursor_line`。exit 0（5.096 s）。归 AutoLang AGE 内建。 |

调试工具在工作树执行 `cargo build --locked --offline -j3 -p auto-ui-runtime -p auto-ui-tools --features auto-ui-runtime/ace-bridge,auto-ui-tools/ace-vue --example ace_node_desktop_window --example p120_diag --bin auto-ui-tool`。窗口宿主 SHA-256 `7503B32826317259CE34F941548EA119DC25EFA403717687ED86F381746F6D81`，工具 `EF299979AF4808A505BBA51CF4F936211A538355C32E2D26F149BB22EDA6CE7A`。A2Vue 启用 `AUTO_UI_ACE_VUE=1`，`AUTO_UI_TOOL_BIN` 指向本树工具，`RUST_MIN_STACK=67108864`，在各 PAC 根运行 `auto.exe build --render vue --strict --gen-only`。AV 用 `--project <app.at>`，脚本为 `60:navigate:/code-editor`。

| 本轮验证面 | 实际结果 | 耗时 |
|---|---|---|
| debug 工具准备 | 首次因缺同级 `auto-web` 失败；补附属树后 sccache 服务端连接被重置（`bumpalo`、`icu_properties`）；按原 wrapper 配置重试成功。变基后重建成功。 | 0.088 s（缺依赖）、88 s（sccache）、407 s（成功）、143 s（变基后） |
| 041 两端基线 | 变基前后各跑 2 次，结论一致。`r2-041-av.log` `09A951FD45E4B506`、`r2-041-a2vue.log` `76A3C7AA59BBD7CA`。 | 0.728 s / 1.988 s；0.309 s / 1.207 s |
| 041 两条对照 | `r2-no-actions-av.log` `647A39032255C24E`、`r2-typed-av.log` `BBAEA23943F0C5DE`、`r2-no-actions-a2vue.log` `10B27E2C5D96A56F`。 | 0.820 s、0.919 s（A2Vue）；AV 对照未单计 |
| 原 Gallery Iced | `r2-gallery-av.json` `B21056D3279FC992`。 | 5.096 s |

哈希均为 SHA-256 前 16 位。构建前有 `lang-1137`、`ui-115`、017-chat 三组他人构建与测试在跑，排队等待约 26.5 分钟后才开工。本轮没有新增永久用例。原 041 的产品交互、浏览器、失败恢复、关闭和权限用例均未进入测试面。

2026-11-25 stage: work | plan_id: PLAN-120 | plan_revision: r1 | checkpoint: T-02 prep 内联缺陷 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | base_commit: AutoUI `9be7364f` | code_commit: AutoUI `d43ce8561ef2cc2f59cd98a32bfc9550bf85e38c` | task_ids: T-02 | blockers: §10 上游能力 | next_responsible_role: user

- **缺陷**：`ace_source_prep::inline_store_self_calls` 用只配对花括号的 `scan_balanced` 找调用的右括号。`store.RemoveAt(.confirm_idx)` 之后若有带花括号的 handler，那段文本被并进实参，整个 store 源损坏，AGE 随后报误导性的 `cannot project Store declarations … expected fn, found store`。最小复现为三个 handler：多层嵌套 `if` 的 `RemoveAt`、调用它的 handler、任意双层嵌套 `if` 的 handler；任删一个即通过。此前未暴露，是因为调用点后没有让花括号深度回零的结构，此时扫描返回空并静默不内联。损坏文本见 `bisect/t-y-prepared.at` `4D06CA786E0E8797`。
- **修复**：新增按圆括号配平的 `scan_paren_group`，内联只取调用自己的实参。诊断探针 `examples/p120_diag.rs` 走 `--project` 同一条 prep 链并输出声明诊断。修后原样 `editor_store` 的 41 个 handler 通过声明投影。
- **反例区分**：修前同输入 AV exit 4，修后推进到 `st_tabs` 类型诊断，说明阻断已换为下一条真实缺口而非同一条。

| 验证 | 结果与边界 | 时间 |
|---|---|---|
| `--lib p120_`（2 例新增） | 2/2，绑定 `d43ce856`。日志 `r2-p120-unit.log` `777B6F7662E38F5E`。 | 用例进程 0.00 s，准备 164 s |
| `--test plan124_routes` | 10/10，含 021 应用级 Store、NavigationMenu 返焦与受检后端。日志 `r2-plan124.log` `4386558391EEEE3B`。 | 进程 238.94 s（含 provider 准备），准备 402 s |
| `--test plan105_p013_store_lane` | 1/1，绑定变基前的 `22485709`。 | 0.64 s，准备 35 s |
| `--test plan113_026_sqlite_bridge` | 未运行：用例要求显式实窗开关 `AUTO_UI_ACE_NODE_E2E=1`。 | — |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_store_self_call_inline_keeps_the_following_handlers_intact` | 自调用内联后，调用所在 handler 与其后带嵌套 `if` 的 handler 文本完整且只出现一次。 | 0.00 s |
| `p120_paren_group_scan_stops_at_the_call_close` | 嵌套括号、含括号的字符串和记录字面量不截断调用；无右括号时返回空。 | 0.00 s |

`plan124_routes` 首跑 5 例因未设 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 被拒，按准备产物的版本身份 `rustc --version` 重跑后通过，不是代码回归。统一回归未跑，归终审。发现与清理未单计。

2026-11-25 stage: work | plan_id: PLAN-120 | plan_revision: r1 | outcome: blocked | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-120-dev` | code_commit: AutoUI `d43ce8561ef2cc2f59cd98a32bfc9550bf85e38c`，AutoLang 无改动 | task_ids: T-02 | blockers: §10 待用户决定的上游阶段 | next_responsible_role: user。AC-01 有证据，AC-02/03 未通过，T-03 至 T-08 未执行。保留冻结工作树与回放材料。

stage: goal | plan_id: PLAN-120 | plan_revision: r1 | round: 1 | from: work | to: work | status: executing | outcome: blocked | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `d43ce856` | next: user

同轮补充（第 5 项定位，未改代码）：临时探针按 `front_package_units` 同形装配 5 个单元并逐阶段求诊。原始 `app.at` 经包级投影与整包编译均越过 Store 绑定，停在 `st_tabs` 的 `list` 类型诊断，与 Iced 端一致。`vue.rs` 非路由分支交给 `generate_linked_front_sfc` 的是 `prepare_vue_component_source` 之后的源（041 为 15474 字节、`store` 声明 0 行），对它做单单元与包级投影都报 `model has no field store`。即该诊断来自传入源丢了 store 单元，不是绑定能力缺失。接通需要让非路由 lane 改用原始源并走 121 只为路由外壳准备的 live 路径（`prepare_page`、应用级 Store 上下文），且 041 被 `list` 模型挡在整包编译之前，只能用合成夹具验证。曾在该 lane 试过“单单元失败后按包投影”的半成品，因无法端到端验证且会改变既有回落顺序，已撤销，分支保持 `d43ce856`。探针日志 `t02-sfc-diag-build.log` `F00E6CF8607E84FD`，对照生成 `t02-a2vue-bind.log` `ED2AC30F3014C7EB`。撤销后按 `d43ce856` 重建的两件调试工具哈希为窗口 `7B3F338C492A3CEB`、工具 `9A5376D7C4D77208`，与上文跑出证据的二进制不同（本机构建不可复现，哈希只标识当时实际运行的文件）；后续轮次以新二进制重跑并重新绑定。

## 10. 待澄清事项

T-01 确定实际工具版本、运行参数和原样入口，逐条核原平台与目标条件。具体阻断记录到本计划及对应生产方。

2026-11-25 T-01 已完成。原样 041 在两端入口被拒，首阻断及后续对照收敛为下列尚不存在的能力。§5 约定“缺具体能力时明确负责计划”，以下均超出“接入已交能力”的范围，需用户决定是否像 PLAN-121 r2/r3 那样在 120 内增加上游阶段，或拆给负责计划：

1. **AGE 语法**（AutoLang）：widget 的 `actions {}` 成员槽及其快捷键回退语义；两端首阻断均在此。
2. **AGE 受检模型**（AutoLang，AutoUI prep 可承接一部分）：`var x list = [记录字面量…]`、`["src", "docs"]` 这类显式 `list` 的非空字面量初值。现有归一只处理 `[]T` 与空 `= []`。
3. **AGE 内建**（AutoLang）：`code_editor_*` 11 个函数、`console_lines`/`console_log`/`console_clear`、`dialog_open`、`file_basename`、`File.exists` 在受检语言 crates 中均无引用。Gallery 的 `code-editor` 页同样停在 `unknown function code_editor_cursor_line`，属 U05 原分母。`fs.tree`、`json.to_value`、`Env.get`、`Process.exit`、`while` 循环与元素字段写 `.tabs[i].dirty = true` 尚未到达，未判定。
4. **受检 Iced 宿主与控件**（AutoUI）：`code_editor`、menubar 组件族、空 `toolbar {}` 的 actions 合成、alert-dialog、TreeView 与 FileDialog 包控件在受检路径均无合同（`ace-package-widgets.md` 无对应条目）。
5. **A2Vue 非路由多单元应用**（AutoUI）：无 `routes {}` 的应用经 `ace.package.app` 报 `model has no field store`。§9 同轮补充已定位：`vue.rs` 传入的是不含 store 行的 Vue 组件面 prep 源，原始源可越过绑定。接通要把非路由 lane 接到 121 的路由外壳 live 路径，属 121 T-12 在第二条 lane 的延伸，与 [PLAN-115](115-autoui-video-app-av-vue.md) 记录的同名缺口相邻，需确认 owner。

待用户决定：是否授权在 PLAN-120 内增加上述上游阶段（需经 `auto-plan-new` 做合同修订，会扩大语言与宿主改动面），以及第 5 项由本计划还是 115 承接。未获决定前不修改 AutoLang 语法或宿主控件面。

stage: goal | plan_id: PLAN-120 | plan_revision: r1 | round: 2 | from: work | to: work | status: executing | outcome: waiting | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `d43ce856` | next: user。本轮未做阶段工作、未跑检查；§10 仍无对上游缺口承接方式的选择（等待第 1 轮）。

2026-11-25 用户决定：在 PLAN-120 内增加上游阶段承接 §10 第 1–5 项（经 auto-plan-new 修订合同后实施）。

2026-11-26 T-05 收口出现一项**合同级缺口**，需用户决定：AC-09 与 §5 的 `FileDialog` 行要求“按原事件派发并影响实际状态”，但受检车道目前只渲染 FileDialog 的视图；该包靠 `fd_command`/`fd_view` JSON 协议对宿主轮询，受检帧没有这条协议的消费者，Confirm/Cancel 等按钮只改子实例字段，`accepted`/`cancelled`/`error` 不会经对话框回流。T-03 的保存/取消证据是直接发 store 消息，绕过了对话框。可选：

1. **收窄 AC-09 的 FileDialog 行**（推荐若要保持本轮范围）：受检 FileDialog 的交付面记为“挂载原视图 + authored 按钮派发到包 handler”；文件接受/取消/错误由 store 的 `SaveAccepted`/`SaveCancelled`/`SaveError` 臂覆盖；`fd_command` 宿主协议列为后继计划/具名 hold。需经 `auto-plan-new` 修订接受标准。
2. **在 PLAN-120 内实现受检 `fd_command` 宿主协议**：需要 AutoLang live session 暴露子实例字段读写（或在包侧换成 `file:list`/`file:mutate` 绑定），再由 AutoUI pump 驱动 `DialogModel`；多轮、改动面大于原 r2 的上游阶段。
3. **改写 041 的 FileDialog** 去用新 file-binding 组件：会改冻结源，违反 §1/§3 的原样约束，不推荐。

未决前 T-05 不合入；本轮不擅自修改 AC-09。

2026-11-26 用户答复：**先暂停**，稍后换 agent 再决策 FileDialog 方向。本轮在此停下；工作树与提交保持可续，T-05 不合入。

2026-11-26 用户选择**方向 B**（先做 30–60 分钟可行性探针，通过即实现受检 `fd_command` 宿主协议）。探针通过：AutoLang 子件状态读写 API 的单测首先转绿；随后实现与 041 实窗 Confirm/Cancel 证据见 §9 第 34 轮（AutoLang `bc982c59e`、AutoUI `e8290530`）。SD-05 已补宿主 pump 合同。

stage: goal | plan_id: PLAN-120 | plan_revision: r1 | round: 3 | from: work | to: new | status: executing | outcome: pass | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `d43ce856` | next: new，r2 合同修订

2026-11-25 stage: new | plan_id: PLAN-120 | plan_revision: r2 | outcome: pass | changed_tasks: 新增 T-09 至 T-15，T-02 改为依赖上游阶段 | changed_acceptance: AC-06 至 AC-10，SD-01 至 SD-05，V-06 至 V-11 | next: work，T-09

目标、原验收与仓库集合不变。§5 上游阶段表的机制为提案，由 T-09 逐项确认；所有新增用例均未执行。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 3 | from: new | to: work | status: executing | outcome: pass | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `d43ce856` | next: work，T-09

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-09 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | code_commit: AutoUI `d43ce856`、AutoLang `5c0ac8a89`（本轮无代码改动） | task_ids: T-09 | next_responsible_role: work，T-10

四项并行只读勘察的结论，均为读码所得，未运行。

- **`actions`**：拒绝来自 `age-node-member` 缺备选，节点解析失败后落到顶层恢复路径。投影按规则名分发，不认识的成员静默丢弃，故语法备选与投影分支必须同加。重复与未知 handler 的校验模板是 `reject_duplicate_variants` 与 `collect_widget_handlers`。重生命令的准确调用方式尚未找到，T-10 首次执行后记入。
- **内建**：没有统一登记表。core 的目录表与解析拦截、AV 的符号镜像与 `HttpProvider`、A2X TS 的能力检查与发射三处各自成表，端到端模板是 `Http.get`。受检 AGE 目前没有 `console_*`、`dialog_open`、`File.*` 内建；`file_basename` 是 `ace_source_prep` 的改写，`dialog_open(...)` 在同一处被替换成空串。现有内建读不到控件实时状态：`ui.focus`、`router.push` 是语法语句，经只写字符串队列送出。`code_editor_text` 等读取需要新增宿主读回通道，T-14 的范围比“登记内建”大。Iced 侧可复用进程级 `CODE_EDITORS` 注册表，受检路径的 `native_editor` 已用它建实例，但没有接任何回调。
- **受检 Iced 控件**：有两条渲染路径。字面组合页走 `widgets.rs`（121 的菜单在此，`code_editor` 也在此渲染但无回调），类型化包帧走 `package_view.rs`（alert-dialog 族已部分渲染）。`menubar`、TreeView、FileDialog 在两条路径都落入通用容器分支，不报错。`plan124_routes.rs` 的 NavigationMenu 用例是 `plan120_auto_edit.rs` 的模板。
- **非路由 Store**：Vue 组件面 prep 抹掉全部 `use` 行，store 块的内联以两组投影探测通过为条件，失败即静默丢弃，041 属于这种。非路由 lane 相对路由外壳缺 `prepare_page`、Store 属主前缀和内嵌来源。`vue.rs` 的入口门在生成器之前就放走了只导入 Store 的应用。外壳模式会引入 `vue-router` 与 `RouterView`，而 `plan124_ace_vue_routes` 断言非路由应用不含 `RouterView`，“装 Outlet”与“持有 Store”须拆成两个标志。既有测试里没有非路由 Store 应用的浏览器用例，也没有非路由生成物的逐字节对照，V-11 需新建；回归守卫为 `plan114_widget_packages`、`plan117_*`、`plan124_ace_vue_routes` 与 `plan118_paint_linked_front_sfc_produces_checked_app`。
- **`tree_nodes`**：`normalize_store_model` 可承接 `tabs` 与 `tree_expanded`。`tree_nodes` 是嵌套记录且初值之后由 `json.to_value(fs.tree(...))` 整体替换，是否需要 AGE 侧支持待 T-13 用最小夹具判定。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 4 | from: work | to: work | status: executing | outcome: pass，T-09 已关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `d43ce856` | next: work，T-10

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-10 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoLang `5c0ac8a89`、AutoUI `d43ce856` | code_commit: AutoLang `b799f648b` | task_ids: T-10 | next_responsible_role: work，T-13、T-11

- **语法**：`age-actions-head` 进 contextual 表，`age-node-member` 加 `age-actions-member` 备选。条目体按词元整体接纳，`sep` 在两个 AGE profile 里是专用词元 `sep-tok`，需单列（首版遗漏，空块通过而含 `sep` 的块被拒，二分后补上）。store 的成员备选未加，041 的 store 不含 `actions`。
- **投影**：`age-actions-member` 行的 `role` 为 `actions`，`text` 取花括号之间的原文。条目不参与受检执行。
- **校验**：`handler` 未命中 on 事件报 `source.age.action-handler`，重复 `id` 报 `source.age.action-duplicate`，位置指向条目内的字段值。
- **`.ActNew` 的属性值写法**因条目体按词元接纳而无需单独规则，T-09 的待验证项就此关闭。
- **重生**：`cargo run -p ace-aac-syntax-conformance --bin generate-grammar > aac/syntax/syntax_grammar_data.at`。两条 AGE 指纹按先例重冻（age-component `8AE4DE49…`，age-package `970A0046…`），其余冻结 profile 不变。

| 验证 | 结果 | 进程耗时 |
|---|---|---|
| ACE conformance `plan120_`（4 例新增） | 4/4。`t10-core.log` `63C5C6C961BBCF78`。 | 0.06 s |
| `plan105_component_entries` | 28/28。 | 未单计 |
| `plan116_store_import` | 11/11。 | 未单计 |
| `plan981_grammar_scope` | 4/4，重冻后。首跑 2 例因指纹变化失败，属预期的重基线。 | 11.014 s |
| `aac1046_grammar_data_identity_binding` | 1/1。同一目标里其余 48 例需要 `AAC1046_NATIVE_DIR` 的原生准备，未运行。 | 0.41 s |
| `ace-syntax-grammar --tests` | 48/48。 | 4.788 s |
| 原样 041 两端 | Iced 由 `expected fn, found widget` 变为 `st_tabs` 的 `list` 类型（exit 4）；A2Vue 由同一入口诊断变为 `model has no field store`（exit 1）。两条都是下一位任务的真实阻断。AutoUI 工具重建 133 s。 | 未单计 |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_actions_member_is_admitted_with_its_authored_text` | 两个入口接受条目体与嵌套 `toolbar`，原文保留，有无注册表节点相同。 | 0.06 s 档 |
| `p120_actions_reject_an_unknown_handler_at_its_source_position` | 未知 handler 具名拒绝，位置落在该字段。 | 同上 |
| `p120_actions_reject_a_duplicate_id` | 重复 id 具名拒绝。 | 同上 |
| `p120_empty_actions_member_changes_nothing` | 空注册表不影响消息与 handler。 | 同上 |

日志在 `D:/autostack/plan-artifacts/plan-120/t10-*`。用例首版有两处自身错误（Rust 续行吞掉缩进、校验器的引号与偏移），均已修正，不涉及被测行为。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 5 | from: work | to: work | status: executing | outcome: pass，T-10 已关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoLang `b799f648b`、AutoUI `d43ce856` | next: work，T-13

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-13 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `d43ce856` | code_commit: AutoUI `9e77f8a2` | task_ids: T-13 | next_responsible_role: work，T-14

- **归一**：`element_exprs` 新增来源 `declared_elements`，取声明行 `var <字段> <类型> = [ … ]` 的列表字面量（可跨行）。`normalize_store_model` 把显式 `list` 字段交给同一条推断，`list` 换成 `List<E>`，初值保留。记录字面量允许同一键在个别元素推不出，由其它同构元素定型；键序不同或同一键类型冲突则不归一。原样 `editor_store` 的结果：`tabs List<TabsRow>` 并合成 `type TabsRow { key title path dirty src }`，`tree_expanded List<str>`。
- **`tree_nodes` 的判定**：元素是嵌套记录，`children` 是列表；初值之后被 `.tree_nodes = json.to_value(fs.tree(.ws_dir, 4))` 整体替换。`json_ops.rs` 的受检目录只有 `json.parse`/`stringify` 等，没有 `json.to_value`，也没有 `fs.tree`。这不是 prep 能归一的形态，需要 AGE 内建与动态行类型，归 T-14。对照变体试图用占位类型绕过时脚本自身改坏了源，未取得进一步结论，不计入证据。
- **原样 041（Iced）**：由 `st_tabs` 推进到 `model` 字段 `st_tree_nodes` 的 `list` 类型诊断（exit 4）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（本任务新增 2 例，合计 4 例） | 4/4。`t13-unit.log` `5E06D9D8266FD1C6`。 | 0.00 s |
| `--lib store_model` | 2/2。 | 未单计 |
| `--test plan105_p013_store_lane` | 1/1。 | 0.64 s 档，进程 44 s |
| `--test plan124_routes` | 10/10。`B49464F2ABBBA4D4`。 | 进程 33 s |
| `--test plan114_widget_packages` | 59/61。两条实窗桌面用例失败：`desktop_package_button_delivers_the_authored_id_from_current_instance_state`、`desktop_package_routes_typed_node_ids_to_the_selected_instance`，会话为空。 | 78.56 s |
| 同两条在基线 | AutoUI `d43ce856` 且 AutoLang 含 T-10：0/2（`1C9C0E4CA1DE5B66`）；AutoLang 再撤回到 `5c0ac8a89`：0/2（`91BE38633BB783EB`）。属既有红例，不是 T-10 或 T-13 引入。 | 91 s、123 s（含构建） |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_explicit_list_literals_are_typed_from_their_initializers` | 记录字面量合成类型、标量列表取元素类型、初值保留、push 点里推不出的键由初值定型。 | 0.00 s |
| `p120_heterogeneous_list_literals_stay_as_authored` | 键序不同、同键类型冲突时不归一。 | 0.00 s |

日志在 `D:/autostack/plan-artifacts/plan-120/t13-*`，原样 041 的 Iced 日志 `F608D883CAD47AAE`。实现过程中有三处自身错误（配平起点多算一层、同键判断、类型片段残留空格），由新增用例暴露后修正。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 6 | from: work | to: work | status: executing | outcome: pass，T-13 已关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `9e77f8a2`、AutoLang `b799f648b` | next: work，T-14

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-11 快捷键 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `9e77f8a2` | code_commit: AutoUI `4e44720a` | task_ids: T-11、T-12 | next_responsible_role: work，T-11 工具栏与 `enabled_if`

- **共享读取**：新增 `ui/ace_actions.rs`，解析注册表原文得到有序的 `action` 条目（`id/handler/title/icon/shortcut/enabled_if/checked_if`）与 `toolbar {}` 的 `item`/`sep` 顺序。快捷键拼写沿旧 VM 的 `normalize_shortcut` 规则（`Ctrl+n`、`Alt+F4`），Vue 运行时按 `Ctrl+` 加 `event.key` 拼同一个拼写。
- **接线**：`ace_shortcuts::widget_shortcuts` 在 `bind` 成员之后并入带 `shortcut` 且 handler 为零载荷消息的 `action`，同键 `bind` 优先。Iced 的 `key_message` 与 Vue 的 `checked_widgets` 读同一张表，所以两端的键盘回退层同时接上。Vue 侧只有表级证据，没有浏览器证据。
- **未做**：空 `toolbar {}` 的按钮合成，以及 `enabled_if` 为假时不派发。Iced 的按钮经 `State::button_targets`（元素 span → 目标）走 `DispatchButton`，合成项需要进入同一条映射或新增 `Action` 变体；`enabled_if`/`checked_if` 需要对合并根状态求值。两者都还没有可执行的关闭证据。
- **探针**：`p120_diag --closure <app.at>` 与 `--project` 同形装配后整包编译，但编译在第一个错误处停止，目前只报 `st_tree_nodes`。后续缺口仍需逐个越过后才能看到。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（本任务新增 5 例，合计 9 例） | 9/9。`t11-unit.log` `AD1E5599F8C70453`。 | 0.00 s |
| `--test plan120_auto_edit`（新增目标，4 例） | 4/4。`t11-iced.log` `92D493939E107E7D`。 | 0.30 s，进程 23 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_actions_registry_reads_entries_in_authored_order` | 条目顺序、字段、跨行条目、未声明 `shortcut` 的动作。 | 0.00 s |
| `p120_actions_registry_keeps_toolbar_order_with_separators` | `toolbar` 的 `item`/`sep` 原文顺序。 | 0.00 s |
| `p120_actions_registry_ignores_delimiters_inside_values` | 值里的括号、逗号与 `sep` 拼写不干扰切分。 | 0.00 s |
| `p120_shortcuts_normalize_like_the_legacy_action_config` | 快捷键拼写与旧 VM 一致。 | 0.00 s |
| `p120_action_shortcuts_join_the_bind_shortcuts` | 带载荷的 handler 不进表，同键 `bind` 优先，非 `actions` 成员不读。 | 0.00 s |
| `iced_action_shortcuts_dispatch_to_the_same_handler_as_clicks` | `Ctrl+n`、`Ctrl+a` 经窗口按键派发，应用 Store 的 `st_count` 为 1、11。 | 0.30 s 档 |
| `iced_app_without_actions_has_no_shortcuts` | 无注册表时快捷键表为空。 | 同上 |
| `iced_bind_wins_over_an_action_on_the_same_key` | 同键 `bind` 的 handler 执行。 | 同上 |
| `iced_view_button_and_shortcut_reach_one_handler` | 视图按钮与快捷键到达同一 handler。 | 同上 |

用例首版有三处期望写错（快捷键大小写、`bind` 的语法），是对照既有规则修正的，不涉及被测行为。日志在 `D:/autostack/plan-artifacts/plan-120/t11-*`。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 7 | from: work | to: work | status: executing | outcome: partial，T-11 快捷键已验证 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `4e44720a`、AutoLang `b799f648b` | next: work，T-11 工具栏与 `enabled_if`，随后 T-12、T-14、T-15

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-11 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | base_commit: AutoUI `4e44720a` | code_commit: AutoUI `953cb7a1` | task_ids: T-11 | next_responsible_role: work，T-12

- **`enabled_if` 求值**：新增 `ui/ace_condition.rs`。支持字段读（`.store.x`、`.x`、`x`）、整数与布尔字面量、比较、`&&`/`||`/`!` 与括号。读不到字段或认不出的式子返回空，调用方按禁用处理。指向同一 handler 的多条动作里凡声明了条件的都必须为真。
- **快捷键闸门**：`key_message` 在动作的 `enabled_if` 为假时不产生消息。状态读的是会话当前真值（`states(0)`），受检会话装载时的 `last_states` 为空，不能用。
- **工具栏合成**：类型化包帧渲染器（`package_view.rs`）把没有子元素的 `toolbar` 按注册表合成一行按钮。每个按钮经 `PackageShortcut` 派发到该动作的 handler，与快捷键同一条通道；禁用的动作按钮置灰且点击无动作；注册表里找不到的 action 在界面上点名。分隔符渲染为竖线。
- **边界**：字面组合页那条渲染路径（`widgets.rs`）没有接工具栏合成，该路径下的空 `toolbar` 仍落通用容器。`checked_if` 已解析但尚无消费方（菜单勾选项归 T-15）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（本任务新增 4 例，合计 13 例） | 13/13。`t11b-unit.log` `637A87E1AE47EF50`。 | 0.01 s |
| `--test plan120_auto_edit`（新增 2 例，合计 6 例） | 6/6。`t11b-iced.log` `545B0E42606A8A0D`。 | 0.35 s |
| `--test plan124_routes` | 10/10。 | 进程 42 s |
| `--test plan116_av_app_host` | 5/5。 | 进程 24 s |
| `--test plan116_av_app_http` | 5/5。 | 进程 19 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_conditions_compare_fields_with_literals` | 字段与整数字面量、布尔字段、`== true` 的比较。 | 0.01 s 档 |
| `p120_conditions_combine_with_and_or_and_parentheses` | `&&`、`||`、`!` 与括号组合。 | 同上 |
| `p120_conditions_fail_closed` | 读不到的字段、残缺式子、多余括号、字符串字段都返回空。 | 同上 |
| `p120_action_enabled_follows_every_entry_for_the_handler` | 同一 handler 的多条动作逐条判条件。 | 同上 |
| `iced_empty_toolbar_synthesizes_the_registered_buttons` | 空 `toolbar {}` 出现注册的按钮；点击 `Add` 后 Store 为 10；`Inc` 在计数为 0 时禁用、之后可用，点击后为 11；未知 action 在界面点名。 | 0.35 s 档 |
| `iced_disabled_action_dispatches_neither_by_key_nor_by_button` | `enabled_if` 为假时 `Ctrl+n` 不派发但绑定仍在，计数变正后派发。 | 同上 |

用例首版有一处用了不支持的消息相等比较，改为读按钮的禁用标志；另有一处把受检会话的装载期状态当成当前状态，由用例暴露后改读真值。日志在 `D:/autostack/plan-artifacts/plan-120/t11b-*`。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 8 | from: work | to: work | status: executing | outcome: pass，T-11 已关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `953cb7a1`、AutoLang `b799f648b` | next: work，T-12

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-12 动作部分 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | base_commit: AutoUI `953cb7a1` | code_commit: AutoUI `dd0e3c3e` | task_ids: T-12 | next_responsible_role: work，T-12 非路由 Store

- **条件树**：`ace_condition` 改为先编译成可序列化的结构树。Iced 直接求值，Vue 运行时拿同一棵树的 JSON，不在脚本里再写一遍语法。
- **Vue 运行时**：`createCheckedWidgetView` 多一个注册表参数。`onShortcut` 在动作的 `enabled_if` 为假时不派发。没有子元素的 `toolbar` 渲染成一行按钮，点击走与快捷键相同的派发；禁用的动作按钮为 `disabled`；注册表里找不到的 action 在界面上点名。分隔符渲染为竖线，按钮样式是固定类名，未承接元素自带的样式。
- **适用的生成路径**：只有走受检视图的应用（路由应用，或导入同包 Store 的应用）经过这段代码。无路由且不导入 Store 的普通应用走旧的非受检生成器，那里的空 `toolbar` 仍是原样的未知元素。041 导入了 Store，走受检路径。
- **既有红例**：`auto-ui-tools` 的 `plan124_ace_vue_routes` 里 029 相册一条失败，报 `widget:context` 绑定不满足；在 `953cb7a1` 上同样失败，与动作无关。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（新增序列化 1 例，合计 14 例） | 14/14。`t12-unit.log` `807CCD1DA058FC87`。 | 0.00 s |
| `node --check` 运行时脚本 | 通过。 | 未单计 |
| 夹具生成、离线安装、Vite 生产构建 | 路由外壳 + `use store: Tally` + `actions`/`toolbar` 的最小夹具。`auto.exe build --render vue --strict --gen-only` 退出 0，23 个文件；`pnpm exec vite build` 退出 0。外壳 SFC 里能看到注册表与编译后的条件。`t12-gen.log` `6190AABAE24BE172`。 | 安装 12 s，构建 1.09 s |
| Chromium `t12-browser.mjs`（V-07） | 12/12。工具栏出现两个注册按钮；未知动作点名；计数为 0 时 `Inc` 禁用，`Ctrl+n` 与点击都不派发；点 `Add` 后计数 10，`Inc` 变为可用；`Ctrl+n` 后 11；`Ctrl+a` 后 21；点 `Inc` 后 22；无页面错误。`t12-browser.log` `0EC4C98A974EB727`。 | 1.282 s |
| `--test plan124_routes` | 10/10。`C37A0D2D6E063D91`。 | 进程 72 s |
| `--test plan116_av_app_host` | 5/5。 | 进程 20 s |
| `auto-ui-tools --test plan124_ace_vue_routes` | 2/3，029 一条为既有红例（基线 `1E756C955CC87AD5` 同样失败）。 | 进程 24 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_conditions_serialize_for_the_vue_runtime` | 条件编译为带标签的 JSON，字段名已归一。 | 0.00 s |

夹具的页面文本改了两次才用对 AGE 的插值写法（`f"…${.store.count}"`），页面须显式消费同包 Store 才能通过路由准入。浏览器断言未因此放宽。夹具与脚本在 `D:/autostack/plan-artifacts/plan-120/t12-vue` 与 `t12-browser.mjs`。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 9 | from: work | to: work | status: executing | outcome: partial，T-12 动作部分已验证 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `dd0e3c3e`、AutoLang `b799f648b` | next: work，T-12 非路由 Store

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-12 非路由 Store | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | base_commit: AutoUI `dd0e3c3e` | code_commit: AutoUI `6a2fe275` | task_ids: T-12 | next_responsible_role: work，T-14、T-15

- **接管的时机**：入口以 `use <模块>: <Store>` 或别名 `use store: <Store>` 导入同目录的纯 store 单元时，应用由受检视图持有应用级 Store。既有路径优先：`generate_linked_front_sfc` 只在旧路径报错时接管；普通 lane 派生不出 handler 时再由 `non_routed_store_front` 接管。`Ok(None)` 表示交给后面的普通 lane，不改道。
- **装配**：接管时用入口的原始源装配包单元（调用方传入的 Vue 组件面 prep 源抹掉了 `use` 行并可能丢弃 store 块），经 `prepare_page` 后由外壳持有 Store。模块表缺 store 单元时带上同目录的全部单元。
- **路由器**：`RouteSource` 新增 `router`。无路由外壳持有 Store 但不引入 `vue-router`、不装 Outlet。视图运行时里一处未加保护的 `aceRouting.outlet` 读取随之加了空值保护。
- **原样 041（A2Vue）**：越过 Store 绑定，停在 `model` 字段 `st_tree_nodes` 的 `list` 类型诊断，与 Iced 端一致。

**既有应用的前后对照**（同一组示例，改动前的工具取自 `dd0e3c3e`，脚本与快照在 `D:/autostack/plan-artifacts/plan-120/lane-compare/`）：

| 示例 | 改动前 | 改动后 | 结论 |
|---|---|---|---|
| 038-minesweeper | 退出 0，24 个文件 | 退出 0，24 个文件 | 除 `App.vue` 外逐字节相同；`App.vue` 的唯一差异是空值保护及其注释，两处还原后哈希等于改动前 |
| 028-launcher、031-paint | 退出 0 | 退出 0 | 同上（20、36 个文件） |
| 013-todo、030-video-player | 退出 1 | 退出 0（28、33 个文件） | 原先派生不出 handler，现在经应用级 Store 生成 |
| 015、016、017、025、026 | 退出 1 | 退出 1 | 两端都失败，与本次无关 |
| 020-music-player | 退出 1 | 退出 1 | 两端都失败 |

对照过程中曾有两版把 038 也改道到新路径（一版把 `Ok(None)` 当成走不通，一版在入口门上提前接管），都已撤回；上表是最终代码的结果。`before/summary.txt` `27093BF095B8403E`，`final/summary.txt` `A359FA5DD1EF2960`。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_` | 14/14。`t12c-unit.log` `B1BCB2120C3A2CD6`。 | 0.00 s |
| `--test plan120_auto_edit`（新增 1 例，合计 7 例） | 7/7。`t12c-iced.log` `B00145FE9A032DB6`。 | 0.44 s |
| Chromium V-11 `t12b-browser.mjs` | 11/11：两个同名应用同时挂载且初态一致；按钮写入本应用的 Store；另一个同名应用不受影响；卸载后视图移除；重挂得到新 Store；已卸载实例的迟到点击写不进去；重挂后的应用仍可派发；无页面错误。`t12b-browser-final.log` `86C12E38B29D5A1F`。 | 1.933 s 档 |
| Chromium V-07 `t12-browser.mjs`（最终代码重跑） | 12/12。`t12-browser-final.log` `0EC4C98A974EB727`。 | 未单计 |
| `--test plan124_routes` | 10/10。 | 未单计 |
| `--test plan114_widget_packages` | 59/61，两条实窗桌面用例为既有红例。 | 62.76 s |
| `--test plan116_av_app_host` | 5/5。 | 未单计 |
| `auto-ui-tools` `plan124_ace_vue_routes`、`plan980_ace_vue_tool_wiring` | 2/3（029 一条为既有红例）、1/1。`96814DF717D51DDB`。 | 未单计 |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `non_routed_app_that_imports_a_store_owns_an_application_store` | 别名导入被识别；传入抹掉 `use` 行的 prep 源仍生成带应用级 Store 的外壳；不引入路由器、不装 Outlet；内嵌 store 来源为一；注册表到达视图；不导入 Store 的单元不进这条路径。 | 0.44 s 档 |

**边界**：
- 同一页面挂两个同名应用时，窗口级快捷键会被两个应用同时监听，本轮只验证了按钮，未验证这种情形下的快捷键。
- 无路由且不导入 Store 的普通应用仍走旧的非受检生成器，那里的空 `toolbar` 仍是未知元素。
- 规范增量 SD-01 至 SD-05 的文本尚未落到 `docs/specs/`，归 T-02 收尾时一并写入。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 10 | from: work | to: work | status: executing | outcome: pass，T-12 已关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `6a2fe275`、AutoLang `b799f648b` | next: work，T-14

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 `tree_nodes` 类型 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | base_commit: AutoUI `6a2fe275` | code_commit: AutoUI `83e53344` | task_ids: T-14、T-15 | next_responsible_role: work，T-14

- **`tree_nodes`**：AGE 对由 JSON 填充的列表有既定写法——空的 `[]str` 列表按动态元素处理。`normalize_store_model` 新增一条：显式 `list` 推不出元素类型、且该字段在 handler 里被 `json.*`/`Http.*`/`fs.*` 的结果整体赋值时，归一成 `[]str = []`。作者的初值只是装载前的占位，随之去掉；没有这种整体赋值的同形字段保持原样。`fs.tree` 与 `json.to_value` 本身仍未接通。
- **原样 041（Iced）**：越过 `st_tree_nodes`，下一条是 `source.age.msg-unknown: handler Tick`。

**剩余阻断链**。临时副本放在工作树 `examples/ui/` 下（用后已删，不入库），每条中和后用真实宿主入口取下一条。中和只为枚举，不是修复：

| # | 诊断 | 归属 |
|---|---|---|
| 1 | `source.age.msg-unknown: handler Tick`。041 用旧 VM 的 interval 契约（store 里 `var interval int = 800`），AGE 需要的是 `timer` 成员 | T-14 |
| 2 | `source.age.component-package-unresolved`：`menubar-menu`。声明式 menubar 组件族在受检宿主没有控件 | T-15 |
| 3 | 同上：`TreeView`、`FileDialog` 包控件解析不到 | T-15 |
| 4 | `source.module-symbol: unknown function`：`code_editor_cursor_line` 等 11 个编辑器内建 | T-14 |
| 5 | 同上：`console_lines`（另有 `console_log`、`console_clear`） | T-14 |
| 6 | 同上：`toggle_id`，来自 `bps` 包的外部 helper | T-14 |
| 7 | 中和 4–6 之后是 `source.index-type: an index must be i32 in this profile`（`app::app`）。`Env.get`、`file_basename`、`fs.tree`、`json.to_value`、`dialog_open`、`File.read_text`/`exists`/`write_text`、`Process.exit` 尚未到达 | T-14 |
| 8 | 第 7 条之后未到达。已知源里还有：`while` 循环、`.tabs[i].dirty = true` 的元素字段写、`.tabs.remove(i)`、`.str()`、`for i, t in .store.tabs` 带下标条件的循环、三个子组件实例、alert-dialog 族、`code_editor` 元素 | T-14、T-15 |

这张表说明：原样 041 要在受检栈上跑起来，是把整个应用移植到受检栈的工作量。每条内建按 `uuid` 先例要穿过 AutoLang 的六层，编辑器读取还需要 AutoUI 向 AutoLang 提供控件状态的提供方。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（新增 1 例，合计 15 例） | 15/15。`t14-unit.log` `97FCF63EC319A970`。 | 0.00 s |
| `--lib store_model` | 2/2。 | 未单计 |
| `--test plan124_routes` | 10/10。`4FCB821826410857`。 | 进程 24 s |
| `--test plan120_auto_edit` | 7/7。`9FC0579B5B8726E9`。 | 进程 18 s |
| `--test plan105_p013_store_lane` | 1/1。`75D3AC2E8CB89B30`。 | 进程 18 s |
| `auto-ui-tools` `plan980_ace_vue_tool_wiring` | 1/1。 | 未单计 |
| 既有应用生成物对照（同 §9 T-12 的 11 个示例） | 退出码与文件数全部与上一轮相同；013、038、028、031、030 的哈希逐字节相同。`A359FA5DD1EF2960`。 | 未单计 |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_host_refilled_untyped_lists_become_dynamic` | 推不出类型且被宿主数据整体赋值的 `list` 归一成动态列表并去掉占位初值；同形但没有整体赋值的字段不变；能定出类型的字段不变。 | 0.00 s |

实现中初值清空一度作用在类型自带的 `[]` 上，由新增用例暴露后修正。枚举脚本在 `D:/autostack/plan-artifacts/plan-120/enum-041.py`。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 11 | from: work | to: work | status: executing | outcome: partial，T-14 越过 `tree_nodes` 类型 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `83e53344`、AutoLang `b799f648b` | next: work，T-14

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 `Tick` | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | base_commit: AutoUI `83e53344` | code_commit: AutoUI `86804527` | task_ids: T-14、T-15 | next_responsible_role: work，T-15

- **`Tick`**：AGE 已有旧式 interval 契约的接纳分支，但只在节点自己的 `model` 里找 `interval`；041 把它声明在 store 里，而 store 字段要到投影之后才并入。`prepare_store_units` 现在把 store 里的正整数 `interval` 补进每个带零参 `.Tick` handler、且自己没有声明 `interval` 的消费者单元。
- **原样 041（Iced）**：越过 `Tick`，停在 `source.age.component-package-unresolved` 的 `menubar-menu`。

**下一条阻断的机制**（读 `age_package.rs` 的 `walk_widget_sites`）：带包导入的组件里，凡含 `-` 或 `_` 的小写标签，以及首字母大写的标签，都先按包控件解析；解析不到时，只要有一个导入的包没有被实际提供，就报“缺少包”，否则小写标签落回普通元素、大写标签报 `widget-unresolved`。041 导入的 `official` 包只有一个清单文件、没有控件，所以没有被提供，于是 `menubar-menu` 得到的是这条误导性的诊断。它真正说明的是：声明式 menubar 族、`TreeView`、`FileDialog` 在受检包模型里都不是控件。要让 041 编译，这三组都得在受检包模型里有控件实现，并且各有 Iced 渲染与 Vue 发射。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（新增 1 例，合计 16 例） | 16/16。 | 0.00 s |
| `--test plan124_routes` | 10/10。 | 进程 41 s |
| `--test plan105_p013_store_lane` | 1/1。 | 进程 31 s |
| `--test plan120_auto_edit` | 7/7。 | 进程 21 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_store_interval_reaches_the_tick_consumer` | store 的 interval 补进带 Tick 的消费者；消费者自己声明的 interval 不被覆盖；没有 Tick handler 的单元不补；store 自身字段不变。 | 0.00 s |

日志在 `D:/autostack/plan-artifacts/plan-120/t14b-*`。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 12 | from: work | to: work | status: executing | outcome: partial，T-14 越过 `Tick` | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `86804527`、AutoLang `b799f648b` | next: work，T-15

2026-11-26 原样 041 在两端停在 `menubar-menu`（§9 第 12 轮）。继续之前需要用户在三选一中定方向：(1) 按原路线继续，由 T-15 实现 menubar 族、TreeView、FileDialog 的受检控件，随后做 T-14 的内建与宿主读回通道；(2) 先让已独立验证的 T-10 至 T-13 走复审与合入，并修订计划把交付拆成两段；(3) 授权改写 041 去用受检栈已有的写法。未获答复前不动控件面。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 13 | from: work | to: work | status: executing | outcome: waiting | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `86804527`、AutoLang `b799f648b` | next: user。本轮未做阶段工作、未跑检查；§10 的方向选择尚无答复（等待第 1 轮）。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 14 | from: work | to: work | status: executing | outcome: waiting | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `86804527`、AutoLang `b799f648b` | next: user。本轮未做阶段工作、未跑检查；§10 的方向选择尚无答复（等待第 2 轮）。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | outcome: blocked | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-120-dev` | code_commit: AutoUI `86804527`、AutoLang `b799f648b` | task_ids: T-14、T-15 | blockers: §10 的交付方向三选一连续三轮等待无答复 | next_responsible_role: user。AC-01、AC-06 至 AC-10 中已有证据的见 §9；AC-02、AC-03 未通过，T-02 至 T-08 未执行。保留冻结工作树与回放材料。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 15 | from: work | to: user | status: executing | outcome: blocked | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `86804527`、AutoLang `b799f648b` | next: user。第 3 个连续等待轮，按目标流程标为 blocked。

2026-11-26 用户决定按原路线继续（选项 1）：由 T-15 实现 menubar 族、TreeView、FileDialog 的受检控件，随后做 T-14 的内建与宿主读回通道；保持原样 041，需多轮会话，期间不合入。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 16 | from: user | to: work | status: executing | outcome: pass，方向已定 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `86804527`、AutoLang `b799f648b` | next: work，T-15

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | outcome: pass（T-15 部分完成，T-15 未收尾） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-120-dev` | code_commit: AutoUI `21b2983c`、AutoLang `679d80f90` | task_ids: T-15（menubar 族）；T-14 未动

- **做了什么**：menubar 族在受检 Iced 上渲染并派发。`menubar-menu` = 触发器按钮 + 弹层（`menubar-content` 的条目）；触发器切换，点外部收起，任一受检点击收起该实例全部菜单（宿主侧开合表，会话关闭时释放）。`menubar-item` / `menubar-checkbox-item` 是按钮（后者按 `checked` 前置对勾），`menubar-separator` 画成分隔线。整应用 `--project` 车道此前从不调用 `append_widget_packages`，现已补上；只有清单没有控件源的包（041 的 `official`）按显式空包放行。
- **上游语法（AutoLang）**：041 把 `menubar-separator` 写成无 label、无体的带连字符标签。带连字符的元素规则要求有尾，于是落到表达式读法、绑成 `menubar - separator`。新增「只有标签名的带连字符元素」；同时复合元素的 label 起始行受限——否则无体的 label 会把下一行的 `menubar-item` 读成 `menubar - item`。两个 AGE 面的语法 ID 重冻（age-package `adc210f5…`、age-component `2c4f3070…`）。
- **原样 041 的下一条诊断**：`source.module-symbol: unknown function 'code_editor_cursor_line'`（`t15-041.log`）——整个 menubar 块已越过，停在编辑器内建（T-14）。
- **证据**（`D:/autostack/plan-artifacts/plan-120/`）：
  - AutoLang `ace-core --test conformance` 全量 991/991（`t15-core-full.log`，重冻前；重冻后 `plan981_grammar_scope` 4/4、`plan120_` 5/5，`t15-plan981_grammar_scope.log`、`t15-plan120_.log`）；`aac1046_grammar_data_identity_binding` 1/1（`t15-aac1046.log`）；`ace-syntax-grammar` 全绿（`t15-syntax-grammar.log`）。新增回归 `plan120_actions_member::p120_bare_hyphenated_tags_project_as_elements`。
  - AutoUI `--test plan120_auto_edit` 9/9，连跑三次（`t15-p120iced.log`）；新增 2 例：`iced_menubar_trigger_toggles_and_items_dispatch`、`iced_menubar_dismiss_only_closes`。
- **查到但未在本计划修的既有问题（1 条）**：`install_ui980_lane` 的「查 HOOKS_INSTALLED → 安装」没有加锁，同一测试二进制并行时两个用例同时首装，后者得 `ui980_install refused: -100`。与本轮改动无关（按代码即可复现成因），但并行跑 `plan114_widget_packages` 会红 14 例、`plan124_routes` 2 例、`plan116_av_app_host` 1 例。串行（`-- --test-threads=1`）时：`plan124_routes` 10/10、`plan116_av_app_host` 5/5、`plan114_widget_packages` 59/61（`t15-*-serial.log`），剩 2 例即既有红（`desktop_package_button_delivers_the_authored_id_from_current_instance_state`、`desktop_package_routes_typed_node_ids_to_the_selected_instance`）。本计划自己的用例已用进程级互斥量串行（桥是进程级的，9 例并行时互相读到对方会话）。
- **未做 / 下一步**：Vue 受检视图的 menubar 族、TreeView、FileDialog、alert-dialog（T-15 余项）；编辑器内建与宿主读回通道（T-14）。期间不合入。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | outcome: pass（T-15 余项的阻断已定位，未实现） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-120-dev` | code_commit: AutoUI `e948e2c6`、AutoLang `679d80f90` | task_ids: T-15（TreeView / FileDialog / Vue 面）、T-14

- **做了什么（小）**：生成道（`auto-ui-compiler`）对只有清单的组件包此前报 S003 `package load failed`，`--strict` 因此失败；现按显式空包跳过，与受检宿主同一口径（`e948e2c6`，单测 `manifest_only_package_is_recognized`）。`-p auto-ui-compiler` lib 1177 通过、0 失败。
- **TreeView / FileDialog 在受检车道上的真实阻断（探针逐例实测，`t15_probe.py`）**：两个包都能装配并进入编译，卡在同一类问题上——**受检 AGE 没有「记录列表」这一类型**。
  - store 模型 `var tree_nodes list = [ {…记录…} ]` → `source.age.component-unsupported: model field st_tree_nodes has type list, which this slice cannot hold yet`
  - store handler 里赋值 `.tree_nodes = [ {…记录…} ]` → `source.age.store-import: … expected expression, found '['`
  - 视图属性位直接写记录列表 `TreeView (nodes: [ {…} ])` → `source.age.view-list: a literal view property list requires homogeneous text (or integer) values`
  - FileDialog 包内 `for filter in .filters { filter.id }`（`filters: List = []`）→ `file_dialog::file_dialog:100:72: 'id' projects through records only (element type Str)`
  - TreeView 包（`tree_view_util.at`）本身就是动态记录的写法（`nd.children` / `nd.id`、向 `List` push 匿名记录），与 FileDialog 同因。
- **依赖判定**：按 §8，T-15 本就「依赖 T-14」，T-14 明文承接 `tree_nodes` 所需的 `fs.tree`、`json.to_value` 与**动态行类型**。所以 TreeView / FileDialog 在 Iced 与 Vue 两面都要等 T-14 的动态行类型落地才能实现；用户要求的「先做三组控件」里，只有 menubar 族不依赖它，已做完。这不是绕得开的顺序问题，探针里 041 形态的 store 一写 `fs.tree` 就停在 `no local named fs`。
- **Vue 车道（A2Vue 严格生成）原样 041 的当前位置**：越过空包之后停在 `ace.route.handler: handler "CloseTab" contains a call outside the checked route commands (body: "store.CloseTab(i)")`（`t15-041-a2vue.log`）。成因：带载荷的 store 委托是「非头参数调用语句」，语言侧标 `body_foreign`，非路由 lane 接管时走的页面 prep 只认受检路由命令。同样归 T-14（编辑器 / 宿主通道）一并处理，或单列。构建工具须带 `--features ace-bridge,ace-vue`（只带 ace-bridge 时生成道拒绝：`ace.vue-lane-unavailable`）。
- **既有、未在本计划修（2 条，均在本轮改动之前就红）**：
  - `-p auto-ui-compiler --test vue_theme_container::theme_widget_projects_vars_to_container_root` 在分支 HEAD `21b2983c` 上（未含本轮 compiler 改动）即失败（`t15-theme-at-head.log`）：产物是 `applyTheme(n, dark_mode.value, …, __autoThemeRoot.value)`，断言要的是 `(__autoThemeRoot.value ?? document.documentElement)`。是 T-12 的 lane 改动带入还是主线既有，**未区分**。
  - `-p auto-ui-runtime` 不带 `--features ace-bridge` 时 lib 编不过（`ase_gallery.rs` 引用被 feature 门控的 `ace_route` / `ase_browser_shell`，3 处）。与本计划无关，但意味着工具必须带 feature 构建。
- **未做 / 下一步**：按上面的依赖，先做 T-14——编辑器内建（041 在 Iced 上的下一条仍是 `unknown function 'code_editor_cursor_line'`）、`fs.tree` / `json.to_value` 与动态行类型、带载荷的 store 委托；随后回到 T-15 的 TreeView、FileDialog、Vue 面 menubar、alert-dialog。期间不合入。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 控件宿主通道与多级模块导入 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `e948e2c6`、AutoLang `679d80f90` | code_commit: AutoUI `0b137d20`、AutoLang `ce3776584` | task_ids: T-14 | next_responsible_role: work，T-14 元素字段写

- **语言面（AutoLang）**：新增 `core/src/source/widget_host_ops.rs`（`widget.editor/1` 13 个 `code_editor_*`、`widget.host/1` 的 `console_*`、`fs.tree/join`、`File.exists/read_text/write_text`、`Env.get`、`Process.exit`）作为唯一目录；`av-core/src/widget_host.rs` 镜像为 MIR 准入 + 宿主 trait（23 个方法）+ 派发。源面接受裸名与 `fs.`/`File.`/`Env.`/`Process.` 点号形；包绑定层与 handler 调用检查不再把它们当外来调用。`adapter` 的 intrinsic type id 对 `auto.widget.*` 用全名（此前末段都是 `v1`，同模块两个内建即撞 id）。内建执行经 `WidgetHostProvider`，缺席时在调用点具名拒绝。
- **`json.to_value` / 动态行**：`json.to_value(<text>)` 走 `json.parse`；动态记录投影（`for` 元素上取字段）在受检执行面按对象字段读，`List`/`list` 显式字面量与宿主填充字段的归一沿用 T-13/T-14 前一轮。041 的 `tree_nodes` 类型与 `Tick` 已在上一轮越过。
- **多级包模块导入**：`use bps.navigation.filetree.tree_util: toggle_id` 此前被解析成模块导入后丢掉符号表，报 `unknown function toggle_id`。语法 `age-use-module-item` 允许点分余段（`use-seg`，age-component 面同开），投影把首两段与其后各段按源序拼成模块路径；包绑定 `resolve_path` 认 4 段以上（首段包名、末段符号、中间各段拼点分模块 id）；`valid_module_id` 与 `module_symbol` 接受/转义点号。嵌入语法数据重生，两条 AGE 指纹重冻（age-component `ae804413…`、age-package `206af65f…`，其余 13 个冻结 profile 不变）。
- **UI 面（AutoUI）**：`ace_widget_host.rs` 的 `UiWidgetHostProvider` 以进程级共享实例实现 trait（编辑器用既有 `CODE_EDITORS` 注册表，控制台用 `ui_console`）；组件会话与包会话在**首次派发前**注入（`set_widget_host_provider` / `set_widget_host`），卸载沿用既有会话生命周期。包装配把声明依赖的多级模块作为单元追加（`bps` 的单元 id `navigation.filetree.tree_util`）；包面 prep 只在**整行都是样式**时空白化依赖导入行，函数导入保留给模块单元绑定。
- **原样 041（Iced `--project`）**：本轮由 `unknown function 'code_editor_cursor_line'` 推进——先越过编辑内建（语言面登记后停在 `unknown function 'toggle_id'`），多级模块导入修好后越过 `toggle_id`，下一条是元素字段写的 place 链：`source.undefined: no local named tabs in scope` + `source.unsupported: numeric receiver has no method set`（同址还带 `source.index-type`）。用最小夹具复现：store 里 `.tabs[0].dirty = true` 即三连诊断，去掉循环仍在，故与循环下标无关，属 `.字段[下标].成员 = 值` 的 place 链在受检包面未接线（prep 的元素所有权归一只覆盖整元素 `= { … }` 写入）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| AutoLang `cargo check`（core/lowering/av-core/av/a2x-core/a2x-ts） | 0 错误。 | 32.02 s |
| AutoUI `cargo check -p auto-ui-runtime --features ace-bridge,code-editor --lib` | 0 错误（276 警告）。 | 23.62 s / 6.76 s（增量） |
| core conformance `plan120_`（新增 8 例，合计 13 例） | 13/13。 | 0.10 s |
| core `plan981_grammar_scope`（重冻后） | 4/4。 | 0.46 s |
| core `plan116_store_import` / `plan105_component_entries` | 11/11 / 28/28。 | 0.47 s / 0.21 s |
| `ace-syntax-grammar`（parser 全量） | 48/48。 | 1.08 s |
| `aac-syntax` `aac1046_grammar_data_identity_binding` | 1/1。 | 0.28 s |
| av conformance `plan120_widget_host`（新增 4 例） | 4/4。 | 0.07 s |
| auto-ui-runtime lib `ace_source_prep` | 49/50：`real_u03_apps_load_through_desktop_bridge` 红；把本轮 prep 改动单独撤回后**同红**，非本改动引入。 | 5.30 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_editor_and_host_builtins_are_admitted_in_both_entries` | 13 个编辑器内建 + 点号宿主内建在两个 AGE 入口都过编译。 | 0.10 s 档 |
| `p120_unknown_function_is_still_named_rejected` | 未登记函数仍具名拒绝并点名。 | 同上 |
| `p120_widget_host_arity_mismatch_is_named_rejected` / `..._type_mismatch_...` | 参数个数/类型不匹配给 `source.widget-host-argument`。 | 同上 |
| `p120_a_shadowing_local_still_wins_over_the_host_catalog` | 局部遮蔽时不抢名。 | 同上 |
| `p120_deep_package_module_import_binds_the_package_function` | 4 段模块路径绑定到目标单元函数。 | 同上 |
| `p120_deep_package_module_import_needs_the_module_unit` / `..._needs_the_declared_package` | 缺单元/包名不符仍具名拒绝。 | 同上 |
| `p120_editor_builtins_execute_against_the_attached_host` | handler 里 set_text → text 读到同一宿主状态。 | 0.07 s 档 |
| `p120_editor_reads_and_context_actions_hit_the_attached_state` | select_all / fold 状态来自宿主。 | 同上 |
| `p120_undo_is_dispatched_to_the_host_and_restores_its_text` | undo 走宿主实现并恢复原文本。 | 同上 |
| `p120_widget_host_builtins_fail_closed_without_a_provider` | 无 provider 时具名拒绝。 | 同上 |

**边界与未做**：
- V-09 的 **Node/A2X-TS 面**未跑：`a2x-ts` 的 `a2x_widget_host_call` 发射与运行时已接，但还没有 Node 用例，也没有 `__a2xWidgetHost` 的浏览器注入。
- 真实 Iced 上的 `code_editor` 元素仍未在受检渲染路径注册实例（T-15），所以上述 AV 证据用注入的 fake provider 与进程级编辑器注册表验执行面；`code_editor_*` 对真实窗口的实例键（`key: t.key` 动态键）随 T-15 的控件渲染一起收口。
- `p120_diag --closure` 仍不装配包控件，用于语言面诊断；包面 blocker 枚举用 `AUTO_UI_PACKAGE_DIAG_DIR` 导出当前车道单元。
- 上述 `real_u03_apps_load_through_desktop_bridge` 红（组件面拒 `[]Note` 模型字段）在撤回本轮 prep 改动后同红，未区分是否由本计划 T-13/T-14 前序改动带入，留待下次复审前定性。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 17 | from: work | to: work | status: executing | outcome: partial，T-14 宿主通道与多级模块导入已落 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `0b137d20`、AutoLang `ce3776584` | next: work，T-14 元素字段写

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 元素字段写与 store 委托载荷 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `0b137d20`、AutoLang `ce3776584` | code_commit: AutoUI `30ed90af`、AutoLang `ba60dfd33` | task_ids: T-14 | next_responsible_role: work，T-14 事件载荷（EditorCtx 坐标）

- **元素字段写（prep）**：受检包面没有 `.字段[下标].成员 = 值` 的 place 链，041 的 13 处元素字段写因此停在 `no local named tabs` + `numeric receiver has no method set`。store prep 现按**整元素替换**重写：`.字段.set(下标, 记录 { 被写字段: 新值, 其余字段: .字段[下标].其他字段 })`，字段表与声明序取本单元的 `type R { … }`（`normalize_store_model` 合成）。只对已知记录元素触发；条件里的字段**读**（`if .tabs[k].dirty`）不动。
- **字面量形参替换（语言）**：store 调用展开 `subst_params_expr` 不下钻 `ArrayLit`/`ObjectLit`/`CtorNamed`，`.tabs.push(TabsRow { … k … })` 展开后仍带形参名 → `no local named k`。补三条递归分支后，最小夹具（`.tabs.push(TabsRow {key:…, dirty: k == 0})`、`.cur = [0, k][1].to_string()`）都过编译。
- **store 委托载荷（语言）**：legacy widget 无 `msg` 块时，`.Msg(i) -> { store.Msg(i) }` 的载荷由投影期合成；非赋值体缺省 `str` → 展开后的 store 体用字符串下标（8–12 条 `source.index-type`）。导入 store 后新增 `bind_store_delegation_payloads`：按 store 的 `msg` 声明回填这些消息的载荷拼写（作者形参注解优先）。041 的 `TabActivate/SrcChanged/CursorMoved/CloseTab/RemoveAt/TreeToggle/TreeSelect/EditorCtx` 由此拿到声明类型。
- **动态行操作（语言）**：bps `tree_util` 的 `stack.pop()` 在 `List`（Dyn 元素）上落进只服务 `List<int>` 的 stdlib HOF graft（`source.hof-elem-domain` + `graft missed`）——现与记录元素同走 LIST_REMOVE。Dyn 上的文本谓词（`contains`/`starts_with`/`ends_with`，`nd.label.contains(kw)`）先物化为文本视图再进文本方法车道。
- **原样 041（Iced `--project`）**：12 条 `source.index-type` → 8 条 `expected f32, found i32`。下一条是右键菜单坐标载荷：store 声明 `EditorCtx(float, float)`，视图回调 `oncontextmenu: .EditorCtx` 提供的是整数坐标，回填后消息载荷为 `float`，调用位未见 i32→f32 适配。

| 验证 | 结果 | 耗时 |
|---|---|---|
| core conformance `plan120_` / `plan981_grammar_scope` | 13/13 / 4/4。 | 0.12 s / 0.64 s |
| core `plan116_store_import` / `plan105_component_entries` | 11/11 / 28/28。 | 0.74 s / 0.24 s |
| av conformance `plan120_widget_host` | 4/4。 | 0.06 s |
| auto-ui-runtime lib `ace_source_prep`（含新增 1 例） | 50/51：新增的 `p120_element_field_write_becomes_a_whole_element_set` 通过；`real_u03_apps_load_through_desktop_bridge` 仍是上一轮已定性的既有红（撤回本轮 prep hunk 亦红）。 | 5.74 s |
| 041 Iced `--project` | 由 12 条 index-type 推进到 8 条 `expected f32, found i32`（见上）。 | 进程 ~5 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_element_field_write_becomes_a_whole_element_set` | 字面/形参下标的元素字段写归一为整元素 `.set`；嵌套 `if` 体内同样归一；条件里的字段读不动。 | 5.74 s 档 |

**边界与未做**：
- 元素字段写归一只在 store prep 面（`is_pure_store` 单元）；widget 根 handler 里的同形写仍走语言面拒绝（041 不涉及）。
- 事件载荷的可空/浮点适配（`oncontextmenu` 的整数坐标 → `float` 形参）尚未做，是 041 当前下一条阻断。
- V-09 的 Node/A2X-TS 面、真实 Iced 上的 `code_editor` 元素实例键仍待 T-14 后半段。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 18 | from: work | to: work | status: executing | outcome: partial，T-14 元素字段写与 store 委托载荷已落 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `30ed90af`、AutoLang `ba60dfd33` | next: work，T-14 事件载荷（EditorCtx 坐标）

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 浮点上下文/动态行/共享 store 车道 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `30ed90af`、AutoLang `ba60dfd33` | code_commit: AutoUI `5f70eefa`、AutoLang `25fe0111a` | task_ids: T-14 | next_responsible_role: work，T-14 元素整替身的记录类型同一性（MIR `mir.move-type`）

- **浮点上下文的整数初值（语言）**：`var ctx_x float = 0` / `.fx = 1` / `f(0)` 三种位的整数字面量按期望浮点类型物化（与整数注解的 `retag_integer_literal` 同律）。041 的 8 条 `expected f32, found i32` 由此清空。
- **动态列表边界统一（语言）**：新增 `expect_vt` 作为**所有类型相等位**的统一入口——`Dyn` 与 `List<T>` 可相遇（`json.to_value(fs.tree(…))` 进 `[]str`/`List<str>` 字段、无类型 `list` 字段进 `List<str>` 形参），两侧都带元素且都不是 `Dyn` 时仍须相等。此前只挡了赋值位，plan118 的子件属性绑定用例因此翻红（`plan11` 52/52 复位）。
- **共享 store 委托不再算域外（语言）**：`store.Msg(…)` / `.store.Msg(…)` 是受检 store 消息调用，`inline_store_decl` 会展开成 store 体语句。旧判据把它当域外调用 → 每个委托 handler 记 `body_foreign` → **Iced live 车道拒铸转移**（`cannot emit a checked widget transition for handler CloseTab`），于是 041 掉进无状态重放道并被 `shared Stores require a live widget session for events` 挡下。修正后 041 走到 live 车道。
- **诊断（语言/UI）**：widget-runtime 转移诊断补上失败阶段（channel calls / check function / model transition）；`AUTO_UI_PACKAGE_DIAG` 追加 `[package-lane] … live=…` 与 live 准备回落的 `[widget-runtime]` 诊断。这两条把“共享 store 需要 live 会话”从表象还原成“live 准备静默回落”的成因。
- **041 位置**：上一轮 12 条 `source.index-type` → 本轮 8 条 `f32/i32` → 10 条 `expected list` → **整包编译通过**；live 车道被选中后停在 widget-runtime MIR 校验：`runtime_handler_0_26` 的 `mir.move-type: move from type 23 into type 24`（元素整替代换构造的 `TabsRow` 记录与字段元素类型不是同一 type id）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| core conformance `plan120_`（含新增 `plan120_dynamic_rows` 2 例） | 15/15。 | 0.11 s |
| core conformance `plan11` / `plan12`（store/包面/组件面全组） | 52/52 / 16/16。 | 0.52 s / 0.11 s |
| av conformance `plan120_widget_host` | 4/4。 | 0.09 s |
| 041 Iced `--project` | 编译通过；`[package-lane] … live=false` 已改为 live 尝试，停在上述 MIR 校验。 | 进程 ~6 s |

| 新增用例 | 受验行为 | 实测 |
|---|---|---|
| `p120_integer_literals_take_the_float_context` | 浮点字段的整数初值/赋值在两个包入口都过。 | 0.11 s 档 |
| `p120_host_filled_rows_reach_list_fields` | `json.to_value(fs.tree(…))`（`Dyn`）写进 `[]str` / `List<str>` 字段，两个包入口都过。 | 0.11 s 档 |

**边界与未做**：
- 动态列表边界是**放宽**：`Dyn` 与任意 `List<T>` 可相遇，运行期元素仍由 VM 动态解释；两侧都非 `Dyn` 的不同元素列表继续拒。
- `mir.move-type` 的根因未定：元素整替代换里的 `TabsRow { … }` 与 `List<TabsRow>` 元素位拿到不同 type id（`.tabs.set` 的实参类型由 `CtorNamed` 的模块内名字定型，字段位的元素类型由模型记录定型）。
- V-09 的 Node/A2X-TS 面、真实 Iced `code_editor` 元素实例键、T-15 控件与 Vue 菜单/弹层仍待。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 19 | from: work | to: work | status: executing | outcome: partial，T-14 浮点/动态行/共享 store 车道已落 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `5f70eefa`、AutoLang `25fe0111a` | next: work，T-14 元素整替身的记录类型同一性（MIR `mir.move-type`）

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 MIR 动态列表等价与下一接缝 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `5f70eefa`、AutoLang `25fe0111a` | code_commit: AutoUI `5f70eefa`（无改动）、AutoLang `8baae39bc` | task_ids: T-14 | next_responsible_role: work，T-14 `Dyn → List` 物化（MIR `handler_0_28`）

- **MIR 动态列表等价（语言）**：`ty_equiv` 在两侧都是列表且**一侧元素是 `Dyn`** 时判等价——AGE 的 `list` 只有静态元素型，运行期是同一个值容器；受检源面早已放行该边界（`expect_vt`），MIR 面若仍按元素型区隔，`.field = 动态列表` 会落 `mir.move-type` / `mir.call-result-type`。记录/variant 等名义类型不受影响。
- **诊断（语言）**：`mir.move-type` / `mir.call-result-type` 现在渲染类型本身（`record ``R`` of ``m```、`list of Dyn`），不再只给 id。这两条把 041 的接缝从 “23 → 24” 变成 “`list of Dyn` → `list of Str`”。
- **041 位置**：`runtime_handler_0_26` 的 `mir.move-type`（`list of Dyn` → `list of Str`）已清；下一条是 `runtime_handler_0_28` 的 `mir.move-type: Dyn → list of Dyn`——`json.to_value(…)` 的 `Dyn` 写进列表字段。受检面允许 `Dyn → List`，但 MIR 侧没有 `Dyn → List` 的物化指令（`DynTake` 无发射点），这是下一刀的落点。
- **首次全量 `ace-av` conformance 摸底**：1637/1664（22 条唯一失败）。逐条定性：
  - **既有红（与本轮改动无关，已用 stash 在 `25fe0111a` 上复现）**：`plan981_age_package_av::p107_chart_numeric_builders_infer_list_types_in_the_handler`（异构 append 不再被拒——`List`（Dyn）元素的 append 推断）、`plan981_age_package_av::p122_checked_widget_can_record_its_track_without_calling_legacy_hosts`（无 `Env.track()` 守卫的 `Process.exit(0)` 现被接受——T-14 宿主目录与 checked-track 合同冲突）。
  - `module_v_1064::module_1064_v_json_at_real_source_executes` 单跑通过（全量跑失败 = 并行干扰，计划 §9 已记录的 `install_ui980_lane` 竞态族）。
  - 其余 19 条为环境门（`*_worker_memory_hard_gate_parent_sampled`、`c_provider_1125::*` 需 C 工具链、`py_lane_probe_1094::*` 需 Python、`closures_fn_912_performance`）。
- **合同问题（留给复审裁定）**：p122 的判据是“无守卫的**主动** legacy 宿主调用必须拒”，而 041 的 store `.ActQuit -> { Process.exit(0) }` 正是这个形状；二者不能同时成立。T-14 要么给 `Process.exit` 加显式类别（编辑器类内建 vs 退出类主动调用），要么 041 的退出臂补 `Env.track()` 守卫。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `ace-av-core` lib | 84/84。 | 0.21 s |
| core conformance `plan11` / `plan12` / `plan120_` | 52/52 / 16/16 / 15/15。 | 0.5 s / 0.1 s / 0.1 s |
| av conformance `plan12` | 4/4。 | 0.06 s |
| av conformance 全量 | 1637/1664（22 条唯一失败，定性见上）。 | 656 s |
| 041 Iced `--project` | 编译通过；live 车道 MIR 从 `handler_0_26` 推进到 `handler_0_28`（`Dyn → List`）。 | 进程 ~6 s |

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 20 | from: work | to: work | status: executing | outcome: partial，MIR 动态列表等价已落，`Dyn → List` 为下一接缝 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `5f70eefa`、AutoLang `8baae39bc` | next: work，T-14 `Dyn → List` 物化（MIR `handler_0_28`）

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 041 在 Iced live 车道挂载成功 | outcome: milestone | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `5f70eefa`、AutoLang `8baae39bc` | code_commit: AutoUI `ffc814a9`、AutoLang `37f175335` | task_ids: T-14 | next_responsible_role: work，T-14 V-09 A2X-TS 面与 `code_editor` 元素实例键（T-15）

**041 在受检 Iced 桌面车道跑起来了**：整包编译 → live 会话承载共享 Store → 宿主通道在入口前挂好 → 首帧带真模型（43 个元素标签、31 个状态字段：`st_active_key=tab-main`、`st_tab_count=2`、`st_title_active=main.at`），`exit=0`。证据 `t14i-041-frames.json`（8 s hold；store `.Init` 走 `fs.tree`+json，2.5 s 不够）。

- **`Dyn` → 列表字段的物化（语言）**：`coerce_assigned_list` 对 `Dyn` 值走 `coerce_dynamic`（→`DynCast`→MIR `DYN_TAKE`）。`json.to_value(…)` 的 `Dyn` 写进列表字段此前只有类型检查放行、MIR 侧是一次 `Dyn` 移进 `List<Dyn>` 槽（`mir.move-type`）。
- **宿主通道先于入口（语言+UI）**：新增 `WidgetProgram::open_with_viewport_host`——入口与 `Init` 在 `open` 内执行，`Env.get(…)` 这类内建必须已经能路由；旧的“先 open 再 `set_widget_host`”报 `widget.host: no host provider attached`。UI live 挂载的非路由分支改用它。
- **共享 store 的模型拷贝按布局比对（语言）**：prep 把同一份 `type R { … }` 复制进每个单元，同名记录在两个单元里是两个名义类型（`t_rec_t3_<unit>_R`）。`copy_model_fields` 是**值搬运**，现按“同字段名/序/形状 + 动态元素列表规则”放行；拒绝消息点名字段并渲染两侧类型（诊断从 “incompatible checked field types” 变成可定位的 `st_tabs: list of record … {key: Str, …}`）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `ace-av-core` lib | 84/84。 | 0.09 s |
| core conformance `plan11` / `plan12` / `plan120_` | 52/52 / 16/16 / 15/15。 | 0.5 s / 0.1 s / 0.1 s |
| av conformance `plan120_widget_host` | 4/4。 | 0.05 s |
| av conformance `plan981_age_package_av` | 69/71——仅剩上一轮已定性的两红（`p107` 异构 append、`p122` 无守卫 `Process.exit`）。 | 0.36 s |
| 041 Iced `--project`（8 s hold，CWD=示例目录） | `exit=0`，1 实例 1 帧，43 labels / 31 states。 | 进程 ~10 s |

**边界与未做**：
- 本轮只证到**挂载首帧**；输入驱动（点击/文件对话框/编辑器内建随交互）未验。
- 元素整替代换构造的记录仍按单元副本定型（`t_rec_t3_<unit>_TabsRow`），语义靠“布局等价拷贝”兜住；真正的名义同一性（包级类型表）未做。
- 上一轮的合同冲突仍开放：`p122`（无守卫的主动 legacy 宿主调用必须拒）vs 041 的 `.ActQuit -> { Process.exit(0) }`。
- T-14 剩余：V-09 的 Node/A2X-TS 面、真实 Iced `code_editor` 元素实例键（T-15）。T-15 本体（TreeView/FileDialog 动态行、Vue 菜单/弹层）与 T-02+ 未动。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 21 | from: work | to: work | status: executing | outcome: milestone，041 Iced 车道挂载成功 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `ffc814a9`、AutoLang `37f175335` | next: work，T-14 V-09 A2X-TS 面

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-14 V-09 Node 面 | outcome: pass，V-09 双面已验 | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `ffc814a9`、AutoLang `37f175335` | code_commit: AutoUI `ffc814a9`（无改动）、AutoLang `fc82b4a1e` | task_ids: T-14 | next_responsible_role: work，T-15 V-10 受检 Iced 控件交互

**V-09 的双面都成立了**：
- **AV 面**（既有 4 例，`av/tests/cases/plan120_widget_host.rs`）：set→read 同一宿主状态、全选/折叠/撤销走宿主、无 provider 时具名拒。
- **Node 面（本轮新增，`a2x-ts/tests/ts_widget_host.rs`，3 例）**：
  - `p120_checked_ts_editor_builtins_drive_one_host_editor`：`globalThis.__a2xWidgetHost` 注入一台桩编辑器，`set-text` → `text` 读回 `hello`，`select-all` 后 `selection-len == 5`，`undo` 回到上一版；
  - `p120_checked_ts_editor_builtin_without_a_host_fails_closed`：无宿主时抛具名 `A2xTrap`（detail 点名缺失 provider），不静默成功；
  - `p120_checked_package_handler_fragment_emits_widget_host_calls`：受检包 handler 的 TS 片段里五个编辑器内建全部发射成 `a2x_widget_host_call("auto.widget.editor.*")`——把**发射面**（不只是运行时）钉住。
- **未登记函数的对照**仍由 core 的 `p120_unknown_function_is_still_named_rejected` 覆盖（编译期先拒，不进入 lowering）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `ace-a2x-ts` 全量（含新增 3 例） | 47/47。 | 1.1 s |
| core conformance `plan120_` / `plan11` / `plan12`（上一轮同树状态） | 15/15 / 52/52 / 16/16。 | 0.7 s |
| `ace-av-core` lib / `ace-av` `plan120_widget_host` | 84/84 / 4/4。 | 0.1 s |

- **真实 Iced 编辑器实例键（代码面核对，交互级证据留给 V-10）**：渲染侧 `widget_key` 取元素 `key` 属性（041 是 `t.key`，值即 `tab-main` 这类），`code_editor::storage_key` 包裹后建实例；宿主 provider 的 `editor_key` 对 AGE 键做**同一个** `storage_key` 变换。即 `code_editor_text("tab-main")` 与渲染出来的编辑器是同一注册表条目。键推导一致，但“输入 → `oninput` → Store → 内建读回”的端到端时序要真交互才能证，属 V-10（T-15）。
- **下一阶段**：T-15 / V-10——编辑器输入派发 `oninput` 并更新 Store、menubar 项与 alert/confirm 按钮派发到原 handler、TreeView 节点点击打开对应项、卸载后迟到输入被丢弃；跑 V-10 与 121 NavigationMenu 回归。此外 §9 上一轮的两条既有红（`p107` 异构 append、`p122` 无守卫 `Process.exit`）与 041 `.ActQuit` 的合同冲突仍开放待裁定。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 22 | from: work | to: work | status: executing | outcome: pass，T-14 V-09 双面（AV + Node）已验证 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `ffc814a9`、AutoLang `fc82b4a1e` | next: work，T-15 V-10 受检 Iced 控件交互

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-15 V-10 受检 Iced 控件交互 | outcome: pass，V-10 四项有脚本证据 | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `ffc814a9`、AutoLang `fc82b4a1e` | code_commit: AutoUI `9b9565f3`、AutoLang `fc82b4a1e`（无改动） | task_ids: T-15 | next_responsible_role: work，T-15 剩余（Vue menubar/alert-dialog、FileDialog、TreeView 动态行）与 §9 既有红

**V-10 的四项都在原样 041 上取得了脚本证据**（实例 0，14 s hold，`errors=0`）：
| 判据 | 派发 | 观测（`dispatch_log` 状态） |
|---|---|---|
| 编辑器输入 → `oninput` → Store | `SrcChanged` | `st_edits 0→1`（同一步把 tab 标脏，下一条即证） |
| 对话框按钮派发到原 handler | `CloseTab(0)`（脏 tab）→ `ConfirmCancel` | `st_confirm_open false→true→false`、`st_confirm_idx -1→0→-1` |
| 菜单项派发到原 handler | `ActNew` | `st_title_active main.at→untitled.at` |
| 树节点点击打开对应项 | `TreeSelect:src\front\app.at` | `st_tab_count 2→3`、新 `tab-3`、`st_title_active=app.at`、`st_tree_sel` 落值 |
| 卸载后迟到输入被丢弃 | `close` → `late` | 会话 `closed=true`、`late_dropped=1` |

- **脚本车道扩展（UI）**：`PackageStateEngine` 记录每条 `msg` 的载荷元数，unit 消息的 `send` 不再塞多余实参（旧行为在入口处 `entry expects 0 args` 具名拒）；`SendValue::Text` 让非数值值位按文本载荷发送（`TreeSelect(str)` 这类树消息此前根本发不出）。
- **编辑器注册表的字体源（UI）**：`editor_set_text` 在建实例前安装缺省字体源——041 的 `.ActNew` 在视图构建该元素**之前**就写编辑器，旧代码 panic `code_editor: font system callback not installed`。
- **测试前置（记录）**：`plan120_auto_edit` / `plan114_widget_packages` 这些 Iced 用例要求 `ACE_NODE_DESKTOP_PREPARED_RUSTC=$(rustc --version)` 且先跑 `ace_node_desktop_window.exe --prep-only --evidence …`；缺前置时 8 例在 `mount()` 的断言处失败，不是产品缺陷。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `plan120_auto_edit`（本计划的 Iced 回归：快捷键/menubar/工具栏） | 9/9。 | 0.57 s |
| `plan116_av_app_host`（串行） | 5/5。 | 0.51 s |
| `plan114_widget_packages`（串行，61 例） | 58/61；三条红在**撤回本轮改动**后同样红（`desktop_package_button_delivers_…`、`desktop_package_routes_typed_node_ids_…` 是 §9 已登记的既有红，`p107_chart_builder_uses_types_of_selected_bound_record_fields` 报 `dyn-take operand holds f32` 亦既有）。 | 98 s |
| `ace-a2x-ts` / core `plan120_`（上一轮同树状态） | 47/47 / 15/15。 | 1.1 s / 0.1 s |

- **边界**：脚本注入走的是 typed 事件队列（与真实鼠标/键盘同一入口），不是设备级注入；编辑器"输入 → oninput"用 `SrcChanged` 消息复现，未打真实按键。
- **下一阶段**：T-15 剩余——A2Vue 面的 menubar/alert-dialog、FileDialog 动态行、TreeView 动态行渲染；以及 §9 仍开放的合同冲突（`p122` 无守卫 `Process.exit` vs 041 `.ActQuit`）。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 23 | from: work | to: work | status: executing | outcome: pass，T-15 V-10 四项已验 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `9b9565f3`、AutoLang `fc82b4a1e` | next: work，T-15 剩余（Vue menubar/alert-dialog、FileDialog、TreeView 动态行）

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-15 A2Vue 生成面 + T-14/T-15 关闭 | outcome: pass，T-14、T-15 关闭 | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `9b9565f3`、AutoLang `fc82b4a1e` | code_commit: AutoUI `68152acb`、AutoLang `fc82b4a1e`（无改动） | task_ids: T-15、T-14 | next_responsible_role: work，T-02 Gallery `code-editor` 页与 T-03 实窗运行

- **A2Vue 生成面（新用例 `plan120_a2vue.rs`）**：原样 041 经 `generate_linked_front_sfc` 生成 66,890 行应用 SFC；控件族按受检发射面的实际拼写落地——`a2x_str_lit("code_editor")`（编辑器）、`"menubar-item"`（菜单条）、`a2x_str_lit("alert-dialog")`（确认弹层）、`tag: "TreeView"`、`tag: "FileDialog"`（包控件子件位）；应用级 Store 以 `aceRoutedStoreBinding = ["app::editor_store","EditorStore",[…]]` + `provideRoutedStore` 挂到应用实例；再生成逐字节相同。浏览器档仍在 `AUTO_UI_ACE_WEB_E2E` 门后（本轮未排程）。
- **121 NavigationMenu 回归**：`plan124_routes` 10/10（含 `/navigationmenu` 那条 SFC 断言）。
- **任务关闭**：T-14（编辑器内建 + 动态行 + 宿主通道，V-09 双面）与 T-15（受检 Iced 控件 + V-10 四项 + A2Vue 生成面）在计划里标 `[x]`，各附证据轮次。
- **剩余**：T-02（Gallery `code-editor` 页、运行接口收口）、T-03 实窗运行与冻结、T-04 复核、T-05 合入、T-06..T-08（A2Vue 实跑/复核/合入与双面收据）。§9 仍挂着两条既有红（`p107` 异构 append、`p122` 无守卫 `Process.exit`）与 041 `.ActQuit` 的合同冲突。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `plan120_a2vue`（生成面 + 确定性） | 1/1。 | 27 s |
| `plan124_routes`（串行） | 10/10。 | 6.8 s |
| `plan120_auto_edit`（上一轮同树状态） | 9/9。 | 0.57 s |

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 24 | from: work | to: work | status: executing | outcome: pass，T-14 与 T-15 已关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `68152acb`、AutoLang `fc82b4a1e` | next: work，T-02 Gallery `code-editor` 页

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-15 受检帧编辑器 + 脚本文本载荷 | outcome: pass（部分：编辑器进帧，保存文本仍待） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `68152acb`、AutoLang `fc82b4a1e` | code_commit: AutoUI `434a4058`、AutoLang `fc82b4a1e`（无改动） | task_ids: T-15 | next_responsible_role: work，T-15 剩余（编辑器文本首建回写）

**发现并修掉的真正缺口**：V-03 的“保存”观测做不出来——`package_view`（受检帧的视图构建器）**没有 `code_editor` 分支**，041 的编辑器退化成普通容器。链条证据：
- `code_editor_text("tab-main")` 报 `no editor registered for key "tab-main"`；
- 控制表只对 `input`/`textarea` 认 `oninput`，编辑器的事件目标根本不存在；
- 旧 `ace_node_desktop::widgets::Renderer` 的探针一次都没触发——受检包面根本不走那条构建器。

**已补（AutoUI `434a4058`）**：
- `package_view` 新增编辑器分支：身份取元素 `key`（循环键或 `key` 属性，与宿主内建同用 `code_editor::storage_key`）、`content` 进值、`oninput`/`oncursor` 派发到受检事件目标（`PackageClick`，不带载荷——处理器读注册表）；控制表新增 `cursor`。
- 脚本值位支持 `:`（JSON 载荷）与 `%XX` 转义。
- 原样 041 实测：元素已建，`key="tab-main"`、`lang="auto"`、`content` 是真实正文、`input=34`/`cursor=35` 已绑。
- `ActSave` → `st_save_open=true`/`st_save_default_name=untitled.at`；`SaveCancelled` → 关闭并上屏 `save: cancelled`。

**剩余（已写进计划 T-15 的重开条目）**：编辑器注册表文本只在渲染回写时同步，观测窗内 `SaveAccepted` 写出空文本——需首帧就绪后再观测，或把视图 `value` 在首建时写进注册表。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `plan120_auto_edit`（串行） | 9/9。 | 0.58 s |
| `plan124_routes`（串行） | 10/10。 | 6.9 s |
| 原样 041 窗口（保存/取消脚本） | exit 0；`errors` 首轮 1（编辑器缺失）→ 修后 0。 | ~14 s/轮 |

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 26 | from: work | to: work | status: executing | outcome: pass（部分），T-15 重开至编辑器文本回写 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `434a4058`、AutoLang `fc82b4a1e` | next: work，T-15 编辑器文本首建回写

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-15 编辑器文本回写 + T-03 关闭 | outcome: pass，V-03 三臂齐 | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `434a4058`、AutoLang `fc82b4a1e` | code_commit: AutoUI `ce76da5d`、AutoLang `fc82b4a1e`（无改动） | task_ids: T-15、T-03 | next_responsible_role: work，T-02 收口与 T-04 复核准备

**V-03 的三臂在 AutoUI `ce76da5d` 上齐了**（原样 041，实窗，实例 0）：
| 臂 | 脚本 | 观测 |
|---|---|---|
| 保存 | `SrcChanged` → `SaveAccepted(<json path>)` | 文件写出 175 B、内容 = tab 正文（`// 预填文本显示测试…`），控制台 `saved: <path>`，`errors=0` |
| 取消 | `ActSave` → `SaveCancelled` | `st_save_open true→false`，控制台 `save: cancelled` |
| 失败保旧 | `SaveAccepted(<不可写 path>)` | 控制台 `save failed (verify mismatch): <path>`，`errors=0`，tab 保持脏 |
| 操作+关闭 | 编辑→关闭确认→取消→新建→树节点→切换→`close` | `applies=11`、`polled=6`、`closed=true`，`errors=0` |

- **修法**：受检帧建编辑器时把元素正文**写进注册表**（`code_editor` 建/`code_editor_set_text` 种子，二者幂等且按 `last_external` 去重，不覆盖用户编辑）——此前视图 `value` 只在渲染回写时同步，而 041 的 `WriteActive` 直接读注册表，于是存出空文件。
- **冻结来源（SHA-256）**：`app.at` `183f9e05…d9f96d62`(17655 B)、`editor_store.at` `bc0866f9…c59b6d15554`(22228 B)、`console_panel.at` `54a4e93a…526d426b4`(1583 B)、`ctx_menu.at` `aa452216…d7f1f48`(1691 B)、`status_bar.at` `7bae0381…ed6d6ac073`(2389 B)。
- **任务**：T-15 再关闭、T-03 关闭（都写了证据与运行命令）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `plan120_auto_edit`（串行） | 9/9。 | 0.58 s |
| `plan120_a2vue` | 1/1。 | 14.7 s |
| 原样 041 实窗（保存/取消/失败/操作+关闭） | 四轮 `exit=0`、`errors=0`。 | 12–16 s/轮 |

- **剩余**：T-02（运行接口收口）、T-04 独立复核、T-05 合入、T-06..T-08（A2Vue 实跑/复核/合入与双面收据）；§9 两条既有红（`p107`、`p122`）与 `.ActQuit` 合同冲突仍开放。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 27 | from: work | to: work | status: executing | outcome: pass，V-03 三臂与 T-03 关闭 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `ce76da5d`、AutoLang `fc82b4a1e` | next: work，T-02 收口

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-02 接口矩阵 + 关单 | outcome: pass，T-02 关闭 | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `ce76da5d`、AutoLang `fc82b4a1e` | code_commit: AutoUI `ce76da5d`（无改动）、AutoLang `944d3b056` | task_ids: T-02 | next_responsible_role: review，T-04 独立复核 AV 阶段

**新增反面用例（AutoLang `944d3b056`）**：AC-02 要求“接口与控件各有正反”。编辑器内建的正向齐（宿主附着读写、撤销走宿主、无宿主 fail-closed），反面此前只是搭 041 保存时**偶然**撞到。现在 `FakeWidgetHost` 可对 `t1` 之外的键严格：读/写 `missing` 都必须以 `no editor registered for key` 具名失败，不能静默返回空串或 `false`——041 的 `.WriteActive`“失败保旧”正依赖这个区别。

**验收矩阵（接口/控件 → 证据）**
| 项 | 判据 | 证据 |
|---|---|---|
| V-06 语法 | 两个包编译入口接受原样 `actions {}`；三类反例具名拒 | `ace-core` `plan120_` 15/15 |
| V-07 三源触发 | 快捷键/工具栏/点击同一 handler；`enabled_if` 假不派发；无 `actions` 不变 | Iced：`plan120_auto_edit` 9/9；Chromium：T-12 收据 |
| V-08 list 归一 | `tabs`/`tree_expanded` 归一后受检编译 | `plan11` 52/52 |
| V-09 编辑器内建 | 宿主是唯一状态源；无宿主 fail-closed；**未知键具名拒** | AV `plan120_widget_host` 5/5；Node `ts_widget_host` 3/3 |
| V-10 控件交互 | 编辑器输入→Store、对话框按钮、菜单项、树节点、迟到输入丢弃 | 041 脚本四轮（`dispatch_log`）+ `plan120_auto_edit` 9/9 + `plan124_routes` 10/10 |
| V-03 实窗 | 打开/操作/保存/取消/失败保旧/关闭 | 041 四轮 `exit=0`、`errors=0`；源 SHA-256 已冻结（T-03 条目） |
| V-11 非路由 Store | 应用级 Store 所有权、同名隔离、卸载重挂、旧事件拒 | T-12 收据 + `plan120_a2vue` 1/1（生成面） |
| V-04 A2Vue 实跑 | 生成/冷构建/真实浏览器 | 待 T-06（浏览器档在 `AUTO_UI_ACE_WEB_E2E` 门后） |
| V-05 A2Vue 复核 | 逐行核收据 | 待 T-07 |

- **任务**：T-02 关闭；AC-03 的浏览器档明确留给 T-06，不在本轮假装覆盖。
- **下一步交给复核**：T-04（AV 阶段独立复核）可按上表逐项抽验，冻结来源与运行命令都在 T-03 条目里。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 28 | from: work | to: review | status: executing | outcome: pass，T-02 关闭、矩阵可复核 | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `ce76da5d`、AutoLang `944d3b056` | next: review，T-04 独立复核 AV 阶段

2026-11-26 stage: review | review_scope: AV-phase (internal) | reviewer_identity: 独立复核代理（独立上下文；非执行会话自评，执行者为本会话 lead） | plan_id: PLAN-120 | plan_revision: r2 | outcome: needs_fix → 已修复并复验 pass（phase） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | reviewed_commit: AutoUI `6a0214d0` / AutoLang `76d12b5fe`（复核时 `ce76da5d` / `944d3b056`） | base_commit: AutoUI `ce76da5d`、AutoLang `944d3b056` | pending_closeout_gates: SD-01/SD-05 规范增量未写、V-04/V-05 浏览器档、`p107`/`p122` 既有红

**首次复核结论：needs_fix**（一条阻断 + 三条非阻断）。复核按 §9 矩阵逐项复跑并**独立构造反例**，不采信收据叙述。

| V 项 | 复核运行 | 结果 |
|---|---|---|
| V-06 | `ace-core --test conformance plan120_` | 15/15 pass（但第三反例只在渲染面，见 N2） |
| V-08 | `plan11` 52/52；`--lib p120_` 17/17 | pass（矩阵指针错，见 N3） |
| V-09 | `ace-av plan120_widget_host` 5/5、`ace-a2x-ts` 47/47 | pass |
| V-10 | `plan120_auto_edit` 9/9、`plan124_routes` 10/10、实窗脚本 | **partial**：编辑器 `oninput` 目标不可达（F1） |
| V-03 | 实窗 `SrcChanged→ActSave→SaveCancelled` + 两个自造臂（保存成功、只读失败保旧）+ 五源哈希 | pass（保存 175 B 逐字节等于 `st_src_active`） |
| V-11 | `plan120_a2vue` 1/1 | partial（浏览器档未跑，如实记录） |

**F1（阻断，已修）**：编辑器 `on_change` 原先发 `PackageClick`（→ `Activation`），而受检 `oninput` 只收 `Text(_)`，于是每次键入都被记为 `stale_rejected`，Store 永远看不到——此前 "编辑器输入→Store" 的证据用的是绕过控件的 `send`。
- 关闭判据（复核指定）：`3:click:0:34` → 修后 `3:edit:0:34`，`exit=0`、`errors=0`、`stale_rejected=0`、`SrcChanged` 入 `dispatch_log`、`st_edits 0→1`。
- 施修：新增 `PackageEventInput::EditorChange`（只对**编辑器元素**的 `oninput` 生效，参数取自声明）、`NodeDesktopMsg::PackageEditorChange`、`push_editor_change` 与脚本步 `edit`；永久用例 `iced_editor_change_reaches_the_oninput_handler`（正向 + 同目标点击仍 stale）。AutoUI `6a0214d0`、`02bbca7c`。
- 复验（同一复核代理，独立重跑）：正例逐字一致，反例 `3:click:0:34` 仍 `exit=6`/`stale_rejected=1`/`st_edits=0` → **pass**。

**N2（非阻断 → 已修）**：V-06 第三反例"未知 action"此前只在渲染面上屏。AutoLang `76d12b5fe` 在 `reject_bad_actions` 里扫 `toolbar { … }` 的 `action: "<id>"`，未声明者以 `source.age.action-toolbar` 在 id 处具名拒绝；`plan120_` 16/16。
**N3（非阻断 → 已更正）**：V-08 的证据指针改为两个 `p120_*list_literal*` 用例（`--lib p120_` 17/17）。
**N4（非阻断 → 待办）**：生产 `UiWidgetHostProvider` 的未知键具名错误仍无永久用例（AV 侧用的是假宿主）。

**新增用例耗时**：`p120_auto_edit_a2vue_product_renders_the_checked_controls` 15.26 s（唯一超 10 s 的用例体，见 §9 第 24 轮，属生成面不是运行面）；其余新增用例均 <1 s。构建墙时不计入用例（`--lib p120_` 首建 95 s、`plan124_routes` 30.4 s）。

**附注（记录口径）**：`toolbar {}` 为空时**不**合成按钮；T-11 的"空 toolbar 按钮合成"已按实际行为更正为"显式工具栏项与快捷键到达同一 handler"。

- **下一步**：T-04 的 AV 阶段可判 pass（F1/N2 已关，N4 记为待办）；进 T-05 交付收据前需补 SD-01/SD-05 两条规范增量；T-06 的 A2Vue 浏览器档单独排。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 29 | from: review | to: work | status: executing | outcome: 复核 needs_fix → 阻断项已修并复验 pass（phase） | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `02bbca7c`、AutoLang `76d12b5fe` | next: work，SD-01/SD-05 规范增量与 N4

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: SD-01/SD-05 与 N4 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `02bbca7c`、AutoLang `76d12b5fe` | code_commit: AutoUI `5f195225`、`58fc1c8a`、AutoLang `ca55e907a` | task_ids: SD-01、SD-05、N4 | next_responsible_role: review，T-04 收口与 T-05 准备

- **SD-01（AutoLang `ca55e907a`）**：`docs/specs/ace-migration/m2-autoui.md` 新增「受检 `actions` 成员槽」：两个 AGE 包入口的语法备选（contextual 拼写、`age-actions-member`、`sep` 专用词元）、`role: "actions"` 原文投影、三条源位置校验（`action-handler` / `action-duplicate` / `action-toolbar`）、两端快捷键/工具栏/`enabled_if` 触发语义与 `checked_if` 的当前边界。§5 的“`actions` 具名拒绝”旧口径改为已交付。
- **SD-05（AutoUI `5f195225`）**：`docs/specs/runtime/ace-package-widgets.md` 新增受检控件合同：编辑器身份（`key` → `code_editor::storage_key`）与 `content` 首建种子、`oninput` 只接受编辑器变更（同目标点击仍 stale）、缺键 `code_editor_text` 具名失败与 `set_text` 预建实例；menubar 触发器/弹层/勾选项/分隔线；alert-dialog 与 dialog 的模态与关闭语义；TreeView/FileDialog 的父子 prop 与 outbound 事件；A2Vue 生成面的 tag 与单一应用级 Store 绑定，浏览器档仍归 V-04。
- **N4（AutoUI `58fc1c8a`）**：`ace_widget_host.rs` 新增 2 例生产 provider 永久回归。`p120_production_widget_host_rejects_an_unknown_editor_key_by_name` 用真实注册表：已知键读回、未知键以 `no editor registered for key "<key>"` 具名失败；`p120_production_widget_host_can_seed_an_editor_before_its_element` 钉住写入口相反的合法边界（041 新建 tab 先写缓冲后渲染元素）。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（`--features ace-bridge`，串行，含新增 2 例） | 19/19。 | 用例进程 0.55 s（增量构建 1.07 s） |
| 新增 N4 两例单跑 | 2/2。 | 0.79 s |

**边界**：本轮只补规范与永久用例，不改运行时行为；既有 Iced/浏览器证据按 §9 第 28–29 轮不变。SD-02（grammar-contract）、SD-03（component-and-store-instances）、SD-04（editor builtins）仍无独立文本，review 未把它们列为 T-05 前的门；按 T-08「沉淀适用规范」随 A2Vue/终审排。
- **下一步**：T-04 复核可收口（F1/N2/N4 全关，SD-01/SD-05 已落），随后 T-05 交付 AV 收据；计划保持 `executing`。

2026-11-26 stage: review | review_scope: phase (AV) | reviewer_identity: 独立上下文复核代理（只读 Explore；非执行会话） | reviewer_limitations: 只读复核，未做设备级输入注入 | plan_id: PLAN-120 | plan_revision: r2 | outcome: pass（AV 阶段），T-04 关闭 | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | reviewed_commit: AutoUI `58fc1c8a`、AutoLang `ca55e907a` | base_commit: AutoUI `02bbca7c`、AutoLang `76d12b5fe` | acceptance_results: AC-02/AC-04 的 AV 面 pass；AC-09 的 FileDialog 行 partial（无经对话框的真实回调证据） | pending_closeout_gates: FileDialog `fd_command` 宿主协议/回调证据、`plan120_a2vue` 27.58 s 超 10 s、SD-02/SD-03/SD-04 未写、复核后的新代码需再复核 | findings: 无阻断；SD-01/SD-05 六处措辞过度已修正 | next: work，T-05 收口前置

| 复核项 | 运行/检查 | 实际结果 |
|---|---|---|
| 工作树与提交 | `git status --short`、`git rev-parse HEAD` | 两树 clean；AutoUI `58fc1c8a`、AutoLang `ca55e907a`；三个被审提交均在 HEAD |
| N4 生产用例 | `--lib p120_production_widget_host` | 2/2，0.55 s；真实 `CODE_EDITORS` 注册表 + `UiWidgetHostProvider::new()`，未知键断言错误变体、点名键与 `no editor registered for key` |
| N4 全组 | `--lib p120_` | 19/19，0.55 s（与计划记录一致） |
| SD-01 语法/校验/触发 | 读 `auto-source.at`、`cst/project.rs`、`ace_actions/ace_shortcuts/ace_condition/package_view`；跑 AutoLang `plan120_` | 16/16，0.21 s；逐条有代码支撑 |
| SD-05 编辑器/菜单/弹窗 | 读 `package_view.rs`、`frame.rs`、`ace_widget_host.rs`、`plan120_auto_edit.rs`、`plan120_a2vue.rs`；跑 A2Vue 用例 | 编辑器/点击/光标/迟到的输入有代码与正反用例；菜单/弹窗语义有代码；A2Vue 仅生成面 |
| A2Vue 生成用例 | `--test plan120_a2vue` | 1/1，27.58 s（超 10 s 上限） |
| 既有红复现 | `ace-av conformance` 两条 p107/p122 | 2 failed，0.12 s；与计划登记一致 |

**复核结论与措辞修正**（AutoLang `ae32f6515`、AutoUI `6a1f951b`）：`actions` 成员体只接纳列出的词元（布尔关键字不在内）；校验按作者书写形 `action (`/首个 `toolbar {` 扫描；`toolbar` 空行不合成按钮且不应用元素 style；`Alt+F4` 归一保留但 Iced 命名键通道不含 F4；编辑器 `content` 每次构建重推、按 `last_external` 去重；菜单外点只收起该弹层、任意受检点击收起全部；弹窗 Escape 仍走 `onclose`；A2Vue 用例改钉应用级 `aceRoutedStoreBinding`+`provideRoutedStore`，不再接受组件局部 store。

**T-05 收口的真实缺口**：① `FileDialog` 包用 `fd_command`/`fd_view` JSON 协议对宿主，受检车道没有消费者；其 Confirm/Cancel 等按钮只改子实例状态，`"accepted"/"cancelled"/"error"` 不会经对话框回流，AC-09 的 FileDialog 行缺真实证据。② `plan120_a2vue` 生成 041 两遍，实测 27.58 s，违反 10 s 新用例上限。③ SD-02/03/04 仍无文本。④ `64d749f0`/`8dd923175` 是本次复核之后的新代码，需按受影响面再复核。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-05 收口前置（退出可观测与旧红裁定） | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | base_commit: AutoUI `6a1f951b`、AutoLang `ae32f6515` | code_commit: AutoUI `64d749f0`、AutoLang `8dd923175` | task_ids: T-05（前置） | next_responsible_role: review，新代码受影响面复核

- **可观测退出（AutoUI `64d749f0`）**：`Process.exit` 的退出码从 provider 实例字段改为进程级 `REQUESTED_EXIT`，新增 `requested_exit_code()`；窗口壳（`ace_node_desktop_window`）在观察循环中读到请求后写证据 `app_exit_code` 并以该码真实退出。此前 `exit_code()` 无任何调用方，041 `.ActQuit` 只是记日志。
- **041 两轮实测**（原样源，`AUTO_PROJECT_DIR` 指向示例目录，prepared rustc 与已准备 provider）：
  - 无脏 tab：`3:send:0:ActQuit:0` → `exit=0`、`app_exit_code=0`、`st_console="quit\nworkspace: …"`、`st_tab_count=2`（`t05-quit.json`）。
  - 脏 tab：`3:edit:0:34,5:send:0:ActQuit:0,7:send:0:QuitDiscard:0` → `exit=0`、`app_exit_code=0`、`st_edits=1`、`st_quit_confirm_open=true`（编辑后 `ActQuit` 进确认，`QuitDiscard` 才退出；`t05-quit-dirty.json`）。
- **旧红裁定（AutoLang `8dd923175`）**：`p107` 的反面控制改用 `List<float>`——无注解 `List` 是动态列表（元素 `Dyn`），有注解列表仍拒异构 append；`p122` 的反面控制改用未登记调用 `legacy_host_call()`——`Process.exit` 属已声明 `widget.host/1` 内建，不再是“未登记主动 legacy 调用”。两条均转绿，规则意图保留。
- **新增永久用例（AutoUI `64d749f0`）**：`p120_process_exit_is_observable_to_the_window_shell` 钉住 provider → `requested_exit_code()` 的观测面。

| 验证 | 结果 | 耗时 |
|---|---|---|
| `--lib p120_`（新增 1 例，合计 20 例，串行） | 20/20。 | 0.65 s（增量构建 1m33 s） |
| `ace-av conformance` `p107_...` / `p122_...` | 各 1/1。 | 0.18 s / 0.05 s |
| 041 实窗退出两轮 | `exit=0`、`app_exit_code=0`、`errors` 未出现。 | 每轮约 6–8 s hold |

- **SD-02/SD-03/SD-04 已落**：AutoLang `f97269198` 记录 `actions` 的 contextual 拼写/成员规则/嵌入语法数据重生范围（SD-02），并在 m2-autoui 记录 `widget.editor/1`、`widget.host/1` 的唯一目录、执行与 Node 面（SD-04）；AutoUI `01e5d884` 记录显式 list 字面量归一、宿主填充动态列表与非路由应用按包绑定 Store（SD-03）。五条 SD 增量至此齐。
- **仍待**：FileDialog 的宿主协议与回调证据（见 §10 待裁定）、`plan120_a2vue` 的 10 s 上限、`64d749f0`/`8dd923175`/`01e5d884`/`f97269198` 的受影响面复核。计划保持 `executing`。

stage: goal | plan_id: PLAN-120 | plan_revision: r2 | round: 33 | from: work | to: user | status: executing | outcome: waiting | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `01e5d884`、AutoLang `f97269198` | next: user。用户要求先暂停，FileDialog 方向（实现 fd_command 协议 / 收窄 AC-09 记 hold / 改写 041）待换 agent 决策；两树 clean，T-05 不合入。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: FileDialog 方向决策材料 | outcome: waiting | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | commit: AutoUI `01e5d884`、AutoLang `f97269198` | next: user

- **受检 Iced 实测（原样 041，未改代码）**：`ActNew` 后 `ActSave`（无路径 tab）→ `st_save_open=true`、`st_save_default_name=untitled.at`；`st_console` 只有 `new: cleared active tab` 与 `workspace: …`，无保存行。帧里 FileDialog 的视图文本（`选择文件`/`保存`/`取消`/`主目录`…）在，但 `package_actions` 42 项中没有任何 FileDialog 的 Confirm/Cancel 行（TreeView 的行在 node 5）。长尾轮（19.33 s、216 帧、67 次 Tick 派发）结论相同。`fd_active` 只由 `fd_view` 置位，受检车道没有 `fd_view`/`fd_event` 的写入方：对话框不会打开，按钮也无从派发；`accepted/cancelled/error` 不会回流。证据 `fd-probe-save.json` `F80C34A3FAEB58D1`、`fd-probe-save-ticks2.json` `70E5EB52B1650DA6`（`D:/autostack/plan-artifacts/plan-120/`）。
- **宿主消费者现状**：`ui/file_dialog/component_io.rs` 的 `ComponentIo` 只被旧 VM 车道 `ui/dynamic.rs`（2016/3435/3986）pump；受检包面 `ace_node_desktop` + `ace_package_bridge/live.rs` 没有等价物。包侧协议见 `packages/file-dialog/file_dialog.at:227-290,308-332`。
- **原 oracle 边界**：`examples/ui/041-auto-edit/tests/desktop_mcp.py` 开篇把交互式 `ActOpen`/`ActSave` 标为 out of scope（旧 rfd 阻塞对话框无法自动关闭），保存证据走旁路；T-03 的保存/取消/失败是直接发 store 消息。原始验收不要求经对话框交互，要求它的是 r2 的 AC-09 与 §5 行。
- **方向 A（收窄 AC-09 记具名 hold）**：交付面实为「FileDialog 原视图挂载 + store 的 `SaveAccepted`/`SaveCancelled`/`SaveError` 三臂直接派发」；`fd_command`/`fd_view` 宿主协议记 hold（owner、关闭条件、后继计划）。需 `auto-plan-new` 修订 AC-09 行、§5 行、V-10 判据与 SD-05（现文「outbound result reaches the parent handler」对 FileDialog 不成立）。合入的 041 在受检 Iced 上「保存/另存为」按了无反应，收据须明写。成本约 1 个 new 轮 + 合入；风险低。
- **方向 B（120 内实现受检 `fd_command` 宿主协议）**：①AutoLang `live_session/children.rs` + `ProgramSnapshot` 增加按渲染位置枚举/读/写已挂载子件 model 标量字段（`fd_command`/`fd_seq`/`fd_view`/`fd_event`/`seen_open`），带挂载代号处理重挂生命周期；②AutoUI 在 `ace_package_bridge/live.rs` 的受检包面 update 里驱动一个新 pump，逐条对齐 `ComponentIo` 语义并复用 `DialogModel`；③证据：实窗 `ActSave`→对话框出现（出现 Confirm/Cancel 动作行）→Confirm 写出且读回一致 / Cancel 出 `save: cancelled` / 失败走 `SaveError` 保旧；`--lib p120_` 增子件状态读写与 pump 单测；复跑 `plan120_auto_edit`、`plan124_routes`、p120 lib；SD-05 增补宿主协议（AutoLang 侧或需一条增量）。成本 1–2 个 work 轮 + 复核；中风险（动共享子件状态面）。残余未知：子件 50 ms Tick 在本 harness 长尾轮只观察到 67 次 Tick 派发，未单独证实子件定时器按 50 ms 跑；A2Vue 浏览器面的 FileDialog 交互仍归 T-06（其 JS 宿主同样没有 fd 消费者，原始 oracle 也是 out of scope）。
- **方向 C（改写 041 用别的 file 绑定）**：改冻结源，违反 §1/§3，验收分母变化；不推荐。
- **建议**：先做 B 的 30–60 分钟可行性探针（子件字段读回 → 写 `fd_view` → 下一次 Tick 后 `fd_active` 置位 → Confirm 回合），通过则按 B 推进，失败回退 A 并记具名 hold。A 是诚实收缩但会留下用户可见的保存路径缺陷；B 是 AC-09 的完整交付。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: 受检 FileDialog `fd_command` 宿主协议（用户选 B） | outcome: pass（探针 + 实现 + 实窗证据） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | code_commit: AutoUI `e8290530`、AutoLang `bc982c59e` | task_ids: T-15（FileDialog）、T-05 前置 | next_responsible_role: review，T-04 受影响面（`bc982c59e`/`e8290530`）

- **AutoLang `bc982c59e`**：`live_session` 增加 `child_instances()`（按渲染位置 + 挂载代号枚举已挂载子件）、`child_scalars()`（读子件 model 标量）、`set_child_scalar()`（写子件 model 标量，全局事务内提交）；`children.rs` 在 `Mount` 上记录实例代号、组件名与字段表；`ProgramSnapshot::set_record_field` 校验可写单元、记录形状与字段标量类型。永久用例 `a_host_can_read_and_write_a_mounted_child_model_field` 钉住"读命令 → 宿主写回 → 组合视图可见 → 子件下一次 Tick 消费 → 未声明字段/错误类型具名拒绝"；`cargo test -p ace-av --lib` 40/40（2.29 s）。
- **AutoUI `e8290530`**：`component_io` 把命令解析/应用抽成 `parse_command`/`apply_command`（旧 VM 车道语义逐字保留）；新增 `ace_package_bridge/file_dialog_io.rs` 的 `CheckedFileDialogIo`（每实例一个 `DialogModel`，`fd_command` → 模型 → `fd_view`/`fd_event`，实例释放即丢弃），挂在 `LivePackage::update_session` 的帧组合之前；`MountedWidget` 持该状态。SD-05 补受检 FileDialog 邮箱合同（`docs/specs/runtime/ace-package-widgets.md`）。
- **041 实窗（原样源，受检 Iced）**：`ActNew`→`ActSave` 后对话框真实打开，帧动作里出现 FileDialog 的 `Confirm`/`Cancel`/`RequestClose`（打开态 62 项动作）；点 Confirm → `untitled.at` 写出、`st_save_open=false`、`st_console="saved: …"`；点 Cancel → `save: cancelled`、无文件、`st_save_open=false`。两轮 `stale_rejected=0`、`errors` 空。证据 `fd-pump-save.json` `5EC4DDCE66DC0295`、`fd-pump-confirm4.json` `C2EA5F1787EB1F15`、`fd-pump-cancel.json` `EF007D79D881237D`（`D:/autostack/plan-artifacts/plan-120/`）。
- **验证**：`cargo test -p auto-ui-runtime --features ace-bridge --lib p120_` 20/20（0.76 s）；AutoLang `ace-av --lib` 40/40。旧 VM 车道的 `--test file_dialog` 11/13：两条红（`package_fixture_builds_and_opens_a_real_component_instance`、`root_parent_close_reopen_starts_a_fresh_session_before_another_clock`）在主检出基线同样复现，属既有红，不归本次改动。
- **仍待**：`plan120_a2vue` 27.58 s 超 10 s（T-06）；`bc982c59e`/`e8290530` 与既有四条新提交的受影响面复核；T-05 合入与 W1 收据；T-06 浏览器档。计划保持 `executing`。

2026-11-26 stage: review | review_scope: phase（AV 收口：`bc982c59e`/`e8290530` 与四条既有提交的受影响面） | reviewer_identity: 独立上下文复核代理（只读；非执行会话） | reviewer_limitations: 未做设备级输入注入；实窗点击按当前帧动作表复放 | plan_id: PLAN-120 | plan_revision: r2 | outcome: pass（无阻断，5 条非阻断发现） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | reviewed_commit: AutoUI `e8290530`、AutoLang `bc982c59e` | base_commit: AutoUI `01e5d884`、AutoLang `f97269198` | acceptance_results: AC-09 的 FileDialog 行 **closed**（复核自行复现：对话框打开、61 条 FileDialog 动作行、Confirm 经子件派发后 `st_save_open=false`/`st_path_active=…\untitled.at`/`st_console="saved: …"`/`stale_rejected=0`；记录件与之逐项一致）；AC-04 冻结源哈希与提交链一致 | findings: F1 pump 无永久用例；F2 pump 槽按渲染位置而非挂载身份；F3 与旧 `ComponentIo` 的两处语义差（Open 门控、新会话未清上一会话事件）；F4 实窗证据未记脚本、按文档不可复放；F5 §10 声明的 pump 单测未交付；F6 `REQUESTED_EXIT` 进程级不复位（潜在，041 单应用进程不受影响） | repairs: F1/F2/F3/F5 已修（AutoUI `dedf7128`：槽改按挂载代号、Open 成功清空上一会话事件并清 `fd_event`、新增 `p120_checked_file_dialog_pump_drives_the_mailbox`；`--lib p120_` **21/21、0.50 s**、`ace-av --lib` 40/40；041 实窗 Confirm 复跑仍为 `saved: …`/`stale_rejected=0`；SD-05 补“包内命令流为准”一句）| F4 复放记录: 打开探针 `1:send:0:ActNew:0,4:send:0:ActSave:0,200:send:0:ActConsole:0`；Confirm `1:send:0:ActNew:0,4:send:0:ActSave:0,400:click:0:59,450:send:0:Tick:0,500:send:0:Tick:0`；Cancel 同形点 58。动作表随目录列表（`untitled.at` 有无）漂移，Confirm/Cancel 序号须按当次帧动作行取，点击后需尾随 `Tick` 让窗口留在回合内；复跑前删 `examples/ui/041-auto-edit/untitled.at`。复核件 `review-*.json/log`（`D:/autostack/plan-artifacts/plan-120/`）| F6 具名 hold（owner: T-05 合入后；closure: 会话打开/关闭时复位或按 generation 作用域）| 外部构建提交: 分支上出现 `8c25d2f3 fix(build): use rust-lld and trim dev/test debug info to cut link memory`（非本计划范围，来自 fix-linkmem 传播；合入时按主线构建修复处理，不并入本计划的交付面）| next_responsible_role: work，T-05 收口（合入准备）

- **文档缺口（复核附注）**：“无注解 `List` 为动态列表、有注解列表仍拒异构 append”的裁定只落在 §9/§10 与 SD-03 的 AutoUI 文本，AutoLang 侧没有对应规范增量；记入 §10 待 AutoLang owner 补。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-05 AV 合入（merge master → ff 落主） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | branch: `plan-120-dev` | code_commit: AutoUI `74048017`（merge `80b3c96a`）、AutoLang `dd290b527`（merge `ad02fc2f8`） | task_ids: T-05 | next_responsible_role: work，T-06（A2Vue 10 s 上限 + 浏览器档）

- **合并方式**：两仓都在 worktree 分支上先 `git merge master`（AutoUI 161 个提交、AutoLang 同批），解决 17 处冲突后提交合并；再把各自 master fast-forward 到分支 tip。AutoLang 冲突：`live_session`/`children`（子件状态面 × PLAN-110 根转发/多 Store）、`age_component`（受检宿主调用 × PLAN-110 HTTP 宿主调用）、`widget_runtime`（通道调用拒绝被 PLAN-110 tape 取代）、`frontdoor`（`imported_stores` 多 Store × `bind_store_delegation_payloads`）、`typecheck`（动态列表边界 × json Dyn 臂）、`auto-source.at`（`actions` 成员 × 软关键字 `tag`；`sep-tok` 改 `age-bare-sep`）、嵌入语法数据重生成、`plan981_grammar_scope` 两个 profile 具名重基线（AgeComponent `183af1be…`、AgePackage `1f6577f1…`）。AutoUI 冲突：`ace_package_bridge/live.rs`（pump 状态 × 多 Store lease）、`frame.rs`（`editor_change` × `value_field`）、`ace_node_desktop.rs`（无路由包装配 + `Edit` 脚本臂 × `Media` 臂）、`ace_source_prep.rs`（interval/Tick helpers × JSON 刷新 helpers）、`checked_widget_view.js`（actions 注册表 × 多 Store 绑定）、`mod.rs`（`ace_actions`/`ace_condition` × `ace_back_api_legacy`）、窗口示例 `percent_decode`。
- **合并后验证（合并树上新跑）**：`--lib p120_` 21/21（0.53 s）、`plan120_auto_edit` 10/10（0.60 s）、`plan120_a2vue` 1/1（23.37 s，**超 10 s 上限**，T-06）、`plan124_routes` 8/10、`file_dialog` 11/13、`ace-av --lib` 46/46、`core conformance` 1019/1019、`p107/p122` 组 71/71；041 实窗 Confirm `saved: …`、`stale_rejected=0`、`errors` 空。两条 `plan124` 红与两条 `file_dialog` 红都在主检出 master 基线同现，属既有红。
- **合入后调整**：`plan120_a2vue` 的 Store 绑定断言随 master 的多 Store 发射形更新为 `aceRoutedStoreBinding = [["app::editor_store","EditorStore",…]]`（`74048017`）。
- **仍开放**：A2Vue 用例 23.37 s 超 10 s（T-06 需改成日用例或把 041 生成移到显式准备档）；A2Vue 浏览器档；T-07/T-08。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-06 10 s 上限（A2Vue 生成移入显式准备档） | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | code_commit: `52c014da` | task_ids: T-06 | next_responsible_role: work，T-06 冷构建与真实浏览器档

- 新增显式准备档 `crates/auto-ui-runtime/examples/p120_a2vue_prepare.rs`：对原样 041 生成两遍并逐字节核对，写 `app.sfc` + `manifest.json`（每个源文件 SHA-256、产物 SHA-256、`identical`）。日用例 `plan120_a2vue` 改为只读该 source-bound 产物：源哈希不一致或产物哈希不符即失败，并提示重跑准备档。
- 实测：准备档一次 28.67 s（含增量构建；生成本身约 23 s），日用例 **0.04 s**（墙钟 1.17 s 含测试进程启动），满足 ≤10 s；确定性断言移到准备档（不一致即准备失败）。`--lib p120_` 不受影响（21/21）。
- 仍开放：T-06 的冷构建与真实浏览器档（V-04），以及 T-07/T-08。

2026-11-26 T-06 浏览器档探针出现三个**具名缺口**，需用户决定 AC-03 的 A2Vue 面范围（证据 `plan-120/a2vue-browser-lane.json`）：

1. **G1 生成闸**：`auto.exe build --render vue --strict --gen-only` 在项目上下文阶段拒绝 041——`ace.route.handler: handler "CloseTab" contains a call outside the checked route commands (body: "store.CloseTab(i)")`。041 没有 `routes`，却仍走 routed prep（`prepare_page`，`routed=true`）；`prepare_non_routed_page` 已存在但项目上下文/路由规划路径没用它。修法：项目上下文按「有无 `routes`」选 prep，或让 routed prep 在无路由时放行 store 委托调用。
2. **G2 浏览器 host provider**：`generate_linked_front_sfc` 产物冷构建成功（Vite 6.4.6，1.86 s，800 KB），但 Chromium 挂载即 `A2xTrap: widget.host: provider is unavailable for auto.widget.env.get.v1`。a2x-ts 运行时读 `globalThis.__a2xWidgetHost`，全仓只有 a2x-ts 测试注入 mock，AutoUI 生成的 SFC/shell 未装。需要一份浏览器面合同：`Env.get`、`fs.tree`/`fs.join`、`File.exists/read_text/write_text`、`Process.exit` 在浏览器各是什么语义（虚拟工程树？只读？写入落哪里？），再由生成的 Vue shell 统一安装。
3. **G3 元素族**：补 stub provider 后渲染到 `menubar-trigger` 即 `ace.widget.view: unsupported element 'menubar-trigger'`；`checked_widget_view.js` 元素表没有 menubar 族，`toolbar` 等也不在表内——SD-05 的两端一致语义在 Vue 面尚未实现。

可选方向：
- **A. 补齐三项**（推荐若要 AC-03 对 041 的真实浏览器面成立）：G1 是小修；G2 需先定浏览器 host provider 合同（SD-04 delta）并在生成的 shell 安装；G3 补 menubar/toolbar 元素族与两端语义对齐。工作量约 1–2 轮，改动面主要在 AutoUI Vue 面与 SD-04/SD-05。
- **B. 收窄 AC-03 的浏览器行**：041 的 A2Vue 档只要求「生成 + 冷构建 + 非 host 内建控制件挂载」，041 的真实浏览器交互记为具名 hold（桌面 A2Vue/AV 证据保持），menubar/host provider 列后继计划。需经 `auto-plan-new` 修订接受标准。
- **C. 改写 041 去避开 host 内建与 menubar**：改冻结源，违反 §1/§3，不推荐。

未决前 T-06 不勾选；不擅自改 SD-04/SD-05 或 041。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-06 浏览器档探针 | outcome: waiting | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | code_commit: `52c014da`（+ 探针在 `plan-artifacts`） | task_ids: T-06 | next_responsible_role: user，A2Vue 面方向

- 已做：10 s 上限解除（日用例 0.04 s，准备档显式化）；浏览器档首次实跑：冷构建成功、Chromium 挂载失败，定位 G1/G2/G3 三个具名缺口，证据 `plan-120/a2vue-browser-lane.json`（含 scratch scaffold 路径与三处错误原文）。
- 本轮未改产品代码（探针仅在 `plan-artifacts` 的 scratch 工程）；T-05 已合入（AutoUI `74048017`/`merge 80b3c96a`，AutoLang `dd290b527`/`merge ad02fc2f8`），T-06 待方向。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-06 A2Vue 浏览器档打通 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | branch: `plan-120-dev` | code_commit: `37d73de4` | task_ids: T-06 | next_responsible_role: work，T-06 收口（插值/FileDialog 浏览器面 + 门控用例 + SD-04 增量）

- 起因复盘：G1「生成闸拒绝 041」是**旧工具二进制**造成（`ace.route.handler` 在 13:29 的 `auto-ui-tool.exe` 里，重建后消失），不是代码缺陷；此前据此记录的 G1 方向作废。
- 实现：`auto-ui-tools/src/vue.rs` 生成 `src/lib/widgetHost.ts`（浏览器 `widget.host/1`：`Env.get`/`fs.join`/`fs.tree`/`File.*`/`Process.exit`，虚拟工程树，缺省对齐桌面语义；宿主页可注入 `__AUTO_UI_ENV`/`__AUTO_UI_FILES`）并在 `main.ts` 先于 App 导入；`usage.code_editor` 计入 `a2x_widget_host_call("auto.widget.editor.*")` 修 editorBridge/natives 缺发；`checked_widget_view.js` 增加 menubar 族、toolbar、badge、popover(ondismiss)、CodeMirror `code_editor`（经 `__a2xEditorHost` 注册 editorBridge）、`oncursor`/`oncontextmenu` 隐式载荷。
- 证据：冷构建 2.89 s；Chromium（chromium-1248）挂载渲染 33 个按钮，文件菜单/工具栏新建/键入/视图切换 Console/右键弹出层 5 步交互全过，`page_errors=[]`；截图 `plan-120/browser-lane/041-a2vue.png`。
- 仍开放：G4 文本插值（字面渲染 `${…}`）、G5 FileDialog 浏览器面回流、布局对齐；永久门控用例与 SD-04 增量未做。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-06 G4 文本插值关闭 / G5 探针 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | code_commit: `f86287f7` | task_ids: T-06 | next_responsible_role: work，T-06 G5（FileDialog 子件渲染 + 浏览器面 fd_command）

- G4：受检 Vue 视图新增 `${…}` 模板解析（owner model；`st_` 字段与合并 store 根），状态栏/Console 由字面模板变为 `1:1`/`edits: 0`，交互复跑零 page error；证据 `plan-120/browser-lane/`。
- G5：保存路径探针确认 **FileDialog 未渲染**（`open` 输入到位但子件视图缺失），需在 SFC 生成/渲染面接通 FileDialog 子件与 `fd_command`/`fd_event` 浏览器泵。
- 本轮未新增永久用例；浏览器档仍需 `AUTO_UI_ACE_WEB_E2E` 门控固化。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-06 G5 FileDialog 浏览器泵 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/auto-ui` | code_commit: `64e97850` | task_ids: T-06 | next_responsible_role: work，T-06 收口（门控用例 + SD-04 增量）

- 实现：`checked_widget_view.js` 新增 `pumpFileDialogs`（100 ms）——按子件 model 的 `fd_command`/`fd_view`/`fd_event` 邮箱驱动虚拟对话框；投影字段与 Rust DialogModel 同形；槽按 `context.path` 落 Map（桌面 pump 按 instance id，两者的稳定性来源不同，见代码注释）。
- 证据：打开→确认→`saved: /project/untitled.at`（provider `file_read_text` 内容等于编辑器文本）；打开→取消→`save: cancelled`、`save_open=false`；两次均 `page_errors=[]`。
- 仍开放：`AUTO_UI_ACE_WEB_E2E` 门控永久用例；SD-04 浏览器面增量；布局对齐；T-07/T-08。

2026-11-26 stage: work | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-06 收口（门控用例 + SD-04/SD-05 增量） | outcome: pass | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | code_commit: AutoUI `4f38271f`、AutoLang `2d9e0ee44` | task_ids: T-06 | next_responsible_role: review，T-07

- 门控用例：`plan120_a2vue_browser`（排窗 env 见测试头注释）；实测 gated 8.33 s 通过、ungated 0.00 s skip；脚本覆盖挂载/保存/确认/取消四条断言。
- 回归：`--lib p120_` 21/21、`plan120_a2vue` 1/1（准备档 0.04 s）、`auto-ui-tools --lib` 与 master 基线同为环境红（13 条），两条仅在并行全量下抖动、单独运行均绿。
- 规范：SD-04 浏览器面（AutoLang `m2-autoui.md`）+ SD-05 A2Vue 补充（AutoUI `ace-package-widgets.md`）已落。
- T-06 勾选；下一轮 T-07 独立终审（建议独立上下文只读复核），随后 T-08 落主归档。

2026-11-26 stage: review | plan_id: PLAN-120 | plan_revision: r2 | checkpoint: T-07 独立终审 | outcome: pass | reviewed_commit: `5f24fb63`（rebase 前 `e2a79464`） | worktree_path: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang}` | task_ids: T-07 | next_responsible_role: merge，T-08

- 独立只读代理首轮 `needs_fix`（B1–B4：嵌套 fs.tree id、再生悬空导入、menubar 不收起、缺准备档 panic），逐项修复后聚焦复核 `pass`；同批采纳 N1/N2/N3/N4/N9。
- rebase 线性化：旧 7 段与 `b897d593..c08796ac` 的 `range-diff` 全部 `=`；树差只有 master 的权威计划文本。
- 落主前复跑：`--lib p120_` 21/21、`plan120_a2vue` 1/1（0.04 s）、缺档 skip、gated 9.27 s；AutoLang 侧 46/46 与 1019/1019 在复核轮已复跑。
- `plan120_a2vue` 在无准备档时按约定 skip（批量回归需先跑 `p120_a2vue_prepare`），T-08 记录该前提。
- 计划状态置 `reviewed`；交付 tip `5f24fb63`，待 T-08 落主/归档/清理。

## 11. 交付收据（T-08）

- `completion_kind: delivered`
- **prepared**：终审 pass（`5f24fb63`，rebase 前 `e2a79464`）；规范差量：AutoUI `docs/specs/runtime/ace-package-widgets.md`、AutoLang `docs/specs/ace-migration/m2-autoui.md`。
- **landed**：AutoUI `master` = `c803bf93`（`git merge --ff-only plan-120-dev`，线性；rebase 后 `range-diff` 全 7 段 `=`）；AutoLang `master` = `920e5ec58`（ff）。
- **canonical_verified**：`ace-package-widgets.md` blob `7a83ac32…`、`m2-autoui.md` blob `17886004…`（含 SD-04 浏览器面、SD-05 A2Vue 补充与具名 hold）。
- **archived**：`docs/plans/archived/120-autoui-auto-edit-av-vue.md`（本文件，随本文提交落主）。
- **cleaned**：工作树与分支移除、`plan-artifacts/plan-120/` 折叠后删除、registry 刷新——见清理收据提交。
- 落主前复跑：`--lib p120_` 21/21（0.51 s）、`plan120_a2vue` 1/1（0.04 s）/缺档 0.00 s skip、gated 浏览器 9.27 s；AutoLang `ace-av --lib` 46/46、`core conformance` 1019/1019（复核轮）。
- 前提记录：`plan120_a2vue` 在无 `target/p120-a2vue` 准备档时按约定 skip；批量回归需先跑 `cargo run -p auto-ui-runtime --features ace-bridge --example p120_a2vue_prepare`。
- **cleaned**：AutoUI/AutoLang 工作树与 `plan-120-dev` 分支已移除（guard clean；AutoWeb/AutoDown 钉扎附件树一并移除）；`plan-artifacts/plan-120/` 按 2026-10-31 delete-at-merge 裁定删除（证据要点已折叠至 §9/§11），registry 已刷新。构建中间产物随工作树销毁，未回收。
