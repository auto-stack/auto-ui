---
plan_id: PLAN-190
status: completed
feature_name: AGE Wave 3 Closing Gate（W3-1..W3-4 AV/AC/A2R 三端对齐 + 旗舰收敛）
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 6
total_steps: 6
depends_on: [auto-ui/PLAN-186, auto-ui/PLAN-187, auto-ui/PLAN-188, auto-ui/PLAN-189]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/wave3-closing-gate-and-flagships.md]
touched_goals: [GOAL-008]
---

# PLAN-190: AGE Wave 3 Closing Gate（三端对齐 + 旗舰切片）

## 目标与范围

1. **三端能力包与 Session 合同** (`age-ace-session` / `ac_asset` / `a2r_asset`)：
   - 定义 `WAVE3_CAPABILITIES` 与 `AgeSession::open_wave3_modules`，扩展 `AssetProfile::Wave3` 支持 W3-1..W3-4 全能力包，保留 AC/A2R 预编译收据校验与篡改拦截。
2. **Wave 3 统一场景宿主与播放器** (`lighting_env_scene/wave3.rs` / `bin/age-scene-player.rs`)：
   - 开放 `--wave3`（及 `--large-scene`/`--compute-shader`/`--advanced-sim`/`--gaussian-splat`）的 `--ac-modules` / `--ac-load` / `--a2r-modules` / `--a2r-load` 三端执行路径与统一 `--wave3-json` 见证。
   - `Wave3State` 组合 W3-1..W3-4 四个子系统并保持所有 `--*-command` 均可在三端零像素偏差运行。
3. **三端对齐集成测试**：`tests/plan190_w3_three_backend_parity.rs` (`2 passed; 0 failed`)、`plan186_w3_1`..`plan189_w3_4` 全部通过；规范见 [wave3-closing-gate-and-flagships.md](../specs/auto-graphics/wave3-closing-gate-and-flagships.md)。
4. **独立复审状态**：所有 Wave 2/3 测试与三端总门禁均已通过，待独立复审门禁后归档合并。
