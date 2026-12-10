---
plan_id: PLAN-175
status: drafting
feature_name: AGE W2-1 射线拾取、通用相机控制器与 3D 数学/噪声人体工学 AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 0
total_steps: 10
depends_on: [auto-ui/PLAN-170, auto-ui/PLAN-174]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/raycasting-and-camera-controls.md, auto-lang/docs/specs/ace-migration/age-w2-1-interaction-camera-av.md]
touched_goals: [GOAL-008]
---

# PLAN-175：AGE W2-1 射线拾取、通用相机控制器与 3D 数学/噪声人体工学 AV 扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码/资产、运行编译或启动实施。

依据 [AGE 后 M2 3D 架构设计](../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 2 推进决议，延续 **“两份协同 Plan 模式”**：本计划由 `auto-ui` 同组统筹 **`auto-lang`（`math3d.at` 噪声/阻尼/射线数学扩展 + 共同 Schema/AV 端口）** 与 **`auto-ui`（3D Raycasting 命中系统 + `Orbit`/`Follow`/`FirstPerson`/`Fly` 通用相机控制器 + 宿主/实窗接线）**，不在 `auto-lang` 单独另立 Plan；配套 Three.js r187 轨道 A 5 例复刻由 [age-examples/PLAN-040](../../../age-examples/docs/plans/040-age-w2-1-threejs-raycasting-and-camera-examples.md) 承接。

## 1. 目标

在 Wave 1（[PLAN-170](archive/170-age-w1-ac-a2r-three-backend-parity.md) / [PLAN-174](archive/174-age-3d-window-direct-exe-and-explosion-fx.md)）已交付底座之上，消除 AI 编写 3D 交互场景与游戏时手写屏幕反投影射线、万向节/阻尼相机矩阵与伪随机噪声的痛点：

1. **`auto-lang` 3D 数学与噪声人体工学扩展（`stdlib/ace/age/math3d.at`）**：补充 `smoothstep`、`damp`、确定性无符号整数哈希/伪随机 `hash_u32`/`rand01`、2D/3D Value Noise 与 `fbm2`，以及 `Ray3`（原点+方向+点求值）纯 Auto `f32` 实现，保证 AV / AC / A2R 三端逐位/同语义一致。
2. **`view-3d` 通用相机控制器与可拾取声明（`age3d.interaction-camera.v1`）**：
   * 新增 `cameraController3d` 节点（支持 `mode: "orbit" | "follow" | "first_person" | "fly"`，含阻尼、俯仰角钳位、缩放距离上下限、鼠标灵敏度与指针锁定开箱即用默认值）。
   * 为 `primitive3d`、`model3d`、`instancedMesh` 增加 `pickable: bool` 与 `raycast3d` / 类型化命中载荷（`hit: bool`、`node_id`、`instance_id`、`point`、`normal`、`distance`）。
3. **`auto-ui` 中立 Raycasting 与相机控制服务**：实现屏幕坐标 / 指针事件（含 HiDPI / Window Resize）向世界射线的精确反投影、网格/实例精确求交、`Orbit`/`Follow`/`FirstPerson`/`Fly` 控制器状态推进，并接通 `LightingEnvSession`、`age-scene-player` 脚本化指针/相机调试标志与 `age-3d-window` 实时鼠标/滚轮/指针锁定交互。
4. **交付边界**：本包交付 `IF-AGE-GFX-AV/W2-1` 中立实现与 AV 作者运行并通过独立复审归档，供 `age-examples/PLAN-040`、`auto-ui/PLAN-176`（`W2-2`）及 `auto-ui/PLAN-177`（`W2-3`）消费；AC / A2R 三端对齐统一在 Wave 2 收口门（[PLAN-178](178-age-w2-ac-a2r-three-backend-parity.md)）完成。

**非目标**：不包含 `W2-2` `rapier3d` 物理碰撞与刚体仿真、`W2-3` 粒子与骨骼蒙皮，不提前修改 `PLAN-170` 已冻结的 Wave 1 Profile 预算与像素结果。

## 2. 架构方案

普通 Auto `node` / `view-3d` / `cameraController3d` / `math3d` 源码 → `auto-lang` 共同 Schema / CST 原 span / 唯一 verify → 受检 AV 求值与 `IF-AGE-GFX-AV/W2-1` 端口 → `auto-ui` 中立 `render3d/{raycast,camera_controls}.rs`（NDC 反投影、包围盒+三角面/实例求交、阻尼相机积分） → 统一 `wgpu` Surface / `age-scene-player` / `age-3d-window` 输出命中事件与相机视野，并严格保持 M1 / M2 / W1 零回归。

## 3. 技术栈与 Owner 边界

* **`auto-lang`（同组前置与端口）**：
  * `stdlib/ace/age/math3d.at`（新增噪声/阻尼/射线函数）
  * `crates/core/src/source/age_package.rs` & `crates/core/src/source/age_component.rs`（`cameraController3d`、`pickable`、射线与拾取事件 Schema 槽位）
  * `crates/av/src/age_package/`（`IF-AGE-GFX-AV/W2-1` 投影与错误定位）
* **`auto-ui`（主实施）**：
  * `crates/autographics-prototype/src/render3d/{raycast,camera_controls,camera,mod}.rs`
  * `crates/autographics-auto-driver/src/{lighting_env_scene.rs,bin/age-scene-player.rs,bin/age-3d-window.rs}`
  * `crates/age-ace-session/src/`（会话输入路由与指针锁定状态同步）
* **锁定依赖**：沿用现仓 `glam`、`wgpu`、`iced`、`winit` 锁定版本，不新增外部物理或相机插件。

## 4. 需求分析与三仓基线调查

* **三仓基线（2026-12-10 实查）**：`auto-ui@d50a3ac3`、`auto-lang@d6aa2f1bdf`、`age-examples@2153756`。
* **现状缺口核查**：
  1. `auto-lang/stdlib/ace/age/math3d.at`（406 行）目前已具备 `Vec3`/`Quat`/`Mat4`/`clamp`/`lerp`/`deg_to_rad`/`sin`/`cos`/`atan2`/`sqrt`，但缺少帧率无关的指数阻尼 `damp`、平滑阶跃 `smoothstep`、确定性伪随机与 `fbm` 噪声（此前在 `neon_tunnel_runner` 中只能手工编写线性近似）。
  2. `crates/autographics-prototype/src/render3d/camera.rs` 仅含基础 `Camera3d` 与 `Projection`，尚未封装内置 `Orbit`（极角防翻转、滚轮缩放、惯性阻尼）、`Follow`（追尾弹性偏移）、`FirstPerson`（偏航/俯仰 + 指针锁定 `WASD` 移动）与 `Fly`（六自由度视角飞行）。
  3. 3D 视口目前仅响应离散键盘消息或静态挂载，缺少屏幕像素 `(x, y)` → NDC → `wgpu` 相机世界射线求交系统，无法直接拾取 `primitive3d`、`model3d` 或百万/千级 `instancedMesh` 中的单个 `instance_id`。

## 5. 详细设计

### 5.1 `math3d.at` 增量（pure Auto `f32`）

* 标量与插值：`smoothstep(edge0, edge1, x)`、`damp(current, target, lambda, dt)`（指数时间步平滑，dt <= 0 安全返回 `current`）。
* 确定性随机与噪声：`hash_u32(seed, x, y, z)`、`rand01(seed, index)`（返回 `[0.0, 1.0)`）、`value_noise2(x, y, seed)`、`value_noise3(x, y, z, seed)`、`fbm2(x, y, seed, octaves)`（`octaves` 钳位在 `1..=8`）。
* 射线数学：`Ray3 { origin: Vec3, dir: Vec3 }`、`ray3(origin, dir)`、`ray3_at(r, t)`。

### 5.2 版本化 Profile `age3d.interaction-camera.v1`

* **`cameraController3d`**：
  * 属性：`mode`（`"orbit" | "follow" | "first_person" | "fly"`）、`target: Vec3`、`distance: float`、`min_distance` / `max_distance`、`yaw` / `pitch`、`min_pitch` / `max_pitch`（默认 `[-1.48, 1.48]` 弧度防万向节翻转）、`damping: float`、`move_speed: float`、`look_sensitivity: float`、`auto_rotate: bool`、`pointer_lock: bool`。
  * 支持绑定场景目标节点或追踪坐标，每 Tick 推进后回写有效 `Camera3d` 的 `eye` / `target` / `up`。
* **射线拾取与可拾取声明**：
  * `primitive3d` / `model3d` / `instancedMesh` 支持 `pickable: bool`（默认 `false`，避免无效遍历开销；开启时才参与屏幕拾取）。
  * `view-3d` 输入动作：`PointerMove(x, y)`、`PointerDown(x, y, button)`、`PointerUp(x, y, button)`、`Wheel(dx, dy)`、`PointerDelta(dx, dy)`、`KeyState(...)`；命中 `pickable` 对象时派发类型化拾取消息（`hit: bool, node_id, instance_id, point, normal, distance`）。
* **预算与容错边界**：
  * 单次拾取先经相机视锥与世界包围球/AABB 粗筛，再进入三角形 Möller–Trumbore 求交或 `InstancedMesh` 逐实例包围盒+三角面求交；单个 Surface 允许最多 `65,536` 个可拾取实例参与射线查询，单次投射网格三角形上限 `500,000`，越界或 NaN 输入具名拒绝并保留 last-good 相机状态。
  * Window resize 与非 1.0 DPI 缩放时，拾取射线必须依据当前视口物理/逻辑尺寸与投影矩阵同步更新，严禁沿用旧尺寸缓存。

### 5.3 规范增量

| delta_id | add/modify/retire | target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-W21-01 | add（拟议） | `docs/specs/auto-graphics/raycasting-and-camera-controls.md` | 固化 `age3d.interaction-camera.v1` 射线反投影坐标系、InstancedMesh ID 命中语义、4 种相机模式状态机与 Resize/预算边界 | 统一 Wave 2 交互与相机引擎合同 | AC-01..06 |
| SD-W21-02 | add（拟议） | `auto-lang/docs/specs/ace-migration/age-w2-1-interaction-camera-av.md` | 固化 `math3d.at` 噪声/阻尼/Ray3 签名、`cameraController3d`/`pickable` Schema 槽位与 `IF-AGE-GFX-AV/W2-1` | 保障三端共享前门一致 | AC-01..04 |

## 6. 测试设计

* **`auto-lang` 定向测试**：`cargo test --offline --locked -p ace-av --test conformance plan175_` — 校验 `smoothstep`/`damp`/`fbm2`/`Ray3` 数值收敛性（与独立参考一致）及 `cameraController3d`/`pickable` Schema 与原 span 错误拦截。
* **`auto-ui` 原型测试**（`crates/autographics-prototype/tests/plan175_raycasting_camera.rs`）：
  * `V-RAY-PRIM`：正对/斜视立方体与球体，验证像素反投影命中点、法线方向、深度近优先遮挡及空白背景未命中。
  * `V-RAY-INST`：1,000 实例 `InstancedMesh` 精准返回 `instance_id`、点位及局部旋转后逆变换命中；`pickable: false` 严格穿透忽略。
  * `V-RAY-RESIZE`：视口缩放（如 `800x600 -> 1280x720`）后同一相对像素坐标命中对齐。
  * `V-CAM-MODES`：`Orbit`（阻尼/极角钳位/缩放限位/零输入静止）、`Follow`、`FirstPerson`（`WASD` + 鼠标增量）、`Fly` 四模式数值与 GPU 视野变化对比。
* **`auto-ui` 驱动与实窗测试**（`crates/autographics-auto-driver/tests/plan175_w2_1.rs`）：测试 `age-scene-player` 脚本化指针点击/移动与相机模式，以及 `plan163..174` 既有回归全绿。

## 7. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | 三仓基线、Schema 槽位与 `IF-AGE-GFX-AV/W2-1` 接口冻结且无循环依赖 | T-01/T-02 |
| AC-02 | work | `math3d.at` 噪声/阻尼/射线函数与独立数值参考对齐 | T-02/T-06 |
| AC-03 | work | Raycasting 精确命中 `primitive3d` / `model3d` / `instancedMesh`（含 `instance_id`、Resize/DPR、近优先、穿透未标记物体） | T-03/T-06 |
| AC-04 | work | `Orbit` / `Follow` / `FirstPerson` / `Fly` 四种控制器通过零输入、限位、阻尼与 `age-scene-player`/`age-3d-window` 交互验证 | T-04/T-05/T-06 |
| AC-05 | work | 越界输入/NaN 相机参数具名拒并保 last-good，既有 `plan100..174` 零回归且无新增 warning | T-06/T-07 |
| AC-06 | review | 独立只读 `research` 子代理复审 `PASS` | T-08 |
| AC-07 | merge | `--ff-only` 合入 `auto-lang`/`auto-ui` `master`、Spec 落盘、Plan 归档并清理工作树与分支 | T-09/T-10 |

## 8. 实施步骤

| T | owner_stage | 前置 | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|---|
| T-01 | work | 用户授权开工 | 建立同组工作树 `D:\autostack\.wt\ui-175\{auto-lang,auto-ui}`，冻结基线与 `age3d.interaction-camera.v1` 接口草案 | AC-01 | [ ] |
| T-02 | work | T-01 | 扩展 `auto-lang/stdlib/ace/age/math3d.at` 与参考单测 | AC-02 | [ ] |
| T-03 | work | T-01 | 在 `render3d/raycast.rs` 实现精确世界射线反投影与 `primitive3d`/`model3d`/`instancedMesh` 求交 | AC-03 | [ ] |
| T-04 | work | T-01 | 在 `render3d/camera_controls.rs` 实现 `Orbit`/`Follow`/`FirstPerson`/`Fly` 控制器状态机与钳位 | AC-04 | [ ] |
| T-05 | work | T-02/03/04 | 接通 `auto-lang` Schema/AV 投影与 `autographics-auto-driver`（`age-scene-player` / `age-3d-window`） | AC-03/04 | [ ] |
| T-06 | work | T-05 | 运行 `plan175` 全套原型/驱动/AV 测试与 `plan100..174` 回归 | AC-02..05 | [ ] |
| T-07 | work | T-06 | 完成格式/warning 清理、提交候选提交并冻结 `IF-AGE-GFX-AV/W2-1` 交接与 Spec 草案 | AC-05 | [ ] |
| T-08 | review | T-07 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-06 | [ ] |
| T-09 | merge | T-08 pass | `--ff-only` 合入双仓 `master`、主仓复测并重建 `release` 二进制 | AC-07 | [ ] |
| T-10 | merge | T-09 | 沉淀两份 Spec、归档本 Plan、更新索引与路线图并清理工作树/分支 | AC-07 | [ ] |

预定同组工作树：`D:\autostack\.wt\ui-175\{auto-lang,auto-ui}`（分支 `plan-ui-175-dev`，尚未创建）。
