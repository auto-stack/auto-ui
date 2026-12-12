---
id: 215
title: "AGE Racing F1.13: Horizon/NFS Polish (Cameras, Skill Chain, Slipstream, Records)"
status: pending
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/073-age-racing-world-tour-polish-and-gate.md
---

# PLAN-215 — 视效与玩法终极打磨（多视角、特技连击、尾流、战绩塔与记录）

## 目标
补齐对标《极限竞速：地平线》与《极品飞车》的完整赛场演出与沉浸体验：4 种可切换视角、4Hz 实时战绩塔、错向横幅警报、尾流加速、特技连击链、起跑倒计时灯架、位置变动/末圈提醒，以及本地最优成绩持久化。

## 检查清单
- [ ] **T1 (4 视角切换 `C`)**：基于会话既有相机覆盖参数（必要时新增轻量辅助函数）实现 `Chase`、`Far Chase`、`Hood / Bumper`、`Cinematic`（起终线）。
- [ ] **T2 (赛事反馈 HUD 与玩法)**：实现 4Hz 战绩塔（3 字母车手代号、颜色、秒差）、`WRONG WAY` 倒行警报（进度回退 >1s 且速度 >5m/s）、玩家尾流判定与加速回氮气（25m 内横向 <2.5m 且 >25m/s）、特技连击系统（漂移/擦肩 <1.5m 无碰撞/干净超车/飞跃/尾流，倍率 3s 结算、撞击清零、Results 展示得分）、起跑灯架 HUD 与完美起步窗、排名升降提示与末圈提示音。
- [ ] **T3 (记录持久化)**：按赛道与车型保存本机最佳成绩至 `<manifest_root>/.save/records.json`（失败静默降级），并在 `TrackSelect` 展示。
- [ ] **T4 (Verify)**：
  - `cargo test -p autographics-auto-driver --bin age-3d-window` 全绿
  - 协同 `age-examples/PLAN-073`：`verify_f1_rally_world_tour.py` 与 `verify_wave2_gate.py --controls` 全绿，全截图视觉审计通过
- [ ] **T5 (Review & Archive)**：更新设计文档状态与路线图、独立复审、归档、合并清理。
