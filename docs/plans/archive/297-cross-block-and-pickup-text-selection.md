---
plan_id: PLAN-297
status: archived
feature_name: cross-block-and-pickup-text-selection
author: [antigravity]
created_at: 2026-12-26
updated_at: 2026-12-26
plan_revision: 1
current_step: 8
total_steps: 8
depends_on: [PLAN-293]
affects: [auto-ui/runtime]
supersedes_spec_components: [docs/specs/ui/text-selection.md]
new_spec_components: []
touched_goals: []
---

# PLAN-297 · AutoUI 跨块选区与交互控件取字模式（ACS-20B）

## 0. 变更摘要

承接 [ACS-20B](../../design/autoui/display-text-selection-roadmap.md#extended)。在 `PLAN-293`（`origin/master@2f2d440fa`，含 Spark Linux ARM64 与 Windows AMD64 签收）之上交付跨块连续文字选区、`Ctrl/Cmd+Shift+A` 可见范围全选、交互/复合表面零误触取字模式（`Ctrl/Cmd+Shift+X`）、表格/Canvas/Popover 文字采集与 Web/Vue 受检渲染器对等能力。本版为 r1 初始执行合同，同时在路线图中同步 ACS-20A Windows AMD64 签收指针。

## 1. 目标

1. 支持相邻段落、表格多格、滚动/虚拟列表可见区域的跨块连续选区，按阅读顺序去重并以 `\t`/`\n` 序列化。
2. 区分单块全选（`Ctrl/Cmd+A`）与作用域可见全文全选（`Ctrl/Cmd+Shift+A`），严格排除模态外、隐藏、已回收/裁剪外与受保护节点。
3. 提供统一取字模式（`Ctrl/Cmd+Shift+X`），允许无误触选取按钮、菜单项、窗口标题、排序表头、`Popover`/`Overlay` 与 `Canvas` 绘图文字，退出后完整恢复底层交互。
4. 保护优先级高于一切：即使在取字模式下，`protected` / 密码内容仍永不暴露、永不写入剪贴板。
5. 专用引擎（Reader、AutoDown、Terminal、TextEditor、TextInput、WebView）保留原生命令与快捷键优先级，不伪造定位。
6. Web/受检渲染器（`checked_widget_view.js`）提供对等的跨块可见全选与取字覆盖层开关。

## 2. 架构方案

新增纯逻辑与数据层 `crates/auto-ui-runtime/src/ui/iced/text_surface.rs`（无 Iced 运行时依赖，全平台快速单测），统一建模 `TextSurfaceNode`、`CrossBlockEndpoint`、`CrossBlockSelection`、过滤/去重/阅读顺序排序、`\t`/`\n` 序列化、修订校验与命中测试。原生端通过 `CrossBlockSelectionScope` 与 `TextPickupOverlay` 接入单窗口活动所有者协调器（`iced_widget::text::rich`），在 `projection.rs` 采集可见表面（含 `Table`/`Popover`/`Overlay`/`Canvas`）。Web 受检端在 `checked_widget_view.js` 既有幂等监听器之上叠加 `Ctrl/Cmd+Shift+A` 与 `Ctrl/Cmd+Shift+X` 守卫。

## 3. 技术栈

Rust（`auto-ui-runtime`、`ace-bridge`）、Iced / `iced_widget::text`、Cosmic-Text 既有布局输出、JavaScript DOM Selection（`checked_widget_view.js`）。无新增第三方依赖；Cargo 保持 `--locked`。

## 4. 需求分析与背景调查

- **授权与归属**：用户已选定推进 ACS-20B（`auto-ui/PLAN-297`）并同步 ACS-20A Windows 签收指针。主办仓 `auto-ui`，主实施树 `D:/autostack/.wt/ui-297/auto-ui`（分支 `plan-297-dev`，基于 `origin/master@2f2d440fa`）。
- **设计依据**：[cross-block-and-pickup-selection-design.md](../../design/autoui/cross-block-and-pickup-selection-design.md)、[display-text-selection-roadmap.md#extended](../../design/autoui/display-text-selection-roadmap.md#extended)、[现行规范](../../specs/ui/text-selection.md)。
- **已核实基线（`2f2d440fa`）**：
  - `crates/patches/iced_widget/src/text/rich.rs` 已提供单窗口活动所有者协调器（`allocate_display_text_owner`、`claim_display_text_owner`、`is_active_display_text_owner`、`release_display_text_owner`、`clear_active_display_text_selection`）。
  - `crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs` 复合表面位置：`CanvasPainter`（L76）、`VirtualMark`（L418）、`Overlay`（L2466）、`Canvas`（L2629）、`Popover`（L2704）、`Table`（L2866）。
  - `crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js`：`installCheckedDisplayTextSelection(doc)`（L1054）。
  - `docs/plans/.next-id` 原为 `297`（本案取号后递进至 `298`）。
- **兄弟依赖锁**：同组独立 worktree `auto-lang@0a43610bb3`、`auto-parser@2ecf7a3`、`auto-web@f5ea253`、`auto-down@c4c9e89`，`cargo metadata --locked --format-version 1` 已通过。
- **继承的待验平台限制（来自 PLAN-293）**：Aunix 纯 Wayland 跨进程系统剪贴板粘贴与 `auto-os-config/auto/src/front/config_editor.at#L196` 窗口内人工拖选复制目视核验仍待对应实机签收。
- **无关基线失败**：`plan118_paint_linked_front_sfc_produces_checked_app` 与 `every_provided_text_is_consumed_once_on_the_example_sources` 为 `origin/master` 既有失败，不属本案回归。

## 5. 详细设计

### 5.1 核心模块与入口

| 入口 | 职责与边界 |
|---|---|
| `crates/auto-ui-runtime/src/ui/iced/text_surface.rs`（新增） | 纯模型 `SurfaceKind`、`TextSurfaceNode`、`CrossBlockEndpoint`、`CrossBlockSelection`、`Rect`；纯函数 `filter_accessible_surfaces`、`extract_cross_block_text`、`extract_visible_all_text`、`hit_surface_at`；含模态隔离、裁剪排除、`protected` 绝对排除、重叠去重、阅读顺序排序（`y_tolerance = 6.0px`）、`\t`/`\n` 序列化、UTF-8 与 `content_rev` 校验 |
| `crates/auto-ui-runtime/src/ui/iced/mod.rs` | 导出 `pub mod text_surface;` |
| `crates/auto-ui-runtime/src/ui/iced/cross_block_scope.rs`（新增，T-02） | `CrossBlockSelectionScope` 容器 widget：聚合子表面快照、正反跨块拖选、`Ctrl/Cmd+Shift+A` 可见全选、`Ctrl/Cmd+C` 单次写入剪贴板、与单块所有者双向互斥 |
| `crates/auto-ui-runtime/src/ui/iced/text_pickup_overlay.rs`（新增，T-03） | `TextPickupOverlay` 顶层取字模式 widget：`Ctrl/Cmd+Shift+X` 开关、拦截并阻止底层交互误触、排除 `protected`、`Escape`/再按退出并恢复 |
| `crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs`（T-04） | 将 `Table`/`table_resize.rs`、`Popover`、`Overlay`、`Canvas`/`CanvasPainter` 文字采集接入表面集合，不改变原有交互语义 |
| `crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js`（T-06） | 在 `installCheckedDisplayTextSelection` 之上新增 `Ctrl/Cmd+Shift+A` 作用域可见全选与 `Ctrl/Cmd+Shift+X` 取字覆盖层 |

### 规范增量

| ID | 目标路径 | 现状 → 交付后应写回 | 对应验收 |
|---|---|---|---|
| SD-01 | `docs/specs/ui/text-selection.md` | 仅定义单块普通显示文字选择（ACS-20A） → 追加 §5 跨块连续选区、可见全文全选（`Ctrl/Cmd+Shift+A`）、取字模式（`Ctrl/Cmd+Shift+X`）、复合表面与专用引擎隔离、Web 受检渲染器对等规则及平台验证边界 | AC-01～AC-07 |

`docs/design/autoui/display-text-selection-roadmap.md` 的 ACS-20A Windows AMD64 签收（`2f2d440fa`）与 `#extended` 链接属于路线状态同步，不另设合成 Spec Delta。

## 6. 测试设计

下列验证命令均以 `D:/autostack/.wt/ui-297/auto-ui` 为工作目录（未执行前均标注 **待运行**）：

- **V-01（纯模型单测）**：`cargo test --locked -j 2 -q -p auto-ui-runtime --features ace-bridge --lib -- ui::iced::text_surface::tests::` — 覆盖阅读顺序排序（含 `y_tolerance`）、正反向 UTF-8/CJK/emoji 跨块截取、表格 `\t`/`\n`、模态隔离、`protected` 在 `include_interactive: true` 下仍排除、视口/裁剪与隐藏排除、重叠去重、`content_rev` 失效与非法字节边界防护。
- **V-02（跨块作用域集成）**：跨块拖选、正反向、`Ctrl/Cmd+Shift+A` 可见全选、`Ctrl/Cmd+C` 单次写入、与单块 `SelectableText`/`Rich` 互斥、失焦与换文失效。
- **V-03（取字模式零误触）**：`Ctrl/Cmd+Shift+X` 开启时点击按钮/菜单/表头/窗口标题，底层计数为 `0`；文字可命中复制；`protected` 零暴露；`Escape` 退出后底层点击恢复为 `1`。
- **V-04（复合表面采集）**：`Table` 多格、`Popover`、`Overlay`、`CanvasPainter` 文字按阅读顺序收集与裁剪过滤，列宽拖拽回归不退化。
- **V-05（专用引擎隔离）**：`TextInput`、`TextEditor`、`Terminal`、IME 组合、Reader/AutoDown 优先级与快捷键不回归；获焦即清跨块/取字选区。
- **V-06（Web 受检渲染器对等）**：Node/JS 语法与 DOM 模拟/Playwright 校验 `checked_widget_view.js` 幂等安装、`Ctrl/Cmd+Shift+A` 排除隐藏/模态外/保护、`Ctrl/Cmd+Shift+X` 阻止底层点击。
- **V-07（回归与性能基线）**：重跑 `plan293_display_text_selection`、`plan261_desktop_input_and_file_services` 与 `plan112_a2vue_lane_store`，核对零回归及无逐帧全树拷贝退化。

## 7. 验收标准

- **AC-01** · work · V-01、V-02。阅读顺序去重、`\t`/`\n` 序列化、正反向 UTF-8/CJK/emoji 与 `content_rev` 校验全部准确且零 panic。
- **AC-02** · work · V-01、V-02。`Ctrl/Cmd+Shift+A` 仅覆盖当前模态层可见非保护节点；模态外、隐藏、裁剪外与显式 `selectable: false` 永不混入。
- **AC-03** · work · V-03。取字模式 `Ctrl/Cmd+Shift+X` 下交互控件零误触，退出后完全恢复；`protected` 在任何模式下零泄露。
- **AC-04** · work · V-04。`Table`、`Popover`、`Overlay`、`Canvas` 可见文字可收集并可取字，原有拖拽/渲染/交互零回归。
- **AC-05** · work · V-05、V-07。专用引擎与单块选择（PLAN-293）无回归，单活动所有者互斥成立。
- **AC-06** · work · V-06。`checked_widget_view.js` 实现对等跨块全选与取字开关并保持幂等。
- **AC-07** · review/merge · 独立复审确认全部 V-01～V-07 证据、规范增量 `SD-01`、路线图与平台限制说明准确无误，干净合入 `origin/master`。

## 8. 执行步骤

工作树：`D:/autostack/.wt/ui-297/auto-ui`，分支：`plan-297-dev`（基于 `origin/master@2f2d440fa`）。日志输出目录：`D:/autostack/plan-artifacts/plan-297/`。

- [x] T-01 · work · 无前置。新增 `crates/auto-ui-runtime/src/ui/iced/text_surface.rs` 并在 `crates/auto-ui-runtime/src/ui/iced/mod.rs` 导出 `pub mod text_surface;`；实现纯模型、过滤、去重、阅读顺序排序、`\t`/`\n` 序列化、修订/UTF-8 校验、命中测试及完整单测。运行 V-01，日志存 `t01-text-surface.txt`。AC-01、AC-02。
- [x] T-02 · work · 接 T-01。新增 `crates/auto-ui-runtime/src/ui/iced/cross_block_scope.rs` 并接入单窗口所有者协调器，支持正反跨块拖选、`Ctrl/Cmd+Shift+A`、`Ctrl/Cmd+C` 单次复制与 `Escape` 首清。验证 V-02。AC-01、AC-02、AC-05。
- [x] T-03 · work · 接 T-02。新增 `crates/auto-ui-runtime/src/ui/iced/text_pickup_overlay.rs`，实现 `Ctrl/Cmd+Shift+X` 取字模式、零误触事件拦截、`protected` 隔离与退出恢复。验证 V-03。AC-03。
- [x] T-04 · work · 接 T-03。在 `projection.rs`（`Table`/`Popover`/`Overlay`/`CanvasPainter`）与 `table_resize.rs` 接入可读表面快照采集。验证 V-04。AC-04。
- [x] T-05 · work · 接 T-04。确认与 `TextInput`/`TextEditor`/`Terminal`/IME/Reader/AutoDown 隔离，补充集成测试。验证 V-05。AC-05。
- [x] T-06 · work · 接 T-01。在 `checked_widget_view.js` 扩展 `Ctrl/Cmd+Shift+A` 与 `Ctrl/Cmd+Shift+X` 对等逻辑并补验证脚本。验证 V-06。AC-06。
- [x] T-07 · work · 接 T-05、T-06。运行全套受影响回归（`plan293`、`plan261`、`plan112`、`text_surface`）并更新 `docs/specs/ui/text-selection.md`（SD-01）。验证 V-07。AC-01～AC-06。
- [x] T-08 · review/merge · 接 T-07。独立复审、合入 `origin/master`、归档 `PLAN-297` 并用 `wt-guard.ps1` + `wt-guard.sh` 清理工作树。AC-07。

## 9. 复审记录

- `stage: new` · `PLAN-297` · `plan_revision: 1` · `outcome: pass` · `baseline: origin/master@2f2d440fa`（同组依赖 `auto-lang@0a43610bb3`、`auto-parser@2ecf7a3`、`auto-web@f5ea253`、`auto-down@c4c9e89`）· `next: work`（从 `T-01` 起顺序执行，完成后提交并交回规划评审再进入 `T-02`/`T-03`）。
- `stage: work` · `PLAN-297` · `plan_revision: 1` · `outcome: execution_done` · `T-01`–`T-07` 与首轮复审修复完成（实现提交 `166d92f52`、`cb1a9958a`、`4e52ea7bf`、`8659b40cb`）。Windows AMD64 最终 `r2` 实测收据（`D:/autostack/plan-artifacts/plan-297/`）：`r2-text-surface.txt` **10/10**（0.00s）、`r2-plan297-native.txt` **5/5**（1.79s）、`r2-plan297-web.txt` **1/1**（0.03s）、`r2-plan293.txt` **13/13**（3.84s）、`r2-plan261.txt` **4/4**（0.47s）、`r2-plan112.txt` **6/6**（0.35s）。`SD-01` 已写回 `docs/specs/ui/text-selection.md` §5。注：严格 `PLAN293_REQUIRE_OS_CLIPBOARD=1` 跨进程粘贴门已在基线 `2f2d440fa` 签收（`clipboard.rs` 未改动）；Spark Linux ARM64、Aunix 纯 Wayland 与 `config_editor.at#L196` 人工拖选目视核验仍待对应宿主签收。
- `stage: review` · `PLAN-297` · `plan_revision: 1` · `review_scope: final` · `outcome: final pass` · `reviewed_commit: 8659b40cb`（首轮 `4e52ea7bf` → `needs_fix` `F-01`–`F-05`/`N-01`–`N-03`，二轮 `8659b40cb` 全部闭环）· 正式复审记录见 [plan-297.md](../../reviews/plan-297.md)（独立代理 `4e6c2fc4-521c-4bd5-9c05-dbe66be0bc63`）· `next: merge`。
- `stage: merge` · `PLAN-297` · `plan_revision: 1` · `outcome: archived` · 交付报告见 [plan-297.md](../../reports/plan-297.md)，规范增量 `SD-01` 已核验，准备 fast-forward 推送 `origin/master` 并以 `wt-guard.ps1` + `wt-guard.sh` 清理工作树。

## 10. 待澄清事项

- 无阻塞 `T-01` 的未决设计问题。
- 若 `T-04` 在 `CanvasPainter` 采集文字坐标时发现既有绘图原语缺少裁剪矩阵，届时由 work 提报并在规划阶段确认是否最小化补字段。
- Aunix 纯 Wayland 与桌面级 `auto-os-config` 人工目视走查仍作为平台签收事项单独追踪，不阻塞本仓模块实现。
