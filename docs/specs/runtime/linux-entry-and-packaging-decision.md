# Linux 入口与应用包决策（M3 W1 B01 / PLAN-249）

> **状态**：已冻结决策（2026-12-16，[PLAN-249](../../plans/archive/249-m3-linux-entry-and-app-packaging-decision.md)）。
> **适用范围**：联合 M3 目标平台 **x86-64 NixOS（Aunix）+ COSMIC / Wayland**；由 Windows x64 宿主交叉构建并交付至专用 Linux 目标机运行，不使用 WSL 充当构建或验收环境。

## 1. 基线与工具链实测

### 1.1 四仓基线提交

| 仓库 | 基线 HEAD | 用途 |
|---|---|---|
| `auto-ui` | `cc5a07758d2d0045bafafe288f09ad562471e4f3` | 受检桌面桥、A2R/AC guest、`rust_ui` 生成器与 RQHost 运行时 |
| `auto-man` | `0ad75870c7a0a3329943293d089c1bf44d5b9282` | 公开 `auto run` / `auto rqhost` CLI 与 `ToolUiOps` 委托 |
| `auto-os` | `84604e5f625b94b49e5b18ba9653579f2dae6070` | `ui-desktop` 宿主（`ace_host`）、RQ 合同与 Linux Counter 验真脚本 |
| `auto-lang` | `5aed6925e0056a475392c14e6fc70807a81f958b` | ACE 核心、直接 AC/A2R 车道与 Linux 交叉构建指南 |

### 1.2 宿主机交叉工具链现状

- `rustup target list --installed`：`x86_64-pc-windows-msvc`、`x86_64-unknown-linux-gnu`、`x86_64-unknown-linux-musl`、`wasm32-unknown-unknown`、`wasm32-wasip2`。
- Zig 交叉链接器：`D:\soft\zig\zig.exe`（`zig cc -target x86_64-linux-musl` / `x86_64-linux-gnu.2.42`）。

---

## 2. Counter 全链路走查表

以 `auto-ui/examples/ui/002-counter`（完整主题/包模式）与 `auto-ui/examples/ui/ace-node-counter`（最小 Node Counter）及 `auto-os/scripts/tests/verify_linux_counter.py` 为基准，逐列核实从公开入口到运行时窗口/宿主的真实调用链：

