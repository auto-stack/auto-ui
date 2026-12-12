---
plan_id: PLAN-187
status: executing
feature_name: AGE W3-2 GPU Compute 粒子与受控自定义 WGSL 材质
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 6
total_steps: 7
depends_on: [auto-ui/PLAN-186]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/compute-particles-and-custom-wgsl.md]
touched_goals: [GOAL-008]
---

# PLAN-187: AGE W3-2 GPU Compute 粒子与受控自定义 WGSL 材质

## 目标与范围

1. **Auto-Lang Schema & AV 投影**（`age3d.compute-custom-wgsl.v1`）：
   - `computeParticles3d`（预算上限 `1_048_576`，支持 `points` / `soft_quads` 两种模式及 `soft_depth_range`、`curl_strength`、`particle_size`、`blending`、`seed`）。
   - `customMaterial3d`（受控模板 + `preset: "custom" | "toon" | "water" | "hologram"` + `wgsl_fragment <= 16_384` 字节 + `u0..u3` 4 组 `vec4<f32>` uniform + **编译保旧回退**）。
2. **AGP GPU 渲染与会话接入**：
   - `render3d/compute_particles.{rs,wgsl}`：`cs_init` / `cs_step` 双入口 Compute Pass（1 storage buffer）+ Vertex Read Storage + Fragment `texture_depth_2d` 软粒子深度淡出（从 opaque 深度纹理拷贝 `COPY_SRC -> COPY_DST`），严格遵守 `downlevel_defaults()` `<= 4` storage/stage 约束。
   - `render3d/custom_material.{rs,wgsl}`：`wgpu::ErrorFilter::Validation` 作用域验证，错误时保留上一个可用管线（或安全回退预设）并输出结构化诊断计数，绝不崩溃或黑屏。
   - `age-ace-session`、`autographics-auto-driver`（`--compute-shader`、`--compute-shader-command`、`--compute-shader-json`、`profile=age3d.compute-custom-wgsl.v1`）。
3. **测试与规格沉淀**：
   - `ace-av` conformance (`plan187_`)、`agp` GPU 集成测试 (`plan187_`)、`driver` 端到端测试 (`plan187_`)、W1/W2/W3-1 全回归，以及规范文档 `docs/specs/auto-graphics/compute-particles-and-custom-wgsl.md`。
