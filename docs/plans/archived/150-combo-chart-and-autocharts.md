---
plan_id: PLAN-150
status: archived
feature_name: ComboChart 柱线组合图与 AutoCharts
author: [Codex]
created_at: 2026-12-07
updated_at: 2026-12-09
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [PLAN-139, PLAN-148]
supersedes_spec_components: [docs/specs/ui/chart-widgets.md, ../../../auto-charts/docs/specs/charts/basic-capabilities.md]
new_spec_components: []
touched_goals: [PLAN-150]
---

# PLAN-150 ComboChart 柱线组合图与 AutoCharts

## 0. 变更摘要

2026-12-07 r1 立项；2026-12-09 完成 T-01..T-07 全流程、四轨与独立 Oracle 实测、T-06 独立复审（`pass`）及 `main`/`master` 合入归档（`archived` 7/7）。

## 1. 目标

在 AutoCharts 用一个有序类别列和两列同单位数值显示实际柱和目标线，单一 Y 轴支持同类别双值检查和可保存导出。

## 2. 架构方案

复用 `ChartFrame` 与 `chart_geom` 实现 `ComboChart`（`chart_widgets` `0.5.0`），柱线共享有序类别槽位与包含零基线的连续有符号 Y 值域。为 `auto-ui-tool` 增加 `serve-back <api.at> [port]` 子命令替代已退役的 VM HTTP 启动入口，并将 13 文件包快照同步至 `auto-charts/vendor/chart_widgets/`。

## 3. 技术栈

AutoLang `.at`（显式 `SampleRec`/`HeaderRow` 命名记录与 `ComboRow`/`ComboTick`）、包严格解析、语义主题与 SVG（位置式 `text <expr> { ... }` 兼容 VM/Iced、ACE-Vue 与静态 `gen-vue`）、`auto-ui-runtime::back_proxy` HTTP 后端及四轨无人值守验收集。

## 4. 需求分析与背景调查

