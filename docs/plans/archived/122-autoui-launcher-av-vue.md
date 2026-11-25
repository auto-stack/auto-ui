---
plan_id: PLAN-122
status: archived
feature_name: U06 Launcher 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-25
plan_revision: 2
current_step: 8
completion_kind: delivered
total_steps: 8
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978]
supersedes_spec_components: [docs/specs/ace-migration/m2-age.md, docs/specs/ace-migration/m2-autoui.md]
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-122 U06 Launcher 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [108](108-autoui-u06-complex-interactive-apps-av-vue.md) 的 U06 原矩阵承接本页所列行。 [原分母与交付映射](../README.md)。

2026-11-25 r2 按 Q3 选项 4 修订 T-02 的实现路径。AutoLang 接通原样 CommandPalette 用到的 AGE 包面语义，AutoUI 接入对应的已检查行为。延用已完成的 T-01、028 自有源检查点和 §6 V-03/V-04 的原验收。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。关联 Widgets 为 [command](../../../../auto-os/widgets-gallery/src/front/pages/command.at)。

| 原项目 | 原验收重点 |
|---|---|
| [028-launcher](../../../examples/ui/028-launcher/pac.at) | 键盘导航、列表筛选与原启动请求、关闭清理 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 持 AGE 前门、共享语义、验证、AV 执行与 A2X 发射。本计划在同组接通实际路径并加永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。096 的 CommandPalette 继续由原组件源提供，Launcher 持有原命令请求与权限。隔离工具接收并核对实际启动请求。

## 3. 技术与实现入口

目标入口为 src/front/app.at 的 palette/grid、键盘导航及原启动请求。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-122/{auto-ui,auto-lang}，每仓单一 plan-122-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

**授权（2026-11-24）**：用户 `/goal 完成计划122` = /auto-plan-goal 全链授权（work→review→bounded repair→merge，含建组工作树与落主后归档清理）；不授权改目标/验收/范围/仓集/预算。实际工具版本、两端入口与首阻断见 §9 T-01 收据。

**路线裁定（2026-11-25）**：用户在 `/goal 继续完成计划122` 中提出选择 Q3 选项 4。本修订按该选择启动，接通 §5 列出的原样 096 消费所需能力。Q2 的依赖包 prep 改写路线结束。写面限本计划原有的 AutoLang/AutoUI 两棵树；V-03 继续使用 AGE/AV + Iced 真窗，V-04 继续使用 A2Vue 真浏览器。

**r2 基面**：AutoLang `27a572afb`、AutoUI `8e7ce8c0`，依赖钉版沿用 §9。096 三模块及 028 `src/front/app.at` 的 SHA256 与 096 归档所列值相同。语义依据为 [M2 AGE](../../../../auto-lang/docs/specs/ace-migration/m2-age.md)、[M2 AutoUI](../../../../auto-lang/docs/specs/ace-migration/m2-autoui.md)、[AV 语言对齐](../../../../auto-lang/docs/specs/auto-av/language-parity.md) 与 [普通 Auto 集合所有权](../../../../auto-lang/docs/plans/archive/962-ace-m2-aggregates.md)。

096 只在实际消费组件接口时成为前置。真实应用启动仍由 Launcher 的 owner 处理。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

T-02 先从 `compile_age_package_widget_runtime` 复现原组件链路，核实 `for-in-stmt` 的 AGE/Rust 分派和语义入口。PLAN-1068 的在途改动触及共享 `auto-source.at` 的同一规则及 AAC 投影；开工先对照其现有修复，规划对同一规则的复用与落主顺序。AGE 专有的 handler、`computed` 和视图段可独立验证。每个改动要跟到实际消费者。AV 走 `NodeDesktopBridge::load_package`，A2Vue 走 `generate_package_sfc_with_root`。缺口以首次失败的阶段和实际消费结果归因。

| 能力 | T-02 交付边界 |
|---|---|
| 控制流 | 支持原依赖模块的 `for … in`、`while`、`else if`，以及 widget handler 的无返回值 `return`。保持循环作用域、分支顺序、一次求值和 handler 提前结束。 |
| 列表元素、记录和文本 | 支持 096 的局部 `List<str>` / `List<int>` 按原语义读值，和记录元素进入调用、结果列表及序列化所需的受检值路径。用最小复现核实 `.substr()` 到 `str` 的生命周期。以已受检的 `out.push(items[i])` 为对照，先探已有聚合值、显式复制和只读视图能力，确定各消费者实际需要的值或借用边界。借用冲突、移后读和视图逃逸仍按现有规则拒绝。普通 Auto 面 D-962 的显式复制纪律仍适用。 |
| 记录 JSON | 复用既有 `auto.json` 实现，验证记录序列化、`has_key`、缺省字段、布尔与嵌套 `keywords` 列表。以 096 的原输入和 VM 对照固定可见行为。 |
| 视图与 `computed` | 让 `for … key:` 的键表达式经检查到达 Iced 和 Vue 的实际渲染路径。验证重排后的身份与事件归属。`computed` 跨行续写保留短路与依赖更新。 |

### 规范增量

| ID | 动作 | 规范归属 | 当前边界与拟交付规则 | 验收 |
|---|---|---|---|---|
| SD-01 | 修改 | auto-lang `docs/specs/ace-migration/m2-age.md` | 现有包面扩至上表已验证的控制流、元素值和视图语法。明确响应的受检语义和所有权边界。 | AC-02、AC-03，V-02a–d |
| SD-02 | 修改 | auto-lang `docs/specs/ace-migration/m2-autoui.md` | 补记原组件模块经检查到 AV/Iced、A2Vue 的事件、列表与 keyed 视图消费行为及可复跑入口。 | AC-02、AC-03，V-02a–d、V-03、V-04 |

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。键盘导航和筛选正确；Enter 发原启动请求且可回读，Escape、失败及关闭路径完成清理。command Widget 逐页验。 |
| V-04 A2Vue | 同样的原项目和输入，经已交 A2Vue 生成、实际构建和真实浏览器观察适用行为、错误与关闭。引用证据逐行核 SDK、入口、资源和版本。 |
| V-05 交付 | 对所交目标记录实际命令、生成/构建/运行终态、独立预期、日志摘要及落主提交。保原平台条件、失败、资源与恢复。 |

T-02 的补充验证如下，均待在 r2 执行。正例使用现有解析/包编译和运行入口，负例记录实际语义拒绝及所处阶段。语言固定组按改动选择 `ace-syntax`、`ace-source`、`ace-av`、`ace-lowering`、`ace-a2x`，若直接触及标准库装配再纳入 `ace-stdlib`。两端接入以 `NodeDesktopBridge::load_package` 和 `generate_package_sfc_with_root` 的实际断言为准。

| 用例 | AC | 入口与判据 |
|---|---|---|
| V-02a 控制流 | AC-02、AC-03 | 受检包中的循环覆盖空表、嵌套、`break` 和早退，观察累计值及源序；handler 嵌套 `return` 后无后续赋值或父级回调，正常路径继续；非法返回值在检查阶段拒绝。 |
| V-02b 值与所有权 | AC-02、AC-03 | 读取并返回字符串 ID、比较整数 rank、把含 `keywords` 的记录传给辅助函数并收集输出，随后仍能从原列表读出相同数据；保留真实逃逸、越界和移后读负控，检查拒绝或 trap 与既有约定一致。 |
| V-02c JSON 与排序 | AC-02、AC-03 | 经过 `palette_commands`、`palette_local` 和 `palette_move` 对照 096 的 VM 行为，验证有值与缺省配置、布尔值和嵌套 `keywords`、顺序与换位。记录预期值并比较两目标结果。 |
| V-02d 视图身份 | AC-02、AC-03 | 带稳定键的列表重排后，实看焦点或交互仍归同一元素；无键循环、非法键表达式与跨行 `computed` 短路各有控制。 |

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
- [x] T-02 接通本计划的具体运行接口
  - work，AC-02/03。基于两棵既有工作树，先核 1068 的共享 grammar 改动，沿包面入口复现元素、记录和 JSON 的受检值路径，记录逐项归属和生命周期。按 §5 各能力接通共用实现与两端消费者，逐项跑 V-02a–d。原 096 包加原 028 在两个生产入口均可进入行为验收后，转 T-03。
- [x] T-03 实跑 AV/Iced
  - work，AC-02，运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
- [x] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
- [x] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
- [x] T-06 实跑 A2Vue
  - work，AC-03，运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
- [x] T-07 独立终审
  - review，AC-04，核两端差额、原验收和可复跑输入。共享实现变更后复核受影响的已交结果。
- [x] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。

## 9. 复审记录

2026-11-20 stage: new，拆分后的草案，实施及产品验证待执行。

2026-11-24 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: executing | outcome: pass（授权确认，见 §4） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang}（建组中） | commit: 基面见下 | next: work（T-01）

2026-11-24 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: T-01 固定源/oracle/两端入口 + 双端首阻断逐构造归因 | outcome: pass（T-01）| worktree_path: D:/autostack/.wt/ui-122/auto-ui（plan-122-dev@7f29547a，基=master tip）+ auto-lang（plan-122-dev@27a572afb，基=master tip）+ 只读兄弟 auto-web 0cfc7c7 / auto-down 456c86a（detached）| branch: plan-122-dev×2 | base_commit: auto-ui 7f29547a / auto-lang 27a572afb | code_commit: 无产品代码改动；未提交件 = 诊断例程 `crates/auto-ui-runtime/examples/p122_diag.rs`（沿 119 `p119_diag.rs` 先例）| dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac, auto CLI `D:/autostack/auto-man/target/debug/auto.exe`（与 114/119 钉版一致）| task_ids: T-01 | evidence: `plan-artifacts/plan-122/`（原始日志与探针，merge 时折叠）| blockers: 无（T-02 待接缺口见下表）| next_responsible_role: work（T-02）

**T-01 逐行矩阵（2026-11-24 核，原源零改动）**

| 项 | 固定值 |
|---|---|
| 原项目源 | `examples/ui/028-launcher/{pac.at, src/front/app.at, SPEC.md, tests/vue_verify.mjs, tests/desktop_mcp.py}`；`src/front/app.at` SHA256 `756a438b…f6be722`（与 096 §9 记录的 Launcher 源一致）、`pac.at` `915c61a1…`；单 widget `App`（无 store 单元），792 行 |
| 实际使用组件 | `use { package: command_palette from "../../../packages/command-palette" }`（096 已交，provided 模式）、`use themes.themes: Auto, Solarized`、`use auto.json`（`json.parse/stringify`）、`storage.get/set`（recent 5 槽）、`bind {}` 键盘流、`design { theme/mode }` |
| 原 oracle（独立预期） | ①`vue_verify.mjs` 5 组：`to`→↓×2→Enter 命中 `012-stopwatch`；recent 置顶且 reload 后仍在；Tab→grid、↓→Enter 命中 `015-notes`；Esc 清词回 12 行→再 Esc 关闭；Ctrl+Space 开启。②SPEC「排序」：exact0 > prefix1 > 词首2 > 子序列3，`score=tier*100+si-recent折扣(5..1)`，同档内重排。③096 §9 对照：空查询 12 项；`to` 依序 Todo、Calculator、Stopwatch、Auto Edit；`tool`+`to` = Calculator、Stopwatch。④启动请求：`.Launch` 写 `__desktop_cmd = "launch\t<name>"`、recent 去重置顶、`visible="0"`；无宿主时 `PaletteInvoke` 回 `status:"rejected"`（"App launching requires the AutoOS desktop."）——不直调启动。⑤关闭：`.Close`/`PaletteClose` 清 `visible` 与 `palette_instance` |
| 原运行模式 | 独立模式（`hosted="0"`，内嵌 12 项 mock 注册表）；desktop overlay（宿主注入）由 096 T-04 已交真宿主证据（`launch_app(inproc) 011-calculator`）覆盖，本计划不重做，只核独立模式下的请求与拒绝路径 |
| AV 端入口 | 组件面 `ace_node_desktop_window.exe --source src/front/app.at`（prep=`prepare_component_source`→`NodeDesktopBridge::load`）；包面 `--package "app::app=src/front/app.at" --entry app::app` |
| A2Vue 端入口 | `AUTO_UI_ACE_VUE=1 AUTO_UI_TOOL_BIN=<本树 auto-ui-tool> RUST_MIN_STACK=67108864 auto.exe build --render vue --gen-only`（原项目根），后续 `pnpm install --offline` + `pnpm run build` + Playwright 真浏览器 |
| 工具身份（本树 debug，`--locked --offline -j4`） | `ace_node_desktop_window.exe` SHA256 `7dbc9726…becc471`（fresh 构建 4m54s）；`auto-ui-tool.exe`（`--features ace-vue`）`6efac7bb…3e31b4b07`（2m50s）；`p122_diag.exe` 诊断例程（24s） |
| 环境 | Windows x64、Cargo/rustc 1.98.0、Node 25.2.1 / pnpm 11.6.0；开工时他方 cargo 在跑（PLAN-1068 `prepare-native`，auto-lang），本计划全程 `-j4` 让行 |
| Widgets 范围口径 | `command` 原页按 028 的实际消费面验（`CommandPalette` provided 模式站点）；widgets-gallery 独立 `command` 页归 OS064 owner（1071 T-01「跨仓归 OS064」），不在本计划写面 |

**双端首阻断（逐构造实证；判据=最小骨架可装载后逐臂/逐分支加回）**

| # | 端 | 首阻断 | 实证 | 归属 |
|---|---|---|---|---|
| A1 | AV 组件面 | 模型里的无类型多元素字符串列表字面量：`source.age.structure: unexpected token in a { key: value, … } record literal`（prepared 第 90 行 `var cats = ["all", …]`） | `av-admit-01.log`；变体 `v2`（9 个字段改 `[]str`）越过 → 下一墙 `var ranked = []` | auto-ui prep 源形归一 |
| A2 | AV 组件面 | widget 模型里的记录列表：`var ranked/gridrows = []`（无类型空列表）；`[]RankedRow`/`List<RankedRow>` 均被拒——prep 的 `rewrite_typed_list_field` 会把记录元素类型**空白化**（既有设计：记录列表按视图数据改写），随后 `= []` 落拒 | 变体 `v3`/`v4` | auto-ui prep / 组件面模型边界（119 同族：组件面只收标量与内建元素列表） |
| P1 | AV 包面 + A2Vue | 模型无类型列表不是状态：`.gridrows.len()`、`.cats[ci]`、`.cats_visible = […]` → `source.undefined: no local named 'self'`（`.MoveUp/.MoveDown/.MoveLeft/.MoveRight/.Pick/.RebuildCats`） | `drive.py arms`：逐臂加回骨架；对照 `.Open/.Close/.Escape/.SetQ/.PickCat` exit 0 | auto-ui prep（包面对 widget 自有模型的归一；119 只做了纯 store 单元的 `normalize_store_model`） |
| P2 | AV 包面 | `storage.get/set` 在 **widget handler** 内：`no local named 'storage' in scope`（`.Init`）/ `storage calls require the owning host`（`.Launch`） | 同上 | auto-ui prep（宿主服务仿真 `rewrite_host_storage` 现只接纯 store 单元） |
| P3 | AV 包面 | `use auto.json` → `source.module-missing: unknown module 'auto'`（`.PaletteQuery/.PaletteClose` 用 `json.parse`） | 同上 | auto-ui（组件面已由 `ace_widget_packages` 接 `auto.json`；包面入口未走） |
| P4 | AV 包面 + A2Vue | `.PaletteInvoke` 的 3 处 `return`：`source.syntax: expected fn, found widget`（119 G1 同族误归因） | 同上；A2Vue `vue-admit-01.log` 同串 | auto-ui prep（119 用户裁定①先例：prep 兼容改写，不动 auto-lang grammar） |
| V1 | AV 包面 | palette 分支（`CommandPalette` 站点）加回即 `expected fn, found widget`：`drive.py views` view-0 exit 4；grid/隐藏分支可装载（view-5 exit 5 仅因骨架缺 handler） | `probe/out/view-*.at` | 待 T-02 站点内二分（props 形 / `for … key:` / 条件 style） |
| — | 对照 | 最小骨架（去 view/on/design/bind/use-package）**exit 0、frames=1** | `drive.py skeleton` | 无缺口 |

- A2Vue 首阻断与包面同串（`ace.package.app: source.syntax: expected fn, found widget`，`vue-admit-01.log` exit 1，1.257s）：严格 lane 先过单单元 `package_candidates`，故 P1–P4/V1 同为其前墙。
- 证据目录 `D:/autostack/plan-artifacts/plan-122/`：`build-0{1..5}.log`、`av-admit-0{1,2}.{log,json}`、`vue-admit-01.log`、`prepared-01.at`、`probe/{drive.py,v1..v8.py,w2..w5.py,out/}`。注：`w5`/`v5`/`v6` 变体因探针自身缺陷（缩进/多重共存）结论作废，不引用。
- 探针纪律：`auto build` 会在示例目录生成 `deps/` junction——每轮后已删除，复核 `ReparsePoint` 计数 = 0。

2026-11-24 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: T-02 判据面收敛——生产入口勘定 + 模拟归一后的余墙清单 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/auto-ui | branch: plan-122-dev | base_commit: 7f29547a | code_commit: be882088（诊断例程 `p122_diag`，无产品代码改动）| dependency_revisions: auto-lang 27a572afb, auto-web 0cfc7c7, auto-down 456c86ac | task_ids: T-02（进行中）| blockers: 无（缺口见余墙表，均在 auto-ui prep/宿主面）| next_responsible_role: work（T-02 续：prep 包面目标归一）

**入口勘定修正（承 PLAN-118 §9 :122）**：带 widget 级 `use { package: … }` 导入的源，AV 生产入口是 `--source src/front/app.at`（组件面 prep → `NodeDesktopBridge::load` 自动走 AGE 包面，`ace_widget_packages::append_widget_packages` 组包）。原源直喂 `--package`（T-01 的 P1–P4/V1 实验面）**不是**生产入口：其 `component-package-unresolved: missing project component package command_palette` 即缺工程根所致。故 T-01 的 P1–P4 是「未 prep 源」在包面判据下的构造级证据，修法统一落在 prep。

**判据面（已固化，可复跑）**：`plan-artifacts/plan-122/probe/drive.py <group>`（`FACE=package|component`、`BASE=<变体>`、`KEEP_PKG=1`、`ERRLEN=n`）——最小骨架去 view/on/design/bind 后 exit 0（对照），再逐臂/逐视图分支/逐站点加回。包面最小骨架 + 保留包导入的对照：`site-ctl` exit 0、`site-nested-if` exit 0；`CommandPalette` 空站点即 `component-package-unresolved`（= 缺工程根，非站点语法）。

**模拟归一（`probe/v11.py` → `v11.at`，仅探针、非产品改动）**：模型字符串字面量列表→`List<str>`、`ranked/gridrows/recent`→`List<RankedRow|GridRow|str>` + 前置合成 `type`、`storage.get/set`→`.__st_*` 模型字段、`.PaletteInvoke` 三处 `return`→`available && offered` 合并守卫。包面加回结果：

| 臂 | 结果 |
|---|---|
| `.Init .Open .Close .SetQ .PickCat .MoveUp .MoveDown .MoveLeft .MoveRight .Pick .Escape .PaletteQuery .PaletteClose .RebuildCats .SwitchMode .ShowGrid` | **exit 0**（16 臂全过；`json.parse` 在无 `use auto.json` 时可解析） |
| `.ApplyFilter` | 仅因骨架缺 `RebuildCats`（`unknown widget message RebuildCats`）——**组合未测**，非缺口结论 |
| `.Launch` | `verify widget runtime MIR …: mir.use-after-move: read of moved slot __age_hl_0_0_0_nr (list source)`——局部列表 `nr` 在 `nr.push(name)` 后于嵌套 `if` 内再 `nr.len()`/`nr.push(...)` |
| `.PaletteInvoke` | 去 `return` 后仍 `expected fn, found widget`——另有未定位构造（候选：`let`、`request.<field>` 连读、`json.stringify` 记录字面量、`for id in .palette_ids`） |

**余墙清单（T-02 续做顺序）**

| # | 墙 | 端 | 拟修位置 |
|---|---|---|---|
| W1 | 模型字符串字面量列表 `var cats = ["all", …]`：组件面收 `[]str`、拒 `List<str>`；包面反之 | AV `--source` + A2Vue | prep：按 `package_face_target` 分拼写归一 |
| W2 | widget 自有模型的记录列表/无类型空列表：`rewrite_typed_list_field` 把记录类型空白化后 `= []` 落拒；包面需 `List<T>` + 前置 `type` | 同上 | prep：包面目标对 widget 模型复用 `normalize_store_model` 的定型/合成 `type` 推断 |
| W3 | `.PaletteInvoke` 的 `return`（119 G1 同族）+ 第二构造 | 同上 | prep：widget handler 级控制转移改写（`rewrite_store_control_flow` 同法） |
| W4 | `.Launch` 局部列表 push 后复用 → `mir.use-after-move` | 同上 | 先探最小形（声明/初值/嵌套内 push）；prep 等价改写（如先算后单次赋值），不可达则按 §10 报裁定 |
| W5 | `.ApplyFilter` 全量（`let`、`for … in .ranked`、`scored[bi].score`、`used[best] = 1`、`List<str>` 局部、`keywords: []`） | 同上 | 与 `RebuildCats` 成对加回后首测 |
| W6 | A2Vue 严格 lane 消费同一 prep 源（119 先例：lane 入口先 prep） | A2Vue | `auto-ui-tools/src/vue.rs` lane 入口 |

**本轮测试面**：无新增 cargo 用例；全部为探针运行（`p122_diag`、`ace_node_desktop_window` 以 `--hold-ms 1500 --min-frames 1` 运行）。构建：host fresh 4m54s、tool（`ace-vue`）2m50s、diag 24s（均 debug、`-j4`，他方 cargo 并行期间让行）。单次探针耗时**未逐次计量**（各次 exit 于 1.5s hold 窗内或 provider 缓存命中后即返回）——标注为未观测，不作为时序证据。

**探针纪律更正**：①`drive.py` 早期版本剥离 `use { package }` 且视图分支切分含 `} else {` 工件——`views` 组的 view-1/2/6 与 `arm-` 空行均为工件，结论不引用；②`v10`（`storage.set` 多括号、未声明 `offered0`）、`w5`、`v5/v6`（多重共存下 leave-one-out 不翻）作废；③`cv*` 系列建立在含被阻臂的全量 on 块上，不构成视图证据。

2026-11-24 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 2 | from: work | to: work | status: executing | outcome: pass（检查点：T-01 完成、T-02 判据面收敛）| worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: be882088 | next: work（T-02 续，余墙 W1–W6）

2026-11-24 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: T-02 首段——W1/W2 落地（包面目标 widget 模型列表归一），余墙降到构造级 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/auto-ui | branch: plan-122-dev | base_commit: 7f29547a | code_commit: a63defa5 | dependency_revisions: auto-lang 27a572afb, auto-web 0cfc7c7, auto-down 456c86a | task_ids: T-02（进行中）| blockers: 无 | next_responsible_role: work（T-02 续）

**已落地（auto-ui `a63defa5`，全部在 `ace_source_prep.rs`，auto-lang 零改动）**：`prepare_component_source` 对包面目标（widget 级 `use { package: }` 导入）新增 `normalize_widget_model_package`，并停用组件面专用的记录类型空白化 `rewrite_typed_list_field`。
- widget 自有模型里的字符串字面量列表（含多行）→ `List<str>`；`[]T` → `List<T>`；无类型空列表按 push 点定型（局部变量实参回溯记录字面量初值、局部列表 `xs.push(y)` 再回溯一层、`xs[i].field.slice(…)` 取元素字段类型），记录元素合成 `type`（`RankedRow`/`GridrowsRow`）前置到前导 `use` 之后。归一跑两遍（第二遍才能从已定型模型查到 `.xs[i]` 元素类型；已定型行幂等）。
- 实测（`p122_diag dump`，原源零改动）：`cats/cats_visible/apps_*/recent → List<str>`，`ranked → List<RankedRow>`，`gridrows → List<GridrowsRow>`；`storage.get/set` 既有仿真仍在（`.__st_launcher_recent_apps_0..4`）。
- `load_source` 路由实证：prep 源先过包面 `package_candidates`，失败才回落组件面——此前看到的 `source.age.structure` 是**次生**错误；诊断例程新增 `pkgprep` 面（prep 后源直喂包面）取首生诊断。

**构造级余墙（`pkgprep` 面逐构造探针，`probe/exp*.py`）**

| # | 构造 | 包面判据 | 状态 |
|---|---|---|---|
| G-a | `for item in .ranked { … }`（对模型列表 for-in；空 body 即拒） | `source.undefined: no local named self` | **缺口**，prep 需等价改写（下标循环形；注意 119 的整元素读限制） |
| G-b | 记录字面量字段读列表元素：`var srow = { name: .apps_names[0], title: .apps_titles[0], score: 1 }` / `xs.push({…同形…})` | `verify.view-escape: a whole owned element is not a value; project a field or use remove` | **缺口**（119 G4 同族；`normalize_store_element_ownership` 现只接纯 store 单元）。对照：`var lt str = .apps_lts[0]` 单独读**通过** |
| G-c | 打分/选择排序分支（`if ql != ""` 的 else 体）整体 | 整模块回退 `expected fn, found widget`（无位置） | **未定位**；需在其 16 空格缩进的语句层做加回扫描 |
| G-d | 空查询分支（`if ql == ""` 体） | `no local named self` @ 变体 213 行 | **未定位**（候选同 G-b：`var row = { i: .ranked.len(), name: .apps_names[ai], … }`） |
| G-e | `.Launch` 局部列表 `nr` push 后复用 | `mir.use-after-move: read of moved slot …_nr (list source)` | **缺口**；与 G-b 可能同根（`nr.push(.recent[oi])` 读列表元素） |
| G-f | `.PaletteInvoke` 去 `return` 后仍回退 | 整模块回退 | **未定位** |
| G-g | 裸 `List` 模型字段 `var palette_items List = []` | `no local named self` | **缺口**：归一只认 `[]T`/无类型，裸 `List` 未定型（元素为 7 字段记录，`keywords: []`） |
| — | 对照（**通过**）：`let`、`used.push(0)` + `used[0] = 1`、嵌套 `while`、`.slice`、`used = []`、`var lt str = .apps_lts[0]`、`if .visible == "1" && …` 嵌套、`storage`→`.__st_*`、`json.parse` | exit 0 | 无缺口 |

- **探针工件登记（结论不引用）**：逐臂/逐语句扫描在「被测块依赖其它块」时会把无关诊断带出——例：去掉 `.ApplyFilter` 后记录列表推不出类型，`Move*/Pick` 即报 `self` 未定义（非缺口）；块切分器对 `if/else` 与同行拼接会产出 `} else {` 碎片与 `}        .Arm` 同行残句。现行判据：最小骨架 exit 0 + **单构造加回**（`probe/exp2.py`、`exp3.py`），只信单构造结果。
- **待清理件（落主前必须移除）**：`ace_source_prep.rs` 内 3 处 `P122_DEBUG` 环境开关的 `eprintln!`（推断失败定位用）；未跟踪探针工程 `examples/ui/p122-probe/`；`plan-artifacts/plan-122/patch_*.py`（一次性补丁脚本）。

2026-11-24 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 3 | from: work | to: work | status: executing | outcome: pass（检查点：W1/W2 落地 a63defa5；余墙 G-a…G-g）| worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: a63defa5 | next: work（T-02 续）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: T-02 主段——028 自有 handler 块在包面全通过；palette 模式卡在 096 组件包的语言面能力 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/auto-ui | branch: plan-122-dev | base_commit: 7f29547a | code_commit: 7ac9d0ee（a63defa5…7ac9d0ee 共 8 笔，全部在 `ace_source_prep.rs`；auto-lang 零改动）| dependency_revisions: auto-lang 27a572afb, auto-web 0cfc7c7, auto-down 456c86ac | task_ids: T-02（进行中）| blockers: 见 §10 Q1（需裁定）；A2Vue lane 入口 W6 仍可独立推进 | next_responsible_role: work（W6 → 视裁定）

**已落地（`prepare_component_source`，仅包面目标 `uses_widget_packages`）**

| 改写 | 包面判据（实证） |
|---|---|
| widget 模型列表归一：字符串字面量列表（含多行）/无类型空列表/裸 `List`/`[]T` → `List<T>`，记录元素合成 `type`（`RankedRow`/`GridrowsRow`/`PaletteItemsRow`）；定型来源含 push 实参回溯（局部变量、局部列表 push、`xs[i].f` 投影）与 `.field = <local>` 赋值来源 | 无类型列表不是状态：`no local named self`；裸 `List` 赋值：`move-required` |
| `for x in .list {…}` → 计数器 + 条件 `for`，`x.f`/裸 `x` → `.list[i].f`/`.list[i]` | 对模型列表 for-in：`no local named self` |
| 记录字面量字段值读列表元素 → 提升为**带类型**局部（元素读上直接调方法的先绑元素再调） | `verify.view-escape: a whole owned element is not a value`；Dyn 接收者：`no builtin method slice on receiver type Dyn` |
| `var R = {…}; .list.push(R)` → `.list.push({…})` | 记录局部 push 进模型列表：`view-escape` / `mir.list-type` |
| `.field = <局部列表>` 下移到该局部最后一次读之后（只对 `var L = […]`，跨过语句不读写该字段） | `mir.use-after-move: read of moved slot … (list source)` |
| `let L = if c { a } else { <str 局部> }` 且其后仍读该局部 → `else { <局部> + "" }` | `mir.use-after-move … (clone source)` |
| 记录字面量里 `[]` 字段值 → `var __v List<str> = []` | `field … has type list, found list` |
| 条件跨行的 `if` 折成一行；handler 内 `return`/`break` 复用 119 的标志位改写 | 整模块回退 `expected fn, found widget` |

