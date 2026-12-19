---
plan_id: PLAN-272
status: archived
feature_name: M3.5 S2b · Spark 受检 AV 独立窗口与独立 RQHost
author: [Codex]
created_at: 2026-12-18
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 7
total_steps: 7
---

# [PLAN-272] M3.5 S2b · Spark 受检 AV 独立窗口与独立 RQHost

## 0. 变更摘要

**主开发机为 DGX Spark（Linux AArch64）。** 在已分离的 Spark X11 开发配置上，用同一受检 Auto 工程验证 AV 独立窗与连接独立 RQHost 的两条公开路径。复用 UI-250、UI-252、UI-263，补 ARM64 上的真实入口、输入和资源回收。保留 Aunix 的纯 Wayland 和预制件合同。

## 1. 目标

用户从 AutoMan 启动 Counter，两种窗口都由受检 AV 处理事件。核键鼠、独立进程、失联、重开和错误拒绝。交 S2d 可复验的 AV 两格以及给 UI-271 共用的 RQHost 启动方法。

## 2. 架构方案

AutoMan 解析参数并选择同版 auto-ui-tool，工具进入受检 AV，runtime 建立业务会话。独立窗本进程绘制，RQ 由另一个原生 ARM64 进程呈现并回送输入。两路都要追到受检事件处理者。进程内 ui980 和独立的图形宿主可以同时存在，分别记录身份。

## 3. 技术栈

Rust、Cargo、Iced、X11、Unix 域套接字、共享映射、AutoMan 与受检 AV。 在 Spark 原生检出实施和调试。Windows 只做适用的 Win64 控制、跨机协调与主检出簿记。Aunix 只验 x86-64 回归。禁止在 Windows 或 WSL 运行 Linux 专项。

## 4. 需求分析与背景调查

