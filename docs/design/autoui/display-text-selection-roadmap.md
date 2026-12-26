# AutoUI 显示文字选择路线

2026-12-25 · [框架设计](display-text-selection-design.md) · [ACS-20 联合验收](../../../../auto-os/docs/roadmaps/autoos-capability-system.md#acs-20) · [检查报告](../../../../auto-os/docs/reports/autolens-selection-audit.md)

**先让普通显示文字默认能选、能全选、能复制。** 框架统一默认值，现有产品无需逐条修改。普通复制独立于 AutoLens，优先解决错拷、崩溃和手势失效。此页维护 AutoUI 交付顺序，系统组合与 Lens 的进度归 AutoOS。尚未指定发行版本。

<a id="default"></a>

## ACS-20A · 默认可选

[auto-ui/PLAN-293](../../plans/archive/293-default-display-text-selection.md) · **已归档 9/9**（实现 `f23e505f`，[规范](../../specs/ui/text-selection.md)，[复审](../../reviews/plan-293.md)，[报告](../../reports/plan-293.md)）。以下是同一计划内的交付范围与验收口径：

| 次序 | 交付范围 | 退出条件 |
|---|---|---|
| 1. 修正选区有效性与坐标 | Iced 先重放非原点、内容替换和旧槽位复用。单独固定焦点与快捷键归属 | 非零偏移可正反拖选。缩短、换成中文或等长换文后，旧范围不能写入，重复复制不崩溃 |
| 2. 统一显示角色 | 声明与回退 schema、原生视图、AV 组件、受检包、A2R、普通及受检 Vue | 普通 Text、Label、标题、段落、说明、只读值、静态单元格和单段代码等缺省可选。真、假、缺省可区分。按钮和受保护控件保持原行为 |
| 3. 接通操作 | 同一块的选词、扩选、全选、复制、清除和菜单。将改动带到富文本与等宽高亮 | 结果与高亮逐字一致。当前块外的内容不进入剪贴板。双端演示含中文、emoji、软折行、关联表单和失焦 |
| 4. 联合验收 | Vue、AV/Iced、A2R、共享桌面，覆盖一个真实应用与另一个粘贴目标 | 实机粘贴核对原文和一次写入。保护、IME、编辑器、终端、窗口切换及性能对照均有记录。按平台给出证据 |

## 当前证据与限制

- **已交付（Spark Linux ARM64）**：`auto-ui/PLAN-293` 已完成非原点与滚动 `Scrollable` 命中、内容/实例修订失效、跨控件单活动所有者、四类消费者默认可选与显式 `false`/按钮/`MouseArea`/`<label for>` 隔离，并通过 1230 项编译器测试、9 项 V-01～V-07 集成测试、36 项选区核心与游标测试、63 项 `layout_tests` 与 7 项 Chromium 147 CDP 真实键鼠互粘测试。
- **已交付（Windows AMD64 签收，`2f2d440fa`）**：原生右键菜单（`SelectableText` + `Rich`）、`SelectionScope`/`VirtualMark`/ACE 根 `instance_id` 透传、可点击 `Row`/`Column`/`Container` 禁选、`clipboard_set_detailed` 严格跨进程 OS 粘贴（`PLAN293_REQUIRE_OS_CLIPBOARD=1`，`"Display Scale"` 与 `"Hello 世界\t café 😀\nLine 2"` `Committed`，13/13 通过）、`ace_native_window`、`plan261`、`plan112`、`tools` 与 `auto-os-config` VM 启动/点击探针均已验证通过。
- **仍待实机签收**：Aunix 纯 Wayland 跨进程系统剪贴板粘贴，以及 `auto-os-config/auto/src/front/config_editor.at#L196` 窗口内人工拖选复制目视核验；不以单端结果替代跨平台签收。
- AutoOS 应用组合联验与后续 `ACS-20B` 跨块选字按原路线接续。

<a id="extended"></a>

## ACS-20B · 跨块与交互控件取字

[auto-ui/PLAN-297](../../plans/archive/297-cross-block-and-pickup-text-selection.md) · **已归档 8/8**（实现 `8659b40cb`，[设计](cross-block-and-pickup-selection-design.md)，[规范](../../specs/ui/text-selection.md)，[复审](../../reviews/plan-297.md)，[报告](../../reports/plan-297.md)；Windows AMD64 已验证，Spark Linux ARM64 与 Aunix 纯 Wayland 待对应宿主实机签收）。依赖 20A 的文字块身份、命中和窗口焦点，不阻塞 20A。

| 方向 | 负责人及交付条件 |
|---|---|
| 跨块范围 | AutoUI 验相邻段落、表格多格、虚拟列表和滚动延伸。按阅读顺序去重，区分内容区与本窗口可见文字全选。模态外、隐藏、已回收或未加载文字不得混入 |
| 交互表面 | AutoUI 与桌面宿主提供统一取字模式。按钮、菜单、窗口标题、排序表头、临时提示、Canvas 和图表文字有入口。取字期间零误触，退出可恢复。覆盖触控和辅助功能 |
| 专用引擎 | Reader、AutoDown、终端、编辑器和 WebView 保持原生命令与定位。复制跨段文本不伪造批注定位，安全区域不允许旁路 |

## 交给 ACS-21B

普通文字块验收后即可开始 Lens 的选区交接，不等待全部复合表面。只交付用户指定的原文及允许的来源，验证错目标、过期、撤权与取消。扩展表面逐项接入。截图、OCR、Notes 回执和独立应用由 [AutoOS 路线](../../../../auto-os/docs/roadmaps/autoos-capability-system.md#acs-lens)跟踪，均不计入默认复制的完成条件。
