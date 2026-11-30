# PLAN-093 r2 T-01 机制验证

基线为 AutoUI `895fa2b40f69c5d44ffa6dec32e35bd240095523`，执行树 `D:/autostack/.wt/ui-093/auto-ui`，分支 `codex/ui-093-dock-layout`。同组依赖固定到 AutoLang `ce60ffa542`、AutoDown `456c86ac`、AutoWeb `5d974063`。T-01 的机制探针已完成。后续产品门覆盖正式包及 041。

## 插槽与内容身份

- 现有调用方以 `slot (name: "editor")` 一类字面量填充引用。候选必需改动位于 AURA 插槽接口、Vue outlet 生成、Native `AuraViewBuilder` 普通和带快照路径。名字表达式在接收方解析，取得的内容及事件回到调用方作用域。空或未命中的名字应触发 outlet fallback。
- 旧工具生成的 Vue 项目经 Chromium 实测。左右区域分别为 180×120 和 330×120 逻辑像素，分隔 7 像素。两个命名内容均缺失并显示 fallback，字面量内容正常。浏览器执行和清理 1.711481 秒。截图 SHA-256 `7b6b6048f94ac004759bb47c4a02d4589eb53b44e7fac261a841774f70880b3f`，原始材料位于 `D:/autostack/plan-artifacts/plan-093/probe/`。该夹具固定像素宽度，用于复现插槽和命中问题。按权重分配的二分、三分及最小尺寸需另测。
- Native 子组件按父实例和显式 key 保留身份。Vue 把同一 slot fill 切到两个不同的结构位置会重新挂载该子树。后续投影应以 panelId 保留面板内容作稳定同级节点，再移动其位置。041 的 CodeEditor 必须走真实文档、光标和撤销 oracle。
- Native `mouse-area` 在指针离开自身 bounds 时不派发移动和释放事件。真实拖动不能依赖 handle 的局部事件完成，需要验证父范围目标识别、取消和捕获路径。原 resizable 的 schema 声明和 OS `native_dock` 无法提供这项证据。

## 编辑器与运行环境

- 084、085、120 的 AutoUI 交付提交 `7ea71f0c`、`7827316c`、`c803bf93` 均为当前基线祖先。041 的文件树、文档 tabs、CodeEditor 和 ConsolePanel 可从目前主线重基线。动作块与原文档存储的业务 owner 需保留。
- Windows 有 `auto` CLI 和 Chromium。候选 `auto-ui-tool` 用显式 debug 准备档构建。基线默认 feature 的运行时库测试有五处既存的 `ace-bridge` cfg 引用错误。使用产品构建的 `ace-vue` feature 及对应运行时 feature 做相关检查。
- Ubuntu 22.04 WSL2 含 Xvfb 和显示会话。关闭该次 Cargo 默认代理后下载成功，`cargo check --locked -p ace-av-core` 退出 101，报 26 个错误。产品 `auto-ui-tool` 经 AutoWeb 有无条件的 `ace-av-core` 普通依赖。主要错误是 `platform_io.rs` Linux 实现在 trait 中声明内部辅助方法、调用参数漂移及缺少 `StreamKind::Stdin` 分支。原始日志 `D:/autostack/plan-artifacts/plan-093/probe/linux-av-core.log`，SHA-256 `6489a7c1bfe313ea4fecc4af1571998434eff9ebf7b7115804516568895fce81`。Linux 产品轨尚未启动。
- Q-01 影响待用候选原生实窗在 420×560、放大与双主题条件下查看标题、菜单、焦点和长中文。语义树包含文本只能证明绑定成功。

## 已运行的候选探针

Windows 工具以 Cargo dev profile 构建，耗时 148.7479565 秒，SHA-256 `620b48a04be0bfd77c7c9235a3264ba5dfad3ab20a5ae8e46dca0167aa479a20`。Rust 定向目标准备耗时 171.4000081 秒。以下均使用已准备产物执行。

