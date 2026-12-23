---
plan_id: PLAN-287
status: archived
feature_name: "M3.5 Spark A2R rust-ui 发射器与运行时缺口修复（Notes 与 Explorer）"
author: [Antigravity]
created_at: 2026-12-23
updated_at: 2026-12-23
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler, auto-ui/tools, auto-ui/runtime]
current_step: 5
total_steps: 5
---

# PLAN-287 · M3.5 Spark A2R rust-ui 发射器与运行时缺口修复（Notes 与 Explorer）

## 0. 变更摘要

本案在 `auto-ui` 内一并修复跨仓同步后遗留的 A2R `rust-ui` 发射器与运行时缺口，覆盖 **`OS110-RUST-UI-CODEGEN`**（Notes 与 Explorer 基线编译失败）及 **`OS108-EXPLORER-A2R-EMITTER-GAPS`**（Explorer `origin/main` PLAN-013/014 中的次级探针 `widget App` 混入、`json.stringify`、动态 JSON 字段数值用途、`col` `onfocus`、输入框 `on_change` / `String: From<i32>`）。不修改任何产品仓 `.at` 源码及 `auto-lang` crate。

## 1. 目标

使未经修改的 `auto-notes`（`HEAD@4e3d47e302`）、`auto-explorer`（`origin/main@6d99e2f13a` 及 `33bdf18296`）经 `emit-aunix-a2r-app --emitter auto` 发射后均实现离线 `cargo check` 与 ARM64 ELF64 `cargo build --locked --offline` 0 错误，同时确保 `auto-launcher`、`auto-os-config/auto`、`auto-term/app` 与同步后的 `auto-ui-runtime` 单测零回归。

## 2. 架构方案

沿用 `emit_a2r_linux_crate_with_emitter` 现有 `auto → rust-ui` 路由与 `crates/auto-ui-tools/src/rust_ui.rs`、`crates/auto-ui-compiler/src/ui_gen/rust.rs` 分层：
- 入口文件采集层（`rust_ui.rs`）：当 `front_dir` 存在 `app.at` 时，排除同目录下独立声明顶层 `widget App` 的辅助探针 `.at` 文件（如 `plan013_pure_probe.at`、`plan013_batch_probe.at`），保留全部组件/页面/store/工具文件及无 `app.at` 的单文件项目行为。
- 代码发射层（`ui_gen/rust.rs`）：补齐 `json.stringify(...)` 降层、容器 `col` 等元素的 `onfocus`/`on_focus` 事件绑定（复用 `View::Focusable`），并按实际复现日志根治 Notes 与 Explorer 剩余的借用/类型/转换错误（`&String == String`、`&str` fallback、动态 `serde_json::Value` 数值比较/传参/绑定、`&String` → `&Value`、`String` → `i32`、输入框 `on_change`）。

## 3. 技术栈

Spark Linux/aarch64，Rust（`RUSTC_WRAPPER=""`），`auto-ui-tools`（`--features linux-x11`）、`auto-ui-compiler`、`auto-ui-runtime`。前置依赖 `auto-parser/main@e7a09b4ecd`（含 PLAN-023..026，解除 PLAN-1434 对 `WorkspaceSymbolIndex` / `decode_symbols` 的构建阻断）。

## 4. 需求分析与背景调查

- 来源债务（`auto-os/docs/plans/DEBTS.md`）：
  - `OS110-RUST-UI-CODEGEN`：Notes `d58f3bcb68` 报 5 处错误（4 处 `&String == String`、1 处 `&str` 无 `unwrap_or_default`）；Explorer `c99c24677e` 报 3 处错误（2 处 `&String` 传 `&Value`、1 处 `String` 传 `i32`）。
  - `OS108-EXPLORER-A2R-EMITTER-GAPS`（用户 2026-12-22 裁定在 `auto-ui` 立项）：Explorer `0b3152a`（含 PLAN-013）报 ① `plan013_*_probe.at` 两个 `widget App` 与主应用合并进同一 crate、② `json.stringify` 不存在、③ `json.parse` 动态字段数值用途发射成 `String`、④ `col` 上 `onfocus` 被 A2R 拒绝、⑤ 地址栏/分栏输入框 `on_change` 类型不匹配与 `String: From<i32>`。
