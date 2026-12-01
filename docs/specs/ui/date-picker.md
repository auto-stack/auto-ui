# DatePicker / DateRangePicker — 受控日期选择（docs/specs/ui/date-picker.md）

来源：PLAN-128 r1（SD-01/SD-02）。组件源 `packages/date-picker/`；最小演示
`examples/date-picker/`；产品门 `tests/product/verify_date_picker_and_date_range_picker.py`
（native/vue）；tools 门 `crates/auto-ui-tools/tests/date_picker_and_date_range_picker_component.rs`。

## 身份与共存（SD-01）

- 高层入口是包组件 **`DatePicker`** 与 **`DateRangePicker`**（`packages/date-picker/`）。
  内置 schema 的 `calendar`、`calendar_*`、`range_calendar`、`date`、`date-picker-trigger`、
  `datetime*` 保持原样：原生 `calendar` 转换臂只画不可点的月格，本合同不占用也不改变
  这些内置名（整名折叠比较，`date-picker-trigger` 与 `DatePicker` 不同名）。
- 组件不持有第二份业务日期、不读本地时钟、不发请求；调用方持有受控值、边界、today 与
  修订号。组件只持有局部草稿、视图月、键盘光标与请求锁。
- 日期是无时区的公历日历值：规范文本 `YYYY-MM-DD`，范围 0001-01-01 … 9999-12-31。
  解析只接受规范文本；时间、时区、重复日程、格式猜测和系统日历弹窗不在本版。

## Props 与事件（冻结契约）

| prop | 类型 / 默认 | 语义 |
|---|---|---|
| `value`（单日期） | `str = ""` | 受控日期，空串未选 |
| `startDate` / `endDate`（范围） | `str = ""` | 范围两端：要么均空要么都合法 |
| `minDate` / `maxDate` | `str = ""` | 上下界均包含；空串无界；非日期文本或 `minDate > maxDate` 为具名配置错误 |
| `today` | `str = ""` | 宿主提供的本地日历日；空串不标今日；非日期文本为配置错误 |
| `revision` | `int = 0` | 外部修订号；真实变化废弃旧草稿与未决动作 |
| `disabled` / `readOnly` | `bool = false` | 禁用 / 只读：所有修改路径早退，控件禁用 |
| `allowClear` | `bool = true` | 允许「清除」发送全空 |
| `weekStart` | `str = "sun"` | `sun` 或 `mon`；其他值为配置错误 |
| `label` / `placeholder` / `startPlaceholder` / `endPlaceholder` | `str = ""` | 字段文案 |
| `errorMessage` | `str = ""` | 调用方的外部错误文本 |
| `defaultOpen`（仅单日期） | `bool = false` | 首次播种时展开月格 |

事件 `changed(str)` 携带 JSON `{instanceToken, seq, baseRevision, value, action}`（范围为
`startDate, endDate`），是唯一上行通道；消费方以 `onchanged: .Handler($event)` 绑定并按
`baseRevision` 核对。一轮合法确认最多一条；相同值确认、无效文本、不存在的日、半空范围、
反序手输、越界、禁用/只读零事件；清空为 `action: "clear"` 且值为空串。

`error(str)` 携带 `{code, message}`：`invalid-value`、`invalid-bounds`、`invalid-today`、
`invalid-week-start`、`min-after-max`，只在配置签名变化时通知一次（native 子件 Init 内
emit 不派发，由 Tick 派发），同时以可见文本 `date-picker: …` 呈现并锁定全部修改路径。

输入错误（无效文本、不存在的日、越界、半空、反序）是 `validationMessage` 加行内文本，
保留原值与草稿，不走事件。

## 派生语义（双端一致）

- 初始月依次取当前合法选择、today、minDate、maxDate，再回退 2000-01。
- 月格 42 格（6 周）含相邻月补位格；相邻日与加减天数按公历序号（days_from_civil）
  计算，除法一律先减余数再除，VM 整数除与 JS 浮点除同得整数。2000-02-29 可提交，
  1900-02-29 / 2023-02-29 不可提交；2024-12-31 与 2025-01-01 相邻。
- 翻月在配置边界处停住（`上一月`/`下一月` 具名按钮，越界一侧禁用）；键盘光标同样
  停在边界内。
- 范围点选：首次点选只定起点（不写业务）；再点选落终点，点在起点之前时两端排正后等待
  确认；手输反序以错误提示留草稿。
- 键盘：日按钮 `onkeydown.<key>.self` 作用域键——←/→ 一天、↑/↓ 一周、Enter 提交、
  Esc 取消；输入框 Enter 走 `onenter`（Vue 生成器自带 IME 组合守卫）。Tab 可到所有字段
  与按钮。关闭后焦点回到输入框。
- 实例身份：`instanceToken` 每次挂载生成，重绘稳定，卸载重建不复用；`seq` 每条请求递增。
- 性能合同：VM 视图每帧会把 `locked` 求值上百次，锁定、月格与翻页边界必须读 Tick 维护
  的签名缓存；computed 与视图属性内不得直接调用日期运算。单元格 `id` 即日期，生成器以
  `item.id` 作为 Vue keyed 列表的键，重命名会丢焦点。

## 消费方式与依赖闭包

三件套缺一不可：消费方 `pac.at` 的 `dep date_picker { path: … }`、widget 内
`use { package: date_picker from "…" }`、受控回路 `changed → 写回 + 修订递增 → 传回`。
移根/vendor：整目录（`package.at`/`pac.at`/`date_util.at`/`date_picker.at`/
`date_range_picker.at`）复制到第二绝对根并保持字节一致；缺依赖在 strict 生成下具名失败。

## 交付门（SD-02）

- Windows native VM：`auto run -r vm` 真窗口 + MCP 普通操作，单日期/范围提交、无效与越界、
  键盘、边界与配置错误、外部更新、负控、016 消费者、正常退出与重开、420×560 窄窗浅/深
  截图（`verify_date_picker_and_date_range_picker.py --backend native`）。
- Windows Vue：生成 + `vite build --mode development` + Playwright Chromium 同一矩阵；
  浏览器 MCP 提供方未配置时该驱动记 not_run。
- Linux native / Linux Vue：无 runner 环境记 not_run，保持验收开放。
- tools 门：V-01 同源日期运算（VM 轨）、V-02 模型正反例、移根闭包、双生成器、缺依赖负例
  （`cargo test -p auto-ui-tools --test date_picker_and_date_range_picker_component`）。

## 已知边界（v1）

- 原生 VM 的 MCP `autoui_keyboard` 只把方向键、Enter、Home/End、Space 作为作用域键路由，
  Escape 不在其中：原生腿以「取消」按钮验证同一处理器，Vue 腿以真实 DOM 键验证 Esc。
- 输入框在原生 VM 不绑定 Esc：树级 `onkeydown` 是首个挂载者独占，多实例会串。
- 原生 `ui.focus` 按事件名定位输入框（`Edit` / `EditStart`），同屏多个同类实例时命中首个。
