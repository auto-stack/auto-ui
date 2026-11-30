---
plan_id: PLAN-093
status: archived
completion_kind: delivered
feature_name: DockLayout 与 DockPanel 通用工作区布局
author: [Codex]
created_at: 2026-11-14
updated_at: 2026-12-01
plan_revision: 2
current_step: 8
total_steps: 8
supersedes_spec_components: []
new_spec_components: [docs/specs/ui/dock-layout.md]
touched_goals: []
---

# PLAN-093 通用工作区停靠布局

## 0. 变更摘要

提供DockLayout / DockPanel，供编辑器、文件管理器、调试台、数据工作台在单应用窗口内组织侧栏/主区/底栏。复用现有可调整面板、tabs、slots与布局机制，首版不做OS浮动窗口。路线CL-16，见[组件库strategy](../../design/autoui/component-library-extension-strategy.md)。r2 已交付正式包、工作台和 041 消费，复审及各端验证见第 9 节。

## 1. 目标

水平/垂直分割、调整比例、标签分组、同窗口移靠、显示/关闭/恢复面板、默认布局重置、布局序列化交给应用保存。普通拖动、键盘及命名菜单操作共用同一布局命令，MCP不必靠屏幕坐标猜拖动终点。

非目标：OS级窗口停靠、跨应用窗口嵌入、多窗口浮动/跨屏、Dock工具栏启动器、专业场景渲染、关闭业务文档、重写所有示例。Windows/Linux native VM及Vue同义，macOS支持不以无实测声明。

## 2. 架构方案

应用提供面板注册/内容和受控layout树 → 校验 → 现有布局/slots呈现 → 用户操作发layout command → 应用接受新layout并可持久化。组件只持手势/焦点临时态，不持第二份业务文档/console/editor对象。

新增`packages/dock-layout/`，公共名字避免resizable内置冲突。现有runtime `native_dock`是OS原生窗口槽/Win32功能，不是编辑器DockPanel，不将其Windows专有机制用作跨平台实现。T-01必须证明任意面板slot及稳定内容身份的真实路径。

## 3. 技术栈

`.at`正式包、现有tabs/布局/slot及必要通用resize/指针事件、主题/MCP、VM/Iced和Vue。布局变更为数据，不增加语言语法或全局window manager。应用保存布局使用现有Storage，组件不写用户全局布局。

## 4. 需求分析与背景调查

用户要求约一半常见跨应用组件先建实施计划，本合同为通用工作台布局，当前阶段计划/路线，后续按Plan实施。未指定模型/预算/子代理或跨仓发布。观察HEAD `93e6b924749a45c5c6c390725a4bb2d8a10bfc07`。

已读Specs索引、结构/主题/示例归属、native验证；无正式DockLayout Spec，schema声明不代表完整运行交互。

| 已核路径 | 观察和边界 |
|---|---|
| `crates/auto-ui-compiler/schema/aura.at` resizable/resizable_panel/resizable_handle | 有方向/比例/min/max声明，元数据web/iced为none；需沿实际converter验证，不据此假定可拖动 |
| `crates/auto-ui-runtime/src/ui/aura_view_builder/{slots.rs,child_widgets.rs}` | 现有组件slot和子组件装配位置，必须验证动态移靠不丢内容身份 |
| `crates/auto-ui-runtime/src/ui/native_dock/mod.rs` | NativeSlot/NativeHwnd/Win32 slot，不是本Plan要抽取的面板布局 |
| `examples/ui/041-auto-edit/src/front/{app.at,console_panel.at,editor_store.at}` | 已有编辑主区/控制台/侧栏；app SHA256 `24E261227E59B5E17B98E059C56BD59EFA5E64F5B259FFDC3096BA3E9B45C929` |
| PLAN-084/085及041现有actions | 前两计划也会改041，迁移消费时须等待其合入并重基线；动作/文档仍归Editor，布局不关闭文档 |

## 5. 详细设计

- 布局为有version的数据树，r2固定为可序列化的节点表+root引用；split含axis/weights/children，tabs含稳定panelId/active，面板元数据与slot内容分开。T-01验证slot机制能承接，不把代码字符串存入布局。
- 注册及布局中ID唯一、引用有效、每面板最多挂一次；重复/未知/循环/非法split比例具名拒绝，不静默丢失内容。恢复坏布局保留上一有效布局；首次坏布局使用明确的调用方默认布局并报告错误，不半发布。
- 首版在同窗口左右/上下移靠或合并标签组，移动与resize走统一命令模型；提供菜单“移到左/右/下/并入组”和普通可调比例入口/键盘操作，拖动也必须实装并复用该命令，不以只有静态分栏代替停靠。
- resize夹取面板minSize，窗口过窄时提供明确紧凑/可滚动策略，不能把活动内容或恢复操作挤出不可达区。Escape取消当前拖动恢复手势起点；没有业务值提交副作用。
- 关闭仅隐藏closable面板，可从可见面板菜单恢复，不关闭文档/丢数据；不可关闭主面板没有close action。默认布局重置同样通过受控请求，保留面板内容/文档状态。
- 面板移动/切标签/隐藏恢复不重建应用文档/播放器等业务会话；仍可见控件焦点按panelId恢复。若底层必须重挂视图，保留业务owner和稳定内容身份，真实Editor文档、光标/撤销不得丢失。
- 外部layout修订取消旧拖动；旧节点/命令绑定实例、layout revision、panelId，不能按tab位置命中另一个面板。同页双DockLayout、同名面板互不串扰。
- 布局序列化不含应用数据/凭证/原生句柄，应用持有按App/workspace区分的Storage键。重开恢复与未知版本拒绝由示例真实演示，不直接改主机用户工作区。
- 新独立工作台示例先证明通用slots，041消费再接其现有侧栏/编辑器/控制台，保留actions字符串锚及业务handler。T-04等待084/085交付后重基线，不并发覆盖其消费改动。

### r2 执行接口与样例

按用户2026-11-14再次审核与样式参考要求细化；先读[执行与视觉指南](../../design/autoui/common-components-execution-and-visual-guide.md)中093区域/窗口内布局，图中“文件/属性/console”只是应用传入的内容。

