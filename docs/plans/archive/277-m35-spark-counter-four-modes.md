---
plan_id: PLAN-277
status: archived
feature_name: M3.5 S2d · Spark Counter 双后端双窗口、实例隔离与失联恢复
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-20
plan_revision: 4
supersedes_spec_components: [docs/specs/runtime/linux-av-session.md, docs/specs/runtime/linux-a2r-app-package.md, docs/specs/runtime/rq-execution-input-and-host-services.md]
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 9
total_steps: 9
---

# [PLAN-277] M3.5 S2d · Spark Counter 双后端双窗口、实例隔离与失联恢复

## 0. 变更摘要

**2026-12-20 已交付。** Spark X11 三轮四格 12/12，双实例 4/4，失联重开 2/2。见[交付报告](../../reports/plan-277.md)、[实机复核](../../reviews/plan-277.md)和[使用指南](../../guides/spark-counter-matrix.md)。以下保留立项方案和初次阻断历史，以 §9 最新收尾为准。

**r4 · Spark 主办。** 保留 Spark 四格十二轮 X11 真实观察，不连接 Aunix。可复用 [L1](279-m35-spark-nested-weston.md) 的协议检查，另列结果，不增加十二轮分母。按影响交 [W3a · UI-278](../278-m35-windows-ui-desktop-acceptance.md) 与 [W3b · OS-102](../../../../auto-os/docs/plans/102-m35-aunix-wayland-acceptance.md)，本案无须等待桌面回执。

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

