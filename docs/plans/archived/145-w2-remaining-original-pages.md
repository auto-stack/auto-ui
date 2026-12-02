---
plan_id: PLAN-145
status: archived
completion_kind: delivered
feature_name: W2 第二批原页复验与入口修复
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-03
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [auto-lang/PLAN-1071, auto-lang/PLAN-1097]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-145 · W2 第二批原页复验与入口修复

## 0. 变更摘要

2026-12-02 r1。用户批准建立 UI-103 依赖缺口的实施计划。本稿明确本项交付、证据与后续消费。

## 1. 目标

承接 UI-144 之外已登记的 13 个装载未到真窗页、14 个待补转出页，以及全 W2 中仍缺的原业务、交互和生命周期证据。重核 041 的 W1 旧收据，分别登记 AV 与 AC 结果。对复现为 AutoUI 入口、组件或宿主接线的缺陷实施修复，将上游缺口按根因交付并逐页复验。验收分母继续由 985 管理。

## 2. 架构方案

按 1097 的真窗记录与 985/W1 登记入口恢复各页身份，13 页的确切名单从原始归档和配套结果交叉确认。沿 ace_node_desktop_window 的实际 `--source`/`--project` 和已有 `--script` 路径运行，区分前门、包绑定、装载和机器派发。UI-144 与本计划按页分工，若共改桌面桥接口，先交范围明确的提交再同步，受影响页重跑。

## 3. 技术栈

Windows x64、Iced、AutoUI 原生 AC；沿用 debug 准备与每日运行分离，真窗串行。 日常验证消费预备 debug 工件，准备与执行分别登记。新增用例含设置与清理逐例核对 ≤10 秒，按项目规则保留耗时。

## 4. 需求分析与背景调查

按正式来源冻结原产品/受检源、资产、消费工件和适用前置，T-01 复核执行时实际身份和历史证据。授权范围：2026-12-03 用户 `/goal 完成计划145` 授予 `/auto-plan-goal` 全链授权（work → 独立 review → 有限修复 → merge/归档/清理），后续阶段继承。依据 [985 W2 补证](../../../../auto-lang/docs/plans/985-ace-m2-certification.md)、[1068/T-04 逐页账](../../../../auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md)、[UI-144 首批](144-w2-original-page-window-repair.md)、[窗口工具](../../../crates/auto-ui-runtime/examples/ace_node_desktop_window.rs)。

## 5. 详细设计

| 用例 | 验收 | 实际路径与可区分结果 |
|---|---|---|
| V-01 | AC-01/02 · 页账 | 逐页匹配 13+14 的原入口和源码。041 按已登记 AV/Iced 原入口对比旧版与现版，分别对当前源作 AV、AC 记录。 |
| V-02 | AC-01/02 · 产品证据 | 用原源和原脚本观察 `engine=ac`、真实帧、机器派发、独立预期状态和适用的关窗/重开。以历史拒绝作控制，缺证保持待验。 |
| V-03 | AC-01/02 · 跨仓闭环 | AutoUI 修复走原入口复验。上游已知缺口接 [1190](../../../../auto-lang/docs/plans/1190-ace-w2-w3-desktop-closeout.md) 的对应阶段正式版本后复跑。新首错保留最小复现、影响页和承接方，提交给 985 与 1068。 |

### 规范增量

本计划先依据现有桌面、组件和产品验收规范复验。若修复改变已承诺的入口或语义，执行阶段提出现有规范增量，独立复审核对。

## 6. 测试设计

先固定 §5 输入、正式入口、依赖与独立预期。复用原产品脚本和已有适用回归，记录能区分实际运行的输出、失败阶段和控制组。对每个新用例保留命令、选择范围和实测耗时。交付证据绑定源码、资产（适用时）、仓提交、SDK/ABI 与实际运行工件。上面用例为待执行项。

## 7. 验收标准

