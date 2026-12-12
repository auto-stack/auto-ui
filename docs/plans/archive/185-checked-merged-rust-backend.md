---
plan_id: PLAN-185
status: archived
feature_name: 受检桌面合并会话接入 Rust 后端
author: [codex]
created_at: 2026-12-11
updated_at: 2026-12-12
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [PLAN-182, PLAN-183, PLAN-184, auto-lang/PLAN-1329, auto-lang/PLAN-1332]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-185 受检桌面合并会话接入 Rust 后端

## 0. 变更摘要

合并拓扑识别产品已有的 Rust 后端声明。复用 AutoWeb 的受检源码装配、端点和标准库实现，桌面进程直接执行生成的路由。

## 1. 目标

解除 [OS-062](../../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md) 的 Notes Windows 同源阻断。保持 Notes 源码、严格装配和既有公开语言 ABI。

## 2. 架构方案

AutoWeb 从与现有服务相同的源快照、装配和端点合同生成进程内产物。AutoUI 的合并会话按已有 `api: "rust"` 选择该产物，通过私有版本化边界传递请求及响应。显式声明 Rust 时，准备失败产生启动诊断。无 Rust 声明的 AV 会话沿用现有后端。

## 3. 技术栈

AutoWeb 受检 Rust 生成，Axum 路由，AutoUI 合并会话，Windows DLL 与 Linux ELF 共享库。

## 4. 需求分析与背景调查

Notes 的 API 与伴生单元使用 JSON、SQLite、环境变量、时间、文件系统和 HTTP。现有 AV 合并会话在绑定报告 `unknown module auto`。Native Rust 后端以原源码通过对应装配。时钟要保留完整毫秒值，SQLite 要保留多连接与事务。PLAN-182、183 的上传和文件响应是这条入口的回归门。

候选基础为 AutoUI `d5c01953`、AutoWeb `ca116d5`、AutoLang 装配组 `482013b152`。改面限 AutoUI 和 AutoWeb。Notes 的业务文件与组合 gitlink 不属于本计划。

## 5. 详细设计

1. 进程内产物沿用 AutoWeb 的严格生成和实际业务实现。生成时拒绝 lenient/scaffold、装配错误、过时输入以及配置不支持的后端能力。
2. 保留应用会话及 API 授权门。请求携带方法、路径、查询、头及原始字节。文件字节分块读取，响应关闭时释放资源。路由为原有端点，桌面启动合并模式时不绑定 TCP。
3. 新产物使用私有版本化边界，跨边界内存由原分配方回收。校验边界版本与产物来源。现有 HTTP 服务、上传和文件验收合同继续有效。

### 规范增量

SD-01 修改受检桌面合并会话的实现契约，路径为 `crates/auto-ui-tools/src/run_vm.rs` 和 `crates/auto-ui-runtime/src/native_proxy/`。已有 Rust 声明能驱动进程内 Rust 路由，以 AC-01 至 AC-04 确认。公开 Notes 与语言合同无需新增条目。

## 6. 测试设计

Windows、Linux 以同一最小 pac 工程运行真实请求，以错误模块、非法装配及不合规产物为负例。端点验证 JSON 假值、SQLite 回滚和双连接、环境变量、完整毫秒时间、出站 HTTP 的状态、上传字节与文件 Range/HEAD。检查进程不存在合并后端 TCP listener。运行已存在的 AV 专项与 Notes Windows 原版 ACE 回归。

## 7. 验收标准

- AC-01 两端实际加载同一份最小受检源码的原生后端，验证标准库成功、失败和事务路径。
- AC-02 两端文件/上传响应与既有服务约定一致。未声明原生 Rust 的会话继续通过 AV 专项。
- AC-03 严格装配的负例在启动前拒绝，进程内派发无 TCP listener。
- AC-04 Windows Notes 同源 ACE 回归复测，日志记录产品源码与工具链提交。

## 8. 执行步骤

- [x] T-01 固化实际阻断、后端声明与标准库当前能力。
- [x] T-02 在 AutoWeb 接入共享的进程内路由生成与构建。
- [x] T-03 在 AutoUI 接入合并会话及有界响应读取。
- [x] T-04 执行 Windows/Linux 最小复现、负例与 Windows Notes 同源回归。
- [x] T-05 独立复审，合入并回填 OS-062。

## 9. 复审记录

- `stage: new` · `PLAN-185 r1` · `outcome: pass` · `next: work`。复现为 `unknown module auto`，用户授权独立立项补齐受检标准库。执行树为 `ui-185/auto-ui` 和 `ui-185/auto-web`。

### 2026-12-11 / work 候选验证

- AutoWeb `7a03561` 和 AutoUI `ac6f2f9e` 接通了合并桌面的受检 Rust 后端。AutoWeb `c0534d2` 保证普通非委托端点实际运行译出的业务体，AutoUI `c5896238` 将资源路由绑定到生成时的合同。各候选留在独立实施树。
- Linux 同源 Notes API 生成并编成共享库，独立 Cargo 构建 54.46 秒。真实 ACE 桌面进程越过后端标准库绑定，随后在前端 F0 提供者停于 Windows 目标与 Linux 主机 ABI 不匹配。Windows 原版 ACE 第一轮 1 过、2 次达到 240 秒超时。两轮均未通过产品验收。
- Linux 最小复现依次核对了环境变量、JSON 真值、SQLite 两连接和回滚、完整时间戳、上传字节、文件 Range 和 HEAD。出站 HTTP 进入既有同步 Bearer facade 后触发 Tokio 嵌套运行时保护。该根因交 [AutoLang PLAN-1332](../../../../auto-lang/docs/plans/archive/1332-synchronous-bearer-runtime-boundary.md)，保留原同步签名和通用内核拒绝行为。
- 证据目录为 `plan-artifacts/plan-062/auto-os/notes-followup/`，对应 `linux-plan185-notes-backend-build.log`、`linux-plan185-notes-replay.log`、`windows-plan185-merged-ace.log` 和 `linux-plan185-minimal-strict.log`。

