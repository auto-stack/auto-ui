# AutoUI 普通显示文字默认选择、全选与复制规范

Status: current contract, auto-ui/PLAN-293 (ACS-20A) + auto-ui/PLAN-297 (ACS-20B).

本规范定义 AutoUI 原生（Iced / AV / 受检包 / A2R）与 Web（Vue / A2Vue / 包 SFC / 受检 JS 渲染器）对普通显示文字的选择、块内全选、复制与焦点边界合同。

## 1. 文字角色与默认值

- **默认可选角色**：`text`、`label` 及其别名、普通裸文本叶、`span`、`p`、`h1`..`h6`、静态说明/错误/只读值/静态 `badge`、静态表格单元格（`th`/`td`/`table-head`/`table-cell`）、对话框标题与正文、只读代码块（`codeblock` / `font-mono`）以及单块 `View::Rich` 段落，在未显式声明 `selectable` 且不处于交互控件内部时，默认有效选择性为 `true`。
- **显式值保留**：
  - Schema 两源（`crates/auto-ui-compiler/schema/aura.at` 与 `crates/auto-ui-compiler/src/aura/schema.rs`）中 `text`/`label` 的 `selectable` 缺省值均为 `true`。
  - 各消费通道区分“省略”“显式 `true`”“显式 `false`”与动态表达式绑定；不得把显式 `selectable: false` 吞并或误改为 `true`。
  - 父级容器或 `label` 显式声明 `selectable: false` 时，向下传播至其普通显示文字子树，内部未显式覆盖的文本节点保持不可选。
- **交互与装饰隔离**：
  - 按钮（`button`、`sidebar_menu_button`、`tabs-trigger`、`alert-dialog-action`、`alert-dialog-cancel` 等交互触发器）、交互式 `MouseArea`（`on_click`/`on_double_click`/`on_release`/`on_context_menu`）与可点击布局件（`Row`/`Column`/`Container` 携带 `onclick`/`on_right_click`）内部嵌套的 `text`/`span` 不开启默认选择（原生经 `disable_text_selection` 递归置 `false`，Web 经 `in_button_depth` / `inButton` 排除 `user-select: text`），确保单次点击只由交互所有者处理一次。
  - 带点击/跳转目标的交互链接默认不抢占点击；无点击目标的纯文本元素按普通显示文字处理。
  - 装饰性 `select-none` 父容器不会屏蔽独立普通显示文字（Vue/SFC/受检渲染器在显示文字节点上显式输出 `user-select: text`）。
  - 关联输入控件的 `<label for="...">`：短按（选区折叠）仍激活关联输入；完成拖选（选区非空）时阻止点击默认行为，不抢占焦点。

## 2. 原生坐标命中、样式覆盖与失效隔离

- **单一坐标变换**：`SelectableText::update` 与 `draw` 统一以窗口坐标输入并在命中时仅做一次 `point - anchor` 局部变换，消除非原点偏移下的双减偏移。滚动 `Scrollable` 内的拖拽 `CursorMoved` 读取平移后的 `cursor.land().position()`，按下 `ButtonPressed` 严格读取 `cursor.position()` 以遵守 `Cursor::Levitating` 视口裁剪。
- **实例身份作用域**：`View::SelectionScope`（FNV-1a 64-bit `selection_instance_hash`）与 `VirtualMark` 通过 `projection.rs` 线程局部 `SelectionScopeGuard` 将 `.instance_id(...)` 透传至全部 4 处 `Rich` / `SelectableText` 投影点；`ace_node_desktop` 对字面量 `key`/`id` 元素与 `(session, instance)` 根视图自动包裹作用域。
- **格式不绕过选择**：Iced 投影中 `font-mono`、`underline`、`line-through` 与 `View::Rich` 路径均保留文字选择与 `Widget::operate` 文本发现能力，不因样式分支丢失可选性。
- **内容与身份修订失效**：
  - `SelectableText` 维护 `content_rev`、`selection_rev`、`last_content`、`last_instance_id`、`owner_id`。
  - 文本内容变更（含短文截断、UTF-8 多字节替换、等长异文替换）、`instance_id` 变化、窗口失焦或受保护标记开启时，立即清空选区、拖动与连击状态并释放活动所有权；纯布局/样式重排在身份与原文未变时保留选区。
  - 字节区间截取严格通过 `selected_text_checked` 验证 `start < end <= len` 与 UTF-8 字符边界；`Shift+ArrowLeft/Right/Home/End` 扩选按字素簇（含组合音标与 ZWJ emoji）移动，不拆字素。

