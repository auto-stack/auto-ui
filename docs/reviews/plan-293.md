# PLAN-293 独立复审记录（ACS-20A）

- **计划**：[PLAN-293 · AutoUI 普通显示文字默认可选、全选与复制](../plans/archive/293-default-display-text-selection.md)
- **复审结论**：`pass`
- **绑定提交**：`f23e505f173f15e05ba9ab3ea1a28abc898b44f8`（提交链 `d171961f` → `44dbb36d` → `f23e505f`，基线 `auto-ui/master@3e8727dc`）
- **复审日期**：2026-12-26
- **复审方式**：独立只读复审代理（`PLAN-293 Independent Reviewer`）在同工作树 `/home/zpm/autostack/.wt/ui-293/auto-ui` 重放代码审查、对抗性边界检查与全部必验命令。

## 复审轮次与闭环

1. **首轮复审（`d171961f` → `needs_fix`）**：
   - 发现 3 项 P1：
     1. 交互式 `AbstractView::MouseArea`（含 A2R 可点击 `text`、图表图例、可排序表头、带子件链接）未对子文本调用 `disable_text_selection`，导致默认可选 `SelectableText` 抢占 `MouseArea::on_press`。
     2. 滚动 `Scrollable` 内的 `SelectableText` 与 `Rich` 在 `CursorMoved` 分支读取了未平移的窗口事件坐标而非 `Scrollable` 平移后的 `cursor.land().position()`。
     3. `SelectableText::update` 未调用 `shell.request_redraw()`，实窗中选区高亮与清除无法及时重绘。
   - 发现 4 项 P2：Vue `shadcn_attrs.rs` `<label for>` 重复 `@click` 与动态 `:style` 冲突风险；A2R `a2r_kit_element` 丢弃 `badge`/`th`/`td` 显式 `selectable: false`；`selection_rects` 对软折行未选中视觉 run 画出 2px 细条；SD-01 需明确受检 Web 与独立 A2Vue `Ctrl+A` 范围差异。
   - **修复**：提交 `44dbb36d` 全部修复并补齐回归测试。
2. **二轮复审（`44dbb36d` → `needs_fix`）**：
   - 发现 1 项 P1 回归：`SelectableText::dispatch_update` 对所有鼠标事件无条件调用 `cursor.land().position()`，导致有界 `Scrollable` 视口外被裁切的不可见 `SelectableText` 在 `ButtonPressed` 时把 `Cursor::Levitating` 误判为可点击命中，吞掉 `Scrollable` 外侧按钮点击；且 `cursor_pos == None` 时未清空活动选区。
   - **修复**：提交 `f23e505f` 仅在 `CursorMoved` 使用 `cursor.land().position()`，`ButtonPressed` 严格使用 `cursor.position()` 并在视口外/边界外清除活动选区，同时新增红绿复现回归测试 `p293_p1_clipped_scrollable_text_never_steals_external_button_click`。
3. **终轮复审（`f23e505f` → `pass`）**：
   - 全部 P0/P1/P2 清零；SD-01（`docs/specs/ui/text-selection.md`）、SD-02（`docs/specs/runtime/ace-package-widgets.md`）与 SD-03（`docs/specs/runtime/native-codegen-semantics.md`）与实现一致；工作树干净（0 符号链接，`Cargo.lock` 无漂移）。

## 独立重放验证实录（Spark Linux ARM64）

| 入口命令 | 结果 | 耗时 |
|---|---|---|
| `cargo test --offline -p auto-ui-compiler --lib -- aura:: test_text_selectable test_a2vue_` | 74 passed, 0 failed | 0.24s |
| `cargo test --offline -p auto-ui-runtime --features ace-bridge --test plan293_display_text_selection -- --test-threads=1 --nocapture` | 9 passed, 0 failed（V-07: 300 rows + 5040B code `total=240.87ms`） | 2.03s |
| `cargo test --offline -p auto-ui-runtime --features ace-bridge --lib -- ui::iced::selection::tests:: ui::iced::selectable_text::tests:: test_text_selectable_passthrough every_provided_text_is_consumed_once_on_the_example_sources --test-threads=1` | 36 passed, 0 failed | 1.92s |
| `bun tests/display-text-selection/verify-web-chromium.mjs`（Chromium 147.0.7727.0 CDP） | 7/7 checks PASSED | ~1s |
| `cargo test --offline -p auto-ui-runtime --features ace-bridge --lib -- ui::iced::layout_tests --test-threads=1`（一轮重放） | 63 passed, 0 failed | 25.02s |
| `cargo test --offline -p auto-ui-runtime --features ace-bridge --test plan112_a2vue_lane_store` | 6 passed, 0 failed | 0.45s |
| `cargo test --offline -p auto-ui-runtime --features ace-bridge --test plan261_desktop_input_and_file_services -- v01_ime_preedit_commit_cancel_and_focus_switch_isolation v02_shortcuts_and_clipboard_copy_paste_across_rqhost_windows --test-threads=1` | 2 passed, 0 failed | 0.62s |

## 平台范围核定

- **已验证（Spark Linux ARM64）**：Iced / `Simulator` / AV / 受检包 / A2R / Vue / A2Vue / Chromium 147 CDP 真实键鼠拖选与互粘 / RQHost 剪贴板代理与 IME 隔离。
- **已验证（Windows AMD64 方案 A 增量补强）**：原生右键上下文菜单（`SelectableText` + `Rich`）、`SelectionScope` / `VirtualMark` / ACE 根 `instance_id` 透传、可点击 `Row`/`Column`/`Container` 禁选、`clipboard_set_detailed` 与 `PLAN293_REQUIRE_OS_CLIPBOARD=1` 跨进程粘贴（`V06_WINDOWS_OS_CROSS_PROCESS_PASTE=VERIFIED`）、`ace_native_window`、`plan261`、`plan112` 与 `auto-os-config` VM 启动/点击探针。
- **待目标平台实机签收**：Aunix 纯 Wayland 跨进程系统剪贴板粘贴与 `auto-os-config/auto/src/front/config_editor.at#L196` 窗口内人工拖选复制目视核验。
