# AutoUI 桌面 Release 路线 · AC 与 A2R 移交 AACE

2026-12-31 更新 · **候选，未取号**。按[宿主设计](m3-linux-runtime-and-delivery.md#desktop-parity)实施。[语言仓路线](https://github.com/auto-stack/auto-lang/blob/master/docs/design/strategy/v06-m9-m13-delivery-roadmap.md#desktop-parity)负责实现选择、受检语义、AAC 和 AA2R 产物、跨平台交付及整体评审。本页负责 UI 和应用测试。产品继续默认使用 RACE。

<a id="spark-handoff"></a>

## Spark 接续点 · 2026-12-31

**Windows x64 试点到 019。下一项是 020 Music Player。** Spark Linux ARM64 尚未完成三路桌面验证。从 `auto-lang` 和 `auto-ui` 各自的 `master` 接续，两仓平级放置。原 `fix-aace-hello` 的 Windows 验证代码基线为 auto-lang [`50a862b36f`](https://github.com/auto-stack/auto-lang/commit/50a862b36fcfc490ce60d3aa9f8f54b17160d048)、auto-ui [`663a8bd032`](https://github.com/auto-stack/auto-ui/commit/663a8bd032bcbf80d4fbb7b537298c37a4adb238)。沿用原示例源码，Cranelift 优化由另一条工作线处理。

[语言仓接续步骤](https://github.com/auto-stack/auto-lang/blob/master/docs/design/strategy/v06-m9-m13-delivery-roadmap.md#spark-handoff)说明 SDK、目标平台和产物检查。主线包含 [AC 与 A2R 桌面实验](../../plans/local-desktop-ac-roots.md) 和 [AACE 试点](../../plans/local-aace-hello.md)。保留 `codex/spark-desktop-handoff` 与 `fix-aace-hello` 作历史对照。下面的 Calendar、Edit、Jade 表格记录完整应用，016 是独立的日历示例。

### 从空目录复核

新环境在共同父目录执行以下命令。已有检出时，先确认各仓位于干净的 `master`，分别执行 `git pull --ff-only origin master`，再从两仓的共同父目录运行最后四行。若无法快进，先核对本地独有提交。

```sh
git clone --branch master git@github.com:auto-stack/auto-lang.git auto-lang
git clone --branch master git@github.com:auto-stack/auto-ui.git auto-ui
git -C auto-lang rev-parse HEAD
git -C auto-ui rev-parse HEAD
(cd auto-lang/scripts && python3 -B -m unittest test_aace_store_service)
(cd auto-ui/scripts && python3 -B -m unittest test_aace_store_package test_aace_store_view)
```

本轮在 Windows 重跑了这两组检查，分别通过 6 项和 14 项。它们覆盖服务绑定、包解析和视图生成，不会构建或启动桌面程序。本次离线 Cargo 清单检查还用到了同级的[auto-parser `ec94e2357`](https://github.com/auto-stack/auto-parser/commit/ec94e23571cce8c454720160e29eb6a81109a027)、[auto-down `ec81459e1`](https://github.com/auto-stack/auto-down/commit/ec81459e1beb996235032d3f077124276cb858ab)、[auto-web `f5ea2536d`](https://github.com/auto-stack/auto-web/commit/f5ea2536d59ec9147fb449eab28cabcbab81c5ae)。历史记录中的 `D:/autostack/` 指原验证机，Git 分支不含当地 SDK、EXE、截图或测试缓存。

### Spark 验证顺序

1. 先让 [构建入口](../../../scripts/aace_app.py) 和 [窗口检查](../../../scripts/test_aace_demo_window.py) 识别本机可执行文件和窗口。用 001 Hello、002 Counter 核对首帧、点击、状态和重绘，再复验 018 的读写和 019 的离线视频。窗口关闭、重开和子进程退出分别计时。
2. [比较器](../../../scripts/check_aace_demos.py) 当前只登记到 019。按下表一次接入一个场景，先运行 AAV，再以同一包生成 AAC 和 AA2R 的原生 Release。沿用 [016–019 用例](../../../scripts/test_aace_pages_window.py) 的隔离存储、断言和退出检查，另为每项写出独立预期。
3. 每个场景保留平台、两仓提交、包摘要、三个产物的身份、事件及状态、窗口截图和退出结果。遇到差异，记录首次出错的输入、阶段和日志，修复后重跑该场景。示例原有缺陷单列。当前 020–024 均待验。

| 顺序与源码 | 先验证的行为 | 容易漏掉的情况 | Spark ARM64 三路状态（2026-12-31，本地未推送） |
|---|---|---|---|
| [020 Music Player](../../../examples/ui/020-music-player) | [包声明](../../../examples/ui/020-music-player/pac.at) 的媒体根为 `E:\Music\`。先在测试宿主映射到隔离目录，再验扫描、队列、播放、暂停、定位和换曲 | 空目录、无效媒体、后台恢复、关窗释放。分别检查真实播放位置与 UI 计时 | **已通过**（AAV/AAC/AA2R，17 步 + 缺失目录恢复，真实 `libmpv.so.2` 播放/暂停/定位/音量/静音/倍速，VTree 与业务状态一致） |
| [021 Blog Viewer](../../../examples/ui/021-blog-viewer) | 分类、列表进详情、编辑校验、发布和返回 | 失败提交不丢草稿，返回后列表与详情一致 | **已通过**（AAV/AAC/AA2R，22 步 + 重启持久化，零 PNG 差异 `[]`） |
| [022 Kanban](../../../examples/ui/022-kanban) | 新增、跨列移动、删除和重新载入 | 按卡片 ID 核对同名条目，防止重复或丢失 | **已通过**（AAV/AAC/AA2R，9 步含同名双卡 ID 消歧 + 重启持久化，零 PNG 差异 `[]`） |
| [023 RealWorld](../../../examples/ui/023-realworld) | 用隔离测试账户验证登录、资料、文章及退出 | 切换用户后旧页面和旧回复不得写回当前状态 | **已通过**（AAV/AAC/AA2R，22 步 7 路由双 Store 真实鉴权与密码脱敏 + 重启持久化，零 PNG 差异 `[]`） |
| [024 Charts](../../../examples/ui/024-charts) | 编辑数据、切换图表并核对几何与截图 | 空序列、单点、零值、缩放后重新布局 | **已通过**（AAV/AAC/AA2R，9 步四类矢量 SVG 图表 + 流式 Tick 重算 + Reset，零 PNG 差异 `[]`；空序列/缩放重排待补） |

**两次退出超时仍待定位。** 018 AAV 重开读回成功后、019 AAC 从独立目录播放并返回后，各有一次关窗超时。两例均以相同 EXE 和时限连过三次。复现时记录关闭请求、存储完成、播放器释放和进程退出的时间。019 使用本地四秒无声样片和 libmpv，未验证公网媒体或音频。017 仅验证包内回复和历史记录，远端订阅未验。

## 完整应用的现有证据

下表按 `pulse/latest/source-evidence.json` 中的清单逐文件核对提交内容。86 份应用源码摘要一致。两条旧链有同源实窗与交互记录，部分业务路径仍未覆盖。两条新链当前缺少对应应用的整包记录。

| 应用与原始输入 | RACE 的 AC | RACE 的 A2R | AACE 的 AAC | AACE 的 AA2R |
|---|---|---|---|---|
| Calendar 0.5.2 · `2baf180`（原表 `da2bd5ee`）· 11 份 | 导航及选定异步读 | 导航 | **Spark ARM64 已通过**（`44.06 MiB`，自检 `401 ms` / `600` 节点；X11 四视图+跨月+新建落盘+重开恢复 `3197 ms`，与 AAV/AA2R 三图逐像素一致；未测在线 ICS/远端异步） | **Spark ARM64 已通过**（`42.69 MiB`，自检 `382 ms` / `600` 节点；X11 同场景 `2710 ms`，三图逐像素一致；未测在线 ICS/远端异步） |
| Edit 0.5.2 · `5cb23df` 的 `specs/auto-edit` · 16 份 | 切换与会话恢复 | 切换与会话恢复 | **Spark ARM64 已通过**（`45.06 MiB`，自检 `100` 节点；X11 读盘双标签切换+Console+`auto-edit-session.json` 落盘与重开恢复 `871 ms`，与 AAV/AA2R 三图与会话 JSON 一致） | **Spark ARM64 已通过**（`43.75 MiB`，自检 `100` 节点；X11 同场景 `908 ms`，三图与会话 JSON 一致） |
| Jade 0.6.2 · `3430bde` · 59 份（含 `rust_sidecar` `jade_windows`） | 查找、阅读与草稿恢复 | 查找、阅读与草稿恢复 | **Spark ARM64 已通过**（`51.06 MiB`，自检 `24 ms` / `222` 节点；X11 知识库读盘双页+`autodown-core` 大纲+只读预览+经 `jade_windows` sidecar 写入今日笔记+分屏+重开恢复 `719 ms`，3 份 AURA 树与 `initial`/`restored` 截图与 AAV/AA2R 逐像素一致；未测在线 AI 补全与极端断电草稿冲突） | **Spark ARM64 已通过**（`46.37 MiB`，自检 `16 ms` / `222` 节点；X11 同场景 `696 ms`，3 份 AURA 树与 `initial`/`restored` 截图与 AAV/AAC 逐像素一致；未测在线 AI 补全与极端断电草稿冲突） |

每格更新时附运行平台、实现和产物摘要、调用路径、独立预期及报告。原型来源见下节，计量范围见 §3。

## 1. 第一批先保住哪些行为

Windows x64 原型保存在 `local/desktop-ac-roots`。下表使用该分支的提交与相对路径，AutoUI 快照为 `0b3833d9d`，配套 auto-lang 为 `bd0fa30620`。两仓的 `docs/plans/local-desktop-ac-roots.md` 各自记录试验。现在能确认的是旧实现的局部行为，以下 AACE 桌面项均待验证。先在有版本记录的测试目录保留原始输入、独立断言、操作序列、失败样本和离线驱动。临时目录消失后仍要能复现。

| 现有证据与定位 | 迁移时如何处理 | 最小验收和反例 |
|---|---|---|
| Calc 表达式 `5ce515ca3`，动态值 `58e9dc074`。`crates/auto-ui-compiler/src/ui_gen/rust.rs` 与 `crates/auto-ui-compiler/tests/rust_conditional_styles.rs` | 以同一源码验证普通表达式、条件、值闭包、循环内 class 和会话 JSON。比较受检树、输出与运行结果，发现通用表达式差异交 AA2R | 两组括号反例均须通过。数字 id 为 7 时保留 `jade-graph-hop-7`。显式 `str()` 和 `to_str()` 保留数字与布尔，文件中光标位置仍是整数 |
| 静态视图 `b6d6ab445`、`593505439`、`5189e4245`，`tools/ac-desktop/fixtures/view_projection/` | 优先迁移 `scalar.at`、`rowstyped.at`、`tree.at` 和 `test.rs` 的断言。逐步改为根据受检类型生成投影 | 重放原 48 次事件和视图构建，比较节点、文本和交互结果。None、0、false、空串可区分。嵌套列表按记录类型取内层文本。错载体、多元素可选值和截断记录不能部分更新 |
| 多根、Store、子件与时钟，`9d19074c4`、`7d96033de`、`fbbbbf132`、`3c127b3f6` | 对照各自的静态根和模块实例入口，验挂载、路由与声明顺序。复用只读投影前确认根代次和借用期 | 两根同名字段交错写入，重排带键列表、销毁重建、迟到回调、独立计时器及回滚。核 setup、Init、watch 的顺序与次数，不串写、不漏事件 |
| 消息、快照与服务，`fbd1f4bbb`、`33a2fea07`、`7d8fffa29`，`tools/ac-desktop/{linked_store.py,ac_root.rs,service_link.py}` | 优先验证同一宿主能否消费两种实现。保留去重的载荷、独立外层消息、嵌套只读借用、写时分离、导入表裁剪和受检帧。缺失导入应明确报错 | Jade 同时打开 Canvas、Health，交叉关闭只影响目标。重建原 1,867 条服务请求对照集，核结果、顺序、次数与失败帧。文件存在性及外部修改每次可见 |
| 只读异步，`5f41609d6`、`16ecdaf11`，`async_ui.py`、`async_events.rs`、`async_calendar_probe.rs` | 先保留明确启用的 Calendar `RunSearch`、`ExportIcs`。限无其他计时器且只使用 HTTP 服务的根，每次一个确定性 GET。后台持有请求，首次尝试回滚，收到合法结果后重入，关闭后丢弃过期结果 | 阻塞回复时窗口仍能绘制。核票据、根代次、版本、序号、URI 和请求次数。每次只提交一个 GET，后续分派保序。覆盖 256 个排队分派及溢出、失败、关窗、空闲后停止 8 ms 轮询。POST 与多副作用处理器保持同步 |
| 关窗和 Edit 会话，UI `b3813ed43`，auto-edit `c611e75`、`7a4ee35`、`e25ebf4` | 保留应用的合并保存策略。复跑 `tools/bench/session_persistence.py` 与 `session_close_window.py`，核真实关闭按钮和重启后状态 | 普通单栏连续切换合并写入，分别核对结构变更、脏备份和关窗的即时保存。末次保存后解析文件核标签和光标。模拟写失败再恢复。分别计事件、到期等待与最终落盘，禁止用遗漏保存换速度 |
| Jade 草稿，auto-jade `e49aefe`、`ea1e431` | 在应用侧保留前后端盘符路径判断。复跑 35 个路径用例和 `tools/bench/native_draft_recovery.rs`，每格独立数据目录 | 外部文件确认检查点后以 86 退出，另起进程恢复为独立脏副本，原文逐字节不变。拒绝盘符相对路径。UNC、设备路径、断电和检查点前中断另记未验 |

**括号反例。** 取 a 真、b 假、c 假，`(a || b) && c` 得假。取 a 假、b 假、c 真，`a && (b || c)` 得假。用计数验证短路。去掉括号的版本均得真。两路都运行程序并比对结果，避免只检查生成文本。

## 2. 依赖与退出条件

| 顺序 | 实施内容 | 可以交给下一步的证据 |
|---|---|---|
| Hello 与 Counter 的共同基线 | [本地试点](../../plans/local-aace-hello.md) 与 [语言侧](https://github.com/auto-stack/auto-lang/blob/master/docs/plans/local-aace-hello.md) 从 pac.at 读取主题依赖、标题与尺寸，复用原始组件和受检视图 | AAV、AAC、AA2R 真窗均通过。对比 9 次可见按钮 press、3 次按键及 13 份模型、文本、主题和截图 |
| 两个示例的 AAC 和 AA2R | 标量模型和事件由各自后端编译，布局与事件路由生成 Rust，官方主题预编译，复用同一 AutoUI 渲染层 | 四个 Windows Release 程序在只有 EXE 的目录中、禁起子进程时运行。默认 CLI、任意组件、跨平台及系统鼠标坐标验证仍需独立证据 |
| Calc 2.1.1 原文试点 | [桌面驱动](../../plans/local-aace-hello.md) 已核对七个模块、53 个样式、21 个带参消息和 74 个条件视图。109 个处理器和 282 个工具函数分别由 AAV、AAC、AA2R 执行。计算属性、布局和宿主服务共享 | Windows x64 原生两路单文件隔离通过，三路各 10 组真窗交互、74 条事件与 12 张截图一致。后续把布局读取、宿主回调与资源错误统一进公共接口，另测长会话、更多组件和 Linux |
| Calc r5 事件与重绘 | [Windows r5 记录](../../plans/local-aace-hello.md#windows-r5)中两路原生数字事件约 4–6 μs，转 Iced 控件树约 4.6 ms。等号事件含同步存储约 5 ms，内存对照约 55–66 μs。程序员模式首次视图耗时 AAV 19.59 ms，原生约 0.18 ms | 试验带持久性约束的合并及后台写入，覆盖重开、失败与退出刷新。测键盘和样式复用以及局部失效，保留焦点与主题反例。补齐布局与呈帧时间戳。同一旧文件的按键至捕获由 41 ms 变为 433 ms，捕获计时不能代表处理器耗时 |
| Calc r6 复测 | [Windows r6 记录](../../plans/local-aace-hello.md#windows-r6)已缓存主题解析，试点对纯文本按钮网格复用控件、布局与 WGPU 绘制命令。单独开关复用后，后续更新耗时降低 28.5%–33.3%。新增偏好写入线程与退出冲刷 | 文件提交和事件返回分开验收。强制结束可能丢失在途修改。保留同步存储入口。按键到捕获 P90 约 58 ms，未见稳定下降。继续跟踪首帧、驻留、实际呈帧、未提交写入窗口及原生体积 |
| 原始示例 r7 | [Windows r7 记录](../../plans/local-aace-hello.md#windows-r7)从 001–010 统一验证主题、内联按钮与按键、双向数值编辑、表单校验、跨包样式、只读 FAQ 和受控多行输入。未指定尺寸时使用普通桌面窗口 | 先做宽页缩窗与窄窗内容测量、焦点与 IME，继续多参数事件、时钟调度、可变列表、Store 生命周期。逐项核对三路事件、渲染树和截图，避免漏掉文字溢出或与背景同色 |
| 原始示例 r8 | [Windows r8 记录](../../plans/local-aace-hello.md#windows-r8)覆盖 011–015 的三路窗口。新增多参数事件、定时器与 SVG 表盘、动态记录、Store、本地服务和受控标签。Notes 另查实际客户区文字，Clock 单独检查无输入走时 | 优先把视图、动作和命名视图的源码位置收进共享组件表示，替代二次分词。验证多个同类组件的状态隔离、取消和过期回调、后台唤醒与定时事件的区别。016–019 见 r9，保留窗口缩放与 IME 回归 |
| 原始示例 r9 | [Windows r9 记录](../../plans/local-aace-hello.md#windows-r9)覆盖 016–019。三路验证日期组件、输入和重开、路由以及真实 mpv 离线解码。对比截图后补上滚动区域检查，避免仅靠节点树确认可见性 | 从 020 开始检查媒体焦点、播放生命周期、后台恢复和资源释放。继续把兼容前端收敛至共享组件表示，补窗口尺寸、滚动命中、多实例与远程回调测试 |
| Spark ARM64 r10–r14 | 在 Linux ARM64（Xorg + lavapipe）完成工具链适配与复验（001/002/AutoCalc/016–019），打通 `020–041` 全部 15 个交互示例与三款正式产品应用（**`auto-edit 0.5.2`** `5cb23df`、**`auto-calendar 0.5.2`** `2baf180`、**`auto-jade 0.6.2`** `3430bde` 含 `rust_sidecar` 与 `autodown-core`，均原源码零修改）的三路（AAV/AAC/AA2R）真窗与持久化；新增正式 CLI 子命令 `auto-ui-tool aace-desktop <check|build|run>`（`m8.aace-sdk/1` 校验、零回退强制、产物 SHA-256 校验，不改变 RACE 默认值）；落地 AutoCalc 热点与字符串下沉（`root` 宿主调用由 `133,857` 累计降至 `57,478`，跨模块宿主调用 `-99.1%`，AAV 提速 `13.7%–19.4%`、AAC 提速 `5.3%–15.5%`） | 下一步补齐高风险产品桌面能力（Jade 崩溃恢复、Calendar 只读异步挂起、AutoOS 桌面壳五面） |
| Spark ARM64 r15 | 保持零应用源码修改与零 Cranelift 改动，完成三项高风险桌面能力的三路（AAV / AAC Release / AA2R Release）闭环：① **`auto-jade 0.6.2`** 修复 `CodeEditor` `oninput` 文本回读与 `fs.create_dir` 递归创建语义，三路全过 **35 组路径谓词**（`4 workspace + 7 external + 24 rejected`）与**独立进程 exit-86 崩溃恢复**（`x0001/c00001.{body,orig,meta}` 含 `src_kind=external`，原文件逐字节未改、原文件目录零 `.auto-jade/` 泄漏、新进程 `RecoverOpen`→`RecoverCopy` 恢复为独立脏副本）；② **`auto-calendar 0.5.2`** 在 `aace_store_{compile,view}.py` 落地可选只读异步工作线程挂起（`RunSearch`→`events_search`、`ExportIcs`→`export_ics`），三路全过挂起回滚、非阻塞渲染、FIFO 排队（上限 256）、独立根隔离、空查询同步快返、Drop 丢弃及真实 X11 Iced 事件循环订阅投递（`--iced-probe`，8 ms 轮询并在空闲后自动停止）；③ **`auto-os` 桌面壳五面**（`shell.at` 4 边贴边任务栏 / `desktop.at` / `dashboard.at` / `notification_center.at` / `switcher.at`，原源码零修改）补齐独立 `.at` 组件解析与 `View::Popover`（组件/坐标双锚 + 动态 placement）/`spacer`/`taskbar`/`window_thumbnail`/`workspace_preview`/`image`/条件动态样式，三路 15/15 投影协议与 `__desktop_cmd` 总线全通，`shell` 与 `desktop` X11 实窗冷启 `243–270 ms`、实时点击生效、**三路 AURA 树与 PNG 截图逐字节 100% 一致** | 下一步推进 `auto-os` 宿主同进程五面 `shell-pack` 装配与 `auto-ui-tool aace-desktop` Rust 编译驱动收敛 |
| Spark ARM64 r16 | 完成 `auto-os` 同进程五面 `aace-shell-pack` 装配与 `auto-ui-tool aace-desktop` Rust 驱动收敛：① 语言侧 `emit_aac` / `compile_app` 支持可选 `namespace` 命名空间隔离与 `emit_trap` 开关，彻底消除多面同进程链接 `ac8.<hash>.*` 与 `mn_typed_trap` 符号碰撞；② `scripts/aace_shell_pack.py` 从原源码零修改的 `auto-os/shell/*.at` 五面生成单进程 Rust 库（实现 `Component` + `ShellStateAccess` + `FaceProjector<C>` + `ShellSurface` + `mount_face`，与 `crates/shell-pack` 同构），AAV / AAC Release / AA2R Release 三路 4/4 全过 `ShellFaces` 合成器测试（覆盖门 `ensure_covered`、`ShellProjection::interpreted_writes` 全键写覆盖、五面 wire 投影与 `DrawList` 渲染、`InputMsg::KeyPressed` 键盘路由；双面装载耗时 AAV `1.64 ms` / AAC `0.51 ms` / AA2R `0.62 ms`）；③ `auto-ui-tool aace-desktop` 收敛为 Rust 接管编译驱动（Python 侧仅 `--stage-only` 产出 `stage.json`，由 Rust 直接执行离线 `cargo build`、产物安装、SHA-256 溯源、`--async-read <Msg>=<fn>` 与 `shell-pack --verify`），6/6 Rust 单测与端到端实测全通（含 `002-counter` 三路、`auto-calendar --async-read` AAC Release、`auto-os/shell` 三路 `shell-pack --verify` 及零回退负例） | 下一步推进宿主二进制体积收缩与列表/视图细粒度复用优化，以及 Windows x64 / Aunix 双轨复测 |
| Spark ARM64 r17 | 完成 Release 宿主二进制体积归因 + 受控 opt-in 紧凑宿主 profile（`--profile compact`）+ Store `view()` 样式缓存与借用/静态折叠热路径优化（默认 `standard` 路径零改动，零修改应用源码与 Cranelift）：① 归因 `002-counter` AAC Release（`40.37 MiB`）：`.text` `26.16 MiB`（64.8%）、`.rodata` `5.53 MiB`（13.7%）、unwind 表 `.eh_frame`/`.gcc_except_table` `5.16 MiB`（12.8%）；按 crate 符号 99.8% 为公共宿主栈（`core`/`alloc` 单态化 `7.16 MiB`、`rav1e`/`exr`/`image` 解码栈 `3.22 MiB`、`auto_ui_runtime`/`dialect` `2.24 MiB`、`naga`/`wgpu` `1.72 MiB`）；② 在 `aace_link.py` / `aace_app_window.py` / `aace_app.py` / `auto-ui-tool aace-desktop` 新增 `--profile <standard|compact>`（`opt-level="s"` + `lto="thin"` + `codegen-units=1` + `panic="abort"` + `strip="symbols"`，构建缓存隔离在 `target-desktop/compact/`），7 组 A/B 实测（`002-counter` 三路、`AutoCalc` 两路、`auto-calendar` 两路）体积统一收缩 **37.3%–39.0%**（单包节省 `15.6–16.6 MiB`，如 `002-counter` AAC `40.37 → 24.62 MiB`、`auto-calendar` AAC `44.56 → 27.94 MiB`），峰值 RSS 降 `0.4–1.8 MiB`，热链接时间增至 `35–84 s`（故保持 opt-in）；7/7 组 X11 真窗 AURA 渲染树、PNG SHA-256 与实时点击 **100% 逐字节一致**（首帧 `243–245 ms`）；③ `crates/auto-ui-compiler/src/style/mod.rs` 将 `Style::parse` 升级为线程局部按槽位无锁缓存（6-bit 断点+`dark_mode` 槽位、跳过废弃 `unmapped` 克隆、空串零分配快路径），`scripts/aace_store_view.py` 补齐借用路径 `expr_ref`、无堆分配字面量比较与编译期静态样式折叠；`taskset -c 0` 三轮交错 A/B 微基准（8/8 默认/暗色/窄屏三态摘要 `parity=OK`）：`auto-calendar`（293 节点，AAV/AAC/AA2R）`479–486 µs → 141–146 µs`（总提速 **3.33×–3.44× / -70.5%**，纯代码生成优化 **2.26×–2.31× / -56.4%**），`auto-jade`（186 节点，三路）`219–226 µs → 102–106 µs`（**2.12×–2.15× / -53%**），`auto-os/shell`（53 节点，AAC/AA2R）`38.0–38.1 µs → 16.4–16.7 µs`（**2.28×–2.33× / -56.5%**）；同步修复 `auto-lang/scripts/aace_app_ir.py` `partition()` 1-hop 叶子重复内联缺陷（已在 `auto-jade@3430bde` 156 单元三路验证） | 下一步接入 `auto-os` 合成器、裁剪重型宿主依赖并审计双轨交付 |
| Spark ARM64 r18 | 完成三项发行级收尾（零修改 `auto-os`/应用源码与 Cranelift，默认 `ui-iced` / RACE 路径零改动）：① **真实 `ui-desktop` 合成器三路接入**：在 `aace_shell_pack.py` 与 `auto-ui-tool aace-desktop shell-pack --build-client` 生成标准 `--internal-desktop-shell --autodesk-broker=<pipe>` 客户端 `aace-shell-client`，经 `AUTO_UI_TOOL_BIN` 直接驱动未修改的 `ui-desktop` 合成器在 X11（`3840×2560`）下完成 AAV（`24.35 MiB`）/ AAC Release（`21.42 MiB`）/ AA2R Release（`21.42 MiB`）三路五面挂载（`[autodesk-broker] shell attached (dual-surface bg=1 chrome=2 overlays=2)`，壁纸/25 应用图标/4 实时小组件/4 边贴底任务栏实景截屏验证通过，PSNR `43.3–49.0 dB`）；② **重型宿主依赖裁剪 `ui-slim`**：在 `auto-ui-runtime` 新增可选 `ui-slim` 特征（纯 `tiny-skia` + 核心桌面解码 `png/jpeg/gif/webp/bmp/ico`，默认 `ui-iced` 100% 保持原样），配合 `auto-media-core` 精简解码集，在普通依赖图中彻底剔除 `wgpu-core`/`naga`/`ash`/`rav1e`/`exr`/`tiff`/`mundy`；接入 `--profile compact` 非视频路径后，体积较 `standard` 整体减半以上（**-51.3% ～ -53.6%**）：`002-counter` AAC/AA2R `40.37 → 18.75 MiB`、`AutoCalc` AAC `41.31 → 19.43 MiB`、`auto-calendar` AAC `44.56 → 21.69 MiB`、`aace-shell-client` AAC `21.42 → 12.98 MiB`（-39.4%，实测 `400 ms` 真合成器挂载）；无 Vulkan 驱动下纯 `tiny-skia` 真 X11 首帧提速 **2.1×–2.4×**（`246–248 → 101–118 ms`），常驻 RSS 降至 `56.6–84.5 MiB`，4/4 AURA 树与标准版 100% 一致；③ **双轨（Windows x64 / Aunix）范围与交接审计**：确认 `aace-spark-lang`（领先 `origin/master` 11 提交，落后 173）与 `aace-spark-ui`（领先 `origin/master` 30 提交，落后 0）对 `examples/ui/`、`packages/`、Cranelift 零触碰、0 符号链接，Windows MSVC/LLD 与 Aunix Wayland 路径全部保留 | 下一步推进 `auto-os/apps.manifest` 全量注册应用的 AACE 三路覆盖 |
| Spark ARM64 r19 | 完成 `auto-os/apps.manifest` 全部已检出 **31/31 款 AutoOS 注册应用**（叠加 r13–r18 的 `auto-calc`/`auto-calendar`/`auto-edit`/`auto-jade` 与五面 `aace-shell-client`）的零改源码三路（AAV / AAC Release / AA2R Release）实机 X11 覆盖（仅 `auto-musk` 在 Spark 未检出，如实记为未覆盖）：按 5 个波次经 `scripts/verify_autoos_apps.py` 对其余 **28 款应用 × 3 后端 = 84/84 路**全部完成构建、`--self-check`、X11 `DISPLAY=:1` MCP 渲染树快照、PNG 截屏与实时点击验证（Wave 1：6 款 18/18；Wave 2：8 款 24/24；Wave 3：6 款 18/18 含 1.58 MB 单文件 `auto-explorer` 与双 Brick `acs-studio`；Wave 4：5 款 15/15 含 30 模块/124 单元/5 Rust sidecar `018-book-reader`；Wave 5：3 款 9/9 `auto-term`/`auto-scape`/`jade-garden`）；补齐通用能力：`auto.sqlite`（op 101）、`auto.rand`/`clipboard`/`local_data_dir`/`is_digit`（op 100）、`auto.term`（op 102）、`zip.*`（op 103）、跨单元分派偏移 `100 → 1000` 彻底隔离宿主操作码（并抽检重编复验 `017-chat`/`039-syslog`/`014-weather` 9/9 通过）、完整 `http.{get,post,put,delete,upload_*,file_response}`、`fs`/`file` 扩展、反引号模板串、超大单文件分块前端语法校验、`rust_sidecar.deps` 注入（Linux 侧对 `windows` WinRT TTS 依赖在临时构建目录生成安全不可用桩，不改应用源码）与 `View::Terminal`/`doc-surface`/视频上游事件回调；`auto-ui` 76/76 与 `auto-lang` 21/21 单元测试全通，零符号链接 | 已推送双仓主线（`auto-lang@8e6db1dfbe` / `auto-ui@5061aca6`），下一步深化重点应用多步真实业务交互验收 |
| Spark ARM64 r20 | 跳过未完成的 `auto-musk`，针对 **7 款重点 AutoOS 应用**（`013-todo`、`015-notes`、`026-database`、`027-file-manager`、`auto-term`、`auto-scape`、`018-book-reader`）建立统一深层交互 E2E 套件 `scripts/test_aace_autoos_deep.py`，在 Xorg `DISPLAY=:1` 实窗下完成 **7 款 × 3 后端（AAV / AAC Release / AA2R Release）= 21/21 路全通**（总耗时 `1m24s`，零 `panicked at`、零 `event aborted`，5 款无随机路径显示的应用在深度交互后三路 PNG 截图 SHA-256 100% 逐字节一致）；借深层交互暴露并彻底修复 **6 项通用编译器/运行时缺陷**（零修改应用源码）：① `aace_store_host.rs` `fs.delete` 等文件操作对齐 `auto_native_std::fs` 非中止返回码（解决 `013-todo` `VACUUM INTO` 备份删缺失 `.bak` 致事务回滚）；② `aace_store_host.rs` `binary()` 升级受检 `i64` 与 `aace_store_compile.py` `valid_fields` 支持 `as_i64()`（解决 `027-file-manager` `time.now_ms() - t0` 溢出 `i32` 致首帧卡死）；③ `aace_store_ir.py` 对 `member`/`index` 接收者的可变列表方法（`push`/`remove`/`pop`/`set`/`sort`）补写回并跳过裸 `v\d+` 语句（解决 `026-database` `r.objects.push(oi)` 丢失致对象树/表数据/DDL 为空）；④ `aace_store_view.py` 从 `p.key_bindings` 发射 `Component::key_bindings()` 与 `key_message()`（解决 `auto-scape` `Ctrl+T/H/L` 快捷键不触发）；⑤ `aace_store_ir.py` / `aace_store_compile.py` / `aace_store_host.rs` 补齐本地 `Http.get` 非串返回值 JSON 序列化、路径参数 `to_int` 强转、运行期动态 `GET /api/...` 本地分派器与 `op 3` 数组槽 `Null -> []` 归一化（打通 `018-book-reader` 书架→添加示例书→第 1/2 章阅读→书籍详情→返回书架统计→偏好设置重开持久化全链路）；⑥ `crates/auto-ui-runtime/src/ui/code_editor/core/ape.rs` 适配 `auto-lang/master` 新增的 `Payload::NativeCdylib` 穷举分支；产物与 21 张实景截图归档于 `plan-artifacts/aace-spark/autoos-deep-e2e/` | 具备推送 `aace-spark-ui` 主线及进入 Windows x64 / Aunix 双轨实机复测条件 |
| Spark ARM64 r21 | 完成 `scripts/aace_*.py` 编译管线向正式 `crates/auto-ui-tools/src/aace_pipeline/` 纯 Rust 下沉，并接通替换 RACE 默认路径的原生入口准备（零修改应用/示例/包源码与 Cranelift，默认 `AUTO_UI_IMPL=rust` 与全部 PLAN-157/299/300 护栏单测 100% 保持绿灯）：① 新增 10 个原生 Rust 管线模块（`mod`/`sdk_compile`/`project_stage`/`frontend`/`package`/`app_ir`/`app_view`/`store_ir`/`store_compile`/`store_view`/`shell_pack`，静态模板经 `include_str!` 内嵌，主题调色板在进程内直调 `auto_ui_compiler::design_tokens::theme_tree` <1 ms 完成，彻底消除外部 `aace-palettes` 编译与运行时 Python 依赖）；② `auto-ui-tool aace-desktop <check|build|run|shell-pack>` 默认全量走纯 Rust 管线（保留 `AUTO_AACE_DRIVER=python` 差分回退开关），在 `AUTO_AACE_PYTHON=/bin/false` 强约束下实测通过：非 Store 5 路（`002-counter` 三路、`012-clock`、`AutoCalc`）、`examples/ui/` 5 款 15 路、**7 款重点 AutoOS 应用 × 3 后端 = 21/21 路全量零 Python 原生构建与 X11 `DISPLAY=:1` 深层多步交互 E2E 全通**（`plan-artifacts/aace-spark/autoos-deep-e2e-native-rust/report.json`）、以及 `auto-os/shell` 五面 `shell-pack --verify --build-client`（`aace-shell-client OK backend=aac faces=5`）；③ 在 `run_vm.rs` 接入 `AUTO_UI_IMPL=auto` + `AUTO_UI_AACE_PIPELINE=native` 跨三路（`ace`→AAV / `ac`→AAC / `a2r`→AA2R）零 Python 无回退执行与按 `(sdk_digest, engine, pkg_sha16)` 隔离的 `cache/aace/` 冷/热缓存复用，三路 6 次实测 `race_invocations=0` 全通 | 下一步在 Windows x64 / Aunix 复验纯 Rust 管线后正式切换 `AUTO_UI_IMPL` 默认值 |
| Spark ARM64 r22 | 完成第 1/2 步 AACE 默认切换与标准工具链发现（暂不退役 RACE，保留 `AUTO_UI_IMPL=rust` 显式逃生舱）：① `run_vm.rs::resolve_desktop_ace_impl()` 与 `bin/auto_ui_tool.rs` 将未设 `AUTO_UI_IMPL` 默认切至 `DesktopAceImpl::Auto` + 纯 Rust 原生管线（`run-vm` 未设 `AUTO_UI_ENGINE` 时默认 `ac`/AAC，直连 `execute_aace_desktop_entry` 不再冗余起 split axum 后端，保留 `AUTO_UI_AACE_PIPELINE=aav-dispatch` 兼容旧直连测试与 `AUTO_UI_IMPL=rust` 显式 RACE 逃生舱）；② `aace_desktop.rs` 统一 `discover_sdk_root`/`discover_frontend`/`discover_vm_src` 发现链（优先级：显式参数 > `AUTO_AACE_SDK`/`AUTO_AACE_SDK_ROOT` > `AUTO_AACE_HOME` > 与 `auto-ui-tool` 同目录并置 > `~/.auto/aace` > `<workspace>/target/aace-toolchain` > 历史 `plan-artifacts/`），并新增 `auto-ui-tool aace-desktop install-toolchain [--out <dir>]` 一键安装校验自包含离线工具链（含 `sdk/`、`bin/ui-frontend`、`vm-src/` 与 `toolchain.json`）；③ 实机已安装 `~/.auto/aace` 并完成全量验证：`aace_pipeline` 8/8、`aace_desktop` 9/9、`run_vm` 25/25 全部绿灯，零环境变量 + `AUTO_AACE_PYTHON=/bin/false` 下 `aace-desktop check`（AAC/AAV 均直检 `~/.auto/aace`）与默认 `auto-ui-tool run-vm`（`002-counter` 非 Store + `013-todo` Store）均零 Python、`race_invocations=0` 通过 | 下一步在 Windows x64 / Aunix 复验默认入口后按计划分阶段退役 RACE |
| 扩展静态语法和生命周期，依赖类型及布局 | 按[原生生成语义](../../specs/runtime/native-codegen-semantics.md)逐项对照声明、绑定、消息、渲染和销毁。优先可选记录成员插值、可选浮点、直接可选文本、列表字面量赋值和多层含资源记录。普通类型问题回语言仓 | 每项附最小正反例、实际树、事件及诊断位置。按支持、缺失、平台限定分别统计。浏览器 refs、网页拖放等先决定桌面语义，缺失时显式诊断。三个应用通过仍保留独立的语法清单 |
| 接通三应用的同步路径，依赖静态装配和离线 Rust 工程 | 原源码运行 Calendar 导航、Edit 会话、Jade 查找与阅读、保存冲突和草稿。分别核主窗口、弹窗、重开及长时间重复操作 | 实窗、视图断言、服务与磁盘结果互证。记录常驻和峰值、反复开关后的内存趋势、存活根和后台任务。不能只凭首图或瞬时工作集判定正确性或泄漏 |
| 两项可以分别试验，依赖同步基线 | 一项分析宿主体积和视图成本，另一项验证 Calendar 只读挂起。共享的根、生成器与服务入口按顺序改动，每个试验都保留关闭方式 | 单项和组合分别复验。通用等待、多次 I/O、与既有 Tick 共存、超时取消、队列满提示、关窗清理和写入确认衔接 M11/M12。写入必须有明确的单次提交点，不得通过重放处理器重复执行 |
| 交付双轨复测，依赖上述适用项 | 先在 Spark 复建，按平台责任分列 Windows x64 和 Aunix。每个运行目录只放目标发行物，保留平台、工具、输入与产物摘要和独立重放方法 | 每应用逐格记录通过、失败、未接通、未运行或不适用原因。混合实现单列。不能通过改应用源码、启动编译、换 AV、网页外壳或复用旧预生成应用代码补齐成绩 |

## 3. 先量哪些开销

2026-12-30 Windows x64 本地 RACE 对照来自 `plan-artifacts/desktop-ac-roots/pulse/验证报告.md`。以下数值只用于排列调查顺序。可从同目录 `latest/source-evidence.json`、`latest/release.csv` 和 `latest/interactive.csv` 核对输入与样本。原报告和工具仍是本地材料。

| 观测 | 下一次受控试验 |
|---|---|
| 标准宿主 `s/8` 下 AC 与 A2R 的 EXE 分别为 Calendar 42.48 / 42.02、Edit 47.61 / 44.65、Jade 50.98 / 48.91 MiB。固定对象后只改宿主，Jade 曾减少 1,462 KiB | 先按链接清单归因静态对象、未用服务、消息包装、重复快照、泛型实例和资源。保留动态入口负例。两路分别比较标准和紧凑宿主。AC `z/1` 仅做过启动冒烟，尚不能选为默认 |
| Edit 百次切换固定两个逻辑核心时，AC 26.45 ms、A2R 26.17 ms。独立分段中 AC 派发约 10 ms、视图约 11 ms、状态同步约 1.6 ms | 优先拆分消息构造、服务编码与调用、视图生成、脏字段和落盘。比较空切换、真实修改、末次 Tick、关闭和写失败重试。记录调用数、写入次数、字节和延迟，固定负载重测 |
| Jade 独立分段中 AC 百次查找与阅读的视图构建约 50 和 49 ms | 分开测计算、生成节点、布局及首绘。先试未变子树复用、列表可见区和文本分配，核主题、字体、宽度、选择、焦点、窗口代次及数据变更能正确失效。保留内存增长和过期显示反例 |
| Calendar 异步功能增加了宿主代码。现有六步导航没有测出网络吞吐 | 用可控的慢服务和真实界面测输入到反馈、等待期间掉帧、队列峰值、取消到回收和空闲唤醒。另测正常导航，分别报告同步、异步和错误路径 |

**公平比较。** 同一应用的各格固定源码、共享库、资源与输入数据。先核旧版和新版宿主在同一实现的差异，再比较编译方式。明确预建 SDK、缓存、分配器、编译选项和机器负载。旧版 A2R 使用 GuardAlloc，AC 用默认分配器。此前单轮并发构建的耗时不得用于排名。新对照在空闲机器交错复测，按语言仓口径报告分阶段编译时间、尺寸、可见和首绘时间、工作集、私有与峰值内存、交互 P50/P90、失败和离群处理。更换分配器或后端的实验单列，无法固定时只报告整条发行路径的差异。

### 3.1 Spark ARM64 r17 受控试验实测结果（2027-01-01，本地未推送）

1. **Release 体积归因与紧凑宿主 A/B（`plan-artifacts/aace-spark/bench/{size_attribution_002_counter_aac,compact_host_ab,compact_live_x11_parity}.json`）**：
   - `standard`（`opt-level=2, lto=false, codegen-units=16, panic="unwind", strip="symbols"`）vs `compact`（`opt-level="s", lto="thin", codegen-units=1, panic="abort", strip="symbols"`）：
     - `002-counter`：AAV `40.81 → 25.18 MiB`（**-38.3%**），AAC `40.37 → 24.62 MiB`（**-39.0%**），AA2R `40.37 → 24.62 MiB`（**-39.0%**）；
     - `AutoCalc`：AAC `41.31 → 25.31 MiB`（**-38.7%**），AA2R `40.87 → 25.06 MiB`（**-38.7%**）；
     - `auto-calendar`：AAC `44.56 → 27.94 MiB`（**-37.3%**），AA2R `43.50 → 27.19 MiB`（**-37.5%**）。
   - 7/7 组峰值 RSS 同步下降 `0.4–1.8 MiB`，X11 真窗 AURA 渲染树、PNG 截图 SHA-256 与点击响应 100% 逐字节一致（`compact` 首帧 `243–245 ms` vs `standard` `246–258 ms`）；热链接时间由 `10–30 s` 增至 `35–84 s`，因此维持 opt-in 开关（`--profile compact`）。
   - **r18 `ui-slim` 重型依赖裁剪进阶（`plan-artifacts/aace-spark/bench/slim_compact_ab.json`）**：在 `auto-ui-runtime` 引入 `ui-slim`（剔除 `wgpu-core`/`naga`/`ash`/`rav1e`/`exr`/`tiff`/`mundy`，保留纯 `tiny-skia` 与 `png/jpeg/gif/webp/bmp/ico`，默认 `ui-iced` 不变）后，`--profile compact` 进一步降至：`002-counter` AAC/AA2R `18.75 MiB`（**-53.6%**）、`AutoCalc` AAC `19.43 MiB`（**-53.0%**）、`auto-calendar` AAC `21.69 MiB`（**-51.3%**）、五面 `aace-shell-client` AAC `12.98 MiB`（**-39.4%**）；无 Vulkan 驱动下真 X11 首帧仅 `101–118 ms`（提速 `2.1×–2.4×`），常驻 RSS `56.6–84.5 MiB`，4/4 AURA 树与标准版 100% 一致。
2. **Store `view()` 热路径三轮同核交错 A/B（`taskset -c 0`，`plan-artifacts/aace-spark/bench/view_opt_ab.json`）**：
   - 对比三档：`A`（关样式缓存 + 原克隆视图）→ `B`（线程局部无锁样式缓存 + 原克隆视图）→ `C`（线程局部无锁样式缓存 + `expr_ref` 借用/无分配字面量比较/编译期静态样式折叠），每组断言默认/暗色/窄屏三态 `View` 树摘要完全一致：
     - `auto-calendar`（293 节点）：AAV `479.0 → 325.3 → 141.3 µs`（总 **3.39× / -70.5%**，纯代码生成 **2.30×**），AAC `485.1 → 326.2 → 141.1 µs`（总 **3.44× / -70.9%**，纯代码生成 **2.31×**），AA2R `485.8 → 329.9 → 145.8 µs`（总 **3.33× / -70.0%**，纯代码生成 **2.26×**）；
     - `auto-jade`（186 节点）：AAV `225.5 → 107.4 → 104.8 µs`（**2.15×**），AAC `224.7 → 105.3 → 106.0 µs`（**2.12×**），AA2R `218.8 → 104.8 → 102.0 µs`（**2.14×**）；
     - `auto-os/shell`（53 节点）：AAC `38.0 → 17.7 → 16.7 µs`（**2.28×**），AA2R `38.1 → 17.7 → 16.4 µs`（**2.33×**）。
