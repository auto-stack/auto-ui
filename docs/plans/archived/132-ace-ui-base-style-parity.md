---
plan_id: PLAN-132
status: archived
feature_name: ACE AutoUI 首屏主题、字体与基础控件双端样式对齐
author: [Codex]
created_at: 2026-11-27
updated_at: 2026-12-01
plan_revision: 4
current_step: 1
total_steps: 8
supersedes_spec_components: [docs/specs/ui/theme-scope-and-publication.md, docs/specs/runtime/ace-package-widgets.md]
new_spec_components: [docs/specs/ui/ace-base-style-parity.md]
touched_goals: [GOAL-002]
---

# PLAN-132 ACE AutoUI 首屏主题、字体与基础控件双端样式对齐

## 0. 变更摘要

2026-11-27 用户要求在同一计划交付 Vue 启动主题和字体初始化、ACE Vue 与 AGE/AV Iced 基础控件默认样式对齐，以及同源 .at Demo 的修复前后对拍。先拍现状，再用同一页输出修复后的浅色、深色整图对比。r1，0/8。

2026-11-27 r2 纳入用户提供的 Iced Sheet 页面截图。增加正文及标题可读性、代码块边框、宿主根视口、Sheet 四边几何及模态遮罩的验收。现有 8 步保持，进度 0/8。截图的运行入口、主题模式和构建身份待 T-02 实测。

2026-11-27 r3 用户提供两张旧版 AutoUI 深色截图，分别指定为 Gallery Sheet 关闭态和打开态的视觉参考。新区分页面自身的内容留白与宿主额外留边，明确侧板和遮罩、代码卡、示例卡及属性表的可见验收。进度 0/8。

## 1. 目标

- Vue 产品入口在挂载前应用主题和字体，与 AGE/Iced 的启动语义一致。覆盖浅色、深色、系统模式、应用默认和显式选择。
- 两端应用同一份受版本管理的基础样式规则。覆盖被初始化影响的**全部基础控件及适用变体、尺寸和状态**。
- 独立应用根画布覆盖客户区，保留页面自带内边距。Sheet 按声明边贴齐宿主视口，模态遮罩覆盖可交互背景。浅深主题都要验证标题、正文和代码块的可见样式。
- 新建一份真实 AutoUI Demo，Vue 和 Iced 共用同一份 .at 源码。在样式改动前后分别采集两端浅色、深色整图，交付 8 张原图、4 张左右拼接整图及逐项比较结果。交互状态补局部截图。

范围为 Windows 上的 ACE Vue 和 AGE/AV Iced 产品入口。旧 VM、旧 Rust 生成器作为兼容对照。新版 A2R/Iced 的实际工程验收归 [AutoLang 1074](../../../auto-lang/docs/plans/1074-autoui-w3-a2r.md)。布局和颜色取现行规范与已交主题数据，不引入新主题或视觉改版。

## 2. 架构方案

AutoUI 主责。主题选择、主题变量和局部覆盖沿现有作用域合同。内置字体沿 Iced 已登记来源形成 Web 可离线装配的资产，身份绑定生成输入。基础控件规则复用现有 Style、语义 token 和按钮预设，补齐需要的共用默认值。Vue CSS／控件模板与 Iced 控件构造分别投影同一规则；显式 style/class、design 和交互状态仍按各自已承诺的覆盖关系生效。

与 [131 W1 缺收据补证](131-w1-av-missing-row-receipts.md) 协调。131 T-10 持有缺失控件投影、触发与开合，本计划持首屏外观、控件默认样式、宿主几何和对拍。T-01 和可运行的基线样本可先做。Gallery 某条交互用例需 131 的投影时，记录对应交付提交再验收，避免在两个分支重复改状态派发。

## 3. 技术栈

AutoUI Compiler 样式模块、auto-ui-tools Vue 脚手架、ACE 组件 SFC 与受检包 SFC、AGE 包及桌面桥、共享 Iced renderer。浏览器用 Playwright，桌面用真实 Iced 窗口和现有事件与截图入口。拟新增 examples/ui/ace-base-style-parity/（目录名由 T-01 核对注册和命名），其 src/front/app.at 是唯一页面源，脚手架与验证代码复用现有工具。

实施专用树 D:/autostack/.wt/ui-132/auto-ui，分支 plan-132-dev。语言仓当前只读，以实际产品依赖钉版本。计划材料放 D:/autostack/plan-artifacts/plan-132/，按在途材料和归档规则管理。

## 4. 需求分析与背景调查

本轮授权新建计划。规划基面 AutoUI 882df947a05a70d094d210f904f86f8ba709bd27、AutoLang 77b886671467ef42b5ff990b68ddbe7a893b303c。T-01 以实际启动仓版本复核源与生成物身份。2026-11-30 开工核实（与计划前提的差异，均已按实况调整实施路径）：

- 计划引用的 `131-w1-av-missing-row-receipts.md` 在任何仓库 `docs/plans/` 下都不存在（auto-ui master 已含 `tests/plan131_013_todo_component_lane.rs`）；本计划不依赖 131 的在途面，共享控件缺失一律在本仓具名登记。
- `crates/auto-ui-compiler/tests/style_parity.rs` 不存在，只有 `crates/auto-ui-runtime/tests/style_parity.rs`。
- 没有任何代码读取 Sheet 的 `side`；仅 `widgets/composite.rs:101` 读 `direction`/`placement`，AV 包面 `package_view.rs` 无 `sheet` 分支。
- 宿主 padding 规则实为：单包且根拥有全高视口 → 0，其余（含 Gallery 这类无 `h-full` 根）→ 24；宿主根视图本身不带背景。
- 两个 `ace_node_desktop` 渲染器都不调用共用按钮预设表；ACE Vue 受检渲染器只有 `outline` 一个变体有预设，无 size。
- 真 Vue ACE 路径的接纳条件：工具以 `--features ace-vue` 构建且 `AUTO_UI_ACE_VUE=1`，入口须带路由/链接前端/包导入；Gallery 属此类。
- 本机显示缩放为 **200%**（`AppliedDPI=192`），`AUTO_VM_WINDOW` 按物理像素解释；对拍统一取 1600×1100 逻辑视口 = 3200×2200 物理。
- ACE 桌面窗口没有截图通道；对拍用 Win32 `PrintWindow(PW_CLIENTONLY|PW_RENDERFULLCONTENT)` 抓真实窗口客户区（草稿 `plan-artifacts/plan-132/tools/capture_window.py`）。示例在"脚本结算 + ≥min-frames + 750ms"后自动退出，对拍时以 `--min-frames 1000000000` 让它活到 hold 截止。
- `auto-ui-runtime` 在 master `3e357cd3` **默认特性下编不过**：`ase_gallery.rs:223/335/344` 与 `iced/renderer/devtools.rs:5452` 引用 `ace-bridge` 门控模块而自身未加门（既有缺陷，非本计划引入）。本计划测试统一带 `--features ace-bridge`。
- Gallery 在 Iced 产品入口当前**无法到达有效投影**：`--project widgets-gallery/src/front/app.at` 首页路由报 `source.module-missing: module official::filetree: unknown module components.tree_util`（`filetree.at:17` 的 `use components.tree_util:`）。这是模块解析问题，不在本计划样式范围；AC-08/09 的原 Gallery 复验以其为前置，同源 Demo 的 `/sheet` 页（视图体与 Gallery `sheet.at` 逐字节一致）先承担对拍。
- Demo 源的组件面写法约束（实测）：`标签 "文字" (id: …) {}` 形态除 `text` 外不支持，须写 `(text: "…", id: "…")`；`checked`/`disabled` 在组件面要求真布尔；带 `hover:` 的 `class:` 属性不支持。

用户未指定额外平台或预算。

2026-11-30 授权：用户以 `/goal 完成计划132` 一次性授权整条链（work、review、合同内修复、merge），由 /auto-plan-goal 驱动。实施树 `D:/autostack/.wt/ui-132/auto-ui`，分支 `plan-132-dev`，基线 `3e357cd382005cc1dfeb78a96ba8ad1eea441ca4`（auto-ui master）。开工时主检出仅有文档类改动（本计划、`docs/plans/README.md`、`.next-id`、`docs/design/**`），无代码 WIP。

