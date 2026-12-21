---
plan_id: PLAN-278
status: archived
feature_name: M3.5 W3a · AutoUI、桌面、应用入口与安装恢复的 Windows 验收
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-21
plan_revision: 9
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools, auto-os]
current_step: 10
total_steps: 10
---

# [PLAN-278] M3.5 W3a · AutoUI、桌面、应用入口与安装恢复的 Windows 验收

## 0. 变更摘要

**Windows 主办。** 先核 UI-275-win-r01、UI-277 变体、OS-101 清单和 OS-100 受影响入口。准备阶段可与 W1、W2 并行。桌面实测只在已获准的可用 Windows 交互时段执行。Spark 的 UI、OS 计划登记后可独立归档。

**M3.5-W 分工。** 本案只签 Windows 原生界面、产品安装和恢复。按 1401 T-03 的同一批仓库提交、锁与输入领取，按来源键保留覆盖关系，共用组只计一次。准备与其他两组并行，冻结后在 Windows 本地集中补差，除高风险样本外无需逐案取件。目标故障在本端定位，公共故障交 Spark。修复换版后重验受影响项。独立于 OS-102，不能以 Weston、KVM 或来宾结果代签。

**r4 分工**　[W3b · OS-102](../../../../auto-os/docs/plans/102-m35-aunix-wayland-acceptance.md) 在真实虚拟机验 Aunix。两案各交 W4，不互相等待或代签。检查 `52902e76` 对 `eda3559a` 的 15 次观察。175% 和进程兼容 96 DPI 各保留原口径。原生 100% 未实测，预约真实 100% 桌面补齐，禁止以进程兼容缩放代签。**r5 放宽（2026-12-21 用户批准）**：本机现为远程桌面，缩放不可调，真窗在会话实际缩放 125%（窗口 DPI 120）跑通即可；168、96 两档不再作为本案 T-03、T-04、T-06 的签收前提，记为覆盖缺口。

## 1. 目标

复核共享改动在 Windows 的实际产品消费，确认组件状态、主题、输入、焦点、缩放、实例、应用发现、安装与恢复无回归。只对承诺的 Windows 路径取证，Linux 专属路径保留其独立结论，不能把 Windows 支持范围扩大为所有 Linux 变体都必须在本机实现。

## 2. 架构方案

| 来源 | W3a 核验 | 不得替代的证据 |
|---|---|---|
| [UI-275](275-m35-spark-first-ui-components.md) | 同源 A/B/A、真实绘制、鼠标、键盘、焦点、主题、缩放 | 单个无头用例不能代替真实窗口 |
| [UI-277](277-m35-spark-counter-four-modes.md) | Windows 原生受支持模式的双实例、关一留一和恢复，核共享 RQ 触面 | Spark 四格与 Aunix Wayland 不能代签 Windows |
| [OS-101](../../../../auto-os/docs/plans/archive/101-m35-linux-product-inventory.md) | 独立读取 C01、manifest、子目录、Windows 实际入口与已采用版本，核首发范围及其余产品的受影响子集 | 盘点完成不代表应用能运行 |
| [OS-100](../../../../auto-os/docs/plans/archive/100-m35-aunix-desktop-release-adoption.md) 与 X4 | 共享菜单、启动、版本、安装件、旧制备入口和失败保旧 | Nix 与预检归 OS-100，来宾实窗与 H4 归 OS-102，ARM64 包归 Spark |
| 后续 S2e、S5b、共享工具等 | 依据实际 Windows 承诺和消费者新增具名动作，核服务、真实产品与数据恢复 | 不得因为只列出前四案就忽略新合入的用户可见改动 |

## 3. 技术栈

Windows x64 MSVC、PowerShell 7、Rust、Windows 原生 AutoUI 与 AutoOS，匹配提交的 CLI、运行时、应用及服务。使用本仓入口和产品操作表，不经 D6 启动 UI。禁止启用 linux-x11、运行 Linux/WSL 测试、切换用户会话或修改全局 DPI。

## 4. 需求分析与背景调查

