---
plan_id: PLAN-288
status: executing
feature_name: "M3.5 Spark A2R rust-ui 发射器 PLAN-015 缺口修复"
author: [Antigravity]
created_at: 2026-12-23
updated_at: 2026-12-23
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler]
current_step: 0
total_steps: 4
---

# PLAN-288 · M3.5 Spark A2R rust-ui 发射器 PLAN-015 缺口修复

## 0. 变更摘要

同步 `auto-explorer` 至 `02d8886b3f`（合并 PLAN-013/014/015 与 Explorer-018）后，在 `auto-ui` 的 `rust-ui` 发射器内复现并修复源自远端新增 **PLAN-015**（`e062797`）的三类代码生成缺口。不修改任何产品仓 `.at` 源码及 `auto-lang` crate。

## 1. 目标

使未经修改的 `auto-explorer@02d8886b3f` 经 `emit-aunix-a2r-app --emitter auto` 发射后实现离线 `cargo check` 与 ARM64 ELF64 `cargo build --locked --offline` **0 错误**，且 `notes`、`config`、`launcher`、`term` 与 `auto-ui-compiler`/`auto-ui-tools` 单测零回归。

## 2. 架构方案

仅在 `crates/auto-ui-compiler/src/ui_gen/rust.rs` 做通用语义修复，并在 `docs/specs/runtime/native-codegen-semantics.md` 记录规范增量（SD-01）：

1. **大对象字面量（`>16` 键）绕开 `serde_json::json_internal!` 递归深度限制**：新增 `emit_json_object_expr`，超过 16 个键时改发 `serde_json::Map::with_capacity(n)` 逐键 `.insert(...)` + `serde_json::Value::Object(__m)`；`≤16` 键保持现有 `serde_json::json!({...})`。
2. **`Op::Asn` 对 `Value → Vec<serde_json::Value>` 解包**：对 `Vec<serde_json::Value>` 状态字段及未标记 `str_list` 的局部 `array_locals`（如 `sorted_idxs = pk_res[1]`），当 RHS 非数组字面量且属 `expr_is_value_typed` 或含 `json::parse(` 时补 `.as_array().cloned().unwrap_or_default()`。
3. **`Vec<serde_json::Value>` 数组字面量中的空 `[]` 显式定型**：在 `Stmt::Return`（`current_fn_returns_value_vec`）及 `Op::Asn`（`ty == "Vec<serde_json::Value>"`）中，空子数组 `[]` 发 `serde_json::Value::Array(Vec::new())`，非空子数组走 `ast_expr_to_json_value`，消除 `serde_json::json!(vec![])` 的 `E0282`。

## 3. 技术栈

Spark Linux/aarch64，Rust（`RUSTC_WRAPPER=""`），`auto-ui-compiler`、`auto-ui-tools`（`--features linux-x11`）。

## 4. 需求分析与背景调查

- 来源：同步 `auto-explorer`（`main@02d8886b3f`，合并 PLAN-013/014/015 与 Explorer-018）后的 A2R 验证：
  - 默认运行 `cargo check` 报 1 错：`AppMsg::ScenSnap`（`main.rs:4210`）58 键 `serde_json::json!({...})` 触发默认 `#![recursion_limit = "128"]`。
  - 临时注入 `#![recursion_limit = "256"]` 探测后暴露另外 2 类（9 错）：
    - `AppMsg::RefreshView`（`main.rs:3311`）：`sorted_idxs = pk_res[1]` 未从 `Value` 解包为 `Vec<Value>`（6× `E0599` + 2× `E0308`）。
    - `packed_dir_size_sort`（`main.rs:8689`，来自 `fs_util.at:567`）：`return [0, []]` 发成 `serde_json::json!(vec![])`（`E0282`）。
- 关联基线：
  - `auto-ui/master`: `4875b804`（含 UI-287 归档与 Plan 043；主检出停在 `spark-desktop-parity` 不动）。
  - `auto-explorer`: `02d8886b3f`（只读验证输入）。
  - `auto-lang`: `4cfe1e5ff8`、`auto-parser`: `main`、`auto-down`: `c4c9e89cad`、`auto-web`: `f5ea2536d5`。
