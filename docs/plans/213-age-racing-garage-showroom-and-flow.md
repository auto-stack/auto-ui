---
id: 213
title: "AGE Racing F1.11: 3D Garage Showroom & Frontend RaceFlow"
status: pending
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/071-age-racing-garage-showroom-scene.md
---

# PLAN-213 — 3D 旋转车库展厅与前端选车/选赛道流程

## 目标
对标《极品飞车》与《地平线》的赛前车库体验：无参数启动桌面可执行文件时默认进入 3D 旋转聚光灯展厅（`RaceFlow::{Garage, TrackSelect, Racing, Results}`），支持左右选车旋转展示与入场动画、英文参数对比 HUD、赛道与难度选择、赛中 `Esc` 返回车库，以及完整的车库冒烟测试参数。

## 检查清单
- [ ] **T1 (`age_3d_window/frontend.rs`)**：实现 `RaceFlow` 状态机与 `mount_project(project, overlay, hud_kind)` 通用挂载函数；无 `--stage` 且无竞赛 smoke 参数时若配置了 `garage` 则默认进入车库（`--garage` 强制进入）。
- [ ] **T2 (Garage 展厅交互与动画)**：使用 `set_node_pose` 驱动当前选定车型与 4 轮在展台持续旋转，换车时播放 `0.35s` 缩放/落位过渡并将旧车移至台下（`y = -200`）；实现 `GameHudKind::Garage` 与纯英文 Iced 展厅 HUD（品牌/车名/级别徽章/4 项评分条/参数行/左右翻页提示/`T` 切换转向灵敏度）及 `TrackSelect` 叠层（W/S 选赛道、左右调难度、Enter 开赛）。
- [ ] **T3 (流程闭环与 Smoke)**：实现 `Results` 快捷跳转（Enter 回车库 / R 重开 / N 下一赛道）与赛中 `Esc` 返回车库；支持 `--smoke-garage`、`--smoke-garage-cycle`（输出 `<out-stem>-<carid>.png`）与 `--smoke-flow`；输出 `flow_state`、`garage_car`、`garage_angle`；补齐流程状态机单元测试。
- [ ] **T4 (Verify)**：
  - `cargo test -p autographics-auto-driver --bin age-3d-window` 全绿
  - 协同 `age-examples/PLAN-071`：9 车旋转展厅图审通过、同车两帧旋转差异、`--smoke-flow` 通过
- [ ] **T5 (Review & Archive)**：独立复审、归档、合并清理。
