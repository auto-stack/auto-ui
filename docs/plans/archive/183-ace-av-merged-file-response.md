---
plan_id: PLAN-183
status: archived
feature_name: ACE/AV 合并后端的进程内文件响应
author: [codex]
created_at: 2026-12-11
updated_at: 2026-12-12
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [PLAN-182, auto-lang/PLAN-1329]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-183 ACE/AV 合并后端的进程内文件响应

Windows Notes 同源 ACE 回归越过上传端点后，在加载 `/api/assets/v1/:aid/raw` 时报告 `ACE/AV backend does not support File`。本计划与 [OS-062](../../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md) 对接。

## 合同

- 按受检 API 合同识别标准 `FileResponse`。响应描述符留在当前宿主请求内，以私有类型句柄跨越 AV 调用边界。
- 使用 AutoWeb 现有文件服务执行路径、授权与响应决策。保留 GET、HEAD、条件请求、单范围、名称编码、Content-Disposition、错误状态与有界流关闭行为。
- 保持合并会话原进程内拓扑。普通 JSON、Void 与上传沿其现有入口验证。
- 在 Windows 和 Linux 用同一最小受检文件端点验证真实字节与状态。随后运行 Windows 原版 Notes ACE 同源门。

## 执行步骤

- [x] T-01 · 复现真实 Windows 同源阻断并登记。
- [x] T-02 · 接入受检 AV 资源和文件服务，验证非法资源声明被拒绝。
- [x] T-03 · 两端验证内容、状态、头、无体响应及关闭行为。
- [x] T-04 · 重跑 Notes 的 ACE 合并同源回归。
- [x] T-05 · 独立复审，合入并回填 OS-062。

## 候选证据

Windows 与 Linux 在组合 680e8c1b、AutoLang 482013b152 上各通过 6 项合并 AV 测试。文件入口验证 GET、HEAD、Range、条件验证器、下载名、找不到文件、不可满足范围、断流重读和严格拒绝 POST。上传同时通过 raw 与 17 MiB multipart 验证。Notes 仍在真实产品门上。多行文本的兼容边界保留了 LF 和 CRLF 语义，后端绑定另报标准库模块未接入，由 OS-062 债务台账跟踪。

## 归档与双端终验

- Rebase 至 `auto-ui/master`（含 `PLAN-1327`）并叠加 `4633e7fd` 后，`cargo test --offline -p auto-ui-runtime --features ace-bridge --test av_backend -- --test-threads=2` 在 Windows MSVC 与 WSL2 `AutoOS-062-Linux` 双端均通过 `merged_av_file_dispatch_*`（12/13，唯一失败为既有 `017-chat` `pub` `span 323..326`）。
- Notes 端到端合并回归已在 `PLAN-185`（Windows 同源 ACE 3/3 通过）覆盖并通过独立复审。