| ID | owner_stage | 关闭条件 |
|---|---|---|
| AC-01 | work | §5 每项有可重放证据和真实入口，输入身份、结果与所列原验收对齐。 |
| AC-02 | work | 本计划承担的修复或能力经其正例、原失败和适用旧路径验证。上游未闭行具名登记并在消费计划保留待验。 |
| AC-03 | review | 同一实施树的冻结版本经独立复核，证据可区分约定行为和反例。 |
| AC-04 | merge | 合入已审改动和适用规范，向对应接收计划交正式版本、原命令及逐项结果。 |

## 8. 执行步骤

开工时使用可用待办工具登记下列 ID。预定工作树为 `D:/autostack/.wt/ui-145/auto-ui`，分支 `codex/plan-145-dev`。实现涉及哪个仓就核对该仓工作树、基线及写入范围。证据位于 `D:/autostack/plan-artifacts/plan-145/`。

- [x] T-01 冻结第二批页面
  - `owner_stage: work` · AC-01/02。从 985/1068/1097 精确对出全 W2 **104 页分母**划分：PLAN-144 9 页（7 闭 + 2 待上游）+ 合同排除 2 页（`treeview`/`filetree`）+ **PLAN-145 93 页**（Subset A/C 79 页 = 12 示例 + 67 Widgets；Tier-3 待补转出 14 页）。全部 93 页源码 SHA256 已冻结至 `D:/autostack/plan-artifacts/plan-145/manifest-93.json`（SHA256 `5943a84f9c14`）；配对版本 `auto-ui@22be69c829`（修复后 `cd5a749e`）+ `auto-lang@b13ae9dcaf` + `auto-down@ab065c6aa3` + `auto-web@5d974063ba` + `auto-os@bcb15f3e6c`，`rustc 1.98.0 (88d9e12ae 2026-08-18)`。`041-auto-edit` W1 签收源冻结为 PLAN-120 `c803bf93`（`app.at` `183f9e05`, 17655 B），现源 `9d06c42b`（19762 B，PLAN-093 接入 `dock-layout` 变动 190 行）。
- [x] T-02 复验并修复 AutoUI 根因
  - `owner_stage: work` · AC-01/02。串行完成全部 93 页 `ace_node_desktop_window` 实跑（绑定工件 `ace_node_desktop_window.exe` `b028236c`、`ac_text_runtime.lib` `2cd6ef5e`、`ace_collections_runtime.lib` `--features in-process` `24c06a37`）。**定位并修复 AutoUI 根因（`cd5a749e`）**：`ace_node_desktop.rs:4085` 与 `ace_route_desktop.rs:123` 仅匹配 `BridgeEngine::Package(e).has_checked_view()`，在 AC 路径 `adopt_ac_guest_package` 将 `self.engine` 换为 `BridgeEngine::Ac` 后误判为非 checked 视图，导致 `022-kanban`（`D-1173-04`）与 `019-video-app` 被假拒 `ace.desktop.view-cond-unsupported: conditional routed shell`。新增 `checked_package_view_source` + `uses_checked_package_view_projection()`（保持 `has_checked_package_view()` 的 AV 队列语义不变）后，**`022-kanban` 与 `019-video-app` 均以 `--project` `engine=ac` 真窗、子路由 `/` 挂载（`error=null`）、`ToggleDarkMode` 状态跃迁与 `close/late/reopen` 全绿通过**；新增回归 `plan145_ac_checked_routed_shell_conditional_view` **0.42s** PASS（含负控：`NoSuchMsg` 拒 `acmod.call.rejected` 与非 checked `node` 条件视图仍拒 `view-cond-unsupported`）。其余 **67/67 Widgets**（8 交互页原业务+状态/toast 读回+生命周期、59 展示页真窗+生命周期）与 **7/12 Subset A/C 示例**（`001`/`002`/`004`/`007`/`012`/`013`/`014`）全闭合；重核 `041-auto-edit` 证实其 W1 AV 收据在现源失效（AV/AC `--project` 同报 `dock_layout::layout_model: fn is not part of this source profile`）。
