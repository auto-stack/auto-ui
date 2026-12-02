# SearchField / FilterBar — 共用搜索筛选（docs/specs/ui/search-filter.md）

来源：PLAN-129 r1（SD-01/SD-02）。组件源 `packages/search-filter/`；最小演示
`examples/search-filter/`；产品门 `tests/product/verify_search_field_and_filter_bar.py`
（native / vue）；tools 门 `crates/auto-ui-tools/tests/search_field_and_filter_bar_component.rs`。

## 身份与边界（SD-01）

- 高层入口是包组件 **`SearchField`**（单独使用的搜索输入）与 **`FilterBar`**（搜索输入 +
  固定枚举单选筛选组 + 重置 + 结果状态）。内置 schema 的 `search`、`filter` 等名字保持原样，
  本合同不占用也不改变它们（整名比较，互不同名）。
- 应用持查询、排序、目录扫描、分页、异步结果和权限；组件只持局部草稿、实例身份、动作代次
  与请求代次。组件不发请求、不推断「无匹配」。
- 首版只支持固定枚举单选筛选组。自由查询语言、全局搜索索引、远端建议和日期条件联动不在本版。

## Props 与事件（冻结契约）

| prop | 类型 / 默认 | 语义 |
|---|---|---|
| `value` | `str = ""` | 已确认的查询文本 |
| `placeholder` | `str = "搜索…"` | 占位文案 |
| `mode` | `str = "live"`（FilterBar 为 `"submit"`） | `live` 每次有效输入立即请求；`submit` 仅 Enter / 按钮提交。其他值为配置错误 |
| `scopeId` / `revision` | `str = ""` / `int = 0` | 请求所属范围与修订号，随载荷回传 |
| `disabled` | `bool = false` | 禁止输入、提交、清空与请求 |
| `status` | `str = "idle"` | `idle` / `loading` / `ready` / `error`；其他值为配置错误 |
| `resultCount` / `errorMessage` / `statusText` | `int = -1` / `str = ""` / `str = ""` | 结果摘要；计数 `< 0` 表示未知，`statusText` 非空时取代计数 |
| `groups`（FilterBar） | `List = []` | `[{id, label, options: [{id, label, disabled?}]}]` |
| `filters`（FilterBar） | `str = "{}"` | 组 ID → 选项 ID 的受控 JSON 对象文本；缺组或空串表示「全部」 |
| `showReset` / `resetLabel` / `titleSuffix` / `showGroupLabels`（FilterBar） | `true` / `"重置"` / `""` / `true` | 重置与按钮可发现名称 |
| `label` / `searchLabel` / `searchTitle` / `clearLabel` | `str` | 可发现名称与文案 |
| `emptyLabel` / `loadingLabel` | `str = "无匹配结果"` / `"查询中…"` | 空结果与加载提示 |

- `SearchField` 发 `queryRequested(str)`：`{instanceToken, scopeId, baseRevision, seq, text, reason}`，
  `reason ∈ input|submit|clear`。
- `FilterBar` 发 `criteriaRequested(str)`：`{instanceToken, scopeId, baseRevision, seq, text, reason, filters}`，
  `reason ∈ input|submit|clear|filter|reset`，`filters` 为完整映射对象。
- `error(str)`：`{code, message}`，只在配置签名变化时通知一次，同时以可见文本 `search-filter: …`
  呈现并锁定全部修改路径。码表：`invalid-mode`、`invalid-status`、`invalid-groups`、
  `missing-group-id`、`duplicate-group-id`、`missing-group-label`、`empty-group-options`、
  `invalid-option`、`duplicate-option-id`、`invalid-filters`、`unknown-filter-group`、
  `unknown-filter-option`。组 ID 与组内选项 ID 重复或受控筛选引用未知组 / 选项时阻止歧义请求。

## 派生语义（双端一致）

- 任一动作最多一条请求；同值、重复 input/change 零新增。Enter 与「搜索」按钮走同一提交函数。
- 清空（×）在两种模式下都立即提交空文本。FilterBar 清空保留其他筛选，重置清空全部；
  全部已空时重置零新增。
- 显式模式：更改筛选使用已确认文本 `value`，未提交草稿保留。调用方的普通筛选 / 结果回传
  不能冲掉草稿；外部替换 `value`、换 `scopeId` 或重置才重基线。未决请求被应用拒绝
  （`value` 或 `revision` 已变而未接受已请求内容）时旧请求作废且不重放。
- 相同 revision 下若影响动作的受控内容变化，递增 `action_epoch`，携带旧代次的动作被丢弃。
  本实例已发请求的正常确认写回不递增 `action_epoch`。
- 输入法组合：原生 iced 输入只在 IME Commit 触发输入事件（Preedit 不触发）；Vue 由
  `oncompositionstart` / `oncompositionend` 守卫。组合未完成只更新草稿、零请求，结束后按模式处理。
- `instanceToken` 在首次同步时生成，重绘稳定，卸载重建不复用；`seq` 每条请求递增。
- 错误、焦点、禁用和等待态以可见文字与禁用控件呈现，可由界面及工具发现。

## 消费方式与依赖闭包

三件套缺一不可：消费方 `pac.at` 的 `dep search_filter { path: … }`、widget 内
`use { package: search_filter from "…" }`、受控回路 `请求 → 核对 scopeId/baseRevision →
写回 + 修订递增 → 传回`。移根时整目录复制到第二绝对根并保持字节一致；缺依赖在 strict
生成下具名失败。

## 真实消费者（SD-02）

- `examples/ui/027-file-manager`：`SearchField`（live）→ `SearchQuery` 按 `collection_request_token`
  校验目录、修订与实例后接给原 `SetSearch`，保留目录、视图模式与权限。
- `packages/asset-browser`：`FilterBar`（submit）→ `Criteria` 适配回 091 冻结的 `queryRequested`
  形状，保留 `folderId` / `pageSize`，文本或类型实际变化回 `page=1`。可观察面沿用 091：
  placeholder「搜索资源…」、title「执行搜索」「全部类型 / 图片类型 / 文件类型」。依赖闭包为
  asset-browser + tree-view + pagination + image-viewer + collection-view + search-filter。

## 交付门（SD-02）

- tools 门：live / submit 对照、去重、清空、禁用、旧动作、外部替换与换 scope、草稿保留、
  完整筛选映射、具名配置错误、多实例身份、原生 IME 桥、移根闭包与缺依赖、双端生成。
- Windows native VM：`auto run -r vm` 真窗口 + MCP 普通操作，覆盖独立示例、027 真实目录、
  asset-picker 真实资源库、负控、退出与重开、420×560 浅 / 深截图。
- Windows Vue：生成 + `vite build --mode development` + Playwright Chromium，同一示例矩阵，
  含真实 DOM 组合事件序列；027 与 asset-picker 用例为原生专用，记 not_run。
- Linux native / Linux Vue：无 runner 环境记 not_run；Vue 浏览器 MCP 驱动无提供方配置时记 not_run。

## 已知边界（v1）

- 原生 VM 的 MCP 键盘工具不把 Escape 作为作用域键路由；本组件无 Esc 合同。
- 产品门中带 Rust 后端的消费者以 `--server vm` 加隔离端口启动，避免在计时用例内触发 cargo 构建。
