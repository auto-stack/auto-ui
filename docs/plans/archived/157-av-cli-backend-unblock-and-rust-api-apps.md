---
plan_id: PLAN-157
status: archived
feature_name: AV CLI 后端放行与 api=rust 应用适配
author: [Antigravity]
created_at: 2026-12-08
updated_at: 2026-12-08
plan_revision: 1
current_step: 3
total_steps: 3
depends_on: [PLAN-155, PLAN-156]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-157 AV CLI 后端放行与 api=rust 应用适配

## 0. 变更摘要

2026-12-08 r1。解除 [PLAN-155](155-av-startup-screenshot-audit.md) 中 25 个被 `auto run -r av` 误拒的 `api: "rust"` 目标（13 个示例 + 12 个 AutoOS 应用），并修复其放行后暴露出的运行问题。

## 1. 背景与根因

`auto-man/crates/auto/src/cmd_run.rs` 将 `pac.at` 中的 `api: "rust"`（Vue/axum 代码生成配置）与显式 `--server rust` 混为一谈，在进入 `auto-ui-tool` 前直接拒绝。实际上受检 AV 桌面车道只依赖 `src/back/api.at`，上述 25 个目标中有 24 个已具备 `src/back/api.at`（另 1 个 `auto-video` 为纯前端）。

## 2. 执行步骤

- [x] T-01 修复 `auto-man` `cmd_run.rs` 门控逻辑：保留 `--server rust` 及纯 Rust 后端（有 `src/back/Cargo.toml` 且无 `src/back/api.at`）的拒绝；放行具备 `src/back/api.at` 或纯前端的项目，并补充单测。
- [x] T-02 用探针逐项启动 25 个新放行目标，记录新增编译/运行/首屏问题。
- [x] T-03 修复放行后暴露出的共性与个例问题。

## 3. 交付与独立复审结论

- **合入提交**：`auto-man@eb53cc13da`（配套修复合入 `auto-lang@c4851dff63`、`auto-ui@f1f45706a0`）。
- **单测验证**：`auto --test plan005_av_ui_cli` (12/12)。
- **全量复测**：`PLAN-155` 原被 CLI 拒绝的 25 项入口中，23 项在 `PLAN-159` 中成功出窗截图（另 `demo/027-file-manager` 与 `app/jade-edit` 在 90s 冷编译上限触及超时，热缓存单独探针已出窗）。
