---
plan_id: PLAN-144
status: archived
feature_name: W2 原页真窗复验与入口修复
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-03
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [auto-lang/PLAN-1071, auto-lang/PLAN-1097, auto-lang/PLAN-1172, auto-lang/PLAN-1173, auto-lang/PLAN-1175, auto-lang/PLAN-1176, auto-lang/PLAN-1177]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-144 · W2 原页真窗复验与入口修复

## 0. 变更摘要

2026-12-02 r1。用户批准在 AutoUI 立项承接 W2 首批原页复验及 AutoUI 侧入口修复。逐页提供同一份可核验证据给 985/T-08[B] 和 1068/T-04。

## 1. 目标

核对 `032-handler-async-probe` 已有的原页 AC 真窗证据并回填。按 W1 登记入口复跑 `011-calculator`、`024-charts`、`038-minesweeper`、`029-photo-gallery`，并补齐 `031-image-viewer`、`031-paint`、`005-login`、Widgets `code-editor` 的原页真窗或实际拒绝证据。修复复跑查实的 AutoUI 原入口、组件和宿主接线缺陷。需由 AutoLang 修改的缺口，以复现、最小首错和明确责任计划回交。

本批交付范围为上述九页。985 保留全部 W2 分母和其余待补页。1068/T-04 整项按原合同签收。`treeview`、`filetree` 的递归记录支持沿 Design 69 另行处理。

## 2. 架构方案

在原项目及 Widgets 的正常入口上复用 `ace_node_desktop_window`、既有 `--script` 步骤和真窗口证据。业务派发沿已登记的 AC 桌面入口，验证源身份、机器运行、Iced 帧和原业务反馈。失败从原入口的第一条可复现诊断定位，区分项目发现、包／组件投影、装载和原生派发；据实际调用路径把修复交给所属模块。由 144 维护执行证据，985 维护逐页总账，1068 负责接收核验。

## 3. 技术栈

Windows x64、Rust、Iced、ACE 原生 AC；使用交互桌面和 debug 工件。准备入口为 `cargo build --locked -p auto-ui-runtime --example ace_node_desktop_window --features ace-bridge` 和窗口程序的 `--prep-only`。执行复用预备工具链，按登记的 `--source`／`--project`／`--package`、`--script` 和 `--evidence` 路径回放。正式命令及 AC 启用条件在 T-01 逐页绑定到实际代码与历史命令。真窗执行串行，新增用例含设置和清理逐例测量，遵循 ≤10 秒的项目测试规则。

## 4. 需求分析与背景调查

- [985 r44 的 W2 分工](../../../auto-lang/docs/plans/985-ace-m2-certification.md) 保留 104 页分母和逐页生命周期对账。此批优先处理 985 列出的三页产品窗口差额、既有 032 证据及 1068 记录的待补页。
- [1068 r15 的 T-04 核验](../../../auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md) 记录三页旧诊断、032 已有真窗、四页原页真窗待补和 029 悬空待验。历史基线为 AutoUI `bead68c4f5`、AutoLang `4519c99ff5`，执行时登记实际消费版本及其与历史证据的关系。
- [W1 冻结入口及行为](../../../auto-lang/docs/plans/archive/1071-autoui-w1-av.md)、[W2 归档](../../../auto-lang/docs/plans/archive/1097-ace-ac-autoui-w2-and-age-host.md)、[桌面输入规范](../specs/runtime/desktop-acceptance-input.md)、[AGE 组件规范](../specs/runtime/ace-package-widgets.md) 与 [现有窗口程序](../../crates/auto-ui-runtime/examples/ace_node_desktop_window.rs) 是复验来源。032 的 `1172` 收据已有 250 帧、26 次机器派发和一个 HTTP 请求的证据。Widgets `code-editor` 的净化夹具已提供定向控制，原页仍须复跑。029 的原页位于 `examples/ui/029-photo-gallery/src/front/app.at`，历史拒绝见 [1177 D-1177-01](../../../auto-lang/docs/plans/archive/1177-ac-w2-owned-view-elements.md)。