- 关联基线：
  - `auto-ui/master`: `ab6284461d`（`spark-desktop-parity` 主检出不动；实施在 `.wt/ui-287/auto-ui` 分支 `plan-287-dev`）。
  - `auto-lang/master`: `4cfe1e5ff8`（只读 sibling worktree）。
  - `auto-parser/main`: `e7a09b4ecd`（已完成同步；`parser-021` 工作树不动）。
  - `auto-down/master`: `c4c9e89cad`（只读 sibling worktree）。
  - `auto-web/master`: `f5ea2536d5`（只读 sibling worktree）。
  - `auto-explorer` 主检出正在执行 Explorer-018（不动），本案仅以 `git archive` 只读快照验证 `origin/main@6d99e2f13a` 与 `33bdf18296`。
- 授权范围：用户 2026-12-23 指令“建立一个新的修复计划，并执行修复”。暂不推送远端。

## 5. 详细设计

1. **次级 `widget App` 文件过滤**（`crates/auto-ui-tools/src/rust_ui.rs`，必要时同步 `a2r_linux_pkg.rs`）：
   - 新增辅助判定 `is_secondary_app_file(path, front_dir)`：当 `front_dir/app.at` 存在时，扫描其他 `.at` 文件是否包含顶层 `widget App` 定义（忽略注释与字符串），若包含则跳过，并在全部 `collect_at_files(&front_dir)` 消费者前一致过滤。
2. **`json.stringify(...)` 降层**（`crates/auto-ui-compiler/src/ui_gen/rust.rs`）：
   - 与 `json.encode(...)` 对齐，支持对象字面量、变量、字段访问、数组等表达式发射为 `serde_json::to_string(...)`。
3. **容器 `col` 等元素 `onfocus` 支持**（`crates/auto-ui-compiler/src/ui_gen/rust.rs`）：
   - 在 `View::Focusable` 封装处将 `onfocus` / `on_focus`（含无参及带参变体）写入 `on_focus: Some(...)`，支持与 `onkeydown` 共享同一 `Focusable` 或独立存在。
4. **类型与借用精确降层**（`crates/auto-ui-compiler/src/ui_gen/rust.rs` 及必要时 `rust_ui.rs`）：
   - 根据 Step 3 实测复现的每一条 `rustc` 错误逐类修复根因（严禁针对应用名或文件名的特判/空壳绕过）。

### 规范增量

- SD-01 · 修改 `docs/specs/runtime/native-codegen-semantics.md`：记录 `front_dir` 存在 `app.at` 时排除次级 `widget App` 探针文件、`json.stringify` 降层语义、容器 `onfocus` 绑定及本案修正的借用/动态 JSON 数值降层规则。关联 AC-01、AC-02。

## 6. 测试设计与验证凭据

`RUSTC_WRAPPER=""`，产物集中于 `plan-artifacts/plan-287/`：

- **V-01（阻断解除与基线复现）**：已通过。同步 `auto-parser/main@e7a09b4ecd` 后，`cargo test --offline -p auto-ui-runtime --lib -- surface_client clipboard file_drop file_hover autodown_editor` 16/16 passed（`0.09s`）；`emit-aunix-a2r-app --features linux-x11` 在基线复现：`notes` 5 错误、`explorer-base` 4 错误、`explorer-origin` 35 个初始错误（清理探针/语法类错误后共暴露额外 65 个错误）。
- **V-02（新增快速单测）**：已通过（r2 修复提交 `33a85b2b` / 变基 `3a709ab1`）。
  - `auto-ui-tools`: `plan287_collect_front_entry_files_excludes_secondary_app`、`plan287_has_top_level_widget_app_lexer_edges`、`plan287_rewrite_route_a_json_list_binding_and_module_fn_vec_value`、`test_collect_at_files_skips_pac` — 4/4 passed（`0.04s`，wall `25.25s`）。
  - `auto-ui-compiler`: 新增 `plan287_json_stringify_onfocus_codepoint_and_input_onenter`、`plan287_text_styled_formats_numeric_value_field`、`plan287_ref_loop_var_nested_api_field_and_let_str_clone`（含对称 `else` `.clone()` 断言）、`plan287_per_arm_isolation_active_value_and_str_list_locals`。
