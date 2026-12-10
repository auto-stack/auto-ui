---
plan_id: PLAN-177
status: drafting
feature_name: AGE W2-3 3D Billboard 粒子系统与 glTF 骨骼蒙皮/变形目标 AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 0
total_steps: 10
depends_on: [auto-ui/PLAN-175]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/billboard-particles-and-skinned-mesh.md, auto-lang/docs/specs/ace-migration/age-w2-3-particles-skinning-av.md]
touched_goals: [GOAL-008]
---

# PLAN-177：AGE W2-3 3D Billboard 粒子系统与 glTF 骨骼蒙皮/变形目标 AV 扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码/资产、运行编译或启动实施。

依据 [AGE 后 M2 3D 架构设计](../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 2 决议，采用协同 Plan 模式由 `auto-ui` 同组统筹 **`auto-lang`（`particleEmitter3d` 与骨骼蒙皮/变形目标 Schema/AV 端口）** 与 **`auto-ui`（GPU Instanced Billboard 粒子发射器 + glTF `JOINTS_0`/`WEIGHTS_0`/`inverseBindMatrices` 骨骼蒙皮与动作混合管线）**；配套 Three.js r187 粒子与骨骼 4 例复刻由 [age-examples/PLAN-042](../../../age-examples/docs/plans/042-age-w2-3-threejs-particles-and-skinning-examples.md) 承接。

## 1. 目标

补齐 Wave 2 表现力最后一块拼图——引擎一等粒子特效与角色骨骼蒙皮（解决爆炸/尾焰必须手写多个 `primitive3d` 节点、以及 `glb.rs` 目前仅支持刚体节点动画而不支持角色骨骼变形的瓶颈）：

1. **Instanced Billboard 3D 粒子发射器（`particleEmitter3d`）**：
   * 支持 `rate`（持续发射率）、`burst`（一次性脉冲爆发，如撞击火花/爆炸冲击）、`lifetime`、初速度范围、扩散角、重力与空气阻尼、尺寸曲线（`size_start -> size_end`）、颜色与 Alpha 曲线、`albedo_map` 粒子精灵图（受检资产闭包）、`blending`（`additive` / `alpha`）与确定性 `seed`。
   * 单发射器使用单次 GPU Instanced DrawCall 绘制面向相机的 Billboard 四边形，支持每 Surface 透明排序接入 `postfx` / `lighting_env` 渲染管线。
2. **glTF 骨骼蒙皮与变形目标（`SkinnedMesh` + Morph Targets）**：
   * 扩展 `assets/glb.rs`（`gltf = "1.4"`）解析 glTF 2.0 `skins`、`JOINTS_0`、`WEIGHTS_0`、`inverseBindMatrices` 以及有限集合 `morph_targets`（`targets` POSITION/NORMAL 增量）。
   * 扩展 `assets/node_animation.rs` 与新增 `render3d/skinning.rs` 支持骨骼矩阵调色板（Joint Palette）采样、多动画剪辑权重混合（Cross-Fade / `blend_to` / `blend_weight` / `time_scale`）与变形目标权重插值，并在 WGSL 顶点着色器完成蒙皮变换。
3. **交付边界**：本包交付 `IF-AGE-GFX-AV/W2-3` 中立实现与 AV 作者切片并通过独立复审归档，供 `age-examples/PLAN-042` 与 `PLAN-178` 消费；AC / A2R 三端对齐留待 Wave 2 收口门 [PLAN-178](178-age-w2-ac-a2r-three-backend-parity.md) 补齐。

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
| T-01 | work | `PLAN-175` 落主及用户授权 | 建立 `D:\autostack\.wt\ui-177\{auto-lang,auto-ui}`，冻结基线与 `age3d.particles-skinning.v1` 接口草案 | AC-01 | [ ] |
| T-02 | work | T-01 | 在 `render3d/particles.{rs,wgsl}` 实现确定性粒子发射器、Billboard 四边形生成与单批 GPU 绘制 | AC-02 | [ ] |
| T-03 | work | T-01 | 扩展 `assets/glb.rs` 解析 glTF `skins`/`JOINTS_0`/`WEIGHTS_0`/`inverseBindMatrices` 与 Morph Targets | AC-03 | [ ] |
| T-04 | work | T-03 | 在 `assets/node_animation.rs` 与 `render3d/skinning.rs` + WGSL 实现骨骼调色板采样、Clip Cross-Fade 与变形混合 | AC-03 | [ ] |
| T-05 | work | T-02/04 | 扩展 `auto-lang` Schema/AV 端口并接通 `autographics-auto-driver` 会话与 `age-scene-player`/`age-3d-window` | AC-04 | [ ] |
| T-06 | work | T-05 | 运行 `plan177` 全套粒子/蒙皮/变形/负控测试及 `plan100..175` 回归 | AC-02..05 | [ ] |
| T-07 | work | T-06 | 冻结候选提交、完成格式/warning 清理、输出 `IF-AGE-GFX-AV/W2-3` 交接清单与 Spec 草案 | AC-05 | [ ] |
| T-08 | review | T-07 | 独立只读 `research` 子代理复审并闭环全部发现 | AC-06 | [ ] |
| T-09 | merge | T-08 pass | `--ff-only` 合入双仓 `master`、主仓复测并更新锁定构建产物 | AC-07 | [ ] |
| T-10 | merge | T-09 | 沉淀两份 Spec、归档本 Plan、更新索引与路线图并清理工作树/分支 | AC-07 | [ ] |

预定同组工作树：`D:\autostack\.wt\ui-177\{auto-lang,auto-ui}`（分支 `plan-ui-177-dev`，尚未创建）。
