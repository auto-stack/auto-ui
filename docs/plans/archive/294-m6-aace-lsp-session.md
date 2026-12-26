---
plan_id: PLAN-294
status: archived
feature_name: "M6 B6 · LSP 长驻工程会话与诊断持有"
author: [Codex]
created_at: 2026-12-26
updated_at: 2026-12-26
plan_revision: 1
priority: P0
depends_on: [PLAN-289, PLAN-292, auto-lang/PLAN-1470, auto-lang/PLAN-1475]
supersedes_spec_components: [docs/specs/runtime/aace-lsp-diagnostics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/lsp]
current_step: 6
total_steps: 6
---

# PLAN-294 · M6 B6 · LSP 长驻工程会话与诊断持有

## 0. 变更摘要

为真实 `auto-lsp` 增加显式的 `M5PS/1` 诊断后端。一个工作区连续编辑期间复用服务与会话，正确发布和清空诊断，失败、超时和迟到保留上次有效结果。

## 1. 目标

同一 stdio 进程、同一会话连续完成好→坏→修复。跨文件编辑和组件事件均与独立的单次检查预期一致。关闭、重开及取消后无旧发布、悬挂持有或残留进程。

## 2. 架构方案

`auto-lsp` 负责打开文档、请求排序与发布。通过 [1475](../../../auto-lang/docs/plans/1475-m6-aace-session-handles.md) 的中立客户端管理服务、持有和连接失效。沿用 [1470](../../../auto-lang/docs/reports/plan-1470.md) 的诊断与关联校验。无执行权，无用户程序副作用。

## 3. 技术栈

Spark Linux ARM64，Rust、Tokio、LSP stdio、`M4PC/1`、`M5PS/1`、`auto.service-diagnostic/1`。按工作区及前端配置管理资源。

## 4. 需求分析与背景调查

