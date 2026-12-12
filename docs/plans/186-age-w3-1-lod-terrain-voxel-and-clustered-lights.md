---
plan_id: PLAN-186
status: executing
feature_name: AGE W3-1 大规模场景优化：视锥剔除/LOD/BVH、高度图地形、体素贪心网格与 Clustered 光照
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 7
total_steps: 8
depends_on: [auto-ui/PLAN-178, age-examples/PLAN-043]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/large-scene-perf.md]
touched_goals: [GOAL-008]
---

# PLAN-186：AGE W3-1 大规模场景优化：视锥剔除/LOD/BVH、高度图地形、体素贪心网格与 Clustered 光照

## 0. 变更摘要

2026-12-12 首版执行合同，`executing` / `1/8`。依据 [AGE 后 M2 3D 架构设计](../../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../../design/autographics/age-3d-enhancement-roadmap.md) Wave 3 推进计划，采用协同 Plan 模式由 `auto-ui` 同组统筹 `auto-lang`（`age3d.large-scene-perf.v1` Schema 与 AV 投影）与 `auto-ui`（视锥剔除/3 级 LOD/实例 BVH、fBm 地形与精确射线拾取、体素贪心网格+AO+DDA 拾取、256 光源 Clustered 光照）；配套 Three.js r187 轨道 A 3 例复刻由 [age-examples/PLAN-044](../../../../age-examples/docs/plans/044-age-w3-1-threejs-lod-terrain-and-clustered-examples.md) 承接。

## 1. 目标

1. **`auto-lang` 大规模场景 Schema 与 AV 投影（`age3d.large-scene-perf.v1`）**：
   * 新增 `batchedMesh3d`、`terrain3d`、`voxelChunk3d`、`clusteredLights3d` 四类一等声明元件与严格预算边界（`MAX_BATCHED_LOD_INSTANCES = 32_768`、`MAX_TERRAIN_GRID_SIZE = 256`、`MAX_VOXEL_CHUNK_DIM = 32`、`MAX_CLUSTERED_POINT_LIGHTS = 256`）。
   * 扩展 `ace-av` `ObservedLargeScene` 投影与 `LargeSceneCommand`（`SetVoxel` / `ToggleCulling` / `ToggleLod` / `SetLightCount`）。
2. **`auto-ui` `agp` 中立图形模块（`culling.rs` / `terrain.rs` / `voxel.rs` / `clustered_lights.rs`）**：
   * 视锥 6 平面剔除、3 级距离 LOD 合批与二元 AABB BVH 加速拾取；
   * 确定性 fBm 高度图地形生成与网格 DDA/三角形精确射线求交；
   * 体素块 Greedy Meshing + 3 邻域 Voxel AO + 3D DDA 块面射线拾取；
   * 16×8×8 视空间 Cluster 网格与最多 256 盏点光源 GPU 着色接入 `lighting_env.wgsl`（严格遵守 `downlevel_defaults()` 每阶段 ≤ 4 个 storage buffer 约束；空集时零分支退化，保持 Wave 1/2 像素逐比特一致）。
3. **宿主会话与 `age-scene-player` 接入**：
   * 打通 `age-ace-session`、`LightingEnvSession`（拾取路由 + `large_scene_command` 事务回滚）与 `age-scene-player --large-scene`，重建 `release/age-scene-player.exe` 解锁 `PLAN-044`。

## 2. 架构方案

Auto `batchedMesh3d` / `terrain3d` / `voxelChunk3d` / `clusteredLights3d` 声明 → `auto-lang` 共同 Schema 与 `CAP_AGE3D_LARGE_SCENE_PERF` 校验 → `ace-av` `ObservedLargeScene` → `auto-ui/crates/autographics-prototype/src/render3d/{culling,terrain,voxel,clustered_lights}.rs` + `lighting_env.{rs,wgsl}` → `LightingEnvSession` + `age-scene-player --large-scene` 输出渲染帧与 JSON `witness`。

## 3. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `auto-lang` Schema、预算拒绝与 `ObservedLargeScene` 通过 `plan186_` 一致性测试且 `plan175..178` 零回归 | Step 2 / Step 7 |
| AC-02 | work | `agp` `culling`/`terrain`/`voxel`/`clustered_lights` 通过 `plan186_large_scene` 与 `plan164..177` 零回归 | Step 3 / Step 7 |
| AC-03 | work | `age-scene-player --large-scene` 贯通拾取/变更/负控保旧并通过 `plan186_w3_1` 与 `plan175..177` | Step 4 / Step 7 |
| AC-04 | work | `age-examples` 3 例与 `verify_threejs_w3_1.py --controls` 全绿且 Wave 2 `verify_threejs_w2_1..3.py` 零回归 | Step 6 / Step 7 |
| AC-05 | review | 独立审查与代码规范复核通过，Spec 与交付报告落盘 | Step 8 |

## 4. 实施步骤

| T | 动作 / 交付 | AC | 状态 |
|---|---|---|---|
| T-01 | 建立双仓/三仓工作树，分配 Plan ID 并更新路线图状态 | AC-01..04 | [x] |
| T-02 | 实现 `auto-lang` `CAP_AGE3D_LARGE_SCENE_PERF`、`large_scene.rs` 与 `plan186_` 一致性测试 | AC-01 | [x] |
| T-03 | 实现 `agp` `culling.rs`/`terrain.rs`/`voxel.rs`/`clustered_lights.rs` 与 `lighting_env` 集成测试 | AC-02 | [x] |
| T-04 | 打通 `age-ace-session`、`LightingEnvSession::large_scene`、`age-scene-player --large-scene` 与驱动测试 | AC-03 | [x] |
| T-05 | 编译 `release/age-scene-player.exe` 并交付 `PLAN-044` 3 例与 `verify_threejs_w3_1.py` | AC-04 | [x] |
| T-06 | 运行全量 Wave 2/3 回归并沉淀 Spec `large-scene-perf.md` | AC-01..04 | [x] |
| T-07 | 提交工作树并移交独立复审 | AC-05 | [x] |
