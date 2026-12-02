---
plan_id: PLAN-141
status: archived
completion_kind: delivered
feature_name: Windows 受管 AutoGet 服务身份核验
author: [Codex]
created_at: 2026-12-02
updated_at: 2026-12-02
plan_revision: 1
current_step: 5
total_steps: 5
depends_on: [PLAN-134, PLAN-135]
supersedes_spec_components: [docs/specs/runtime/featurepack-daemon-hosting.md]
new_spec_components: []
touched_goals: []
---

# PLAN-141 Windows 受管 AutoGet 服务身份核验

## 0. 变更摘要

AutoUI 负责在投递受管配置前，将 AutoGet 健康结果绑定到实际监听端点的受管进程。AutoOS 用正式桌面入口验证按 App 投递及服务生命周期，关闭 `OS082-DAEMON-IDENTITY`。交付可供 AutoScape 017 T-03 消费的身份接口和版本组合。

## 1. 目标

- 宿主在向已登记的消费 App 投递凭据前，确认目标端点由当前受管 AutoGet 实例持有。首次启动、复用合法实例和服务重启均有可验证的结果。
- 对身份不可证明、身份冲突或不可达的服务，关闭受管下载能力并给出具名结果。AutoScape 的桌面启动和原有浏览器下载路径可用。
- 在正式装配验证 AutoScape 原生进程，以及 AutoGet 下载中心和 Explorer 的既有代理入口。命名配置、健康接口和按 App 签发继续沿用现行合同。首版覆盖 Windows 正式桌面及 AutoGet 已声明的 IPv4 回环端点。

## 2. 架构方案

**阶段 A · AutoUI 宿主。** 让共享 daemon 的就绪结果携带可验证的实例身份，沿运行时配置投递链路消费。服务接口健康、实例属于受管启动或可信复用、实际监听归属，以及消费 App 授权均满足后才允许投递。AutoGet 的严格校验启用方式由 T-01 定案，保留其他 daemon 的既有兼容模式。

**阶段 B · AutoOS 装配。** 使用正式桌面宿主、`apps.manifest`、策略签发和已固定的真实 AutoGet 产物。沿用 OS-083 登记的 `auto-scape` 主体，并对已有下载中心和 Explorer 路径回归。按联验结果调整必要的配置信息和版本引用。AutoScape 的确认界面、下载状态机、唯一任务与结果定位由 017 T-03 验收。

## 3. 技术栈

AutoUI Rust 运行时、Windows 桌面原生子进程及独立后端、FeaturePack 宿主托管、AutoGet 发布代理。工作树拟用 `D:/autostack/.wt/ui-141/auto-ui` 和分支 `codex/plan-141-dev`。AutoOS 如需修改，沿用同组 `D:/autostack/.wt/ui-141/auto-os`，各自记录 base 与 SHA。证据放 `D:/autostack/plan-artifacts/auto-ui/plan-141/`，隔离生产策略、凭据与真实用户下载目录。

## 4. 需求分析与背景调查

2026-12-02 用户要求在 AutoUI 独立立项，并授权相关仓库配合；随后以 `/goal 完成计划141` 授权端到端交付（工作树实施、复审、有界修复与合入归档）。启动实施基线：AutoUI `87ffcdcb`（工作树 `D:/autostack/.wt/ui-141/auto-ui`，分支 `codex/plan-141-dev`）、AutoOS `0f99cc8`、AutoGet `c3ff7e2`、AutoScape `0f403bb`（017 分支 `ed6de0fd`）。

