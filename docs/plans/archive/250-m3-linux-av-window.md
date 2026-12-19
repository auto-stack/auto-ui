---
plan_id: PLAN-250
status: archived
feature_name: M3 W2 B02 Linux AV 独立窗与受检会话交接
author: [Codex]
created_at: 2026-12-16
updated_at: 2026-12-17
plan_revision: 1
supersedes_spec_components: []
new_spec_components: [docs/specs/runtime/linux-av-session.md]
touched_goals: []
affects: [auto-ui-tools, auto-ui-runtime]
current_step: 7
total_steps: 7
---

# [PLAN-250] M3 W2 B02 · Linux AV 独立窗与受检会话交接

## 0. 变更摘要

开发者在 Aunix 打开受检 Auto 工程，能用键盘和鼠标操作真实窗口、修改源码、重新运行。另向独立 RQHost 提供同一 AV 会话的帧和输入接缝。用户本轮授权详细设计、协调与立项。此稿未执行实施、构建或产品验收。

## 1. 目标

- 在专用 Aunix x86-64 COSMIC/Wayland 用 `auto run -r av` 运行 Counter。动态模块、事件处理、画面、关闭和重开可核实。
- 显式选择 RQ 时保留同一受检 AV 执行路径，交 B04 连接。缺省窗口、受检前后端拓扑、非法参数拒绝及 Windows 现有行为保持。
- B06 验输入法和文件服务，B07 验公开入口组合，C02/C03 验安装态应用。此计划不交付 A2R 包、桌面会话嵌载或其他仓的 CLI。

## 2. 架构方案

AutoMan 交付受检运行请求 → `tool_ops::run_checked_desktop` → `run_vm_ui_flow` 与子会话 → `run_ace_entry_file` → `NodeDesktopBridge` → AV 模型、事件与视图。独立窗继续进入 `run_node_desktop_window`。Linux RQ 在本地窗口创建之前选择 B04 适配器，输出首次绘制所需状态，接收带实例和代次的事件。切换窗口承载方式不得重新解释应用。

## 3. 技术栈

Windows x64 构建，Rust 目标 `x86_64-unknown-linux-gnu`，Zig 链接目标 `x86_64-linux-gnu.2.42`，Aunix 上的 ui980 GNU 共享库、Iced、Wayland。沿用[UI-249 交叉构建与 ABI 约定](../../specs/runtime/linux-entry-and-packaging-decision.md)，不在 Windows 或 WSL 跑 Linux 测试。

## 4. 需求分析与背景调查

