---
plan_id: PLAN-189
status: completed
feature_name: AGE W3-4 3D Gaussian Splatting（splat3d + GPU Radix Sort + Mesh 深度混合）
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [auto-ui/PLAN-188]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/gaussian-splatting.md]
touched_goals: [GOAL-008]
---

# PLAN-189: AGE W3-4 3D Gaussian Splatting（`splat3d`）

## 目标与范围

1. **Auto-Lang Schema & AV 投影**（`age3d.gaussian-splat.v1`）：
   - `splat3d` 元素与参数校验（`MAX_SPLAT_COUNT = 524_288`，支持 `.splat`/`.ply`/`.spz` 路径及程序化预设 `bonsai`/`garden`/`ring`/`sculpture`、`sort_mode`、`depth_test`、`splat_scale`、`opacity_scale`、`sh_degree`）。
   - `SplatCommand`（`SetSplatParams` / `SetSplatPose`）。
2. **AGP 解析器与 GPU Compute + Radix Sort 管线**：
   - `render3d/splat_loader.rs`：`.splat` / `.ply` (ASCII+Binary) / `.spz` (NGSP) 纯 Rust 解析 + 程序化 3D 高斯云生成。
   - `render3d/splat.{rs,wgsl}`：`cs_project` 视锥剔除与 2D 协方差椭圆投影 + 4 趟 4-bit GPU Radix Sort（`cs_histogram` -> `cs_prefix_sum` -> `cs_scatter`）+ 与 Opaque Mesh 共享深度缓冲的椭圆高光光斑渲染（全阶段 `<= 4` storage buffer）。
3. **测试与规格**：`ace-av` (`plan189_` 2/2 PASS)、`agp` (`plan189_gaussian_splat` 3/3 PASS)、`driver` (`plan189_w3_4` 1/1 PASS) 及规范 [gaussian-splatting.md](../specs/auto-graphics/gaussian-splatting.md)。
4. **独立复审状态**：所有测试与 Track A 联动验收已通过，待独立复审门禁后归档合并。
