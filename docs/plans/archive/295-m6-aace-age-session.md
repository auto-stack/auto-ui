---
plan_id: PLAN-295
status: archived
feature_name: "M6 B6 · AGE 采用已发布 ABC 与实例执行许可"
author: [Codex]
created_at: 2026-12-26
updated_at: 2026-12-26
plan_revision: 1
priority: P0
depends_on: [PLAN-290, auto-lang/PLAN-1470, auto-lang/PLAN-1475, auto-lang/PLAN-1476, auto-lang/PLAN-1478]
supersedes_spec_components: [docs/specs/runtime/age-checked-events.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/age]
current_step: 6
total_steps: 6
---

# PLAN-295 · M6 B6 · AGE 采用已发布 ABC 与实例执行许可

## 0. 变更摘要

把 `AgeSession` 的显式 AACE 路径接到真实持有会话和已发布 ABC。在 UI 宿主中验证来源一致、实例隔离、授权派发、坏编辑保旧、换代与终止。

## 1. 目标

证明事件实际执行的是本次检查对应且获准的 Auto 程序。通过改变处理器行为的合法新版本，观察状态差异与旧票失效。

## 2. 架构方案

[1475](../../../auto-lang/docs/plans/1475-m6-aace-session-handles.md) 提供工程持有，[1478](../../../auto-lang/docs/plans/1478-m6-aace-ct-authority.md) 管执行许可，[1476](../../../auto-lang/docs/plans/1476-m6-aace-inprocess-host.md) 核发布载荷并在进程内执行。UI 管输入快照、组件路由、调度与实例切换。检查、发布和执行各自需要独立证据。

## 3. 技术栈

Spark Linux ARM64，Rust、`age-ace-session`、`M5PS/1`、`M4CE/1`、受检 ABC 与中立值。复用语言仓服务，不在 UI 重建 AV 私有布局。

## 4. 需求分析与背景调查

