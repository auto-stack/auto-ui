---
plan_id: PLAN-170
status: archived
feature_name: AGE Wave 1 收口门（一）：W1-1..W1-3 AC / A2R 三端对齐与批函数 ABI 扩展
author: [Antigravity]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 10
total_steps: 10
depends_on: [auto-ui/PLAN-163, auto-ui/PLAN-164, auto-ui/PLAN-165, age-examples/PLAN-035]
supersedes_spec_components: []
new_spec_components: [docs/specs/auto-graphics/w1-three-backend-parity.md, auto-lang/docs/specs/ace-migration/age-w1-ac-a2r-parity.md]
touched_goals: [GOAL-008]
---

# PLAN-170：AGE Wave 1 收口门（一）：W1-1..W1-3 AC / A2R 三端对齐与批函数 ABI 扩展

## 0. 变更摘要

2026-12-10 首版执行合同，`executing` / `1/10`。本计划作为 Wave 1 收口门的上半程（引擎与编译器同源三端补齐），承接已全部归档落主的 [PLAN-163](archive/163-age-w1-1-procedural-geometry-instancing-and-math3d.md)（`W1-1`）、[PLAN-164](archive/164-age-w1-2-lighting-sky-ibl-and-fog.md)（`W1-2`）、[PLAN-165](archive/165-age-w1-3-materials-blending-and-hdr-bloom.md)（`W1-3`），采用协同 Plan 模式由 `auto-ui` 同组统筹 `auto-lang` + `auto-ui` 完成 Wave 1 全部能力的 **AV / AC / A2R 同源三端对齐**；配套轨道 B 旗舰 AI 游戏复刻（`neon_tunnel_runner`）与三端像素/数值总验收由 [age-examples/PLAN-036](../../../age-examples/docs/plans/036-age-w1-closing-gate-track-b-and-three-backend.md) 承接。

## 1. 目标

1. **`auto-lang` 核心事件程序标量 + 批函数导出（`pbr.rs` / `age_component.rs` / `age_package.rs`）**：
   - 将 `event_scene_value_functions` 扩展覆盖全部 `W1-1`/`W1-2`/`W1-3` 的 `Procedural*` / `Lighting*` / `PostFx*` 属性（`Float`、`I32`、`Bool`、`Vec3`、`Color` 字面元组），并兼容无 `model`/`on` 状态的无状态 `view-3d` W1 组件。
   - 新增 `EventBatchValue` 与 `event_batch_value_functions`，为 `instancedMesh` 的 `transform`（`math3d.Mat4`，16×`f32`）与 `color` 函数引用（`math3d.Vec3`，3×`f32`）合成统一 `(i: int, t: float)` 包装器。
2. **`auto-lang` AC（`ace-native`）与 A2R（`ace-a2x-rust`）批导出 + `ace-av` 共享投影**：
   - `acmod_state.rs` 新增 `batch_read_symbol`（`acmod.batch.<ord>.v1`）与 `emit_scene_batch_record_coff`，校验 MIR 签名与 `RecordLayout` 后导出 C-ABI 批求值包装器；`acmod_load.rs` / `acmod.rs` 解析并写出向后兼容的 `batch_reads`。
   - `ace-a2x-rust` `module.rs` 新增 `ModuleBatchRead` 与 `a2r.batch.<ord>.v1` 导出；`ace-av` 抽出共享 `project_procedural_scene` 与 `project_lighting_env`。
3. **`auto-ui` 驱动三端会话与 `age-scene-player` CLI 全开**：
   - `ac_asset.rs` 扩展 `AssetProfile::{Instancing, LightingEnv, PostFx}` 与 `batch_values`；`a2r_asset.rs` 扩展 `batch_reads` 与 `batch_values`。
   - `procedural_scene.rs` 与 `lighting_env_scene.rs` 增加 `PreparedProceduralScene` / `PreparedLightingEnv` 及其 `prepare_ac` / `load_ac` / `prepare_a2r` / `load_a2r` / `mount` / `send` / `advance` / `step` / `close`。
   - `age-scene-player` 对 `--instancing`、`--lighting-env`、`--postfx` 开放 `--ac-modules` / `--ac-load` / `--a2r-modules` / `--a2r-load`，实现 `W1-1..W1-3` 与未来 `neon_tunnel_runner` 的 AV/AC/A2R 逐像素同源对比。

## 2. 验收标准