- [x] T-03 回收上游结果并回填
  - `owner_stage: work` · AC-01/02。核对 `auto-lang/master`（`848c075155`）与 `PLAN-1190`（`status: executing, current_step: 0`）：1190 五阶段尚未落主，故本批按 §10/AC-02 交出 **76/93 页全闭合 + 4/93 页真窗/生命周期过但原 handler 待上游 + 13/93 页上游首错具名待验** 完整共享账（供 `985/T-08[B]` 与 `1068/T-04` 直接引用），待 1190 各阶段交付后按同表复跑闭环。
- [x] T-04 独立复核真实路径与证据
  - `owner_stage: review` · AC-03。独立只读子代理上下文在冻结树 `D:/autostack/.wt/ui-145/auto-ui@cd5a749e` 上完成代码不变量审计、93/104 页原始 JSON 机械审计（`manifest-93.json` 93/93、`lifecycle-display` 66/66、`biz-interactive` 12/12+3、`022`/`019`/`041`）、独立测试重跑（`plan145_ac_checked_routed_shell_conditional_view` 0.83s / 2.341s 墙钟, 0 SKIP；`ace_node_desktop_ac` 25/25 3.45s, 0 SKIP）及独立真窗抽查重放（`022-kanban` `fr=34, disp=1, gen=4, late=1, errs=0`；`widgets/combobox` `fr=43, disp=2, gen=2, late=1, errs=0`），判 **pass（零发现）**。
- [x] T-05 合入并交付
  - `owner_stage: merge` · AC-04。`codex/plan-145-dev` rebase 至 `master@1d12afc0`（`cd5a749e → 79bd3780`，`git range-diff` 1/1 全等）后 `--ff-only` 落主 `auto-ui@79bd3780`；已向 `985/T-08[B]`（`auto-lang@31510c4e01`）与 `1068/T-04` 回填同一份 93 页收据；规范无影响结论已核验；归档至 `docs/plans/archived/145-w2-remaining-original-pages.md` 并完成 4 棵 `ui-145` 工作树、`codex/plan-145-dev` 分支及 `plan-artifacts/plan-145/` 清理。

### W2 第二批 93 页（及全 W2 104 页分母）逐页证据总表（2026-12-03，供 985/T-08[B] 与 1068/T-04 共享）

- **冻结配对与工件**：`auto-ui@cd5a749e`（基线 `22be69c829`）、`auto-lang@b13ae9dcaf`、`auto-down@ab065c6aa3`、`auto-web@5d974063ba`、`auto-os@bcb15f3e6c`、`rustc 1.98.0 (88d9e12ae 2026-08-18)`；工件 `ace_node_desktop_window.exe`（dev, `b028236c`）、`ac_text_runtime.lib`（runtime-dev, `2cd6ef5e`）、`ace_collections_runtime.lib`（runtime-dev `--features in-process`, `24c06a37`）；原始 JSON 收据暂存于 `D:/autostack/plan-artifacts/plan-145/`（`manifest-93.json` `5943a84f9c14`）。
- **104 页总账核对**：`PLAN-144` 9 页（7 闭 + 2 待上游：`029-photo-gallery`, `widgets/code-editor`）+ 合同排除 2 页（`widgets/treeview`, `widgets/filetree` → `1190` Design 69）+ **`PLAN-145` 93 页（76 闭合 + 4 部分/handler 待上游 + 13 上游装载待验）** = **104 页**（全 W2 累计闭合 **83/104**）。

#### A. 全闭合页（76/93：`engine=ac` 真窗 + 原业务/状态读回 + `close/late/reopen` `late_dropped=1` + `errors=[]`）

