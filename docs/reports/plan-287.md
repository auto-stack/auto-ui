# PLAN-287 交付报告 · M3.5 Spark A2R rust-ui 发射器与运行时缺口修复（Notes 与 Explorer）

- **计划**：[PLAN-287](../plans/archive/287-m35-spark-a2r-emitter-notes-explorer.md)（`archived`）
- **独立复审**：[plan-287.md](../reviews/plan-287.md)（r1 `a7e5fd1a` `NEEDS_FIX` → 修复 `33a85b2b` → r2 `PASS`，AC-01..AC-04 全通过）
- **规范增量**：[native-codegen-semantics.md](../specs/runtime/native-codegen-semantics.md)（SD-01，SHA-256 `c9f49f1769f35713c504210131e6816f3a198734049f23fb12b79222cc574a3a`）
- **合入链（`auto-ui/master`）**：
  - `7bc53e1a`：立项与取号
  - `c1aec39f`：T-01..T-04 初始验证账本
  - `93e20a50`（等价 `a7e5fd1a`）：修复 Notes 与 Explorer A2R `rust-ui` 发射器缺口及 SD-01
  - `3a709ab1`（等价 `33a85b2b`）：关闭复审阻断项 `B-01..B-03`、`N-01`/`N-02`/`N-04` 并对齐 SD-01
  - `27feab57`：独立复审 r2 `PASS` 记录与 `reviewed` 标记（合入点 `landed`）

## 1. 交付范围

在 `auto-ui` 内一并解决跨仓同步后遗留的 `OS110-RUST-UI-CODEGEN` 与 `OS108-EXPLORER-A2R-EMITTER-GAPS`（前置 `auto-parser/main@e7a09b4ecd` 解除 `auto-ui-runtime` 编译阻断）。**仅修改 3 个文件**（未改动任何产品 `.at` 源码、`auto-lang` crate、`a2r_linux_pkg.rs`、`specs.json` 或 `PLAN-027` 拒绝门）：

- `crates/auto-ui-tools/src/rust_ui.rs`：
  - `collect_front_entry_files` / `is_secondary_app_file` / `has_top_level_widget_app`：在 `front_dir/app.at` 存在时递归排除独立声明顶层 `widget App` 的辅助探针文件（字符/字节级词法状态机，处理 `//`、`/* ... */`、带转义 `"..."` 字符串与大括号深度 0）。
  - `rewrite_route_a_json_list_binding` + `find_matching_bracket_close_paren`：按函数边界清空 `list_vars`，括号配对匹配解包 `format!("{}{}", "", <var>[...])` 中的嵌套下标；`generate_module_fn_rust` 启用 `set_returns_value_vec` 自动包装 `Vec<serde_json::Value>` 返回数组字面量。
  - 新增 `plan287_collect_front_entry_files_excludes_secondary_app`、`plan287_has_top_level_widget_app_lexer_edges`、`plan287_rewrite_route_a_json_list_binding_and_module_fn_vec_value`。
- `crates/auto-ui-compiler/src/ui_gen/rust.rs`：
  - `json.stringify(...)` → `serde_json::to_string(&(...)).unwrap_or_default()`；`col`/`div` `onfocus`/`onFocus`/`on_focus` → `View::FocusTarget.on_focus`；`input` `onenter`/`onsubmit` → `handler_to_rust_direct_msg`；`.to_codepoint()` 在 `int`/unknown 接收者上恒等降层；`Tick` 仅在 `running: bool` 时守卫。
  - `value_field_access` 纳入 `total` 为 `i32`；`View::text_styled` 对非字符串字面量走 `format!`；`already_int` 先排除 `__at_idx(`；`StoreKind::Let`/`Var` 与状态字段 `Op::Asn` 对 `List`/`Vec<...>` 目标的 `json::parse` 解包 `.as_array().cloned().unwrap_or_default()`；`bare_fn_sig` `bool` 参数检查 `value_locals` 与 `active_value_locals`。
  - `active_str_list_locals`、`active_value_locals`、`active_ref_loop_vars`、`active_loop_var_collections` 在 `widget.handlers`、`widget.lifecycle` 与 `generate_handler_body` 入口/出口隔离清空并在重绑定处清除陈旧登记；`StoreKind::Let` 裸 `str` 与 `Expr::If` `then_body`/`else_body` 对非 `Copy` `self.<field>` 对称补 `.clone()`。
  - 新增 `plan287_json_stringify_onfocus_codepoint_and_input_onenter`、`plan287_text_styled_formats_numeric_value_field`、`plan287_ref_loop_var_nested_api_field_and_let_str_clone`、`plan287_per_arm_isolation_active_value_and_str_list_locals`。
- `docs/specs/runtime/native-codegen-semantics.md`：追加 `### 原生 A2R 发射器缺口修复与次级探针过滤（UI-287，SD-01）`。

## 2. 独立复审闭环（r1 → r2）

