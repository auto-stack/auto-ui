---
plan_id: PLAN-263
status: executing
feature_name: M3.5 S2a · Spark X11 与 Aunix Wayland 构建配置
author: [Codex]
created_at: 2026-12-17
updated_at: 2026-12-18
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 3
total_steps: 7
---

# [PLAN-263] M3.5 S2a · Spark X11 与 Aunix Wayland 构建配置

## 0. 变更摘要

确认用户已实现的 X11 改动，交付 Spark 开发配置及真实输入小窗。Aunix 仍使用无 X11 回退的纯 Wayland 发行配置。

## 1. 目标

同一源码可按目的选择开发或发行构建。Spark 原生程序明确运行在 X11，增减、重开和关闭有效。Aunix 的依赖树、会话和回归保持可验证。该案只签基础图形能力。

## 2. 架构方案

从 `crates/auto-ui-runtime/Cargo.toml` 的 iced、iced_tiny_skia 和可选 winit 追到实际构建的应用依赖树。独立构建两套 Cargo 特性，运行 `crates/auto-ui-runtime/examples/ui_counter.rs` 的真实 Iced 入口。分别验证后端选择、事件、绘制和关窗。

## 3. 技术栈

Cargo、iced 0.14、winit、wgpu/tiny-skia、Spark X11 和 Aunix COSMIC/Wayland。 [执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md)给出证据目录和命令包装。所有拟增入口在完成对应任务前保持未执行。

## 4. 需求分析与背景调查

依据 [v0.6 总路线](../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui)、[S2a 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2a)、[UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-ui)和[153 窗口合同 §11](../specs/runtime/rq-fidelity-contract.md)、[Linux 入口](../specs/runtime/linux-entry-and-packaging-decision.md)。规划基面 auto-ui `3ca8f89b` 和 auto-lang `b18d7d97e5`，采用时重新核对。

用户称已开启 X11。本地 `3ca8f89b` 的两个直接依赖显式选择 wayland，开发机检查无法说明 Spark 实际提交或 Cargo 特性合并结果。`ui-iced` 是兼容组合名。`crates/auto-ui-tools/Cargo.toml` 的 ace-vue 会引入 ace-bridge。单一 Rust 示例也可能通过 dev-dependencies 拉入语言仓。

