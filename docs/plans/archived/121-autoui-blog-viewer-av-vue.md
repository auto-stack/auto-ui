---
plan_id: PLAN-121
status: archived
completion_kind: delivered
feature_name: U06 Blog Viewer 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-25
plan_revision: 3
current_step: 15
total_steps: 15
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978]
supersedes_spec_components: [docs/specs/runtime/ace-route-page-loading.md, docs/specs/runtime/component-and-store-instances.md, docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-121 U06 Blog Viewer 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [108](108-autoui-u06-complex-interactive-apps-av-vue.md) 的 U06 原矩阵承接本页所列行。 [原分母与交付映射](../README.md)。

2026-11-25 r2 增加上游受检路由 Store 阶段。保留 021 和 NavigationMenu 的冻结来源、原验收与既有工作记录。

2026-11-25 r3 增加 AGE 受检可选记录阶段，修复原样 021 暴露的字段读取、写入和检查缺口。现有 Iced 和 A2Vue 接线任务使用这项语言能力。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。关联 Widgets 为 [navigationmenu](../../../../auto-os/widgets-gallery/src/front/pages/navigationmenu.at)。

| 原项目 | 原验收重点 |
|---|---|
| [021-blog-viewer](../../../examples/ui/021-blog-viewer/pac.at) | 内容载入、路由切换、嵌入视图与焦点恢复 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。按原项目冻结内容服务、路由与返回焦点。独立验证 navigationmenu 页面，保其原键盘及生命周期。

新增阶段在 121 的同组工作树修改上游。AutoLang 负责 AGE 同包 Store 绑定与受检描述，以及实际需要变更的 AV 会话接口。AutoUI 负责应用源码装配、路由挂载和两个目标的 Store 所有权接线。项目用既有 `store` 声明定义状态与消息，应用实例持有运行态，路由页按受检绑定访问它。

## 3. 技术与实现入口

目标入口为 src/front/blog_store.at、routes、pages 与 src/back/api.at。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-121/{auto-ui,auto-lang}，每仓单一 plan-121-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

2026-11-25 用户要求完成 PLAN-121，授权现有合同内的执行、复审、有限修复和合入。执行基面和依赖身份见 §9。已交 [PLAN-124](124-autoui-u03-routes-and-outlet.md) 是路由挂载、参数及会话的相邻证据。021 与导航菜单的原页交互、焦点及关闭仍按本计划逐端验收。

使用的服务/路由等能力可独立准备；navigationmenu 页面按实际事件和焦点接口交付。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

2026-11-25 用户批准在 PLAN-121 内增加上游修改阶段，接通 A2Vue 和 Iced 的受检路由 Store。已有执行、复审及交付授权沿用。起点为 AutoUI `ada56780ee181bab277633e4e0ca72c47552fcb3`、AutoLang `cc0d31bdf1463e7e5587fcc117de8fec51f7749c`。两仓已包含 [PLAN-116 交付](116-autoui-media-players-av-vue.md#9-复审记录)。原样 021 双端失败、显式模块名对照和最小跨单元正例见 §9。现有合同依据 [路由页装载](../../specs/runtime/ace-route-page-loading.md)、[组件与 Store 实例](../../specs/runtime/component-and-store-instances.md) 及 [AutoLang 同包 Store](../../../../auto-lang/docs/specs/ace-migration/m2-autoui.md#同包跨单元-storeplan-1112)。

2026-11-25 用户要求在 121 内增加阶段修复可选记录与相关上游缺口。沿用同组工作树。r3 起点为 AutoUI `0aca194b0c70570547e6dbd797ef33865491a27b`、AutoLang `f0fcbbcb554419ff93c90ce1065b7bc6e2be16cf`。现有 `Option<T>` 类型、分支投影和资源约束见 [集合与变体前端规范](../../../../auto-lang/docs/specs/auto-ac/source-collections-variants.md) 和 [AGE 运行语义](../../../../auto-lang/docs/specs/ace-migration/m2-autoui.md)。原始读写反例、声明初始化正例和 A2Vue 重放拒绝已绑定于 §9。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 上游阶段 · 应用级 Store 与受检路由

| 规则 | 实际路径与拟接缝 | 关闭条件 |
|---|---|---|
| 受检绑定，AC-06 | `ace_route::front_package_units_with` 装配原前端模块，复用 `auto_ui_compiler::ui_ast::resolve_use_module` 的旧式 Store 定位规则。ACE 包面继续按真实模块及声明定位和校验。A2Vue 的 `generate_routed_package_sfcs_with_paths` 与 Iced 的 `NodeDesktopBridge::load_package_paths` 在应用包上下文识别外壳与路由页。T-09 先确定可复用的投影入口。 | 原 `use store: BlogStore` 和 `use <module>: <Store>` 都能绑定实际声明。每个消费单元沿用绑定一个 Store 的现有规则。缺失或歧义保持具名诊断。坏页仍按路由隔离，有效页面可访问。 |
| 应用所有权，AC-07 | Store 身份由应用挂载与已解析的包、模块及声明共同确定。Iced 的 `DesktopRoutes::load_page` 目前建立独立页面 bridge。T-09 核对 AV `WidgetSession` 已有根和子件共享边界，再选能够跨页面保持受检类型与资源归属的接法。A2Vue 复用 `AutoStoreContext` 的按 App 持有及释放语义，并在实际受检路由生成入口验证。 | 外壳和各页面读写同一应用 Store。换页释放页状态和页所属工作，返回时新建页面并读到已有 Store。并行打开同名应用默认隔离。退出释放应用 Store 及其工作，旧页或旧应用的迟到事件不能更新新会话。 |

通用行为用另一个 Store 类型的最小路由项目证明，再用原样 021 验收。保留既有非路由包共享、路由页参数及历史、每页 `Init`、旧事件拒绝、焦点与诊断合同。已有按应用级上下文显式共享的 Vue 能力沿其现有合同。021 的后端 API 接线和业务复验继续由 T-02、T-03 与 T-06 承接。

### 上游阶段 · AGE 受检可选记录

| 规则 | 实际路径与拟接缝 | 关闭条件 |
|---|---|---|
| 带存在性检查的字段访问，AC-08 | 以 `BlogStore.ClapPost` 和详情页的原始 handler、view 为需求。源语法与投影涉及 `grammars/auto-source.at`、`cst/project.rs` 和 `age_component.rs`。沿 `resolve::compare_empty_option` 和现有 Option 活臂投影定位可复用的分支检查。 | `x != None` 真分支和 `x == None` 的 else 可读同一受检模型字段的记录成员。嵌套条件保留有效的存在性信息。缺少有效存在性检查或类型不符的访问给出源位置诊断。 |
| 带存在性检查的字段更新，AC-08 | 从 AGE handler 左值投影到已有受检记录更新。T-13 先确定支持的左值形状及如何保留 `Some` 标签与 owned 字段。验收面是 021 实际使用的模型字段到记录成员路径。 | 更新后的值仍是 `Some`，只改变指定成员。空值分支或 ID 不匹配时记录保持原值，原 handler 的其他调用和顺序按原样执行。错误字段、错误类型和失效的分支事实具名拒绝。 |

这两条规则共用 ACE 的受检类型和现有变体活臂检查，用非 Blog 的记录夹具验证。原 `blog_store.at` 与 `pages/detail.at` 保持冻结。上游阶段验证语言和执行体，T-11/T-12 负责在各宿主按应用持有 Store。A2Vue 在 T-12 走受检事件执行体，沿用共享 Store 对事件重放的原有拒绝。

### 规范增量

| delta_id | 操作 | 规范目标 | 前后规则与理由 | 验收 |
|---|---|---|---|---|
| SD-01 | modify | AutoUI `docs/specs/runtime/ace-route-page-loading.md` | 明确 Store 的包级绑定、旧式导入定位和逐页诊断。记录 Iced 的返页焦点、会话帧取证和活动会话上的重复打开诊断。 | AC-02、AC-06、AC-07 |
| SD-02 | modify | AutoUI `docs/specs/runtime/component-and-store-instances.md` | 将已有 App 级共享、隔离和释放合同落到受检路由。明确页面重挂与应用 Store 生命周期、同名页面字段与跨单元 Store 字段的归属，并分别记录 Vue、Iced 的消费入口。 | AC-07 |
| SD-03 | modify | AutoLang `docs/specs/ace-migration/m2-autoui.md` | 记录同包跨单元 Store 的绑定与 AV 会话接缝。补充受检文本控件的载荷，以及直接绑定可变文本字段的单位回调在写回后执行。 | AC-02、AC-03、AC-06、AC-07 |
| SD-04 | modify | AutoUI `docs/specs/runtime/ace-package-widgets.md` | 沉淀原 NavigationMenu 的控件、链接与路由卸载合同。记录两端受检 `input` 和 `textarea` 的文本提交及 Iced 编辑缓冲生命周期。 | AC-02、AC-03 |
| SD-05 | modify | AutoLang `docs/specs/ace-migration/m2-autoui.md` | 记录受检 AGE 包面如何用已确认存在的 Option 访问并更新记录成员。说明分支事实绑定到同一个值、失效后的诊断及活臂和其余字段的保留规则。 | AC-08 |
| SD-06 | modify | AutoLang `docs/specs/ace-migration/m2-age.md` | 记录连续带连字符的视图标签及关键字拼写，保留表达式减法。该行对应原 NavigationMenu 标签。 | AC-02、AC-03 |
| SD-07 | modify | AutoLang `docs/specs/auto-syntax/grammar-contract.md` | 记录语法编译器 `tokens-like` 和 `adjacent` 规则，以及其对当前 profile 的匹配范围。 | AC-02、AC-03 |

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。真实内容载入、列表到详情的路由、原嵌入与焦点恢复。失败重试后恢复，退出释放实例和请求。 |
| V-04 A2Vue | 同样的原项目和输入，经已交 A2Vue 生成、实际构建和真实浏览器观察适用行为、错误与关闭。引用证据逐行核 SDK、入口、资源和版本。 |
| V-05 交付 | 对所交目标记录实际命令、生成/构建/运行终态、独立预期、日志摘要及落主提交。保原平台条件、失败、资源与恢复。 |

新增验证项由 T-09 定位宿主入口和观察点，执行结果见 §9。

| 用例 | AC / 工作任务 | 入口与区分性判据 |
|---|---|---|
| V-06 Store 绑定 | AC-06 / T-10 | ACE 包绑定与 `plan124_routes` 消费回归。最小项目的显式模块导入和旧式别名解析到同一实际声明。同名缺失或歧义具名拒绝，坏页保留诊断，有效页和原参数路径仍可进入。保留 `plan116_store_import` 正反控。 |
| V-07 共享与页重挂 | AC-07 / T-11、T-12 | 受检 Iced 路由入口与严格 A2Vue 生成后的真实浏览器。从 Store 和页面 A 的本地计数均为 0 起步，用页面 A 的事件分别写入 1。外壳和页面 B 都读到 Store 值 1，返回 A 后 Store 仍为 1，页面本地计数恢复 0。 |
| V-08 隔离与退出 | AC-07 / T-11、T-12 | 使用与 V-07 相同的两端入口，同时打开两个同名应用。对 A 写入后 B 仍是初态。离页后重放该页事件，退出 A 后观察 Store 所属资源释放并重开为初态，旧事件无法写入 A 的新实例，B 的状态和事件仍正常。 |
| V-09 邻接回归 | AC-06、AC-07 / T-10 至 T-12 | 用 `plan116_av_app_host` 与适用的播放器 A2Vue 证据复核同次挂载共享，用 `plan124_routes` 及受影响的原 NavigationMenu 回放核对路由参数、诊断、键盘、焦点和卸载。把已有红例与本轮结果分别记录。 |
| V-10 可选记录读取 | AC-08 / T-13、T-14 | 用最小 AGE 包和 WidgetSession 的 handler、view 入口，经受检 AV 及现有 A2X TS 发射取值。嵌套判断和 `== None` 的 else 均得到同一记录的原值，None 分支走原空态。未检查、重赋为 None 后仍读、访问不存在成员的对照在源位置具名拒绝。 |
| V-11 可选记录更新 | AC-08 / T-13、T-14 | 编译并执行与 021 同形的嵌套条件和记录成员赋值。匹配 ID 时只改计数，保留活臂、ID 和另一 owned 文本字段。不同 ID 及 None 路径的值不变。字段类型错误和失效的存在性检查分别有负例。由 AV live 和 Node 执行的受检 TS 观测实际状态，浏览器交互仍按 T-12、T-06 验收。 |

AutoUI 路由定向入口为 `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --test plan124_routes -- --test-threads=1`，AV provider 按现有例程显式准备。AutoLang 定向用例使用 `plan116_store_import` 及适用的 AV 会话测试，实际语言影响面以 `cargo t --list` 已核对的 `ace-source`、`ace-av`、`ace-a2x` 中相关职责为基面，新增或改变 lowering 时纳入 `ace-lowering`。最终合并按实际差分冻结固定组并集。浏览器生成与构建显式准备，测试消费身份可核的产物。

T-13 从当前可执行 ACE conformance、`compile_age_package_widget_runtime` 和既有 A2X TS 发射测试定位最小入口，登记 V-10、V-11 的永久用例位置。T-14 变更语法时重生嵌入语法，并复验 `plan981_grammar_scope`、`aac1046_grammar_data_identity_binding`。原 021 双端入口复跑只确认对应语言阻断解除，并逐端记录下一实际边界。

实施和独立复审沿 §8 在同一权威工作树依序进行。变更共享路径后，§9 旧结果保留原身份，受影响的结果重跑或按原依赖说明复用。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | 每个原项目/页面、原 oracle、适用端、实际前置和资源映射可复查。 |
| AC-02 | work | 所用接口及组件各有正反验证，真实 AV/Iced 的原行为、权限、恢复和关闭通过。 |
| AC-03 | work | A2Vue 的实际生成、构建、交互、失败和恢复按原矩阵通过。 |
| AC-04 | review | 收据与冻结版本对证，逐行核验缺失和临时代码，复审通过。 |
| AC-05 | merge | 可消费版本及两个目标的各自结果落主，各登记下游交接。 |
| AC-06 | work | 两端的受检路由按完整应用包解析 Store，原 021 导入形态与显式模块名均能使用。V-06 验明真实声明、失配或歧义诊断及有效同级页的可达性。 |
| AC-07 | work | 两端都通过 V-07、V-08。切页保应用 Store、重建页状态，两个应用互相隔离，关闭并重开得到新的 Store，且具备已释放所有者的迟到事件反例。 |
| AC-08 | work | V-10、V-11 的受检 AV 和 A2X TS 正反例通过，证明存在性检查、读取、字段更新及其他状态保留。原样 021 的 `ClapPost` 和详情页同形用法通过对应的 AGE 语法与类型门。 |

## 8. 执行步骤

当前 harness 如提供任务面板，开工时登记以下任务 ID。各目标按实际接口推进，阶段复核与最终复审分别覆盖对应结果。

- [x] T-01 固定原项目、依赖与验收矩阵
  - work，AC-01，核 §1 现有源和 §6 原运行入口，输出逐行的源、权限、预期和实际阻断。
  - 2026-11-25 已冻结，原入口、独立预期、构建版本与实测首阻断见 §9。

### 上游阶段 · AGE 受检可选记录

- [x] T-13 冻结可选记录的检查与更新路径
  - work，AC-08，依赖 T-09 与 T-10 已提交的可选模型声明能力。从 §9 读写反例起步，用现有显式 Option 活臂投影与受检记录更新做正控，记录 handler 与 view 的可复用降级路径、事实失效点和 V-10/V-11 的运行入口。
  - 2026-11-25 已冻结 AV、A2X TS 与两种 AGE 包入口的对照结果，依据见 §9。
- [x] T-14 实现受检可选记录读写
  - work，AC-08，依赖 T-13。接通已冻结的字段写入语法、受检分支投影和更新，跟踪已有记录字段及 owned 值，跑 V-10、V-11 两端和语法回归。用原样 021 验该缺口解除，记录后续首阻断。T-10 的原样项目收据消费此结果。
  - 2026-11-25 两个包入口、AV 会话与 Node 实测通过 V-10/V-11。原文件的语言门用类型化 API 对照及整数路由参数验证。原样项目的真实后端接线和双端运行归 T-02、T-03、T-06，见 §9。

### 上游阶段 · 应用级 Store 与受检路由

- [x] T-09 定位包级绑定与应用所有者接缝
  - work，AC-06、AC-07，依赖 T-01 和已落主 116。从 §4 已绑定版本与 §9 双端红例起步。用两个路由页、一个共享 Store 的最小项目核对包投影、AV 页面会话的值和资源归属、Vue 的 App 上下文安装点。
  - 记录实际候选入口、可复用能力、生命周期风险和最小正反例路径。以该记录确定 T-10 至 T-12 的接线位置和 V-06 至 V-08 的可执行用例。
  - 2026-11-25 最小生产入口对照与接缝已记录于 §9。
- [x] T-10 接通受检路由的 Store 绑定
  - work，AC-06，依赖 T-09，原 021 的收尾核验依赖 T-14。模块定位、整包受检投影及两端路由入口已有阶段提交，见 §9。完成 V-06 并确认原样 021 越过 Store 绑定这一步。保留同级页诊断和 116 的非路由正反控。
  - 2026-11-25 原样 021 已越过两端的 Store 绑定。Iced 已进入原详情页，A2Vue 到达受检事件装配门。V-06 的绑定反例、有效同级页及整数参数路径通过，见 §9。
- [x] T-11 接通 Iced 应用级 Store
  - work，AC-07，依赖 T-10。沿 `NodeDesktopBridge` 与 `DesktopRoutes` 把外壳和受检页面的 Store 访问接到应用所有者。验证 V-07、V-08 的 Iced 入口及受影响的 V-09。
  - 2026-11-25 Iced 通过 V-07、V-08 及受影响的 V-09。另以原样 021 验证共享分类、详情、返回、点赞和删除后的外壳更新，见 §9。
  - 2026-11-25 修复 T-04-F01。重复打开保留原外壳、路由页和 Store，独立应用仍可写入。
- [x] T-12 接通 A2Vue 应用级 Store
  - work，AC-07，依赖 T-10。沿 `ace_package_sfc` 与 `auto-ui-tools` 的真实路由生成入口接入按 App 持有的 Store。把共享 Store handler 接到受检执行体，保留旧重放路径的具名拒绝。生成并构建受检 SFC，在真实浏览器验证 V-07、V-08 与受影响的 V-09。

  - 2026-11-25 严格生成、实际 Chromium 同页双 App、原样 021 的真实 VM 后端、Gallery 原页回归均通过，见 §9。
- [x] T-15 保留受检 handler 的路由动作
  - work，AC-06、AC-07，覆盖原 `OpenPost(id)` 的动态路径、发布分支和删除确认。源端保留动作位置并检查目标表达式，宿主在状态提交后消费动作。验证分支未进入、handler 失败和卸载后均不会触发旧请求。
  - Iced 和 A2Vue 均已用原样 021 验证动态路径、详情、点赞、删除完成后导航及未满足发布条件时留页。A2Vue 另验证离页取消详情请求。原编辑页的文本输入与成功发布继续归 T-02。

### 原项目验收与交付

- [x] T-02 接通本计划的具体运行接口
  - work，AC-02/03，021 的路由 Store 联调消费 T-10 至 T-12。按实际阻断接原后端 API，并按 §2–5 完成其余运行接口。可独立验证的后端和 NavigationMenu 工作可以并行准备。
  - 2026-11-25 原 021 已在双端接通原编辑页的文本、发布校验、后端写入及返回列表。测试文章在两个独立运行中均成为第 7 篇并可打开详情，见 §9。
- [x] T-03 实跑 AV/Iced
  - work，AC-02，021 依赖 T-02、T-11。运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
  - 2026-11-25 原样 021 的种子、筛选、详情与返焦、双向点赞、校验、发布、确认删除、缺失恢复和正常关闭均有窗口或原生控件证据。重复打开及正常关闭再重开的实窗对照见 §9 的 T-04-F01 修复。
- [x] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
  - 2026-11-25 T-04-F01 修复复核通过。AV 阶段收据绑定两仓提交及冻结输入，交 T-05 核验阶段落主闭包。
- [x] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
  - 2026-11-25 两仓 AV 实现和六份规范已快进合入。W1 §14 已登记 021 与原 Gallery 两行，主线原样 021 点赞和关闭复验通过。详见 §9。
- [x] T-06 实跑 A2Vue
  - work，AC-03，021 依赖 T-02、T-12。运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
  - 2026-11-25 原样 021 的严格生成、Vite 生产构建、真实 VM 后端与 Chromium 原测试 8/8 通过。断线重试、写入保护、离页取消、键盘返焦、Gallery 原页和双 App Store 生命周期通过，见 §9。
  - T-07-F01 回修后，错误提示出现与清除均保留当前页面实例和本地状态。原样 021、原 Gallery 和双应用 Store 接续通过定向复验，见 §9。
- [x] T-07 独立终审
  - review，AC-04，核 AC-06 至 AC-08 和 V-06 至 V-11 的收据、原验收与可复跑输入。共享实现变更后复核受影响的已交结果。
  - 2026-11-25 候选 `bbeb472a`、`2c80b5bd` 定向复核通过。T-07-F01 已关闭，交 T-08 固定组、落主和归档。
- [x] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。
  - 2026-11-25 受影响回归、双仓快进、规范与归档核验通过。四个工作树、临时分支与 Plan 材料均已清理。

## 9. 复审记录

2026-11-20 stage: new，拆分后的草案，实施及产品验证待执行。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r1 | checkpoint: T-01 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang,auto-down,auto-web}` | branch: `plan-121-dev`（AutoUI、AutoLang） | base_commit: AutoUI `19255aa0a409730995ebb91dcf8a465a39f017b3` | code_commit: 同基面 | dependency_revisions: AutoLang `1dd0991d3201a469ec6121652b24906ab445a73d`、AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`、AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`、AutoOS `cdb4883812229576b1f21e6124cd900bfad7c630` | task_ids: T-01 | next_responsible_role: work

原输入按 Git 对象冻结，临时产物在 `D:/autostack/plan-artifacts/plan-121/`。`t01-ui.tar` SHA-256 `78EC6795DB26984EF8826F26F9309F925DE2E52B0C8D39A6F53EA4D4ECE7211A`，`t01-os.tar` `46459E256849217A0F7C167E59DDA73C38B879F4B06972C6A7536CBAB089280F`。主检出的改动未纳入输入。Windows x64，rustc 1.98.0、Node 25.2.1、pnpm 11.6.0。AutoUI Schema 源 `crates/auto-ui-compiler/src/aura/schema.rs` SHA-256 `F91EAF97665C378CF865EB2E38AA93BB6C342EF2F783AAB946D93B35F9D157D0`。

| 原行 | 冻结入口、资源与权限 | 独立预期 | 实际首阻断及生产方 |
|---|---|---|---|
| 021 Blog Viewer | 原 `pac.at` 为 `render: vue`、`api: rust`、前端 3021、后端 5441。原 `app.at`、`blog_store.at`、三个 `pages/*.at`、`back/api.at` 及 `back/db.at`，PAC 相对依赖 `stylekit` 与 `themes`。原后端是应用内存中的种子数据，AV 的服务能力须按应用实例授权并在关闭时释放。 | `tests/acceptance.atd` 的 T1–T7 核对 6 张种子卡、Rust 筛选为 2 张、详情路由和至少 3 段、双向点赞、创建置顶并计数为 7、空标题拒绝、确认删除并回归计数。`tests/smoke.spec.ts` 另有主题跨路由 T-P037。按 V-03/V-04 复验嵌入、返焦点、失败重试和资源释放。 | AV `--source` 在根视图 `.store.articles` 处返回 `source.age.component-unsupported`（跨单元 store，exit 4）。严格 A2Vue 在路由包投影返回 `model has no field store`（exit 1）。现行两个入口在解析原路由和挂载服务之前停住。共享多单元接入见 [PLAN-116](116-autoui-media-players-av-vue.md)，续跑条件见 §10。 |
| Widgets Gallery `/navigationmenu` | 原 `widgets-gallery/pac.at` 为 `render: vm`、端口 4173，原外壳 `/navigationmenu -> use navigationmenu` 及 `pages/navigationmenu.at`、`preview-card` 和 `components/`。完整前端保留 `@autodown/engine` 固定输入，Vue 使用既有 shadcn `navigation-menu` 映射。本页链接目标仅为本页 fragment `#overview` 和 `#buttons`。 | 核对原 `Overview` 链接、`Components` 触发器及 `Buttons and forms` 子链接。触发器应能由键盘打开，关闭恢复焦点，离开与重进清理会话。原静态 `vue-ref` 用于核对组件角色，入口和标注以原 `.at` 为准。 | AV 受检包直接装载原页以 `source.syntax: expected fn, found widget` 拒绝（exit 4）。A2Vue 原 Gallery 的 `/navigationmenu` 指向含同一诊断的 `ace-route-error-41.vue`。通过有无 `href` 以及仅替换最后一段标签的对照，故障定位到 AGE `age-element-tag-dash` 对保留词 `link` 的处理，归 AutoLang AGE 语法。 |

调试工具由工作树执行 `cargo build --locked --offline -j3 -p auto-ui-runtime -p auto-ui-tools --features auto-ui-runtime/ace-bridge,auto-ui-tools/ace-vue --example ace_node_desktop_window --bin auto-ui-tool`。宿主 SHA-256 `B5E423DCBB5CC6D97D8F4E7844CE161DBBF48A3A8F1D8B3A80F3394232F73D6A`，工具 `10B82541AC455F33B9EF1F95DCF9B005E2BE9850F377FE9EF0E5C44EB37CEED6`，已安装的 `auto.exe` `EDDB2CCE50FD8AFE08CD26959C2FE52E090EB833B5C8B9A3F27538B28D947FCF`。A2Vue 启用 `AUTO_UI_ACE_VUE=1`，`AUTO_UI_TOOL_BIN` 指向本树工具，`RUST_MIN_STACK=67108864`，在各原 PAC 根运行 `auto.exe build --render vue --gen-only`。AV `--source` 用于原应用，`--package` 用于菜单语法的单页诊断。每个原输入均保留其 `pac.at`、目录布局和依赖声明。

| 本轮验证面 | 实际结果 | 耗时 |
|---|---|---|
| debug 工具准备 | 初试 `CARGO_INCREMENTAL=1` 与本机 sccache 不兼容。按现有 wrapper 的配置重试后两工具均构建成功。`ace_node_desktop_window --prep-only` 退出 0。 | 初试 0.229 s，成功构建 379.738 s，provider 准备 0.629 s |
| 021 AV 装载和 A2Vue 生成 | 各执行 1 次，分别退出 4 和 1。原产品交互尚未进入测试面。日志 `baseline-blog-av.log` / `baseline-blog-a2vue.log` SHA-256 `CDCAF6813860166392E96126D53700A817A0158F0A62924DB1F21BC438CEACAD` / `4AFC73C70186DAC28EB1774D56BCAC16422C9947EA6B4B671567D7C633905005`。 | 0.516 s / 1.217 s |
| 116 在途调试宿主对照 | 用现有 `--project` 对照原 021，照样以跨单元 store 诊断退出 4。该临时宿主仅用于对照。`comparison-116-blog-av.log` SHA-256 `9F377108ECFD4425354648935B57AE2420720518CA7E57CD4C11214041A3C490`。 | 0.507 s |
| AV 菜单原页与语法对照 | 原页 `--package` 退出 4，`navigation-menu-link` 无 `href` 的最小件也退出 4。`navigation-menu-entry` 末段对照、原页仅把 `navigation-menu-link` 临时写成下划线的对照均退出 0。后者仅证明通过语法门，Iced 证据有 1 帧及已关会话，未证原控件动作。原始日志 `baseline-menu-av.log` SHA-256 `E3973BFEF68C40DE26536325F025AC88B1063BBF072110A92B75BAF1EA146B8B`，对照 `baseline-menu-spelling-control.json` `4C70BD744B3A012098D0E7D229896A68EB4527703E3C50F6C7810E5A89D503B6`。 | 0.109 s / 0.198 s / 1.320 s / 1.873 s |
| 原 Gallery A2Vue 生成与目标检查 | 退出 0，70 路由、234 项产物。`src/router/index.ts` 的 `/navigationmenu` 指向错误页。该页的原诊断保留在 `ace-route-error-41.vue`，SHA-256 `FD597EEDC605A95EAC160FFC068E2F9C3D965E46CCB6DDE1FA9A3F1E10B71773`。生成日志 `baseline-gallery-a2vue.log` `648780C22EF579F66545110016088612A1A6F78207A26FBD7ABB1064287E9FB3`。目标页尚未进入构建后浏览器验收。 | 167.912 s，产物检查未单独计时 |

发现与清理未单独计时。构建前观察到 PLAN-110 及 PLAN-116 的其他工作树测试与链接，期间完成原输入和只读对照，未单计资源等待。本轮没有新增永久用例。真实 Gallery Iced 观察到外壳和侧栏，手工输入未取得目标页交互证据。021 的浏览器、失败恢复、关闭和焦点用例仍未运行。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r1 | outcome: blocked | worktree_path: `D:/autostack/.wt/ui-121/auto-ui` | branch: `plan-121-dev` | code_commit: `19255aa0a409730995ebb91dcf8a465a39f017b3` | task_ids: T-02 | blockers: §10 共享多单元入口及 AGE 标签语法 | next_responsible_role: 共享能力生产方，随后 work。AC-01 有证据，AC-02/03 未通过，T-03 至 T-08 未执行。保留冻结工作树与回放材料。

stage: goal | plan_id: PLAN-121 | plan_revision: r1 | round: 1 | from: work | to: work | status: executing | outcome: blocked | worktree: `D:/autostack/.wt/ui-121/auto-ui` | commit: `19255aa0a409730995ebb91dcf8a465a39f017b3` | next: user

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r1 | checkpoint: T-02 标签名称 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/auto-lang` | branch: `plan-121-dev` | code_commit: `c73d726c2386d8012ef2f0b5a63693ecb8c654d5` | next_responsible_role: work

用户授权修改 ACE lexer/parser 的连字符标签识别。修复在两条 AGE 视图入口按连续完整拼写建立标签节点。语法编译器从标识符字符集生成标签词段可使用的 token 备选，沿用已有相邻 token 检查。投影留存原标签跨度及属性。独立路由 `link` 和无空格减法按原语义通过。标准 AAC 嵌入表仅 `age-package` 与包含它的 `aac` 两段更新，另外六段逐项核对一致。语言规范与语法规则合同的增量随实现提交在计划工作树。

| 验证 | 结果 | 准备与执行 |
|---|---|---|
| `ace-core` conformance `plan105_component_entries` | 28/28，含新增 2 例。两面分别核标签拼写、键和值、路由 `link`、减法 AST 和不相邻词段。 | 已准备测试程序，执行 0.18 s，进程总耗时 0.191 s。 |
| `ace-core` conformance `plan981_grammar_scope` | 4/4，两条 AGE 指纹重冻，邻接面沿用原断言。 | 准备 2.60 s，执行 0.45 s，总耗时 3.180 s。 |
| `ace-syntax-grammar --tests` | 48/48。 | 准备 3.36 s，执行 0.93 s，总耗时 4.442 s。 |
| `aac1046_grammar_data_identity_binding` | 1/1，八个 profile 的嵌入数据与现场编译的 canonical bytes 一致。 | 准备 41.35 s，执行 0.27 s，总耗时 41.735 s。 |
| `cargo build --locked --offline -j3 -p auto-ui-tools --features ace-vue --bin auto-ui-tool` | 开发用工具已重编，SHA-256 `F8E0E2D0C0FE5CA61B34EA0449075F6B428A898730CFA571BA088E4D35DF6B15`。 | 准备 171.810 s。 |
| 原 `navigationmenu.at` 两面投影 | 工作树预编译 `ace-core` 的探针 `tag-original.exe` 在 `AgeComponent` 和 `AgePackage` 分别核对冻结指纹，两个原 `navigation-menu-link` 均投影，`href` 保留 `#overview`、`#buttons`。日志 `tag-original.log` SHA-256 `C6E51F274EA910C58A94A99D9C0DCD21295DBCAAEC2EFE555C1EDEB617E79492`。 | 探针链接准备 2.124 s，执行及读回 0.305 s。 |
| 原 Gallery A2Vue `auto.exe build --render vue --gen-only` | 退出 0，仍生成 70 路由、234 项产物。`/navigationmenu` 现指向 `pages/navigationmenu.vue`。该 SFC 通过页面投影，仍输出原始 `navigation-menu-*` 标签，缺组件导入和两个 `href`，控件产物断言未通过。日志 `tag-gallery-a2vue.log` SHA-256 `78987BE8DEF9A1496D24C276C05C734CEE16BCCAD056196B3688C127225A68B7`，页面 `F8353DF9485598FCAFDED10C8E49A3725AAACFE333D917E4C4FD6AAE7FB851B0`。原 `.at` 的 SHA-256 与 T-01 相同。 | 生成 146.782 s，目标检查未单计。 |

新增 `p121_compound_tags_keep_their_full_spelling_in_both_faces`（各位置关键字、原 `href`、独立 `link` 与减法）单测进程 0.169 s。新增 `p121_spaces_and_trivia_do_not_join_view_tag_names`（带空格词段不得形成单个连字符标签）单测进程 0.076 s。每例均低于 10 s，发现与清理未单计。日志在 `D:/autostack/plan-artifacts/plan-121/tag-*.log`。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r1 | checkpoint: T-02、T-03、T-06 的 NavigationMenu 验证 | outcome: partial | branch: `plan-121-dev` | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | code_commit: AutoUI `972e16d30606490955128d33d39b1e4860686af0`、AutoLang `c73d726c2386d8012ef2f0b5a63693ecb8c654d5` | blockers: 021 的两端装配与后续后端接口，见 §10 | next_responsible_role: work

AutoOS 仍用 `cdb4883812229576b1f21e6124cd900bfad7c630` 的原 Gallery，`navigationmenu.at` SHA-256 `7C9C26A169D76E3D559E3596BB6AFBE1AD7356DF2414D82119170F0C22A0084C`。Vue 用已注册的 NavigationMenu 组件和原 `href`。Chromium 曾观测键盘激活 `#buttons` 后误到 `/#/buttons`，现由 Vue 组件把片段写回当前路由，键盘激活后停在 `/#/navigationmenu#buttons`，原触发器保持挂载。Iced 用通过 AGE 检查的 literal 视图、现有弹层和会话状态。真实窗口首跑暴露 AccessKit 安装晚于窗口可见，修复后路由外壳在显示前装好适配器，后续挂载才发布菜单树。拟沉淀的合同在 AutoUI 工作树 `docs/specs/runtime/ace-package-widgets.md`。

| 本轮验证 | 结果和边界 | 时间 |
|---|---|---|
| 原 Gallery A2Vue 生成和构建 | `auto.exe build --render vue --gen-only` 退出 0。最终工具 SHA-256 `B5989323A7AB4EFB357E57BF916E119530C675C73F91627CB92343D51666A16E`。最终冷生成的 233 个 `src` 文件逐字节等于浏览器回放产物的源，另核 9 项配置与依赖图。在临时产物目录补入原冻结 `public/icon.png` 后，`pnpm run build` 退出 0。第一次 build 缺该资源时退出 1。 | 工具 debug 构建 70.541 s、`pnpm install --offline` 13.585 s、最后生成 183.549 s、构建首次 33.950 s、最终 55.202 s。 |
| 原页 Chromium `navigationmenu.mjs` | 两个 DOM `href` 原值、方向键、Enter 激活、Escape 返焦到 `Components`、离页时旧触发器和内容断开、重进默认关闭，均通过。日志 `nav-vue-browser-3.log` SHA-256 `6C0781B6350EAF61FC8BF208373E05D28FBA744A2F1D4DC63D284C46A8D5D88F`。 | 执行含 Chromium 和 server 清理 2.005 s。 |
| 原页 Iced `iced_navigation_menu_restores_focus_and_releases_the_routed_session` | 用 Gallery 外壳的实际侧栏回调，运行 Iced 布局、窗口组件的键盘消息和 AccessKit 读回。Tab 聚焦 Overview，向右方向键移到 Components，Enter 打开，方向键进入子链接，Escape 和激活返焦。离页释放实例，旧键盘消息被拒，重进新会话默认关闭。日志 `nav-iced-original-post-a11y.log` SHA-256 `AABFF995C89ED0CE8FD143D75844BE0DDFC260D3DED8EFC661460B7377375F03`。 | 最终测试准备 25.279 s，原页回放进程 3.730 s。 |
| 原 Gallery 真实 Iced 窗口 | 实窗可见并读到 `Overview`（`#overview`）和 `Components`。生产宿主脚本走 `/navigationmenu → /row → /navigationmenu → close`，菜单会话 2 与 4 分别挂载，四个会话全部关闭，进程退出 0。`nav-live-iced-close.json` SHA-256 `302F3880A035BAEECA423E876A05EAA68A59A119829CC195BB9135709464F279`。桌面自动化的物理按键未能稳定取得前台输入回读，键盘断言以同源窗口组件回放为证。 | 最终窗口 debug 构建 72.799 s，实窗短回放 3.809 s。 |
| AutoUI `plan124_routes` | 6/7。两条新增用例通过。`av_package_routes_preserve_owner_across_navigation_and_reopen` 仍从 `/` 留在本页，预期 `/book/17`。PLAN-116 的起点邻居回归已有同名失败。 | 同一已准备测试程序，全目标进程 2.485 s。 |
| 原 021 两端首阻断复测 | AV exit 4 仍报跨单元 `.store.*`，A2Vue exit 1 仍报 `model has no field store`。`nav-021-av.log` 与 `nav-021-vue.log`。 | 0.213 s 与 1.115 s。 |

新增 `checked_navigation_menu_route_uses_vue_controls_and_keeps_link_destinations`（真实 SFC 组件导入和链接值）进程 0.278 s。新增 `iced_navigation_menu_restores_focus_and_releases_the_routed_session`（窗口键盘消息、可访问性焦点、旧会话拒绝）进程 0.845 s，原页同用例 3.730 s。均低于 10 s。发现未单计。原 Iced 首页 `/` 仍带独立诊断，真实侧栏能进入本轮目标页。其余细节及命令在 `D:/autostack/plan-artifacts/plan-121/nav-*.log`。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r1 | checkpoint: 116 落主后的 021 Store 对照 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | base_commit: AutoUI `0d346166`、AutoLang `04391169d` | code_commit: AutoUI `ada56780`、AutoLang `cc0d31bdf` | task_ids: T-02 | next_responsible_role: work

116 归档收据的 AutoUI `0d4f4c24` 和 AutoLang `081794df7` 均核为主线祖先。两条 121 分支重基后，Iced 保留 116 的媒体装载条件和 121 的原菜单适配；基于合并语法重生成嵌入数据。与新基面逐段比对，八个 AAC 数据段仅 `age-package` 与 `aac` 变化。直接重放本轮 ACE conformance，组件入口 28/28（0.254 s），116 Store 导入 5/5（0.168 s）。临时对照用同一个 `BlogStore` 源和消费者，完整闭包中的 `use blog_store: BlogStore` 绑定成功，`use store: BlogStore` 失败；只投影消费者单元时，显式模块名也失败。对照源与日志为 `D:/autostack/plan-artifacts/plan-121/116-blog-store-identity.{rs,log}`，探针链接及重放合计 3.381 s，无新增永久用例。

更新后调试工具已构建（10 m 16 s，窗口 SHA-256 `87DA6D2AAD0BF43F…`，生成工具 `33D043FC0F7C7F1D…`）。从 T-01 归档重取原 021，`--project` 装载在入口报 `model has no field store`，exit 4（0.968 s）；严格 `build --render vue --gen-only` 同诊断，exit 1（1.973 s）。单独在临时复制件中改用显式模块名，两端仍以同诊断退出（0.211 s / 0.808 s）。日志为 `116-integrated-blog-{av,vue}.log` 和 `116-module-name-control-{av,vue}.log`。原项目的渲染、业务和生命周期未进入运行验证。重冻后的四条 ACE grammar scope 回归全部通过（0.51 s）。

用户提出通用 Store 设施的方向。用应用的 Store 声明定义状态和消息，实例由应用挂载所有者创建和释放，外壳和路由页共用实例。常规 Vue 已有 `AutoStoreContext`，AV 已有同次挂载的根与嵌套子件共享能力。121 以原样 021 验证应用实例隔离、路由页共享和退出清理，保留现有内容、交互及失败恢复判据。

2026-11-25 stage: new | plan_id: PLAN-121 | plan_revision: r2 | outcome: pass | changed_tasks: T-09～T-12 新增，T-02、T-03、T-06、T-07 明确依赖与复核范围 | changed_acceptance: AC-06、AC-07 | next: work，T-09

上游阶段根据已落主 116 和本轮双端装配反例增加。T-01 的冻结及既有 NavigationMenu 工作记录继续适用。V-06 至 V-09 的结论随新提交验证，原样 021 的产品验收和后端余量仍待运行。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r2 | checkpoint: T-09 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `ada56780`、AutoLang `cc0d31bdf` | next_responsible_role: work，T-10

- 最小项目在 `D:/autostack/plan-artifacts/plan-121/t09-routed-store/`。一个 `Tally`、两个合法页及一个无法绑定 Store 的页。显式模块名对照用已准备 `--project` 窗口，exit 0 且当前路径为 `/`，但该页没有会话，报 `model has no field store`（1.401 s）。严格 `build --render vue --gen-only` exit 1，报 `source.age.store-runtime`（0.691 s）。这与原样 021 的两个装配红例共同作为修前判据。夹具初版坏页有语法错误，生成工具首先拒绝该原输入（0.558 s），修正为有效语法且缺 Store 模块的坏页后才使用上述对照。未新增永久用例。
- T-10 复用 ACE 在 `packages::binding` 的 Store 声明预投影及绑定，从单页投影补上应用包范围，通过实际包的声明身份解析旧式导入。在最终受检编译之前可逐页投影，坏页诊断仍局限于该路由。
- T-11 的接缝在 `NodeDesktopBridge` 的应用挂载和 `DesktopRoutes` 的页挂载边界。已有 `ProgramSnapshot::copy_model_fields` 只适用于同一个受检程序和快照。路由页独立快照时需保持已校验的字段类型和世代，并验证页面关闭后迟到回报状态及多应用隔离。
- T-12 的入口为 `ace_package_sfc` 和 `ace_package_lane`。`PackageFragmentLane::compile` 会为平铺 handler 请求事件重放，ACE 在共享 Store 的场景保留该拒绝。路由 Store 的 handler 应走受检可执行体并接应用级上下文。各 SFC 的受检视图工厂持独立的 owned text/集合运行时，V-07 要用实际状态变更证明所有权接线，V-08 核对卸载和新实例。T-11/T-12 的运行态实现仍待验证。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r2 | checkpoint: T-10 包级绑定与可选模型字段 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | base_commit: AutoUI `ada56780`、AutoLang `cc0d31bdf` | code_commit: AutoUI `0aca194b0c70570547e6dbd797ef33865491a27b`、AutoLang `f0fcbbcb554419ff93c90ce1065b7bc6e2be16cf` | task_ids: T-10 | next_responsible_role: work

- 实际接缝选择：同包 Store 声明定位由 ACE 包绑定权威统一处理，直接引用完整声明身份。确有 `store` 模块时按显式模块处理，其余旧式别名要求同包实际声明唯一。AutoUI 两端的路由外壳与页面用这一包级范围投影并继续走正常受检编译。投影阶段保留坏 Store 的语法诊断，已绑定的有效页仍能独立投影。该接法复现普通模块优先的规则并在无工程文件系统的包入口同样生效。
- 原样 021 仍失败。初次新工具重放 `--project` exit 4（0.388 s），严格 Vue 生成 exit 1（1.141 s），两者此前报 `BlogStore` 缺失。最新绑定探针在未改 021 的入口与实际包预处理输出上将错误定位到 `app::blog_store` 的语法声明，exit 4。原 `blog_store.at` SHA-256 仍为 `C5DC9B3005C413323DB5376BCF9480E7333AD5DB218CF7AC49FBBDECA381E542`。
- 逐字段、逐 handler 临时对照把原声明拒绝收敛到 `var current ?Article = None` 和 `.current.claps = new_claps`。前者已接到现有受检 Option 类型，包场景和 widget runtime 均通过可选记录字段编译。后者在 `ClapPost` 的最小对照仍被语法拒绝。独立编译对照显示 `if .current != None` 中的标量赋值通过，同一分支读 `.current.id` 会把接收者诊断为 variant。该事实限定下一步在 AGE 中补受检的记录字段访问和更新，原样 021 尚未跑到后端绑定和产品交互。
- 最小 `Tally` 对照已从 Iced 首页诊断推进为有效页面会话。专用真窗口短命令达到时限时有已挂载的页面状态和动作，平台呈现帧为 0，未作为实窗交互通过。严格 A2Vue 对照仍到达 `source.age.store-runtime` 的重放拒绝。两端 Store 所有权及跨路由共享仍归 T-11/T-12。

| 验证 | 结果与实际执行时间 |
|---|---|
| `plan116_store_import`、`plan105_component_entries`、`plan981_grammar_scope` | 7/7、28/28、4/4。进程 0.081 s、0.389 s、0.484 s。新增绑定正反例 `p121_route_projection_and_package_bind_the_same_store` 0.147 s，含显式模块优先、歧义、坏声明。新增 `p121_store_model_accepts_optional_record_types`（包与 live 双入口）0.127 s。最后一次准备 6.02 s。 |
| `aac1046_grammar_data_identity_binding` | 1/1，执行 0.28 s，准备 90 s。嵌入数据八段逐段核对，仅 `age-package` 与 `aac` 变化。 |
| `plan124_routes` | 7/8，两条 NavigationMenu 用例通过。新增 `iced_routed_page_mounts_with_the_package_store_binding` 0.845 s，核首个真页会话 Store 值与关闭后的页释放。首次误查旧字段证据失败，改查实际 `package_states` 后通过。全目标 5.449 s。唯一仍失败的是既有 `av_package_routes_preserve_owner_across_navigation_and_reopen`，当前路径仍为 `/`，预期 `/book/17`。 |

证据在 `D:/autostack/plan-artifacts/plan-121/t10-*`。装配诊断摘要 `DBCF1864F983FE21`，可选字段读取对照 `436027760C85CBAE`，Iced 新用例 `4112E1934C57DCA9`，路由组 `AD924D43FD39F7F4`（均 SHA-256 前 16 位）。两仓当前代码在专属分支待后续验证。T-10 未关闭。

2026-11-25 stage: new | plan_id: PLAN-121 | plan_revision: r3 | outcome: pass | changed_tasks: 新增 T-13、T-14，更新 T-10、T-12、T-07 | changed_acceptance: AC-08 | next: work，T-13

r3 保留 r2 的已验证包级绑定和可选模型声明结果。把 `ClapPost` 与详情页的可选记录读写列为独立上游能力，以已经绑定的反例起步。两端路由 Store 同实例、迟到事件和退出回收仍使用 AC-07。

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-13 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `0aca194b`、AutoLang `f0fcbbcb5` | next_responsible_role: work，T-14

- AV 正控经 `ace_av::collections_864_support::compile_and_execute_aggregates` 的源、MIR、ABC 受检路径执行。显式 `is` 的 `Some` 活臂内测试记录成员原位更新与重建整条记录两种写法，均保留 ID 7 和 owned 文本 `"keep"`。匹配、不匹配、空值的六次结果分别为 42、21、0，每次退出活体为 0，分配释放分别为 3/3、3/3、0/0 及 5/5、3/3、0/0。执行 0.073 s，探针链接显式准备。
- A2X TS 正反控通过 `SemanticView` 和 `emit_widget_function_body_fragment` 发射，在 Node 中实际执行。显式读取有值/空值为 21/0，匹配时返回含新记录的 `Some` 得 42。带 owned 文本的记录经两个局部转交给 `Some(output)`，或未命中时直接返回 `Some(live)`，均以 `DoubleClose` 失败。发射体把活臂记录同时留给局部清理和返回值。空值更新对照为 0。六项生成及执行合计 0.678 s，准备与执行分开。T-14 要用真实受检产物锁定转移和清理，不能只依赖 AV 正控。
- AGE 对照覆盖 `compile_age_package` 和 `compile_age_package_widget_runtime`。在最小带 `?Counter` 模型的 view 中，即便 else 只显示固定文本，`if .current == None` 也报两个 variant 类型不一致。把该分支改为读 `.current.id`，两入口均在该读处报 variant 不是 record（0.148 s）。与 T-10 的 handler 局部比较正控合看，模型 view 路径的存在性比较也需要接到 Option 标签检查。
- 降级路径已定位。handler 经 `hook_stmts_lower` 进入受检语句，live view 的 `ViewBody::items` 也生成受检分支。用现有 Option 活臂检查投影，必要时将模型字段一次物化到受检临时值。记录成员写入复用现有类型检查及更新，再以相同名义 Option 写回。含 owned 成员时须核投影、临时值和返回值的归属。存在性事实跟随原模型字段及有效分支，对写入新值后的旧事实和分支外访问使用 V-10/V-11 反例。永久用例入口定在 ACE 核心的 `plan116_store_import`、AV `plan981_age_package_av` 的 WidgetSession 入口及 A2X TS `ts_runtime_and_provider` 的 Node 入口。原样 021 通过仍待 T-14。

原始证据在 `D:/autostack/plan-artifacts/plan-121/t13-*`。AV `E5C4BCB12CE06EDA`、Node `61636E75661F36FF`、AGE 两入口 `013699551AB73689` 均为日志 SHA-256 前 16 位。本检查点无新增永久用例及产品代码变更。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 1 | from: work | to: work | status: executing | outcome: partial，T-13 已复现并冻结路径 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `0aca194b`、AutoLang `f0fcbbcb5` | next: work，T-14

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-14 成员赋值语法、Option 标签比较及 TS 载荷转移 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `9eb2c0d297f9412a8f12917bff8e124265bb989e`、AutoLang `0a3691a70d7d8fa722d2ea7a67af658b0bafccd6` | next_responsible_role: work，T-14

- AGE 包 handler 接受 `.field.member = expr`。嵌套路径保留在结构化语句中，Store 字段映射保留成员名和源位置。这类赋值要求受检 handler，旧 Vue 平铺重放不会把成员写当成整个字段替换。
- 两个 AGE 包编译入口通过 view 模型字段与 `None` 比较的回归，分别覆盖仅含可复制成员及含 owned 文本的载荷。带普通条件的可选记录成员写仍在类型检查处拒绝，证明无匹配存在性检查时的边界。
- A2X TS 依据受检集合所有权事实转移局部和变体载荷。Node 实测有匹配 ID 更新、不同 ID 保持原值和 None 三条路径，检查 ID、计数和原 owned 文本，关闭 T-13 的 `DoubleClose` 反例。运行时套件 14/14（0.28 s）。
- ACE 导入用例 9/9（0.08 s），组件入口 28/28（0.16 s），语法隔离 4/4（0.47 s），AAC 嵌入身份 1/1（0.28 s）。调试 Iced 窗口与 Vue 生成工具共同构建成功（2 m 35 s）。
- 原始 `blog_store.at` 及详情页的 Store 投影通过（0.395 s）。同一份 021 经 Iced `--project`（exit 4，0.679 s）及严格 Vue 生成（exit 1，1.749 s），均首先报 `source.module-missing: unknown module back.api`。原 Store 文件仍保持 T-10 的 SHA-256。此结果证实语法门已过，受检可选记录读写正例、实际 API 与跨路由 Store 所有权仍待验。
- `plan124_routes` 复跑 7/8（18.19 s）。Vue 菜单组件及链接检查、使用原 Gallery 的 Iced 键盘返焦及路由会话释放、最小 Store 首次挂载均通过。首次 provider 回放误把 Rust 编译器路径用作版本身份，按已准备产物的版本身份重跑后恢复。既有 owner 导航用例仍停在 `/`，预期 `/book/17`。最小 Tally 严格 Vue 生成仍以共享 Store 事件需要 live widget session 拒绝（exit 1，2.017 s）。
- T-14 继续以最小包隔离存在性分支内的读写，确认同一成员接收者、失效检查及 owned 写回。T-02 的下一接缝是 `NodeDesktopBridge::load_app` 和 `generate_routed_front_sfc` 的路由包组装。当前两条入口均未调用已有的 `ace_back_api::append_contract`。两端挂载期间的共享实例、迟到事件及退出清理继续按 T-11/T-12 验收。

日志在 `D:/autostack/plan-artifacts/plan-121/t14-*`。原 021 Iced `A70EC53E7CE951CA`、Vue `1FA389775C692F9F`，Option 标签 `1D368BBB185CA51C`，TS 运行 `E501FA7960499C6F`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 2 | from: work | to: work | status: executing | outcome: partial，T-14 语法门与 TS 转移反例已关闭 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `9eb2c0d2`、AutoLang `0a3691a70` | next: work，T-14

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-14 受检存在性分支与成员写回 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `c9e63602c9d951c3672477523a38468fd1828683`、AutoLang `aaadb0a3ca4622af1f70f3f4536d2724e8c8d794` | next_responsible_role: work，T-02 与 T-10

- V-10 与 V-11 使用 `age_option_record_121.at` 覆盖两个包编译入口、实际 AV WidgetSession 和 Node 执行的受检 TS。存在性检查绑定原接收者，支持嵌套条件、`== None` 的 else 及 if 值表达式。未检查、检查另一字段、重赋后读取或写入、缺成员、写错类型均在源位置拒绝。大视图分段和只读模型的视图循环保留分支信息。
- 两端运行时的同形 handler 在匹配 ID 时从 2 更新为 42，保持 ID 7 和 owned 文本 `keep`。不匹配时仍为 2，None 仍走空态。原样详情页的成员文本 `.split` 接到已有受检字符串实现。Node 在清空后核到活文本为 0，AV 验会话再次打开得到初始化值。
- 使用类型化测试 API 单元，原 `blog_store.at` 在两个包入口均通过。原详情页的独立测试在内存中提供整数路由参数后，两入口均通过。原样独立输入的剩余诊断为缺少路由参数宿主。产品路由准备现已将原形 `router.param("id").to_int()` 作为一个整数参数表达式替换，Vue 路由生成回归实际通过。测试 API 返回固定值，真实 021 的后端模块仍待 T-02 接入。
- ACE 导入组 10/10（0.45 s）、AV 包组 67/67（0.35 s）、A2X TS 运行组 15/15（0.36 s）、语法隔离 4/4（0.46 s）、AAC 嵌入身份 1/1（0.29 s）。`plan124_routes` 7/8（8.21 s），原 Gallery 的 Iced 菜单返焦及释放回归通过。既有 AV owner 用例仍停在 `/`，预期 `/book/17`。
- SD-05 在 AutoLang 工作树的 `docs/specs/ace-migration/m2-autoui.md` 补入受检可选记录合同。原 Store 和详情页 SHA-256 分别为 `C5DC9B3005C413323DB5376BCF9480E7333AD5DB218CF7AC49FBBDECA381E542` 与 `EBAC2E18E441B6B620314E519339BF4C2B896B4E639942D48ABF38874B857B1A`。

回放日志位于 `D:/autostack/plan-artifacts/plan-121/t14-*`。原源码编译对照 `D6CA52DC284D0434`、当前 ACE 导入组 `C002CD5495E3C6AB`、AV `260D81337DA158D7`、TS `8679827C83E51191`、路由 `C9187EFC8CAA8373` 为 SHA-256 前 16 位。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 3 | from: work | to: work | status: executing | outcome: partial，T-14 已通过语言及双运行时回归 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `c9e63602`、AutoLang `aaadb0a3c` | next: work，T-02 扩展并接入真实 back.api，复验 T-10

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-02 真实后端与 T-10 原样包绑定 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `43589cf697ab15a2c014d1bcbef72b1f5230002b`、AutoLang `b279600a538df801f5bdadca96788a2aa018b3de` | next_responsible_role: work，T-02

- 两端文件入口从原 `back/api.at` 构造受检包契约。GET、POST、DELETE、整数路径参数及 `Article`、记录列表和可选记录返回类型进入原来共享的 HTTP 路径。扫描导入时使用路由的包级投影。Iced 外壳挂载持有后端会话，页面借用同一会话，关闭应用时回收。普通 A2Vue 应用走同源 API。
- 路由夹具使用原始 021 后端文件，Iced 实际执行 Rust 筛选、读取、点赞、删除、读取空值与创建。关闭重开后从原始种子重新执行。相同夹具生成 A2Vue 的受检 GET、POST 和 DELETE。Node 验查询编码、JSON 请求体、DELETE 路径、私有会话与同源约束。
- 原样 021 的 Iced 首页真实挂载并呈现 5 帧，实时 GET 后显示 6 篇文章，exit 0（2.121 s）。Rust 点击回放呈现 6 帧，原页面保留 2 个 `OpenPost` 动作，`st_category` 为 Rust，外壳仍为 All（1.935 s）。这给 T-11 留下原样共享状态反例。原样 A2Vue 严格生成越过包绑定，到达 `source.age.store-runtime` 的共享 Store 事件重放拒绝（1.130 s），接线归 T-12。
- 原样首次后端接线回放在首页报参数 `c` 未绑定。补齐 Store 内联对 if 值表达式中参数的替换后，首页与标签筛选通过。点首条文章时原 `OpenPost` 已派发，仍停在 `/`（1.779 s）。投影对照确认 `router.push` 在 handler 检查前被移走，合入 Store 时又清除了 foreign 标记。无 Store 对照保留该标记。下一步要保留受检路由动作的载荷、分支及执行顺序，覆盖 `OpenPost`、删除完成和发布成功后的导航。
- `plan116_store_import` 11/11（0.44 s），A2X TS 15/15（0.41 s），`plan117_viewer_backend` 4/4（3.83 s），新增路由后端夹具 1/1（0.57 s）。`plan124_routes` 8/9（11.41 s），两条 NavigationMenu 继续通过，既有 AV owner 用例仍停在 `/`。

日志在 `D:/autostack/plan-artifacts/plan-121/t02-*`。原首页 `078F2D0AA9BADE3F`、Rust `516105B5BE137A89`、详情动作 `5A3DD15E7F73B9B1`、Vue `13724DF3830830E6`、路由投影对照 `4F67586C9B4AA9D7`、后端夹具 `76276CA0DE8D340E`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 4 | from: work | to: work | status: executing | outcome: partial，真实后端与原 Iced 首页已接通 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `43589cf6`、AutoLang `b279600a5` | next: work，T-02 受检路由动作，复验原参数路径

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-10 路由绑定与 T-15 Iced 受检导航 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `ad687db2fe5aeaed6b34969dfb7a3638a8cc6667`、AutoLang `9b2bb3296f1d2959c0b9d7a38b3e5a7fed7ad48f` | next_responsible_role: work，T-11/T-12

- ACE 保留处理器内 `router.push` 和 `router.back` 的位置。目标是受检文本表达式，可访问消息载荷、模型和局部变量。AV 在状态及受检帧提交后按执行顺序交给 Iced 路由宿主。用例覆盖动态 ID、条件分支、状态写入、动作顺序、失败回滚和无外显模型的路由 widget。
- 原样 021 窗口点击文章进入 `/post/6`，执行点赞与确认删除。日志收到实际 `POST /api/posts/6/clap` 与 `DELETE /api/posts/6`。删除提交后打开新的首页会话，应用关闭后四个会话全部关闭，exit 0。空标题发布在 `/new` 显示 `Title cannot be empty`，保留在原路由，无创建请求，exit 0。原编辑页的 body 使用 `textarea` 和无载荷的 `BodyChanged`。当前受检 Iced 帧只给 `input` 分配编辑目标，本轮证据未覆盖成功发布。
- AV 包组 69/69（0.36 s），ACE 116 导入组 11/11（0.46 s），`plan124_routes` 9/9（9.30 s）。路由参数、返回、迟到旧页输入及重打开用例改用原窗口的修订绑定点击入口。旧会话仍按原入口核迟到丢弃，当前模型证据按受检帧的类型读取。两条 NavigationMenu 继续通过。
- 原样 021 的严格 A2Vue 生成仍以 `source.age.store-runtime` 拒绝共享 Store 的场景重放（exit 1）。T-12 要接受检事件执行体和应用 Store；T-15 的 A2Vue 动作及 T-11 的 Iced 跨路由所有权仍待验。T-02 继续覆盖原编辑页的受检文本绑定及成功发布。
- SD-01 和 SD-03 更新受检动作、提交时机与宿主所有权边界。既有独立 Vue 导航动作与诊断回归通过。

日志在 `D:/autostack/plan-artifacts/plan-121/checked-navigation-*`。原窗删除/关闭 `EB8A5FC8B93CC363`、无效发布 `11B988C4B68D2825`、严格 Vue `ABE81468275975E2`、AV `DD5CD542687E2518`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 5 | from: work | to: work | status: executing | outcome: partial，T-10 与 T-15 Iced 验证通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `ad687db2`、AutoLang `9b2bb3296` | next: work，T-11/T-12 应用级所有权

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-11 Iced 应用级 Store | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `a69763bec1b384d2e634db65f601b48ce8e3051f`、AutoLang `b514c82c639ccbe1f5e507ac16113f98a10b70b1` | next_responsible_role: work，T-12

- Iced 按应用挂载、实例槽及已解析的 Store 声明持有值。独立受检程序交换拥有的数据并重建目标类型索引。页面在 `Init` 前读入当前 Store，成功的帧接受写回，版本变化时刷新同一应用的其他消费者。
- V-07 通过两页 Tally 的生产路由入口。A 页的受检帧点击把 Store 和页本地计数从 0 改为 1，外壳立刻读到 Store 值 1，B 页挂载及 `Init` 读到 1，返回后 A 页新挂载的本地计数恢复 0 而 Store 保持 1。
- V-08 同时挂载两个同名 Tally 应用。第一应用的写入未改变第二应用。离页后的旧输入被丢弃，关闭并重开得到新会话和初态，第二应用仍能独立提交。AV 对照用实际线程撤销在途 mount lease，并通过另一个受检转换推进版本。两种情况下旧候选均被具名拒绝，Store 和本地状态回滚。动态文本列表、标量、原 021 的列表记录及可选记录均走受检查路径。
- 原样 021 的 Iced 窗口筛选 Rust 后进入 `/post/6` 并返回。外壳及当前页面均呈现 `st_category = Rust`，返回时新首页仍读到 Rust，三份窗口收据均 exit 0。点赞与确认删除在实际 HTTP 入口出现，删除后回到新首页且外壳按 Rust 数据刷新为 `1 articles`。原编辑页成功发布仍归 T-02，A2Vue 应用级 Store 和受检动作归 T-12/T-15。
- AV 包组 70/70（0.36 s），`plan124_routes` 9/9（8.58 s），`plan116_av_app_host` 5/5（0.72 s），`plan116_av_app_http` 5/5（0.84 s）。保留同包非路由、等待回报、关闭取消、两条 NavigationMenu 和路由参数回归。SD-01 至 SD-03 记录 Iced 实际所有权、受检值布局与提交条件。

日志在 `D:/autostack/plan-artifacts/plan-121/t11-*`。原窗口详情 `035060F8A735CCB0`、返回 `C6C51C84FA1CB6F2`、点赞删除 `CCC21475EF9C8E05`、AV `1BDE12B9B67EFF87`、宿主回归 `0D2915C7BE114680`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 6 | from: work | to: work | status: executing | outcome: partial，T-11 Iced 所有权通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `a69763be`、AutoLang `b514c82c6` | next: work，T-12 A2Vue 应用级 Store 与 T-15 Vue 受检路由动作

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-12 A2Vue 应用级 Store 和 T-15 受检路由动作 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `29d9ff0e4399cbd283816fc518e2ce6c76f5ac9a`、AutoLang `046c9c327015518940c1a42afb019826bfa7ff82` | next_responsible_role: work，T-02

- 严格生成按包模块和 Store 声明选择受检事件执行体。应用外壳在 AutoStoreContext 生命周期内持有共享值，页面建立独立运行时资源。已验证帧和 Store 提交后执行导航，旧式共享 Store 场景重放的具名拒绝保留。增量入口识别已内嵌的纯 Store 模块，避免另走旧 API 导入检查。两侧诊断与旧独立导航继续兼容。
- V-07、V-08 的 Chromium 计数器走实际生成的 App 和 Router。两个同名应用在同个页面内同时挂载。A 的页面写入后外壳和 B 路由页读到 1，返回 A 后页面局部值为 0。另一个应用保持隔离。已卸载页和已卸载应用的旧按钮重新触发均无写入，重挂恢复初态，另一应用仍可继续写入。
- 原样 021 严格热生成 0、Vite 生产构建 0（1.71 s），原输入保持冻结。Chromium 通过实际 `auto run --render vue --server vm` 后端，完成 Rust 筛选、动态进入 `/post/6`、离页中止待完成的实际详情请求、重新进入及返回、点赞与删除。真实 GET、POST、DELETE 均 200。删除后返回新的首页且计数变为 1，空标题发布留在 `/new`，浏览器无脚本错误。成功发布仍由 T-02 接通双端文本输入，随后走 T-03/T-06 验收。
- 原样浏览器将上游缺口定位到受检记录列表的 owned 文本、if 值写入的隐式转移、动态值的空值比较及无请求体 DELETE。三类上游所有权修复经真实 Node 回归，分别覆盖列表条目在创建函数返回后的可读性、两个 if 分支和空值检查后继续取动态字段。路由消费者接受原编辑页的 textarea 渲染，正文和标题写回仍待 T-02。
- A2X TS 运行组 15/15（0.58 s），片段组 7/7（0.44 s），`plan124_routes` 9/9（10.96 s）。Gallery 使用原冻结 `public/icon.png` 补齐生成目录后，Vite 生产构建通过（34.85 s）。原页 Chromium 键盘打开、方向键、Escape、链接激活、返焦和路由卸载均通过（1.248 s）。SD-01 至 SD-03 记录实际接线。

日志在 `D:/autostack/plan-artifacts/plan-121/t12-*`。原样严格生成 `BF054F9D0217BC63`、Vite `7D2DFCF2C31C57EA`、原样浏览器 `C5EB71CCA3609C78`、Tally 浏览器 `48A946634489DD83`、Gallery 浏览器 `444DAC4354EE292E`、A2X `68F33099619F3F6C`、路由回归 `73C9D5C11DD4C827`、最终工具 `1D9B056309439C2C`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 7 | from: work | to: work | status: executing | outcome: partial，T-12/T-15 已通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `29d9ff0e`、AutoLang `046c9c327` | next: work，T-02 原编辑页双端文本输入及成功发布

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-02 原样 021 受检文本和发布 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `6e482ee0728933206504fe95685ba58781c0ba72`、AutoLang `a6bad09e0bd35ae9c535a8b65697c8ace7810597` | next_responsible_role: work，T-03

- AGE 将 `input`、`textarea` 的直接可变文本字段绑定与单位 `oninput` 回调编成一次受检更新。回调读取已写入的状态。保留显式文本载荷路径和原单位消息。Iced 多行缓冲随原生编辑控件的树状态释放，键盘编辑经受检文本队列提交。Vue 通过受检行协议接收文本。
- Chromium 的首轮真实写入抓到回归。标题、作者、摘要和正文正确，分类却来自共享 Store 的 `All`。修复后，页面本地字段按其声明解析，`.store.category` 仍访问应用 Store。AV 回归用两个受检页和同名计数字段核对参数转发、共享提交及回滚。原 `editor.at` SHA-256 为 `B265BE9A7FC337B5A9B072FC744C5B289CB1F53EC876B77C41FED244D957BD58`，`blog_store.at` 仍为 T-10 的冻结值。
- Iced 用原 `src/front/app.at` 实窗执行。空标题点击留在 `/new` 并产生校验。最终构建的发布回放经同一受检事件入口填写标题、作者、摘要和两段正文，真实 POST 后返回列表，再打开 `/post/7`。外壳显示 7 篇，编辑页旧会话已关闭，窗口呈现 217 帧，exit 0。该收据的当前页帧摘要仍取外壳帧，T-03 需要用正确的页面帧或布局入口核对原详情文本和完整退出。
- A2Vue 严格生成、Vite 生产构建和实际 AutoVM 后端均通过。Chromium 验证空标题和空正文各自留页，输入清除对应校验。POST 及响应逐字段匹配，分类为 `Rust`，正文保留空行。返回列表显示 7 篇并打开 `/post/7`，详情显示原题名、作者与两段正文，页面脚本错误为零。原服务退出后确认测试端口已释放。

| 验证 | 准备 | 执行与结果 |
|---|---|---|
| AV `plan981_age_package_av` | 构建 53.79 s | 71/71（0.49 s），含新增的单位回调写回与显式事件对照、扩大后的同名 Store 回归 |
| Iced 宿主与原 Gallery | 测试构建 4 min 21 s | `plan124_routes` 10/10（10.92 s），`plan116_av_app_host` 5/5（0.48 s），`plan116_av_app_http` 5/5（0.60 s） |
| Iced 新增键盘用例 | 复用同一个已构建测试程序 | 1/1（1.02 s）。两次挂载从各自空值接收中文和 Enter 换行，点击聚焦时没有文本提交 |
| 原样 021 双端发布 | 两端工具构建 3 min 12 s，严格 Vue 生成约 48 s，Vite 2.10 s | Iced 窗口请求日志跨度约 15.7 s，Chromium 最终回放进程 4.59 s，均 exit 0 |

证据在 `D:/autostack/plan-artifacts/plan-121/t02-*`。AV `D75FB79F3749FCDD`、宿主回归 `7F2080D456995220`、键盘用例 `9083119399812EC5`、原 Iced 发布 JSON `A2EC14671DE039A1`、空标题 JSON `2D3C9D6D69A4D451`、Vue 严格生成 `327EA712581FAE74`、Vite `8898C1FB203CA3D6`、原浏览器 `2A709F14CC756201`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 8 | from: work | to: work | status: executing | outcome: partial，T-02 原编辑页双端发布通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `6e482ee0`、AutoLang `a6bad09e0` | next: work，T-03 原样 Iced 的页面帧、失败恢复与退出，随后按原交付顺序

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-03 AV/Iced 原样项目验收 | outcome: pass | review_scope: av | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `d1e284263d5eef5d55c8c8b90b89fc15328dc60f`、AutoLang `a6bad09e0bd35ae9c535a8b65697c8ace7810597` | next_responsible_role: review，T-04

- 修复 `NodeDesktopBridge::evidence` 的外壳帧误报。各 bridge 按自身会话取帧，关闭的 bridge 无活动帧。Iced 记录路由页的原激活控件，返页时只在新帧仍提供同一调用及实参时发出返焦请求。原 021 返回 Rust 列表命中原卡，确认删除后未把焦点交给顶替该位置的卡。原生布局回归将守卫焦点操作落到实际控件，用 Enter 重新进入原详情。
- 原窗口从冻结 `src/front/app.at` 启动并使用原应用的有作用域后端。首页 6 张卡，Rust 筛选剩 2 张，首卡进入 `/post/6`。逐页帧核对外壳仍在、详情题名、作者和 3 段正文。点赞 12 → 13 → 12，筛选在返回后仍为 Rust。确认删除后剩 5 张且原卡消失。T-02 空标题留页实窗证据继续适用。最终发布回放返回 7 张、新卡置顶，详情 `/post/7` 的标题、分类、作者、摘要和两段中文正文均匹配。
- 原后端返空的 `/post/999` 显示 `Article not found`，原 Back 控件仍可返回列表并重进有效详情。相邻受检 HTTP 宿主回归先切断首次连接，原 catch 显示失败状态，同一挂载从作者的 Reload 控件请求同一端点并读取 3 项。原 021 显式关闭后外壳、详情和活动帧均已释放，迟到事件被拒。另一路先删除再关闭重开，恢复 6 张原始卡。相邻宿主对照关闭时有待回复工作，验证取消且没有发布旧回报。原 Gallery 的 Iced 键盘和卸载在本轮路由组重放，原真实窗口关闭收据沿用 §9。

| 验证范围 | 准备 | 执行及结果 |
|---|---|---|
| 原 021 Iced 实窗 | `cargo build --locked --offline -j2 -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window`（2 min 46 s） | 最终 10 次窗口均 exit 0，运行至证据落盘合计 58.568 s。首页 2.169，单次点赞 5.230，返页 8.950，空详情 5.578，恢复 5.869，确认 3.677，删除 5.706，重开 8.445，关闭 3.876，发布 9.068 s |
| 路由及受检 HTTP | `cargo test --locked --offline -j2 -p auto-ui-runtime --features ace-bridge --test plan124_routes --test plan116_av_app_http -- --test-threads=1`（最终测试准备 36.47 s） | 路由 10/10（10.35 s），HTTP 5/5（1.14 s）；原 Gallery 路由用例使用冻结项目 |
| 扩展的既有用例 | 复用同一测试程序，使用各自的 `--exact` | `av_package_routes_preserve_owner_across_navigation_and_reopen`（0.88 s）加独立页面帧和返页 Enter；`a_backend_that_does_not_answer_recovers_on_the_authored_reload`（0.35 s）加同端点重试 |

首次批量回放的发布窗口提前关闭，未生成快照。独立重跑完成（12.445 s），缩短脚本间隔后最终重跑 9.068 s。发现和清理未单独计时，测试未新增永久用例。原输入保持 T-01 与 T-02 冻结身份。证据在 `D:/autostack/plan-artifacts/plan-121/t03-*`。最终路由及 HTTP `7B8D8365775AAB6E`，真实返页 `81C809A2FA61B704`，Enter `4DDD2D13603BCFFF`，HTTP 重试 `F187A35DA981B600`，真实恢复 `C5011C438E252423`，删除 `3DFB5587A4BBFDBC`，关闭 `60F8840D539E176E`，重开 `358FE393671B8857`，发布 `2B0E34BF22B9948D`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 9 | from: work | to: review | status: executing | outcome: partial，T-03 原样 AV/Iced 通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `d1e28426`、AutoLang `a6bad09e0` | next: review，T-04 AV 阶段独立复核，整计划仍保留 T-05、T-06、T-07、T-08

2026-11-25 stage: review | review_scope: phase / AV | reviewer_context: 当前实现会话，以冻结输入、Git 差分和重新执行的产物复核 | plan_id: PLAN-121 | plan_revision: r3 | outcome: needs_fix | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | reviewed_commit: AutoUI `d1e284263d5eef5d55c8c8b90b89fc15328dc60f`、AutoLang `a6bad09e0bd35ae9c535a8b65697c8ace7810597` | base_commit: AutoUI `0d34616636b09ca2da87c9d36f6ae25009f0d954`、AutoLang `04391169d1df98caf0415cbe2d79ff3fba9c8958` | next: work，T-11、T-03 的 T-04-F01

- **T-04-F01 · P1 · AC-02、AC-07 · T-11、T-03。** Iced 实窗在同一 bridge 仍打开时再次执行公开的 `reopen`，随后 `close`。本轮准备好的 `ace_node_desktop_window.exe --project <冻结 021>/src/front/app.at --instances 1 --hold-ms 20000 --min-frames 8 --script "40:pageclick:0:2,130:reopen,210:close,225:late" --evidence <输出>` exit 0。回放结束时根和路由均为空，宿主会话 1 却仍为 `closed: false`。会话 2、3 已关闭。对照在第 100 tick 先关闭，再执行同样的重开及关闭，会话 1–4 全部关闭。已定位到 `open` 在活动时可走 retained frame 并创建新的宿主 session，`open_lane` 覆盖当前 session ID，最终关闭只回收新 ID。旧 host lane 的重复开启边界在基面即缺少检查，本计划加入的应用 Store 所有者也在此前被重新设置。修复必须保证重复打开被具名拒绝并保留原 shell、页面和 Store，或完整替换并释放旧挂载。用最小 Store 路由夹具及同一原样 021 命令确认最终没有活动旧会话、Store 具备预期身份、第二个独立应用保持可用，以及正常关闭再打开仍得到新初态。
- **AC-01 通过。** 冻结 021 的 `pac.at`、三个页面、外壳、Store、后端 API 与种子数据共 8 个文件，SHA-256 和 AutoUI 工作树原文件逐一一致。Gallery 使用 AutoOS `cdb4883812229576b1f21e6124cd900bfad7c630`，原菜单源码和 `icon.png` 分别为 `7C9C26A169D76E3D559E3596BB6AFBE1AD7356DF2414D82119170F0C22A0084C`、`AE92E43B43B2B8229A8A9E59853357DA2F7BD2A3A017D791963DFA227DCEA7B0`。
- **AC-02 部分通过。** 原实窗收据逐页复核种子、筛选、详情、编辑、点赞、删除、返回和正常退出。独立补测 `40:navigate:/post/nope,130:click:0:0,220:pageclick:0:5`。无效参数得到包含 `id`、`nope` 的路由诊断，外壳仍能回到列表并打开 `/post/6`。Gallery 原页键盘、返焦和离页拒绝通过。受检宿主的断线重试及待回复时关闭通过。重复打开见 T-04-F01。
- **AC-06 的 AV 部分通过，AC-07 的 AV 部分通过到单次正常挂载。** `plan116_store_import` 核对导入与负例，路由回归核对正常同级和诊断。Tally 的两个同名应用、切页重挂、旧事件拒绝及正常重开初态均通过。重复打开的资源纪律待修复。
- **AC-08 的 AV 部分通过。** 复跑存在性与成员写回的源码反例、AV 原样形态以及文本字段保留。A2X TS 既有阶段收据保留原身份，随 T-07 终审。AC-03、AC-05 及整计划的 AC-04 分别待 A2Vue 实跑、附属门和最终复审。

规范源输入以 `master` blob 标识。AutoUI 的路由 `fc7d953a`、组件所有权 `ca9fd873`、受检组件 `2be75da3`。AutoLang 的 `m2-age` 为 `ae10e2b8`、`m2-autoui` 为 `b4fe7e97`、语法合同 `6dc0be77`。审阅两仓实际候选规范差分，SHA-256 前 16 位 `7A3FA1E9DF855F7B` 和 `E4164A338F51D216`。SD-06/07 补记已存在的规范候选。T-04-F01 修复后校验打开失败和关闭规则，再冻结可交的 AV 规范。T-05 受影响组门、主线核验和 W1 收据仍待进行。

| 本轮复核范围 | 准备 | 执行结果及时间 |
|---|---|---|
| 已准备的 `plan124_routes` 正反控，共 6 次精确选择 | 复用 T-03 debug 程序与冻结 Gallery | 6/6。Iced 多行 1.200 s，原菜单 5.951 s，原后端 0.695 s，Store 隔离 0.800 s，返页 0.855 s，Vue 链接邻接 0.350 s |
| 已准备的 `plan116_av_app_http` 及 `ace-av/plan981_age_package_av` 精确选择 | 复用 T-03 和 T-02 对应的 debug 程序 | HTTP 2/2（0.437、0.208 s），AV 5/5（0.274、0.095、0.155、0.060、0.160 s） |
| 当前 AutoLang `ace-core --test conformance` | `--no-run`（19.06 s） | Store 绑定和可选记录 11/11（进程 0.652 s），连续标签与空白反例各 1/1（0.222、0.094 s） |
| 原 021 Iced 实窗独立复核 | 复用 T-03 debug 窗口和原后端 | 参数拒绝后恢复通过（6.269 s）；重复打开遗漏旧会话（5.455 s）；先关闭再打开对照通过（5.687 s） |

本轮无新增永久用例。发现和清理未单列，所有已执行的新义务复核样本均小于 10 s。AV 精确回归 `8967C75C9C49492E`、当前 Core `70B2ED9DDC0F4E6B`、实窗参数 `99185645F0C5C5D7`、重复打开 `097401488BF96B64`、正常重开对照 `B796250F6DC2D992`。原始证据在 `D:/autostack/plan-artifacts/plan-121/t04-*`。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 10 | from: review | to: work | status: executing | outcome: needs_fix，T-04-F01 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `d1e28426`、AutoLang `a6bad09e0` | next: work，修复 Iced 的重复打开后旧会话残留，复核 AV

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-04-F01，T-11/T-03 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `a777114cef10d913826c6a2ea02e5270693dabbe`、AutoLang `a6bad09e0bd35ae9c535a8b65697c8ace7810597` | next_responsible_role: review，T-04 复核修复

公开 `open` 及 ASE 延迟显示入口先检查 bridge 是否仍持有显示会话。重复打开返回 `ace.desktop.session-already-open`，检查发生在建立应用 Store 所有者、挂载页面和调用 `ui_open` 之前。保留原会话及队列，正常关闭后允许重新打开。SD-01 候选规范已随实现提交，主线规范走阶段合入。

原样窗口复放 T-04-F01 的相同脚本。修复前 exit 0 时仍有会话 1 活动。修复后只建立原有的两个会话，重复操作具名拒绝，关闭时两者均释放，迟到事件被拒。继续活跃操作的对照保留原 shell ID 和 2 篇 Rust 文章，新路由仍进入 `/post/6`。先关闭再重开能挂载新的 shell 和页面，最后全部释放。单独核对重开后的新应用呈现 6 篇原始文章。Tally 回归在应用 A 写入后重复打开，核对原 shell、原页面和 Store，随后完成切页写回及关闭。应用 B 保持可用，A 正常重开得到新初态。

| 修复验证范围 | 准备 | 执行和结果 |
|---|---|---|
| 原 021 Iced 窗口，`t04-fix-replay.ps1` | `cargo build --locked --offline -j2 -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window`（49.92 s） | 4/4，重复及关闭 6.975 s，拒绝后导航 5.420 s，先关闭再重开及关闭 5.459 s，新初态 3.902 s |
| `plan124_routes` 精确选择 | 同一 source-bound debug 测试准备 31.99 s，含 ASE 目标 | 扩展既有应用 Store 测试 0.731 s，既有 owner/焦点/reopen 测试 0.725 s，2/2 |
| `ase_clock_lifecycle` 精确选择 | 复用前述准备 | 隐藏/恢复 0.718 s，迟到工作拒绝 0.258 s，2/2 |

本轮无新增永久用例。测试执行复用已准备的 provider，发现与清理未单列。T-04 复核中的其他 AV 证据未受入口守卫影响。证据在 `D:/autostack/plan-artifacts/plan-121/t04-fix-*`。定向回归 `318FF907EC369A3F`、实窗脚本输出 `F84C770844563772`、原反例修复 `67C9723662595729`、继续导航 `D55A34BF4BBA563E`、正常重开关闭 `71E7F32AC88EC22A`、新初态 `315A47695B7FBB25`（SHA-256 前 16 位）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 11 | from: work | to: review | status: executing | outcome: partial，T-04-F01 已修复并复放 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `a777114c`、AutoLang `a6bad09e0` | next: review，T-04 AV 修复复核，核定 AV 交付范围

2026-11-25 stage: review | review_scope: phase / AV | reviewer_context: 当前实现会话，按提交差分、冻结输入和重新执行的观察独立核证 | plan_id: PLAN-121 | plan_revision: r3 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | reviewed_commit: AutoUI `a777114cef10d913826c6a2ea02e5270693dabbe`、AutoLang `a6bad09e0bd35ae9c535a8b65697c8ace7810597` | base_commit: AutoUI `0d34616636b09ca2da87c9d36f6ae25009f0d954`、AutoLang `04391169d1df98caf0415cbe2d79ff3fba9c8958` | next: merge，T-05 AV 阶段合入

- **T-04-F01 关闭。** 两个进入 `open_lane` 的入口均在首次变更之前调用 `require_closed_lane`。原样 021 的原脚本 exit 0，只有原外壳和首页两个会话，两者关闭且晚到事件被拒。独立补测在 `/post/6` 已挂载时重复打开。仍用原外壳返回 Rust 列表，计数留在 2，原文章控件收到返焦请求。正常关闭再开对照 exit 0，有新会话且最终四个会话均释放。Tally 两同名应用复验了写入后的重复打开、原 Store 保留、另一应用隔离和正常重开初值。ASE 隐藏后恢复仍可打开新的显示 lane。
- AC-01、AC-02、AC-06 的 AV 部分、AC-07 的 AV 部分及 AC-08 的 AV 部分通过。前轮 T-04 已核的原项目、Gallery、参数拒绝、HTTP 恢复和取消、AGE 正负控收据继续适用。修复生产差分仅涉及桌面开窗入口，编译器、路由提交、浏览器执行和冻结源码未变。阶段 AC-04 收据通过。AC-03 中仍待的原项目 A2Vue 整体验收、AC-05 的落主证据及最终 AC-04 继续按 T-05 至 T-08 执行。
- 候选 AutoUI 规范整体差分 SHA-256 前 16 位为 `585EB5648721EEB2`，路由规范新 blob 为 `d0a788423e07992c95ad7ca67fc0e80ef93f0051`。其余规范输入及 AutoLang 差分 `E4164A338F51D216` 沿用前轮 T-04。AV 阶段落实 SD-01/02 的桌面路由、Store 和关闭规则，SD-03 的共享包面与 AV 接缝，SD-04 的 Iced 菜单、受检文本和资源行为，以及 SD-05 至 SD-07 的共享语言规则。W1 的 `021-blog-viewer` 与 `navigationmenu` 实际行交 `docs/specs/ace-migration/m2-autoui.md` 的 UI-W1-AV 接收节。整计划的 A2Vue 交付声明随 T-08。
- T-05 以本收据绑定的 AV 实现为阶段范围。AutoUI 纳入 Iced 宿主、包会话、菜单、文本编辑、后端及共享路由装配。AutoLang 纳入语法与嵌入数据、Store/Option/文本/导航投影、AV 执行与已受检的规范。A2Vue 专属生成、工具、Store 上下文及 A2X TS 专属发射留同组工作树。混合提交须按实际依赖抽取。共享的 `append_contract` 签名变更需要现有 SFC 入口的对应适配，AV 测试中的 A2Vue 专属断言随下一阶段。抽取后的候选以源差分核等价，任何额外语义变化回到 work/review。阶段门在两仓落主前执行。AutoLang 固定组为 `ace-source`、`ace-syntax`、`ace-av`、`ace-lowering`，边界按候选实际差分复核。AutoUI 核 `ace_node_desktop`、`plan124_routes`、`plan116_av_app_host`、`plan116_av_app_http`、`plan117_viewer_backend` 与 ASE 受影响入口。落主、规范核验和 W1 收据待 T-05，保留 Plan 与同组工作树。

| 本轮复核范围 | 准备 | 执行和结果 |
|---|---|---|
| 原样 021 Iced 实窗 | 复用修复提交的 debug 窗口、已准备 provider 和冻结原项目 | 3/3。原反例 5.737 s，活动详情独立对照 6.470 s，正常重开 5.481 s |
| `plan124_routes` 与 `ase_clock_lifecycle` 精确选择 | 复用修复提交的 debug 程序 | 2/2。双应用 Store 0.932 s、ASE 恢复 0.471 s |

本轮无新增永久用例。发现、清理未单列，未执行阶段合并门。实窗口输出 `382EFAEB77C46538`，三份 JSON 为 `C5178DDA5470DD78`、`A65DE617C610D8B8`、`5739F826A7977615`。精确回归 `4F6569CFB900E0C4`（SHA-256 前 16 位，`D:/autostack/plan-artifacts/plan-121/t04-review-*`）。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 12 | from: review | to: merge | status: executing | outcome: pass，T-04 AV 阶段复核 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `a777114c`、AutoLang `a6bad09e0` | next: merge，T-05 AV 阶段交付与 W1 收据

2026-11-25 stage: merge | review_scope: phase / AV | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05 阶段候选已抽取，回归门待验 | outcome: partial | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `codex/plan-121-av` | phase_candidate: AutoUI `f564246b334d3a1f30ac53aceb68c4467bff1a88`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | next: merge，运行阶段门并核定落主

- 同组原分支 `plan-121-dev` 继续保留两仓复核提交。AV 候选抽取 Iced 实现和共享依赖，A2Vue 专属生成、工具、Store 上下文、测试断言和 A2X TS 变更留在原分支。AutoUI 仅在原有 SFC 入口传入 `BackendTarget::Scoped` 适配共享接口，延续原入口行为。AutoUI 候选以 `c30ef8042e7def9f06277b30ec9d8acb7b9ae347` 为父提交，从 `ed7356e7` 到 `f564246b` 的 `range-diff` 等价。复核源码与提取候选的边界差分为 `t05-av-ui-projected-vs-reviewed.patch`，SHA-256 前 16 位 `A2889754EE8179BD2`。
- AutoLang 的 AV 源码抽取从 `627bd6c285bfd842940145e1d3ff267b951ec81f` 重放到主线 `3cca8d352a875fff8d8529bb15be95844fe8e64e` 后成为 `a37403f6f175bbf84c99dc7e2060162455b27fbb`，`range-diff` 等价。候选另纳入 W1 的 021 与原 Gallery NavigationMenu 两行，以及按合并后语法重生的嵌入数据。八个 profile 中只有 `auto` 和 `aac` 变化，AGE 包面与余下五个 profile 和复核版一致。规范候选已按 SD-01 至 SD-07 的 AV/共享条款收窄。
- 用 `scripts/fixed-tests.py ace-source ace-syntax ace-av ace-lowering --select-only` 核实四组选择及各自的工具前置，清单 `027C0268E92CE022`。语法生成 debug 准备 25.40 s，机器占用等待 4.403 s，生成 profile 对照 `57D68B3511E1C4389`。统一门首次等待 56.748 s 时 PLAN-115 的 `p115_diag` 编译仍活动。PLAN-110 的桌面窗口链接也在本轮占用观察中出现。017 的常驻后端已有应用进程，属于运行中的服务。阶段门排队脚本在检测到构建空闲后执行语法身份独立用例、四组 debug 显式准备，再用准备好的 manifest 执行。此时排队脚本已确认活动，执行会话 `70462`，进程 `1140348`，启动记录与输出前缀 `D:/autostack/plan-artifacts/plan-121/t05-language-*`。恢复时先检查同一会话和输出，再决定下一步。
- 等待空闲 121.133 s 后，`aac1046_grammar_data_identity_binding` 通过（0.27 s，准备 29.46 s）。四组 debug 准备 524.960 s，配置 SHA-256 `a560d21924cbef243572962499fb7a0eff661b1614767a469118ec3009df8a5f`。准备与运行的源状态同为 `a39b4515d17d6b8fbd72d6031f95b01d3a4e19dab0cc50ffa25a9cc478932605`。`prepared.json` SHA-256 `1694689561b8cc6dec5e431de72c097166908914934a7b6e28df8945d829f21b`。
- `cargo t ace-source ace-syntax ace-av ace-lowering --run-prepared` 运行 107.967 s，原门 FAIL，`results.json` SHA-256 `882b8fdafc8e2e5693badbba77e5ddc424a9f6f8b90eb095341aaa829b64907b`。`ace-source` 1100/1100，`ace-syntax` 162/162，`ace-lowering` 9/9，`ace-av` 1800/1816。当前阶段的 13 个新增 `p121_` 用例全过，0.103–0.843 s。AV 的 15 项 `c_provider_1125`、`py_lane_probe_1094` 报 `foreign.prepared`。`ace-av` 所用 manifest 未选择 `av-providers`。余 1 项为已登记的 `sys_d01_d06_1064::v02_d06_spawn_with_output_av`，报 `ExecutionWall`，与 PLAN-1139 D-1139-PARALLEL-SPAWN-WALL 的隔离前诊断相同。已排队显式准备 C/Python 提供器，串行重放原归档中的这 16 项，保留原全组结果。执行会话 `92125`，进程 `137152`，`t05-language-av-replay.ps1` SHA-256 `c5a770b5de1916de378321c8a9f44cb839c998aa8b93a3d0011d4a556a92ab11`。
- AutoUI 阶段门已核实两仓候选身份并开始构建，执行会话 `43626`，进程 `1287352`。依次准备两个实窗程序和 UI980/F0 提供器，然后运行六个宿主测试目标，最后串行重放原 021 十种场景及重复打开四种场景。`plan124_routes` 使用原 Gallery。执行脚本 `t05-ui-gate.ps1` SHA-256 `911b2947ccbd43227f790503d586392af7be92f0b632ff473a2bf71392eb92b8`。复放先等此会话结束，恢复时跟踪 `t05-ui-runner.log` 和 `t05-av-replay-runner.log`。两仓主检出分别有 2 和 15 条外部文档路径，已核对与阶段落点无交集。阶段门、两仓合入和 W1 规范落主仍待核验。整计划保留执行状态及同组工作树。

2026-11-25 stage: merge | review_scope: phase / AV | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05-F01 | outcome: needs_fix | phase_candidate: AutoUI `f564246b334d3a1f30ac53aceb68c4467bff1a88`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | next: work，补齐 AV 抽取的现有 SFC 编译适配

- AutoUI 阶段示例准备 54.490 s、退出 101，尚未执行 UI 用例。`t05-ui-examples.log` SHA-256 `b015a0a70b5f2a552741e4ad6950033ef80c34753cae21eff3087ebc99f4ae9d`。`ace_package_sfc.rs:366` 仍以两参数调用共有 `prepare_page`（E0061），`:469` 的旧降级检查漏掉新增 `ComponentStmt::Navigate`（E0004）。两项均为阶段抽取时遗漏的旧 SFC 编译依赖，完整计划分支已有对应适配。
- 回修范围限定在 AV 候选中的两个调用边界。`generate_route_file` 以旧 `prepare_page` 内部本来调用的 `package_candidates` 提供候选，保持原 SFC 装配路径。旧降级分类给受检 `Navigate` 返回 `navigation`，与已复核完整分支一致。继续保留 A2Vue 路由、共享 Store 和控件生成专属改动至 T-06。修复后重新编译、复核切分差额，在 T-05 重跑 UI 宿主门。AutoLang 候选仍绑定原固定组归档，其 16 项隔离复跑排队继续。两仓阶段实现和 W1 规范尚未合入。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 13 | from: merge | to: work | status: executing | outcome: needs_fix，T-05 阶段切分遗漏两个现有 SFC 编译依赖 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `f564246b`、AutoLang `5b38b9b84` | next: work，T-05-F01 定点回修，保留语言隔离重放

2026-11-25 stage: work | review_scope: phase / AV | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05-F01 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `codex/plan-121-av` | base_commit: AutoUI `f564246b334d3a1f30ac53aceb68c4467bff1a88` | code_commit: AutoUI `c5354cd956974d61da210bdb6eb9323443a8f34a` | dependency_revisions: AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | next: review，核验阶段修复和原冻结范围

- 仅修改旧 SFC 的两个接缝。`generate_route_file` 传入 `package_candidates(&unit.source)`，与主线旧 `prepare_page` 自行取候选等价。平面回放检查将 `ComponentStmt::Navigate` 归类 `navigation`，与已复核的完整分支同一拒绝策略。未改源码输入、受检执行或规范。两棵候选工作树干净且 `diff --check` 通过。
- AutoUI 定向控制器退出 0。等 PLAN-115 和 PLAN-110 的示例构建释放资源，等待 147.198 s。`cargo build --locked --offline -j2 -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window --example ace_hello_window` 通过（77.093 s），原 E0061/E0004 关闭。两集合 `cargo test ... --no-run` 通过（27.588 s）。`plan124_routes` 三项通过（用例 0.20、0.10、0.27 s，外层合计 4.082 s），核验已有页面发布和逐页诊断、连字符页面文件和普通 Vue 控件注册。`plan117_viewer_backend` 三项通过（用例 0.10、1.62、0.13 s，外层合计 5.273 s），核验现有 GET、POST、原查看器产物和声明式传输的端点拒绝。发现和清理未分计，无新增用例。`t05-f01-repair-runner.log` SHA-256 `d88784b979359c0bec4bf417d2448a23bdfc5542034af8b4915be1b888d0c784`，脚本 SHA-256 `9a321c165fe3cda58c3bfbb967ab7b6af5bd7d0fe4976bec13db71d3a66e4ad3`。阶段 UI 门仍待 T-05。
- 上一轮排队的 AutoLang AV 原归档重放已退出 0。Debug 提供器构建 40.579 s，产物准备 1.809 s。同一源状态、同一 AV 归档内重放 C 8/8、Python 7/7、D-06 spawn 1/1，Nextest 5.799 s，外层 8.450 s，D-06 用例 3.954 s，筛除 1833 项。`t05-av-replay.jsonl` SHA-256 `0e783d00909947794bc4f96ed9a5dd5ff3d8cf869f25241900b1b66aae11c80e`，`t05-av-provider-identity.json` SHA-256 `aa73d9f897c890af6fe6943c628202996e8134a4acc7926de473eac5256b7836`。保留原四组 FAIL 和各项原结果。最终阶段门结论由 T-05 结合 UI 回归核定。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 14 | from: work | to: review | status: executing | outcome: pass，T-05-F01 修复定向通过，语言同归档隔离重放 16/16 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `c5354cd9`、AutoLang `5b38b9b84` | next: review，T-05 阶段修复复核后重启 UI 门

2026-11-25 stage: review | review_scope: phase / AV | reviewer_context: 同一实现会话，直接对照主线、候选差分与原始结果并独立复跑现有用例 | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05-F01 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `codex/plan-121-av` | reviewed_commit: AutoUI `c5354cd956974d61da210bdb6eb9323443a8f34a`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | base_commit: AutoUI `c30ef8042e7def9f06277b30ec9d8acb7b9ae347`、AutoLang `3cca8d352a875fff8d8529bb15be95844fe8e64e` | dependencies: AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`、AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`，原 Gallery AutoOS `cdb4883812229576b1f21e6124cd900bfad7c630` | next: merge，T-05 AV 宿主门和 W1 落主核验

- 与 `f564246b` 比较仅一处文件。路由准备传入旧路径本来使用的包候选，检查列表认识 `Navigate` 并给出与完整分支一致的结构化语句分类，编译和兼容性缺口关闭。SFC 已有页面诊断、相近名称和端点负例得到复验。计划的 A2Vue 专属生成、控件、Store 数据和专属测试仍在 `plan-121-dev` 两仓原提交。原 `blog_store.at`、`detail.at` 和 `navigationmenu.at` 原件哈希仍匹配 T-04 及上游收据。
- 从 T-05-F01 同一提交显式准备的 debug 测试程序独立逐条 `--exact --test-threads=1` 重放。`plan124_routes` 的 `route_sfc_publishes_pages_and_local_diagnostics` 0.281 s、`route_sfc_keeps_hyphenated_and_underscored_page_files_distinct` 0.181 s、`iced_checked_textarea_sends_multiline_values_from_keyboard_edits` 1.042 s，三项全过，每次另筛除 8 项。最后一项通过 Iced 键盘模拟器读回两套多行载荷。`plan117_viewer_backend` 的 `declared_viewer_api_binds_typed_calls_to_the_private_transport` 0.129 s，通过并执行失配端点反例，另筛除 3 项。复用准备程序，逐项外层时间已含用例进程退出，发现和清理未分计。修复未新增用例。原始 `t05-f01-review-replay.log` SHA-256 `31dcf22bca4f6b24536f9af6a8b31801b9bf44b1623f57e70fbfb6c5b27f5984`。
- AutoLang 代码、测试与规范均未随修复变化。核实四固定组的准备及执行 source identity、一致的 AV 归档 SHA-256、四件提供器文件身份以及 16 项原失败与隔离重放逐名一一对应。原四组整跑仍保留非零及诊断。复用 T-04 的原窗行为与 AC-01、AC-02、AC-06/07/08 的 AV 证据。T-05 余下完整 UI 宿主门须以本次阶段候选为基准重跑。AC-03、AC-05 和最终 AC-04 仍按 T-06 至 T-08。
- 已核 SD-01 至 SD-07 的阶段差分。AutoUI 规范差分 SHA-256 `a3e02a251fed843c3ef998fd7886f7d5249df63e0a3343a0f0e669759de7ba29`，路由、Store、组件候选 blob 分别 `9bcc8df1`、`6a15f40b`、`d86a150b`。AutoLang 规范差分 SHA-256 `18814e0ad0c380b84bc6c186c7dfbef040925e5de7e9f1c4cc359bd8b818f349`，`m2-age`、`m2-autoui`、语法合同候选 blob 分别 `57b8b353`、`ff4535fc`、`f832efcb`。W1 接收限定原 021 和原 Gallery NavigationMenu 的 Windows AV/Iced 结果。当前为阶段通过，计划仍为 `executing`。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 15 | from: review | to: merge | status: executing | outcome: pass，T-05-F01 阶段复核 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `c5354cd9`、AutoLang `5b38b9b84` | next: merge，复用语言组并完成现行 UI 阶段门及 W1 交付

2026-11-25 stage: merge | review_scope: phase / AV | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05-F02 | outcome: needs_fix | phase_candidate: AutoUI `c5354cd956974d61da210bdb6eb9323443a8f34a`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | next: work，校正旧队列隔离用例的两个会话入口并保留原断言

- 受检工作树在当前候选，AutoLang 固定组和原归档隔离重放沿用先前同提交收据。UI 门等待 115.870 s，复核到 PLAN-110、PLAN-115 的示例构建活动。已准备示例重用校验 3.271 s，UI980 0.161 s，F0 0.855 s，六个测试目标显式 debug 准备 102.849 s。脚本 `t05-ui-gate-f01.ps1` SHA-256 `2c892e71abac964c991dc9280164499698f4c3d480c6b41d2f62460cfbfbd944`，整组收据 `t05-f01-ui-runner.log` SHA-256 `d090be2c7266df0b8ffd813d183dcac4b7953106ff71129bd704635cc673ba60`，控制器最终退出 1。测试发现和清理未另计。

| 宿主目标和运行范围 | 结果 | 测试体合计 | 外层 |
|---|---|---:|---:|
| `ace_node_desktop` 含两个实窗 opt-in | 10 通过，1 失败，1 ignored 另列 | 5.96 s | 15.013 s |
| `plan124_routes` 含冻结 Gallery | 9/9 | 12.04 s | 13.457 s |
| `plan116_av_app_host` | 5/5 | 0.76 s | 2.318 s |
| `plan116_av_app_http` | 5/5 | 0.93 s | 2.628 s |
| `plan117_viewer_backend` | 4/4 | 3.86 s | 5.639 s |
| `ase_clock_lifecycle` | 5/5 | 3.41 s | 5.434 s |
| `p107_window_deadline_fails_with_partial_evidence` 单独执行 ignored 用例 | 1/1，另筛除 11 | 1.44 s | 3.059 s |

- **T-05-F02，AC-02、AC-07、T-05。** `p980_node_desktop_lane_tag_queue_isolation_and_double_close` 在 `ace_node_desktop.rs:383` 第二次调用同一 bridge 的 `open` 时报 `ace.desktop.session-already-open`，还没执行跨会话拉取及重复关闭断言。原用例经 `403c936d` 加入，用意是测试 FFI 车道标签、显式句柄隔离和关闭后 stale，旧设置依赖单活动槽被第二次打开覆盖。现行 SD-01 和 T-04-F01 要求一个 bridge 保留其活动会话并拒绝重复打开。回修需让两个独立 bridge 各打开一个 session，保持两个句柄同时存活，并复跑原 `BAD_OP`、`BAD_SLOT`、非当前显式 `poll`、事件归属和双重 raw close 断言。单 bridge 的重复打开保护继续按 SD-01 执行。原组用例日志 `t05-f01-ui-ace_node_desktop.log` SHA-256 `e28a2bc3d9ce52ce07d3b1ae9f36d904ea5b51c218e901478c3927d4dbd8314e`。验收需定向红绿复放、复核与修复后受影响的宿主门。
- 原样 021 十种实窗全部得到了预期行为（63.532 s 外层），重复打开对照四种通过（20.911 s，窗口用例 3.847–5.758 s）。Gallery 真窗 5.866 s，94 帧，`/navigationmenu → /row → /navigationmenu` 两次菜单会话为 2 和 4，退出回收全部会话且拒绝迟到操作。原页键盘和焦点由通过的 `plan124_routes` 同输入控件及 AccessKit 验证。保留原证据 SHA-256，021 `1b3ebf3c233397f44760fc2e8f2e63d5bdf76d7529c559508f05d1e70950e1ce`，重复打开 `ccbc83455de2a0245753821d18a7e4bbaad79470b8707fd3653df551a6b2ddca`，Gallery `1afec504e771afff733be21a117e612e49db80eb806d6ea00b15f9e491f4104a`。
- 原 021 返回场景断言通过，外层 14.680 s 超过新场景计时上限。T-03 的同输入样本为 8.950 s，本轮其余九种为 2.691–9.131 s。保留原窗口快照 SHA-256 `d63497e149ff6728a85f764aa7f84b392d70ef64a5ee24cb40abc0c0a75d35f6`，已排队在构建和桌面窗空闲时使用同一 debug 程序与同一场景隔离复测。执行会话 `32019`，进程 `1058464`，日志 `t05-f01-return-isolated-runner.log`。两仓 AV 实现和 W1 尚未合入。主检出的 2、18 件外部文档路径和候选未相交，AutoUI 经 `merge-tree` 检查仅有计划文档提交差，AutoLang 阶段候选可快进。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 16 | from: merge | to: work | status: executing | outcome: needs_fix，T-05 队列隔离既有用例需按正确会话入口复测 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `c5354cd9`、AutoLang `5b38b9b84` | next: work，T-05-F02，跟进原 021 返回场景隔离计时

2026-11-25 stage: work | review_scope: phase / AV | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05-F02 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `codex/plan-121-av` | base_commit: AutoUI `c5354cd956974d61da210bdb6eb9323443a8f34a` | code_commit: AutoUI `bfdb2fbe6aa26182b57516d2713a0d3db0e9f519` | dependency_revisions: AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | next: review，复核旧用例覆盖及返页隔离计时

- 用原阶段准备程序对旧用例执行 `--exact --test-threads=1`，同一 `session-already-open` 处失败（exit 101，外层 0.353 s，筛除 11）。`t05-f02-red.log` SHA-256 `595d4b6ef3e2424771e983954bf81bdce840d431a85cb4e8bff5950a6d126027`。修复仅改 `ace_node_desktop.rs` 测试。首个 bridge 验证重复打开诊断且原会话仍活跃。第二个 bridge 创建独立 current 会话。保留原标签拒绝、应用计数、显式句柄 poll、事件编码和双重 raw close 断言，最后通过第二个 bridge 关闭它的会话。无新增独立用例，生产源码和规范保持原候选。
- 原 021 返页在同一冻结输入和同一 `ace_node_desktop_window.exe` 隔离执行。等待空闲 173.013 s 后，用例 8.445 s、exit 0、290 帧、`/ → /post/6 → /`，原筛选、回退点赞与返焦断言全部通过。运行程序 SHA-256 `d871b77a8a60d6fa744f2be25847b974a6a71fe7965c17c4789b27a83db57d31`，日志 `4eb72c678e83bb85b43174e9f850cab8a8bdbd3ce2f0bd211b95fded93e5354d`，快照 `48a4682fad487d59544e218451f1dc5d2179c4ae6aee6a2d0c0ad7f688da33c9`。保留 14.680 s 的整组样本。修复只改测试，原窗口程序的当前 SHA-256 已核一致。
- 等 PLAN-110 和 PLAN-115 的测试链接 227.750 s 后，单目标 `cargo test --locked --offline -j2 -p auto-ui-runtime --features ace-bridge --test ace_node_desktop --no-run` 通过（56.410 s）。复用明确准备的 UI980 提供器。三个 `--exact --test-threads=1` 用例全过，每次筛除 11 项。`p980_node_desktop_lane_tag_queue_isolation_and_double_close` 0.508 s，`p980_node_desktop_close_reopen_late_events` 0.495 s，`p980_node_desktop_counter_trajectory_and_two_instance_ratio` 0.389 s。发现和清理未单列。准备程序 SHA-256 `8f58e373eb09ad602de3909a3bec2d81d2c3c925967431a1ba83c7b223d62429`，执行日志 `177af381b78962dc2f92e048a5e4fac7097767697f0cd3177e6f5c98c93e4db7`。计划保持执行中，T-05 复跑受影响的 `ace_node_desktop` 目标，其余阶段门按代码、输入和构建身份复用。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 17 | from: work | to: review | status: executing | outcome: pass，T-05-F02 定向 3/3 和 021 返页隔离计时通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `bfdb2fbe`、AutoLang `5b38b9b84` | next: review，T-05-F02 阶段复核

2026-11-25 stage: review | review_scope: phase / AV | reviewer_context: 同一实现会话，直接复核旧用例断言和准备产物并执行精确复放 | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05-F02 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `codex/plan-121-av` | reviewed_commit: AutoUI `bfdb2fbe6aa26182b57516d2713a0d3db0e9f519`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | base_commit: AutoUI `c30ef8042e7def9f06277b30ec9d8acb7b9ae347`、AutoLang `3cca8d352a875fff8d8529bb15be95844fe8e64e` | next: merge，重跑受影响的桌面宿主测试目标并核定 T-05

- 单文件差分仅改历史 `p980_node_desktop_lane_tag_queue_isolation_and_double_close` 的测试设置和断言。用第一个 bridge 的重复打开确认具名拒绝，随后用第二个 bridge 创建合法并发会话。原来的两个错误标签状态、零提交差、显式 `poll(s1)`、`s2` 事件及重复 `raw_close(s1)` 全保留，末尾关闭 `s2`。AC-02、AC-07 的这条宿主兼容证据在现行候选通过。生产路径、验收页和六件规范候选与 T-05-F01 的已审差分相同。
- 同一准备的 debug `ace_node_desktop` 程序逐条 `--exact --test-threads=1` 重放，SHA-256 `8f58e373eb09ad602de3909a3bec2d81d2c3c925967431a1ba83c7b223d62429`。修改用例外层 0.239 s，`p980_node_desktop_bad_schema_and_abi_refuse_before_ui_effects` 0.250 s，`p980_node_desktop_close_reopen_late_events` 0.215 s，三项全过，每次筛除 11 项。复用显式准备程序，无新增独立用例，发现和清理未单计。复核原始记录 `t05-f02-review.log` SHA-256 `2b7ead55943e817d8c5dacc2bb879105a888c3e61c743f471ec44ad1b7b4e11d`。
- 检查 021 原样和隔离两份快照、当前窗口程序哈希及原 Gallery 最终快照。两个返页样本路径均为 `/ → /post/6 → /`，均观测到返焦。保留 14.680 s 的整组样本和 8.445 s 的同程序、同脚本隔离样本。Gallery 原实窗两个挂载以及全会话回收的结果仍有效。T-05 复用已通过的其余五个宿主目标、窗口复放、语法及四语言固定组和具名隔离重放。`ace_node_desktop` 目标以当前修复重新执行，含有条件的实窗以及单列的 `p107`。阶段 W1 合入、T-06 A2Vue 与 T-07/T-08 整计划交付仍待执行。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 18 | from: review | to: merge | status: executing | outcome: pass，T-05-F02 阶段复核 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `bfdb2fbe`、AutoLang `5b38b9b84` | next: merge，当前候选的 `ace_node_desktop` 及阶段落主核验

2026-11-25 stage: merge | review_scope: phase / AV | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-05 `landed`, `canonical_verified` | outcome: pass | reviewed_commit: AutoUI `bfdb2fbe6aa26182b57516d2713a0d3db0e9f519`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | landed: AutoUI `68fa69325b37cf123ef6f03328311632732c9dc5`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | next: work，T-06 以阶段主线为基面接续 A2Vue

- 在已审修复的准备程序上重跑 `ace_node_desktop`，开启两个真实窗口用例。等待 13.085 s，常规 11/11（用例 4.29 s，外层 4.313 s，单列 1 ignored），`p107_window_deadline_fails_with_partial_evidence --exact --ignored` 1/1（用例 1.34 s、外层 1.361 s，另筛 11），均 exit 0。发现、清理未分计，无新增用例。程序 SHA-256 `8f58e373eb09ad602de3909a3bec2d81d2c3c925967431a1ba83c7b223d62429`，门记录 `55898309a4129eef7df0bdcef7ad6e6cbdedd64ef2f55590fd4f4dd5e8b51074`。另五个目标复用 T-05-F02 前的 `9+5+5+4+5` 已通过结果，修复只改此桌面测试目标。阶段 UI 合计 40 个不同用例通过，原失败作为历史保留。原 021 十场景与隔离返焦、重复打开四场景和原 Gallery 原窗复用已核输入的回放。
- AutoLang 四固定组沿用同一源码状态。原运行 3,071/3,087，退出非零。C/Python 提供器显式准备后，原 AV 归档精确隔离重放 16/16，含既有 D-06 墙钟用例。同归档来源、原失败和原终态详见前述记录。嵌入语法一致性额外通过。当前候选已满足该阶段的语言和宿主验收。
- 两棵工作树 `wt-guard` 均 clean。AutoUI 在 `8282bb6f5013a79018c34ec2e04fc046d4e0fd07` 上重放阶段三个提交，`f564246b → d6d83058`、`c5354cd9 → 8d170060`、`bfdb2fbe → 68fa6932` 的 `range-diff` 全部 `=`。相对已审树只有主线已存在的 115 和 121 两份计划文档差。`range-diff` 收据 SHA-256 `8f5a7a3ab34fc7b8bf4eb392e436442a94c48f5661ea1f6c2c22ea74de226ccd`。AutoLang 候选以 `3cca8d352a875fff8d8529bb15be95844fe8e64e` 为主线基面。两主检出均 `git merge --ff-only codex/plan-121-av`，核入点相同且外部文档状态与文件哈希相等。
- 六个规范的提交 blob、主线 blob 及主检出标准化文件哈希均逐件相等。AutoUI 的 `ace-package-widgets`、`ace-route-page-loading`、`component-and-store-instances` 分别为 `d86a150b39c32ec69377c7dee5619d3f46488d58`、`9bcc8df123c51206d69723106da81d7e6d2548fd`、`6a15f40bfc31a5458418ba0b407118758faac7b8`。AutoLang 的 `m2-age`、`m2-autoui`、`grammar-contract` 分别为 `57b8b35396c61d1e3ffb5471a3766f9515d9a894`、`ff4535fc1a59bcb80de563ff0966911b59c8323b`、`f832efcb7357284f77cbc965c2c593a683fb32f4`。完整校验记录 SHA-256 `008e717afe0495d7955feb91aaa3add420ca857f2f79dcdf72779232a7da60f8`。W1 §14 的 021 与 Gallery NavigationMenu 两行已在 AutoLang 主线核对。
- 主线原 021 的八件源输入逐项与冻结副本一致。使用与落主源差分相同的准备窗口程序，在主线 `examples/ui/021-blog-viewer/src/front/app.at` 上验证点赞和关闭。等待 0.476 s，点赞 5.277 s、106 帧并打开 `/post/6`，关闭 3.860 s、65 帧并释放会话，拒绝迟到事件。外层 9.256 s，exit 0。日志 SHA-256 `511abf586315e5fbf3acc3c8bb12e87bc754730bc4e1b32756773d4a6692b561`。计划仍 `executing`，两个工作树、原 `plan-121-dev` 和材料继续为 T-06 至 T-08 保留。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 19 | from: merge | to: work | status: executing | outcome: pass，AV/Iced 已落主并登记 W1 两行 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `68fa6932`、AutoLang `5b38b9b84` | next: work，T-06 A2Vue 原项目和 Gallery 在更新基线整体验收

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-06 A2Vue 主线接续 | outcome: partial | branch: `plan-121-dev` | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | base_commit: AutoUI `ef86063216fdf7721daf64fd25d60e9c59430db7`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | code_commit: AutoUI `9f2279c74dbbdf083d2d47969c427b34347b9bb2`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | next: work，跟进新基线生成及浏览器原矩阵

- 两仓旧 `plan-121-dev` 分别保留为 `codex/plan-121-before-av`，新 `plan-121-dev` 从各自主线接续。AutoUI 的 SFC、Store 所有者、Vue NavigationMenu、工具和相关测试代码逐文件等于旧完整分支。AutoLang 的 `a2x-ts` 专属差额也与旧完整分支一致。阶段已交 Iced 队列用例、返焦、W1、文本输入说明以及主线新增语法、其他计划内容均在新树中。规范增量按 SFC 和受检 TS 行为补入，原 AV 条款保留。两树 clean。
- 新编排在计划范围内准备 021、原 Gallery、双应用 Tally 三个冷输入目录。104 件 PAC 或 `src` 文件逐项对原冻结件 SHA-256 一致，021 带原 `stylekit`、主题包和原烟测，Gallery 保持原引擎依赖相对路径。源清单 SHA-256 `6a599af9f75457743130914f32a5046ecf3f03212641b5faa6b5190184d38597`。原 Playwright 配套已按锁离线装好，实际测试待产品服务启动。
- 生成器显式 `cargo build --locked --offline -j2 -p auto-ui-tools --features ace-vue --bin auto-ui-tool` 会话 `58355`、进程 `119144`，正在等 PLAN-110 的包/窗体用例和 PLAN-1137 的固定组准备释放构建资源。串行产品控制器 `38494`、进程 `1202984` 绑定同一两仓提交和工具哈希，执行严格 `auto build --render vue --strict --gen-only`、离线依赖和 Vite 构建，Gallery 检查原页路由、两个链接、组件和原图标。脚本 SHA-256 `537a3308dd4e090cde02495d7e0d7d91286504af7cf2fb09b9af1dc19217824b`。浏览器控制器 `42987`、进程 `442056` 依次消费实际产物，执行原 021 Playwright T1–T7、T-P037、真实 VM 后端的失败/中止/返焦补测，再执行 Gallery 键盘和 Tally 生命周期。恢复先核三会话及 `t06-*` 日志。
- T-P037 的交叉检查使用前一版生成的原 021 实际 Vue 开发产物。第一次因 Vite 进程目录错误触发 Tailwind `border-border` 失败。修正工作目录后 Chromium 显示原外壳（4.424 s），但 `data-auto-theme-root` 及根 `setupState` 主题选择均读为空。此次探针未启动后端，只验证上一版主题接线迹象，日志 SHA-256 `38743b4d0a867d8556f00f26922d04768d3fc5f1347a557db01fc8aa55e55b60`。T-06 尚待当前候选、真实后端和原主题断言。若复现，沿现有主题组合与作用域接口处理后再验收。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 20 | from: work | to: work | status: executing | outcome: partial，A2Vue 接续主线，冷生成和原验收已排入当前候选队列 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `9f2279c7`、AutoLang `2c80b5bd8` | next: work，跟进 T-06 产品生成、真实浏览器矩阵及失败项

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-06 原浏览器诊断与主题接线 | outcome: partial | branch: `plan-121-dev` | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | code_commit: AutoUI `ad52039c48010494fa90b3523cd95965582a458d`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | next: work，跟进 T-P037 跨路由及失败恢复、返焦复验

- 等候当前编译资源时，用先前完整同分支工具 `b93cc704bd1e05dd8b7dcd635c5e2e51c94ccf6e0bebf80514a252352282f228` 在冻结原 021 启动真实 `auto run --render vue --server vm`。原 Playwright T1–T5 通过（8.7、3.8、3.5、5.1、3.9 s）。T6 等待进入 `/new` 的断言收到 `/#/`，T7 从 `page.goto` 超时。T-P037 在主题容器缺失处确定失败（1.5 s），和上一轮探针一致。原组 5/8、外层 180.189 s，日志 SHA-256 `962b24be877d93e198447e4147c158fb9a6d2e68abb6ec56cb14a90de9385fe9`。应用及其两个端口回收。后继补充用例排在原组之前，防止 T5 的 7 篇状态影响准备条件。
- 另用同一旧工具取六篇新实例。连接中断探针在详情观察到 `http.client: request failed` 且未显示预期回退视图，复归原页面及重试判据尚待补齐。独立返页探针确认真实详情返回 `/#/` 后原卡未获焦。待请求用例在初始 `domcontentloaded` 超时，该次未到中止观察点。旧样本外层依次 102.522、31.980、7.150 s，保留过限的诊断样本。原两端口均关闭，日志 SHA-256 `5e74b8499f59adb0615d961d74032be9cf1aed90a329903d551cbd503cca6dce`。
- `ad52039c` 用已检查的 `design` 选择器读取 shell 的本地文本字段和布尔模式，复用现有主题包和注册表。在应用容器写入 CSS tokens，根选择器与 `theme_name`、`dark_mode` 现有测试接口对接。原 `.at`、资产和测试文件保持冻结。旧构建队列三进程经核对仍处于等待且无工作子进程，因主题修复改变候选源身份而停止。单目标 `cargo build --locked --offline -j1 -p auto-ui-tools --features ace-vue --bin auto-ui-tool` 183.863 s、exit 0。工具 SHA-256 `47c36213a0845aa0a5ba7550260173c5b604affa2881524b7f23cf1fb1d6e65a`，准备日志 `ed44ab2bc94a101b7d0db5c7ebe96c28c5f855e690f1e8cb68b1f11b367f238b`。
- 当前 021 冷严格生成 10.157 s、离线安装 11.901 s、Vite 生产构建 3.118 s，均 exit 0。检查生成壳使用原字段，详情页继承外壳而无独立主题。开发产物的 Chromium 诊断读回 Solarized 暗、亮和 Auto 暗、亮的四个预期 token，exit 0、外层 41.599 s。该诊断无后端，限于基本主题读写，原 T-P037 跨路由验收仍在产品控制器内。日志 `b04182d674796219c7b67d5613367ecba472010a4543e967355d9c801466e264`。
- 最新产品生成会话 `26085`、进程 `966160`，已验证产物身份并完成 021，继续原 Gallery 和 Tally。浏览器验收会话 `67838`、进程 `442560` 等本次生成完成后消费产物。原 021 启用真实 VM 后端，按锁离线安装原 Playwright。保持 AC-03 与 T-06 未完成，先跟进同一会话和 `t06-generate-appearance-runner.log`、`t06-browser-appearance-runner.log`。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 21 | from: work | to: work | status: executing | outcome: partial，原主题缺口已修复，当前 021 产物和四个主题 token 已核 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `ad52039c`、AutoLang `2c80b5bd8` | next: work，当前候选原矩阵、返焦与网络失败恢复

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-06 原样 A2Vue 验收 | outcome: pass | branch: `plan-121-dev` | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | code_commit: AutoUI `21c1c44b6356d75582aa1e4d468bfa513e94651d`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | criteria: AC-01、AC-03、AC-06 至 AC-08 | next_responsible_role: review，T-07

- Vue 在本次 App 挂载的路由器内记录原激活入口。返回后，只对仍匹配源位置、受检动作和类型化参数的唯一控件返焦。受检路由动作所在的卡片可由键盘 Enter 或 Space 激活。离页取消页所属的请求。连接错误显示可访问提示，只有已发送的请求全为 GET 时才提供显式重试，失败的写请求可由用户再次明确发起。SD-01 记录同一合同。
- 使用 T-06 冷准备的原 021 与 Gallery 源和资产、原 Playwright，以及独立的 Tally Store 对照。本次源码修复后用 `cargo build --locked --offline -j1 -p auto-ui-tools --features ace-vue --bin auto-ui-tool` 重建工具，60.739 s，exit 0。工具 SHA-256 `B11FDECD409B663ED5BD9438F8B6C9B4E7658BD77CF060187B10E517CD8D81DB`。`auto build --render vue --strict --gen-only`、`pnpm install --offline --frozen-lockfile`、Vite 生产构建按三个入口重跑，全部 exit 0。021 分别 42.727、0.603、4.276 s，Gallery 167.778、0.622、20.674 s，Tally 7.106、0.440、3.961 s。沿用冷准备后的依赖和输入。原 021 及 Gallery 的项目文件和原用例均无改动。
- 通过 `auto run --render vue --server vm` 启动原 021 实际后端。两端口和 6 篇种子准备 12.339 s，退出并确认两端口关闭 1.586 s。原 Playwright Chromium T1–T7 与 T-P037 8/8，exit 0，外层 34.842 s。逐例 2.5、3.2、3.2、4.9、3.5、3.3、4.0、4.8 s。覆盖筛选、应用外壳内的详情页与 3 段正文、原 `ClapPost` 双向点赞、真实发布及校验、确认删除、主题状态跨路由保留。
- 补充 Chromium 回放四项均 exit 0。冻结原详情请求遭遇 `CONNECTION_RESET` 后显式重试，真实 GET 200 并恢复详情，返回列表。首次整组样本 16.322 s。隔离复验仍用同一脚本、工具和原项目，服务准备 6.465 s，另开浏览器预编译 Vite 原列表与详情模块 15.921 s 后关闭，随后独立浏览器从启动到关闭 3.394 s，产品退出及双端口核验 1.688 s。该独立复验把服务和 Vite 准备单列，保留首次过限样本。写入断线无 Retry、实际计数不变且手动点赞可恢复，7.138 s。离页取消实际待完成的详情请求，重新进入后恢复，6.971 s。原文章卡片键盘进入后返回同一卡片，4.399 s。无新增永久用例。
- Gallery 原 `/navigationmenu` 在 Chromium 使用既有 Vue 控件和两个原 `href`，覆盖键盘打开、方向键、Enter、Escape、返焦、切路由卸载及重挂关闭态，外层 4.891 s，exit 0。Tally 在真实生成 App 和 Router 核对共享状态跨路由、页本地状态重置、两个同名应用隔离、迟到页和应用事件拒绝、重挂新 Store，外层 1.929 s，exit 0。AutoLang 两份 A2X TS 文件逐 blob 与 T-02 完整通过分支一致，结合本轮原样点赞及两个阶段的受检运行证据复用 V-10、V-11。已交 Iced 行及同树 AV 证据继续按 T-05 收据复用。
- 原始材料在 `D:/autostack/plan-artifacts/plan-121/t06-edge-*`。SHA-256 前 16 位为严格生成控制器 `A3F56C4BBF30A181`，原 Playwright `65E8A0EA8AFD2F53`，021 浏览器控制器 `00EB787763A113FD`，隔离重试控制器 `980D4EC052CA2A80`，写入保护 `31252FF1963D9B63`，离页请求 `675D4CEB220D453D`，返焦 `6D082F66A796F606`，原 Gallery `4E0F03750D3CFD20`，Tally `48A946634489DD83`。两仓候选 clean，T-07 核验最终源与证据，T-08 负责 A2Vue 合入、登记与归档。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 22 | from: work | to: review | status: execution_done | outcome: pass，T-06 原样 A2Vue 产品与补充行为验收通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `21c1c44b`、AutoLang `2c80b5bd8` | next: review，T-07 最终复核

2026-11-25 stage: review | review_scope: final | reviewer_context: 同一实现会话，直接重核原产物与提交并追加反例 | plan_id: PLAN-121 | plan_revision: r3 | outcome: needs_fix | checkpoint: T-07-F01 | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | reviewed_commit: AutoUI `21c1c44b6356d75582aa1e4d468bfa513e94651d`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | base_commit: AutoUI `ef86063216fdf7721daf64fd25d60e9c59430db7`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | dependencies: AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`、AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`、Gallery AutoOS `cdb4883812229576b1f21e6124cd900bfad7c630` | next: work，T-06 定点回修

- **T-07-F01，AC-03、AC-07，T-06。** 在源冻结的双路由 Tally 对照中，只给应用外壳加 `Refresh` 受检消息、`Http.get_json("/review-api/label")` 和对应按钮，保留原 `outlet`、Store 和页面。严格生成后用 Chromium 走实际 Vue Router 和事件执行体。进入 `/` 点击 Increment，在外壳 Store 为 1、页面本地为 1 时记住原页面按钮。拦截外壳 GET 并注入 `CONNECTION_RESET`。错误提示出现，路由仍为 `/`，共享 Store 仍为 1，但原页面按钮断开，新页面回到本地 0，`Init` 重新读取共享值 1。成功 HTTP 对照更新外壳文本，原按钮仍挂载，页面本地仍为 1。负例违反失败保留当前受检帧以及页面生命周期由路由挂载决定的合同。
- `checked_widget_view.js` 的 `renderView` 在错误状态把 `rendered.value` 从原视图数组变为提示节点与嵌套数组。错误提示出现时已观测到路由子树被卸载。回修须保持同一 outlet 子树及页面实例，在错误出现与成功重试清除时都保留原页面本地值。收据要求以相同 fixture 重放成功与失败对照，补清除提示后的原按钮存活断言，并以原样 021 复验 GET 重试、写入保护及离页释放。无须重做已落主的 Iced 原窗矩阵。
- 重放入口为 `D:/autostack/plan-artifacts/plan-121/t07-shell-error`，外壳 SHA-256 `BB51C8146785F22FEDD195CEB427DAB47BC1B78000D9A1ACB225A36E41A34B31`。显式 `auto build --render vue --strict --gen-only` 3.634 s、离线安装 14.682 s、`pnpm exec vite build` 2.610 s，均 exit 0。使用已绑候选的工具和 fixture 运行 `node nav-browser-tools/t07-shell-error-final.mjs t07-shell-error/gen/front/vue <scenario>`，测试体启动 Vite preview 和 Chromium，无现场构建。成功 `successful-shell-refresh` 0.981 s、exit 0，失败 `failed-shell-refresh` 1.120 s、exit 1。首次探针的页面 load 和裸文本定位超时保留，均发生在被检请求之前。正式负例用实际可见文本行及 DOM 节点连接状态，成功对照同样验证。探针和日志 SHA-256 前 16 位 `03481332BFE85DBD`、`F89D5CACA9BD3FAF4`、`05A5E682225FDE03`、`61C0F7C81D6C574F`。
- 原样 021 的独立补充回放通过两项。`post-then-get-fails` 先收到点赞 POST 200，后续列表 GET 重置，看到无 Retry 的提示和旧帧计数，后端值实际为 13 并只收到一次 POST，明确再次点击可恢复为 12，2.300 s、exit 0，日志 `D91B1DED1705AA87`。`delete-origin-does-not-focus-replacement` 用键盘进入原卡片并实际删除，回列表后找不到原卡，没有把焦点交给替代控制，1.953 s、exit 0，日志 `7070D482FDAAE69F`。原始单次探针以精确 `Delete` 定位含图标名称的按钮，在目标操作前超时 5.752 s，保留并修正定位。两次运行分列原测试依赖安装 0.453、0.339 s，VM 准备 9.071、7.026 s，Vite 模块准备 11.090、6.829 s，退出与端口核验 1.493、1.738 s。新增的是复核探针，无新增永久用例。发现时间未单计。
- AC-01 通过，复核 104 件冻结源、021 原项目与 oracle 的 12 件文件逐项相同，当前生成工具和 `auto` SHA-256 匹配。AC-02 通过，核 T-05 两仓主线祖先以及原样 021 和 Gallery 实窗的已绑定证据。AC-03 部分通过，保持原八项、Gallery 和前轮恢复用例证据，受 T-07-F01 影响的失败生命周期待修。AC-06 通过，V-06 保留导入正反例和坏页隔离，原入口生产装配已验证。AC-07 部分通过，V-07/V-08 的双 App、换页与迟到观察继续有效，故障出现时的同页生命周期待修。AC-08 通过，复核 V-10/V-11 的两种目标行为、TS 实现与测试对原完整分支无差异、Iced 交付以及原双端 `ClapPost`。AC-04 暂未通过，AC-05 等终审后交付。
- 更正 T-06 执行参数。生成目录的包安装实际使用 `pnpm install --offline --no-frozen-lockfile`，原 Playwright 目录才使用 `pnpm install --offline --frozen-lockfile`。两组命令和原锁身份分别按控制器复核。候选规范差分冻结在 scratch 的 `t07-ui-spec-current.patch` 与 `t07-lang-spec-current.patch`，SHA-256 前 16 位 `82C2C852977AB299` 与 `F0C94CCC95BA4B2C`。SD-01 的 A2Vue 失败保帧条款回修后复核，其他规范和先前 AV 接收条款仍有效。全量交付门保持待执行，AutoLang 本阶段直接受影响固定组为 `ace-a2x`，已落主的 AV 四组按来源复用。AutoUI 的当前生成器、路由及 backend 兼容门待最终候选冻结。候选两树 clean。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 23 | from: review | to: work | status: executing | outcome: needs_fix，T-07-F01 外壳错误提醒重挂同一路由页面 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `21c1c44b`、AutoLang `2c80b5bd8` | next: work，T-06 定点修复并复验真实生成产物

2026-11-25 stage: work | plan_id: PLAN-121 | plan_revision: r3 | checkpoint: T-06 / T-07-F01 回修 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | code_commit: AutoUI `bbeb472a486ef767f0750f0bb0d9b7436e37b5ea`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | criteria: AC-03、AC-07 | next_responsible_role: review，T-07 定向复核

| Finding | 合同与受影响路径 | 修复与当前验收 |
| --- | --- | --- |
| T-07-F01 | 错误出现与清除保留已挂载的受检帧和路由页实例。涉及外壳、路由页、主题容器与无主题容器。 | 保持错误提示在固定位置，受检视图始终在相邻 Vue fragment 内。旧工具生产包上成功对照通过 7.027 s，断线用例 2.358 s 复现原控件已卸载和本地计数归零。新工具生产包上成功对照 1.424 s，断线及成功重试 0.997 s，均 exit 0。断线、提示清除及重试响应后路由仍是 `/`，同一原按钮保持挂载，Store 和页本地值均为 1。用原按钮再次增量提交，两值均到 2。SD-01 同步说明此生命周期。 |

- `git diff --check` 及 `node --check` 通过。候选仅改 `checked_widget_view.js` 与路由页规范。`cargo build --locked --offline -j1 -p auto-ui-tools --features ace-vue --bin auto-ui-tool` 67.545 s、exit 0。工具 SHA-256 `1E7CCF74DED553CDC6F93D896B512DC00D9E73AE6C6B38301900D7C0D073E270`。原 021、Gallery、Tally 的 104 件冻结源输入及对照外壳 SHA-256 复核相同。四个产品都确认重新生成的 App 使用同一修复。
- 执行 `auto build --render vue --strict --gen-only`、`pnpm install --offline --no-frozen-lockfile` 与 `pnpm exec vite build`，均 exit 0。最小对照准备 50.047、0.700、2.067 s，原 021 为 9.328、0.345、1.972 s，原 Gallery 为 171.618、0.327、14.054 s，双应用 Tally 为 4.080、0.321、2.315 s。沿用冻结输入与已装工具链。
- 原样 021 的 `auto run --render vue --server vm` 使用 6 篇种子，准备 6.479 s。原 Playwright 离线锁定安装 0.306 s，Vite 原路由模块单列准备 1.447 s。原 Chromium T1–T7 和 T-P037 8/8，外层 29.067 s、用例组 28.3 s。断线详情 GET 重试 1.425 s、写请求失败保护 1.495 s、离页取消和重进 1.282 s、键盘返焦 1.245 s、POST 成功后次级 GET 断线而无 Retry 1.536 s，均 exit 0。浏览器和 VM 合计 46.811 s，服务关闭与端口核验 1.819 s。
- Gallery 首次从早期调试脚本运行，在 `page.goto` 初始 load 处超时，未到业务断言，75.316 s、exit 1。保留原样本。随后用 T-06 验收脚本的完整原链接、键盘激活、fragment URL、返焦、离页与重挂断言重放，Vite 生产预览准备 0.759 s，Chromium 外层 2.431 s、exit 0，服务关闭 0.001 s。Tally 在真实路由和两个同名 App 下继续通过共享 Store、页面本地重置、隔离、卸载、旧事件拒绝与新挂载初态，1.883 s、exit 0。五个本次验证端口均已关闭。浏览器发现时间未单计。新增的是回修探针，无新增永久用例。
- 日志在 `D:/autostack/plan-artifacts/plan-121/t07-f01-*`。红绿同脚本 SHA-256 前 16 位依次为探针 `659F524AF1365646`、原结果 `29D8FF2783F686EF`、新成功 `87587569CC595CC7`、新断线与重试 `EF1DE42DE6EA40F1`。其余控制器和结果分别为工具 `64F79BD96D5F900C`，021 `979D4F85B92CD1F4`，原 Playwright `7763D3AB896BBAB9`，Gallery 初次 `54F4DA71DA963C3E`、完整复验 `ABBD2F365E95516C`，Tally `7B4BEC7F12F65753`。两仓均 clean。AC-03、AC-07 的原失败已关闭，其他工作验收沿用已结论证据。T-07 与 T-08 仍待执行。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 24 | from: work | to: review | status: execution_done | outcome: pass，T-07-F01 红绿复放与受影响 A2Vue 产品验收通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `bbeb472a`、AutoLang `2c80b5bd8` | next: review，T-07 定向复核并核定最终交付基线

2026-11-25 stage: review | review_scope: final | reviewer_context: 同一实现会话，按冻结源码、规范差分及新开 Chromium 进程复核 | plan_id: PLAN-121 | plan_revision: r3 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | branch: `plan-121-dev` | reviewed_commit: AutoUI `bbeb472a486ef767f0750f0bb0d9b7436e37b5ea`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | base_commit: AutoUI `ef86063216fdf7721daf64fd25d60e9c59430db7`、AutoLang `5b38b9b84ae6c195227f5cf3be207f9f397ab422` | dependencies: AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`、AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`、Gallery AutoOS `cdb4883812229576b1f21e6124cd900bfad7c630` | findings: T-07-F01 已关闭 | next: merge，T-08

- T-07-F01 的候选差分只有固定错误提示槽和受检视图 fragment，以及同义的规范解释。提示变更时 Vue 仍在同一位置更新相同类型的 fragment。主题与无主题视图均消费同一子树结构。`git diff --check` 通过，核源码、生成的 `App.vue` 与对应生产包，后者 `dist/assets/index.js` SHA-256 `D46D0756CDA33F3499F96D442B9ACECA9A732F7442B491C2A2F7DFC7A988D26D`。
- `node nav-browser-tools/t07-f01-shell-lifecycle.mjs t07-shell-error/gen/front/vue <scenario>` 在产物上各开独立 Vite preview 与 Chromium。`failed-shell-refresh` 2.315 s，核 Connection Reset、错误显示、GET 重试和清除提示后，同一个页面按钮仍挂载，路由、Store 值和本地值仍为原值。`successful-shell-refresh` 3.097 s，核正常响应后同一实例。两项均以原按钮再提交至 2，exit 0，时间含预览启动和退出。复用已核生产包，无新构建和永久用例，发现、清理未分计。复核日志 `t07-final-review-execution.log` SHA-256 `B3662860BB61DCE0CA96A8CCE4B27042BA03417DC6574D0EA4B9AB5ACF445FBF`。
- AC-03、AC-07 复核通过。重读当前候选原样 021 的 8/8 与失败、写回、离页补测。原 Gallery 精确检查页内 fragment、键盘返焦和卸载，前次启动超时仍保留。双 App Tally 核换页保留应用 Store、重建页状态、释放与旧事件拒绝。AC-01、AC-02、AC-06、AC-08 沿 round 23 的已核冻结输入、两端原运行、正反控与主线 AV 证据复用。V-09 的 116 原播放器源使用同挂载 Store 且无 `routes` 或 `outlet`，复用归档 116 的原样浏览器证据，路由所有权由当前 Tally、021 和 Gallery 判据覆盖。AC-04 通过，AC-05 留 T-08。
- SD-01、SD-02、SD-04 的 AutoUI 规范 blob 分别为 `78089bfc8334797556f0e57adfdaebec2ed3318a`、`760131d51184016698d57c56acc874ee63ebad22`、`f9ad55ac99242883379d77b9f80dbeb11c3a1293`。AutoLang `m2-autoui` blob `4d95811b31c75b7d29a1b720350aa399152d9f09`，既交 SD-05 至 SD-07、W1 条款保持已核版本。候选差分 SHA-256 `B79856F187D0941F4331FB1C3C080F2DD78B3DD85B087A0583D4F54A745B8699`、`F0C94CCC95BA4B2C98FBD1A8D2AB2163B423369F2DE6C0483C6B2D6A244DD799`。T-08 将实际 A2Vue 交付行记入 `m2-autoui` §15 并验证主线规范内容。
- 待执行门按末段代码冻结。AutoLang 用 `ace-a2x` 固定组，`python scripts/fixed-tests.py ace-a2x --select-only` 已核 6 crate 完整选择、PERF 排除和 worker 工具前置，配置 SHA-256 `a560d21924cbef243572962499fb7a0eff661b1614767a469118ec3009df8a5f`、选择 `3EE044CBE3B6C4F4`。按固定组 `--prepare-only --debug-tools` 显式准备并 `--run-prepared` 执行。已交 AV 的 `ace-source`、`ace-syntax`、`ace-av`、`ace-lowering` 按 T-05 同源收据复用。AutoUI 核 `plan124_routes`、`plan117_viewer_backend`、`plan117_image_viewport_sfc`、`ace_ts_provider`，加 `auto-ui-tools` 的 Store 增量与 app 入口选择测试。受影响的旧后端与 Iced provider 按现有接口做好显式准备。A2Vue 产品证据已绑当前候选，仅在落主代码或消费输入变化时重跑对应面。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 25 | from: review | to: merge | status: reviewed | outcome: pass，T-07 终审及 T-07-F01 定向复核通过 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `bbeb472a`、AutoLang `2c80b5bd8` | next: merge，T-08 受影响固定组、快进、规范接收和归档

2026-11-25 stage: merge | checkpoint: prepared | plan_id: PLAN-121 | plan_revision: r3 | outcome: partial，交付候选已核，回归执行中 | reviewed_commit: AutoUI `bbeb472a486ef767f0750f0bb0d9b7436e37b5ea`、AutoLang `2c80b5bd819bd62c59fb0de8c6e91ff4e1fc9104` | delivery_candidate: AutoUI `59311540ea635aecfb1b28b68746ebae8694c5b0`、AutoLang `5c0ac8a89fd61f04576f6b2fc795c8fdd4a2c611` | next: 核同一回归控制器的准备与运行终态

- AutoUI 重基至 `6ffa9cabef2695c0b6724f682a13272f6ab1859d`。`git range-diff` 四条均 `=`，生产代码及规范相对评审版逐文件无差，主线侧只有计划文档更新。映射 `9f2279c7 → db83f3e8`、`ad52039c → 55cd0ef7`、`21c1c44b → fbaaabaf`、`bbeb472a → 59311540`，记录 SHA-256 `EC3202E53404C8632398A8EA4E0F6C0F1B67E0480E32E8E1A36A5CD3753499B5`。AutoLang 评审提交之后只追加 `m2-autoui` §15 两行原样 A2Vue 接收与所有权观察，生产代码和配置无变更。
- 两个生产树和两个已固定附属树复核 clean。交付回归控制器 `t08-gates.ps1` 会话 `69588`、进程 `1081692`，先执行 AutoLang `ace-a2x` 显式 debug 固定组再执行 AutoUI 宿主及生成器，源对验证绑定上列候选。AutoLang 启动前等待 PLAN-115 `plan115_a2vue_routed` 的准备和链接 33.773 s。回归尚无终态，日志 `D:/autostack/plan-artifacts/plan-121/t08-gates.log`。预查归档位置的 17 条相对链接可解析，scratch 所有权已在保留登记中核明。

2026-11-25 stage: merge | checkpoint: language_gate_passed | plan_id: PLAN-121 | plan_revision: r3 | outcome: partial，AutoLang 固定组通过，AutoUI 门待运行 | delivery_candidate: AutoUI `59311540ea635aecfb1b28b68746ebae8694c5b0`、AutoLang `5c0ac8a89fd61f04576f6b2fc795c8fdd4a2c611` | next: 同一控制器串行 AutoUI 宿主和生成器门

- `python scripts/fixed-tests.py ace-a2x --prepare-only --debug-tools` 显式准备 177.977 s。`--run-prepared` 实际执行 134.841 s、exit 0。固定组 `ace-a2x` 六 crate 共 407 通过、7 跳过。Nextest 测试段 125.896 s，发现和清理未另计。Prepare 与执行 source-state 均为 `ab0d6ea7b71602b7f72c33eebcbf2c24400413c8f00a7e1f96a12e3404f111ed`，实际调试 worker SHA-256 `01efbb9ffb876228c2aba447a878ffaee032d6fe841da453901eef0fc9a45f94`。已准备清单 SHA-256 `8F9887FC44906FCB33EB42BA7F8C974BB72E45CD46D85FC77BD97D0E6B209E14`，归档 `C70B2AD4CB591D01BBB6AD52FA0365C03242482AE31B173534CED7B3901A80F0`，结果 `48B9F2CCF99FCF553A18A9A685427839DB282951F91DD217FD63983C6F87E6BE`。
- A2X TS 计划新增及扩展的逐例计时为 `checked_widget_variant_payload_transfers_preserve_owned_text` 0.284 s，`checked_widget_collection_reads_keep_input_and_return_owned_text` 0.546 s，`checked_widget_dynamic_equality_uses_the_runtime_labels` 0.548 s，`checked_widget_optional_record_members_keep_the_live_model` 0.562 s。分别核变体 owned 载荷、集合记录文本转移、动态标签比较和存在性分支内的成员写回。AutoUI 的 `plan124_routes`、查看器后端、图像视口、TS provider、工具生成门仍由会话 `69588`、进程 `1081692` 在机器空闲后串行。在已核占用中包含 PLAN-1137 的 Debug 固定组归档和其他计划的宿主目标，已保留等待记录，未开始落主。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 26 | from: merge | to: merge | status: reviewed | outcome: partial，交付候选已准备，AutoLang 407 通过，已核 AutoUI 资源等待 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `59311540`、AutoLang `5c0ac8a89` | next: merge，跟进现有会话 `69588` 与进程 `1081692`，复核 AutoUI 终态再落主

- 22:20:57 复查同一进程仍在运行，已记录 AutoUI 资源等待 209.874 s。`t08-gates.ps1` SHA-256 `EB5C2402B5176E08E7EE7DFF15769841981E619F6E89B220EA09821962489851`。回归控制器监测实际编译和测试进程，空闲后启动 AutoUI。保留同一会话，观测超时不重启。无回归失败或落主动作。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 27 | from: merge | to: merge | status: reviewed | outcome: partial，AutoUI 已核资源等待，归档前置核对完成 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `59311540`、AutoLang `5c0ac8a89` | next: merge，继续跟进同一会话 `69588` 与进程 `1081692`

- 22:27:26 核相同控制器仍活动，AutoUI 记录等待 599.035 s。此时占用包括 PLAN-1137 固定组的 `abi-worker` 准备以及另一个工作树运行的 `plan114_widget_packages`、`plan115_app_package`、`plan115_a2vue_routed`、`plan124_routes`。AutoUI 门尚未进入准备，无本轮新增执行结果。四个计划工作树 `wt-guard` 通过且 clean，17 条移至归档位置后的相对链接预查通过。两仓 `before-av` 只含先前保留的计划分支，证据绑定 T-05、T-06 的分段重放及已核 Git 对象。未落主，运行和调用参数保持同一控制器。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 28 | from: merge | to: merge | status: reviewed | outcome: partial，AutoUI 仍在已核资源等待 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `59311540`、AutoLang `5c0ac8a89` | next: merge，继续跟进会话 `69588`、进程 `1081692`

- 22:33:46 核同一控制器仍活，最新记录等待 974.134 s。PLAN-1137 的 `abi-worker`、`a2x-worker` 阶段相继结束，复核当前仍有该固定组 `store-gc` 准备和另一工作树 `plan114_widget_packages`。本轮没有启动 AutoUI 构建或测试，也没有重复运行已过语言组。未改审定候选及原产品证据，仍待同一控制器的 AutoUI 阶段终态。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 29 | from: merge | to: merge | status: reviewed | outcome: partial，已核 AutoUI 资源等待 | worktree: `D:/autostack/.wt/ui-121/{auto-ui,auto-lang}` | commit: AutoUI `59311540`、AutoLang `5c0ac8a89` | next: merge，继续跟进会话 `69588`、进程 `1081692`

- 22:44:07 核回归控制器仍活，最新等待记录 1591.667 s。PLAN-1137 已从工具准备进入固定组测试，另观察到 AutoUI 窗口及生成器构建、ACE 文本一致性 `v04_ledger` 测试。AutoUI 门未开始，本轮无新增通过或失败结果。沿用已核 AutoLang 结果和同一自动等待队列。

2026-11-25 stage: merge | checkpoint: gates_passed | plan_id: PLAN-121 | plan_revision: r3 | outcome: pass，受影响回归结束 | tested_commit: AutoUI `59311540ea635aecfb1b28b68746ebae8694c5b0`、AutoLang `5c0ac8a89fd61f04576f6b2fc795c8fdd4a2c611`

- AutoUI 资源等待 1781.252 s。显式 Debug 窗口程序构建 686.260 s，四个宿主测试程序准备 73.916 s。首个 `--prep-only` 误带 `ACE_NODE_DESKTOP_PREPARED_RUSTC`，只读模式发现缺 provider 并退出 101（0.418 s）。保留原样本，编译源码无需改动。回修控制器等原控制器终态 264.909 s、机器资源 94.201 s。清除该变量后于独立目录显式物化 1.053 s，再设置工具链身份 `rustc 1.98.0 (88d9e12ae 2026-08-18)` 验证已准备件 0.074 s，两者 exit 0。Windows 窗口程序 SHA-256 `EE177388E376E9CE04386A5F46534F308939101846B3E25F9EFE3A0909C5DEBA`，provider `2B4A390EC8ED4ED82CB95DB40C8966B29920A26D6CFED6947E386D6657C27A12`。
- 同一已准备程序回归 `plan124_routes` 10/10（外层 12.034 s），`plan117_viewer_backend` 4/4（3.628 s），`plan117_image_viewport_sfc` 1/1（1.702 s），`ace_ts_provider` 27/27（7.745 s）。路线与 Store 的变化用例分别独立计时。Vue NavigationMenu 控件与原 `href` 0.355 s，受检 Blog API 0.658 s，Iced 应用级 Store 0.738 s。各目标 exit 0。
- `auto-ui-tools` Debug 测试程序准备 285.945 s。裸 Store 路由同一函数因既有重复注册执行两次并通过（1.009 s），App 中 Router 与 StoreContext 导入分行用例 1/1（0.020 s）。首次双 composable 筛选匹配未注册函数而运行 0 项，保留其记录。用同一程序显式 `--exact vue::tests::test_incremental_parse_failure_semantics` 补测健康 Store 与严格模式，1/1（0.461 s）。发现和清理未按目标单计。本轮无新增永久测试。AutoLang 沿本阶段已通过的 `ace-a2x` 407/407（7 跳过）及 T-05 已核的 AV 组闭包。
- 主要日志 SHA-256 前 16 位为原控制器 `342A72A18A72FB6F`、原 provider 拒绝 `D20D144EA0CAD88F`、provider 和路由恢复 `5C227C42B6881ADD`、生成器定向 `61DCE3CC1E844C4A`。

2026-11-25 stage: merge | checkpoint: landed, canonical_verified | plan_id: PLAN-121 | plan_revision: r3 | outcome: pass | delivery_commit: AutoUI `9be7364f8a21ce785b2f20616d40ed13be3d23d8`、AutoLang `5c0ac8a89fd61f04576f6b2fc795c8fdd4a2c611` | next: archive

- 两仓 `git merge --ff-only plan-121-dev` 后核主线指针即为上述提交。AutoUI 交付前重基至 `0710a28580ee5ebdbe4f6a78d2b9ded1d21368ab`，`git range-diff` 四条 `=`，映射 `db83f3e8 → cf777b58`、`55cd0ef7 → d3a00b83`、`fbaaabaf → f05f4c27`、`59311540 → 9be7364f`。主线漂移仅计划文档，受检代码、配置和规范逐件等同回归输入。AutoLang 从 `5b38b9b84` 直接快进。两仓原有未提交文件的路径与文件哈希逐项核对，分别保留 2 与 18 件。落主收据 `7B3653ADE839E880`、最终 range-diff `D71B41FB28DE713E` 为 SHA-256 前 16 位。

| 规范归属与路径 | 主线 Git blob | 主检出 SHA-256 |
| --- | --- | --- |
| AutoUI `docs/specs/runtime/ace-package-widgets.md` | `f9ad55ac99242883379d77b9f80dbeb11c3a1293` | `F7A1F0671223A3650D08D2AE3324D69E5D47CB00969A50E2CA091425DC7E5C01` |
| AutoUI `docs/specs/runtime/ace-route-page-loading.md` | `78089bfc8334797556f0e57adfdaebec2ed3318a` | `A0DBE2A8FBF04272C244E8280A9185AB172A969F83F5E9F7D5AE03A492AF9F62` |
| AutoUI `docs/specs/runtime/component-and-store-instances.md` | `760131d51184016698d57c56acc874ee63ebad22` | `658D201393A0E2F65D47F287D2A3CB2FE68B4765419AA340D83EBE1F21D768D9` |
| AutoLang `docs/specs/ace-migration/m2-autoui.md` | `ad7f3f3dc6d73a705c7f6c12508d455b2fe5837e` | `E0C53E86EAE699B68756347AF7EF37A0759AE2C011B0DD46315DD80D2ECD4B19` |
| AutoLang `docs/specs/ace-migration/m2-age.md` | `57b8b35396c61d1e3ffb5471a3766f9515d9a894` | `D133087DBBA5535B8720FF2D0A6F8DBA95979420B975089199BE6A1CE004AC22` |
| AutoLang `docs/specs/auto-syntax/grammar-contract.md` | `f832efcb7357284f77cbc965c2c593a683fb32f4` | `51BC9430C97D106A4A1806EA7F18642BF3480D46B83C676A9A04FCBC81D7D5A3` |

- 主线核对 `m2-autoui` §14 两条 AV/Iced 和 §15 两条 A2Vue 原入口。`hash-object` 的主检出规范标准化后逐件与 Git blob、工作树交付 blob 相等。以已绑定等价主线的工具及产物复验，原样 021 实际 VM 服务准备 8.303 s、Vite 模块准备 1.608 s，断线 GET 重试 1.361 s、键盘返焦 1.382 s，均 exit 0，服务关闭及双端口核验 1.702 s。原 Gallery 生产预览准备 0.814 s，实际键盘、链接、返焦与卸载 3.356 s，exit 0，关闭 0.001 s。三个用例日志 SHA-256 前 16 位为 `09B718CEABCC56ED`、`6D082F66A796F606`、`F2492110E3DB259D`。原 021 全部 8 项验收及双 App 正反例证据按相同源码和输入复用。AC-05 双仓落主及 A2Vue/AV 接收已核，归档之后执行清理。

2026-11-25 stage: merge | checkpoint: archived | plan_id: PLAN-121 | plan_revision: r3 | completion_kind: delivered | archive_path: `docs/plans/archived/121-autoui-blog-viewer-av-vue.md` | outcome: pass，归档及接收链接核验，清理待执行

- 在实际归档位置复查 17 条相对链接、归档 `status` 和 `completion_kind`，T-08 清理完成前计数为 14/15。确认 AutoUI 归属 README、父计划 108 与 AutoLang `m2-autoui` §15 入链均指向此归档。README 只提交 PLAN-121 的一条交付行，原有其他未提交内容仍留在工作区。依归档记录继续四个工作树、已合入分支及计划材料的所有权核验和删除。

2026-11-25 stage: merge | checkpoint: cleaned | plan_id: PLAN-121 | plan_revision: r3 | outcome: pass | completion_kind: delivered | delivery_commit: AutoUI `9be7364f8a21ce785b2f20616d40ed13be3d23d8`、AutoLang `5c0ac8a89fd61f04576f6b2fc795c8fdd4a2c611` | archive_commit: `e4c932a5a188c0bb7ef4b098824ccd2d879bab78` | archive_path: `docs/plans/archived/121-autoui-blog-viewer-av-vue.md` | next: done

- 已核主线祖先与四个工作树的 `wt-guard`。移除 AutoUI、AutoLang、AutoDown、AutoWeb 四个计划工作树及空组。两仓已合入的 `plan-121-dev` 和 `codex/plan-121-av` 已正常删除。两个 `codex/plan-121-before-av` 先复核其记录的旧 tip 和分段续接证据，再按原记录提交销除引用。清理日志 SHA-256 `41D89BEADF9A08054533852F4B6A83E5E4485EA1B1237ED1ABFC83A884938C0E`。
- 归档提交已保留验收证据。删除 `D:/autostack/plan-artifacts/plan-121`，登记回收数据 3,939,340,505 字节、文件 110,949、目录 12,955、重解析目录项 4,169。`.retention/policy.json` 中 `auto-ui/PLAN-121` 记录 `deleted-at-merge`，剩余字节 0，无暂存留档。原 021 与原 Gallery 的验收 Vite 产物随材料清理。主检出常规 Debug、Release 路径无独立 `auto-ui-tool.exe`，本次验收工具和生成包均有上述 Debug 收据。编号 121 不触发批量回归，本次仅登记 W1 的两条接收，W1 总体仍按原矩阵收齐。

stage: goal | plan_id: PLAN-121 | plan_revision: r3 | round: 30 | from: merge | to: done | status: archived | outcome: pass，双仓交付、规范、归档及清理完成 | commit: AutoUI `9be7364f`、AutoLang `5c0ac8a89` | next: done

## 10. 待澄清事项

无待澄清事项。双端交付、规范及清理见 §9。以下保留修复前的历史诊断。

2026-11-25 补充标签名称诊断。沿 T-01 的调试探针执行 `P122_FACE=package p122_diag.exe probe <case.at>`。`navigation-menu-link`、`nav-link-item`、`nav-return-item`、`return-menu-item` 均拒绝，`navigation-menu-entry` 和含空格的 `navigation - menu - entry` 均可装载。现状既受各段词法分类约束，也缺连续性约束。修复回归需核完整名称投影、带空格写法的边界、独立路由 `link` 和无空格减法。日志 `D:/autostack/plan-artifacts/plan-121/tag-names.log`，SHA-256 `68CCE8CE7A7FC77F56CD8D1EFCD9AE8631B38C1DAB14AC0EE9EEE6A18920F2AE`，单次 0.051–0.149 s，无新增永久用例。
