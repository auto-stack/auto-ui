---
plan_id: PLAN-292
status: drafting
feature_name: "M5 · LSP 组件事件诊断常驻回归"
author: [Codex]
created_at: 2026-12-25
updated_at: 2026-12-25
plan_revision: 1
priority: P1
depends_on: [PLAN-289, auto-lang/PLAN-1454]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui/lsp]
current_step: 0
total_steps: 6
---

# PLAN-292 · M5 · LSP 组件事件诊断常驻回归

## 0. 变更摘要

**P1 · M5 第三批 · drafting 0/6 · 可立即启动 T-01。** 将 1454 r3 的真实 LSP 组件事件探针纳入版本库。语言仓已完成主线合流，本案以已签收的 C4 为对照，按当前已验主线复建单次工程检查。

## 1. 目标

在未经保存的组件编辑中证明两个错误实参都指向作者原文，修复能清空，错误配置无法发布或误清空。让 1462 负责人从干净环境复建并定位差异。

## 2. 架构方案

保留 `M4PC/1` 单次请求和 UI-289 后端。通过 stdio 启动真实 `auto-lsp`，由其调用真实 `m4-project-check`。测试端独立根据编辑文本推导 URI、版本及 UTF-16 范围，观察 `publishDiagnostics`。不从诊断消息反推坐标。

## 3. 技术栈

Spark Linux ARM64、Rust 集成测试、LSP、Auto 生成式前端。产品默认 RACE。Windows、Aunix、IDE 实机和产品双轨交 M8.5。

## 4. 需求分析与背景调查

