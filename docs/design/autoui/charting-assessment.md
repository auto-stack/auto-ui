# AutoUI Charting 能力评估与对标记录

2026-12-13 · 本次评估支持将 Charting 与数据可视化列为 AutoUI 独立路线。已确认从 **v0.7 开始深入设计与实现**。本文保留现状、差距和抽测证据。后续方向见[设计文档](charting-design.md)，候选顺序见[专题路线图](charting-roadmap.md)。已有交付记录见[组件库扩展路线 §3.6](component-library-extension-strategy.md#36-图表扩展顺序)。

## 为什么现在值得分出来

目前有 [9 个图表组件与 ChartFrame](../../specs/ui/chart-widgets.md)，另有 [MapChart](../../specs/ui/map-chart.md)。按公开组件计数，共 10 个。按图形原理看，面积、迷你趋势和柱线组合可复用折线或柱形的大部分能力。按图种数比较会夸大成熟度。

| 用户任务 | 已有能力 | 仍需应用自行解决的部分 |
|---|---|---|
| 展示季度收入与构成 | 分组与堆叠柱、折线、面积、环形、单轴柱线组合。已有图例、悬停或选择 | 把阈值、区间带和任意数量的系列放入同一坐标系。负值、小数和缺测的支持因组件而异 |
| 从 CSV 分析异常 | 连续双轴散点，十进制分箱直方图，矩阵热力图，离线分区地图 | 框选散点后按原始记录筛选直方图和表格，反向高亮，清空恢复 |
| 持续观察 CPU | Sparkline 有时间窗口、缺测断线和固定值域 | 大图仍由应用计算 SVG 路径。多图共用光标、暂停回看、增量追加和降采样缺公共接口 |
| 用代码制图并交付报告 | 应用可调用预制组件，AutoCharts 有部分图种的独立 SVG 输出 | 从同一图形定义生成子图、注释、屏幕预览和文件，且无需窗口也能绘图 |

已有积累值得保留。散点的重合记录可分开选，直方图用定点计算处理分箱边界，热力图和地图共用离散色阶，多个组件能用键盘和 MCP 操作，并拒绝过期选择。下一轮可以把这些保证推广到组合图和动态图。

### 三处最有说服力的代码证据

1. [LineChart](../../../packages/chart-widgets/line_chart.at) 以序号等距放置 X，Y 域从零按整数最大值推导，写出 `path0…path3`，X 标签超过 20 个时抽样。实测 09:00、09:01、10:00 三次采样的 X 坐标是 40、295、550。分类轴这样画合理，连续时间轴的中间点应在 48.5。第五个系列还可能参与定域却没有路径槽位。
2. [AutoMonitor 每核卡片](../../../../auto-monitor/src/front/app.at) 已用 Sparkline，[主图数据层](../../../../auto-monitor/src/front/sys_store.at) 仍拼接 CPU 等路径，[视图](../../../../auto-monitor/src/front/performance.at) 自行画轴和曲线。公共时序绘图可以直接替换这部分重复工作。
3. [AutoCharts 预览](../../../../auto-charts/src/front/app.at) 混用对象行、文本单元格和按版本重建的组件。[导出端](../../../../auto-charts/src/back/chart_project.at) 另有 `render_bar_svg`、`render_scatter_svg`、`render_histogram_svg`、`render_combo_svg`。两处修改刻度、布局和过滤规则都要重新对账。

## 两个参照系

| 对标 | 最值得借鉴的能力 | AutoUI 的近期目标 |
|---|---|---|
| ECharts 的交互图表 | [dataset 与编码](https://echarts.apache.org/handbook/en/concepts/dataset/)、[坐标系、缩放、刷选和时间轴](https://echarts.apache.org/en/cheat-sheet.html)、[动态更新](https://echarts.apache.org/handbook/en/how-to/data/dynamic-data/) | 同一份数据供多图复用。允许交互改变视口和选择，数据变化时按稳定键保留状态 |
| Matplotlib 的程序化绘图 | [Figure、Axes 与 pyplot](https://matplotlib.org/stable/users/explain/quick_start.html)、[统计与网格图](https://matplotlib.org/stable/plot_types/index.html)、[逐帧更新](https://matplotlib.org/stable/users/explain/animations/animations.html)、[savefig](https://matplotlib.org/stable/api/_as_gen/matplotlib.pyplot.savefig.html) | 可显式构造画布、子图和图层。先支持折线、点、区间、标注和无窗口 SVG，按需求扩展科学绘图 |

优先对齐 ECharts 的应用交互，同时借鉴 Matplotlib 显式的 Figure/Axes 组合方式。暂缓 ECharts option 兼容、pyplot 全局状态、完整数值计算栈和自建渲染引擎。仅面向浏览器且急需特殊图种时，可以评估 ECharts 适配器，单独说明原生、导出与自动化支持范围。

关于组合绘图、用户标注与跨应用复用的建议已整理到[设计方向](charting-design.md)。图种扩展、动态可视化和性能验证建议由[路线图](charting-roadmap.md)统一维护。

## 附录 · Windows 抽测与证据边界

2026-12-13 使用当前示例和组件源码、已有二进制运行 [verify_chart_widgets.py](../../../tests/product/verify_chart_widgets.py) 中的部分场景。脚本登记了 20 个用例。未重建整个工具链，未跑全矩阵、Linux 或性能基准。下表中的哈希为本地 CLI 与 UI 工具 SHA-256 前八位。

| 配置 | 观察结果 |
|---|---|
| 原生 AV，`ce22a346 / f0214462` | 散点、直方、迷你趋势、柱线、热力、地图的选择用例及柱图零基线用例均有通过记录。迷你趋势与零基线首次超过 10 秒，复跑通过。四图切换两次等待状态超时 |
| 同批工具 `20e3591c / d2075735` | Vue 构建后四图切换与正负柱图零基线复跑通过，零基线用例首次超时。原生复测仍遇到 MCP 端口清理或总时长超限，未据此判定组件逻辑有误 |

**独立折线试验。** 复制 [demo](../../../examples/chart-widgets-demo/src/front/app.at)，将 `trend` 改为三行，时间标签为 09:00、09:01、10:00，数值列 v 为 10、12、16，w 为 20、23、26，设 `curve="linear"`。同批工具生成 Vue 后，第一条路径读回 `M 40 200 L 295 188 L 550 164`。另一次将 v、w 重复映射成五个有独立标签的系列，读到 A1 至 A4 和四条数据路径。改用五个不同数值列的试验在生成阶段报 `verify.uninitialized-read`，该变体未进入渲染，原因待查。以上均使用临时副本。

两次独立试验保存 SVG 路径后在关闭浏览器时卡住，已终止对应的测试进程。路径用于核对几何，不计为完整用例通过。

[原生启动辅助函数](../../../tests/product/wayland_session.py) 默认调用 `auto run -r vm`，本机 Windows CLI 已拒绝此入口。抽测只在进程内把命令替换为 `auto run -r av`，保留断言和 10 秒时限。旧工具组合下 Vue 生成页的解码器无法识别紧凑元素指令，更换同批工具后页面可加载。用例总耗时包含启动和退出，不能作为图表帧率。

测试本身也需要维护。[组件规范](../../specs/ui/chart-widgets.md) 引用的 `chart_widgets_package.rs` 已随旧 VM 测试退役。原生零基线用例仅检查快照里的刻度字符，Vue 才比对 SVG 的实际 Y 坐标。建议先让两端都能验证几何，再将历史验收记录作为当前能力依据。