| 入口 / 阶段 | 实际引擎与模式 | 窗口 / 宿主形态 | 服务与读写路径 | Windows 现状 | Linux 现状与首个具体阻断（file:line） |
|---|---|---|---|---|---|
| `auto run -r av` | `checked_desktop_render("av")` → `ToolUiOps::av_run` → `AUTO_UI_ENGINE=ace` → `run_checked_desktop` → `run_vm_ui_flow` → `NodeDesktopBridge::load_app` / `load`（AV 解释） | 本地独立 Iced 窗（`-q` 被显式拒绝） | 读 `pac.at` + `src/front/*.at` + `src/back/api.at`；合并（`merged`）或 `back_proxy`（`split`）；写 `AUTO_UI_ACE_ENTRY_TRACE` / `AUTO_UI_EVIDENCE_PATH`；`ensure_ui980_provider` 缓存于 `ACE_NODE_DESKTOP_ROOT` 或 `<target>/ace-node-desktop` | 已通（`plan005_av_ui_cli.rs`） | `cmd_run.rs:243-248` 拒 `-q`、`249-260` 拒 `--server=vm/rust`；`ace_node_desktop.rs:3489-3497` 对 `ace` 放行，但 `ensure_ui980_provider`（`ace_node_desktop.rs:300-346`）默认向 `<target>/ace-node-desktop` 现场调 `rustc` 编译 provider；且 Linux `auto-ui-tool` 交叉构建需对齐 Wayland/`dlopen` 依赖（`windows-cross-compile-linux-aunix-guide.md` §8.6） |
| `auto run -r rs` | `checked_desktop_render("rs")` → `ToolUiOps::rs_run` → `AUTO_UI_ENGINE=a2r` → `NodeDesktopBridge::adopt_a2r_guest` / `adopt_a2r_guest_package` → `A2rGuestEngine` | 本地独立 Iced 窗（`-q` 被显式拒绝） | `ace-a2x-rust` 发射 `.a2rmod.rs` → `rustc --crate-type cdylib` → 加载 `.a2rmod.dll`；每实例复制临时 `.dll` 到 `module_dir` | 已通 | **三重阻断**：① `ace_node_desktop.rs:78-80, 93-94, 104-105, 3522-3525, 3580-3687` 全部 `#[cfg(windows)]`；② `ace_node_desktop.rs:3489-3497` `require_guest_platform` 对 `#[cfg(not(windows))]` 的 `ac\|a2r` 直接报错 `ace.desktop: {engine} guest requires Windows`；③ `ace_a2r_guest.rs:201, 802, 1003, 1139` 硬编码 `.a2rmod.dll` 后缀与写回 `module_dir` |
| `auto run --render iced` | `iced_a2r::run_iced_a2r_with_request` → `build_module_atomic` → `run_vm_ui_flow`（`AUTO_UI_ENGINE=a2r`） | 本地独立 Iced 窗 | 读单入口 `app.at`（拒绝兄弟 `.at` 单元，`iced_a2r.rs:62-83`）；写 `gen/front/iced/<stem>.a2rmod.{rs,dll,json}` | 已通（单文件） | **双阻断**：① `iced_a2r.rs:23-30, 207-211, 263-267` 非 Windows 门控返回 `ace.iced-lane-unavailable: the Iced A2R guest requires Windows`；② 仅支持单文件，不支持多单元包与合并后端 |
| `auto build/run --render rust`（整包生成） | `rust_ui::build_rust_ui_with_request` / `run_rust_ui_with_request` → `rust_ui::generate_rust_ui_delivery_with_request` | 原生 ELF/EXE，内置 `native_client_gate`（支持 `--render-mode independent\|rq\|desktop`） | 生成 `rust-workspace` 成员 + 合并 `auto-web` 后端（`AUTO_VM_MERGE!=0`），经 `exe_file_name`（`rust_ui.rs:8012-8018`，Unix 无 `.exe`）输出二进制；只读交付产物不含 `rustc` | 已通（PLAN-181/185；Windows 业务 28/28） | **首阻断**：`auto-ui` 主干尚未打通从 Windows 向 `x86_64-unknown-linux-gnu.2.42` 的交付交叉构建与 `rust_ui` 产物的 Linux COSMIC Wayland + RQ 实跑验证（PLAN-181 有部分源码编译记录，但无 B03 完整独立包/RQ 启动记录） |
| `auto rqhost` | `auto-man/src/main.rs:425-477` → `desktop_protocol::rqhost::run_daemon` | 独立 OS 原生多窗合成器 daemon（默认 `ICED_BACKEND=tiny-skia`） | Unix 走 `linux_ipc.rs:43-112`：`$XDG_RUNTIME_DIR/autoos-rq/<name>.sock`、`.lock`、`.seg`（0700 目录 / 0600 文件，拒绝 symlink 与 `/tmp` 回退）；`transport.rs` UDS + `shm.rs:188-260` `mmap` | 已通（Named Pipe + `CreateFileMappingW`） | UDS/mmap 代码路径已在 `linux_ipc.rs`、`transport.rs:413-590`、`shm.rs:188-260` 落地，但未在 Linux Aunix + COSMIC/Wayland 上完成 `auto rqhost` 实机拉起、输入路由、多实例隔离与断连/退出清理验证（归 B04） |
| `ui-desktop --ace-launch` / `--render-mode desktop` | `auto-os/host/desktop/src/ace_host.rs` + `main.rs:124-134` | 桌面合成器内嵌虚拟窗（`AUTO_DESKTOP_ENDPOINT` / `AUTO_OS_RQ_ENDPOINT`） | `ace_host.rs` 校验 `ace-candidate.json` BLAKE3 并 spawn `auto-ui-tool --internal-vm-exec-ace`；`desktop_rq.rs:95-110` 注入 `AUTO_OS_RQ_ENDPOINT` | 已通（PLAN-064/075） | **硬阻断**：`ace_host.rs:39` 硬编码 `["auto-ui-tool.exe", "ui-desktop.exe", "auto.exe"]`、`ace_host.rs:89` 硬编码 `auto-ui-tool.exe`；`auto-os` 桌面嵌载模式与 `verify_linux_counter.py` 的 M3 首选范围不重合（见 §4） |
| `auto run -r av/rs -q` | `cmd_run.rs:243-248` | — | — | 显式拒绝（契约） | 显式拒绝（契约：`-r av/rs` 打开本地受检 Iced 窗，不走 `-q`） |

