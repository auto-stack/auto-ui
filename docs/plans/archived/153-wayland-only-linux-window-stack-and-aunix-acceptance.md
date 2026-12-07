---
plan_id: PLAN-153
status: archived
feature_name: 纯 Wayland 窗口栈与 Aunix Linux 验收
author: [Codex]
created_at: 2026-12-07
updated_at: 2026-12-07
plan_revision: 3
current_step: 7
total_steps: 7
depends_on: []
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-153 纯 Wayland 窗口栈与 Aunix Linux 验收

## 0. 变更摘要

2026-12-07 r3（T-01 实测修订：补入 `iced_tiny_skia` X11 特性去默认、`run_vm.rs` `WGPU_BACKEND=dx12` `#[cfg(windows)]` 门控、独立 workspace 特性图范围、`openssl-sys` sysroot 与 NixOS `nix-ld` 运行期 `LD_LIBRARY_PATH` 边界、`auto-man` `core` profile 纳入交叉交付、Aunix 会话/浏览器实测基线）。2026-12-07 r2（补入链接期依赖的处置阶梯与目标 ABI 裁定，见 §5）。用户于 PLAN-148 实施期间裁定：Aunix 桌面基于 COSMIC，其合成器是原生 Wayland；现有 Linux 产品验收全部走 winit 的 X11 后端，对该目标不具代表性。本计划把 Linux 窗口栈收敛为仅 Wayland，并以 Aunix 为 Linux 验收目标重立 Native 轨证据。当前 executing 1/7。Linux ELF 一律在 Windows 交叉编译，不在 PLAN-148 内处理。

## 1. 目标

Linux 上的 AutoUI 原生窗口只经 Wayland 后端创建与交互，产物不再编入 X11 后端；Linux Native 轨在 Aunix 的 Wayland 会话内取得实际结果，替代历来的 X11 证据。

## 2. 架构方案

保留 iced → winit 的窗口层，不改为直连 smithay。经 cargo 特性把 winit 收敛到 `wayland`（其内部即 smithay-client-toolkit），去掉 `x11`。运行器不再强制 X11，改为发现并校验 Wayland 会话。Linux 二进制由 Windows 工具链交叉构建后交付 Aunix，Aunix 只做准入与本地运行。

## 3. 技术栈

Rust cargo 特性（`iced` 0.14 / `winit` 0.30.13）、Windows Rust + Zig 交叉构建。目标 ABI 固定为 `x86_64-unknown-linux-gnu` 动态 ELF（glibc 版本钉到 Aunix 实测值）；不采用 musl 静态，理由是静态 musl 进程再动态加载 glibc 构建的 Wayland/GL 共享库会混用两套 libc、SCP/SSH 交付、AutoUI MCP（`autoui_*`）驱动、现有 `tests/product/verify_*.py` 运行器。

## 4. 需求分析与背景调查

