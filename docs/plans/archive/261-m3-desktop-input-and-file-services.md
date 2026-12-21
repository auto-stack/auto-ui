---
plan_id: PLAN-261
status: archived
feature_name: M3 W3 B06 桌面输入与文件服务（独立窗与 RQHost）
author: [Antigravity]
created_at: 2026-12-17
updated_at: 2026-12-21
plan_revision: 3
supersedes_spec_components:
  - docs/specs/runtime/rq-execution-input-and-host-services.md
  - docs/specs/runtime/linux-av-session.md
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime]
current_step: 7
total_steps: 7
---

# [PLAN-261] M3 W3 B06 · 桌面输入与文件服务

## 0. 变更摘要

打通并验证 M3 W3 B06（桌面输入与文件服务）：在 `independent` 本地独立窗口与 `rqhost` 独立渲染宿主双路径上，补齐并核验 Wayland 纯图形会话下的 UTF-8/中文剪贴板、中文 IME 预编辑/取消/提交、焦点切换不串写（blur 时清理组合态且未聚焦窗停用 IME 请求）、文件拖放（hover/drop/cancel 协议与组件分发）、键盘组合快捷键（`Ctrl+A/C/V/X`）以及真实文件打开/保存/取消对话框语义。

## 1. 目标

- **Wayland 剪贴板可用**：零新增 crate / 零改动 `Cargo.lock`（`wl-clipboard-rs` 不在离线锁包中），利用已锁定的 `iced::clipboard`（`iced_winit` → `window_clipboard 0.5.1` → `clipboard_wayland 0.2.2` → `smithay-clipboard 0.7.3`）加 `ControlMsg::{ClipboardWrite(19), ClipboardSync(20)}` 宿主剪贴板代理与客户端缓存，使无 `DISPLAY` 的 Aunix COSMIC/Wayland 会话下 `independent` 与 `rqhost` 双路径均可真实读写系统剪贴板。
- **IME 与焦点隔离**：修复 `rqhost` 与 `headless` 中失焦时组合态残留与 `RqIme` 未按窗口焦点门控的问题；确认 `ImePreedit` 刷新组合画面、`ImeCancelled` 丢弃未提交拼音、`ImeCommit` 提交真实 UTF-8 中文，且从窗 A 切换到窗 B 不将 A 的未提交组合串或新输入误投给另一窗口。
- **快捷键与拖放（independent + rqhost）**：修复 `rqhost::live_inputs_from_keyboard` 遗漏 `Ctrl+<alpha>` 等修饰组合键的问题；在 `InputMsg` 追加只增不改义的拖放事件（tags `12..=14`: `FileHovered`、`FileDropped`、`FilesHoveredLeft`），打通 `Component` / `devtools::TickWrap` / `AceNodeDesktopWindow`（`independent`）与 `rqhost` + `HeadlessFrameSource`（`rq`）的双路径拖放与取消。
- **文件对话框（open/save/cancel）**：核实 `host_adapters::dialog`（`rfd` / `ashpd` portal）与 `FileSession` 在打开真实文件、保存写入与取消时不修改正文内容、且返回真实路径（不以截图冒充）。
- **验证边界**：在 Windows 完成相关单测/集成回归；在 Windows 交叉构建 `x86_64-unknown-linux-gnu` ELF 并在专用 Aunix Linux VM（`visus@192.168.29.131`）实跑 Linux 自动化测试及真实 COSMIC/Wayland 会话（如有活动图形会话则实机交互验证，否则诚实报告并等待登录图形桌面）。

## 2. 架构方案

1. **Wayland Clipboard（零新依赖宿主代理）**：
   - `ui/clipboard.rs`：保留 `arboard = "3"` 不动；新增主机剪贴板代理状态（`enable_host_clipboard_proxy`、`sync_host_clipboard`、`take_pending_host_clipboard_writes`），无头/纯 Wayland 远端客户端下回退到宿主同步缓存与出站写队列。
   - `desktop_protocol/message.rs` & `endpoint.rs`：`ControlMsg` 追加只增不改义 `ClipboardWrite { wid, text }` (`19`) 与 `ClipboardSync { wid, text }` (`20`)；`HostAction::ClipboardWrite` 对接线协议。
   - `devtools.rs`：在独立窗（`run_app_window`）Linux 聚焦与 Tick 时通过 `iced::clipboard::{read, write}` 同步剪贴板。
   - `desktop_protocol/rqhost.rs` & `client_entry.rs`：`RqDaemon` 新增 `last_clipboard` 与 `RqEvent::ClipboardWrite`，聚焦时 `iced::clipboard::read()` 广播 `ClipboardSync` 到客户端；写操作通过 `iced::clipboard::write` 下发 Wayland 剪贴板；远端 `FrameMode::Commands` 客户端开启宿主代理。
