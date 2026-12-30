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

### 原生多 Store 字段定型与值绑定转换（UI-284）

- **按别名限域的 Store 字段定型**：`ast_expr_is_string` 判定 `self.<alias>.<field>` / `.<alias>.<field>` 时经 `store_field_rust_type_in(store_alias, field)` 严格查对应 store 类型表，避免多 Store 同名异型字段按 `HashMap` 遍历序误判。
- **事件实参 `if` 分支**：`convert_param_value_access` 通过 `rewrite_if_event_arg` 改写 `if <cond> { <then> } else { <else> }` 中的 `Value` 字段/索引访问，在目标载荷为 `String` 时为字符串字面量分支补 `.to_string()`，并在 `format!("{}.clone()", param)` 路径排除含空格的复合表达式。
- **安全布尔与索引转换**：`checkbox` 的 `checked:` 对 `Expr::Index` 使用 `usize::try_from(...).ok().and_then(|__i| (...).get(__i)).is_some_and(auto_host_runtime::a2r_std::json::truthy)`（负数/越界返回 `false`、单次求值），对 `Value` 变量的 `Expr::Dot` 使用 `json::truthy`；`convert_condition` 跳过后接 `.len()` 的 `Value` 字段避免包裹 `truthy`；`Expr::Index` 在 `String` 键下改用 `.as_str()` 索引而非 `as usize`。
- **字符串、嵌套循环与 `is_null` 转换**：支持 `to_lower`/`to_upper`/`to_str` 别名与 `Value` 接收者上的 `contains`/`starts_with`/`ends_with`/`sub`/`is_null`；`item == nil` 对 `Value` 接收者使用原始括号链 `.is_null()`；嵌套 `for m in g.members` 将内层循环变量登记为 `value_loop_vars` 并走 `.as_array().into_iter().flatten()`；`rhs_is_bool_call` 防止将返回 `bool` 的字符串谓词误包进 `json::truthy`；`View::select` 的字面量 `style`/`class` 包装为 `View::col().style(...).child(...).build()`（动态样式表达式暂待后续支持）。

### 原生 Route A API 等待适配与 `native_term` 接线（UI-285，SD-01）

- **本地后端优先级与伴生模块预处理**：`parse_api_module` 与 `merged_route_a_impl` 保持 `src/back` 优先于 `back`，支持 `pub type` 伴生模块与固定点依赖解析（如 `fp_download_progress.at`）。`prepare_back_source_for_route_a` 在不修改源工程的前提下规范多行 `pub type`/`type` 记录、`List<T>`、保留字属性 `.task`（改写为 `["task"]`）及多行对象字面量。转译失败时在生成物写入 `// ⚠ route A inactive: <reason>` 可观测标记并回退至契约桩，不得静默伪造实现。
- **标量与类型化 `__auto_wait_*` 委派**：`generate_merged_api_client` 在 `api_impl` 活跃时：
  - 对参数与返回均属标量集合（`merged_scalar_rust_ty`）的端点保留 `PLAN-681 T-02` 标量 `i64` ABI（`fn <name>(...) -> <ret> { api_impl::<name>(...) }`），同时经 `merged_delegate_with_signature` 或同名别名发出 `fn __auto_wait_<name>`。
  - 对含 `pub type` 记录、`Vec<T>` 或 `List<T>` 的端点统一发出 `<name>` 与 `__auto_wait_<name>` 直接委派 `api_impl::<name>`（保留 `i32`/`i64`、`str`/`&str` 与嵌套结构转换）。
