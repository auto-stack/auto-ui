# PLAN-129 决策记录（T-01 … T-06）

工作树 `D:/autostack/.wt/ui-129/auto-ui`，分支 `codex/ui-129-search-field-and-filter-bar`，
基线 `4977f40e`。依赖（只读 detached 同组树）：auto-lang `40269f73`、auto-down `456c86a`、
auto-web `5d97406`。执行日期 2026-12-02。

## 工具与命令

| 项 | 值 |
|---|---|
| `auto` CLI | `D:/autostack/auto-man/target/debug/auto.exe` |
| `auto-ui-tool` | `D:/autostack/plan-artifacts/plan-129/target/debug/auto-ui-tool.exe`（隔离 target 的 debug 构建，含本计划的编译器接缝） |
| Rust 测试 target | `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-129/target`（隔离；首次全量编译 6 min 15 s） |
| tools 门 | `cargo nextest run -p auto-ui-tools --test search_field_and_filter_bar_component --test asset_browser_component` |
| native 产品门 | `python tests/product/verify_search_field_and_filter_bar.py --auto-bin … --ui-tool-bin … --out-dir … --backend native --case <c> [--prepare]` |
| vue 产品门 | 同上 `--backend vue`（`--prepare`：`auto gen -p` + `pnpm install --prefer-offline` + `vite build --mode development`；`--driver playwright` 默认，`--driver mcp --browser-mcp-config` 可选） |

## T-01 接缝核验结论

- **输入事件**：原生 `convert_input`（`aura_view_builder/tags_controls.rs`）按
  `onchange → change → oninput → input` 取 `on_change`；Vue 把 `oninput` / `onchange` 都映射为
  input 处理器。组件只绑 `oninput`。
- **原生 IME**：iced `text_input` 只在 `InputMethod::Commit` 时 paste 并触发 `on_input`，
  `Preedit` 只写控件状态。原生组合未完成天然零请求。MCP 暴露 `ime_preedit` / `ime_commit` 输入种类。
- **Vue IME（缺口）**：生成器只给 `onenter` 带 `isComposing` 守卫；普通 `<input>` 的
  `@input` 在组合期间也触发，`.at` 无组合事件可用。真实 Chromium 组合序列在产品门中复现了
  live 模式提前请求。最小通用接缝：在 `auto-ui-compiler` 把 `oncompositionstart` /
  `oncompositionupdate` / `oncompositionend` 列为原生输入事件（`aura/extract.rs`、
  `ui_gen/vue/shadcn_attrs.rs`、`ui_gen/vue/template_media.rs`，后者让 `oncompositionend`
  与 `oninput` 一样转发已提交文本）。组件用 `composing` 守卫。永久回归：
  `ui_gen::vue::tests::test_composition_events_are_native_and_forward_committed_text`。
- **受控筛选映射**：包 props 只有 `List/str/int/bool/float`。`filters` 落地为 **JSON 对象文本**
  （`"{}"`、`"{\"kind\":\"image\"}"`），这是 §5「组 ID 到选项 ID 的受控映射」的实现形态，
  不改变合同语义。VM 轨无对象键迭代，`sf_object_keys` 以字符串扫描提取顶层键。
- **受检路径**：受检包视图消费同一份 `.at` 源；本计划不新增受检路径行为，`crates/` 下除
  上述编译器接缝外无改动。
- **消费者回归锚点**：`plan114_widget_packages.rs` 以 handler 标记切片 `027 app.at`；
  迁移未移动任何标记行（tools 门逐项断言）。

## 实现选择（普通选择，记录备查）

- **live 请求即时派发**：`Edit` 处理器内直接请求（不延迟到 Tick），与 027 现状逐键一致；
  同值去重由 `requested_text` 保证。
- **`Sync` 就地同步**：每个处理器入口先同步外部 props（身份、配置、基线、动作代次），
  不等 50 ms Tick，避免快速连击落入窗口竞态（PLAN-128 同款教训）。
- **`action_epoch`**：相同 revision 下受控内容变化时递增；本实例已发请求的正常确认写回
  不递增（否则 50 ms 内的连续筛选点击会被当作旧动作丢弃——产品门 `filter-submit` 实测发现）。
- **FilterBar 不嵌套 SearchField 组件**：共用同一输入合同（props、Enter 与按钮同一函数、×
  语义、IME 守卫），直接内联输入框，避免 `criteriaRequested` 与 `queryRequested` 两套上行
  消息与双重等待态。
- **AssetBrowser 适配**：`scopeId` 取 `folderId`（分类切换即为换 scope）；`q_revision` 与
  `q_text` / `kind_filter` 在 `Init` / `Tick` 同步更新，避免 revision 先于文本到达造成 150 ms
  不匹配（产品门实测发现）。`Criteria` 同时接受当前或上次同步的 revision。
- **AssetBrowser 性能**：Tick 间隔 500 → 150 ms（FilterBar 反馈可见），`ab_check_records`
  只在 query / records 长度 / resultQueryId 变化时重算；AssetPicker Tick 500 → 200 ms。
- **按钮 title**：`titleSuffix` 与 `searchTitle` 让 AssetBrowser 保留 091 的可发现名称。
- **产品门进程表**：Windows 上用 Toolhelp32（毫秒级）取代 shell 进程枚举（约 0.5 s/次）。
- **带 Rust 后端的消费者**：027 与 asset-picker 以 `--server vm` 加隔离端口启动，避免在
  计时用例内触发 cargo 构建；027 经普通地址栏导航到隔离目录。
- **报告产物**：`report.json` 只记录本次运行生成的截图，不收录目录内的历史失败截图。

## 平台边界与 not_run

- Linux native VM / Linux Vue：本机无 runner，记 not_run（AC-04 的 Linux 两轨保持开放）。
- Vue 浏览器 MCP 驱动：无提供方配置，记 not_run；Playwright 驱动完成同一矩阵。
- 027 与 asset-picker 用例为原生专用（VM 目录 / 资源夹具与 MCP 动作拒绝），Vue 轨记 not_run。
- 原生 Esc：本组件无 Esc 合同（MCP 键盘工具不路由 Escape）。
- 机器争用：其他会话的 cargo/rustc 占峰时原生用例出现等待超时，空闲重跑通过；
  失败报告已被重跑覆盖，逐例计时见 `evidence.md`。

## 下一可执行任务

T-07 独立复审。
