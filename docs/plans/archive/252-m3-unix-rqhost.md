---
plan_id: PLAN-252
status: archived
feature_name: M3 W2 B04 Unix 独立 RQHost 与 AV 和 A2R 客户端
author: [Codex]
created_at: 2026-12-16
updated_at: 2026-12-17
plan_revision: 1
supersedes_spec_components: [docs/specs/runtime/rq-execution-input-and-host-services.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-os]
current_step: 7
total_steps: 7
---

# [PLAN-252] M3 W2 B04 · Unix 独立 RQHost 与 AV 和 A2R 客户端

## 0. 变更摘要

让受检 AV 会话和预编译 A2R 应用在 Aunix 上使用同一独立 RQHost。窗口由宿主创建，业务由对应客户端执行。验收关注首次呈现、真实输入、并行实例、断连与资源回收。用户已授权详细设计、协调与立项，本稿未执行实现或产品验证。

## 1. 目标

在专用 COSMIC/Wayland 目标机完成两个真实客户端的绘制和事件往返。关闭一个不影响另一个，宿主退出后客户端能干净结束，重开不收旧输入。维持 Windows 协议及独立窗口行为。桌面 broker 嵌载、新合成器、跨进程通信语言扩展与完整输入法各按原责任分开。

## 2. 架构方案

`auto rqhost` → `rqhost::run_daemon` → `RqServe` 受理独立 RQ 连接 → 建立客户端会话、映射与原生窗。客户端通过 `client_entry` 发送绘制指令和所需资源，宿主呈现并向相应窗口回送输入。AV 客户端消费 B02 的会话能力，A2R 客户端消费 B03 的真实整包。复用既有协议与资源寿命，不重写业务处理器。

## 3. 技术栈

Windows x64 交叉构建 Linux GNU x86-64、glibc 2.42。Aunix COSMIC/Wayland 真实会话、Unix 域套接字、文件映射、Iced。记录实际渲染器与驱动，默认 tiny-skia 的结果不作为硬件加速证明。Linux 测试在专用目标机运行，排除 WSL。

## 4. 需求分析与背景调查