- **顺序等待与错误语义**：前端 `awaited_api_call` 将已导入 API 的 `.wait` 降为单次 `__auto_wait_<name>(...)` 调用，参数按原顺序各求值一次；同名非 API 本地函数保留原调用。非 API `.wait` 接收者与未知属性继续保留 `PLAN-027` 显式诊断。缺失 `AUTO_GET_DAEMON` 等运行时依赖时透传原始错误（如 `{"ok":false,"error":"service_unconfigured","message":""}`），禁止默认成功或改走其他后端。
- **`Term.engine_*` 与宿主工具边界**：`api_impl` 内 `mod Term` 复用 `auto_ui_runtime::native_term::*`，按次动态读取 `process_default_terminal_host_provider()`，未注册时回退至 `TerminalUiProvider::new(auto_terminal_core::shared())`。未部署外部终端引擎动态库（`libautoterm_engine.so` / `AUTOTERM_ENGINE_DLL`）且无显式 provider 时，`engine_spawn` 失败关闭返回 `0`，无效或已释放句柄返回 `false`/`-1`/`true`/空 `Vec`。未遮蔽的 `fs.*`/`file.*`/`File.*` 降至 `auto_host_runtime::a2r_std::fs::*`（`fs.ext`/`fs.walk` 走 `native_term`，`fs_walk` 迭代遍历、跳过符号链接并限制 60,000 项）；`image.thumb` 在 A2R 为空串（Explorer 调用点由 `Env.track() == "vm"` 门控）；`process.spawn` 调用 `Command::spawn()` 启动子进程并返回 `0`（启动成功）或 `-1`（失败）。
- **生命周期与匹配臂局部隔离**：`widget.handlers` 的 `value_locals`/`value_loop_vars`/`array_locals`/`local_record_shapes`/`array_element_shapes`/`loop_var_collections`/`coalesce_receivers`/`local_api_types` 与 `widget.lifecycle` 的上述集合及 `declared_locals` 均按臂隔离保存恢复；`scan_stmts_no_union` 在登记 `for` 循环变量前保存 `value_loop_vars`/`loop_var_collections` 并递归 `Block`/`Is`/`Expr::If`；`Expr::Array` 对裸 `Expr::Ident` 元素补 `.clone()`。真实桌面独立窗/RQ 真窗、后台守护进程与终端引擎部署由各产品仓单独验收。

### 原生 A2R 发射器缺口修复与次级探针过滤（UI-287，SD-01）

- **次级 `widget App` 探针排除**：`collect_front_entry_files` 在 `front_dir/app.at` 存在时递归扫描 `front_dir` 下其余 `.at` 文件，经 `is_secondary_app_file`/`has_top_level_widget_app`（字符级词法状态机，跳过 `//` 行注释、`/* ... */` 块注释及带转义的 `"..."` 字符串，且仅匹配大括号深度 0、行首无代码前缀的顶层 `widget App`）排除辅助探针文件，避免探针 `App`/`AppMsg` 与主应用冲突；保留组件、页面、store、工具文件及无 `app.at` 的单文件工程行为。
- **`json.stringify` 与动态 JSON 绑定/返回**：`json.stringify(...)` 降层为 `serde_json::to_string(&(...)).unwrap_or_default()`（并标记为字符串表达式）；Route A `let <var>: List = auto_host_runtime::a2r_std::json::parse(...)` 按函数边界（`fn ` / `pub fn ` / `async fn ` / `pub async fn `）作用域化改写为 `Vec<serde_json::Value>`，并以括号配对匹配解包 `format!("{}{}", "", <var>[...])` 中的嵌套下标（防止跨函数泄漏）；模块函数返回 `Vec<serde_json::Value>` 时自动将返回数组字面量元素包装为 `serde_json::json!(...)`；`StoreKind::Let`、`StoreKind::Var` 与状态字段 `Op::Asn` 对 `List`/`Vec<...>` 目标的 `json::parse(...)` 补 `.as_array().cloned().unwrap_or_default()`；`Type::Bool` 初始化与 `bare_fn_sig` `bool` 参数对 `Value` 实参（含 `active_value_locals`）采用 `json::truthy`；`value_field_access` 纳入 `total` 为 `i32`；`View::text_styled` 对非字符串字面量表达式走 `format!`；比较运算符先排除 `__at_idx(` 外层表达式再判断是否已转 `i32`，避免重复包裹 `__at_num` 或误跳过索引读取。
- **容器 `onfocus`、输入提交与 `Tick` 守卫**：`col`/`div` 的 `onfocus`/`onFocus`/`on_focus` 接入 `View::FocusTarget.on_focus`（可独立存在或与 `onkeydown` 共用同一 `FocusTarget`）；`input` 的 `onenter`/`onsubmit` 走 `handler_to_rust_direct_msg` 以保留带参消息载荷；`.to_codepoint()` 在 `int`/unknown 接收者类型上做恒等降层（覆盖 `char_at(...).to_codepoint()`）；`Tick` 仅在 `running` 声明为 `bool` 时生成 `if self.running {`。
- **引用循环、作用域隔离与值语义**：`Stmt::For` 按作用域追踪 `active_ref_loop_vars` 与 `active_loop_var_collections`（`RefCell`），`normalize_eq_neq_compare` 为 `&String` 引用循环变量与嵌套 API 结构字段补 `.as_str()`；`tg != t` 改写仅在 `tg` 属 `value_loop_vars` 时生效；`active_str_list_locals`、`active_value_locals`、`active_ref_loop_vars` 与 `active_loop_var_collections` 在 `widget.handlers` 臂、`widget.lifecycle` 臂及 `generate_handler_body` 入口/出口均清空隔离，并在局部重绑定时移除陈旧登记；`StoreKind::Let` 裸 `str` 标识符与 `Expr::If` `then_body`/`else_body` 对非 `Copy` 的 `self.<field>` 对称补 `.clone()`。

