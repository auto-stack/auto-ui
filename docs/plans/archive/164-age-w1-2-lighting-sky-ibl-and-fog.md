---
plan_id: PLAN-164
status: archived
feature_name: AGE W1-2 多类型光源、程序化天空、轻量 IBL 与雾效 AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-163, auto-ui/PLAN-101, age-examples/PLAN-033]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/lighting-sky-ibl-and-fog.md, auto-lang/docs/specs/ace-migration/age-lighting-env-av.md]
touched_goals: [GOAL-008]
---

# PLAN-164：AGE W1-2 多类型光源、程序化天空、轻量 IBL 与雾效 AV 扩展

## 0. 变更摘要

2026-12-10 完成全部 `10/10` 步并经独立只读复审 `approved`，已以 `--ff-only` 合入双仓 `master`（`auto-lang` `db9d8718e4`、`auto-ui` `af914315`）并归档落主。本计划依据 [AGE 后 M2 3D 架构设计](../../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../../design/autographics/age-3d-enhancement-roadmap.md)，承接已归档落主的 [PLAN-163](163-age-w1-1-procedural-geometry-instancing-and-math3d.md)（`W1-1`），采用“**两份协同 Plan 模式**”由 `auto-ui` 同组统筹 **`auto-lang`（`age3d.lighting-env.v1` 共同 Schema 与 AV 求值增量）** 与 **`auto-ui`（多类型光源 + Preetham Sky + 解析程序化 IBL + Fog/HeightFog GGX 管线 + 宿主接线）**；配套 r187 官方示例复刻由 [age-examples/PLAN-034](../../../age-examples/docs/plans/034-age-w1-2-threejs-lighting-and-environment-examples.md) 承接。

## 1. 目标

在 `W1-1` 程序化几何与 GPU 实例化之上，补齐无需外部 HDR / `.glb` 美术资源即可获得真实空间光影与大气层次的 `W1-2` 能力包（`IF-AGE-GFX-AV/W1-2`）：

1. **多类型光源**：`hemisphereLight`（`0..=1`）、`directionalLight`（`0..=4`）、`pointLight`（`0..=16`，Three.js 物理窗函数衰减）与 `spotLight`（`0..=8`，锥角 `angle` + 半影 `penumbra` 平滑衰减）。
2. **大气与环境光照明（`sky3d` + `envLight`）**：全屏三顶点 Preetham/Hosek 式程序化天空（`sun_direction`、`turbidity`、`rayleigh`、`mie_coefficient`、`mie_directional_g`、`exposure`），及零外部 HDR 的解析程序化 IBL 环境反射（`"room"` 柔光箱、`"sky"` 天空半球反射、`"studio"` 三点工作室穹顶）。
3. **距离与高度雾（`fog3d`）**：支持 `"linear"`、`"exp2"` 与 `"height"` 三种雾效模式，并对 3D 表面与天空地平线统一调制。
4. **相机与 PBR 表面属性**：可选 `camera3d`（`eye` / `target` / `fov`），并在 `primitive3d` / `instancedMesh` 上增量支持可选 `metallic`、`roughness`、`emissive` 属性（保持 W1-1 旧场景与 M2 `age3d.opaque-pbr.v1` / `PLAN-100`..`102` 零回归）。

**非目标**：不包含 `W1-3` 法线贴图/`transparent`/混合排序/HDR Bloom、AC/A2R 三端对齐或轨道 B 社区 AI 游戏复刻（留待 Wave 1 收口门）。

## 2. 架构方案

`age3d.lighting-env.v1`（与 `age3d.procedural-instancing.v1` 协同）：

- **`auto-lang` 共同前门与 AV**：
  - `crates/core/src/source/age_resources.rs`：新增 `CAP_AGE3D_LIGHTING_ENV = "age3d.lighting-env.v1"`、光源预算上限与 8 类 scene row 属性定义。
  - `crates/core/src/source/age_package/lighting_env.rs`：校验 `hemisphereLight`、`directionalLight`（`lighting-env` 下独立于 `pbrMaterial` 使用）、`pointLight`、`spotLight`、`sky3d`、`envLight`、`fog3d`、`camera3d`，并放行 `primitive3d`/`instancedMesh` 可选 `metallic`/`roughness`/`emissive`。
  - `crates/av/src/age_package/lighting_env.rs`：`observe_lighting_env` 复合 `observe_procedural_instancing` 与全部光照/天空/IBL/雾/相机/材质表达式（支持随 `model` + `on` 动态演化）。
- **`auto-ui` 中立 GPU 管线与宿主驱动**：
  - `crates/autographics-prototype/src/render3d/{lighting_env.rs,lighting_env.wgsl,sky.wgsl}`：`112B` 每实例缓冲 + GGX Cook-Torrance PBR + 4/16/8 多类型灯 + 程序化 IBL + Fog/HeightFog + 全屏 `inv_view_proj` 天空三角形；严格设备代次、`lighting_env_revision` 与 `clear_lighting_env()` 缓冲回收。
  - `crates/age-ace-session/src/age_session_core.rs`：`AgeSession::open_lighting_env_modules`。
  - `crates/autographics-auto-driver/src/lighting_env_scene.rs` & `bin/age-scene-player.rs`：`LightingEnvSession` 与 `--lighting-env` CLI（传 `--ac-*`/`--a2r-*` 返回 `lighting-env.backend-unsupported`）。

