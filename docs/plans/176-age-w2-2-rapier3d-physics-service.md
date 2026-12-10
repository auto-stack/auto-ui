---
plan_id: PLAN-176
status: drafting
feature_name: AGE W2-2 轻量 3D 物理中立服务（rapier3d）AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 0
total_steps: 10
depends_on: [auto-ui/PLAN-175]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/rapier3d-physics-service.md, auto-lang/docs/specs/ace-migration/age-w2-2-physics-av.md]
touched_goals: [GOAL-008]
---

# PLAN-176：AGE W2-2 轻量 3D 物理中立服务（`rapier3d`）AV 扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、引入 `rapier3d` 依赖、修改源码或运行编译。

依据 [AGE 后 M2 3D 架构设计](../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 2 决议，采用协同 Plan 模式由 `auto-ui` 同组统筹 **`auto-lang`（物理节点与碰撞/触发器事件 Schema/AV 端口）** 与 **`auto-ui`（基于 Rust `rapier3d` 的中立 3D 物理世界、角色/载具控制器与宿主同步）**；配套 Three.js r187 `physics_rapier_*` 4 例复刻由 [age-examples/PLAN-041](../../../age-examples/docs/plans/041-age-w2-2-threejs-rapier3d-physics-examples.md) 承接。

## 1. 目标

引入成熟稳定的 Rust **`rapier3d`** 作为 AGE 3D 中立物理服务（禁止从零手写多体刚体求解器），彻底消除 AI 编写 3D 游戏时常见的穿模、斜坡卡顿与复杂碰撞数学痛点：

1. **物理世界与刚体/碰撞体建模（`age3d.physics-rapier3d.v1`）**：在 `view-3d` 中提供 `physicsWorld3d`、`rigidBody3d`（`fixed` / `dynamic` / `kinematic`）与 `collider3d`（`box` / `sphere` / `capsule` / `cylinder` / `convex_hull` / `trimesh`，含 `is_sensor` 触发器），并与 `primitive3d` / `instancedMesh` / `model3d` 变换双向确定性同步。
2. **开箱即用角色与载具控制器**：封装 `rapier3d` 的 `KinematicCharacterController`（`characterController3d`：自动爬坡、台阶偏移、地面检测与防卡墙滑移）与轻量射线悬架载具控制器（`vehicleController3d`：四轮悬架/油门/刹车/转向与车轮姿态输出）。
3. **固定步长确定性与查询/事件闭环**：在 `Life.Tick(dt)`（默认固定 `1/60s` + 子步收敛）下确定性步进，向外派发类型化碰撞起止与 `TriggerEnter`/`TriggerExit` 事件，并提供物理射线与球形/胶囊体扫掠查询（`physics_raycast` / `physics_shapecast`）。
4. **交付边界**：本包交付 `IF-AGE-GFX-AV/W2-2` 中立物理服务与 AV 作者切片并通过独立复审归档，供 `age-examples/PLAN-041` 与 `PLAN-178` 消费；AC / A2R 三端统一留待 Wave 2 收口门 [PLAN-178](178-age-w2-ac-a2r-three-backend-parity.md) 补齐。

**非目标**：不包含软体/布料物理、流体、网络状态同步与 `W2-3` 粒子/骨骼蒙皮；不破坏旧 `render3d/collision.rs` M2 原型与 `neon_tunnel_runner` 现有几何玩法接口。

## 2. 架构方案

Auto `physicsWorld3d` / `rigidBody3d` / `collider3d` / `characterController3d` / `vehicleController3d` 声明 → `auto-lang` 共同 Schema 与唯一 verify → 受检 AV 物理描述符投影（`IF-AGE-GFX-AV/W2-2`） → `auto-ui/crates/autographics-prototype/src/physics3d/` 维护独立 `PhysicsWorldState`（`rapier3d` 管线与 `Handle` 映射表，与图形实例列表同源同步） → 在每个固定 Tick 推演后将刚体/角色/车轮 TRS 写回场景图并向 `on { ... }` 派发强类型物理与触发器消息。

## 3. 技术栈与 Owner 边界

* **`auto-lang`（同组 Schema/AV 端口）**：
  * `crates/core/src/source/{age_package,age_component}.rs`
  * `crates/av/src/age_package/`
* **`auto-ui`（主实施）**：
  * `Cargo.toml` & `crates/autographics-prototype/Cargo.toml`（T-01 显式锁定兼容现有 `glam 0.25` 或桥接转换的 `rapier3d` 版本并更新 `Cargo.lock`，严禁强拉破坏现有 `wgpu`/`iced` 依赖）
  * `crates/autographics-prototype/src/physics3d/{mod,world,character,vehicle,queries}.rs`
  * `crates/autographics-auto-driver/src/{lighting_env_scene.rs,bin/age-scene-player.rs,bin/age-3d-window.rs}`
* **关键兼容约束**：`crates/autographics-prototype` 为独立工作区（锁定 `glam = "0.34"`、`wgpu = "27.0.1"`）；接入 `rapier3d`（基于 `nalgebra`）时通过 `physics3d/math_bridge.rs` 做显式 `[f32; 3]`/`[f32; 4]` 转换，避免改变现有 `glam`/`wgpu`/`iced` 锁定版本。

## 4. 需求分析与现状调查

* **三仓基线（2026-12-10 实查）**：`auto-ui@d50a3ac3`、`auto-lang@d6aa2f1bdf`、`age-examples@2153756`。
* **现状缺口核查**：
  1. `Cargo.toml` 中当前无 `rapier` 依赖；`crates/autographics-prototype/src/render3d/collision.rs` 仅含面向简单场景的轻量 AABB/包围体检测，无法模拟重力、摩擦、反弹、堆叠、斜坡行走或四轮载具物理。
  2. `instancedMesh` 目前只支持由 Auto 数学函数或直接矩阵列表驱动；物理场景（如 `physics_rapier_instancing` 上百个动态下落/碰撞箱体）需要把物理世界步进后的批量 `Mat4` 零拷贝/零重建地同步回 `InstancedGpu` 实例缓冲。

## 5. 详细设计

### 5.1 版本化 Profile `age3d.physics-rapier3d.v1`

* **`physicsWorld3d`**：`gravity: Vec3`（默认 `(0.0, -9.81, 0.0)`）、`fixed_dt: float`（默认 `1/60`，允许 `[1/240, 1/30]`）、`max_substeps: int`（默认 `4`）、`seed: int`。
* **`rigidBody3d` 与 `collider3d`**：
  * 绑定方式：作为可附着到 `primitive3d` / `model3d` / `instancedMesh`（多刚体组）的物理描述，含 `body_type`（`"fixed"|"dynamic"|"kinematic"`）、`mass` / `density`、`restitution`、`friction`、`linear_damping`、`angular_damping`、`ccd_enabled`、`is_sensor: bool`。
  * 动作输入：`ApplyImpulse(body_id, vec3)`、`SetLinearVelocity(body_id, vec3)`、`TeleportBody(body_id, pos, rot)`。
* **`characterController3d` & `vehicleController3d`**：
  * 角色控制器：`radius`、`half_height`、`max_slope_deg`（默认 `45.0`）、`step_height`（默认 `0.35`）、`snap_to_ground`；暴露 `CharacterMove(id, desired_vel, jump)` 与输出状态 `grounded: bool`。
  * 载具控制器：底盘质量/尺寸、4 轮悬架刚度/阻尼/行程、最大转向角与驱动力；暴露 `VehicleDrive(id, throttle, steer, brake)` 并自动更新底盘及 4 轮子节点的 TRS。
* **预算与容错边界**：
  * 单 Surface 刚体上限 `<= 4,096`、碰撞体上限 `<= 8,192`、`trimesh` 单体顶点数上限 `<= 65,536`；固定 `dt` 超限、负尺寸碰撞体、`NaN`/`Inf` 力矩或重力、超数量预算在提交/步进阶段具名拒绝并保留 last-good 物理快照，不发生 Rapier panic。
  * 重开/重置（`.Restart` 或卸载场景）完整重建隔离世界并归零持久化状态，保证多次回放同输入同哈希。

### 5.2 规范增量

| delta_id | add/modify/retire | target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-W22-01 | add（拟议） | `docs/specs/auto-graphics/rapier3d-physics-service.md` | 固化 `age3d.physics-rapier3d.v1` 固定步长确定性、InstancedMesh 批量回写、`Character`/`Vehicle` 合同、预算与防 panic 边界 | 统一 `rapier3d` 中立物理服务行为 | AC-01..06 |
| SD-W22-02 | add（拟议） | `auto-lang/docs/specs/ace-migration/age-w2-2-physics-av.md` | 固化物理节点/触发器/控制命令 Schema 槽位与 `IF-AGE-GFX-AV/W2-2` 投影签名 | 保障物理声明在共同前门严格校验 | AC-01..04 |

## 6. 测试设计

* **`auto-lang` 定向测试**：`cargo test --offline --locked -p ace-av --test conformance plan176_` — 校验物理节点 Schema、负尺寸/非法 `body_type` 拦截、触发器事件绑定与 AV 投影。
* **`auto-ui` 原型测试**（`crates/autographics-prototype/tests/plan176_rapier3d_physics.rs`）：
  * `V-PHYS-FALL`：自由落体球/箱与地面碰撞反弹、堆叠稳定性及 `step(1.0s)` 后与半解析/固定步长参考高度误差 `< 1e-3`。
  * `V-PHYS-INST`：256 个 `dynamic` 刚体同步回写单个 `instancedMesh`（保持 `draw_calls == 1`），无 NaN 且落稳。
  * `V-PHYS-CHAR`：`characterController3d` 上斜坡（`< max_slope_deg` 通过、`> max_slope_deg` 阻挡）、上台阶、`is_sensor` Trigger 进出触发与 `grounded` 状态。
  * `V-PHYS-VEH`：`vehicleController3d` 加速前进、左/右转向弧线与坡道离地-落地稳定，零 NaN 与卡死。
  * `V-PHYS-ADMIT`：超刚体预算、零/负碰撞尺寸、NaN 冲量、离线离线重启 determinism 复测（两次同命令序列 bit-identical 位置输出）。
* **`auto-ui` 驱动测试**（`crates/autographics-auto-driver/tests/plan176_w2_2.rs`）：验证 `age-scene-player --physics` 多 Tick 步进与 `witness` JSON 输出（刚体数量、步数、状态一致），及 `plan100..175` 回归全绿。

## 7. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `rapier3d` 离线版本安全引入（不破坏现有依赖）且 `IF-AGE-GFX-AV/W2-2` 接口冻结 | T-01/T-02 |
| AC-02 | work | `physicsWorld3d`/`rigidBody3d`/`collider3d` 确定性步进、Trigger 与 `instancedMesh` 批量回写（`draw_calls == 1`）通过独立 Oracle | T-02/T-03/T-06 |
| AC-03 | work | `characterController3d`（斜坡/台阶/接地）与 `vehicleController3d`（油门/转向/悬架）通过实测验证 | T-04/T-06 |
| AC-04 | work | 共同 Schema / AV 作者入口、`age-scene-player` 与 `age-3d-window` 物理交互贯通，重复运行同输入完全确定性 | T-05/T-06 |
| AC-05 | work | 负控输入具名拒绝且不 panic，既有 `plan100..175` 零回归、零新增 warning | T-06/T-07 |
| AC-06 | review | 独立只读 `research` 子代理复审 `PASS` | T-08 |
| AC-07 | merge | `--ff-only` 合入双仓 `master`、Spec 落盘、Plan 归档并清理工作树与分支 | T-09/T-10 |

## 8. 实施步骤

| T | owner_stage | 前置 | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|---|
| T-01 | work | `PLAN-175` 落主及用户授权 | 建立 `D:\autostack\.wt\ui-176\{auto-lang,auto-ui}`，锁定 `rapier3d` 依赖与 `age3d.physics-rapier3d.v1` 接口草案 | AC-01 | [ ] |
| T-02 | work | T-01 | 在 `autographics-prototype/src/physics3d/{mod,world,queries}.rs` 实现固定步长 `rapier3d` 世界、刚体/碰撞体、Sensor 事件与物理射线查询 | AC-02 | [ ] |
| T-03 | work | T-02 | 打通物理状态向 `primitive3d`/`instancedMesh` 矩阵缓冲增量同步与快照重置确定性 | AC-02 | [ ] |
| T-04 | work | T-02 | 实现 `characterController3d` 与 `vehicleController3d` 服务与单测 | AC-03 | [ ] |
| T-05 | work | T-03/04 | 扩展 `auto-lang` Schema/AV 端口并接通 `autographics-auto-driver` 会话与播放/窗口入口 | AC-04 | [ ] |
| T-06 | work | T-05 | 运行 `plan176` 全套确定性/角色/载具/反控测试及 `plan100..175` 回归 | AC-02..05 | [ ] |
| T-07 | work | T-06 | 冻结候选提交、完成格式/warning 清理、输出 `IF-AGE-GFX-AV/W2-2` 交接清单与 Spec 草案 | AC-05 | [ ] |
| T-08 | review | T-07 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-06 | [ ] |
| T-09 | merge | T-08 pass | `--ff-only` 合入双仓 `master`、主仓复测并更新锁定构建产物 | AC-07 | [ ] |
| T-10 | merge | T-09 | 沉淀两份 Spec、归档本 Plan、更新索引与路线图并清理工作树/分支 | AC-07 | [ ] |

预定同组工作树：`D:\autostack\.wt\ui-176\{auto-lang,auto-ui}`（分支 `plan-ui-176-dev`，尚未创建）。
