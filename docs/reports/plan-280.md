# UI-280 · 终端控制与 Linux 侧车

2026-12-20 本地 master 合入 53e8fa17，代码 4c78e917。支持含原生侧车的 rust-ui 发射与摘要，补齐受检终端视图、按键、跨帧身份、剪贴板与 RQ。对应 [SD-01](../specs/runtime/linux-a2r-app-package.md) 和 [SD-02](../specs/runtime/ace-package-widgets.md)。

冻结工具组 5/5 用时 10.351s。运行时隔离复验 62 过、1 项既有诊断忽略，制备 27.633s，发现执行与回收 13.133s。首次全局尺寸队列受前测影响的原始失败保留。私有 X11 的 AV 与 A2R 独立窗、RQ 真实进程均完成交互。C8 发射 1.435s，编译 23.489s。动态库由消费方单独绑定。无物理桌面、发布、安装或 S5b 整体结论。

[计划与收据](../plans/archive/280-spark-terminal-delivery.md) · [独立复审](../reviews/plan-280.md)
