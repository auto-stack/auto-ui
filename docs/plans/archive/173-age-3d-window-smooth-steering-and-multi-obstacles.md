---
plan_id: PLAN-173
status: archived
feature_name: AGE 3D 交互窗口持续线性转向、多型陨石碰撞与舒适配色升级
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-171]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-008]
---

# PLAN-173：`age-3d-window` 持续线性转向、多型陨石碰撞与舒适配色升级

## 0. 变更摘要

2026-12-10 首版执行合同，`executing` / `1/8`。根据旗舰 3D 游戏 `neon_tunnel_runner` 实窗试玩反馈，协同 [age-examples/PLAN-038](../../../age-examples/docs/plans/038-neon-tunnel-runner-gameplay-and-visual-overhaul.md) 升级 `age-3d-window`：
1. 在 `LightingEnvSession` 新增单次投影+发布的 `step_with_messages`，支持 60 Hz 固定物理步持续推进 Auto 模型状态而不增加每帧渲染开销。
2. 升级 `age-3d-window.rs` 支持按住持续转向（`SteerLeft` / `SteerRight` / `SteerRelease` + 失焦安全释放）、多批次陨石障碍物碰撞检测（涵盖带贴图球形巨岩、晶体楔形碎石及经典方块批次）、更合理的难度节奏与柔和护眼 HUD 配色。

## 1. 目标

1. 为 `LightingEnvSession` 实现 `step_with_messages`，在单帧内连续派发多条消息并统一 `project` / `publish`。
2. 升级 `age-3d-window` 的输入状态机、60 Hz 物理累积器、多障碍物碰撞逻辑与 HUD 展示，保持向后兼容不支持 `SteerRelease` 的旧场景。
3. 更新 `plan171_age_3d_window.rs` 对展示级 `draw_calls`/`instances` 断言，并新增 `plan173_smooth_steering_and_asteroids.rs` 验证平滑加减速线性移动与 AV/AC 一致性。

## 2. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `LightingEnvSession::step_with_messages` 在 AV/AC/A2R 路径下均只需单次投影发布且零破坏既有测试 | T-02/T-04 |
| AC-02 | work | `age-3d-window` 支持按住持续线性转向、失焦释放、多类型陨石碰撞与护眼 HUD，且零新增 `.unwrap()`/`.expect()` | T-03/T-04 |
| AC-03 | work | `plan173_smooth_steering_and_asteroids`、`plan171_age_3d_window`、`plan170_w1_three_backend_parity` 全绿，release 二进制构建通过 | T-04 |
| AC-04 | review | 独立只读 `research` 子代理复审 `PASS` | T-05 |
| AC-05 | merge | `--ff-only` 合入 `auto-ui` `master`，主仓复测与 release 重建通过，归档并清理工作树与分支 | T-06..T-08 |

## 3. 实施步骤

| T | owner_stage | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 | work | 分配 `PLAN-173`，更新索引并创建 `D:\autostack\.wt\ui-173-pair` | AC-01 | [x] |
| T-02 | work | 在 `lighting_env_scene.rs` 新增 `step_with_messages` | AC-01 | [x] |
| T-03 | work | 升级 `src/bin/age-3d-window.rs` 输入、60Hz 物理步、多陨石碰撞与柔和 HUD | AC-02 | [x] |
| T-04 | work | 更新 `plan171` 断言、编写 `plan173_smooth_steering_and_asteroids.rs` 验证测试与 release 构建并干净提交 | AC-03 | [x] |
| T-05 | review | 独立只读 `research` 子代理复审并闭环问题 | AC-04 | [x] |
| T-06 | merge | `--ff-only` 合入 `auto-ui` `master` | AC-05 | [x] |
| T-07 | merge | 主仓复测并重建 `release/age-3d-window.exe` 与 `release/age-scene-player.exe` | AC-05 | [x] |
| T-08 | merge | 归档 `PLAN-173`，更新索引并清理 `ui-173-pair` 工作树与分支 | AC-05 | [x] |

唯一工作树：`D:\autostack\.wt\ui-173-pair\auto-ui`（分支 `plan-ui-173-dev`，已合并并清理）。

## Verification & Landing Summary

- **Landing Commit**: `eddd059b`（`plan-ui-173-dev` `--ff-only` 合入 `auto-ui` `master`）。
- **Independent Review (`288c7aba-bc59-4bef-8c8c-b8fe204f99a1`)**: Verdict `PASS`，Findings `None`（`plan170` 3 passed、`plan171` 2 passed、`plan173` 1 passed、`0` warnings）。
- **Master Re-verification**: 主仓复跑 `cargo test --test plan173_smooth_steering_and_asteroids --test plan171_age_3d_window` 与 `cargo build --release --bin age-3d-window --bin age-scene-player -j 4` 退出码 `0`。
