---
plan_id: PLAN-283
status: archived
feature_name: "M3.5 Spark A2R 控件属性与键盘事件"
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler, auto-ui/runtime]
current_step: 6
total_steps: 6
---

# PLAN-283 · M3.5 Spark A2R 控件属性与键盘事件

## 0. 变更摘要

优先解决 Explorer 和 Config 共用的原生控件生成问题。UI-282 已能发射两套工程，本案负责让合法属性和按键产生可用行为，保留未知输入的显式拒绝。可与语言仓 [PLAN-1413](../../../auto-lang/docs/plans/1413-m35-spark-a2r-app-backend-stdlib.md) 并行。

## 1. 目标

清除两款应用中由控件词表和事件分派引起的编译阻断。用可执行小工程验证值更新和输入行为，再用原样应用确认对应阻断消失。最终双应用编译验收归 [UI-285](285-m35-spark-a2r-api-and-app-builds.md)。

## 2. 架构方案

沿用 UI 方言 → Aura 节点 → Rust View builder → 原生消息和输入派发。控件专属语义在该控件分支实现。依据实际节点区分用户输入属性与上游合成字段，不能全局豁免同名属性。

## 3. 技术栈

Spark ARM64 Linux，Rust，auto-ui-dialect、auto-ui-compiler、auto-ui-runtime、auto-ui-tools，必要的 X11 输入走查。只修改 auto-ui。

## 4. 需求分析与背景调查