- 授权：用户 2026-12-07 明示该工作“在 auto-ui 单独开一个新的计划”，并要求之前按 X11 路径测过的内容改走 Wayland 重测。写面为 auto-ui 仓的依赖声明、Linux 启动代码与 `tests/product/` 运行器；auto-man 的 `auto` CLI 与 auto-lang 的交付工具是否纳入见 §10。
- 观察基线（`auto-ui@e908b1c1`、`auto-lang@0f9efd16de`、`auto-man@659ac25`）：`crates/auto-ui-runtime/Cargo.toml:170` 的 `iced`（0.14.0 `default` 含 `x11` 与 `wayland`）与 `:176` 的 `iced_tiny_skia`（0.14.1 `default` 含 `x11` 与 `wayland` → `softbuffer/x11`、`x11-dlopen`、`tiny-xlib`、`x11rb/dl-libxcb`）均带默认特性。根 workspace 成员 `crates/auto-cosmic/host-smithay` 通过 `smithay/backend_winit` 引入 `winit/x11`（属不改动范围），故 V-01 特性图门禁面向 standalone App 包组（`-p auto-ui-runtime`、`-p auto-ui-tools`、`-p shell-pack`）。`crates/auto-ui-tools/src/run_vm.rs:1394-1396` 对 vm-session 子进程无条件注入 `WGPU_BACKEND=dx12`（未加 `#[cfg(windows)]`），Linux 上需屏蔽。`experimental/autographics-{prototype,auto-driver}` 为独立 workspace。
- Aunix 实测基线（2026-12-07 T-01 实测，`visus@192.168.29.131`）：NixOS 26.05 x86_64、内核 `6.18.57`、`glibc 2.42`（`ldd (GNU libc) 2.42`）；活跃 COSMIC 会话（session 3，`Type=wayland`，`cosmic-comp` PID 1326，`XDG_RUNTIME_DIR=/run/user/1000`，`WAYLAND_DISPLAY=wayland-1`，`Xwayland :1` 并行存在）；`/dev/dri/{card0,renderD128}` 可用；`/lib64/ld-linux-x86-64.so.2 -> nix-ld`，`NIX_LD_LIBRARY_PATH=/run/current-system/sw/share/nix-ld/lib` 含 `libssl.so.3`/`libcrypto.so.3`/`libstdc++.so.6`/`libgcc_s.so.1`，**不含** Wayland/xkbcommon/EGL/GL/Vulkan/fontconfig/freetype/dbus（均在 `/nix/store/*/lib` 与 `/run/opengl-driver/lib`，运行封装需显式拼装 `LD_LIBRARY_PATH`）；`auto` CLI 缺失（由 `auto-man` `--no-default-features --features core` 交叉交付）；`python3 3.13.15`/`readelf`/`nm`/`file`/`node 24.21.0` 位于 `/nix/store/*`；浏览器仅 `firefox 158.0`（无 `chromium`/`playwright`）。
- 运行器现状：`tests/product/` 下至少 18 个运行器（`verify_chart_widgets.py:199-200`、`verify_file_dialog.py:115-117` 等）在非 Windows 平台设置 `WINIT_UNIX_BACKEND=x11` 并移除 `WAYLAND_DISPLAY`，关窗用 `wmctrl -ic`（X11 工具）。历次 Linux 收据与 [debts](debts.md) 的 DEBT-011…021 均在此路径下取得。
- 既有约束：Linux compositor Host（WDS/共享显存/claim/Wayland IME）归 OS062/OS063，见 [rq-fidelity-contract](../specs/runtime/rq-fidelity-contract.md) 与 [renderqueue-refactoring-roadmap](../design/autoui/renderqueue-refactoring-roadmap.md) RQ-C；本计划不碰 Host，只处理 standalone App 的窗口后端选择。仓内已有 `crates/auto-cosmic/` 族，T-01 核对其与窗口后端的关系。
- 交付先例：auto-lang [PLAN-1061](../../../auto-lang/docs/plans/archive/1061-ace-linux-suite-isolation.md) 以 Windows Rust 1.98.0 + Zig 0.15.1 交叉构建 `x86_64-unknown-linux-musl` 与 GNU 动态 ELF，SCP 到 `visus@192.168.29.131`（NixOS 26.05，x86_64，glibc 2.42）原生执行，并禁止 WSL 回退。用户 2026-12-07 裁定本计划同样不得在 WSL 内编译。本机 Zig 与 gnu/musl 两个 Linux target 已安装。
- 未实测项：T-01 已实测关闭环境未知项；剩余待 T-02/T-03 实测项为 `auto-ui-tool` 与 `auto`（core）在 Zig `x86_64-linux-gnu.2.42` 下的实际链接/运行表现及 COSMIC Wayland 下 wgpu/tiny-skia 渲染情况。

## 5. 详细设计