| 接口 | r2合同 |
|---|---|
| DockLayout props | `layout/defaultLayout:str`（JSON）, `panels:List=[]`, `revision:int=0`, `disabled:bool=false`；应用持有正式layout和存储键 |
| panel元数据 | `{"id":"assets","title":"资源","slotName":"panel-assets","closable":true,"minWidth":160,"minHeight":80}`；id唯一，slotName对应调用方实际提供内容 |
| DockPanel | 薄内容容器，接收`panelId:str`并保留默认slot；不自动另建文档、对象或一套title/closable真值，chrome由DockLayout的panel元数据生成 |
| 请求 | `layoutRequested(str)`含seq/baseRevision、command和完整合法candidate layout；command类型activate/move/resize/hide/restore/reset。应用只在身份仍匹配时原子接受整个candidate |
| 错误 | `invalid_layout/unknown_panel/invalid_slot/unsupported_layout_version/invalid_size`；坏候选不发布半树；无合法default时显示可恢复错误壳，不捏造面板 |

布局样例：

```json
{"version":1,"root":"split-main","nodes":[
 {"id":"split-main","kind":"split","axis":"horizontal","children":["g-assets","g-main"],"weights":[2500,7500]},
 {"id":"g-assets","kind":"tabs","panels":["assets"],"active":"assets"},
 {"id":"g-main","kind":"tabs","panels":["notes","preview"],"active":"notes"}
],"hidden":["console"]}
```

split至少两个children，weights为正整数、和10000，分别对应可分配尺寸比例；tabs的active必须在非空panels中。nodeId与panelId是不同命名空间，引用字段不得混用；每个注册panel恰好在一个tabs或hidden中。所有node从root可达、不得成环/多父；全隐藏时root=null/nodes=[]为正常空布局，恢复菜单仍可用；不可关闭面板不得隐藏。

将console恢复并移到g-main下方的完整请求例：

```json
{"seq":6,"baseRevision":2,"command":{"type":"move","panelId":"console","targetGroupId":"g-main","placement":"bottom"},"layout":{"version":1,"root":"split-main","nodes":[
 {"id":"split-main","kind":"split","axis":"horizontal","children":["g-assets","split-work"],"weights":[2500,7500]},
 {"id":"g-assets","kind":"tabs","panels":["assets"],"active":"assets"},
 {"id":"split-work","kind":"split","axis":"vertical","children":["g-main","g-console"],"weights":[7500,2500]},
 {"id":"g-main","kind":"tabs","panels":["notes","preview"],"active":"notes"},
 {"id":"g-console","kind":"tabs","panels":["console"],"active":"console"}
],"hidden":[]}}
```

placement为left/right/top/bottom/tab；tab目标为现有tabs。移动后空组删除、单子split折叠；hide只改布局，不删除业务内容。resize先按minSize夹取，再以固定10000权重规范化；Escape撤销未提交手势，普通绘制不发layoutRequested。上述样例registry应同时包含assets/notes/preview/console，不能只注册表中单条assets元数据。

尺寸分配先扣除split handle，再按权重分配；不足子树最小尺寸者固定到min，剩余空间按其余权重重新分配。若最小尺寸之和仍大于视口，则工作区保留该最小内容范围并提供可达滚动/面板菜单，不能把最小尺寸降到0。序列化权重按最大余数法归一到10000，余数相同按children顺序；T-01探针须用二分和三分布局核对实际bounds，而不是只比权重数值。

内容接法沿已存在的调用位`slot(name: "panel-assets") { … }`及outlet，不把组件函数/原生句柄塞JSON。**当前`aura/types.rs::slot_element_name`只处理字面量/Ident，字段表达式不能被当作已经支持的动态outlet**。T-01需验证按slotName绑定，必要时在UI compiler/Vue与runtime普通/tracked两路径作最小动态name求值适配，保留原字面量slot行为；不是新增语言动态代码或跨App窗口功能。

业务内容owner/身份按panelId持有，不依tab序号/当前路径；slots必须回调用方作用域求值。外部revision变化取消拖动，旧candidate不能覆盖新布局。拖动和可寻址菜单走同一candidate生成/验证，resize普通精确入口可用比例预设/键盘，不必另加087硬依赖。

### 规范增量

| delta_id | add/modify/retire | docs/specs/... target | before/after rule | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | add | docs/specs/ui/dock-layout.md | 无正式工作台布局→面板/分割/标签/移靠/校验/序列化合同 | 通用工作区复用 | AC-01,AC-02,AC-03 |
| SD-02 | add | docs/specs/ui/dock-layout.md | 无专门门→内容owner/焦点/MCP修订、Editor消费、平台/持久化门 | 调布局不丢业务状态 | AC-04,AC-05,AC-06 |
| SD-03 | add | docs/specs/ui/dock-layout.md | 字面量slot路径的现有边界→记录本组件所需动态outlet绑定及ordinary/tracked/Vue兼容义务 | 让面板可按稳定ID移靠 | AC-01,AC-04 |

拟树`D:/autostack/.wt/ui-093/auto-ui`、分支`codex/ui-093-dock-layout`，未创建。实现/最终独立review顺序同树，本轮不写canonical。

## 6. 测试设计

T-04新`examples/dock-workbench/`，T-05新`crates/auto-ui-tools/tests/dock_layout_component.rs`及`tests/product/verify_dock_layout.py`，统一`--auto-bin/--ui-tool-bin/--out-dir/--backend native|vue`；均拟执行。T-01先以不同内容的多panel证明slot/事件/移动/销毁整条链，再确定必要引擎适配。

| Case ID | AC / 实际入口与输入 | 区分性断言 | work owner / 边界 |
|---|---|---|---|
| V-01 | AC-01,02 正式包多panel，重复ID/未知引用/循环/非法比例/坏恢复版本 | 合法slot实际显示；非法树受控拒绝且上一有效布局及内容完整，不半发布 | T-01/02/05 |
| V-02 | AC-02,03 普通拖动与菜单/键盘移靠、resize边界/Escape、标签/隐藏/恢复 | 两入口产生等价布局；比例/命中与实际bounds一致；取消恢复；不可关闭主面板无动作 | T-02/03/05 |
| V-03 | AC-04 同名双实例、layout换代、旧tab/handle action、移动正在编辑panel | 旧动作拒绝当前正例可用；另一实例不变；输入焦点/文档与撤销状态不丢 | T-03/05；真实内容owner |
| V-04 | AC-05 041编辑未保存文本→移靠/隐藏恢复→继续编辑/撤销；布局应用Storage后重开 | 文档内容/dirty/撤销准确，原actions仍可用；恢复布局正确、不把布局当文档数据 | T-04/05 |
| V-05 | AC-04,06 Win/Linux native+Vue，浅深/窄窗/移根、正常退出重开 | 所有标题/菜单/resize可达，bounds/focus真实；owned进程/端口清理和新会话成功 | T-05/06；Q-01受影响项闭环 |

