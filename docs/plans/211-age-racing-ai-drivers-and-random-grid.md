---
id: 211
title: "AGE Racing F1.9: AI Driver Kernel, Wave2 Host Pose Sync & Random Grid"
status: pending
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/069-age-racing-ai-grid-and-builder-refactor.md
---

# PLAN-211 — AI 赛车手内核、Wave2 宿主姿态同步与随机发车格

## 目标
为赛车提供基于 Frenet 坐标系与风格画像的真实竞争型 AI 对手内核（`agp::gameplay3d::racing`），打通 `set_node_pose` 在 Wave2 物理/非物理路径的真实生效能力，并在 `age_3d_window/race.rs` 落地 `RaceDirector`（随机发车格、多车同场、动态超车/阻挡/失误/尾流、4 轮联动、赛后排名结算与结果面板）。

## 检查清单
- [ ] **T1 (`agp/src/gameplay3d/racing/*`)**：创建 `gameplay3d::racing` 模块并注册至 `lib.rs`：`track.rs`（`RaceTrack::from_samples` 闭环重采样、曲率、银行角投影与 wrap）、`line.rs`（迭代松弛 `racing_line` 与曲率/加减速 `speed_profile`）、`driver.rs`（9 种 `DriverStyle`、`DriverProfile`、`CarPerformance`、`AiDriver` 反应延迟/失误/超车防重叠/阻挡/尾流/末圈冲刺/碰撞惩罚/轻量橡皮筋）、`grid.rs`（`SplitMix64`、`grid_slots` 双列错位排位）、`standings.rs`（`ProgressTracker` 含负起步偏移、`RaceStandings`）；补齐全部 9+ 项单元测试。
- [ ] **T2 (`lighting_env_scene/{physics,wave2,racing}.rs`)**：让 `set_node_pose` 在 `step_wave2` 与 `step_physics` 生效：非动态刚体（`body_by_visual`）在步进前通过 `PhysicsScene::apply_host_poses` 传送（忽略动态刚体），纯视觉节点在 `finish` 闭包 `synchronize` 之后应用 `apply_pose_map`；新增 `lighting_env_scene` 单元测试验证运动学刚体推动动态刚体与碰撞事件。
- [ ] **T3 (`age_3d_window/race.rs` + `rally.rs`)**：实现 `RaceDirector`，解析 `rally.track.samples`、`field_size`、`ai_rivals`、`grid` 与 `drivers`（缺失时平滑回退旧逻辑）；CLI `--seed`、`--grid-slot`、`--difficulty easy|normal|hard`；开赛玩家随机发车格、`set_node_pose` 驱动对手车体与 4 轮旋转转向、`CollisionStart` 映射至 `on_contact`；赛后 AI 继续跑完或 25s 超时，展示 Results 面板；更新 HUD 排行榜、小地图色点与 `GRID P{n}` 提示；输出 `rally_field_size`、`rally_grid_slot`、`rally_seed`、`rally_ai`、`rally_standings`。
- [ ] **T4 (Verify)**：
  - `cargo test -p agp gameplay3d` 全绿
  - `cargo test -p autographics-auto-driver --lib lighting_env_scene` 与 `--bin age-3d-window` 全绿
  - 协同 `age-examples/PLAN-069`：`verify_f1_rally_playable.py` 与 `verify_wave2_gate.py --controls` 全绿
- [ ] **T5 (Review & Archive)**：独立复审、归档、合并并清理 worktree。