> 注：`auto-os/scripts/tests/verify_linux_counter.py:30-89` 冻结了 Linux Counter 的产物与行为契约：包内 `share/applications/autonix-counter.desktop` 暴露 `--render-mode independent` 与 `--render-mode rq` 两条入口，`bin/autonix-counter` 为 64-bit little-endian ELF（`\x7fELF\x02\x01`），独立窗模式打印 `Running with Iced backend` 且不含 `[rqhost]`，RQ 模式打印 `adopt counter ->`、`first frame \`counter\``、`末窗关闭`，计数观测序列 `[0, 1, 2, 1, 0, 1, 0]`。

---

## 3. 应用包生产路径决策：整包链接 vs 预编译动态模块

### 3.1 方案对比

| 维度 | 方案 A：预编译动态 guest 模块（`ace_a2r_guest` `.a2rmod.so` + `auto-ui-tool` 宿主） | 方案 B：预编译整包链接原生可执行文件（`rust_ui` A2R ELF64） |
|---|---|---|
| 交付产物组成 | `auto-ui-tool` 宿主 + `ui980` provider `.so` + `<stem>.a2rmod.so` + `.a2rmod.json`（若含后端另需 `auto-web` 合并动态库） | 单个自包含原生 ELF64（如 `bin/autonix-counter`）+ `.desktop` + 包清单（内联前端 A2R + 合并 `auto-web` 后端 + `native_client_gate`） |
| 目标机编译与源码依赖 | **高风险**：当前 `ace_node_desktop` 仍先走 `load_source` 解析 `.at`（`ace_node_desktop.rs:3510`），且 `ensure_ui980_provider` / `load_copy` 默认向 `module_dir` 写临时文件（`ace_a2r_guest.rs:801-808`），违背只读包目录与“无工程源码、无 `rustc`”原则 | **零依赖**：所有前端/视图/事件/合并后端在构建机静态/整包链接进 ELF64，目标机无源码、无 `rustc`、无 Cargo 缓存 |
| 多单元与复杂应用（Notes 等） | `ace_a2r_guest` 目前仅投影标量/文本单元，复杂 `List`/store/路由/异步/资源仍依赖包车道桥接 | `rust_ui` 已在 Windows 验证 `002-counter` 与完整 `Notes`（PLAN-181/185），天然支持 `--render-mode independent\|rq\|desktop` |
| 多实例与进程边界 | 需在可写目录为每个实例复制 `.a2rmod.so` 再 `dlopen` 隔离静态变量 | 每个应用实例为独立 OS 进程（天然状态隔离；单实例聚焦由 RQ/Launcher 管理） |
| 校验与可重复性 | 需同时校验宿主、`ui980`、`.a2rmod.so` 与后端 `.so` 四方哈希 | 校验单一 ELF64 SHA-256、源码输入 SHA-256 与构建依赖锁即可 |

### 3.2 M3 正式裁定

