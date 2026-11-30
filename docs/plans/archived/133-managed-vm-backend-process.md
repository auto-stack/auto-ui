---
plan_id: PLAN-133
status: archived
feature_name: AutoUI 桌面受管 VM 后端独立进程
author: [Codex]
created_at: 2026-11-30
updated_at: 2026-11-30
plan_revision: 1
current_step: 6
total_steps: 6
depends_on: [PLAN-083]
supersedes_spec_components: [docs/specs/runtime/featurepack-daemon-hosting.md]
new_spec_components: []
touched_goals: []
---

# PLAN-133 · AutoUI 桌面受管 VM 后端独立进程

## 0. 变更摘要

扩展实际桌面启动器，使明确选择独立进程的 VM 后端能走受管配置、独立启动、就绪确认和 App API 路由。该框架能力供 AutoGet 恢复 [PLAN-004](../../../auto-get/docs/plans/004-desktop-hosting-provider.md) 的 C-02 / AC-02。

## 1. 目标

- Windows 桌面从注册的 App 启动独立 VM HTTP 后端，调用真实 `src/back/api.at`，由宿主托管其就绪与回收。
- 依赖 daemon 的地址、非敏感配置和受管凭据只送入该 App 的后端子进程。由真实请求与服务回执证明配置真正被消费。
- 已有进程内 `api: "vm"`、普通 Rust 后端和 Notes 共享 provider 保持原行为。OS 082 所需的同一 daemon 按消费 App 选不同凭据另由组合承接。

## 2. 架构方案

桌面从包声明和应用注册得到后端模式 → 核验依赖 daemon 和受管配置 → 通过已有 VM 服务执行入口启动受管子进程 → 等待该子进程的 loopback 后端就绪 → 发布 App API 路由。拟定只对显式选用的 VM 后端启用独立进程。产品端地址、业务规则和 policy 语义仍由产品和 AutoOS 定义。

主改面是 auto-ui 工具启动与运行时托管。拟工作树 `D:/autostack/.wt/ui-133/auto-ui`，分支 `codex/ui-133-dev`。所需 AutoMan、AutoLang 或产品源码使用固定版本的真实检出。框架验收以有真实 `api.at` 和有权 daemon 的最小组合运行，AutoGet 004 最终交付不作为框架前置。

## 3. 技术栈

复用 `auto-ui-tools` 的 `DesktopBackends`、进程所有权与路由产物，复用 `auto-ui-runtime` 的 manifest、health 和 `HostBackendEnv`。使用 AutoMan 已有 `auto service --server vm -B <port>` 服务入口作为子进程候选，T-01 核对发行产物和语法。现有 `run_vm::start_vm_server` 起进程内线程，独立进程模式走实际子进程执行。

## 4. 需求分析与背景调查

| 来源 | 已观察事实 |
|---|---|
| AutoGet 004 的 T-01 回执 `D:/autostack/plan-artifacts/plan-004/t01/desktop-7-receipt.json`，SHA256 `d0858d9094ca35589eed6ecb6fa3ccf5d7f4efabe65158973aa7d38d90b9ee6c` | Rust 路线的 daemon 返回 200 / `downloads.fpack/1`，但生成后端报 E0308、E0423、E0433，桌面退出 1、无可用代理 |
| 同组 `desktop-8-receipt.json`，SHA256 `46893ce4890a4f5475737c5f3d98cad0a1fafcdb668cdca56529d2f624496dce` | `api: "vm"` 进入 `vm-inproc-session`，代理运输层 HTTP 200，业务体为 `service_unconfigured`，未发现独立后端和 daemon listener |
| 004 `test-hosting-3.log`，SHA256 `5f194f36576b77d8f60d5760d4d2839b8796f69db79a0c6f07db8cf31aff3c82` | 文件记录独立运行和托管服务用例 6/6。它说明服务、配置和独立代理有局部运行证据，桌面产品路径仍需验证 |
| [desktop_backends.rs](../../crates/auto-ui-tools/src/desktop_backends.rs)，004 pin `882df947`、本地 AutoUI `3e357cd3` | 两版本相关启动文件无差异。VM 分支先登记进程内 back-proxy session 后 `continue`。受管配置解析与子进程启动位于其后的 Rust 分支 |
| [osconfig_daemon.rs](../../crates/auto-ui-runtime/src/ui/osconfig_daemon.rs) 和 [托管规范](../specs/runtime/featurepack-daemon-hosting.md) | `HostBackendEnv` 已支持清除继承同名键、对子进程精确投递和敏感信息打码。进程内 VM 的全局 env 缺口已有文档 |
| [AutoMan 服务入口](../../../auto-man/crates/auto-man-runtime/src/http_service.rs)，探测工具基线 `30891a5) | `--server vm` 已分派到 `serve_vm`。优先复用此执行能力，框架改动集中在桌面怎么启动与路由 |

用户已授权根据 004 的阻塞决定并起草框架前置计划。现有 AutoUI 132 和 AutoGet 004 工作树及改动继续保留。本轮规划不产生框架实现或发布物。

## 5. 详细设计

- 在实际 `DesktopBackend::read` 和生成的后端描述中传递显式模式，T-01 定形声明键和 CLI 参数。未选择的 VM 后端继续走现行 `SessionSpec` 分支，独立模式进入该模式唯一的启动路径。结合非零端口、指定执行件、局部健康和有界启动判定，由工作阶段验证各支持组合。
- 复用 `resolve_declared_backend` 与 `apply_host_env`。确保 daemon 健康且配置可用之后，才按该 App 子进程命令投递。发布的路由只含必要的 URL 与路由标识。复用宿主进程所有权，仅回收自己启动的后端。已占用端口、缺少政策、错接口或启动失败产生具名诊断，保留失败前存在的其他进程。
- 路由指向真实 VM 子进程，正确处理原有 App 路由前缀。验收必须关注真实 POST 和业务回执，同时核对子进程监听身份。独立模式遇到配置错误不会落入进程内后端。未授权子进程、前端及日志不可观察敏感值。
- 最小框架 fixture 通过的发布候选需交 AutoGet 004 在既定树上复跑真实下载中心 AC-02。OS 082 后续分别验两个消费 App 对同一 daemon 的凭据选择，与该模式分开追踪。

### 规范增量

| delta_id | 动作 | 目标 | 前后规则和理由 | 验收 |
|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/featurepack-daemon-hosting.md` | 记录显式独立 VM 后端、启动顺序、配置与路由、失败和生命周期。旧轨语义继续适用 | AC-01–03 |

