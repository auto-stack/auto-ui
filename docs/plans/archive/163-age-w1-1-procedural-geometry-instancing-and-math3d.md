---
plan_id: PLAN-163
status: archived
feature_name: AGE W1-1 程序化几何原语、GPU 实例化与 3D 数学前置 AV 扩展
author: [Antigravity]
created_at: 2026-12-09
updated_at: 2026-12-10
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-100, auto-ui/PLAN-101, age-examples/PLAN-031]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/procedural-geometry-and-instancing.md, auto-lang/docs/specs/ace-migration/age-math3d-and-instancing-av.md]
touched_goals: [GOAL-008]
---

# PLAN-163：AGE W1-1 程序化几何原语、GPU 实例化与 3D 数学前置 AV 扩展

## 0. 变更摘要

2026-12-09 首版执行合同，`drafting` / `0/10`。本计划仅规划，尚未创建工作树、修改源码/资产、运行编译或启动实施。

依据 [AGE 后 M2 3D 架构设计](../../design/autographics/age-3d-threejs-wgpu-architecture.md) 与 [AGE 后 M2 3D 能力增强路线图](../../design/autographics/age-3d-enhancement-roadmap.md) 的 Wave 1 启动决议，采用 **“两份协同 Plan 模式”**：本计划由 `auto-ui` 同组统筹 **`auto-lang`（3D 数学前置 + 共同 Schema/AV 端口）** 与 **`auto-ui`（7 种程序化几何原语 + GPU `InstancedMesh` 管线 + 宿主接线）**，不单独在 `auto-lang` 另立 Plan（沿用 [PLAN-100 r2](../archived/100-age-m2-scene-assets-and-material-import.md) 同组双仓模式）；配套示例复刻由 [age-examples/PLAN-033](../../../../age-examples/docs/plans/033-age-w1-1-threejs-geometry-and-instancing-examples.md) 承接。

## 1. 目标

在 AGE M2 已交基线（[age-m2-acceptance.md](../../../../age-examples/docs/specs/auto-graphics/age-m2-acceptance.md)）之上，打通 **零外部 `.glb` 资产即可生成并高效批量绘制 3D 场景** 的 `W1-1` 中立实现与 AV 作者链路：

1. **纯 Auto 3D 数学标准库前置**：基于现有 `auto-lang/stdlib/ace/age/math.at` 补充 `Vec3`、`Quat`、`Mat4`、`lerp`、`clamp` 与 TRS 合成运算，确保 AV / AC / A2R 三端语义一致。
2. **7 种程序化几何原语（`primitive3d`）**：为 `view-3d` 提供 `box`、`sphere`、`cylinder`、`cone`、`capsule`、`plane`、`torus`（及后续可扩展自定义三角形顶点接口）的确定性拓扑、单位法线与标准 UV0。
3. **GPU 实例化渲染（`instancedMesh`）**：支持共享几何体的单批 GPU Instancing（逐实例 `Mat4` 变换 + 线性 RGB 颜色 + 动态帧内更新 + 版本化实例预算），显著降低 DrawCall 并暴露可观测渲染计数。
4. **交付边界**：本包交中立公共实现 + AV 作者切片（`IF-AGE-GFX-AV/W1-1`）并完成独立复审归档，供 `age-examples/PLAN-033` 消费；AC 与 A2R 三端统一留待 Wave 1 收口门补齐。

**非目标**：不包含 `W1-2` 多类型光源/Sky/IBL/Fog、`W1-3` 透明混合/法线贴图/HDR+ToneMapping+Bloom、骨骼蒙皮/粒子/物理引擎（`rapier3d`）、3DGS（`splat3d`），也不在本包内提前跑 AC / A2R 整波收口。

## 2. 架构方案

普通 Auto `node` / `view-3d` / `math3d` 源码 → `auto-lang` 共同 Schema / CST 原 span / 共享类型与唯一 verify → 受检 AV 求值与宿主端口 → `auto-ui` 中立 `render3d`（程序化几何生成 + GPU Instancing 缓冲与单批绘制） → 统一 `wgpu` Surface / `age-scene-player` 渲染输出与像素/DrawCall 观测。

