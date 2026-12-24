---
plan_id: PLAN-291
status: archived
feature_name: "M4 · AutoUI 组件编译接入 AACE 受检事件实参"
author: [Codex]
created_at: 2026-12-24
updated_at: 2026-12-25
completion_kind: delivered
plan_revision: 2
depends_on: [auto-lang/PLAN-1430, auto-lang/PLAN-1432, auto-lang/PLAN-1450]
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler]
current_step: 6
total_steps: 6
---

# PLAN-291 · M4 · AutoUI 组件编译接入 AACE 受检事件实参

## 0. 变更摘要

**UI-291 · 实施完成，待独立复审。** 把组件事件中的普通表达式绑定、类型与诊断交给 AACE，生成版路径不再对表达式字符串重复解释。用编译后组件的实际派发验证效果。

r2 记录开工核对、实际路径与命令（§2、§4、§6、§9）。验收标准与任务边界不变。

## 1. 目标

从一份真实组件原文，经受检实参、Rust 发射和编译，到事件处理器收到的值形成可复验链路。沿用 UI 领域规则、控件约束和目标代码生成，保留已有 RACE 路径。范围限原生组件事件实参。

## 2. 架构方案

组件提取时保留事件与各实参的原文身份和作用域 → 获取或匹配 AACE 的受检结果 → 按已经绑定的表达式、参数位置和载荷类型生成 Rust → 编译运行组件并观察消息与状态。直接消息与闭包共用同一份受检信息。

**开工条件（全部满足）。** ① [语言仓 1430](../../../../auto-lang/docs/plans/archive/1430-m4-aace-checked-events.md) 已合入 `aace-dev`。② [1432](../../../../auto-lang/docs/plans/archive/1432-m4-aace-consumer-replay.md) 已按同版完成重放、差异核对、宿主对照和交接。③ [1450](../../../../auto-lang/docs/plans/archive/1450-m4-aace-checked-event-export.md) 已交工程外入口。UI 须在测试工程外按指南用本案样本复现输入身份、代际、受检结果或带原文位置的错误。核对通过即可开始 T-01。

**开工核对（r2，2026-12-24，通过）。** ①～③ 的交付在语言研发线 `aace-dev@80670887db` 可得（含 1450 `3282820921`）。按指南在本案材料目录独立制备 Gen1 与 `m4-checked-events`，`prepare` 退出 0，语言样本 `component-selectday` 重放退出 0（5.067s，`status=ok`，7 个发送带类型、区间与绑定）。另以 AutoUI 自身的 `widget` 语法原文直接送检：`status=ok`，区间即同一文件字节坐标，仅含视图事件的样本 `publication=ok`，含处理器直消息的样本 `publication=failed`（由本案发射）。

**次序。** [UI-289](289-m4-aace-lsp-project-diagnostics.md) 已归档。条件具备后，本案与 [UI-290](290-m4-aace-age-checked-events.md) 可并行。三案互不依赖。人手有限时先 AGE 后组件。开工前可只读核对版本、准备样本。

## 3. 技术栈

Rust、`auto-ui-compiler` 的 AURA 提取和 `RustGenerator`、`auto-ui-tools` 原生发射用例、语言仓交付的受检事件接口。使用实际源文件与原文位置，禁止拼造只有本仓测试能读的语义结果。

沿用已从 `auto-ui/master@808a8d9b` 建立的独立分支 `plan-291-dev`，目录 `~/.codex/worktrees/ui-291/auto-ui`。固定 Cargo 所需的同级只读仓及锁，独立记录 AACE 生产方提交、工具和生成包身份。若两者需要不同的语言仓版本，分组构建后显式传入产物。禁止软链接和改动其他在途树。材料只放 `~/autostack/plan-artifacts/ui-plan-291/`，记入本案并在合入时折叠摘要、清理。

## 4. 需求分析与背景调查

