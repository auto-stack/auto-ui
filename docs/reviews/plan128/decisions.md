# PLAN-128 决策记录（T-01 … T-06）

工作树 `D:/autostack/.wt/ui-128/auto-ui`，分支 `codex/ui-128-date-picker-and-date-range-picker`，
基线 `fe87a3bc`。依赖工作树（只读，detached）：auto-lang `5960781dcf`、auto-down `456c86a`、
auto-web `5d97406`。执行日期 2026-12-01。

## 工具与命令

| 项 | 值 |
|---|---|
| `auto` CLI | `D:/autostack/auto-man/target/debug/auto.exe`（sha256 `eddb2cce50fd8afe…`） |
| `auto-ui-tool` | `D:/autostack/auto-ui/target/debug/auto-ui-tool.exe`（sha256 `10cb769660d0febe…`，主检出 debug 构建，与工作树同源码） |
| Rust 测试 target | `CARGO_TARGET_DIR=D:/autostack/plan-artifacts/plan-128/target`（隔离，不与其它会话争用） |
| tools 门 | `cargo test -p auto-ui-tools --test date_picker_and_date_range_picker_component`（8/8，nextest 逐例 0.216–3.531 s） |
| native 产品门 | `python tests/product/verify_date_picker_and_date_range_picker.py --auto-bin … --ui-tool-bin … --out-dir … --backend native --case <c> [--prepare]` |
| vue 产品门 | 同上 `--backend vue`（`--prepare` 做 `auto gen -p` + `pnpm install --prefer-offline` + `vite build --mode development`；`--driver playwright` 默认，`--driver mcp --browser-mcp-config` 可选） |
| Playwright | python 1.64.1 + Chromium；node v25.2.1；pnpm 11.6.0 |

`Cargo.lock` 在工作树里被 cargo 改写（依赖工作树取 auto-lang master，比 auto-ui master 锁
定的修订新），本计划不提交该变化。

## T-01 接缝核验结论

- 原生 `calendar` 转换臂（`tracked.rs::convert_calendar`）用 `onclick: None` 画格子，
  不可点；组件因此用标准 `input` + 可点击日按钮 `grid` 组合月格，沿 016 的可操作路径。
- 原生 VM 输入支持 `onenter`/`oninput` 与 `onkeydown.up|down` 定向绑定；其余
  `onkeydown.*` 为树级全局（首个挂载者独占），日按钮用 `onkeydown.<key>.self` 作用域键
  （`FocusTarget`，按 `id` 保留焦点）。MCP `autoui_keyboard` 只把方向键/Enter/Home/End/
  Space 作为作用域键路由，Escape 不在其中。
- 原生 `ui.focus` 按 `[id='X']` 定位带键作用域的按钮、按事件名定位输入框。
- Vue 生成：`onenter` → `@keyup.enter` 自带 IME 守卫；`onkeydown.<key>.self` →
  `@keydown.<key>.self.prevent`；`class:` 动态表达式生成 `:class`（`style:` 会生成
  `:style`，不能用）；`Env.track()` 折叠为 `'vue'`，`ui.focus` 只在 VM 执行。
- 性能：真实 VM 每帧把 `locked` 求值约 300 次（每个日按钮的 disabled），直接调用
  `config_code_of` 让「点选→可见」1.8 s、「应用→读回」11 s；改为读 Tick 维护的签名缓存后
  分别为 3–26 ms。这是组件合同的一部分（规范「性能合同」）。
- 身份：Vue keyed 列表以 `item.id` 为键，单元格 `id` 即日期，高亮重建对象不丢焦点；
  原生按 `id` 保留焦点。

## 实现选择（普通选择，记录备查）

- 「弹层」实现为同窗口内展开/收起的月格面板（字段行 + 面板 + 底栏），不使用系统日历。
- `defaultOpen`（仅单日期，可选）供日历类消费者（016）默认展开；计划 props 列表之外的
  加法扩展，不改变既有合同。
- 点选日期只写草稿，「应用」/Enter 确认（与参考图一致）；日按钮 Enter 等同点选 + 应用。
- 请求锁与「等待应用反映」分离（`pending` / `awaiting`），并在提交类 handler 入口就地
  确认：修复两处 50 ms 窗口竞态（应用写回后立刻输入被当外部替换丢弃；写回后立刻
  Enter 被请求锁吞掉），均有 Rust 回归用例。
- 016 迁移：store 去掉 `year/month/PrevMonth/NextMonth`，删除 `calendar_util.at`
  （纯日期运算单一来源在包内）；VM/Vue 回归测试同步更新为新控件。

## 平台边界与 not_run

- Linux native VM / Linux Vue：本机无 runner，全部记 not_run（AC-04 的 Linux 两轨保持开放）。
- Vue 浏览器 MCP 驱动：无提供方配置，记 not_run；Playwright 驱动已完成同一矩阵。
- 原生 Esc：见上，以「取消」按钮验证同一处理器；Vue 腿以真实 DOM 键验证。
- IME：Vue 由生成器守卫覆盖；原生 iced 文本输入的组合输入未直接验证（Q-01 记录）。

## 下一可执行任务

T-07 独立复审（同一树，核对 AC-01…05 与 SD-01/02）。
