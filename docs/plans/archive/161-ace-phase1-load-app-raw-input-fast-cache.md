# PLAN-161: ACE Phase 1 (`SP1-B2`) — `load_app` 原始输入快速缓存与前门短路

- **关联设计**: [Design 76 §4.1](../../../auto-lang/docs/design/76-ace-demand-driven-streaming-pipeline.md)
- **实施路线**: [ACE 三阶段路线 Phase 1](../../../auto-lang/docs/design/strategy/ace-demand-driven-streaming-roadmap.md)
- **上游基线**: `auto-lang` `PLAN-1305` (`f14a6e06e4`)，`auto-ui` `PLAN-160` (`f8b36502`)
- **状态**: `completed`
- **日期**: 2026-12-08

## 1. 问题与目标

`PLAN-160` 已将 `PackageStateEngine::new_with_root` 自身的热重启恢复压至 `1.50s`（较冷编译 `26.8s–42.4s` 提速 17 倍），但 `auto-edit` 实测从启动到 MCP 就绪仍需 `10.3s–11.2s`，因为进入了 `PackageStateEngine` 之前，[load_app](../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs#L4273) 仍每次重复执行 ~7.1s 的源码预处理（`ace_source_prep` + `discover_and_append_front_packages` + 多次 `project_age_package_unit` CST 全文件解析）。

本计划在不放松任何安全边界（每次命中仍对全部 `ManagedStore` 函数单元走完整 `verify_abc` 重验，且对全部被监听源文件及目录集合做严格 SHA-256 校验）的前提下，增加原始输入快速缓存（`app-fast-v1`）：

1. **`ace_package_bridge/cache.rs`**：
   - 增加线程局部监听文件收集器（`begin_app_read_recording` / `record_watched_file`）。
   - 在 `<cache_dir>/app-fast-v1/<fast_key>.json` 原子持久化 `AppFastManifest`（含 `entry`、`pkg_key`、`backend_entry`、`front_modules`、`back_files` 与全部 `watched_files` 的 `(path, sha256)`）。
   - 命中时校验 `front_modules`/`back_files` 目录枚举与全部 `watched_files` 的字节 SHA-256，全部一致后直接按 `pkg_key` 调用 `try_restore_bridge_by_key`（经 `ManagedStore` + `verify_abc`）并构造 `PackageStateEngine`。
2. **文件读取登记**（`ace_source_prep.rs`、`ace_widget_packages.rs`、`ace_back_api.rs`、`ace_back_api_legacy.rs`、`ace_route.rs`、`ace_package_sfc.rs`）：
   - 在非测试的原始文件读取点登记 `read_watched_string` / `record_watched_file`，完整覆盖 `pac.at`、`src/front/*.at`、本地依赖与传递依赖、`stylekit`、`bps` 与 `src/back/*.at`。
3. **`ace_package_bridge.rs` & `ace_node_desktop.rs`**：
   - 新增 `NodeDesktopBridge::load_app_in`，在冷启动时记录读取清单并写入 `AppFastManifest`，二次热重启在未增删改文件时直接走前门短路；保持 `merged`/`split`/`photo` 后端绑定及路由/AC/A2R 边界完全一致。

## 2. 验收清单

- [x] `cargo test -p auto-ui-runtime --features ace-bridge --lib -- ace_package_bridge::cache::tests app_fast_cache_hits_and_invalidates_on_edit_or_new_file` 全绿（2/2 PASS：含 `bridge_cache_roundtrip_reuses_live_program_and_recovers_from_corruption`、`app_fast_cache_hits_and_invalidates_on_edit_or_new_file`），且 `ace_package_bridge` + `app_fast_cache` 共 3/3 PASS，改动文件零新增编译警告。
- [x] `cargo test -p auto-ui-runtime --features ace-bridge --test plan111_package_text_input --test plan143_package_view_compat -- --test-threads=1`（先运行 `ace_node_desktop_window --prep-only` 并设置 `ACE_NODE_DESKTOP_PREPARED_RUSTC`）：2/2 PASS（`plan111_a_routed_page_text_input_writes_the_bound_field` 1/1、`plan143_v02_selected_package_view_todo_input_switch_and_close` 1/1）。
- [ ] `auto-ui-tool.exe`（`release` + `debug`，`--features ape-av`）重编与 `SP1-C` 基准/全套 E2E（合并至 `master` 后于 `SP1-C` 步骤执行）。
