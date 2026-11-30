# PLAN-093 r2 执行证据

以 `D:/autostack/.wt/ui-093/auto-ui` 的 `codex/ui-093-dock-layout` 执行。实现及测试检查点为 `6a72095e`、`98bc9f7e`。依赖为 AutoLang `7115bf884d`、AutoDown `456c86ac`、AutoWeb `5d974063`。借助用户批准的 AutoLang Linux 修复，`ace-av-core` 库和 `mn-linux-av-runner` 通过 `cargo check --locked -p ace-av-core`，最终准备 21.06 秒。Windows 和 Ubuntu 22.04/Xvfb 使用显式构建的默认 VM 工具。

| 工具 | SHA-256 |
| --- | --- |
| Windows `auto` | `eddb2cce50fd8afe08cd26959c2fe52e090eb833b5c8b9a3f27538b28d947fcf` |
| Windows `auto-ui-tool` | `1aaefe59b8328c88982e1d106a05132879174e83b1bc74c82a0ab59f7cb1b234` |
| Linux `auto` | `b79b5ae595b704e5b89758a37de04eb1dcf33f898194f563a87a1eaf67a87c5e` |
| Linux `auto-ui-tool` | `154f6a0ae5563d5bc5498dc93981cf7eebbb1d6f604bd1f6552375a96abccc3a` |

正式产品使用 `tests/product/verify_dock_layout.py --auto-bin … --ui-tool-bin … --out-dir … --backend native|vue --case …`。先运行 `--prepare` 制作移根源码副本和 Vue 产物。用例时间包括实际启动、操作、反查及清理。每个通过的用例最多 10 秒。Windows 使用自己启动的原生窗口，Linux 指针和编辑通过私有 Xvfb 的 X11 输入，Vue 在 Chromium 中使用实际指针和键盘。退出后确认进程树消失、MCP 连接被拒并可重新绑定。

## 布局与交互

| 验证 | 观察 | 执行与清理 |
| --- | --- | ---: |
| Rust/Vue 生成 | `cargo test --locked -p auto-ui-tools --test dock_layout_component` 1/1。生成动态具名 outlet 和布局请求事件 | 0.93 s |
| Windows 原生渲染器 | `desktop_behavior workspace_mouse_area_delivers_drag_across_nested_regions` 1/1。缺少中间采样仍按真实端点提交，Escape 取消 | 0.06 s |
| Windows 受控恢复与 resize | 应用记录控制台恢复。旧 VNode 拒绝，当前分隔控件接受。首个权重降至 1422，三项和为 10000 | 6.440 s |
| Windows 重新打开工作台 | 另一个原生窗口通过前次 Storage 重新加载布局，旧新会话端口均关闭 | 5.764 s |
| Windows 坏版本、未知面板、非法比例、重复 ID | 分别报告 `unsupported_layout_version`、`unknown_panel`、`invalid_size`、`invalid_layout`。保留备用工作区，只有重置才改写 Storage | 6.092 / 5.884 / 5.641 / 5.692 s |
| Windows 同名实例 | A 的内容计数保持 1，B 保持 0。循环、缺失实际 slot 均保留有效内容 | 7.741 s |
| Linux 实窗拖动 | Escape 后 Storage 未写入，真实拖动把两条分隔线 202/994 改成三条 167/825/1072 | 4.004 s |
| Linux 实窗 resize | 实画面第一条分隔线 202→238，规范化权重 1888/5916/2196。Escape 取消无写入 | 4.185 s |
| Linux 受控恢复 | 恢复控制台，拒绝旧分隔控件并接受当前控件。权重 1422/6382/2196，原生窗口及 MCP 正常关闭 | 7.142 s |
| Vue 恢复及重载 | 控制台恢复后重载，原工作台草稿没有被布局操作替换 | 1.878 s |
| Vue 拖动和键盘菜单 | 笔记真实 bounds 横坐标 211→834，输入值、焦点继续存在。Escape 取消无写入，键盘菜单产生与指针相同的节点表 | 1.591 s |
| Vue 实际分隔线 | 7px 命中区，改宽 36px，权重和为 10000 | 1.258 s |
| Vue 同名实例和空态 | 禁用仅影响 A。同名计数独立，循环和错误 slot 保留当前内容，全部隐藏后仍能恢复计数状态 | 2.032 s |