读取 [联合分派](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#s2d)、[Design 83 §5](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#ui-native)、[UI 设计](../../design/autoui/m3-linux-runtime-and-delivery.md#m35-ui)、[运行规范](../../specs/runtime/linux-av-session.md) 与 [A2R 包规范](../../specs/runtime/linux-a2r-app-package.md)。

- [UI-272 §9](272-m35-spark-av-window-and-rqhost.md) 已交受检 AV 窗口与独立 `auto-ui-tool rqhost --pipe`。沿用该工具，旧 AutoMan 的 `auto rqhost` 不能替代。受进程级 XDG 环境影响，相关测试须串行。
- [UI-271 §9](271-m35-spark-a2r-native-package.md) 已交 `spark-arm64-dev`、ELF 身份、外部 release、launch-dev 和原子恢复。不要重写包格式。OS-099 保留原 x86-64 限制。
- [UI-275](275-m35-spark-first-ui-components.md) 管主题、组件迭代和 Windows 行为。约定同一变体，独立材料，不同时改原示例。UI-277 主写组合测试与会话恢复，UI-275 的同版真机单格证据须含本案要求的全部字段才可复用。UI-261 仍管桌面输入与文件服务。
- 样本为 [pac.at](../../../examples/ui/002-counter/pac.at) 与 [src/front/app.at](../../../examples/ui/002-counter/src/front/app.at)。相对依赖 `../../../packages/themes`。只取受版本控制的输入，不能把旧 gen、rust-workspace 或 .am 当作新构建输入。

## 5. 详细设计

### 5.1 工作树与交接

Spark 在当前仓库根的同级 `.wt/ui-277/auto-ui` 建 `plan-277-dev`，按 [Spark 指南 §1](../../../../auto-lang/docs/guides/m35-spark-execution.md) 核匹配的 auto-lang、auto-man、锁文件和主题依赖。当前根为 `~/autostack`，以实际检出为准。禁止建链接。临时副本、日志、截图和产物只进已登记的 `plan-277/auto-ui/<host>/<round>`。Windows 核同一冻结提交，不在第二棵树改实现。

1. S 在 §9 登记两仓提交、可执行来源、A/B 输入差异、原始预期和复验命令。W3a 在 Windows 原生入口核加号、按键、重置、双开和恢复，可按版本复用 UI-275 的同源证据，禁止以 Windows 窗口代签 Spark 或 Aunix。
2. UI-277 若发现共享运行时缺陷，只修可复现的最小触面。先核 UI-275 已采用版本，再交接 Cargo 注册。改变公共启动器、窗口协议或包校验时，将同源 x86-64 包的重建入口交 W3b 集中核收件、装载及受影响的 Wayland、双实例与宿主失联实测，交 [OS-100](../../../../auto-os/docs/plans/100-m35-aunix-desktop-release-adoption.md) 按采用版本复验。不得把 ARM64 开发包送入发行安装目录。
3. S 回填 Spark 结果、目标重建输入、未验项与 W3 交接。给 [OS-101](../../../../auto-os/docs/plans/archive/101-m35-linux-product-inventory.md) 交后端、模式、证据、实际依赖与重验触发条件。Counter 是平台样本，不能算第六款应用。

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

以下在可用桌面分次执行。独立窗完成后关闭。RQ 用另一个继承相同变量的终端运行 `"$AUTO_UI_TOOL_BIN" rqhost --pipe "$AUTO_RQHOST_WELLKNOWN"`，核监听就绪。按 UI-271 §6 对每轮 `APP` 做 emit、锁核对、真实构建、finalize。`PKG` 和 `REL` 是该轮产物与外部发布记录的绝对路径。使用独立目录，不覆盖旧包。若共用本案专用 target，先按 §9 首败记录清理两个同名生成包。finalize 前用 `python3 -B scripts/check_spark_counter_matrix.py --root "$P" --revision "$REV" --check-build "$r" --elf "$elf"` 交叉核源码。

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
- [x] T-02 · work · S 接 T-01，按 §6 建工具、三轮输入和独立产物，核 launch-dev 与 AV 进程身份及错件拒绝。V-01，AC-01。
- [x] T-03 · work · S 接 T-01，可与 T-02 并行。实现 §5.3 校验，运行 `python3 -B -m unittest discover -s scripts/tests -p 'test_spark_counter_matrix.py'`。V-01、02，AC-01、04。
- [x] T-04 · work · S 接 T-02、03，预约 X11，先 AV 再 A2R 完成三轮四格，逐项交实际计数和宿主身份。V-02，AC-02。
- [x] T-05 · work · S 接 T-04，按 §5.2 插入四格双实例、切焦点、关一留一与重开。V-03，AC-03。
- [x] T-06 · work · S 接 T-04，在独立时段做两种 RQ 失联、错误模式与新宿主再开，核进程回收。V-04，AC-03。
- [x] T-07 · work · S 接 T-05、06，补本机拒绝测试与目标重建说明，重放首败，登记 W3a/b，交 S2e、S5a 模板和已验范围。V-05，AC-04。
- [x] T-08 · review · 独立审查 T-01～07、V-01～05、AC-01～04 与三条 SD。对照实际提交、日志和窗口，缺项回退。AC-05。
- [x] T-09 · merge · 接 T-08 通过，复核最终并集，按本仓归档路径沉淀规范和路线，核登记与守卫后清理。AC-06。

## 9. 复审记录

2026-12-19 · stage: new · PLAN-277 r1 · outcome: pass · next: work（T-01）。用户确认 M3.5 S2d 立项。基线为 UI-272、271 的归档与 Spark UI `89b8491e`。仅核设计、入口与命令语法，未执行产品测试。每步写提交、版本、命令、真实数量、首败、重放和交接人。

2026-12-19 · stage: new · PLAN-277 r2 · outcome: pass · next: work（按 §8 首个未完成项继续）。用户批准集中验收。Windows 同源输入、双实例与恢复由 W3 集中复验，保留 Spark 十二项和受影响的 Aunix 验证。 此修订取代旧记录中等待普通 Windows 回执的条件，原有实测、首败和回执请求保留，不代勾任何步骤。合入前在此记录来源提交、影响面、检查名、目标、独立预期、回退及接收计划 [W3 · UI-278](../278-m35-windows-ui-desktop-acceptance.md)。

2026-12-19 · stage: new · PLAN-277 r3 · 用户批准按操作环境拆分 W3。保留 X11 十二项，按影响分交两种现场验证。 此处只调整交付与验收范围，未新增实测结论。

2026-12-19 · stage: new · PLAN-277 r4 · outcome: pass · next: work / T-01。按用户批准的 M3.5 路线 r16 修订。X11 四格与负控不变，x64 收件和消费交 OS-102。 保留原状态、已验范围与历史记录。此处只评审计划，不计产品实测。

### 2026-12-19 · stage: work · r4 · T-01 已核，T-02/03 在途

- 用户分派本会话单写 UI-277。主检出 master 和专树基面 `7dafbb88ad4677e88e9c7a5f58bf9b7eb0b3df40`，实施组按本机映射 `~/.codex/worktrees/ui-277/auto-ui`，`plan-277-dev` 已关联本会话。原无同案树或分支。同组 detached 只读依赖 auto-lang `6fa63e219dfdfcbc88a9a9011cb82c95f01eddeb`、auto-man `664b9adc64e0fd4661a1d76222cf9c3a53658d07`、auto-down `48cd962fbd4ada8bdc9411ceaf1e5cdd125aace9`、auto-web `10db13179af1f1cf35ba9f5ca7d05bd9e37082f0`，全组无链接。UI/lang/man Cargo.lock SHA-256 前缀 `af65e4d8f71a/f5eecabe5c87/4bc373caa1cb`。材料登记 `~/autostack/plan-artifacts/plan-277/auto-ui/spark-805f/r01`（下称 P），含可删 target。
- 已核路线 S2d、Design 83、UI 设计、三份运行规范与 UI-263/271/272/275 §9。开发用 linux-x11、独立 auto-ui-tool rqhost、显式 spark-arm64-dev 与外部 release。UI-275 `52902e76` 至基面样本/主题无差。UI-279 `23528d69` 仅有嵌套 Weston 历史范围，不计 X11。DGX Spark / Ubuntu 24.04.3 / rustc 1.100.1 aarch64-unknown-linux-gnu，`cargo metadata --locked --no-deps --format-version 1` rc 0。23:54 登录 9776 X11 Active=yes LockedHint=yes，未操作桌面。OS-103 需错峰。
- `python3 -B scripts/stage_counter_iteration.py --revision "$REV" --out "$P/samples"` 从上述 UI 基面镜像每轮 7 个 Git 文件，inputs.json SHA-256 `d706785de9eb0bbe2f2a54dc0579030c0266f18805c0aca15bfa7af1f03ecf8c`。递归 diff A/restored 相同，A/B 只一行 + 内联 1→2，app.at 摘要前缀 `02a29bf0327e/fd9f837ee09d/02a29bf0327e`，themes.at `329c2d56d208`。按 §5.2 从首帧至 Reset 应见 0121010 / 0232020 / 0121010，.Inc 与 .Dec 独立保留。逐项绑定源/进程/包、窗口与焦点、端点/代次、可见计数和退出。尚未计入真窗。
- W3a · UI-278 · `UI-277-win-r01` 预留 Windows 原生同源四格、DPI、双开和断连重开。W3b · OS-102 · `UI-277-aunix-r01` 按公共路径影响核 x64 Wayland，不发送 ARM 开发包。两端均待冻结核差，未回签。

### 2026-12-20 · stage: work · r4 · T-02，V-01 制备与实际错包

基面及四仓依赖同上。登记根 auto-ui 下另以 `S/{t,h1,h2}` 作为 Spark 短 XDG_RUNTIME_DIR，0700，满足 UDS 107 字节限制。所有日志、缓存、失败副本留在本案 scope。没有修改公共运行时、RQ 协议、包格式、Cargo 注册或发行目标。

- `cargo build --offline --locked -j5` 按 §6 在 P/host 构建 linux-x11 两工具 108.330s，同组 `--manifest-path ../auto-man/Cargo.toml -p auto --bin auto` 48.378s。三件均 ELF64 LE AArch64。SHA-256 为 auto `a89f568dfd6162255ff57d7c8eb6a151a52cef817b1dcdb470e5a42a1e4fcb26`，auto-ui-tool `01ccf2df9a534ea515c0e4816a0f04606a9a7577269a06c44f594be75c037749`，maker `2bc42b802575c81f22288cdbfc25668f9491bb6fa229a8ade86826fff1f0db6b`。专项后复核未变。保留依赖及原 Rust 警告，含 runtime 284、tools 27、AutoMan auto 5、proc-macro-error2 未来不兼容，本案不改 Rust。
- 按 UI-271 §6 从 P/samples/{A,B,restored} 发射到各轮 gen，先行计时脚本把 round 当变量导致 TypeError，保留 first-emit-A 后更名重跑。emit 0.0997/0.1090/0.0882s。离线 metadata 0.2535/0.2267/0.2351s。生成锁均 `5e3f6c5bd587117d7fcab876cbd8e0923a91b504264a5053420b157cf1347ee1`，仅新增 a2r_biz 和 autonix-counter，UI 锁未改。
- **首次真实错件**。三轮事先 emit，共用空 P/native 串行 locked release。A 冷编 219.5747s。B 和恢复 A 分别仅 0.2989/0.2529s，Cargo JSON 两个同名包均 fresh=true。B 的新 build-record 配上 A 的 ELF，finalize 和原 verify 均 rc 0。B 的 `launch-dev --render-mode independent --trace-script 'button:+,key:ArrowUp'` 实为 0→1→2，源及业务摘要均为 A。外部清单一致不能证明生成器编译了新源码。保留 P/stale/{B,restored} 和 stale.trace，B 错件 release `d00fb68ae85f639fc243f1fb5df1e656df9b9d49f5dadf069fbc2daa28bdad2e`。新检查器在 finalize 前能按 ELF 中的源及业务摘要拒绝错件，实测 rc 2。
- 同一缓存逐轮 `cargo clean --manifest-path "$P/$r/gen/Cargo.toml" --release --target aarch64-unknown-linux-gnu --target-dir "$P/native" -p a2r_biz -p autonix-counter`，再按 §6 编译 B 和恢复 A。清理 0.1005/0.1230s，编译 9.7103/9.9707s。两包 fresh=false，唯一 Cargo bin 及 readelf 均通过。三轮有效 finalize 6.2851/6.3395/6.3328s，包与 release 去写后 verify 2.1069/2.0912/2.0826s。A 与恢复 A 全同，B 单独。解释器 ld-linux-aarch64.so.1，直接依赖 libssl.so.3、libcrypto.so.3、libgcc_s.so.1、libm.so.6、libc.so.6 和上述解释器。

| 身份 SHA-256 | A 和恢复 A | B |
|---|---|---|
| source | `c1f155e256dc26a52322994d558421a71bf7d73378aaad137aeaf8d7b1780470` | `d61bd849f4b9e3b4cdd640e4b0141e6664c47185b1d277b78fcacfd93cd0b425` |
| a2r_lib_rs | `3d8dd2bca09dedd1e45eb642a33d738a945d25c989d2959a8dc4c6fe8e01b678` | `9e48de4f706fb22895826e2bb2c509de6b74f7ea490a34fdbd96396498d99af1` |
| ELF | `fac0ae1be6327ab1cc36f1f72cf672b92c3f6e1851a28d501e86af5c413be193` | `67efa3ff607969fb469db8aefd6b1523aceb186e0c1a74343ba3f0d15a60efd1` |
| release | `c7c4fd5b9950ec0c63fb9f0dea1769eee928913c5d50d63550f821bac95f612d` | `cd5f5c7f9fe22b2d197812318bcc73e761fa38607a97af8ea0efba925a071965` |

**无头，真实进程。** 子进程不带 DISPLAY/WAYLAND_DISPLAY/WAYLAND_SOCKET。A2R 用 PATH=/usr/bin:/bin。h1 20 次调用累计 49.466922s，第 20 次父退出瞬间仍有工具 PID 3318152，脚本断言失败，未跑最后一项。复查进程已消失。h2 从新端点、干净输入重放 AV 全 7 项，累计 17.556491s。两次立即采样仍有进程，5.15ms 后均消失，最终残留 0。保留 AutoMan 生成的 .am/state.at 到独立材料，每次清出后再核输入。h3 对三件 A2R trace 用 `strace -f -e trace=execve,exit_group` 复核，另计约 7s，输出逐字一致。

- AV 三轮 independent / rq 的真实 auto → auto-ui-tool → --internal-vm-exec，入口 PID 分别 3325367/3325098、3325507/3325387、3326198/3325534，核项目绝对路径、ACE loader_entered、子进程实参和模式。三次独立均缺显示 101→1，三次 rq 均 connect 对应端点失败 1。desktop 误用返回 av.window/invalid-mode。均为预期拒绝。
- launch-dev 三件各模式 dry-run 6/6，spawned=false。真实包内 PID 3326140/3326203/3326273，trace 逐事件核两摘要、handler、state、texts，依 §5.2 为 0121010/0232020/0121010。A 无显示 101→1，缺宿主 rq 客户端 3310490 返回 connect 指定端点拒绝。默认 x86 验证 ARM、B 配 A release、desktop 模式分别被 unsupported arch、manifest_sha256 mismatch、not declared 拒绝。此处不计真窗，不能代签同一解锁会话的 V-04。

### 2026-12-20 · stage: work · r4 · T-03 完成，T-04 blocked

实施树 `plan-277-dev@8dd596ef8d928eb8eb017ea0c984943187d06b3b`。从 UI 基面到此只改 Counter 输入工具、检查器、单测和两份指南。Git 字节重放 A/B/restored 与原样本清单逐字一致。运行时代码、锁、主题和样本未变。当前 SD-01～03 待 T-08 对照真实合同复核。未进入 execution_done。

**检查器。** `scripts/check_spark_counter_matrix.py` 分发布前、三轮准备、实测证据三个入口。P 已在本节登记，REV 为 `7dafbb88ad4677e88e9c7a5f58bf9b7eb0b3df40`。在本案实施树运行 `python3 -B scripts/check_spark_counter_matrix.py --root "$P" --revision "$REV" --prepare-only`，0.613s，rc 0，x11=NOT_RUN。P/final-prepared.json SHA-256 `bb18c74a91303f195c0f9e0d96928f0e6a0eb827ebc36d2e4204deaa982273ff`。换 `--check-build B --elf "$P/stale/B/candidate/counter/bin/autonix-counter"` 以 stale ELF source_sha256 拒绝，0.110s，rc 2。将 h3/B.out 真实业务输出填入 runs，`--evidence "$P/trace-only.json"` 缺 X11 场景拒绝，0.603s，rc 2。验收器按实测标签与独立 PNG 交叉核验，重复像素不能证明不同值。无 OCR，复审仍须看原图。真实 X11 失败副本未取得。

**执行账。** 单机先查 ps、材料登记与 worktree，重任务串行发起。23:55 见 ace-av-core 列表，结束后开始工具。23:57:28～23:58:06 避让 Lang-1391 对象准备，00:02:03～00:03:35 避让 Lang-1398 的 prepare 和 dynamic_scalar，00:04:27～40 避让 Lang-1391 spark_elf。其间继续核样本和写工具。重建批内轻量恢复 A 编译时另见 1398 列表准备并行，不作性能对照。00:05:21～07:06 先做无头单项，OS-103 maker 完成后启动 Rust 专项。末轮 Python 测试 00:10:29～12:07 等待 OS-103 release 与 1391 编译空档。以上为观察区间，未把并行工作算入测试时间。

UI 运行 `cargo test --offline --locked -j5 --no-run --message-format=json`，按 §6 两个 package 与特性，runtime 加 `--test plan275_component_iteration`。按 JSON 给出的精确测试文件依次 `--list`、`--test-threads=1 --nocapture`，ACE_NODE_DESKTOP_PREPARED_RUSTC=本机 rustc --version。plan250 内现有 provider 构建反控作为集成测试，保留原检查。四目标联合墙钟 64.207s，清理含在执行内，未单测清理。无忽略、无过滤、无失败。

| 目标 | 发现/执行/通过 | 准备 s | 发现 s | 执行 s |
|---|---|---|---|---|
| plan250_linux_av_window | 3/3/3 | runtime 共用 46.162016 | 0.012656 | 5.988619 |
| linux_rq_clients | 4/4/4 | 同上 | 0.006591 | 0.127212 |
| plan275_component_iteration | 1/1/1 | 同上 | 0.007885 | 1.109983 |
| plan271_spark_a2r_package | 4/4/4 | tools 10.372852 | 0.004690 | 0.306325 |

`python3 -B -m unittest discover -s scripts/tests -p 'test_spark_counter_matrix.py'` 最终 27/27，跳过 0，执行 0.037s、整命令 0.086s。早期子集 21/21、23/23。按 unittest.startTest 到 stopTest 再测 27/27，发现 0.020692s、执行含清理 0.031s、总 0.051949s，均 ≤10s。Python 3.12，无编译。以下各 ID 前缀 `test_spark_counter_matrix.`。合成正例仅验证检查器。另核指南 4 个链接、2 段 Bash 语法、3 份 Python AST，0.009241s。git diff --check 通过。

| 新用例 | 含 setup 和 cleanup 的秒数 |
|---|---|
| `InputTests.test_identical_pixels_cannot_prove_state_change` | 0.006997 |
| `InputTests.test_relabelled_build_with_stale_embedded_source` | 0.000816 |
| `InputTests.test_second_increment_changed_even_with_updated_manifest` | 0.001772 |
| `MatrixTests.test_close_survivor_does_not_update` | 0.000914 |
| `MatrixTests.test_complete_matrix_and_connection_name_reuse_across_generations` | 0.001686 |
| `MatrixTests.test_cross_delivery` | 0.000670 |
| `MatrixTests.test_duplicate_cannot_replace_restored` | 0.000626 |
| `MatrixTests.test_duplicate_connection_in_generation` | 0.000861 |
| `MatrixTests.test_fallback_window` | 0.000903 |
| `MatrixTests.test_locked_login` | 0.000490 |
| `MatrixTests.test_missing_key` | 0.001034 |
| `MatrixTests.test_missing_loss` | 0.001349 |
| `MatrixTests.test_old_event_replay` | 0.000978 |
| `MatrixTests.test_residual_listener` | 0.000904 |
| `MatrixTests.test_stale_b_count` | 0.001024 |
| `MatrixTests.test_stale_package` | 0.001030 |
| `MatrixTests.test_swapped_connections` | 0.000874 |
| `MatrixTests.test_timeout_is_not_recovery` | 0.000937 |
| `MatrixTests.test_trace_only_launch` | 0.001017 |
| `MatrixTests.test_trace_without_captures` | 0.000665 |
| `MatrixTests.test_wayland_outside_x11` | 0.000526 |
| `MatrixTests.test_wrong_av_argv` | 0.000494 |
| `MatrixTests.test_wrong_av_child` | 0.000506 |
| `MatrixTests.test_wrong_focus` | 0.000884 |
| `MatrixTests.test_wrong_generation` | 0.000978 |
| `MatrixTests.test_wrong_window_owner` | 0.000845 |
| `MatrixTests.test_zero_exit_without_host_lost` | 0.000938 |

**后续操作。** 00:12:25 再核 Spark 会话 9776，Type=x11、Active=yes、LockedHint=yes。复用 UI-279 的 `spark_weston.check_login(os.environ, None)` 返回 PREFLIGHT 2（0.007159s）。未解锁、未触及桌面、未连 Aunix，未运行 Weston。UI-279 的嵌套协议历史结果单列，不能补 X11。T-04 0/12、T-05 0/4、T-06 0/2，AC-02～06 未签。待已授权的正常解锁空档，复核 OS-103 无占用及 Xorg 身份后，在同一实施树依 `docs/guides/spark-counter-matrix.md` 从 AV 开始，按 §5.2、5.3 核每格，备齐真窗原图与失败副本后再做 T-07、独立复审和合入。暂存材料与五棵树仍在途，未推送。

### 2026-12-20 · T-07 前置交接，待真窗后冻结和补录

以下来源均为 auto-ui/277-m35-spark-counter-four-modes.md@r4，候选 `8dd596ef8d928eb8eb017ea0c984943187d06b3b`，运行输入与工具见 T-01/02。只交验证工具，当前无公用运行时、启动器、包校验或协议改动。交接单只登记请求和复验条件，不代表接收端已验。

- **W3a · UI-278 · UI-277-win-r01 · Windows-native · 待验。** 独立按 UI-275-win-r01 回执 `52902e76` 和实现 `eda3559a` 对照，样本与主题相同，核本期依赖差额。按 Counter 指南 §4 从 Git 字节镜像三轮。Windows 原生入口逐项按 §5.2 的鼠标、键盘、Home、Reset、切焦点、双开、关一留一和失联重启验收。独立核原生 100% 与 175%，不将兼容 DPI 代签。错件/错窗须拒绝。异常退至已验 UI-275 候选并隔离本轮状态。
- **W3b · OS-102 · UI-277-aunix-r01 · Aunix-x64-Wayland · 待按影响核定。** `3a1eeb0d` 到基面 UI runtime/tools src、样本、主题、UI 锁无差异。仅按本期实际交付的 x64 组合领取。重建按 Counter 指南 §5、UI-265 §6 和 `scripts/build_aunix_a2r_package.py`，每轮独立 work/out，默认 x86 验证，核外部摘要、加载和无 X11 依赖。按 V-04 核同源键鼠、实例与独占宿主代次，旧件拒收、失联不得静默回退。任何共享启动器、协议、包验证或依赖调整均重新核差，涉及 OS-100 则按其采用版复验。失败保留上个已验 x64 候选。ARM64 开发包不得转交安装。
- **S2e、S5a / OS-101。** Counter 单列平台样本，复用 §5.2 动作、窗口归属、焦点、实例和 EOF 模板。运行需同组语言依赖、AutoMan、X11 开发工具、主题、独立 RQHost、私有 XDG 及 A2R 动态库。上层业务另立预期。源、锁、工具、架构、协议、输入通道或宿主版本变化须重验对应格。双端和产品清单未代签。

### 2026-12-20 · work · r4 · T-04，V-02 实机 12/12

用户通知已解锁。01:12:54 复核本机 9776、Xorg 2960918、DISPLAY=:1，3840×2560、Active=yes、Remote=no、LockedHint=no。复核 P/final-prepared.json 内容逐字相同。运行身份同 T-02，实施提交 8dd596ef。场景均在授权会话，未解锁或更改系统设置。每次操作重核登录、客户窗及 _NET_WM_PID，切焦点后以 XTest 投递一次，XGetImage 读本窗实际画面并保存 PNG。先用四路径校准轮独立目读 0、1、2、3、0、−1、−2，再按像素匹配计数并目读全部 84 个标签。点击取现窗实际按钮中心。每场使用独占 m35-277-<tag>，RQ 单窗为第一代 -app-1。UID 私有运行目录为本案 auto-ui/S/<tag>。OS-103 无图形占用，启动 A2R 前曾因发现 QEMU 主动停下，核实为 -display none、无 VNC/SPICE 的无头探针才继续。未复用 Weston 窗口。

**首次与重放。** 探针 probe1 与 AutoMan 共用 stdin 导致输入行被转发给工具，关窗后给各启动器隔离 stdin。m02 首次点击后 220ms 截图仍为 0，不能据此断言丢事件。m02b 等待后画面目读 1，AV 独立字形模板未识别 RQ 字形，识别超时。m07 A2R 初值 0 亦被 AV 模板拒绝。按实机校准独立模板，延长按下与等待并在没有画面变化时只重读、不重复投递。完整重开 m02c、m07b 通过。保留各次原始记录至收尾。同名 XID 可在旧进程退出后被 Xorg 复用，证据同时匹配 PID、进程链、端点及动作。

| 场景 | 模式与轮次 | 启动器 → 实际客户端 PID | XID / 窗主 PID | 初值到 Reset | 秒 |
|---|---|---|---|---|---|
| m01 | av/independent · A | 3484383 → 3484397 | 0x6200002 / 3484397 | 0121010 | 6.198 |
| m02c | av/rq · A | 3513138 → 3513152 | 0x6200002 / 3513096 | 0121010 | 12.075 |
| m03 | av/independent · B | 3514037 → 3514183 | 0x6200002 / 3514183 | 0232020 | 6.852 |
| m04 | av/rq · B | 3514807 → 3514821 | 0x6200002 / 3514733 | 0232020 | 12.065 |
| m05 | av/independent · restored | 3515433 → 3515452 | 0x6800002 / 3515452 | 0121010 | 6.656 |
| m06 | av/rq · restored | 3516064 → 3516078 | 0x6200002 / 3516023 | 0121010 | 12.087 |
| m07b | a2r/independent · A | 3531673 → 3532582 | 0x6200002 / 3532582 | 0121010 | 10.503 |
| m08 | a2r/rq · A | 3536955 → 3537751 | 0x6200002 / 3536891 | 0121010 | 13.679 |
| m09 | a2r/independent · B | 3538627 → 3538669 | 0x6a00002 / 3538669 | 0232020 | 8.458 |
| m10 | a2r/rq · B | 3539127 → 3539226 | 0x6200002 / 3539086 | 0232020 | 13.355 |
| m11 | a2r/independent · restored | 3541033 → 3541054 | 0x6200002 / 3541054 | 0121010 | 8.364 |
| m12 | a2r/rq · restored | 3542322 → 3543071 | 0x6200002 / 3542125 | 0121010 | 14.522 |

### 2026-12-20 · stage: work · r4 · T-05～07，AC-01～04 pass

同组同源。01:20:14～01:21:43 按 §5.2 交替投递，甲乙 (0,0) → (1,0) → (1,−1) → (0,−1)，关甲后乙仍 −1，再点减得到 −2。甲重开 0，乙保持 −2。4/4 逐次读双方，48 张 PNG 核对。RQ 共用同代，按顺序分配 -app-1/2/3，先关的甲乙 Closed，末窗后宿主打印末窗关闭并 rc 0、客户端 HostLost rc 0。

| 场景 | 甲、乙、新甲的 PID | XID 十六进制 | 宿主 PID | 秒 |
|---|---|---|---|---|
| p1 AV 独立 | 3548370 / 3549073 / 3552968 | 6800002 / 7000002 / 6800002 | 各自 | 18.431 |
| p2 AV RQ | 3554745 / 3555589 / 3557854 | 6200002 / 6200006 / 6200011 | 3554623 | 20.842 |
| p3 A2R 独立 | 3558960 / 3559466 / 3560775 | 6200002 / 7000002 / 6200002 | 各自 | 21.615 |
| p4 A2R RQ | 3561414 / 3561745 / 3562387 | 6200002 / 6200006 / 6200011 | 3561223 | 26.046 |

**失联 2/2。** 01:22 单独时段。每次先同登录、同端点请求，无窗、connect 指定端点失败 rc 1，再开并核属于本案的实际监听者。双窗到 (1,−1) 后只向本案第一代宿主送 SIGTERM，宿主 rc −15，无末窗关闭行。两客户 HostLost、rc 0，无超时。旧监听消失，死宿主留下的四个共享段均在同名第二代启动时清除。复用 -app-1 名称和 6200002 XID，新宿主和客户 PID 不同。0→1，无重放，末窗关闭后回收，无活监听，仅有合同保留的零字节 sock/lock 名称。16 张截图核对。断连时间取从发信号到确认进程退出的上界。

| 端点 | 缺宿主 ms | 宿主 PID 一代 → 二代 | 原客户 PID 与断连 ms | 新客户 | 秒 |
|---|---|---|---|---|---|
| AV m35-277-l1 | 5645.971 | 3564963 → 3565722 | 3565032 / 73.852，3565325 / 73.927 | 3565880 | 22.194 |
| A2R m35-277-l2 | 7304.579 | 3568702 → 3569971 | 3569093 / 9.385，3569676 / 9.472 | 3570412 | 30.306 |

**检查器修正。** 8dd596ef 对正确 m02c 误报 wrong HostLost outcome。按 rq-execution-input-and-host-services §7、linux-av-session 与 rqhost.rs WindowClosed 路径，正常关末窗也可 EOF。实施树 `plan-277-dev@7f98f066fe8d8c49b43f24ef1df598e63bc5856a` 同时核宿主终态、末窗日志、前窗关闭、两个客户的失联原因与独立代次。无协议或产品改动。18 组共 264.245s 现场操作，含启动、取证、关闭，校准/首败另列不计入合格样本。P/live/matrix.json SHA-256 `fcfcd677b1fe42a258a678767baafc84458697646e3e6bb36831c31f834f38a5`。用 §6 检查器加 `--evidence "$P/live/matrix.json"` 3.551s rc 0。全部 148 张业务帧目读，87 个启动、代理、客户和宿主 PID 复查无存活。另核包内 A2R 全部派发的两摘要和文本与实际帧一致，未用 trace 替代截图。

实测副本各改一项重放 CLI，分别 rc 2，错误命中预期，秒数为重复补格 1.026842、A 替 B 1.994962、错窗主 0.968029、缺动作 1.351837、串值 2.769041、缺 HostLost 3.451539、错代 3.525932、旧事件 3.745973、监听残留 3.443816。无头首败和重放见 T-02。真实校准与拒绝副本只留在在途材料区。

按 T-03 命令 30/30、0 跳过，执行 0.052s、墙钟 0.114s，逐例计时复跑发现 0.030943s、执行含清理 0.050s、总 0.081092s，最长 0.011802s。Python 3.12，无构建，前缀 test_spark_counter_matrix.。本轮不改 Rust 和输入，复用同锁、同源、同工具 12/12 专项。等待占用与 CLI 抽样分开。测试前无其他 Cargo、X11 测试占用，OS-103 另有命令行 Nix 进程。

| 冻结用例 | 秒 |
|---|---|
| `InputTests.test_identical_pixels_cannot_prove_state_change` | 0.011802 |
| `InputTests.test_relabelled_build_with_stale_embedded_source` | 0.009993 |
| `InputTests.test_second_increment_changed_even_with_updated_manifest` | 0.001878 |
| `MatrixTests.test_close_survivor_does_not_update` | 0.000969 |
| `MatrixTests.test_complete_matrix_and_connection_name_reuse_across_generations` | 0.001794 |
| `MatrixTests.test_cross_delivery` | 0.000685 |
| `MatrixTests.test_duplicate_cannot_replace_restored` | 0.000625 |
| `MatrixTests.test_duplicate_connection_in_generation` | 0.000884 |
| `MatrixTests.test_eof_without_last_window_close` | 0.000828 |
| `MatrixTests.test_fallback_window` | 0.000929 |
| `MatrixTests.test_first_window_cannot_claim_last_window_eof` | 0.000889 |
| `MatrixTests.test_last_window_close_is_not_forced_loss` | 0.000897 |
| `MatrixTests.test_locked_login` | 0.000499 |
| `MatrixTests.test_missing_key` | 0.001046 |
| `MatrixTests.test_missing_loss` | 0.001409 |
| `MatrixTests.test_old_event_replay` | 0.000979 |
| `MatrixTests.test_residual_listener` | 0.000905 |
| `MatrixTests.test_stale_b_count` | 0.001063 |
| `MatrixTests.test_stale_package` | 0.001122 |
| `MatrixTests.test_swapped_connections` | 0.000961 |
| `MatrixTests.test_timeout_is_not_recovery` | 0.001118 |
| `MatrixTests.test_trace_only_launch` | 0.001330 |
| `MatrixTests.test_trace_without_captures` | 0.001139 |
| `MatrixTests.test_wayland_outside_x11` | 0.000616 |
| `MatrixTests.test_wrong_av_argv` | 0.000586 |
| `MatrixTests.test_wrong_av_child` | 0.000603 |
| `MatrixTests.test_wrong_focus` | 0.000924 |
| `MatrixTests.test_wrong_generation` | 0.000996 |
| `MatrixTests.test_wrong_window_owner` | 0.000971 |
| `MatrixTests.test_zero_exit_without_host_lost` | 0.000942 |

**交接冻结。** 上述 W3a UI-277-win-r01、W3b UI-277-aunix-r01 及 S2e、S5a/OS-101 接收清单改用 `7f98f066fe8d8c49b43f24ef1df598e63bc5856a`，运行来源仍为 T-01/02。W3a 的 UI-278 记录 a377e32f 已独立核相同 A/B 输入，尚需 Windows 支持的原生入口与桌面测试，非 Linux 不传 --av-window。W3b OS-102 V-04 按采用版领取。当前无公共接口增量，无需在本案等待或代签任何目标机。仅提交工具、测试和可复用指南，建议三条 SD 作为既有合同实证注明范围。下步 T-08 独立核 §7、真实重放与 SD。

### 2026-12-20 · stage: review · r4 · final pass · T-08

[独立复审](../../reviews/plan-277.md) 核定 handoff `4cba8a60`、reviewed_commit `7f98f066fe8d8c49b43f24ef1df598e63bc5856a`。AC-01～05、V-01～05 通过。原会话实机 r1 重放 A2R B 独立窗 11.807s、r2 AV 双客户失联重开 26.313s。复验检查器 3.531s。独立上下文复核原始证据与正反例共 6.282262s，另核错 B、仅 trace、正确 B 分别 0.253/0.802/0.207s。工作和重放共 163 张图、100 个 PID，独立比对通过。SD-01～03 限既有规范实测判据。复审时三棵只读依赖树已不在，提交、锁与产物身份已复核。AC-06 交合入收尾。

### 2026-12-20 · stage: merge · r4 · T-09，AC-06

在 `7933d717` 上 rebase，range-diff 四项等价。8dd596ef → 2c8194bb，7f98f066 → `a5c1d5c9887692e7b219dd07744e4a2424981dad`，a21a6229 → a63f25ee，65ed03c7 → `997a13b3ba620ace180bb878fc48f007e33a4c8b`。本机 master 快进，保留其他会话和远端进度。检查器 SHA-256 `d2129f4121ba2086ec8aa7e2fae4657db7dcd4645655aadb2d81bce8bd08dd58`。复核三份运行规范已落地，SHA-256 前缀依 SD 顺序为 1f34b297334b、41244f99a596、507a19662baa。UI 设计 §8.2 及本案指南指向归档。无公共包格式、协议、工具和运行时代码改变。

01:29:18～01:32:09 避让 OS-100 的交叉和 provider 编译。变基后在冻结树再次跑 Python 检查器 30/30、无排除，测试 0.047s，命令 0.108s，完整 18 场景 CLI 3.414s 通过。复用 7f98f066 脚本同字节的 30 项逐例计时、9 个真实错误副本、同源 UI Rust 12/12、工作阶段和复测窗口证据，检查未变更实现与消费身份。此次合入不重建应用，不跑语言全量或跨机专项。计划归档、W3 目标与报告链接一并核对，守卫清理结果另记。

### 2026-12-20 · stage: merge · cleaned · pass · 9/9

归档 `5b0572aa2962df2d1d3c60910e6531a9036b0307`，联合排期 auto-lang `a436df10aa389c5f311c98c641e4c81fe8e84f2c` 仅更新 UI-277 状态和引用。归档后核本案 40 处链接、9 个完成标记（0.004256s）及路线 3 处交付链接（0.000733s）。仅调整 UI-278 的本案相对链接，保留其他会话工作。未推送。

收尾逐项对照 P 下 host、native、samples、replay、三轮 gen/candidate、stale 首败、临时探针、TMPDIR、h1～3、live 原始采集及失败副本和 auto-ui/S 下短 XDG。无外置 SDK、安装根、额外目标目录或未结具名持有。材料区 `~/autostack/plan-artifacts/plan-277/auto-ui` 已核登记，删除 37,788 项文件及套接字，共 16,408,078,705 字节，空 plan-277 目录一并移除。政策登记已转 deleted。

在原生 Linux 对本案两棵仍存在的树与登记材料执行 check-junctions.sh、父路径与全深度 lstat、挂载、同 UID 可读 /proc 的 cwd/exe/fd/maps 与监听检查，零链接、无观察到的占用。其他 UID 和不可读系统进程未遍历。核已合入祖先、仓路径和含忽略项整树干净后移除 auto-man（599 文件，3,831,976 字节）、auto-ui（5,863 文件，115,263,595 字节）、plan-277-dev 和空组目录。含守卫和登记共 4.470s。auto-lang、auto-down、auto-web 三个 detached 目录与工作树登记此前已消失，原因未知，未把它们计入本次删除量。已核原提交对象、各仓主检出与其他组，未删除其他组。归档实测摘要保留，原始截图、日志和可删缓存不再保留。

## 10. 待澄清事项

缺可用桌面由 S 预约，保留无头结果。与 UI-275 共改运行时先交采用提交再接手。需要改动公开包格式或 RQ 协议时，由 UI/OS 责任人列消费者与迁移方案再确认，本案不擅自扩大协议。