拟命令：`cargo test -p auto-ui-tools --test dock_layout_component`；`python tests/product/verify_dock_layout.py --auto-bin <cli> --ui-tool-bin <tool> --out-dir <isolated> --backend native`，Vue另跑。T-01核定现有slot/布局回归目标及041真实读回入口，不把native_dock_e2e当跨平台面板验收。

测试通过当前树普通命令/手势修改布局，不注入layout字段。比较真实panel bounds和业务内容，不只比较序列化字符串。NVM身份/失败对照/正常退出重开必需，缺runner/slot能力保持缺口；最终review独立上下文同树，不在本轮创建代理。

### r2 补充验证与启动交接

- **V-06**（AC-01/02/04/06，work，T-01/05）：同一注册内容移到另一组时调用方变量/CodeEditor文档、光标/撤销仍正确；动态slotName真正取对应内容，不全部落默认slot；literal slot正例保留。对r2样例执行hide/restore/resize后序列化再读回，比较真实bounds；按指南§3.2拍窄窗/菜单/分割handle。
- T-01探针必须同时验证实际slot查找、ordinary/tracked及Vue、内容scope/存活；这里只证明静态三栏或JSON解析不够。失败若属于可在UI内修复的最小适配列精确路径；超出原范围则先needs_replan，不丢弃内容保持AC。
- T-04仍等084/085正式交付后重基线041；原actions锚、文档dirty/undo和console业务归应用。先跑独立workbench再迁Editor，不能以独立demo通过替代041消费门。

## 7. 验收标准

| ID | owner_stage | 关闭依据 |
|---|---|---|
| AC-01 | work | 正式包真实slots/解析/运行/移根，旧resizable和native_dock不被混淆或遮蔽；V-01/05 |
| AC-02 | work | 布局校验/拒绝保旧、split/tab/移靠/resize符合§5；V-01/02 |
| AC-03 | work | 拖动与菜单/键盘同义、取消/隐藏恢复/重置/不可关闭边界正确；V-02 |
| AC-04 | work | panel内容owner/焦点/双实例/layout修订与旧action安全；V-03/05 |
| AC-05 | work | 041真实编辑内容/dirty/撤销、原actions和应用布局保存/重开正确；V-04 |
| AC-06 | work | Win/Linux native+Vue、真实bounds/视觉/移根/退出重开证据齐全，受影响Q-01闭环；V-05/06及执行视觉指南§3 |
| AC-07 | review | 独立复核AC-01…06/SD、slot/内容生命周期及bounds oracle，固定提交，无必需门缺口 |
| AC-08 | merge | Spec、合并/归档/strategy最终链接及实际清理准确，不以merge补正确性 |

## 8. 执行步骤

| 任务 | owner_stage / 依赖 | 路径与结果 | 验证/预期 | AC |
|---|---|---|---|---|
| T-01 [x] | work / 无 | 新`docs/reviews/plan093/decisions.md`验证动态slots/内容owner/指针和resize、恢复schema、041oracle/runner/Q-01；以§5 r2接口为准，机械决策按公共指南§5记录 | 多panel整链真实探针，固定可行API/最小引擎改动；不假定schema声明已可拖动 | 01…06 |
| T-02 [x] | work / T-01 | 新`packages/dock-layout/`树/命令/验证/受控布局，必要通用slot/resize修复由探针定位 | V-01/02坏输入保旧、真实移靠/比例断言通过 | 01…03 |
| T-03 [x] | work / T-02 | DockPanel命中/标签/拖动/菜单/键盘/MCP/内容身份与focus | V-02/03两入口同义、旧事件拒绝/内容保留 | 03,04 |
| T-04 [x] | work / T-03 + 084/085评审交付并重基线041 | 新`examples/dock-workbench/`先消费；041原侧栏/编辑器/console接包和应用Storage | V-04真实文档/撤销/布局读回，保留原actions锚和业务 | 05 |
| T-05 [x] | work / T-04 | 新上述tools/product门，全部V落地及必要原slot/Editor回归 | §6入口逐平台/后端真bounds/内容/失败及退出重开；含r2 V-06和指南§3真实视觉/窄窗 | 01…06 |
| T-06 [x] | work / T-05 | README、`docs/reviews/plan093/`证据、最终SD和strategy摘要；README含r2 props/events、可运行消费例和视觉指南 | 实际依赖/工具/布局版本、Q-01受影响项闭环可读回 | 06 |
| T-07 [x] | review / T-06 | 同树独立review，暂停实现写入 | reviewed commit逐AC/SD结论；失败回work | 07 |
| T-08 [x] | merge / T-07 pass | 新Spec、合并/归档/strategy交付及实际清理 | 最终版本/文件/树状态核对，不写派生索引 | 08 |

## 9. 复审记录

2026-11-14：stage: new；PLAN-093 r1；outcome: pass（规划可交接）；next: work，从T-01开始，T-04等待084/085的041消费改动。新增T-01…08、AC-01…08、SD-01/02，0/8；本轮无实施或产品测试。

2026-11-14修订交接：stage: new；PLAN-093 r2；outcome: pass（合同可进入T-01，非实施后独立复审通过）；next: work。依据[本轮复核记录](../../reviews/component-plans-087-093-2026-11-14/README.md)处理F-01/F-08/F-09/F-10，补§5接口/数据/状态、§6 V-06及视觉交接，AC-06同步加强；T-01/02/03/05/06执行仍按原8任务计数，当前0/8。本修订新增SD-03并保留SD-01/02。本轮只读源码并修订计划/设计/图片资产，未运行产品门。

