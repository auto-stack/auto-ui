# PLAN-297 独立复审记录（ACS-20B）

- **计划**：[PLAN-297 · AutoUI 跨块选区与交互控件取字模式（ACS-20B）](../plans/archive/297-cross-block-and-pickup-text-selection.md)
- **复审结论**：`final pass`（`review_scope: final`）
- **绑定实现提交**：`8659b40cb`（提交链 `0a28421c1` → `166d92f52` → `cb1a9958a` → `4e52ea7bf` → `8659b40cb`，基线 `origin/master@2f2d440fa`）
- **兄弟依赖锁**：`auto-lang@0a43610bb3`、`auto-parser@2ecf7a3`、`auto-web@f5ea253`、`auto-down@c4c9e89`
- **复审日期**：2026-12-26
- **复审者**：独立只读复审代理 `Independent Reviewer PLAN-297`（会话 `4e6c2fc4-521c-4bd5-9c05-dbe66be0bc63`）在同工作树 `D:/autostack/.wt/ui-297/auto-ui` 完成对抗性代码复审与全部 `r2` 收据核验。

## 复审轮次与闭环

1. **首轮复审（`4e52ea7bf` → `needs_fix`）**：
   - 发现 5 项阻塞缺陷（`F-01`～`F-05`）与 3 项非阻塞建议（`N-01`～`N-03`）：
     - **F-01**：`CrossBlockSelectionScope` / `TextPickupOverlay` 尚未接入任何生产原生宿主根视图。
     - **F-02**：取字模式下打开的 `Popover` overlay 仍可直接触发点击/误关；模态 `Popover` 未发 `EnterModalLayer`/`ExitModalLayer` 且吞掉了 `Ctrl/Cmd+Shift+A/X` 按键。
     - **F-03**：`SurfaceCollector` 未实现 `Operation::scrollable` + `traverse` 栈（导致视口外泄漏与平移偏移）；`CanvasTextSurface` 未裁剪越界 `CanvasLabel`。
     - **F-04**：未在聚焦 `TextInput`/`TextEditor`/`Terminal` 时让位；`Ctrl/Cmd+C` 缺 `!modifiers.shift()` 劫持了终端/DevTools `Ctrl+Shift+C`；`TextPickupOverlay` 未同步 `is_active_display_text_owner` 且吞掉了 `Window::Resized`/`KeyReleased`。
     - **F-05**：`checked_widget_view.js` 的 `nativeWidgetNode` 未输出 `data-auto-selectable="false"`、`data-auto-interactive="true"` 与密码 `data-auto-protected="true"`；`Ctrl+Shift+A` 未清旧原生 `Selection`；`Ctrl+C` 缺实时 DOM 复检与 `!shiftKey`；未提交可重放 V-06 测试。
     - **N-01～N-03**：`separator_between` 堆叠表格/同格多行误用 `\t`、拖动/取字选区未核验全节点 `content_rev`、空模态遮罩底层、`CanvasTextSurface` 除零守卫与嵌套 overlay 递归。
   - **修复**：提交 `8659b40cb` 全部闭环，并补齐 `plan297_web_checked_parity.rs` 与扩展后的 `p297_f01_f02_f03_f04_n02_review_fixes_end_to_end`。
