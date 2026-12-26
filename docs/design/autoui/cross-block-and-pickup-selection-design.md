# AutoUI 跨块选区与交互控件取字模式设计

2026-12-26 · [ACS-20A 默认可选设计](display-text-selection-design.md) · [显示文字选择路线](display-text-selection-roadmap.md#extended) · [PLAN-297](../../plans/archive/297-cross-block-and-pickup-text-selection.md) · [现行规范](../../specs/ui/text-selection.md)

**在 ACS-20A 普通显示文字单块默认可选的基础上，补齐跨块连续选区、内容/可见全选、交互与复合表面的无误触取字模式，以及专用引擎与 Web 端对等契约。**

本设计不改变 ACS-20A 的单块默认可选、单活动所有者、显式 `selectable: false`、受保护内容禁拷及 `Ctrl/Cmd+C` 仅写入一次等既有不变量。

## 1. 跨块选区与全选模型（`text_surface` + `CrossBlockSelectionScope`）

### 1.1 纯模型 `TextSurfaceNode`

在 `crates/auto-ui-runtime/src/ui/iced/text_surface.rs` 定义与 Iced 解耦的纯数据与算法层：

- **`SurfaceKind`**：区分 `DisplayText`、`RichText`、`TableCell { row, col }`、`InteractiveLabel`、`WindowChrome`、`PopoverText`、`CanvasText`。
- **`TextSurfaceNode`**：记录单块可提取文字的逻辑身份、几何、层级、内容修订与安全属性：
  - `id: u64`（稳定实例/作用域哈希）
  - `content_rev: u64`（原文修订号，变化即作废既有跨块端点）
  - `kind: SurfaceKind`
  - `text: String`
  - `bounds: Rect`（窗口逻辑坐标 `{ x, y, width, height }`）
  - `modal_layer: u16`（主内容层为 `0`，打开的模态/对话框层递增）
  - `interactive: bool`（是否位于按钮、菜单项、排序表头、窗口标题栏等交互控件内）
  - `protected: bool`（密码/受保护策略；优先级最高，任何模式均排除）
  - `selectable: bool`（显式 `selectable: false` 节点在普通跨块模式下排除）
  - `visible: bool` 与 `clip: Option<Rect>`（已卸载、隐藏或被视口完全裁剪的节点排除）
  - `order_hint: usize`（稳定平局裁决序号）
- **可见性与安全过滤 `filter_accessible_surfaces`**：
  1. 仅保留 `modal_layer == active_modal_layer`（严格隔离模态外背景文字）。
  2. 排除 `!visible`、空文本或与有效视口/裁剪区无正面积交集的节点（`is_clipped_out`）。
  3. 无条件排除 `protected == true`，即使 `include_interactive == true`（取字模式永不旁路安全保护）。
  4. 当 `include_interactive == false`（普通跨块模式）时排除 `interactive == true` 与 `!selectable` 节点。
  5. **去重规则**：对同内容或完全重叠的嵌套重复表面（同 `id` 或归一化 `bounds` 高度重叠且文本一致/包含）按层级与 `order_hint` 去重，杜绝重复复制。
  6. **阅读顺序排序**：按 `(y 容差行桶, x, order_hint)` 排序，默认 `y_tolerance = 6.0px`；同一表格行或同一水平基线的相邻块按左到右排列，跨行按上到下排列。

### 1.2 跨块端点、序列化与失效

- **`CrossBlockEndpoint`**：`{ node_id: u64, content_rev: u64, byte_offset: usize }`。
- **`CrossBlockSelection`**：`{ anchor: CrossBlockEndpoint, head: CrossBlockEndpoint }`。
- **有效性校验**：提取前核对 `anchor` 与 `head` 均存在于当前过滤后的可达集合、各自 `content_rev` 匹配当前节点、`byte_offset` 落在合法 UTF-8 `char` 边界；任一不匹配返回 `None`（永不 panic、永不拷贝过期原文）。
- **正反向抽取 `extract_cross_block_text`**：按排序后索引确定起止节点与段内字节切片（起止在同一节点时退化为单段区间抽取；反向拖选自动归一化起点与终点）。
- **分隔符序列化**：
  - 同行相邻 `TableCell` 或同一水平行内邻接单元格使用 `\t` 连接。
  - 不同行或跨段落/跨非表格块使用 `\n` 连接。
  - 首尾不附加多余分隔符。
- **可见全文抽取 `extract_visible_all_text`**：按阅读顺序拼接当前过滤集合内全部可达节点原文，复用相同 `\t`/`\n` 序列化规则。

### 1.3 作用域与快捷键（`Ctrl/Cmd+Shift+A`）

- 普通单块 `Ctrl/Cmd+A` 仍归属 ACS-20A 的活动显示文字块。
- **`Ctrl/Cmd+Shift+A`**：在当前 `CrossBlockSelectionScope` 内触发可见内容全选（不混入模态外、隐藏、已回收或裁剪外节点），保持 `Ctrl/Cmd+C` 写入剪贴板一次、`Escape` 先清选区再向上透传。
- **单活动所有者协作**：跨块选区激活时调用 `clear_active_display_text_selection()` 释放单块所有者；输入框/编辑器/终端获焦或单块重新获得选区时立即清除跨块选区。

## 2. 交互控件与复合表面取字模式（`TextPickupOverlay`）

### 2.1 进入与退出

- **触发方式**：统一快捷键 `Ctrl/Cmd+Shift+X`，或桌面宿主显式调用开关动作进入/退出取字模式；支持触控长按/无障碍命令入口复用同一状态机。
- **零误触拦截**：取字模式开启期间，顶层 `TextPickupOverlay` 拦截并消费鼠标按下/拖动/释放/点击事件，底层按钮、菜单项、排序表头、窗口标题栏、Canvas 点击目标不收到任何点击消息（零误触）。
- **恢复语义**：按 `Escape`、再次按 `Ctrl/Cmd+Shift+X` 或复制完成后（可配置自动退出）恢复底层交互，不残留捕获状态、不损坏底层控件 hover/focus 状态。
- **安全边界**：`protected == true` 节点在取字模式下仍不可见、不可命中、不可复制；提示条明确标示当前处于取字模式。

### 2.2 覆盖的表面

- 按钮、菜单项、窗口标题栏文字、排序表头（`Table` header）、`Popover`/临时提示文字（[projection.rs#L2704](../../../crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs#L2704)）、`Overlay` 浮层文字（[projection.rs#L2466](../../../crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs#L2466)）、`Canvas`/`CanvasPainter` 绘图文字（[projection.rs#L76](../../../crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs#L76)、[projection.rs#L2629](../../../crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs#L2629)）。
- 表格多格选择与 `table_resize.rs` 列宽拖拽解耦：普通模式保留排序与拖拽语义，取字模式仅收集可见 `TableCell` 与表头文字。
- `Canvas` 文字仅采集真实绘图命令携带的文本与坐标，不伪造未渲染或被裁剪文字。

## 3. 专用引擎隔离原则

- **Reader / AutoDown**：保持原生阅读命令与章节/块级定位协议，跨块纯文本复制不伪造批注或持久化锚点定位。
- **Terminal / TextEditor / TextInput**：保持原生选择、IME 组合输入、`Ctrl+C` / `Ctrl+Shift+C` / `Ctrl+Shift+L` 快捷键优先级；获焦即清除跨块与取字选区。
- **WebView**：保持宿主内原生选择引擎与权限边界，安全区域不允许通过取字模式旁路。

## 4. Web / Vue 端对等契约

- 在 `crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js`（既有 `installCheckedDisplayTextSelection` 在 [#L1054](../../../crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js#L1054)）基础上保持幂等安装：
  - 支持 `Ctrl/Cmd+Shift+A` 在活动模态/容器范围执行可见文字跨块全选（排除 `data-auto-protected`、`display: none`、`visibility: hidden`、`aria-hidden="true"`、模态外背景）。
  - 支持 `Ctrl/Cmd+Shift+X` 切换取字覆盖层（捕获点击阻止底层按钮误触，`Escape` 退出并恢复）。
  - 复制遵循浏览器 DOM `Selection` / 剪贴板单次写入与 `Escape` 首清选区规则。
- 独立普通 A2Vue SFC 维持最小入侵原则，默认依赖浏览器原生 DOM 跨块选区与 ACS-20A 的 `user-select` 样式输出。

## 5. 验证与平台口径

- 纯模型与协调器单测：`ui::iced::text_surface::tests::` 与集成测试套件。
- 平台验收区分 Spark Linux ARM64、Windows AMD64 与 Aunix 纯 Wayland；未实测平台保持显式待验标注，不以单端结果替代跨平台签收。