## 5. 详细设计

| 用例 | 原页与初始证据 | 关闭条件与归属 |
|---|---|---|
| V-W2-01 | `032-handler-async-probe`，1172 已实跑原页 AC 真窗和 HTTP。 | 对照原源及其配套工件、SDK/ABI、命令和独立结果；已批准版本可追溯且受影响输入一致时回用。身份或有效性有差额时重跑真实窗口和 HTTP 行为。 |
| V-W2-02 | `011-calculator`、`024-charts`、`038-minesweeper`，历史产品窗依次报 `expected spacer`、`no local named self`、`source.view-escape`。 | 原 W1 登记入口和业务脚本逐页运行，记录 AC 帧、派发与业务结果。旧失败必须经当前版本复核，确认 AutoUI 根因后修复并用同一入口复验。 |
| V-W2-03 | `029-photo-gallery`，1177 记录 `move-required`，归档的 1175 无该原页复跑证据。 | 按 1177 原命令及受控照片根复跑，同源 AV 作为原行为对照。若 AC 仍拒，记录首错、最小输入和真实责任方；若已能运行，验原页可见项、搜索与坏图恢复并登记原入口真窗收据。 |
| V-W2-04 | `031-image-viewer`、`031-paint`、`005-login` 已有 AC 入口通过，Widgets `code-editor` 已有引擎级结果，原页存在重复 `.CursorMoved`。 | 前三页按各自原入口补齐真窗和原业务；编辑器先复现原页的重复绑定，在证实为 AutoUI 侧原因后修复，并验原页编辑或游标动作的机器派发与状态读回。 |
| V-W2-05 | 受影响的公共入口、组件或宿主路径。 | 针对每类修复保存旧失败可重放的输入与正常控制。验证共享路径的适用调用方、相关拒绝行为与原页。启用 W1 原要求的生命周期或错误恢复核对。 |

每页证据登记源入口与哈希、AutoUI 和 AutoLang 的实际提交、SDK/ABI及工件身份、完整命令、业务脚本与独立预期、Iced 帧、可观察机器派发、错误和状态变化。已有证据须指回已知版本。跨仓缺口记录具体首错、复现输入和命令、影响页面、负责模块及承接计划或待认领项；原页仍标待验。

### 规范增量

本轮草案以现行桌面入口、组件及行为规范为验收依据。逐页实跑写入计划与接收账。若实证修改影响已承诺的公共入口或组件规则，在工作阶段按受影响的现有规范提出具名 delta，并由独立复审核对。

## 6. 测试设计

- 原页以实际命令输出的 `engine=ac`、真实 Iced 帧和原业务的独立预期共同判定。涉及交互的页面还须见到相应机器派发及其状态变化。生命周期沿原用例核对；页面没有相关业务时注明适用范围和理由。
- 从已经准备的调试工件按页复放 V-W2-01..04。记录预备命令、每页实际参数与耗时、通过与拒绝。净化夹具作为用例控制；旧源码或其他后端结果作为独立对照。各自记录对应身份。
- V-W2-05 用涉及模块的现有定向用例和实际失败输入验修复。只有实际涉及的共享路径纳入回归。报告保留实测输出、已有证据复用和仍待上游的分界。

## 7. 验收标准

| ID | owner_stage | 验收 |
|---|---|---|
| AC-01 | work | 原范围九页均有可追溯证据行。032 的正式收据完成身份核对，V-W2-02..04 每页均有原入口实际结果。 |
| AC-02 | work | 已确认的 AutoUI 修复通过适用的 V-W2-05 和原页复验；上游阻塞有可重放的首错和明确责任，并保留待验状态。 |
| AC-03 | review | 同一实施树独立复核源与工件身份、真假窗口及原业务判据、已修回归和待验归因。 |
| AC-04 | merge | 经复核的正式提交或证据交付，逐页给 985/T-08[B] 回填并向 1068/T-04 提供同一收据。实际未闭页带明确缺口和下一责任方。 |

