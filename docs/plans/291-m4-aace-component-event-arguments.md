---
plan_id: PLAN-291
status: executing
feature_name: "M4 · AutoUI 组件编译接入 AACE 受检事件实参"
author: [Codex]
created_at: 2026-12-24
updated_at: 2026-12-24
plan_revision: 1
depends_on: [auto-lang/PLAN-1430, auto-lang/PLAN-1432, auto-lang/PLAN-1450]
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler]
current_step: 0
total_steps: 6
---

# PLAN-291 · M4 · AutoUI 组件编译接入 AACE 受检事件实参

## 0. 变更摘要

**UI-291 · T-01 执行中，待正式采用。** 把组件事件中的普通表达式绑定、类型与诊断交给 AACE，移除生成版路径对表达式字符串的重复解释。用编译后组件的实际派发验证效果。

## 1. 目标

从一份真实组件原文，经受检实参、Rust 发射和编译，到事件处理器收到的值形成可复验链路。沿用 UI 领域规则、控件约束和目标代码生成，保留已有 RACE 路径。范围限原生组件事件实参。

## 2. 架构方案

组件提取时保留事件与各实参的原文身份和作用域 → 获取或匹配 AACE 的受检结果 → 按已经绑定的表达式、参数位置和载荷类型生成 Rust → 编译运行组件并观察消息与状态。直接消息与闭包共用同一份受检信息。

**开工条件（全部满足）。** ① [语言仓 1430](../../../auto-lang/docs/plans/archive/1430-m4-aace-checked-events.md) 已合入 `aace-dev`。② [1432](../../../auto-lang/docs/plans/archive/1432-m4-aace-consumer-replay.md) 已按同版完成重放、差异核对、宿主对照和交接。③ [1450](../../../auto-lang/docs/plans/archive/1450-m4-aace-checked-event-export.md) 已交工程外入口。UI 须在测试工程外按指南用本案样本复现输入身份、代际、受检结果或带原文位置的错误。核对通过即可开始 T-01。

**次序。** [UI-289](archive/289-m4-aace-lsp-project-diagnostics.md) 已归档。条件具备后，本案与 [UI-290](290-m4-aace-age-checked-events.md) 可并行。三案互不依赖。人手有限时先 AGE 后组件。开工前可只读核对版本、准备样本。

## 3. 技术栈

Rust、`auto-ui-compiler` 的 AURA 提取和 `RustGenerator`、`auto-ui-tools` 原生发射用例、语言仓交付的受检事件接口。使用实际源文件与原文位置，禁止拼造只有本仓测试能读的语义结果。

沿用已从 `auto-ui/master@808a8d9b` 建立的独立分支 `plan-291-dev`，目录 `~/.codex/worktrees/ui-291/auto-ui`。固定 Cargo 所需的同级只读仓及锁，独立记录 AACE 生产方提交、工具和生成包身份。若两者需要不同的语言仓版本，分组构建后显式传入产物。禁止软链接和改动其他在途树。材料只放 `~/autostack/plan-artifacts/ui-plan-291/`，记入本案并在合入时折叠摘要、清理。

## 4. 需求分析与背景调查