- 授权范围：用户 2026-12-23 指令“OK，按照下一步建议继续”。暂不推送远端。

## 5. 规范增量

- SD-01 · 修改 `docs/specs/runtime/native-codegen-semantics.md`：追加 `### 原生 A2R 大对象映射、数组局部解包与空数组返回（UI-288，SD-01）`。关联 AC-01/03。

## 6. 测试设计

`RUSTC_WRAPPER=""`，产物集中于 `plan-artifacts/plan-288/`：

- **V-01（新增快速单测）**：在 `auto-ui-compiler` 的 `plan039_a2r_gap_codegen_tests` 新增：
  - `plan288_large_object_literal_uses_serde_json_map`（20 键走 `Map::with_capacity(20)`，2 键保持 `json!({`）
  - `plan288_array_local_asn_unwraps_value_index_and_empty_array_return`（含 `helper_vec(a)` 非 `Value` 负控与 `return [0, []]` 定型断言）
- **V-02（受影响单测集与工具重建）**：`auto-ui-compiler --lib`、`auto-ui-tools --lib -- plan287 test_collect_at_files_skips_pac`、`auto-ui-tools --test plan285_native_api`、重建 `emit-aunix-a2r-app --features linux-x11`。
- **V-03（5 应用发射检查 + `explorer-synced` ARM64 链接 + `checked-a2r` 负控）**：
  - `explorer-synced`（`auto-explorer@02d8886`，`--emitter auto`）：`emit` + `cargo check --offline` + `cargo build --locked --offline --bin autonix-explorer` + `readelf -h` + `sha256sum`（保留二进制供独立复审）。
  - 零回归：`notes`、`config`（`--emitter auto`）；`launcher`、`term`（`--emitter rust-ui`）。
  - 负控：`--emitter checked-a2r` on `auto-explorer@02d8886` 必须 `rc != 0` 且零回退。

## 7. 验收标准

- AC-01 · work · 同步后的 `auto-explorer@02d8886` 离线 `cargo check` 与 ARM64 ELF64 构建 0 错误，无 `#![recursion_limit]` 掩盖或特判。
- AC-02 · work · 新增快速单测及 `auto-ui-compiler`/`auto-ui-tools` 回归测试全绿；`notes`/`config`/`launcher`/`term` 均 0 错误；`checked-a2r` 负控拒绝。
- AC-03 · work · SD-01 准确同步，触面零新增编译告警，不修改任何产品 `.at` 源码或 `auto-lang`。
- AC-04 · review/merge · 独立复审通过后快进合入 `auto-ui/master`、归档并守卫清理。

## 8. 执行步骤

工作树：`/home/zpm/autostack/.wt/ui-288/auto-ui`（分支 `plan-288-dev`，Plan 529 同组平铺 `auto-lang`/`auto-parser`/`auto-down`/`auto-web` 只读 sibling worktree）。

- [ ] T-01 · work · 在 `rust.rs` 实现大对象 `Map`、数组局部/状态 `Value` 解包与空数组 `Value::Array(Vec::new())`，并更新 SD-01。AC-01/03。
- [ ] T-02 · work · 添加快速单测并跑通 `auto-ui-compiler`/`auto-ui-tools` 受影响测试与工具重建。V-01/02，AC-02。
- [ ] T-03 · work · 完成 `auto-explorer@02d8886` ARM64 ELF64 离线构建、`notes`/`config`/`launcher`/`term` 零回归与 `checked-a2r` 负控。V-03，AC-01/02。
- [ ] T-04 · review/merge · 独立复审与合入归档（本轮交接至 `execution_done`）。AC-04。

## 9. 复审记录

2026-12-23 · stage: new · PLAN-288 r1 · outcome: pass · next: work（用户授权执行）。基线 `auto-ui/master@4875b804`、`auto-explorer@02d8886b3f`。