## 3. 单一活动目标、快捷键与安全边界

- **单一窗口活动所有者**：`iced_widget::text` 提供共享的原子所有者协调器（`allocate_display_text_owner` / `claim_display_text_owner` / `is_active_display_text_owner` / `release_display_text_owner` / `clear_active_display_text_selection`），由 `SelectableText`、`Rich`、`TextInput`、`TextEditor` 与 `Terminal` 共同遵守。
- **快捷键优先级**：
  - 点击或激活普通显示文字后，`Ctrl/Cmd+A` 仅全选当前活动块；`Ctrl/Cmd+C` 与原生右键菜单（`SelectableText` / `Rich` `Widget::overlay` 的 `Copy` / `Select All`）产出一致的原文并仅写入剪贴板一次；无选区、失效或受保护时 `Copy` 禁用且零写入。隐藏或未挂载分支永不复制；溢出截断的单行标签在 `Ctrl/Cmd+A` 时按完整渲染原文复制（除非脱敏或显式 `selectable: false`），与 Web CSS 行为一致。
  - `clipboard_set_detailed` 返回显式 `ClipboardWriteOutcome::{Committed, Queued, Failed}`（含瞬时占用重试），区分系统已提交、宿主代理排队与 OS 拒绝失败，不伪报成功。
  - 首个 `Escape` 在存在非空显示文字选区时仅清空选区并捕获事件；选区已空时放行至弹层/对话框/应用快捷键。
  - 聚焦 `TextInput`、`TextEditor` 或 `Terminal` 时立即清空活动显示文字选区，不干扰输入框、编辑器、终端或 IME 组合输入快捷键。
  - Web 端全局键盘监听（`__autoActionsKeydown` / `__autoBindKeydown` 与受检渲染器 `installCheckedDisplayTextSelection`）遵循相同的首个 `Escape` 清选区与非空选区 `Ctrl/Cmd+C` 放行规则，且受检渲染器每 `Document` 幂等安装一次（重挂不重复注册）以提供当前显示文本块的块内 `Ctrl/Cmd+A`；独立普通 A2Vue SFC 保持浏览器原生 DOM 选区、`user-select: text`/`none` 样式输出与全局键表首 `Escape`/`Ctrl+C` 守卫，不向独立组件注入文档级监听器。
- **受保护内容**：`protected(true)` 与密码字段拒绝选区与剪贴板写入，安全限制优先于显式 `selectable: true`。

## 4. 平台验证边界

- Spark Linux ARM64：原生 `SelectableText`/`Rich`/Iced `Simulator`、四类消费者一致性、V-01～V-07 与无头 Chromium 147 CDP 真实鼠标拖选/键盘全选/复制粘贴已验证；RQHost 剪贴板代理与 IME 隔离已通过 `plan261_desktop_input_and_file_services`。
- Windows AMD64（方案 A 增量签收）：原生右键菜单（`SelectableText` + `Rich`）、`SelectionScope`/`VirtualMark`/ACE 根 `instance_id` 透传、可点击 `Row`/`Column`/`Container` 禁选、`clipboard_set_detailed` 与严格跨进程粘贴门（`PLAN293_REQUIRE_OS_CLIPBOARD=1`，`"Display Scale"` 与 `"Hello 世界\t café 😀\nLine 2"` `Committed`）、`ace_native_window`、`plan261`、`plan112` 与 `auto-os-config` VM 启动/点击探针已通过。
- 仍待实机签收：Aunix 纯 Wayland 跨进程系统剪贴板粘贴，以及 `auto-os-config/auto/src/front/config_editor.at#L196` 窗口内人工拖选复制目视核验；不得由单端替代推定。