- **V-03（6 目标发射与构建矩阵 + `checked-a2r` 负控，`verify-r2`）**：已通过。
  - `notes`（`4e3d47e302`，`--emitter auto` → `rust-ui`）：基线 5 错误 → **0 错误**，`cargo build --locked --offline --bin autonix-notes` 通过（`1m 33s`），ARM64 `ELF64` / `DYN` / `AArch64`（`main.rs` `594183b171c9417c0d00c9f9b03ecef74cd246dd7caa533e638a7664d3c92573`、`Cargo.lock` `67a96d25113e4eb9d94409f17397a1727732267ada0acef962cf854f0e883e19`、`autonix-notes` `00295a9d064277f92e6f8f684ffdfb67a14a2ca5197fd94d527cf4a6d6519951`）。
  - `explorer-origin`（`origin/main@6d99e2f13a`，`--emitter auto` → `rust-ui`）：基线 35（+65）错误 → **0 错误**（解析 11 文件，排除两份 `plan013_*_probe.at`），`cargo build --locked --offline --bin autonix-explorer` 通过（`35.48s`），ARM64 `ELF64` / `DYN` / `AArch64`（`main.rs` `b310a20f1f8bb8c980545a5487020a676db0d119469d5d24f827fb55ee9c1276`、`Cargo.lock` `b9b858c7e6727d4f24ee9563d5f8358cbb67392905e7109a3d30224cf652872a`、`autonix-explorer` `33d61c47b73263e32bedee5dcac7047aeeb05fdb8f9b6c25d887860999d58671`）。
  - `explorer-base`（`33bdf18296`，`--emitter auto` → `rust-ui`）：基线 4 错误 → **0 错误**。
  - `config`（`ebdc161c34`，`--emitter auto` → `rust-ui`）：**0 错误**。
  - `launcher`（`ca9de3b285`，`--emitter rust-ui`）：**0 错误**（注：`--emitter auto` 在 `checked-a2r` 阶段提前报既有的 `verify.ownership-required`：`l1`，未进入 `should_auto_fallback_to_rust_ui`）。
  - `term`（`80aabc1835`，`--emitter rust-ui`）：**0 错误**（注：`--emitter auto` 在 `checked-a2r` 阶段提前报既有的 `source.age.structure`：`app.at:39` `var tab_ids List<int> = []`，与 OS-110 采用 `--emitter rust-ui` 封装一致）。
  - 负控：`neg_notes_checked_a2r_rc=1`（`source.unsupported`），`neg_explorer_checked_a2r_rc=1`（`source.age.component-package-unresolved`）。
- **V-04（受影响单测集，r2 实测）**：已通过。`auto-ui-compiler --lib` 1,218 passed / 0 failed / 2 ignored（`1.37s`，wall `8.75s`）；`auto-ui-tools --test plan285_native_api` 5/5 passed（`0.17s`，wall `18.67s`）；`auto-ui-runtime --lib`（同步子集）16/16 passed（`0.07s`，wall `31.71s`）。

## 7. 验收标准

- AC-01 · work · `OS110-RUST-UI-CODEGEN` 所列 Notes 与 Explorer 基线报错全部清零，两款原样源码完成离线 `cargo check` 与 ARM64 ELF64 链接。
- AC-02 · work · `OS108-EXPLORER-A2R-EMITTER-GAPS` 全部五类缺口在 Explorer `origin/main`（含 PLAN-013/014）原样源码下清零并完成离线构建，无特判/空壳绕过。
- AC-03 · work · `launcher`、`config`、`term` 发射检查 0 错误；`auto-ui-runtime` 同步回归单测、`auto-ui-compiler` 与 `auto-ui-tools` 受影响测试全部通过；触面零新增编译告警。
- AC-04 · review · 独立复审回查每处修复、单测、样本来源与负控，核查无越界修改产品 `.at` 源码或 `auto-lang`。
- AC-05 · merge · 合入 `auto-ui/master`，同步更新 `native-codegen-semantics.md` 与报告，通过 symlink 守卫清理 worktree。

## 8. 执行步骤

工作树：`/home/zpm/autostack/.wt/ui-287/auto-ui`（分支 `plan-287-dev`，Plan 529 同组平铺 `auto-lang`/`auto-parser`/`auto-web`/`auto-down` 只读 sibling worktree）。

- [x] T-01 · work · 解除 `auto-ui-runtime` 编译阻断，构建 `emit-aunix-a2r-app` 并在 Notes 与 Explorer 只读快照上复现基线报错清单。V-01，AC-01/02。
- [x] T-02 · work · 在 `rust_ui.rs` / `rust.rs` 修复次级 `widget App` 排除、`json.stringify` 降层与容器 `col` `onfocus` 支持。V-02/03，AC-02。
- [x] T-03 · work · 逐项修复 Notes 与 Explorer 复现的剩余借用/类型/动态 JSON/输入事件 `rustc` 错误，并更新 SD-01 规范增量。V-02/03，AC-01/02。
- [x] T-04 · work · 补齐快速单测，跑通 `auto-ui-compiler`/`auto-ui-tools`/`auto-ui-runtime` 受影响测试与 5 款首发应用 A2R 发射/检查/链接矩阵。V-02/03/04，AC-01/02/03。
- [x] T-05 · review/merge · 独立复审 r2 `PASS` 与快进合入归档。AC-04/05。

