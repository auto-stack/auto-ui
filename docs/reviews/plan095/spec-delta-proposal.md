# PLAN-095 规范增量提案（待 merge 阶段沉淀）

目标文件：`docs/specs/ui/task-progress-dialog.md`。以下为 SD-01 与 SD-02 的候选正文；阶段事实（Linux 门未运行、运行时缺口）不写入规范的支持声明。

---

# TaskProgressDialog 任务进度对话框

来源为 PLAN-095 的 SD-01 和 SD-02。实现见[正式包](../../../packages/task-progress/README.md)和[记录校验示例](../../../examples/task-progress/README.md)。

## 包及应用责任

正式包 `packages/task-progress` 提供 `TaskProgressDialog`。它使用标准 Dialog、Progress 和 Button。调用方通过应用清单声明依赖，组件通过相对路径导入。组件持有焦点、取消锁和防重复请求状态。调用方拥有任务执行、业务规则、权限、I/O 以及取消的实际效果。

`open` 由调用方控制。调用方以 `taskId`、`runId` 和只前进的 `snapshotRevision` 标识一份快照，并提供 `state`、`mode`、计数与 `results`。`state` 取 `running`、`cancelling`、`succeeded`、`failed`、`cancelled`，同一运行内终态不回到运行中。完成计数等于成功、失败与跳过之和；成功的任务没有失败项，已知总量时完成数等于总量。`total` 为 `0` 的运行中空任务显示 `0/0` 和 `0%`，成功的空任务显示 `100%`。总量未知时使用 `indeterminate` 和 `total: -1`，显示活动指示，不显示百分比。

`results` 是 `{id, label, state, message}` 记录的列表，`id` 在同一运行内唯一，`state` 取 `pending`、`running`、`succeeded`、`failed`、`skipped`。它是当前已提供的明细窗口，可以少于完成数；组件不以可见行数推导完成数。

## 取消、关闭与反馈

取消按钮发出 `cancelRequested(str)`，载荷为 JSON 字符串 `{instanceToken, seq, taskId, runId, baseRevision}`。发出请求不等于任务已取消：调用方记录待决状态、停止启动后续工作，并以 `state` 为 `cancelling` 或 `cancelled` 的新快照确认。调用方拒绝取消时提供 `{instanceToken, seq, taskId, runId, status: "rejected", message}`，组件显示原因并恢复取消按钮；离开 `running` 之后到达的拒绝被忽略。任务自然完成与取消竞态时，真实终态优先。

组件在发出请求前上锁。进度和明细更新不解除锁，也不更换动作绑定。任务身份或可取消性变化（包括同一修订下的变化）使排队中的旧动作失效。`canCancel` 为 `false` 时按钮禁用并说明任务不可中断。`cancelPending` 是调用方持有的“已收到取消请求”状态：它属于任务而不属于对话框实例，因此对话框卸载重建后仍保持锁定，不重复发出请求；发往已退役实例身份的反馈被忽略。

对话框页脚始终是同一个按钮，运行中为取消，终态为关闭。

运行中按 Escape 或点击遮罩不隐藏任务。终态下“关闭”按钮和 Escape 发出 `closeRequested(str)`，载荷字段同上。父层可以主动隐藏对话框；任务继续存在，重新打开仍显示当前运行。卸载界面不终止应用任务。

## 配置错误

非法配置通过 `error(str)` 报告，载荷含 `code` 和 `message`，每次配置变化通知一次，并阻止取消和关闭。具名错误包括：计数不相等、完成数大于总量、成功状态却有失败项或未完成项、负数计数、非法模式或状态、`determinate` 下总量为负、早于当前修订的旧快照、同一运行终态回到运行中、明细 `id` 为空或重复、明细状态非法。对话框隐藏期间不报告配置错误。

## 窗口与输入

打开时焦点进入可用的取消按钮；终态后焦点进入“关闭”。任务不可取消时，Vue 的对话框容器获得焦点；原生没有可聚焦的对话框容器，焦点标志留在触发控件上，底层控件不可操作。Tab 限定在当前模态内，关闭后底层控件重新可操作。本组件没有文本输入，输入法组合不适用。

## 已知限制

对话框宿主在可滚动页面中被滚出视口时，Windows 原生可访问性树不包含对话框控件。该布局目前不受支持；调用方应把组件放在视口内，直到运行时补齐。

## 发布与验收

正式包提供 `package.at`、`pac.at`、组件与校验源文件及 README。Native VM 和 Vue 使用同一份源码；包可从第二个绝对根导入并生成消费者，输出不含开发机路径。记录校验示例通过应用事件循环逐项推进任务，页面读回可直接核对完成数、接受记录、结果和未执行项。

Windows Native VM 与 Windows Vue 的验收包含真实窗口或页面、普通控件、当前 MCP 节点、应用读回和失败清理。原生另有 Windows UIA 系统树验证。Linux 原生与 Linux Vue 尚未运行，不据此声称跨平台支持；macOS 未承诺。
