---
plan_id: PLAN-286
status: drafting
feature_name: "M3 B09 · Linux 图形、缩放与媒体设备"
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui/runtime]
current_step: 0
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

[联合排期](../../../auto-lang/docs/design/strategy/v06-m3-delivery-roadmap.md#wave-4) · [状态与执行顺序](../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md) · [当前合同](../specs/runtime/rq-continuous-media.md)。规划时 auto-ui 为 `8d42e2d4df`，语言仓为 `00145dec1b`，UI 为 `8d42e2d4df`，AutoOS 为 `cddc39e38b`。开工时重新核对实际采用提交、依赖锁与活动写入者。

UI-279 和 OS-103 的软件渲染样本不证明硬件加速。参考[媒体控件](../specs/ui/media-player.md)和[UI-279 指南](../guides/spark-weston.md)。

**前置和交接。** B02、B04 已交。先准备样本和设备识别。接 [UI-261](261-m3-desktop-input-and-file-services.md) 的 B06 焦点与输入结果做目标验收，向 [OS-108 · D06](../../../auto-os/docs/plans/108-m3-release-candidate-freeze.md) 交能力表。与 UI-278 错开真实桌面操作。

## 5. 详细设计

1. 记录设备名称、实际后端与驱动、输出比例、分辨率、软硬件证据及切换原因。对照相同布局的字形边界、坐标和命中。
2. 复用 `crates/auto-ui-runtime/tests/plan116_av_media_widget.rs`、`plan116_av_package_media.rs` 与工具端 `media_player_component.rs`，对新旧两帧核时间戳、渲染和回收。
3. 停止、切换源、设备不可用、关闭及宿主断连后核队列、缓冲与解码任务。只在测试进程模拟缺件，不改宿主设备设置。

### 规范增量

SD-01 · 沿用 `docs/specs/runtime/rq-continuous-media.md`，本案验证既有合同，无新增公共行为。AC-02、03 的结果记入报告。若需要改变接口或扩大支持范围，先交责任仓复核并修订计划。

路线状态跟随实际证据更新，开发机、安装机及未执行项分列。历史归档保持原验收范围。

## 6. 测试设计

均待执行。按原配置记录主机、命令、退出码、实际分母、耗时、原始失败、重放、排除、产物摘要与回收。无样本、缺件或未触达业务保持待验。

先核实际 feature 和测试清单，运行 `cargo test --locked --offline -p auto-ui-runtime --features linux-x11 --test plan116_av_media_widget --test plan116_av_package_media` 与 `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test media_player_component`。按当前媒体样本入口在 Spark 与 Aunix 分别操作。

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

- [ ] T-01 · work · 核 §4 前置，核清样本、特性与硬件路径。 V-01，AC-01。
- [ ] T-02 · work · 接 T-01，补两档缩放与逐帧观测。 V-02，AC-02。
- [ ] T-03 · work · 接 T-02，核失败和释放。 V-02、03，AC-02、03。
- [ ] T-04 · work · 接 T-03 和 §4 现场条件，归并目标机结果及未覆盖设备。 V-04，AC-03。
- [ ] T-05 · review · 接全部 work，独立核 §7，记录于 `docs/reviews/plan-286.md`。AC-04。
- [ ] T-06 · merge · 接 T-05，在冻结提交验证并交 `docs/reports/plan-286.md`，更新排期引用，归档和守卫清理。AC-05。

## 9. 复审记录

2026-12-20 · stage: new · r1 · outcome: pass · 仅完成规划。next: work，待执行授权。§1～8 以获准时本文件的 Git 版本为准。未开工，V-01～04 未执行。

## 10. 待澄清事项

由 UI 和发行负责人判断目标设备可用性及必验范围，不能单凭 Spark 或软件渲染结果声称目标硬件通过。