### 原生 A2R 大对象映射、数组局部解包与空数组返回（UI-288，SD-01）

- **大对象字面量（`>16` 键）**：`emit_json_object_expr` 对键数 `≤16` 的 `Expr::Object` 保持 `serde_json::json!({...})`；键数 `>16` 时改发 `serde_json::Value::Object({ let mut __m = serde_json::Map::with_capacity(n); __m.insert(<key>, <val>); ... __m })`（宏展开深度为 O(1)，外层前缀 `serde_json::Value::Object(` 兼容嵌套在 `serde_json::json!(...)` 内，并统一支持 `NamedKey`/`IntKey`/`BoolKey`/`StrKey`），避免触发 `rustc` 默认 `#![recursion_limit = "128"]`。
- **`Op::Asn` 动态数组解包与 `array_locals` 联合保护**：`collect_pushed_locals`（遍历 `Stmt::If`/`For`/`Is`/`Block`/`Try` 及 `Expr::If`/`Block`）收集调用过 `.push(...)` 的局部数组变量，使其即使后续被赋值为 `Value` 索引（如 `sorted_idxs = pk_res[1]`）也不并入 `value_locals`（保持 `let mut xs = vec![];` 初始式，同时保留 PLAN-052 未调用 `.push` 的 `var m = []` Value 联合）；目标为 `Vec<...>` 状态字段时对 `json::parse(` 补 `.as_array().cloned().unwrap_or_default()`，目标为 `Vec<serde_json::Value>` 状态字段或未标记 `str_list` 且不在 `value_locals` 中的局部 `array_locals` 时，对 `Value` 索引表达式（`Expr::Index` 且 `expr_is_value_typed`）补 `.as_array().cloned().unwrap_or_default()`，避免误包返回 `Vec` 的函数结果局部（如 `cs = build_crumbs(...)`）或破坏 `var m = []` Value 联合。
- **`Vec<serde_json::Value>` 字面量空子数组定型**：在 `Stmt::Return`（`current_fn_returns_value_vec` 为真）与 `Op::Asn`（`ty == "Vec<serde_json::Value>"`）中，空子数组 `[]` 显式发射为 `serde_json::Value::Array(Vec::new())`，非空子数组走 `serde_json::json!(<ast_expr_to_json_value>)`，已有 `serde_json::json!(` / `serde_json::Value::` 前缀的元素不重复包裹，消除 `serde_json::json!(vec![])` 的 `E0282`。
- **`Stmt::For` 按需 `.iter_mut()`**：对 `Value` 集合循环，仅当 `stmts_mutate_var`（遍历 `Stmt::If`/`Stmt::For`（跳过同名遮蔽内层循环）/`Stmt::Is`/`Stmt::Block`/`Stmt::Try` 及 `Expr::If`/`Expr::Block`）在循环体内检测到对循环变量的赋值（直接/字段/索引）或集合变异方法（`push`/`pop`/`clear`/`remove`/`insert`/`sort`）时发射 `.iter_mut()`；只读循环发射 `.iter()`，避免对不可变 `let` 集合（如 `let dl List = p15_split(...)`）触发 `E0596`。



### 原生组件事件的 AACE 受检实参（UI-291，SD-01）

依据 [PLAN-291](../../plans/archive/291-m4-aace-component-event-arguments.md) 与语言仓 PLAN-1450 的 `M4CE/1` 协议。适用于 `auto-ui-compiler` 的 `RustGenerator` 显式启用受检事件时的原生组件事件实参；默认产品路径不变（Windows 产品保持 RACE）。

