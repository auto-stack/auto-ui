# PLAN-130 决策记录（T-01 … T-06）

工作树 `D:/autostack/.wt/ui-130/auto-ui`，分支 `codex/ui-130-font-picker`，
基线 `e9d4212a`。依赖（只读 detached 同组树）：auto-lang `c7261b5334`、
auto-down `456c86a`、auto-web `5d97406`。执行日期 2026-12-02。

## 工具与命令

| 项 | 值 |
|---|---|
| `auto` CLI | `D:/autostack/auto-man/target/debug/auto.exe` |
| `auto-ui-tool` | `D:/autostack/plan-artifacts/plan-130/target/debug/auto-ui-tool.exe`（隔离 target 的 debug 构建） |
| Rust 测试 target | `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-130/target`（隔离） |
| tools 门 | `cargo nextest run -p auto-ui-tools --test font_picker_component` |
| native 产品门 | `python tests/product/verify_font_picker.py --auto-bin … --ui-tool-bin … --out-dir … --backend native --case <c> [--prepare]` |
| vue 产品门 | 同上 `--backend vue`（`--prepare`：`auto gen -p` + `pnpm install --prefer-offline` + `vite build --mode development`） |

## T-01 接缝核验结论

### 1. 原生字体族只有 generic 三档，动态族名无可达路径（缺口）

- `crates/auto-ui-compiler/src/style/class.rs:1124-1126` 只解析 `font-serif` /
  `font-sans` / `font-mono` 三个静态类；任意 `font-[Georgia]` 与裸 CSS
  `font-family:` 都被 `StyleParser::parse` 静默丢弃。
- `crates/auto-ui-runtime/src/ui/style_iced_adapter.rs:1012-1020` 把三档映射为
  `IcedStyle.font_family = Some("serif"|"sans"|"mono")`；
  `crates/auto-ui-runtime/src/ui/iced/renderer/projection.rs` 三处臂
  （`SelectableText` / `Rich` / `text`）只做
  `match family { "serif" => Serif, "mono" => Monospace, _ => SansSerif }`，
  **从不构造 `Family::Name`**。
- `AuraPropValue::StyleBinding`（`style_obj:`）在 `aura_view_builder` 全部返回
  `None`（`props.rs:163/230/274/345`、`tracked.rs:3924`）——Vue 端能用，VM 端不可达。
- 结论：**模板局部动态字体绑定在原生侧缺失**，这是本计划要补的最小通用接缝。

### 2. Vue 侧已有内联样式通道，但组件文本没有字体入口

`style_obj` 在语法层可用（`ui_gen/vue/tags.rs:377-392` 投影为 `:style`），但：
- 它不是任何元素**声明过的** prop（`schema/aura.at` 无 `style_obj`），生成期会报
  S001 drift；
- 原生 `aura_view_builder` 完全不消费 `StyleBinding`（`props.rs`/`tracked.rs` 返回 `None`），
  所以 Vue 能显示、VM 不能，属于双端分叉而不是可复用接缝；
- `text` / `label` 在生成器里走 **shadcn typography 臂**
  （`ui_gen/vue/shadcn_attrs.rs:959-1001`），不经过通用元素属性循环，即使补 `style_obj`
  也不会被发射。

结论：如果把字体预览建在 `style_obj` 上，双端必有一端失效。改用一等 `fontFamily` prop。

### 3. 最小通用接缝（T-02 实施的共享改动）

| 位置 | 改动 |
|---|---|
| `auto-ui-compiler/schema/aura.at` | `text` / `label` 声明 `fontFamily`（`union:string,state_ref`） |
| `ui_gen/vue/shadcn_attrs.rs` | typography 臂新增 `push_font_family`：发射 `:style="'font-family:' + (expr)"`（已有动态 `:style` 时按 CSS 文本拼接） |
| `auto-ui-compiler/src/style/class.rs` | 新增 `StyleClass::FontFamily(String)`（`font-serif/sans/mono` 保持原义） |
| `aura_view_builder/props.rs` | 新增 `merge_text_font_family`：把 `fontFamily` prop 求值后追加 `StyleClass::FontFamily` |
| `aura_view_builder/tags_controls.rs` / `tracked.rs` | 文本落样式时调用该合并（`font-family` 同时进入按钮标签白名单） |
| `style_iced_adapter.rs` | `IcedStyle` 增 `is_code_mono`；`FontFamily(_)` 写入 `font_family` 并清 `is_code_mono` |
| `iced/renderer/projection.rs` | 新增 `resolve_iced_font_family`：按 CSS 栈顺序取第一个存在于 cosmic-text fontdb 的族，generic 关键字映射到 iced generic；`font-mono` 专属的 syntect 代码高亮改看 `is_code_mono` |
| `desktop_protocol/coverage.rs`、`rq_probe/style_class_families.rs`、`plan449_style_parity_tests.rs` | 新变体的穷尽匹配补齐 |

