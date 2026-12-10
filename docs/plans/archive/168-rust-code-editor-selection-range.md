---
plan_id: PLAN-168
status: archived
completion_kind: delivered
feature_name: rust-code-editor-selection-range
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 2
total_steps: 2
depends_on: []
affects: [auto-ui, auto-pub]
supersedes_spec_components: [docs/specs/runtime/ace-package-widgets.md]
new_spec_components: []
touched_goals: []
---

# PLAN-168 · 补齐 Rust 代码编辑器选区端点与范围高亮

## 0. 变更摘要

承接 AutoPub G-04。复现、工具版本和截图索引见 [AutoPub 上游复现记录](../../../../auto-pub/docs/plans/evidence/upstream-gaps.md)。

## 1. 目标

对中英文、非 BMP 字符及跨行分别正反拖选，端点相符；显式高亮指定范围只改变视图，不修改正文、用户选区或历史。修订变化、清空和窗口关闭时清理。用生成的编辑器范围核对 AutoPub V-05。

## 2. 架构方案

沿用现有 Rust 组件、宿主和状态，复核 `crates/auto-ui-runtime/src/ui/code_editor/core/mod.rs` 的 `cursor_info`、按 key 的 Rust 接口和 `core/render.rs` 的装饰绘制。 暴露真实的选区端点，并提供把已核实的非破坏性高亮范围交给当前实例的能力。明确端点单位、方向、无选区、编辑导致失效和实例解绑契约。选区设置如与范围绘制共用入口，保留用户选区、查找、高亮与撤销的独立状态。

## 3. 技术栈

Rust、AutoUI Runtime、iced 原生组件入口。

## 4. 需求分析与背景调查

取号时 auto-ui 基线为 `17f39bcf`。AutoPub 005 在 `7fcbcde` 的 V-05 只证明光标所在块及页边标记，`code_editor_cursor` 的第三项是选中字节数，不能与光标合成可靠的区间。 用户于 2026-12-10 授权 AutoPub 005 复审交付，并为已确认的上游缺口取号。本计划记录上游的执行和验收入口，状态为草案。

## 5. 详细设计

暴露真实的选区端点，并提供把已核实的非破坏性高亮范围交给当前实例的能力。明确端点单位、方向、无选区、编辑导致失效和实例解绑契约。选区设置如与范围绘制共用入口，保留用户选区、查找、高亮与撤销的独立状态。

### 规范增量

| delta_id | 操作 | 位置 | 规则 | 验收 |
| --- | --- | --- | --- | --- |
| SD-01 | modify | `docs/specs/runtime/ace-package-widgets.md`、对应组件入口的现行规范 | 记录公开 Rust 组件入口上的行为及失效条件。 | AC-01 |

## 6. 测试设计

对中英文、非 BMP 字符及跨行分别正反拖选，端点相符；显式高亮指定范围只改变视图，不修改正文、用户选区或历史。修订变化、清空和窗口关闭时清理。用生成的编辑器范围核对 AutoPub V-05。 待执行。记录输入和依赖版本、可区分错误实现的对照以及实际用时。

## 7. 验收标准

| ID | 可观察的通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | 对中英文、非 BMP 字符及跨行分别正反拖选，端点相符；显式高亮指定范围只改变视图，不修改正文、用户选区或历史。修订变化、清空和窗口关闭时清理。用生成的编辑器范围核对 AutoPub V-05。 | work |

## 8. 执行步骤

有原生 TODO 工具时登记 T-01、T-02。后续使用 `D:/autostack/.wt/ui-168/auto-ui` 的计划树，分支 `plan-ui-168-dev`。

- [x] T-01 重放组件入口并冻结失败对照
  - owner_stage 为 work。用上述 AutoPub 既有用例和当前 AutoUI 版本对照，记录实际结果、精确代码位置及端点契约。关联 AC-01。
- [x] T-02 修复公开入口并验证 AutoPub 消费路径
  - owner_stage 为 work，依赖 T-01。按 §6 验收并记录移除兼容限制所需的 AutoUI 提交。关联 AC-01。

## 9. 复审记录

2026-12-10 取号。stage 为 new，PLAN-168 r1，outcome 为 pass（草案就绪），next 为 T-01。产品实现及测试待执行。

2026-12-10 用户授权实现并合入 168 以解除 AutoPub 005 的 G-04 阻断。stage 为 work，隔离树为 `D:/autostack/.wt/ui-168/auto-ui`，分支为 `plan-ui-168-dev`，基线 `17f39bcf`，配套 AutoLang `db9d8718e4`、AutoDown `8742af2`、AutoWeb `589326f`。已核对 `code_editor_cursor` 仅返回光标和字节数，范围着色此前只有查找。测试、复审和合入待完成。

2026-12-10 终审通过。stage 为 review，baseline 为 `3b284a55`，reviewed_commit 为 `b193c0af`，AC-01 和 SD-01 已核对，next 为 merge。核心用例及 AutoPub 消费回放见 [168 终审](../../reviews/168-rust-code-editor-selection-range.md)。

2026-12-10 合入 AutoUI `master`，交付快进到 `8bfd300b`，已核验 `b193c0af` 的祖先关系与当前规范。工作树暂供 AutoPub 005 同组验证，005 收口后清理。见 [168 交付报告](../../reports/168-rust-code-editor-selection-range.md)。

## 10. 待澄清事项

T-01 核实当前主检出与历史复现的差异，以当前公开 API 和原生组件程序结果确认接入边界。
