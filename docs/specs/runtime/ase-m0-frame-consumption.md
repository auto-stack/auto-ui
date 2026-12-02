# ASE M0 同宿主 frame 公共消费（UI owner 侧）已验现状

> 来源：PLAN-1022（2026-11-19 交付，复审/交付身份见 auto-lang 侧归档计划 §9）。
> 本文件只记录**已验证**的消费约定与边界；语言/ASE 侧现状见 auto-lang
> `docs/specs/ase/m0-text-browser.md`。

## 消费约定（已验）

`crates/auto-ui-runtime/src/ui/ase_m0_frame.rs` 是 ASE 宿主的**薄消费适配**：
纯 980 MIN-A-UI 公共面消费（`NodeDesktopBridge::load/open/close_session/step` +
全局 HOST 的 `current_session/host_session_stats/host_session_display`），不复制
FFI/解析/窗口，不改 980 模块，**不安装 980 全局 BRIDGE 槽**（自有 `ASE_HOST`
槽；桥由适配器独占持有并只在窗口 tick 主线程步进）。

- 页面注册：`AsePage{key, path}`——源经**显式路径**（权威 fixtures 在 auto-lang
  `experimental/ase-m0/fixtures/text-{a,b}/`；`ASE_M0_TEXT_ROOT` 可覆盖根）。
- 导航代次：受理指令（open/reopen/close）推进；`begin_open`→`AseLoadTicket`→
  `mount` 票据协议——代次不符整票拒绝（不 open、零 session、零 UI 效果）。
  未知 key 具名拒（零装载、代次不动）。轮换/重开先 `close_session` 释放旧 owner。
- 窗口：`AseM0TextWindow`（地址行/错误行/导航按钮只发导航/frame 区渲染全局
  HOST 的当前 session）；单真实宿主窗口，每页新窗/第二事件环不算嵌入。
- 原生入口：`examples/ase_m0_text_window.rs`（`--page k=<path> --evidence
  <json> [--script "t:open:k|close|reopen"] [--hold-ms] [--min-frames]`，
  `--prep-only` 预备档；窗口标题 "ASE M0 文字浏览器"）。

## 已验范围与 oracle

`tests/ase_m0_text.rs`（完整目标，`--test-threads=1`；排窗档
`AUTO_UI_ASE_M0_E2E=1` 单实例）：同宿主轮换 A→空→B（AV 真值文本字节级一致，
中文/ASCII、函数叶）、反硬编码（换根/函数名/改文字）、改A不改B、非法→修复、
未知零执行、代次迟到拒绝、20 轮 owner 释放、真窗单窗跨轮换重渲染。新增 case
全部 ≤10s（2026-11-14 裁定；预备档=构建示例+`--prep-only`，日常档零 rustc）。

## 边界

页面为静态面（无 model/msg）：页内事件/输入不在本域（1023 承接）；多窗口、
后台服务、保留状态、业务按钮（导航之外）不承诺。resize/焦点已验为 OS 级注入
档，真人走查档 pending。HOST 已关闭 session 记录随轮次累积属 980 既有 late 靶
设计，裁剪义务归 980 owner。

## 交互会话消费（PLAN-1023 行为 + PLAN-1106 增量修复已交付）

`crates/auto-ui-runtime/src/ui/ase_m0_sessions.rs` 是交互会话宿主的薄消费
适配：纯 980/981 公共面（`NodeDesktopBridge::load/open/close_session/step`
+ `AceStateEngine::read_all`/`dispatch_log` + 全局 HOST 队列/显示），不复制
FFI/解析/窗口，不修改 980/981 模块。已验范围与判别重放边界见 auto-lang
`docs/specs/ase/m0-interactive-sessions.md`（单源权威）；增量会话能力合同见
auto-lang `docs/specs/ace-migration/component-event-sessions.md`。

