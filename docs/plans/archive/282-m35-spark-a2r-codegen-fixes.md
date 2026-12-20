---
plan_id: PLAN-282
status: archived
feature_name: "M3.5 Spark A2R 代码生成修复（Explorer / Launcher / Config）与 PLAN-1411 同步"
author: [Antigravity]
created_at: 2026-12-20
updated_at: 2026-12-20
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui/compiler, auto-ui/dialect, auto-ui/tools]
current_step: 6
total_steps: 6
---

# PLAN-282 · M3.5 Spark A2R 代码生成修复（Explorer / Launcher / Config）与 PLAN-1411 同步

## 0. 变更摘要

集中修复阻断 Spark 首发三款应用（`auto-explorer`、`auto-launcher`、`auto-os-config`）A2R 发射与编译的四处 `auto-ui` 上游缺陷，并离线同步 `Cargo.lock` 对齐 `auto-lang@b7b4c0f26`（含 `PLAN-1411`）。

## 1. 目标

1. 离线同步 `auto-ui/Cargo.lock` 至 `auto-lang` `b7b4c0f26`（仅本地 workspace path crate），以 `--locked --offline` 构建 `auto-ui-tool` 与 `emit-aunix-a2r-app`。
2. 解除 Explorer UTF-8 切片 panic 与 `package::package` 误解析，以及 `--emitter auto` 在 `CheckedA2r` 边界处的回落缺失。
3. 修复 Launcher `rust-ui` 生成的 `HostSnapshot`（`split` / `len` / 下标）、`used[best] = 1` 与 `PickCat(c)` 编译错误。
4. 支持 Config `collection_browser.at` 事件参数中的 `if <cond> { <then> } else { <else> }` 与下标索引 `e.ms_checked[oi]`。

## 2. 架构方案

| 组件 | 修复点 |
|---|---|
| `Cargo.lock` | 离线同步 `ace-source-ast`、`ace-frontend-autoparser` 等本地路径 crate。 |
| `crates/auto-ui-compiler/src/ui_gen/rust.rs` | `:11360` 字节安全切片及全文件同类审计；`HostSnapshot` `split`/`str_list`/`len`/下标类型跟踪；`array_locals` 下标赋值；`String` 事件参数强制转换与 `if/else` 事件参数降层。 |
| `crates/auto-ui-tools/src/a2r_linux_pkg.rs` | `collect_front_at_files` 跳过 `package.at`/`pac.at`；`LinuxAppEmitter::Auto` 扩展 `RustUi` 回落条件（保持 `CheckedA2r` 严格拒绝）。 |
| `crates/auto-ui-dialect/src/grammar/view.rs` | `parse_event_arg` 支持 `[index]` 下标与 `if ... { ... } else { ... }` 表达式。 |

## 3. 技术栈

Rust、`auto-ui-dialect`、`auto-ui-compiler`、`auto-ui-tools`（`linux-x11`）、Linux AArch64（Spark）。

## 4. 需求分析与背景调查

- [Explorer-008](../../../auto-explorer/docs/plans/008-m35-spark-file-manager.md)：`--emitter rust-ui` 在 `rust.rs:11358:35` panic（`'æ'` 字节边界）；`--emitter auto` 误解析 `package.at` 报 `source.syntax: module package::package: expected fn, found name`。
- [Launcher-004 报告](../../../auto-launcher/docs/reports/plan-004.md)：`--emitter auto` 报 `PickCat` 缺失且未回落；`--emitter rust-ui` 报 `used[best]=1`、`PickCat(c)` 及 `HostSnapshot` 7 处错误。
- [Config-017 报告](../../../auto-os-config/docs/reports/plan-017.md)：`collection_browser.at:312, 427` 报 `unsupported event argument 'if'`。
- [PLAN-1411 报告](../../../auto-lang/docs/reports/plan-1411.md)：`auto-lang` 已合入 AV 受检组件懒编译模型类型一致性修复（`dc141b387` / 归档 `b7b4c0f26`）。

## 5. 详细设计

