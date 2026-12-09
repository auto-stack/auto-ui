---
plan_id: PLAN-151
status: archived
feature_name: Heatmap 热力图与共享数值色阶
author: [Codex]
created_at: 2026-12-07
updated_at: 2026-12-09
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [PLAN-139]
supersedes_spec_components: [docs/specs/ui/chart-widgets.md]
new_spec_components: []
touched_goals: [PLAN-151]
---

# PLAN-151 Heatmap 热力图与共享数值色阶

## 0. 变更摘要

2026-12-07 r1 立项；2026-12-09 完成 T-01..T-07 全流程、四轨与真实收据消费者实测、T-06 独立复审（`pass`）及 `master` 合入归档（`archived` 7/7）。

## 1. 目标

把有序行列和离散单元格绘制为矩阵，用户能选中单元格、查看原始值及缺测原因；提供纯离散色阶模块 `color_scale` 签发给 PLAN-152 `MapChart`；以 AutoUI 图表验证收据的用例耗时矩阵作为首个可复现消费者。

## 2. 架构方案

在 `packages/chart-widgets/` 内发布纯色阶模块 `color_scale.at` 与二维离散分档矩阵组件 `heatmap.at`（`chart-widgets` `0.6.0`），消费 `ChartFrame` 与 `chart_geom`。业务消费侧通过 `tests/product/build_receipt_matrix.py` 读取实际 `verify_chart_widgets` JSON 收据生成 `examples/chart-widgets-receipt-matrix/src/front/receipt_data.at` 与 `receipt-oracle.json`。

## 3. 技术栈

AutoLang `.at`（显式 `HeatAxis`/`HeatCell`/`HeatHatchLine`/`HeatLegendBin` 命名记录、SVG 位置式 `text <expr> { ... }`、`onkeydown.<key>.prevent`）、严格包解析、`cargo test -p auto-ui-tools --test chart_widgets_package` 以及 Windows/Linux 四轨（Native VM AutoUI MCP + Vue Playwright & Playwright MCP）无人值守验收集。

## 4. 需求分析与背景调查

