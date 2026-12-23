---
plan_id: PLAN-288
status: archived
feature_name: "M3.5 Spark A2R rust-ui 发射器 PLAN-015 缺口修复"
author: [Antigravity]
created_at: 2026-12-23
updated_at: 2026-12-23
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler]
current_step: 4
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
4. **`Stmt::For` 按需 `.iter_mut()`**：通过 `stmts_mutate_var` 仅在循环体实际变异循环变量时发 `.iter_mut()`，只读循环（如 `let dl List = p15_split(...); for subd in dl`）发 `.iter()` 消除 `E0596`。
5. **联合保护（`collect_pushed_locals`）与 `Op::Asn` 窄化**：调用过 `.push(...)` 的 `array_locals` 不并入 `value_locals`（保持 `let mut xs = vec![];` 初始式，保留 PLAN-052 未 `.push` 的 `var m = []` Value 联合）；`Op::Asn` 仅对含 `json::parse(` 或 `Expr::Index` 且 `expr_is_value_typed` 的 RHS 补 `.as_array()`，避免误包 `cs = build_crumbs(...)`。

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
  - `auto-lang`: `e20293713e`（`auto-ui/master@4875b804` 依赖 PLAN-034 的 `DiskStamp` 与 `WidgetHostProvider::editor_document_open`）、`auto-parser`: `cbd94fc77c`、`auto-down`: `c4c9e89cad`、`auto-web`: `f5ea2536d5`。
- 授权范围：用户 2026-12-23 指令“OK，按照下一步建议继续”。暂不推送远端。

## 5. 规范增量

- SD-01 · 修改 `docs/specs/runtime/native-codegen-semantics.md`：追加 `### 原生 A2R 大对象映射、数组局部解包与空数组返回（UI-288，SD-01）`。关联 AC-01/03。

## 6. 测试设计与验证凭据

`RUSTC_WRAPPER=""`，产物集中于 `plan-artifacts/plan-288/`：

- **V-01（新增快速单测）**：已通过（r2 修复提交 `f041006ab4c1d456c0d39eabbb6dbc347fb03c47` / 变基等价 `deec23e3da9e5d4fdcadfa9355bf8f1f76da04cb`）。
  - `plan288_large_object_literal_uses_serde_json_map`（20 键 `serde_json::Value::Object({ ... })` + 嵌套 `>16` 键与 `StrKey`，2 键保持 `json!({`）
  - `plan288_array_local_asn_unwraps_value_index_and_empty_array_return`（含 `sorted_idxs.push(1)` 保持 `vec![]`、PLAN-052 未 `.push` 的 `var m = []` Value 联合负控、`cs = build_crumbs("a")` 不误包 `.as_array()`、`helper_vec(1)` 负控与 `return [0, []]` 定型断言）
  - `plan288_for_loop_iter_mut_only_when_body_mutates`（只读 `for subd in dl` 发 `.iter()`，变异 `todo.done = true` 及 `is` 分支变异均保持 `.iter_mut()`）
- **V-02（受影响单测集与工具重建，r2 实测）**：已通过。
  - `auto-ui-compiler --lib`：**1,221 passed / 0 failed / 2 ignored**（`1.27s`，wall `8.14s`）
  - `auto-ui-tools --lib -- plan287 test_collect_at_files_skips_pac`：**4 passed / 0 failed**（`0.03s`，wall `30.32s`）
  - `auto-ui-tools --test plan285_native_api`：**5 passed / 0 failed**（`0.19s`，wall `19.03s`）
  - `emit-aunix-a2r-app --features linux-x11`：构建通过（`22.95s`，wall `23.03s`，`ui_gen/rust.rs` 零新增告警）
- **V-03（干净 `git archive` 快照 5 应用矩阵 + `explorer-synced` ARM64 链接 + `checked-a2r` 负控，`verify-r4`）**：已通过。
  - `explorer-synced`（`samples/auto-explorer` @ `02d8886`，`--emitter auto` → `rust-ui`）：`emit_rc=0`、`check_rc=0 total_errors=0`、`route_a_inactive=0`、`compile_error=0`、`build_rc=0`、`ELF64 / DYN / AArch64`（`main.rs` `fbeb85afabeb8096f916509b2e1b71b2aec1c53fbc8141797e27ac18c7bbbce9`、`Cargo.lock` `b9b858c7e6727d4f24ee9563d5f8358cbb67392905e7109a3d30224cf652872a`、`autonix-explorer` `052c4eea0170c7e728ad757a97ab799e0f98b4817ac9f0f0fb5989b9fc2b3f72`）。
  - `notes`（`samples/auto-notes` @ `4e3d47e302`，`--emitter auto`）：`emit_rc=0`、`check_rc=0 total_errors=0`、`route_a_inactive=0`、`compile_error=0`。
  - `config`（`/home/zpm/autostack/auto-os-config/auto`，`--emitter auto`）：`emit_rc=0`、`check_rc=0 total_errors=0`、`route_a_inactive=0`、`compile_error=0`。
  - `launcher`（`/home/zpm/autostack/auto-launcher`，`--emitter rust-ui`）：`emit_rc=0`、`check_rc=0 total_errors=0`、`route_a_inactive=0`、`compile_error=0`。
  - `term`（`samples/auto-term/app` @ `80aabc1`，`--emitter rust-ui`）：`emit_rc=0`、`check_rc=0 total_errors=0`、`route_a_inactive=0`、`compile_error=0`。
  - 负控：`neg_explorer_checked_a2r_rc=1`（`source.age.component-package-unresolved`）。
  - 注：并行 `PLAN-1445` 会话当前在 `auto-explorer` / `auto-term` 主检出有未提交改动（分别调用 `fs.open_default` 与 `resolve_linux_autoterm_engine`），本案通过只读 `git archive` 快照完全隔离验证，未触碰其现场。

