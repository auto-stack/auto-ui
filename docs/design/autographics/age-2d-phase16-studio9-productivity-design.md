# AGE 2D Phase 16 设计文档：编辑易用性与生产力飞跃 (`AGE Studio 9.0`)

> **文档状态**: Active (`Phase 16`)
> **对应路线**: `d:\autostack\auto-ui\docs\design\autographics\age-2d-godot-parity-roadmap.md` Phase 16
> **关联计划**: `auto-ui/PLAN-268`, `age-examples/PLAN-139..141`

---

## 1. 背景与目标

截止 Phase 15，AGE 2D 在视口底层图元、LSP/DAP 脚本 IDE、物理、战斗与数值仿真链路已基本齐备；但在**日常高频编辑体验**上与 Godot 4 编辑器仍存在明显代差：
1. `SceneEditor2d` 仅支持单节点选中与单步位置/缩放撤销，缺少多选框选（Marquee）、集体围绕共享质心的移动/旋转/缩放 Gizmo 手柄、角度/缩放吸附与一键对齐/等距分布。
2. 编辑器单次仅持有一份场景树状态，切换子场景会覆盖当前未保存修改，缺少多文档标签页（Multi-Tab）与脏状态（`*`）管理。
3. 撤销/重做栈没有统一的可视化历史记录列表与“点击跳转到任意历史步骤”的能力，资产面板也仅有文本路径列表、缺少内容哈希驱动的缩略图颜色马赛克与尺寸缓存。
4. `TileMapEditor::paint_terrain_brush` 支持 3×3 邻域自动拼接，但鼠标悬停时缺少实时虚影预览，难以在落笔前判断受影响的边缘拼块。
5. 虽具备 `HotReloadWatcher` 基础模块，但尚未接入 `Studio2dSession` 实现 `.at`/`.png`/`.json` 增量热重载（不丢失已打开文档标签与 Undo 历史栈）。

Phase 16 聚焦 **`AGE Studio 9.0`** 生产力底座，以 `D-2D-58` ～ `D-2D-62` 补齐上述 5 大高频编辑闭环。

---

## 2. 核心设计条目 (`D-2D-58` .. `D-2D-62`)

### `D-2D-58`: 多选框选、Transform Gizmo 2.0、吸附与对齐分布
- **位置**: `crates/autographics-auto-driver/src/studio2d/scene_editor.rs`, `workbench.rs`
- **多选与框选 (`marquee_rect`, `multi_selected`)**:
  - `SceneEditor2d::select_multi(paths)`、`toggle_select_by_path(path)`、`select_in_rect(min, max, additive)` 维护多选节点列表并保持主选中 `selected` 同步。
  - `Shift+Click` 支持增量加选/反选；框选操作记录 `marquee_rect` 并在中心视口渲染半透明青色框选矩形与金色多选外框。
- **Transform Gizmo 2.0 (`apply_multi_gizmo_transform`, `set_snap_settings`)**:
  - 支持平移动网格吸附（`snap_grid`）、旋转角度吸附（`gizmo_snap_rot_deg`）、缩放步长吸附（`gizmo_snap_scale`）。
  - 当选中 $\ge 2$ 个节点时，计算 `selection_centroid()` 作为共享轴心，绕共享质心批量旋转/缩放/平移，并压入一条原子级 `BatchTransformEntry` 撤销记录。
  - 视口在共享质心渲染对应模式手柄：平移 X/Y 箭头与中心方形手柄、旋转圆环与角度臂、缩放 X/Y 方头操纵杆。
- **一键对齐与分布 (`AlignMode2d`)**:
  - `Left / Right / Top / Bottom / CenterX / CenterY / DistributeX / DistributeY`，原子写入一条撤销历史记录。

### `D-2D-59`: 多标签 / 多文档场景切换器 (`DocumentTabManager`)
- **位置**: `crates/autographics-auto-driver/src/studio2d/productivity.rs`, `session.rs`, `studio_ui.rs`
- **结构**: `SceneDocumentTab` 完整保存标签 ID、标题、相对路径、`dirty` 标记、`SceneDoc2D` 快照、选中路径与相机 `pan / zoom / snap_grid`。
- **无损切换**: 切换/新建/打开/关闭标签前自动调用 `save_active_from(&scene_editor)` 保留现场，目标标签通过 `restore_active_into(&mut scene_editor)` 恢复，左侧 `SCENES 9.0` 停靠栏实时展示标签与 `*` 脏标识。

### `D-2D-60`: 统一可视化撤销历史栈 (`UndoHistoryLog`) 与内容哈希资产缩略图缓存 (`AssetThumbnailCache`)
- **位置**: `crates/autographics-auto-driver/src/studio2d/productivity.rs`, `session.rs`, `studio_ui.rs`, `workbench.rs`
- **统一历史栈 (`UndoHistoryLog`)**:
  - 跨 `HistoryDomain::{Scene, TileMap, Inspector}` 记录带序号、域前缀与操作描述的历史节点（如 `[Scene] Move/Rot 3 nodes`、`[Scene] Align distribute_x`、`[TileMap] AutoTile (6,4)`）。
  - 支持 `Studio2dAction::HistoryJumpTo { target_cursor }` 与右侧停靠栏 `HISTORY 9.0` 点击直达任意游标位置。
- **资产缩略图缓存 (`AssetThumbnailCache`)**:
  - 基于文件字节长度与 SHA-256 前缀构建内容指纹，二次扫描命中直接返回缓存（`cache_hits` 递增，零重复 PNG 解码）。
  - 对 `.png` 资源解码生成真实 `width × height`、`avg_rgba` 与 `4×4` 降采样色彩马赛克（16 色块），`Assets` 标签页同步渲染卡片元信息与中心视口 `4×4` 马赛克画廊。

### `D-2D-61`: 内置 TileSet AutoTile 3×3 实时笔刷预览 (`AutoTilePreviewCell`)
- **位置**: `crates/autographics-auto-driver/src/studio2d/tilemap_editor.rs`, `workbench.rs`, `session.rs`
- **纯只读邻域求解 (`preview_terrain_brush`)**:
  - 在不修改 `TileMapV2` 地图数据与不产生 Undo 快照的前提下，模拟 `dirty_neighborhood(cx, cy)` 3×3 范围内的 `solve_cell` 位掩码收敛结果，返回中心落笔格与所有将发生拼块形态变化的邻格。
  - 视口层在目标中心格绘制金色落笔框、对所有形态变化邻格渲染青色高亮外框与四角变体指示角标。

### `D-2D-62`: 一键增量热重载 (`HotReloadWatcher` + `SaveScriptFile`)
- **位置**: `crates/autographics-auto-driver/src/studio2d/productivity.rs`, `session.rs`, `studio_ui.rs`
- **增量差量同步 (`hot_reload_changed`)**:
  - 复用 `agp::core::hot_reload::HotReloadWatcher` 在 `open_project()` 时建立全工程 SHA-256 基线；触发 `ReloadChanged`（菜单栏 `HotReload[F5]` 或快捷键 `F5`）时仅扫描并增量刷新发生变更的 `.at` 脚本（更新 IDE 源码与实时 LSP 诊断）、`.png` 纹理（更新图集缓存与缩略图缓存失效重算）及 `.json` 资产摘要。
  - 严格保留已打开的 `DocumentTabManager` 多文档标签与 `UndoHistoryLog` 撤销历史。
  - 同步提供 `Studio2dAction::SaveScriptFile { script_path, content }`，支持将编辑器修改的 `.at` 写盘并立即触发增量热重载验证。