## 9. 复审记录

2026-12-23 · stage: new · PLAN-287 r1 · outcome: pass · next: work（用户已授权创建计划并执行修复）。基线 `auto-ui/master@ab6284461d`、`auto-parser/main@e7a09b4ecd`。
2026-12-23 · stage: work · PLAN-287 r1 · outcome: pass · next: review · 提交 `plan-287-dev@a7e5fd1a179290f1dcc0c41fcf2bc19eb0f1dda8`（工作树 `/home/zpm/autostack/.wt/ui-287/auto-ui`，已更新 SD-01 `docs/specs/runtime/native-codegen-semantics.md`）。T-01..T-04 全部通过：`notes` / `explorer-origin` / `explorer-base` / `config` 在 `--emitter auto`（回落 `rust-ui`）下 0 错误，前两者完成 ARM64 ELF64 离线构建；`launcher` / `term` 在 `--emitter rust-ui` 下 0 错误（`--emitter auto` 提前止步于既有 `checked-a2r` 诊断，未扩面修改 `should_auto_fallback_to_rust_ui`）。保留 `.wt/ui-287/` 供独立 `/auto-plan:review`。
2026-12-23 · stage: review · PLAN-287 r1 · outcome: needs_fix · next: work · 审查提交 `a7e5fd1a`，阻断项 `B-01`（`active_str_list_locals`/`active_value_locals` 跨臂泄漏）、`B-02`（`has_top_level_widget_app` 未忽略字符串与块注释边界）、`B-03`（`rewrite_route_a_json_list_binding` 跨函数泄漏与嵌套 `])`），详见 [plan-287.md](../../reviews/plan-287.md)。
2026-12-23 · stage: review · PLAN-287 r2 · outcome: pass · next: merge · 复审绑定 `33a85b2b54421597d1c7f9deee2106d29f63bf65`（变基等价 `3a709ab1279c86ad2e7642734e776c7f409873bb`），`B-01..B-03` 与 `N-01`/`N-02`/`N-04` 及 SD-01 对齐全部关闭；落盘 ARM64 ELF64 与 `checked-a2r` 负控复核通过，AC-01..AC-04 全部 PASS，详见 [plan-287.md](../../reviews/plan-287.md)。
2026-12-23 · stage: merge · PLAN-287 r1 · checkpoints: prepared, landed, canonical_verified, archived · 合入提交 `master@27feab575accf05ace2ee1c7f6b5463db27d6e01`（快进合入；`git range-diff` 等价 `a7e5fd1a=93e20a50`、`33a85b2b=3a709ab1`）；SD-01 SHA-256 `c9f49f1769f35713c504210131e6816f3a198734049f23fb12b79222cc574a3a`（`specs.json` 未触动）；变基后门禁单测：`auto-ui-compiler --lib` 1,218/0（`1.32s`，wall `7.89s`）、`auto-ui-tools --lib` 4/0（`0.03s`，wall `22.62s`）、`plan285_native_api` 5/0（`0.19s`，wall `18.66s`）、`auto-ui-runtime --lib --test-threads=1` 16/0（`0.14s`，wall `0.55s`；并行时剪贴板竞争 15/1）。报告见 [plan-287.md](../../reports/plan-287.md)。
2026-12-23 · stage: merge · PLAN-287 r1 · checkpoint: cleaned · `.wt/ui-287/` 下 5 棵工作树经 symlink 守卫（0 链接）移除并删空组目录，已合入分支 `plan-287-dev` 已用 `branch -d` 删除，临时目录 `plan-artifacts/plan-287/` 已清理；`spark-desktop-parity`、`Explorer-018`、`parser-021` 均未触动，远端未推送。

## 10. 待澄清事项

- `auto-launcher` 安装态契约（`OS109-SECOND-ACTIVATION-NEW-INSTANCE`、`OS109-LAUNCHER-LIST-IGNORES-PACKAGES-ROOT`）、`auto-term` 真窗重验与侧车绑定（`OS110-TERM-EXPLICIT-CWD`、`OS110-TERM-SIDECAR-UNBOUND`）、`auto-os-config` Linux 系统信息与主题读回（`OS109-CONFIG-SYSTEM-INFO-EMPTY`、`OS109-CONFIG-THEME-READBACK`）、`Cargo.lock` `chrono` 归属及 Win D06 远端标签不在本案范围内，另行跟踪。
- 若复现时发现必须修改产品 `.at` 源码或 `auto-lang` crate 的根因，立即暂停并回报请求范围裁定。
