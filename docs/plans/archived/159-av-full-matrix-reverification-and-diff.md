---
plan_id: PLAN-159
status: archived
feature_name: AV 全量矩阵复测与前后对比交付
author: [Antigravity]
created_at: 2026-12-08
updated_at: 2026-12-08
plan_revision: 1
current_step: 3
total_steps: 3
depends_on: [PLAN-156, PLAN-157, PLAN-158]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-159 AV 全量矩阵复测与前后对比交付

## 0. 变更摘要

2026-12-08 r1。待 [PLAN-156](156-av-framework-rendering-and-runtime-fixes.md)、[PLAN-157](157-av-cli-backend-unblock-and-rust-api-apps.md)、[PLAN-158](158-av-examples-packages-and-app-fixes.md) 合并落地后，使用同一对锁定指纹的 `auto.exe` 与 `auto-ui-tool.exe` 逐项重跑 71 个目标的 `auto run -r av`，保存前后对比截图并完成独立复审。

## 1. 执行步骤

- [x] T-01 冻结最终 `auto.exe` 与 `auto-ui-tool.exe` 构建并记录 SHA-256。
- [x] T-02 逐项执行 71 个目标的 `auto run -r av`，保存首屏 PNG、运行日志与结构化结果。
- [x] T-03 生成与 PLAN-155 逐项对照的前后截图对比报告与可视化索引，完成复审并归档收尾。

## 2. 冻结基线与最终交付结果

- **冻结二进制**：
  - `auto.exe` (`84348024d78589a30e9e5c2c8f85077171ad47a0d33e2bb31e1d29f915490c12`)
  - `auto-ui-tool.exe` (`05b6b8fbe36db530901f0160c21c86aae06a1a2ddb395491a7e4fb54af7fd1e9`)
- **71 项全量结果**（对比 [PLAN-155](../155-av-startup-screenshot-audit.md) 的 36/71）：
  - **67 / 71 出窗截图**（`35 KEPT_SHOT + 32 NEW_SHOT`），净增 **+31**。
  - `demo`：39 / 40 出窗（`demo/027-file-manager` 90s 冷编译超时）。
  - `app`：27 / 29 出窗（`app/jade-edit` 90s 冷编译超时；`app/os-config` 缺外部独立构建的 `auto_os_config_back.dll`）。
  - `host-gallery`：1 / 2 出窗（`ui-gallery` 受限于多示例 `src/gallery/demos/` 模块根）。
- **交付产物**：[前后对比画廊](file:///D:/autostack/plan-artifacts/plan-159/auto-ui/index.html) · [复测报告](file:///D:/autostack/plan-artifacts/plan-159/auto-ui/report.md) · [结果 CSV](file:///D:/autostack/plan-artifacts/plan-159/auto-ui/results.csv)。
