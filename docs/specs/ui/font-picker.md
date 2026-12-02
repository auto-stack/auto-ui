# FontPicker — 字体选择与真实预览（docs/specs/ui/font-picker.md）

来源：PLAN-130 r1（SD-01/SD-02）。组件源 `packages/font-picker/`；最小演示
`examples/font-picker/`；真实消费者示例 `examples/reading-settings-fonts/`；
产品门 `tests/product/verify_font_picker.py`（native / vue）；tools 门
`crates/auto-ui-tools/tests/font_picker_component.rs`。

## 身份与边界（SD-01）

- 高层入口是包组件 **`FontPicker`**：同一列表完成搜索、真实字体预览与确认请求。
  内置 schema 的 `text` / `label` 等名字保持原样，本合同不占用也不改变它们。
- 应用持有字体目录、预览资源与寿命、最终选中值、导入/注册/装载/删除、权限与持久化；
  组件只持局部搜索草稿、活跃预览候选、实例身份、动作代次与请求序号。组件不发网络请求，
  不枚举系统字体，不推断「没有可用字体」以外的业务结论。
- 首版只消费调用方已授权的可用字体（宿主通用族与已解析字体资源）。系统全量枚举、
  文件导入实现、字体格式转换、跨平台同名等价与可变轴编辑不在本版。

## Props 与事件（冻结契约）

| prop | 类型 / 默认 | 语义 |
|---|---|---|
| `fonts` | `List = []` | 候选目录，记录见下 |
| `selectedId` | `str = ""` | 应用当前字体 id（受控）；空串表示未选 |
| `sampleText` | `str` | 预览样本；首行为主样本，其余为次行；空串用固定默认样本 |
| `disabled` | `bool = false` | 禁止搜索、导航、确认与取消 |
| `revision` / `scopeId` | `int = 0` / `str = ""` | 请求所属修订与场景身份，随载荷回传 |
| `label` / `placeholder` | `str` | 面板标题与搜索占位 |
| `confirmLabel` / `cancelLabel` | `str` | 操作按钮文案 |
| `resolvedKeys` | `str = "{}"` | 已授权预览资源键 → 实际字体族的 JSON 对象文本 |
| `layout` | `str = "wide"` | `wide` 左右分栏；`narrow` 列表 → 预览 → 操作栏 |
| `titleSuffix` | `str = ""` | 按钮可发现名称后缀（多实例区分） |

### fonts 记录

`{id, label, family, sourceLabel?, previewKey?, state, errorMessage?, cjkSupported?, fallbackNote?}`

- `id` 唯一非空；所有操作与消息按 `id`，不看显示名。重复 `id`、空 `id`、非法 `state`
  都是配置错误。
- `state ∈ available|loading|unavailable`；后两者显式不可预览并禁用确认。
- `previewKey` 经 `resolvedKeys` 解析为可用字体族；`family:<族名>` 形式可直接绑定族名；
  都没有时用 `family` 本身。
- `sourceLabel` 参与重复显示名的来源/族辅助区分；`cjkSupported` 声明确有中文覆盖，
  避免误报回退；`fallbackNote` 覆盖默认回退提示。

### 事件

- `selectionRequested(str)`：`{instanceToken, scopeId, baseRevision, seq, fontId}`。
- `cancelled(str)`：`{instanceToken, scopeId, baseRevision}`，撤销本地活跃候选，不修改应用字体。
- `error(str)`：`{code, message}`，配置签名变化时通知一次，同时以可见文本
  `font-picker: …` 呈现并锁定修改路径。码表：`invalid-font-record`、`empty-font-id`、
  `duplicate-font-id`、`invalid-font-state`、`invalid-resolved-keys`、`invalid-layout`。

## 派生语义（双端一致）

- 搜索按 `label` / `family` 子串匹配，ASCII `A-Z` 折叠为小写，非 ASCII 按原字符匹配；
  保持调用方提供顺序。
- 上下方向键移动活跃候选并跳过 `state != available` 的项；边界处保持最后一个可用项，
  不落到不可用项。Enter 与「使用字体」按钮走同一确认函数；Escape 与「取消」走同一取消函数。