## 6. 测试设计

用当前真实桌面入口与预编译工具。夹具的 VM 后端运行普通 `.at`，受控本机 daemon 提供 policy 和可核对的业务回执。均已实施并留证，见 §11。

| 用例 | AC | 入口与判定 |
|---|---|---|
| V-01 | AC-01 | 从生产桌面启动显式模式应用。核对一个受管子进程 PID、App 独立端口、正确路由、健康版本和真实 POST。daemon 仅在合法凭据下写出业务回执，确认回执可读 |
| V-02 | AC-02 | 两个 App 用不同受管配置启动，两个独立 backend PID。各自命中授权回执，另一方或有同名继承 env 的负控不能获得该权限。前端与诊断中无凭据 |
| V-03 | AC-02 | 回放缺 policy、错版 daemon、端口占用、后端启动失败及关闭桌面。验证具名失败、无错误路由、占用者存活、自有后端收口 |
| V-04 | AC-03 | 普通进程内 VM 与已有 Rust 稳定入口复跑，Notes 单依赖和共享 provider 复验。用固定依赖和最小复跑说明支撑 AutoGet 004 的实际重验 |

## 7. 验收标准

| ID | owner_stage | 可观察结果 |
|---|---|---|
| AC-01 | work | 真桌面入口能按显式声明启动 VM HTTP 独立进程，从 App 路由执行真实 `.at` 并拿到业务回执 |
| AC-02 | work | 受管配置和秘密正确进入子进程。V-02、V-03 权限、失败、进程隔离和回收证据完整 |
| AC-03 | work | 进程内 VM、Rust 和 Notes 兼容用例通过。记录耗时、产物、依赖和可供 004 重验的启动凭据合同 |
| AC-04 | review | 独立复验 AC-01–03 和 SD-01，确认前置能力可经生产入口消费 |
| AC-05 | merge | 沉淀规范，交付可钉的框架提交及 AutoGet 004 的重验入口 |

## 8. 执行步骤

有原生 TODO 工具时登记 T-01 至 T-06。

- [x] T-01 固定桌面后端模式与可发行执行件
  - owner_stage: work。用现有失败回执和受检产物复现。核对 `desktop_backends.rs`、`run_vue.rs`、`vue.rs`、AutoMan 启动入口和安装路径，选定最小显式声明和启动方式。AC-01–03。
  - 证据：声明 = pac `back_process: "managed"`（仅 `api: "vm"`/缺省可用且要求非零 `back_port`；其他值/`api: "rust"`/无后端档/缺端口具名拒绝）；旧 bundle JSON 无 `process` 字段 = 未声明。执行件 = 本工具二进制自身（`current_exe`）的 `--internal-vm-http-server <api.at>` 臂：与 AutoMan `serve_vm` 同一服务入口（`resolve_service_config(development, listen 127.0.0.1:<port>)` → `reset_serve_state` → `service_launch` → `with_http_service_launch(run_entry_file)`），积木全在 auto-web / auto-lang-core，auto-ui 不引入 auto-man 依赖。选它而非拉起已安装的 `auto.exe service`：免安装路径解析、与启动器同版本同构建、宿主进程所有权可直接持有。单测 `desktop_backends::tests::managed_process_is_explicit_and_requires_vm_profile_with_port`、`managed_vm_ports_join_the_assignment_check` 通过。提交 `0dfb9ecd`。
