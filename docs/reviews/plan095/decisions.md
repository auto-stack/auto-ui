# PLAN-095 实施决策与探针

当前合同为 r3（2026-11-26 用户授权仅以 Windows Native VM 与 Windows Vue 两门验收；Linux 两门如实记 not_run 并转债务跟踪）。实施工作树 `D:/autostack/.wt/ui-095/auto-ui`，分支 `codex/ui-095-task-progress-dialog`，基线 `a44c68cb13c7a138ac0ea2ade37a49802f33c452`。

## 依赖与基线

| 来源 | 核对值 |
| --- | --- |
| auto-lang（编译依赖） | `d40fc38d7e1335ec1a7a1ec4172392f53afd3f9e`（组内固定依赖树 `D:/autostack/.wt/ui-095/auto-lang`） |
| auto-web（编译依赖） | `5d974063ba0d44c6052de0432c211595867f9d45`（组内 `…/auto-web`） |
| auto-down（编译依赖） | `456c86ac886f9781e56f6153ce9aa41cd59e5c8e`（组内 `…/auto-down`） |
| auto-man（CLI） | `D:/autostack/auto-man/target/debug/auto.exe` SHA256 `eddb2cce50fd8afe08cd26959c2fe52e090eb833b5c8b9a3f27538b28d947fcf` |
| auto-ui-tool（本工作树构建，`--features ace-vue`） | SHA256 `ae31f6eebf5aac57a2a1c19710eba605ea4a096aac95563a037f771558b5b930` |
| 工具链 | rustc 1.98.0，Node 25.2.1，pnpm 11.6.0，Python 3.14.2，Playwright MCP 0.0.86 + Chrome |
| Reader `bookshelf.at` | Reader 主检出 HEAD `de2daa6259ba16f4315d3a01c664ae819d8c0301`；文件 SHA256 `cff0194fb689fe1faf49ebedd67adf6db31c2717722cfc376a8d7135bd07926a`（与计划 §4 一致，未变） |
| 参考图 | SHA256 `EF667ABE23CFDC6377DDCF9E38005D118DD55D9CDCAFFD92D449CF02A440DD13`，1586×992 |

构建依赖经 `../../../auto-lang/…` 相对路径解析；工作树内解析到组内兄弟依赖树，与主检出同级布局等价。auto-ui-tools 的默认特性在基线上不能编译（`ase_gallery.rs` 引用被 `ace-bridge` 门控的模块），本计划一律用 `--features ace-vue` 构建，未改动该基线问题。

## 机制

- **正式包**：`packages/task-progress/`（`package.at`、`pac.at`、`task_progress.at`、`task_progress_model.at`、`README.md`）。消费方在 `pac.at` 声明 `dep task_progress`，widget 内按相对路径导入。公共名 `TaskProgressDialog` 与内置名不冲突。
- **实例身份**：首个 Tick 用 `str.uuid()` 生成（Vue 降低为浏览器 UUID），普通重绘保留，卸载重建得到新身份。
- **动作绑定**：任务身份或可取消性变化（含同修订变化）时换新绑定，进度、明细和任务状态不换绑定；动作消费时重新校验可见、启用和终态。终态切换瞬间排队的合法关闭不会因绑定轮换被丢弃。
- **取消锁**：组件先上锁再发一次 `cancelRequested`。反馈须匹配 `instanceToken`、`taskId`、`runId`、`seq` 且任务仍在 `running`；`rejected` 解锁并显示原因。终态释放本地锁，`closeRequested` 成为唯一动作。
- **关闭**：Escape、遮罩和“关闭”按钮共用对话框的 `onclose`；非终态一律拒绝，运行中的任务不会被隐藏。
- **具名配置错误**：从正常 Tick 派发（native 子组件 Init 内 emit 不派发），每次配置变化通知一次。隐藏期间不报告。明细校验保持线性，只在修订或条数变化时重跑。
- **结果明细**：行文本由组件在明细变化时拼好，视图每行一个文本节点。状态用文字表达，不只靠颜色。
- **消费者**：`examples/task-progress`，应用以 60 ms 定时器脉冲计数、每 5 个脉冲推进一项，任务状态全在应用侧，页面读回可直接核对。

## 运行时与生成器发现