- **显式启用与默认路径**：仅当调用方经 `RustGenerator::enable_checked_events` 提供组件原文、文件名/版本/代次、预期生产方身份 `(compiler, package, checker)` 与一个 `CheckedEventSource` 时进入受检路径。未启用时发射与此前逐字一致：`convert_param_value_access` / `rewrite_if_event_arg` 继续按参数字符串推断 `Value` 字段、索引、条件分支与载荷转换（UI-284 规则原样保留）。
- **来源身份**：`auto-ui-dialect` 的 `ViewEvent.src` 记录事件处理器值在组件原文中的字节偏移（合成事件为 `None`），提取时原样进入 `AuraEvent.src`；处理器体内的 `self.Msg(…)` 发送以 `Call.pos`（闭括号偏移）定位。`ui_gen::checked_events` 据此切出发送与各实参的作者字节区间，并要求与生产方 `sends[].range/slice` 及 `args[].range/slice` 逐字节一致；区间不符、文本不符、实参数不符、该区间无受检发送或多义时拒绝（`m4.event/source-identity`），不从字符串补齐。
- **结果绑定**：`CheckedReport::from_response` 只接纳 `status=ok` 且 `request_id`、组件、代次、文件集（名称/版本/代次/字节数）与生产方身份全部回显一致的响应；`rejected` 透传生产方 `code`、`stage` 与作者区间，`failed`/`stale`、缺字段与异己响应一律拒绝。`auto-ui-tools` 的 `M4CheckedEvents` 另以发送字节重算 blake3 快照摘要并与响应 `snapshot` 比对。
- **按位发射**：闭包槽与直消息槽共用同一份受检实参。每个实参按生产方给出的绑定、成员/索引步骤、条件分支与槽类型发射：`global-var` → `self.<字段>`，`local-let` → 局部名（同名遮蔽模型字段时取局部），`field`/`index` 步骤按作者顺序追加；`str` 槽取所有权（字面量 `.to_string()`，其余 `.clone()`），数值槽的按引用循环变量解引用。载荷类型与 Rust 枚举声明不一致时拒绝（`m4.event/payload-type`）。
- **条件与求值**：条件实参发射为 Rust `if`，条件须为单个已绑定名，仅选中分支求值；实参按位置从左到右各求值一次（Rust 语义）。可用 `CheckedEventInput::eval_probe` 注入计数探针以观测求值次数，产品路径不设。
- **具名输入 `$event`**：`$event` 仅在输入/文本域事件上成立，其实值由运行时注入（变更先写当前输入文本再派发 `on_change` 所挂消息，处理器臂以 `last_input_text()` 读取），受检路径按声明的槽类型发射类型一致的占位常量，不再固定为空串；其他事件槽上的 `$event` 拒绝（`m4.event/unrepresentable`）。
- **失败即拒绝**：受检生成中任何带实参的发送未绑定受检结果（`m4.event/unchecked-send`）、无法表示（运算、调用、非字面量索引、非 `bool` 条件、未支持的类型或绑定种类）或生产方拒绝时，`generate_rust` 返回错误并携带代码、阶段与作者区间，不返回部分代码，调用方不得写出或覆盖上次有效产物，也不回退到字符串路径。视图层 `for` 循环变量在事件实参中由生产方报 `bind.unresolved` 拒绝，属已知边界。

### 原生 A2R 普通显示文字默认可选与显式禁选保留（PLAN-293，SD-03）

依据 [text-selection.md](../ui/text-selection.md)（ACS-20A）。

- **默认与快速/通用双路径一致**：`View::text`、`View::text_styled` 与 `ViewBuilderKind::Text` 默认生成 `selectable: true`；A2R 快速路径（`tag == "text"`）与非按钮叶节点（`text`/`label`/`span`/`p`/`h1`..`h6`）的带样式与无样式路径在省略 `selectable` 或显式 `selectable: true` 时保持干净输出，不额外包裹冗余调用。
- **显式 `false` 与动态绑定保留**：`RustGenerator::selectable_suffix` 对显式字面量 `selectable: false` 追加 `.with_selectable(false)`，对动态表达式（如 `selectable: .can_select`）追加 `.with_selectable(<expr>)`。`add_prop_to_builder` 接纳 `selectable` 属性并在 `.build()` 后附着 `selectable_suffix`，通过 `View::with_selectable` 递归作用于容器包装子树（如 `label (selectable: false) { text "..." }`），不丢失禁选语义且不触发未知属性拒绝门。
- **交互消息与按钮隔离不变**：带点击/事件回调的节点保留原有消息派发；`View::Button { content: Some(..), .. }` 在 Iced 投影阶段经 `disable_text_selection` 递归关闭按钮内部文本选择，防止抢占按钮点击。

<a id="plan-296-component-session-and-atomic-publish"></a>
## 显式 M6 组件跨代生成、缓存复核与原子发布（PLAN-296，2026-12-26）