[UI 设计与排期](../design/autoui/m3-linux-runtime-and-delivery.md#m6-ui) · [UI 规范](../specs/README.md) · [测试选择](../specs/build/ui-test-selection.md) · [M6 第二批](../../../auto-lang/docs/design/strategy/v06-m6-delivery-roadmap.md#services) · [服务清单](../../../auto-lang/docs/guides/m6-service-inventory.md)

基线为 Spark `auto-ui/master@054fe4b4`、`auto-lang/master@0035dc0620`。当前只做规划。前置案按交付提交、锁和实际导出 API 复核。仅显式启用 AACE，保持默认 RACE。Windows、Aunix、产品默认切换和真实 IDE 联验归 M8.5。

- [UI-289 LSP](archive/289-m4-aace-lsp-project-diagnostics.md) 和 [UI-292](../reports/plan-292.md) 在 `crates/auto-lsp/src/{backend,m4_project}.rs` 上只验单次请求。现有四项 `AUTO_LSP_M4_PROJECT_CHECK_{TOOL,FRONTEND,IDENTITY,CONFIG}`、15 秒缺省期限、索引、补全和 [原契约](../specs/runtime/aace-lsp-diagnostics.md) 须保留。
- [1462](../../../auto-lang/docs/reports/plan-1462.md) 的语言仓适配器交同源对照。此案须从真实 LSP 通知核 URI、版本与 UTF-16 范围，不从错误消息推算坐标。

## 5. 详细设计

1. 新设显式会话配置 `AUTO_LSP_M5_PROJECT_SESSION_{TOOL,FRONTEND,IDENTITY,CONFIG}`。未选择时保持旧路径。两套同时给、缺项、身份不符或配置错误时报告配置问题，不启动错误工具、不静默回退。制备包分别绑定 `rules-v1` 与 `rules-age-component-v1`。
2. 新增 `crates/auto-lsp/src/m5_session.rs`，复用 1475。工作区、配置或前端切换时分离连接。后台处理请求，避免在持文档锁时等待子进程。发布前核连接代次、实现、会话、seq、请求、全量文档版本、打开代及快照，并以对应持有的原文换算位置。逐文件生成整批通知，只有获准的结果可清空。
3. 替换当前结果后释放旧持有。`didClose`、重开、取消、关服均撤销迟到请求的发布资格。区分服务可响应、已阻塞和失联，保留可读良品，重连后重检。按 1475 回收进程树，记录每次真实检查与终态。

合入更新 UI 设计的 M6 B6 表与计划簿中 UI-294 的采用状态，交语言仓维护 SVC-14。保留其他未验宿主的独立状态。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | docs/specs/runtime/aace-lsp-diagnostics.md | 显式单次检查 → 增加长驻会话选择、发布身份、取消和末次释放 | 连续编辑下拒绝陈旧诊断 | AC-01～04 |

## 6. 测试设计

待执行。按 [会话指南](../../../auto-lang/docs/guides/m5-project-session.md) 从配套语言树制备工具及包，记录提交、配置、原文字节与预期身份。下列 `M6_AACE_UI=1` 及 `m6_aace_lsp_session` 是本案拟增的测试开关与集成目标。缺件、未启用、零选择或跳过不计通过。命令在 UI 专树运行，先按实际触面同步依赖并核锁差异。

预设 `M5PS_TOOL`、`M5PS_FRONTEND`、`M5PS_COMPONENT_FRONTEND` 及独立记录的两包身份，单次对照用 `M4PC_TOOL` 与下列两套包目录和 64 位十六进制身份值。测试夹具在启动真实子进程时明确设置一套生产配置。默认回归清空两套选择变量。

```bash
set -e
P="$HOME/autostack/plan-artifacts/plan-294/auto-ui"
mkdir -p "$P/tmp"
export RUSTC_WRAPPER="" TMPDIR="$P/tmp"
M4_AACE_LSP=1 M4PC_CONFIG=rules-v1 M4PC_FRONTEND="$ORD_DIR" M4PC_IDENTITY="$ORD_ID" \
  cargo test --offline --locked -j 4 -p auto-lsp --test m4_aace_diagnostics
M4_AACE_LSP=1 M4PC_CONFIG=rules-age-component-v1 M4PC_FRONTEND="$COMP_DIR" M4PC_IDENTITY="$COMP_ID" \
  cargo test --offline --locked -j 4 -p auto-lsp --test m5_aace_component_diagnostics
M6_AACE_UI=1 cargo test --offline --locked -j 4 -p auto-lsp --test m6_aace_lsp_session
cargo test --offline --locked -j 4 -p auto-lsp --lib --test integration_test --test lsp_protocol_test
```

- V-01 / AC-01　普通双文件未保存编辑，核 `util.at` UTF-16 `(0,28)..(0,34)`、依赖变化、CRLF/emoji/EOF，逐文件对照。组件单会话三代，坏版 `SelectDay` 的 `.d` 与 `.s` 分别为 `(3,42)..(3,44)`、`(3,46)..(3,48)`，修复明确清空，磁盘不变。核稳定服务 PID、会话及递增请求代。
- V-02 / AC-02　安排旧代晚到、同名关闭重开、同版本换字节、错身份、跨工作区、取消及损坏响应。除合法关闭清理外，拒绝请求不发新诊断或空集，不执行用户程序。重开后同输入可恢复。
- V-03 / AC-03　30 轮连续编辑，注入超时、服务退出和关服，检查旧持有只读、末次释放、重连失效与临时文件清理。健康路径计数归零，失联路径核进程树退出，分别记录。
- V-04 / AC-04　重放原单次两套与无工具默认路径，补两套混设/缺件，分列既有 Windows 路径断言与 Linux 实际结果，核索引和补全没有启动会话。

## 7. 验收标准

- AC-01 · work　真实 stdio 连续编辑与单次对照一致，有服务复用证据。
- AC-02 · work　错代、错源和取消均保旧，恢复后正确清空，检查无执行权。
- AC-03 · work　健康与异常终态均可核查，关闭后无迟到发布与残留进程。
- AC-04 · review / merge　原入口兼容，SD-01、采用提交、输入和重放命令可核。

## 8. 执行步骤

确认后从本仓已验 `master` 建 `$HOME/autostack/.wt/ui-294/auto-ui`（`plan-294-dev`）。同组 `auto-lang` 及所需 `auto-down`、`auto-web`、`auto-parser` 按版本只读，无链接。登记 `$HOME/autostack/plan-artifacts/plan-294/auto-ui`，只在该目录保存临时材料。计划簿记留 UI 主检出。共享锁按 [B6 顺序](README.md#m6-ui) 单写。

- [x] T-01 work · 核 1475 提交与包身份，冻结普通和组件预期，V-01～04 / AC-01～04。
- [x] T-02 work · 新增显式选择和共享客户端，核默认路径与互斥，V-04 / AC-04。
- [x] T-03 work · 接工作区、持有和发布，跑连续编辑与错代，V-01/02 / AC-01/02。
- [x] T-04 work · 补取消、重连、关服与 30 轮终态，V-03 / AC-03。
- [x] T-05 review · 同树独立核真实进程、通知、默认行为、漏测和警告，复验全部 AC。
- [x] T-06 merge · 冻结复验，合回、沉淀 SD-01 和报告，交 C2/C3，归档清理。

## 9. 复审记录

- `stage: new` · `PLAN-294 r1` · `outcome: pass`（已备草案）。
- `stage: review`（R1）· 冻结提交 `30d410da`（`auto-lang@1675ec11f6`）· `outcome: needs_fix`（`88e6faf5`）：阻断项 `F-01`（异步线程每编辑重复哈希 6.26 MB `session-driver` 致 `v03` 超 10s）与 `F-02`（`v01_component` 串行 `M4PC` 对照超 10s）。
- `stage: review`（R2）· 冻结修复提交 `05733f34` · `outcome: pass`（`3e4d4e8f`，[plan-294.md](../reviews/plan-294.md)）：`F-01`/`F-02` 与非阻断项 #1 闭环，`m6_aace_lsp_session` 8/8 均 `<= 8.43s`，`rustfmt` 零 diff，0 新增警告，0 残留进程。
- `stage: merge` · 变基 `auto-ui/master@e4b0f97f`（`git range-diff` 4/4 精确 `=`：`b3eedafd`/`2d0b5c50`/`086609e8`/`262efc10`），冻结全量验证（`m4_aace_diagnostics` 10/10、`m5_aace_component_diagnostics` 7/7、`m6_aace_lsp_session` 8/8、默认 RACE 全绿），沉淀 SD-01、[报告](../reports/plan-294.md)、设计/计划簿同步、归档与快进合回 `auto-ui/master` 并清理专树。

## 10. 待澄清事项

拟用独立的一组会话配置，保留旧配置含义。LSP 负责人在 T-01 与 1475 实际接口核对配置名和超时映射。
