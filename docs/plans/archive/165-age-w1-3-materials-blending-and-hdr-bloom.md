---
plan_id: PLAN-165
status: archived
feature_name: AGE W1-3 PBR 贴图扩展、透明混合排序与 HDR Bloom 后处理 AV 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-164, age-examples/PLAN-034]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/materials-blending-and-hdr-bloom.md, auto-lang/docs/specs/ace-migration/age-materials-postfx-av.md]
touched_goals: [GOAL-008]
---

# PLAN-165：AGE W1-3 PBR 贴图扩展、透明混合排序与 HDR Bloom 后处理 AV 扩展

## 0. 变更摘要

2026-12-10 完成全部 `10/10` 步骤、独立复审（`pass`）并已归档落主（`auto-lang` `0f5dacd52f`、`auto-ui` `edc21f24`）。本计划承接已归档落主的 [PLAN-164](archive/164-age-w1-2-lighting-sky-ibl-and-fog.md)（`W1-2`）与 [age-examples/PLAN-034](../../../age-examples/docs/plans/archived/034-age-w1-2-threejs-lighting-and-environment-examples.md)，继续采用“**两份协同 Plan 模式**”由 `auto-ui` 同组统筹 **`auto-lang`（`age3d.materials-postfx.v1` 共同 Schema 与 AV 求值增量）** 与 **`auto-ui`（多贴图 PBR + 透明前后排序 + HDR Bloom & ToneMapping 后处理管线）**；配套 5 个 r187 官方示例复刻由 [age-examples/PLAN-035](../../../age-examples/docs/plans/035-age-w1-3-threejs-materials-and-postfx-examples.md) 承接。

## 1. 目标

在 `W1-2` 光影与大气基础之上，完成 Wave 1 最后一批引擎视觉能力增强（`IF-AGE-GFX-AV/W1-3`）：

1. **完整 PBR 贴图通道**：在 `primitive3d` 与 `instancedMesh` 上支持可选 `albedo_map`、`normal_map`、`roughness_map`、`metallic_map`、`emissive_map`（相对路径离线 PNG，禁止绝对路径与 `..` 逃逸）及 `normal_scale: float`，GPU 着色器实现切线空间法线扰动（屏幕空间导数 TBN）。
2. **Alpha 透明与混合排序**：支持 `opacity: float`（`0..=1`）、`transparent: bool` 与 `blending: "opaque" | "normal" | "additive" | "multiply"`；非不透明批禁用深度写入并按相机距离严格**从后到前（back-to-front）排序**。
3. **HDR + 多级 Bloom + ToneMapping（`postfx3d`）**：新增 `view-3d` 行 `postfx3d`（`0..=1`），支持 `tonemapping`（`"none"` | `"linear"` | `"reinhard"` | `"aces"` | `"agx"`）、`exposure`、`bloom_enabled`、`bloom_threshold`、`bloom_strength`、`bloom_radius`；渲染管线经 `Rgba16Float` HDR 目标与 4 级半分辨率降采/升采 Bloom 合成到展示表面，保持 `W1-1` / `W1-2` / `M2` 在未开启 `postfx3d` 时完全零回归。

**非目标**：不包含 Wave 1 收口门（轨道 B AI 游戏复刻与 AC/A2R 三端补齐，将于本批及 `PLAN-035` 结束后单独收口）。

