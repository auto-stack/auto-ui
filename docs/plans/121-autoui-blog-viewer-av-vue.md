---
plan_id: PLAN-121
status: executing
feature_name: U06 Blog Viewer 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-25
plan_revision: 1
current_step: 1
total_steps: 8
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-121 U06 Blog Viewer 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [108](archived/108-autoui-u06-complex-interactive-apps-av-vue.md) 的 U06 原矩阵承接本页所列行。 [原分母与交付映射](README.md)。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。关联 Widgets 为 [navigationmenu](../../../auto-os/widgets-gallery/src/front/pages/navigationmenu.at)。

| 原项目 | 原验收重点 |
|---|---|
| [021-blog-viewer](../../examples/ui/021-blog-viewer/pac.at) | 内容载入、路由切换、嵌入视图与焦点恢复 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。按原项目冻结内容服务、路由与返回焦点。独立验证 navigationmenu 页面，保其原键盘及生命周期。

## 3. 技术与实现入口

目标入口为 src/front/blog_store.at、routes、pages 与 src/back/api.at。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-121/{auto-ui,auto-lang}，每仓单一 plan-121-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

2026-11-25 用户要求完成 PLAN-121，授权现有合同内的执行、复审、有限修复和合入。执行基面和依赖身份见 §9。已交 [PLAN-124](archived/124-autoui-u03-routes-and-outlet.md) 是路由挂载、参数及会话的相邻证据。021 与导航菜单的原页交互、焦点及关闭仍按本计划逐端验收。

使用的服务/路由等能力可独立准备；navigationmenu 页面按实际事件和焦点接口交付。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 规范增量

本计划拆分本身只迁交付归属。实际实现若调整共享语义或组件合同，在 T-01 正式定位 owner、对应规范及 AC 后由实现计划提出增量。

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。真实内容载入、列表到详情的路由、原嵌入与焦点恢复。失败重试后恢复，退出释放实例和请求。 |
| V-04 A2Vue | 同样的原项目和输入，经已交 A2Vue 生成、实际构建和真实浏览器观察适用行为、错误与关闭。引用证据逐行核 SDK、入口、资源和版本。 |
| V-05 交付 | 对所交目标记录实际命令、生成/构建/运行终态、独立预期、日志摘要及落主提交。保原平台条件、失败、资源与恢复。 |

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | 每个原项目/页面、原 oracle、适用端、实际前置和资源映射可复查。 |
| AC-02 | work | 所用接口及组件各有正反验证，真实 AV/Iced 的原行为、权限、恢复和关闭通过。 |
| AC-03 | work | A2Vue 的实际生成、构建、交互、失败和恢复按原矩阵通过。 |
| AC-04 | review | 收据与冻结版本对证，逐行核验缺失和临时代码，复审通过。 |
| AC-05 | merge | 可消费版本及两个目标的各自结果落主，各登记下游交接。 |

## 8. 执行步骤

当前 harness 如提供任务面板，开工时登记以下任务 ID。各目标按实际接口推进，阶段复核与最终复审分别覆盖对应结果。

- [x] T-01 固定原项目、依赖与验收矩阵
  - work，AC-01，核 §1 现有源和 §6 原运行入口，输出逐行的源、权限、预期和实际阻断。
  - 2026-11-25 已冻结，原入口、独立预期、构建版本与实测首阻断见 §9。
- [ ] T-02 接通本计划的具体运行接口
  - work，AC-02/03，按 §2–5 接实际缺口，使用已有 owner 的实现和定向正反用例。
- [ ] T-03 实跑 AV/Iced
  - work，AC-02，运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
- [ ] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
- [ ] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
- [ ] T-06 实跑 A2Vue
  - work，AC-03，运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
- [ ] T-07 独立终审
  - review，AC-04，核两端差额、原验收和可复跑输入。共享实现变更后复核受影响的已交结果。
- [ ] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。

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

## 10. 待澄清事项

1. **021，共享路由与 store 装配。** 等 PLAN-116 的消费版本可用，由 AutoUI 两条生产入口对真实闭包重新验证 `use store: BlogStore`。仅对已证实的 021 差额继续修复。当前 `ace_back_api.rs` 的路由调用点与能力也需复验。源码显示现有绑定仅收固定段路径、GET/POST 及有限返回型，021 要求 `:id` 路径、DELETE、`Article`、`[]Article` 和 `?Article`。该差额尚未到达运行验证，后端须保持原 API、权限、失败和关闭义务。
2. **`/navigationmenu`，产品接线。** AutoLang `plan-121-dev` 的 `c73d726c2` 已解除原页的两条 AGE 解析阻塞。A2Vue 原路由生成了页面，待接入现有 Vue NavigationMenu 控件，并将投影保留的 `href` 发射到链接。Iced 原页的菜单开合、键盘、返焦点和卸载待实跑。下划线变体仅作归因对照。

2026-11-25 补充标签名称诊断。沿 T-01 的调试探针执行 `P122_FACE=package p122_diag.exe probe <case.at>`。`navigation-menu-link`、`nav-link-item`、`nav-return-item`、`return-menu-item` 均拒绝，`navigation-menu-entry` 和含空格的 `navigation - menu - entry` 均可装载。现状既受各段词法分类约束，也缺连续性约束。修复回归需核完整名称投影、带空格写法的边界、独立路由 `link` 和无空格减法。日志 `D:/autostack/plan-artifacts/plan-121/tag-names.log`，SHA-256 `68CCE8CE7A7FC77F56CD8D1EFCD9AE8631B38C1DAB14AC0EE9EEE6A18920F2AE`，单次 0.051–0.149 s，无新增永久用例。
