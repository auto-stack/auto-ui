---
plan_id: PLAN-290
status: archived
feature_name: "M4 · AGE 会话接入 AACE 受检事件"
author: [Codex]
created_at: 2026-12-24
updated_at: 2026-12-24
plan_revision: 1
depends_on: [auto-lang/PLAN-1430, auto-lang/PLAN-1432, auto-lang/PLAN-1450]
supersedes_spec_components: []
new_spec_components: [docs/specs/runtime/age-checked-events.md]
touched_goals: []
affects: [auto-ui/age-ace-session]
current_step: 6
total_steps: 6
---

# PLAN-290 · M4 · AGE 会话接入 AACE 受检事件

## 0. 变更摘要

**UI-290 · 已交付（`auto-ui/master@9e8b5db7`）。** 用同版受检事件驱动真实的 AgeSession，在成功发送、坏编辑、恢复和旧事件迟到时检查实例状态。1432 负责验证生产方与参考结果，本案负责 UI 会话的实际采用。

## 1. 目标

让调用方看到事件发给了哪个组件实例、哪些状态发生变化、拒绝时保留了什么。错误必须能追溯到本次输入。范围限事件与热更新，通用会话协议和后端整体迁移留给后续里程碑。

## 2. 架构方案

按会话显式选择事件来源。对打开和更新的模块取得 AACE 受检结果，将其与可运行的包及正文代次共同保存。所有带参发送先按本次受检结果验证，再交 AGE 执行。沿用现有调度与观察机制，记录实际执行后端。保留独立的 RACE 对照。

**开工条件（全部满足）。** ① [语言仓 1430](../../../../auto-lang/docs/plans/archive/1430-m4-aace-checked-events.md) 已合入 `aace-dev`。② [1432](../../../../auto-lang/docs/plans/archive/1432-m4-aace-consumer-replay.md) 已按同版完成重放、差异核对、宿主对照和交接。③ [1450](../../../../auto-lang/docs/plans/archive/1450-m4-aace-checked-event-export.md) 已交工程外入口。UI 须在测试工程外按指南用本案样本复现输入身份、代际、受检结果或带原文位置的错误。核对通过即可开始 T-01。

**次序。** [UI-289](289-m4-aace-lsp-project-diagnostics.md) 已归档。条件具备后，本案与 [UI-291](../291-m4-aace-component-event-arguments.md) 可并行。三案互不依赖。人手有限时先 AGE 后组件。开工前可只读核对版本、准备样本。

## 3. 技术栈

Rust、`age-ace-session`、AGE 模块编译与实例调度、1432 交接指明的受检事件入口。只在 UI 会话内适配交付契约，不复制语言仓测试模块或自定义跨仓协议。

沿用已从 `auto-ui/master@808a8d9b` 建立的独立分支 `plan-290-dev`，目录 `~/.codex/worktrees/ui-290/auto-ui`。固定 Cargo 所需的同级只读仓及锁，独立记录 AACE 生产方提交、工具和生成包身份。若两者需要不同的语言仓版本，分组构建后显式传入产物。禁止软链接和改动其他在途树。材料只放 `~/autostack/plan-artifacts/ui-plan-290/`，记入本案并在合入时折叠摘要、清理。

## 4. 需求分析与背景调查