取舍说明：

- **不改 schema 之外的第二套通道**：`fontFamily` 就是文本的字体入口，Vue 发射内联样式、
  原生解析同一字符串，双端语义同源；`style_obj` 不再承担字体职责。
- **`Family::Name` 泄漏治理**：`resolve_iced_font_family` 用进程级 intern 表
  （上限 512 项）把动态族名转成 `&'static str`。
- **fontdb 探测**：按 `faces().count()` 缓存族名集合，未命中时按 CSS 栈继续尝试下一个候选，
  最后回落 generic。
- **代码高亮不回归**：`font-mono` 文本的 syntect 高亮仍是唯一触发条件；显式
  `fontFamily: "Consolas"` 只换字体，不劫持成代码块（`is_code_mono == false`）。

### 3.1 实现期发现的双端差异（已修）

- Vue 缺失字段读成 `"undefined"` 字面量，VM 抛错被 catch 成 `""`：`fp_str_field` 统一折叠
  `undefined`/`null`/`nil`，否则 Vue 上每条记录都被当成"未知 previewKey：undefined"。
- `text` 不能用 `text (...)` 写位置参数（`(` 是 props 列表）；条件文案用 computed 字段承载。
- List prop 在 `computed` 里 `.len()` 为 0（prop 是 VmRef）：目录空态与行数改为 Sync 内缓存。
- 逐字段 `stringify`+`parse` 让 50 ms Tick 每轮 park（约 27k 步）：改为直接成员访问，
  并按 `catalog|query|active` 签名缓存已建行，空闲帧只算一次签名。

### 4. 键盘、焦点与 IME 接缝（复用既有能力，无需新机制）

- `input`：`onkeydown.up` / `onkeydown.down` → `View::Input.navigation`
  （`tags_controls.rs:693-699`，iced 补丁 `text_input.rs:1065-1079` 在 preedit 非空时
  不派发）；`onenter` → `on_submit`（同处，preedit 守卫在 `:1080-1089`）。
  Vue 侧 `@keydown.up/down` 与 `@keyup.enter`（`isComposing` 守卫）。
- 候选 `button`：`onkeydown.{up,down,enter,escape}.self.prevent` 双端可达
  （`tags_controls.rs:523-539` → `FocusTarget` / `scoped_key_name`；
  Vue `shadcn_attrs.rs:4672-4688`）。
- **原生 `input` 不接 `onkeydown.escape`**（`tags_controls.rs` 只匹配 `up|down`），
  所以 FontPicker 的 Escape 同时绑在搜索框（Vue 生效）与候选按钮/取消按钮
  （双端生效），并在 `Cancel` 上做无候选时的兜底。产品门据此对原生 Escape
  记 not_run（与 PLAN-129/128 同口径）。
- 原生 MCP 键盘工具不路由 Escape（PLAN-128 实测），Vue 侧用真实 DOM 键盘验证。

### 5. 固定验收字体（T-01 核定的实际资源）

| 角色 | 字体 | 身份 | 双端可用性 |
|---|---|---|---|
| 正例 A（内置无衬线） | Inter | 仓内 `crates/auto-ui-runtime/src/ui/iced/assets/Inter-Regular.ttf`，sha256 `40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82`，OFL 1.1（`INTER-OFL.txt`） | 原生 `include_bytes!` + `Family::Name("Inter")`（`style_widgets.rs:719-735`）；Vue 生成物写 `public/fonts/` 并声明 `@font-face`（`auto-ui-tools/src/vue.rs:2877-2895`） |
| 正例 B（系统衬线） | Georgia | `C:/Windows/Fonts/georgia.ttf`，sha256 `38dffcaf1fac89492f7c56c600a14daf36ae42f7c21985cd4134ae113124a58f` | 原生经 fontdb 解析；Vue 走系统字体（`font_stack("serif")` 首个具名字体） |
| 正例 C（系统等宽） | Consolas | `C:/Windows/Fonts/consola.ttf`，sha256 `cf00b507b3286870cc5064ebd0633c303f70b491a4af25eec2d32df413db0179` | 同上；等宽进距使「预览确实是目标字体」可观察 |