在保持默认 RACE 生成结果逐字节不变与 UI-291 单次入口（`m4_aace_component_event_arguments`）完全兼容的前提下，`auto-ui-tools`（`crates/auto-ui-tools/src/{m6_component_session,m4_checked_events}.rs`）与 `auto-ui-compiler`（`crates/auto-ui-compiler/src/ui_gen/checked_events.rs`）落地会话级组件受检实参绑定、受权验证与原子发布合同：

- **先核验再查缓存与严格作者区间绑定**：`M4CheckedEvents` 与 `M6ComponentHost` 在查缓存前先核组件名、期望身份、磁盘现行身份文件（`verify_current_identity()`）、配置、前端、包、入口、连接、会话、请求号、正文代、文件清单与结果代，缓存命中仍须复核当前身份（禁止预热缓存绕过撤权或身份变更）。`CheckedReport::from_response_for_package` 强制校验 `result.component == expected.component`、半开区间非空、发送区间无重叠（`m4.event/overlapping-span`）、实参区间严格有序（`m4.event/out-of-order-span`）及单文件模块一致性（拒绝跨文件区间 `m4.event/cross-file-span`），零字符串回退且 `auto-ui-compiler` 零工具进程启动。
- **隔离暂存、全轴执行许可与原子发布**：候选代码只在独立临时目录生成（纯生成阶段 `verifications_executed = 0`），计算逐文件 SHA-256 清单与 `candidate_artifact_digest`（BLAKE3）。运行无头验证前核 PLAN-1478 `PermitOperation::ComponentVerifyProduct` 的全部十轴目标（`validate_target_against_manifest` 核 `operation`/`holder`/`impl_choice`/`connection_gen`/`session_id`/`open_gen`/`instance_id`/`source_snapshot_hash`/`published_result_gen`/`candidate_artifact_digest`）与完整 `manifest` 一致性；只读 `ResultHold`、`ComponentExecute`、外源会话或换入不同候选摘要均在执行前拒绝（0 运行、0 发布）。验证完成后经 `verify_for_publish` 与关闭会话检查（`closed_sessions` + `is_closed()/is_desynced()`）再原子替换发布目录，并在发布态更新后释放旧持有。
- **故障保旧与重开复跑**：检查失败、生成/编译/运行失败、执行前或中途中止关会话、撤权、断线或取消后迟到均保留上一版已发布清单与逐文件 SHA-256 逐字节不变并清理全部暂存目录（`active_staging_dirs = 0`）；`PublishedArtifact::reopen` 在原许可有效且磁盘产物未被新代取代时可独立复跑旧良品。
- **Spark Linux ARM64 实测证据与诚实边界**：依托 `auto-lang@692c796e74`，真实双协议 `widget Calendar`（`M5PS/1` `rules-age-component-v1` + `M4CE/1` + `RustGenerator` + 无头 `libauto_ui_runtime.rlib`）完成 `m6_aace_component_session` **8/8 PASS**（全单测 `<= 8.68s`），同步保活 UI-291 原 7 发送 `Calendar`（`m4_aace_component_event_arguments` 10/10）与 `auto-ui-compiler --lib`（1231/1231）。未验范围：真实窗口/Iced 渲染、视图层 `for` 循环变量（`M4CE/1` `bind.unresolved`）、非输入闭包槽 `$event`（`m4.event/unrepresentable`）与 Windows/Aunix（归 M8.5）。

## Windows x64 AC desktop pilot

The opt-in [AutoCalc desktop driver](../../../tools/ac-desktop/README.md)
takes the original project as a read-only input. The existing native emitter
supplies the statically compiled view, keyboard and named message routes,
theme and control types. Discard emitted Rust event implementations,
calculation helpers and computed getters before compiling this host.
AC compiles those operations ahead of time from the original modules and a
generated projection overlay. Each input message reads its text from the Iced
input slot. Cache computed results only until the next event.

Pin the matching ac.mod/1 receipt and optimized native image into the Windows
executable. Check source identity during assembly and check the image, ABI,
state size, field widths and handler signatures before dispatch. A mismatch
must fail explicitly. No application source, VM execution, compiler, sibling
DLL or fallback calculations are required at runtime. Use an independent
module image per live application root. Release its state before unloading
the image and removing its temporary directory.

Restore literal storage keys before the first Init and merge changed values
into the existing local JSON object after a successful event. Preserve
unrelated host keys. The current contract is limited to the single-root Calc
pilot, its supported scalar fields, literal storage keys, one-line computed
expressions and the tested emitter format. It does not change other backends
or select a desktop default. See `test_bindings.py`, `guest_tests.rs` and the
real-component self-check in `tools/ac-desktop`.

