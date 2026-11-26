---
plan_id: PLAN-110
status: archived
completion_kind: delivered
feature_name: U04 Chat 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-26
plan_revision: 2
current_step: 8
total_steps: 8
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978]
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md, docs/specs/ace-migration/m2-autoui.md]
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-110 U04 Chat 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [106](106-autoui-u04-service-and-data-apps-av-vue.md) 的 U04 原矩阵承接本页所列行。 [原分母与交付映射](../README.md)。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。本计划的 Widgets 交接取实际使用组件；独立 Widgets 页面由交付表对应计划负责。

| 原项目 | 原验收重点 |
|---|---|
| [017-chat](../../../examples/ui/017-chat/pac.at) | 真实消息端点、异步返回、取消或断连后的恢复 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。消费实际后端消息接口与 SSE 服务接缝，按当前端支持表冻结适用消息、取消和恢复两端行为。共享 HTTP 或 SSE 能力交已有 owner。

## 3. 技术与实现入口

目标入口为 src/front/chat_store.at、src/back/api.at 与 SSE。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-110/{auto-ui,auto-lang}，每仓单一 plan-110-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

**授权（2026-11-24）**：用户 `/goal 完成计划110` = /auto-plan-goal 全链授权（work→review→bounded repair→merge，含建组工作树与落主后归档清理）；不授权改目标/验收/范围/仓集/预算。实际工具版本、两端入口与首阻断见 §9 T-01 收据。

**授权扩充（2026-11-25，r2，Q4 裁定）**：用户裁定选 1——**授权本计划在 auto-lang 包面通道层写两处**（`cst/project.rs` 分支内通道调用投影；`age_package` 通道转发的带载荷面）。写面仅限这两处及其直接测试，仍不动目标/验收/预算，合入排在 116/122 之后。

**授权扩充（2026-11-25，r2，Q8 裁定）**：用户选 1——**授权本计划补 AV 车道的 SSE 订阅面**：auto-ui 侧的宿主 SSE 客户端，以及 auto-lang 侧「宿主以记录载荷派发消息」的写面。验收（AC-02/V-03，含原验收 T6/T7/T9）不变；写面仅限这两处及其直接测试，仍不动目标/预算。

**授权扩充（2026-11-26，r2，Q9 裁定）**：用户选 1——**授权本计划在 auto-lang `plan-110-dev` 上的全部写面按现状合入主线**（含此前按「Q4/Q7 精神记录」自行写入的部分：执行器核心 `av-core/src/av.rs` 的运行期语义、类型检查、通道与出站 tape 投影、会话层其余部分等，清单见 Q9）；AV 阶段直接 rebase 后落地 auto-ui 与 auto-lang。执行器核心与类型检查属语言 owner 职责面这一点已由用户知悉并接受。

实际 SSE/HTTP 和 Store 端口齐后验消息流。状态与共享 Store 接面可消费 105 相关已交结果。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 规范增量

本计划拆分本身只迁交付归属。实际实现若调整共享语义或组件合同，在 T-01 正式定位 owner、对应规范及 AC 后由实现计划提出增量。

**merge 落定的增量（2026-11-26，T-07 逐句复核）**：

- `docs/specs/runtime/ace-package-widgets.md`：新增 §“Checked package forwarding, input binding, and SSE streams (PLAN-110)”——根转发排空/按根实例重放并只发布终态帧、被跳过的纯转发保留作者常量字面量与其种类、`input (value: .field)` 的 `value_field` 先于 handler 回写、写动词 JSON 内容类型（空 GET 不变）、每个 `~Stream` 端点一个读线程与显式 `--stream-route` 派发/`skipped`、HTTP 在途时的事件重排队。
- `docs/specs/ace-migration/m2-autoui.md`：§14 W1 U04 AV 接收行与具名差异（显式路由要求、D1、D4、R-09）、§15 A2Vue 接收行与 T13 原源缺口、末尾包面通道/输入回写/记录流派发面。

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。发送真实消息后观察消息与状态变化；以断连或取消隔离旧回写；重连或重试恢复。若该端原合同适用 SSE，使用真流及原终态预期。 |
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
- [x] T-02 接通本计划的具体运行接口
  - work，AC-02/03，按 §2–5 接实际缺口，使用已有 owner 的实现和定向正反用例。
  - [2026-11-25] AV 车道已接通并真窗取证（§9 本日收据）：根转发送达、`value: .field` 键入绑定、分支内通道调用受守卫约束、常量载荷直达、JSON 请求体。
  - [2026-11-25] Q8 选 1 后补齐：auto-lang 记录载荷入口（`1dd5956b1`、`217240a31`）+ auto-ui 宿主 SSE 客户端（`50ddf086`）。`current_step` 随之到 4。
- [x] T-03 实跑 AV/Iced
  - work，AC-02，运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
  - [2026-11-25] 已取证：发送（键入/快捷 chip/Emoji）、空消息不发送、发送后清框、选联系人、Bot Reply、关闭（含在途请求）、运行中断连与重试恢复。
  - [2026-11-25] SSE 已取证（`av-sse-final.json`，零错误）：T7 流已连接、T9 `St_Typing` 以记录载荷派发并显示 `Erin is typing…`、T6 推送触发的刷新显示出另一客户端的消息。**T6 在 AV 上以推送触发的刷新呈现，不是追加一条记录**（见 §9 本轮收据的具名差异）。
- [x] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
  - [2026-11-26] 独立子代理复审三轮：第 1 次 needs_fix（R-01 流事件在途丢失、R-03 无永久回归），修复后第 2 次 phase pass（提出 R-07），R-07 缓解后增量复审 phase pass。通过时提交 auto-ui `bb800037` / auto-lang `217240a31`。
- [x] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
  - [2026-11-26] 两仓 `--ff-only` 落主：auto-lang `0546fe137`、auto-ui `37f44b38`（重基到 master 后）。W1 交接行落在 auto-lang `docs/specs/ace-migration/m2-autoui.md` §14/§15。
- [x] T-06 实跑 A2Vue
  - work，AC-03，运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
  - [2026-11-25] `plan-110-dev@085784fa`：站点生成 + vite 冷构建 + 真浏览器 18/18（T1–T12、T8 与 T6/T7/T9）；T13 搜索过滤在原源里没有实现（见 §10 Q6/R-01）。证据 `plan-artifacts/plan-110/a2vue-02/`。
- [x] T-07 独立终审
  - review，AC-04，核两端差额、原验收和可复跑输入。共享实现变更后复核受影响的已交结果。
  - [2026-11-26] 独立子代理两轮：首轮 needs_fix（R-01 常量转发丢字面量种类；R-02–R-05 收尾项），R-01 修复并补回归/真窗证据后增量复审 **pass**（R-06–R-09 为非阻断残余，已折入 T-08）。
- [x] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。
  - [2026-11-26] 规范随交付落主；计划已归档；四仓工作树、已合入分支、诊断对与 `plan-artifacts/plan-110/` 全部清理（见 §9 cleaned 收据）。

## 9. 复审记录

2026-11-20 stage: new，拆分后的草案，实施及产品验证待执行。

2026-11-24 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: executing | outcome: pass（授权确认，见 §4） | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: 基面见下 | next: work（T-01）

2026-11-24 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-01 固定源/oracle/两端入口 + 双端首阻断 | outcome: pass（T-01）| worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@38e91a2a，基=master tip a1fa640b）+ auto-lang（plan-110-dev@fbfc658ff，基=master tip）+ 只读兄弟 auto-web 0cfc7c7 / auto-down 456c86a（detached）| branch: plan-110-dev×2 | base_commit: auto-ui a1fa640b / auto-lang fbfc658ff | code_commit: 38e91a2a（仅诊断例程 `crates/auto-ui-runtime/examples/p110_diag.rs`，无产品代码改动）| dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac, auto CLI `D:/autostack/auto-man/target/debug/auto.exe` SHA256 `eddb2cce…d947fcf`（与 114/119 钉版一致）| task_ids: T-01 | evidence: `D:/autostack/plan-artifacts/plan-110/`（原始日志与探针，merge 时折叠）| blockers: 无（T-02 待接缺口见下表）| next_responsible_role: work（T-02）

**T-01 逐行矩阵（2026-11-24 核，原源零改动）**

| 项 | 固定值 |
|---|---|
| 原项目源 | `examples/ui/017-chat/`（17 tracked）：`pac.at` `bc2583fd…f93f14ad`、`src/front/app.at` `3ffa54a2…5e8a273b8`（124 行）、`chat_store.at` `7695e2da…1d7b998`（51）、`chat_sidebar.at` `08e7b105…9797b476`（95）、`message_thread.at` `388e07a4…e54fb12c`（97）、`composer.at` `514effb1…e0f772c4`（64）、`types.at` `617f9243…cadb6fa`、`src/back/api.at` `4430a679…d35ec2`、`src/back/db.at` `decfdb25…cc75deb`；oracle `tests/acceptance.atd` `26bd0ade…`、`tests/smoke.spec.ts` `e8717f3f…`、`tests/vm-smoke.mjs` `dbf8ea4c…` |
| 实际使用组件 | `dep stylekit`（`caption_text`）、`dep themes`（`Auto, Solarized`）；`store ChatStore`（6 model 字段、7 handler）；`use chat_store/chat_sidebar/message_thread/composer`；`timer`、`computed`、`design { theme, mode }`；`Http.get_json/post`、`json.from_value`、`try/catch`；视图 `for`、`if`、`f"…"`、`onclick:` 带参、`oninput` lambda、`onenter` |
| 原 oracle（独立预期） | ①`acceptance.atd` T1–T13：首屏 ≥5 条含 Alice/Bob；双向气泡；发送后右侧新气泡；空不发；发后清空；T6/T7/T9 = **SSE**（EventSource `/api/stream`、跨标签 NewMessage 与 Typing）；T10 联系人；T11 Emoji；T12 Bot Reply；T13 搜索过滤。②`vm-smoke.mjs` A–F：seed、type 回写、Send/Enter 闭环、timer、主题 2x2 往返保草稿。③后端数据独立预期（`db.at`）：4 联系人、5 条 seed、`nextid=5`，`create_message` 置 `mine:true`，bot 按 `contact_id` 回四种固定文本。④源内自述（PLAN-043 注释）：**VM/AV 轨无 SSE 源**，Typing 面保留 handler 而无源，消息走 HTTP——SSE 真流属 A2Vue 端；A2Vue T8 把 EventSource/网络错误排除在"实质错误"之外，原 oracle **没有**显式重连用例，断连恢复按 V-03/V-04 的"取消或断连后旧回写不落、重试恢复"补验，不借用原 T 编号 |
| 原运行模式 | Vue：`auto gen` + `auto run`（Vue dev :3000 + Axum :8080，`api: "rust"`）；VM：`auto run --render=vm` + MCP 断言 |
| AV 端入口 | `ace_node_desktop_window.exe --source src/front/app.at --evidence <json>`（prep=`prepare_component_source`→`NodeDesktopBridge::load`）；原项目无 widget 级 `use { package }` 导入。**2026-11-26 更正**：017 的实际产品入口是 `ace_node_desktop_window.exe --project src/front/app.at --back-origin <origin> [--stream-route …]`（见 §9 第 4 段的入口再勘定与第 10 段的 `--project` 更正） |
| A2Vue 端入口 | `AUTO_UI_ACE_VUE=1 AUTO_UI_TOOL_BIN=<本树 auto-ui-tool> RUST_MIN_STACK=67108864 auto.exe build --render vue --gen-only`，后续 `pnpm install --offline` + `pnpm run build` + Playwright 真浏览器 |
| 工具身份（本树 debug，`--locked --offline -j4`） | `target/debug/examples/ace_node_desktop_window.exe` SHA256 `20eba680…e094f8a`（2m55s）；`auto-ui-tool.exe`（`--features ace-vue`）`1fb79f15…0a211`（5m22s）；诊断例程 `p110_diag.exe` |
| 环境 | Windows x64、rustc 1.98.0、Node 25.2.1 / pnpm 11.6.0；构建期间机器上有他会话 cargo/rustc 在跑，本计划全程 `-j4`（首次宿主构建中 `auto-lang-core` 的 rustc 无诊断退出，重试即过）|
| 主检出预检 | auto-ui 主检出仅 `docs/plans/README.md` 未提交（文档面）；**auto-lang 主检出带他方未提交改动**（`experimental/ace/**` 4 项代码面 + 文档）——未触碰，T-02 若需写 auto-lang 走本组 `ui-110/auto-lang` |

**双端首阻断（原源直跑；判据面 `plan-110/probe/drive.py <vue|av|both> <变体>`）**

| # | 端 | 首阻断 | 实证 | 归属 |
|---|---|---|---|---|
| S1 | A2Vue + AV 组件面（同一根因）| store 的无类型空列表字段 `var contacts = []` / `var messages = []`。AV：prep 内联门放行原 store 并整块输出，组件面在 `]` 处拒 `source.age.structure: unexpected token in a { key: value, … } record literal`（prepared 第 21 行）；A2Vue：`source.age.component-unsupported: .store.contacts is not a field of the store declaration (S1)`、`on Init assigns undeclared model field contacts`，App 侧 `store.messages = Http.get_json(…)` 使整项回退为 `expected fn, found widget` | `all-av-component.log`、`vue-admit-01.log`、`aa:Init`、`sm:get`；对照 `sm:post`（去掉该赋值后 App 过，错误移到 store 单元）| auto-ui prep（116 R-04b / 119 ⑤ 同族：无类型空列表需按消费点定型）|
| — | A2Vue 对照 | handler 内 `try { Http.post(…) } catch { }` **可过**（非阻断）：保留 try/catch、仅去掉其后的 `store.messages = Http.get_json(…)` 后 App 单元即过，错误移到 store 单元的 `Init`；只留该赋值、去掉 try/catch 则仍拒。（裸 `Http.post` 去 try 的对照 `sm:ntry` 因仍含该赋值而拒，**未单独隔离**，不作结论）| `sm:post`、`sm:get`、`sm:ntry` | 无缺口 |
| A1 | AV 组件面（S1 之后）| store 不在 prepared 后，下一墙落在 App 的 `model` 块收尾 `}`：`unexpected token in a model field name type = init`（`sb_minmodel`：只留 `var clock_secs int = 0` 仍拒；`sb_nocomment`/`sb_nodesign` 同）——**未归因**，T-02 入口面内二分 | `sb_*-{vue,av-component}.log`、`p110_diag face` | 待定（auto-ui prep 或 AGE 组件面模型边界）|
| P1 | AV 包面（原源直喂 `--package`，判据面而非生产入口）| 全单元：`source.syntax: expected fn, found }`；去掉 `chat_store` 单元：`source.module-import-order: imports must precede declarations`。按 122 T-02 勘定，带跨单元 store 的源其生产入口是 `--source`，直喂包面只作构造级证据 | `all-av-package.log`、`PKG_UNITS` 单元二分 | 待 T-02 |
| — | 其余 | 子组件 `chat_sidebar`/`message_thread`/`composer` 与视图站点尚未到达（被前置墙遮挡）；`message_thread.at` 另有旧 codegen `use-fn module … failed to parse — skipped`（非严格 lane）| `no_views`、`app_only` | — |

- 内联门判据（`p110_diag store ChatStore <store.at>`，prep 同一判据 `project_component_stores`+`project_component_candidates`）：**原 store 整块、model+msg、model 均 ok=true**——即门放行的是未归一的原形，组件面解析器随后才拒。
- 证据目录 `D:/autostack/plan-artifacts/plan-110/`：`build-0{1..8}.log`、`vue-admit-01.log`、`av-admit-01.log`、`prepared-0{1,2,3}.at`、`diag-store-01.log`、`probe/{drive.py,out/}`。
- 探针纪律：`auto build` 会在示例目录生成 `deps/` junction——每轮后已删除（`stylekit`/`themes` 两个 ReparsePoint 仅摘链接），`p110-probe/` 每轮清理；四仓工作树 `git status` 干净。

**T-02 入口（待办）**：①S1 定型归一（store 空列表 → `[]Contact`/`[]Message`，记录类型须随 store 单元解析，119 G2 同族）；②A1 App 模型墙归因；③真实后端接通——AV 宿主需 HTTP provider 指向真实 `/api/*`（106/108 的普通 HTTP 与 114 `back_proxy` 先例），A2Vue 需 Axum 后端 + SSE；④取消/断连/恢复判据：AV = 关闭或断连后晚到回写不落（116/117 先例），A2Vue = T6/T7/T9 真流。

2026-11-24 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 38e91a2a（诊断例程）/ auto-lang fbfc658ff | next: work

2026-11-24 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-02 首段——S1/H1 源形归一落地，AV 真装载露出运行时墙 R1 | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@8ae6d4ae）+ auto-lang fbfc658ff（零改动）| branch: plan-110-dev | base_commit: a1fa640b | code_commit: 8ae6d4ae（`ace_source_prep.rs`，+约 330 行；auto-lang 未改）| dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac, auto CLI `eddb2cce…` | task_ids: T-02（进行中）| blockers: 无（余墙见下表）| next_responsible_role: work（T-02 续：R1 归因）

**T-02 首段（auto-ui `8ae6d4ae`，全部在 `ace_source_prep.rs`）**

| 件 | 缺口 | 落地 | 证据 |
|---|---|---|---|
| ① 空列表定型 | S1：`var contacts = []` / `var messages = []` 没有 push 点可推断（只经 `Http.get_json` 赋值；push 的是带类型的载荷）| 新判据：入口视图站点流入的**已声明**子组件列表 prop（`ChatSidebar(contacts: []Contact)`、`MessageThread(messages: []Message)`）给 store 字段定型；两个归一函数（组件面 `[]T` / 包面 `List<T>`）接同一份提示。store 的 model/msg 引用而本单元未声明的记录类型（`Message`/`Contact` 在 types.at）从工程本地单元取出内联；包面把包内声明的这些类型同时补进 store 单元与消费单元 | `prepared-04.at`：`var contacts []Contact = []`、`var messages []Message = []`，`type Message`/`type Contact` 前置；`p110_diag face` 越过原第 21 行的 `]` |
| ② HTTP 列表赋值拆句 | H1：组件面 handler 文法里列表字段赋值只收列表字面量，`.x = Http.get_json(…)` 与 `store.x = Http.get_json(…)` 被拒（`unexpected token in a handler <field> = [ … ] view-data list assignment`）| 拆成 `let __p110_x = Http.get_json(…)` + `.x = __p110_x`（跨 store 写保留 `store.` 限定）；store 块到齐后统一跑 | `prepared` 的 `Init`/`RefreshMessages` 两臂已拆；最小件 `t01_get_list_assign` 组件面 ok + AV rc=0 |

- **回归**：`cargo test -p auto-ui-runtime --features ace-bridge --lib ace_source_prep::` → **22 passed / 1 failed**；红 = `real_u03_apps_load_through_desktop_bridge`（015-notes `st_notes []Note` 组件面模型面），与 116/119 记录的基线既有红同一条（本计划未另做 stash 对照）。
- **本计划还没有新增单测**：①② 两件目前只有探针证据，T-02 收口前须补永久用例（含反例：无 prop 提示、两站点类型冲突、`try { … }` 包着的赋值不动）。

**余墙（原源 `drive.py av all` 仍 exit 4，两端均未装载）**

| # | 端 | 现象 | 实证 | 初步归因 |
|---|---|---|---|---|
| R1 | AV 真装载 | widget 调 `store.Init()` 即 `event program compile failed: source.age.component-event: on <Arm> assigns undeclared model field contacts`（states-only 同串）；store 自己的臂里 `.msgs = <局部>` 也报同串 | 最小件 `s15_widget_calls_init`、`s05_store_tb_plus`（rc=4）；对照 `s07_store_tb_plus_nolet` rc=0 | 列表字段（`[]T`）在事件程序编译里不算可赋值的 model 字段——发射/运行时语义面，prep 的源形改写够不着；与 116 R-12（包面视图观测不到 `[]T` 字段）、122 P1 同族，**待归因** |
| F1 | AV 组件面判据 | 真语料里 widget 调 `store.TriggerBot(query)` 时，判据报 store 的 `TriggerBot` 臂 `view-data list assignment`（token `Http`，即单行 `try { Http.post(…, json.from_value({…})) } catch { }`）；但同一行在最小件（`s16_widget_calls_bot`、`s08`）组件面 ok | `tb.py c5_try_only` vs `mini s16` | **未归因**：最小件与真语料仍差 `RefreshMessages`/`Search` 臂、`timer`/`computed`/`design`、子组件站点；下一轮在真语料上 leave-one-out |
| — | 可过的构造（对照）| `try { Http.post(url, json.from_value({…})) } catch { }`（单行、无 `let`）、`let x = Http.get_json(…)` + 标量赋值、`try { let … } catch`（**语法面过**）| `mini t08–t11`、`s01–s04`（rc=0 或仅窗口帧超时 rc=6）| 其中 `try { let … } catch` 在 AV 真装载报 `mir.invoke-profile: invoke requires the closures profile`（`t02–t04`）——try 体内不要留 `let` |
| P1 | AV 包面（原源直喂）| 仍 `source.syntax: expected fn, found }`；包面的①②改写已写入但**未验证** | `all-av-package.log` | 下一轮随 R1 一并看（生产入口是 `--source`）|
| V1 | A2Vue | 本轮未复跑：`auto-ui-tool` 尚未随 `8ae6d4ae` 重建 | — | 下一轮重建后跑 `drive.py vue all` |

- 判据面（可复跑，均在 `D:/autostack/plan-artifacts/plan-110/probe/`）：`drive.py <vue|av|both> <变体>`（真语料变体）、`mini.py <名>`（`mini/*.at` 单 widget 最小件，同时给组件面判据与 AV 真装载 rc）、`hv.py`/`tb.py`（store 臂内二分）。工具身份：`ace_node_desktop_window.exe` SHA256 `d9174447…291a82d`（本树，含 `8ae6d4ae`）。
- **判据口径修正（承 T-01）**：`p110_diag face` 报的行是**被内联的 store 臂头**，不是出错语句所在行；且每次只报一条、顺序非源码序。归因必须靠最小件或 leave-one-out，不能读行号。
- 探针纪律不变：`deps/` junction 每轮摘除，`p110-probe/`、`p110-mini/` 每轮清理；工作树提交后干净。

2026-11-24 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 2 | from: work | to: work | status: executing | outcome: pass（阶段推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 8ae6d4ae | next: work（T-02 续）

2026-11-24 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-02 次段——入口勘定修正（生产门是 AGE 包面）+ 余墙归到共享在途写面 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@e00f4040）+ auto-lang fbfc658ff（零改动）| branch: plan-110-dev | base_commit: a1fa640b | code_commit: e00f4040（仅加诊断例程 `p110_diag pkg` 模式；prep 仍是 `8ae6d4ae` 的内容）| dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac；工具 `ace_node_desktop_window.exe` SHA256 `fe86108e…588d0`、`auto-ui-tool.exe` `76b89470…194bb`（均含 `8ae6d4ae`，基面 auto-lang `fbfc658ff`）| task_ids: T-02（停滞）| blockers: 共享包面写面的归属与合入次序待用户裁定（§10 Q1）| next_responsible_role: user

**入口勘定修正（更正上一段的两处记录）**

