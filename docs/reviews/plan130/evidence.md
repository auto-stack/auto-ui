# PLAN-130 工作证据（T-01 … T-06）

工作树 `D:/autostack/.wt/ui-130/auto-ui`，分支 `codex/ui-130-font-picker`，基线
`e9d4212a`。代码提交 `84c3323c`（组件/接缝/示例/门）与 `c066583e`（性能与双端字段修正）。
依赖（只读 detached 同组树）：auto-lang `c7261b5334`、auto-down `456c86a`、auto-web `5d97406`。

## 1. 本会话实际执行的测试

| 模块 / 范围 | 结果与计数 | 准备/构建 | 发现 | 执行 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `cargo nextest run -p auto-ui-tools --test font_picker_component`（debug，隔离 `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-130/target`） | **12/12 通过**，0 跳过 | 首次全量 debug 构建（含依赖）约 12 min；后续增量 20.84 s | nextest 发现 12 例 | 1.6–5.3 s 合计（见下表） | 无（tempdir 自动回收） | 增量 5.3 s |
| 原生产品门 `python tests/product/verify_font_picker.py --backend native`（`auto run -r vm` + MCP 普通动作） | **10/10 通过**，1 not_run（`keyboard`：原生 `input` 无 `onkeydown.escape` 接缝） | `--prepare` 复制源到第二绝对根（无构建） | 每例独立进程 | 2.42–5.68 s/例 | 进程/端口回收在 `shutdown_seconds` 记录 | 矩阵 10 例 |
| Vue 产品门 `--backend vue`（`auto gen -p` + `pnpm install` + `vite build --mode development` + Playwright Chromium） | **10/10 通过**，1 not_run（`negative`：原生专用 MCP 动作拒绝） | 每例 `--prepare`；构建耗时未计入 10 s 用例上限 | Playwright 起真实页面 | 2.74–4.01 s/例 | 浏览器与 HTTP 服务均关闭 | 矩阵 10 例 |
| Vue 浏览器 MCP 驱动（`--driver mcp`） | **not_run**：无提供方配置 | — | — | — | — | — |
| Linux native / Linux Vue | **not_run**：本机无 runner（路线 VMware 方案），登记债务 | — | — | — | — | — |

- 机器占用：执行前按 test-discipline 检查进程表；期间有其他会话的 cargo/rustc 作业，
  因此使用隔离 target 目录并逐例串行执行；受影响的重跑记录见 §4。

## 2. tools 门逐例（新增 12 例，全部 ≤10 s）

| # | 用例 | 断言的行为 | 耗时 |
|---|---|---|---|
| 1 | `two_available_fonts_resolve_to_distinct_families_and_selection_is_id_based` | Inter/Georgia/Consolas 三种资源解析为不同族；浏览零请求；确认载荷按 fontId | 0.39 s |
| 2 | `unknown_preview_key_unavailable_and_loading_are_explicitly_not_previewable` | 不可用/加载中/未知 key 三反例均不可预览且确认被阻止 | 0.52 s |
| 3 | `latin_target_without_cjk_glyphs_reports_fallback_while_cjk_capable_font_does_not` | 拉丁目标字体对中文样本给回退提示；`cjkSupported` 目标零提示 | 0.44 s |
| 4 | `duplicate_display_names_stay_distinct_by_id_and_search_folds_ascii` | 两条同名记录按 ID 区分并带来源/族提示；`GEORGIA` 折叠命中；非 ASCII 原样匹配 | 0.61 s |
| 5 | `keyboard_navigation_skips_unavailable_and_loading_and_escape_restores_selection` | 上下步进跳过不可用/加载中；边界不落到不可用；Escape 回受控选中并发 `cancelled` | 0.49 s |
| 6 | `same_revision_content_change_discards_stale_action_and_revoked_preview` | 相同 revision 下撤权推进 `action_epoch`；旧代次确认零效果；新目录仍可选 | 0.61 s |
| 7 | `duplicate_ids_raise_named_config_error_and_block_selection` | 重复 ID 具名错误、候选清空、确认被阻止、错误只通知一次 | 0.36 s |
| 8 | `disabled_instance_emits_nothing_and_reopen_gets_a_fresh_identity` | 禁用零事件；重开得到新 `instanceToken` | 0.62 s |
| 9 | `two_instances_keep_independent_draft_preview_and_selection` | 两实例各自预览/搜索/确认，互不串写 | 0.40 s |
| 10 | `explicit_font_family_prop_reaches_native_text_style` | `fontFamily` prop 进入原生文本样式；`font-mono` 仍独占代码高亮 | 0.24 s |
| 11 | `formal_font_picker_compiles_for_both_tracks` | rust 与 vue 双端生成 | 1.98 s |
| 12 | `relocated_package_closure_generates_vue_and_names_a_missing_dependency` | 移根闭包生成 Vue（含内联 `font-family`）；strict 缺依赖具名失败；不遮蔽内置 tag | 5.26 s |

合计 12/12；最慢 5.26 s（移根 + 双端生成），均 ≤10 s。