## Static AC desktop and A2R grouping

The [Calc pilot](../../../tools/ac-desktop/README.md) selects the static
path by default when passed an AC tool. The preceding loadable experiment
remains opt-in via `--dynamic`. The static path accepts the original project.
It derives message, field, computed, view, input and key declarations from
the Auto sources and verifies the theme package inventory. It generates
typed AutoUI builders directly. It requires neither A2R application emission
nor an existing generated Rust file. Native handlers, projections and
arithmetic come from the AC compiler. Link the verified ac.static/1 inventory
at build time. No application DLL is written or loaded at startup.

A static image can own multiple live roots. Each owns a stable address,
a runtime context, a storage version and its own projection cache. Acquire
one non-reentrant lease across each operation and its dependent reads.
Release the state and retire its context before recycling the address.
The runtime serializes these leases even across threads. A view clone
shares its original root. First dispatch and stale
clones obtain the complete app state. Ordinary dispatch reads the fields
selected by the AC bitmap in receipt order. Compare actual values before
invalidating projections whose expanded dependencies intersect the change.
A stale clone must also invalidate shared cached values. An unchanged
storage version avoids all key reads. When it advances, compare stored
values and atomically merge changed keys. Reinitialize every owned key on
root replacement, including absent ones.

For A2R, binary operators in conditional expressions and Value closures
must preserve AST grouping through the same operand rendering rules used
for ordinary expressions. In particular `(a || b) && c` must retain its
left grouping and negation must apply to the entire selected expression.
This applies before the product assembly script. The generator, static
binding and real component tests exercise these separate contracts.

### Native desktop view and event boundaries

The offline `ac-surface` command consumes the AutoUI dialect and AURA.
Each `auto.ui.surface/1` result associates its view expressions, bindings
and component signatures with source hashes. Surface generation alone
does not prove that a complete application can be linked or executed.
The static scalar host remains subject to its state and binding limits.

For native Store interoperation, `ac.store/1` contains only handlers
lowered in full to host operations. Reject unsupported handlers by default.
An explicit mixed build may keep whole handlers in the Rust host and must
list those handlers separately, including declarations without a body.
Do not count those declarations as executed handlers. Never retry part of
an operation in a second backend. Keep child events, action registration,
timers and computed expressions in the shared component implementation.

A linked static Store uses `ac.static/1` for both root and Store events.
Check module identities, host services, field names, the entire public
event set, payloads, record layouts and link hashes before building.
Initialize once per active root. Read the typed snapshot under that
root's lease. No native-host Store handler may be left behind. This
mode may still require A2R for the native repository, control helpers
and typed child components. Test destruction after edits and list reads
as well as on an empty model.

For a static editor guest check each service ID, capability, signature,
table version and suspension flag against the imported subset. Dispatch
only declared IDs. Preserve UTF-8 bytes and reject invalid argument
kinds and booleans. Retain reply bytes until the guest has copied them.
The eleven-argument frame is valid only for the scheduled anchor operation.
The editor registry uses its own keys. Independent root state alone
does not isolate two controls deliberately using the same editor key.

The synchronous entry selects inspection support in debug builds and
the production runner in release builds. The optional local inspector
remains an explicit choice. The asynchronous initialization path has
its own task runner and needs separate testing.

Table 10 extends the checked desktop catalog to 104 entries. Operations 75
and 88 use the extended frame for six and five arguments. Validate arity
before reading extra slots. A host accepts only declared operations. Its
app-local JSON dispatcher checks the API module digest and typed backend
signatures, and completes calls synchronously in process. Unknown routes,
external URLs and mismatched service indices fail without network fallback.

Retain message variants without handlers as declarations. Exclude them
from the number of executable AC dispatches. For a typed child that emits
a Store message, verify its complete payload against the owning root's
`St_` entry and forward through that root. The child receives a projected
snapshot. A child that directly assigns to shared state needs separate
lowering. The desktop adapter rejects that case.

Pass finite f32 event coordinates as bits in the i32 carrier. Preserve i64
state fields at full width and check element layout before projecting
integer, text, dynamic, object and record lists. A duplicate signature,
unknown aggregate or missing reader fails generation.

The native generator schedules multiple timer entries on the component.
Each instance retains its own elapsed time per entry. Disabled periods do
not accumulate a backlog. Supported guards are boolean literals, boolean
model and Store fields, and their negations. Reject an unrecognized guard
during static generation. Preserve the desktop pump for dialog and editor
work even when there are no application timers. A model interval represented
as subscription metadata must agree with the static value. An omitted
handler in the package receipt blocks the application link, including
omissions reachable only through initialization.

