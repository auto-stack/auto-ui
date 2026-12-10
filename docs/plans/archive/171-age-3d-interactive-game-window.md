---
plan_id: PLAN-171
status: archived
feature_name: AGE 3D 交互式桌面游戏窗口 (`age-3d-window`) 与实时游戏循环
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-170]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-008]
---

# PLAN-171：AGE 3D 交互式桌面游戏窗口（`age-3d-window`）

## 0. 变更摘要

2026-12-10 首版执行合同，`executing` / `1/8`。为 `autographics-auto-driver` 新增独立桌面实时交互窗口入口 `age-3d-window`，支持 `--postfx` / `--lighting-env` / `--instancing` 与 `av` / `ac` / `a2r` 三端后端，并将 `LightingEnvSession` / `ProceduralSceneSession` 扩展 `resize` / `reset_elapsed` / `current_frame`；同时内置可完整试玩的 `neon_tunnel_runner` 实窗游戏循环（碰撞检测、护盾抵消、生命/分数/距离/速度递进与透明 Iced HUD 叠加）。配套 `neon_tunnel_runner` 赛道环转向修正、`Recover` 状态恢复与一键启动器由协同计划 [age-examples/PLAN-037](../../../age-examples/docs/plans/037-neon-tunnel-runner-playable-window-polish.md) 承接。

## 1. 目标

1. 扩展 `LightingEnvSession`（`current_frame`、`pixels`、`resize`、`reset_elapsed`）与 `ProceduralSceneSession`（`resize`、`reset_elapsed`），支持窗口缩放与干净重开。
2. 新增 `age-3d-window` 二进制，基于 `winit` + `WindowTarget` + `SurfaceRuntime` + `FullScreenBlit` + `PortalQuadPipeline` + `IcedSurface` 实现真 3D 场景与透明 HUD 合成的桌面游戏窗口，同时提供无头 `--smoke-frames` 烟雾验证通道。
3. 交付 `plan171_age_3d_window` 自动化集成测试，验证 `resize`、`reset_elapsed` 与 `age-3d-window --smoke-frames` 实图合成。

## 2. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `LightingEnvSession` 与 `ProceduralSceneSession` 支持 `resize`/`reset_elapsed`/`current_frame` 且零破坏既有测试 | T-02 |
| AC-02 | work | `age-3d-window` 可在 AV/AC/A2R 下运行 `--postfx`/`--lighting-env`/`--instancing` 实时桌面窗与 `--smoke-frames` 无头模式，零生产 `.unwrap()`/`.expect()` 风险路径 | T-03 |
| AC-03 | work | `cargo test --test plan171_age_3d_window` 与 `plan170_w1_three_backend_parity` 全绿，release 二进制构建成功 | T-04 |
| AC-04 | review | 独立只读 `research` 子代理复审 `PASS` | T-05 |
| AC-05 | merge | `--ff-only` 合入 `auto-ui` `master`，主仓复测并重建 `release/age-3d-window.exe`，归档并清理 `ui-171` 工作树与分支 | T-06..T-08 |

## 3. 实施步骤

| T | owner_stage | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 | work | 分配 `PLAN-171`，更新索引并创建 `D:\autostack\.wt\ui-171`（`plan-ui-171-dev`） | AC-01 | [x] |
| T-02 | work | 扩展 `lighting_env_scene.rs` 与 `procedural_scene.rs`（`resize` / `reset_elapsed` / `current_frame`） | AC-01 | [x] |
| T-03 | work | 在 `Cargo.toml` 注册并实现 `src/bin/age-3d-window.rs`（窗口循环、游戏逻辑、HUD、烟雾模式） | AC-02 | [x] |
| T-04 | work | 编写 `tests/plan171_age_3d_window.rs`，验证测试、`plan170` 回归与 release 编译并干净提交 | AC-03 | [x] |
| T-05 | review | 独立只读 `research` 子代理复审并闭环问题 | AC-04 | [x] |
| T-06 | merge | `--ff-only` 合入 `auto-ui` `master` | AC-05 | [x] |
| T-07 | merge | 主仓复测并重建 `release/age-3d-window.exe` 与 `release/age-scene-player.exe` | AC-05 | [x] |
| T-08 | merge | 归档 `PLAN-171`，更新索引并清理 `ui-171` 工作树与分支 | AC-05 | [x] |

唯一工作树：`D:\autostack\.wt\ui-171-pair\auto-ui`（分支 `plan-ui-171-dev`，已合并并清理）。

## Verification & Landing Summary

- **Landing Commit**: `31c4548a`（`plan-ui-171-dev` `--ff-only` 合入 `auto-ui` `master`）。
- **Independent Review (`f851a6ee-0290-44cf-8363-517af9b4372d`)**: Verdict `PASS`，Findings `None`（`plan171_age_3d_window` 2 passed、`plan170_w1_three_backend_parity` 3 passed、`0` warnings）。
- **Master Re-verification**: 主仓复跑 `cargo test --test plan171_age_3d_window` 与 `cargo build --release --bin age-3d-window --bin age-scene-player` 退出码 `0`；1280x720 AC 默认后端实测帧时间 `0.91ms`（约 `1,099 FPS`）。