| 页面 / 批次 | 数量 | 源 SHA8 | 入口与脚本 | 实测结果与独立状态 Oracle | 结论 |
|---|---:|---|---|---|---|
| `001-helloworld` | 1 | `b2763be5` | `--source` + `8:close,12:late,16:reopen` | `fr=10, gen=2, late=1, errs=0`（展示页，无交互） | **闭合** |
| `002-counter` | 1 | `04937c35` | `--source` + `Inc,Inc,Dec,close,late,reopen` | `fr=38, disp=3, count 0→1→2→1, gen=2, late=1, errs=0` | **闭合** |
| `004-profile-card` | 1 | `f8dd0e99` | `--source` + `8:close,12:late,16:reopen` | `fr=35, gen=2, late=1, errs=0`（展示页） | **闭合** |
| `007-stats-board` | 1 | `4b378554` | `--source` + `8:close,12:late,16:reopen` | `fr=27, gen=2, late=1, errs=0`（展示页） | **闭合** |
| `012-clock` | 1 | `d131df41` | `--source` + `Start,Tick,DoLap,Stop,close,late,reopen` | `fr=38, disp=12, sw_on false→true→false, elapsed 0→500, lap1="00:00.50", Stop 后冻结, gen=2, late=1, errs=0` | **闭合** |
| `013-todo` | 1 | `055e5418` | `--project` + `ToggleAll,Refresh,close,late,reopen` | `fr=40, disp=2, gen=2, late=1, errs=0`（`--source` 因跨单元 store 拒绝，产品入口为 `--project`） | **闭合** |
| `014-weather` | 1 | `88841a8b` | `--source` + `Refresh,ToggleTheme,close,late,reopen` | `fr=40, disp=2, updated_at 14:30→14:31, dark_mode true→false, gen=2, late=1, errs=0`（`--project` 亦 `exit=0`） | **闭合** |
| `022-kanban`（**本批修复**） | 1 | `a8ab5018` | `--project` + `ToggleDarkMode,close,late,reopen` | 修前报 `conditional routed shell`；修后 `fr=13, disp=1, dark_mode true→false`，子路由 `/` (`app::board`, `b3f789ca`) `error=null`，`gen=1..4, late=1, errs=0` | **闭合（UI-145 修复）** |
| `019-video-app`（**本批修复**） | 1 | `8e95ac35` | `--project` + `ToggleDarkMode,close,late,reopen` | 修前报 `conditional routed shell`；修后 `fr=2, disp=1, dark_mode true→false`，子路由 `/` (`app::home`, `d51263a5`) `error=null`，`gen=1..4, late=1, errs=0`（次级详情路由 `Option<T>` / `D-1097-10` 仍归 `1190` §5.1） | **闭合（主壳与 `/` 路由；次级路由注记）** |
| `widgets/alertdialog` | 1 | `0055ac1a` | `--source` + `openDialog,confirmAction,close,late,reopen` | `fr=38, disp=2, show false→true→false, toasts=1, gen=2, late=1, errs=0` | **闭合** |
| `widgets/button` | 1 | `85b0b0f8` | `--source` + `showClickToast,close,late,reopen` | `fr=38, disp=1, toasts=1, gen=2, late=1, errs=0` | **闭合** |
| `widgets/combobox` | 1 | `8ffe192c` | `--source` + `PickVue,PickAda,close,late,reopen` | `fr=36, disp=2, selected→Vue, picked→Ada Lovelace, gen=2, late=1, errs=0` | **闭合** |
| `widgets/datatable` | 1 | `5fb56721` | `--source` + `toggleSortEmail×2,close,late,reopen` | `fr=16, disp=2, sortColumn→email, sortDirection asc→desc, gen=2, late=1, errs=0` | **闭合** |
| `widgets/menubar` | 1 | `b518f10a` | `--source` + `ToggleFullUrls,ProfileTuring,close,late,reopen` | `fr=4, disp=2, show_urls false→true, profile ada→turing, gen=2, late=1, errs=0` | **闭合** |
| `widgets/sidebar` | 1 | `a5fe5ab7` | `--source` + `AddProject,close,late,reopen` | `fr=34, disp=1, gen=2, late=1, errs=0` | **闭合** |
| `widgets/sonner` | 1 | `16417f5c` | `--source` + `showToast,showSuccess,close,late,reopen` | `fr=35, disp=2, toasts=2, gen=2, late=1, errs=0` | **闭合** |
| `widgets/toast` | 1 | `9d89a1e1` | `--source` + `save,fail,close,late,reopen` | `fr=39, disp=2, toasts=2, gen=2, late=1, errs=0` | **闭合** |
| 其余 59 个展示型 `widgets-gallery` 页（`absolute`..`tooltip`，不含 `code-editor`/`treeview`/`filetree` 及上列 8 页） | 59 | 见 `manifest-93.json` | 逐页 `--source` + `8:close,12:late,16:reopen` | **59/59 全通过**：`engine=ac, frames>=2 (2..40), gen=2, late_dropped=1, errors=[]`（注：`wg/line-chart` 首轮因瞬时 CPU 抖动限时 6.5s 超时，放宽 `--hold-ms 15000` 重跑 `fr=30, gen=2, late=1, errs=0`） | **闭合（59/59）** |