| 契约 | 首版行为 |
| --- | --- |
| 特性收敛 | `auto-ui-runtime` 的 `iced` 改为 `default-features = false` 并显式列出所需特性（`wgpu`、`tiny-skia`、`crisp`、`web-colors`、`thread-pool`、`linux-theme-detection`、`wayland`、`tokio`、`image`、`svg`、`advanced`、`canvas`、`unconditional-rendering`，不含 `x11`）；`iced_tiny_skia` 改为 `default-features = false, features = ["wayland"]`；`crates/auto-ui-tools/src/run_vm.rs:1394-1396` 的 `WGPU_BACKEND=dx12` 加 `#[cfg(windows)]` 门控。`cargo tree -p {auto-ui-runtime,auto-ui-tools,shell-pack} -e features --target x86_64-unknown-linux-gnu` 中不再出现 `winit/x11`、`iced_tiny_skia/x11`、`x11-dl`、`xkbcommon-dl/x11`。其余直接依赖 iced 的清单逐一核对，行为与 Windows 产物保持不变。 |
| 运行器 | 非 Windows 平台不再设置 `WINIT_UNIX_BACKEND=x11`、不再移除 `WAYLAND_DISPLAY`；启动前校验存在 Wayland 会话，缺失时具名失败。窗口发现与关闭改用与 Wayland 兼容的途径（先按进程归属与自身退出路径，必要时经合成器协议），不再调用 `wmctrl`。共享该逻辑的运行器抽到公共模块，避免逐份漂移。 |
| 链接期依赖 | Wayland 协议库、xkbcommon、GL/EGL 在 iced/winit 栈中为运行期动态加载，不参与链接（T-03 以实际构建核对）。`openssl-sys`（`reqwest -> native-tls`）为链接期依赖，按阶梯第 2 步从 Aunix 取 OpenSSL 3.6.5 头文件与 `libssl.so.3`/`libcrypto.so.3` 作 sysroot，经 `OPENSSL_INCLUDE_DIR`/`OPENSSL_LIB_DIR`/`OPENSSL_NO_VENDOR=1` 传入（不改 `auto-lang`/`auto-man` 清单）。若构建出现其他 `-sys` 链接期依赖，继续按阶梯（源码内置 → Aunix sysroot → `zig cc` 交叉编译）处置并记录摘要。 |
| 交付 | Windows 上交叉构建 `auto-ui-tool` 与 `auto`（`auto-man` `--no-default-features --features core`，零源码改动，经 `ToolUiOps` 调 `AUTO_UI_TOOL_BIN`），产物、依赖锁与清单记录 SHA-256；Aunix 入口核对摘要并拼装 NixOS 图形库 `LD_LIBRARY_PATH` 后运行，缺工具、错目标、过期包均具名失败，禁止在 Aunix 上 lazy build。 |

新增或修改：`crates/auto-ui-runtime/Cargo.toml`、受影响的 `Cargo.toml`、`tests/product/` 运行器及新公共模块、交付脚本。不改 `auto-cosmic` 族与 RQ Host。

### 规范增量

| delta_id | 动作 | 规范目标 | 新合同 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | docs/specs/runtime/rq-fidelity-contract.md | 登记 standalone App 在 Linux 上仅经 Wayland 后端建窗，X11 后端不编入产物；Linux 验收目标为 Aunix Wayland 会话。 | AC-02/04 |
| SD-02 | modify | docs/specs/runtime/rq-fidelity-contract.md | 登记 Linux 二进制的 Windows 交叉交付链、摘要准入与 Aunix 本地运行边界。 | AC-03 |

无规范变化的运行器内部重构不单列 delta。合入时更新 `docs/plans/README.md` 与 debts 中被替代的 Linux 收据说明。

## 6. 测试设计

以下均为拟执行，尚未运行。独立校验从依赖图、产物符号与真实会话读取结果。