不另建第二套渲染器、场景 JSON 格式或 JS 命令式兼容层；不修改 M1 / M2 既有 `MAX_INSTANCES = 512` 旧路径行为。

## 3. 技术栈

* **`auto-lang`（同组前置/端口）**：
  * [stdlib/ace/age/math.at](../../../../auto-lang/stdlib/ace/age/math.at)（既有标量数学）→ 新增同组 `stdlib/ace/age/math3d.at`
  * `crates/core/src/source/age_package.rs` & `crates/av/src/age_package.rs`（共同 Schema、`primitive3d` / `instancedMesh` 节点投影与 AV 求值）
* **`auto-ui`（主实施）**：
  * `crates/autographics-prototype/src/render3d/{procedural,pipeline,pbr,pbr.wgsl}.rs`
  * `crates/autographics-auto-driver/src/{scene_asset.rs,bin/age-scene-player.rs}` & `crates/age-ace-session/src/`
* **底层锁定依赖**：沿用现仓 `wgpu`、`glam`、`iced` 版本（T-01 冻结实际 `Cargo.lock` 身份，不私自升级图形后端）。

## 4. 需求分析与背景调查

### 4.1 三仓基线身份（2026-12-09 实查）

* `auto-ui`: `b82cfce496`（`master`）
* `auto-lang`: `3d184d7421`
* `age-examples`: `68e9091787`（`master`，含 [age-m2-acceptance.md](../../../age-examples/docs/specs/auto-graphics/age-m2-acceptance.md) `93b9f90e85720475bd47c7e15357167a1a49f321`）

### 4.2 既有源码现状核查

1. **`auto-lang` 3D 数学现状**：[stdlib/ace/age/math.at](../../../../auto-lang/stdlib/ace/age/math.at) 仅含标量 `sin`、`cos`、`atan2`、`sqrt`、`floor`、`pow`、`ln`、`exp`（pure Auto `f32` 实现），缺少 `Vec3`、`Quat`、`Mat4`、`lerp`、`clamp` 及 TRS 矩阵构造，导致复杂 3D 实例变换必须在宿主/Rust 侧硬编码。
2. **`auto-ui` 程序化几何现状**：`crates/autographics-prototype/src/render3d/procedural.rs` 目前仅服务于冻结的 Squash 场景（`ground_mesh()` 与 `cylinder_mesh()`，且 `MeshData` 当前无 `uv0` 字段），缺少通用 `box`/`sphere`/`cylinder`/`cone`/`capsule`/`plane`/`torus` 参数化生成与标准 UV0。
3. **`auto-ui` 实例化现状**：`crates/autographics-prototype/src/render3d/pipeline.rs` 当前 `MAX_INSTANCES: usize = 512`，以逐个 `MeshInstance` uniform/draw 提交为主，未提供面向大批量同构几何（1,000–16,384 实例）的 GPU Instance Buffer 单批 `draw_indexed(..., 0..instance_count)` 管线及 `DrawCall` 统计观测口。
4. **复用既有合同**：直接复用 [PLAN-100](../archived/100-age-m2-scene-assets-and-material-import.md)（`SceneAssetSession`、`MeshStore` staged/pin 生命周期与设备代次隔离）和 [PLAN-101](../archived/101-age-m2-opaque-pbr-and-multi-light.md)（`age3d.opaque-pbr.v1` 着色与光照）。

## 5. 详细设计

### 5.1 纯 Auto 3D 数学前置（`auto-lang/stdlib/ace/age/math3d.at`）

基于 `math.at` 的 pure Auto `f32` 约定，新增或导出纯 Auto 模块 `math3d.at`（AV / AC / A2R 共享同一份源码语义）：