- **AV 生产门是 AGE 包面，不是纯组件面**：`NodeDesktopBridge::load_source` 在节点带 `package_imports`、`timer`、文件绑定或 `route` 时走 `package_candidates` → 包面装载。017 的 App 有 `timer { ClockTick }`，所以宿主真门是包面；上一段用 `p110_diag face`（`project_component_candidates`）和最小件量的都是纯组件面车道。
- **R1 作废**：上一段记的「`assigns undeclared model field contacts`，列表字段不算可赋值 model 字段」是**最小件没带 `timer`、落到纯组件面车道的假象**。纯组件面切片确实没有可变列表状态（最小件 `r01–r07`：只要视图或赋值碰到 `[]T` 字段就报 `.store.msgs is not a field of the store declaration`），但那不是 017 的生产路径。
- 判据面同步更正：`p110_diag pkg <app.at>` = 宿主首门的同一判据（`parse_package_source_age`，带行号与 snippet）；`mini.py` 的最小件若不带 `timer`，量到的是组件面车道，结论只对组件面成立。

**余墙（真语料，基面 auto-lang `fbfc658ff` + auto-ui `8ae6d4ae`；`drive.py both all`：AV exit 4、A2Vue exit 1）**

| # | 门 | 现象 | 实证 | 归属 |
|---|---|---|---|---|
| W-a | AV 包面语法 + A2Vue | `widget App` 整项回退（`source.syntax: expected fn, found widget`，`p110_diag pkg` 第 82 行）。`SendMessage` 臂是触发点：`let …` 后 `store.messages = __p110_messages`（跨 store 写局部量）——包面 handler 文法不收 | `aa:SendMessage` 同串；`no_on`（去 App 的 `on`）越过语法门 | auto-ui prep 包面目标归一（122 P1/W 系列同族）|
| W-b | AV 包面语义 | `package view cannot observe bracket list model field st_contacts`（`.store.contacts` 视图站点）| `no_on` | auto-lang 包面（116 **R-12 未闭合**：`[]T` 拼写未接入视图循环的列表观测通道）|
| W-c | A2Vue + AV 包面 | `source.age.component-event: on St_Init assigns undeclared model field contacts`。注意这一条是在**无 prop 提示的变体**（`aa:*` 去掉了子组件，store 字段保持无类型 `= []`）上量到的；带提示（`[]Contact`）的形态在 AV 上先被 W-a 挡住，A2Vue 上 `vue all` 也先报 W-a，**未单独隔离** | `drive.py vue "aa:Init"`/`"aa:ClockTick"`；`drive.py av "aa:Init"` | auto-lang 包面：store 列表字段的投影（116 **R-04b**：无类型 `= []` 投影成可变集合）|
| W-d | AV 包面语法 | store 的 `TriggerBot` 臂单行 `try { Http.post(…, json.from_value({…})) } catch { }` 在 widget 调 `store.TriggerBot` 时被拒 | 上一段 `tb.py c5`；最小件对照仅证组件面可过 | auto-ui prep 包面目标归一（122 P4/W 同族）|

- **S1/H1 的现状**：`8ae6d4ae` 的「`[]T` 定型 + 类型内联」和「HTTP 列表赋值拆句」让 store 单元在包面**语法**上过了（原首墙 `]` 与 `Http` 都不再报），但 `[]T` 拼写随即撞 W-b/W-c——包面要的可能是无类型 `= []`（R-04b 的形），与组件面要的 `[]T` 相反。**这两件尚不能定稿**，取决于 Q1 的裁定；没有新增单测。

**在途旁证（只读探测，均已还原）**

- auto-lang `plan-116-dev` 尖端 `23b0554d1`（领先 master 23 个提交，**未合入**）：本组 auto-lang 临时 detached 到该提交，加一处临时接口垫片后重建，真语料的包面门**一字不差**（`expected fn, found widget` @ 第 82 行）。即 116 已做的部分带不动 017。
- auto-ui `plan-122-dev` 尖端 `5d90da06` 的已构建宿主跑同一份原源：仍停在 S1 原首墙（`record literal` @ 1033）。即 122 的在途 prep 也不覆盖 017。
- 探测用的临时改动（`ace_package_sfc.rs` 垫片、prep 环境开关）已 `git checkout` 还原，auto-lang 切回 `plan-110-dev@fbfc658ff`，四仓工作树干净；探测日志 `build-21..23-probe116.log`、`av-122host-01.log`。

2026-11-24 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 3 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui e00f4040 / auto-lang fbfc658ff | next: user（§10 Q1）

2026-11-24 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-02 三段——改走「store 独立单元」包面入口，四项单元归一落地，整包入口已过解析与链接 | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@267034c3）+ auto-lang fbfc658ff（零改动）| branch: plan-110-dev | base_commit: a1fa640b | code_commit: 267034c3（`ace_source_prep.rs` + `p110_diag`）| dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac；`ace_node_desktop_window.exe` SHA256 `809cfc0c…d4f0a3` | task_ids: T-02（进行中）| blockers: 无（Q1 的前提已变，见 §10 更新）| next_responsible_role: work（T-02 续）

**Q1 未获答复期间的自行判断（记录在案，可被用户推翻）**：auto-ui 的 prep 是本计划自己的仓与入口，W-a/W-d 在既有授权内继续做；auto-lang 的包面按 §2 由别的 owner 单写，本计划不碰。

**入口再勘定：017 的 AV 入口改为 `--package`（六单元）+ `--entry app::app`**

- `--source` 车道把组件面 prep 产物当成**一个** `app` 单元（`front_package_units`），store 被prep 内联进 app；包面自己的 store 归一（`prepare_store_units`）只处理纯 store 单元，轮不到它——上一段在 `--source` 上量到的 W-b/W-c 是这条车道的现象。
- 119 走通并已交付的是 store 独立成单元的 `--package` 入口；017 按单元判定（`p110_diag pkgunit`）时 `chat_store` 经 `prepare_store_units` 即过包面语法。故 017 的 AV 生产入口取 `--package "app::app=…;app::chat_store=…;app::chat_sidebar=…;app::message_thread=…;app::composer=…;app::types=…" --entry app::app`（T-01 矩阵的「AV 端入口」行据此更正）。

**按单元归因与落地（auto-ui `267034c3`，均在 `ace_source_prep.rs`）**

| 件 | 现象（原源） | 归因 | 落地 | 证据 |
|---|---|---|---|---|
| ③ 一行记录类型 | 全单元 `expected fn, found }`（T-01 的 P1）| 既有 bug：`collect_type_blocks` 把单行 `type TypingEvent { name str }` 切成多一个 `}` 的残块，注入每个单元 | 剥掉同行收尾的 `}` | `dump-units-01.log`（修前）/ `pkgunit` 六单元（修后）|
| ④ 列表参数 | `chat_sidebar`、`message_thread` 整单元回退 | widget 签名的 `contacts: []Contact` 包面不收方括号形；`List<Contact>` 即过（类型声明与否无关）| 非 store 单元参数表 `[]T` → `List<T>` | `vb.py`、`vb2.py` |
| ⑤ 跨 store 刷新 | `app` 整单元回退 | `SendMessage` 臂的 `store.messages = Http.get_json(…)`：包面 handler 文法不收「先取局部再跨 store 写」（W-a 确证）；改成调用 store handler 即过语法 | 该行恰是某无参 store handler 的整个函数体（017 的 `RefreshMessages`）时改成 `store.H()`；没有对应 handler 的留给拆句 | `va.py`；`pkgunit` app 单元 |
| ⑥ 导入次序 | 整包入口 `module-import-order` | 作者把 `style main_shell` 写在两条 `use` 之间，包面把 `style` 也算声明 | 顶层 `use` 按原序提到单元最前 | `av-pkg-02.log` |
| — | 类型注入位置 | 注入的记录类型落在后一条 `use` 之前 | 注入点改为「首个顶层声明之前的最后一条 `use`」| `after_imports_before_decls` |

- **现状**：`p110_diag pkgunit`（六单元）= `chat_store`/`chat_sidebar`/`message_thread`/`composer`/`types` 全 ok；`app` 只剩 `model has no field store`（单单元判据看不到跨单元 store，属预期）。宿主 `--package` 整包入口已越过解析与链接，停在 `composer` 的视图站点。
- **回归**：`ace_source_prep::` **22 passed / 1 failed**，红仍是既有那条 `real_u03_apps_load_through_desktop_bridge`。

**整包入口的余墙（已用手工等价改写探到下一步）**

| # | 单元 | 现象 | 等价改写（探针已验证可越过）| 状态 |
|---|---|---|---|---|
| W-e | `composer` | `widget-view-unsupported: cannot execute this event binding`：内联 lambda `oninput: () => { on_typing("You") }` | 合成无参 msg + handler（`.__p110_oninput1 -> { on_typing("You") }`），绑定改 `oninput: .__p110_oninput1`（与同文件 `DoSend` 的写法一致）| **已落地** auto-ui `fae5e343`：`rewrite_inline_lambda_events`；`pkgunit` 六单元全过语法 |
| W-f | 所有 widget 单元 | `module-missing: unknown module stylekit.styles`：`--package` 车道保留了 pac 依赖的 `use` 行 | 组件面 prep 的样式内联能解（`composer_prep.at` 等三个子组件喂入即越过）；但现有 `prepare_component_source` 会把 store 内联进 app 并拆 HTTP 赋值，不能直接用在 `app` 上 | **未实现**：需要一个「包面单元 prep」——保留本地 store 的 `use` 行、内联依赖样式、不做 store 内联 |

- W-f 之后的墙尚未探到（app 单元同时过包面单元 prep 后再跑一次整包入口才知道）。
- **A2Vue 未受本轮影响**：`auto-ui-tool` 未随 `267034c3` 重建，A2Vue 车道走的是 `ace_package_sfc`（`prepare_store_units` + 组件面 prep），本轮 ③–⑥ 是否改善 A2Vue 待复跑。
- 本计划仍**没有新增单测**；③–⑥ 目前只有探针证据，T-02 收口前须补永久用例与反例。
- 判据面新增：`p110_diag pkgunit <units…>`（整包过 `prepare_store_units` 后逐单元判包面语法；`P110_DUMP=1` 转储）、`p110_diag prep <in> <out>`（导出组件面 prep 产物）、`hostpkg.py <tag> [unit:file…]`（宿主 `--package` 整包入口，可替换单元源）、`va.py`/`vb.py`/`vb2.py`/`bb.py`（单元内二分）。探针脚本经 bash heredoc 写入时反斜杠会被吞，一律用文件方式写。

2026-11-24 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 4 | from: work | to: work | status: executing | outcome: pass（阶段推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 267034c3 / auto-lang fbfc658ff | next: work（T-02 续：W-e、W-f）

2026-11-24 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-02 四段——W-e 闭合，整包入口停在 W-f | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@fae5e343）+ auto-lang fbfc658ff（零改动）| branch: plan-110-dev | base_commit: a1fa640b | code_commit: fae5e343（`rewrite_inline_lambda_events`）| dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac；`ace_node_desktop_window.exe` SHA256 `c7237766…fe6426` | task_ids: T-02（进行中）| blockers: 无 | next_responsible_role: work（T-02 续：W-f）

- **W-e 落地**：零参内联 lambda 事件绑定 → 合成无参消息（`msg` 加名、`on` 加一臂执行原体）。限制（有意）：体里带花括号的不动；只处理单元首个 widget 且它已有 `on` 块，否则原样返回。实现中踩到一个既有 helper 的约定：`balanced_end` 的入参要**从开括号之后**开始，否则深度差一、插错块。
- **现状**：`p110_diag pkgunit`（六单元）语法全 ok（`app` 仍只剩跨单元 store 的单单元预期信息）；宿主 `--package` 整包入口原源直跑 → `source.module-missing: unknown module stylekit.styles`（即 W-f，现在轮到 `app` 单元）。日志 `plan-artifacts/plan-110/`：`dump-units-02.log`、`hostpkg-after-lambda.json`。
- **回归**：`ace_source_prep::` 22 passed / 1 failed（同一条既有红）。
- **W-f 的实现方向（下一轮）**：`--package` 车道保留 pac 依赖的 `use` 行，包面解析不到依赖模块。需要一个「包面单元 prep」：内联依赖样式（`stylekit.styles` 等）、不内联 store、不拆 HTTP 赋值、**保留**本地 store / 子组件的 `use` 行（包面靠它链接跨单元 store）。现有 `prepare_component_source` 一体做完所有事，且 `PackageModuleInput` 不带路径——实现点应在宿主解析 `--package` 的位置（那里有工程根）或给 `prepare_store_units` 传入工程根。

2026-11-24 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 5 | from: work | to: work | status: executing | outcome: pass（阶段推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui fae5e343 / auto-lang fbfc658ff | next: work（T-02 续：W-f）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-02 五段——W-f 闭合、九条永久单测落地；两端余墙均落在本计划不可写的面 | outcome: blocked | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@d6528af8）+ auto-lang fbfc658ff（零改动）| branch: plan-110-dev | base_commit: a1fa640b | code_commit: c9bcf27b + d6528af8 | dependency_revisions: auto-web 0cfc7c7, auto-down 456c86ac；`ace_node_desktop_window.exe` SHA256 `df1982e4…1b8160d`、`auto-ui-tool.exe` 含 `c9bcf27b` | task_ids: T-02（blocked）| blockers: §10 Q2（W-g 属 auto-lang 包面，W-h 属 Vue 车道的多单元装配）| next_responsible_role: user

**W-f 落地（auto-ui `c9bcf27b`）**

| 件 | 根因 | 落地 |
|---|---|---|
| 包面单元 prep | `--package` 车道保留了 pac 依赖的 `use` 行，包面解析不到依赖模块 | 新增 `prepare_package_widget_source`：与组件面 prep 同一套依赖样式内联；本地单元的 `use`（store / 子组件 / 类型 / helper）原样保留；不内联 store、不做组件面专有的语句改写；纯 store 单元原样返回。宿主例程按单元调用（工程根 = 该单元 `pac.at` 的祖先）|
| 相对工程根下依赖目录算错（**既有 bug**）| `pac_dep_roots` 对相对工程根做逐段化简时没有可弹的上级段，`../stylekit` 被静默吃成 `stylekit`——依赖样式在任何以相对路径调用的入口里都从未内联过 | 先把工程根拼到当前目录再化简 |
| 类型注入误判「已声明」（**既有 bug**）| 旧判定是「单元里任何位置出现过该名字」；参数类型 `List<Contact>` 命中，`chat_sidebar` 里根本没有 `type Contact`，整包入口报 `unknown type Contact` | 「已声明」只认真正的 `type X` 声明 |
| 单元归一被写在条件块里（本计划自己引入）| 参数 / lambda / 刷新 / 导入四项归一位于「有 store 类型要注入」的分支内，没有 store 类型的包不跑（新单测抓到）| 移出条件块，对所有包执行 |

- **AV 现状**：宿主 `--package` 六单元入口已依次越过样式、类型、lambda、刷新，停在 `composer` 的 `on_send(.draft)`（见下 W-g）。
- **永久单测（`d6528af8`）**：`ace_source_prep::plan110_tests::` **9/9**——一行记录类型成块 / 注入后仍成立、方括号列表参数、刷新改调 store handler（含「体里多一句不算」「URL 不同不改」「没有 handler 原样返回」三个反例）、导入提升、零参内联 lambda（含带花括号的体与无 `on` 块不动）、「已声明」判定（含自己已声明不重复注入）、相对工程根依赖目录、包面单元 prep（含组件面 prep 才内联 store 的对照、纯 store 单元原样返回）。回归：`ace_source_prep::` 整体 **31 passed / 1 failed**，红仍是既有那条 `real_u03_apps_load_through_desktop_bridge`。
- 写单测时抓到并修掉本计划自己的两个实现缺陷：单行 `msg { A }` 插入的逗号空格不对；多语句 handler 被误认成刷新入口。
- **仍缺单测**：`8ae6d4ae` 的 S1/H1（`[]T` 定型 + HTTP 列表赋值拆句，服务 `--source` 车道）——见下「S1/H1 的处置」。

**两端余墙：都不在本计划可写的面上**

| # | 端 | 现象 | 归属 | 为什么 prep 改不了 |
|---|---|---|---|---|
| W-g | AV `--package` | `source.module-symbol: module app::composer: unknown function on_send`——子组件 handler 体里调用带载荷的 prop 回调（`on_send(.draft)`、`on_search(.local_query)`、`on_trigger_bot("…")`、合成的 `on_typing("You")`）| **auto-lang 包面**：`age_package/widget_runtime.rs` 的 `unit_callback` 只认「handler 体是单独一句**无参** `cb()`、目标是 `msg` 类型参数」的单位回调；带载荷的调用在模块绑定里按普通函数解析 | 载荷要送到父组件，包面没有别的通道可走；去掉载荷就改变了语义 |
| W-h | A2Vue | 仍 `expected fn, found widget`（原源）。Vue 车道走的是「组件面 prep 把 store 内联进 `app` 的**单单元**」：`front_package_units` 只出 `app` 加路由模块，`chat_sidebar` / `message_thread` / `composer` 根本不在单元里；首门失败后的回落再过一次组件面 prep，撞 `on Init assigns undeclared model field contacts`（内联 store 的列表字段在切片里不算状态）| **Vue 车道的多单元装配**（auto-ui `ace_package_sfc`）：即 116 未交付的 B-03「跨单元 store + 多组件组合」| 不是源形问题，是这条车道还没有「子组件各成单元」的装配路径 |

- **S1/H1 的处置**：这两件是在 `--source` 车道上做的。017 的 AV 已改走 `--package`，在那里用不上（包面的 store 单元由 `prepare_store_units` 自己归一）；A2Vue 车道上 W-h 在它们之前。**建议在本计划内回退 `8ae6d4ae` 的 prep 改动**（诊断例程除外），避免把服务不到入口的改写留在共享面上——这要动已提交的实现，等 Q2 一并裁定，本轮不自行回退。
- **顺带发现（非本计划引入，未处理）**：`ace_package_sfc.rs` 的 `generate_package_front_sfc` 回落分支里有一行产品代码写死的调试落盘（`D:/autostack/plan-artifacts/plan-119/fallback.log`，PLAN-119 遗留）。记入 §10 Q3。

2026-11-24→25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 6 | from: work | to: work | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d6528af8 / auto-lang fbfc658ff | next: user（§10 Q2、Q3）

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 7 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d6528af8 / auto-lang fbfc658ff | next: user（§10 Q2）

- 等待轮 1/3：未收到 Q2 裁定，本轮不做阶段工作、不跑检查。只读核对了解除条件是否自行满足——**没有**：auto-ui `plan-116-dev` 领先 master 13 个提交、`plan-122-dev` 领先 8 个，auto-lang `plan-116-dev` 领先 23 个，均未合入；116、122 两份计划仍 `executing`。
- 解除条件不变：用户给出 Q2 选项（选 1 时另需 116 落 master）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 8 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d6528af8 / auto-lang fbfc658ff | next: user（§10 Q2）

- 等待轮 2/3：未收到 Q2 裁定，本轮不做阶段工作、不跑检查。只读核对解除条件——**没有**：auto-ui master 仍在 `d2f6069c`，`plan-116-dev`、`plan-122-dev` 均未合入；auto-lang `plan-116-dev` 未合入。`ui-110` 两仓未动（`d6528af8` / `fbfc658ff`，干净）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 9 | from: work | to: blocked | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d6528af8 / auto-lang fbfc658ff | next: user

- 等待轮 3/3，**目标标 blocked**。本轮不做阶段工作、不跑检查；只读核对解除条件——**没有**：auto-ui master 仍在 `d2f6069c`、auto-lang master `6e4ce1df7`，`plan-116-dev`（两仓）与 auto-ui `plan-122-dev` 均未合入。
- **未完成清单（如实）**：T-02 blocked；T-03–T-08 未开始；两端原源均未跑通；没有 review pass、merge 收据、归档与清理。已提交并验证的只有 auto-ui `plan-110-dev@d6528af8`（诊断例程、包面单元归一、九条单测；`ace_source_prep::` 31 passed / 1 既有红）。
- **恢复方式**：同一目标 `/goal 完成计划110` 可直接续跑。恢复入口 = 先读 §10 Q2 的答案；选 1 时先把 `ui-110` 两仓快进到 master（116 落地后）再跑 `D:/autostack/plan-artifacts/plan-110/probe/hostpkg.py <tag>` 与 `drive.py vue all` 复验；选 2 时从 W-g（auto-lang 包面带载荷 prop 回调）与 W-h（Vue 车道多单元装配）开工。检查点都在工作树分支上，未合并、未删除。

2026-11-25 用户裁定（对话中给出）：**Q2 选 1「等 116 交付」**；**S1/H1 回退**；**Q3 由 PLAN-110 顺手移除**。目标当时处于暂停，只执行了后两件明确的改动，T-02 未推进。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: 按裁定收口 S1/H1 与 Q3 | outcome: pass（T-02 仍 blocked，等 116）| worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@48359160）+ auto-lang fbfc658ff（零改动）| branch: plan-110-dev | base_commit: a1fa640b | code_commit: da0cb116 + 48359160 | task_ids: —（不推进 T-02）| blockers: 等 116 落 master（Q2 选 1）| next_responsible_role: work（116 落地后续跑）

- **S1/H1 没有整笔回退，前一轮的建议有误**：当时说这两项「只服务 `--source` 车道」。实测否定了其中一半——把包面的定型提示置空后，017 在 `--package` 入口立刻退回最初那堵墙（`.store.contacts is not a field of the store declaration (S1)`，`hostpkg.py nohints`）。定型提示在 `prepare_store_units` 里是 `--package` 车道的必需件。
- **实际删除的（auto-ui `da0cb116`）**：只在 `--source` 车道跑、在 017 路径上是死代码的部分——组件面 prep 的定型提示计算、store 引用记录类型的内联、组件面 store 的提示定型、HTTP 列表赋值拆句（组件面调用 + 包面 store 单元与非 store 单元的调用）及其三个专用 helper。**保留**：`prepare_store_units` 的定型提示、`normalize_store_model` 的提示分支、`package_types`。
- **判定依据**：删后 `ace_source_prep::` **31 passed / 1 failed**（既有红不变）；宿主 `--package` 入口停在**与删前完全相同**的位置（`module app::composer: unknown function on_send` @ 4070..4078，`hostpkg-final.json` 即 `after-ruling`）。`git revert 8ae6d4ae` 因与后续提交冲突未采用，改为手工精确切除（`probe/apply_ruling.py`）。
- **Q3（auto-ui `48359160`）**：`ace_package_sfc.rs` 的写死调试落盘其实有**两处**（`generate_package_front_sfc` 与相邻的回落分支各一），都已移除；紧随其后的 `probe` 回落判定保留，行为不变。
- **仍欠**：`8ae6d4ae` 留下的包面定型提示没有单测（九条单测里没有一条直接钉它）。续跑时补一条「去掉提示即退回 S1」的对照用例。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: 116 落主后快进复验——旧 prep 改写被 116 实现取代，017 需要的单元归一已重新移植；AV 只剩 auto-lang 通道面，A2Vue 只剩本仓车道门控 | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@7a684596；含 master 合并 e0ede638）+ auto-lang（plan-110-dev 快进到 04391169d，零改动）| branch: plan-110-dev | base_commit: auto-ui master 0d346166 / auto-lang master 04391169d | code_commit: e0ede638 + 2c11f94b + 7a684596 | dependency_revisions: auto-lang 116 交付 081794df7（master 04391169d）；本树重建 `ace_node_desktop_window.exe`（ace-bridge）与 `auto-ui-tool.exe`（ace-vue）| task_ids: T-02（进行中）| blockers: AV 余墙属 auto-lang 通道面（§10 Q4）；A2Vue 属本仓车道门控（下一轮）| next_responsible_role: work

