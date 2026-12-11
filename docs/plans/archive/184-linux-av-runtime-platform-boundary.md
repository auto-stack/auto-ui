---
plan_id: PLAN-184
status: archived
feature_name: Linux 的 AV 后端平台编译边界
author: [codex]
created_at: 2026-12-11
updated_at: 2026-12-12
plan_revision: 1
current_step: 4
total_steps: 4
depends_on: [PLAN-182, PLAN-183]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-184 Linux 的 AV 后端平台编译边界

OS-062 的 Windows/Linux 合并资源最小复现需要编译同一个 `auto-ui-runtime`。Linux 受检 ACE runtime 编译报告 32 条 Windows guest 引用错误，阻断 AV 自身的后端测试。相关关闭条件见 [OS-062](../../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md)。

## 合同

- Linux 编译同一个 AV 包和进程内资源 adapter。把 AC/A2R 的专用 guest 类型、调用和证据限定在 Windows。
- 拒绝 Linux 上显式选择未提供的 AC/A2R guest。保留 Windows 各臂原有选择、服务授权、证据字段与退出行为。
- 以计划 182/183 的同一个受检文件、上传和普通 JSON fixture 为验收。保持严格装配与零 TCP 的产品拓扑。

## 执行步骤

- [x] T-01 · 在健康的 Linux 环境复现平台编译错误。
- [x] T-02 · 补齐平台门并检查 Windows 原编译入口。
- [x] T-03 · 两端重放同一最小复现，记录默认工具 feature 的观察结果。
- [x] T-04 · 固定版本复审及回填 OS-062。

## 候选证据

独立 Linux WSL2 环境使用与 Windows 相同的 Rust 1.98.0。Linux 的默认 feature 工具完整构建并执行帮助。平台门保留 Windows 的 AC/A2R 编译和证据结构。组合 680e8c1b 与 AutoLang 482013b152 的 Windows、Linux 合并 AV 测试各 6/6，包含原进程内上传、文件和 JSON 能力，以及受检 List、上下文参数和多行文本。复审和发布仍待完成。

## 归档与双端终验

- Rebase 至 `auto-ui/master` 后，WSL2 `AutoOS-062-Linux` 通过 `cargo check --offline -p auto-ui-tools --lib`、`cargo test --offline -p auto-ui-tools --lib linux_executable_publication_rejects_corrupt_images`（1/1）、`native_proxy`（1/1）及 `av_backend`（12/13，仅 `017-chat` 基线 `pub` 拒绝）；Windows MSVC 原有 `auto-ui-runtime` 与 `auto-ui-tools` 能力保持完整。已通过独立复审。