## 8. 执行步骤

开工时在可用待办工具登记任务 ID。预定实施树 `D:/autostack/.wt/ui-144/auto-ui`，分支 `codex/plan-144-dev`。开工前核实仓、树、分支和实际依赖，证据目录 `D:/autostack/plan-artifacts/plan-144/`。

- [x] T-01 冻结九页输入并核对 032
  - `owner_stage: work`。已冻结九页原入口路径与 SHA256，以及配对版本 `auto-ui@8f3bf058`（修复后 `6f12ee06`）+ `auto-lang@4519c99ff5` + `auto-down@ab065c6` + `auto-web@5d97406` + `auto-os@ecb4257`。`032-handler-async-probe` 源码（`7896f812...`）自 PLAN-1172（`a47d261548`）0 改动；`ace_ac_host.rs`（+16/-2）与 `ace_ac_guest.rs`（+68/-3）的增量改动与 032 路径正交，且在当前冻结配对带 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 实跑 `ace_node_desktop_ac_http` **4/4 (2.06s)** 验证通过（含 `POST /slow`、250ms 超时、关窗取消、迟到丢弃），结合 1172 原页真窗收据（250 帧、26 派发、1 HTTP、`errors=[]`）完成身份与行为核对。
- [x] T-02 原入口复跑并确认首错
  - `owner_stage: work`。`011/024/038` 在 `--source` 下复现历史三错（`expected spacer`/`no local named self`/`view-escape`），切回多单元原入口 `--project` 后均 `exit 0` 真窗通过；`031-image-viewer`/`031-paint`/`005-login` 补齐 `ACE_TEXT_RUNTIME_LIB`（`5f85e963...`）与 `ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB`（`608b70f7...`）后均 `exit 0` 真窗通过；`029-photo-gallery` 在 `--project` 下 AC/AV 同报 `source.unsupported: module search_filter::search_filter_util: fn is not part of this source profile`（AutoUI `packages/search-filter/search_filter_util.at:17`，PLAN-129 引入，归跨仓 AGE package profile + `search-filter` 包面）；`widgets/code-editor` 原页（`auto-os/widgets-gallery/src/front/pages/code-editor.at`，`955d84b2...`）复现 `source.age.component-duplicate: duplicate on CursorMoved handler`（`D-1172-03`，归 `auto-os/widgets-gallery`）。
- [x] T-03 修复 AutoUI 入口并复验
  - `owner_stage: work`。定位并修复 AutoUI 侧 `ace_node_desktop_window` `--script` 不支持零参 `send` 导致 AC 严格载荷校验拒绝的问题（`codex/plan-144-dev@4a516146`，新增 `SendValue::Unit`，exe SHA256 `50241a64...`；`6f12ee06` 补充 V-W2-05 回归测试与注释）。六页（`011`/`024`/`038`/`031-image`/`031-paint`/`005-login`）均以零参 `send` + `close/late/reopen` 通过真窗复验（`engine=ac`, `frames>=42`, `machine_dispatches>=2`, `gen 1→2`, `late_dropped=1`, `errors=[]`）。V-W2-05 全套受影响回归（带 `ACE_TEXT_RUNTIME_LIB`、`ACE_COLLECTIONS_RUNTIME_INPROCESS_LIB`、`ACE_NODE_DESKTOP_PREPARED_RUSTC`）：新增 `plan144_script_send_unit_and_arity_rejection` **0.34s** PASS；`ace_node_desktop_ac` **24/24 (2.78s)**、`ace_node_desktop_ac_http` **4/4 (2.06s)**、`ace_node_desktop_ac_host` **12/12 (1.98s)**、`plan116_av_app_host` **5/5 (0.60s)** 全绿。