| 编号 | 发现 | 处理 |
| --- | --- | --- |
| R-1 | PLAN-126 虚拟列表窗口化会把可滚动页面里遇到的第一个 `for` 当作列表窗口；对话框内容在页面坐标下落在视口外时窗口为 `[0,0)`，整个对话框正文在首次重绘后消失（094 的示例页面不可滚动，未触发） | 已修：dialog 家族的循环行不参与窗口化；模态覆盖层内不继承祖先 pane 作用域。单元测试 `overlay_boundary_masks_the_inherited_pane_scope` 与产品用例覆盖 |
| R-2 | 原生可访问性树按控件在页面内的布局边界登记；对话框宿主节点被滚出视口时，对话框自己的按钮不出现在 UIA 树中 | 未修。示例把对话框实例放在页面顶部；真实消费者在可滚动长页面上会受影响，需另立运行时修复 |
| R-3 | 虚拟列表的标定帧与周期复核帧会整表构建；每行 3–5 个节点、1000 行时 UI 线程阻塞 7–15 秒 | 组件侧规避：每行一个文本节点，Tick 不做等值状态写入（等值写入同样触发整树重建）。1000 行现为 2–3.6 秒 |
| R-4 | Vue 生成器：computed 里的嵌套 `if` 产出 `undefined`；插值里的 `if` 表达式产出 `{{ value }}`；字符串拼接中的括号算术丢失括号；视图表达式不暴露导入的辅助函数；`timer` 的 `when` 为复杂表达式时产出非法脚本；prop 位置的带算术 `if` 表达式产出空串 | 均在源码侧规避并记录；未改生成器 |
| R-5 | native VM 中组件调用位置的负数字面量（`total: -1`）未按 `-1` 送达实例 | 消费者改用 model 变量传入 |
| R-6 | native VM 的 `timer` `when` 只识别 model 布尔量；比较表达式和 computed 不触发 | 消费者用 model 布尔量 |
| R-7 | `virtual_list` 单元测试并行执行时存在顺序依赖的失败 | 基线即如此（基线并行 16 过 8 败，本树并行 21 过 4 败）；串行基线 24/24、本树 25/25 |

## 已运行的探针与门

原始产物在 `D:/autostack/plan-artifacts/plan-095/`。逐用例时间、矩阵和摘要见 [evidence.md](evidence.md)。

| 入口 | 观察 |
| --- | --- |
| T-01 最小全链探针（native） | 正式导入 → 开始校验 → 快照 → 取消事件 → owner 确认停止 → 关闭重开。请求载荷 `{instanceToken, seq, taskId, runId, baseRevision}`，读回含未执行项与 trace |
| `verify_task_progress_dialog.py --backend native` | 19 个用例全部通过 |
| `verify_task_progress_dialog.py --backend vue` | 18 个用例全部通过；真实浏览器 420×560 |
| 缺浏览器 MCP 配置 | `not_run`，退出码 2 |
| `cargo nextest run … --test task_progress_dialog_component` | 11/11，单用例均小于 1.1 秒 |
| 兄弟组件定向回归 | prompt_dialog、tag_input、file_dialog、pagination、command_palette、color_picker 共 34/34 |
| Linux native、Linux Vue | 无 VMware runner，`not_run`，r3 起不再是交付前置；本 runner 只为 Windows 准备，非 Windows 主机记 `not_run` |
| R-8 | 原生对话框没有可聚焦的容器控件；按钮禁用后不再带焦点包装，普通取消焦点操作到不了它，于是任务不可取消时焦点标志一直留在模态后面的触发按钮上 | 已修。模态作用域内没有可聚焦控件时，运行时用同一模态代际守卫的 `guarded_unfocus` 把键盘焦点移出页面；可访问性登记处释放禁用或被模态阻挡的控件上的焦点标志；关闭时沿用既有焦点恢复。Vue 的对话框容器自身获得焦点 |
| R-9 | 验证机桌面不交互时，系统级 `FocusedElement` 属于另一个进程（锁屏界面） | 焦点证据一律读应用自身 UIA 树的 `HasKeyboardFocus`，不依赖前台窗口 |

## 边界

- 证据绑定方式：产品门证据按源码提交加依赖提交识别，二进制 SHA256 只作为当次运行的参考——同一源码重建的 `auto-ui-tool.exe` 哈希并不稳定。

- Linux 两门未运行。r3 起它们不是交付前置，合并时登记为债务；不据此声称 Linux 已支持。
- 原生截图由工具写入应用目录后由 runner 移入证据目录；应用源码目录不留产物。
- 对话框宿主被滚出视口时，原生可访问性树不登记对话框控件（R-2）。在可滚动长页面上放置本组件前需把宿主放在视口内，或等待运行时修复；这不是受支持的场景。
- 千条明细用例在 native 下首轮可能是整表标定帧（`results-window.json` 记录实际形态），首末项均可读。
