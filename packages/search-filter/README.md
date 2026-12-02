# packages/search-filter — SearchField 与 FilterBar（PLAN-129）

共用的受控搜索筛选组件。应用持查询、排序、目录扫描、分页、异步结果和权限；组件只持
局部草稿、实例身份、动作代次与请求代次。同一份 `.at` 源用于原生 VM 与 Vue。

| 文件 | 内容 |
|---|---|
| `search_field.at` | `widget SearchField` — 单独使用的搜索输入（live / submit 两种模式） |
| `filter_bar.at` | `widget FilterBar` — 搜索输入 + 固定枚举单选筛选组 + 重置 + 结果状态 |
| `search_filter_util.at` | 配置校验、筛选映射规范化与视图行投影（纯函数，双轨同源） |

## SearchField

| prop | 默认 | 语义 |
|---|---|---|
| `value` | `""` | 已确认的查询文本 |
| `placeholder` | `"搜索…"` | 占位文案 |
| `mode` | `"live"` | `live`：每次有效输入立即请求；`submit`：仅 Enter / 按钮提交 |
| `scopeId` / `revision` | `""` / `0` | 请求所属范围与修订号，随载荷回传 |
| `disabled` | `false` | 禁用：输入、提交、清空与请求全部禁止 |
| `resultCount` / `status` / `errorMessage` | `-1` / `"idle"` / `""` | 结果摘要：`loading`、`error`、`ready`；计数 `< 0` 表示未知 |
| `label` / `searchLabel` / `searchTitle` / `clearLabel` | — | 可发现名称与文案 |
| `emptyLabel` / `loadingLabel` / `statusText` | — | 空结果、加载中提示；`statusText` 非空时取代计数 |

事件 `queryRequested(str)`：`{instanceToken, scopeId, baseRevision, seq, text, reason}`，
`reason ∈ input|submit|clear`。`error(str)`：`{code, message}`，仅 `invalid-mode` / `invalid-status`。

## FilterBar

在 SearchField 的 props 之上增加：

| prop | 默认 | 语义 |
|---|---|---|
| `groups` | `[]` | `[{id, label, options: [{id, label, disabled?}]}]` |
| `filters` | `"{}"` | 组 ID → 选项 ID 的受控 JSON 对象文本；缺组或空串表示「全部」 |
| `showReset` | `true` | 显示重置 |
| `resetLabel` / `titleSuffix` / `showGroupLabels` | `"重置"` / `""` / `true` | 重置文案；按钮 title 后缀；是否显示组名 |

事件 `criteriaRequested(str)`：`{instanceToken, scopeId, baseRevision, seq, text, reason, filters}`，
`reason ∈ input|submit|clear|filter|reset`，`filters` 为完整映射对象。

具名配置错误（`error(str)` 通知一次并以 `search-filter: …` 可见文本呈现，同时锁定全部修改路径）：
`invalid-mode`、`invalid-status`、`invalid-groups`、`missing-group-id`、`duplicate-group-id`、
`missing-group-label`、`empty-group-options`、`invalid-option`、`duplicate-option-id`、
`invalid-filters`、`unknown-filter-group`、`unknown-filter-option`。

## 行为合同

- 任一动作最多一条请求；同值、重复 input/change 零新增。Enter 与「搜索」按钮走同一提交函数。
- 清空（×）在两种模式下都立即提交空文本；FilterBar 清空保留其他筛选，重置清空全部。
- 显式模式：更改筛选使用已确认文本 `value`，未提交草稿保留。调用方的普通筛选 / 结果回传
  不冲掉草稿；外部替换 `value`、换 `scopeId` 或重置才重基线。
- 相同 revision 下若影响动作的受控内容（`value` / `groups` / `filters` / `mode` / `disabled` /
  `scopeId`）变化，递增 `action_epoch`，携带旧代次的动作被丢弃。
- 输入法组合未完成时只更新草稿、零请求；组合结束后按模式处理（live 恰一条，submit 等提交）。
- 正在查询时仍可输入新条件；应用按 `scopeId` / `baseRevision` / `seq` 拒绝旧结果。
- 组件不从空列表推断「无匹配」；加载、空结果、错误分别由 `status` / `resultCount` 观察。
- `instanceToken` 在首次同步时生成，重绘稳定，卸载重建不复用。

## 消费

```auto
use { package: search_filter from "<包目录>" }

model {
    var query str = ""
    var filters str = "{}"
    var revision int = 0
}

SearchField (value: .query, mode: "live", scopeId: "当前目录", revision: .revision,
    onqueryRequested: .OnQuery) {}

FilterBar (value: .query, filters: .filters, scopeId: "资源库", revision: .revision,
    groups: [{id: "kind", label: "类型", options: [{id: "image", label: "图片"}, {id: "file", label: "文件"}]}],
    oncriteriaRequested: .OnCriteria) {}

on {
    .OnQuery(payload) -> {
        let req = json.parse(payload)
        if req.scopeId == "当前目录" && req.baseRevision == .revision {
            .query = req.text
            .revision = .revision + 1
        }
    }
    .OnCriteria(payload) -> {
        let req = json.parse(payload)
        .query = req.text
        .filters = json.stringify(req.filters)
        .revision = .revision + 1
    }
}
```

消费方 `pac.at` 声明 `dep search_filter { path: "…" }`。移根时整目录复制到第二绝对根；
缺依赖在 strict 生成下具名失败。

## 验证

- tools 门：`cargo test -p auto-ui-tools --test search_field_and_filter_bar_component`
- 产品门：`tests/product/verify_search_field_and_filter_bar.py --backend native|vue --case <case>`
- 真实消费者：`examples/ui/027-file-manager`（live）与 `packages/asset-browser`（submit）。

规范见 [docs/specs/ui/search-filter.md](../../docs/specs/ui/search-filter.md)。