2026-12-01：用户以目标“完成计划093”授权执行、独立复审、合同内修复和合并归档。T-01 启动于 `D:/autostack/.wt/ui-093/auto-ui`、`codex/ui-093-dock-layout`，基线 `895fa2b40f69c5d44ffa6dec32e35bd240095523`。同组只读依赖为 AutoLang `ce60ffa542`、AutoDown `456c86ac`、AutoWeb `5d974063`。084/085 交付提交 `7ea71f0c`、`7827316c` 均为基线祖先，120 已归档。当前 041 app SHA-256 为 `183f9e058eb227be8a2ba775828c951d22edf5f915a84f845f644d26d9f96d62`。保留主检出的既有设计与计划文档改动。当前 T-01 探针进行中，0/8。

2026-12-01：用户明确授权在独立 AutoLang 工作树修复并验证 Linux 构建。范围限定为使 PLAN-093 的 Linux 原生验收可运行。应用组件接口、AC-06 的三条轨道及 041 集成合同保持 r2。AutoLang 工作树为 D:/autostack/.wt/ui-093/auto-lang，分支 codex/ui-093-linux-build。ce60ffa542 的 26 项错误来自 ace-av-core，AutoUI 工具经 AutoWeb 普通依赖引入。修复后 ace-av-core 库及 mn-linux-av-runner 的 cargo check 通过，完整 Linux UI 工具正在验证。

2026-12-01 工作检查点，T-01 完成，1/8，状态 executing。AutoUI 提交 eb380d64，含先行 2d1fe396、a6be2cbd。AutoLang Linux 前置定在 4c43a8cf90（含 e1297ebfd3），AutoDown 456c86ac，AutoWeb 5d974063。Windows 普通和 tracked 动态命名插槽、旧字面量/默认槽回归、浏览器调用方状态、原生端点消费，以及 180/320 与 160/161/267 的实际 bounds 已验证。Ubuntu 22.04 WSL2/Xvfb 上默认 UI 工具构建通过。独立 Linux 实窗探针两次通过（1.539944 秒、0.583288 秒），验证换位、读回、退出和端口重绑。命令、耗时和身份见执行树 docs/reviews/plan093/decisions.md。T-02 的正式包和 T-04 的消费仍在执行，AC-01…06 尚待完整产品门。

2026-12-01 工作检查点，提交 6a72095e 包含正式包、工作台、041 消费及产品门初版。Windows 原生和 Vue 双实例已分别查证同名面板隔离、隐藏恢复后本地计数保留、循环布局和缺失插槽拒绝。Chrome 实际拖动后笔记输入横坐标 211→834，保留值和焦点，Escape 取消无 Storage 写入。Windows 和 Linux 原生工作台已查证真实窗口恢复控制台和正常退出，Windows 重开和无效版本回退已通过。Linux 041 诊断运行实际输入 `draft`，移靠后输入 `x`，原撤销按钮读回 `draft`，隐藏/恢复控制台并正常关闭。该次诊断全程 17.004265 秒，复现门仍需符合每项执行及清理预算。AutoLang 最新工作树 `7115bf884d` 已同步 `master`，3 个 Linux 前置文件的范围不变，`cargo check --locked -p ace-av-core` 含 runner 通过。T-02 至 T-06 的最终时限、原生手势和视觉证据仍在核对。

2026-12-01 工作检查点，T-02、T-03 完成，3/8。实现检查点 `98bc9f7e`。Linux X11 实际拖标签、取消及出窗口清理用例通过（3.614 秒）。实际分隔线横坐标由 202 移至 238，恢复后的比例为 1888/5916/2196（4.185 秒）。Vue 实际 7px 分隔线和 36px 改宽一致，拖动和键盘选择菜单产生相同节点表，浏览器中的笔记内容和焦点保留。Vue 双实例、禁用隔离、全部隐藏及恢复用例 2.032 秒。Windows 旧分隔控件 ID 失效，新控件写入正确比例。定位并修复原生带观测渲染器未共享端点采样和 Escape 处理的问题。当前继续 T-04 编辑器正式复测及 T-05/T-06。

2026-12-01，stage: work，PLAN-093 r2，outcome: pass，6/8，next: final review。执行树 `D:/autostack/.wt/ui-093/auto-ui`，分支 `codex/ui-093-dock-layout`，base `895fa2b40f69c5d44ffa6dec32e35bd240095523`，code `0d0179aff7724ae602d493c4da10b548fb74d1e1`。受检依赖 AutoLang `7115bf884d7e013d2a14d8f3688af82db50bd56b`，AutoDown `456c86ac`，AutoWeb `5d974063`。AutoLang 主检出后续 `3bbf5dbc2c` 仅变更 1097 相关文档，未涉及受检源码。

- AC-01/02：正式包 Rust/Vue 生成通过，实际移根并由 Win/Linux 原生和 Vue 消费。Windows 实际拒绝坏版本、未知面板、非法比例和重复 ID，恢复/当前分隔点击 6.440 秒。Vue/原生同名实例查证循环和缺失 slot 保有效内容。
- AC-03/04：Linux 实际拖动与取消 4.004 秒，三条分隔位置 167/825/1072。实际 resize 4.185 秒，分隔移动 36px。Vue 拖动和键盘菜单等价且输入焦点不丢，1.591 秒。Windows 和 Vue 双实例 7.741/2.032 秒，原生旧分隔控件拒绝且新控件接受。原生窗口退出后进程与端口均清理。
- AC-05：Linux 真键盘输入 `draft`、移靠、继续编辑、撤销并留 dirty、原 Alt+F4 确认后退出 9.731 秒。独立重开、原菜单关闭控制台、组件恢复、文档未随布局落 Storage 为 7.333 秒。动作锚和原业务归属留在 041。旧 Windows 导向的 `desktop_mcp.py` Linux 补充探测见证据，基线与候选都出现连接中止及 `taskkill` 不适配。
- AC-06：Windows 暗色 200% DPI、Linux 浅色编辑器、Vue 浅色 420×560 的真实截图已检查。Vue 画面查证禁用、错误、全部隐藏/恢复、分隔 hover 和第三组按钮焦点。实际工作台 Win 重开 5.764 秒，Linux 工作台正常退出 7.142 秒。逐条命令、时限及回执哈希见执行树 `docs/reviews/plan093/evidence.md`（SHA-256 `fbb7bfdc375580f3e352113e745b549000d5a19f1b6ac28cfffD820ab5f28992`）。规范增量 `docs/reviews/plan093/spec-delta.md`（SHA-256 `5f86b362268110324df76ceb6a47fdeB53ed9c2b15bacbd7d458ff6366c2a689`）。无已知工作阶段阻塞。T-07 与 T-08 仍由复审与合并接续。

