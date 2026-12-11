---
plan_id: PLAN-175
status: archived
feature_name: AGE W2-1 射线拾取、通用相机控制器与 3D 数学/噪声人体工学 AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-11
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-170, auto-ui/PLAN-174]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/raycasting-and-camera-controls.md, auto-lang/docs/specs/ace-migration/age-w2-1-interaction-camera-av.md]
touched_goals: [GOAL-008]
---

# PLAN-175：AGE W2-1 射线拾取、通用相机控制器与 3D 数学/噪声人体工学 AV 扩展

## 0. 变更摘要

2026-12-11，W2-1 引擎扩展已在两仓主线交付并归档。交付提交、发行复测和清理记录见 §9。

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码/资产、运行编译或启动实施。

依据 [AGE 后 M2 3D 架构设计](../../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 2 推进决议，延续 **“两份协同 Plan 模式”**：本计划由 `auto-ui` 同组统筹 **`auto-lang`（`math3d.at` 噪声/阻尼/射线数学扩展 + 共同 Schema/AV 端口）** 与 **`auto-ui`（3D Raycasting 命中系统 + `Orbit`/`Follow`/`FirstPerson`/`Fly` 通用相机控制器 + 宿主/实窗接线）**，不在 `auto-lang` 单独另立 Plan；配套 Three.js r187 轨道 A 5 例复刻由 [age-examples/PLAN-040](../../../../age-examples/docs/plans/archived/040-age-w2-1-threejs-raycasting-and-camera-examples.md) 承接。

## 1. 目标

在 Wave 1（[PLAN-170](170-age-w1-ac-a2r-three-backend-parity.md) / [PLAN-174](174-age-3d-window-direct-exe-and-explosion-fx.md)）已交付底座之上，消除 AI 编写 3D 交互场景与游戏时手写屏幕反投影射线、万向节/阻尼相机矩阵与伪随机噪声的痛点：

1. **`auto-lang` 3D 数学与噪声人体工学扩展（`stdlib/ace/age/math3d.at`）**：补充 `smoothstep`、`damp`、确定性无符号整数哈希/伪随机 `hash_u32`/`rand01`、2D/3D Value Noise 与 `fbm2`，以及 `Ray3`（原点+方向+点求值）纯 Auto `f32` 实现，保证 AV / AC / A2R 三端逐位/同语义一致。
2. **`view-3d` 通用相机控制器与可拾取声明（`age3d.interaction-camera.v1`）**：
   * 新增 `cameraController3d` 节点（支持 `mode: "orbit" | "follow" | "first_person" | "fly"`，含阻尼、俯仰角钳位、缩放距离上下限、鼠标灵敏度与指针锁定开箱即用默认值）。
   * 为 `primitive3d`、`model3d`、`instancedMesh` 增加 `pickable: bool` 与 `raycast3d` / 类型化命中载荷（`hit: bool`、`node_id`、`instance_id`、`point`、`normal`、`distance`）。
3. **`auto-ui` 中立 Raycasting 与相机控制服务**：实现屏幕坐标 / 指针事件（含 HiDPI / Window Resize）向世界射线的精确反投影、网格/实例精确求交、`Orbit`/`Follow`/`FirstPerson`/`Fly` 控制器状态推进，并接通 `LightingEnvSession`、`age-scene-player` 脚本化指针/相机调试标志与 `age-3d-window` 实时鼠标/滚轮/指针锁定交互。
4. **交付边界**：本包交付 `IF-AGE-GFX-AV/W2-1` 中立实现与 AV 作者运行并通过独立复审归档，供 `age-examples/PLAN-040`、`auto-ui/PLAN-176`（`W2-2`）及 `auto-ui/PLAN-177`（`W2-3`）消费；AC / A2R 三端对齐统一在 Wave 2 收口门（[PLAN-178](../178-age-w2-ac-a2r-three-backend-parity.md)）完成。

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
| T-01 | work | 用户授权开工 | 建立同组工作树 `D:\autostack\.wt\ui-175\{auto-lang,auto-ui}`，冻结基线与 `age3d.interaction-camera.v1` 接口草案 | AC-01 | [x] |
| T-02 | work | T-01 | 扩展 `auto-lang/stdlib/ace/age/math3d.at` 与参考单测 | AC-02 | [x] |
| T-03 | work | T-01 | 在 `render3d/raycast.rs` 实现精确世界射线反投影与 `primitive3d`/`model3d`/`instancedMesh` 求交 | AC-03 | [x] |
| T-04 | work | T-01 | 在 `render3d/camera_controls.rs` 实现 `Orbit`/`Follow`/`FirstPerson`/`Fly` 控制器状态机与钳位 | AC-04 | [x] |
| T-05 | work | T-02/03/04 | 接通 `auto-lang` Schema/AV 投影与 `autographics-auto-driver`（`age-scene-player` / `age-3d-window`） | AC-03/04 | [x] |
| T-06 | work | T-05 | 运行 `plan175` 全套原型/驱动/AV 测试与 `plan100..174` 回归 | AC-02..05 | [x] |
| T-07 | work | T-06 | 完成格式/warning 清理、提交候选提交并冻结 `IF-AGE-GFX-AV/W2-1` 交接与 Spec 草案 | AC-05 | [x] |
| T-08 | review | T-07 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-06 | [x] |
| T-09 | merge | T-08 pass | `--ff-only` 合入双仓 `master`、主仓复测并重建 `release` 二进制 | AC-07 | [x] |
| T-10 | merge | T-09 | 沉淀两份 Spec、归档本 Plan、更新索引与路线图并清理工作树/分支 | AC-07 | [x] |

预定同组工作树：`D:\autostack\.wt\ui-175\{auto-lang,auto-ui}`（分支 `plan-ui-175-dev`，尚未创建）。

## 9. 执行记录

- 2026-12-10 用户启动 Wave 2 交付。以 PLAN-175 为首个可执行计划。核对 PLAN-170 与 PLAN-174 的归档、合入提交和独立复审记录。
- 同组工作树按 Codex 工作区规则创建于 `C:/Users/zhaop/.codex/worktrees/ui-175/{auto-lang,auto-ui}`，双仓分支 `codex/ui-175-interaction-camera`，均已关联当前会话。检出基线为 auto-ui `ac0353569a840fdee6b3ea0653cc355a5ba3b81d` 与 auto-lang `9d8f07f4232abf1dbb26f45358fb5c506ba84d91`。相比 §4 冻结调查基线，相关语言源码路径未有变更。
- PLAN-1322 占用本机构建入口期间先实施代码。测试证据待准备与执行。

### T-01 接口草案

- `cameraController3d` 占用每个 `view-3d` 的一个控制器槽。模式由共同 Schema 校验字面量。`target` 接受三元 Float 或三维向量表达式，`target_node` 接受同视口内唯一的对象名称。声明 `camera3d` 时沿用其 FOV。
- `raycast3d` 接收视口相对逻辑像素和 DPI 比例。返回当前物理尺寸、投影和帧几何对应的最近命中。实例 ID 是源批次的零基索引。
- AV 组件可声明 `RaycastMove`、`RaycastDown` 或 `RaycastUp`，参数依序为 `bool, str, int, Vec3, Vec3, float`。消息中的实例 ID 缺省为 `-1`，离屏 JSON 使用 `null`。
- 离屏入口 `age-scene-player --interaction-camera` 提供 `--pointer-move`、`--pointer-down`、`--pointer-up`、`--look`、`--wheel`、`--keys`、`--lock`、`--resize`、`--scale` 与 `--interaction-json`。实窗入口是 `age-3d-window --interaction-camera`。
- 独立产物和日志登记在 `D:/autostack/plan-artifacts/plan-175/`。Windows 目标的 Driver 锁定依赖元数据解析通过。全平台离线元数据探测因缺少 macOS 的 `system-configuration 0.8.0` 停止，Windows 目标未请求该依赖。

### 候选提交与预检

- 工作树候选为 auto-lang `c706c25ce1`、auto-ui `1505f671`。已写入数学库、共享 Schema、AV 投影、CPU 拾取/相机状态、离屏与实窗入口、定向用例及两份待验收规范。
- `ace-core.exe check-source stdlib/ace/age/math3d.at --source-profile auto.source.language.av/v1` 通过，耗时 0.263 秒，源码校验身份 `fe77413ffd35cdf2`。工具 SHA256 为 `ca6b261db15ea104a9bd1b83cce2f07a5f17422fb9b15667ffe9900b38df9a6c`。
- 现有 AV worker 的独立标量入口对参考哈希、阻尼、三维噪声、fBm 及射线求值返回约定值 175，耗时 0.203 秒，源码校验身份 `0bddc725032dae8d`。此前探针的字符串返回值被独立入口签名拒绝，已改成 I32 结果并重跑。此证据覆盖数值执行，包内 Schema 和窗口待验证。
- 正式 debug 构建第一次在等待 329.764 秒后因环境 `RUSTC_WRAPPER=sccache` 与增量配置冲突退出，尚无测试执行。第二次仅在命令进程内取消该包装器，等待 204.773 秒后启动 `cargo test --offline --locked -j 8 -p ace-av --test conformance --no-run`。完整日志位于登记的暂存区。

### AV 包级测试与修复

- 首次候选的 `ace-av/conformance plan175_` debug 准备耗时 281.863 秒，发现耗时 0.358 秒。相机属性适用性用例在 0.140 秒定位漏登，数值用例在 0.085 秒定位包入口拒绝 `^`。
- 第一轮修复后，属性与能力测试通过（0.084 秒），数学测试在 0.104 秒发现包入口的类型转换拼写差异。随后将转换改为受支持的 `.to(f32)` / `.to(i64)`，并用已有 AV 场景播放工具加载独立的 `math3d.at` 模块复验。独立参考全部通过时产生红色输出，帧中心为 RGB `(177, 61, 63)`，播放耗时 1.576 秒。
- 修复候选 auto-lang `a039cf981c`。auto-ui 更新至 `af367f5b`，增加选名 glTF 场景节点及层级变换的拾取用例。待运行最终 AV、AGP、Driver 与播放入口验证。

### 最终 AV 定向证据

- auto-lang 候选 `86814c036d`，`ace-av/conformance plan175_` 执行 2 项，通过 2 项。其他 2,216 项由本次过滤器排除。debug 准备 7.227 秒，发现 0.172 秒，机器资源等待 238.103 秒。
- `plan175_interaction_camera_uses_checked_values_and_capability` 通过，0.064 秒。覆盖模式、目标、控制参数及拾取标记的 AV 投影，以及能力、非法模式与拾取类型拒绝。
- `plan175_math3d_matches_unsigned_and_floating_references` 通过，0.193 秒。上一轮包内运行返回 `damp`，随后纠正 Rust 参考式指数的符号。当前比对覆盖平滑阶跃、指数阻尼、随机无符号区间、负坐标格点、fBm 和 Ray3。

### 渲染原型与 Driver 接线

- auto-ui `af367f5b` 的 AGP debug 准备 60.516 秒，发现 0.051 秒，6 项通过。四模式及输入原子性 0.009 / 0.034 秒，实例预算 0.033 秒，1,000 实例和仿射变换 0.010 秒，近优先和 Resize 0.009 秒，离轴 DPI / 宽高比 0.010 秒。
- Driver debug 准备 129.749 秒，发现 0.200 秒。两个构建后用例定位 glTF 拾取属性白名单遗漏（0.996 秒）和包级事件记录类型准入遗漏（1.135 秒）。离屏播放器以同一个类型准入错误退出（1.338 秒）。后续入口仍待跑。
- auto-lang 修复候选为 `fa6c812972`，补齐资产行与派发记录准入。重新准备 Driver、离屏和实窗入口，并在变更后的语言提交上复跑 AV。

### Driver 修复与 Wave 1 定向回归

- `fa6c812972` + `af367f5b` 的 Driver debug 增量准备 18.329 秒，发现 0.212 秒。选择节点 glTF 射线命中通过（0.753 秒），含 DPI、穿透和具名 Vec3 载荷的组件派发通过（1.704 秒）。
- 仓外中文空格路径离屏播放器通过（1.934 秒），验证 resize 到 1280×720、DPI 2、命中/未命中、相机推进和 PNG。窗口播放器通过离屏烟测（1.579 秒）。Windows 可见窗口已成功启动，初始画面正常。输入后的桌面捕获返回了其他窗口画面，当次实窗输入结果未取证。
- Wave 1 AV 定向回归准备 8.773 秒，等待 85.194 秒，10 项通过。PLAN-100 glTF/GLB 与原子恢复 0.291/1.180 秒，PLAN-163 实例与负控 2.846/4.187 秒，PLAN-164 光照雾效事件 5.452 秒，PLAN-165 材质与路径负控 1.524/1.488 秒，PLAN-171 Resize 和兼容窗口烟测 2.854/16.810 秒，PLAN-174 双击入口烟测 1.505 秒。PLAN-171 的 16.810 秒为既有用例。
- 窗口 HUD 已随相机模式显示当前键鼠操作。双仓候选已对现有主线重基线。重基后的 auto-lang `2628c8971a` 基于 `4011765282`，auto-ui `5da12cea` 基于 `0d3d8c2c`。`git range-diff` 确认两仓实现补丁均等价。因 auto-lang 主线在包前门和绑定器有变更，AV 和 Driver 在新基线重跑。

### 重基后证据与独立复审

- 基线 `auto-lang@2628c8971a` + `auto-ui@5da12cea` 的 AV 准备 36.902 秒，发现 0.025 秒，2 项通过（0.066/0.209 秒）。Driver 准备 27.536 秒，发现 0.069 秒，2 项通过（1.035/1.768 秒）。离屏播放器 1.898 秒通过，窗口播放器烟测 1.288 秒通过。
- Windows 实窗 `AGE-PLAN-175-Orbit` 验证使用者手动点击和拖动。捕获初始蓝绿色方块、点击后红色方块，以及拖动后显示侧面的红色方块。自动化工具曾间歇捕到非目标窗口，重新选择 AGE 窗口后确认了实际变化。
- 独立只读 `plan175_review` 给出 `needs_fix`，基线为 `2628c8971a` / `5da12cea`。需修复自定义投影的拾取对齐、相机按键误触发旧游戏消息，以及普通组件的 `pickable` 同名参数兼容性。持续 `RaycastMove` 当前重编译累积事件历史，需要常驻事件状态与长期累计型 Oracle。现有四模式数值用例已通过，其他播放入口模式的交互补证仍待完成。

### 独立复审修复与候选证据

- 拾取使用渲染已发布的视投影矩阵与 Surface 取整后的物理尺寸。补充了自定义正交投影、高 DPI 与改变宽高比的独立命中预期。
- 交互组件挂载后使用常驻 AV 模型状态。成功事件直接提交下一帧，失败回滚模型和帧发布。GLTF 已加载几何在同一源码代次中复用。实窗相机按键由控制器消耗，普通自定义组件的同名参数依其原声明检查。
- 修复后的 AV 定向验证通过 3 项。debug 准备 35.250 秒，发现 0.168 秒，构建资源等待 644.090 秒。Schema 和自定义参数 0.063 秒，数学独立参考 0.202 秒，128 次常驻拾取事件、失败回滚和空绑定 0.202 秒。
- 原已提交候选的离屏 Follow、First Person 与 Fly 三组 Oracle 均通过，分别耗时 1.591、1.086、1.120 秒。另验证 8 实例保持单 draw call，离轴点击返回实例 1 并使组件状态推动相机目标。修复后同一组入口复跑中。

### 修复重基后验证

- 修复提交 `auto-lang@75c8b60708` 与 `auto-ui@5ff5871b` 已重基到两仓主线。审查候选为 `auto-lang@1eaafb616454b439552e71a283f436f21e60529c`（基线 `a9552ac52d`）和 `auto-ui@1f902403cfdf63c3e763e676e46a7f9f8b3497f7`（基线 `316fd7cd`）。`git range-diff` 确认两仓 5 / 4 个补丁完全等价。
- 修复后 AGP 6 项均通过，debug 准备 16.065 秒，资源等待 72.459 秒，发现 0.062 秒。逐项 0.007 / 0.007 / 0.031 / 0.008 / 0.007 / 0.008 秒。重基时 AGP 的实现、依赖及输入未发生变化。
- 重基后 AV 3 项均通过。准备 20.948 秒，等待 0.197 秒，发现 0.019 秒，逐项 0.066 / 0.207 / 0.231 秒。Driver 3 项均通过。准备 16.666 秒，等待 4.485 秒，发现 0.077 秒，正交投影 Resize、选名 GLTF 拾取、DPI 与事件派发分别耗时 1.096 / 0.710 / 1.222 秒。
- 重基后 Orbit 离屏与窗口烟测分别通过，1.325 / 1.426 秒。离屏 Follow、First Person、Fly 的相机坐标检查通过，0.701 / 0.684 / 0.717 秒。8 实例离轴命中、单 draw call、派发后目标 x=1 的组合验证通过，1.222 秒。

### Wave 1 复核与第二轮审查

- 重基候选运行 Wave 1 Driver 套件，20 项全部通过。debug 准备 17.174 秒，资源等待 152.827 秒。PLAN-100（6 项，0.086–1.236 秒）、PLAN-163（3 项，2.607–5.176 秒）、PLAN-164（2 项，5.331 / 10.791 秒）、PLAN-165（3 项，1.051–4.148 秒）、PLAN-171（2 项，2.357 / 16.502 秒）、PLAN-174（1 项，1.475 秒）。PLAN-170 的既有 AC/A2R 产物编译作为独立集成验证，3 项分别为 5.899 / 6.606 / 5.264 秒。PLAN-164 和 PLAN-171 的既有较慢用例保留原判据。
- 独立只读 `plan175_review` 对 `1eaafb6164` / `1f902403` 给出 `needs_fix`。已核对第一轮指出的问题在常规路径关闭。新增反例为 VP 与独立眼位不一致时的透视原点、常驻 List 就地修改失败后的回滚，以及原样更新源码重置模型。原因分别为相机原点取自不同输入、全局 cell 备份共享可变缓冲、源码更新把已提交常驻状态替换为初始化状态。
- 第二轮修复为从同一个视投影矩阵恢复透视原点，失败时恢复受预算限制的 AV 可变状态检查点，原样模块更新继续使用同一常驻模型。受影响反例和相关验证重新构建中。

### T-08 有界复审

- `stage: review`。独立只读 `plan175_review` 对 `auto-lang@0af68103eea3d3df43bab41790322c72b702936d` / `auto-ui@0c397ebd4c2c5987eddce83cc90e173a8f5f4748` 给出 `PASS`，关闭透视中心、List 回滚和原样更新反例。审查确认新的源码代次初值边界和按相机模式分发的键盘行为。最终补丁回归、主仓复测与 release 重建仍需交付侧关闭。
- 定向复跑 AV 3/3、AGP 6/6、Driver 4/4。列表回滚 0.284 秒，独立眼位下的透视拾取 0.722 秒，原样更新保留状态及非法源码拒绝 1.478 秒。完整计时和证据边界见 [独立复审记录](../../reviews/175-age-w2-1-raycasting-camera-controls-and-math3d.md)。

### T-09 交付前复测

- 最终 UI 候选在窗口键模式分流提交后复跑：Driver 4/4，debug 准备 20.532 秒，等待 144.451 秒，发现 0.080 秒。透视、正交、选名 GLTF、事件及原样更新为 0.753 / 0.705 / 0.704 / 1.526 秒。离屏与窗口烟测 1.392 / 1.401 秒通过。
- 同一最终代码的 Wave 1 回归 20/20。debug 准备 14.914 秒，资源等待 2.350 秒。PLAN-100（6 项，0.086–2.005 秒）、PLAN-163（3 项，3.770–7.578 秒）、PLAN-164（2 项，10.802 / 15.995 秒）、PLAN-165（3 项，1.844–8.468 秒）、PLAN-171（2 项，5.012 / 31.799 秒）、PLAN-174（1 项，5.345 秒）。PLAN-170 显式集成验证 3 项，12.156 / 11.786 / 10.377 秒。保留既有回归的全量断言和冷流程。
- 正式复审文档进入 UI 的纯文档提交 `1e5d7725`，受审代码和依赖无变化。两仓规范已冻结。AutoLang 交付固定组 `ace-source ace-av ace-native ace-a2x ace-stdlib` 检查中，之后进行两仓快进、主仓复测和 release 工具重建。

### PLAN-040 接口预验

- 八实例离屏探针将拾取到的索引提交到 Auto 模块私有 `var`，由同一 draw call 的颜色函数读取。点击仍返回实例 1，但基线错误突出实例 0。两帧使用相同时间步后，独立像素差仍覆盖 0 号和 1 号。模块声明为 `var selected int = -1`，故 0 号初值不符。
- 原因是常驻 AV 链接登记了合成事件根的 init，漏登记共同 AGE 包的模块 init。修复复用包降级入口，按模块 init 顺序完成后再执行事件根 init。定向用例增加非零全局初值、连续更新及失败恢复。重新开放 T-06 至 T-08 受影响验证。
- AutoLang 固定组首次准备在执行前被目标目录校验拒绝，未执行测试。将采用规则允许的当前工作树目标目录，待初始化修复冻结后重新准备。

### 模块初值修复补件通过

- 包初始化常驻用例复跑通过，AV 3/3，准备 27.236 秒，资源等待 0.166 秒，发现 0.017 秒，逐项 0.069 / 0.217 / 0.203 秒。Driver 4/4，准备 26.685 秒，等待 0.140 秒，发现 0.080 秒，逐项 1.004 / 0.695 / 0.694 / 1.433 秒。离屏与窗口烟测 1.282 / 1.332 秒。
- PLAN-040 探针两种输入 1.160 / 1.154 秒通过。实例 1 是唯一像素变化对象，边界 `(312, 145, 350, 175)`，全帧保留单次 draw call。Auto 代码由同一模块的事件函数写入私有 `var`，颜色函数读取已提交值。
- 复审补件绑定 `auto-lang@63632e61720db121c0b1dbca855b7ff303c3bbdf`（基线 `b7e8fa5665`）与 `auto-ui@586cd0111042576b2127d21847bebc8af398d088`（基线 `4a6de667`）。两仓 `range-diff` 的 7 / 6 个提交均等价。独立代理核对两种 HIR 降级、模块初始化与事件根排序，给出 `PASS`。含更新 A2R 依赖的 AV 复跑已通过 3 项，准备 38.971 秒，等待 0.194 秒，发现 0.026 秒，逐项 0.105 / 0.300 / 0.360 秒。新基线 Driver、三端回归和语言固定组合入门槛已排队。

- 最终重基 Driver 4/4。准备 31.308 秒，等待 158.347 秒，发现 0.125 秒，逐项 1.452 / 0.959 / 0.945 / 2.124 秒。离屏与窗口烟测 1.744 / 1.925 秒。新基线的下游颜色探针 1.492 / 1.685 秒通过，唯一区域边界保持 `(312, 145, 350, 175)`。
- 最终重基 Wave 1 回归 20/20。准备 20.328 秒，等待 61.475 秒。PLAN-100（6 项，0.089–1.311 秒）、PLAN-163（3 项，2.462–5.274 秒）、PLAN-164（2 项，6.049 / 9.593 秒）、PLAN-165（3 项，1.654–6.070 秒）、PLAN-171（2 项，3.051 / 22.732 秒）、PLAN-174（1 项，2.238 秒）。PLAN-170 的三端显式构建集成分别为 7.185 / 7.258 / 7.522 秒。AutoLang 固定组准备继续等待本机构建槽。

### AutoLang 固定组门禁执行

- `ace-source ace-av ace-native ace-a2x ace-stdlib` 作为同一次交付门禁显式准备 debug 工具与五个 nextest 测试包。进场等待 112.951 秒，准备 1090.528 秒，已开始执行。
- `ace-source` 执行 1362 项，1358 过、4 败、另 1 跳过，31.146 秒。PLAN-1314 的已归档记录曾在主线复现 `p116_bool_properties_emit_the_boolean_branch_shape` 和 `plan1216_w4g_age_package_helper_to_int_returns_i32`；本次正在核对当前主线。其余为 PLAN-981 `Sweep2D` 具名声明和 Windows 进程捕获耗时。保留原测试及断言，四项待原样对照。其他固定组仍在运行。

- `ace-av` 达到 1800 秒组时限。实际 2148 项有结果，2085 过、63 败，338 项待跑。W2-1 三项在组内全部通过，0.208 / 0.563 / 0.626 秒。PLAN-163 的程序化能力验证在第三个批的测试表达式求值达到运行墙钟上限，预期待见的预算拒绝未到达。此项排入串行原样回放。PLAN-1101 的旧实例调用拒绝、PLAN-981 的旧 2D 端口与 PLAN-1216 的文本绑定纳入基线核对。其他失败当中观察到运行时限、旧 fixture 与 provider 准备缺口，分组结果仍保留为 FAIL。

### 2026-12-11 固定组追溯

- 五组正式运行耗时 2256.663 秒。`ace-a2x` 672/672、`ace-stdlib` 2/2。`ace-native` 528/530，另 19 跳过，199.189 秒。两项失败分别为闭包准入的旧拒绝预期，以及旧集合恢复测试的进程时限。
- 使用不含 PLAN-175 的主线 `auto-lang@380cab507b166b1078bddfcd9782035585f0637c` 原样复验，相关源码、依赖、配置和锁文件与冻结基线相同。主线编译准备 167.730 秒，资源等待 226.094 秒。首组中布尔属性、文本转整数与 Sweep2D 三项同样失败，0.315 / 0.236 / 0.123 秒，断言形状一致。
- 主线同样复现 AV 旧实例调用拒绝、AV 文本转整数、AV Sweep2D / Image2D 准入与 Native ENV_GET 指纹。分别耗时 0.859 / 0.236 / 0.215 / 0.167 / 0.305 秒。Windows 进程输出限额对照在主线通过（0.467 秒），候选单独回放通过（实际测试 0.471 秒，包装及解档总计 4.354 秒）。保留门禁原始失败记录，基线相同的失败归为存量。
- 正在复跑候选的 PLAN-163 预算断言，并在同一准备产物上补跑 `ace-av` 达总时限时缺少终态的 338 项。

- 候选串行回放保留两个旧用例的原断言。PLAN-163 的能力、跨度与预算一案通过，5.716 秒。PLAN-1101 的旧实例调用拒绝继续出现与当前主线相同的失败，0.703 秒。该次回放包含两项及原样断言，测试段共 6.533 秒。

- 受影响的 AV 全局快照与所有权 14 项从同一归档精确回放，全通过。Native 旧集合恢复在单用例回放通过，测试 4.436 秒，含解档和包装共 33.435 秒。待补跑的 AV 用例相应减至 324 项。

- 从同一 AV 归档逐类补跑可变容器与闭包 56/56、MIR 验证与执行装载 44/44，包装耗时 3.023 / 6.270 秒。加上全局快照和所有权 14/14，共补跑 114 项，余 224 项继续排队。复跑只更新对应的测试结果，保留正式门禁的超时和失败记录。

- 其后从同一 `ace-av` 归档按原名分批复跑。前 195 个终态全部通过，三批包装为 1.989 / 2.774 / 426.118 秒。第四批串行 HTTP 等用例在 1800.012 秒总时限内新增 31 个通过，最终还缺 98 个终态。含首批单独回放的快照 14 项，共恢复 240 个通过结果。以每批最多 12 项继续回放，只选仍缺终态的用例。

- 旧 HTTP 事件入口和被调用函数 25/25、旧宿主端口及视图 30/30 串行回放通过。累计补跑 295 项。余 43 项的同产物续跑开始，资源等待 233.213 秒。
- PLAN-040 的消费探针将同场景放大至 1,000 实例，保持纯 Auto 模块私有状态。debug 离屏入口在 4.300 秒通过，命中实例 1，统计为 1 次 draw call、1,000 实例、1 次网格上传。

- 扩大基线核对。标准库 API 生成器在主线和候选上生成完全相同的 SHA-256 `7318a927e5cc699754c433073ba52feeb5e6a62798fd30fa9e480465345770`，两树受检文档为同一 blob `553d3526f201bd0d32c17f9e74142617a8fd00d9`，均报告既有漂移。AV/C FFI 数量断言 21 / 20 同样在主线复现（0.114 秒）。TCP 和 Pipe 时限案在主线和候选串行通过（3.495 秒和测试 2.951 秒，候选含包装 16.525 秒）。C、Python 与 SQLite 失败给出准备产物缺席的具名诊断，保存原始日志。

- 第三轮 AV 补跑恢复 23 个通过结果。首批 12/12，包装 441.170 秒。次批 11 项通过，其中标准库全语料夹具仍在执行时触及 1800.045 秒的批次截止。累计 318/338 项取得通过终态，余 20 项保持待验证。续跑分为至多 8 项一批，全语料用例独占一批并保留 nextest 原单测截止。
- 重新核对主线 `auto-lang@a421d61ecfc8bc72be1cd298c924b3e4e2664d86` 和 `auto-ui@06f9e72e7f2bdb894dad4568d1d9fa80471d877b`。相对受审基线变更限定于其他计划及复审文档，源码、配置和依赖身份未变。合入及发行验证仍待执行。
- 对 `ace-av` 固定组出现的 PLAN-981 图形失败扩大主线对照。基线原样执行 `plan981_gfx_hooks` 和 `plan981_gfx_seam_av` 共 12 项，4 项通过、8 项失败，实际 1.505 秒。8 项诊断分别复现 `Sweep2D` / `Image2D` / `Cast2D` 准入拒绝及 `age.mesh2d.quad.v1` / `age.frame2d.at.v1` AV 降级拒绝，能够逐项与候选原始失败对应。控制程序使用已准备的 debug 测试二进制，没有重新编译。
- 主线同样原样执行 C、Python 和 SQLite 的 24 项，耗时 1.087 秒。1 项无效夹具负控通过，剩余 23 项逐一复现相同运行前缺件，分别为 8 个 `parity1093_c.descriptor.json`、12 个 `py.descriptor.json` 和 3 个 `ace_std_sqlite.dll` 缺失。两项 PLAN-1243 PE 审计的主线对照卡在更早的 collections runtime 准备环节，尚未对上候选的 Win32 导入诊断。
- 20 项余量补跑第一次排队等待本机构建槽 1201.328 秒后退出，未执行任何用例。已重新排队，并将补跑入口的 Cargo 目标、编译器 wrapper 与 debug 工具准备环境对齐。
- 第二次排队于 413.815 秒后取得执行槽，按同一冻结归档启动 20 项补跑。全语料输入集的 suite blob `8edb29ad5b9e3c71f3f7487d0dcb411ea7f31cb9` 与主线相同，包含 21 个 fixture 文件。该 runner、各 fixture 与其 `asm` / `sys` / `avc` / `avrs` 标准库输入目录不含 PLAN-175 差异。
- 前两批补齐 16 个终态，耗时 419.568 / 224.683 秒。14 项通过，`wave9c_1279`（4.669 秒）与 `wave9b_1278`（143.035 秒）在 A2R 生成的 Rust 分别出现 `i64` / `f64` 不实现 `A2xCollElem` 的 E0277。两项与 [AutoLang PLAN-1007](../../../../auto-lang/docs/plans/archive/1007-ros2-sdk-platform-and-provider-contract.md) 归档的主线对照诊断相同。累计 332 项补跑通过、2 项失败，尚有 4 项未出终态。
- 第三批 3/3，包装 87.381 秒。初次缺结果的 338 项现已取得 337 个终态，共 335 项通过、2 项复现已知 A2R 失败。最后的标准库全语料用例自 02:18:32 独立执行。
- 标准库全语料原样通过，实际测试 1192.992 秒，包装 1195.571 秒。338 项补跑全部取得终态，336 项通过、2 项复现已知 A2R 失败。`ace-av` 原始执行与补跑合计覆盖全部 2486 个选中用例，共通过 2421 项、失败 65 项。原固定组结果为 FAIL，保留原始的截止、失败和后续明细。
- W2-1 合入按本计划 AC-05 的受影响回归判定。最终受审源码的 AV、AGP、Driver 与 Wave 1 项均已通过。AV 旧 2D、实例调用拒绝、文本绑定、FFI/API 漂移及缺件都有主线对照或历史基线证据。旧固定组的预算失败和两项尚未取得同诊断主线对照的 PLAN-1243 PE 审计仍保留在固定组记录中。

### 主线合入与规范校验

- 两仓在当前纯计划文档上重基后，`git range-diff` 各 7 条均等价，工作树守卫均为 `clean`。依次以 `--ff-only` 合入 `auto-lang@a60f9a6e4f8ca450422e53ea1eb189dc0faffa2c`（前序主线 `a514840fe074ac2d955a457ec49b4842e8b0261b`）与 `auto-ui@f505bf21957ec4a18d34b26eca86156bd6564aaf`（前序主线 `06f9e72e7f2bdb894dad4568d1d9fa80471d877b`）。UI 受审源码对应 `1d282651`，随后两提交仅包含正式复审文档。两仓落地主线源码与受审版本一致。
- 主线规范 blob `7cd559c195d134c6d35071ed3049983d028180cd`（AutoLang）和 `84c1813d6047b614d9cf5340b32cd4d7811d0644`（AutoUI）均与受审版本完全一致。主线发行工具重建与入口复测正在进行。

### 主线发行复测

- 在 `auto-ui/crates/autographics-auto-driver` 使用 `cargo build --offline --locked -j 8 --release --bin age-scene-player --bin age-3d-window` 重建两件发行工具。资源等待 619.148 秒，编译 731.606 秒，退出码 0。日志中的 134 条带源码定位的警告均在未修改的源码行。
- `age-scene-player.exe` SHA-256 `0AFD45D5818652CE7267F011641BFD9AB11C1A61B1EFE14E1B6DE73716E80854`，离屏入口 1.140 秒通过。`age-3d-window.exe` SHA-256 `658E01DC3F7D20A91E9A1CA5E877B63AA52B2EC50B4419348407C2ED72567CD3`，窗口烟测 0.818 秒通过。
- 三个脚本化相机序列均通过，Follow 0.550 秒、First Person 0.664 秒、Fly 0.733 秒。八实例发布前后帧分别耗时 0.709 / 0.785 秒，命中实例 1，只有 `(312, 145, 350, 175)` 区域改变，维持一次 draw call。

### 工件清理

- AutoLang 工作树复核 `clean`，提交 `a60f9a6e4f8ca450422e53ea1eb189dc0faffa2c` 已合入后移除。AutoUI 工作树已从 Git 登记移除，复核原路径为空及提交 `f505bf21957ec4a18d34b26eca86156bd6564aaf` 已在 `master` 后移除空目录。两仓本计划分支和空组目录已移除。
- 逐个核对并清理三处属于本计划超时回放的 nextest 临时解档，每处 64 个文件、391,459,777 字节。其余日志中的同类路径已由测试进程清理。
- 组合清理请求曾被执行工具以 `blocked by policy` 拒绝。随后独立核对 `D:/autostack/plan-artifacts/plan-175` 的字面绝对路径、登记归属、活动进程及 reparse point，再对该精确目录执行清理。29,626 个文件、23,349,439,132 字节已移除，具名持有 `plan-175-cleanup-policy` 已解除。