1. **`rust.rs` UTF-8 安全切片**：将 `out[j..(j + 2).min(out.len())]` 改为 `bytes.get(j..j + 2)` 并对比 `Some(b"&&")` / `Some(b"||")`，同步审计同类字节下标切片。
2. **`a2r_linux_pkg.rs`**：`collect_front_at_files` 跳过 `package.at` 与 `pac.at`；`LinuxAppEmitter::Auto` 对 `source.age.component-unsupported`、`source.unsupported`、`source.age.component-package-unresolved` 及 `a2r.emit: button ` / `references missing ACE handler` 回落到 `RustUi`（`CheckedA2r` 保持严格）。
3. **Launcher `rust-ui`**：
   - `HostSnapshot(payload)`：参数类型 `str` 注册 `declared_locals`，`str.split(...)` 产出 `"str_list"`，`"str_list"[i]` 产出 `"str"`，`len()` 发射 `.len() as i32`。
   - `used[best] = 1`：`array_locals`（`Vec<serde_json::Value>`）下标赋值包裹非 `Value` 右值为 `serde_json::json!(...)` 并强转下标 `usize`。
   - `PickCat(c)`：循环变量传入期望 `String` 的消息变体时按值类型转换。
4. **Config 事件参数**：
   - `view.rs::parse_event_arg` 支持 `[expr]` 与 `if <cond> { <then> } else { <else> }`。
   - `rust.rs` 支持事件参数中的 `if <cond> { <then> } else { <else> }` 表达式生成。

### 规范增量

SD-01：无对外破坏性规范变更（修复既有语法/代码生成缺陷并对齐 `auto-lang` 锁文件），`supersedes_spec_components` 与 `new_spec_components` 保持为空。

## 6. 测试设计

- **V-01（单元与集成）**：
  - `cargo test --locked --offline -p auto-ui-dialect --lib`（含 `if/else` 与 `[oi]` 事件参数新单测）
  - `cargo test --locked --offline -p auto-ui-compiler --lib`（含 UTF-8 `'æ'` 条件、Launcher `HostSnapshot`/`used[best]`/`PickCat`、`if/else` 事件参数新单测）
  - `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --lib`（含 `collect_front_at_files` 与 `Auto` 回落新单测）
  - `cargo test --locked --offline -p auto-ui-tools --features linux-x11 --test plan271_spark_a2r_package`
- **V-02（三款真实应用发射与离线编译）**：
  - 使用新构建 `emit-aunix-a2r-app --emitter auto --target spark-arm64-dev` 发射并离线 `cargo check`/`cargo build` 验证 `auto-launcher`、`auto-explorer`、`auto-os-config`。

当前状态：已执行并合入 `master`（`d00d849d13e1c9f7ceae530efe9ed71461f2652d`）；Launcher emit/`cargo check`/`cargo build` 全部通过；Explorer/Config emit 通过，剩余 `PLAN-027` 门控与运行时/多 store 缺口已如实记录于 [plan-282.md](../reports/plan-282.md)。

## 7. 验收标准

- **AC-01 · work**：`Cargo.lock` 仅变更本地 path crate 依赖，`--locked --offline` 构建工具成功。
- **AC-02 · work**：`V-01` 四组测试全部通过，新增回归覆盖四处缺陷。
- **AC-03 · work**：`V-02` 三款应用均无原阻断错误，记录各款实际 emit 与编译终态。
- **AC-04 · review**：独立复审差异、无调试输出与新增告警。
- **AC-05 · merge**：合入 `master`、归档并清理 `.wt/ui-282` 与 `plan-artifacts/plan-282/auto-ui`。

## 8. 执行步骤

- [x] T-01 · work · 建 `ui-282` 四仓 worktree 组并离线同步 `Cargo.lock`。AC-01。
- [x] T-02 · work · 修复 `rust.rs:11360` UTF-8 切片与 `a2r_linux_pkg.rs` manifest 过滤/`Auto` 回落。AC-02。
- [x] T-03 · work · 修复 Launcher `HostSnapshot`/`used[best]`/`PickCat` 生成错误。AC-02。
- [x] T-04 · work · 修复 Config 事件参数 `if/else` 与 `[oi]` 下标解析与生成。AC-02。
- [x] T-05 · work · 构建工具、跑 `V-01` 与 `V-02`（三款真实应用 emit + 离线编译）。AC-02、AC-03。
- [x] T-06 · review/merge · 独立复审、合入 `master`、归档及守卫清理。AC-04、AC-05。

## 9. 复审记录

- 2026-12-20 · stage: new · PLAN-282 r1 · outcome: pass · next: work
- 2026-12-20 · stage: review/merge · commit `d00d849d13e1c9f7ceae530efe9ed71461f2652d` · outcome: PASS · report: [plan-282.md](../reports/plan-282.md) · review: [plan-282.md](../reviews/plan-282.md)

## 10. 待澄清事项

若 Explorer 或 Config 的发射产物在修复上述四项后仍出现 >5 类复杂 Rust 编译错误，停止并交回规划模型。