- **r1（`a7e5fd1a`）→ `NEEDS_FIX`**：检出 `B-01`（`active_str_list_locals`/`active_value_locals` 跨臂泄漏）、`B-02`（`has_top_level_widget_app` 未忽略字符串及行内块注释边界）、`B-03`（`rewrite_route_a_json_list_binding` 跨函数泄漏及嵌套 `])` 截断），以及 `N-01`/`N-02`/`N-04` 与 SD-01 措辞偏差。
- **r2（`33a85b2b`）→ `PASS`**：逐项关闭上述问题并补齐负控单测、落盘 ARM64 ELF64 校验及 `checked-a2r` 负控复核。

## 3. 验证结果与产物凭据

### 3.1 变基后合并门禁单测（`master@27feab57`，`RUSTC_WRAPPER=""`，`--offline`）

- `auto-ui-compiler --lib`：**1,218 passed / 0 failed / 2 ignored**（`1.32s`，wall `7.89s`）
- `auto-ui-tools --lib -- plan287 test_collect_at_files_skips_pac`：**4 passed / 0 failed**（`0.03s`，wall `22.62s`）
- `auto-ui-tools --test plan285_native_api`：**5 passed / 0 failed**（`0.19s`，wall `18.66s`）
- `auto-ui-runtime --lib -- surface_client clipboard file_drop file_hover autodown_editor`：并行跑时 `ui::clipboard::tests::set_then_get_roundtrip` 因 X11 剪贴板竞争偶发 1 失败（15/1）；`--test-threads=1` 复跑 **16 passed / 0 failed**（`0.14s`，wall `0.55s`）。

### 3.2 6 目标 A2R 发射与 ARM64 离线构建矩阵（`verify-r2`）

| 应用快照 | 发射参数 | 基线错误 | 修复后 | 产物与校验 |
| --- | --- | ---: | ---: | --- |
| `notes`（`4e3d47e302`） | `--emitter auto` → `rust-ui` | 5 | **0** | `autonix-notes` `ELF64 / DYN / AArch64`（`1m 33s`） |
| `explorer-origin`（`6d99e2f13a`） | `--emitter auto` → `rust-ui` | 35（+65） | **0** | `autonix-explorer` `ELF64 / DYN / AArch64`（`35.48s`） |
| `explorer-base`（`33bdf18296`） | `--emitter auto` → `rust-ui` | 4 | **0** | 仅离线 `check` |
| `config`（`ebdc161c34`） | `--emitter auto` → `rust-ui` | 0 | **0** | 仅离线 `check` |
| `launcher`（`ca9de3b285`） | `--emitter rust-ui` | — | **0** | 仅离线 `check` |
| `term`（`80aabc1835`） | `--emitter rust-ui` | — | **0** | 仅离线 `check` |

- **`autonix-notes`**：`main.rs` `594183b171c9417c0d00c9f9b03ecef74cd246dd7caa533e638a7664d3c92573`、`Cargo.lock` `67a96d25113e4eb9d94409f17397a1727732267ada0acef962cf854f0e883e19`、ELF64 `00295a9d064277f92e6f8f684ffdfb67a14a2ca5197fd94d527cf4a6d6519951`。
- **`autonix-explorer`**：`main.rs` `b310a20f1f8bb8c980545a5487020a676db0d119469d5d24f827fb55ee9c1276`、`Cargo.lock` `b9b858c7e6727d4f24ee9563d5f8358cbb67392905e7109a3d30224cf652872a`、ELF64 `33d61c47b73263e32bedee5dcac7047aeeb05fdb8f9b6c25d887860999d58671`。
- **负控（`--emitter checked-a2r`）**：`notes` 返回 `rc=1`（`source.unsupported`），`explorer-origin` 返回 `rc=1`（`source.age.component-package-unresolved`），未弱化拒绝门。

## 4. 边界与后续交接

- 本案仅关闭 **A2R 离线发射、检查、单测与 ARM64 ELF64 链接**；真实独立窗 / RQ 真窗验收由各产品仓单独承接。
- **`launcher` / `term` 的 `--emitter auto` 预检**：两者在 `checked-a2r` 阶段分别提前触发既有的 `verify.ownership-required`（`l1`）与 `source.age.structure`（`app.at:39` `List<int>`），未扩面改动 `should_auto_fallback_to_rust_ui`；显式 `--emitter rust-ui` 均 0 错误（与 OS-110 `auto-term` 封装方式一致）。
- **未纳入本案项**：`auto-explorer` 分支同步（待 `Explorer-018` 完工）、`OS110-TERM-EXPLICIT-CWD` 实窗重验、`OS110-TERM-SIDECAR-UNBOUND`、`auto-launcher` 安装态契约、`auto-os-config` Linux 系统信息/主题读回、`Cargo.lock` `chrono` 归属与 Win D06 远端标签缺失均另行跟踪。
- **非阻断注记**：`StoreKind::Var` 非索引局部回退臂（`rust.rs:14491-14539`）未在同一臂内二次重声明同名 `var` 时清集合；`auto-ui-runtime` 并行剪贴板测试竞争仅在单线程复跑全绿。