- [x] T-02 接通受管子进程和路由
  - owner_stage: work。依赖 T-01。使用现有编排、配置和进程控制接口完成重用，落地 V-01。
  - 证据：`DesktopBackends::start_with(output, server_exe)`——`resolve_declared_backend`（与 Rust 分支同一入口；独立模式仅 `Ready` 可继续，`Invalid/Offline/NotDeclared` 具名拒绝，不沿用 Offline 不阻断）→ `TrackedSpawn` 逐键投递（`TrackedSpawn` 无 `Command` 句柄，与 Rust 启动器同序镜像 `apply_host_env`：先 `without_env` 再 `with_env`）→ `spawn_tracked(.., "vm-backend")` → 只认 `/__auto/health/ready` 2xx 的有界就绪（60s；子进程先退出具名失败并回收）→ 路由 `{id, target: http://127.0.0.1:<port>, strip: true}`。V-01 `plan133_managed_vm_backend::v01_managed_vm_backend_serves_real_api_from_its_own_process` 通过（1.27s）。提交 `0dfb9ecd`。
- [x] T-03 验证配置隔离、失败和回收
  - owner_stage: work。依赖 T-02。落地 V-02–03，核对真实子进程、daemon 副作用和兼容。
  - 证据：V-02 `v02_two_apps_get_isolated_managed_configuration`（2.47s，两个独立 PID 各自命中授权回执；宿主预置的同名继承地址/凭据/租户负控：daemon 侧无 `DENIED`、无继承租户；路由与 daemon 日志无凭据值）；V-03 `v03_configuration_failures_are_named_without_fallback`（5.89s：错版 daemon、离线 daemon、后端启动失败、缺 policy、声明非法、未登记 daemon 六种均具名拒绝、无监听无路由、daemon 存活）、`v03_occupied_port_is_named_and_the_occupier_survives`（0.04s，占用者存活）、`v03_desktop_close_reclaims_only_owned_backends`（1.27s，自有后端收口、端口可重绑、旁听监听与 daemon 存活）。变异核验：临时去掉子进程 env 投递后 V-01/V-02 变红（4 passed / 2 failed），还原后全绿。
- [x] T-04 跑真实产品入口和回归
  - owner_stage: work。依赖 T-02–03。完成 V-01–04，提交产物证据、用例耗时及 004 的重验手册。
  - 证据：见 §11（真实 `auto run --desktop` 回执、V-04、回归档、耗时表）与 §12（004 重验手册）。
- [x] T-05 独立复审
  - owner_stage: review。复核 AC-01–04 与 SD-01。
- [x] T-06 合入规范并交接
  - owner_stage: merge。完成 AC-05，更新后续消费计划的依赖版本并按流程归档。
  - 证据：见 §9 合并回执 `PLAN-133:r1`。AC-05 完成：SD-01 已在主干（`docs/specs/runtime/featurepack-daemon-hosting.md` §13），可钉框架提交 = 主干 `9e6ef8e1`（复审基线 `ee53ee6e` 的等价补丁 `962d8938` + 仅含 nextest 调度覆盖的 `9e6ef8e1`），004 重验入口 = §12。
  - owner_stage: merge。完成 AC-05，更新后续消费计划的依赖版本并按流程归档。

## 9. 复审记录

- 2026-11-30 · stage new · PLAN-133 r1 · pass · next work T-01。已核对 004 任务证据与 AutoUI 真实生产分流。测试尚未执行。
- 2026-11-30 · stage work · PLAN-133 r1 · outcome pass · worktree `D:/autostack/.wt/ui-133/auto-ui` · branch `codex/ui-133-dev` · base `3e357cd3` · code `0dfb9ecd`（实现+测试）、`561999be`（SD-01 规范）· deps `auto-lang fa42d2fa2c`、`auto-down 456c86a`、`auto-web 5d97406`（组内只读 detached 兄弟树，与 ui-132 同配对）；`auto-man 30891a5` 主检出（仅用其已构建 `auto.exe`，见 §11）· task_ids T-01–T-04 · evidence §11/§12 · blockers 无 · 统一回归（frozen union）待复审/合并所有者 · next_responsible_role review。
  - 就绪度：AC-01（V-01 + 真实入口回执）、AC-02（V-02/V-03 + 变异核验）、AC-03（V-04 + 兼容单测 + 回归档）work 侧完成；SD-01 已落工作树。无未结的 in-contract 发现。