**接手条件**　T-01 不等待 AV。实测接 Lang-1379，若依赖受阻交 1381/1382。UI-261 仍负责输入与文件服务，先协调 Cargo 和锁文件写入。保留其方案和未提交内容。 按[共享文件分工](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#writers)交接。用户已批准规划，实施分派后仅改 auto-ui 本案范围。外仓依赖按实际采用提交只读核对，需改动时交责任仓。

## 5. 详细设计

### 5.1 找到已经工作的组合

在实际 Spark 检出记录完整提交和相关文件差异。核 runtime、tools、shell-pack 和拟交应用的独立 manifest，以及正式脚本的 feature 开关。保留已能运行的补丁来源、必要差异和依赖版本，先实跑旧有成功路径再判定是否需补代码。补丁未在主线时，由授权来源交接，不覆盖其他人的工作树。

用 Cargo 实际特性树分别核 iced、iced_winit、iced_renderer、iced_tiny_skia、winit。查 X11 来自显式特性、默认特性或另一依赖统一启用。不要用 Cargo.lock 出现 x11 名字判断某个产物已启用。若现有配置已经符合要求，复用名称。若未分离，拟增 Linux 开发特性并由真实顶层入口显式传递，保留默认发行路径的纯 Wayland。不同目标独立调用，不对整仓开启 all-features。

### 5.2 真实窗口与输入

1. 在获准的原生 X11 桌面会话核会话类型、实际窗口后端、进程 ELF 及适配器。仅设置 DISPLAY、仅能编译、屏幕截图、XWayland 或虚拟帧缓冲都不能单独证明原生 X11。使用应用现有诊断或最小测试观测识别连接，避免读取其他窗口内容。
2. 运行 Rust 示例 ui_counter。初始 Count: 0，点击 Increment (+) 两次见 1、2，再点 Decrement (-) 见 1，关窗重开应回 0。保持实例 A 为 1，另开 B 再加两次，B 为 2 且 A 不变。记录点击、处理器、可见状态和进程退出。不能将该示例当成受检 Auto 的 002-counter。
3. 在隔离子进程中取消可用显示端点，核无显示路径给出可诊断失败且可退出，不要修改登录会话。恢复后重新开窗。记录实际渲染设备，软件路径单列。双后端开发构建如有真实 Wayland 会话，另测选择结果，不以切换环境变量替代真实桌面。

### 5.3 发行回归

沿 `scripts/prepare_autoui_linux.py`、`scripts/aunix_wayland_suite.py` 的 admit_bundle、wayland_env、run_smoke 和 run_negatives 核原包。重点检查纯发行构建配置未引入 winit/x11、iced_tiny_skia/x11 及原合同禁止的依赖。独立核选定桌面入口在无 DISPLAY 的实际 Wayland 下可运行，拒绝错包或缺有效会话。已有证据只有在构建身份和图形依赖完全未变时才能复用。发生变化时在专用目标预约实测。

**下游交接**　给 S2b 与 S2c 交原生构建参数、完整 feature 来源、可重放小窗及实际会话要求。更新本仓计划索引。保留 UI-261、Counter、Notes 与 OS 包验收的独立义务。 合入后同步[联合排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2a)的状态、提交和归档入口，跨仓引用交语言路线负责人同步。

### 规范增量

下列是拟沉淀内容。review 核实交付范围后才填写前置元数据。仅补实测而未改变合同的部分记原因，不用规划结果替代当前事实。

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/rq-fidelity-contract.md` | 将 Linux 纯 Wayland 的适用范围限定为 Aunix 发行，补开发配置选择与隔离证明 | 保留产品验收 | AC-01、AC-03 |
| SD-02 | modify | `docs/specs/runtime/linux-entry-and-packaging-decision.md` | 增加 ARM64 开发配置与 x86-64 产品配置的采用方式 | 防止混用二进制 | AC-02、AC-03 |

## 6. 测试设计

**全部待执行。** work 逐项给出正反控和原始结果，review 独立核对，merge 验冻结输入与实际影响并集。所有计量都注明平台、准备、发现、运行和清理范围。

| ID | 输入与路径 | 预期及能识别的错误 | 验收 |
|---|---|---|---|
| V-01 | Spark 现有补丁、实际树和默认发行配置 | 补丁可定位，两个构建按特性路径区分，选择不泄漏 | AC-01 |
| V-02 | 真实 X11 下的 ui_counter | 0→1→2→1，双实例独立，重开为 0，核进程与设备 | AC-02 |
| V-03 | 显示不可用的独立子进程及恢复 | 失败具名、可退出。恢复桌面后能运行。不影响既有桌面 | AC-02 |
| V-04 | 纯 Wayland 发行图及真实 Aunix | 核原 153 正负控和无 X11 回退，错配置能识别 | AC-03 |
| V-05 | 错架构或把开发二进制放入发行清单副本 | 在业务启动前识别错误。未改变的原包装配仍通过 | AC-03 |

### 操作顺序

在获准的 Spark 原生 Bash 会话、本案专树根目录，先按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)设置已登记的 `M35_SCOPE`、`PLAN_NO=263` 与新一轮 `RUN_ID`，执行初始化段定义 `P` 和 `run_m35`。先在原生会话核清现有补丁。以下为原配置的基线命令。若实际开发配置需另传参数，在第二轮另加已确认的特性并记录完整命令。

```bash
run_m35 version git rev-parse HEAD
run_m35 source git diff --stat -- crates/auto-ui-runtime/Cargo.toml crates/auto-ui-tools/Cargo.toml Cargo.lock
run_m35 meta cargo metadata --locked --format-version 1 --no-deps
run_m35 runtime cargo tree --locked -p auto-ui-runtime -e features
run_m35 tools cargo tree --locked -p auto-ui-tools -e features
run_m35 demo cargo build --locked -p auto-ui-runtime --example ui_counter --features ui-iced
run_m35 elf readelf -hW target/debug/examples/ui_counter
printf 'session=%s\n' "${XDG_SESSION_TYPE:-unknown}"
run_m35 window target/debug/examples/ui_counter
```

最后一条仅在有可交互的目标会话和独占窗口时执行。若用了独立 target 或新增特性，以实际 Cargo 输出为准。另对比 `cargo tree --locked -p auto-ui-tools -e features --no-default-features` 与真实发布命令。核安装包及运行环境按 153 原入口，不能直接拿 Spark 的 ARM64 示例在 Aunix 运行。检查 `auto-ui-tool` 与 shell-pack 的真实发行闭包。Windows 只核适用构建和原 UI 入口。

按 UI 本仓受影响用例复验，图形交互独占窗口。 Windows 只验自身与获准交叉制备，不在 Windows 或 WSL 执行 Linux 用例。

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | V-01 现有补丁与两套配置的解析和传递清楚。 |
| AC-02 | work | V-02、03 原生协议、事件、恢复及清理均有证据。 |
| AC-03 | work | V-04、05 发行不回退 X11，开发配置不可替代发行包。 |
| AC-04 | review | 独立核显式与传递特性、会话及进程，排除仅编译或截图的误判。 |
| AC-05 | merge | 冻结受影响入口通过，设计与规范区分明确，给 S2 交可复建命令。 |

## 8. 执行步骤

一案一树，预定 `plan-263-dev`。分组参考 `D:/autostack/.wt/ui-263/auto-ui` 或宿主已关联的本案专树，Spark 采用经核实的对应原生检出。已有实施树不重复创建。主检出维护本文件。登记 `D:/autostack/plan-artifacts/plan-263/` 与远端实际路径，区分仓名，沿用下列任务 ID。

- [x] T-01 · work · 接用户现有 X11 补丁或实际 Spark 检出，核来源、两个特性图和真实入口（V-01，AC-01）。
- [x] T-02 · work · 接 T-01，必要时隔离开发与发行配置，保留 UI-261 工作，核误用控制（V-01、05，AC-01、03）。
- [ ] T-03 · work · 接 T-02 和可用桌面，在 Spark 核真实进程、输入与双实例（V-02，AC-02）。
- [ ] T-04 · work · 接 T-03，做无显示失败及恢复，核关闭与资源（V-03，AC-02）。
- [ ] T-05 · work · 接 T-02、04，核 Aunix 原发行门、错件控制与 Windows 回归，交后续受检应用（V-04、05，AC-03）。
- [ ] T-06 · review · 接 T-01～05。独立复核 AC-01～04、从输入到真实消费者的证据、反控、平台排除、警告与遗漏。失败退回对应工作项，记录复审提交和 SD 结论。
- [ ] T-07 · merge · 接 T-06。按 AC-05 验冻结并集、核合入身份及下游接收，沉淀规范、修归档链接、对账材料和受保护工作树，按本仓守卫与批量台账办理。

## 9. 复审记录

2026-12-17 · stage: new · PLAN-263 r1 · outcome: pass · next: work（T-01 先核已存在的 X11 改动）。仅完成规划核查，未连接 Spark，未执行产品测试。按[指南 §4](../../../auto-lang/docs/guides/m35-spark-execution.md)记录后续任务和未验项。

2026-12-18 · stage: executing · PLAN-263 · branch: `plan-263-dev` @ `910a2bbd` · worktree: `/home/zpm/github/.wt/ui-263/auto-ui` · artifacts: `/home/zpm/github/plan-artifacts/plan-263/ui-263-r02`。
- **已完成（T-01 / T-02 & 静态 / 无显示 / 开窗 / V-05 负控）**：
  - 特性核查（`ui-263-r01`）确认 `90458ed0` 上 `crates/auto-ui-runtime/Cargo.toml` 无条件启用了 `iced` 与 `iced_tiny_skia` 的 `"x11"` 特性；在 `plan-263-dev`（`910a2bbd`）中将其收敛至显式开发特性 `linux-x11 = ["iced/x11", "iced_tiny_skia/x11"]`（并在 `crates/auto-ui-tools/Cargo.toml` 透传 `linux-x11`），保留默认及 `--no-default-features` 为纯 Wayland。
  - `cargo metadata --locked --no-deps` 与 `cargo tree --locked` 实证：默认 `auto-ui-runtime` 与 `auto-ui-tools --no-default-features` **零** `iced/x11`、`winit/x11`、`iced_tiny_skia/x11`、`clipboard_x11`；`--features ui-iced,linux-x11` 显式启用 X11+Wayland。
  - 产物与符号验证：纯 Wayland 版 `auto-ui-tool --no-default-features` 与 `ui_counter` 为 ELF64 `AArch64`、零禁用 X11 动态依赖/符号，并在仅有 `DISPLAY=:1`（无 `WAYLAND_DISPLAY`）时以 `rc=101` 明确拒绝回退 X11；X11 开发版 `ui_counter --features ui-iced,linux-x11` 编出 ELF64 `AArch64`；两套特性组合 `cargo check --locked` 与 `cargo test --locked -p auto-ui-runtime --lib p022_stack_click_tests`（**5/5 PASS**，1.18s）均通过。
  - `V-05` 负控：复用 `scripts/aunix_wayland_suite.py`，核实把 ARM64 Wayland 工具投入发行包副本被 `run_elf_checks` 以 `Wrong ELF architecture` 拒收，替换为 `x11` 开发二进制被 `admit_bundle` 以 `SHA-256 mismatch` 拒收。
  - `V-03` 无显示负控：独立子进程 `env -u DISPLAY -u WAYLAND_DISPLAY ui_counter` 以 `rc=101` 明确失败（`neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`），未改登录会话；`DISPLAY=:1` 实测可重新开窗（`X.Org 21.1.11` / `Xft.dpi: 192`，加载 `libX11.so.6`、`libxcb`、`libEGL_nvidia`、`libvulkan` NVIDIA GB10；`xwd` 转 `counter-0.png` 直观确认 `Increment (+)` / `Count: 0` / `Decrement (-)` 渲染，双实例独立映射）。
- **未闭合阻断项（按 §10 保持 `executing`）**：
  1. `V-02` 真窗口点击计数转变（`0→1→2→1`）：当前 Spark 桌面 `org.gnome.ScreenSaver.GetActive` 返回 `(true,)`（锁屏状态拦截 `XTest`/焦点注入），依 §5.2 不得修改登录会话且不用 `Xvfb` 代替原生 X11，待人工解锁桌面后完成交互点击验收。
  2. `V-04` Aunix 实机纯 Wayland 跑测：需 x86-64 交叉包（待 `PLAN-1386` 具备 `zig` 与 `x86_64-unknown-linux-gnu` 目标或 Windows 预制包）与 Aunix 会话窗口后补齐。

## 10. 待澄清事项

若 Spark 已有未合补丁，先核其 owner、采用版本和依赖，不擅自改写。未取得图形会话时可先完成依赖分析和构建，保留窗口待验。更改 Aunix 的默认协议须由发行负责人另行决定。
