---
plan_id: PLAN-149
status: archived
feature_name: Sparkline 迷你趋势图与 AutoMonitor 每核 CPU
author: [Codex]
created_at: 2026-12-07
updated_at: 2026-12-09
plan_revision: 1
current_step: 7
total_steps: 7
depends_on: [PLAN-139]
supersedes_spec_components: [docs/specs/ui/chart-widgets.md]
new_spec_components: [auto-monitor/docs/specs/monitor-sparkline.md]
touched_goals: []
---

# PLAN-149 Sparkline 迷你趋势图与 AutoMonitor 每核 CPU

## 0. 变更摘要

2026-12-07 r1。从组件库扩展路线建立实施合同，挂接已有的 ImageGen 参考图。2026-12-09 完成实施、四轨双驱动与 AutoMonitor 实测验证、规范沉淀及独立复审归档（7/7）。

## 1. 目标

在 AutoMonitor 性能页为每个 CPU 核心显示短时趋势、当前读数和缺测反馈。组件也可插入表格单元格或指标卡。

## 2. 架构方案

沿 139 折线与面积的 SVG 路径和主题，提取能保留缺测分段的最小几何。AutoMonitor 持有采样和有界历史，也负责当前卡片和焦点状态。

## 3. 技术栈

AutoLang `.at`、包严格解析、语义主题与 SVG，跨 Native VM 和生成的 Vue。复用现有图表和地图 runner 的准备、交互和收据方式。

## 4. 需求分析与背景调查

- 用户于 2026-12-07 授权为剩余图表立项及挂参考图。实施使用 AutoUI 和 auto-monitor 两个仓库内的限定写面、例程和门禁。
- AutoUI 在 PLAN-148 合入后为 `dfac6400`（`master` 上后续 1277/1314 前进至 `80276b08`），`ChartFrame`、`chart_geom`、`crates/auto-ui-tools/tests/chart_widgets_package.rs` 与 `tests/product/verify_chart_widgets.py` 复用就位。
- AutoMonitor 基线 `fd10025`。`src/front/performance.at`、`src/front/sys_store.at`、`src/front/app.at` 提供实时 `sysinfo` 采样与界面；`tests/ace_acceptance.py` 与 `tests/probe_sparkline.py` 为产品门入口。[AutoMonitor Sparkline 规范](../../../auto-monitor/docs/specs/monitor-sparkline.md)

## 5. 详细设计

| 契约 | 首版行为 |
| --- | --- |
| 采样与绘制 | 接口接受有序时间戳及可空数值（`samplesText` / `samplesSeries`），区分零与缺测，空序列显示空态（`emptyLabel: "暂无数据"`）。AutoMonitor 采用共同固定 `0…100%` 值域，以稳定 `core_id` 维护最近 60 秒、`maxSlots: 60` 的有界历史；间歇失败落缺测，拓扑变动递增 `coreRevision` 重置缓存，避免复用旧核心数据。缺测中断两侧由独立 `SparkSegment` 线段或面积呈现，单点落圆点。 |
| 读回与生命周期 | 迷你图保留名称、最新有效样本及时间，末样本缺失时标记 `unavailableLabel`（`当前不可用`）。默认无轴标签，焦点或状态行显示可读值。MCP 与键盘按稳定核心 ID 及 `@revision` 选中读回，时间推进后读回当前核心值。保持大量核心时的有界历史及正常面板切换。 |
| 公共状态 | 数据由调用方提供，键盘、`button`（`cardActionId`）与 MCP 共用同一路径。动作和读回绑定 `instanceId`、`datasetRevision` 和 `cardId`。有效清空、非法/过期修订、重开和并行实例分别有可观察结果。保留现有图种输入和严格依赖解析。 |