* **标量辅助**：`clamp(x, min_v, max_v)`、`lerp(a, b, t)`、`deg_to_rad(deg)`。
* **`Vec3`**：`vec3(x, y, z)`、`add`、`sub`、`scale`、`dot`、`cross`、`length_sq`、`length`、`normalize_or_zero`、`lerp`。
* **`Quat`**：`quat_identity()`、`quat_from_axis_angle(axis, rad)`、`quat_from_euler_xyz(rx, ry, rz)`、`quat_mul(a, b)`、`quat_normalize_or_zero(q)`、`quat_slerp(a, b, t)`。
* **`Mat4`**（列主序 16 分量或封装结构体，与 `glam::Mat4` / WGSL `mat4x4<f32>` 对齐）：`mat4_identity()`、`mat4_from_trs(pos, rot_quat, scale)`、`mat4_mul(a, b)`、`mat4_transform_point(m, p)`。
* **边界约定**：零向量归一化返回零向量不除零 panic；非有限值在提交渲染候选阶段被宿主/渲染器明确拒绝。

### 5.2 版本化 Profile `age3d.procedural-instancing.v1` 与作者接口

新增显式配置 `age3d.procedural-instancing.v1`，不改动 `age3d.scene-asset.v1` / `age3d.opaque-pbr.v1` 旧路径行为：

1. **程序化几何节点 `primitive3d`**：
   * 支持 `kind`: `"box"` | `"sphere"` | `"cylinder"` | `"cone"` | `"capsule"` | `"plane"` | `"torus"`。
   * 提供开箱即用合理默认参数（单位尺寸/半径、默认合理分段数，如球体 `24×16`、圆柱/圆锥 `24`、圆环 `24×16`），并支持可选参数覆写（尺寸/半径/高度/分段数）。
   * 支持 `position`、`rotation`（欧拉或四元数）、`scale`、`color`（线性 RGB）、可选 `pbr` 材质或 UV 测试纹理绑定。
   * 全部原语统一生成 **右手系逆时针（CCW）绕序三角形、单位外法线与 `[0, 1]` 标准 UV0**。
2. **GPU 实例化节点 `instancedMesh`**：
   * 绑定一个基础几何体（任意 `primitive3d` 定义，或受检 `model3d` 静态网格）。
   * 声明 `count: int` 与实例变换/颜色数据入口（支持在 `on { Life.Tick(dt) -> ... }` 中通过 `math3d` 计算并动态更新每实例 `Mat4` / TRS 与线性 RGB 颜色）。
   * **版本化预算域**：默认单批 `instancedMesh` 支持 `1 <= count <= 16384`；单个 Surface 总活实例预算 `<= 65536`；分段数上限 `<= 256`（防止 AI 误传百万分段卡死 CPU 生成）。越界或非有限矩阵在提交阶段具名拒绝并保留 last-good 画面。

### 5.3 GPU 实例化渲染管线（`wgpu`）

* 在 `crates/autographics-prototype/src/render3d/` 扩展 Instancing 数据与管线：
  * 实例缓冲包含 `model: mat4x4<f32>`、`normal_mat`（或 3×3 逆转置列向量）与 `instance_color: vec4<f32>`；
  * 底层顶点/索引缓冲按原语签名/参数键（content key）缓存在 `MeshStore` 中实现每设备共享，动态帧仅通过 `queue.write_buffer` 增量刷新实例缓冲，**不重建几何体**；
  * 使用单次 `render_pass.draw_indexed(0..index_count, 0, 0..instance_count)` 完成整批绘制；
  * 在渲染统计结构（`RenderStats` / `Frame witness`）暴露 `draw_calls` 与 `active_instances` 计数，供 `age-scene-player` 与测试直接断言 `1` 次 DrawCall vs `N` 次逐节点 DrawCall 的差异。
* 生命周期与恢复沿用 `PLAN-100/101` 纪律：候选暂存（staged）→ 全量合法后替换当前表面；坏原语/NaN 矩阵/超预算/旧代候选拒绝并保旧；设备重建与最后实例销毁释放 GPU 缓冲。

