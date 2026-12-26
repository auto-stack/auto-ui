# PLAN-293 交付报告 · AutoUI 普通显示文字默认可选、全选与复制（ACS-20A）

- **日期**：2026-12-26
- **计划归档**：[archive/293-default-display-text-selection.md](../plans/archive/293-default-display-text-selection.md)（9/9 步骤完成）
- **独立复审**：[plan-293.md](../reviews/plan-293.md)（`pass` @ `f23e505f`）
- **实现提交**：`d171961f`、`44dbb36d`、`f23e505f`（合入 `auto-ui/master`）
- **规范交付**：
  - SD-01（新增）：[docs/specs/ui/text-selection.md](../specs/ui/text-selection.md)
  - SD-02（更新）：[docs/specs/runtime/ace-package-widgets.md](../specs/runtime/ace-package-widgets.md)
  - SD-03（更新）：[docs/specs/runtime/native-codegen-semantics.md](../specs/runtime/native-codegen-semantics.md)

## 交付内容摘要

1. **原生 Iced 选区内核与协调**：
   - 修复 `SelectableText` 非原点双减坐标与滚动 `Scrollable` 内的 `CursorMoved` 平移坐标，严格区分 `ButtonPressed`（`cursor.position()`，遵守 `Cursor::Levitating` 视口裁剪/弹层隔离）与拖拽 `CursorMoved`（`cursor.land().position()`）。
   - 增加 `content_rev`/`selection_rev`/`last_instance_id`/`protected` 修订失效与 `selected_text_checked` 安全截取，消除换文（短文、UTF-8、等长异文）与实例复用时的崩溃或错拷；补齐 `shell.request_redraw()`、软折行选区矩形裁切与 `Widget::operate` 文本发现。
   - 在 `iced_widget::text` 提供跨控件单活动所有者协调器，由 `SelectableText`、`Rich`、`TextInput`、`TextEditor` 与 `Terminal` 共同遵守；支持块内 `Ctrl/Cmd+A`、`Ctrl/Cmd+C`、字素簇安全 `Shift+Arrow` 与首个 `Esc` 清选区。
2. **四类消费者默认值与交互隔离统一**：
   - Schema 两源（`aura.at` + `schema.rs`）、`View::text`/`View::text_styled`/`View::Rich`、`VNode`、`ace_native`、`ace_node_desktop/{widgets,package_view}`、`node_converter`、A2R（`ui_gen/rust.rs` 快速/普通/kit 分支）、Vue/A2Vue（`shadcn_attrs.rs`、`template_media.rs`、`script.rs`）与包 SFC/受检渲染器（`ace_package_sfc.rs`、`checked_widget_view.js`）统一普通显示文字默认可选，显式 `selectable: false` 与动态绑定完整保留。
   - `View::Button` 与交互式 `View::MouseArea`（可点击文字、图例、排序表头、链接）递归禁用内部文本选择，确保点击不抢占；Web 侧装饰性 `select-none` 父级不屏蔽正文，`<label for>` 短按聚焦与拖选互斥，受检渲染器每 `Document` 幂等安装块内 `Ctrl/Cmd+A` 与首 `Esc` 清选区。
3. **验证与基线证据（Spark Linux ARM64）**：
   - `auto-ui-compiler --lib`：**1230 passed; 0 failed**（含 `aura::` 55/55、`test_text_selectable_emits_user_select` 与全部 `test_a2vue_*`）。
   - `plan293_display_text_selection`：**9 passed; 0 failed**（V-01～V-05、V-07 300 行 + 5040B 代码 `total=240.87ms`、及 3 项复审对抗回归）。
   - `auto-ui-runtime --lib`（选区、`SelectableText`、VNode、AV 游标、SFC、layout_tests）：`36/36` 核心测试 + `63/63` `layout_tests` 全部通过；`plan112_a2vue_lane_store` `6/6`、`plan261_desktop_input_and_file_services` `2/2`。
   - 无头 Chromium 147.0.7727.0 CDP 驱动（`tests/display-text-selection/verify-web-chromium.mjs`）：**7/7** 真实键鼠拖选、块内 `Ctrl+A`、真实 `Ctrl+C`/`Ctrl+V` 互粘、`select-none` 父级、显式 `false`、`<label for>`、按钮隔离、输入框切焦与首/次 `Escape` 全通过。

## 平台交付边界

- **Spark Linux ARM64**：全部框架单元测试、集成测试、RQHost 剪贴板/IME 测试与真实 Chromium 147 CDP 浏览器测试均已通过。
- **Windows AMD64 增量补强与签收（`plan-293-win-polish`）**：
  - 补齐 4 项能力：原生 Iced `SelectableText` / `Rich` 右键上下文菜单（`Copy` / `Select All` overlay）、`View::SelectionScope` + `VirtualMark` + ACE 根 `(session, instance)` 的 `.instance_id(...)` 透传、可点击 `Row`/`Column`/`Container` 递归禁选（与 `inherit_text_color` 透明 wrapper 透传）、`clipboard_set_detailed`（`Committed` / `Queued` / `Failed` 显式区分与瞬时占用重试）。
  - 严格 `PLAN293_REQUIRE_OS_CLIPBOARD=1` 跨进程粘贴（`pwsh Get-Clipboard -Raw`）、`ace_native_window`、`plan261`、`plan112`、`auto-ui-compiler` 与 `auto-os-config` VM 启动/点击探针全部通过；同步更新 `docs/specs/ui/text-selection.md`（含单行截断 `Ctrl+A` 规则）。
- **仍待目标平台实机签收**：Aunix 纯 Wayland 跨进程系统剪贴板粘贴，以及 `auto-os-config/auto/src/front/config_editor.at#L196` 窗口内人工拖选复制目视核验；AutoOS 应用组合联验与后续 `ACS-20B` 跨块选择按路线接续。