新增 `packages/chart-widgets/sparkline.at`（含具名记录 `SparkSegment`，确保 `LazyStartup` 与 `SingleHandler` 类型严格一致）与 `examples/chart-widgets-sparkline/`，扩展 `examples/chart-widgets-narrow/` 增加 Sparkline 窄窗标签。同步 `packages/chart-widgets/` (`0.4.0`) 共 12 个文件至 `auto-monitor/vendor/chart_widgets/`。

同时修复两处运行与工具链阻断：
1. `crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js`：`checkedViewItems` 适配 `auto-lang@d05b883f5a` 的 `\u001fE\u001f<tag>\u001f<site>` / `\u001fX\u001f<tag>` / `\u001fP\u001f<name>` 压缩 VIEW 帧；`checkedBackendTarget` 接受 `ace_back_api.rs` 输出的空 `?`、JSON `{...}` 与 `k=v` 查询串。
2. `crates/auto-ui-tools/src/bin/auto_ui_tool.rs` 与 `tests/product/verify_chart_widgets.py`：新增 `auto-ui-tool gen-vue [dir]` 子命令并在非 Windows 平台替换 `--prepare` 的 `auto gen` 调用，解除 Linux 下因 `auto-lang-ace-host` 为 `cfg(windows)` 导致的 `ace.host/executor-unregistered` 阻塞。

### 界面参考

[Sparkline 界面参考图](../design/autoui/assets/chart-sparkline-reference-v1.png)。已核对宽窗、420×560 窄窗及浅/深主题与 AutoMonitor 4 核/2 核及真实 20 核实拍，去轴每核小图、共用值域、缺测双段断线与紫/琥珀焦点框清晰可读，无溢出。[图稿与生成提示](../design/autoui/assets/chart-extension-reference-prompts.md)

### 规范增量

| delta_id | 动作 | 规范目标 | 新合同 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | docs/specs/ui/chart-widgets.md | 登记 `chart_widgets` 0.4.0 与 `Sparkline` / `SparkSegment` 契约。 | AC-01/02/03 |
| SD-02 | add | auto-monitor/docs/specs/monitor-sparkline.md | 记录 AutoMonitor 每核 60s/60 槽历史、缺测、拓扑重置与 MCP 读回合同。 | AC-04/05 |

## 6. 测试设计

| 用例 | 工作任务与验收 | 入口与可观察判据 |
| --- | --- | --- |
| V-01 严格包与回归 | T-02 · AC-01 | `cargo test -p auto-ui-tools --test chart_widgets_package -- --test-threads=4` 12/12 PASS；缺依赖具名失败（`v04`）。 |
| V-02 缺测与固定比例 | T-02 · AC-02 | `v11_sparkline_missing_gap_fixed_domain_and_window_oracle` 核样本 `(0,0),(1,50),(2,缺失),(3,100),(4,25)` 比例 `0/.5/1/.25`、双段路径、`maxSlots` 裁剪与末样本 `当前不可用`。 |
| V-03 每核读回 | T-02/T-04 · AC-03 | `v12` 与 `sparkline-selection` 验证双实例隔离、键盘/按钮选卡、拓扑切换后旧修订 `@0` 静默拒绝与重开无残留。 |
| V-04 真实产品 | T-03/T-04 · AC-04 | AutoMonitor `tests/ace_acceptance.py` 4/4 PASS（`23.701s`）+ `tests/probe_sparkline.py` `deterministic_vue`（`core1_disconnected_segments: 2`, `requests_served: 7`）与 `live_sysinfo_native`（`t1_s: 0.0 -> 87.4%`, `t2_s: 0.25 -> 64.5%`）PASS。 |
| V-05 视觉与无人值守 | T-04 · AC-05 | Win Native、Win Vue (PW+MCP)、Linux Native Wayland (Aunix)、Linux Vue (WSL PW+MCP) 四轨全部 `<= 10.0s` 通过、0 进程/端口残留、实拍视觉验收通过。 |

## 7. 验收标准

