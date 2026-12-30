# M3 W2 · Linux 受检桌面与应用交付

2026-12-16，设计 r1。已冻结的目标与依据见 [UI-249 入口决策](../../specs/runtime/linux-entry-and-packaging-decision.md)、[首发范围](../../../../auto-os/docs/specs/release/m3-release-app-scope.md)、[Design 78 §7](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#m3-aunix)。下文描述 W2 待实现的设计，新增参数和字段在生产、消费双方共同验证前均为提案。跨仓排期见 [W2 路线](../../../../auto-lang/docs/design/strategy/v06-m3-wave2.md)，本仓进度见[计划管理](../../plans/README.md)。

## 1. 两种执行方式，共用业务预期

开发者用 AV 修改和重跑 Auto 工程。产品安装预编译的 ACE A2R 应用，第一次启动也不需要源码、Cargo 或 rustc。两者使用同一应用的声明、界面和事件规则。首个样本取 [最小 Node Counter](../../../examples/ui/ace-node-counter/src/front/app.at) 观察状态和实例隔离，再取 [002-counter](../../../examples/ui/002-counter/src/front/app.at) 验证实际显示、快捷键和主题。最小样本的文本是固定的 Counter，不能据它认领可见计数。Notes 由 W3 验真实数据和服务。

| 路径 | 面向使用者的入口 | 从输入追到呈现 |
|---|---|---|
| AV 独立窗 | `auto run -r av` | 受检工程 → AV 会话 → 本地 Iced 窗口，真实输入改变模型并刷新 |
| AV 独立 RQ | 提议 Linux 专用 `auto run -r av --av-window rq` | 同一 AV 会话 → 受检客户端 → 独立 RQHost。宿主转发输入，客户端持有业务状态 |
| A2R 独立窗 | `bin/<app> --render-mode independent` | 已核验的应用 ELF 执行受检事件，自己持窗 |
| A2R 独立 RQ | `bin/<app> --render-mode rq` | 同一个 ELF 持有业务、布局和命中，向独立 RQHost 提交绘制指令 |

现行 `auto run -r av/rs -q` 仍须拒绝。新选项只给 Linux 的 AV，缺省使用独立窗。其他引擎、平台、未知值、重复参数或与 `-q` 混用，均在启动前拒绝。整包二进制自己的 `-q` 仍按已有参数合同处理。独立 RQHost 负责系统原生窗口，桌面会话 broker 的嵌载入口单列。前后端采用进程内服务还是分离服务，与窗口选择相互独立。

## 2. 组件和写入责任

| 工作 | 本仓负责 | 交给谁 |
|---|---|---|
| [B02 / UI-250（已归档）](../../plans/archive/250-m3-linux-av-window.md) | 工具接收 B05 转发的窗口选择，建立 AV 会话和 ui980，独立窗处理输入。RQ 分支交出会话、首帧与事件回送能力，不先打开本地窗 | B04 接 RQ 客户端，B05 核参数，B06 补中文与系统服务 |
| [B03 / UI-251（已归档）](../../plans/archive/251-m3-a2r-linux-app-package.md) | 构建期生成受检业务、视图和所需服务，交叉链接整包并输出清单。动态 guest 独立对照 | B05 读取清单，B04 接同一包的 RQ 请求，D04 纳入镜像 |
| [B04 / UI-252（已归档）](../../plans/archive/252-m3-unix-rqhost.md) | Unix 传输、共享映射、客户端、独立 RQHost、生命周期（见 [rq-execution-input-and-host-services.md](../../specs/runtime/rq-execution-input-and-host-services.md) §7） | B07 复核公开入口，C02/C03 逐格验产品 |
| B05 / AutoOS、AutoMan | 在对应仓实现 CLI 解析、转发、包选择、验证和桌面启动。工具参数通过受检运行请求传递，不从旧环境推断 | 接 B03 实包和 D01 安装机后正式验证 |

B02 独占 `run_vm.rs`、工具特性、`ace_node_desktop.rs` 中窗口与 AV 接线。B03 独占 `rust_ui.rs` 与 `ace_a2r_guest.rs`。B04 独占 `desktop_protocol` 的连接、传输和宿主。B04 在 `client_entry.rs` 提供可被 B02 调用的客户端适配，约定会话代次、窗口身份、首帧、输入回送、停止和错误。B02 在调用端接入，B03 对接已生成的原生客户端。若 B03 对照需要同改 `ace_node_desktop.rs`，由 B02 先交回该文件，再由 B03 单独改 guest 部分，按采用版本复验。各自新增独立测试与规范文件，公共注册文件按同样方式串行。缺少依赖的阶段可以用局部测试验证约定，联调前必须换成真实实现。

## 3. 预编译及交付身份

[通用 Rust 生成入口](../../../crates/auto-ui-tools/src/rust_ui.rs)提供工程装配与窗口能力。受检 A2R 还需证明事件处理器来自 ACE 的受检输入。B03 从实际绑定的组件事件程序、包依赖图与检查结果追到 Rust 发射、链接单元和目标 ELF 内的调用。若当前生成器只覆盖视图或使用另一套业务实现，先补受检发射到应用的连接。保留原工程和独立预期。按动作核处理器、实例、状态变化、呈现和实际服务，不能用总调用数、引擎名、Rust 窗口或相同画面代替。开发对照可用 `a2r.mod/1` 动态模块，目标机产品包不依赖它。

### B03 → B05 包清单提案

`package-manifest.json` 位于包根。B03 生产、B05 消费。双方先用同一份合法样本和逐字段错误样本确定解释，随后将稳定定义沉淀到 B03 的规范。扩展既有 B01 七字段时同步验证两端，旧包不按新版本猜测。

| 字段 | 约定 |
|---|---|
| `schema`、`engine` | `auto.app/1`、`a2r`。不认识的版本和执行方式明确拒绝 |
| `app_id`、`entry` | 冻结的应用 ID，包内相对路径 `bin/<app>`。实际入口限该包内，应用、菜单和清单相互核对 |
| `source_sha256`、`elf_sha256` | 小写 64 位十六进制。分别绑定构建使用的有序源码输入清单原始字节和最终执行的 ELF 字节。记录输入清单的每项逻辑路径与文件摘要，以固定序列化结果复算 |
| `arch`、`abi` | `x86_64`、`x86_64-unknown-linux-gnu.2.42`。核实际 ELF 类型、加载器与依赖。Rust 目标为 `x86_64-unknown-linux-gnu`，Zig 链接目标为 `x86_64-linux-gnu.2.42` |
| `render_modes`、`services` | 支持模式的字符串数组，Counter 为 `["independent","rq"]`。服务 ID 字符串数组，无服务时为空数组。两者均不得重复 |

构建侧保存源码清单、依赖锁、工具版本、目标、受检单元到生成物的映射。独立发布清单绑定包清单、源码身份、资源、服务和包装脚本。若 Nix 调整 ELF，最终打包必须重算实际 ELF 摘要并重新绑定发布身份。启动端从已核定的发布来源取预期，核验清单和实际文件后才执行。对照同一份可改写包中的两个哈希无法证明来源。保留发行仓已采用的签名和信任机制，摘要不等同于签名，S3 签名分发另案。

失败时仅清理本次暂存，旧可用包仍可由原入口打开。安装目录只读，用户配置及数据分别归 `$XDG_CONFIG_HOME/autoos/<app_id>` 和 `$XDG_DATA_HOME/autoos/<app_id>`。独立 RQ 的会话、端点和映射只进 `$XDG_RUNTIME_DIR/autoos-rq`。开发 guest 的实例副本与传输目录分开，按实例清退。

## 4. 生命周期与验收

AV 与整包各自持有业务状态。RQ 客户端建立代次后提交指令和所需资源，宿主在窗口与实例匹配后回送真实输入。调整尺寸后应用按新几何重新布局。新代次不接受旧输入。最后一个持有者退出后，已不用的资源、映射与会话端点释放。一个应用关闭不应使其他窗口退出。宿主丢失时客户端按 EOF 关闭，重启时建立新会话。

Windows 只做交叉构建和适用的 Windows 回归。专用 Aunix x86-64、COSMIC/Wayland 实跑，关掉本次进程的 X11 回退，记录运行库来源、装载结果、目标进程与真实输入。单元事件与脚本只证明受控执行，不替代真实键鼠。四格联合验收在 B07，各计划负责自己的生产和消费入口。A2R 首包可以先交 B05，之后按采用版本核验，未跑的对照另列。AC 桌面路径归 B10 调查，系统安装回滚归 D 线。

<a id="m35-ui"></a>

## 5. M3.5 · Spark 开发与 Aunix 发行配置

2026-12-17 · 追加设计，原 W2 交付记录保留。[Design 83 §5](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui)与 [S2 路线](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#later)采用两个 Linux 配置。第一份执行合同见 [UI-263](../../plans/archive/263-m35-spark-x11-and-wayland-profiles.md)。

| 场景 | 构建与运行 | 验收 |
|---|---|---|
| Spark 开发 | ARM64 Ubuntu 系原生构建。开发配置支持 X11 与 Wayland | 核实际使用协议、事件处理者、GPU 或软件回退。先跑 Rust 小窗，再接受检 AV 和真实 A2R |
| Aunix 发行 | x86-64 GNU，维持纯 Wayland。保留 Windows 制备，按 [X1～X4](#m35-cross) 验 Spark 候选 | 保留 [153 合同 §11](../../specs/runtime/rq-fidelity-contract.md) 的特性闭包、会话拒绝和实机控制。不能用 X11 结果关闭 Wayland 项 |
| Windows | 原桌面与打包流程 | 不新增默认的 Linux 运行、构建机假设或系统依赖 |

用户报告 X11 已启用。先核补丁和 Cargo 实际解析结果，优先复用。开发特性应显式可选，避免依赖特性合并影响发行包。独立构建、缓存和清单按配置区分。现有规范中的 Linux 纯 Wayland 约束在开发配置完成验收后具体限定为 Aunix 发行配置，生产路径仍须原门禁。

UI-261 继续完成 B06。S2b～e 接入受检开发与实包，按独立窗和独立 RQHost 分别验证 Counter、Notes。S5 按应用清单扩大 Linux 开发面。输入法、剪贴板、焦点、文件对话框和图形设备的差异按运行环境回流。Aunix 保留首包、关键接口变更、每批集成及最终安装验收。

<a id="m35-cross"></a>

## 6. M3.5 · 提前验证 Spark 到 Aunix 的交叉制备

2026-12-18 · [联合排期](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#cross)与[执行指南](../../../../auto-lang/docs/guides/m35-spark-execution.md#cross)约定共享参数和输入身份。与 UI-263 的 X11 开发配置并行。Spark 负责在 ARM64 原生执行工具并生产 x86-64 GNU 发行候选，Aunix 继续验纯 Wayland、装载和真实业务。当前 Windows 入口保持可用。

| 负责人 | 可独立起步 | 交给下一案的条件 |
|---|---|---|
| [Lang-1389 · X0](../../../../auto-lang/docs/plans/archive/1389-m35-spark-aunix-transfer.md) | Spark 经 [C 开发通道](../../../../auto-lang/docs/guides/m35-spark-execution.md#dev-tunnel)自主上传和回收，Aunix 执行 | 命令行样本已验。正式交付主用 B 由来宾拉取，备用 A 由 Windows 显式 `scp -3` 中转。另核 SDK 回传和结果 |
| [Lang-1386 · X1](../../../../auto-lang/docs/plans/archive/1386-m35-spark-cross-toolchain.md) | Rust、C、C++ 与混合样本 | 本机目标工具可调用，能拒绝错误架构。交 X2～X4 同一套接口 |
| [UI-264 · X2](../../plans/archive/264-m35-aunix-sdk-sysroot.md) | 核 Aunix 代际、开发头和运行库 | SDK 可离线重建、验摘要与目标链接。先交校验模块，再向 X4 移交原工具准备脚本 |
| [UI-265 · X3](../../plans/archive/265-m35-spark-counter-cross-package.md) | 冻结 Counter 原版、变体与 Windows 基准 | 受检发射器在 ARM64 实跑。用 X1、X2 生成两包，在 Aunix 验独立窗、独立 RQ、错误包和失败保旧 |
| [UI-266 · X4](../../plans/archive/266-m35-spark-batch-cross-delivery.md) | 核工具与真实 Notes 依赖 | 普通及受检工具、AutoMan core、预制 ui980、Counter 和 Notes 可组合交接。任一必做项缺失保留旧批次 |

**三机交付**　按 [X0 指南](../../../../auto-lang/docs/guides/m35-spark-execution.md#transfer)选择指定来宾。X2 可反向传输已批准的来源材料，单独核 Spark 收件权限。X3、X4 的开发验证可从 Spark 执行 `ssh aunix`，先核候选摘要和 x86-64 目标。Spark 只做 SSH 非图形核验。GUI 由 Windows 侧在来宾真实 Wayland 会话完成。C 的命令退出码不能替代窗口、输入和恢复验证。正式 B/A 交付各自记录。换路时沿用原构建与独立摘要。错来宾或错件拒收。两路都须保留 OS-099 与产品自身校验。

**脚本分工**　X2 先管 `prepare_autoui_linux.py` 的 SDK 部分，X4 接手其余工具构建，X3 管 `build_aunix_a2r_package.py`。新路径复用一套目标包装和 SDK 校验。首轮增加显式选项，保留原 Windows 参数与 OS-099 消费格式。宿主工具的 Cargo 特性和运行环境单独核查。用目标参数构建 ELF 后，按实际文件校验 ABI、依赖、清单和内容。不能仅按可执行文件名或旧 target 缓存命中。

**候选与采用**　X3、X4 使用隔离目录和独立发布凭据，失败时旧版本仍可打开。B07、C03 继续负责 Notes 的产品支持。工作可先到工具和服务样本，整批仍须真应用。S2c 验 ARM64 本机开发包，S4e 验 Nix 包装、身份重绑、系统安装、切换和恢复。各自签收，不因 Spark 能出包就更改发行默认值。

<a id="m35-native"></a>

## 7. M3.5 第二批 · Spark 原生 AV 与 A2R

[主路线](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#batch2) · [设计 83](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui-native)。两案均由 Spark 主办，采用 UI-263 实际开发特性。远端执行记录中的 `linux-x11` 需在采用提交上核对，不能把开窗记录当成已完成键鼠验收。

### 7.1 [UI-272](../../plans/archive/272-m35-spark-av-window-and-rqhost.md) 受检 AV

使用同版 AutoMan 和 auto-ui-tool 的受检桌面路径。独立窗口核本地事件，RQ 另核呈现进程、真实连接、输入回送、会话代次和断开清理。AutoMan 的 core 形态不能作为 `auto rqhost` 守护进程。优先使用具备 ui-extra 和 X11 的同版宿主。进程内 provider 和独立呈现宿主可共存，两种身份分别留证。

### 7.2 [UI-271](../../plans/archive/271-m35-spark-a2r-native-package.md) 开发整包（已归档）

拓展受检 A2R 整包的显式输出目标，开发构建让生成的 Rust 工程直接选 X11 开发特性。验证 ARM64 ELF、用途、应用身份、资源、独立发布预期和启动模式。优先复用实际已有的公开开发入口，缺失时由 UI 工具提供独立的开发启动命令，不改 OS-099 的 x86 安装规则。开发件与 x86 发行件互换必须在创建业务进程前被拒绝。失败时上一版可重开。

UI-272 负责宿主，UI-271 负责目标表示与验包，UI-265 负责交叉脚本。UI-261 的输入业务与 UI-263 的桌面配置保持原责任。两种后端都用真实 002-counter 和独立 RQHost，真实桌面操作错开。S2d 复核同版四格，S2e 接 Notes。

<a id="spark-first-ui"></a>

## 8. Spark First · 普通 UI 研发（2026-12-19）

按 [Design 83](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#spark-first) 和 [D5 · UI-275](../../plans/archive/275-m35-spark-first-ui-components.md) 分派。新组件、业务状态、绑定、DSL、主题和布局默认在 Spark 原生开发。UI-263 管开发与发行特性，UI-272 管受检 AV 两种窗口和 RQHost，UI-271 管 A2R 开发包，UI-265/266 管 x86 包。D5 用它们验证一次真实应用修改，输出可复用的开发与回退步骤，不重复建设宿主。

| 变化 | Spark 开发反馈 | 对端最早验收点 |
|---|---|---|
| 状态、视图、绑定、消息、主题 | 纯业务断言 → 受检执行 → X11 真实事件及绘制 → 修改后重建和恢复 | W3a 同版核 Windows 业务、焦点与显示。W3b 在真实 Aunix 核 Wayland |
| 共享渲染、事件协议、可访问性、GPU | 同版独立窗口和必要的 RQHost，记录进程、设备、比例、软件回退与重开 | 公共接口变化时登记两端影响，W3a/b 可各自提前验证高风险样本 |
| IME、剪贴板、拖放、字体/DPI、对话框、系统托盘及通知 | 按功能端提供真实输入和平台事件，分别记录不适用项 | 按实现职责实测，普通兼容性分别交 W3a/b。Win32 接口由 Windows 主办，Wayland 协议与 NixOS 集成由 Aunix 承接 |
| 包、安装与恢复 | Spark 验 ARM64 开发包及交叉制备 | 按 X 和 OS 原清单在 x86-64 验装载与恢复。Windows 安装另验 |

从 M3 到 M13，普通案完成 Spark 本机验证、反控和可重建交接即可独立复审归档，无需逐案交叉构建、来宾 SSH 或 Windows 同步。M3.5 的 [W3a](../../plans/archive/278-m35-windows-ui-desktop-acceptance.md) 与 [W3b](../../../../auto-os/docs/plans/archive/102-m35-aunix-wayland-acceptance.md) 分别核 Windows 本机与 Aunix x64。M4～M8 在 Spark 独立签收，AACE 平台验证统一放到 M8.5。M9～M13 仍分别并入 Mx-W 和 Mx-A。已知回归和平台专属实现由原责任方解决。

<a id="local-wayland"></a>

### 8.1 本地窗口和来宾的证据范围

- [UI-279 · L1](../../plans/archive/279-m35-spark-nested-weston.md) 已在 Spark 解锁的 X11 会话验证[嵌套 Weston](../../guides/spark-weston.md)。仅合成器使用上层 X11，客户端移除 DISPLAY，连接本轮 Wayland socket。AV 独立窗和 RQHost 已核表面、协议输入、业务、错误连接和恢复。只签 Pixman + tiny-skia 软件路径。
- [OS-103 · L2](../../../../auto-os/docs/plans/archive/103-m35-aunix-arm64-kvm-feasibility.md) 已在 Spark 验证 ARM64 KVM 来宾的 COSMIC 原生 Wayland。原 Counter 需要进程级补充 Wayland 和 libxkbcommon 库路径，实测 llvmpipe 软件渲染。见[复现指南](../../../../auto-os/docs/guides/aunix-arm64-kvm.md)。
- L2 只覆盖单应用诊断，未验硬件加速。UI-277 的 X11 四格不因 L1 重跑。AACE 迁移时按 M8.5-B 使用独立的 Aunix ARM64 KVM 验证，M8.5-D 在 Windows VMware 的 x64 来宾集中核 ELF、加载、输入、安装和恢复。

首个试点固定 [002-counter](../../../examples/ui/002-counter/src/front/app.at) 的主题、明暗、计数和重置。对照同一变体的真实输入、业务值、可见标签、主题选择与重新布局；不同字体和 DPI 不要求整窗像素相同。无头结果、Rust 示例、单次开窗和截图都不能独立证明业务进入受检 Auto。没有桌面时保留待验项，C 开发通道可传包和回收结果，GUI 必须绑定已授权的真实会话。按组件记录最后可用命令和版本，回退只影响未通过的路径。

[Counter 迭代操作表](../../guides/counter-iteration.md)给出 Git 原字节试件、受检 AV、A2R 生成与验包、跨机回签及回退命令。UI-275 在 Spark X11 核过 A/B/恢复 A 的独立窗口，以及 B 的独立 RQHost。内联 + 可改成加 2，↑ 仍加 1，换肤与重置互不覆盖。两端按控件实际位置命中，AV 和生成窗口的水平位置及行内间距存在差异。

受检 AV 的单文件根可用模型字符串字段选主题族，用布尔字段在 light、dark 字面量之间切换。渲染前按[主题发布约定](../../specs/ui/theme-scope-and-publication.md)在窗口作用域一次发布。生成的 A2R 先注册嵌入目录再初始化组件，并用语义背景铺满根画布。开发者应同时核业务值、文字和背景，防止状态已变而画面仍用旧主题。

Windows 在原生 175% 和 96 DPI 兼容模式验证了相同动作，原生 100% 显示器留给 W3。Aunix x86-64 在 150% 的 COSMIC Wayland 验过三轮独立窗和重开，按钮经控件路径，方向键经合成器。Notes 由 S2e 验收。

### 8.2 Spark 原生 Counter 四格

[UI-277 · S2d](../../plans/archive/277-m35-spark-counter-four-modes.md) 已在同一 Spark X11 登录完成 AV 和 A2R 的独立窗、独立 RQHost 三轮共 12 项。四组双开均核关一留一、重开归零。两种 RQ 均核缺宿主拒绝、两客户断连和同名新代恢复。按[核验指南](../../guides/spark-counter-matrix.md)绑定源、包、进程、窗主和实际标签。实包制备须留意同名生成工程命中上一轮缓存。Windows 原生及 Aunix x64 Wayland 仍由 W3a、W3b 按采用版本验收。

<a id="joint-m4-m13-ui"></a>

## 9. 联合 M4～M13 的 UI 工作

**2026-12-25 · [联合里程碑分工](../../../../auto-lang/docs/design/strategy/v06-m4-m13-platforms.md#stage)。** 以下 M4 指 v0.6 前端统一，AGE 历史分期与 M3.5 交付不变。M4～M8 只在 Spark Linux ARM64 开发、验证和签收。用本机 X11 和适用的嵌套 Wayland 覆盖真实窗口，不依赖来宾、Windows、逐计划 Git 回签或 x64 包。Windows 产品保持 Rust ACE，UI 的 AACE 接入用显式选择，保留原入口。计划号由 Spark 主检出分配。

| 接手点 | Spark 实施及本机验收 | 后续交付 |
|---|---|---|
| M4 · 已交付 [UI-289 · LSP](../../plans/archive/289-m4-aace-lsp-project-diagnostics.md) | 显式环境配置接入 [1440 一期](../../../../auto-lang/docs/plans/archive/1440-m4-aace-project-check.md) 的 `m4-project-check`（实现 `b59daa2b`，生成包身份 `265a2676…85107`）。真实 `auto-lsp` 进程验未保存的跨文件编辑、URI、UTF-16/CRLF/emoji/EOF、修复清空、失败保旧、迟到拒收、取消/回收与私有快照清理；默认 RACE 路径保持，配置错误不静默回退 | 交工具、生成包身份与发布结果，见[报告](../../reports/plan-289.md) · [复审](../../reviews/plan-289.md)。1454 C4 已补事件样本；Windows 专属 `lsp_ace_diagnostics_971`/`lsp_cli_roundtrip_971` 与 IDE 实机操作归 M8.5-C，未验 |
| M4 · 已交付 [UI-290 · AGE 会话](../../plans/archive/290-m4-aace-age-checked-events.md) | 实现 `9e8b5db7`（`auto-ui/master`），AACE 工具 `auto-lang@80670887db`。Spark Linux ARM64 实测 Counter `(7,7) → (12,5)`、多实例与组件定向隔离、坏编辑保旧和修复后拒收旧事件；默认 RACE 路径不变 | [报告](../../reports/plan-290.md)、[复审](../../reviews/plan-290.md)、SD-01 [`age-checked-events.md`](../../specs/runtime/age-checked-events.md)。未验：无参发送前置检查、Windows/Aunix。1454 已复验 Spark 适用项 |
| M4 · 已交付 [UI-291 · 组件编译](../../plans/archive/291-m4-aace-component-event-arguments.md) | 实现 `e5e897d2`（修复 `5edaca1e`，`auto-ui/master`），AACE 工具 `auto-lang@80670887db`，UI 构建依赖 `auto-lang@86254dedd7`。生产方直接检查 `widget` 原文；显式启用后 `RustGenerator` 按作者区间绑定 1450 受检实参并发射，闭包与直消息共用同一份事实。Spark Linux ARM64 上生成组件真实编译运行，核 `SelectDay(str, int)` 顺序、条件分支、具名输入、索引与循环变量、求值一次；错类型、实参数、未知名、未知消息、复合字符串与错源均带原文区间拒绝且不发布；默认路径逐字不变 | [报告](../../reports/plan-291.md)、[复审](../../reviews/plan-291.md)、SD-01 [`native-codegen-semantics.md`](../../specs/runtime/native-codegen-semantics.md)。未验：真实窗口渲染（无头替身）、视图层 `for` 循环变量（生产方 `bind.unresolved`）、闭包槽 `$event`、Windows/Aunix。1454 已复验 Spark 适用项 |
| M5 第三批 · 已交付 [UI-292 · LSP 组件回归](../../plans/archive/292-m5-aace-lsp-component-diagnostics.md) | 实现 `a7d27487`（`auto-ui/master`），AACE 工具 `auto-lang@7f98e9c2a6`（与 C4 `a62544e3e8` 身份逐字节一致）。新增 `m5_aace_component_diagnostics.rs`（7/7，单测均 ≤8.022s）与 `tests/support/mod.rs`，保留 `m4_aace_diagnostics` 10/10 与默认 RACE；覆盖 `SelectDay(str, int)` 错序双实参 UTF-16 `(3,42)–(3,44)`/`(3,46)–(3,48)`、修复清空、配置拒绝保旧与双干净目录复建 | [报告](../../reports/plan-292.md)、[复审](../../reviews/plan-292.md)，无 SD 项。交 1462 补单次 LSP 对照；持有会话（`M5PS/1`）、AGE/组件联验归 1462，Windows/Aunix 与 IDE 实机归 M8.5 |
| [M6 B6 · 已交付（3/3 已归档）](#m6-ui) | 已交付 [UI-294 · LSP 长驻会话](../../plans/archive/294-m6-aace-lsp-session.md)（`b3eedafd`/`086609e8`，8/8）、[UI-295 · AGE 已发布 ABC 与许可](../../plans/archive/295-m6-aace-age-session.md)（`f72ba22f`，8/8）与 [UI-296 · 组件跨代生成与保旧](../../plans/archive/296-m6-aace-component-session.md)（`5abf779e`/`12ed7d32`，8/8 `<=8.68s` + `M4` 10/10 + `compiler` 1231/1231，语言仓 `auto-lang@692c796e74`） | 三宿主采用证据已交语言仓 SVC-14 与 C2/C3 联合复验；Windows/Aunix 与真实 IDE/真窗实机归 M8.5 |
| M7～M8 | 在脱离旧前端的候选中重建组件和应用，验证 AAC、AAV、AA2R、RQHost、IDE、SDK 及 ARM64 开发包，核安装与恢复 | 交 AACE 独立构建及恢复清单，产品默认继续用 RACE |
| [M8.5](../../../../auto-lang/docs/design/strategy/v06-m4-m13-platforms.md#m85) | A 在 Spark 做双轨比较，B 在 [KVM ARM64 来宾](../../../../auto-os/docs/design/strategy/aace-m85-delivery.md) 核 COSMIC Wayland、服务与恢复。两站通过后统一交 Windows | C 核 Windows 本机 IDE、MSVC、原生窗口、输入和安装回滚。D 在 VMware Aunix x64 复验系统包、输入法、服务、重启和用户数据。E 联签后切默认，复验回退再退役旧桥与日常 RACE 依赖 |
| M9、M10 | 用带约束组件和受控生成验证诊断与失效。生成代码仍走共享检查 | 在两个 AMD64 系统各核运行时选用的目标资源，检查未误用 ARM64 缓存 |
| M11、M12、M13 | 依次重放挂起后关窗、工作线程通知 UI、宿主失联及重连。核对象释放和资源回收 | Windows 核本机消息与线程亲和，Aunix 核 Wayland 事件与进程恢复。原 RQ 协议按实际接入范围复验 |

桌面 Release 的后续工作见[静态宿主与实现替换](#desktop-parity)和[界面侧路线](desktop-release-roadmap.md)。

### M4 三案的开工与交付

2026-12-24 · Spark [UI 计划簿](../../plans/README.md#m4-ui)中 3/3 已归档。UI-290 已复审合回 UI 主线（`9e8b5db7`），UI-291 已复审合回（实现 `e5e897d2`），生产默认 RACE。

**UI-289 已交付（2026-12-24）。** 实现 `b59daa2b`，复审 [plan-289](../../reviews/plan-289.md)，交付报告 [plan-289](../../reports/plan-289.md)，归档 [PLAN-289](../../plans/archive/289-m4-aace-lsp-project-diagnostics.md)。显式四环境配置把 `m4-project-check` 接到真实 `auto-lsp`，生成版输入取 1440 一期 `aace-dev@68a8f25d8` 的准备包（身份 `265a267636d6e39b32530e4b8870ba56e8d0f60aa6ad5497ee6cd58572185107`）；Spark Linux ARM64 真实进程通过未保存依赖编辑、UTF-16/CRLF/emoji/EOF、修复清空、失败保旧、迟到拒收、超时/取消/关服回收与快照清理，声明索引、补全与默认 RACE 路径保留。未验：Windows/Aunix 原生接入、真实 IDE、1432 后的受检事件样本，交 M8.5-C 与 M4 冻结后续，不代签联合里程碑。

**事件交接。** 语言仓 1449～1453 已归档。两案 AACE 工具取自 `auto-lang@80670887db`，Parser 为 `c72274ca`。UI-291 的 UI 构建另用 `auto-lang@86254dedd7`，分别记录两侧身份。按 [1449](../../../../auto-lang/docs/reports/plan-1449.md) 和 [1450](../../../../auto-lang/docs/reports/plan-1450.md) 的交付说明独立制备工具，在测试工程外复现来源身份、代际、受检结果与错误位置。UI-290 已交付真实会话采用（`auto-ui/master@9e8b5db7`）。UI-291 已交付编译后组件的发射与运行（`auto-ui/master`，实现 `e5e897d2`）。

**UI-291 已交付（2026-12-25）。** 实现 `e5e897d2`，修复 `5edaca1e`，复审 [plan-291](../../reviews/plan-291.md)，交付报告 [plan-291](../../reports/plan-291.md)，归档 [PLAN-291](../../plans/archive/291-m4-aace-component-event-arguments.md)。生产方可直接检查 `widget` 原文；显式启用后带实参的事件发送按作者字节区间绑定 1450 受检结果再发射，未绑定、错源或无法表示时整次生成失败并带代码、阶段与区间，不回退字符串路径。真实生产方下 10 例通过，新例单独最长 5.8s；默认路径无生产调用方启用，逐字不变。未验：真实窗口渲染、视图层 `for` 循环变量、闭包槽 `$event`、处理器体语句、Windows/Aunix，交 1454 与 M8.5，不代签联合里程碑。

**联合签收。** 语言仓 [1454 r3](../../../../auto-lang/docs/reports/plan-1454.md) 已在 C4 复验三类宿主，包含 UI-289 的事件诊断。UI 实际采用提交 `5edaca1e`。保留各案报告中的历史限制。语言仓 [1455](../../../../auto-lang/docs/design/strategy/v06-m4-delivery-roadmap.md#mainline) 已完成主线合流，`master@67eb8bdc2d` 已生效。M4 已归档 25/25。

<a id="m5-lsp"></a>

### M5 第三批 · 单次检查下的 LSP 组件事件诊断

[UI-292](../../plans/archive/292-m5-aace-lsp-component-diagnostics.md) · **P1 · 已归档 6/6**（实现 `a7d27487`，复审 [plan-292](../../reviews/plan-292.md)，报告 [plan-292](../../reports/plan-292.md)，无 SD 项）· [三仓排期](../../../../auto-lang/docs/design/strategy/v06-m5-delivery-roadmap.md#third)。1454 的探针随临时证据清理后，本案已将可复建回归固化至 `crates/auto-lsp/tests/m5_aace_component_diagnostics.rs`（7 例）并等价抽取 `tests/support/mod.rs`，保留 UI-289 的[诊断契约](../../specs/runtime/aace-lsp-diagnostics.md)、原有 10 例和默认 RACE 路径。

1. **已验来源与复建。** 在 UI `master@0061b4b9` 独立专树实施，同级只读依赖 `auto-lang@7f98e9c2a6`、`auto-parser@c72274ca`、`auto-web@f5ea253`、`auto-down@ec81459`（`Cargo.lock` 零改动）。以主线 `auto-lang@7f98e9c2a6` 两度于独立目录制备 `rules-v1`（`d7aba386…1a9e17`）与 `rules-age-component-v1`（`1da2f35d…b2f124`），与 C4 `a62544e3e8` 身份逐字节一致。
2. **已验结果。** 真实 stdio `auto-lsp` → `M4PC/1` → `m4-project-check`：`m4_aace_diagnostics` 10/10、`m5_aace_component_diagnostics` 7/7（复审单测均 ≤8.022s，含锁定 `SelectDay(str, int)` 错序双实参 UTF-16 `(3,42)–(3,44)`→`.d` 与 `(3,46)–(3,48)`→`.s`、未保存修复清空且不改盘、生产方直验 `config-mismatch`/`config-unknown`/`frontend-unknown` 退出 2 且零物化、真实 LSP 失败保旧与关服快照清理）、默认无工具 `integration_test` 4/4 + `lsp_protocol_test` 4/4 + `--lib` 23/25（2 项基线既有 Windows 路径断言）。
3. **交接 1462。** 本案已独立复审并合回 UI 主线，[1462](../../../../auto-lang/docs/reports/plan-1462.md) 已在语言仓完成单次 LSP 对照与三类适配器联验。UI 生产接入归 [M6 B6](#m6-ui)，Windows/Aunix 与 IDE 实机归 M8.5。

共享逻辑由同一实施树交付，Windows 的 AACE 专属适配从 M8.5-C 开始。用同版应用输入和行为预期，按实际渲染后端单列截图、输入和成本。X11 成功不能关闭 Wayland 或 Windows 的实窗项。

<a id="m6-ui"></a>

### M6 B6 · 三个真实宿主采用长驻会话（2026-12-26 提案）

[语言仓第二批](../../../../auto-lang/docs/design/strategy/v06-m6-delivery-roadmap.md#services) · [UI 计划簿](../../plans/README.md#m6-ui) · [SVC-14 与 W4](../../../../auto-lang/docs/guides/m6-service-inventory.md)。规划基线为 `auto-ui/master@054fe4b4`。UI-289～292 已交付单次路径。1462、1470 验证了语言仓的三类宿主适配器，UI 主线尚未消费 `M5PS/1`。以下各案均待确认。

| UI 计划 | 接收语言仓交付 | 核实 UI 实际采用的判据 |
|---|---|---|
| [294 · LSP](../../plans/archive/294-m6-aace-lsp-session.md)（✅ 已归档，[报告](../../reports/plan-294.md) · [复审](../../reviews/plan-294.md)） | [1475 会话](../../../../auto-lang/docs/plans/archive/1475-m6-aace-session-handles.md) 与 1470 诊断（`auto-lang@1675ec11f6`） | 已交付（实现 `b3eedafd`/`086609e8`、`262efc10`）：真实 stdio 复用同 PID/会话，双文件与组件三代 UTF-16 与 `M4PC/1` 一致，30 轮零残留、超时/`SIGKILL`/重连进程树回收、M4+M5 互斥与零执行权全绿；保留原 M4 与默认 RACE |
| [295 · AGE](../../plans/archive/295-m6-aace-age-session.md)（✅ 已归档，[报告](../../reports/plan-295.md) · [复审](../../reviews/plan-295.md)） | [1475](../../../../auto-lang/docs/plans/archive/1475-m6-aace-session-handles.md)、[1478 许可](../../../../auto-lang/docs/plans/archive/1478-m6-aace-ct-authority.md)、[1476 进程内执行](../../../../auto-lang/docs/plans/archive/1476-m6-aace-inprocess-host.md)（`auto-lang@1675ec11f6`） | 已交付（实现 `f72ba22f`，复审 `049e7822`）：`AgeM6Session` 独立核 `M5PS/1`+`M4CE/1` 同源发布 ABC 并经 PLAN-1476 进程内零子进程派发，`Panel` 双实例隔离、Counter 零参 `Reset`、PLAN-1478 许可与原子换代全绿（`m6_aace_age_session` 8/8 `<=6.40s` + `M4CE` 10/10 + 全包 79/79） |
| [296 · 组件](../../plans/archive/296-m6-aace-component-session.md)（✅ 已归档，[报告](../../reports/plan-296.md) · [复审](../../reviews/plan-296.md)） | [1475](../../../../auto-lang/docs/plans/archive/1475-m6-aace-session-handles.md) 与 [1478](../../../../auto-lang/docs/plans/archive/1478-m6-aace-ct-authority.md)（`auto-lang@692c796e74`） | 已交付（实现 `5abf779e`/`12ed7d32`，复审 `c759e82f`）：双协议真实 `widget Calendar` 三代生成/坏版保旧重开/修复实跑、先核验再查缓存、全轴 `ComponentVerifyProduct` 许可绑定 `candidate_artifact_digest`、关会话撤权与原子发布全绿（`m6_aace_component_session` 8/8 `<=8.68s` + UI-291 10/10 + `compiler` 1231/1231 + 默认生成逐字节不变） |

**接口分工。** 共享语言仓中立库的连接、持有与诊断。UI 管工作区、消息路由和产物发布。`M5PS/1` 提供检查与快照，`M4CE/1` 提供受检事件。分别验证协议身份，再以同一批作者文件关联。禁止从持有推导执行许可。换实现、重启、撤权或换代时，拒绝错误命中和迟到提交。开发期保留默认 RACE、原显式单次和新显式会话三条对照。

**顺序与复核。** 294 可以先接入。296 在 1478 交付后即可实施，无须等待 295。295 等 1476 通过。三案各自专树，互不依赖 UI 侧代码。共享清单与 `Cargo.lock` 由先到案单写，后到案在最新已验主线上复核。若生产方尚不接受同一输入，保留原始拒绝与受阻项，交语言仓处理。各案独立复审并合回 UI `master` 后提供构建与工具两侧提交、包身份、真实调用路径、首败、重放、未验项和终态。C2/C3 再按实际采用版本复建，单案通过不构成 M6 联合签收。

<a id="aace-desktop-parity"></a>

## 10. M9+ · AACE 桌面与真实应用齐平（RACE 退役前置，2026-12-31）

按 `v0.6-M8.5` 双轨签收后的跨仓定案（见 [AutoOS Design 17](../../../../auto-os/docs/design/17-aace-desktop-parity.md) 与 [AACE 桌面齐平四波次路线图](../../../../auto-os/docs/roadmaps/autoos-aace-desktop-parity.md)），在物理退役 RACE 之前，AutoUI 侧按四波补齐真实桌面应用与 `shell-pack` 的 AACE 全能力：

- **正交双轨契约（D-01）**：`auto-ui-tool`（`run_vm.rs`）与 `auto-ui-runtime`（`ace_node_desktop.rs`）新增显式实现维度 `AUTO_UI_IMPL=rust|auto`（缺省 `rust`），与既有 `AUTO_UI_ENGINE=ace|a2r|ac` 正交组合；AACE 缓存按 `{impl, sdk_digest, engine, target}` 独立隔离，`--ace-impl=auto` 任何缺 SDK/验签失败/未支持特性均 fail-closed 具名拒，严禁静默回落至 RACE。
- **Wave 1（[OS PLAN-157](../../../../auto-os/docs/plans/157-aace-desktop-wave1-real-app-gap-audit-and-mvp.md) 阶段 1 已落地）**：已在 `auto-ui/master`（`5a84e46b`）落地 `AUTO_UI_IMPL` 派发、缓存隔离与 `ace_entry_trace` 见证（`race_invocations == 0`）；阶段 2 真窗闭环待上游 `AACE-L1` 解阻。
- **Wave 1.5（✅ 已交付归档 [UI-299 · AACE-U1](../../plans/archive/299-aace-u1-pure-auto-aav-engine-and-theme-resolution.md) 与 [UI-300 · AACE-U2](../../plans/archive/300-aace-u2-live-aav-desktop-projection.md)）**：
  - [UI-299](../../plans/archive/299-aace-u1-pure-auto-aav-engine-and-theme-resolution.md)（[报告](../../reports/plan-299.md) · [复审](../../reviews/plan-299.md)）：实现零 RACE 依赖的纯 Auto `AaceAavEngine`（直接驱动冻结 `m8.aace-sdk/1` 的 `aac1053-compile.exe` + `bin/aav age-dispatch`，实测 6 事件 Counter `LIVE_ALLOCS=0`、`race_invocations=0`），接入跨平台 `BridgeEngine::AaceAav`，补齐 `packages/themes/themes.at` 自动发现与相对路径空父目录修复。
  - [UI-300](../../plans/archive/300-aace-u2-live-aav-desktop-projection.md)（[报告](../../reports/plan-300.md) · [复审](../../reviews/plan-300.md)）：完成 `AaceAavEngine` 视图文本插值、`mount()` 原子回滚与 `module.global.get` 序对齐；将 `ace_node_desktop.rs` 全部 6 处 `av_call` 在 `AaceAav` 轨直连进程内 `ui980` 宿主钩子（零 `install_ui980_lane()`、零 RACE），落地 `NodeDesktopBridge::load_aace_aav` 与 `run_vm.rs` 实时桌面窗接线，冻结 SDK 下实测开窗 → 5 次真实点击 → 实时文本叶刷新 → 关闭全程 `race_invocations == 0`、`LIVE_ALLOCS == 0`。
- **Wave 2（候选）**：承接 `PLAN-157` 缺口审计台账中的 UI 侧阻塞，补齐 `auto-ui-compiler` 在 AACE 前端下的完整 `widget` 代码生成与 `shell-pack`（5 壳面）AA2R 生成通道，并通过 `auto-calc`、`auto-clock`、`auto-os-config` 真窗双轨对齐。
- **Wave 3–4（候选）**：补齐 **AAC**（`auto` × `ac`）桌面车道与 L3 复杂首发应用/示例集；在三平台同版复验与恢复演练全部通过后，协同切换默认并物理清理 RACE 与旧桥接。

<a id="desktop-parity"></a>

### 双轨期间的桌面静态宿主与实现替换

2026-12-30 · **设计提案**。遵循 [Design 78 §5.1](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#desktop-parity) 的实现与编译路径划分。新增语言能力先交给 AACE 或可由两边实际调用的公共层。界面生成器和平台宿主可继续用 Rust。每个生成步骤须列清谁做语言判断、谁生成控件、谁执行应用事件。

**已有接点。** [UI-296 组件会话](../../../crates/auto-ui-tools/src/m6_component_session.rs)在 `M6_AACE_UI=1` 下关联 `M5PS/1`、`M4CE/1` 与作者文件，交 [受检事件适配](../../../crates/auto-ui-compiler/src/ui_gen/checked_events.rs)生成无头候选。复用其身份核对、拒绝迟到结果及保留上个有效版本的规则。[UI-295 会话](../../../crates/age-ace-session/src/m6_session.rs)已经验证获许可的 ABC 执行。现有 [AC 模块](../../../crates/auto-ui-runtime/src/ui/ace_ac_guest.rs)和 [A2R 模块](../../../crates/auto-ui-runtime/src/ui/ace_a2r_guest.rs)可以贡献实例隔离用例。三类证据均须在完整静态 Release 上另验。

**最小窗口的证据边界。** [Hello 本地试点](../../plans/local-aace-hello.md)以生成式 age-package 读取原文，UI 适配器按语法树取表达式与模型，制备只负责返回单个视图的临时 Auto 入口。SDK 运行 AAC 和 AAV，宿主消费求得的文本、样式、可选性与主题。此路径验证静态视图的可行性。正式接入仍须在工程会话提供受检类型、依赖、原始诊断范围和事件绑定后验证。应用作者无需维护生成文件。

**建议的接口边界。**

1. **语义输入。** 由选定的实现提供同一代源码、入口、事件参数、类型、调用目标、所有权及服务签名。AutoUI 将其与模板、控件、路由和生命周期声明按来源关联。已有事件报告未提供的字段先登记缺口。禁止根据生成的 Rust 文本反推语言语义，禁止在 AACE 缺字段时隐式调用 RACE 重新检查。
2. **两路生成。** AC 整合 AAC 生成的对象、静态根描述、服务和 Rust 窗口。A2R 整合 AA2R 生成的应用代码、离线依赖与同一套控件。将本地 `ac-surface` 和 `linked_store.py` 已验证的投影视作回归输入，逐个替换依赖字符串匹配的修补。UI 专属表达式按受检结构生成。通用表达式的规则由语言仓持有。先用最小程序定位丢失发生在受检数据、表达式生成还是宿主消费。
3. **状态和事件。** 以根实例、挂载位置、业务键和代次辨别目标。状态发布、局部快照和失败回滚保持一致。可借用当前视图需要的字段，不得把借用带过写入、重挂载、挂起或线程边界。跨线程只传拥有的数据，UI 线程核对目标、票据和版本后提交。关窗先给目标根保存或拒绝关闭的机会。未处理时只关请求窗口。
4. **共享的证据。** 界面布局、宿主 I/O、消息类型复用、运行库和应用修复均要在两种实现下核对实际调用和可观察结果。保留清晰的跨仓输入清单和首个失败位置。若一项只在单边可用，按[桌面路线](desktop-release-roadmap.md)保留未验项，避免把局部通过泛化为产品齐平。
