---
plan_id: PLAN-280
status: drafting
feature_name: C05 原生终端的受检窗口和 A2R 侧车
author: [Codex]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
current_step: 0
total_steps: 5
supersedes_spec_components: [docs/specs/runtime/linux-a2r-app-package.md, docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-280 · C05 原生终端的受检窗口和 A2R 侧车

## 0. 变更摘要

由 [TERM-029](../../../auto-term/docs/plans/029-m35-spark-linux-terminal.md) §5、C05 的实测失败触发。用户于 2026-12-20 明确授权本仓实施与定向验证，限本地，无推送、发布、系统设置或 OS 组合改动。

## 1. 目标

承接 Spark 本机真实应用的侧车发射和受检 AV 窗口链，核独立窗与 RQ。只签 AutoUI 责任边界。

## 2. 架构方案

以真实 pac 和生成物定位问题，复用现有 sidecar 装配、Terminal 组件和包事件入口，保持无侧车应用、目标检查和缺宿主拒绝。

## 3. 技术栈

Rust、AutoUI、Iced、AV、rust-ui、Linux ARM64、X11。UI-277 身份模板，AutoTerm 负责真实库与 shell。

## 4. 需求分析与背景调查

基线 c2234fef，查重 167、216、278 无重叠。见 docs/specs/runtime/linux-a2r-app-package.md §§3、6 和 ace-package-widgets.md。TERM-029 真实复现默认 checked 结构拒绝，显式 rust-ui 在构造 Cargo.toml 前调用 apply_sidecar_to_crate 失败。AV 的主窗与独立 RQ 能开两个 shell，但 package_view.rs 无 terminal 投影，键入无 write_input。上游语言和 OS 为只读。

## 5. 详细设计

修复 crates/auto-ui-tools/src/a2r_linux_pkg.rs 发射顺序，并检验最终源码摘要、相对依赖和模块注入。对 crates/auto-ui-runtime/src/ui/ace_node_desktop/package_view.rs 与 terminal/iced/widget.rs 追踪事件、显示、焦点、复制及释放，沿真实消费链补最小必要桥接。若受语言生成器、协议或设备所限记录最小复现，禁止用改写生成物或 trace 冒充通过。

### 规范增量

- SD-01 docs/specs/runtime/linux-a2r-app-package.md 从仅普通应用补多单元带侧车的生成与摘要规则，AC-01。
- SD-02 docs/specs/runtime/ace-package-widgets.md 从通用容器到终端展示与事件边界，AC-02。

## 6. 测试设计

V-01 专树 cargo build --locked -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app。显式 rust-ui 发射真实 app，核 term.rs、声明、依赖、实际编译与错误输入。V-02 cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --lib terminal 及新增命名专测。V-03 TERM-029 以真窗口输入、选区、resize、关窗和重开验 AV 与 A2R 两模式，核客户端/宿主、错误和实际剩余项。均未跑。只用隔离数据和自有进程。

## 7. 验收标准

AC-01 work · 侧车装配和错误判据以 V-01 复核。AC-02 work · V-02、03 真实终端可操作，保留未达消费者阻断。AC-03 review · 独立复核两链与负控，无遗漏。AC-04 merge · 本地冻结复验、规范、归档和守卫清理。

## 8. 执行步骤

- [ ] T-01 work · 核 master 和专树 codex/ui-280，定位两条生产链和复现。V-01、02。
- [ ] T-02 work · 接 T-01 修 Linux 侧车发射与回归。V-01，AC-01。
- [ ] T-03 work · 接 T-01 修终端投影与输入，接 T-02 复验真实入口。V-02、03，AC-02。
- [ ] T-04 review · 接 T-02、03 独立审查冻结改动与消费证据，AC-03。
- [ ] T-05 merge · 接复审，本地合入，登记与清理，AC-04。

## 9. 复审记录

stage: new · PLAN-280 r1 · outcome: pass · 用户已明确授权按 AutoUI 仓规独立立项、专树修复并本地合入 · next: work。

## 10. 待澄清事项

已有范围可执行。外部契约变化和越界依赖交相应责任人。材料按本仓身份登记，原始证据不入库。
