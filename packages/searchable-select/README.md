# searchable-select (`SearchableSelect`)

AutoUI 受控可搜索单选组件（PLAN-137，ComboBox 语义）。

## 导入

在消费者 `pac.at` 声明依赖：

```text
dep searchable_select {
    path: "../../packages/searchable-select"
}
```

在 `.at` 视图中导入：

```text
use { package: searchable_select from "../../../../packages/searchable-select" }
```

## 与相邻组件的边界

| 组件 | 职责 |
| --- | --- |
| `SearchableSelect` | 从应用提供的 `{id, label, detail?, disabled?}` 候选项中搜索并单选稳定 `id` |
| `CommandPalette` | 全局/模态命令启动器（支持分组、快捷键与异步提供方） |
| `TagInput` | 多值标签录入与删除 |
| `SearchField` | 自由文本查询输入（`live` / `submit` 模式） |

## Props 与事件

- `value: str`：应用当前已提交的选项 `id`（空串表示未选择）。
- `options: List`：`[{ id: str, label: str, detail?: str, disabled?: bool }]`，`id` 非空且唯一，允许同名 `label`。
- `revision: int`：应用状态修订号。
- `triggerId: str`：可选主触发器元素 ID（供 `FormField` 作焦点锚点；省略时使用 `ss-${instance_token}-trigger`）。
- `label: str` / `placeholder: str` / `searchPlaceholder: str` / `clearable: bool` / `disabled: bool` / `errorMessage: str`。
- `"selectRequested"(str)`：JSON `{ instanceToken, baseRevision, seq, optionId, reason }`，`reason` 为 `"select"` 或 `"clear"`（`optionId == ""` 仅用于 `"clear"`）。
- `"error"(str)`：配置错误（空/重复 `id` 等）时派发 `{ code, message }`，并在可见树中具名提示。