**判据结果（`plan-artifacts/plan-122/probe/`，`pb.py` 底座 + `p13/p15/p16/p19`）**

| 用例 | 结果 |
|---|---|
| `.ApplyFilter` 整臂（骨架 + Init + RebuildCats） | **exit 0**（`p13` y7-all） |
| 全部 18 臂 + 最小视图，生产入口 `--source` 的前置判据（prep 后源走包面） | **exit 0**（`p19` pre18-Launch） |
| 固定底座逐臂加回（16 臂） | **16/16 exit 0**（`p15`） |
| 视图隐藏分支 | **exit 0**（`p16` v5-hidden） |
| 视图 palette 分支（`CommandPalette` 空站点即触发） | **exit 4**：`source.syntax: module command_palette::command_palette: expected fn, found widget`（`p16` v1-cp-empty） |
| 视图 grid 分支 | **exit 4**（`p16` v4-grid，未单独归因——palette 分支解除后复测） |

**首阻断归因（组件包侧，`probe/p20.py`，对包副本做消融）**：被拒的不是 `CommandPalette` widget 本身（去 `computed`/`on`/具名事件/视图均同错），而是其依赖模块 `palette_data.at` 的模块级函数签名——`pub fn palette_commands(items List<PaletteCommand>) List<PaletteCommand>`：`source.syntax: module command_palette::palette_data: expected ',' or ')', found '<'`。对应 auto-lang 明文规则：`experimental/ace/crates/core/src/source/resolve.rs`「List-typed fields/parameters/results are not part of this source profile (v1 lists are function-local values)」。即 **096 交付的 CommandPalette 组件包从未以 AGE 包面为验收面**（096 §7 只验 Windows Native VM 与 Vue），028 的 palette 主模式在 AV 上因此没有可装载的组件。**prep 源形改写不可达**（函数签名里的 List 类型是语言 profile 的能力边界，非拼写）。

**A2Vue 严格入口现状**：`vue-admit-02.log`（工具重建后）仍为 `ace.package.app: source.syntax: expected fn, found widget`——Vue lane 入口尚未消费 prep 源（W6，本计划自有工作），与组件包缺口无关；W6 完成后才能判定 A2Vue 是否同样受 Q1 影响。

**回归面（本会话实测）**：`cargo test --locked --offline -j4 -p auto-ui-runtime --features ace-bridge --lib ace_source_prep::` → **22 通过 / 1 失败**，套件 0.67s（构建 1m46s，debug）。唯一红 `real_u03_apps_load_through_desktop_bridge`（015-notes `st_notes []Note`）在本计划基面（改动 stash 后）**同例同 panic**（`test-prep-baseline.log`，0.58s）——既有基线红，非本计划引入；与 119 §9 记录一致。**无新增 cargo 用例**（T-02 的永久回归用例尚未写——交接前必须补，见下）。单例耗时未逐例计量（套件 0.67s / 23 例）。

**本计划新增改写的永久回归用例（待补，落主前）**：上述 8 条改写各需一条正例（028 真语料片段经 prep 后断言产出形）与一条反例（非包面目标不改写 / 推不出定型则原样保留）。另需把 `p19 pre18-Launch`（全 handler 块包面装载）固化为一条集成用例。

**待清理件（落主前）**：未跟踪探针工程 `examples/ui/p122-probe/`；`plan-artifacts/plan-122/patch_*.py`、`cleanup_debug.py`（一次性脚本）。

**Q1（2026-11-25，AV 腿，需用户裁定）**：028 的 palette 主模式依赖 096 的 `CommandPalette` 组件包；该包的 `palette_data.at`/`palette_search.at` 用模块级函数以 `List<记录>` 为参数/返回值，AGE 包面 profile 明文不收（auto-lang `resolve.rs` v1 规则）。028 自有 handler 块已全过包面，AV 腿现在只卡在这里。prep 源形改写不可达。选项：

1. **扩 auto-lang 语言面**：AGE 包面允许模块级函数的 `List<T>` 参数/返回值（grammar + resolve + MIR + 两端发射，带正反回归）。正解，但是语言 owner 的写面，体量最大；由本计划的 auto-lang 树做需你明确授权（先例：119 的 G5/G6 裁定）。
2. **在 auto-ui prep 侧把组件包的函数改写成无 List 签名的等价形**（117 的标量 helper 手法：`palette_commands`/`palette_rows`/`palette_active`/`palette_move` 等 11 个函数逐个拆解内联）。不动 auto-lang；体量大、语义保真风险高，且改写对象是 096 的已交付组件源（每次 prep 重写）。
3. **改验收口径**：AV 腿的 palette 模式以 VM/Iced 真实窗口证据交付（028 原 `auto run -r vm` 即 Iced 真窗；096 已有 Native VM 的 Launcher provided 证据），AGE 包面留给组件 owner。需你批准变更 §6 V-03 的口径。
4. **挂起 AV 腿并移交**：由 096/组件 owner 或新建 AutoLang 计划交付「CommandPalette 的 AGE 包面能力」，本计划先做 A2Vue 腿（W6 之后判定是否同受影响），AV 腿待其落主后复验。

我的建议：先让我做完 W6（A2Vue lane 消费 prep 源，本计划自有、不受 Q1 影响），用结果判断 A2Vue 是否也撞同一面；若两端同受影响，选 1 最彻底、选 3 最快。在你裁定前我不动 auto-lang，也不改 096 的组件源。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 4 | from: work | to: work | status: executing | outcome: pass（检查点：handler 块包面全通过；§10 Q1 待裁定，W6 可独立推进）| worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: 7ac9d0ee | next: work（W6）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: T-02 可达部分完成——028 自有源在 AV 与 A2Vue 两个入口均被受理；两端共同止于 Q1 | outcome: partial（余量全部依赖 §10 Q1 裁定）| worktree_path: D:/autostack/.wt/ui-122/auto-ui | branch: plan-122-dev | base_commit: 7f29547a | code_commit: 8e7ce8c0（a63defa5…8e7ce8c0 共 10 笔：`ace_source_prep.rs`、新 `ace_source_prep_plan122_tests.rs`、`ace_package_sfc.rs`、`auto-ui-tools/src/vue.rs`；auto-lang 零改动）| dependency_revisions: auto-lang 27a572afb, auto-web 0cfc7c7, auto-down 456c86ac | task_ids: T-02（代码面完成，AV/A2Vue 实跑待 Q1）| blockers: §10 Q1 | next_responsible_role: user（裁定）→ work

**本段新增**
- **W6（A2Vue 入口对齐）**：`vue.rs::ace_front` 原先把**原始** `app.at` 交给 `generate_linked_front_sfc`（路由判定也用原始源 AST）——改为包面生成器交组件面 prep 后的源；`generate_linked_front_sfc` 在单单元 inspection 前做与 AV 入口 `load_source` 相同的前置归一（`normalize_package_module_placeholders`）。
- **`else` 分支移动守卫泛化**：原实现只认 `let L = if …`，改为按「then 分支是字符串字面量 + 所在语句是 `let`/`var`/赋值绑定」判定，`else` 分支体单行/多行皆可，「其后仍读」限定在**同一臂内**（反例实证：扫全 `on` 块会被后续臂的同名局部误触发）。
- **永久回归**：新增 `crates/auto-ui-runtime/src/ui/ace_source_prep_plan122_tests.rs`（`ace_source_prep` 的子模块），14 条。

**生产入口实测（`plan-artifacts/plan-122/probe/p21.py`，`FACE=component` = `ace_node_desktop_window --source`）**

| 变体 | 结果 |
|---|---|
| 原源，仅视图换成最小（`design`/`bind`/`use auto.json`/全部 handler/prep 注入的 helper fn 均保留） | **LOAD OK** |
| 原源，仅 `CommandPalette` 站点换成占位容器（grid 分支 + 隐藏分支的完整视图） | **LOAD OK** |
| 原源原样 | exit 4：`source.syntax: module command_palette::command_palette: expected fn, found widget` |

即 028 的模型、全部 handler、grid/隐藏视图分支在 AGE 包面**全部可装载**；AV 腿唯一剩余阻断是 `CommandPalette` 站点所依赖的组件包（Q1）。

**A2Vue 严格入口实测**：prep 产物在诊断例程与工具进程间**逐字节相同**（33516 字节，`cmp` 一致）；单单元 inspection 在带 `CommandPalette` 站点的源上回退（`linked first-inspection error=source.syntax: expected fn, found widget`，`vue-admit-06.log`）。包面 SFC 通道只在**实际使用**了 widget 包站点时才产出（`append_widget_packages` 为空即 `Ok(None)`），因此 028 在 A2Vue 上只能带着 `CommandPalette` 走包面——**与 AV 同受 Q1 影响**。

**纠正上一检查点的一处推断**：此前记「视图 grid 分支 exit 4，未单独归因」。实测 grid 分支无缺口；当时的失败来自探针面 `pkgprep` 不带工程路径、解析不了组件包（该面上连内建 `mouse-area` 都报 `component-package-unresolved`）。视图级结论一律以生产入口为准。

**测试面（本会话实测，均 debug、`-j4`）**

| 模块 / 范围 | 结果 | 构建准备 | 发现 | 执行 | 清理 |
|---|---|---|---|---|---|
| `ace_source_prep::`（含新增 14 条） | 36 通过 / 1 失败（`real_u03_apps_load_through_desktop_bridge`，既有基线红，见上轮 stash 复现）| 1m46s | 未单计 | 3.44s | 无（临时目录随用例删除）|
| `ace_package_sfc::` | 5 通过 | 54s | 未单计 | 13.02s | 无 |
| `auto-ui-tools --test plan980_ace_vue_tool_wiring` | 1 通过 | 52s | 未单计 | 3.46s | 无 |

新增用例（逐例单独运行，`-- --exact`，含建临时工程与清理；`test-plan122-timing.txt`）：

| 用例 | 行为与 oracle | 耗时 | ≤10s |
|---|---|---|---|
| `plan122_types_widget_model_lists_for_package_targets` | 字面量/无类型/裸 `List` 模型字段 → `List<str>`/`List<RankedRow>`/`List<ItemsRow>` + 合成 `type`；赋值来源的局部列表带同元素类型 | 0.06s | 是 |
| `plan122_component_targets_keep_their_model_spelling` | 反例：无包导入的源不归一、不合成类型 | 0.00s | 是 |
| `plan122_leaves_an_uninferrable_list_untouched` | 反例：无 push 点的空列表原样保留 | 0.00s | 是 |
| `plan122_for_in_over_a_model_list_becomes_an_indexed_loop` | 计数器 + 条件 `for`、字段投影、尾推进 | 0.00s | 是 |
| `plan122_for_in_bare_item_reads_become_subscript_reads` | 裸 `item` → `.list[i]` | 0.01s | 是 |
| `plan122_record_element_reads_are_hoisted_as_typed_locals` | 记录局部内联进 push；字段值提升为带类型局部；元素读先绑定再调方法；局部记录列表取字段 | 0.01s | 是 |
| `plan122_does_not_inline_a_record_local_used_elsewhere` | 反例：下一处使用不是 push 实参时不内联 | 0.00s | 是 |
| `plan122_model_list_move_is_delayed_past_the_last_local_read` | `.field = L` 晚于 `L` 的最后一次读，其后无关语句不被卷入 | 0.00s | 是 |
| `plan122_keeps_a_model_assignment_in_place_when_the_field_is_read_after` | 反例：其间读写同一模型字段时保持原序 | 0.00s | 是 |
| `plan122_guards_an_else_branch_that_moves_a_later_used_string_local` | `else { g }` → `else { g + "" }`；反例：同臂其后不再读则不动 | 0.01s | 是 |
| `plan122_empty_list_record_fields_become_typed_locals` | `[]` 字段值 → `List<str>` 局部，合成类型字段为 `List<str>` | 0.00s | 是 |
| `plan122_handler_returns_become_flags_including_multiline_conditions` | 跨行条件折行 + `return` → `__p119_ret` 守卫 | 0.01s | 是 |
| `plan122_a_handler_without_control_flow_keeps_its_text` | 反例：无控制转移的 handler 文本不变 | 0.00s | 是 |
| `plan122_launcher_handlers_load_through_the_package_face` | 028 真语料（视图换最小）经 prep 后 `load_package` 成功 | 3.56s | 是 |

- 用例编写中被测试纠正的实现缺陷 1 处（`else` 守卫的适用范围与臂内限定），被纠正的用例断言 3 处（守卫计数、原序用例的「其后读」对象、集成用例的模型断言）——均已在 `8e7ce8c0` 收敛。

**顺带发现（非本计划写面，未改）**：master 上留有 PLAN-119 的临时调试写盘——`ace_package_sfc.rs` 的 `p119_store_count`/`p119_dump_units`/两处 `fallback.log` 与 `vue.rs` 的 `call.log`、`P119_VUE_DUMP`，均指向绝对路径 `D:/autostack/plan-artifacts/plan-119/`（该目录已在 119 归档时删除）。119 §9 的复审记录称「临时诊断已清零、全树 grep = 0」，与此不符。建议单独一笔 fix 清理。

**待清理件（落主前）**：未跟踪探针工程 `examples/ui/p122-probe/`；`plan-artifacts/plan-122/{patch_*.py,cleanup_debug*.py}`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 5 | from: work | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: 8e7ce8c0 | next: user（§10 Q1：AV 与 A2Vue 两腿共同止于 CommandPalette 组件包的 fn `List<>` 语言面能力）

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 6 | from: user | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: 8e7ce8c0 | next: user（§10 Q1，等待轮 2/3）

- 等待轮 2/3：§10 Q1 未裁定。本轮不做实现、不跑检查。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 7 | from: user | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: 8e7ce8c0 | next: user

- 等待轮 3/3：§10 Q1 连续三轮无裁定 → 目标标 `blocked`。检查点保留：工作树 `plan-122-dev@8e7ce8c0`（两树干净，仅未跟踪探针工程 `examples/ui/p122-probe/`）、主检出簿记至本笔。**解除阻塞的唯一动作**：用户对 §10 Q1 四个选项给出裁定；同一目标（`/goal 完成计划122`）可直接续跑，从 T-02 余量 → T-03 AV 实跑继续。

2026-11-25 §10 裁定结果（用户：**选 1**）：扩 auto-lang 语言面——AGE 包面允许模块级函数的 `List<T>` 参数/返回值；**授权在 plan-122-dev 的 auto-lang 树内改语言 owner 写面**（grammar/resolve/MIR/两端发射，带正反回归）。不动 096 组件源，不改验收口径。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 8 | from: user | to: work | status: executing | outcome: pass（裁定落定，续跑）| worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8e7ce8c0 / auto-lang 27a572afb | next: work（T-02 余量：auto-lang 包面 fn List<T>）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: Q1 裁定①落地前的事实更正——CommandPalette 过不了 AGE 包面的真实缺口清单 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui 7f29547a / auto-lang 27a572afb | code_commit: auto-ui 8e7ce8c0 / auto-lang 未提交（仅临时复现用例）| task_ids: T-02（进行中）| blockers: 无 | next_responsible_role: work

**对 Q1 表述的更正（重要）**：Q1 把阻塞描述为「AGE 包面不收模块级函数的 `List<T>` 参数/返回值」。在 auto-lang 树里直接编译真实的 `command-palette` 包（临时用例 `crates/av/tests/cases/plan981_age_package_av.rs::p122_tmp_real_command_palette_package`，模块源由 `P122_CP_DIR` 指定；驱动 `plan-artifacts/plan-122/probe/cpbisect.py`）后，事实是：

| # | 事实 | 证据 |
|---|---|---|
| F1 | **函数的 `List<记录>` 参数/返回值在 AGE 包面本就受检**——`palette_data.at` 去掉首行 `use auto.json` 后原样通过解析（含 `pub fn palette_commands(items List<PaletteCommand>) List<PaletteCommand>`）；语言仓既有用例 `p114_…`（`pub fn count_children(nodes List<TreeNode>, …)`）同理 | `f0-data-as-is`：错误推进到后段 `source.age.msg-unknown` |
| F2 | `resolve.rs` 那条「List-typed fields/parameters/results are not part of this source profile」**不是**本例的触发点：`age_package.rs` 在绑定阶段对带 List 签名的函数已自动切到聚合面（`function_has_typed_list` → `SourceProfile::Auto`） | `age_package.rs` profile 选择段 |
| F3 | `palette_data`/`palette_search` 在 auto-ui 流程里被拒的首因是**旧式导入 `use auto.json` 未被归一**（auto-ui 的 `normalize_legacy_json_import` 依赖 VM 解析先成功；语言仓里 AGE 文法不收该行）。属 auto-ui 装配面，**不需要改语言** | 语言仓去掉该行即过；`ace_widget_packages.rs:206/332` |
| F4 | **语言面真实缺口①：node handler 里的 `return`**。`CommandPalette` 的 `on {}` 有 18 处 `return`；任一含 `return` 的臂单独加回即整模块回退（`expected fn, found widget`），把 `return` 换成空操作后 9 臂中 8 臂可解析。AGE handler 语句文法无控制转移（119 G1 同根，当时由 auto-ui 的标志位改写绕过） | `x-armNN`、`h-armNN` |
| F5 | **语言面真实缺口②：widget 能继续编译时出现的派生源语法失败**——报错被按 span 反查定位成 `module palette_data: expected ',' or ')', found '<'`，但同一份 `palette_data` 在 widget 停在前段时能过；触发条件是 `msg` 与 handler 对得上、进入更深的阶段。失败文本是某个**派生源**（待定位是哪一步），不是 `palette_data` 原文 | `m-tick` / `m-real-model` 失败 vs `m-typed1` 等停在前段 |
| F6 | **语言面真实缺口③：视图构造**——`for mount in .bindings key: mount { dialog (…) { … } }` 分支单独加回即回退；`computed` 的多行条件表达式同样未通过 | `h-real-view`、`h-real-view-computed`、`s-view00` |
| — | 对照（**已通过**）：widget 参数表（含 `List<PaletteCommand> = []` 默认值）、`use palette_data: …` 多名导入、`msg` 具名事件、`str.uuid()`、`if !.open`、列表重置、handler 自调用、嵌套 if、模块级 fn 的各类循环/早退 | `no-params`…`list-param-nodefault`、`s-tick-*`、`mkfn.py` |

**结论**：裁定①（扩 auto-lang 语言面）方向仍然成立，但要扩的不是「函数 List 签名」，而是 **node handler 的控制转移（`return`）**、**handler 调用辅助函数链路上的派生源受理**、以及 **CommandPalette 用到的视图/`computed` 构造**；另有一处 auto-ui 装配面的 `use auto.json` 归化缺口（F3）。范围与 Q1 表述不同、体量更大；按裁定的目的（让 096 的 CommandPalette 组件包以 AGE 包面为验收面）继续，不回到 prep 改写组件源。

**下一步（T-02 余量）**：
1. auto-ui：依赖包模块的 `use auto.json` 归一不再依赖 VM 解析成功（F3）。
2. auto-lang：AGE handler 语句文法接入 `return`（grammar → CST 投影 → AST 降级 → AV 执行 → A2Vue 发射，带正反回归）（F4）。
3. auto-lang：定位 F5 的派生源与失败构造；定位 F6 的最小触发构造（`for … key:` / `dialog` 站点 / `computed` 表达式）。
4. 每步在语言仓的临时复现用例上以「真实 `command-palette` 包 + 最小宿主 widget」回归。

**临时件登记（落主前必须移除）**：auto-lang 工作树里 `plan981_age_package_av.rs` 末尾的 `p122_tmp_real_command_palette_package`（未提交）；auto-ui 工作树里的 `examples/ui/p122-probe/`；`plan-artifacts/plan-122/probe/cpvar/`。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: CommandPalette 的 AGE 包面缺口定位完成（更正上一检查点的 F3/F5）| outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | code_commit: auto-ui 8e7ce8c0 / auto-lang 未提交（仅临时复现用例）| task_ids: T-02（进行中，待用户确认范围）| next_responsible_role: user（范围确认）

**最终事实（判据：auto-lang 临时用例 `p122_tmp_real_command_palette_package` + `probe/cpbisect.py` 变体；`module X` 标签是绑定器按顺序报的首个失败模块）**

| 缺口 | 触发构造 | 判据 | 出现在 |
|---|---|---|---|
| **L1** | node handler 里的 `return` | 任一含 `return` 的臂加回即 `expected fn, found widget`；中和后 9 臂中 8 臂可解析 | `command_palette.at` 18 处 |
| **L2** | 模块级 fn 体内的 `for x in <列表> {…}` | 最小函数 `pub fn f(items List<T>) … { for item in items {…} }` 失败；同签名去掉 for-in 即过 | `palette_data.at` |
| **L3** | 模块级 fn 体内的 `while`（该 profile 要求条件 `for`） | `source.unsupported: while is not part of this source profile; conditional loops use for <condition>` | `palette_search.at` |
| **L4** | 视图/`computed` 构造（`for m in .xs key: m { dialog (…) {…} }` 分支、`computed` 的多行条件表达式）；最小触发构造未细分 | `h-real-view`、`h-real-view-computed`、`s-view00` | `command_palette.at` |

**更正**：
- 上一检查点的 **F3 作废**：`use auto.json` 保留/去掉结果完全相同（`j0`=`j1`、`j2`=`j3`），它不是缺口，auto-ui 侧无需改动。
- 上一检查点的 **F5 改写为 L2**：所谓「派生源」不存在——绑定器按模块顺序报首个失败，之前「去掉 json 就过了」是因为 widget 在前段失败、`palette_data` 根本没被解析到（判据用例换成能走到绑定的 widget 后即稳定复现）。
- **函数签名里的 `List<记录>` 参数/返回值在 AGE 包面完全受检**（`d6`/`d7`/`d8`、`b0`/`b1`/`b3`–`b7`）。Q1 对缺口的描述（以及 `resolve.rs` 那条规则）与本例无关。

**与既有事实的关系**：L1/L2 与 119 在 038 上遇到的是同一族（当时用户裁定①由 auto-ui prep 的标志位/下标循环改写绕过，未扩语法）；本计划 T-02 对 028 自有源用的也是同一套 prep 改写。L1–L4 合起来是「AGE 相对 VM 的语言面差距」的一部分，auto-lang 主检出上已有一份在改的 `docs/design/strategy/av-autovm-language-parity.md`（他人在写）。

**待用户确认的范围问题（见 §10 Q2）**：裁定①授权的是「扩 auto-lang 语言面让包面接受模块级函数的 `List<T>` 参数/返回值」；该能力已存在，实际要扩的是上表 L1–L4 四族，体量与性质都与原表述不同，且 L1 正是 119 时用户选择不扩语法的那一项。在确认前不动 auto-lang 语法。

**Q2（2026-11-25，需用户确认）**：裁定①所指的「函数 `List<T>` 参数/返回值」在 AGE 包面已受检，不是缺口。096 的 CommandPalette 过不了 AGE 包面的真实原因是四族语言面差距：L1 handler `return`、L2 函数体内 `for x in <列表>`、L3 函数体内 `while`、L4 视图/`computed` 构造。请确认走哪条：

1. **仍扩 auto-lang（原裁定①的精神）**：逐族补 L1–L4（文法 + 投影 + 降级 + AV 执行 + A2Vue 发射，各带正反回归）。L4 尚未细分，体量未定；与 auto-lang 上在写的 language-parity 工作有重叠。
2. **改用 auto-ui 侧已有的 prep 改写处理依赖组件包**：`append_widget_packages` 装配依赖模块时套用本计划/119 已有的改写（`return`→标志位、for-in→下标循环、`while`→条件 `for`），L4 的视图/`computed` 构造再单独定位。不动 auto-lang，也不改 096 的源文件（每次装配时改写）。这实际上接近原 Q1 的选项 2，但复用现成机制，成本远低于当时估计。
3. **原选项 3**：AV 腿 palette 模式以 VM/Iced 真实窗口证据交付，改 §6 V-03 口径。
4. **挂起移交**给 language-parity / 096 组件 owner。

我的建议：先走 2 把 L1–L3 清掉（现成机制、当天可见结果），L4 定位后若是小构造一并用改写处理，确实需要语言能力的再单独立项——这样不占用语言 owner 的写面，也不会与在写的 parity 工作冲突。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 9 | from: work | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8e7ce8c0 | next: user（§10 Q2：裁定①所指能力已存在，真实缺口为 L1–L4，请确认范围）

2026-11-25 §10 裁定结果（用户：**Q2 选 2**）：用 auto-ui 侧现成的 prep 改写处理依赖组件包（装配依赖模块时套用 `return`→标志位、for-in→下标循环、`while`→条件 `for` 等），L4 定位后另行确定；**不动 auto-lang，不改 096 的源文件**。裁定①（扩 auto-lang 语言面）随之作废，auto-lang 树不产生提交。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 10 | from: user | to: work | status: executing | outcome: pass（裁定落定，续跑）| worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8e7ce8c0 | next: work（T-02 余量：依赖组件包装配改写）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r1 | checkpoint: Q2 选 2 后的可行性量化——AGE 包面对依赖组件包的受理表 | outcome: partial（选 2 的成本远高于估计，见 §10 Q3）| worktree_path: D:/autostack/.wt/ui-122/auto-ui | code_commit: 8e7ce8c0（本轮无代码改动；auto-lang 零改动，临时用例已撤）| task_ids: T-02（进行中）| next_responsible_role: user（Q3）

**判据**：auto-lang 临时用例（已撤）对变体模块直接编译，`plan-artifacts/plan-122/probe/fnprobe.py`。「通过」= 模块绑定/检查通过或错误推进到无关的后续检查。

| 位置 | **受检** | **不受检** |
|---|---|---|
| 模块级 fn 签名 | `List<记录>` 参数与返回值；多参数 | — |
| fn 体·循环 | 条件 `for`；`break`；循环内 `return`；下标读参数列表元素的字段（`items[i].n`）；带类型的元素局部量后只读字段（`var item R = items[i]; item.n`）；`out.push(items[i])` | `for x in <列表>`；`while`（仅在不含 List 类型的模块里被拒；带 List 签名时切到聚合面后可用）；`else if` 链 |
| fn 体·值 | 整个列表作实参/返回值（`json.stringify(items)`、`return items`、`return out`）；`if` 表达式（含记录字面量字段内）；`&&`/`||`/`!`；负数字面量初值 | **整条记录元素作为值**（传参 `g(items[0], …)`、`json.stringify(items[0])`、`out.push(item)`：`view-escape`）；**局部 `List<str>` 的元素读**（`ids[0]`/`ids.get(0)`，即使先绑定到带类型局部量）；`.substr()` 结果直接作 `-> str` 返回（`expected str, found Str`） |
| fn 体·文本 | `.starts_with`、`.contains`、字符串拼接 | — |
| widget·handler | `str.uuid()`、`if !.open`、列表重置、handler 自调用、嵌套 if | `return`（文法无控制转移） |
| widget·视图 | `dialog (…)`、`slot {}`、`input (value: .draft + "", disabled: !.editing, onkeydown.up.prevent: …)`、带方括号的 style、`else if` 链、`if .rows.len() == 0`、不带 key 的 `for x in .list` | `for x in .list key: x {…}` 的 `key:` 子句 |
| widget·computed | if 表达式、`else if` 链、`.len()` | 表达式跨行续写（行尾 `&&`） |
| 导入 | `use auto.json`、多名导入 | — |

**对照 096 组件源，逐函数可改性**：

| 函数 | 用到的不受检构造 | 机械改写可解？ |
|---|---|---|
| `command_palette.at` 的 18 处 handler `return` | 控制转移 | 可（现成标志位改写） |
| `command_palette.at` 视图 `for … key:`、`computed` 续行 | 两处语法 | 可（去 `key:`、折行） |
| `palette_data`：`palette_error`、`palette_rows`、`palette_active` | for-in、`break`、多行条件 | 大体可（下标循环 + 字段投影） |
| `palette_data`：`palette_commands` | `json.parse(json.stringify(item))` 后按 `json.has_key` 重建记录 | **不可**——整条元素作值；对带类型输入它是恒等映射，但这是语义判断，不是模式 |
| `palette_data`：`palette_move`（及 `palette_local` 的 `ranks[i]`） | 局部 `List<str>`/`List<int>` 的元素读作返回值 | **不可**——元素读不是值，需改成标量跟踪 |
| `palette_search`：`palette_local` / `palette_rank` | `palette_rank(item, query)` 整条记录传参；`while`；`else if` 链 | 传参**不可**（除非内联并改成字段实参）；其余可 |
| `palette_search`：`palette_trim`、`palette_ascii_lower` | `while`、`else if` 链、`.substr()` 返回 | 部分可；`Str`/`str` 返回面还需逐处转换 |

