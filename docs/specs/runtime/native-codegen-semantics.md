# Native component generation semantics

Status: current contract, auto-ui/PLAN-060.

For a supported typed native array whose element implements Clone and Default,
an indexed read uses the generated `__at_idx` helper. A negative index or an
index outside the array returns the element's Default; an in-range read returns
the selected element. Empty arrays follow the same rule. The returned owned
element can participate in a subsequent field projection. Existing JSON Value
array access keeps its established `at_owned`/`get_owned` path.

The same safe read applies before a null-coalescing field projection, including
local, model and store vectors. The typed receiver stays intact; nested JSON
paths use the JSON helpers with one field per owned lookup. Negative JSON
indices convert through a signed integer before the helper's unsigned index.
Missing fields, empty arrays and invalid indices select the coalescing default.
The receiver and each index expression are evaluated once.

This rule does not add language types or promise that arbitrary Rust types are
representable by the generator. The generated program must still compile for
its selected element type; a successful build of Calendar is one consumer
case, not proof of every possible type or application.

Generated native route components retain the existing per-app store ownership
described in [component and store instances](component-and-store-instances.md).
Page Init uses the owning root's child-message wrapper so its store updates
survive the next view. A root with no local timer forwards only the active
outlet page's existing single timer and wraps its message. Local timer
precedence and the first-timer-per-component boundary remain unchanged.

Generated frontend freshness includes the tool's front-layout version. Runtime
SDK changes still require Cargo dependency checking and a rebuilt application;
an old published executable is not evidence for a changed SDK. Consumer receipts
bind the selected roots/tool, generated inputs, workspace lock and target root,
and must match published and Cargo executable hashes. A failed generation or
build cannot be replaced by a successful stale executable.

Verification includes generator index/route tests, tools' generated merged
backend regressions, the six native application build gate, and the actual
Calendar/Notes/Todo/Blog consumer receipts. Their individual scope and source
revisions remain part of the evidence.

Native `Http.post`, `Http.get` and `Http.get_json` use the backend profile
selected for that generated app. Root-relative paths resolve against its baked
base; absolute URLs retain their origin. The resolver does not modify the host
environment. The generated base and the `profile/http-base` receipt input come
from the same selected configuration; changing it invalidates artifact reuse.
Applications using this HTTP facade still require their real backend service;
API entity structs alone do not embed that service.

The facade preserves JSON response bodies, including API error responses.
Transport failure is reported through the existing UI catch path with a static
diagnostic that contains no request URL, token or body. Declared String state
targets retain JSON string identities rather than applying the field-name
integer heuristic. Integer state reads convert the original JSON value once;
already composed string expressions retain their existing string path.

Native child input handlers retain calls to declared `msg` callback props.
Emissions belong to that child instance and are consumed in call order after
child dispatch and store writeback, through the parent's declared message
binding. Parameters are checked against that message's payload types and
arity; failures use static diagnostics. Unbound optional callbacks are consumed
without dispatch. Subsequent views and inputs do not replay consumed events.
The existing per-component child-instance model remains: conflicting bindings
for one child type and bindings with fixed arguments are rejected during
generated compilation. This rule covers normal child message dispatch, not a
new callback protocol for constructor execution.

String concatenation of known JSON reads converts the original value with the
existing string shim. Field-name integer guesses cannot turn an opaque intent
key into zero. Pushing a known JSON read into a dynamic Value collection retains
the original object/array/scalar shape. Typed string/record and numeric contexts
keep their declared types, and indexed JSON reads retain safe array indexing.

Native frontend receipts also cover the content and file set of the selected
local backend source directory: `src/back` takes precedence over `back`, as in
the local API parser. Backend-only edits, additions and removals require code
regeneration; backend input read failures stop receipt publication. This local
input rule does not extend the separate external backend-project resolver.

The merged backend's wide-integer `find_from` adapter delegates to the current
SDK without narrowing. Search results and starts use its UTF-8 byte-offset
contract (PLAN-956), including forward clamping inside a character, negative
starts treated as zero, and starts beyond the input returning -1. The former
character-offset compatibility adapter is retired with the updated SDK.

### 普通布局样式的滚动转换（PLAN-060 r6）

原生Rust生成的普通row/col在求值实际样式后，将overflow-y-auto/overflow-auto转换为真正的Y轴Scrollable。动态样式同样只求值一次，转换不重放组件消息。无overflow、overflow-hidden与显式scroll保持原有结构；显式scroll不重复包装。背景、边框、圆角等视口视觉与内容布局的拆分复用VM的同一实现，原有列/行子项、间距、padding和点击回调保留。该规则不声称其他尚未接入的标签支持，也不新增自动滚到底或横向滚动合同。当前原生交付身份front-layout/v15使旧v13/v14输出在正式构建时重生成（同时包含安全合并索引与主题包装层命名消息转发修复）；所建、所发布、所测的输入与产物仍按现有receipt验证。

### 原生控件属性、表单绑定与布局键事件（UI-283）

- `button`：`title` 通过既有 `\u{EE03}` 提示协议附着于 `View::Button.label` 并保留可见正文/图标内容；`disabled` 接受布尔表达式，禁用时同时阻断左键 `on_press`、右键 `mouse_area` 与 `extract_handler_from_view` 派发，恢复后单次输入只派发一次。
- `select`：`value` 通过 `View::selected_value` 按选项值匹配选中项（显式 `selected` 优先）；缺少静态 `options` 数组时收集静态或动态 `for`/`if` `<option>` 子节点的值。
- `input`：仅当字面量 `"type": "checkbox"` 时路由至 `View::Checkbox` 分支，`onclick`/`onClick`/`on_click`/`onchange`/`onChange` 均映射到 `on_toggle`，单级 `.field`/`self.field` 规范为 `self.<field>`；非 checkbox 的 `input` 使用 `checked` 继续由 PLAN-027 显式拒绝。
- `div (text: ...)`：在 `div` 降层为 `col` 时将 `text` 属性转为首个 `View::text(...)` 子节点并从属性链跳过；裸 `col (text: ...)` 及未知属性继续由 PLAN-027 显式拒绝。
- `col`/`div` 的 `onkeydown.*`：严格校验修饰键（`ctrl`/`alt`/`shift`）及受支持导航键名（`up`/`down`/`home`/`end`/`pageup`/`pagedown`/`shift.up`/`shift.down`），剥离 Vue 事件修饰符（`.prevent`/`.stop` 等）后包装为 `View::FocusTarget`。派发时先交由子控件处理并在 `shell.is_event_captured()` 时跳过，避免抢占输入框或弹框，修饰键精确区分（`shift.up` 不触发 `up`）。既有 `terminal` 快捷键与 `onfrobnicate` / 非法键名的 PLAN-027 拒绝边界保持不变。


