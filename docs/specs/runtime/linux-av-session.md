# Linux 受检 AV 会话与窗口接缝（PLAN-250 / B02）

> **状态**：已合入并实机验证（2026-12-17，[PLAN-250](../../plans/archive/250-m3-linux-av-window.md)）。
> **适用范围**：`x86_64-unknown-linux-gnu`（Aunix 26.05 + COSMIC / Wayland）；承接 [UI-249](linux-entry-and-packaging-decision.md) B01 决策，覆盖受检 AV 开发会话的交叉准备、独立窗（`independent`）、独立 RQ 交接（`rq`）与显式拒绝边界。

## 1. 公开入口与参数解析边界

- 公开命令经 AutoMan 委托至受检工具桥（`tool_ops::run_checked_desktop` -> `auto-ui-tool`）：
  - `AUTO_UI_ENGINE=ace`、`AUTO_UI_BACK_TOPOLOGY=merged`。
  - Linux AV 会话支持 `--av-window independent|rq`（默认 `independent`）；解析后仅消费于宿主会话配置，**不透传**给应用参数。
- 拒绝边界（`tool_ops::tests` 2/2）：
  - 非 Linux 平台、非 AV（如 `-r rs`）、重复 `--av-window`、未知值一律具名拒绝。
  - `-r av -q` 保持既定契约拒绝（不隐式进入 RQ）。

## 2. 预制 `ui980` Provider 身份核验

- 构建期通过 `scripts/prepare_autoui_linux.py`（`--checked-av`）与 `examples/prepare_ui980_target.rs` 在独立目录生成 `auto-ui-tool` 与 `ui980` 共享/静态库及 `f0-build-stamp.txt`。
- 运行期要求显式提供：
  - `ACE_NODE_DESKTOP_ROOT`：预制 provider 根目录；
  - `ACE_NODE_DESKTOP_PREPARED_RUSTC`：与 `f0-build-stamp.txt` 一致的 `rustc --version`（本轮实测为 `rustc 1.98.0 (88d9e12ae 2026-08-18)`）。
- 缺件、空工件、损坏工件或版本身份不匹配在 UI 副作用前具名拒绝（`v01_prepared_ui980_provider_refuses_empty_missing_and_corrupted_artifacts`），**禁止**在目标机现场调用 `rustc`/`cargo` 编译或回退至历史 `plan-153` 默认缓存目录。

## 3. 两种窗口承载方式

| 模式 | 选择参数 | 运行路径 | Aunix 实机实证（COSMIC / Wayland） |
|---|---|---|---|
| 本地独立窗（默认） | `--av-window independent` | `run_checked_desktop` -> `run_node_desktop_window`（`in-process` 后端，16ms 有界驱动拍） | 窗口 `'计数器'` 注册至 COSMIC 合成器，交互后 `Counter: 0 -> Counter: 2`，关窗清理并重开回 `0` |
| 独立 RQ 宿主 | `--av-window rq` | `ClientTarget::Rqhost`，经 `$XDG_RUNTIME_DIR/autoos-rq/autodesk-rqhost.sock` 采纳至活动 `rqhost` | 窗口 `'计数器'` 由 `auto-rqhost` 呈现，实机指针点击 `(693, 238)` x2 推进 `Counter: 0 -> Counter: 2`，关窗触发 `[rqhost-client] host lost -> exit（exit-on-EOF 策略档）` 正常退出；活动宿主下重开恢复 `Counter: 0` |

- **失败关闭（Fail-Closed）**：选择 `--av-window rq` 但宿主套接字不存在或无人监听时，明确返回 `connect autodesk-rqhost`（`No such file` / `Connection refused`）并以非零失败退出，**禁止**静默回退到本地独立窗口（`v04_checked_av_rq_unreachable_endpoint_refuses_without_local_window` 与 Aunix 实机复核一致）。
- **`auto-ace` 不自动孵化 `rqhost`**：当独立 `rqhost` 因“末窗关闭——daemon 退出”结束后，再次以 `--av-window rq` 启动需先存在活动 `rqhost`。

## 4. 验证门禁索引

- 专项回归：`plan250_linux_av_window`（3/3，需 `ACE_NODE_DESKTOP_PREPARED_RUSTC`）、`ace_node_desktop` `p980_node_desktop_*`（8/8，需 `ace_node_desktop_window --prep-only` 与 `ace_hello_window --prep-only --provider p980_nd_bytelen`）、`tool_ops::tests`（2/2）。
- 实机边界：`x86_64-unknown-linux-gnu` 上确认 `libwayland-client`/`libxkbcommon`/`libGL`/`libfontconfig` 动态库解析与 Wayland 会话交互；`auto-ui-tools` 中既有 `run_vm::plan1134_launcher_tests::topology_selection_is_explicit_and_named` 在 `auto-ui` `master@a1c54d2e` 亦同现失败（`run_vm.rs:2051`，未受 PLAN-250 改动影响）。

## 5. Spark ARM64 X11 开发入口与独立 `rqhost`（PLAN-272 SD-01，2026-12-19）

- **开发构建与运行边界**：DGX Spark（`aarch64-unknown-linux-gnu`）开发期显式启用 `--features linux-x11` 构建 `auto-ui-tool`，走进程内 `inproc://ui980_native` 注册；Aunix x86-64 发行与预制 `ui980` 校验边界（`ensure_ui980_provider_at` 错件拒绝）保持不变。
- **单文件 `bind` 快捷键**：`crates/auto-ui-runtime/src/ui/ace_node_desktop.rs` 在 `NodeDesktopBridge::load_component_source` 对齐包车道抽出 `widget_shortcuts(&node.members, &node.messages)` 与 `ace_actions::parse`，并在 `Component` 车道消费 `pending_shortcuts`（恢复 `002-counter` 的 `"ArrowUp" -> .Inc` 等键盘绑定）。
- **独立宿主子命令**：因 `auto-man` Route B 已退役 `ui-extra`，`auto-ui-tool` 新增独立 `rqhost [--pipe <name>]` 子命令（默认 `rqhost::wellknown_pipe()`），直调 `auto_ui_runtime::ui::desktop_protocol::rqhost::run_daemon(&pipe)`，供 `UI-271` 与 S2d 复用；客户端以 `AUTO_RQHOST_WELLKNOWN` 指定独立端点，缺宿主时 fail-closed 不回退本地窗。
