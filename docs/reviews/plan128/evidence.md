# PLAN-128 证据（work 阶段，2026-12-01）

工作树 `D:/autostack/.wt/ui-128/auto-ui` @ 分支 `codex/ui-128-date-picker-and-date-range-picker`，
基线 `fe87a3bc`。原始证据（report.json、rpc 轨迹、截图、日志）在
`D:/autostack/plan-artifacts/plan-128/gate/<backend>-<case>/`，合并时按规则删除，本文件与
Plan 文件保留摘要与哈希。

## 本会话实际运行的测试

| 测试模块 / 范围 | 结果 | 准备/构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `cargo test -p auto-ui-tools --test date_picker_and_date_range_picker_component`（隔离 target，首次全量编译） | 8/8 通过 | 首次编译约 4 min（22:17→22:21），其后增量 5–40 s | — | 3.2–4.6 s | — | 增量轮次 ≤40 s |
| 同上（nextest 逐例计时） | 8/8 通过 | 复用增量产物 | — | 3.532 s | — | — |
| `verify_date_picker_and_date_range_picker.py --backend native`（12 用例） | 12/12 通过 | 每例 `--prepare` 复制迁移副本 <2 s | — | 见下表 | 进程/端口回收内含 | 见下表 |
| `verify_date_picker_and_date_range_picker.py --backend vue`（10 用例 + 2 not_run） | 10 通过，2 not_run | 每例 `auto gen` + `pnpm install` + `vite build` 15–27 s | — | 见下表 | 浏览器/端口回收内含 | 见下表 |
| `examples/ui/016-calendar/tests/test_016_vm.py` | 17/17 通过 | 无 | — | ≈8 s | — | ≈8 s |

机器占用：会话期间另一会话（lang-1173 / plan105）持续运行 cargo/nextest，峰值 14 个
rustc/cargo 进程；本会话的 Rust 构建使用独立 target 目录，产品门在其间运行，Vue 两次
`Page.goto`/启动超时（78 s、113 s）发生在占用峰值，重跑分别 3.5 s / 4.1 s 通过，失败报告
已被重跑覆盖，此处如实记录。

## 新增用例：行为与计时

### tools 门（`date_picker_and_date_range_picker_component.rs`，debug/test profile）

| 用例 | 行为与 oracle | 实测 |
|---|---|---|
| `date_math_is_gregorian_leap_aware_and_week_start_aware` | V-01：2000-02-29 真、1900/2023-02-29 假、非规范文本假；2024-12-31→2025-01-01 序号差 1；+2 天跨闰日；2024-02-29 周四；序号往返；0001-01-01 补零；9999 边界夹取；周日起始首格 2024-01-28、周一起始 2024-01-29、12 月首格 2024-12-01；42 格末格 2024-03-09；边界包含 | 0.216 s |
| `single_date_commits_once_and_rejects_invalid_or_out_of_range_text` | 四种无效文本与空草稿零事件且有错误文案；2000-02-29 恰一条 `{value,action:set,baseRevision:0,seq:1}`；请求锁阻断重复；应用写回后锁解除；相同值静默；清空 `{action:clear,value:""}` 且 instanceToken 稳定；写回后立刻输入的新草稿保留；写回后立刻确认不被锁吞掉；allowClear=false 无清空路径 | 0.282 s |
| `single_date_bounds_cancel_and_external_update_discard_stale_drafts` | 越界文本零事件；越界点选不动草稿；取消恢复并关闭；外部修订+值变化废弃草稿；未决请求被外部替换时作废且不重放；同修订下值真实变化仍废弃 | 0.317 s |
| `keyboard_moves_one_day_one_week_and_commits_only_valid_drafts` | ←/→ 一天、↑/↓ 一周，沿光标续移；42 格内不换月、越出换月；方向键零事件；Enter 恰一条；边界处光标停住；翻月在边界停住 | 0.291 s |
| `range_picks_in_order_and_blocks_half_reverse_or_out_of_range` | 首次点选零事件；半空零事件且有文案；反序点选排正；手输反序与越界零事件且留草稿；键盘 Enter 等同点选；光标停在 maxDate；清空两端为空 | 0.301 s |
| `config_errors_are_named_lock_editing_and_notify_once` | min>max 具名 `min-after-max`，两实例各通知一次共 2；锁定后编辑/应用/清空零事件；修复后不再通知；无效受控值 `invalid-value`；disabled/readOnly 阻断全部修改路径；两实例身份不同 | 0.363 s |
| `relocated_package_closure_generates_vue_and_names_a_missing_dependency` | AC-01：示例+包复制到第二绝对根后 Vue 闭包生成（IME 守卫、`.self` 键、`:class`、instanceToken/baseRevision、lucide 图标）；删除包后 strict 生成具名失败；内置名整名比较不冲突 | 1.954 s |
| `formal_components_compile_for_the_native_track` | AC-01：两组件 native（`pub struct`/`impl Component`）与 vue 生成均通过 | 3.531 s |