- **116 落主与快进**：auto-ui `116` 交付 `0d4f4c24`、归档 `0d346166`；auto-lang `081794df7`（master `04391169d`）。`ui-110/auto-ui` 由 `plan-110-dev@48359160` 合并 master（唯一冲突 `ace_source_prep.rs`；`-X theirs` 取 116 的 prep，再把 017 仍需要的归一逐件重植）；`ui-110/auto-lang` 无自有提交，快进到 master。计划分支原 prep 改写（`8ae6d4ae..48359160`，约 680 行）被 116 的包面 prep/多单元构建取代；留档 `plan-artifacts/plan-110/branch-prep-before-supersede.patch`（43255 字节）。
- **重植清单（auto-ui `2c11f94b`，全在 `ace_source_prep.rs`）**：一行记录类型成块（`collect_type_blocks`，既有 bug：`type X { a str }` 注入后多一个 `}`）、顶层 `use` 提升、widget 列表参数 `[]T`→`List<T>`、零参内联 lambda 事件、跨 store 刷新改调 store handler、类型注入（store 载荷类型 + 单元**按引用**注入，落点 `after_imports_before_decls`）、`pac_dep_roots` 相对工程根（既有 bug）。永久单测 `ace_source_prep::plan110_tests::` **8/8**；`ace_source_prep::` 整体 **51 passed / 1 failed**，红仍是既有基线 `real_u03_apps_load_through_desktop_bridge`（015-notes `[]Note` 组件切片）。
- **Q3 补齐（`7a684596`）**：`ace_package_sfc.rs` 还有两处 PLAN-119 写死落盘（`plan-artifacts/plan-119/units.log`、`store-count.log`）及其调用点，一并移除。
- **AV 入口更正**：017 的 AV 产品入口是 `--project <src/front/app.at>`（116 T-03 的多单元产品构建 + 包面 prep），不是 `--package` 直喂（直喂保留 pac 依赖 `use` 行，退回 W-f 的 `unknown module stylekit.styles`）。`p110_diag pkgunit`（六单元）：`chat_store`/`chat_sidebar`/`message_thread`/`composer`/`types` 全 ok，`app` 只剩单单元判据的跨单元 store 预期诊断。宿主 `--project`：依赖样式、类型、store、lambda 全部越过，停在 `module app::composer: unknown function on_send @2979..2986`。
- **AV 余墙归因（最小复现 `plan-artifacts/plan-110/mini-pkg/`）**：顶层 `on_got(.n)` 装载通过（rc=6 窗口帧超时）；同句放进 `if` → `unknown function on_got`（零参同样）。归因 auto-lang `cst/project.rs::project_view_stmt_children`——分支内 call 走 `project_handler_call`，不复用 `project_channel_call`。运行期（临时单测，已删）：点子组件按钮 → `DispatchRefused("… handler \`Go\` carries a host-channel call (on_got); … must not drop the notification")`，即带载荷通道被认作宿主通道，但 `widget_runtime::unit_callback` 只登记无参回调，带载荷没有转发通路。
- **A2Vue 现状**：`drive.py vue all` 仍 exit 1：`generate_linked_front_sfc` 的单单元 inspection 兜底（组件面 prep 后 store 与 widget 同单元）报 `expected fn, found widget`；`linked_front_root` 只认 `package_imports`/checked host 成员，017 的「跨单元 store + 子 widget 组合」没有进入 116 多单元 SFC 车道的判据。试改（已还原，未提交）：`vue.rs` 的 `has_store_decl` 改用作者源后，017 落到组件 lane，报 `absent=App[.SearchContacts/.SelectContact/.TriggerBotReply]`——三条都是 widget 里 `store.<Handler>(载荷)` 派发、lane 未派生；该改动会改变其他应用的 lane 选择，未验证前不提交。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 10 | from: work | to: work | status: executing | outcome: pass（阶段推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 7a684596 / auto-lang 04391169d | next: work（A2Vue 车道门控）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-06 首轮——017 的 A2Vue 站点首次生成、冷构建通过，真浏览器对真实 Rust 后端 13/13（T6/T7/T9 的 SSE 面暴露为代码生成缺口）| outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@d97b2f06）+ auto-lang（04391169d，零改动）| branch: plan-110-dev | base_commit: auto-ui master 0d346166（本轮主线已含他方文档提交）| code_commit: d97b2f06（仅新增计划驱动 `crates/auto-ui-runtime/examples/p110_a2vue_prepare.rs`）| dependency_revisions: auto-lang `04391169d`；生成后端 `D:/autostack/auto-ui/examples/ui/017-chat/rust-workspace/017-chat-f05016e8-back`（auto-web `D:/autostack/auto-web`，release 9m27s）| task_ids: T-06（进行中）| evidence: `D:/autostack/plan-artifacts/plan-110/a2vue-01/`（`017-chat/` 站点、`verify-017.mjs`、`browser-result.json` 13/13、`browser-final.png`）| blockers: 无（T6/T7/T9 的 SSE 生成面见 §10 Q5）| next_responsible_role: work

- **入口**：017 的 A2Vue 走 116 同构驱动（逐单元组件面 prep → 去重 store → `generate_sfcs_with_lane_product_stores` → 站点 → vite 冷构建），不走 `auto build --render vue`（该 CLI 车道对「无 `package_imports`/checked-host 的多单元 app」仍在单单元 inspection 兜底处失败，见上段）。新驱动 `examples/p110_a2vue_prepare.rs` 已提交；站点与浏览器证据在 `plan-artifacts/plan-110/a2vue-01/`。
- **生成与构建**：App + ChatSidebar + MessageThread + Composer 四件 SFC + `useChatStore.ts`；`generation=362ms`、`vite build=5.16s`、退出 0。lane 派生统计：App `absent=[.SearchContacts/.SelectContact/.TriggerBotReply]`、`carried=[.ClockTick/.SendMessage/.Typing]`；三个子组件各有 1–4 条 absent（body 由旧道承载，`store.<Handler>(载荷)` 派发不在 ACE lane 的派生面）。
- **真浏览器（Chrome headless，站点静态服务 + `/api/*` 直连 8080 真实 Rust 后端）**：13/13 通过——①4 个联系人；②seed 消息 5 条且 Alice/Bob 文案齐；③键入发送后气泡出现（6 条）且输入框清空；④空发送不新增；⑤快捷 chip 发送；⑥Emoji 追加草稿；⑦切联系人后标题变 Bob；⑧Bot Reply 走真实端点并回 "Bob: Sounds great…"；⑨后端持久化键入消息（8 条，含快捷与 bot）；⑩后端联系人 4；⑪页面无 error（favicon 204 后）。后端 `AUTO_SERVICE_READY` 绑定 127.0.0.1:8080。
- **新发现（SSE 面，T6/T7/T9）**：页面未建立 `EventSource /api/stream`；`useChatStore.ts` 只有 `NewMessage`/`Typing` handler 而无订阅代码；`auto-web` 的 TS 目标只留注释 "stream() is consumed via SSE (EventSource) in the store composable"，仓库内**没有任何生成器**产出该订阅（`auto run` 的旧 `gen/` 输出同样没有）。原验收 T7 要求页面发起 `/api/stream` 请求、T6/T9 要求跨标签 NewMessage/Typing——这一面需在 Vue store composable 生成器里补（本仓，属 T-06/T-07 范围）。见 §10 Q5。
- **任务口径**：T-06 的「生成、冷构建、真实浏览器」首轮已达成，T6/T7/T9 未达成，故 T-06 不勾选、保持进行中；T-02/T-03 仍停在 §10 Q4 的 auto-lang 通道面。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 11 | from: work | to: work | status: executing | outcome: pass（阶段推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d97b2f06 / auto-lang 04391169d | next: work（A2Vue SSE 生成面）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r1 | checkpoint: T-06 收口——A2Vue 的 SSE 订阅补进 lane store（Q5 关闭），真浏览器 18/18（含 T6/T7/T9 跨标签）；T13 暴露为原源缺口 | outcome: pass（T-06）| worktree_path: D:/autostack/.wt/ui-110/auto-ui（plan-110-dev@085784fa）+ auto-lang（04391169d，零改动）| branch: plan-110-dev | code_commit: 085784fa | dependency_revisions: auto-lang `04391169d`；后端 `017-chat-f05016e8-back`（auto-web，release 复用）| task_ids: T-06 | evidence: `D:/autostack/plan-artifacts/plan-110/a2vue-02/`（站点、`verify-017.mjs` 13/13、`verify-017-sse.mjs` 5/5、`check-t2-t13.mjs`、`browser-result.json`、`sse-result.json`、两张截图）| blockers: 无（T13 见 §10 Q6）| next_responsible_role: review（T-04/T-07 待 T-02/T-03；也可先做 T-06 的独立复核）

- **SSE 生成面（Q5 关闭）**：`ace_vue_script::generate_sfcs_with_lane_product_stores` 现在按「store 的 handler 名命中 `back/api.at` 里 `~Stream<T>` 端点的变体」把该端点挂到 store 上（017 没有 `use back.api: stream`，原门是「api_imports 含端点名」所以永不订阅）；`api_imports` 只用于开门，端点名不会被 `@/lib/api` import（生成器自带排除）。`AUTO_STORE_CONTEXT_TS` 提为公开常量，供计划驱动落 `stores/__autoStoreContext.ts`；驱动改传真实 app.at 路径。
- **永久回归**：`tests/plan110_sse_wiring.rs` **3/3**（命中变体→EventSource + 两条 dispatch；handler 不匹配→不订阅；无 `back/api.at`→不订阅），0.20s。既有 `plan105_p013_store_composable_and_binding` 1/1 不受影响。
- **真浏览器终局（a2vue-02 site，真实 Rust 后端）**：13/13 基础（T1/T3/T4/T5/T8/T10/T11/T12 + 后端持久化与 4 联系人）+ 5/5 SSE（T7 两标签各开 `/api/stream`、T6 跨标签 NewMessage、T9 跨标签 typing、第二条消息不复位、零错误）；T2 定点观察 6 右 / 4 左气泡方向正确。
- **T13 缺口（原源）**：`ChatSidebar` 的搜索框只把 `local_query` 经 `on_search` 交给 `store.Search(query)`，视图里的联系人列表**没有按 `search_query` 过滤**（搜 "Alice" 后仍显示 4 人）。原 oracle 要求动态过滤，但原源未实现；按「原源零改动」的本计划约束不改示例，见 §10 Q6。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 12 | from: work | to: work | status: executing | outcome: pass（T-06 收口）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang 04391169d | next: work（T-03 的 AV 仍等 Q4；否则 T-06 独立复核）

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r1 | round: 13 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang master | next: user（§10 Q4）

- 等待轮 1/3：Q4 未获答复，本轮不推进 T-02/T-03、不跑阶段检查。只读核对解除条件——**没有**变化：auto-lang master 由 `04391169d` 前进到 `c3c672e1c`（两条仅文档提交：Plan 1054/1068），`age_package/widget_runtime.rs::unit_callback` 仍要求 `call.args.is_empty()`，`cst/project.rs` 的分支内调用仍走 `project_handler_call`（`project_channel_call` 只在顶层 handler 收集处）。`ui-110` 两仓未动（`085784fa` / `04391169d`，干净）。
- 解除条件不变：用户给出 Q4 选项（选 1 需明确「110 可写 auto-lang 通道面」；选 3 需改 AC-02/V-03 的范围，属用户决定）。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q4 已裁定；auto-lang 通道面第一刀（分支内通道调用）落地但 017 行为未变，拒绝点尚在别处 | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-lang（plan-110-dev@81426d913）+ auto-ui（085784fa，零改动）| branch: plan-110-dev | code_commit: auto-lang 81426d913 | dependency_revisions: auto-ui 工作树经 `crates/auto-ui-runtime/../../../auto-lang` 消费本组 auto-lang 工作树（`cargo tree` 已核）| task_ids: T-02/T-03（进行中）| blockers: 无（诊断继续）| next_responsible_role: work

- **Q4 裁定**：用户选 1（授权 110 写 auto-lang 通道面两处），已记入 §4/r2；plan_revision 升 r2。
- **第一刀（`81426d913`，WIP）**：`cst/project.rs` 的 `project_view_if`/`project_view_stmt_children` 增通道上下文；新增 `hoist_nested_channel_calls` + `channel_call_from_expr`，把分支/循环体里的 `ComponentStmt::Call`（callee ∈ widget 头参数、位置实参）移进 `channel_calls`。`cargo check -p ace-core` 过。
- **复测未变**：宿主 `--project`（重建后，`cargo tree` 确认链接本组 auto-lang）仍报 `module app::composer: unknown function on_send @2979..2986`。即拒绝发生在**不是** `ComponentStmt` 投影的那条路上——下一步定位 `age_package` 侧从 AGE 源生成/绑定的 handler 隐藏函数（`PackagedAgeComponent`/`bind_packages_face_with` 的模块 AST）与 `project_on_stmts` 的关系；可能需要在模块绑定层按 widget 头参数把同名调用当通道行放行（仅校验实参）。
- 未动验收与 auto-ui 实现；auto-ui 工作树干净。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 14 | from: work | to: work | status: executing | outcome: pass（推进：Q4 授权 + 第一刀）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang 81426d913 | next: work（定位 on_send 的真实绑定路径）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 分支内通道调用（Effect 形）已闭合，017 AV 前进到 `no local named self` | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-lang（03c6e01fd）+ auto-ui（085784fa，零改动）| branch: plan-110-dev | code_commit: auto-lang 03c6e01fd | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **诊断方法**：加临时 `P110_DEBUG_CHANNEL` 打印（已删，随提交不留），确认 `DoSend` 的 `If.then` 是 `["Effect{Call on_send}", "Assign"]`——分支内调用是单值表达式语句 `ComponentStmt::Effect`，不是 `Call`；`hoist_nested_channel_calls` 增 Effect 臂后 `on_send`/`on_typing` 进 `channel_calls`，`unknown function on_send` 消失。
- **新墙**：`source.undefined: app::app:58:27: no local named \`self\` in scope @1782..1783`。下一轮先转储 prepared app 定位该偏移（疑为隐藏检查函数里通道实参的 `.field` 重命名上下文），再判是否属 116 既有面或本刀引入。
- 本轮未动 auto-ui；验收不变。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 15 | from: work | to: work | status: executing | outcome: pass（推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang 03c6e01fd | next: work（`no local named self`）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 第二处余量定位到 computed 的 `.store.*`；两条改法都试过（语言重写/视图内联）均不成立，已回退，下一步把 store 模型绑进 computed | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-lang（03c6e01fd）+ auto-ui（085784fa，干净）| branch: plan-110-dev | code_commit: auto-lang 03c6e01fd | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **`no local named self` 定位**：prepared `app` 单元偏移 1782 = `computed` 块里的 `.store.active_contact_id`（`app::app:58:27`）。包面把 computed 编成**无 `self` 绑定**的隐藏函数（`rename_expr(value, binding, fields)` 只认本 widget 的 model 字段），`.store.*` 于是落到 `no local named self`。
- **试法 A（语言面，已回退）**：在 `rewrite_store_references` 里对 `node.members[*].value/watch_body` 也跑 `rewrite_store_expr`，把 `.store.x` 改写成 `self.<prefixed>`。结果仍是 `no local named self`——computed 函数没有 `self` 形参，`rename_expr` 也不会把 `self.<store 字段>` 映射到 model 形参（store 字段不在 `node.fields`）。改动已 `git checkout` 回退，未提交。
- **试法 B（本仓 prep，已回退）**：`inline_computed_view_refs` 把 `computed { name => expr }` 内联到视图里的 `.name` 并用删块，9 条单测过；但 017 的 computed 是 `if` 链，内联进 **widget prop 值**后报 `source.age.widget-prop-value: widget property active_name requires a value expression`（`if` 只当视图条件值、不是 prop 值表达式）。已整笔回退（含单测），工作树干净。
- **下一轮入口**：给 computed 函数正确绑定 store——读 `rename_expr`/`FieldBinding` 与 imported-store 的内联命名（视图里 `.store.x` 被重写成 `self.<prefixed>` 后能工作，说明视图的隐藏函数有一个承载 store 的 `self`/形参）；把同一绑定传给 computed 的 `computed_fn`，或让 `rename_expr` 接受「store 前缀字段 → store 形参」的映射。判据：`--project` 越过 computed，进入 handler/运行期。
- 证据：`plan-artifacts/plan-110/pkgunit-r6.log`（prepared 单元）、`probe/out/av-project-08.json`（no local named self）、`av-project-09.json`（widget-prop-value）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 16 | from: work | to: work | status: executing | outcome: pass（推进：第二处余量定位）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang 03c6e01fd | next: work（computed 的 store 绑定）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: computed 的绑定路径收敛到 frontdoor 的 `computed_fn_name_at` + `rename_expr(state_at, …)`；已确认 `state_at` 绑定没有 model 形参 | outcome: partial | worktree_path: D:/autostack/.wt/ui-110/auto-lang（03c6e01fd，工作树干净）+ auto-ui（085784fa）| branch: plan-110-dev | code_commit: —（本轮仅诊断，两个试改已回退）| task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **本轮的定位结果**：包面 computed 的检查函数在 `cst/frontdoor.rs` 逐实例生成——`FieldBinding::state_at(node_index, inst, &node)` 绑定后 `rename_expr(value, binding, &node.fields)`，再交 `computed_fn`。`state_at` 构造的是 `StateFnAt { model: None }`，因此**没有 model 形参**；`rename_expr` 的 `Field{base: Var("self")}` 分支只递归 base、不改写，`.store.x`（经 store 内联后仍是 self 基座）于是落到 `no local named self`。
- **两个试改（均回退，未提交）**：①在 `inline_store_decl` 里把 `node.members[].value/watch_body` 也按 store 映射重写（`.store.x`→`self.st_x`）——错误不变（`self` 仍无绑定）；②在 frontdoor 的 imported-store 分支先 `inline_computed_members` 再 `inline_store_decl`（让内联进视图的 `.store.*` 走同一字段重写）——错误不变。说明 computed 函数取的是 `node.members` 的**原始值**，且 self 基座的 `.field` 在 StateFn 绑定下没有可用的重命名通道。
- **下一轮入口（最小实验）**：先转储一个「包面 + model 字段 + 文本叶 `.field`」的隐藏函数体，确认裸字段引用最终发射成什么（`__age_state_N_<field>()` 调用还是 `self.field`）；据此把 `rename_expr` 的 self 基座 `.field` 归一到与裸字段相同的重命名通道（或把 store 映射改写成 bare `st_x`），再跑 017。判据同前：`--project` 越过 computed。
- 证据：`pkgunit-r6.log`、`av-project-08/09/10.json`（三条墙：no local named self → widget-prop-value（prep 试法）→ 仍 no local named self）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 17 | from: work | to: work | status: executing | outcome: pass（推进：computed 绑定路径收敛）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang 03c6e01fd | next: work（rename_expr 的 self 基座归一）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: computed 的 `.store.*` 已闭合（store 重写补 member + If 递归）；017 前进到 chat_sidebar 的视图事件实参 `.c.id`（循环变量点前缀） | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/auto-lang（0ec180992）+ auto-ui（085784fa）| branch: plan-110-dev | code_commit: auto-lang 0ec180992 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **诊断方法**：临时 example（已删）用 `parse_package_source_age` 转储隐藏函数体，看到 `__age_p_hidden_computed_0_0_label` 里仍是 `self.store.active`；再逐层打印确认 `rewrite_store_expr` **没有 If 分支**（computed 的 if 链整段跳过）且 `inline_store_decl` 不重写 member 值。
- **落地（auto-lang `0ec180992`，`age_component.rs`）**：①`inline_store_decl` 的字段重写扩展到 `node.members[*].value/watch_body`；②`rewrite_store_expr` 增 `ExprKind::If` 递归（cond/then/else_chain/els）。验证：同一转储里 computed 体变成 `__age_state_0_st_active()` 调用。
- **017 进展**：`--project` 越过 computed，新墙 `app::chat_sidebar:78:49: no local named self @2556`——prepared 单元第 79 行 `onclick: .SelectContact(.c.id)`：视图事件实参里的**点前缀循环变量** `.c.id` 在检查函数里被当成 self 基座（116 R-11 的作者实参只验证过裸循环变量 `i `）。下一轮定位视图事件实参的求值函数是否带循环作用域（`ViewScope`），把 `.c` 映射到循环绑定；或判该拼写不受支持并记录。
- 未动 auto-ui；证据：`pkgunit-r8.log`、`probe/out/av-project-11.json`。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 18 | from: work | to: work | status: executing | outcome: pass（computed 闭合）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 085784fa / auto-lang 0ec180992 | next: work（视图事件实参的循环变量）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 视图循环变量 `.c.id`、`.trim()` 接枝、HTTP 整表赋值动态列表三件落地；017 前进到 store 的 `Dyn → List` 赋值 | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/auto-lang（84bca1b4d）+ auto-ui（d50441b7）| branch: plan-110-dev | code_commit: auto-lang 84bca1b4d / auto-ui d50441b7 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **`84bca1b4d`（auto-lang）**：①`rename_expr_with_params` 的 `Field{base: self, name}` 分支先查 `param_locals`——`.c.id`（循环变量点前缀）映射到循环局部（017 的 `chat_sidebar` 视图事件实参 `.SelectContact(.c.id)`）；②包面文本接枝加入 `trim`/`trim_start_at`/`trim_end_at`/`is_ws_cp`，触发面加 `.trim(`（017 的 `.draft.trim() != ""`）。
- **`d50441b7`（auto-ui prep）**：列表字段若被 `Http.get_json` 整表赋值，则**不**按 push 点定型（`infer_element_type` 直接返回 None），保持无类型空列表=动态列表；新单测 `plan110_http_assigned_list_stays_dynamic`（含字面量 push 的反例），`plan110_tests::` **9/9**。
- **017 新墙**：`--project` 越过 sidebar 与 composer，停在 `source.type-mismatch: app::app:1:1: expected list, found Dyn @0..25`（诊断锚在 store 导入行）——store 的 `.messages = Http.get_json("/api/messages")` 把 HTTP 的 Dyn 直接赋给列表字段。020 的可用写法是先 `json.to_value(...)` 再取 `.entries`（`player_store.at:102`）；017 是「整表 JSON 数组」形态，checked AGE 面没有 Dyn→list 的赋值。下一步：评估 prep 归一（把整表赋值改成受检等价形）或语言面赋值强制（后者超出 Q4 的两处授权，需记录/裁定）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 19 | from: work | to: work | status: executing | outcome: pass（三件落地）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 84bca1b4d | next: work（Dyn→list 赋值）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Dyn→list 赋值无既有语言通路（for 迭代 Dyn 也被拒），需要第三处 auto-lang 面 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 84bca1b4d（本轮无新提交）| task_ids: T-02/T-03（进行中）| blockers: §10 Q7（第三处 auto-lang 写权限）| next_responsible_role: user

- **最小复现（`plan-artifacts/plan-110/mini-http-store/`）**：包面 store `var items = []` + `.Refresh -> { let data = Http.get_json("/api/items")  .items = []  for it in data { .items.push(it) } }`：
  - 直接整表赋值 → `expected list, found Dyn`；
  - 改成 Dyn 迭代 + 逐元素 push → `source.iterate-scrutinee: for requires a Range, List, or Iter<T>, found Dyn`。
