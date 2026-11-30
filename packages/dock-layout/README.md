# DockLayout 与 DockPanel

`DockLayout` 为窗口内工作区提供分割、标签组、移靠、隐藏和恢复。`DockPanel` 用 `panelId` 标识调用方的内容，默认 slot 中可以放表单、编辑器或应用组件。标题、最小尺寸和关闭权限由面板表定义。

## 接入

在项目 `pac.at` 中声明 `dock_layout` 依赖，并在调用方 widget 中导入同一包。实际接法见[工作台示例](../../examples/dock-workbench/src/front/app.at)和 [041 编辑器](../../examples/ui/041-auto-edit/src/front/app.at)。

```at
DockLayout (layout: .workspace, defaultLayout: .initial_workspace,
    panels: .panels, revision: .workspace_revision,
    onlayoutRequested: .ApplyWorkspace($event)) {
    slot (name: "panel-notes") {
        DockPanel (panelId: "notes") {
            textarea (value: .draft, oninput: .EditDraft, placeholder: "笔记") {}
        }
    }
}
```

与上面插槽匹配的面板表和初始布局如下。

```json
[{"id":"notes","title":"笔记","slotName":"panel-notes","closable":false,"minWidth":240,"minHeight":160}]
```

```json
{"version":1,"root":"documents","nodes":[{"id":"documents","kind":"tabs","panels":["notes"],"active":"notes"}],"hidden":[]}
```

## 输入和事件

| 名称 | 类型 | 用途 |
| --- | --- | --- |
| `layout` | `str` | 应用接受并提供的当前 JSON 布局 |
| `defaultLayout` | `str` | 重置目标及首次载入失败时的备用布局 |
| `panels` | `List` | 每个面板的 `id`、`title`、`slotName`、`closable`、`minWidth`、`minHeight` |
| `revision` | `int` | 应用接受候选后递增，用于拒绝旧手势和动作 |
| `disabled` | `bool` | 停止交互，保留当前工作区 |
| `layoutRequested` | `str` | JSON 请求含 `seq`、`baseRevision`、`command` 和完整候选 `layout` |
| `error` | `str` | JSON 错误含 `code` 和 `message` |

应用收到请求后先检查 `baseRevision`，然后一次接受候选并更新修订。用独立的应用或工作区 Storage 键保存布局 JSON。编辑器文本、表单草稿、文件路径和业务对象仍由调用方持有。坏布局保留先前有效工作区，首次载入优先使用有效默认布局。错误码包括 `invalid_layout`、`unknown_panel`、`invalid_slot`、`unsupported_layout_version` 和 `invalid_size`。

`split` 的 `axis` 为 `horizontal` 或 `vertical`，至少有两个 `children`，对应的正整数 `weights` 总和为 10000。`tabs` 的 `active` 必须是组内面板。每个面板恰好出现于一个标签组或 `hidden` 中，所有节点均从根可达。没有可见面板时布局为 `root: null` 和 `nodes: []`，面板菜单仍可恢复内容。

拖动活动标签的手柄可移靠，活动标签上的「移动」按钮提供同样的放置选项。拖动分割线或使用底部扩缩按钮可调整比例，Escape 取消未提交的拖动。实际位移为零时保留原权重。「面板」菜单用于恢复隐藏内容。在窄窗中，工作区和超宽的恢复菜单可以各自滚动。

## 运行示例

进入 `examples/dock-workbench`。用 `auto run -r vm` 启动原生窗口，或用 `auto gen -p` 生成 Vue 工程后在 `gen/front/vue` 安装依赖并运行 Vite。示例以应用 Storage 写入布局，可恢复控制台并重开检查。

视觉和交互检查见[公共组件执行与视觉指南](../../docs/design/autoui/common-components-execution-and-visual-guide.md)。

## 验证

`cargo test --locked -p auto-ui-tools --test dock_layout_component` 检查两个组件的 Rust 和 Vue 生成。`tests/product/verify_dock_layout.py` 接收 `--auto-bin`、`--ui-tool-bin`、`--out-dir` 和 `--backend native|vue`。先用目标 `--case` 和 `--prepare` 生成对应应用的输入，再用同一输出目录验收。同一应用的用例可共用准备结果。用例计时包含运行输入校验、启动、交互和清理。`reopen` 和 `editor-reopen` 接收前一次检查返回的 `--resume-storage`。

Linux 指针和 041 用例通过专用 X11 显示发送实际输入。使用 `xvfb-run -a -s "-screen 0 1400x950x24"` 运行。Vue 用例需要 Playwright Chromium。原生测试在每次退出后检查会话进程和独立 MCP 端口。
