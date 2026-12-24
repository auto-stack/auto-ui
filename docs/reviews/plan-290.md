---
plan_id: PLAN-290
plan_revision: 1
review_scope: final
verdict: PASS
reviewed_commit: 921c38cc89e05fd8f694dd63547d4a6a48cbdfd0
docs_commits_reviewed: 7e986e9d (SD-01 spec + README entry), f227b84c (plan §9 work record)
base_commit: 808a8d9b (auto-ui/master)
branch: plan-290-dev
worktree: /home/zpm/.codex/worktrees/ui-290/auto-ui
date: 2026-12-24
reviewer: PLAN-290 independent final reviewer subagent (separate session; fresh context; did not implement; read-only implementation audit with independent test reruns)
---

# PLAN-290 Review · M4 · AGE 会话接入 AACE 受检事件

## Verdict: PASS

绑定实现提交 `921c38cc89e05fd8f694dd63547d4a6a48cbdfd0`（`plan-290-dev`，worktree `/home/zpm/.codex/worktrees/ui-290/auto-ui`，base `808a8d9b` 即 `auto-ui/master`）。其后的 `7e986e9d`（SD-01 规范 + README 入口）与 `f227b84c`（Plan §9 工作记录）均为纯文档提交，复审前 HEAD 为 `f227b84c`，`git status --short` 干净。`git diff 808a8d9b..921c38cc` 共 6 个文件 +1477/−1：`age_session_core.rs`（+394）、`checked_events.rs`（新，+430）、`lib.rs`（+5）、`tests/m4_aace_checked_events.rs`（新，+644）、`Cargo.toml`（+2）、`Cargo.lock`（仅 +1 行，把 `serde_json` 记为 `age-ace-session` 直接依赖，无其他变化）。复审全程未改任何实现、测试、规范或 Plan；`git diff --check` 干净。复审期内新增的测试探针文件已删除，提交前工作树保持干净。

## Reviewer Identity & Limits

实际复审者为独立指派的 final-reviewer 子代理会话（全新上下文，未参与实现，不信任工作摘要）：逐行读 diff、源码、测试、SD-01 与语言仓 M4CE/1 指南后，自行复跑启用/默认/回归/整包四组命令，并另做 3 个实现未覆盖的反例探针（跨组件同名不同 arity、无参发送、伪造生产方响应）。它不是第二位人类评审，也不是 Spark 硬件或 IDE 评审。

未验证/边界：Windows 产品与 Aunix 切换（M8.5）、`float`/`double` 载荷（生产方不支持，SD-01 已列明）、组件发射（UI-291）、真实生产方内部实现（只按其 M4CE/1 命令契约与身份绑定消费）、`t02-*`/`t04-*` 日志为 work 阶段证据（仅用于核对 §9 记录真实性，结论以本次独立实跑为准）。

## Baseline, Dependencies & Inputs

- 语义基线：PLAN-290 revision 1（§2–§7），依赖语言仓 1430/1432/1450 交付。
- 同级只读分离树（无软链接，`git -C` 核实）：`auto-lang` `aace-dev@80670887db`（含 1450 交付与指南 `docs/guides/m4-checked-events.md`、样本 `tests/aac-syntax/examples/m4-checked-events/samples/age-counter/`）、`auto-parser@c72274c`、`auto-web@f5ea253`、`auto-down@c4c9e89`。
- 生产方工具：`/home/zpm/.codex/worktrees/ui-290/auto-lang/target/debug/examples/m4-checked-events`，sha256 `bd879ae2aec7ff3daa052947b3436176a7754044871be9073dcd2fe5acfe445d`；AGE 样本 `main.at` sha256 `31f7e03b14bf587bcb79b4cfbdecff9d0a7428830cd6a0091e7dedb627275cda`。
- 制备目录 `/home/zpm/autostack/plan-artifacts/ui-plan-290/gen1-1`：`sha256sum -c gen1-1.sha256` 在实跑前与结束后均通过（`compile.manifest` `d860019f…`、`aac1053-compile.exe` `e68301d0…`）；身份文件 `identity.json`（compiler `f3ab8b15…`、package `7582693d…`、checker `m4ce-event/1`）与 §9 记录一致。
- 复审自建材料只写入 `plan-artifacts/ui-plan-290/review/`（伪造生产方脚本、探针源文件），未触碰 `gen1-1/`。

