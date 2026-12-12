---
plan_id: PLAN-191
status: archived
feature_name: AGE F1 赛车可玩化引擎底座（漂移物理 + 2D Rally HUD + 多通道音频 + Wave3 直启宿主）
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-176, auto-ui/PLAN-178, auto-ui/PLAN-190]
paired_with: [age-examples/PLAN-049]
design_doc: docs/design/autographics/age-3d-flagship-playability-overhaul.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-008]
---

# PLAN-191: AGE F1 赛车可玩化引擎底座（`arcade_rally_3d` 配套）

> **状态**：`archived 8/8`。按 [AGE 3D 旗舰示例可玩化攻坚路线图（Route A）](../design/autographics/age-3d-flagship-playability-overhaul.md) 作为里程碑 **F1** 的引擎/桌面宿主侧合同，已与 [age-examples/PLAN-049](../../../age-examples/docs/plans/archived/049-age-f1-prism-coast-rally-playable-overhaul.md) 协同验收通过、归档并合入 `master`。

---

## 目标与范围

将 `autographics-prototype` 载具物理与 `age-3d-window` 桌面交互播放器升级到商业切片标准，消除旧 `arcade_rally_3d` 用 21 个 3D 方块拼七段数码管、缺少手刹漂移/氮气、缺少多声道赛车反馈及 HUD 仅硬编码服务 `neon_tunnel_runner` 的问题，同时前瞻打通 `SceneProfile::Wave3` 以便后续 F3/F4 直接复用。

---

## 实施任务（8/8）

- [x] **T1 — 载具漂移/氮气物理与复位能力** (`crates/autographics-prototype/src/physics3d/vehicle.rs`, `crates/autographics-auto-driver/src/lighting_env_scene/physics.rs`)
- [x] **T2 — `age-3d-window` Wave3 Profile 与可扩展 `GameManifest`** (`crates/autographics-auto-driver/src/bin/age-3d-window.rs`)
- [x] **T3 — 模块化 `IcedSurface` 2D 游戏 HUD 与 Rally 全套面板** (`crates/autographics-auto-driver/src/bin/age-3d-window.rs`)
- [x] **T4 — 多通道 `kira` 游戏音频扩展** (`crates/autographics-auto-driver/src/bin/age_3d_window/audio.rs`)
- [x] **T5 — 载具操控手感与相机动态桥接** (`crates/autographics-auto-driver/src/bin/age-3d-window.rs`)
- [x] **T6 — 单元测试与无头烟雾验证** (`agp::physics3d::vehicle::tests` 1/1、`plan176_rapier3d_physics` 8/8、`age-3d-window` 4/4)
- [x] **T7 — 回归门禁验证** (`verify_f1_rally_playable.py` PASS + `verify_wave2_gate.py --controls` 15 paired states `max_channel_diff=0` PASS)
- [x] **T8 — 独立复审、归档、合并与工作树清理**
