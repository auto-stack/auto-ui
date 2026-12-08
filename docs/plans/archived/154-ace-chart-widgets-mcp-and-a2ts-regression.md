---
plan_id: PLAN-154
status: archived
feature_name: 修复 Plan 1275 合入导致的 chart_widgets ACE Native MCP 与 Vue A2TS 回归
author: [Antigravity]
created_at: 2026-12-08
updated_at: 2026-12-08
plan_revision: 1
current_step: 4
total_steps: 4
depends_on: [PLAN-139, PLAN-147, PLAN-153]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-154 修复 Plan 1275 合入导致的 chart_widgets ACE Native MCP 与 Vue A2TS 回归

## 1. 背景与根因

`c5f66863`（auto-lang Plan 1275）将 Windows Vue 默认切换到 ACE A2TS 并退役了旧 VM UI/后端入口，导致 `chart_widgets` 在 `master` 上出现回归并阻塞 PLAN-148：

1. **A2TS 对象/动态值与文本扫描原语回归（`auto-lang`）**：
   - `a2x-ts/src/lower/widget_json.rs`: `widget_json_enabled()` 额外门控了 `json.value/1` 能力，导致未使用 `json.parse` / `Http.get_json` 的组件在读取对象字段（`ObjectGet` / `ObjectCtor` / `ObjectSet` / `DynCast`）时被 `a2x.unsupported-expr` 拒绝。
   - `a2x-ts/src/lower/mod.rs`: `trace_symbol(target)` 在 `text_scan_symbol(target)` 之前匹配，误将 `semantic_view.rs` 登记为 `"hir.text.scan"` 的 `__ace_text_trim` / `__ace_text_trim_len` / `__ace_text_upper` 降为 `a2x_mark_b()`（整数 `2`），触发运行期 `A2xTrap: cannot free a non-text value: 2`。
   - `ace-core/src/source/http_ops.rs` & `a2x-ts/src/lower/mod.rs`: `is_widget_http_symbol` 仅放行 `get-json`/`post-json`/`put-json`/`delete`，拒绝 `auto-charts` 使用的 `Http.post`（`auto.http.post.v1`）。
2. **ACE Native 桌面缺少 AutoUI MCP 与退出/状态闭环（`auto-ui`）**：
   - `AUTO_UI_ENGINE=ace` 走 `AceNodeDesktopWindow` -> `run_app_with_theme` -> `TickWrap<C>`，未按 `AUTOUI_MCP_PORT` 启动 `mcp_server` 与快照/动作/截图轮询，也未消费 `ace_widget_host::requested_exit_code()` 与 `Component::state_snapshot()`。
   - `packages/chart-widgets/scatter_chart.at`: 修订号解析使用 `var revF float = parse_decimal(...); var rev int = revF`（在 ACE 严格包通道报 `expected i32, found f32`），且 SVG 属性使用了下划线写法（`stroke_width`/`text_anchor`/`font_size`/`fill_opacity`）。
3. **测试与运行器适配（`auto-ui`）**：
   - `tests/product/wayland_session.py` 在 Windows 未默认设置 `AUTO_UI_ENGINE=ace`。
   - `crates/auto-ui-tools/tests/chart_widgets_package.rs` 的 `v04` / `v08` 仍按 legacy 独立 `.vue` 文件断言，未适配 Windows 默认 ACE 自包含 `App.vue` 输出。

## 2. 实施范围

- `auto-lang`（分支 `plan-154`）：
  - `experimental/ace/crates/a2x-ts/src/lower/widget_json.rs`
  - `experimental/ace/crates/a2x-ts/src/runtime/widget_json.js`
  - `experimental/ace/crates/a2x-ts/src/lower/mod.rs`
  - `experimental/ace/crates/a2x-ts/src/runtime/rt_body.js`
  - `experimental/ace/crates/a2x-ts/src/runtime/rt_decl.d.mts`
  - `experimental/ace/crates/a2x-ts/src/runtime/mod.rs`
  - `experimental/ace/crates/core/src/source/http_ops.rs`
  - `experimental/ace/crates/a2x-ts/tests/ts_widget_host.rs`
- `auto-ui`（分支 `plan-154`）：
  - `crates/auto-ui-runtime/src/ui/iced/renderer/host.rs`
  - `crates/auto-ui-runtime/src/ui/iced/renderer/devtools.rs`
  - `crates/auto-ui-runtime/src/ui/ace_node_desktop.rs`
  - `crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js`
  - `packages/chart-widgets/scatter_chart.at`
  - `tests/product/wayland_session.py`
  - `tests/product/verify_chart_widgets.py`
  - `crates/auto-ui-tools/tests/chart_widgets_package.rs`

## 3. 验收标准与实测收据

- AC-01：`cargo test -p ace-a2x-ts -p ace-a2x-core` 在 `auto-lang` 全通过（含 `ts_widget_host` 6/6，含 3 条 PLAN-154 回归用例）。
- AC-02：`cargo test -p auto-ui-tools --test chart_widgets_package --test plan1275_windows_ui_retirement` 全通过（`chart_widgets_package` 8/8，`plan1275_windows_ui_retirement` 2/2）。
- AC-03：`tests/product/verify_chart_widgets.py` 在 Windows 上全部 16/16 用例通过（均 ≤10 秒）：
  - Native ACE + AutoUI MCP（`release/auto-ui-tool.exe`）：`four-charts` (7.148s)、`signed-baseline-oracle` (5.337s)、`migrated-024-charts` (5.387s)、`autocharts-consumer` (3.845s)、`narrow-visual` (4.499s)、`scatter-selection` (3.601s)、`scatter-reopen-negative` (6.509s)、`exit` (3.855s)。
  - Vue A2TS + Playwright：`four-charts` (3.328s)、`signed-baseline-oracle` (2.244s)、`migrated-024-charts` (1.563s)、`autocharts-consumer` (1.746s)、`narrow-visual` (2.656s)、`scatter-selection` (2.659s)、`scatter-reopen-negative` (2.705s)、`exit` (1.578s)。
- AC-04：双仓完成独立复审、合入 `master`、归档本计划并清理 `.wt/ui-154/`，且在 `master` 上复验通过。
