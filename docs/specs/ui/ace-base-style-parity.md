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

## 3. 覆盖关系（C-03）

- 元素写了 `style` 或 `class`：**整体替换**默认值，作者类逐类生效（不叠加默认值）。
  例外：`row`/`col` 的 flex 方向是结构性的，显式样式下仍保留 `flex flex-row`/`flex flex-col`。
- 按钮的显式 `style`/`class` 同样替换 variant/size 预设。
- 禁用只来自 `disabled` 属性；没有点击目标的按钮**不是**禁用态，仍渲染为按钮。
- 元素的 `text` 属性是该元素的标签内容（任何标签，不限于 `span`/`td`）。

## 4. 消费方（C-04）

| 渲染器 | 位置 | 接入点 |
|---|---|---|
| Vue 模板生成器（AV `widget` 页） | `auto-ui-runtime/src/ui/ace_package_sfc.rs` | 通用元素发射点 `plan132_default_classes`；`text`→`span`；`id` 透传 |
| Iced 包面（路由页） | `ace_node_desktop/package_view.rs` | `style()` 的默认分支；无点击目标的按钮保持为按钮 |
| Iced 组件面 | `ace_node_desktop/widgets.rs` | `items()` 的单一取类点；组合面板 `widgets/composite.rs` 的触发器 |
| Vue 受检渲染器（包面） | `ace_package_sfc/checked_widgets.rs` + `checked_widget_view.js` | 生成时内嵌 `aceBaseDefaults` 与 `aceButtonPresets`（variant × size）；渲染器查表，共用表优先于其残留的逐标签项 |

三条 Iced 路径都从同一张表取值；同一个源在不同入口下可能走不同渲染器，
修改时三条都要覆盖（PLAN-132 第 5–6 轮实证：Sheet 实际走组合面板路径）。

## 5. 宿主几何（C-05）

- 独立窗口的根画布覆盖整个客户区（`w-full h-full bg-background text-foreground`），
  宿主不外加留边；页面自带的内边距照常生效。
- `sheet`/`drawer` 的内容是贴视口边的浮层：`sheet` 以 `side` 为准
  （`top`/`right`/`bottom`/`left`，缺省 `right`；`direction`/`placement` 为兼容别名），
  左右侧板全高、宽 384，上下侧板全宽；面板底色独立于页面并带分隔边；
  遮罩覆盖客户区，遮罩点击或 Esc 关闭。
- 触发器保留其内部按钮自己的 variant/size 预设。
- 开合状态：组件面沿用浮层状态（`Action::Collapsible`），包面按元素路径记在宿主侧。

## 6. 清单与对拍（C-06）

- 清单：`examples/ui/ace-base-style-parity/inventory.json`——每个样本一行，绑定路由、
  标签、规则、两端渲染器；单端缺分支的标签在行上以 `missing_branch` 具名登记；
  两端均无分支的标签登记在 `gaps`（当前：select、switch、radio、a、ul、table、
  popover、tabs、tooltip；table 的默认值已入表，Vue 模板通道与 Iced 组件面已接，
  Vue 受检渲染器与 Iced 包面的表格未单独验证）。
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
- **未关闭项**（如实边界）：
  - Vue 受检渲染器未接入共用表；
  - Iced 预览卡内容的水平居中未生效（以触发器为锚的浮层部件占满整行）；
  - Iced 窗口的交互态（打开、遮罩、焦点）缺像素证据，当前只有单测与关闭态截图；
  - Iced 字号整体略小、行高更大，与 Vue 仍有可见差；
  - **原生控件外观**（调色板断言实测，首页深色，各剩 1 个未配对色）：Vue 的 `#3b3b3b` 是
    浏览器原生复选框在深色模式下的底色；Iced 的 `#242946` 是进度条轨道色。二者都不是主题
    令牌，属原生控件 chrome 的差异。
  - 已关闭（PLAN-132 第 10 轮）：`destructive` 此前在 Iced 解析到状态用的 `error` 令牌
    (`#ef4444`)，与 Vue 的 `--destructive`（深色 `#7f1d1d`）不一致；现新增 `Color::Destructive`
    变体映射到 `destructive` 令牌，`error` 保留给状态色。回归锚：
    `style::theme::plan132_destructive_token_tests`。