早期两段和三段的 bounds、普通/tracked 与字面量 slot 对照见 [T-01 决策](decisions.md)。为覆盖实际窗口，鼠标端点采样和 Escape 的实例绑定现由原生通用和带调试的渲染入口共同消费。

## 041 和 Storage

在单独的 Linux X11 桌面会话用 Ctrl+N 新建测试缓冲区并输入 `draft`。原 Ctrl+J 打开控制台，普通移靠菜单把编辑器移到文件区右侧。实画面分隔线为 168/435。无需再次点编辑器即可追加 `x`，光标到第 7 列。原工具栏「撤销」读回 `draft` 和第 6 列，文档保持 dirty。原配置的 Alt+F4 和「不保存退出」完成正常关窗。最终重放执行及清理共 9.731 秒。

新会话从前次 Storage 恢复布局，原始 `main.at` 文档和零编辑计数仍在。原「视图 → 切换 Console」处理器关闭控制台，组件面板菜单恢复控制台。最终重放执行及清理共 7.333 秒。独立诊断额外覆盖草稿仍 dirty 时的隐藏和恢复及原菜单退出。

旧 `desktop_mcp.py` 在 Linux 补充探运行中，候选和基线都出现传输中止，清理引用 Windows 的 `taskkill`。该结果列为旧脚本的 Linux 探测，041 的验收使用上述带实际 X11 输入、原 action 和读回的专项用例。

## 视觉与原始回执

- Windows 暗色 1280×800 逻辑窗口以 2560×1600 原始像素截图检查。工作区标题、控制台标签、预览标签、两个分隔入口都可读，分隔线和内容实体可见。
- Vue 浅色 420×560 实窗可横向到达属性工具栏和第三组扩缩按钮。焦点环、活动标签、分隔线 hover 与移靠菜单均实际呈现。双实例夹具检查禁用和缺失插槽时的状态，以及全部隐藏后的恢复入口。
- Linux 浅色 041 显示实际草稿、dirty 标记及移靠后的栏位，触发撤销后经应用存储读回。Q-01 受本次组件影响的工作区文本按上述实画面核对。

原始回执位于 `D:/autostack/plan-artifacts/plan-093/`。以下为关键材料的相对路径和 SHA-256。

| 文件 | SHA-256 |
| --- | --- |
| `probe/workbench-win-view-final.png` | `c9da6f37dedd45cd3c3d23198b76c182e4bb06dd3ba65481202e446b50aeffab` |
| `product-linux/workbench-fhrtta9w/receipt.json` | `79aaaf91820f1354da9077aad4fc5eb93cf341e8226aa7d67fa64bb9d0a9ef12` |
| `product-linux/workbench-ibig9w75/receipt.json` | `44920e0160f689c12847e07e61b02e20bfb254e638acbea8f15a85d4ab16b8e9` |
| `product-vue/workbench-sdcdbz0f/narrow.png` | `415f2962302f85a0e9df0ceab998fc4983d76e83e6c2cb84c70be8934532731e` |
| `product-vue/workbench-sdcdbz0f/move-menu.png` | `16d8772827de3e607f8a694c6f4156b5fe9d46ce9ff49d7007be2dc44b8d5417` |
| `isolation-vue/workbench-gq5_91bq/receipt.json` | `140dacffc69478a4e37c66d4059ed53a76744ad733e4e3f2eed47ee6cc83254c` |
| `editor-product/final-receipt.json` | `430a216a04ab684f2d9cda01109bf39f4d1bcb32e5c9a28655bd5c126d4e6d53` |
| `editor-product/final-reopen-receipt.json` | `cc3db3686d7df9a357c015be9d2bdbed3f9aa1a7bf0d32be067fa3ea3197a23b` |
| `lang-final-check.log` | `5d051a66751ffd097545814a5dc98ac98bcb82c6e943334616673ec057522c73` |