| 已核来源 | 可复用事实及待补项 |
|---|---|
| [Design 22](../../../auto-lang/docs/design/autoui/base-styles-and-visual-parity.md#5-multi-backend-implementation-architecture)、[主题作用域](../../specs/ui/theme-scope-and-publication.md)、[生成输入](../../specs/build/official-theme-delivery-and-inputs.md) | CSS reset、主题作用域及原子发布已有合同。裸按钮按后续 PLAN-080 裁定使用透明无边框基线。 |
| [Vue 脚手架](../../../crates/auto-ui-tools/src/vue.rs) 的 generate_index_html、generate_index_css_with_tree | 现有首屏主题脚本、Tailwind Preflight 和标题样式可复用。system 模式的显式强调色当前在生成期按非 light 计算。Web 缺随应用启用的同源 Inter 默认字体。 |
| [Iced 桌面入口](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs)、[Iced 字体资源](../../../crates/auto-ui-runtime/src/ui/iced/assets/INTER-OFL.txt) | run_node_desktop_window 设置主题，窗口载入 Inter Regular、Medium、SemiBold；Web 发行复用同源资源及许可。 |
| [Vue 受检渲染器](../../../crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js)、[Iced 包面](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop/package_view.rs)、[按钮变体表](../../../crates/auto-ui-compiler/src/style/variants.rs) | 已查到 h1 默认字号/字重、裸输入框装饰及 default/primary 按钮映射差异。旧 cva 互锁与 utility 覆盖测试未贯穿这两个产品入口。 |
| [受检控件规范](../../specs/runtime/ace-package-widgets.md)、[Widgets Gallery](../../../auto-os/widgets-gallery/src/front/app.at) | 控件、子部件和原始用法供只读枚举。Gallery 的逐页交互收据继续归各自计划。 |
| [Gallery Sheet 页](../../../auto-os/widgets-gallery/src/front/pages/sheet.at) | 用户截图与 `Sheet`、`Installation`、`Edit Profile` 等源码文字吻合。源码没有给页根 `col` 加 padding，Sheet 声明 `side: "right"`。画面可见标题对比度很低、侧板缩在右上角、代码块无可辨边框、窗口留白，以及遮罩在内容结束处截断。截图内含的安装命令是 Gallery 展示文本。 |
| [桌面宿主](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop.rs)、[包投影](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop/package_view.rs)、[普通控件投影](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop/widgets.rs) | 宿主除已声明全高的单包根外默认加 24 逻辑像素 padding。两条代码块投影分别用等宽文本及 `font-mono bg-muted p-2`，默认都未建立边框合同。标题显式前景与普通文本继承分别经过不同投影，需追踪到最终背景和颜色。 |
| [组件浮层投影](../../../crates/auto-ui-runtime/src/ui/ace_node_desktop/widgets/composite.rs)、[Iced 浮层布局](../../../crates/auto-ui-runtime/src/ui/iced/popover.rs) | 现有一条 Sheet 投影读 `direction`，以右侧回退，Gallery 则传 `side`。浮层用裁剪区与整窗的交集作为放置及遮罩范围。T-02 记录真实窗口实际投影、边界、颜色与运行版本，确认各症状的因果链。 |
| [旧 Vue Sheet 模板](../../../crates/auto-ui-tools/assets/shadcn-ui/sheet/SheetContent.vue)、[侧向变体](../../../crates/auto-ui-tools/assets/shadcn-ui/sheet/index.ts)、[旧 Iced 侧板样式](../../../crates/auto-ui-runtime/src/ui/aura_view_builder/tags_panels.rs) | 旧 Vue 使用视口级 `fixed inset-0` 遮罩，有内置关闭按钮，左右侧板全高。旧 Iced 同样显式给左右侧板 `h-full`。宽度合同以两端既有样式及主题为来源，T-01 核对并冻结各视口宽度下的统一预期。 |
| [Gallery 路由布局](../../../auto-os/widgets-gallery/src/front/app.at#L722)、[Vue 参考页](../../../auto-os/widgets-gallery/vue-ref/src/pages/sheet.vue#L85) | Gallery 自身给路由正文设置最大宽度、居中和响应式 padding。预览卡和代码区按各自样式显示，独立客户区的主题背景延伸至窗口边缘。 |

用户指定的深色参考原图已逐字节保存在 `D:/autostack/plan-artifacts/plan-132/visual-reference/`。材料登记归 AutoUI PLAN-132，在途，交付时折叠哈希与取证说明。

| 参考图 | 尺寸 | SHA-256 |
|---|---|---|
| `legacy-sheet-dark-closed.png`，关闭状态 | 2710 × 2068 | `9568335a9b502fab05c51e205296d18c907fddbc2b53c3a0b6374fa8a8cd8b8e` |
| `legacy-sheet-dark-open.png`，打开状态 | 2725 × 2194 | `2c46fe2b285f0adcb2358848d636a0f5bfceb974b51d7c6dbdb39f4b1a45801c` |

两张旧图的尺寸和裁切不同，用于核对视觉和布局关系。T-02 另冻结新版实际入口、主题、DPI、滚动位置及展开状态，作为修复前后的定量截图基线。

## 5. 详细设计

**启动外观。** 保留预加载的 CSS reset。在 standalone Vue 应用挂载、首个可见控件帧之前确定实际 light/dark、主题族、accent 和 color-scheme。system 分支按实际 OS 偏好取 mode 与 accent 同档，模式变化一并重算；显式选择仍按既有优先级。主题变量应用于对应 App/作用域，检验两实例隔离和失效回退。Web 随生成物交付与 Iced 同源的 Inter 字重和许可，明确注册、预加载、首屏使用、字重选择与中英文缺字回退。保留显式 serif/mono、应用字体覆写和已有 CJK 回退。

**根画布和浮层几何。** 独立产品入口的根画布默认填满窗口客户区，未声明的宿主外沿 padding 为零。短页面保有内容自然高度，长页面正常滚动，主题背景覆盖全客户区。验证显式页面 padding 与嵌入宿主各自的边界。模态遮罩按宿主客户区绘制并拦截范围内的背景交互，包括短页面内容下方、滚动后和窗口缩放后。嵌入或虚拟窗口的模态覆盖其自身客户区，普通 Popover 保持锚点定位。Sheet 按 `side` 贴边，左右全高、上下全宽，适用既有厚度和作者覆盖，长内容在侧板内滚动，Dialog 保持居中。覆盖四边，并验证可见面板、遮罩和命中范围。

**标题、正文和代码块。** 同一主题作用域把正确的前景色应用到页面、代码块和 Sheet/Dialog 面板内，包括无显式样式的正文。H1/H2/H3 与正文在实际背景上核对前景色和字号字重。代码块单列，核边框宽度、颜色、圆角、内边距与底色，兼顾多行和显式覆盖；行内代码另验其既有默认样式。

**全量清单。** T-01 从 CSS reset、原生和 Web 默认值、共用 preset 表、两端受检控件注册表及规范求并集，并为每一项记录受影响的样式属性、适用状态、同义标签、样本 ID 和对应 oracle。起始分组含：

- 页面根和正文，h1–h6、段落、label、链接、列表、行内代码和文本字重。
- 裸按钮、全部公开 variant/size 与适用状态，含显式 default、primary、outline 及 icon。
- input、textarea、checkbox、radio/radio-group、switch、select、slider 和影响的表单子部件。
- row、col、grid、panel/card、separator、badge、progress、table 及受初始化影响的弹层、菜单和其他基础部件。

清单以实际规则为准，以上列举不封顶。共享范围内单端掉控件、退回通用容器或缺状态必须具名记录并关闭；由 131 衔接的控件也留原验收行。旧配置中已有的显式样式和获准差异保留来源。判定关注 GUI 实际结果；Tailwind 类集合相同或代码生成成功只是辅助证据。

**同源 Demo 和对拍。** 一个稳定选项启动同一入口，按固定网格呈现，无需滚动查看基本样本。先用未加样式修复的两端构建拍基线，再用修复构建重拍。T-01/T-02 冻结 Demo SHA-256、控件/样本 ID、脚本版本、几何与 DPI、字体和数据输入、浏览器及渲染器身份。默认样本只允许外层布局定位，控件自身不加可掩盖默认值的视觉类；另设显式覆盖样本。弹层、键盘焦点、悬停及按下通过真实事件单独截图，静态模拟不计状态证据。基线中的缺标签或降级以原入口实测记录，基线端如果无法装载，T-02 先验证可用的同源组织和正式入口；在任何默认样式修复之前冻结可复跑的两端整图，禁用静态截图冒充。初定同一 Windows 机器、100% 缩放、1600×1100 逻辑视口；若容纳清单需要调整，在首次拍摄前冻结共同尺寸。

**输出。** 基线浅色、基线深色、修复后浅色、修复后深色，每组含 Vue/Iced 两张等尺寸原图和一张 Vue 左／Iced 右整图。另存样本定位、实际数值、裁剪对照、图片哈希与差异表。T-06 交付可查看的拼图和重跑入口，T-08 在计划收据中折叠命令、哈希和结果，再按现行材料保留规则收尾。

**Gallery 实例复验。** 保留同源 Demo 为整图对拍入口。另用原 `/sheet` 页面做具名回归，记录整 Gallery 路由或直接加载页面的实际命令与产物身份。修复前后在浅深两档采集关闭、打开两态，至少保留页面、面板、遮罩底缘和代码块的实窗证据。用带滚动内容的同源 Demo 验证窗口缩放、四边位置、Dialog 居中与遮罩拦截。Gallery 到达有效投影后补齐实测。整图与局部状态证据按各自用例记录。

- 关闭态以旧版默认页为参照。主题背景贯穿整个客户区，Gallery 正文保有定义的内容宽度和留白。标题清晰，安装代码块有圆角边框，`Open` 按钮位于示例卡预览区中央，属性表的表头和网格清楚可见。补拍 `Code` 展开和按钮焦点对照，核对图中语言标签、分隔线、Auto／Vue 标签、复制按钮外观及焦点环，采集实际状态与命中位置。
- 打开态以旧版右侧 Sheet 为参照。右侧板贴客户区上、右、下三边，默认宽度由已冻结的侧向样式决定。客户区其余部分完整压暗，打开前的内容布局、滚动位置保持。面板底色独立，内侧分隔边清楚，标题、次要描述和正文层次可辨。验证右上角关闭按钮可见、可操作，关闭后页面复原并核对焦点回到触发器。

### 规范增量

| delta_id | 动作 | 目标 | 变更 | 验收 |
|---|---|---|---|---|
| SD-01 | modify | docs/specs/ui/theme-scope-and-publication.md | 记录 ACE Vue 首屏 theme/mode/accent/font 的应用顺序、覆盖和隔离 | AC-02 |
| SD-02 | add | docs/specs/ui/ace-base-style-parity.md | 登记初始化影响清单、默认值与覆盖约定、截图和逐项验收 | AC-01、03–05、08–09 |
| SD-03 | modify | docs/specs/runtime/ace-package-widgets.md | 记录新版受检包共用默认样式、宿主视口和模态及 Sheet 的几何合同 | AC-03、05、08–09 |

## 6. 测试设计

以下门均待执行。Vue 走实际 ACE build/run 和浏览器；Iced 走受检桌面产品入口。拟新增定向用例及对拍 runner 由 T-02 和 T-06 实施。复用现有 crate 的 theme_scope_contract、theme_host_inputs、theme_scope_isolation、ace_node_desktop 和 style_parity 测试目标，改动 Vue 生成时加对应 auto-ui-tools 生成路径回归。已有 tests/style_parity.rs 覆盖样式词汇，PLAN-571 检查旧 cva 类串，均不代替这里的控件实测。

| Case | AC / owner | 输入、观察与区分性预期 |
|---|---|---|
| V-01 | AC-01 / T-01、T-02 | 注册表和默认规则反向核对 Demo，删行、重号、一端无样本均失败。真实入口渲染前后对照均绑定同一 Demo 源。 |
| V-02 | AC-02 / T-03 | 浅/深、system 浅/深与切换、显式 accent、用户覆盖与两实例。首个可见帧核 mode、accent、已加载字体字重与资产身份。错误 mode 的 accent、CSS 未继承或未加载字体要被检出。 |
| V-03 | AC-03 / T-04、T-06 | 逐项读 Vue computed style 与 Iced 实际控件布局及样式/区域证据。裸 h1、裸 input、primary/default/outline、禁用、选择态和显式覆盖构成区分性用例；前态差异或受控去掉一个预设可被检测。 |
| V-04 | AC-04 / T-02、T-06 | 同机同尺寸、相同控件状态和输入，前后各出浅/深，两端 8 张整图与 4 张对比拼图。校验截图尺寸、标识、主题和样本键；记录每一区域数据。 |
| V-05 | AC-05 / T-05、T-06 | 实际 hover/press/focus/open 事件到达后采集局部截图和状态；颜色、尺寸及边缘有数值判据。T-02 先冻结容差，建议整色区域各通道 ≤2、容器边界差 ≤1 逻辑 px；字形轮廓抗锯齿作单独诊断，字号/字重/字体身份仍逐项核对。现有 015 Notes 像素工具可复用算法，需从 Demo 样本边界定位。 |
| V-06 | AC-06 / T-07 | 独立重核清单闭环、生产入口、差异表、同源哈希和修订绑定。 |
| V-07 | AC-07 / T-08 | 核主分支规范与版本、归档状态和证据摘要。 |
| V-08 | AC-08 / T-02、T-04、T-06 | 浅深两档在同源 Demo 覆盖 H1/H2/H3、普通正文、面板正文、代码正文及代码块四边，在原 Sheet 复验其实际展示的样本。取最终前景、局部背景和对比度，检查默认启用文字对比度至少 4.5:1。量代码块和卡片边框、卡片内触发器居中、属性表网格与颜色。Gallery 关闭态同时记录默认、Code 展开和焦点画面，核对旧图中已有的界面元素及可见层次。错误的前景/背景配对或去掉边框时失败。 |
| V-09 | AC-09 / T-02、T-04、T-05、T-06 | 取客户区、根、面板、遮罩和背景命中边界。以短/可滚动页面、初始/缩放后窗口验证零宿主 inset、显式内边距和全客户区遮罩。Sheet 左/右/上/下量对应贴边与跨度，Dialog 量中心，点遮罩底部检查背景动作未派发。原 Gallery 右侧板同时实测主题遮罩值、右上关闭按钮、开闭前后正文边界和滚动位置、焦点回到触发器。故意以内容盒作遮罩边界、使用固定宿主 inset 或错边时失败。保留嵌入窗口和普通 Popover 兼容对照。 |

## 7. 验收标准

| ID | owner_stage | 通过条件 |
|---|---|---|
| AC-01 | work | 所有受初始化影响的基础组件、变体和适用状态有唯一清单行，绑定真实同源 Demo 和两端观察。 |
| AC-02 | work | Vue 启动主题与同源字体首帧生效。系统模式强调色、作用域、覆盖与失败回退在实际入口可验证。 |
| AC-03 | work | 逐控件默认值按同一规则生效，作者覆盖仍有效。两端视觉语义与尺寸按冻结标准对齐；基础皮肤或单端缺项未关闭时保持未通过。**r4（2026-12-01 用户裁定）：本计划以未通过现状归档；两端缺项与 Vue Sheet 页间距差异列为计划外，由后续计划承接。** |
| AC-04 | work | 修复前已取浅/深基线，修复后同页同环境各重拍，8 张整图和 4 张拼图齐全，来源可复跑。 |
| AC-05 | work | 适用交互态有局部截图及数值断言，已知差异反控和缺失样本守卫有效，受影响兼容路径复验。 |
| AC-06 | review | T-07 独立复核全部 work 验收项及规范增量，记录与代码和计划修订绑定的结论。 |
| AC-07 | merge | T-08 核落地身份、归档与证据摘要，按守卫清树。 |
| AC-08 | work | 浅深模式下 H1/H2/H3、页面及侧板正文可读，代码块默认边框可见且数值通过。原 Gallery 关闭态按旧版参考核对正文留白、代码区、预览卡和属性表，原 Gallery 与同源 Demo 均有修复前后证据。 |
| AC-09 | work | 独立窗口根画布全客户区、默认无宿主留边，保留显式内边距。模态遮罩全客户区且拦截背景，Sheet 四边贴合并满足跨轴尺寸，Dialog 居中。Gallery 打开态按旧版右侧参考核对全高侧板、遮罩、关闭按钮、开闭前后布局与焦点。验证滚动、缩放和嵌入边界。 |

## 8. 执行步骤

若当前环境提供原生 TODO 工具，开工前登记以下任务 ID。T-01 与 T-02 是首批入口，T-03 至 T-05 在基线冻结后实施。

- [x] T-01 冻结基础控件清单
  - work，AC-01。核两端规则与控件注册、真实入口、131 在途共享面，登记样本和适用状态。
  - 证据 2026-11-30（树 `D:/autostack/.wt/ui-132/auto-ui`，`plan-132-dev`）：共用规则源 `crates/auto-ui-compiler/src/style/base_defaults.rs`（提交 `a55d1fa6`），22 行标签默认值 + 按钮复用 `variants`；清单 `examples/ui/ace-base-style-parity/inventory.json`（提交 `e5dc5a2f`）54 个样本，绑定路由/标签/规则/两端渲染器。`cargo test -p auto-ui-compiler --lib style::base_defaults` 5/5（含"每行都能被 Iced 类解析器完整消费"，首跑抓到 `align-top` 被静默丢弃，已移除）；`cargo test -p auto-ui-runtime --features ace-bridge --test plan132_base_style_inventory` 4/4，受控突变（改一个样本 id）→ 2 失败，恢复后 4/4。
  - 具名单端缺分支（行上 `missing_branch`，T-04 关闭）：Vue 受检渲染器无 `card`/`progress`/`slider`/`h1`/`h3`–`h6` 分支；Iced `widgets.rs` 无 `col`/`h3`–`h6`/`p` 专用分支（退回通用文本/容器）。具名缺口 `gaps`（两端均无或未接共用表）：select、switch、radio、a、ul、table、dialog、sheet、popover、tabs、tooltip。
  - 规则取值：Design 22 §2–4 与旧 Vue 生成器现行实值。**具名偏离**：标题色取 `text-foreground` 而非 `text-primary`——Auto 主题浅色档 primary 对背景 4.23:1 < AC-08 的 4.5:1，且用户指定旧版参考图标题为正文色。
- [x] T-02 搭同源 Demo 并拍基线
  - work，AC-01/04/08/09。新建 Demo、冻结证据环境及容差；先交未修改样式的四张整图、两张拼图和差异表，同时复现 Gallery 的 Sheet 开关两态，登记投影与窗口身份，并对照两张旧版参考。
  - 已得（基线身份：auto-ui master `3e357cd3` 构建的 `target/debug/examples/ace_node_desktop_window.exe`，修改前）：Iced 同源 Demo 暗色整图 `plan-artifacts/plan-132/baseline/iced-demo-dark.png`，3200×2200 物理 = **1600×1100 逻辑**。现状：深色下根画布纯白（宿主根视图无背景）；h2 与 `text-xs` 标题近白压白底不可见，普通文字为深色（同一页两种前景解析并存）；按钮 variant 全部无效（都是裸文字）；代码块、slider、progress、badge、separator 不可见；四列网格排成两列。待拍：Iced 浅色、Vue 浅深、拼图与差异表。
  - 追加 2026-11-30：Iced 四张整图已拍（冻结的 master 版 `baseline/ace_node_desktop_window.master-3e357cd3.exe`，SHA-256 `89acdce0…188fc`）。`iced-root-light.master.png` = `iced-demo-dark.master-3e357cd3.png`（`9431624e…ff96d`），`iced-sheet-dark` = `iced-sheet-light`（`9b476c3f…192fe`）——**浅深两档逐字节相同**，当前入口下 `AUTO_UI_THEME` 不改变任何像素。Sheet 页现状：h1 与各 h2 不可见、代码块无边框无底色、预览卡内容靠左且无内边距、属性表塌成连排文字、Sheet 面板内联在卡片里而非浮层。
  - Vue 侧基线已生成未拍摄：`baseline/auto-ui-tool.ace-vue.baseline.exe`（`--features ace-vue`，SHA-256 `512ac060…a10e4`）+ `AUTO_UI_ACE_VUE=1` 经帧协议 `generate_ui` 生成 `plan-artifacts/plan-132/vue-baseline/gen/front/vue`。发现：AV `widget` 页在 Vue 走**模板生成器**（`ace_package_sfc/widgets.rs`），不是 `checked_widget_view.js`；产物 `<h1></h1>`/`<button></button>`/`<label></label>` 为空（`text:` 属性内容未渲染）、`id` 属性被丢弃、`text` 标签输出为非法 `<text>` 元素。列为 T-04 的单端缺项。
  - 第 2 轮追加：Vue 基线四张整图已拍（冻结工具 `512ac060…a10e4` 生成，`npm install` 149 包 / `vue-tsc` 通过 / `vite build` 2.12s；Edge 158 无头，1600×1100 逻辑 × DPR 2，`prefers-color-scheme` 模拟）：`baseline/vue-root-{dark,light}.master.png`、`baseline/vue-sheet-{dark,light}.master.png`（路由为 hash 模式，须走 `/#/sheet`）。现状：深色画布正常，但 h1/h2–h6/button/label 为空元素、`text` 成非法 `<text>`、输入框在深色下是浏览器原生白底、四列网格塌成堆叠。**基线八张原图已齐**（Iced 4 + Vue 4）；拼图、差异表、Sheet 打开态与原 Gallery Iced 复验仍欠。
  - 第 18 轮（提交 `fbd08362`）：**原 Gallery 的 Iced 侧已到达有效投影**（用户裁定"恢复该解析后实测"）。根因不在语言侧：绑定器把 `use components.tree_util: X` 解析为单元键 `components::tree_util`，但宿主 `ace_widget_packages::append_project_dependencies` 只收 pac `dep` 声明过的包，同仓兄弟模块从不入图——master 上 Gallery 连首页路由都报 `source.module-missing`（`baseline/probe-gallery-dark.png`，`47f5c71b…`）。修法：解析落在本前端目录树内（导入者之上最近的含 `app.at` 目录）的模块按 VM 同规则免 dep 门；stdlib、`back.api`、路径依赖仍按声明把关。回归锚 `two_segment_sibling_module_joins_the_package_units_without_a_dep_declaration`（0.16s；反控 `photo_gallery_loads_asset_browser_dependencies` 仍过——放开过宽时它抓到 `std::json` 缺版本而失败，据此收窄）。
    - 原 Gallery 关闭态实测（`plan-artifacts/plan-132/gallery/gallery-sheet-closed-{dark,light}.png`，3200×2200，`d3487cb2…`/`67099a36…`；工具 `plan-artifacts/plan-132/tools/gallery_metrics.py`）：`/sheet` 页 h1/h2/正文/代码/表格前景对页面底 **18.27:1（深）/ 20.05:1（浅）**；代码块边框 `#1e293b`/`#e2e8f0`，头部 `bash` + Copy；预览卡内 `Open` 触发器偏离卡片中心 **≤1 逻辑像素**；四角与底边均为页面底色（背景贯穿客户区）；属性表表头 muted 底 + 分隔线。与旧版关闭态参考一致。
    - **原 Gallery 打开态仍欠，原因是环境**：本会话桌面处于锁屏（点击位最顶层窗口为"Windows 默认锁屏界面"，常驻置顶），真实点击到不了 ACE 窗口，已停止发送输入；进程内脚本（`click`/`pageclick`/`clickmsg`）只驱动包面，够不到组件面 Sheet 触发器（两种都试过，面板不开）。`PrintWindow` 抓图不受锁屏影响。解锁后一条命令补拍：`tools/capture-sheet-open.ps1 -AppAt <gallery app.at> -Prefix gallery -OpenClick 944,491 -HoldMs 45000 -SettleMs 4000 -OutDir <…>/gallery/open-state`。
- [x] T-03 对齐 Vue 首帧主题与字体
  - work，AC-02，SD-01。接真实 Vue 脚手架和已有 Iced 字体源，验证 theme/accent/font 与作用域。
  - 已做（提交见 §9 第 3 轮）：index.html 引导脚本——system/未设置模式下显式强调色两档都发布（`__AUTO_UI_ACCENT_PRIMARY__`），系统解析脚本按实际明暗选 `--primary` 并在 OS 切换时重算；首帧写 `colorScheme`；显式 light/dark 钉各自档。`cargo test -p auto-ui-tools --features ace-vue --lib`（`plan132_first_frame_theme` 3/3 + `index_html_theme_bootstrap` + `gallery_scope_theme`）5/5；`auto-ui-compiler --lib theme_pref|system_passthrough|base_defaults` 6/6；`--test tool_process` 22 过 9 ignored。
  - 第 8 轮已做（提交 `be5dfc45`、`926ffdfe`）：Web 端同源 Inter——`INTER_FONT_ASSETS` 以 `include_bytes!` 引用 Iced 的同一份 `Inter-{Regular,Medium,SemiBold}.ttf` 与 `INTER-OFL.txt`，脚手架四个写入点把它们写到 `public/fonts/`；`index.css` 声明三个 `@font-face`，字体栈 Inter 优先并保留 `Segoe UI`/`Noto Sans`/`Microsoft YaHei`/`PingFang SC`/`Hiragino Sans GB` 回退。真实浏览器（Edge 158 无头）核对：`document.fonts` 报 `Inter:400/500/600:loaded`，h1 与 body 的计算字体栈以 Inter 开头。**规范增量 SD-01–03 已交**：新建 `docs/specs/ui/ace-base-style-parity.md`（SD-02），`theme-scope-and-publication.md` 增补首帧 theme/mode/accent/font（SD-01），`ace-package-widgets.md` 增补共用默认样式、宿主画布与贴边 Sheet（SD-03）；规范 §6 如实列出未关闭项。
  - 第 9 轮已做（提交 `166518fc` 及其后一条）：Vue 受检渲染器接入共用表——包 SFC 生成时内嵌 `aceBaseDefaults` 与 `aceButtonPresets`（variant × size），渲染器对未写 style/class 的元素查表，共用表优先于其残留默认值；单测 `plan132_checked_defaults_tests` 通过。**T-06 数值断言（调色板）已入工具**：`parity_report.py` 对每对图列出两端主导色及未配对色（各通道差 ≤ 2）。
  - 调色板断言实测（首页，`plan-artifacts/plan-132/compare/report.md`）。
  - 第 10 轮（提交 `64dec1f3`）：**查清并修正一处语义色不一致**——`destructive` 类在 Iced 被解析到状态用的 `error` 令牌（`#ef4444`），Vue 用的是 `destructive` 令牌（深色 `#7f1d1d`）。新增 `Color::Destructive` 变体映射到 `destructive` 令牌，`error` 保留给状态色；回归锚 `plan132_destructive_token_tests`（2 例）。重拍后首页深色未配对各 2 → 1，浅色 0/1。**更正第 9 轮的归因**：剩下的两个未配对色不是 secondary 按钮——Vue `#3b3b3b` 位于复选框行（浏览器原生复选框深色底色），Iced `#242946` 位于进度条轨道；属原生控件外观差异，非主题令牌。编译器主题层对 secondary 的断言值 `(51,65,85)` 与 Vue `(52,66,86)` 本就只差 1，第 9 轮"窗口运行时主题不是同一份"的推测不成立，予以撤销。测试：`auto-ui-compiler --lib style::theme|color|design_tokens` 31/31；`auto-ui-runtime --lib style_iced|plan593` 18/18；`--test style_parity` 过。
  - 调色板断言实测（首页，`plan-artifacts/plan-132/compare/report.md`）：修复后深色两端各 9 个主导色，各 2 个未配对；浅色 Vue 0、Iced 1 个。未配对项是真实的语义色不一致：`destructive` 按钮 Vue `#7f1d1d` vs Iced `#ef4444`（硬编码回退）；`secondary` Vue `rgb(52,66,86)` vs Iced `#242946`。编译器主题层对两者的令牌断言与 Vue 值一致（差 1），故问题在桌面窗口运行时安装的主题与 `index.css` 的内置主题不是同一份或缺令牌——**未修**，已记入规范 §6。
  - T-03 仍欠：显式 accent 与"系统模式切换时重算"的浏览器实测（V-02 目前只有代码级单测与浅/深系统模拟截图作证据）；Iced 窗口侧 accent 的实测。
  - 第 13 轮（提交 `34e748b8`、`36959590`）：**V-02 浏览器实测完成**（`tools/vue_theme_check.mjs`，真实 Edge 无头）：系统模式 + 显式 coral —— 浅色系统首帧 `--primary = 4 43% 59%`、切到深色后 `4 43% 69%`、切回 `59%`，深色系统冷启动首帧 `69%`；显式 dark 首帧 `239 84% 77%`/`colorScheme=dark`、显式 light `239 84% 67%`/`light`，`firstFrame` 快照与稳定态一致。**实测抓到并修复一个真缺陷**：强调色全局原先发布在系统解析脚本之后，首帧只能拿到默认 indigo（`34e748b8`，回归锚 `accent_globals_precede_the_system_resolver`）。
- [x] T-04 合并基础控件默认样式
  - 第 15 轮（提交 `5616d356`）：**进度条改自绘**——原生 `<progress>` 的填充色在 Chrome 里不受 `accent-color` 影响（恒为系统绿），Vue 模板通道改为"轨道 + 填充"两段 div（字面量在生成期算宽度、绑定值运行时算），与 Iced 同构；钉住旧标记的两条 `plan980_package_sfc` 测试随新契约更新。复测：**首页深色 Iced 端未配对色归零（2/0）**、浅色 1/0；Vue 端残余仅原生复选框外观（深 `#3b3b3b`/`#858585`、浅 `#efefef`）。复选框试过 `appearance-none` + `checked:bg-primary`，但 Iced 解析器会丢弃这些类（共用表的完整性门禁拦下），已回退并登记为已知残余。
  - 第 15 轮集成档：`nextest … --test legacy_build_semantics lifecycle resources_manifest tool_process osconfig_integration --features auto-ui-runtime/ace-bridge`——我这边 **28/28 过**（0.6s，15 skipped），master 同命令 28/28（2.6s），失败集合一致。
  - 第 14 轮（提交 `5f5f082d`）：**列轨道对齐**——差异源于 Demo 根列 `items-start`：Vue 的 grid 在 start 对齐的 flex 列里按内容收缩（轨道 ≈272 逻辑像素），Iced 的网格实现恒定 Fill（≈390）。Demo 根列去掉 `items-start` 后两端网格同宽，h2 行起点完全一致（物理 52/826/1602/2378）。**原生控件**：滑块与进度默认值补 `w-full accent-primary`，原生选中色/填充色改走主题主色；滑块的系统蓝已从未配对色消失。仍存：深色未配对 4/1——`#3b3b3b`/`#808080` 是浏览器原生复选框与 range 轨道的默认外观，`#008000` 绿色出现在滑块单元格（`<progress>`/range 的 accent-color 行为未按预期，原因未查明）。
  - 第 13 轮（`36959590`）：**"Iced 字号偏小"根治**——真窗探针显示 h1 的类是 `Text2Xl, FontSemiBold`：包面 `style()` 里 `h1`/`h2`/`preview-card`/`codeblock` 的旧手写默认值排在共用表兜底之前，从第 4 轮接表起一直被遮蔽。删掉重叠分支（对话框 chrome 保留）后 h1/h2/h3 与 Vue 同字号同字重（`plan-artifacts/plan-132/probe/head-compare.png`；回归锚 `plan132_package_view_defaults_tests` 2 例）。仍欠：两端四列轨道宽度不同（Vue ≈272、Iced ≈390 逻辑像素）；原生复选框/进度条外观。
  - work，AC-03/08/09，SD-02/03。共用默认规则，接 ACE Vue 两种模板入口和 AGE/Iced 投影；逐族验证覆盖，修复标题及正文前景、代码块边框和宿主根画布。
  - 已接（提交 `1dccd8ba`）：Vue 模板生成器（默认表、按钮预设、`text:` 内容、`id` 透传、`text`→`span`、row/col 保留结构类）；Iced 包面 `package_view`（默认表、按钮预设、无点击目标的按钮仍是按钮、`text` 作标签）；Iced 组件面 `widgets`（单一取类点接表、行列默认间距 16、代码块容器化、禁用只来自 `disabled`）；宿主根画布 `w-full h-full bg-background text-foreground`、零宿主留边。重拍：Vue 首页暗色已基本对齐（各 variant 按钮、输入框、卡片、圆角边框代码块、四列网格）；Iced 首页暗色画布与标题正确、按钮有外观。
  - 关键事实：**路由页面在 Iced 真窗走 `package_view`（包面），不是 `widgets.rs`**；此前只改 `widgets.rs` 对真窗无效。包面元素的标签在 `text` 属性里，`label` 为空。
  - Iced 侧仍欠（已实测可见）：按钮撑满整格；四列网格单元落在第 1、3 列；`label`/`codeblock`/`slider`/`progress`/`badge`/`separator` 不显示；Sheet 页全部项（见 T-05）；Iced 窗口背景为内置调色板 `(9,14,26)` 而非 Auto 主题 `#09090b`（未装官方主题族，归 T-03）；窗口忽略 `AUTO_UI_ACCENT`。
  - **撤销第 3 轮的两条错误结论**（第 4 轮实证更正）：①"行内等分按两倍宽度分配 / `grid (cols: N)` 实得 ⌈N/2⌉ 列"**不成立**——根因是对拍抓图脚本：Iced 窗口按每显示器 DPI 感知创建，脚本却按虚拟化后的客户区尺寸抓图，只抓到左上角四分之一，后两列被裁掉。无头布局测试 `plan132_grid_four_columns_give_four_equal_tracks` 证实四轨等宽依次排布；脚本改按 `GetDpiForWindow` 取物理尺寸后，六列探针全部可见（`probe/g7.png`）。②"本机缩放 100%"**不成立**：`AppliedDPI=192`，iced 报告逻辑 1600×1100、物理面 3200×2200，即 200%；第 1 轮"3200×2200 物理 = 1600×1100 逻辑"的口径是对的。对拍统一取 `AUTO_VM_WINDOW=1600x1100`（抓图 3200×2200）。
  - 第 4 轮已做（提交 `070c8d29`）：示例 `ace_node_desktop_window` 增 `--theme/--accent`（此前示例直接 `run_app`，从不装主题，所以浅深图恒相同——这是夹具缺口而非产品缺陷）；包面代码块改为带圆角边框与 muted 底的容器、badge/label 按内容取宽、补 slider 分支、无点击目标的按钮保持为按钮。重拍（`plan-artifacts/plan-132/after2/iced-root-{dark,light}.png`，3200×2200）：四列齐全，各 variant 按钮、输入框、卡片、label、分隔线、progress 均显示，浅色档为白底浅色主题。
  - 核对后撤销的第三条：Iced 窗口背景 `(9,14,26)` 与 Vue 默认（scaffold 主题）一致，"未装官方主题族"不是差异。
  - 第 5 轮已做（提交 `21e570ab`）：文本元素剔除边距类（`mt-8` 曾让 h2 丢字号）、`icon` 属性渲染为图标。**撤销第 4 轮"按钮被拉伸/裸按钮发灰"**：那是修复生效前拍的旧图造成的误判；重拍后按钮按内容取宽、各 variant/size/禁用态正确（`after2/iced-root-{dark,light}.png`）。Iced 首页与 Vue 首页已基本一致。
  - 第 6 轮（提交 `6e3884f6`、`3f59262a`）：**定位到第三个渲染器**——带字面量面板的 Sheet 实际走 `widgets/composite.rs::render_panel`（此前两轮分别改的包面与通用 overlay 都不是真窗路径；新加的单测 `plan132_sheet_is_an_edge_popover_with_its_trigger_as_anchor` 第一次跑就暴露了这一点）。已修：触发器保留内部按钮的 variant/size 预设（此前一律画成通用描边钮）；放置以 `side` 为准（top/right/bottom/left，缺省 right；`direction`/`placement` 保留为别名），抽屉同样支持 `side`；面板按贴边成形——左右侧板全高宽 384、上下侧板全宽，独立底色与分隔边；遮罩点击关闭沿用。包面与通用 overlay 两条路径做了同样的成形。单测钉住四边放置、默认关闭、遮罩关闭、触发器动作打开：`--lib ace_node_desktop|plan132|layout_tests` 126 过 1 ignored（6.87s）。另修组合面板未消费触发器文本叶导致的页尾游离文字。
  - 第 7 轮（提交见 §9）：规则收紧——标题不带外边距（Iced 文本不支持边距类，此前 Vue 的 h2 因 `mt-8` 与 Iced 错行）；带 variant 的按钮不写 `size` 时取组件库默认尺寸 `h-10 px-4`，裸按钮保持无外观；旧 Vue 通道 index.css 的 h1–h3 改为 `text-foreground`（与共用表一致）。**T-02 拼图与差异表已交**：`examples/ui/ace-base-style-parity/tools/parity_report.py`（Vue 左/Iced 右拼接、输入输出 SHA-256、容差 2 的差异像素比、8×5 分块定位表），产物在 `plan-artifacts/plan-132/compare/`（基线浅/深、修复后浅/深各一张，另 Sheet 页基线/修复后深色两张，共 6 张拼接 + `report.md`/`report.json`）。首页差异像素比：基线深 98.83% → 修复后深 8.60%；基线浅 2.49% → 修复后浅 6.99%（浅色基线两端都是白底大片空白，比例不反映布局差异，以拼接图为准）；Sheet 页深 99.99% → 70.67%。
  - 第 7 轮仍未解决（实测）：①Iced 预览卡内容水平居中——以触发器为锚的浮层部件占满整行，列的 `items-center` 与外层 `center_x` 都作用不到它，用居中行包裹又破坏既有测试的结构断言，已撤回；②Sheet 页差距大：Vue 这页走 `builtin_widgets`（shadcn 组件）通道，有代码块头部/复制钮、属性表、居中预览区，Iced 均无；③Iced 字号整体略小、行高更大（见拼接图）。④`test_plan609_unresolved_dep_import_guard` 在批量运行中偶发失败一次，单独跑在本分支与基线均通过。
  - **打开态像素证据仍欠，且是环境限制**：从本自动化宿主无法把窗口带到前台——真实鼠标/键盘事件（`SetForegroundWindow` + `mouse_event`/`keybd_event`，`WindowFromPoint` 证实坐标落在本窗口）、`PostMessage` 鼠标消息、示例 `--script` 的 `click`/`control`/`clickmsg` 三种派发，窗口均只收到定时心跳（`on()` 无任何输入消息）。继续发全局按键有误伤其他窗口的风险，已停止。需要用户提供可交互桌面会话，或指定一种认可的真实事件注入方式。
  - 抓图工具新增真实点击 `--click x,y`（逻辑客户区坐标；先把窗口置顶）。
  - 测试：`--lib ace_node_desktop::package_view|widgets|ace_package_sfc|plan132` 39/40（失败项 `plan118_paint_linked_front_sfc_produces_checked_app` 在基线 `3e357cd3` 上同样失败）；新增 `plan132_button_takes_shared_variant_preset` 通过；`--test plan980_package_sfc` 22/23（失败项 `p107_…binds_class_branches` 基线同样失败；两处断言随新契约更新：`<text>`→`<span>`、progress 带默认类串）；`plan124_routes` 5/10，基线同样 5 失败（环境前置）。
  - 第 11 轮（提交 `77f7b548`）：**重跑入口已交**——`examples/ui/ace-base-style-parity/tools/shoot.py`：一条命令完成 Iced 四张（真窗 `PrintWindow`，按窗口自身 DPI 取物理尺寸）、Vue 四张（真实 `auto-ui-tool` 帧协议生成 → `vite build` → 无头浏览器拍摄）、四张拼接、差异表与 `identity.json`；三个拍摄脚本从草稿区移入仓库，Playwright 路径改为相对仓库解析。端到端跑通：`plan-artifacts/plan-132/rerun/`（首页深 8.53%、浅 6.89%；Sheet 页深 70.6%、浅 70.5%），数值与此前各轮一致。示例索引 `examples/ui/README.md` 已登记。
  - 第 19 轮（提交 `cb88f6d1`）：**Vue 侧交互态用真实输入取证，抓到并修复三个缺口**。新入口 `tools/vue_states.mjs`（Playwright 真实指针悬停 / 按下 / 键盘 Tab，逐样本裁剪图 + 计算样式，浅深各一份）：`plan-artifacts/plan-132/interaction/`，64 张状态图 + `vue-states-{dark,light}.json`（`eb8af256…`/`08b607c8…`）。
    - 取证结论（修复前 → 修复后，真实浏览器 Edge 158）：①`disabled: true`/`checked: true` 在模板通道整个丢失——"Disabled" 按钮悬停变色、可 Tab 聚焦，`checked` 复选框渲染成未选中 → 现在发出 `disabled`/`checked`，禁用按钮悬停/按下底色不变、Tab 到不了；②`placeholder`/`type`/`value` 字面量全丢 → 落到元素上；③键盘焦点环是浏览器默认 `outline: auto 1px rgb(16,16,16)`（深色底上几乎不可见）→ 共用表新增 `FOCUS_RING`（`focus-visible:` 主题 ring 色 2px + 2px 偏移），模板通道与受检渲染器同源取用；实测深色 `box-shadow: rgb(9,14,26) 0 0 0 2px, rgb(147,149,246) 0 0 0 4px`，浅色 `rgb(255,255,255) … rgb(100,103,242) …`，按钮/输入框/复选框/滑块都有，鼠标点击不出现。
    - 悬停/按下：primary `rgba(147,149,246,.9)`、outline/ghost `hover:bg-secondary`，按下与悬停同值（与组件库一致）；link 无悬停变化；原生 checkbox/slider 无悬停态（已知残余）。
    - 回归锚：`style::base_defaults` 6/6（新增 `focus_ring_covers_the_focusable_controls_only`）；`--lib plan132_checked_defaults` 2/2（新增 `template_keeps_disabled_checked_input_attributes_and_the_focus_ring`）；集成档 7 个 suite 修改前后失败集合逐名相同（51 过 51 失败，均既有），两条钉旧类串的 `plan980_package_sfc` 用例随新契约更新。受检渲染器原有 `input`/`checkbox` 的布尔与字面量映射保留，只补焦点环、禁用样式与复选框的 `disabled` 属性。
    - 窗口缩放（关闭态，`PrintWindow`，不依赖输入）：`plan-artifacts/plan-132/resize/iced-{1100x700,2200x900}-{root,sheet}-dark.png`（物理 2200×1400 / 4400×1800）。根页两种尺寸四边与四角均为页面底色（零宿主留边，背景覆盖全客户区）；Sheet 页内容盒横向贯穿客户区（首内容 x = 0），块间露出页面底色。**未声明 padding 的页根内容贴左边**——这是合同行为（源无 padding、宿主留边为零），Gallery 自带外壳留白不受影响。
    - 仍欠（全部需要可交互桌面）：Iced 悬停/按下/焦点像素；Sheet 打开态下的滚动/缩放/四边几何；原 Gallery 打开态。
  - 第 20 轮：拼接图与差异表已用 `cb88f6d1` 之后的构建重算（`plan-artifacts/plan-132/interaction/report/`）。首页深色差异像素比 8.53% → **10.72%**、浅色 6.89% → 9.23%，Vue 未配对色各多 1 个：深 `#4e5188`（primary 压暗 50% 叠深底，即 "Disabled" 样本）、浅 `#b2b3f8`；Iced 未配对 0。**具名差异：禁用态外观两端不同**——Vue 现在是半透明压暗的完整按钮，Iced 的禁用按钮不画面、只剩文字。哪种为准需要裁定，裁定前不作为已对齐项。Sheet 页深色 71.78%、浅色同前，数值未变（Vue 走 shadcn 通道，布局间距不同，属已登记的既有差异）。桌面探测：点击位最顶层是 explorer 的 `Backstop Window`（会话 shell 的锁屏占位窗，常置顶），**桌面仍处于锁屏**，未发送任何输入。
- [x] T-05 对齐交互状态和覆盖
  - 第 21 轮（提交见 git log `fix(tools): never send a global click or key onto another window`）：桌面短暂解锁期间**真实点击复核同源 Demo 打开态通过**——`plan-artifacts/plan-132/open-state-2/demo/`，`VERDICT: OK`（浅深两档打开、点关闭钮后关闭）。取证中发现并修正工具的两处问题：①窗口刚被激活时第一次点击会被吞掉（单击不开、两击才开）→ 置顶两次并等稳定后再点，单击即开；②真实输入此前无条件发送，锁屏或别的应用占前台时会落到别的窗口上 → 现在点击/按键/悬停前核对最顶层或前台就是 ACE 窗口，否则跳过、报告、删图并以非零退出（本轮正是它拦下了对锁屏界面的点击）。另：Gallery 窗口约 55 秒才可见，找窗超时放宽到 150 秒，拍 Gallery 需 `--hold-ms 120000`。**随后桌面因空闲超时再次锁屏**（解锁后没有用户输入），原 Gallery 打开态三张图未取到（点击被守卫跳过、图已删）。
  - 第 22 轮（桌面再次解锁；提交 `1fb3e208`、`a8ffb4d9` 及其后一条工具提交）：**Iced 交互态与打开态几何取证完成**（`plan-artifacts/plan-132/iced-states/`、`gallery/open-state/`、`open-state-2/demo/`）。
    - 悬停/按下（真实指针，逐像素对静止图）：primary 底色 `rgb(147,148,245) → rgb(133,134,223)`（≈90%，Vue `rgba(…,.9)`），outline 底色 `rgb(9,14,26) → rgb(51,65,86)`（secondary，Vue 同值），Sheet 触发器同 outline；**按下与悬停逐字节相同**（Vue 亦然）。差异只落在按钮盒内。
    - 键盘焦点：指针挪开后按 Tab 1–8 次，Sheet 页与根页每一步都与静止图**逐字节相同**——**Iced 不绘制任何键盘焦点环**（Vue 侧已有共用焦点环）。具名缺口。
    - 打开态缩放：1100×700、1600×1100、2200×900 三档，右侧板均贴上（像素 0）、右、下（最后一行），宽 383 逻辑像素，遮罩覆盖其余客户区（四角均为遮罩后的底色）。
    - 原 Gallery 打开态（真实点击，浅深各一张，`open-state/gallery-sheet-open-{dark,light}.png`）：右侧板全高贴边、遮罩压暗内容、右上关闭钮；点关闭钮后与全新关闭页**逐字节相同**（`d3487cb2…`）。**取证中更正一处参数**：Gallery 有 56px 外壳顶栏，关闭钮在逻辑 (1561,95)，沿用 Demo 的 (1562,38) 会点空。
    - **实测发现并修复**：Gallery 的面板原先从内容区顶边（逻辑 y=56）开始而非窗口顶边——弹层宿主视口恒取「裁剪区 ∩ 整窗」，路由页在外壳滚动槽里被当作虚拟小窗。修法：虚拟窗口客户区内容加标记（`VirtualWindowScope`），非虚拟窗口内的**模态**弹层以整窗为宿主，非模态弹层不变；回归锚 `plan132_host_viewport_tests` 4 例，`popover|plan132_sheet|virtual_window` 相关 23/23。修复后 Gallery 右侧板贴窗口上/右/下三边。
    - **仍未关闭（实测）**：①Gallery 打开态下顶栏与侧栏文字不被遮罩压暗（`Docs`、`Home` 打开前后均 `rgb(247,249,251)`，h1 被压到 `rgb(124,125,126)`），遮罩实际只盖路由内容区，原因未查明；②**Iced 的禁用按钮没有任何禁用视觉**（"Disabled" 与 "Primary" 像素同色）——此前"Iced 禁用按钮不画面只剩文字"的说法**有误，予以撤销**，两端差异是 Vue 压暗 50%、Iced 无变化；③打开态下的滚动未做（Demo `/sheet` 页不可滚动，工具无滚轮注入）；④Dialog 居中本轮未复验。
    - 取证工具修订：新增 `--press x,y`（按住不放时截图）；发按键前把指针挪到页角（否则"焦点图"其实是悬停图——首轮 Tab 序列与悬停图逐字节相同即是）；每个脚本点击前先在页角点一下作激活点击（刚激活的窗口第一次点击常被吞，三次里两次）；全黑图（窗口到 hold 截止）拒收不入盘。修后同源 Demo 开合脚本连跑 4 次 `VERDICT: OK`。
  - 第 23 轮（提交 `b91bee10`、`747c3610`）：**Iced 键盘焦点遍历补齐**。查因：这套 iced 0.14（含补丁版）没有内置 Tab 焦点遍历，`focusable::focus_next` 要由应用自己调用，仓库此前没有任何地方调用——所以 Tab 1–8 次画面逐字节不变。修法：组件根入口与动态投影根各包一层 `KeyboardNavigation`，子树没吃掉的 Tab 键释放时对整棵树执行 `focus_next`/`focus_previous`，并把链式运算驱动到链尾（第一遍只计数，第二遍才切换焦点；漏掉这步画面同样不变）。实测（原 Gallery，真实按键）：第 1 次 Tab 焦点落在顶栏搜索钮（逻辑 x1500–1535、y10–45），第 2 次落在主题切换钮（x1540–1575），各 1080 像素的焦点边框变化；`iced-states/gallery-focus-{1,2}tab*.png`。回归锚 `keyboard_navigation::tests` 2 例；相关 `focus_target|plan132_host_viewport` 8/8。**仍欠**：同源 Demo 的两页控件树里没有任何已登记的可聚焦控件（探针计数 0），Tab 在 Demo 页不移动焦点——按钮的 `focusable` 包装没有落到该页的渲染路径，需登记后才能在 Demo 上拍两端焦点环对照。
  - 第 24 轮（提交见 git log `buttons without a handler and sheet triggers are keyboard-focusable`）：**Demo 页按钮登记为可聚焦**。原因：`focusable` 只在包面动作表有该元素的焦点 id 时才包 FocusTarget，无处理器的按钮与 Sheet 触发器不在动作表里。修法：这类按钮按元素路径取稳定焦点 id；触发器的键盘激活与点击同一切换消息，其余为无操作心跳；禁用按钮不可聚焦。实测（同源 Demo，真实按键）：Sheet 页按一次 Tab，`Open` 出现 2px 圆角焦点边框（1656 像素变化，逻辑 x766–833、y10–649 区域）；根页 Tab 依次落在第 1、2、3 个按钮。回归：`package_view|plan132|keyboard_navigation|ace_package_sfc|focus_target` 21/22，失败项为既有的 `plan118_paint_linked_front_sfc…`。**两端焦点环样式不同**：Iced 沿用 FocusTarget 既有样式（正文色 2px 圆角边框，贴边），Vue 是主题 ring 色 2px + 2px 偏移——具名差异，是否统一待裁定。
  - 第 25 轮（提交见 git log `the modal scrim uses the viewport of the layout that placed the panel`）：**Gallery 顶栏/侧栏不被遮罩压暗——查到根因并修复，实测待补**。判定性实验（环境变量门控，把遮罩画成不透明红）：红色盖住路由内容槽的 99.9%、顶栏带的 0%，遮罩视口是 `{x:289, y:57, w:1311, h:1043}` 即裁剪区。根因：`Panel::layout` 把宿主视口存进一个 `Cell`、`draw` 再读回；iced 会用不同的 bounds 多次调用 overlay 的 `layout()`，绘制用首次布局（面板位置对），但后一次（裁剪区大小）覆盖了 Cell，遮罩读到的就是裁剪区。修法：宿主视口作为第二个布局子节点随布局结果带下去，遮罩从传入的布局节点读取，与面板出自同一次布局。回归：`popover|plan132_host_viewport|plan132_sheet|virtual_window|native_projector::popover` 23/23。**实测未补**：构建后两次 Gallery 打开态拍摄都无效（一次点击被守卫拦下——点击位最顶层是用户正在使用的 Chrome 窗口；一次面板未开），不再抢前台。待桌面空闲时重拍 Gallery 与同源 Demo 的打开态，核对顶栏/侧栏是否被压暗、面板是否仍贴三边。
  - 第 26 轮（提交 `86ed0ff8`）：**上一轮遮罩修复有一处错，已更正**。桌面空闲时复验同源 Demo：面板打开且贴三边，但页面左缘未被压暗——上一轮附加的"宿主视口"子节点跟着父节点一起平移（调试读数 x=1216，即面板横坐标），遮罩没盖住页面。子节点位置相对父节点，减去面板原点后落回宿主视口。回归 `popover|plan132_host_viewport|plan132_sheet|virtual_window|native_projector::popover` 23/23。**真窗复验再次未完成**：修正后的两次探测都被守卫拦下（桌面重新锁屏）。待桌面空闲重拍：同源 Demo 开合脚本须 `VERDICT: OK` 且四角为遮罩后的底色；原 Gallery 打开态顶栏/侧栏应被压暗、面板贴三边。
  - 第 27 轮（无提交，探针脚本在 `plan-artifacts/plan-132/tools/post_click_probe.py`）：**锁屏期间试走"不碰真实光标"的取证路径，结论：走不通，剩余真窗取证仍须解锁桌面**。锁屏下 `PrintWindow` 仍能出图，且是实时内容（改窗口尺寸后画面随之重排），宿主脚本步 `navigate` 正常生效；但投递给窗口的鼠标消息（`PostMessage`/`SendMessage` 的 `WM_MOUSEMOVE`/`WM_LBUTTONDOWN`/`WM_LBUTTONUP`，5 种序列、含先发激活消息、以及点击后再改尺寸强制新帧）全部无效：捕获帧与真实点击取得的基线逐字节相同，页面无悬停、面板不打开。原因未查明（winit 0.30.13 的回调对这些消息照常返回 0，改尺寸与最小化消息都生效）。脚本步 `click`/`clickmsg`/`control` 也到不了触发钮：Sheet 触发钮是本地切换、不派发消息，证据帧里 `actions` 为空。`86ed0ff8` 的遮罩修复因此仍只有单元测试证据。
  - 第 28 轮（提交 `849495b8`）：**两项样式裁定落地（用户："do as you recommended"）**。①禁用态以 Vue `disabled:opacity-50` 为准：Iced 按钮投影在禁用时把底色、边框、文字的透明度乘 0.5（`style_widgets::dim_button`），取代原先只把文字压成 zinc-500。②焦点环以 Vue `FOCUS_RING`（主题 ring 色、2px、外扩 2px）为准：`focus_target` 的环改画在控件外沿之外（`ring_bounds` = 外扩线宽 + 偏移，圆角 6+4），颜色取 registry `ring` 令牌（新增 `style::theme::resolve_ring_rgb`，与 Vue `--ring` 同槽），不再取继承的正文色；被焦点目标包着的文本框不再自己描主色边（`wrapper_draws_ring` 声明，`style_widgets` 的输入样式据此保持原边框）。顺带去掉 `color_token` 里一条重复的 `Destructive` 臂（`64dec1f30` 合入时带进）。回归：`plan132` 13/13、`focus_target|plan527_t6|disabled|plan423` 19/19、`style::theme` 11/11，新增 `ring_bounds_grow_by_width_plus_offset_on_every_side`、`wrapper_ring_flag_covers_only_the_declaration`。**真窗未验**：提交时桌面又已锁屏，禁用态与焦点环的像素核对、同源 Demo 开合脚本、Gallery 打开态、滚动、Dialog 居中都待解锁后补。注意 `focus_target` 是全局控件：这一改动同时改变旧应用里所有焦点环的外观（环色由正文色变主题 ring 色、位置外移 2px）。
  - 第 29 轮（提交 `5f4b76b4`）：**桌面空闲时真窗补证，五项全部通过；另发现并补上 Dialog**。证据在 `plan-artifacts/plan-132/open-state-3/`。①**遮罩修复 `86ed0ff8`**：同源 Demo 开合脚本 `VERDICT: OK`（深浅两主题打开、关闭后复位），四角为遮罩后的底色（深 `rgb(5,7,13)`，浅 `rgb(128,128,128)`），面板贴上/右/下三边。②**原 Gallery 打开态**：顶栏「Docs」「Widgets」、侧栏「Home」与正文标题的文字亮度 249 → 125/97（≈50%），面板贴三边。③**禁用态**：首页深色禁用钮 `(78,81,135)`、浅色 `(178,179,248)`，与"底色 50% 压在页面上"的计算值差 ≤1，深色值与此前实测的 Vue 禁用钮 `#4e5188` 相同。④**焦点环**：Tab 一次后过环心的扫描线为 页面底色 → 4 物理像素 `rgb(147,148,245)`（主题 ring 色）→ 4 物理像素间隙 → 控件自身边框，即线宽 2、外扩 2（逻辑像素），与 Vue `ring-2 ring-offset-2` 一致。⑤**Dialog**：原 Gallery `/dialog` 页在 Iced 侧预览卡原是空白——`package_view` 把 `dialog` 一律画成空。现与 Sheet 同一套接法（`overlay()`：`<tag>-trigger` 里的按钮照常渲染且点击即切换；只有文字的触发器渲染为描边钮；`<tag>-content` 是视口居中的模态面板，`<tag>-close` 是切换开合的主按钮）。真窗：点「Open Dialog」后面板打开、整页压暗，面板中心 (1599.5, 1099.5) 物理像素对窗口中心 (1600, 1100)，水平/垂直各偏 0.5 像素。**未做**：打开态下的滚动（取证工具没有滚轮注入；两页在 1600×1100 下内容不溢出）。取证中踩的坑：截图是逻辑坐标的 2 倍，查看器又按 0.625 缩放显示——按钮位置须换算回逻辑坐标再点（一次点击因此落在按钮外，被误判为"点击不生效"）。
  - 第 30 轮（提交 `8a26b04d`、`c82f0e15`）：**终审 needs_fix 的修复**。F-01：`a8ffb4d9` 让所有非虚拟窗口的模态都以整窗为宿主，打破了 `popover_modal_centers_within_clipped_host`（桌面小窗里带裁剪的容器内的模态应在容器内居中；第 12 轮通过，此后未再跑）。改为只在**窗口根宿主**内取整窗：根入口（`renderer/devtools.rs` 的 `view_iced`、`renderer/projection.rs` 的根）用 `VirtualWindowScope::window_host` 包住，`host_viewport` 多一个 `in_window_host` 入参；虚拟窗口内、或不在根宿主内的模态仍取 `裁剪区 ∩ 整窗`。回归：原测试通过，新增 `popover_modal_in_the_window_host_centers_in_the_window`（同一个 400×300 裁剪槽放进根宿主后整窗居中）与两条 `host_viewport` 单测；真窗同源 Demo 开合脚本仍 `VERDICT: OK`、四角压暗（`open-state-4/demo/`）。F-02：`5f4b76b4` 把所有 `dialog` 都送进触发器路径，破坏了绑定 `open` 的 dialog 的 `onclose` 合同（`ace-package-widgets.md`）。改为只有"没绑定（`open: true` 未设、无 onclose 处理器）且有 `dialog-trigger`"的 dialog 走触发器路径；绑定开合的沿用 PLAN-120 臂，未打开时为空。F-03：`overlay()` 用 `slice::from_ref` 逐项渲染内容，`items()` 对切片重新从 0 编号，所有内容子项的路径都成了 `[…, 0]`——点击、链接、控件、焦点 id 全落到第 0 项（Sheet 内容带处理器时是回归，Gallery 是静态内容所以截图看不出）。改为按真实下标逐项渲染。新增单测（`PackageFrame::for_test` 造帧，`dialog_overlay` 4 条）：触发器切换开合、✕/`dialog-close` 带同一切换消息、内容按钮派发自己的目标；绑定 `open: true` 走 onclose 臂；绑定未打开与无触发器均为空；两个带处理器的子项各得自己的目标。F-04：规范补齐——`ace-base-style-parity.md` 新增 §2a 交互态（焦点环、全局作用域、Tab 遍历、悬停/按下）、禁用态具名偏离（第 3 条）、§5 的窗口根宿主、Dialog 两条路、内容子项路径、触发器/关闭钮形态、关闭后不回焦；§6 未关闭项按现状改写；`ace-package-widgets.md` 补触发器驱动的 dialog。F-06 滚动：`capture_window.py` 加 `--wheel`（带守卫的滚轮注入）；原 Gallery 面板打开时滚动侧栏 5 格，遮罩仍盖住顶栏/侧栏/正文（文字亮度 125），面板仍贴三边，侧栏内无遮罩色漏行（`open-state-4/gallery/sheet-scrolled-dark.png`）。同源 Demo 页面整体缩放不溢出，无法滚动，故用 Gallery。
  - 第 31 轮（提交 `ca4a1c1c`）：**复审 N-01..N-03 的修复**。复审 `c82f0e15`：F-01..F-04 全部关闭，新增阻断 N-01——帧构建器（`ace_package_bridge/frame.rs`）在 dialog 的 `open` 不为 `true` 时直接返回，既不登记点击表也不递归子树，所以 `package_view` 用"点击表里有 onclose"判定绑定在生产中永远为假：带触发器又带 `onclose` 的 dialog 被当成触发器驱动，触发器驱动的内容在生产里也没有任何点击行（此前单测用 `for_test` 注入了生产不会产生的行）。修法：①绑定与否看元素自己的 `events`（有 `onclose` 即绑定，即使同时有触发器）；②带 `dialog-trigger` 的 dialog 子树始终登记，内容可派发；③触发发器里作者写了 `onclick` 的按钮照常派发，不再被宿主切换替换。N-02：规范改 outline 悬停为底色、具名偏离 3 的路径改为 `docs/design/autoui/button-design-syntax.md`、§6 复选框条目改写。N-03：投影快道也包窗口根宿主。单测新增 `a_dialog_with_a_trigger_and_onclose_is_bound`、`a_trigger_button_with_its_own_handler_dispatches_it`，并把"绑定未打开"的用例改为靠 `onclose` 事件而不是注入的点击行；`dialog_overlay|plan132|popover_modal` 28/28。真窗（本提交的构建）：同源 Demo 开合 `VERDICT: OK`、四角压暗；原 Gallery Dialog 打开后四角 `rgb(5,7,13)`，面板中心 (1599.5, 1099.5) 对窗口中心 (1600, 1100)（`open-state-5/`）。
    - 取证工具修订（`b91bee10`）：每个脚本点击前先在页角点一下作激活点击——刚激活的窗口第一次点击常被吞，修前三次里两次"打开态"实为关闭态；修后同源 Demo 开合脚本连跑 4 次 `VERDICT: OK`；全黑图（窗口到 hold 截止）拒收不入盘。
  - **当前阻塞（2026-11-30 第 21 轮再次锁屏）**：会话桌面处于锁屏，点击位最顶层是"Windows 默认锁屏界面"，真实鼠标/键盘到不了 ACE 窗口；进程内脚本只驱动包面。解锁后依次跑：
    ① `tools/capture-sheet-open.ps1`（同源 Demo，默认参数）复核打开态；
    ② 同脚本加 `-AppAt D:/autostack/auto-os/widgets-gallery/src/front/app.at -Prefix gallery -OpenClick 944,491 -HoldMs 45000 -SettleMs 4000 -OutDir <…>/gallery/open-state` 拍原 Gallery 打开态；
    ③ `capture_window.py … --hover x,y` / `--key 9`（Tab）补 Iced 悬停与焦点环局部图（`--hover` 已加，提交 `d8b39ae4`）。
  - 第 17 轮：**Sheet 交互跑通并取证**（用户在其会话中配合实测）。两个真实缺陷：
    ①抓图脚本把逻辑坐标又按 DPI 缩放除了一次（800→400，点在标题区），修复 `ca362a38`；
    ②`SheetToggle` 的处理要求"消息会话 == 宿主当前选中会话"，路由页是页会话，真实点击
    送达后被静默丢弃，面板永不开——去掉该前置（`6c5d7f5b`）。取证结果：
    `plan-artifacts/plan-132/open-state/` —— `iced-sheet-open-dark.png`（`8d776a1f…`）、
    `iced-sheet-open-light.png`（`cf71c403…`）左右侧板贴边上/右/下、遮罩压暗内容、右上
    关闭钮可见；点关闭钮后的 `iced-sheet-closed-after-dark.png` 与全新关闭页**逐字节
    相同**（`7648dced…`，差异像素 0）。脚本 `tools/capture-sheet-open.ps1` 输出
    `VERDICT: OK`。新增回归锚 `closed_popover_lets_the_anchor_button_receive_the_click`。
    排查中被否定/保留的事实：Sheet 渲染本身正常（强制打开截图）；"关闭态浮层吃锚点击"
    的测试在现行代码上通过（不是本次根因）；`pageclick` 脚本通道只驱动包面，不能验证组件面。
  - 仍欠：悬停、按下、键盘焦点环的局部像素证据（键盘注入在自动化宿主上会误伤其他窗口）；
    滚动/缩放/虚拟窗下的遮罩与四边几何；原 Gallery 的 Iced 侧 Sheet 复验。
  - work，AC-03/05/09。核 hover、press、键盘 focus、disabled、选中及弹层。处理 Sheet 侧向参数与可见几何、Dialog/Sheet 的视口和遮罩，覆盖已交兼容路径。
- [x] T-06 重拍浅深整图并固化回归
  - 第 13 轮第二层回归：`cargo t` / `cargo ti` **按仓库原样无法运行**——别名不带 `ace-bridge`，撞上 §10 第 2 条那三处既有缺门。带显式 `--features auto-ui-runtime/ace-bridge` 跑 `nextest run --workspace --lib --no-fail-fast`：我这边 3525 tests、3497 过、26 失败、2 超时（约 7 分钟）；master 主检出同命令 3510 tests、3484 过、25 失败、1 超时。集合差异仅 3 个 `desktop_protocol::headless::rq_*`；逐个两棵树单跑，其中两个两边都 120s 超时、一个我这边过而基线超时——环境/时序性，无法归因于本计划。**库档无本计划引入的失败**。日志 `reg3-full.log`、`base3-full.log`。
  - 第 12 轮（提交 `ec9c7217`、`1f35b3e8`）：**Iced 侧 Sheet 页补齐**——带 `lang` 的代码块有头部（语言标签 + Copy）并占满宽度；表格单元格带内边距与分隔线、表头 muted 底；预览区里触发器居中。关键事实更正：路由后的页面上代码块/表格/预览卡由**包面**渲染，Sheet 的触发器与面板由组合面板路径渲染——同一页面跨两条路径（第 6 轮"Sheet 走组合面板"只对了一半），两条都已覆盖。Iced Sheet 页现状与旧版参考一致（`plan-artifacts/plan-132/rerun/iced-sheet-dark.png`）。与 Vue 的差异像素比仍约 74%（Vue 这页走 shadcn 通道，布局间距不同），调色板未配对 6/1 不变。
  - work，AC-01–05/08/09。同页输出修复后的两端各两张整图和两张拼图、局部状态与逐项数值，复验原 Gallery Sheet，连同基线交付可查看对拍结果及重跑入口。
  - 已交：修复后两端各四张（首页/Sheet × 浅/深）与四张拼接、差异表、调色板数值断言、重跑入口（见 T-05 第 11 轮）。表格默认值入共用表，Iced 组件面单元格带内边距与分隔线（提交 `64dec1f3` 之后一条）。仍欠：局部交互态截图与数值（受输入通道限制，见 §10）、原 Gallery Iced 复验（受 `components.tree_util` 阻塞）、统一回归（归终审/合入）。  - work，AC-01–05/08/09。同页输出修复后的两端各两张整图和两张拼图、局部状态与逐项数值，复验原 Gallery Sheet，连同基线交付可查看对拍结果及重跑入口。
  - 第 12 轮统一回归（第一层：三个改动 crate 的完整 `--lib`；机器占用检查：无其他 cargo/nextest 进程）：
    - `auto-ui-compiler --lib`：**1184 过，0 失败**，2 ignored。
    - `auto-ui-tools --features ace-vue --lib`：235 过 13 失败（4 ignored）。master 主检出（已前进到 `a357ff57`）同套：232 过 14 失败。失败集合比对：仅在我这边出现的 1 个（`test_plan609_dead_dep_resolves_via_auto_os_mirror`）属 plan609 那一对测试互相改 `AUTO_OS_ROOT` 的既有竞态——在 master 上把这两个一起连跑三次，同样每次失败 1–2 个；仅基线出现的 2 个亦为偶发。为排除我方测试的干扰，已把首帧主题测试改为参数化、不再改进程环境变量（提交 `test(tools): …no longer mutate process env`）。
    - `auto-ui-runtime --features ace-bridge --lib`：2975 过 56 失败（27 ignored）。**基线对照未取得**：同套在 master 主检出上测试进程 `STATUS_ACCESS_VIOLATION` 退出（`base-runtime.log`）。56 个按模块归并后，绝大多数在我未触碰的模块（媒体、终端、dock、虚拟列表、rqhost、back proxy 等，多为需外部夹具的环境性失败）。与样式相邻、逐一在两棵树上单跑对照的 5 个：menubar 四个单跑两边都通过（并发顺序偶发），`desktop_mcp_switcher_thumbs_injected_and_requested` 两边都失败（既有）。其余未逐项对照，如实记为"未取得基线"。
    - 第二层（`cargo t` / `ti` 等跨 crate 档位）未跑。

- [x] T-07 独立终审
  - review，AC-06。抽对实际入口并复审清单全覆盖、反控、图像来源、残余差异及规范。
- [x] T-08 合入归档与证据收尾
  - merge，AC-07。按复审身份确认落地，沉淀规范及截图摘要并按现行规则归档清理。

## 9. 复审记录

2026-11-27 stage: new | plan_id: PLAN-132 | plan_revision: r1 | outcome: pass（规划合同与源码入口已对照） | tasks: T-01–T-08 | acceptance: AC-01–AC-07 | spec_delta: SD-01–SD-03 | next: work，从 T-01 冻结覆盖清单、T-02 先拍未修复基线开始。计划未实施，产品测试和截图未执行。

2026-11-27 stage: new | plan_id: PLAN-132 | plan_revision: r2 | outcome: pass（截图与 Gallery 源码对照，新增可测验收） | tasks: T-01–T-08 | acceptance: AC-01–AC-09 | spec_delta: SD-01–SD-03 | next: work，先登记并复拍 Gallery 现状，再修复和重拍。当前为计划和源码核查，真窗路径和像素结果待验证。

2026-11-27 stage: new | plan_id: PLAN-132 | plan_revision: r3 | outcome: pass（旧版关闭、打开状态参考与源码入口已对照，原图哈希已核对） | tasks: T-01–T-08 | acceptance: AC-01–AC-09 | spec_delta: SD-01–SD-03 | next: work，冻结统一预期与新版基线后实施，复验原 Gallery 与同源 Demo。当前未运行产品或重拍。

2026-11-30 stage: work（r1 开工，第 1 轮；T-01 完成，T-02 进行中）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | base `3e357cd3` | code_commit `a55d1fa6`（共用默认规则源）、`e5dc5a2f`（同源 Demo + 清单 + 反向核对）| deps auto-lang `fa42d2fa`、auto-web `5d974063`、auto-down `456c86ac`（组内只读 detached 同级树）| evidence `cargo test -p auto-ui-compiler --lib style::base_defaults` 5/5；`cargo test -p auto-ui-runtime --features ace-bridge --test plan132_base_style_inventory` 4/4（突变 → 2 失败）；Iced 四张基线整图与两份基线可执行文件哈希见 §8 T-02 | 阻塞：无硬阻塞。前置依赖两项——Gallery 在 Iced 入口的 `components.tree_util` 模块解析失败（跨仓/非样式范围）；`auto-ui-runtime` master 默认特性编不过（既有，测试带 `ace-bridge`）| next: work（T-02 余下：Vue 基线拍摄、拼图与差异表；随后 T-03–T-06）

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 1 | from: drafting | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: e5dc5a2f | next: work

2026-11-30 stage: work（第 2 轮；T-02 基线八图齐、T-04 进行中）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `1dccd8ba` | evidence 见 §8 T-02/T-04；基线既有失败三项已用 `git stash` 在 `3e357cd3` 上复现确认 | 余下：T-02 拼图/差异表/Sheet 打开态；T-03（Vue 首帧 mode/accent/color-scheme/同源 Inter；Iced 装官方主题族与 accent）；T-04 Iced 余项；T-05（Sheet `side`、四边贴齐、全客户区遮罩、Dialog 居中）；T-06 重拍与数值；SD-01–03 规范；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 2 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 1dccd8ba | next: work

2026-11-30 stage: work（第 3 轮；T-03 首帧主题部分完成，T-04 Iced 网格定位到渲染器层缺陷）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `ff2cab27`（Vue 首帧 color-scheme 与 system 模式强调色同档）| evidence 见 §8 T-03/T-04 | 余下：Iced Row 等分宽度缺陷（渲染器层）；T-02 拼图/差异表/Sheet 打开态；T-03 余项（Inter、Iced 主题族与 accent、V-02 浏览器验证）；T-04 复核；T-05；T-06；SD-01–03；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 3 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: ff2cab27 | next: work

2026-11-30 stage: work（第 4 轮；撤销第 3 轮错误结论，Iced 夹具与包面修复）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `070c8d29` | evidence `--lib …ace_node_desktop::package_view|widgets|layout_tests|plan132` 111 过 1 ignored；`--test plan132_base_style_inventory` 4/4；`plan114_widget_packages` 21 过 40 失败，失败集合经 `git stash` 与基线 `3e357cd3` 逐条比对相同；`plan980_package_sfc` 22/23（既有）| 余下见 §8 T-03/T-04 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 4 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 070c8d29 | next: work

2026-11-30 stage: work（第 5 轮；Iced 首页对齐，sheet 进行中）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `21e570ab` 及其后的 wip 提交 | evidence `--lib ace_node_desktop|plan132` 51/51；重拍 `after2/iced-root-*.png`、`after2/iced-sheet-*.png` | 余下：sheet 触发器与打开态；预览卡居中；表格缺口；T-02 拼图/差异表；T-03 Inter/V-02/SD-01；T-06；SD-02/03；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 5 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 5f484f30 | next: work

2026-11-30 stage: work（第 6 轮；Sheet 定位到组合面板渲染器并成形，打开态像素证据受环境限制）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `6e3884f6`、`3f59262a` | evidence 见 §8 T-04/T-05；`--test plan132_base_style_inventory` 4/4、`plan131_013` 1/1、`plan980_package_sfc` 22/23（既有）| 余下：打开态像素（环境）；T-02 拼图/差异表；T-03 Inter/V-02/SD-01；预览卡居中、textarea 边框、表格缺口；T-06；SD-02/03；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 6 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 3f59262a | next: work

2026-11-30 stage: work（第 7 轮；T-02 拼图与差异表交付，首页两端对齐）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | evidence `--lib ace_node_desktop::widgets|plan132` 36/36；`plan132_base_style_inventory` 4/4；`plan980_package_sfc` 22/23（既有）；auto-ui-tools `index_css|theme_bootstrap|plan132|plan593|plan571|plan031` 12/12；auto-ui-compiler `style::base_defaults` 5/5 | 余下见 §8 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 7 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 3aa8c484 | next: work

2026-11-30 stage: work（第 8 轮；Inter 字体落地、规范 SD-01–03 交付）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `be5dfc45`、`926ffdfe` | evidence `auto-ui-tools --features ace-vue --lib`（`plan132_inter_font` 2 例 + `index_css`/`plan132_first_frame`/`plan593`/`plan609_theme`）13/13；真实浏览器 `document.fonts` 三个字面 loaded | 余下见 §8 各任务行 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 8 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 926ffdfe | next: work

2026-11-30 stage: work（第 9 轮；受检渲染器接表，调色板数值断言）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | evidence `--lib plan132_checked_defaults` 1/1；`ace_package_sfc` 4/5、`plan980_package_sfc` 22/23（均为既有失败）；`plan132_base_style_inventory` 4/4 | 余下见 §8 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 9 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 443dc6c3 | next: work

2026-11-30 stage: work（第 10 轮；destructive 令牌对齐，归因更正）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `64dec1f3` | evidence 见 §8 T-04/T-06；调色板：首页深色未配对 2/2 → 1/1 | 余下见 §8 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 10 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 64dec1f3 | next: work

2026-11-30 stage: work（第 11 轮；重跑入口与表格默认值）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | evidence `shoot.py` 端到端跑通（`plan-artifacts/plan-132/rerun/`）；`--lib ace_node_desktop::widgets|plan132` 37/37；`style::base_defaults` 5/5 | 余下见 §8 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 11 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: d1b0ea94 | next: work

2026-11-30 stage: work（第 12 轮；Iced Sheet 页补齐，第一层回归）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `ec9c7217`、`1f35b3e8`、`c5badead` | evidence 见 §8 T-06 第 12 轮（三 crate `--lib` 结果与基线比对）| 余下：Iced 交互态像素（待裁定）、原 Gallery Iced 复验（待 `components.tree_util`）、Iced 字号/行高、显式 accent 浏览器实测、第二层回归、T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 12 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: c5badead | next: work

2026-11-30 stage: work（第 13 轮；V-02 浏览器实测、字号根治、第二层回归）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `34e748b8`、`36959590` | evidence 见 §8 T-03/T-04/T-06 | 余下：交互态像素（待裁定）、原 Gallery 复验（待模块解析）、布局轨道宽度、原生控件外观、`cargo ti`（同样需特性）、T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 13 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 36959590 | next: work

2026-11-30 stage: work（第 14 轮；列轨道对齐、原生控件强调色）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `5f5f082d` | evidence `rerun/report/report.md`：轨道位置一致、未配对 4/1 | 余下：交互态像素（待裁定）、原 Gallery 复验、原生控件残余、T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 14 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 5f5f082d | next: work

2026-11-30 stage: work（第 15 轮；进度条自绘、集成档基线）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `5616d356` | evidence `reg-ti.log`/`base-ti.log` 28/28 一致；`rerun/report/report.md` 首页深色未配对 2/0 | 余下：交互态像素（待裁定）、缺门裁定、原 Gallery 复验、复选框 chrome、T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 15 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 5616d356 | next: work

2026-11-30 stage: work（第 16 轮；用户批准两项，补门落地）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit 见 `git log`（fix(runtime,tools): gate the ace-bridge-only references）| evidence 两配置均可编译；`cargo t` 原样 3301/3324 过（23 失败/3 超时，既有环境组）、`cargo ti` 原样 28/28；`ase_gallery` 冻结摘要测试按配置门控 | **决定 ①**（Iced 交互态输入）：在当前会话实测仍不可行——目标窗口被另一个常驻置顶应用覆盖（`WindowFromPoint` 不返回本窗口），`AttachThreadInput` 后 `SetForegroundWindow` 返回 0；不再向全局发送合成输入以免误伤其他应用。需要用户在该应用关闭/缩小时手动运行脚本，或换到干净会话 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 16 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 2fad5f7c | next: work

2026-11-30 stage: work（第 17 轮；Sheet 交互取证，两个真实缺陷修复）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `ca362a38`、`6c5d7f5b` | evidence `open-state/summary.json` VERDICT OK；关闭后与全新关闭页逐字节相同 | 余下：悬停/按下/焦点像素、滚动缩放几何、原 Gallery 复验（或修订 AC 范围）、T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 17 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 6c5d7f5b | next: work

2026-11-30 stage: work（第 18 轮；原 Gallery 恢复解析并实测关闭态）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `fbd08362` | evidence 见 §8 T-02 第 18 轮（`--lib two_segment_sibling_module` + 反控 `photo_gallery_loads_asset_browser_dependencies` 2/2；`gallery/gallery-sheet-closed-{dark,light}.png` 数值）| 余下：原 Gallery 打开态（桌面锁屏，需解锁后跑脚本）；悬停/按下/焦点像素；滚动缩放几何；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 18 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: fbd08362 | next: work

2026-11-30 stage: work（第 19 轮；Vue 交互态取证并修复，缩放几何）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `cb88f6d1` | evidence 见 §8 T-05 第 19 轮（`interaction/` 64 张状态图 + 数值；`style::base_defaults` 6/6；`plan132_checked_defaults` 2/2；7 个 SFC 集成 suite 失败集合与修改前逐名相同）| 阻塞：桌面锁屏，真实输入到不了 Iced 窗口（§10 第 3 条）| 余下：Iced 悬停/按下/焦点；打开态滚动/缩放/四边；原 Gallery 打开态；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 19 | from: executing | to: executing | status: executing | outcome: blocked（环境：桌面锁屏）| worktree: D:/autostack/.wt/ui-132/auto-ui | commit: d8b39ae4 | next: work

2026-11-30 stage: work（第 20 轮；用修复后构建重算对拍报告）| PLAN-132 r3 | outcome: blocked | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `d8b39ae4` | evidence `interaction/report/report.md`（见 §8 T-05 第 20 轮）| 阻塞：桌面仍锁屏（最顶层为 `Backstop Window`），Iced 交互态与打开态几何、原 Gallery 打开态无法取证；另待裁定禁用态外观以哪端为准 | 解除动作：解锁桌面后按 §8 T-05 的三条命令取证 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 20 | from: executing | to: executing | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: d8b39ae4 | next: work

2026-11-30 stage: work（第 21 轮；解锁窗口内复核同源 Demo 打开态，工具输入守卫）| PLAN-132 r3 | outcome: progress → blocked | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | evidence `open-state-2/demo/summary.json` VERDICT OK | 阻塞：桌面空闲超时再次锁屏；原 Gallery 打开态、Iced 悬停/焦点、打开态滚动/缩放仍欠 | 解除动作：解锁并保持桌面不锁（或临时调长锁屏空闲超时）后重跑 §8 T-05 的三条命令 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 21 | from: executing | to: executing | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-132/auto-ui | next: work

2026-11-30 stage: work（第 22 轮；Iced 交互态、打开态缩放、原 Gallery 打开态取证；模态宿主视口修复）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `1fb3e208`、`a8ffb4d9`、`capture_window.py` 激活点击提交 | evidence 见 §8 T-05 第 22 轮 | 余下（均为实测缺口）：Iced 无键盘焦点环；Gallery 顶栏/侧栏不被遮罩压暗；Iced 禁用无视觉；打开态滚动；Dialog 居中复验；裁定禁用态以哪端为准；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 22 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | next: work

2026-11-30 stage: work（第 23 轮；Iced 键盘焦点遍历）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `b91bee10`、`747c3610` | evidence 见 §8 T-05 第 23 轮 | 余下：Demo 页无可聚焦控件；Gallery 顶栏/侧栏不被遮罩压暗；Iced 禁用无视觉；打开态滚动；Dialog 居中复验；裁定禁用态；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 23 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 747c3610 | next: work

2026-11-30 stage: work（第 24 轮；无处理器按钮与触发器可键盘聚焦）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | evidence 见 §8 T-05 第 24 轮 | 余下：两端焦点环样式是否统一；Gallery 顶栏/侧栏不被遮罩压暗；Iced 禁用无视觉；打开态滚动；Dialog 居中复验；裁定禁用态；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 24 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | next: work

2026-11-30 stage: work（第 25 轮；模态遮罩视口根因修复，实测待补）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | evidence 见 §8 T-05 第 25 轮 | 余下：遮罩修复的真窗复验（桌面被占用）；同源 Demo 开合复验（同一构建）；两端焦点环样式是否统一；Iced 禁用无视觉；打开态滚动；Dialog 居中复验；裁定禁用态；T-07/T-08 | next: work

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 25 | from: executing | to: executing | status: executing | outcome: progress | worktree: D:/autostack/.wt/ui-132/auto-ui | next: work

2026-11-30 stage: work（第 26 轮；遮罩节点偏移更正，真窗复验待桌面空闲）| PLAN-132 r3 | outcome: blocked（环境：桌面锁屏）| worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `86ed0ff8` | evidence 见 §8 T-05 第 26 轮 | 阻塞：遮罩修复的真窗复验、同源 Demo 开合复验、打开态滚动、Dialog 居中；裁定：禁用态外观、焦点环样式 | next: work
2026-12-01 stage: work（第 27 轮；锁屏下投递消息取证路径排除）| PLAN-132 r3 | outcome: blocked（环境：桌面锁屏）| worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `86ed0ff8`（未变） | evidence 见 §8 T-05 第 27 轮 | 阻塞同上：投递的鼠标消息不能驱动窗口，剩余取证须解锁后的真实输入；裁定：禁用态外观、焦点环样式 | next: work
2026-12-01 stage: work（第 28 轮；两项样式裁定落地）| PLAN-132 r3 | outcome: progress（真窗验证仍被锁屏阻塞）| worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `849495b8` | evidence 见 §8 T-05 第 28 轮 | 余下：禁用态/焦点环/遮罩（`86ed0ff8`）的真窗核对；同源 Demo 开合脚本；Gallery 打开态；打开态滚动；Dialog 居中；T-07/T-08 | next: work
2026-12-01 stage: work（第 29 轮；真窗补证五项通过，Dialog 补接）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `5f4b76b4` | evidence 见 §8 T-05 第 29 轮，`plan-artifacts/plan-132/open-state-3/` | 余下：打开态滚动（工具无滚轮注入）；T-07 独立终审；T-08 合入归档 | next: review

2026-12-01 stage: review | review_scope: final | reviewer: 独立子上下文（general-purpose 子代理，非实施会话；83 次工具调用，记录 `plan-artifacts/plan-132/review/final-review-5f4b76b4.md`）| plan_id: PLAN-132 | plan_revision: r3 | outcome: needs_fix | worktree_path: `D:/autostack/.wt/ui-132/auto-ui` | branch: `plan-132-dev` | reviewed_commit: `5f4b76b46abbdbe30c166005dd9afd70a4e3c711` | base_commit: `3e357cd3`（master 已领先 54 个提交，`merge-tree` 无文本冲突；7 个文件两侧都改过：`ace_node_desktop.rs`、`package_view.rs`、`iced/layout_tests.rs`、`iced/renderer/{media,mod,projection}.rs`，合入后须重跑并集回归）| spec_inputs: `docs/specs/ui/ace-base-style-parity.md`、`docs/specs/runtime/ace-package-widgets.md` @ reviewed_commit | acceptance_results: AC-01 pass、AC-02 pass（复用第 13 轮浏览器证据）、AC-03 partial（两端缺项与 Vue shadcn Sheet 页差异具名未关）、AC-04 pass、AC-05 fail（F-01/F-03）、AC-06 本记录、AC-07 未评（合入阶段）、AC-08 pass、AC-09 fail（F-01/F-02/F-06；打开态几何、遮罩四角、顶栏压暗、Dialog 居中有 `open-state-3/` 证据）| tests: 逐例用 `--exact` 按进程墙钟计时（stable 无 `--report-time`）；diff 新增 37 条 `#[test]`、未删；**无新用例超过 10 秒**，最慢 `plan132_probe_grid_cell_row_button` 1.61 s；runtime lib 过滤集 52 条 51 过 1 败（`popover_modal_centers_within_clipped_host`）；`auto-ui-compiler --lib style::` 118 过；`plan132_base_style_inventory` 4/4；`plan980_package_sfc` 22 过 1 败（既有基线失败，复用）；`plan114_widget_packages` NOT_RUN（`PREPARATION_REQUIRED`）；`auto-ui-tools` NOT_RUN（机器被 Plan 1097 占用，复用计划记录的 13/13）| findings: 阻断 F-01（既有测试回归：非虚拟窗口的模态一律取整窗）、F-02（`5f4b76b4` 让绑定 `open` 的 dialog 失去 `onclose` 派发，且计划里"此前 dialog 一律画成空"不准确）、F-03（浮层内容子项路径全部塌缩为 0）、F-04（规范缺禁用态/焦点环/Dialog，§6 多项已关仍列为未关）；非阻断 F-05（AC-03 两端缺项待裁定）、F-06（打开态滚动是验收要求；遮罩拦截只有单测；关闭后不回焦）、F-07（焦点环只在一颗按钮实测；`focus_ring_is_outside` 只测标志；环色断言同义反复）、F-08（50% 压暗作用于全部 Iced 应用，与 `button-design-syntax.md` 的禁用色组不同，应记具名偏离）、F-09（`<tag>-close` 固定为主按钮且不读作者样式；面板有 ✕ 与关闭钮两个入口）、F-10（7 个集成套件的基线清单与日志未记录；§8 有过期的"仍欠"行；`Panel::update` 仍读 Cell 而绘制读布局节点；取证脚本未归类）| next: work

2026-12-01 stage: work（第 30 轮；终审修复）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `8a26b04d`、`c82f0e15` | evidence 见 §8 T-05 第 30 轮 | 已修：F-01、F-02、F-03（各有单测）、F-04、F-06 的滚动取证；F-08 记为规范具名偏离；F-09 记入规范（与 shadcn `DialogContent` 一致的两个关闭入口）；F-05（AC-03 两端缺项）与 F-06 的"关闭后回焦"仍待裁定（§10）；F-07 的环色断言与 F-10 的记录缺口如实保留 | next: review（针对 F-01..F-04 的复审）

2026-12-01 stage: review | review_scope: final（针对性复审）| reviewer: 独立子上下文（general-purpose 子代理，非实施会话；记录 `plan-artifacts/plan-132/review/rereview-c82f0e15.md`）| plan_id: PLAN-132 | plan_revision: r3 | outcome: needs_fix | worktree_path: `D:/autostack/.wt/ui-132/auto-ui` | branch: `plan-132-dev` | reviewed_commit: `c82f0e15ac2af11110d8ab1ccfe994337e824d0c` | base_commit: `3e357cd3` | 关闭：F-01、F-03、F-04、F-06 滚动（查看了 `sheet-scrolled-dark.png`）；F-02 回归关闭、余项归 N-01；F-08/F-09 按记录接受；F-05 与"关闭后回焦"列为待裁定 | tests: `popover_modal plan132_host_viewport` 13/13；自 `5f4b76b4` 新增 6 条用例逐例墙钟 0.10–0.77 s，无超 10 秒；本轮未跑完整 lib/compiler/tools 与集成套件 | findings: 阻断 N-01（绑定判定在生产中恒假：帧对未打开的 dialog 提前返回；触发器驱动的内容无点击行；触发器自带 onclick 被替换；单测靠 `for_test` 注入的行才通过）；次要 N-02（规范三处措辞/路径）、N-03（投影快道未包根宿主，当前不可达）| next: work

2026-12-01 stage: work（第 31 轮；复审修复）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `ca4a1c1c` | evidence 见 §8 T-05 第 31 轮 | 已修：N-01、N-02、N-03；待裁定不变（§10）| next: review

2026-12-01 stage: review | review_scope: final（针对性复审）| reviewer: 独立子上下文（general-purpose 子代理，非实施会话；记录 `plan-artifacts/plan-132/review/rereview-ca4a1c1c.md`）| plan_id: PLAN-132 | plan_revision: r3 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-132/auto-ui` | branch: `plan-132-dev` | reviewed_commit: `ca4a1c1c145e425dba35443a572e9a17d1c04e22` | base_commit: `3e357cd3` | 关闭：N-01、N-02、N-03；F-01..F-04 保持关闭 | acceptance_results: AC-01/02/04/08 pass，AC-05/09 的阻断项关闭，AC-03 partial（两端缺项待裁定），AC-06 本记录，AC-07 留合入阶段 | tests: `dialog_overlay plan132 popover_modal sheet` 29/29（等待外部 Plan-1170 构建结束后运行，无编译）；新增两例逐例墙钟 91–162 ms、97–98 ms；本轮未跑完整 lib/compiler/tools 与集成套件（diff 不涉其源码）| N-01 回归检查：(a) 绑定且打开的带触发器 dialog 走 PLAN-120 臂、触发器落在面板内（既有行为）；(b) 关闭态登记子树不产生派发，副作用三项——面板内定时器在关闭态也运行、焦点请求可落到未渲染的 id、有状态子部件计入"重复有状态组件"检查（前两项 sheet 已如此）；(c) `structure()` 指纹在开合间不变；(d) 无触发器的 dialog 两侧不变 | findings: 次要 N-04（帧的"有触发器即触发器驱动"与包面的 onclose 排除不一致：带 onclose 的关闭 dialog 视图为空但帧仍登记子树）；次要 N-05（六条 dialog 用例都用 `for_test` 造帧，回退 `frame.rs` 的改动它们仍绿，缺一条帧装配层的用例）| 真窗证据：查看了 `open-state-5/` 两张图（面板贴三边、Dialog 居中）；四角色值与 `VERDICT: OK` 沿用计划记录；截图所用可执行文件早于提交，仅按时间对应 | pending rulings: AC-03 两端缺项；关闭后是否回焦 | next: work（N-04 一行谓词）

2026-12-01 stage: work（第 32 轮；N-04）| PLAN-132 r3 | outcome: progress | worktree `D:/autostack/.wt/ui-132/auto-ui` @ `plan-132-dev` | code_commit `a19478ea` | 帧的触发器驱动谓词加上"元素无 onclose"，与包面一致；`dialog_overlay plan132 popover_modal` 28/28。N-05 如实保留（未补帧装配层用例）| next: review（对 a19478ea 的确认）

2026-12-01 stage: review | review_scope: final（对 a19478ea 的确认）| reviewer: 独立子上下文（同一复审子代理，非实施会话；附录见 `plan-artifacts/plan-132/review/rereview-ca4a1c1c.md`）| plan_id: PLAN-132 | plan_revision: r3 | outcome: pass | worktree_path: `D:/autostack/.wt/ui-132/auto-ui` | branch: `plan-132-dev` | reviewed_commit: `a19478ea61d24e9cdf37b522abd8de5eb30592cc` | base_commit: `3e357cd3` | N-04 关闭：帧与包面对四种形态（仅触发器 / 触发器+onclose / 仅 onclose / 都没有）判定一致，`open: true` 时两侧同为全登记 + PLAN-120 臂；改动只收窄关闭浮层的跳过范围 | tests: `dialog_overlay plan132 popover_modal` 28/28（无外部编译时重跑）| 未关闭：N-05（缺帧装配层用例，次要非阻断）；F-06 的遮罩点击真窗拦截只有单测；F-07 焦点环只在一颗按钮实测；F-10 记录缺口 | pending rulings（§10）：AC-03 两端缺项；关闭后是否回焦 | next: merge（T-08，待用户对两项裁定表态；AC-03 以 partial 现状待定）

2026-12-01 stage: merge | PLAN-132:r4 | checkpoint: prepared | 用户裁定（§10）：AC-03 缺项列为计划外、以 partial 现状合入归档；回焦另开计划 | worktree `D:/autostack/.wt/ui-132/auto-ui` | 变基：`plan-132-dev` 从 `a19478ea` 变基到 master `e3aca9f7`（领先 55 个提交），47 个提交全部重放；`git range-diff 3e357cd3..a19478ea master..HEAD` 仅 1 个提交不等（`2fad5f7c` → `c55147e1`：master 已自行用 `ace-vue` 门控同一处，变基沿用 master 的写法并去掉本计划的一行注释）。变基后 `auto-ui-tools` 的 `ace-bridge` 门控在该 crate 并不存在（无此特性），与本计划的桩函数重复导致 lib test 编不过——补一个交付提交 `6764210d` 删除本计划的桩（master 自带 `#[cfg(not(feature = "ace-vue"))]` 桩），只删 6 行 | delivery_commit `6764210d`（待复审确认）| 变基后验证：runtime lib `--features ace-bridge -- plan132 popover_modal focus_target dialog_overlay plan527_t6 disabled` 44 过（2.33 s）；`auto-ui-compiler --lib style::` 119 过；`plan132_base_style_inventory` 4 过；`plan980_package_sfc` 22 过 1 败（`p107_…binds_class_branches`，既有基线失败）；`auto-ui-tools --features ace-vue --lib -- plan132 fonts accent` 6 过；`cargo check -p auto-ui-tools`、`-p auto-ui-runtime` 默认特性均通过；`wt-guard.ps1` clean | 新用例计时：本轮未新增用例（沿用复审记录）| next: 复审确认后 ff 合入

2026-12-01 stage: review | PLAN-132:r4 | 交付确认：独立复审子代理对变基后的 `6764210d` 追加确认——47 个提交中 46 个与审过的逐一相同，`2fad5f7c → c55147e1` 的差异只是沿用 master 的门控（`auto-ui-tools` 没有 `ace-bridge` 特性，本计划的属性恒不成立）；master 在 7 个重叠文件里的改动（PLAN-1167 列表/记录状态、媒体播放 `seek_revision`、指针区助手、PLAN-115 布局测试）不触及本计划的区域，三处 `window_host` 包装保留；桩函数删除安全，`run_vm.rs` 与 master 逐字节相同。runtime lib 过滤集 44 过；其余套件沿用上一条记录 | outcome: pass | reviewed_commit `6764210d9763540bd211374802c50551e3865670`

2026-12-01 stage: merge | PLAN-132:r4 | checkpoint: landed | 主检出 `git merge --ff-only plan-132-dev` 成功，无合并提交；master 顶 = 交付提交 `6764210d`；`wt-guard.ps1` clean 后执行

2026-12-01 stage: merge | PLAN-132:r4 | checkpoint: canonical_verified | 落地提交 `6764210d` 内的规范文件：`docs/specs/ui/ace-base-style-parity.md`（blob `042b37103f7db7af867fea237609aa90c061264e`）、`docs/specs/runtime/ace-package-widgets.md`（`2ce4a6cf63d4f56ac0dd8ec9818aac67d897d134`）、`docs/specs/ui/theme-scope-and-publication.md`（`407997b3a955061c46426f2a5113b86149832f9e`）；SD-01..03 均在其中，与冻结的规范增量一致 | AC 结果：AC-01/02/04/05/06/08/09 pass；AC-03 **未通过（partial）**——按 r4 用户裁定列为计划外，以现状归档；AC-07 见本记录 | completion_kind: delivered（AC-03 未通过的现状已由用户裁定接受）

2026-12-01 stage: merge | PLAN-132:r4 | checkpoint: archived | 归档路径 `docs/plans/archived/132-ace-ui-base-style-parity.md`，状态 `archived`，任务 8/8；`updated_at` 2026-12-01；计划内指向源码的相对链接随归档下移一级 | 部署观察：本计划不产出发布件，无部署动作 | 批次回归到期检查：计划编号 132 不可被 10 整除、无具名里程碑，不触发 | next: cleaned（工作树、分支、`plan-artifacts/plan-132`）

2026-12-01 stage: merge | PLAN-132:r4 | checkpoint: cleaned | 变基后的分支全部落在 master（`git merge-base --is-ancestor` 成立）、工作树干净、`wt-guard.ps1` 再次 clean 后：`git worktree remove D:/autostack/.wt/ui-132/auto-ui`、`git branch -d plan-132-dev`（原顶 `6764210d`）；组目录 `.wt/ui-132/` 下仍有 auto-lang/auto-down/auto-web 的依赖树，不是本计划的 git 工作树，保留。`plan-artifacts/plan-132/`（76,411 个文件、1,120,350,741 字节）在记录全部折入本文件后整目录删除，登记表 `.retention/policy.json` 记为 `deleted-at-merge`，无具名持有。**本文件与计划收据随归档提交进 master（`git status` 中余下的未提交改动是他人对 `docs/design/*`、`docs/plans/README.md`、`docs/plans/127-*.md` 的修改，不属于本计划，未纳入）** | outcome: pass | 未关闭（随归档保留）：AC-03 两端缺项（计划外，待后续计划）；关闭后回焦（另开计划）；N-05 帧装配层用例；焦点环只在一颗按钮实测；遮罩点击拦截只有单测；`docs/plans/README.md` 仍指向归档前的路径（该文件有他人未提交改动，未动）| 任务 8/8 | next: 起草后续计划（两端缺项 + 回焦）

2026-11-30 stage: goal | plan_id: PLAN-132 | plan_revision: r3 | round: 26 | from: executing | to: executing | status: executing | outcome: blocked | worktree: D:/autostack/.wt/ui-132/auto-ui | commit: 86ed0ff8 | next: work

## 10. 待澄清事项

2026-12-01 终审留下的两项裁定（不阻断已修项，决定 AC-03/AC-09 能否收口）：

**2026-12-01 用户裁定（计划修订 r4）**：①AC-03 的两端缺项**列为计划外**——select、switch、radio、a、ul、popover、tabs、tooltip 的默认分支，以及 Vue 侧 Sheet 页与 Iced 的布局间距差异，不在本计划内补齐；本计划以 **AC-03 未通过（partial）的现状合入归档**，缺项登记在 `docs/specs/ui/ace-base-style-parity.md` §6 的 `gaps`/未关闭项里，由后续计划承接。②关闭 Sheet/Dialog 后的回焦**另开计划**实现；本计划保持现行合同（不回焦）。

- **AC-03 两端缺项**（终审 F-05）：select、switch、radio、a、ul、popover、tabs、tooltip 两端都没有默认分支，Vue 侧 Sheet 页走 shadcn 组件通道、与 Iced 的布局间距不同（差异像素比约 74%）。请裁定：在本计划内补齐/对齐，或以计划修订把这些登记为计划外并收口 AC-03。
- **关闭后焦点是否回到触发器**（终审 F-06）：现行规范是"关闭后页面与全新页逐字节相同"，即不回焦；shadcn 的行为是回焦。请裁定是否改为回焦（需要实现，属新行为）。

T-01 用真实入口核实 131 已交控件与当前平台字体回退。共享控件缺失时登记具名接口和来源，按本计划已覆盖的样式责任推进。若涉及跨仓代码实施、改现行外观语义或收窄清单，再提交具体修订。

2026-11-30 开工登记的两项前置依赖（不阻塞同源 Demo 对拍，阻塞 AC-08/09 的"原 Gallery"Iced 复验与默认特性回归）：

1. **Gallery 在 Iced 产品入口无法到达有效投影**：~~`--project auto-os/widgets-gallery/src/front/app.at` 首页路由报 `source.module-missing: module official::filetree: unknown module components.tree_util`~~ **2026-11-30 已解除**（用户裁定"恢复该解析后实测"；根因与修法见 §8 T-02 第 18 轮，提交 `fbd08362`）。原 Gallery 关闭态已实测；打开态待可交互桌面会话补拍（见 §10 第 2 条）。
3. **Iced 交互态像素证据的输入通道**（2026-11-30 第 6 轮）：从本自动化宿主无法向 ACE 桌面窗口送达任何真实输入（见 §8 T-04 第 6 轮）。请用户二选一：在可交互桌面会话里跑 `plan-artifacts/plan-132/tools/capture_window.py --click x,y`，或认可另一种事件注入方式。在此之前 V-05/AC-09 的打开态、遮罩、焦点证据以单测与关闭态截图为限。
2. **`auto-ui-runtime` master `3e357cd3` 默认特性编不过**（2026-11-30 用户批准在计划内补门，已处理，见下）（`ase_gallery.rs:223/335/344`、`iced/renderer/devtools.rs:5452` 缺 `ace-bridge` 门）。既有缺陷，非本计划引入；本计划测试一律带 `--features ace-bridge`。是否在本计划内顺手加门，待用户裁定（默认不改范围外文件）。
