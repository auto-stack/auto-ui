# PLAN-300（AACE-U2）交付报告：零 RACE `ui980` 直连宿主投影与 AACE AAV 实时桌面交互闭环

- **计划**：[PLAN-300](../plans/archive/300-aace-u2-live-aav-desktop-projection.md)（`r1`，已归档）
- **独立终审**：[plan-300.md](../reviews/plan-300.md)（`final pass`，`reviewed_commit: f96e6211`，复审提交 `331f909e`）
- **交付仓与分支**：`auto-ui` / `master`（基线 `f7676b6b`）
- **关联抽查**：`auto-os@693a74c`（`PLAN-157` 阶段 1 复审加固 #2–#3：`rel_path` 交叉校验 + 裸 `--aace-sdk-root` 拒收，独立复审抽查 `PASS`）
- **只读依赖基线**：`auto-lang@8fa5460e5f`（`v0.6-M8.5`）、冻结离线 SDK `plan-artifacts/plan-1526/sdk-v1`（`m8.aace-sdk/1`, `sdk_digest=d44380cd6153ec87...`, `race_crates_count=0`）

## 交付内容

1. **`AaceAavEngine` 视图文本投影与 `UI-299` 复审加固**（`crates/auto-ui-runtime/src/ui/aace_aav_engine.rs`）：
   - 提取组件 `view` 块内的文本叶模板（`extract_view_text_templates` / `interpolate_template`），提供 `render_texts`、`render_texts_from_state` 与 `text_template_count`，并在 `dispatch_bridge` 返回 `Some(rendered_texts)`。
   - **加固 #1**：`mount()` 在写入实例槽前快照 `self.instances` 与 `self.next_generation`，`sync_all_instances()` 失败时原子回滚。
   - **加固 #2**：`parse_widget_hir` 以 `intrinsic ... { symbol: "module.global.get:..." }` 声明序交叉校验并重排 `globals`，消除全局初始化函数顺序偏移风险。
2. **零 RACE `ui980` 宿主直连与 `NodeDesktopBridge::load_aace_aav`**（`crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`、`src/lib.rs`）：
   - 经 7 个私有 `lane_*` 包装将全文件全部 6 处业务 `av_call`（`open_lane`、`apply_initial_snapshot`、`apply_value`、`step_lane`、`refresh_texts`、`close_lane`）在 `is_aace_aav()` 时直连进程内 `hook_open` / `hook_apply_*` / `hook_poll_event` / `hook_close`，并跳过 `install_ui980_lane()`；`can_dispatch_to_current_lane()` 对 `AaceAav` 放行。
   - 实现 `NodeDesktopBridge::load_aace_aav` 与零 RACE 视图描述符提取（`extract_aace_view_descriptor`，支持 `.Inc` / `Inc` 与单行/多行按钮），全程零 `ace_core`/`ace_av`/`ui980` DLL 调用。
   - 暴露公开入口 `run_ace_node_desktop_aace_aav_entry`（`ace-bridge` 门控，缺省 fail-closed）。
3. **`run_vm.rs` 真实窗口接线**（`crates/auto-ui-tools/src/run_vm.rs`）：
   - `AUTO_UI_IMPL=auto && AUTO_UI_ENGINE=ace` 默认直接进入 `run_ace_node_desktop_aace_aav_entry` 实时桌面窗路径（保留 `AUTO_UI_AACE_HEADLESS_VERIFY=1` 无头快检与 `aace.ui/theme-dsl-unsupported` 具名诊断，`race_invocations == 0`）。

## 验证结果与耗时（debug/test profile，独立终审复跑）

| 用例 / 范围 | 条件 | 耗时 | 结论 |
|---|---|---:|---|
| `ace_node_desktop::...::plan300_extract_aace_view_descriptor_parses_single_and_multiline_buttons` | `sdk-v1` | `0.010s` | PASS (`<=10s`) |
| `ace_node_desktop::...::plan300_node_desktop_bridge_aace_aav_open_click_refresh_close_zero_race` | `sdk-v1` | `2.463s` | PASS (`<=10s`) |
| `ace_node_desktop::...::plan300_*`（未设 SDK 优雅跳过） | 未设 `AUTO_AACE_SDK_ROOT` | `0.006s` / `0.007s` | PASS (`<=10s`) |
| `aace_aav_engine::tests::plan299_decode_hir_and_on_handlers_match_counter_shape` | `sdk-v1` | `0.009s` | PASS (`<=10s`) |
| `aace_aav_engine::tests::plan299_live_frozen_sdk_counter_six_handlers_zero_race_and_atomic_reject` | `sdk-v1` | `2.475s` | PASS (`<=10s`) |
| `ace_node_desktop::...::concurrent_apply_hooks_write_to_calling_threads_session`（默认 `rust` 轨） | 默认 | `0.009s` | PASS |
| `run_vm::...::plan157_*`（4 例）+ `plan299_*`（2 例） | `sdk-v1` | `0.006s`–`2.238s` | 6/6 PASS |
| `run_vm::plan146_package_entry_tests::`（12 项默认 `rust` 轨用例） | 默认 | `0.032s` | 12/12 PASS |
| `auto-os` `ace_host::tests::p157_*`（4 例，含 `rel_path` 与裸旗标拒收） | 离线伪 SDK | `0.002s`–`0.023s` | 4/4 PASS |

## 剩余边界与后续

- 原始未改字节的 `002-counter/src/front/app.at` 与 AutoOS 5 壳面在冻结 `sdk-v1` 下的唯一剩余阻塞现已收敛至 `auto-lang` 上游 **`AACE-L1`**（反引号 f-string、`text` 换行、`pub theme`、`view` 层 `for` 作用域、`var x = []` 及 `std.json`）。
- 复审报告记录的 4 项非阻塞优化（统一引号感知 `view` 扫描器、`found_name` 提前退出、`theme-dsl-unsupported` 专项单测、`resolve_optional_path_flag` 重复旗标扫描）留归 Wave 2 收口。