依据 [UI 联合路线 §9](../design/autoui/m3-linux-runtime-and-delivery.md#joint-m4-m13-ui)、[M4 宿主分工 §4A](../../../auto-lang/docs/design/strategy/v06-m4-delivery-roadmap.md#closure)、[Design 78](../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#ace-impl) 与 [UI 规范](../specs/README.md)。用户已同意 Spark 取号及三案分工，本轮只立案。实施限 UI 仓本案入口与测试，语言仓仅消费其交付。M4～M8 仅在 Spark Linux ARM64 验收。Windows 产品保持 Rust ACE（RACE），Aunix 与 Windows 的切换验证统一归 M8.5。

`auto-ui/master@25742e0e` 的 `crates/auto-ui-compiler/src/aura/extract.rs::extract_event_handler` 提取事件。`src/ui_gen/rust.rs` 中 `handler_to_rust_closure_with_params`、`handler_to_rust_direct_msg` 经 `convert_param_value_access` 处理参数，`rewrite_if_event_arg` 重新拆解条件表达式。现有多载荷位置、循环变量和条件修复说明字符串解释易丢失绑定与类型。UI-167 的滚动样本与 AutoPub 原始复现仍归原案，不随本案关闭。

1432 T-00 在 `auto-ui@5245b313` 上遇到 `--locked` 退出 101，未运行用例。该提交属于另一条工作线。以干净版本组合重新核对，失败保留首因并交依赖负责人，禁止去锁绕过。

## 5. 详细设计

1. 从 `parse_ui`、`extract_widget_from_decl` 到 `RustGenerator::generate_rust` 追踪每个处理器和实参。关联模块、组件、事件、原文区间、参数序号、输入版本与生成包。核提交给语言仓的作用域，尤其是循环变量、状态字段和 UI 提供的事件值。错源、错代、位置不全或类型缺失必须拒绝。
2. 由语言结果决定普通名称绑定、成员与索引、条件、类型和原文错误。UI 侧保留控件事件是否合法、事件值的注入、消息路由、Rust 的所有权及目标类型表示。分列删除的解释、因默认 RACE 保留的兼容代码、必要的 UI 领域处理。检查生成版未进入旧字符串重写分支。
3. 直接消息和闭包按事件签名逐位发射。确保实参按语言规定顺序求值且仅一次，条件只执行选中分支。具名输入实值不能被空串替代，第二实参不能借用首位类型。无法表示时返回有来源的错误，拒绝以默认值猜测或退回旧解释。
4. 生成失败不得发布半成品、覆盖上次有效输出或触发事件。保留现有默认原生入口及 Vue 等其他目标语义。只修改组件提取、所需传递结构、发射和对应测试，避免与 UI-290 共享会话修改。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/native-codegen-semantics.md` | 原生生成器从参数文本推断部分语义。增加受检输入、按位发射、求值和失败约束 | 让绑定与原文诊断保留到目标代码 | AC-01、AC-02、AC-03 |

合入时在目标规范记录已验证行为。另回填 UI 路线 §9 与语言仓 M4 §4A 的采用提交、适用范围和未验项，保留联合冻结的独立签收。

## 6. 测试设计

以下均待执行。真实 AACE 接入测试由 Spark 显式启用，启用后缺少生产方须报告失败。默认产品测试不要求安装研发工具。在干净的 Spark 专树记录提交、锁、命令、退出码、实跑及跳过项。work 负责 V-01～04，review 独立复现关键正反例，merge 核冻结版本的受影响全集，输入与提交一致时可复用已核实的结果。

- V-01 · 复用 `crates/auto-ui-tools/tests/plan284_native_bindings.rs` 的原生组件链，保存输入、生成包、受检结果与输出的对应关系。故意错换来源或删除一项绑定时应拒绝，禁止从文本补齐。
- V-02 · 新增 `crates/auto-ui-tools/tests/m4_aace_component_event_arguments.rs`。以 `SelectDay(cell.date, cell.ymd)` 核 `String` 与 `i32` 顺序，覆盖循环变量遮蔽、字段与索引、直接消息、闭包、具名输入 `$event` 和条件的两个分支。用受支持的可观察求值计数或检测钩子证明每项一次且未选分支零次。实际编译运行生成组件，断言收参、派发次数及状态。
- V-03 · 错类型、参数数目不符、不可见名称、未知事件、缺失或过期结果均失败。对照原文切片、文件和错误码，核无执行、无残留输出、已有产物不变。保留 1432 对照输入和组件特有差异。
- V-04 · 复验 `test_inline_lambda_event_rust_codegen`、`test_codegen_rejects_unknown_prop_and_event`、`p060_named_input_dispatch_stages_text_for_input_handler`、原 UI-284 绑定用例及默认路径。逐个检查旧重写调用点及共享结构的下游影响。

在 UI 专树用 T-01 固定的真实生产方运行。新测试须包含生成物的构建和运行，记录子进程命令与退出码，单看生成字符串不能签收。若变更触及共享结构，补跑相应消费者并在 §9 列明。

```bash
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test m4_aace_component_event_arguments
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-ui-compiler --lib
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test plan284_native_bindings
```

## 7. 验收标准

- AC-01 · work · V-01、02 证明真实语言结果到达两条发射路径，生成组件可编译运行，值、顺序和求值次数均正确。
- AC-02 · work · V-01、03 拒绝错误输入可追溯至原文或来源身份，不产生事件或不完整输出，禁止静默降级。
- AC-03 · work · V-04 核原有回归与保留边界，明确生成版已移除的重复解释、仍保留的领域规则和目标发射职责。
- AC-04 · review · 独立复核 AC-01～03、来源身份、故障反例、默认路径与改动边界。无未处理警告、静默回退或未说明的跳过项。
- AC-05 · merge · 冻结版本通过 §6 适用集合。SD-01、双仓路线状态及归档记录可追溯到实际提交，未代签其他平台或整个 M4。

## 8. 执行步骤

- [ ] T-01 · work · 依赖 §2 三项交付。在 `extract.rs`、`rust.rs` 和 `plan284_native_bindings.rs` 核完整路径，固定同源生产方与故障样本，V-01、AC-01。
- [ ] T-02 · work · 依赖 T-01。在 `extract_event_handler` 及后续结构保留来源和实参绑定，拒绝错版与缺失结果，V-01、03，AC-01、02。
- [ ] T-03 · work · 依赖 T-02。接 `RustGenerator` 两类事件发射和新增的 `m4_aace_component_event_arguments.rs`，编译运行真实组件，V-02、03，AC-01、02。
- [ ] T-04 · work · 依赖 T-03。清点 `rewrite_if_event_arg` 等调用点，核默认路径与受影响消费者，提交行为对照，V-01～04、AC-01～03。
- [ ] T-05 · review · 依赖 T-04。独立复核实现差异与 §6 正反例，核对 SD-01、遗漏和风险，记录 AC-04 结论。
- [ ] T-06 · merge · 依赖 T-05 通过。核冻结版本、V-01～04 与 AC-05，合入 `auto-ui/master`、沉淀规范、回填路线、归档并按守卫清理专树和材料。

## 9. 复审记录

2026-12-24 · stage: new · PLAN-291 r1 · outcome: blocked · next: 核齐 §2 后进入 work / T-01。以 `auto-ui/master@25742e0e`、§4 所引路线及 1430、1432 的交付边界为立案依据。仅核文档、入口和依赖，未实施，未运行 §6。

2026-12-24 · 开工复核。`plan-291-dev` 从 `auto-ui/master@808a8d9b` 建树，AACE 工具来自 `auto-lang@80670887db`，Parser 为 `c72274ca`。按 [1449](../../../auto-lang/docs/reports/plan-1449.md) 和 [1450](../../../auto-lang/docs/reports/plan-1450.md) 的交付入口，以 Spark Gen1 `debug` 独立重放工程外样本。`component-291-g1` 返回 `M4CE/1`、`status=ok` 并含 `SelectDay`，HIR/ABC 发布单列为拒绝 `[376,-30]`。UI 构建首轮缺同级 Parser 清单，补齐后 `auto-parser-core` 所需的 `auto_ape::parse_editor_parser_manifest` 等导入在该研发提交不可用（E0432）。现按 §3 分开取用 UI 构建依赖 `auto-lang@86254dedd7` 和独立生产工具 `80670887db`，待复验组件发射与运行。当前 `executing` 0/6，尚无真实采用提交。保留原测试与复审要求，交 [1454](../../../auto-lang/docs/plans/1454-m4-aace-joint-signoff.md) 联合复验。

## 10. 待澄清事项

UI-291 负责人核对实参顺序、绑定、类型、原文位置与多载荷、条件样本，分开记录事件检查和 Gen1 发布结果。若入口无法消费，保留原始输入与拒绝原因，交对应维护方修复后复验。
