---
plan_id: PLAN-286
status: archived
feature_name: "M3 B09 · Linux 图形、缩放与媒体设备"
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 2
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui/runtime]
current_step: 6
total_steps: 6
---

# PLAN-286 · M3 B09 · Linux 图形、缩放与媒体设备

## 0. 变更摘要

**Spark 主办。** 建立真实设备、缩放和媒体生命周期的可重复测试，分列硬件和软件渲染。

## 1. 目标

验证目标显示设备、字体缩放、图像刷新、播放、停止及关窗清理。给 D06 提供具体可用和不可用的设备组合。

## 2. 架构方案

沿现有 AV/A2R → View → 本地或 RQ 渲染路径观测帧、媒体时钟与资源。用同一仓内可用的无声测试画面核实连续帧，设备能力按实测分类。

## 3. 技术栈

Rust、Iced、wgpu、X11、Wayland、RenderQueue、现有媒体服务。Spark 使用 Linux ARM64 原生工具。涉及目标系统时，由 Windows 侧在 Aunix x86-64 上单独回验，记录两端的来源差额。

## 4. 需求分析与背景调查

[联合排期](../../../../auto-lang/docs/design/strategy/v06-m3-delivery-roadmap.md#wave-4) · [状态与执行顺序](../../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md) · [当前合同](../../specs/runtime/rq-continuous-media.md)。规划时 auto-ui 为 `8d42e2d4df`，语言仓为 `00145dec1b`，UI 为 `8d42e2d4df`，AutoOS 为 `cddc39e38b`。开工时重新核对实际采用提交、依赖锁与活动写入者。

UI-279 和 OS-103 的软件渲染样本不证明硬件加速。参考[媒体控件](../../specs/ui/media-player.md)和[UI-279 指南](../../guides/spark-weston.md)。

**前置和交接。** B02、B04 已交。先准备样本和设备识别。接 [UI-261](../261-m3-desktop-input-and-file-services.md) 的 B06 焦点与输入结果做目标验收，向 [OS-108 · D06](../../../../auto-os/docs/plans/108-m3-release-candidate-freeze.md) 交能力表。与 UI-278 错开真实桌面操作。

## 5. 详细设计

1. 记录设备名称、实际后端与驱动、输出比例、分辨率、软硬件证据及切换原因。对照相同布局的字形边界、坐标和命中。
2. 复用 `crates/auto-ui-runtime/tests/plan116_av_media_widget.rs`、`plan116_av_package_media.rs` 与工具端 `media_player_component.rs`，对新旧两帧核时间戳、渲染和回收。
3. 停止、切换源、设备不可用、关闭及宿主断连后核队列、缓冲与解码任务。只在测试进程模拟缺件，不改宿主设备设置。

### 规范增量

SD-01 · 沿用 `docs/specs/runtime/rq-continuous-media.md`，本案验证既有合同，无新增公共行为。AC-02、03 的结果记入报告。若需要改变接口或扩大支持范围，先交责任仓复核并修订计划。

路线状态跟随实际证据更新，开发机、安装机及未执行项分列。历史归档保持原验收范围。

## 6. 测试设计

均待执行。按原配置记录主机、命令、退出码、实际分母、耗时、原始失败、重放、排除、产物摘要与回收。无样本、缺件或未触达业务保持待验。

先核实际 feature 和测试清单。原定的 `--features linux-x11` 单用在 Spark 上只编译出 0/0 个用例：`plan116_av_media_widget.rs` 受 `ace-bridge` 门控，`plan116_av_package_media.rs` 受 `cfg(all(windows, ace-bridge))` 门控，后者只能在 Aunix 执行。实际命令为 `cargo test --locked --offline -p auto-ui-runtime --features linux-x11,ace-bridge --test plan116_av_media_widget --test plan116_av_package_media` 与 `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test media_player_component`。按当前媒体样本入口在 Spark 与 Aunix 分别操作。

- **V-01**　记录真实设备与软件回退指纹，不能只看环境变量。
- **V-02**　两种缩放复验中文布局、图像、连续重绘和指针命中。媒体播放推进、暂停稳定、切换后只见新源。
- **V-03**　坏源、设备不可用、快速关闭和重开，无失效帧或滞留任务。
- **V-04**　Aunix Wayland 核实际设备及两种窗口模式。软件渲染单列，未获得硬件时保留原需求差额。

## 7. 验收标准

- AC-01 · work · V-01 核清来源、实际入口、依赖与原失败，具备可复建输入。
- AC-02 · work · V-02 实际绘制、命中和媒体状态均有可复核结果。
- AC-03 · work · V-03、04 降级可辨、重开正常、目标设备覆盖明确。
- AC-04 · review · 独立复核实际生产与消费路径、差异、负控和 SD-01。未解决的必验缺口保持开放。
- AC-05 · merge · 复核冻结版本与受影响验证集。合入后核对报告、规范影响、交接、归档及本案材料和专树清理。

## 8. 执行步骤

获准后使用独立专树 `~/.codex/worktrees/ui-286/auto-ui`，分支 `codex/ui-286`。主检出仅做计划簿记。材料登记到 `~/autostack/plan-artifacts/plan-286/auto-ui/`，按机器和轮次隔离，原始日志不入库。禁止在树内建链接，清理前按仓规做归属与守卫检查。

- [x] T-01 · work · 核 §4 前置，核清样本、特性与硬件路径。 V-01，AC-01。
- [x] T-02 · work · 接 T-01，补两档缩放与逐帧观测。 V-02，AC-02。
- [x] T-03 · work · 接 T-02，核失败和释放。 V-02、03，AC-02、03。
- [x] T-04 · work · 接 T-03 和 §4 现场条件，归并目标机结果及未覆盖设备。 V-04，AC-03。
- [x] T-05 · review · 接全部 work，独立核 §7，记录于 `docs/reviews/plan-286.md`。AC-04。
- [x] T-06 · merge · 接 T-05，在冻结提交验证并交 `docs/reports/plan-286.md`，更新排期引用，归档和守卫清理。AC-05。

## 9. 复审记录

2026-12-20 · stage: work · r2 · outcome: execution_done（带开放缺口）。专树 `~/.codex/worktrees/ui-286/auto-ui`，分支 `codex/ui-286`，基线 `fc1a1622`，实施提交 `c86d96cb`（变基后 `f1773881`）。依赖专树（分离 HEAD、只读）：`auto-lang 0d6835774`、`auto-web 10db13179a`、`auto-down 48cd962fbd`。材料 `plan-artifacts/plan-286/auto-ui/spark/r01/`。

- **原失败（V-01）**。①`auto-ui` `Cargo.lock` 在 `fc1a1622` 缺 `ace-frontend-autoparser`（`auto-lang` 自 PLAN-017 起携带，规划基线 `00145dec1b` 已含），`--locked` 在任何构建前 `rc=101`。本分支补入该路径包的 10 行锁条目，无版本变更。②仅 `--features mpv-native` 时 `auto-ui-runtime` 库自身不编译（`mpv/contract.rs` 引用被 `mpv-widget` 门控的 `widget`），`mpv_engine`/`mpv_contract` 目标在其声明的 `required-features` 下不可构建，须加 `mpv-widget`。两项均未在本案修改合同，交 review 判定归属。
- **V-01**。`v01-device.txt`：Spark 会话 9776，Xorg `nvidia_drv.so` 580.82.09，NVIDIA GB10 `10DE:2E12`，`nvidia_icd.json` + `lvp_icd` 在册，唯一输出 `HDMI-0 3840x2560@50Hz`，`xdpyinfo` 162 dpi，`Xft.dpi 192`，`scaling-factor 0`，`text-scaling 1.0`。`card0` 为 `simple-framebuffer`，未被 Xorg 采用。中文字体 Noto Sans CJK。
- **V-02（进程内，tiny-skia）**。新增 `crates/auto-ui-runtime/tests/plan286_scale_media_lifecycle.rs`。视口比例 1.0 与 2.0 下中文标签原点、按钮命中点、媒体图像矩形逐项相等；字形 run 在两档下同为逻辑坐标；逻辑坐标命中 1 次，设备坐标按逻辑解读不命中。媒体 12 拍 12 个不同 `bitmap://` 身份且时间单调；暂停 6 次重绘保持末帧；切源后旧源身份消失，只剩新源。
- **V-03（进程内）**。错误长度与空键发布被拒，代次与在册帧不变；关闭后无帧，重开代次从 1 重新计，旧帧不再出现。无 libmpv 进程中 `MpvEngine::new()` 返回 `NoLibrary`，`is_available()` 为 false。
- **冻结运行（`c86d96cb`，`frozen/`）**。计划原文命令 0/0 与 1/1；修正命令 2/0；新增用例默认特性 3/3（0.271s/0.023s/0.088s），`mpv-widget` 4/4（0.267s/0.010s/0.088s/0.000s）；`mpv_engine` 7 通过、4 因无 libmpv 跳过；`mpv_contract` 2 通过、**13 因无 libmpv 跳过**（libtest 把 SKIP 行计入 passed，总数分别为 11 与 15；评审 F1 更正）。新用例无编译期构建子进程，均低于 10s。构建准备另计：全新专树首次构建约 47s/条，`mpv-widget` 首次约 19s。
- **真窗（Spark X11 会话 9776 解锁后，`v02-window/r01/`）**。新增探针 `examples/plan286_scale_window.rs`（`ui-iced`，自持 4 秒后自行关窗，写出 JSON）。每格的实际比例来自 `window::scale_factor`，重绘数来自 `window::frames()`，后端由 `ICED_BACKEND` 选定并以进程实际载入的驱动库佐证。

| 后端 | 缩放 | 实际比例 | 窗口（物理像素） | 重绘 / 发布帧（约 4s） | 载入的驱动库 |
|---|---|---|---|---|---|
| tiny-skia | 1.0 | 1 | 696×552 | 42 / 98 | 无 GPU 库（软件） |
| tiny-skia | 2.0 | 2 | 1336×972 | 14 / 98 | 无 GPU 库（软件） |
| wgpu | 1.0 | 1 | 696×552 | 130 / 107 | `libnvidia-eglcore`、`libGLX_nvidia` 580.82.09（硬件） |
| wgpu | 2.0 | 2 | 1336×972 | 124 / 105 | 同上（硬件） |
| wgpu + `VK_DRIVER_FILES=lvp_icd` | 1.0 | 1 | — | 466 / 99 | `libvulkan_lvp`、`libLLVM` 20.1（软件 Vulkan） |
| wgpu + `VK_DRIVER_FILES=lvp_icd` | 2.0 | 2 | — | 419 / 100 | 同上（软件 Vulkan） |

  截图确认两种后端、两档比例下中文标签、媒体画面与按钮均已上屏。软件事实在 2 倍比例下约 3.5 fps，跟不上 24 fps 发布；硬件与软件 Vulkan 均跟上。
- **真窗负控**。①默认特性（仅 `ui-iced`）构建的 winit 不含 X11 支持，建窗即失败（`rc=101`，`v02-window/r01-default-no-x11/`）：Linux X11 必须启用 `linux-x11`。②无显示（`env -u DISPLAY`，另设不存在的 `WAYLAND_DISPLAY`）：8 ms 内 `rc=101`，无窗口、无报告。③`WINIT_X11_SCALE_FACTOR=s1.0` 被 winit 拒绝，`rc=101`（`harness-err/`，本次是脚本取值错误）。
- **开放缺口（保持待验）**。①真实指针命中：按 UI-279 指南未向宿主发送测试键鼠，真窗 `clicks=0`，命中仅由进程内用例覆盖。②真实解码：本机无 libmpv、ffmpeg，`mpv_contract` 的坏源、换源、关闭重载、暂停用例未执行。③Wayland：本机无 weston/Xvfb 且无 sudo，Spark 嵌套 Wayland 未执行。④V-04 Aunix：本会话不可达，`plan116_av_package_media` 的 6 个用例与 Aunix Wayland 两种窗口模式待 Windows 侧回验。⑤进程内字形 run 为逻辑坐标，设备分辨率下的字形栅格化未做像素级比对。

2026-12-20 · stage: review · r2 · outcome: pass · `review_scope: final`。独立评审（只读子代理，独立上下文）对 `5610381b` 变基前的 `561038b1` 出具 [plan-286.md](../../reviews/plan-286.md)，`PASS`，6 条次要/琐碎发现（F1 计数更正已并入上文；F2 `GlyphInstance` 注释称物理坐标而生产端发逻辑坐标；F3 探针 `backend` 为请求值，硬件归属以载入库佐证；F4 设备坐标负控落在曲面之外；F5 时间戳断言为恒真；F6 评审复跑一格时会话转为锁屏，窗口 4 秒后自行关闭）。5 项开放缺口按本案“保持待验”规则接受。next: merge。

2026-12-20 · stage: merge · r2 · outcome: landed → archived。`master` 在开工后新增 Plan 030 编译器修复 `bc918b21`、`2533efae`，分支变基后 `git range-diff` 四个提交逐一等价：`f1773881`、`e04aabc0`、`4f98eb08`、`5b22f275`。`git merge --ff-only` 落地，`auto-ui` `master` = `5b22f275`。变基后重跑合并闸门（`plan-artifacts/plan-286/auto-ui/spark/r01/merge/`，`m1`～`m6` 均 `rc=0`）：计划原文命令 0/0 与 1/1；修正命令 2/0；新增用例默认特性 3/3（0.288s/0.014s/0.101s），`mpv-widget` 下 4+11+15；探针 `linux-x11` 构建通过。SD-01 无规范变更。交付见 [报告](../../reports/plan-286.md)。清理收据见本节末。

2026-12-20 · stage: merge · r2 · outcome: cleaned。归档提交 `66e1844b`，`auto-lang` 排期与路线图 `094222159`。专树组 `~/.codex/worktrees/ui-286`（`auto-ui` 34972 文件、`auto-lang` 14991、`auto-web` 96、`auto-down` 1376）在四树洁净、零链接、分支为 `master` 祖先后移除，分支 `codex/ui-286` 删除。材料 `plan-artifacts/plan-286/auto-ui/`（149 文件，7.5 MB）在摘要并入本节、报告与评审后删除，已登记到 `plan-artifacts/.retention/policy.json`。无命名保留项。上述 5 项开放缺口随归档转交后续责任方。

