# TaskProgressDialog

TaskProgressDialog 是 AutoUI 的受控任务进度对话框。Windows Native VM 和 Vue 使用同一份 Auto 源码。任务的启动、执行、传输中断、回滚和重试由调用方负责；组件只显示调用方给的快照，并持有焦点、取消锁和防重复请求状态。

在应用的 `pac.at` 中声明 `task_progress`，路径指向本包。在调用方 widget 的 `use` 块中按源文件相对路径导入同一目录。移植时复制 `package.at`、`pac.at`、`task_progress.at` 和 `task_progress_model.at`。[记录校验示例](../../examples/task-progress/README.md)是首个普通消费者。

| 参数 | 默认值与用途 |
| --- | --- |
| `open`、`taskId`、`runId`、`snapshotRevision` | 默认 `false`、空串、空串、`0`。应用控制可见性，并以任务和运行标识一份快照；同一运行的修订只前进。 |
| `title`、`currentStep` | 标题默认“任务进度”，当前步骤可省略。 |
| `state` | `running`、`cancelling`、`succeeded`、`failed`、`cancelled`，默认 `running`。终态在同一运行内不能回到运行中。 |
| `mode`、`total` | `determinate` 或 `indeterminate`，默认 `determinate`。总量未知时用 `indeterminate` 和 `total: -1`，此时显示活动指示，不显示百分比。 |
| `completed`、`succeeded`、`failed`、`skipped` | 默认 `0`。完成数等于成功、失败与跳过之和；空任务运行中显示 `0/0` 和 `0%`，成功的空任务显示 `100%`。 |
| `results` | `{id, label, state, message}` 记录列表。`id` 在同一运行内唯一，`state` 取 `pending`、`running`、`succeeded`、`failed`、`skipped`。它是当前已提供的明细窗口，可以少于完成数。 |
| `canCancel`、`cancelPending`、`response` | 默认 `true`、`false`、空串。`cancelPending` 是调用方持有的“已收到取消请求”状态。 |

`cancelRequested(str)` 和 `closeRequested(str)` 提供 JSON 字符串：`{instanceToken, seq, taskId, runId, baseRevision}`。发出取消请求不等于任务已取消：调用方收到后按任务记下 `cancelPending`，停止启动后续工作，再用 `state: cancelling/cancelled` 的新快照确认。调用方拒绝取消时把 `response` 设为 `{instanceToken, seq, taskId, runId, status: "rejected", message}`，组件显示原因并恢复取消按钮；离开 `running` 之后到达的拒绝不会重新启用取消。组件不会自行生成取消成功、工作结果或错误。

运行中按 Escape 或点击遮罩不会隐藏任务。终态下“关闭”按钮和 Escape 发出 `closeRequested`，调用方据此设置 `open: false`。父层可以主动隐藏对话框，任务继续存在，重新打开仍显示当前运行。对话框隐藏期间不报告配置错误。

非法配置通过 `error(str)` 报告，载荷含 `code` 和 `message`，每次配置变化通知一次。非法配置显示具名错误并阻止取消和关闭，包括：计数不相等、完成数大于总量、成功状态却有失败项或未完成、负数、非法模式或状态、早于当前修订的旧快照、终态回到运行中、明细 `id` 为空或重复、明细状态非法。

页脚始终是同一个按钮：运行中是取消，终态是关闭，终态切换时焦点留在按钮上。`canCancel` 为 `false` 时按钮禁用并说明任务不可中断。

卸载重建会得到新的实例身份。应用收到取消请求时记下的 `cancelPending` 属于任务而不是对话框，因此重建后的实例仍保持锁定，不会重复发出请求；发往旧身份的反馈被忽略。

打开时焦点落在可用的取消按钮上；终态后落在“关闭”。不可取消时 Vue 的对话框容器获得焦点；原生没有可聚焦的对话框容器，焦点标志留在触发按钮上，同时页面控件全部不可操作。Tab 限定在对话框内，关闭后页面控件重新可操作。本组件没有文本输入，输入法组合不适用。

已知限制：对话框所在页面可滚动、且对话框的宿主位置被滚出视口时，Windows 原生可访问性树不包含对话框里的控件。把组件放在页面顶部，或等运行时修复；这种情况目前不受支持。
