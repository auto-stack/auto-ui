# date-picker — DatePicker / DateRangePicker（PLAN-128）

受控的单日期与日期范围选择组件，同一 `.at` 交互模型用于 native VM 与 Vue。
日期是无时区的公历日历值（`YYYY-MM-DD`，0001-01-01 … 9999-12-31），默认周日起始，
可显式设置周一。时间、时区、格式猜测和系统日历弹窗不在本版范围。

组件源：`date_util.at`（纯日期运算）、`date_picker.at`、`date_range_picker.at`。
规范：[docs/specs/ui/date-picker.md](../../docs/specs/ui/date-picker.md)。

## 文件

| 文件 | 作用 |
|---|---|
| `package.at` / `pac.at` | 包清单（名称 `date-picker` / `date_picker`，0.1.0） |
| `date_util.at` | 解析、闰年、星期、公历序号（相邻日/加减天数）、边界、月格投影 |
| `date_picker.at` | `DatePicker` 单日期 |
| `date_range_picker.at` | `DateRangePicker` 日期范围 |

## 消费方式（三件套）

1. 消费方 `pac.at`：`dep date_picker { path: "<相对路径>/packages/date-picker" }`。
2. widget 内：`use { package: date_picker from "<相对 src/front 的路径>/packages/date-picker" }`。
3. 受控回路：`onchanged` → 应用按 `baseRevision` 核对后写回并递增 `revision` → 传回投影。

最小示例：

```auto
widget App {
    use { package: date_picker from "../../../../packages/date-picker" }

    msg { Init, ApplyDate(str) }
    model {
        var date_value str = "2024-02-29"
        var revision int = 0
    }
    view {
        col {
            DatePicker (value: .date_value, today: "2024-02-14", revision: .revision,
                minDate: "", maxDate: "", onchanged: .ApplyDate) {}
            DateRangePicker (startDate: .start_value, endDate: .end_value, revision: .rev_range,
                onchanged: .ApplyRange) {}
        }
    }
    on {
        .ApplyDate(payload) -> {
            let req = json.parse(payload)
            if req.baseRevision == .revision {
                .date_value = req["value"]
                .revision = .revision + 1
            }
        }
    }
}
```

可运行示例：`examples/date-picker`（`auto gen && auto run -r vm` 原生，`auto gen && auto run` Vue）。
日历类消费者：`examples/ui/016-calendar` 用 `defaultOpen: true` 让月格默认展开。

## Props

| prop | 默认 | 语义 |
|---|---|---|
| `value`（单日期） | `""` | 受控日期；空串表示未选 |
| `startDate` / `endDate`（范围） | `""` | 受控范围两端；要么均空要么都合法 |
| `minDate` / `maxDate` | `""` | 上下界（包含）；空串无界；`minDate > maxDate` 为配置错误 |
| `today` | `""` | 宿主提供的本地日历日；为空则不标今日 |
| `revision` | `0` | 外部修订号；变化即废弃旧草稿与未决动作 |
| `disabled` / `readOnly` | `false` | 禁用 / 只读：所有修改路径早退，控件禁用 |
| `allowClear` | `true` | 允许「清除」发送全空 |
| `weekStart` | `"sun"` | `"sun"` 或 `"mon"` |
| `label` / `placeholder`（范围：`startPlaceholder` / `endPlaceholder`） | `""` | 字段文案 |
| `errorMessage` | `""` | 调用方的外部错误文本 |
| `defaultOpen`（仅单日期） | `false` | 首次播种时展开月格 |

## 事件

- `changed(str)`：JSON `{instanceToken, seq, baseRevision, value, action}`（范围为
  `startDate, endDate`）。一轮合法确认最多一条；相同值确认、无效/越界/半空/反序零事件；
  清空为 `action: "clear"` 且值为空串。
- `error(str)`：JSON `{code, message}`，配置错误只在配置签名变化时通知一次。

## 键盘与焦点

- 输入框：Enter（`onenter`）提交完整有效的草稿。
- 日按钮：Tab 可达；←/→ 移一天，↑/↓ 移一周，Enter 提交，Esc 取消（均为
  `onkeydown.<key>.self` 作用域键）。
- 关闭后焦点回到输入框（原生 `ui.focus`）。

## 已知边界（v1）

- 原生 VM 的 MCP `autoui_keyboard` 不把 Escape 作为作用域键路由，原生腿的 Esc 以
  「取消」按钮验证同一处理器；Vue 腿以真实 DOM 键验证。
- 视图每帧会把 `locked` 等求值上百次，所以锁定与月格读 Tick 维护的缓存；不要在
  computed 或视图属性里直接调用日期运算函数。
- 单元格 `id` 即日期：生成器以 `item.id` 作为 Vue keyed 列表的键，重命名会丢焦点。
