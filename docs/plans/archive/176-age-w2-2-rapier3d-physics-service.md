---
plan_id: PLAN-176
status: archived
feature_name: AGE W2-2 轻量 3D 物理中立服务（rapier3d）AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-11
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-175]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/rapier3d-physics-service.md, auto-lang/docs/specs/ace-migration/age-w2-2-physics-av.md]
touched_goals: [GOAL-008]
---

# PLAN-176：AGE W2-2 轻量 3D 物理中立服务（`rapier3d`）AV 扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、引入 `rapier3d` 依赖、修改源码或运行编译。

依据 [AGE 后 M2 3D 架构设计](../../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 2 决议，采用协同 Plan 模式由 `auto-ui` 同组统筹 **`auto-lang`（物理节点与碰撞/触发器事件 Schema/AV 端口）** 与 **`auto-ui`（基于 Rust `rapier3d` 的中立 3D 物理世界、角色/载具控制器与宿主同步）**；配套 Three.js r187 `physics_rapier_*` 4 例复刻由 [age-examples/PLAN-041](../../../../age-examples/docs/plans/archived/041-age-w2-2-threejs-rapier3d-physics-examples.md) 承接。

## 1. 目标

引入成熟稳定的 Rust **`rapier3d`** 作为 AGE 3D 中立物理服务（禁止从零手写多体刚体求解器），彻底消除 AI 编写 3D 游戏时常见的穿模、斜坡卡顿与复杂碰撞数学痛点：

1. **物理世界与刚体/碰撞体建模（`age3d.physics-rapier3d.v1`）**：在 `view-3d` 中提供 `physicsWorld3d`、`rigidBody3d`（`fixed` / `dynamic` / `kinematic`）与 `collider3d`（`box` / `sphere` / `capsule` / `cylinder` / `convex_hull` / `trimesh`，含 `is_sensor` 触发器），并与 `primitive3d` / `instancedMesh` / `model3d` 变换双向确定性同步。
2. **开箱即用角色与载具控制器**：封装 `rapier3d` 的 `KinematicCharacterController`（`characterController3d`：自动爬坡、台阶偏移、地面检测与防卡墙滑移）与轻量射线悬架载具控制器（`vehicleController3d`：四轮悬架/油门/刹车/转向与车轮姿态输出）。
3. **固定步长确定性与查询/事件闭环**：在 `Life.Tick(dt)`（默认固定 `1/60s` + 子步收敛）下确定性步进，向外派发类型化碰撞起止与 `TriggerEnter`/`TriggerExit` 事件，并提供物理射线与球形/胶囊体扫掠查询（`physics_raycast` / `physics_shapecast`）。
4. **交付边界**：本包交付 `IF-AGE-GFX-AV/W2-2` 中立物理服务与 AV 作者切片并通过独立复审归档，供 `age-examples/PLAN-041` 与 `PLAN-178` 消费；AC / A2R 三端统一留待 Wave 2 收口门 [PLAN-178](../178-age-w2-ac-a2r-three-backend-parity.md) 补齐。

**非目标**：不包含软体/布料物理、流体、网络状态同步与 `W2-3` 粒子/骨骼蒙皮；不破坏旧 `render3d/collision.rs` M2 原型与 `neon_tunnel_runner` 现有几何玩法接口。

## 2. 架构方案

Auto `physicsWorld3d` / `rigidBody3d` / `collider3d` / `characterController3d` / `vehicleController3d` 声明 → `auto-lang` 共同 Schema 与唯一 verify → 受检 AV 物理描述符投影（`IF-AGE-GFX-AV/W2-2`） → `auto-ui/crates/autographics-prototype/src/physics3d/` 维护独立 `PhysicsWorldState`（`rapier3d` 管线与 `Handle` 映射表，与图形实例列表同源同步） → 在每个固定 Tick 推演后将刚体/角色/车轮 TRS 写回场景图并向 `on { ... }` 派发强类型物理与触发器消息。

## 3. 技术栈与 Owner 边界

* **`auto-lang`（同组 Schema/AV 端口）**：
  * `crates/core/src/source/{age_package,age_component}.rs`
  * `crates/av/src/age_package/`
* **`auto-ui`（主实施）**：
  * `crates/autographics-prototype/Cargo.toml` 和消费 AGP 的锁文件。T-01 锁定 `rapier3d`，通过显式数据转换与现有 `glam 0.34` 共存，保持 `wgpu` 和 `iced` 版本。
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
| T-01 | work | `PLAN-175` 落主及用户授权 | 建立专属同组工作树，锁定 `rapier3d` 依赖与 `age3d.physics-rapier3d.v1` 接口草案 | AC-01 | [x] |
| T-02 | work | T-01 | 在 `autographics-prototype/src/physics3d/{mod,world,queries}.rs` 实现固定步长 `rapier3d` 世界、刚体/碰撞体、Sensor 事件与物理射线查询 | AC-02 | [x] |
| T-03 | work | T-02 | 打通物理状态向 `primitive3d`/`instancedMesh` 矩阵缓冲增量同步与快照重置确定性 | AC-02 | [x] |
| T-04 | work | T-02 | 实现 `characterController3d` 与 `vehicleController3d` 服务与单测 | AC-03 | [x] |
| T-05 | work | T-03/04 | 扩展 `auto-lang` Schema/AV 端口并接通 `autographics-auto-driver` 会话与播放/窗口入口 | AC-04 | [x] |
| T-06 | work | T-05 | 运行 `plan176` 全套确定性/角色/载具/反控测试及 `plan100..175` 回归 | AC-02..05 | [x] |
| T-07 | work | T-06 | 冻结候选提交、完成格式/warning 清理、输出 `IF-AGE-GFX-AV/W2-2` 交接清单与 Spec 草案 | AC-05 | [x] |
| T-08 | review | T-07 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-06 | [x] |
| T-09 | merge | T-08 pass | `--ff-only` 合入双仓 `master`、主仓复测并更新锁定构建产物 | AC-07 | [x] |
| T-10 | merge | T-09 | 沉淀两份 Spec、归档本 Plan、更新索引与路线图并清理工作树/分支 | AC-07 | [x] |

## 9. 执行记录

2026-12-11，已确认 PLAN-175 的引擎交付在两仓主线。趁 PLAN-040 等待 Wave 1 回归执行槽，开始 T-01 的依赖准备。实施工作树为 `C:/Users/zhaop/.codex/worktrees/ui-176/{auto-lang,auto-ui}`，同名分支 `codex/ui-176-rapier-physics`。两个基线分别为 `auto-lang@54227d32c188d4f319f10155b71e779eec181459` 和 `auto-ui@66ff8618b2694bf73692e59425fb6cc4bec28d59`。

本机 `rustc 1.98.0`。已获取 `rapier3d 0.36.1`，发布清单要求 Rust 1.86，采用 Apache-2.0。AGP 的候选配置启用 `dim3`、`f32`、`std` 和 `enhanced-determinism`，保持单实例求解。消费 AGP 的锁文件与离线解析待核对。

对 AutoUI 主工作区、AGP、Driver 三处分别通过 `cargo metadata --locked --offline --filter-platform x86_64-pc-windows-msvc`，耗时 1.047 / 0.600 / 0.940 秒。旧的 1074 / 478 / 805 个锁定包版本和包校验和保持一致，新增 24 / 29 / 24 个条目。解析特性包含 `enhanced-determinism`。主工作区的相对依赖通过只读同组检出 `auto-down@6cdc26304a4c5273a33fe8ab7b13cd5729fd8207` 和 `auto-web@60ff12fbaaf1d86a3855f9db62eefcee2edc7c64` 解析。历史 `research/autographics-g2-budget` 的绝对 PLAN-011 路径缺失，保留其冻结清单。

`SD-W22-01` 草案固定单视口世界、固定步长、实例索引、碰撞与触发消息、Ray/ShapeCast 以及数组边界。T-01 完成，待 T-02 实现与运行时验证。正式两仓接口验收仍依照 T-05/T-06。

T-02 已提交 `abb32c3f6b66f86d65116745e38599fd2d2959bd`。初始查询和定位后的查询在只读预览上刷新碰撞索引，保留实际世界首次求解的唤醒和质量更新。定向增量准备耗时 22.078 秒，发现 0.721 秒，四例通过，各例耗时 0.069、0.011、0.016、0.022 秒。

T-03 已提交 `e45a19f0`。五例通过，定向增量准备 4.404 秒，发现 1.762 秒，GPU 用例 2.936 秒。256 个物理实例维持一次绘制、一次网格上传和同一实例数据缓冲容量。错误的实例索引保留上一帧并回滚 Rapier 子步。重置复现初始矩阵，再次运行 85 步逐项复现静止状态。统一回归仍在 T-06 单实例执行。

T-04 已提交 `d4c734ca`。定向七例通过，准备 22.433 秒、发现 1.663 秒。角色用例 0.124 秒，覆盖 0.20 米台阶、30° 可走斜坡、68° 阻挡面、触发器进出、接地、跳跃及发布拒绝后复跑。载具用例 0.141 秒，覆盖油门、相反转向、刹车、悬架压缩、轮姿态、从空中落回地面及重复运行逐项相等。坡道驶离将在端到端层复验。

T-05 双仓提交为 `auto-lang@f00013895a96f99c7a43d126bb12a4991807f607` 与 `auto-ui@06b09fcf6c745dd14875bd461e7f73b9f7d8e10d`。共同前门投影五类物理节点，AV 原驻留会话收到物理事件并与发布同步提交。CLI 命令、重开及检查数据、窗口物理入口和键盘输入共用此会话。

定向验证中，AutoLang 首次准备 330 秒，具名负控先触发了通用消息参数不匹配，补齐对物理消息专用拒绝的验证后增量准备 19.35 秒。发现 1.327 秒，两个用例 0.089、0.073 秒通过。驱动准备 625 秒、发现 10.551 秒，两个用例 2.330、4.828 秒通过，覆盖真实碰撞触发器、冲量、两种查询、拒绝保旧、AV 重置及离屏重复 PNG/检查数据逐字节一致。窗口二进制 45 帧离屏冒烟 2.844 秒，384×256、3 draws、3 instances、3 mesh uploads。原型八例通过，补充真实驶离坡道、四轮离地再着地，新增坡道用例 0.226 秒。

T-06 首轮执行在等候共享测试槽 907.360 秒后启动。AGP 八个正式目标准备 38.356 秒，驱动十五个目标准备 287.778 秒，AutoLang AV 准备 10.470 秒。并集原始结果为 90 通过、7 失败、2 明确忽略、2203 个不在选区的 AV 用例，无测试超时，全程 1393.064 秒。七个失败均为 PLAN-103 旧 AC 样例缺少 `ACE_TEXT_RUNTIME_LIB` 或因此未构建的 AC 夹具。A2R 旧夹具在 3.888 秒内准备成功。旧 AC 定向补救已排队，原始日志保留。

补充使用同一候选 `age-scene-player.exe` 验证了纯 Auto 角色、载具和实例驱动。角色在 186 个固定 Tick 后走到 `(4.3606, 1.6963, 0.00003)` 并产生触发器进出。载具在 138 Tick 后转向至 `x=1.1273`，车速为 `6.17334`，发布四轮状态。256 例单个批次保持 1 draw、256 instances、1 mesh upload，60 Tick 后高度变化逐项匹配独立自由落体参考值，误差小于 `0.001` 米。五个播放用例分别耗时 0.992、0.943、1.105、1.273、3.280 秒，整段 7.808 秒。

T-06 的七项 PLAN-103 AC 缺件用例使用仓库 `runtime-dev` profile 构建 panic-abort 运行库，并显式提供 `ACE_TEXT_RUNTIME_LIB` 与 AC 夹具后复验。运行库和夹具分别准备 1.262、3.084 秒，发现 1.331 秒。七例分别耗时 1.765、0.505、0.199、1.145、0.316、0.257、0.184 秒，全部通过。合计 97 项选区用例均有通过记录，另有 2 项明示忽略。保留原调用 90 通过、7 缺件失败的日志。

T-07 在两仓分别以 `auto-lang@26181b21aa9d26197a028664c8252d7d64dacf4a`、`auto-ui@f514e8b3bdbf3bff113bfec49669ccf223998a06` 为基线。重放原提交的两份 `git range-diff` 全部等价。随后补齐带 GLB 的场景投影和关闭，避免在 AV 中执行资产装载 intrinsic，保留受检作者位姿。修改覆盖有处理器和无处理器的 GLB 物理场景。最终驱动增量准备 67 秒，发现 1.388 秒，两个用例耗时 0.848、3.049 秒。CLI 用同一份实物 GLB 对照静态、带处理器和 Restart 回放，PNG 与检查数据逐字节一致。独立的三物体作者场景 0.858 秒完成，触发进入、离开和落地分别发生在第 28、36、42 Tick，3 draws、3 instances。AutoLang 定向准备 56.81 秒，W2-1 指针状态与 W2-2 两例耗时 0.216、0.072、0.059 秒，涵盖 GLB 位姿随处理器状态变化。新一轮 AGP、驱动及 AV 告警定位均无改动行新增告警。

冻结交接版本为 `auto-lang@ddff1387bcaa6c54528212526ed70d6bc0f1ffc0` 与 `auto-ui@e831b5bafdfe3a35377dcb444c8720358ec503fd`。候选规范为 AutoLang `docs/specs/ace-migration/age-w2-2-physics-av.md`（Git blob `5a55879297a8182627dd2c7c35fb7e8f5892aa86`）与 AutoUI `docs/specs/auto-graphics/rapier3d-physics-service.md`（Git blob `3302efdc5fd4f57cac8c7d9a21409102d01430de`）。Windows 最终合流门冻结为 `cargo t ace-source ace-av`，由 T-09 在独立复审后执行。组选取配置 SHA256 为 `13ca423842d8d3e660dc93a21c093c6f556ea0a0476c74009fe3c429c8b87564`。原型和驱动的必要集成并集见 T-06 记录。

`stage: review`，首轮 T-08 在以上双仓候选上返回 `needs_fix`。复审独立复现 AC-04 跟随相机下一物理步回到旧目标，以及 AC-02/04 每调用批尾派发导致相同固定 Tick 分组时触发器位置不一致。触发器在第 28 Tick 更新后，4×8 子步和 32×1 子步到达第 32 Tick 时，位置分别为 `0.1` 与 `1.0`。两项修复后复跑相关行为和反例，再冻结 T-06/T-07 并回到独立复审。定向控制组 12 项通过，45 帧窗口离屏冒烟通过。

`stage: work`，两项发现由 `auto-ui@50275366c8690e108e54cc8af1facf5bd6506f68` 修复。固定 Tick 后按序派发并应用作者位姿，保留宿主调用的整体发布和回滚。相机保留作者偏移和插值状态。实物播放器复验中，运动学刚体继续位于 `x=3`，相机目标保持 `x=3.5`。4×8 与 32×1 都在第 32 Tick 获得触发器 `x=1`，两组完整物理检查数据、相机检查数据和 PNG 相同，PNG SHA256 `fed61b0cee57268d9eb7c3472c65cde9462d33bfb4f3fa8856da4814132586e7`。三次 CLI 耗时 0.838、0.747、0.790 秒。另验证子步处理器造成负宽度时，两次尝试均回滚 AV 状态、整个物理步进和发布代次。最终增量准备 AGP 24.63 秒、驱动 58.23 秒。AGP 八例通过，最长 2.802 秒。驱动四例通过，耗时 1.123、0.755、3.442、0.843 秒，发现 1.505 秒。未发现修复改动行新增告警。作者角色、载具与 256 实例对照仍通过。保留首次广覆盖证据并刷新这次变更对应的物理求解、作者事件及播放器。Lang 候选和 `SD-W22-02` 保持同一提交和 blob。冻结 `SD-W22-01` 新 blob `e1af2e79e8bf7f5207a953fcd9fd78f8b81d7293`，T-08 待独立复审。

`stage: review`，`plan175_review` 对 `auto-ui@50275366c8690e108e54cc8af1facf5bd6506f68`、`auto-lang@ddff1387bcaa6c54528212526ed70d6bc0f1ffc0` 独立复审 `PASS`。复现用例、回滚反控及两份规范均通过。复审重跑 AGP 8/8、Driver 4/4、AV 2/2。复审文档独立提交 `78871cc2ae1b8c784b3734c316398c865f14834a`。T-09 进入冻结组选取并等待独占测试槽。[正式复审](../../reviews/176-age-w2-2-rapier3d-physics-service.md)

`stage: work`，PLAN-041 消费探针发现 256 例落地需要真实地面碰撞，普通零透明度地面仍占用一次绘制。为保留落地和单 draw 同时验收，补充普通透明混合中零 Alpha 行的 GPU 提交跳过。碰撞绑定、批次索引和受检 AutoLang 接口均沿用原路径。冻结 Lang 合流组选取继续运行。AutoUI 的 GPU、真实播放器及正透明度控制通过后独立复审该增量。

透明地面增量候选 `auto-ui@e2fae0da90d0074d1d47f0f64c375fb828964027`，`SD-W22-01` blob `79124b2d057a79aa50136dbb924b2ad5bee4e870`。AGP 定向准备 78 秒，256 例从地面碰撞、回写到重置用例通过，端到端 6.631 秒。CLI 准备 129 秒，初始、透明地面落稳和正透明度控制耗时 2.232、2.902、3.071 秒，整段 8.540 秒。256 例在 Tick 128 停于 `y=0.125 ± 0.009`。Alpha 0 的地面保持 1 draw / 256 instances，Alpha 0.25 的同地面获得 2 draws / 257 instances，物理检查数据完全一致。旧候选初始帧复现 2 draws / 257 instances，旧候选的 256 Tick 长探针在共享负载下达到 10 秒上限。保留旧探针原始退出记录，本次使用 128 Tick 与接近地面的初始高度保持同一个碰撞及方差 Oracle。

T-09 Lang 独占槽等待 91.900 秒，`cargo t ace-source ace-av --prepare-only --debug-tools` 在 525.790 秒完成。`ace-source` 正常终态 1362 项，1359 通过、3 失败，另有 1 明示忽略，测试体 15.231 秒。三项失败为已在 PLAN-175 记录的 PLAN-116 布尔分支、PLAN-1216 `Option` 绑定与 PLAN-981 `Sweep2D` 注册。第四项历史 Windows 耗时失败这次通过。`ace-av` 全组执行中。

`stage: work`，针对 `e2fae0da90d0074d1d47f0f64c375fb828964027` 补跑旧 `plan165_materials_postfx`。增量准备 38.29 秒，5/5 通过，运行 38.15 秒。覆盖透明混合和深度排序、Bloom、材质贴图与色调映射。渲染增量未产生改动行告警。T-06/T-07 再次冻结，AutoLang 提交和规范 blob 沿用前轮已审版本，待该渲染增量独立复审。

`stage: review`，`plan175_review` 对透明碰撞地面补件返回 `PASS`，绑定 `auto-ui@e2fae0da90d0074d1d47f0f64c375fb828964027`、`auto-lang@ddff1387bcaa6c54528212526ed70d6bc0f1ffc0` 与已列明的两个规范 blob。复审见证确认两个渲染变体的物理检查数据 SHA256 同为 `bff78042435c37cf8e9f545dae5790fc5981ed44b50ba9c2f5ab5782f59e2c9f`，256 个箱体高度为 `[0.12493092,0.124930985]` 米。补件复审文档提交 `22502f4ea8e0dcd9357ee684a76c0b6525683bce`。[正式复审与补件](../../reviews/176-age-w2-2-rapier3d-physics-service.md)

`stage: merge`，原始 `ace-av` 选中 2488 项，于 1800.025 秒组时限取得 2132 项终态，2084 通过、48 失败、356 未完成。双组合流调用耗时 1830.794 秒、退出 1。受影响的 PLAN-163/164/165/170/175/176 共 17 项均在全组运行中通过，精确选区无遗漏。48 个原始失败包括 22 个与 PLAN-1327 留存对照逐项匹配的诊断、20 个缺少 C/Python provider 的诊断，以及 6 个旧用例的执行墙钟或 10 秒预算失败。`ace-source` 三项的诊断也与 PLAN-1327 留存结果一致。六项预算及未出终态的 235 项非 AV conformance 子目标补测已按原归档排队。单独保留整体组失败与局部验证结果。

T-09 补跑同一次归档。235 个缺失的非 AV conformance 用例全部通过，资源等待 183.801 秒，调用 15.433 秒。六个预算用例均在合适的原环境逐个重放通过，实际用例耗时 4.610、51.897、2.926、5.880、163.314、76.819 秒。前三例在直接调用 Python 包装时复现 `runtime-dev` 集合库身份拒绝，恢复从 `cargo t` 正常前门执行后通过。`ace-av` 累计为 2325 通过、42 原有诊断、121 旧 conformance 用例未取得终态。原始全组状态保留失败，受影响回归判定通过。

`landed` / `canonical_verified`。Lang 主线推进到 `144155c5d38f4c8008835ae02b29a7b9ec45b163`，相对已验基线只增加两份 PLAN-1327 文档。按该基线重放三份实施提交，`git range-diff` 全部等价。两仓均快进至 `auto-lang@a33629782160493b438e16ffc086b3bac669415d` 与 `auto-ui@22502f4ea8e0dcd9357ee684a76c0b6525683bce`。两份正式规范 blob 与审定完全一致，主检出的其他未提交路径清单保持。正在重建两个 Windows 发行入口。首轮从 UI 根目录启动的发行编译未读取 Driver 局部配置，已停止该次自有编译并从 Driver 工作区运行正常入口。

T-09 主线 Driver 工作区运行 `cargo build --offline --locked -j 4 --release --bin age-scene-player --bin age-3d-window`，650.812 秒通过。`age-scene-player.exe` SHA256 `B60DA9EDAA05758F37867CC6134C590FC2E9E567E9A6C99101808561EC6AFB7C`，`age-3d-window.exe` SHA256 `CF51E7092147CB436FB66BC6F0354BF4C57AB71F227B31AA169FDDE7F263FACA`。发行播放器在 0.763 秒内使带 GLB 的真实物理场景执行到第 102 Tick，保有触发进入及离开事件和 3 draws。发行窗口离屏冒烟 45 帧，在 0.743 秒内输出 384×256、3 draws 和 SHA256 `fba3a7aa0acfce03cf1ad87e40ee57fd0f7ac606c8e7e734a3eaa247b730f3f8`。本计划的键盘角色和载具状态通过共享宿主及脚本回放验证。

`archived`。已沉淀规范、计划和报告，Guard 清理及最终回读由 T-10 完成。[交付报告](../../reports/176-age-w2-2-rapier3d-physics-service.md)

锁文件和接口草案提交 `e253d81dc1c82e19e30605c315bfd9ce583d78d2`。已起草 Rapier 刚体及碰撞体包装、固定步长、初始查询、触发事件和输入拒绝。T-02 新增四项定向用例，覆盖自由落体与子步预算、查询与触发进出、运动学触发器、无效输入保旧。已通过 Rust 格式检查。第一次 debug 准备在测试执行前被 sccache 的增量模式限制拒绝，准备入口已切换为增量直编并重试。

增量直编准备通过，耗时 91.532 秒，资源等待 101.316 秒，发现 0.789 秒。首次实际运行 2/4 通过。无效输入和运动学触发器分别耗时 0.051 / 0.010 秒。自由落体和动态接触未通过，分别耗时 0.055 / 0.039 秒。Rapier 仅碰撞更新会清空新刚体的修改队列，影响首次求解时的岛激活。初始查询现改用独立预览快照生成碰撞索引，保留求解世界的初始化队列，原用例正在排队复验。

T-10 清理回执。两仓专属检出经 Windows Guard 检验后移除，合入分支各以 Git 已合入检查删除。确认可选的 auto-down、auto-web 依赖检出均无目录或 Git 登记。空工作树父目录与 Guard 准许移除的临时范围均已回读为不存在。临时范围删除 709 个文件、169379141 逻辑字节。[交付报告](../../reports/176-age-w2-2-rapier3d-physics-service.md)
