---
plan_id: PLAN-296
status: archived
feature_name: "M6 B6 · 组件受检实参、跨代生成与保旧"
author: [Codex]
created_at: 2026-12-26
updated_at: 2026-12-26
plan_revision: 1
priority: P0
depends_on: [PLAN-291, auto-lang/PLAN-1470, auto-lang/PLAN-1475, auto-lang/PLAN-1478]
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler]
current_step: 6
total_steps: 6
---

# PLAN-296 · M6 B6 · 组件受检实参、跨代生成与保旧

## 0. 变更摘要

让组件生成从显式持有的工程版本获取受检事件实参。生成候选必须与同一作者原文、前端和请求代关联，检查、生成或验证失败均保留上一版可运行产物。

## 1. 目标

连续三代运行真实组件生成流程。第一版能编译并执行，坏版定位两个错序实参且不覆盖良品，修复版执行得出新的独立预期。默认生成结果逐字节不变。

## 2. 架构方案

[1475](../../../auto-lang/docs/plans/1475-m6-aace-session-handles.md) 固定工程快照。`M4CE/1` 交受检事件，`RustGenerator` 按作者区间发射。工具宿主持有候选、产物和 [1478](../../../auto-lang/docs/plans/1478-m6-aace-ct-authority.md) 执行许可。组件执行验证走生成的 Rust，AGE 的 ABC 执行由 UI-295 单验。

## 3. 技术栈

Spark Linux ARM64，Rust、`auto-ui-tools`、`auto-ui-compiler`、`M5PS/1` 和 `M4CE/1`，无头运行环境。真实窗口和显示后端行为不计入本次结果。

## 4. 需求分析与背景调查

