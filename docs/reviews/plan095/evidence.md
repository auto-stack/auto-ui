# PLAN-095 实施证据

实施分支 `codex/ui-095-task-progress-dialog`，基线 `a44c68cb13c7a138ac0ea2ade37a49802f33c452`。依赖与工具版本见 [decisions.md](decisions.md)。合同 r3（仅 Windows 两门验收）。修复轮 2 的最终门原始产物：`D:/autostack/plan-artifacts/plan-095/repair-r2/final/`；第 1 轮在 `repair-r1/final/`，更早的轮次在 `gate/`。

## 工具与源码身份

| 对象 | SHA256 |
| --- | --- |
| `auto-ui-tool.exe`（本工作树 debug，`--features ace-vue`，当次运行二进制） | `96f6756d338edbad6a6b5bb915117ebed42fd0767669c433f88899469dc03787`；同源码重建的哈希不稳定，证据按源码提交与依赖提交识别 |
| `auto.exe`（auto-man debug） | `eddb2cce50fd8afe08cd26959c2fe52e090eb833b5c8b9a3f27538b28d947fcf` |
| `verify_task_progress_dialog.py` | `7d9ac5f10b616b9ad454653ccd6d18e611cca1d3598e543f5e547b7ad551cdaa` |
| `task_progress.at` | `2e3c09b85fd1ba83f516403ab274fc85515fbbde8bec3a142992ac9b8c54b288` |
| `task_progress_model.at` | `e6da161d399654dbe6ba47c12efab10ab3ca52cfb8dcd9c4996718ed40a02f47` |
| 示例 `app.at` | `424cfbe1f1be66f112036b1bd8786fc246a7dda5e3beee1dbcf1f666de0c96c6` |
| `virtual_list.rs` | `e48db472b4cec60be62c73f85162a3a3e49725d7a259167275a31a463eaac50d` |
| `focus_target.rs`、`renderer/host.rs`、`renderer/native_accessibility.rs` | 见提交记录（修复轮 2 新增的焦点接缝） |
| `virtual_rows.rs` | `a1d8c2f16cf2317c5255badc19ddca197c72b94cd531ac5ef6eaff149dfeda1b` |
| `tags_panels.rs` | `d2fa82de60d7bfbd74fff7ecba7f543a636ff12cc2d3a1c437078216d51d4534` |
| `task_progress_dialog_component.rs` | `63c5a29a0bc6c0a4b0e9a47d955126fdc03e85305de47ebc70123bacec25979c` |

## 四门矩阵

| 门 | 结果 | 说明 |
| --- | --- | --- |
| Windows native VM | pass，19/19 | `auto run -r vm`，自有窗口与实时 autoui MCP 树 |
| Windows Vue | pass，18/18 | vite 预览（源码绑定收据）+ Playwright MCP 0.0.86 + Chrome，视口 420×560 |
| Linux native | not_run | 无 VMware runner；r3 起不是交付前置，转债务跟踪 |
| Linux Vue | not_run | 同上 |

缺任何必需门时不能汇总为跨平台通过。

## 产品用例与墙时（秒）

每个用例一个独立进程：启动、动作、读回和清理都计入墙时，全部不超过 10 秒。`reopen-app` 的两段分别列出。