- 2026-11-30 · stage review · review_scope final · reviewer = 独立复审子代理（与实现不同上下文；未改代码/计划）· PLAN-133 r1 · outcome **needs_fix** · worktree `D:/autostack/.wt/ui-133/auto-ui` · `codex/ui-133-dev` · reviewed `561999be` · base `3e357cd3` · deps 同上 · 发现：
  - **R-01（阻断）** 受管就绪复用 `probe_service_ready`（`rust_ui.rs:7374`：200 或 404 算就绪、204 算未就绪），与 SD-01 §13.2 第 4 步和 T-02 记录的"只认 2xx"不符；端口核验与子进程 bind 之间的窗口若被他人抢占，404 会被当作就绪并发布路由。
  - R-02（非阻断）子进程臂漏了 `serve_vm` 的 `src/front` → `AUTO_SOURCE_DIRS` 注入；`api.at` 的 `use types` 失败 `Module not found`。
  - R-03（非阻断）变异核验与冷构建声明的原始产物不可复现（复审者未重跑；其余回执/脚本/工具哈希、§10 默认 feature 缺陷、各用例耗时均经其独立核对一致）。
  - R-04（非阻断，范围外）`desktop_rust_backend_roundtrip_and_cleanup`（既有 ignored 门）在本组树布局下因 `auto-web-contract` 双副本 `links` 冲突无法起 Rust 后端——AC-03 的 Rust 真后端运行证据未取得，仅单测 + diff 审查覆盖。
  - R-05（非阻断）既有行为：启动失败不清理上次残留的 `desktop-proxies.json`；集成文件 `#![cfg(windows)]`；多 App 失败的回收只靠 `Drop`（审查正确，无独立用例）。
  - 复审自测：lib `desktop_backends::` 6/1 ignored 1.26s；`plan133_managed_vm_backend` 6 passed 11.14s（v01 1.374 / v02 2.520 / v03-config 5.884 / v03-close 1.257 / v03-port 0.033 / v04 0.061）；回归三件 22/5/0；默认 feature `cargo check` 56.3s 失败（证实 §10）。
- 2026-11-30 · stage work（修复 R-01/R-02）· PLAN-133 r1 · outcome pass · code `ee53ee6e`（工作树干净）· next review（针对性复审）：
  - R-01：受管路径改用自有探针 `managed_ready(port, pid)`——只认 `/__auto/health/ready` 2xx，且回执身份须是本子进程（`bound` = `127.0.0.1:<port>`，`instance_id` 以 `svc-<pid>-` 开头；定长/chunked 体均可）；404、204、他人实例、他人端口、坏 JSON、无监听一律未就绪。永久用例 `desktop_backends::tests::managed_ready_requires_2xx_and_the_child_identity`（正控 2 + 负控 6）。
  - R-02：子进程臂注入 `<pac.at 所在工程>/src/front` 到 `AUTO_SOURCE_DIRS`。永久用例 `plan133_managed_vm_backend::v01_backend_imports_front_modules_like_the_service_entry`（`use types` + `/api/limit` 经真实子进程返回 42，1.22s）。
  - SD-01 §13.2 第 3/4 步同步改写。
  - 修复后自测：lib `desktop_backends::` 7 passed / 1 ignored 1.25s；`plan133_managed_vm_backend` 两轮 7 passed（12.58s / 12.54s；v01-front 1.22、v01 1.26–1.32、v02 2.54–2.57、v03-config 5.97–6.09、v03-close 1.32–1.35、v03-port 0.05、v04 0.08–0.09）；回归三件 tool_process 22/9 ignored、resources_manifest 5、legacy_build_semantics 0/2 ignored。
  - 真实入口复跑：`desktop-2-receipt.json` SHA256 `d72e2736b6005e79b3b10b7b1d39491b148adb399c26cafc224ae92db2ed1bec`（工具 SHA256 `230dd1f9…`，`ee53ee6e` 构建）：路由 9.02s 就绪、子进程 PID 17944 = 监听 PID、vite 路由 200 `principal dl-todo`、daemon 回执/租户正确、日志无凭据、桌面退出后端口关闭、daemon 存活。
  - R-03 处置：变异核验原始日志未留存——以复审者独立核对一致为据，记录为"当时观测、不可复现"；后续变异核验一律把输出落到 plan-artifacts。R-04/R-05：范围外/既有，记入 §10，不在本计划修复。