### 5.4 交付边界与交接（`IF-AGE-GFX-AV/W1-1`）

* 本计划交付 `auto-lang`（`math3d.at` + Schema/AV 端口）与 `auto-ui`（中立 `render3d` + AV `driver`/`age-scene-player` 切片）并完成双仓独立复审、合入、Spec 沉淀与归档。
* 交付输出正式交接 `IF-AGE-GFX-AV/W1-1`（含 Schema 版本、`math3d` 接口、原语/实例化 ABI、预算表、渲染统计输出与已知未交项），供 [age-examples/PLAN-033](../../../../age-examples/docs/plans/033-age-w1-1-threejs-geometry-and-instancing-examples.md) 消费；AC / A2R 后端补齐留待 Wave 1 收口门统一安排。

### 5.5 规范增量

| delta_id | add/modify/retire | target | before/after rule | rationale | AC |
|---|---|---|---|---|---|
| SD-W11-01 | add（拟议） | `docs/specs/auto-graphics/procedural-geometry-and-instancing.md` | 沉淀 `age3d.procedural-instancing.v1` 原语拓扑/UV 规则、GPU Instancing 缓冲与预算、错误拒绝/恢复与 DrawCall 观测边界 | 固化 W1-1 公共引擎合同，不与 W1-2/3 混杂 | AC-01..06 |
| SD-W11-02 | add（拟议） | `auto-lang/docs/specs/ace-migration/age-math3d-and-instancing-av.md` | 沉淀 `stdlib/ace/age/math3d.at` 公开签名、`primitive3d` / `instancedMesh` Schema 槽位与 AV 投影身份 | 保证语言侧 `math3d` 与 AV 端口独立可查 | AC-01..03 |

## 6. 测试设计

* **`auto-lang` 定向测试**：`cargo test --offline --locked -p ace-av --test conformance plan163_` — 验证 `math3d.at` 向量/四元数/矩阵正反例（与独立 `f64` 参考实现误差在 `f32` 容差内）、`primitive3d` 与 `instancedMesh` 的 Schema 校验、原 span 错误定位与 AV 求值。
* **`auto-ui` 原型测试**：新增 `crates/autographics-prototype/tests/plan163_procedural_instancing.rs`：
  * `V-PRIM-GEOM`：7 种原语拓扑闭合、单位法线方向、UV0 `[0,1]` 范围、绕序及各自独立 GPU 渲染像素 ROI；
  * `V-INST-DRAW`：`1,024` 与 `4,096` 实例单批绘制，校验 `draw_calls == 1`、逐实例矩阵平移/旋转/缩放及颜色独立 GPU ROI；
  * `V-INST-DYN`：连续多帧动态更新实例矩阵与颜色，验证几何顶点上传计数保持为 1 次不增长；
  * `V-ADMIT-LIFE`：未知原语、超分段/超 `16384` 实例预算、NaN/Inf 矩阵拒绝并保持 last-good，及 20 轮创建/销毁/resize/设备代次恢复。
* **`auto-ui` 驱动端到端测试**：新增 `crates/autographics-auto-driver/tests/plan163_w1_1.rs` 与 `age-scene-player --instancing`（或自动识别 profile）真实 AV 工程烟雾测试 + `V-PARITY`/错误恢复测试，同时回归既有 `plan100_asset`、`plan101_pbr` 确保零退化。