- AutoUI 起草基线 `87ffcdcb`。134/135 已交付按 App 投递与原生子进程接线，现行规范允许共享 daemon 在健康通过而 marker 缺席时复用。严格身份绑定需要用于 AutoGet 的明确规则。[宿主规范](../../specs/runtime/featurepack-daemon-hosting.md) · [134](134-consumer-scoped-daemon-credentials.md) · [135](135-native-child-consumer-daemon-config.md)
- 已确认 `daemon_instance.rs::ensure_shared_io` 的快速复用、锁内复用和等待者路径都调用 `verify_owner`。它检查实例标记的一致性，允许缺席。现有锁内启动逻辑由宿主调用 `InstanceMarker::write_for`，记录的是调用方进程身份。T-01 必须用真实 AutoGet 产物区分宿主、启动包装进程和端口 owner。
- `osconfig_daemon.rs::resolve_manifest_host_shared_inner` 目前以 `DaemonStatus::Running(url)` 为依据进入 `host_backend_env_for_consumer`。原生子进程由 `session.rs::ensure_manifest_daemon` 汇入此路径。T-01 同时梳理下载中心与 Explorer 的独立后端入口及子进程环境应用规则。
- AutoOS 起草基线 `0f99cc8`，AutoGet `c3ff7e2`，AutoScape `0f403bb`。AutoScape 017 分支已消费 `AUTO_GET_DAEMON_PID` 并在带凭据请求前核对监听归属。此键是下游兼容入口候选。若需要额外的实例身份或不同接缝，T-01 给出接口契约、迁移影响与 017 的更新要求。[AutoOS 身份债务](../../../../auto-os/docs/plans/DEBTS.md#os-082-下载服务身份核验closed2026-12-02autoui-plan-141) · [OS-083](../../../../auto-os/docs/plans/archived/083-autoscape-autosget-handoff-consumer.md) · [AutoGet 004](../../../../auto-get/docs/plans/archived/004-desktop-hosting-provider.md) · [AutoScape 017](../../../../auto-scape/docs/plans/017-download-product-integration.md)

## 5. 详细设计

| 运行路径 | 约束与判定 |
|---|---|
| 就绪与归属 | 用真实受管启动或可信复用来源建立实例身份，核对预期端点、监听者、当前实例存活与进程生命周期。已有健康版本探测继续作为就绪条件。将以前没有证据的占用者明确判为身份不可验证。 |
| 投递与继承 | 已验证实例、目标地址、消费 App ID 与对应受管凭据作为同一次投递结果。严格核验拒绝时剔除陈旧继承值，服务地址、身份与凭据只在有效配置中发给所选独立进程。诊断和证据只记录状态与公开身份。 |
| 并发与重启 | 同一端点的并发消费者沿单实例门使用当前已验证实例。旧 marker、进程退出、端点易主、旧代次和 PID 复用等情况必须重新判定。短暂不可验证期间不发放受管配置。T-01 明确资格判定和使用之间的生命周期边界，以及下游需承担的重新校验。 |
| 正式装配与回退 | AutoOS 采用已核验宿主版本和按 App 授权，错误服务身份被具名拒绝。AutoScape 启动并可走 WebView2 原下载。既有下载中心和 Explorer 能读取各自授权的任务，凭据保持隔离。 |

T-01 输出一次有界接缝结论，包含首次启动和合法复用如何建立受管身份、实际监听者如何核验、重启如何失效、身份字段及消费者重新校验规则。用两个真实进程和生产解析入口证明身份来源与监听记录可以对照。若现有发布代理无法提供可信归属，先记录具体缺口和最小必要的 AutoGet 配合，再进入依赖该接口的实现。

### 规范增量

| delta_id | 操作 | 目标 | 交付后规则 | 理由 | 验收 |
|---|---|---|---|---|---|
| SD-01 | modify | `docs/specs/runtime/featurepack-daemon-hosting.md` §3、§5、§6、§10–11 | 增加 AutoGet 严格身份绑定、拒绝投递、生命周期及消费接口，并界定已有兼容模式的适用范围。 | 就绪、实例身份与消费授权分别具备可验证的来源。 | AC-01–03 |
| SD-02 | modify | AutoOS `docs/specs/communication/downloads-featurepack-hosting.md` 和 `docs/plans/DEBTS.md` | 沉淀正式 AutoGet 装配的版本、身份接口及关闭证据，明确 017 能消费的内容。 | 以正式链路对照确认债务关闭。 | AC-04、AC-06 |

## 6. 测试设计

以下用例待执行。使用隔离的本地端口、数据目录和测试授权策略。AutoUI 从实际 `resolve_manifest_host_shared_for_app` 与子进程投递复测，沿用已有真进程夹具。计划入口为 `cargo test --offline -p auto-ui-runtime --features ace-bridge --test featurepack_daemon_hosting --test featurepack_daemon_launch --test featurepack_daemon_child_env -- --test-threads=1`。另复跑现有 `--lib scoped_daemon_resolves_for_a_named_consumer_only`。T-03 将正式桌面启动命令、构建版本和证据位置写入收据。

| 用例 | 验收 / 所有者 | 可观察结果 |
|---|---|---|
| V-01 合法启动与复用 | AC-01 · T-01/T-02 | 真 AutoGet 首启时受管理的监听者身份与子进程配置一致。第二宿主复用同一实例，无重复启动。分辨宿主/包装进程 PID 与服务监听 PID。 |
| V-02 身份拒绝 | AC-02 · T-02 | 隔离夹具以同一接口版本报告健康，但无法证明是受管服务。宿主拒绝受管配置，监听者收到的带凭据请求数为零。分别对照身份缺失、陈旧标记、不匹配端点和查询失败。 |
| V-03 生命周期与隔离 | AC-03 · T-02 | 真服务退出及重启后旧代次失效，只有新身份验证通过后恢复投递。覆盖陈旧继承环境、未登记消费 App 与既有其他 daemon 兼容回归。断言子进程实际环境和服务侧请求计数，不在产物中保留凭据值。 |
| V-04 真实桌面装配 | AC-04 · T-03 | 从 AutoOS 正式入口启动 AutoScape、Explorer、下载中心。核对消费主体与真实监听者、有效和失败身份可观察结果。服务身份失败时 AutoScape 能启动，浏览器原下载落盘且服务未收到凭据。验证下游可读出的实际身份及版本。 |

## 7. 验收标准

- AC-01 · work。V-01 证明首次启动和合法复用能把健康结果绑定到受管监听者，并给出 017 可读的身份接口。
- AC-02 · work。V-02 证明同版本的未验证服务以及无法判断归属的端点均拿不到凭据。
- AC-03 · work。V-03 证实旧身份失效、合法重启恢复、消费 App 隔离及既有调用方兼容。
- AC-04 · work。V-04 通过正式入口的正控和负控。给出 AutoUI、AutoOS、AutoGet 的可消费提交或发行产物，以及 AutoScape 客户端条件与 017 T-03 复测入口。
- AC-05 · review。独立复核身份判断和投递的真实调用链、窗口装配证据、兼容边界与规范增量。
- AC-06 · merge。归档实证并落地 SD-01/02。按 V-01 至 V-04 的实证更新 `OS082-DAEMON-IDENTITY`，将交付引用交给 017。

## 8. 执行步骤

开始实施时，如当前工具提供任务列表，先登记以下 ID。

- [x] T-01 核实受管身份和下游接缝
  - owner_stage: work。阶段 A。按 §4 确认真实二进制与启动链。用 V-01 的首次启动和复用观测形成 §5 接缝结论，圈定涉及的桌面消费者与生命周期约束。绑定 AC-01。
  - **T-01 接缝结论（2026-12-02 实证收口）**：
    - **真实二进制与启动链**：核对 `auto-get/src/bin/downloads_service.rs` 与 `auto-os/apps/auto-get/dist/downloads-service.exe`（SHA-256 `373C2871B7022E39BBCDB4E587987FE2BC723F80F3FBD559293E7B3C5187C2CD`）。服务为单进程直绑 `TcpListener::bind("127.0.0.1:<port>")`，无中间包装器。实证隔离启动（宿主 PID `51372`，spawn PID `18684`，`Get-NetTCPConnection` 监听 PID `18684`，`GET /api/health` 返回 200 `{"interface":"downloads.fpack/1","status":"ok"}`；另一次启动宿主 PID `51212`，spawn/监听 PID `41576`，映像路径 `D:\autostack\auto-os\apps\auto-get\dist\downloads-service.exe`，`StartTime` FILETIME `134406685464053663`）。现有发布代理无需改动，AutoGet 配合需求为零。
    - **严格校验启用与兼容边界**：在 `ManifestDaemon` 新增可选字段 `strict_identity: bool`（`#[serde(default)]`，缺席为 `false`，保留 Notes/musk/jade-garden 及既有无 `bin` 测试的兼容模式）。启用 `strict_identity: true` 时，`validate()` 强制要求同时声明 `health_interface` 与非空 `bin`；非 Windows 平台 fail-closed。AutoOS 在 `apps.manifest` 的 `auto-get.daemon` 显式开启 `"strict_identity": true`。
    - **受管身份建立与可信复用**：`RealDaemonIo::spawn_with_identity` 在释放子进程句柄前经 `child.as_raw_handle()` 采集 `(pid, GetProcessTimes creation_time, QueryFullProcessImageNameW normalized image_path)`。锁内轮询 `Ready` 后，必须经 Windows `GetExtendedTcpTable(AF_INET, TCP_TABLE_OWNER_PID_LISTENER)` 确认 `127.0.0.1:<port>` 存在唯一精确回环监听者（且无 `0.0.0.0:<port>` 冲突）且监听 PID 等于刚启动的子进程 PID，并复核进程存活（`WaitForSingleObject == WAIT_TIMEOUT`）、创建时刻与规范化 `bin` 路径一致，随后原子替换写入 `InstanceMarker`（记录服务监听 `pid`、`host_pid`、`process_creation_time`、`executable_path`、`generation`）。复用时绝不允许 marker 缺席，须完整核对健康裁决、marker 身份字段、TCP 监听者归属、存活、创建时刻（防 PID 复用）与映像路径；快路径核验未就绪时先落入单实例锁门避免与并发赢家写 marker 竞态，锁内终判失败则具名拒绝且不 spawn。端口 `NoListener` 时先清除旧 marker 再重启并递增 `generation`。
    - **投递接口与陈旧继承剔除**：核验通过后，向独立进程投递 `<NAME>_DAEMON`、`<NAME>_DAEMON_PID`（`auto-get` 派生为 `AUTO_GET_DAEMON_PID`，与 AutoScape 017 现有消费键逐字兼容）与对应消费 App 凭据；`HostBackendEnv` 附公开 `verified_instance`（不含凭据）。覆盖三个桌面消费入口：AutoScape 原生子进程（`session.rs::launch_app_outproc`）及下载中心/Explorer 受管 VM 后端（`desktop_backends.rs::spawn_managed_vm`）。严格核验失败时：`spawn_managed_vm` 具名拒绝启动代理；`launch_app_outproc` 允许 AutoScape 正常启动回退浏览器原下载，但向 `spawn_exe_child` 传入纯剔除清单（`host_strip_env`）强制移除陈旧继承的 `AUTO_GET_DAEMON`、`AUTO_GET_DAEMON_PID` 及全部声明凭据键。
    - **生命周期边界与下游重新校验**：宿主在子进程启动投递时刻担保端点归属，不动态改写已运行子进程环境。AutoScape 017 在每次带凭据请求前按 `GetExtendedTcpTable` 重新核对监听 PID == `AUTO_GET_DAEMON_PID`，不符即零请求并回退浏览器原下载；下载中心与 Explorer 的受管 VM 后端受桌面启动门保护，服务重启时按现行合同随同重启桌面代理（VM 标准库暂无 TCP 表查询 FFI，记入规范边界）。
- [x] T-02 实现投递前身份校验
  - owner_stage: work。阶段 A，依赖 T-01。沿 `daemon_instance.rs`、`osconfig_daemon.rs`、原生子进程及独立后端入口接线。回放 V-01 至 V-03 和既有套件。绑定 AC-01–03。
  - **T-02 交付与证据（2026-12-02）**：
    - 提交：`7183f77718765e8a933c1a2dd333e0f10cd38f4f`（分支 `codex/plan-141-dev`，工作树 `D:/autostack/.wt/ui-141/auto-ui`，基线 `87ffcdcb`；兄弟依赖 `auto-lang 42f176505f`、`auto-web 5d97406`、`auto-down ae969d0`）。
    - 改动：`app_registry.rs`（`strict_identity` 与 `validate()`）、`daemon_instance.rs`（`GetExtendedTcpTable` 监听表 + `OpenProcess`/`WaitForSingleObject`/`GetProcessTimes`/`QueryFullProcessImageNameW` 核验 + `MoveFileExW` 原子写增强 `InstanceMarker` + 严格锁门状态机）、`osconfig_daemon.rs`（`spawn_with_identity`、`daemon_pid_env_key`、`host_strip_env`、`HostBackendEnv.verified_instance`）、`session.rs`（原生子进程失败时仍应用 `host_strip_env` 剔除陈旧继承键）、`desktop_backends.rs`（Rust 非共享 Offline 同步应用剔除清单）与 SD-01 规范增量 `docs/specs/runtime/featurepack-daemon-hosting.md`。
    - 备注：`--features ace-bridge` 在当前 `auto-ui 87ffcdcb` + `auto-lang 42f176505f` 组合上存在与本计划无关的预存编译错误（`ace_a2r_guest.rs:1080` 缺 `ComponentEventProgram::scene_values`，由独立计划 `PLAN-142` 修复）；本计划涉及模块与测试不依赖 `ace-bridge`，已以默认 features（debug/test）完整预编译并执行。
    - 模块/范围计时（debug/test，预构建 `auto-ui-runtime` 测试二进制 6.316s、`auto-ui-tools` 102.252s）：
      - `auto-ui-compiler --lib manifest_daemon_`：9/9 通过（0.03s）
      - `auto-ui-runtime --lib daemon_instance::tests`：10/10 通过（0.43s）
      - `auto-ui-runtime --lib osconfig_daemon::tests`（含 `scoped_daemon_resolves_for_a_named_consumer_only`）：44/44 通过（7.04s）
      - `auto-ui-runtime --test featurepack_daemon_child_env`：3/3 通过（0.08s）
      - `auto-ui-runtime --test featurepack_daemon_hosting`：8/8 通过（11.61s）
      - `auto-ui-runtime --test featurepack_daemon_launch`：4/4 通过（7.67s）
      - `auto-ui-tools --lib desktop_backends::tests`：7/7 通过、1 ignored（2.94s）
    - 新增用例逐例耗时（全 <= 10.000s 门禁）：
      - `manifest_daemon_strict_identity_requires_health_interface_and_bin`：0.074s PASS
      - `strict_identity_spawns_verifies_listener_and_reuses_then_restarts_on_exit`：0.080s PASS
      - `strict_identity_rejects_missing_marker_stale_marker_pid_reuse_and_query_failure`：0.076s PASS
      - `verified_instance_delivers_pid_key_and_strip_only_clears_inherited_keys`：0.078s PASS
      - `plan141_v03_rejected_delivery_strips_stale_inherited_daemon_env_in_child`：0.041s PASS
      - `plan141_v01_strict_two_hosts_concurrent_bind_real_listener_pid`：1.939s PASS
      - `plan141_v02_strict_rejects_unmanaged_same_interface_listener_with_zero_credential_requests`：0.133s PASS
      - `plan141_v03_strict_restart_invalidates_old_generation_and_recovers`：4.065s PASS
      - `plan141_v03_non_strict_daemon_keeps_compat_reuse_without_marker`：0.842s PASS
      - `plan141_v01_v03_real_autoget_downloads_service_strict_identity`（真 `downloads-service.exe` 首启/复用/终止重启换代）：3.692s PASS
- [x] T-03 联验 AutoOS 正式装配
  - owner_stage: work。阶段 B，依赖 T-02 可消费版本、OS-082/083 已有装配和可交互 Windows 桌面。执行 V-04。记录版本、身份接口与 017 的恢复条件。绑定 AC-04。
  - **T-03 交付与 V-04 实证（2026-12-02）**：
    - AutoOS 提交：`e66eeb05bfda0a407c72067620efaccceba83efb`（工作树 `D:/autostack/.wt/ui-141/auto-os`，分支 `codex/plan-141-dev`，基线 `0f99cc8`）。启用 `apps.manifest` 中 `auto-get.daemon.strict_identity: true`，同步 `[patch.crates-io]` 使 `os-desktop` 链接最新 `auto-ui-runtime`，更新 SD-02（`docs/specs/communication/downloads-featurepack-hosting.md` 与 `docs/plans/DEBTS.md` 关闭 `OS082-DAEMON-IDENTITY`）。
    - 验证产物（debug/test）：
      - `auto-ui-tool.exe`（AutoUI `7183f777`）：SHA-256 `7FFA6E2F16C41561348E75682CCA472DC3F3FB977A350A66DE6C72486FA818C2`
      - `ui-desktop.exe`（AutoOS `e66eeb05` + AutoUI `7183f777`）：SHA-256 `8FAD7FA155823B7CBEA2446E1E98CF2062F414501D49D59D86E185A724DEF6F0`（`os-desktop` 单测 29/29 通过，11.07s；真实启动 3s 存活 `[ui-desktop] start pid=31116`）
      - `downloads-service.exe`（AutoOS `dist/` GET-004 旧件，下载中心/Explorer 联验）：SHA-256 `373C2871B7022E39BBCDB4E587987FE2BC723F80F3FBD559293E7B3C5187C2CD`
      - `downloads-service.exe`（`auto-get c3ff7e2` 含 GET-007 `/api/handoff/*` 路由，AutoScape 交接联验）：SHA-256 `EF8261850483E24EECC1C1C0AC11F1A0A325C806546F46F2CFE03130B45BAE25`
      - `auto-scape.exe`（AutoScape 017 分支 `ed6de0fd`）：SHA-256 `E37DF3C121F800DD096DA046B1DDB893D31ED54D88CB520ABA50225F92F82A3A`
    - 既有回归：`auto-ui-tools --test plan133_managed_vm_backend` 8/8 通过（预构建 11.374s，执行 15.07s，总墙钟 16.053s）。
    - V-04 端到端实测（隔离端口/数据目录/三主体策略由 `scripts/fp_provision_downloads_policy.ps1` 签发，源码暂存于 `D:/autostack/plan-artifacts/auto-ui/plan-141/plan141_v04_desktop_assembly.rs`，预构建 13.821s）：
      - **正控 1（下载中心 + Explorer 受管 VM 代理 + 真实 `downloads-service.exe`）**：4.070s PASS。`DesktopBackends::start_with` 启动双独立受管 VM 代理（进程互异），严格模式唯一拉起 `downloads-service.exe` 且监听 PID == `InstanceMarker.pid` != 宿主 PID；Explorer 提交任务到隔离 `Downloads` 并 `list` 查回；下载中心 `/api/dc/health` 200 且 `/api/dc/snapshot` 按 `source_app_id="explorer"` 查回同一任务；`desktop-proxies.json` 无凭据明文；`resolve_manifest_host_shared_for_app("auto-get", "auto-scape")` 复用同一服务并产出一致的 `AUTO_GET_DAEMON_PID`。
      - **负控（同接口非受管伪服务 + 宿主陈旧继承 env）**：9.168s PASS。`DesktopBackends::start_with` 具名拒绝启动双代理且不写路由；`resolve_manifest_host_shared_for_app` 返回 `Invalid`；宿主经 `host_strip_env` 剔除陈旧继承键后正常启动真实 `auto-scape.exe`（exit 0），页面下载导航发出并转为浏览器接管（`CONNECTION_ABORTED`），无交接日志，非受管伪服务收到的带凭据/业务请求数为 0。注：AutoScape 017 在无 `AUTO_GET_DAEMON_PID` 时不挂接 `DownloadStarting`，WebView2 走默认下载 UI，无受管配置下的文件落盘由 017 T-03 产品面验收。
      - **正控 2（真实 `auto-scape.exe` 交接至真实 `auto-get c3ff7e2` `downloads-service.exe`）**：8.046s PASS。宿主严格核验投递 `AUTO_GET_DAEMON`、`AUTO_GET_DAEMON_PID` 与 `AUTOGET_HANDOFF_CRED`；`auto-scape.exe` 无 `service_identity_mismatch`，弹出原生提示并完成 `handoff_prepare` → `handoff_confirm` 交接，真实 `downloads-service.exe` 将 65,536 字节逐字节落盘至隔离 `Downloads/AutoScape`；下载中心全局列表可见该 `autoscape` 任务，Explorer 列表不可见（主体隔离实证）。
    - **给 AutoScape 017 T-03 的消费条件与复测入口**：消费本计划合入后的 AutoUI/AutoOS 主干提交、执行 `auto-os/scripts/fp_provision_downloads_policy.ps1` 签发三主体 `fp-policy.json`、并将 `auto-os/apps/auto-get/dist/downloads-service.exe` 刷新为含 GET-007 `/api/handoff/*` 的版本（`auto-get c3ff7e2` 及以上，本次实证发现现 `dist/` 仍为 Nov 30 GET-004 旧件会返回 `404 not_found`），再于可交互 Windows 桌面下运行 AutoScape 017 T-03（含 `AUTOSCAPE_REAL_INPUT=1`）。
- [x] T-04 独立复审证据与规范增量
  - owner_stage: review。复核 T-02、T-03 的实际接线和负控，确认 SD-01/02 与版本交付关系。绑定 AC-05。
  - **T-04 独立复审结论（2026-12-02，`OUTCOME: PASS`）**：独立上下文只读复审代理核对 `auto-ui 7183f777` 与 `auto-os e66eeb05` 全量 diff、Windows FFI 签名、严格状态机、凭据脱敏与陈旧继承键剔除、兼容边界及 SD-01/02 规范增量，并独立重跑全部预编译套件（`auto-ui-compiler` 9/9 0.06s、`daemon_instance` 10/10 0.42s、`osconfig_daemon` 44/44 7.20s、`featurepack_daemon_child_env` 3/3 0.22s、`featurepack_daemon_hosting` 8/8 13.48s、`featurepack_daemon_launch` 4/4 7.78s、`desktop_backends` 7/7 2.86s；10 项新增用例逐例 0.066s–3.588s 全 <= 10.000s）。零阻塞项；记录 1 条非阻塞 `should-fix`（`query_loopback_listeners` 4 次 `ERROR_INSUFFICIENT_BUFFER` 重试耗尽返回空列表，上层 `verify_unique_loopback_listener` 仍 fail-closed 拒绝投递）与 4 条说明备忘。Spec 冻结 SHA-256：`auto-ui/docs/specs/runtime/featurepack-daemon-hosting.md` `a891d169e209f8d50e7952ba9259d2baaa12f26186d63ca744674e034ccf6598`、`auto-os/docs/specs/communication/downloads-featurepack-hosting.md` `a3f6ed0dec8368bae2d0f97e96c73dd0580349d268f1dd0c561c5aa5d76dc431`、`auto-os/docs/plans/DEBTS.md` `d12079a2d82b6a799e3713b4681f6f6fa6fd0fc95e71efd0f4b496701363a75c`。
- [x] T-05 合入归档并交付 017
  - owner_stage: merge。按宿主、装配依赖顺序落地，归档收据。记录债务关闭证据与 017 T-03 入口。绑定 AC-06。
  - **T-05 合入、归档与清理检查点（2026-12-02，PLAN-141:r1）**：
    - `prepared`：复审基线 AutoUI `7183f777`（base `87ffcdcb`）/ AutoOS `e66eeb05`（base `0f99cc8`）；变基至最新主干：AutoUI `525a7017` → `56815f55cbe94de57d1cb206c3c63e4a8fe07a2a`（`git range-diff` `7183f777 = 56815f55` 完全等价），AutoOS `b3ad820e` → `c4cbf85d51e583e74e0dc732444888fbd515956e`（`Cargo.toml`/`Cargo.lock` 与 `main` 既有同源 `iced` 补丁融合，净改动仅 `apps.manifest`、SD-02 与 `DEBTS.md`）。变基后于空闲机器同步兄弟 `auto-lang 69f5f23ad0` 复跑计划 §6 精确 `--features ace-bridge` 门禁（预构建 193.862s；`featurepack_daemon_child_env` 3/3 0.06s、`featurepack_daemon_hosting` 8/8 11.51s、`featurepack_daemon_launch` 4/4 7.63s，总墙钟 21.433s；`scoped_daemon_resolves_for_a_named_consumer_only` 1/1 0.00s，总墙钟 1.431s）。
    - `landed`：主检出 `--ff-only` 线性合入，无 merge commit——AutoUI `master` = `56815f55cbe94de57d1cb206c3c63e4a8fe07a2a`；AutoOS `main` = `c4cbf85d51e583e74e0dc732444888fbd515956e`。
    - `canonical_verified`：主检出回读 SHA-256 与冻结复审逐位一致——`auto-ui/docs/specs/runtime/featurepack-daemon-hosting.md` `a891d169e209f8d50e7952ba9259d2baaa12f26186d63ca744674e034ccf6598`、`auto-os/docs/specs/communication/downloads-featurepack-hosting.md` `a3f6ed0dec8368bae2d0f97e96c73dd0580349d268f1dd0c561c5aa5d76dc431`、`auto-os/docs/plans/DEBTS.md` `d12079a2d82b6a799e3713b4681f6f6fa6fd0fc95e71efd0f4b496701363a75c`（`OS082-DAEMON-IDENTITY` 已关闭）。
    - `archived`：归档至 `docs/plans/archived/141-managed-autoget-service-identity.md`（`status: archived`, `completion_kind: delivered`, `5/5`），相对链接全部校准并随文档提交落入 `auto-ui master`。
    - `cleaned`：新鲜 `wt-guard.ps1` 检查 5 个工作树（`auto-ui`/`auto-os`/`auto-lang`/`auto-web`/`auto-down`）均 clean；5 个工作树、2 条已合入分支 `codex/plan-141-dev`、空组目录 `D:/autostack/.wt/ui-141` 及临时证据目录 `D:/autostack/plan-artifacts/auto-ui/plan-141` 均已彻底删除（零保留 hold）。
    - **部署/产物新鲜度观测（非隐式构建）**：`D:/autostack/auto-ui/target/debug/auto-ui-tool.exe`（Nov 30 15:46）旧于本次 `56815f55`，正式桌面运行前需按需重建 `auto-ui-tool.exe` 与 `ui-desktop.exe`；`D:/autostack/auto-os/apps/auto-get/dist/downloads-service.exe`（Nov 30 14:23，SHA-256 `373C2871…`）仍为 GET-004 旧件，AutoScape 017 T-03 复测前须按 `scripts/install-autoget-release.ps1` 刷新为含 GET-007 `/api/handoff/*` 路由的 `auto-get c3ff7e2` 及以上发布包并执行 `scripts/fp_provision_downloads_policy.ps1`。

## 9. 复审记录

- 2026-12-02 · stage: new · PLAN-141 r1 · outcome: pass · next: work T-01。草案已核对现行入口、规范和上下游分工。用例均待执行。
- 2026-12-02 · `stage: work | plan_id: PLAN-141 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-141/auto-ui (sibling D:/autostack/.wt/ui-141/auto-os) | branch: codex/plan-141-dev | base_commit: auto-ui 87ffcdcb / auto-os 0f99cc8 | code_commit: auto-ui 7183f77718765e8a933c1a2dd333e0f10cd38f4f / auto-os e66eeb05bfda0a407c72067620efaccceba83efb | dependency_revisions: auto-lang 42f176505f / auto-web 5d97406 / auto-down ae969d0 / auto-get c3ff7e2 (dist 373C2871 + handoff EF826185) / auto-scape 017 ed6de0fd | task_ids: T-01, T-02, T-03 完成 (3/5) | evidence: §8 T-01/T-02/T-03 含模块与逐例计时表（全部新例 <=10.000s，日志在 D:/autostack/plan-artifacts/auto-ui/plan-141/） | blockers: none（备注：AutoOS dist/downloads-service.exe 为 Nov 30 GET-004 旧件，已对 017 T-03 如实标明需刷新至含 GET-007 版本；ace-bridge 预存 E0063 由 PLAN-142 独立修复） | next_responsible_role: review`
- 2026-12-02 · `stage: goal | plan_id: PLAN-141 | plan_revision: r1 | round: 1 | from: work | to: review | status: execution_done | outcome: pass | worktree: D:/autostack/.wt/ui-141/auto-ui | commit: 7183f777 | next: review`
- 2026-12-02 · `stage: review | review_scope: final | reviewer_identity/limitations: independent read-only subagent context on shared authoritative worktrees | plan_id: PLAN-141 | plan_revision: r1 | outcome: pass | worktree_path: D:/autostack/.wt/ui-141/auto-ui + D:/autostack/.wt/ui-141/auto-os | branch: codex/plan-141-dev | reviewed_commit: auto-ui 7183f77718765e8a933c1a2dd333e0f10cd38f4f / auto-os e66eeb05bfda0a407c72067620efaccceba83efb | base_commit: auto-ui 87ffcdcb / auto-os 0f99cc8 | dependency_revisions: auto-lang 42f176505f / auto-web 5d97406 / auto-down ae969d0 / auto-get c3ff7e2 / auto-scape 017 ed6de0fd | spec_inputs: auto-ui featurepack-daemon-hosting.md (sha256:a891d169…), auto-os downloads-featurepack-hosting.md (sha256:a3f6ed0d…), auto-os DEBTS.md (sha256:d12079a2…) | acceptance_results: AC-01 PASS, AC-02 PASS, AC-03 PASS, AC-04 PASS, AC-05 PASS | pending_closeout_gates: rebase onto latest master/main, fast-forward landing, archive, wt-guard cleanup, delete plan-artifacts | findings: 0 blockers; 1 nonblocking should-fix (query_loopback_listeners 4-retry exhaustion returns Ok(empty), caller remains fail-closed); 4 notes | evidence: §8 T-04 独立重跑全套 7 组测试全绿、10 新例 0.066s-3.588s 均 <=10.000s、三产物 SHA-256 独立校验一致 | next: merge`
- 2026-12-02 · `stage: goal | plan_id: PLAN-141 | plan_revision: r1 | round: 2 | from: review | to: merge | status: reviewed | outcome: pass | worktree: D:/autostack/.wt/ui-141/auto-ui | commit: 7183f777 | next: merge`
- 2026-12-02 · `stage: merge | plan_id: PLAN-141 | plan_revision: r1 | outcome: pass | delivery_commit: auto-ui 56815f55cbe94de57d1cb206c3c63e4a8fe07a2a (rebased from 7183f777, range-diff =) / auto-os c4cbf85d51e583e74e0dc732444888fbd515956e (rebased from e66eeb05) | canonical_specs: auto-ui/docs/specs/runtime/featurepack-daemon-hosting.md (sha256:a891d169e209f8d50e7952ba9259d2baaa12f26186d63ca744674e034ccf6598), auto-os/docs/specs/communication/downloads-featurepack-hosting.md (sha256:a3f6ed0dec8368bae2d0f97e96c73dd0580349d268f1dd0c561c5aa5d76dc431), auto-os/docs/plans/DEBTS.md (sha256:d12079a2d82b6a799e3713b4681f6f6fa6fd0fc95e71efd0f4b496701363a75c) | archive: docs/plans/archived/141-managed-autoget-service-identity.md | cleanup: 5 worktrees + 2 dev branches + D:/autostack/.wt/ui-141 + D:/autostack/plan-artifacts/auto-ui/plan-141 removed after clean wt-guard.ps1 | next: done`
- 2026-12-02 · `stage: goal | plan_id: PLAN-141 | plan_revision: r1 | round: 3 | from: merge | to: done | status: archived | outcome: pass | worktree: removed | commit: 56815f55 | next: done`

## 10. 待澄清事项

- 可信复用的证据来源、实际锁与监听生命周期的交界，以及 `AUTO_GET_DAEMON_PID` 能否直接满足产物合同，由 T-01 实证收口。
- T-03 需要能操作正式桌面窗口的 Windows 会话。它与 AutoScape 018 的干净安装验机相互独立。