## 路线摘要

CL-16 的交付面为正式包、独立工作台和 041 消费。Windows 原生、Linux 原生及生成的 Vue 均查证受控布局和执行时清理。规范增量见 [SD-01 至 SD-03](spec-delta.md)。

## 独立复审后的修复与重放

第一轮独立复审在 `0d0179af` 确认零位移或夹取到最小尺寸仍写入布局。Chromium 在 602×560 时分隔线 x=160/407 保持原位，Storage 却改变为 2667/4000/3333。重新放大后分隔线变成 338/851，原位置是 203/995。反例用时 1.838895 秒。组件现在保留原权重，指针和底部按钮均无候选。阻止分隔线按下时选中浏览器页面文本。收窄时恢复菜单有独立的横向滚动区。

041 的状态栏 Console 按钮委托 App 的 `ActConsole`，布局和原业务状态在同一路径更新。800×520 的实际 X11 窗口在按键创建的 `untitled.at` 输入 `draft`，应用接受编辑器移靠，保存布局，使用原状态栏按钮隐藏并恢复控制台。两次读回同一文档、5 次编辑和第 6 列。无需再点击编辑器即可追加 `x`。原撤销按钮读回 `draft`、第 6 列和 dirty，原 Alt+F4 经「不保存退出」正常关窗。重开查证保留布局、独立的 `main.at` 文档，以及原「视图 → 切换 Console」和恢复菜单。

| 运行入口 | 实际结果 | 用例秒数 |
| --- | --- | ---: |
| Linux `editor` / `editor-reopen` | 私有 Xvfb，Mesa 软件线程 4。新旧端口各自退出、拒绝并重绑 | 8.942333 / 6.546266 |
| Linux `restore` / `drag` / `resize` | 正常恢复，真实指针取消及移靠，分隔线 202→238 | 3.548911 / 3.306787 / 3.168139 |
| Windows `restore` / `reopen` / `isolation` | 原生恢复、旧动作拒绝、新动作接受、重开、同名实例 | 5.695298 / 4.922667 / 6.512202 |
| Windows `bad-version` / `unknown-panel` / `bad-weights` / `duplicate-id` | 四项错误均拒绝，重置保存合法布局 | 4.935079 / 4.996324 / 4.955342 / 4.933743 |
| Vue `resize` | 三轨原 x=203/995，夹取 x=160/407，恢复视口几何不变。活动拖动遇 App revision 取消，当前拖动后 x=239/995，重开同值。两轨恢复控制台后 x=180，夹取到 x=413，重开仍为 x=413，笔记内宽 238 | 3.382021 |
| Vue `narrow-recovery` | 320px 视口，恢复条内容宽 488px，可滚至 168px 并用 Enter 恢复最后一个面板。页面宽保持 320px | 1.763535 |
| Vue `restore` / `drag` / `isolation` | 正常重载，菜单与指针同义，Escape 不提交，输入焦点及局部状态保留 | 1.575289 / 1.762459 / 2.271887 |
| Windows 生成 `cargo test --locked -p auto-ui-tools --test dock_layout_component` | 1/1，Rust/Vue 正式包生成 | 0.81 |

正式产品从入口计时，校验移根副本及实际 Vue dist，记录 runner、工具与输入哈希，时限包含启动、观察和清理。修改移根 `app.at` 后拒绝启动（0.112157 秒），修改实际 Vue `dist/index.html` 后拒绝启动（0.419148 秒）。还原原字节后，上述正例通过。Vue 开发构建准备 50.627496 / 18.158563 秒，Windows 原生移根准备 0.234923 / 0.247644 秒，Linux 041/工作台移根准备 4.915833 / 0.680022 秒。Windows Rust 切面整条命令 2.510567 秒。Linux 041 两个 Xvfb 命令墙钟 9.443480 / 6.801556 秒。

