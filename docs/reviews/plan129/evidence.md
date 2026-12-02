# PLAN-129 证据（work 阶段，2026-12-02）

工作树 `D:/autostack/.wt/ui-129/auto-ui` @ 分支 `codex/ui-129-search-field-and-filter-bar`，
基线 `4977f40e`。原始证据（report.json、MCP 轨迹、截图、日志）在
`D:/autostack/plan-artifacts/plan-129/gate/<backend>-<case>/` 与 `plan114*.log`，合并时按规则
删除，本文件与 Plan 文件保留摘要与哈希。

工具：`auto.exe` sha256 前 16 位 `eddb2cce50fd8afe`；`auto-ui-tool.exe`（隔离 target 的
debug 构建，含本计划的编译器接缝）`b9fa261b5b990c5e`。Rust 构建一律 dev/test profile、
隔离 `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-129/target`。

## 本会话实际运行的测试

| 测试模块 / 实际范围 | 结果与执行数 | 准备/构建 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|
| `cargo nextest run -p auto-ui-tools --test search_field_and_filter_bar_component`（最终代码） | 11/11 通过 | 增量编译 6.3 s | 2.617 s | — | ≈9 s |
| 同上 `--test asset_browser_component`（PLAN-091 既有 2 例，迁移后的六包闭包） | 2/2 通过 | 复用增量产物 | 10.946 s / 24.211 s | — | ≈25 s |
| `cargo test -p auto-ui-compiler --lib -- composition_events… onenter_ime_guard…` | 2/2 通过 | 编译器增量 3 min 49 s + 9.28 s | 0.14 s | — | — |
| `cargo nextest run -p auto-ui-runtime --features ace-bridge --test plan114_widget_packages`（PLAN-114 既有 61 例，切片迁移后的 `027 app.at`） | 57/61 通过，4 例基线既有失败 | `--features ace-bridge` 构建 2 min 57 s + provider `--prep-only` | 61 例合计 ≈2 min（单例 0.17–23.1 s） | — | — |
| `verify_search_field_and_filter_bar.py --backend native`（11 例） | 11/11 通过 | 每例 `--prepare` 复制迁移副本 <2 s | 见下表（含进程/端口回收） | 用例内 | 见下表 |
| 同上 `--backend vue`（8 例 + 3 not_run） | 8/8 通过，3 not_run | 每例 `auto gen` + `pnpm install` + `vite build --mode development` 15–30 s | 见下表 | 用例内 | 见下表 |

`plan114_widget_packages` 的 4 例失败（`checked_collection_controls_keep_event_payloads_and_disabled_state`、
`checked_project_only_opens_legacy_vm_dependencies_on_the_legacy_track`、
`original_history_handlers_call_typed_widget_messages_in_order`、
`vue_names_the_unavailable_reactive_computed_view_binding`）与本计划无关：把本计划改动的
编译器源还原到 `4977f40e` 后同样 4 例失败（`plan114-baseline.log`），报错分别为
collection-view 的参数化样式调用待办、`components::vm_provider` 清单缺版本、切片生成由
预期报错变为成功、计算属性视图绑定缺运行时支持。它们是既有回归，留给其归属方。

机器占用：会话期间其他会话持续运行 cargo/rustc（峰值 21 个编译进程），另有其他开发服务器
在跑。原生与浏览器用例对启动、MCP 响应和关窗等待敏感，占峰时出现「MCP 监听未启动」
「状态等待超时」「关窗等待超时」以及 Vue 用例 60–80 s 的总耗时；下表为空闲窗口的通过记录，
被覆盖的超时报告在此如实说明。复审与合并的统一门须在空闲机执行。

## 新增用例：行为与计时（全部 ≤10 s）

### tools 门（`search_field_and_filter_bar_component.rs`，debug/test profile）

