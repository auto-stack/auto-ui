---
plan_id: PLAN-276
status: executing
feature_name: M3.5 X4 补完 · Notes 多单元 A2R 整包修复与 AutoOS ui-desktop Aunix 实测
author: [Antigravity]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: [v06-m35-x4]
affects: [auto-ui-tools, auto-ui-compiler, auto-ui-runtime]
current_step: 1
total_steps: 7
---

# [PLAN-276] M3.5 X4 补完 · Notes 多单元 A2R 整包修复与 AutoOS ui-desktop Aunix 实测

## 0. 变更摘要

Spark 已检出 `auto-os`（`0d30af3`，含 `apps/auto-notes` `78d2b4a` 与 `apps/auto-todo` 子模块）。本案作为已归档 `UI-266`（X4）的 fix-forward 计划，在 `auto-ui` 中修复多单元 `store` / `api: "rust"` 应用（`examples/ui/015-notes` 与真实 `auto-os/apps/auto-notes`）的 Linux A2R 整包发射链路及 `rust_ui` Linux `RenderBase::Rq` 自递归隐患，并将 `notes`（`required: true`）纳入批量交叉构建，最终在 Aunix 纯 Wayland 上使用真实 `auto-os` `ui-desktop --launch-installed` 验证 `counter` 与 `notes` 的预检拒绝与双窗口启动。

## 1. 目标

1. 修复 `crates/auto-ui-tools/src/rust_ui.rs:3690` Linux `RenderBase::Rq` 缺失 `#[cfg(not(target_os = "linux"))]` 保护（避免预编译包缺独立 `rqhost` 时自递归孵化）。
2. 为 `emit-aunix-a2r-app emit` 新增 `--emitter <auto|checked-a2r|rust-ui>`（默认 `auto`）：完整保留 `checked-a2r`（`002-counter`、`plan251_service_counter`）行为；对 `store`/`api: "rust"` 多单元应用使用隔离暂存目录调用 `rust_ui::generate_rust_ui` 发射独立纯 Wayland（或 `linux-x11` 开发目标）`autonix-<app_id>` crate，绝不改写源工程目录，不删依赖、不以替身充数。
3. 在 Spark 交叉构建 `autonix-notes`（`015-notes` 及 `auto-os/apps/auto-notes`）、`autonix-counter` 与 `auto-os` `ui-desktop`（零修改 `auto-os`），验证批构建包含 `notes`（`required: true`）全绿。
4. 在 Aunix `session 240` 纯 COSMIC Wayland 上实测 `ui-desktop --launch-installed`（篡改拒收零启动、`counter` 与 `notes` 的 `independent`/`rq`、缺 `rqhost` 失败关闭、只读包零写入与 `ZERO_LINGERING`）。

## 2. 验收标准

| ID | 通过条件 |
|---|---|
| AC-01 | `rust_ui.rs` Linux `RenderBase::Rq` 加 `#[cfg(not(target_os = "linux"))]` 且现有单测通过。 |
| AC-02 | `emit-aunix-a2r-app` 与 Python 脚手架支持 `--emitter auto|checked-a2r|rust-ui`，`plan251`/`plan271`/`plan276` 与 Python 单测全绿，`NO_X11_DL=true`、`NO_LINUX_X11_FEATURE=true`。 |
| AC-03 | Spark X1+X2 交叉构建 `notes`（`required: true`）、`counter`、`tools-normal`、`tools-checked-av` 与 `auto-os` `ui-desktop`，均为 ELF64 x86-64、零 X11 `NEEDED`、`max_glibc <= 2.42`，锁审计通过。 |
| AC-04 | Aunix `session 240` 纯 Wayland 实测 `ui-desktop --launch-installed` 预检拒收、`counter` 与 `notes` 双模式及 `HostLost` EOF、只读包零写入、`ZERO_LINGERING`。 |
| AC-05 | 独立复核后合入 `auto-ui` `master`，沉淀规范，归档清理并同步路线 `#x4` 注记。 |

## 3. 执行步骤

- [x] T-01 · work · 清理只读探测残留，检出 `auto-os/apps/auto-notes` 与 `apps/auto-todo`，核验 `ui-desktop` Spark 单测。
- [ ] T-02 · work · 立项 `UI-276`，创建 `.wt/ui-276/` 工作树组与新鲜 X1/X2 输入。
- [ ] T-03 · work · 修复 `rust_ui.rs` Linux `rqhost` 守卫与 `a2r_linux_pkg.rs` / `emit_aunix_a2r_app.rs` 的 `rust-ui` 发射路径，处理 `015-notes` 与 `auto-notes` 交叉编译问题。
- [ ] T-04 · work · 更新 `build_aunix_a2r_package.py`、`build_aunix_batch.py` 及 Rust/Python 测试。
- [ ] T-05 · work · Spark 交叉构建含 `notes`（`required: true`）全批与 `auto-os` `ui-desktop`。
- [ ] T-06 · work · Aunix `session 240` 纯 Wayland 实测 `ui-desktop --launch-installed` 正负控、`counter` 与 `notes` 双模式、`NOTES_DATA_DIR`/XDG 与只读完整性。
- [ ] T-07 · review+merge · 复核、合入、冻结复验、规范沉淀、归档清理并同步路线。

## 4. 复审记录

- 2026-12-19 · stage: new+work · 用户指示 Spark 已检出 `auto-os`，继续测试并将 `015-notes` 问题回 `auto-ui` 排查修复；按 `AGENTS.md` 另立 fix-forward 计划 `UI-276`，保持已归档 `UI-266` 不可变。
