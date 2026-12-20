---
plan_id: PLAN-285
status: archived
feature_name: "M3.5 Spark A2R API 等待适配与双应用编译验收"
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md, docs/specs/runtime/linux-a2r-app-package.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/tools, auto-ui/compiler]
current_step: 6
total_steps: 6
---

# PLAN-285 · M3.5 Spark A2R API 等待适配与双应用编译验收

## 0. 变更摘要

本案负责 Explorer 和 Config 共用的 API 客户端、等待函数和后端接线，并对两款未经修改的真实应用做最终编译验收。完成条件为两款均通过原生发射、离线检查和实际链接，并验证关键调用确实执行。保留 Launcher 作为已通过样本。

## 1. 目标

消除合法端点的缺失符号、参数和返回类型错误。验收分别给出 Explorer 与 Config 的可复建 ARM64 程序、依赖身份及仍需产品方接手的运行条件。独立窗与 RQ 真窗、安装态、Aunix 和 Windows 各自验收。

## 2. 架构方案

从工程选择的 API 合同与实际实现派生前端调用和等待函数，复用现有合并后端或既定 HTTP 适配。同步调用、已完成值和真正异步操作沿用各自契约。沿用 `emit_a2r_linux_crate_with_emitter` 的 auto、rust-ui、checked-a2r 路由。

## 3. 技术栈

Spark Linux ARM64，Rust，auto-ui-tools、auto-ui-compiler、auto-api-gen 和现有运行时。修改限 auto-ui。产品、语言仓和后端作为同版消费者或依赖。新增外部协议需另行确认。

## 4. 需求分析与背景调查