| native 用例 | 结果 | 墙时 | 启动 | 动作 | 清理 |
| --- | --- | --- | --- | --- | --- | --- |
| both-instances | pass | 2.805 | 1.700 | 0.668 | 0.437 |
| cancelling-state | pass | 4.685 | 1.263 | 3.155 | 0.267 |
| cannot-cancel | pass | 3.044 | 1.508 | 1.232 | 0.303 |
| config-error | pass | 3.003 | 1.276 | 1.348 | 0.378 |
| empty-task | pass | 1.943 | 1.168 | 0.418 | 0.357 |
| finish-failed | pass | 5.565 | 1.363 | 3.819 | 0.381 |
| hide-reopen | pass | 3.325 | 1.189 | 1.619 | 0.438 |
| indeterminate | pass | 3.794 | 1.196 | 2.230 | 0.368 |
| indeterminate-cancel | pass | 1.991 | 1.176 | 0.452 | 0.362 |
| late-reject | pass | 5.038 | 1.174 | 3.454 | 0.410 |
| negative-control | pass | 1.958 | 1.182 | 0.419 | 0.357 |
| progress-cancel | pass | 5.557 | 1.462 | 3.671 | 0.424 |
| reject-cancel | pass | 2.367 | 1.203 | 0.676 | 0.487 |
| remount-pending | pass | 6.077 | 1.485 | 4.315 | 0.277 |
| reopen-app | pass | 5.033 | 1.199 / 1.181 | 0.672 / 0.382 | 1.232 / 0.366 |
| scroll-results | pass | 6.294 | 1.395 | 4.277 | 0.621 |
| system-tree | pass | 4.607 | 1.189 | 3.056 | 0.361 |
| visual-dark | pass | 3.888 | 1.173 | 2.348 | 0.367 |
| visual-light | pass | 3.734 | 1.157 | 2.206 | 0.371 |

| vue 用例 | 结果 | 墙时 | 启动 | 动作 | 清理 |
| --- | --- | --- | --- | --- | --- | --- |
| both-instances | pass | 4.308 | 1.163 | 2.740 | 0.404 |
| cancelling-state | pass | 4.745 | 1.075 | 3.114 | 0.555 |
| cannot-cancel | pass | 2.385 | 0.843 | 0.996 | 0.545 |
| config-error | pass | 3.400 | 0.676 | 2.387 | 0.336 |
| empty-task | pass | 1.465 | 0.532 | 0.613 | 0.319 |
| finish-failed | pass | 4.344 | 0.517 | 3.502 | 0.324 |
| focus | pass | 4.294 | 1.334 | 0.747 | 2.212 |
| hide-reopen | pass | 2.567 | 0.571 | 1.666 | 0.329 |
| indeterminate | pass | 3.153 | 0.643 | 2.184 | 0.326 |
| indeterminate-cancel | pass | 2.009 | 0.554 | 1.151 | 0.304 |
| late-reject | pass | 4.272 | 0.551 | 3.382 | 0.339 |
| missing-mcp | not_run | – | – | – | – |
| progress-cancel | pass | 4.160 | 0.773 | 3.063 | 0.324 |
| reject-cancel | pass | 3.102 | 0.523 | 2.254 | 0.324 |
| remount-pending | pass | 5.581 | 0.940 | 4.254 | 0.386 |
| reopen-app | pass | 6.000 | 1.118 / 1.145 | 1.165 / 0.671 | 0.408 / 1.094 |
| scroll-results | pass | 2.614 | 0.649 | 1.590 | 0.374 |
| visual-dark | pass | 4.767 | 1.154 | 2.610 | 1.002 |
| visual-light | pass | 3.997 | 1.357 | 1.936 | 0.704 |

## case → AC