| 用例 | 行为与 oracle | 实测 |
|---|---|---|
| `live_search_requests_once_per_effective_change_and_dedups_same_text` | 一次有效输入恰一条 `{text,reason:input,scopeId,baseRevision:0,seq:1}`；重复同文本零新增；应用接受后新草稿保留并发出第 2 条（instanceToken 稳定）；清空立即一条 `reason:clear`；空值再清空零新增 | 0.118 s |
| `submit_search_waits_for_submit_blocks_disabled_and_discards_stale_action` | submit 模式输入零事件、仅草稿；Enter/按钮同一 `Submit` 提交一次，同值静默；相同 revision 下 value 被外部改动 → `action_epoch` 递增，旧代次动作被丢弃；禁用阻断输入/提交/清空 | 0.125 s |
| `external_update_and_scope_change_rebaseline_without_replaying_pending` | 未决请求被应用以 value+revision 替换 → 草稿跟随、旧请求不重放；换 scope 重基线，后续请求携带新 `scopeId` 与当前 `baseRevision` | 0.110 s |
| `filter_bar_preserves_uncommitted_draft_on_filter_and_writeback_and_emits_full_map` | 输入只写草稿；提交带 `filters:{}`；未提交草稿在点选筛选、调用方筛选写回、结果 revision 回传后均保留；筛选请求携带已确认文本；第二组带完整映射；同组重选与禁用选项零新增；同 revision 筛选变动废弃旧 `Pick`；「全部」只移除该组；清空保留其他筛选；重置清空全部 | 0.198 s |
| `filter_bar_config_errors_are_named_lock_edits_and_notify_once` | `duplicate-group-id` 具名、只通知一次、全部请求与编辑被阻断；`duplicate-option-id`、`unknown-filter-group`、`unknown-filter-option`、`invalid-mode`、`invalid-status` 逐个具名；修复后解锁 | 0.190 s |
| `two_instances_of_the_same_name_keep_independent_identity_and_drafts` | 两个同名 SearchField 的 instanceToken 不同；只在一个实例输入，兄弟实例草稿不变、不发事件 | 0.103 s |
| `native_ime_bridge_keeps_preedit_silent_and_commits_according_to_mode` | 原生输入桥的 `ImePreedit`/`ImeCancelled` 序列零事件；`ImeCommit` 后 live 恰一条、submit 仅更新草稿 | 0.120 s |
| `relocated_package_closure_generates_vue_and_names_a_missing_dependency` | AC-01：示例 + 包移到第二绝对根后 Vue 闭包生成（`isComposing`、`@compositionstart`、`@compositionend`、instanceToken/baseRevision、lucide）；删除包后 strict 生成具名失败；内置名整名比较不冲突 | 1.919 s |
| `formal_search_field_compiles_for_both_tracks` / `formal_filter_bar_compiles_for_both_tracks` | AC-01：两组件 native（`pub struct`/`impl Component`）与 vue 生成均通过 | 1.703 s / 2.613 s |
| `migrated_consumers_adapt_search_filter_contracts` | AssetBrowser 生成含 `FilterBar`/`Criteria` 并保留 091 `queryRequested`；027 的 pac 依赖、导入、`SearchField (`、`SearchQuery` → `SetSearch` 及 PLAN-114 切片锚点逐项在位 | 0.184 s |

### Windows native VM 产品门（`auto run -r vm`，MCP 普通操作，从迁移副本运行）

| 用例 | 行为与 oracle | 实测（启动 / 用例 / 关闭） |
|---|---|---|
| `live-search` | 输入一次 → 读回 `report`、事件 1；同文本再输入事件不变；清空 → 事件 2 且 `reason:clear` | 2.674 s（1.75 / 0.55 / 0.37） |
| `filter-submit` | 输入零事件；Enter 提交；未提交草稿在点「图片」「远端」后保留，请求带已确认文本与完整映射；清空保留筛选；慢 A（`slow`）后快 B（清空）→「旧结果丢弃 1」且结果停留在 B；重置清空全部 | 2.851 s（1.38 / 1.04 / 0.43） |
| `states-config` | 加载中仍可输入；「无匹配结果」「无法加载结果」「12 项」；错误配置 → `search-filter: 筛选组 ID 重复`、通知 1 次、输入禁用；恢复后解锁；禁用锁两栏，再启用解锁 | 5.177 s（1.37 / 3.43 / 0.37） |
| `scope-remount` | 外部设置筛选保留未提交草稿；切换 scope → 作用域 `bar-b` 且草稿重基线；卸载重开后 instanceToken 与前次不同 | 2.741 s（1.78 / 0.65 / 0.31） |
| `negative` | 伪造 `vnode_999999999` 按压被拒；禁用选项「视频」按压被拒；配置错误下输入禁用；业务计数不变 | 2.508 s |
| `visual` / `visual-dark` | 420×560 窄窗浅色（长中文文案、筛选组换行、选中高亮）与深色截图 | 3.077 s / 2.844 s |
| `file-manager` | 真实 027：地址栏跳到隔离目录（4 项）→ 输入 `notes` → `1 个项目`，路径不变 → 清空 → `4 个项目` | 9.061 s（占峰时的一次）；另四次 5.620 / 5.638 / 5.915 / 5.941 s（启动 ≈4.3 / 用例 0.6–1.0 / 关闭 ≈0.6） |
| `asset-browser` | 真实 asset-picker → AssetPicker → AssetBrowser：打开（1003 项）→ 提交 `Lake` → `total=1` → 未提交草稿在切「图片类型」后保留且 `text=Lake kind=image page=1` → 清空 → `total=5 kind=image` | 4.357 s / 4.499 s / 4.973 s / 5.009 s（启动 ≈2.1 / 用例 1.6–2.2 / 关闭 0.5–0.8） |
| `exit` / `reopen` | 动作后经「退出示例」正常退出：exit 0、自有进程全部退出、MCP 端口可重绑且连接被拒；新会话计数从 0 开始、instanceToken 与前次不同 | 2.047 s（`reopen`，同一目录内紧随 `exit`） |