**结论**：选 2 不是「套用现成机制」。语法层的 6 类可以机械改写，但有 3 个函数（`palette_commands`、`palette_move`、`palette_local`/`palette_rank`）依赖 AGE 包面不承载的语义（整条记录作值、记录的 JSON 反射、局部标量列表的元素值），只能在 prep 里**手写等价实现**——即原 Q1 选项 2 当初的估计（体量大、语义保真风险高）成立，我在 Q2 里说的「成本远低于当时估计」是错的。

**Q3（2026-11-25，需用户裁定）**：Q2 选 2 的前提（复用现成机制、成本低）经量化不成立。AGE 包面不承载「整条记录作值 / 记录的 JSON 反射 / 局部标量列表的元素值」，096 的 CommandPalette 有 3 个函数建立在这些语义上，prep 侧只能手写等价实现。请选：

1. **继续做 prep 侧的依赖包改写层**：6 类机械规则 + 3 个函数的手写等价实现（等于在每次装配时重写 096 的核心逻辑，需要用 VM 行为对照测试保真）。体量大，且这些等价实现没有独立的 owner 归属。
2. **原选项 3（建议）**：AV 腿分两段交付——028 自有源（模型、全部 handler、grid/隐藏视图分支）以 AGE 包面真实窗口为证据（现已可装载）；palette 模式以 VM/Iced 真实窗口为证据（028 原 `auto run -r vm` 即 Iced 真窗；096 已有 Native VM 的 Launcher provided 证据可复用）。需你批准变更 §6 V-03 的口径。
3. **为 CommandPalette 做一份 AGE 原生实现并立项**（新增文件，不改 096 现有源），本计划挂起等它；或移交 096/组件 owner。
4. **扩 auto-lang**补这三类语义（整条记录作值、局部列表元素值、记录 JSON 反射）——回到语言面，体量最大。

我的建议是 2：它能按原计划把 028 交付掉，并且诚实地区分了「哪些是 AGE 证据、哪些是 VM 证据」；CommandPalette 的 AGE 原生化作为独立事项另行立项。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r1 | round: 11 | from: work | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8e7ce8c0 / auto-lang 27a572afb（零改动）| next: user（§10 Q3）

2026-11-25 stage: new | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass | decision: 按当前 `/goal` 用户提出的 Q3 选项 4 修订 T-02；V-03/V-04、AC-01–05 继续按原口径 | verification: 已复核两树版本、096/028 原源哈希、普通 Auto 借用边界和 1068 同规则写面；r2 行为用例待执行 | next: work（T-02）

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 1 | from: new | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8e7ce8c0 / auto-lang 27a572afb | next: work（T-02，核共享规则归属并重跑受检入口）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui 8e7ce8c0 / auto-lang 27a572afb | code_commit: auto-ui a852ba8d / auto-lang f8a42ffeb | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02a 的 handler 早退）| blockers: 无 | next_responsible_role: work

- AGE 包面 handler 的无值 `return` 经 CST 进入共享受检语句树。降级把退出范围限定在当前调用，退出前的模型写入仍通过现有提交路径，调用者继续执行。AV 正例的两次派发分别观察到 `112` 和 `1133`，区分嵌套循环早退、调用方继续、普通循环落出以及顶层早退。负例在 `return 7` 的 `7` 上报 `source.age.handler-return-value`。A2Vue SFC 正例证实后续赋值只在继续执行的分支，模型写回位于分支之后。
- 共享规则已对照在途 PLAN-1068。其 `for-in-stmt` 修复把 AAC 同时接纳的两形改为备选；PLAN-122 还需在包面的 `stmt` 分派和 `for-in-stmt` 接入 `age-package`。CST 已有 `ForIn` 投影，先用小包验证复用及 `else if`/`while` 的实际失败边界。此轮 grammar 只改 handler 专有规则，1068 的 `for-in-stmt` 保持单写。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 的两条新 `p122_handler_return_*`、四条既有 handler 调用/循环/错误恢复 | 6/6，最终退出 0 | `cargo test --offline --locked -p ace-av --test conformance -j 3 --no-run` 25.263 秒；首次编译在四处未补穷举处退出 101，3.332 秒 | 新用例含进程开销为 0.199／0.044 秒；既有 0.138／0.322／0.108／0.104 秒 |
| `plan980_package_sfc` 的 `p122_package_sfc_emits_checked_handler_early_return` 与两个既有 `p107_package_sfc_unit_handler_*` | 3/3，最终退出 0；前两轮新用例断言误读生成的算术调用和临时变量，两条旧用例均过 | `cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --test plan980_package_sfc -j 3 --no-run` 85.130／14.384／39.704 秒 | 新用例含进程开销 0.109 秒，前两轮 0.329／0.196 秒；末轮其余 0.089／0.079 秒 |

定向用例以预构建二进制执行 `--exact`，发现与清理未分计。三条新增测试均在 10 秒内。AV 记录 `r2-handler-av-tests.log` SHA256 `3310d45185ff19215a2c09b605d0ed208697aec9283cde3663b32166c5038d39`，旁支 `r2-handler-av-neighbors.log` SHA256 `7fcef7989d62e759742b294d47d6ca475d0895fd87c6ac2121b717bf523e904f`，Vue 最终记录 `r2-handler-vue-tests-03.log` SHA256 `acbfb702ba2b838d4a0a37d74a9ae46cd8398f26820f12be17ed7fbcd3600720`。原 Launcher 实窗与真浏览器仍待执行 T-03/T-06。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 2 | from: work | to: work | status: executing | outcome: pass（T-02 早退检查点）| worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui a852ba8d / auto-lang f8a42ffeb | next: work（T-02 模块函数控制流与元素值）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui a852ba8d / auto-lang f8a42ffeb | code_commit: auto-ui d4faf094 / auto-lang e2062fb7e | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02a 模块函数） | blockers: 无 | next_responsible_role: work

- AGE 包面模块函数接入现有 `ForIn` 与 `else if` 投影。范围备选在 AGE 面只用现有的不收记录构造的头表达式，避免先行的范围探测在裸列表名后的 `{` 提交到记录构造。保留列表、范围和条件循环各自分派。PLAN-1068 的 AAC 在途改动另改同规则中的两种迭代头，在两线合入时保留其备选结构并合入 AGE 的表达式分支。
- AV 的无 List 标量 helper 实际计算 `111`，同时覆盖 `while`、两次链式分支与兜底，证实 `while` 规则已在包面受理。列表 helper 通过三组输入得到 `2/2/6`，覆盖空表、`break`、嵌套范围与循环内返回。A2Vue SFC 证实导入的标量 helper 和其循环、分支均发射。原样 `palette_search.at` 已通过包面解析。原样 `palette_data.at` 推进到跨行布尔表达式，其第一条错误回退到了 `palette_error` 签名。
- V-02b/c 的新实证来自独立编译探针。局部 `List<int>` 下标取值受检，`List<str>` 下标和 `.get` 直接返回仍在绑定报 `source.view-escape`。整条记录经普通调用在绑定报 `source.view-escape`，经无导入的 `json.stringify` 在验证报 `verify.view-escape`，同记录经 for-in 复制到结果列表受检。直接传原 `use auto.json` 到语言编译入口会报 module-missing，实际 AutoUI 装配已有该导入的归一入口。用探针副本仅折行并模拟遮蔽该导入后，真实辅助模块还暴露 `json.has_key` 缺原语、JSON 字段进入具体记录构造时的 Dyn 类型、`item.keywords` 的字段列表迭代和上述元素值失败。VM 的 key 存在性沿 `contains_key`，显式 null 与缺键应区分。原组件文件保持原哈希。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 两条新 `p122_module_helpers_*`，以及四条 handler／普通聚合旁支 | 6/6，最终退出 0。首轮列表在裸名解析失败，次轮进入 fixture 的 f-string 导入绑定；改为 handler 中直接调用后通过 | `cargo test --offline --locked -p ace-av --test conformance -j 3 --no-run` 17.227／19.838／4.062 秒 | 新用例 0.096／0.099 秒，旁支 0.095／0.127／0.220／0.056 秒 |
| `plan980_package_sfc` 的新 helper 用例及两个既有 handler 用例 | 3/3，退出 0 | `cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --test plan980_package_sfc -j 3 --no-run` 75.765 秒 | 新用例 0.107 秒；既有 0.072／0.090 秒 |

新用例以预构建二进制逐例 `--exact`，计时包含进程开销，发现与清理未分计。日志 `r2-helper-run-03.log` SHA256 `23423c1153351aff1e5865d5a7245e5c472570c68a8d2029e9b03216d21f60be`，`r2-helper-vue-run.log` SHA256 `74e908d519a3c4c23167a293019e62c4171263dc8c72be8d528d5b04a80a8eef`，`r2-values-probe-02.log` SHA256 `d5a2209dff35046882bc86cf8001b6ea8729f0f8b9c1d42761f96c15de5a66a2`。原 Launcher 真窗与真浏览器待 T-03/T-06。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 3 | from: work | to: work | status: executing | outcome: pass（T-02 模块函数控制流检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui d4faf094 / auto-lang e2062fb7e | next: work（T-02 运算符续行和记录／文本值边界）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui d4faf094 / auto-lang e2062fb7e | code_commit: auto-ui d4faf094 / auto-lang 1b63eb2d2 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 的 JSON key 存在性） | blockers: 无 | next_responsible_role: work

- `json.has_key` 经共享原语目录绑定为 `Dyn, str → bool`，动态参数转换只作用在目录定义的 Dyn 槽。AV 准入核 `Dyn`、文本、`Bool` 和已有 `json.value/1` 能力。两端沿用解析后的对象键语义。Unicode、显式 null、普通键、缺键、非对象、数字键拒绝均有执行或绑定证据。AV 运行 mask 为 `19`，表示命中前三类有效键（含对象字面量），缺键和数组索引未置位。A2X 使用 AGE 包面的受检语义视图发射，生成的脚本由真实 Node 执行，验证 null 键与缺键。
- 记录 JSON 仍需消费已检查的名义记录字段与嵌套列表信息。下一轮结合现有 `RecordClone`、AV `DynType::Record` 及 A2X 的 widget JSON 转换处理，保留普通 Auto 对裸借用逃逸的拒绝。原样组件的跨行表达式、值边界和真窗／真浏览器尚待验证。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 的新 `p122_json_has_key_distinguishes_null_from_absence` 与两条 JSON 旁支 | 3/3，退出 0 | 联合 `cargo test --offline --locked -p ace-av -p ace-a2x-ts --test conformance --test ts_runtime_and_provider -j 3 --no-run` 19.519 秒 | 新例 0.185 秒；旁支 0.093／0.051 秒 |
| `ace-a2x-ts --test ts_runtime_and_provider` | 8/8，退出 0；首次新用例误用通用语义视图被拒，换成生产侧使用的 AGE 包面视图后通过 | 首次同上；单目标 `--no-run` 24.835 秒 | 新例 0.228 秒，直接运行既有 JSON 测试 0.084 秒，整模块 0.826 秒 |

本轮新增用例均小于 10 秒，运行时间含进程开销；发现与清理未分计。定向日志 `r2-json-key-run-02.log` SHA256 `376d20140f7a8794bd4ddb838fe33350d858f51fb8ae8e20da5d5c496b953802`，脚本模块 `r2-json-key-a2x-module.log` SHA256 `27f44f1cc44614262381a141f7e67d9d12093bc648fb7ddd2b18b6b9dfe9c650`，AV JSON/HTTP 旁支 `r2-json-key-av-sibling.log` SHA256 `d265963055a038cb714ae3485761e2a7b4537c270e9e3e7f269179ecc435883d`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 4 | from: work | to: work | status: executing | outcome: pass（T-02 JSON key 存在性检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui d4faf094 / auto-lang 1b63eb2d2 | next: work（T-02 记录值与 JSON 序列化、运算符续行）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui d4faf094 / auto-lang 1b63eb2d2 | code_commit: auto-ui d4faf094 / auto-lang 52dfe5f64 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 的记录 JSON 编码） | blockers: 无 | next_responsible_role: work

- AGE 原语 `json.stringify` 在迭代元素进入动态装箱前，以已有 `RecordClone` 取得独立名义记录，保留输入列表。AV 编码从受检 Dyn 描述读取记录字段名，向嵌套记录或列表传递字段或元素描述。A2X 在记录或含记录的列表装箱时附受检布局，脚本按同一声明顺序编码。AV 与真实 Node 均消费同一 AGE fixture，先序列化迭代项，再读原列表并序列化列表，均观察到可对比的 Unicode、嵌套记录、布尔及字符串列表。
- 复跑上一轮的直接包编译探针，`record-json-namespace` 已推进到通过。模拟既有 AutoUI 导入归一并仅在探针副本折行后，真实两辅助模块的首组错误为 `palette_commands` 的 `if` 分支 Dyn 值进入名义字段，另复现文本索引返回、整条记录传函数和字段列表迭代。普通聚合直接物化借用的负例仍拒绝。原组件源未改，T-03/T-06 仍待实际完整通过。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 的 `plan981_age_package_av::` 及普通聚合负例 `element_view_materialization_rejects` | 58/58，退出 0 | 联合 `cargo test --offline --locked -p ace-av -p ace-a2x-ts --test conformance --test ts_runtime_and_provider -j 3 --no-run`，最终准备 5.433 秒 | 新例 0.089 秒，AGE 模块 0.989 秒，普通聚合负例 0.121 秒 |
| `ace-a2x-ts --test ts_runtime_and_provider` | 9/9，退出 0；首轮夹具误引未依赖的 serde_json，改用 Node 内置 JSON 生成期望输出 | 与 AV 同一构建，首轮 17.458 秒退出 101，修正后中间构建 1.290 秒 | 新例 0.125 秒，模块 0.952 秒 |

新增例以预构建二进制逐例 `--exact`，计时含进程开销，发现与清理未分计。日志 `r2-json-record-run-02.log` SHA256 `c5161478b98c21d99f9bef53c17ef249f6aca81a65bad02c5a5f551b1c2c887c`，负例 `r2-json-record-negative.log` SHA256 `61c4cc10167513cacbab68d06dbbad200fe1192d982e5d63af4de599a0c4814d`，直接包编译探针 `r2-values-probe-03.log` SHA256 `8fc52a543b521855ee04f07ac652410af6092d0f17cc9d361685bd4ae2b696f8`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 5 | from: work | to: work | status: executing | outcome: pass（T-02 记录 JSON 编码检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui d4faf094 / auto-lang 52dfe5f64 | next: work（T-02 JSON 字段重建、记录参数与文本元素值、运算符续行）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui d4faf094 / auto-lang 52dfe5f64 | code_commit: auto-ui d4faf094 / auto-lang 2fbcf67e5 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 的 JSON 字段重建） | blockers: 无 | next_responsible_role: work

- AGE 名义记录的具名字段在结果为 Dyn 时，按声明的字段类型接入现有受检转换。检查作用在选定分支的结果，缺字段仍走原表达式的默认值。脚本目标在受检 widget JSON 场景走已有带类型的 Dyn 装箱、取值和判空，普通脚本目标保留原处理。
- AV 与真实 Node 消费相同的 `age_json_rebuild_122.at`，验证 Unicode 字符串、字符串列表与布尔值，以及缺字段的空串、空表和 false。错误字段为数字时，两端拒绝转成文本。AV 真执行验证失败后保留已提交模型。AutoUI 的官方 ImageViewport 生成和两条 122 SFC 旁支通过。
- 上游 096 两辅助模块的临时探针仅模拟既有导入归一和折行，全部名义字段重建诊断已经消失。剩余诊断在 `palette_move` 的字符串列表元素返回、`palette_rank` 的字段列表迭代以及 `palette_local` 的记录实参。原组件与原 Launcher 的完整 AV/Iced、A2Vue 真浏览器仍待核。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 的 `plan981_age_package_av::` 和 `aggregates_t01_probe::element_view_materialization_rejects` | 59/59，退出 0 | `cargo test --offline --locked -p ace-av -p ace-a2x-ts --test conformance --test ts_runtime_and_provider -j 3 --no-run` 20.510 秒 | 新例 0.091 秒，模块 1.584 秒，普通聚合负例 0.246 秒 |
| `ace-a2x-ts --test ts_runtime_and_provider` | 10/10，退出 0 | 同上，增量构建 1.555 秒 | 新例 0.355 秒，模块 1.249 秒 |
| AutoUI `plan117_image_viewport_sfc` 一例与 `plan980_package_sfc` 两个 122 用例 | 3/3，退出 0 | `cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --test plan117_image_viewport_sfc --test plan980_package_sfc -j 2 --no-run` 135.165 秒 | 1.968／0.083／0.082 秒 |

新例单独使用构建所得二进制运行 `--exact`，均小于 10 秒。计时含进程开销，发现和清理未分计。证据 SHA256 `r2-json-rebuild-av-01.log` `a4ae1481c47d0de83c38f24f759dd9e7ed97bc9f4c83144be2021d8929981f8b`，`r2-json-rebuild-a2x-01.log` `565243cdc33514a775e743b279c712211d0ff55c09d6455194ee25111bde05b9`，`r2-json-rebuild-modules.log` `ffb5edaf2bbef8cb27a2a47745bf5d62c8a376460a5184d96071603c1d96b273`，`r2-json-rebuild-negative.log` `b100252ca4f81dcc14814bd63eab2c4c068845075cc3d6de1e0fcfa01d208abb`，`r2-json-rebuild-sfc-run.log` `b042a951a9b954c3bb2d6b999473f6c1d493833a18a3422156615df2049a5046`，`r2-values-probe-04.log` `9804e9a415bdd9ccc9caa75a956e3431e8d1d7bc82047124ccb5e87c7cedb097`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 6 | from: work | to: work | status: executing | outcome: pass（T-02 JSON 字段重建检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui d4faf094 / auto-lang 2fbcf67e5 | next: work（T-02 记录实参、字符串列表元素及字段列表迭代，运算符续行）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui d4faf094 / auto-lang 2fbcf67e5 | code_commit: auto-ui ce432df3 / auto-lang 4b4a3f7ca | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 的记录实参与集合元素） | blockers: 无 | next_responsible_role: work

- AGE 包调用按形参类型取得独立的记录或文本元素，`Str` 返回取得独立文本，记录字段列表求值一次并在循环内保留其存储。AV 与真实 Node 运行 `age_collection_values_122.at`，验证多次读取原记录、记录无匹配、空列表、借用文本形参，以及索引与 `get` 的 Unicode 返回值。普通聚合借用负例仍拒绝直接物化。
- AutoUI 将依赖模块原有的返回注解归一扩展到 `pub fn`，形参仍保持 `str`。直接编译 096 的两个真实辅助模块通过。探针模拟依赖导入、返回类型和局部类型归一，并临时折叠一个逻辑运算符续行。096 源文件保持原样。整组件、原 Launcher 的实际 AV/Iced 与 A2Vue 仍待验。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 的 `plan981_age_package_av::`、`aggregates_t01_probe::` 和 `ace-a2x-ts --test ts_runtime_and_provider` | 59、33、11 条全部通过，退出 0 | `cargo test --offline --locked -p ace-av -p ace-a2x-ts --test conformance --test ts_runtime_and_provider -j 2 --no-run`，17.611 秒 | 各组二进制报告 1.45、0.22、3.34 秒，含进程启动共 5.617 秒 |
| `auto-ui-runtime` 的 `ui::ace_source_prep::plan118_tests::str_surface_normalizes_fn_scope` | 1 条通过，退出 0 | `cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --lib str_surface_normalizes_fn_scope -j 2`，整次 177.512 秒 | 测试体报告 0.00 秒 |

证据 SHA256 `r2-collection-build-05.log` `3dbe4cf07a38235f5797263f8d5cb1238ea3381bee85e7eeffc54ceb30e6b306`，`r2-collection-regression-02.log` `a39bbc05e3854519d99655c263f3bffae3fa20ca6060f5642a9e6cd33a73b69c`，`r2-collection-ui-test.log` `be347b47fc8673aecfd0c643e287bdfadbc7894dbeb4ccabd052752cea891a9e`，`r2-values-probe-07.log` `129f4cddd1de9b29542d62397ce8a5ef39ebd6ccfe97736d480d7c72607e90da`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 7 | from: work | to: work | status: executing | outcome: pass（T-02 记录与集合值检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui ce432df3 / auto-lang 4b4a3f7ca | next: work（T-02 原组件续行、带键循环及生成装载）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui ce432df3 / auto-lang 4b4a3f7ca | code_commit: auto-ui ce432df3 / auto-lang 9c65fd154 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 逻辑表达式续行） | blockers: 无 | next_responsible_role: work

