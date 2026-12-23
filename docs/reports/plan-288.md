# PLAN-288 交付报告 · M3.5 Spark A2R rust-ui 发射器 PLAN-015 缺口修复

- **计划**：[PLAN-288](../plans/archive/288-m35-spark-a2r-plan015-emitter-gaps.md)（`archived`）
- **独立复审**：[plan-288.md](../reviews/plan-288.md)（r1 `347d74ad` `NEEDS_FIX` → 修复 `f041006a` → r2 `PASS`，AC-01..AC-04 全通过）
- **规范增量**：[native-codegen-semantics.md](../specs/runtime/native-codegen-semantics.md)（SD-01，SHA-256 `be1c628667b306bd494a25f632c2e5ca4fc1d29bcba07c3043edabd727579f94`）
- **合入链（`auto-ui/master`）**：
  - `ff0320eb`：立项与取号
  - `f9ac8dbc`：T-01..T-03 初始验证账本
  - `198d2d0b`（`range-diff` 等价 `347d74ad`）：修复 PLAN-015 四类 A2R `rust-ui` 发射缺口及 SD-01
  - `deec23e3`（`range-diff` 等价 `f041006a`）：关闭复审阻断项 `B-01..B-03`、整理注释并对齐 SD-01
  - `72a6bcac`：独立复审 r2 `PASS` 记录与 `reviewed` 标记（合入点 `landed`）

## 1. 交付范围

在 `auto-ui` 内关闭同步 `auto-explorer@02d8886b3f`（合并 PLAN-013/014/015 与 Explorer-018）后发现的四类 `rust-ui` 发射缺口。**仅修改 2 个文件**（未改动任何产品 `.at` 源码、`auto-lang` crate、`specs.json` 或 `CheckedA2r`/`PLAN-027` 拒绝门，无 `#![recursion_limit]` 掩盖）：

- `crates/auto-ui-compiler/src/ui_gen/rust.rs`：
  - `emit_json_object_expr`：对键数 `>16` 的 `Expr::Object` 发射 `serde_json::Value::Object({ let mut __m = serde_json::Map::with_capacity(n); __m.insert(<key>, <val>); ... __m })`（绕开 `serde_json::json_internal!` 递归深度限制，兼容嵌套在 `serde_json::json!(...)` 内，统一支持 `NamedKey`/`IntKey`/`BoolKey`/`StrKey`）；`≤16` 键维持 `serde_json::json!({...})`。
  - `collect_pushed_locals` + `Op::Asn` 动态数组解包：遍历 `Stmt::If`/`For`/`Is`/`Block`/`Try` 及 `Expr::If`/`Block` 收集 `.push(...)` 调用目标，使 `sorted_idxs = []` + `.push(...)` + `= pk_res[1]` 保持 `vec![]` 初始式而不并入 `value_locals`；保留 PLAN-052 未 `.push` 的 `var m = []` Value 联合（`Op::Asn` 局部 `array_locals` 守卫排除 `!self.value_locals.contains(ln)`）；状态字段与局部 `array_locals` 仅对 `json::parse(` 或 `Value` 索引表达式补 `.as_array().cloned().unwrap_or_default()`，避免误包 `cs = build_crumbs(...)`。
  - 空子数组定型：`Stmt::Return`（`current_fn_returns_value_vec`）及 `Op::Asn`（`ty == "Vec<serde_json::Value>"`）中空 `[]` 发 `serde_json::Value::Array(Vec::new())`，已有 `serde_json::json!(` / `serde_json::Value::` 前缀不重复包裹。
  - `stmts_mutate_var` + `Stmt::For` 按需 `.iter_mut()`：遍历 `Stmt::If`/`Stmt::For`（跳过同名遮蔽内层循环）/`Stmt::Is`/`Stmt::Block`/`Stmt::Try` 及 `Expr::If`/`Expr::Block`，仅在循环体变异循环变量时发 `.iter_mut()`，只读循环（如 `let dl List = p15_split(...); for subd in dl`）发 `.iter()`。
  - 新增并扩展 3 条快速单测：`plan288_large_object_literal_uses_serde_json_map`、`plan288_array_local_asn_unwraps_value_index_and_empty_array_return`、`plan288_for_loop_iter_mut_only_when_body_mutates`。