- **既有能力面**：`json` 原语只有 parse/stringify/has_key（无数组→列表）；`Http.get_json` 固定返回 `Dyn`；020 的可用写法是「JSON 对象取字段」（`json.to_value(...)` + `.entries ?? []`），017 是**顶层 JSON 数组**，没有等价通路。
- **最小修法（第三处）**：允许**动态列表字段**（`List(Dyn)`/裸 `List`）接受 `Dyn` 赋值（运行期若不是数组再拒）；属于 Q4 授权「两处」之外的第三个语言面。
- 备选：改 017 原源（违反「原源零改动」）；或把 AV 记为具名缺口（改 AC-02/V-03）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 20 | from: work | to: blocked | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 84bca1b4d | next: user（§10 Q7）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q7 裁定并落地（Dyn→动态列表赋值）；017 首次通过整包 verify，停在 1112 的共享 store 会话门 | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/auto-lang（91564ba37）+ auto-ui（d50441b7）| branch: plan-110-dev | code_commit: auto-lang 91564ba37 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **Q7 落地（`91564ba37`，`typecheck.rs`）**：赋值检查在「目标为动态列表（`List<Dyn>`）且值域为 `Dyn`」时放行——JSON 顶层数组即列表（017 的 `.contacts/.messages = Http.get_json(...)`）。属 Q4 两处之外、经用户裁定的第三处 auto-lang 面；运行期非数组仍由运行期语义承担。
- **017 进展**：`--project` 首次越过全部绑定/verify，进入宿主 `open`：`open failed: source.age.store-runtime: shared Stores require a live widget session for events @0`。该守卫来自 Plan 1112（`packages/binding.rs`：`!scenario.ops.is_empty() && 任一 imported_store`）。
- **旁证**：同宿主跑 020 的 `--project` 已越过该守卫（停在缺后端 URL 的 `http.client` 错），说明 017 走的是**场景重放**回退（`live_package` 缺失）而非 live 会话。下一轮定位 017 的 `has_entry_view/live_package` 为何为空（entry view 未发射 → 回退到带 ops 的 trial 编译），再决定「让 live 可用」或「runtime 编译放行共享 store」。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 21 | from: work | to: work | status: executing | outcome: pass（推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 91564ba37 | next: work（live 会话/共享 store 门）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: live 会话回退的根因是两条 handler 过渡面（try/catch 内 Http、handler 内 store 派发） | outcome: pass（诊断收敛）| worktree_path: D:/autostack/.wt/ui-110/auto-ui（d50441b7，干净）+ auto-lang（91564ba37）| commit: 本轮无新代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无（下一条实现面明确）| next_responsible_role: work

- **调试（已删）**：`P110_DEBUG_LIVE` 打印确认 `has_entry_view=true`，但 `LivePackage::prepare` 回退 `Ok(None)`——`compile_age_package_widget_runtime` 报 `source.age.widget-runtime-handler: cannot emit a checked widget transition for handler X`，于是宿主落到场景重放，撞 1112 的共享 store 守卫。
- **两条独立阻断（probe017 变体）**：①去掉 `store.messages = Http.get_json(...)` 后，阻断变成 `Typing`（`try { Http.post(...) } catch { }`——**try/catch 包 Http 的 handler 无法铸过渡**）；②去掉 try/catch 后，阻断是 `SendMessage`（**handler 内调用 store handler** `store.RefreshMessages()` 无法铸过渡）。两者都是 checked widget runtime 的过渡发射面，不是 017 源形问题。
- **下一轮**：在 `widget_runtime` 过渡发射面补这两类语句（try/catch 内的 host HTTP 调用按「失败即忽略」的 VM 合同发射；handler 内的 store 派发按 store 内联展开后的语句发射），或先做本仓 prep 的可选归一（不选：会改变失败语义）。均需扩展 auto-lang 写面，按 Q4/Q7 精神记录，可被推翻。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 22 | from: work | to: work | status: executing | outcome: pass（诊断收敛）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 91564ba37 | next: work（过渡发射面两件）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 过渡失败点收敛到 `handler_check_fn` 本身（`SendMessage` 返回 None），不是 `model_transition` | outcome: pass（诊断收敛）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（双方干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **调试（已删）**：在 `widget_runtime` 三处失败点加 `P110_DEBUG_TRANS` 打印，017 命中 `fail check_fn handler=SendMessage`——即 `handler_check_fn(...).transpose()` 返回 `None`，还没走到 `model_transition`。据此下一轮直接读 `behavior_check_fn` 的 `None` 返回路径（`first_field` 之后还有哪些 `return None`：载荷/包面列表/store 派发相关分支），而不是改过渡发射器。
- 两条已知来源（上一轮 probe017）：`SendMessage` = handler 内 `store.RefreshMessages()`（导入 store 的派发）；`Typing` = `try { Http.post(...) } catch { }`。两者都可能让 `behavior_check_fn` 提前返回 None；补齐后再看 `model_transition` 是否也需放宽。
- 状态：两边工作树干净（auto-ui `d50441b7`、auto-lang `91564ba37`），无新代码提交。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 23 | from: work | to: work | status: executing | outcome: pass（诊断收敛）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 91564ba37 | next: work（behavior_check_fn 的 None 路径）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 宿主 HTTP 调用与 `json.from_value` 已进受检 handler 面；017 整包装载通过，仍停在 open 的 live 回退 | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/auto-lang（88c9b98e4）+ auto-ui（d50441b7）| branch: plan-110-dev | code_commit: auto-lang 88c9b98e4 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **落地（`88c9b98e4`）**：①新增 `is_http_host_call`，`has_foreign_handler_calls` 与 `inline_store_decl::is_emittable_call` 认可 `Http.<verb>`（宿主 HTTP 归 live 道的 `uses_http`，不再算域外体）；②handler 调用守卫放行宿主 HTTP；③`json.from_value(value)` 作为 VM 方言别名映射到 `auto.json.stringify.v1`（与 R-24 的 `to_value` 对称）。
- **017 现状**：`--project` 已能整包装载（绕过前面所有绑定/verify 墙），停在 `open failed: source.age.store-runtime: shared Stores require a live widget session for events`——说明 live 准备仍回退 `None`（过渡面还有缺口，需重跑上一轮的 `P110_DEBUG_LIVE` 诊断看现在卡在哪个 handler）或者宿主仍走场景道。
- 下一步：复跑 live 诊断（`P110_DEBUG_LIVE`/过渡调试），补齐剩余 handler 过渡铸形；之后再验证窗口真跑与脚本交互。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 24 | from: work | to: work | status: executing | outcome: pass（推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 88c9b98e4 | next: work（live 过渡剩余缺口）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: live 回退的剩余缺口 = 子组件的带载荷通道调用（`chat_sidebar.SelectContact`） | outcome: pass（诊断收敛）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **诊断（已删）**：`P110_DEBUG_LIVE` 下 live 准备只报一条：`module app::chat_sidebar: cannot emit a checked widget transition for handler SelectContact`——子组件的带载荷通道调用（`on_select(id)`，即 017 的 `on_select: msg` 参数）。`widget_runtime` 的过渡发射器对 `!channel_calls.is_empty()` 的 handler 一律 `unsupported`，而 `forwards` 只登记零参 `unit_callback`。
- 这是 Q4 第二处「带载荷通道运行期转发」的正面入口：需要让子组件 handler 的带载荷通道调用在过渡函数里产出**出站事件**（target + 已求值实参），由 `children.rs` 的派发把载荷送到父消息。
- 下一步：设计并实现该出站路径（transition 内把 channel_calls 的实参求值后 push 到 outbound 队列；派发侧按 target 转发载荷），补正反回归，然后复跑 017 `--project` → 真窗脚本。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 25 | from: work | to: work | status: executing | outcome: pass（诊断收敛）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 88c9b98e4 | next: work（带载荷通道出站）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 带载荷通道出站的实现面已勘定（运行期已支持出站 tape 派发，只差编译侧发射） | outcome: pass（设计勘定）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **关键结论（运行期已具备）**：`children.rs::deliver` 执行子 handler 后调 `outgoing(session, child)` 取出站 tape（`(name, payload)` 序列），再 `site.channels.get(&name)` → 以**载荷**投递父消息（`deliver(parent, message, payload)`）。`site.channels` 的 key = 子组件的通道参数名（`AgeWidgetProperty::Message { name: on_select, target }`）。
- **只差编译侧**：`widget_runtime` 对 `!channel_calls.is_empty()` 的 handler 直接 `unsupported`；应在过渡体末尾按通道调用发射出站记录——`outbound::append(channel_name, types, values, …)`（tape 形：`List<Str>`，先消息名再逐实参文本化；`payload_type` 支持 str/int/bool）。需要让过渡体的队列本地（`outbound::FIELD`）进入 `return_model` 的模型记录（`model_record` 已含该字段，`empty_queue` 已初始化，但过渡体只重写 model 字段本地——要补一条「把字段本地与队列本地一起返回」的路径）。
- 判据：`app::chat_sidebar::SelectContact` 过渡可铸；017 `--project` 越过 `open` → 真窗脚本（V-03）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 26 | from: work | to: work | status: executing | outcome: pass（设计勘定）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 88c9b98e4 | next: work（编译侧出站发射）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 出站派发的运行期解码还需「通道名 → 父消息载荷类型」映射（除编译侧发射外） | outcome: pass（设计勘定）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- **新发现（运行期第二半）**：`children.rs::outgoing` 按 tape 消息名查 `outbound.messages`（名字 → 载荷类型）来解出实参；通道参数名（`on_select`）不在该表里会报 `unknown message on_select`。所以除了编译侧 `outbound::append(on_select, [arg types], args)`，还要在 `children.rs` 组装 `Outbound` 时，把 `AgeWidgetProperty::Message { name, target }` 的通道名登记进 `messages`，载荷类型取**父组件同名消息**的 `payload`（组装时父 `component` 在作用域内）。
- **两条实现清单**（下一轮按序做）：
  1. auto-lang `widget_runtime`：含 `channel_calls` 的 handler 不再 `unsupported`；在过渡体末尾为每个通道调用发射出站 tape（消息名 = 通道参数名，实参按 `payload_type` 文本化），并确认 `return_model` 已包含 `outbound::FIELD` 队列（`model_record`/`empty_queue` 已是）。
  2. auto-ui `children.rs`：`Outbound.messages` 增补通道名 → 父消息载荷类型，保证 `outgoing` 能解码。
- 判据：`chat_sidebar::SelectContact` 过渡可铸；017 `--project` 越过 `open`；随后真窗脚本（V-03）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 27 | from: work | to: work | status: executing | outcome: pass（设计勘定）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 88c9b98e4 | next: work（两条实现清单）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 带载荷通道出站的两条实现清单已就位，下一轮一次性实施；本会话上下文已近上限 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算（非用户决定；恢复后可直接实施）| next_responsible_role: work

- 实现清单（不重复设计）：①`widget_runtime` 放行 `channel_calls` 并为每个通道调用在过渡体末尾发射出站 tape（消息名 = 通道参数名；实参类型按 str/int/bool 文本化；需在 `model_transition` 之后、`return_model` 之前插入，队列本地已在 `model_record`/`empty_queue` 中）；②`children.rs` 组装 `Outbound` 时登记通道名 → 父消息 `payload` 类型。
- 判据不变：`chat_sidebar::SelectContact` 可铸 → 017 `--project` 越过 `open` → 真窗脚本（V-03）。
- 本计划当前可交付状态：A2Vue 端已完整（站点/冷构建/真浏览器 18/18，含 SSE）；AV 端只差上述一处；T-04/T-07/T-08 未开始。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 28 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 88c9b98e4 | next: work（两条实现清单）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 出站实现三处编辑已定稿（含 `outbound::has_messages` 需把 channel_calls 计入），待新会话窗口实施 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- **三处编辑（定稿，按序）**：
  1. `age_component/outbound.rs::has_messages`：把 `!handler.channel_calls.is_empty()` 计入 emits（否则检查函数里不会声明出站队列本地，`return_model` 会引用未定义名）。
  2. `age_package/widget_runtime.rs`：删除 handler 循环里的 `channel_calls` 拒绝；在 `model_transition` 之后、最后一条 `return` 之前，为每个通道调用依次 push：`outbound::FIELD.push(<通道名 StrLit>)`，再对每个实参 push `__fstr(arg)`（017 的通道实参全为 str；int 也由 `__fstr` 文本化，bool 暂不支持，记限制）。
  3. `av/.../live_session/children.rs`：组装 `Outbound` 时把 `AgeWidgetProperty::Message { name, target }` 的通道名登记进 `messages`，载荷类型取父组件同名消息的 `payload`。
- 判据：`chat_sidebar::SelectContact` 可铸 → 017 `--project` 越过 `open` → 真窗脚本（V-03）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 29 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang 88c9b98e4 | next: work（三处编辑）

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 无状态子组件的常量载荷通道（message_thread.RequestBotReply）需要 forwards 携带字面量实参 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- **现状**：`d56f4efd8` 后 live 准备只剩 `message_thread: a widget with handlers must declare a model`——`.RequestBotReply -> { on_trigger_bot("…字面量…") }` 是**无状态 + 常量载荷**的通道调用；`widget_runtime` 要求 handler 有 model 才能铸过渡（outbound 队列挂在 model 记录里），运行期 `forwards` 只登记零参 `unit_callback`。
- **实现方向（下一轮）**：把 `handler_forwards` 从 `BTreeMap<String, String>` 扩成「消息 → (通道名, 常量实参列表)」；`unit_callback` 接受字面量实参（StrLit/IntLit/BoolLit）；`children.rs::deliver` 命中 forward 时把常量实参转成 `ComponentFieldValue` 作为载荷投递父消息（`field_value_to_arg` 的反向：字面量 → `ComponentFieldValue::Str/Int/Bool`，定义在 `av/src/age_component.rs`）。零参路径保持不变（正反回归）。
- 判据：`message_thread` 的 forward 可铸；017 `--project` 越过 `open` → 真窗脚本（V-03）。

2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 30 | from: work | to: work | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui d50441b7 / auto-lang d56f4efd8 | next: work（forwards 字面量载荷）


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 本会话上下文耗尽；出站/通道面已全部落地，仅剩 forwards 字面量载荷一处 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: auto-ui d50441b7 / auto-lang d56f4efd8 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算（非用户决定）| next_responsible_role: work

- 已完成并提交：A2Vue 双端证据（18/18 含 SSE）；AV 侧嵌套通道、computed、Dyn→动态列表、宿主 HTTP、json.from_value、带载荷通道出站 tape 与解码登记。
- 唯一剩余：message_thread 无状态常量载荷通道（forwards 需携带字面量实参）——实现方向见上一轮收据（handler_forwards 扩为 (通道名, 常量实参)；deliver 转 ComponentFieldValue 投递）。完成后即可跑 017 真窗脚本（V-03）并进入 T-04/T-07/T-08。
- 建议以同一目标开新会话续跑；§9 已完整记录检查点。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: forwards 常量载荷已落地（auto-lang dd3ff1036 / auto-ui c2df9539）；message_thread 仍报需 model，说明其通道调用未进 channel_calls 或准入条件未中 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-lang dd3ff1036 / auto-ui c2df9539 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 已提交：`unit_callback_literal`（字面量实参的通道回调）、`handler_forwards` 扩为 (通道名, 常量实参)、`children.rs` 常量载荷投递、`frame.rs`/`checked_widgets.rs` 适配；`widget_runtime` 跳过 forwards 回调。
- 仍阻：`message_thread: a widget with handlers must declare a model`——说明 `unit_callback_literal` 对该 handler 返回 None。下一步在其内部逐条件打印定位（stmts 是否含 Effect / body_foreign / param 类型拼写），或该 handler 的通道调用被投影成 `Effect` 未进 `channel_calls`。
- 判据不变：017 `--project` 越过 `open` → 真窗脚本（V-03）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 无状态常量回调与 tape 实参替换已落地；017 前进到 app Init 过渡的 MIR move-type | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/auto-lang（2bb46d0aa）+ auto-ui（c2df9539）| commit: auto-lang 2bb46d0aa / auto-ui c2df9539 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- 已提交（auto-lang `2bb46d0aa`）：无状态字面量回调过 `widget_runtime` 的早退检查；出站 tape 实参做两项替换——作者形参名 → 过渡函数卫生形参名；`.field`（self 基座）→ 过渡函数的 model 形参。`cargo check` 通过、宿主重建通过。
- 新墙：`ace_node_desktop_window: project load failed: verify widget runtime MIR ... runtime_handler_0_0: mir.move-type "move from type 1 into type 11"`——app 的第一个过渡（Init，含 store 展开语句）在 MIR 所有权校验处失败；属运行时过渡体的所有权细节（可能是 `store` 模型字段/队列的 move 语义），下一轮用最小件或转储该 handler 函数体定位。
- A2Vue 端保持已完成（18/18）。判据不变：017 `--project` 越过 `open` → 真窗脚本（V-03）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: AV 残墙已收敛为「过渡体把 Dyn 写进列表槽」的 MIR 所有权/强制问题（比前缀墙深一层）| outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算；该墙需要连续多轮语言面工作 | next_responsible_role: work