| 范围 | 观察 | 执行及清理 |
|---|---|---:|
| Vue 动态 outlet 生成和具名 warning | 新例 1/1，生成动态 name，字面量 outlet 与默认槽警告准确 | 0.780145 s |
| Native 普通和 tracked scope | 新例 1/1，两个命名填充及未命中、空名 fallback，默认内容未被误用 | 0.799994 s |
| Vue 兼容插槽回归 | 6/6 | 0.271009 s |
| Native 兼容插槽回归 | 7/7 | 0.301560 s |
| Chromium 实际输入、换位 | 调用方输入从 x=1 移至 x=188，改后的值与字面量对照保留 | 4.242117 s |
| Windows VM 实窗 MCP 输入、换位和退出 | 由普通控件回调更新调用方内容。换位后文本和输入值均读回。窗口及子进程退出，MCP 拒绝连接，端口可重新绑定 | 5.862409 s |
| 两段和三段的 Vue 实际 bounds | 180/320 和 160/161/267，两个轨道分隔均 7px | 2.566933 s |
| 两段和三段的 Windows VM 实际 bounds | 同样读回 180/320 和 160/161/267。第二段 x 坐标分别为 187 与 167，第三段 x=335 | 6.222561 s |

尺寸脚本分别把 507−7 和 602−14 作为可分配尺寸，在比例低于最小值时比较重新分配的整数结果。探针送入算好的宽度并验证真实投影。T-02 实现求解器并验证序列化权重的最大余数规范化。候选 Vue 截图 SHA-256 `0d3fdbb59a0b14a64dc5ad1d3cdc5d7abcde5411fe3dc45c55a240ad32514af0`。Windows 插槽追踪 SHA-256 `0f306586c5be006b99ce434c27cfae6568349cfa58d831a0245b4cb1d0d2dd52`，几何追踪 SHA-256 `b32d2726235be4582943785da74d2943d6190bf8cb55b8e13bb25b73dded7014`。

用户授权修复兄弟 AutoLang 仓的 Linux 构建。修复后 Ubuntu WSL 上 `cargo check --locked -p ace-av-core` 通过，含库和 Linux runner，10.37 秒。日志 SHA-256 `08a492cd70e93a554afc773e684da7088c8104a27981b84ab8fe8eee08de0517`。实际 Linux 工具构建和产品启动仍待验证。

## 机制决定

- 保留字面量插槽填充，动态选择器在 outlet 作用域读取名字，内容及事件由调用方 builder 求值。控件几何由同级容器上的数字 CSS 声明实现。坐标变化可以独立于内容节点的父关系。
- 双轨支持在按下和释放时采样真实坐标。Windows 离屏原生渲染器在故意省略中间移动事件时，按下控件后在另一目标释放仍读回正确候选。该用例执行和清理 0.404021 秒，普通局部移动采样用例观察到 33ms 限频的反例。
- Linux 默认 VM 工具通过源码 dev build。Ubuntu 22.04 WSL2 / Xvfb 下首次 Linux 原生内容探针 1.539944 秒，退出后新会话 0.583288 秒。两个会话用独立 MCP 端口，窗口均具有效 X11 标识。原生输入由组件调用位接收，换位后仍按实际 bounds 和输入值读回，正常退出后 TCP 拒绝连接并可重新绑定。
- AutoLang Linux 前置提交为 `e1297ebfd3`、`4c43a8cf90`。Windows DLL 专用准备加载按平台门控。AutoUI 默认产品工具与可选 ACE 桌面路径保有各自的 feature 边界。Linux 产品证据使用默认工具，本轮观测范围为普通 VM。
- 041 原动作和编辑业务归 EditorStore。后续 V-03/V-04/V-06 仍须实际验证 CodeEditor 光标、撤销、持久化与焦点、双实例以及 Q-01 视觉，单次原生输入探针不关闭这些验收。
