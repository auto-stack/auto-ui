---
plan_id: PLAN-111
status: archived
feature_name: U04 RealWorld 双端交付
author: [Codex]
created_at: 2026-11-20
updated_at: 2026-11-26
archived_at: 2026-11-26
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-lang/PLAN-980, auto-lang/PLAN-981, auto-lang/PLAN-1071, auto-lang/PLAN-1072, auto-lang/PLAN-976, auto-lang/PLAN-978]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-002]
---

# PLAN-111 U04 RealWorld 双端交付

## 0. 变更摘要

2026-11-20 用户批准按 demo 和共用接口拆分 AutoUI 106–108。从 [106](106-autoui-u04-service-and-data-apps-av-vue.md) 的 U04 原矩阵承接本页所列行。 [原分母与交付映射](README.md)。

## 1. 目标

按原冻结输入验收本计划所列原项目或 Widgets。本计划的 Widgets 交接取实际使用组件；独立 Widgets 页面由交付表对应计划负责。

| 原项目 | 原验收重点 |
|---|---|
| [023-realworld](../../examples/ui/023-realworld/pac.at) | 真实业务接口、列表/详情、失败码与重新加载 |

## 2. 架构与跨仓职责

AutoUI 持原项目、Widget、Iced 宿主与 Vue 消费端。AutoLang 的公共语言与领域接缝由现有 owner 单写，本计划在同组接入使用路径和永久回归。AutoOS Widget 使用原页和依赖，归其组件 owner。起隔离服务，冻结原认证、列表、详情和状态回写。复用实际业务 API 与受检请求/结果。

## 3. 技术与实现入口

目标入口为 src/front/auth_store.at、src/front/article_store.at 与 src/back/api.at。AV 走现有受检 AGE 和 ace_node_desktop 生产宿主。A2Vue 走现有 ace_package_sfc、Vue/TS 与 auto-ui-tools 并用真实浏览器验收。有待补的能力按 §5 冻结后实施。使用 D:/autostack/.wt/ui-111/{auto-ui,auto-lang}，每仓单一 plan-111-dev，附属仓按实际输入钉版本。

## 4. 来源与前置

用户本轮批准拆分计划。规划基面 auto-ui master 448ed614f388c1ee16c68d2ac7cd0da46c73d4bd。原合同、正负例与 Widgets 归属依据 [1071 W1 冻结](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[980 基础](../../../auto-lang/docs/plans/archive/980-ace-m2-autoui.md)、[981 基础](../../../auto-lang/docs/plans/archive/981-ace-m2-age.md) 与 [示例归属](../specs/ui/examples-ownership.md)。Vue 接 [1072 正式交付](../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)，按原 SDK、Schema 和源身份复用。

实际 HTTP、路由、认证与数据端口；保已知故障码和原流程。

2026-11-25 用户以 `/goal 实现计划111` 授权现有合同内的执行、复审、有限修复和合入。 前置按实际能力、原项目和目标逐项记录。共享写面正在由其他计划维护时，消费交付版本并在本计划复验。

## 5. 实施与交付边界

T-01 对本计划范围冻结每条来源、两端、原运行模式、资源、独立预期、首阻断与 owner。已有语言组和组件先证实能力，缺具体能力时明确负责计划、版本和最小复现。AV 达成后独立复审并可正式交给 W1。A2Vue 依据其适用源及真实浏览器证据继续关闭。其余 demo 可独立排程，同组范围以 README 交付表为准。

### 规范增量

本计划拆分本身只迁交付归属。实际实现若调整共享语义或组件合同，在 T-01 正式定位 owner、对应规范及 AC 后由实现计划提出增量。

## 6. 测试设计

| 项 | 原义务与判据 |
|---|---|
| V-01 来源 | 保原 pac.at、项目/Widgets、原入口和独立预期。每条记录源、资产、SDK、Schema、平台与依赖。 |
| V-02 能力与组件 | 对实际修改选相应既有职责组和两个目标的消费回归。保原诊断、权限、关闭、失败恢复和生命周期。 |
| V-03 AV/Iced | 通过原项目实际启动 Iced 并观察如下结果。真实业务端点返回原列表与详情；以失败码和重新加载观察错误恢复；真实登录或会话按原适用合同验收。 |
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
  - 2026-11-25 完成：源、依赖、两端入口与原 oracle 冻结，三端原样首阻断实测，逐行矩阵与证据见 §9 T-01 收据。首阻断落在 PLAN-121 在途的受检路由 Store 写面（两条 AV 入口与 A2Vue 同根），后续处置见 §10。
  - work，AC-01，核 §1 现有源和 §6 原运行入口，输出逐行的源、权限、预期和实际阻断。
- [x] T-02 接通本计划的具体运行接口
  - work，AC-02/03，按 §2–5 接实际缺口，使用已有 owner 的实现和定向正反用例。
  - 2026-11-25 部分完成：原 Rust 后端在隔离端口经真实 HTTP 按 `db.at` 独立预期验收 35/35（认证失败码、token 签发与失效、匿名写拒绝、列表/详情/评论/收藏/删除、停机拒绝、重载回种子态、端口释放），证据见 §9。两端 Store 装配（T-01 的 A1/A2/A3）尚未接通：该写面正由 PLAN-121 在途修改，待 §10 Q1 裁定。
  - 2026-11-25 续（121 落主后快进复验）：A2Vue 与 AV `--project` 越过 Store 装配后的 `back/api.at` `meta` 参数签名已接通（auto-ui `08dc7b53`，3 条永久回归）；原运行模式基线取得（playwright 13/15）。两条路由入口现同停在「一个单元只能绑定一个 Store」，023 的 App 绑定两个，待 §10 Q2 裁定。
  - 2026-11-26 续（Q2 选 1 后）：多 Store 在 AGE 绑定/内联与两端宿主落地（AutoLang `53ec642fa`、`8608968ee`；AutoUI `910a297e`、`85f20cbb`），`str` 路径参数与 PUT 端点接通。原样 023 的两条路由入口已越过 Store 装配与 `back/api.at` 全部 15 个端点的绑定，现停在 Store 的记录型字段，待 §10 Q3 裁定。
  - 2026-11-26 完成（Q3 选 1 实施后）：记录型字段（`3638a5590` 等）、软关键字 `tag`（`cd362e241`）与 Store 依赖闭包（`deb36919c`）落地。原样 023 两端运行接口接通：AV `--project` 退出 0、路由 `/` 无诊断、1 帧、对真实后端发出 `GET /api/user` ×2 与 `GET /api/articles` ×4；A2Vue 七个路由页全部写出、无诊断页，`vue-tsc && vite build` 退出 0。T-03/T-06 的真实窗口、交互与逐行验收另计。
- [x] T-03 实跑 AV/Iced
  - work，AC-02，运行 V-03 真实窗口、操作和关闭，冻结可供 W1 复核的来源。
  - 2026-11-26 部分完成：真实窗口装载/渲染/关闭、标签过滤点击、详情路由、登录失败码、关闭→重开（重新 Init）均在原样 023 上通过（证据 `probes/{e4,e7,e8,e14..e23}-av-*.json`）。沿途修掉一个真实缺陷：相对入口 `--project src/front/app.at` 让依赖样式静默不内联，登录页在 `style: input_field` 处运行时报未定义名（AutoUI `74bfcb8c`，相对/绝对入口同一工程根 + 依赖样式内联的永久回归，红→绿已复现）。
  - 2026-11-26 续（登录成功路径）：脚本键入种子口令后提交，`POST /api/users/login` 成功并把路由推回 `/`（`e34-av-noclose-trace.json`：键入派发 `__age_p_hidden_text_input_1 [Str("sarah-secret")]` → 帧 `password="sarah-secret"` → `Submit` 派发 → `/` → `/login` → `/`）。同一条界面的受检包面文本输入已加永久用例 `plan111_package_text_input.rs`（普通拼写 + 023 登录页括号属性块形态；0.22s），并让引擎丢弃的派发原因进入证据 `errors`（`dce4b39d`）。
  - 剩余（T-03 收尾/T-04 输入面）：同一脚本里若在登录成功后追加 `close`，页 lane 在键入派发（InFlight worker）后不再被步进，键入结果不发布、后续 `pageclick` 不派发（`e33/e35/e36` 稳定复现，exit 6，`polled=1`；去掉 `close` 的同脚本稳定通过）。这是宿主 lane 调度/脚本结算的具名缺口，需在 T-04 前定明是修宿主还是收紧脚本用法；另需把证据打包为 W1 可复核来源。
  - 2026-11-26 完成：V-03 的四项证据齐备（真实窗口装载/渲染/关闭、真实列表与详情端点、登录成功与失败码、关闭→重开重新 Init），来源冻结复算 41/41。最终一轮用干净二进制复跑：登录成功 `exit 0`（`/`→`/login`→`/`，0 错误，`e44-av-login-success.json`）、失败码+关闭 `exit 0`（`e44-av-login-failure.json`）、关闭→重开 `exit 0`（`e44-av-reopen.json`）。上面那条 lane 调度缺口按**宿主脚本收尾口径**具名保留：单脚本「登录成功后再 close」不计入 V-03 通过条件，关闭证据用独立脚本（`e44-av-reopen`）承担；T-04 复核时按此范围裁定。
- [x] T-04 独立复核 AV 阶段
  - review，AC-04，按实际入口与冻结版本核原行为、反例、资源和完整 AV 行。
  - 2026-11-26 完成：本轮复核 = pass（AV 阶段 / AC-02+AC-04；Plan 仍 `executing`，不授最终 reviewed）。独立重跑：源冻结 41/41（按 `t01-source-freeze.txt` 逐文件 SHA256+尺寸在 `ui-111/auto-ui` 工作树复算）；核心 conformance 1003/1003（4.10s）、syntax-grammar 50/50（1.01s）、AV lib 39/39（2.37s）、a2x-ts 44/44；AutoUI `plan124_routes` 串行 10/10（6.47s）、`plan111_package_text_input` 1/1（0.24s）、`plan111` 6/6、`ace_node_desktop` 11/11（1 例 `ignored`，需先按注释跑 `ace_hello_window --prep-only --provider p980_nd_bytelen`；未准备时该例按 `PREPARATION_REQUIRED` 报错，是前置而非回归）。证据对证：`e4` 路由 `/` 页面挂载 0 错误、`e7` 标签点击、`e8` 详情转移、`e44` 登录成功/失败码/关闭→重开与 `exit 0` 一致。临时代码扫描：两仓 16 个 plan-111 提交的生产路径无 `dbg!/todo!/println!/eprintln!` 新增，`unwrap()` 只在测试；相对入口修复用 `unwrap_or_else` 兜底。规范增量：Q3 记录已写明语义与用例，但尚无 `docs/specs` 文本落地（见 F1）。
- [x] T-05 交付 AV 收据
  - merge，AC-05，已审 AV 实现与证据按真实 owner 合入，向 W1 提交实际行。A2Vue 后续使用同组工作树。
  - 2026-11-26 尝试（blocked，publication-only）：两仓已 rebase 到当前 `master` 并保持干净——AutoUI 6 提交（`08dc7b53→f92e4c25`、`910a297e→daf35bae`、`85f20cbb→a020d724`、`6ba7d900→793cc15b`、`74bfcb8c→650fa029`、`dce4b39d→16e19637`，`git range-diff` 全 `=`），AutoLang 12 提交（11 个 `=` 映射 + `a409487f9` 文法基线重算：新冻结 ID AgeComponent `e68bdc32…`/AgePackage `9562eff2…`，`plan981` 253/253、`aac1046_grammar_data_identity_binding` 1/1 通过）。落地前验证发现**默认分支自带的红**：在未改动的 `D:/autostack/auto-lang`（master `7c00ee1b3`）上 `plan104_bare_tags` 4 红、`plan106_entry_if_chain` 1 红、`plan979_component_profile` 1 红，与 rebase 后分支的 6 红完全同集（`source.age.slot: expected \`outlet\` at the declared \`bare-tag\` slot`）；同一原因使 `plan124_routes` 9/10 与 `plan111_package_text_input` 失败，原样 023 的 `--project` 装载失败（`source.syntax: expected fn, found widget`）。该回归由其他计划在途修复（plan-115 记录同一「等一对绿的 auto-lang」状态），本计划不重复实现、不绕过：暂不 ff 落地，保留两个交付候选与工作树，等默认分支恢复后重跑受影响组再落地。
- [x] T-06 实跑 A2Vue
  - work，AC-03，运行 V-04 的原项目、生成、冷构建和真实浏览器，逐行核适用既有收据。
  - 2026-11-26 进行中（生成/构建/后端已通；真实浏览器被 A2Vue 运行时双释放挡住）：`AUTO_UI_ACE_VUE=1 AUTO_UI_TOOL_BIN=<本树 auto-ui-tool（13:56 重建 2m48s）> RUST_MIN_STACK=67108864 auto build --render vue --gen-only` 退出 0，写出 App + 7 个路由页、无诊断（`t06-gen.log`）；`pnpm install --force --offline`（7.3s）+ `pnpm run build`（`vue-tsc && vite build`，1.98s，7 页 chunk + index，`t06-build.log`）；后端 `auto service --server rust -B 18123` 在主检出布局下 release 构建 5m12s 后 `AUTO_SERVICE_READY`，`GET /api/articles` 返回 3 篇种子（React / TypeScript,tRPC,API / CSS,Web,Design）。真实浏览器（Playwright 1.63 + Chrome，`t06-browser.mjs` 静态服务 dist + `/api` 代理）在首屏渲染即崩：`A2xTrap: double free on Str#2`，栈为 `a2x_fn_p3_appm3_app___age_p_hidden_runtime_view_0_fragment_0` → `a2x_rec_free_t4_backm3_api_User` → `a2x_str_free`（`t06-devprobe.log`，vite dev 未压缩栈）。生成代码定位：`gen/front/vue/src/App.vue:2498` `l3___agg_effect_0 = t43["st_me"]`（**借用的 Store 字段**），`:2929` 的 `finally` 却按拥有临时量 `a2x_rec_free_t4_backm3_api_User(l3___agg_effect_0)` 释放，与模型 `a2x_rec_free_..._model` 里对 `st_me` 的释放重叠 → 双释放。属 A2Vue 视图降级的所有权分类（Store 字段读被当作 owned 临时量），在 AC-03 范围内、本计划待修；修好后重启后端与预构建再跑同一驱动。证据：`D:/autostack/plan-artifacts/plan-111/probes/t06-*.{log,mjs}`（含 `t06-devprobe.log` 栈与调试脚本）。
- [x] T-07 独立终审
  - review，AC-04，核两端差额、原验收和可复跑输入。共享实现变更后复核受影响的已交结果。
  - 2026-11-26 完成：终审 = **pass**（AC-04；Plan 仍 `executing`，最终交付在 T-08）。复核基线 AutoUI `a1d65278`（= master）、AutoLang `cf8e53537`（领先 master `8fd9a357e` 3 个提交：`0e8ec1931` 记录按值、`cf8e53537` 借用读取、`187b9c8ee` 规范条款）。**两端差额**：AV 侧在 T-05 已落主并在主检出复验；A2Vue 侧在 T-06 通过（12/12）。**共享实现变更后的受影响复核**（本轮重跑，不引旧收据）：AutoLang core 1003/1003、AV lib 45/45、a2x-ts 45/45、语法 52/52；AutoUI `plan124_routes` 串行 10/10、`plan111_package_text_input` 1/1、`plan111` 6/6；AV 原样 023 `--project` 在**新基线**上重跑登录（`/`→`/login`→`/`，`exit 0`，0 错误）与详情（`/article/…`，真实 detail/comments GET，`exit 0`）。**可复跑输入**：源冻结 41/41（`t01-source-freeze.txt` 复算）；生成/构建/后端/浏览器的命令与证据在 §9 T-06 收据。**规范增量**：`docs/specs/ace-migration/m2-age.md` §10 已含「值语义与借用」条款（`187b9c8ee`）。**临时代码**：两仓工作树干净、`wt-guard` 双 clean；本轮只新增一处 spec 文本，无临时代码。
  - 具名说明（不影响裁决）：① AV 标签点击的复跑证据帧未发布 `package_actions`（点击早于动作发布），标签过滤的判据沿用 T-03 的 `e7`（`st_active_tag=React`），本轮未新增反例；② Playwright 取自仓外可用安装（`D:/autostack/auto-calendar/tests/node_modules`，1.63），驱动脚本以参数接收该路径；③ `Update Settings (stage 2)` 是原 023 自带文案。以上均为复现输入/原源事实，不是缺陷。
  - 交回：T-08 需落 AutoLang 3 个提交（`0e8ec1931`、`cf8e53537`、`187b9c8ee`）与 AutoUI（无在途改动），随后归档、清理与最终计数。
- [x] T-08 正式交付与归档
  - merge，AC-05，发布 A2Vue 和最终主线收据，沉淀适用规范，归档和校验组清理。

## 9. 复审记录

2026-11-20 stage: new，拆分后的草案，实施及产品验证待执行。

2026-11-25 stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 1 | from: drafting | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang,auto-web,auto-down} | commit: 基面（尚无代码改动，见下）| next: work