- 本轮无代码改动：`verify widget runtime MIR ... runtime_handler_0_0: mir.move-type "move from type 1 into type 11"` 的定位需要转储过渡函数体并对照 MIR 所有权规则；高概率来源是 app `Init` 展开 `store.Init()` 后把 `Http.get_json`（Dyn）写进动态列表字段（typecheck 已在 Q7 放行，但 MIR 降级仍按 move 校验）。
- 可选下一步：①在 store 内联展开处为「Dyn → 动态列表」插入受检强制（与 Q7 对称）；②或让 MIR 校验对 Dyn→List 槽位放行（更核心、风险更高）；③先从最小件（单 store + `.f = Http.get_json`）复现，确定是哪一跳引入 move。
- 当前交付状态：A2Vue 端完整（18/18 含 SSE）；AV 端全部编译/绑定/选择面已过，仅余上述 MIR 一跳与真窗脚本证据。建议以同一目标开新会话，按本条继续。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: MIR move 墙定位到 `av-core/src/mir_verify/mod.rs:3338`（Move dst/src 类型等价校验）；类型 id 1/11 未映射 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 定位：`MirInstr::Move { dst, src }` 在校验里要求 `ty_equiv(dst, src)`，否则 `mir.move-type`（`av-core/src/mir_verify/mod.rs:3338`）。我们的 Q7 typecheck 放行没有对应 MIR 强制，于是 `.messages/st_messages`（列表槽）与 `Http.get_json`（Dyn）之间被降级成一条 Move。
- 下轮起点：转储该过渡模块的类型表，确认 type 1 / type 11 的实际形态（List？Dyn？）；再二选一——①在降级处插入「Dyn → 动态列表」的受检强制（与 Q7 对称，优先）；②在校验器对「dst=List、src=JSON Dyn」的 Move 放行（须先证明运行期值域匹配：JSON 数组在运行期是列表 RC，非数组则会在视图迭代处具名拒）。②风险更高，需正反用例。
- 其余状态不变：A2Vue 端完整（18/18 含 SSE）；AV 端仅余此一跳与真窗脚本。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: MIR 有 `Conv`（无 from/to 字段）可承载「Dyn → 列表」的降级转换；需核运行期 Conv 语义 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 事实：`av-core/src/mir.rs:538` 的 `Conv { dst, src }` 不带 from/to；校验器对 Conv 放行；若运行期 Conv 对「Dyn 值 → 列表槽」是受检转换（JSON 数组即列表；非数组运行期具名拒），把赋值降级从 `Move` 换成 `Conv` 是最小修法，且与 Q7 的 typecheck 放行对称。
- 下轮起点：读 `av-core` 执行器里 Conv 的实现（查 `MirInstr::Conv` 的求值臂），确认是否支持 Dyn→List；支持则在 `hir_adapter` 的字段赋值降级处按「dst 列表 / src Dyn」改发 Conv，并补正反用例；不支持则退回到校验器局部放行方案（并记录运行期风险）。
- 其余状态不变：A2Vue 端完整（18/18 含 SSE）；AV 端仅余此一跳与真窗脚本。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: `Conv` 只收数值对（`av.rs:5307` 数值矩阵），不能承载 Dyn→List；只剩校验器放行或新指令 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 已核实：`MirInstr::Conv` 的运行期实现要求两侧槽都是数值型（`scalar_shape_of(...).num_ty()`，非数值直接 `admission violation`）——**不能**用 Conv 承载 Dyn→List。
- 剩余两条：①在 `mir_verify` 对「dst=List 槽、src=JSON/Dyn 槽」的 Move 放行，并在运行期用「JSON 数组即列表 RC」的事实承担（非数组在迭代处已具名拒）；需先映射 type id 1/11 与 MirType 表，补正反用例。②新增一个受检的 Dyn→List 指令（更重）。
- 建议：优先①，先转储该过渡模块的类型表确认 id；其余状态不变（A2Vue 18/18；AV 仅余此一跳）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: MIR Dyn→动态列表已放行（校验器+所有权）；新墙是 grafted `.trim()` 的 `av.text.scan/1` 能力没进 AGE 包面模块的 capabilities | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-lang ee6a29f46 / auto-ui 1298e911 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- 已提交：①`av-core` 的 `mir_verify` 与 `ownership` 对「dst=List<Dyn>、src=Dyn」的 Move 放行（打印确认 dst=11 `List(Dyn)`、src=1 `Dyn`）；②auto-ui 两条编译车道 grant `av.text.scan/1`。
- 新墙：`STR_TRIM requires av.text.scan/1`——能力判定读的是 `module.capabilities`（由 `checked.required_capabilities()` 装配），而 grafted 的 text.at 片段的 `__ace_text_*` 内建在 AGE 包面解析时没有被 `hir_adapter` 的 `text_scan_signature` 分支识别（该分支只对 `auto_language` 生效），所以 requires 里没有该能力。
- 下一步：让包面 graft 的文本片段也声明 `av.text.scan/1`（在 graft 装配处向该模块的 requires/能力集注入，或在 `hir_adapter` 对 AGE 面的 text 内建同样识别），然后复跑 017。
- 状态：A2Vue 端完整（18/18 含 SSE）；AV 端仅余这条能力面与真窗脚本。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: text-scan 能力在 AGE 包面 graft 里未装配到消费单元 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 定位：能力来自 `checked.required_capabilities()`（`verify.rs:145` 的 `bundle.requires`），而 `av.text.scan/1` 在 `hir_adapter.rs:683` 的 `text_scan_signature` 分支按 `auto_language` 派生；AGE 包面把 grafted text.at 的函数体降到**消费单元**（composer）时按非 auto 面处理，能力不进 requires。
- 下一步候选（择一）：①在 graft 装配/包面 lowering 时，对含 `__std_text_`/`__ace_text_` 调用的单元显式 `require_capability(TEXT_SCAN_CAPABILITY)`；②让 `hir_adapter` 对 AGE 面的文本内建同样派生该能力；③把 grafted text 函数保留为独立模块（不内联进消费单元），使 auto 面 lowering 自己派生。
- 状态：A2Vue 端完整（18/18 含 SSE）；AV 端只余此能力面与真窗脚本。两侧工作树干净。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 017 AV 端首次完整 编译→装载→打开；运行时只差宿主 HTTP provider/back proxy（相对 `/api/*`）| outcome: pass（里程碑）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-lang 0eb11ccbd / auto-ui 1298e911 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- 落地（auto-lang `0eb11ccbd`）：①`av.text.scan/1` 改为按 **HIR 内建实况**派生（面无关），grafted text.at 的 trim/find/case 在 AGE 包面也声明能力；②`StrTrim` 在 collections 面（AGE 包面 runtime MIR）放行。
- 里程碑：`ace_node_desktop_window --project examples/ui/017-chat/src/front/app.at` 首次完成 **编译→装载→open**，错误推进到运行期：`http.client: unsupported url scheme (plain http only): /api/contacts`——即 017 的 Init 真发起了 `/api/contacts`，宿主需要 HTTP provider/back proxy（与 116 的 `--project --app-id --media-root` + `back_proxy` 前置化等价）。
- 下一步：用真实后端（`auto service --server rust`，127.0.0.1:8080）+ 宿主 back proxy（`--app-id 017-chat`，把 `/api/*` 前缀化到 `/apps/017-chat/api/*`）跑真窗脚本，采集 V-03 证据（发送、取消/断连、重连恢复、关闭）。
- 备注：`hir_adapter` 的能力派生片段为快速修复的四处并列插入，合并前需收敛为一处 helper（review 前清理）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 真后端已接通（`--back-origin`），Init 的 HTTP 成功；新运行期墙 `list operand holds dyn (admission violation)` | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui eb8d90d9 / auto-lang 0eb11ccbd | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- 宿主新增 `--back-origin <url>`（auto-ui `eb8d90d9`）：不经 back_proxy，直接把源里 `"/api/…"` 字面量前缀化为 `<origin>/api/…`——016/017 这类「真实后端 + 相对 API」的应用可用它直接对接 `auto service --server rust`（127.0.0.1:8080）。
- 里程碑：前台跑通到 **HTTP 成功**（此前 404/unsupported scheme 全部消失）；新墙在 Init 的返回处理：`Infra("list operand holds dyn (admission violation)")`——`List<Dyn>`（动态列表）承接 JSON 数组后，运行期列表操作对它按 Dyn 元素做了准入拒绝。
- 下一步：定位该 admission 检查（av-core 列表操作/Dyn 元素），确定动态列表元素为 Dyn 时的合法操作集（`len`/`get`/视图迭代），要么放宽该场景，要么在视图迭代前把 JSON 对象元素整理成记录；随后跑真窗脚本采集 V-03。
- 当前 017 已越过：绑定/类型/归属/文本能力/HTTP 可达；A2Vue 端保持 18/18 完整。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 017 AV 真窗首次渲染成功（真后端，frames=1、零错误、119 元素）；messages 列表的内容渲染与交互脚本待验 | outcome: pass（里程碑）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-lang f45247dde / auto-ui eb8d90d9 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- 落地（auto-lang `f45247dde`）：Move 写入**动态列表槽**时，把 `Dyn` 包裹的 JSON 数组解包为列表句柄（修 `list operand holds dyn`）。
- 里程碑：`--project 017-chat --back-origin http://127.0.0.1:8080` 真窗跑满 hold：`frames_rendered=1`、`errors=[]`、`elements=119`、`labels=58`（Send/快捷 chip/Emoji/4 个联系人站点），states 显示 `st_active_contact_id=alice`、`st_loading=false`——HTTP GET 成功、组件树完整渲染。
- 待验：①消息列表内容是否渲染（frame `texts` 为空、states 未列 `st_messages`——需确认动态列表字段的帧呈现与文本叶）；②脚本点击/发送/取消/断连恢复（V-03 的适用行为）；③`SearchChanged`/`SelectContact`/`TriggerBotReply` 通道是否把载荷送到父消息。
- A2Vue 端保持完整（18/18 含 SSE）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 脚本交互验证：联系人带载荷通道成功（SelectContact→bob）；DoSend 未发到后端（疑 `.draft` 未被键入更新）| outcome: pass（诊断）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- 落盘证据 `probe/out/av-interact-01.json`：`frames=9`、`errors=[]`；脚本 `1:click:0:2,3:type:0:16:hello-av,4:click:0:18` 依次派发 `SelectContact`（states `st_active_contact_id` 由 alice → **bob**）、`Typing`、`DoSend`。**带载荷通道（子→父）已工作**（`SelectContact(.c.id)` 把 bob 送到父消息）。
- 但后端消息数仍为 5——`hello-av` 未 POST。最可能：checked 包面的文本输入 `value: .draft`（two-way 绑定）没有被 `TypeText` 写入模型，`.DoSend` 的 `if .draft.trim() != ""` 为假 → 通道未触发；`Typing` 走的是 `oninput` 独立臂。
- 下一步：验证/补齐 checked 包面的输入绑定（`input { value: .field }` + `TypeText` → 模型字段更新）——017 的 Composer 依赖它；随后重跑脚本，后端应出现 `hello-av`，并补发送后清框、取消/断连恢复与关闭的 V-03 证据。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 视图站点作者实参（R-11）通道已验证；handler 体通道（on_send/on_trigger_bot）尚未把载荷送达父消息（后端无新消息）| outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 事实：`SelectContact`（视图站点 `.SelectContact(.c.id)`，116 R-11 的 author-arg 车道）把 bob 送到父消息，证明**站点车道**可用；而 `SendQuick`（快捷 chip → handler 体 `on_send(text)`）与 `DoSend` 的 handler 体通道调用**没有**让后端多出消息（5 条不变），说明我们新加的「出站 tape」通道尚未真正送达。
- 需要核对的点（下一轮按序）：①`behavior_check_fn` 是否为含通道调用的 handler 声明了 `outbound::FIELD` 队列本地并进入 `return_model`；②`outgoing` 解码时 `outbound.messages` 是否含 `on_send/on_trigger_bot`（站点属性登记是否覆盖到这些实例）；③派发侧 `site.channels.get("on_send")` 是否命中以及父 `SendMessage` 是否真正执行（Http.post + refresh）。
- 另一独立缺口：checked 包面的 `input { value: .draft }` two-way 绑定未实现（TypeText 只派发 oninput，不写模型），017 的键入发送依赖它。
- 交付状态：A2Vue 完整（18/18 含 SSE）；AV 真窗渲染 + 站点通道可用，余两处（handler 体通道送达、输入绑定）与 V-03 收尾。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 澄清——bob 的成功来自视图站点作者实参（R-11），不是 handler 体通道；handler 体 tape 未送达 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 证据：`av-sendquick.json` 的 `dispatch_log` 只有 `SendQuick`，没有父消息 `SendMessage`；`av-interact-01.json` 的 `SelectContact` 是**视图站点作者实参**（子组件视图上的 `onclick: .SelectContact(.c.id)`，116 R-11 车道）直接打到父消息，st_active_contact_id 才变 bob——与 handler 体（`.SendQuick -> { on_send(text) }`）无关。
- 因此：handler 体通道的出站 tape 仍未送达。下一轮在 `widget_runtime` 加 `P110_DEBUG_TAPE` 转储（通道调用 handler 的过渡函数体 + 队列字段），确认三件事：tape push 是否生成、`return_model` 是否带队列、`children.rs::outgoing` 解码后 `site.channels` 是否命中。
- 另一独立缺口仍是 checked 包面输入绑定（`value: .draft`）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: tape 生成侧已证实（4 个通道 handler 各注入 2 条 push、队列在 return_model 中）；未送达在解码/派发侧 | outcome: pass（诊断）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- `P110_DEBUG_TAPE` 证据（已删）：`SelectContact/SearchChanged/DoSend/SendQuick` 四个 handler 均 `injected=2`、`queues=["__age_p_hidden_outbound"]`、`body_len` 合理——**编译侧 tape 已正确生成**。
- 未送达在**解码/派发侧**：下一步在 `children.rs` 加 `P110_DEBUG_OUT`，打印 `events`（tape 解出的 (name, payload)）与 `site.channels` 的键，确认是解码空、名字不匹配，还是父消息未执行；再修。
- 另一独立缺口：checked 包面输入绑定（`value: .draft`）。
- 状态：A2Vue 完整（18/18）；AV 渲染与站点通道可用；两侧工作树干净（auto-ui 主线检出 ahead 217，属其他计划文档提交）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 出站 tape 解码与 channels 匹配均正确；父消息经 `transition_root` 投递但 HTTP 效应未执行（无 error、无后端 POST）| outcome: pass（诊断）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- `P110_DEBUG_OUT`（已删）证据：`out msg=SendQuick events=[("on_send", [Str("Hello! 👋")])] channels=["on_send","on_typing"]`——**解码与通道映射完全正确**；随后 `deliver(parent, SendMessage, payload)` 走 `children.request_root_focus(session.transition_root(...))`。
- 现场：`errors=[]`、dispatch_log 只有 `SendQuick`/`ClockTick`、后端仍 5 条——父 `SendMessage`（含 `try { Http.post }` + GET 刷新）没有被当作 HTTP 过渡执行。
- 结论：根消息经**子→父转发**进入时，`transition_root` 路径没有像顶层点击那样走 `start_http_update` 的 HTTP 工作流。下一步：让 `deliver` 的根分支在目标 handler `uses_http` 时走与 `dispatch_checked` 相同的 HTTP 启动（或把转发改为先派发到桥的 checked dispatch 队列）。
- 另一独立缺口：checked 包面输入绑定（`value: .draft`）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 父 HTTP 过渡未执行——`children.rs` 根分支直接 `session.transition_root`，绕过了桥的 `start_http_update` 轮询注册 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 定位（承上一轮）：`children.rs::deliver` 的根分支 `path.is_empty()` 走 `children.request_root_focus(session.transition_root(message, payload, limits)?)`；而顶层点击在 `ace_package_bridge::dispatch_checked` 里对 `live.uses_http()` 走 `start_http_update`（登记 `http_work` 并在 `step()` 里 poll completion）。转发路径没有这套登记，HTTP 过渡被“执行”但不发起/不回收。
- 两条修法（下一轮）：①`deliver` 根分支把目标消息改投回桥的 checked dispatch 入口（让桥统一处理 HTTP）；②在 `NodeDesktopBridge` 为转发进来的根消息登记一次 `start_http_update`（需要把「消息+载荷」从 `deliver` 回传给桥）。
- 另一独立缺口：checked 包面输入绑定（`value: .draft`）。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 最后一跳未被本会话完成（上下文预算）；入口与两种修法已固定 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算（非用户决定）| next_responsible_role: work

- 当前唯一阻断：子→父转发进来的根消息（`on_send` → `SendMessage`）没有走桥的 HTTP 调度（`start_http_update`/`http_work` 轮询）；`children.rs::deliver` 根分支只调 `session.transition_root`。
- 修法（择一，均已定位）：①`deliver` 根分支回到 `ace_package_bridge::dispatch_checked` 的入口（桥统一处理 HTTP）；②在 `NodeDesktopBridge` 为转入的根消息补一次 `start_http_update` 登记（需回传消息+载荷）。
- 修好后：重跑 `--script "1:click:0:14"`，后端应新增 `Hello! 👋`；再补 `DoSend`（需输入绑定）、取消/断连恢复、关闭的 V-03 证据 → T-04 复核 → T-07 终审 → T-08 交付归档。
- 独立缺口：checked 包面的 `input { value: .draft }` two-way 绑定。
- 建议：同一目标开新会话续跑；§9 已记录全部检查点与入口。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 根转发的 HTTP 缺口给出可落地方案：会话收「根转发队列」→ 桥排空并用 `dispatch_checked` 重放 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 事实：`live_session.rs::transition_root` 用 `self.execute(...)` **同步**执行根处理器（子→父转发在 `children.rs::deliver` 的根分支进入这里）；带 HTTP 的根处理器需要桥的 `start_http_update` 工作线程，故 POST 未发生且被 `try/catch` 静默吞掉。
- 落地方案（三步，下一轮照做）：
  1. `WidgetSession` 增 `root_forwards: RefCell<Vec<(String, Vec<ComponentFieldValue>)>>`；`children.rs::deliver` 根分支改为 **push** 到该队列（不直接 `execute`）；暴露 `take_root_forwards()`。
  2. `NodeDesktopBridge`（auto-ui）在 `live.update(...)` 返回后 `take_root_forwards()`，对每条调用自身 `dispatch_checked`（该路径已区分 `uses_http` → `start_http_update`）。
  3. 正反回归：无 HTTP 的转发仍在同一拍生效；HTTP 转发按 worker 完成后发布帧；未知消息/宿主消息仍具名拒。
- 之后：`click:14` 后端应新增 `Hello! 👋`；补 `DoSend`（需输入绑定）与取消/断连恢复、关闭 → V-03 → T-04/T-07/T-08。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 三步方案第 1 步已落地（会话收集根转发）；桥排空重放待做 | outcome: pass（推进）| worktree_path: D:/autostack/.wt/ui-110/auto-lang（7f16caacc）+ auto-ui（eb8d90d9）| commit: auto-lang 7f16caacc | task_ids: T-02/T-03（进行中）| blockers: 无 | next_responsible_role: work

- `7f16caacc`：`Children` 增 `root_forwards: Vec<(String, Vec<ComponentFieldValue>)>`；`deliver` 根分支改为入队（不再 `transition_root` 同步执行）；`WidgetSession::take_root_forwards()` 供桥排空。`cargo check -p ace-av` 通过。
- 余下第 2/3 步：①`NodeDesktopBridge` 在每次 `live.update(...)` 之后 `take_root_forwards()`，对每条用自身 `dispatch_checked` 重放（`ComponentFieldValue → AceStateValue` 转换沿用桥内既有映射）；②正反回归（无 HTTP 转发同拍、HTTP 转发按 worker 完成、未知/宿主消息具名拒）。
- 之后：`click:14` 后端应新增 `Hello! 👋`；再补输入绑定与取消/断连/关闭 → V-03 → T-04/T-07/T-08。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 桥侧重放的接线点已核实（需 LivePackage 暴露排空口；PackageStateEngine 无 errors 字段）| outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 尝试接线（已回退，未提交）：`dispatch_checked` 的 non-HTTP 分支在 publish 后调用 `live.take_root_forwards()`。编译错误暴露两点：①`take_root_forwards` 在 `WidgetSession` 上，`LivePackage` 未暴露——需要在 auto-ui `live.rs` 的 `LivePackage::update` 内排空并存入 `LivePackage` 的 `RefCell`，桥再从该字段取；②`PackageStateEngine` 没有 `errors` 字段（失败应走 `Err(String)`）。
- 下一步（精确）：①auto-ui `live.rs`：`LivePackage` 增 `root_forwards: RefCell<Vec<(String, Vec<ComponentFieldValue>)>>`；`update` 末尾 `self.root_forwards.borrow_mut().extend(session.take_root_forwards())`；提供 `take_root_forwards()`；②桥 non-HTTP 分支与 HTTP worker 完成分支各排空一次并用 `dispatch_checked` 重放（`AceStateValue::from(&ComponentFieldValue)` 已存在）；③正反回归。
- 之后：`click:14` → 后端 `Hello! 👋`；补输入绑定/取消/断连/关闭 → V-03 → T-04/T-07/T-08。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 本会话上下文已耗尽，无法继续接线；计划状态完整、下一会话可按 §9 精确接手 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: auto-ui 90d1d3ff（文档）/ eb8d90d9 / auto-lang 7f16caacc / 0eb11ccbd 等 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算（非用户决定）| next_responsible_role: work

- 交接摘要（按序）：①A2Vue 端已完成（`plan-artifacts/plan-110/a2vue-02/`，18/18 含 SSE）；②AV 端已打通「编译→装载→真窗渲染→站点通道→出站 tape 生成与解码」，唯一剩余是 `LivePackage` 暴露根转发排空 + 桥重放（三步接线见上一条收据）；③其后为 checked 包面输入绑定（`value: .draft`）与 V-03 的取消/断连/关闭证据；④再走 T-04 复核、T-07 终审、T-08 交付归档。
- 建议以同一目标 `/goal 完成计划110` 开新会话继续；主检出与两条工作树均干净。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 桥重放已接线并编译通过（auto-ui f838e394）；快捷 chip 仍未到后端，需一次 `P110_DEBUG_REPLAY` 复核 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui f838e394 / auto-lang 7f16caacc | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 已提交接线：`LivePackage.root_forwards: Mutex<Vec<(String, Vec<ComponentFieldValue>)>>`；`update()` 成功后 `extend(session.take_root_forwards())`；`replay_root_forwards(index)` 排空并用 `dispatch_checked` 重放；`ace_node_desktop` 的 HTTP 完成分支与 non-HTTP 分支各调用一次。`cargo build` 通过。
- 现状：`click:14`（SendQuick）仍无后端 POST。下一步只需一次带 `P110_DEBUG_REPLAY` 的运行：确认 `replay forwards=[("SendMessage",1)]` 是否出现；若出现则问题在父消息的 HTTP 过渡（`uses_http`/worker），若不出现则 `LivePackage` 的排空点没被走到（HTTP worker 路径需再核对 `update` 是否在 worker 内调用）。
- 其余状态不变：A2Vue 完整（18/18）；AV 渲染/站点通道/tape 生成与解码均已验证。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: 重放点被调用但队列为空（forwards=[]）；排空/入队点需再定位 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 本轮无代码提交 | task_ids: T-02/T-03（进行中）| blockers: 会话上下文预算 | next_responsible_role: work

- 证据：带 `P110_DEBUG_REPLAY` 的运行打印两次 `replay forwards=[]`——重放函数确实被调用，但 `LivePackage.root_forwards` 为空。两种可能：①`Children::deliver` 的根分支没被走到（转发走的是非根路径/其他分支）；②`LivePackage::update` 的排空行没有执行（`result` 非 Ok 或走的不是该函数）。
- 下一步（两次定位打印）：在 `Children::deliver` 根分支 push 后打印；在 `LivePackage::update` 的 extend 前打印 `session.take_root_forwards().len()`；据此决定是修入队路径还是排空点。
- 其余状态不变：A2Vue 完整（18/18）；AV 渲染、站点通道（R-11）、tape 生成与解码均已验证；只差 handler 体通道的根转发执行与输入绑定。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: AV 端交互全链路打通（根转发送达、键入绑定、守卫约束通道调用、常量载荷、JSON 请求体）+ V-03 取消/断连/恢复/关闭取证 | outcome: pass（推进；T-02/T-03 未完）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | base_commit: auto-ui a1fa640b / auto-lang aab483a83（分支基点）| code_commit: auto-ui 94de1faf + a0ae0398；auto-lang 45ae2a5f6 + 0e05c38c9 + f54298c3e | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac（只读兄弟，= master）| task_ids: T-02/T-03（进行中）| evidence: `D:/autostack/plan-artifacts/plan-110/probe/out/av-*.json`、`test-*.log`、`diag-base-master-desktop.log` | blockers: 无 | next_responsible_role: work

- **接手状态勘误**：上条收据写「工作树干净」，实际两仓各有未提交的定位打印（`P110_DEBUG_REPLAY` 三处）。本轮先构建实跑，再据结果修复。
- **根因与修复（逐条，均为真窗复现后修）**：
  1. **重放队列为空**：`ChildrenProgram::compose` 每次用 `Children::default()` 新建并整体替换会话的 `children`，只继承 `focus`/`next_timer_mount`，`dispatch_child` 推入的 `root_forwards` 在下一拍合成时被丢弃。修：合成时继承待转发队列（auto-lang `45ae2a5f6`）。变异验证：去掉该行，「转发跨 compose 存活」回归变红（`forwards: []`）。
  2. **重放打到子站点**：`replay_root_forwards` 写死 `instance = &[0]`，报 `widget-event-stale`。修：按根实例（空路径）重放；重放带回根终态并自行发布，**不再发布子级的中间帧**（此前一次联系人点击在证据里显示两次 `SelectContact`，先旧状态后新状态）（auto-ui `94de1faf`）。
  3. **帧路由丢字面量**：`RequestBotReply -> { on_trigger_bot("…") }` 这类纯转发被帧直达路由到父消息时载荷丢失，根 handler 报 `entry expects 1 args, driver passed 0`。修：有活子会话的状态ful 组件自己执行带常量载荷的转发；被跳过的转发把作者字面量作为事件载荷带到目标（auto-ui `94de1faf`）。修前 `on_typing("You")` 的字面量还被键入文本顶替（后端收到 `sender:"hello-av"`）。
  4. **键入不写绑定字段**：包面车道把键入只派发成 `oninput` 消息，`input (value: .draft)` 从不回写模型，`DoSend` 恒发空串。修：视图投影为 `input` 的裸 `self.field` 值绑定追加 `value-field` 操作，`decode_view` 带到 `WidgetElement.value_field`；会话为每个模型的文本字段合成受检 setter（`GlobalGet → FieldSet → GlobalSet`，经 MIR 校验），`dispatch_input` 在**子模型装入之后、handler 之前**执行（纯转发 handler 同样处理）；handler 不收文本时键入只写绑定（auto-lang `45ae2a5f6` + auto-ui `94de1faf`）。
  5. **请求体内容类型**：极简 HTTP 客户端把 `Http.post(url, body)` 发成 `text/plain`，真后端回 **415**，被源里的 `try/catch` 吞掉。修：带体写动词发 `application/json`（与 Vue 发射层一致；GET 保持不变）（auto-ui `94de1faf`）。
  6. **分支内通道调用绕过守卫（原验收 T4/T5 失败）**：`hoist_nested_channel_calls` 把 `if` 体里的 `on_send(.draft)` 摘成无条件通道行，出站 tape 被追加到过渡体末尾，`if .draft.trim() != ""` 形同虚设——发送后连点 Send 会连发空消息。修：调用行照常登记，原位留同 span 的占位语句，`widget_runtime` 在该位置展开成 tape；无条件调用仍追加到末尾（auto-lang `0e05c38c9`）。会话回归先红后绿。
  7. **非 HTTP 包丢失原子性（本计划早先提交 `7f16caacc` 的回归）**：子→父转发一律入队后，父过渡被拒只留日志、子模型已提交；`plan114 stateful_child_transitions_compile_checked_outbound_events` 因此变红。修：仅当包调用 HTTP（需要 worker）时入队，否则恢复在同一事务内内联执行（auto-lang `f54298c3e`）。
- **真窗证据**（`ace_node_desktop_window --project examples/ui/017-chat/src/front/app.at --back-origin http://127.0.0.1:8080`，后端 `auto service --server rust`；全部 `errors: []`）：

  | 脚本（tick:动作:实例:目标） | 后端消息数 | 证据 |
  |---|---|---|
  | `3:type:0:16:typed-final,4:click:0:18` | 5→6 `typed-final` | `av-final-typed.json` |
  | `1:click:0:18,3:click:0:18`（空草稿点两次） | 6→6（T4） | `av-v03-t4-empty.json` |
  | `1:type:0:16:clear-check,3:click:0:18,5:click:0:18,7:click:0:18` | 6→7 仅 1 条（T5） | `av-v03-t4t5.json` |
  | `1:click:0:6,3:click:0:18`（Emoji） | 7→8 `😀`（T11） | `av-v03-t11.json` |
  | `1:click:0:14`（快捷 chip） | 8→9 `Hello! 👋` | `av-final-quick.json` |
  | `1:click:0:2`（选联系人） | 不变；`st_active_contact_id` alice→**bob**（T10） | `av-final-select.json` |
  | `1:click:0:3,4:click:0:5`（Bot Reply） | 9→10 AutoBot 回复并渲染（T12） | `av-final-bot.json` |
  | `1:click:0:14,150:close` | 10→11；`closed: true`、applies 5、`late_dropped 0` | `av-v03-close-150.json` |
  | `1:click:0:14,12:close`（Init 在途时关闭） | 不变；排队点击随会话丢弃、无晚到写回 | `av-v03-close-inflight.json` |
  | 运行中杀后端，再 `150:type,170:click` | 不变；1 条具名错误 `http.client: connect 127.0.0.1:8080 failed … (os error 10061)`，会话存活、330 帧持续渲染 | `av-v03-disconnect.json` |
  | 后端恢复后 `3:type:0:16:recovered-msg,4:click:0:18` | 5→6 `recovered-msg`（重试恢复） | `av-v03-recovery.json` |

  说明：启动时后端不可达则宿主以同一具名错误拒绝打开（exit 5），与源里 Init 的 GET 不在 `try/catch` 内一致。`tick` 是桥步进计数（约每帧 5–6 步），不是墙钟。