- 2026-11-30 · stage review（修复后针对性复审）· review_scope final · reviewer = 同一独立复审子代理 · PLAN-133 r1 · outcome **pass** · worktree `D:/autostack/.wt/ui-133/auto-ui` · `codex/ui-133-dev` · reviewed `ee53ee6e46b07ac1121a5e80da9e6d529077b3f8` · base `3e357cd3` · deps `auto-lang fa42d2fa`、`auto-down 456c86a`、`auto-web 5d97406` · spec_inputs `docs/specs/runtime/featurepack-daemon-hosting.md` @ `ee53ee6e`（§13 = SD-01）· acceptance：AC-01 pass（v01、v01-front、`desktop-2-receipt.json` SHA256 `d72e2736…` 经其重算、工具 SHA256 `230dd1f9…` 与其测试所用同一二进制）、AC-02 pass、AC-03 pass（Rust 真后端运行证据边界同 R-04）、AC-04 pass、SD-01 pass、AC-05 merge-owned · findings：R-01/R-02 关闭；新增非阻断 **R-06** `chunked_first` 的 `from_str_radix` 接受前导 `+` 的块长度（宽松解析畸形帧，身份核验仍生效，不可能把路由发给陌生监听者）、**R-07**（fail-closed：过渡 1xx、前导 CRLF、chunk 扩展、跨 chunk 的 JSON 被拒后以 60s 具名超时收场；真实服务不对健康体发这些形态）· 复审自测：lib `desktop_backends::` 7 passed / 1 ignored，构建 1.34s + 测试 1.27s，墙钟 2.841s；`plan133_managed_vm_backend` 7 passed，构建 1.133s，测试 13.74s（cargo）/14.749s（墙钟）：v01-front 1.282、v01 1.397、v02 2.873、v03-config 6.308、v03-close 1.562、v03-port 0.085、v04 0.201；对 `managed_ready` 源文另做 22 例独立反例（无假接受）· pending_closeout_gates：`ee53ee6e` 上 auto-ui-tools 冻结统一回归（`--features ace-vue`）、AutoGet 004 AC-02 在钉定树上复跑 · next merge。

- **合并回执 `PLAN-133:r1`**（2026-11-30）· stage merge · outcome pass：
  - `prepared`：复审基线 `ee53ee6e`（r1 pass）；规范增量 = SD-01，目标 `docs/specs/runtime/featurepack-daemon-hosting.md`；delivery 候选 `f993cc37` = `ee53ee6e` + 仅一提交 `.config/nextest.toml`（给 `plan133_managed_vm_backend` 集成档 `threads-required = "num-cpus"`，PLAN-073 同纪律；实现/依赖未变，逐 delta 核对）。
  - 统一冻结门（merge 所有）：`cargo nextest run -p auto-ui-tools --features ace-vue --no-fail-fast`（工作树 `f993cc37`，deps 同复审）——378 条：365 passed / 13 failed / 20 skipped，60.1s。13 条失败全在本计划未触及的文件：`rust_ui::tests::delivery_*`×6（"投影修剪不完整——producer 清单结构漂移"）、`delivery_projection_strip_and_idempotent`、`p980_delivery_projection_strips_runtime_ace_bridge`、`project_display_reader_tests::display_reader_v01_managed_corpus…`（语料 123 < 140）、`image_viewer_component::vendored_closure…`、`rust_ui::tests::test_shell_pack_lib_freshness`、`plan980_ace_vue_tool_wiring`、`plan124_ace_vue_routes`。**基线复现**：在 `3e357cd3` 上跑同一组 25 条 → 恰好同样 13 条失败（12 passed / 13 failed），故为主干既有红灯，非本计划引入，未静默豁免——如实留红，待 owner 另行路由。本计划 7 条集成 + 8 条单测全绿。占用检查：开跑前机器空闲（此前另有 Plan 1167 示例构建、Plan 132 测试在跑，等待约 4 分钟；一次在他人负载下开跑的尝试使本计划 5 条夹具用例因 daemon 探针预算被挤占而假红，已用上述调度覆盖收口）。
  - `landed`：工作树 `D:/autostack/.wt/ui-133/auto-ui` 干净；`wt-guard.ps1` clean；`git rebase master` 后 range-diff `3e357cd3..f993cc37` vs `master..9e6ef8e1` 四提交全部 `=`（`0dfb9ecd→de1e43a1`、`561999be→dc014190`、`ee53ee6e→962d8938`、`f993cc37→9e6ef8e1`）；主检出 `git merge --ff-only codex/ui-133-dev`，`master = 9e6ef8e12f75450825f229360eea6bd9f716dd70`，无合并提交。
  - `canonical_verified`：主干 `9e6ef8e1` 含 `docs/specs/runtime/featurepack-daemon-hosting.md` §13，SHA256 `191e469450d4b2ed8a56d7e9f7a19b297e768fde9ccbde3238968a7577622ceb`。
  - `archived`：`docs/plans/archived/133-managed-vm-backend-process.md`，`status: archived`，T-01～T-06 全勾，`current_step: 6 / 6`，completion_kind = delivered。
  - `cleaned`：落地后复核工作树干净、`wt-guard.ps1` 再次 clean，移除前再确认 `codex/ui-133-dev` 已是 `master` 祖先；`git worktree remove` auto-ui 工作树（首次因门测试在内存压力下中止遗留的孤儿 `auto-ui-tool.exe` PID 9848 占用 `target` 失败，确认其可执行文件在本工作树后结束该进程并删除残留目录）、`git branch -d codex/ui-133-dev`、移除组内三个只读 detached 兄弟树（auto-lang `fa42d2fa`、auto-down `456c86a`、auto-web `5d97406`）、删除空组目录 `D:/autostack/.wt/ui-133`；`git worktree list` 与分支列表均无 ui-133 残留。构建中间体（约 20 GB `target`）随工作树删除，未回收。`D:/autostack/plan-artifacts/plan-133/` 整域删除（含规划草稿、真实入口回执、合并门日志、复审探针），留存证据已全部折入本文件；注册表 `.retention/policy.json` 记为 deleted-at-merge，无具名持有。
  - 部署观察（落地 ≠ 部署）：主检出 `target/debug/auto-ui-tool.exe`（`ccdd96b8…`，004 回执所记）早于本次交付，未重建；004 重验手册 §12 要求以 `--features ace-vue` 重建后使用。

