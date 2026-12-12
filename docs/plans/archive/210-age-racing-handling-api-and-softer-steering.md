---
id: 210
title: "AGE Racing F1.8: VehicleHandling API, Softer Steering & Rally Module Extraction"
status: done
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: none
---

# PLAN-210 — 赛车操控 API、低敏感转向调校与 Rally 模块拆出

## 目标
解决高速转向过敏感、容易过度转向翻车的问题：在 `agp::physics3d::vehicle` 引入运行时 `VehicleHandling` 参数化模型与 `arcade_gt()` 调校，在 `LightingEnvSession` 暴露 `set_vehicle_handling` 并支持重开保持，将 `age-3d-window.rs` 中全部 Rally 逻辑拆出至 `age_3d_window/rally.rs`，提供三档转向灵敏度（`Low` / `Medium` 默认 / `High`，`T` 键实时切换与 `--steer-sens` CLI）。

## 检查清单
- [x] **T1 (`agp/src/physics3d/vehicle.rs` + `mod.rs`)**：新增 `pub struct VehicleHandling`（含 `LEGACY` 常量精确复现现有数值、`Default` 等于 `LEGACY`、`arcade_gt()` 柔和高速偏航与降轮角缩放）；在 `Vehicle` 持有 `handling`（不改 `VehicleSpec`），新增 `PhysicsWorldState::set_vehicle_handling`（严格校验有限、正数、`cruise < top <= boost <= aero`）与 `vehicle_handling`；`step()` 读取 `handling` 字段；补充 4 项单元测试并保持原有测试全绿。
- [x] **T2 (`lighting_env_scene/racing.rs` + `lighting_env_scene.rs` / `physics.rs` / `wave2.rs`)**：新增 `lighting_env_scene/racing.rs` 实现 `LightingEnvSession::set_vehicle_handling`、`vehicle_handling` 缓存及 `vehicle_up_y`，在 `reset_physics` / `reset_wave2` 末尾单行重应用；最小化改动 `physics.rs` / `wave2.rs`（避让并发 PLAN-209）。
- [x] **T3 (`age_3d_window/rally.rs` + `age-3d-window.rs`)**：迁移全部 Rally 结构体、HUD 视图、`rally_prepare_input`、`rally_sync_scene`、`rally_autopilot_keys` 与单元测试至 `rally.rs`；新增 `SteeringProfile`（Low/Medium/High）、`--steer-sens` 与 `T` 键热切换；每次挂载/切关/重开应用 `arcade_gt()`；重调自动驾驶并输出 `rally_min_up_y`、`rally_steer_sens`；补齐预设单元测试。
- [x] **T4 (Verify)**：
  - `cargo test --manifest-path crates/autographics-prototype/Cargo.toml --lib physics3d::vehicle`：**10/10 通过**（6 既有 + 4 新增；注：不带 `--lib` 的全测目标受主干既有过期测试 `tests/surface_review_r2.rs` 缺 `hud_overlay` 字段影响，不在本计划范围内）
  - `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --lib lighting_env_scene`：**4/4 通过**
  - `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --bin age-3d-window`：**30/30 通过**（0 警告）
  - `cargo test --manifest-path crates/autographics-auto-driver/Cargo.toml --test plan171_age_3d_window`：**2/2 通过**
  - Release 编译 `age-3d-window.exe` 与 `age-scene-player.exe`（0 警告 in touched files），复制 `arcade-rally-3d.exe`
  - `python tools/verify_f1_rally_playable.py` 通过（注：`age-examples` 主干提交 `6991d87` 仅将脚本子进程 wall-clock 超时从 60s 调至 180s，断言不变）：`PASS F1.7 Rally (3 stages + 1ST wins): S1=124.7fps/51.73s(1ST, wall_hits=0, min_up_y=0.993), S2=136.3fps/76.85s(1ST, wall_hits=17, min_up_y=0.760), S3=132.6fps/116.09s(1ST, wall_hits=23, min_up_y=0.886), AC=295.4fps (146.370s)`，全部 0 重生，3 张颁奖台截图已视觉核验。
  - `python tools/verify_threejs_w2_2.py --controls`：**PASS in 8.533s**
  - `python tools/verify_wave2_gate.py --controls`：全部 15 组配对状态（含 `rally-idle`/`boost`/`crest`/`brake`/`lap`/`missed-gate`/`restart` 共 30 组 AV vs AC/A2R 图像对比 `max_channel_diff == 0`）与 4 项负向控制均通过（注：末尾 `regressions/verify_wave1_gate` 因 `age-examples` 主干既有 `examples/2d: example.json missing` 在 `gallery.py validate --all` 失败，非本计划引入）。
  - 合并 `master`（PLAN-209，`48737238`）后复测：`physics3d::vehicle` **10/10**、`lighting_env_scene` **4/4**、`--bin age-3d-window` **34/34**、`plan171_age_3d_window` **2/2**；`verify_f1_rally_playable.py` 通过（`S1=177.3fps/51.73s(1ST, respawns=0)`, `S2=172.6fps/76.85s(1ST, respawns=0)`, `S3=171.1fps/116.09s(1ST, respawns=0)`, `AC=395.5fps (83.545s)`）；`verify_wave2_gate.py --controls` 全部 15 组状态 82 项 JSON 通道对比 `bad=[]` 与 4 项负向控制均通过。
- [x] **T5 (Review & Archive)**：同级 worktree `D:\autostack\auto-ui-plan-210` 独立 `research` 复审通过（`443daaec`）并落实 3 项小修（`07a412b6`）、`git mv` 归档、更新索引、合并清理 worktree。

## 设计调整说明
- **移除双重转向衰减**：初版中 `SteeringProfile`（Medium `speed_atten=0.72, floor=0.28`）与 `VehicleHandling::arcade_gt()`（`steer_gain=1.35`, `high_speed_steer_scale=0.45`, 前轮 `lat_cap_rad` 限幅）叠加导致高速满舵仅达物理限幅约 58%，引起 Stage 2/3 推头撞墙（35–63 次）。经调整：物理层 `arcade_gt().lat_accel = 30.0`（搭配前轮摆角 `1.25×` 限幅）已能保证高速不翻车不旋转过度；宿主层 `Low` 调为 `atten=0.55, floor=0.40, handbrake_floor=0.50`，`Medium` 调为 `atten=0.45, floor=0.50, handbrake_floor=0.55`，`High` 保持历史值。对应更新 `rally_steering_smooths_and_attenuates_with_speed` 检查区间为 `(0.45..0.75) * low_speed_full`。