The package constructor initializes the state for each new root. If the
component has no explicit Init message, project that state before setting
up its children. When Init exists, require a zero-argument frame and
dispatch it once. A missing constructor or a handler omitted by the
compiler is a link error. Do not turn an omitted handler into an implicit
no-op.

A keyed code editor may deliver an empty change marker. Read the current
text using the key from the view before dispatching a single-string event.
Preserve a non-empty explicit argument. Reject a single marker associated
with distinct keys. For a regular input, read the renderer's input value.

The hidden AC focus queue must be a list of strings paired with a native
focus consumer. Pass its last pending target to the component. A generated
Store may contain a trailing copy of the whole typed App model. Accept it
only when each copied field has the corresponding root type and cell,
and none overrides a Store cell. Keep those mirrors synchronized after the
root projection. Reject partial matches and unrecognized extra cells.

### Native child lifetime and identity

The independent static front end (`AC_HOST_FRONT=1`) receives an ordered
list of source files. Preserve this order and the declaration order inside
each file when reproducing generated code. The `inputs` map in a surface
receipt records paths and hashes. Reading its sorted keys can reorder whole
child declarations even when every input hash matches.

Mount a child with its actual props and its parent's Store bindings before
running synchronous `setup`, `Init` and the first watch observation.
Construction of a placeholder and repeated calls to `view()` must have no
lifecycle effects. The static root runs setup in its checked AC initialization
even if the author omitted `Init`. The host must never replay that setup.

For a child with `setup` or `watch` in a `for` loop, retain a separate instance
per parent, call site and row. The innermost row uses the string value of
its explicit `key` expression. If the child declares a prop named `key`, that
argument remains a prop. Without an identity key the row follows its index.
Nested loops also include the outer indices. A stable key preserves local
state across reordering within that scope. Duplicate identities at one
site fail at runtime. Removing a row or hiding it with a loop condition
retires its instance. Reusing the key creates a new generation. Discard
messages from an earlier generation or another live root. Do not infer
persistent identity for every temporary child without lifecycle hooks.

Compare watch sources by value after initialization, message dispatch and
prop refresh. An ordinary watch takes a baseline on mount. An `.immediate`
watch also fires on that first observation. A source must resolve to a
model field, prop or computed name. Reject unknown or empty sources, an
occupied generated `AcWatchN` name, Vue setup refs and lifecycle bodies
that cannot be lowered to native statements. A watch cycle that fails to
settle in 64 passes raises a runtime error. These rules cover synchronous
work only.

For a single-Store desktop graph the generator can lend a child the
parent's current Store during a read-only view call. Use this path for
an unkeyed persistent child with no prop assignments, or a temporary
child with no extra parent field assignments. Pass ordinary iterator
items to child constructors as owned values. Preserve the existing
mount protocol for rows with lifecycle hooks. Keep the copy-and-refresh
path when props need updating on a persistent child or a keyed instance
may need replacement.

The borrowed view reads local state and props from the child. Its
conditions and chained computed getters read the same Store as the
parent, even when the child's last stored projection is stale. Retain no
borrow in the returned control tree. A standalone call to the child's
own `view()` still uses its own Store. Event forwarding, callback payloads
and writeback continue through the original instance. See
[`rust_static_front.rs`](../../../crates/auto-ui-compiler/tests/rust_static_front.rs).

For an outlet page, bind each named path segment to the matching text
prop before setup. Use the declared prop default when its segment is
absent. Reject repeated matches, required props with no matching segment
and implicit conversion of a segment to a non-text prop.

### Store partitions in the independent static front end

A root may use only a local model, a single Store or several Stores. Keep
the existing single-Store schema and `St_<message>` entries. With multiple
Stores, `native_front.stores` contains a schema and snapshot for each Store
type. Each widget's `stores` map binds local aliases to these types. The
root widget and its `static_root` must agree on that map. All projected
Stores must belong to the root directly or through Store imports. A child
alone cannot introduce an extra root partition.

The first Store import uses `store`. Subsequent imports use the final
module path component. Resolve inherited dependencies through the Store
type, including across intermediate widgets. A parent and child may import
the same two Stores in opposite orders. Bind the corresponding owners
before dispatching child `Init` and keep the projections local to the
owning root. Reject duplicate imports and conflicting aliases.