1. **M3 发行应用（A2R 安装态）生产路径锁定为方案 B：预编译整包链接原生 ELF64（`x86_64-unknown-linux-gnu.2.42`）**。
   - **目标机只读契约**：应用安装目录（如 Nix store / `/run/current-system/sw` / 用户 Nix profile）严格只读，仅包含 `bin/<app>`、`share/applications/<app>.desktop`、静态资源及 `package-manifest.json`（记录 `app_id`、`source_sha256`、`elf_sha256`、`arch="x86_64"`、`abi="x86_64-unknown-linux-gnu.2.42"`、`render_modes`、`services`）。
   - **可写实例目录分离**：应用配置、SQLite/笔记数据、日志严格写入 `$XDG_CONFIG_HOME/autoos/<app_id>/` 与 `$XDG_DATA_HOME/autoos/<app_id>/`；RQ 套接字与共享段写入 `$XDG_RUNTIME_DIR/autoos-rq/`（权限 0700/0600，无 `/tmp` 回退）。禁止向应用安装目录写入任何文件。
   - **构建与执行分离**：在 Windows 宿主经 `zig cc -target x86_64-linux-gnu.2.42` 交叉编译生成，**禁止**在 Aunix 目标机启动时首次编译或回退调用 `rustc`/`cargo`。
2. **受检 `ace_a2r_guest`（方案 A）定位**：保留为开发期/语言对照的动态模块能力。B03 应解除 `ace_a2r_guest` 与 `ace_node_desktop` 的 `#[cfg(windows)]` 与 `.dll` 硬编码，并将 `load_copy` 的实例副本路径改为 `$XDG_RUNTIME_DIR`（而非只读 `module_dir`），但不阻塞整包 ELF64 主线交付。

---

## 4. 窗口形态、RQHost 入口与职责边界

依据 `auto-os/docs/specs/shell/rqhost-assembly-and-fidelity.md` 与 `v06-m3-delivery-roadmap.md` §2.2，M3 严格区分三种形态，禁止混用证据：

| 形态 | 触发入口 | 进程与通信拓扑 | M3 定位与责任 |
|---|---|---|---|
| **1. 独立窗（`independent`）** | A2R：`bin/<app> --render-mode independent`；AV：`auto run -r av`（仅独立窗） | 应用自持 Iced/Wayland 表面与渲染器，直接连 COSMIC `wayland-1` | **M3 必做基线之一**。关闭即进程退出，双实例互不污染 |
| **2. 独立 RQHost（`rq`）** | A2R：`bin/<app> --render-mode rq`（或 `-q`）；宿主：`auto rqhost` | 客户端 `ClientTarget::Rqhost` → `$XDG_RUNTIME_DIR/autoos-rq/autodesk-rqhost.sock`（`adopt␟<app>`）→ per-app UDS + mmap `.seg` → 共享 `auto rqhost` daemon（`tiny-skia`）渲染 OS 原生窗；宿主退出触发 `exit-on-EOF` | **M3 必做基线之二**（Counter / Notes 四格中的 RQ 格）。禁止用独立窗冒充 RQ |
| **3. 桌面嵌载 RQHost（`desktop`）** | `--render-mode desktop --desktop-endpoint <pipe>`（`ui-desktop` broker 附着） | `ui-desktop` 自持 wgpu 桌面合成器与 slot | **M3 延后**（仅当 C01 批准清单明确要求桌面壳内嵌时才另验 broker/焦点/关闭，不替代前两格） |

---

## 5. Linux 运行库、加载器与 ABI 规范

1. **控制台程序 vs 桌面 GUI 程序 ABI 分离**：
   - **纯控制台程序（语言测试 ELF、直接 AC / A2R 控制台样本）**：采用 `x86_64-unknown-linux-musl` 静态链接（无 `PT_INTERP` 动态依赖，不调用 `dlopen`）。
   - **桌面 GUI / RQ 客户端 / `auto rqhost` / `auto-ui-tool`**：**必须**采用 `x86_64-unknown-linux-gnu.2.42` 动态链接（禁止静态 musl，避免进程内双 libc 冲突导致 `dlopen` Wayland/GL 崩溃）。