| 用例 | 覆盖 | 验证层 |
| --- | --- | --- |
| progress-cancel | J-01、J-02、J-04 / AC-01、02、04、05 | 6/10 夹具快照、一次取消、owner 确认停止、未执行项、接受记录来自真实校验、终态关闭 |
| finish-failed | J-01 / AC-02、04 | 运行中 Escape 不隐藏、真实失败终态、终态 Escape 关闭 |
| reject-cancel | J-02 / AC-02、03 | 拒绝原因显示、可重试、任务未被叫停 |
| empty-task、indeterminate | J-01 / AC-02 | 0/0 与 100%、未知总量无百分比、真实失败项 |
| indeterminate-cancel | J-02 / AC-02、04 | 未知总量模式取消由 owner 确认 |
| hide-reopen | J-03 / AC-03、04 | owner 隐藏、隐藏期间继续、重开同一运行且结果不丢 |
| remount-pending | J-06、X-04 / AC-03 | 取消待决时卸载重建，owner 锁保持，只有一次请求 |
| late-reject | J-06 / AC-02、03 | 自然完成优先，迟到拒绝不复活取消 |
| config-error | J-05、X-04 / AC-02、03 | 具名错误恰好一次、阻止动作、修正后恢复 |
| scroll-results | J-05 / AC-02、06 | 千条明细首末项可读 |
| both-instances | X-05 / AC-03、04 | 顶层模态的动作只到达其任务 |
| cannot-cancel | X-03 / AC-02、06 | 不可中断说明、禁用控件不触达 owner |
| visual-light、visual-dark | X-03 / AC-06 | 两个主题的真实截图 |
| focus（Vue） | X-05 / AC-02、04 | 打开即焦点在取消、Tab 留在模态内 |
| cancelling-state | §5 任务状态 / AC-02、03 | owner 发布 `cancelling`，显示“正在取消”并保持锁定，随后确认停止 |
| 焦点与页面输入（并入 finish-failed、cannot-cancel、hide-reopen、progress-cancel） | AC-02、03、04 | 终态焦点在“关闭”；不可取消时焦点不落在被阻挡的页面控件上；隐藏期间页面控件可操作；关闭后焦点回到页面（Vue） |
| system-tree（native） | X-07 / AC-04、06 | 真实 Windows UIA 树：角色、名称、焦点、边界，Invoke 到达 owner；底层按钮在树中为禁用 |
| negative-control（native） | X-06 / AC-04、06 | 不存在节点与模态下层控件被 MCP 明确拒绝，清理仍成立 |
| reopen-app | X-02、X-06 / AC-04、06 | 页面自有退出控件正常退出、端口拒绝连接与可重绑、新进程从初始状态服务同一控件 |

## 模型与回归

| 范围 | 结果 | 时间 |
| --- | --- | --- |
| `task_progress_dialog_component`（11 个新用例） | 11/11 | 见 `repair-r1/model-final.log`，单用例均小于 1.1 秒 |
| `virtual_list`、`focus_target`、`native_accessibility` 单元测试（串行） | 27/27（含新增 3 个） | 0.06 秒 |
| prompt_dialog、tag_input、file_dialog、pagination、command_palette、color_picker 定向回归（与 11 个本组件模型用例同批） | 45/45 | 合计 6.9 秒 |
| 094 PromptDialog 示例原生冒烟（焦点接缝修改后） | `names` 6.509、`cancel` 4.161、`tab` 4.661 秒，均通过 | 隔离目录 `repair-r2/prompt-smoke/` |
| Vue 类型检查 `vue-tsc --noEmit` | 退出 0 | – |

`virtual_list` 单元测试并行执行时在基线与本树上都有顺序依赖的失败（基线 16 过 8 败，本树 21 过 4 败），串行均通过；该问题不是本计划引入。

## 新增用例的行为与耗时

| 用例 | 验证的行为与判据 | 实测秒 |
| --- | --- | --- |
| `invalid_configurations_are_named_once_and_block_actions` | 十种非法配置各报告一次并阻止取消与关闭，修正后恢复 | 0.630 |
| `legal_snapshots_stay_actionable` | 合法形态无错误且可操作 | 0.306 |
| `cancel_lock_holds_until_the_owner_responds` | 一次手势一次请求，进度不解锁，owner 快照确认 | 0.140 |
| `rejection_unlocks_cancel_and_late_reject_stays_ignored` | 匹配的拒绝解锁，迟到拒绝不显示 | 0.075 |
| `stale_snapshot_and_terminal_regression_are_named` | 旧快照与终态回退具名拒绝，新运行恢复 | 0.090 |
| `retired_bindings_and_foreign_feedback_never_write` | 重建、同修订变化、隐藏重开、旧运行反馈零误写 | 0.229 |
| `two_instances_isolate_requests_and_feedback` | 两实例身份、计数、锁与反馈隔离 | 0.077 |
| `close_is_refused_until_a_legal_terminal_state` | 非终态与非法终态都不能关闭 | 0.134 |
| `relocated_package_generates_the_consumer_and_shared_validation` | 第二绝对根生成消费者与组件，无开发机路径 | 0.970 |
| `overlay_boundary_masks_the_inherited_pane_scope` | 覆盖层边界遮蔽继承的 pane 作用域 | <0.01 |

## 截图与系统树