> **2026-11-19 更正（历史保留）**：1023 的双应用切换/显示/关闭行为证据
> 保留；"外层计数已证明内部handler无重放"的解释撤回（旧 `dispatch_impl→
> refresh` 重编/重执行累计场景）。
> **2026-11-20 修复交付（PLAN-1106）**：`AceStateEngine` 重接 AV 增量事件
> 会话——一次编译、每实例独立 cell 状态根、每事件恰一次 handler 真实
> 派发、读取/切换零派发、卸载释放；外层数字与执行层证据现在一致。

- 接线（冻结）：`ui_apply_*` 钩子定向进程全局 current——双开显示车道被拒；
  **选中车道+引擎常驻**（每会话一 engine 为业务权威，切换=关出向+开目标
  车道，显示从引擎真值重提交；1106 起切换/读取零业务派发）。两活会话上限
  `session.limit` 具名拒；ASE 级关闭释放引擎 owner 与状态根，重开新代次
  种子 0（每代次 init 恰一次）。
- 窗口：`AseM0SessionsWindow`（app 打开行/会话 tab 行/frame 区渲染选中会话
  显示模型；frame 业务按钮→`push_event` 真实 typed 队列，与脚本注入同一
  边界；tick 20ms 受控步进）。原生入口 `examples/ase_m0_sessions_window`
  （`--app k=<path> --evidence <json> [--script "t:open:k|t:click:2|
  t:select:1|t:close:1"] [--hold-ms] [--min-frames]`，`--prep-only` 预备档；
  窗口标题 "ASE M0 交互会话"）。
- 完整目标 `tests/ase_m0_sessions.rs`（`--test-threads=1`；排窗档
  `AUTO_UI_ASE_M0_E2E=1` 单实例含 OS 级 resize/最小化-恢复焦点注入）：
  两活会话 3/7 真保留（loads 钉 2）、同 app 隔离/关闭重开种子 0、增量只落
  选中车道、第三会话拒绝、迟到事件 late_dropped 零效果、20 轮资源对账、
  重放/重建负控同观察口判红、无参轨迹+载荷近邻具名拒。新增 case 全部
  ≤10s（预备档=构建示例+`--prep-only`，日常档零 rustc）。
- **增量执行与执行层 oracle（1106）**：`tests/component_event_sessions_1106.rs`
  ——每事件恰一次入口（`EngineExecutionAudit` 不变量 events==handlers，
  含跨 unmount 折入）、读取/文本刷新零业务派发、同 owner 隐蔽重放/每事件
  重建/getter 派发负控经真实 producer 注入道判红（旋钮生产恒关）；执行层
  观察口与 `loads/dispatch_log` 分账。差量 UI 提交与业务增量执行是两个
  独立门，收据以 1106 验收为准。


## 可见 Clock 页签（PLAN-1109）

`ase_m0_sessions_window` 接收 `--app clock=<Clock 源路径> --app counter-a=<Counter 源路径> --clock-app clock`。在需要验证原生关窗清理时使用 `--await-window-close`，证据包括关窗前的会话和自然退出后的释放状态。现有 `--prep-only` 准备 UI980 provider。运行验证时将 `ACE_NODE_DESKTOP_ROOT` 指向准备目录，并将 `ACE_NODE_DESKTOP_PREPARED_RUSTC` 设为准备阶段的 `rustc --version` 输出。缺失或过期的 provider 会具名拒绝。

Clock 使用现有 20 毫秒宿主循环消费单个已到期唤醒。宿主负责选中、单调截止点与 UTC 日内秒采样，`NodeDesktopBridge::dispatch_typed` 复用受检 AV 派发和文本差量提交。Clock 显示车道在重新选中时等待首个新样本。会话卸载用实际 AV close 记录已释放状态根。 Provider 拒绝关闭时，旧车道进入待关闭状态并失去定时资格。窗体退出继续回收宿主显示车道和所有会话根，证据保留关闭错误。CPU 生命周期入口为 `cargo test -p auto-ui-runtime --features ace-bridge --test ase_clock_lifecycle -- --test-threads=1`。适用范围和验收来源见 auto-lang `docs/specs/ase/visible-tab-timers.md` 与 PLAN-1109 归档。

