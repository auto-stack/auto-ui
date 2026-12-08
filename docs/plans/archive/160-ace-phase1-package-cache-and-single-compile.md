# PLAN-160: ACE Phase 1 (`SP1-B` + `SP1-C`) — `auto-ui` 包桥单次编译与 `ManagedStore` 持久化缓存

- **关联设计**: [Design 76 §4.1](../../../auto-lang/docs/design/76-ace-demand-driven-streaming-pipeline.md)
- **实施路线**: [ACE 三阶段路线 Phase 1](../../../auto-lang/docs/design/strategy/ace-demand-driven-streaming-roadmap.md)
- **上游基线**: `auto-lang` `PLAN-1305` (`admit_unit_mir`, `WidgetCacheStore`, `save_to_cache`, `restore_from_cache`)
- **状态**: `completed` (SP1-B 宿主合并完成；SP1-C 随后在 `master` 执行重编、基准与 E2E)
- **日期**: 2026-12-08

## 1. 目标

1. **消除双次全量编译**（`ace_package_bridge.rs` + `live.rs`）：
   - `PackageStateEngine::new_with_root` 在冷编译时优先运行一次 `compile_age_package_widget_runtime`，直接复用同一个 `AgePackageCompilation` 构造 `LivePackage`（不再先跑 `compile_package` 再重跑 `compile_age_package_widget_runtime`）。
   - 仅当 `compile_age_package_widget_runtime` 返回 `source.age.widget-runtime-*` 或组件无状态/带参数时，才回退 `compile_package`。
2. **接入 `ManagedStore` 持久化缓存**（`ace_package_bridge/cache.rs`）：
   - 默认缓存路径：`<LOCALAPPDATA>/auto-lang/ace-widget-cache`（支持 `AUTO_AV_CACHE=0` 禁用、`AUTO_AV_CACHE_DIR=<dir>` 指定目录、`AUTO_AV_CACHE_DIAG=1` 输出命中/未命中与耗时日志）。
   - 冷编译后将 `WidgetProgram` 与 `CachedBridgeMeta` 批量写入 `ManagedStore`；二次启动先按 `compute_widget_package_cache_key` 命中恢复（对每个函数单元走 `verify_abc` 重验）并直接构建 `PackageStateEngine` + `RootNodeMeta`。
3. **`SP1-C` `auto-edit` 实测与 E2E 闭环**：
   - 重建 `auto-ui-tool.exe`（`--release` 与 debug，`--features ape-av`），实测 `auto-edit` 冷启动 vs 热重启耗时与命中统计，全部 `auto-edit` E2E 全绿。

## 2. 涉及文件

- `crates/auto-ui-runtime/src/ui/ace_package_bridge.rs`
- `crates/auto-ui-runtime/src/ui/ace_package_bridge/live.rs`
- `crates/auto-ui-runtime/src/ui/ace_package_bridge/file_directory.rs`
- `crates/auto-ui-runtime/src/ui/ace_package_bridge/file_mutation.rs`
- `crates/auto-ui-runtime/src/ui/ace_package_bridge/file_open.rs`
- `crates/auto-ui-runtime/src/ui/ace_package_bridge/cache.rs`（新增）
- `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`

## 3. 验收清单

- [x] `PackageStateEngine::new_with_root` 冷编译消除重复全包编译，并在 `source.age.widget-runtime-*` 回退时关闭 `live_package` 保持语义等价。
- [x] `ace_package_bridge::cache::tests` 验证冷写 → 热命中（跳过全量前端编译）→ 篡改 chunk 后 fail-closed 自愈（2/2 通过，修改/新增文件零新警告）。
- [x] `auto-ui-runtime` 集成测试对比 `master` 基线零退化：
  - `--features ace-bridge --lib ace_package_bridge`：2 passed, 0 failed。
  - `--features ace-bridge --test plan111_package_text_input`：1 passed, 0 failed。
  - `--features ace-bridge --test plan143_package_view_compat`：1 passed, 0 failed。
  - `--features ace-bridge --test plan114_widget_packages -- --test-threads=1`：51 passed, 10 failed（10 项均已确认属于 `master`/上游既有失败：5 项直接测 `generate_package_sfc`，1 项 `checked_focus_requests` 与 4 项 `p122_launcher_*` 在 `master` 基线亦同位置失败且不受 `AUTO_AV_CACHE=0` 影响）。
  - 注：`plan980_closure_window::p107_package_bridge_replays_pointer_floats_in_the_entry_instance` 为上游 `auto-lang` commit `25fe0111ac` 引起的既有失败。
- [ ] `SP1-C`：合并 `master` 后重建 `auto-ui-tool.exe`（`release` + `debug`, `--features ape-av`）并实测 `auto-edit` 冷/热启动与 E2E 全绿（记录于 `ace-demand-driven-streaming-roadmap.md`）。