[设计与路线 §9](../design/autoui/m3-linux-runtime-and-delivery.md#m5-lsp) · [计划簿与规约](README.md#m5-ui) · [规范入口](../specs/README.md) · [诊断契约](../specs/runtime/aace-lsp-diagnostics.md) · [UI-289](archive/289-m4-aace-lsp-project-diagnostics.md) · [1454 C4](../../../auto-lang/docs/reports/plan-1454.md)

`auto-ui/master@313ec2cb` 的 `crates/auto-lsp/tests/m4_aace_diagnostics.rs` 有 `prepared_or_skip`、`real_command`、`position_oracle` 和快照清理断言。UI-289 十例主要验 `rules-v1`。C4 的组件探针 7/7 使用计划临时材料，未进入这套常规回归。本案依据 C4 记录和生产方样本重新实现，不能依赖已清理的脚本。

C4 的 UI 参考点 `5edaca1e`，UI 构建同级依赖 `auto-lang@86254dedd7`、`auto-parser@c72274ca`、`auto-web@f5ea253`、`auto-down@c4c9e89`，语言生产工具来自另一只读树 `auto-lang@a62544e3e8`。T-01 复核当前 UI 与依赖锁差额。用独立真实同级检出重建，禁止借用 1455 的工作树、工具、缓存和可写目录。

## 5. 详细设计

1. 新增 `crates/auto-lsp/tests/m5_aace_component_diagnostics.rs` 及自有夹具。按需要从现有测试等价提取进程辅助到 `tests/support/`，保留原十例选择、断言、预算和显式启用语义。不得修改生产后端、UI 发射、AGE 或跨仓协议。
2. 用 C4 的 `tests/aac-syntax/examples/m4-project-check.rs` 中 `COMP_SELECTDAY_GOOD`、`COMP_SELECTDAY_BAD` 的锁定语法。`SelectDay(str, int)` 从 `(.s, .d)` 换为 `(.d, .s)` 再修复。1450 的完整 `component-selectday` 另由原入口覆盖，保留锁定语法子集限制。
3. 分进程分目录准备普通和组件配置，验真实生产方身份。按 `initialize → didOpen → didChange → didChange → didClose → shutdown` 核每一步，保留原始磁盘内容。配置失败需核真实生产者拒绝及接收端未发布，禁止把进程超时或一次空集当成功。
4. [1455](../../../auto-lang/docs/plans/archive/1455-m4-aace-mainline-integration.md) 已于 `67eb8bdc2d` 生效，保留 C4 的冻结记录。[1458](../../../auto-lang/docs/reports/plan-1458.md) 已合回 `8267d6e1f1`，保留 `M4PC/1` 单次协议。UI-292 可与 [1462](../../../auto-lang/docs/plans/1462-m5-aace-host-session-integration.md) 并行独立复审并合回 UI 的 `master`。1462 负责 `M5PS/1` 持有会话及三类宿主验证。
5. 按实际合流点与当前已验主线重建工具，和 C4 分列记录 UI 构建依赖、工具来源、生成包及受影响项的重放结果。交 1462 在采用时按实际差额复验。若合流回退，保留 C4 证据并暂停新基面采用。将命令、提交、范围及恢复方法交接至计划簿和路线 §9。

### 规范增量

无 SD 项。固化既有 C4 和 UI-289 行为的验证，不增加生产配置或语义。若需要产品变更，记录最小反例并交维护方，不能在测试中补造结果。

## 6. 测试设计

以下均待执行。分别在独立语言树和 UI 树执行。`P` 指本案登记目录，`M4PC_TOOL` 指向本案构建的绝对路径。两次 prepare 分别保存输出身份。每个 UI 命令使用独立配置，`M4PC_IDENTITY` 为对应的外部身份值。

```bash
cargo build --offline --locked -p ace-aac-syntax-conformance --example m4-project-check
"$M4PC_TOOL" prepare --out "$P/ordinary" --config rules-v1
"$M4PC_TOOL" prepare --out "$P/component" --config rules-age-component-v1
M4_AACE_LSP=1 M4PC_CONFIG=rules-v1 M4PC_FRONTEND="$P/ordinary" M4PC_IDENTITY="$ORDINARY_ID" M4PC_TOOL="$M4PC_TOOL" cargo test --offline --locked -p auto-lsp --test m4_aace_diagnostics
M4_AACE_LSP=1 M4PC_CONFIG=rules-age-component-v1 M4PC_FRONTEND="$P/component" M4PC_IDENTITY="$COMPONENT_ID" M4PC_TOOL="$M4PC_TOOL" cargo test --offline --locked -p auto-lsp --test m5_aace_component_diagnostics
```

| 用例 | 输入与独立判据 | 验收 |
|---|---|---|
| V-01 | 复建两个前端，身份与配置分别核准，原十例通过。显式启用后撤工具须真失败。未启用、未执行、排除各自登记 | AC-01 |
| V-02 | 真实 LSP 正确打开时空，未保存编辑错序后仅两条对应实参诊断，`source=aace`。按原样本零基 UTF-16 范围 `(3,42)–(3,44)` 与 `(3,46)–(3,48)` 分别切回 `.d`、`.s`，URI 与新版本相符。修复后新版本清空，磁盘未变 | AC-02 |
| V-03 | 错配包、未知配置和错身份分开验证。生产方前两种直验 `config-mismatch`、`config-unknown`、退出 2、零物化。真实 LSP 核先前可见错误未被失败清空、无静默回退，关服后快照清理 | AC-03 |
| V-04 | 干净环境撤显式配置和工具，运行 `cargo test --offline --locked -p auto-lsp --lib` 及 `cargo test --offline --locked -p auto-lsp --test integration_test --test lsp_protocol_test`，核默认诊断、声明及测试发现。新目录第二次复建，重放 V-02、03 | AC-03 |

## 7. 验收标准

- AC-01 · work · 普通与组件两套配置分开实跑，三方身份、启用条件和拒绝结果可查。
- AC-02 · work · 实际收到正确版本的两条原文诊断与修复清空，无改盘、无迟到覆盖。
- AC-03 · work · 错配置失败可定位，保旧、清理和默认 RACE 不退化。
- AC-04 · review · 独立重放错误实参、修复、错配置与无工具默认路径，审首败和跳过，不以历史数字代签。
- AC-05 · merge · 冻结提交通过受影响测试，UI 主线可复建，交 1462 复验条件及未覆盖范围。

## 8. 执行步骤

Spark 主检出只记账。实施从含本案的 `auto-ui/master` 明确建 `plan-292-dev` 专树 `~/.codex/worktrees/ui-292/auto-ui`。登记 `P=~/autostack/plan-artifacts/plan-292/auto-ui`，禁止链接。按任务号在跟踪器与 §9 记录提交、命令、准备与运行耗时、执行和排除、首败与复验。

- [ ] T-01 · work · 核 §4 冻结输入、UI 构建依赖与锁，独立准备两包及原十例。V-01，AC-01。
- [ ] T-02 · work · 接 T-01，新增组件专测，真实进程推送未保存错序和修复。V-02，AC-02。
- [ ] T-03 · work · 接 T-02，补拒绝、保旧、关服清理与默认对照。V-03、04，AC-03。
- [ ] T-04 · work · 接 T-03，按 §5 核 1455 状态，换干净目录重放并交复建说明。V-01～04，AC-01～03。
- [ ] T-05 · review · 接 T-04，独立复审，新增 `docs/reviews/plan-292.md`。AC-04。
- [ ] T-06 · merge · 接 T-05 通过，在冻结提交核完整受影响并集，合回 UI 主线。新增 `docs/reports/plan-292.md`，回填路线与计划簿，归档并按守卫清理。AC-05。

## 9. 复审记录

2026-12-25 · stage: new · PLAN-292 r1 · outcome: pass · next: work / T-01。用户批准 M5 第三批四案，以 UI `313ec2cb` 的 §9、语言仓 `73837dd000` 的 1454 r3 报告 §1～4 和本轮常驻回归范围立案。仅规划，未执行测试。

**2026-12-25 · 排期复核。** UI-289～291 均已归档。1455 已生效，1458 已交付。UI-292 尚未开工，下一步为 T-01。1462 可先接会话，待本案交付再补单次 LSP 对照。

## 10. 待澄清事项

无开工阻塞。若 C4 与最新 UI 构建依赖不兼容，由 LSP 维护方记录最小差异，先按原冻结组合定位，再在当前候选验证。不得调宽预算代签。