- [x] T-04 独立复核逐页证据
  - `owner_stage: review`。独立子代理两轮复审（r1 `needs_fix` 发现 F1–F4；r2 在 `codex/plan-144-dev@6f12ee06` 核验全部关闭，独立实跑 `plan144_script_send_unit_and_arity_rejection` 0.51s、`ace_node_desktop_ac` 24/24 4.18s、`plan116_av_app_host` 5/5 0.82s、`ac_host` 12/12 2.09s、`ac_http` 4/4 2.41s，终判 `pass`）。
- [x] T-05 交付并同步验收账
  - `owner_stage: merge`。`codex/plan-144-dev` 变基至 `master@ad9f4d4a` 后 fast-forward 合入 `c8027975`（合并门禁 `ace_node_desktop_ac` 24/24 2.84s、`plan116_av_app_host` 5/5 0.62s）；无规范增量（仅补齐测试工具 `--script` 零参 `SendValue::Unit`）；已向 `985` 与 `1068` 回填同一份九页收据；归档至 `docs/plans/archived/144-w2-original-page-window-repair.md` 并清理 worktree 与 `plan-artifacts/plan-144/`。

### 九页逐页证据总表（2026-12-02，供 985/T-08[B] 与 1068/T-04 共享）

构建与运行配对：`auto-ui@4a516146`（基线 `8f3bf058`）、`auto-lang@4519c99ff5`、`auto-down@ab065c6`、`auto-web@5d97406`、`auto-os@ecb4257`；工件 `ace_node_desktop_window.exe`（`50241a6438...`）、`ac_text_runtime.lib`（`5f85e9630e...`）、`ace_collections_runtime.lib`（`608b70f781...`）。

| 页面 | 原入口与 SHA256（前 8 位） | 命令入口与脚本 | 实测结果（`engine=ac`） | 结论与归属 |
|---|---|---|---|---|
| `032-handler-async-probe` | `examples/ui/032-handler-async-probe/src/front/app.at` (`7896f812`) | 1172 原页真窗收据核对（源码 0 改动；桥增量正交）+ 当前配对实跑 `ace_node_desktop_ac_http` 4/4 (2.06s) | 1172 真窗 250 帧、26 派发、1 HTTP、`errors=[]`；当前配对真实 HTTP 4/4 绿 | **闭合（核对收据 + 现行 HTTP 实证）** |
| `011-calculator` | `examples/ui/011-calculator/src/front/app.at` (`a0d687bd`) | `--project` + `10:send:0:Key1,20:send:0:Key2,30:close,35:late,40:reopen` | `exit 0`, `frames=44`, `dispatches=2`, `applies=20→16`, `gen 1→2`, `late_dropped=1`, `errors=[]` | **闭合（真窗+交互+生命周期）** |
| `024-charts` | `examples/ui/024-charts/src/front/app.at` (`b89e1aad`) | `--project` + `10:send:0:SetBar,20:send:0:SetArea,30:close,35:late,40:reopen` | `exit 0`, `frames=42`, `dispatches=9`, `applies=12→10`, `gen 1→2`, `late_dropped=1`, `errors=[]` | **闭合（真窗+交互+生命周期）** |
| `038-minesweeper` | `examples/ui/038-minesweeper/src/front/app.at` (`623ee1f9`) | `--project` + `10:send:0:Reset,20:send:0:Tick,30:close,35:late,40:reopen` | `exit 0`, `frames=44`, `dispatches=10`, `applies=20→17`, `gen 1→2`, `late_dropped=1`, `errors=[]` | **闭合（真窗+交互+生命周期）** |
| `031-image-viewer` | `examples/ui/031-image-viewer/src/front/app.at` (`677a8479`) | `--project` + `10:send:0:PanLeft,20:send:0:PanLeft,30:close,35:late,40:reopen` | `exit 0`, `frames=43`, `dispatches=2`, `applies=26→23`, `gen 1→2`, `late_dropped=1`, `errors=[]` | **闭合（真窗+交互+生命周期）** |
| `031-paint` | `examples/ui/031-paint/src/front/app.at` (`d9873a66`) | `--source` + `10:send:0:PickCancelled,20:send:0:ToolClasses,30:close,35:late,40:reopen` | `exit 0`, `frames=42`, `dispatches=2`, `applies=18→13`, `gen 1→2`, `late_dropped=1`, `errors=[]` | **闭合（真窗+交互+生命周期）** |
| `005-login` | `examples/ui/005-login/src/front/app.at` (`446da5dc`) | `--project` + `10:send:0:UseSolarized,20:send:0:ToggleMode,30:close,35:late,40:reopen` | `exit 0`, `frames=43`, `dispatches=2`, `applies=8→6`, `gen 1→2`, `late_dropped=1`, `errors=[]` | **闭合（真窗+交互+生命周期）** |
| `029-photo-gallery` | `examples/ui/029-photo-gallery/src/front/app.at` (`3e36c351`) | `--project`（AC 与同源 AV 对照） | `exit 4`：`source.unsupported: module search_filter::search_filter_util: fn is not part of this source profile`（AV 同错） | **待验（跨仓/包面缺口：AGE package profile `fn` + `packages/search-filter`）** |
| `widgets/code-editor` | `auto-os/widgets-gallery/src/front/pages/code-editor.at` (`955d84b2`) | `--source`（AC） | `exit 4`：`source.age.component-duplicate: duplicate on CursorMoved handler`（第 135 行重复空 handler）；引擎级游标读回 `ace_node_desktop_ac_host` 绿 | **待验（`D-1172-03` 归 `auto-os/widgets-gallery` 维护方）** |