- 依据 [W2 分工](../../../../auto-lang/docs/design/strategy/v06-m3-wave2.md)、[Design 78](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#m3-wave2)、[B01 §4～8](../../specs/runtime/linux-entry-and-packaging-decision.md)、[本仓 Linux 设计](../../design/autoui/m3-linux-runtime-and-delivery.md)。B01/UI-249 已归档，起草基面 `4182ae25`。开工重核实际四仓基面、工具特性和设备。
- [历史准备脚本](../../../scripts/prepare_autoui_linux.py)的 `cargo_build_bin` 路径曾关闭工具默认特性，但 [受检工具](../../../crates/auto-ui-tools/src/tool_ops.rs)需要 `ace-vue`。PLAN-153 的窗口实测不能代替受检 AV。检查 [Cargo 特性](../../../crates/auto-ui-tools/Cargo.toml)、[运行入口](../../../crates/auto-ui-tools/src/run_vm.rs)、[会话与 provider](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs)。`ensure_ui980_provider` 未接预制身份时可能现场调用编译器。
- [现有 Counter 测试](../../../crates/auto-ui-runtime/tests/ace_node_desktop.rs)受 Windows 条件限制，typed 注入不覆盖真实输入。AutoMan 的 [plan005_av_ui_cli](../../../../auto-man/crates/auto/tests/plan005_av_ui_cli.rs) 可复用预期。
- B02 独占工具受检会话、工具特性和窗口接缝。B03 待交回共享文件后调整 guest。B04 独占 `desktop_protocol`，B05 由 AutoOS/AutoMan 维护公开 CLI。根据 [UI-252](252-m3-unix-rqhost.md) 先对齐调用端、输入和退出约定，B04 不必先完成实机联调。

## 5. 详细设计

1. **准备。** 显式选择受检功能，按目标裁剪平台依赖。由 Windows 在独立输出根准备工具和 ui980 目标库，核对源码指纹、目标 ABI、生成宿主、工具链、动态依赖和实际装载。沿用 `ACE_NODE_DESKTOP_ROOT` 与 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 的已准备路径，缺件或身份不符时记录原因并拒绝，不能退回现场编译。计划 153 的旧默认目录不得复用。
2. **独立窗。** 从工具请求核实相同工程根、入口和服务拓扑。建立会话后按 B01 的 16 ms 有界定时驱动检查输入、待完成结果和重绘，空闲时不忙等，关闭即取消定时。16 ms 描述驱动周期，帧时延另测。记录真实窗口、模型和可见文本。编辑后重启必须采用新源，首轮失败不能由旧缓存遮蔽。
3. **RQ 交接。** 提议 B05 只给 Linux AV 传 `--av-window rq`。在受检工具请求处理处验证并消费，防止透传成应用参数。默认、非法组合、重复值和其他平台按设计 §1。将首帧、输入回送、代次和停止通知对接 B04 客户端。接通前明确报告未就绪，禁止本地窗替代。B02 验调用端和消费端契约，B04 验真连接。
4. **关闭。** 停止派发，撤销已注册的回调与服务，回收窗口、会话和定时任务。失败退出、撤销后迟到输入、同应用重开与双实例隔离均需验证。主窗口关闭不能误关另一实例。

### 规范增量

SD-01 · 新增 `docs/specs/runtime/linux-av-session.md`。目前只有 B01 决策和 Windows 受检测试，交付后按实测记录 Linux AV 入口、provider 身份、独立窗、RQ 会话交接及拒绝行为，对应 AC-01～04。合入时另更新设计中的已验边界与计划登记，保留 B01 的历史决策。

## 6. 测试设计

所有 V 项未执行。`$P` 为登记的材料根，`$T` 为专用 Linux 目标上的对应独立目录，使用批准的测试账户与真实图形会话。每次选新输出目录，记录测试发现数、实际执行、条件排除、退出和清理。

- Windows 回归用 `cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop p980_node_desktop_counter_trajectory_and_two_instance_ratio -- --test-threads=1` 和同目标的 `p980_node_desktop_close_reopen_late_events`。按原测试说明准备 ui980。工具用 `cargo test -p auto-ui-tools --lib topology_selection_is_explicit_and_named`，核实际目标与非零发现。
- T-02 拟在 `scripts/prepare_autoui_linux.py` 增加受检准备选项。示意 `python scripts/prepare_autoui_linux.py --checked-av --out "$P/bundle" --work "$P/work" --sysroot "$P/sysroot" --host <测试机>`，所有目标目录固定在本计划树或登记根。T-02 冻结实际参数、输入树及 AutoMan 候选来源，不改主检出构建缓存。
- Aunix 上按准备清单设置工具、provider 和运行库，在测试工程目录执行 `env -u DISPLAY auto run -r av`，记录 `AUTO_UI_ACE_ENTRY_TRACE`、`AUTO_UI_EVIDENCE_PATH` 对应会话与实机观察。定时退出探针和不设自动退出的用户关窗分开验证。

| 用例 | 输入与入口 | 可区分的结果 |
|---|---|---|
| V-01 | 受检工具 + 预制 ui980，分别替换为无功能工具、缺库、错目标与旧身份 | 合法件实际装入，错误件具名拒绝，无 rustc 子进程或旧引擎。不可达 Wayland 单列非零失败 |
| V-02 | [最小 Counter](../../../examples/ui/ace-node-counter/src/front/app.at) 及 [002](../../../examples/ui/002-counter/src/front/app.at) | 最小样本核状态 0→1→0→0，双实例定向 2:1。002 用鼠标加、ArrowUp、ArrowDown、Home，模型与可见值 0→1→2→1→0，缩放后可继续交互 |
| V-03 | 独立副本改绑定文本、制造语法错误后修正，观察真实装载和重绘 | 新文本可见，坏源明确定位且无旧结果，修正后可重新进入。空闲不持续派发，关闭后无定时回调、会话和子进程残留 |
| V-04 | 以测试消费端接 AV 帧，回送事件、断连、迟到事件、重开 | 同一 AV 会话改变正确实例，新代次无串扰，无隐藏本地窗。非法窗口选择在创建宿主前拒绝。真 UDS 与公开入口留 B04/B07 |
| V-05 | 原有 Windows 两例、托管入口与 merged/split 条件 | 现有独立窗和拓扑不变，未运行、0 项或只跑旧工具均不能判通过 |

## 7. 验收标准

- AC-01（work，V-01）同版交叉工具与 provider 可追溯，正常准入与负例均有真实结果。
- AC-02（work，V-02、03）真实 Wayland 交互、重跑、定时与生命周期通过。
- AC-03（work，V-04）AV 帧与输入交接双向可验，拒绝、断连与代次边界成立。
- AC-04（work，V-05）Windows 受影响的既有行为和工具路由保持。
- AC-05（review）独立复核实际调用链、证据、零发现、条件排除、改动健康与 SD-01。
- AC-06（merge）冻结提交复核受影响验证，落主、规范、归档、材料与工作树清理可核。

## 8. 执行步骤

获准实施后使用 `D:/autostack/.wt/ui-250/auto-ui`、`plan-250-dev`，材料 `D:/autostack/plan-artifacts/plan-250/auto-ui/`。不建链接，移除前执行 `wt-guard.ps1` 并确认 clean。按 §6 记首次结果和复验，实际进度以本表为准。

- [✅] T-01 · work · 无前置。复核 `tool_ops.rs`、`run_vm.rs`、B01 与 B04/B05 接口，固定用例、工具和基线，复现 V-01 当前边界（AC-01、03）。
- [✅] T-02 · work · 依赖 T-01。更新准备脚本、工具特性与 `ensure_ui980_provider` 准入，交付 GNU 库及工具，完成 V-01 host 交叉准备与负控；待 Aunix 实机复核（AC-01）。
- [✅] T-03 · work · 依赖 T-02。在 `ace_node_desktop.rs` 验窗口、定时和重开，补 Linux 对应测试及真实键鼠，完成 V-02、03（AC-02）。
- [✅] T-04 · work · 依赖 T-01、T-03 与 B04 接口约定。接工具参数与 AV 客户端，在调用边界补独立正反例，完成 V-04（AC-03）。
- [✅] T-05 · work · 依赖 T-02～04。核两平台实际执行、首败与回收，完成 V-05，交付 B04/B07 入口并转交 B03 共享文件（AC-01～04）。
- [✅] T-06 · review · 依赖 T-05。独立核 V-01～05 与差异、格式、告警和遗漏，确认规范影响（AC-05）。
- [✅] T-07 · merge · 依赖 T-06。冻结受影响并集，落主后沉淀 SD-01、更新进度、归档并核清理（AC-06）。

## 9. 复审记录

- 2026-12-16 · stage: new | plan_id: PLAN-250 | plan_revision: 1 | outcome: pass | next: work（获准实施后从 T-01 开始）。已核 B01、源码、现有测试入口及分工。仅立项，所有 V 项及独立终审待执行。
- 2026-12-17 · stage: review & merge | outcome: pass | delivery_commit: `e994eb38b29d0b9d77d53c3d8e267deb5af277e1` | sd01: [linux-av-session.md](../../specs/runtime/linux-av-session.md) (`67e19433ef13186e5192de9b7fce893ffc6081a3`)
  - **Windows 冻结回归（`a45a10c1`，`ACE_NODE_DESKTOP_PREPARED_RUSTC="rustc 1.98.0 (88d9e12ae 2026-08-18)"`）**：
    - `cargo test -p auto-ui-runtime --features ace-bridge --test plan250_linux_av_window -- --test-threads=1`：3 passed, 0 failed (`5.82s`)。
    - `cargo test -p auto-ui-runtime --features ace-bridge --test ace_node_desktop p980_node_desktop -- --test-threads=1`（`--prep-only` 后）：8 passed, 0 failed (`0.68s`)。
    - `cargo test -p auto-ui-tools --lib tool_ops -- --test-threads=1`：2 passed, 0 failed (`0.00s`)。
    - **既有主干基线如实记录**：`cargo test -p auto-ui-tools --lib topology_selection_is_explicit_and_named` 在本仓未改动 `run_vm.rs` 的基线 `master@a1c54d2e` 亦以同一断言失败（`run_vm.rs:2051`: `split AutoVM back_proxy session must be retired`）；PLAN-250 未修改 `run_vm.rs`。
  - **Aunix 26.05 COSMIC/Wayland 实机验证（`d02test@192.168.29.142`, `WAYLAND_DISPLAY=wayland-1`, `rustc 1.98.0 (88d9e12ae 2026-08-18)`）**：
    - `--av-window independent`：COSMIC 顶层窗口 `'计数器'` (`4278190080`) 呈现，MCP `autoui_action press` 推进 `Counter: 0 -> Counter: 2`，重开归 `0`。
    - `--av-window rq`：未启动 `rqhost` 时具名失败关闭（`Connection refused` / `No such file`，无本地窗回退）；活动 `auto-rqhost` 下注册 COSMIC 窗口 `'计数器'`，VNC 指针点击 `(693, 238)` x2 推进 `Counter: 0 -> Counter: 2`，关窗触发 `[rqhost-client] host lost -> exit（exit-on-EOF 策略档）` 正常退出，重开归 `0`。
  - **材料清理（merge 即全删）**：删除 `D:/autostack/plan-artifacts/plan-250/`（1739 文件 / 361,393,078 字节），无未关闭持有；`wt-guard.ps1` 检查 clean 后移除 `.wt/ui-250` 工作树与 `plan-250-dev`。

## 10. 待澄清事项

T-01 由 B02 与 B04/B05 确认受检参数透传及消费点，按相同最小输入确认新参数只作用于 Linux AV。T-02 如交叉准备缺语言仓 provider 能力，列出首个失败、所需 ABI 和重放入口交语言仓，收到同版实物再签 AC-01。不以测试桩替代真实工具。
