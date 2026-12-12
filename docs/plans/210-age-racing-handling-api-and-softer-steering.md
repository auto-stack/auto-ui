---
id: 210
title: "AGE Racing F1.8: VehicleHandling API, Softer Steering & Rally Module Extraction"
status: pending
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: none
---

# PLAN-210 — 赛车操控 API、低敏感转向调校与 Rally 模块拆出

## 目标
解决高速转向过敏感、容易过度转向翻车的问题：在 `agp::physics3d::vehicle` 引入运行时 `VehicleHandling` 参数化模型与 `arcade_gt()` 调校，在 `LightingEnvSession` 暴露 `set_vehicle_handling` 并支持重开保持，将 `age-3d-window.rs` 中全部 Rally 逻辑拆出至 `age_3d_window/rally.rs`，提供三档转向灵敏度（`Low` / `Medium` 默认 / `High`，`T` 键实时切换与 `--steer-sens` CLI）。

## 检查清单
- [ ] **T1 (`agp/src/physics3d/vehicle.rs`)**：新增 `pub struct VehicleHandling`（含 `LEGACY` 常量精确复现现有数值、`Default` 等于 `LEGACY`、`arcade_gt()` 柔和高速偏航与降轮角缩放）；在 `Vehicle` 持有 `handling`（不改 `VehicleSpec`），新增 `PhysicsWorldState::set_vehicle_handling`（严格校验有限、正数、`cruise < top <= boost <= aero`）与 `vehicle_handling`；`step()` 读取 `handling` 字段；补充 4 项单元测试并保持原有测试全绿。
- [ ] **T2 (`lighting_env_scene/racing.rs` + `physics.rs` / `wave2.rs`)**：新增 `lighting_env_scene/racing.rs` 实现 `LightingEnvSession::set_vehicle_handling` 与 `vehicle_handling` 缓存，在 `reset_physics` / `reset_wave2` 末尾单行重应用；最小化改动 `physics.rs` / `wave2.rs`（避让并发 PLAN-209）。
- [ ] **T3 (`age_3d_window/rally.rs` + `age-3d-window.rs`)**：迁移全部 Rally 结构体、HUD 视图、`rally_prepare_input`、`rally_sync_scene`、`rally_autopilot_keys` 与单元测试至 `rally.rs`；新增 `SteeringProfile`（Low/Medium/High）、`--steer-sens` 与 `T` 键热切换；每次挂载/切关/重开应用 `arcade_gt()`；重调自动驾驶并输出 `rally_min_up_y`、`rally_steer_sens`；补齐预设单元测试。
- [ ] **T4 (Verify)**：
  - `cargo test -p agp physics3d::vehicle` 全绿
  - `cargo test -p autographics-auto-driver --bin age-3d-window` 全绿
  - `cargo test -p autographics-auto-driver --lib lighting_env_scene` 全绿
  - Release 编译 `age-3d-window.exe`，复制至 `arcade_rally_3d.exe`
  - `python tools/verify_f1_rally_playable.py` 通过（3 赛道 1ST，0 重生，`rally_min_up_y > 0.8`）
  - `python tools/verify_wave2_gate.py --controls` 通过（AV/AC/A2R 零像素差）
- [ ] **T5 (Review & Archive)**：独立 `research` 复审、`git mv` 归档、更新索引、合并清理 worktree。
