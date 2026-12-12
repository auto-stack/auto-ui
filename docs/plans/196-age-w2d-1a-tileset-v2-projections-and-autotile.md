---
plan_id: PLAN-196
status: drafting
feature_name: AGE W2D-1A TileSet v2、正交/等距网格投影、AutoTile 与动态多图层 TileMap
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 0
total_steps: 8
depends_on: [auto-ui/PLAN-193]
paired_with: [age-examples/PLAN-054]
design_doc: docs/design/autographics/age-2d-enhancement-roadmap.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-196: AGE W2D-1A TileSet v2、正交/等距投影、AutoTile 与动态 TileMap

> **状态**：`drafting 0/8`。依据 [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](../design/autographics/age-2d-enhancement-roadmap.md) 立项，为 Wave 2D-1 首包（W2D-1A）引擎与 AV 宿主合同，与 [age-examples/PLAN-054](../../../age-examples/docs/plans/054-age-w2d-1a-tilemap-projections-and-autotile-examples.md) 协同推进。**本轮仅起草计划，未进入代码实施。**

---

## 目标与范围

打破当前 `tilemap.rs` 中 `64×64×2`、`MAX_ATLAS_EDGE = 256`、`16×16` 静态只读图块的局限，在保留原有 M2 `TileMap v1` 兼容链路零破坏的前提下，为 `autographics-prototype` 与 `autographics-auto-driver` 补齐：
1. 统一 `GridProjection`（支持 3/4 斜俯视 `Square`、`IsometricDiamond` 2:1 等距与 `IsometricStaggered`）；
2. 版本化 `TileSetV2`（`.tileset.json`，支持 2048² 图集、动画瓦片、随机权重变体、自定义属性与 Terrain 规则）；
3. 确定性 `AutoTile` 求解器（4-bit Cardinal 16 格、8-bit Minimal Blob 47 格与跨地形 Peering Bits 匹配）；
4. 稀疏动态多图层 `TileMapV2`（16×16 按需 Chunk、N 图层、运行时 `set_tile`/`paint_terrain` 脏块增量 GPU 重建）及 AV 宿主端口绑定。

---

## 实施任务（0/8）

- [ ] **T1 — 统一网格投影服务 `GridProjection`** (`crates/autographics-prototype/src/render2d/projection.rs`)
  - 实现 `Square`、`IsometricDiamond`、`IsometricStaggered` 三种布局的 `cell_to_world`、`world_to_cell`（含像素精确拾取）、`visible_cell_bounds` 与 `sort_key`（正交按 `foot_y`、等距按深度和）。
- [ ] **T2 — `TileSetV2` 资产模型与校验器** (`crates/autographics-prototype/src/render2d/tileset.rs`)
  - 定义 `.tileset.json`（SHA-256 校验、图集上限 `2048×2048`、动画瓦片帧序列、随机变体权重、语义属性字典 `tillable`/`surface`/`elevation`/`y_sort_origin`、Terrain Set 定义）。
- [ ] **T3 — `AutoTile` 求解器** (`crates/autographics-prototype/src/render2d/autotile.rs`)
  - 实现 4-bit（16 格）、8-bit Minimal Blob（47 格）与跨地形 Peering Bits 规则匹配；提供单格变更后的 3×3 邻域脏区重算接口（编辑期与运行期共用）。
- [ ] **T4 — 动态多图层 `TileMapV2` 与脏块 GPU 合批** (`crates/autographics-prototype/src/render2d/tilemap_v2.rs`)
  - 实现稀疏 `16×16` Chunk、多图层（`Ground` / `Overlay` / `YSort` / `Canopy` / `Overhead`）与运行时 `set_tile` / `clear_tile` / `paint_terrain`；仅重建脏 Chunk 对应 `SpriteCmd` 批次，同时完整保留 `tilemap.rs` v1 不受影响。
- [ ] **T5 — `autographics-auto-driver` 宿主接口与 AV 端口绑定** (`crates/autographics-auto-driver/src/tilemap_v2.rs`)
  - 向 `.at` AV 运行时暴露 `set_tile`、`clear_tile`、`paint_terrain`、`world_to_cell`、`cell_to_world` 与 `tile_prop` 查询，并保留非法坐标/越界/坏资产的清晰错误恢复。
- [ ] **T6 — 单元测试与离屏 GPU Oracle 验证**
  - 覆盖：Square 与 Isometric 正逆变换往返精确度、4-bit/47-tile 位掩码真值表、动态改图仅触发脏块 GPU 上传计数验证、以及既有 `tilemap.rs` v1 测试全绿无回退。
- [ ] **T7 — 跨仓联调 `age-examples/PLAN-054`**
  - 驱动 `examples/2d/{tilemap_square_dynamic,tilemap_isometric,autotile_terrain}` 与 `games/windrest-haven` W2D-1A 试点迁移，通过 `verify_w2d_1a.py` 与既有 M2 回归门禁。
- [ ] **T8 — 独立复审、归档、合并与工作树清理**
  - 完成独立复审、记录最终测试结果、归档至 `docs/plans/archive/` 并清理 `.worktree/plan-196`。