2. **动态链接 `NEEDED` 与运行期 `dlopen` 依赖**：
   - **ELF `PT_NEEDED` 最小集**：`libc.so.6`、`libm.so.6`、`ld-linux-x86-64.so.2`；含网络/TLS 的应用（如经 `reqwest`/`native-tls`）另含 `libssl.so.3`、`libcrypto.so.3`。
   - **运行期 `dlopen` 图形/桌面库**：`libwayland-client.so.0`、`libwayland-egl.so.1`、`libwayland-cursor.so.0`、`libxkbcommon.so.0`、`libEGL.so.1` / `libGL.so.1` / `libvulkan.so.1`、`libfontconfig.so.1`、`libfreetype.so.6`、`libdbus-1.so.3`。
   - **NixOS 装载规则**：安装态包通过 Nix `wrapProgram`（或 `nix-ld` + ELF64 过滤库路径）注入只含 **64 位 `ELFCLASS64` (`e_machine == 0x3E`)** 的 `LD_LIBRARY_PATH`（含 `/run/current-system/sw/share/nix-ld/lib` 与 `/run/opengl-driver/lib`），防止 `/nix/store` 32 位库触发 `wrong ELF class: ELFCLASS32`。启动时显式清除 `DISPLAY`（纯 Wayland，不回退 X11）。
   - **交叉编译规则**：所有依赖 `build.rs` 必须检查 `CARGO_CFG_TARGET_OS` 而非 `#[cfg(target_os = "windows")]`，避免将 Windows `/STACK` 参数注入 ELF 链接命令行；含 `ace-vue` 的非 Linux-ready 默认特性需显式按目标平台裁剪。

---

## 6. 负例与拒绝契约

以下负例在 B02～B07 各计划中必须具名失败并保留非零退出码（禁止静默回退）：

1. **缺失模块或可执行件**：包清单指向的 ELF64 或动态 `.so` 缺失 → 具名报错退出，不回退解释器或历史缓存。
2. **错误架构 / ELF 校验或摘要失配**：`source_sha256`、`elf_sha256` 篡改或非 x86-64 ELF64（含误命中 `ELFCLASS32`）→ 执行前拒绝。
3. **无显示环境 / 缺失 `XDG_RUNTIME_DIR`**：`WAYLAND_DISPLAY` 不可达时独立窗与 `auto rqhost` 显式报错；`XDG_RUNTIME_DIR` 缺失、非 0700 或属主不符时 `linux_ipc::runtime_root` 立即拒绝，不回退 `/tmp`。
4. **非法 CLI 模式组合**：`auto run -r av/rs -q`、`auto run -r av/rs --server=vm` / `--server=rust`、`--render-mode desktop` 缺 `--desktop-endpoint` → 在任何工具 spawn 前具名拒绝。
5. **只读安装目录写入尝试**：将应用包目录设为只读时，启动/保存/重开不得向包目录写临时副本或日志，所有持久化落 `$XDG_*`。
6. **陈旧或占用 RQ 端点**：重复启动 `auto rqhost` 时锁文件被占用则第二实例退出码 0（`AlreadyRunning`）；死 PID 残留 `.seg` 由 `sweep_stale_segments` 清理；宿主退出后客户端触发 `exit-on-EOF` 退出。

---

## 7. 直接 AC 在 Linux 的最远可达边界（交接 B10）

- **当前可达边界**：直接 AC 在 Linux 上**仅达到纯控制台静态 musl ELF64**（经 `auto-lang/scripts/prepare_ace_linux.py` 输出 `ace-linux-bundle/3` 并在 Aunix 执行 `--stage language`，使用 `x86_64-unknown-linux-musl` + `libac_text_runtime.a` / `libace_collections_runtime.a`）。
- **桌面 GUI AC 阻塞点**：`auto-ui-runtime/src/ui/ace_ac_guest.rs` 绑定 Windows `.acmod.dll` 加载器（`acmod_load`）、`ACE_TEXT_RUNTIME_LIB` 与 `#[cfg(windows)]`（`ace_node_desktop.rs:73-75, 3489-3497`），尚无 Linux ELF `.so` 的 `acmod` 装载器、host ABI 与图形运行库链路。因此 M3 不以直接 AC 签名桌面应用交付；B10 将在控制台基线之上单独调查 Counter 桌面 AC 可行性并记录首个阻断。

