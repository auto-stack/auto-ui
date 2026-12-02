# PLAN-129 证据（work 阶段，2026-12-02）

工作树 `D:/autostack/.wt/ui-129/auto-ui` @ 分支 `codex/ui-129-search-field-and-filter-bar`，
基线 `4977f40e`。原始证据（report.json、MCP 轨迹、截图、日志）在
`D:/autostack/plan-artifacts/plan-129/gate/<backend>-<case>/`，合并时按规则删除，本文件与
Plan 文件保留摘要与哈希。

工具：`auto.exe` sha256 前 16 位 `eddb2cce50fd8afe`；`auto-ui-tool.exe`（隔离 target 的
debug 构建，含本计划的编译器接缝）`b9fa261b5b990c5e`。Rust 构建一律 dev/test profile、
隔离 `CARGO_TARGET_DIR`。

## 本会话实际运行的测试

| 测试模块 / 范围 | 结果 | 准备/构建 | 测试 | 总墙钟 |
|---|---|---|---|---|
| `cargo nextest run -p auto-ui-tools --test search_field_and_filter_bar_component`（11 例，最终代码） | 11/11 通过 | 增量编译 6.3 s | 2.617 s | ≈9 s |
| 同上 `--test asset_browser_component`（PLAN-091 既有 2 例，迁移后的六包闭包） | 2/2 通过 | 复用增量产物 | 10.946 s / 24.211 s | ≈25 s |
| `cargo test -p auto-ui-compiler --lib -- composition_events… onenter_ime_guard…` | 2/2 通过 | 编译器增量 3 min 49 s + 9.28 s | 0.14 s | — |
| `verify_search_field_and_filter_bar.py --backend native`（11 例） | 11/11 通过 | 每例 `--prepare` 复制迁移副本 <2 s | 见下表 | 见下表 |
| 同上 `--backend vue`（8 例 + 3 not_run） | 8/8 通过，3 not_run | 每例 `auto gen` + `pnpm install` + `vite build` 15–30 s | 见下表 | 见下表 |

阶段时间（发现 / 清理）未逐例单独计量；native 的进程与端口回收包含在用例计时内。

机器占用：会话期间其他会话（`lang-984` 等）持续运行 cargo/rustc，峰值 21 个编译进程。
原生用例对启动与关窗等待敏感：占峰时出现「MCP 监听未启动」「关窗等待超时」等超时，
空闲重跑通过；下表采用空闲窗口的通过记录，被覆盖的超时报告在此如实说明。
`asset_browser_component` 两例是 PLAN-091 既有用例，未改规模，耗时随占用波动。

## 新增用例：行为与计时

### tools 门（`search_field_and_filter_bar_component.rs`，debug/test profile，均 ≤10 s）

