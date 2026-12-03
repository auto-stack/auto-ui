# FormFieldLayout — 共用表单字段（docs/specs/ui/form-field.md）

来源：PLAN-138 r2（SD-01）。组件源 `packages/form-field/`；演示
`examples/form-field/`、`examples/form-field-narrow/`；已迁移消费者
`packages/prompt-dialog/`、`packages/property-inspector/`；产品门
`tests/product/verify_form_field.py`（native / vue）；tools 门
`crates/auto-ui-tools/tests/form_field_component.rs`。

## 身份与边界（SD-01）

- 高层入口是包组件 **`FormFieldLayout`**，与内置 schema 标签 `form`、`form_field`、
  `form_label`、`form_message` 互不同名、互不遮蔽。
- 组件负责字段标签、必填标记、帮助说明、错误文本呈现，以及校验失败后的受控焦点
  路由；验证规则、草稿、提交事务与持久化继续由应用与子控件持有。
- 一字段一主交互入口，通过 `slot {}` 包装 `input`、`NumericField`、`DatePicker` 或
  `SearchableSelect`（消费 `triggerId` 作为焦点锚点）。

## Props 与事件（冻结契约）

| prop | 类型 / 默认 | 语义 |
| --- | --- | --- |
| `fieldId` | `str = ""` | 必填业务字段稳定 ID；空串触发具名配置错误 `missing-field-id` |
| `label` / `description` / `errorMessage` | `str = ""` | 字段标签、帮助说明、业务错误文本 |
| `required` / `disabled` / `compact` | `bool = false` | 必填标记、禁用提示、紧凑间距（如 PropertyInspector） |
| `formId` / `recordId` / `targetId` | `str = ""` | 所属表单/记录身份与主控件焦点目标元素 ID |
| `focusRequest` | `str = ""` | JSON `{ formId, recordId, fieldId, seq }` |

- `"focusHandled"(str)`：`{ instanceToken, formId, recordId, fieldId, targetId, seq }`，
  仅当 `focusRequest` 命中当前已挂载、启用（`!disabled`）、无配置错误且存在错误
  （`errorMessage != ""`）的字段且 `seq`/签名未重复时触发一次 `ui.focus` 并派发。
- `"error"(str)`：`{ code, message }`，如 `missing-field-id`。

## 真实消费者与依赖闭包（SD-01）

- `packages/prompt-dialog/prompt_dialog.at`：将输入框包装在 `FormFieldLayout` 中，
  保留 `pending`、拒绝与单次提交语义；消费方 `pac.at` 声明 `dep form_field`。
- `packages/property-inspector/property_inspector.at`：首批将 `string` 与 `integer`/`number`
  （`NumericField`）字段包装在 `FormFieldLayout(compact: true)` 中，保留修订、撤销与独立提交；
  消费方 `pac.at` 声明 `dep form_field`。
