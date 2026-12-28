# auto-ui 计划管理

## 联合 M8.5 · Station C-10 桌面双轨与 IDE 对齐

[UI-298 · M8.5 Windows 桌面双轨相机与 IDE 诊断对齐](archive/298-m85-windows-desktop-dual-track-and-ide-diagnostics.md) · **archived · 7/7**（实现 `fb2de6eb6` / `4dc5bf427`，`SD-298-01..03`）（承接 `auto-lang/PLAN-1526` Station C `C-10` 阻断；与 `PLAN-1531` 并行独立）。

## 显示文字选择与复制

[UI-293 · 普通显示文字默认可选](archive/293-default-display-text-selection.md) · **已归档 9/9**（实现 `f23e505f`、Windows 增量签收 `2f2d440fa`，[规范](../specs/ui/text-selection.md)，[复审](../reviews/plan-293.md)，[报告](../reports/plan-293.md)） · [设计](../design/autoui/display-text-selection-design.md) · [路线](../design/autoui/display-text-selection-roadmap.md#default)。承接 AutoOS ACS-20A，已完成 Spark Linux ARM64 与 Windows AMD64 签收；Aunix 纯 Wayland 与 `config_editor.at#L196` 人工拖选目视核验待对应宿主签收。

[UI-297 · 跨块选区与交互控件取字模式](archive/297-cross-block-and-pickup-text-selection.md) · **已归档 8/8**（实现 `8659b40cb`，[规范](../specs/ui/text-selection.md)，[复审](../reviews/plan-297.md)，[报告](../reports/plan-297.md)） · [设计](../design/autoui/cross-block-and-pickup-selection-design.md) · [路线](../design/autoui/display-text-selection-roadmap.md#extended)。承接 AutoOS ACS-20B，已完成 Windows AMD64 全量验证与独立终审（`final pass`）；Spark Linux ARM64 与 Aunix 纯 Wayland 待对应宿主签收。

<a id="m6-ui"></a>

## 联合 M6 · B6（3/3 已归档）

2026-12-26 · [UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m6-ui) · [语言仓依赖与顺序](../../../auto-lang/docs/design/strategy/v06-m6-delivery-roadmap.md#services)。Spark Linux ARM64，UI-294、UI-295 与 UI-296 已 3/3 独立复审归档并合入 UI `master`，移交语言仓 SVC-14 与 C2/C3 联合复验。

| 计划 | 前置交付 | 实际验收 |
|---|---|---|
| [UI-294 · LSP 长驻诊断](archive/294-m6-aace-lsp-session.md)（archived · 6/6） | UI-289/292、语言仓 1470/1475（`auto-lang@1675ec11f6`） | 已交付（实现 `b3eedafd`/`086609e8`，[复审](../reviews/plan-294.md)，[报告](../reports/plan-294.md)，SD-01）：`m6_aace_lsp_session` 8/8（`<=8.43s`）、`M4PC/1` 10/10+7/7 与默认 RACE 全绿，30 轮零残留与进程树回收实证，交语言仓 SVC-14/C2/C3 |
| [UI-295 · AGE 已发布 ABC](archive/295-m6-aace-age-session.md)（archived · 6/6） | UI-290、语言仓 1475/1478/1476（`auto-lang@1675ec11f6`） | 已交付（实现 `f72ba22f`，[复审](../reviews/plan-295.md)，[报告](../reports/plan-295.md)，SD-01）：`m6_aace_age_session` 8/8（`<=6.40s`）、`M4CE/1` 10/10 与全包 79/79 全绿，双实例隔离/零子进程派发/原子换代与零残留实证，交语言仓 SVC-14/C2/C3 |
| [UI-296 · 组件跨代生成](archive/296-m6-aace-component-session.md)（archived · 6/6） | UI-291、语言仓 1475/1478（`auto-lang@692c796e74`） | 已交付（实现 `5abf779e`/`12ed7d32`，[复审](../reviews/plan-296.md)，[报告](../reports/plan-296.md)，SD-01）：`m6_aace_component_session` 8/8（`<=8.68s`）、UI-291 10/10、`auto-ui-compiler` 1231/1231 与默认生成逐字节不变全绿，交语言仓 SVC-14/C2/C3 |

<a id="m5-ui"></a>

## 联合 M5 · 第三批

2026-12-25 · [UI-292 · LSP 组件事件诊断常驻回归](archive/292-m5-aace-lsp-component-diagnostics.md) · **P1 · 已归档 6/6**（实现 `a7d27487`，[复审](../reviews/plan-292.md)，[报告](../reports/plan-292.md)）。[设计与顺序](../design/autoui/m3-linux-runtime-and-delivery.md#m5-lsp) · [三仓排期](../../../auto-lang/docs/design/strategy/v06-m5-delivery-roadmap.md#third)。

已完成真实 `auto-lsp`（`M4PC/1`）组件事件诊断 7/7 常驻回归及 `m4_aace_diagnostics` 10/10 保持验证，以主线 `auto-lang@7f98e9c2a6` 两度独立复建前端包身份与 C4 逐字节一致，无 SD 项与默认 RACE 零改动。已合回 UI `master`，[1462](../../../auto-lang/docs/reports/plan-1462.md) 已在语言仓补完对照与三类宿主样例。UI 实际采用见 [B6](#m6-ui)。

<a id="m4-ui"></a>

## 联合 M4 · AACE 接入

2026-12-24 · Spark 在 `auto-ui/master` 取号。见 [UI 路线 §9](../design/autoui/m3-linux-runtime-and-delivery.md#joint-m4-m13-ui) 与 [语言仓交接条件](../../../auto-lang/docs/design/strategy/v06-m4-delivery-roadmap.md#closure)。M4～M8 只在 Spark Linux ARM64 验收。

| 计划 | 立案状态 | 开工条件与顺序 |
|---|---|---|
| [UI-289 · LSP 工程诊断](archive/289-m4-aace-lsp-project-diagnostics.md) | archived · 6/6 | 已交付（实现 `b59daa2b`，复审 `docs/reviews/plan-289.md`）：显式 AACE 工程诊断接入真实 `auto-lsp` 进程，Spark Linux ARM64 适用；见[交付报告](../reports/plan-289.md) |
| [UI-290 · AGE 会话受检事件](archive/290-m4-aace-age-checked-events.md) | archived · 6/6 | 已交付（实现 `9e8b5db7`，复审 `docs/reviews/plan-290.md`）：`AgeSession` 显式接入 1450 受检事件，带参发送入队前检查、候选更新与重开绑定正文代，Spark Linux ARM64 适用；见[交付报告](../reports/plan-290.md) |
| [UI-291 · 组件编译受检实参](archive/291-m4-aace-component-event-arguments.md) | archived · 6/6 | 已交付（实现 `e5e897d2`、修复 `5edaca1e`，复审 `docs/reviews/plan-291.md`）：`RustGenerator` 显式启用后按作者区间取 1450 受检实参发射，生成组件真实编译运行；默认路径不变；见[交付报告](../reports/plan-291.md) |

**当前 3/3 已归档。** UI-290 已交付真实会话采用（`auto-ui/master@9e8b5db7`，AACE 工具取自 `auto-lang@80670887db`，Parser `c72274ca`）。UI-291 已交付组件发射采用（`auto-ui/master`，实现 `e5e897d2`），AACE 工具取自 `auto-lang@80670887db`，UI 构建依赖 `auto-lang@86254dedd7`。[1454 C4](../../../auto-lang/docs/reports/plan-1454.md) 已用 `5edaca1e` 同版复验三案，包含 UI-289 事件诊断。Windows 与 Aunix 迁移验证归 M8.5。

## 并行 M3.5（Spark 原生开发）

[UI-263 · X11 开发与 Wayland 发行配置](archive/263-m35-spark-x11-and-wayland-profiles.md) · [设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-ui) · [联合排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2a)。已归档，Spark X11 与 Aunix Wayland 分别实测，UI-261 的独立路由问题单列。B06 的原 Aunix 验收不变。

### M3 和 M3.5 的 UI 交付与后续验收

2026-12-21 · UI-283～286 已归档，语言仓 1413 回到 Spark 复核。原样编译与实机窗口分开验收。[S5b](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s5b) 接收产品侧结果。

| 顺序 | 计划 | 可核验的交付 |
|---|---|---|
| 首批并行 | [UI-283 · 控件与键盘](archive/283-m35-spark-a2r-controls-and-keyboard.md) | 已归档（`3fdf7323`），Explorer/Config PLAN-027 清零，Launcher 链接通过，见[交付报告](../reports/plan-283.md) |
| 首批并行 | [语言仓 1413 · 文件、环境与类型](../../../auto-lang/docs/plans/1413-m35-spark-a2r-app-backend-stdlib.md) | 已合入，r2 执行中 3/6。Spark 补本机运行、失败归因和复审，Win 由 1399/1400 单独验收 |
| 接 UI-283 | [UI-284 · Store、实例和值](archive/284-m35-spark-a2r-store-and-value-binding.md) | 已归档（`4b057efb`），Config 325→201（E0609/E0599/E0618/E0605 清零）、Explorer 161→155、Launcher 链接通过，见[交付报告](../reports/plan-284.md) |
| 最终联合验证 | [UI-285 · API 等待与双应用构建](archive/285-m35-spark-a2r-api-and-app-builds.md) | 已归档（`8d42e2d4`），Explorer/Config 原样离线检查与 ARM64 ELF64 链接均为 0 错误（`auto == rust-ui`），Launcher 保持 0 错误，见[交付报告](../reports/plan-285.md) |
| Wave 4 | [UI-286 · 图形、缩放与媒体设备](archive/286-m3-graphics-media-devices.md) | 已归档（`5b22f275`）；Spark 补验已收口真实 `libmpv` 解码（11/11 + 15/15）、嵌套 Weston 纯 Wayland 两档缩放、2× 中文字形物理栅格化、`mpv-native` 单特性编译与 `wgpu` 适配器观测，仅余 Windows / Aunix V-04 与宿主合成指针命中，见[交付报告](../reports/plan-286.md#7-spark-补验与缺陷收口2026-12-20) |
| Spark A2R 收口 | [UI-287 · Notes 与 Explorer A2R 发射器缺口修复](archive/287-m35-spark-a2r-emitter-notes-explorer.md) | 已归档（`27feab57`）；清零 `OS110-RUST-UI-CODEGEN`（Notes 5→0、Explorer 基线 4→0）与 `OS108-EXPLORER-A2R-EMITTER-GAPS`（Explorer `origin/main` 35+65→0），`notes`/`explorer-origin` 完成 ARM64 ELF64 离线构建，`config`/`launcher`/`term` 0 错误，见[交付报告](../reports/plan-287.md) |
| Spark A2R PLAN-015 | [UI-288 · PLAN-015 A2R 发射器缺口修复](archive/288-m35-spark-a2r-plan015-emitter-gaps.md) | 已归档（`72a6bcac`）；修复同步后 `auto-explorer@02d8886` 的 4 类 PLAN-015 `rust-ui` 发射缺口（大对象 `Map`、数组局部解包与联合保护、空数组定型、只读 `.iter()`），完成 ARM64 ELF64 离线构建，`notes`/`config`/`launcher`/`term@80aabc1` 全 0 错误，见[交付报告](../reports/plan-288.md) |

[UI-286 · B09](archive/286-m3-graphics-media-devices.md) 已归档。[UI-261 · B06](261-m3-desktop-input-and-file-services.md) 在 Aunix/x86-64 验输入、缩放及真实指针命中，[OS-102 · W3b](../../../auto-os/docs/plans/102-m35-aunix-wayland-acceptance.md) 核设备、Wayland 实窗与回退。[UI-278 · W3a](archive/278-m35-windows-ui-desktop-acceptance.md) 接 Windows 的 6 个媒体用例、4 个 Term FFI 用例与公开入口，已归档（交接项 `B09-W`、`B08-W` 已关闭，独立复审经用户豁免；追加 T-10 修复桌面外壳，图标与任务栏恢复显示）。详见[分平台交接表](../../../auto-lang/docs/design/strategy/v06-m3-m35-execution.md#handoff)。

### D 路线 · 普通 UI 默认在 Spark 开发

[UI-167 · Rust 组件程序化滚动](167-rust-component-programmatic-scroll.md) r2 由 Spark 主办，Windows 核 AutoPub G-01，Aunix 在共享宿主受影响时验 Wayland。与 UI-275 分开取证，真窗错峰。

[UI-275 · D5](archive/275-m35-spark-first-ui-components.md) · [UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#spark-first-ui) · [D0～D7 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#d-route) · [跨机指南](../../../auto-lang/docs/guides/m35-spark-execution.md#d-work)。已归档，见[交付报告](../reports/plan-275.md)。[Counter 操作与回签](../guides/counter-iteration.md)已在 Spark 验过独立窗 A/B/A 与变体 RQ。Windows 原生 175% 与 96 DPI 兼容模式、Aunix Wayland 独立窗均已通过，原生 100% 显示器由 W3 补验。UI-274 已由独立 AGE 实施树占用。

### Spark 交叉构建 x86-64 Aunix 候选

[设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-cross) · [23 案按机器分派](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#dispatch) · [X0～X4 排期](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#cross) · [构建指南](../../../auto-lang/docs/guides/m35-spark-execution.md#cross) · [Spark 自主验证 C](../../../auto-lang/docs/guides/m35-spark-execution.md#dev-tunnel) · [正式三机交付](../../../auto-lang/docs/guides/m35-spark-execution.md#transfer)。UI-263 与 X1、X2 已归档。语言仓 [X0 · 1389](../../../auto-lang/docs/plans/1389-m35-spark-aunix-transfer.md) 负责 Aunix 拉取和 Windows 备用中转。

| 计划 | 实施范围 | 开始与交接 |
|---|---|---|
| [UI-264 · X2](archive/264-m35-aunix-sdk-sysroot.md) | Aunix SDK 版本化和目标库验证 | 与 [Lang-1386 · X1](../../../auto-lang/docs/plans/archive/1386-m35-spark-cross-toolchain.md) 已完成链接与装载验证，均已归档 |
| [UI-265 · X3](archive/265-m35-spark-counter-cross-package.md) | Spark 生成 Counter 真包并在 Aunix 验收 | 已归档，交叉制备复用 X1、X2 和受检发射器 |
| [UI-266 · X4](266-m35-spark-batch-cross-delivery.md) | AutoUI、AutoMan、ui980 和应用批量制备 | 先核依赖，工具接 X1/X2，整批接 X3 和真实 Notes |

### 第二批 · Spark 原生应用开发

[分派与顺序](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#batch2) · [UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-native)。两案均在 Spark 实施。Windows 核原平台，Aunix 核原 x86-64 发行入口。

| 计划 | 实施范围 | 接手顺序 |
|---|---|---|
| [UI-272 · S2b](archive/272-m35-spark-av-window-and-rqhost.md) | 受检 AV 独立窗与独立 RQHost | 已归档，独立窗口与 RQHost 已实测，交 UI-271 复用 |
| [UI-271 · S2c](archive/271-m35-spark-a2r-native-package.md) | ARM64 A2R 整包与开发启动 | 已归档，独立窗口与 RQ 实测通过，交 UI-275 和 S2d 复用 |
| [UI-277 · S2d](archive/277-m35-spark-counter-four-modes.md) | [Counter 四格与恢复](../guides/spark-counter-matrix.md) | 已归档，Spark X11 12 项主观察、4 组双开、2 组失联重开通过。[报告与验收边界](../reports/plan-277.md) |
| [UI-278 · W3a](archive/278-m35-windows-ui-desktop-acceptance.md) | [Windows 原生界面、桌面与安装验收](../reports/plan-278.md) | 已归档，独立复审经用户豁免。125% 真窗八动作 3/3、双实例与重开通过，入口校验通过；追加 T-10 修复桌面无图标无任务栏（`DEBT-023` 已关闭，`7f88ea671`）；追加 T-11 修复任务栏排版与点击、图标、壁纸、双击与小组件卡片（`c79e5a52f`，175% 真窗；`DEBT-024`、`DEBT-025` 开放）；100% 未测。[报告与验收边界](../reports/plan-278.md) |

## 联合 M3（Linux 平台与运行入口）

[W2 Linux 运行与交付设计](../design/autoui/m3-linux-runtime-and-delivery.md) · [联合排期](../../../auto-lang/docs/design/strategy/v06-m3-wave2.md) · [B05 包消费和公开路由](../../../auto-os/docs/plans/archive/099-m3-linux-launch-and-package-consumption.md)

| 计划 | 交付范围 | 状态 |
|---|---|---|
| [PLAN-250](archive/250-m3-linux-av-window.md) | W2 B02 · Linux AV 独立窗、预制 ui980、AV 向 RQ 客户端交付会话 | archived |
| [PLAN-251](archive/251-m3-a2r-linux-app-package.md) | W2 B03 · 受检 A2R 的整包 ELF、只读首启、清单与来源、动态模块开发对照 | archived |
| [PLAN-252](archive/252-m3-unix-rqhost.md) | W2 B04 · Unix 传输、独立 RQHost、两个执行入口的输入与生命周期 | archived |
| [PLAN-249](archive/249-m3-linux-entry-and-app-packaging-decision.md) | M3 W1 B01 Linux 入口与应用包决策：Counter 四仓走查、整包链接 ELF64 生产路径决策、独立窗与独立 RQHost 边界、运行库/ABI、负例与 B02～B05 单写入者合同（规范：[linux-entry-and-packaging-decision.md](../specs/runtime/linux-entry-and-packaging-decision.md)） | archived r1，6/6，交付 `7d5b541d` |

## Native Rust

| 计划 | 交付范围 | 状态 |
|---|---|---|
| [PLAN-179](archived/179-native-rust-waits-and-child-callbacks.md) | API 等待、合并标量 ABI 与静态子组件实例回调 | archived r1，5/5，交付 `2d806438` |

## AGE RenderQueue（2026-12-10）

| 计划 | 交付范围 | 状态 |
|---|---|---|
| [PLAN-169](archive/169-age-renderqueue-standalone-renderhost.md) | RenderClient 与独立 RenderHost 首版。Windows 实窗验证 UI 按钮控制 3D 相机，direct／RQ 两姿态客户区逐像素一致。[RQ 路线 §5](../design/autoui/renderqueue-refactoring-roadmap.md#5-age-renderqueue-迁移) | archived r1，8/8，交付 `39e39cb7`，已清理 |

## AGE 后 M2 3D 增强（Wave 1，2026-12-09）

依据 [AGE 后 M2 3D 架构设计](../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../design/autographics/age-3d-enhancement-roadmap.md)，Wave 1 采用两份协同 Plan 模式（`auto-ui` 同组统筹 `auto-lang` 3D 数学/Schema 前置，`age-examples` 承接轨道 A 官方示例复刻）：

| 计划 | 主题 | 状态 |
|---|---|---|
| [PLAN-163](archive/163-age-w1-1-procedural-geometry-instancing-and-math3d.md) | AGE W1-1 程序化几何原语、GPU 实例化与 3D 数学前置 AV 扩展（协同 [age-examples/PLAN-033](../../../age-examples/docs/plans/archived/033-age-w1-1-threejs-geometry-and-instancing-examples.md)；`auto-lang` `306a82d9a1`、`auto-ui` `6e77f64a`） | archived, 10/10 |
| [PLAN-164](archive/164-age-w1-2-lighting-sky-ibl-and-fog.md) | AGE W1-2 多类型光源、程序化天空、轻量 IBL 与雾效 AV 扩展（协同 [age-examples/PLAN-034](../../../age-examples/docs/plans/archived/034-age-w1-2-threejs-lighting-and-environment-examples.md)；`auto-lang` `db9d8718e4`、`auto-ui` `af914315`） | archived, 10/10 |
| [PLAN-165](archive/165-age-w1-3-materials-blending-and-hdr-bloom.md) | AGE W1-3 PBR 贴图扩展、透明混合排序与 HDR Bloom 后处理 AV 扩展（协同 [age-examples/PLAN-035](../../../age-examples/docs/plans/archived/035-age-w1-3-threejs-materials-and-postfx-examples.md)；`auto-lang` `0f5dacd52f`、`auto-ui` `edc21f24`、`age-examples` `1bb2668`） | archived, 10/10 |
| [PLAN-170](archive/170-age-w1-ac-a2r-three-backend-parity.md) | AGE Wave 1 收口门（一）：W1-1..W1-3 AC / A2R 三端对齐与批函数 ABI 扩展（协同已归档 [age-examples/PLAN-036](../../../age-examples/docs/plans/archived/036-age-w1-closing-gate-track-b-and-three-backend.md) `cd45ff4`；`auto-lang` `344ca261d9`、`auto-ui` `a2948227`） | archived, 10/10 |
| [PLAN-171](archive/171-age-3d-interactive-game-window.md) | AGE 3D 交互式桌面游戏窗口（`age-3d-window` `31c4548a`）与完整试玩游戏循环（协同已归档 [age-examples/PLAN-037](../../../age-examples/docs/plans/archived/037-neon-tunnel-runner-playable-window-polish.md) `521d22a`） | archived, 8/8 |
| [PLAN-173](archive/173-age-3d-window-smooth-steering-and-multi-obstacles.md) | `age-3d-window`（`eddd059b`）持续线性转向、多型陨石碰撞与护眼配色升级（协同已归档 [age-examples/PLAN-038](../../../age-examples/docs/plans/archived/038-neon-tunnel-runner-gameplay-and-visual-overhaul.md) `5d6c369`） | archived, 8/8 |
| [PLAN-174](archive/174-age-3d-window-direct-exe-and-explosion-fx.md) | `age-3d-window`（`6f26bff3`）零参数 `.exe` 直启与撞击爆炸播放支持（协同已归档 [age-examples/PLAN-039](../../../age-examples/docs/plans/archived/039-neon-tunnel-runner-explosion-fx-and-direct-exe.md)） | archived, 8/8 |

## AGE 后 M2 3D 增强（Wave 2，W2-1 引擎已交付）

| 计划 | 主题 | 状态 |
|---|---|---|
| [PLAN-175](archive/175-age-w2-1-raycasting-camera-controls-and-math3d.md) | AGE W2-1 射线拾取、通用相机控制器与 3D 数学/噪声人体工学 AV 扩展（协同 [age-examples/PLAN-040](../../../age-examples/docs/plans/archived/040-age-w2-1-threejs-raycasting-and-camera-examples.md)） | archived, 10/10 |
| [PLAN-176](archive/176-age-w2-2-rapier3d-physics-service.md) | AGE W2-2 轻量 3D 物理中立服务（`rapier3d`）AV 扩展（协同 [age-examples/PLAN-041](../../../age-examples/docs/plans/archived/041-age-w2-2-threejs-rapier3d-physics-examples.md)） | archived, 10/10 |
| [PLAN-177](archive/177-age-w2-3-billboard-particles-and-skinned-mesh.md) | AGE W2-3 3D Billboard 粒子系统与 glTF 骨骼蒙皮/变形目标 AV 扩展（协同 [age-examples/PLAN-042](../../../age-examples/docs/plans/archived/042-age-w2-3-threejs-particles-and-skinning-examples.md)） | archived, 10/10 |
| [PLAN-178](archive/178-age-w2-ac-a2r-three-backend-parity.md) | AGE Wave 2 收口门（一）：W2-1..W2-3 AC / A2R 三端对齐与会话输入扩展（协同 [age-examples/PLAN-043](../../../age-examples/docs/plans/archived/043-age-w2-closing-gate-track-b-and-three-backend.md)） | archived, 10/10 |

## AGE 3D 旗舰 Demo 可玩化攻坚（路线 A，2026-12-12）

依据 [AGE 3D 旗舰示例可玩化攻坚路线图（Route A）](../design/autographics/age-3d-flagship-playability-overhaul.md)，逐个打透四阶段旗舰切片；3DGS 专项路线已记录于 [age-3dgs-production-roadmap.md](../design/autographics/age-3dgs-production-roadmap.md)（暂缓立项）。

| 计划 | 主题 | 状态 |
|---|---|---|
| [PLAN-191](archive/191-age-f1-rally-vehicle-hud-and-audio-runtime.md) | AGE F1 赛车可玩化引擎底座：漂移/氮气物理与复位、模块化 2D Rally HUD、多通道 `kira` 游戏音频与 `Wave3` Profile 宿主（协同 [age-examples/PLAN-049](../../../age-examples/docs/plans/archived/049-age-f1-prism-coast-rally-playable-overhaul.md)） | archived, 8/8 |

### F1.8+ 赛车 World Tour 强化（2026-12-13）

依据 [AGE 3D 旗舰赛车 World Tour 体验强化设计](../design/autographics/age-racing-world-tour-enhancement.md)，对标《地平线》与《极品飞车》分六期持续深化赛车引擎与宿主体验：

| 计划 | 主题 | 状态 |
|---|---|---|
| [PLAN-210](archive/210-age-racing-handling-api-and-softer-steering.md) | 赛车操控 API（`VehicleHandling` / `arcade_gt`）、三档转向灵敏度与 `rally.rs` 模块拆出 | archived, 5/5 |
| [PLAN-211](archive/211-age-racing-ai-drivers-and-random-grid.md) | `agp::gameplay3d::racing` AI 赛车手内核、Wave2 `set_node_pose` 生效与随机发车格（协同 [age-examples/PLAN-069](../../../age-examples/docs/plans/archived/069-age-racing-ai-grid-and-builder-refactor.md)） | archived, 5/5 |
| [PLAN-212](212-age-racing-car-roster-overlay-and-audio.md) | 9 款车型清单解析、三端 Resource Overlay、分车物理与 V8/V12/W16/EV 声浪分型（协同 [age-examples/PLAN-070](../../../age-examples/docs/plans/archive/070-age-racing-high-detail-cars-and-wheels.md)） | pending |
| [PLAN-213](213-age-racing-garage-showroom-and-flow.md) | 3D 旋转车库展厅与 `RaceFlow` 前端选车/选赛道流程（协同 [age-examples/PLAN-071](../../../age-examples/docs/plans/071-age-racing-garage-showroom-scene.md)） | pending |
| [PLAN-214](214-age-racing-track-respawn-and-biomes.md) | 通用赛道高度跌落复位与多地貌元信息（协同 [age-examples/PLAN-072](../../../age-examples/docs/plans/072-age-racing-four-new-world-tracks.md)） | pending |
| [PLAN-215](215-age-racing-horizon-nfs-polish.md) | 多视角、特技连击、尾流、战绩塔、错向警报、起跑灯架与记录持久化（协同 [age-examples/PLAN-073](../../../age-examples/docs/plans/073-age-racing-world-tour-polish-and-gate.md)） | pending |

## AV 全量启动与首屏修复批次（2026-12-08）

| 计划 | 主题 | 状态 |
|---|---|---|
| [PLAN-155](archive/155-av-startup-screenshot-audit.md) | AutoUI 示例与 AutoOS 应用 AV 启动截图审计 | archived |
| [PLAN-156](archived/156-av-framework-rendering-and-runtime-fixes.md) | AV 框架渲染与运行时共性问题修复 | archived |
| [PLAN-157](archived/157-av-cli-backend-unblock-and-rust-api-apps.md) | AV CLI 后端放行与 api=rust 应用适配 | archived |
| [PLAN-158](archived/158-av-examples-packages-and-app-fixes.md) | AV 示例、共用包与应用定点修复 | archived |
| [PLAN-159](archived/159-av-full-matrix-reverification-and-diff.md) | AV 全量矩阵复测与前后对比交付 | archived (67/71 出窗) |
| [PLAN-160](archived/160-av-external-back-autobuild-and-remaining-four.md) | AV 外部后端自动构建与剩余 4 项验证收口 | archived (原 4 项全部出窗，总 67/71) |
| [PLAN-172](archived/172-av-backend-and-40-demos-closure.md) | AV `av_backend` 共性、外部 Rust 后端混合桥与 40 项 Demo 收口（`auto-lang@8437af87b4`、`auto-ui@3f1370c5`） | archived (40/40 Demo + widgets-gallery = 41/42 SHOT；os-config 与 71/71 后续正式立项 [PLAN-180](archive/180-av-71-gallery-and-dual-lane-reverification.md) / [OS-096](../../../auto-os/docs/plans/archive/096-os-apps-source-cleanup-and-config-backend.md) / [Lang-1324](../../../auto-lang/docs/plans/archive/1324-m2-windows-app-acceptance.md)) |
| [PLAN-180](archive/180-av-71-gallery-and-dual-lane-reverification.md) | AV 71/71 前后对比画廊与双轨复验收口（承接 PLAN-172 占位号 `PLAN-173`，协同 [OS-096](../../../auto-os/docs/plans/archive/096-os-apps-source-cleanup-and-config-backend.md) 与 [Lang-1327](../../../auto-lang/docs/plans/archive/1327-a2r-codegen-record-pack-and-av-backend-builtins.md)） | archived, 4/4 · AV 71/71 · A2R 28/28 |

[PLAN-132 ACE AutoUI 基础样式双端对齐](132-ace-ui-base-style-parity.md) 已立项，草案 r1、0/8。先用同源 .at Demo 拍两端浅色／深色基线，再对齐 Vue 首帧主题与字体和基础控件默认样式，最后用同一页重拍。

## FeaturePack 宿主托管

[PLAN-141 Windows 受管 AutoGet 服务身份核验](archived/141-managed-autoget-service-identity.md) 已交付归档 r1、5/5（AutoUI `56815f55`、AutoOS `c4cbf85d`），关闭 `OS082-DAEMON-IDENTITY`，为 AutoScape 017 T-03 提供受管身份绑定与 `AUTO_GET_DAEMON_PID`。

[PLAN-143 AutoScape 原生消费接口兼容](archived/143-autoscape-native-consumer-compat.md) 已交付归档 r1、5/5（AutoUI `8f3bf058`，规范 `docs/specs/runtime/ase-m0-frame-consumption.md`）。恢复 UI-141 交付之后的外部包视图与地址栏焦点/全选合同，经独立 AutoScape 锁定构建与行为回归并已回填 017 T-03。

## ACE 桌面启动与 OS-064 交接

[PLAN-146 OS-064 五个 App 的 ACE 桌面包入口修复](archived/146-os064-ace-desktop-package-entry.md) 已交付归档 r1、7/7（AutoUI `5306915b`，规范 `docs/specs/runtime/ace-package-widgets.md`）。修复 `run_vm.rs` 仅凭同目录顶层兄弟 `.at` 误将带受检后端或 `photo_root` 声明的单前端工程派进单文件车道的缺陷，补齐 `merged` 零 TCP 照片会话、`split` 同源图像前缀与 RAII 拓扑回收；已向 OS-064 回填版本身份、五项原入口收据（全部到达 `load_app`）与独立新首错恢复条件。

## 通用组件扩展（2026-12-02）

[095 TaskProgressDialog](archived/095-task-progress-dialog.md) 已交付 `0423857c`（r3，Windows 两门通过，Linux 转 DEBT-013）。[090 MediaPlayer / TransportControls](archived/090-media-player-and-transport-controls.md) 已交付 Windows 原生 VM 与 Vue，Linux 原生延后。[093 DockLayout / DockPanel](archived/093-dock-layout-and-panels.md) 已交付，041 已接入。127–129 已归档，130 按其计划独立推进。137–140 已复核为 r2 草案，按下方依赖推进。见 [组件扩展路线](../design/autoui/component-library-extension-strategy.md)。

| 计划 | 范围与进度 |
|---|---|
| [127 DataTableView](archived/127-data-table-view.md) | r4 Phase 2 已落主归档。Windows VM 和 Vue 定向验收通过。Linux 两轨见 [DEBT-014](debts.md#debt-014-datatableview-的-linux-平台验收)。 |
| [128 DatePicker / DateRangePicker](archived/128-date-picker-and-date-range-picker.md) | 已交付归档，r1，8/8，交付 `24b19668`。Windows VM 和 Vue 定向验收通过，016 已接入正式包。Linux 两轨与 Vue 浏览器 MCP 驱动见 [DEBT-015](debts.md#debt-015-datepicker--daterangepicker-的-linux-平台验收与-vue-浏览器-mcp-驱动) |
| [129 SearchField / FilterBar](archived/129-search-field-and-filter-bar.md) | 已交付归档，r1，8/8，交付 `3cdc168c`。Windows VM 和 Vue 定向验收通过，027 与 AssetBrowser 已接入正式包。Linux 两轨与 Vue 浏览器 MCP 驱动见 [DEBT-016](debts.md#debt-016-searchfield--filterbar-的-linux-平台验收与-vue-浏览器-mcp-驱动) |
| [130 FontPicker](archived/130-font-picker.md) | r1、8/8，已交付 `74e8a391`。字体列表、真实预览、受控选择及 Reader 适配说明 |
| [137 ComboBox](archived/137-searchable-combobox.md) | 已归档 `d7668f7a`（r2、8/8，Windows 两门通过，Linux 与浏览器 MCP 转 DEBT）。 |
| [138 FormField](archived/138-form-field.md) | 已归档 `a90b7b60`（r2、8/8，Windows 两门通过，PromptDialog/PropertyInspector 已迁移，Linux 与浏览器 MCP 转 DEBT-019）。 |
| [139 正式图表包](archived/139-official-chart-widgets.md) | 已归档 `1af0ac8e`（r2、8/8，Windows 两门通过，`packages/chart-widgets/` 已发布且 `024-charts` 已迁移，Linux 与浏览器 MCP 转 DEBT-020）。 |
| [140 MapView](archived/140-map-view-and-autoweather.md) | 已归档 `4908ecb1`（AutoWeather `3ab34ed`，r2、8/8，`packages/map-view/` 已发布且 AutoWeather 城市列表已双向联动，AutoWeather `vue-tsc` 既有 `.get()`/Linux/浏览器 MCP 转 DEBT-021）。 |
| [147 ScatterChart](archived/147-scatter-chart-and-autocharts.md) | 已归档 `d74cf9c3`（AutoCharts `8897f2c`，r1、8/8，Windows/Linux × Native/Vue 四轨与 Vue 双驱动均实机通过，`packages/chart-widgets/` 0.2.0 已发布且 AutoCharts 固定版本已接入）。 |
| [148 Histogram](148-histogram-and-autocharts.md) | drafting r1、0/7。AutoCharts 单列分布、分箱及保存导出。 |
| [149 Sparkline](archived/149-sparkline-and-automonitor.md) | 已归档 `b82cfce4`（`auto-monitor@5b3a43c`，r1、7/7，Windows/Linux × Native/Vue 四轨与 Vue 双驱动及 AutoMonitor 实测全绿，`chart_widgets` 0.4.0 已发布）。 |
| [150 ComboChart](archived/150-combo-chart-and-autocharts.md) | 已归档 `d001b0de`（`auto-charts@aedfb1a`，r1、7/7，Windows/Linux × Native/Vue 四轨与 Vue 双驱动及 AutoCharts 实测全绿，`chart_widgets` 0.5.0 已发布）。 |
| [151 Heatmap](archived/151-heatmap-and-color-scale.md) | 已归档 `2f18ef35`（r1、7/7，Windows/Linux × Native/Vue 四轨与 Vue 双驱动及真实收据消费矩阵实测全绿，`chart_widgets` 0.6.0 已发布，`color_scale` 已签发给 152）。 |
| [152 MapChart](archived/152-map-chart-and-autocharts.md) | 已归档 `3a8af9ad`（`auto-charts@805258f`，r1、7/7，Windows/Linux × Native/Vue 四轨与 Vue 双驱动及 AutoCharts Map 离线 E2E 实测通过，`map_view` 0.2.0 与 `map_chart` 0.1.0 已发布）。 |
| [153 纯 Wayland 窗口栈](archived/153-wayland-only-linux-window-stack-and-aunix-acceptance.md) | archived，7/7。Linux 仅经 Wayland 建窗，Windows 交叉构建并在 Aunix COSMIC Wayland 实测通过（`auto-ui@ef699f64`，`bundle-final`）。 |

## 共用资源视图（2026-11-20）

[PLAN-109 CollectionView / Thumbnail（归档）](archived/109-collection-view-and-thumbnail.md) 已交付 r2。交付提交为 `a6b16627`。AssetBrowser 与 027 FileManager 已迁移共用包，Windows 原生 VM 和 Vue 已验收。Linux 两轨随统一 Linux 开发补验，见 [DEBT-011](debts.md#debt-011-collectionview-的-linux-平台验收)。见[组件扩展路线](../design/autoui/component-library-extension-strategy.md#33-共用资源视图接续)。

## 运行期虚拟列表（2026-11-24 交付）

| 计划 | 状态与交付 |
|---|---|
| 126 · VM 虚拟列表 | 已交付归档，8/8，交付 `8e31cd0e`。025 表体与显式 `row-height` 普通列表共用固定行高窗口化构建；同机 GL 同窗纯滚动 3.60×、刷新 2.57×，零回归。[交付收据](archived/126-autoui-virtualized-list-render.md) · [规范](../specs/runtime/virtualized-list-rendering.md) |

## U02–U06 交付状态（2026-11-26）

按 AutoLang 980/1071 的原应用和 Widget 页逐项收 AV/Iced 与 A2Vue 证据。AutoUI 104 交 U02，105 汇总 U03，106–108 与 110–123 按下方归属交 U04–U06。共享代码按实际接口确定唯一修改方，后续消费者复用通过复审的版本。

| 计划 | 当前状态与下一交付 |
|---|---|
| 104 · 页面与表单 | 已归档，AV/Iced 与 A2Vue 各 7/7。 [交付收据](archived/104-autoui-u02-pages-and-forms-av-vue.md) |
| 109 · CollectionView / Thumbnail | 已归档，027 和 AssetBrowser 共用包已交付，供 114 接续。 [交付收据](archived/109-collection-view-and-thumbnail.md) |
| 124 · U03 路由与页面挂载 | 已归档，双端 routes/outlet 已交，由 105 接回 018/022。 [交付收据](archived/124-autoui-u03-routes-and-outlet.md) |
| 125 · U03 独立交互 Widgets | 已归档，七个原页两端各 7/7，由 105 纳入原十四页矩阵。 [交付收据](archived/125-autoui-u03-interactive-widgets.md) |
| 105 · U03 本地应用与编辑 | 已落主归档，AutoUI / AutoLang 交付分别为 fe2dd4f1 / 0b754af59。124/125 的已交来源纳入 U03，015 Notes 的原样 AV handler 回放仍为具名债务，按原条件补证。 [归档收据](archived/105-autoui-u03-local-interactive-apps-av-vue.md) |
| 107 · 024 Charts | r2 已归档。024 和五个图表原页的 Windows AV/Iced 与 A2Vue/Chrome 各 6/6。 [交付收据](archived/107-autoui-u05-media-chart-and-paint-apps-av-vue.md) |
| 114 · 027 FileManager | r2 已交付，原 027、FileTree 与 TreeView 的 Windows AV/Iced 和 A2Vue 收据已归档。 [交付收据](archived/114-autoui-file-manager-av-vue.md) |
| 123 · 布局 Widgets | r1 已交付。原 12 个布局页与 Kitchen Sink 的 Windows AV/Iced、A2Vue 各 13/13，供 W1 与 Vue/CLI 接续。 [交付收据](archived/123-autoui-layout-widgets-av-vue.md) |
| 106 · 014 Weather | **已交付归档**（2026-11-22）：AV 原样装载+交互+关闭、A2Vue 浏览器、本地真实 HTTP 合同、规范增量（m2-autoui view-data 惰性收据+事件绑定载荷）。AutoLang 292575164 / AutoUI f9542a9d。 [计划](archived/106-autoui-u04-service-and-data-apps-av-vue.md) |
| 108 · 异步 handler 探针 | 已交付归档。032 的 Iced 与 A2Vue 异步回放可复用，组件面 AV 普通 HTTP 已落主；流式 SSE 和应用所需的结构化返回仍按实际接口核对。 [交付收据](archived/108-autoui-u06-complex-interactive-apps-av-vue.md) |
| 113 · Database | 已交付归档，8/8。026 的真实 SQLite 宿主桥、独立数据库读回与 A2Vue 浏览器回放可消费。 [交付收据](archived/113-autoui-database-av-vue.md) |
| 096 · Command Palette | r3 已归档。Windows Native VM 与 Vue 已验，含 028 搜索并启动 Calculator。 [交付收据](archived/096-command-palette.md) |
| 112 · 025 Sys Monitor | r2 已归档。按裁定交原样 VM 桌面与 A2Vue 收据。 [交付收据](archived/112-autoui-sys-monitor-av-vue.md) |
| 111 · RealWorld | **已交付归档**（2026-11-26）：原样 023 的 AV/Iced（真窗、登录/失败码、关闭→重开）与 A2Vue（生成+冷构建+真实浏览器 12/12）双端落主；AutoUI a1d65278 / AutoLang 673881e9d；规范增量 m2-age §10。 [交付收据](archived/111-autoui-realworld-av-vue.md) |
| 116 · 020/030 播放器 | 11-25 双仓交付归档，8/8。跨单元 Store、桌面包 HTTP 和媒体播放可接续。030 的 AV 本地文件选择按取消契约处理。 [交付收据](archived/116-autoui-media-players-av-vue.md) |
| 117 · 图片应用 | 11-24 已双仓落主归档，8/8。029、031 Image Viewer 与 Carousel 的 Windows AV/Iced、A2Vue/Chrome 各 3/3。 [交付收据](archived/117-autoui-image-apps-av-vue.md) |
| 118 · Paint | 已归档，原样 Paint 的 AV 画布与 A2Vue 浏览器已交。 [交付收据](archived/118-autoui-paint-av-vue.md) |
| 119 · Minesweeper | 已归档，038 的 AV 与 A2Vue 已交。 [交付收据](archived/119-autoui-minesweeper-av-vue.md) |
| 122 · 028 Launcher | 11-25 双仓交付归档，r2，8/8。原 028 的 AV/Iced 和 A2Vue/Edge 收据已接收。 [交付收据](archived/122-autoui-launcher-av-vue.md) |
| 110 · Chat | 11-26 双端交付归档，r2，8/8。原样 017 的 Iced 与 A2Vue 均已交，SSE 有实跑收据，T13 原源搜索过滤缺口具名。 [交付收据](archived/110-autoui-chat-av-vue.md) |
| 115 · Video App | 11-26 双端交付归档，r2，10/10。已接收原样 019 的 AV/Iced 与 A2Vue 收据。 [交付收据](archived/115-autoui-video-app-av-vue.md) |
| 121 · Blog Viewer | 11-25 双端交付归档，r3，15/15。原样 021 与 NavigationMenu 的 AV/Iced 和 A2Vue 收据已接收。 [交付收据](archived/121-autoui-blog-viewer-av-vue.md) |
| 120 · Auto Edit | 执行中，r2，11/15。T-05 的 AV/Iced 双仓交付已落主，真实 FileDialog Confirm/Cancel 已验。T-06 A2Vue 浏览器待裁定。 [计划](120-autoui-auto-edit-av-vue.md) |

## 当前执行顺序

U04–U06 的 17 项中，106、107、108、110、111、112、113、114、115、116、117、118、119、121、122、123 已归档，剩余 **120**。通用组件按上方路线独立排程。

1. **120 Auto Edit（执行中，11/15，T-06 待裁定）。** 原样 041 的 AV/Iced 已交 W1，含真实 FileDialog 确认写出及取消。A2Vue 冷构建已有收据，正式 CLI 生成与真实 Chromium 挂载仍待解决。按计划记录裁定 G1 无路由工程的 Store 装配、G2 浏览器宿主、G3 menubar/toolbar，随后完成 T-06、T-07 终审和 T-08 归档。
2. **完整 W1 AV 收据对账（可与 120 的 A2Vue 并行）。** 按原矩阵复核 1071 的 U01、104 的 U02、105 的 U03 和下表逐项 AV 收据，含 120 已交的阶段版本。112 的 025 按批准的 VM 桌面入口单列，015 Notes 原样 AV 回放缺口继续单列。A2Vue 按各计划独立验收。
3. **AutoLang 1097 W2/AC（待开工，0/5）。** 已交同源输入可用于 AC 宿主最小切片；完整 W2 消费正式 W1 矩阵。
4. **AutoLang 1074 W3/A2R（待开工，0/5）。** 接正式 W2，交 Iced 工程、冷构建和运行宿主，再交 982 联验真实 Iced CLI。

## U04–U06 逐例交付

| 原组 | 计划 | 原 demo | 独立 Widget 页 | 状态与先手 |
|---|---|---|---|---|
| U04 | [106](archived/106-autoui-u04-service-and-data-apps-av-vue.md) | 014-weather | 依实际消费组件 | **已交付归档**（2026-11-22）：AV/A2Vue 双端落主 + HTTP 合同。 |
| U04 | [110](archived/110-autoui-chat-av-vue.md) | 017-chat | 依实际消费组件 | 已交付归档，8/8。原 017 的 Windows AV/Iced 与 A2Vue（含 SSE）双端收据已接收；T13 为原源既有缺口。 |
| U04 | [111](archived/111-autoui-realworld-av-vue.md) | 023-realworld | 依实际消费组件 | **已交付归档**（2026-11-26）：AV/Iced 真窗 + A2Vue 真实浏览器 12/12 双端落主；规范增量 `m2-age.md` §10。 |
| U04 | [112](archived/112-autoui-sys-monitor-av-vue.md) | 025-sys-monitor | 依实际消费组件 | 已归档。按裁定交 VM 桌面与 A2Vue 收据。 |
| U04 | [113](archived/113-autoui-database-av-vue.md) | 026-database | datatable、table | 已交付归档，8/8。026 的真实 SQLite 宿主桥、独立读回与 A2Vue 浏览器证据可消费。 |
| U04 | [114](archived/114-autoui-file-manager-av-vue.md) | 027-file-manager | filetree、treeview | 已交付。原 027 与两棵树各有 AV/Iced 与 A2Vue 收据，向 123 交所用树与受检包接口。 |
| U05 | [107](archived/107-autoui-u05-media-chart-and-paint-apps-av-vue.md) | 024-charts | area-chart、bar-chart、donut-chart、line-chart、flow-diagram | 已交付两端验收与图表接面，供 123 接续。 |
| U05 | [115](archived/115-autoui-video-app-av-vue.md) | 019-video-app | 依实际消费组件 | 已归档，10/10。原样 019 的 AV/Iced 与 A2Vue 已交。 |
| U05 | [116](archived/116-autoui-media-players-av-vue.md) | 020-music-player、030-video-player | 依实际消费组件 | 已归档。原样 020/030 的 AV/Iced 与 A2Vue 已交；030 的 AV 本地选档按取消契约。 |
| U05 | [117](archived/117-autoui-image-apps-av-vue.md) | 029-photo-gallery、031-image-viewer | carousel | 已交付归档。Windows AV/Iced 与 A2Vue/Chrome 各 3/3，供 W1 和 A2Vue 接收。 |
| U05 | [118](archived/118-autoui-paint-av-vue.md) | 031-paint | 依实际消费组件 | 已归档。原样 031 Paint 的 AV 画布和 A2Vue 浏览器已交。 |
| U06 | [108](archived/108-autoui-u06-complex-interactive-apps-av-vue.md) | 032-handler-async-probe | 依实际消费组件 | 已交付归档。Iced 和 A2Vue 异步回放与组件面 AV 普通 HTTP 已交。 |
| U06 | [119](archived/119-autoui-minesweeper-av-vue.md) | 038-minesweeper | 依实际消费组件 | 已归档。原样 038 的 AV 与 A2Vue 已交。 |
| U06 | [120](120-autoui-auto-edit-av-vue.md) | 041-auto-edit | code-editor | executing，11/15。AV/Iced 阶段已交 W1；T-06 浏览器端的生成、宿主和菜单缺口待裁定。 |
| U06 | [121](archived/121-autoui-blog-viewer-av-vue.md) | 021-blog-viewer | navigationmenu | r3 已交付归档。原样 021 和 NavigationMenu 的 AV/Iced 与 A2Vue 收据均已接收。 |
| U06 | [122](archived/122-autoui-launcher-av-vue.md) | 028-launcher | command | r2 已交付。Windows AV/Iced 和 A2Vue/Edge 各接收一条原 028，双仓已合入。 |
| U06 | [123](archived/123-autoui-layout-widgets-av-vue.md) | 布局和组合页 | absolute、alignment、center、col、flex、grid、grid-span、position、responsive、row、sizing、spacing、kitchen-sink | Windows AV/Iced 与 A2Vue 各 13/13。 |

17 份计划覆盖原 18 个 demo 和 26 个独立 Widget 页。120 的 code-editor 页仍计 U05。相同原页证据按同一输入、组件版本及目标复用，实际应用保各自行为验收。

完整 UI-W1-AV 汇齐 AutoLang 1071 的 U01、104 的 U02、105 汇总的 U03，以及本表 U04–U06 的逐项 AV/Iced 收据。各计划 AV 可先独立复审与交付，A2Vue 独立收口。[AutoLang 1097](../../../auto-lang/docs/plans/1097-ace-ac-autoui-w2-and-age-host.md) 取完整 W1 交 W2/AC，[AutoLang 1074](../../../auto-lang/docs/plans/1074-autoui-w3-a2r.md) 取正式 W2 交 W3/A2R。1097 和 1074 均为 drafting，0/5，两者公用的 [1078 语料接口](../../../auto-lang/docs/plans/archive/1078-av-parity-baseline-and-autodown.md) 已归档。

## Web 与 983 交接

| 顺序 | 生产接口与消费 |
|---|---|
| 1 · Web 基础（已交） | 967/968/969/974 的运行时与 HTTP 端口接入 983 PORT；975/978 提供 PROOF 的执行与构建来源。六项均已归档。 |
| 2 · 实际消费者前置（已交） | 982/EXEC 已交的接线与 980/WEB 的适用产物供 983 CONSUMERS。Vue U0 使用 980×982 的 002-counter 真 CLI 与浏览器收据 2c9c5f228；1072 已归档并沿同一产物身份接收。 |
| 3 · 983 正式结果（已交） | 2026-11-19，r28 终审通过，AutoLang、AutoUI、AutoWeb、AutoMan 四仓已合入并归档。C0/C1/U0 按 r28 收据及裁定接收。 |

982 整包仍在执行，可使用 983 的 AV Web 服务公开面和 1072 已交 Vue 来源，继续自己的 Web CLI 与 SDK 验收。Iced 的 Gen/Build/Run 联验接 1074 的正式工程接口，1071 的 VM/AV 宿主收据按适用范围复用。106 等应用按实际使用接 983 的端口，原应用保各自行为验收。

[983 归档与 r28 裁定](../../../auto-lang/docs/plans/archive/983-ace-m2-web.md) · [982 CLI/SDK 计划](../../../auto-lang/docs/plans/982-ace-m2-man-gen.md) · [1072 Vue Web 归档](../../../auto-lang/docs/plans/archive/1072-autoui-vue-web.md)

## AGE 三路线执行合同与交付状态

[统一strategy](../../../auto-lang/docs/design/strategy/age-m2-three-route-strategy.md) / [公共设计](../../../auto-lang/docs/design/autographics/age-m2-three-route-architecture.md)为当前入口。原计划ID/已完成项保持；UI058 r7/executing 3-10（T-01..T-03完成：分离机制+预算/GPU同Tick+新profile `topdown2d/1`+scene/9 render-only行层；981 f32 AV/A2R已落主）、AG023 r4、AG029 r2（executing 2/10、原暂停不自动恢复）、AG030 r2、AG031 r2：首批可AV正式phase交接，随后AC/A2R，原整项全验收不减。**UI080已归档10/10**，旧表仍pending的记录已过时；物理内容仓现age-examples，旧ag-examples是历史路径/身份。

| 引擎计划 | 范围与承接 |
|---|---|
| [UI099 AGE M2图块地图与分块图层AV扩展](archived/099-age-m2-tilemap-chunks-and-layers.md) | 已交中立实现与 AV；AC→A2R 沿 981/1068，AG031 分阶段接收 |
| [UI100 AGE M2场景资源与材质导入AV扩展](archived/100-age-m2-scene-assets-and-material-import.md) | 中立实现＋AV整包；AC→A2R沿981/1068，AG031逐cap三端收；已归档 |
| [UI101 AGE M2不透明基础PBR与多灯AV扩展](archived/101-age-m2-opaque-pbr-and-multi-light.md) | 已交中立实现与 AV；AC、A2R 及 AG031 联合验收按原阶段接续 |
| [UI102 AGE M2动画播放状态与片段过渡AV扩展](archived/102-age-m2-transform-clips-and-state-transitions.md) | 已交公共实现与 AV，AC、A2R 和 AG031 联合验收按各自阶段接续 |
| [UI103 俯视二维组合 AC/A2R 波内消费与触碰路由](archived/103-topdown2d-ac-a2r-wave-consumption.md) | 已交付归档 r4、8/8（合入 `a3114d22`，终审基线 `bb5cddad`，SD-01 落 `docs/specs/auto-graphics/node2d-topdown-composition.md`）。同源 UI058 `main.at`/`atlas.png` 签发 `IF-AGE-GFX-AC/Topdown2D`（`2e670dc8`）与 `IF-AGE-GFX-A2R/Topdown2D`（`93f49c35`），交付 `IF-TOPDOWN-TOUCH-ROUTE` 双端 2:1、D-04 负向首次接触修复（V-T5）、1105 根选择器 F11/V-T6..T8 与 AG023 双端冷包 ZIP 配方 |

新版AutoForge四份首批合同在其独立仓[计划索引](../../../auto-forge/docs/plans/README.md)，不重复通用组件、原游戏/研究、语言/后端计划。新增cap/Forge不增加985/A前置，原UI-W1/2/3不等待所有cap。下方旧日期排期是历史快照，不能据此重开已交计划或倒置阶段依赖。

## 轻量交互组件补齐（2026-11-14，仅立项）

PromptDialog、TaskProgressDialog、CommandPalette、TagInput已分别补为094–097，立项时复核为 drafting r2、0/8。[strategy r6](../design/autoui/component-library-extension-strategy.md)持唯一持续路线；各Plan写明已有实现复用、接口/状态、真实消费者、跨平台MCP和无人值守测试、Spec增量及8步交付合同。

| 本仓号 | 实施计划 | 首版消费者 / 边界 |
|---|---|---|
| 094 | [PromptDialog（归档）](archived/094-prompt-dialog.md) | r3 已交付，Windows Native VM 与 Vue 已验收； 027重命名/新建与普通名称管理；失败留窗，应用持文件写入，Vue权限边界保留 |
| 095 | [TaskProgressDialog（归档）](archived/095-task-progress-dialog.md) | r3 已交付 `0423857c`，Windows Native VM 与 Vue 通过独立复审；[规范](../specs/ui/task-progress-dialog.md)；Linux 两门见 DEBT-013 |
| 096 | [CommandPalette](archived/096-command-palette.md) | 已交付 r3，Windows Native VM 与 Vue。028 搜索后真实启动 Calculator。[规范](../specs/ui/command-palette.md) |
| 097 | [TagInput（归档）](archived/097-tag-input.md) | 015 Notes与普通设置；复用update_tags/vocab，稳定noteId防迟到错写 |

四项直接引用[已有四组件图与视觉指南](../design/autoui/file-navigation-and-interaction-visual-guide.md)，无需重新生图。互相没有硬依赖，可各自进入T-01；本批内部建议094、097先行，再按需求选096/095；全路线下一项优先第一批剩余085 TreeView。Windows/Linux native VM与Vue四门分别留证，未运行不算通过；本轮未建实施树或运行产品测试。094–097在独占分配锁下扫描当前/archived最大号后创建，保留其他任务的`.next-id`改动。

## 通用组件扩展批（2026-11-14，仅立项）

按“常见且可用于其他类型App”的要求，从上一轮创作工具候选中选择7组。[组件库strategy](../design/autoui/component-library-extension-strategy.md)是持续入口；专业组件CL-18…26只存候选，等实际应用出现再展开。以下经执行准备度复核修为drafting r2、0/8，尚未实施。

执行者同时读[执行与视觉指南](../design/autoui/common-components-execution-and-visual-guide.md)，含GPT生成参考图、尺寸/状态、公共消息和runner约定。[复核报告](../reviews/component-plans-087-093-2026-11-14/README.md)列出各r2修订和技术前置，不能代替实施后独立验收。

| 本仓号 | 实施计划 | 主要用途 / 依赖 |
|---|---|---|
| 087 | [NumericField / UnitField](087-numeric-and-unit-fields.md) | 字号、缩放、尺寸、时长；基础优先 |
| 088 | [ColorPicker / ColorDialog](088-color-picker-and-dialog.md) | 文字/画笔/主题预览选色；消费087 |
| 089 | [ImageViewport / ImagePreviewDialog](089-image-viewport-and-preview-dialog.md) | 普通图片/附件查看；复用现有ImageSurface |
| 090 | [MediaPlayer / TransportControls](archived/090-media-player-and-transport-controls.md) | 已交付 Windows 原生与 Vue；020/030 已迁移；Linux 原生延后 |
| 091 | [AssetBrowser / AssetPicker](091-asset-browser-and-picker.md) | 从应用资源库选图片/附件；消费085/086/089 |
| 092 | [PropertyInspector](092-property-inspector.md) | 通用设置/属性表单；消费087/088 |
| 093 | [DockLayout / DockPanel（归档）](archived/093-dock-layout-and-panels.md) | r2 已交付 `ddbfe910`，单窗口工作台和 041。[规范](../specs/ui/dock-layout.md) |

087和089先作基础，088随后，090可独立；其余按具名依赖接续，不改变既有086→084的顺序。取号已在独占分配锁下复核当前及archived最大号后创建087–093；`.next-id`仍为提示，不能绕过扫描覆盖既有Plan。

## 组件库扩展第一批（2026-11-13，仅规划）

持续入口：[AutoUI组件库扩展路线 strategy](../design/autoui/component-library-extension-strategy.md)。084文件模式已交付7ea71f0c、归档8/8，086分页代码已交付765251b9并归档；下一项优先085 TreeView（drafting r2、0/8），先核对当前027/041再复用局部实现。Linux验证（VMware+自制发行版）、统一回归及084的DEBT-006按归档收据保留，代码交付不冒充跨平台全门通过。

三份Plan均已引用[文件导航视觉指南与GPT图](../design/autoui/file-navigation-and-interaction-visual-guide.md)。同页四组件图已由094–097正式引用；ColorPicker/ImagePreview继续引用088/089现有图。

| 本仓号 | 计划 | 关键交付 |
|---|---|---|
| 084 | [FileDialog目录选择/保存模式（归档）](archived/084-file-dialog-folder-and-save-modes.md) | 交付7ea71f0c、8/8；Spec已落主，Linux/统一回归/DEBT-006待补 |
| 085 | [TreeView正式组件](085-official-tree-view-component.md) | 受控树包、键盘/加载/MCP、四个示例复用 |
| 086 | [Pagination统一受控组件（归档）](archived/086-shared-pagination-control.md) | 代码交付765251b9，[Spec](../specs/ui/pagination.md)已落主；Linux原生/统一回归待补 |

编号分配须扫描当前及archived目录并使用独占分配机制；`.next-id`仅为提示。本次已在独占锁下创建084–086，保留其他任务已有的`.next-id`修改，不以其旧值重复取号。

## ACE首Hello早期路线（2026-11-11，仅规划）

复用语言原967/F0（r6/0-19）、979/H0（r8/0-12）、969/E0（r5/0-12）、978/B0（r6/0-14）、980/HELLO（r7/0-35），新增20个I/V/R/D任务，不新取号。先交自动Rust binding/shim与受检AV调用、最小widget/text前门、公开执行入口及预编译宿主闭包，再验真实Iced单text/函数文本窗口；同源A2R由原对应任务并行，不阻AV首窗。原001主题/model/design/布局/选择复制不精简，完整传统UI/各模式及AGE目标保留。详[语言执行路线§16](../../../auto-lang/docs/design/strategy/ace-m2-delivery-roadmap.md#16-首个ace-ui-helloffi与最小宿主路线2026-11-11当前)。本轮仍不实施/构建/运行/建树。

## AGE当前入口（2026-11-11，仅规划）

AGE M1已由AG026完成11/11及三仓v0.6-AGE-M1签章，双债closed；当前只修订规划，不启动实施。UI055/059与AG022已交研究不重做。UI058 r7、3/10补非阻挡可见地面，T-01..T-03已证（分离机制/预算反例/GPU同Tick/新profile+scene/9 render-only行层），981 f32 AV/A2R已落主，最终作者链只等981所需A正式切片（含跨仓f32消费窗口）；新UI080 r1、0/10承正式Node单方向光/硬阴影六能力，与AG030内容分仓。国风首切片归AG029，最终四线/OS/增强联合验收归AG031，各0/10；不重开已归档研究/游戏/player/包。

- [UI058俯视组合](058-age-topdown2d-queries-and-sprites.md)
- [UI080正式方向光与阴影](080-age-node3d-directional-light-and-shadow.md)
- [AGE两阶段当前路线](../design/autographics/age-three-milestones-and-ace-m2.md)

下文旧日期排程为历史；实际状态以同号当前或归档Plan/正式来源为准。


## AGE M1正式来源（2026-11-11核对）

| M1相关计划 | 当前状态 | 交付/剩余 |
|---|---|---|
| [UI076 scale轨迹与N4语义](archived/076-m1-native-scale-trail-and-n4-semantics.md) | archived r1，7/7 | 8b4ff336已交：F-SCALE-02 observe_window 合并语义＋f64 真实读数、F-N4-01 方案b收窄（SD-01/02 沉淀）；AG026 重判 N4 关 DEBT-001 提示见 debts.md DEBT-002 |
| [UI071 本机clip/取证支撑](archived/071-age-m1-local-clip-and-native-evidence-support.md) | archived r1，9/9 | a20fa04d已交，026/027该前置已满足 |
| [UI072 独立游戏宿主](archived/072-age-games-standalone-windows-player.md) | archived r1，10/10 | 5fd25be8已交，已供028消费 |
| [AG028 两游戏exe＋资源发行](../../../age-examples/docs/plans/archived/028-age-games-windows-binary-and-resource-release.md) | archived r1，11/11 | 两Windows便携ZIP及清单已交，REL-DELIVERY-001仅持有最终文件待用户接管；不重开 |
| [AG027 OS编辑20/34](../../../age-examples/docs/plans/archived/027-age-m1-editor-native-stage-debt-closure.md) | archived r2，10/10 | 已交4bfbb15；后续由AG026真实双会话350检查关闭DEBT-002，原归档不重开 |
| [AG026 双DPI/最终M1收口](../../../age-examples/docs/plans/archived/026-age-m1-dpi-native-debt-and-final-closure.md) | archived r1，11/11 | 交付9264fac、清理70d6e36、签章ea0fc59；双债closed，三仓标签已核 |

M1当前无待实施收口合同；N4具名覆盖边界与旧历史限制沿现行Spec保留，不扩大能力。完整传统UI、完整AGE语法和真实OS仍是M2硬门；M1签章不代新链已交。

本仓独立编号从001开始；本地下一号见`.next-id`。跨仓身份写作`auto-ui/PLAN-NNN`。

## 当前合同

| 本仓号 | 计划 | 旧仓来源 | 状态 |
|---|---|---|---|
| 001 | [运行对象生命周期](archived/001-autographics-runtime-object-lifecycle.md) | auto-lang/PLAN-882 | archived r4；代码交付537122b，独立收据见归档 |
| 002 | [触发与新局（引擎）](archived/002-autographics-trigger-events-and-round-restart.md) | auto-lang/PLAN-883引擎部分 | archived r5；交付 0ee5ad0，SD/ledger 同步（auto-lang v130） |
| 003 | [Blog原生VM运行与可交互验收前置](archived/003-blog-native-vm-run-and-acceptance.md) | BLOG-004消费前置，非AG工作 | archived/r2; AutoUI prerequisite delivered a2ea08c; BLOG-004 owns full Blog acceptance |
| 004 | [公共图片与2D精灵帧](archived/004-autographics-public-images-and-sprite-frames.md) | AG M2表现 | archived；交付 e0fce13（reviewed 0e6e361），SD/ledger 沉淀 auto-lang v134 |
| 005 | [3D纹理与UV](archived/005-autographics-textured-models-and-uv.md) | AG M2表现 | archived r3；交付351919c，独立R3通过，SD/ledger v141已同步 |
| 006 | [节点动画与视觉朝向](archived/006-autographics-node-animation-and-visual-facing.md) | AG M2表现 | archived/r2；R2 pass；交付c681663，ledger143 |
| 007 | [树状主题、官方系列与示例归位/首批迁移](archived/007-autoui-tree-theme-and-examples.md) | auto-lang未执行草案转交 | archived/r4，10/10；示例来源归UI、Theme Lab/002/005交付；后继031/033已交付，OS真实事件沿053，正式包渠道/生成输入沿036 |
| 008 | [PLAN-004交付身份清单修复](archived/008-plan004-identity-closure.md) | auto-ui/PLAN-004身份闭包 | archived/r1；delivered 0261ae9，原路径verify_source通过；ledger auto-lang v149；清理回执见计划 |
| 011 | [2D完整玩法整链预算验证](archived/011-autographics-g2-full-loop-budget-feasibility.md) | AG独立研究 | archived/r2；两候选no_go_current_profile（33/32），交付c4143af；知识/ledger v145，完整M2未证实 |
| 012 | [公共音频与接受后一次播放](archived/012-autographics-public-audio-and-accepted-cues.md) | AG公共服务 | archived/r1；45case与完整fresh通过，公共音频交付；G12a内容另仓 |
| 013 | [公共HUD与共同呈现](archived/013-autographics-public-hud-and-presentation-state.md) | AG公共服务 | archived/r1；R2 pass；冻结定向门通过，交付8b1e799；SD/ledger auto-lang v152；清理回执见计划 |
| 014 | [UI/Man内部结构收口](archived/014-ui-man-structure-closure.md) | 语言拆分路线第二结构包，主改面UI、Man参与 | archived/r2，11/11；R1 pass（reviewed；三独立上下文源码重建，仅doc精度级发现当场修复）；交付d66627a（UI，rebase重写range-diff全等）/ auto-man 1eeac78 / auto-lang d5cfc79c1（SD-05/06），统一最终门全绿（UI 2960/2960、tu 866/0、ti 28/28；Man t/tcore/tc/ti全绿）；canonical specs三仓核验在案；014交付，007按原门推进；清理回执见计划 |
| 015 | [VM路由页动态加载与原生Blog闭环](archived/015-vm-route-page-dynamic-load.md) | BLOG-004消费前置 | archived/r2；交付df39593；native22/22，规范/ledger148；清理回执见计划 |
| 016 | [Node2D最小真实执行验证](archived/016-autographics-node2d-minimal-validation.md) | AG共同作者模型最小切片 | archived/r3；R1 needs_fix 11项→修复→同员R2 pass；交付932bd5f（实现9eb1d0e），gate全绿；SD node2d-pilot.md 沉淀本仓；清理回执见计划 |
| 017 | [完整G11/2d Node作者能力](archived/017-autographics-g11-2d-node-authoring.md) | 016后继/原G11二维兼容 | archived/r1；R1 needs_fix 4项→修复→同员R2 pass；交付9a8a5be（bf02061 rebase，range-diff全等），T-08门全绿；SD node2d-g11-authoring.md 沉淀本仓；清理回执见计划 |
| 018 | [Design52 D：UI编译配置收口](archived/018-ui-build-configuration-closure.md) | Design52 D；接受auto-lang/900与901交付 | archived/r1，8/8；R1 pass；交付968ac83（两轮rebase，range-diff 8处全等，ff-only零merge commit），canonical specs docs/specs/build/{ui-compilation-configuration,ui-test-selection}.md 在master；runtime语义等价+测试边界重构，无产品行为变更；014/007职责未并入；清理回执见计划 |
| 019 | [Node2D场景层级与走跳相机](archived/019-autographics-node2d-scenes-character-camera.md) | Gallery新作者形式首波引擎 | archived/r1，10/10；交付c93adb7，独立R2通过/冻结门/两Spec与清理收据齐；AG008已合并8a01a34并固定消费019，Gallery交付时迁移6/21；当前总进度见设计路线 |
| 020 | [有状态Node组件与局部事件](archived/020-autographics-stateful-node-components.md) | AG局部性共同基础 | archived/r1，10/10；R1 needs_fix 4项→修复（含R2/R3各1项）→受影响复核pass；交付16ddfa0（7提交rebase重写，range-diff 7/7全等），verifier 18组/flow 9/9/旧消费者门全绿；SD stateful-node-components.md 沉淀本仓；021/022/023硬等解除；清理回执见计划 |
| 021 | [Node二维segment/sweep查询](archived/021-autographics-node2d-queries.md) | W2a/G05-2d引擎 | archived/r1，10/10；R1 needs_fix 4项→修复→同评审者受影响复核pass（P3文本项R2闭环）；交付1bec52f（8提交rebase重写，range-diff 7/7全等），verify021 20组5产品/flow 11/11/verify020 18组全绿；SD node2d-queries.md 沉淀本仓；AG009可消费；清理回执见计划 |
| 022 | [Node精灵资源与帧动画](archived/022-autographics-node2d-sprites-and-frame-animation.md) | W2b/G09双入口引擎 | archived/r1，10/10；R1 needs_fix 5项→修复→同评审者re-review pass；交付2f45baa+c6aa63a（rebase over 023交付/024-025规划，受影响验证rebased态全绿：七verifier/flow 22行receipt/pilot 54/旧consumer 9/9），SD node2d-sprites-and-frame-animation.md sha f997bae6 沉淀本仓；原G09 18项oracle逐字全绿于sprites-2d链；清理回执见计划 |
| 023 | [Node二维声音与公共HUD](archived/023-autographics-node2d-audio-and-hud.md) | AG006 r2作者能力前置 | archived/r1，10/10；R1 needs_fix 3项P2（6新告警+SD计数笔误）→修复d125b6d→同评审者复核pass；交付32d7a81（13提交rebase重写，range-diff 13/13全等），统一门全绿（pilot 44/driver 45/旧flow 35/verifier 10组）；SD node2d-audio-and-hud.md 沉淀本仓；AG006 T-01硬门解除；清理回执见计划 |
| 024 | [3D声明/静态资源/组件基础](archived/024-autographics-node3d-foundation.md) | W3基础/G02与G03-3d引擎 | archived/r1，10/10；R1 needs_fix 4项（LICENSE常量/同名helper覆盖/投递负控/v-parent像素）→修复→同评审者re-review pass；交付64166db（rebase后range-diff全等，ff-only零merge commit），门禁= pilot 62/gates 8/driver flow 6/旧consumer 13+9+11+4/verify_plan024 29控制组/六冻结verifier全绿；SD node3d-foundation.md sha 9451cf0f 沉淀本仓；原G02五+G03/3d六义务逐项复验于新链；清理回执见计划 |
| 025 | [声音/HUD通用Node接线收口](archived/025-autographics-node-presentation-services.md) | 023有限game档的通用服务后继 | archived/r1，10/10；交付e9cc929、canonical/锁收口54899e9，独立final/落主smoke/归档清理齐；通用服务已交付，不自动重开AG006固定023内容 |
| 026 | [阅读引擎嵌入与定位回传探针](archived/026-reader-engine-embedding-and-locator-probe.md) | auto-reader/READER-006、coverage v3 后继 | archived/r1、流程10/10；Vue指定样本30/30，原生嵌入/装载/IPC已证，真实输入/IME/无障碍等未闭合；V-08/V-10未单列。研究归档不等于双端全门go，下一阶段先收口原生接缝 |
| 027 | [3D角色与运行相机Node接线](archived/027-autographics-node3d-character-and-runtime-camera.md) | W3运行能力/G07与G08-3d引擎 | archived/r1，10/10；交付f3dea0d，独立final/冻结/归档清理齐；SD node3d-character-and-runtime-camera.md sha95a86660；原24oracle保持，AG011/012可固定消费，不把引擎绿当内容交付 |
| 028 | [三维实例/触发/新局Node接线](archived/028-autographics-node3d-instances-triggers-and-rounds.md) | W3/G11-3d有限服务作者接线 | archived/r1，10/10；交付ebac1cd，独立final/冻结/归档清理齐；SD sha be4d9c15；25旧oracle保持，字符串/数值pair/本定义subject仍为有限边界，030补具名参数/跨组件接线 |
| 029 | [Reader原生输入链与必要接缝收口](archived/029-reader-native-input-and-surface-closure.md) | 026原生GAP与coverage v4后继 | archived/r1、12/12；双profile冻结exit0（vm 92记录/vue 34记录零非绿，N-01..12全绿+两端旧门28/28、27/27+R-05 22/22）；N-04配对协议、DPI窗口比例oracle、SD-01/02沉淀；独立review pass（AC-11，e7b09ea8），landing 65bb455f；026两项具名GAP闭合，残留边界见归档与native-input spec |
| 030 | [三维具名引用与跨组件接线收口](archived/030-autographics-node3d-symbolic-component-bindings.md) | 028作者收口/G11-3d前置 | archived/r1，10/10；交付804d7303、Spec SHA6ed0bf07/冻结/清理有记录；review原为同实现会话重建（非独立会话，历史记录保留）；2026-11-02经用户授权补录独立上下文final pass（独立reviewer绑定804d7303：range-diff两行全等/canonical 6ed0bf07三点等/verify --controls 32 checks复跑PASS/gates 5/5/flow 8/8/AC-01..06全pass/自选反例5条具名拒绝，收据在归档§9），AG013 T-02门已开启 |
| 031 | [主题作用域、原子发布、正式主题包与基础控件收口](archived/031-theme-scope-publication-and-package-closure.md) | 拆分后架构工作包A；接受007/910 | archived/r1，11/11；已交付（评审 pass @ b6c26186，ff-only 落地）；SD-01..05 + packages/themes 生效，003/010 双端迁移完成，后继033已交付，B1累计10例，余24应用；发行/生成输入差额接036，宿主接OS053 |
| 032 | [完整2D游戏组合与预算收口](archived/032-autographics-node2d-full-game-composition.md) | M2游戏优先/引擎线 | archived/r2；交付a8c04d22，独立final/落主/Spec/清理齐；原32内完整G2公共组合，AG014已固定消费并交付 |
| 033 | [剩余六个基础示例正式主题迁移](archived/033-basic-examples-theme-migration.md) | UI031后继B1六例 | archived/r1，9/9；实际交付d734f1fe、Spec/归档清理齐；复审记录同实现会话重构的来源限制见归档，非AG新计划前置 |
| 034 | [3D纹理资源与节点动画作者接线](archived/034-autographics-node3d-materials-and-animation.md) | 005/006/030新作者收口 | archived/r1，交付93eaa907、Spec gallery-node3d-textures-and-animation.md；AG015已消费。复审收据明确同实现会话复核，相关独立证据/持名hold不据归档视为已闭 |
| 035 | [3D声音/HUD与完整G3组合接线](archived/035-autographics-node3d-audio-hud-composition.md) | 034后继/公共三维音画 | archived/r1，交付5903839e（ff-only落主、7补丁range-diff等价、主smoke 26/26）；SD-01 canonical node3d-audio-hud-composition.md字节核d7272516。复审收据如实记录同实现会话final（判定从工件重建、五门独立重跑），同034先例不称独立上下文pass；D-04声学/走查hold随归档保留，D-05批量回归被阻具名移交（他会话主checkout WIP+缺批量门定义），不阻塞下游消费。AG016完整接线引擎前置实质解除，034相关证据核验仍归AG016计划内 |
| 036 | [正式主题包发行与生成输入收口](archived/036-official-theme-distribution-and-input-closure.md) | 031/033后继 | archived/r1，10/10；三仓落地/清理齐；原V04×2/V05a归语言930，Tauri R-6与vue-render渠道另归owner，不冒全部发行已绿 |
| 037 | [B2十二个业务示例主题迁移](archived/037-business-examples-theme-migration.md) | 031/033后继B2 | archived/r1；最终收据11/11、delivery0f90ec1b，头部仍7/11待owner对账；B1+B2累计22，原首红/复审来源及vue-render渠道待办按归档保留 |
| 038 | [B3专用示例主题支持面核验](archived/038-specialized-examples-theme-readiness.md) | B3有界研究 | archived/r1，8/8；十二例实测/具名前置已落Spec，研究不抵迁移；正式后继045/046/047 |
| 039 | [3D查询、动态组与二维标记Node接线](archived/039-autographics-node3d-queries-and-mixed-markers.md) | G05/3d新作者前置；021/024/030 | archived/r1，交付8f577a34（含复审finding R-1修复ff5d267d）；SD-01 canonical node3d-queries-and-mixed-markers.md已落。final收据如实记录同实现会话（判定从工件重建、pilot152/dialect103/gates7/flow8/verifier独立重跑全绿）；D-03 OS phase-14探针沿AG009持有、G05逐字OS迁移归AG017。AG017固定消费其实际交付，前置实质解除 |
| 040 | [Node双维编辑工程与项目化验收](archived/040-autographics-node-editor-projects.md) | G04纯场景/编辑副本与公共验收收口 | archived/r1，10/10；已交付fc82061c（ff-only落主；独立subagent上下文final pass绑定fc82061c）；SD-01 canonical node-editor-projects.md sha 1daa7111；editor-projects身份孪生入口（queries-3d同机制）+G04忠实双维夹具/冻结产品+driver项目化7门+verify_plan040全PASS+旧档字节冻结复核；AC-03 OS层15行D-02具名pending保持开放；清理回执见计划；AG018可固定消费实际交付 |
| 043 | [Node3D模型资源对象模板](archived/043-autographics-node3d-model-object-templates.md) | Node模板builtin限制后继 | 已交付并归档/清理；静态opaque模型模板与非solid/owner边界见实际收据，不自动升级旧游戏锁 |
| 044 | [Node源码定位与分层诊断](archived/044-autographics-node-source-diagnostics.md) | 多模块作者体验后继 | 已交付9bf9874a，canonical/归档清理齐；固定SDK无span时仍如实fallback |
| 041 | [组件与Store实例所有权收口](archived/041-component-and-store-instance-ownership.md) | Design47/S后继 | archived/r1，10/10；delivered da4485b4（ff-only 落主）；独立 final pass @cf087715；SD-01..04 canonical 落地（component-and-store-instances.md）；VM 实例分裂+store 每App context；13 base-red/边界如实记录 |
| 042 | [Reload/schema/effect有界核验](archived/042-reload-schema-and-effect-readiness.md) | Design47/R后继 | archived/r1，8/8；研究交付；实际原子多文件Reload后继056，坏源由语言940，浏览器隔离由057 |
| 045 | [媒体三Demo主题迁移](archived/045-media-demo-theme-migration.md) | 038实测后继 | archived/r1，9/9；019/020/030交付，TS1005既有红保留owner |
| 046 | [图像文件三Demo主题迁移](archived/046-image-and-file-demo-theme-migration.md) | 038实测后继 | archived/r1，9/9；三例及Web/Man接缝已落地清理 |
| 047 | [阅读编辑数据绘制六Demo主题迁移](archived/047-specialized-workbench-demo-theme-migration.md) | 038实测后继 | archived/r1；最终收据9/9、头6/9未同步；B3十二已迁、教学累计34；025 a2r既有红具名保留 |
| 048 | [基础UI Node与Auto事件](archived/048-age-node-basic-ui-and-auto-events.md) | AGE M2-10基础UI | 已交付cd1e161a，归档/清理；四类控件/Auto事件已支持；final为同实现会话，独立上下文复用核验归054/AG021 |
| 049 | [UI/2D/3D同应用组合](archived/049-age-ui-2d-3d-composition.md) | AGE M2-10混合切片 | 已交付b7f01267，归档/清理；root有限混合档，不支持组件区域/条件挂卸；同会话final限制保留，补齐归054 |
| 054 | [混合区域组件与生命周期](archived/054-age-mixed-regions-components-and-lifecycle.md) | M2/AG021公共接线 | 已交付2571556e（ff-only落主），归档/清理；v2组件区域/条件挂卸/活区域≤4/bool高槽修正在案；独立final pass（subagent上下文）；AG021按SD-01候选§2配方消费 |
| 055 | [M3俯视二维与容量可行性](archived/055-age-m3-topdown2d-feasibility-and-capacity.md) | M3首轮研究 | archived/r1；独立final pass；无地面原型bounded-go、铺地/角色35-credit组合no-go；canonical与清理见同号收据 |

当前AGE见[最后缺口与首轮预研](../design/autographics/m2-closure-and-m3-first-wave.md)：048/049已交付，但049的root有限支持不能关闭AG021原组件化/条件挂卸义务。M2主链为**054实际交付/独立核验→AG021 r2最终同版消费与M2-01..10必需门→M2结论**；019旧候选/holds保历史，Gallery22/22不是M2完成比例。020只是M2收口后更名维护，不是功能门。AG021原owner已记T-01/02准备完成、executing/r2/2-10；T-03等054真实交付，不追tip。

043/044均已交付；055与ag-examples/022可并行准备M3输入，AG022最终容量建议等055实际研究结果，正式M3产品能力不倒灌M2。本轮只规划，不建树/运行/接管实现。取号独占核主检出、归档及所有注册worktree的本仓合同：原counter050落后于已存在050..053，上批取054/055时推进至056；本批另路线已取056/057，本批取058/059推进060。不覆盖其它合同，未来新号仍重新核现场。

## 拆分路线下一批（2026-11-05）

| 主合同 | 状态与边界 |
|---|---|
| [052原生exe生成器](archived/052-rust-exe-codegen-fix-for-app-backs.md) | archived5/5、64aef780交付；OS054接正式修复继续组合 |
| [053宿主多API与栈修复](archived/053-desktop-host-multi-api-surface-and-stack-fix.md) | archived/r2，6/6；UI 9a94d568、lang 61207576b正式交付与清理完成 |
| [056原子多文件Reload](archived/056-atomic-multifile-reload-and-schema-lifecycle.md) | drafting/r1、0/8；坏源腿及最终交付接语言940，暂不实施 |
| [057 Vue真实双App/Store隔离](archived/057-vue-app-store-isolation-and-owner-lifecycle.md) | drafting/r1、0/7；接041/050/051，独立于完整Reload；暂不实施 |

设计见[坏源/原子Reload/浏览器实例第二批](../design/autoui/atomic-reload-and-live-isolation-stage-two.md)，总调度见[拆分路线v27](../../../auto-lang/docs/plans/reports/v06-extraction-execution-roadmap.md)。AGE的054/055另线，OS055另仓同号不混用；三新合同未运行测试或实施。

## 下一批及真实执行顺序（2026-11-05）

[全路线逐项状态](../design/autographics/plan-status-and-execution-order-2026-11-05.md)列全部本地AGE合同与交付来源，头部状态不能代真实完成。054已有唯一树/实现提交，头部drafting与执行记录不同步，按实施中未交付；不由本规划会话修改或提交其进度。055/AG022仍草案。

| 本仓号 | 计划 | 状态与硬门 |
|---|---|---|
| 058 | [俯视二维控制/查询/精灵组合](058-age-topdown2d-queries-and-sprites.md) | executing/r7/3-10；M2二维线/非阻挡可见地面；T-01..T-03完成（分离机制+32/33/40>32预算反例+GPU同Tick像素+新profile `autographics.topdown2d/1`30/121+scene/9 layer+render-only行表/fault 60，旧22 profile/10 unit零漂移）；T-04正常Node同源链：AV 阶段已真跑（pin `64e8380f4`；`tick_step` 40 Tick/每 Tick 32 credits/停位8.6/逐Tick oracle/预算 sticky；`7a1503b7`）＋**AV/GPU 同 Tick 像素预证**（34/35/36，质心vs投影≤1px、3.00px 排除晚帧、停8.6不穿；`ba85f33f`）；AC/A2R/GPU 全量待 W2/T-05，G1/G2 仍待981；预备/三臂 `b071634c`/`f6418120`；消费窗口`D-981-F32-CONSUMER-WINDOW`待回签；M1门已闭，原最低样本/预算保留 |
| 059 | [方向光/阴影作者链研究](archived/059-age-node3d-lighting-and-shadow-feasibility.md) | archived/r1/10-10；研究bounded-go：Auto标量绑定→真GPU；20轮研究Run/Stop及三路恢复；非正式Light API |

主链054→AG021→M2结论；研究055与AG022准备、059可并行；M3二维正式链055→AG022＋M2收口→058→ag-examples/023。020仅M2后维护更名。056/057已由其它UI路线占用，本批独占重核取058/059，counter060；后续重新核现场，不覆盖其合同。

## 拆分路线状态更新（2026-11-05，v27）

UI052已交付；UI053已archived/r2/6-6并完成清理。UI060（索引、iced桌面outproc输入/刷新及真实native API）仍executing/r1/2-6，扩围与续接记录为准，当前合同已恢复[主检出](archived/060-a2r-index-vm-semantics-and-desktop-outproc-input.md)；原owner继续执行，尚未正式交付。UI053/060分别为OS054的Vue/原生轨前置，不与OS060主题批次混用。UI056/057、语言940/942仍沿各自草案。

OS055现已归档11/11，真实系统事件及载体闭环完成，OS061已executing2/9。仅更新状态，不改任何实施合同或代行验收；AGE054/055/058/059与本线分别管理。

## 债务/候选

未立项的候选功能与债见 [debts.md](debts.md)（当前：DEBT-001 autoui MCP 批量动作）。

## 管理规则

- M5 第三批在 Spark 主检出按本仓 `master` 的取号簿独占取号，计数器与合同同交。按 [UI-292](#m5-ui) 在 Spark Linux ARM64 的独立分支、专树和材料目录工作。保留只读 C4 对照，单独复建主线工具，禁止改写冻结记录、借用其它专树或更改默认 RACE。
- UI 仅合回本仓 `master`。语言仓合流须以落地复核和登记为准，失败或回退时保留 C4 证据，暂停新工具采用。两仓各记实际版本与未验项。M5～M8 的 Windows/Aunix 验收及切换归 M8.5。

- 2026-10-31新规：新计划不写attachments（含md）；临时材料统一plan-artifacts/plan-NNN/<repo>/，merge前将必要摘要折入Plan并清理自有scope/构建中间物；仅具名未解决问题持有，旧specs.json只读。
- 本仓主检出`docs/plans/`持唯一活动合同、进度、复审和归档；归档目录以已交付001/002的实际约定为`archived/`（取号兼扫历史`archive/`，避免遗漏）。
- 取号只扫描本仓活动/归档的本地Plan；外仓历史来源、附件、重定向不计高水位。独占核`.next-id`和本地最大号后创建，禁止覆盖。
- 跨仓计划由主责任仓持一份合同，参与仓只留定位指引；旧auto-lang编号保留为来源，不再作为本地编号。
- 四阶段new/work/独立review/merge沿用；源码修改和构建在合同指定唯一worktree，Plan簿记在本仓主检出；禁止worktree链接，清理先guard。
- 001/002 已归档（002 交付 0ee5ad0）；变更相关测试/全量AG里程碑/OS自动化暂停等原政策保持。
- 旧Specs/设计的现有知识权威仍按Plan跨仓引用，本次没有批量复制历史知识。

r2文档原貌保留于本仓提交`6c7bcdccb08b6320e5920e704990ab6eaa515e41`；r1保留于auto-lang提交`a5d8a4fa8`。编号更正不重写这些历史。

用户批准按仓拆分（2026-10-29）：002仅auto-ui引擎/夹具/消费证据；[ag-examples/001](../../../age-examples/docs/plans/archived/001-autographics-gallery-runtime-objects.md)独立承接G11，硬等002实际交付。两份分别review/merge，无反向依赖。


2026-11-05 UI055研究已交付：当前结论见[canonical可行性与容量](../specs/auto-graphics/topdown2d-feasibility.md)及[同号归档](archived/055-age-m3-topdown2d-feasibility-and-capacity.md)；055的旧规划状态由实际研究收据替代。AG022/058继续按其自身合同和已交付前置推进。


## RQ完整功能子路线（11-05历史立项；11-11交付状态校正）

以[子路线](../design/autoui/renderqueue-refactoring-roadmap.md)为准；不重开683/690历史交付，不把未来ACE/AGE设为当前前置。

- [061保真合同与可行性](archived/061-rq-fidelity-contract-and-feasibility.md)：archived r3，6/6，交付3efe4538。
- [062无损绘制与资源](archived/062-rq-lossless-rendering-and-resource-parity.md)：archived r5，7/7，交付cae1632e。
- [063运行与输入](archived/063-rq-vm-rust-runtime-and-input-parity.md)：archived r4，7/7，交付96236725。
- [OS063双Host装配](../../../auto-os/docs/plans/archive/063-rq-dual-host-assembly-and-parity.md)：实际阶段以同号归档收据为准；OS062 Linux平台准入保原合同。

2026-11-05 r2：四份合同补P-01～04性能机制、M-01～08 direct对比指标及AC-07/V-05～08；先基线后冻结预算，本轮不实施、不测量，任务数不变。

2026-11-05 r3：四RQ草案范围/依赖复核，增加V-09接口兼容负控；绘图、运行、产品六格分层，明确UI060/OS062去重和OS063的UI策略接线。启动条件见[子路线§7](../design/autoui/renderqueue-refactoring-roadmap.md)；不实施、不更改在途合同。
