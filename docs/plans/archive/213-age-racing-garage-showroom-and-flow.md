---
id: 213
title: "AGE Racing F1.11: 3D Garage Showroom & Frontend RaceFlow"
status: completed
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/archive/071-age-racing-garage-showroom-scene.md
---

# PLAN-213 — 3D 旋转车库展厅与前端选车/选赛道流程

## 目标
对标《极品飞车》与《地平线》的赛前车库体验：无参数启动桌面可执行文件时默认进入 3D 旋转聚光灯展厅（`RaceFlow::{Garage, TrackSelect, Racing, Results}`），支持左右选车旋转展示与入场动画、英文参数对比 HUD、赛道与难度选择、赛中 `Esc` 返回车库，以及完整的车库冒烟测试参数。

## 检查清单
- [x] **T1 (`age_3d_window/frontend.rs`)**：实现 `RaceFlow` 状态机、`CarStats` 类型化反序列化与 `mount_session_with_overrides` 通用挂载路径；无 `--stage` 且无竞赛 smoke 参数时若配置了 `garage` 则默认进入车库（`--garage` 强制进入）。
- [x] **T2 (Garage 展厅交互与动画)**：使用 `set_node_pose` 驱动当前选定车型与 4 轮在展台持续旋转（`TURNTABLE_TOP_Y = 0.14` + `GARAGE_CHASSIS_GROUND_OFFSET = 0.48` 轮胎贴台），换车时播放 `0.35s` 缩放/落位过渡并将旧车移至台下（`y = -200`，含快速连续换车 `pending_park_cars` 清理队列）；实现 `GameHudKind::Garage` 与纯英文 Iced 展厅 HUD 及 `TrackSelect` 叠层。
- [x] **T3 (流程闭环与 Smoke)**：实现 `Results` 快捷跳转（Enter 回车库 / R 重开 / N 下一赛道）与赛中 `Esc` 返回车库；支持 `--smoke-garage`、`--smoke-garage-cycle` 与 `--smoke-flow`；输出 `flow_state`、`garage_car`、`garage_angle`、`flow_transitions`；补齐单元测试（快速连切排队、轮胎贴台、入口兼容性）。
- [x] **T4 (Verify)**：
  - `cargo test --bin age-3d-window` **52/52** 通过（0 warnings）
  - 协同 `age-examples/PLAN-071`：`verify_f1_rally_playable.py` 通过（`PASS F1.11 Rally`: 9 车展厅 `2.89 ms/f`，全流程切换 + 3 赛道 Easy/Normal AI 全通过；Wave2 门禁 14×3 赛道对比 + 4 负控全通过）。
- [x] **T5 (Review & Archive)**：独立复审发现并修复快速连切残影问题后 `VERDICT: PASS`，归档并合并至 `master`。
