# AGE 2D Phase 17 设计文档：骨骼蒙皮与商业级动作管线增强 (`AGE Studio 9.5`)

> **文档状态**: Active (`Phase 17`)
> **对应路线**: `d:\autostack\auto-ui\docs\design\autographics\age-2d-godot-parity-roadmap.md` Phase 17
> **关联计划**: `auto-ui/PLAN-269`, `age-examples/PLAN-142..144`

---

## 1. 背景与目标

截止 Phase 16，AGE 2D 已经具备基础 2-bone 蒙皮雏形（`SkinVertex2d` / `SkeletonMeshDeformer2d`）、独立 IK 求解器与声明式招式状态机（`ActionMoveDef`）；但对标 Godot 4 商业 2D 动作研发管线，仍有五大缺口：
1. **多骨骼柔性蒙皮缺失**：现有 `SkinVertex2d` 仅支持 2 根骨骼且缺少多边形自动三角剖分（`Polygon2D`）与胶囊骨骼权重自动分配及笔刷权重刷涂/热力图调试。
2. **IK 约束栈与关节限位断层**：`TwoBoneIk2d` / `FabrikIk2d` 缺少统一的多约束叠加栈（`IkConstraintStack2d`）、权重混合与关节角度夹紧。
3. **帧级战斗判定盒无法在时间轴逐帧编辑**：`CombatBox2d` 与动画帧分离，缺少可在 DopeSheet/时间轴内逐帧开关与插值的 `Hitbox`/`Hurtbox`/`Guardbox` 轨道。
4. **Root Motion 位移与物理碰撞脱节**：招式冲刺缺少与关键帧曲线紧耦合、且尊重瓦片/碰撞体阻挡的 `RootMotionTrack2d`。
5. **残影 / 刀光 / 武器拖尾统一轨道缺失 & 编辑器工作台空白**：缺少由同一时间轴帧驱动的 `ActionVfxCue2d` 与 `AGE Studio 9.5` 骨骼权重/IK/动作帧工作台。

Phase 17 以 **`D-2D-63` ～ `D-2D-67`** 全面补齐上述能力，并在不破坏已有 P7–P16 行为与 `dock_top_h == 80` 布局的前提下接入 `window2d` 与 `AGE Studio 9.5`。

---

## 2. 核心设计条目 (`D-2D-63` .. `D-2D-67`)

### `D-2D-63`: 4-Bone 权重 `Mesh2D` / `Polygon2D` 蒙皮与自动绑骨
- **位置**: `crates/autographics-prototype/src/render2d/skeleton2d.rs`
- **`SkinVertex4d` & `SkinnedMeshAsset2d`**:
  - 每个顶点携带最多 4 组 `(bone_idx, weight)` 归一化影响、UV 与顶点色，兼容已有 2 权重资产输入（`bone_indices: Vec<usize>`, `weights: Vec<f32>` 自动补齐与归一化）。
  - `from_subdivided_quad`（细分网格）与 `from_polygon_auto`（基于 `ear_clip_triangulate` 的 `Polygon2D` 轮廓自动三角化）。
  - `auto_bind_weights(skel, falloff)` 基于顶点到骨骼线段（capsule distance）的最短距离生成平滑 4-bone 权重，`paint_weight(vert_idx, bone_idx, target_weight)` 支持编辑器重刷权重并自动再平衡其余骨骼权重。
  - `weight_heatmap_color(vert_idx, focus_bone)` 输出蓝→青→绿→黄→红热力图着色。

### `D-2D-64`: 通用 `IkConstraintStack2d` 与关节限位 IK
- **位置**: `crates/autographics-prototype/src/render2d/skeleton2d.rs`
- **关节限位求解**:
  - `TwoBoneIk2d::apply_to_skeleton_clamped` 与 `FabrikIk2d::apply_to_chain_clamped` 支持每节骨骼 `min_angle` / `max_angle` 角度夹紧。
- **可序列化叠加栈**:
  - `IkConstraintKind::{TwoBone, Fabrik, Ccd, LookAt}`、`IkConstraint2d { id, kind, target, enabled, weight, respect_limits }` 与 `IkConstraintStack2d { skeleton_id, enabled, strength, constraints }`。
  - 求解时按栈序对目标姿势与当前姿态按 `weight * strength` 混合，返回最大末端残差；支持运行时 `SetIkTarget` 与脚本 `ik_set_target|...` 实时更新。

### `D-2D-65`: 动画时间轴内嵌 Hitbox / Hurtbox / Guardbox 帧数据 (`ActionTimelineClip2d`)
- **位置**: `crates/autographics-prototype/src/gameplay2d/action_timeline.rs`
- **`CombatBoxTrack2d` / `BoxKeyframe2d`**:
  - 按离散帧 `frame` 控开/闭判定框，并在相邻激活关键帧间线性插值 `offset` 与 `size`，携带 `damage`、`knockback`、`hitstop_sec`、`posture_damage`。
  - 同步支持关键帧窗口列表：`iframe_ranges`（无敌帧）、`cancel_ranges`（取消窗）、`parry_ranges`（弹反窗）。
- **`BonePoseTrack2d`**:
  - 按帧关键帧插值骨骼局部旋转角，在 IK 栈求解前设定基础动作姿态。

### `D-2D-66`: 碰撞安全 `RootMotionTrack2d` 驱动
- **位置**: `crates/autographics-prototype/src/gameplay2d/action_timeline.rs`, `crates/autographics-auto-driver/src/window2d/mod.rs`
- **`RootMotionTrack2d`**:
  - `extract_delta(prev_t, cur_t, fps, facing_x, duration_sec, looping)` 精确提取帧间位移（支持面朝左右 `facing_x` 镜像与循环帧跨尾边界安全提取）。
  - `Window2dSession` 消费位移增量时逐轴通过瓷砖/实体碰撞箱阻挡检测，确保角色前冲位移不穿墙、不卡死。

### `D-2D-67`: 残影 / 刀光 / 武器拖尾统一特效轨道 & `AGE Studio 9.5` 工作台
- **统一特效轨道 (`ActionVfxCue2d`)**:
  - `ActionVfxKind::{Afterimage, SlashRibbon, WeaponTrail}` 与帧范围 `[start_frame, end_frame]` 绑定：
    - `Afterimage`：按间隔定时生成褪色残影 `Afterimage2d`；
    - `SlashRibbon`：在激活首帧（可选吸附骨骼尖端）生成 `SlashArc2d` 弧形刀光；
    - `WeaponTrail`：持续采样目标骨骼 `tip` 世界坐标并通过 `Vector2dPipeline` 渲染流畅武器轨迹带。
- **`AGE Studio 9.5` Rig & Action Workbench (`rig_action_editor.rs`)**:
  - `StudioViewMode::RigAction`（`top_row2` 按钮 `Rig9.5`，保持 `dock_top_h == 80.0`）。
  - 中心视口实时叠加渲染 4-bone 蒙皮网格拓扑与焦点骨骼权重热力图、骨骼菱形/关节、IK 目标十字准星、当前 Scrub 帧的 Hitbox(红)/Hurtbox(绿)/Guardbox(青)、Root Motion 金色位移轨迹线及 SlashRibbon/Afterimage 预览。
  - 支持 `.action.json` 剪辑文件保存与 `Game2dAction::PlayActionClip` / `HostScriptCmd::ActionClipPlay` 一键驱动。