---

## 8. B02～B05 接口合同与单写入者分工

| 计划 | 主责仓 | 交付范围与接口合同 | 单写入者独占文件（严禁并行写冲突） |
|---|---|---|---|
| **B02** | `auto-ui` | Linux 开发期 `auto run -r av` 独立窗（Wayland 交叉构建、`ui980` Linux `.so`、`16ms` 有界帧定时器、关闭/双实例隔离） | `auto-ui/crates/auto-ui-tools/src/run_vm.rs`、`auto-ui/crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`（AV 路径）、`auto-ui/crates/auto-ui-tools/Cargo.toml`（Linux feature 裁剪） |
| **B03** | `auto-ui` + `auto-lang` | 整包预编译 ELF64 交叉构建流水线 + 包清单（`package-manifest.json`）+ XDG 只读/可写目录分离；同步解除 `ace_a2r_guest` Windows/DLL 限制（`$XDG_RUNTIME_DIR` 实例副本） | `auto-ui/crates/auto-ui-tools/src/rust_ui.rs`、`auto-ui/crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs`；`auto-lang` 仅由对应语言计划改交叉/运行时接口 |
| **B04** | `auto-ui` + `auto-os` | Unix RQHost（`auto rqhost` + `linux_ipc.rs` + `transport.rs` + `shm.rs`）在 Aunix COSMIC/Wayland 实测绘制、输入、多实例、断连与死段清理 | `auto-ui/crates/auto-ui-runtime/src/ui/desktop_protocol/{rqhost,linux_ipc,transport,shm,client_entry}.rs` |
| **B05** | `auto-os` + `auto-man` | Linux 包清单消费与启动器（按 `app_id` 解析只读包、`.desktop`、XDG 数据/运行目录、环境变量与宿主）、消除 Windows `.exe`/窗口探针假设 | `auto-man/crates/auto/src/cmd_run.rs`、`auto-man/crates/auto/src/tool_ui_ops.rs`；`auto-os/host/desktop/src/ace_host.rs`（若涉及宿主清单） |
| **B07** | `auto-man` + `auto-ui` + `auto-os` | 公开入口四格联调（AV / A2R × 独立窗 / 独立 RQHost），验证路由、错误与 Windows 原入口零回归 | 仅联调与集成测试，不各自重写 B02～B05 接口定义 |

---

## 9. 版本化离线 Aunix OpenSSL SDK（PLAN-264 SD-01，2026-12-19）

- `scripts/aunix_sdk.py` 提供 `import` / `verify` / `probe` / `target_env` 离线目标依赖入口，将 Aunix 同一 Nix 代际与同一 derivation 的 `dev_output`（`include/openssl/`）和 `lib_output`（`libssl.so.3`、`libcrypto.so.3` 与无版本 `.so` 副本）导入为无符号链接、路径相对化且可搬迁的 sysroot 目录。
- `source.json` 强制校验 `dev_output` 与 `lib_output` 同属同一 `derivation_id`（拒绝同版本不同 derivation 混装）；`sysroot-manifest.json` 不含自哈希，消费前必须以独立预期 `--sdk-sha256` 校验目录集合、正文摘要、链接名副本、ELF64 `x86_64` 与 `DT_SONAME`。
- `scripts/prepare_autoui_linux.py::ensure_openssl_sysroot` 增加 `--offline-sdk` 与 `--sdk-sha256` 离线兼容模式：零 SSH、拒绝缺少 `schema_version == 1` 的旧 `plan-153` 元数据；保留原 Windows 受控取件路径兼容。

---

## 10. ARM64 开发配置与 x86-64 发行配置分离（PLAN-263 SD-02，2026-12-19）