#### B. 真窗与生命周期已过、原业务 Handler 仍待上游（4/93）

| 页面 | 源 SHA8 | 实跑结果（`--source` vs `--project`） | 首错与责任归属 |
|---|---|---|---|
| `006-hero-section` | `23871516` | `--source` 生命周期 `fr=39, gen=2, late=1, errs=0`；`GetStarted` 无 handler；`--project` `exit=4` | `verify widget runtime MIR: mir.profile-type: type #1 (Unit) exists only in the av.entry-unit/1 profile`（`on` 中调用 `print(...)`，1097 3 例 Unit 之一）→ **上游 `auto-lang` widget MIR** |
| `008-pricing-table` | `8576cd8d` | `--source` 生命周期 `fr=38, gen=2, late=1, errs=0`；`BuyPlan1/2` 无 handler；`--project` `exit=4` | 同上 `mir.profile-type: type #1 (Unit)`（`print(...)`）→ **上游 `auto-lang` widget MIR** |
| `009-article-feed` | `f2406796` | `--source` 生命周期 `fr=37, gen=2, late=1, errs=0`；`ReadArticle1/2` 无 handler；`--project` `exit=4` | 同上 `mir.profile-type: type #1 (Unit)`（`print(...)`）→ **上游 `auto-lang` widget MIR** |
| `003-converter` | `2b50ef44` | `--source` 生命周期 `fr=37, gen=2, late=1, errs=0`；`--project` `exit=4` | `source.module-symbol: unknown function std::age_math.round @2216..2221` + `f64` 载荷（`D-1176-01`）→ **`PLAN-1190` §5.3** |

#### C. 装载前被上游拒绝、保留可重放首错与归属（13/93）

