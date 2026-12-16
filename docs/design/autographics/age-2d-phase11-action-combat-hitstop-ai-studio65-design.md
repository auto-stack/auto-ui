# AGE 2D Phase 11 架构设计：高阶动作战斗、打击感与判定框工作台 (`Studio 6.5`)

- **状态**: 已冻结（Phase 11 基准规范）
- **关联路线图**: [age-2d-godot-parity-roadmap.md](./age-2d-godot-parity-roadmap.md)
- **实施计划**: `PLAN-258` (`auto-ui`), `PLAN-124..126` (`age-examples`)

---

## 1. 架构决策冻结 (`D-2D-33` .. `D-2D-37`)

### `D-2D-33`：帧级 `Hitbox / Hurtbox / Guardbox` 与连招输入缓冲状态机
- 定义 `CombatBoxKind::{Hitbox, Hurtbox, Guardbox}` 与 `CombatBox2d`（`offset`, `size`, `start_frame`, `end_frame`, `damage`, `knockback`, `hitstop_sec`, `posture_damage`），通过 `combat_box_world_aabb(origin, box, flip_x)` 与 `aabb_overlap` 做零分配 2D 判定。
- 定义 `ActionMoveDef`（`duration_sec`, `active_window`, `cancel_window`, `iframe_window`, `guard_window`, `parry_window`, `hitboxes`, `next_combos`, `stamina_cost`, `lunge_vel`, `arc_color`）驱动连招图。
- `ActionCombatController` 提供 **150ms 输入缓冲**（`trigger_or_buffer`）：当前招式进入 `cancel_window` 时自动触发缓冲连段并叠加 `combo_count`（刷新 `max_combo_count`）；同时维护 `guard_remaining`、`parry_remaining`、`iframe_remaining` 与每招去重目标集合 `hit_targets`。

### `D-2D-34`：通用 `StatBlock2d` 数值公式、护甲穿透、暴击与异常状态管线
- `StatBlock2d`：`max_hp`, `attack`, `defense`, `crit_rate`, `crit_mult`, `armor_pen`, `poise_max`, `element_res`。
- `StatusEffectKind::{Burn, Freeze, Bleed, Stun, Shield, Haste}` 与 `StatusEffectInstance`（叠加层数 `stacks`、每秒伤害 `dps`、剩余时长 `remaining_sec`）。
- 确定性 `resolve_damage(&DamageRequest) -> DamageResult`：依次结算防御减免 `defense * (1.0 - armor_pen)`、暴击判定、元素抗性，输出 `final_damage`、`is_crit`、`posture_damage` 与可触发的韧性击破。

### `D-2D-35`：打击感内核（Hitstop / TimeScale / 刀光 Ribbon / 冲刺残影）
- `CombatTimeController` 独立于渲染展示计时，支持 `trigger_hitstop(sec)`（冻结实体物理与 AI 推进，保留相机震动与受击闪白衰减）与 `trigger_slowmo(scale, dur)`（弹反/终结技全局慢动作）。
- `SlashArc2d` 通过 `to_polygon_points(segments)` 生成扇形渐变刀光带送入 `Vector2dPipeline`；`Afterimage2d` 生成渐隐半透明残影切片送入 `SpriteFxPipeline`。

### `D-2D-36`：敌人战斗 FSM、韧性硬直与攻击前摇预警 (`Telegraph2d`)
- 定义 `EnemyAiState::{Idle, Patrol, Chase, Windup, Attack, Recover, Staggered}` 与 `TelegraphShape::{Circle, Rect, Cone}`。
- 敌人进入 `Windup` 时向玩家脚下生成透明红/橙扩展预警圈 `Telegraph2d`；当玩家成功弹反（`is_parrying()`）或累计削韧归零时，敌人立即转入 `Staggered` 并放大后续受击伤害与 Hitstop 反馈；当玩家处于 `is_invulnerable()`（i-frame）规避攻击时，累计 `perfect_dodges`。

### `D-2D-37`：AGE Studio 6.5 判定框与骨骼 Socket 工作台
- `age-2d-studio` 升级至 **AGE Studio 6.5**：新增 `AddCombatBox`（红 `Hitbox` / 绿 `Hurtbox` / 青 `Guardbox`）、`SetSpriteSocket`（金色武器挂点十字准星）、`SaveCombatBoxesJson`（导出 `combat_boxes.json` 并回写 `project.json`）及工作台中心视口实时叠加渲染，全面支持 Pure-Auto `.at` 与 `.pck` 一键验证闭环。
