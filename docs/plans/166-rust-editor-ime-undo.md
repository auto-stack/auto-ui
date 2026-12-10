---
plan_id: PLAN-166
status: executing
feature_name: rust-editor-ime-undo
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 1
total_steps: 2
depends_on: []
affects: [auto-ui, auto-pub]
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-166 · 修复原生代码编辑器中文输入提交后的撤销

## 0. 变更摘要

承接 AutoPub G-02。复现、工具版本和截图索引见 [AutoPub 上游复现记录](../../../auto-pub/docs/plans/evidence/upstream-gaps.md)。

## 1. 目标

单行连续输入、已有换行后输入和替换选区分别执行合成、提交、Ctrl+Z、Ctrl+Y。撤销只恢复提交前的状态（含换行和选区）；重做只重放该次提交。真实 Windows 中文输入法与核心测试各留证。

## 2. 架构方案

沿用现有 Rust 组件、宿主和状态，复核 `crates/auto-ui-runtime/src/ui/code_editor/core/mod.rs` 的 `EditorInput::ImeCommit` 和编辑事务。 将一次提交纳入编辑器已有撤销事务，覆盖选区替换。预编辑只更新合成状态；确认提交进入同一历史，下游变更事件按现有语义产生。

## 3. 技术栈

Rust、AutoUI Runtime、iced 原生组件入口。

## 4. 需求分析与背景调查

取号时 auto-ui 基线为 `17f39bcf`。AutoPub 的 `cargo test --test editor_ime` 中的 `ime_commit_should_be_undoable` 是既有失败对照。2026-12-05 的真实输入法证据已复现 G-02。 用户于 2026-12-10 授权 AutoPub 005 复审交付，并为已确认的上游缺口取号。本计划记录上游的执行和验收入口，状态为草案。

## 5. 详细设计

将一次提交纳入编辑器已有撤销事务，覆盖选区替换。预编辑只更新合成状态；确认提交进入同一历史，下游变更事件按现有语义产生。

### 规范增量

| delta_id | 操作 | 位置 | 规则 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | `docs/specs/runtime/ace-package-widgets.md`、对应组件入口的现行规范 | 记录公开 Rust 组件入口上的行为及失效条件。 | AC-01 |

## 6. 测试设计

单行连续输入、已有换行后输入和替换选区分别执行合成、提交、Ctrl+Z、Ctrl+Y。撤销只恢复提交前的状态（含换行和选区）；重做只重放该次提交。真实 Windows 中文输入法与核心测试各留证。 待执行。记录输入和依赖版本、可区分错误实现的对照以及实际用时。

## 7. 验收标准

| ID | 可观察的通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | 单行连续输入、已有换行后输入和替换选区分别执行合成、提交、Ctrl+Z、Ctrl+Y。撤销只恢复提交前的状态（含换行和选区）；重做只重放该次提交。真实 Windows 中文输入法与核心测试各留证。 | work |

## 8. 执行步骤

使用 `C:/Users/zhaop/.codex/worktrees/ui-166/auto-ui` 的计划树，分支 `codex/ui-166`。

- [x] T-01 重放组件入口并冻结失败对照
  - owner_stage 为 work。用上述 AutoPub 既有用例和当前 AutoUI 版本对照，记录实际结果、精确代码位置及端点契约。关联 AC-01。
- [ ] T-02 修复公开入口并验证 AutoPub 消费路径
  - owner_stage 为 work，依赖 T-01。按 §6 验收并记录移除兼容限制所需的 AutoUI 提交。关联 AC-01。

## 9. 复审记录

2026-12-10 取号。stage 为 new，PLAN-166 r1，outcome 为 pass（草案就绪），next 为 T-01。产品实现及测试待执行。

2026-12-10 开工。用户已授权实现并合入 PLAN-166，再用真实中文输入法复验 AutoPub 001、002、004。AutoUI 基线为 `ab552bd9`，AutoPub 消费基线为 `0b2db80`。以该组合中既有的 `ime_commit_should_be_undoable` 冻结失败对照。AutoUI 主检出已有其他任务的未提交内容，本次使用独立计划树。

2026-12-10 T-01。AutoUI `ab552bd9` 与 AutoPub `0b2db80` 的既有 `editor_ime` 用例显式执行后失败，Ctrl+Z 后实际为 `abc中`，期望 `abc`。`ImeCommit` 调用 `insert_string` 时未开始或结束 ViEditor 事务。机器占用核对 0.150 s，独立 dev 准备 316.003 s，失败用例整进程 1.933 s。取证依赖 AutoLang `2e94fabda8`、AutoDown `6cdc263`、AutoWeb `ad00b68`。实现计划树已跟进 AutoUI 当时的 `master` `42778ec7`。

2026-12-10 T-02 开发取证。实现 `7952da6f` 已提交。AutoUI dev 准备 455.383 s，发现 0.278 s，新增 `ime_commit_undoes_and_redoes_as_one_edit` 通过（含进程启动 1.984 s），既有 `core_pipeline_types_selects_undoes_and_renders` 通过（0.624 s）。AutoPub dev 准备 21.065 s，发现 0.397 s，合成、连续提交、换行三个消费用例通过（进程分别 1.914、0.509、0.528 s）。选区新增用例最初注册键与公开查询所用的键不一致，在提交之前的断言失败（0.514 s），夹具已修正，待重跑。只读控制第一次筛选未匹配用例，待用实际用例名重跑。此前一次消费者编译因重命名后漏改元组字段失败（8.880 s），已修正后重新构建。

原生 AutoPub 验收稿已打开并真实排版。Windows 窗口实测 120 DPI。用户已从大纲跳到「引言」并点入正文。由于 Computer Use 输入未到达，真实微软拼音的单行、换行和选区操作需由用户在验收窗口执行。T-02 保持执行中。合入与 AutoPub 计划状态更新待实测。

2026-12-10 自动回归补齐。AutoUI 三项、AutoPub 四项通过。夹具用公开注册键后选区查询正常。验收绑定 AutoUI `7952da6f`、AutoPub `21f0890` 与同组依赖，准备和执行用时见 [阶段检查](../reviews/166-rust-editor-ime-undo.md)。真实输入法结果待回收。

## 10. 待澄清事项

T-01 核实当前主检出与历史复现的差异，以当前公开 API 和原生组件程序结果确认接入边界。
