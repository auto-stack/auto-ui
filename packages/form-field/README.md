# form-field (`FormFieldLayout`)

AutoUI 共用表单字段外壳（PLAN-138）。

## 导入

在消费者 `pac.at` 声明依赖：

```text
dep form_field {
    path: "../../packages/form-field"
}
```

在 `.at` 视图中导入：

```text
use { package: form_field from "../../../../packages/form-field" }
```

## Props 与事件

- `fieldId: str`（必填，非空）：业务字段稳定 ID。
- `label: str` / `description: str` / `errorMessage: str` / `required: bool` / `disabled: bool` / `compact: bool`。
- `formId: str` / `recordId: str` / `targetId: str`：表单/记录身份与主控件焦点目标元素 ID。
- `focusRequest: str`：JSON `{ formId, recordId, fieldId, seq }`；仅当命中当前挂载且启用并存在错误的字段时触发一次 `ui.focus`。
- `"focusHandled"(str)`：聚焦成功后派发 `{ instanceToken, formId, recordId, fieldId, targetId, seq }`。
- `"error"(str)`：配置错误（如空 `fieldId`）时派发 `{ code, message }`。
