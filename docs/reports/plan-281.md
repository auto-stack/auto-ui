# UI-281 · Linux 终端滚动视口

2026-12-20 本地 master 合入 8755c1c0，代码 9f0a153c。[终端规范](../specs/runtime/ace-package-widgets.md)记录底边锚点、回看时的偏移量与当前行快照约定。消费方 AutoTerm 从 d758db8 起提供同步的历史行。

Runtime 受影响的 62 项中 61 通过、1 项原诊断忽略。制备 57.653s，发现、隔离执行与清理 12.147s。真实私有 X11 的 AV、A2R 独立窗和 RQ 各核新行、回看、返回底端、复制和切换标签。旧选区跟随后续输出没有验收。物理桌面由 TERM-029 另核，未覆盖通用 UI-167 或整体发布。

[计划与收据](../plans/archive/281-terminal-bottom-anchor.md) · [独立复审](../reviews/plan-281.md)