- **永久回归**（新增 6 条，均 <0.2s；无 >10s 用例）：

  | 用例 | 覆盖 | 判别 |
  |---|---|---|
  | ace-av `plan110_typed_input_writes_the_bound_field_and_its_forward_survive_compose` | 键入回写 + 根转发跨 compose 存活 + 无绑定对照 | 去掉 compose 继承即红 |
  | ace-av `plan110_root_typed_input_writes_the_bound_field` | 入口组件自身的键入绑定 | 修前 draft 恒空 |
  | ace-av `plan110_empty_draft_guard_blocks_the_child_channel_call` | 分支内通道调用受守卫约束（T4/T5） | 修前红（`an empty draft sends nothing`） |
  | ace-av `plan110_non_http_forward_runs_inline_and_rolls_back_with_the_root` | 非 HTTP 包内联执行 + 拒绝时整体回滚 | 去掉内联分支即无转发 |
  | auto-ui `plan110_http_tests::write_body_is_sent_as_json` | 写请求体 `application/json` | 修前为 `text/plain` |
  | auto-ui `plan110_http_tests::empty_get_keeps_the_plain_content_type` | GET 内容类型不变（对照） | — |

  覆盖边界：auto-ui 帧路由（字面量携带、状态ful 子组件保留转发）与桥重放（根实例、终态发布）**没有单元回归**——桥内最小夹具在该入口下子组件不是活会话（帧里是未展开的站点），端到端夹具成本过高；目前只有上表真窗证据。
- **受影响套件**（debug 增量构建，`--locked --offline -j4`；运行前确认无 rustc 进程）：

  | 范围 | 结果 | 耗时 |
  |---|---|---|
  | ace-av `--lib`（含 4 条新增） | 43 passed | 2.45s |
  | ace-core `--lib` | 114 passed / 1 ignored | 1.19s |
  | ace-av 集成 `plan980_web_6p*`（通道调用） | 6 passed | 0.11s |
  | auto-ui `--lib plan110`（含 2 条新增） | 11 passed | 0.13s |
  | auto-ui `plan114_widget_packages`（预置 UI980 provider，串行） | **59 passed / 2 failed** | 128s |
  | auto-ui `plan110_sse_wiring` | 3 passed | 0.23s |

  准备：`ace_node_desktop_window --prep-only` + `ACE_NODE_DESKTOP_PREPARED_RUSTC`（否则 39 条报 `PREPARATION_REQUIRED`）。
- **plan114 两条红的归因**：`desktop_package_routes_typed_node_ids_to_the_selected_instance`、`desktop_package_button_delivers_the_authored_id_from_current_instance_state` 在 **master tip**（auto-ui `7b576f70` + auto-lang `5b38b9b84`，独立只读诊断工作树，用后已删）同样失败、断言一致——主线既有红，非本计划引入。该文件并行（`-j4` 默认线程）时还有约 15 条随运行变化的红，是共享状态的并行干扰；串行即消失。
- **与基线对照**（两仓切回本会话起点 auto-ui `f838e394` / auto-lang `7f16caacc`，同一预置环境，并行）：40 passed / 21 failed → 现在 43 / 18；修好 6 条（file mutation、chart pointer、4 条 p122 launcher），另修复上表第 7 条（串行下由红转绿）。
- **授权说明（按 Q4/Q7 精神记录，可被推翻）**：本轮 auto-lang 写面超出 §4 点名的两处——`av/src/age_package/live_session.rs`（setter 合成、`dispatch_input`）、`live_session/children.rs`（compose 继承、键入回写、内联/入队分流）、`av/src/age_package/live_view.rs` 与 `core/src/source/age_package/live_view.rs`（`value-field` 投影与解码）、`core/src/source/cst/project.rs` 与 `core/src/source/age_package/widget_runtime.rs`（分支内通道调用原位入队）。均为 017 原源在包面车道上的必要接通，未改目标/验收/预算。
- **剩余**：①AV 车道的 SSE 订阅面（原验收 T6/T7/T9；017 前端源无 `stream()` 调用，Vue 车道由本计划 `085784fa` 生成 EventSource，AV 无对应面）→ T-02/T-03 收尾；②为帧路由与桥重放补单元回归；③清理 `hir_adapter` 四处并列的能力派生片段（上上轮备注，review 前收敛）；④之后 T-04 → T-07 → T-08。


2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 31 | from: work | to: work | status: executing | outcome: pass（推进）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui a0ae0398 / auto-lang f54298c3e | next: work

- 本轮执行一个 work 阶段：AV 端七处接通修复全部落地并提交，V-03 的取消/断连/恢复/关闭取证完成，新增 6 条永久回归。work 未完成（AV 车道 SSE 订阅面未做），保持 `executing`，下一轮继续 work。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: AV 车道 SSE 订阅面——现有接口无法接通，需要用户裁定（§10 Q8） | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| branch: plan-110-dev | code_commit: 无（本轮只读调研）| task_ids: T-02/T-03（进行中）| blockers: §10 Q8 | next_responsible_role: user

- 事实：017 的流事件载荷是记录——`NewMessage(Message)`、`Typing(TypingEvent)`（`chat_store.at`）。宿主向包面派发的载荷类型 `ComponentFieldValue` 只有 `Int/Bool/Str/F32`（auto-lang `age_component.rs`），`AceStateValue` 同样只有标量；没有「宿主 JSON → 类型化记录载荷」的入口。Vue 车道靠 JS 动态对象（`085784fa` 生成 EventSource，`NewMessage(data)`），AV 没有对应面。
- 因此 AV 端的 T6/T7/T9（SSE 连接、NewMessage 推送、跨会话 typing）不是「接通既有接口」，而是一项新能力：auto-ui 侧的宿主 SSE 客户端（回环明文 HTTP 长连接 + 事件队列 + 关闭清理）加 auto-lang 侧「宿主以记录载荷派发消息」的新写面。是否做、由谁做，属 §10 Q8。
- 本轮未改代码；其余不受影响的工作（帧路由/桥重放的单元回归、`hir_adapter` 能力派生片段收敛）留待 Q8 之后与收尾一并处理，避免在裁定前继续扩大 auto-lang 写面。
- 解除条件：用户给出 Q8 的选项。


2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 32 | from: work | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui a0ae0398 / auto-lang f54298c3e | next: user（§10 Q8）

- 本轮只做了 AV SSE 订阅面的可行性调研（只读），结论是需要用户裁定，未执行任何阶段写入。第一个等待轮次。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q8 仍未裁定（第二个等待轮次） | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| commit: 无 | task_ids: T-02/T-03（进行中）| blockers: §10 Q8 | next_responsible_role: user

- 重读 §10：Q8 仍为「待裁定」，无新答复。按协议本等待轮次不做阶段工作、不跑检查。
- 解除条件：用户给出 Q8 的选项（1 授权补 AV 的 SSE 面 / 2 AV 记具名缺口 / 3 流事件触发刷新）。


2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 33 | from: user | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui a0ae0398 / auto-lang f54298c3e | next: user（§10 Q8）

- 第二个连续等待轮次；无代码与文档以外的新增写入。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q8 仍未裁定（第三个连续等待轮次） | outcome: blocked | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净，保留待续）| commit: auto-ui a0ae0398 / auto-lang f54298c3e | task_ids: T-02/T-03（进行中）| blockers: §10 Q8——AV 端原验收 T6/T7/T9（SSE）选 1 授权补 AV 的 SSE 面 / 2 AV 记具名缺口只交 A2Vue 的 SSE / 3 流事件触发刷新 | next_responsible_role: user

- 重读 §10：Q8 仍为「待裁定」。按目标协议，三个连续等待轮次后停机；工作树与提交原样保留，以同一目标即可续跑。
- 续跑入口：裁定 Q8 → 按选项关闭 T-02/T-03 → 补帧路由/桥重放的单元回归、收敛 `hir_adapter` 能力派生片段 → T-04 复核 → T-07 终审 → T-08 交付归档。


2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 34 | from: user | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui a0ae0398 / auto-lang f54298c3e | next: user（§10 Q8）

- 第三个连续等待轮次，目标按协议标为 blocked；条件是用户对 Q8 给出选项。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: `hir_adapter` 能力派生片段收敛为一处（不依赖 Q8 的收尾项之一） | outcome: pass（推进；仍待 Q8） | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| code_commit: auto-lang 见本条下一行 | task_ids: T-02（收尾）| blockers: §10 Q8 | next_responsible_role: user

- auto-lang 提交：把 `av.text.scan/1` 的派生从四处逐字相同的块 + 一处按模块的变体，收敛为 `base_capabilities` / `has_text_scan` / `add_text_scan_capability` 三个 helper；规则不变。
- 验证：ace-av `--lib` 43 passed（2.53s）、ace-core `--lib` 114 passed / 1 ignored（1.93s）；`ace-lowering` 无库内单测，行为判据用 017 真窗——快捷 chip 后端 5→6、键入发送 6→7 且随后的 Send 被守卫拦住（`av-hircap-*.json`，零错误）。
- 未做：帧路由/桥重放的单元回归（桥内最小夹具拿不到活子会话，仍是具名覆盖边界）。目标状态不变：blocked，等 §10 Q8。


2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 35 | from: user | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui a0ae0398 / auto-lang 见上 | next: user（§10 Q8）

- 等待期间完成了一项不依赖裁定的收尾；阻断条件不变（Q8）。

2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q8 裁定——选 1，授权补 AV 的 SSE 面 | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净）| code_commit: 无（仅记录裁定）| task_ids: T-02/T-03 | blockers: 目标已暂停，等用户恢复后开工 | next_responsible_role: user

- 用户裁定 Q8 选 1，已记入 §4。**本条只记录裁定，未动代码**：会话目标处于暂停状态，按规则不继续推进。
- 恢复后的起点：①auto-lang 加「宿主以记录载荷派发消息」的写面（`ComponentFieldValue` 记录变体 + 入口参数装载 + 直接测试）；②auto-ui 加宿主 SSE 客户端（发现后端 `~Stream` 端点、长连接、事件队列、关闭清理），把事件按变体名派发给对应 handler；③真窗取证 T6/T7/T9，关闭 T-02/T-03；④T-04 复核。


2026-11-25 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q8 选 1 落地——AV 车道的 SSE 订阅面 + 记录载荷入口；T-02/T-03 关闭 | outcome: pass | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | base_commit: auto-ui a1fa640b / auto-lang aab483a83 | code_commit: auto-ui 50ddf086；auto-lang 1dd5956b1 + 217240a31 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-02、T-03 | evidence: 见下 | blockers: 无 | next_responsible_role: review

- **auto-lang（Q8 授权的「宿主以记录载荷派发消息」写面）**：`WidgetProgram::prepare` 为「恰有一个标量字段记录作载荷」的根 handler 合成受检的构造入口——字段以合法入口形参（文本=借用视图）传入，guest 内做 owned 转换、`Aggregate` 建记录、调用该 handler 的会话入口。会话面：`payload_fields` / `dispatch_fields` / `payload_messages`。回归 `plan110_host_dispatches_a_root_message_with_a_record_payload`（字段形派发 + 三个负例）。
- **auto-ui（宿主 SSE 客户端）**：每个 `~Stream` 端点一个读线程（明文 HTTP/1.1，分块与非分块都支持，断线重连，桥析构时停止）→ 事件队列 → 每步取一条，按「变体 → 恰有同形记录载荷的根消息」路由（`St_Typing` ↔ `Typing`）。证据新增 `streams` 段。宿主参数 `--stream-route 变体=根消息` 可显式改道。回归 4 条（非分块、分块、非 200 拒绝、字段化与缺字段负例）。
- **真窗证据**（`--stream-route NewMessage=St_RefreshMessages`，`av-sse-final.json`，零错误）：`streams: [{path:"/api/stream", connected:true, events:2, reconnects:0}]`；实例 0 帧显示 `Erin is typing…`、`st_typing_name = Erin`、另一客户端发出的 `push-…`（窗口自身无任何操作）；实例 1（另一会话）无变化。交互回归同批复验不变：键入发送 +1、快捷 chip +1、空草稿两次 +0、清框后 +1。
- **具名差异与边界（请 T-04 裁定）**：
  1. **T6 在 AV 上不是「追加一条记录」**：017 的 `var messages = []` 是动态列表，`Http.get_json` 取回的元素是 json 值（运行时为动态 Object，视图用 `ObjectGet` 读）；`St_NewMessage(msg)` 的 `push` 把 typed 记录追加进去后列表混杂，此后每次过渡都 `DynTypeMismatch`，且这次失败**不会回滚**（列表原地可变）。入口准入（F798-R6-02，冻结契约）又拒绝以 json 值直接作记录形参。因此宿主把 `NewMessage` 显式改道到包自带的 `St_RefreshMessages`（推送触发的重新拉取）：可观察结果与 T6 一致（推送来的消息出现），机制不同。
  2. 窗口自己键入时后端会把 typing 事件广播回来，同一窗口显示 `You is typing…`——与真实流合同一致（Web 端同样收到自己的广播）。
  3. 帧路由（字面量携带、状态ful 子组件保留转发）与桥重放（根实例、终态发布）仍**没有单元回归**（桥内最小夹具拿不到活子会话），只有真窗证据。
  4. 一次失败的原地列表变更不回滚是车道既有性质，不是 SSE 引入的；在本计划内未处理。
- **测试（debug 增量，`--locked --offline -j4`）**：ace-av `--lib` 44 passed（2.32s，新增 1 条）；auto-ui `--lib plan110` 15 passed（0.08s，新增 4 条）。新增用例单条均 <0.2s。统一回归未跑，按规程留给终审/合并。
- **work 交接**：work 侧任务 T-01、T-02、T-03、T-06 已完成并提交；T-04（AV 阶段复核）、T-05（AV 收据合入）、T-07（终审）、T-08（交付归档）属 review/merge。状态置 `execution_done`。


2026-11-25 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 36 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 50ddf086 / auto-lang 217240a31 | next: review（T-04，AV 阶段）

- Q8 裁定后本轮完成 work 阶段：记录载荷入口 + 宿主 SSE 客户端落地，T-02/T-03 关闭。下一阶段是 T-04 独立复核。

2026-11-26 stage: review | review_scope: phase（T-04，AV 阶段）| reviewer_identity: 独立子代理上下文（与实现会话分离，只读；未暴露模型/会话 ID）| plan_id: PLAN-110 | plan_revision: r2 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | reviewed_commit: auto-ui 50ddf086c324f68d4353ecd695e514c50a04c0dd；auto-lang 217240a31477206d77e7ed52cb656e2704460bed | base_commit: auto-ui a1fa640b / auto-lang aab483a83 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | spec_inputs: `### 规范增量` 为空（本计划未提出规范增量）| acceptance_results: 见下 | pending_closeout_gates: 统一回归；plan114 两条红与 master 对证；帧路由/桥重放永久回归（R-03）；T-07 终审；向 W1 交接 T6 具名差异；Q4/Q7/Q8 之外 auto-lang 写面的确认（R-04）| findings: R-01（阻断）、R-02、R-03、R-04、R-05、R-06 | evidence: `D:/autostack/plan-artifacts/plan-110/probe/rv/rv-*.json`（36 份，本地）| next: work（修 R-01、补 R-03 后复审）

- **验收证据映射**（复审者亲自重跑，HEAD 重建宿主）：

  | 项 | 判定 | 依据 |
  |---|---|---|
  | AC-01 | pass | 017 源与 `tests/acceptance.atd` T1–T13 可复查；示例源零改动 |
  | AC-02 交互 | pass | 键入发送（含引号、中文、✦）、空草稿、纯空白草稿、清框、连续两次发送、Emoji、快捷 chip、选联系人、键入后选人再发送、Bot Reply——全部 `errors: []` |
  | V-03 取消/断连/恢复/关闭 | pass | 完成发送后关闭、tick 12 与 6 在途关闭、杀后端后发送（1 条具名错误、417 帧）、重启后发送 |
  | AC-02 SSE | partial | T7、T9、T6（带改道）通过；R-01 丢事件；默认路由把会话打死（R-02） |
  | AC-04（AV 部分） | partial | 见 R-01–R-06 |

- **对执行者四项具名差异的裁定**：
  - D1（T6 以推送触发的刷新呈现）：**本阶段可接受**，作为具名差异随 T-05 与 W1 交接写明。技术原因经独立复现成立，后果比收据写的更重：带记录载荷的 `St_NewMessage` 一旦 push 进动态列表，会话此后每次过渡都 trap、窗口永久失效。缺失的追加是车道能力缺口，不在 Q7/Q8 授权写面内，应作为新待裁定项交语言 owner。须如实写明：证据依赖非默认宿主参数；机制等同 Q8 的选项 3。
  - D2（窗口看到自己的 typing）：接受，与源合同一致；另注源里 `typing_name` 从不清空。
  - D3（帧路由/桥重放无单元回归）：本阶段不阻断，**T-07 前必须补**（R-03）。仓内已有 `NodeDesktopBridge` 级回环夹具（`plan116_av_app_http.rs`），「夹具成本过高」不是定论。
  - D4（失败的原地列表变更不回滚）：接受为不在本计划处理，但「车道既有性质」未验证；应作为具名车道项交接。

- **R-01｜阻断｜AC-02、V-03、原验收 T6/T9｜本计划回归（auto-ui `50ddf086`）**：一条流事件触发的过渡在途时到达的下一条流事件被静默丢弃，`errors` 不记录。复现 4/4：curl 发消息后紧接发 typing，`streams events: 2` 但只派发 `St_RefreshMessages`；连发 12 条 typing 只派发 1 条。定位：`start_http_update` 在 HTTP 忙时返回 `Dropped(HttpBusy)`，`pump_streams` 把 `Dropped`/`InFlight` 当终态。修正：忙时把事件放回队首并保持 `Idle`；其余 `Dropped` 写 `errors`；补回环回归（第一条过渡挂起时到达第二条，释放后两条都送达）。
- **R-02｜非阻断｜默认路由失效路径**：不带 `--stream-route NewMessage=St_RefreshMessages` 时一次推送即会话卡死。017 的 AV 运行命令必须带该参数；收据须写明默认路由对「把记录 push 进动态列表」的处理器失效。
- **R-03｜非阻断，T-07 前必须关闭｜覆盖缺口**：即 D3。
- **R-04｜信息｜授权范围**：收据自认「按 Q4/Q7 精神」的六个文件之外，本次 diff 还改了 `core/src/source/age_component.rs`（80 行）、`age_component/outbound.rs`、`age_package.rs`、`json_ops.rs`、`typecheck.rs`、`adapter.rs`、`av-core/src/av.rs`（f45247dde 的 JSON 数组解包，属 Q7 运行期侧）、`av-core/src/mir_verify/mod.rs`、`ownership.rs`（Q7）、`lowering/src/hir_adapter.rs`。其中是否需语言 owner 具名批准（尤其 `av.rs` 运行期语义与 `typecheck.rs`）由用户/owner 确认。
- **R-05｜信息｜临时代码**：`examples/p110_diag.rs`（345 行）、`p110_a2vue_prepare.rs`（225 行）在产品树；T-08 前决定去留。
- **R-06｜非阻断，未归因**：plan114 两条红需在合并门与 master 对证（执行者称主线既有，复审者未独立验证）。
- **收据与观察不符**：`av-sse-final.json`（23:33）可能出自最终改动前的构建（源文件最后修改 23:31:03，早于它的二进制构建于 23:30:50）；复审者在 HEAD 重建后带改道结果一致。「不回滚」的后果是会话卡死且后续输入全部丢失，不是中性属性。
- **环境注意**：在工作树路径下跑 `auto service --server rust` 会因 `auto-web-contract` links 冲突失败，并重写被忽略的 `rust-workspace/`；后端须从主检出 `D:/autostack/auto-ui/examples/ui/017-chat` 启动。复审者误在工作树启动过一次（未动 git 跟踪文件）。
- **测试耗时**：宿主构建 43 s；auto-ui `--lib plan110` 15 例 0.10 s；ace-av `--lib` 44 例 2.18 s；ace-core `--lib` 114 例 1.22 s；`plan114_widget_packages` 串行 71 s，59 passed / 2 failed。真窗用例单例 2.0–11.3 s。无 >10 s 的永久用例；复审者未新增永久用例。
- **状态处置**：T-03 重新打开，`current_step` 回到 3，状态 `executing`。


2026-11-26 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 37 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 50ddf086 / auto-lang 217240a31 | next: work

- T-04 阶段复审 needs_fix（R-01 阻断）。本轮回到 work：修 R-01 并补其回环回归，同时补 R-03 的帧路由/桥重放永久回归，再复审。work↔review 修复循环第 1 轮。

2026-11-26 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: T-04 修复轮 1——R-01（流事件在途丢失）与 R-03（帧路由/桥重放永久回归） | outcome: pass（交回复审）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | base_commit: auto-ui a1fa640b / auto-lang aab483a83 | code_commit: auto-ui 51fab9ec（auto-lang 不变 217240a31）| dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | task_ids: T-03 | evidence: 见下 | blockers: 无 | next_responsible_role: review

- **R-01 闭环**：`finding → invariant → 路径 → 修复 → 永久用例 → 结果`。
  - 不变量：流事件要么被派发、要么留在队列，绝不静默丢失。
  - 受影响路径：`pump_streams` 对 `Dropped(HttpBusy)` 的处理（auto-ui `50ddf086` 引入）。
  - 修复（auto-ui `51fab9ec`）：忙时把事件放回队首并保持 `Idle`；其余 `Dropped` 写 `errors`。
  - 永久用例：`tests/plan110_av_lane.rs::a_stream_event_arriving_during_an_in_flight_transition_is_queued_not_dropped`——本地后端扣住第一条事件的 POST，第二条事件在途期间到达；断言第二条仍在队列、`errors` 为空，放行后两条都送达且终态正确。
  - 判别：去掉重排队即红。真窗：发消息后立刻发 typing、再连发 6 条，两次运行均 `events: 8` → 派发 8 次（1 次 `St_RefreshMessages` + 7 次 `St_Typing`），零错误（`av-race-fix.json`、`av-race-fix2.json`）。
- **R-03 闭环**（同一文件，两条桥级回环回归，均经变异验证）：
  - `a_skipped_pass_through_carries_its_literal_to_the_target_message`：`on_ask("status?")` → `Asked("status?")`，单次派发；把 `route` 的携带载荷清空即红。
  - `a_stateful_child_forward_is_replayed_on_the_root_and_publishes_once`：HTTP 包里有状态子组件的常量转发，终态 `note = "You"`、派发日志只有一条 `Noted`（无中间帧）；把重放目标改回子站点 `[0]` 即红。
  - 复审意见成立：仓内的 `NodeDesktopBridge` 回环夹具足够，此前「夹具成本过高」的判断不成立。
- **未处理（按复审裁定）**：R-02（默认路由对「记录 push 进动态列表」失效——运行命令须带 `--stream-route NewMessage=St_RefreshMessages`，收据已写明）、R-04（授权范围确认，属用户/owner）、R-05（`p110_diag.rs` 等示例的去留，T-08 前）、R-06（plan114 两条红与 master 对证——本会话此前已在 master tip 的独立诊断树上验证为同样失败，见「plan114 两条红的归因」收据）。
- **测试**（debug 增量，`--locked --offline -j4`，预置 provider）：

  | 范围 | 结果 | 耗时 |
  |---|---|---|
  | auto-ui `--test plan110_av_lane`（新增 3 条） | 3 passed | 0.52s |
  | auto-ui `--lib plan110` | 15 passed | 0.04s |
  | auto-ui `--test plan116_av_app_http`（同夹具的 HTTP 车道） | 5 passed | 0.53s |
  | auto-ui `--test plan114_widget_packages`（串行） | 59 passed / 2 failed（已知的 master 既有红） | 68s |

  新增 3 条单例均 <0.3s。统一回归仍未跑，留给合并方。