- **Spark ARM64 X11 开发构建**：显式使用 `--features linux-x11`（如 `cargo build --locked -p auto-ui-runtime --example ui_counter --features ui-iced,linux-x11` 与 `cargo build --locked -p auto-ui-tools --bin auto-ui-tool --features linux-x11`）；原生 X11 会话已验 `0→1→2→1`、双实例隔离、无显示 `rc=101` 与重开恢复。
- **Aunix x86-64 纯 Wayland 发行构建**：禁止开启 `linux-x11`；`auto-ui-tools` 默认特性（`ace-vue`/`ace-bridge`）与 `--no-default-features` 均保持纯 Wayland（内置进程内 `inproc://ui980_native`），通过 X1+X2 产出 `ELF64 x86-64`、`max_glibc=2.39`、零 X11 `NEEDED`/`nm` 的产物。误投入真实 ARM64 ELF64 的自洽包副本在调用 `ldd` 前即被静态拒收。

---

## 11. ARM64 开发启动入口、防递归与原子发布回滚（PLAN-271 SD-02，2026-12-19）

- **开发启动入口**：`emit-aunix-a2r-app launch-dev --package-target spark-arm64-dev --pkg <dir> --release <file> --render-mode <independent|rq> [--dry-run] [--trace-script <csv>]` 强校验 `linux/aarch64` 宿主、`spark-arm64-dev` 目标、必选 `--release`、渲染模式白名单及完整包完整性后以 `Command::new` 零 shell 直启；缺凭据/错架构/错模式一律零启动拒绝。
- **Linux `RenderBase::Rq` 失败关闭**：生成模板在 `#[cfg(not(target_os = "linux"))]` 下才调用 `ensure_rqhost_ready()`，避免 Linux 预编译包在缺独立 `rqhost` 时递归孵化自身或回退本地窗；实测缺宿主立即返回 `rc=1`（`connect <pipe>: No such file or directory`）。
- **三阶段原子回滚**：`finalize_package_atomic_for_target` 以临时文件 + `fs::rename` 原子发布 `<app>.release.json`，并在 `verify`、`promote`、`release` 任一阶段失败时完整回滚 `target_dir`，保持旧包与旧凭据逐字节一致。`OS-099` 发行端 x86-64 限制保持不变。

---

## 12. Spark 交叉候选的 Aunix 纯 Wayland 接收实证（PLAN-265 SD-02，2026-12-19）

- **纯 Wayland 产物特征**：Spark X1+X2（指纹 `a605934d...` + OpenSSL 3.6.5 SDK `2a03c101...`）产出的 `original/counter`（`elf_sha256=47fc1e6e...`）与 `inc2/counter`（`elf_sha256=a2178e06...`）均为 `ELF64 LE DYN (PIE) X86-64`、`interp=/lib64/ld-linux-x86-64.so.2`、`NEEDED=[libssl.so.3, libcrypto.so.3, libm.so.6, libc.so.6, ld-linux-x86-64.so.2]`（零 X11）、`max_glibc=2.39`。
- **只读无编译器接收验证**：Aunix `session 240`（`unset DISPLAY`、`WAYLAND_DISPLAY=wayland-1`、`PATH=/usr/bin:/bin`、隔离 `HOME`/`XDG_*`、`chmod -R a-w`）预检 SHA-256 与跨清单拒绝后：
  - `--trace-script "key:ArrowUp,button:+"` 实测 `original` `0→1→2`、`inc2` `0→2→3`；
  - `independent` 均成功拉起并干净退出；
  - `AUTO_RQHOST_WELLKNOWN` 缺宿主均失败关闭（`rc=1`），无独立窗回退；
  - 经同期 X1+X2 纯 Wayland `auto-ui-tool rqhost`（`sha256=1f903e84...`）均达 `first frame`（`480x320`），宿主退出后分别以 `8ms` / `7ms` 完成 `HostLost` EOF 退出（`app_rc=0`），`readonly_sha_unchanged=true` 且零残留进程。
- **已知环境边界**：Aunix `/run/current-system/sw/bin/` 未安装 `ui-desktop`/`auto-rqhost`（本次 `rq` 由交叉构建 `auto-ui-tool rqhost` 承担）；`cosmic-screenshot --interactive=false` 在无头 portal 会话超时（`rc=124`）；同提交 Windows 参考构建位于 Linux Spark 宿主边界外（未声称双端已重跑）。