## AutoScape 浏览器外壳消费（PLAN-1118）

`crates/auto-ui-runtime/src/ui/ase_browser_shell.rs` 是本地浏览器七区外壳的
宿主适配：导航/页签/历史/收藏是外壳自有元数据层，guest 会话经
`AseSessionHost` 的**分段打开面**（`begin_open` 装载成票据 → `mount_open`
容量复检 + 车道落位；票据未挂载即 drop = 引擎释放、零 session/零 UI 效果）
与 `deselect`（切到无 guest 页签撤出向车道、停时钟资格）驱动，复用
1023/1106/1109 的全部会话语义。严格 `app://` 地址解析消费 ase-m0 crate
（`parse_app_uri` 单一语法源，经组内兄弟树 path dep；不复制语法）。已验
范围/冻结身份/导航与收藏语义见 auto-lang
`docs/specs/ase/local-browser-shell.md`（单源权威）。

- 窗口：`AutoscapeWindow`（七区：菜单栏/地址栏/右侧工具/页签/收藏栏/
  内容视口/状态栏；`Ctrl+T/W/D/L` 快捷键经共享 keyboard_subscription 扩展
  ——对声明了 `key_bindings` 的组件投递 `Ctrl+<字母>` 组合名，由组件
  `key_message` 分派过滤，未映射组合零效果）。原生入口
  `examples/autoscape_window`（`--evidence
  <json> --config-home <dir> [--script tick:动作] [--prep-only]`；窄窗档
  `AUTO_VM_WINDOW=520x700`）。
- 收藏/配置：`BookmarkStore` 落宿主用户配置目录
  `~/.config/autoos/apps/autoscape/bookmarks.json`（env `AUTOSCAPE_HOME`
  覆盖），原子写经 `auto_lang_core::state_file::atomic_write`。
- 完整目标 `tests/autoscape_shell_navigation.rs`（`--test-threads=1`；排窗
  档 `AUTO_UI_ASE_M0_E2E=1` 单实例覆盖常用+窄窗）。新增 case 全部 ≤10s
  （预备档=构建示例+`--prep-only`，日常档零 rustc）。
- 给 1119 的公共接缝：导航请求/代次/取消（`PendingNav`/`nav_generation`/
  `stop`）、已验证目标提交（`CommittedPage`/`mount_open`）、视口/状态
  （内容视口二态 + 状态栏阶段）与配置接口（`BookmarkStore` 同型根 +
  原子写入口）。

## AutoScape 原生 Gallery 首批整合消费（PLAN-1128）

`crates/auto-ui-runtime/src/ui/ase_gallery.rs` 是 Gallery 轻量目录登记与
教程/只读源码预览的消费适配：三条登记（Counter/Clock/Todo）的身份、标题、
分类/关键词、发布版本、来源修订与可预览文件均来自登记元数据；目录构造不
读取 Todo 运行闭包。预览只读所选**一份**文件并核登记 sha256，缺文件/摘要
不符/索引越界具名拒绝。已验范围/冻结修订/ASG 映射见 auto-lang
`docs/specs/ase/native-gallery-integration.md`（单源权威）。

- 登记是条件性的：默认宿主只有 Counter/Clock 两例；Todo 在
  `with_todo_project` 后追加，真窗以 `--todo-project/--todo-code-root`
  登记（首批三条），无工程启动为两例且 `app://auto.demo.todo/` 按未登记拒。

- 七区外壳（1118 同模块）新增：`AutoscapeHost::with_todo_project` 只做轻量
  登记（pac.at 与前端入口存在性）；`app://auto.demo.todo/` 加入冻结表，
  身份 → 会话 key `todo` 单点映射。目录卡片/地址栏/收藏共用同一
  `resolve → navigate` 入口；目录筛选 `CatalogFilter` 与预览
  `PreviewTutorial/PreviewSource/ClosePreview` 是外壳自有元数据/只读内容，
  不创建 guest。