三者外形显著不同（无衬线 / 衬线 / 等宽），足以区分「真的换了字体」与「回退到默认」。
系统字体集合按平台不同：Linux 以 `DejaVu Serif` / `DejaVu Sans Mono` 作同角色，
字体可用集合在每格 `report.json` 的 `font_family` 中记录（缺失记 not_run）。

**负例**（不需要额外字体文件）：`state: "unavailable"`、`state: "loading"`、
未知 `previewKey`、重复/空 `id`、拉丁目标字体 + 中文样本文本（回退提示）。

### 6. Reader 适配映射（只读核验）

| Reader 现有 | FontPicker 映射 | 归属 |
|---|---|---|
| `GET /api/library/fonts` → `{font_id, name, file, ext, size, added_at}`（`src/back/library.at:2874-2902`） | 应用侧 `fonts[]` 的 `id = font_id`、`label = name`，`family`/`sourceLabel`/`state` 由应用补足 | 应用 |
| `FontPick(fid)` → `pf_font_family = "custom:" + fid`，再点一次回 `serif`（`src/front/pages/reading_page.at:5129-5159`） | FontPicker 只发 `fontId = fid`；`custom:` 前缀与「再点回退」由应用实现（`examples/reading-settings-fonts`） | 应用 |
| `FontRemove(fid)`，若移除当前项则回落 `serif` 并重存 | 组件不触达删除；移除后目录 `state` 变 `unavailable`，应用把 `font_family` 回落默认族 | 应用 |
| `POST /api/library/prefs/reading/set`（`values_json {font_family: …}`） | 示例用 `persisted` 字段读回同一语义；真实持久化仍在 Reader | 应用 |
| `PrefFontImport` + `FileDialog` + `ImportFontFiles` | 组件不含导入；FontPicker 只消费「已授权可用」的目录项 | `FileDialog` / Reader 计划 |
| 默认族按钮 serif/sans/mono（`PrefEnum("font_family", …)`） | 作为目录中的默认族条目（`id = serif|sans|mono`），选中即发同名 `fontId` | 应用 |

真实产品迁移（把 Reader 的字体面板换成 FontPicker）归 Reader 自己的计划；
本计划交付可运行示例、适配说明与逐项对照，不修改 auto-reader。

## 实现选择（普通选择，记录备查）

- **`Sync` 就地同步**：每个处理器入口先同步外部 props（身份、配置、基线、目录签名），
  不等 50 ms Tick（PLAN-128/129 同款教训）。
- **目录签名包含内容**：`custom:` 之外，`previewKey`/`family`/`state`/`errorMessage`/
  `cjkSupported` 共同进入签名，所以「相同 revision 下撤权」会推进 `action_epoch`
  并要求重新预览，旧确认动作被丢弃。
- **正常确认写回不递增 epoch**：应用把 `selectedId` 写回时（`sel_changed` 且等于
  `requested_id`）视为自己请求的 ACK，不加 epoch，避免 50 ms 内连续操作被误判为旧动作。
- **视图缓存**：`rows_cache` 与预览快照在 `Sync` 内刷新，避免 VM 每帧重扫目录
  （搜索输入触发一次 `Sync` 即可）。
- **`font_picker_util.at` 纯函数**：目录校验、签名、过滤行、键步进、回退提示全部下沉，
  组件只做状态机；`resolvedKeys` 顶层键扫描不依赖动态属性索引（VM 轨限制）。
- **受控预览**：`preview_css_family` 只在「活跃候选当前可见且可预览」时非空，
  所以搜索把候选过滤掉后预览立即失效，不会残留旧字体。
- **窄窗**：`layout: "narrow"` 时按列表 → 预览 → 操作栏顺序排列（参考图 Example 2）。

## 平台边界与 not_run

- Linux native VM / Linux Vue：本机无 runner，记 not_run（AC-04 的 Linux 两轨保持开放）。
- Vue 浏览器 MCP 驱动：无提供方配置，记 not_run；Playwright 驱动完成同一矩阵。
- 原生 Escape：`input` 不接 `onkeydown.escape`，原生轨的 Escape 用例记 not_run
  （Vue 轨用真实 DOM 键盘验证）。
- 系统字体集合按平台不同：Linux 以 DejaVu 族作同角色夹具，逐格记录实际族名。

## T-01 之后的下一可执行任务

T-02 实现正式组件模型（`packages/font-picker/`），随后 T-03 接入视图与示例。