保留首个 Vue restore 超时 17.550723 秒（工具 60d4…），旧切面重放 1.878096 秒（1aae…），正式本轮 1.575289 秒。041 的首个同会话诊断 17.004265 秒，初次补证在新计时下为 11.975770 秒。原 1280×800 与模拟连续切换诊断另有 16.402509、15.800337 秒，再以 1000×640 实窗、默认 Vulkan 和 Mesa 线程配置得到 10.096583 秒。960×600 的状态栏入口一度触发两次切换，事件名独立后行为通过，仍耗时 10.767663 秒。最终 800×520 用真实状态栏按钮，在编辑后完成组合序列，退出和重绑也计时。强制 GL 的诊断因 Xvfb surface 无法配置而失败，最终保留默认图形后端。

本轮执行脚本 SHA-256 `9ae9fe465dd37d98bcf9ffdb8a649436dcf719a003874371dda893cd3564bedc`。原始回执在计划暂存区 `repair-win/`、`repair-linux/`，工作阶段关键文件如下。

| 文件 | SHA-256 |
| --- | --- |
| `repair-linux/editor/receipt.json` | `abff992d22b32d843f3afc22c58015cfe576aa875521dc29335b985a8be105fe` |
| `repair-linux/editor-reopen/receipt.json` | `b50c22ef5c14aa1c26f64568e109c90edca3a5ccd886701ae07aa1e05b3c2404` |
| `repair-linux/editor/editor-after-move.png` | `ad42a553ee8ccc916153252046d4b6e581752e83476dad7bc2ad9cf4c546abc2` |
| `repair-win/vue-resize-run.stdout` | `2611431846da150c7ddcb3d92813980dc30c0bf085bc753f78814f5da67e40e4` |
| `repair-win/vue-narrow-recovery-run.stdout` | `21f0044a03f7579bd00b2679ff4c96a70be1980908d44a1d0ef014725ad9bbf1` |
| `review-independent/resize-noop.json` | `86c5bb7f74e399c06e6832c5e8e8f12247b1e3df13fda8396395f9c14991a082` |

第二轮独立复审补得三轨部分夹取宽度 160/610/216 和 160/266/200（1.245949 秒）。F-093-05 的 041 反例用时 5.065263 秒。保存版本为 2 时，组件已显示合法默认视图，但原 Ctrl+J 和「视图 → 切换 Console」仍传入被拒绝的保存值。组件菜单的恢复动作可正常提交，区分了组件能力与应用路由。

041 原动作现使用当前有效布局。保存值被拒绝时，动作根据已显示的有效默认布局工作。最终 `editor-invalid-layout` 先验证 Explorer 和编辑区域可用，错误确实显示，旧保存字段保持原字节。Ctrl+J 打开控制台并提交版本 1 布局。实际 X11 用例和清理 5.474604 秒，使用同一应用准备、默认图形后端、Mesa 软件线程 2。合法布局下同一 dirty 文档组合重放 9.809936 秒，重开及原菜单重放 9.918010 秒，外部 Xvfb 命令分别 10.222055 / 10.352733 秒。先前 4 线程的合法布局重放为 11.046200 / 10.117528 秒，后续通过提前设置测试窗口尺寸并调整测试显示线程配置重放。最终仍使用原撤销按钮，物理点击坐标的诊断失败留在暂存区。产品用例的计时覆盖运行材料校验、实际打开应用、验收、进程退出和端口重绑。

最后三项使用脚本 SHA-256 `ba4d4572974158fa2029d17c9c8d357e985147b4e8f302b447494845534005d5`，041 App 输入 SHA-256 `9d06c42be48b338916985d408c2ed69cdec4d51efce1004cef7bc0f37fc63746`。回执在暂存区 `repair-linux-f05-scoped/` 下。编辑回执 SHA-256 `0574815a5ccb7509a72cbb4b41dbc1b91dc1cd753cb6ad7a430d1c76656fe677`，重开回执 SHA-256 `5cebab056d2032d5293ebb7940778360cb52b2f1b666655f9aeee4d8f74b9679`。Windows 与 Vue 的用例入口、消费源码和生成的内容保持上一修订已验证的字节。此次变动仅限 041 动作与其用例路径。
