---
plan_id: PLAN-134
status: archived
completion_kind: delivered
feature_name: 为每个 App 分配受管服务凭据
created_at: 2026-11-30
updated_at: 2026-11-30
plan_revision: 1
current_step: 3
total_steps: 3
supersedes_spec_components: [docs/specs/runtime/featurepack-daemon-hosting.md]
new_spec_components: []
touched_goals: []
---

# PLAN-134 · 为每个 App 分配受管服务凭据

主计划为 [AutoOS PLAN-082](../../../../auto-os/docs/plans/archive/082-auto-get-explorer-desktop-integration.md)。

D:/autostack/.wt/os-082/auto-ui · codex/ui-134-dev · 基线 9e6ef8e12f75450825f229360eea6bd9f716dd70。

在同一 daemon 声明中按可信注册 App ID 配置受管凭据引用。未授权 App 的后端启动具名失败。保留 Notes 的单凭据配置。验收两个独立 VM 后端以不同主体访问同一服务，并验证继承密钥与路由不泄漏。

- [x] 实现并验证产品或宿主改动。
- [x] 配合 OS-082 完成真实桌面联合验收。
- [x] 复审并交付。


## 规范增量

在 docs/specs/runtime/featurepack-daemon-hosting.md 增加可选的
`host.consumer_credentials`。键为从桌面注册表取得的 App ID，值为与
`host.credential` 相同的受管引用。映射必须非空，两个字段互斥。只向命中
的独立后端写入所选凭据，清除映射声明中的其他继承凭据环境变量。缺少消费身份、
未知 App 或引用不合法均拒绝投递。旧的单凭据字段保持兼容。

## 执行回执

2026-11-30 · 实现提交 `553e352cdb3c43ea9169f0120e2d6733065ffab5`。
`cargo test --offline --locked -p auto-ui-tools --features ace-vue --test plan133_managed_vm_backend`
8 项通过。覆盖单服务双主体、未知 App 拒绝、继承凭据隔离和旧单凭据配置。
OS-082 的真实 Vue 桌面同时运行两个独立代理，已完成任务提交、权限拒绝和文件定位。
最终复审及发布见下。


## 9. 复审记录

- 2026-11-30 · stage review · final · r1 · needs_fix · 审阅 553e352c
  对 9e6ef8e1，同一执行上下文重读源码。F-134-01：受管凭据解析失败和
  服务未就绪被标为 Offline。独立 Rust 后端沿旧行为继续启动且不清除继承配置，
  违背启用按 App 授权时不可回退的要求。旧 host.credential 的 Offline 行为保持。
  最小复验为真实健康服务加缺 policy、合法 policy 与旧配置对照，核验发布前提交。

- 2026-11-30 · stage review · final · PLAN-134:r1 · pass。与实施为同一会话，
  重新核对已提交源码和反例。曾在 6a322b2ded14bfa9b08a09170672d8c18bb429e4 编译和验收，再以
  git range-diff 验证三份补丁均等价重放于 c8c3b33df07e20cd6dd4616c0fc9b7e2c85adcbb。master 新增
  PLAN-099 仅影响独立的实验图形包与文档，未进入此次 Cargo 依赖树。最终复审
  提交 700eb974b9b24333b607e1c9ced69c22cd5df1df，规范增量 Git blob 74b420da4dbba9fccb8bc03a019874eec9b9f47a。
  F-134-01 闭合，服务未就绪或凭据文件缺失时 scoped 后端拒绝，旧单凭据保持
  Offline，非命中消费方的继承凭据被清除，未知 App 拒绝，两授权 App 各用独立主体。
  依赖 auto-lang fa42d2fa2c、auto-web 5d97406、auto-down 456c86a。
- 2026-11-30 · 验证。cargo test --locked --offline -p auto-ui-tools --features
  ace-vue --test plan133_managed_vm_backend --no-run -j 2，显式准备 69.974 秒。
  直接运行新增断言用例 1/1 通过（2.737 秒，测试内部 2.256 秒），同一
  执行件全模块 8/8 通过（14.685 秒）。无隐式构建。全量队列等待约十分钟后，
  在独立目标目录进行窄验证，未运行工作区全量回归。
- 2026-11-30 · stage merge · PLAN-134:r1。AutoUI master 快进到
  2fe9d5192497e108edd9ab8069a3a8f873942ed7，规范原文 docs/specs/runtime/featurepack-daemon-hosting.md
  回读 SHA-256 84dc1a8e70f3e08d69a9df2b66ed150724ce826d82d94dfd21cf00d5c95139e6。归档 3/3。发布标记 auto-ui-plan-134 指向交付提交。
  OS-082 完成复验后清理共享组中的构建树和证据。

- 2026-11-30 · 发布回读。GitHub master 1c483d298656ab34c19f37dc56c79f3691368212
  包含归档，auto-ui-plan-134 指向精确交付 2fe9d5192497e108edd9ab8069a3a8f873942ed7。
  OS-082 已用等价构建从主干重跑双代理、下载、定位和重启持久性，也验证了 Notes
  legacy 单凭据实际桌面路由。准备删除已登记的临时证据与 worktree。
- 2026-11-30 · cleaned。共享 os-082 组经 PowerShell 与 Git Bash 双 guard 检查，8 个检出、两个已合入开发分支和组目录已移除。已登记的 plan-134 证据全部折叠入归档后删除，临时 junction 只移除链接本身。无保留范围。
