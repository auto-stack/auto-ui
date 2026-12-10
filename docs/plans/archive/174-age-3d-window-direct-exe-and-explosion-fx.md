---
plan_id: PLAN-174
status: archived
feature_name: AGE 3D 交互窗口零参数直启 `.exe` 与撞击爆炸动画支持
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-173]
supersedes_spec_components: []
new_spec_components: []
touched_goals: [GOAL-008]
---

# PLAN-174：`age-3d-window` 零参数 `.exe` 直启与撞击爆炸播放支持

## 0. 变更摘要

2026-12-10 完成全部 8 步并归档（`archived` / `8/8`）。响应用户“直接运行 `.exe` 而非 `.ps1`”与“撞击缺少爆炸动画”两项诉求，协同 [age-examples/PLAN-039](../../../age-examples/docs/plans/archived/039-neon-tunnel-runner-explosion-fx-and-direct-exe.md) 升级 `age-3d-window.rs`：
1. 新增无参数自动发现 `game.json`（依次探测 `<exe_dir>` 与 `<cwd>` 下的 `game.json`、`src/main.at`、`main.at`），允许独立游戏二进制双击直接启动。
2. 护盾抵消时派发 `ShieldBurst`，生命归零进入 `GameOver` 时保持 `0.85s` 冻结隧道但继续推演 `PhysicsStep` 播放 3D 爆炸与镜头震动；同步为 `--smoke-frames` 提供 `--smoke-hit` 截帧选项。
3. 新增 `tests/plan174_zero_arg_exe_and_explosion.rs` 验证零参数自发现与中爆帧渲染。

## 1. 目标

1. 支持 `age-3d-window.exe`（及其同构副本如 `neon-tunnel-runner.exe`）零参数直接通过同级 `game.json` 启动游戏。
2. 在护盾弹开与致命撞击后完整驱动 `ShieldBurst` / `Hit` 爆炸动画与相机震动播放，并保持对不识别 `ShieldBurst` 旧场景的向后兼容。
3. 交付 `plan174_zero_arg_exe_and_explosion` 集成测试并通过独立复审、主仓重建及归档清理。

## 2. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `age-3d-window` 支持无位置参数从同级 `game.json` / `src/main.at` 启动并可被 CLI 覆盖，零生产 `.unwrap()`/`.expect()` | T-02/T-03 |
| AC-02 | work | 护盾抵消触发 `ShieldBurst`、`GameOver` 保持 `0.85s` 播放爆炸动画、`--smoke-hit` 可触发爆炸截帧 | T-02/T-03 |
| AC-03 | work | `plan174_zero_arg_exe_and_explosion`、`plan173_smooth_steering_and_asteroids`、`plan171_age_3d_window` 全绿且 release 构建成功 | T-03 |
| AC-04 | review | 独立只读 `research` 子代理复审 `PASS` | T-04 |
| AC-05 | merge | `--ff-only` 合入 `auto-ui` `master`、主仓复测与 release 重建通过，归档并清理工作树与分支 | T-05..T-08 |

## 3. 实施步骤

| T | owner_stage | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 | work | 分配 `PLAN-174`，更新索引并创建 `D:\autostack\.wt\ui-174-pair` | AC-01 | [x] |
| T-02 | work | 升级 `src/bin/age-3d-window.rs`（`GameManifest` 零参数发现、`ShieldBurst`、`gameover_fx_timer`、`--smoke-hit`） | AC-01/AC-02 | [x] |
| T-03 | work | 编写 `tests/plan174_zero_arg_exe_and_explosion.rs`，跑全回归并干净提交 | AC-03 | [x] |
| T-04 | review | 独立只读 `research` 子代理复审并闭环问题 | AC-04 | [x] |
| T-05 | merge | 清理工作树、`--ff-only` 合入 `auto-ui` `master` | AC-05 | [x] |
| T-06 | merge | 主仓复测并重建 `release/age-3d-window.exe`（基于洁净 `auto-lang@2e94fabda8`） | AC-05 | [x] |
| T-07 | merge | 归档 `PLAN-174`，更新索引并删除 `plan-ui-174-dev` 分支 | AC-05 | [x] |
| T-08 | merge | 协助协同计划 `PLAN-039` 部署可双击 `.exe` 并启动游戏验证 | AC-05 | [x] |

唯一工作树：`D:\autostack\.wt\ui-174-pair\auto-ui`（分支 `plan-ui-174-dev`，已清理）。

## 4. Verification & Landing Summary

- **交付提交**：`auto-ui@6f26bff3`（`--ff-only` 合入 `master`）。
- **独立复审**：`82edd2e6-478e-4800-9b82-655949e466f9` -> `Verdict: PASS`，零阻塞问题。
- **测试与 Release 构建**：在独立构建工作树配对（`auto-ui@6f26bff3` + 洁净 `auto-lang@2e94fabda8`）中全部通过并产出 `release/age-3d-window.exe`（46,560,768 bytes）：
  - `plan171_age_3d_window`：2 passed / 0 failed
  - `plan173_smooth_steering_and_asteroids`：1 passed / 0 failed
  - `plan174_zero_arg_exe_and_explosion`：1 passed / 0 failed
  - 注：构建期间 `auto-lang` `master` 收到无关并发合并 `8437af87b4`（`plan-172-av-40-demos`），其 `crates/av/src/age_package/live_session/cache.rs:1036,1326` 存在 `PackageLazyHints::view_data_overrides` 缺失导致的编译报错；本次保持未改动该并发分支，改用洁净 `2e94fabda8` 完成测试复验与 Release 二进制构建。
