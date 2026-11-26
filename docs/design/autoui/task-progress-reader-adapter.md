# TaskProgressDialog 的 Reader 适配说明

本文只记录 AutoReader 书架页现有导入和批处理状态如何对应到 [TaskProgressDialog](../../../packages/task-progress/README.md) 的受控接口。它是只读来源的字段和事件映射，不代表 Reader 已迁移或导入已验收；Reader 的代码、vendor 同步和真实导入验收属于 Reader 自己的计划。

## 只读来源

- 路径：`D:/autostack/auto-reader/src/front/pages/bookshelf.at`
- 2026-11-26 复核：Reader 主检出 HEAD `de2daa6259ba16f4315d3a01c664ae819d8c0301`，该文件 SHA256 `cff0194fb689fe1faf49ebedd67adf6db31c2717722cfc376a8d7135bd07926a`（与计划 §4 记录一致，文件未变；主检出另有文档和路线图的未提交改动，未读取）。

## 两种不同的取消能力

| Reader 入口 | 现有行为 | 对应 TaskProgressDialog 的语义 |
| --- | --- | --- |
| `CancelImport` | 置 `cancel_import = true` 并调用 `cancelActiveTransfer()`，直接中断在途传输 | 这是应用执行的中断。对话框只应发出 `cancelRequested`；是否中断由 Reader 的端口决定，再用新快照确认。 |
| `CancelRemaining` | 置 `batch_cancel = true`，`ConfirmBatch` 的循环在项与项之间检查 | 这是“停止启动后续项”。在途项照常结束，未处理项不计作完成。 |

`ImportSelected` 在文件之间检查 `cancel_import`：已请求取消的文件标为“已取消”，传输完成后再检查一次，必要时调用 `/api/library/uploads/cancel`。这与组件合同一致：取消请求先由 owner 记下，是否生效由应用规则决定。

## 字段映射

| Reader 状态 | TaskProgressDialog 参数 |
| --- | --- |
| `.is_importing` 加当前阶段 | `state`：运行中为 `running`，收到取消后、停止前为 `cancelling` |
| 文件总数已知 | `mode: "determinate"`、`total`；总数未知时 `mode: "indeterminate"`、`total: -1` |
| 已处理的文件数 | `completed`；按“已导入 / 已取消 / 书库中已存在 / 导入失败”分别累计到 `succeeded`、`skipped`、`failed` |
| 每个文件的 `名称：结果` | `results` 的 `{id, label, state, message}`，`id` 用稳定的文件标识 |
| 一次导入会话 | `taskId`（如 `"import"`）和新的 `runId`；每次状态变化推进 `snapshotRevision` |
| `.import_results` 文本块 | 可由结果明细取代；组件按行显示状态词和错误详情 |

## 迁移时需要先满足的条件

1. **取消必须能被事件循环接收。** Reader 的 `ConfirmBatch` 是一个处理函数内的完整循环，`CancelRemaining` 的点击只能在循环让出时被处理。接入前要把逐项工作改为定时器或可等待的步骤推进，否则对话框只能演示“假取消”。[记录校验示例](../../../examples/task-progress/src/front/README.md) 的 Pulse 处理是这种推进方式的最小参照。
2. **取消请求与取消结果分开。** 组件发出 `cancelRequested` 时 Reader 立即记录待决状态，再调用现有中断端口，并用 `state: cancelling` 或 `cancelled` 的新快照确认。
3. **一次运行一个身份。** 每轮导入更换 `runId`，同一轮内 `snapshotRevision` 只前进；迟到的取消反馈不能影响下一轮。

以上均未在 Reader 中实施。