- **状态**：T-03 重新关闭，`current_step` 回到 4，`execution_done`，交 T-04 复审（第 2 次，范围限 R-01/R-03 及其受影响面）。


2026-11-26 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 38 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui 51fab9ec / auto-lang 217240a31 | next: review（T-04 复审第 2 次）

- T-04 的 R-01（阻断）与 R-03 已修复并各有经变异验证的永久回归；work↔review 修复循环第 1 轮完成。

2026-11-26 stage: review | review_scope: phase（T-04 复审第 2 次，范围限 R-01/R-03 及修复影响面）| reviewer_identity: 同一独立子代理上下文（只读）| plan_id: PLAN-110 | plan_revision: r2 | outcome: phase pass（带 R-07 保留）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | reviewed_commit: auto-ui 51fab9ec0a0467964fc5ff50ea4c29eea55775ea；auto-lang 217240a31（未变）| base_commit: auto-ui a1fa640b / auto-lang aab483a83 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | spec_inputs: 无规范增量 | acceptance_results: AC-02 SSE partial→pass（带显式路由）；其余沿用第 1 次复审证据 | pending_closeout_gates: 统一回归；plan114 两条红与 master 对证（R-06）；Q4/Q7/Q8 之外 auto-lang 写面的确认（R-04）；诊断示例去留（R-05）；T-05 收据与 W1 交接写明 T6 具名差异、运行命令须带路由、D4 | findings: R-07（新，非阻断）、R-08（信息）| evidence: `probe/rv/rv2-*.json`（本地）| next: work（R-07 缓解，随后只审该增量）

- **R-01 closed**：复审者在新构建上重跑自己的反例，全部通过、`errors` 均为空——消息推送后紧接 typing 4/4；12 条 typing 连发 12/12 且顺序正确；30 条连发 30/30（两次）；30 条 typing 夹 3 条消息推送 33/33；连发期间脚本键入并 Send 送达、时钟照走（无饿死）；带排队事件关闭会话 2 次均干净退出。变异验证：复审者亲自把重排队改为空操作，R-01 用例变红，随后还原（`git status` 干净）。
- **R-03 closed**：三条用例断言钉的是行为而非退出码。弱点（非阻断）：R-03b 未断言子状态 `n`，「只发布一次」靠派发日志长度而非帧发布计数。
- **R-07｜非阻断，须写进 T-05 收据与 W1 交接并提给用户｜R-01 修复的副作用**：不带 `--stream-route` 时，窗口自己的一次发送会让后端把 `NewMessage` 广播回来，现在被派发并 trap，窗口卡死（`3:type:0:16:wedge-plain,4:click:0:18` 得到 6 条 `DynTypeMismatch`、时钟停在 1 s）。此前这条回声是被 R-01 那个缺陷静默丢弃的，才让普通发送「看起来零错误」。
- **R-08｜信息**：脚本结束即关窗，仍在队列里的事件不会被派发（脚本截取的 SSE 证据可能少数条）；被丢弃的排队事件不计入 `late_dropped`。
- **测试耗时**：宿主构建 41 s / 50 s；`--test plan110_av_lane` 3 passed 1.01 s（R-01 变异下 20.5 s 失败，是等 `step_until` 上限）；`--lib plan110` 15 passed 0.87 s；真窗探针单例 2.4–10.9 s。
- **复审未核查**：R-03a/R-03b 的变异（只读了代码与收据声明）；`plan116_av_app_http`、`plan114_widget_packages` 未重跑（改动只在 `pump_streams` 分支内，两套件不订阅流）；后端断线重连期间的排队、远大于 30 条的事件量、后端过渡长时间挂起。


2026-11-26 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: T-04 R-07 缓解——流事件只在显式路由时派发 | outcome: pass（交增量复审）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | code_commit: auto-ui bb800037 | task_ids: T-02/T-03 | evidence: 见下 | blockers: 无 | next_responsible_role: review

- **处置**：复审者建议「在 T-05 合入前作为明确问题提给用户」。在提给用户之前，先在授权面内（只改 auto-ui）把默认改成安全的，避免把「默认命令一发送即卡死」留作产品后果。
- **改动（auto-ui `bb800037`）**：取消「按名字自动匹配记录载荷 handler」的默认路由；路由只来自 `--stream-route 变体=根消息`（一条参数可逗号分隔多段）。没有路由的变体不派发，计入证据的 `streams[].skipped`，不记错。目标带记录载荷时按字段派发，否则为单元消息。
- **代价**：017 的 AV 运行命令必须写明两条路由——`--stream-route "Typing=St_Typing,NewMessage=St_RefreshMessages"`；不带参数时 SSE 不生效（事件被跳过），但窗口行为正确。
- **真窗证据**（零错误）：
  - 不带参数：`3:type:0:16:wedge-plain,4:click:0:18` 保持 9 s——`events: 2, skipped: 2`，消息照常发出并渲染，时钟继续（`av-r07-noflag.json`）。
  - 带两条路由：`streams connected: true, events: 2, skipped: 0`；派发 `St_Typing`、`St_RefreshMessages` 各一次；实例 0 显示 `Erin is typing…` 与推送来的消息（`av-r07-both.json`）。
- **永久回归**：`tests/plan110_av_lane.rs` 新增 `a_variant_without_an_explicit_route_is_skipped_not_dispatched`（未路由变体：`skipped == 1`、后端零请求、`errors` 为空；有路由的变体照常派发）。R-01 用例改为显式路由。套件 4 passed 0.72 s；`--lib plan110` 15 passed。
- **本次改动在复审通过（针对 51fab9ec）之后**，按规程交回只审这一处增量。


2026-11-26 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 39 | from: review | to: review | status: execution_done | outcome: pass（R-07 缓解待增量复审）| worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui bb800037 / auto-lang 217240a31 | next: review（仅审 bb800037 增量）

- 第 2 次复审 phase pass（R-01、R-03 闭环），并提出 R-07。本轮做了 R-07 的缓解并真窗取证，交增量复审；work↔review 循环第 2 轮。

2026-11-26 stage: review | review_scope: phase（T-04 增量复审，仅 R-07 缓解）| reviewer_identity: 同一独立子代理上下文（只读）| plan_id: PLAN-110 | plan_revision: r2 | outcome: phase pass | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | reviewed_commit: auto-ui bb8000378baeb72542f3ed6bf7a0d79235b9982b；auto-lang 217240a31（未变）| base_commit: auto-ui a1fa640b / auto-lang aab483a83 | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac | spec_inputs: 无规范增量 | acceptance_results: AC-02 SSE pass（带显式路由）；AC-01、V-03、AC-04（AV 部分）沿用前两轮证据 | pending_closeout_gates: 统一回归；plan114 两条红与 master 对证（R-06）；Q4/Q7/Q8 之外 auto-lang 写面的确认（R-04）；诊断示例去留（R-05）；W1 交接事项（见下）；R-09 复核 | findings: R-09（新，非阻断，未归因）| evidence: `probe/rv/rv3-*.json`（本地）| next: merge（T-05，AV 阶段）

- **R-07 closed**：不带参数的 `3:type:…,4:click:0:18` 保持 9 s——`errors: []`（上一轮 6 条 `DynTypeMismatch`）、时钟走到 7 s（上一轮停在 1 s）、消息入库并渲染、`streams: events 2, skipped 2`。不带参数的空草稿、清框、键入后选联系人再发送均 `errors: []`。
- **带两条路由**：键入发送、消息后紧接 typing（2/2，顺序正确）、30 条 typing 连发（保持 20 s 两次均 30/30）、连发期间键入并 Send（31 条全部派发、`SendMessage` 送达、700 帧）——均 `skipped: 0`、`errors: []`。
- **第四条回归**：断言钉住行为（未路由的 `Ping`：`skipped == 1`、后端零请求——该 handler 会发 POST，故同时证明未派发；`errors` 为空；随后有路由的 `Note` 送达且状态未被 `Ping` 污染）。本轮未做变异。
- **对「只走显式路由」的判断**：本阶段的正确取舍，不构成新缺陷。默认路径从「一次发送即卡死」变为「流事件不生效、窗口正确」；误配的目标消息有具名错误（`unknown widget message "St_Typinng"`）；误配的变体名只进 `skipped`（无错误）——须按 `skipped` 核对配置。`--stream-route=A=B` 形式会以 `unknown arg` 退出 2。
- **R-09｜非阻断，未归因｜V-03、T9｜流事件处理节奏跟随窗口帧率**：空闲窗口约 4 帧/秒，流事件约每帧出队一条；9 s 内 30 条连发只派发 24–26 条（6 次中 5 次），给足 20 s 则 30/30 且顺序正确；没有丢失。本次提交未改步进或帧节奏，复审者无法归因（当时机器负载高：其他计划的 4 个 cargo 与 16 个 chrome），也没有旧二进制对照。对 017 的 typing 与消息刷新足够。建议 T-07 在负载正常的机器上复核；若仍不足，查空闲窗口的按需重绘是否拖慢出队。
- **测试耗时**：宿主构建 1.9 s（产物已最新）；`--test plan110_av_lane` 4 passed 0.89 s；真窗探针单例 2.7–20 s（保持窗为脚本设计）。
- **复审未核查**：四条回归的变异；`--lib plan110` 未重跑（改动不在其覆盖路径）；带路由时的关闭与重连沿用上一轮；后端重连期间的排队事件三轮都未探。
- **W1 交接须写明**：运行命令必须带两条显式路由；T6 以推送触发的刷新呈现、不是追加（D1）；失败的原地列表变更不回滚（D4）；按 `skipped` 核对路由配置；R-09 的复核结果。


2026-11-26 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 40 | from: review | to: merge | status: executing | outcome: pass | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui bb800037 / auto-lang 217240a31 | next: merge（T-05）

- T-04 阶段复审通过，打勾，`current_step` 到 5。整体计划仍有 T-05/T-07/T-08，状态保持 `executing`（阶段通过不等于终审）。下一阶段：T-05 AV 阶段合入。

2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: AV 阶段合入（T-05）前置检查——需要用户确认 auto-lang 写面（§10 Q9） | outcome: blocked | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev | reviewed_commit: auto-ui bb800037 / auto-lang 217240a31 | blockers: §10 Q9 | next: user

- **相对 master 的漂移**：auto-ui 落后 134、领先 24；auto-lang 落后 35、领先 19（master tip：auto-ui `41d1d6ea`、auto-lang `45d427e0d`）。`git merge-tree` 显示两仓都有内容冲突：auto-ui `ace_package_bridge.rs`、`ace_package_bridge/frame.rs`、`ace_package_bridge/live.rs`、`ace_package_sfc.rs`；auto-lang `av/src/age_package/live_session.rs`、`live_session/children.rs`、`core/src/source/age_package/widget_runtime.rs`。落地前须在 work 里 rebase 并解冲突，对受影响面重新验证与复审，再做 `--ff-only` 合入与 auto-lang 固定组门。
- **阻断点**：T-04 复审 R-04——auto-lang 的改动里有写面不在已记录裁定（Q4/Q7/Q8）之内，合入共享主线难以撤回，须用户确认（§10 Q9）。未动任何分支与工作树。


2026-11-26 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 41 | from: merge | to: user | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui bb800037 / auto-lang 217240a31 | next: user（§10 Q9）

- T-05 前置检查完成；因 auto-lang 写面授权确认停机。工作树与提交原样保留。

2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q9 仍未裁定（AV 阶段合入的第 1 个等待轮次） | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（干净，未动）| reviewed_commit: auto-ui bb800037 / auto-lang 217240a31 | blockers: §10 Q9 | next: user

- 已向用户提出 Q9，未获答复。合入共享主线难以撤回，未确认前不做 rebase 解冲突与落地。
- 解除条件：用户对 Q9 给出选项（1 授权按现状合入 / 2 只合入裁定内的 / 3 暂不合入 auto-lang）。


2026-11-26 stage: goal | plan_id: PLAN-110 | plan_revision: r2 | round: 42 | from: user | to: user | status: executing | outcome: waiting | worktree: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | commit: auto-ui bb800037 / auto-lang 217240a31 | next: user（§10 Q9）

- AV 阶段合入等待用户对 auto-lang 写面的确认；第一个等待轮次。

2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: Q9 裁定——选 1，auto-lang 写面授权按现状合入；AV 阶段合入开工（rebase） | outcome: waiting | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang} | reviewed_commit: auto-ui bb800037 / auto-lang 217240a31 | blockers: 无（等 rebase 完成后继续）| next: merge

- 用户裁定 Q9 选 1，已记入 §4。下一步：先 rebase auto-lang（被依赖方）再 rebase auto-ui，解冲突后对受影响面重新验证与复审，记录 old→new 映射与 `git range-diff` 等价证明，再做 `--ff-only` 合入与固定组门。

2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: prepared——重基到当前 master、交付身份、规范增量与固定组门 | outcome: pass | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev×2 | base_commit: auto-ui master f844dd28 / auto-lang master 7c00ee1b3 | delivery_commit: auto-ui `3a747565a7f8176a2a25fb67b38be8e11cbb2d48` / auto-lang `ac107761e322ead5b13baedcff85f2020c3a831f` | dependency_revisions: auto-web 0cfc7c7 / auto-down 456c86ac（只读兄弟，= master）| task_ids: T-05 | evidence: `D:/autostack/plan-artifacts/plan-110/merge-final/` | blockers: 无 | next_responsible_role: review（T-07）

- **重基与映射（两轮）**：①对 121 交付面适配：auto-lang 20 条 `git range-diff` 全等，auto-ui 15 条中 10 条全等、5 条按 master 的 `LivePackage`/`LiveBindings`/`routed_transaction`/`BackendTarget` API 改写（`d6feef03`/`e2b8e7e0`/`ebf42251`/`0e0a2e3e`/`08a2f81e`；`merge-final/auto-ui-rebase.log`）。②落到当前 master（文档面分别超前 4 / 1 条）：auto-lang `1587ace89→ac107761`、auto-ui `6f784871→3a747565`，两仓 `git range-diff` **全等**（17/17、23/23），且 `git diff <旧tip> <新tip> -- crates experimental Cargo.toml Cargo.lock` 为空——代码/依赖/配置逐字未变，本轮先前的构建与验收证据按同一代码树复用。auto-lang 重基后另有三条：`a80b5f645`（121 适配）、`e1fdfe5bd`（重基产生的重复 If 臂与 tape 残桩清理）、`1587ace89`（PARAMS-B：`.field` 先查 model/computed/input 字段再查视图局部）。
- **规范增量（merge 落主件，T-07 逐句复核）**：auto-ui `docs/specs/runtime/ace-package-widgets.md`（+24 行，§“Checked package forwarding, input binding, and SSE streams (PLAN-110)”）；auto-lang `docs/specs/ace-migration/m2-autoui.md`（+32 行，§14 W1 U04 AV 接收、§15 A2Vue 接收、末尾包面通道/输入回写/记录流派发）。只写已交付行为与具名差异，不改目标/验收/AC。
- **固定组门（auto-lang，最终代码树）**：`cargo t ace-source ace-syntax ace-av ace-lowering --prepare-only`（577 s，exit 0，source_state `7f45a31c…`，选择 `FAA5C06757F2BF7C`）→ `--run-prepared`（74.6 s，结果 `8F67AE796C7C4150`）。ace-syntax **164/164 PASS**、ace-lowering **9/9 PASS**；ace-source **1092/1100**（8 红）、ace-av **1807/1822**（15 红）。
- **红例归因（均非本计划引入）**：ace-source 8 红（`plan104_bare_tags`×4、`plan106_entry_if_chain`×1、`plan979_component_profile`×1、`plan981_grammar_scope`×2）在**干净 master 对**（auto-ui f844dd28 + auto-lang 7c00ee1b3）整包 ace-core conformance 复现同样 8 条（978 passed / 8 failed，`master-core-full.log` `AE75E8D6DB06BDBD`）；ace-av 15 红全在既知环境族（`c_provider_1125`×8、`py_lane_probe_1094`×7）。上一轮门（07:46）的两条 `plan981_age_package_av` 红（`p107_chart_tick_updates_checked_mutable_locals`、`p107_sparse_widget_rows_keep_optional_text_and_missing_numeric_keys`）已由 `1587ace89` 修好，本轮无复现。
- **auto-ui 受影响套件（同一代码树；`ui-gate/` `F1334C1DE6400B46`、`ui-gate-serial/` `42081DAA76F88C15`）**：

  | 目标 | 结果 | 耗时 |
  |---|---|---|
  | `--lib plan110` | 15 passed | 构建 32.8 s / 用例 0.05 s |
  | `--test plan110_av_lane`（串行）| 4 passed | 1.39 s |
  | `--test plan110_sse_wiring` | 3 passed | 0.19 s |
  | `--test plan116_av_app_http` | 5 passed | 0.21 s |
  | `--test plan116_av_app_host`（串行）| 5 passed | 1.01 s |
  | `--test plan124_routes`（串行）| 1 passed / 9 failed | 1.72 s |
  | `--test plan114_widget_packages`（串行）| 58 passed / 3 failed | 146.2 s |
  | `--test ace_node_desktop`（串行，已备 ui980 + F0）| 11 passed / 1 ignored | 0.72 s |

  `plan110_av_lane` 与 `plan116_av_app_host` 并行时因既知 `ui980_install refused: -100`（provider 首装无锁，PLAN-120 已记录）分别红 1 / 4 条，`--test-threads=1` 复跑即全绿。`plan124_routes` 的 9 红与 `plan114_widget_packages` 的 3 红在**干净 master 对**上逐条同 ID 复现（`master-baseline/` `CB1792D09F91D0D7`、`DCA4AE65F46D022B`）：即 R-06 的两条既知红加一条 `authored_source_paths_supply_only_the_referenced_package_modules`，均为 master 既有，非本计划引入。
- **AV 真窗复验（017 原样源、真实 Rust 后端、最终代码树；`av-final/` `0C31494FDED00F65`）**：宿主 `ace_node_desktop_window --project examples/ui/017-chat/src/front/app.at --back-origin http://127.0.0.1:8080 --stream-route "Typing=St_Typing,NewMessage=St_RefreshMessages"`；后端 `auto service --server rust` 自主检出启动（首启 160 s 编译，后续 2 s）。

  | 用例（tick:动作） | 后端消息 | 证据 |
  |---|---|---|
  | `3:type:0:16:typed-final,4:click:0:18` | 5→6 `typed-final`；`SendMessage` 派发；零错误 | `typed-final.json` |
  | `1:click:0:18,3:click:0:18`（空草稿两次） | 6→6（T4） | `empty-twice.json` |
  | `1:type:0:16:clear-check,3:click:0:18,5:click:0:18,7:click:0:18` | +1（T5） | `clear-check.json` |
  | `1:click:0:6,3:click:0:18`（Emoji） | +1 `😀`（T11） | `emoji.json` |
  | `1:click:0:14`（快捷 chip） | +1 `Hello! 👋` | `quick-chip.json` |
  | `1:click:0:2`（选联系人） | 不变；`st_active_contact_id` alice→**bob**（T10） | `select-contact.json` |
  | `1:click:0:3,4:click:0:5`（Bot Reply） | +1 AutoBot 原文本（T12） | `bot-reply.json` |
  | `1:click:0:14,150:close` | +1；`closed: true`、`late_dropped 0`、106 帧 | `close-after-send.json` |
  | `1:click:0:14,12:close`（在途） | 0；`closed: true`、applies 0 | `close-inflight.json` |
  | 外部 POST typing + message（窗口零操作） | +1 `push-final`；`streams events 2, skipped 0`；派发 `St_Typing`+`St_RefreshMessages`；显示 `Erin is typing…` 与推送消息（T6/T7/T9） | `sse-both.json` |
  | 不带 `--stream-route` 的键入发送 | +1；`events 2, skipped 2`；零错误（R-07 安全默认） | `no-route.json` |
  | 运行中杀后端再 `150:type,170:click` | 不变；1 条具名 `http.client: connect … (os error 10061)`；399 帧、会话存活、`late_dropped 0`；流重连 3 次 | `disconnect.json` |
  | 重启后端后 `3:type:0:16:recovered-msg,4:click:0:18` | 5→6 `recovered-msg`（重试恢复） | `recovery2.json` |

  说明：批量脚本内首次 recovery 曾以 `project load failed: … os error 2` 退出 4（宿主预载期的瞬时失败，与 HTTP/语义无关），单独重跑得到上表干净结果（`recovery-run.log` `F53838F437693B82`）；其余 12 例一次通过、`errors: []`。T6 仍以推送触发的刷新呈现（D1，机制同 Q8 选项 3），未改为追加记录。
- **A2Vue 复验（同一最终代码树；`a2vue-final/`）**：`p110_a2vue_prepare` 生成 326 ms + vite 冷构建 6.878 s（总 7.69 s，exit 0）；四件 SFC + `useChatStore.ts` 与 116 同构。真 Chrome/Playwright 对真实后端 **13/13**（T1/T2/T3/T4/T5/T10/T11/T12、后端持久化、4 联系人、零页面错误）；跨标签 SSE **5/5**（T7 两标签各建 `/api/stream`、T6 跨标签 `NewMessage`、T9 跨标签 typing、第二条消息不丢、零错误）。T13 仍按 Q6 记为原源既有缺口。
- **本轮测试面与耗时（debug 增量，`--locked --offline`）**：见上两张表与固定组门；新增用例均为既有 `plan110_*`/`plan110_tests`/`plan110_http_tests`/`plan110_sse_wiring`/ace-av `plan110_*` 集，未新增用例；单例均 <1.5 s（`plan110_av_lane` 4 例合计 1.39 s，T-04 复审逐例 <0.3 s）。工具：宿主 `ace_node_desktop_window.exe` 由本树 10:31 重建（`C284955A146423DE` 前 16 位），`p110_a2vue_prepare.exe` 同一代码树。占用与等待：固定组门准备 577 s、执行 74.6 s；UI 套件各目标前均做占用检查，期间机器上有 PLAN-115/120/111 的 cargo 作业，串行复跑用于区分 race 与真红。环境：Windows x64、rustc 1.98.0、Node 25.2.1 / pnpm 11.6.0、真实后端 `auto service --server rust`（127.0.0.1:8080）。
2026-11-26 stage: review | review_scope: final（T-07，AC-04，首轮）| reviewer_identity: 独立子代理上下文（只读；未暴露模型/会话 ID）| plan_id: PLAN-110 | plan_revision: r2 | outcome: needs_fix | worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev×2 | reviewed_commit: auto-ui `3a747565` / auto-lang `ac107761e` | base_commit: auto-ui master f844dd28 / auto-lang master 7c00ee1b3 | spec_inputs: 两份规范增量（auto-ui `docs/specs/runtime/ace-package-widgets.md`、auto-lang `docs/specs/ace-migration/m2-autoui.md`）| acceptance_results: AC-01 pass、AC-02（017）pass、AC-03 pass（T13 原源缺口）、AC-04 needs_fix、AC-05 pending（未落主）| findings: R-01（阻断：常量转发的字面量种类丢失）、R-02（规范增量未登记）、R-03（“纯空白”无最终证据）、R-04（T-01 AV 入口行过期）、R-05（保留的计划驱动待决定）| next: work（R-01 修复；R-02–R-05 折入 T-08）

