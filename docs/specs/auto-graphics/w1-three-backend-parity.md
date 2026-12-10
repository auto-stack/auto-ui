# AGE Wave 1（W1-1..W1-3）AV / AC / A2R 三端对齐规范（w1-three-backend-parity）

> **状态**：normative（`PLAN-170` 沉淀，承接 `PLAN-163` / `PLAN-164` / `PLAN-165`）
> **涉及包**：`autographics-auto-driver`（`ac_asset`、`a2r_asset`、`procedural_scene`、`lighting_env_scene`、`age-scene-player`）

## 1. 宿主 Profile 与收据准入

1. **`AssetProfile` 扩展**：`ac_asset.rs` 新增 `AssetProfile::{Instancing, LightingEnv, PostFx}`，分别绑定能力集 `[CAP_AGE3D_PROCEDURAL_INSTANCING]`、`[CAP_AGE3D_PROCEDURAL_INSTANCING, CAP_AGE3D_LIGHTING_ENV]` 与 `[CAP_AGE3D_PROCEDURAL_INSTANCING, CAP_AGE3D_LIGHTING_ENV, CAP_AGE3D_MATERIALS_POSTFX]`，其 `resource_symbol()` 为 `None`。纯数值 W1 场景若未声明字符串运行时需求，允许在未设置 `ACE_TEXT_RUNTIME_LIB` 时构建；若环境变量已设置则正常链接。
2. **批求值回读与篡改拒绝**：
   - `CandidateState::batch_values`（`ac_asset.rs`）通过 `acmod.batch.<ord>.v1` 读取 `width`（`3` 或 `16`）个小端 `f32`，严格校验收据声明宽度与返回字节数（`width * 4`）。
   - `A2rReceipt::batch_reads`（`a2r_asset.rs`）与 `A2rAssetGuest::batch_values` 通过 `a2r.batch.<ord>.v1` 读取连续 `f32` 缓冲；`A2rAssetModule::load` 校验 `ordinal` 连续、`width ∈ {3, 16}`、`(row, attr)` 唯一及符号精确匹配，拒绝收据篡改。
   - `AcAssetGuest::send` 为无宿主导入的纯数值状态根场景保留 `entry_symbols` 直接调用回退，并在候选 projection 失败时回滚状态根。

## 2. 会话层与共享帧构建

- **`procedural_scene.rs`**：提供 `PreparedProceduralScene::{prepare_ac, load_ac, prepare_a2r, load_a2r, mount}`；`ProceduralSceneSession` 支持 `backend()` / `module_sha256()`，在 AV、AC、A2R 下共用 `ace_av::age_package::project_procedural_instancing` 与 `build_projected`，统一支持 `send`、`advance` / `step` 与 `close`。
- **`lighting_env_scene.rs`**：提供 `PreparedLightingEnv` 对应 `LightingEnv` 与 `PostFx` 全套 `prepare_*` / `load_*` / `mount` 接口；AV、AC、A2R 共用 `ace_av::age_package::project_lighting_env` 与 `build_projected`。

## 3. CLI 与验证范围

- `age-scene-player` 对 `--instancing`、`--lighting-env`、`--postfx` 全面放开 `--ac-modules`、`--ac-load`、`--a2r-modules`、`--a2r-load`，支持 `--send` / `--tick` / `--step` / `--stats-json` 并在标准输出报告 `backend=av|ac|a2r` 及原生端 `module_sha256`。
- `crates/autographics-auto-driver/tests/plan170_w1_three_backend_parity.rs` 与更新后的 `plan163_w1_1` / `plan164_w1_2` / `plan165_w1_3` 验证 W1-1 / W1-2 / W1-3 在 AV、AC、A2R 间的逐像素一致性（`max_channel_diff <= 1`）、预编译加载往返及收据篡改负向控制。
