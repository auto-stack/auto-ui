---
plan_id: PLAN-120
status: executing
feature_name: U06 AutoEdit 与编辑器 Widget 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-25
plan_revision: 1
current_step: 1
total_steps: 8
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978, PLAN-085]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-120 U06 AutoEdit 与编辑器 Widget 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [108](108-autoui-u06-complex-interactive-apps-av-vue.md) 的 U06 原矩阵承接本页所列行。 [原分母与交付映射](README.md)。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。关联 Widgets 为 [code-editor](../../../auto-os/widgets-gallery/src/front/pages/code-editor.at)。 code-editor 按 U05 出独立收据。

| 原项目 | 原验收重点 |
|---|---|
| [041-auto-edit](../../examples/ui/041-auto-edit/pac.at) | 实际编辑、选择、保存或取消，坏编辑保旧 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。保持文件读取/保存权限和事务结果，消费正式文件对话框/树接口。code-editor 页面依据自身契约取证，结果仍归 U05 原分母。

## 3. 技术与实现入口

目标入口为 src/front/app.at、EditorStore、file-dialog 与 tree-view。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-120/{auto-ui,auto-lang}，每仓单一 plan-120-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

消费已有 file-dialog、085 树与已交 Store 接口，按各端实际授权验。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

2026-11-25 用户要求完成 PLAN-120，授权现有合同内的执行、复审、有限修复和合入。原输入、执行基面和依赖身份见 §9。开工时 [PLAN-121](archived/121-autoui-blog-viewer-av-vue.md) 的 A2Vue 阶段已落主，本计划以该主线为基面；两端在原样 041 上的实际首阻断与最小复现见 §9、§10。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 规范增量

本计划拆分本身只迁交付归属。实际实现若调整共享语义或组件合同，在 T-01 正式定位 owner、对应规范及 AC 后由实现计划提出增量。

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。编辑与选择影响实际内容；保存、取消、失败保旧分别观测。code-editor Widget 独立验输入、选区和关闭。 |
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
  - 2026-11-25 已冻结，原入口、独立预期、构建版本与两端实测首阻断见 §9。
- [ ] T-02 接通本计划的具体运行接口
  - work，AC-02/03，按 §2–5 接实际缺口，使用已有 owner 的实现和定向正反用例。
  - 2026-11-25 AutoUI 侧包面 prep 的 store 自调用内联缺陷已修并提交（§9）。其余首阻断均为尚不存在的语言与宿主能力，见 §10。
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

stage: goal | plan_id: PLAN-120 | plan_revision: r1 | round: 3 | from: work | to: new | status: executing | outcome: pass | worktree: `D:/autostack/.wt/ui-120/{auto-ui,auto-lang,auto-web,auto-down}` | commit: AutoUI `d43ce856` | next: new，r2 合同修订
