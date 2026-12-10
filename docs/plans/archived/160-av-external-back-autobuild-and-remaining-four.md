---
plan_id: PLAN-160
status: archived
feature_name: AV 外部后端自动构建与剩余 4 项验证收口
author: [Antigravity]
created_at: 2026-12-09
updated_at: 2026-12-10
plan_revision: 2
current_step: 5
total_steps: 5
depends_on: [PLAN-159]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-160 AV 外部后端自动构建与剩余 4 项验证收口

## 0. 变更摘要

2026-12-09 r1。针对 [PLAN-159](archived/159-av-full-matrix-reverification-and-diff.md) 全量复测中剩余的 4 项未出窗目标（`demo/027-file-manager`、`app/jade-edit`、`app/os-config`、`host-gallery/ui-gallery`）：
1. 在 `auto-ui-tools/src/run_vm.rs` 补齐 `back: { project: "..." }` 外部 Rust 后端 cdylib 自动构建与 profile 对齐（匹配宿主 `debug`/`release`），并兼容仓库内外路径 relocatable 暂存编译，不再要求用户手工进入后端目录预执行 `cargo build`。
2. 使用 `--release` 冻结二进制对上述 4 项进行定向探针验证，再以统一冻结 `--release` 工具链重跑全量 71 项矩阵并产出与 `PLAN-155` 对照报告。

## 1. 执行步骤

- [x] T-01 建立 PLAN-160 计划文档与独立工作树（`.wt/plan-160/auto-ui`）。
- [x] T-02 在 `crates/auto-ui-tools/src/run_vm.rs` 实现外部后端 cdylib 自动构建、verbatim 路径剥离、`auto-lang` 相对路径重定位、`sccache` 失败回退与单测；在 `ace_source_prep.rs` / `ace_package_bridge.rs` / `vue.rs` 补齐兄弟模块加载、`__age_store_call_*` 回退与 `AUTO_UI_ENGINE=ace` 画廊过滤。
- [x] T-03 使用 `--release` 探针验证 `demo/027-file-manager`、`app/jade-edit`、`app/os-config`、`host-gallery/ui-gallery`（4/4 全部 `SHOT exit=0` 并完成首屏截图核验）。
- [x] T-04 合并主分支（`a45d6ce1`）、冻结统一 `--release` `auto.exe` + `auto-ui-tool.exe` 重跑全量 71 项并输出对比报告。
- [x] T-05 更新并归档 PLAN-160，清理工作树与临时分支。

## 2. 交付与独立复审结论

- **合入提交**：`auto-ui@a45d6ce1`（`crates/auto-ui-tools/src/run_vm.rs`、`crates/auto-ui-tools/src/vue.rs`、`crates/auto-ui-runtime/src/ui/ace_source_prep.rs`、`crates/auto-ui-runtime/src/ui/ace_package_bridge.rs`）。
- **单测验证**：
  - `auto-ui-tools --lib run_vm::plan146_package_entry_tests::plan160_`（3/3 通过）
  - `auto-ui-tools --lib plan633` + `plan160_ace_gallery_skips_fullstack_and_missing_modules`（全部通过）
  - `auto-ui-runtime --features ace-bridge --lib ui::ace_source_prep::tests::u3_`（4/4 通过，含 `u3_useweb_loads_plain_sibling_use_module`）
- **冻结 `--release` 工具链**：
  - `auto.exe` (`2772376f15ca4eaedc6b4789998a1f5d8690cbf2abf69f2ebb94cc409b8d028f`, 基于 `auto-man@eb53cc1` + 隔离 `auto-lang@0706245fb6`)
  - `auto-ui-tool.exe` (`17e272d6c9e33458173e6caaa3f3030b87a8fdf79c82ddb6e330a79a735a9c86`, 基于 `auto-ui@a45d6ce1` + 隔离 `auto-lang@0706245fb6`)
- **全量 71 项复测结果（`PLAN-155` 36/71 → `PLAN-160` 67/71）**：
  - `PLAN-159` 剩余的 4 项全部出窗且耗时大幅下降：`demo/027-file-manager` (3.937s)、`app/jade-edit` (4.454s)、`app/os-config` (5.354s，验证自动构建并加载 `auto_os_config_back.dll`)、`host-gallery/ui-gallery` (12.759s)。
  - 上游 `auto-lang@c4851dff63..0706245fb6` + `auto-ui@f1f45706a0..1d9105b4`（`PLAN-1310`/`PLAN-162`）引入 4 项后续跟进失败：`demo/041-auto-edit` 与 `app/018-book-reader`（`LazyStartup` 下 `file_dialog` 缺 `self`，关闭 `AUTO_AV_LAZY=0` 可出窗）、`app/jade-garden`（`daemonHealth().wait` `future` 字段访问报错）、`app/015-notes`（`NotesStore::FpEditDraft` 无 `msg` 参数注解）；另上游 `PLAN-1310` `compute_handler_store_closure` 仍需补全同组件 `.Msg` 传递闭包，现由 `ace_package_bridge.rs` 的全量回退兜底。
- **交付产物**：[对比画廊](file:///D:/autostack/plan-artifacts/plan-160/auto-ui/index.html) · [复测报告](file:///D:/autostack/plan-artifacts/plan-160/auto-ui/report.md) · [结果 CSV](file:///D:/autostack/plan-artifacts/plan-160/auto-ui/results.csv)。