2026-12-01，stage: review，review_scope: final，reviewer: /root/review_plan_093，PLAN-093 r2，outcome: needs_fix。受检分支 codex/ui-093-dock-layout、执行树 D:/autostack/.wt/ui-093/auto-ui（干净），code 0d0179aff7724ae602d493c4da10b548fb74d1e1，base 895fa2b40f69c5d44ffa6dec32e35bd240095523，AutoLang 7115bf884d7e013d2a14d8f3688af82db50bd56b、AutoDown 456c86ac、AutoWeb 5d974063。冻结 SD SHA-256 5f86b362268110324df76ceb6a47fdeb53ed9c2b15bacbd7d458ff6366c2a689。AC-01 和 SD-03 通过，AC-02/03 失败，AC-04/05/06 部分通过。AC-07/08 待修复、独立复审及合并。

- F-093-01（V-02/06）：实窗零位移点击保存了 1603/6201/2196。602×560 左边界被夹取时 x=160/407 不动但保存 2667/4000/3333，重放放大 x=338/851 而原 x=203/995。反例 1.838895 秒，正向实际 +36px 1.618879 秒。保留零位移及完全夹取前的权重，并复测两入口。
- F-093-02（V-04）：041 的移靠、续编与撤销耗时 9.730962 秒。独立重开耗时 7.333116 秒，但其隐藏恢复时未有脏文档。17.004265 秒诊断须由同一真实脏文档的限时用例补证，断言内容、光标、dirty、撤销及重开。
- F-093-03（V-02/03/05/06）：T-01 宽度探针验证了渲染投影。补证正式包二轨/三轨最小尺寸分配、resize 真实 bounds、序列化重开等值，以及活动手势遇 revision 后取消和新手势正例。
- F-093-04（AC-06）：准备检查须核对实际消费的副本和 Vue dist，按应用区分输入，计时须包括检查与创建用例目录。保存首个 Vue restore 17.550723 秒（旧工具 60d4…），与 1.878096 秒（1aae…）对照。独立复跑 Vue 双实例 1.961651 秒，命令墙钟 2.548458 秒。另观察 320px 宽时四个恢复按钮令页面达到 423px，修复后核对末按钮可达性。

stage: goal | plan_id: PLAN-093 | plan_revision: r2 | round: 3 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-093/auto-ui | commit: 0d0179aff7724ae602d493c4da10b548fb74d1e1 | next: work
2026-12-01，stage: work，PLAN-093 r2，outcome: pass，第一轮有界修复，6/8。执行树 D:/autostack/.wt/ui-093/auto-ui、分支 codex/ui-093-dock-layout，base 895fa2b40f69c5d44ffa6dec32e35bd240095523，冻结 code e2442fb62660efadc82b11179d1e6f8d7ac6c930。依赖 AutoLang 7115bf884d7e013d2a14d8f3688af82db50bd56b、AutoDown 456c86ac、AutoWeb 5d974063。冻结候选 SD SHA-256 d1b78e933c2fa453d0af18fd41912bbb74b8b573d752fe35ee4b6869342ab58b，证据 SHA-256 e6d5afbc663051342ae2d73856a0c1a694e040f706a1ef376f41e5b33d3a21ec。r2 合同和任务数保持一致。

- F-093-01/03：零位移和三轨完全夹取均维持原权重，无布局请求与 Storage 写入。真实 x=203/995→160/407→203/995。App 接受复位推进 revision，进行中的指针释放无写入，新手势 +36px 后重开为 x=239/995。二轨经隐藏属性、恢复控制台、夹取、保存和重开，x=413，笔记内框宽 238。Vue resize 3.382021 秒，320px 恢复菜单可滚至最后按钮并按 Enter（1.763535 秒）。
- F-093-02：041 原状态栏按钮接 App 统一动作。Linux 800×520 Xvfb、Mesa 软件线程 4，实际输入、移靠、同一 dirty 文档隐藏恢复、续编、撤销、正常退出和端口重绑，全程 8.942333 秒（命令墙钟 9.443480 秒）。原操作重开及视图菜单 6.546266 秒（命令墙钟 6.801556 秒）。实际读回 draft、第 6 列和 dirty。首次超时及图形后端诊断保留于 evidence，旧 17.004265 秒记录仍可追溯。
- F-093-04：分应用验证真实移根副本和 Vue dist，记录 runner、工具、输入及阶段耗时。故意改写两种输入结果为进程退出码 1、拒绝启动，恢复原字节后正例通过。旧 Vue restore 17.550723 秒及最终 1.575289 秒均记录。Win 原生 7 项、Linux 原生 5 项、Vue 5 项及 Rust/Vue 生成 1/1，均按准备与产品用例分段。旧编译器 slot 12/12、hidden 1/1、实际 renderer 1/1 的代码不变，复用其冻结结果。无工作阶段必需门缺口，继续独立复审。AutoLang ace-av 固定组属于后续合并前的依赖门。

stage: goal | plan_id: PLAN-093 | plan_revision: r2 | round: 4 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-093/auto-ui | commit: e2442fb62660efadc82b11179d1e6f8d7ac6c930 | next: review
2026-12-01，stage: review，review_scope: final，reviewer: /root/review_plan_093，PLAN-093 r2，outcome: needs_fix。执行树 D:/autostack/.wt/ui-093/auto-ui 干净，分支 codex/ui-093-dock-layout，reviewed code e2442fb62660efadc82b11179d1e6f8d7ac6c930，base 895fa2b40f69c5d44ffa6dec32e35bd240095523，AutoLang 7115bf884d7e013d2a14d8f3688af82db50bd56b、AutoDown 456c86ac、AutoWeb 5d974063，SD SHA-256 d1b78e933c2fa453d0af18fd41912bbb74b8b573d752fe35ee4b6869342ab58b。AC-01/02/03/04/06、SD-01/03 通过。F-093-01…04 关闭。独立实跑 Vue resize 2.405473 秒、窄窗 1.751480 秒、三轨部分夹取 1.245949 秒，部分夹取宽度 160/610/216 和 160/266/200。

