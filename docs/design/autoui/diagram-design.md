# AutoUI Diagram 设计提案

2026-12-13 · 已确认在 **v0.7 开展 Diagram 工作**。当前仅记录调研、实验和设计建议，尚未立项。具体范围见[专题路线图](diagram-roadmap.md)，新包、接口、布局库与语法均为候选。

## 1. 先做一个有两个用户的图

开发者用 Auto 在文档里画一张订单系统架构图，导出 SVG。运维人员在同一张图上点选订单库，右侧趋势图切到该库的延迟。新数据到达时，订单库颜色改变，图上的位置保持不动。增加副本时才重新布局。这一个场景就能验证生成、自动布局、交互、Charting 联动和无窗口输出。

**Diagram 与 Charting 分别立项，公共绘图能力一起设计。** 判据是作者交给系统什么，以及系统需要解什么问题。

| 作者意图 | 负责方 | 例子 |
|---|---|---|
| 把值映射到位置、面积、颜色、宽度 | Charting | 时序曲线、热力图、按流量守恒分配带宽的桑基图 |
| 表达对象、包含、端口、因果或先后关系 | Diagram | 架构、流程、状态、ER、时序。按 QPS 给依赖边着色仍属拓扑 |
| 通过连线定义下一次运行的输入、路由或依赖 | [AutoUI Flow](flow-design.md) | 工作流审批、AI 视频生成管线、ComfyUI 式节点编排 |
| 给定几何后绘制、命中、输出 | 共用绘图层 | 字体度量、路径、箭头所需的填充与描边、裁剪、变换、主题、选择标识、SVG |
| 选择与跨图联动 | AutoUI 应用状态 | 业务键 `serviceId` 连接拓扑节点与序列筛选。焦点、选择和视口分别存储 |

建议在本仓独立孵化 `@auto/diagram-widgets`。保留 [ChartWidgets](../../specs/ui/chart-widgets.md) 的公开接口。两边先各交付一个消费者，再抽取已证实共用的代码。无需先建统一 Figure、让 Diagram 持有坐标轴或让 Charting 等待图布局器。是否在 AutoCharts 增加图文档工作区另议。

现有 `FlowDiagram` 表示流程图，沿用原名。可编辑的架构图、实时高亮的执行路径仍可用 Diagram。若用户改线后要改变下一次执行，建议用 Flow 编辑流程定义，再从同一版本生成只读 Diagram。两者可以共享画布交互和几何，分别维护文档与执行语义。

## 2. 从现有实现接续

- [早期设计](../../../../auto-lang/docs/design/autoui/diagram-components.md) 已讨论静态糖与动态记录两种入口。可核实的落地路线是 [PLAN-502](../../../../auto-lang/docs/plans/archive/502-diagram-phase1-flow.md) 和 [v1 契约](../../../../auto-lang/docs/specs/auto-lang/ui/design/diagram-components.md)。文档选择纯 Auto 布局。直接集成 D2 是这次重新评估的选项。
- [画廊 FlowDiagram](../../../../auto-os/widgets-gallery/src/front/components/flow_diagram.at) 在 Init 中做 DFS 去回边、分层、重心排序和坐标分配，支持 td/lr、SVG 标签、箭头和悬停。节点按 120×44 估算，分组平铺，直线按包围盒裁边。它适合做兼容样例和简单图基线。当前仓库 [aura.at](../../../crates/auto-ui-compiler/schema/aura.at) 的同名条目仍为 unclassified，未找到已发布的 Diagram 包。
- [示例页](../../../../auto-os/widgets-gallery/src/front/pages/flow-diagram.at) 记录了历史上的缺字段和多实例问题。[桌面桥](../../../crates/auto-ui-runtime/src/ui/ace_package_bridge/frame.rs) 仍有受条件限制的重复有状态组件检查。先在当前 AV、原生与 Web 实测，不能把旧 VM 证据当成本轮结果。
- [AutoDown](../../../../auto-down/autodown/packages/engine/src/render/preview.ts) 已通过 Mermaid 生成预览，并有[渲染工件约定](../../../../auto-down/docs/plans/archived/031-math-mermaid-edit-artifact.md)。可把它当作第二个用户，优先保留原始源码与预览能力，避免引入第二套文档格式。

## 3. 对标哪些库

