---
plan_id: PLAN-188
status: executing
feature_name: AGE W3-3 导航网格寻路、双骨/CCD IK、关键帧形变与折射材质 + SSAO/DOF PostFX
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 6
total_steps: 7
depends_on: [auto-ui/PLAN-187]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/advanced-sim-and-render.md]
touched_goals: [GOAL-008]
---

# PLAN-188: AGE W3-3 导航寻路、IK 求解、关键帧形变与物理折射 + SSAO/DOF

## 目标与范围

1. **Auto-Lang Schema & AV 投影**（`age3d.advanced-sim-render.v1`）：
   - `navMesh3d`（网格可行走图 + 半径膨胀 + A* 寻路 + 视线拉直）、`navAgent3d`（路点转向步进）。
   - `ikChain3d`（`two_bone` 解析解与 `ccd` 2..16 关节迭代求解，可选跟随寻路智能体或轨道目标）。
   - `keyframeRig3d`（线性/Hermite 关键帧分级骨骼驱动 + 顶点 Morph Target 混合）。
   - `transmissionMaterial3d`（物理折射 `ior`/`transmission`/`thickness`/`roughness`/`dispersion`/`attenuation_color`）。
   - `postfxAdvanced3d`（SSAO 与景深 DOF 开关及参数）。
2. **AGP 仿真与渲染**：`navmesh.rs`、`ik.rs`、`keyframe_anim.rs`、`transmission.{rs,wgsl}` 及 `postfx.{rs,wgsl}`（受控深度采样 + HDR 背景纹理拷贝折射）。
3. **测试与规格**：`ace-av` (`plan188_`)、`agp` (`plan188_advanced_sim_render`)、`driver` (`plan188_w3_3`) 及规范 `advanced-sim-and-render.md`。
