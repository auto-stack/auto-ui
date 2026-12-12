---
plan_id: PLAN-204
status: archived
feature_name: AGE W2D-3A age-2d-studio 原生 TileSet & TileMap 可视化编辑器
author: [Antigravity]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-202]
paired_with: [age-examples/PLAN-062]
design_doc: docs/design/autographics/age-2d-enhancement-roadmap.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-204: AGE W2D-3A `age-2d-studio` TileSet & TileMap 编辑器

> **状态**：`archived 8/8`。依据 [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](../design/autographics/age-2d-enhancement-roadmap.md) 立项，为 Wave 2D-3 第一包（W2D-3A）原生创作工作台，与 [age-examples/PLAN-062](../../../age-examples/docs/plans/archived/062-age-w2d-3a-studio-authoring-roundtrip-gate.md) 协同完成并归档合并（`studio2d` 2/2、`plan196` 4/4、`plan198` 4/4、`plan202` 5/5、`window2d` 3/3 全部零告警通过，`age-2d-studio.exe` Release 已交付）。

---

## 实施任务（8/8）

- [x] **T1 — `agp::render2d::{tileset, tilemap_v2}` 编辑器导出与校验辅助** (`to_json_pretty`、`save`、图集/瓦片增删改、`clear_tile`、`set_projection`)
- [x] **T2 — `TileSetEditor` 核心状态与 Undo/Redo** (`crates/autographics-auto-driver/src/studio2d/tileset_editor.rs`：网格切片、4-bit/47-tile/Terrain 配置、AutoBump 标定、人工顶点锁定 `bump_locked`、动画/属性编辑与校验)
- [x] **T3 — `TileMapEditor` 核心状态与 AutoTile Terrain 画刷** (`crates/autographics-auto-driver/src/studio2d/tilemap_editor.rs`：多图层、Square/Isometric 切换、Terrain 自动拼接刷涂、Spawn/Prop/Warp 放置与 Undo/Redo)
- [x] **T4 — `Studio2dUi` AutoUI/Iced 桌面界面** (`crates/autographics-auto-driver/src/studio2d/studio_ui.rs`：实现 `IcedSurface` 的 `SurfaceUi`)
- [x] **T5 — `Studio2dSession` 与 `age-2d-studio` 二进制** (`crates/autographics-auto-driver/src/studio2d/{session,mod}.rs` & `src/bin/age-2d-studio.rs`：含保存、离屏视口/Studio UI 截图与直连 `Window2dSession` 一键试玩)
- [x] **T6 — `studio2d` 与 `agp` 单元测试及 GPU 离屏验证** (零告警 + 既有 M2/W2D-1/W2D-2 零回退)
- [x] **T7 — 跨仓联调 `age-examples/PLAN-062`** (`verify_w2d_3a.py` + `age-2d-studio` 到 `age-2d-window` 闭环)
- [x] **T8 — 独立复审、归档、合并与工作树清理**