- F-093-05（AC-05 / V-04 / SD-02）：041 实窗的工作区 Storage 为 version 2 时，显示 unsupported_layout_version 以及默认编辑器。原 Ctrl+J 与「视图 → 切换 Console」不生效且保存值原样，组件「恢复 控制台」可用并写合法布局。反例执行清理 5.065263 秒，含 WSL 启动的命令墙钟 8.019468 秒。证据为 review-independent/bad-041-uw22je7j/review-receipt.json。
- 诊断检查点：DockLayout 已选择有效默认视图。041 ActConsole 的两个 dock_apply 仍以无效原始保存值为操作基底。修复只把该动作的计算输入切到同一有效默认布局。保持启动显示错误及无需操作时保留旧保存值。新增实际坏版本输入→确认错误/旧值→原动作恢复的区分性测试。合法布局继续重放同一 dirty 文档和重开。T-04…06 回到工作阶段。

stage: goal | plan_id: PLAN-093 | plan_revision: r2 | round: 5 | from: review | to: work | status: executing | outcome: needs_fix | worktree: D:/autostack/.wt/ui-093/auto-ui | commit: e2442fb62660efadc82b11179d1e6f8d7ac6c930 | next: work
2026-12-01，stage: work，PLAN-093 r2，outcome: pass，第二轮有界修复，6/8。执行树 D:/autostack/.wt/ui-093/auto-ui 干净，分支 codex/ui-093-dock-layout，base 895fa2b40f69c5d44ffa6dec32e35bd240095523，冻结 code 81bd402a250865f62b92eb342aa9c5387fb50fe3。AutoLang 7115bf884d7e013d2a14d8f3688af82db50bd56b、AutoDown 456c86ac、AutoWeb 5d974063。候选 SD SHA-256 51e0676b326b52fa73f5e2f06f0137e114625f8a77d137e8cd9f55aab00e33de，证据 SHA-256 5fa8f81410d88c420adbe35148bdd31dcf9dffd97a92311bfd61d4b270360379。

F-093-05 诊断和区分性用例均已落实。实际 041 启动验证 version 2 保留原保存值，错误提示与默认编辑器同屏。原 Ctrl+J 成功打开控制台、移除错误、保存有效版本 1。正式用例 5.474604 秒，回执 repair-linux-f05-scoped/invalid-final.stdout SHA-256 f1656cfa661a689b4414e7bb91e73dfc11893877536931018aa7b902e2b51469。合法布局的原编辑场景 9.809936 秒，原菜单重开 9.918010 秒。各自从入口含校验与退出清理。已有 Xvfb 命令整体墙钟 10.222055 / 10.352733 秒。初次合法重放超限的 11.046200 / 10.117528 秒已保留。最终在 X11 中提前设置 800×520 窗口，Mesa 软件线程 2，原动作和断言完整。Windows、Vue 和 Linux 工作台的输入及行为未改，复用第一轮修复验证。请独立复核 AC-05、SD-02 和冻结身份。AutoLang ace-av 合并门待执行。

stage: goal | plan_id: PLAN-093 | plan_revision: r2 | round: 6 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-093/auto-ui | commit: 81bd402a250865f62b92eb342aa9c5387fb50fe3 | next: review
2026-12-01，stage: review，review_scope: final，reviewer: /root/review_plan_093，PLAN-093 r2，outcome: pass。执行树 D:/autostack/.wt/ui-093/auto-ui，分支 codex/ui-093-dock-layout，reviewed code 81bd402a250865f62b92eb342aa9c5387fb50fe3，base 895fa2b40f69c5d44ffa6dec32e35bd240095523，AutoLang 7115bf884d7e013d2a14d8f3688af82db50bd56b、AutoDown 456c86ac、AutoWeb 5d974063。复审固定候选 SD SHA-256 51e0676b326b52fa73f5e2f06f0137e114625f8a77d137e8cd9f55aab00e33de 和证据 SHA-256 5fa8f81410d88c420adbe35148bdd31dcf9dffd97a92311bfd61d4b270360379。AC-01…06、SD-01…03 均通过，AC-07 关闭。F-093-05 补充独立 Linux 041 实窗重放 7.569768 秒，含源/工具校验 0.814700 秒。坏保存值在原菜单触发前保留，原「视图」菜单打开并修正存盘，随后 Ctrl+J 正常切回，端口 58251 正常退出并重绑。原始回执 review-independent/fixed-041-9qeh608v/review-receipt.json。复用了有绑定的独立 Vue 几何、Windows 原生、Linux 原生、041 合法布局读回。pending_closeout_gates: AutoLang ace-av 固定组、线性合并、canonical 源读回、归档和清理。next: merge。

stage: goal | plan_id: PLAN-093 | plan_revision: r2 | round: 7 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-093/auto-ui | commit: 81bd402a250865f62b92eb342aa9c5387fb50fe3 | next: merge
### 合并检查点 PLAN-093:r2

2026-12-01，stage: merge，checkpoint: prepared。独立复审基线 81bd402a250865f62b92eb342aa9c5387fb50fe3。AutoUI 以 fc5aace0889b1ec909e94e9a106f5d584c2b9253 重基线，八项 range-diff 均相等，映射 2d1fe396→11c37aba、a6be2cbd→f9f189e7、eb380d64→136caee9、6a72095e→25f86711、98bc9f7e→e8155ace、0d0179af→ddecd8eb、e2442fb6→431d1349、81bd402a→742558f2。受检实现及输入未变。主分支前移只改 PLAN-135 的测试文件和归档记录。开发树准备提交 ddbfe910c8040ce568331181f805a2ff837813be，规范 docs/specs/ui/dock-layout.md 的 Git 内容 SHA-256 25af34a76133a69b0b70da7e7724e9e2a969301fe196626acfc0f2b9b41a05f8。与冻结 SD 比较首标题后的 3983 字节完全一致。工作阶段的三份过程摘要归并入本 Plan。

AutoLang 复审基线 7115bf884d7e013d2a14d8f3688af82db50bd56b，重基线主分支 2d9ff9962f48e219bc0aba696825ca76d3d360b0。两个补丁 range-diff 均相等，e1297ebfd3→6a23a51d9c、4c43a8cf90→a7cb605785，候选 a7cb605785ffa456980c781300e61defe1d1f0f2。相对复审基线仅接收主分支文档变动。merge-owned gate: cargo t ace-av，Windows dev/test 准备并执行，pending。AutoLang Linux 库及 runner 的显式 check 和本计划 Linux 原生产品已经通过。