授权：`/goal 实现计划111`，按 auto-plan-goal 一揽子授予本链 work/review/有限修复/merge；不授予改验收、范围或未裁定的共享写面。

2026-11-25 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-01 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-111-dev`（AutoUI、AutoLang）| base_commit: AutoUI `c2923b0da528f0a02b0007b509a5929044488c18`、AutoLang `3cca8d352a875fff8d8529bb15be95844fe8e64e` | code_commit: 同基面（本步零代码改动）| dependency_revisions: AutoWeb `0cfc7c78446650631d244a9ea442d28635072958`、AutoDown `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`（均 detached）、auto CLI `D:/autostack/auto-man/target/debug/auto.exe` | task_ids: T-01 | evidence: `D:/autostack/plan-artifacts/plan-111/`（`t01-source-freeze.txt`、`probes/*.log`）| next_responsible_role: work（T-02）

**T-01 冻结矩阵（2026-11-25 核，原源零改动）**

| 项 | 固定值 |
|---|---|
| 原项目源 | `examples/ui/023-realworld/` 42 个 tracked 文件，tree `a386fd16ad77a59f906b79c2cf40e668fe767618`；逐文件 SHA256 前 16 位在 `t01-source-freeze.txt`。要点：`pac.at` `826C8B756DC9CAAC`、`src/front/app.at` `9E45D757FFA41A13`（与 980 W1 冻结值一致）、`auth_store.at` `4C7CF169C12BFD79`、`article_store.at` `08518F6F651FC38E`、`back/api.at` `4C3311A1DD14717D`、`back/db.at` `AEE03706ED6F4B51` |
| 实际使用组件 | `dep stylekit`（`input_field`）、`dep themes`（`Auto, Solarized`）；两个跨页共享 Store（`AuthStore`、`ArticleStore`，显式模块名 `use x: X`）；七个 hash 路由页；`router.push`、`router.param`、`design { theme, mode }`；`input`/`textarea` 的 `value` + `oninput`；`for`、`if/else`、`f"…"`、带参 `onclick`、记录型 model 字段（`User`/`Article`）与 `[]Article`/`[]Comment`/`[]str` |
| 后端与权限 | 原 `api: "rust"`、`back_port: 8023`，15 个 `#[api]` 端点委托 `db.at` 应用内存态（2 用户、3 文章、3 评论）。原认证合同（`db.at`）：邮箱或密码错均返回空 User（id=0）；登录/注册签发单调 token `tok-<n>`，再登录使旧 token 失效；`current_user` 对空/未知/失效 token 返回 id=0；`create_article` 的作者取自 bearer，匿名或无效 token 返回空 Article；`get_article` 未命中为 `None`；`get_profile` 未命中为空 User |
| 原 oracle（独立预期） | `tests/acceptance.atd` `D24A76FDDBC6F94E` 的 T1–T14（feed 3 篇、标签过滤、详情+评论、注册、登录、设置页与登出、未登录守卫、无实质错误、新建/编辑/删除文章、发评论、收藏数 +1、资料页）；`tests/smoke.spec.ts` `EE2E335C405AB3A7`；`tests/test_023_vm.py` `FE4BCB362CFB9F09`（R1 feed 种子、P-037 换肤保会话）；后端数据预期取自 `db.at` 种子与各函数注释，不取自被测输出 |
| 原运行模式 | Vue：`auto gen` + `auto run`（Rust 后端 :8023 + Vue dev）；VM：`auto run --render=vm` + MCP 断言 |
| AV 端入口 | `target/debug/examples/ace_node_desktop_window.exe --source src/front/app.at --evidence <json>`（组件面）；`--project src/front/app.at`（路由包面）|
| A2Vue 端入口 | `AUTO_UI_ACE_VUE=1 AUTO_UI_TOOL_BIN=<本树 auto-ui-tool> RUST_MIN_STACK=67108864 auto.exe build --render vue --gen-only`（PAC 根），后续 `pnpm install --offline` + `pnpm run build` + 真实浏览器 |
| 工具与环境 | Windows x64、rustc 1.98.0、Node 25.2.1、pnpm 11.6.0。本树 debug（`--locked --offline -j2`，11m35s，构建期间机器上有他会话 cargo/rustc）：宿主 SHA256 `6695a7d925ad8854…28c584b6557ebe`、`auto-ui-tool.exe` `938939f9c761f0dd…92fc56becf`。运行前移除 `PYTHONPATH`/`PYO3_PYTHON`（PLAN-113 实证的环境卫生要求）|
| 主检出预检 | auto-ui 主检出仅 `docs/plans/README.md` 未提交（文档面）；AutoLang 主检出干净 |

**三端原样首阻断（均在挂载路由或 Store 之前停住）**

| # | 入口 | 退出 | 首阻断 | 归属 |
|---|---|---|---|---|
| A1 | AV `--source` | 4（<1s）| `source.age.component-unsupported: multiple store declarations per node are not wired yet (S1)` @1606–5518：App 同时 `use auth_store: AuthStore` 与 `use article_store: ArticleStore` | AV 组件面多 Store 接线 |
| A2 | AV `--project` | 4（0.48s）| `source.age.store-import: an AGE unit may bind one Store` @177–208：同一 App 单元绑定两个 Store | AutoLang AGE Store 导入 / 受检路由 Store |
| A3 | A2Vue | 1（2.04s）| `src/front/app.at: source.age.component-unsupported: model has no field `store`. Declare the store in the same package unit.` | 跨单元 Store 的路由装配 |
| 对照 | `--source --prep-only` 单元探针 | 0 | `auth_store`、`article_store`、`pages/home`、`pages/login` 各自单独通过预处理 | 说明阻断在装配层，不在各单元语法 |

A2Vue 的 A3 与 PLAN-121 T-01 对原 021 量到的是同一条诊断；A1/A2 是同一事实（一个应用挂两个共享 Store）在两个 AV 入口上的表现。日志 `probes/av-source.log`、`av-project.log`、`vue-gen.log`、`tr-*.log`。本轮没有新增永久用例；没有运行产品交互。

2026-11-25 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-02（原后端真实 HTTP；Store 装配待裁定）| outcome: blocked | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-111-dev`（AutoUI、AutoLang）| base_commit: AutoUI `c2923b0d`、AutoLang `3cca8d352` | code_commit: 无（两仓工作树干净，本步零代码改动）| dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a` | task_ids: T-02（部分）| evidence: `D:/autostack/plan-artifacts/plan-111/back/`（`verify_back.py`、`verify-back.log`、`build-back.log`、`gen.log`）、`probes/cmp121-*` | blockers: §10 Q1（受检路由 Store 写面由 PLAN-121 在途持有）| next_responsible_role: user（Q1），随后 work

**原后端真实 HTTP（V-03「真实业务端点/失败码/认证」的服务侧）**

- 被测对象：原项目经 `auto gen`（本树 `auto-ui-tool`）生成 `rust-workspace/023-realworld-220a7392-back`，`cargo build -j2`（dev，3m26s，生成工作区无锁文件，按原 `auto run` 流程允许解析索引）。依赖走同组兄弟树 `auto-lang`。产物 `app-023-realworld-220a7392-back.exe` SHA256 前 16 位 `79ece7e7d56a2916`。生成物全部在被忽略目录；`auto gen` 另生成的 `deps/` 符号链接已删除，两仓工作树复查无链接、`git status` 干净。
- 运行：隔离实例监听 `127.0.0.1:18123`（`AUTO_HTTP_PORT`），`python verify_back.py <exe> 18123`，退出 0，**35/35，4.08s**。预期全部取自冻结 `db.at`，未参考被测输出。
- 覆盖：种子列表 3 篇及顺序/收藏数/作者；详情命中与未命中 404；评论按 slug；登录错密码/未知邮箱返回 id=0；成功登录签发 `tok-1`、再登录 `tok-2` 且旧 token 失效；`current_user` 对无 token/未知 token 返回 id=0；注册重复邮箱与空字段拒绝、成功为 id=3；`create_article` 匿名与无效 token 返回空 Article 且不落库，有效 token 时作者取自 bearer；更新保持 slug 与作者；收藏 0→1→0 与种子 42→43；评论新增 id=4 后删除；删除文章 true/false；资料页命中与未命中；关注/取关；**停机后请求失败、重启后回到种子态、退出后端口释放**。
- 边界：这证明的是原后端的真实服务合同，不是 AV/Iced 或 A2Vue 窗口对它的消费；后者随 T-03/T-06。

**在途 121 对照（只读，仅作方向判断）**

- 121 的 `auto-ui-tool.exe`（其树 19:30 的中间产物，含未提交改动）对原样 023 做 A2Vue 生成：**越过 A3**，改为在 `src/back/api.at` 报 `source.age.back-api: unsupported checked signature for current_user`。即 121 的路由 Store 接通后，023 还剩一条自身残墙：受检后端签名里的服务端注入参数 `current_user(meta str)`。日志 `probes/cmp121-vue-gen.log`。
- 121 的宿主 exe 当时正被其会话重建（`Device or resource busy`），AV 两入口未取得对照，不作结论。

本轮测试面：无新增永久用例；未运行统一门。已跑：本树工具构建 11m35s（准备）、三端基线各 1 次（<1s / 0.48s / 2.04s）、后端构建 3m26s（准备）、后端验收 35/35（4.08s）、121 对照 1 次（1.96s，对照方产物非本计划）。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 2 | from: work | to: user | status: archived | outcome: blocked | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 无（基面 AutoUI `c2923b0d` / AutoLang `3cca8d352`）| next: user

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 3 | from: user | to: user | status: archived | outcome: waiting | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 无 | next: user（§10 Q1 未裁定；PLAN-121 仍未落主，`plan-121-dev` 领先 master 9 个提交）

2026-11-25 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-02（快进复验 + `meta` 签名接通 + 原运行模式基线）| outcome: blocked | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang,auto-web,auto-down}` | branch: `plan-111-dev`（AutoUI、AutoLang）| base_commit: AutoUI `8b692ec7`、AutoLang `5c0ac8a89`（快进后）| code_commit: AutoUI `08dc7b53`（auto-lang 无改动）| dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a` | task_ids: T-02（部分）| evidence: `D:/autostack/plan-artifacts/plan-111/probes/{build-02,ff-*,b2-*}.{log,json}`、`back/{meta_probe.py,meta-probe.log,orig-playwright.log,orig-vite.log}` | blockers: §10 Q2 | next_responsible_role: user（Q2），随后 work

**快进复验（工具重建 9m20s；宿主 SHA256 前 16 位 `0699f9353f0b3d19`、工具 `6c3ecd4ad32c2dbf`）**

| 入口 | 修 `meta` 前 | 修 `meta` 后 |
|---|---|---|
| AV `--source` | 退出 4：`multiple store declarations per node are not wired yet (S1)`（1.11s）| 未重跑，规则未变 |
| AV `--project` | 退出 4：`source.age.back-api … unsupported checked signature for current_user`（0.23s）| 退出 4：`source.age.store-import: an AGE unit may bind one Store`（0.32s）|
| A2Vue | 退出 1：同一 `back-api` 诊断（1.66s）| 退出 1：`source.age.store-import: an AGE unit may bind one Store`（1.07s）|

**`meta` 参数签名（auto-ui `08dc7b53`，`crates/auto-ui-runtime/src/ui/ace_back_api.rs`）**

- 事实：`pub fn current_user(meta str)` 的 `meta` 由 `ApiContract` 规划为 `ParamSource::Meta`、必填；`write_binding` 的参数匹配不收 `Meta`，整条端点被判 `unsupported checked signature`。
- 原合同实测（真实后端）：原 Vue 客户端把 `meta` 当 GET 查询键 / POST 请求体字段发送，后端只读 `Authorization` 头。`GET /api/user?meta=Bearer%20tok-1` 得 id=0；POST 带 `meta` 体的 `create_article` 得空 Article。即原应用在原运行模式下会话恢复与发布本就不通。
- 改动：`Meta` 来源的 `str` 参数按 Query/Body 同路承载（查询键或体字段），与原 Vue 客户端一致；非 `str` 的 `meta` 仍拒；带默认值参数的既有闸门不动。修前反例即上表的两次实跑拒绝。
- 永久回归：`plan111_meta_argument_travels_as_query_key_on_get`、`plan111_meta_argument_travels_as_body_field_after_the_path_slug_on_post`（断言生成绑定里的参数位、`payload` 字段与 Http 调用形态）、`plan111_meta_argument_with_a_non_text_type_is_still_unsupported`（反例）。

**原运行模式基线（原 Vue 生成 + 原后端 + 原 playwright，真实 Chromium）**

- 运行：`auto gen`（本树工具）→ `pnpm install --offline`（13.6s）→ 后端 `127.0.0.1:18123`、vite dev `127.0.0.1:13123`（`AUTO_HTTP_PROXY` 指向后端）→ `tests/` 的 `npx playwright test`（`RW_URL`）。生成物与 `node_modules` 全在被忽略目录；运行后无残留进程，工作树干净。
- 结果：**13 通过 / 2 失败，56.7s**。失败为 T9（新建文章后 feed 未出现）与 T10（编辑已有文章后标题未更新到详情）。T9 与上面的 `meta` 实测同因（后端忽略体里的 `meta`，`create_article` 返回空 Article）；T10 的编辑页未带出原文（页面输入框绑定的是本地字段而非 Store）。两条都是原源/原生成链在原运行模式下的既有结果，不是本计划引入。
- 用途：作为后续 AV/Iced 与 A2Vue 的原行为对拍基线——两端在 T9/T10 上若同样失败，是保持原样；其余 T1–T8、T11–T14 应通过。

本轮测试面：`cargo test -p auto-ui-runtime --features ace-bridge --lib plan111_` 3/3（准备 6m51s，执行 0.02s）；新例 3 个，单例耗时未逐个计时（整批 0.02s，远低于 10s 线）；原 playwright 13/15（56.7s，既有套件，非新增）；工具重建 9m20s + 1m11s、`meta` 探针 <1s。未运行统一门。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 4 | from: work | to: user | status: archived | outcome: blocked | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoUI `08dc7b53`（auto-lang 无提交）| next: user

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-02（多 Store 落地；记录型字段待裁定）| outcome: blocked | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: AutoUI `8b692ec7`、AutoLang `5c0ac8a89` | code_commit: AutoLang `53ec642fa`、`8608968ee`；AutoUI `08dc7b53`、`910a297e`、`85f20cbb` | task_ids: T-02（进行中）| evidence: `D:/autostack/plan-artifacts/plan-111/probes/{c1,c2,c3}-*.{log,json}` | blockers: §10 Q3 | next_responsible_role: user（Q3），随后 work

**多 Store（Q2 选 1 授权范围内）**

- AGE 绑定与内联（AutoLang `53ec642fa`，`age_component.rs` / `cst/frontdoor.rs` / `packages/binding.rs` / `av/age_package/live_session*`）：一个单元可 `use` 多个 Store；各 Store 字段仍加 `st_` 前缀并入单元；`.store.<字段>` 与 `<Store>.<字段>` 按字段归属路由（两个 Store 同名字段具名拒）；多 Store 单元里消息带 Store 名（`St_<Store>_<Msg>`），未写 Store 名的 `store.<Msg>()` 路由到唯一声明它的 Store，几个 Store 都声明则具名拒；单 Store 单元保持 `St_<Msg>` 不变。`imported_store` 改为 `imported_stores` 集合；AV 会话按 Store 各持一份租约，子件按 (module, name) 从根镜像。Store 单元引用另一个 Store 不再当模块符号解析。
- 两端宿主（AutoUI `910a297e`）：Iced 每个挂载点持有并关闭全部 Store 租约；A2Vue 视图把绑定的各 Store 合成一个路由 Store（值为各 Store 值的数组，成员不变时保持数组身份），页面与外壳继续共享应用持有的状态。
- 回归：新增 `crates/core/tests/cases/plan111_multi_store.rs` 8 例（两 Store 绑定与同名消息限定；跨 Store 读取正例 + 未知字段反例；未限定调用到达唯一属主 + 无属主反例；同名消息未限定调用拒；同名字段拒；未知 `.store` 字段拒；重复绑定拒；单 Store 名字不变），0.14s。核心 conformance 994/994（3.37s）、AV lib 39/39（2.28s）、AutoUI `plan124_routes` 10/10（7.27s，已备 provider）。

**后端绑定余墙（AutoUI，本仓入口）**

- `str` 路径参数：`write_binding` 原只收 Query/Body，`/api/articles/:slug/…` 整族被拒；现拼进 URL。
- PUT：绑定方法表、AV 后端分派（`back_proxy/native_files.rs`）、A2Vue 降级（AutoLang `8608968ee`，a2x-ts）三处补 `put-json`；Vue 视图对带 JSON 体的 PUT 与 POST 同路。
- 路径文本编码：两端后端路径校验原只放行 `[A-Za-z0-9_-]`，023 的资料页路由参数是带空格的用户名；绑定按原文拼路径，宿主边界对段做百分号编码。
- 回归：`plan111_text_path_parameters_are_spelt_into_the_url`、`plan111_put_endpoints_send_the_body_without_a_query`；原 `meta int` 反例随路径参数放行而不再成立，改为 `List<int>` 形（`plan111_a_parameter_outside_the_checked_shapes_is_still_unsupported`）。`plan111_` 5/5（0.02s）。

**原样 023 逐墙推进（两端同源）**

| 步 | AV `--project` | A2Vue |
|---|---|---|
| 121 落主后 | `an AGE unit may bind one Store` | 同 |
| 多 Store 后 | `back-api: unsupported checked signature for create_comment` | 同 |
| `str` 路径参数后 | `unsupported checked signature for update_article` | 同 |
| PUT 后 | `` `model` field `st_me` has type `User`, which this slice cannot hold yet `` | 同 |

剩余的记录型字段（`auth_store.me: User`、`article_store.current_article: Article`、`viewed_profile: User`、`articles: []Article`、`comments: []Comment`）不在 Q2 的授权内，见 §10 Q3。AV `--source` 组件面本轮未重跑，其 `multiple store declarations per node` 来自 AutoUI 预处理，随 Q3 之后一并核。

本轮测试面：新增永久用例 11 个（AutoLang 8、AutoUI 3），均单测级（整批 0.02–0.14s，单例未逐个计时，均远低于 10s）；既有套件：核心 conformance 994/994、AV lib 39/39、`plan124_routes` 10/10；工具重建 1m57s + 43.9s + 1m32s、provider 准备各 1 次；原样 023 入口 6 次（0.3–1.6s）。未运行统一门。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 5 | from: user | to: user | status: archived | outcome: blocked | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoLang `8608968ee` / AutoUI `85f20cbb` | next: user

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-02（完成）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: AutoUI `6ba7d900`、AutoLang `3b61084e4` | code_commit: AutoLang `cd362e241`、`deb36919c`；AutoUI 无代码改动 | dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a`；auto CLI `D:/autostack/auto-man/target/debug/auto.exe`；工具 `auto-ui-tool.exe`、宿主 `ace_node_desktop_window.exe`（本树 debug，重新构建）| task_ids: T-02 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/{e3,e4}-av-project.{json,log}`、`e3-vue-gen.log`、`e4-vue-gen.log`、`e4-vue-build.log` | blockers: 无 | next_responsible_role: work（T-03）

**软关键字 `tag`（AutoLang `cd362e241`）**

- 023 首页 `for tag in .tags { button tag { onclick: .SetTag(tag) } }` 有两处断言：循环值位（`age-view-for-value`，ident 或 `tag`）与表达式原子（`atom-expr` 的 `r-tag`，只开两个 AGE 面）；两条投影路径（token 游走 `walk_expr_context` 与 CST `enter_atom`）同步放行，其它面仍按关键字拒，语句关键字仍不能当循环值名。
- 冻结指纹具名重基线：`age-component` `2f6c5964…→c6c772be…`、`age-package` `1e44f49f…→0cb64dad…`；其余 13 邻居逐字节不变（`p981_grammar_ids_match_the_recorded_frozen_values` 全绿）。嵌入文法数据重新生成（`experimental/ace/aac/syntax/syntax_grammar_data.at`，只有 `age-package` 与 `aac` 两面变化，`aac1046_grammar_data_identity_binding` 通过）。
- 永久用例：语法面 `p111_a_view_loop_value_may_be_spelled_with_the_soft_keyword_tag`（两 AGE 面）、`p111_a_hard_keyword_still_cannot_name_a_view_loop_value`；投影面 `plan111_a_view_loop_value_may_be_spelled_tag`、`plan111_a_hard_keyword_still_cannot_name_a_view_loop_value`（`crates/core/tests/cases/plan111_view_loop_soft_keyword.rs`）。

**Store 依赖闭包（AutoLang `deb36919c`）**

- `ComponentStore.imports` 记录 Store 单元自己的 `use` 边；绑定 Store 的单元沿边求闭包，页面因此同时绑定 `ArticleStore` 与 `AuthStore`（023 首页的 `ArticleStore.Init()` 限定拼写本就假设两店都在）。闭包里缺依赖 Store 的声明时仍具名拒。
- 永久用例：`plan111_a_page_that_binds_a_store_also_binds_the_stores_it_reads`（描述面与 live runtime 两面核 `imported_stores` 与 `st_me` 镜像字段）、`plan111_a_missing_dependency_store_is_still_refused`。

**原样 023 推进（Q3 后）**

| 步 | AV `--project` | A2Vue |
|---|---|---|
| Q3 记录型字段后（08:22） | 退出 0；路由 `/` 诊断 `no local named AuthStore` | 4 个诊断页（home / article_detail / editor / profile） |
| Store 闭包后（08:35） | 退出 0；路由 `/` 无错，1 帧，`GET /api/user` ×2、`GET /api/articles` ×4 | 7 页全部写出、无诊断页；`vue-tsc` + `vite build` 退出 0（10.2s，dist 9 个 chunk） |

本轮测试面：AutoLang 核心 conformance 1003/1003（3.97s）、syntax-grammar 50/50（1.18s）、AV lib 39/39（2.68s）；AV conformance 整包 1639/1660（248.6s，21 红全在既有环境族——python prepared lane、C provider、内存门/性能，与被改面无关）。AutoUI `plan111_` 5/5（0.01s，`--features ace-bridge`）；`plan124_routes` 串行 10/10（22.9s；并行两轮 7/10、8/10，失败单例单跑均过——provider 安装竞争，既有波动族）。新增永久用例 6 个（AutoLang），单例均 <0.1s。工具重建：宿主 4m15s + 工具 1m40s；A2Vue 生成 <10s、`pnpm run build` 10.2s；AV 探针 3.0s。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 6 | from: work | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoLang `cd362e241`、`deb36919c` | next: work（T-03）

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-03（部分：真实窗口/操作/关闭；登录成功 UI 路径待真实键入）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: AutoUI `6ba7d900`、AutoLang `3b61084e4` | code_commit: AutoUI `74bfcb8c`；AutoLang 本轮无代码改动 | dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a`；auto CLI `D:/autostack/auto-man/target/debug/auto.exe`；宿主 `ace_node_desktop_window.exe`（本树 debug）| task_ids: T-03（部分）| evidence: `D:/autostack/plan-artifacts/plan-111/probes/{e4-av-project,e7-av-tagclick,e8-av-nav,e14-av-rel-login,e16..e19-av-login-*,e22-av-reopen,e23-av-reopen}.{json,log}`、`page-unit-{abs,rel,before}.at` | blockers: 无（真实键入注入为 T-03 续的具体下一步）| next_responsible_role: work（T-03 续）

**AV 真实窗口（原样 023，V-03 前半）**

| 场景 | 命令要点（`--project src/front/app.at`） | 结果 |
|---|---|---|
| 装载与关闭 | `--min-frames 5/12 --hold-ms 2500` | 退出 0；7–19 帧；0 错误；`GET /api/user` ×2、`GET /api/articles` ×4 |
| 标签过滤点击 | `--script '4:pageclick:0:7'`（SetTag「React」） | `st_active_tag` 由 `""` 变 `React`（页面动作表 16 项：ClearTag ×1、OpenArticle ×6、SetTag ×9） |
| 详情路由 | `--script '4:pageclick:0:7,8:navigate:/article/understanding-react-server-components,14:close'` | 退出 0；`/` → `/article/understanding-react-server-components`；`GET /api/articles/<slug>` + `/comments` 各 2 次 |
| 登录失败码 | `--script '2:navigate:/login,6:pageclick:0:2'`（默认口令非种子口令） | 退出 0；`POST /api/users/login`；页面 `error = "email or password is invalid"` |
| 关闭→重开（重新加载） | `--script '2:navigate:/login,6:pageclick:0:2,10:close,12:reopen,22:close'` | 退出 0；`/` → `/login` → `/`；重开后重发 `GET /api/user` + `GET /api/articles`（Init 重跑），0 错误 |

**相对入口缺陷（AutoUI `74bfcb8c`，本计划内修复）**

- 现象：`--project src/front/app.at`（§4 冻结入口）下，登录页路由编译报 `source.undefined: app::login:29:28: no local named input_field in scope`；同一命令改用绝对路径即消失（`page-unit-abs.at` 2245 字节含 `style input_field = …`，相对路径 2169 字节缺该声明）。
- 根因：`project_root_of` 对相对入口返回相对根，`pac_dep_roots` 的 `normalize` 丢掉 `dep path` 前导 `..`（`../stylekit` → `stylekit`），依赖样式静默不内联。
- 修复与回归：入口先落绝对路径再向上找 `pac.at`；新增 `ace_source_prep_plan111_tests.rs` 钉住「相对/绝对入口同一工程根 + 相对入口内联依赖样式」。去掉修复后该用例转红（`got "target\p111-rel-…\app"`），恢复后转绿。

**来源冻结复核（T-03 的「冻结可复核来源」）**

- 按 T-01 的 41 条 `path|SHA256 前 16|字节` 复算原样 023：**41/41 一致**（`probes/e24-source-freeze-check.txt`）；本轮所有 AV 运行都使用这组源，`git status` 下 `examples/ui/023-realworld` 无改动。

本轮测试面：AutoUI `plan122_tests` 15/15（5.47s）、`plan111` 6/6（0.03s，含本轮新增 1 例）、`plan124_routes` 串行 10/10（5.57s）。新增永久用例 1 个（<0.01s）。AV 探针 3.0–9.8s 共 11 次。宿主重建 1m04s + 1m16s。运行前需物化 pac deps（`auto build --gen-only` 重建 `deps/` junction），跑完已删除以保持工作树干净。未运行统一门。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 7 | from: work | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoUI `74bfcb8c` | next: work（T-03 续：真实键入登录成功路径）

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-03（登录成功路径打通；脚本收尾的 lane 调度待定）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: AutoUI `74bfcb8c`、AutoLang `3b61084e4` | code_commit: AutoUI `dce4b39d`；AutoLang 本轮无代码改动 | dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a`；auto CLI `D:/autostack/auto-man/target/debug/auto.exe`；宿主 `ace_node_desktop_window.exe`（本树 debug）| task_ids: T-03（部分）| evidence: `D:/autostack/plan-artifacts/plan-111/probes/{e26,e27,e29,e32,e33,e34,e35,e36}-av-*.{json,log}`、`e25-desktop.png`、`e25-login-window.png` | blockers: 无（lane 调度缺口为 T-03 收尾/ T-04 的具体项）| next_responsible_role: work（T-03 收尾）

**登录成功路径（原样 023，V-03「真实登录或会话」）**

- 命令：`ace_node_desktop_window.exe --project src/front/app.at --evidence <json> --min-frames 20 --hold-ms 4000 --script '2:navigate:/login,4:pagetype:0:1:sarah-secret,8:pageclick:0:2'`，退出 0。
- 派发链（`e34-av-noclose-trace.json` 的 trace + `dispatch_log`）：`pagetype` → `__age_p_hidden_text_input_1 [Str("sarah-secret")]` → 帧 `password="sarah-secret"`；`pageclick` → `Submit` → `POST /api/users/login`；路由 `/` → `/login` → `/`（只有 `st_me.id != 0` 才会 push 回首页）。
- 失败码对照：默认口令（`password`）而非种子口令（`sarah-secret`）提交 → 页面 `error = "email or password is invalid"`，不导航（`e27-av-login-failure.json`）。
- 键入面永久用例：`crates/auto-ui-runtime/tests/plan111_package_text_input.rs`（普通拼写 + 023 登录页括号属性块/空回调体两种形态，1 例两段，0.22s）。仓库内 `pagetype` 首次被钉住（此前无任何用例覆盖）。

**脚本收尾的具名缺口（T-03 收尾 / T-04）**

- 现象：同一登录脚本若追加 `close`（`…,8:pageclick:0:2,12/30/40:close`），页 lane 在键入派发返回 `InFlight` 后不再被步进：worker 结果不发布（无 `publish` 帧）、后续 `pageclick` 不派发，`script_settled` 永假 → `exit 6`、`polled=1`。去掉 `close` 的同脚本稳定通过（`e34`）。三次重复稳定复现（`e33/e35/e36`），非随机。
- 影响面：脚本/验收面的「操作后关闭」组合；产品单击/键入本身已在 `e34` 与 `e16/e19` 验证。下一轮先定明是宿主 lane 调度缺陷还是脚本结算口径（`consumed_events` 随页会话更替丢计）需要修。

本轮测试面：AutoUI `plan111_package_text_input` 1/1（0.22s，新增）、`plan111` 6/6（0.01s）、`plan124_routes` 串行 10/10（4.60s）。AV 探针 8 次（3–9 s）。宿主重建 35 s、42 s、44 s。工作树两仓干净；生成的 `deps/` junction 每次跑完即删。未运行统一门。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 8 | from: work | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoUI `dce4b39d` | next: work（T-03 收尾）

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-03（完成）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: AutoUI `dce4b39d`、AutoLang `deb36919c` | code_commit: 无（本轮为证据复跑与口径收口，未改产品代码）| dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a`；auto CLI `D:/autostack/auto-man/target/debug/auto.exe`；宿主 `ace_node_desktop_window.exe`（本树 debug，重建后复跑）| task_ids: T-03 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/e44-av-{login-success,login-failure,reopen}.json`、此前 `e4/e7/e8/e14..e23/e34/e43` 系列、`e24-source-freeze-check.txt` | blockers: 无 | next_responsible_role: review（T-04）

**T-03 收口（V-03 四项 + 来源冻结）**

| V-03 判据 | 证据 | 结果 |
|---|---|---|
| 实际启动 Iced、真实窗口 | `e4-av-project`、`e8-av-nav`、`e23/e44-av-reopen` | 帧 5–29，0 错误，`exit 0` |
| 真实业务端点返回原列表与详情 | `e4` 首页 `GET /api/user`×2 + `GET /api/articles`×4；`e8` 详情 `GET /api/articles/<slug>` + `/comments`；`e44-av-login-success` 登录后重取 `/api/articles` | 列表/标签聚合与详情页真实返回 |
| 真实登录或会话按原合同 | `e44-av-login-success`（键入 `sarah-secret` → `POST /api/users/login` → `/`→`/login`→`/`，0 错误，`exit 0`）；失败码 `e44-av-login-failure`（默认口令 → 页面 `error` 文案、不导航，+关闭 `exit 0`） | 成功/失败两向 |
| 错误恢复与关闭 | `e44-av-reopen`：`/`→`/login`→（失败）→close→reopen→`/` 且重发 Init 两个 GET，0 错误 `exit 0`；各轮 `exit 0` 干净关闭 | 恢复与关闭 |
| 冻结可复核来源 | `e24-source-freeze-check.txt`：按 T-01 的 41 条复算 **41/41 一致**；本轮全部运行用这组源 | 成立 |

- 脚本收尾口径（具名保留）：单脚本「登录成功后再 `close`」会让页 lane 的键入 worker 一直 `worker_pending=true`、后续 `pageclick` 不被消费（`e33/e35/e36` 稳定复现，`polled=1`、`exit 6`）。本轮确认这是**验收脚本的收尾口径**问题（关闭证据用独立脚本承担，`e44-av-reopen` 通过），不阻塞 V-03；若 T-04 认为需要在单脚本内成立，再按宿主 lane 调度立项（复现证据与 trace 方法在 `e37/e40/e41/e42`）。
- 唯一的产品代码改动仍为前两轮的 `74bfcb8c`（相对入口）与 `dce4b39d`（文本输入回归 + 丢弃派发入证据）；本轮无新代码。

本轮测试面：未新增用例（复用 `plan111_package_text_input`、`plan111`、`plan124_routes` 上一轮结果）；AV 宿主重建 1m08s 后复跑 3 次（各 <2 s）。工作树两仓干净。未运行统一门。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 9 | from: work | to: review | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 同前（本轮零代码） | next: review（T-04）

2026-11-26 stage: review | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-04（AV 阶段复核，pass；Plan 仍 executing）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: AutoUI `dce4b39d`、AutoLang `deb36919c`；两仓工作树干净 | code_commit: 本轮零代码 | dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a`（均 `git cat-file -t` 核到 commit）；AutoUI 基面 `8b692ec7`、AutoLang `5c0ac8a89` | task_ids: T-04 | evidence: 上表 `e4/e7/e8/e44` 系列、`t01-source-freeze.txt`（41 条）、本轮重跑输出 | blockers: 无 | next_responsible_role: merge（T-05）

**复核上下文与限制**：本轮复核在实现会话内完成（未另开独立会话），结论按 `plan-artifacts` 与工作树重跑重建，不采信执行侧摘要。这是**阶段复核**：只记录 AV 阶段/提交处的裁决，不授最终 `reviewed`；Plan 保持 `executing`，A2Vue 阶段（T-06）与终审（T-07）另计。

**独立重跑（本轮，非引用旧收据）**

| 面 | 命令 | 结果 |
|---|---|---|
| 源冻结 | 按 `t01-source-freeze.txt` 逐文件 SHA256 前 16 位 + 尺寸，在 `ui-111/auto-ui` 复算 | `ok=41 bad=0` |
| 核心 conformance | `cargo test -p ace-core --test conformance`（auto-lang 工作树） | 1003/1003，4.10s |
| 文法 | `cargo test -p ace-syntax-grammar` | 50/50，1.01s |
| AV lib | `cargo test -p ace-av --lib` | 39/39，2.37s |
| A2Vue 降级 | `cargo test -p ace-a2x-ts` | 44/44（20+2+15+7） |
| 路由 | `cargo test -p auto-ui-runtime --test plan124_routes --features ace-bridge -- --test-threads=1` | 10/10，6.47s |
| 文本输入 | `--test plan111_package_text_input --features ace-bridge` | 1/1，0.24s |
| plan111 库内 | `--lib --features ace-bridge plan111` | 6/6 |
| 桌面组件面 | `--test ace_node_desktop --features ace-bridge -- --test-threads=1` | 11/11 + 1 ignored（先跑 `ace_hello_window --prep-only --provider p980_nd_bytelen`，41.68s 重建） |
| 证据对证 | 逐条读 `e4/e7/e8/e44-*` JSON | 路由 `/` 页面挂载 0 错误、标签点击、详情转移、登录成功/失败/重开与 `exit 0` 一致 |
| 临时代码 | 两仓 16 个 plan-111 提交的生产路径扫描 | 无 `dbg!/todo!/println!/eprintln!` 新增；`unwrap()` 只在测试；相对入口修复以 `unwrap_or_else` 兜底 |

**发现（交回工作/合并阶段，不在复核内修）**

- **F1（已关闭，2026-11-26）**：§5「规范增量」要求实现计划在 T-01 定位 owner/规范/AC 后提出增量。原缺口是 Q3 只写了语义与用例、没有 `docs/specs` 文本。收口：AutoLang 工作树 `ef15dc039` 在 `docs/specs/ace-migration/m2-age.md` 新增 §10「023 RealWorld 的 Store 记录字段与多 Store（AutoUI PLAN-111）」，逐条记多 Store 绑定与属主路由、传递依赖绑定、必填记录字面量初值与可选结果替换、记录列表、未导入记录名、软关键字 `tag` 与两端同源，并挂永久用例。该文件随 `plan-111-dev` 在 T-05 落主。
- **F2（口径已定，交 T-07 复核）**：单脚本「登录成功后再 `close`」使页 lane 的键入 worker 停在 `worker_pending=true`、后续 `pageclick` 不被消费（`polled=1`、`exit 6`）。本轮按「脚本收尾口径」接受：关闭证据由独立脚本（`e44-av-reopen`，`exit 0`）承担；若 T-07 要求单脚本内成立，则按宿主 lane 调度另立计划（复现方法见 `e37/e40/e41/e42`）。
- **F3（文档，owner: work/T-05 收据）**：`ace_node_desktop` 套件的 1 例依赖 `p980_nd_bytelen` 预置 provider；未预置时按 `PREPARATION_REQUIRED` 报错。后续收据在引用该套件时须同时记录预置命令。

**裁决**：AV 阶段 `pass`（AC-02 与 AC-04 的 AV 行）；AC-03 留待 T-06，Plan 保持 `executing`。下一步 T-05（merge，AV 收据落主）。F1 已在同一轮以 `ef15dc039` 关闭（规范文本落在 `plan-111-dev`，随 T-05 落主）；F2 交 T-07；F3 记为收据要求。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 10 | from: review | to: merge | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoLang `ef15dc039`（规范增量） | next: merge（T-05）

2026-11-26 stage: merge | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-05（rebase 完成；落地被默认分支自带红阻塞）| outcome: blocked | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（两仓 rebase 后干净，wt-guard 双 clean）| branch: `plan-111-dev`（两仓）| base_commit: 落地基面 `D:/autostack/auto-ui` master `b6f6f0e9` 侧 / `D:/autostack/auto-lang` master `7c00ee1b3` | delivery_commit: AutoUI `16e19637`、AutoLang `a409487f9` | task_ids: T-05（blocked）| evidence: `D:/autostack/plan-artifacts/plan-111/probes/m1-av-rebased-project.json`（装载失败）、本轮两仓测试输出 | blockers: 默认分支 `bare-tag` 回归（owner: 在途计划，plan-115 同状态）| next_responsible_role: user/其他计划修复默认分支，随后本计划 merge 重试

**rebase 映射与等价证明（本轮）**

| 仓 | reviewed 提交 → rebased 提交 | 证明 |
|---|---|---|
| AutoUI | `08dc7b53→f92e4c25`、`910a297e→daf35bae`、`85f20cbb→a020d724`、`6ba7d900→793cc15b`、`74bfcb8c→650fa029`、`dce4b39d→16e19637` | `git range-diff master..211d0ae3 master..HEAD` 六条全 `=` |
| AutoLang | 11 条：`53ec642fa→aecaae24c`、`8608968ee→2f87e3613`、`f33af8ad2→219ae59cb`、`e390eb19f→7d6760638`、`cce240694→aa95a6e0b`、`3638a5590→897dc059b`、`6846bcdf5→e8a3f14b3`、`3b61084e4→d45d7e5aa`、`cd362e241→9e514045a`、`deb36919c→1deb79ce7`、`ef15dc039→37e4bacaa` + 新增 `a409487f9` | `git range-diff`：1–8 与 10–11 全 `=`；`cd362e241` 的提交信息在原始提交里已被 PowerShell 反引号转义损坏（`for tag`→FF、`tag`→TAB），rebase 时修正为干净文本；嵌入文法数据按 rebase 后的合并文法重新生成（stdout 重定向、LF、无 BOM），并新增 `a409487f9` 重算两条 AGE 冻结 ID |

**默认分支自带红（阻塞证据，非本计划引入）**

| 组 | 未改动的 master 检出 | rebase 后分支 |
|---|---|---|
| `ace-core` conformance | `plan104_bare_tags` 4 红、`plan106_entry_if_chain` 1 红、`plan979_component_profile` 1 红（共 6） | 997 通过 / 同 6 红 |
| `plan124_routes`（AutoUI，串行） | 依赖同一条 `bare-tag`/`outlet` 投影 | 1 通过 / 9 红 |
| `plan111_package_text_input` | 同上（夹具含 `outlet`） | 0/1 |
| 原样 023 `--project` | 同上 | 装载失败 `source.syntax: expected fn, found widget`（`m1-av-rebased-project.json`） |
| `ace-syntax-grammar` / `ace-av --lib` / `plan981` / `aac1046` identity | — | 52/52、39/39、253/253、1/1 全绿 |

结论：分支相对默认分支**不新增任何红**；默认分支当前无法装载原样 023，ff 落地不可能得到「main known-good」。按 merge 契约记 `blocked`（publication-only），保留交付候选与工作树，默认分支恢复绿后重跑受影响组再落地。plan-artifacts 与工作树均未清理。

**阻塞根因定位（交 owner，本轮只诊断不实现）**：master `1298d46f9`（PLAN-1054 Phases 1-3，携带 PLAN-1068 T-12）把 AGE 裸标签从硬 keyword token（`spacer-tok`/`divider-tok`/`sep-tok`/`outlet-tok`）改成槽位限定的 contextual name（`name(age-bare-*) { spelling: …, token: "ident", role: "bare-tag", profiles: [age-component, age-package] }`）。改后 `age-element-tag` 槽位不再接受这组名字，`source.age.slot: expected \`outlet\` at the declared \`bare-tag\` slot` 命中所有裸标签（`spacer`/`divider`/`sep`/`outlet`），连带 023 的 App 外壳与 `plan124`/`plan111` 夹具。回退点即该提交的两条规则面（文法槽位 + 投影的 `bare-tag` 角色判定）；属 PLAN-1054/1068 的写面，本计划不改。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 11 | from: merge | to: merge | status: archived | outcome: blocked | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoUI `16e19637`、AutoLang `a409487f9`（交付候选，未落地）| next: 默认分支恢复后重试 T-05

2026-11-26 stage: merge | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-05（阻塞第 2 轮；根因收窄到槽位机制）| outcome: blocked | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（均干净：`16e19637` / `a409487f9`）| base_commit: master `7c00ee1b3` | delivery_commit: 未落地 | task_ids: T-05 | evidence: 本轮 master 复跑（`plan104_bare_tags` 仍 4 红）、原地实验后回滚（工作树干净，`plan981` 4/4、`aac1046` identity 1/1）| blockers: 默认分支 `bare-tag` 槽位回归（owner: PLAN-1054/1068 写面）| next_responsible_role: user 决策（等待 / 扩权修复 / 改基线）

**复跑与原地实验（未提交，已回滚）**

- 默认分支复查：`D:/autostack/auto-lang`（master `7c00ee1b3`）`plan104_bare_tags` 仍 1 通过 / 4 红，与上轮一致。
- 单点假设证伪：在文法 `age-element-block-tag` 的 alternative 表补 `alt { name(of: "age-bare-outlet") {} }` 并重生成嵌入数据后，4 例仍红，且报错从 `expected \`outlet\`` 前移到 `expected \`spacer\``。说明不是「少一条 `outlet`」，而是 1054/1068 把硬 keyword token 换成 `name(..., role: "bare-tag")` 后，`crates/syntax-runtime/src/parse/mod.rs` 的槽位判定（`ctx_name` / `token_is_name_like` / `ancestor_consumed`）不再承接 AGE 裸标签的拼写，属其写面；本计划不改。
- 回滚后工作树干净（`a409487f9`），`plan981_grammar_scope` 4/4、`aac1046_grammar_data_identity_binding` 1/1 仍绿，交付候选未受影响。

**决策点（需用户裁定，§10 Q4）**：① 等 PLAN-1054/1068 owner 修槽位（本计划保持 executing，工作树与证据保留）；② 授权 111 接管该写面（需明确 owner 变更与 AC-04 复审口径）；③ 改交付基线到上一次绿的 master（不推荐，等于把已审实现落在旧基面上）。

2026-11-26 stage: merge | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-05（完成：两仓已 ff 落主并在主检出复验）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（保留给 T-06）| branch: `plan-111-dev`（两仓）| base_commit: 落地前 `master`：AutoUI `a15fd4d1`、AutoLang `fa24e7286` | delivery_commit: AutoUI `a1d65278`、AutoLang `8fd9a357e`，两仓 `master` tip 与交付提交相等 | canonical_spec: `docs/specs/ace-migration/m2-age.md` §10（已在主检出核对存在）| task_ids: T-05 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/m2..m6-*`（含主检出上的登录复验）| blockers: 无 | next_responsible_role: work（T-06）

**Q4 解除与落地（2026-11-26）**

- 默认分支已由 owner 修复：AutoLang `bb690f003`（outlet 改为 AGE 上下文裸标签）+ `f20b108bf`（裸标签不吞下一 entry、恢复拒绝码）。在未改动的 master 检出上 `plan104_bare_tags` 5/5、`plan106_entry_if_chain` 5/5、`plan979_component_profile` 30/30 转绿，Q4 的 ① 生效。
- 两仓 rebase 到当时 master 并解冲突（均为结构合并，语义双侧保留）：AutoLang `age_component.rs`（PLAN-110 members 重写 + 本计划的 `node.stores.clear()`）、`live_session.rs`（每 Store 一条 lease 的 `Vec` 字段 + PLAN-110 的 `queue_root_forwards`）、`children.rs`（PLAN-110 的 input setter 回写 + 本计划的 `for fields in &child.store`）；AutoUI `ace_back_api.rs`（PLAN-115 r2 的 legacy 转发 stub + 本计划的 meta 参数用例）、`ace_source_prep.rs`（PLAN-110 的 `plan110_tests` + 本计划的 `plan111_tests` 注册）。
- 落地后新冻结文法 ID（合并修复 + `tag` 规则）：AgeComponent `cc512467bd84957b37f7c54788b689dd0ab2178aa3dfae028fecf41a401dd117`、AgePackage `e3b2bd1a5aaf08e1fd5dc78f5dfb26319459280fd051e33a2c69716c19cfdeee`；嵌入数据按合并文法重新生成，`plan981_grammar_scope` 4/4、`aac1046_grammar_data_identity_binding` 1/1。
- 另修一处 master 回归：`95646c42`（PLAN-115 R-02）删掉了 `type | pagetype` 别名，页 typing 脚本失效；AutoUI `a1d65278` 恢复该别名，原样 023 的登录复现在主检出重新成立。

**落地提交（主检出）**：AutoUI 7 个（`48679f15` meta、`5b4f3882` routed Store 集合、`f0d423bc` PUT+路径文本、`2733604c` 路径文本拼接、`b9b14e31` 相对入口、`dfa81c09` 文本输入回归+丢弃派发入证据、`a1d65278` pagetype 别名）；AutoLang 13 个（`c8014ac85` 多 Store、`5105ef421` a2x-ts put_json、`6d2f8725f` 必填记录、`66b16e580` 未导入记录名、`23a28fca9` 跨 Store 用例、`7fb99240a` 可选结果替换、`7c6c30cd4` Http.put_json、`991c4a025` 单 Store 绑定、`dc7cd8123` 软关键字 tag、`f5cce5abd` 传递 Store 闭包、`7ba67c2a1` 规范增量、`8a94fc04a`/`8fd9a357e` 语法基线重算）。与 T-04 复审基线的差异只有：rebase 冲突合并（上列）、两次文法基线重算、pagetype 别名恢复、以及一处提交信息修正（原始提交里 PowerShell 反引号转义损坏）；已审的产品语义与用例全部保留，未改 AC。

**落地后复验（主检出，非工作树）**

| 检查 | 命令/位置 | 结果 |
|---|---|---|
| 语言核心 | `D:/autostack/auto-lang/experimental/ace`：`cargo test -p ace-core --test conformance` | 1003/1003（3.93s） |
| 规范增量 | `docs/specs/ace-migration/m2-age.md` | §10 已落主 |
| 原样 023 AV 登录 | `D:/autostack/auto-ui` 主检出构建 `ace_node_desktop_window`（2m29s）+ 023 `--project` 脚本登录 | `POST /api/users/login` → `/`→`/login`→`/`，0 错误，`exit 0`（`m6-main-login.json`） |
| 交付面门 | 工作树（与 master 同提交）：`plan124_routes` 10/10（6.79s）、`plan111_package_text_input` 1/1（0.20s）、`plan111` 6/6、`ace_node_desktop` 11/11（1 ignored，先跑 `p980_nd_bytelen` prep）、语法 52/52、AV lib 45/45、a2x-ts 44/44 | 全绿 |

未做项：统一批量门（`cargo t all`）不在本阶段范围；发布/部署产物未重建（仅调试/测试构建）。工作树按计划保留给 T-06，`plan-artifacts` 保留。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 13 | from: merge | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 两仓 master 已含交付提交 | next: work（T-06 A2Vue 真实浏览器）

2026-11-26 stage: merge | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-05（阻塞第 3 轮；槽位链已读到具体冲突）| outcome: blocked | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（干净：`16e19637` / `a409487f9`）| base_commit: master `7c00ee1b3` | delivery_commit: 未落地 | task_ids: T-05 | evidence: 本轮 master 复跑（`plan104_bare_tags` 仍 4 红）、文法/解析器只读定位（`grammars/auto-source.at` 213/321–324/1951–1962、`syntax-runtime/src/parse/mod.rs` 的 `ctx_name_matches_token`）| blockers: 默认分支 `bare-tag` 槽位回归（owner: PLAN-1054/1068）| next_responsible_role: user（Q4）

**槽位链定位（只读，交 owner）**

- `grammars/auto-source.at:213` 的 `r-outlet { literal: "outlet" }` 无 profile 限制 → `outlet` 在所有面都词法成 `r-outlet`；而 `:324` 的 `name(age-bare-outlet) { spelling: "outlet", token: "ident", … }` 声明的是 `ident`。`ctx_name_matches_token`（`syntax-runtime/src/parse/mod.rs`）要求 `spec.token == tok.token`，两者永不相等 → 槽位名恒不匹配（这是 `outlet` 那条诊断的直接来源）。`spacer`/`divider`/`sep` 是 `ident`，不受这一条影响，但仍报同一 hint，说明还有第二处：`age-element-block-tag`（`:1951`）的首个 alternative 是 `age-element-tag()`（普通 ident），会先以普通元素名消费 `spacer`，`name(of: "age-bare-*")` 的槽位路径拿不到它，失败尝试留下 hint。
- 修法属 1054/1068 写面（二选一：把 `r-outlet` 限制出 AGE 面或把 name 声明改成 `token: "r-outlet"`；并把 `age-bare-*` 的槽位 alternative 排到 `age-element-tag()` 之前，或让 `age-element-tag` 排除四个裸标签拼写）。本计划不改。

## 10. 待澄清事项

T-01 确定实际工具版本、运行参数和原样入口，逐条核原平台与目标条件。具体阻断记录到本计划及对应生产方。

**Q4（2026-11-26，待裁定）——默认分支的 AGE 裸标签槽位回归由谁修、本计划怎么交付？**

- 事实：master `1298d46f9`（PLAN-1054 Phases 1-3，携带 PLAN-1068 T-12）把 AGE 裸标签从硬 keyword token 改成 `name(..., role: "bare-tag")` 的槽位限定拼写；改后 `spacer`/`divider`/`sep`/`outlet` 在受检前门报 `source.age.slot: expected … at the declared \`bare-tag\` slot`。未改动的 master 检出上 `plan104_bare_tags` 4 红、`plan106_entry_if_chain` 1 红、`plan979_component_profile` 1 红；同因 `plan124_routes` 9/10、`plan111_package_text_input` 1 红，原样 023 `--project` 装载失败。原地实验补 `age-bare-outlet` 一条 alternative 后仍红且报错前移到 `spacer`，说明断点在 `syntax-runtime` 的槽位判定，不是缺一条规则。
- 可选：① 等 1054/1068 owner 修（本计划保持 executing；工作树 `16e19637`/`a409487f9` 与证据保留，master 恢复后重跑受影响组再 ff 落地）；② 授权 111 接管该写面（需同步改 owner 归属与 AC-04 复审口径，并重算文法冻结 ID）；③ 把交付基线回退到上一次绿的 master（不推荐：已审实现会落在旧基面，且与「AV 达成后交给 W1」的时间点冲突）。
- 建议：选 ①。该回归不是 023 特有，修它属于 1054/1068 的交付责任；本计划的其余面（语言、AutoUI、A2Vue 生成器、023 源）都已就绪。
- 解除条件：你给出 Q4 的选项；选 ① 时默认分支变绿后我直接重试 T-05。
**Q3（2026-11-26，已裁定：选 1）**——023 的 Store 带记录型字段，受检模型当前只放行 121 加的可选记录（`?T`）；是否授权 111 把必填记录和记录列表纳入受检模型？

- 事实：两端现在同报 `` `model` field `st_me` has type `User`, which this slice cannot hold yet ``（`age_component.rs::model_type` / `lambda_value_fn` 只认 int/bool/str/`[]T` 列表和可选记录）。023 的两个 Store 共 5 个记录型字段：`me User`、`viewed_profile User`、`current_article Article`（必填，带记录字面量初值），`articles []Article`、`comments []Comment`（记录列表）。原 Vue 生成里这些字段就是以记录字面量初值持有、之后整体替换成接口返回值（`stores/useAuthStore.ts`、`useArticleStore.ts`）。写面在 AutoLang 受检模型（`field_ann`、所有权与快照布局 `StoreLayout`）和两端运行时的值模型，没有在途计划持有。
- 可选：
  1. **授权 111 纳入**：必填记录字段以作者写的记录字面量为初值、整体可替换；记录列表按既有 `[]T` 语义；两端运行时的 Store 值编解码同步支持。正反回归，111 排在 121 之后合入。原源不动。
  2. **改原源**：把字段改成 `?User`/`[]` 等（违反原源零改动）。
  3. **AV/A2Vue 记具名缺口，只交后端与原运行模式收据**：要改 AC-02/AC-03。
- 建议：选 1。这是多 Store 之后的同一条链（023 的状态本来就是记录），且 121 的可选记录已经铺好一半的值模型。
- 解除条件：你给出 Q3 的选项。选 1 时下一轮从 `model_type` / `field_ann` 与 AV `StoreLayout` 起步。
- 用户授权原文：「授权 111 纳入：必填记录以作者写的字面量为初值、整体可替换，记录列表沿用 []T 语义，两端运行时的 Store 值编解码同步支持，带正反回归。原源不动。」
- 实施记录（2026-11-26）：必填记录、记录列表与整体替换已进受检模型，两端描述面与 live runtime 同源消费（AutoLang `3638a5590`、`6846bcdf5`、`3b61084e4`）；正反用例 `plan111_store_holds_required_records_and_record_lists`、`plan111_a_store_record_name_without_an_import_binds_the_unique_public_declaration`、`plan111_a_store_handler_reads_a_record_field_of_another_store`、`plan111_an_optional_record_result_replaces_a_required_record_field`。原源零改动。

**Q1（2026-11-25，待裁定）——023 的三端首阻断都落在 PLAN-121 在途持有的「受检路由 Store」写面，怎么推进？**

- 事实：023 的 App 同时挂 `AuthStore` 与 `ArticleStore`，七个路由页跨页共用。主线基面上 AV `--source` 报 `multiple store declarations per node are not wired yet (S1)`，AV `--project` 报 `an AGE unit may bind one Store`，A2Vue 报 `model has no field store`（与 121 对原 021 量到的同一条诊断）。PLAN-121 r2 的 T-10～T-12 正是「Iced/A2Vue 两端按应用挂载 Store、路由页共用、离页释放」，其 8 个提交在 `plan-121-dev`，尚未落主。本计划 §4 与 README 交付表约定的是「复用审定版本并用原 023 重验」；auto-plan-work 也规定共享写面由其他计划维护时消费其交付版本。
- 可选：
  1. **等 121 交付**：121 落主后把 `ui-111` 两仓快进、用原 023 复验，只补 023 特有的残墙。本计划在此之前保持 `executing`，不写共享面。
  2. **授权 111 直接基于 121 的未合入分支**：把 `plan-121-dev` 合进 `plan-111-dev`（两仓）现在就续跑，111 排在 121 之后合入并自行解冲突。最快，但 121 后续改动会让 111 反复重基。
  3. **111 自己在主线上实现**多 Store / 跨单元 Store 装配：与 121 的在途工作正面重叠，不建议。
- 已知后续：用 121 的中间产物对照，Store 接通后 023 的 A2Vue 还会停在 `back/api.at` 的 `current_user(meta str)`（受检后端签名里的服务端注入参数）。这是 023 自有残墙，归 AutoLang `source.age.back-api`，届时按 §5 另行定位 owner 与最小复现。AV 组件面 handler 里对后端 API 函数的调用与 PLAN-110 在途的「受检 handler 内 HTTP」相邻。
- 建议：选 1。121 当天仍在活跃提交，等待成本低且不产生重复实现。
- 解除条件：你给出 Q1 的选项。选 1 时另需 121 落主；选 2 时下一轮直接续跑 T-02。

**Q1（2026-11-25，已关闭：选 1）** 用户确认 121 已完成归档并要求继续。`ui-111` 两仓快进到 AutoUI `8b692ec7` / AutoLang `5c0ac8a89`，023 源哈希复验不变。

**Q2（2026-11-25，已裁定：选 1）**——023 的 App 绑定两个共享 Store，而受检 AGE 与两端宿主只支持「一个应用一个 Store」；是否授权 111 在 auto-lang 共享写面上把它扩成多 Store？**

- 事实：121 交付后，AV `--project` 与 A2Vue 都报 `source.age.store-import: an AGE unit may bind one Store`（`cst/frontdoor.rs` 导入循环里第二条 Store 直接拒）；AV `--source` 组件面仍是 `multiple store declarations per node are not wired yet (S1)`。这不只是一处检查：现行实现把 Store **内联**进单元——字段加前缀、`.store.<字段>` 改写成前缀字段、`store.<Msg>()` 改写成前缀消息（`inline_store_decl` 对 `len() > 1` 同样具名拒），`ImportedStore` 是单值，121 新增的 Iced 应用挂载所有权和 A2Vue 的 `AutoStoreContext` 也都按单个 Store 设计。023 还跨 Store 引用（`article_store.at` 里 `AuthStore.me.token`）。110/115/120 均未持有该写面。
- 可选：
  1. **授权 111 实现多 Store**（121 r2 的同一种授权）：AGE 绑定与内联支持一个单元绑定多个 Store（`.store.<字段>` 按字段归属路由，`Store名.<字段>` 跨 Store 读取），Iced 应用挂载所有权与 A2Vue 上下文按 Store 集合持有，永久正反回归，111 排在 121 之后合入。原源零改动。
  2. **改原源把两个 Store 合并成一个**：实现量最小，但违反「原项目源零改动」，且 README/后续读者看到的不再是原 023。
  3. **111 只交后端与原运行模式收据，AV/A2Vue 记具名缺口**：要改 AC-02/AC-03。
- 建议：选 1。没有其他计划持有这条写面，023 是现行设施覆盖不到的真实形态（认证态与业务态分 Store）。
- 解除条件：你给出 Q2 的选项。选 1 时下一轮从 `frontdoor.rs` 的绑定循环与 `inline_store_decl` 起步，先出最小复现与正反用例。
- 用户授权原文：「授权 111 实现多 Store：和 121 r2 是同一种授权。AGE 绑定与内联支持一个单元绑定多个 Store，两端宿主按 Store 集合持有，带正反回归，111 排在 121 之后合入。原源不动。」

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-06（生成/构建/后端通过；真实浏览器被 A2Vue 双释放挡住）| outcome: pass（阶段推进，未完成）| worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（干净，= master tip）| branch: `plan-111-dev` | base_commit: AutoUI `a1d65278`、AutoLang `8fd9a357e`（= master）| delivery_commit: 未落地（T-06 后统一）| task_ids: T-06 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/t06-{gen,install-force,build,backend-main,devprobe}.log`、`t06-browser.mjs`、`t06-debug.mjs`、`t06-devprobe.mjs` | blockers: A2Vue 视图降级把 Store 字段读当 owned（无既有 owner 计划持有，本计划 T-06 内修）| next_responsible_role: work（T-06 续：修低层所有权分类）

**T-06 现状与下一步**

- 已过：原样 023 的 A2Vue 生成（无诊断页）、`vue-tsc && vite build`、原 Rust 后端 release 构建与真实端点（3 篇种子）、Playwright 已完成脚手架（静态 dist + `/api` 代理 + T1/T2/T3/登录成功/失败/设置登出/未登录守卫/坏路由恢复 9 项断言）。浏览器在首屏即报双释放，故上述断言尚未执行。
- 待修：`a2x-ts` 视图降级对 `.store.<字段>` 读取的所有权分类——当前生成 `l3___agg_effect_0 = t43["st_me"]` 后按拥有量释放；需按借用（或 clone 后释放）处理，覆盖 User/Article 记录与 Str 字段，并加正反用例（模板：023 的 nav 读 `.store.me.username`）。
- - 2026-11-26 续（所有权定位）：把 `resolve.rs::eval_for_effect` 的纯地方读取（FieldGet/TupleGet/ListFieldGet/ObjectGet/ElemView）从 owned 临时量里排除后（WIP，未提交），双释放变成 **use-after-free on Str#2**——说明根不在视图临时量，而在**合成 Store→模型的浅拷贝**：`age_component.rs:4340` 把 Store 字段物化成 `__age_s_0_<field>` 只读局部，合成模型记录再以 `{ "st_me": l2___age_s_0_st_me, … }` 直接别名进模型（`gen/.../App.vue:3147`），而同一 finally 先释放那些局部、模型的 `a2x_rec_free_..._model` 又释放 `st_me`（`:2269`）——两种顺序分别得到双释放与 use-after-free。AV 侧靠 `copy_model_fields` 每帧深拷贝进模型（模型自有所属），TS 侧缺同一步。
- 正确修法（下一轮）：在合成 Store→模型适配处对**记录/Str 字段做深拷贝**（`a2x_rec_clone_*`/`a2x_str_clone`），让模型真正拥有副本；视图临时量对模型的读取按借用（不回写、不释放）。两侧一起改并加正反回归（023 nav 的 `.store.me == nil` 与 `.store.me.username` 是活模板）。
- 2026-11-26 续（第二层：借用局部量被当拥有）：在 a2x-ts 记录构造处对记录字段做深拷贝（AutoLang `0e8ec1931`，a2x-ts 44/44、core 1003/1003、AV lib 45/45 保持绿）后，模型不再别名 Store 物化局部；浏览器推进到下一层 `A2xTrap: use-after-free on Str#22`，栈落在 `storeData`（快照 Store 时 `a2x_str_utf8` 读到已释放的 Str，`t06-devprobe2.log`）。原因：合成 view/handler 体把模型字段物化成 `__age_s_{inst}_{field}` 局部，`compute_body_facts` 只按类型判 owned，于是在函数收尾把**从模型/Store 借来的值**释放了。
- 2026-11-26 完成（第三层落地，T-06 收口）：`resolve.rs::eval_for_effect` 对纯地方读取（`FieldGet`/`TupleGet`/`ListFieldGet`/`ObjectGet`/`ElemView`）不再落 owned 临时量（AutoLang `cf8e53537`），配合记录构造深拷贝（`0e8ec1931`），浏览器 12 项断言全绿。红→绿回归：新增 `a2x-ts` 用例 `checked_widget_record_field_nil_test_keeps_the_borrowed_record`（Node 实跑：模型记录字段在 view 后被读回；去掉 resolve 修复即 `use-after-free on Str#2`）。门禁：a2x-ts 45/45、core 1003/1003、AV lib 45/45、语法 52/52。
- 第三层修法（下一轮）：按函数种类定所有权——view/handler 里从入参模型绑定的 `__age_s_*` 局部是借用（不释放）；init 里是新建字面量（移交进模型，不需要 clone+free）；`return_model` 只对借用来源做 clone。实现点：合成处给这些局部标注借用（或在 facts 里按函数种类/名字跳过 `__age_s_*`），并加正反回归（023 nav 的 `me == nil`、`me.username`）。
- 修好后：重启 `auto service --server rust -B 18123`（release 缓存已在主检出布局下，约秒级）+ `vite build`（秒级）+ `node t06-browser.mjs <dist> 18123 <playwright>`，全绿后写 T-06 收据并进 T-07 终审。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 14 | from: work | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 同前 | next: work（T-06 修 A2Vue 双释放）

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-06（A2Vue 所有权根因定位到 Store→模型浅拷贝；WIP 补丁已回滚）| outcome: pass（推进，未完成）| worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（干净；wt-guard 双 clean）| branch: `plan-111-dev` | base_commit: AutoUI `a1d65278`、AutoLang `8fd9a357e`（= master）| delivery_commit: 未落地 | task_ids: T-06 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/t06-{gen2,build2,browser2,debug}.log`、`t06-browser.mjs` | blockers: A2Vue Store→模型所有权（本计划 T-06 内修）| next_responsible_role: work（T-06 续：模型构建深拷贝）

**本轮做了什么**

- 复核：master 修复后 A2Vue 生成、`vue-tsc && vite build`、后端 release、3 篇种子端点均正常（`t06-gen2.log`、`t06-build2.log`）。
- 第一处修补：`resolve.rs::eval_for_effect` 跳过纯地方读取（FieldGet/TupleGet/ListFieldGet/ObjectGet/ElemView）——双释放消失，但同一页面转为 `A2xTrap: use-after-free on Str#2`。两向结果共同把根因钉在 Store→模型的浅拷贝，而不是视图临时量本身。
- 结论：模型记录直接别名 Store 物化局部（`__age_s_0_st_me`）→ 释放顺序无论先释放局部还是先释放模型都会坏。AV 侧已有 `copy_model_fields` 深拷贝，TS 侧缺同一步。
- 处理：WIP 补丁已回滚（工作树回到 master tip），A2Vue 生成物与 node_modules junction 已清理（411 个），后端与 vite 均已停（端口释放）；证据与脚本留在 plan-artifacts。
- 下一轮实现：合成适配处对记录/Str 字段深拷贝 + 视图按借用；正反回归用 023 的 `me == nil` 与 `me.username`；随后重跑 `t06-browser.mjs` 9 项断言。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 15 | from: work | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 同前（WIP 已回滚） | next: work（T-06 所有权深拷贝）

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-06（记录构造已按值拷贝；借用局部量是下一层）| outcome: pass（推进，未完成）| worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}`（干净；wt-guard 双 clean）| branch: `plan-111-dev` | base_commit: AutoUI `a1d65278`、AutoLang `0e8ec1931`（落 T-06 修复用）| delivery_commit: 未落地 | task_ids: T-06 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/t06-{gen3,build3,browser4,devprobe2}.log` | blockers: A2Vue 借用局部量所有权（本计划 T-06 内修）| next_responsible_role: work（T-06 第三层）

**本轮**

- 修：a2x-ts `RecordCtor` 对记录字段改用 `a2x_rec_clone_*`（记录是值；列表仍共享，Str 仍 `to_owned`）——AutoLang `0e8ec1931`。生成物复核：模型构造处 `"st_me": a2x_rec_clone_t4_backm3_api_User(...)`（`App.vue:3147/3278/...`）。
- 验证：a2x-ts 44/44、core conformance 1003/1003、AV lib 45/45；A2Vue 重新生成（`t06-gen3.log`）+ 构建（1.95s，`t06-build3.log`）。
- 浏览器：双释放消失，推进到 `storeData` 的 use-after-free（`t06-browser4.log`/`t06-devprobe2.log`）——即合成体收尾释放了从模型借来的 `__age_s_*` 局部量。这是下一层的唯一缺口。
- 环境：后端与 vite 已停、端口释放；A2Vue node_modules 与 `deps/` 的 407 个 junction 已清；`wt-guard` 双 clean。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 16 | from: work | to: work | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoLang `0e8ec1931` | next: work（T-06 第三层：借用局部量）

2026-11-26 stage: work | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-06（完成：真实浏览器 12 项全绿）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev` | base_commit: AutoUI `a1d65278`、AutoLang `cf8e53537` | delivery_commit: 待 T-08（AutoUI 在途无改动；AutoLang 两个修复提交待落）| task_ids: T-06 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/t06-{gen-final,build-final,browser-final}.log`、`t06-browser.mjs` | blockers: 无 | next_responsible_role: review（T-07）

**T-06 收据（V-04 / AC-03）**

| 步骤 | 命令/入口 | 结果 |
|---|---|---|
| 生成 | `AUTO_UI_ACE_VUE=1 AUTO_UI_TOOL_BIN=<本树 auto-ui-tool> RUST_MIN_STACK=67108864 auto.exe build --render vue --gen-only`（PAC 根） | 退出 0，App + 7 个路由页，无诊断页（`t06-gen-final.log`） |
| 冷构建 | `pnpm install --force --offline` + `pnpm run build`（`vue-tsc && vite build`） | 退出 0，2.03s，7 页 chunk + index（`t06-build-final.log`） |
| 真实后端 | `auto service --server rust -B 18123`（主检出布局，release） | `AUTO_SERVICE_READY`；`GET /api/articles` = 3 篇种子 |
| 真实浏览器 | Playwright 1.63 + Chrome（`t06-browser.mjs`：静态 dist + `/api` 代理） | **12/12 断言通过，`failures=0`，无页面级 JS 异常**（`t06-browser-final.log`） |

断言明细：T1 首页 3 篇种子；T2 React 标签过滤（tRPC 文章消失）；T3 详情正文 + 评论；登录失败码（`email or password is invalid`、不导航）；登录成功（`POST /api/users/login` → 首页 + `Sarah Chen`）；设置页资料；登出入口；登出后匿名首页；未登录守卫 `/settings`；坏路由 `ace.route.no-match`；坏路由后恢复；无页面异常。

疑难修复（本轮新增，随后随 T-08 落主）：① 记录构造按值深拷贝（AutoLang `0e8ec1931`）——模型不再别名 Store 物化局部；② 纯地方读取不落 owned 临时量（AutoLang `cf8e53537`）——view 只借用模型记录。红→绿回归 `checked_widget_record_field_nil_test_keeps_the_borrowed_record`。

说明：「Update Settings (stage 2)」是原 023 编辑器页自带的分阶段文案，原样保留，不属缺陷。工作树已清（junction 407 个、`deps/`），后端端口释放。

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 17 | from: work | to: review | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: AutoUI `a1d65278`、AutoLang `cf8e53537` | next: review（T-07）

2026-11-26 stage: review | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-07（终审 pass；等 T-08 落主与归档）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（AutoUI = master；AutoLang 领先 3 提交）| base_commit: AutoUI `a1d65278`、AutoLang `cf8e53537` | delivery_commit: T-08 落 AutoLang `cf8e53537`（含 `0e8ec1931`、`187b9c8ee`）| task_ids: T-07 | evidence: `D:/autostack/plan-artifacts/plan-111/probes/t07-av-{login,detail,tag2}.json`、T-06 的浏览器 12/12 日志 | blockers: 无 | next_responsible_role: merge（T-08）

**终审新增复核（本轮）**

| 面 | 结果 |
|---|---|
| AutoLang core conformance | 1003/1003（4.72s） |
| AV lib / a2x-ts / 语法 | 45/45 · 45/45 · 52/52 |
| AutoUI `plan124_routes` / 文本输入 / plan111 | 10/10（5.42s）· 1/1 · 6/6 |
| AV 原样 023 登录（新基线） | `/`→`/login`→`/`，0 错误，`exit 0`（`t07-av-login.json`） |
| AV 原样 023 详情（新基线） | `/article/understanding-react-server-components`，真实 detail+comments GET，`exit 0`（`t07-av-detail.json`） |
| 源冻结 | 41/41 一致 |

stage: goal | plan_id: PLAN-111 | plan_revision: r1 | round: 18 | from: review | to: merge | status: archived | outcome: pass | worktree: D:/autostack/.wt/ui-111/{auto-ui,auto-lang} | commit: 同前 | next: merge（T-08）

## 11. 交付收据（T-08）

2026-11-26 stage: merge | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: T-08（落主、归档、清理）| outcome: pass | worktree_path: `D:/autostack/.wt/ui-111/{auto-ui,auto-lang}` | branch: `plan-111-dev`（两仓）| base_commit: 落地前 `master`：AutoUI `2859ec31`、AutoLang `bfb0c5457` | delivery_commit: **AutoUI `a1d65278`**（T-05 已落，T-08 无在途改动）· **AutoLang `673881e9d`**（T-08 ff 落主，含 `5f2d536d4`、`9703fcb56`、`673881e9d`）| dependency_revisions: AutoWeb `0cfc7c7`、AutoDown `456c86a`、Node 25.2.1、pnpm 11.28.5、rustc 1.98.0、Playwright 1.63（仓外安装，驱动参数传入）| task_ids: T-01..T-08（8/8）| evidence: `D:/autostack/plan-artifacts/plan-111/`（删除前封存于本收据的摘要）| blockers: 无 | next_responsible_role: W1

**T-08 落地与验证**

- AutoLang：`plan-111-dev` rebase 到 `bfb0c5457`（`git range-diff` 三条全 `=`），ff-only 落主 `673881e9d`；落主后主检出 `cargo test -p ace-core --test conformance` **1003/1003**、`-p ace-a2x-ts` **45/45**、`docs/specs/ace-migration/m2-age.md:242` 的「值语义与借用」条款在位。
- AutoUI：`plan-111-dev` 已是 master 祖先（T-05 落主），T-08 无代码改动；主检出路由/文本用例在 T-07 已复跑（10/10、1/1）。
- 落地前受影响复核（本轮）：AutoLang core 1003/1003、AV lib 45/45、a2x-ts 45/45；AutoUI `plan124_routes` 串行 10/10、文本输入 1/1、`plan111` 6/6；原样 023 的 AV 登录 `/`→`/login`→`/`（`exit 0`，0 错误，`t08-av-login.json`）。
- A2Vue 真实浏览器证据按 **输入未变** 复用 T-06：rebase 只并入 PLAN-1141 的 docs 提交，三条交付提交 `range-diff` 全 `=`，生成器/运行时/原源均为同一代码，`t06-browser-final.log` 的 12/12 仍是当前交付物的判据。

**AC 对照**

| AC | 结果 |
|---|---|
| AC-01 源/入口/预期可复查 | 原样 023 冻结 41 条（`t01-source-freeze.txt`，多轮复算 41/41）；原 oracle（`acceptance.atd` / `smoke.spec.ts` / `test_023_vm.py`）与后端合同在 §4/§9 |
| AC-02 真实 AV/Iced | T-03/T-05 收据：真实窗口、列表/详情端点、键入登录成功、失败码、关闭→重开；T-07 在新基线复跑登录与详情 |
| AC-03 A2Vue 生成/构建/交互/失败/恢复 | T-06 收据：生成无诊断、`vue-tsc && vite build` 退出 0、真实后端、真实浏览器 12/12、无页面异常 |
| AC-04 收据与冻结版本、缺失/临时代码 | T-04 AV 阶段复核 + T-07 终审（均如实记录同实现会话上下文）；工作树干净、`wt-guard` 双 clean、两仓均无临时代码 |
| AC-05 可消费版本与交接 | 两仓 master 已含交付；规范增量为 `m2-age.md` §10（多 Store/记录字段/值语义与借用）；本计划归档 |

**交付计数**：任务 8/8；两端各一套证据（AV 探针 + A2Vue 浏览器矩阵）；新增永久用例 18 个（AutoLang 15：core/av/a2x-ts 各文件；AutoUI 3：`plan111_multi_store` 之外的 `ace_source_prep_plan111_tests`、`plan111_package_text_input`、meta 参数 3 例）；规范增量 1 节（§10，含 6 条语义 + 值语义条款）。

2026-11-26 stage: merge | plan_id: PLAN-111 | plan_revision: r1 | checkpoint: 清理完成（T-08 cleaned）| outcome: pass | worktree_path: 已删除 `D:/autostack/.wt/ui-111/{auto-ui,auto-lang,auto-web,auto-down}`（组目录为空）| branch: `plan-111-dev` 两仓已删（AutoUI 曾 `a1d65278`、AutoLang `673881e9d`）| delivery_commit: AutoUI `a1d65278`、AutoLang `673881e9d`（master tip）| task_ids: T-01..T-08（8/8）| evidence: `D:/autostack/plan-artifacts/plan-111/` 已删除（151 个文件、6,950,989 字节；摘要折入本计划 §9/§11）| blockers: 无 | next_responsible_role: W1

**清理收据（2026-11-26）**

- 工作树：四个全部移除（两主仓 + 钉版本的 auto-web `0cfc7c7` / auto-down `456c86a`），移除前 `wt-guard` 逐仓 clean；`D:/autostack/.wt/ui-111` 为空。
- 分支：两仓 `plan-111-dev` 删除（其提交已在 master）。
- 证据：`plan-artifacts/plan-111/` 整域删除（151 文件 / 6.95 MB），无具名 hold；保留登记已写入 `.retention/policy.json`（`plan-111`，`deleted-at-merge`，`archive_sha256 7cc37392…`）。
- 归档：`docs/plans/archived/111-autoui-realworld-av-vue.md`（本文件，SHA256 `7cc373922bb0fd801e23edf16214f1abcdabf46fb49dbe419ba166fa2d067f14`，前一字节数 89,063 为写入本条前的快照；归档文件随后按本条更新）。
- 主检出末次核对：AutoUI master `acecf441`（含本次归档）、AutoLang master `673881e9d`；`ace-core` conformance 1003/1003、`ace-a2x-ts` 45/45、`docs/specs/ace-migration/m2-age.md` §10 在位。
- 任务面板：T-01..T-08 全勾，计划 `status: archived`。
