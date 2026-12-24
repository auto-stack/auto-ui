---
plan_id: PLAN-291
status: delivered
implementation_commit: 5edaca1ed6436a02bcb07a8f9dffa76df0e04a9f
initial_implementation_commit: e5e897d28aff2a39c95ac56427fc07802905a1fa
review_commit: bee5d2859f4b1945312422de930994cc2407c0ba
first_review_commit: b35bc9b0350b76461884a63e434fd34b25ff0454
base_commit: 0cc98677
date: 2026-12-25
---

# PLAN-291 交付报告 · M4 · AutoUI 组件编译接入 AACE 受检事件实参

## 摘要

UI-291 完成 `RustGenerator` 对语言仓 1450 受检事件（`M4CE/1`）的实际采用。显式启用后，带实参的事件发送按作者字节区间绑定到生产方结果，再按生产方给出的绑定、成员/索引步骤、条件分支与槽类型发射；闭包槽与直消息槽共用同一份事实。未绑定、错源或无法表示时整次生成失败并带代码、阶段与原文区间，不回退到参数字符串的重复解释。未启用的默认产品路径逐字不变。Spark Linux ARM64 上以真实生产方验过：生成组件经 `rustc` 真实编译并运行，`SelectDay(str, int)` 顺序、条件分支、具名输入、索引与循环变量、求值一次，以及错类型、实参数、未知名、未知消息、复合字符串与错源的带位置拒绝。独立终审 pass，见[复审](../reviews/plan-291.md)、[归档计划](../plans/archive/291-m4-aace-component-event-arguments.md)与 SD-01 [`native-codegen-semantics.md`](../specs/runtime/native-codegen-semantics.md)。

## 交付内容

- `crates/auto-ui-dialect`：`ViewEvent.src` 记录事件处理器值在组件原文中的字节偏移（`grammar/view.rs::parse_event_value`；合成事件为 `None`）。
- `crates/auto-ui-compiler/src/ui_gen/checked_events.rs`（新增）：发送与实参的作者区间切分、`CheckedReport::from_response` 的 `M4CE/1` 身份绑定（`request_id`、组件、代次、文件集、生产方身份）、按区间与文本逐字节绑定发送、`CheckedEventSource`。
- `crates/auto-ui-compiler/src/ui_gen/rust.rs`：`AuraEvent.src`、`RustGenerator::enable_checked_events`、受检发射（`checked_*`），两类事件发射入口均携带来源；`convert_param_value_access` 在受检生成中成为失败即拒绝的守卫；处理器体 `self.on(Msg(…))` 按 `Call.pos` 绑定。
- `crates/auto-ui-tools/src/m4_checked_events.rs`（新增）：进程客户端——请求、子进程、回显身份核对、以发送字节重算 blake3 快照、命令与响应记录、按 `(组件, 原文)` 复用结果。
- `crates/auto-ui-tools/tests/m4_aace_component_event_arguments.rs`、无头替身 `tests/m4_aace_component_event_arguments/harness/lib.rs` 与 `scripts/m4_prepare_event_harness.sh`（预测试制备）。
- `Cargo.lock`：对同级检出同步两条依赖边（`a2r-std → chrono`、`sha2 0.10.9`），零版本变化，之后始终 `--locked` 构建。
- `docs/specs/runtime/native-codegen-semantics.md`：SD-01 段「原生组件事件的 AACE 受检实参（UI-291）」。

## 输入、采用与身份

- 变基到 `auto-ui/master@0cc98677` 后：实现 `e5e897d2`（原 `89529c66`）、修复 `5edaca1e`（原 `787351bc`，复审 F-01），`git range-diff` 两者与变基前逐字节等价。
- 生产方：`/home/zpm/.codex/worktrees/ui-291-producer/auto-lang`（`aace-dev@80670887db`，含 1450 `3282820921`），工具 `target/debug/examples/m4-checked-events`，Gen1 以 `prepare-gen1` 制备，身份 compiler `7a07eaf493d7883854101c3d192385d116b4ba43c62df9136d75676114950dd5`、package `7582693d8cb3b79ad25e729b2ee04e3ca9d611ced9e9a150f3bc70bfdf364764`、checker `m4ce-event/1`。
- UI 构建的同级只读依赖：auto-lang `86254dedd7`（主线，`auto-parser` 所需的 `auto_ape`）、auto-parser `c72274ca`、auto-web `f5ea253`、auto-down `c4c9e89`。
- 启用配置：`M4_AACE_EVENTS=1`、`M4CE_TOOL`、`M4CE_GEN1`、`M4CE_IDENTITY`（均绝对路径）、`M4_EVENTS_HARNESS`（`m4_prepare_event_harness.sh` 的输出目录），可选 `M4CE_STATE_ROOT`。

## 验证结果（变基后 `bee5d285`，干净树，Spark Linux ARM64，开工时全机无其他构建或测试）