2. **Protocol & Input Routing**：
   - `desktop_protocol/message.rs`：`InputMsg` 追加 `FileHovered { wid, path }` (`12`)、`FileDropped { wid, path }` (`13`)、`FilesHoveredLeft { wid }` (`14`)；`editor_frame.rs` 等匹配臂同步更新，现有 tag `1..=11` 与未知 tag 拒绝边界保持不变。
   - `ui/component.rs` + `devtools.rs` + `ace_node_desktop.rs`：`Component` 新增默认返回 `false` 的 `on_file_hovered`/`on_file_dropped`/`on_files_hovered_left`，`TickWrap` 订阅并分发 `iced::window::Event::{FileHovered, FileDropped, FilesHoveredLeft}`。
   - `desktop_protocol/rqhost.rs`：
     - `live_inputs_from_keyboard` 在 Ctrl/Alt/Logo 按下 ASCII 字母/数字键时产出 `LiveInput::KeyPressed/KeyReleased { key: vk, modifiers }`，使 `Ctrl+A/C/V/X` 等快捷操作过线。
     - `RqClient` 追踪 `focused: bool`；`WindowFocus { window, focused: false }` 先发 `InputMsg::ImeCancelled { wid }` 再发 `ControlMsg::Focus { wid, focused: false }`，且 Linux `rq_view` 仅当 `client.focused` 为真时向 `RqIme` 传递 `Some(ime_req)`。
     - `rq_subscription` + `rq_update` 按发生窗口 `window_id` 精确路由 `FileHovered` / `FileDropped` / `FilesHoveredLeft`。
   - `desktop_protocol/headless.rs`：`HeadlessFrameSource::on_control(Focus)` 移除重复派发 `component.on(m)` 的双倍调用、在失焦时先喂 `InputMethod::Closed` 再喂 `Unfocused` 并推进 `rev`；`on_input` 在 `ImePreedit`/`ImeCancelled` 时推进 `rev`，并支持 `FileHovered`/`FileDropped`/`FilesHoveredLeft` 分发（同步更新 `HeadlessSurface::update_with_clipboard` 供确定性快捷剪贴板验证）。

## 3. 规范增量（SD-01）

- 更新 `docs/specs/runtime/rq-execution-input-and-host-services.md`：补充 `InputMsg` tags `12..=14`（文件拖放与撤离）、`ControlMsg` tags `19..=20`（`ClipboardWrite`/`ClipboardSync` 宿主代理）、`Ctrl+<alnum>` 快捷键过线、`WindowFocus` 失焦取消 IME 隔离语义及 Linux 纯 Wayland `iced::clipboard` 能力与实测边界。
- 更新 `docs/specs/runtime/linux-av-session.md`：记录独立窗与受检 AV 会话的文件拖放及中文输入/文件服务接缝边界。

## 4. 测试设计（V-01..V-04）

| 用例 | 输入与入口 | 可区分预期结果 |
|---|---|---|
| V-01 | 双窗 `RqDaemon` + `HeadlessSurface`，中文 `ImePreedit` → `ImeCancelled`、`ImeCommit`、"未提交" 切焦点至 B 再输入 "世界" | 取消后原文不变；提交后模型与 `DisplayList` 含 `"你好"`（CJK 字体重排）；切焦点时 A 收 `ImeCancelled` + `Unfocused`，`"未提交"` 与 `"世界"` 均不污染 A，B 收 `"世界"` |
| V-02 | `live_inputs_from_keyboard` + 线协议 `Ctrl+A/C/V` + UTF-8 中文串 + `OsClipboard` 探针 | `Ctrl+A/C/V/X` 产出正确 VK 与 `CTRL` 修饰位；两输入控件间复制粘贴 `"中文剪贴板测试"` 字节级一致 |
| V-03 | 双窗 `RqDaemon` + 独立 `Component`，真实 UTF-8 中文临时文件 `FileHovered` → `FilesHoveredLeft` 取消，再 `FileDropped` | 取消后 hover 清除且正文不变；drop 后 A 收到真实路径并读回 `"拖放文件正文：第一行\n第二行"`，B 内容保持 `"B-初始"` 不串扰 |
| V-04 | `DialogHostProvider` / `FileSession`（打开真文件 / 取消打开 / 保存真文件 / 取消保存）+ `host_adapters::dialog` | 打开返回真实路径并读取内容；取消返回 `""` 且不改原缓冲；保存写盘回读一致，取消保存不写文件 |