### 最终验证摘要

T-01 用两种不同具名内容、普通/tracked VM 构建和 Vue 证明动态 outlet 在接收方选名、在调用方求值。复用字面量、默认和缺失名称对照。Vue 探针查证父结构换位会重挂内容，选择按 panelId 稳定同级挂载并仅改几何。初次候选 VM 的 180/320 和 160/161/267 探针验证投影，最终正式包的分配器由下表的两轨、三轨夹取和读回测试覆盖。普通与带快照渲染共用指针端点和 Escape。省略中间移动事件的实际渲染测试通过，旧 action 拒绝并以新 action 正向对照。

| 模块或具体入口 | 观察及数量 | 运行与清理秒数 |
| --- | --- | ---: |
| auto-ui-compiler 插槽定向及 hidden utility | 12/12 加 1/1，动态与字面量、默认和缺失对照 | 0.120 / 0.000 |
| desktop_behavior workspace_mouse_area_delivers_drag_across_nested_regions | 1/1，实际渲染端点、跨区域和 Escape | 0.06 |
| cargo test --locked -p auto-ui-tools --test dock_layout_component | 1/1，Rust/Vue 正式包生成 | 0.810 |
| Windows native restore / reopen / isolation | 3/3，受控恢复、旧 action 拒绝和新 action 接受、正常重开、同 ID 实例独立保留局部状态 | 5.695298 / 4.922667 / 6.512202 |
| Windows native bad-version / unknown-panel / bad-weights / duplicate-id | 4/4，分别拒绝并保留有效视图，受控重置 | 4.935079 / 4.996324 / 4.955342 / 4.933743 |
| Linux native restore / drag / resize | 3/3，关闭重绑，真实 Escape 无写入，拖动前 202/994 后 167/825/1072，resize 202→238 | 3.548911 / 3.306787 / 3.168139 |
| Linux native editor-invalid-layout / editor / editor-reopen | 3/3，旧保存值保留直到原动作成功，真实脏文档和原 actions，独立重开 | 5.474604 / 9.809936 / 9.918010 |
| Vue restore / drag / isolation | 3/3，保存重载、拖动与菜单等价、输入焦点、关闭及恢复、双实例错误和空壳 | 1.575289 / 1.762459 / 2.271887 |
| Vue resize / narrow-recovery | 2/2，零动作无写入，三轨 203/995→160/407→203/995，revision 取消旧手势，新手势+36px、两轨夹到 x=413，重开保持几何。320px 视口末按钮可滚到并按 Enter | 3.382021 / 1.763535 |
| Windows 准备拒绝对照 | 2/2，实际移根源码与 Vue dist 各改写一次，启动前报错。还原原字节后正例通过 | 0.112157 / 0.419148 |
| 第三轮独立 Linux 041 验收重放 | 1/1，坏存盘下原菜单和 Ctrl+J 均可用，进程退出，MCP 拒绝并重绑 | 7.569768 |

准备另计。Vite 工作台与同名实例 dev 构建为 50.627496 / 18.158563 秒，Windows 原生纯移根为 0.234923 / 0.247644 秒，Linux 041 移根为 2.612868 秒，Windows 生成 cargo 整条命令为 2.510567 秒。正式 041 组合与重开包含身份校验、启动、清理，既有外层 Xvfb 命令墙钟分别 10.222055 / 10.352733 秒。最初 Vue restore 超时 17.550723 秒，1.878096 秒在更新工具后通过，本轮 1.575289 秒。041 真实同会话首诊断 17.004265 秒，修复过程中保留 11.975770、16.402509、15.800337、10.096583、12.577331、10.767663、11.046200、10.117528 秒的超限记录及 Xvfb GL surface 诊断。最终仍保留实际编辑、焦点、撤销和退出断言。缩窄 800×520 实际测试窗口，使用默认图形驱动和 Mesa 软件线程 2。Windows 200% DPI 暗色、Linux 浅色、Vue 420×560 和 320×560 实画面已检查。旧 desktop_mcp.py 对候选及基线的 Linux 补充运行均出现连接中止，且清理依赖 Windows taskkill。实际 X11 专项验证见上表。

默认 dev 工具 SHA-256。Windows CLI eddb2cce50fd8afe08cd26959c2fe52e090eb833b5c8b9a3f27538b28d947fcf，UI 工具 1aaefe59b8328c88982e1d106a05132879174e83b1bc74c82a0ab59f7cb1b234。Linux CLI b79b5ae595b704e5b89758a37de04eb1dcf33f898194f563a87a1eaf67a87c5e，UI 工具 154f6a0ae5563d5bc5498dc93981cf7eebbb1d6f604bd1f6552375a96abccc3a。041 控制台单独保留旧正确入口，工作区布局的存储键仍归应用，未发布运行产物。

