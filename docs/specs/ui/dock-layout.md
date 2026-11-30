# DockLayout 与 DockPanel

交付来源为 [PLAN-093 r2](../../plans/archived/093-dock-layout-and-panels.md)。

## 1. 受控工作区

`packages/dock-layout` 提供窗口内的 `DockLayout` 和 `DockPanel`。`DockLayout` 接收 `layout` 和 `defaultLayout` 两个 JSON 字符串、`panels` 面板表、`revision` 和 `disabled`。`DockPanel(panelId)` 保留调用方默认插槽。一个面板的 `id` 映射到一个命名的 `slotName`，标题、最小宽高和可关闭状态来自面板表。

`layoutRequested(str)` 发出 `{seq,baseRevision,command,layout}`，其中 `layout` 是完整候选。`seq` 按实例递增。应用核对当前 `baseRevision` 后一次接受整个候选并更新 `revision`。`command.type` 取 `activate`、`move`、`resize`、`hide`、`restore` 或 `reset`。`move` 的目标为当前标签组，位置为 `left`、`right`、`top`、`bottom` 或 `tab`。

## 2. 布局数据和尺寸

版本 1 布局包含 `version`、`root`、`nodes` 和 `hidden`。节点 ID 与面板 ID 各自成名空间。每个节点从根可达且至多有一个父节点，布局无环。每个面板恰好出现在一个 `tabs` 节点或 `hidden` 中。`tabs` 包含非空有序 `panels` 和其中一个 `active`。`split` 含 `axis`、至少两个有序 `children` 及和为 10000 的正整数 `weights`。移空的组被移除，单子分割被折叠。`root: null` 和 `nodes: []` 表示所有面板均隐藏，仍可用面板菜单恢复。

分配尺寸时先扣分隔线，按权重分配余量。低于子树最小尺寸的项固定到最小尺寸，其余项重新分配。内容超过视口时可滚动，恢复菜单过宽时可独立横向滚动。resize 先限制相邻轨道至其最小尺寸。实际位移为零时保留原权重且不发请求。产生位移时以最大余数法规范化权重，相同余数按子节点顺序处理。

配置错误经 `error(str)` 返回 `{code,message}`，代码包括 `invalid_layout`、`unknown_panel`、`invalid_slot`、`unsupported_layout_version` 和 `invalid_size`。有有效布局时保留上一份有效布局与面板表。首次遇到无效布局时尝试有效默认布局。没有可用布局时显示错误和重置入口。

## 3. 操作和内容身份

普通指针可拖动活动标签及分隔线。移动菜单、键盘操作和拖动沿同一候选计算。Escape 取消未完成的手势。不可关闭面板没有隐藏动作。`revision` 或布局相关配置变化会失效已生成的交互节点及未完成手势。相同 ID 在不同实例各有独立的事件接收方、候选序列和面板内容。

面板内容按调用方实例和稳定面板 ID 保持。移动只改变布局几何。隐藏时保留调用方组件状态，隐藏内容退出绘制和交互。已打开编辑面板继续使用原文档、输入焦点、光标和撤销历史。

## 4. 应用所有权与产品门

应用以自己的工作区 Storage 键保存布局。文件、草稿、文档、凭证和业务对象由调用方管理。独立工作台展示面板移动和应用保存/恢复。041 使用原有 Explorer、CodeEditor、ConsolePanel 及 action 声明，应用编辑器 Store 继续拥有文档、dirty、撤销和退出确认。041 读取到无效保存值时显示错误和有效默认布局。原控制台动作可基于该默认布局执行并保存有效候选，启动时保留原保存值。

验收覆盖 Windows 和 Linux 原生 VM、生成的 Vue、普通指针与键盘、坏配置、同名双实例、真实几何、窄窗、移根和正常退出重开。产品门核对移根副本、实际运行的 Vue 生成产物和工具的身份。

## 5. 插槽和渲染

调用方用字面量名称声明具名插槽。接收方的动态 outlet 解析的是自己的名称表达式，命中后在调用方作用域求值内容和事件。Native 普通与带跟踪的视图构建及 Vue 生成共享此约定，保留字面量和默认插槽。布局用所提供的具名插槽清单检查面板表。缺失、空或重复名称报 `invalid_slot`，避免把面板内容接到其他调用方或默认插槽。