- 浏览与焦点移动只改本地预览；应用接受并写回 `selectedId` 才改已选标记（✓）与内容字体。
  确认前复验字体仍在当前目录且可预览；同 id 重复确认零新增。
- 不可用 / 加载中 / 未知 `previewKey` 显示明确「无法预览」与原因，禁用确认，
  现有受控选中保持不变。
- 相同 `revision` 下若影响动作的实际内容（目录项字段、`resolvedKeys`、`selectedId`、
  `scopeId`、`disabled`）变化，递增 `action_epoch` 废弃旧动作并重绑预览；本实例已发请求的
  正常确认写回不递增。换 `scopeId` 或外部替换 `selectedId` 重基线（清搜索，活跃候选回到受控选中）。
- `instanceToken` 首次同步时生成，重绘稳定，卸载重建不复用；`seq` 每条请求递增。
- 样本文本含非 ASCII 且目标字体未声明 `cjkSupported` 时，预览区给出回退提示（不是失败）。

## 预览渲染缝

- 预览文本以 `style_obj: { fontFamily: <解析后的族> }` 投影：Vue 端是原生 `:style`
  绑定，浏览器按 CSS 字体栈解析；原生 VM 端由 `auto-ui-runtime` 的
  `merge_style_obj_font` 读取同一属性并转成 `StyleClass::FontFamily`，由
  `resolve_iced_font_family` 按栈顺序选第一个存在于 cosmic-text fontdb 的族，generic
  关键字回落到 iced generic family。
- `font-mono` class 仍是 iced 的 syntect 代码高亮触发条件；显式 `fontFamily` 只换字体，
  不把普通文本当代码块渲染（`IcedStyle::is_code_mono`）。
- 动态族名经进程级 intern 表（上限 512）转为 `&'static str`；fontdb 族名集合按 face
  数量缓存，避免逐帧扫描。

## 消费方式与依赖闭包

三件套缺一不可：消费方 `pac.at` 的 `dep font_picker { path: … }`、widget 内
`use { package: font_picker from "…" }`、受控回路 `请求 → 核对 scopeId/baseRevision →
写回 + 修订递增 → 传回`。移根时整目录复制到第二绝对根并保持字节一致；缺依赖在 strict
生成下具名失败。

## 真实消费者（SD-02）

- `examples/font-picker`：独立演示，覆盖内置 `Inter`、系统衬线 `Georgia`、系统等宽
  `Consolas`（经 `previewKey`）、不可用/加载中/未知键负例、撤权与恢复、重复 ID 配置错误、
  禁用、外部设置、卸载重开与浅/深窄窗截图。
- `examples/reading-settings-fonts`：Reader 字体面板等价消费。`FontPick(font_id)` →
  `custom:<font_id>`、同字体再选回 `serif`、移除/卸载当前字体回落 `serif` 并重存、
  `POST /api/library/prefs/reading/set` 的 `{font_family}` 读回语义、默认族
  `serif/sans/mono` 条目。Reader 产品迁移归 Reader 自己的计划，本合同只固定组件侧。

## 交付门（SD-02）

- tools 门：预览解析正反例（两种字体族不同、未知键具名、不可用/加载中零虚假成功、
  中文回退提示）、同名字体按 ID、键盘跳过不可用、搜索折叠、相同 revision 内容变化废弃
  旧动作、撤权后旧预览失效、重复 ID 配置错误、禁用零事件、双实例隔离、卸载重开新身份、
  移根闭包与缺依赖、双端生成、显式字体栈进入原生文本样式。
- Windows native VM：`auto run -r vm` 真窗口 + MCP 普通操作，覆盖独立示例与阅读设置示例，
  含正例字形截图哈希对比、失败负控、退出与重开、420×560 浅/深截图。
- Windows Vue：生成 + `vite build --mode development` + Playwright Chromium，用真实
  DOM 键盘（方向键/Escape）与 `getComputedStyle` 的实际 `font-family` 断言预览字体。
- Linux native VM / Linux Vue 沿路线 VMware 方案；环境或提供方缺失记 not_run 并保持
  验收开放，登记平台债务。