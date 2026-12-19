---
plan_id: PLAN-275
status: drafting
feature_name: M3.5 D5 · 普通 UI 组件的 Spark 主开发流程
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 0
total_steps: 7
---

# [PLAN-275] M3.5 D5 · 普通 UI 组件的 Spark 主开发流程

## 0. 变更摘要

**主开发机　DGX Spark · Linux ARM64。** 无头部分即可开始，真实 X11 接 UI-263、AV 接 UI-272、A2R 接 UI-271。Windows 负责同源组件和平台行为，Aunix 核 x86-64 Wayland。与三条在途线共享样本，保留原树和验收归属。

## 1. 目标

从零散平台冒烟推进到一次可重复的组件迭代。使用同一份 Auto 源模拟开发者修改主题和状态交互，核重建、真实点击、错误阻断、恢复和跨平台结果。交付下一位组件开发者可以独立执行的说明和命名回归。

## 2. 架构方案

复用 002-counter 已有业务，新增同一应用内的主题、明暗和计数状态交叉检查。在隔离副本上做极小可逆改动，按 AV 和 A2R 真实入口消费。Windows 同源核业务与控件，Aunix 使用原发行目标。已有 S2 接入、生成工程、独立 RQHost、安装包制作由原计划负责。

## 3. 技术栈

Auto 源与主题、auto-ui-runtime、auto-ui-tools、Iced、受检 AV、真实 A2R 生成工程、X11、Windows 原生窗口、Aunix Wayland。测试按 UI 仓入口执行。无需启动整套 AutoGraphics。

## 4. 需求分析与背景调查