- `docs/specs/runtime/native-codegen-semantics.md`：追加 `### 原生 A2R 大对象映射、数组局部解包与空数组返回（UI-288，SD-01）`。

## 2. 独立复审闭环（r1 → r2）

- **r1（`347d74ad`）→ `NEEDS_FIX`**：检出 `B-01`（大对象裸块在 `serde_json::json!(...)` 内宏展开失败且嵌套丢弃 `StrKey`/`BoolKey`）、`B-02`（`Op::Asn` 局部 `array_locals` 缺少 `!value_locals` 破坏 PLAN-052）、`B-03`（`stmts_mutate_var`/`collect_pushed_locals` 漏遍历 `Stmt::Is`/`Expr::If`/`Expr::Block`）及 2 处注释错位。
- **r2（`f041006a`）→ `PASS`**：全部关闭并补齐对应单测断言，落盘 `verify-r4` ARM64 ELF64 二进制与 `checked-a2r` 负控复核通过。

## 3. 验证结果与产物凭据

### 3.1 变基后合并门禁单测（`master@72a6bcac`，`RUSTC_WRAPPER=""`，`--offline`）

- `auto-ui-compiler --lib`：**1,221 passed / 0 failed / 2 ignored**（`1.52s`，wall `12.86s`）
- `auto-ui-tools --lib -- plan287 test_collect_at_files_skips_pac`：**4 passed / 0 failed**（`0.03s`，wall `27.03s`）
- `auto-ui-tools --test plan285_native_api`：**5 passed / 0 failed**（`0.20s`，wall `16.39s`）

### 3.2 干净 `git archive` 快照 5 应用矩阵（`verify-r4`）

| 应用快照 | 发射参数 | 结果 | 备注 |
| --- | --- | --- | --- |
| `explorer-synced`（`02d8886`） | `--emitter auto` → `rust-ui` | **0 错误**，`build_rc=0` | `ELF64 / DYN / AArch64`，`main.rs:4210` `Map::with_capacity(58)` |
| `notes`（`4e3d47e302`） | `--emitter auto` | **0 错误** | `route_a_inactive=0`，`compile_error=0` |
| `config` | `--emitter auto` | **0 错误** | `route_a_inactive=0`，`compile_error=0` |
| `launcher` | `--emitter rust-ui` | **0 错误** | `route_a_inactive=0`，`compile_error=0` |
| `term`（`80aabc1`） | `--emitter rust-ui` | **0 错误** | `route_a_inactive=0`，`compile_error=0` |

- **`autonix-explorer`（`02d8886`）**：`main.rs` `fbeb85afabeb8096f916509b2e1b71b2aec1c53fbc8141797e27ac18c7bbbce9`、`Cargo.lock` `b9b858c7e6727d4f24ee9563d5f8358cbb67392905e7109a3d30224cf652872a`、ELF64 `052c4eea0170c7e728ad757a97ab799e0f98b4817ac9f0f0fb5989b9fc2b3f72`。
- **负控（`--emitter checked-a2r` on `explorer-synced`）**：`rc=1`（`source.age.component-package-unresolved`）。

## 4. 边界与后续交接

- 本案仅关闭 **A2R 离线发射、检查、单测与 ARM64 ELF64 链接**；真实独立窗 / RQ 真窗复验与 `OS-111`/`OS-112` 由对应验收计划承接。
- 并行 `PLAN-1445` 会话当前在 `auto-explorer` / `auto-term` 主检出存在未提交改动（分别调用 `fs.open_default` 与 `resolve_linux_autoterm_engine`），本案全程以只读 `git archive` 快照隔离验证，未触碰其工作区；待 `PLAN-1445` 合入并补齐 `auto-lang` 符号后再联合复验。
