---
id: 212
title: "AGE Racing F1.10: Car Roster Overlay, Per-Car Handling & Engine Audio Profiles"
status: completed
parent_design: docs/design/autographics/age-racing-world-tour-enhancement.md
sibling_plan: ../age-examples/docs/plans/070-age-racing-high-detail-cars-and-wheels.md
---

# PLAN-212 — 车型清单解析、资源路径覆盖、分车调校与声浪分型

## 目标
支撑 9 款高精度经典跑车（LaFerrari、Aventador SVJ、Veyron、仰望 U9 Extreme、小米 SU7 Ultra 等）的运行时装配：支持 `game.json` 的 `cars[]` 与 `--car <id>` 选择、无需复制 `.at` 源码的三端 `resource_overlay` 替换、分车型物理参数覆盖与极速缩放换挡曲线、对手车型随机分配以及 `V8 / V12 / W16 / EV` 声浪分型。

## 检查清单
- [x] **T1 (`age-3d-window.rs` / `rally.rs` / `frontend.rs`)**：解析 `CarEntry`（stats/ratings/handling/audio）与 `default_car`；支持 `--car <id>` 且切关保持所选车型；在 `mount_session` 读取模块后严格解析并重写 `resources` 模块的 `let <name> = model3d.glb("<path>")` 绑定（未知绑定报错），同步喂入 AV/AC/A2R 三端；切关为各对手分配去重乱序车型。
- [x] **T2 (`agp/src/physics3d/vehicle.rs` + `race.rs`)**：将 `arcade_gear_curve` 泛化为 `arcade_gear_curve_scaled(speed, top_speed)`（`46.0` 下与原版 bit-exact 一致），用于扭矩、HUD 与声浪；合并车型局部 `handling` 覆盖到 `arcade_gt()`（对手速度缩放暂按调整说明 #4 保持中立）。
- [x] **T3 (`age_3d_window/audio.rs` + HUD)**：新增 `set_engine_profile(kind, pitch)` 支持 `v8`、`v12`、`w16`、`ev`（EV 为平滑电机啸叫无齿轮锯齿）；HUD 显示当前车型名；smoke JSON 增加 `rally_car`、`rally_rival_cars` 与 `rally_engine`。
- [x] **T4 (Verify)**：
  - `cargo test -p agp --lib physics3d::vehicle`（`11/11` 通过）与 `--bin age-3d-window`（`47/47` 通过）全绿
  - 协同 `age-examples/PLAN-070`：9 台 Blender 车逐台 `--car <id> --smoke-frames 30` 验证通过（AV `avg_frame_ms = 7.52–11.00 ms < 16.6`，AC `--car laferrari` `3.49 ms`），`verify_f1_rally_playable.py` 通过（`Easy=[53.58s, 81.02s, 127.68s]`，`Normal=[P1/6 53.58s, P2/6 78.67s, P1/4 125.26s]`，与 `master` 一致）
  - *Baseline 说明*：在分叉基线 `a1ac7742` 与 `plan-212` 上分别以 `-- --test-threads=1` 串行对照运行：`public_sprite_frames` 均为 **6 pass / 11 fail**，`textured_model_resources` 均为 **10 pass / 11 fail**（包含 `raw_byte_union_refuses_over_32_mib...` 均通过），双方失败测试名单完全一致（全为既有的 `ace.driver/vm-retired: legacy AutoVM Session::new is retired; use Session::new_age`；默认并发模式下因 `DECODE_ATTEMPTS` 全局原子计数竞争会出现波动）。`plan-212` 未引入任何新增回归。`verify_wave2_gate.py --controls` 14 组三端场景与 4 项 negative control 全绿，`regressions/verify_wave1_gate` 仅停止于既有的 `2d: example.json missing`。
- [x] **T5 (Review & Archive)**：独立复审（`VERDICT: PASS`，零 must-fix）、归档、合并清理。

## 设计调整说明
1. **局部场景资产上限 `MAX_SCENE_ASSETS = 32`**：在 `crates/autographics-auto-driver/src/authoring/assets.rs` 新增 `pub const MAX_SCENE_ASSETS: usize = 32;` 专用于 3D 已挂载场景 / `interaction-camera` / Wave2 / Wave3 去重 GLB 预算，并仅接入 `scene_asset.rs`、`lighting_env_scene.rs`、`lighting_env_scene/effects.rs` 与 `ac_asset.rs` 的 `Scene|Pbr|Clips|Wave2|Wave3` 分支；`MAX_ASSETS = 8`、`AssetProfile::Model`、作者器及 `public_sprite_frames.rs` 契约保持不变，`MAX_RAW_TOTAL = 32 MiB` 与 `MAX_GEOMETRY` 不变。
2. **Blender 5.3 无头建模与共享硬点**：前端高精车型与轮毂资产由本地 Blender 5.3.1（`E:\soft\Blender 5.3\blender.exe`）按 `tools/rally/car_specs.py` 共享参数生成；统一 glTF 硬点（车头 `+Z`、车顶 `+Y`、轮毂 `(±0.88, -0.13, ±1.32)`、轮半径 `0.35`、胎半宽 `0.13`、地面 `y = -0.48`、车身长 `4.10–4.70` / `|x| <= 1.02` / 顶高 `<= 0.82` / 底高 `>= -0.42`），不改动车身/对手碰撞体与 `0.54` 车高偏移。
3. **资源覆盖绑定方案与性能缩放**：每关 `resources.at` 声明 `racer`、`racer_wheel`、`rival_car_k`、`rival_wheel_k`（`k = 1..field_size-1`）、`coast_circuit`、`coast_scenery`（当前最多 22 个独立 GLB）；使用不透明深色玻璃、通用圆形徽标盘、卡钳随轮旋转；`coral_arrow` 保持 `VehicleHandling::arcade_gt()`。
4. **对手速度缩放延后至 PLAN-214（混沌扰动发现）**：实测 Stage 3 赛道呈现强混沌特性——player 物理 1-ulp 差异或对手 `±1.5%`（乃至 `±3%`）速度微扰都会通过弯前/弯中贴身卡位碰撞将完赛时间偏移约 `±6s`，导致 Easy/Normal Stage 3 名次与护栏/飞车状态漂移；故 PLAN-212 中 `CarEntry::rival_performance()` 暂时保持与 `AI_CAR_PERFORMANCE` 完全中立一致（对手车型差异仅作用于视觉、音效与 HUD），将按车型分级配速推迟到 PLAN-214 多随机种子赛道调校时一并解决，同时 `arcade_gear_curve_scaled` 对默认 46.0 m/s 保持 bit-exact 等价。