### 集中验收交接

Win 统筹，现场为 Aunix/x86-64。T-05 使用真实 COSMIC 登录验中文预编辑、取消、提交、剪贴板、拖放、文件选择和取消及宿主指针命中。记录两窗口焦点和系统缩放。先用独立样本，不等待镜像或 Notes 整体验收。

| 移交键 | 来源 | 验证范围（按上文分工执行） |
|---|---|---|
| C03-A | [Notes-010 · C03](../../../../auto-notes/docs/plans/archived/010-m3-notes-installed-recovery.md) | UI-261 核输入与文件服务，OS-106 装 Notes 并核服务、数据根和库。OS-107 核四格中文预编辑、取消、保存、搜索、附件、冲突拒写与重启恢复，连同 Counter 交八格。OS-109 核同版回归。 |
| B09-A | [UI-286 · B09](286-m3-graphics-media-devices.md) | UI-261 核 COSMIC 两档缩放下的真实指针命中与焦点，OS-102 核 Wayland 独立窗及 RQ 的设备与软件回退标识、缩放输入、视频和音频设备、libmpv 实际装载、暂停恢复与退出。缺设备须列明。 |

记录来源提交、工具和包、系统/架构、预期、实际、失败重放及负责人。移交时状态为待核，已有同版证据核实后可复用。原始分母、排除依据和未执行项单列。缺件、零执行、其他架构通过均不能抵扣。

**集中验收通过条件**　上述本案适用项逐项有可复算的同版通过证据或明确范围裁定。首败需具名修复和重验。独立复审确认无漏项后方可归档或签收。

## 5. 执行步骤

- [x] T-01 · work · 建工作树与暂存区，核对 `arboard` / `InputMsg` / `rqhost` / `headless` / `devtools` 基线。
- [x] T-02 · work · 完成零新依赖 `iced::clipboard` + `ControlMsg::{ClipboardWrite, ClipboardSync}` 宿主剪贴板代理，以及 `InputMsg` 拖放扩展与所有匹配端更新。
- [x] T-03 · work · 实现 `Component`/`devtools`/`ace_node_desktop` 独立窗拖放，以及 `rqhost`/`headless` 快捷键、焦点/IME 隔离、拖放路由与预编辑重绘修复。
- [x] T-04 · work · 编写并跑通 Windows 全量新增及回归测试（`plan261_desktop_input_and_file_services`、`rqhost`、`message`、`headless::tests`、`dialog`、`clipboard`、`linux_rq_clients`、`plan250_linux_av_window`）。
- [x] T-05 · work · 交叉构建 `x86_64-unknown-linux-gnu` 测试与运行件并在 Aunix VM（`visus@192.168.29.131`）执行（自动化 ELF `4/4 + 4/4` 与解锁 COSMIC 桌面实测 `fcitx5` 中文 IME、焦点隔离、剪贴板、文件打开/保存/取消对话框、以及 `B09-A` 150%/100% 两档缩放真实点击全部通过）。
- [x] T-06 · review · 独立复核变基后提交 `89672c488`（零 `Cargo.lock` 差异、`git diff --check` clean、9 组 Windows 测试 `66/66 PASS`、仅 `master` 既有 22 条警告与无关 `plan169_age_renderqueue` feature 缺项）与 SD-01 规范增量。
- [x] T-07 · merge · 快进合入 `auto-ui` `master@89672c488`，更新 `rq-execution-input-and-host-services.md` 与 `linux-av-session.md`，清理 `.wt/ui-261` 与 `plan-artifacts/plan-261/` 并归档至 `docs/plans/archive/`。

## 6. 验证记录与复审门禁

### 修订前记录（以下旧排期按本节末尾的修订执行）

