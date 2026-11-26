# PLAN-095 实施证据

实施分支 `codex/ui-095-task-progress-dialog`，基线 `a44c68cb13c7a138ac0ea2ade37a49802f33c452`。依赖与工具版本见 [decisions.md](decisions.md)。原始产物根：`D:/autostack/plan-artifacts/plan-095/`（`gate/final/`、`regress-*.log`、`test-*.log`）。

## 工具与源码身份

| 对象 | SHA256 |
| --- | --- |
| `auto-ui-tool.exe`（本工作树 debug，`--features ace-vue`） | `ae31f6eebf5aac57a2a1c19710eba605ea4a096aac95563a037f771558b5b930` |
| `auto.exe`（auto-man debug） | `eddb2cce50fd8afe08cd26959c2fe52e090eb833b5c8b9a3f27538b28d947fcf` |
| `verify_task_progress_dialog.py` | `44b9ed7d66b378177decff78139e761b00907fb275c8b1476307b937396dd46e` |
| `task_progress.at` | `2f8664db0afafb7bc7005bb6d7f6fadbb89f2cd70d1cc5b4feaca9f851de95a2` |
| `task_progress_model.at` | `e6da161d399654dbe6ba47c12efab10ab3ca52cfb8dcd9c4996718ed40a02f47` |
| 示例 `app.at` | `084262fa4f734341a352e4e30d968709c1bb9ef43bec30d7f8d2c69ef5569b58` |
| `virtual_list.rs` | `e48db472b4cec60be62c73f85162a3a3e49725d7a259167275a31a463eaac50d` |
| `virtual_rows.rs` | `a1d8c2f16cf2317c5255badc19ddca197c72b94cd531ac5ef6eaff149dfeda1b` |
| `tags_panels.rs` | `d2fa82de60d7bfbd74fff7ecba7f543a636ff12cc2d3a1c437078216d51d4534` |
| `task_progress_dialog_component.rs` | `815862bd48d6eef1189a7df123df349881101b2ea589ecc80ebbcb63274ce5f2` |

## 四门矩阵

| 门 | 结果 | 说明 |
| --- | --- | --- |
| Windows native VM | pass，18/18 | `auto run -r vm`，自有窗口与实时 autoui MCP 树 |
| Windows Vue | pass，17/17 | vite 预览（源码绑定收据）+ Playwright MCP 0.0.86 + Chrome，视口 420×560 |
| Linux native | not_run | 无 VMware runner；runner 只为 Windows 准备 |
| Linux Vue | not_run | 同上 |

缺任何必需门时不能汇总为跨平台通过。

## 产品用例与墙时（秒）

每个用例一个独立进程：启动、动作、读回和清理都计入墙时，全部不超过 10 秒。`reopen-app` 的两段分别列出。

| native 用例 | 结果 | 墙时 | 启动 | 动作 | 清理 |
| --- | --- | --- | --- | --- | --- |
| both-instances | pass | 2.300 | 1.291 | 0.618 | 0.390 |
| cannot-cancel | pass | 2.374 | 1.223 | 0.724 | 0.426 |
| config-error | pass | 3.054 | 1.253 | 1.410 | 0.390 |
| empty-task | pass | 2.712 | 1.687 | 0.489 | 0.535 |
| finish-failed | pass | 6.140 | 1.945 | 3.631 | 0.563 |
| hide-reopen | pass | 3.351 | 1.280 | 1.627 | 0.442 |
| indeterminate | pass | 4.492 | 1.715 | 2.255 | 0.522 |
| indeterminate-cancel | pass | 2.736 | 1.898 | 0.417 | 0.421 |
| late-reject | pass | 5.043 | 1.196 | 3.382 | 0.464 |
| negative-control | pass | 2.351 | 1.489 | 0.419 | 0.443 |
| progress-cancel | pass | 5.120 | 1.936 | 2.650 | 0.533 |
| reject-cancel | pass | 2.899 | 1.735 | 0.772 | 0.391 |
| remount-pending | pass | 2.326 | 1.195 | 0.730 | 0.401 |
| reopen-app | pass | 5.348 | 1.407 / 1.260 | 0.621 / 0.409 | 1.225 / 0.426 |
| scroll-results | pass | 5.366 | 1.182 | 3.767 | 0.415 |
| system-tree | pass | 4.715 | 1.193 | 3.090 | 0.431 |
| visual-dark | pass | 3.875 | 1.186 | 2.287 | 0.401 |
| visual-light | pass | 3.883 | 1.262 | 2.203 | 0.418 |

| vue 用例 | 结果 | 墙时 | 启动 | 动作 | 清理 |
| --- | --- | --- | --- | --- | --- |
| both-instances | pass | 3.620 | 0.882 | 2.298 | 0.439 |
| cannot-cancel | pass | 1.841 | 0.518 | 0.974 | 0.348 |
| config-error | pass | 3.379 | 0.616 | 2.391 | 0.371 |
| empty-task | pass | 1.508 | 0.517 | 0.631 | 0.360 |
| finish-failed | pass | 4.651 | 0.769 | 3.454 | 0.428 |
| focus | pass | 1.526 | 0.542 | 0.637 | 0.346 |
| hide-reopen | pass | 2.616 | 0.554 | 1.642 | 0.420 |
| indeterminate | pass | 3.215 | 0.679 | 2.185 | 0.350 |
| indeterminate-cancel | pass | 2.175 | 0.672 | 1.159 | 0.343 |
| late-reject | pass | 4.591 | 0.796 | 3.414 | 0.380 |
| missing-mcp | not_run | – | – | – | – |
| progress-cancel | pass | 3.959 | 0.573 | 3.071 | 0.314 |
| reject-cancel | pass | 3.332 | 0.753 | 2.210 | 0.368 |
| remount-pending | pass | 2.142 | 0.553 | 1.192 | 0.396 |
| reopen-app | pass | 3.602 | 0.529 / 0.572 | 1.163 / 0.597 | 0.388 / 0.352 |
| scroll-results | pass | 2.788 | 0.684 | 1.650 | 0.453 |
| visual-dark | pass | 3.539 | 0.606 | 2.545 | 0.387 |
| visual-light | pass | 2.901 | 0.555 | 1.932 | 0.413 |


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
| system-tree（native） | X-07 / AC-04、06 | 真实 Windows UIA 树：角色、名称、焦点、边界，Invoke 到达 owner；底层按钮在树中为禁用 |
| negative-control（native） | X-06 / AC-04、06 | 不存在节点与模态下层控件被 MCP 明确拒绝，清理仍成立 |
| reopen-app | X-02、X-06 / AC-04、06 | 页面自有退出控件正常退出、端口拒绝连接与可重绑、新进程从初始状态服务同一控件 |

## 模型与回归

| 范围 | 结果 | 时间 |
| --- | --- | --- |
| `task_progress_dialog_component`（9 个新用例） | 9/9 | 合计 1.115 秒，单用例 0.075–0.970 秒 |
| `virtual_list` 单元测试（串行） | 25/25（含新增 1 个） | <0.1 秒 |
| prompt_dialog、tag_input、file_dialog、pagination、command_palette、color_picker 定向回归 | 34/34 | 合计 4.7 秒，进程墙时 18 秒 |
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