## Independent Findings (Code Audit)

- **来源绑定与身份**：`open_checked`/`open_modules_checked` 先按默认路径编译成立，再 `attach_checked` 对当前正文取受检结果，失败时会话不成立（或 `attach_checked` 失败保持默认路径与全部账面）。`M4CheckedEvents` 每次检查前核 `--gen1` 绝对路径、`compile.manifest` 与工具文件存在性；缺项一律 `checked-producer-missing`（具名失败，无回退）。响应必须回显 `protocol/request_id/entry/component/instance/module_generation/snapshot/identity/files`（名字、`epoch`、字节数）且 `result.component` 与 `result.node_count`（= 会话组件数）一致，否则 `checked-response-mismatch` 整体拒绝、不交出部分结果（`check` 先全部取回再 `collect::<Result<…>>`）。复审以伪造生产方探针证实：错 `request_id`、错 `node_count`、错文件字节均被拒，`stale` 判定转具名 `checked-stale`，完全回显的响应才被接受。
- **入队前检查**：`admit_checked_send` 只在显式受检会话生效，顺序与 SD-01 表一致（stale → target-unknown → instance-out-of-range → message-unknown → handler-missing → arity → type-mismatch → int-out-of-range），挂接在 `send_args_to`（node 0）与 `send_args_to_component`（显式 node）的共同调度边界，拒绝发生在 `schedule` 之前——不入队、不触发处理器、不改状态、不推进 `generation()`。声明按目标组件绑定：复审探针以 A/B 两组件同名消息不同 arity（1 vs 2）证实互不串扰（A 收 2 参、B 收 1 参均按目标声明拒绝并定位）。
- **代际与候选切换**：`body_generation` 全部三处递增点（`commit_modules`、`update_module_checked`、`restart`）都先对候选取受检结果再提交、失败即保留旧正文/身份/状态/可用事件；受检结果只随提交换代，进程内放行而生产方拒绝的编辑（`Add(text)`）保留旧代且旧正文可用。`dispatch_ticket` 钉 `(pid, body_generation)`，旧代与跨会话票在检查与调度之前具名拒绝；`restart` 后旧票作废。`admit_checked_send` 的 `checked-stale` 防御分支在三处同步点齐全的前提下当前 API 不可达，属安全冗余。
- **默认路径不变（AC-03 重点核）**：仅有的两个 `AgeSession` 构造点均初始化 `checked: None`；`admit_checked_send` 首行 `let Some(checked) = &self.checked else { return Ok(()) }`，默认会话零行为差异；`event_backend()` 默认 `race/ace-av`；新增公共 API 仅 `send_args_with_ticket`（加法，不改既有语义）。`open`/`update_module`/`tick`/`send`/`stop`/`observe` 等既有路径逻辑未动。默认（无环境变量）整包实跑通过。
- **无参发送边界**：`send`/`send_to`/`send_to_component` 不做受检前置检查（SD-01 已列明）；复审探针证实无参发送仍走进程内检查——未知名被拒、载荷消息空发被拒（arity 域）、单元消息照常派发。
- **进程与清理纪律**：`check_one` 以独立进程、私有请求文件、`--timeout-ms`（默认 10s）运行生产方，stdout 单帧 JSON；请求文件用后即删。`M4CheckedEvents::drop` 删除其服务过的全部 `s<pid>` 状态目录；测试 `Producer::drop` 删除 scratch。实跑后 `/tmp` 无 `ui290-*` 残留。篡改用例以 `cp -al` 硬链接副本 + 同目录临时文件 rename 覆盖，原制备目录 sha256 前后一致。
- **测试纪律**：新用例不构建任何前置物——工具为制备好的既存二进制（缺失即具名失败），Gen1 为制备目录，无 Cargo/rustc/ C++ 隐式构建可达路径；dev/test 档；`timed()` 计时从用例入口（含 producer 准备）到断言结束并硬性 assert ≤10s。未启用时用例打印 `AUTO_UI_M4_AACE is not 1: real AACE producer not exercised (<case>)` 后返回（本次实跑逐条打印，0.00s）；启用后缺 `M4CE_TOOL` 实测以 `panicked: AUTO_UI_M4_AACE=1 requires M4CE_TOOL` 失败（FAILED），不静默跳过。