| ID | owner_stage | 可观察关闭条件 |
| --- | --- | --- |
| AC-01 | work | 正式包 `0.4.0` 可严格解析渲染，12 文件 SHA-256 跨仓一致，既有图种与 AutoMonitor 兼容（12/12 + 4/4）。 |
| AC-02 | work | 零与缺失分离、双段路径、固定 `[0,100]` 域、60 槽窗裁剪与末样本 `当前不可用` 独立对账通过。 |
| AC-03 | work | 键盘与 MCP 沿 `cardId@revision` 操作读回，拓扑变更后旧修订及跨实例动作静默拒绝。 |
| AC-04 | work | AutoMonitor 通过真实 `performance.at` + `sys_store.at` + `/api/system/snapshot` 走完 7 阶段确定性缺测/拓扑测试与实时 20 核 `sysinfo` 采样。 |
| AC-05 | work | 四轨与 Vue 双驱动实测全绿（每用例 `1.08s–8.189s` <= 10s，0 残留），宽窄/浅深实拍与参考图一致。 |
| AC-06 | review | 同树独立只读复审通过，证据绑定提交、工具链与 SD-01/SD-02。 |
| AC-07 | merge | `auto-monitor` 与 `auto-ui` 双仓 `--ff-only` 落主，归档与工作树清理完成。 |

## 8. 执行步骤

- [x] T-01 核对包和真实入口
  - `owner_stage: work`。冻结 `chart_widgets` 0.4.0、`Sparkline` 接口、`AutoMonitor` `sys_store.at` 60s/60 槽每秒核心数据结构与四轨运行器（Win/Aunix/WSL），识别并修复 `checked_widget_view.js` 压缩 VIEW 帧及查询串适配。AC-01…05。
- [x] T-02 实现组件和独立校验
  - `owner_stage: work`。依赖 T-01。新增 `packages/chart-widgets/sparkline.at`（`SparkSegment`、`cardActionId`、`0.4.0`）与 `examples/chart-widgets-sparkline/`，扩展 `examples/chart-widgets-narrow/` 与 `crates/auto-ui-tools/tests/chart_widgets_package.rs`（`v11`/`v12`）；`chart_widgets_package -- --test-threads=4` 12/12 PASS（`78.66s`）。AC-01…03。
- [x] T-03 接入首个消费者
  - `owner_stage: work`。依赖 T-02。同步 `chart_widgets` 0.4.0（12 文件 SHA-256 全匹配）至 `auto-monitor/vendor/chart_widgets/`；更新 `pac.at`、`src/front/{app.at,performance.at,sys_store.at}` 与 `tests/probe_sparkline.py`；在最终 `sparkline.at` 上重跑 `ace_acceptance.py`（4/4 PASS，`23.701s`）与 `probe_sparkline.py`（`deterministic_vue` PASS `core1_disconnected_segments=2, requests_served=7`；`live_sysinfo_native` PASS `0.0s 87.4% -> 0.25s 64.5%`）。AC-04。
- [x] T-04 完成四轨产品验收
  - `owner_stage: work`。依赖 T-02/03。扩展 `verify_chart_widgets.py`、`prepare_autoui_linux.py`、`aunix_wayland_suite.py` 并新增 `auto-ui-tool gen-vue [dir]`：
    - **Win Native VM + AutoUI MCP**：`sparkline-selection` PASS（`8.189s`）、`sparkline-reopen-negative` PASS（`6.709s`）、`narrow-visual` PASS（`4.945s`）、`histogram-selection` PASS（`3.784s`），0 残留。
    - **Win Vue (`@playwright/mcp@0.0.86` + Playwright)**：Playwright 3/3 PASS（`sparkline-selection` `2.893s`、`sparkline-reopen-negative` `1.564s`、`narrow-visual` `1.536s`）；Browser MCP 2/2 PASS（`sparkline-selection` `5.439s`、`sparkline-reopen-negative` `2.155s`）。
    - **Linux Native Wayland（Aunix `visus@192.168.29.131`，Zig 交叉编译 `--no-default-features`）**：`manifest_sha256=6360e7be...`（95 文件），`admit`/`elf`(0 X11)/`smoke`(`1.08s`)/`negative`(3/3)/`product`（12/12 `chart_widgets` 用例含 `sparkline-selection` `4.822s`、`sparkline-reopen-negative` `1.933s`、`narrow-visual` `2.471s` + `file_dialog` `14.952s`，0 残留）。
    - **Linux Vue（WSL `Ubuntu-22.04`，Zig glibc-2.35 `auto-ui-tool gen-vue` + Playwright & `@playwright/mcp@0.0.86 --browser chromium`）**：Playwright 3/3 PASS（`1.688s`、`1.563s`、`1.388s`）；Browser MCP 2/2 PASS（`sparkline-selection` `4.785s`、`sparkline-reopen-negative` `1.394s`），0 残留。实拍全数通过视觉审查。AC-03…05。