依据 [D 路线](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#d5)、[主机判定](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#spark-first)、[执行指南](../../../auto-lang/docs/guides/m35-spark-execution.md#d-work)及[UI 规范](../specs/README.md)。规划基面为 auto-ui `8510fee7`、auto-lang `8a3944214c`，开工先核主检出最新计划、实际采用提交及依赖，不能把规划时版本当执行结果。

读 [UI 设计 §8](../design/autoui/m3-linux-runtime-and-delivery.md#spark-first-ui)、[组件和状态](../specs/runtime/component-and-store-instances.md)、[Linux 入口](../specs/runtime/linux-entry-and-packaging-decision.md)和 [目标工程](../../examples/ui/002-counter/src/front/app.at)。[UI-263](263-m35-spark-x11-and-wayland-profiles.md) 已有特性隔离与部分证据，须核所用提交，不能从 master 名称推定已合入。其历史进度中锁屏、输入和 Aunix 待验继续分别记账。[UI-272](272-m35-spark-av-window-and-rqhost.md) 管 AV 窗口与独立宿主，[UI-271](271-m35-spark-a2r-native-package.md) 管 ARM64 生成物和启动器。

现有 App 用内联 +、-、Reset 改 count，ArrowUp/ArrowDown/Home 走绑定，UseAuto、UseSolarized、ToggleMode 改主题及模式。用这两条真实消息路径做交叉验收。Rust ui_counter、浏览器预览、仅解析或截图不证明受检应用业务执行。

用户批准 D 路线和本批立项。分派执行后只写 auto-ui 的本案文件。主检出维护计划，其他仓只读。

## 5. 详细设计

### 5.1 选版与试件

1. 记录 `examples/ui/002-counter/` 的 pac.at、front/app.at 的实际相对位置、主题依赖、工具、语言仓、运行库、锁和启动配置。复用原包，不改共享原件或其他案产物。在本案材料根建原始 A、变体 B、恢复 A 三轮，各有独立预期与结果。先核真正的配置开关和工具路径。
2. 拟在 `crates/auto-ui-runtime/tests/plan275_component_iteration.rs` 编写命名集成测试。查 Cargo 自动发现及 feature，必要时显式登记。调用现有组件模型、消息处理和实际渲染事实，不手写一份等价计数器自证。先核 `crates/auto-ui-runtime/src/ui/iced/p022_stack_click_tests.rs` 和 `crates/auto-ui-runtime/tests/plan250_linux_av_window.rs` 中可复用的输入及观察方式。需要新的观察点时沿用既有测试接口，不能给产品加按计划号返回成功的分支。
3. 变体只在独立源码副本把内联 + 的增量改为 2，保留 ArrowUp 的 Inc 增量 1。按语法位置核改动只命中一次，禁止全局替换两处代码。记录重建和实际消费的源码及生成物身份，不能复用 A 的打包目录代替 B。恢复 A 后哈希应回原值。

### 5.2 可判定的操作序列

| 动作 | 原始 / 恢复 A | 变体 B | 必须保持的状态 |
|---|---|---|---|
| 启动、点 +、按 ArrowUp | 0 → 1 → 2 | 0 → 2 → 3 | 初始 Auto / light，计数标签同步 |
| 点 Solarized、切换明暗 | 2 | 3 | 先 Solarized / light 再 dark；计数不重置，检查真实绑定和至少一个可见样式变化 |
| 按 ArrowDown，再点 Reset | 1 → 0 | 2 → 0 | 主题和明暗保持，核焦点、命中与新标签 |
| 点 Auto，再切换明暗，关闭重开 | Auto / light，0 | Auto / light，0 | 不受旧实例影响，无错误残留或宿主泄漏 |

先把 B 与旧 A 预期配对，必须捕获第一次 + 的差异，再核正确 B。用同一组消息和显示条件比较 AV 与新生成 A2R。先验独立窗口，RQ 复用 S2b/c 已核入口并核受影响事件。对照变更后的控件或主题属性、业务输出和实际可见结果，不能仅比较 PNG 哈希。改动渲染协议或宿主选择时补对应两模式回归。

### 5.3 分机、恢复与交付

- Spark：锁定 X11 真桌面，记录程序和宿主 PID、协议、渲染设备、缩放、后端、产物与有效事件。先验 AV，再以同源 A2R 重建。锁屏或无焦点仅作无头验证；不主动改登录会话，不用虚拟桌面替代实际输入。
- Windows：同版验证 A/B/A 的控件事件和有代表性的缩放场景，记录字体、DPI 和结果，按受影响的系统接口追加 Windows 原生验证。D6 首版只服务语言组，UI 由本仓负责人按 D0 独立回签。
- Aunix：通过已验的 [C 通道](../../../auto-lang/docs/guides/m35-spark-execution.md#dev-tunnel) 交已核的 x86-64 开发验证候选，按原 Wayland 测试流程验证本次变更的业务动作。原包制备可用之前已验路径或 [UI-265](265-m35-spark-counter-cross-package.md) 交付。错架构在执行前拒绝。确认真实会话、关闭和恢复，禁止以 SSH 返回 0 签发 GUI 通过。不得把 X11 开发版混入发行。
- 输出原始交互序列、变体最小差异、各端命令与实际执行者、重建成本、平台差异和上个已验入口。S2d 的完整组合、双实例、失联恢复与 S2e 的 Notes 验收仍归原路线。

### 规范增量

默认只补开发流程与测试，无产品 SD。把已验入口与平台限制同步到 `docs/design/autoui/m3-linux-runtime-and-delivery.md` §8 和计划索引。若实际改变组件或状态约定，先按用户确认的范围补 SD-01 指向 `docs/specs/runtime/component-and-store-instances.md` 并复审，不能直接改写行为。

设计与排期单列维护。实测后由本案负责人回填 [D 线](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#d5) 的状态、采用入口、版本和限制。正式采用或归档时再改链接，不能代签上游或其他平台。

## 6. 测试设计

**全部待执行。** 下表的预期来自既有合同或独立样本。拟增脚本在实现前不可用。留存首次失败、修复及重放，不以选中、零发现、未执行或条件排除代替通过。

| ID | 输入或操作 | 可核预期与反控 | 验收 |
|---|---|---|---|
| V-01 | 原件与依赖 | 源、主题、两端工具及采用版本可追，未修改共享应用。错误架构被拒 | AC-01 |
| V-02 | 无头 A/B/A | 按 §5.2 逐事件核值与主题，B 配 A 预期可判红，恢复后原件和业务一致 | AC-01 |
| V-03 | Spark AV | 真实 X11 输入、业务值和布局变化可核。无显示失败留档，恢复可重开 | AC-02 |
| V-04 | Spark A2R | Rust 工程确由变体重新生成，真实 ARM64 程序与 AV 行为对齐，重开与清理正常 | AC-02 |
| V-05 | Windows 同源 | 同版键盘与鼠标、代表性缩放、显示与状态检查；错版本记录被拒 | AC-03 |
| V-06 | Aunix Wayland | x86-64 候选、纯 Wayland 真实操作、关闭重开，混入错误架构不执行 | AC-03 |
| V-07 | 可复用交接 | 第二位执行者从清单定位程序、预期和失效条件，能在失败后恢复原版本 | AC-03 |

### 执行与复核

在 Spark 原生 Bash 的本案专树执行，建议组内 `.wt/ui-275/auto-ui`。按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)登记材料根，设置 `PLAN_NO=275`、`M35_SCOPE` 和新 `RUN_ID`，初始化 `$P` 及 `run_m35`。Windows 对照在该机同一候选的干净验证树执行，材料归本计划对应仓，不能在 Windows 运行 Linux 或 WSL 用例。

先核源码与入口。前两条只核当前条件，不保证已获得桌面。

```bash
rg -n 'UseSolarized|ToggleMode|ArrowUp|onclick' examples/ui/002-counter/src/front/app.at
rg -n 'linux-x11|ace-bridge|ace-vue' crates/auto-ui-runtime/Cargo.toml crates/auto-ui-tools/Cargo.toml
cargo test --locked -p auto-ui-runtime --lib p022_stack_click_tests -- --test-threads=1
```

确认实际特性已采用且新测试已注册后：

```bash
cargo tree --locked -p auto-ui-tools --features linux-x11 -e features
cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan275_component_iteration -- --list
cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan275_component_iteration -- --test-threads=1 --nocapture
```

从 UI-272 §6 取受检启动和独立宿主命令，从 UI-271 §6 取发射、目标构建、校验与启动命令，写明实际采用版本后分别在本案目录运行。目标身份按 `readelf -hW -lW`、进程及包清单核实。Windows 不传 linux-x11，Aunix 按 `scripts/aunix_wayland_suite.py` 原有目标要求运行。真实窗口串行，明确区分 CPU 测试与事件验证。

记录实际命令、完整提交、源码和配置摘要、宿主与目标、实跑键、发现与执行数、首次红、跳过、用时、清理和退出。重负载、批量测试及真实桌面互斥，优先复用同身份已验结果。固定组如有内部 check 或条件过滤，逐层核对。禁止为节省时间降低原样本、需求或预期。

## 7. 验收标准

| ID | 责任 | 通过条件 |
|---|---|---|
| AC-01 | work | V-01、02 能从同一业务源区分内联处理和消息绑定，并证明恢复。 |
| AC-02 | work | V-03、04 两种真实 Spark 入口完成同源开发改动验证。 |
| AC-03 | work | V-05～07 有具名 Windows、Aunix 结果和可用开发/回退说明。 |
| AC-04 | review | 独立从输入追踪到业务和可见结果，排除预览、旧包、错协议和空测试。 |
| AC-05 | merge | 按受影响 UI 测试与实际产品入口核冻结版本，保留 S2/X 与系统部署原义务。 |

## 8. 执行步骤

预定 `plan-275-dev`，一案一实施树，复用已有获准树。禁止目录链接。另一端只验冻结候选。任务系统如有沿用以下 ID，逐项记录执行人、采用提交和证据。实施、独立复审、合入依次交接。

- [ ] T-01 · work · 复核 UI-263/272/271 的采用修订、当前工程和可用窗口，建立试件身份（V-01，AC-01）。
- [ ] T-02 · work · 接 T-01。先完成无头输入、主题断言、A/B/A 与旧预期反控（V-02，AC-01）。
- [ ] T-03 · work · 接 T-02、UI-263 和 UI-272 的已验入口。在 Spark 核 X11 真窗业务与回收（V-03，AC-02）。
- [ ] T-04 · work · 接 T-02、UI-271。重建 A2R 变体并与 T-03 实际行为核对（V-04，AC-02）。
- [ ] T-05 · work · 接 T-02 后先排 Windows 和 Aunix。接 T-03、04 汇总差异和复验命令，交 D7（V-05～07，AC-03）。
- [ ] T-06 · review · 接 T-01～05。独立按 AC-01～04 对实际差异、原始输出和反控复审，检查漏项、跨机身份、格式、告警与规范影响。缺项退回对应任务，§9 记录 reviewer 和冻结提交。
- [ ] T-07 · merge · 接 T-06。按 AC-05 核最终并集、回退与采用入口，沉淀已核规范，修归档链接。对账各机材料、仅保留具名未决项，按仓守卫清理工作树与分支。

## 9. 复审记录

2026-12-19 · stage: new · PLAN-275 r1 · outcome: pass · next: work（T-01）。依据用户批准的 Spark First 分工及本案 §4～8 立项。仅完成静态规划核查。产品实测、跨机交接和独立复审均待执行。

## 10. 待澄清事项

若特性、宿主或打包仍未交，保留首个真实缺口并交 UI-263/272/271 或 X3，先做不依赖它的验证。平台权限和交互窗口由会话负责人安排，缺窗口保留未验。使用 Windows 或 Aunix 旧路径时记录准确身份，禁止以其通过替代 Spark 入口。
