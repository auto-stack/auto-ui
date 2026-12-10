# AutoUI PLAN-169 r1 交付报告

2026-12-10 快进合入本地 `master`。交付提交与独立复审提交均为 `39e39cb7761c937a4a6a9a4e04bd7afbc54d4a0e`。正式规范 Git blob `372d63b7e35844597c8a338ef801865f1a8da8c7`，已从主干与工作目录回读核对。[规范](../specs/runtime/age-renderqueue.md) · [独立终审](../reviews/169-age-renderqueue-standalone-renderhost.md)

交付 Windows x64 本机 IPC 的 AGE RenderClient 与独立 RenderHost。应用进程处理 UI 和场景状态，宿主复用 RQ 会话与输入路由，通过 AGE SurfaceRuntime 合成 UI 和 3D。首版验证单一 AV 样例、未贴图静态网格、相机更新与资源回收。生产 AgeViewport、AutoOS 桌面和跨平台覆盖仍沿路线推进。[RQ 设计](../design/autoui/renderqueue-complete-fidelity.md#81-age-renderqueue) · [路线](../design/autoui/renderqueue-refactoring-roadmap.md#5-age-renderqueue-迁移)

终审候选 3 项 AGE 协议测试、53 项旧协议回归、8 项 Windows 前台用例与两项客户区对照通过。旧 Iced 宿主兼容、帧拒绝后的网格重传、同管道重开和断连回收均已核对。合并后从主检出用同一 debug 二进制和已落主脚本复跑真实点击，direct 2.244015 s，RQ 2.058452 s，对照 0.177962 s。两姿态均为 0 客户区像素差，3D 区各变化 11,766 像素。构建、用例计时和旧试跑见独立终审。

归档提交 `02942e0f`。四个计划专用工作树、实施分支、空组目录和 27.74 GB 计划暂存已清理，会话工作树附件已解除。验收命令、结果和哈希保存在归档计划与终审记录，暂存登记已关闭。

[归档计划](../plans/archive/169-age-renderqueue-standalone-renderhost.md)
