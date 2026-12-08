---
plan_id: PLAN-156
status: archived
feature_name: AV 框架渲染与运行时共性问题修复
author: [Antigravity]
created_at: 2026-12-08
updated_at: 2026-12-08
plan_revision: 1
current_step: 9
total_steps: 9
depends_on: [PLAN-155]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-156 AV 框架渲染与运行时共性问题修复

## 0. 变更摘要

2026-12-08 r1。基于 [PLAN-155](155-av-startup-screenshot-audit.md) 的根因分组结果，集中修复 `auto-ui` 与 `auto-lang` 中影响多示例与多应用的框架级缺陷。

## 1. 目标

优先解决以下框架共性问题：
1. **Iced 颜色与渲染管线**：补齐 `Color::Accent` / `Color::OnAccent` 映射；修复 `StretchLine` 双遍布局导致 `window::Action::Screenshot` 前 `Weak<Paragraph>` 失效的问题。
2. **布局与组件映射**：`owns_viewport` 识别 `min-h-screen`、`apply_row_style` 消费 `min_height`；补齐 `table-row` / `table-head` / `table-cell` 行列布局及默认样式；修复 `MouseArea` 样式透传；修复动态 `image (src: ...)` 求值。
3. **单文件与包车道编译/投影**：修复 `ace_source_prep.rs` 切片越界 panic、`prepare_package_source` 缺失 `rewrite_canvas_scene_bindings`、消除 Component 车道调试回退视图（`003`、`005`、`010`、`012`、`auto-clock` 等）。
4. **`auto-lang` ACE/AV 编译器与运行时**：修复 `watch` 误报 `source.age.handler-cycle`、CST `step_member` 静默丢弃 `.type` 关键字、以及 `live_session/children.rs` 对命名 `slot` 与 `__supplied_slot_names` 的支持；排查 `008-pricing-table` 的 `"$39"` 与 `014-weather` 的 `h.temp` 求值问题。

## 2. 执行步骤

- [x] T-01 修复 `auto-lang` `watch` 误报 `source.age.handler-cycle`（`026-database`）。
- [x] T-02 修复 `auto-lang` CST `step_member` 丢弃 `.type`（`auto-weather` `map-view`）。
- [x] T-03 修复 `auto-lang` `live_session/children.rs` 命名 `slot` 与 `__supplied_slot_names`（`041-auto-edit`）。
- [x] T-04 修复 `auto-ui` `Color::Accent` / `Color::OnAccent`（`002-counter`、`005-login`）。
- [x] T-05 修复 `auto-ui` `StretchLine` 双遍布局 `Weak<Paragraph>` 失效（`008`、`014`、`auto-weather`）。
- [x] T-06 修复 `auto-ui` `owns_viewport` / `apply_row_style`（`auto-monitor`）、`table-row` 布局（`025-sys-monitor`）与 `MouseArea` 样式透传（`auto-paint`）。
- [x] T-07 修复 `auto-ui` `ace_source_prep.rs` 切片越界（`ui-gallery`）与 `rewrite_canvas_scene_bindings`（`031-paint`）。
- [x] T-08 修复 `auto-ui` 动态 `image (src: ...)`（`004-profile-card`）并消除单文件调试回退视图（`003`、`005`、`010`、`012`、`auto-clock`）。
- [x] T-09 完成双仓单测与工具重建，在隔离探针中验证上述目标。

## 3. 交付与独立复审结论

- **合入提交**：`auto-lang@c4851dff63`、`auto-ui@f1f45706a0`。
- **单测验证**：`ace-av --lib live_session::` (21/21)、`ace-av --lib live_view::` (1/1)、`ace-core plan1134_age_numeric_compat` (8/8)、`auto-ui-runtime --features ace-bridge --lib ui::ace_widget_packages` (14/14)。
- **全量复测**：见 [PLAN-159](159-av-full-matrix-reverification-and-diff.md)，上述渲染、投影与运行时缺陷均已修复并通过首屏视觉抽检。