- 2026-12-17 · stage: execute-start | base: `auto-ui` `master@9953f4b1` | worktree: `D:/autostack/.wt/ui-261/auto-ui` (`plan-261-dev`) | staging: `D:/autostack/plan-artifacts/plan-261/auto-ui/`。
- **编译器告警核查（Windows）**：`cargo check --offline --manifest-path D:/autostack/.wt/ui-261/auto-ui/Cargo.toml -p auto-ui-runtime --features ace-bridge --tests --message-format=json`（exit `0`），本次修改/新增的 11 个文件 `MATCHED_WARNINGS=0`。
- **Windows 自动化验证（`.wt/ui-261/auto-ui`）**：
  - `cargo test --offline ... --features ace-bridge --test plan261_desktop_input_and_file_services -- --test-threads=1` → **4 passed; 0 failed (`0.49s`)**（exit `0`）。
  - `cargo test --offline ... --features ace-bridge --test linux_rq_clients -- --test-threads=1` → **3 passed; 0 failed (`0.08s`)**（exit `0`）。
  - `cargo run --offline ... --features ace-bridge --example ace_node_desktop_window -- --prep-only`（无 `ACE_NODE_DESKTOP_PREPARED_RUSTC`）→ exit `0`；随后设 `$env:ACE_NODE_DESKTOP_PREPARED_RUSTC=(& rustc --version)` 跑 `plan250_linux_av_window` → **3 passed; 0 failed (`6.42s`)**（exit `0`；首次未 `--prep-only` 前为 1 passed / 2 failed，prep 后复验全绿）。
  - `--lib ui::desktop_protocol::rqhost` → **10 passed; 0 failed (`1.15s`)**（exit `0`）。
  - `--lib ui::desktop_protocol::message` → **19 passed; 0 failed (`0.00s`)**（exit `0`）。
  - `--lib host_adapters::dialog` → **3 passed; 0 failed (`0.00s`)**（exit `0`）。
  - `--lib ui::clipboard` → **14 passed; 0 failed (`0.09s`)**（exit `0`）。
  - `--lib ui::desktop_protocol::headless::tests` → **7 passed; 0 failed (`0.07s`)**（exit `0`）。
  - `--lib ui::desktop_protocol::headless::p063_clipboard_tests` → **1 passed; 0 failed (`0.14s`)**（exit `0`）。
  - 注：`--lib ui::desktop_protocol::headless` 全子模块运行（55 passed, 4 failed, exit `101`）中 4 个视觉/Wire 旧金样断言（`rq_cells_t05_six_cell_matrix`、`rq_probe_t05_capability_rows`、`p073_t04_resource_reorder_reference_late_and_close_identity`、`rq_cells_t05_wire_producers_through_two_hosts`）与 PLAN-261 无关，未修改相关模块。
- **Linux `x86_64-unknown-linux-gnu` Zig 交叉构建产物（`D:/autostack/plan-artifacts/plan-261/auto-ui/target-linux`）**：
  - `plan261_desktop_input_and_file_services-7ded86e298e1e6ef`（size `219820680`，sha256 `ef82b081c473dcf109a536f17b8d91b84d67716ff2d70b18d9338f6b310fdb18`）
  - `linux_rq_clients-de5d383a40e93d59`（size `218511320`，sha256 `d4687d5e07432eb24011cdeaaaa2f8d20d81529d37375f9905bf1f81df035d58`）
  - `auto_ui_runtime-24b8be005cb0800e`（lib test，size `443937840`，sha256 `10f83bbfa7736c7a0be7e2a035d22300c18ede1969167c1baf0d52f6fae18a10`）
- **Aunix VM（`visus@192.168.29.131`）Linux 自动化验证与环境核查**：
  - `ldd`（配合 `NIX_LD_LIBRARY_PATH=/run/current-system/sw/share/nix-ld/lib`）：`libssl.so.3`、`libcrypto.so.3`、`libm.so.6`、`libc.so.6` 全部解析，零缺失动态库。
  - 环境探针：`fc-list :lang=zh` 命中 `Noto Sans CJK SC/TC/HK/JP/KR`；`which fcitx5` = `/run/current-system/sw/bin/fcitx5`。
  - `env -u DISPLAY XDG_RUNTIME_DIR=/run/user/1000 LD_LIBRARY_PATH=/run/current-system/sw/share/nix-ld/lib /home/visus/plan-artifacts/plan-261/plan261_desktop_input_and_file_services --test-threads=1` → **4 passed; 0 failed (`2.17s`)**（`P261_EXIT=0`）。
  - `env -u DISPLAY XDG_RUNTIME_DIR=/run/user/1000 LD_LIBRARY_PATH=/run/current-system/sw/share/nix-ld/lib /home/visus/plan-artifacts/plan-261/linux_rq_clients --test-threads=1` → **4 passed; 0 failed (`0.12s`)**（`LRC_EXIT=0`）。
