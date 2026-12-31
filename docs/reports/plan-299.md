# PLAN-299（AACE-U1）交付报告：纯 Auto AACE AAV 组件执行引擎、主题包解析与双轨收口

- **计划**：[PLAN-299](../plans/archive/299-aace-u1-pure-auto-aav-engine-and-theme-resolution.md)（`r1`，已归档）
- **独立终审**：[plan-299.md](../reviews/plan-299.md)（`final pass`，`reviewed_commit: fdfd038b`，复审提交 `85dba185`）
- **交付仓与分支**：`auto-ui` / `master`（基线 `5a84e46b`）
- **只读依赖基线**：`auto-lang@8fa5460e5f`（`v0.6-M8.5`）、冻结离线 SDK `plan-artifacts/plan-1526/sdk-v1`（`m8.aace-sdk/1`, `sdk_digest=d44380cd6153ec87...`, `race_crates_count=0`）

## 交付内容

1. **纯 Auto AACE AAV 组件引擎**（`crates/auto-ui-runtime/src/ui/aace_aav_engine.rs`）：
   - 仅依赖中性 L04 `auto_host_runtime::aace_cli`（零 RACE crate 依赖，`race_invocations() == 0`）。
   - 以 `env_clear()` 隔离驱动冻结 `m8.aace-sdk/1` 的 `bin/aac1053-compile.exe`（`verify` + `mir`/`.abc`）与 `bin/aav age-dispatch`，解析 HIR `__aac_init_*` / `__age_handler_*` 与源码 `on { .Msg -> ... }` 映射，强制校验 `STATUS=OK`、`CODE=ok`、`REJECTED=0`、`LIVE_ALLOCS=0` 及 stderr `MN-COLL` 零泄漏，异常/未知事件原子保旧。
2. **跨平台 `BridgeEngine::AaceAav` 接线**（`crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`）：
   - 解除平台门控（Linux + Windows 均可用），实现 `mount`/`read_all`/`dispatch` 与 `engine_name = "aace-aav"`。
3. **主题包定位与 `run_vm.rs` 双轨收口**（`crates/auto-ui-tools/src/run_vm.rs`）：
   - 新增 `discover_aace_theme_package` 定位官方 `packages/themes/themes.at`（根因 E），在冻结 SDK 暂不支持 `pub theme` 时输出具名 `aace.ui/theme-dsl-unsupported`。
   - 修复单文件名空父目录边界（`non_empty_parent`），并将 `AUTO_UI_IMPL=auto && AUTO_UI_ENGINE=ace` 接线至 `AaceAavEngine`（含 `AUTO_UI_ACE_ENTRY_TRACE` `race_invocations=0` 见证）。

## 验证结果与耗时（debug/test profile，独立终审复跑）

| 用例 / 范围 | 条件 | 耗时 | 结论 |
|---|---|---:|---|
| `aace_aav_engine::tests::plan299_decode_hir_and_on_handlers_match_counter_shape` | `sdk-v1` | `0.008s` | PASS (`<=10s`) |
| `aace_aav_engine::tests::plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` | `sdk-v1` | `2.527s` | PASS (`<=10s`) |
| `run_vm::...::plan299_discover_aace_theme_package_resolves_counter_themes_at` | `sdk-v1` | `0.007s` | PASS (`<=10s`) |
| `run_vm::...::plan299_live_frozen_sdk_run_vm_headless_aav_mount_records_zero_race` | `sdk-v1` | `2.155s` | PASS (`<=10s`) |
| `run_vm::...::plan157_*`（4 例） | `sdk-v1` | `0.008s`–`0.021s` | 4/4 PASS |
| `run_vm::plan146_package_entry_tests::`（12 项默认 `rust` 轨用例） | 默认未设 SDK | `0.038s` | 12/12 PASS |

## 剩余边界与后续

- 原始未改字节的 `002-counter/src/front/app.at` 仍依赖 `auto-lang` 上游 `AACE-L1`（反引号 f-string、`text` 换行与 `pub theme` 解析）及共享窗口 `ui980` 视图投影接线（归 `OS PLAN-157` 阶段 2 与 Wave 2）。
- 复审报告中的 5 条非阻塞改进建议（`mount` 失败快照回滚、`module.global.get` 索引交叉核验、含逗号字符串转义、`theme-dsl-unsupported` 专项单测、`.abc` 缓存清理）留归 Wave 2 一并收口。
