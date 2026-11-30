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