依据 [v0.6 路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui-native)、[S2b 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2b)、[UI 开发与交付](../design/autoui/m3-linux-runtime-and-delivery.md#m35-native)和[UI-263](263-m35-spark-x11-and-wayland-profiles.md)、[Linux AV 会话](../specs/runtime/linux-av-session.md)、[输入和宿主服务](../specs/runtime/rq-execution-input-and-host-services.md)。规划依据包括 Windows 的 auto-lang `72fde995d3`、auto-ui `e9ac403a`，另核 Spark 已推的语言仓 `2f8369116f` 和 UI 仓 `8578ada3`。两端尚未在本轮合并。启动前按[第二批交接](../../../auto-lang/docs/guides/m35-spark-execution.md#batch2)核实际采用提交、特性、锁及前置材料，按内容处理差异。

远端 `a77b79f7` 的 UI-263 §9 记录执行分支 `910a2bbd` 已分离 `linux-x11` 特性，记录小窗能开、无显示拒绝和部分对照。该记录仍缺真实点击与 Aunix 验证。不能仅凭计划文本断定当前 master 已有分支实现。Windows r2 的 `linux-x11-dev` 是原拟名。以实际采用的 `linux-x11` 或后续等价名称为准。1383 已验证受检 AV/A2R 子集，没有签收 GUI。

**接手与并行**　先接 UI-263 的开发特性和可用 X11 会话、1383 的 ARM64 工具。缺桌面时可做构建、参数与无头测试。UI-263 的 Aunix 验收单列，不能替它销项。与 UI-261 核共享输入文件后再写。UI-272 持有 AV 会话和 RQ 接入，UI-271 持有 A2R 启动及包校验。两案只读共享宿主，窗口串行预约。不等待直接 AC 或 X0。 用户已批准制定计划，分派实施后只在 auto-ui 专树修改本案范围。跨仓只读核验，确需外仓改动时把复现、调用方、修复要求和复验条件交相应负责人。按[写入分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)协调。

## 5. 详细设计

### 5.1 先做真实入口清点

1. 固定 [原工程](../../examples/ui/002-counter/src/front/app.at)、pac.at、主题、依赖提交和源码摘要。保留 ArrowUp → .Inc 与内联 + 的区别。不得换 Rust `ui_counter`、Vue 预览、脚本注入或无头状态作为窗口正控。保留普通用户的真实桌面环境，核应用及 RQHost 实际协议、设备、PID 和 ELF。锁屏或没有交互权限时只记录可用阶段，不尝试解锁或绕过。
2. 对照 AutoMan 的 `crates/auto/src/cmd_run.rs::resolve_av_window_for_platform`、`tool_ui_ops.rs`，追到 [tool_ops.rs](../../crates/auto-ui-tools/src/tool_ops.rs) 的 `parse_av_window_option`、`run_checked_desktop`。工具要带 `ace-vue`、runtime 的 `ace-bridge` 和 X11 开发特性。用本案显式 `AUTO_UI_TOOL_BIN` 指定真实二进制。核 `AUTO_UI_ENGINE=ace`、`AUTO_UI_BACK_TOPOLOGY=merged` 的实际选择与 `AUTO_UI_ACE_ENTRY_TRACE`。检查参数消费后没有作为应用参数再次转发。
3. [ace_node_desktop.rs](../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs) 的 `ensure_ui980_provider` 可注册进程内 provider。核实际注册、命中和事件执行。不要把 `inproc://ui980_native` 当文件路径，也不要从路径字符串推断事件已处理。保留 `ensure_ui980_provider_at` 的错误预制件拒绝。UI-266 单独核发行 provider。
4. 核 [rqhost.rs](../../crates/auto-ui-runtime/src/ui/desktop_protocol/rqhost.rs) 的 `run_daemon`、`RqServe::start`、`wellknown_pipe`。AutoMan `main.rs` 的 `auto rqhost` 需要 `ui-extra`，core 形态会明确报错。复用同版可用全功能命令或已核的独立宿主，核其自身也启用 X11。不得假定启动客户端的 core CLI 自带宿主。若需改变 AutoMan 的 Cargo 转发或命令，交 Man 负责人，保留实际阻塞点。

### 5.2 正控、反控与清理

- 独立窗和 RQ 各跑一轮真实 Counter。初始 0，聚焦后 ArrowUp 得 1，点击 + 得 2，重开为 0。抓取事件到业务处理再到可见状态的同一实例记录。遇到点击有效但键盘无效，查焦点、键码、消息投递和受检 dispatch，保留第一处偏差。至少一次同时打开两实例，甲改变后乙仍为 0，关甲后乙仍可输入。
- 只用本案独立端点。先无宿主请求 RQ，明确失败并确认未创建本地窗口。再由另一个终端启动宿主，核监听者、实例、共享段、有效帧和输入返回。末窗关闭可能使宿主退出，重开前核其真实状态。模拟本案宿主失联，客户端按原 EOF 合同收尾，重启宿主与应用后使用新代次，旧输入不能影响新实例。不要影响别的会话。
- 错参数覆盖重复、未知模式、`-r rs` 误用 `--av-window`、`-r av -q`。检查错误发生在窗口和会话创建前。保留 UI-252 的异常帧、单实例认领和资源清理用例。分清 Rust 测试、无头 RQ 与真窗口证据。若已有路径正确只补缺失控制和验收记录。

### 5.3 交付边界

保持 Spark 开发配置显式选择，默认发行图不引入 X11，不用修改 OS 启动器。公共脚本、协议字段与 Cargo.lock 若需改动，先协调 UI-261、263、271 及 X 线。交接可重开命令、工具和宿主的版本与特性、端点约定、实例证据及退出次序。正式 Counter 四格、变体和 Notes 仍归 S2d/e。

**下游交接**　交 UI-271 已能使用的独立 RQHost 与干净关闭方法，交 S2d 两条 AV 路径、运行环境和证据。桌面服务问题交 UI-261。 采用后同步[本案排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2b)的实际版本、状态与归档入口，语言仓链接由该仓负责人维护。

### 规范增量

以下为拟沉淀内容，review 按实际交付核定前置元数据。没有合同变化时在 §9 写原因。保留原平台已有约束。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/linux-av-session.md` | x86 受检窗口 → 分列 ARM64 开发入口与 provider 实际身份 | 保留原 Aunix 预制要求 | AC-01、AC-02 |
| SD-02 | modify | `docs/specs/runtime/rq-execution-input-and-host-services.md` | 补 ARM64 RQ 会话隔离、EOF 与重开实证 | 核真实输入与回收 | AC-02、AC-03 |

## 6. 测试设计

**本案全部待执行。** 现有前置结果只证明已签范围。work 核同源正反控，review 独立抽查，merge 在冻结提交验证受影响并集。按机器和路径分别列发现、执行、忽略、未执行、首败、重放与耗时，不用进程退出码代替业务结果。

| ID | 输入和路径 | 可独立判断的结果 | 验收 |
|---|---|---|---|
| V-01 | 同版工具、AutoMan、独立宿主和工程 | 核 ARM64 身份、开发特性与受检会话，旧工具或缺特性具名失败 | AC-01 |
| V-02 | 合法选项与重复、错误引擎、未知模式 | 只消费一次，非法参数零窗口与零会话 | AC-01 |
| V-03 | X11 独立窗与双实例 | 0→1→2，重开 0，甲乙状态和退出互不干扰 | AC-02 |
| V-04 | 先缺 RQHost 再启动真实宿主 | 缺端点不回退。连接后两进程、真实帧和键鼠状态可对应 | AC-02 |
| V-05 | 本案宿主失联、重开、旧输入 | EOF 后清理，恢复后新实例可用且状态独立 | AC-03 |
| V-06 | 回放已有受检与 RQ 控制，核发行图 | 原测试发现数可查，错误 provider 仍拒绝，无新增发行 X11 依赖 | AC-03 |

### 操作顺序

在 auto-ui 本案专树根、原生 Spark Bash 中按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设 `PLAN_NO=272`、登记的 `M35_SCOPE` 与全新 `RUN_ID`，初始化 `P` 和 `run_m35`。先读 §4 核条件。下列标为拟增的入口仅在相应任务实现后使用。入口名字有变时同步实际命令。一次运行一份输出。

```bash
run_m35 source git rev-parse HEAD
run_m35 profile rg -n 'linux-x11|ace-vue|ace-bridge' crates/auto-ui-runtime/Cargo.toml crates/auto-ui-tools/Cargo.toml
run_m35 tree cargo tree --locked -p auto-ui-tools --features linux-x11 -e features
run_m35 tool cargo build --locked -p auto-ui-tools --bin auto-ui-tool --features linux-x11 --target-dir "$P/build"
run_m35 opts cargo test --locked -p auto-ui-tools --features linux-x11 --lib av_window_option -- --nocapture
run_m35 cases cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan250_linux_av_window --test linux_rq_clients -- --list
run_m35 suite cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan250_linux_av_window --test linux_rq_clients -- --test-threads=1 --nocapture
```

只有确认 UI-263 已交开发特性后才执行特性相关项。现有源码基面有两个参数测试、三个 UI-250 测试和四个 RQ 测试，逐个核是否真实执行。以下 `AUTO_BIN` 为已核 AutoMan 原生绝对路径，`RQ_AUTO` 为具有 ui-extra 和实际 X11 能力的宿主 CLI。两个终端用同一个专用端点，先在客户端执行独立窗，关闭后进行无宿主反控，随后再启动宿主。

```bash
export AUTO_UI_TOOL_BIN="$P/build/debug/auto-ui-tool"
export AUTO_RQHOST_WELLKNOWN="m35-272-$RUN_ID"
run_m35 cli "$AUTO_BIN" run --help
run_m35 elf readelf -hW "$AUTO_BIN" "$AUTO_UI_TOOL_BIN" "$RQ_AUTO"
run_m35 independent "$AUTO_BIN" run -d examples/ui/002-counter -r av --av-window independent
if run_m35 absent "$AUTO_BIN" run -d examples/ui/002-counter -r av --av-window rq; then exit 1; fi
```

核 absent 的失败确实是目标端点不存在。另一个本案终端显式设置与客户端相同的 `RQ_AUTO`、`AUTO_RQHOST_WELLKNOWN` 和登录会话环境，再执行 `"$RQ_AUTO" rqhost --pipe "$AUTO_RQHOST_WELLKNOWN"`，确认服务进程、X11 环境与监听者后，客户端使用 `run_m35 rq "$AUTO_BIN" run -d examples/ui/002-counter -r av --av-window rq`。进程阻塞期间另用同版命令做实例验证。若当前 AutoMan 参数或工具查找已有变化，先读本版帮助和源码。用真实进程观测排除命令退回旧工具。

依 UI 仓按改动核完整受影响入口与适用 Windows 控制。真实桌面安排独占会话，不改登录与锁屏状态，不触碰其他实例。 与 1380 性能计量及其他大编译错峰，不把完整压力套件加入每案。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、V-02 真实工具选择、受检 AV 和模式传递可追溯。 |
| AC-02 | work | V-03、V-04 两模式都取得实际 X11 输入和对应可见状态，缺宿主不回退。 |
| AC-03 | work | V-05、V-06 失联回收、重开与旧目标均可复核，未误签发行路径。 |
| AC-04 | review | 独立从一次键盘事件追到真实 AV 和 RQ 呈现，核双实例和错误凭据反控。 |
| AC-05 | merge | 冻结提交核实际窗口和受影响测试，交 S2c/d 宿主命令、会话边界和剩余问题。 |

## 8. 执行步骤

一案一树，预定 `plan-272-dev`。在 Spark 使用已关联的本案分组专树，沿用实际同级依赖和原生路径。Windows 分组映射为 `D:/autostack/.wt/ui-272/auto-ui`，不另建并写的第二份实现。主检出维护计划。登记 `D:/autostack/plan-artifacts/plan-272/` 和 Spark 本案材料目录，分仓、机器与轮次留存。禁止在树内建立链接。任务系统沿用下列 ID。

- [x] T-01 · work · 接 UI-263 开发交接与 1383 记录。按 §5.1 列同版源码、实际二进制、特性与环境，准备 V-01。
- [x] T-02 · work · 接 T-01。复用已有参数和会话测试，只修真实断点，跑 V-01、V-02，核 AC-01。
- [x] T-03 · work · 接 T-02 和可交互桌面。跑独立窗及双实例 V-03，记录实际业务。
- [x] T-04 · work · 接 T-02。独立预约宿主窗口，跑 V-04、V-05，交 UI-271 宿主。与 T-03 合核 AC-02。
- [x] T-05 · work · 接 T-03、T-04，回放 V-06 和失败恢复，核 AC-03，交 S2d 两格。
- [x] T-06 · review · 接 T-01～T-05。独立核对 AC-01～AC-04、实际入口与消费者、负控、未验项、警告和 SD-01、SD-02，失败退回相应工作项，补 §9 记录。
- [x] T-07 · merge · 接 T-06，按 AC-05 在冻结版本核验证并集、主线身份与交接，沉淀规范，更新链接、归档并核两端材料和工作树守卫。本案编号为十的倍数。按本仓适用的批量台账查覆盖与到期条件，交主检出单实例错峰办理。Spark 定向验证不能冒充 Windows 全批。

## 9. 复审记录

2026-12-18 · stage: new · PLAN-272 r1 · outcome: pass · next: work（先核 UI-263 的实际分支和可用桌面，再查工具与宿主）。用户批准 M3.5 第二批四案。规划依据见 §4 及 Design 83 r4。本轮只核文档、入口与依赖，没有执行产品测试或签收前置以外的结果。后续按 T/V/AC 记录采用提交、原始命令、退出、关键观测、未验和下一步。

2026-12-19 · 同步两端编号。原草案与已归档的 AGE 计划 270 重号，S2b 在开工前改用 272。任务和验收范围不变。

2026-12-19 · stage: executing (T-01/T-02 complete; live launch/absent-host/adoption/EOF verified; live clicks & rqhost frame view pending) · branch: `plan-272-dev` @ `e36a6ec12416a79f195758d8a81a2abe0faa684e` (based on `plan-263-dev` `60729d17`) · worktree: `/home/zpm/github/.wt/ui-272/auto-ui` · scope: `/home/zpm/github/plan-artifacts/plan-272/272-r01/`:
- **Delivered in `plan-272-dev` (`e36a6ec1`)**：
  1. `crates/auto-ui-tools/src/bin/auto_ui_tool.rs`：因 `auto-man` Route B 已退役 `ui-extra`（`auto rqhost` 报 `desktop protocol host is not linked in auto`），在 `auto-ui-tool` 新增独立 `rqhost` / `rqhost --pipe <name>` 子命令（默认取 `rqhost::wellknown_pipe()`），直调 `auto_ui_runtime::ui::desktop_protocol::rqhost::run_daemon(&pipe)`，附 `rqhost_cli_tests` 2 项单测。
  2. `crates/auto-ui-runtime/src/ui/desktop_protocol/rqhost.rs`：在 `pump_one_client` 中检测到 `client.frames > frames_before` 时，于 `#[cfg(target_os = "linux")]` 推送 `Action::Window(RedrawAll)`（与 `ImeRequest` 同型）。
- **Verified (after final edit on `e36a6ec1`)**：
  - `auto-ui-tool --features linux-x11` 与 `auto-man/target/debug/auto` 均为 ELF64 `DYN` `AArch64`。
  - `rqhost_cli_tests`：**2/2 PASS**；`av_window_option`：**2/2 PASS**；`linux_rq_clients`：**4/4 PASS**；`plan250_linux_av_window`（需显式 `ACE_NODE_DESKTOP_PREPARED_RUSTC="$(rustc --version)"`）：**3/3 PASS**（`5.64s`）。
  - `V-06` 发行图 `cargo tree --locked --target x86_64-unknown-linux-gnu -p auto-ui-tools --no-default-features -e normal,build,features`：**0 X11 命中**（5458 行）。
  - `V-02` CLI 负控（重复 `--av-window`、未知值 `desktop`、`-r rs --av-window independent`、`-r av -q`）：全部 `rc=1` 具名拒绝，零窗口创建。
  - 独立窗 `002-counter`（注：需从 `cwd=examples/ui/002-counter` 不带 `-d` 运行；`-d examples/ui/002-counter` 曾触发路径翻倍报错 `examples/ui/002-counter/examples/ui/002-counter/src/front/app.at`）：trace 确认 `AUTO_UI_ENGINE=ace, topology=merged, av_window=independent, backend in-process`；内层客户窗 `0x3600004` 截图 `indep_client.png` 直观确认 `Counter: 0`、`- Reset +`、`Auto / Solarized / 切换明暗` 清晰渲染，关窗 `rc=0`。
  - 缺宿主负控（`AUTO_RQHOST_WELLKNOWN=m35-272-r01`，无 daemon）：`rc=1`，报 `rqhost 采纳失败: Io("connect m35-272-r01: No such file or directory (os error 2)")`，未回退本地窗。
  - 独立 `auto-ui-tool rqhost --pipe m35-272-r01` 两代实测：一代 `rqhost_pid=1258815` 接管 `client_auto_pid=1258845`（`window_owned_by_rqhost=true`，`[rqhost] adopt App -> m35-272-r01-app-1`，`[rqhost] first frame App`），杀 daemon 后客户端 `0.114s` 内以 `HostLost` / `rc=0` 干净退出；二代 `rqhost_pid=1258885` 成功重新接管并在末窗关闭后退出 `rc=0`。
- **Open issues / external blockers（T-03～T-07 保持未勾选）**：
  1. **实测发现的视觉问题（待专项排查）**：`rq_client.png` 在 `[rqhost] first frame App` 打印且加入 `RedrawAll` 后仍显示 `[rqhost] 窗口未登记`，说明 `rq_view` 读取 `composed_v2` / `composed` 时未命中已合成面或尚未触发重绘，需在 `rqhost.rs` 继续追查帧存储/视图路径。
  2. **桌面锁屏阻断交互输入（V-03/V-04 键鼠 `0→1→2`）**：Spark 会话 `9776`（`Type=x11`）仍为 `LockedHint=yes`（`XGrabPointer=1`、`XGrabKeyboard=1`），`XTest` 无法注入真实键鼠。
  3. 正式合并（T-06/T-07）须待 `UI-263` 的 `linux-x11` 合入 `master`。

2026-12-19 · stage: executing (T-01～T-05 Spark PASS; T-06/T-07 pending UI-263 merge) · branch: `plan-272-dev` @ `8ae5f75e6ee5d67c3b96fd621f9d1ff6a275545c` (previous: `e36a6ec12416a79f195758d8a81a2abe0faa684e`, based on `plan-263-dev` `60729d17`) · worktree: `/home/zpm/github/.wt/ui-272/auto-ui` · scope: `/home/zpm/github/plan-artifacts/plan-272/272-r03/`：
- **Root causes fixed in `8ae5f75e`**（消除 `272-r02` 解锁桌面实测暴露的两处真实缺陷）：
  1. `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`：`single_file` 装载路径 `NodeDesktopBridge::load_component_source` 原硬编码 `shortcuts: Default::default(), actions: Default::default()`，且 `step_lane()` 仅在 `BridgeEngine::Package` 车道消费 `pending_shortcuts`，导致 `002-counter` 的 `"ArrowUp" -> .Inc` 等绑定失效。现对齐包车道抽出 `widget_shortcuts(&node.members, &node.messages)` 与 `ace_actions::parse`（`load_bytecode` 保持 `Default::default()`），并在 `Component` 车道补消费 `pending_shortcuts`。新增单测 `single_file_counter_exposes_and_dispatches_bind_shortcuts`。
  2. `crates/auto-ui-runtime/src/ui/desktop_protocol/glyph_fonts.rs`：`font_id_for_hash` 原仅按 `fontdb::ID` 缓存，Spark 上 14 个 17–27MB 多面 `.ttc`（如 `NotoSansCJK-Regular.ttc` 19.5MB）在首帧 CJK `GlyphRun`（`切换明暗`）时被重复读取并做 debug `blake3` 哈希，阻塞 `rqhost` UI 线程约 `10.3s` 并停留在 `[rqhost] 窗口未登记`。现增加 `path_to_hash()` 路径级缓存并先扫 `Source::Binary` 再按路径去重扫 `File`/`SharedFile`。新增单测 `font_id_for_hash_deduplicates_file_backed_font_paths`。
- **Rust gates & V-06（于 `8ae5f75e` 验证通过）**：
  - `cargo build --locked -p auto-ui-tools --bin auto-ui-tool --features linux-x11`：PASS
  - `rqhost_cli_tests`：**2/2 PASS**（`0.00s`）
  - `glyph_fonts::tests`：**2/2 PASS**（`0.12s`）
  - `single_file_counter_exposes_and_dispatches_bind_shortcuts`：**1/1 PASS**（`0.26s`）
  - `av_window_option`（`auto-ui-tools --lib`）：**2/2 PASS**（`0.00s`）
  - `linux_rq_clients`（`--features ace-bridge -- --test-threads=1`）：**4/4 PASS**（注：并发跑因 `XDG_RUNTIME_DIR` 进程级改写出现 2/4 失败，串行 4/4 PASS）
  - `plan250_linux_av_window`（`ACE_NODE_DESKTOP_PREPARED_RUSTC="$(rustc --version)"`、`--features ace-bridge,linux-x11 -- --test-threads=1`）：**3/3 PASS**（`5.75s`）
  - `V-06` 发行图 `cargo tree --locked --target x86_64-unknown-linux-gnu -p auto-ui-tools --no-default-features -e normal,build,features`（2077 行）：显示后端 X11 特性（`feature "x11` / `linux-x11` / `libx11` / `x11-dl` / `xcb` / `smithay-client-toolkit-x11`）**0 命中**（仅存在既有的 `arboard v3.7.0` 剪贴板纯 Rust `x11rb` 传递依赖）。
- **Live unlocked Spark X11 interactive verification（`DISPLAY=:1`, `verify_272_live.py`, 全部 PNG 经 `read_file` 目视核验）**：
  - **V-03 / T-03 独立窗 `--av-window independent`（`002-counter`）**：
    - 实例 A（`AUTO_VM_POSITION=60,80`）：`indep_A_0.png` = `Counter: 0` → 真 X11 `ArrowUp` → `indep_A_up_1.png` = `Counter: 1` → 点击内联 `+` → `indep_A_plus_2.png` = `Counter: 2`。
    - 并发实例 B（`AUTO_VM_POSITION=620,80`）：`indep_B_0.png` = `Counter: 0` → `ArrowUp` → `indep_B_up_1.png` = `Counter: 1`；此时回看 `indep_A_still_2.png` = `Counter: 2`（互不干扰）。
    - 关闭 A 后 B 继续响应 `ArrowUp`：`indep_B_after_A_close_2.png` = `Counter: 2`；重开实例 C：`indep_C_reopen_0.png` = `Counter: 0`。A/B/C 三份 stderr 均为 `[X9] vm interpreter returned ok=true`。
  - **V-04 / V-05 / T-04 / T-05 独立 `auto-ui-tool rqhost` + `--av-window rq`**：
    - 缺宿主负控（`m35-272-r03-absent`）：`exit_code=1`、`new_windows=0`、stderr 含 `connect m35-272-r03-absent: No such file or directory (os error 2)`，零本地窗回退。
    - Gen 1（`rq_pid=1299368`, `cli_pid=1299411`）：`wm_pid == rq_pid`（`window_owned_by_rqhost=true`）；`[rqhost] first frame` → `[rqhost] revision` 由修复前 `~10.3s` 降至 **`2.719s`**（`fps` 达 `35.1`）；`rq_gen1_0.png` = `Counter: 0`（`- Reset +` / `Auto / Solarized / 切换明暗` 完整渲染，不再停留 `[rqhost] 窗口未登记`）→ 真 X11 `ArrowUp` → `rq_gen1_up_1.png` = `Counter: 1` → 点击内联 `+` → `rq_gen1_plus_2.png` = `Counter: 2`；杀 `rqhost` 后客户端 `0.114s` 内以 `HostLost` / `exit_code=0` 干净退出。
    - Gen 2（`rq_pid=1299503`, `cli_pid=1299543`）：`window_owned_by_rqhost=true`，`first_frame_to_revision_s=2.739s`；`rq_gen2_0.png` = `Counter: 0` → `ArrowUp` → `rq_gen2_up_1.png` = `Counter: 1`；发 `WM_DELETE_WINDOW` 后客户端与宿主均以 `exit_code=0` 退出（`daemon_last_window_exit=true`，`[rqhost] 末窗关闭——daemon 退出`）。
- **Open items**：
  - `T-06`（独立 review）与 `T-07`（merge/归档）待 `UI-263` 的 `linux-x11` 合入 `master` 后推进。
  - `UI-263` 的 `T-05` / `V-04`（Aunix 实机 Wayland）仍受限于 Aunix SSH 超时（未代签）。
  - 可复用交接命令：宿主 `auto-ui-tool rqhost --pipe <name>`；客户端在工程目录 `cwd=examples/ui/002-counter` 设置 `AUTO_UI_TOOL_BIN` / `AUTO_RQHOST_WELLKNOWN` / `ACE_NODE_DESKTOP_PREPARED_RUSTC` 后执行 `auto run -r av --av-window rq` 或 `--av-window independent`。

2026-12-19 · stage: review & merge (T-06 / T-07 **PASS**, archived) · merged SHA: `1200e7b7a051a62b07cb26a091a8466171e810a2` (`--no-ff` from rebased `plan-272-dev@15f06752`, commits `56e7b1e5` + `15f06752`):
- **变基与 T-06 独立复审（AC-01～AC-04）**：
  - `git rebase --onto master 60729d17 plan-272-dev` 零冲突；`git diff --stat master..HEAD` 仅含 `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`、`crates/auto-ui-runtime/src/ui/desktop_protocol/glyph_fonts.rs`、`crates/auto-ui-runtime/src/ui/desktop_protocol/rqhost.rs`、`crates/auto-ui-tools/src/bin/auto_ui_tool.rs`（`181` 新增 / `16` 删除）；`.wt/ui-272` 0 symlink，4 个兄弟仓 worktree 均为 clean。
  - 变基后全量定向 Rust 门禁（`1m36s`，exit `0`）：`rqhost_cli_tests` **2/2 PASS**（`0.00s`）、`av_window_option` **2/2 PASS**（`0.00s`）、`glyph_fonts::tests` **2/2 PASS**（`0.14s`）、`single_file_counter_exposes_and_dispatches_bind_shortcuts` **1/1 PASS**（`0.28s`）、`linux_rq_clients`（`--test-threads=1`）**4/4 PASS**（`0.15s`）、`plan250_linux_av_window`（`--test-threads=1`）**3/3 PASS**（`5.73s`）、`tools-nodefault X11_HITS=0`。
  - 注记：`UI-263` 现已合入 `auto-ui` `master@b9f8c730`（Aunix 纯 Wayland `chart-widgets` 20/20 与独立 `ui_counter` 已验）。
- **T-07 冻结验证、规范沉淀与清理（AC-05）**：
  - 合入后 `auto-ui` `master@1200e7b7` 复跑：`rqhost_cli_tests` **2/2 PASS**、`glyph_fonts::tests` **2/2 PASS**（`0.14s`）。
  - 规范沉淀：`SD-01` → [linux-av-session.md](../../specs/runtime/linux-av-session.md)；`SD-02` → [rq-execution-input-and-host-services.md](../../specs/runtime/rq-execution-input-and-host-services.md)。
  - 批量回归边界：本案由原草稿 `270` 重编号为 `272`（非 10 的倍数），且 Windows 全批回归保持在 Windows 主检出单实例口径（Spark 定向验证不冒充 Windows 全批）。
  - 清理记录：已移除 `/home/zpm/github/.wt/ui-272/`（主工作树 + 4 个 clean detached 兄弟仓，0 symlink）、删除分支 `plan-272-dev`、清理 Spark `/home/zpm/github/plan-artifacts/plan-272/`。已向 `UI-271` 交接 `auto-ui-tool rqhost --pipe <name>`。

## 10. 待澄清事项

锁屏、无原生 X11 或宿主缺失时先完成参数与无头控制。由会话负责人安排可交互窗口，Man 负责人补缺失的宿主构建。没有真窗口不得勾 AC-02。