## 10. 待澄清事项

- T-01 固定独立模式字段、App 代理端口和安装版 VM 执行件身份。若现有 AutoMan 入口覆盖不了已证实的必要能力，写明最小反例与 owner 后裁定对应前置。——**已定案**（见 T-01 证据）：字段 `back_process`、端口取 pac `back_port`、执行件 = 工具二进制自身的服务臂。
- **主干既有缺陷（非本计划引入，需 owner 另行路由）**：`3e357cd3` 上默认 feature 的 `cargo build -p auto-ui-tools --bin auto-ui-tool` 编不过——Plan 1128 的 `ase_gallery::todo_closure_files`（`ase_gallery.rs:223`）与 `iced/renderer/devtools.rs:5452` 引用了仅 `ace-bridge` 才存在的模块却未加 cfg。本计划全部构建/测试以 `--features ace-vue`（= `auto-ui-runtime/ace-bridge`）完成。owner：Plan 1128。
- **既有现象（仅记录）**：`auto build -d <todo 示例>` 在 11-19 构建的 `auto.exe`（`0.1.0+plan-890-…-gc879b3e`）下，工具进程 `work:build_ui` 线程在生成 API 胶水之后栈溢出退出；用主干 `auto-ui-tool.exe` 同样复现，与本计划改动无关。§11 的真实入口回执以"API 胶水已生成"为预生成判据并如实记录。
- **范围外、未改变**（复审 R-04/R-05）：既有 ignored 的 Rust 真后端门 `desktop_rust_backend_roundtrip_and_cleanup` 在组内兄弟树布局下因 `auto-web-contract` 双副本 `links` 冲突跑不起来（Rust 分支的运行证据仅单测 + diff 审查）；桌面启动失败不清理上次残留的 `desktop-proxies.json`（既有行为）。
- **范围外、未改变**：普通 run 模式 VM 服务的 `/__auto/health/ready` 恒 503 `starting`（Ready 只在 service 模式翻转，`http_server.rs:3266`）；`#[api] -> str` 的 VM 应答把返回串再编码一层 JSON 字符串；Rust 后端与进程内会话监听 `0.0.0.0`（受管 VM 后端按服务配置只绑 `127.0.0.1`）。

## 11. 工作阶段证据（2026-11-30）

### 11.1 真实产品入口回执（V-01 经 `auto run --desktop`）

- 命令：`python D:/autostack/plan-artifacts/plan-133/t01/real_desktop.py <scratch> <013-todo> <packages/themes> <desktop-host> <tool-exe> <auto-exe>`。脚本 SHA256 `1a7815409431054ae4a01cfdfb9089c16bc7e6e8891861f65e18e1b5312a3df1`；回执 `D:/autostack/plan-artifacts/plan-133/t01/desktop-1-receipt.json`，SHA256 `b807ac05ea29e6bbb9fabdce93357984dc4b70494990d60b723126da12016ae6`。
- 身份：`auto.exe` = `D:/autostack/auto-man/target/debug/auto.exe`（SHA256 `eddb2cce…`，`auto 0.1.0+plan-890-verified-r7-t19-116-gc879b3e`，11-19 构建）；`auto-ui-tool.exe` = 本工作树 `target/debug`（SHA256 `73486a18…`，`--features ace-vue`，经 `AUTO_UI_TOOL_BIN` 指向）；App = `examples/ui/013-todo` 拷贝，pac 改 `api: "vm"` + `back_port: 18133` + `back_process: "managed"` + `daemon: "dl-todo"`，`api.at` 追加 `POST /api/grant`（读 `DL_TODO_DAEMON`/`DL_FP_CRED`/`DL_TENANT` 调 daemon）；daemon = 脚本内受控 loopback 服务（`dl.fpack/1`，只在合法凭据下写回执）；desktop-host = `get-004` 组的 `auto-lang/examples/desktop-host` 拷贝到 scratch。
- 结果：
  - 真实桌面生成的 `desktop-backends.json` 行含 `"process": "managed"`（`vue.rs` 经 `DesktopBackend::read`）。
  - 路由 7.01s 就绪：`{"id":"dl-todo","target":"http://127.0.0.1:18133","strip":true}`。
  - 受管子进程：`auto-ui-tool.exe --internal-vm-http-server …\src\back\api.at`，PID 48132；`netstat` 该端口监听 PID = 48132（子进程即监听者）。
  - `GET /__auto/health/ready` → 200 `{"instance_id":"svc-48132-…","bound":"127.0.0.1:18133","profile":"development","config_hash":"3cc6cd57fc14c701"}`。
  - 经 vite 代理的真实路由 `POST /apps/dl-todo/api/grant` → 200 `{"ok": true, "principal": "dl-todo"}`；他人前缀 `/apps/other/api/grant` → 404。
  - daemon 副作用：回执 `grant dl-todo tenant=tenant-dl-todo`，尝试记录仅 `granted`——宿主环境预置的错误同名凭据/地址/租户未被使用。
  - 桌面日志与路由文件不含凭据值（受管值与继承值均未出现）。
  - 桌面树退出后：18133 端口关闭；daemon 仍应答 200。
