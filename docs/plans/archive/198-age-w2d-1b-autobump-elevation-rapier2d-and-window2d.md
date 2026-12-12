---
plan_id: PLAN-198
status: archived
feature_name: AGE W2D-1B AutoBump 自动碰撞、2.5D 高度跳跃轴、rapier2d 物理与 age-2d-window
author: [Antigravity]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [auto-ui/PLAN-196]
paired_with: [age-examples/PLAN-056]
design_doc: docs/design/autographics/age-2d-enhancement-roadmap.md
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-198: AGE W2D-1B `AutoBump`、2.5D 高度跳跃轴、`rapier2d` 与 `age-2d-window`

> **状态**：`archived 8/8`。依据 [AGE 后 M2 2D 能力增强与《风栖桃源》旗舰路线图](../design/autographics/age-2d-enhancement-roadmap.md) 立项，为 Wave 2D-1 第二包（W2D-1B）引擎与桌面宿主合同，与 [age-examples/PLAN-056](../../../age-examples/docs/plans/archived/056-age-w2d-1b-autobump-jump-physics-and-windrest-upgrade.md) 协同完成并归档合并（`plan198_autobump_physics2d` 4/4、`plan196_tilemap_v2` 4/4、`plan099_map` 3/3、`window2d` 1/1 全部通过）。

---

## 实施任务（8/8）

- [x] **T1 — 引入 `rapier2d = "=0.36.1"` 并开放 `agp::physics2d` / `agp::render2d::autobump`** (`crates/autographics-prototype/Cargo.toml`)
- [x] **T2 — `AutoBump` 自动碰撞标定** (`crates/autographics-prototype/src/render2d/autobump.rs` & `tileset.rs`：`TopDownFootprint`、`FullSilhouette` 凸包+RDP、`merge_solid_cells` 贪心矩形合并、`collider_height`)
- [x] **T3 — 2.5D 高度/跳跃轴** (`crates/autographics-prototype/src/physics2d/elevation.rs`：`ElevationState`、重力/弹跳、`project_shadow_scale`、`can_clear_obstacle`)
- [x] **T4 — `rapier2d` 物理与触发器服务** (`crates/autographics-prototype/src/physics2d/world.rs`：`PhysicsWorld2d`、`move_character_2d` 高度过滤、Sensor 触发器、2D Raycast/Overlap)
- [x] **T5 — 统一 `age-2d-window` 宿主与项目驱动** (`crates/autographics-auto-driver/src/window2d.rs` & `src/bin/age-2d-window.rs`)
- [x] **T6 — `agp` 与 `autographics-auto-driver` 单元测试与离屏 GPU 验证** (`plan198_autobump_physics2d` + `window2d` + M2 `plan099_map` & W2D-1A `plan196_tilemap_v2` 零回退)
- [x] **T7 — 跨仓联调 `age-examples/PLAN-056`** (`verify_w2d_1b.py` + `windrest-haven` 升级全绿)
- [x] **T8 — 独立复审、归档、合并与工作树清理**