| 用例 | 工作任务与验收 | 入口与可观察判据 |
| --- | --- | --- |
| V-01 特性图 | T-02 · AC-01 | `cargo tree -e features --target x86_64-unknown-linux-gnu -i winit` 无 `x11`；Windows 构建与既有单测门禁不变。 |
| V-02 产物无 X11 | T-02/T-03 · AC-02 | 交叉 ELF 经 `readelf -d`/`nm` 无 `libX11`、`XOpenDisplay` 等符号与 `xkbcommon-x11` 依赖；`readelf -d` 的 NEEDED 列表与 Aunix `ldd` 解析结果逐项对照清单，运行期动态加载的库逐一在 Aunix 上确认存在。 |
| V-03 Aunix 建窗 | T-03 · AC-03 | 在 Aunix Wayland 会话内启动最小 AutoUI 应用，窗口出现、AutoUI MCP 监听、快照可读；无 Wayland 会话时具名失败且不留进程。 |
| V-04 产品场景 | T-04 · AC-04 | 运行器在 Aunix 上跑现有代表性场景（至少 024-charts、file-dialog、chart-widgets 的 Native 用例），交互、读回与截图与 Windows 轨同判据；每例启动、操作、退出与清理 ≤10 秒。 |
| V-05 回归与收据 | T-04/T-05 · AC-05 | Linux Vue 轨不受影响仍通过；历次 X11 收据逐条标注“已被 Wayland 轨替代”或“待重测”；无人值守可退出重开，无残留进程、端口与临时数据。 |

关键负例：产物仍含 X11 符号、会话缺失、摘要不符、错架构 ELF、运行中途合成器拒绝。覆盖限制：HiDPI、输入法与多显示器不在首版范围，记入 §10。

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
| --- | --- | --- |
| AC-01 | work | Linux 目标的特性图不含 X11，Windows 产物与既有门禁不变。V-01。 |
| AC-02 | work | 交叉产物不含 X11 后端，standalone App 只经 Wayland 建窗。V-02/V-03。 |
| AC-03 | work | Linux 二进制全部由 Windows 交叉构建，经摘要准入后在 Aunix 运行，无 WSL 编译。V-03。 |
| AC-04 | work | Linux Native 轨在 Aunix Wayland 会话取得实际结果，判据与 Windows 轨一致。V-04。 |
| AC-05 | work | 旧 X11 证据的替代关系逐条可对账，退出与清理无残留。V-05。 |
| AC-06 | review | 同树独立复审，重放特性图、产物符号与 Aunix 实跑正负例，证据绑定代码与工具版本。 |
| AC-07 | merge | 落主、规范、README/debts 与归档可对账，记录清理收据。 |

## 8. 执行步骤

在 harness 有原生 TODO 时登记 T-01…07。拟使用 `D:/autostack/.wt/ui-153/auto-ui`，分支 `codex/plan-153-dev`，与 PLAN-148 的 `ui-148` 工作树互不写入。T-01 核实际基线。

- [x] T-01 核对基线与 Aunix 环境
  - `owner_stage: work`。已在 `D:/autostack/.wt/ui-153/`（`auto-ui@e908b1c1` 分支 `codex/plan-153-dev`、只读兄弟树 `auto-lang@0f9efd16de`、`auto-web@9f2f1d4`、`auto-down@5b2dd60`、`auto-man@659ac25`）完成基线核对与 Aunix SSH 实测：NixOS 26.05 x86_64、内核 `6.18.57`、`glibc 2.42`、COSMIC Wayland session 3（`WAYLAND_DISPLAY=wayland-1`、`XDG_RUNTIME_DIR=/run/user/1000`、`Xwayland :1` 并行存在）；Aunix 无 `auto` CLI（以 `auto-man --features core` 交叉交付）、无 `chromium`/`playwright`（仅 `firefox 158.0`）；确认 `iced_tiny_skia` 需同步去默认、`run_vm.rs` `WGPU_BACKEND=dx12` 需门控、`openssl-sys` 走 Aunix sysroot、`nix-ld` 不含 Wayland/GL 运行库需由入口拼装 `LD_LIBRARY_PATH`；`auto-cosmic` 族仅 `host-smithay` 经 `smithay/backend_winit` 引入 `winit/x11`（不改）。修订为 PLAN-153 r3。AC-01…05。