| 用例 | 行为与 oracle | 实测 |
|---|---|---|
| `live_search_requests_once_per_effective_change_and_dedups_same_text` | 一次有效输入恰一条 `{text,reason:input,scopeId,baseRevision:0,seq:1}`；重复同文本零新增；应用接受后新草稿保留并发出第 2 条（instanceToken 稳定）；清空立即一条 `reason:clear`；空值再清空零新增 | 0.118 s |
| `submit_search_waits_for_submit_blocks_disabled_and_discards_stale_action` | submit 模式输入零事件、仅草稿；Enter/按钮同一 `Submit` 提交一次，同值静默；相同 revision 下 value 被外部改动 → `action_epoch` 递增，旧代次动作被丢弃；禁用阻断输入/提交/清空 | 0.125 s |
| `external_update_and_scope_change_rebaseline_without_replaying_pending` | 未决请求被应用以 value+revision 替换 → 草稿跟随、旧请求不重放；换 scope 重基线，后续请求携带新 `scopeId` 与当前 `baseRevision` | 0.110 s |
| `filter_bar_preserves_uncommitted_draft_on_filter_and_writeback_and_emits_full_map` | 输入只写草稿；提交带 `filters:{}`；未提交草稿 `moun` 在点选筛选、调用方筛选写回、结果 revision 回传后均保留；筛选请求携带已确认文本；第二组带完整映射；同组重选零新增；同 revision 筛选变动废弃旧 `Pick`；「全部」只移除该组；清空保留其他筛选；重置清空全部 | 0.198 s |
| `filter_bar_config_errors_are_named_lock_edits_and_notify_once` | `duplicate-group-id` 具名、只通知一次、全部请求与编辑被阻断；`duplicate-option-id`、`unknown-filter-group`、`unknown-filter-option`、`invalid-mode`、`invalid-status` 逐个具名；修复后解锁 | 0.190 s |
| `two_instances_of_the_same_name_keep_independent_identity_and_drafts` | 两个同名 SearchField 的 instanceToken 不同；只在一个实例输入，兄弟实例草稿不变、不发事件 | 0.103 s |
| `native_ime_bridge_keeps_preedit_silent_and_commits_according_to_mode` | 原生输入桥的 `ImePreedit`/`ImeCancelled` 序列零事件；`ImeCommit` 后 live 恰一条、submit 仅更新草稿 | 0.120 s |
| `relocated_package_closure_generates_vue_and_names_a_missing_dependency` | AC-01：示例 + 包移到第二绝对根后 Vue 闭包生成（`isComposing`、`@compositionstart`、`@compositionend`、instanceToken/baseRevision、lucide）；删除包后 strict 生成具名失败；内置名整名比较不冲突 | 1.919 s |
| `formal_search_field_compiles_for_both_tracks` / `formal_filter_bar_compiles_for_both_tracks` | AC-01：两组件 native（`pub struct`/`impl Component`）与 vue 生成均通过 | 1.703 s / 2.613 s |
| `migrated_consumers_adapt_search_filter_contracts` | AssetBrowser 生成含 `FilterBar`/`Criteria` 并保留 091 `queryRequested`；027 的 pac 依赖、导入、`SearchField (`、`SearchQuery` → `SetSearch` 及 PLAN-114 切片锚点逐项在位 | 0.184 s |

### native 产品门（Windows，`auto run -r vm`，MCP 普通操作，从迁移副本运行）

| 用例 | 行为与 oracle | 实测 |
|---|---|---|
| `live-search` | 输入一次 → 读回 `report`、事件 1；同文本再输入事件不变；清空 → 事件 2 且 `reason:clear` | 2.953 s |
| `filter-submit` | 输入零事件；Enter 提交；未提交草稿 `moun` 在点「图片」「远端」后保留，请求带已确认文本与完整映射；清空保留筛选；慢 A（`slow`）后快 B（清空）→「旧结果丢弃 1」且结果停留在 B；重置清空全部 | 3.333 s |
| `states-config` | 加载中仍可输入；空结果「无匹配结果」；错误「无法加载结果」；恢复「12 项」；错误配置 → `search-filter: 筛选组 ID 重复`、通知 1 次、输入禁用；恢复后解锁；禁用切换锁两栏 | 4.121 s |
| `scope-remount` | 外部设置筛选保留未提交草稿；切换 scope → 作用域变 `bar-b` 且草稿重基线；卸载重开后 instanceToken 与前次不同 | 2.807 s |
| `negative` | 伪造 `vnode_999999999` 按压被拒；禁用选项「视频」按压被拒；配置错误下输入禁用；业务计数不变 | 2.096 s |
| `visual` / `visual-dark` | 420×560 窄窗浅色（长中文文案、筛选组换行、选中高亮）与深色截图 | 2.703 s / 3.139 s |
| `file-manager` | 真实 027：地址栏跳到隔离目录（4 项）→ 输入 `notes` → `1 个项目`，路径不变 → 清空 → `4 个项目` | 5.576 s / 6.111 s / 6.500 s / 9.721 s（启动 4.5 + 用例 4.5 + 关闭 0.7） |
| `asset-browser` | 真实 asset-picker → AssetPicker → AssetBrowser：打开（1003 项）→ 提交 `Lake` → `total=1` → 未提交草稿在切「图片类型」后保留且 `text=Lake kind=image page=1` → 清空 → `total=5 kind=image` | 4.955 s / 5.301 s（启动 3.0 + 用例 1.7 + 关闭 0.7）/ 8.926 s |
| `exit` / `reopen` | 动作后经「退出示例」正常退出：exit 0、自有进程全部退出、MCP 端口可重绑且连接被拒；新会话计数从 0 开始、instanceToken 与前次不同 | 1.972 s（exit，同一目录内 reopen 紧随） |