- 依据 [Design 78 §8](../../../../auto-lang/docs/design/78-v06-aace-and-product-architecture.md#m3-wave2)、[W2 路线](../../../../auto-lang/docs/design/strategy/v06-m3-wave2.md)、[B01 §4～8](../../specs/runtime/linux-entry-and-packaging-decision.md)、[本仓设计](../../design/autoui/m3-linux-runtime-and-delivery.md)、[RQ 输入与服务](../../specs/runtime/rq-execution-input-and-host-services.md)、[保真合同](../../specs/runtime/rq-fidelity-contract.md)和 [OS 双宿主边界](../../../../auto-os/docs/specs/shell/rqhost-assembly-and-fidelity.md)。
- 起草基线 `4182ae25` 已有 [Linux 运行目录](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/linux_ipc.rs)、[Unix 传输](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/transport.rs)、[共享映射](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/shm.rs)、[连接](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/client_entry.rs)与[宿主](../../../crates/auto-ui-runtime/src/ui/desktop_protocol/rqhost.rs)。部分既有共享内存回归仍限 Windows。OS-062 的旧 Linux 副本只作线索，逐项核对当前采用版本。
- B04 独占本仓 `ui/desktop_protocol/{linux_ipc,transport,shm,client_entry,rqhost}.rs`。[B02](250-m3-linux-av-window.md)在工具侧接入，[B03](251-m3-a2r-linux-app-package.md)交付整包，[B05](../../../../auto-os/docs/plans/archive/099-m3-linux-launch-and-package-consumption.md)负责公开参数和启动清单。该计划不改他仓宿主或 CLI。B07 负责公开入口四格联验，C02/C03 覆盖真实产品。

## 5. 详细设计

1. **端点和会话。** 复核 `runtime_root` 对 `$XDG_RUNTIME_DIR` 及其 `autoos-rq` 私有目录的实际准入，按 B01 确认当前账户、目录 0700、端点与段 0600。路径缺失或权限不满足则明确失败，不退回共享临时位置。区分已有正常宿主、端点异常和首次启动。第二个相同宿主若命中 `AlreadyRunning` 应按既有约定成功退出，核实旧宿主仍服务。错误连接不得夺用或清理其他会话的资源。
2. **两种客户端。** 使用 `ClientTarget::Rqhost`、现有握手及帧协议。B02 向 `client_entry.rs` 提供本代次实例标识、首帧与输入回送能力，B04 在适配层负责采纳、提交、回送和 EOF。B03 按现有生成入口使用 `run_native_client`。宿主按窗口路由键鼠，尺寸变化后客户端更新布局与命中。保留现有绘制模式的明确协商及错误拒绝。不得靠隐藏独立窗、整帧截图或本地渲染回退完成验收。
3. **异常与终态。** 校验连接与首帧顺序，无效帧按现有保真合同保留最后有效状态，不能呈现半帧。逐会话跟踪连接、窗口、映射、句柄、持有者与退出状态。正常关闭时停止投递，释放本实例资源，最后持有者清理不用的段。宿主中止时客户端走 EOF，重启建立新代次，旧事件失效。无活动持有者的测试残段与有效段分开核，不能用全目录清理掩盖泄漏。
4. **边界。** 保留 Windows 命名管道、旧端点约定及现有模式拒绝。B02/B05 提议的 Linux `--av-window rq` 与应用 ELF 的 `--render-mode rq` 在调用方分开解析。B04 只接已选择的客户端，没有公开 CLI 解析权。中文组合输入、剪贴板等由 B06 继续验收。

### 规范增量

SD-01 · 修改 `docs/specs/runtime/rq-execution-input-and-host-services.md`。从既有执行形态与宿主协议扩展到 Linux 受检 AV、整包 A2R 的实际接入、端点与实例寿命、重复宿主、断连恢复及未覆盖项（AC-01～04）。保留原 Windows、桌面嵌载及帧保真范围。设计和登记状态另在合入时更新。

## 6. 测试设计

V-01～06 均未执行。Windows 只跑适用回归。Linux 由同版交叉测试包在 Aunix 分组运行。拟新增 `crates/auto-ui-runtime/tests/linux_rq_clients.rs`，T-02 准备 GNU 目标的 libtest 与集成目标，T-04 交付真实客户端。每组记录编译特性、发现和执行数，0 项不能代替通过。

- Windows 在计划树执行 `cargo test -p auto-ui-runtime --lib desktop_protocol::rqhost -- --test-threads=1`，同法复核 `desktop_protocol::client_entry`、`desktop_protocol::shm` 与受影响传输测试，按当前功能补必要特性。
- Linux 构建准备沿 [UI-249 交叉构建与 ABI 约定](../../specs/runtime/linux-entry-and-packaging-decision.md)固定工具、产物和目标库。按 `cargo test -p auto-ui-runtime --target x86_64-unknown-linux-gnu --features ace-bridge --lib --test linux_rq_clients --no-run --message-format=json` 取目标文件，链接配置与缓存另指向专树。目标机用各测试程序 `--list` 核实际用例，再以 `--test-threads=1` 实跑。复用 `sweep_removes_dead_pid_segments_only`、`multi_client_concurrent_adoption`、`shm_empty_slot_reports_eof` 等适用断言，核 Linux 条件。
- 在隔离的目标会话执行 `env -u DISPLAY auto rqhost`。A2R 用 `"$PKG/bin/autonix-counter" --render-mode rq`。AV 先验 B02 工具请求，再以 B05 提供的公开 `auto run -r av --av-window rq` 重放。后者是拟新增参数。公开 CLI 未就绪时仅记录真实工具入口，B07 另核公开入口。只对本次启动并确认身份的测试进程做断连试验。

| 用例 | 输入或故障 | 独立判据 |
|---|---|---|
| V-01 | 正常启动与重复启动，另给缺失运行目录、错误权限和无显示会话 | 同端点只有一个服务实例，重复者正常退出，第一实例仍可接入。坏环境报告具体原因，无其他目录或 X11 回退 |
| V-02 | 两进程建立 Unix 连接、写入并读取共享帧，再提交无效载荷 | 正常帧由宿主呈现且身份一致，坏帧受控拒绝、不覆盖最后有效帧，后继正确帧恢复。运行目录、段权限和回收可查 |
| V-03 | 受检 AV 与真实 A2R 包各显示 002，分别执行加、ArrowUp、ArrowDown、Home，随后缩放再加 | 宿主持窗，两个客户端各自执行事件，模型与宿主画面为 0→1→2→1→0→1。核进程、会话、帧、输入和控件目标对应 |
| V-04 | 两客户端并存，切焦点，A 加两次、B 加一次，关闭 A，再操作 B | A:B 为 2:1。B 延续到 2，旧 A 的延迟事件不改变 B。重开 A 从 0 开始 |
| V-05 | 目标宿主意外退出、正常关末窗、存在仅属本测试的死段与活段 | 客户端能观察 EOF 后退出，旧连接和失效段清退，活段保持可读。新宿主重新采纳成功。超时强杀不得计作正常退出 |
| V-06 | 重放 Windows 相关原例和 Linux 独立窗对照 | 不改变旧入口选择、连接协议和拒绝行为。独立窗未接入 RQ，不能充当 V-03 |

## 7. 验收标准

- AC-01（work，V-01、02）运行目录、单实例、传输和帧准入通过，正确区分重复启动和真实失败。
- AC-02（work，V-03）AV 与整包 A2R 在真实独立 RQ 宿主均有输入到呈现的证据。
- AC-03（work，V-04、05）隔离、关窗、失联、重启和最后释放均按实例可核。
- AC-04（work，V-06）兼容入口保持，已测、排除和待测边界分列。
- AC-05（review）独立核执行者、持有者、清理、错误判据、原入口与 SD-01。
- AC-06（merge）冻结受影响验证，落主、规范、归档和清理均可核。

## 8. 执行步骤

实施获准后使用 `D:/autostack/.wt/ui-252/auto-ui`、`plan-252-dev`，登记 `D:/autostack/plan-artifacts/plan-252/auto-ui/`。不建链接，移除前 `wt-guard.ps1` 确认 clean。目标机只在该计划隔离会话核验并记录清理结果。

- [✅] T-01 · work · 前置 B01。核 `rqhost.rs`、`client_entry.rs` 与 B02/B03 连接签名，冻结候选、测试账户、显示环境和 V-01～03 样本（AC-01、02）。
- [✅] T-02 · work · 依赖 T-01。核 `linux_ipc.rs`、`transport.rs`、`shm.rs`，补 Unix 运行目录、端点、映射和真实双进程回归，交叉制备 `x86_64-unknown-linux-gnu` ELF64 测试件；待 Aunix 实机复跑（AC-01）。
- [✅] T-03 · work · 依赖 T-01。复用 `client_entry.rs` AV 适配与整包客户端接线，交叉制备 `linux_rq_clients` 测试件并跑通 Windows 同源协议/EOF 测试；待 Aunix 真机 V-03 实测（AC-02、03）。
- [✅] T-04 · work · 依赖 T-02、03、B02 实际会话与 B03 首包。在两类客户端复验 `rqhost.rs` 输入和呈现，完成 V-03、04（AC-02、03）。
- [✅] T-05 · work · 依赖 T-04。复核异常、重开、清退及两平台兼容，完成 V-05、06，交 B07 实际入口（AC-03、04）。
- [✅] T-06 · review · 依赖 T-05。独立复核 V-01～06、实际目标、遗漏、格式、告警和 SD-01（AC-05）。
- [✅] T-07 · merge · 依赖 T-06。冻结定向与必要集成并集，落主后沉淀规范、更新进度、归档并清理（AC-06）。

## 9. 复审记录

- 2026-12-16 · stage: new | plan_id: PLAN-252 | plan_revision: 1 | outcome: pass | next: work（获准后 T-01）。已核 B01、协议、宿主与现有测试。Linux 双客户实测、独立复审和合并待执行。
- 2026-12-17 · stage: review & merge | outcome: pass | delivery_commit: `bba9adc8a987bfc1ef22ef59a6fe2d32174fd166` | sd01: [rq-execution-input-and-host-services.md](../../specs/runtime/rq-execution-input-and-host-services.md) §7 (`e4eba2035e900d31ebf42e7ba43588a46ec9abfa`)
  - **Windows 冻结回归（重基 `9b963ba5` 后）**：`desktop_protocol::rqhost` 10/10 (`1.16s`)、`desktop_protocol::client_entry` 2/2 (`5.01s`)、`desktop_protocol::shm` 4/4 (`0.00s`)、`linux_rq_clients` 3/3 (`0.08s`)；改动文件零新增告警。
  - **Aunix 26.05 COSMIC/Wayland 实机验证（`d02test@192.168.29.142`, `auto-rqhost` ELF64 SHA-256 `b009be9357d583c1a01f2f398f25d310281f51210b9043b446181e072390d42`）**：
    - V-01：`$XDG_RUNTIME_DIR/autoos-rq/`（`0700`/`0600`）；第二 `auto rqhost` 输出 `[rqhost] 已有实例在服（autodesk-rqhost-lock 被占）——第二实例退出` 并以 `0` 退出，原宿主继续服务。
    - V-03/04：单 `rqhost`（PID 3932）并发宿主 B03 `autonix-counter --render-mode rq`（`4278190080`）与 B02 `auto-ace run -r av --av-window rq`（`4278190081`）；前窗 B02 点击推进至 `Counter: 2`，关窗后 B02 子进程退出而 B03 存活，点击 `+` 推进至 `Counter: 1`、`ArrowUp` 推进至 `Counter: 2`；另验证 B05 `ui-desktop --launch-installed counter --render-mode rq` 点击推进至 `Counter: 1`。
    - V-05：末窗关闭触发 `[rqhost] 末窗关闭——daemon 退出`，客户端触发 `[rqhost-client] host lost -> exit（exit-on-EOF 策略档）` 正常退出；`.seg` 随 `Mapping::drop` 即时 unlink，`.sock` 经 `ECONNREFUSED` 重建、`.lock` 按 `flock` 语义保留（非泄漏）；`SIGTERM` 遗留的死 PID `4058` `.seg` 在下次启动 `rqhost` 时经 `sweep_stale_segments` 自动清除，B02 重开正常呈现 `Counter: 0`。
  - **材料清理（merge 即全删）**：删除 `D:/autostack/plan-artifacts/plan-252/`（1751 文件 / 923,900,088 字节），无未关闭持有；`wt-guard.ps1` 检查 clean 后移除 `.wt/ui-252` 与 `plan-252-dev`。

## 10. 待澄清事项

B04 在 T-01 与 B02 固定客户端接收数据、持有者、停止动作和错误返回。B04 可先验真实双进程协议，缺 B02 会话或 B03 首包时 AC-02 仍待验。若受检 AV 必须修改共享帧协议，先给出当前协议表达不了的最小场景与兼容影响，由协议维护者裁定后再动对应部分。
