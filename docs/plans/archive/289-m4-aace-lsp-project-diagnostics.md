---
plan_id: PLAN-289
status: archived
feature_name: "M4 · LSP 接入 AACE 工程诊断"
author: [Codex]
created_at: 2026-12-24
updated_at: 2026-12-24
plan_revision: 1
depends_on: [auto-lang/PLAN-1440]
supersedes_spec_components: []
new_spec_components: [docs/specs/runtime/aace-lsp-diagnostics.md]
touched_goals: []
affects: [auto-ui/lsp]
current_step: 6
total_steps: 6
---

# PLAN-289 · M4 · LSP 接入 AACE 工程诊断

## 0. 变更摘要

**UI-289 · 可先行。** 把 1440 的检查进程接到真实的 auto-lsp。以一次未保存的依赖编辑、一次失败和一次修复，验证编辑器能准确发布、保留和清空诊断。

## 1. 目标

让编辑器显式选用生成版进行工程检查，准确指出哪份打开的文件、哪个版本、哪段原文出错。仅检查，不执行用户程序。保留现有声明索引、测试发现及默认 RACE 诊断。

## 2. 架构方案

`didOpen/didChange/didClose` → 捕获工程内存快照 → 按配置选择诊断后端 → 每请求启动一次 `m4-project-check` → 核对完整响应帧、当前快照和受影响文件 → `textDocument/publishDiagnostics`。进程隔离与版本判断归宿主，语义和原文区间归语言仓。

**开工条件已满足。** [语言仓 1440 一期](../../../../auto-lang/docs/plans/archive/1440-m4-aace-project-check.md) 已在 `aace-dev@68a8f25d8` 交付命令和协议。无需等待 1440 的整仓批次遗留项、1430、1432、Gen1 提速、M5 会话或 UI 事件两案。

**交接。** [UI-290](../290-m4-aace-age-checked-events.md) 与 [UI-291](../291-m4-aace-component-event-arguments.md) 另接事件。1432 交付后由 M4 联合验收负责人补测适用事件诊断，记录能力差额。

## 3. 技术栈

Rust、Tokio、tower-lsp-server、stdio JSON-RPC、`M4PC/1`。协议以 1440 提交的 `docs/guides/m4-project-check.md` 与 `tests/aac-syntax/examples/m4-project-check.rs` 为准。

从已登记本案的 `auto-ui/master` 建独立分支 `plan-289-dev`，目录 `~/.codex/worktrees/ui-289/auto-ui`。固定 Cargo 所需的同级只读仓及锁，独立记录 AACE 生产方提交、工具和生成包身份。若两者需要不同的语言仓版本，分组构建后显式传入产物。禁止软链接和改动其他在途树。材料只放 `~/autostack/plan-artifacts/ui-plan-289/`，记入本案并在合入时折叠摘要、清理。

## 4. 需求分析与背景调查

