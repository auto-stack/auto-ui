---
id: 211
title: "AGE Racing F1.9: AI Driver Kernel, Wave2 Host Pose Sync & Random Grid"
status: archived
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/archived/069-age-racing-ai-grid-and-builder-refactor.md
---

# PLAN-211 — AI 赛车手内核、Wave2 宿主姿态同步与随机发车格

## 目标
为赛车提供基于 Frenet 坐标系与风格画像的真实竞争型 AI 对手内核（`agp::gameplay3d::racing`），打通 `set_node_pose` 在 Wave2 物理/非物理路径的真实生效能力，并在 `age_3d_window/race.rs` 落地 `RaceDirector`（随机发车格、多车同场、动态超车/阻挡/失误/尾流、4 轮联动、赛后排名结算与结果面板）。

## 检查清单
- [x] **T1 (`agp/src/gameplay3d/racing/*`)**：创建 `gameplay3d::racing` 模块并注册至 `lib.rs`：`track.rs`（`RaceTrack::from_samples` 闭环重采样、曲率、银行角投影与 wrap，修复左手法则下 `-bank` 符号并与 `spline.py` 对齐）、`line.rs`（迭代松弛 `racing_line` 与曲率/加减速 `speed_profile`）、`driver.rs`（9 种 `DriverStyle`、`DriverProfile`、`CarPerformance`、`AiDriver` 反应延迟/失误/超车防重叠/阻挡/尾流/末圈冲刺/碰撞惩罚/轻量橡皮筋与 `defense` 夹紧）、`grid.rs`（`SplitMix64`、`grid_slots` 双列错位排位）、`standings.rs`（`ProgressTracker` 含负起步偏移、`RaceStandings`）；`gameplay3d` 单元测试 **13/13** 全绿，`physics3d::vehicle` **10/10** 全绿。
- [x] **T2 (`lighting_env_scene/{physics,wave2,racing}.rs`)**：让 `set_node_pose` 在 `step_wave2` 与 `step_physics` 生效：非动态刚体（`body_by_visual`）在步进前通过 `PhysicsScene::apply_host_poses` 传送（忽略动态刚体），纯视觉节点在 `finish` 闭包 `synchronize`/`advance_camera_with_overrides` 之后应用 `apply_pose_map`；`lighting_env_scene` 单元测试 **5/5** 全绿（含运动学刚体推动动态刚体与碰撞事件验证）。
- [x] **T3 (`age_3d_window/race.rs` + `rally.rs`)**：实现 `RaceDirector`，解析 `rally.track.samples`、`field_size`、`ai_rivals`、`grid` 与 `drivers`（缺失时平滑回退旧逻辑）；CLI `--seed`、`--grid-slot`、`--difficulty easy|normal|hard`；开赛玩家随机发车格、`set_node_pose` 驱动对手车体与 4 轮旋转转向、`CollisionStart` 映射至 `on_contact`；赛后 AI 继续跑完或 25s 超时，展示 Results 面板；更新 HUD 排行榜（含 `initial_place` 与通用 `ordinal_place`）、小地图色点与 `GRID P{n}` 提示；输出 `rally_field_size`、`rally_grid_slot`、`rally_seed`、`rally_ai`、`rally_standings`。同时收紧测试机器人 `rally_autopilot_keys` 的过弯安全包络（`20.0 / kappa`, clamp `[18.0, 46.0]`）与加速带期间提前制动裕度（`-4.0 m/s`, `+1.0` 制动阈值），避免高架赛道 Stage 3 经 `boost_pad_2` 进入急弯时超速爬上外侧路肩（未改动真实车辆物理或赛道资产）。
- [x] **T4 (Verify)**：
  - `cargo test -p agp --lib gameplay3d` (**13/13**), `--lib physics3d::vehicle` (**10/10**)
  - `cargo test -p autographics-auto-driver --lib lighting_env_scene` (**5/5**), `--bin age-3d-window` (**38/38**, 含 `rally_autopilot_keys_steers_cleanly_toward_next_waypoint`), `--test plan171_age_3d_window` (**2/2**)
  - 协同 `age-examples/PLAN-069`：`verify_f1_rally_playable.py` 全绿（`Easy(1ST)=[53.58s, 81.02s, 127.68s]`, `Normal=[P1/6 53.58s, P2/6 78.67s, P1/4 125.26s]`, `Slots=[4, 3, 2, 2, 3, 4]`）；`verify_wave2_gate.py --controls` 15 场景三端奇偶对比 `bad=[]` 与 4 项负对照通过（唯一历史回归失败为既有 `2d: example.json missing`）；Stage 3 第 500 帧侧倾实测截图确认对手与玩家车辆均贴合坡面路面。
- [x] **T5 (Review & Archive)**：两轮独立复审（主复审 + 增量复审）均 PASS，无阻塞项与临时调试残留；归档并合并至主干、清理 worktree。
