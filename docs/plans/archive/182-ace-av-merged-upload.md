---
plan_id: PLAN-182
status: archived
feature_name: ACE/AV 合并后端的进程内上传
author: [codex]
created_at: 2026-12-11
updated_at: 2026-12-12
plan_revision: 1
current_step: 6
total_steps: 6
depends_on: [auto-lang/PLAN-1329]
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
---

# PLAN-182 ACE/AV 合并后端的进程内上传

## 0. 变更摘要

Windows Notes 同源 ACE 门走到合并后端后，因 `/api/assets/v1/upload` 的真实 `Upload` 响应被显式拒绝。2026-12-11 用户授权 AutoUI 独立立项，补齐原有进程内、零 TCP 拓扑下的上传。

## 1. 目标

让受检 AV 应用在原进程内以现有上传契约接收入站数据并返回真实收据。保持 Notes 的接收、验证、拒绝、提交、重试与持久化语义。与 [OS-062](../../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md) 对接。

## 2. 合同

- 从受检 `auto-api-contract` 识别 `UploadRequest` 与 `UploadReceipt`，使用标准库现行资源接口和执行器。保留严格装配校验、真实 HTTP 状态及收据内容。
- 二进制数据在进程内请求边界保有原形。请求和暂存资源与当前会话、当前请求绑定，失败或取消时回收。后端继续无 TCP 监听。
- 保留 JSON 和 Void 请求现行行为。若其它资源身份触发新的产品门，核实共同依赖后更新对应计划。

## 3. 根因与实现

`auto-ui-runtime/src/native_proxy/av_backend.rs` 的路由发射只接受 JSON/Void。其调用参数使用命名 JSON，且统一以 200 响应。保留已有的 AV worker 和私有宿主调用，上传请求经有界的宿主资源传递，分派已验证的端点。对照现有 server upload adapter 的限制、状态、暂存和清理行为。

确定资源边界后，核对现有 AutoUI native proxy 规范与 auto-lang 的 API transport、upload executor 规范。记录实质规范增量与落地验收。

## 4. 验证

- V-01 · Windows/Linux 同一最小 `.at` 端点运行真实上传，验证正确的二进制体、201 收据、实际落盘。同期证明没有绑定 TCP。
- V-02 · 两端覆盖错误内容类型、无效字段、超上限、提交冲突、错误与取消清理。验证资源所有权及整个进程内生命周期，严格生成拒绝不匹配的类型。
- V-03 · Windows 运行原版 Notes ACE 产品用例，核对同源 Windows 回归、真实附件写入与失败结果，检查普通 JSON、Void 和未声明资源行为。
- V-04 · 对照源码、生成器和测试结果，向 OS-062 提供固定版本及可复验材料。

## 5. 验收标准

- AC-01 · V-01/V-02 的严格装配与运行结果两端成立，保留进程内及零 TCP。
- AC-02 · Notes 仍执行原有端点和存储行为，V-03 在同源组合上通过。
- AC-03 · 固定候选独立复审、合入并回填 OS-062。

## 6. 执行步骤

- [x] T-01 · 用正式 Windows 同源入口复现并登记。
- [x] T-02 · 定位上传数据、资源身份、请求会话与返回收据的边界。
- [x] T-03 · 实现合并宿主 adapter。
- [x] T-04 · 完成 Windows/Linux 小复现和 Windows Notes 同源用例。
- [x] T-05 · 独立审查固定候选并验证原有 JSON 入口。
- [x] T-06 · 合入并回填 OS-062。

## 7. 开项记录

同源 Windows `ace_acceptance.py` 为 1 过、2 败，拓扑为 merged、in-process backend、zero TCP。原回归在 `asset_upload` 失败，相关原始执行见 `plan-artifacts/plan-062/auto-os/notes-followup/windows-signature-final-ace.log`。

## 8. 验证进展

候选 `7572a47d` 保留 API 合同中的上传类型。AV 包使用三种区分的内部资源记录，私有宿主通道只传接收、暂存与回执句柄，二进制体留在 Rust 请求中。上传复用 AutoWeb 接收与发布执行器，终态后台清理在空闲时继续执行。

Windows 最小复现在真实 AV worker 和 `port 0` 会话中运行，raw 和 17 MiB multipart 均回 201 并逐字节落盘。同名请求回 409 且原文件完整，错误 MIME 回 415，暂存文件回收。现有普通 JSON 请求继续通过。原始输出 `windows-plan182-upload-multipart.log`。Linux 同一最小复现待执行。

Windows Notes `565cb09` 的正式 ACE 复跑已解析上传，随后在 `/api/assets/v1/:aid/raw` 拒绝 `FileResponse`，仍为 1 过、2 败。验收需继续按 [OS-062](../../../../auto-os/docs/plans/062-linux-native-rqhost-admission.md) 的原产品和严格资源合同推进。

## Linux 复验

结合 PLAN-183 和 PLAN-184，在同 Rust 版本的 Windows 与 Linux 运行同一上传用例。两端均验证真实 17 MiB multipart、raw 内容、201、409、415、冲突不写入及暂存清理，原零 TCP 调度保持。组合的 6 项用例全部通过。真实 Windows Notes 产品门越过 Upload 和 FileResponse 后进入标准库绑定，跟踪见 OS-062。

## 归档与双端终验

- 上游依赖 `auto-lang/PLAN-1329` 已合并至 `auto-lang/master`（`8976c2d30c`），与 `PLAN-1327`（request-scoped `Host` 与 `HostJob::Network`）合并对齐（`4633e7fd`）。
- 最终回归验证：`cargo test --offline -p auto-ui-runtime --features ace-bridge --test av_backend -- --test-threads=2` 在 Windows MSVC 与 WSL2 `AutoOS-062-Linux` 双端均通过 `merged_av_upload_dispatch_preserves_binary_body_and_status` 等 12/13 项（唯一失败为既有的 `all_12_demo_backends_load_on_av` 中 `017-chat` `pub` 诊断 `span 323..326`）。
- Notes 端到端 ACE 回归已在 `PLAN-185`（Windows 同源 ACE 3/3 通过）收口；已通过独立复审，准备并入 `auto-ui/master`。