## 5. 跨块选区、交互取字模式与复合表面（ACS-20B）

承接 `auto-ui/PLAN-297`（设计见 `docs/design/autoui/cross-block-and-pickup-selection-design.md`）。本节扩展 ACS-20A 的单块默认选择能力，不改变原有单块默认可选、单活动所有者、显式 `selectable: false`、受保护禁拷及单次剪贴板写入等不变量。

- **纯表面模型（`ui::iced::text_surface`）**：
  - 与 Iced 运行时解耦的 `SurfaceKind`、`Rect`、`TextSurfaceNode`、`FilterOptions`、`CrossBlockEndpoint`、`CrossBlockSelection`。
  - `filter_accessible_surfaces` 执行：仅保留当前 `active_modal_layer`（严格隔离模态外背景）、排除隐藏/空文本/非有限几何/`clip` 与 `viewport` 裁剪外节点、无条件排除 `protected == true`（即使 `include_interactive == true`）、普通跨块模式排除 `interactive == true` 与 `!selectable`、按 `id` 及 ≥ 80% 面积重合且同文本规则去重，并按 `y_tolerance = 6.0px` 行带分桶排阅读顺序。
  - `extract_cross_block_text` / `extract_visible_all_text` 严格校验 `content_rev` 与 UTF-8 `char` 边界（过期、越界或非法边界返回 `None`，零 panic），同行 `TableCell` 以 `\t` 分隔，跨行或非表格块以 `\n` 分隔，空切片不产生悬挂分隔符。
- **跨块选区作用域（`ui::iced::cross_block_scope::CrossBlockSelectionScope`）**：
  - 生产原生宿主统一通过 `ui::iced::text_pickup_overlay::wrap_display_text_root`（`TextPickupOverlay(CrossBlockSelectionScope(...))`）包裹根视图（`devtools.rs` 的 `view_wrapped`/`DevToolsWrapper::view`/`native_pixels_view` 与 `desktop_host.rs` 的 `view_desktop`）。
  - 通过按需 `Widget::operate` 遍历（`SurfaceCollector`）采集文本表面，空闲帧零树拷贝、零字符串分配；在 `Operation::scrollable` + `traverse` 中维护 `(clip_rect, cumulative_translation)` 栈，自动剔除滚动视口外条目并将视口内条目平移至窗口屏幕坐标。
  - 普通 `Ctrl/Cmd+A`（无 Shift）永不拦截，完全保留 ACS-20A 单块全选语义；`Ctrl/Cmd+C` 严格要求 `!modifiers.shift()` 以保留终端/DevTools 的 `Ctrl+Shift+C`。
  - `Ctrl/Cmd+Shift+A` 选中当前活动模态层（按非空可见非保护文本计算，空模态不屏蔽底层）内的全部可见可达非保护文本；跨两块显示文字拖动 ≥ 6px 自动升级为跨块连续选区（支持正反向，并对 `lo..=hi` 全部节点校验 `content_rev`）。
  - `Ctrl/Cmd+C` 复检全部选定节点修订号后单次写入剪贴板；首个 `Escape` 清除跨块选区并捕获事件；失焦或单窗口所有者被其他控件抢占时立即清空。