依据 [UI 联合路线 §9](../../design/autoui/m3-linux-runtime-and-delivery.md#joint-m4-m13-ui)、[M4 宿主分工 §4A](../../../../auto-lang/docs/design/strategy/v06-m4-delivery-roadmap.md#closure)、[Design 78](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#ace-impl) 与 [UI 规范](../../specs/README.md)。用户已同意 Spark 取号及三案分工，本轮只立案。实施限 UI 仓本案入口与测试，语言仓仅消费其交付。M4～M8 仅在 Spark Linux ARM64 验收。Windows 产品保持 Rust ACE（RACE），Aunix 与 Windows 的切换验证统一归 M8.5。

`auto-ui/master@25742e0e` 的 `crates/auto-lsp/src/diagnostics.rs::check_project` 调用 `check_ace_project(AceEngineChoice::AceAV, …)`，有 `DocumentSnapshot` 和 `GenerationSnapshot`。`backend.rs` 负责收集文档、调度和发布。1440 已证明独立命令能检查工程，尚缺从真实 LSP 通知到版本化发布的验证。原有 `lsp_ace_diagnostics_971` 保留作默认路径对照。

## 5. 详细设计

1. 在 `crates/auto-lsp/src/` 增加独立适配模块（拟为 `m4_project.rs`）。以显式启动配置传入工具绝对路径、准备好的生成包目录、外部记录的预期身份及配置键。未选择时保持原行为。缺件、错误配置或工具失败须报告并保留有效诊断，禁止悄悄改用 RACE。
2. 用完整内存原文组成同一工程的请求，保存请求号、包、入口、文件名与 URI 的一一映射、版本、打开代、内容、配置和前端身份。遵守转义、纯文件名、64 份文档、单文件 512 KiB、总量 4 MiB、请求体 8 MiB 限额。同名冲突、跨工程混入或不支持的路径明确拒绝，不覆盖磁盘或混淆 URI。
3. 异步启动、限流，合并过期请求。核 `backend.rs` 现有超时、取消、关文档与关服路径（显式 M4 默认 15 秒检查预算，可由启动配置覆盖），终止并回收子进程，清理专用快照。验证字节长、摘要、结束行、无尾随数据、帧与退出码相符，核对请求和生成包身份。禁止解析显示文本或把异常转换为空列表。
4. 发布前再核当前工程的全部文档、内容与打开代、配置、前端和取消状态，核对完整 `affect` 集。只接纳退出 0 的有效 `ok`。按原文把半开字节区间转换为 UTF-16，支持 CRLF、非 BMP 字符与 EOF。保留 `unloc` 原因，禁止虚构位置。逐 URI 对有定位项发布，对确认无诊断的受影响文档清空。`rejected/2`、`failed/3`、损坏、超时、取消和迟到均不得发布或清空。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | `docs/specs/runtime/aace-lsp-diagnostics.md` | 当前只有 RACE 工程诊断。增加显式选择、快照核对、原文映射和发布规则 | 避免错代诊断与失败误清空 | AC-01、AC-02、AC-03 |

合入时在目标规范记录已验证行为并补 UI 规范入口。另回填 UI 路线 §9 与语言仓 M4 §4A 的采用提交、适用范围和未验项，保留联合冻结的独立签收。

## 6. 测试设计

以下均待执行。真实 AACE 接入测试由 Spark 显式启用，启用后缺少生产方须报告失败。默认产品测试不要求安装研发工具。在干净的 Spark 专树记录提交、锁、命令、退出码、实跑及跳过项。work 负责 V-01～04，review 独立复现关键正反例，merge 核冻结版本的受影响全集，输入与提交一致时可复用已核实的结果。

- V-01 · 在独立的语言研发树准备真实工具。以 `ws/main.at` 的 `use ws.util.hello` 调用 `hello()`，在 `util.at` 送入 `pub fn hello() int { return nosuch }`，核 `bind.unresolved`、原文 `nosuch` 和包身份。工具缺失、身份不符、同名文件、越限分别拒绝。
- V-02 · 新增 `crates/auto-lsp/tests/m4_aace_diagnostics.rs`，通过真实 auto-lsp 进程完成 initialize、打开、只改未保存的依赖、修复为 `return 1`、关闭。核 URI、版本、范围和空发布，磁盘原文不变。增加中文、emoji、CRLF、EOF 与无定位反例，预期位置独立计算。
- V-03 · 先产生可见诊断，再依次注入坏帧、截断、退出码错配、失败、超时和取消。让旧请求晚于新请求返回，覆盖只改依赖、同版本重开、配置或包变化。断言无错误发布和误清空，进程及快照无残留。注入只用于反例，正常通路必须使用真实工具。
- V-04 · 关闭显式选择后重放默认 971 诊断、声明与测试发现。记录实际选中后端、工具时延及未跑项。Windows 专属 `lsp_cli_roundtrip_971` 与 IDE 实机交 M8.5-C。

先在固定的语言仓研发树执行，`P` 指向本案材料目录，`frontend` 为新目录。

```bash
cargo build --offline -p ace-aac-syntax-conformance --example m4-project-check
cargo run --offline -p ace-aac-syntax-conformance --example m4-project-check -- prepare --out "$P/frontend"
```

保存 prepare 输出的身份。适配器调用 `m4-project-check check --frontend "$P/frontend" --snap-root "$P/snap"`。在 UI 专树按 T-02 记录的配置传入这些产物。

```bash
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-lsp --test m4_aace_diagnostics
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-lsp
```

## 7. 验收标准

- AC-01 · work · V-01、02 以真实进程和生成包验证未保存的跨文件编辑，能与默认路径区分。
- AC-02 · work · V-02 核对每个 URI 的版本、UTF-16 范围和修复清空，无错位或无依据清空。
- AC-03 · work · V-03、04 全部适用项满足，陈旧与失败保持上次结果，声明、发现及默认行为保持。
- AC-04 · review · 独立复核 AC-01～03、来源身份、故障反例、默认路径与改动边界。无未处理警告、静默回退或未说明的跳过项。
- AC-05 · merge · 冻结版本通过 §6 适用集合。SD-01、双仓路线状态及归档记录可追溯到实际提交，未代签其他平台或整个 M4。

## 8. 执行步骤

- [x] T-01 · work · 依赖 1440 一期，已满足。在专树核 Cargo 锁与 `backend.rs` 调度，制备工具并保存故障基准及期望输出，V-01、AC-01。
- [x] T-02 · work · 依赖 T-01。新增 `m4_project.rs`，接 `diagnostics.rs` 显式选择、组帧、解码、取消及失败分流，记录配置和复现命令，V-01、03，AC-01、03。
- [x] T-03 · work · 依赖 T-02。接 `backend.rs` 快照与发布，新增 `m4_aace_diagnostics.rs` 跑真实通知、UTF-16 和迟到场景，V-02、03，AC-02、03。
- [x] T-04 · work · 依赖 T-03。复验 971 与完整 auto-lsp 包，核无孤儿进程及错误回退，记录适用性和 M4 交件，V-01～04、AC-01～03。
- [x] T-05 · review · 依赖 T-04。独立复核实现差异与 §6 正反例，核对 SD-01、遗漏和风险，记录 AC-04 结论。
- [x] T-06 · merge · 依赖 T-05 通过。核冻结版本、V-01～04 与 AC-05，合入 `auto-ui/master`、沉淀规范、回填路线、归档并按守卫清理专树和材料。

## 9. 复审记录

2026-12-24 · stage: new · PLAN-289 r1 · outcome: pass · next: work / T-01。以 `auto-ui/master@25742e0e`、§4 所引路线及 1440 一期协议为立案依据。仅核文档、入口和依赖，未实施，未运行 §6。
2026-12-24 · stage: work · PLAN-289 r1 · outcome: execution_done · worktree `/home/zpm/.codex/worktrees/ui-289/auto-ui` (`plan-289-dev`) base `494d9777`, commit `07206412`; sibling dependencies read-only: auto-lang detached `68a8f25d8` (1440 delivery), auto-parser `c72274c`, auto-web `f5ea253`, auto-down `c4c9e89`; tool `/home/zpm/.codex/worktrees/ui-289/auto-lang/target/debug/examples/m4-project-check` (offline build 45.89s), frontend `/home/zpm/autostack/plan-artifacts/ui-plan-289/frontend` identity `265a267636d6e39b32530e4b8870ba56e8d0f60aa6ad5497ee6cd58572185107` (IDENTITY sha256 `5d994988…`, MANIFEST `6b4b242f…`, units.bin `9de68224…`); Cargo.lock updated for `blake3` plus pinned a2r-std manifest (`chrono` removed). T-01..T-04, AC-01..03: real `m4-project-check` + real `auto-lsp` process 10/10 passed (plan command `M4_AACE_LSP=1 M4PC_TOOL=… M4PC_FRONTEND=… M4PC_IDENTITY=… M4PC_CONFIG=rules-v1 cargo test --offline --locked -j 4 -p auto-lsp --test m4_aace_diagnostics` = 9.03s; per-case with `--test-threads=4 --nocapture`: unsaved dependency+repair 8.72s/8.82s, same-version reopen+epoch 8.53s, UTF-16 CRLF/emoji 4.21s, EOF 1.92s, injected failures 4.13s, close/shutdown cancel+cleanup 0.20s, timeout 5.01s, invalid config 0.32s, pure unloc/late 0.00s; all <10s), unit `m4_project::tests` 11/11 passed 0.51s; V-01 `bind.unresolved` on `util.at` `nosuch`, `source=aace`, disk unchanged, private snap roots empty, no orphan processes. V-04 default selection disabled: `cargo test --offline --locked -j 4 -p auto-lsp` (env unset) = lib 23/25 with two pre-existing Windows-path assumptions (`diagnostics::tests`), integration_test 4/4, lsp_protocol_test 4/4, lsp_cli_roundtrip_971 1/2 (`p971_lsp_cli_real_binary_roundtrip` default `ace.host/unavailable`, Windows-host-only), lsp_ace_diagnostics_971 0 tests (`cfg(windows)`), m4_aace_diagnostics 10/10 skip-guarded in 5.01s; no fallback from invalid explicit config; SD-01 prepared in `docs/specs/runtime/aace-lsp-diagnostics.md` + `docs/specs/README.md`. Pending: T-05 independent review, T-06 merge/roadmap/archive/cleanup; Windows/Aunix/IDE and post-1432 event samples remain M8.5-C/M4 freeze follow-ups. next: review.
2026-12-24 · stage: review · PLAN-289 r1 · review_scope: final · outcome: pass（AC-04 PASS；AC-01..AC-03 复核通过，AC-05 待 merge） · worktree `/home/zpm/.codex/worktrees/ui-289/auto-ui` (`plan-289-dev`) base `494d9777`, reviewed_commit `07206412`, work receipt `9ce2e0af`; Review: `docs/reviews/plan-289.md`。独立 reviewer 子代理（独立会话，非第二人工/Spark 审阅）复跑：`m4_project::tests` 11/11（0.51s）、真实 `m4_aace_diagnostics` 10/10（9.26s，逐例 <10s）、默认 env-unset 全套仅既有 Windows 路径/ACE 宿主失败；SD-01 与行为一致，无新增警告、静默回退、孤儿进程或私有快照残留。合并期注意 5s 预算在共享重载下会超时报告（首跑两例超时、独跑复绿），并复跑冻结 §6 集合。Pending: T-06 merge 冻结测试、SD-01/README 落位、路线/auto-lang §4A 回填、归档与清理。next: merge（T-06）。
2026-12-24 · stage: work · PLAN-289 r1 repair r1 · outcome: execution_done · worktree `/home/zpm/.codex/worktrees/ui-289/auto-ui` (`plan-289-dev`) implementation repair commit `b59daa2b` on top of reviewed `07206412`; merge gate first run under sibling `lang-1443/1444` load reproduced the reviewer note: 3 real cases hit the 5s `m4.tool/timeout` (7/10 passed) while the timeout itself reported and published/cleared nothing. Repair: default check budget 15s (`AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS` optional 1..=30000ms; e.g. 500ms negative test), SD-01 updated, and snapshot sequence reserved before capture to avoid concurrent-handler stale-seq overwrite. Re-verified with fresh prepared frontend `/home/zpm/autostack/plan-artifacts/ui-plan-289/merge-frontend` identity `265a267636d6e39b32530e4b8870ba56e8d0f60aa6ad5497ee6cd58572185107`: unit `m4_project::tests` 11/11 (0.51s); real `m4_aace_diagnostics` with default 15s 10/10 (8.93s; timeout negative case 0.51s using 500ms override, unsaved+repair 8.61s, reopen 8.46s, UTF-16 4.28s, EOF 1.91s, injected 4.24s, close/shutdown 0.20s, invalid config 0.31s), no orphan or snapshot residue. Prior final review bound to `07206412` is superseded for changed code/spec; next: focused re-review of `b59daa2b`, then T-06 merge gate on frozen revision.
2026-12-24 · stage: review · PLAN-289 r1 · review_scope: final（Round 2 focused re-review） · outcome: pass（AC-04 PASS；既有代码面 AC-01..AC-03 复核通过，AC-05 待 merge） · worktree `/home/zpm/.codex/worktrees/ui-289/auto-ui` (`plan-289-dev`) base `494d9777`, reviewed_commit `b59daa2bd37d64f615492969863636bf66f384a8` (prior `07206412`, 直接后继), work receipt `fa2e1b8e`; Review: `docs/reviews/plan-289.md`。独立 reviewer 子代理复核 repair 差异（4 files +59/−12）：默认 15s 检查预算 + 可选 `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS` 1..=30000ms（负例 500ms）、SD-01 更新、快照序号先于捕获防并发旧快照覆盖。复跑：`m4_project::tests` 11/11（0.51s）、真实 `m4_aace_diagnostics` 10/10（9.03s，timeout 0.515s、unsaved 8.718s、reopen 8.548s、其余 <4.3s；使用 merge-frontend 同身份 `265a2676…`、默认超时），非法 `TIMEOUT_MS=0/30001` 实测报告 `m4.config/invalid-timeout`、30000 接受；无孤儿进程、私有快照残留或新增告警，SD-01 与行为一致。非阻塞备注：超时日志 `{:.0}s` 对亚秒值显示 0s；Plan §5 仍写“现有 5 秒超时”待合并收尾对齐措辞。Pending: T-06 merge 冻结 `b59daa2b` §6 集合、SD-01/README 落位、路线/auto-lang §4A 回填、归档与清理。next: merge（T-06）。

2026-12-24 · stage: merge · PLAN-289 r1 · outcome: archived（AC-05 PASS） · 冻结实现 `b59daa2b`，Round 2 复审 `e235efc3`/回执 `30c9369d`（Round 1 `6ee08ac2` on `07206412`），冻结修复回执 `fa2e1b8e`；`auto-ui/master` 由 `494d9777` 快进合入至 `e3cf2777`（FF-only），SD-01/README、`docs/reports/plan-289.md`、`docs/reviews/plan-289.md`、`docs/plans/README.md` 与 UI 路线 §9 已落位。冻结 `b59daa2b` §6 合并门：unit `m4_project::tests` 11/11（0.51s），真实工具+LSP 进程 `m4_aace_diagnostics` 10/10（8.93s；新制备 `merge-frontend` 身份仍 `265a2676…85107`，timeout 负例 500ms 预算 0.51s，各例 <10s），默认选择关闭全套（`--no-fail-fast`）仅保留既有 Windows 路径断言（lib 23/25）与 Linux 上 Windows-only ACE 宿主 `lsp_cli_roundtrip_971` 失败（1/2，`lsp_ace_diagnostics_971` 0 tests）；无孤儿进程或私有快照残留。语言仓 `docs/design/strategy/v06-m4-delivery-roadmap.md` §4A/入口与 `docs/roadmap-v0.6.md` 已回填采用提交、Spark Linux ARM64 适用范围和未验项（commit `164128296d`），保留联合冻结独立签收。清理：`/home/zpm/.codex/worktrees/ui-289` 全部专树、`plan-289-dev` 分支、`/home/zpm/autostack/plan-artifacts/ui-plan-289`（39 files / 13,646,181 bytes）及临时目录已删除，留存项已折叠进本案归档/报告/复审/规范（`PLAN-289` retention entry 已登记）；Windows/Aunix/IDE、1432 后事件样本仍待 M8.5-C/M4 冻结后续，不代签。next: none（已归档交付）。

## 10. 待澄清事项

无开工阻塞。UI-289 负责人在 T-01 核定启动配置与取消机制。若协议无法表达某个工程，记录拒绝原因及最小输入交语言仓，保留已支持范围的验证。
