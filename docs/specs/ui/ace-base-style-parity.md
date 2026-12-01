# ACE 基础控件默认样式双端对齐（ace base style parity）

> PLAN-132 交付合同（SD-02）。ACE Vue 产品输出与 AGE/AV Iced 投影在未写
> `style`/`class` 时对同一标签应用**同一份受版本管理的基础样式规则**，并约定
> 覆盖关系、宿主几何与对拍方式。分类：feature ｜ 状态：active（有未关闭项，见 §6）
> ｜ 来源计划：docs/plans/132-ace-ui-base-style-parity.md

## 1. 单一事实源（C-01）

规则表只有一个来源：`crates/auto-ui-compiler/src/style/base_defaults.rs`。

| 接口 | 用途 |
|---|---|
| `tag_default(tag)` | 标签在未写 `style`/`class` 时的默认类串；表内无行返回 `None` |
| `button_default(variant, size)` | 按钮：variant 预设 + size 预设，预设取自 `style::variants`（PLAN-571/080） |
| `render_defaults_js()` | Vue 侧消费形态（JS 对象字面量） |
| `gap_px(classes)` | `gap-*` → 逻辑像素；Iced 行/列不消费 Gap 类，投影时转 `spacing` |
| `focus_ring(tag)` / `focus_ring_js()` | 可聚焦标签（button、input、textarea、checkbox、slider、select、radio）的键盘焦点环类串 [`FOCUS_RING`](#交互态-c-07) |

表的每一行都必须能被 Iced 的类解析器完整消费——`every_row_survives_iced_style_parse`
在任何类被静默丢弃时失败。改表须同步更新本文 §2 与
`examples/ui/ace-base-style-parity/inventory.json`。

## 2. 默认规则（C-02）

取值来源：Design 22（`docs/design/autoui/base-styles-and-visual-parity.md`
§2–§4，位于 auto-lang 仓）与旧 Vue 生成器 `ui_gen::vue::style_helpers` 的现行实值。

| 标签 | 默认类串 |
|---|---|
| `h1` / `h2` | `text-4xl font-bold tracking-tight text-foreground` / `text-3xl …` |
| `h3` / `h4` / `h5` / `h6` | `text-xl font-semibold text-foreground` / `text-lg` / `text-base` / `text-sm` |
| `p`, `text` | `text-base leading-7 text-muted-foreground` |
| `label` | `text-sm font-medium leading-none` |
| `codeblock` | `rounded-md border bg-muted p-4 font-mono text-sm text-foreground` |
| `row` / `col` / `grid` | `flex flex-row gap-4` / `flex flex-col gap-4` / `grid gap-4` |
| `input`, `textarea` | `w-full border border-input bg-background rounded-md px-3 py-2 text-sm text-foreground`（textarea 另加 `min-h-20`） |
| `checkbox` | `h-4 w-4 rounded border border-primary accent-primary` |
| `card` / `preview-card` | `rounded-lg border bg-card p-4` / `flex flex-col items-center justify-center rounded-md border p-10 min-h-24` |
| `table` / `tr` | `w-full border rounded-md` / `flex flex-row` |
| `th` / `td` | `text-sm font-medium text-left p-2 border-b bg-muted` / `text-sm text-left p-2 border-b` |
| `separator` / `badge` / `progress` | `w-full h-px bg-border` / `inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-semibold` / `h-2 w-full overflow-hidden rounded-full bg-primary/20` |

缺项补齐（PLAN-136，承接 PLAN-132 r4 计划外裁定）：

| 标签 | 默认类串 | 两端落点 |
|---|---|---|
| `select` | `w-full border border-input bg-background rounded-md px-3 py-2 text-sm text-foreground` | 与 input 同一外观；Iced 侧无选择回调的静态下拉也按此行画容器（此前投影忽略 `style`，只有一行裸文字） |
| `switch` | `inline-flex items-center rounded-full border border-input bg-input px-3 py-1 text-sm text-foreground` | 两端都是胶囊按钮；指示点随 `checked` 翻转——Vue 受检渲染器画一个圆点（字体无关），Iced 用 `◉`/`○` 字形 |
| `radio` | `h-4 w-4 rounded-full border border-primary accent-primary` | 原生单选 / Iced `View::Radio` |
| `a` | `text-primary underline` | `to` 走路由链接，`href` 走普通锚点；Iced 侧是主色下划线文字 |
| `ul` | `flex flex-col gap-1 pl-6 list-disc` | `list-disc` 是解析器新增的标记类（与 `list-none` 同构）：Vue 取浏览器圆点，Iced 由投影在 `li` 与文本叶前画 `• ` |
| `popover` | `rounded-md border bg-background p-4 shadow-md text-foreground` | 结构控件：默认行只管面板外观；包面复用触发器 + 锚定面板，开合在宿主侧同一张表 |
| `tabs` | `flex flex-col gap-2` | 结构控件：包面与 Vue 受检渲染器都只挂载 `default` 命中的面板（否则第一个），触发条是无处理器的按钮。组件面（`widgets.rs::tabs`）与组合面板的内部外观仍是各自的手写值，不取共用行 |
| `tooltip` | `rounded-md border bg-background px-3 py-1.5 text-xs text-foreground shadow-md` | 结构控件：包面没有悬停通道，提示常显在触发器下方 |

按钮：

| 条件 | 结果 |
|---|---|
| 无 variant（裸按钮） | 空串——透明无边框、无尺寸预设（PLAN-080） |
| 有 variant、无 size | variant 预设 + 组件库默认尺寸 `h-10 px-4` |
| `variant="icon"`、无 size | `h-7 w-7 px-0 py-0` |
| 其余 | variant 预设 + 对应 size 预设（`sm`/`lg`/`icon`/`default`） |

具名偏离（相对 Design 22 §2）：

1. **标题色取 `text-foreground` 而非 `text-primary`**。Auto 官方主题浅色档
   `primary` 对背景为 4.23:1，低于 4.5:1 的可读性门槛；旧版参考图标题亦为正文色。
   旧 Vue 通道 `index.css` 的 h1–h3 同步采用。
2. **标题不带 `mb-*`/`mt-*` 外边距**。两端的垂直间距都由所在列的默认间距承担。
   Iced 的文本元素不支持边距类（带上会丢字号），保留外边距会让同一行里两端标题错行。
3. **禁用态整颗按钮降到一半透明**（Iced 侧把底色、边框、文字的透明度各乘 0.5），
   与 Vue `disabled:opacity-50` 同向；真窗实测深色 `(78,81,135)`、浅色 `(178,179,248)`，
   与"底色 50% 压在页面上"的计算值差 ≤ 1。这是相对
   `docs/design/autoui/button-design-syntax.md`"禁用取一组禁用色"的**具名偏离**：本合同的
   两端一致优先，且 Iced 的禁用色组不随主题压暗。该规则作用于全部 Iced 投影，
   不限于受检产品入口。

## 2a. 交互态（C-07）

- **键盘焦点环**：可聚焦控件在键盘聚焦时显示主题 `ring` 色的 2px 环，画在控件外沿
  之外 2px（线宽 2 + 偏移 2）；鼠标点击聚焦同样显示（Iced 无 `:focus-visible`
  区分，以点击/Tab 一致为准）。Vue 侧为 `focus-visible:ring-2 ring-ring ring-offset-2`，
  Iced 侧由 `ui/iced/focus_target.rs` 的 `ring_bounds`/`ring_color` 承担，颜色取
  registry 的 `ring` 令牌（`style::theme::resolve_ring_rgb`，与 Vue `--ring` 同槽）。
  被焦点目标包住的文本框聚焦时保持自身边框，不叠加主色描边。
- **全局作用域**：焦点环控件是全局的，所有 Iced 应用（含旧 AGE/AV 投影）一并生效；
  Design 22 未定义焦点环与禁用态，这两条规则以本文为准。
- **Tab 遍历**：桌面宿主的根入口包一层 `ui/iced/keyboard_navigation.rs`，裸 Tab /
  Shift+Tab 在可聚焦控件间移动（iced 0.14 无内置遍历）；没有处理器的按钮与 Sheet/Dialog
  触发器也登记为可聚焦（按元素路径生成稳定 id）。
- **悬停/按下**：primary 按钮悬停 `rgb(147,148,245)` → `rgb(133,134,223)`，outline 按钮
  悬停/按下为 `rgb(51,65,86)` 底色（预设 `hover:bg-secondary`），按下与悬停同色（与 Vue 实测一致）。

## 3. 覆盖关系（C-03）

- 元素写了 `style` 或 `class`：**整体替换**默认值，作者类逐类生效（不叠加默认值）。
  例外：`row`/`col` 的 flex 方向是结构性的，显式样式下仍保留 `flex flex-row`/`flex flex-col`。
- 按钮的显式 `style`/`class` 同样替换 variant/size 预设。
- 禁用只来自 `disabled` 属性；没有点击目标的按钮**不是**禁用态，仍渲染为按钮。
- 元素的 `text` 属性是该元素的标签内容（任何标签，不限于 `span`/`td`）。

## 4. 消费方（C-04）

| 渲染器 | 位置 | 接入点 |
|---|---|---|
| Vue 模板生成器（AV `widget` 页；Demo 各页在 Vue 侧走这里） | `auto-ui-runtime/src/ui/ace_package_sfc.rs` | 通用元素发射点 `plan132_default_classes`；`text`→`span`；`id` 透传。PLAN-136 把缺项标签发成真实元素：`radio`→`<input type=radio>`（标签走 aria-label）、`switch`→带圆点的 `<button role=switch>`、`select-item`→`<option>`、`popover`/`tooltip`/`tabs` 的根是块级容器、`tabs` 只输出 `default` 命中的面板 |
| Iced 包面（路由页） | `ace_node_desktop/package_view.rs` | `style()` 的默认分支；无点击目标的按钮保持为按钮 |
| Iced 组件面 | `ace_node_desktop/widgets.rs` | `items()` 的单一取类点；组合面板 `widgets/composite.rs` 的触发器 |
| Vue 受检渲染器（包面） | `ace_package_sfc/checked_widgets.rs` + `checked_widget_view.js` | 生成时内嵌 `aceBaseDefaults` 与 `aceButtonPresets`（variant × size）；渲染器查表，共用表优先于其残留的逐标签项。PLAN-136 补了 select/switch/radio/a/tabs/tooltip 族的发射分支（此前直接抛 unsupported element），与模板通道同一形态 |
| Vue 组件通道（纯字面量页） | `ace_package_sfc/builtin_widgets.rs` → `auto-ui-compiler `ui_gen::vue``（`VueGenerator::new_shadcn`） | **不接共用表**：含 sheet/select/popover 等的纯字面量页走 shadcn 组件与该生成器自己的预设（见 §6 Sheet 页差异归属） |

三条 Iced 路径都从同一张表取值（PLAN-136 新增的八行里，组件面只对 `select`/`switch`
取表，`tabs`/`popover`/`tooltip` 的内部外观仍是组件面自己的值）；同一个页面可能同时经过多条（PLAN-132 实证：
路由后的页面上，代码块、表格、预览卡由包面渲染，Sheet 的触发器与面板由组合面板
路径渲染），修改时每条都要覆盖，并以真窗截图为准、单测定位。

## 5. 宿主几何（C-05）

- 独立窗口的根画布覆盖整个客户区（`w-full h-full bg-background text-foreground`），
  宿主不外加留边；页面自带的内边距照常生效。
- `sheet`/`drawer` 的内容是贴视口边的浮层：`sheet` 以 `side` 为准
  （`top`/`right`/`bottom`/`left`，缺省 `right`；`direction`/`placement` 为兼容别名），
  左右侧板全高、宽 384，上下侧板全宽；面板底色独立于页面并带分隔边；
  遮罩覆盖客户区，遮罩点击或 Esc 关闭。
- 触发器保留其内部按钮自己的 variant/size 预设。
- 开合状态：组件面沿用浮层状态（`Action::Collapsible`），包面按元素路径记在宿主侧，
  **按 (会话, 实例, 元素路径) 键控**——路由页有自己的页会话，任何"必须是宿主当前
  选中会话"的前置都会让真实点击被静默丢弃（真窗实测的缺陷）。
- 关闭态浮层不拦截锚点击：关闭的浮层要把锚区域的按下放行给触发器（它负责打开），
  打开态才按"点触发器 = 关闭"处理（回归锚 `closed_popover_lets_the_anchor_button_receive_the_click`）。
- 交互态取证：`tools/capture-sheet-open.ps1` 用真实点击拍打开/关闭两态并自动判定；
  实测暗/浅两档均能打开、点面板右上关闭钮后关闭。
- **关闭后焦点回到触发器**（PLAN-136，SD-02）：遮罩点击、Esc、关闭钮三条关闭路径
  都把键盘焦点交还给触发器，触发器显示共用焦点环；关闭页除触发器处的环外与全新页
  逐像素一致（真窗取证 `tools/focus_return.py`）。实现：触发器
  渲染时把焦点 id 记进按 (会话, 实例, 元素路径) 键控的回焦表，关闭动作（包面
  `SheetToggle`、组件面 `Collapsible`/`Overlay`）在宿主发布一次性焦点请求，经既有
  `publish_focus` → `take_focus_request` → `guarded_focus` 链路执行；触发器已不在
  视图里时请求自然落空，不留悬置请求。文本型触发器（只有文字的 `sheet-trigger`）
  也登记为可聚焦目标。组件面只对开合记在宿主侧的浮层回焦（`Collapsible` 未绑定模型
  字段、`Overlay`）；开合绑定到状态字段的浮层由作者的状态驱动，不在此列。适用范围：Sheet 与触发器驱动的 Dialog（包面与组件面两条
  浮层路径）；`drawer`/`alert-dialog` 未纳入（PLAN-136 §10 默认裁定）。
- **模态宿主是整个窗口**：窗口根入口用 `popover::VirtualWindowScope::window_host` 包住
  （`renderer/devtools.rs` 的 `view_iced` 与 `renderer/projection.rs` 的根），其中的模态
  弹层越过往下滚动槽的裁剪，遮罩铺满客户区、面板贴窗口边缘。两个例外仍取
  `裁剪区 ∩ 整窗`：锚点在虚拟窗口内（不得飘出自身窗）；模态不在窗口根宿主的子树里
  （桌面小窗里带裁剪的容器内，模态在该容器内居中，
  `popover_modal_centers_within_clipped_host`）。真窗：四角为遮罩后的底色
  （深 `rgb(5,7,13)`、浅 `rgb(128,128,128)`）；面板打开时滚动侧栏，遮罩继续盖住顶栏、
  侧栏与正文（文字亮度 249 → 125），面板仍贴上/右/下三边。
- **Dialog（包面）**有两条路，互不混用：
  - 触发器驱动（没有绑定 `open`，也没有 `onclose` 处理器，且有 `dialog-trigger`
    子元素）：触发器留在文档流，点击切换开合（开合状态与 Sheet 同一张宿主侧表）；
    内容是视口居中的模态面板（最宽 28rem，圆角边框卡片，全客户区遮罩，面板外点击或
    Esc 关闭），面板中心对窗口中心（真窗水平/垂直各偏 0.5 物理像素）。
  - 绑定开合（求值后的 `open` 为 `true`，或元素自身带 `onclose` 处理器——即使同时有
    触发器）：沿用 PLAN-120——空锚模态，面板外点击/Esc 派发 `onclose`
    （见 `ace-package-widgets.md`）；未打开时为空。
  - 帧在关闭态不登记绑定浮层的子树；触发器驱动的 dialog 子树始终登记，内容里的控件
    可派发。触发器里作者自己写了 `onclick` 的按钮照常派发，不被切换开合替换。
- **浮层内容的子项各用自己的元素路径**：点击、链接、控件与焦点 id 都按路径查找。
- **触发器与关闭钮的形态**：`<tag>-trigger` 里有 `button` 时照常渲染（保留其 variant/size
  预设）；只有文字时渲染为描边按钮。`<tag>-close` 渲染为切换开合的主按钮（不读作者的
  样式）。模态面板自带右上角的 ✕，因此一个带 `<tag>-close` 的面板有两个关闭入口
  （与 shadcn `DialogContent` 相同）。

## 6. 清单与对拍（C-06）

- 清单：`examples/ui/ace-base-style-parity/inventory.json`——每个样本一行，绑定路由、
  标签、规则、两端渲染器；单端缺分支的标签在行上以 `missing_branch` 具名登记；
  两端均无分支的标签登记在 `gaps`（当前：table、dialog、sheet。PLAN-136 补齐了
  select、switch、radio、a、ul、popover、tabs、tooltip 八项，样本在 `/gaps` 页；
  table 的默认值已入表，Vue 模板通道与 Iced 组件面已接，Vue 受检渲染器与 Iced
  包面的表格未单独验证）。
- 反向核对：`crates/auto-ui-runtime/tests/plan132_base_style_inventory.rs` 把清单、
  Demo 源、两端渲染器三方互锁。
- 对拍：`examples/ui/ace-base-style-parity/tools/parity_report.py` 输出 Vue 左/Iced 右
  拼接、SHA-256 与差异表；统一取 1600×1100 逻辑视口。
- 重跑入口：`examples/ui/ace-base-style-parity/tools/shoot.py`（见该目录 README）——
  一条命令完成两端各四张、四张拼接、差异表与 `identity.json`（可执行文件、Demo 源、
  每张截图的 SHA-256）。
- **数值断言（调色板）**：同一页同一主题下，一端的每个主导色（占像素 ≥ 0.05%，底色除外）
  必须在另一端找到各通道差 ≤ 2 的配对色；未配对的颜色逐端列出。差异像素比与分块表
  只作定位，不作判定（浏览器与 Iced 的字形光栅化本就不同）。
- **代码块头部**：写了 `lang` 的代码块带一行头部（语言标签 + Copy），占满所在宽度。
- **未关闭项**（如实边界）：
  - Iced 交互态：打开、遮罩、关闭复原、悬停、按下、键盘焦点环、打开态滚动均有真实输入
    的像素证据（`plan-artifacts/plan-132/interaction/`、`open-state-3/`、`open-state-4/`，
    摘要在计划 §8）。**焦点环只在一颗按钮上实测**；它在裁剪容器内会被裁掉，未逐容器验证；
    关闭后不回焦（见 §5）；
  - **已关闭**（第 13 轮）：Iced 字号偏小的根因是包面 `style()` 里 `h1`/`h2` 等旧的
    手写默认值排在共用表兜底之前（真窗探针：h1 = `Text2Xl, FontSemiBold`）；删掉重叠分支
    后 h1/h2/h3 与 Vue 同字号同字重（回归锚 `plan132_package_view_defaults_tests`）。
  - 布局宽度：Demo 根列的 `items-start` 让 Vue 网格按内容收缩而 Iced 网格恒定 Fill；
    Demo 去掉该类后两端同宽（第 14 轮），渲染器的网格填充行为本身未改；
  - 原生控件外观差异：浏览器复选框深色底色在对拍调色板里留一个未配对色（原生控件，
    非主题令牌）；
  - **Sheet 页差异归属**（PLAN-136 SD-03；`tools/sheet_blocks.py` 按页面视觉块切分差异掩码，
    暗色档，整页 71.8%）：全部归 **Vue 组件通道**——含 `sheet` 的纯字面量页在 Vue 侧由
    `builtin_widgets.rs` → `ui_gen::vue`（`new_shadcn`）生成，该通道不接共用表。

    | 块（逻辑 y） | 占整页差异 | 归属 |
    |---|---|---|
    | preview-card（330–660） | 35.6% | 组件通道把 `preview-card` 画成 Plan 409/411 的源码查看器（Auto/Vue 页签 + 代码，默认展开）；Iced 是共用表的居中卡片 |
    | Properties + table（660–1100） | 47.5% | 组件通道的 table 默认值（`border-collapse`、`th/td px-4 py-2`）与共用表行不同；表头底色与行高随之不同 |
    | Installation + codeblock（150–290） | 14.6% | 组件通道代码块底色 `zinc-950/27272a`（共用表是 `bg-muted`） |
    | 标题 + 段落（0–150） | 1.6% | 组件通道把段落排在 h1 之前；标题带 `mb-4/mt-8 text-primary`（共用表：无外边距、`text-foreground`） |
    | Simple 标题（290–330） | 0.7% | 同上标题外边距与色 |

    这些块在 PLAN-136 的文件范围内无法对齐（改动点是 `auto-ui_compiler::ui_gen::vue` 的
    默认值与 preview-card 语义，牵动 17 处钉住旧字符串的测试），具名登记为未关闭项。