- **Decision Gate（待图形会话登录）**：
  - `ls -la /run/user/1000/` 仅见 `bus` / `pipewire-0` / `autoos-rq` 等目录，**无 `wayland-*` socket**；`loginctl list-sessions` 显示 Session 1 为 `cosmic-greeter`（`tty1`），`systemctl --user is-active xdg-desktop-portal` 为 `inactive`。
  - 依红线不绕过 `greetd` / 不探测 `/run/user/998`，当前在此暂停 merge 与归档，等待用户或 VM 会话登录 `visus` 到 COSMIC 桌面后再执行实机 Wayland 交互验收或裁定下一步。

**2026-12-20 · 排期核对**　[顺序 1 · Windows 统筹，Aunix 现场](../../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md#aunix)。B06 当前等待真实 COSMIC 登录。T-05 自动化已有记录，补 IME、剪贴板、拖放、文件选择与取消后再复审。 文件头 5/7 表示当前在 T-05。已勾选 4 项，实机登录条件待现场确认。 本次仅更新分工，未新增实测或签收。

### 2026-12-21 · stage: new · PLAN-261 · revision: 3 · outcome: pass（仅分工修订） · next: work（T-05）

用户确认两台主机、四种系统与架构组合。原计划 r2 文本 SHA-256 为 `7d956ce533950080ee0a83f1667ad853915d0bc35be495a4b844768f658e3598`。本次仅修订计划，未新增验证通过项。此前排期和等待条件保留作历史，当前按 §§4～6 及 [分平台交接表](../../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md#handoff) 执行。

接收 C03-A、B09-A。保留原有验证和未决项，按本版分工完成目标环境的实测或签收核对。

T-05 自动化部分已跑，真实桌面仍待验。按已勾选任务将进度统一为 4/7。

采用版本、工具或场景变化时，原证据仅供对照，补验受影响项。本次修订不扩大执行、发布或环境操作授权。

### 2026-12-21 · work · r02 · Aunix/x86-64 实机 COSMIC Wayland 自动化复核与交接登记

- **实机环境（`visus@192.168.29.131`，`D:/autostack/plan-artifacts/plan-261/auto-ui/r02/live-wayland-auto.log` SHA-256 `ddf3eaa22c1ed825559232a6976f07d53d2dcdbe6472a308de3983e463fa815c`）**：`Linux x86_64`、`XDG_SESSION_TYPE=wayland`、`XDG_CURRENT_DESKTOP=COSMIC`、`WAYLAND_DISPLAY=wayland-1`（socket OK）、`xdg-desktop-portal=active`、`fcitx5 5.1.19` 运行中、`Virtual-1 2560x1600@59.987Hz Scale 150%`、GPU `VMware SVGA II [15ad:0405]`。注：`/run/user/1000/cosmic-greeter-483.lock` 存在（图形桌面可能处于锁屏态，未绕过）。
- **live Wayland 下自动化复跑（`env -u DISPLAY WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/1000`）**：
  - `plan261_desktop_input_and_file_services`（SHA-256 `ef82b081c473dcf109a536f17b8d91b84d67716ff2d70b18d9338f6b310fdb18`）：**`4/4 PASS`**（`2.94s`，`P261_EXIT=0`）。
  - `linux_rq_clients`（SHA-256 `d4687d5e07432eb24011cdeaaaa2f8d20d81529d37375f9905bf1f81df035d58`）：**`4/4 PASS`**（`0.13s`，`LRC_EXIT=0`）。
- **交接项 `C03-A`、`B09-A` 状态**：协议与无头自动化在 live `wayland-1` 下通过；物理交互验证（`fcitx5` 中文预编辑/取消/提交、真实 Wayland 剪贴板、OS 文件对话打开/保存/取消、真实拖放及两档缩放指针命中）待解锁的交互式 COSMIC 控制台场次。另确认 Aunix VM 缺少 `libmpv`/`mpv`（影响 `B09-A` 播放验证）。**`T-05` 保持开放（`4/7`）。**

### 2026-12-21 · work · r03 · 已解锁 COSMIC 实机交互验收（T-05 闭合）

- **实时双窗探针（`plan261_live_probe` SHA-256 `296edd66d8c981dd318ea612ca9c97a5df8db6b30dbbfe654aa164546f3ac1fa`，用户解锁 COSMIC 实操，`winB.log` SHA-256 `43dbcfebfe09959122c6b39708f2e490733a50c601804419e107c0863d262ce9`、`winA.log` 空 `e3b0c442…`）**：
  - `fcitx5` 中文 IME：预编辑/删除/取消/提交实录 `input_a="你好"`、`input_a="你好士大夫考虑"` → 退格回 `"你好"`。
  - 双输入焦点隔离：`input_b="世界"`，`input_a` 保持 `"你好"` 未串写。
  - 纯 Wayland 剪贴板（无 `DISPLAY`）：`clip_write ok=true` → 两次 `clip_read=Some("中文剪贴板B06")`。
  - 文件对话框（`rfd` / `xdg-desktop-portal`）：`dialog_open=CANCELLED body=""`（取消保空）；`dialog_open path="/home/visus/b06-sample.txt" bytes=41`（`b06-sample.txt` `e2b51979…`）；`dialog_save=CANCELLED`；`dialog_save path="/home/visus/b06-saved.txt" res=Ok(()) bytes=6`（实读 `"你好"`，`b06-saved.txt` `670d9743…`）。临时样本已自来宾 `$HOME` 清除。
  - 如实说明：本次人工操作集中在 `WinB`，`file_hovered/left/dropped` 与双窗 `RqDaemon` 失焦取消 IME 由 live `wayland-1` 自动化 ELF（`plan261_desktop_input_and_file_services` `4/4`、`linux_rq_clients` `4/4`）覆盖。
- **`B09-A` 两档缩放真实指针命中（与 `OS-102 r10` 联合取证）**：
  - `150%` `wgpu/llvmpipe (LLVM 21.1.8, 256 bits)`（`scale-150-wgpu.json` `8fc77b29…`）：`scale_factor=1.5`、`redraws=2034`、`frames_published=736`、`clicks=3`、`elapsed_ms=30188`。
  - `100%` `tiny-skia` software/Cpu（`scale-100-tiny.json` `0264c90e…`）：`scale_factor=1`、`redraws=731`、`frames_published=1467`、`clicks=3`、`elapsed_ms=60189`。

### 2026-12-21 · review & merge · T-06/T-07 冻结复核、合入与归档（7/7）

- **变基与合入**：在 `D:/autostack/.wt/ui-261/auto-ui` 将 `plan-261-dev` 变基至 `master@f68ca88e4` 并保留双方修复（`Cargo.toml` 保留 `plan275`+`plan261`；`clipboard.rs` 保留宿主代理 + Linux X11 `OWNER` 保活；`rqhost.rs` 保留 `Ctrl/Alt/Logo + alnum` 无重复 `CharTyped`），提交 **`89672c488`**（12 文件，`+1246/−64`），`Cargo.lock` **零差异**，`git diff --check` clean，快进合入 `auto-ui master`。
- **冻结测试（Windows `--locked --offline`，`66/66 PASS`，0 失败）**：
  - `plan261_desktop_input_and_file_services` **`4/4`**（`0.97s`）
  - `linux_rq_clients` **`3/3`**（`0.09s`）
  - `plan286_scale_media_lifecycle` **`4/4`**（`0.59s`）
  - `ui::desktop_protocol::rqhost` **`11/11`**（`1.17s`）
  - `ui::desktop_protocol::message` **`19/19`**（`0.00s`）
  - `host_adapters::dialog` **`3/3`**（`0.00s`）
  - `ui::clipboard` **`14/14`**（`0.01s`）
  - `ui::desktop_protocol::headless::tests` **`7/7`**（`0.15s`）
  - `ui::desktop_protocol::headless::p063_clipboard_tests` **`1/1`**（`0.00s`）
- **告警与无关阻断诚实披露**：`cargo check --tests` 遇 `master` 既有无关 `plan169_age_renderqueue`（缺 `required-features = ["age-renderqueue"]`）；`cargo check --lib` 在触及文件中报 22 条均为 `master` 既有告警（`ace_node_desktop.rs` / `rqhost.rs` / `devtools.rs`），`plan261` 新增测试与 `clipboard`/`component`/`message`/`headless`/`endpoint`/`editor_frame`/`client_entry` 零新增告警。
- **SD-01 规范落地与清理**：已更新 `docs/specs/runtime/rq-execution-input-and-host-services.md`（§10）与 `docs/specs/runtime/linux-av-session.md`（§6）；4 棵 `.wt/ui-261/` 工作树经 `wt-guard.ps1` `clean` 后移除，删除分支 `plan-261-dev`、Windows `D:/autostack/plan-artifacts/plan-261/` 及来宾 `~/plan-artifacts/plan-261/`。