| 库 | 值得采用的部分 | 用途和边界 |
|---|---|---|
| [D2](https://d2lang.com/tour/containers/) | [对象与边](https://d2lang.com/tour/connections/)、嵌套容器、独立显示名、[SQL 列](https://d2lang.com/tour/sql-tables/)、[类](https://d2lang.com/tour/uml-classes/)、[网格](https://d2lang.com/tour/grid-diagrams/)、[多画板](https://d2lang.com/tour/composition/) | 架构图的主要参照。选择哪些功能原生化，与是否能打开 D2 原稿分开验收 |
| [Mermaid](https://mermaid.js.org/intro/) 和 [PlantUML](https://plantuml.com/sequence-diagram) | [时序消息、激活、分支、循环](https://mermaid.js.org/syntax/sequenceDiagram.html) 和 UML 词汇 | 保留专用业务结构，优先支持存量文档。无需把每种箭头标点引入 Auto |
| [Graphviz dot](https://graphviz.org/docs/layouts/dot/) 和 [Dagre](https://github.com/dagrejs/dagre) | 分层、有向流与交叉控制，Graphviz 还可[输出几何 JSON](https://graphviz.org/docs/outputs/json/) | 简单依赖图质量对照。Dagre 单独可用，使用 D2 还会经过它的前后处理 |
| [ELK Layered](https://eclipse.dev/elk/reference/algorithms/org-eclipse-elk-layered.html) | 指定端口、正交线、开启层次选项后的跨容器边 | 用于检验复杂结构。直接使用 ELK 的选项与 D2 暴露的 ELK 选项应分别核实 |
| [React Flow](https://reactflow.dev/learn/layouting/layouting) | 画布、节点、连接点、选中和外部布局之间的边界 | 交互编辑器参照，拖拽和撤销晚于可生成、可查看的图 |
| [d2-rs](https://github.com/nelsonjchen/d2-rs) 和 [Merman](https://docs.rs/crate/merman/latest) | 前者拆分语言、布局、场景和输出，后者提供 Rust Mermaid 与绘制指令 | 技术栈适合原生和无窗口验证。分别锁定版本、图种和语料，不能用上游兼容声明代替本机验收 |

### D2 可以接三处

1. **接成图。** 原始 `.d2` 直接编译并输出 SVG。适合文档预览、批量导出和基准。保留原稿、资源清单、引擎与版本。生成一张图片只能证明预览成立。
2. **接场景。** [Go d2lib](https://pkg.go.dev/github.com/d2lang/d2/d2lib) 可以返回语义图和绘图目标。[d2scenebuild](https://pkg.go.dev/github.com/d2lang/d2/d2renderers/d2scenebuild) 可继续构建绘制场景。[D2.js](https://d2lang.com/tour/d2js/) 也能分开 compile 和 render。可在工具端验证特殊形状、箭头、文字、图层的映射。场景、语义与源码关联必须一起保存。
3. **只接布局。** AutoUI 提交测量后的节点、端口、包含关系和边，取回矩形、路由和标签位置。优先验证 [Rust TALA 的 Graph / Engine](https://docs.rs/d2-rs-tala/latest/d2_rs_tala/)，并与官方产物对照。可避免运行时拼接 D2 字符串、二次解析和随应用分发 Go 或 Node。此路径仍需自己实现形状、样式、时序、画板和导出。

**推荐原生图先试第 3 种，D2 原稿与质量参照走第 1 种。** 若主要成本来自特殊形状与版式还原，用第 2 种做对照后再决定是否采用。三条路径无需同时产品化。只需要插入静态 D2 原稿的场合，第一条已足够。

[TALA 已按 MPL-2.0 开源](https://www.d2lang.com/blog/tala-is-open-source/)，[布局支持表](https://d2lang.com/tour/layouts/)仍有实际差异。例如对象相对位置、固定位置和容器独立方向要看引擎。[TALA](https://d2lang.com/tour/tala/) 面向架构图并有列级路由。D2、Rust 移植、字体和图标分别清点版本、许可证、改动与分发材料，避免直接把外部源码复制进本仓 MIT 文件。

## 4. 同一份输入的实测

Windows x64，Node 25.2.1，`@d2lang/d2@0.4.0`，SVG 标记 D2 v0.11.0。用[探针](../../research/diagram-d2-probe.mjs)跑同一份中文架构图、SQL、时序和 steps。架构图包含两个容器、五个业务节点、七条边，含跨容器、重边、自环。三种引擎均能编译这些样例并导出架构图 SVG。每种引擎在同一实例内连续两次的架构图框、路径点、曲线标记一致。未测试跨机器稳定性或性能。

| 引擎 | SVG viewBox 尺寸 | 本例观察 |
|---|---|---|
| [Dagre](assets/diagram-d2-dagre.png) | 1486 × 722 | 7 条连接标为曲线，两个容器上下排列，读写线绕行较长 |
| [ELK](assets/diagram-d2-elk.png) | 1250 × 667 | 正交线，读写分开，消费回路绕到两组下方 |
| [TALA](assets/diagram-d2-tala.png) | 1260 × 509 | 本例较扁，消费回路留在组间。读、写、更新三条近邻线的标签归属仍值得人工检查 |

![D2 TALA 订单架构样图，左侧 AutoUI，中间服务层，右侧存储层](assets/diagram-d2-tala.png)

上图和表内两张对照图均为 D2 输出，用 `@resvg/resvg-js@2.6.2` 和本机 Microsoft YaHei 栅格化到 1200 像素宽。未经过 AGE。本机默认 rsvg-convert 曾把中文显示为缺字方框，显式配置中文字体后复核通过。字体回退必须进入测试。

| 实测细节 | 对设计的影响 |
|---|---|
| 同端点的读写两条边交换声明顺序，读边 ID 的末尾由 `[0]` 变为 `[1]` | Auto 为边提供独立业务 ID，保留外部映射。不能把 D2 序号持久化为选择 |
| `orders.owner -> users.id` 在 `diagram.connections` 中的端点是表，`graph.edges` 中的列索引是 1、0 | 保存列 ID 及端口映射。列移动后仍连原列 |
| 两个参与者、三条消息生成五条连接，其中两条属于生命线 | 只有三条业务消息。命中和读屏要区分装饰与语义 |
| 一个步骤继承基础画板的边，新增连接后从一条变两条 | [layers、scenarios、steps](https://d2lang.com/tour/composition/) 分别独立、继承基图、继承前一步。切换状态只负责选画板，还需计算继承和变更 |

复跑时在仓库根目录执行下列 PowerShell，不修改产品依赖。

```powershell
$probe = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probe | Out-Null
Copy-Item -LiteralPath docs/research/diagram-d2-probe.mjs -Destination $probe
Push-Location $probe
try {
    npm.cmd install --ignore-scripts --no-audit --no-fund --save-exact @d2lang/d2@0.4.0
    node diagram-d2-probe.mjs out
} finally {
    Pop-Location
}
```

### 不经过 D2 文本的 Rust 实验

用 [Rust 探针](../../research/diagram-tala-probe.rs)构造相同拓扑，传入两组、五个矩形节点的测试尺寸和七条边，固定单个种子。Windows 原生运行得到七个框、七条路由。四项父子包含检查、两条读写线分离、自环非退化、坐标有限、两次计算框与路由相等均通过。没有输入中文标签和特殊形状，不能用来比较最终观感或证明与官方输出等价。

测试的是 `d2-rs-tala 0.1.14`，该版 README 对标 Go D2 v0.10.1，与上面官方样例的 v0.11.0 有版本差异。该库及其 core 声明最低 Rust 1.98.1。本机 1.98.0 正常构建被拒，临时工程使用 `--ignore-rust-version` 后原生运行和 `wasm32-unknown-unknown` 的 `cargo check` 通过。后者未链接或在浏览器执行。未修改仓库工具链。正式选型需用支持的编译器重新构建并实跑目标端。

复跑使用满足依赖最低版本的 Rust 和已安装的 wasm32 目标。以下命令有意保留正式版本检查。

```powershell
$caseDir = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
cargo new --name diagram-probe --edition 2024 --vcs none $caseDir
Copy-Item -LiteralPath docs/research/diagram-tala-probe.rs -Destination (Join-Path $caseDir 'src/main.rs')
Push-Location $caseDir
try {
    cargo add d2-rs-tala@=0.1.14
    cargo run --locked
    cargo check --locked --target wasm32-unknown-unknown
} finally {
    Pop-Location
}
```

## 5. Auto 写法与方言的取舍

现有语法已经能把图当作应用数据传递。以下片段取自画廊的用法，`FlowDiagram` 由当地组件包提供。

```auto
FlowDiagram (direction: "lr") {
    nodes: .flowNodes
    edges: .flowEdges
}
```

建议新的官方包保留这一入口，通过适配层读取旧记录。下面是面向分组和稳定选择的**拟议接口**，沿用 Auto 的 model、记录、列表、组件参数和属性绑定。尚未通过编译验证。示例省略应用事件与包导入。

```auto
model {
    services List = [
        { id: "sales", label: "订单服务" }
    ]
    vertices List = [
        { id: "ui", label: "AutoUI", parentId: "", shape: "rect" },
        { id: "api", label: "订单接口", parentId: "sales", shape: "round" },
        { id: "db", label: "订单库", parentId: "sales", shape: "cylinder" }
    ]
    calls List = [
        { id: "submit", from: "ui", to: "api", label: "提交" },
        { id: "read", from: "api", to: "db", label: "读" },
        { id: "write", from: "api", to: "db", label: "写" }
    ]
    picked str = "db"
}
view {
    FlowDiagram (direction: "lr", selectedId: .picked) {
        groups: .services
        nodes: .vertices
        edges: .calls
    }
}
```

拓扑来自服务发现、数据库 schema 或程序分析时，作者直接构造这些记录。静态教程或 AI 生成的架构图则会反复书写 ID、父节点和端点。先比较下列两种简写的可读性、错误定位和编辑成本。

| 选择 | 收益与成本 | 建议 |
|---|---|---|
| 普通组件参数 + 记录 | 直接绑定、批量生成、跨后端沿用已有语法。手写有重复，字符串 ID 缺少重命名支持 | 首个正式入口。作为其他入口的等价参照 |
| 沿用 Auto 的调用与块外形，局部收集图声明 | 可按层次写节点。需要在布局前收集语义对象，普通 slot 默认产出 UI 子树，不能假定它会返回图记录 | 先试纯函数构造器，再评估局部收集器 |
| 限定在 diagram 块里的语法糖 | 可以直接写箭头、路径、前向引用。需要作用域、重命名、格式化、源码映射和多后端降级 | 有作者测试支持后单独提案 |
| 完整 D2 式 Auto 方言 | 还要处理隐式节点、重复定义、作用域、通配、变量、导入、画板继承和版本兼容 | 暂缓。已有 D2 文件可直接走显式导入或原稿预览 |

例如，若后续引入局部糖，和上面的记录等价的作者体验可以是下面这样。**这是概念语法**，`edge read: ...`、节点引用和图块均未实现。

```text
diagram (direction: "lr", selectedId: .picked) {
    node ui "AutoUI"
    group sales "订单服务" {
        node api "订单接口" (shape: "round")
        node db "订单库" (shape: "cylinder")
    }
    edge submit: ui -> sales.api (label: "提交")
    edge read: sales.api -> sales.db (label: "读")
    edge write: sales.api -> sales.db (label: "写")
}
```

本例中节点 ID 在画板内唯一，`sales.api` 校验所属关系后解析为 `api`。分组变更只更新路径。兼容 D2 不同容器同名对象时，导入器分配不同内部 ID，保存原始路径与反向表。原生模式允许前向引用，收集完成后对悬空端点报错，D2 模式遵循其隐式建点规则。Auto 和 AGE 已有 `node` 等上下文，任何糖只在限定区域内生效。先验证普通库函数，遵循[语言侧的领域语法与来源定位方向](../../../../auto-lang/docs/design/79-amp-unified-meta-programming.md)。

## 6. 图的语义和绘制如何分工

| 责任 | 建议输入与输出 | 应保持的约束 |
|---|---|---|
| 文档与数据 | Auto 记录、可选的 D2 或 Mermaid 原稿 → 文档、画板、来源映射、诊断 | 保留原文与位置。一个图只设一个可编辑来源。导入需要显式报告不能转换的对象 |
| 图类型 | 结构图含分组、节点、端口、边。时序图含有序参与者、消息、激活和片段。树、日历任务另设类型 | 共用 ID、主题、文档与输出。时序消息必须保序，不能交给通用分层器重排。[D2 时序图](https://d2lang.com/tour/sequence-diagrams/)还有不同的作用域 |
| 校验与测量 | 表达式求值 → 补齐默认字段 → 解引用 → 样式 → 字体整形与换行 → 节点、行、端口与标签尺寸 | 重复 ID、包含环、未知端口和不支持的约束有位置或记录索引。业务边有环合法。保留原始 ID 与显示名 |
| 布局与布线 | 已测量对象、约束、方向、可选上次位置 → 框、端口锚点、路由、标签框、总边界 | 支持自环、平行边和跨层连线。曲线控制点不能当折线点。变换后箭头仍按末端切线贴边 |
| 绘图与命中 | 布局结果 → 带对象 ID 的逻辑路径、文本、图标、绘制次序、命中区、可读摘要 | 屏幕与 SVG 共用同一次布局。文字随图缩放。命中按逆变换后的形状、线宽容差和遮挡次序进行 |
| 宿主 | AutoUI 处理焦点、键盘、选择、滚动和提示。原生与 Web 消费图形结果，AGE 负责适用的绘制与合成 | 宿主接收可绘制内容，业务语义留在应用。布局不在每帧及 GPU 提交路径执行 |

**不要为每个业务节点创建一个 AGE 游戏实体。** [AGE 2D](../../../crates/autographics-prototype/src/render2d/mod.rs) 可利用相机与绘制基础，[TextRenderer](../../../crates/autographics-prototype/src/render2d/text.rs) 的简单字符布局路径不足以证明多字体整形和中文回退已满足需求。先用 AutoUI 文本链测量，再验证同一结果能否回放。

[AutoUI RQ v3](../../specs/runtime/rq-render-packets-and-resources.md) 和 [DisplayOp](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/message.rs) 已有 Path 与 GlyphRun，但路径为烘焙后的设备坐标，字形也绑定字体身份和物理位置。逻辑场景应保留在这一步之前。首轮可用现有 SVG 路径出图，再对照实际的 UI 绘制与 RQ 回放。[AGE RQ 首版](../../specs/runtime/age-renderqueue.md) 验证的 AgeScene 是有限静态网格合同。暂不新增 Diagram 协议标签，不以贴一张 SVG 纹理证明矢量命中、重排或文字保真。

### 状态和更新

- 持久业务键用 `(document, board, kind, id)`。跨组件事件另带 `instanceId` 与数据版本。键盘焦点、悬停、业务选择和镜头状态独立。旧画廊无边 ID 的数据只能在一次快照内寻址，不能承诺跨版本跟踪。
- 拓扑、折叠、字体、文案尺寸、方向和布局参数进入布局缓存键。选择、平移和纯颜色变化复用布局。视口宽度只在改变换行约束时触发布局。异步请求携带版本，丢弃过期结果，失败保留上次有效图并显示诊断。
- 宿主按业务键发送选择请求，父模型确认后投影到图和关联图表。焦点能遍历到重边和表列，提供文本邻接列表。拖动、连线、撤销等写操作后续明确来源与冲突规则。
- 原稿预览优先在本地工具或隔离工作线程内执行，使用受限的项目文件映射和资源预算。默认禁用远程加载与任意文件读取，限制展开量、时间及内存。链接由宿主裁决，外部 SVG 经验证再展示。保留错误的源文件、行列和未支持项。

## 7. 如何衡量 D2 覆盖

每个样例分别记录四个结果，**原稿能否预览、语义能否导入、Auto 能否直接表达、交互与导出能否复现**。另记测试的工具版本、引擎、字体和平台。原稿透传不计入可编辑覆盖。以下是工作清单，均未承诺完整兼容。

| 分组 | 重点检查 | 原生优先级 |
|---|---|---|
| 对象与连接 | 四种方向、链、标签、形状、自环、重边、样式、图标、超链接 | 首批做常用子集 |
| 结构与布局 | 分组、层次、跨容器、网格、相对位置、固定位置、内部方向 | 先分组和跨容器，约束按后端列支持表 |
| 特殊语义 | SQL 表列、UML 成员、时序消息、笔记、激活与分组 | 先列端口，再时序，后扩类图 |
| 内容和复用 | [样式类](https://d2lang.com/tour/classes/)、变量、通配、[导入](https://d2lang.com/tour/imports/)、富文本、代码、公式、主题 | 原稿优先。Auto 侧先用自己的变量、函数和主题 |
| 多画板和交付 | layers、scenarios、steps、跳转、动画及[多格式导出](https://d2lang.com/tour/exports/) | 先静态 SVG，再逐项评估继承与回放 |

若目标升级为“打开任意 D2 文件并保留上游观感”，优先固定官方版本和引擎提供原稿渲染。若还要求所有内容可用 Auto 编辑，应另立兼容工程，先规定对应的版本、扩展、字体、资源与误差。把这两种目标分别报价、验收。