依据 [UI 联合路线 §9](../../design/autoui/m3-linux-runtime-and-delivery.md#joint-m4-m13-ui)、[M4 宿主分工 §4A](../../../../auto-lang/docs/design/strategy/v06-m4-delivery-roadmap.md#closure)、[Design 78](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#ace-impl) 与 [UI 规范](../../specs/README.md)。用户已同意 Spark 取号及三案分工，本轮只立案。实施限 UI 仓本案入口与测试，语言仓仅消费其交付。M4～M8 仅在 Spark Linux ARM64 验收。Windows 产品保持 Rust ACE（RACE），Aunix 与 Windows 的切换验证统一归 M8.5。

`auto-ui/master@25742e0e` 的 `crates/age-ace-session/src/age_session_core.rs` 中，`AgeSession::open*` 和 `compile_modules` 使用 `compile_age_package_with_scenario`。`send_args` 经 `send_args_to` 调度，另有组件定向入口。`update_module_checked` 在候选编译及检查通过后替换。现有 1297 与 `s3` 可观察行为，仍需证明本次 AACE 结果确实参与发送与换代。

1432 T-00 在 `auto-ui@5245b313` 上遇到 `--locked` 退出 101，未运行用例。该提交属于另一条工作线。以干净版本组合重新核对，失败保留首因并交依赖负责人，禁止去锁绕过。

## 5. 详细设计

1. 记录会话、模块清单与原文、配置、生成包、目标组件和正文代次。打开时确认受检结果与可运行包属于同一份输入。换错生成包、用另一个会话的同名事件或缺少身份时在执行前拒绝。
2. 在 `send_args`、`send_args_to` 和 `send_args_to_component` 的共同调度边界核事件名、目标实例、可见范围、参数数量、顺序与类型。依据受检签名和绑定生成执行输入，拒绝路径不入队、不触发处理器、不改变状态或推进派发计数。记录源文件、错误码和原文字节范围，宿主输入无源码位置时保留来源信息。
3. 在 `update_module_checked` 准备候选，确认受检输入、编译、原有检查回调及场景重放均成功后再整体替换。任何一步失败保留旧正文、身份、状态和可用事件。修复成功后旧结果和迟到请求不得写入新实例。
4. 区分每次派发递增的 `generation()` 和正文更新的 `body_generation`。同一正文内连续合法派发均生效。停止、关闭或重开后旧会话的请求不得复用。列明仍沿用的执行器及后续迁移边界。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | `docs/specs/runtime/age-checked-events.md` | 原会话按现有包派发。新增显式受检事件的来源绑定、发送和候选切换规则 | 保证拒绝无副作用和坏编辑可恢复 | AC-01、AC-02、AC-03 |

合入时在目标规范记录已验证行为并补 UI 规范入口。另回填 UI 路线 §9 与语言仓 M4 §4A 的采用提交、适用范围和未验项，保留联合冻结的独立签收。

## 6. 测试设计

以下均待执行。真实 AACE 接入测试由 Spark 显式启用，启用后缺少生产方须报告失败。默认产品测试不要求安装研发工具。在干净的 Spark 专树记录提交、锁、命令、退出码、实跑及跳过项。work 负责 V-01～04，review 独立复现关键正反例，merge 核冻结版本的受影响全集，输入与提交一致时可复用已核实的结果。

- V-01 · 在真实入口重放 1432 的同源输入及错误样本。核对源文件、版本、生成包与诊断。以同名不同签名、替换受检产物、禁用生产方验证确有消费。单跑 Rust 参考只能作对照。
- V-02 · 以 `crates/age-ace-session/tests/legacy_ui_events_and_lifecycle_1297.rs` 中 `p1297_ev_send_args_updates_multiple_fields` 的 Counter 为基准。先发 `Add(7)`，观察两字段为 `(7, 7)`，再发 `Add(5)` 得 `(12, 5)`。多实例与组件定向只改变目标。错类型、错参数数目、越界及不可见目标均核调用前后状态和代次。
- V-03 · 复用 `s3.rs::s3_bad_edit_keeps_the_old_generation_then_recovers` 和 `legacy_ui_reload_and_diagnostics_1297.rs`。依次注入坏源码、检查回调失败、旧版合法发送、修复更新、旧代迟到、跨会话重放、停止后发送。分别证明旧版可用、新版可用、错误请求无效果。
- V-04 · 对同一份输入分别运行显式 AACE 与默认 RACE，列明执行后端和可解释的差异。核对原有生命周期、事件与重载回归，未覆盖的场景单列。

T-01 记录生产方复现命令与输入路径。新增 `crates/age-ace-session/tests/m4_aace_checked_events.rs`。真实接入由 `AUTO_UI_M4_AACE=1` 显式启用，另需 `M4CE_TOOL`（`m4-checked-events`）、`M4CE_GEN1_DIR`（本案制备目录）、`M4CE_IDENTITY`（`prepare --out`）、`M4CE_AGE_SAMPLE`（语言仓 `samples/age-counter/main.at`，须在测试工程之外）；启用后缺任一项即失败，未启用时用例返回并注明。首条命令带 `export AUTO_UI_M4_AACE=1` 与上述四项。在 UI 专树执行以下检查。

```bash
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p age-ace-session --test m4_aace_checked_events
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p age-ace-session --test legacy_ui_events_and_lifecycle_1297 --test s3 --test legacy_ui_reload_and_diagnostics_1297
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p age-ace-session
```

## 7. 验收标准

- AC-01 · work · V-01、02 证明真实受检输入决定发送，Counter 和多实例效果符合期望，能识别错产物。
- AC-02 · work · V-02、03 拒绝可定位且无副作用，同代连续发送有效，更新失败可继续使用旧版，成功后拒收旧事件。
- AC-03 · work · V-04 适用回归通过，明确 AACE 检查与实际执行的职责，默认路径不变。
- AC-04 · review · 独立复核 AC-01～03、来源身份、故障反例、默认路径与改动边界。无未处理警告、静默回退或未说明的跳过项。
- AC-05 · merge · 冻结版本通过 §6 适用集合。SD-01、双仓路线状态及归档记录可追溯到实际提交，未代签其他平台或整个 M4。

## 8. 执行步骤

- [x] T-01 · work · 依赖 §2 三项交付。核 `age_session_core.rs` 和生产方入口，固定可调用的正反样本与清单，复现 1297 基准，V-01、AC-01。
- [x] T-02 · work · 依赖 T-01。在 `AgeSession::open*` 与 `send_args*` 接入受检输入，新增 `m4_aace_checked_events.rs` 验两字段和目标隔离，V-01、02，AC-01、02。
- [x] T-03 · work · 依赖 T-02。在 `update_module_checked` 核候选提交和正文代次，复验 `s3`、拒绝与迟到，V-03、AC-02。
- [x] T-04 · work · 依赖 T-03。对同版执行完整会话包和参考路径对照，列明保留的执行职责与差额，V-01～04、AC-01～03。
- [x] T-05 · review · 依赖 T-04。独立复核实现差异与 §6 正反例，核对 SD-01、遗漏和风险，记录 AC-04 结论。
- [x] T-06 · merge · 依赖 T-05 通过。核冻结版本、V-01～04 与 AC-05，合入 `auto-ui/master`、沉淀规范、回填路线、归档并按守卫清理专树和材料。

## 9. 复审记录

2026-12-24 · stage: new · PLAN-290 r1 · outcome: blocked · next: 核齐 §2 后进入 work / T-01。以 `auto-ui/master@25742e0e`、§4 所引路线及 1430、1432 的交付边界为立案依据。仅核文档、入口和依赖，未实施，未运行 §6。

2026-12-24 · 开工复核。`plan-290-dev` 从 `auto-ui/master@808a8d9b` 建树，配对 `auto-lang@80670887db`、`auto-parser@c72274ca`。按 [1449](../../../../auto-lang/docs/reports/plan-1449.md) 和 [1450](../../../../auto-lang/docs/reports/plan-1450.md) 的交付入口，以 Spark Gen1 `debug` 独立重放工程外样本。首次制备缺少 `ace-aac-bridge` 产物，单独构建后重试通过。`age-290-g1` 的检查与发布均为 `ok`，`Add(7)` 和 `Add(5)` 得 `(7,7) → (12,5)`。接下来核 1297 基准、反例与真实 `AgeSession`。当前 `executing` 0/6，尚无真实采用提交。保留原测试与复审要求，交 [1454](../../../../auto-lang/docs/plans/1454-m4-aace-joint-signoff.md) 联合复验。

2026-12-24 · stage: review · PLAN-290 r1 · review_scope: final · outcome: pass · reviewed_commit 921c38cc · worktree `/home/zpm/.codex/worktrees/ui-290/auto-ui` (`plan-290-dev`, base `808a8d9b`) · Review: docs/reviews/plan-290.md · 独立复核 AC-01～04 全过（10 新用例实测 ≤6.318s、回归 15+3+14、整包 71、默认路径与失败即报探针、3 个复审反例探针全过），无阻塞发现，R-01～R-05 为非阻塞记录，AC-05 待 merge。

## 10. 待澄清事项

UI-290 负责人核对两次发送、身份和代际，复核 `(7,7) → (12,5)` 对应的实际会话输入。若入口无法消费，保留原始输入与拒绝原因，交对应维护方修复后复验。
2026-12-24 · stage: work · PLAN-290 r1 · outcome: execution_done · next: review / T-05。worktree `/home/zpm/.codex/worktrees/ui-290/auto-ui` (`plan-290-dev`) base `808a8d9b`（`auto-ui/master`），implementation commit `921c38cc`，docs commit `7e986e9d`。同级只读依赖（分离树，无软链接）：auto-lang `aace-dev@80670887db`（含 1450 `3282820921`、1452、1453）、auto-parser `c72274c`、auto-web `f5ea253`、auto-down `c4c9e89`。`Cargo.lock` 仅把 `serde_json` 记为 `age-ace-session` 的直接依赖（+1 行）；`--locked` 在补齐同级树后通过，未去锁（1432 T-00 的首因是同级依赖树缺失，本次复现退出 101 后以固定树消除）。

- **生产方复现（T-01）**：`plan-artifacts/ui-plan-290/prepare-gen1.sh`、`prepare-gen1b.sh`（`ACE_PREPARE_GEN1_COMPILE_ONLY=1`，runtime-dev 2s、工具 44s+3s、release 制备器 62s、`prepare-gen1` 23s、工具 10s）→ `gen1-1`；`m4-checked-events prepare` 退出 0（0.106s），身份 compiler `f3ab8b1571c0…`、package `7582693d8cb3…`、checker `m4ce-event/1`；`m4-checked-events-consumer replay`（AGE 样本）退出 0（1.726s），`states: [[7,7],[12,5]]`、Add handler row 71。原制备目录 `compile.manifest`/`aac1053-compile.exe` sha256 在用例前后一致。
- **实现（T-02、T-03）**：`age_session_core.rs` 新增无外部依赖的 `CheckedEventSource`/`CheckedScope`/`CheckedComponent`/`CheckedMessage`/`CheckedSlot`/`AgeDispatchTicket`，`open_checked`、`open_modules_checked`、`attach_checked`、`checked_events`、`event_backend`、`dispatch_ticket`、`send_args_with_ticket`；`send_args*` 在调度前检查；`update_module_checked`、`commit_modules`、`restart` 把受检结果绑到新正文代。`checked_events.rs`（新）是 `M4CE/1` 命令客户端。`docs/specs/runtime/age-checked-events.md`（新，SD-01）与 `docs/specs/README.md` 入口。
- **实跑（`7e986e9d`，Spark Linux ARM64，`rustc 1.100.1`，dev/test 档，起跑前负载 3.05，占用检查 1 轮无等待）**：`cargo test --offline --locked -j 4 -p age-ace-session --test m4_aace_checked_events`（启用）10 passed / 0 failed / 0 skipped，墙钟 33.067s（含重编约 26s，测试 6.37s）；`--test legacy_ui_events_and_lifecycle_1297 --test s3 --test legacy_ui_reload_and_diagnostics_1297` 15+3+14 passed，墙钟 2.768s；整包 71 passed（15/14/15/10/4/3/10），墙钟 11.823s。默认未启用整包 71 passed、新用例 10 条返回并注明未执行（0.00s），墙钟 0.901s。

| 新用例 | 行为与断言 | 档 | 实测秒（串行单测运行） | 结果 / ≤10s |
|---|---|---|---:|---|
| `ui290_v01_disabled_producer_fails_loudly` | 缺制备目录 → `checked-producer-missing` | dev/test | 0.059 | pass |
| `ui290_v01_open_binds_checked_result_to_the_running_package` | 打开即绑 `(Counter, 0)`；默认会话仍 `race/ace-av` | dev/test | 1.690 | pass |
| `ui290_v01_wrong_producer_identity_or_tampered_package_is_refused` | 身份对调、改写包指纹 → `checked-rejected` stage identity | dev/test | 0.248 | pass |
| `ui290_v02_counter_two_checked_sends_reach_7_7_then_12_5` | `Add(7)`→(7,7)、`Add(5)`→(12,5)，`(generation, body)`=(2,0) | dev/test | 1.727 | pass |
| `ui290_v02_rejections_are_located_and_leave_state_untouched` | 类型/数量/未知名/越界带声明范围拒绝，状态与代次不变 | dev/test | 1.704 | pass |
| `ui290_v02_multi_instance_and_component_target_change_only_the_target` | 多实例与组件定向只改目标；无处理器消息拒绝 | dev/test | 3.292 | pass |
| `ui290_v03_bad_edit_callback_failure_and_recovery_keep_the_old_body_usable` | 进程内放行的 `Add(text)` 被 AACE 拒于 `app.main[180..183]`；修复后旧代/跨会话票拒绝 | dev/test | 6.323 | pass |
| `ui290_v03_disabled_producer_refuses_the_update_and_keeps_the_old_body` | 打开后禁用、篡改制备件 → 更新拒绝，旧正文可用 | dev/test | 1.913 | pass |
| `ui290_v03_stopped_session_refuses_sends_and_restart_drops_old_requests` | 回调失败不换代；停止拒绝；重开后旧票作废 | dev/test | 5.240 | pass |
| `ui290_v04_same_input_agrees_between_checked_aace_and_default_race` | 同输入两路径逐步同态；差异只在拒绝的定位 | dev/test | 1.842 | pass |

首轮记录（保留）：`t02-run-1` 8/10（两处用例设计：坏编辑先被进程内编译拒绝、断言串写错）、`t02-run-2` 9/10（更新后状态期望算错，实际 (19,2) 正确）、`t02-run-3`～`5` 与 `t04` 10/10；`bad_edit` 初版 8.058s，配平后 ≤6.43s。并行默认线程下 `t04` 最慢 6.365s；一次默认未启用运行在他人编译占用下报 8.40s，空闲复跑 0.00s。
- **保留的执行职责与差额**：执行仍是会话原有 ACE AV 调度（编译、原子提交、观察）；AACE 只做检查。无参发送、`tick*`、异步完成消息与 `stage_modules` 不做受检前置检查；`float/double` 载荷生产方不支持；组件发射属 UI-291；Windows/Aunix 未验。待 review（T-05，AC-04）与 merge（T-06，AC-05、路线回填、归档、清理）。
2026-12-24 · stage: merge · PLAN-290 r1 · outcome: landed → archived · next: 清理回执。worktree `/home/zpm/.codex/worktrees/ui-290/auto-ui` (`plan-290-dev`) 变基到 `auto-ui/master@c1dac758`（仅文档差异，`git range-diff` 实现提交 `921c38cc` = `9e8b5db7`，证据复用），`git push . plan-290-dev:master` 快进 `c1dac758..0bc3794b`。落地提交：实现 `9e8b5db7`、SD-01 `5981f6ea`、工作记录 `ad8123af`、复审 `0bc3794b`。AC-05：SD-01、UI 路线 §9、计划簿与语言仓 M4 路线均指向上述提交；未代签其他平台或整个 M4。[报告](../../reports/plan-290.md)。
2026-12-24 · stage: merge · PLAN-290 r1 · outcome: pass · 归档 `auto-ui/master@e384b3be`（含[报告](../../reports/plan-290.md)、[复审](../../reviews/plan-290.md)、SD-01 与路线回填），语言仓 `auto-lang@54d78a4182` 回填 M4 路线采用提交。清理：`plan-290-dev` 与 `master` 同提交（`e384b3be`）后删除专树 `~/.codex/worktrees/ui-290/auto-ui`、孪生只读树 auto-lang `80670887db`、auto-parser `c72274c`、auto-web `f5ea253`、auto-down `c4c9e89`、空组目录（共约 7.8G，0 软链接），以及 `plan-artifacts/ui-plan-290`（58 文件、约 127M：Gen1 `gen1-1`、身份、制备脚本与日志、各轮运行日志、复审草稿）；`/tmp` 无 `ui290-*` 残留。耐久证据已折叠在本节、报告、复审与 SD-01；无保留物、无遗留问题。复核哈希：归档计划 `b1fd68d2…`（清理回执前）、复审 `84260143…`、报告 `bb7d01f0…`。