[S5b](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s5b) 与 [Spark 原生整包设计 §7.2](../design/autoui/m3-linux-runtime-and-delivery.md#m35-native) 给出交付边界。遵守[原生生成语义](../specs/runtime/native-codegen-semantics.md)及[整包规范 §3、§6、§7](../specs/runtime/linux-a2r-app-package.md)。基线为 auto-ui `a257c045`、auto-lang `05360e463`、auto-down `48cd962f`、Explorer `9324b65a`（同级 auto-get `0b49579e`）、Config `ffb8f9ba` 的 `auto/`、Launcher `326fd8b3`。开工时核对实际采用版本、工作树、锁文件及传递依赖，分清基线和新结果。

[UI-282 报告](../reports/plan-282.md)记录 Explorer 196 个编译错误中有 17 个显式拒绝，Config 334 个中有 12 个。以下为旧诊断分布，不能把总数当作 530 个独立缺陷。所称 PLAN-027 指生成器诊断中的门禁标识。

| 来源 | 已观察的诊断 | 原样输入 |
|---|---|---|
| Explorer | button.title ×15、button.disabled ×1、col.onkeydown.up ×1 | [工具栏和列表](../../../auto-explorer/src/front/app.at)，以及 auto-get 的下载组件。列表同一行声明 8 种键，首个报错不能代表全部 |
| Config | button.disabled ×6、select.value ×3、input.checked ×2、col.text ×1 | [集合浏览](../../../auto-os-config/auto/src/front/collection_browser.at)、[编辑器](../../../auto-os-config/auto/src/front/config_editor.at)、[守护进程页](../../../auto-os-config/auto/src/front/daemon_view.at) |

`crates/auto-ui-compiler/src/ui_gen/rust.rs` 已有 `add_prop_to_builder`、`coerce_vocab_value`、`add_event_to_builder`、Checkbox 与 terminal 特殊分支。须从源标签追到实际分支，不能假设所有 input 都是 checkbox。UI-278 只接收后续 Windows 差额。UI-167、216 及产品仓保持原所有权。

## 5. 详细设计

1. 建立源属性、展开节点、目标 View 和消息的对应表。对照当前解释路径的实际行为。按钮保留可见子内容并呈现 title 的提示语义。disabled 按布尔表达式动态求值，在禁用时阻止指针和键盘激活，恢复后一次输入仅派发一次。
2. select 按绑定值选中并回传选择，checkbox 接受布尔表达式和按索引取值，切换只更新目标行。追溯 col.text 的来源，若为合成标签则在生成该节点处转成合法文本子节点，核对顺序和样式。普通非法属性保持具名拒绝。
3. 对 Explorer 的上、下、Home、End、PageUp、PageDown、Shift+上、Shift+下，按现有焦点与修饰键分派。不能全局抢占文本框、弹框或重复派发。保持 terminal 的快捷键与显式 checked-a2r 行为。
4. [UI-284](284-m35-spark-a2r-store-and-value-binding.md) 接管跨 Store 绑定、key 和通用类型转换。此处固定控件输入输出边界，不并行改写同一生成器。交付时仅更新本案状态和已证实的控件范围。

### 规范增量

SD-01 · 修改 `docs/specs/runtime/native-codegen-semantics.md`。在现有布局与消息规则上增加上表合法组合、焦点与禁用行为、受支持的文本映射，以及未知属性和事件拒绝边界。对应 AC-01、02。

## 6. 测试设计

以下均待执行。在 UI 专树构建 `cargo build --locked --offline -p auto-ui-tools --features linux-x11 --bin emit-aunix-a2r-app`。每个原样项目用 `target/debug/emit-aunix-a2r-app emit --project "$APP" --app-id "$ID" --workspace "$PWD" --package-target spark-arm64-dev --emitter auto --out-crate "$D/app" --json-out "$D/emit.json"`，再用 `cargo check --offline --manifest-path "$D/app/Cargo.toml" --target-dir "$D/target" --message-format=json`。APP 为项目根目录绝对路径。auto-explorer、auto-os-config/auto 和 auto-launcher 依次使用 explorer、config 和 launcher 作为 ID。D 为每个样本的新材料子目录。Launcher 另执行 `cargo build --locked --offline --manifest-path "$D/app/Cargo.toml" --target-dir "$D/target" --bin autonix-launcher`。记录实际 emitter 和 source_sha256，按首因、源位置和生成位置归类，后续编译错误保留原始失败状态。

| 检查 | 输入和独立判据 |
|---|---|
| V-01 | 在 `rust.rs` 测试模块和新建 `crates/auto-ui-tools/tests/plan283_native_controls.rs` 放双产品缩例。修前捕获拒绝，修后编译运行未编辑产物，核 title 与正文并存、禁用→启用点击计数 0→1、select B→A、第二行 checkbox 翻转且首行不变、文本仅出现一次 |
| V-02 | 重放八种按键和失焦、输入框、错误修饰键，逐条核消息及选中范围。使用真实输入派发入口，若需 X11 则在独立会话串行验证。对 mystery、onfrobnicate、错控件组合及非法按键保留拒绝，复测 terminal 与 shell 词表 |
| V-03 | 执行上述真实工程命令，分别把新诊断映射到 17 和 12 项原记录。要求旧组合及同一标签继续暴露的合法组合均无拒绝，未知项反控仍失败。Launcher 继续能 check 和链接 |
| V-04 | `cargo test --locked --offline -p auto-ui-compiler --lib`，`cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan283_native_controls --test plan271_spark_a2r_package`。若改方言，补 `cargo test --locked --offline -p auto-ui-dialect --lib`。若改 runtime，补实际派发与焦点对应组并记录名称 |

## 7. 验收标准

- AC-01 · work · V-01 的真实渲染值、禁用与写回结果通过，未以移除属性或静态常量规避。
- AC-02 · work · V-02 事件仅交给目标，错误输入保持拒绝。
- AC-03 · work · V-03 双产品对应阻断清零，剩余诊断有源位置和承接人，Launcher 无回归。
- AC-04 · review · 独立复核首败、合法与非法输入、控件行为、SD-01 和 V-04 覆盖。
- AC-05 · merge · 冻结提交复核受影响集合及 V-03，合入后核规范、报告、引用、归档和清理。

## 8. 执行步骤

实施获批后，在 `~/.codex/worktrees/ui-283/auto-ui`（`codex/ui-283`）开唯一专树，同组依赖用真实检出，不建链接。主检出只做计划簿记。登记 `~/autostack/plan-artifacts/plan-283/auto-ui/`，每轮独立子目录。记录工具和输入哈希、实际执行与排除、首败、重放、退出码及各段耗时。归档按仓规先核路径、守卫、材料归属和留存，再清理。

- [x] T-01 · work · 无前置，按 §4 在 `a2r_linux_pkg.rs` 真实入口重建 V-03 和 V-01 首败，定位 col.text 及 8 键。AC-01～03。
- [x] T-02 · work · 接 T-01，在 `rust.rs` 的控件分支和 builder 补属性、表单值与显示，落实 V-01。AC-01。
- [x] T-03 · work · 接 T-02，在 `add_event_to_builder` 及必要的输入派发点实现焦点、修饰键与禁用守卫，落实 V-02。AC-02。
- [x] T-04 · work · 接 T-03，执行 V-03、04，逐项交接剩余编译错误。AC-03。
- [x] T-05 · review · 接 T-04，独立复核实际生成物和负控，记录于 `docs/reviews/plan-283.md`。AC-04。
- [x] T-06 · merge · 接 T-05，通过冻结验证后落 SD-01 和 `docs/reports/plan-283.md`，归档清理并交 UI-284。AC-05。

## 9. 复审记录

2026-12-20 · stage: new · r1 · outcome: pass · 仅完成规划。next: work，确认执行后从 T-01 开始。当前无专树、无实测。原样应用仍按 UI-282 记录为编译受阻。
2026-12-20 · stage: work · r1 · outcome: execution_done · worktree `/home/zpm/.codex/worktrees/ui-283/auto-ui` (`codex/ui-283`) commit `3067026fb4ab793b1ca006d94eb29f277df3ef79` (base `dc3ad6f1`). V-03: Explorer PLAN-027 `17→0` (195→162 errors), Config PLAN-027 `12→0` (333→325 errors), Launcher `check rc=0`, `build rc=0`. V-04: `auto-ui-compiler --lib` 1207 passed/0 failed (1.09s), `auto-ui-runtime --lib -- focus_target extract_handler_tests` 6 passed/0 failed (0.00s), `plan271_spark_a2r_package` 4 passed/0 failed (0.16s), `plan283_native_controls` 5 passed/0 failed (0.14s, fixed `.flag` -> `self.flag` in `rust.rs:7590`; merge gate should re-emit V-03 on `3067026f`). next: review (`docs/reviews/plan-283.md`).
2026-12-20 · stage: review · r1 · outcome: pass · 独立复审 `docs/reviews/plan-283.md`（文档提交 `43ae4d43`，实现 `3067026f`），含 1 条 merge 前冻结 V-03 门禁与 1 条非阻塞 follow-up（`tab`/`delete`/`backspace` 映射对齐）。
2026-12-20 · stage: merge · r1 · outcome: archived · 冻结 V-03（`v03-frozen/`）：Explorer `161` 错、`PLAN-027=0`、`self.self=0`；Config `325` 错、`PLAN-027=0`、`self.self=0`；Launcher `check rc=0`、`build rc=0`（38.66s，53 告警）。快进合入 `43ae4d43` 至 `master`，落 `SD-01`、`docs/reports/plan-283.md`，归档并执行无链接守卫清理。交接 UI-284。

## 10. 待澄清事项

col.text 的上游来源由 T-01 的 UI 编译器负责人核实。若发现必须定义全新控件语义，带最小输入和解释路径差异返回设计，保留拒绝。
