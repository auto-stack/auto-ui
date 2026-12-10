# AutoUI PLAN-166 r2 交付报告

2026-12-10 已快进合入 AutoUI 本地 `master`，交付提交 `f72a93736e839b3fd9317a67ce4fc837e7bb429f`，受审实现 `10393f7b955bd6828336e3df4ee31d3f5a688502`，两项任务均完成。 [归档计划](../plans/archive/166-rust-editor-ime-undo.md)

把原生代码编辑器的一次 IME 提交纳入单个撤销事务。撤销可保留之前的换行，回退刚提交的选区替换时恢复原文本和选区。重做重放该次提交。 [编辑器规范](../specs/runtime/ace-package-widgets.md#native-rust-editor-ime-undo-and-redo-plan-166)

AutoUI 核心 3/3、AutoPub 编辑器 4/4、E-01 文件往返 1/1。AutoPub 探针和工作区分别启动并完成四页排版。回归基于 ACE 迁移后的主线。微软拼音移出 AutoPub 支持范围，验收覆盖编辑器接收的 IME 事件。各用例与准备时间见终审。 [终审记录](../reviews/166-rust-editor-ime-undo.md)

AutoPub 消费更新已推送到 `main`，远端核对为 `75105df`。归档提交 `0bb50092`。本计划的五个工作树和本轮暂存目录经检查后已清理，运行现有出版模板所需的历史 AutoMan 可执行文件按原有保留条件保存。
