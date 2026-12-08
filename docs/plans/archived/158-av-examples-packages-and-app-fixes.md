---
plan_id: PLAN-158
status: archived
feature_name: AV 示例、共用包与应用定点修复
author: [Antigravity]
created_at: 2026-12-08
updated_at: 2026-12-08
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [PLAN-155, PLAN-156]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-158 AV 示例、共用包与应用定点修复

## 0. 变更摘要

2026-12-08 r1。修复 [PLAN-155](155-av-startup-screenshot-audit.md) 中定位到的单个示例、共用包与外部应用的源码或清单错误。

## 1. 执行步骤

- [x] T-01 修复 `packages/date-picker/date_util.at:190` 残留 `->` 语法错误（`016-calendar`）。
- [x] T-02 修复 `examples/ui/remote-frame-e2e/{fixture,host}/src/front/app.at` 中 `on {}` 缺失前导 `.` 的消息名。
- [x] T-03 为 `examples/ui/ace-hello-minimal` 与 `examples/ui/ace-node-counter` 补齐最小 `pac.at` 清单，并验证现有单测不回归。
- [x] T-04 修复 `jade-edit/pac.at:27` 的 `bps` 依赖路径为 `../auto-lang/packages/blueprints`。
- [x] T-05 修复 Wave 1/2 探针中发现的其余单点示例/应用源码问题。

## 2. 交付与独立复审结论

- **合入提交**：`auto-ui@f1f45706a0`、`jade-edit@4db178576b`。
- **复测验证**：`016-calendar`、`remote-frame-e2e--fixture`、`remote-frame-e2e--host`、`ace-hello-minimal`、`ace-node-counter`、`004-profile-card`、`026-database`、`041-auto-edit` 等均在 `PLAN-159` 中成功出窗并完成首屏抽检。