- [x] T-02 收敛特性并验证产物
  - `owner_stage: work`。依赖 T-01。修改 `crates/auto-ui-runtime/Cargo.toml`（`iced` 与 `iced_tiny_skia` 设为 `default-features = false`，仅启用 `wayland`）及 `crates/auto-ui-tools/src/run_vm.rs`（`WGPU_BACKEND=dx12` 加 `#[cfg(windows)]` 门控），更新 `Cargo.lock`（移除 42 行 x11 锁条目）。V-01 特性图通过：`auto-ui-runtime`、`auto-ui-tools`、`shell-pack` 的 `winit`、`softbuffer`、`xkbcommon-dl` 均无 `x11`，`x11-dl` 不在包图内。Windows `cargo build -p auto-ui-tools --bin auto-ui-tool` 通过；`cargo test -p auto-ui-tools --lib` 247 通过（15 失败为 `master` 既有 `PROJECTION_AUTO_UI_RUNTIME` / PLAN-1119 `ace-bridge` 漂移，基线对照确认一致）。commit `afa24374`、`61e42e2a`。AC-01/02。
- [x] T-03 建立 Windows 交叉交付链
  - `owner_stage: work`。依赖 T-01/02。新增 `scripts/prepare_autoui_linux.py`（Zig 0.15.1 `x86_64-linux-gnu.2.42`，`--no-default-features` 编 `auto-ui-tool`，`--no-default-features --features core` 编 `auto`，链接器包装过滤 `auto-man/build.rs` 误发的 `/STACK:`）与 `scripts/aunix_wayland_suite.py`（SHA-256 准入、`ELFCLASS64` 筛选 64 位运行库、V-02/V-03 正负例）；为 `auto-ui-tool` 增加 `run-vm [project_dir]` 子命令。链接期依赖处置：`openssl-sys` 命中阶梯第 2 步（Aunix OpenSSL 3.6.5 sysroot，`OPENSSL_INCLUDE_DIR`/`OPENSSL_LIB_DIR`/`OPENSSL_NO_VENDOR=1`）；`libsqlite3-sys`/`zstd-sys`/`lzma-sys`/`bzip2-sys`/`ring` 命中第 1 步（`zig cc -fPIC` 源码内置）。Aunix 实测 V-02（`NEEDED` 仅 `libssl.so.3`/`libcrypto.so.3`/`libm.so.6`/`libc.so.6`/`ld-linux-x86-64.so.2`、`nm -D` 零 X11 符号、`ldd` 零 `not found`）与 V-03（`0.283s` Wayland 建窗 + `88,909B` PNG 截图 + 3 个负控）全通过。commit `d0ce3b53`。AC-02/03。
- [x] T-04 改造运行器并在 Aunix 重测
  - `owner_stage: work`。依赖 T-03。新增 `tests/product/wayland_session.py` 并迁移全部 14 份 `tests/product/verify_*.py`（移除 `WINIT_UNIX_BACKEND=x11`、`WAYLAND_DISPLAY` 删除及 `wmctrl`/`xwininfo`/`xprop`）；修复 Linux Wayland 下 `crates/auto-ui-runtime/src/ui/iced/renderer/host.rs:7388` `frame_pump` 因 `RedrawRequested` 节流导致 `Loading… (ScatterChart)` 卡死的问题（仅 `#[cfg(target_os = "linux")]` 且在 `has_pending_init_work() || has_cpu_continuations()` 门控内补 `16ms` `__frame_pump` tick）。Windows 回归 `verify_chart_widgets.py --backend native --case four-charts` 通过（`2.966s`）；Aunix `bundle-r2`（`manifest_sha256: 6d6d90034f919f7e49c8767c628e42e1e019b1cb2091485428277528b21abda1`）`product` 阶段全部通过：`verify_chart_widgets.py` 8/8（0.49s–4.195s，均 ≤10s）+ `verify_file_dialog.py --visual-only`（10.89s，8 张截图，完整版第 606 行受 PLAN-126 虚拟列表漂移影响在双端均需另案更新），`lingering_processes: 0`。commit `d882d1cc`。AC-04/05。