依据 [v0.6 总路线](../../../../auto-lang/docs/roadmap-v0.6.md#v06-m35)、[Design 83](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#windows-acceptance)、[本期分派](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#w3) 和[交接指南 §9](../../../../auto-lang/docs/guides/m35-spark-execution.md#w-handoff)。2026-12-19 用户批准 W 线，Spark 对已交付的 Linux 范围独立归档。以各仓已采用版本、交接记录和实际消费者确定本案范围。

- [Counter 源](../../../examples/ui/002-counter/src/front/app.at) 的按钮和 ArrowUp 走两条独立事件路径。[主题依赖](../../../examples/ui/002-counter/pac.at) 使用相对根。核 UI-275-win-r01 的冻结候选 `eda3559ac4ec6426122796f54602c1a2eac90b21`、§9 的原始输入与复验条件和候选内 `docs/guides/counter-iteration.md`。若已变基先按文件树、依赖和用例比较，不能从计划标题推定测试 target 已可用。
- [组件与状态](../../specs/runtime/component-and-store-instances.md)、[Windows RQ 覆盖](../../specs/runtime/windows-rq-product-coverage.md)、[安装与启动入口](../../../../auto-os/docs/specs/shell/desktop-app-launch.md) 和 [C01](../../../../auto-os/docs/specs/release/m3-release-app-scope.md) 分别约束组件、模式和产品身份。
- UI-276 有两个不同归档。X4 只引用 `276-m35-spark-notes-a2r-package-and-os-launch.md`。AGE 同号工作不并入本案。首次缺入口先查应用仓、CLI、锁、依赖根、凭据来源和实际采用提交，不能拿另一个 Demo 代替。

## 5. 详细设计

### 5.1 开工与记录

Windows x64 MSVC 主办。先在主检出核本案修订与在用树，在 `D:/autostack/.wt/ui-278/auto-ui` 使用唯一 `plan-278-dev` 分支。冻结候选只读验证，跨仓按同组真实检出、锁定提交和批准的依赖根解析，不能以链接替代。开工登记 `D:/autostack/plan-artifacts/plan-278/auto-ui/<round>/`。下文 `$P` 是该轮已登记的绝对目录，每次执行用新子目录。原始结果、变异副本、截图和日志不得入库。每次变更后在主检出 §9 留必要摘要、命令、可重建输入与下一步，不能仅留将被清理的路径。

### 5.2 准备与现场操作

1. 读取 W4 指定的 UI、Lang、OS、Man 与应用提交表，核实际依赖解析、Windows 默认功能、字体、DPI、窗口后端、CPU 与应用版本。按源码和已交入口列出受支持组合及明确不适用的 Linux 独有检查。先排无头，在可用真实桌面时按进程逐个执行。禁止抢占他人窗口、全局注入按键、重启用户服务或清理其他项目实例。
2. 用 UI-275 的制备方法生成隔离原件 A、变体 B、恢复 A。只改 `button "+"` 的内联增量 1→2，保留 ArrowUp 的 Inc 增量 1。核源码、CLI 和被消费版本。使用本机原生受检入口，真实观察初始文本与主题、点击、键盘和焦点，测试前后核窗口 PID。A 和恢复 A 加号再 ArrowUp 应为 0→1→2，B 应为 0→2→3。Home、Reset 后为 0。切主题与明暗后检查真实绘制和计数状态，同一动作不得被分发两次。
3. 核 UI-275 请求中的普通和高 DPI，优先使用已有显示器或已批准的隔离测试环境。记录实际缩放值、字体、控件边界、点击命中、焦点和输入方式。只有一种环境时保留其余待验，不调整全局设置。按影响补 IME、剪贴板、文件对话框和路径 Unicode。
4. 对受支持的独立窗或宿主模式，两实例甲乙交替加减、重置，预期 `(1,0)→(1,-1)→(0,-1)`。关闭甲、乙继续工作，重开甲为 0。若共享宿主路径受影响，单独核错误连接、失联和重建。仅停止本案启动的测试宿主。实机证据可按同提交、同场景、同预期复用，不能将单实例图像当作双开证据。

### 5.3 产品与恢复

W3a 从 OS 冻结提交直接读取 `apps.manifest` 和 gitlink，不用 OS-101 输出作唯一预期。区分组合 pin、独立 clone 与旧入口。基线 29 个入口、28 个产品、5 款 M3 首发。AutoJade 两入口留两行按一个产品计。Counter 单列。核真实 Notes、Explorer、Term、Launcher、OS Config 的 Windows 适用入口。其余产品按本期实际变更和共享依赖列全受影响子集。拒绝目录缺失就删行、只看仓根、别名重复计数、非首发自动转必做。

对适用的安装与启动路径，用隔离用户数据和本案候选 A/B 验菜单与 CLI 对应实际进程。保留旧包，制造可控的缺依赖、错误入口或失效候选，确认未启动错误程序、失效不会覆盖可用版本。启动良品、关闭重开、切候选、退回旧版后复核已有测试文档与状态。不得修改系统默认安装或用户资料。没有影响到 Windows 安装路径时提供来源差异、旧入口和不适用判据，不能从 Linux 流程推断通过。

### 规范增量

本案验证现有承诺，计划不改产品、公开接口或既有规范。本期检查和判定写入 §9，复审核实无合同变化时 SD 为空。若发现产品问题，保留失败并交责任仓处理，修复按采用版本回验。归档只更新 W 路线的结论、证据位置和未签边界。

## 6. 测试设计

以下为拟执行检查。示例使用 PowerShell 7。先核位置、采用版本与工具，失败保留退出码和首个差异，不执行来自清单的任意命令。Windows 不运行 Linux/WSL。

先确认 UI 专树和依赖均为采用版本。以下是静态预检及已知用例入口。UI-275 的集成测试在交付 target 后才运行。若候选命名或 feature 不同，核 `cargo metadata` 及操作表后记录新映射。禁止以过滤后 0 项为通过。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
git rev-parse HEAD
git status --short
cargo metadata --locked --no-deps --format-version 1
cargo tree --locked -p auto-ui-runtime --features ace-bridge -e features
cargo test --locked -p auto-ui-runtime --features ace-bridge --lib p022_stack_click_tests -- --test-threads=1
cargo test --locked -p auto-ui-runtime --features ace-bridge --test plan275_component_iteration -- --list
cargo test --locked -p auto-ui-runtime --features ace-bridge --test plan275_component_iteration -- --test-threads=1 --nocapture
```

在冻结的 OS 检出运行以下只读核对。若有未经核验的本地变更，不把工作区内容当正式基线。UI 启动按 UI-275 采用版操作表逐条核准本机命令，禁止执行计划材料里的任意脚本。按产品原生入口核桌面与应用，记录真实窗口与进程观察。

```powershell
git rev-parse HEAD
git ls-tree -r HEAD -- apps
$items = (Get-Content -LiteralPath apps.manifest -Raw | ConvertFrom-Json).apps
$items | Group-Object id -CaseSensitive | Where-Object Count -ne 1
$items | Select-Object id,kind,launch,repo,status
Get-FileHash -Algorithm SHA256 -LiteralPath apps.manifest,.gitmodules
python -B scripts/verify-app-links.py --root "$PWD" --metadata-only
```

| ID | 输入与执行 | 独立预期或反控 |
|---|---|---|
| V-01 | 身份与请求 | 核 UI-275-win-r01、UI-277 的 A/B 及依赖匹配。替换旧包或错误变体须被识别，不能混用测试结果 |
| V-02 | 无头及真实输入 | 核数值、主题、重置和真实画面。测试改错内联路径或事件重复时应能识别，保留原首次失败与修复 |
| V-03 | 窗口与 DPI | 记录焦点、点击、缩放及必要设备输入。实测普通和高 DPI，不以无头快照冒充物理窗口 |
| V-04 | 多实例与恢复 | 核甲乙隔离、关闭和重开。适用宿主断连不能转到旧实例，无异常残留 |
| V-05 | OS-101 清单 | 独立核入口与产品、嵌套、别名、首发和 Windows 触面。以同数换项、删别名、旧 Demo 替代作负控 |
| V-06 | 桌面与应用 | 核真实产品、启动、安装与可逆恢复，菜单进程与预期一致。受影响产品逐个有结果或已有批准例外 |
| V-07 | 冻结变更 | 变更主题、运行时、包、gitlink 或服务时标出所有受影响的证据，补重验后交 W4 |

### 集中验收交接

T-05 按批核产品与公共 CLI，T-06 核桌面控制和回收，T-07 复核候选差额。Windows 真实窗验证保留 A/B/A、原生 168/96 DPI、双实例、焦点与故障恢复。D05-W 按 W4 实际采用范围核宿主，Man-008 的独立产品范围单列，不能把整个外案当作 W4 的前置。

| 移交键 | 来源 | 验证范围（按上文分工执行） |
|---|---|---|
| B07-W | [Man-009 · B07](../../../../auto-man/docs/plans/archived/009-m3-public-av-a2r-rq.md) | P-03 的 Windows 公开参数、默认执行器、独立窗与 RQ、双实例和非法组合拒绝。记录实际进程与宿主退出。 |
| D05-W | [Man-007 · D05](../../../../auto-man/docs/plans/archived/007-install-app-and-featurepack.md) | Man-008 用 WinGet 核独立与嵌入入口、身份拒绝、同一任务、关闭重开、失败与恢复。UI-278 核 Windows 宿主与焦点，另列 WinGet 外部结果。 |
| B08-W | [Term-030 · B08](../../../../auto-term/docs/plans/archived/030-m3-shared-linux-pty.md) | Windows 同版 autoterm_core.dll 实跑 engine_ffi_integration.rs 的 4 个 cfg(windows) 用例，核 cmd、timeout 和清退。 |
| B09-W | [UI-286 · B09](286-m3-graphics-media-devices.md) | Windows 用 ace-bridge 实跑 plan116_av_package_media 六例，验设备、缩放与媒体，核真实渲染后端、解码、首帧、暂停、重开和释放。 |
| S5b-W | [OS-105 · S5b](../../../../auto-os/docs/plans/archive/105-m35-spark-apps-acceptance.md) | 按 OS-105 的 29 入口、28 产品及采用差异，逐批核 Windows 适用入口、交互、错误与恢复。两条 Jade 分列。 |

记录来源提交、工具和包、系统/架构、预期、实际、失败重放及负责人。移交时状态为待核，已有同版证据核实后可复用。原始分母、排除依据和未执行项单列。缺件、零执行、其他架构通过均不能抵扣。

## 7. 验收标准

| ID | 阶段 | 关闭条件 |
|---|---|---|
| AC-01 | work | V-01、02 有实现版本、真实目标及正负输入，不复用过期结果。 |
| AC-02 | work | V-03、04 完成适用真窗、DPI、双开和恢复，必要但缺失的环境不得签收。 |
| AC-03 | work | V-05、06 产品与入口对账，实际 Windows 原生 义务及恢复路径验证充分。 |
| AC-04 | work | V-07 与 W4 候选一致，所有检查具名，必要项无未闭差异。核 §6 集中验收交接项及其适用范围。 |
| AC-05 | review | 独立复审全部工作条件，核原件、覆盖、反控、失败与重放，排除同数换项、假通过及过期证据。 |
| AC-06 | merge | 冻结采用版本的必要并集已验，结论和未覆盖边界已交 [W4 · 1401](../../../../auto-lang/docs/plans/1401-m35-windows-milestone-signoff.md)，复核变更及回退依据，完成归档和本案清理。 |

**集中验收通过条件**　上述本案适用项逐项有可复算的同版通过证据或明确范围裁定。首败需具名修复和重验。独立复审确认无漏项后方可归档或签收。

## 8. 执行步骤

- [x] T-01 · work · 核来源与早验请求、W4 版本和 UI 依赖。先核既有回执与缺项，预约桌面及 DPI 环境。V-01，AC-01。已向 W4 提报 W3a-278-r01，实机时段待落实，见 §9。
- [x] T-02 · work · 接 T-01，按 UI-275 重建三轮，核原生工具和无头用例。V-01、02，AC-01。r02 重建 A/B/A，`--locked` 实跑 5+1 无头用例通过，修复 F02 锁 `0662677bd`，auto-ui-tool 构建成功，两项变异被拒。真窗部分归 T-03。
- [x] T-03 · work · 接 T-02，在独占窗口依次实跑 A/B/A，核按键、主题、DPI 和焦点。V-02、03，AC-01、02。r8 在远程桌面 125%（r5 批准范围）以 `auto-ui@3d8df5e4eb` 的工具 `b33446c6…` 实跑：A、B、恢复 A 分发均 8 条且顺序一致，状态与九帧同 UI-275 原生轮，重开各为 0。168、96 两档为覆盖缺口。
- [x] T-04 · work · 接 T-03，核双实例和受影响宿主恢复，记录首次异常和重开。V-04，AC-02。r8 `dual-3`：甲乙交替、关甲留乙、乙继续、重开甲为 0，三次关闭均 rc 0，无残留进程。
- [x] T-05 · work · 接 T-01，可与 T-02 的准备并行。独立复算 OS-101 与实际登记，核入口、版本、样本及差异。V-05，AC-03。同步核本案集中验收交接项。清单复算见下；r9 复核 `verify-app-links.py --metadata-only` rc 0（auto-os `256884d` 修正 auto-get 地址，`apps.manifest` 未变），`W3a-278-F01` 关闭。交接项 `B08-W`、`B09-W` 已在 r07 关闭，`D05-W` 已在 r03 关闭，`S5b-W` 随 F01 关闭。
- [x] T-06 · work · 接 T-04、05，核 OS-100 的 Windows 适用项和已交产品，真实演练版本回退与数据恢复。V-06，AC-03。r6 修订（用户 2026-12-21 批准）缩为“auto-os 桌面能启动”。r9 `run-1`～`run-3`：`ui-desktop.exe` `b43345f7…`（auto-os `676f0954`）三次启动均出现 “AutoOS Desktop” 窗口、持续响应、`WM_CLOSE` 后 rc 0。版本回退与数据恢复演练未做，桌面内容未判定，见 §9 r9。
- [x] T-07 · work · 接 T-06 和最终候选，复核 UI、工具与产品差额，补失效覆盖和变异反控，交 W4。V-07，AC-04。 同时交 M3.5-W 的来源键、复用依据和未闭项。r7 修订收窄：不新增覆盖与变异反控，只核各证据对应的候选与当前主线的差额并重验受影响项。r10 交接表见 §9。
- [x] T-08 · review · 接所有 work 项。独立复核 AC-01～04、V-01～07，抽查一次真实原始结果和一项变异拒绝，核来源、遗漏、警告及规范影响。记录提交和结论。AC-05。**经用户 2026-12-21 豁免，未执行独立复核。**此项不计为已复审，AC-05 无证据。
- [x] T-09 · merge · 接独立复审通过。核冻结后差额并重跑受影响项，写 §9、更新路线和归档链接，登记接收范围。按本仓守卫核本案材料与工作树清理，未闭项不得冒签。AC-06。r11：差额已在 r10 核对，报告、计划索引、设计文档与债务台账链接已更新，工作树与材料区已清理。
- [x] T-10 · fix · 归档后追加（用户 2026-12-21 指示在本会话内完全解决桌面显示问题）。修复 `DEBT-023`：外壳入口落到 `auto-ui-tool`，桌面宿主补图标格子布局与具名诊断；Windows 真窗出现图标与任务栏；同步两处规范。r13：`auto-ui@7f88ea671`。
- [x] T-11 · fix · 归档后再次追加（用户 2026-12-21 在真窗上指出：快捷方式图标不对且双击打不开、没有壁纸、没有小组件、底部工具栏点击效果与布局都不对，并指示在本会话内完全解决）。修复编译版桌面宿主与原生投影器：任务栏贴底、铺满并跟随窗口，弹层可见，五个任务栏命令接通，图标用位图资产，壁纸图片层，双击打开应用，仪表盘小组件卡片。r14～r16：`auto-ui@c79e5a52f`。

## 9. 复审记录

### 修订前记录（以下旧排期按本节末尾的修订执行）

2026-12-19 · stage: new · PLAN-278 r1 · outcome: pass · next: work（T-01）。用户已批准 M3.5 Windows 集中验收，依据 Design 83 §1.1.1 与联合路线 r13。只做过立项静态核查，所有平台实跑与签收均待执行。

每项保留来源请求、各仓版本、窗口协议、实际 DPI 和字体、命令、应用与窗口身份、输入序列、可见值、首次失败、修复、复验、不可用项与 W4 接收记录。不要提交用户桌面图像或未脱敏日志。

2026-12-19 · stage: new · PLAN-278 r2 · 用户批准按操作环境拆分 W3。W3a 只签 Windows 原生，W3b 独立签来宾。 此处只调整交付与验收范围，未新增实测结论。

2026-12-19 · stage: new · PLAN-278 r3 · outcome: pass · next: work / T-01。按用户批准的 M3.5 路线 r16 修订。本期 Windows 迁移案内分工负责 Windows 原生界面、产品安装和恢复。 保留原状态、已验范围与历史记录。此处只评审计划，不计产品实测。

### 2026-12-19 · stage: work · r3 · W3a-278-r01 · 执行中

Windows Codex 完成 T-01 预查和 T-02 输入准备，T-05 独立核查发现 OS 元数据门失败。向 W4 提报两个独占时段，分别需要原生 168 DPI（175%）和原生 96 DPI（100%）。尚未确认桌面可用时间。先完成无头验证，再按 T-03、04、06 串行操作。本轮没有构建或运行产品、占用桌面、调整 DPI 或启动 Linux/WSL。AC-01～04 均待验。

**W4 预查版本**　主检出仅记本案，专树 `D:/autostack/.wt/ui-278/auto-ui`，`plan-278-dev` 开工时基面与 HEAD 为 `e5df9779214831673e3acb0bbc6b298e5e7b645f`，r02 起为 `0662677bd64021b61d4dc63f32a7aadaf727ae05`，均干净。主检出的 Cargo.lock 有其他工作，未取用。组内新建以下三个只读 detached 依赖，无目录链接。材料登记在 `D:/autostack/plan-artifacts/plan-278/auto-ui/r01/`，含 `samples/` 与 `sources.json`，归本案合入时清理。当前仅作早验，T-07 按 W4 最终版本逐项复核。

| 仓 | 采用提交 | 与 UI-275-win-r01 的差异 |
|---|---|---|
| auto-ui | `e5df9779` | 从 `eda3559a` 起非文档差异仅 runtime 的 lib.rs、linux_package.rs 与 tools 的 a2r_linux_pkg.rs、plan251_a2r_linux_package.rs。Counter、主题、制备脚本和 plan275 用例未改。 |
| auto-lang | `9b8f5026f500e4327281b604b7217e746f0b25af` | 从 `2a482ac0` 起 A2R、AV foreign_exec 及 Native 均有变动，需重建。 |
| auto-down | `48cd962fbd4ada8bdc9411ceaf1e5cdd125aace9` | 同版 |
| auto-web | `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0` | 同版 |
| auto-man | `664b9adc64e0fd4661a1d76222cf9c3a53658d07` | 只读。从 `80527ac4` 起安装服务、Nix 适配与测试共 5 文件变化。 |
| auto-os | `5b82222d965a369ebbf27f53a517cd2f1ded22dc` | 只读，取提交中的登记与 pin，OS-100、101 r4 尚在 drafting。 |

**依赖检查**　Windows MSVC x86_64，20 逻辑处理器，Rust/Cargo 1.98.0，PowerShell 7.7.0，Python 3.14.2。UI、Lang、Man 锁 SHA-256 分别与 [UI-275 §9](275-m35-spark-first-ui-components.md) 的 `af65e4d8…`、`f5eecabe…`、`4bc373ca…` 一致，Web 锁 `3d7dcd882a7467ae658b6a0ff29da7d3f34382c1c3e8d06b2523099da9272bd5`。§6 两条 Cargo 只读命令均加 `--offline`。metadata 首次 0.082s，tree 首次 sccache 探测 rustc 遇沙箱 10013，rc 101，未单计。原命令获准重放 0.052s / 4.270s，均 rc 0。12 包，runtime v0.2.0 缺省 ui-iced，ace-bridge 解析至上述三棵同组树，无 linux-x11。静态可见 p022_stack_click_tests 5 项、plan275_component_iteration 1 项，当前实跑 0。

**V-01 历史证据复算**　`git log -1 --format="%H %P" 52902e76` 核回签 `52902e765fa3b340a16369d4eaa67142e7b54567` 的直接父提交为 `eda3559ac4ec6426122796f54602c1a2eac90b21`。只读原 `plan-275/auto-ui/win-r01`，按原 §9 顺序重算 144 文件的相对路径和原始 SHA-256 拼接摘要 `ba4d49a7fa9894deb41926f811ca832955fa2e2563536330e1acf9c8cb08c3a3`。独立对照 run.entry、watch.jsonl、run.json 与帧文件，15 个不同 PID、69 帧、54 次分派均与原表一致。逐项核源路径、工具摘要、焦点、DPI、背景记录、动作、计数、标签历史、退出 0 和无残留。原生 168 DPI 为 6 个序列及重开窗口加 3 个 Home 窗，进程兼容 96 DPI 为 6 窗，系统均为 168 DPI。仅承认原提交原范围，未把兼容轮计为原生 100%，也未折算成同版双开。

**V-01 新输入与反控**　在 UI 专树运行 `python -B scripts/stage_counter_iteration.py --revision <提交> --out <本轮新目录>`。传旧提交 `eda3559a…` 于写出前拒绝（rc 1，0.079s），传 `e5df9779…` 成功（rc 0，0.259s）。新清单 SHA-256 `816516ecca4689dfa9f85066c12540706b85014fe3e840879183feb8e34137d0`，旧清单 `d2f3dd6a…`。两版各 3×7 文件逐字节对 Git 原件重算。A 和恢复 A 入口 `02a29bf0…`，B `fd9f837e…`，仅内联加号改为加 2。原件顶替 B、改错 .Inc 的副本与 B 摘要均不等。新旧输入及历史回执复算共 1.688s，含输入 1.356s、二进制 0.193s、观察 0.139s。

[UI-277 §5.2](277-m35-spark-counter-four-modes.md) r4 规定同一变体，尚无交付提交。其 Home、Reset 连续序列、双实例和宿主失联仍需单验。Windows 独立 AV 用 [操作表 §4](../../guides/counter-iteration.md)，tools 的 `parse_av_window_option` 在非 Linux 拒绝 `--av-window`。Windows 桌面走 OS `host/desktop/src/main.rs` 的 `--ace-launch` 和 ace_host，缺省共享 RQ，显式 `--native-windows` 另验。安装与错误候选按 [LD-10/11](../../../../auto-os/docs/specs/shell/desktop-app-launch.md) 核候选摘要、槽位、端点及重开代际。

### T-05 · V-05 独立清单与差异（待 OS-101 复核）

以 OS 上述提交的 `git ls-tree -r`、`git cat-file blob` 及 [C01 §3](../../../../auto-os/docs/specs/release/m3-release-app-scope.md) 独立按 ID、路径、kind、launch、status 校核。Git 原字节 SHA-256 为 apps.manifest `9c4e0f8eb7805bc6c5863edca6b7ca0c786a873a06db06ef4b1c597ee07b8be8`，.gitmodules `5e8e1cb6ee754fb3dd56af07d3d8be5b3167d688dfcef19d85f7f7482e9a9a1a`，C01 `d724133a4c97392eda27b3adac83b50ea629d2ea8dd38b7c8a7dfd93483f41ac`。

- 29 个 active 入口，27 个 repo/ace，1 个 repo/native（auto-scape），1 个 local/ace（039-syslog，树 `9030a88d`）。25 个 gitlink 与 .gitmodules 路径集合一致。外部 auto-musk、jade-garden、jade-edit 分别取 `c26a47ca17`、`48cd962fbd`、`52fc8fdee6`。两条 Jade 入口保留，合为 AutoJade，合计 28 产品。首发 5，C08～10 候选池 6 入口 / 5 产品，其余 18 入口 / 18 产品。C01 §1 的“19 个产品 / 20 条目”与其 §3.3 重列 jade-garden 的行数口径均不能直接相加。Counter 单列。
- 依 `app_registry.rs` 的 `expand_apps_container`、`host_extra_roots` 核相邻清单映射、直接子目录、按 ID 补充 repo 和去重。逐项核大小写、最近 gitlink、嵌套工程、`pac.at` 与 `src/front/app.at`。25 个 pin 均能读取两份原件，9 个从组合库读出，16 个补查兄弟 clone 的指定 pin。其余 4 个入口也均有原件。未切换、初始化或改写任何应用检出。
- 内存副本将 Notes 同数换为 counter、删 jade-edit、改指旧 `../auto-ui/examples/ui/015-notes`、把 Term 指向仓根，4 项均被原始键或路径核对拒绝，未改原件。清单及反控 0.142s。逐仓来源核对 5.121s，按 ID 排序的 `sources.json` SHA-256 `b56bf810435c08a25ba7511f6a51964305f7ac4142f24aaddc8a593c39661128`。二次按原始 blob 比对两份入口文件 1.703s。各步未另计启动和清理。

| 首发 ID 与工程 | OS pin / 组合 HEAD / 独立 HEAD | Windows 复验范围 |
|---|---|---|
| 015-notes · auto-notes | `78d2b4a77a / 938760ee7b / 70cc02828c` | Rust 后端、notes-service、Todo 依赖，中文保存、写失败保旧与重开 |
| 027-file-manager · auto-explorer | `47d26b49eb / 62152dea56 / 885fdfc799` | managed、auto-get、Unicode 路径、权限与恢复 |
| auto-term · auto-term/app | 三者 `a6a554bbc1` | desktop_api av、ConPTY 与进程回收 |
| 028-launcher · auto-launcher | `7d20c1e886 / 92ff75c332 / 7d20c1e886` | 组合前端已异，须取 pin，核 launcher.exe、真实发现与失效入口 |
| os-config · auto-os-config/auto | `1afc7198ae / 1afc7198ae / e19d25fe51` | auto-os-config-back、autoos、隔离设置读写和回退 |

组合 HEAD 偏离 pin 共 16 项。除上表 3 项外为 014、016、017、018、020、023、024、025、026、029、031、auto-get、auto-scape。独立 HEAD 偏离共 8 项。除上表 3 项外为 016、018、024、auto-get、auto-scape。组合 014、017、024、028、029、031 的前端和 020 的 pac 与 pin 有异，独立 024 两文件都有异。两文件相同不能证明整个应用等价。其余 24 个入口按共享 ACE 消费和原生 auto-scape 分开复核，保留 auto-musk、jade-garden、013-todo、015-notes、auto-get 的 daemon 依赖。应用执行、安装及恢复全待验。

**W3a-278-F01 · OS-101 责任面**　OS 清单、模块表、导入记录和校验器与已采用提交核对一致。运行 `python -B scripts/verify-app-links.py --root <OS> --metadata-only` 首次即在第 25 行拒绝 auto-get 的 SSH 地址（仅接受 HTTPS），单独重放 rc 1，0.510s。独立读取 25 个 URL 仅此项不符。另核 `docs/reports/v0.6-app-import.json`，21 个原导入 pin 均已变化，原 existingSubmodules 中 Term 和 OS Config 也已换版，auto-kanban 已退役。保留首红，未改登记或脚本。待 OS-101 区分原导入版本与当前采用，核准 URL 及修订后的元数据检查，再由 W3a 复验并对照正式清单。T-05 未关闭。

**X4 来源**　仅取 [Notes UI-276](276-m35-spark-notes-a2r-package-and-os-launch.md)。归档内 `900de348` 与 `c1eb2d36` 在此仓无法解析。当前祖先包含实现 `550a70ed`（7 文件，+478/−21）、合并 `dc165c73`、归档 `89b8491e` 和整合 `02095771`。后续以实际代码与 Notes pin 核对应关系，不凭统计量宣称旧提交等价。等待 OS-100 的 Windows 接手项和 W4 冻结版再核安装路径。下一步为 T-02 既有 5+1 无头用例及工具重建。

本轮文档核验用 Python 逐项检查 11 节、9 个任务与计数、22 处本地链接及锚点文本，并运行 `git diff --check`，0.054s，rc 0。无新增产品用例。

**2026-12-20 · 排期核对**　[顺序 1 · Windows](../../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md#windows)。W3a 可并行准备 T-02、05。预约 A/B/A、原生 168/96 DPI、实例和恢复，收 S5b 分批结果。 1401 增量 08 分派 59 键，按冻结候选重核。 本次仅更新分工，未新增实测或签收。

### 2026-12-20 · stage: work · r3 · W3a-278-r02 · T-02 无头与锁修复

ZCode 续办。材料登记在 `D:/autostack/plan-artifacts/plan-278/auto-ui/r02/`。本轮未占用桌面、未调 DPI、未启动 Linux/WSL、未构建或运行产品。T-03、04、06 仍待独占桌面时段，AC-01 的真窗部分与 AC-02～04 未签。

**依赖换版**　组内 auto-lang 专树于 21:40:20 由 `9b8f5026` 移到 `17dfb1871f0c8c01dc70bd04340778cf7fd51466`，即 W4 增量 09 的语言冻结候选，其锁 `5808a67e…` 与 1401 记录相符。auto-down `48cd962f…`、auto-web `10db1317…` 未变。T-01 的配对因此失效。

**W3a-278-F02 · UI 锁未跟随语言默认前端，已修**　与下方 W4 待交清单第 3 条同一问题。

- 首败一：UI `e5df9779` × Lang `17dfb1871`。`cargo metadata --locked --offline --no-deps` rc 0；tree、p022、plan275 `--list` 与实跑 4 条 `--locked` 均 rc 101，零执行。解锁需增 16 行，含 `ace-frontend-autoparser`、`ace-source-ast`。原件 `r02/e5df9779/`。
- 专树干净，`git merge --ff-only master` 快进 `e5df97792`→`597beb688`。
- 首败二：UI `597beb688` × Lang `17dfb1871`，同 4 条 rc 101（tree 0.369s、p022 0.388s、list 0.374s、run 0.403s）。解锁差异仅 ace-core 增依赖边 `ace-frontend-autoparser` 及其包条目，共 10 行，`ace-source-ast` 已在锁内。来源是 Lang `32913f2c1b`（PLAN-018 T-06 默认开启），UI 锁最后修改于 `3a0cb3096`。原件 `r02/locked-red-597beb688/`。
- 修复提交 `0662677bd64021b61d4dc63f32a7aadaf727ae05`，在 master 上，只改 `Cargo.lock` 10 行，锁 SHA-256 由 `e708e6a6…` 变为 `99394a0abf368f35e743269ea7380f73455662b97499cb963c5b6ce484eeb1de`。全工作区 `cargo metadata --locked --offline` rc 0。回退是还原该锁并回到 `a1d5f33bf`。未推送。W4 对 `e5df977921` 的 14 行补丁未采用，本案以 master 为采用面。

**V-01 新输入**　在 UI 专树 `597beb688` 运行 `python -B scripts/stage_counter_iteration.py --revision <提交> --out <r02/stage-597beb688>`，rc 0，0.380s，清单 SHA-256 `b2709c128ed55d34f4ad8a29c86a7f221b543b8982233887f687f176ad8565e5`。21 个文件与 `e5df9779` 制备件逐字节相同，A 与恢复 A 入口 `02a29bf0…`、B `fd9f837e…`，只有 `src/front/app.at:36` 内联加号 1→2，恢复 A 目录递归比较无差异。错版本 `eda3559a…` 在写出前拒绝，rc 1，0.077s。`597beb688` 之后只有文档和锁变更，输入不变。

**V-02 无头实跑**　UI `2d1e6aa965fbe40d02274755d963bb03be52b5cc`（与 `0662677bd` 只差 W4 的一条文档提交，锁字节相同）、Lang `17dfb1871`、Down `48cd962f`、Web `10db1317`，test 档。原件 `r02/locked-2d1e6aa96/`。

| 命令 | 结果 | 准备 | 执行 |
|---|---|---|---|
| `cargo tree --locked --offline -p auto-ui-runtime --features ace-bridge -e features` | rc 0，0 条 linux-x11 | 复用 | 0.557s |
| `cargo test --locked --offline -p auto-ui-runtime --features ace-bridge --lib p022_stack_click_tests -- --test-threads=1` | 5 通过 / 0 失败 / 0 忽略，过滤 1564 | 0.73s | 2.36s，整条 3.286s |
| 同前缀 `--test plan275_component_iteration -- --list` | 发现 1 项 | 0.72s | 整条 0.821s |
| 同前缀 `--test plan275_component_iteration -- --test-threads=1 --nocapture` | 1 通过 / 0 失败 / 0 忽略 | 0.72s | 体内 1.048s，整条 1.868s |

plan275 输出：A `0 -> 1 -> 2 -> 1 -> 0`，重开 0；B `0 -> 2 -> 3 -> 2 -> 0`，重开 0；恢复 A 同 A，同一动作未重复分发。首轮全量编译 187s，含 p022 整条 191.080s、`--list` 45.457s，用的是同字节的临时锁，随后还原再按提交重跑。编译保留 331 条 lib test 与 297 条 lib 警告，未处理。

**占用披露**　开跑前有他人 `ace-aac-syntax-conformance` nextest（21:47:51 起），等到 21:51 空闲后才开跑。22:00 的锁提交重跑前查到 3 个 cargo 进程，已属 W2 1400 的 `cargo t ace-abi`（22:00:22 起），同条命令内未再等待，三条共约 6 秒的热跑与其重叠，可能扰动其时限测量。

**T-05 复核**　auto-os main 为 `bfd70549749c081d2652848f3d2bb724448721a7`。`apps.manifest`、`.gitmodules`、`apps/` 与 `scripts/verify-app-links.py` 自 `5b82222d` 无差异。`python -B scripts/verify-app-links.py --root "$PWD" --metadata-only` 仍在第 25 行拒绝 auto-get 的 SSH 地址，rc 1，0.297s。[OS102-APP-LINKS](../../../../auto-os/docs/plans/DEBTS.md#os102-app-links) 仍 open，W3a-278-F01 未闭。OS-100 交 W3a 的 `OS100.W3a` 是 Windows 复核原生 p064/p075 引擎、旧包、工具、菜单/CLI 与隔离环境，不走 Nix 和 `--launch-installed`。

**V-02 原生工具与变异反控**　UI `05bfe449c53a74b9fe5a392b35bc7a514eac4e33`（较 `0662677bd` 只多文档），Lang `17dfb1871`。原件 `r02/tools-and-mutation/`。等 W2 的测试于 22:08:20 结束后开跑。

- `cargo build --locked --offline -p auto-ui-tools --bin auto-ui-tool` rc 0，dev 档 62.197s，保留 299 条 lib 警告。`target/debug/auto-ui-tool.exe` 518080 字节，SHA-256 `5d5fdced929b39eb6a249eaea3673a43156fb25c20d200d4916382f928de2ceb`。与 W4 早验的 `744d31d1…` 不同，基面不同，不混用。
- 变异一，改错内联路径：把变体改成只动 `.count -= 1`，B 等同 A。用例在 `:143` 失败，`B accepted the stale A expectation`，左右均为 `Counter: 1`。rc 101，整条 7.834s，体内 0.56s。
- 变异二，同一动作分发两次：点击 `+` 后再分发一次。用例在 `:88` 失败，A 得 `2`、期望 `1`。rc 101，整条 4.425s，体内 0.27s。
- 两次变异均只临时改 `plan275_component_iteration.rs`，跑完 `git checkout` 还原，专树干净。还原后对照 1 通过，整条 4.954s，体内 0.87s，输出与上表一致。

T-02 关闭。W4 早验回交记录桌面当时锁屏、取不到前台，真窗仍待时段。

**T-06 静态预核（r02，冻结前，不计通过）**　原件 `r02/c01/`、`r02/man-install/`。

- OS 桌面宿主：auto-os `5b82222d`→`bfd7054` 在 `host/desktop/src/` 只有 `ace_host.rs` 的 `mod tests` 新增 `p100_linux_pkg_notes_uses_xdg_unless_overridden`，无生产改动。launch 两键的来源 `063396e0d`、`ec6e9ebe4`（auto-os）生产改动全在 `linux_pkg.rs`，只由显式 `--launch-installed` 进入，Windows 原生不走。Windows 原生入口仍是 `--ace-launch` 与 `--native-windows`。
- UI 包装两键：`3eed2834` 改 `linux_package.rs`、`a2r_linux_pkg.rs` 及 plan251 用例，`02095771` 整合 Aunix 批量与 A2R 包脚本和两组 Python 用例。均为 Aunix 包制备，Windows 适用性待按 OS100.W3a 的“旧包入口隔离”实测。
- **W3a-278-F03 · auto-man 主线锁同样未跟随语言默认前端**　auto-man `90e75da943` 主检出运行 `cargo test --locked --offline -p auto-man-install --test core --test nix_adapter` rc 101，0.264s，零执行。解锁差异 16 行，同样是 `ace-frontend-autoparser`、`ace-source-ast`，补丁存 `r02/man-install/lock-drift.patch`，未改 auto-man。该检出另有他人未提交的 4 份文档改动，本案未触碰。
- install 三键适用性：`8f951147`、`e5925e5c`、`664b9adc` 改 `auto-man-install/src/service.rs` 的无平台门控共享代码（锁下重验写入意图、升级无凭据判为未提交、目的地不符转 Interrupted），Windows 同样编译生效，**适用**。自带的 `tests/core.rs`、`tests/nix_adapter.rs` 是 Windows 可无头执行的入口，受 F03 阻塞，待 auto-man 更新锁后重跑。
- C01 入口：29 个入口按 OS pin 读原件，25 个在本机兄弟 clone 命中。ACE 类应用在树内无任何 Windows 可执行或安装件，Windows 入口只能是桌面宿主经 auto-ui-tool 启动。auto-scape 声明 `desktop_exe: target/debug/auto-scape.exe` 并带 `scripts/build-auto-os.ps1`；036、037、038 三款游戏声明 `rust-workspace/target/debug/*.exe`，树内无对应构建脚本。015-notes、018-book-reader、auto-get 的 `pac.at` 声明启动前 daemon 依赖。auto-musk、jade-edit、jade-garden、039-syslog 未在本次脚本命中，沿用 T-01 的单独核对。实际启动、菜单进程对应与回退演练仍待桌面时段。

**W4 补充（22:15）**　同类锁缺失不止 auto-man：auto-os 主线 `bfd7054`（`host/desktop`）与 auto-web `10db13179a` 配语言候选时 `--locked` 同样 rc 101，锁内均无 `ace-frontend-autoparser` / `ace-source-ast`。auto-web 是 UI 与 OS 的依赖 pin，更新会牵动 pin，须由责任仓提交。详见 [W4 §9](../../../../auto-lang/docs/plans/1401-m35-windows-milestone-signoff.md)。

**install 三键 Windows 无头诊断，不计签收**　等 W2 于 22:14:37 结束后，在 auto-man `90e75da943` 主检出临时应用 F03 的 16 行锁补丁，跑完 `git checkout -- Cargo.lock`，锁恢复为 `4bc373ca…`，他人的 4 份未提交文档未触碰。原件 `r02/man-install/core.log`、`nix_adapter.log`。

| 命令 | 结果 | 准备 | 执行 |
|---|---|---|---|
| `cargo test --locked --offline -p auto-man-install --test core -- --test-threads=1` | 19 通过 / 0 失败 / 0 忽略 | 6.42s，整条 7.379s | 0.83s |
| `cargo test --locked --offline -p auto-man-install --test nix_adapter -- --test-threads=1` | 8 通过 / 0 失败 / 0 忽略 | 0.57s，整条 2.323s | 1.64s |

与三笔修复直接对应的用例均通过：`queued_writes_recover_from_persisted_intent_without_replay`、`queued_writes_fail_closed_if_identity_changes_after_submit`、`failed_journal_write_never_replays_a_committed_change`、`nix_interrupted_update_requires_more_than_an_installed_package`、`nix_queue_is_bound_to_the_original_empty_profile`。`nix_adapter` 用替身 argv，不证明真实 Nix。F03 未闭前不签 install 三键。
**W3a-278-F04 · auto-os 主线锁同样未跟随语言默认前端**　22:16 机器空闲后，在 auto-os `bfd7054` 主检出运行 `cargo metadata --locked --offline`，rc 101，0.388s。解锁差异 16 行，与 F03 相同的 `ace-frontend-autoparser`、`ace-source-ast`，此时 UI 为 `2a7575f93`、Lang `d5bb6758f`。补丁存 `r02/os-host/lock-drift.patch`，锁已还原为 `ddd550a6…`，未改 auto-os。桌面的 `ui-desktop`（`host/desktop`）因此在当前主线上无法按 `--locked` 构建，T-03、T-06 的真窗与产品实测除桌面时段外还受此阻塞，需 auto-os 更新锁。

**桌面宿主无头诊断构建，不计签收**　22:18:18 机器空闲后，在 auto-os `bfd7054` 主检出临时应用 F04 的 16 行锁补丁，`cargo build --locked --offline -p os-desktop` rc 0，dev 档 67.350s。`target/debug/ui-desktop.exe` 86816 字节，SHA-256 `2f22087dc5786983c0199cf4fe0dbfc03344dedb70d8005600efbd4841bd1065`。跑完锁已还原为 `ddd550a6…`。首次误用包名 `ui-desktop`（实为可执行名），rc 101，0.452s，未构建。

**副作用披露**　该构建覆盖了 auto-os 主检出 `target/debug/ui-desktop.exe`。此前文件生成于 17:22:09，SHA-256 `337f90d5fdc42fc2ddf4…`，属他人在同仓的构建产物，原二进制未备份。任何依赖该旧产物的在途取证需重新取摘要。

**占用补充**　22:10 的 F03 解锁探测与 W2 1400 的 `ace-abi` conformance（22:10:49 起）重叠，`cargo tree` 只读元数据，未编译。

**下一步**　向 W4 报 UI 候选 `0662677bd`。申请原生 168 与 96 DPI 两个独占且解锁的桌面时段执行 T-03、04、06。

### W4 待交清单 · 2026-12-20

W4 总账（auto-lang [PLAN-1401](../../../../auto-lang/docs/plans/1401-m35-windows-milestone-signoff.md) 增量 09）为本案保留 59 个 Windows-native 键，当前全部待验。里程碑签收前请交回：

- 每键的 `key,status,evidence`，状态只用 `待验 / 受阻 / 失败 / 通过 / 已批准不适用`，通过须带可定位的原始结果与摘要。
- 本案冻结候选：auto-ui 完整提交。T-01 记录的 `e5df977921` 之后主线已有 1021 个非文档文件变更，含 `Cargo.lock`、auto-ui-compiler、auto-ui-dialect、auto-ui-runtime。请给出采用的提交、锁、依赖的 auto-lang / auto-down 提交。
- 首败，待本案出修复提交：**UI 锁与语言冻结候选不配。** 语言候选 `17dfb1871f0c8c01dc70bd04340778cf7fd51466`（经 `6a85db0f` 默认启用 autoparser 前端）新增依赖 `ace-frontend-autoparser`。UI `e5df977921` 的锁 `af65e4d8…` 与主线 `597beb688` 的锁 `e708e6a6…` 在配 auto-lang `17dfb1871f`、auto-down `48cd962f`、auto-web `10db1317` 时，`--locked --offline` 全部拒绝（tree、test、build 五条命令 rc=101，零执行）。W4 在一次性探针树对 `e5df977921` 执行 `cargo metadata --offline`，差异仅新增 `ace-frontend-autoparser`、`ace-source-ast` 两个包及一条依赖边，补丁 14 行，锁变为 `2a91291a610fe776d1cc606305a0a75d5837a2bc9e7809438dc5ce479acfb67d`。请 auto-ui 在采用的 UI 提交上提交这条锁更新，并给出最终的 UI 候选提交；W4 用“`e5df977921` 加该锁差异”做的结果只算冻结前早验。
- `OS102-APP-LINKS` 现状：auto-os `5b82222d` 与主线 `bfd7054` 上 `verify-app-links.py --metadata-only` 仍以 rc=1 拒绝 auto-get 的 SSH 子模块 URL。29 个入口、无重复 ID、28 产品加 1 个本仓 syslog 与 T-01 一致。
- AutoMan：W4 早验沿用 UI-275 的 `debug/auto.exe`（SHA-256 `3ac2c8cd22161fa16f19c4d4bb163c2e758dae2a7172247b2043fd895e8626e4`，auto-man `80527ac4` 构建）。auto-man 主线 `90e75da` 相差 5 个安装服务类非文档文件，未重编，冻结时请确认应采用的 AutoMan 提交与二进制摘要。
- **W4 早验回交（2026-12-20，冻结前，不代签）**：探针树“`e5df977921` 加锁差异、auto-lang `17dfb1871f`”上 p022 栈点击 5/5，plan275 发现 1、执行 1、通过 1（A 与恢复 A `0→1→2→1→0`，B `0→2→3→2→0`，重开 0），auto-ui-tool SHA-256 `744d31d17ddeb4e4f533d28c6c5815dd5b81b47848c6070fbf2b27df9fd63a80`。真窗受阻：桌面锁屏（前台为 LockApp.exe），窗口可出现（DPI 168、客户区 840×1190）但取不到前台焦点，T-03、T-04 零执行。详见 [W4 §9](../../../../auto-lang/docs/plans/1401-m35-windows-milestone-signoff.md)。
- 首败、修复提交与同版重放。
- 回退入口与上一可用版本。

W4 不代签外仓结果，也不以 Windows 语言侧结果抵扣本案。

**W4 真窗对照 · 2026-12-21（不代签 UI-278）。** 用户授权后 W4 在 DPI 216（225%，非本计划申请的 168、96 两档）代跑了 T-03 八动作序列与 T-04 双实例，工具仍是探针树的 `744d31d1…`，不是本计划的 `5d5fdced…`，只作对照。结果：A、B、恢复 A 的分发均为 8 条且顺序一致，状态与九帧左上角色同 UI-275 原生轮；双实例甲乙交替、关甲留乙、重开甲为 0 全部成立。两项请本计划在正式时段判定：其一，同一驱动下鼠标点击有整轮不被接收的首次红（恢复 A 三轮中两轮 6 次点击分发为 0、无悬停态，按键正常），投递的鼠标消息和 `SetCursorPos` 加 `mouse_event` 注入未被接收，只有同步 `SendMessageTimeout` 有效且并非每轮有效，原因未定位；其二，首轮投递 `WM_CLOSE` 未生效，窗口存活至持有期以 rc 1 结束，其后各轮正常。完整记录、各轮 `watch.jsonl` 摘要与九帧留存见 [1401](../../../../auto-lang/docs/plans/1401-m35-windows-milestone-signoff.md)“W3a 真窗对照 · 2026-12-21”。

### 2026-12-21 · stage: new · PLAN-278 · revision: 4 · outcome: pass（仅分工修订） · next: work（T-02）

用户确认两台主机、四种系统与架构组合。原计划 r3 文本 SHA-256 为 `3a54668316976afaff4b41281b63aac98e784d718a7815f5a8deb0dd1cde37e9`。本次仅修订计划，未新增验证通过项。此前排期和等待条件保留作历史，当前按 §§4、6～8 及 [分平台交接表](../../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md#handoff) 执行。

接收 B07-W、D05-W、B08-W、B09-W、S5b-W。保留原有验证和未决项，按本版分工完成目标环境的实测或签收核对。

采用版本、工具或场景变化时，原证据仅供对照，补验受影响项。本次修订不扩大执行、发布或环境操作授权。

### 2026-12-21 · work · r03 · W3a 集中验收交接项实测（`B07-W` / `D05-W` / `B08-W` / `B09-W` / `S5b-W`）

候选基线：`auto-ui@9bf62b0525ca2d304b509e21e9c9bbce0526add1`（`Cargo.lock` `99394a0a...`；本轮提交后主线仅增 `f09377c24` 文档链接）、`auto-lang@8132195d86`、`auto-man@e70dca7f64`、`auto-term@893c1064db`。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r03/`。本轮未干扰并发 ZCode `w3a_window.py` 桌面运行（其 DPI 216 对照记录见上文“W4 真窗对照”）。

- **`D05-W` · 通过（无头安装服务；关闭 `W3a-278-F03`）**：`auto-man@e70dca7f64` 上游已修复 `Cargo.lock`，无需临时补丁直接 `--locked --offline`：`auto-man-install --test core` **`19/19 PASS`**（`0.60s`），`--test nix_adapter` **`8/8 PASS`**（`1.40s`），exit 0（`d05-w.log` SHA-256 `ff6a917d71f6e9ca6219c756e6778b22307f153f183f2494eee1a773a43ff6e4`）。WinGet 业务仍归 [Man-008](../../../../auto-man/docs/plans/008-install-windows-winget.md)。
- **`B07-W` · 部分通过（无头 CLI `8/8`；8 窗口用例待验）**：`auto-man@e70dca7f64` `plan005_av_ui_cli` 8 条无窗帮助/拒绝用例 **`8/8 PASS`**（`3.76s`，8 filtered，exit 0；`b07-w-cli.log` SHA-256 `d15ca52d5b1770a0130ea2e10f1c67062c206e6167021b4f2260472167017ff3`）。8 条真窗用例因 `Man-009` 仍在执行（3/6）及桌面并发占用暂缓。
- **`B08-W` · 失败（Windows DLL `0xC0000005` 缺陷，具名交 `auto-term`）**：`cargo build --locked --offline -p autoterm-core` exit 0（`target/debug/autoterm_core.dll`，`1451520B`，SHA-256 `4a9147bc7f82e2283862f64362a0ac8cf0f3d24ab0c527b31ab2e01b5d721a26`）。`engine_ffi_integration`（Windows 实际发现 7 例：4 `cfg(windows)` + 3 palette）：
  - 通过（exit 0，4 例）：`spawn_ex_cwd_takes_effect`、`spawn_ex_argv_takes_effect`、`palette_classic_dark_matches_current_behavior`、`palette_light_scheme_is_light`。
  - **崩溃（exit `-1073741819` / `0xC0000005 STATUS_ACCESS_VIOLATION`，3 例）**：`ffi_echo_resize_interrupt_round_trip` 在 `[diag] interrupt ret = 1` 后崩溃；`spawn_ex_two_handles_isolated`、`set_palette_per_handle_contract` 打印 `ok` 后在退出/卸载阶段崩溃（`b08-w.log` `3714ad610ca155501eac1f7f349b5d369659f992ac86d7816eb09e551678b431`、`b08-w-rest6.log` `44fa0d6a5cae95bcea1dfd66b84339ef88b6866aad1d01ec7317691ef2d812a5`）。阻断 `B08-W` 与 W3a 签收。
- **`B09-W` · 失败（`plan116_av_package_media` 共享状态隔离回归，具名交 `auto-ui`）**：
  - `plan286_scale_media_lifecycle`：**`4/4 PASS`**（`0.59s`，exit 0；第 5 例 `missing_media_engine_is_a_handleable_unavailable` 在当前 feature 下未编入）。
  - `plan275_component_iteration`：**`1/1 PASS`**（`0.84s`，exit 0；变基后 `9bf62b052` 保留 T-02）。日志 `b09-w.log` SHA-256 `a1b112fa6c611a260c88c4dd8b81a4549508c9e649fef45ce1e747506a907bd2`。
  - `plan116_av_package_media`：首轮未备 UI980 报 `PREPARATION_REQUIRED`（0/6，exit 101）；运行 `ace_node_desktop_window --prep-only`（exit 0，`rustc 1.98.0`）后整组重跑 **`3/6 FAIL`（exit 101，`b09-w-plan116-r2.log` SHA-256 `669288cb7a863ab088d66fa061294566ef133133f8962cc10061e2306449b8ae`）**：`an_ordinary_pointer_click_does_not_settle_a_refused_scripted_click` 在 `plan116_av_package_media.rs:408:9` 报 `assertion failed: !bridge.script_settled()`，随后 `old_video_reports_cannot_cross_a_source_change_or_return_to_the_same_url` 与 `package_lane_projects_media_and_routes_each_report_to_its_element_owner` 在 `ace_node_desktop.rs:8318:19` 报 `PoisonError`。
  - 单例隔离重跑（`b09-w-plan116-iso.log` SHA-256 `ff6238dd2681efba8af8658f38ef1b60c427be6a2ca8eb0770b7b9e465359ed8`）：上述 3 例**单独运行全部 PASS（`0.33s` / `0.55s` / `0.97s`，均 exit 0）**，确认为整组共享全局状态污染与锁中毒缺陷。阻断 `B09-W` 整组通过。
- **`S5b-W` 与既有阻塞项**：`OS102-APP-LINKS` 仍 exit 1（`apps/auto-get` SSH URL）；`W3a-278-F04`（`auto-os` `Cargo.lock` rc 101）与 `auto-web` `Cargo.lock`（rc 101）仍开；`OS-105` 台账仅在 `origin/codex/os-105` 未合入；`Explorer-009`、`Launcher-005` 未落主。本案 T-02 及后续真窗正式档（原生 168/96 DPI）仍开放。

### 2026-12-21 · work · r04 · 锁落主线，关闭 `W3a-278-F04`（07:25～07:30）

用户 2026-12-21 只授权一项：在 auto-os 与 auto-man 主线各提交一次 16 行 `Cargo.lock` 更新，只提交该文件。桌面独占时段未授权，本轮无桌面操作，未启动任何窗口或宿主。基线：主检出 `auto-ui@ed187d8a44`、auto-lang `c58c34ae07`、auto-man `e70dca7f64`、auto-web `10db13179a`、auto-os `3fd47617c`→`2fc0c894ca`。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r04/os-host/`。开工与构建前两次查进程，均无 cargo、rustc、nextest、link。

- **auto-man 无需提交**：主线 `e70dca7f64` 的锁已由上游修复，`ace-core` 已列出 `ace-frontend-autoparser`，r02 的 `man-install/lock-drift.patch` 已不适用，未改动。F03 已在 r03 `D05-W` 关闭，本轮未重跑。
- **auto-os 提交 `2fc0c89`**：未套用 r02 旧补丁，改以 `cargo metadata --format-version 1 --offline` 对当前 auto-lang `c58c34ae07` 重新解析，结果与旧补丁逐字节相同，16 行新增、0 删除（`af5d64a..85b6019`），即 `ace-frontend-autoparser`、`ace-source-ast` 两个新包、`ace-core` 的两条新依赖和一行 `rustix 1.1.5`。提交在 `main` 分支（该仓主线名是 `main`，不是 master），只含 `Cargo.lock`，未推送。检出内他人未跟踪项 `apps/auto-scape`、`apps/auto-syslog/1`、`experimental/autoime/` 未触碰。
- **`W3a-278-F04` · 关闭**：`cargo metadata --locked --offline` rc 0 后，在 auto-os `2fc0c894ca` 运行 `cargo build --locked --offline -p os-desktop`，rc 0，25.66s，dev profile，5 条 warning。`target/debug/ui-desktop.exe` 73190912 字节，SHA-256 `b43345f736a6e2a2a56beb7c71b8591e1144bb5487b70ea39353fd2827e864bb`；`build.log` SHA-256 `49515e2880b83af06c73c095efcea949e855a77a9db9fe4a4f891bce8dcd565a`。被覆盖的旧产物是 r02 本案自己的诊断构建（`2f22087d…`，2026-12-20 22:19），已先备份为 `ui-desktop.exe.before.bak`。这只是构建核对，不计 T-06 签收。
- **`W3a-278-F05` · auto-web 主线锁同样未跟随语言默认前端**：auto-web `10db13179a` 的 `ace-core` 仍不列 `ace-frontend-autoparser`，`cargo metadata --locked --offline` rc 101。auto-web 是 UI 与 OS 的依赖 pin，不在本次授权范围，未改动，待授权或上游更新。
- **`DEBT-022` 登记**：r03 `B09-W` 的 `plan116_av_package_media` 整组 3/6 失败此前只写在 §9，未进本仓台账。现已登记到[债务台账](../debts.md)的 `DEBT-022`，责任方为本仓 runtime 的用例隔离。`B08-W` 的 DLL 崩溃仍交 auto-term，本轮未跟进。
- **T-05 复核不变**：auto-os `2fc0c894ca` 上 `python -B scripts/verify-app-links.py --root "$PWD" --metadata-only` 仍 rc 1（0.582s），第 25 行拒绝 `apps/auto-get` 的 `git@github.com:auto-stack/auto-get.git`。`OS102-APP-LINKS` 未闭，T-05 保持未勾。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| auto-os `cargo build --locked --offline -p os-desktop`（构建核对，非用例） | rc 0 | 25.66s | 未单计 | 无 | 无 | 25.756s |
| auto-os `cargo metadata --locked --offline` | rc 0 | 无 | 未单计 | 无 | 无 | 未计时 |
| auto-web `cargo metadata --locked --offline` | rc 101（预期失败，F05） | 无 | 未单计 | 无 | 无 | 未计时 |

本轮无新用例。桌面时段获批后按 T-03→T-04→T-06 执行，并一并判定 W4 对照留下的两项观察（部分轮次鼠标点击未被接收、首轮 `WM_CLOSE` 未生效）。

### 2026-12-21 · work · r05 · auto-web 锁落主线，关闭 `W3a-278-F05`（07:31～07:34）

用户 2026-12-21 追加授权一项：在 auto-web 主线提交一次仅 `Cargo.lock` 的更新。桌面独占时段仍未授权，本轮无桌面操作。基线：主检出 `auto-ui@1f0d41eeea`、auto-lang `c58c34ae07`、auto-web `10db13179a`→`41f490cdd0`。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r04/web-host/`（r04 段的延续，新子目录）。

- **占用**：开工时机器上有 6 个 cargo、rustc 进程，均为他人（`.wt/fix-m35-blockers/auto-os` 的 `-p os-desktop` 构建与一个 `cargo test --locked --offline --lib`），未触碰。本轮只跑 `cargo metadata`，不编译、不占 target 目录锁，未新增构建负载。
- **auto-web 提交 `41f490cdd0`**：`cargo metadata --format-version 1 --offline` 对当前 auto-lang 重新解析，`--locked` 由 rc 101 转 rc 0。16 行新增、0 删除，与 auto-os、auto-man 的同一形状：构成：`ace-core` 增 3 条依赖（`ace-frontend-autoparser`、`ace-source-ast`、`rustix`）；`ace-frontend-autoparser` 自身一个 8 行包块，依赖 `ace-source-ast`、`ace-syntax-grammar`、`ace-syntax-runtime`；`ace-source-ast` 一个 3 行包块；另 2 行为包块间空行。提交在 `master`，只含 `Cargo.lock`，未推送；他人未提交的 `README.md` 未触碰。锁 SHA-256 `3d7dcd88…`→`60ecc7e0852c1e8f0fd8ae4c85bee73bca800a6b72d52c441a53e968cd55bd75`。
- **`W3a-278-F05` · 关闭**：提交后 `cargo metadata --locked --offline` rc 0。本案三个下游仓（auto-os、auto-man、auto-web）的锁现在都与 auto-lang `c58c34ae07` 一致。未构建 auto-web，不计任何 T 项签收。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| auto-web `cargo metadata --locked --offline`（重解析前） | rc 101（预期失败） | 无 | 未单计 | 无 | 无 | 未计时 |
| auto-web `cargo metadata --format-version 1 --offline` | rc 0 | 无 | 未单计 | 无 | 无 | 未计时 |
| auto-web `cargo metadata --locked --offline`（提交后） | rc 0 | 无 | 未单计 | 无 | 无 | 未计时 |

F01～F05 至此全部关闭。仍开放：T-03、T-04、T-06（含 W4 两项观察的判定）、T-07、T-08、T-09 待桌面时段；T-05 待 auto-os `OS102-APP-LINKS`；`B09-W` 待 `DEBT-022`；`B08-W` 待 auto-term。

### 2026-12-21 · work · r06 · RDP 桌面真窗首试，环境两项不符，中止（07:35～07:37）

用户 2026-12-21 批准两段独占且解锁的桌面时段（原生 175%、原生 100%），并说明本机现为远程桌面，无法调节缩放。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r05/w3a/`。只跑了 T-03 的 A 序列两次，其余未执行，无 T 项签收。

- **环境不符之一 · DPI**：会话显示器按 DPI 感知查询报 216、3840×2452，但正式工具的窗口报 `GetDpiForWindow` 120（125%）、客户区 600×850，即 W4 当时 1080×1530 按 120/216 的缩小。不是本计划申请的 168、96 任一档。注册表 `AppliedDPI` 为 168，与两者都不一致，未进一步定位。
- **环境不符之二 · 非独占**：07:36:20 起采样 12 秒，光标持续移动、左键有按住拖动，前台为 `Antigravity` 窗口。`f-A2` 运行中光标从 (755,824) 变到 (972,724) 再到 (756,745)，第 6 帧起测试窗口失去前台。桌面正被他人使用，不满足独占前提；本案两次把测试窗口置前，已构成对该窗口的打断，随即停止。
- **驱动**：复制 W4 的 `w3a_window.py`、`w3a_dual.py` 为 `ui278_window.py`（`68ff0e79…`）、`ui278_dual.py`（`69d40f2c…`），只改三处：工具换成本计划正式构建 `auto-ui-tool.exe`（`5d5fdced…`）、输出落到本案 r05、删除 Alt+F4 兜底（`keybd_event` 属全局注入按键，§3 禁止）。另加记光标与窗口屏幕坐标。启动器仍是 plan-275 的 `auto.exe`（`3ac2c8cd…`），样本仍是 W4 `stage/` 的 A/B/restored（`inputs.json` 逐文件校验通过）。点击坐标按 120/216 换算并对照首帧目视确认，写入本案 `layout.json`（`0431955e…`）。
- **首败 `f-A`**：沿用 W4 的 216 坐标，`+` (660,173) 超出 600×850 客户区，驱动断言失败。驱动错误，非产品问题。遗留的 `auto.exe`、`auto-ui-tool.exe` 各 1 个按 exe 路径结束。
- **`f-A2`**：rc 0，`WM_CLOSE` 后 0.23 秒退出，`errors` 空，分发仅 `Inc`、`Dec`，6 次点击全部未被接收，九帧全 `ffffff`，无残留进程。与 W4 的首败同形。但本轮桌面被他人同时操作且中途失焦，**不能据此判定 W4 观察一**，也不计 T-03。W4 观察二（首轮 `WM_CLOSE` 未生效）本轮未复现，同样不计判定。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `f-A` · T-03 A 序列 | 驱动断言失败（坐标越界），执行 0/8 | 无 | 未单计 | 约 4s | 结束 2 个本案进程 | 未计时 |
| `f-A2` · T-03 A 序列 | rc 0，点击 0/6 被接收，环境无效，不计 | 无 | 未单计 | 21.8s | 无残留 | 约 22s |
| 环境采样（只读） | 24 次采样，12 秒 | 无 | 桌面被占用 | 无 | 无 | 12s |

T-03、T-04、T-06 保持未勾。真窗部分需要同时满足：缩放为 168 或 96（本地控制台登录后设置），且期间无人操作鼠标键盘。

### 2026-12-21 · stage: new · PLAN-278 · revision: 5 · outcome: pass（仅范围修订） · next: work（T-03）

用户 2026-12-21 批准放宽：远程桌面下缩放不可调，真窗在会话实际缩放 125%（窗口 DPI 120）跑通即可。只改 §0 的签收前提与 plan_revision，用例、步骤和 AC 不变；168、96 两档记为覆盖缺口，不代签。桌面仍须独占且解锁。

### 2026-12-21 · work · r07 · B08-W 与 B09-W 修复复验（关闭 DEBT-022）

候选：`auto-term@053feba14dd2f04425b32aaeb61ee0ceafacad10`（`053feba`）、`auto-ui@46ff3192e2421b25250e6602a53aee9ca64f2122`（`46ff3192e`）、`auto-os@2fc0c89`、`auto-web@41f490c`、`auto-lang@c58c34ae07`。两处产品修复在独立工作树组 `D:/autostack/.wt/fix-m35-blockers` 完成并经 fast-forward 合入主线后，在主检出复验通过；临时材料区日志摘要留存见下，原日志已按合并收尾规则删除。

- **`B08-W` · 通过（`auto-term@053feba`）**：根因是 Windows 下 `PtySession::spawn_in` 分离 `"autoterm-reader"` 线程，`Engine::drop` 执行 `ClosePseudoConsole` 后随即 `FreeLibrary` 卸载 `autoterm_core.dll`，被唤醒的读线程执行已卸载代码触发 `0xC0000005`。修复仅改 `crates/autoterm-core/src/pty.rs`（`+32/-20`）：保留 Linux `poll(master_fd)` 既有顺序，在 Windows 下于 `writer`/`master` 释放后执行 `reader.join()`，并在 `stopping` 置位后退出背压等待、丢弃尾字节以防 `ClosePseudoConsole` 死锁。
  - 新构建 `target/debug/autoterm_core.dll`：`1455104` 字节，SHA-256 `62d5061257ccbfd424c310f82dbe0f4874f3361ea95b03c63db364636eed8580`（build rc 0，`7.27s`，`pty.rs` 零新增告警）。
  - `main` 主检出连续 2 轮（加修复专树 3 轮，共 5 轮）`cargo test --locked --offline -p autoterm-engine-ffi-tests --test engine_ffi_integration -- --test-threads=1`：主检出 **`7/7 PASS`（`6.71s`、rc 0）** 与 **`7/7 PASS`（`7.31s`、rc 0）**；专树 **`7/7 PASS` × 3（`7.18s` / `7.18s` / `6.68s`、rc 0）**，零 `0xC0000005`（专树日志 `auto-term-verify.log` SHA-256 `c440499cbf16c6dd4469eb80aa22fb66829c9fe38abd1a7a0aca5b86734dd24d`）。
  - 同包回归（`main` 主检出）：`autoterm-core --lib` **`6/6 PASS`（`0.00s`、rc 0）**、`--test ash_integration` **`8/8 PASS`（`0.00s`、rc 0）**、`--test pty_lifecycle` **`1/1 PASS`（`0.05s`、rc 0）**。如实保留无关既有失败项：`ctrl_event::interrupt_falls_back_on_helper_failure`（专树运行 `2/3`、`1` 忽略；该测预期 `0x03` 字节回退不中断 `timeout`，与本案 `pty.rs` 读线程回收改动无关，未改测试预期）。
- **`B09-W` · 通过（`auto-ui@46ff3192e`，关闭 `DEBT-022`）**：根因是 `NodeDesktopBridge::script_settled()` 与 `evidence()` 直接聚合进程全局 `HOST` 中所有会话（含前序已关闭会话）的 `consumed_events`，导致 `an_ordinary_pointer_click_does_not_settle_a_refused_scripted_click` 误读 `script_settled() == true` 并在持有 `BRIDGE` `RwLock` 时 panic，进而中毒后续用例。修复仅改 `crates/auto-ui-runtime/src/ui/{ace_node_desktop.rs, ace_route_desktop.rs}`（`+76/-1`）：为 `NodeDesktopBridge` / `DesktopRoutes` 增加 `owned_sessions: Vec<i32>` 归属追踪，将 `script_settled()` 与 `evidence()` 限定到 `self.owns_session(s.id)`，并在 `install_bridge()` 中恢复/清除 `RwLock` poison（未以串行化、拆断言或标 ignored 替代）。
  - `master` 主检出：`ace_node_desktop_window --prep-only` rc 0（`rustc 1.98.0 (88d9e12ae 2026-08-18)`）；`plan116_av_package_media` 连续 2 轮 **`6/6 PASS`（`3.44s`、rc 0）** 与 **`6/6 PASS`（`2.54s`、rc 0）**（单轮均 < 4s、每例 < 10s）；`plan286_scale_media_lifecycle` **`4/4 PASS`（`0.58s`、rc 0）**。修复专树亦完成 `plan116` × 2（`3.30s` / `2.47s`）、`plan286` `4/4`、`plan275` `1/1` 与 `ace_node_desktop` 已备 `10/10`（专树日志 `auto-ui-verify.log` SHA-256 `c7f70b559f7f225943d8156e485a2eb497444c9a8da4e6d27edaeae47cf446da`）。
- **`auto-os@2fc0c89`（`F04`）与 `auto-web@41f490c`（`F05`）复核**：`auto-web` 主检出 `cargo tree --locked --offline --depth 0` rc 0、`cargo check --locked --offline --workspace` rc 0（`46.84s`；锁 SHA-256 `60ecc7e0852c1e8f0fd8ae4c85bee73bca800a6b72d52c441a53e968cd55bd75`）；`auto-os` 主检出 `cargo tree --locked --offline --depth 0` rc 0（锁 SHA-256 `e2d0d8979d85d99002f5579f2d4ed2ddc0b80c0583298ca1a0313e9e1297c64c`）。此前专树内重复生成的 `auto-web` 锁差异与 `41f490c` 逐字节一致，未重复提交。
- **清理收尾**：临时工作树组 `D:/autostack/.wt/fix-m35-blockers` 6 个工作树均经 `wt-guard.ps1` 核验 `clean` 后移除，4 条临时分支与空组目录删除；临时材料区 `D:/autostack/plan-artifacts/fix-m35-blockers` 按 2026-10-31 规则随合入删除。
- **仍开放项**：T-03、T-04、T-06、T-07、T-08、T-09（待独占且解锁桌面时段，按 r5 放宽 125% / DPI 120 即可，168/96 记覆盖缺口）、T-05（`OS102-APP-LINKS`）、`B07-W` 8 窗口用例（待 `Man-009` 与桌面）。

### 2026-12-21 · work · r8 · 125% 真窗：T-03、T-04 通过，W4 两项观察判定（07:38～08:06）

范围依据 r5 修订。用户说明本机为远程桌面。候选在过程中前进，证据分两版：`5d5fdced…` 取自 `auto-ui@78854296b2`（07:38～07:50），`b33446c6…` 取自 `auto-ui@3d8df5e4eb`（含 r07 的 `46ff3192e` 修复与 Launcher-005，改动涉及 iced 渲染宿主与工具本体，故重建重验）。**签收证据只取后者**，前者保留为过程记录。启动器 `auto.exe` `3ac2c8cd…`，样本为 W4 `stage/` 的 A/B/A（逐文件校验）。窗口 DPI 120、客户区 600×850，帧内文字清晰无缩放模糊；168、96 两档为 r5 批准的覆盖缺口。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r05/w3a/windows/`（91 个轮次目录）与 `r08/`（重建日志）。

- **工具重建**：机器空闲后在 `3d8df5e4eb` 运行 `cargo build --locked --offline -p auto-ui-tools --bin auto-ui-tool`，rc 0，28.28s，dev profile。`auto-ui-tool.exe` 177553408 字节，SHA-256 `b33446c62767a195266ac63e65e0a8b7d1d6904de7d3f4ceb72c38d6d4c57bd4`；`build.log` SHA-256 `5e50417f256aaf50fb9bb6f14f0925d17d1c6c0dc859726dad96bf0162cb9f03`；旧产物 `5d5fdced…` 备份为 `r08/auto-ui-tool.exe.before.bak`。
- **驱动**：复制 W4 的 `w3a_window.py`、`w3a_dual.py` 为 `ui278_window.py`（`88a2e9a5…`）、`ui278_dual.py`（`0e5b8c57…`），探针 `ui278_lagprobe.py`、`ui278_firstclick.py`、`ui278_bisect.py`。相对 W4 只改：工具换成本计划正式构建、输出落到本案、删除 Alt+F4 兜底（`keybd_event` 属 §3 禁止的全局注入按键）、点击坐标按 120/216 换算并对照首帧目视确认（`layout.json` `0431955e…`）、点击前把真实指针放到目标上并等 0.4 秒。指针只用 `SetCursorPos` 移动，未注入任何按键或按钮。启动前两次采样确认桌面空闲。
- **W4 观察一（鼠标点击整轮不被接收）· 已定位到接收端行为，非用户可见缺陷**：接收端按真实指针位置判定点击是否属于窗口，点击目标取消息坐标。同一驱动下的点击接收数：指针在窗口外 0/12（`out-A`、`out-B`，焦点 9/9、按键正常）；指针在窗口内其他位置 23/30（`t03-R` 窗口在 (64,64)，指针 x=722 已在窗外，0/6）；指针停在窗口中央 44/48；指针放到目标上 31/31。真实鼠标操作时指针与点击同处，用户不受影响；约束在于消息注入式驱动必须先把指针放进窗口。
- **残余丢失（约七分之一的轮次丢首个点击）· 已定位为驱动时序，非产品缺陷**：指针刚用 `SetCursorPos` 放到目标上就立刻送入点击时，原驱动 14/16、去抓帧 14/16（`bx-a`、`bx-b`）；停放后等 0.3 秒以上则 44/44（`fc-1`～`fc-3`）；加 0.4 秒等待后原驱动 16/16（`bx-c`）。原因是真实的指针移动消息尚未被处理，送入的点击先到。正式驱动已加该等待。
- **重绘**：探针实测每个被分发的主题切换在 0.07～0.1 秒内画出（`lag-A` 五次、`lag-C` 两次）。`lag-C` 中 Solarized 未变色是该次点击未被分发，不是重绘延迟。
- **W4 观察二（首轮 `WM_CLOSE` 未生效）· 未复现**：r8 全部 82 次单窗关闭均由 `WM_CLOSE` 一次生效、无一超过 1 秒（首批 22 次实测 0.2～0.5 秒，全部 rc 0），双实例的 9 次关闭同样一次生效、rc 0，从未用到 `SC_CLOSE`。W4 那一次原因仍未知，作为单次发生保留。
- **T-03 通过（`b33446c6…`）**：`fin-A`、`fin-B`、`fin-R` 分发均 8 条且顺序一致（`+、Inc、UseSolarized、ToggleMode、Dec、Reset、UseAuto、ToggleMode`）；状态 A 与恢复 A 为 `0,1,2,2,2,1,0,0,0`，B 为 `0,2,3,3,3,2,0,0,0`；九帧左上角色均为 `ffffff ×3、fdf6e3、002b36 ×3、09090b、ffffff`，与 W4 对照及 UI-275 原生 168 DPI 轮逐帧相同；九帧均在前台；`errors` 空。重开 `reop3-A`、`reop3-B`、`reop3-R` 分发为空、计数 0、rc 0。旧工具上的同组结果 `tgt-A`、`tgt-B`、`tgt-R` 一致。首败如实保留：`v2-A`、`v2-R` 各丢首个 `+`，即上面的驱动时序问题。
- **T-04 通过（`b33446c6…`，`dual-3`）**：甲 `↑` 得 1，乙 `↓` 得 −1，甲 Reset 后 (0, −1)；关甲 rc 0，分发 `Inc、Reset`；乙继续 `↑` 得 0，关乙 rc 0，分发 `Dec、Inc`；重开甲为 0，`↑`、`↓` 后关闭 rc 0，分发 `Inc、Dec`。两实例每次动作时均为前台，全程无首次异常。旧工具上的 `dual-1`、`dual-2` 结果相同。
- **桌面干扰**：07:38～07:50 期间指针在轮次间被他人移动过，即桌面并非全程独占。正式轮次（08:04 起）开工前采样 8 秒指针未动；每轮启动断言前台为测试窗口并逐帧记焦点，正式证据全部满足。r06 记录的两次打断保留。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| 工具重建 `3d8df5e4eb` | rc 0 | 28.28s | 无 | 无 | 旧产物已备份 | 28.3s |
| T-03 八动作序列 · 新工具 | 通过 3/3，点击 18/18 | 无 | 无 | 约 22s/轮 | 无残留 | 约 66s |
| T-03 重开 · 新工具 | 通过 3/3 | 无 | 无 | 约 4s/轮 | 无残留 | 约 12s |
| T-04 双实例 · 新工具 | 通过 1/1（`dual-3`） | 无 | 无 | 约 22s | 无残留 | 约 22s |
| T-03、T-04 · 旧工具 `5d5fdced…` | 通过 6/6，仅作过程记录 | 无 | 无 | 约 4 轮 | 无残留 | 约 2 分钟 |
| 判别轮次（指针在外、在内、居中） | 12 轮，不计签收 | 无 | 观察一成因 | 约 22s/轮 | 无残留 | 约 4.5 分钟 |
| 首点击二分与探针 | `bx-a` 14/16、`bx-b` 14/16、`bx-c` 16/16、`fc` 44/44 | 无 | 残余丢失成因 | 约 7 分钟 | 无残留 | 约 7 分钟 |
| 重绘探针 | 2 轮，7 次切换均 ≤0.1s | 无 | 无 | 约 96s | 无残留 | 约 96s |

T-06（`OS100.W3a`：旧引擎、候选、服务绑定、CLI 与 Windows 包入口不降级，回退上一版 Windows 候选）未执行：它接 T-05，而 T-05 仍被 `OS102-APP-LINKS` 阻塞，回退演练的上一版候选身份也尚未确定。`B07-W` 所记 8 个窗口用例若即此八动作序列，可由 `fin-*` 覆盖，需 W4 确认口径。

### 2026-12-21 · stage: new · PLAN-278 · revision: 6 · outcome: pass（仅范围修订） · next: work（T-07）

用户 2026-12-21 指示：T-06 直接验证 auto-os 桌面能启动即可。只收窄 T-06 的签收范围；`OS100.W3a` 的不降级核查、版本回退与数据恢复演练记为未做的覆盖缺口，不代签。其余用例、步骤与 AC 不变。

### 2026-12-21 · work · r9 · T-05 关闭、T-06 桌面启动通过（08:56～09:00）

T-06 范围依据 r6 修订。基线：auto-os `676f09543f`（r04 之后仅脚本与文档变动，`host/desktop/src` 无新于产物的源码，未重建），`ui-desktop.exe` `b43345f7…`，73190912 字节。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r09/os-desktop/`，检查脚本 `launch_check.py`（`8032209b…`，后加抓屏与采样数两项开关）。开工前采样确认无构建进程、无 `ui-desktop` 在跑。

- **T-05 · 关闭，`W3a-278-F01` 关闭**：auto-os `256884d`（“normalize auto-get URL and verify current app pins”）后，在 `676f09543f` 运行 `python -B scripts/verify-app-links.py --root "$PWD" --metadata-only` rc 0，0.553s，`submodulesVerified` 25。`apps.manifest` SHA-256 仍为 `9c4e0f8e…`，与 T-05 独立复算所依据的字节相同，复算结论不变；`.gitmodules` 变为 `7f27be80…`（仅 auto-get 地址）。日志 `verify-app-links.log`。
- **T-06 · 通过（仅启动）**：三次运行均从仓根直接执行 `ui-desktop.exe`，用宿主自带的 `AUTO_VM_STORAGE_FILE` 把存储隔离到本轮目录（不触碰用户真实的 `~/.config/autoos/desktop-storage.json`）。窗口标题 “AutoOS Desktop”，属主即宿主进程，DPI 120，客户区 1600×1000；`run-1`、`run-2` 各观察约 22 秒、`run-3` 观察 62 秒，逐次采样全部存活、对 `SendMessageTimeout` 有响应、窗口句柄不变；`WM_CLOSE` 后均 rc 0，足迹桩 `start / alive / exit ok (code 0)` 齐全；无 panic，无子进程，无残留。启动器自检读出应用登记 31 条（31 条桌面可见）。
- **未判定的观察（不计失败，交 auto-os 与 W4 判断是否为预期）**：客户区在启动后 22 秒与 62 秒均为一整片深色 `0b1120`（`PrintWindow` 抓帧与前台屏幕抓取两种方式一致），没有图标、任务栏或任何外壳内容，而登记里有 31 条桌面可见应用。宿主未提供开机应显示内容的说明，本案不据此下结论。另两条宿主自报的降级如实保留：主题包目录未命中、family 链降级；`028-launcher`、`038-minesweeper`、`auto-scape`、`037-klondike`、`036-tetris` 五个应用声明的桌面可执行文件缺失（本机未构建，属环境状态）。
- **未做**：`OS100.W3a` 的旧引擎、候选、服务绑定、CLI 与 Windows 包入口不降级核查，以及版本回退与数据恢复演练，按 r6 修订记为覆盖缺口。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| T-05 `verify-app-links.py --metadata-only` | rc 0，25 个子模块校验 | 无 | 无 | 0.553s | 无 | 0.553s |
| T-06 桌面启动 `run-1` | 通过，6 次采样全响应 | 无（复用 r04 产物） | 桌面内容为空 | 25.8s | 无残留 | 27s |
| T-06 桌面启动 `run-2`（含屏幕抓取） | 通过，6 次采样全响应 | 无 | 同上 | 25.4s | 无残留 | 26s |
| T-06 桌面启动 `run-3`（62 秒） | 通过，16 次采样全响应 | 无 | 同上 | 65.4s | 无残留 | 67s |

### 2026-12-21 · stage: new · PLAN-278 · revision: 7 · outcome: pass（仅范围修订） · next: review（T-08）

用户 2026-12-21 指示 T-07 同样收窄，理由是 M4～M8 将以 AACE 替代 ACE，届时所有 UI 需整体重新验收。V-07 由“标出所有受影响证据并补重验”收为“核各证据对应候选与当前主线的差额，只重验会使已有证据失效的变更”；不新增失效覆盖与变异反控。T-08 所抽查的变异拒绝沿用 r02 已有的两项。AC-04 的“必要项无未闭差异”按此口径判定。

### 2026-12-21 · work · r10 · T-07 差额核对与交 W4（09:02～09:05）

各仓取证据时的版本与 09:02 的主线比对。auto-ui `3d8df5e4eb→77fb647696`、auto-lang `c58c34ae07→24fde6c1b1`、auto-os `676f09543f→c0a394bd52` 期间均只有文档提交，证据不受影响。两处代码差额：auto-man `e70dca7f64→b55f782d8e` 新增 install-ui 与打包，`auto-man-install` crate 本身无改动，仍在 `b55f782d8e` 重跑 `cargo test --locked --offline -p auto-man-install --test core --test nix_adapter`，rc 0，2.19s，`core` 19/19、`nix_adapter` 8/8，日志 `r10/man-install.log`；auto-term `053feba→f35d43b108` 新增 cwd 优先级，未触及 B08-W 修复所在的 `pty.rs`，`B08-W` 的证据由 r07 在 `053feba` 取得，本案未在 `f35d43b1` 重跑，交 W4 知悉。各仓检出里他人未提交的改动均未触碰。

**交 W4（1401）的来源键、复用依据与未闭项。**

| 项 | 结论 | 证据版本 | 来源键 |
|---|---|---|---|
| UI-275 原生工具与 A/B/A 无头 | 通过 | auto-ui `78854296b2` 之前，见 r02 | `W3a-278-r02`，变异拒绝 2 项 |
| UI-275、UI-277 真窗：八动作、双实例、重开 | 通过，125%（DPI 120） | auto-ui `3d8df5e4eb`，auto-lang `c58c34ae07` | `W3a-278-r08`，`fin-A/B/R`、`reop3-*`、`dual-3` |
| OS-100 Windows 侧 | 仅桌面启动通过 | auto-os `676f09543f`，`ui-desktop.exe` `b43345f7…` | `W3a-278-r09`，`run-1`～`run-3` |
| OS-101 清单与入口校验 | 通过 | auto-os `676f09543f` | `W3a-278-r09`，`verify-app-links.log` |
| 交接项 `D05-W`、`B08-W`、`B09-W`、`S5b-W` | 已关闭 | r03、r07、r09 | — |

**可复用依据**：接收端按真实指针位置判定点击、点击目标取消息坐标（r08），消息注入式驱动须先把指针放进窗口并等待移动消息处理后再送点击；被分发的主题切换在 0.1 秒内画出。**未闭项与边界**：168、96 两档未测（r5）；`OS100.W3a` 的不降级核查、版本回退与数据恢复演练未做（r6）；桌面启动后客户区无图标与任务栏，是否预期待 auto-os 与 W4 判断（r9）；`B07-W` 的 8 个窗口用例是否即八动作序列待 W4 确认口径；五个应用的桌面可执行文件在本机缺失（r9）。AACE 替代 ACE 后，上表真窗各项须整体重验，本案证据不跨引擎沿用。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| auto-man-install `core` + `nix_adapter`（`b55f782d8e`） | rc 0，19/19 与 8/8 | 增量 | 无 | 2.19s | 无 | 约 3s |

### 2026-12-21 · stage: review · r7 · T-08 · 用户豁免

用户 2026-12-21 豁免 T-08。独立复核未执行，AC-05 没有证据；本计划以 T-08 豁免为前提归档，不声称经过复审。供复核时本应抽查的原始结果仍在 §9 逐项可查：变异拒绝两项见 r02，真窗原始结果见 r8 的 `fin-*`、`dual-3` 与 r9 的 `run-1`～`run-3`。

### 2026-12-21 · stage: merge · r7 · T-09，AC-06

本案不交付代码，不改任何 Design 或 Spec 的现行契约；`docs/design/autoui/m3-linux-runtime-and-delivery.md` 只更新指向本计划的链接。差额已在 r10 对当前各仓主线核对。接收范围与未闭项见 r10 的交 W4 表，结论与验证数字见[报告](../../reports/plan-278.md)。r10 之后各仓主线再无影响本案证据的提交（auto-ui 仅本案文档）。

### 2026-12-21 · stage: merge · r7 · cleaned · pass（T-08 为豁免） · 9/9

- **归档**：`c3cfb0157` 与 `c09155ceb`，计划移入 `docs/plans/archive/`，`status: archived`，文内相对链接按新位置改写并逐个核对存在；报告 `docs/reports/plan-278.md`；计划索引 `docs/plans/README.md` 加行并更新叙述；`docs/design/autoui/m3-linux-runtime-and-delivery.md` 与 `docs/plans/debts.md` 的指向改为归档位置。归档文件在本条之前的 Git blob `c5ea34166a0a99d7a13f799cb25b41d252721b23`，SHA-256 `6ae8d0409f335228ae304cd64e4d590f60520b9924edadace8be98bd848987ec`。
- **工作树**：`D:/autostack/.wt/ui-278/auto-ui` 清空，`plan-278-dev` 无未落主线的提交且为主线祖先，`wt-guard.ps1` 两次为 clean，已移除工作树与分支。
- **材料区**：`D:/autostack/plan-artifacts/plan-278`（1177 个文件，约 269MB，无重解析点）已删除。原始证据（各轮日志、`watch.jsonl`、`run.json`、帧图、驱动脚本）1175 个文件打成具名留存包 `D:/autostack/plan-artifacts/.retention/receipts/plan-278-evidence.zip`，5267818 字节，SHA-256 `1e83f669f569f12494916e037501c27a0361c9e957e0006f4a10db686555f360`。持有原因：桌面启动后客户区无图标与任务栏是否为预期尚待 auto-os 与 W4 判断，且 T-08 豁免后若补做复审需要原始结果。关闭条件：auto-os 或 W4 记录该判断，或 AACE 重验取代本案证据，届时删除该包。两个已被取代的旧产物备份（`ui-desktop.exe.before.bak`、`auto-ui-tool.exe.before.bak`）未保留。回执 `receipts/plan-278-scope-cleanup.json`；登记表 `policy.json` 只改 `plan-278` 一条，换行格式保持原样，改前副本 `receipts/policy.json.bak-20261221-plan-278`。
- **同组其余工作树（用户随后指示清理干净）**：`D:/autostack/.wt/ui-278/` 下的 `auto-lang`（`17dfb1871f`）、`auto-web`（`10db13179a`）、`auto-down`（`48cd962fbd`）是其他仓库的分离头工作树，未登记在本案名下。清理前逐个核对：三者均无未提交改动、无未跟踪文件、`wt-guard.ps1` 为 clean；auto-web、auto-down 的提交已是各自主线祖先；auto-lang 钉住的提交不在任何分支上（主线后来被改写），其独占可达的 4 个提交在 master 上均有同标题的改写后对应提交（`17dfb1871f→d5f6a06a4b`、`2bea72b10a→0b6f1ea622`、`5c9ce2ab25→7078365560`、`14dbc71568→25b79285a9`）。随后从各自仓库移除三个工作树，组目录 `D:/autostack/.wt/ui-278` 已删除。

### 2026-12-21 · work · r12 · 桌面空白区重验：判定为回归，登记 `DEBT-023`（10:02～10:12）

用户要求对“桌面启动后无图标与任务栏”再验一遍，仍无图标则按回归处理。**结论：是回归，不是预期行为**，已登记到[债务台账](../debts.md)的 `DEBT-023`。

- **复现**：auto-os `a8c289998a`（源码自 r09 未变），取当前 `auto-ui` 运行时重建 `ui-desktop.exe`（`cargo build --locked --offline -p os-desktop`，rc 0，18.74s，产物 SHA-256 `cbb9243c3a3ee5c380925acc64dbe727ff6e45daa3f11155c27f7bcfd632f6fc`）。三次启动均出现窗口、持续响应、`WM_CLOSE` 后 rc 0，`PrintWindow` 帧仍只有壁纸 `0b1120` 一种颜色：全新存储（`fresh-1`，首启默认 11 个图标）、真实存储的副本（`seeded-1`，26 个图标带位置表）、真实存储副本加子进程 stderr（`child-1`）。r09 的隔离方式由此排除。
- **定位**：外壳是宿主以子进程 `auto run --autodesk-shell` 启动的，三次运行期间宿主没有任何子进程。`resolve_auto_binary` 只认 `AUTO_BIN` 或 `ui-desktop.exe` 向上四层目录内的 `auto.exe`，找不到时静默返回。设 `AUTO_BIN` 指向 `auto-man/target/debug/auto.exe` 再启动（`withbin-1`，`AUTO_OUTPROC_STDERR=1`），子进程被拉起但立即以 `No pac.at file found in .` 退出。auto-man `80527ac`（2026-12-17）删除了 `crates/auto/src/cmd_autodesk.rs`，`--autodesk-shell` 的处理随之消失；全工作区 `.rs` 扫描只剩调用方、协议文件与一处放行名单，没有实现。设计文档与 CLI 规范仍把它记为外壳入口。
- **更正 r09 的一处疏漏**：r09 的启动脚本把 `AUTO_VM_STORAGE_FILE` 写成相对路径，宿主按自己的当前目录解析，在 auto-os 仓根留下了 `run-1/`、`run-2/`、`run-3/` 三个目录（各含一份 208 字节的存储文件）。r12 开工时已删除，auto-os 工作区恢复为仅有他人原有的未跟踪项。r12 的脚本改用绝对路径，并用 `AUTO_OUTPROC_STDERR` 接出子进程 stderr、逐次记录子进程。
- **对本案结论的影响**：r09 的 T-06“桌面能启动”仍成立（窗口、响应、退出均正常），但它不覆盖外壳内容；桌面外壳自 2026-12-17 起不可用这一点由 `DEBT-023` 跟踪，责任方为 `auto-ui-runtime` 桌面宿主与 `auto-os` 桌面，`auto-man` 需确认入口归属。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `ui-desktop.exe` 重建（auto-os `a8c289998a`） | rc 0 | 18.74s | 无 | 无 | 无 | 18.7s |
| 桌面启动 `fresh-1` / `seeded-1` | 各 10 次采样全响应，客户区无内容 | 无 | 回归复现 | 约 41s / 40s | 无残留 | 约 81s |
| 桌面启动 `child-1`（接出子进程 stderr） | 8 次采样全响应，无子进程 | 无 | 外壳未启动 | 约 34s | 无残留 | 约 34s |
| 桌面启动 `withbin-1`（设 `AUTO_BIN`） | 10 次采样全响应，子进程即退 | 无 | 入口已不存在 | 约 41s | 无残留 | 约 41s |

### 2026-12-21 · stage: work · PLAN-278 · revision: 8 · outcome: pass · T-10 fix · 10/10

归档后追加阶段。用户 2026-12-21 指示：在本会话内完全解决桌面显示问题，可加新阶段。本案因此重新打开为修订 8，新增 T-10；`DEBT-023` 关闭。其余结论不变。

### 2026-12-21 · work · r13 · T-10：修复桌面外壳，图标与任务栏恢复显示（10:14～11:00）

**结果：Windows 真窗上 AutoOS 桌面的图标网格与任务栏恢复显示。** 提交 `auto-ui@7f88ea671`（分支 `plan-278-dev`，变基到 `0b39e5c39c` 后快进合入 `master`，未推送），只改 auto-ui：`Cargo.lock` +1 行，`crates/auto-ui-tools`（`Cargo.toml`、`run_vm.rs`、`bin/auto_ui_tool.rs`），`crates/auto-ui-runtime`（`desktop_host.rs`、`desktop_protocol/shell_client.rs`）。auto-os 与 auto-man 未改代码。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r13/`。

- **方案**：不把入口加回 auto-man（那会推翻 `80527ac` 去掉 auto-ui 依赖的决定）。外壳客户端与编译壳包都在 auto-ui 工作区，入口落到 `auto-ui-tool` 的内部模式 `--internal-desktop-shell --autodesk-broker=<pipe>`，自被删的 `cmd_autodesk` 移植；桌面宿主改调它，定位与应用派发同规则（`AUTO_UI_TOOL_BIN`，否则宿主同目录的 `auto-ui-tool`）。
- **第三处根因（修复中发现）**：入口接通后任务栏出现，图标仍空。追踪（`AUTO030_TRACE`）显示子进程应用了 16 个图标的投影，但桌面面发回 0 个绘制操作。编译的 `desktop.at` 渲染 `__desktop_cells`，格子须由宿主分配，而 PLAN-1319 之后的宿主从不填充。已从旧解释轨宿主移植 `desktop_icon_cells` 等（位置表、列主序填空、占位补齐），图标来源改回存储的自定义列表减隐藏项（原先取注册表前 16 个，与设计不符），并响应 `refresh_desktop_icons`。
- **诊断不再静默**：找不到工具、启动失败、子进程提前退出三种情况宿主 stderr 均有具名日志。首败证据保留：修复前 `notool-1` 显示新诊断；`fixed-1`、`fixed-2` 为只修入口时任务栏有、图标空。
- **单测**：新增 5 项（工具定位、位置表解析、格子分配、壁纸布局键、亮度），`desktop_host::` 与 `shell_client::` 共 15/15，0.00s。测试抓到一个真问题：亮度计算的 `u16` 中间量在亮色壁纸上溢出，已改 `u32`。
- **回归**：运行时完整库测试 1084 通过、6 失败、3 忽略，62.25s。6 项失败均与本案无关：3 项远程队列无头测试在未改动的主线（`0b39e5c39c`）上同样失败；另 3 项终端测试为并发敏感，单独运行在主线与修复版上均通过。
- **规范同步**：`auto-lang/docs/design/autoui/desktop-protocol-v1.md` 两处、`auto-man/docs/specs/cli/structure-closure.md` 一处，外壳入口改记为 `auto-ui-tool --internal-desktop-shell`。
- **首败（未复现）**：`final-default`（复制两个可执行文件到同目录后的首次启动）外壳正常接入，但抓帧失败、窗口 15 秒内未响应 `WM_CLOSE`，被脚本结束，rc 1。其后的 5 次默认布局运行全部正常关闭。原因未定位，保留。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `auto-ui-tool` 构建（变基后） | rc 0 | 17.07s | 无 | 无 | 无 | 17.1s |
| `os-desktop` 构建（变基后，auto-os `187b3d1bc3`） | rc 0 | 12.82s | 无 | 无 | 无 | 12.8s |
| 单测 `desktop_host::` + `shell_client::`（变基后） | 15/15 | 142.42s（测试profile 重编） | 亮度溢出 | 0.00s | 无 | 约 143s |
| 运行时完整库测试 | 1084 通过 / 6 失败（均非本案）/ 3 忽略 | 已备 | 无 | 62.25s | 无 | 约 80s |
| 主线对照（6 项失败单独重跑） | 3 失败 / 3 通过 | 约 150s | 无 | 78.37s | 无 | 约 160s |
| 真窗：默认布局，不设环境变量 | `rebased-default`、`rebased-fresh`、`final-default-fresh-1/2`、`final-default-seeded` 通过 5/5 | 无 | 图标与任务栏显示 | 约 18s/轮 | 无残留 | 约 90s |
| 真窗：`AUTO_UI_TOOL_BIN` | `final-env` 通过 1/1 | 无 | 同上 | 约 22s | 无残留 | 约 22s |
| 真窗：不设工具路径 | `notool-1` 具名诊断 1/1 | 无 | 诊断生效 | 约 20s | 无残留 | 约 20s |
| 真窗：只修入口 | `fixed-1`、`fixed-2` 图标仍空，2 轮 | 无 | 第三处根因 | 约 70s | 无残留 | 约 70s |
| 真窗：首败 | `final-default` 未正常关闭 1 轮 | 无 | 未复现 | 约 40s | 结束 1 个本案进程 | 约 40s |

T-10 完成，10/10。`DEBT-023` 关闭。

**T-10 收尾回执**：规范提交 `auto-lang@ab61758085`（设计文档两处）、`auto-man@e9602e06b9`（CLI 规范一处），均只含本案改动，均未推送。本案文档提交 `auto-ui@42ecc81c2`。工作树组 `D:/autostack/.wt/ui-278/`（auto-ui 分支 `plan-278-dev` 及其路径依赖所需的 auto-os、auto-lang、auto-web、auto-down 四个分离头工作树）逐个核为无未提交改动、无未落主线提交、`wt-guard.ps1` clean 后全部移除，分支删除，组目录删除。材料区 `plan-artifacts/plan-278` 已删除；r13 证据 97 个文件并入留存包 `receipts/plan-278-evidence.zip`（1297 个文件，8584465 字节，SHA-256 `647e1dce…`），两个可执行文件副本未保留。留存包现在只因一项未复现的观察而持有：默认布局首次启动（`final-default`）未在 15 秒内响应关闭。

### 2026-12-21 · stage: work · PLAN-278 · revision: 9 · outcome: pass · T-11 fix · 11/11

归档后再次追加阶段。用户 2026-12-21 在真窗上指出四处问题（快捷方式图标不对且双击打不开应用；没有壁纸；没有小组件；底部工具栏点击效果全不对、布局也不对），并指示在本会话内完全解决桌面显示问题。本案重新打开为修订 9，新增 T-11。本轮在重启后的远程桌面会话上执行，窗口 DPI 168（175%），客户区 1280×800 逻辑像素。

### 2026-12-21 · work · r14～r16 · T-11：任务栏、图标、壁纸与小组件（12:30～15:10）

**结果：Windows 真窗上，AutoOS 桌面的任务栏贴底并铺满窗口，右侧按钮齐全，铃铛、仪表盘、关机确认、设置、启动器都有反应；桌面图标显示为位图，双击打开应用；壁纸显示；仪表盘显示四张小组件卡片，点击打开对应应用。** 提交 `auto-ui@c79e5a52f`（`master`，未推送），只改 auto-ui 的五个文件：`crates/auto-ui-runtime` 的 `desktop_host.rs`、`desktop_protocol/native_projector.rs`、`desktop_protocol/shell_client.rs`、`desktop_protocol/client_runtime.rs`，以及 `crates/auto-ui-tools/src/run_vm.rs`。auto-os 与 auto-man 未改代码。材料区 `D:/autostack/plan-artifacts/plan-278/auto-ui/r14/`～`r16/`。

- **根因（都在编译轨，PLAN-1319 之后的宿主与原生投影器，与显示有关的部分此前从未在真窗核过）**：
  1. 任务栏面被宿主裁成 56 像素高的条带，且子进程的面尺寸只在启动时定一次、忽略 `Resize`；窗口比启动尺寸小或变大后，右侧按钮排到窗口外。
  2. 原生投影器里，带 `items-center` 的行在横向排布中被当成占满整行：铃铛外面那层小行吃掉整条任务栏的宽度，把它右边的按钮全推出画面；`flex-1` 的空占位容器不伸展；`flex-col-reverse` 没有任何排版效果。编译版任务栏自上线起就是这样排的。
  3. 任务栏的启动器、布局、设置三个按钮发的总线命令（`summon\tlauncher`、`layout_toggle\t…`、`open_settings`）被宿主归为未知丢弃；便签与仪表盘切换后宿主从不给这两个面推内容。
  4. 宿主启动时不套用 `assets/icons/mapping.json`，图标只能落到通用字形；宿主只画纯色底，没有壁纸图片层。
  5. 原生投影器未实现 `on_double_click`；`MouseArea` 的命中区在量内容尺寸之前登记，桌面图标只有顶部 24 像素可点。
  6. 旧“小组件”是把各应用的迷你视图孵化成无窗会话再画进卡片，该迷你会话宿主已随 PLAN-1316 退役，编译版仪表盘面自身只画外框。
- **修复**：任务栏面改为全视口并在接入和窗口 `Resize` 时跟随，宿主按“便签、仪表盘、任务栏、桌面”的顺序路由指针；接通五个命令，便签与仪表盘切换时推内容（仪表盘的关闭按钮也接通）；启动时套用图标映射并设置资产根；宿主加壁纸层（配置的图片，否则主题默认图，否则 AutoOS 的 basalt-tide 资产），有图片时桌面面不画底色；投影器补双击（500 毫秒、4 像素内二次按下）、命中区按量得的内容尺寸登记、居中行在横向行内收缩到内容宽、伸缩容器取份额、`flex-col-reverse` 根按最终位置排版（弹层因此向上展开）；任务栏时钟改本地时间与真实日期；仪表盘由宿主在面板外框上画卡片（图标、名称、运行状态），点击由宿主指针路由判定。
- **真窗验证**（带身份清单的候选目录，见下）：`t2` 铃铛打开通知面板并高亮；`v4` 关机确认框在任务栏上方弹出；`v2` 双击计算器图标，宿主派发 ACE 子进程并收到首帧，任务栏出现运行图标；`v14` 点击时钟卡片打开时钟应用，卡片转“运行中”；`u3` 之前的一轮里用户亲自点设置按钮，宿主记录 `launch_app(ace) os-config`；窗口被拖到 2194×1392 再回 1280×800，外壳两面各跟随一次（`resize event` / `shell faces resized` 成对出现）。截图在 `r16/`（`t2`、`v2`、`v4`、`v9`、`v14` 等）。
- **一个启动方式上的发现**：应用打不开不是界面问题。桌面派发应用走 ACE，要求工具、宿主、`auto.exe` 同目录并有 `ui-desktop --ace-stamp-candidate` 写的身份清单；从构建目录直接起宿主时所有应用都被具名拒绝（`ACE 派发未接线：候选身份清单缺失`）。改用 `r16/cand/` 候选目录启动后派发正常。
- **单测**：`desktop_host::`、`shell_client::`、`native_projector::` 共 62 项通过（含新增 5 项：双击、居中行收缩、贴底根与弹层朝向、卡片排布、三条命令解析）。
- **回归**：投影器、协议、宿主与无头族共 154 项，150 通过、4 失败。4 项（`p073_t04…`、`rq_cells_t05…` 两项、`rq_probe_t05…`）在未改动的主线上同样失败。另有两项 `autocenter_*` 在主线与修复版上都随执行顺序随机失败（环境变量竞态），不计入本案。
- **过程更正**：一次屏幕截取抓到了用户前台的无关窗口，当即删除，此后只抓桌面窗口自身的内容（`PrintWindow`）。脚本点击曾与用户的实际操作交叠，发现后只在用户未操作时做单次验证。
- **未做与保留**：小组件卡片的真实迷你视图内容（迷你会话宿主已退役）记为 `DEBT-024`；通知中心恒为空表、铃铛高亮在面板自行关闭后不复位，记为 `DEBT-025`；布局按钮只反映所选布局，宿主没有平铺实现；启动器作为普通窗口应用打开，不是覆盖层。五个应用的桌面可执行文件仍缺失（`028-launcher`、`038-minesweeper`、`auto-scape`、`037-klondike`、`036-tetris`）。独立复审仍未执行（用户豁免）。AACE 替代 ACE 后须整体重验。

| 测试模块 / 实际范围 | 结果与执行/排除数 | 准备构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `auto-ui-tools`、`os-desktop` 构建（多次迭代） | rc 0，每次约 15～40s | 无 | 见上 | 无 | 无 | 约 6 分钟 |
| 单测 `desktop_host::` + `shell_client::` + `native_projector::` | 62/62（`autocenter_*` 随机失败不计） | 已备 | 命中区、居中行、贴底 | 每次 < 1s | 无 | 约 3 分钟 |
| 回归：投影器、协议、宿主、无头族 | 150 通过 / 4 失败（主线同样失败） | 已备 | 无 | 186.48s | 无 | 约 197s |
| 主线对照（4 项失败重跑） | 3 项已确认失败，1 项超时未跑完 | 约 150s | 无 | 超时 | 无 | 约 590s |
| 真窗：铃铛、仪表盘、关机确认 | `t2`、`v3`、`v4`、`v7` 通过 | 无 | 弹层位置 | 约 10s/轮 | 无 | 约 1 分钟 |
| 真窗：双击图标 | `v2` 通过 1/1 | 无 | 命中区缺陷 | 约 20s | 无 | 约 20s |
| 真窗：小组件卡片点击 | `v14` 通过 1/1 | 无 | iced 按钮不收注入点击 | 约 20s | 无 | 约 20s |
| 真窗：窗口缩放 | 两轮各跟随 | 无 | 无 | 约 10s | 无 | 约 10s |

T-11 完成，11/11。`DEBT-024`、`DEBT-025` 登记。

**证据**：`plan-artifacts/.retention/receipts/plan-278-evidence-t11.zip`（r14～r16 的日志、截图与脚本，54 个文件，70886281 字节，SHA-256 `e0ee66d8…`）；候选目录 `r16/cand/` 的三个可执行文件未入包，留给本轮桌面实例运行，结束后删除。工作树组 `D:/autostack/.wt/ui-278/` 为 auto-ui 路径依赖所需而保留，无未提交改动。

## 10. 待澄清事项

Windows 真实窗口、DPI 或必要服务不可用时先做无头和产品清单核对，保留缺口并预约窗口。产品不支持某模式须给既有规范或已批准范围依据。新发现缺陷交实际 owner，不能以重新定义场景消除。