## Acceptance & Evidence Map

| AC | Status | Evidence |
|---|---|---|
| AC-01 | PASS | 真实生产方决定发送：`ui290_v02_counter…` 实测 `Add(7)`→`(7,7)`、`Add(5)`→`(12,5)`、`(generation, body)=(2,0)`；`ui290_v02_multi_instance…` 多实例/组件定向只改目标；`ui290_v01_wrong_producer_identity_or_tampered…` 身份对调与改写 manifest 包指纹均 `checked-rejected`（stage identity），`ui290_v01_disabled_producer…` 缺制备目录 `checked-producer-missing`。复审独立复跑 10/10 通过。 |
| AC-02 | PASS | 拒绝可定位且无副作用：类型/数量/未知名/越界拒绝均带 `@app.main[起..止]` 且状态、`generation()`、`body_generation` 不变；同正文连续合法发送生效；坏编辑（进程内拒）与生产方拒绝编辑、回调失败、禁用生产方更新失败均保留旧正文可用（`send_args` 照常执行）；成功更新后旧代票 `dispatch-stale-generation`、跨会话票 `dispatch-other-session` 拒绝，停止/重开后旧请求作废。 |
| AC-03 | PASS | 适用回归 15+3+14 全过、整包 71 过；`event_backend()` 明确 AACE 检查 / ACE AV 执行职责；默认路径代码审计 + 无环境变量实跑不变（见上）。 |
| AC-04 | PASS | 独立复核 AC-01～03、来源身份、故障反例（含 3 个自设探针）、默认路径与改动边界；`age-ace-session` 自身零警告（依赖 crate ace-av/ace-core/av-core 等既有警告不在本案范围）；无静默回退；未启用路径逐条打印注明；SD-01 逐条符合实际行为；§9 证据与 `t02-*/t04-*` 日志及本次实跑一致。 |
| AC-05 | PENDING (merge) | T-06 merge 所有：冻结版本 §6 适用集合、SD-01/路线/归档落地与清理。 |

## Measured Checks（本次复审独立实跑，2026-12-24，Spark Linux ARM64，rustc 1.100.1，dev/test 档）

占用检查：起跑前检出 ui-291 之 cargo/rustc 波次在跑，按纪律等待至连续 3 轮（40s 间隔）无外部作业后起跑（等待约 2 分钟，记录为资源等待，不计入测试用时）；起跑负载 2.40，实跑期间负载 2.17–2.40。