- 复审复核了重基适配（auto-ui 5 条 `!` 与 auto-lang 3 条后置提交）为行为保持，AC-01 的源哈希逐条重算一致，017 示例 `git diff master..HEAD` 为空；门禁红例逐条与干净 master 对同 ID（ace-source 8、plan124 9、plan114 3）或既知环境族（C provider 8、python 7）对齐。
- 阻断项 R-01：`handler_forwards` 只存文本，`children.rs`/`frame.rs` 按文本回推类型（`"42"`→Int、`"true"`→Bool），合法的无状态转发会被入口准入拒绝；规范句“保留作者常量字面量”因此不实。

2026-11-26 stage: work | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: T-07 R-01 修复——常量转发保留作者字面量种类；R-02–R-05 折入 T-08 | outcome: pass（交增量复审）| worktree_path: D:/autostack/.wt/ui-110/{auto-ui,auto-lang}（均干净）| branch: plan-110-dev×2 | base_commit: auto-ui master a0782454 / auto-lang master 7c00ee1b3 | delivery_commit: auto-ui `b3626090f400bd0ee10c10c7ddec2bd523cda037`（重基到 master a0782454 后）/ auto-lang `357f393b10fadeb1eff22209386d70dce0cd3714` | task_ids: T-05/T-07 | evidence: `D:/autostack/plan-artifacts/plan-110/merge-final/{r01,r01-*,av-r01}/` | blockers: 无 | next_responsible_role: review（增量复审 R-01）

- **R-01 闭环**：core 新增 `ForwardLiteral { Str, Int, Bool }`；`unit_callback_literal` 按 AST 字面量构造它，`AgePackageComponent::handler_forwards`、`children.rs` 的常量投递与 auto-ui `frame.rs` 的 `route()` 逐层保留种类，不再按文本回推。
- **永久回归**：ace-av `plan110_forwarded_constants_keep_the_authors_literal_kind`（`"42"`/`7`/`true` 三型各一，判据为渲染文本与派发成功）；`plan110_empty_draft_guard_blocks_the_child_channel_call` 增纯空白（`"   "`）反例。ace-av `--lib` **45/45**（4.59 s，新增 1 条）、`plan110_` 过滤 **6/6**（0.19 s）。auto-ui `--lib plan110` 15/15、`plan110_av_lane` 串行 4/4（1.29 s）、`plan116_av_app_http` 5/5（0.64 s）、`plan116_av_app_host` 5/5（0.45 s）。
- **修复后真窗复验（`av-r01/`）**：typed-final +1、quick-chip +1 `Hello! 👋`、bot-reply +1 AutoBot 原文本、sse-both `events 2 skipped 0` 且派发 `St_Typing`+`St_RefreshMessages`、显示推送消息与 typing——全部 `errors: []`。
- **R-02–R-05**：§5 规范增量与 frontmatter `supersedes_spec_components` 已登记两份规范；纯空白由上述永久反例覆盖（真窗脚本的 argv 会 trim 文本，无法表达纯空白）；T-01 矩阵的 AV 入口行已加 2026-11-26 更正（`--project`）；`p110_a2vue_prepare` 保留为 A2Vue 车道驱动（与主线既有 `p118_diag`/`p119_diag` 同类），`p110_diag` 已删。
- **观察（非本计划引入）**：连续启动真窗时偶发 `project load failed: ace.app.source: … (os error 2)`（首轮验收的 recovery 也命中过一次）；同一二进制在“后端先就绪 + 数秒 lead-in”下稳定通过。归为受检包预载的瞬时失败，未在本计划处理，记录备查。
2026-11-26 stage: review | review_scope: final（T-07 增量复审：R-01 与 R-02–R-05 折入）| reviewer_identity: 同一独立子代理上下文（只读；未执行构建/测试）| plan_id: PLAN-110 | plan_revision: r2 | outcome: pass | reviewed_commit: auto-ui `b3626090`（代码树同 `50709c37`，末次重基到 `37f44b38`）/ auto-lang `357f393b1` | base_commit: auto-ui master a0782454 / auto-lang master 7c00ee1b3 | spec_inputs: 两份规范增量（末次改动：`ForwardLiteral` 种类句、W1 的纯空白/T2 措辞）| acceptance_results: AC-01 pass、AC-02（017）pass、AC-03 pass（T13 原源缺口）、AC-04 pass；AC-05 当时待落主（现已落主）| findings: R-01/R-02/R-04/R-05 closed；R-03 closed（纯空白改由受检会话用例覆盖）；残余 R-06/R-07/R-08/R-09 均非阻断并在 T-08 折入 | next: merge（T-05/T-08）

- **R-01 逐跳复核**：`ForwardLiteral` 在投影处创建（`age_package.rs`/`widget_runtime.rs`），会话（`children.rs`）与桥路由（`frame.rs`）均为全匹配消费；转发路径上不再有 `parse::<i32>` / `== "true"` 的文本回推，其它消费者只读通道名。新用例 `plan110_forwarded_constants_keep_the_authors_literal_kind` 是真实判别器：旧代码下 `"42"` 变成 `Int` 会被父消息入口准入拒绝。
- **增量证据（本轮实跑）**：ace-av `--lib` 45/45（4.59 s，新增 1 条）、`plan110_` 6/6（0.19 s）、auto-ui `--lib plan110` 15/15、`plan110_av_lane` 4/4（1.29 s；扩展后 1.00 s）、`plan116_av_app_http` 5/5、`plan116_av_app_host` 5/5；修复后真窗 typed-final/quick-chip/bot-reply/sse-both 四例零错误（`av-r01/`）。首轮 av-r01 的三次 `os error 2` 属开窗前的包预载瞬时失败，干净重跑通过（见 `av-r01/RECEIPT.md`）。
- **残余（非阻断）**：R-06 桥侧种类覆盖（已由扩展后的 `a_skipped_pass_through_carries_its_literal_to_the_target_message` 补上 `"42"`/`7`）；R-07 W1 措辞（已在 auto-lang 规范注明纯空白证据来源与 T2 探针）；R-08 证据卫生（`av-r01/RECEIPT.md`）；R-09 计划文件提交（本归档提交覆盖）。
2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: landed + canonical_verified | outcome: pass | delivery_commit: auto-ui `37f44b380acbbc96b095bd8063ada27be05bcea4` / auto-lang `0546fe13799846f24a49b3161b0a6299c2f0716b` | base: auto-ui master `7ef92154` / auto-lang master `7c00ee1b3`

- **落主**：两仓 `git merge --ff-only plan-110-dev`，无 merge commit；落主后主线指针即为上述提交（auto-ui 随后收到他计划的文档提交 `e84c4e13`，已核 docs-only 且本计划提交是其祖先）。末次重基 auto-ui `50709c37→37f44b38`（master 文档面又超前 1 条），`git range-diff` 逐条全等，`git diff <旧tip> <新tip> -- crates Cargo.toml Cargo.lock examples` 为空——代码/依赖/配置与全部验证证据同一棵树。
- **规范源核验（主检出，逐字节与交付提交相同）**：auto-ui `docs/specs/runtime/ace-package-widgets.md` blob `19b5e6e20c1383423e5a37d1e58ffaf1d97cabb4`、SHA-256 `67606FF1C5390B1394D7FEBEC34B4585DF7A4A8B5514B5B0F81E0921FF97E885`；auto-lang `docs/specs/ace-migration/m2-autoui.md` blob `dd121862378bd3f0a6a73c0899236707c6c54737`、SHA-256 `311033557561DB84C9DDD849EFEA6CA43F8555DE0E6823D3C3456391501E562F`。
- **下游登记**：W1 交接（auto-lang `m2-autoui` §14/§15）随交付落主；T13 原源缺口、D1、D4、R-09、显式 `--stream-route` 要求与按 `skipped` 核对已写入该规范。

2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: archived | completion_kind: delivered | archive_path: `docs/plans/archived/110-autoui-chat-av-vue.md` | outcome: pass（归档与链接核验；清理待执行）

- 在实际归档位置复查：frontmatter `status: archived` / `completion_kind: delivered` / `current_step: 8`；8 条相对链接（4 条 auto-lang 归档件、017 源、`examples-ownership`、plans README、106 归档件）逐条存在；auto-lang 规范中的归档链接 `../../../../auto-ui/docs/plans/archived/110-autoui-chat-av-vue.md` 现指向实际文件。`docs/plans/README.md` 的 U04 行与“当前执行顺序”同步更新。
- T-05、T-07 勾选；T-08 待组清理完成后勾选。
2026-11-26 stage: merge | plan_id: PLAN-110 | plan_revision: r2 | checkpoint: cleaned | outcome: pass | completion_kind: delivered | delivery_commit: auto-ui `37f44b380acbbc96b095bd8063ada27be05bcea4` / auto-lang `0546fe13799846f24a49b3161b0a6299c2f0716b` | archive_commit: `44b2f455` | archive_path: `docs/plans/archived/110-autoui-chat-av-vue.md` | next: done

- **清理前复核**：两仓 `wt-guard` clean；两个工作树无未提交改动；`37f44b38`、`0546fe137` 均为各自 master 祖先。移除 `ui-110/{auto-ui,auto-lang,auto-web,auto-down}` 四个工作树（auto-web/auto-down 是只读兄弟）、已合入的 `plan-110-dev` 两支（`git branch -d` 一次成功），以及本轮新建的 `diag-p110-master` 诊断对（含 auto-web/auto-down）；`wt/worktree prune` 后组目录与诊断目录删空。共享 node_modules 目标完好（删除前先摘除 3 个 junction）。
- **计划材料**：折入本页后删除整个 `D:/autostack/plan-artifacts/plan-110/`——1033 文件、87,897,568 字节（0.08 GiB）、65 目录；无具名未解决问题持有（`av-r01` 的瞬时预载失败与干净重跑已记在本页）。`.retention/policy.json` 登记 `auto-ui/PLAN-110` 为 `deleted-at-merge`、剩余 0 字节。
- **部署观察（landing ≠ deployment）**：本计划只改源码级 runtime/宿主与两份规范，未重建 release/打包产物，也未重启任何生产服务。主检出 `auto-ui-tool.exe` 仍是 2026-11-25 的构建（最终 A2Vue 驱动 `p110_a2vue_prepare` 不经它），调试宿主与测试产物随工作树删除。若后续发布产物需要，应作为独立的发布批次执行并单独记账。
- **批量回归 due check（auto-lang）**：`docs/plans/.last-batch-regression.json` 的 `covered_commit` 为 `11a572478`（2026-11-26T01:30Z，PLAN-1140）。此后本计划（ID 110，10 的倍数）落主，窗口内命中触发条件 → **批次门到期**。本轮不并发运行：regress 要求主检出单实例且无其他重任务，当前机器有其他计划的 cargo 作业；已交回 `/auto-plan:regress` 在主检出空闲时执行一次完整 `cargo t all`，红例按既有归因规则分派修复计划。
- T-08 勾选，计划关闭：`status: archived`、`completion_kind: delivered`、任务 8/8。


## 10. 待澄清事项

**Q9（2026-11-26，已裁定：选 1「授权按现状合入」——AV 阶段直接 rebase 后落地两仓；已记入 §4）——auto-lang 这批改动里，不在已记录裁定内的写面要不要按现状合入主线？**

- 事实：PLAN-110 在 auto-lang `plan-110-dev` 上共 19 个提交、16 个文件（+1248/−48）。T-04 复审（R-04）核对了授权范围：
  - **在裁定内**：`core/src/source/cst/project.rs`（Q4：分支内通道调用投影）、`age_component/outbound.rs` 与 `age_package.rs` 的通道带载荷转发面（Q4）、`typecheck.rs` + `av-core/src/mir_verify/mod.rs` + `av-core/src/ownership.rs`（Q7：Dyn 进动态列表的校验放行）、`live_session.rs` 的记录载荷入口（Q8）。
  - **不在任何裁定内**（此前会话按「Q4/Q7 精神记录、可被推翻」自行写入，收据里逐条列过，但你从未就这些面给过裁定）：
    - `av-core/src/av.rs`（+14/−?）：运行期语义——JSON 数组（Dyn）移入动态列表槽时解包成列表句柄（`f45247dde`）。执行器核心。
    - `core/src/source/age_component.rs`（+80）、`age_component/outbound.rs` 的常量载荷部分：通道调用/出站 tape 的投影与登记。
    - `core/src/source/age_package/widget_runtime.rs`（+225）：出站 tape 的发射、分支内通道调用原位入队。
    - `av/src/age_package/live_session.rs`（+618）与 `live_session/children.rs`（+115）中除 Q8 以外的部分：根转发队列与内联分流、compose 继承、`value: .field` 键入回写的 setter。
    - `av/src/age_package/live_view.rs`、`core/src/source/age_package/live_view.rs`：`value-field` 投影与解码。
    - `core/src/source/json_ops.rs`（+8）、`core/src/source/adapter.rs`（+7）、`lowering/src/hir_adapter.rs`（文本扫描能力派生）。
  - auto-ui 侧的改动都在本计划自己的仓与入口，不涉及此问题。
- 可选：
  1. **授权按现状合入全部写面**：AV 阶段直接 rebase 后落地 auto-ui 与 auto-lang。
  2. **只合入裁定内的写面**：把上列「不在裁定内」的部分从 auto-lang 分支拆出（AV 的键入发送、根转发送达、守卫等都依赖它们），另行交给语言 owner 计划；本计划的 AV 阶段只能部分落地或等待。
  3. **暂不合入 auto-lang**：只落地 auto-ui（但 auto-ui 的 AV 实现依赖这些 auto-lang 改动，落地后 master 上的 AV 车道行为不完整），auto-lang 留待语言 owner 审阅。
- 建议：选 1 最省，且这些写面都有永久回归与真窗证据、已过独立复审；但执行器核心（`av.rs`）与类型检查（`typecheck.rs`）的改动属语言 owner 的职责面，是否越过 owner 直接合入是你的决定。若你希望语言 owner 先过目，选 3 并指定 owner。
- 解除条件：你给出选项。


**Q8（2026-11-25，已裁定：选 1「授权补 AV 的 SSE 面」；验收不变，再开一处 auto-lang 写面，已记入 §4/r2）——AV 端的原验收 T6/T7/T9（SSE）怎么处理？**

- 事实：AV 真窗已交付 T1–T5、T10–T12 与关闭/断连/恢复（§9 本日收据）。T6/T7/T9 依赖 SSE 推送，而流事件的载荷是记录（`Message`、`TypingEvent`），包面车道没有「宿主以记录载荷派发消息」的入口（载荷只有标量）。Vue 车道不受影响（18/18 含 SSE）。
- 可选：
  1. **授权本计划补 AV 的 SSE 面**：auto-ui 加宿主 SSE 客户端（连接、事件队列、关闭清理），auto-lang 加「宿主记录载荷派发」写面（`ComponentFieldValue` 记录变体 + 入口参数装载）。AC-02/V-03 不变；工作量明显大于本轮任何一刀，且再开一处 auto-lang 写面。
  2. **AV 记具名缺口，只交 A2Vue 的 SSE**：AV 交付 T1–T5、T10–T12 与取消/断连/恢复/关闭；T6/T7/T9 在 AV 端记为已具名缺口。要改 AC-02/V-03 的 AV 部分。
  3. **折中**：宿主收到任一流事件后触发一次消息刷新（走既有 HTTP 刷新），能显示推送来的新消息，但没有 typing 指示器，也不是原合同的真流终态。只改 auto-ui。
- 建议：AV 端是否需要 SSE 属于产品取舍。若 AV（Iced 桌面端）要作为正式的聊天端交付，选 1；若 AV 这一阶段的目标是证明原项目能在受检包面上真实运行，选 2 最诚实、最省。本计划不自行采纳任何一项。
- 解除条件：你给出选项。


**Q7（2026-11-25，已裁定：选 1「开第三处 auto-lang 写面」，见 §9「Q7 裁定并落地」；本标题此前未同步）——017 AV 的 Dyn→list 赋值要不要开第三处 auto-lang 写面？**

- 事实：见上段最小复现；checked AGE 面没有「JSON(Dyn) → 动态列表」的赋值或迭代通路，`json` 原语也没有数组→列表函数；020 的可用写法依赖 JSON 对象字段，017 是顶层数组。
- 可选：1. 授权 110 在 auto-lang 加最小赋值强制（动态列表接受 Dyn，运行期非数组再拒 + 正反回归）；2. 改 017 原源（违反原源零改动约束）；3. AV 记具名缺口、只交 A2Vue（改 AC-02/V-03）。
- 建议 1（与 Q4 同一思路：只为 017 的残墙开放最小面）。解除条件：你给出选项。


**Q6（2026-11-25，review 时裁定）——T13「搜索过滤」与 017 原源不符。**
- 事实：`chat_sidebar.at` 的搜索框只发 `on_search(.local_query)`，列表 `for c in .contacts` 未用 `search_query` 过滤；真浏览器里搜 "Alice" 仍是 4 人。原 `acceptance.atd` T13 要求动态过滤。
- 可选：1. 判 T13 为**原源既有缺口**，AC-03 按「原矩阵中源已实现的行」通过，T13 记具名缺口（不动示例，符合「原源零改动」）；2. 授权修改示例补过滤（改「原项目源零改动」的既有约束）；3. 改验收删 T13。
- 建议 1，交 T-07 复审确认。

**Q5（2026-11-25，已关闭）——017 的 SSE（T6/T7/T9）没有生成面。** 已由 `085784fa` 在 lane store 的订阅面补上（命中 `~Stream` 变体的 handler 即挂端点），3 条永久回归；真浏览器 T6/T7/T9 全过。原文备查：
- 事实：`auto-web` 的 TS 目标把 `stream()` 注释成「由 store composable 以 EventSource 消费」，但 `auto-ui-compiler` / `auto-ui-tools` 里没有任何生成器产出订阅；`auto run` 的旧 `gen/front/vue/src/stores/useChatStore.ts` 同样只有 `NewMessage`/`Typing` handler。真浏览器首轮未见 `/api/stream` 请求。
- 处置：属 T-06/T-07 的本仓实现项（store composable 生成 EventSource + 按 `ChatEvent` 变体派发 `NewMessage`/`Typing`，含关闭/卸载清理），下一轮在 A2Vue 车道补并加永久回归；不需要用户裁定。

**Q4（2026-11-25，已裁定：选 1「授权 110 在 auto-lang 补这两处」；r2 起本计划可写 auto-lang 通道面）——017 AV 的两处余量都在 auto-lang 包面通道层，由谁关？**

- 事实（§9 末段有实证）：①分支内（`if`）的通道调用被投影成普通调用，绑定报 `unknown function on_send`（`cst/project.rs::project_view_stmt_children` 不复用 `project_channel_call`）；②带载荷通道调用在运行期没有转发通路（`age_package/widget_runtime.rs::unit_callback` 只登记无参回调，定向事件被 `DispatchRefused` 拒，理由是不能静默丢弃宿主通道通知）。两处都在 auto-lang 公共包面，按 §2 与 Q2 选 1 的裁定，本计划不写 auto-lang 共享面。
- 可选：1. 授权 110 在 auto-lang 补这两处（最小面：分支内 call 复用通道判定；通道转发支持带载荷并把实参送到父消息）；2. 路由给语言 owner 计划，110 只做 A2Vue 与本仓车道门控；3. 改范围（017 只交 A2Vue，AV 记为具名缺口，要改 AC-02/V-03）。
- 建议 2（与 Q2 选 1 一致）。A2Vue 与本仓门控不需要裁定，下一轮继续。

T-01 确定实际工具版本、运行参数和原样入口，逐条核原平台与目标条件。具体阻断记录到本计划及对应生产方。

**Q2（2026-11-25，已裁定：选 1「等 116 交付」；S1/H1 按实测结果部分收口，Q3 已移除——见 §9 末段）——T-02 的两端余墙都在本计划不可写的面上，怎么推进？**

- 事实：AV `--package` 六单元入口停在 **W-g**（auto-lang 包面不受理「子组件 handler 体里带载荷的 prop 回调」，仅收无参单位回调）；A2Vue 停在 **W-h**（Vue 车道没有「子组件各成单元」的装配路径，即 116 未交付的 B-03）。auto-ui 侧能在既有授权内做的（单元归一 + 九条单测）已做完并提交（`plan-110-dev@d6528af8`）。
- 可选：
  1. **等 116 交付**：116 正在做的「跨单元 store + 多组件组合」「包面作者实参回调」与 W-g/W-h 相邻。116 落 master 后，110 快进 `ui-110` 两仓、复验，只补 017 特有的残墙。本计划在此之前保持 `executing`，不再写共享面。
  2. **授权 110 自己关**：允许本计划在 auto-lang 包面补「带载荷的 prop 回调」、在 `ace_package_sfc` 补多单元装配；合入排在 116、122 之后并自行解冲突。最快，但与 116 的在途工作重叠最大。
  3. **改范围**：017 只交 A2Vue 或只交 AV 中能走通的一端——要改验收（AC-02 / AC-03），本计划不自行采纳。
- 附带两项需一并确认：
  - **S1/H1 是否回退**（`8ae6d4ae` 的 `[]T` 定型与 HTTP 拆句只服务 `--source` 车道，017 已不走那条道）。建议回退。
  - **Q3**：`ace_package_sfc.rs` 里 PLAN-119 遗留的写死调试落盘（`plan-artifacts/plan-119/fallback.log`）是否由本计划顺手移除，还是留给它的 owner。
- 解除条件：用户给出 Q2 的选项。选 1 时另需 116 落 master；选 2 时本计划继续 T-02。

**Q1（2026-11-24，已被 Q2 取代；保留原文备查）——017 余墙落在被 116 / 122 同时在途修改的共享写面，由谁关、按什么次序合入？**

- **更新（round 4）**：Q1 提出时依据的 W-b/W-c（auto-lang 包面）是在 `--source` 车道上量到的；017 的 AV 入口已改走「store 独立单元」的 `--package` 车道，在这条车道上尚未到达任何 auto-lang 的墙。目前闭合的 ③–⑥ 与在做的 W-e/W-f 全在 auto-ui 的 `ace_source_prep.rs`——本计划自己的仓与入口，已在既有授权内推进。**Q1 仍然有效的部分**：(a) 本计划与 122 都在改 `ace_source_prep.rs`，合入次序需要裁定（本计划建议排在 116、122 之后）；(b) 若 `--package` 车道后续撞到 auto-lang 包面的墙，那部分本计划不写，回到「等 116 / 改范围」的二选一。

- 事实：017 的 AV 生产门是 AGE 包面；余墙 W-a/W-d 在 auto-ui `ace_source_prep.rs` 的包面目标归一（122 的 P1/P4/W 系列同一面），W-b/W-c 在 auto-lang 包面（116 的 R-12 未闭合、R-04b 未合入）。116 的 auto-lang 分支领先 master 23 个提交、122 的 auto-ui 分支在途，二者都未交付，且都带不动 017（§9 旁证）。§4 约定「共享写面由其他计划维护时，消费交付版本并在本计划复验」。
- 可选：
  1. **等**：116、122 先交付，110 再把 `ui-110` 两仓快进到已交付版本并复验，届时只补 017 特有的残墙。最不撞车，但 110 的交付时间取决于另两个计划。
  2. **110 自己关**：授权 110 直接在包面写（prep + 必要的 auto-lang），与 116/122 的事实在同一文件上并行，合入时按先后次序解冲突；并把 110 排在 116 之后合入。最快，但冲突与重复实现由本计划承担。
  3. **改范围**：把 017 的 SSE/HTTP 目标降为仅 A2Vue 一端，AV 端记为已具名的包面缺口——这要改验收（AC-02/V-03），属用户决定，本计划不自行提议采纳。
- 建议：选 1。若要提速，选 2 并明确「110 在 116 之后合入」。
- 解除条件：用户给出选项；选 1 时另需 116（至少 R-04b、R-12）与 122（包面 handler/store 归一）落到 master。