- Linux 最终最小复现配 AutoLang `5a793455e7` 已通过。AV 既有套件 9 过、1 败，失败是 017-chat 在当前语法 profile 拒绝 `pub`。已用 PLAN-185 前的 SDK 与 AutoUI 原树单跑该用例，得到同一诊断与 span，详见 `linux-plan185-av-demo-baseline.log`。

- Windows 与 Linux 的同一最小 API 已全过。Windows 证据为 `windows-plan1332-current.log`，Linux 为 `linux-plan1332-embedded-minimal.log`。Windows 原版 Notes 已用预热的固定编译缓存开始复跑。产品门及独立复审仍待完成。

### 2026-12-11 / T-04 冻结

- AutoUI 实施 `8e8b2c3e` 将命名脚本动作绑定到当前可用控件，并分别核对入队、当前帧接收及等待收口。Windows 混合脚本实窗记录两次 `Increment:Ok`，带未完成命名动作的提前关窗返回非零。纯旧脚本的极早手动关窗控制曾在等待进程退出时超时。
- AutoWeb `3393b82` 对受检合并桌面的 Stream 端点在准备时具名拒绝。AutoUI 最小复现 `0add3f51` 与 AutoLang PLAN-1332 已归档实现组合，Windows/Linux 两端均通过标准库、出站 HTTP、文件和上传、严格装配和 `GET /api/stream` 的负例。已有 AV 套件结果为 9/10，唯一失败已按原工具同位置重现。
- Notes `2cb1986` 保持 `565cb09` 的业务源，最终 Windows 同源 ACE 全套通过 3/3，830.035 秒。覆盖新建、编辑、显式保存、双实例重开搜索、确认坏写 `SaveDraft` 终态及报告失败、SQLite 保旧、旧数据迁移和 VM 拒绝。原窗口内交互预算维持，外层启动预算容纳严格源码装配和 Cargo。
- 证据见 `windows-plan185-final-named-actions{.log,-inputs.txt}`、`windows-plan185-named-action-control-window.log`、`{windows,linux}-plan185-stream-guard.log`。命名动作和启动流拒绝的限定独立复核通过，最终复审仍待执行。

### 2026-12-11 / 最终复审与修订

- 独立复审绑定 AutoUI `0add3f51` 和 AutoWeb `3393b82`，结论为 **needs_fix**。现存 HTTP 进程可能被合并生成的收据错误复用，规范需补充实际边界，新增探针的耗时需按准备、运行和清理核对。详见 [独立复审](../../reviews/185-checked-merged-rust-backend-review.md)。
- AutoWeb `2798b5c` 为合并库写独立收据。旧 HTTP 收据走原来的源码、装配和锁校验。同源合并保持既有 HTTP 收据，改源后会拒绝旧服务。Windows/Linux 实际加载的双端复现均通过改源后拒绝 HTTP 复用，具体同源反例的短用例另跑。Windows 实窗控件脚本的稳定态对照记录为混合 0、待执行关窗 1、旧脚本关窗 0。
- AutoUI 已将运行时选择、流式启动拒绝、进程内释放和收据边界写入 [包车道规范](../../specs/runtime/ace-package-widgets.md)。Windows 复现准备 30.989 秒，运行 1.336 秒。Linux 复现准备 27.747 秒，运行 1.451 秒。完整探针保留为集成证据，独立复审的短用例与依赖门仍待收口。

### 2026-12-12 / r2 Rebase、修复与终审归档

- 上游 `auto-lang/PLAN-1329` 已合入 `auto-lang/master`（`8976c2d30c`），`PLAN-181` 已合入 `auto-ui/master`（`61d5bb16`）。`ui-185/auto-web` rebase 至 `master`（`8254ff1`）并追加修复 `dab82d5`（`generate_merged_rs` 同步声明 `__auto_api_scope`、`__auto_web_provider` 与 `rust_sidecar` 模块）；`ui-185/auto-ui` rebase 至 `61d5bb16` 并与 `PLAN-1327` 对齐（`4633e7fd`，request-scoped `Host` 与 `HostJob::Network`）。
- 最终双端复测：
  - `auto-web`（`dab82d5`）：`cargo test --offline --locked -p auto-web --lib api_gen -- --test-threads=2` 在 Windows MSVC（31.22s）与 WSL2 `AutoOS-062-Linux`（258.93s）双端均通过 57 项（0 failed, 1 ignored，含 `merged_receipts_preserve_only_fresh_http_reuse`、`scoped_api_generation_preserves_helpers_imports_and_resource_adapters` 与 `merged_rs_declares_scope_provider_and_sidecar_modules`）。
  - `auto-ui`（`4633e7fd`）：Windows MSVC 与 WSL2 `AutoOS-062-Linux` 的 `av_backend` 均通过 12/13（仅既有 `017-chat` `pub` 拒绝 `span 323..326`），`native_proxy` 通过，`merged_rust_backend_probe` 编译通过；Linux `auto-ui-tools --lib` 编译通过且 `linux_executable_publication_rejects_corrupt_images`（1/1）通过；Windows `native_backend_build_publishes_its_image_and_rejects_stale_success`（1/1）与 `parse_env_script_supports_send_variants_and_rejects_malformed` 通过。
- 独立复审 r2 已在 [独立复审](../../reviews/185-checked-merged-rust-backend-review.md) 收口确认，准予合入并归档。

## 10. 待澄清事项

暂无待用户裁定事项。