### Windows Vue 产品门（`vite build --mode development` + Playwright Chromium）

同一示例矩阵：`live-search` 3.875 s（含真实 DOM 组合序列：`compositionstart` →
`input(isComposing:true)` 零请求 → `compositionend` 恰一条）、`filter-submit` 3.847 s、
`states-config` 3.569 s、`scope-remount` 6.299 s、`visual` 3.215 s（420×560）、`visual-dark`
4.641 s、`exit` 2.889 s、`reopen` 2.913 s。`negative`、`file-manager`、`asset-browser` 为
原生专用控件，记 not_run。

### 截图（sha256 前 16 位）

| 文件 | native | vue |
|---|---|---|
| 窄窗浅色 | `0-narrow-light.png` `c936dae8cf886299` | `narrow-light.png` `95321bfa4f157f33` |
| 窄窗深色 | `0-narrow-dark.png` `2a955517baf3a799` | `narrow-dark.png` `fa49820db51d99da` |

## 复审 R-1 修复（2026-12-02）

- 发现：`FilterBar.Pick` 以受控 prop `filters` 组装下一条请求；应用尚未写回第一次点选时再点另一组，
  第二条请求的 `filters` 丢失未决的首个选择（实测 `{"source":"remote"}`）。同因路径：live `Edit`、
  `Submit`、`Clear`。
- 修复：未决（`awaiting`）期间以已请求的完整映射 `requested_filters` 为基准组装后续动作；
  应用写回后 `Sync` 重基线，回到受控 prop。
- 永久回归：tools 门 `pending_picks_accumulate_into_the_complete_filter_map_before_writeback`
  （写回前连点两组 → 第二条带两项；重选未决项零新增；未决期间的提交与清空带两项；写回后基于新映射），
  0.140 s，debug/test profile。
- 修复后重跑：tools 门 12/12（合计 2.539 s，单例 0.082–2.538 s）；受影响产品用例
  `native filter-submit` 3.659 s、`native asset-browser` 4.581 s、`vue filter-submit` 4.502 s。
  其余用例的代码路径未变，复用上表证据。

## 实测中修正的缺陷（均由上表用例复验）

- `SearchField`/`FilterBar` 基线同步：`view()` 会触发隐式 Tick，应用在两次 Tick 之间同步接受，
  原先的「确认/重基线」分支会冲掉用户等待期间的草稿。改为未决期间按「接受 / 拒绝或外部替换 /
  仍在等待」三分，并把外部同步移到每个处理器入口（`Sync`）。
- `FilterBar` 未决期间的动作基准（复审 R-1）：见上节。
- `FilterBar` 的 `action_epoch`：本实例请求被应用正常确认时不得递增，否则紧随其后的动作
  （筛选后立即清空）被当作旧动作丢弃。真实 AssetBrowser 流程实测发现并修正。
- Vue IME：普通 `<input>` 的 `@input` 在组合期间触发而 `.at` 无组合事件，真实 Chromium 序列
  复现了 live 提前请求。编译器把 `oncompositionstart/update/end` 列为原生输入事件，组件加
  `composing` 守卫；永久回归见 `ui_gen::vue::tests`。
- `AssetBrowser` 适配：`scopeId` 取 `folderId`，`revision` 与文本/筛选同拍更新，避免 revision
  先于文本到达造成不匹配而静默丢弃请求。

## 产品门中处理的既有运行时行为

- MCP 动作通道丢帧：按压在该组件自己的 Tick 处理器被 VM 挂起期间到达时被静默丢弃
  （PLAN-016 已记录，`verify_asset_picker.py` 同样以「按压直到应用侧生效」处理）。产品门的
  `press_effect` 沿用该惯例，只用于应用层幂等的按压（跳转、搜索、筛选、清空、取消、禁用
  切换）；重试同时验证了组件不双发。
- 027 在全新 `HOME` 下首次创建 `appdata` 会令首帧挂起（40 s 内不渲染）；目录预先存在时
  首次启动 2.86 s 渲染。`--prepare` 预先建好隔离主目录的 `appdata` 树。

## 复用与未运行

- Linux native VM、Linux Vue：未运行（无 runner），AC-04 的 Linux 两轨开放。
- Vue 浏览器 MCP 驱动：无提供方配置，未运行。
- 027 既有的 `examples/ui/027-file-manager/tests/desktop_mcp.py`（PLAN-016 的 T1–T14 套件）
  本会话未运行；其 T4「搜索过滤」由本计划的 `file-manager` 用例以普通控件覆盖同一业务路径。
  留给复审/合并的受影响回归门一并执行。

## 源文件哈希（sha256 前 16 位）

`search_field.at` `972a14eb41732941` · `filter_bar.at` `24c6fc8305d06bc2` ·
`search_filter_util.at` `ae2254fa4af4794d` · 示例 `app.at` `5478565147144235` · 产品门脚本
`56aa7d7209efe481` · tools 门 `8c5475ec8f650f18`。