- 首次显式 Todo 导航才由 `AseSessionHost::begin_open` 触发按需准备
  （7 文件、25,844 字节实测；准备 1.35–2.48 s、装载 1.52–1.63 s、挂载
  0.06–0.11 s，单机 debug）并编译；准备出的闭包修订与目录登记比对，不符
  具名拒载且零会话。切回仍驻留会话零装载。
- 内容视口在有 guest 时使用**共享包视图** `selected_package_view()`（真实
  标签/事件/文本输入），消息经 `ShellMsg::Package(NodeDesktopMsg)` 入 980
  typed 队列；文字投影只作无包视图回退。真窗实测 `SetInput`+`AddTodo`
  经受检 Store 落盘并在帧回读 Unicode 行。
- 持久化：`--todo-data <既存绝对目录>` 授予 Todo 私有数据根（收藏配置根
  独立）；跨进程重开经收藏读回同根提交（`todo.json` 行与 next_id 连续）。
- 入口/关注面：`examples/autoscape_window` 追加
  `--todo-project/--todo-code-root/--todo-data` 与脚本动作
  `filter/tutorial/source/closepreview/baropen/favopen/press/type`，
  `--exit-on-script` 在窗口主线程执行 `close_all` 后写终态证据
  （`shutdown.done`、租约/worker/owner 归零、`cleanup_error`）。
  证据字段：`catalog`/`catalog_filter`/`catalog_reads/catalog_bytes`/
  `preview_log`/`session_host.todo_plan`/`session_host.todo`/`package_view`。
- 完整目标 `tests/autoscape_native_gallery.rs`（`--test-threads=1`）：目录/
  筛选/预览零装载、错修订与越界负控、真实输入+持久化跨宿主重开。新增 case
  计时 0.02/0.87/7.48 s（≤10s 纪律；预备档=构建示例+`--prep-only`）。同轮
  复跑 `ase_native_todo`、`autoscape_shell_navigation`、`ase_m0_sessions`、
  `ase_clock_lifecycle`、`autoscape_autoweb_readonly` 全绿。
- 边界：真鼠标/键盘/物理输入未验；全目录移植与默认入口切换、AutoOS
  Gallery、跨进程共享写、远程服务/权限、AGE 混合样例不在本切片。

## AutoWeb 只读网络文档消费（PLAN-1119）

`src/ui/autoweb_nav.rs` 是 AutoWeb HTTPS 只读导航的网络执行面：协议/
缓存/准入全在 auto-lang ase-m0 `autoweb` 模块（单一语义源，经组内兄弟
path dep），本仓只做 reqwest blocking 执行（native-tls/schannel，redirect
禁用——跳转策略归协议层；附加根 PEM 仅注入本客户端，OS 信任库不动）、
单 worker 单飞行与事件回投。外壳接入（`ase_browser_shell.rs`）：网络写法
与 `app://` 同一 `navigate` 入口；`PendingNav.web` 携带取消旗标（停止/
抢占/关页/关窗置位，传输在下一读取块前中止并释放连接）；完成事件驱动
（`drain_web_events` 可更新所属**后台**页签，与本地请求的活动页签提交不
同路径）；成功在文档完整验证（sha256+只读准入）后与地址/历史/视口/状态
一次提交，失败具名保留已提交页面。内容视口三态：guest AutoFrame / Gallery
目录 / 网络只读文档（`autodown_render::render_document` 复用；渲染前准入
已拒图片/HTML/`$` 组件指令/越域链接——零隐式资源、零执行面）。冻结的
协议/来源/缓存/限额语义见 auto-lang `docs/specs/ase/autoweb-https-readonly.md`
（单源权威）。完整目标 `tests/autoscape_autoweb_readonly.rs`
（`--test-threads=1`；真窗档 `AUTO_UI_ASE_M0_E2E=1` 单实例，
`examples/autoscape_window --autoweb-root-ca <pem>` 注入测试 CA）。

