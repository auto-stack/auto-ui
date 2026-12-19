---
plan_id: PLAN-277
status: executing
feature_name: M3.5 S2d · Spark Counter 双后端双窗口、实例隔离与失联恢复
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 4
supersedes_spec_components: [docs/specs/runtime/linux-av-session.md, docs/specs/runtime/linux-a2r-app-package.md, docs/specs/runtime/rq-execution-input-and-host-services.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 1
total_steps: 9
---

# [PLAN-277] M3.5 S2d · Spark Counter 双后端双窗口、实例隔离与失联恢复

## 0. 变更摘要

**r4 · Spark 主办。** 保留 Spark 四格十二轮 X11 真实观察，不连接 Aunix。可复用 [L1](archive/279-m35-spark-nested-weston.md) 的协议检查，另列结果，不增加十二轮分母。按影响交 [W3a · UI-278](278-m35-windows-ui-desktop-acceptance.md) 与 [W3b · OS-102](../../../auto-os/docs/plans/102-m35-aunix-wayland-acceptance.md)，本案无须等待桌面回执。

**Spark 主办，Aunix 由 OS-102 按影响领取。** 从 T-01 开始。UI-263、272、271 已归档。无需等待 UI-275、1397、1398 或 ISO。复用现有启动器，验证同版组合、失败恢复和可重复执行的入口。

## 1. 目标

同一份 002-counter 在 Spark ARM64 X11 上跑通 AV 与 A2R 各自的独立窗口及独立 RQHost。证明每格真实输入到达正确实例、修改由正确版本消费、旧实例和旧宿主状态不串入新进程。交 S2e 和 S5a 可复用的输入、观察方法和重验条件。

## 2. 架构方案

| 后端 | independent | rq |
|---|---|---|
| AV | 从工程目录运行受检 AV，核进程链和本地窗口 | 显式连接当轮 auto-ui-tool rqhost，核真实接管关系与事件回传 |
| A2R | 本机生成工程、编译 ARM64、验包后 launch-dev | 同一份已验包指定 rq，窗口归属独立宿主，客户端仍来自本轮包 |

每格标识由源码轮次、后端、模式、实例、宿主代次组成。记录请求与实际窗口协议、客户端 PID、窗口 ID、连接名、宿主 PID、架构和事件结果。从独立窗口接收一次点击不能推断 RQ 也收到了。无头 trace 只能作前置证据。

## 3. 技术栈

Rust、Cargo、受检 AV、A2R、Iced、X11、Linux RQ、本机进程与窗口核验。使用 UI 仓自己的测试入口，不跑整套 AutoGraphics 或语言仓全量。图形自动化只在获准、未锁定的专用会话中指向本案窗口。无可用桌面时先做 T-01～03，后续记待验。

## 4. 需求分析与背景调查

读取 [联合分派](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2d)、[Design 83 §5](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui-native)、[UI 设计](../design/autoui/m3-linux-runtime-and-delivery.md#m35-ui)、[运行规范](../specs/runtime/linux-av-session.md) 与 [A2R 包规范](../specs/runtime/linux-a2r-app-package.md)。

- [UI-272 §9](archive/272-m35-spark-av-window-and-rqhost.md) 已交受检 AV 窗口与独立 `auto-ui-tool rqhost --pipe`。沿用该工具，旧 AutoMan 的 `auto rqhost` 不能替代。受进程级 XDG 环境影响，相关测试须串行。
- [UI-271 §9](archive/271-m35-spark-a2r-native-package.md) 已交 `spark-arm64-dev`、ELF 身份、外部 release、launch-dev 和原子恢复。不要重写包格式。OS-099 保留原 x86-64 限制。
- [UI-275](archive/275-m35-spark-first-ui-components.md) 管主题、组件迭代和 Windows 行为。约定同一变体，独立材料，不同时改原示例。UI-277 主写组合测试与会话恢复，UI-275 的同版真机单格证据须含本案要求的全部字段才可复用。UI-261 仍管桌面输入与文件服务。
- 样本为 [pac.at](../../examples/ui/002-counter/pac.at) 与 [src/front/app.at](../../examples/ui/002-counter/src/front/app.at)。相对依赖 `../../../packages/themes`。只取受版本控制的输入，不能把旧 gen、rust-workspace 或 .am 当作新构建输入。

## 5. 详细设计

### 5.1 工作树与交接

Spark 在当前仓库根的同级 `.wt/ui-277/auto-ui` 建 `plan-277-dev`，按 [Spark 指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md) 核匹配的 auto-lang、auto-man、锁文件和主题依赖。当前根为 `~/autostack`，以实际检出为准。禁止建链接。临时副本、日志、截图和产物只进已登记的 `plan-277/auto-ui/<host>/<round>`。Windows 核同一冻结提交，不在第二棵树改实现。

1. S 在 §9 登记两仓提交、可执行来源、A/B 输入差异、原始预期和复验命令。W3a 在 Windows 原生入口核加号、按键、重置、双开和恢复，可按版本复用 UI-275 的同源证据，禁止以 Windows 窗口代签 Spark 或 Aunix。
2. UI-277 若发现共享运行时缺陷，只修可复现的最小触面。先核 UI-275 已采用版本，再交接 Cargo 注册。改变公共启动器、窗口协议或包校验时，将同源 x86-64 包的重建入口交 W3b 集中核收件、装载及受影响的 Wayland、双实例与宿主失联实测，交 [OS-100](../../../auto-os/docs/plans/100-m35-aunix-desktop-release-adoption.md) 按采用版本复验。不得把 ARM64 开发包送入发行安装目录。
3. S 回填 Spark 结果、目标重建输入、未验项与 W3 交接。给 [OS-101](../../../auto-os/docs/plans/archive/101-m35-linux-product-inventory.md) 交后端、模式、证据、实际依赖与重验触发条件。Counter 是平台样本，不能算第六款应用。

### 5.2 A → B → A 的业务判据

在隔离目录镜像示例与主题相对布局。A 原件。B 仅将 `button "+"` 内联处理中的 `.count += 1` 改为 `.count += 2`，必须恰好一处。保留 `.Inc` 和 `ArrowUp`。恢复轮用原件重新制备并核源摘要。每轮 AV 和 A2R 均记录真实消费的源码与依赖，分别对启动参数、包 release 与可执行文件取摘要。

| 顺序 | 初始 | 点击 + | ArrowUp | ArrowDown | Home | 点击 + 后点 Reset |
|---|---|---|---|---|---|---|
| A、恢复 A | 0 | 1 | 2 | 1 | 0 | 1 → 0 |
| B | 0 | 2 | 3 | 2 | 0 | 2 → 0 |

每次动作先确认窗口和焦点，等待相应业务文本或帧更新。禁止同时向两个窗口注入事件。A 两实例甲、乙同时存活，交替对甲加一、乙减一、甲重置，逐次读取双方，预期 `(1,0) → (1,-1) → (0,-1)`。关甲、乙继续响应，重开甲从 0 开始。分别核独立窗和共用同一代 RQHost 的两个客户端。

### 5.3 恢复和证据

- 每轮使用独有的 `AUTO_RQHOST_WELLKNOWN`。在同一登录会话先核无宿主拒绝，再启动第一代。只停止本案拥有的宿主，核双方断连、退出原因、超时、监听与子进程回收。不能静默转本地窗。用同名新宿主重开并核新 PID、新连接和计数 0，旧事件不得重放。观察原有退出合同，不能仅按 exit 0 判通过。
- 分开记录可见首帧和业务状态。截图须能绑定实例和动作，若已有事件探针先核它读的是渲染后的实际文本。错误场景保留时序和首败。只清理本案进程，禁止全局终止宿主、修改系统会话或强制解锁。
- 拟新增 `scripts/check_spark_counter_matrix.py` 与 `scripts/tests/test_spark_counter_matrix.py` 或扩展等价的现有工具。校验预期四格×三轮、宿主代次和双实例附加观察，拒绝重复顶替缺格、旧包、错误窗口归属、缺事件和伪造的 trace-only 成功。实际日志与摘要保留在本案材料区。

### 规范增量

| delta_id | add/modify/retire | target | before/after | rationale | acceptance IDs |
|---|---|---|---|---|---|
| SD-01 | modify | docs/specs/runtime/linux-av-session.md | 补同源四格中 AV 的实例和输入判据 | 可重放同版真实窗口 | AC-01、02 |
| SD-02 | modify | docs/specs/runtime/linux-a2r-app-package.md | 补变体及恢复轮的包消费身份 | 拒绝陈旧产物 | AC-02、03 |
| SD-03 | modify | docs/specs/runtime/rq-execution-input-and-host-services.md | 补双客户端断连、重开和代次隔离 | 排除误接管 | AC-03、04 |

仅新增验证记录而无合同变化时，复审按实际删减 SD 并说明。归档更新联合排期和 UI 的 M3.5 入口。

## 6. 测试设计

以下为待执行检查。Bash 运行，先按指南登记空的绝对目录 `P`，指定本轮可用的 `AUTO_BIN`、工程副本 `APP` 和唯一 `RUN_ID`。不得使用旧计划临时路径。先核 `cargo metadata --locked --no-deps --format-version 1`。开发特性与发行隔离。

```bash
set -euo pipefail
cargo build --locked -p auto-ui-tools --features linux-x11 --bin auto-ui-tool --bin emit-aunix-a2r-app --target-dir "$P/host"
export AUTO_UI_TOOL_BIN="$P/host/debug/auto-ui-tool"
export ACE_NODE_DESKTOP_PREPARED_RUSTC="$(rustc --version)"
export AUTO_RQHOST_WELLKNOWN="m35-277-$RUN_ID"
maker="$P/host/debug/emit-aunix-a2r-app"
cargo test --locked -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan250_linux_av_window --test linux_rq_clients -- --test-threads=1
cargo test --locked -p auto-ui-tools --features linux-x11 --test plan271_spark_a2r_package -- --nocapture
```

以下在可用桌面分次执行。独立窗完成后关闭。RQ 用另一个继承相同变量的终端运行 `"$AUTO_UI_TOOL_BIN" rqhost --pipe "$AUTO_RQHOST_WELLKNOWN"`，核监听就绪。按 UI-271 §6 对每轮 `APP` 做 emit、锁核对、真实构建、finalize。`PKG` 和 `REL` 是该轮产物与外部发布记录的绝对路径。使用独立目录，不覆盖旧包。

```bash
(cd "$APP" && "$AUTO_BIN" run -r av --av-window independent)
(cd "$APP" && "$AUTO_BIN" run -r av --av-window rq)
dev=(--package-target spark-arm64-dev --pkg "$PKG" --release "$REL")
"$maker" verify "${dev[@]}"
"$maker" launch-dev "${dev[@]}" --render-mode independent
"$maker" launch-dev "${dev[@]}" --render-mode rq
```

| ID | 要实际观察的结果 | 反控与覆盖边界 |
|---|---|---|
| V-01 | 同源工程、主题、工具及 AArch64 身份，A/B 单点差异与恢复 | 改错两处、复用 A 包、用默认 x86 校验开发包分别被识别 |
| V-02 | 四格分别完成 §5.2 三轮，12 条主记录及原始业务观察 | 删一格再复制另一格补数、后端声明与进程不符、只跑 trace 都不得通过 |
| V-03 | 四格各有双实例观察，关一留一和重开正确 | 交叉投递、窗口归错、首帧无状态更新必须暴露 |
| V-04 | 两个 rq 格均有缺宿主、失联、第二代重开，独立窗不依赖宿主 | 无回退、旧事件、错代连接或残留。超时或锁屏记待验 |
| V-05 | W3a/b 分开登记、核两端消费及复验条件、原专项和检查器测试 | 冻结变体、输入、双开及恢复条件，变更共享代码须列出受影响消费者 |

## 7. 验收标准

| ID | 阶段 | 关闭条件 |
|---|---|---|
| AC-01 | work | V-01 身份与四条路径可独立重建，控制有效 |
| AC-02 | work | V-02 的 12 项真实输入和渲染结果完整，恢复 A 无漂移 |
| AC-03 | work | V-03、04 逐格核实例、代次、错误和回收，首次失败与复测分列 |
| AC-04 | work | V-05 Spark 实测、目标独立预期及 W3a/b 登记齐备，检查器有真实失败副本 |
| AC-05 | review | 独立复核源码到窗口的证据和 SD，重放至少一个独立窗、一个 RQ 失联及变体 |
| AC-06 | merge | 冻结版受影响并集、接收记录、规范、归档和清理均对账 |

## 8. 执行步骤

- [x] T-01 · work · S 核 §4～5 的树、源和字段，记录 A/B 的增量与按键预期。V-01，AC-01。
- [ ] T-02 · work · S 接 T-01，按 §6 建工具、三轮输入和独立产物，核 launch-dev 与 AV 进程身份及错件拒绝。V-01，AC-01。
- [ ] T-03 · work · S 接 T-01，可与 T-02 并行。实现 §5.3 校验，运行 `python3 -B -m unittest discover -s scripts/tests -p 'test_spark_counter_matrix.py'`。V-01、02，AC-01、04。
- [ ] T-04 · work · S 接 T-02、03，预约 X11，先 AV 再 A2R 完成三轮四格，逐项交实际计数和宿主身份。V-02，AC-02。
- [ ] T-05 · work · S 接 T-04，按 §5.2 插入四格双实例、切焦点、关一留一与重开。V-03，AC-03。
- [ ] T-06 · work · S 接 T-04，在独立时段做两种 RQ 失联、错误模式与新宿主再开，核进程回收。V-04，AC-03。
- [ ] T-07 · work · S 接 T-05、06，补本机拒绝测试与目标重建说明，重放首败，登记 W3a/b，交 S2e、S5a 模板和已验范围。V-05，AC-04。
- [ ] T-08 · review · 独立审查 T-01～07、V-01～05、AC-01～04 与三条 SD。对照实际提交、日志和窗口，缺项回退。AC-05。
- [ ] T-09 · merge · 接 T-08 通过，复核最终并集，按本仓归档路径沉淀规范和路线，核登记与守卫后清理。AC-06。

## 9. 复审记录

2026-12-19 · stage: new · PLAN-277 r1 · outcome: pass · next: work（T-01）。用户确认 M3.5 S2d 立项。基线为 UI-272、271 的归档与 Spark UI `89b8491e`。仅核设计、入口与命令语法，未执行产品测试。每步写提交、版本、命令、真实数量、首败、重放和交接人。

2026-12-19 · stage: new · PLAN-277 r2 · outcome: pass · next: work（按 §8 首个未完成项继续）。用户批准集中验收。Windows 同源输入、双实例与恢复由 W3 集中复验，保留 Spark 十二项和受影响的 Aunix 验证。 此修订取代旧记录中等待普通 Windows 回执的条件，原有实测、首败和回执请求保留，不代勾任何步骤。合入前在此记录来源提交、影响面、检查名、目标、独立预期、回退及接收计划 [W3 · UI-278](278-m35-windows-ui-desktop-acceptance.md)。

2026-12-19 · stage: new · PLAN-277 r3 · 用户批准按操作环境拆分 W3。保留 X11 十二项，按影响分交两种现场验证。 此处只调整交付与验收范围，未新增实测结论。

2026-12-19 · stage: new · PLAN-277 r4 · outcome: pass · next: work / T-01。按用户批准的 M3.5 路线 r16 修订。X11 四格与负控不变，x64 收件和消费交 OS-102。 保留原状态、已验范围与历史记录。此处只评审计划，不计产品实测。

### 2026-12-19 · stage: work · r4 · T-01 已核，T-02/03 在途

- 用户分派本会话单写 UI-277。主检出 master 和专树基面 `7dafbb88ad4677e88e9c7a5f58bf9b7eb0b3df40`，实施组按本机映射 `~/.codex/worktrees/ui-277/auto-ui`，`plan-277-dev` 已关联本会话。原无同案树或分支。同组 detached 只读依赖 auto-lang `6fa63e219dfdfcbc88a9a9011cb82c95f01eddeb`、auto-man `664b9adc64e0fd4661a1d76222cf9c3a53658d07`、auto-down `48cd962fbd4ada8bdc9411ceaf1e5cdd125aace9`、auto-web `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0`，全组无链接。UI/lang/man Cargo.lock SHA-256 前缀 `af65e4d8f71a/f5eecabe5c87/4bc373caa1cb`。材料登记 `~/autostack/plan-artifacts/plan-277/auto-ui/spark-805f/r01`（下称 P），含可删 target。
- 已核路线 S2d、Design 83、UI 设计、三份运行规范与 UI-263/271/272/275 §9。开发用 linux-x11、独立 auto-ui-tool rqhost、显式 spark-arm64-dev 与外部 release。UI-275 `52902e76` 至基面样本/主题无差。UI-279 `23528d69` 仅有嵌套 Weston 历史范围，不计 X11。DGX Spark / Ubuntu 24.04.3 / rustc 1.100.1 aarch64-unknown-linux-gnu，`cargo metadata --locked --no-deps --format-version 1` rc 0。23:54 登录 9776 X11 Active=yes LockedHint=yes，未操作桌面。OS-103 需错峰。
- `python3 -B scripts/stage_counter_iteration.py --revision "$REV" --out "$P/samples"` 从上述 UI 基面镜像每轮 7 个 Git 文件，inputs.json SHA-256 `d706785de9eb0bbe2f2a54dc0579030c0266f18805c0aca15bfa7af1f03ecf8c`。递归 diff A/restored 相同，A/B 只一行 + 内联 1→2，app.at 摘要前缀 `02a29bf0327e/fd9f837ee09d/02a29bf0327e`，themes.at `329c2d56d208`。按 §5.2 从首帧至 Reset 应见 0121010 / 0232020 / 0121010，.Inc 与 .Dec 独立保留。逐项绑定源/进程/包、窗口与焦点、端点/代次、可见计数和退出。尚未计入真窗。
- W3a · UI-278 · `UI-277-win-r01` 预留 Windows 原生同源四格、DPI、双开和断连重开。W3b · OS-102 · `UI-277-aunix-r01` 按公共路径影响核 x64 Wayland，不发送 ARM 开发包。两端均待冻结核差，未回签。

## 10. 待澄清事项

缺可用桌面由 S 预约，保留无头结果。与 UI-275 共改运行时先交采用提交再接手。需要改动公开包格式或 RQ 协议时，由 UI/OS 责任人列消费者与迁移方案再确认，本案不擅自扩大协议。