- AutoUI 基线：`master@b82cfce4`（已含 PLAN-148 与 PLAN-149 `chart_widgets` `0.4.0`）。
- AutoCharts 基线：`main@1d893e9`（已含 PLAN-148 `schema_version: 3` 与 `/api/v1/histogram/*`）。
- 相关规范：[ChartWidgets 正式规范](../../specs/ui/chart-widgets.md) · [AutoCharts 基础能力](../../../../auto-charts/docs/specs/charts/basic-capabilities.md) · [扩展策略 §3.6](../../design/autoui/component-library-extension-strategy.md#36-图表扩展顺序)。

## 5. 详细设计与实施结果

- **`auto-ui-tool serve-back`** (`crates/auto-ui-tools/src/bin/auto_ui_tool.rs`): 新增 `serve-back <api.at> [port]`，托管 `auto_ui_runtime::back_proxy`，输出 `READY http://127.0.0.1:<port>/apps/charts` 并监听 stdin EOF 干净退出。
- **`ComboChart` `0.5.0`** (`packages/chart-widgets/combo_chart.at`):
  - 输出稳定行 ID `r_<i>`（保持重复类别独立可区分）、`slotX`/`slotW`/`bw`/`bx`/`cx`/`cy`，保证 `bx + bw/2 == cx`。
  - 共享连续有符号 Y 轴（必含 0）与 `{1,2,5}·10^k` 刻度；`ToggleBar`/`ToggleLine` 隐藏单系列时保留同一 Y 域、双隐藏提示 `"两系列均已隐藏（坐标与数据已保留）"` 并保留坐标上下文。
  - 预计算 `actionId = "r_<i>@<activeRevision>"` 绑定实例 ID 与数据修订号，键盘导航与 MCP 共用同路径；`paramError` 对缺列/重复列/坏数值/空值分别具名拒错。
- **`AutoCharts` 消费端** (`src/back/{chart_project.at,api.at}`, `src/front/app.at`, `vendor/chart_widgets/`):
  - 同步 `0.5.0` 全套 13 文件至 `vendor/chart_widgets/`，与 `packages/chart-widgets/` SHA-256 逐字节一致。
  - 修复 `src/front/app.at` 未命名记录（改为 `SampleRec` / `HeaderRow`），新增 Combo 页签、三列互斥映射与单位输入、错误保留最后有效图。
  - 后端新增 `/api/v1/combo/validate`、`/api/v1/combo/save`（`schema_version: 4`）、`/api/v1/combo/export`（含 XML 标题转义与目录写拒绝保全），`get_project`/`list_projects` 兼容 v1/v2/v3/v4。

### 规范增量

| delta_id | 动作 | 规范目标 | 结论 |
| --- | --- | --- | --- |
| SD-01 | modify | `docs/specs/ui/chart-widgets.md` | 已记录 `ComboChart` `0.5.0` 合同、`examples/chart-widgets-combo`、`v13`/`v14` 门禁及跨端 SVG 文本约定 |
| SD-02 | modify | `auto-charts/docs/specs/charts/basic-capabilities.md` | 已新增 §8 ComboChart 三列映射、v4 工程、`/api/v1/combo/*` 端点及 `serve-back` 托管说明 |

## 6. 实测验收收据

- **V-01 / V-02 / V-03（包单元测试）**:
  - `cargo test -p auto-ui-tools --test chart_widgets_package -- --test-threads=4`（含 `v13_combo_chart_shared_signed_domain_center_alignment_and_duplicate_labels` 与 `v14_combo_chart_legend_toggle_readback_stale_revision_and_dual_instance`）→ **14 passed; 0 failed**（`91.41s`）。
  - `packages/chart-widgets/` vs `auto-charts/vendor/chart_widgets/`：**13/13 文件 SHA-256 逐字节一致**（`SYNCED_FILES_SHA256_MATCH: 13`）。
- **V-04（AutoCharts ACE 与独立 Oracle + Vue E2E）**:
  - `python tests/ace_acceptance.py -v`（`test_01`–`test_05`，含 Combo 导入/保存 v4/删源 CSV 重开/SVG 导出）→ **5 passed in 20.552s — OK**。
  - `python tests/basic/probe_combo.py --rebuild-vue`（`serve-back` 启动与 EOF 端口回收、`err_cell`/`err_dup_col`/`err_bad_col`、XML `Weekly <&> "Output"` 转义、SVG `y(0)` 与 `bx + bw/2 == cx` 对账、`err_export_write` 原文件保全、v1/v2/v3 兼容、Playwright Vue E2E）→ **pass (`vue_e2e: true`)**；截图 `autocharts-combo-vue.png` 已核。
- **V-03 / V-05（四轨跨平台实测，全用例运行时 `<= 10.0s`，无残留进程/端口）**:
  - **Track 1 — Win Native VM (`AUTOUI_DIRECT_VM_TOOL=1`)**: `combo-selection` (`7.408s`, `stale_after_bump_rejected=true`), `combo-reopen-negative` (`6.332s`), `narrow-visual` (`3.673s`), `sparkline-selection` (`6.608s`) 全 PASS；已核 `0-native-combo-selection.png`、`0-native-combo-selection-empty.png`、`0-native-narrow-visual.png`、`0-native-sparkline-selection.png`。
  - **Track 2 — Win Vue (`playwright` + `mcp`)**: `combo-selection` (`1.569s` PW / `9.154s` MCP), `combo-reopen-negative` (`1.509s` PW / `2.937s` MCP), `narrow-visual` (`1.511s` PW / `8.715s` MCP), `sparkline-selection` (`1.487s` PW / `5.204s` MCP) 全 PASS；已核浅/深色窄屏与组合图实拍。
  - **Track 3 — Linux Native Wayland (Aunix `192.168.29.131`)**: 独立交叉编译 `auto-ui-tool`（`target/x86_64-unknown-linux-gnu/release/auto-ui-tool`，0 个 X11 符号）搭配制品 `auto` 组包通过 `aunix_wayland_suite.py --stage all`（admit 96 文件 + elf + smoke + negative + 14/14 图表用例 + `file_dialog`；`combo-selection` `6.292s`、`combo-reopen-negative` `1.636s`、`narrow-visual` `2.341s`、`sparkline-selection` `4.649s`；`lingering_processes: 0`）。注：`prepare_autoui_linux.py` 调用兄弟仓 `D:/autostack/auto-man` 编译 `--no-default-features --features core` 因预存 `cmd_watch.rs:529` 编译错误受阻（不修改计划外仓库，改由计划核准复用制品库 `wsl-glibc235-bins/auto` 与新编 Linux `auto-ui-tool` 完成全量 Aunix 验收）。
  - **Track 4 — Linux Vue (`WSL Ubuntu-22.04`, `playwright` + `mcp`)**: `combo-selection` (`6.816s` PW / `8.145s` MCP), `combo-reopen-negative` (`5.746s` PW / `1.653s` MCP), `narrow-visual` (`6.486s` PW / `8.181s` MCP), `sparkline-selection` (`1.572s` PW / `5.001s` MCP) 全 PASS；已核 WSL Chromium 浅/深窄屏与组合图实拍。

## 7. 执行步骤清单

- [x] T-01 核对包和真实入口（工作树、基线与 `auto-ui-tool serve-back` 验证完成）
- [x] T-02 实现组件和独立校验（`ComboChart` `0.5.0`、`examples/chart-widgets-combo`、`examples/chart-widgets-narrow`、`v13`/`v14` 14/14）
- [x] T-03 接入首个消费者（`auto-charts` v4/`serve-back`、`ace_acceptance.py` 5/5、`probe_combo.py` + Vue E2E）
- [x] T-04 完成四轨产品验收（Win Native / Win Vue / Aunix Wayland / WSL Linux Vue 全通过并核截图）
- [x] T-05 准备交接证据和规范（SD-01/SD-02、strategy §3.6/§7、SHA-256 13/13 对齐、工作树干净提交）
- [x] T-06 独立复审（`research` subagent 同树复审 `pass`：核 `auto-ui@85220241` 与 `auto-charts@aedfb1a`、重放 `chart_widgets_package` 14/14、`ace_acceptance.py` 5/5、`probe_combo.py --skip-vue` `2.659s` 及 13/13 SHA-256 校验）
- [x] T-07 合入并归档（`--ff-only` 合入 `auto-charts/main` 与 `auto-ui/master`、主仓复验 14/14、移除草稿并更新索引及清理 `.wt/ui-150`）

## 8. 复审记录

- 2026-12-07 · stage: new · PLAN-150 r1 · outcome: pass（规划交接） · next: work / T-01。
- 2026-12-09 · stage: review · PLAN-150 T-06（`research` subagent `8c833785`） · outcome: pass · rev: `auto-ui@85220241` / `auto-charts@aedfb1a`（独立重放 `chart_widgets_package` 14/14 `91.23s`、`ace_acceptance.py` 5/5 `20.721s`、`probe_combo.py --skip-vue` `2.659s`、13/13 SHA-256 一致、SD-01/SD-02 & strategy §3.6/§7 已对齐） · next: merge / T-07。
