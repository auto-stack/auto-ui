---
plan_id: PLAN-177
status: archived
feature_name: AGE W2-3 3D Billboard 粒子系统与 glTF 骨骼蒙皮/变形目标 AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-175]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/billboard-particles-and-skinned-mesh.md, auto-lang/docs/specs/ace-migration/age-w2-3-particles-skinning-av.md]
touched_goals: [GOAL-008]
---

# PLAN-177：AGE W2-3 3D Billboard 粒子系统与 glTF 骨骼蒙皮/变形目标 AV 扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码/资产、运行编译或启动实施。

依据 [AGE 后 M2 3D 架构设计](../../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 2 决议，采用协同 Plan 模式由 `auto-ui` 同组统筹 **`auto-lang`（`particleEmitter3d` 与骨骼蒙皮/变形目标 Schema/AV 端口）** 与 **`auto-ui`（GPU Instanced Billboard 粒子发射器 + glTF `JOINTS_0`/`WEIGHTS_0`/`inverseBindMatrices` 骨骼蒙皮与动作混合管线）**；配套 Three.js r187 粒子与骨骼 4 例复刻由 [age-examples/PLAN-042](../../../../age-examples/docs/plans/archived/042-age-w2-3-threejs-particles-and-skinning-examples.md) 承接。

## 1. 目标

补齐 Wave 2 表现力最后一块拼图——引擎一等粒子特效与角色骨骼蒙皮（解决爆炸/尾焰必须手写多个 `primitive3d` 节点、以及 `glb.rs` 目前仅支持刚体节点动画而不支持角色骨骼变形的瓶颈）：

1. **Instanced Billboard 3D 粒子发射器（`particleEmitter3d`）**：
   * 支持 `rate`（持续发射率）、`burst`（一次性脉冲爆发，如撞击火花/爆炸冲击）、`lifetime`、初速度范围、扩散角、重力与空气阻尼、尺寸曲线（`size_start -> size_end`）、颜色与 Alpha 曲线、`albedo_map` 粒子精灵图（受检资产闭包）、`blending`（`additive` / `alpha`）与确定性 `seed`。
   * 单发射器使用单次 GPU Instanced DrawCall 绘制面向相机的 Billboard 四边形，支持每 Surface 透明排序接入 `postfx` / `lighting_env` 渲染管线。
2. **glTF 骨骼蒙皮与变形目标（`SkinnedMesh` + Morph Targets）**：
   * 扩展 `assets/glb.rs`（`gltf = "1.4"`）解析 glTF 2.0 `skins`、`JOINTS_0`、`WEIGHTS_0`、`inverseBindMatrices` 以及有限集合 `morph_targets`（`targets` POSITION/NORMAL 增量）。
   * 扩展 `assets/node_animation.rs` 与新增 `render3d/skinning.rs` 支持骨骼矩阵调色板（Joint Palette）采样、多动画剪辑权重混合（Cross-Fade / `blend_to` / `blend_weight` / `time_scale`）与变形目标权重插值，并在 WGSL 顶点着色器完成蒙皮变换。
3. **交付边界**：本包交付 `IF-AGE-GFX-AV/W2-3` 中立实现与 AV 作者切片并通过独立复审归档，供 `age-examples/PLAN-042` 与 `PLAN-178` 消费；AC / A2R 三端对齐留待 Wave 2 收口门 [PLAN-178](../178-age-w2-ac-a2r-three-backend-parity.md) 补齐。

**非目标**：不包含 Wave 3 大规模 `wgpu` Compute Shader 百万级 GPU 粒子（`W3-2`）、高级 IK 解算器（`W3-3`）或物理布料模拟。

## 2. 架构方案

Auto `particleEmitter3d` 与带蒙皮/变形的 `model3d` 声明 → `auto-lang` 共同 Schema 与唯一 verify → 受检 AV 描述符投影（`IF-AGE-GFX-AV/W2-3`） → `auto-ui` 中立 `render3d/particles.{rs,wgsl}`（CPU 确定性环形/池发射步进 + 单批 GPU Instanced Quad 绘制）与 `assets/glb.rs` + `render3d/skinning.rs`（静态蒙皮权重顶点上传 + 每帧 Joint Palette uniform/storage 刷新 + 透明与 Bloom 协同渲染），严格保持旧无骨骼 `.glb` 路径与 M1/M2/W1 基线零退化。

## 3. 技术栈与 Owner 边界

* **`auto-lang`（同组 Schema/AV 端口）**：
  * `crates/core/src/source/{age_package,age_component}.rs`
  * `crates/av/src/age_package/`
* **`auto-ui`（主实施）**：
  * `crates/autographics-prototype/src/render3d/{particles.rs,particles.wgsl,skinning.rs,lighting_env.rs,lighting_env.wgsl,pipeline.rs}`
  * `crates/autographics-prototype/src/assets/{glb.rs,node_animation.rs,mod.rs}`
  * `crates/autographics-auto-driver/src/{lighting_env_scene.rs,bin/age-scene-player.rs,bin/age-3d-window.rs}`
* **锁定依赖**：沿用现仓 `wgpu = "27.0.1"`、`glam = "0.34"`、`gltf = "1.4"`，不引入外部动画或粒子库。

## 4. 需求分析与现状调查

* **三仓基线（2026-12-10 实查）**：`auto-ui@d50a3ac3`、`auto-lang@d6aa2f1bdf`、`age-examples@2153756`。
* **现状缺口核查**：
  1. `crates/autographics-prototype/src/assets/glb.rs` 当前仅解码静态顶点（position/normal/uv0/tangent）与节点层级；glTF `skins`（`JOINTS_0`/`WEIGHTS_0`/`inverseBindMatrices`）与 `morph targets` 尚未解码，无法渲染带骨骼动作混合的角色。
  2. `crates/autographics-prototype/src/render3d/` 目前无专用面向相机 Billboard 粒子渲染器；`neon_tunnel_runner` 的爆炸特效只能复用固定数量普通 3D 原语模拟，表达密度受限。

## 5. 详细设计

### 5.1 版本化 Profile `age3d.particles-skinning.v1`

* **`particleEmitter3d`**：
  * 核心属性：`position`、`emit_shape`（`"point"|"sphere"|"box"`）、`rate`、`burst_count`、`max_particles`（默认 `1024`，硬上限 `16,384`）、`lifetime_min` / `lifetime_max`、`velocity_min` / `velocity_max`、`gravity`、`size_start` / `size_end`、`color_start` / `color_end`、`alpha_start` / `alpha_end`、`blending`（`"additive"|"alpha"`）、可选 `albedo_map`、`playing: bool`、`seed: int`。
  * 动作输入：`EmitBurst(emitter_id, count)`、`SetEmitterPlaying(emitter_id, bool)`；严格使用确定性 `seed` 伪随机序列步进，保证同输入回放像素哈希一致。
  * 绘制约束：每个发射器固定 `draw_calls == 1`；粒子数量在渲染统计 `active_particles` / `instances` 中可观测；禁用深度写入并与不透明对象共享深度测试（先绘制 Opaque，再绘制透明粒子与排序透明网格）。
* **glTF `SkinnedMesh` 与多 Clip 混合**：
  * 扩展 `model3d`（或配套动画状态属性）：`clip`、`blend_to`、`blend_weight`（`[0.0, 1.0]`）、`time_scale`、`playing`、`morph_weights`（最多 `8` 个目标）。
  * 骨骼预算：单副 Skin 最大 `MAX_SKIN_JOINTS = 128` 骨骼（对应 GPU Joint Palette 矩阵缓冲）；权重分量在导入阶段校验有限且自动归一化（总权重 0 时安全回退绑定首骨骼 `weight=1.0`，避免零向量折叠）。
  * 超限拒绝与兼容：超 `128` 骨骼、超 `8` 个 morph targets、超 `16,384` 单发射器 / `65,536` Surface 粒子或引用外部非法贴图路径时具名拒绝并保留 last-good 场景；无 `skins` 的旧 `.glb` 100% 走既有非蒙皮路径。

### 5.2 规范增量

| delta_id | add/modify/retire | target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-W23-01 | add（拟议） | `docs/specs/auto-graphics/billboard-particles-and-skinned-mesh.md` | 固化 `age3d.particles-skinning.v1` 确定性粒子周期、Billboard 深度/混合顺序、glTF 128 骨骼/8 Morph 预算及多 Clip 权重混合合同 | 统一粒子与角色骨骼引擎边界 | AC-01..06 |
| SD-W23-02 | add（拟议） | `auto-lang/docs/specs/ace-migration/age-w2-3-particles-skinning-av.md` | 固化 `particleEmitter3d` 与蒙皮/变形动画槽位、`EmitBurst` 事件及 `IF-AGE-GFX-AV/W2-3` 投影签名 | 保持共同前门校验一致 | AC-01..04 |

## 6. 测试设计

* **`auto-lang` 定向测试**：`cargo test --offline --locked -p ace-av --test conformance plan177_` — 校验 `particleEmitter3d` 与蒙皮动画属性 Schema、越界 `max_particles` / 非法 `blending` 拦截及 `EmitBurst` 消息绑定。
* **`auto-ui` 原型测试**（`crates/autographics-prototype/tests/plan177_particles_and_skinning.rs`）：
  * `V-PART-BILL`：持续发射与 `EmitBurst`，断言 `draw_calls == 1`、相机旋转后粒子仍面向相机（屏幕朝向对齐）、`additive` vs `alpha` 混合及透明深度遮挡正确、同 `seed` 两次步进像素哈希完全一致。
  * `V-SKIN-JOINTS`：自构紧凑测试 `.glb`（多关节层级 + `JOINTS_0`/`WEIGHTS_0`/`inverseBindMatrices` + 2 个动画剪辑），验证 `t=0`、`t=0.5s`、`blend_weight = 0.0 / 0.5 / 1.0` 关节变换矩阵与渲染像素逐态变化。
  * `V-SKIN-MORPH`：带 Morph Target 顶点偏移的 `.glb` 在权重 `0.0 -> 1.0` 下顶点位移与包围盒/渲染 ROI 匹配。
  * `V-W23-ADMIT`：超 `128` 骨骼、超 `16,384` 粒子、损坏 `JOINTS_0` 索引或缺失粒子贴图均具名拒绝并保 last-good，既有 `plan100..175` 静态 `.glb` 零退化。
* **`auto-ui` 驱动测试**（`crates/autographics-auto-driver/tests/plan177_w2_3.rs`）：验证 `age-scene-player` 推进粒子发射时间、切换动画剪辑与混合权重及 stats JSON 输出。

## 7. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `IF-AGE-GFX-AV/W2-3` 接口与 `age3d.particles-skinning.v1` 预算边界冻结 | T-01/T-02 |
| AC-02 | work | `particleEmitter3d` 实现确定性单 DrawCall Billboard 粒子、生命周期颜色/缩放/混合与深度遮挡 | T-02/T-05/T-06 |
| AC-03 | work | glTF `SkinnedMesh`（<=128 骨骼）、多 Clip 混合过渡与 Morph Targets 渲染通过 CPU/GPU 验证 | T-03/T-04/T-06 |
| AC-04 | work | 共同 Schema / AV 作者链路与 `age-scene-player` / `age-3d-window` 贯通 | T-05/T-06 |
| AC-05 | work | 越界输入/坏资产具名拒并保 last-good，既有 `plan100..175` 零回归、零新增 warning | T-06/T-07 |
| AC-06 | review | 独立只读 `research` 子代理复审 `PASS` | T-08 |
| AC-07 | merge | `--ff-only` 合入双仓 `master`、Spec 落盘、Plan 归档并清理工作树与分支 | T-09/T-10 |

## 8. 实施步骤

| T | owner_stage | 前置 | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|---|
| T-01 | work | `PLAN-175` 落主及用户授权 | 建立专属同组工作树，冻结基线与 `age3d.particles-skinning.v1` 接口草案 | AC-01 | [x] |
| T-02 | work | T-01 | 在 `render3d/particles.{rs,wgsl}` 实现确定性粒子发射器、Billboard 四边形生成与单批 GPU 绘制 | AC-02 | [x] |
| T-03 | work | T-01 | 扩展 `assets/glb.rs` 解析 glTF `skins`/`JOINTS_0`/`WEIGHTS_0`/`inverseBindMatrices` 与 Morph Targets | AC-03 | [x] |
| T-04 | work | T-03 | 在 `assets/node_animation.rs` 与 `render3d/skinning.rs` + WGSL 实现骨骼调色板采样、Clip Cross-Fade 与变形混合 | AC-03 | [x] |
| T-05 | work | T-02/04 | 扩展 `auto-lang` Schema/AV 端口并接通 `autographics-auto-driver` 会话与 `age-scene-player`/`age-3d-window` | AC-04 | [x] |
| T-06 | work | T-05 | 运行 `plan177` 全套粒子/蒙皮/变形/负控测试及 `plan100..175` 回归 | AC-02..05 | [x] |
| T-07 | work | T-06 | 冻结候选提交、完成格式/warning 清理、输出 `IF-AGE-GFX-AV/W2-3` 交接清单与 Spec 草案 | AC-05 | [x] |
| T-08 | review | T-07 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-06 | [x] |
| T-09 | merge | T-08 pass | `--ff-only` 合入双仓 `master`、主仓复测并更新锁定构建产物 | AC-07 | [x] |
| T-10 | merge | T-09 | 沉淀两份 Spec、归档本 Plan、更新索引与路线图并清理工作树/分支 | AC-07 | [x] |

## 9. 执行记录

PLAN-175 已归档，PLAN-177 在 PLAN-176 驱动构建期间启动独立的原型实现。两棵工作树处于 `C:/Users/zhaop/.codex/worktrees/ui-177/{auto-ui,auto-lang}`，分支为 `codex/ui-177-particles-skinning`。基线为 `auto-ui@f514e8b3bdbf3bff113bfec49669ccf223998a06` 和 `auto-lang@26181b21aa9d26197a028664c8252d7d64dacf4a`。

接口草案沿用 `wgpu 27.0.1`、`glam 0.34` 和 `gltf 1.4`，无需引入新依赖。GPU Billboard 复用 LightingEnv/PostFx 的深度、贴图和透明批处理接口。皮肤、剪辑和 Morph Targets 使用已有 glTF 内容入口。

T-02 与 T-03 提交 `794aff1e6d2b54d5aef0521bdbae4836d67376d5`。debug 增量准备 74 秒，发现 3.552 秒，三例通过。GPU Billboard 1.791 秒，验证转动相机后逐字节一致、一发射器单 DrawCall、Alpha/加色、贴图 Alpha 和遮挡深度。发射器 CPU 0.115 秒，验证分段/同种子、爆发、寿命、暂停及容量。原创紧凑 glTF 0.139 秒，验证零权重回退、归一化影响、二关节逆绑定、位置/法线变形、坏索引和数量界限。编译初次暴露透明分支插入错误，修正后无新增告警。

T-04 提交 `b6b84db593930ecd64afc7fa260283f0f4f1cb6d`。增量准备 37.48 秒，骨骼与 Morph GPU 用例 2.548 秒。验证两动作权重 0、0.5、1 的关节平移数值、Morph 曲线中间值和实际像素边界。关节属性只上传一次，动作切换重用原 GPU 缓冲，回到初始姿态得到相同 PNG。

T-05 提交 `auto-lang@382b114c8b041903b8a60a15bde8a2f130197270` 与 `auto-ui@9343f917d8092f8046a56e117392e9ec638cae01`。共享包前门导出粒子发射器、蒙皮资产、类型化命令与消息。离屏播放器和窗口复用受检 AV 会话。两项 Lang 用例耗时 0.081、0.061 秒。驱动修复 GLB 资源在驻留 AV 路径的加载和退出后，两例通过，耗时 3.184、1.613 秒。窗口离屏入口 45 帧通过，耗时 3.164 秒，384×256，2 draws、12 instances、11 个存活粒子。四项原型复测分别耗时 1.569、0.157、0.228、0.864 秒。T-06 在整合 W2-2 接口后统一复测。

与 PLAN-176 的相机偏移、物理固定子步和驻留资源投影整合后，定向候选为 `auto-lang@cba5a9a2789b0727243451d750b62cceeefbdbee`、`auto-ui@e4608406db2e4a4c2616e4fe70cadb23ecfc3cdc`。验证 GLB 蒙皮模型的作者 `position` 可随 AV 处理器更新，也可在无处理器场景挂载。两种入口在同一模型姿态下产生相同 PNG、检查数据和统计。Lang 增量准备 236 秒，W2-1/2/3 七例通过，各例耗时 0.059 至 0.205 秒。驱动准备 243 秒，W2-1/2/3 十例通过，各例耗时 0.708 至 2.972 秒。正式 T-06 并集包含 PLAN-103 AC/A2R 夹具，已准备先构建实际 `runtime-dev` 运行库的执行脚本，等待 PLAN-176 合流测试及最新渲染边界整合。

同一已验证播放器完成三项作者组合验证。离线原创人偶由 9 个关节、3 个材质和 `Idle`/`Walk`/`Run` 构成，0、0.5、1 三种混合权重产生各自画面。原创机器人 `Morph` 权重 0 与 1 的检查数据和轮廓变化一致。原创精灵组成的 1,024 个 Billboard 在相机转动前后均为 1 draw、1 mesh upload。七个实物播放分别耗时 2.124、1.117、1.052、0.998、1.155、1.155、1.162 秒，包装 9.452 秒。资产和原始帧位于本计划登记的暂存区，可供下游作者例复用。Alpha 渲染最新整合候选 `auto-ui@9cc925a0b44ca6dda1d11d6a1524b3f9fe95f51d` 保留逐次提交，待 T-06 执行。AutoLang 接口说明由纯文档提交 `c6649be040f74f7b020006598604b8daee2fd9ca` 补齐。

PLAN-176 快进后，两仓重新附着实施基线。Lang `ddff1387bc` 与合入的 `a336297821` 代码相同，仅增加已有 PLAN-1327 文档。UI 基线从 `e2fae0da` 到 `22502f4e` 仅增加透明地面复审文档。两份 `git range-diff` 均逐提交等价，最新候选为 `auto-lang@aaad6c65c306a0073065671eb7c8125d4de9b6f7` 和 `auto-ui@2b26f737c3d4b8cff40654682b3962dd38db0b97`。PLAN-176 发行构建完成后启动单实例 T-06。

T-06 单实例完整图形并集通过 107 例，按 AGP 38、Driver 50、AV 19 计。两项 PLAN-103 忽略目标分别作为 AC/A2R 预编译夹具运行成功，非图形的 2203 个 AV conformance 用例留给合流门。环境准备分别为 AC 库 0.417 秒、AGP 86.631 秒、Driver 72.340 秒、AV 26.811 秒，完整准备与执行 339.855 秒。W2-3 八个新增用例分别为 1.380、0.079、0.077、0.647、2.492、0.963、0.068、0.060 秒。已有 PLAN-171 窗口冒烟通过，实际耗时 14.555 秒。诊断检查中本计划新增或修改的代码段为零新增 warning。

T-07 两个实施序列分别基于 `auto-ui@f8baccab74034e8bef9849e41cbf3a900f8e4c09` 与 `auto-lang@981e1fc9434438ea5ba0241be693d7ab3382757d`。基线变更仅文档，两份 range-diff 逐提交等价。候选 `auto-ui@c0dbbc1a4617e32d26543fea62fb8c04a0715039` 和 `auto-lang@7eca9f308a3314fc8e3afa38f40ea2073875c363` 各有一份已审看格式补件，只有行折叠。已按原文件格式化两份全新 Rust 文件，既有模块中的原有风格保留。两仓无未提交修改，两个 SD blob 为 `1177b69c1408648e0158f335d615538c1fc2a35a` 和 `a9862cb78d9fcceb6b674a0a70402a5b1e431d40`。定向复验与 T-08 独立只读审查排队中。

IF-AGE-GFX-AV/W2-3 使用 `age3d.particles-skinning.v1`，参数、兼容层与见证格式见两份 SD。发布入口为 `age-scene-player --particles-skinning --effects-command JSON --effects-json PATH` 和 `age-3d-window --particles-skinning`。作者离线样品及复算工具归本计划暂存范围，经真实 GPU 运行验证。W2-3 的 AC/A2R 编译入口与物理粒子同会话组合归 PLAN-178。

T-08 首轮独立复审 needs_fix。共享播放器离屏入口发现透明 Billboard 的同深度横移翻转混合顺序，以及纯蒙皮模型运行时绕过 Morph 权重准入。T-06 和 T-07 重开，仅修复两条路径并重跑受影响判据。

T-06 修复版重新执行同一图形并集。107 项通过、0 项失败，两项预编译夹具准备成功，263.522 秒。用同一实际 GPU 检查正交与透视视角、批内与批间排序，横移前后的中心均为 RGBA (138, 22, 189, 255)，每个发射器保持一次绘制。纯蒙皮模型拒绝非空覆盖，九项、维数不符及非有限权重均具名拒绝，场景版本、已提交帧与检查数据保持。独立播放器反例复验 3.037 秒通过，两个错误命令保留三类已有输出。

T-07 修订冻结。AutoUI 基线 647f25efa46821239ef5af146fa632ac57c5a0db 仅增加 W2-2 文档收尾，六份补丁在迁移后等价。UI 候选 ff4871e3a9dbf3285f127a7abe1ba5d385a312c9，规范 Git blob d9d1334c31e28979fe56483d393944d76356583b。Lang 候选 7eca9f308a3314fc8e3afa38f40ea2073875c363 与规范 Git blob a9862cb78d9fcceb6b674a0a70402a5b1e431d40。两仓干净，待 T-08 受影响项复审。

T-08 独立复审 PASS，绑定修订候选和两个规范 blob。独立解码两个原反例改正后的实际 PNG，核对两次非法 Morph 命令的进程拒绝和保旧输出。复验未修改实施树。

主线合入前补充实测。修订 debug 窗口离屏冒烟 45 帧耗时 0.815 秒，384×256，2 draws，11 个活粒子。HDR 双发射器在 0.2 秒、1.2 秒及 1.2 秒重放分别用时 0.778、0.751、0.758 秒。火花与烟雾中位高度均上升，火花中位尺寸从 0.203 降至 0.119，烟雾从 0.366 增至 0.588。两张 1.2 秒 PNG 相同，均为 3 draws。初次 HDR 补证将 hemisphereLight 写成未注册的短字段名，纠正为 sky_color、ground_color 后通过。

修复版并集的两个既有用例分别用时 10.725、13.853 秒且均通过。第一次并集窗口旧例为 14.555 秒。对较早的 W1-3 三端后处理用例单独复验在 5.579 秒内通过，保留并集原时长。AutoLang T-09 固定组以冻结候选开始准备。

T-09 固定组 ace-source 的 1362 项均有终态，1359 通过、3 失败。PLAN-116 paused 语句形状、PLAN-1216 to_int Option 推断、PLAN-981 Sweep2D 注册的失败诊断均与 PLAN-1327 留存主线结果一致。原始固定组保留失败。ace-av 继续执行。

T-09 两个固定组准备耗时 478.186 秒，执行耗时 1830.429 秒，退出 1。ace-av 全组选中 2490 项，第 1800 秒取得 2069 通过、47 失败和 374 未出终态。全部 19 项受影响的 PLAN-163/164/165/170/175/176/177 图形用例通过。47 项原始失败中 20 项诊断与 PLAN-1327 基线逐项一致，20 项报告 C/Python provider 夹具未准备，另有 5 项超时及 2 项标准库对照待核对。已排队补跑 235 项非 conformance 未终例和 5 个超时项。

T-09 补跑通过所有 235 个缺终态的非 conformance 用例，命令 63.379 秒。五项单独耗时限额回放全部通过，完整命令分别耗时 181.949、30.659、123.299、25.438、23.997 秒。标准库 AST 测试在基线及候选的 avc 所有文件均为同样 21 个，旧判据要求 20。标准库 API 文档漂移在当时主线和候选经同一生成器 check 复现。合计 2309 通过，42 项既有诊断或准备缺口，139 项旧 conformance 用例未取得终态。原固定组 FAIL 及全覆盖限制保留，19 个图形选区用例全部通过。

两仓仅因其他计划增加的文档而重基。UI 基线 1d872cf7bfa61666901c08487329ac114653afe3 的七份补丁与 Lang 基线 04fa4a6c197c0c721a7cf174526cc759fb880c03 的三份补丁均逐提交等价。两仓主线已分别快进至 auto-ui@15a92881dee6d2922ac96c08154127f17d6f89be 与 auto-lang@46542df760e456ef3f6b8b562be3f35e4b2e4417，规范 blob 精确等于审定值。其他未提交路径清单保持。主线 Windows 发行工具正在排队重建。

T-09 主线 Windows 双发行入口编译 829.294 秒通过。构建输入为 auto-ui@2bf04cdeaee010442d0042efd2b8f7aee75b13a9 和 auto-lang@b66b12c721d261498a3169560650953aea7c23d2，均包含审定交付。重建等待期间 AutoLang 又合入 PLAN-1330 与 PLAN-1331，发行工具实际消费上述主线。播放器 SHA-256 1B30A32983BD4FCDF5834F02CA82A856305FA9B43684A59BA24E240D11D4AA51，窗口 SHA-256 63E226B6F1F7530109F8123D04394D2F3BDC10B7E7CAB44140FCF5A34507EAAC。主线播放器复跑两个审查反例 3.022 秒，中心像素一致，三个既有文件逐次保留。窗口 45 帧离屏冒烟 0.993 秒通过，384×256、2 draws 和 11 个活粒子。

T-10 规范、归档和交付报告已回读。源码与发行工具的接续证据已复制到 PLAN-042 的自有暂存区。Guard 清理和回执待完成。[交付报告](../../reports/177-age-w2-3-billboard-particles-and-skinned-mesh.md) · [独立复审](../../reviews/177-age-w2-3-billboard-particles-and-skinned-mesh.md)

T-10 清理回执。两仓专属检出在 Windows Guard 验证通过后删除，分别以 Git 已合入检查清理分支。移除空的工作树父目录，清除本计划登记范围 1129 个文件与 170191267 逻辑字节，实际回读两个位置均不存在。供 PLAN-042 使用的资产、发行工具身份及见证已接续。