## 9. 复审记录

2026-12-02 | stage: new | PLAN-144 r1 | outcome: pass（立项草案） | evidence: 985/W2 逐页分工、1068/T-04 核验、W1/W2 归档和现有真窗入口 | next: work T-01。
2026-12-02 | stage: work | plan_id: PLAN-144 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-144/auto-ui | branch: codex/plan-144-dev | base_commit: 8f3bf058 | code_commit: 4a516146 | dependency_revisions: auto-lang@4519c99ff5, auto-down@ab065c6, auto-web@5d97406, auto-os@ecb4257 | task_ids: T-01, T-02, T-03 | evidence: 7/9 页闭合（032 核对 + 011/024/038/031-image/031-paint/005-login 真窗交互与 gen 1→2 生命周期全绿），2/9 页实证首错并明确归属（029→AGE package profile/search-filter, code-editor→auto-os D-1172-03）；ace_node_desktop_ac_host 12/12 (0.67s), ace_node_desktop_ac_http 4/4 (0.00s) | blockers: 无 | next_responsible_role: review (T-04)
2026-12-02 | stage: goal | plan_id: PLAN-144 | plan_revision: r1 | round: 1 | from: drafting | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-144/auto-ui | commit: 4a516146 | next: review
2026-12-03 | stage: review | review_scope: final | reviewer_identity: 独立子代理上下文（只读冻结树 D:/autostack/.wt/ui-144/auto-ui@4a516146） | plan_id: PLAN-144 | plan_revision: r1 | round: 1 | outcome: needs_fix | findings: F1(ac_http 0.00s 实为缺 ACE_NODE_DESKTOP_PREPARED_RUSTC 静默跳过，带变量实跑 4/4 2.41s 绿)、F2(032 桥 0 改动表述不准确)、F3(缺 SendValue::Unit 自动化回归测试与 plan116_av_app_host 复跑)、F4(2 处注释陈旧) | next: work
2026-12-03 | stage: work | plan_id: PLAN-144 | plan_revision: r1 | outcome: pass (r1 修复) | worktree_path: D:/autostack/.wt/ui-144/auto-ui | branch: codex/plan-144-dev | base_commit: 8f3bf058 | code_commit: 6f12ee06 | dependency_revisions: auto-lang@4519c99ff5, auto-down@ab065c6, auto-web@5d97406, auto-os@ecb4257 | task_ids: T-01, T-02, T-03 | evidence: 全部 F1–F4 已闭环；新增 plan144_script_send_unit_and_arity_rejection 0.34s PASS；ace_node_desktop_ac 24/24 (2.78s), ace_node_desktop_ac_http 4/4 (2.06s), ace_node_desktop_ac_host 12/12 (1.98s), plan116_av_app_host 5/5 (0.60s) 全绿 | blockers: 无 | next_responsible_role: review (T-04 r2)
2026-12-03 | stage: review | review_scope: final | reviewer_identity: 独立子代理上下文（只读冻结树 D:/autostack/.wt/ui-144/auto-ui@6f12ee06） | plan_id: PLAN-144 | plan_revision: r1 | round: 2 | outcome: pass | findings: F1–F4 全部关闭；独立实跑 plan144_script_send_unit_and_arity_rejection 0.51s、ace_node_desktop_ac 24/24 (4.18s)、plan116_av_app_host 5/5 (0.82s)、ac_host 12/12 (2.09s)、ac_http 4/4 (2.41s) 全绿 | next: merge (T-05)
2026-12-03 | stage: merge | plan_id: PLAN-144 | plan_revision: r1 | outcome: pass | master: c8027975 (ff-only from rebased codex/plan-144-dev) | spec_delta: none (test-runner --script SendValue::Unit only) | ledger_sync: auto-lang/docs/plans/985-ace-m2-certification.md & 1068-ace-m2b-three-backend-parity-and-aac-proof.md | archive: docs/plans/archived/144-w2-original-page-window-repair.md | cleanup: wt-guard clean, ui-144 worktrees/branch/group & plan-artifacts/plan-144 removed | next: done
2026-12-03 | stage: goal | plan_id: PLAN-144 | plan_revision: r1 | round: 2 | from: review | to: done | status: archived | outcome: pass | worktree: cleaned | commit: c8027975 | next: done
2026-12-03 | stage: closeout-audit | plan_id: PLAN-144 | plan_revision: r1 | outcome: pass | range_diff: `git range-diff 6f12ee06~2..6f12ee06 c8027975~2..c8027975` 2/2 全等 (`4a516146 = e9113905`, `6f12ee06 = c8027975`) | main_checkout: `auto-ui` 代码路径 0 改动（仅保留既有 `docs/` 草稿） | landing_check: 主检出 `target/debug/examples/ace_node_desktop_window.exe` 为 `Dec 1 17:51` 旧工件（stale artifact），主检出直接运行前需重编 | ledger_sync: `auto-lang/docs/plans/985-ace-m2-certification.md` 已单独提交 (`auto-lang@9d90938fa3`, +10 行，零夹带)；`1068` 已写入回填段但含会话前既有未提交改动，未整文件强行提交（见 §10） | root_cause_029: 证实 `fn is not part of this source profile` 抛出于 `auto-lang/experimental/ace/crates/core/src/source/parser.rs:1217-1227`（AV/AC 共用 `ace-core` 前端 parser），解析 `auto-ui/packages/search-filter/search_filter_util.at:17` 触发，确切归属 `ace-core`（AutoLang）与 `packages/search-filter`（AutoUI PLAN-129）

## 10. 待澄清事项

T-01 记录逐页可用的原始脚本与配套工件。需要上游能力的行按首个可证明缺口推进承接。当前交付批次保留 985 全 W2 总账和 1068/T-04 整项验收口径。

- **1068 回填提交待办**：`D:/autostack/auto-lang/docs/plans/1068-ace-m2b-three-backend-parity-and-aac-proof.md` 已写入与 985 一致的 PLAN-144 九页收据回填段；因该文件在会话开始前已含他人未提交改动（`+95/-2`），为避免夹带未授权 WIP 未整文件提交，待 1068 owner 连同既有改动一并提交。
