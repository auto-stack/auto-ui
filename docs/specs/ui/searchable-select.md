# SearchableSelect — 可搜索选择框（docs/specs/ui/searchable-select.md）

来源：PLAN-137 r2（SD-01）。组件源 `packages/searchable-select/`；演示
`examples/searchable-select/`、`examples/searchable-select-narrow/`；隔离 AutoCharts
适配 `examples/searchable-select-autocharts/`；产品门
`tests/product/verify_searchable_select.py`（native / vue）；tools 门
`crates/auto-ui-tools/tests/searchable_select_component.rs`。

## 身份与边界（SD-01）

- 高层入口是包组件 **`SearchableSelect`**（ComboBox 语义：从应用提供的候选项中
  搜索并单选稳定 `id`）。内置 schema 的 `select`、`combobox`、`autocomplete` 保持
  原样，互不冲突。
- 应用持有选项列表、已提交 `value`（选项 `id`）与业务修订 `revision`；组件只持有
  弹层开关、查询文本、活动选项 `active_id`、实例身份 `instance_token` 与动作代次
  `action_epoch`。
- 首版支持受控单选、子串筛选、禁用项、清空、空态、中文 IME 与键盘导航。多选、
  自由文本入库、远端搜索、树形选项与虚拟化不在本版范围。

## Props 与事件（冻结契约）

| prop | 类型 / 默认 | 语义 |
| --- | --- | --- |
| `value` | `str = ""` | 应用已提交的选项 `id` |
| `options` | `List = []` | `[{id, label, detail?, disabled?}]`；`id` 非空且唯一，允许同名 `label` |
| `revision` | `int = 0` | 应用状态修订号，随载荷回传 |
| `placeholder` / `searchPlaceholder` | `str` | 触发器占位文案 / 查询框占位文案 |
| `label` / `clearLabel` / `emptyLabel` | `str` | 可访问名称、清空按钮标题、无匹配提示 |
| `disabled` / `clearable` | `bool = false / true` | 禁用状态 / 是否允许清空 |
| `errorMessage` | `str = ""` | 应用传入的错误提示 |
| `triggerId` | `str = ""` | 可选主触发器 ID（供 `FormField` 作焦点锚点；默认 `ss-${instance_token}-trigger`） |
| `defaultOpen` | `bool = false` | 初始是否展开 |

- `"selectRequested"(str)`：`{ instanceToken, baseRevision, seq, optionId, reason }`，
  `reason ∈ select | clear`。空 `optionId` 仅用于 `clear`。应用拒绝时保留上次已接受值。
- `"error"(str)`：`{ code, message }`，在配置签名变化时通知一次，并在可见树具名呈现
  （`invalid-option-shape`、`missing-option-id`、`missing-option-label`、`duplicate-option-id`）
  同时锁定选择。

## 派生语义与交互（双端一致）

- 筛选：对 `label` 与 `detail` 做子串匹配（ASCII 大小写不敏感，中文保留原字），保持调用方顺序。
- 键盘与焦点：打开后焦点进入查询输入框；`↑`/`↓` 跳过禁用项并在首尾停住（不回绕）；
  `Esc` 放弃本次查询、关闭弹层并将焦点还回主触发器；`Tab` 可离开弹层；禁用或卸载时关闭。
- 输入法组合：组合未完成（`CompStart` 后、`CompEnd` 前）`Enter` 零提交；组合结束后显式
  `Enter` 恰发一次 `"selectRequested"`。
- 失效保护：即使外部 `revision` 不变，替换/重排 `options`、改变禁用态、关闭重开或卸载
  均递增 `action_epoch`，废弃旧代次动作。

## 消费方式与依赖闭包

消费方 `pac.at` 声明 `dep searchable_select { path: … }`，widget 内
`use { package: searchable_select from "…" }`，并在受控回路中核对 `baseRevision` 后
写回 `value` 与递增 `revision`。移根至第二绝对根可独立生成与运行；strict 下缺依赖具名失败。
