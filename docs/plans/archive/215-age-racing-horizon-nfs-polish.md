---
id: 215
title: "AGE Racing F1.13: Horizon/NFS Polish (Cameras, Skill Chain, Slipstream, Records)"
status: archived
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/073-age-racing-world-tour-polish-and-gate.md
---

# PLAN-215 — 视效与玩法终极打磨（多视角、特技连击、尾流、战绩塔与记录）

## 目标
补齐对标《极限竞速：地平线》与《极品飞车》的完整赛场演出与沉浸体验：4 种可切换视角、4Hz 实时战绩塔、错向横幅警报、尾流加速、特技连击链、起跑倒计时灯架、位置变动/末圈提醒，以及本地最优成绩持久化。

## 检查清单
- [x] **T1 (4 视角切换 `C`)**：基于会话既有相机覆盖参数与新增 `LightingEnvSession::set_camera_pose_override` 实现 `Chase`、`Far Chase`、`Hood / Bumper`、`Cinematic`（赛事广播点），支持 `--camera` CLI 与 `[C]` 循环切换。
- [x] **T2 (赛事反馈 HUD 与玩法)**：实现 4Hz 战绩塔（3 字母车手代号、颜色、秒差）、`WRONG WAY - TURN AROUND!` 倒行警报、玩家尾流判定与连续牵引/回氮气（`boost_timer <= 0.0` 防护）、特技连击系统（漂移/擦肩无碰撞同层高差/干净超车/飞跃/尾流，1..5x 倍率 3s 及检查点/冲线结算、碰撞清零、Results 展示 `SKILL SCORE`）、F1 5-Pod 起跑灯架与完美起步窗、排名升降/末圈提醒。
- [x] **T3 (记录持久化)**：按赛道与车型保存本机最佳成绩至 `<manifest_root>/.save/records.json`（`--smoke-out` 时跳过磁盘写入，I/O 失败静默降级），并在 `TrackSelect` 展示 `BEST` 与 Results 展示 `NEW TRACK RECORD!`。
- [x] **T4 (Verify)**：
  - `cargo test --bin age-3d-window`：`58 passed; 0 failed`（0 warnings in `age_3d_window`）
  - 协同 `age-examples/PLAN-073`：`verify_f1_rally_world_tour.py` 通过（`PASS F1.13 World Tour`: 7 赛道 Easy 全部 `1ST`，Normal 全部 `P1`，`137.8–230.0 FPS`，`AC=558.6fps`）；Wave 2 15 组 `av/ac/a2r` 成对渲染 `max_channel_diff=0`、`game_oracles()` 与 `rejects()` 全部通过
- [x] **T5 (Review & Archive)**：更新设计文档状态与路线图、独立评审子代理（`research`）增量复核 `PASS`（确认纯 ASCII HUD 与同层高差过滤）、归档至 `docs/plans/archive/` 并 `--no-ff` 合并清理。
