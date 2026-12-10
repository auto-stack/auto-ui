---
plan_id: PLAN-179
status: executing
feature_name: Native Rust Future 等待与子组件实例回调
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 0
total_steps: 5
depends_on: []
supersedes_spec_components: [docs/specs/runtime/component-and-store-instances.md]
new_spec_components: []
touched_goals: []
---

# PLAN-179 Native Rust Future 等待与子组件实例回调

## 0. 变更摘要

OS-062 消费已通过严格后端装配的 Notes 源时，Native Rust UI 发射中的等待表达式及同型编辑器回调导致 Windows 和 Linux 均无法编译。

## 1. 目标

完成用户授权的两项 AutoUI 修复。按现有 Future 契约保持等待顺序、结果及错误传播；同一组件类型的编辑与新建调用位各持自己的绑定和实例状态。由 OS-062 另行消费候选并验收产品。

## 2. 架构方案

从合法 Auto 源导出的 UI IR 到 Rust 生成产物验证完整链路。区分 Native Rust 合并、HTTP 客户端现有 API 适配和确实需要等待的路径，按实际生成函数契约发射。组件事件在生成视图时和对应调用位绑定，实例消息回到该实例及其父回调。

## 3. 技术栈

Auto 源及 UI IR，AutoUI Native Rust 生成器，Rust dev/test，Windows MSVC 与 Linux。诊断及产物归 D:/autostack/plan-artifacts/plan-179/auto-ui。

## 4. 需求分析与背景调查

基线 AutoUI 1b8235a4。入口在 crates/auto-ui-tools/src/rust_ui.rs 和 crates/auto-ui-compiler/src/ui_gen/rust.rs。ast_expr_to_rust 缺 Await 分支；child_callback_bindings 按类型归并。Notes 565cb09 的 app.at 包含 FpNoteEditor 的新建和编辑调用位；notes_store.at 等待点来自合法迁移。已生成的 OS-062 Rust 产物提供原失败对照。现行实例合同见 [组件与 Store 实例](../specs/runtime/component-and-store-instances.md)。产品证据见 [OS-062](../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md)。

## 5. 详细设计

源码调用位决定 Rust child 消息、状态和分派，复用既有 callback payload 与父 handler 投影。保持未知绑定的拒绝门和单实例行为。先追踪同步 API 适配与实际 Future 的返回和失败路径，再绑定等待实现。对无法合法发射的等待保留可读诊断。OS-062 的回移另做源码匹配与验证。

### 规范增量

SD-01 更新 docs/specs/runtime/component-and-store-instances.md 的 Native Rust 小节，描述修复实际支持的调用位身份、父消息回调及仍受约束的动态场景，AC-02。等待沿用 Auto Future 合同，AC-01。

## 6. 测试设计

| ID | 实际路径及断言 | 状态 |
|---|---|---|
| V-01 | 原生生成器从同一最小源发射连续 API 等待、成员访问和失败分支。Windows/Linux 编译并运行，断言请求顺序、返回值及失败后分支行为。 | 待测 |
| V-02 | 原生生成器从最小同型编辑器源码发射两个调用位。编译产物分别执行各自消息，断言状态、payload、回调及单实例/无效绑定对照。 | 待测 |
| V-03 | 运行受影响的原生生成及既有单实例 callback 检查，记录源与工具身份。 | 待测 |

## 7. 验收标准

- AC-01 · work · V-01 的合法等待保留原语义、可编译；非法形态保持明确诊断。
- AC-02 · work · V-02 双端核对两实例的绑定和状态，V-03 核对原有行为。
- AC-03 · review · 独立复核固定 revision 及 SD-01。
- AC-04 · merge · 按已审源码落地并回填 OS-062；产品完整回归仍按 OS-062 自身合同。

## 8. 执行步骤

实施树 C:/Users/zhaop/.codex/worktrees/ui-179/auto-ui，分支 codex/ui-179-native-rust-waits-callbacks。AutoUI 主检出持活动计划。

- [ ] T-01 · work · 追踪 API 产物、等待语义及子组件生成入口；冻结两条最小复现，AC-01/02。
- [ ] T-02 · work · 在真实入口修复两个投影及现有对照，完成 V-01/02 双端证据。
- [ ] T-03 · work · 跑受影响检查，冻结实现提交和 SD-01，回到 OS-062 消费。
- [ ] T-04 · review · 按 AC-03 复核。
- [ ] T-05 · merge · 按 AC-04 落地。

## 9. 复审记录

- 2026-12-10 · stage: new · auto-ui/PLAN-179 r1 · outcome: pass · next: work。已授权修复和双端验证。

## 10. 待澄清事项

T-01 核实不同原生客户端的失败值约定和已有动态调用位身份机制。交付时按实测披露各路径的证据。