依据 [UI 联合路线 §9](../../design/autoui/m3-linux-runtime-and-delivery.md#joint-m4-m13-ui)、[M4 宿主分工 §4A](../../../../auto-lang/docs/design/strategy/v06-m4-delivery-roadmap.md#closure)、[Design 78](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#ace-impl) 与 [UI 规范](../../specs/README.md)。用户已同意 Spark 取号及三案分工，本轮只立案。实施限 UI 仓本案入口与测试，语言仓仅消费其交付。M4～M8 仅在 Spark Linux ARM64 验收。Windows 产品保持 Rust ACE（RACE），Aunix 与 Windows 的切换验证统一归 M8.5。

`auto-ui/master@25742e0e` 的 `crates/auto-ui-compiler/src/aura/extract.rs::extract_event_handler` 提取事件。`src/ui_gen/rust.rs` 中 `handler_to_rust_closure_with_params`、`handler_to_rust_direct_msg` 经 `convert_param_value_access` 处理参数，`rewrite_if_event_arg` 重新拆解条件表达式。现有多载荷位置、循环变量和条件修复说明字符串解释易丢失绑定与类型。UI-167 的滚动样本与 AutoPub 原始复现仍归原案，不随本案关闭。

1432 T-00 在 `auto-ui@5245b313` 上遇到 `--locked` 退出 101，未运行用例。该提交属于另一条工作线。以干净版本组合重新核对，失败保留首因并交依赖负责人，禁止去锁绕过。

**实施核对（r2）。** 事件处理器串并非在 `extract_event_handler` 产生：它只服务对象树路径。真实视图路径是解析器在 `grammar/view.rs::parse_event_value` 把处理器值铸成 `ViewEvent { handler, params }` 字符串，`extract_view_node` 原样复制进 `AuraEvent`；处理器体内的 `.Msg(…)` 是 `Stmt::Expr(Expr::Call)`，`Call.pos` 为闭括号字节偏移。生产方可直接检查 `widget` 原文。已知边界：视图层 `for` 循环变量在生产方报 `bind.unresolved`（仅处理器体内的循环变量可绑定）；处理器体语句（如 `let cell = Cell(…)`）仍归原生成器，不在本案范围。

UI 主线的 `Cargo.lock` 与同级检出差两条锁边：首次 `--locked` 退出 101（首因保留）。离线解析只新增 `a2r-std → chrono` 与一条 `sha2 0.10.9` 依赖边、零版本变化，随后仍以 `--locked` 构建。`auto-parser@c72274c` 需要 `auto-lang` 主线的 `auto_ape`，故 UI 构建的同级 `auto-lang` 取主线 `86254dedd7`，生产方另行建在 `ui-291-producer/auto-lang`（`aace-dev`），产物以绝对路径显式传入。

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

**实际命令（r2）。** 显式启用需 `M4_AACE_EVENTS=1`、`M4CE_TOOL`、`M4CE_GEN1`、`M4CE_IDENTITY`（见 `auto-ui-tools/src/m4_checked_events.rs`）与 `M4_EVENTS_HARNESS`。未启用时 9 例中 8 例报告跳过、默认路径 1 例照跑；启用后缺生产方、缺 rlib 或配置错误均判失败，不回退。

```bash
# 预测试制备（测试体内不构建）
scripts/m4_prepare_event_harness.sh "$P/harness"   # 生成 libauto_ui_runtime.rlib，0.08s
M4_EVENTS_HARNESS="$P/harness" RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test m4_aace_component_event_arguments
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-ui-compiler --lib
RUSTC_WRAPPER="" cargo test --offline --locked -j 4 -p auto-ui-tools --features linux-x11 --test plan284_native_bindings
```

运行时观察经无头替身 `tests/m4_aace_component_event_arguments/harness`：生成组件以 `rustc` 真实编译并运行，替身只提供 `auto_ui_runtime::ui` 的构建面并记录控件持有的消息。两条契约与 iced 运行时一致——`on_click` 取 `Fn(()) -> Msg` 并在视图构建时调用、点击派发所存消息（闭包实参在每次构建视图时各求值一次）；输入变更先写当前文本再派发 `on_change` 所挂消息。求值次数由 `CheckedEventInput::eval_probe` 计数探针观测。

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

- [x] T-01 · work · 依赖 §2 三项交付。在 `extract.rs`、`rust.rs` 和 `plan284_native_bindings.rs` 核完整路径，固定同源生产方与故障样本，V-01、AC-01。
- [x] T-02 · work · 依赖 T-01。在 `extract_event_handler` 及后续结构保留来源和实参绑定，拒绝错版与缺失结果，V-01、03，AC-01、02。
- [x] T-03 · work · 依赖 T-02。接 `RustGenerator` 两类事件发射和新增的 `m4_aace_component_event_arguments.rs`，编译运行真实组件，V-02、03，AC-01、02。
- [x] T-04 · work · 依赖 T-03。清点 `rewrite_if_event_arg` 等调用点，核默认路径与受影响消费者，提交行为对照，V-01～04、AC-01～03。
- [x] T-05 · review · 依赖 T-04。独立复核实现差异与 §6 正反例，核对 SD-01、遗漏和风险，记录 AC-04 结论。
- [x] T-06 · merge · 依赖 T-05 通过。核冻结版本、V-01～04 与 AC-05，合入 `auto-ui/master`、沉淀规范、回填路线、归档并按守卫清理专树和材料。

## 9. 复审记录

2026-12-24 · stage: new · PLAN-291 r1 · outcome: blocked · next: 核齐 §2 后进入 work / T-01。以 `auto-ui/master@25742e0e`、§4 所引路线及 1430、1432 的交付边界为立案依据。仅核文档、入口和依赖，未实施，未运行 §6。

2026-12-24 · 开工复核。`plan-291-dev` 从 `auto-ui/master@808a8d9b` 建树，AACE 工具来自 `auto-lang@80670887db`，Parser 为 `c72274ca`。按 [1449](../../../../auto-lang/docs/reports/plan-1449.md) 和 [1450](../../../../auto-lang/docs/reports/plan-1450.md) 的交付入口，以 Spark Gen1 `debug` 独立重放工程外样本。`component-291-g1` 返回 `M4CE/1`、`status=ok` 并含 `SelectDay`，HIR/ABC 发布单列为拒绝 `[376,-30]`。UI 构建首轮缺同级 Parser 清单，补齐后 `auto-parser-core` 所需的 `auto_ape::parse_editor_parser_manifest` 等导入在该研发提交不可用（E0432）。现按 §3 分开取用 UI 构建依赖 `auto-lang@86254dedd7` 和独立生产工具 `80670887db`，待复验组件发射与运行。当前 `executing` 0/6，尚无真实采用提交。保留原测试与复审要求，交 [1454](../../../../auto-lang/docs/plans/1454-m4-aace-joint-signoff.md) 联合复验。

2026-12-24 · stage: work · PLAN-291 r2 · outcome: execution_done · worktree `/home/zpm/.codex/worktrees/ui-291/auto-ui` (`plan-291-dev`) base `808a8d9b`, implementation commit `89529c66`; sibling read-only dependencies: auto-lang detached `86254dedd7` (mainline `auto_ape` required by auto-parser), auto-parser `c72274ca6`, auto-web `f5ea2536d`, auto-down `c4c9e89ca`; producer tree `/home/zpm/.codex/worktrees/ui-291-producer/auto-lang` detached `aace-dev@80670887db` (contains 1450 `3282820921`), tool `target/debug/examples/m4-checked-events` (offline build 45.00s + 12.03s), Gen1 `prepare-gen1` 1m48.608s at `/home/zpm/autostack/plan-artifacts/ui-plan-291/gen1`, identity compiler `7a07eaf493d7883854101c3d192385d116b4ba43c62df9136d75676114950dd5`, package `7582693d8cb3b79ad25e729b2ee04e3ca9d611ced9e9a150f3bc70bfdf364764`, checker `m4ce-event/1`. Changes: `auto-ui-dialect` `ViewEvent.src` (author byte offset, `#[serde(default)]`); `auto-ui-compiler` `AuraEvent.src`, `ui_gen::checked_events` (source splitting, `M4CE/1` identity binding, send binding), `RustGenerator::enable_checked_events` and the checked emission behind both event funnels with a fail-closed guard in `convert_param_value_access`; `auto-ui-tools` `m4_checked_events` process client, `m4_aace_component_event_arguments` test, headless harness and `scripts/m4_prepare_event_harness.sh`; `Cargo.lock` +2 edges; SD-01 section in `docs/specs/runtime/native-codegen-semantics.md`.

T-01..T-04, AC-01..AC-03 on frozen `89529c66` (clean tree, Spark Linux ARM64, machine idle at start):
- `m4_aace_component_event_arguments` opt-in, real producer (plan command + `--nocapture --test-threads=4`): 9/9 passed, test 8.75s, wall 25.47s incl. rebuild. New cases, isolated `--exact` timing: `v02_checked_arguments_compile_and_run` 5.816s (producer 5407ms, rustc 193ms), `v01_source_identity_binds_every_send` 5.834s, `v03_reject_swapped_argument_types` 3.954s, `v03_reject_wrong_argument_count` 3.784s, `v03_reject_unknown_name` 2.699s, `v03_reject_unknown_message` 2.687s, `v03_reject_view_loop_variable_with_author_range` 1.036s, `default_path_without_opt_in_keeps_the_legacy_emission` 0.087s, `v03_missing_or_refusing_producer_fails_without_fallback` 0.007s; all <= 10s. Default (env unset): 9 passed, 8 reported skips, 0.08s.
- V-02: 7 argument-carrying sends (5 view closures incl. `event-binding`/`child-event`, 2 handler direct messages) all emitted from the checked result; receipts equal the producer's kind/msg/range/arg types. The generated component compiled (rustc exit 0) and ran (exit 0): `SelectDay("no", 7)` then `SelectDay("yes", 7)` by branch, named input carried `2024-02-02`, final state `selected=local` (shadowing local), `idx=5` (last loop `cell`), `hits=6`. Probes: one view build reads position 1 four times and position 2 three times; conditional reports only its selected branch (`1002=1` with `flag=false`, `1001=1` with `flag=true`); a click or change evaluates nothing; the handler sends read each position 1+2 times (one index send, two loop iterations).
- V-01: producer report replayed without the process emits identical code; each receipt matches the producer send at the same author range. Counterexamples refused: parsed text differs from the checked source (`m4.event/` refusal, no publish, previous output bytes unchanged); a removed binding -> `m4.event/unrepresentable`; swapped argument text -> `m4.event/source-identity`. Unit `checked_events` 6/6: foreign `request_id`/component/generation/file name, version, bytes/compiler/package/checker, missing result, `failed`, `stale` all refused; rejection keeps code, stage, range.
- V-03: producer rejections end the generation with the producer's code, stage and author range and exit 2: swapped types `source.type-mismatch` (typecheck, `.idx`), wrong count `source.age.component-event` (domain, `.selected`), unknown dotted name `type.member` (typecheck, `.nosuch`), unknown message `type.member` (`.NoSuch`), view loop variable `bind.unresolved` (`cell`). Each publishes nothing and leaves an existing output byte-identical. Missing tool and a refusing source fail with no producer process and no fallback.
- V-04: `auto-ui-compiler --lib` 1228 passed / 2 pre-existing ignored (1.03s), including `test_inline_lambda_event_rust_codegen`, `test_codegen_rejects_unknown_prop_and_event`, `p060_named_input_dispatch_stages_text_for_input_handler`; `plan284_native_bindings` 5/5 (0.05s); `auto-ui-dialect --lib` 89/89; `auto-ui-tools --lib m4_checked_events` 2/2. Shared-structure consumer `auto-ui-tools --features linux-x11 --lib`: 270 passed / 14 failed / 4 ignored (11.10s) against baseline 268 / 14 / 4 on `808a8d9b`; 13 failures are identical on both (delivery, path-closure and code-editor cases, not touched here); `vue::tests::test_incremental_parse_failure_semantics` and `rust_ui::tests::native_backend_build_publishes_its_image_and_rejects_stale_success` each fail only in one of the two full parallel runs and pass 3/3 in isolation on `89529c66`. No new warnings in changed files.
- Retired on the checked path: `convert_param_value_access` string inference for event arguments and `rewrite_if_event_arg` (its only caller). Kept as UI-domain rules: control/event legality, named-input value injection, message routing, ownership and target types. `convert_param_value_access` has one other caller (`mouse-area` `onmousemove` with explicit arguments); in a checked generation that send is refused as unchecked rather than emitted from strings. No production caller enables checked events.

Removed duplicate interpretation applies only when checked events are enabled; the default path is byte-for-byte the previous behavior (asserted by `default_path_without_opt_in_keeps_the_legacy_emission`).

Pending: T-05 independent review (AC-04), T-06 merge gate, SD-01 publication, roadmap backfill, archive and cleanup. Not signed here: real iced window rendering (the harness stands in for the runtime surface), view-level loop variables, closure-slot `$event`, handler-body statements, Windows/Aunix, and M4 joint sign-off (1454). next: review.

2026-12-24 · stage: review · PLAN-291 r2 · outcome: needs_fix · worktree `/home/zpm/.codex/worktrees/ui-291/auto-ui` (`plan-291-dev`) base `808a8d9b`, reviewed_commit `89529c66`, receipt `519d0d7c`; Review: `docs/reviews/plan-291.md` (`fcba2ad7`)。独立 reviewer 子代理（独立上下文，未参与实现）复跑：opt-in 9/9，逐例单独计时 <= 5.829s；默认路径 8 例跳过 + 对照例；回归 1228/2、89、5/5、2/2；来源绑定在其自拟的位移、CRLF、非 ASCII、多 widget、嵌套/条件视图反例下逐字节成立；算术、非字面量索引、比较条件、非输入 `$event`、`onmousemove` 守卫均拒绝；SD-01 逐条核对。F-01（Medium，AC-01/02）：生产方接受复合 `str` 表达式 `"a" + "b"`，无绑定的 `String` 分支把它当单个字面量，发射 `"a" + "b".to_string()`，生成组件 rustc E0369，而不是带原文区间的拒绝。next: work 修复 F-01。

2026-12-24 · stage: work · PLAN-291 r2 repair r1 · outcome: execution_done · 修复提交 `787351bc`（直接后继于复审 `fcba2ad7`）。F-01：`checked_leaf` 的无绑定 `String` 分支改为 `is_single_str_literal`（恰为一个字符串字面量，转义引号计入），其余拒绝 `m4.event/unrepresentable` 并带实参作者区间。永久用例 `v03_reject_compound_string_argument`：修复前红灯（生成返回 Ok，`repair-1-red.log`），修复后通过；生产方本身退出 0，拒绝来自 UI。冻结 `787351bc`（clean）：opt-in 10/10（test 9.56s，wall 20.06s），新例单独 5.518～5.573s（3 次），`v02` 5.799s、`v01` 5.726s；默认 10 通过、8 例报告跳过；`auto-ui-compiler --lib` 1228/2 ignored、`plan284` 5/5、`auto-ui-dialect --lib` 89/89、`auto-ui-tools --lib m4_checked_events` 2/2。改动限于 `rust.rs` 该分支与测试文件；此前复审绑定的 `89529c66` 对受影响代码失效。非阻塞观察（`payload-type` 守卫无判别用例、缓存命中跳过身份复核、处理器形参转发被拒绝、每检状态目录删除使跨代过期不触发）留作记录，不在本轮修改。next: 对 `787351bc` 聚焦复审，通过后 T-06。

2026-12-24 · stage: review · PLAN-291 r2 · outcome: pass · worktree `/home/zpm/.codex/worktrees/ui-291/auto-ui` (`plan-291-dev`) reviewed_commit `787351bc`, base `808a8d9b`, receipt `cc16b877`；聚焦复审见 [复审](../../reviews/plan-291.md) Round 2 Addendum（`65a38889`），同一独立 reviewer 子代理（独立上下文，非第二人工）。F-01 关闭：无绑定 `String` 实参只接受恰一个字符串字面量，其余以 `m4.event/unrepresentable` 带实参作者区间拒绝。复审自备输入复现：`"a" + "b"` 拒于 bytes 209..218、三连拒于 209..224（生产方退出 0、不发布、旧产物不变），字面量兄弟照常发射；转义引号、内含 `+`/括号逗号、空串、非 ASCII、尾随转义反斜杠均正确发射并实跑取值；括号复合由解析器拒绝，方法调用与相邻字面量由生产方带区间拒绝。测得：新例单独 5.565s，`v02` 5.762s，`v01` 5.795s；opt-in 10/10（9.54s），默认 10 通过（9 例报告跳过），`auto-ui-compiler --lib` 1228/2 ignored，`plan284` 5/5，dialect 89/89，tools m4 单测 2/2；改动行无警告。AC-01～04 PASS，AC-05 待 merge。非阻塞观察 5 项见复审，作为限制记录。next: merge（T-06）。

2026-12-25 · stage: merge · PLAN-291 r2 · outcome: archived（AC-05 PASS）· 冻结实现 `5edaca1e`（修复，原 `787351bc`）与 `e5e897d2`（原 `89529c66`），`git range-diff` 对变基前逐字节等价；聚焦复审 `bee5d285`（原 `65a38889`），首轮复审 `b35bc9b0`。变基到 `auto-ui/master@0cc98677`（UI-290 先行落地；代码零重叠，`Cargo.lock` 自动合并后被 `--locked` 接受）。合并门在变基后 `bee5d285`（clean，全机空闲）重跑：opt-in 真实生产方 10/10（test 9.74s，wall 32.04s；`v02` 5.833s 含 rustc 0.257s，`v01` 5.750s，`compound-str` 5.542s，其余 1.0～3.95s，均 <= 10s），默认 10 通过（9 例报告跳过，0.07s），`auto-ui-compiler --lib` 1228/2 ignored，`plan284` 5/5，`auto-ui-tools --lib m4_checked_events` 2/2，`auto-ui-dialect --lib` 89/89。`auto-ui/master` 由 `0cc98677` 快进至 `01dd2d2d`（FF-only）；SD-01、`docs/reports/plan-291.md`、`docs/reviews/plan-291.md`、计划簿与 UI 路线 §9 已落位。语言仓 M4 路线 §4A 已回填采用提交、Spark 适用范围与未验项（`auto-lang/master@42e84986f5`），保留联合冻结独立签收。清理：`ui-291` 组的 auto-lang/auto-parser/auto-web/auto-down 只读专树、`ui-291-producer/auto-lang` 生产方专树与 `/home/zpm/autostack/plan-artifacts/ui-plan-291`（214 files / 137,955,167 bytes / 0 符号链接）已删除（0.98s），留存命令、结果、反例输入与身份已折叠于本案、复审与报告；无具名 hold。UI 专树 `ui-291/auto-ui` 与 `plan-291-dev` 在本回执提交后移除。未代签：真实窗口渲染、视图层 `for` 循环变量、闭包槽 `$event`、处理器体语句、Windows/Aunix、1454 联合签收。next: none（已归档交付）。

## 10. 待澄清事项

UI-291 负责人核对实参顺序、绑定、类型、原文位置与多载荷、条件样本，分开记录事件检查和 Gen1 发布结果。若入口无法消费，保留原始输入与拒绝原因，交对应维护方修复后复验。

交语言仓（不阻塞本案）：视图层 `for` 循环变量在生产方不受检（`bind.unresolved`，样本见 `v03_reject_view_loop_variable_with_author_range`）；含处理器直消息的组件 Gen1 受检发布为 `failed`（`publication` 与事件检查分列）。
