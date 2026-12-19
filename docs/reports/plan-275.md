# UI-275 r1 · Spark 上的组件开发与跨机验证

2026-12-19　[归档计划和分机记录](../plans/archive/275-m35-spark-first-ui-components.md) · [复审](../reviews/plan-275.md) · [开发操作表](../guides/counter-iteration.md) · [UI 设计 §8](../design/autoui/m3-linux-runtime-and-delivery.md#spark-first-ui)

## 给组件开发者

在 Spark 用同一份 002-counter 源码完成无头检查、AV 实机操作、重新生成 A2R 和恢复。先从 Git 生成隔离试件。B 只把内联 + 改成加 2，↑ 始终加 1。首击得到 1 说明 B 没有生效。换主题后核对标签、计数和背景，重开回到 Auto 浅色和 0。失败时保留已验 A 并在新目录恢复，按操作表复核源码、包与外部 release。

本次修复了模型已选浅色而 AV 画布仍为深色的问题。受检 AV 从已校验依赖读取根主题绑定，生成端在组件初始化前注册目录并补齐语义背景。带标题的窗口在启用 MCP 时也可响应控件操作。保留既有 Store 和组件所有权合同。

## D5 交 D7

本地 master 合入 `ea6b888b5210d69b81ec759bc2bf39932d0464d9`。跨机候选 `eda3559a`，Windows 回签 `52902e76`，整合上游验包规则后的复审实现 `e080cbf4`。冻结并集 28/28 通过，新增命名测试含关闭 1.123s。两种架构六份生成结果与实测件一致，验包全通过，四次错目标或错凭据均被拦截。具体分段耗时、首次失败、恢复与清理见计划 §9。

| 入口 | 已验 | 边界 |
|---|---|---|
| Spark ARM64 X11 | AV 与 A2R 各验独立窗 A/B/A 和 RQHost 的 B，8 条序列及重开，64 次派发 | 两种布局的控件坐标与间距不同，按实际标签位置命中 |
| Windows x64 AV | 原生 175%、96 DPI 兼容模式和 Home 共 15 窗，54 次派发，关闭正常 | 96 DPI 由系统放大，原生 100% 显示器由 W3 / UI-278 补验 |
| Aunix x86-64 Wayland | COSMIC 150% 独立窗 A/B/A 及重开，6 窗，24 次派发，30 帧，正常退出 | 按钮经控件路径，方向键经 Wayland，未验物理鼠标，未做系统安装 |

[跨仓排期 D5](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#d5)由语言仓维护。本案仅写 UI 仓，供排期维护者采用的链接为 `../../../../auto-ui/docs/plans/archive/275-m35-spark-first-ui-components.md`。D5 的 Counter 三端验证已交付。S2d 的完整组合、双实例与失联恢复以及 S2e 的 Notes 继续按原分工验收。