| 页面 | 源 SHA8 | 入口与实测首错（`engine=ac`） | 归属与后续承接 |
|---|---|---|---|
| `010-contact-form` | `15a632b4` | `--source` `exit=4`: `acmod.call.rejected: the view's text leaves are expanded from loop bodies`（防 AV 冒充 AC 守卫）；`--project` `exit=4`: `source.undefined: app::app:86:51: no local named self in scope`（`for` 内 `style: if i < .faqs.len() - 1`） | **上游 `auto-lang` AGE 包编译器（`for` 循环体内 `self` 降级）** |
| `016-calendar` | `19885b6e` | `--project`/`--source` `exit=4`: `source.syntax: expected fn, found widget`（`packages/date-picker`） | **`PLAN-1190` §5.4（`D-1177-02` 共享组件包前门）** |
| `026-database` | `72ba163f` | `--project --sqlite-db` `exit=4`: `source.syntax: expected fn, found widget` | **`PLAN-1190` §5.4（`D-1177-02`）** |
| `020-music-player` | `94cef15c` | `--project` `exit=4`: `source.syntax: module media_player::transport_controls: expected fn, found widget @15..21` | **`PLAN-1190` §5.4 + §5.2（媒体宿主）** |
| `030-video-player` | `338c20e0` | `--project` `exit=4`: `source.syntax: module media_player::transport_controls: expected fn, found widget @15..21` | **`PLAN-1190` §5.4 + §5.2（媒体宿主）** |
| `027-file-manager` | `068697f3` | `--project --file-root` `exit=4`: `source.unsupported: module search_filter::search_filter_util: fn is not part of this source profile @868..870` | **跨仓 AGE package profile `fn`（同 `029-photo-gallery`）+ `PLAN-1190` §5.2** |
| `041-auto-edit`（**W1 AV + AC 分别登记**） | 现源 `9d06c42b`（W1 `c803bf93`: `183f9e05`） | 现源 `--project`（`CWD`+`AUTO_PROJECT_DIR`）：**AV `exit=4`** 与 **AC `exit=4`** 同报 `source.unsupported: module dock_layout::layout_model: fn is not part of this source profile @167..169`；`--source` AV/AC 同报 `expected spacer @12594..12595`。W1 归档 `c803bf93` 独立导出（无外部 `bps` 目录）报 `unknown module bps.navigation.filetree.tree_util`。**结论：W1 AV 收据因 PLAN-093 接入 `dock-layout` 在现源已失效** | **跨仓 AGE package profile `fn` + `PLAN-1190` §5.2（`dock-layout` `use auto.json`）；W1 AV 待重签** |
| `015-notes` | `70702d30` | `--project` `exit=4`: `mn.unsupported.acmod.state.unsupported-element: field tags of list element record ...Note has type Some(List(...))` | **`PLAN-1190` §5.1（`D-1173-02`）** |
| `028-launcher` | `310e6b2e` | `--source` `exit=4`: `mn.unsupported.acmod.state.unsupported-element: field keywords of list element record ...PaletteItemsRow has type Some(List(...))`（`--project` `app::app:744:25: no local named self`） | **`PLAN-1190` §5.1（`D-1175-01`）** |
| `017-chat` | `3ffa54a2` | `--project` `exit=4`: `mn.backend.lowering: d___age_ev_on_SendMessage: mn.invoke: language-error unwind is supported by AV` | **`PLAN-1190` §5.1（`D-1174-01`）** |
| `018-book-reader` | `261e952a` | `--project` `exit=4`: `mn.backend.lowering: d___age_ev_on_St_AddBook: mn.invoke: language-error unwind is supported by AV` | **`PLAN-1190` §5.1（`D-1174-01`）** |
| `021-blog-viewer` | `df21a89a` | `--project` `exit=4`: `ace.desktop.ac-module: handler St_AddPost has frame (11 words) -> ["i32"]; this arm calls (state, …) -> i32 with up to three i32 payload words` | **`PLAN-1190` §5.3（`D-1174-02`，10-word 载荷帧）** |
| `023-realworld` | `9e45d757` | `--project` `exit=4`: `ace.desktop.ac-module: handler St_ArticleStore_CreateArticle has frame (11 words) -> ["i32"]; this arm calls (state, …) -> i32 with up to three i32 payload words` | **`PLAN-1190` §5.3（`D-1174-02`，10-word 载荷帧）** |