## 7. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | 三仓基线、SDK/ABI 与 `math3d` / `primitive3d` / `instancedMesh` 接口冻结且无循环依赖 | T-01/T-02 |
| AC-02 | work | `math3d.at` 与 7 种程序化几何原语（含法线与 UV0）通过独立数值与 GPU 像素 Oracle | T-02/T-03/T-06 |
| AC-03 | work | GPU `InstancedMesh` 实现 `>= 1024` 实例单批 `draw_calls == 1`、动态每帧更新不重传网格且 ROI 正确 | T-04/T-06 |
| AC-04 | work | 共同 Schema / AV 真实投影可用，改 Auto 源码改变画面/实例行为，无手工旧 AST fallback | T-05/T-06 |
| AC-05 | work | 超预算/非法几何/NaN 矩阵均具名拒并保 last-good，20 轮生命周期与既有 `plan100`/`plan101` 零回归 | T-06 |
| AC-06 | work | 受影响双仓用例全绿、格式检查与零新增 warning、输出 `IF-AGE-GFX-AV/W1-1` 交接清单 | T-07 |
| AC-07 | review | 独立上下文/同树停写复审重建全部 AC、负控与 Spec 增量通过 | T-08 |
| AC-08 | merge | 双仓正式合入、Spec 落盘、Plan 归档与工作树/artifacts 清理完成 | T-09/T-10 |

## 8. 实施步骤

| T-01 | work | 用户授权开工 | 建立同组双仓唯一工作树，冻结实际源码/SDK 基线与 `age3d.procedural-instancing.v1` 接口草案 | AC-01 | [x] |
| T-02 | work | T-01 | 在 `auto-lang/stdlib/ace/age/math3d.at` 实现 `Vec3`/`Quat`/`Mat4`/`lerp`/`clamp` 并建立独立数值参考 Oracle | AC-01/02 | [x] |
| T-03 | work | T-01 | 在 `auto-ui/crates/autographics-prototype/src/render3d/procedural.rs` 实现 7 种标准原语与 UV0 生成及拓扑单测 | AC-02 | [x] |
| T-04 | work | T-03 | 在 `render3d/{pipeline,instancing,instancing.wgsl}.rs` 实现 GPU `InstancedMesh` 缓冲、单批绘制与 `DrawCall` 统计 | AC-03/05 | [x] |
| T-05 | work | T-02/03/04 | 在 `auto-lang` Schema/AV 与 `autographics-auto-driver` 接通 `primitive3d` / `instancedMesh` 投影与 `age-scene-player` 入口 | AC-04 | [x] |
| T-06 | work | T-05 | 运行 `plan163` 全套原型、AV、GPU、动态更新、反控恢复及 `plan100`/`plan101` 回归测试，记录精确耗时与数据 | AC-02..05 | [x] |
| T-07 | work | T-06 | 冻结双仓候选 SHA、完成格式化/warning 检查、产出 `IF-AGE-GFX-AV/W1-1` 交接清单与两份 Spec 草案 | AC-06 | [x] |
| T-08 | review | T-07 | 同树停写独立复审全部 AC、源码、GPU 实测与反控边界；有发现回 work 修复 | AC-07 | [x] |
| T-09 | merge | T-08 pass | 双仓 `ff-only` 合入主线、沉淀两份 canonical Spec、更新 Plan 状态与归档 | AC-08 | [x] |
| T-10 | merge | T-09 | 证据折入本 Plan、清理双仓工作树/分支与 `plan-artifacts/plan-163` scope | AC-08 | [x] |

预定同组工作树：`D:/autostack/.wt/ui-163/{auto-ui,auto-lang}`（分支 `codex/plan-ui-163-dev`）；材料登记目录：`D:/autostack/plan-artifacts/plan-163/{auto-ui,auto-lang}/`（均未创建）。

## 9. 风险与应对

* **`math3d.at` 在 AV 求值性能**：纯 Auto 循环计算 `1000+` 实例 `Mat4` 若全量在 AV 解释执行可能触及单回调耗时边界 → T-02/T-05 阶段先测实际千级实例 `Mat4` 求值耗时；必要时为 `Mat4`/`Quat` 高频运算提供受检宿主机内建快路径（保持 AV/AC/A2R 逐位/同语义对齐）。
* **实例数量与旧 `MAX_INSTANCES = 512` 耦合**：须确保旧非实例化 `MeshPipeline` 逻辑与新 `InstancedMesh` 批处理严格隔离，不改旧 `512` 准入与 M1/M2 行为。

## 10. 复审与交接记录