2. **二轮终审（`8659b40cb` → `final pass`）**：
   - `F-01`：`wrap_display_text_root` 已接入 `devtools.rs`（`view_wrapped`、`DevToolsWrapper::view`、`native_pixels_view`）与 `desktop_host.rs`（`view_desktop`）。
   - `F-02`：`PickupOverlayGuard` 拦截底层 overlay 的鼠标/触控/`KeyPressed` 并将高亮置顶；`Panel::operate` 成对发出 `EnterModalLayer`/`ExitModalLayer` 或 `EnterPopover`/`ExitPopover`；`Panel::update` 放行未消费的 `Ctrl/Cmd+Shift+A/X` 与无 Shift `Ctrl/Cmd+C`。
   - `F-03`：`SurfaceCollector` 配对 `scrollable` + `traverse` 维护 `(clip_stack, translation_stack)`；`CanvasTextSurface` 守卫正幅面并裁剪至 canvas `bounds`。
   - `F-04`：`has_focused_editable_or_terminal` 结合 `terminal_focus_free()` 与 `FocusedEditableProbe`（配合 `FocusTarget` 标记 `EnterNonEditableFocus`/`ExitNonEditableFocus`）；`Ctrl/Cmd+C` 要求 `!modifiers.shift()` 且取字模式按键兜底放行 `Ctrl/Cmd+Shift+C`；同步 `is_active_display_text_owner` 并透传非指针系统事件。
   - `F-05`：`nativeWidgetNode` 输出 `data-auto-selectable="false"`、`data-auto-interactive="true"`（含可点击 `row`/`mouse-area`）与密码 `data-auto-protected="true"`；`Ctrl+Shift+A` 清旧原生选区并置 `data-auto-cross-block="active"`；`Ctrl+C` 强制 `!shiftKey`、`stopImmediatePropagation()` 与实时 DOM 复检；取字模式覆盖全部 11 类指针/鼠标/右键/触控事件；已提交 `plan297_web_checked_parity.rs` 验证真实 JS 源码切片。
   - `N-01`～`N-03`：全部核验闭环，无新引入回归或死代码。

## 独立核验验证收据（Windows AMD64，`D:/autostack/plan-artifacts/plan-297/`）

| 收据 / 入口 | 结果 | 耗时 |
|---|---|---|
| `r2-text-surface.txt`（`ui::iced::text_surface::tests::`） | 10 passed, 0 failed, 0 ignored | 0.00s |
| `r2-plan297-native.txt`（`plan297_cross_block_and_pickup`） | 5 passed, 0 failed, 0 ignored | 1.79s |
| `r2-plan297-web.txt`（`plan297_web_checked_parity`） | 1 passed, 0 failed, 0 ignored | 0.03s |
| `r2-plan293.txt`（`plan293_display_text_selection`） | 13 passed, 0 failed, 0 ignored | 3.84s |
| `r2-plan261.txt`（`plan261_desktop_input_and_file_services`） | 4 passed, 0 failed, 0 ignored | 0.47s |
| `r2-plan112.txt`（`plan112_a2vue_lane_store`） | 6 passed, 0 failed, 0 ignored | 0.35s |
| `node --check checked_widget_view.js` | exit 0 | — |

- 全部改动文件零新增 Rust 警告；无 `.autoos/specs.json` 改动；`SD-01`（`docs/specs/ui/text-selection.md` §5）与最终代码一致。

## 保留的非阻塞注记与平台边界

1. 历史入口 `devtools.rs::run_app_with_task` 仍直接调用 `component.view_iced()`（全部主宿主入口已包裹 `wrap_display_text_root`）。
2. 原生跨块拖选当前以整块（`0..len`）为粒度，纯模型层 `text_surface` 已支持块内 UTF-8 字节偏移，ACS-20A 保留单块字符级拖选。
3. 非零滚动偏移的实机命中/复制与 `TextEditor`/`Terminal` 独立运行期集成测试留作轻量化后续回归面；`terminal_focus_free()` 与 `TextEditor::operate` 路径已通过代码审查确认。
4. 非取字模式下打开的 `Popover` 若带 `on_dismiss`，`Escape` 仍优先关闭弹层；取字模式下 `Escape` 优先经 `PickupOverlayGuard` 退出取字且不误关弹层。
5. 平台边界：Windows AMD64 已由上述 `r2-*` 收据验证（严格 `PLAN293_REQUIRE_OS_CLIPBOARD=1` 门已在基线 `2f2d440fa` 签收且 `clipboard.rs` 未改动）；Spark Linux ARM64、Aunix 纯 Wayland 跨进程系统剪贴板粘贴与 `auto-os-config/auto/src/front/config_editor.at#L196` 人工目视拖选复制核验仍待对应宿主签收。