- AutoUI 基线：`master@d001b0de`（已含 PLAN-148/149/150 `chart_widgets` `0.5.0`）。
- 相关规范：[ChartWidgets 正式规范](../../specs/ui/chart-widgets.md) · [扩展策略 §3.6](../../design/autoui/component-library-extension-strategy.md#36-图表扩展顺序) · [Heatmap 参考图](../../design/autoui/assets/chart-heatmap-reference-v1.png)。

## 5. 详细设计与实施结果

- **`color_scale` 纯色阶模块 (`packages/chart-widgets/color_scale.at`)**:
  - 导出 `color_scale_is_missing`, `color_scale_validate`, `color_scale_bin`, `color_scale_color`, `color_scale_bin_range`, `color_scale_legend_summary`, `color_scale_text_color`。
  - 有限严格递增 `breaksText`（长度 >= 2）、`colors.len() == breaksText.len() - 1`；除末档 `[b_{k-1}, b_k]` 全闭外均左闭右开 `[b_i, b_{i+1})`，越界向边档饱和；缺失 token (`""`/`"null"`/`"none"`/`"missing"`/`"na"`/`"n/a"`/`"-"`/`"nan"`) 返回 `-1`，严格区分 `"0"`；非法数值返回 `-2`。
- **`Heatmap` `0.6.0` (`packages/chart-widgets/heatmap.at`)**:
  - 唯一 `rowIds` × `colIds` 构建有序网格，同名展示标签（如两行 `"Suite"`）按 ID 独立寻址。
  - 缺测或未提供单元格渲染 `missingColor` + 3 条 SVG `HeatHatchLine` 斜线纹理与 `"缺测"` / `"未产生记录"` 原因；尺度或结构错误设置 `paramError`/`errorText`/`actionsLocked` 并保留上次合法矩阵。
  - 支持 2D 方向键 / 按钮导航、实体单元格按钮（`CellSelectionRequested`）、`datasetRevision` 过期动作拒绝与 `instanceId` 隔离。
- **示例与真实收据消费者**:
  - `examples/chart-widgets-heatmap/`：双实例隔离、同名异 ID、`Reorder / Rescale` 修订升级与 `Toggle Empty`。
  - `examples/chart-widgets-narrow/`：新增 `Heatmap` 页签及 420×560 窄屏浅/深主题校验。
  - `tests/product/build_receipt_matrix.py` + `examples/chart-widgets-receipt-matrix/`：`heatmap-receipts` 准备阶段现跑实测 pass/fail `verify_chart_widgets` JSON 报告，生成耗时热力图并独立核对 pass/fail/missing 读回与 `oracle_source_summary`。

## 6. 验证结果

- **Rust 严格包 & VM 单测**: `cargo test -p auto-ui-tools --test chart_widgets_package -- --test-threads=4` -> **`16 passed; 0 failed`** (`96.89s`)，覆盖 `v01..v16`（含 `v04` 异根重构 `examples/chart-widgets-heatmap` & `examples/chart-widgets-receipt-matrix`、`v15` 纯色阶边界与错误锁定保留、`v16` 同名行 2D 键盘与双实例隔离）。
- **Track 1 (Win Native VM, `AUTOUI_DIRECT_VM_TOOL=1`)**: `heatmap-selection` (`4.641s`), `heatmap-reopen-negative` (`6.74s`), `heatmap-receipts` (`4.554s`), `narrow-visual` (`8.368s`), `combo-selection` (`7.478s`) 全部通过（0 残留进程/端口），已目检 4 张原生截图。
- **Track 2 (Win Vue PW + MCP, `win-browser-mcp.json`)**: `heatmap-selection` (PW `1.524s`, MCP `6.857s`), `heatmap-reopen-negative` (PW `1.548s`, MCP `2.123s`), `heatmap-receipts` (PW `1.503s`, MCP `3.123s`), `narrow-visual` (PW `1.512s`, MCP `7.465s`) 全部通过，已目检浅/深 420×560 与矩阵截图。
- **Track 4 (WSL Ubuntu-22.04 Vue PW + MCP, `wsl-browser-mcp.json`)**: `heatmap-selection` (PW `1.379s`, MCP `5.155s`), `heatmap-reopen-negative` (PW `1.392s`, MCP `1.351s`), `heatmap-receipts` (PW `1.36s`, MCP `2.347s`), `narrow-visual` (PW `1.357s`, MCP `5.848s`) 全部通过，已目检 4 张 WSL 截图。
- **Track 3 (Aunix Wayland Linux Native `visus@192.168.29.131`)**: `admit` (104 文件 SHA-256), `elf` (`x11_needed: 0`), `smoke` (`0.564s`), `negative`, `product/chart_widgets` 全部用例（含 `heatmap-selection` `4.736s`、`heatmap-reopen-negative` `1.798s`、`heatmap-receipts` `2.419s`、`narrow-visual` `2.749s`）与 `file_dialog` 全部通过，`lingering_processes: 0`。

## 7. 验收标准闭环

| ID | 状态 | 证据 |
| --- | --- | --- |
| AC-01..AC-05 | done | `chart_widgets_package` 16/16 及 Win/WSL/Aunix 四轨实测全部通过 |
| AC-06 | done | T-06 `research` (`edefbdff`) 同树独立复审 `pass` |
| AC-07 | done | 合入 `master`、落主复测 16/16 及工作树清理完成 |

## 8. 执行步骤

- [x] T-01 核对包和真实入口
- [x] T-02 实现组件和独立校验 (`color_scale.at`, `heatmap.at`, `v15`/`v16`)
- [x] T-03 接入首个消费者 (`build_receipt_matrix.py`, `examples/chart-widgets-receipt-matrix`)
- [x] T-04 完成四轨产品验收 (`Win Native VM`, `Win Vue`, `WSL Vue`, `Aunix Wayland`)
- [x] T-05 准备交接证据和规范 (`docs/specs/ui/chart-widgets.md` SD-01, `component-library-extension-strategy.md`)
- [x] T-06 独立复审
- [x] T-07 合入并归档

## 9. 复审记录

- 2026-12-07 · stage: new · PLAN-151 r1 · outcome: pass（规划交接） · next: work / T-01。
- 2026-12-09 · stage: work (T-01..T-05) · complete · next: review / T-06。
- 2026-12-09 · stage: review (T-06) · outcome: pass（`research` 独立复审，对齐 `#0f172a` / `#ffffff` 文本对比度说明） · next: merge / T-07。
