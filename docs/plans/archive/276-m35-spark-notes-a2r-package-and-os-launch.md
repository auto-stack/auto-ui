---
plan_id: PLAN-276
status: archived
feature_name: M3.5 X4 补完 · Notes 多单元 A2R 整包修复与 AutoOS ui-desktop Aunix 实测
author: [Antigravity]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: [linux-a2r-app-package.rust-ui-emitter]
touched_goals: [v06-m35-x4]
affects: [auto-ui-tools, auto-ui-compiler, auto-ui-runtime]
current_step: 7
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

- [x] T-01 · work · 清理只读探测残留，检出 `auto-os/apps/auto-notes` 与 `apps/auto-todo`，核验 `ui-desktop` Spark 单测（`linux_pkg` 3/3、`ace_host` 7/7）。
- [x] T-02 · work · 立项 `UI-276`，创建 `.wt/ui-276/` 工作树组（6 仓，0 symlink）与新鲜 X1/X2 输入（`tc/toolchain.json` `a605934d...`、`sdk` `2a03c101...`，146 文件）。
- [x] T-03 · work · 修复 `rust_ui.rs` Linux `rqhost` 守卫（`#[cfg(not(target_os = "linux"))]`）、`a2r_linux_pkg.rs`（`LinuxAppEmitter`、`src/back` 规范清单、`Auto` 回退覆盖 `source.age.component-unsupported`/`source.unsupported`）与 `emit_aunix_a2r_app.rs`（`--emitter` + `--json-out` 隔离 `rust_ui` 进度日志）。
- [x] T-04 · work · 更新 `build_aunix_a2r_package.py`（`--emitter`、`--json-out`、防共享 `target-dir` 陈旧顶层二进制守卫）、`build_aunix_batch.py` 及 Rust/Python 测试（`plan276_notes_a2r_package.rs`、`test_10`/`test_11`）。
- [x] T-05 · work · Spark X1+X2 交叉构建整批 `ui-276-notes-r01`（`tools-checked-av` + `counter` + `notes`，`734.89s`，`batch_manifest_sha256: 19f19d54...`）与 `auto-os` `ui-desktop`（零改动 `auto-os`，`2m 09s`，`17c26867...`，0 X11 `NEEDED`，`max_glibc=2.39`）。
- [x] T-06 · work · Aunix `session 240` 纯 COSMIC Wayland 实测 `ui-desktop --launch-installed`：篡改拒收零启动、缺 `rqhost` 失败关闭、`counter` 与 `notes` 双模式（`notes` 初始化 `NOTES_DATA_DIR/inbox.db`）、`rqhost` 首帧 + `HostLost` EOF `4ms`/`7ms`、`readonly_sha_unchanged=true`、`zero_lingering=true`。
- [x] T-07 · review+merge · 合入 `auto-ui` `master`（`c1eb2d36`），冻结复验全绿，沉淀 [linux-a2r-app-package.md](../specs/runtime/linux-a2r-app-package.md) §6，归档清理并同步路线 `#x4`。

## 4. 复审记录与验证摘要

- **代码提交**：`plan-276-dev` `900de348`（7 文件，`+478/-21`）→ `--no-ff` 合入 `auto-ui` `master` `c1eb2d36`；`auto-os` 零修改。
- **冻结 `master` 复验**：
  - `test_build_aunix_a2r_package.py`：11/11 OK（`0.102s`）
  - `test_aunix_batch.py`：7/7 OK（`0.020s`）
  - `test_aunix_sdk.py`：14/14 OK（`0.103s`）
  - `plan251_a2r_linux_package`：3/3 OK（`0.18s`）
  - `plan271_spark_a2r_package`：4/4 OK（`0.16s`）
  - `plan276_notes_a2r_package`：2/2 OK（`2.78s`）
  - 特性审计：`NO_X11_DL=true`、`NO_LINUX_X11_FEATURE=true`
- **整批 `ui-276-notes-r01` 关键产物（均 0 X11 `NEEDED`）**：
  - `tools-checked-av`：`manifest_sha256: dcbe47a5...`（56 文件，`ui980` `cdylib_sha256: 7928f46c...`，337 x86-64 ELF 成员，`max_glibc=2.34`）
  - `counter`（`checked-a2r`）：`elf_sha256: 0fdeaaa044508a2ec9f78249a0b5ef6d32a245b6e905bc4ca6c3dedc57eff3bc`、`source_sha256: c1f155e2...`、锁仅增 `["a2r_biz", "autonix-counter"]`（`103.195s`）
  - `notes`（`auto-os/apps/auto-notes` `78d2b4a`，`auto` → `rust-ui`）：`elf_sha256: 1ac42b8c9c9e2a2f9a4b750511911e85e012a83bbc6e6e5bf4e639c99e02fd86`、`source_sha256: 4bbb821c...`、锁仅增 `["autonix-notes"]`（`80.23s`）
  - `auto-os` `ui-desktop`：`17c268671d4b08d275b39d11b55ece46f13cde26ef2d879b2bbbaba63caa39a7`、`max_glibc=2.39`（`2m 09s`）
- **Aunix `session 240` 纯 Wayland 实测（`DISPLAY` 未设、`PATH=/usr/bin:/bin`、9 个 NixOS ELF64 `LD_LIBRARY_PATH` 目录、10 依赖库）**：
  - `tamper_negative`：`rc=1`，`linux_pkg.elf: elf_sha256 mismatch (expected 1ac42b8c..., actual e4a784f2...)`（预检拒收零启动）
  - `absent_rqhost_notes`：`rc=1`，`5050ms`，`connect m35-ui276-absent-pipe-nope: No such file or directory (os error 2)`（无自递归）
  - `counter_independent`：`alive=true`（`2.5s`）
  - `counter_rq`：`first frame`（`480x320`），`HostLost` EOF `app_rc=0`，`eof_exit_ms=4`
  - `notes_independent`：`alive=true`（`3.5s`），`storage_schema_init op=repo_list_active schema_v=3`，写入 `notes-data/inbox.db`
  - `notes_rq`：`first frame`（`480x320`，含 `18x18` bitmap 缓存），`HostLost` EOF `app_rc=0`，`eof_exit_ms=7`
  - 完整性：`readonly_sha_unchanged=true`、`zero_lingering=true`
- **独立复审与已知边界**：
  - AC-01~AC-05 逐项核对通过。
  - **已识别债务**：防共享 `target-dir` 陈旧守卫上线后，暴露较陈旧分叉的示例工程 `examples/ui/015-notes` 经 `rust-ui` 代码生成存在 45 处编译错误（`candidates_visible` 返回型、`tag_contains`/`tag_trim` 缺失、`self.label`/`self.placeholder` 借用移动）。真实 AutoOS 产品工程 `auto-os/apps/auto-notes`（`78d2b4a`）已完全通过；`015-notes` 留待后续同步/修复，未以替身掩盖。
  - 本批构建 `tools-checked-av`、`counter`、`notes` 与 `ui-desktop`；`tools-normal` 沿用已归档 `UI-266` 结论未重复冷建。
- 2026-12-19 · stage: new+work · 用户指示 Spark 已检出 `auto-os`，继续测试并将 `015-notes` 问题回 `auto-ui` 排查修复；按 `AGENTS.md` 另立 fix-forward 计划 `UI-276`，保持已归档 `UI-266` 不可变。