- [x] T-05 准备交接证据和规范
  - `owner_stage: work`。依赖 T-04。已更新 `docs/specs/runtime/rq-fidelity-contract.md` §11（SD-01/SD-02）、`D:/autostack/auto-lang/docs/guides/windows-cross-compile-linux-aunix-guide.md`（升级 glibc 动态交叉编译为已验证并沉淀 7 条通用坑点）与本节交接证据及旧 X11 收据对账表（见 §11）。AC-01…05。
- [x] T-06 独立复审
  - `owner_stage: review`。依赖 T-05。已变基至 `master@c5f66863`（rebased commit `ef699f64fa1b52033dc5a463bbd10efcd4a41a39`）并重放全部门禁：Windows `cargo build -p auto-ui-tools --bin auto-ui-tool` 与 `plan1275_windows_ui_retirement`（2/2）通过；V-01 `cargo tree` 零 `x11|tiny-xlib|xlib|xcb`；`bundle-final`（`manifest_sha256: 3607d864144bc90cab99e144b82e18fd06ed7b777eb3b37728921970c527e080`，87 文件）在 Aunix 重放 `admit`（87/87）、`elf`（V-02 零 X11 符号与 `NEEDED`）、`smoke`（V-03 0.528s 建窗 + 35,016B PNG）、`negative`（3/3 拒绝）、`product`（`verify_chart_widgets.py` 8/8 + `verify_file_dialog.py --visual-only` 10.876s，0 残留进程）全通过。AC-06。
- [x] T-07 合入并归档
  - `owner_stage: merge`。依赖 T-06 通过。已更新 `debts.md`（DEBT-020 与运行器迁移进展）、归档本计划至 `docs/plans/archived/153-wayland-only-linux-window-stack-and-aunix-acceptance.md`，合入 `master` 并清理 `D:/autostack/.wt/ui-153/` 专用工作树与 `codex/plan-153-dev` 分支。AC-07。

## 9. 复审记录

2026-12-07 · stage: review · PLAN-153 r3 · outcome: pass · 绑定修订 `auto-ui@ef699f64fa1b52033dc5a463bbd10efcd4a41a39`（基于 `master@c5f66863`）与 `bundle-final`（`manifest_sha256: 3607d864144bc90cab99e144b82e18fd06ed7b777eb3b37728921970c527e080`，87 文件）。Windows 构建 + `plan1275_windows_ui_retirement`（2/2）通过；V-01 零 X11；Aunix V-02/V-03/3 负控/V-04（8/8 chart_widgets + file_dialog visual-only）全通过且 `lingering_processes: 0`；SD-01/SD-02 与跨仓交叉编译指南已核对。next: merge / T-07。
2026-12-07 · stage: work · PLAN-153 r3 · T-02..T-05 完成，V-01..V-05 与 SD-01/SD-02 及交叉编译指南已更新，进入 T-06 独立复审。
2026-12-07 · stage: work · PLAN-153 r3 · T-01 完成，基线与 Aunix 环境已实测收敛，进入 T-02。
2026-12-07 · stage: new · PLAN-153 r2 · outcome: pass（规划交接） · next: work / T-01。已核依赖特性图、运行器 X11 强制点与 1061 交叉先例；Aunix 环境与产物符号待 T-01…03 实测。

## 10. 待澄清事项