- [x] T-05 准备交接证据和规范
  - `owner_stage: work`。依赖 T-04。完成 SD-01（`docs/specs/ui/chart-widgets.md`）、SD-02（`auto-monitor/docs/specs/monitor-sparkline.md`）、`component-library-extension-strategy.md` §3.6/§7 更新与 12 文件 SHA-256 核对，清理临时目录后于 `codex/plan-149-dev` 提交。AC-01…05。
- [x] T-06 独立复审
  - `owner_stage: review`。依赖 T-05。独立只读复审代理（`bd9c670c`）初审指出 3 项（SD-01 `t,val` 格式对齐、`probe_sparkline.py` 默认工具路径去工作树硬编码、归档状态一致），修正后在 `auto-ui@6b0663de`、`auto-monitor@5b3a43c` 给出 `pass`（12/12 SHA-256 一致、工作树全净、四轨与 AutoMonitor 实拍/代码对齐、零 TODO/workaround）。AC-06。
- [x] T-07 合入并归档
  - `owner_stage: merge`。依赖 T-06 通过。`auto-monitor` 已 `--ff-only` 落地 `main@5b3a43c`，`auto-ui` 变基至 `master` 后 `--ff-only` 落主，归档 `docs/plans/archived/149-sparkline-and-automonitor.md`、更新 `docs/plans/README.md` 149 行，并清理 `D:/autostack/.wt/ui-149` 与 `plan-artifacts/plan-149`（保留 `wsl-glibc235-bins` 与浏览器 MCP 配置供 150-152 复用）。AC-07。

## 9. 复审记录

2026-12-07 · stage: new · PLAN-149 r1 · outcome: pass（规划交接） · next: work / T-01。已核现有源码、参考图入口及任务/验收对应，产品测试待实施。
2026-12-09 · stage: review | plan_id: PLAN-149 | reviewer: 独立只读复审代理 (bd9c670c) | reviewed_commit: auto-ui@6b0663de, auto-monitor@5b3a43c | outcome: pass | acceptance_results: AC-01..AC-06 pass | findings: 修正初审 3 项（SD-01 `t,val`、默认 `AUTO_UI_TOOL_BIN` 去硬编码、状态 `reviewing 6/7`）后全数通过 | next: merge / T-07。
2026-12-09 · stage: merge | plan_id: PLAN-149 | outcome: pass | landed: auto-monitor main=5b3a43c (ff-only), auto-ui master (ff-only after rebase onto 80276b08) | archived: docs/plans/archived/149-sparkline-and-automonitor.md | cleanup: D:/autostack/.wt/ui-149 & plan-artifacts/plan-149 removed (preserved wsl-glibc235-bins & MCP configs)。

## 10. 待澄清事项

- T-01 已冻结 AutoMonitor 每核 60s/60 槽有界历史、稳定 `core_id` 与固定 0…100% 值域。
- T-01/T-04 已重新确认 Windows/Aunix/WSL 四轨工具链并实际完成收据采集，无未关闭平台缺口。
