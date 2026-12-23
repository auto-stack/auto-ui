---
plan_id: PLAN-287
status: executing
feature_name: "M3.5 Spark A2R rust-ui 发射器与运行时缺口修复（Notes 与 Explorer）"
author: [Antigravity]
created_at: 2026-12-23
updated_at: 2026-12-23
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/native-codegen-semantics.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler, auto-ui/tools, auto-ui/runtime]
current_step: 0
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

## 6. 测试设计

全部待执行（`RUSTC_WRAPPER=""`，产物集中于 `plan-artifacts/plan-287/`）。

- **V-01（阻断解除与基线复现）**：在 `.wt/ui-287/auto-ui` 运行 `cargo test -p auto-ui-runtime --lib -- surface_client clipboard file_drop file_hover autodown_editor` 确认 `auto-parser` 同步后编译通过；构建 `emit-aunix-a2r-app --features linux-x11` 并对 `auto-notes`、`auto-explorer@origin/main`、`auto-explorer@33bdf18296` 复现基线报错清单。
- **V-02（新增快速单测）**：`auto-ui-compiler` 与 `auto-ui-tools` 新增单测（每例 <10s，无嵌套 Cargo/rustc），覆盖次级 `widget App` 过滤、`json.stringify`、`col(onfocus: ...)`、动态 JSON 数值比较/传参/绑定、`&String == String`、`&str` 默认值、输入框 `on_change`。
- **V-03（5 应用发射与构建矩阵）**：
  - `notes`、`explorer (origin/main)`：`emit --emitter auto` → `cargo check --offline` → `cargo build --locked --offline` → `readelf -h` → `sha256sum`（要求 0 错误）。
  - `explorer (33bdf18296)`、`launcher`、`config`、`term`：`emit --emitter auto` → `cargo check --offline`（要求 0 错误、零回归）。
- **V-04（受影响单测集）**：`cargo test --offline -p auto-ui-compiler --lib` 与 `cargo test --offline -p auto-ui-tools --test plan285_native_api` 及新增 PLAN-287 单测。

## 7. 验收标准

- AC-01 · work · `OS110-RUST-UI-CODEGEN` 所列 Notes 与 Explorer 基线报错全部清零，两款原样源码完成离线 `cargo check` 与 ARM64 ELF64 链接。
- AC-02 · work · `OS108-EXPLORER-A2R-EMITTER-GAPS` 全部五类缺口在 Explorer `origin/main`（含 PLAN-013/014）原样源码下清零并完成离线构建，无特判/空壳绕过。
- AC-03 · work · `launcher`、`config`、`term` 发射检查 0 错误；`auto-ui-runtime` 同步回归单测、`auto-ui-compiler` 与 `auto-ui-tools` 受影响测试全部通过；触面零新增编译告警。
- AC-04 · review · 独立复审回查每处修复、单测、样本来源与负控，核查无越界修改产品 `.at` 源码或 `auto-lang`。
- AC-05 · merge · 合入 `auto-ui/master`，同步更新 `native-codegen-semantics.md` 与报告，通过 symlink 守卫清理 worktree。

## 8. 执行步骤

工作树：`/home/zpm/autostack/.wt/ui-287/auto-ui`（分支 `plan-287-dev`，Plan 529 同组平铺 `auto-lang`/`auto-parser`/`auto-web`/`auto-down` 只读 sibling worktree）。

- [ ] T-01 · work · 解除 `auto-ui-runtime` 编译阻断，构建 `emit-aunix-a2r-app` 并在 Notes 与 Explorer 只读快照上复现基线报错清单。V-01，AC-01/02。
- [ ] T-02 · work · 在 `rust_ui.rs` / `rust.rs` 修复次级 `widget App` 排除、`json.stringify` 降层与容器 `col` `onfocus` 支持。V-02/03，AC-02。
- [ ] T-03 · work · 逐项修复 Notes 与 Explorer 复现的剩余借用/类型/动态 JSON/输入事件 `rustc` 错误，并更新 SD-01 规范增量。V-02/03，AC-01/02。
- [ ] T-04 · work · 补齐快速单测，跑通 `auto-ui-compiler`/`auto-ui-tools`/`auto-ui-runtime` 受影响测试与 5 款首发应用 A2R 发射/检查/链接矩阵。V-02/03/04，AC-01/02/03。
- [ ] T-05 · review/merge · 独立复审与合入交接（本轮仅完成至 `execution_done`，不跳过复审直接归档）。AC-04/05。

## 9. 复审记录

2026-12-23 · stage: new · PLAN-287 r1 · outcome: pass · next: work（用户已授权创建计划并执行修复）。基线 `auto-ui/master@ab6284461d`、`auto-parser/main@e7a09b4ecd`。

## 10. 待澄清事项

- `auto-launcher` 安装态契约（`OS109-SECOND-ACTIVATION-NEW-INSTANCE`、`OS109-LAUNCHER-LIST-IGNORES-PACKAGES-ROOT`）、`auto-term` 真窗重验与侧车绑定（`OS110-TERM-EXPLICIT-CWD`、`OS110-TERM-SIDECAR-UNBOUND`）、`auto-os-config` Linux 系统信息与主题读回（`OS109-CONFIG-SYSTEM-INFO-EMPTY`、`OS109-CONFIG-THEME-READBACK`）、`Cargo.lock` `chrono` 归属及 Win D06 远端标签不在本案范围内，另行跟踪。
- 若复现时发现必须修改产品 `.at` 源码或 `auto-lang` crate 的根因，立即暂停并回报请求范围裁定。