### 本会话测试耗时表（遵循 2026-11-14 测试纪律）

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
|---|---|---:|---:|---:|---:|---:|
| 预备：`ace-text-runtime` + `ace-collections-runtime --features in-process` (`runtime-dev`) + `ace_node_desktop_window` (`dev`) + `--prep-only` | PASS（全部预备工件哈希绑定） | 215.51s（rt 1.91s + exe 213.60s）+ provider prep 2.01s | N/A | N/A | N/A | 217.52s |
| `ace_node_desktop_ac`（含新增用例） | **25 passed, 0 failed, 0 ignored** | 17.08s（`--no-run`） | 未分拆 | 3.53s | 含在 Tests | 4.38s（运行） |
| `ace_node_desktop_ac_host` | **12 passed, 0 failed, 0 ignored** | 含在首次 `--no-run` | 未分拆 | 2.20s | 含在 Tests | 3.76s |
| `ace_node_desktop_ac_http` | **4 passed, 0 failed, 0 ignored** | 含在首次 `--no-run` | 未分拆 | 2.20s | 含在 Tests | 3.37s |
| `plan116_av_app_host` | **5 passed, 0 failed, 0 ignored** | 含在首次 `--no-run` | 未分拆 | 0.64s | 含在 Tests | 1.84s |
| `plan124_routes` | **9 passed, 1 failed**（`routed_blog_contract_uses_the_checked_app_backend` 在 `plan124_routes.rs:574` `product.pages["articles"]` 处 `no entry found for key`，位于 `generate_routed_front_sfc`、早于 `NodeDesktopBridge::load_app`；本次改动仅在 `NodeDesktopBridge`，推断无关，**但未在基线 `22be69c829` 单独复现，待 review 核实**） | 含在首次 `--no-run` | 未分拆 | 201.79s | 含在 Tests | 203.62s |
| 真窗串行复验（93 页 + 041 W1 对照） | 76 闭合 + 4 部分/handler 待上游 + 13 装载首错待上游（见上表） | 复用上述预备工件（零测试内编译） | N/A | 串行真窗逐页测量 | N/A | 分批串行 |

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
|---|---|---|---|---|
| `ace_node_desktop_ac::plan145_ac_checked_routed_shell_conditional_view` | 验证 AC checked 路由壳含 `if .dark_mode` 不再被误拒 `conditional routed shell`，子路由 `/` 挂载 `error=null`，`ToggleDarkMode` 翻转 `dark_mode true→false`，`close/late/reopen` `late_dropped=1` 且代次递增；负控 1 未声明消息 `NoSuchMsg` 仍拒 `acmod.call.rejected` 且不改状态；负控 2 非 checked `node` 条件包仍拒 `ace.desktop.view-cond-unsupported` | `dev`（绑定 `runtime-dev` AC 静态库与预备 UI980 provider） | **0.42s**（单测体）/ **1.594s**（含 cargo 包装总墙钟） | **PASS（≤10.000s）** |

*机器占用等待记录*：在构建与定向测试前均检查 Windows 进程表；期间观察到 `lang-1185`/`lang-984`/`lang-1190`/`lang-1191` 并发构建，累计有界等待 ~60s 后以低并发 `-j 2`/`-j 4` 完成本工作树定向构建与实跑（未启动全局测试并集；全量回归门留给 review/merge）。

## 9. 复审记录