- 2026-12-09 `stage: new` / `PLAN-163 r1` / `drafting 0/10`：完成协同计划起草，等待用户授权开工建树；未执行构建或 GPU 测试。
- 2026-12-09 `stage: execution_done` / `PLAN-163` / `work 7/10`（`T-01..T-07` 完成，停在 `T-08` 独立复审门前）：
  - **工作树与候选提交（分支 `plan-ui-163-dev`）**：
    - `auto-lang`（`D:/autostack/.wt/ui-163/auto-lang`，基线 `35f3a27aea`）：候选提交 `ca3acf5ed48de1dc6c5bcd2d15754d9ef0d324de`（`feat(age): add std::age_math3d and age3d.procedural-instancing.v1 AV projection (PLAN-163)`，12 files changed）。
    - `auto-ui`（`D:/autostack/.wt/ui-163/auto-ui`，基线 `3a8af9ad`）：候选提交 `d8d76d8ea8982ca9a5812219b93edced4f529e98`（`feat(age-3d): add procedural primitives, GPU InstancedMesh, driver & scene player (PLAN-163)`，15 files changed）。
  - **Spec 草案（工作树内）**：
    - `SD-W11-01`：`D:/autostack/.wt/ui-163/auto-ui/docs/specs/auto-graphics/procedural-geometry-and-instancing.md`
    - `SD-W11-02`：`D:/autostack/.wt/ui-163/auto-lang/docs/specs/ace-migration/age-math3d-and-instancing-av.md`
  - **实测验证结果（`$env:RUSTC_WRAPPER=""`、`--offline`、`--test-threads=1`，涉及改动文件零新增 warning，`git diff --check` 双仓通过）**：
    - `auto-lang` `ace-av --test conformance plan163_`：**5/5 PASS**（`1.38s`；1,000 实例单次 MIR 批求值耗时 **581.02 ms**）；回归 `plan100_scene_asset` **2/2 PASS**（`0.05s`）、`plan101_opaque_pbr` **2/2 PASS**（`0.20s`）。
    - `auto-ui` `autographics-prototype --test plan163_procedural_instancing`：**4/4 PASS**（`4.59s`，含 `V-PRIM-GEOM` 7 原语拓扑/UV0/GPU、`V-INST-DRAW` 1024/4096 单批 `draw_calls == 1`、`V-INST-DYN` 60 帧零重传、`V-ADMIT-LIFE` 拒绝保旧与 20 轮生命周期）；回归 `plan100_asset` **1/1 PASS**（`1.98s`）、`plan101_pbr` **3/3 PASS**（`2.22s`）；早先 `render3d::procedural::tests` 单测 **3/3 PASS**。
    - `auto-ui` `autographics-auto-driver --test plan163_w1_1`：**3/3 PASS**（`8.28s`，含多模块 `.at` → ACE/AV → 1024 实例 + 1 原语 GPU 读回、动态 `advance` 零网格重传、反控保旧及 `age-scene-player --instancing --tick 0.25 --stats-json` 实测 `{"draw_calls":1,"instances":256,"mesh_uploads":1}`）；回归 `plan100_asset` **6/6 PASS**（`2.08s`）、`plan101_pbr` **3/3 PASS**（`3.60s`）。
  - **`IF-AGE-GFX-AV/W1-1` 交接清单**：
    - Capability：`age3d.procedural-instancing.v1`（与既有 `age3d.scene-asset.v1` / `age3d.opaque-pbr.v1` / `MAX_INSTANCES = 512` 隔离）。
    - 语言数学口：`std::age_math3d`（隐式 `math3d` 或 `use std.age_math3d.*` / `instancedMesh` 自动嫁接），提供 `Vec3` / `Quat` / `Mat4`（列主序）、`clamp` / `lerp` / `deg_to_rad`、`mat4_from_trs` / `quat_slerp`（短弧）/ `vec3_normalize_or_zero` 等。
    - AV 接口：`ace_av::age_package::{observe_procedural_instancing, procedural_instancing_limits}`（单批驱动循环，单次 `execute_value_module`）；预算 `MAX_INSTANCED_BATCH = 16_384`、`MAX_SURFACE_INSTANCES = 65_536`、`MAX_PRIMITIVE_SEGMENTS = 256`。
    - CLI & 统计：`age-scene-player <dir> <out.png> --instancing [--tick SECONDS|--step SECONDS|--send EVENT|--stats-json PATH]`，输出 `draw_calls` / `instances` / `mesh_uploads`。
    - 已知边界：本切片覆盖中立引擎实现与 AV 作者运行；AC / A2R 三端对齐留待 Wave 1 收口门处理（`--instancing` 下使用 `--ac-*` / `--a2r-*` 返回 `instancing.backend-unsupported`）。