- 预生成：`auto build -d` exit 1 / 1.34s（既有栈溢出，见 §10），API 胶水 `api.ts` 已生成并拷为 `src/back/api.ts`。

### 11.2 测试会话报告

| 测试模块 / 实际范围 | 结果与计数 | 准备/构建 | 发现 | 测试 | 清理 | 总墙钟 |
|---|---|---|---|---|---|---|
| `cargo test -p auto-ui-tools --features ace-vue --lib desktop_backends::` | 6 passed / 0 failed / 1 ignored（既有 Rust 真后端门） | 增量，含在 1.23s 内 | 未单测 | 1.23s | — | 1.23s |
| `… --test plan133_managed_vm_backend`（三轮） | 6 passed / 0 failed ×3 | 已预编译（同一 cargo 调用增量构建，<5s） | 未单测 | 10.96 / 10.99 / 11.19s | 含在各用例内 | 同左 |
| `… --test tool_process --test legacy_build_semantics --test resources_manifest` | tool_process 22 passed / 9 ignored；resources_manifest 5 passed；legacy_build_semantics 0 / 2 ignored | 含在 9s 内 | — | 0.24s | — | 9s（含编译） |

- 占用检查：运行 tools 集成档前，机器上另有他方 `cargo build -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window`（PID 47976/32192，另一工作树）在进行；本会话只跑受影响模块的小范围检查，未启动统一回归。统一 frozen union 留待复审/合并所有者。
- 复用证据（代码未触及）：auto-ui-runtime 的 `featurepack_daemon_hosting`/`featurepack_daemon_launch`/`featurepack_daemon_child_env`/`osconfig_integration`、`back_proxy_tests`——本计划只改 `auto-ui-tools`，runtime crate 零改动。
- 工具冷构建：`cargo build -p auto-ui-tools --bin auto-ui-tool --features ace-vue` 成功；默认 feature 构建失败为 §10 的主干既有缺陷。

新增用例（profile：dev/debug，`cargo test` 默认 test profile；耗时含夹具搭建、子进程与清理）：

| 用例 | 行为与判定 | 实测秒 | 结果 / ≤10s |
|---|---|---|---|
| `v01_managed_vm_backend_serves_real_api_from_its_own_process` | 独立 PID = 端口监听者；`/__auto/health/ready` 200 且身份 `profile=development`、`bound` 含该 loopback 地址；真实 POST 得 daemon 回执 `principal=dl-alpha` 与非敏感租户 literal；路由只含 id/target/strip；桌面关闭后端口关闭、daemon 存活 | 1.27 | pass / 是 |
| `v02_two_apps_get_isolated_managed_configuration` | 两个独立 PID 各为自家端口监听者；各自命中授权回执；宿主预置同名继承地址/凭据/租户负控——daemon 无 `DENIED`、无继承租户；路由按 App 指向自身端口且 `strip`；路由文件与 daemon 日志不含三种凭据值 | 2.47 | pass / 是 |
| `v03_configuration_failures_are_named_without_fallback` | 错版 daemon、离线 daemon、后端不可执行（就绪前退出）、缺 policy（不回显凭据）、声明非法、未登记 daemon：均具名拒绝、无监听、无路由，daemon 存活 | 5.89 | pass / 是 |
| `v03_occupied_port_is_named_and_the_occupier_survives` | 占用端口在起任何子进程前具名拒绝；占用者监听保持；无路由文件 | 0.04 | pass / 是 |
| `v03_desktop_close_reclaims_only_owned_backends` | 桌面关闭只回收自有后端（端口关闭、无遗留监听、端口可重绑）；旁听监听与 daemon 不受影响 | 1.27 | pass / 是 |
| `v04_plain_vm_app_keeps_the_in_process_session` | 未声明 `back_process` 的 `api: "vm"` 不起子进程，路由 `strip:false` 指向 back-proxy，`/apps/plain/api/ping` 经代理应答 7 | 0.05 | pass / 是 |

单测（新增 2 条，均 <0.1s，含在 1.23s 的 lib 档内）：`managed_process_is_explicit_and_requires_vm_profile_with_port`（声明矩阵与旧 JSON 兼容）、`managed_vm_ports_join_the_assignment_check`（受管端口并入唯一性/占用表）。