## 7. 验收标准

- AC-01 · work · 同步后的 `auto-explorer@02d8886` 离线 `cargo check` 与 ARM64 ELF64 构建 0 错误，无 `#![recursion_limit]` 掩盖或特判。
- AC-02 · work · 新增快速单测及 `auto-ui-compiler`/`auto-ui-tools` 回归测试全绿；`notes`/`config`/`launcher`/`term` 均 0 错误；`checked-a2r` 负控拒绝。
- AC-03 · work · SD-01 准确同步，触面零新增编译告警，不修改任何产品 `.at` 源码或 `auto-lang`。
- AC-04 · review/merge · 独立复审通过后快进合入 `auto-ui/master`、归档并守卫清理。

## 8. 执行步骤

工作树：`/home/zpm/autostack/.wt/ui-288/auto-ui`（分支 `plan-288-dev`，Plan 529 同组平铺 `auto-lang`/`auto-parser`/`auto-down`/`auto-web` 只读 sibling worktree）。

- [x] T-01 · work · 在 `rust.rs` 实现大对象 `Map`、数组局部/状态 `Value` 解包与空数组 `Value::Array(Vec::new())`，并更新 SD-01。AC-01/03。
- [x] T-02 · work · 添加快速单测并跑通 `auto-ui-compiler`/`auto-ui-tools` 受影响测试与工具重建。V-01/02，AC-02。
- [x] T-03 · work · 完成 `auto-explorer@02d8886` ARM64 ELF64 离线构建、`notes`/`config`/`launcher`/`term` 零回归与 `checked-a2r` 负控。V-03，AC-01/02。
- [x] T-04 · review/merge · 独立复审 r2 `PASS` 与快进合入归档。AC-04。

## 9. 复审记录

2026-12-23 · stage: new · PLAN-288 r1 · outcome: pass · next: work（用户授权执行）。基线 `auto-ui/master@4875b804`、`auto-explorer@02d8886b3f`。
2026-12-23 · stage: work · PLAN-288 r1 · outcome: pass · next: review · 提交 `plan-288-dev@347d74ad24ea9e8fcfe62188d46f9bb5daa987b1`（工作树 `/home/zpm/autostack/.wt/ui-288/auto-ui`，已更新 SD-01）。T-01..T-03 全部通过：`explorer-synced@02d8886` 0 错误并落盘 ARM64 ELF64（`ccdade80...`），`notes`/`config`/`launcher`/`term@80aabc1` 全 0 错误，`checked-a2r` 负控 `rc=1`。保留 `.wt/ui-288/` 与 `verify-r3` 供独立 `/auto-plan:review`。
2026-12-23 · stage: review · PLAN-288 r1 · outcome: needs_fix · next: work · 审查提交 `347d74ad`，阻断项 `B-01`（大对象裸块无法嵌套进 `json!` 且丢失 `StrKey`/`BoolKey`）、`B-02`（`Op::Asn` 局部 `array_locals` 缺少 `!value_locals` 破坏 PLAN-052）、`B-03`（`stmts_mutate_var`/`collect_pushed_locals` 漏 `Stmt::Is`/`Expr::If`/`Expr::Block`），详见 [plan-288.md](../../reviews/plan-288.md)。
2026-12-23 · stage: review · PLAN-288 r2 · outcome: pass · next: merge · 复审绑定 `f041006ab4c1d456c0d39eabbb6dbc347fb03c47`（变基等价 `deec23e3da9e5d4fdcadfa9355bf8f1f76da04cb`），`B-01..B-03`、注释整理与 SD-01 全部关闭；落盘 `verify-r4` ARM64 ELF64（`052c4eea...`）与 `checked-a2r` 负控复核通过，AC-01..AC-04 全 PASS，详见 [plan-288.md](../../reviews/plan-288.md)。
2026-12-23 · stage: merge · PLAN-288 r1 · checkpoints: prepared, landed, canonical_verified, archived · 合入提交 `master@72a6bcac3c6c08925a6016de9bba52cfeb30da2b`（快进合入；`git range-diff` 等价 `347d74ad=198d2d0b`、`f041006a=deec23e3`）；SD-01 SHA-256 `be1c628667b306bd494a25f632c2e5ca4fc1d29bcba07c3043edabd727579f94`（`specs.json` 未触动）；变基后门禁单测：`auto-ui-compiler --lib` 1,221/0（`1.52s`，wall `12.86s`）、`auto-ui-tools --lib` 4/0（`0.03s`，wall `27.03s`）、`plan285_native_api` 5/0（`0.20s`，wall `16.39s`）。报告见 [plan-288.md](../../reports/plan-288.md)。
2026-12-23 · stage: merge · PLAN-288 r1 · checkpoint: cleaned · `.wt/ui-288/` 下 5 棵工作树经 symlink 守卫（0 链接）移除并删空组目录，已合入分支 `plan-288-dev` 已用 `branch -d` 删除，临时目录 `plan-artifacts/plan-288/` 已清理；`spark-desktop-parity`、`PLAN-1445`（`auto-explorer`/`auto-term`）、`parser-021` 均未触动，远端未推送。
