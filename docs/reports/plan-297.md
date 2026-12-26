# PLAN-297 交付报告 · AutoUI 跨块选区与交互控件取字模式（ACS-20B）

- **日期**：2026-12-26
- **计划归档**：[archive/297-cross-block-and-pickup-text-selection.md](../plans/archive/297-cross-block-and-pickup-text-selection.md)（8/8 步骤完成）
- **独立复审**：[plan-297.md](../reviews/plan-297.md)（`final pass` @ `8659b40cb`）
- **实现提交链**（基线 `origin/master@2f2d440fa`）：`0a28421c1` → `166d92f52` → `cb1a9958a` → `4e52ea7bf` → `8659b40cb`
- **规范交付**：
  - SD-01（更新）：[docs/specs/ui/text-selection.md](../specs/ui/text-selection.md) §5

## 交付内容摘要

1. **纯跨块选区与表面模型（`ui::iced::text_surface`）**：
   - 新增与 Iced 解耦的 `SurfaceKind`、`Rect`、`TextSurfaceNode`、`FilterOptions`、`CrossBlockEndpoint`、`CrossBlockSelection`，实现模态层隔离、`clip`/`viewport`/隐藏/NaN 排除、无条件 `protected` 排除、`id` + ≥ 80% 重叠同文去重、`y_tolerance = 6.0px` 行带阅读顺序排序、`content_rev`/UTF-8 边界校验与同行不同列 `TableCell` `\t` / 其余 `\n` 序列化。
2. **原生跨块选区作用域与零误触取字模式**：
   - 新增 `CrossBlockSelectionScope`（`cross_block_scope.rs`）：按需 `Widget::operate` 遍历（空闲帧零拷贝）、配对 `Operation::scrollable` + `traverse` `(clip_stack, translation_stack)` 滚动视口裁剪与屏幕坐标平移、`Ctrl/Cmd+Shift+A` 可见全文全选（不抢占单块 `Ctrl/Cmd+A`）、跨两块拖选升级、`lo..=hi` 全节点 `content_rev` 校验、无 Shift `Ctrl/Cmd+C` 单次写入与首个 `Escape` 清选区。
   - 新增 `TextPickupOverlay` + `PickupOverlayGuard`（`text_pickup_overlay.rs`）：`Ctrl/Cmd+Shift+X` 切换取字模式，全面拦截鼠标/触控/`KeyPressed` 透传至底层控件与打开的 `Popover`/菜单 overlay（零误触、高亮置顶），放行非指针系统事件与 `Ctrl/Cmd+Shift+C`，同步 `is_active_display_text_owner`，支持 `Escape`/再按/失焦/复制后自动恢复。
   - 新增统一根包装 `wrap_display_text_root`，接入生产原生宿主 `devtools.rs`（`view_wrapped`、`DevToolsWrapper::view`、`native_pixels_view`）与 `desktop_host.rs`（`view_desktop`）。
3. **复合表面与专用引擎隔离**：
   - 接入 `SelectableText::operate`、`TableResize::operate`、`CanvasTextSurface`（正幅面守卫 + canvas `bounds` 裁剪）、`SurfaceTag::{interactive, non_selectable, modal_layer, protected, editable}`、`FocusTarget` `EnterNonEditableFocus`/`ExitNonEditableFocus` 及 `Popover` `Panel::{operate, update}`（模态隔离与快捷键冒泡）。
   - `has_focused_editable_or_terminal` 保护 `TextInput`/`TextEditor`/`Terminal`/IME 快捷键优先级；跨块复制 `View::Rich` 原文不触发 `Rich::on_selection` 批注回调。
4. **Web 受检渲染器对等（`checked_widget_view.js`）**：
   - `nativeWidgetNode` 显式输出 `data-auto-selectable="false"`、`data-auto-interactive="true"` 与密码 `data-auto-protected="true"`。
   - 幂等监听器支持 `Ctrl/Cmd+Shift+A`（清除旧原生选区后按活动模态可见非保护非交互文本序列化）、`Ctrl/Cmd+Shift+X` 取字覆盖层（拦截 11 类指针/鼠标/右键/触控事件）、实时 DOM 复检与 `!shiftKey` `Ctrl/Cmd+C`。
   - 提交可重放集成测试 `crates/auto-ui-runtime/tests/plan297_web_checked_parity.rs` 直接验证真实 JS 源码。

## 验证收据（Windows AMD64，`D:/autostack/plan-artifacts/plan-297/`）

| 测试套件 / 收据 | 结果 | 耗时 |
|---|---|---|
| `ui::iced::text_surface::tests::`（`r2-text-surface.txt`） | 10 passed, 0 failed | 0.00s |
| `plan297_cross_block_and_pickup`（`r2-plan297-native.txt`） | 5 passed, 0 failed | 1.79s |
| `plan297_web_checked_parity`（`r2-plan297-web.txt`） | 1 passed, 0 failed | 0.03s |
| `plan293_display_text_selection`（`r2-plan293.txt`） | 13 passed, 0 failed | 3.84s |
| `plan261_desktop_input_and_file_services`（`r2-plan261.txt`） | 4 passed, 0 failed | 0.47s |
| `plan112_a2vue_lane_store`（`r2-plan112.txt`） | 6 passed, 0 failed | 0.35s |

## 平台边界与后续说明

- **已验证（Windows AMD64）**：上述全部 `r2-*` 套件通过，改动文件零新增 Rust 警告；`node --check checked_widget_view.js` 通过。严格 `PLAN293_REQUIRE_OS_CLIPBOARD=1` 跨进程粘贴门已在基线 `2f2d440fa` 签收（本案未改动 `clipboard.rs`）。
- **仍待目标平台实机签收**：Spark Linux ARM64、Aunix 纯 Wayland 跨进程系统剪贴板粘贴，以及 `auto-os-config/auto/src/front/config_editor.at#L196` 窗口内人工拖选复制目视核验。
- **保留的非阻塞注记**：见 [plan-297.md §保留的非阻塞注记与平台边界](../reviews/plan-297.md#保留的非阻塞注记与平台边界)。