[UI 设计与排期](../design/autoui/m3-linux-runtime-and-delivery.md#m6-ui) · [UI 规范](../specs/README.md) · [测试选择](../specs/build/ui-test-selection.md) · [M6 第二批](../../../auto-lang/docs/design/strategy/v06-m6-delivery-roadmap.md#services) · [服务清单](../../../auto-lang/docs/guides/m6-service-inventory.md)

基线为 Spark `auto-ui/master@054fe4b4`、`auto-lang/master@0035dc0620`。当前只做规划。前置案按交付提交、锁和实际导出 API 复核。仅显式启用 AACE，保持默认 RACE。Windows、Aunix、产品默认切换和真实 IDE 联验归 M8.5。

- [UI-291](../reports/plan-291.md) 以 `widget Calendar` 检查七个发送并真实编译。`crates/auto-ui-tools/src/m4_checked_events.rs` 按组件和原文查缓存，命中返回早于期望身份校验。`crates/auto-ui-compiler/src/ui_gen/checked_events.rs` 负责绑定和发射，保持 [原规范](../specs/runtime/native-codegen-semantics.md) 的职责划分。
- [1462](../../../auto-lang/docs/reports/plan-1462.md) 的 Panel 与 Calendar 来源不同，绑定 `SelectDay` 不足以证明生成组件执行了该消息。按 [事件指南](../../../auto-lang/docs/guides/m4-checked-events.md) 在两侧供应同一份原文，记录各自实际支持集。

## 5. 详细设计

1. 工具层显式选择会话，按 `rules-age-component-v1` 核身份。用同一文件清单、版本、打开代和作者字节送工程检查与事件生产方，分别核协议自身快照和请求。先用真实 `widget` 证明共用输入可用。禁止用另写的 `node` 结果冒充该组件。编译器不启动工具。
2. 生成开始时持有快照，核组件、实现、连接、会话、请求、前端、包、正文代、文件及结果代。先校验再读缓存，命中也须复核当前身份。每一发送与实参均按半开字节区间唯一绑定，拒绝漏项、重叠、错序或不可表示的事实，禁止字符串回退。
3. 在隔离输出区生成。检查产生的诊断可发布，失败结果不得变为可执行候选。验证宿主执行前核 1478 的当前许可，执行后重验请求与许可再发布。原子替换整套已验输出，失败或迟到不覆盖已有文件。纯生成与运行的权限分开，不让编译器自行执行用户代码。
4. 旧良品可独立重开，在许可仍有效时复跑。只读持有不能获得执行权。关闭、替换或异常退出均撤销旧任务的提交资格、清理自有临时输出并释放持有。原单次和默认入口仍可独立使用。

合入更新 UI 设计的 M6 B6 表与计划簿中 UI-296 的采用状态，交语言仓维护 SVC-14。保留其他未验宿主的独立状态。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | docs/specs/runtime/native-codegen-semantics.md | 同次受检实参 → 增加跨代来源、缓存复核、受权执行与原子发布 | 失败时保留可运行版本 | AC-01～04 |

## 6. 测试设计

待执行。按 [会话指南](../../../auto-lang/docs/guides/m5-project-session.md) 从配套语言树制备工具及包，记录提交、配置、原文字节与预期身份。下列 `M6_AACE_UI=1` 及 `m6_aace_component_session` 是本案拟增的测试开关与集成目标。缺件、未启用、零选择或跳过不计通过。命令在 UI 专树运行，先按实际触面同步依赖并核锁差异。

预设 `M5PS_TOOL`、`M5PS_COMPONENT_FRONTEND`、`M4CE_TOOL`、`M4CE_GEN1` 和 `M4CE_IDENTITY` 文件。按 UI-291 离线准备无头支撑目录，在材料目录显式指定生成项目、输出与构建目录。真实运行由验证宿主独立获准。

```bash
set -e
P="$HOME/autostack/plan-artifacts/plan-296/auto-ui"
mkdir -p "$P/tmp"
export RUSTC_WRAPPER="" TMPDIR="$P/tmp"
bash scripts/m4_prepare_event_harness.sh "$P/harness"
export M4_EVENTS_HARNESS="$P/harness"
M4_AACE_EVENTS=1 cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test m4_aace_component_event_arguments
M6_AACE_UI=1 cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test m6_aace_component_session
cargo test --offline --locked -j 4 -p auto-ui-compiler --lib
```

- V-01 / AC-01　保留 Calendar 原七发送。取两侧可接受的真实组件，记录原文字节和预期区间，首版 `SelectDay(str, int)` 编译并实际触发。核顺序、值、分支与求值一次，记录运行输出。原样本与新样本分别报告。
- V-02 / AC-02　只换两个实参，独立从坏版原文定位两个错误与诊断阶段。比对旧产物清单和逐文件摘要，重启后复跑旧版。修复并改变可见参数，核新结果与过期候选拒绝。另注入生成、编译及运行失败，均保旧。
- V-03 / AC-03　同字节异代、同名异包、换身份、错请求、缓存预热后撤权、跨文件区间、失联和取消后迟到。核无越权执行、无半成品发布、授权恢复可重试，最后持有与自有候选归零。
- V-04 / AC-04　同源默认生成与旧基线逐字节对照，无会话和事件工具调用。重放单次入口与编译器相关单测，分列无头运行与未验的真实渲染、视图循环和闭包槽限制。

## 7. 验收标准

- AC-01 · work　工程与事件来源一致，真实生成、编译和运行，实参按作者区间与值核对。
- AC-02 · work　坏版诊断准确，故障不覆盖旧良品，修复改变实际运行结果。
- AC-03 · work　缓存不能绕开校验，迟到不能发布，撤权不能启动执行，资源归零。
- AC-04 · review / merge　默认与单次兼容，SD-01、证据、适用边界和版本交接完整。

## 8. 执行步骤

确认后从本仓已验 `master` 建 `$HOME/autostack/.wt/ui-296/auto-ui`（`plan-296-dev`）。同组 `auto-lang` 及所需 `auto-down`、`auto-web`、`auto-parser` 按版本只读，无链接。登记 `$HOME/autostack/plan-artifacts/plan-296/auto-ui`，只在该目录保存临时材料。计划簿记留 UI 主检出。共享锁按 [B6 顺序](README.md#m6-ui) 单写。

- [x] T-01 work · 核同源组件与两协议适用性，冻结原文、旧产物与 V-01～04 / AC-01～04。
- [x] T-02 work · 接持有、缓存重验和作者区间绑定，V-01/03 / AC-01/03。
- [x] T-03 work · 交候选输出、许可复核、实际运行与原子发布，V-01/02 / AC-01/02。
- [x] T-04 work · 补失败、迟到、重开、释放和默认对照，V-02～04 / AC-02～04。
- [x] T-05 review · 同树独立核双端原文、缓存、运行、回滚、遗漏和警告，复验全部 AC。
- [x] T-06 merge · 冻结复验，合回、沉淀 SD-01 和报告，交 C2/C3，归档清理。

## 9. 复审记录

- `stage: new` · `PLAN-296 r1` · `outcome: pass`（已备草案）。
- `stage: review`（R1）· 冻结提交 `5abf779e`（`auto-lang@692c796e74`）· `outcome: needs_fix`（`400d0a70`）：阻断项 `F-01`（`PermitVerifyTarget` 缺全轴校验）与 `F-02`（`close_session` 未撤权执行/发布资格）。
- `stage: review`（R2）· 冻结修复提交 `12ed7d32` · `outcome: pass`（`c759e82f`，[plan-296.md](../reviews/plan-296.md)）：`F-01`/`F-02` 与 `N-01`～`N-04` 全部闭环，`m6_aace_component_session` 8/8（全用例 `<= 8.68s`）、`m4_aace_component_event_arguments` 10/10、`auto-ui-compiler --lib` 1231/1231、`rustfmt` 零 diff、0 新增警告、`ZERO_LINGERING_PROCS`。
- `stage: merge` · 沉淀 SD-01、[报告](../reports/plan-296.md)、设计/计划簿同步、归档与快进合回 `auto-ui/master` 并清理专树。

## 10. 待澄清事项

工具负责人先核两端可共同消费的 widget 子集。若无同源样本，记录首个生产方拒绝并交语言仓补齐，该项保持阻断。