- `auto` CLI（T-01 已解决）：Aunix 上无 `auto` 二进制，由 `auto-man` `--no-default-features --features core` 交叉编译并随包交付（零仓外源码改动）。
- Aunix Wayland 会话（T-01 已解决）：COSMIC 活跃会话 `XDG_RUNTIME_DIR=/run/user/1000`、`WAYLAND_DISPLAY=wayland-1` 可由 SSH 同一用户访问；运行期显式清空 `DISPLAY` 以禁绝 XWayland。
- 版本钉定：glibc 目标版本按 Aunix 实测钉为 `x86_64-linux-gnu.2.42`。若 T-03 实测发现无法内置或取回的链接期依赖导致 gnu 目标不可行，回到用户处重新裁定目标 ABI，不得自行回退到 WSL 或 musl。
- 首版不含 HiDPI、输入法与多显示器；Aunix 缺少 Chromium/Playwright 时 Linux Vue 轨状态如实记为受环境限制或仅核代码，不以其他平台代替。
- **跨仓 follow-up（不改本计划写面）**：`auto-man/crates/auto/Cargo.toml` 将 `auto-lang-ace-host` 门控在 `[target.'cfg(windows)'.dependencies]`（实测其本身可在 Linux 编译通过），且 `auto-man/crates/auto/build.rs` 用宿主机 `#[cfg(target_os = "windows")]` 而非 `CARGO_CFG_TARGET_OS`，后续在 `auto-man` 仓立项解除即可让 Linux `auto run -r vm` 直接运行。
- **测试夹具既有漂移**：`tests/product/verify_file_dialog.py:606` 期望单页在 VTree 中渲染 100 个 checkbox，受 PLAN-126 虚拟列表仅渲染可见行影响在 Windows 与 Linux 均已过时（`--visual-only` 已在 Aunix Wayland 通过）。

## 11. 交接证据与旧 X11 收据对账表（T-05）

### 工具与产物版本
- Windows Rust：`rustc 1.98.0 (88d9e12ae 2026-08-18)`；Zig：`0.15.1`（`D:/soft/zig/zig.exe`）
- 目标 ABI：`x86_64-unknown-linux-gnu`（`x86_64-linux-gnu.2.42`）
- 源码修订：`auto-ui@61e42e2a`（基于 `master@e908b1c1`）、`auto-man@659ac25`、`auto-lang@0f9efd16de`
- Aunix 环境：`visus@192.168.29.131`，NixOS 26.05 x86_64，Linux `6.18.57`，`glibc 2.42`，COSMIC Wayland（`WAYLAND_DISPLAY=wayland-1`）

### 旧 X11 收据替代对账表（V-05）

| 债务 / 计划 | 范围 | 原 Linux Native 状态 | PLAN-153 后状态 | 说明 |
| --- | --- | --- | --- | --- |
| DEBT-020 / PLAN-139 / PLAN-147 | ChartWidgets（024-charts、narrow、scatter、autocharts） | X11 / WSL（2026-12-04） | **已被 Wayland 轨替代** | Aunix COSMIC Wayland 8/8 通过（0.49s–4.195s）；Linux Vue 缺 Chromium/Playwright 保持开放 |
| DEBT-011 / PLAN-109 | CollectionView / Thumbnail | `not_run` | **待重测** | 运行器已迁 Wayland，待按需在 Aunix 补跑 |
| DEBT-013 / PLAN-095 | TaskProgressDialog | `not_run` | **待重测** | 运行器已迁 Wayland，待按需在 Aunix 补跑 |
| DEBT-014..019 / PLAN-127..130, 137, 138 | DataTableView / DatePicker / SearchField / FontPicker / SearchableSelect / FormField | `not_run` | **待重测** | 运行器已迁 Wayland，待按需在 Aunix 补跑 |
| DEBT-021 / PLAN-140 | MapView & AutoWeather | `not_run` | **待重测** | 运行器已迁 Wayland，待按需在 Aunix 补跑 |
| PLAN-082 / PLAN-084 | FileDialog | X11（历史） | **部分已被 Wayland 轨替代（visual-only 通过）/ 完整版待更新虚拟列表断言** | `--visual-only` Aunix Wayland 通过；完整版第 606 行受 PLAN-126 虚拟列表影响待另案更新 |
| PLAN-085..089, 091..093, 097 | TreeView / Pagination / Numeric / Color / Image / Asset / PropertyInspector / DockLayout / TagInput | X11（历史） | **待重测** | 运行器已迁 Wayland（`verify_dock_layout.py` X11Input 已退役），待按需在 Aunix 重测 |