- AGE 包面通过 Pratt 运算符的续行选项接收行尾 `&&`、`||` 的右操作数。语句边界和其他 profile 继续沿用原规则。语法包编解码保留现有运算符字节，新增选项与结合性可独立往返。AV 实例根据 `computed` 条件渲染，AV 与真实 Node 执行跨行辅助函数条件。096 两个辅助模块保留原换行再次直接编译通过，探针仅模拟现有包依赖归一。
- 完整 widget 的文本前门只去掉 `key:` 仍回退到 `expected fn, found widget`。分块对照证明 `computed` 全块可解析，视图的 `oninput: .Edit(mount, $event)` 另有缺口。仅在探针里把 `$event` 替为普通标识符后，语法过关并暴露实际输入载荷、`str.uuid()`、computed 展开后的状态字段和 `dialog` 的布尔属性验证。后续按实际宿主修复并复跑原件。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-syntax-grammar`、`ace-syntax-runtime` 全组与 `ace-core --test conformance source_frontend::` | 48、47、7、14 条全部通过，保留普通 Auto 的换行负例 | 语法组构建 2.31 秒、core 构建 30.74 秒 | 合计 34.678 秒，退出 0 |
| `ace-av --test conformance` 的 AGE 包面、普通聚合和 `ace-a2x-ts --test ts_runtime_and_provider` | 59、33、11 条全部通过 | 联合 `--no-run` 17.635 秒 | 新用例独立运行 AV 0.205 秒、A2X/Node 0.452 秒 |

证据 SHA256 `r2-multiline-syntax-test-03.log` `a66ad319168da8bb98cda0f06346df9e930b0efdcb395432e0d9d2cef43ebaed`，`r2-multiline-exact-02.log` `312386af7c3d39d438bc37722a81cef20973eb2d52f79bc691f116737675807f`，`r2-multiline-runtime-regression.log` `eafa40b81eb2d30739e4206e710cdfbd33162c1ec19c5ddbe5c54ca2d3e22679`，`r2-values-probe-09.log` `bb9ca586f0280cd3ace95973038711a1435b03c705f22e42c538d3cc1dd9a267`。组件分块对照见 `r2-palette-widget-blocks-02.log`、`r2-palette-widget-blocks-03.log`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 8 | from: work | to: work | status: executing | outcome: pass（T-02 逻辑表达式续行检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui ce432df3 / auto-lang 9c65fd154 | next: work（T-02 带键循环、真实输入载荷及原组件装载）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui ce432df3 / auto-lang 9c65fd154 | code_commit: auto-ui 31770496 / auto-lang e3ede280c | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 带键视图循环） | blockers: 无 | next_responsible_role: work

- `for … key:` 在当前循环值和位置的作用域内受检，使用独立的视图输出记录向 AV 和绑定的 Vue 视图传递身份。组件自己的 `key` 属性可继续作为属性传递。真实 AV 快照验证 Unicode 键、重排后的事件实参与未定义键负例。AutoUI 验证重排后 Iced 桥仍把定时事件发给原子组件，移出后重建状态。链接 SFC 验证原键计算参与 Vue VNode 身份。SFC 测试通过生成入口，原 Launcher 的浏览器行为仍待 T-06。
- 原 096 两种键写法（字符串元素 `mount` 及记录字段 `item.id`）均已通过文本前门对照，探针对照临时把原输入事件 `$event` 替为 `nevent`。原件仍需实际事件载荷、UUID、条件表达式中的计算字段和 `dialog` 渲染支持。096 源文件未经修改。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| `ace-av --test conformance` 的 AGE 包面、普通聚合和 `ace-a2x-ts --test ts_runtime_and_provider` | 60、33、11 条通过 | 联合 `--no-run` 22.927 秒 | 新增键用例独立 0.183 秒 |
| `auto-ui-runtime --features ace-bridge --test plan114_widget_packages` 的 SFC 键及 Iced 现有子组件定时器场景 | 2 条通过 | `--no-run` 103.443 秒；UI980 `--prep-only` 0.664 秒 | SFC 0.205 秒，Iced 桥 1.924 秒 |

证据 SHA256 `r2-keyed-view-av-exact.log` `5a4d7fe2fd10ae7c1009e26511aeb8e307a76bcc0a688520ef6a61e6743d62b4`，`r2-keyed-view-regression.log` `375aba1cb27d4081843fab70d6c9591954be14092a7c7ed6df27da1ef8dfeca9`，`r2-keyed-view-ui-build-02.log` `995e8f506fa9ddcd001af23255cf6061677f6cd2e20cafdbaa2c26c2a371d1d4`，`r2-keyed-view-ui-run-02.log` `d01774a02e333262079ea249b2d783559fe3243a5392c39c55f7bac9419a3f70`，`r2-palette-widget-key-02.log` `42cfc32ec83c622226347e996012f49a0067b153646c8ea438bf933112761507`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 9 | from: work | to: work | status: executing | outcome: pass（T-02 带键视图循环检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 31770496 / auto-lang e3ede280c | next: work（T-02 输入载荷、条件计算字段、UUID 与真实弹窗）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui 31770496 / auto-lang e3ede280c | code_commit: auto-ui 1037dd26 / auto-lang 9a793e6b9 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c 输入载荷与条件计算字段） | blockers: 无 | next_responsible_role: work

- AGE 前门检查 `.Edit(mount, $event)` 的捕获值、目标实参位置与文本类型，视图输出保留宿主输入位置。Iced 实例测试从第二行输入 Unicode，模型收到 `任务:验`；同时复跑原有隐式单参数输入及重挂载定时器。A2Vue 的链接生成通过。原用法以最后一个 `$event` 携带输入文本，现有单个 `$event` 子组件转发仍走原路径。
- handler 内联覆盖 if 表达式的条件及各值分支。AV 两实例验证当前 `computed` 状态进入 JSON 对象，并保留未启用实例的空值。原版 096 探针保持 `$event`、键与原换行，文本前门通过。模拟现有依赖装配后，探针剩余首组诊断是 `str.uuid()` 和 `dialog.open` 的值分派。实际产品仍待接通这两项并跑原 Launcher。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| AV 条件计算字段与显式输入回归、AGE 包面组 | 60/60、61/61，退出 0 | 条件编译 11.515 秒，输入最终增量 7.281 秒 | 独立 0.280、0.175 秒 |
| `ace-syntax-grammar --test conformance` 与 `ace-a2x-ts --test ts_runtime_and_provider` | 48、11 条通过 | 构建与测试合计 13.226 秒 | 各测试组报告 0.98、0.28 秒 |
| `auto-ui-runtime --features ace-bridge --test plan114_widget_packages` | 显式输入、Vue 生成、带键定时器、原有弹层输入 4 条通过 | `--no-run` 55.573 秒 | 串行 `--exact` 分别 2.148、0.225、1.943、5.085 秒 |

证据 SHA256 `r2-nested-computed-av-exact.log` `05d64b52e70bf3810300388cd95f9816eac25cc58302ac5ddb7f3c24a4bbd508`，`r2-input-event-av-exact.log` `c0bfe7d994edda791d7346e2d33e6e0f8678bf17357e24d487b413f4246e0cfd`，`r2-input-event-av-regression.log` `3156b8a52076fc6f354700de99b2bd1b11aa0a7a26585c8412d7f181d595ea24`，`r2-input-event-syntax-a2x.log` `a2e2b4906ce2676e1c63d8e212f32c9e721417204628609611a125ececeeed8c`，`r2-input-event-ui-run-03.log` `d62ced283c392b723f6d0a047864a78b64976927fdb613752ed2d45e005783a3`，`r2-palette-widget-input-01.log` `b831630e668e53d3a2433fc970bdc0fb831c8c544ce9539503e5d295837701b1`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 10 | from: work | to: work | status: executing | outcome: pass（T-02 输入载荷与条件计算字段检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 1037dd26 / auto-lang 9a793e6b9 | next: work（T-02 UUID、实际弹窗与原组件绑定）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui 1037dd26 / auto-lang 9a793e6b9 | code_commit: auto-ui 8b0aeb7f / auto-lang cc7d3ea09 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02（V-02c UUID、dialog 与原入口试跑） | blockers: 无 | next_responsible_role: work

- AGE 包面 `str.uuid()` 返回受检的独立 `Str`，由 AV 系统熵源与 A2X widget 的 Web Crypto 各自生成 UUID v4。验证形状、不同调用不同值、AV 已提交状态重复读取稳定，以及参数个数负例。`dialog.open` 走布尔值通道，Iced 使用已有模态层并保留原关闭事件。定向 Iced 交互验证外部点击未透传、Escape 给 handler 传入 `escape`。
- 096 三个原始模块保留换行、键与 `$event`，按现有包归一后整组件独立编译通过。构建 028 的真实 AV 与 A2Vue 工具后，首次实际入口分别退出 4、1。两端均指向 Launcher 提供给 `CommandPalette.commands` 的裸 `List` 与组件声明的 `List<PaletteCommand>` 的类型边界。AV 未开窗，A2Vue 未产出应用。Launcher 另外提供了包含分类和 Grid 控件的默认插槽，组件接通属性后须实际核父级事件归属。

| 本轮测试 | 结果 | 准备 | 独立运行与清理 |
|---|---|---|---|
| UUID 的 AV／Node 定向用例，AGE、聚合、HTTP 与脚本旁支 | 62、33、13、12 条通过 | 联合 `--no-run` 9.735 秒 | 精确 AV 0.147 秒，Node 0.145 秒 |
| Iced 弹层与控制旁支、链接 Vue 定向生成 | 4 条通过 | `plan114_widget_packages` 联合 `--no-run` 61.623 秒 | 弹层 1.758 秒，其他分别 5.052、0.782、0.228 秒 |
| 原 Launcher `--source` 窗口入口与 `auto build --render vue --gen-only` | 类型绑定失败，退出 4／1 | `ace_node_desktop_window`、`auto-ui-tool --features ace-vue` 联合原工具编译 157.199 秒 | AV 1.502 秒、Vue 2.598 秒；生成的本地 `deps` junction 待后续实跑后按原清理记录处理 |

证据 SHA256 `r2-dialog-ui-run.log` `7a340404f7aed64a3b51ee3d189dac9b6771b066bed053b5f22f5ea1a1689721`，`r2-uuid-exact-02.log` `9e4b77730aee3205fac1e752f58da9db50091190091a0bb2717b621ad119ac10`，`r2-uuid-regression.log` `4bbc5f50eef17b7f17a9d5809430f9c6542d6600d5a7beb619032f7509756d4a`，`r2-palette-widget-uuid-01.log` `905df5abea132029668b4165571486398c89f6a9818e320d1fc46676a1033edc`，`r2-launcher-iced-initial-01.log` `21d07cb877f6105dff9be9d2c8b21d4b620d71c3fbd418925ba7b82b72e1b411`，`r2-launcher-vue-gen-01.log` `971cf1c8b678f8fd3d8be1dcf40033c8d6749cf384f5580794c3d46fac678ca7`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 11 | from: work | to: work | status: executing | outcome: pass（T-02 UUID 与弹窗检查点） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8b0aeb7f / auto-lang cc7d3ea09 | next: work（T-02 原 Launcher 的列表输入和插槽组合）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（T-02，双端生产入口进入行为验收） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui 8b0aeb7f / auto-lang cc7d3ea09 | code_commit: auto-ui d0840e88 / auto-lang b0d5ca183（含中间提交 0df2dc800） | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02、T-03 与 T-06 试跑 | next_responsible_role: work（T-03，T-06 行为继续）

- AGE 将原 Launcher 的裸 `List` 或推导记录列表按 `CommandPalette.commands` 的名义类型校验和物化。只在已检查组件属性边界做转换。同类型、字段类型失配及动态错误按各自检查路径处理。组件状态的文本或列表进入按值调用、条件值及容器时保留状态读写。现有编译前处理移除了会截断 Launcher 排序写回的早退兼容转换，改为让 AGE 检查原控制流。
- AV 和 A2Vue 按调用方作用域投影组件默认插槽。受检的旧式 `onqueryChanged: .PaletteQuery` 回调与显式 `$event` 使用同一出站载荷和诊断。原包的图标名来自运行时记录，A2Vue 仅为使用动态名称的页面引入本地图标目录。`028` 的主源和 `096` 的三个组件模块 SHA256 仍与冻结来源一致。
- 64 条 AV 包面测试、5 条 Iced／Vue 组件桥定向测试及 14 条 Launcher prep 测试通过。真实 Iced `--source` 入口退出 0，记录 5 帧、根节点 `App` 和隐藏态开门控件。真实窗口脚本打开原组件，收到 `PaletteQuery` 后生成全量 12 项。Windows 桌面锁定，窗口的真实键盘和焦点验收待解锁，脚本证据仍记录实际入口和事件效果。
- 原 `auto build --render vue --gen-only` 成功，离线依赖安装和生产构建通过。Edge 158 的独立模式已确认输入自动聚焦、12 项图标、焦点保留、方向键切换及 Enter 选中 Stopwatch 后显示 `App launching requires the AutoOS desktop. Stopwatch`。首次浏览器回放的 Escape 未关闭，已修复模态拥有的快捷键和禁用解除时恢复编辑器焦点，待下一次产物与回放确认。
- 更正 T-01 记录中对 096 排序对照的转述。096 归档所列 `to` 顺序是 Todo、Calculator、Stopwatch、系统监视器、Auto Edit，共五项，原 028 浏览器结果与之相符。`tool` 加 `to` 的两项预期保持 Calculator、Stopwatch。原 464 验证脚本形成于 096 组件接入以前，记录了更早的默认选择、直接启动、Tab 和 Escape 合同。当前行为仍按 096 的原组件与 028 的真实入口核对，V-03/V-04 保留。

证据位于 `D:/autostack/plan-artifacts/plan-122/`。`r2-state-list-av-05.log` SHA256 `37c34cc6ab7806e0321b69663b12759bef5f479465045ad3b1f36114c3eba5e6`，`r2-widget-wiring-ui-tests.log` `2a48c7679c5d2633802eba52776d29aedd87d89d2f21be76a7f37c1701d68cee`，`r2-launcher-iced-initial-05.json` `62f06a7b9b7b60e79711965001ed5e92dd6a78c49e792570b518bde1622910b0`，`r2-launcher-vue-build-06.log` `305a908ada1b7cea16951363da628c2e236ee5e2291ba550c9dcc765e4234a95`，`r2-launcher-browser-08.log` `cf2e3ab6abc0e50680e2f400bb3873e18536b9122f956c10ce7229d15ea445ff`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 12 | from: work | to: work | status: executing | outcome: pass（T-02） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui d0840e88 / auto-lang b0d5ca183 | next: work（T-03 真窗与 T-06 实跑）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（T-06） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | code_commit: auto-ui 917e08f9 / auto-lang b0d5ca183 | candidate_spec_commit: auto-lang b3aec5ebd（SD-01/02，待复审和落主） | task_ids: T-03 进行中、T-06 | next_responsible_role: work（T-03 实窗核验）

- 原入口经 `AUTO_UI_ACE_VUE=1` 和本树 `auto-ui-tool` 进行实际 `auto build --render vue --gen-only`。依赖从离线存储安装，`pnpm run build` 退出 0。Chromium Edge 158.0.4370.33 使用真实 loopback HTTP 页面复跑。截图含初始面板、五项查询、按键与拒绝、分类、网格、关闭、Notes 启动结果，以及重载后 Recent 置顶。控制台有一条资源 404，运行全程无页面异常，Vite 报约 1.04 MB 的主 chunk。
- 浏览器确认初始打开时输入自动聚焦。对 `to` 保持原来仍有效的 Calculator 选中项，方向键可检验 Todo → Calculator → Stopwatch 的移动。Enter 显示原独立模式拒绝并恢复输入焦点。Escape 和 Cancel 各自卸载面板，Ctrl+Space 重开保留调用方的受控查询。`tool` 子集与 096 对照相同。Grid 显示原五列，Tab 回到 palette，独立模式网格方向键及 Enter 命中 `015-notes`。最近项写入原 `launcher.recent_apps.0` 键，并在同一浏览器上下文重载后恢复。
- Iced 真实程序 `--source src/front/app.at` 脚本用真实 `Edit` 更新 `q=to`，三次移动后由 `Submit` 回读 `012-stopwatch`、`status=rejected`。随后 `Close` 使 `visible=0`，关闭会话后实证丢弃一条迟到事件。窗口记录 12 个渲染帧，进程退出 0，耗时 70.046 秒。该记录的动作由窗口运行器注入。另用原项目和 Iced `UserInterface` 复现自动聚焦、键盘事件、拒绝与 Escape，退出 0，诊断耗时 11.012 秒。正式回归拆成 1.276 秒的受检模态焦点和按键用例，窗体 Escape、现有焦点路由、子回调、动态及静态图标发射、Ctrl+Space 的相关定向测试均通过。物理桌面会话仍待用户解锁后观察。
- 两仓均完成所改代码的定向验证，SD-01 和 SD-02 草稿进入 AutoLang 工作分支。开发探针目录已移到证据目录，原 028/096 入口和组件模块仍保持冻结 SHA256。

证据 `r2-launcher-browser-14.log` SHA256 `b71a5017437cebbf780092b5518cf2b6ec6c2ded646a3fe6b79f42feb0d6e123`，`r2-launcher-vue-final-gen.log` `b8a1d2166c249bcc16aff03ba71b93a29663a1c771f9b441bc2bdd5416841886`，`r2-launcher-vue-final-build.log` `ab2e292e5b021e6a1e3c400311e8d859c38425ba518186c37291782bdd1783fb`，`r2-launcher-iced-rejection-04.json` `547d818e789a4aac53f504e368a1d351e80fc36f3bbca317807a425fd12d0bd9`，`r2-launcher-native-key-tests-03.log` `8a96ba73779e3991ceee04049ff80d060ac36d97174e1a52509cfdd243ab032f`，`r2-launcher-checked-ui-final-tests.log` `bcf1debd66b1c49bc1da51309c36a6b77e197216dd44614a056589f7462d9407`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 13 | from: work | to: work | status: executing | outcome: pass（T-06） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 917e08f9 / auto-lang b3aec5ebd | next: work（T-03 实窗输入）

2026-11-25 stage: review | review_scope: phase | reviewer_identity/limitations: 实施会话就绪核对，独立复审待 T-03 结束 | plan_id: PLAN-122 | plan_revision: r2 | outcome: blocked（T-03 的桌面输入观察） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui 0783bceba62da1450077491411287db84efdcd2c / auto-lang b0d5ca183205a3df77ecf00b67f689f8383fad9b | spec_inputs: b3aec5ebdfcd68f3c412ecba26f4a7da7c53b846（SD-01/02 草稿） | acceptance_results: AC-01 pass，AC-02 partial，AC-03 pass，AC-04/05 pending | pending_closeout_gates: T-03 实窗桌面输入，T-04/T-07 独立复审，T-05/T-08 落主 | next: work（解锁后验证）

- 最终 Iced 窗口回放以原项目 `--source`、单实例运行，退出 0，61.944 秒，记录 12 帧。按序回读 Open、Edit、三次 Move、Submit、Close。提交时查询是 `to`，拒绝回应指向 `012-stopwatch`，关闭后清空 `palette_instance` 并丢弃一条迟到事件。错误数为 0。此构建后的两笔 AutoUI 提交只调整 Vue 源准备、Vue 显示及其测试。最新 Windows 观察仍返回锁屏，待解锁后核实际桌面输入并交 T-04。
- A2Vue 最终实际生成 17.151 秒，生产构建 27.809 秒，真实浏览器回放 7.256 秒并退出 0。重查 13 个步骤截图，新增 16px 图标和按钮内图文对齐断言。`App.vue` SHA256 `186df99b851c34818dd6b9767aab536f3570409429a2af223c942d5f176059e3`。现有显式存储绑定与旧字面量键共存的负例退出 0，耗时 0.208 秒。`/favicon.ico` 返回 404，浏览器应用断言全过。计划探针移至证据目录，生成的依赖 junction 和 Vite 预览服务已清理，两仓工作树干净。

最终证据 `r2-launcher-iced-final.json` SHA256 `499f9b47df2d5e7d3205f742bfdfea36b4de9c81b75beef13ef89ab76ac78008`，`r2-launcher-browser-final.log` `5330d814207513b6e07902723117ebc35a5426af0a622b4154d1ef81f09c1b28`，`r2-launcher-visual-generator.log` `edfee5dfdd2cff7b467c5ff4704da9129d6e769a2efe7a03ecc085f56758b593`，`r2-launcher-visual-build.log` `0eea1db755cf7849ececa69dedd1d225905bc7aee180a9f18dce61c0d9f82f98`，`r2-launcher-storage-binding-review-test.log` `dfd9cf4b21e489195751548af1dc836e740657f0e59aa43b49146710b6079105`。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03 | outcome: partial（Iced 网格启动请求读回） | worktree_path: D:/autostack/.wt/ui-122/auto-ui | code_commit: 0783bceba62da1450077491411287db84efdcd2c | next: work（Windows 解锁后观察实窗输入）

- 在原 `examples/ui/028-launcher` 根，用 `ace_node_desktop_window.exe --source src/front/app.at --instances 1 --hold-ms 75000 --min-frames 3 --script '2:click:0:0,100:click:0:17,140:click:0:3'` 补跑独立模式网格。运行器激活 Open、ShowGrid 和网格输入的 `onenter` 对应 Pick。7 帧，错误数 0，退出 0，耗时 11.607 秒。提交后读回 `__desktop_cmd = "launch\t011-calculator"`、`last = "011-calculator"`、首个最近项 `011-calculator` 及 `visible = "0"`。脚本回放覆盖成功请求写回。Windows 窗口工具再次观察到锁屏，实窗键盘与可见焦点仍待核验。
- 窗口工具 SHA256 `de692cc8bd7511a194229f98eeec5d3ea938c07a413ebc418f5231da97304e27`，原入口 `756a438b7b388e1c842b435c464cfe01c1792f8420c92a2867316e245f6be722`。证据位于 `D:/autostack/plan-artifacts/plan-122/`。`r2-launcher-iced-grid-request.json` SHA256 `399500250ba5944347ac8fb0070627ed681f0326bf41ed00ae8742a3a09ef031`，`r2-launcher-iced-grid-request.log` `efde631d95ee40bc5db41304524211d46c4329ebface53109e96fe8724fbb433`。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | from: work | to: user | status: executing | outcome: blocked（T-03 桌面会话连续三轮锁定） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | code_commit: auto-ui 0783bceba62da1450077491411287db84efdcd2c / auto-lang b0d5ca183205a3df77ecf00b67f689f8383fad9b | next: work（用户解锁 Windows 后复验实窗键盘及可见焦点）

- 本轮以 Windows 控制台会话查询复核锁屏。Windows 10.0.26200 会话 1 的 `SessionFlags=0` 表示锁定。`r2-windows-session-locked-audit.log` SHA256 `8a1789a552ee5f4cabad473a85fb8a19c54e3bba5b2c8e8b5bad01985470e013`。已重核 Iced 拒绝、网格启动请求和 A2Vue 真浏览器的证据哈希。T-03 保留实窗输入待验，T-04/T-05/T-07/T-08 依原阶段继续。 [Windows 会话状态定义](https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/ns-wtsapi32-wtsinfoex_level1_w)

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03 | outcome: partial（解锁后实窗定位两处输入路径缺口） | baseline: auto-ui 0783bceba62da1450077491411287db84efdcd2c / auto-lang b0d5ca183205a3df77ecf00b67f689f8383fad9b | next: work（定向回归并用原入口复验）

- Windows 会话 1 已解锁。以原项目 `--source src/front/app.at` 无脚本运行，默认 Iced 后端的首轮退出码 `-805306369`，34.098 秒，Windows WER 记录 `AppHangB1`。第二轮 `ICED_BACKEND=tiny-skia` 显示初始按钮，180 秒观察窗口内记录 8,983 帧；尝试 Ctrl+Space 和鼠标点击后 AV 派发为空。退出 6 是观察上限，期间错误数为 0。该轮未取得操作验收证据。
- 第三轮用 `--script '2:click:0:0'` 仅打开原面板。实际画面显示搜索框焦点环和首选 Calculator。窗口随后持续报告无响应。360 秒观察段仅渲染 21 帧，AV 记录 1 次 Open、1,538 次 Tick，键入没有到达 Edit。退出 6，含启动共 367.627 秒。证据 `r2-launcher-iced-live-keyboard-03.json` SHA256 `769da4672d384b6bb5622bbc283caaad2584689c2eb0f8778d5a384961eca2d0`。Windows SDK CDB 对本计划进程作非侵入式线程采样：`dispatch_due_timer → LivePackage::update → WidgetSession::package_view → Draw::child → execute_program_http_resumable → observe_dispatched → fnv64`。原组件计时器为 50 毫秒。稳定函数负载每次求值时都重新格式化并哈希。采样锚 `r2-launcher-iced-ui-thread-01.log` SHA256 `b11608b44b93cb917b9ab8fbf649914431a78c70464b2da1313d81e675a02684`。
- Iced 组件订阅的 Ctrl+字母分支漏接命名 Space；已接原 `"Ctrl+ "` 绑定。新例 `p122_component_subscription_preserves_ctrl_space` 覆盖组合键、普通空格、Ctrl 字母和系统修饰键拒绝。Debug 构建并单测共 53.810 秒，测试本体低于 0.01 秒，退出 0。AutoLang 实施在原不可变 `FunctionCode` 上按需缓存原 FNV-1a 指纹，保持 Arc、代次与内容口径，待语言与窗口回归。原 028/096 源不作调整。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03 | outcome: partial（真窗卡顿修复；桌面输入与画面继续核验） | code_commit: auto-ui 008d97f0f9c5eef7fd55de0951c5b0f1a2821b51 / auto-lang 1d8ca3b63b87850250f2000f206cc24638a2c491 | next: work（补齐真窗输入、网格入口及关闭）

- 新构建 `ace_node_desktop_window.exe` SHA256 `db99ab00ba05c91c6766ae54212307e9050c86dae84706ed3fc4945c524c3d98`。Debug `cargo build --offline --locked -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window -j 2` 退出 0，98.193 秒。相同软件渲染路径只由脚本打开原面板，30 秒内渲染 1,426 帧，执行 415 次 Tick，错误 0，搜索框焦点环和光标可见。退出 6 是观察上限，含启动耗时 38.132 秒。前轮 360 秒仅 21 帧。回读 `r2-launcher-iced-live-keyboard-05.json`，SHA256 `26bfdff99e88d4b397b13223de7df4cfd32307d1d6ac3832938720536b91b59d`。
- 新构建的默认 Iced 后端可正常显示初态并维持 9,923 帧。桌面按键和坐标点击未进入派发，Windows 标题栏的最大化和系统菜单输入对照也未触发。两套工具观察到同一结果。留出原窗口请用户以实际键盘交叉确认；运行期间继续定向回归与证据核对。`r2-launcher-iced-live-keyboard-04.json` SHA256 `068f359ab02ba19b4fcd9bb014014c82bbec859328b8a287d4246018115bb83d`。
- AutoLang `ace-av --test conformance` 定向构建 18.960 秒。逐例复跑三条函数派发身份/单元消费、1106 重复执行轨迹、828 真 IPC 跨版本经历、981 多实例定时器共 6/6，逐例墙钟 0.016–0.307 秒。AutoUI `--lib` 与 `plan114_widget_packages` 联建 95.115 秒，新的组件快捷键 0.175 秒，已有 VM 空格控制 0.075 秒。首次 Iced 测试缺显式 provider 环境，退出 101；执行 `--prep-only` 0.223 秒并传入 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 后，焦点与方向键 1.324 秒、Escape 控制 1.664 秒、提交焦点归属 2.597 秒，3/3。发现与清理未独立计时；无全量回归。证据日志 `r2-launcher-av-trace-repair-exact.log` 与 `r2-launcher-native-input-prepared-integration.log`。
- 临时诊断例程 `p122_diag.rs` 已从交付目标移除，仓外原样保存在本计划证据目录，SHA256 `b642f3c0a2d62535bc440e68baba0c0d8c5f6378140a33e404479cc12fe8cd58`。原 `app.at` SHA256 仍为 `756a438b7b388e1c842b435c464cfe01c1792f8420c92a2867316e245f6be722`。
- 真窗发现分类区域降级为单行并裁掉 Grid view；包面证据仍含 ShowGrid（先前脚本直接激活）。Iced 当前版本已有原生折行控件，已接入普通 `flex-wrap` 横排，正在验证真实按钮边界。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03 | outcome: partial（接通普通 Iced 横排折行） | code_commit: auto-ui 06530084091f1cd126b2f528572dff4b1c42af98 / auto-lang 1d8ca3b63b87850250f2000f206cc24638a2c491 | candidate_spec_commit: auto-lang 3d323709be50eab7e9896acc7e2bef749261c6c4 | next: work（实际窗口复跑）

- 分类横排使用现有 Iced `Row::wrap`。普通 `flex-wrap` 生效，`flex-nowrap` 保持单行。反向折行、拉伸和分布间距组合保留既有降级。
- Debug `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --lib --no-run -j 2` 首次因测试缺 `Headless` trait 导入退出 101，补全后 68.661 秒退出 0。新增 `p122_native_row_wrap_keeps_trailing_controls_in_view` 在 80 像素内验证末尾控件换行、仍在边界内及 nowrap 控制，进程 1.294 秒，退出 0。四条邻接对齐和快捷键回归 4/4（0.073–0.154 秒），Iced 样式适配组 11/11（0.155 秒）。发现和清理未分计，日志前缀 `r2-launcher-iced-row-wrap-`。原始 028 与 096 源仍为冻结版本。
- SD-02 候选文字补记 Iced 原生 Ctrl+Space 绑定与普通横排折行。SD-01 SHA256 `cd7566d74e1f165c8de376ab9121eb5453a87a49cc6fad3bec000294700b38c3`，SD-02 SHA256 `b0868959aeb3914f4a6fd83761360261a8815e9b0d917d7b72f7e2e11409a166`。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03、T-06 | outcome: partial（实际桌面确认和走查修正） | next: work（复核修正版的真窗及浏览器）

- 以默认 Iced 后端启动原 `--source`，无注入脚本。600 秒观察收到两次 Open、一次 PickCat 到 tool、三次 Invoke（Stopwatch 两次，Calculator 一次，均为独立模式具名拒绝）和两次 Close。关闭时 `visible=0` 且 `palette_instance=""`。29,907 帧，错误 0，观察期退出 6，含启动 607.476 秒。`r2-launcher-iced-live-keyboard-06.json` SHA256 `a76baf12ae5f7af30a49fcbb814a89ac0194d41042deda685bd92254843efd1a`。
- 普通横排折行版完成默认 Iced 真窗观察，所有分类与 Grid view 可见。用户实机确认键盘操作正常，报告面板透出灰色遮罩、Tab 未进入缩略图网格。原 `SPEC.md` 及 `vue_verify.mjs` 已约定 Tab 双向切换，属于原验收范围。
- 自定义 `dialog-content` 样式保留主题底色和边框等 chrome，同时允许显式样式覆盖。Iced 受检模态把自身未处理的 Tab 交给应用绑定。按用户走查反馈修正原 028 的 `.SwitchMode` 双向切换，并由 `.ShowGrid` 清理旧 palette 实例、聚焦网格编辑器；网格输入将导航键交给现有业务处理器。096 组件源保持冻结。T-01 原源哈希保留为开工基线，修正版按实际源重新绑定 V-03 和 V-04 证据。
- 受检模态的 Iced 单测覆盖自动聚焦、text/arrow/Enter 及 Tab 留给外层，1.178 秒通过。既有 Escape 与外侧点击隔离 1.543 秒通过。Debug 集成测试准备 62.182 秒，默认 Iced 程序构建 39.516 秒。当前回归继续核对真实窗口和浏览器中的双向 Tab、保留查询、焦点和网格启动。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03、T-06 | outcome: partial（实机双向 Tab 与主题卡片确认，修正两态遮罩） | next: work（对齐两态遮罩及根布局后复验）

- 跑默认 Iced 后端的修正版。脚本仅注入初次 Open，桌面输入后 11 次 SwitchMode 按 grid/palette 交替出现，最终为 grid。窗口保持响应，5,275 帧，观察上限退出 6，含启动 116.788 秒。真窗看见实色主题卡片，遮罩只在卡片后。证据 `r2-launcher-iced-dialog-tab-09.json` SHA256 `99240c6b92d21eda9758dd1b4235e167efb328feeeb34bc92c6f3e894b916f9d`。
- 真浏览器回放覆盖原流程，以及双向 Tab 保留查询并把焦点交给两态编辑器、网格方向键与 Enter 命中 Notes。实际生成 15.255 秒、生产构建 47.106 秒、Edge 检验 12.692 秒，全部退出 0。该轮的源 SHA256 `9596ae62e08bdd0aeb0aa56c3268259adb453b7aacfeb2cc321b74b71cf6d164`，`App.vue` SHA256 `1f18fb91c0849557aaef789eddbb9d61aa4dc88d503f221159e7d0c85a2d82cd`。该浏览器证据在遮罩修正前取得。
- 用户用两张真窗截图反馈遮罩颜色不同、缩略图背景露出宿主内边距。两态统一为 50% 黑色遮罩与主题卡片底色，独立 checked 全视口根按其声明占据宿主窗口。保留网格外点关闭与已声明的导航。
- 原 Launcher 定向用例在装好实际全局 Bridge 后可以重放 Tab 双向派发，进一步复现 `ui.focus` 只定位了外层 FocusTarget，网格编辑器未收到向下键。复现日志 `r2-launcher-original-tab-test-02.log` 报 12.241 秒且退出 101；修改真实焦点目标把焦点委托给同子树编辑器，待短测与原入口重验。

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | task_ids: T-03、T-06 | outcome: pass（原 Launcher 双端实跑与用户走查修正） | code_commit: auto-ui 31f25225f8dde9e88124c66d1a3d54f9767b2f45 / auto-lang 1d8ca3b63b87850250f2000f206cc24638a2c491 | candidate_spec_commit: auto-lang c7551dbb72a1770c79747379a178e56320eb7e74 | next: review（T-04，AV 阶段）

- 真窗历史证据与用户实测确认键盘可用，关闭清实例，另记录 11 次双向切换。新构建以相同原入口和默认 Iced 后端分别复跑 palette 与 grid。列表回放 36.251 秒，108 帧，退出 0。顺序 Open、Edit、Move×3、Submit、Close。输入 `to` 后确认 `012-stopwatch`，独立模式具名拒绝。关闭使 `visible=0`、`palette_instance=""`，关闭会话后丢弃一条迟到事件，错误 0。网格回放 24.617 秒，64 帧，退出 0。Open、ShowGrid、MoveDown、Pick，回读 `__desktop_cmd = "launch\t015-notes"`、`last = "015-notes"`、首个最近项和 `visible=0`，错误 0。回放通过窗口运行器注入动作，手动键盘证据以 09 和用户确认记账。测试源 SHA256 `b07241bb225144448025cf97cd85f19c81dd5608e4d61f8ab4af06ab0a673b69`，最新窗口程序 `181d8c3968a22553f4c8530b067a9aa3625aec64286c6587a0a1dc1c70038b15`。
- 最新窗口几何采用实际受检 Iced 树离屏渲染，逻辑 1280×800。Windows 桌面再次锁定，最后一轮未捕获新的桌面截图。缩略图及列表的四角和四边中点均有遮罩，颜色分别为 128 与 127 灰阶（两种 alpha 路径的整数舍入），卡片中央均为 RGB(9,14,26)。原生窗口回放和真实浏览器均进入缩略图视图。离屏诊断耗时 13.089 秒，仅为计划取证，诊断入口已移除。缩略图 PNG `bcc83e5e52ea66a58dade8e826e189daca35a1a576e3f1fcd091699a49b04863`，列表 PNG `bac984b2818f0840e854734362915434c4d82954e8334726dccc06dbb52747e8`。
- Debug Iced 程序准备 336.622 秒（依赖需重建）。显式 UI980 provider 准备后定向测试 4/4：受检具名编辑器聚焦、方向键、Enter 及 Tab 仲裁 1.506 秒，Escape 与外侧点击隔离 1.768 秒，单实例全视口、列表、网格与模态 4.760 秒，原 Launcher Tab 入网格、聚焦、方向键及 Enter 读回 Notes 9.203 秒。此前过长的多轮原源探针 12.241 秒保留在仓外，正式回归收敛到单次切换，双向桌面证据仍有效。测试构建首次因测试的 raw string 与借用写法退出 101，修正后 24.310 秒退出 0。发现和清理未分计。
- A2Vue 复用原工程入口正式生成 37.720 秒、生产构建 48.427 秒、Edge 真浏览器 7.591 秒，均退出 0。实测 Tab 双向、查询保留、两态焦点、拒绝恢复、外露 Grid view、网格键盘启动、关闭以及最近项持久化。两个面板底色与遮罩 CSS 计算色分别相同，网格遮罩边界为 `x=0,y=0,w=1280,h=800`。生成 `App.vue` SHA256 `81edcd6676215089dc22893861b3b193074322b36cbb31e4cd0102af9028854f`。预览服务和此次生成的依赖 junction 已清理。既有 `favicon.ico` 404 和 Vite 大 chunk 通知仍可见，应用断言全过。
- 证据目录 `D:/autostack/plan-artifacts/plan-122/`。列表 JSON `d4c418611c8d81a52488fc352a8a6c7fa9e160b0ca01ee3a4deac3cc038d3f0e`，网格 JSON `8f460fbfc1b3fa845a7fe26a09a9a7c8b6eaeea02a88db877da309e6eeb07d90`，Iced 定向 `d80feb4a1854a0c73c5052ccceab959fa23d3912f2e5c49cab225f7122f85bae`，A2Vue 浏览器 `8fe77a97117c525e035e54a92b5adef04062407bfcee1e6a3fdf6fb7f1659af7`，SD-02 候选 `384889a54eee8fbcd6be6ce99bfaa0d5cbae52b72b9ef1a0384812e8d8400698`。原 096 三模块版本不变，按 T-01 的实际提供模式验收。统一回归门留在后续阶段。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 14 | from: work | to: review | status: executing | outcome: pass（T-03 与 T-06） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 31f25225 / auto-lang c7551dbb7 | next: review（T-04 AV 阶段）

2026-11-25 stage: review | review_scope: phase | reviewer_identity/limitations: 独立上下文 av_phase_review 在原工作树复核，主会话另行重放原始证据和反例 | plan_id: PLAN-122 | plan_revision: r2 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui 31f25225f8dde9e88124c66d1a3d54f9767b2f45 / auto-lang c7551dbb72a1770c79747379a178e56320eb7e74 | diff_base: auto-ui 7f29547ae03815faaaa622a84324e0333c3a6805 / auto-lang 27a572afb951d1de3990641198f0c84aa0730eb1 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 cd7566d74e1f165c8de376ab9121eb5453a87a49cc6fad3bec000294700b38c3 / SD-02 384889a54eee8fbcd6be6ce99bfaa0d5cbae52b72b9ef1a0384812e8d8400698 | acceptance_results: AC-01 pass，AC-02 needs_fix，AC-04 needs_fix，AC-03/05 留原阶段 | next: work（T-02、T-03 回修；重验受影响 A2Vue 行）

| 发现 | 违背的验收与实证 | 回修与重放范围 |
|---|---|---|
| F-122-AV-01 缺省字段在组件边界失败 | V-02c，AC-02/04。`resolve.rs` 中旧裸列表到名义记录的转换对每一列无条件取键。以已有 typed widget property 用例为控，只将后一行改为 `{id: "任务"}`，经 `compile_age_package_with_scenario` → `evaluate_package_view` 实测 AV `TrapKind::ObjectMissing`，完整字段对照与错误布尔负例仍满足原断言。探针 `r2-review-av-sparse.rs` SHA256 `e23d581e5186a638433a1a8d08166f935a3a5ee78e57d77097e576b07f49866b`，结果 `r2-review-av-sparse.log` `41014ddf2dafb359564d90a54d061b23dfa8b0bc70e82b9067ddb61d203dd9cb`，准备 2.846 秒、运行 0.254 秒。原 096 的 `examples/command-palette/src/front/app.at` 已有省略字段的 `files.open`，原 028 的 `provided` 模式无法覆盖 `palette_local`。 | 在共享语言路径恢复缺省元数据和显式类型检查。原 096 local 入口分别用 VM、AV 和 A2Vue 对照缺省、布尔、非空关键词、排序和换位。复跑完整字段与错误类型负控，再复验受影响的原 028 行。 |
| F-122-AV-02 Launcher 原流程回归缺项 | V-03，AC-02/04。实机日志确认双向 Tab，最新真实 Iced 运行器回放只覆盖列表提交拒绝与直接 Close、网格成功写回。现有自动检查只覆盖单向 Tab 并完成网格导航。先前双向尝试 12.241 秒并在后续 MoveDown 上失败，另有原流程按键尝试 11.012 秒。最新版按键重建无原 Launcher Escape 清词、再 Escape 关闭及拒绝后再次编辑的证据。 | 恢复双向 Tab、受控查询与两态焦点的测试断言，补原 Launcher 拒绝后恢复和 Escape 清词/再按关闭。可拆成按义务独立计时的短用例，复跑原真实入口关联事件和状态。 |
| F-122-AV-03 本计划代码残留编译告警 | AC-04。当前实际构建在 `ace_source_prep.rs` 的 `mut parts`、`arm`、`moved` 发出 3 条警告。这些行属于本计划 r1 检查点，最终 AV 编译仍存在。 | 清理 3 处并复跑本计划的源准备回归与实际 Iced 构建。既有非本计划警告与新增变化分别核对。 |
| F-122-AV-04 跨行短路缺少可判别负控 | V-02d。现有断言确认换行后的 `computed` 值与依赖更新，右操作数是普通比较，提前求值也会得相同可见结果。 | 在受检消费端复跑可观察的右操作数负控，并用到达右侧的正例确认该控制确实有效。保留无键和非法键控制。 |

- 两目标工作树干净，`git diff --check` 通过。AutoUI r2 检查点为 `8e7ce8c0cbbce3e7434a9531568eb4e0a449b39a`，完整交付差额从上列开工基面核对。原 096 三个模块、local 示例及 028 `pac.at` 与开工基面一致。主检出的合并树只读预检无冲突，未发生合入。SD-01 与 SD-02 的大部分事实有实现支撑，缺省值边界和 Launcher Escape/恢复文字须随回修改验。
- 冻结产物的 13 条新增语言用例逐例 0.047–0.123 秒通过，另有受管理元素逃逸和越界反例通过。既有 `av_method_modes::use_after_move_of_method_arg_rejected` 在工作树和主检出缓存二进制均返回 `verify.double-move`，与 AutoLang PLAN-1133 §9 的具名基线相符，保留组红口径。语言日志 `r2-review-av-exact.log` SHA256 `f3467b82f20a686109ccd7b3eb8b5b96cf601daf981e82dc41e2537cea0cd7c7`。
- 原生现有产物复跑 6/6，逐例 0.768–7.612 秒。具名焦点、Escape 与外点隔离、全视口、原 028 单向 Tab 与 Notes 启动、合成输入、调用方插槽均有断言。双向 Tab 和原 Launcher Escape 按 F-122-AV-02 补回。Iced 日志 `r2-review-iced-exact.log` SHA256 `1c60eb269d26a8c7772ff3d50e332951ce0b38496cd9c526c16a72d52d4404bc`。统一门和 W1 收据保持待办。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 15 | from: review | to: work | status: executing | outcome: needs_fix（T-04，F-122-AV-01–04） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 31f25225 / auto-lang c7551dbb7 | next: work（按复核发现回修 T-02、T-03）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial | task_ids: T-02、T-03 | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | code_commit: auto-ui b61fdc24a5db0db76035170b64212d8748f225d1 / auto-lang 81140587d70ad90e63e2e6eb4b3bf73fc812ac82 | candidate_spec_commit: auto-lang 061f4974bdf73873c4b5ba73cfaaac6a09ae9d1b | next_responsible_role: work（同一回修范围续验）

- F-122-AV-01：在语言仓的受检组件输入保留旧裸列表中的对象行。稀疏嵌套字面量与运行期构造走同一类型边界。省略文本、布尔、列表字段分别得到空文本、`false`、空表。显式 `null` 或错误类型仍失败，名义记录与普通 Auto 的构造规则由原路径处理。保留原 CommandPalette 包模块与 096 原样输入。VM 对照从 096 原示例提取原命令字面量，覆盖无过滤顺序、ASCII 折叠、Unicode 关键词、禁用项与稀疏项的选择及换位，Debug 准备 55.603 秒，独立运行通过 0.320 秒，`r2-repair-vm-oracle-exact-04.log` SHA256 `0c7263b2ef1f42e775e71be8f1e6759fa0947c864103f33cba17934d1ed66360`。V-02c 仍须在 AV 和 A2Vue 的正式组件入口对照该原数据。
- F-122-AV-02：原 028 的 Escape 清掉非空查询时更换 palette 实例键。空查询再按 Escape 关闭。受检视图保留属性单独绑定的子组件的 `key`，供 AV 和 A2Vue 消费。原 028 Iced 测试分别核入网格启动、双向切换保留查询并重新聚焦、清词后仍打开且新实例接收下一次 Escape。独立运行 9.726、9.853、9.898 秒通过。拒绝恢复的首次串行逐键回放通过但耗时 12.837 秒，批量移动键在窗口派发顺序遇到 `Tick`。最新 Iced 输入法一次提交 `to`，方向键至 Stopwatch，Enter 获拒绝，保持未发出启动请求，继续键入 `d` 确实得到 `tod` 并清除响应。Debug 准备 40.166 秒，独立通过 11.369 秒，超过 10 秒，`r2-repair-rejection-exact-04.log` SHA256 `cee32854231cae9dddb124b4bc1298d39392e1235cee3ded0c2f8a10565b558c`。同时观察到 1099 的 ABI worker 构建和 116 的 A2Vue 组编译，需在空闲基线上复测并继续降耗。新版默认 Iced 真窗和 A2Vue 真浏览器仍须重验。
- F-122-AV-03：ACE 桥接测试编译去掉本计划的三处 prep 警告，构建从 277 条降到 274 条既有警告。默认 `auto-ui-tools` 构建发现一处既有可选 A2Vue 模块调用无编译守卫。已补齐 `ace-vue` 守卫并移除该路径向上一计划目录的硬编码写入，默认配置构建通过。
- F-122-AV-04：用跨行 `computed` 的除零右操作数做可判别对照。禁用分支显示 `skipped`，启用后确实返回 `DivByZero`，设安全除数后显示 `matched`。保留键重排和非法键对照。冻结 AV Debug 专编最终 29.412 秒，逐例 14/14，0.066–0.291 秒；日志 `r2-repair-av-all-p122.log` SHA256 `7933056b4b66f8ccfee678f29b9e605d0f72e3d303471af7483d94e9bb92e2db`。Iced 原项目首次共编 163.020 秒，后一次含键恢复共编约 155 秒。三条通过加一条待重放原始日志 `r2-repair-iced-tests-02.log` SHA256 `2e6a575d9a26bc034225851cd1052415f859e1d5600fd728fd7395a9473eef03`。发现和清理未单项计时。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 16 | from: work | to: work | status: executing | outcome: partial（F-122-AV-01–04，AV 语言和 VM 对照已验证，正式双端及计时门待核） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui b61fdc24 / auto-lang 061f4974b | next: work（原 096 local 的受检对照、原 028 双端及 Iced 计时复验）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（T-04 发现回修） | task_ids: T-02、T-03，T-06 受影响行复验 | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | code_commit: auto-ui 8ea207bebfd98842d1ba7c0eb153667c7f75ec0a / auto-lang 9812455cf84317102529533a1a65e97b4a15c826 | candidate_spec_commit: auto-lang 7f6a377613c39ca3027b9b75fc03544c3a308c33 | next_responsible_role: review（T-04 AV 阶段复审）

- F-122-AV-01：原 096 Settings 入口在语言字段修复后进入 `Env.track()` 绑定，首次原窗试跑退出 4，0.901 秒，日志 `r2-repair-original-local-admit.log`。复用既有未遮蔽轨别判定，接通受检赋值和局部量读取 `ace`，只移除不可达的旧轨分支。首条语言验证定位到旧分支移除后残留的外调用标记，继续修正为检查余下外调用并保留未投影语句的拒绝条件。新例确认轨别读、`vm` 分支跳过、局部遮蔽及可达旧宿主调用负控。原 096 示例和三个组件模块均未改动。原 Settings `app.at` SHA256 `295d11f66733762566981969243c739b4b4cc0db3b1c29876f48cffa8e18cd12`。原 Settings 默认 Iced 窗口回放打开入口，240 帧、0 错误，11.107 秒，读回七项原数据和 `runtime_track=ace`。正式 AV 包面定向用例对照 VM 的原始顺序、ASCII 折叠、Unicode 关键词、禁用项、稀疏项和方向键选择。复用 round 16 的同输入 VM 对照 0.320 秒。本轮首次原 A2Vue Settings 正式生成、离线安装、生产构建和 Edge 对照全部通过。
- F-122-AV-02：原 028 默认 Iced 的第一轮紧间隔注入仅记录 Open、7 次 Tick，观察超时，窗口渲染 2,097 帧。单独打开的控制退出 0、360 帧、19.166 秒，实证当前动作索引。按该索引拉开正式回放间隔。原窗口读回 Open、Edit(`to`)、Move、Submit 指向 `012-stopwatch` 的具名拒绝、Edit(`tod`) 清响应、首次 Close 清词且 `visible=1`、再次 Close 清实例且 `visible=0`，另外关闭会话丢弃一条迟到事件。1,054 帧、0 错误、退出 0、33.086 秒。原网格窗口读回 ShowGrid、MoveDown、Pick，`__desktop_cmd=launch\t015-notes`，`last` 与首个最近项都是 `015-notes`，并关闭。440 帧、0 错误、退出 0、17.051 秒。上述窗口回放由运行器注入动作。Iced 模拟器原入口定向核键盘仲裁、查询、焦点、两次 Escape、网格启动与拒绝恢复。历史物理 Tab/键盘日志保留本来的来源和版本口径。
- F-122-AV-03、04：复编后保留原有告警基线，本计划三条 prep 警告仍已消除。受检 AV 重新验证跨行除零短路、非法键及重排、稀疏和错型控制。Launcher A2Vue 在原工程通过输入、导航、拒绝后继续编辑、Escape 清词后再按关闭、Ctrl+Space 重开、两向 Tab、Notes 请求、最近项持久化、两态 CSS 同色和 1280×800 全视口。新 A2Vue 工具重新计算 21 个生成构建输入，逐文件与真实浏览器测试过的构建输入一致。生成 App.vue SHA256 `6ac6ed46214a7842ffacbf36b5508fe0b993686e92a91db7290f50978ab9456e`。Settings App.vue SHA256 `16cb1ba1058719b2f787f9b22fa8ae20a94a395c673ff1c9096e5c87dc5d03bb`。Launcher 的 favicon 404 与两工程 Vite 的大 chunk 通知保留，页面异常断言为空。

| 当前验证 | 准备或构建墙钟 | 执行墙钟与结果 |
|---|---|---|
| AutoLang `ace-av --test conformance` 的 `plan981_age_package_av::p122_*` | 最新 Debug 46.325 秒 | 15/15，逐例 0.056–0.204 秒；新增未遮蔽轨别用例首次修好后 0.086 秒，冻结复跑 0.182 秒 |
| AutoUI `plan114_widget_packages` 精确用例 | Debug 33.824 秒；UI980 显式前置 0.336 秒 | 8/8，Settings 原数据 3.018 秒、Launcher 拒绝恢复 8.592 秒、Tab 入网格 8.035 秒、双向 Tab 8.408 秒、Escape 清词和关闭 8.179 秒、模态编辑键 1.235 秒、模态 Escape/外点 2.140 秒、既有视口 6.563 秒。前轮 11.369 秒的拒绝用例记录保留 |
| 原窗两项目的执行取证 | 初版 Iced/Vue 工具 26.774／179.344 秒，轨别修复后最终工具 117.005／90.035 秒 | 096 打开 11.107 秒，028 列表 33.086 秒、网格 17.051 秒，均退出 0 |
| 原 A2Vue 028 与 096 | 028 首轮生成 45.317 秒、离线安装 0.868 秒、生产构建 37.069 秒，最终生成 42.443 秒且输入同字节。096 生成 8.099 秒、离线安装 11.637 秒、生产构建 9.623 秒 | Edge 158.0.4370.33。028 含截图首轮 21.415 秒、最终截图回放 19.055 秒，相同断言无截图的冻结回放 4.060 秒，全部退出 0。096 同 VM 预期的浏览器回放 8.934 秒，退出 0 |

测试发现和各例清理未独立计时。浏览器预览均退出，临时工程依赖 junction 和两处生成 `node_modules` 的链接均清理。两产品树干净且 `wt-guard` 退出 0。`git diff --check` 通过。两仓只读 `merge-tree` 无冲突，本轮未合入。统一门按原归属留 T-05/T-08。

| 冻结证据（`D:/autostack/plan-artifacts/plan-122/`） | SHA256 |
|---|---|
| `r2-repair-final-av-exact.log`、`r2-repair-final-native-exact.log`、`r2-repair-final-native-controls.log` | `411e4998b0c72750229dd63f5598e775de73748133aef315be7b4cc5c94ff314` / `552e9f685da1157a3b8da49b486fb256c356d0a86c223515cb37715e5c7e5eaf` / `7d427b2f9ac1557cb160f7cb0bbfb970123762dfee364066a2e119c87a26be03` |
| `r2-repair-launcher-native-02.json`、`r2-repair-launcher-grid-native.json`、`r2-repair-settings-native-open.json` | `235011f1126c8c053f0ff4f901fb4bc6d7b741d2ed0c1fae3f4621c6f1b8b48b` / `72d5beba38992f93950442d77764d0500db8be21cc564bb91ae1d161038d8846` / `b0fb4b8fcfd008a08846aed0d0b095e807a951bde38de39b2e77a4489108ccc3` |
| `r2-repair-launcher-browser-assertions.log`、`r2-repair-launcher-final-vue.sha256`、`r2-repair-settings-browser.log` | `ee5bfe83e4ea96e508b10c8df4ccd6a13a206bed879dc3aed930a8f633b4f330` / `df0f770bc1abe58204fa84138941470b65754fae4f5f1cbaf67d17642558a750` / `3fb3d2143d18c213e736f646747aec3a227ac0c6a4a9139fddb42d8a8250d96e` |
| Launcher `app.at`、最终 Iced exe、最终 A2Vue exe | `310e6b2e20b35b28aaaac5dd0ddd34eba30e7c981c4115ea3092b1df4ebf0eb6` / `ebc6acc46808f5d9960599d4fc7a850bd83556c77074bf464b62a873ecbdcf55` / `54c5b7ff52cb6bcd60e842173ad8874dbfbbb3cedcbcd3042e9e029663a21c2c` |
| SD-01、SD-02 候选 | `95df448c43e27e5160b43a9e863c2cbc54e8f02b3047d341a76544aa06c0ef13` / `9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec` |

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 17 | from: work | to: review | status: executing | outcome: pass（T-02、T-03 回修，T-06 受影响行复验） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8ea207be / auto-lang 7f6a37761 | next: review（T-04 AV 阶段独立复审）

2026-11-25 stage: review | review_scope: phase | reviewer_identity/limitations: 独立上下文 av_phase_review 复核冻结工作树与原始证据，主会话单独重核事件并精确重放反例。真实窗口证据沿用运行器回放和已标版本的实机记录 | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（T-04，F-122-AV-01–04 关闭） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui 8ea207bebfd98842d1ba7c0eb153667c7f75ec0a / auto-lang 7f6a377613c39ca3027b9b75fc03544c3a308c33（产品 9812455cf84317102529533a1a65e97b4a15c826） | base_commit: auto-ui 7f29547ae03815faaaa622a84324e0333c3a6805 / auto-lang 27a572afb951d1de3990641198f0c84aa0730eb1 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 95df448c43e27e5160b43a9e863c2cbc54e8f02b3047d341a76544aa06c0ef13 / SD-02 9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec | acceptance_results: AC-01 pass，AC-02 pass，AC-04 AV phase pass，AC-03 与 AC-04 终审留 T-07，AC-05 留 T-05/T-08 | pending_closeout_gates: SD-01 与 PLAN-1099 文尾调和、主线候选受影响固定组、W1 实际回执 | next: merge（T-05 AV 阶段）

| 回修项 | 独立复审结果 |
|---|---|
| F-122-AV-01 | 原 096 示例与三个包模块、原 028 `pac.at` 和开工版本一致。核原 Settings V-02c 对照的无过滤顺序、ASCII 折叠、Unicode 关键词、禁用项、稀疏 `files.open`、方向键移动。AV 的属性边界对同一组数据验证显式 `null` 和错误值失败。`Env.track()` 的旧轨不可达分支、局部遮蔽和活动旧宿主调用均有控制。追加复审反例以同一裸列表同时喂子组件并在父 handler 做整数累加。AV 读回子项 `x:2`、`y:3` 和父状态 `5`。 |
| F-122-AV-02 | 核冻结 JSON。默认原窗回放 1,054 帧，Stopwatch 拒绝后可输入 `tod`，首次 Close 清词留窗、再次 Close 清实例，关闭会话丢弃一个迟到事件。网格原窗 440 帧，`launch\t015-notes` 及最近项齐全。实际键盘路径由原入口 Iced 模拟器核验焦点、输入、双向 Tab 和两次 Escape。保留原物理键盘日志的版本口径。 |
| F-122-AV-03 | 当前 ACE provider 为显式前置。本计划三处新增 prep 警告从构建日志消失。保留既有 274 条 runtime 告警及早先超时结果。冻结当前正式用例全部过 10 秒门，四条原 Launcher 分别 8.035、8.408、8.179、8.592 秒，原 Settings 3.018 秒及 096 VM 对照 0.320 秒。 |
| F-122-AV-04 | 跨行 `computed` 的除零右侧在被跳过时输出 `skipped`，启用时 trap 为 `DivByZero`，安全值输出 `matched`。同核真实键重排事件、非法键拒绝、无键原网格。 |

- 复审无新增正式用例，复用 round 17 的 15 条 AV 和 8 条 Iced 冻结 Debug 时序，同输入 VM 采用 round 16 的记录。主会话用已准备的产物逐例重放五条 AV，稀疏属性、轨别、跨行短路、带键重排及既有 p107 过滤对照均通过，0.059–0.374 秒。`plan114_widget_packages` 原 Settings 与模态 Escape 隔离 2/2，2.568、1.945 秒。追加仓外动态输入和父迭代相邻探针准备 3.856 秒、实际执行 0.207 秒，未增产品测试。没有 Cargo 新构建，测试发现和清理未单项计量。复审日志 `r2-rereview-targeted-lang.log` `5474fc4b53f65a18862f2e8a556f9c59dc04f7790b597dd28dc131a28e08b7ea`，`r2-rereview-targeted-iced.log` `0b62300363687a746c9a697e2aa170815859811bf15528f1f7ee71394e810851`，仓外探针输入 `r2-rereview-typed-widget-local-iterate.rs` `48edf6950ff34d7293acd47e40ccb83b0e9dd07c50fa4839b57c87098a880f10`，输出 `e046680d11fe01b92c7e22e67d03367d7436bc68b7cb4324a12b8bca3dbce3c2`。原始证据的独立哈希/状态审核 `r2-rereview-raw-audit.log` `d48876bd8fdf26c0f1830b5d8dac3da12aa73834a71ef6b824cc7f91f98eb39e`。
- 主线预检发生文档并发变更。AutoLang `merge-tree` 唯一冲突是 `m2-age.md` 文尾，PLAN-1099 主线与本计划都新增 §8。T-05 保留双方内容与独立节号，重绑候选哈希，若调和出现代码或规范语义变化则依评审规则复核。`m2-autoui.md` 主线无并发差额，AutoUI 合并预检无冲突。统一回归、W1 收据和最终 A2Vue 交付照原阶段执行。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 18 | from: review | to: merge | status: executing | outcome: pass（T-04 AV 独立复审） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8ea207be / auto-lang 7f6a37761 | next: merge（T-05 AV 阶段合入与 W1 收据）

2026-11-25 stage: merge | review_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: needs_fix（F-122-MERGE-01，AGE 包面语法冻结值） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | candidate_commits: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 49207c83e0993965e673eb4e22960ab550abf32c | base_commits: auto-ui 98f16dae48347df5c24043f077d0876310d978ef / auto-lang 1665a741dc994274f95304ee954d689ad2d69b80 | delivery: pending | archive: pending | cleanup: pending | next: work（T-02 定点回修）

- 两棵原工作树已完成重基。AutoUI 29 个 patch 均等价。AutoLang 22 个 patch 等价，唯一差异为 `m2-age.md` 的调和。逐字节比对通过，PLAN-1099 §8 与主线相同，原 Launcher 节内容相同且节号由 §8 改为 §9。规范候选 SHA256 为 `m2-age.md` `aee1db8d13c425b62d989da0d161ef86b99c28e515d8ae5d01d9fdad089eed01` 和 `m2-autoui.md` `9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec`。两仓 `git diff --check` 通过。`t05-ui-range-diff.txt` `6d586f2760c41685c48612cd1d3cd4505bcb78ba0aec1d8a618169f980a29e74`，`t05-lang-range-diff.txt` `f9b7465364d904b3021e1c81106b34c7242a8f267bc593b853abf3fbe724ea05`。
- **F-122-MERGE-01**。Plan 122 的包面 `key:`、handler 早退、集合循环、条件链、带末位 `$event` 的输入和逻辑右侧续行改变 AgePackage 语法身份。`plan981_grammar_scope::p981_age_package_grammar_id_is_frozen` 的期望仍是 PLAN-118 的 `efb064f2f9dac8715600cc94e725a23d32dcd0dc02a303ec1e9ac6777f045583`，本候选实际为 `ee8d433a5ffa52c37062aa7b3f912fc43628e3d22594ce313286dcdd807c9bd3`。邻居冻结表、隔离和重复查询三例均过。回修于 AutoLang 原工作树，核语法差额与实际身份后具名更新唯一受影响的冻结行，保留邻居断言。复跑冻结组及影响的语法行为，由 T-04 定点复核回修和候选绑定。T-03、T-06 已采集的应用证据保留。

| 预检范围 | Debug 准备 | 测试 | 日志 SHA256 |
|---|---|---|---|
| 候选 AutoLang `ace-core --test conformance plan981_grammar_scope::` | 构建 26.03 秒 | 3 过、1 失败，0.44 秒，退出 101 | `t05-core-grammar-preflight.log` `223e2a37c14cd35c76da7303ea8042f0e6790eb1058ab9487174e1c5a37a3096` |
| AutoLang 主线 `1665a741` 同命令同输入 | 构建 29.69 秒 | 4 过，0.46 秒，退出 0 | `t05-core-grammar-main.log` `8eb21752af07482036bc5069129b3da01e683a20f56b797a4e0794c20890eeee` |

命令为 `cargo test --offline --locked -p ace-core --test conformance plan981_grammar_scope:: -- --nocapture`。本轮无新增用例，发现和清理未单独计时。五组 AutoLang 统一回归只核过选择范围，正式执行及 AutoUI 受影响测试待回修。AV 与 A2Vue 使用同一组实现，按已归档 PLAN-117 的安排送同一候选 T-07 终审，再用已审提交办理两仓正式合入，分别出具 W1 和 A2Vue 收据。T-05 仍待实际落主与 W1 收据。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 19 | from: merge/T-05 | to: work/T-02 | status: executing | outcome: needs_fix（F-122-MERGE-01） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang 49207c83 | next: work（包面语法冻结值定点回修 → T-04 复核 → T-05 门禁）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（T-02 定点回修） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui 98f16dae48347df5c24043f077d0876310d978ef / auto-lang 1665a741dc994274f95304ee954d689ad2d69b80 | code_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 0bb2a8cc594f8fdf7353def6140e7c5b272224d7 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02 | blockers: 无 | next_responsible_role: review（T-04 定点复核）

| 回修项 | 不变量与验证 | 当前结果与剩余门 |
|---|---|---|
| F-122-MERGE-01 | `profile_grammar(AgePackage)` 实编产生的 `grammar_id` 与具名冻结值一致，并保持邻居身份、包面独立性、重复读取稳定。使用 round 19 原失败和主线对照。以邻居固定表、普通 Auto 前端正反例、AV 包面新增语法及程序 codec 复核实际影响。 | `plan981_grammar_scope.rs` 仅变 AgePackage 一行期望 `efb064f2…` → `ee8d433a…` 及其版本说明。冻结以下四组验证均通过。生产代码、用例输入、依赖和规范候选与 round 19 一致，两棵计划工作树干净。T-04 定点复核、T-05/T-08 统一门和正式交付待办。 |

| 实际范围 | 结果 | Debug 准备 | 测试 | 总耗时 | 日志 SHA256 |
|---|---|---|---|---|---|
| `ace-core --test conformance plan981_grammar_scope::` | 4/4，过滤 917 | 2.33 秒 | 0.43 秒 | 2.909 秒 | `r20-age-grammar-freeze-final.log` `f1b17da0a1d76856281e79c7678567ac628f20b30f7e444690190f1fcd7ba4ec` |
| 同一 `ace-core` 最终产物 `source_frontend::` | 14/14，过滤 907 | 复用已准备产物 | 0.17 秒 | 0.191 秒 | `r20-age-grammar-source-neighbours-final.log` `12297610dda961f60cb7c4656fd0ea5a17e14a3fdc726702e4f67709b0386c5b` |
| `ace-av --test conformance`，`plan981_age_package_av::p122_` 的 handler 早退正反例、无列表 `while/else if`、列表与其他循环、键重排、跨行短路、捕获参数与 `$event`，逐例 `--exact` | 7/7，每次过滤 1626 | `--no-run` 外层 43.611 秒 | 按表列顺序 0.105、0.047、0.088、0.114、0.105、0.057、0.099 秒 | 测试控制器 0.629 秒 | `r20-age-grammar-av-prep.log` `14d265c68cf1a63a5267dad34c78a1f60bad3d5118ebb3c597cb1e126b3a64ba`，`r20-age-grammar-av-exact.log` `41b11dc797cd3ae4d10aadaf49c9dceac3766b1e97a7406f9cdec6b18d8da573` |
| `ace-syntax-runtime --lib program_codec::tests::` | 4/4，过滤 43 | 4.32 秒 | 0.01 秒 | 4.609 秒 | `r20-age-grammar-codec.log` `1a7bb5cb85dd4ef03bd4e251c23a8b1737b09ab63d82e4c4e6ae69844dfcbfed` |

Cargo 验证用 `--offline --locked -j 2`。最终注释调整前冻结组已跑 4/4，准备 2.64 秒，执行 0.44 秒，外层 3.211 秒，原日志 `r20-age-grammar-freeze.log` `0fb0f6d40f83f50b55bae2afb0462f4a7f6be46b0173594d07604a74946931b9`。发现与清理未单独计量。本轮无新用例，保留既有编译告警。T-03 原窗口和 T-06 原浏览器证据沿用已具名输入及同生产代码差额。无待决项。AV/A2Vue 统一门仍归合入阶段。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 20 | from: work/T-02 | to: review/T-04 | status: executing | outcome: pass（F-122-MERGE-01 回修验证） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang 0bb2a8cc5 | next: review（T-04 定点复核）

2026-11-25 stage: review | review_scope: phase/T-04 | reviewer_identity/limitations: 独立上下文 av_phase_review 核实冻结差额、原始证据和规范，主会话另外逐例重跑 | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（F-122-MERGE-01 已关闭） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 0bb2a8cc594f8fdf7353def6140e7c5b272224d7 | base_commit: auto-ui 98f16dae48347df5c24043f077d0876310d978ef / auto-lang 1665a741dc994274f95304ee954d689ad2d69b80 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 aee1db8d13c425b62d989da0d161ef86b99c28e515d8ae5d01d9fdad089eed01 / SD-02 9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec | acceptance_results: AC-01/02 和 AC-04 AV 阶段通过，沿用 round 18 原窗口记录及其版本边界。AC-03/04 双端终审留 T-07，AC-05 待交付 | pending_closeout_gates: T-05 受影响固定组、T-07、两仓线性合入、W1/A2Vue 收据、T-08 归档清理 | next: merge（T-05）

- 独立复核读回 round 19 主线同输入 4/4、候选旧断言 3/4 的原始控制。语法指纹由编译的 `GrammarProgram` 身份得出，新冻结值 `ee8d433a…` 在更新断言之前已出现。回修只涉及同一测试的包面期望及版本说明，保留邻居冻结表、包面隔离和重复读取断言。重核新语法的专属 profile 限制及相关 ACE lock、语法生产文件、028 与 096 源的重基差额。复核没有新增正式用例。
- 逐字节重核 SD-01 含主线 PLAN-1099 的完整 §8 与原 Launcher §9，SD-02 等同原审文本。原工作树与附属依赖干净且提交与交接一致。AutoUI 29 个 patch 等价，AutoLang 22 个 patch 等价加 1 个纯规范调和，回修为单独的测试提交。底座并入 AutoUI PLAN-126 的 renderer 改动、AutoLang 1132 的文本读取及 1133 的前门和 AV 变更。原 Iced/Edge 记录证明各自冻结输入，当前底座组合由受影响统一门和 T-07 复核。

| 实际重放 | 结果 | 准备 | 逐例执行 | 控制器总耗时 | 日志 SHA256 |
|---|---|---|---|---|---|
| `ace-core --test conformance`，`plan981_grammar_scope` 四条 `--exact`（邻居冻结表、隔离、重复查询、包面身份） | 4/4，每次过滤 920 | 已准备 Debug 产物，核 SHA256 | 0.453、0.502、0.055、0.047 秒 | 1.070 秒 | `r21-review-grammar-replay.log` `5d1863270b1597e6c033be94f433d6c2101b1b11fe30ff377fea576c2ce70141` |
| `ace-av --test conformance`，`plan981_age_package_av` 三条 `--exact`（三类循环、短路对照、handler 携值拒绝） | 3/3，每次过滤 1626 | 已准备 Debug 产物，核 SHA256 | 0.111、0.060、0.044 秒 | 0.222 秒 | `r21-review-av-grammar-controls.log` `ee5abc2797718ebed2cfe478c978ef627e6b13a22375b94d7f51072d993bce63` |

发现和清理未分计时，本轮无新编译。独立上下文核验 round 20 原件，14 条普通 Auto 前端、7 条 AV 验证、4 条 codec 结果保留其原始范围。统一门及实际合入留 T-05/T-08。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 21 | from: review/T-04 | to: merge/T-05 | status: executing | outcome: pass（F-122-MERGE-01 定点复核） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang 0bb2a8cc5 | next: merge（T-05 受影响统一门）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（准备队列已启动） | reviewed_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 0bb2a8cc594f8fdf7353def6140e7c5b272224d7 | phase_gate: queued | delivery: pending | next: merge（续读同一队列、验证 AutoUI、准备双端终审）

- `cargo t` 同一固定入口的只读选择核对 5 个实际调用。`ace-syntax` 核语法与 codec，`ace-source` 核包面前门，`ace-av` 核 AV 受检值和宿主派发，`ace-lowering` 核已变的 MIR 接口，`ace-a2x` 核共享与 JS widget 生成。选择配置 SHA256 `a560d21924cbef243572962499fb7a0eff661b1614767a469118ec3009df8a5f`，`r22-phase-gate/selection.log` SHA256 `fca993365ca609b751fa5875f74be040e2f2ceddade3ff1163fb99012879abb8`。未改变固定组或排除条件。
- 先观察 `lang-1128/auto-ui` 的 `ase_native_todo` 和后续 `autoscape_shell_navigation`、`autoscape_autoweb_readonly`，以及 Plan 1054 的 `ace-native ace-aac-bridge --prepare-only --debug-tools`。11:26:16 启动本计划 PowerShell 控制器 PID `1248432`，命令文件 `r22-phase-gate/run-language-gate.ps1` SHA256 `fac560c30fd000c486edf02f35d32101d437eb1ba88fd5a140584dcc06d8b391`。11:29:27 对照进程名、启动时间和命令，控制器仍在等待，累计约 191 秒。Plan 1054 固定组 PID `1102700` 仍活跃，工具阶段已到 `a2x-worker`。控制器记录 `r22-phase-gate/occupancy.log` 持续写入。待机器空闲即用 `--prepare-only --debug-tools` 准备 Debug 归档，再复查空闲、以同一 `prepared.json` 通过 `--run-prepared` 消费归档。本轮阶段门编译、发现、执行与清理均未发生，无新增用例。
- AutoUI 受影响组静态清单 `r22-phase-gate/ui-selection.md` SHA256 `8ca2dc43865d3aa08667c5e8e74da79f234fd4c874cedd1a0d53def291ec5ded`，覆盖包与模态、Iced 投影、样式、原 096 VM 对照和 Vue 入口。正式准备与执行在语言门后使用空闲机器。已登记 1133 原 `ace-source`、`ace-av` 与 117 的 Chart CSS 失败作为候选对照，当前结果按实际测试 ID 和同输入诊断逐项归因。
- W1 U06 028 草稿已按 1071 的分母和 `m2-autoui.md` §14 对照。列出原列表拒绝、恢复和关闭，原 Thumb 网格启动请求与最近项，以及 096 辅助对照的版本。`r22-phase-gate/w1-u06-candidate.md` SHA256 `008e1c2c31e534370a7b460b4b0a8fa7f906f375124b3b331a0f34a43ca4ee67`。回归、T-07 及交付提交待回填，W1 尚未签发。产品主线本轮未写入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 22 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（固定组队列及 W1 草稿已就绪） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang 0bb2a8cc5 | next: merge（重查 PID 1248432 和队列实际阶段，顺序跑 AutoUI 回归）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（五个语言组归档完成，工具准备中，AutoUI 已排队） | reviewed_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 0bb2a8cc594f8fdf7353def6140e7c5b272224d7 | phase_gate: preparing | delivery: pending | next: merge（取同一语言和 AutoUI 控制器终态）

- 原语言队列 `1248432` 在 11:31:22 确认空闲，累计等待 305.268 秒。`cargo t ace-syntax ace-source ace-av ace-lowering ace-a2x --prepare-only --debug-tools` 在同一候选启动，固定组进程 PID `433868`，其 `fixed-tests.py` PID `753484`。原有 Plan 1054 运行已退出，后续基线比较作业于 11:33:07 新启动，部分准备时间与本计划重叠。语言控制器已安排执行前再次确认空闲。
- 五个归档的 Debug 编译与封装按组依次为 `ace-syntax` 23.069 秒、`ace-source` 34.164 秒、`ace-av` 45.607 秒、`ace-lowering` 21.455 秒、`ace-a2x` 21.375 秒，均退出 0。原始记录 `r22-phase-gate/language-prepared/{0…4}/archive-{0…4}.command.json`。11:35:23 核实 PID `467348`、`539576` 正准备同工作树 `auto-case` 与 `test-case-pilot`，之后还要准备执行器和运行时。五组均未发现或执行测试，最终准备墙钟和清理待计。本轮无新增用例。
- AutoUI 用 `cargo metadata --locked --offline --no-deps` 核定 4 个集成目标和原生窗口 example 的 owner，脚本通过 PowerShell 语法检查，原浏览器用例的 Node 依赖在其正式候选路径可读。11:32:46 发起 PID `525644`，核定正在等原语言控制器与机器空闲。`r22-phase-gate/run-ui-gate.ps1` SHA256 `02af512042164c8755a23e125c5c23555b6cbbf392ae8852f8503767a8d78238`。先准备窗口 Debug 产物和显式 scratch provider，再准备 nextest 归档，执行前复核候选和空闲。日常受影响选择与两个显式真浏览器用例分开，后者进入真实挂载和交互。AutoUI 准备、发现、执行及清理尚未开始。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 23 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（语言归档 5/5，执行前置准备进行中，AutoUI 已排队） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang 0bb2a8cc5 | next: merge（重查原 PID 1248432、525644 并处理实际结果）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: needs_fix（F-122-MERGE-02） | candidate: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 0bb2a8cc594f8fdf7353def6140e7c5b272224d7 | phase_gate: failed | delivery: pending | next: work（T-02 AutoLang 包面属性投影回修）

**F-122-MERGE-02（AC-02/03，T-02 与 T-04 回修）**。固定组的原有 `ace-core::conformance$plan118_package_surface::p118_child_property_binds_lazy_view_data_list` 在当前候选失败（0.159 秒），诊断为 `source.syntax`、`expected expression, found '['`，偏移 106–107。测试将父 `var palette = ["#111827FF"]` 直接绑定子 `palette: List = []`，原有 oracle 要求编译并保留两个组件。测试源和输入与主线 `1665a741dc994274f95304ee954d689ad2d69b80` 相同。用该提交已编译 Debug 产物在当前仅新增计划文档的主线 `7b584f437` 上原项重放 1/1、退出 0，测试 0.08 秒、外层 0.597 秒。原件 `r22-phase-gate/p118-lazy-view-baseline.log` SHA256 `f3bee7fc3fa384cd4d9356fa44af7a622dc3b0c978bfac774f96b26bfaa9dbfd`。

- 候选差额将 `project_handler_record_list(initial)` 失败后的普通 `project_expr_sync(initial)` 放进通用 `widget_input` 路径。`WidgetListProjection::model_fields` 也包含旧裸 `List` 参数。其字符串列表属于惰性 view-data，不能经普通表达式投影，探测过程会留下 `source.syntax`。回修须保留原惰性标量列表，并核当前稀疏和嵌套记录属性、旧裸 List 的既有行为、同一列表由父 handler 与受检子组件同时消费。最小重放为原 `plan118_package_surface` 单例与 `plan981_age_package_av` 的记录正反控、原 096/028 包入口。保留已修复的语法指纹和邻居断言。

| AutoLang 固定组 | 通过 / 实跑 | 原 ignore | 发现秒 | 执行秒 |
|---|---:|---:|---:|---:|
| `ace-syntax` | 162 / 162 | 0 | 2.355 | 5.432 |
| `ace-source` | 1,029 / 1,035 | 1 | 2.614 | 12.263 |
| `ace-av` | 1,713 / 1,779 | 0 | 5.322 | 49.091 |
| `ace-lowering` | 9 / 9 | 0 | 1.472 | 1.634 |
| `ace-a2x` | 395 / 395 | 4 | 11.868 | 108.806 |

- 准备 401.563 秒、退出 0；准备后等空闲 4.274 秒。`--run-prepared` 外层 202.374 秒，内部 201.046 秒、退出 1。3,380 条实跑，3,308 通过，零缺失终态，既有 ignore 5 条。准备、执行的 source identity 均 `faf7c320fcf1b77b349fdad68b0c08237c2bc814942b8e087f3617bd90d649dd`。原 `prepared.json` SHA256 `8d52ba08075e88555caf8c0343fa3db5bc445a5dcc9e29a5563e4c7873808548`，`results.json` SHA256 `3541e1fbe9080baa9db222ab304e1d5c0161dc4354c1abe2308115085a9d7ea7`，`language-run.log` SHA256 `562a8d8f01392a999359267e23ae48f5867e6a48048412180ccce10c0aff78fd`。清理未单独计时。
- 本计划的 21 条语言新增用例全部通过。受检语法编解码 0.288 秒、15 条 AV 新用例 0.111–0.363 秒、5 条 TS 新用例 0.475–0.512 秒，逐例实际终态在上述 `results.json`。本轮无新增用例。固定 `ace-a2x` 里既有 `a2x-worker` Rust 输出集成用例有调用 `rustc` 的记录，保留其原始行为和结果。本计划新增的 TS 语义测试走其 JS 行为入口。
- 失败分属三部分。`ace-source` 的原 5 条 `text_record_source` 与归档 PLAN-1133 的身份和 `verify.double-move` 一致，另 1 条为本轮已实证的新回归。`ace-av` 的 51 条分布与 PLAN-1133 历史失败族相符，保持 FAIL，最终归因保留逐项输入和诊断。新增出现的 `c_provider_1125` 8 条与 `py_lane_probe_1094` 7 条都报告 `foreign.prepared`，分别缺 `parity1093_c.descriptor.json` 和 `py.descriptor.json`。`ace-av` 固定组自身的工具列表没有 `av-providers`，后续需要按 `toolchains.json` 的 `ace-abi` Debug `prepare-av-providers` 明确准备后再执行，测试过程保持只消费准备产物。原 `ace-av` 子结果 SHA256 `7b609b76592ed3625eec87966ce36bf8c7e4dd5ef35cb2324720d59b981e5218`。
- 核对 AutoUI 的全部新增测试时，发现原静态过滤漏了 `devtools` 的 Ctrl+Space、`line_edit_tests` 的命名 Space 和 `style_widgets` 的行内折行。在 AutoUI 准备开始之前停止本计划队列 `525644`，保留原日志。运行选择补入 runtime 的 `p122_` 测试，准备脚本 SHA256 `a665eb37d3b454401acea495898dfb7467382bc6f4293b4a14e966d2b8efe1f0`。11:38:41 发起补全队列 PID `497064`，确认语言退出后仍等待 PLAN-116 的 `ace-source ace-av ace-lowering ace-a2x ace-stdlib --prepare-only --debug-tools` 进程。11:42:15 在准备启动前停止本计划队列，待回修后按新候选重新绑定。队列日志 SHA256 `3fc7c3f046fac2708471f54ee68a731fd793fe772b3b13ae6475b2b1c87df727`。AutoUI 编译、发现及执行均未开始。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 24 | from: merge/T-05 | to: work/T-02 | status: executing | outcome: needs_fix（F-122-MERGE-02） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang 0bb2a8cc5 | next: work（保持惰性标量视图列表和受检记录列表路径，复验后 T-04 定点复核）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（T-02 包面属性投影回修） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang 0bb2a8cc594f8fdf7353def6140e7c5b272224d7 | code_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02 | blockers: 无 | next_responsible_role: review（T-04 定点复核）

| 回修项 | 实现不变量、原失败与对照 | 当前结果和余项 |
|---|---|---|
| F-122-MERGE-02 | `age-model-field` 的无类型初值由 `age-view-data-lit` 解析，类型化初值由 Pratt 表达式解析。`admit_typed_model_data` 对前者使用已有记录列表投影，纯标量列表在该投影返回空时沿已有惰性绑定。类型化裸列表的稀疏记录仍走一般表达式投影，只有非空对象行列表可提升为受检字段。复用原 118 的失败输入和原主线通过控制。 | 原 118 ColorPicker 字符串列表属性恢复，118 包面全模块及 981 冻结通过。114 属性值与递归记录、122 稀疏和嵌套记录、显式 `null` 与错误布尔负例、共享列表读、TS 接入、原 028 与 096 包入口均通过。测试及语法规范内容保留原口径。T-04 定点复核、T-05 完整统一门、T-07 与实际交付仍待办。 |

| 实际验证范围 | 结果 | Debug 准备 | 执行 | 证据 SHA256 |
|---|---|---|---|---|
| 回修前 `ace-core --test conformance plan118_package_surface::p118_child_property_binds_lazy_view_data_list` | 同样的 `source.syntax`，退出 101 | 复用 r20 已核哈希产物 | 0.11 秒，外层 0.614 秒 | `r25-lazy-view-pre-fix.log` `8c51dfbbfe2f04266236038d82bb7df0a9b05e60551829a97322a8d752eed50d` |
| 回修后 `ace-core` 的 4 条 `plan118_package_surface` 和包面指纹，`ace-av` 的 2 条 122 列表与 3 条 114 记录属性，`ace-a2x-ts` 的 3 条受检集合与 JSON | 13/13，皆为原用例精确选择 | 同一 Cargo `--offline --locked -j 2 --no-run` 外层 56.356 秒 | 依组逐例 0.099–0.282、0.130–0.841、0.354–0.871 秒，含产物校核的控制器 4.544 秒 | `r25-lazy-view-prepare.log` `1e9b54d3b8ac10cade2c1c8761cd8affc582c09119326788eded4dc734d6201`，`r25-lazy-view-lang-exact.log` `48b113755b8d4423f2a3e0a6036981a5a12d9741e978fc563b0a3cce5f2f6424` |
| 复用 T-04 的仓外输入，父 handler 加和及子属性同时消费同一无类型对象列表 | 得到子项 `x:2`、`y:3`、父状态 `5` | 初次缺 Windows 原生库搜索路径，调入同一 Cargo receipt 的 `linked_paths` 后 1.492 秒 | 0.179 秒 | `r25-lazy-view-shared-input-build-final.log` `82d26c68db664456671a2620f61624b6ed43cc686c401ec40914a5a99cd6bda6`，`r25-lazy-view-shared-input.log` `18940a068e1cab9d8e97437fc3fea242e85891b468b835f80dbf1de52bc5fcd1` |
| AutoUI `plan114_widget_packages` 原 096 Settings、原 028 双向 Tab、Vue 循环键及 `plan980_package_sfc` 循环分支、受检早退 | 5/5，逐例 `--exact --test-threads=1` | 当前两仓 Debug 构建外层 151.595 秒，复用同 provider 输入的显式 `--prep-only` 0.710 秒 | 2.741、7.382、0.329、0.292、0.086 秒，控制器 11.015 秒 | `r25-lazy-view-ui-prepare.log` `a167d3a6bebaee2717f95adb29c56e81af68adb7adfe12bf09cd944fbbccff77`，`r25-lazy-view-provider.log` `a3a165a00c937a8e5a4dc3dbf2fc11f3943f827a7a0355bfe2b5cc8f2b4232cb`，`r25-lazy-view-ui-exact.log` `9e4cdefd194a4ed4a779e7ebba814286a971a0c5ca2b67f0b0265d0d88ed039` |

本轮无新增正式用例，发现和清理未单独计时。未重跑完整桌面或浏览器录制。独立回归留合入阶段，包括 C/Python provider 的显式准备。两棵计划工作树已提交且干净，`git diff --check` 通过。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 25 | from: work/T-02 | to: review/T-04 | status: executing | outcome: pass（F-122-MERGE-02 回修验证） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang c43f70051 | next: review（T-04 定点复核）

2026-11-25 stage: review | review_scope: phase/T-04 | reviewer_identity/limitations: 独立上下文 av_phase_review 核实源码、原始日志和准备产物，主会话逐例重放及另选组合输入 | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（F-122-MERGE-02 已关闭） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | base_commit: auto-ui 98f16dae48347df5c24043f077d0876310d978ef / auto-lang 1665a741dc994274f95304ee954d689ad2d69b80 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 aee1db8d13c425b62d989da0d161ef86b99c28e515d8ae5d01d9fdad089eed01 / SD-02 9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec | acceptance_results: AC-01/02 及 AC-04 AV 阶段通过，AC-03 和 AC-04 双端终审归 T-07，AC-05 待交付 | pending_closeout_gates: T-05 的显式 C/Python provider 准备与固定回归、AutoUI 门、T-07、正式两仓合入及 W1/A2Vue 回执 | next: merge（T-05）

- 独立上下文核验了主线原 118 同输入通过、回修前在 `[` 处失败、回修后同一断言恢复，沿 `age-model-field` 核对两种 CST 初值以及产生诊断的入口。只改 `project.rs` 的数据投影。保留语法指纹、已有测试、两份规范与原 028/096 源，依赖钉版和工作树状态复核通过。复用 r25 的 13 条语言和 5 条 AutoUI 定向证据，5 个测试程序哈希核对一致。

| 实际复核范围 | Debug 准备 | 执行与结果 | 证据 SHA256 |
|---|---|---|---|
| 原 118 惰性列表、981 指纹、AV 122 受检记录属性、TS checked take，及原 096 Settings、原 028 Tab 往返、Vue 循环键 | r25 已核哈希的 Debug 产物与已准备 UI980，重放不编译 | 7/7，依次 0.193、0.041、0.368、0.208、2.633、7.606、0.363 秒，控制器 11.413 秒 | `r26-review-exact.log` `69f6ee974cad3ebfa12f9b1f7589d5ac8ef502234bc3247a001f3381be8e8efb` |
| 仓外同包组合，父标量列表与共享记录列表分别给两个子组件，父 handler 累加同一记录列表 | 2.492 秒，链接回修后的 Cargo 产物 | 0.556 秒、退出 0。标量属性读回两条颜色，父模型只登记记录列表与 `sum`，记录子视图读回 `x:2`、`y:3`，父状态 `5` | `r26-combined-property-check.rs` `7d9ebc7f18e3c780437a768a0d9f5601c9bc87cfd24c4d37e9124d92024acd25`，运行日志 `60dca0db59561f720b0a9cd17daf6cdc1fe390dec95fc81dbe171f510cb2bd6f` |
| 单标量属性的主线与回修版对照，`compile_age_package_with_scenario` → `evaluate_widget_property` | 主线 6.186 秒，候选 2.639 秒，仓外链接。主线库构建时为 `857f48768`，与 `1665a741` 在相关生产源、语法和构建配置无差额 | 主线 0.545 秒、候选 0.284 秒，均退出 0，均取得 `#111827FF` 与 `#8899AAFF` | `r26-scalar-property-control.rs` `3bbdd083cf890bf58b7870bb99df8917f91b355011c13f3ea688f6465c7bd7fd`，主线日志 `fabbf2ec815d07feb88d9fb47bed0c2874b53f8a2ad892efaa02ec6921597fff`，候选日志 `1cffff6a84e9f7b66793bc78e88acd1a767f8ec15a543a0af185bf83d4dfc134` |

早期组合探针有原始字符串定界错误。更正后快照视图对标量参数的直接 `view for` 产生空子节点，记录在 `r26-scalar-and-record-properties.log` `493e5d96891407800bda93f653ee8086b3911de4e4b5fb4dbeac0126052f6fb7`。单独的同输入对照证实主线与候选都是这一快照表现，且受检属性执行都得到完整颜色列表。另一次对照准备缺场景而无法执行 checked view，补齐场景后按上表取证。本轮探针覆盖包面编译、属性执行和快照范围。无新增正式用例，发现与清理未单计。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 26 | from: review/T-04 | to: merge/T-05 | status: executing | outcome: pass（F-122-MERGE-02 定点复核） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang c43f70051 | next: merge（绑定新候选，显式准备 provider 并恢复统一门）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（新候选 AutoUI 开始执行，语言串行排队） | candidate: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | phase_gate: running | delivery: pending | next: merge（取两仓实跑、归因与门禁终态）

- 重核两仓和附属依赖干净，固定语言组及配置沿用 r22，`r27-phase-gate/selection.log` SHA256 `fca993365ca609b751fa5875f74be040e2f2ceddade3ff1163fb99012879abb8`。语言控制器在归档准备后，依 `toolchains.json` 编译 ACE `ace-abi` 的 Debug `prepare-av-providers`，使用仓内 `parity1093_c` 源，校验 C/Python 描述与 DLL 的 SHA256 后，再用原 `--run-prepared` 执行。Python 用例按当前树 `experimental/ace/target/debug` 找产物。目录中产物尚待实际准备。
- 初始语言 PID `1012680` 从 12:01:56 等待计划 1054 的 `ace-aac-syntax`、`ace-aac-gen1` 及 Autoscape 测试。初始脚本 SHA256 `30cdfb84c0ce8b2f1ed94cea0d6f837a7233eb1c73786ab8e823e255d6c694ec`。AutoUI PID `1104872` 的识别表达式漏匹配了命令行的 Windows 反斜杠，因此先在两次空闲确认后于 12:03:44 开始准备。12:05:14 验证仍未进入准备后只停止本计划原语言队列，保留日志。先完成已启动 AutoUI，再由新语言 PID `1086792` 等待该 AutoUI PID 退出及机器再次空闲。新控制器 `r27-phase-gate/run-language-after-ui.ps1` SHA256 `7a72792aca3a62d9612fd514688280513ca840cd3296c303363d2578176f3625`。两仓无并行准备。
- AutoUI 脚本 SHA256 `094f56a4d31c877e3c0abeb8a0c943c5d7cba42ad8b21fde0c8263a38b2e5e10`。初次资源等待 83.638 秒，当前候选 Debug 窗口准备 27.455 秒，UI980 provider 0.958 秒，测试归档 251.859 秒，均退出 0。归档 SHA256 `62f8bb0b98dc40913e5e4487f545e86b3cd6892a4437d59af760804b5365199e`。日常和浏览器发现分别 10.545、4.778 秒，均退出 0，二次资源等待 29.523 秒；日常选中 524，原 ignore 3，浏览器显式选中 2。基于源码前后新增函数核对，31 条本计划新增 AutoUI 用例均在实跑选集中，包括原来漏选的三个 Iced 测试。`r27-phase-gate/ui-discovery-audit.json` SHA256 `28d695895faced5b6c029a049cf27451c019dcf254533a4f92e33b166fa990ab`。
- 首个 AutoUI 实跑于 12:09:10 启动，同一 Debug 归档以 `--test-threads 1` 执行日常编译器、runtime、tools、包与 SFC、096 VM 和 Vue route 测试。浏览器档等待日常完成。测试终态与清理待计。语言结果对照脚本按固定组与完整测试 ID 比对，保留原 gate 结果，r22 原件自对照识别 72 个持续失败且零变化，脚本 `r27-phase-gate/compare-language-results.py` SHA256 `40ea26528a90427777fa6823f6d3001b6f1fa6a6348db9afa8667747116ab055`。本轮未新增用例，也未实际合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 27 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（AutoUI 归档与发现完成，正在执行，语言顺位等候） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang c43f70051 | next: merge（监测 PID 1104872 和 1086792，核实两仓终态）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（AutoUI 有 8 条失败待基线归因，AutoLang 归档与 provider 已就绪） | candidate: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | phase_gate: running | delivery: pending | next: merge（完成语言回归和 AutoUI 同用例基线对照）

| AutoUI 配置 | 实跑结果 | 执行外层耗时 | 原始日志 SHA256 |
|---|---|---|---|
| `run-daily` | 513/521 通过，原 ignore 3，退出 100，零缺失终态 | 170.075 秒 | `56f968339fc12991adb67d35b9375f3698dc77f978814075cc3d0405241e23aa` |
| `run-browser` | Vue/Edge 实跑 2/2，退出 0 | 8.031 秒 | `a257bb10544fccd44d2dcaa41263534da536da24a18ac05c020386d70f6728a1` |

计划新增的 31 条 AutoUI 用例全部通过，逐例最长 7.761491 秒。准备与发现成本见上一轮。`r27-phase-gate/ui-results-audit.json` SHA256 `fc0329aecafa8ed465d8b9dcae84900c9019947d36fe1827fa03b1992cfa3742`，包含实跑身份、时间和原始失败诊断。本轮无新增正式用例，清理未开始。

| AutoUI 失败用例 | 失败位置或诊断 |
|---|---|
| `plan118_paint_linked_front_sfc_produces_checked_app` | 031 Paint 的无参 `cancelled` 到无参 `PickCancelled` 报 `source.age.child-event-payload`。候选新识别 `.Message` 形式，随后套用只收单个同型标量的校验。等待实跑基线确认。 |
| `real_u03_apps_load_through_desktop_bridge` | 015-notes `st_notes` 的 `[]Note` 报 `source.age.component-unsupported`。 |
| `desktop_package_button_delivers_the_authored_id_from_current_instance_state` | 包桥接测试读取空节点列表的第二项。 |
| `desktop_package_routes_typed_node_ids_to_the_selected_instance` | 包桥接快照返回空列表，期待两条状态文本。 |
| `p107_package_sfc_emits_quoted_accessibility_attributes` | `aria-pressed` 的布尔值进入 FStr，报 `source.fstr-arg`、`source.fstr-empty`。 |
| `p107_package_sfc_scopes_chart_css_and_binds_class_branches` | 报 `source.age.view-list`，与归档 PLAN-117 同名失败表现相符。 |
| `p125_package_sfc_widget_slots_keep_their_state_and_native_roles` | `collapsible` 的布尔 `open` 进入 FStr，报 `source.fstr-arg`、`source.fstr-empty`。 |
| `ace_project_uses_the_checked_package_for_the_original_photo_gallery` | 029 的 `collection_view` 报 `source.age.widget-context`，要求指定 handler 保存 token 和 width。 |

- AutoLang PID `1086792` 于 12:15:42 开始固定五组 Debug 归档，117.877 秒、退出 0。另编译仓内 `ace-abi` 的 `prepare-av-providers`，37.150 秒，4.080 秒完成 C/Python 的实际准备和校验。`r27-phase-gate/providers.json` SHA256 `af4506f12b91e176b7c73f8a43333dfb5442fa5fc03f1964bf6e59783be7e582`，逐项登记 `parity1093_c` 与 `py` 的描述和 DLL 哈希。控制器当前等候 `--run-prepared` 所需空闲窗口。
- AutoUI 基线对照 PID `570820` 于 12:15:36 排队。待本计划语言门退出且机器空闲，在两棵原工作树用基线 `98f16dae48347df5c24043f077d0876310d978ef` 和 `1665a741dc994274f95304ee954d689ad2d69b80` 重新只准备对应四个 Debug 测试产物，复用已校核的 UI980 provider，逐条精确执行上述八条原用例并保留终态。结束后校验并恢复两棵 `plan-122-dev` 工作树。控制器 `run-ui-baseline.ps1` SHA256 `d2b009074207fb8b89829018a3bd2b1105408fd189cf57565b2c3e7b65f27597`，逐例执行器 `run-ui-baseline-cases.py` SHA256 `5ef96810f2c322aec2f90e7ea985564175b698266998db951731bdbe58e52ad4`。截至本轮核对，基线构建尚未开始，两棵计划工作树干净且仍在候选提交。T-05 未通过，未实际合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 28 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（AutoUI 行为用例及浏览器通过，追踪八条失败基线与语言执行） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang c43f70051 | next: merge（监测 PID 1086792 和 570820 并核实实跑结果）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（AutoLang 固定组完成归因，AutoUI 等待基线对照） | candidate: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | phase_gate: running | delivery: pending | next: merge（核对八条 AutoUI 基线终态）

| AutoLang 固定组 | 通过 / 实跑 | 原 ignore | 发现 | 实跑 |
|---|---|---|---|---|
| `ace-syntax` | 162 / 162 | 0 | 2.486 秒 | 5.487 秒 |
| `ace-source` | 1,030 / 1,035 | 1 | 2.374 秒 | 13.998 秒 |
| `ace-av` | 1,728 / 1,779 | 0 | 4.784 秒 | 44.137 秒 |
| `ace-lowering` | 9 / 9 | 0 | 1.519 秒 | 1.576 秒 |
| `ace-a2x` | 395 / 395 | 4 | 9.902 秒 | 96.869 秒 |

- 五组共 3,324 / 3,380 通过，零缺失终态。`--prepare-only --debug-tools` 外层 117.877 秒、退出 0，五个归档逐组耗时 8.192、13.439、15.520、7.816、11.377 秒。provider 编译命令内计 37.149 秒，物化命令内计 4.021 秒，均退出 0。验证产物后等待空闲 246.836 秒，12:22:32 开始正式 `--run-prepared`，外层 184.981 秒、内层 183.294 秒，原退出 1。清理未单独计时。配置 SHA256 `a560d21924cbef243572962499fb7a0eff661b1614767a469118ec3009df8a5f`，准备和执行源状态均 `51b5d1bc0f1f42b65a3aa65805f0241b3dccbdff33ca73ac4abe93f6ec240c9c`。`r27-phase-gate/language-prepared/prepared.json` SHA256 `b911774f6245966b1677f460ba4080a6439e812b34dec48380c4721318bee6a2`，`language-run/results.json` `dad9a330a1a4cd1322c9f00e18770d790f699d4e37cb05b68090495007ac55b5`，`language-run.log` `889ff7ac24217403007c06ac6f59e44670197bdfbe076396b59f237e989a4376`。
- 比对 r22 的冻结结果，执行测试身份完全相同，16 条转绿，零新增失败。转绿的是原 118 惰性列表用例与 C/Python 产物准备后恢复的 15 条。其余 56 条的身份和诊断逐条一致，比较仅规整 Windows 测试线程 PID 和换行。`ace-source` 的 5 条 `text_record_source` 实际仍是 `verify.double-move`。`ace-av` 的 51 条在 PLAN-1133 归档冻结范围中按 15 个诊断组全部对上，其中此前具名的 5 条方法用例也在原始结果逐项出现。保留两组和总门原始 FAIL。机器对照 `r27-phase-gate/language-comparison.json` SHA256 `3d0258c55e6c135e1d135af1692618d9ca9fb721dc2628738e200d3d730fdd1b`。
- 由基线到当前源码改动取得 21 条语言新增测试的完整身份，与 `results.json` 中唯一终态全部匹配。语法 1 条 0.201 秒，AV 15 条 0.184–0.431 秒，A2X TS 5 条 0.342–0.696 秒，均通过。逐例记录 `r27-phase-gate/language-added-case-audit.json` SHA256 `eddcc5c93a41b31d061e1ac6c58eff8a215353675be95261578c28fc9e117862`。本轮无新增正式用例。
- 复核发现上一轮 AutoUI 基线执行器误按 Cargo ID 的 `#` 后缀提取包名，本地 ID `auto-ui-runtime#0.2.0` 的后缀只有版本。控制器仍在等候期间修正执行器，按 Cargo `manifest_path` 目录和 nextest 发现的目标名绑定测试程序，并校验所需四个程序齐备。用 r25 真实 Cargo 收据和 r27 发现结果证实两项同名集成目标定位正确。当前执行器 `run-ui-baseline-cases.py` SHA256 `e77a12db8a99b36ea428da71a8229337dd14a436ee327a5edcde3ad60f1afcc4`。同一控制器 PID `570820` 活跃，等其他测试释放空闲窗口，基线尚未构建。未实际合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 29 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（语言固定组零新增失败，AutoUI 基线仍在排队） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang c43f70051 | next: merge（继续核实 PID 570820 的构建、逐例基线与工作树恢复）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（修正基线控制器并恢复队列） | candidate: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | phase_gate: running | delivery: pending | next: merge（监测替代 PID 701216，读取 `ui-baseline-retry`）

- PID `570820` 等待 729.265 秒后将两树干净切至指定基线，PowerShell 把分离状态 `git branch --show-current` 的无输出转成空对象，与期望空字符串比较失败。执行和恢复共用同一检查，控制器退出 1，基线编译、测试均未开始。原 `r27-phase-gate/ui-baseline/phases.log` SHA256 `f31efd5ff13bb9271628df50e3e96beaf249f28f08c9d71ddf0a0110d57c7cab`，`git.log` `807a80d1750865cbe7437d1cefb5a46fa6d877910796be6bb5f4327a85515725`。
- 改用 `Out-String` 将空输出按空字符串比较，在两棵实际分离工作树上运行修正后的检查并验证两个候选分支引用仍在原提交。用 `git switch plan-122-dev` 恢复两树，再以同一检查校验提交和洁净状态。无源码修改。12:29:11 启动替代 PID `701216`，将第二次日志与结果写入 `r27-phase-gate/ui-baseline-retry`，已观察进程等待其他构建。修正控制器 SHA256 `32ac2d0106407e6f9ce22f39a8ae3944b5ef6eca2eb6e345adad7431980d3298`，显式接受输出目录的逐例执行器 SHA256 `97c43d26fd68c36bb3bd8afcdc60059ddc275917dc3083a9f666f8679f4a6677`。

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: needs_fix（F-122-MERGE-03） | candidate: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | baseline: auto-ui 98f16dae48347df5c24043f077d0876310d978ef / auto-lang 1665a741dc994274f95304ee954d689ad2d69b80 | phase_gate: fail（一个新增失败） | delivery: pending | next: work（T-02 定点回修）

| 同输入 AutoUI 基线对照 | 基线结果 | 候选归因 |
|---|---|---|
| `plan118_paint_linked_front_sfc_produces_checked_app` | PASS，19.326 秒 | 新增回归。候选 7.403 秒后报告无参取消事件的 `source.age.child-event-payload`。 |
| `real_u03_apps_load_through_desktop_bridge` | FAIL，0.661 秒 | 同一 `015-notes st_notes []Note` 诊断。 |
| `desktop_package_button_delivers_the_authored_id_from_current_instance_state` | FAIL，0.492 秒 | 同一空列表索引错误。 |
| `desktop_package_routes_typed_node_ids_to_the_selected_instance` | FAIL，0.191 秒 | 同一空列表断言。 |
| `p107_package_sfc_emits_quoted_accessibility_attributes` | FAIL，0.215 秒 | 同一布尔 FStr 诊断。 |
| `p107_package_sfc_scopes_chart_css_and_binds_class_branches` | FAIL，0.052 秒 | 同一 Chart `source.age.view-list`。 |
| `p125_package_sfc_widget_slots_keep_their_state_and_native_roles` | FAIL，0.063 秒 | 同一 `open` 布尔 FStr 诊断。 |
| `ace_project_uses_the_checked_package_for_the_original_photo_gallery` | FAIL，2.455 秒 | 同一 `collection_view::collection_view` 和 `source.age.widget-context` 诊断。 |

- PID `701216` 在基线准备时得到退出 101，其中 `rustc` 经 `sccache` 的进程退出 `0xc0000005`。准备 124.147 秒，无用例执行，控制器自动复原并校验两棵候选工作树。`r27-phase-gate/ui-baseline-retry/build.stderr.log` SHA256 `612098001764893dbe9c317e52277960988eee7ac8485605a99678e35b45d205`，`build.jsonl` `4168dec7f15fdb3d522778cecca2964e85c8e89f81cb5e9fd668549f00beee79`。
- PID `853972` 改用单作业直接调用同一 Debug `rustc`，第一次等空闲 4.264 秒，准备 296.953 秒、退出 0，第二次等空闲 37.633 秒。复用已准备 UI980 provider，以实际 Cargo 清单路径匹配测试程序，按原发现清单中的 cwd 逐项 `--exact --test-threads=1`。八条都得到唯一终态，逐例控制器外层 24.521 秒、退出 0，清理与逐例发现未分计。七条基线失败的 panic 正文逐条与候选一致。工作树退出分离状态并恢复两个原候选提交，复核均干净。`r27-phase-gate/ui-baseline-serial/comparison.json` SHA256 `85d9895b9557935084cf00c12cd46e7675ecbd70f99d6b0ee528bef0d2c0e68a`，`build.jsonl` `50848cd8ad8efffdc226247c36ffc64aa68463ac5a62154fa7758dba104ee2e8`，`runner.log` `eb94ef62fa197229b174ed84cacd629be3f73947b7568ac93b8a124c8ba82a1f`，`phases.log` `cfe7fc2277e8c44a32a92c97d6b8bb9831d2b2b6b6274ea2420934cb068c7e99`。运行控制器最终 SHA256 `57b407d0aea5b12e7d9760a71ef8a6f42c3471eee14d3b1a4790c2202fdc6cd7`。
- F-122-MERGE-03 的回修判据是原 031 的 `oncancelled: .PickCancelled` 可通过检查并保留无参路由。语言 `WidgetArgumentSite::bind_events` 新识别带声明的裸引用 `.Message`，随后用只接收一对同型标量的规则验证，导致 `() -> ()` 被拒。现有标量转发验证覆盖 `$event`、裸引用、类型错配和未知事件，未覆盖裸引用的两端无参。修复后要求原 031 的检查和取消路由、可观察的无参父 handler、原 028/096 的标量回调和现有显式 `$event` 的错误边界。沿已有包面事件链闭环，保留原输入，不改七条基线失败。前两条合入门发现均已有通过的定点复核，本轮诊断为单独的事件形态，下一阶段按新发现定点验证。
- 对照期间，PLAN-1128 落入 AutoUI `dbee6c19` 和 `74bb8d5f`，改动锁文件、runtime 依赖登记和 AutoScape 原生 Gallery。两棵候选与当时两仓主线 `dcc99aa0` / `035cffa52` 做 `git merge-tree --write-tree`，均退出 0，无冲突。AutoLang 基线差额属文档，AutoUI Gallery 的会话调用本计划改过的原生桥接模块，因此候选在最新主线重对齐后须复验新 Gallery 的宿主集成。当前精确对照仍用候选的原基面，实际合入尚未开始。本轮无产品代码改动和新增正式用例。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 30 | from: merge/T-05 | to: work/T-02 | status: executing | outcome: needs_fix（F-122-MERGE-03，031 无参事件转发） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui de86367e / auto-lang c43f70051 | next: work（定点回修、真实调用链验证、重新绑定候选）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（F-122-MERGE-03 定点回修） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | base_commit: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | code_commit: auto-ui 46bebc59f0f7ea2f83361446b244d2791edffda4 / auto-lang 27c4ea14c51a6fb1031c895adee737280e9ca6fb | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | task_ids: T-02 | blockers: 无 | next_responsible_role: review（T-04 定点复核）

- `WidgetArgumentSite::bind_events` 对检查通过的裸 `.ParentMessage` 和显式 `$event` 使用原有路由结构。裸引用接受两端无载荷或两端同型单标量，显式 `$event` 仍只接受同型单标量。SD-01 §9 同步这一边界，新 SHA256 `f67adb4203b56d3646e0c3a6947b718315d56d6cebf722c8fff429fd71042a03`。SD-02 仍为 `9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec`。
- 原 031 用现有正式包入口重跑，新增断言 `cancelled` 映射 `PickCancelled`，原显式 `PickCommitted` 与 SFC 完整性断言保留。新增 `p122_implicit_child_unit_event_reaches_the_parent` 直接走同一个包面，确认生成 Vue 路由、原生 `PackageClick` 派发 `PickCancelled`、父状态 `cancelled=true`。双向单侧载荷错配和无参 `$event` 三个反例均命中 `source.age.child-event-payload`。原声明事件、状态子组件对外事件、原 096 的 VM 顺序对照、原 028 双向 Tab 是受影响邻居。

| 用例 | Debug 结果 | 用例体 / 独立进程 |
|---|---|---|
| `plan118_paint_linked_front_sfc_produces_checked_app` | PASS，原 031 输入 | 19.69 / 20.171757 秒 |
| `p122_implicit_child_unit_event_reaches_the_parent` | PASS，新用例，含两个消费者和三个错误边界 | 0.16 / 0.548079 秒 |
| `declared_child_event_passes_the_authored_payload_to_its_parent` | PASS，裸标量和显式 `$event` 对照 | 0.40 / 0.471471 秒 |
| `stateful_child_transitions_compile_checked_outbound_events` | PASS，状态子组件对外通知 | 0.42 / 0.491336 秒 |
| `p122_original_settings_local_palette_matches_vm_order_and_defaults` | PASS，原 096 对照 | 2.15 / 2.219056 秒 |
| `p122_launcher_tab_round_trip_keeps_query_and_editor_focus` | PASS，原 028 双向 Tab、查询保留和焦点 | 9.94 / 10.013540 秒，进程时间含启动和测试框架开销 |

- 机器首等 243.664 秒，单作业直接 `rustc` 以 `cargo test --offline --locked -p auto-ui-runtime --features ace-bridge --lib --test plan114_widget_packages --no-run` 准备 Debug 613.211 秒、退出 0。二次等空闲 4.294 秒。引导使用已校验的 UI980 provider，逐项 `--exact --test-threads=1`。6/6、零跳过、外层 34.246 秒、退出 0。发现与清理未分计。`r31-unit-event/candidate` 中 `source-inputs.json` SHA256 `6cb9d161db52a32eb21899e2d4e4bc55fcceb2c9b84500cddd1492d235fc0059`，`provider-inputs.json` `b7efa7c429b6b8a8605fab8faf85d4aebddc5153bea577535e6c25ac616c1329`，`build.jsonl` `2c85faeb8f99dc0c8a76fc43d57ed66504ea7f8a65af57d1d8823b70f2d37a88`，`results.json` `1161e4889164e3e7bd759a097f442207558efe7ac0976da96f61a4db98dda659`，`run.log` `14a0e1afbd35b23b91c1781491117fdec67a525df9d2b9820d047f9e451f8523`。两棵实施树均已提交且干净，`git diff --check` 通过。未重拍完整 Windows 桌面或重跑 Launcher 浏览器，未开始最新基面对齐、冻结门或两仓主线合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 31 | from: work/T-02 | to: review/T-04 | status: executing | outcome: pass（F-122-MERGE-03，六条定点通过） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 46bebc59 / auto-lang 27c4ea14c | next: review（独立定点复核）

2026-11-25 stage: review | review_scope: phase/T-04 | reviewer_identity/limitations: 独立上下文 av_phase_review 复核源、原始证据和拟沉淀规范，主会话重新校核工作树及产物身份 | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（F-122-MERGE-03 已关闭） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui 46bebc59f0f7ea2f83361446b244d2791edffda4 / auto-lang 27c4ea14c51a6fb1031c895adee737280e9ca6fb | base_commit: auto-ui 98f16dae48347df5c24043f077d0876310d978ef / auto-lang 1665a741dc994274f95304ee954d689ad2d69b80 | repair_base: auto-ui de86367e5367f269bc66fa562259fe9d5c717da1 / auto-lang c43f700512f26ea768c378bc992834ac2eb9c0e7 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 f67adb4203b56d3646e0c3a6947b718315d56d6cebf722c8fff429fd71042a03 / SD-02 9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec | acceptance_results: AC-01/02 和 AC-04 AV 阶段定点通过，AC-03 及 AC-04 双端终审待 T-07，AC-05 待交付 | pending_closeout_gates: 最新基面对齐、T-05 两仓门与新 Gallery 宿主集成、T-07、实际两仓合入、W1/A2Vue 回执及 T-08 | next: merge（T-05）

- 独立复核串起基线原 031 通过、修前拒绝与修后通过的三段同输入证据。2026-11-25 的 031 配置、ColorPicker 和原 028/096 源均未随本次修复变动。`bind_events` 仅对已声明的裸引用增加 `() -> ()`，保留同型标量、显式 `$event`、目标与重复绑定检查。AV 导出的事件映射进入 `PackageFrame::route`，新用例实际点击并读到父 handler 的 `cancelled=true`。Vue 生成端保留 `site.events`，消费端按声明校验空实参数组后派发。状态子组件的通知队列允许无载荷记录。本轮 Vue 验证限于生成及实际消费者代码核查，浏览器与完整 Windows 窗口未重跑。
- 核验三负控、原 031、标量子事件、状态通知、原 096 与原 028 共六项的源、记录、两个 Debug 程序和 UI980 产物哈希。缺失或过期 provider 由当前测试入口报准备失败。复用上一轮六条实跑，新增用例体 0.16 秒、进程 0.548079 秒，028 Tab 用例体 9.94 秒、进程 10.013540 秒，保留两种计时。复核实跑、构建和发现均未另启动，无新增用例。主会话的精确重复队列 PID `715164` 在等待 PLAN-1136 / PLAN-1054 时，经核无子进程、无执行起点后终止，避免重复占用已由独立上下文核准的同一组产物。队列记录 `r32-review/phases.log` SHA256 `104adf48566ba45708b071e678e1001862d7e11034cfa6628511d7b1fe9bbfff`。两仓与附属依赖干净，`git diff --check` 通过。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 32 | from: review/T-04 | to: merge/T-05 | status: executing | outcome: pass（F-122-MERGE-03 独立定点复核） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 46bebc59 / auto-lang 27c4ea14c | next: merge（对齐最新主线，重新绑定统一门及 Gallery 宿主集成验证）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（两仓与最新主线对齐，统一门开始准备） | reviewed: auto-ui 46bebc59f0f7ea2f83361446b244d2791edffda4 / auto-lang 27c4ea14c51a6fb1031c895adee737280e9ca6fb | candidate: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | upstream: auto-ui c98fb971450f0dd5d20a0fc5ec72158906e25721 / auto-lang f4b9739206d65f8c71fa7224802bbbf81dfcb599 | phase_gate: running | delivery: pending | next: merge（收取 AutoUI、AutoLang 终态）

- 两仓 `merge-tree` 与计划工作树 rebase 均无冲突。AutoUI 30 个补丁与 AutoLang 26 个补丁的 `git range-diff` 每条均 `=`，无漏项。`r33-phase-gate/auto-ui-range-diff.log` SHA256 `180bc4d0e8b01a52e3d8d1ddbc15329d2b3a411d809c3bcb72b0628604846740`，`auto-lang-range-diff.log` `bd4e89124e582f041d5f67e33f76c8dbe56cb7e64701c2ba2fada8150d5ef4dd`，`rebase-mapping.json` `2e6b3260487bfc9c488b53ddeb158a87143804871f0e2d720b445c0e707da183`。两候选与两附属依赖干净。SD-01 `f67adb4203b56d3646e0c3a6947b718315d56d6cebf722c8fff429fd71042a03`、SD-02 `9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec` 与独立复核时一致。
- 嵌入 PLAN-1128 后，AutoUI 保留原日常和真浏览器运行选择，并加入 `autoscape_native_gallery`、`ase_native_todo`、`ase_m0_sessions`、`autoscape_shell_navigation` 四个实际消费原生桥接的目标。窗口专档 `p1023_window_e2e_sessions_with_os_resize_focus` 与 `p1118_window_e2e_navigation_normal_and_narrow` 显式排除，避免计入默认条件提前返回。由最新基面与候选源码重取新增用例，32 条与 r27 的 31 条加 r31 的取消事件用例一致。`r33-phase-gate/ui-discovery-audit.json` SHA256 `d3f25ccd27a39d97069b51a1f09b9d3cfec0065c7971ced352abf349b0e6dbb8`。本轮无新增正式用例。
- 13:11:37 由单一协调器 PID `842056` 先启动 AutoUI 控制器 `849412`，AutoUI 进程退出后才启动 AutoLang，避免等待脚本互相识别和交错。观测外部 `cargo t ace-syntax ace-source` 等任务，首等 33.620 秒。当前候选 Debug `ace_node_desktop_window` 167.681 秒、UI980 `--prep-only` 0.946 秒，均退出 0，到达 AutoUI 归档构建。provider stamp SHA256 `90d55c62ee007c7ac8cd3f5222475b111cafd61d4badfc587c430e6c3594718c`，DLL `f493ad41c419c3448c3d9b388eacb21082b00616e075d1e7530480485c695ea9`。AutoUI 使用两作业直接 `rustc` 准备，AutoLang 沿用固定 `ace-syntax ace-source ace-av ace-lowering ace-a2x` Debug 归档、C/Python provider 核验及专用 `--run-prepared`。发现、实跑、清理尚未开始，无主线产品合入。
- `r33-phase-gate/run-phase-gate.ps1` SHA256 `8a57f31a64cbf88faa9da6fe55629f5aa0f09b06bca43857bc5c8e516c29b00a`，`run-ui-gate.ps1` `50d368f5beb07e811cd32937b212c7772faeaa1c1d08a8b57d14d13030fa9cfd`，`run-language-gate.ps1` `c032b731565103ab466566e7b6c5242676faaaa0f99443e43f77ba36b2cb0b04`。阶段日志 `sequence.log`、`ui-gate-final/phases.log`，语言随后写 `occupancy-after-ui.log`。分别核对原失败身份与诊断、32 条 AutoUI 新增用例和两条 Vue 实跑的终态。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 33 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（最新基面对齐和 AutoUI provider 准备已完成） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: merge（持续跟进协调器 842056 与 AutoUI 849412）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（AutoUI 归档与发现完成，等待实跑） | candidate: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | phase_gate: running | delivery: pending | next: merge（跟进原协调器 PID 842056）

- 同一 AutoUI 控制器 `849412` 的 Debug 归档退出 0、外层 462.753 秒，Cargo 输出编译 7m23s、归档 8.13 秒。13 个程序含 2 个非测试程序，归档 231 个文件。`r33-phase-gate/ui-gate-final/tests.tar.zst` SHA256 `4737dcdbc162e375237e4ae85a2583e3c1ab34a4007a56841b9b0b34971f2630`。
- `discover-daily` 18.187 秒、`discover-browser` 11.102 秒，均退出 0。日常选 558 条，原 ignore 3，预期实跑 555；浏览器选 2 条。32 条本计划新增用例各唯一入选，两个独立窗口专档都不在日常选集。Gallery 邻接选集 `autoscape_native_gallery` 4 条、`ase_native_todo` 1 条、`ase_m0_sessions` 8 条、`autoscape_shell_navigation` 20 条。`r33-phase-gate/ui-discovery-observed.json` SHA256 `da7d40ba5523c9f919922f32584916af7e412234aaf96bd7a86969394d0e115a`，记录逐档、逐目标和发现原件哈希。
- `r33-phase-gate/audit-ui-candidate.py` SHA256 `df688c84c8f7d910935213d90796903724fba09c8a8f3b51a34933dfdef34356`，以原八例同输入对照复核七条历史失败的完整 panic 正文及 031 终态，逐例统计新增用例时间、邻接目标和真浏览器终态。已校验 panic 正文读取控制，待两个档真正结束再运行此审计。
- 13:26 核实协调器 `842056`、AutoUI `849412` 均活跃，AutoUI 自 13:23:13 等机器释放执行窗口，实际等候含 PLAN-077 AutoScape 构建、AAC 准备及其他 nextest。未启动 AutoUI 测试，AutoLang 保持顺位。执行和清理未计，本轮无新增正式用例或产品合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 34 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（两档发现完成并核对 32 条新增及 Gallery 选集） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: merge（按原进程核对 AutoUI 与 AutoLang 终态）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（AutoUI 无新增断言失败，一条新增用例超时限，AutoLang 接续） | candidate: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | phase_gate: running | delivery: pending | next: merge（语言固定组终态和 Launcher 计时归因）

- AutoUI 等待日常执行窗口 489.102 秒，13:31:22 起从同一 Debug 归档实跑。日常 548/555，原 ignore 3，外层 231.681 秒、退出 100。真浏览器 2/2，外层 12.594 秒、退出 0。无缺失终态。七条日常失败身份、panic 正文逐条与原同输入基线一致，零新增断言失败。原 031 通过，单例 13.0781822 秒；新无参事件用例 0.2450807 秒。原日志 `r33-phase-gate/ui-gate-final/run-daily.stdout.log` SHA256 `7ae046b37bf4b3512714fce94f4b4788c8d4acb6cd2056e38d3bfa11d4997244`，`run-browser.stdout.log` `d56dc78c8a9d728874b91742e9e0c0c357802e202b86254282f9f779c4c04750`，逐例核验 `ui-results-audit.json` `f25fcabef93d072104403022987cdeec5a34c32ca5beb03bcb75b0d385c83175`。清理未分计，准备与发现见 r33/r34。
- 四个邻接目标全通过。`autoscape_native_gallery` 4/4、各例执行时间合计 7.453 秒，`ase_native_todo` 1/1、8.256 秒，`ase_m0_sessions` 8/8、3.397 秒，`autoscape_shell_navigation` 20/20、9.537 秒。两个条件窗口专档按上轮口径排除。
- 计划的 32 条 AutoUI 新增用例断言全过，31 条合计满足逐例时限。`plan114_widget_packages::p122_launcher_escape_clears_query_then_closes_the_new_mount` 有效终态 10.3067699 秒，高于 10.000 秒。原 028 同样输入在 r27 该例 7.0301104 秒，三个同用 `LauncherKeyboard::open()` 的邻居由 7.7614909、6.7253661、7.4079445 秒升至 9.8308213、9.7612929、9.9303641 秒。原 028、096 与组件包树在两候选间无差额。仍需定位原工程 prep、受检包编译、初挂载、输入编辑、双次 Escape 及关闭各自成本。原超时数据留在门禁，复放用于归因。队列 `333328` 等协调器 `842056` 退出及机器空闲，用两份已核 SHA256 的原 Debug 归档和同 UI980 provider 依次重放这四个原始用例。`compare-launcher-cost.ps1` SHA256 `ab7c59619ea5cb5d3ef176f8bf80ea3336d0670cac4885ccabfc66ca2d6db51a`。本轮新增正式用例为零。
- 13:35:27 AutoUI 退出，协调器顺序启动现有语言控制器 `296416`。核实活跃且在等待其他 Cargo/AAC 准备，语言准备尚未开始。当前三进程 `842056`、`296416`、`333328` 活跃，AutoUI 无在跑子门。
- 对原三份 Iced 窗口和三份浏览器原件重核版本与实际终态。原 Palette 1,054 帧、Thumb 440 帧、Settings 240 帧均无错误，浏览器 Launcher、Settings、布局三份回放均通过。`r33-phase-gate/handoff-prior-evidence-audit.json` SHA256 `2e99336be0dc94292c15a858b16f24af9d87994afe240f602b476fccbb3cdb24`。为规范 §14 W1 和 §15 A2Vue 各准备接收草稿，`canonical-receipt-draft.patch` SHA256 `652b515fa74dfd9cc226eece6a922c347908b5f27cc9fcfcd1c70339e894c984`，对当前候选 `git apply --check` 通过。草稿仍在仓外，T-07 独立核验与实际两仓落主后签发。两仓产品尚未合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 35 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（AutoUI/Gallery/浏览器终态，Launcher 计时诊断已排队） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: merge（顺序跟进 AutoLang 296416 和计时对照 333328）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（AutoLang Debug 归档完成，Launcher 分段探针就绪） | candidate: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | phase_gate: running | delivery: pending | next: merge（语言 provider、实跑和双归档计时对照）

- PID `296416` 等空闲 453.102 秒，实际繁忙含 PLAN-1136 的 `case-av-language-parity` 等正准备 `ace-a2x-worker`。13:43:01 在已核空闲窗口开始五组 `--prepare-only --debug-tools`，112.201 秒、退出 0。各归档内部 6.113、7.954、24.314、5.019、12.583 秒，均退出 0。`r33-phase-gate/language-prepared/prepared.json` SHA256 `2cc79dc4404d539419305cbe4c66f65809351b5c853351372d5a85ed5920641f`，源状态 `df2509ffeaf8b83876833457502754e2a6e8d29bdbcb00f65e3b1e93a7830eb7`。控制器等待 provider 与正式实跑，计时对照 PID `333328` 继续等待协调器实际退出。
- 按 `LauncherKeyboard::open` 与原生包装载运行链核对计时边界。四个慢用例都读取同一原入口和资源，经组件预处理、`PackageStateEngine::new_with_root` 普通编译，以及 `LivePackage::prepare` 的 runtime 编译。Escape 用例之后仍须核查首次关闭清词及挂载、12 行恢复和第二次关闭。准备仓外临时探针，在原 fixture 和宿主入口记录源准备、普通/实时编译、首轮挂载和准备、编辑、双次 Escape、重挂、最终清理。`r33-phase-gate/launcher-timing-probe.patch` SHA256 `466270026532ac9d26ab6528bd3933ac1c5f39ff88aaf624078c6d009e6ac405`，生成与检查脚本 SHA256 `309bfd194392a4bbf957cc826f329a10fb50197e27e67a52f7bcfa4ad00a4146`，在当前候选 `git apply --check` 通过。探针待两份冻结归档对照后按实测触面使用。当前没有应用到工作树，未改变测试范围或性能判据。
- 本轮没有新正式用例或执行终态，provider、发现、执行与清理仍须据实记录。两仓仍冻结且尚未合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 36 | from: merge/T-05 | to: merge/T-05 | status: executing | outcome: partial（语言归档完成，Launcher 分段探针生成并校验） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: merge（核实 842056、296416、333328 的原任务终态）

2026-11-25 stage: merge | release_scope: phase/T-05 | plan_id: PLAN-122 | plan_revision: r2 | outcome: needs_fix（F-122-MERGE-04，Launcher 新用例时限） | candidate: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | phase_gate: fail（用例时限） | delivery: pending | next: work（T-03 原输入精确诊断与计时回修）

| AutoLang 固定组 | 通过 / 实跑 | 原 ignore | 发现 | 实跑 |
|---|---|---|---|---|
| `ace-syntax` | 162 / 162 | 0 | 2.466 秒 | 4.821 秒 |
| `ace-source` | 1,030 / 1,035 | 1 | 2.536 秒 | 24.411 秒 |
| `ace-av` | 1,728 / 1,779 | 0 | 5.132 秒 | 51.719 秒 |
| `ace-lowering` | 9 / 9 | 0 | 1.666 秒 | 1.851 秒 |
| `ace-a2x` | 395 / 395 | 4 | 11.352 秒 | 113.822 秒 |

- AutoLang provider 前等 16.791 秒，Debug `prepare-av-providers` 构建 11.409 秒，物化 1.125 秒，均退出 0。`providers.json` SHA256 `5a8eb979fca68f6c6a05595d3e1f8e5d8391ce69afbb44ec8bd76d0986da8f34`，C/Python 两组描述及 DLL 均重核当前哈希。再等空闲 4.322 秒，以同一 Debug `--run-prepared` 执行，外层 221.497 秒、内层 220.012 秒，退出 1。准备与执行源状态均 `df2509ffeaf8b83876833457502754e2a6e8d29bdbcb00f65e3b1e93a7830eb7`。总 3,324/3,380，56 条原失败逐项同 r27，身份无缺失、无新增、诊断正文不变。21 条计划新增全部通过，语法 0.211290 秒、AV 0.070941–0.369861 秒、A2X TS 0.468513–0.568037 秒。`r33-phase-gate/language-run/results.json` SHA256 `abbd1c7e3606841ceeb90db47df999189ac530a4a3de965e869283c55c1a44db`，`language-comparison.json` `fded4e52c4fdb983200dbb4aabe2f69148c32d84b083e73c90452586b288a195`，`language-added-case-audit.json` `f5b205b4c986763a6e12fc3ba5fe2081282716cb4fcdaa967cd3d44a39df12bc`，`language-run.log` `af67e5c5e7f3f44b0908646ae04b66373ac9f10aa3ff1b54865ecf4e0db85fc1`。清理未分计。

| 原 028 同输入对照 | r27 统一门 | r27 单独复放 | r33 统一门 | r33 单独复放 |
|---|---|---|---|---|
| `p122_launcher_escape_clears_query_then_closes_the_new_mount` | 7.0301104 秒 | 7.2188086 秒 | 10.3067699 秒 | 8.2907769 秒 |
| `p122_launcher_rejection_restores_the_editor_without_launching` | 7.7614909 秒 | 6.9848061 秒 | 9.8308213 秒 | 7.3691759 秒 |
| `p122_launcher_tab_enters_grid_and_focuses_navigation` | 6.7253661 秒 | 7.0959248 秒 | 9.7612929 秒 | 6.9735086 秒 |
| `p122_launcher_tab_round_trip_keeps_query_and_editor_focus` | 7.4079445 秒 | 7.0350512 秒 | 9.9303641 秒 | 7.3381776 秒 |

- PID `333328` 在原协调器结束后确认空闲，等候合计 689.655 秒。按 `cargo-nextest nextest run --archive-file … --workspace-remap … --test-threads 1 -E` 仅选择上述四条，两份冻结 Debug 归档、原工程文件守恒、共用 r33 UI980 producer。两次均 4/4、退出 0，外层 32.823／36.681 秒，未重编，发现及清理未分计。`launcher-cost-replay/previous.stdout.log` SHA256 `01ca26a3b4ce6ea687455198e5379d9880d12423385a5d73d077bc7e6208f94c`，`current.stdout.log` `49a8ea4349106d5e23de296d56afe9bdce4b11f4510cfd88b34a54cf72bd62c6`，`phases.log` `1572f32d40650b5ed56fea5d16ea53da110ca9897cb254cc321a8d20a11338ba`。所有运行均保留实际记录。复放说明隔离运行有余量，尚无证据把原超限归为外部负载。
- F-122-MERGE-04 的最小闭环是 `crates/auto-ui-runtime/tests/plan114_widget_packages.rs` 中上述 Escape 用例，保持原 028 项目、原 Iced 键盘入口、首次 Escape 清词且可见、等待 12 行和新实例、第二次 Escape 清除可见状态与实例的同一断言。以已核仓外 `launcher-timing-probe.patch` 分离原源准备、两次包编译、挂载、重挂和关闭成本。按实测修复触面，优先复验这一例及三个共用装载路径的对照，从测试入口到清理保留每次实际墙钟。时间门未通过，稳定的语言与 AutoUI 行为结果可在相关源、配置和输入未变时复用。三进程已经退出，两棵分支干净，无产品代码主线合入，本轮无新增正式用例。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 37 | from: merge/T-05 | to: work/T-03 | status: executing | outcome: needs_fix（F-122-MERGE-04，原 Launcher Escape 计时） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: work（测量并降低原用例成本，保持行为断言）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（F-122-MERGE-04 分段定位完成，核冻结程序用例体时钟） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | code_commit: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | task_ids: T-03 | next_responsible_role: work（原程序定点计时终态）

| 原 Escape 用例分段 | 第一轮 | 第二轮 |
|---|---|---|
| 工程源准备 | 0.019410 秒 | 0.019193 秒 |
| 普通受检包编译 | 1.687921 秒 | 1.759831 秒 |
| 实时包准备合计 | 6.459620 秒 | 4.177440 秒，其中 AGE 编译 2.360255 秒、AV 准备 1.753175 秒 |
| 工程准备至包加载累计 | 8.994587 秒 | 6.786028 秒 |
| 累计至初始 12 行就绪 | 9.314690 秒 | 7.101235 秒 |
| 首次 Escape 后至恢复 12 行 | 0.154926 秒 | 0.154765 秒 |
| 整体用例体至关闭完毕 | 9.791631 秒 | 7.477210 秒 |
| 独立进程墙钟 | 10.247 秒 | 7.557 秒 |

- 两份探针均在原 028 和同 Iced 模拟器入口执行原 `--exact --test-threads=1 --nocapture`，1/1、退出 0，输入及断言一致。第一轮初等 146.210 秒、Debug 单目标准备 102.065 秒、执行前等 4.344 秒。第二轮初等 16.921 秒、准备 88.348 秒、执行前等 79.199 秒。编译后各自再次确认空闲再执行，测试发现与清理未分计。原始日志 `r38-launcher-cost/probe.log` SHA256 `14ee310bd00ee6d145684e3c84a90fbae86e3043027d3a1a0bceccdb02907cc1`，`r38-launcher-cost-deep/probe.log` `237ea69e2c97f6f93d3eed1f704f82b12bd9d27811d87add9db90a515129eeb3`。对应 `phases.log` `80ec7e1ef309defee9b2dac8da0aef0a45423c0885c7ed8b4244ddad3d5e2f07`／`bb0a886c62164a44696859c6340b607239e1fc70d5492bac42f028e6dd822632`。
- 在两个观测中主要波动集中在实时包准备。第一次进程超过 10 秒，入口至关闭的本体低于 10 秒，实证两种时钟会以不同口径跨过边界。r33 的 nextest `exec_time` 超限样本仍保留，尚未有该次内部时钟。按用户计时规则核验同一冻结产物上四条原测试从入口至清理的墙钟，并把进程墙钟单独保留。根据实际计时判定是否需要降低实现成本，避免依据单次进程数据改写原断言。
- 完整临时探针补丁留仓外 `r38-launcher-cost-deep/probe-applied.patch` SHA256 `71407c04ec725f322f8a47a569e3cba4dd408b66730e30c29925ba3a3b74cbba`。已按三份修改文件哈希核对后逐个撤回，未触及其他文件，补丁复查可应用。两棵分支均干净，提交不变，无新正式用例。从 r33 校验过的归档提取原 `plan114_widget_packages-27444befde36f045.exe`，SHA256 `9dd5d3df12f1b01e87157b39664624a9b8b64714863d9bb2345ea7342eb48810`。原产物计时控制器 PID `1157352` 活跃，等共享机上其他 `cargo` 和固定组准备释放窗口。`r38-launcher-cost/frozen-archive/run-body-replay.ps1` SHA256 `baf510185f2b7fd4f6148ae595a939c592d648dfd90c755c1fdd48563fb9deb1`。未开始实际复放，未合入。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 38 | from: work/T-03 | to: work/T-03 | status: executing | outcome: partial（双探针定位装载成本，排队同一冻结程序的用例体回放） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: work（跟进 PID 1157352，判定真正计时门）

2026-11-25 stage: work | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（F-122-MERGE-04 已补齐用例入口计时） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | code_commit: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | task_ids: T-03 | next_responsible_role: review（计时证据定点复核）

| 原归档、原输入 Debug `plan114_widget_packages --exact --test-threads=1 --nocapture` | Libtest 单例用例时钟 | 独立进程墙钟 |
|---|---|---|
| `p122_launcher_escape_clears_query_then_closes_the_new_mount` | 6.81 秒 | 7.209455 秒 |
| `p122_launcher_rejection_restores_the_editor_without_launching` | 6.73 秒 | 6.805575 秒 |
| `p122_launcher_tab_enters_grid_and_focuses_navigation` | 6.71 秒 | 6.790669 秒 |
| `p122_launcher_tab_round_trip_keeps_query_and_editor_focus` | 6.78 秒 | 6.852791 秒 |

- 原 PID `1157352` 等待 381.460 秒后同一进程结束，退出 0。四项各独立进程，4/4、零跳过，实际进程墙钟合计 27.658489 秒。本轮复用 r33 已校验归档的原程序，SHA256 `9dd5d3df12f1b01e87157b39664624a9b8b64714863d9bb2345ea7342eb48810`，未编译。用例内原工程准备、受检包编译、挂载、事件与清理均在计时范围。发现和清理未分计，新增正式用例为零。`r38-launcher-cost/frozen-archive/body-results.json` SHA256 `ff2e74c9858046debcc10bc2546ae3d3f3afd1a47da8b7845e7cf1fa01ce8e77`，`phases.log` `9874b9793e32fa7ef95ec41a7e88cd84b406c7d8dc1cb949939d7e6b3c8f8a00`。Escape 原件 SHA256 `758fb6123ea0418908769c29eeef3b00c040230da5149792d9148cb4775592e5`，三个邻居原件依表序为 `c9f76bb4bea34c394f0768581248ce9f1fceb1a4fe909fb137ecd26041975f66`、`ae8ba7c770e986422c1afd223b9c949e5cf32f120f81c4c8ee6756703b37f675`、`5c17e0f60d7f18e112fbea74b99c8fa1d67f20e88072ed2418babddc9cd54472`。
- 固定规则从测试入口计至清理结束。实际 Nextest 0.9.138 `fc97e97bb` 在启动测试子进程前开表，退出后取值，`libtest-json-plus` 的 `exec_time` 取此表。本机 `rustc` `88d9e12ae` 的 `library/test/src/console.rs` 单例 `finished in` 计时包住 `run_tests`，包含原例的 `Drop` 清理。保留 r33 的 10.3067699 秒进程样本，原次用例入口至清理的耗时未记录。r38 已用分段探针看见 9.791631 秒用例体对应 10.247 秒进程，此轮直接以同一未插桩归档补齐适用的计时。 [Nextest 执行计时](https://github.com/nextest-rs/nextest/blob/fc97e97bbe0a3927482a694247da00c099f4269e/nextest-runner/src/runner/executor.rs#L653-L675) [Nextest JSON 计时字段](https://github.com/nextest-rs/nextest/blob/fc97e97bbe0a3927482a694247da00c099f4269e/nextest-runner/src/reporter/structured/libtest.rs#L370-L384)
- 全部原断言、源及测试产物保留。两棵工作树与 `auto-web`/`auto-down` 钉版干净且不变。统一门原成果继续绑定 r33 候选。用例时限修正依据为实际时钟证据，未改产品或用例。下一阶段独立核以上诊断和重放，T-07 与实际合入仍待办。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 39 | from: work/T-03 | to: review/T-04 | status: executing | outcome: pass（同冻结程序计时控制 4/4） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: review（独立核验 F-122-MERGE-04 计时范围与收据）

2026-11-25 stage: review | review_scope: phase/T-04 | plan_id: PLAN-122 | plan_revision: r2 | outcome: partial（原归档与用例体数据重新校验，独立结论进行中） | reviewed_commit: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | next: review（跟进既有独立复核上下文 av_phase_review）

- 主会话直接从 r33 原 `tests.tar.zst` 流读 `plan114_widget_packages-27444befde36f045.exe`，所得 SHA256 `9dd5d3df12f1b01e87157b39664624a9b8b64714863d9bb2345ea7342eb48810` 与冻结复放程序逐字节一致。发现收据唯一指向该归档成员。逐项重读四条原始单例日志与结束码，匹配 6.81、6.73、6.71、6.78 秒。重核 32 条计划用例实跑全部通过，唯一超过 10 秒的进程记录仍为原 Escape 的 10.3067699 秒。仓外 `r38-launcher-cost/independent-archive-audit.json` SHA256 `968407203a81135948fbadbdfdf3ec7f4861d9b7e394325305a4230792ac7f80`。
- 确认当前候选与两份 Spec 哈希未变，两棵计划工作树干净。复核重读本机 Rust `libtest` 的 `run_tests` 计时，及当前 Nextest 源中先为子进程外层开表、再执行和发射 `exec_time` 的实际入口。此轮无重新构建、发现或运行产品用例，无新增用例或源码改动。既有独立上下文仍在核验，T-05、T-07 和正式合入保留待办。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 40 | from: review/T-04 | to: review/T-04 | status: executing | outcome: partial（原归档直接核哈希与四例原件检查通过，待独立结论） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: review（继续同一独立复核）

2026-11-25 stage: review | review_scope: phase/T-04 | reviewer_identity/limitations: 独立上下文 av_phase_review 只读复核冻结提交、探针与四份原始复放 | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（F-122-MERGE-04 关闭） | reviewed_commit: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | base_commit: auto-ui c98fb971450f0dd5d20a0fc5ec72158906e25721 / auto-lang f4b9739206d65f8c71fa7224802bbbf81dfcb599 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 f67adb4203b56d3646e0c3a6947b718315d56d6cebf722c8fff429fd71042a03 / SD-02 9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec | acceptance_results: AC-01/02 及 AC-04 AV 阶段定点通过 | next: merge（T-05 候选门）

- 独立复核确认 Nextest 原样本 10.3067699 秒及该次用例本体耗时的取证缺口保留。r38 保留原断言和清理的探针测得一次 9.791631 秒用例体／10.247 秒进程，对应两种计时范围。冻结归档同程序原用例 4/4，入口至清理分别为 6.81、6.73、6.71、6.78 秒。四份原日志与逐项哈希、归档成员身份、两次 Escape 和清理断言均核实。本轮复核无新测试、编译或执行。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 41 | from: review/T-04 | to: merge/T-05 | status: executing | outcome: pass（计时定点复核） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: merge（汇总冻结候选门）

2026-11-25 stage: merge | merge_scope: phase/T-05-candidate | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（受影响回归门，送 T-07） | candidate: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | acceptance_results: AC-05 待实际合入及 W1 回执 | next: review（T-07）

- 冻结 r33 AutoUI 常规组 548/555，7 项既有失败逐项与双仓基线相同，原退出 100；Edge 2/2，Gallery 4/4、Todo 1/1、会话 8/8、导航 20/20。32 条新增用例全部通过，31 条原进程计时和 Escape 同一原程序精确用例体计时分别满足上限，保留原进程超限值。AutoLang 五固定组 3,324/3,380，56 项既有失败逐项与基线相同，原退出 1；21 条新增均通过且低于 0.569 秒。原命令、准备／执行墙钟及原件哈希见 rounds 33、37、39。此阶段复用同冻结结果，无新构建、测试或清理计时。
- 对照 r33 基面，当前两仓主线的新增差额全是计划文档。现有主检出外部工作保留。当前候选和阶段回执具备送审条件。提审同时附带原 Iced／Edge 验收和 r33 组合回归、拟沉淀规范与 W1/A2Vue 接收草稿。T-05 复选框继续等实际 AV 合入和 W1 回执。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 42 | from: merge/T-05 | to: review/T-07 | status: executing | outcome: pass（同一冻结组合通过受影响回归门） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: review（两端独立终审）

2026-11-25 stage: review | review_scope: final/T-07 | reviewer_identity/limitations: 独立上下文 av_phase_review 只读核对原实窗、原应用浏览器、现行冻结组合回归与拟沉淀规范 | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | branch: plan-122-dev×2 | reviewed_commit: auto-ui 8947b9d3d1992de8e518ee93566a89969a6e86d0 / auto-lang dbc06201e210f77bfa5c2da65ce39d363be3ee0f | base_commit: auto-ui c98fb971450f0dd5d20a0fc5ec72158906e25721 / auto-lang f4b9739206d65f8c71fa7224802bbbf81dfcb599 | dependency_revisions: auto-web 0cfc7c78446650631d244a9ea442d28635072958 / auto-down 456c86ac886f9781e56f6153ce9aa41cd59e5c8e | spec_inputs: SD-01 f67adb4203b56d3646e0c3a6947b718315d56d6cebf722c8fff429fd71042a03 / SD-02 原文 9680359bfc1fd723ebaecd6bc48f054ab1a1765cf3da409133cd8350b67bb7ec，合入正文 bfec259e6e442cc07c57a8b39a6cad2aa38b92f9e591b3235b4866871e4f34c6 | acceptance_results: AC-01–04 pass，AC-05 待交付 | pending_closeout_gates: 两仓线性合入、W1/A2Vue 规范接收、T-08 归档及清理 | next: merge

| 验收项 | 冻结复核 |
|---|---|
| V-01 原输入与依赖 | 原 028 和 096 项目与包消费关联可查。原始实跑版本、用户源和工具指纹见 rounds 17–18，当前组合入口见 round 33。 |
| V-02a–d 受检语义与反例 | 稀疏记录、局部元素、JSON、查询及排序、条件短路、键值及错型检查通过。受影响旧宿主控制和新增回归范围见 rounds 33、37、39。 |
| V-03 Windows AV/Iced | 原 Launcher 的列表查询、选择、拒绝、恢复、两次 Escape、关闭及迟到事件，Thumb 启动请求、最近项和关闭，均有原实窗记录。实机键盘记录和冻结组合的当前 Iced 回归各自绑定执行版本。两态原生离屏图用于 1280×800 边界、遮罩与面板颜色取证，字体与动态列表读回依据原实窗和当前界面断言。 |
| V-04 A2Vue / Edge | 原 028 生成、生产构建和实际 Edge 测试覆盖两态操作、拒绝、提交、持久化和 1280×800 全屏遮罩。原 096 实际 Edge 记录与 VM 对照一致。r33 Edge 2/2 是受检 SFC 通用消费回归，原应用窗口使用已标版本的独立证据。 |

- 本轮以 r33 候选真实窗口程序 SHA256 `094263c55cd188feb1db9ae204eecd1d1c1567f07cd73238e5a856e98a0a02a0`，消费已准备的 UI980 产物，使用原工程 `--source src/front/app.at --instances 1 --hold-ms 22000 --min-frames 3`；原 096 `--script '2:click:0:0'` 派发 `OpenPalette`、`runtime_track=ace`、5 帧、4.232 秒；原 028 `--script '2:click:0:0,100:click:0:17,140:click:0:3'` 派发 `Open/ShowGrid/Pick`、读回 Calculator 请求及最近项和 `visible=0`，67 帧、10.294 秒。均退出 0、零运行错误。动作由窗口运行器注入。Notes 及向下移动证据保留自原 440 帧记录。仓外 `r43-final-review/native-results.json` SHA256 `b51db1779a457fe0dc7e04c79e65d35b440790c6496b58ca111ae1a8513f49e1`。本轮无新构建、新测试或测试发现与清理耗时，不重复联合门。
- 修订的 canonical 接收补丁 SHA256 `faa040a5fce0f059001a43e156fe9bb300ff73e5c6ddb443fe15b8a13d3128ee`，应用检查与审阅后的完整文件哈希一致。W1 与 A2Vue 各接收一条原 028 U06 行，各保留 096 作为控制。源码树 Git 干净，原应用本地生成及依赖目录仍属工作树清理范围。四棵树预检无 reparse point。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 43 | from: review/T-07 | to: merge/T-08 | status: reviewed | outcome: pass（AC-01–04 双端终审） | worktree: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | commit: auto-ui 8947b9d3 / auto-lang dbc06201e | next: merge（实际双仓交付及各端接收）

2026-11-25 stage: merge | checkpoint: landed | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass（两仓 master 快进与双端接收，归档和清理待办） | worktree_path: D:/autostack/.wt/ui-122/{auto-ui,auto-lang} | delivery_commit: auto-ui 289679ba49f18fa8624940aa6fcd203d12eea68b / auto-lang 19d96ce9f34f15d1ffd395791b2bc9adbb9f3ab1 | base_commit: auto-ui ec6cf57c710c9bf880efe6c7c80421b40d20c5c4 / auto-lang 8a9d68c57c27a5da6e59e1150231063b73c50554

- `git rebase <master-tip>` 后 `git range-diff` 分别确认 AutoUI 30/30、AutoLang 27/27（含已审接收文档）全等，24／42 个受影响 Git blob 和文件模式逐项一致。新基面仅增加其他 Plan 与本计划文档，`git merge-tree --write-tree` 与实际合入树一致，两仓 `git merge --ff-only` 退出 0，两个 master tip 等于交付提交。两仓现有无关未提交文件均保留。映射原件 `r43-final-review/landing-mapping.json` SHA256 `6815be0aed3740110951095f6ca9c0ec4ef628124ea9bb73af9f289366449732`。
- 交付 AutoLang 的 `docs/specs/ace-migration/m2-age.md` blob `ae10e2b874199a6872ae14dd887d18032c54eecc`，SHA256 `f67adb4203b56d3646e0c3a6947b718315d56d6cebf722c8fff429fd71042a03`；`m2-autoui.md` blob `5e247b32d1c5d9611dd6dd7b42c080f7880f6100`，SHA256 `bfec259e6e442cc07c57a8b39a6cad2aa38b92f9e591b3235b4866871e4f34c6`。从合入 Git blob 和主检出文件分别核对通过。W1 §14 与 A2Vue §15 各正式登记 028 Launcher 一行。096 Settings 为对照；整包 W1 仍归 980 汇总。使用已审规范和逐项同一源码回归，保留原已知失败。
- 合入后使用 r33 已准备的同一 Debug 窗口程序、主检出 028 真实源绝对路径和同一三步 `--script` 重跑。观察 55 帧、零错误、`Open/ShowGrid/Pick`、`visible=0`、Calculator 启动请求及最近项，退出 0，墙钟 12.586 秒。原件 `r43-final-review/main-launcher-smoke.json` SHA256 `4ba39f45aad1dbf583d5b522495b1a3185a81da7b4749a0c7e2db5fbe946d640`。未新增测试或构建；运行器注入和退出计时依原口径。现有主检出 Vue dist 的 `index.html` 为 2026-11-10 14:48:05（UTC+8），早于合入；没有重启桌面或重新部署。

2026-11-25 stage: merge | checkpoint: archived | plan_id: PLAN-122 | plan_revision: r2 | outcome: delivered | archive: docs/plans/archived/122-autoui-launcher-av-vue.md | current_step: 7/8 | next: merge（工作树、分支、单一证据域清理）

- 档案内本地链接按新父目录校验，U06 拆分来源、U06 交付映射与两份 canonical Spec 可达。T-05 已登记，T-08 待清理后完成。

2026-11-25 stage: merge | checkpoint: cleaned | plan_id: PLAN-122 | plan_revision: r2 | outcome: pass | archive_commit: 9fbcbc7208535c77c96a80c48fc13ea67b504dd0 | delivery_commit: auto-ui 289679ba49f18fa8624940aa6fcd203d12eea68b / auto-lang 19d96ce9f34f15d1ffd395791b2bc9adbb9f3ab1 | acceptance_results: AC-01–05 pass | current_step: 8/8 | next: done

- 四棵专用工作树各以绝对路径核对提交、Git 干净状态和最新 `wt-guard.ps1` 退出 0 后清理。AutoUI 初次移除注销了 Git 工作树，残留文件由本计划旧 Vite preview 锁住。终止该计划的精确 PID，复核残留目录无 reparse point，以原绝对路径移除后验证消失。AutoLang 与两棵脱离分支的依赖通过 `git worktree remove` 退出 0。两仓 `plan-122-dev` 正常删除，工作树记录、空组目录和对应分支均复查不存在。
- 仓外唯一证据域先核对登记 owner、绝对路径和无 reparse point。原件要点、实际命令与哈希已收入 §9。整域删除并复查不存在，保留问题域为零；保留登记表写入完成状态。归档和 README 的 028 行已提交，剩余工作区差额属于其他工作，原样保留。
- 批量到期以收尾期间更新的 AutoLang `dcebd8fee98ecee468ac07bfd7ad90e94f0cc949` 规则复核。自 `.last-batch-regression.json` 的 `covered_commit=b1835f26f2af0c54e75987afd83a68b41b798ba0` 至当前，无新增编号为 10 的倍数的交付记录或具名完成里程碑。本计划只接收两条目标结果，W1 整包仍待其 owner 汇总。批量门未触发，规则收据保留。发布前结果及未更新的本地 Vue dist 时间见 landed 记录。

2026-11-25 stage: goal | plan_id: PLAN-122 | plan_revision: r2 | round: 44 | from: merge/T-08 | to: done | status: archived | outcome: pass（两仓交付、双端接收、归档及清理） | worktree: D:/autostack/.wt/ui-122（已删除） | commit: auto-ui 289679ba / auto-lang 19d96ce9f | next: done

## 10. 待澄清事项

Q3 按用户提出的选项 4 执行。T-04 的复核发现和重放范围见 §9。当前无待用户裁定项。