| 暂存区原始记录 | SHA-256 |
| --- | --- |
| probe/workbench-win-view-final.png | c9da6f37dedd45cd3c3d23198b76c182e4bb06dd3ba65481202e446b50aeffab |
| repair-linux/editor/editor-after-move.png | ad42a553ee8ccc916153252046d4b6e581752e83476dad7bc2ad9cf4c546abc2 |
| repair-win/vue-resize-run.stdout | 2611431846da150c7ddcb3d92813980dc30c0bf085bc753f78814f5da67e40e4 |
| repair-win/vue-narrow-recovery-run.stdout | 21f0044a03f7579bd00b2679ff4c96a70be1980908d44a1d0ef014725ad9bbf1 |
| repair-linux-f05-scoped/editor/receipt.json | 0574815a5ccb7509a72cbb4b41dbc1b91dc1cd753cb6ad7a430d1c76656fe677 |
| repair-linux-f05-scoped/editor-reopen/receipt.json | 5cebab056d2032d5293ebb7940778360cb52b2f1b666655f9aeee4d8f74b9679 |
| repair-linux-f05-scoped/invalid-final.stdout | f1656cfa661a689b4414e7bb91e73dfc11893877536931018aa7b902e2b51469 |
| review-independent/fixed-041-9qeh608v/review-receipt.json | c6b41d44606e25350f51530d93223d16ddb1ea4bcf59a65724276fd884396297 |
| lang-final-check.log | 5d051a66751ffd097545814a5dc98ac98bcb82c6e943334616673ec057522c73 |
2026-12-01，stage: merge，checkpoint: dependency_gate_red。AutoLang a7cb605785ffa456980c781300e61defe1d1f0f2 按 cargo t ace-av 固定组选定 ace-av-core / ace-av 常规测试。显式 dev/test 准备命令 cargo t ace-av --prepare-only --debug-tools，命令墙钟 370.424387 秒。使用 prepared manifest SHA-256 a7991046a473f079d4c2705b309c69d4bb335a4a7dd49be637e6a7b4bc589185 执行 --run-prepared。Windows 实跑 2002 项，1979 通过、23 失败、33 跳过，nextest 测试 92.883 秒，命令墙钟 99.353588 秒，退出码 1。20 项为缺 C/Python provider 描述符，2 项为 platform call wall budget，1 项为 PLAN-107 AGE chart 混合记录形态负例。未合入任何仓。已定位现有、显式的 av-providers 准备入口，等待并行 PLAN-1170 编译结束后补齐准备与复核边界。首轮输出保留于暂存区 lang-final/ace-av-run。
2026-12-01，stage: merge，checkpoint: dependency_gate_verified。AutoLang a7cb605785ffa456980c781300e61defe1d1f0f2，原 ace-av 固定组等待占用期间保留了两次 45 秒及另一次 39.265 秒等待。按仓内 av-providers 入口显式准备 C 与 Python provider（dev，2.812618 秒，准备回执 SHA-256 c68ab23a56ea16705d0c987ca7c6925a377c544b9831fbf611a5c663bde60f21）。同一归档用 4 线程完整重跑，2002 执行，2000 通过，2 失败，33 跳过，nextest 211.024 秒、整命令 220.065549 秒，原始退出码 1。20 项 provider 缺项全部恢复。AGE p107 同断言已在主线 D-1097-19 登记，并用主检出既有原生测试产物得到相同断言。进程相关两项同产物串行重放 2/2，3.987 / 5.156 秒，执行 9.145 秒，整命令 11.091517 秒。D-1139-PARALLEL-SPAWN-WALL 已记录对应整组并行超时。整组包装报告 MSVC vctip.exe 在主运行结束后一度存活，命令负责清理，实际 remaining_active=0，子项证据校验通过。按 PLAN-1026 归档的具名基线红处理先例核对，无本计划新增失败。保留组退出码、基线红和环境重放证据，不把原始固定组结果写成全绿。完整复跑 results.json SHA-256 4f8e5747c7441a1eca3d939bba7bb77f2fdf10f0c877cb0bbf6d58fd44b5272b，串行重放日志 SHA-256 a38b0fe75cf5c576369a3e0cecffe22ede0baaf366d1633dea18c8a4a93c2b2d。

2026-12-01，stage: merge，checkpoint: landed。两棵权威工作树均经过 wt-guard.ps1 并为 clean。AutoLang master 以 --ff-only 到 a7cb605785ffa456980c781300e61defe1d1f0f2，AutoUI master 以 --ff-only 到 ddbfe910c8040ce568331181f805a2ff837813be，均读回 tip 确认。AutoLang 正式主线只新增 Linux platform I/O、Linux runner 和原 Windows DLL loader 平台门控三文件。当前代码原有无关工作区改动保留。

2026-12-01，stage: merge，checkpoint: canonical_verified。AutoUI 主分支 ddbfe910c8040ce568331181f805a2ff837813be 的 docs/specs/ui/dock-layout.md 实际文件及 Git 内容 SHA-256 25af34a76133a69b0b70da7e7724e9e2a969301fe196626acfc0f2b9b41a05f8，与冻结规范增量的正文完全一致。主分支 Vue resize 3.417726 秒，墙钟 3.594507 秒。原准备因三份 pac/package 文件行尾字节差异被正确拒绝，逐文件确认仅行尾并重新准备（31.112145 秒）。主分支 Linux 041 坏版本原操作恢复 7.621354 秒，墙钟 8.790230 秒，准备 9.535012 秒。回执 SHA-256 Vue c6e78fcd8c6e970d3b726ec892e2eeac651445c4e324e6408a28056a4a28d489，Linux f48dd42cb802c011423acd8e3a8bb2779d8618c4337735d936f4576dcaa2571f。归档与实际清理继续。
2026-12-01，stage: merge，checkpoint: archived。实际归档路径 docs/plans/archived/093-dock-layout-and-panels.md，completion_kind: delivered。验证归档位置、实际相对链接、路线路径、规范链接、任务 7/8 及待清理的 T-08。验证回执 archive checks passed, 7/8, 0.002176s。

2026-12-01，stage: merge，checkpoint: cleaned，outcome: pass。归档提交 664416d4e34894697931fb4389be71f7917250c8，历史状态校正 d18144c507382e34ded43dfb398d4dd97fe9cd14。当前归档为 delivered 8/8。Windows 各工作树经 fresh wt-guard.ps1 0/clean 后移除，含 AutoUI、AutoLang、AutoDown、AutoWeb。两条开发分支已删除，空组目录已移除。Windows 清理 44.513573 秒，WSL 自有工作目录及遗留日志验证缺失 3.595651 秒。暂存范围 D:/autostack/plan-artifacts/plan-093/ 已整范围删除，登记 116454 个文件、1320852694 字节、3219 个目录链接，耗时 42.262192 秒。保留登记为 deleted-at-merge，未设置保留项。既有未提交文档及其他计划文件保留。

发布产物检查。AutoLang 主检出 experimental/ace/target/release/av-worker.exe 的文件时间为 2026-11-22 20:52:01，早于交付。AutoUI 主检出目标发布程序以及工作台、041 的 Vue dist 入口均缺失。验收与合入证据使用显式 dev/test 工具。PLAN-093 为 AutoUI 计划，未触发 AutoLang 周期批量回归。

stage: goal | plan_id: PLAN-093 | plan_revision: r2 | round: 8 | from: merge | to: done | status: archived | outcome: pass | worktree: removed | commit: ddbfe910c8040ce568331181f805a2ff837813be | next: done
## 10. 待澄清事项

r2已固定layout数据、消息与窗口内范围；T-01验证实际动态slots/稳定内容身份/指针resize及runner，在T-02前形成决策。无阻碍立项的用户选择；OS浮动窗口/跨屏另留后续，不能因槽机制难实现交付静态三栏或丢文档状态来通过。