1. 启用套件 `AUTO_UI_M4_AACE=1` + 四项环境变量，`--test m4_aace_checked_events -- --nocapture --test-threads=1`：**10 passed / 0 failed**，套件 24.54s，墙钟 **24.752s**（热树，无重编译）。
2. 回归 `--test legacy_ui_events_and_lifecycle_1297 --test s3 --test legacy_ui_reload_and_diagnostics_1297`：**15+3+14 passed / 0 failed**，墙钟 **0.538s**。
3. 整包（启用）`cargo test --offline --locked -j 4 -p age-ace-session`：**71 passed**（lib 0、legacy_events 15、reload 14、state_views 15、m4 10（6.42s）、s1 4、s3 3、s4 10），墙钟 **7.347s**。
4. 默认路径 `env -u AUTO_UI_M4_AACE … --test m4_aace_checked_events -- --nocapture --test-threads=1`：10 条逐条打印未执行注明、**0.00s** 全过；默认产品测试不要求研发工具。
5. 失败即报探针：`AUTO_UI_M4_AACE=1` 且缺 `M4CE_TOOL` 单跑 `ui290_v02_counter…` → **FAILED**，`panicked at m4_aace_checked_events.rs:45: AUTO_UI_M4_AACE=1 requires M4CE_TOOL`。
6. 复审探针（临时文件 `tests/zz_review_probes_290.rs`，已删除）：跨组件同名不同 arity、无参发送进程内检查、伪造生产方响应五模式（ok/wrong_req_id/wrong_node/wrong_files/stale）——**3 passed / 0 failed**，5.18s。
7. 警告：强制重编 `age-ace-session` 后全量警告均出自 auto-lang 依赖 crate（`ace-av` 14 条等）；本 crate 新旧文件**零警告**。`cargo fmt --check`：27 处差异全部位于本案未触碰的既有 `legacy_ui_*_1297.rs`/`s4.rs`；新/改文件 fmt 干净。
8. 材料完整性：`gen1-1.sha256` 实跑前后均 `OK`；`/tmp` 无 `ui290-*` 残留；worktree 在复审提交前 `git status --short` 干净。

### 新用例计时表（≤10s 门槛；"本次"为 reviewer 独立串行实测，"work r5"为 `t02-run-5.log` 对照）

| 新用例 | 断言要点 | 档 | 本次(s) | work r5(s) | ≤10s |
|---|---|---|---:|---:|---|
| `ui290_v01_disabled_producer_fails_loudly` | 缺制备目录 → `checked-producer-missing` + `compile.manifest` | dev/test | 0.065 | 0.081 | pass |
| `ui290_v01_open_binds_checked_result_to_the_running_package` | 打开即绑 `(Counter, 0)`；默认会话 `race/ace-av` | dev/test | 1.688 | 1.793 | pass |
| `ui290_v01_wrong_producer_identity_or_tampered_package_is_refused` | 身份对调 / 改写指纹 → `checked-rejected` identity | dev/test | 0.232 | 0.272 | pass |
| `ui290_v02_counter_two_checked_sends_reach_7_7_then_12_5` | (7,7)→(12,5)，`(2,0)` | dev/test | 1.728 | 1.753 | pass |
| `ui290_v02_rejections_are_located_and_leave_state_untouched` | 四类拒绝带范围，状态/代次不变；int 域与越界实例/组件 | dev/test | 1.715 | 1.755 | pass |
| `ui290_v02_multi_instance_and_component_target_change_only_the_target` | 多实例/组件定向只改目标；无处理器消息拒绝 | dev/test | 3.286 | 3.367 | pass |
| `ui290_v03_bad_edit_callback_failure_and_recovery_keep_the_old_body_usable` | 进程内放行编辑被拒于 `[180..183]`；修复换代；旧代/跨会话票拒绝 | dev/test | 6.318 | 6.426 | pass |
| `ui290_v03_disabled_producer_refuses_the_update_and_keeps_the_old_body` | 禁用/篡改制备件 → 更新拒，旧正文可用 | dev/test | 1.861 | 1.940 | pass |
| `ui290_v03_stopped_session_refuses_sends_and_restart_drops_old_requests` | 回调失败不换代；停止拒；重开旧票作废 | dev/test | 5.830 | 5.205 | pass |
| `ui290_v04_same_input_agrees_between_checked_aace_and_default_race` | 同输入两路径逐步同态，差异仅拒绝定位 | dev/test | 1.812 | 1.807 | pass |

§9 复核：`t02-run-1` 8/2、`run-2` 9/1、`run-3..5` 10/0、`t04` 10/0 与日志一致，首轮失败史如实保留；`t04-full.log` 墙钟 `11.820s`（§9 写 11.823s，3ms 转录差），测试计数逐项一致。

## SD-01 Audit & Frozen Document Delta