[UI 设计与排期](../design/autoui/m3-linux-runtime-and-delivery.md#m6-ui) · [UI 规范](../specs/README.md) · [测试选择](../specs/build/ui-test-selection.md) · [M6 第二批](../../../auto-lang/docs/design/strategy/v06-m6-delivery-roadmap.md#services) · [服务清单](../../../auto-lang/docs/guides/m6-service-inventory.md)

基线为 Spark `auto-ui/master@054fe4b4`、`auto-lang/master@0035dc0620`。当前只做规划。前置案按交付提交、锁和实际导出 API 复核。仅显式启用 AACE，保持默认 RACE。Windows、Aunix、产品默认切换和真实 IDE 联验归 M8.5。

- [UI-290](../reports/plan-290.md) 与 [现行规范](../specs/runtime/age-checked-events.md) 已验 Counter 带参发送前置检查，原执行器仍可本地编译。`crates/age-ace-session/src/age_session_core.rs` 的 `AgeSession::open_checked`、`CheckedEventSource` 和 `checked_events.rs` 的 `M4CheckedEvents` 是接入点。现有响应检查只要求 `snapshot` 非空，须按同一请求重算来源。
- [1462](../../../auto-lang/docs/reports/plan-1462.md) 的 Panel 是语言仓三槽样本，和 UI-290 的 Counter 两槽预期分列。按 [事件指南](../../../auto-lang/docs/guides/m4-checked-events.md) 核具体 profile 和发布支持集。

## 5. 详细设计

1. 在 `age-ace-session` 增加显式会话入口与适配器，保留 `open` 和原单次 `open_checked`。只将中立数据和调用接口送入独立会话核心。固定编译器、包、检查器、配置与实现。按 `rules-age-component-v1` 或 `rules-age-package-v1` 实测适用输入，禁止跨包替代。
2. 持有完整模块清单，按各协议分别复算文件名、版本、打开代、字节、摘要和响应身份，映射到同一份源码。核组件、实例、请求、正文代、发布 owner 与 ABC 身份。不得直接比较不同协议的摘要。无发布载荷、部分回显或合法但属于别次请求的载荷均拒绝。
3. 在候选中按 1476 装载并初始化。检查成功不签发执行许可。入队前核消息、类型、参数个数、接收方及票据，出队时复核当前许可、实例与代次。受支持的无参发送也要核票，明确未支持的消息。派发经 1476，记录真实 ABC、入口与调用次数，禁止本地重编替代。
4. 新代验证和初始化成功才切换。坏版可发布诊断，旧实例仅在原许可仍有效时继续处理。撤权后拒绝积压事件，跨代迟到不得提交。关闭先停收再回收调用、实例、持有和连接。向语言仓交实际采用证据。

合入更新 UI 设计的 M6 B6 表与计划簿中 UI-295 的采用状态，交语言仓维护 SVC-14。保留其他未验宿主的独立状态。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | docs/specs/runtime/age-checked-events.md | 受检发送与本地执行 → 增加同源 ABC、许可与实例原子换代 | 分开调度、检查和真实执行 | AC-01～04 |

## 6. 测试设计

待执行。按 [会话指南](../../../auto-lang/docs/guides/m5-project-session.md) 从配套语言树制备工具及包，记录提交、配置、原文字节与预期身份。下列 `M6_AACE_UI=1` 及 `m6_aace_age_session` 是本案拟增的测试开关与集成目标。缺件、未启用、零选择或跳过不计通过。命令在 UI 专树运行，先按实际触面同步依赖并核锁差异。

预设 `M5PS_TOOL` 及匹配样本的组件或包前端，`M4CE_TOOL`、`M4CE_GEN1_DIR`（绝对目录）、`M4CE_IDENTITY`（文件）。`LANG_TREE` 为同组语言仓。由测试宿主按 1478 申请、撤销许可，不能从测试开关直接生成许可。

```bash
set -e
P="$HOME/autostack/plan-artifacts/plan-295/auto-ui"
mkdir -p "$P/tmp"
export RUSTC_WRAPPER="" TMPDIR="$P/tmp"
export M4CE_AGE_SAMPLE="$LANG_TREE/tests/aac-syntax/examples/m4-checked-events/samples/age-counter/main.at"
AUTO_UI_M4_AACE=1 cargo test --offline --locked -j 4 -p age-ace-session --test m4_aace_checked_events
M6_AACE_UI=1 cargo test --offline --locked -j 4 -p age-ace-session --test m6_aace_age_session
cargo test --offline --locked -j 4 -p age-ace-session --test legacy_ui_events_and_lifecycle_1297 --test s3 --test legacy_ui_reload_and_diagnostics_1297
cargo test --offline --locked -j 4 -p age-ace-session
```

- V-01 / AC-01　复验原 Counter `(7,7) → (12,5)`。新入口用真实 Panel 或经两侧确认的等价受检样本，同一程序两实例，Panel A 从零经 `Add(7)` 和 `Add(5)` 到 `[7,0,7]`、`[12,0,5]`，B 仍零。比对发布和实际加载的 ABC 摘要，核 A 两次、B 零次派发。每事件新增执行进程和旧本地编译次数均为零。
- V-02 / AC-02　同长度换字节、错版本/摘要、错实例、无 ABC、有效旧载荷混入、错误消息/个数/类型、持有无许可及撤权。核拒绝位置。入队前拒绝为零入队，在途拒绝为零新增执行或提交，逐项观察状态。
- V-03 / AC-03　坏编辑保旧，修复版只改变处理器可见行为，先冻结独立预期再执行。核原票、排队后撤权、断线重连、重用同名实例和关闭迟到。末次释放一次，调用、实例和持有归零。
- V-04 / AC-04　重放原单次路径、无工具默认打开、既有生命周期、重载和包测试。保留各自工具门与实际选择数，核依赖边界和可从干净目录复建的交接说明。

## 7. 验收标准

- AC-01 · work　实际运行经核准的发布载荷，状态与路由实测可见。
- AC-02 · work　错源、持有无许可或撤权不能产生新派发和错误提交。
- AC-03 · work　坏版保旧、修复换代、旧票失效、进程与资源终态可查。
- AC-04 · review / merge　原路径兼容，SD-01 与真实采用提交可供语言仓复验。

## 8. 执行步骤

确认后从本仓已验 `master` 建 `$HOME/autostack/.wt/ui-295/auto-ui`（`plan-295-dev`）。同组 `auto-lang` 及所需 `auto-down`、`auto-web`、`auto-parser` 按版本只读，无链接。登记 `$HOME/autostack/plan-artifacts/plan-295/auto-ui`，只在该目录保存临时材料。计划簿记留 UI 主检出。共享锁按 [B6 顺序](README.md#m6-ui) 单写。

- [x] T-01 work · 核三项接口与同一输入双协议资格，冻结两类样本、V-01～04 / AC-01～04。
- [x] T-02 work · 接显式适配、持有与 ABC 来源核验，V-01/02 / AC-01/02。
- [x] T-03 work · 实现真实派发、实例隔离和授权复核，V-01/02 / AC-01/02。
- [x] T-04 work · 补换代、迟到、释放、原路径及重开验证，V-03/04 / AC-03/04。
- [x] T-05 review · 同树独立追踪载荷至执行，排查本地替代、旧票、漏测和警告，复验全部 AC。
- [x] T-06 merge · 冻结复验，合回、沉淀 SD-01 及报告，交 C2/C3，归档清理。

## 9. 复审记录

- `stage: new` · `PLAN-295 r1` · `outcome: pass`（已备草案）。
- `stage: review` · 冻结提交 `f72ba22f`（`auto-lang@1675ec11f6`）· `outcome: pass`（`049e7822`，[plan-295.md](../reviews/plan-295.md)）：一次通过，0 阻断项；独立重放 `m6_aace_age_session` 8/8（全用例 `--exact` `3.10s`～`6.34s <= 10.000s`）、`m4_aace_checked_events` 10/10、默认全包 79/79、`rustfmt` 零 diff、0 新增警告、`ZERO_LINGERING_PROCS`。
- `stage: merge` · 沉淀 SD-01、[报告](../reports/plan-295.md)、设计/计划簿同步、归档与快进合回 `auto-ui/master` 并清理专树。

## 10. 待澄清事项

AGE 负责人在 T-01 与 1476 核实可发布 ABC 的真实样本。若某配置仅有检查能力，保持该项待验并交生产方，禁止以旧执行器通过代签。
