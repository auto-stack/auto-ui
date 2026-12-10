# AutoUI PLAN-166 r2 终审

`review_scope: final`，`outcome: pass`。Codex 在同一会话冻结实现并完成复审。用户确认微软拼音移出 AutoPub 支持范围。r2 的 AC-01 由 AutoUI 核心和 AutoPub 消费事件回归覆盖。 [实施计划](../plans/archive/166-rust-editor-ime-undo.md)

受审实现 `10393f7b955bd6828336e3df4ee31d3f5a688502`，基线 `6ff32f60bfe3a51cbfc49a958ad9585e547d6c51`。从 r1 重放到 ACE 主线时，`git range-diff` 确认实现相同。重新准备与实测使用 AutoLang `f81dae3668`、AutoWeb `60ff12f`、AutoDown `6cdc263`，AutoPub 消费提交为 `74b4d76`。规范增量的 Git blob 为 `73ec47bd2ca91725d3d06d715c219cd94b6fd4f1`。 [规范](../specs/runtime/ace-package-widgets.md#native-rust-editor-ime-undo-and-redo-plan-166)

| 模块与用例 | 结果 | dev 准备与发现 | 用例二进制墙钟 |
| --- | --- | --- | --- |
| AutoUI `ime_commit_undoes_and_redoes_as_one_edit`、普通编辑、只读控制 | 3/3 | 175.232 s／0.352 s | 分别 1.853／0.560／0.594 s |
| AutoPub `editor_ime` 合成、换行、连续提交、选区 | 4/4，无忽略 | 127.848 s／0.444 s | 分别 1.946／0.504／0.496／0.505 s |
| AutoPub `workspace::e01_open_edit_save_reopen_round_trip` | 1/1，排除其他 4 项 | 8.843 s／0.483 s | 0.475 s |
| AutoPub 原生探针、原生工作区 | 各启动并排出四页 | 复用本轮 AutoPub dev 产物 | 分别 5.199／5.019 s，计至排版就绪 |

构建准备分别使用 `cargo test -p auto-ui-runtime --lib --offline -j 2 --no-run`、`cargo test --offline -j 2 --test editor_ime --no-run` 和 `cargo test --locked --offline -j 1 --test workspace --no-run`。整体资源等待 0.136 s，清理与端到端总用时未单独计时。新增核心和消费者用例均低于 10 秒。对照 r1 基线的 `abc中` 不可撤销，r2 可以分别撤销多字提交、保留回车并恢复选区。Windows 探针与工作区冒烟覆盖 ACE 迁移后的两个启动入口。其他输入法产品的实测情况未改变。

## r1 阶段检查记录

当时核心和消费者回归通过，真实微软拼音操作未完成。r2 由用户调整了验收范围。

实现提交 `7952da6fbce276423e25ef46640185e2a0a43a41`，基线 `42778ec7`，计划树 `C:/Users/zhaop/.codex/worktrees/ui-166/auto-ui`，分支 `codex/ui-166`。AutoPub 消费测试 `21f0890187be38833f074c06be0d35e9d048968f`。依赖 AutoLang `2e94fabda8`、AutoDown `6cdc263`、AutoWeb `ad00b68`。本轮 dev 构建使用自动解析的锁文件，AutoUI SHA-256 为 `9abec2a38dd5dddd2655ab8086f649a30424332be44f8d03964c014748645c23`，AutoPub 为 `f8740924bfeca0a4bfb27abbebf25f62db14e4710f4ae7880e26eb3dcc496fdc`。规范增量位于 [原生编辑器 IME 撤销与重做](../specs/runtime/ace-package-widgets.md#native-rust-editor-ime-undo-and-redo-plan-166)。

| 实际用例 | 结果 | 二进制进程墙钟 |
| --- | --- | --- |
| AutoUI `ime_commit_undoes_and_redoes_as_one_edit` | 通过。空提交、连续提交、换行后提交、选区替换、键盘和菜单撤销重做。 | 1.984 s |
| AutoUI `core_pipeline_types_selects_undoes_and_renders` | 通过。普通输入、撤销和渲染控制。 | 0.624 s |
| AutoUI `core_readonly_gates_mutating_keys_keeps_navigation` | 通过。只读控制。 | 1.227 s |
| AutoPub `preedit_keeps_text_and_commit_inserts_once` | 通过。合成期正文不变，提交一次，普通键入独立撤销。 | 2.040 s |
| AutoPub `ime_commit_undo_preserves_preceding_newline` | 通过。撤销保留换行。 | 0.530 s |
| AutoPub `ime_commit_should_be_undoable` | 通过。两次提交分别撤销和重做。 | 0.509 s |
| AutoPub `ime_commit_undo_restores_replaced_selection` | 通过。撤销恢复跨行文本和选区。 | 0.501 s |

核心准备命令为 `cargo test -p auto-ui-runtime --lib --offline -j 2 --no-run`，455.383 s，发现 0.278 s。AutoPub 最终定向准备命令为 `cargo test --locked --offline -j 1 --test editor_ime --no-run`，23.657 s，两个产物的二次发现 0.333 s。部分准备因其他构建任务等待 55.794 s、56.115 s 后退出。每个目标运行一个具名用例，其他用例由筛选排除。清理与端到端总用时未单独计时。前版失败对照、首次编译错误、首次用例筛选与夹具错误见计划记录。

该阶段修复版 AutoPub 打开临时 `paper.ad`，应用实测 120 DPI，旁车完成四页排版。用户从大纲定位引言并点入正文。工具发送的键盘输入未到达应用，未取得实际微软拼音提交及撤销证据。