[S5b](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s5b) 与 [Spark 原生整包设计 §7.2](../../design/autoui/m3-linux-runtime-and-delivery.md#m35-native) 给出交付边界。遵守[原生生成语义](../../specs/runtime/native-codegen-semantics.md)及[整包规范 §3、§6、§7](../../specs/runtime/linux-a2r-app-package.md)。基线为 auto-ui `a257c045`、auto-lang `05360e463`、auto-down `48cd962f`、Explorer `9324b65a`（同级 auto-get `0b49579e`）、Config `ffb8f9ba` 的 `auto/`、Launcher `326fd8b3`。开工时核对实际采用版本、工作树、锁文件及传递依赖，分清基线和新结果。

- 依赖 [UI-283](283-m35-spark-a2r-controls-and-keyboard.md) 的真实控件与事件、[UI-284](284-m35-spark-a2r-store-and-value-binding.md) 的接收者和类型，以及 [PLAN-1413](../../../../auto-lang/docs/plans/1413-m35-spark-a2r-app-backend-stdlib.md) 的可复建后端。T-01 可先只读核查，修改共用生成器须等 UI-284 合入。最终验收要采用三案实现及对应合同，逐项列出未关闭的前置条件。
- [UI-282 报告](../../reports/plan-282.md) 中 Explorer、Config 的 emit 都返回 0，check 分别有 196、334 个错误。Config 的 181 条找不到函数诊断包含 `__auto_wait_*`，另有 E0061、E0599、E0605 等。按签名和调用点重新核实，不能按报错数量推断端点个数。Launcher 已链接。
- [Explorer 验证脚本](../../../../auto-explorer/tests/verify_spark_files.py) 的 A2R 分支发射后删除工程并固定报 blocked。[Config 验证脚本](../../../../auto-os-config/tests/verify_spark_settings.py) 的 `run_x11_mode` 直接返回旧的 if 解析错误。两者均不能证明当前编译状态。本案用公开发射器和 Cargo 直接验证，后续产品仓再接真窗。
- [Config pac.at](../../../../auto-os-config/auto/pac.at) 声明外部后端，同一产品另有[本地 API](../../../../auto-os-config/auto/src/back/api.at)。`crates/auto-ui-tools/src/rust_ui.rs::parse_api_module` 优先读本地 src/back，再读 back。核对 [UI-179](179-native-rust-waits-and-child-callbacks.md) 已验的合并标量 ABI 与 API 等待，不把 VM 外部项目约定直接移植进原生生成器。

## 5. 详细设计

1. 从 `compile_rust_ui_app` 经 `extract_api_imports_from_ast`、`register_api_typed_fns_for`、`parse_api_module` 到 `generate_api_client`，记录声明来源、参数名与顺序、前端和实现类型、返回值、执行方式、最终定义。逐项核 `merged_route_a_impl`、`merged_absorb`、`generate_merged_api_client` 与 `generate_http_endpoint` 实际命中。保留伴随模块和后端文件变更导致的重新生成。
2. 在 `crates/auto-ui-compiler/src/ui_gen/rust.rs::awaited_api_call`、`ast_expr_to_rust` 与工具端统一已导入端点的调用签名。处理零参、多参、String 与借用、整数宽度、布尔、记录、List 和失败分支。每次等待对应一次真实调用，参数按原顺序仅求值一次。保留同名非 API 调用。缺定义、参数不符、转译失败或无合法实现保持可诊断，禁止按函数名造空壳、默认成功或改走其他后端。
3. 核 [Explorer 文件与下载入口](../../../../auto-explorer/src/back/api.at) 及 downloads 伴随模块，Config 的 `system_info`、`fetchModulesRaw`、`setCellText(body,path,i,col,v)` 和 `termSpawn/termRows/termFree`。追踪 Term.engine_* 的真实提供方。存在既有原生绑定则按其 ABI 接线，若没有可用实现，明确缺少的符号、所属仓和复现，保持本案未通过。不得启动真实用户服务、改写源码或伪造下载、终端结果。
4. 明确显式 checked-a2r 对不支持输入继续拒绝，auto 只在既有原因上回退。核 UI-282 已扩展的实际条件与整包规范 §6 的历史差异。只在两款均通过后更新计划索引与 S5b 编译状态，分别移交产品仓独立窗和 RQ 的真实验证。

### 规范增量

- SD-01 · 修改 `docs/specs/runtime/native-codegen-semantics.md`，在现有本地后端选择与 HTTP 合同下写明等待符号与实现签名、一致的错误行为及未支持边界。AC-01、02。
- SD-02 · 修改 `docs/specs/runtime/linux-a2r-app-package.md` §6，按受检代码校准 auto 回退范围，区分发射、检查、链接和产品运行的证据。AC-03、04。

## 6. 测试设计

全部待执行。在 UI 专树构建 `cargo build --locked --offline -p auto-ui-tools --features linux-x11 --bin emit-aunix-a2r-app`。同组真实检出 auto-lang、auto-down，与产品所需兄弟仓。核对工具、源码、依赖和锁文件，记录 AUTO_VM_MERGE 等选路输入。默认入口保持原配置。以下命令每次在新的 D 目录运行，环境沿用受检 Spark 配置。

### V-01 · 原样工程与负控

APP 为原始项目绝对路径，ID 分别取 auto-explorer 的 `explorer`、auto-os-config/auto 的 `config`、auto-launcher 的 `launcher`。先以 MODE=auto 复现，再对 Explorer 和 Config 用 MODE=rust-ui 明确核对选择。每一步检查退出码，失败保留本轮输出，继续其他独立样本。工作期间可只运行到定位失败的阶段。

```bash
set -euo pipefail
mkdir -p "$D"
target/debug/emit-aunix-a2r-app emit --project "$APP" --app-id "$ID" \
  --workspace "$PWD" --package-target spark-arm64-dev --emitter "$MODE" \
  --out-crate "$D/app" --json-out "$D/emit.json"
cargo check --offline --manifest-path "$D/app/Cargo.toml" --target-dir "$D/target" \
  --message-format=json > "$D/check.jsonl"
cargo build --locked --offline --manifest-path "$D/app/Cargo.toml" \
  --target-dir "$D/target" --bin "autonix-$ID"
readelf -h "$D/target/debug/autonix-$ID"
sha256sum "$D/app/src/main.rs" "$D/app/Cargo.lock" "$D/target/debug/autonix-$ID"
```

核 `emit.json` 的 app_id、package_target、emitter、arch、source_sha256、a2r_lib_rs_sha256，对应真实编译输入与本次链接的 ELF64 AArch64。不得复用旧可执行文件。以不支持的多单元输入显式选 checked-a2r，断言拒绝且无 RustUi 回退。对照 UI-271 已验的 checked-a2r 样本。另以独立夹具改变后端一项返回值，重发射后观察实际运行值改变，验证无陈旧产物。

### V-02 · 调用与失败语义

- 缩例从源码通过真实生成器编译运行。用两次顺序等待、非对称整数与中文文本、记录成员读取和失败分支，观察调用顺序、次数、返回值和副作用。错误参数、未导入方法、缺实现、转译失败分别核诊断，禁止把全部调用当成同步默认值。
- Explorer 在隔离根列目录并读回实际文件，缺 AUTO_GET_DAEMON 时走原有失败路径。Config 用隔离输入核 `setCellText` 只改指定行列，`fetchModulesRaw` 和 `system_info` 的记录与错误路径可区分。针对 term* 核真实链接来源与可控生命周期，缺提供方即阻断。外部依赖用已有本地测试服务或显式失败路径，不能以调用未触达证明成功。

### V-03 · 回归

在新建 `crates/auto-ui-tools/tests/plan285_native_api.rs` 及现有测试模块落实上述探针。运行 `cargo test --locked --offline -p auto-ui-compiler --lib`、`cargo test --locked --offline -p auto-ui-tools --features linux-x11 --lib`、同包同特性 `--test plan271_spark_a2r_package --test plan283_native_controls --test plan284_native_bindings --test plan285_native_api`。逐名对照 [UI-282 历史失败](../../reviews/plan-282.md)，受影响项必须解决，其他失败保留归因和未通过状态。独立复审后在冻结组合核对三款工程与实际二进制，保留警告与首败。

## 7. 验收标准

- AC-01 · work · V-02 的端点、参数、接收值和等待包装器逐一匹配，实际实现与来源可追踪。
- AC-02 · work · V-02 真实调用、错误和负控符合预期，无重复调用或被吃掉的失败。
- AC-03 · work · V-01 中 Explorer、Config 分别通过 auto 及 rust-ui 发射、check、build 和 ELF 核验。Launcher 的 auto 构建仍通过。任一环节失败均保持开放。
- AC-04 · review · 独立检查前置版本与残留诊断、V-01 反控、V-03 和 SD-01、02，核未改产品与生成物。
- AC-05 · merge · 冻结组合复核通过，规范和编译状态与实测一致，报告分别列出产品真窗接手条件，归档并守卫清理。

## 8. 执行步骤

实施获批后，在 `~/.codex/worktrees/ui-285/auto-ui`（`codex/ui-285`）开唯一专树，同组依赖用真实检出，不建链接。主检出只做计划簿记。登记 `~/autostack/plan-artifacts/plan-285/auto-ui/`，每轮独立子目录。记录工具和输入哈希、实际执行与排除、首败、重放、退出码及各段耗时。归档按仓规先核路径、守卫、材料归属和留存，再清理。

- [x] T-01 · work · 按 §4 核前置和真实 API 声明，按 V-01 建双应用基线，标记调用与提供方，优先确认 Term.engine_*。AC-01。
- [x] T-02 · work · 接 T-01 和 UI-284，修 `rust_ui.rs` 的端点识别、类型和真实委派，核 V-02。AC-01。
- [x] T-03 · work · 接 T-02，在 `awaited_api_call` 等调用点同步等待与失败行为，执行 V-02 正反例。AC-02。
- [x] T-04 · work · 接 T-03 并采用 PLAN-1413，按 V-01、03 复测三款，逐项归类余错，未通过则退回归属步骤或记录前置阻断。AC-03。
- [x] T-05 · review · 接 T-04，独立复核并写 `docs/reviews/plan-285.md`。AC-04。
- [x] T-06 · merge · 接 T-05，冻结复验，落两项规范和 `docs/reports/plan-285.md`，交接产品方，归档清理。AC-05。

## 9. 复审记录

2026-12-20 · stage: new · r1 · outcome: pass · 只完成规划，未开树或执行检查。next: work，获准后可先核依赖与提供方。应用 A2R 独立窗及 RQ 仍待产品方实际执行。
2026-12-20 · stage: work/review/merge · r2 · outcome: pass · 实施提交 `0cff70ea`，独立复审 `PASS`（0 阻断项，见 `docs/reviews/plan-285.md`），SD-01/SD-02 合入提交 `77e4c17f`；V-01 冻结五样本（Explorer/Config `auto` 与 `rust-ui` 逐字节一致，Launcher `auto` 无回归）均离线构建并链接出 ELF64 DYN AArch64 PIE；V-02 真实运行探针与 V-03 回归（`auto-ui-compiler` 1207/1207、`plan271` 4/4、`plan283` 5/5、`plan284` 5/5、`plan285` 5/5、`tools --lib` 0 新增回归）全过。交付报告见 `docs/reports/plan-285.md`。已归档；独立窗/RQ 真窗与 `AUTO_GET_DAEMON`、`libautoterm_engine.so` 部署交各产品仓验收。

## 10. 待澄清事项

UI 工具负责人在 T-01 查明本地 API 和外部项目在实际原生路径的选取，以及 Config 终端提供方。若需要新增服务、改变运行协议或修改产品，带首个缺失符号、签名、现有约束和最小重现提出独立决策。未解决前不能签 AC-03。