`docs/specs/runtime/age-checked-events.md`（新，81 行，提交 `7e986e9d`）与 `docs/specs/README.md` 入口（同提交）逐条对照实现与实测：三条显式入口与失败语义、输入表（tool/gen1 绝对路径/state_root 私有目录与 `s<pid>` 清理/identity/10s 时限）、响应接受条件清单、`rejected|failed|stale` → `checked-<status>` 转换与 `(unlocated)` 规则、八条拒绝码表及顺序、`dispatch_ticket`/`send_args_with_ticket`（默认会话可用）、候选切换四条（`update_module_checked` 编译→受检→回调→整体替换、`commit_modules`、`restart`、停止期拒绝）、测试启用方式与硬链接安全、沿用的执行职责与未覆盖项（无参发送/`tick*`/异步完成消息、float/double、UI-291 发射、Windows/Aunix）。未发现过度声明或与实际行为不符。冻结文档增量 = SD-01 新文件 + README 入口（`7e986e9d`）+ Plan §9 工作记录（`f227b84c`，+30/−8），合入时无需改词。

## Findings

**无阻塞性发现（F-00 无）。** AC-01～AC-04 成立，10 个新用例全部带实测计时且 ≤10s（最大 6.318s），无隐式构建、无静默回退、无未申报跳过。

非阻塞记录（R-NN，不改变 PASS；均为可选后续加固或边界说明）：

1. **R-01 · 响应回显按字节长度核文件**（`checked_events.rs` `files_match`）：只比名字/`epoch`/字节数，`snapshot` 只验非空不重算 BLAKE3。同一请求文件上同步调用 + 身份三要素（compiler/package/checker）绑定 + 生产方重算可执行件摘要，使现实风险低；但一个"身份正确却在等长不同内容上算结果"的坏生产方可通过回显检查。可选后续：客户端重算 `snapshot`（协议已含 BLAKE3 语义）。违反准则：无（AC 范围内身份绑定已满足）。
2. **R-02 · `state_root` 跨进程共用无护栏**：`s<pid>` 以进程内从 1 起的单调 pid 命名，两个宿主进程共用一个 `state_root` 时会同名碰撞：代次落后的一侧会被生产方 `stale-generation` 具名拒绝（fail-closed），但同代同 node 时请求文件同名互相覆盖、且两侧 Drop 都会删同一目录；极端情形（等长不同内容）理论上可互相消费结果。SD-01 已称 `state_root` 为"调用方给的私有目录"；建议在 SD-01 明示"须每宿主进程/每来源私有"或改用唯一后缀目录。违反准则：无。
3. **R-03 · `handlers` 行缺 `msg` 字段时被 `filter_map` 静默丢弃**（`checked_events.rs:355-361`）：方向 fail-closed（该消息随后按 handler-missing 拒绝），响应其余字段均严格校验，仅此处宽容。可选后续：缺字段按 `checked-response-mismatch` 拒绝。违反准则：无。
4. **R-04 · 既有 fmt 漂移**：`cargo fmt --check -p age-ace-session` 27 处差异全在未触碰的 `legacy_ui_*_1297.rs`/`s4.rs`（base 已然）；新/改文件干净。非本案范围，merge 可选统一清理。违反准则：无。
5. **R-05 · §9 墙钟转录差 3ms**（11.823s vs `t04-full.log` real 11.820s）；计数与逐用例表与日志一致。无需动作。

## Pending Closeout Gates (T-06 merge)

- 冻结版本（含 `921c38cc` 与文档提交）复跑 §6 适用集合，核 AC-05；避免与其他重构建并发（新用例最大 6.318s，共享主机重载会压缩余量）。
- 合入 `auto-ui/master`：SD-01 + README 入口按 `7e986e9d` 冻结落地；回填 UI 路线 §9 与语言仓 M4 §4A 的采用提交、适用范围与未验项，保留联合冻结的独立签收（1454）。
- 归档 PLAN-290（状态转 delivered/merged），按守卫清理专树与 `plan-artifacts/ui-plan-290/`（折叠 §9 摘要后删除制备目录、日志与 `review/` 临时材料）。
- 不得代签 Windows/Aunix、float/double 载荷、组件发射（UI-291）或整个 M4。