## 2. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `age3d.materials-postfx.v1` 核心 Schema、能力闸门、预算/域拒绝与 `model`/`on` 响应式求值闭合，`PLAN-100..164` 零回归 | T-02/T-03 |
| AC-02 | work | GPU 实测 `normal_map` + `normal_scale` 凹凸光照、`normal`/`additive`/`multiply` 排序混合、5 种 ToneMapping 曲线与 4 级 Bloom 泛光扩散 | T-04/T-05 |
| AC-03 | work | 20 轮 resize/clear 生命周期、`clear_lighting_env()` 释放全部 HDR/Bloom/贴图缓冲、路径越界拒绝与 `age-scene-player --postfx` E2E 通过 | T-05/T-06 |
| AC-04 | work | 沉淀 `materials-blending-and-hdr-bloom.md` 与 `age-materials-postfx-av.md` 双规范并干净提交工作树 | T-07 |
| AC-05 | review | 独立只读 `research` 子代理复审 `approved`，全部定性与回归测试全绿 | T-08 |
| AC-06 | merge | `--ff-only` 合入双仓 `master`、主仓直接复测通过、归档本 Plan 并清理 `ui-165` 工作树与分支 | T-09/T-10 |

## 3. 实施步骤

| T | owner_stage | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 | work | 起草 `PLAN-165` / `PLAN-035`，更新索引/路线图，创建 `ui-165` 双仓工作树 | AC-01 | [x] |
| T-02 | work | `auto-lang` 核心 Schema 扩展与 `materials_postfx.rs` 静态校验 | AC-01 | [x] |
| T-03 | work | `auto-lang` AV 观察扩展与 `plan165_` 一致性/回归通过 | AC-01 | [x] |
| T-04 | work | `auto-ui` `postfx.rs` / `postfx.wgsl` + `lighting_env` 贴图/混合排序接入 | AC-02 | [x] |
| T-05 | work | `plan165_materials_postfx` GPU 测试与 `plan100..164` 回归全绿 | AC-02/AC-03 | [x] |
| T-06 | work | `open_materials_postfx_modules`、`mount_materials_postfx`、`--postfx` CLI 与 `plan165_w1_3` 通过 | AC-03 | [x] |
| T-07 | work | 撰写 `SD-W13-01` / `SD-W13-02` 规范并干净提交双工作树 | AC-04 | [x] |
| T-08 | review | 停写工作树并由独立只读 `research` 子代理复审代码、规范与回归（`pass`） | AC-05 | [x] |
| T-09 | merge | `--ff-only` 合入 `auto-lang`/`auto-ui` `master` 并在主仓直接复测通过 | AC-06 | [x] |
| T-10 | merge | 归档 `PLAN-165`，更新索引/路线图/`PLAN-035` 链接并清理工作树/分支 | AC-06 | [x] |

已清理工作树 `D:\autostack\.wt\ui-165\{auto-lang,auto-ui}`（分支 `plan-ui-165-dev`）。

## 4. 最终交付与验证收据

- **合入提交**：
  - `auto-lang` `master`: `c3e1abb8a8` + `0f5dacd52f`
  - `auto-ui` `master`: `edc21f24`（`plan-ui-165-dev` rebase 合入）
- **独立复审**：`Independent PLAN-165 Reviewer` 终审 `pass`（修复 `check_map_path` 静态路径穿越防护与 `postfx3d` 默认值对齐规范后二次核验通过，生产代码零 `.unwrap()`/`.expect()`）。
- **工作树与主仓复测（`$env:RUSTC_WRAPPER=""`、`--offline`、`--test-threads=1`）**：
  - `auto-lang` `master` (`ace-av --test conformance plan165_`): **2/2 passed** (`0.13s`)；全套回归 `plan164_` 2/2、`plan163_` 5/5、`plan101_opaque_pbr` 2/2、`plan100_scene_asset` 2/2 passed。
  - `auto-ui` `master` (`autographics-prototype --test plan165_materials_postfx`): **5/5 passed** (`5.47s`)；`plan164_lighting_env` 5/5、`plan163_procedural_instancing` 4/4、`plan100_asset` 1/1、`plan101_pbr` 3/3、`procedural::tests` 3/3 passed。
  - `auto-ui` `master` (`autographics-auto-driver --test plan165_w1_3`): **3/3 passed** (`5.86s`)；`lighting_env_scene::tests` 1/1、`plan164_w1_2` 2/2、`plan163_w1_1` 3/3、`plan100_asset` 6/6、`plan101_pbr` 3/3 passed。