### vue 产品门（Windows，`vite build --mode development` + Playwright Chromium）

同一示例矩阵：`live-search` 3.855 s（含真实 DOM 组合序列：`compositionstart` →
`input(isComposing:true)` 零请求 → `compositionend` 恰一条）、`states-config` 6.415 s、
`filter-submit` 3.996 s、`scope-remount` 4.042 s、`visual` 3.192 s（420×560）、`visual-dark` 3.862 s、
`exit` 2.902 s。`negative`、`file-manager`、`asset-browser` 为原生专用控件，记 not_run。

### 截图（sha256 前 16 位）

| 文件 | native | vue |
|---|---|---|
| 窄窗浅色 | `0-narrow-light.png` `5ae6f8a63c348745` | `narrow-light.png` `25769abd557096dd` |
| 窄窗深色 | `0-narrow-dark.png` `4394ff71cf727eac` | `narrow-dark.png` `572bf5d8fe34ac96` |

## 原生用例的波动（如实记录）

同一最终代码上，Windows 原生用例的通过计时如上，但并非每次都通过：启动 3–5.8 s、用例体
1.6–4.5 s 随机器负载波动（编译进程为 0 时其他会话的开发服务器等仍在运行），占峰时出现
「MCP 监听未启动」「状态等待超时」「关窗等待超时」，单例总耗时落在 10 s 线两侧。被覆盖的
超时报告不作为证据；复审与合并的统一门须在空闲机执行。已知的两类既有运行时行为：

- MCP 动作通道丢帧：按压在该组件自己的 Tick 处理器被 VM 挂起期间到达时被静默丢弃
  （PLAN-016 已记录，`verify_asset_picker.py` 同样以「按压直到应用侧生效」处理）。产品门的
  `press_effect` 沿用该惯例，只用于应用层幂等的按压；重试同时验证了组件不双发。
- 027 首帧偶发不完成（日志停在 MCP 监听、无 `first state sync`），027 源码注释记录过
  iced 启动临界区的偶发挂起。

## 实测中修正的缺陷（均由上表用例复验）

- `SearchField`/`FilterBar` 基线同步：`view()` 会触发隐式 Tick，应用在两次 Tick 之间同步接受，
  原先的「确认/重基线」分支会冲掉用户等待期间的草稿。改为未决期间按「接受 / 拒绝或外部替换 /
  仍在等待」三分，并把外部同步移到每个处理器入口（`Sync`）。
- `FilterBar` 的 `action_epoch`：本实例请求被应用正常确认时不得递增，否则 50 ms 内的连续动作
  （如筛选后立即清空）被当作旧动作丢弃。真实 AssetBrowser 流程实测发现并修正。
- Vue IME：普通 `<input>` 的 `@input` 在组合期间触发而 `.at` 无组合事件，真实 Chromium 序列
  复现了 live 提前请求。编译器把 `oncompositionstart/update/end` 列为原生输入事件，组件加
  `composing` 守卫；永久回归见 `ui_gen::vue::tests`。
- `AssetBrowser` 适配：`scopeId` 取 `folderId`，`revision` 与文本/筛选同拍更新，避免 revision
  先于文本到达造成不匹配而静默丢弃请求。

## 复用与未运行

- Linux native VM、Linux Vue：未运行（无 runner），AC-04 的 Linux 两轨开放。
- Vue 浏览器 MCP 驱动：无提供方配置，未运行。
- 027 的既有 `desktop_mcp.py` 与 PLAN-114 的 `plan114_widget_packages.rs`：本会话未运行，
  留给复审/合并的受影响回归门。

## 源文件哈希（sha256 前 16 位）

`search_field.at` `972a14eb41732941` · `filter_bar.at` `24c6fc8305d06bc2` ·
`search_filter_util.at` `ae2254fa4af4794d` · 示例 `app.at` `5478565147144235` · 产品门脚本
`f26d4313666809e2` · tools 门 `8c5475ec8f650f18`。