| 模块/实际范围 | 结果与执行/排除计数 | 制备/构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `m4_aace_component_event_arguments`，启用，真实生产方（`--nocapture --test-threads=4`） | 10 通过 / 0 排除 | 含于墙钟（约 22s 重编译） | 含于墙钟 | 9.74s | 每例内建临时目录随用例删除 | 32.04s |
| 同上，未启用 | 10 通过，其中 9 例报告跳过、默认路径对照 1 例执行 | 复用 | — | 0.07s | — | 0.49s |
| `auto-ui-compiler --lib` | 1228 通过 / 2 既有 ignored | 含于墙钟 | — | 1.24s | — | 8.86s |
| `plan284_native_bindings` | 5 通过 | 复用 | — | 0.05s | — | 4.49s |
| `auto-ui-tools --lib m4_checked_events` | 2 通过 / 286 未选 | 含于墙钟 | — | 0.00s | — | 16.85s |
| `auto-ui-dialect --lib` | 89 通过 | 复用 | — | 0.01s | — | 4.00s |

无头替身制备 `m4_prepare_event_harness.sh`：0.074～0.084s。测试体内不构建任何前置件，只调用已制备工具，并对生成组件执行 `rustc`（计划声明的集成验证通道）。

新用例逐例实测（单独 `--exact`，含制备与清理，debug）：

| 用例 | 行为与判据 | 实测秒 | 结果 / ≤10s |
|---|---|---|---|
| `v02_checked_arguments_compile_and_run` | 7 个带实参发送全部来自受检结果；组件编译（rustc 0.21～0.26s）并运行：分支、具名输入 `2024-02-02`、遮蔽局部 `local`、末次循环 `idx=5`、`hits=6`；探针证明每个实参每次发射求值一次、条件只走选中分支 | 5.80～5.83 | 通过 / 是 |
| `v01_source_identity_binds_every_send` | 生产方报告免进程重放得同一代码；错源、删绑定、换实参文本均拒绝且不发布 | 5.71～5.83 | 通过 / 是 |
| `v03_reject_compound_string_argument` | `"a" + "b"` 由 UI 拒绝并带实参区间（生产方退出 0） | 5.52～5.57 | 通过 / 是 |
| `v03_reject_swapped_argument_types` | `source.type-mismatch`（typecheck），生产方退出 2 | 3.95 | 通过 / 是 |
| `v03_reject_wrong_argument_count` | `source.age.component-event`（domain） | 3.75～3.78 | 通过 / 是 |
| `v03_reject_unknown_name` | `type.member`（typecheck，`.nosuch`） | 2.69～2.71 | 通过 / 是 |
| `v03_reject_unknown_message` | `type.member`（`.NoSuch`） | 2.68 | 通过 / 是 |
| `v03_reject_view_loop_variable_with_author_range` | 视图层循环变量 `bind.unresolved`（`cell`） | 1.04～1.06 | 通过 / 是 |
| `default_path_without_opt_in_keeps_the_legacy_emission` | 默认路径保留原有字符串改写产物 | 0.08～0.09 | 通过 / 是 |
| `v03_missing_or_refusing_producer_fails_without_fallback` | 缺工具、生产方拒绝均失败且不起进程 | 0.007 | 通过 / 是 |

另：`checked_events` 单元 6/6（12 种异己/过期响应、拒绝透传、绑定反例）。复审（独立 reviewer 子代理，独立上下文）在自备的位移、CRLF、非 ASCII、多 widget、嵌套视图、转义引号等反例下复核来源绑定与拒绝，见[复审](../reviews/plan-291.md)。首轮复审发现 F-01（复合 `str` 表达式被当作字面量，生成组件 rustc E0369），修复 `5edaca1e` 后聚焦复审通过；修复前红灯记录保留。

共享结构消费者 `auto-ui-tools --features linux-x11 --lib`（`808a8d9b` 基线对照，变基前 `89529c66` 上测）：270 通过 / 14 失败 / 4 ignored（11.10s），基线 268 / 14 / 4；13 个失败两边完全相同（交付、路径闭包、代码编辑器用例，本案未触及），另各有 1 个只在全量并行时失败、单独运行 3/3 通过。该套件不在计划 §6 合入门内，如实记录，不作为通过依据。改动文件无新增警告。

## 保留职责、未验与边界

- UI 侧保留：控件事件是否合法、具名输入的值注入（运行时先写当前输入文本再派发，处理器臂读取）、消息路由、Rust 所有权与目标类型表示。仅在显式启用时移除 `convert_param_value_access` 与 `rewrite_if_event_arg` 对事件实参的字符串推断；无生产调用方启用。
- 未验：真实 iced 窗口渲染（替身只复刻 `on_click` 构建期求值与输入注入两条契约）；视图层 `for` 循环变量（生产方 `bind.unresolved`）；闭包槽 `$event`；处理器体语句（如 `let cell = Cell(…)`）与处理器形参转发；`mouse-area` `onmousemove` 显式实参在受检生成中被拒绝而非发射；Windows/Aunix。
- 复审非阻塞观察（`payload-type` 守卫无判别用例、缓存命中跳过身份复核、每检状态目录删除使跨代过期不触发等）见复审，交 1454 联合冻结时核对。