The AC package retains `st_<field>` for a unique Store field. If the
same field is declared by several Store types, each such field uses
`st_<type byte count>_<StoreType>_<field>`. The length is the UTF-8 byte
count of the type name. This key is independent of module-local aliases
and import order. Use an explicit type for cross-Store access, such as
`AuthStore.token`. In a Store handler `.token` denotes its own field.
Unresolved owner names, ambiguous implicit cross-Store access and actual
cell collisions are errors. Multi-Store events use
`St_<StoreType>_<message>`. For example, both `AuthStore.Init()` and
`FeedStore.Init()` may exist. In that case `store.Init()` is ambiguous
and must fail generation. Child calls require a matching message and
payload signature. The child bridge accepts zero arguments, combinations
of `str`, `int`, `bool` and `float`, or one matching record with an
explicit static record parameter schema. Direct child assignment to shared
fields and unknown payload types are unsupported.

See the generator regressions in
[`rust_static_init.rs`](../../../crates/auto-ui-compiler/tests/rust_static_init.rs)
and [`rust_native_stores.rs`](../../../crates/auto-ui-compiler/tests/rust_native_stores.rs).

### Desktop record messages and state

The typed root event path accepts a single record argument when the AC
receipt supplies a matching record_param and a (root, pointer, length)
call frame. Pack scalars in little-endian order and strings as a byte
length followed by UTF-8. Lists start with an element count. A list item
can be a supported scalar, a string, or a flat record. Walk the declared
member order regardless of the source map order. Reject missing, duplicate
and unknown members, extra nesting and incompatible scalar widths before
calling the handler. The named string action protocol accepts a string
parameter only. A record containing a string is still a typed message.

Read a record state cell through its serialized record_entry. Its
record_size fixed bytes use offsets, followed by length-prefixed strings.
Do not copy pointer-bearing fields from the raw cell into the view.
Static record arguments require the collection runtime even in a model
containing only integers. Declare record-owned text with Str. The generated
state observer clones a resource-owning record before returning the
value. This includes a record declared first in the model. Authored
functions retain the normal ownership rules. Nested record projection
still requires a serialized record entry and a supported field layout.

On the AC desktop path the record description may contain nested nominal
records with int, bool and Str leaves. Walk the paths in declaration order.
State offsets refer to the outer record. Read text from the serialized tail
and validate its bounds and encoding before updating the root. Check the
exact set of keys at every level when sending a message. This support does
not change the element types allowed inside lists.

An explicit str() or to_str() on a dynamic JSON member in generated Rust
must convert the original JSON value once. Read the member before any
inferred text conversion so numeric and boolean values keep their contents.

### Window close requests

For a wrapped Iced application, route a native close request to the root
as CloseRequest before teardown. A root that handles this event controls
when to exit, so a pending save prompt can keep the window open. When no
handler accepts the event, close the requesting window. Apply this policy
to both fixed and dynamic titles.

### Service calls and host builds

A nested service call can read a caller slot while its caller is suspended.
Use independent values on mutation and return. A service must never retain
a reference past the request. File reads, writes and existence checks
remain observable for each call. Record new mutating intrinsics in the
receiver check. The desktop build keeps every overload or alias required
by the checked imports. Unrecognized dispatch patterns remain available.

The optional `--compact-host` flag selects Rust size optimization with one
code generation unit for host glue. Static AC objects, service compilation
and the SDK retain their configured profiles.

### Suspended desktop reads

An HTTP-only desktop root without an existing timer can opt individual
deterministic, read-only events into --async-read. During one event the
native state transaction may issue a single GET. Capture the owned URI,
return pending and let AC roll back this attempt. A pending attempt must
not advance the projection version or publish intermediate fields. When
a response arrives, verify the ticket and starting revision before
re-entering the event on the UI thread. Supply that response only at
sequence 1 with the same service and complete URI. Reject other calls.
Never send a second request on replay. Keep the root and its frames on
the UI thread. Keep later root dispatches in order with their captured
arguments, and release the tick subscription when no work remains.
See the [queue and event constraints](../../../tools/ac-desktop/ASYNC_SERVICE.md).

### Optional state and arrays in record rows

An explicitly tagged optional field uses the existing zero-or-one element
accessor. The empty state projects to JSON null. Preserve zero, false and
empty text as supplied values. Reject a carrier mismatch or extra elements.
In a list of records, skip fixed collection handles. Read a nested array
only from its checked, length-prefixed serialized tail. Use the generated
type of the inner record when projecting its text into a static view.
For identical unit child messages the standalone host may share a Rust
payload type. Keep distinct parent variants and component receivers.
