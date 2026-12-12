---
plan_id: PLAN-202
status: archived
feature_name: AGE W2D-2B AStarGrid2D、背包/制作/日程/Warp/Save v2 与 AutoUI 游戏 HUD
author: [Antigravity]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-201]
paired_with: [age-examples/PLAN-060]
design_doc: docs/design/autographics/age-2d-enhancement-roadmap.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-202: AGE W2D-2B `AStarGrid2D`、背包制作、四季日程、Warp/Save v2 与 AutoUI HUD

> **状态**：`archived 8/8`。依据 [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](../design/autographics/age-2d-enhancement-roadmap.md) 立项，为 Wave 2D-2 收官包（W2D-2B）引擎与通用游戏系统合同，与 [age-examples/PLAN-060](../../../age-examples/docs/plans/archived/060-age-w2d-2b-astar-inventory-examples-and-windrest-day-cycle.md) 协同完成并归档合并（`plan202_w2d_2b_gameplay_systems` 5/5、`plan201` 5/5、`plan198` 4/4、`plan196` 4/4、`plan099` 3/3、`window2d` 3/3 全部零告警通过）。

---

## 实施任务（8/8）

- [x] **T1 — `AStarGrid2d` 网格寻路** (`crates/autographics-prototype/src/gameplay2d/astar.rs`：从 `TileMapV2` 碰撞与地形代价层构建，支持四向/八向不切角最短路与代价值)
- [x] **T2 — 物品、容器、制作与加工机系统** (`crates/autographics-prototype/src/gameplay2d/inventory.rs`：`ItemDef`/`ItemRegistry`、`Container` 快捷栏/背包/箱子/出货箱、合并/拆分/交换/整理、`CraftingBook`、`MachineInstance`)
- [x] **T3 — 世界时钟、四季天气、Warp 传送门、NPC 日程与 Save v2** (`crates/autographics-prototype/src/gameplay2d/world_sim.rs`：`WorldClock`、多图 `WarpPortal`、`NpcAgent` 日程与 `AStar` 跟随、`DialogueTree` 分支对话、原子 SHA-256 `SaveV2Doc`)
- [x] **T4 — AutoUI 声明式游戏 HUD / 背包 / 对话面板** (`crates/autographics-prototype/src/gameplay2d/hud_ui.rs`：实现 `IcedSurface` 的 `SurfaceUi`)
- [x] **T5 — 导出 `agp::gameplay2d` 并集成至 `age-2d-window` (`window2d.rs`)**
- [x] **T6 — `agp` 与 `window2d` 单元测试及离屏 `IcedSurface` 验证** (`plan202_w2d_2b_gameplay_systems` + `window2d` + M2/W2D-1/W2D-2A 零回退 + 零告警)
- [x] **T7 — 跨仓联调 `age-examples/PLAN-060`** (`verify_w2d_2b.py` + 《风栖桃源》一天完整循环全绿)
- [x] **T8 — 独立复审、归档、合并与工作树清理**