## 3. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `age3d.lighting-env.v1` 共同 Schema、预算/域拒绝与 `model`/`on` 动态求值闭合，`PLAN-100`/`101`/`163` 零回归 | T-02/T-03 |
| AC-02 | work | GPU 实测半球光、方向光、点光衰减、聚光锥角、Preetham Sky、IBL 金属/粗糙度响应与 Linear/Exp2/Height 雾均与 CPU 解析公式吻合 `<= 3/255` | T-04/T-05 |
| AC-03 | work | 20 轮生命周期、坏值拒绝保旧与 `clear_lighting_env()` 零残留通过，`LightingEnvSession` 与 `age-scene-player --lighting-env` 端到端闭合 | T-05/T-06 |
| AC-04 | work | 沉淀 `lighting-sky-ibl-and-fog.md` 与 `age-lighting-env-av.md` 双规范，工作树零警告提交 | T-07 |
| AC-05 | review | 独立只读复审通过，全部定向/回归测试于同一树重建全绿 | T-08 |
| AC-06 | merge | `ff-only` 合入双仓 `master`、落主复测全绿、归档本 Plan 并清理工作树/分支 | T-09/T-10 |

## 4. 实施步骤

| T | owner_stage | 前置 | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|---|
| T-01 | work | 用户指令推进 W1-2 | 起草 `PLAN-164` / `age-examples/PLAN-034`，建立 `ui-164` 双仓兄弟工作树 | AC-01 | [x] |
| T-02 | work | T-01 | `auto-lang` 核心 Schema 扩展与 `age_package/lighting_env.rs` 校验实现 | AC-01 | [x] |
| T-03 | work | T-02 | `auto-lang` AV 观察器 `observe_lighting_env` 与 `plan164_` 一致性/回归测试通过 | AC-01 | [x] |
| T-04 | work | T-03 | `auto-ui` `LightingEnvGpu` + `lighting_env.wgsl` + `sky.wgsl` + `pipeline.rs`/`surface_runtime.rs` 接线 | AC-02 | [x] |
| T-05 | work | T-04 | `plan164_lighting_env` GPU 解析对比、负控/生命周期测试及 `plan100/101/163` 回归通过 | AC-02/AC-03 | [x] |
| T-06 | work | T-05 | `open_lighting_env_modules`、`LightingEnvSession`、`--lighting-env` CLI 与 `plan164_w1_2` E2E 通过 | AC-03 | [x] |
| T-07 | work | T-06 | 撰写 `SD-W12-01` / `SD-W12-02` 规范并在两工作树干净提交 `plan-ui-164-dev` | AC-04 | [x] |
| T-08 | review | T-07 | 停写工作树并由独立只读 `research` 子代理复审全部代码、规范与回归门 | AC-05 | [x] |
| T-09 | merge | T-08 pass | `ff-only` 合入 `auto-lang` / `auto-ui` `master` 并在主仓复测通过 | AC-06 | [x] |
| T-10 | merge | T-09 | 更新 `PLAN-164` 归档至 `archive/`、同步索引与 `PLAN-034` 链接并清理工作树与分支 | AC-06 | [x] |

## 5. 复审与交接记录

- **2026-12-10 `stage: work` / `T-01`**：完成 `PLAN-164` 与协同 `age-examples/PLAN-034` 起草取号并创建兄弟工作树 `D:\autostack\.wt\ui-164\{auto-lang,auto-ui}`。
- **2026-12-10 `stage: work` / `T-02..T-07`**：
  - `auto-lang`（`ace-av --test conformance`）：`plan164_` **2/2 passed**、`plan163_` **5/5 passed**、`plan101_opaque_pbr` **2/2 passed**、`plan100_scene_asset` **2/2 passed**（工作树 touched/new 文件零警告）。
  - `auto-ui`（`autographics-prototype`）：`plan164_lighting_env` **5/5 passed**、`plan163_procedural_instancing` **4/4 passed**、`plan100_asset` **1/1 passed**、`plan101_pbr` **3/3 passed**、`render3d::procedural::tests` **3/3 passed**（零警告）。
  - `auto-ui`（`autographics-auto-driver`）：`plan164_w1_2` **2/2 passed**、`plan163_w1_1` **3/3 passed**、`plan100_asset` **6/6 passed**、`plan101_pbr` **3/3 passed**（touched/new 文件零警告，生产 Rust 代码零 `.unwrap()`）。
  - 规范交付：`auto-ui/docs/specs/auto-graphics/lighting-sky-ibl-and-fog.md`（`SD-W12-01`）与 `auto-lang/docs/specs/ace-migration/age-lighting-env-av.md`（`SD-W12-02`）。
- **2026-12-10 `stage: review` / `T-08`**：独立只读 `research` 子代理（`Independent PLAN-164 Reviewer`，会话 `26d551be-1a2d-4b44-b815-fce0e99af5ca`）逐项核验 `AC-01..AC-05` 并重跑定向/回归测试全绿，判定 **`approved`**；同步采纳其文档细节建议修订 `SD-W12-02`（`envLight.kind` 默认 `"room"` 与诊断码 `source.age.lighting-value`）。
- **2026-12-10 `stage: merge` / `T-09..T-10`**：
  - 将 `plan-ui-164-dev` 变基当前 `master` 并 `--ff-only` 合入双仓主干：**`auto-lang` `db9d8718e4`**、**`auto-ui` `af914315`**。
  - 主仓落主直接复测全绿：`ace-av plan164_` **2/2**（`0.32s`）、`autographics-prototype plan164_lighting_env` **5/5**（`3.99s`）、`autographics-auto-driver plan164_w1_2` **2/2**（`8.99s`）。
  - 归档本计划至 `docs/plans/archive/164-age-w1-2-lighting-sky-ibl-and-fog.md`，同步 `README.md`、路线图 §4.3 与 `age-examples/PLAN-034` 链接，并清理双仓工作树与临时分支。