### native 产品门（Windows，`auto run -r vm`，MCP 普通操作，从迁移副本运行）

| 用例 | 行为与 oracle | 实测 |
|---|---|---|
| `single-commit` | 月格投影首格 2024-01-28/末格 2024-03-09/42 格；点选只写草稿（计数 0）；应用读回 `单日期读回：2024-02-15`、事件单 1；相同值静默；取消恢复并关闭；清除两端为空、事件单 2 | 7.806 s |
| `single-invalid` | 2023-02-29 → 错误文案、应用禁用、计数 0、原值保留；2000-02-29 + Enter 提交；1900-02-29 + Enter 零事件 | 4.793 s |
| `single-keyboard` | Tab×4 到达日按钮；↓ +7、← −1、↑ −7、→ +1 精确；方向键零事件；Enter 提交读回；取消关闭 | 8.785 s |
| `bounds` | 设置边界后 2024-02-01 禁用且按压被拒；2024-03-16 越界文案、应用禁用、零事件；错误边界 → `date-picker: minDate 不能晚于 maxDate`、配置错误 2、全部输入禁用；清除边界后恢复 | 4.630 s |
| `external` | 未应用草稿被外部值替换（2025-01-01，视图 2025年1月），计数不变；禁用/启用切换 | 4.344 s |
| `range-commit` | 点选 05/12 只写草稿；应用读回；反序点选排正 02-10…02-20；手输反序文案且应用禁用、零事件；清除两端为空、事件范 3；2024-02-28…2024-03-01 经 submit 提交（跨闰日两端保留） | 7.589 s |
| `negative` | 伪造 `vnode_999999999` 按压被拒；配置错误下「应用」禁用且按压被拒；计数不变 | 3.337 s |
| `visual` / `visual-dark` | 420×560 窄窗浅色（错误文案+禁用应用）与深色截图 | 4.294 s / 6.475 s |
| `calendar` | 016：`Selected: 2026-06-17`、2026年6月；点选不动 store；应用 → `Selected: 2026-06-15`；下一月/上一月；Today → `Selected: 2026-06-17` | 4.916 s |
| `exit` / `reopen` | 动作后经「退出示例」正常退出：exit 0、自有进程全部退出、MCP 端口可重绑且连接被拒；新会话计数器从 1 开始、instanceToken 与前次不同 | 6.286 s / 3.994 s |

### vue 产品门（Windows，`vite build --mode development` + Playwright Chromium）

同一矩阵：`single-commit` 3.491 s、`single-invalid` 4.059 s、`single-keyboard` 7.352 s
（含真实 DOM Escape 关闭面板）、`bounds` 4.545 s、`external` 4.511 s、`range-commit`
6.051 s、`visual` 5.541 s（420×560）、`visual-dark` 6.014 s、`exit` 3.137 s、`reopen`
3.673 s；`negative`、`calendar` 为原生专用控件，记 not_run。

### 截图（sha256 前 16 位）

| 文件 | native | vue |
|---|---|---|
| 窄窗浅色 | `0-narrow-light.png` `bac78eb536c082cf` | `narrow-light.png` `74d1a581fe52fe8e` |
| 窄窗深色 | `0-narrow-dark.png` `2c975dc4cde35011` | `narrow-dark.png` `1c438cc5d61a9ba5` |

## 复用与未运行

- Linux native VM、Linux Vue：未运行（无 runner），AC-04 的 Linux 两轨开放。
- Vue 浏览器 MCP 驱动：无提供方配置，未运行。
- 016 的 Vue 回归（`test_016_vue.mjs`）已同步到新控件，本会话未运行（需 auto-lang 的
  Playwright node 依赖与 dev server）。

## 源文件哈希（sha256 前 16 位）

`date_picker.at` `d72976f17a18cdc5` · `date_range_picker.at` `cc591cfc3c4d6c23` ·
`date_util.at` `effaedbc7439bffe` · 产品门脚本 `6630318ba9bf7a16` · tools 门
`d5099b532048a5f7` · 示例 `app.at` `eebf25c39b79adc9`。
