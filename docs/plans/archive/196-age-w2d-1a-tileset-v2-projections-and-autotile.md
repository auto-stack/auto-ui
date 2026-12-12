---
plan_id: PLAN-196
status: archived
feature_name: AGE W2D-1A TileSet v2、正交/等距网格投影、AutoTile 与动态多图层 TileMap
author: [Antigravity]
created_at: 2026-12-12
updated_at: 2026-12-12
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-193]
paired_with: [age-examples/PLAN-054]
design_doc: docs/design/autographics/age-2d-enhancement-roadmap.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-196: AGE W2D-1A TileSet v2、正交/等距投影、AutoTile 与动态 TileMap

> **状态**：`archived 8/8`。依据 [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](../design/autographics/age-2d-enhancement-roadmap.md) 立项，作为 Wave 2D-1 首包（W2D-1A）引擎与 AV 宿主合同，已与 [age-examples/PLAN-054](../../../age-examples/docs/plans/archived/054-age-w2d-1a-tilemap-projections-and-autotile-examples.md) 协同验收通过、归档并合入 `master`。

---

## 目标与范围

打破当前 `tilemap.rs` 中 `64×64×2`、`MAX_ATLAS_EDGE = 256`、`16×16` 静态只读图块的局限，在保留原有 M2 `TileMap v1` 兼容链路零破坏的前提下，为 `autographics-prototype` 与 `autographics-auto-driver` 补齐：
1. 统一 `GridProjection`（支持 3/4 斜俯视 `Square`、`IsometricDiamond` 2:1 等距与 `IsometricStaggered`）；
2. 版本化 `TileSetV2`（`.tileset.json`，支持 2048² 图集、动画瓦片、随机权重变体、自定义属性与 Terrain 规则）；
3. 确定性 `AutoTile` 求解器（4-bit Cardinal 16 格、8-bit Minimal Blob 47 格与跨地形 Peering Bits 匹配）；
4. 稀疏动态多图层 `TileMapV2`（16×16 按需 Chunk、N 图层、运行时 `set_tile`/`paint_terrain` 脏块增量 GPU 重建）及 AV 宿主端口绑定。

---

## 实施任务（8/8）

- [x] **T1 — 统一网格投影服务 `GridProjection`** (`crates/autographics-prototype/src/render2d/projection.rs`：Square / IsometricDiamond / IsometricStaggered)
- [x] **T2 — `TileSetV2` 资产模型与校验器** (`crates/autographics-prototype/src/render2d/tileset.rs`：`age.tileset/2`、2048² 图集、动画瓦片、随机变体、自定义属性、Terrain Set)
- [x] **T3 — `AutoTile` 求解器** (`crates/autographics-prototype/src/render2d/autotile.rs`：Cardinal4 / Blob47 / TerrainPeering + 3×3 邻域重算)
- [x] **T4 — 动态多图层 `TileMapV2` 与脏块 GPU 合批** (`crates/autographics-prototype/src/render2d/tilemap_v2.rs`：稀疏 16×16 Chunk、5 Pass、动画分桶与脏块增量重建)
- [x] **T5 — `autographics-auto-driver` 宿主接口与玩家工具** (`src/tilemap_v2.rs` + `src/bin/age-tilemap2d-player.rs`)
- [x] **T6 — 单元测试与离屏 GPU Oracle 验证** (`plan196_tilemap_v2` 4/4 passed、`plan099_map` 3/3 passed、`tilemap_v2 --lib` 1/1 passed)
- [x] **T7 — 跨仓联调 `age-examples/PLAN-054`** (`python examples/2d/verify_w2d_1a.py` 全绿 + `windrest-haven` 11/11 passed)
- [x] **T8 — 独立复审、归档、合并与工作树清理**