- 附带修正：`validate_assignments` 与逐 App 占用探测改为 300ms 有界连接（Windows 对空闲 loopback 端口的无界 `connect` 约 2s 才返回拒绝，原每 App 白付两次）；语义不变，Rust 分支同样受益。

### 11.3 交付物

- `crates/auto-ui-tools/src/desktop_backends.rs`：`DesktopBackend.process`、`managed_process()`、`DesktopBackends::{start, start_with, managed_backends}`、`spawn_managed_vm`、`wait_managed_ready`、`port_in_use`。
- `crates/auto-ui-tools/src/bin/auto_ui_tool.rs`：`--internal-vm-http-server` 臂。
- `crates/auto-ui-tools/src/lib.rs`：`desktop_backends` 模块公开（集成档经 `CARGO_BIN_EXE_auto-ui-tool` 以显式执行件入口消费）。
- `crates/auto-ui-tools/tests/plan133_managed_vm_backend.rs`：V-01～V-04。
- `docs/specs/runtime/featurepack-daemon-hosting.md` §13（SD-01）及 §5/§8/§11 增量。

## 12. AutoGet 004 重验手册

目的：在 004 既定树上复跑真实下载中心 AC-02，验证本框架的前置能力可被产品消费。

1. **钉依赖**：auto-ui = 本计划交付提交（合并后为主干对应提交）；auto-lang `fa42d2fa2c`、auto-down `456c86a`、auto-web `5d97406`（组内兄弟树布局 `../../../auto-lang/crates/…`）；auto-man 仅作 `auto.exe` 入口。工具以 `cargo build -p auto-ui-tools --bin auto-ui-tool --features ace-vue` 构建（默认 feature 在主干既有缺陷修复前不可用）。
2. **App 声明**（`apps/auto-get/pac.at`）：`api: "vm"`、`back_port: <非零，且不等于 daemon 端口>`、`back_process: "managed"`、`daemon: "<manifest 条目 id>"`。
3. **manifest 条目**（`apps.manifest`，`AUTO_OS_ROOT` 指向其根）：`id` 与 pac `daemon` 一致；`health_interface`；`host.env` 放非敏感 literal（如 `DOWNLOADS_TARGET_DIR`）；`host.credential` = `{env, path, principal, field}` 指向 OS 签发的 policy。地址键由条目 id 派生：`<ID 大写蛇形>_DAEMON=<url>`——004 的 `db.at` 现读 `DOWNLOADS_SERVICE_URL`，需改为读派生键（或在 manifest 条目 `host.env` 显式给出同名 literal；二者只能其一，同键冲突会被拒绝）。
4. **启动凭据合同**（子进程 env 全集）：`AUTO_HTTP_PORT=<back_port>`；`<ID>_DAEMON`、`host.env` 各键、`host.credential.env`=policy 解析值；继承环境中的同名键先被剔除；`AUTO_HTTP_BASE` 不继承。
5. **可观察判据**：
   - `desktop-proxies.json` 中该 App 路由 `target = http://127.0.0.1:<back_port>`、`strip: true`；`desktop-backends.json` 行含 `"process": "managed"`。
   - 进程表存在 `auto-ui-tool.exe --internal-vm-http-server …\src\back\api.at`，且 `netstat -ano` 中 `<back_port>` 的 LISTENING PID 等于它。
   - `GET http://127.0.0.1:<back_port>/__auto/health/ready` → 200，`bound` = `127.0.0.1:<back_port>`。
   - 经 vite 的 `POST /apps/auto-get/api/dc/submit` 返回业务回执而非 `service_unconfigured`；daemon 侧有对应主体的回执。
   - 桌面退出后 `<back_port>` 关闭；daemon（若由 manifest 拉起）按既有 detached 语义存活。
6. **预期具名失败**（任一即不应出现路由文件项）：daemon 未就绪/错版（`受管 VM 后端拒绝启动——…`）、policy 缺主体条目（含 `principal`，不含凭据值）、`api.at` 不可执行（`在就绪前退出`）、端口被占（`already in use`，占用者存活）。
7. **参考做法**：§11.1 的探针流程（隔离 `AUTO_DESKTOP_APPS` + `AUTO_OS_ROOT` 清单与 policy → `AUTO_UI_TOOL_BIN` 指向重建后的工具 → `auto run --desktop` → 读 `desktop-proxies.json` → 经 vite 前端端口 POST `/apps/<id>/api/...` → `netstat` 核对监听 PID = `--internal-vm-http-server` 子进程 → 结束桌面树后核对端口关闭、daemon 存活）；脚本本体已随 plan-artifacts 在合并时删除，按上述步骤重写即可（App 源可用 `examples/ui/013-todo` + 追加一个调用 daemon 的 `#[api]`）。

## 13. 关联说明

- OS 082 的"同一 daemon 按消费 App 选不同凭据"：V-02 已证明两个 App 对同一 daemon 各持不同 `principal` 凭据且互不可见；真实双 App 联合验收仍归 OS-082。
