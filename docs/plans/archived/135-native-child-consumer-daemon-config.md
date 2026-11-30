---
plan_id: PLAN-135
status: executing
feature_name: 原生子进程按 App 身份解析 daemon 宿主配置
author: [Codex]
created_at: 2026-12-01
updated_at: 2026-12-01
plan_revision: 1
current_step: 1
total_steps: 1
depends_on: [PLAN-134]
supersedes_spec_components: [docs/specs/runtime/featurepack-daemon-hosting.md]
new_spec_components: []
touched_goals: []
---

# [PLAN-135] 原生子进程按 App 身份解析 daemon 宿主配置

## 0. 变更摘要

桌面以 `launch: native` 启动声明了 `daemon:` 的 App 时，按该 App 的注册 ID 解析 daemon 的宿主配置。此前这条路径不带消费 App 身份，对声明了 `daemon.host.consumer_credentials` 的 daemon 一律判为 Invalid，原生进程因此拿不到服务地址与凭据。

## 1. 背景与授权

AutoGet 的共享下载服务从 [PLAN-134](archived/134-consumer-scoped-daemon-credentials.md) 起按 App 签发凭据。受管 VM 后端（Explorer、下载中心的代理）经 `DesktopBackends` 已带身份解析；`session.rs::ensure_manifest_daemon` 的原生子进程路径仍调用无身份的 `resolve_manifest_host_shared`。AutoScape 作为 AutoGet 的交接消费 App（AutoOS PLAN-083、AutoGet PLAN-007 T-03）由此拿不到配置。2026-12-01 用户在 AutoGet PLAN-007 的交付目标中选择扩展授权，由同一目标在各仓立项交付。

## 2. 改动

- `crates/auto-ui-runtime/src/ui/session.rs`：`ensure_daemon_if_declared` / `ensure_manifest_daemon` 增加 `consumer` 参数；`launch_app_outproc` 以 App 注册 ID 调用 `resolve_manifest_host_shared_for_app`，进程内路径保持无身份（凭据不写进程全局）。
- 单测 `scoped_daemon_resolves_for_a_named_consumer_only`：同一 manifest 下，无身份解析失败；`auto-scape` 得到 `AUTO_GET_DAEMON` 与 `AUTOGET_HANDOFF_CRED`；未声明的 App 得不到凭据。

## 3. 证据

- 2026-12-01（工作树 `D:/autostack/.wt/ui-135/auto-ui`，分支 `plan-135-dev`，基线 `c1e6bc77`；兄弟依赖 auto-lang `a79b74f15`、auto-web `5d97406`、auto-down `456c86a`）：`cargo test --offline -p auto-ui-runtime --features ace-bridge --lib scoped_daemon_resolves_for_a_named_consumer_only` 1/1（0.01s；冷构建 5m15s，target 放在 C: 盘，因 D: 盘已满）。该用例在同一 manifest 下证明：无身份解析失败；`auto-scape` 得到 `AUTO_GET_DAEMON` 与 `AUTOGET_HANDOFF_CRED`；未声明的 App 得不到凭据。`session.rs` 的改动随该构建一并编译通过。
- 独立复审（2026-12-01）：结论 NEEDS_FIX，无阻塞项。已处理：单测注释夸大覆盖范围（已改为如实描述）。记录为已知限制：`launch_app_outproc` 以调用方的启动名作为消费 App 身份，注册表解析器有“按目录名兜底”，目录名与注册 ID 不同的 App 按目录名启动时身份不匹配；修正需给 `LaunchSpec` 增加注册 ID 字段并改动全仓约百处逐字段字面量，不在本计划范围，列为后续项。AutoScape 的注册 ID 与目录名相同，不受影响。
- 未覆盖：经桌面 `launch_app_outproc` 实际启动原生子进程并观察其环境（需要含本改动的桌面构建与解锁的桌面），归 AutoGet PLAN-007 T-04。

## 4. 工作记录

- `stage: work | plan_id: PLAN-135 | plan_revision: r1 | outcome: pass | worktree: D:/autostack/.wt/ui-135/auto-ui | branch: plan-135-dev | base_commit: c1e6bc77 | task_ids: 改动与单测 | next_responsible_role: review`

- 2026-12-01 · stage review | review_scope: final | plan_id: PLAN-135 | plan_revision: r1 | outcome: pass | worktree: D:/autostack/.wt/ui-135/auto-ui | reviewed_commit: b6b5879f（变基后 3834313f） | findings: 无阻塞；应修 2 条——消费 App 身份取调用方的启动名（按目录名启动且目录名≠注册 ID 时不匹配，记录为已知限制）、单测注释夸大覆盖范围（已改）；备注：进程内 App 对按 App 签发的服务仍拿不到地址（既有行为，非回归）。

- `stage: merge | plan_id: PLAN-135 | plan_revision: r1 | outcome: pass | delivery_commit: master 快进 | spec: docs/specs/runtime/featurepack-daemon-hosting.md | archive: docs/plans/archived/135-native-child-consumer-daemon-config.md | next: done`

- 2026-12-01 · 追加覆盖（AutoGet PLAN-007 T-04）：`featurepack_daemon_launch.rs::scoped_daemon_resolves_each_native_consumer_through_the_real_manifest`——按 AutoOS 清单的生产形状（共享服务由自己的条目声明，`consumer_credentials` 同时含下载中心、Explorer、AutoScape；消费方条目不带 `daemon`），以真实拉起并做健康核验的服务，验证原生子进程解析路径所调用的同一入口：带 App 注册 ID 得到各自地址与凭据（`AUTO_GET_DAEMON` / `AUTOGET_HANDOFF_CRED`、`DOWNLOADS_FP_CRED`），不带 ID 或未获授权的 App 得不到任何配置，凭据不写入本进程，服务只拉起一次。用例 1.69s；同文件既有 `u06` 2/2 通过（3.49s）。