| AC | owner_stage | 可观察关闭条件 | 对应验证 |
|---|---|---|---|
| AC-01 | work | `EventSceneValue` + `EventBatchValue` 与 `acmod.batch.*` / `a2r.batch.*` 编译导出通过，`ace-av --test conformance plan170_` 与 `plan100..165` 零回归 | T-02/T-03 |
| AC-02 | work | `ProceduralSceneSession` 与 `LightingEnvSession` 支持 AC/A2R prepare/load/mount/tick/send，`age-scene-player --instancing/--lighting-env/--postfx` 三端全开且零新增生产 `.unwrap()`/`.expect()` | T-04/T-05 |
| AC-03 | work | `autographics-auto-driver --test plan170_w1_three_backend_parity` 验证 W1-1/W1-2/W1-3 在 AV / AC / A2R 三端渲染一致性与防篡改负控，及 `plan100..165` 回归全绿 | T-05 |
| AC-04 | work | 沉淀 `w1-three-backend-parity.md` 与 `age-w1-ac-a2r-parity.md` 双规范并干净提交工作树 | T-06 |
| AC-05 | review | 独立只读 `research` 子代理复审 `pass` | T-07 |
| AC-06 | merge | `--ff-only` 合入 `auto-lang`/`auto-ui` `master`、主仓复测、重建 `release/age-scene-player.exe`、归档并清理 `ui-170` 工作树与分支 | T-08..T-10 |

## 3. 实施步骤

| T | owner_stage | 动作 / 交付 | AC | 状态 |
|---|---|---|---|---|
| T-01 | work | 起草 `PLAN-170` / `PLAN-036`，更新索引/路线图，创建 `ui-170` 双仓工作树 | AC-01 | [x] |
| T-02 | work | `auto-lang` 核心标量 + `EventBatchValue` 事件程序扩展 | AC-01 | [x] |
| T-03 | work | `ace-native` / `ace-a2x-rust` 批导出 + `ace-av` 共享投影与 `plan170_` 验证 | AC-01 | [x] |
| T-04 | work | `auto-ui` AC/A2R 宿主适配器 + `ProceduralSceneSession`/`LightingEnvSession` 扩展与 `--ac-*`/`--a2r-*` CLI 放开 | AC-02 | [x] |
| T-05 | work | `plan170_w1_three_backend_parity` 及 `plan100..165` 全套回归验证 | AC-02/AC-03 | [x] |
| T-06 | work | 撰写 `w1-three-backend-parity.md` 与 `age-w1-ac-a2r-parity.md` 规范并干净提交工作树 | AC-04 | [x] |
| T-07 | review | 独立只读 `research` 子代理复审并闭环全部问题 | AC-05 | [x] |
| T-08 | merge | `--ff-only` 合入 `auto-lang`/`auto-ui` `master` 并在主仓直接复测 | AC-06 | [x] |
| T-09 | merge | 重建 `auto-ui` `master` `release/age-scene-player.exe`（解锁 `PLAN-036`） | AC-06 | [x] |
| T-10 | merge | 归档 `PLAN-170`，更新索引/路线图/`PLAN-036` 链接并清理 `ui-170` 工作树/分支 | AC-06 | [x] |

唯一工作树组：`D:\autostack\.wt\ui-170\{auto-lang,auto-ui}`（分支 `plan-ui-170-dev`，已合入并清理）。

## 4. 验收与落主实证（2026-12-10）

- **落主提交**：`auto-lang` `master` `344ca261d9`（含 `age-w1-ac-a2r-parity.md`）；`auto-ui` `master` `a2948227`（含 `w1-three-backend-parity.md`）。
- **`auto-lang` 主仓 `master` 复测**：
  - `ace-av --test conformance plan170_`：3 passed, 0 failed（含 AV/AC/A2R 批/标量求值齐平与无状态 `view-3d` W1 组件）。
  - `ace-av --test conformance plan165_` / `plan164_` / `plan163_`：全通过。
  - `ace-a2x-rust --test plan1103_age_module --test plan1187_a2r_gfx_host`：3 passed (1 ignored) + 4 passed (1 ignored)。
- **`auto-ui` 主仓 `master` 复测与产物**：
  - `plan163_w1_1`（3 passed）、`plan164_w1_2`（2 passed）、`plan165_w1_3`（3 passed）、`plan170_w1_three_backend_parity`（3 passed，验证 W1-1/W1-2/W1-3 AV=AC=A2R `max_channel_diff <= 1`、预编译 `--ac-load`/`--a2r-load` 与篡改负控）。
  - Release 产物 `crates/autographics-auto-driver/target/release/age-scene-player.exe` 已于 `master@a2948227` 重建完成（46,231,040 bytes）。
- **独立复审**：`Independent PLAN-170 Reviewer`（只读 `research` 子代理）结论 `PASS`（Findings: None）。