## 原生 Todo 包消费（PLAN-1112）

`ase_m0_sessions_window --todo-project <013 根> --todo-code-root <目录> --evidence <JSON>`
选择 AutoUI 原 013 的 checked AGE 包。可加 `--todo-data <目录>` 启用私有
持久化。App 与 TodoList 通过同一挂载的共享 Store 执行业务。窗口复用包 renderer
和带 revision 的队列，事件从当前可用帧携带实参进入 AV。

切页关闭出向显示车道并保留受检包挂载。服务票据由挂载持有，完成必须符合
checked record 并匹配租约/请求/代次。隐藏完成更新对应 AV 模型，切回提交该模型
并读回服务列表。关页撤销挂载和租约。交互启动等待用户关窗并回收服务。共享数据、草稿隔离和
业务/窗口证据见 `tests/ase_native_todo.rs` 与 AutoLang PLAN-1112。

## 独立 Windows 宿主原生消费公开入口（PLAN-143）

独立 Windows 宿主（如外部 crate `auto-scape`）以公开接口消费 `auto-ui-runtime`（需开启 `ace-bridge` 与默认 `ui-iced` feature）时，按以下稳定入口升级宿主版本：

- **已选包视图投影**：`auto_ui_runtime::ui::ace_node_desktop::selected_package_view() -> Option<View<NodeDesktopMsg>>` 返回当前选中 guest 会话的受检包视图（无选中会话或无包帧时返回 `None`）。宿主将视图嵌入内容视口，并把产生的 `NodeDesktopMsg` 沿现有会话宿主队列转发给该会话，保留当前包身份、选中状态与输入归属。
- **实际焦点反馈**：`auto_ui_runtime::ui::iced::focus_target::is_input_focused(id: &str) -> bool` 查询目标 `View::Input` 的实际 Iced 焦点状态（稳定 Id 与 `fallback_input_id(placeholder, width, password)` / `derive_input_id` 一致；聚焦状态由 `build_input_shape` 独立于外层焦点环样式标志 `focus_ring_is_outside` 实时上报，`border-0` 输入框聚焦保持 0 宽边框）。目标失焦、另一控件接管、`guarded_unfocus` 生效、视图替换/切页卸载该输入框或 `TickWrap` 窗口关闭后，旧焦点状态随即失效。
- **代次保护的聚焦与聚焦全选**：`auto_ui_runtime::ui::component::FocusRequest` 公开 `FocusRequest::new(target, epoch, expected)`（普通聚焦，默认 `select_all == false`）、`with_select_all(self)`、`select_all(&self) -> bool`，以及 Iced 侧操作构造 `operation()` 与 `select_all_operation()`。渲染器 `TickWrap::update` 消费 `Component::take_focus_request()` 时按顺序串接 `operate(request.operation())` → 可选 `operate(select_all)` → `RedrawAll`；若 frame `epoch` 在访问 widget 树前已推进，聚焦与全选均为空操作。
- **回归验证入口**：`crates/auto-ui-runtime/tests/plan143_native_consumer_compat.rs`（外部 crate 消费路径、真实 Iced `UserInterface` Ctrl+L 聚焦全选与单键替换、普通聚焦追加、过期代次空操作及失焦/接管/卸载失效）与 `crates/auto-ui-runtime/tests/plan143_package_view_compat.rs`（`selected_package_view()` 真实交互控件投影、Todo 输入回读、切回 Gallery/关页撤出与资源归零；需先 `--prep-only` 并设置 `ACE_NODE_DESKTOP_PREPARED_RUSTC`）；外部锁定构建与 AutoScape 真实包视图/Omnibox 回归见 PLAN-143 归档记录。