- **交互与复合表面零误触取字模式（`ui::iced::text_pickup_overlay::TextPickupOverlay`）**：
  - `Ctrl/Cmd+Shift+X` 切换取字模式（进入时若聚焦 `TextInput`/`TextEditor`/`Terminal` 则让位；默认 `auto_exit_on_copy = true`）。
  - 激活期间拦截并消费全部 `Event::Mouse` 与 `Event::Touch`（并通过 `PickupOverlayGuard` 包裹打开的 `Popover`/`ContextMenu` overlay 阻断直接点击与误关闭，高亮置顶绘制）；非指针系统事件（如 `Window::Resized`、`KeyReleased`）继续透传避免卡键或尺寸失步。
  - 允许选取交互标签文字，但仍绝对排除 `protected` 与模态外背景；按 `Escape`、再次 `Ctrl/Cmd+Shift+X`、失焦、外部 `clear_active_display_text_selection()` 或默认复制完成后退出并完整恢复底层交互。
- **复合表面与语义标记**：
  - `SelectableText::operate` 发出 `SurfaceDirective::SelectableText`（携带 `owner_id`/`instance_id`/`content_rev`/`protected`）并去重后续 `operation.text`。
  - `TableResize::operate` 按 `(row, col)` 成对发出 `EnterTableCell`/`ExitTableCell`；`separator_between` 仅在同一表格行、不同列且 `y` 差值在 `y_tolerance` 内时使用 `\t`，避免堆叠表格或同格多行误用制表符。
  - `projection.rs` 接入 `CanvasTextSurface`（按 `CanvasPainter::draw` 同源 `(sx, sy)` 缩放并守卫正幅面、裁剪至 canvas `bounds` 后发出 `CanvasLabel`）、`SurfaceTag::interactive`（`Button` 及可点击 `MouseArea`）、`SurfaceTag::non_selectable`（显式 `selectable: false`）、`SurfaceTag::modal_layer`（非穿透 `Overlay`）、`SurfaceTag::protected`（密码 `Input`）与 `SurfaceTag::editable`（`Input`/`Textarea`）；`FocusTarget::operate` 标记 `EnterNonEditableFocus`/`ExitNonEditableFocus` 避免误判为可编辑控件。
  - `Panel::operate` 对模态 `Popover`（`self.modal == true`）发出 `EnterModalLayer`/`ExitModalLayer`，否则发出 `EnterPopover`/`ExitPopover`；`Panel::update` 放行未消费的 `Ctrl/Cmd+Shift+A/X` 与无 Shift 的 `Ctrl/Cmd+C`；`collect_surfaces` 递归遍历嵌套 overlay。
- **专用引擎隔离**：
  - 聚焦 `TextInput` / `TextEditor` / `Terminal` 时跨块与取字快捷键自动让位；抢占单窗口所有者立即清空跨块与取字选区，IME 与 `Ctrl+Shift+C` 等原生快捷键优先级不变。
  - 跨块复制 `View::Rich` 原文时不触发 `Rich::on_selection` 回调，不伪造 Reader/AutoDown 批注定位。
- **Web 受检渲染器对等（`checked_widget_view.js`）**：
  - `nativeWidgetNode` 显式输出 `data-auto-selectable="false"`、`data-auto-interactive="true"`（含可点击 `row`/`mouse-area`）与密码框 `data-auto-protected="true"`。
  - 在 `installCheckedDisplayTextSelection(doc)` 的既有幂等守卫内新增 `Ctrl/Cmd+Shift+A`（先清除旧原生选区再选中活动模态/容器内可见非保护非交互文本 `\t`/`\n` 序列化）、`Ctrl/Cmd+Shift+X` 取字覆盖层（捕获阶段拦截 `pointerdown/pointerup/mousedown/mouseup/click/dblclick/contextmenu/auxclick/touch*` 实现零误触，`Escape`/复制后恢复），以及 `Ctrl/Cmd+C`（要求 `!shiftKey`）实时 DOM 复检（变动或新增保护立即失效零写入）。
- **ACS-20B 平台验证边界**：
  - Windows AMD64 已完成 `text_surface` 单测、`plan297_cross_block_and_pickup` 集成测试、`plan297_web_checked_parity`（Node 执行真实 `checked_widget_view.js`）与既有 `plan293`/`plan261`/`plan112` 回归；Spark Linux ARM64 与 Aunix 纯 Wayland 仍待对应宿主实机签收。