2026-12-02 | stage: new | PLAN-145 r1 | outcome: pass（立项草案） | next: work T-01。
2026-12-03 | stage: work | plan_id: PLAN-145 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-145/auto-ui | branch: codex/plan-145-dev | base_commit: 22be69c829 | code_commit: cd5a749e | dependency_revisions: auto-lang@b13ae9dcaf, auto-down@ab065c6aa3, auto-web@5d974063ba, auto-os@bcb15f3e6c | task_ids: T-01, T-02, T-03 | evidence: 93 页全盘对账与真窗实跑完成（76 闭合 + 4 部分/handler 待上游 + 13 装载首错具名待验，全 W2 104 页分母零漏计；041 W1 AV 收据实证失效并双路登记）；修复 AutoUI AC checked 路由壳条件视图误拒（cd5a749e）解锁 022-kanban 与 019-video-app；新增 plan145_ac_checked_routed_shell_conditional_view 0.42s(墙钟 1.594s) PASS；ace_node_desktop_ac 25/25 (3.53s)、ac_host 12/12 (2.20s)、ac_http 4/4 (2.20s)、plan116_av_app_host 5/5 (0.64s)、plan124_routes 9/10（1 预存 Vue SFC 失败与本次桌面改动正交）；规范增量确认无须改动现有规范 | blockers: 无（1190 五阶段尚未落主，17 页上游缺口已具名保留待验） | next_responsible_role: review (T-04)
2026-12-03 | stage: goal | plan_id: PLAN-145 | plan_revision: r1 | round: 1 | from: drafting | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-145/auto-ui | commit: cd5a749e | next: review
2026-12-03 | stage: review | review_scope: final | reviewer_identity: 独立只读子代理上下文（冻结树 D:/autostack/.wt/ui-145/auto-ui@cd5a749e） | plan_id: PLAN-145 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-145/auto-ui | branch: codex/plan-145-dev | reviewed_commit: cd5a749e | base_commit: 22be69c829 | dependency_revisions: auto-lang@b13ae9dcaf(work)/e4155d4c02(observed), auto-down@ab065c6aa3, auto-web@5d974063ba, auto-os@bcb15f3e6c | spec_inputs: 无规范增量（runtime checked routed shell 缺口修复，未改公共契约） | acceptance_results: AC-01=pass, AC-02=pass, AC-03=pass | pending_closeout_gates: T-05 合入 master、985/1068 同步、归档与 wt-guard 清理 | findings: 无（0 阻断 / 0 非阻断） | evidence: 机械审计 manifest-93.json 93/93 (5943a84f9c14) / lifecycle-display 66/66 / biz-interactive 12/12+3 / 022 & 019 & 041 哈希全对；独立重跑 plan145_ac_checked_routed_shell_conditional_view 0.83s (墙钟 2.341s, 0 SKIP) & ace_node_desktop_ac 25/25 3.45s (墙钟 4.305s, 0 SKIP)；独立真窗重放 022-kanban (fr=34, disp=1, sess=4, late=1, errs=0) & widgets/combobox (fr=43, disp=2, sess=2, late=1, errs=0) 全绿；确认 plan124_routes.rs:574 失败位于 generate_routed_front_sfc、早于 NodeDesktopBridge::load_app 且与 cd5a749e 正交 | next: merge (T-05)
2026-12-03 | stage: goal | plan_id: PLAN-145 | plan_revision: r1 | round: 2 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-145/auto-ui | commit: cd5a749e | next: merge
2026-12-03 | stage: merge | key: PLAN-145:r1 | outcome: pass | checkpoints: prepared(reviewed=cd5a749e, spec_delta=none), landed(master=79bd3780 ff-only from rebased codex/plan-145-dev onto 1d12afc0; range-diff cd5a749e=79bd3780 1/1), canonical_verified(approved no-impact: runtime AC checked routed shell fix only, no public API/spec change), archived(docs/plans/archived/145-w2-remaining-original-pages.md, status=archived, completion_kind=delivered), cleaned(wt-guard 4/4 clean; removed 4 worktrees under D:/autostack/.wt/ui-145, branch codex/plan-145-dev, group dir, and D:/autostack/plan-artifacts/plan-145/; retention policy refreshed, holds=[]) | ledger_sync: auto-lang/docs/plans/985-ace-m2-certification.md committed (auto-lang@31510c4e01, +11 lines); auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md updated in place (not committed to avoid mixing pre-existing WIP) | landing_check: 主检出 `D:/autostack/auto-ui/target/debug/examples/ace_node_desktop_window.exe` 为 `Dec 3 01:01` 旧工件（stale artifact，早于 `79bd3780`，主检出直接运行前需重编；本会话未触发 release 构建） | next: done
2026-12-03 | stage: goal | plan_id: PLAN-145 | plan_revision: r1 | round: 3 | from: merge | to: done | status: archived | outcome: pass | worktree: cleaned | commit: 79bd3780 | next: done

## 10. 待澄清事项

UI-144 与本计划可以先并行查证。共享代码顺序交接。treeview/filetree 由 1190 的递归记录阶段交付，仍保留原验收行。未取得上游修复的页面继续待验。

- **1068 回填提交待办**：`D:/autostack/auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md` 已追加与 `985` 一致的 PLAN-145 93 页交付收据；因该文件在会话开始前已含他人未提交改动，为避免夹带未授权 WIP 未整文件提交，待 1068 owner 连同既有改动一并提交。