- 2026-12-10 `stage: review -> archived` / `PLAN-163` / `10/10`（`T-08..T-10` 完成）：
  - **`T-08` 独立只读复审与整改**：独立评审最初返回 `NEEDS_FIX`（2 Blocking：`SD-W11-02` 列出的 `vec3_neg` / `mat4_from_translation` / `mat4_from_scale` 缺失、`clear_instancing()` 未递增 `instanced_revision` 导致 `SurfaceRuntime` 跳过清屏重绘；5 Minor + 3 Note：`InstancedGpu::render()` 按实际切片校验总预算、`render_instanced` 与 `set_instanced_frame` 补齐设备代次守卫、`observe_procedural_instancing` 前置累计 `MAX_SURFACE_INSTANCES = 65_536` 检查、移除 `pipeline.rs`/`age-scene-player.rs` 非测试 `.unwrap()`、补齐 `build_capsule` UV0 钳位 / `torus.segments` 回退 / Spec 精确措辞、增补 `+Inf`/`NaN`/`> 65_536`/`clear_instancing()` 重绘/`--instancing --ac-modules` 负控测试）。全部问题于工作树修复提交并经 rebase（合入主线最新 Plan 1317 变更后）逐一验证关闭。
  - **Rebase 后最终实测全绿（`$env:RUSTC_WRAPPER=""`、`--offline`、`--test-threads=1`）**：
    - `auto-lang`（`ace-av --test conformance`）：`plan163_` **5/5 PASS**（`3.27s`，1,000 实例批求值 **581.57 ms**）；`plan100_scene_asset` **2/2 PASS**（`0.05s`）；`plan101_opaque_pbr` **2/2 PASS**（`0.20s`）。
    - `auto-ui`（`autographics-prototype`）：`--lib render3d::procedural::tests` **3/3 PASS**（`0.00s`）；`--test plan163_procedural_instancing` **4/4 PASS**（`2.78s`）；`--test plan100_asset --test plan101_pbr` **1/1 + 3/3 PASS**（`1.00s` / `1.14s`）。
    - `auto-ui`（`autographics-auto-driver`）：`--test plan163_w1_1` **3/3 PASS**（`7.14s`）；`--test plan100_asset --test plan101_pbr` **6/6 + 3/3 PASS**（`1.87s` / `3.35s`）。
  - **`T-09` / `T-10` 正式合入与归档**：
    - `auto-lang` `master` fast-forward 合入：`306a82d9a1612314d580cb7c6a9cf8cc47b89dbb`（含规范 [age-math3d-and-instancing-av.md](../../../../auto-lang/docs/specs/ace-migration/age-math3d-and-instancing-av.md)）。
    - `auto-ui` `master` fast-forward 合入：`e86257d92a1c54aee64b591b412425cfeff71a01`（含规范 [procedural-geometry-and-instancing.md](../../specs/auto-graphics/procedural-geometry-and-instancing.md)）。
    - 双仓工作树与本地 `plan-ui-163-dev` 分支已清理，本 Plan 移至 `docs/plans/archive/`，可供 [age-examples/PLAN-033](../../../../age-examples/docs/plans/033-age-w1-1-threejs-geometry-and-instancing-examples.md) 正式消费。