| 产物 | SHA256 |
| --- | --- |
| native `visual-light.png` | `280caa1c191335457f15d544170fb9f121766cb8119a4553ebfd596111c0539c` |
| native `visual-dark.png` | `5dd2f8b4a83a96f6d36d2e083b6fc8138576e776e3852277b180880b0481b5a4` |
| native `cannot-cancel.png` | `c95de27c2de47b30baeaa6abee8db98e8f967d2646db04561fa786f30d2457ed` |
| native `system-tree.json` | `c1abd04ce7321e25e86f6edb3924db7e12d85c7c3884cf35ff1094c2266d0fd7` |
| Vue `visual-light.png` | `69a67d1da01fc8e2bc1558ac72061bb159b2d43f80897f3d915f1678d3856e75` |
| Vue `visual-dark.png` | `ec2b1c8d69b7f32199cd7a0ecc8e784a034dac2fcb2f8d358b5bd5042ea1ecd3` |

截图逐张查看：标题、进度条、`6/10 完成`、`60%`、`5 成功、1 失败`、最近结果的状态词与 R06 失败详情、取消按钮均可读，无缺字或重叠；暗色与浅色一致。Q-01 文字字形缺失未在本组件复现。

## 负控

| 对照 | 结果 |
| --- | --- |
| Vue 缺 `--browser-mcp-config` | `not_run`，退出码 2 |
| native 不存在节点与模态下层按钮 | MCP 明确拒绝，任务状态不变，清理通过 |
| UIA 系统树中的底层页面按钮 | `enabled: false`（模态阻挡） |

## 待沉淀

merge 阶段落 `docs/specs/ui/task-progress-dialog.md`，正文见 [spec-delta-proposal.md](spec-delta-proposal.md)。

## 修复轮 1（独立复审 F-01…F-04 之后）

| 发现 | 修复 | 受影响复验 |
| --- | --- | --- |
| F-01 | 新增“缺依赖具名失败”和“同名控件按名拒绝”两个模型用例；组件经两种生成器编译 | 模型 11/11 |
| F-02 | 页脚改为同一个按钮（运行中取消、终态关闭），终态焦点保留；示例在接受取消请求时发布 `cancelling`；重建用例必须在待决锁可见时断言；两个后端补终态焦点、不可取消时的焦点、隐藏期间页面可操作、关闭后焦点回页面 | `finish-failed`、`cannot-cancel`、`hide-reopen`、`progress-cancel`、`remount-pending`、新增 `cancelling-state` |
| F-03 | 除隐藏变体外，每次启动都清掉隐藏/显示阈值；`progress-cancel` 断言 trace 无 `hidden;` | `progress-cancel`、`hide-reopen` |
| F-04 | 决策、README、规范提案同步到 r3 与实现，补 `cancelPending`、重建后的实例身份、原生焦点与可访问性限制；证据按源码提交识别 | 文档核对 |

原生焦点证据读应用自身 UIA 树的 `HasKeyboardFocus`：验证机桌面不交互，系统级前台焦点属于另一个进程。

## 修复轮 2（第 1 轮复验仅剩 F-02a 原生焦点）

| 发现 | 修复 | 复验 |
| --- | --- | --- |
| F-02a（原生） | 禁用的按钮不再带焦点包装，普通取消焦点操作到不了它，焦点标志一直留在触发按钮上。两处运行时接缝：模态作用域内没有可聚焦控件时用模态代际守卫的 `guarded_unfocus` 把键盘焦点移出页面；可访问性登记处释放禁用或被模态阻挡的控件上的焦点标志。 | `cannot-cancel` 断言没有任何控件持有焦点；`progress-cancel` 断言关闭后焦点回到页面控件。单元测试 `guarded_unfocus_clears_focus_only_for_the_current_modal_generation`、`a_control_without_a_focus_target_releases_the_reported_focus`；094 示例原生冒烟通过 |
| 确定性 | 重建变体改为在取消确认前保持 12 个脉冲（约 0.7 秒），不再依赖慢速节奏的相位 | `remount-pending` 两端通过 |

上表用例时间取自 `repair-r2/final/`。