## 3. 产品门逐例（Windows）

### 3.1 native（`auto run -r vm`，MCP 普通动作）

| case | 结果 | boot | case | shutdown | 总 |
|---|---|---|---|---|---|
| preview | pass | 1.42 | 4.04 | 0.33 | 5.79 |
| select | pass | 1.34 | 0.88 | 0.33 | 2.54 |
| states-config | pass | 1.37 | 3.42 | 0.34 | 5.13 |
| scope-remount | pass | 1.30 | 1.78 | 0.34 | 3.42 |
| negative | pass | 1.20 | 1.38 | 0.34 | 2.92 |
| visual | pass | 1.28 | 0.97 | 0.31 | 2.57 |
| visual-dark | pass | 1.19 | 1.82 | 0.28 | 3.30 |
| reading-settings | pass | 1.31 | 2.21 | 0.32 | 3.85 |
| exit | pass | 1.24 | 0.81 | 2.33 | 4.38 |
| reopen（同一 out-dir） | pass | — | — | — | 2.53 |
| keyboard | not_run | — | — | — | 原生 `input` 无 `onkeydown.escape` 接缝 |

- 字形证据：`preview` 用例对 Georgia 与 Inter 两次截图取 sha256 并断言不同（真实字形差异），
  见每格 `report.json` 的 `assertions[0].glyph_evidence`。
- 失败负控：`negative` 用例断言伪造 vnode id 被拒、禁用确认不可按、不可用/加载中条目零请求。
- 退出/重开：`exit` 断言退出码 0、本轮进程与端口回收、关闭端口有界拒绝；`reopen` 断言新
  `instanceToken` 与退出前的不同。

### 3.2 Vue（生成 + `vite build --mode development` + Playwright Chromium）

| case | 结果 | 总 |
|---|---|---|
| preview | pass | 3.15 |
| select | pass | 2.86 |
| keyboard | pass | 3.48 |
| states-config | pass | 3.33 |
| scope-remount | pass | 3.13 |
| visual | pass | 2.85 |
| visual-dark | pass | 3.34 |
| reading-settings | pass | 4.01 |
| exit / reopen | pass | 2.74 / 2.82 |
| negative | not_run | 原生专用 MCP 动作拒绝 |

- 断言基于真实 DOM：`getComputedStyle(span).fontFamily` 必须包含 `Inter`/`Georgia`/`HYShuSong`
  （预览与应用内容两处），方向键与 Escape 用真实键盘事件，IME 无关。
- 420×560 浅/深截图在 `visual` / `visual-dark` 落盘并计入 `report.json` 的 `artifacts`。

## 4. 实现过程中发现并修复的问题

| # | 现象 | 根因 | 修复 |
|---|---|---|---|
| 1 | `text (...)` 解析失败（`expected Colon`） | `(` 后是 props 列表，不能写位置参数表达式 | 改为 computed 字段承载文案 |
| 2 | `style_obj` 在 `text` 上是未声明 prop，且原生不消费 | 原生 `aura_view_builder` 忽略 `StyleBinding` | 改为一等 `fontFamily` prop：schema 声明 + Vue `:style` 发射 + 原生 `StyleClass::FontFamily` |
| 3 | Vue 生成的 `text` 丢字体族 | `text`/`label` 走 shadcn typography 臂而非通用元素臂 | 在 typography 臂加 `push_font_family` |
| 4 | 目录非空仍显示「暂无可用字体」 | `computed` 对 List prop 的 `.len()` 得到 0（prop 为 VmRef） | Sync 里缓存 `fonts_empty`/`row_count` |
| 5 | 原生 Tick 每 50 ms park、动作像“丢失” | 逐字段 `stringify`+`parse`（每记录 9 次）+ 每 tick 重建行 | 直接成员访问 + 行缓存签名 + JS undefined 哨兵折叠 |
| 6 | Vue 全条目「预览失败，未知 previewKey：undefined」 | Vue 缺失字段读成 `"undefined"` 字面量 | `fp_str_field` 折叠 `undefined`/`null`/`nil` |
| 7 | 产品门误判 | 断言用泛化文本（如 "Consolas" 也出现在应用按钮里） | 改为候选项定位器 / 独有 marker |

## 5. 未运行与边界

- Linux native / Linux Vue：not_run（无 runner），AC-04 对应轨道保持开放，合并阶段登记债务。
- Vue 浏览器 MCP 驱动：not_run（无提供方配置），Playwright 驱动覆盖同一矩阵。
- 原生 `Escape`：`input` 无 `onkeydown.escape` 接缝；Vue 轨用真实键盘验证，原生记 not_run。
- 原生截图哈希只证明“两种字体渲染不同”，不主张等于某具体字体文件；族名解析的强证据
  在 Vue 轨的 `getComputedStyle` 与原生 `resolve_iced_font_family` 的 fontdb 探测。
- 字体可用集合按平台不同：Linux 以 DejaVu 族作同角色夹具（本机未运行，记 not_run）。