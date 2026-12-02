# auto-font-picker

AutoUI 受控字体选择与预览组件（PLAN-130）。正式包，native VM 与 Vue 共用同一份
`.at` 交互模型。

## 用法

```at
use { package: font_picker from "../../packages/font-picker" }

FontPicker (fonts: .fonts, selectedId: .selected_id, revision: .rev,
    scopeId: .scope, resolvedKeys: .preview_resolved,
    sampleText: "The quiet morning\nAa Bb Cc 0123456789",
    onselectionRequested: .OnFontSelected, oncancelled: .OnCancel, onerror: .OnError) {}
```

```at
.OnFontSelected(payload str) -> {
    let req = json.parse(payload)
    if req.baseRevision == .rev && req.scopeId == .scope {
        // 应用自己的接受与持久化；写回 selectedId 并递增 revision。
        .selected_id = "" + req.fontId
        .rev = .rev + 1
    }
}
```

`pac.at` 依赖写法：

```at
dep font_picker {
    path: "../../packages/font-picker"
}
```

## props

| prop | 类型 | 默认 | 说明 |
|---|---|---|---|
| `fonts` | List | `[]` | 应用提供的候选目录，见下表；`id` 唯一非空 |
| `selectedId` | str | `""` | 应用当前字体 id（受控）；空串表示未选 |
| `sampleText` | str | `"The quiet morning\nAa Bb Cc 0123456789"` | 预览样本；首行为主样本，其余为次行 |
| `disabled` | bool | `false` | 禁用禁止搜索、导航、确认与取消 |
| `revision` | int | `0` | 应用侧受控修订号；变化废弃旧动作并重绑预览 |
| `scopeId` | str | `""` | 目录/场景身份；变化重基线并清搜索 |
| `label` | str | `"选择字体"` | 面板标题 |
| `placeholder` | str | `"搜索字体…"` | 搜索占位 |
| `confirmLabel` / `cancelLabel` | str | `"使用字体"` / `"取消"` | 操作按钮文案 |
| `resolvedKeys` | str | `"{}"` | 应用已授权的预览资源键 → 实际字体族（JSON 对象文本） |
| `layout` | str | `"wide"` | `wide` 左右分栏；`narrow` 列表 → 预览 → 操作栏 |
| `titleSuffix` | str | `""` | 可发现名称后缀（多实例区分） |

### fonts 记录

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | 是 | 唯一非空；所有操作与消息按它，不看显示名 |
| `label` | 建议 | 列表显示名；缺省用 `family`，再缺省用 `id` |
| `family` | 建议 | 字体族名；无 `previewKey` 时直接作为预览族 |
| `sourceLabel` | 否 | 来源（内置/系统/用户导入）；重复显示名时参与区分 |
| `previewKey` | 否 | 调用方授权的预览资源键，经 `resolvedKeys` 解析，或 `family:<族名>` 直绑 |
| `state` | 是 | `available` / `loading` / `unavailable` |
| `errorMessage` | 否 | 不可用/加载失败原因（原样显示） |
| `cjkSupported` | 否 | 目标字体覆盖中文时为 `true`，避免误报回退 |
| `fallbackNote` | 否 | 覆盖默认回退提示文案 |

## 消息

| 消息 | 载荷 |
|---|---|
| `selectionRequested(str)` | `{instanceToken, scopeId, baseRevision, seq, fontId}` |
| `cancelled(str)` | `{instanceToken, scopeId, baseRevision}` |
| `error(str)` | `{code, message}`（配置错误，签名变化时通知一次） |

- 任一动作最多一条请求；重复确认同一 id 零新增。
- 浏览、搜索与方向键只改本地预览；应用写回 `selectedId` 才改已选标记（✓）与内容字体。
- 不可用/加载中/未知 `previewKey` 显示明确「无法预览」占位并禁用确认，现有受控选中保留。

## 预览与字体族

- 预览文本使用 `style_obj: { fontFamily: <resolved family> }`：Vue 端是 `:style`
  绑定；原生 VM 端由 `auto-ui-runtime` 的 `merge_style_obj_font` 读取同一属性并解析
  为 iced/cosmic-text 字体族（首个存在于 fontdb 的候选，generic 关键字回落）。
- `font-mono` class 仍是 iced 的代码高亮触发条件；显式 `fontFamily` 只换字体，
  不会把普通文本当代码块渲染。

## 错误码

| code | 触发 |
|---|---|
| `duplicate-font-id` | 目录出现重复 id |
| `empty-font-id` | 记录缺少非空 id |
| `invalid-font-state` | `state` 不是三档之一 |
| `invalid-font-record` | 目录项不是对象 |
| `invalid-resolved-keys` | `resolvedKeys` 不是 JSON 对象 |
| `invalid-layout` | `layout` 不是 `wide`/`narrow` |

配置错误会锁住输入并阻止歧义选择，恢复合法配置后自动解锁。

## 边界

- 组件不含导入、注册/装载、删除、持久化与权限；这些由调用方持有（见
  `examples/reading-settings-fonts` 与 `docs/specs/ui/font-picker.md`）。
- 系统全量枚举、字体格式转换、跨平台同名等价与可变轴编辑不在首版范围内。
- 组件不修改主题字体，也不影响另一个实例的预览。