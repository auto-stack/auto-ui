---
plan_id: LOCAL-UI-AACE-HELLO
status: execution_done
feature_name: aace-hello
author: [Codex]
created_at: 2026-12-30
updated_at: 2026-12-31
plan_revision: 10
current_step: 42
total_steps: 42
depends_on: []
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---
# auto-ui · Hello 声明、AAV 与桌面真窗

> **2026-12-31 交接**　[从 Spark 接续](../design/autoui/desktop-release-roadmap.md#spark-handoff)。两仓均从 `master` 接续。历史分支 `fix-aace-hello` 原代码基线为 auto-lang [`50a862b36f`](https://github.com/auto-stack/auto-lang/commit/50a862b36fcfc490ce60d3aa9f8f54b17160d048)、auto-ui [`663a8bd032`](https://github.com/auto-stack/auto-ui/commit/663a8bd032bcbf80d4fbb7b537298c37a4adb238)。下方的旧提交、磁盘路径及“未上传”描述均对应当时的本地验证。进度到 019，020 待验。

## 0. 变更摘要
按用户更正，把首个样本从 Calc 前移到 Hello，先验证 AV。早期范围是 Windows x64 本地试点，未改 Cranelift。Spark 统一取号前使用本地标识。

## 1. 目标
直接把原始 001 和 002 的 `app.at` 传给 AAV，移除临时程序投影。先验 Hello，随后在 Counter 窗口验证点击、事件、状态和重绘，最后分别记录 AAC 构建与 AA2R 发射的最早结果。

## 2. 架构方案
r2 使用显式构建的 `aav-ui.exe`。生成式 AGE 前端读取原文件。AAV 持有模型、计算文本并执行内联及具名事件。窗口桥接器将固定视图与求值结果组合，AutoUI 负责原生绘制和回传输入。启动过程中不生成 Auto 源文件。r1 的投影记录仅作历史参照。

## 3. 技术栈
Windows x64，M7 profile-age-package，M8 Windows SDK，Python 3，Auto，AutoUI/Iced。工作树分支 fix-aace-hello。证据放在 D:/autostack/plan-artifacts/fix-aace-hello。

## 4. 需求分析与背景调查
[宿主设计](../design/autoui/m3-linux-runtime-and-delivery.md#desktop-parity)与[桌面路线](../design/autoui/desktop-release-roadmap.md)。基线 a10c756b45。原 ace_hello_window 使用 Rust ace_av。UI-296 只覆盖受检生成。 两仓为同组专树。M8.5 SDK 和 M7 前端离线只读复用。

## 5. 详细设计
r4 在内存处理分隔符，保持 UTF-8 源跨度。依赖图、类型和消息参数进入组件编译。宿主负责窗口、字符串、存储与剪贴板，计算和处理器的控制流在三种目标中执行。

`scripts/aace_view.py` 校验 AGE 树中的组件、行列、文本、按钮、绑定及主题，按语法树编号标识内联事件。`scripts/aace_hello.py` 通过两个常驻子进程传递首帧和带序号的后续事件，记录原始收发、字段和渲染收据。`aace_hello_window.rs` 内置官方主题，在后台线程接收帧，由 AutoUI 重绘。窗口只接受序号相符且校验成功的回包。视图只支持固定结构。

### 规范增量
本次仅更新显式实验入口，保留默认 SDK 和发行规范。

## 6. 测试设计
V-07 对照完整 Calc 入口、模块和语法负例。V-08 AAV 原始应用交互。V-09 两种原生 Release 单进程运行，按键、渲染、状态和已知计算结果逐项复核。隔离本地存储，禁止上传。

- V-01 用原始文件逐个直跑，另以普通字符串程序做阳性对照，定位最早诊断。
- V-02 用两个最小示例和完整 001 原文验生成树、执行值、身份、可见标题、首图及关闭。中文函数和替换文本区分硬编码输出。
- V-03 语法错误、类型错误、缺件、未知控件或事件不得显示旧结果。确认原文摘要未变。每项独立测时。
- V-04 原文件直入会话，检查输出无临时 `.at`，测试文字函数、中文、插值和异常输入。
- V-05 检查 Windows 窗口 PID、事件序列、模型、标题像素变化及重复状态，另测乱序、失败回滚和 1,000 次无窗递增。
- V-06 用相同文件及独立缓存执行 `--ace-impl=auto` 的 build、emit-rust 与普通 run。补测主题依赖和整数阳性对照。

V-10 Windows x64，使用 r4 原应用，编译单元、UI 清单、图标和调色板一致。预建依赖与应用制备分别报告。原始程序和性能探针分开。用交错顺序重放同一输入，区分事件、视图及首帧显示。

V-11 延用 r5 原始 Calc 及 SDK，复查三路模型、持久化、图像与性能分段。记录缓存失效、失败及退出和复用边界。

V-12 用统一的应用入口先扫描示例，再在 Windows x64 构建三路 Release。隔离存储、测试窗口事件、模型和可见内容，对比相同源文件及三路结果。

V-13 从 011 到 015 逐项检查包、树、三路编译及窗口。保留失败与边界，测试隔离数据，不修改示例或 Cranelift。

V-14 按 016 至 019 原包执行三路构建及界面检查。复核依赖和实际业务断言，不修改示例或 Cranelift。

## 7. 验收标准
AC-14 登记实际支持的页面、数据来源及宿主分工。通过须具备原包身份、可执行文件和对应场景记录。
AC-13 依序修复可见性、复合类型、定时器与 Store。通过须有原始包、实际后端执行和对应场景证据。
AC-12 推进 Calc 之外的示例，至少覆盖双向转换、无消息页面、字段校验和主题切换，保留未覆盖项。只在本地验收，应用及 Cranelift 不变。
AC-11 七项优化需在应用路径生效，保留错误语义与持久化。验证同源三路窗口和计算，相对 r5 如实报告得失与未覆盖项。
AC-10 对齐七个性能维度及计算正确性，注明样本、分位口径、操作系统干扰和宿主归因边界。仅本地，不改应用和 Cranelift。
AC-07 解析不再超时，原文件未变。AC-08 四种语法完整用于 Calc，先通过 AAV。AC-09 AAC 与 AA2R 独立运行，不含 AAV、源码与运行时编译。明确统计宿主分工。

- AC-01 完成 V-01 并保留原始失败，区分 UI 入口与普通 run。
- AC-02 V-02 取得与执行值一致的真实窗口，无网页或 RACE 计算。
- AC-03 V-03 按层拒绝，给出可复建步骤、未验项和下一阶段。
- AC-04 两个示例可经 UI 专用 AAV 直接读取，源文件摘要不变，原入口投影已移除。
- AC-05 真实点击和键绑定共 12 次，窗口显示与模型一致。无效事件不可污染后续成功结果。
- AC-06 逐路记录首个诊断、正对照和下一步。此项只验可运行性，编译失败保留为未打通。

## 8. 执行步骤
- [x] T-01 本仓 work 核对 SDK、样例和原始入口，对应 AC-01。
- [x] T-02 本仓 work 在 T-01 后实现 §5，双仓联跑 V-02，对应 AC-02。
- [x] T-03 本仓 work 在 T-02 后做 V-03 和文档交接，对应 AC-03。复审与合入另行安排。
- [x] T-04 扩展 AAV 和 AutoUI 的直接运行路径，执行 V-04。
- [x] T-05 在 T-04 后执行 V-05，关联 13 帧证据。
- [x] T-06 在窗口验证后执行 V-06，回写路线和本机报告。

- [x] T-07 抽取共享 AGE 前端，比较 AAV 与编译入口原文树，核对主题依赖和组件表示。
- [x] T-08 从受检组件构建 AAC 原生对象和 AA2R Rust，分别链接原生窗口。
- [x] T-09 隔离所有开发工具，对两张窗口分别重放相同交互，核对三路结果。
- [x] T-10 对比变体和首个诊断，记录验证边界，再判断 Calc 试点前提。

- [x] T-11 定位解析超时，核验依赖图和语法树，执行 V-07。
- [x] T-12 生成完整窗口及事件、计算逻辑，执行 V-08。
- [x] T-13 用同一输入构建两路本机原生程序。
- [x] T-14 执行 V-09，记录差异与限制。

- [x] T-15 固定原文、SDK 与缓存状态，串行轮换重建三路，核验可执行文件与阶段时间。
- [x] T-16 在独立存储下实测无插桩窗口的启动、空闲和交互内存、按键到像素更新。
- [x] T-17 在独立测量构建中分开记录执行、事件、视图和宿主调用，用等值输入和结果做归因。
- [x] T-18 按实测值排序后续优化项，保留原始样本、未覆盖项和复现命令。

- [x] T-19 AACE 字符串、受检整数及跨单元调用，核验边界。
- [x] T-20 AAV 安全复用调用帧，验证仍通过真实 VM。
- [x] T-21 桌面持久化合并与正常退出冲刷，验证不同键、失败、重开。
- [x] T-22 控件复用和局部刷新，核验失效与画面。
- [x] T-23 同源 Release 测量并与 r5 对照，复核功能和后续工作。

- [x] T-24 扫描原始示例与已有应用入口，记录首因。
- [x] T-25 本仓实现包依赖、桌面入口、控件与交互驱动，补充正反例。
- [x] T-26 原始示例逐路构建和窗口验证，检查同源及状态。
- [x] T-27 Calc 回归、记录局限与后续工作，核对 AC-12。

- [x] T-28 011 原始 Calculator
- [x] T-29 012 Clock
- [x] T-30 013 Todo
- [x] T-31 014 Weather
- [x] T-32 015 Notes
- [x] T-33 回归、产物与后续工作

- [x] T-34 016 Calendar
- [x] T-35 017 Chat
- [x] T-36 018 Book Reader
- [x] T-37 019 Video App
- [x] T-38 回归、对照和交接
- [x] T-39 Spark Linux ARM64 桌面窗口、X11 `WM_DELETE_WINDOW`、隔离进程、`libmpv.so.2` 与 `linux-x11` 适配
- [x] T-40 Spark Linux ARM64 复验 001、002、AutoCalc、016–019 与 018/019 18 场退出压测
- [x] T-41 Spark Linux ARM64 逐项打通 020–024 三路构建、真窗交互与对比回归
- [x] T-42 Spark Linux ARM64 12 应用宏观矩阵与 AutoCalc 微基准性能对比及下沉分析

## 9. 复审记录
stage: new · LOCAL-UI-AACE-HELLO r1 · outcome: pass · next: work。用户已授权本地验证。

### 2026-12-30 · r1 历史验证

实现与证据分别见 auto-lang `6800dee85a`、auto-ui `1a22eec26` 和事件用例 `5103775b8`。两仓使用分支 `fix-aace-hello`，配套 auto-parser `ec94e23`、auto-web `f5ea253`、auto-down `ec81459`。均为本地提交或只读依赖。

- V-01 直接给 Windows M8 CLI 的 `--ace-impl=auto run --project <仅含一份原文的目录> --entry app.at` 输入普通字符串函数通过。静态节点报 `hir.unsupported`，带函数的节点报 `mir.base-profile`。001 缺模块，给 AAC 显式列入官方 themes.at 后在该模块的 `pub theme` 处报语法错误。未把普通运行命令记为通过。
- V-02 从 M7 `profile-age-package.bin` 取生成式语法树。适配器用原文的函数、表达式和样式生成单独的 Auto 入口。Windows SDK `0.6.0-m8.1` 的 AAC 产生 ABC，AAV 求值。字面量、中文函数、带主题窗口的 AAV 步数分别为 50、52、58，旧实现调用及 AAV 结束时存活分配均为 0。实际抓取客户端窗口核字形，关闭后核显示收据。另将五份 ABC 直接交 AAV，结果一致。
- V-03 生成式语法报告的 `program` 外层范围可能截在中文注释中，使用完整原文作为根的范围，子项仍逐一核字节边界。失效报告、错误输入、类型不符、未支持的事件、重复文本与缺 SDK 均有拒绝检查。修改独立副本的条件和主题后核新输出，未改作者文件。
- 补充检查对 `app-a2r.at` 原文独立发起 `events` 编译与 `aav age-dispatch`。三次 Inc 后两实例计数 2、1，三个非法请求均拒绝。未连接窗口点击。
- 原生两路仍有缺口。整数最小程序能构建 PE 和输出 Rust 工程。返回字符串时 AAC 原生构建遭 `bridge.capability` 拒绝。AA2R 前的 CLI 不能读取未带引号的 `result: str` 或表达式的 `type: str`。这些问题留作下一阶段，未改后端。AV 的通过范围限上面列出的显式适配。

[本机报告与复现命令](D:/autostack/plan-artifacts/fix-aace-hello/验证报告.md) · [三份窗口及两份对照](D:/autostack/plan-artifacts/fix-aace-hello/verified/) · [直接重放](D:/autostack/plan-artifacts/fix-aace-hello/replay.json)

stage: work · outcome: pass · next: review。仅本地试点验收，未做独立复审、合入或发布。

[UI 适配器](../../scripts/aace_hello.py)与[真实 SDK 集成测试](../../scripts/test_aace_hello.py)使用 `--cli`、`--sdk`、`--profiles`、`--host` 和新目录 `--out`。11 项集成测试通过，单项最长 3.083 秒。首次复用离线宿主库，随后本树离线重编宿主。五张同尺寸客户区截图逐字节相同。显示端见 [aace_hello_window](../../crates/auto-ui-runtime/examples/aace_hello_window.rs)。

### 2026-12-30 · r2 原文会话和真窗

- V-04 通过。语言侧 3 项报告测试、跨仓 16 项集成测试通过。包括中文函数、带条件的整数参数函数和原有独立 SDK 事件回归。测试树与主工作区两个 demo 的原始文件摘要一致。
- V-05 通过。同一个窗口和 AAV 会话完成 9 次鼠标点击和 3 次窗口按键。计数为 0、1、2、1、0、−1、0、−1、0，随后切换 Solarized 和 Auto 的明暗模式。文本区域像素随状态变化，相同状态复现。另一个独立会话连续递增 1,000 次均核对通过。
- V-06 已查明两路都未打通。001 的主题导入报 `source.module-missing`，额外提供官方主题源码后在 `pub theme` 处报语法错误。002 的 `widget` 附近报 `source.syntax`。最小无主题 Hello 报 `hir.unsupported`。两路整数对照均生成且运行了本地 PE。默认 M8 run 也未接入此次独立入口。

[本机复现与证据](D:/autostack/plan-artifacts/fix-aace-hello/direct/验证报告.md) · [窗口轨迹](D:/autostack/plan-artifacts/fix-aace-hello/direct/counter/clicks.json) · [原生首败](D:/autostack/plan-artifacts/fix-aace-hello/direct/native/)。

stage: work · revision: 2 · next: review。未合入、未上传，未更改 Cranelift。

### 2026-12-30 · r3 原生窗口

用户授权在本地继续，基线 auto-lang `cce0745933`，auto-ui `ba6647c94`，复用 r2 同组工作树。不修改应用和 Cranelift，不上传。三路都需直接以同一份组件为输入，并通过真实窗口验证，再进入 Calc。

#### r3 设计与证据

共用 `aac/source/ui_frontend.at`。单独编译的 `ui-frontend.exe` 输入清单不含 AAV。语言侧 `scripts/aace_ui_hir.py` 与 UI 侧 `aace_view.py`、`aace_ui_package.py` 将字段、字面量、插值、赋值、事件、主题依赖、标题和视图结构写入带源码位置的 `aace.ui.component/1`。这个表示属于桌面驱动层。AAV 继续在进程里求值，窗口桥接器用同一表示校验。默认 SDK 仍保留 r2 记录的普通项目处理行为。

- T-07 两个原始组件的 AAV、独立解析器 AST 逐字节一致。三个入口的组件表示一致。官方主题发布清单及 pac.at 依赖在构建前核对。原生构建提前展开主题，程序只读取嵌入的数据。
- T-08 两路从同一组件表示派生相同标量编译单元。AAC 以受检函数标识映射到真实 COFF，链接 `ui.lib`。AA2R 使用实际发射的 Rust 模块。模型以整数、布尔和静态字符串编号表示，文本组装、事件路由与窗口由生成的 Rust 和 AutoUI 宿主实现。编译单元附带 SDK 要求的进程入口，该入口不进入窗口。首次样本有 3 个函数，Counter 有 13 个。未修改 Cranelift，未把原始组件直接交给普通 M8 CLI 后宣称成功。
- T-09 Windows x64 三路真实窗口的 Hello 截图一致。Counter 各自 9 次渲染按钮 press 和 3 次定向窗口按键。比较全部 13 帧模型、视图、按钮事件、主题和 PNG，逐帧一致。4 个原生 EXE 各复制到独立目录，PATH 仅 System32，窗口 PID 等于 EXE PID，Windows 作业限制及记账均为 1 个进程。物理指针测试受焦点与鼠标变化中止，未据此宣称屏幕坐标点击通过。改用 AutoUI 窗口测试协议按渲染时控件标识触发按钮。初次测试有 10.73 秒与 10.09 秒超时，固定树只查询一次控件 ID 后重测为 7.493、8.027、6.835 秒。
- T-10 独立变体改字段名、初值、步长与中文文案。两个后端的真窗均从“合计 7”变为“合计 10”，PNG 一致。`test_aace_ui.py` 3 项，`test_aace_ui_codegen.py` 3 项，`test_aace_ui_package.py` 11 项，`test_aace_component.py` 6 项，`test_aace_hello.py` 17 项通过。首次原生入口的测试脚本因焦点丢失清理超过 10 秒，缩短失败清理并在启动失败时关闭自己的窗口。`check_aace_matrix.py` 可复核三路证据。
- Calc 2.1.1 首次试验只读。完整入口两次分别在共享前端和 AAV 超过 8 秒，未生成可用应用。将导入和样式原句、带参消息和条件视图最小对照分别验证。生成式语法树已有对应节点，静态组件层尚不支持这些节点。下一步先对完整解析做耗时定位，再扩展多模块依赖、样式、带参消息、控制流和视图。未做 Calc 原生版性能比较。

[本机报告与复现命令](D:/autostack/plan-artifacts/fix-aace-hello/native/验证报告.md) · [三路核对](D:/autostack/plan-artifacts/fix-aace-hello/native/matrix.json) · [原生程序](D:/autostack/plan-artifacts/fix-aace-hello/native/Release/) · [Calc 诊断](D:/autostack/plan-artifacts/fix-aace-hello/native/calc-input/view-diagnostics.json)

stage: work · revision: 3 · next: review。分支保留在本地，未合入或上传。

### r4 · 原始 AutoCalc 桌面试点

本地 `D:/autostack/.wt/fix-aace-hello`，两仓分支均为 `fix-aace-hello`。auto-lang 从 `fb3f9eea43` 到 `91a5f68d3a`，auto-ui 从 `d45360b6f` 到 `20963cb72`。Calc 使用 `e3b63e93` 的原始七文件，源包摘要 `d551b21e27c37130a2287e1a0e8f060915391cae3e0f9cb83054ee83af332734`。仅本地，未上传，未修改应用源码或 Cranelift。

- T-11 / V-07 初始超时来自嵌套分支消费分号后仍需换行，以及反复扫描 UTF-8。内存词法副本保留字节偏移。实测 98,392 字节入口耗时 3.88–4.28 秒。依赖闭包共 255,111 字节。七个模块原文与语法树在三路逐一核对。
- T-12 / V-08 分单元转换 282 个工具函数和 109 个事件处理器，AAV 执行 ABC。核对 53 个样式、21 个带参消息、74 处条件视图、85 个计算属性和 52 个按键。宿主共享字符串、浮点、存储服务、生成的计算属性和原生视图。按事件失效缓存。加入整数越界与临时值预算保护。
- T-13 / V-09 两个独立 Release 共用同一输入。AAC 链入 COFF，AA2R 使用实际发射的 Rust。图标和主题内置。限制一个进程，PATH 仅含 System32，单文件自检成功。无 AAV 执行核心及客户端编译。
- T-14 / V-09 三路每路真窗 10 个独立场景、74 条事件、12 张截图，另有 16 条隔离自检记录。对照完整模型、消息参数、持久化、渲染树和 PNG 一致。按 AutoUI 测试协议驱动，未做物理指针测试。单个窗口场景最长 4.552 秒。语言侧 25 项、UI 侧 23 项、Hello 17 项和组件 6 项通过。早期制备出现大单元索引失败和深嵌套资源上限，最慢约 99 秒。最终拆为 10 个单元，简化逻辑链、受检整数运算和跨单元调用，原样重放。见[验证报告及命令](D:/autostack/plan-artifacts/fix-aace-hello/calc/final/验证报告.md)和[对照矩阵](D:/autostack/plan-artifacts/fix-aace-hello/calc/final/matrix.json)。

stage: work · revision: 4 · outcome: pass · next: review。仅 Windows x64 专用工程驱动。普通 M8 CLI、全部语法和平台、长时间内存和性能回归另行验证。单次调用对字符串与浮点临时值设 64 MiB 估算预算。分号后无空白的写法沿用原文法。

<a id="windows-r5"></a>

### r5 · AutoCalc 三路性能与宿主边界

两仓沿用 `D:/autostack/.wt/fix-aace-hello` 的 `fix-aace-hello` 分支。auto-lang `d6e3b6b26e` → `1f2875f874`，auto-ui `92defc16a` → `e79984aba`。原应用 `e3b63e935c`，包与 r4 一致。Windows x64 SDK `5136ca30ce5a`，rustc 1.98.0。[本机实测](D:/autostack/plan-artifacts/fix-aace-hello/calc/perf/性能报告.md)附[复现命令](D:/autostack/plan-artifacts/fix-aace-hello/calc/perf/复现.md)、[逐例耗时](D:/autostack/plan-artifacts/fix-aace-hello/calc/perf/cases.csv)与[追加对照](D:/autostack/plan-artifacts/fix-aace-hello/calc/perf/other-cases.csv)。

- T-15 / V-10 / AC-10 同源 9 次串行构建，整包中位 54.82 / 48.87 / 48.41 s，46.36 / 44.36 / 44.22 MiB，顺序 AAV、AAC、AA2R。共享机器有同期任务。温热依赖下构建累计 463.96 s，探针制备 418.13 s，构建记录另计等待 79.26 s。早期负载等待超过 180 s 中断一次，已校验原文件后续跑。
- T-16 每路 6 个独立进程，108 次投递按键后的像素掩码一致。首帧中位 975 / 970 / 953 ms。校准两次超预算和一次时钟校验失败。更换测量方式后正式窗口最长 5.440 s。另开 6 个跟踪和 6 个新旧文件复测进程。同一旧 EXE 的按键至捕获曾为 41 ms，复测约 433 ms。模型跟踪约 2–3 ms，无法把其余时间归给计算或某个后端。
- T-17 三路主测 4,257 个样本。与单独计数、数字复用和内存对照合计 192 个非窗口用例，最长 2.570 s。模型、控件节点数、存储、计算结果、分类计数一致。隔离自检每路 16 条与 r4 相同，耗时 1.274 / 0.378 / 0.364 s。汇总检查 1.420 s。
- T-18 原生数字复用对照省 17%–36%，AAV 待验证跨单元帧复用。语言侧先做字符串基本操作和有类型边界，桌面侧先做持久化与控件复用。设计与路线已记录分工。图表 8 组共 40 项切换逻辑、报告链接与源码摘要复核耗时 0.107 s。未改应用源码或 Cranelift，未上传、合入或替换本机安装。

stage: work · revision: 5 · outcome: pass · next: review。冷缓存、长会话、物理输入、呈帧精确归因和跨平台均未验证，未宣告普通 CLI 或产品发布验收。

<a id="windows-r6"></a>

### r6 · 同源优化与复测

两仓继续使用本机 `D:/autostack/.wt/fix-aace-hello` 下的 `fix-aace-hello`。auto-lang `3483a0f85a` → `917c7dede5`，auto-ui `63fd52edb` → `1d9d0ab09`。Calc `e3b63e935c` 和 SDK `5136ca30ce5a` 延用 r5。[本机对照](D:/autostack/plan-artifacts/fix-aace-hello/calc/r6/性能报告.md) · [命令与首次失败](D:/autostack/plan-artifacts/fix-aace-hello/calc/r6/复现.md) · [逐项时间](D:/autostack/plan-artifacts/fix-aace-hello/calc/r6/cases.csv)。

- T-19 / V-11 / AC-11 字符串与小型叶函数复用，受检整数保留动态乘法宿主检查。预检发现布尔分组错误，修正后 24 项组合真值及应用独立反例通过。2,535 项整数、3 项临时区与字符串检查通过。语言相关 16 项最终通过，首次缺工具路径的 1 项单独补验 2.797 s。
- T-20 真实 VM 嵌套、回收、签名、溢出、异常恢复对照 0.067 s。AAV 计算耗时降低约 54%–60%，平方根仍需约 327 ms。
- T-21 存储与锁 12 项通过，最长 1.030 s，第一次无效锁体夹具导致的失败单列。应用正常退出等待异步写入并检查文件。突然终止仍可能丢最后一批，不用于凭据。
- T-22 UI 23 项，主题、控件和布局复用专项 3 项通过。18 组差量更新对照最长 0.157 s。三路各 10 个真窗场景、74 条事件、12 张图，另有隔离 16 条事件，与旧版一致。场景最长 4.251 s。WGPU 复用绘制命令，仍提交整帧。
- T-23 新版 9 次构建累计 352.00 s，另有等待 33.76 s 和探针准备 109.10 s。每版 4,257 个主样本，18 次窗口启动，108 次按键。旧版有一例异常退出另存，原样复测通过。主检查与对照分别 0.693、0.992 s。图表 41 项、链接及源码检查 0.180 s。未改应用或 Cranelift，未上传、合并或替换本机安装。

stage: work · revision: 6 · outcome: pass · next: review。跨平台、长会话、强制关闭前的持久化、GPU 呈帧和冷启动仍需另验。

<a id="windows-r7"></a>

### r7 · AutoUI 原始示例 001–010

2026-12-30，Windows x64。本地提交 auto-lang `c68c38e498`，auto-ui `9fe8ebef3`、`741f3a260`。[报告与产物](D:/autostack/plan-artifacts/fix-aace-hello/demos/验证报告.md)和[逐路检查](D:/autostack/plan-artifacts/fix-aace-hello/demos/matrix.json)可复核。

- T-24 对照 Calc 构建入口，复现缺少显式消息、参数注解、跨包样式、只读记录和内联输入的失败。检查 35 个编号目录，另 25 个只记录包或视图预检首因。
- T-25 语言侧支持原始闭包、无消息模型初始化、声明反推参数、复合赋值、取整和打印。桌面侧分离 Calc 自检，按包区分名称与存储，校验合成事件及记录。支持主题、条件样式、数字编辑中间态、密码掩码、受控多行输入和静态遍历。最终 Python 语言 12 项 0.106 s、UI 35 项 0.903 s、Rust 宿主 4 项小于 0.01 s，另有三个后端共 30 个独立无窗事件检查。
- T-26 / V-12 每路 10 个 Release EXE。单文件、单进程自检另测。真实窗口每路含初始化 47 条事件和 19 份渲染树一致。最长通过的窗口用例 7.675 s。修复宽页窗口、徽章底色与多行编辑色彩。010 的两份 Iced 离屏截图偶发漏字，采用同一可见窗口的 Windows Graphics Capture 单会话核验，三路输入与提交两帧分别一致，内置截图差异保留。首轮自检和退出超时、双会话采集异常独立留档，原程序复测通过。
- T-27 / AC-12 原 Calc 重新构建三路，391 个函数和处理器，8 个编译单元同 r6。每路 10 场、74 条事件和 12 张截图一致。交错构建期间有锁等待和其他编译负载，本轮不作性能排序。未改示例、Calc 或 Cranelift，未发布或合并。

下一轮复审关注 Iced 离屏编辑器、整模块导入、Store、多参数与时钟任务，保留 CLI 和平台验证边界。

<a id="windows-r8"></a>

### r8 · AutoUI 011–015

2026-12-30，Windows x64。工作树 `D:/autostack/.wt/fix-aace-hello/auto-ui`，分支 `fix-aace-hello`，基点 `bd8c23a13`，代码 `7de1af6f5`。对应 auto-lang `55e4509968`、auto-ui `7de1af6f5`。支持同包旧式显式导入、多参数按钮、命名视图、SVG、可变预报记录、受控组件与本地 Store。补上侧栏内容宽度和真实客户区文字验证。

[本机报告](D:/autostack/plan-artifacts/fix-aace-hello/series2/验证报告.md)和[产物记录](D:/autostack/plan-artifacts/fix-aace-hello/series2/matrix.json)保留原始输入、窗口场景、三路构建与补丁副本。使用 `scripts/aace_app.py` 构建，`scripts/check_aace_demos.py` 分别执行及比较。验证范围为本机脚本入口。

- T-28　011 原始 Calculator 的 65 个函数及事件经三路验证，包含 2+3×4 和 HEX A+F。示例的求值器跳过函数名，原版 sqrt(9) 得到 9。独立补丁副本验证平方根、负数、嵌套和弧度三角函数。
- T-29　012 核对自动走时、世界城市、秒表、双参数闹钟、倒计时与重启。MCP 输入附加 Tick，另验无输入的三次自动累加。系统时间不同，未要求时钟截图同哈希。仅有声明而无处理器的三个消息不执行。
- T-30　013 新增、完成、过滤、编辑和重新加载一致。VM 直接调用，原生跟踪四次请求及回调。分开检查请求参数，两个原生目标一致。
- T-31　014 确认逐时和逐日记录、刷新及布局。原始 ID 与中文名称比较导致切换城市仍取默认天气，独立补丁修正 9 处后实测上海 21° 小雨、哈尔滨 -2° 小雪。
- T-32　015 新建、中文标题与正文、标签提交、搜索和重启通过。标签会话令牌逐进程独立。初次检查发现侧栏收缩，已修复。Iced 离屏编辑器截图漏字，三路另验原窗口客户区列表及正文。
- T-33 / AC-13　15 次隔离自检、15 场窗口测试、9 次重新打开均通过。原始构建时长加总 912.44 秒，含并行编译和锁等待。主窗口每场 3.595–6.878 秒，重启每场 1.407–2.230 秒。UI 53 项通过，语言 18 项通过并追加数学调用测试后重跑 IR 13 项通过，Rust 宿主 7 项通过。另复核 r7 的 30 份原始证据，未重编 001–010。初次比较器未区分服务元数据与随机令牌，已分别检查，保留原始事件。两份示例补丁仅在隔离副本应用。未修改示例、产品或 Cranelift，未上传、合并或替换安装。

stage: work · revision: 8 · outcome: pass · next: review。复审范围包括兼容前端、单实例 Store、临时数据回退、定时器与受控组件。后续从 016 Calendar 起验证多实例、跨帧开销、远程异步请求。Linux 和普通 CLI 尚未通过本轮验证。

<a id="windows-r9"></a>

### r9 · AutoUI 016–019

2026-12-30，Windows x64。工作树 `D:/autostack/.wt/fix-aace-hello/auto-ui`，分支 `fix-aace-hello`，基点 `b761e96ce`，代码 `e12ddde9c`。对应 auto-lang `cc8a34b3e7`、auto-ui `e12ddde9c` 和比较器 `3832442fb`。扩展依赖和类型检查、受控组件、命名视图、路由出口、滚动与媒体控件。三路窗口测试包含正常关闭、重启恢复与离线播放。

[本机验证](D:/autostack/plan-artifacts/fix-aace-hello/series3/验证报告.md)包含窗口截图、日志、时长、限制和运行文件。[三路比较](D:/autostack/plan-artifacts/fix-aace-hello/series3/matrix.json)保留原包标识及 EXE 哈希。开发时以 `scripts/aace_app.py` 构建，用 `scripts/check_aace_demos.py` 及 `scripts/test_aace_pages_window.py` 核对隔离执行、交互和重启。

- T-34　016 拆分超预算编译单元和深表达式。42 格日历标题对齐，跨月、应用、非闰年拒绝、闰日成功和主题切换均验证。实例令牌分别生成。另验键盘和过期修订。
- T-35　017 验证联系人选择、输入、表情、发送、内置回复和重新打开。已修复气泡和滚动区。原例查询只更新状态，事件流只有声明，未验证远程推送。
- T-36　018 覆盖书架、详情、章节和设置四个页面，检查路由参数、翻页、进度、增加书目、保存和恢复。未绑定的 ReadChapter 不分派。一次 AAV 重启检查在状态恢复后关窗超时，保留失败日志并以同一 EXE 和时限复测，完整场景和单独重开三次均通过，未确定超时根因。
- T-37　019 以本机 libmpv 播放受控的四秒无声样片，核对命令、连续出帧、进度和暂停保持，重启核对点赞及浏览数。修正首页分类栏、卡片排版和滚动。按进程验证样片路径再比内容，错误路径反例被拒绝。交付目录另测 AAC，同目录 DLL 加载与播放正常，首次退出超时，接连三次复测正常。未覆盖在线流媒体和无动作的按钮。
- T-38 / AC-14 / V-14　28 个原始模块。12 次隔离自检、12 场主窗口与 9 场重启均通过。构建阶段记录合计 1401.14 秒，含并发和等待，未独立计量锁时间。窗口每场 3.825–8.547 秒，重启每场 1.421–2.243 秒，含启动、断言及正常退出。语言 19 项 0.354 秒，UI 67 项 16.146 秒，Rust 宿主 7 项通过。另有开发期 12 组无窗测试，复核上一轮 011–015 的原始记录。保留调试、失败及验收目录，未改示例或 Cranelift，未上传、合并或替换安装。

stage: work · revision: 9 · outcome: pass · next: review。复审范围含前端兼容转换、本地 API、路由回滚、滚动容器及原生播放。后续从 020 开始。多实例、网络订阅、Linux 与普通 CLI 仍需独立验收。

### 2026-12-31 · 跨机交接

Windows r9 在 4 个原始示例上检查了三路共 12 个程序，含 12 次单进程自检、12 场窗口操作和 9 次重开。016、018、019 主场景截图一致，017 差异限于时钟数字。018 AAV 和 019 AAC 各有一次退出超时，后续复测通过，原因未定。详细场景及限制见 [r9](#windows-r9)。

两仓工作分支分别 rebase 到各自远端主线后推送。Windows 上重新执行 19 项语言和 67 项 UI 测试。旧桌面分支另有 55 项 Python 测试通过。原始 EXE、媒体样片、运行日志及截图留在验证机。以上不计入 Linux 验收，也未改变正式发布默认值。

### 2026-12-31 · 主线集成复核

在 `origin/master@f7676b6b1` 上先接入 71 个桌面提交至 `09568c64b`，再重放 `fix-aace-hello@fc296971e` 的 22 个提交。整合代码 `1c355bec7` 的 22 个补丁均与原分支对应。两个涉及共同文件的变动各自保留了运行库标准库绑定与网格缓存特性，以及编辑器和网格的渲染逻辑。复验 AACE 67 项和桌面 55 项 Python 用例通过。以上为脚本复验，Linux 及三路实窗仍按[接续顺序](../design/autoui/desktop-release-roadmap.md#spark-handoff)单独验证。

### 2026-12-31 · Spark Linux ARM64 试点（r10：平台适配 + 020–024 + 三路性能）

在 Spark Linux ARM64（独立工作树 `/home/zpm/autostack/.wt/aace-spark/auto-ui`，分支 `aace-spark-ui`，仅本地验证未推送）完成三阶段任务，未修改任何示例（`examples/ui/*`、`packages/*`、`auto-calc`）或 Cranelift 后端：

- **第一阶段**：`aace_link.py`、`aace_app_window.py`、`aace_isolated.py`、`test_aace_demo_window.py`、`check_aace_app.py`、`check_aace_demos.py`、`aace_video_probe.py`、`aace_perf.rs`、`prepare_aace_perf.py` 适配 Linux ARM64（保留 Windows x64 支持）。在 Xorg `DISPLAY=:1` + `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json` 下复验 `001`、`002`、`AutoCalc`（10 场×3 路，零 PNG 差异）、`016`–`019`（零 PNG 差异）全部通过；`018`/`019` 连续 18 场（36 次关窗）全部 `exit=0` 零超时。
- **第二阶段（020–024 逐项三路真窗实测）**：
  - **020 Music Player**（17 步）：支持 `AUTO_MEDIA_ROOT` 映射至本地目录扫描（`auto-media-core`）、真实 `libmpv.so.2` 音频解码播放/暂停/定位 1.5s/音量/静音/1.5× 倍速、切曲、收藏、循环模式、队列抽屉、视图与深浅主题切换、缺失目录恢复与关窗释放。三路全通过（AAV 2009ms / AAC 1449ms / AA2R 1415ms）。
  - **021 Blog Viewer**（22 步）：支持根模块 `use store`、`str.split`、`textarea` 绑定，验分类筛选、详情分段、鼓掌切换、发布校验与草稿保留、两步删除及重启持久化。三路零 PNG 差异 `[]`（1270 / 1322 / 1293 ms）。
  - **022 Kanban**（9 步）：支持容器拖拽/键属性，验同名双卡片按 ID 独立跨列移动（To Do→In Progress→Done）与删除、深浅主题与重启持久化。三路零 PNG 差异 `[]`（871 / 823 / 838 ms）。
  - **023 RealWorld**（22 步）：支持多 Store（`AuthStore`+`ArticleStore`）、字符串路由参数、`str.find/slice`、`type="password"` 掩码与脱敏追踪、参数化 `link`，验 7 路由登录鉴权、跨 Store Token 发帖、收藏、评论、资料关注、设置登出与重启恢复。三路零 PNG 差异 `[]`（1261 / 1303 / 1312 ms）。
  - **024 Charts**（9 步）：支持多组件库按需闭包（`chart-widgets`）、kebab-case 标签、`svgdoc:` 矢量绘制、`View::MouseArea`、`math.{cos,sin,atan2}`、`str.replace`、条件 `when:` 定时器、ADR-19 prop 变更重算 `Init`、`float` 声明/赋值强转与深表达式溢出，验 Line/Bar/Area/Donut 四图几何与流式 `Tick`/Reset。三路零 PNG 差异 `[]`（1155 / 1129 / 1096 ms）。
- **第三阶段（性能基线，产物位于 `/home/zpm/autostack/plan-artifacts/aace-spark/bench/`）**：完成 12 应用宏观构建/体积/冷启/内存矩阵与 AutoCalc 10 项微基准 + 宿主调用计数归因。

### 2026-12-31 · Spark Linux ARM64 试点（r11：025–029 复杂多包原例三路实窗 + AutoCalc 热点下沉复验）

在同工作树（`aace-spark-ui`，未修改 `examples/ui/*`、`packages/*`、`auto-calc` 与 Cranelift，未推送远端）继续逐项打通 5 个复杂多包桌面应用，全部经 `AGE ui-frontend` 校验与 Xorg `DISPLAY=:1` 三路（AAV/AAC/AA2R）真窗交互及重开持久化实测：

- **025 System Monitor**（`a6ee9faa`）：补齐模块级作用域记录类型（保留 `service:*` 契约校验）、`.as(float/int/str)`、`s.sub`、`auto_native_std::sys` 系统遥测（op 64）、`badge`/`alert-dialog*`/`table*`（含右键 `oncontextmenu.prevent`）、`view mini` 与隐式尾返回修正。三路 `--self-check` 均 `1517 view nodes`，真窗实时遥测/排序/选中/性能子页/重开恢复全通过（AAV 3495ms / AAC 2713ms / AA2R 2733ms）。
- **026 Database Studio**（`4bafd4a3`）：补齐 `src/front/components/` 模块发现、传递依赖包不动点解析（`DataTableView → PaginationControl`）、多 `use { package }` 块、无状态依赖组件（`TreeIcon`）、外层 `for` 变量替换、`watch` 属性变更触发、`list.remove/pop`/`starts_with`/`ends_with`/`slice(1)`/`Process.exit`、纯 JSON 常量折叠（消除大初始化表 AA2R 发射超时）、`scroll`/`div`/`span`/内联 `onclick`。三路真窗分页/排序/检索/事务增删改提交与回滚/TreeView/Schema/SQL 控制台全通过（AAV 2514ms / AAC 2338ms / AA2R 2225ms，AAC vs AA2R PNG 零差异 `[]`）。
- **028 Launcher**（`f7643809`）：补齐多行 `computed`、键盘与存储绑定、`json.has_key`、`dialog*`、`slot {}` 子树透传与外层 `if` 挂载守卫。三路 `--self-check` 均 `4 view nodes`，真窗 CommandPalette 检索/分类槽位/独立模式拒绝反馈/Grid 启动与 `Recent` 重开持久化全通过（AAV 1001ms / AAC 947ms / AA2R 969ms，**三路含重开全截图零差异 `[]`**）。
- **027 File Manager**（`8b398ddc`）：补齐 24 模块多包闭包（`collection_view`/`prompt_dialog`/`form_field_layout`/`search_field`/`thumbnail`）、片段依赖提升（`Thumbnail → ThumbnailContent`）、`try/catch` 内事务安全 `return`、`auto_host_runtime::file_session::FileSession` 与 `fs.*`/`file.*`/`path.extension`/`image.thumb`/`Env.get`/`Time.now_ms`/`math.random`/`std.json`/`widget:context` 绑定、`image_surface` 与多定时器 `__TickAll`。三路真窗隔离根目录列表/网格切换/排序/隐藏文件/新建文件夹/重开持久化全通过（AAV 3399ms / AAC 3300ms / AA2R 3267ms）。
- **029 Photo Gallery**（`f57fb1ee`）：补齐 `AGE` 前端事件属性/位置参数投影（`$event.deltaY`/`($0,$1,$2)`）、多宿主组件条件合并（`ImageViewport` 在 `app` 与 `asset_browser` 双实例互斥挂载）、`auto_ui_runtime::ui::photo_service` 原生扫描（`/api/photos/scan`）与窗口查询服务（`PhotoQueryService` 的 `/api/photos/window` + `/api/photos/neighbors`）、多定时器合成 `__tick_all` 与派发起点 `watch` 快照捕获、`json.has_key` JSON 字符串支持。三路 `--self-check` 均 `67 view nodes`，实窗覆盖 AAV 整目录扫描轨与 AAC/AA2R 窗口化 `GalleryStore` 轨（排序/FilterBar 检索/CollectionView 选中/收藏持久化/`ImageViewport` 1:1+右转 90°+下一张+返回网格+重开恢复），全通过（AAV 1515ms / AAC 1213ms / AA2R 1155ms，**AAC vs AA2R 五张截图零差异 `[]`**）。
- **AutoCalc 热点宿主下沉复验**：配合 `auto-lang` `ec33f7603a`，在 `AutoCalc` 三路 24 场真窗全通过的前提下，`root` 宿主总调用降 `-53.3%`（`133,857 → 62,465`），同核交错微基准 AAC 提速 `1.12×–1.20×`、AA2R 提速 `1.11×–1.33×`。

### 2026-12-31 · Spark Linux ARM64 试点（r12：030–041 余下交互原例全部收官）

继续在同工作树（`aace-spark-ui`，未修改 `examples/ui/*`、`packages/*`、`auto-calc` 与 Cranelift，未推送远端）逐项打通余下 5 个 `030+` 复杂交互应用，全部经 `AGE ui-frontend` 校验、三路 `--self-check` 及 Xorg `DISPLAY=:1` 真窗交互实测：

- **038 Minesweeper**（`6a1652df`）：补齐 `{...}` 块内尾随/穿插属性解析、动态 `grid { cols: .store.cols }`、`button` `oncontextmenu.prevent` → `on_right_click`。三路 `--self-check` 均 `256 view nodes`，真窗安全区开局泛洪、中级 16×16/初级 9×9 切换与重开全通过（AAV 1283ms / AAC 1136ms / AA2R 1301ms，**`ready.png` 与 `intermediate.png` 三路逐像素一致**）。
- **031 Paint**（`413bb06b`）：补齐 0 参消息处理调和（`RCommitted`）、`list.join`（op 84）、原生 `View::Canvas` + `store_canvas_scene` + `ElementHitHandler`/`PointerMoveHandler`、`package_for` 精确目录名匹配。三路 `--self-check` 均 `48 view nodes`（产物 `auto-pixel-paint`），真窗工具切换、ColorPicker HEX/RGB/HSV 联动、Save/New/Load/Undo/Redo 与重开恢复全通过（AAV 2227ms / AAC 2668ms / AA2R 1554ms，**AAV vs AAC 截图零差异 `[]`**）。
- **030 Video Player**（`91fbdab7`）：补齐 `use.web component` 原生无害空占位（零 Vue/WebView）、`icon` `state:` 着色、`dialog_open`（op 85）与 `file_basename`（op 86）。三路 `--self-check` 均 `61 view nodes`，真窗以 `libmpv.so.2` 离线解码验播放/暂停/1.5s 定位/静音/1.5× 倍速/上下曲切换与缺失目录恢复全通过（AAV 2379ms / AAC 2485ms / AA2R 2530ms）。
- **031 Image Viewer**（`a5bb8339`）：补齐 `back.*` 导入 `auto.*`/`std.*` 规则、`auto.image` 会话宿主服务（op 87：`open_session`/`snapshot`/`current_uri`/`names`/`navigate`/`request_view`/`close_session`/`session_stats`）与 `;` 分号语句分隔。三路 `--self-check` 均 `25 view nodes`，真窗目录载入/上下张切换/1:1 与缩放/90° 旋转/Reset 视图全通过（AAV 1454ms / AAC 1122ms / AA2R 1280ms，**三路全部 3 张截图逐像素一致 `[]`**）。
- **041 AutoEdit**（`37553000`）：补齐 14 模块多段路径 `use` 与库包（`dep bps`）+ 内联 `use { package }` 发现、`actions { action(...), toolbar { ... } }` 声明块、无 `msg` 组件与无 prop 输出接线、命名插槽（`slot (name: "...")` 与 `__supplied_slot_names`）、`menubar*`/`toolbar`/`popover`/原生 `View::CodeEditor` + `auto_ui_runtime::ui::code_editor::*`（op 88）、`fs.tree`/`File.{exists,read_text,write_text}`、`json.to_value`（op 89）、`console_*`（op 90）、`scroll_state`（op 91）与空串 `.to_int()` 兼容 RACE 语义。三路 `--self-check` 均 `139 view nodes`，真窗验隔离工作区目录树加载、Tab 切换、点击 `TreeView` 读盘打开 `src/hello.at`、`toolbar` `ActNew` 清空并同步编辑器、`StatusBar` 切换 Console 经 `DockLayout` 重排并持久化、清空 Console 及重开恢复 3 栏布局全通过（AAV 1116ms / AAC 1012ms / AA2R 1060ms，**三路 3 份渲染树路径归一后完全一致，首帧 `initial.png` 三路逐像素一致**）。
- **说明与回归**：`032-handler-async-probe` 为依赖外部 65s 慢速 HTTP 服务（`127.0.0.1:7072/slow`）的异步探针，不属于独立交互桌面示例，如实记为未纳入本批真窗矩阵。全量回归：`auto-lang` 7 套独立单元测试全通过，`auto-ui` `test_aace_app_package`（14 项）、`test_aace_store_package`（25 项）、`test_aace_store`（8 项）全通过；两仓工作树零符号链接，`examples/` 与 `packages/` 零改动。

### 2026-12-31 · Spark Linux ARM64 试点（r13：正式产品应用 `auto-edit 0.5.2` 与 `auto-calendar 0.5.2` 三路实窗）

在不修改任何产品仓源码（`auto-edit` / `auto-calendar`）、`examples/`、`packages/` 与 Cranelift 后端的前提下，将两款正式产品桌面应用原生接入 AACE 三路（AAV / AAC Release / AA2R Release），并在 Xorg `DISPLAY=:1` + `lvp_icd.json` 完成真实窗口交互与持久化实测（仅本地验证未推送）：

- **AutoEdit 0.5.2**（`auto-edit@5cb23df` 的 `specs/auto-edit`，`cf78f4ad`）：16 模块 / 535 字段 / 626 单元 / 70 动作 / 456 KB `editor_store.at`（16/16 通过 `AGE ui-frontend`）。补齐 46 项 `code_editor_*` / `code_editor_ape_*`（直连 `auto_ui_runtime::ui::code_editor::{core,m5_ops,search_ops}`）、`diff_{files,files_window,dirs,snapshots}`、`Regex.{test,replace}`、`frame.{begin_ms,present_ms}`、`fs.{metadata,list_dir,remove_dir,delete,is_dir}`、`File.{read_text_range,read_bytes,write_bytes}`、`str.len_bytes`、`catch e` 与嵌套循环 `try` 事务检查点、无 `design` 根默认主题回退、`menubar-sub*`/`scroll-pane`/`container` 与 `code_editor` 全属性。三路 `--self-check` 均 `100 view nodes`（体积 AAV `48.06` / AAC `45.06` / AA2R `43.75 MiB`）；真窗验工作区树读盘打开 `src/hello.at` 与 `README.md`、Tab 切换、Console 切换、落盘 `auto-edit-session.json` 及重开完整恢复双标签（AAV `909 ms` / AAC `871 ms` / AA2R `908 ms`；`initial.png`/`tabs.png`/`restored.png` 三路逐像素一致，4 份渲染树与 `auto-edit-session.json` 路径归一后完全一致）。
- **AutoCalendar 0.5.2**（`auto-calendar@2baf180`）：11 模块 / 100 字段 / 545 单元（11/11 通过 `AGE ui-frontend`）。补齐 `List<T>`/`List<T>.new` 前端投影、顶层 `type` 导出、`auto.env` 允许、`msg` 类型组件回调头参数（`ScheduleTasksPanel` 自动转发）、未标注返回类型的带 `return` 辅助函数自动标 `Val` 生成只读 `query_*`、32 槽额外参数缓冲（支撑 22 参仓库构造）、`env.{get,set}`/`fs.{exists,read_text,write_text,dir_names,mkdir_all,file_size}`/`json.{get,get_at,len,as_string,as_int,is_valid,encode}`/`time.local_clock_json`（Linux 兜底）/`http.{get,last_status,post_bearer}`、`back.*` `char_at` 码点语义、`grid-item` 复合子块、静态 `design { theme: "Auto" }`、20M 事务步数上限及状态失效的 `query_cache` 视图查询记忆化。三路 `--self-check` 均 `600 view nodes`（AAV `1930 ms` / AAC `401 ms` / AA2R `382 ms`；体积 `46.00` / `44.06` / `42.69 MiB`）；真窗在确定性时钟（`2026-06-15 09:30 +08:00`）下验跨月/Today、月·周·日·日程四视图切换、新建 `"Spark 评审会"` 写入 `AUTO_CALENDAR_DATA` 仓库及重开恢复（AAV `13775 ms` / AAC `3197 ms` / AA2R `2710 ms`，**3 张截图与 3 份渲染树三路完全一致 `[]`**）。
- **回归**：`auto-lang` 7 套独立单元测试全通过；`auto-ui` `test_aace_app_package`（14 项）、`test_aace_store_package`（27/27 含 `auto-edit` 与 `auto-calendar` 双产品仓回归）、`test_aace_store`（8 项）全通过；两仓零符号链接，`examples/`、`packages/`、`auto-edit`、`auto-calendar` 源码零修改。

### 2027-01-01 · Spark Linux ARM64 试点（r14：`auto-jade 0.6.2` 三路实窗 + 正式 CLI `auto-ui-tool aace-desktop`）

在不修改 `auto-jade`、`examples/`、`packages/` 与 Cranelift 后端、且保持 RACE 默认路径不变的前提下完成两项里程碑（仅本地提交未推送）：

- **AutoJade 0.6.2**（`auto-jade@3430bde`，`debdbd35`）：59 模块 / 449 字段 / 2,039 函数 / 155 编译单元 / 1 个 `rust_sidecar`（`jade_windows:src/back/jade_windows/engine.rs`），59/59 通过 `AGE ui-frontend`。补齐单文件多 `widget` 作用域隔离、`extern` 函数直连 Rust sidecar 模块并在 `main.rs` 自动挂载、注释内引号防误匹配、`is` 模式匹配语句、裸 `return`、索引成员赋值、调用尾逗号、`0x` 十六进制字面量、`\u{XXXX}` 转义、`catch (e)`、可变参数局部拷贝、按需启用 `auto-ui-runtime/autodown` + `autodown-core`、`fs.{versioned_read,versioned_write,remove_dir_all,read_file_b64,b64_inspect,file_identity,write_b64_exclusive}`、`Hash.file_sha256`、`file.copy`、`time.{now_sec,local_timestamp,sleep_ms}`、`http.{post_json,transfer_download}` + `FileTransfer::is_terminal` 句柄表、15 项 `code_editor_*` 原生桥接（复用 `editor_bridge.rs`/`editor_outline.rs`/`editor_anchor.rs`）以及 `autodown`/`autodown_editor` 视图投影与 `on "<event>"` 绑定。
  - 隔离知识库 `--self-check` 三路均 `222 view nodes` 零中止：AAV `76 ms`（`59.12 MiB`）/ AAC Release `24 ms`（`51.06 MiB`）/ AA2R Release `16 ms`（`46.37 MiB`）。
  - X11 真窗全链路（`--demo prod-jade`）：验隔离知识库加载（`welcome.ad`/`guide.md`）、`fs.versioned_read` 读盘开双标签、`autodown-core` 提取大纲（`[(1,'User Guide'),(2,'Getting Started')]`）、切换只读预览、点击「今日笔记」经 `jade_windows::jade_versioned_write` 落盘 `2027_01_01.ad`、分屏切换，以及重开恢复 `.auto-jade/recents.txt` 与新建笔记。三路全部通过（AAV `938 ms` + 重开 `475 ms`；AAC `719 ms` + 重开 `403 ms`；AA2R `696 ms` + 重开 `411 ms`）；**3 份 AURA 树（`initial`/`workspace`/`restored`）与 `initial.png`/`reopened/restored.png` 三路 100% 一致**（`workspace.png` 仅因新建笔记内置秒级时间戳不同）。未覆盖项：在线 AI 补全与断电级草稿冲突。
- **正式 CLI 集成 `auto-ui-tool aace-desktop`**（`e87862cb`）：在 `crates/auto-ui-tools/src/aace_desktop.rs` 新增 `check` / `build` / `run` 子命令并接入 `auto-ui-tool` 主入口（不改变任何既有 RACE 默认行为），内置 `auto_host_runtime::aace_cli::validate_sdk_manifest` 离线 SDK 校验、零回退硬拦截（`--backend aac|aa2r` 传 `--vm-src` 直接报 `aace.desktop/zero-fallback` 退出码 2）、`build.json` 后端身份与二进制 SHA-256 校验及 `--reuse` 复用执行。4/4 Rust 单元测试通过，并端到端通过正式 CLI 完成 `002-counter` 三路（AAV/AAC/AA2R）构建与 `--self-check`、`AutoCalc` 三路构建以及 `auto-jade` AAC/AA2R `--reuse --self-check` 验收。
- **全量回归**：`auto-ui` `test_aace_app_package` + `test_aace_store_package` + `test_aace_ui_package` 共 53 项（含 `auto-edit`/`auto-calendar`/`auto-jade` 三产品仓回归）、`test_aace_store` 8 项、`auto-ui-tools` `aace_desktop` 4 项全通过；零符号链接，`examples/`、`packages/` 与各产品仓源码零改动。

### 2027-01-01 · Spark Linux ARM64 试点（r15：Jade 草稿崩溃恢复 + Calendar 只读异步挂起 + AutoOS 桌面壳五面三路实窗）

在不修改 `auto-jade`、`auto-calendar`、`auto-os`、`examples/`、`packages/` 与 Cranelift 后端的前提下，完成三项高风险产品桌面能力在 AAV / AAC Release / AA2R Release 三路的实机闭环（仅本地提交未推送）：

- **AutoJade 0.6.2 草稿崩溃恢复与 35 路径矩阵**（`cdce8d5d`，`scripts/test_aace_jade_draft_recovery.py`）：
  - 实测修复两个隐藏缺陷：① `View::CodeEditor` `oninput` 此前发射空串，改为 `__aace_ce_key__:<key>` 哨兵并在 `App::handle` 中读取 `code_editor_text(key)`；② `aace_store_host.rs` 的 `fs.create_dir`（sub 13）此前用非递归 `std::fs::create_dir` 导致 `<data>/drafts/x1` 多级创建失败，修正为与 `auto_native_std::fs::create_dir` 一致的 `std::fs::create_dir_all`。
  - AAV / AAC Release / AA2R Release 三路全部通过 **35 组路径谓词**（`4 workspace + 7 external + 24 rejected`）与**独立进程 exit-86 崩溃恢复**：`AUTO_OPEN_PATH` 单文件模式写入 `drafts/x1/x0001/c00001.{body,orig,meta}`（`src_kind=external`，`state="saved"`，`note="草稿已保护"`），硬退出 `86`，确认原文逐字节未变且原文件目录无 `.auto-jade/` 泄漏，新进程 `RecoverOpen` → `RecoverCopy` 恢复为独立脏副本（46 字节 UTF-8）。
- **AutoCalendar 0.5.2 只读异步 HTTP 挂起**（`67d4cb1c`，`scripts/test_aace_calendar_async.py`）：
  - 在 `aace_store_compile.py` 与 `aace_store_view.py` 新增可选只读异步工作队列（`async_reads`，零改动未启用应用），首入拦截声明的只读服务（`RunSearch`→`events_search`、`ExportIcs`→`export_ics`）并干净回滚 `Arena`，将 owned `(model, db, args)` 投递至每根独立 FIFO 工作线程执行本路真实编译函数（AAV 跑 `vm::run_abc`，AAC/AA2R 跑原生编译函数，零回退 AAV），挂起期间 `tick_interval_ms()` 返回 `Some(8)`、`tick_msg()` 返回 `Some(AppMsg::__AsyncPoll)`，完成后重入校验票据/修订并自动停表。
  - AAV / AAC Release / AA2R Release 三路 6/6 全通：合同探针验证挂起回滚、非阻塞 `view()` 渲染、FIFO 排队（`ExportIcs` + `SetSearchQuery("异步 🗓")` + `RunSearch` 顺序提交 `revision + 3`）、独立根隔离、空查询 `RunSearch` 同步快返与 `drop` 丢弃；并在 Xorg `DISPLAY=:1` 通过真实 Iced 事件循环 `--iced-probe` 自动订阅投递与空闲停表。
- **AutoOS 桌面壳五面三路编译与实窗对拍**（`e01dda00`，`scripts/test_aace_autoos_shell.py`）：
  - 在 `aace_app_package.py` 新增独立 `.at` 组件解析（无需 `pac.at`），在 `aace_store_view.py` 补齐 `View::Popover`（组件/坐标双锚 + 动态 `placement` + `if` 首子锚）、`spacer`、`taskbar`、`window_thumbnail`、`workspace_preview`、`image`/`img`、容器 `onmouseenter`/`onmouseleave`/`oncontextmenu` 与条件动态样式生命周期修复。
  - 原源码零修改通过最新 4 边任务栏 `auto-os/shell/`（`0f39586`）全部 5 面（`shell.at` / `desktop.at` / `dashboard.at` / `notification_center.at` / `switcher.at`）在 AAV / AAC Release / AA2R Release 三路 15/15 独立构建、投影注入与 `__desktop_cmd` 命令总线验证（`shell` 7 命令 + 4 边视图、`desktop` 4 命令、`dashboard`、`notification_center`、`switcher`）。
  - Xorg `DISPLAY=:1` 实窗验证 `shell`（AAV `270 ms` / AAC `243 ms` / AA2R `243 ms`，实时 MCP 点击启动器与虚拟桌面钮触发 `summon\tlauncher` 与 `workspace_open="1"` + `chrome_open`）与 `desktop`（AAV `245 ms` / AAC `243 ms` / AA2R `243 ms`），**三路 AURA 树（`shell` 3596 B / `desktop` 2241 B）与 PNG 截图（`shell` 89692 B `sha256=143e7ab4...` / `desktop` 87426 B `sha256=e8d87adf...`）逐字节 100% 一致**。

### 2027-01-01 · Spark Linux ARM64 试点（r16：同进程五面 `aace-shell-pack` + `auto-ui-tool aace-desktop` Rust 编译驱动收敛）

在不修改 `auto-os`、`auto-calendar`、`examples/`、`packages/` 与 Cranelift 后端的前提下，完成同进程五面桌面壳装配与正式 CLI Rust 驱动收敛（仅本地提交未推送）：

- **同进程五面 `aace-shell-pack`（`scripts/aace_shell_pack.py`）**：
  - 配合语言侧 `emit_aac(..., namespace=f"sp_{face}_")` 与 `emit_trap=False`，在单个 Rust 库包内同时编译并静态链接 `auto-os/shell/`（`0f39586`）全部 5 面（`Desktop` / `DesktopSurface` / `Switcher` / `NotificationCenter` / `DashboardPanel`），完整实现与 `crates/shell-pack` 同构的 `Component` + `ShellStateAccess` + `FaceProjector<C>` + `ShellSurface` + `mount_face`。
  - AAV / AAC Release / AA2R Release 三路全部通过 4/4 `ShellFaces` 合成器测试：`mount_face_covers_manifest`（五面 `ensure_covered` 覆盖门 + 未知 id 拒收）、`shell_state_access_covers_projection_writes`（`ShellProjection::interpreted_writes` 全键写覆盖）、`compiled_faces_smoke_roundtrip_and_multi_face_bus`（五面同装 `ShellFaces`、wire 投影应用、时钟/光标、非空 `DrawList`、`InputMsg::KeyPressed` 路由 `Switcher` `Pick`→`focus\tw2` 与 `NotificationCenter`/`Dashboard` 退场）与 `boot_latency_metric_row`（双面装载耗时：AAV `1.64 ms` / AAC `0.51 ms` / AA2R `0.62 ms`）。
- **正式 CLI `auto-ui-tool aace-desktop` Rust 驱动收敛（`crates/auto-ui-tools/src/aace_desktop.rs`）**：
  - Python 侧（`aace_app.py` / `aace_app_window.py`）新增 `--stage-only` 与 `--async-read <Msg>=<fn>`，退化为纯前端 AST / AACE IR / Cargo 工程暂存并输出 `stage.json`；Rust 侧直接执行 `cargo build --offline --release`、安装二进制到 `out/bin/`、计算 SHA-256 并落盘验证 `build.json`。
  - 新增 `auto-ui-tool aace-desktop shell-pack <shell-dir> --backend <aav|aac|aa2r> --out <dir> [--verify]` 子命令：强制 `m8.aace-sdk/1` 校验与零回退（`--vm-src` 与 `aac`/`aa2r` 同传直接报 `aace.desktop/zero-fallback` 退出码 2），Rust 逐面校验 `shell-pack-build.json` 中 5 份源码、生成 Rust 与 AAC 静态库的 SHA-256，并在 `--verify` 时由 Rust 直接执行 `cargo test --offline --release`。
  - 端到端实测通过：`aace_desktop` 6/6 Rust 单测通过；`002-counter` 三路构建 + `--reuse --self-check`（均 `10 view nodes`）；`auto-calendar` AAC Release 携带 `--async-read RunSearch=events_search --async-read ExportIcs=export_ics` 构建（`44.62 MiB`）+ `--self-check`（`293 view nodes`）；`auto-os/shell` 三路 `shell-pack --verify` 全通（AAV `compile 9.56 s / verify 56.34 s`，AAC `compile 17.53 s / verify 11.80 s`，AA2R `compile 22.67 s / verify 12.50 s`）。

### 2027-01-01 · Spark Linux ARM64 试点（r17：宿主二进制体积归因与 opt-in `--profile compact` + Store `view()` 热点优化与真 X11 等价性）

在不修改任何应用源码、示例、包目录与 Cranelift 后端、且保持默认 `standard` 路径零变化的前提下完成三项实证工作（仅本地提交未推送）：

- **Release 体积归因与受控紧凑宿主 `--profile compact`**：
  - 归因 `002-counter` AAC Release（`40.37 MiB`）：`.text` `26.16 MiB`（64.8%）、`.rodata` `5.53 MiB`（13.7%）、unwind 表（`.eh_frame`+`.eh_frame_hdr`+`.gcc_except_table`）`5.16 MiB`（12.8%）；按未剥离符号归因 99.8% 为公共宿主栈（`core`/`alloc` 单态化 `7.16 MiB`、`rav1e`/`exr`/`image`/`zune_jpeg`/`image_webp` `3.22 MiB`、`auto_ui_runtime`/`auto_ui_dialect` `2.24 MiB`、`naga`/`wgpu` `1.72 MiB`、`zbus`/`zvariant` `1.00 MiB`）。
  - 在 `scripts/{aace_link.py,aace_app_window.py,aace_app.py}` 与 `crates/auto-ui-tools/src/aace_desktop.rs` 新增 `--profile <standard|compact>`（`compact` 为独立 `[profile.compact]`：`opt-level="s"` + `lto="thin"` + `codegen-units=1` + `panic="abort"` + `strip="symbols"`，缓存隔离于 `target-desktop/compact/`，默认 `standard` 清单逐字节不变），`auto-ui-tools` 7/7 单元测试全通。
  - 7 组公平 A/B 对比（产物 `plan-artifacts/aace-spark/bench/compact_host_ab.json`）：体积统一收缩 **37.3%–39.0%**（`002-counter` AAV `40.81 → 25.18 MiB`、AAC `40.37 → 24.62 MiB`、AA2R `40.37 → 24.62 MiB`；`AutoCalc` AAC `41.31 → 25.31 MiB`、AA2R `40.87 → 25.06 MiB`；`auto-calendar` AAC `44.56 → 27.94 MiB`、AA2R `43.50 → 27.19 MiB`），峰值 RSS 降 `0.4–1.8 MiB`，`--self-check` 持平或更低；热链接耗时由 `10–30 s` 增至 `35–84 s`。
  - 真 X11 等价性验证（`DISPLAY=:1` + `lvp_icd.json`，`plan-artifacts/aace-spark/bench/compact_live_x11_parity.json`）：7/7 组 `standard` vs `compact` 的渲染态 AURA 树、PNG 截图 SHA-256 与真窗按钮点击 **100% 逐字节一致**（`compact` 首帧 `243–245 ms` 均快于 `standard` `246–258 ms`）。
- **Store `view()` 热路径优化（`Style::parse` 无锁线程局部缓存 + `aace_store_view.py` 借用与静态样式折叠）**：
  - `crates/auto-ui-compiler/src/style/mod.rs`：将 `parse_cache` 升级为线程局部按 6-bit 槽位（5 断点 + `dark_mode`）无锁表、`Style::parse` 专属 `get_style`（跳过废弃 `unmapped` `Vec<String>` 克隆）及空串零分配快路径；`auto-ui-compiler` 150/150 `style` 单测全通（含深浅主题与断点槽位切换专项测试）。
  - `scripts/aace_store_view.py`：新增 `expr_ref` 借用路径（消除 `for` 循环与 `self.model[...]`/`item.field` 链路中的深层 `serde_json::Value` 克隆）、无 `json!()` 堆分配字面量比较与编译期静态样式串折叠（保留 `AACE_STORE_VIEW_OPT=0` 开关用于 A/B 对照）。
  - `scripts/bench_aace_view.py` 单核（`taskset -c 0`）三轮交错 A/B 实测（`plan-artifacts/aace-spark/bench/view_opt_ab.json`，8/8 组默认/暗色/窄屏三态 `View` 树摘要 `parity=OK`）：`auto-calendar`（293 节点，AAV/AAC/AA2R）`479–486 µs → 325–330 µs → 141–146 µs`（总提速 **3.33×–3.44× / -70.5%**，纯代码生成 **2.26×–2.31× / -56.4%**）；`auto-jade`（186 节点，三路）`219–226 µs → 102–106 µs`（**2.12×–2.15×**）；`auto-os/shell`（53 节点，AAC/AA2R）`38.0–38.1 µs → 16.4–16.7 µs`（**2.28×–2.33×**）。
- **端到端真窗复验与回归**：`test_aace_calendar_async.py`（AAC 异步挂起 + 真 X11 `--iced-probe`）全通；`test_aace_autoos_shell.py`（AAC/AA2R 五面 + 真 X11 `shell`/`desktop` AURA 与 PNG 逐字节一致）全通；双仓零符号链接，`examples/`、`packages/` 与各产品仓源码零改动。

### 2027-01-01 · Spark Linux ARM64 试点（r18：`ui-desktop` 合成器三路真机挂载 + `ui-slim` 重型宿主依赖裁剪 + 双轨交接审计）

在零修改 `auto-os`、应用源码与 Cranelift、且默认 `ui-iced` 与 RACE 路径完全不变的前提下完成三项发行级收尾（仅本地提交未推送）：

- **真实 `ui-desktop` 合成器三路五面挂载（`scripts/aace_shell_pack.py` + `crates/auto-ui-tools/src/aace_desktop.rs`）**：
  - `aace-shell-pack` 新增标准外置客户端 `aace-shell-client`（实现 `--internal-desktop-shell --autodesk-broker=<pipe>`、`--self-check`、`--version`），正式 CLI 新增 `auto-ui-tool aace-desktop shell-pack --build-client [--profile compact]`。
  - 通过 `AUTO_UI_TOOL_BIN=<out>/bin/aace-shell-client` 直接驱动未修改的 `ui-desktop` 合成器（Xorg `DISPLAY=:1`，`3840×2560`），AAV（`24.35 MiB`）/ AAC Release（`21.42 MiB`）/ AA2R Release（`21.42 MiB`）三路全部触发 `[autodesk-broker] shell attached (dual-surface bg=1 chrome=2 overlays=2)`，完整渲染 Basalt Tide 壁纸、25 应用图标、4 枚实时小组件与贴底 4 边任务栏（实景截屏与记录位于 `plan-artifacts/aace-spark/compositor-e2e/compositor_aace_e2e.json`，PSNR `43.3–49.0 dB`）。
- **重型宿主依赖裁剪 `ui-slim`（`crates/auto-ui-runtime/{Cargo.toml,src/ui/desktop_protocol/headless.rs,src/ui/iced/renderer/mod.rs}` + `scripts/aace_link.py` + `auto-lang/crates/auto-media-core/Cargo.toml`）**：
  - 新增可选特征 `ui-slim`（纯 `tiny-skia` CPU 渲染 + `png/jpeg/gif/webp/bmp/ico` 核心桌面解码），原 `ui-iced` 转发 `ui-slim + gpu-wgpu + full-image-codecs + linux-theme-detection` 保持 100% 兼容；普通依赖图彻底剔除 `wgpu-core`/`naga`/`ash`/`rav1e`/`exr`/`tiff`/`mundy`。
  - 接入 `--profile compact` 非视频路径后实测（`plan-artifacts/aace-spark/bench/slim_compact_ab.json`）：`002-counter` AAC/AA2R `40.37 → 18.75 MiB`（**-53.6%**）、`AutoCalc` AAC `41.31 → 19.43 MiB`（**-53.0%**）、`auto-calendar` AAC `44.56 → 21.69 MiB`（**-51.3%**）、五面 `aace-shell-client` AAC `21.42 → 12.98 MiB`（**-39.4%**，实测 `400 ms` 真合成器挂载）；无 Vulkan 驱动下纯 `tiny-skia` 真 X11 首帧仅 `101–118 ms`（提速 `2.1×–2.4×`），常驻 RSS `56.6–84.5 MiB`，4/4 AURA 树与标准版 100% 逐字节一致。
- **双轨（Windows x64 / Aunix）交付审计与全量回归**：
  - 确认 `aace-spark-lang`（领先 `origin/master` 12 提交，落后 173）与 `aace-spark-ui`（领先 `origin/master` 31 提交，落后 0）对 `examples/ui/`、`packages/`、Cranelift 零修改、0 符号链接；Windows MSVC/LLD 链接与 Aunix 纯 Wayland 路径均完好保留。
  - 全量回归：`auto-lang` 31 项、`auto-ui` 76 项、`auto-ui-tools` 7 项、`auto-ui-compiler` `style` 150 项、`auto-media-core --features image-codec` 全部通过。

### 2027-01-02 · Spark Linux ARM64 试点（r19：AutoOS 全部已检出 31/32 注册应用 5 波次三路 X11 收官）

在不修改任何 `auto-os/apps/*`、`/home/zpm/autostack/auto-*`、`examples/`、`packages/` 源码与 Cranelift 后端的前提下，按 5 个波次使用统一三路实机验证脚本 `scripts/verify_autoos_apps.py` 对 `auto-os/apps.manifest` 中除先前已验收 4 款产品应用（`auto-calc`、`auto-calendar`、`auto-edit`、`auto-jade`）与未检出的 `auto-musk` 之外的全部 **28 款 AutoOS 应用**完成 AAV / AAC Release / AA2R Release 三路构建、`--self-check` 及 Xorg `DISPLAY=:1` 实窗 MCP 快照、PNG 截屏与按钮点击验收（`aace-spark-ui@570fc638`、`aace-spark-lang@96bdea69ad`，产物归档于 `/home/zpm/autostack/plan-artifacts/aace-spark/autoos-apps/wave{1..5}/report.json`，仅本地提交未推送）：

- **Wave 1（6 款，18/18 PASS，`82d1388f`）**：`036-tetris`（261 节点）、`038-minesweeper`（256 节点）、`012-clock`（23 节点，点击 `时钟` `changed=True`）、`039-syslog`（36 节点，点击 `⏸ 暂停` `changed=True`）、`037-klondike`（319 节点，点击 `矢量` `changed=True`）、`025-sys-monitor`（7,758 节点，点击 `📊 进程` `changed=True`）。
- **Wave 2（8 款，24/24 PASS，`1a106353` / `dfba150e0c`）**：`030-video-player`（76 节点）、`020-music-player`（181 节点）、`029-photo-gallery`（35 节点）、`031-paint`（570 节点）、`014-weather`（138 节点）、`017-chat`（12 节点，SQLite + CSPRNG，点击 `登录` `changed=True`）、`023-realworld`（38 节点）、`024-charts`（16 节点，点击 `导入` `changed=True`）。补齐 `View::Video` 上游事件回调、`progress_bar` 隐式 `_frac` `onseek`、`fs.write`、`Env.local_data_dir()`、`auto.rand`、`auto.sqlite`（内置 `rusqlite`）、顶层 `design {}`、SVG `<text>` 与 `src/back/` 自动路由。
- **Wave 3（6 款，18/18 PASS，`817a5195`）**：`028-launcher`（9 节点，点击 `changed=True`）、`auto-tools`（67 节点，点击 `⚙` `changed=True`）、`027-file-manager`（`auto-explorer`，1.58 MB 单文件分块前端语法校验，125 节点，点击 `显示/隐藏侧栏` `changed=True`）、`os-config`（14 节点）、`auto-lookup`（14 节点，点击 `查询` `changed=True`）、`acs-studio`（44 节点，挂载 `downloadsfp` + `lookupfp` 双 Brick，点击 `Layout` `changed=True`）。补齐 `View::Terminal`、`Term.engine_*`、反引号模板字符串、完整 `http.{put,post,delete,post_json_reply}`、`fs.{parent,filename,ext,open_default}`、`select`/`option`/HTML 表格/`input[type=checkbox]`、工作区兄弟依赖回退与长方法链临时变量溢出保护。
- **Wave 4（5 款，15/15 PASS，`570fc638` / `96bdea69ad`）**：`026-database`（16 节点，点击 `打开` `changed=True`）、`013-todo`（70 节点，点击 `收件箱` `changed=True`）、`auto-get`（49 节点，点击 `新建下载` `changed=True`）、`015-notes`（75 节点，点击 `Quick card` `changed=True`）、`018-book-reader`（30 模块 / 124 单元 / 5 原生 Rust sidecar + `notesfp` Brick，47 节点，“我的书架”正常呈现）。补齐跨单元分派偏移由 `100` 迁移至 `1000` 彻底隔离宿主操作码 `100..=103`、缺失主题安全回退、前端跳过非 `#[api(...)]` 属性（如 `#[test]`）、`zip.*`（op 103）、`http.{upload_*,file_response}`、`fs.walk`、`doc-surface`/`scroll-anchor` 原生容器投影、`rust_sidecar.deps` 依赖注入（含 `extern fn` 按 Rust 签名传递 `&str`/`String` 及非 Windows 宿主临时构建目录内的 `windows` WinRT 不可用桩 crate）。
- **Wave 5（3 款，9/9 PASS，`570fc638`）**：`auto-term`（18 节点，`auto.term` 29 项宿主操作码，无 `extern fn` 时自动跳过原生 `term.rs` sidecar 冲突）、`auto-scape`（30 节点，无 `Init` 消息守卫与 `List<RecordType>` Store 识别）、`jade-garden`（24 节点，点击 `Reconnect` `changed=True`）。
- **回归与边界说明**：
  - `op 100 → 1000` 偏移升级后，对 `017-chat`、`039-syslog`、`014-weather` 进行无缓存全量三路重编与 X11 抽检复验（`plan-artifacts/aace-spark/autoos-apps-op1000-reverify/custom/report.json`），**9/9 全部通过**；`auto-ui` 76/76 与 `auto-lang` 21/21 Python 单元测试全绿通过。
  - **诚实边界**：`auto-musk`（`../auto-musk/front/ace`）在 Spark 尚未检出，记为 `1/32` 未覆盖；`auto-get`、`os-config`、`jade-garden`、`auto-scape` 为独立离线态实窗验证（外部守护进程/远端后端按离线降级路径运行）；`018-book-reader` 的 `reader_assist.rs` 中 WinRT 离线 TTS 在 Linux ARM64 经构建期桩返回 `tts_engine_unavailable`（Windows 侧保持链接原生 `windows` crate），`<doc-surface>` 以原生 AutoUI 容器渲染（零 WebView）。

### 2027-01-02 · Spark Linux ARM64 试点（r20：7 款重点 AutoOS 应用 21/21 深层交互 E2E 闭环与 6 项通用缺陷修复）

在双仓主线合并推送（`auto-lang@8e6db1dfbe`、`auto-ui@5061aca6`）后，跳过尚在开发中的 `auto-musk`，为 7 款重点 AutoOS 应用构建统一多步深层交互 E2E 套件 `scripts/test_aace_autoos_deep.py`（全链路零修改任何应用/示例/包源码与 Cranelift 后端），在 Xorg `DISPLAY=:1` 实窗下强制校验无 `panicked at`、无 `event aborted`、真实磁盘/SQLite 重开持久化及 `AUTOUI_AACE_TRACE` 事件轨迹，取得 **7 款 × 3 后端（AAV / AAC Release / AA2R Release）= 21/21 路全通**（总耗时 `1m24s`，报告与 21 张截屏归档于 `/home/zpm/autostack/plan-artifacts/aace-spark/autoos-deep-e2e/report.json`）：

- **7 款重点应用深层实测覆盖（21/21 PASS）**：
  1. **`013-todo`**（6 步，AAV `3.74 s` / AAC `3.64 s` / AA2R `3.65 s`，三路截屏 SHA-256 `66cf87fa...` 100% 一致）：空库启动 → 新建任务 1（校验 `todos.db` 与 `VACUUM INTO` 产出 `todos.db.bak` 且无中止）→ 切看板新建任务 2 → 列表视图与搜索过滤 → 关窗另起新进程重开确认 SQLite 两条任务完整恢复。
  2. **`015-notes`**（6 步，AAV `4.31 s` / AAC `4.30 s` / AA2R `4.30 s`，三路截屏 SHA-256 `dc772b80...` 100% 一致）：空库启动 → 新建并编辑标题/正文保存笔记 1（`inbox.db` 落盘）→ 新建保存笔记 2 → 搜索过滤 → Quick card 切换 → 重开新进程验证两条笔记完整恢复。
  3. **`026-database`**（7 步，AAV `3.77 s` / AAC `3.75 s` / AA2R `3.76 s`）：连接真实临时 SQLite 库（`users` 3 行 + `projects` 2 行）→ 左侧 TreeView 自动加载表树 → 点击 `users` 核对数据行（`Alice`/`Bob`/`Carol`）→ `Schema` 核对 DDL（`INTEGER`/`TEXT`/`role`）→ `SQL` 执行 `SELECT LIMIT` → `写语句(应拒绝)` 校验只读保护生效且真实库行数未变 → 关闭连接。
  4. **`027-file-manager`**（7 步，AAV `4.68 s` / AAC `4.63 s` / AA2R `4.65 s`）：隔离临时目录启动 Tick 加载真实目录（`docs`、`alpha.txt`、`beta.md`，默认隐藏 `.hidden_note`）→ 隐藏文件开关（`3 → 4 → 3` 项）→ 搜索过滤 `beta` → Grid/List 视图切换 → 双栏 `面板 R` → 预览与侧栏切换。
  5. **`auto-term`**（8 步，AAV `3.09 s` / AAC `3.09 s` / AA2R `3.09 s`，三路截屏 SHA-256 `4ba0b969...` 100% 一致）：初始 `pane-1` → `+` 新建标签 `shell 2` → `横分`（2 pane）→ `竖分`（3 pane）→ `Zoom` 放大与还原 → `关Pane`（2 pane）→ 切回 `shell 1` → `◐` 配色切换（`SchemeToggle` 轨迹校验）。
  6. **`auto-scape`**（6 步，AAV `3.08 s` / AAC `3.07 s` / AA2R `3.07 s`，三路截屏 SHA-256 `429764cb...` 100% 一致）：Gallery 初始态 → 地址栏编辑提交（`EditAddress` + `SubmitAddress`）→ 目录过滤（`FilterCatalog("calendar")`）→ Chrome 按钮（`NewTab`/`FavoriteAdd`/`ToggleFavoritesPanel`/`MenuToggle`）→ 绑定快捷键 `Ctrl+T`/`Ctrl+H`/`Ctrl+L` → `AUTOUI_AACE_TRACE` 校验全部 9 条事件与 `cmd_seq=9`。
  7. **`018-book-reader`**（8 步，AAV `5.32 s` / AAC `5.34 s` / AA2R `5.24 s`，三路截屏 SHA-256 `0be0798a...` 100% 一致）：书架初始态 → 添加示例书（`AACE Deep Reader Guide` / `AutoStack`）→ 进入阅读页第 1 章（`第 1 / 3 章`）→ `下一章` 翻至第 2 章（`第 2 / 3 章`）→ `← 返回` 进入书籍详情页（`/book/4`，`共 3 章`）→ `我的书架` 返回书架并打开 `阅读统计` → `偏好设置` 切换 `大号` + `紧凑` → 关窗重开新进程核验 `storage.json` 设置持久化。
- **深层交互暴露并修复的 6 项通用缺陷**：
  1. `scripts/aace_store_host.rs`：`fs_op`（`sub 13/14/15/16/27/35`）对齐 `auto_native_std::fs` 非中止返回码（`0`/`-1` 或 `bool`），避免 `fs.delete` 清理不存在的 `.bak` 时中止 `013-todo` 事务。
  2. `scripts/aace_store_host.rs` + `scripts/aace_store_compile.py`：`binary()` 算术由 `i32` 升级为受检 `i64`（溢出再降 `f64`），`valid_fields` 使用 `as_i64().is_some()`，修复 `027-file-manager` 等毫秒时间戳差值类型校验失败。
  3. `scripts/aace_store_ir.py`：对 `member`/`index` 接收者的可变列表方法（`push`/`remove`/`pop`/`set`/`sort`）执行 `self.assign(owner, recv)` 写回并跳过裸 `v\d+` 语句发射，修复 `026-database` `r.objects.push(oi)` 丢失。
  4. `scripts/aace_store_view.py`：由 `p.key_bindings` 生成 `Component::key_bindings()` 与大小写兼容的 `key_message()`，打通 `auto-scape` 等应用的 `bind { "Ctrl+..." -> .Msg }` 快捷键派发。
  5. `scripts/aace_store_ir.py` + `scripts/aace_store_compile.py` + `scripts/aace_store_host.rs`：补齐 `local_call` 非串返回 JSON 序列化（`api(18, ...)`）、URL 路径参数 `int` 强转（`api(43, ...)`）、运行期动态 `GET /api/...` 本地无参端点分派器，以及 `op 3` 数组槽 `V::Null -> []` 与非 `try` 块 `lookup`/`json.parse` 安全空值降级，打通 `018-book-reader` 四页全路由流转。
  6. `crates/auto-ui-runtime/src/ui/code_editor/core/ape.rs`：为 7 处穷举匹配补齐 `Payload::NativeCdylib`，适配 `auto-lang/master` PLAN-1587；同步将 `scripts/verify_autoos_apps.py` 单路编译超时放宽至 `2400 s`（覆盖 `027-file-manager` AA2R 约 `1273 s` 编译）。
- **回归验证**：`auto-ui` Python 单元测试 82 项（73 ok / 9 skipped，0 失败）、`cargo check --offline -p auto-ui-runtime --lib` 全绿通过，双工作树零符号链接。

### 2027-01-02 · Spark Linux ARM64 试点（r21：`scripts/aace_*.py` 编译管线全量纯 Rust 下沉与替换 RACE 默认路径准备）

在不修改任何 `auto-os/apps/*`、`examples/`、`packages/` 源码与 Cranelift 后端、且保持现有 `AUTO_UI_IMPL=rust` 默认值及全部 PLAN-157 / PLAN-299 / PLAN-300 护栏单测零退化的前提下，将整个 AACE 桌面编译管线由 Python 脚本正式下沉至 `crates/auto-ui-tools/src/aace_pipeline/`，彻底消除 `auto-ui-tool aace-desktop` 运行时对 Python 解释器的依赖：

- **纯 Rust `aace_pipeline` 模块架构（`crates/auto-ui-tools/src/aace_pipeline/`）**：
  - `sdk_compile.rs`：直接驱动 offline `m8.aace-sdk/1` 的 `aac`（HIR/MIR/AQ01+AR01 `blake3` 桥接协议/ELF64 与 COFF 校验/`ar rcs`）、`aa2r`（含 `project_aac_hir_to_aa2r` 投影）、`aav`（内嵌恢复 VM 与 `ABC_BYTES`），带有限并发 `std::thread::scope` 与 Linux AAC `mn_typed_trap`。
  - `project_stage.rs`：进程内直调 `auto_ui_compiler::design_tokens::theme_tree` 生成 `palettes.json`（<1 ms，省去外部 `aace-palettes` Cargo 子工程构建）；静态宿主模板（`aace_app_window.rs` / `aace_store_host.rs` / `aace_app_host.rs` / `editor_{bridge,outline,anchor}.rs` / `palette.rs` 等）全部经 `include_str!` 编译内嵌。
  - `frontend.rs` & `package.rs`：AGE `ui-frontend` 并发解析、Store 语法规范化、>180 KB 超大单文件分块校验、完整 `pac.at` / 主题 / 依赖 / 路由 / 后端端点 / Brick / Rust sidecar 解析（含参数化 `style` 配方）。
  - `app_ir.rs` & `app_view.rs`：非 Store 桌面 IR 降级、1-hop 叶子去重分区器（非 Store 24 KB / Store 16.5 KB 复用）与 `Component` 生成。
  - `store_ir.rs` & `store_compile.rs` & `store_view.rs`：Store 全量词法/表达式/声明/多宿主组件属性同步/`try-catch` Arena 检查点/全套 103 项宿主操作码（`Http.*` 本地与远端、`sqlite`/`rand`/`fs`/`file`/`http`/`Term`/`zip`/`image`/`sys`/`code_editor_*`/`engine_*`/`diff_*` 等）/`extern fn` sidecar 桥接/异步只读挂起与 `expr_ref` 零克隆视图优化。
  - `shell_pack.rs`：纯 Rust 生成 `auto-os/shell/*.at` 5 面同进程库（`Desktop` / `DesktopSurface` / `Switcher` / `NotificationCenter` / `DashboardPanel`）及外置合成器客户端 `aace-shell-client`。
- **正式 CLI 与 RACE 替换入口准备（`aace_desktop.rs` + `run_vm.rs`）**：
  - `auto-ui-tool aace-desktop <check|build|run|shell-pack>` 默认全量走纯 Rust 管线（`AUTO_AACE_DRIVER=python` 仅作差分对比回退保留），`find_ui_root` 不再强依赖 `scripts/aace_app.py`。
  - `run_vm.rs::execute_aace_desktop_entry` 新增 `AUTO_UI_IMPL=auto` + `AUTO_UI_AACE_PIPELINE=native` 路径，将 `AUTO_UI_ENGINE=ace|ac|a2r` 映射为 AACE `aav|aac|aa2r`，在 `cache/aace/<target>/<sdk_digest>/<engine>/pkg-<pkg_sha16>/` 下按包摘要隔离复用产物并记录 `race_invocations=0`、`stage="aace_native_executed"`，零回退 RACE。
- **零 Python（`AUTO_AACE_PYTHON=/bin/false`）全量实机验证**：
  - **Rust 单元测试**：`aace_pipeline`（含非 Store `002-counter` 与 Store `013-todo`/`018-book-reader` IR+View 实测）、`aace_desktop`（7/7）、`run_vm::plan157`（4/4）全部绿灯。
  - **非 Store 5 路**：`002-counter`（AAV / AAC / AA2R 均 `10 view nodes`）、`012-clock`（AAC `28 view nodes`）、`AutoCalc`（AAC 389 函数 `100 view nodes`）全部零 Python 通过 `--self-check`。
  - **7 款重点 AutoOS 应用 × 3 后端 = 21/21 零 Python 重编与 X11 深层多步交互 E2E 全通**：在 `AUTO_AACE_PYTHON=/bin/false` 下全量重编 `auto-todo`、`auto-notes`、`auto-database`、`auto-explorer`（1.58 MB 单文件）、`auto-term`、`auto-scape`、`auto-reader`（30 模块 + 5 Rust sidecar + `notesfp` Brick）全部 21 份二进制，经 `scripts/test_aace_autoos_deep.py` 在 `DISPLAY=:1` 实窗取得 **21/21 PASS**（报告归档于 `/home/zpm/autostack/plan-artifacts/aace-spark/autoos-deep-e2e-native-rust/report.json`），零 `panicked at`、零 `event aborted`。
  - **5 面 `shell-pack` 零 Python**：`AUTO_AACE_PYTHON=/bin/false auto-ui-tool aace-desktop shell-pack .../auto-os/shell --backend aac --verify --build-client` 全通，离线 `cargo test --release` 4/4 通过且 `aace-shell-client --self-check` 输出 `aace-shell-client OK backend=aac faces=5`。
  - **`run-vm` 替换路径零 Python**：`AUTO_AACE_PYTHON=/bin/false AUTO_UI_IMPL=auto AUTO_UI_AACE_PIPELINE=native AUTO_UI_AACE_HEADLESS_VERIFY=1` 下对 `002-counter` 实测 `ace` / `ac` / `a2r` 三路冷构建 + 热缓存复用 6/6 全通，JSONL 轨迹确认 `race_invocations=0` 与 `cache/aace/` 隔离。

### 2027-01-02 · Spark Linux ARM64 试点（r22：默认切换至 AACE 原生入口 + 标准离线工具链打包发现，保留 RACE 显式逃生舱）

在暂不退役 RACE（显式 `AUTO_UI_IMPL=rust` 仍完整保留）的前提下，完成默认入口切换与脱离 `plan-artifacts/` 的标准工具链发现闭环：

- **默认入口切换（`crates/auto-ui-tools/src/{run_vm.rs,bin/auto_ui_tool.rs}`）**：
  - `resolve_desktop_ace_impl()` 默认值由 `Rust` 切至 `Auto`（未设 `AUTO_UI_IMPL` 即走 AACE；显式 `AUTO_UI_IMPL=rust` 保持 RACE 逃生舱；非法值继续 fail-closed 且 `race_invocations=0`）。
  - `execute_aace_desktop_entry` 默认启用纯 Rust 原生管线（`ace`→AAV / `ac`→AAC / `a2r`→AA2R），仅在显式设置 `AUTO_UI_AACE_PIPELINE=aav-dispatch|legacy` 时走旧直连 `bin/aav age-dispatch` 路径。
  - `auto-ui-tool run-vm [dir]` 在未设 `AUTO_UI_ENGINE` 时默认选用 `ac`（AAC Release），`run_vm_ui_flow` 在非托管 CLI + AACE 模式下直接进 `execute_aace_desktop_entry`，免除冗余 split-mode axum 后端编译。
- **标准离线工具链打包与统一发现（`crates/auto-ui-tools/src/aace_desktop.rs`）**：
  - 统一 `discover_sdk_root` / `discover_frontend` / `discover_vm_src` 发现链（同时被 `aace-desktop` 与 `run_vm` 共享）：`--sdk/--frontend/--vm-src` > `AUTO_AACE_SDK` / `AUTO_AACE_SDK_ROOT` / `AUTO_AACE_FRONTEND` / `AUTO_AACE_VM_SRC` > `AUTO_AACE_HOME` > `auto-ui-tool` 同目录并置 > `~/.auto/aace` > `$XDG_DATA_HOME/auto-stack/aace` > `<workspace>/target/aace-toolchain` > 历史 `plan-artifacts/`（并支持 `AUTO_AACE_NO_AUTO_DISCOVER=1` 供 fail-closed 负例测试隔离）。
  - 新增 `auto-ui-tool aace-desktop install-toolchain [--out <dir>] [--json]`：将离线 `m8.aace-sdk/1`、AGE `ui-frontend` 与 AAV `vm-src` 安装并复验至 `~/.auto/aace`（生成 `toolchain.json` 记录 `sdk_digest` 与 `frontend_sha256`）。
- **零环境变量 & 零 Python 实机验证**：
  - 已执行 `auto-ui-tool aace-desktop install-toolchain` 完成 `/home/zpm/.auto/aace/{sdk,bin/ui-frontend,vm-src,toolchain.json}` 安装与自检（`sdk_digest=d44380cd6153...`、`vm_src_files=23`）。
  - 全量单测：`aace_pipeline` **8/8**、`aace_desktop` **9/9**、`run_vm` **25/25** 全部通过。
  - 清空全部 `AUTO_UI_*` / `AUTO_AACE_*` 环境变量并设置 `AUTO_AACE_PYTHON=/bin/false`：`aace-desktop check`（AAC/AAV）全部命中 `~/.auto/aace`（含 `sdk`、`bin/ui-frontend` 与 `vm-src`）；默认 `auto-ui-tool run-vm examples/ui/002-counter`（`Counter OK, 10 view nodes`）与 `auto-ui-tool run-vm examples/ui/013-todo`（`Todo OK, 32 view nodes`）均零 Python、`race_invocations=0` 通过。

## 10. 待澄清事项
正式取号、跨平台及纳入默认入口后置。Hello 的 AV 结果不用于认定 Calc、通用 UI 或 Release 性能已通过。
