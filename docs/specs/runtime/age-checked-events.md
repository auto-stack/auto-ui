# AGE 会话的显式 AACE 受检事件

适用范围为 `age-ace-session` 的 `AgeSession`。依据 [PLAN-290](../../plans/290-m4-aace-age-checked-events.md)、语言仓 PLAN-1450 的 `M4CE/1` 协议、指南 `docs/guides/m4-checked-events.md` 与交付提交 `aace-dev@3282820921`（本案固定依赖 `aace-dev@80670887db`）。会话核心文件只依赖一个无外部依赖的 `CheckedEventSource` 抽象；`M4CE/1` 的命令客户端 `M4CheckedEvents` 只在本 crate 内适配语言仓交付契约，不复制语言仓测试模块，也不另立协议。

## 显式选择与来源

默认会话（`open`、`open_with`、`open_modules` 与各 `open_*_modules`）不带事件来源，编译、调度、观察与诊断路径不变，`event_backend()` 为 `race/ace-av`。

显式选择有三条入口，都是把一个 `CheckedEventSource` 交给会话：

| 入口 | 行为 |
|---|---|
| `open_checked(src, instances, ops, source)` | 单模块打开后立即对这份正文取受检结果 |
| `open_modules_checked(modules, entry, instances, ops, source)` | 多模块闭包的同上 |
| `attach_checked(source)` | 给任何已打开的会话接上来源；先对当前正文取结果 |

选中后 `event_backend()` 为 `aace-checked/ace-av`，`checked_events()` 返回 `(组件名按声明序, 所绑正文代)`。来源拒绝（错生成包、坏源码、生产方缺失或被禁用、响应不属于本次请求）时入口返回具名错误，会话不成立或（`attach_checked`）保持默认路径与全部账面。

`M4CheckedEvents` 的输入：

| 输入 | 含义 |
|---|---|
| `tool` | `m4-checked-events` 可执行件 |
| `gen1` | 已制备的 Gen1 目录，绝对路径；须有 `compile.manifest` 与 `aac1053-compile.exe` |
| `state_root` | 调用方给的私有目录；来源在其下按会话 PID 建 `s<pid>` 状态目录，来源离开时删除 |
| `identity` | `compile.manifest` 首行（包）与次行（编译器）；检查版本必须是 `m4ce-event/1` |
| 时限 | 单次检查的生产方时限，交给工具的 `--timeout-ms`，默认 10 秒 |

## 请求与响应核对

每次检查对包内每个组件运行一次 `m4-checked-events check`（独立进程、私有请求文件、`--state` 指向会话状态目录）。请求的 `files` 是会话的模块表（`<模块 id>.at`），`epoch` 与 `module_generation` 都是候选正文将落的 `body_generation`，`expected` 是来源身份；`instance` 与 `request_id` 带会话 PID 与组件序。

只有同时满足以下条件的结果才被接受，否则整体拒绝、不交出部分结果：

- `status = ok`；`protocol`、`request_id`、`entry`、`component`、`instance`、`module_generation` 回显与请求逐项一致，`snapshot` 非空；
- 响应 `identity` 的编译器、包、检查版本与来源身份一致（换错生成包在此拒绝）；
- 响应 `files` 的条数、文件名、`epoch`、字节数与这份模块表一致（结果与可运行包属于同一份输入）；
- `result.component` 等于所请求组件，`result.node_count` 等于包内组件数。

`rejected`（退出 2）、`failed`（退出 3）、`stale`（退出 4）转成 `source.session.checked-<status>: <code> <stage> [@模块[起..止]]: <消息>`；生产方未定位时写 `(unlocated)`，不从消息文本猜位置。工具无法启动、stdout 不是 JSON 或没有状态时为 `checked-producer-missing` / `checked-producer-failed`。

> **清单篡改前移拒控（PLAN-1482 / UI-298 SD-298-03）**：预期身份与未篡改制备目录不符时，仍在请求层以 `source.session.checked-rejected`（含 `identity`）拒绝；若 `compile.manifest` 被篡改导致制备身份剥离或冲突，`m4-checked-events` 在准备校验处提前拒绝并透传 `source.session.checked-failed: producer-manifest-refused producer (unlocated): ... identity`，两者均为 fail-closed 零降级。

接受的 `CheckedComponent` 保存消息变体（名、模块、作者文件内半开字节范围）与按序载荷槽（声明类型、模块、范围），以及有处理器的消息名。当前声明槽类型为 `int`、`str`、`bool`。

## 带参发送的入队前检查

`send_args`、`send_args_to`、`send_args_to_component` 在共同调度边界先按当前正文的受检结果检查，顺序为：

| 拒绝码 | 条件 |
|---|---|
| `source.session.checked-stale` | 受检结果所绑正文代不等于当前 `body_generation` |
| `source.session.checked-target-unknown` | 组件序越界 |
| `source.session.checked-instance-out-of-range` | 实例序 `>= max(instances, 1)` |
| `source.session.checked-message-unknown` | 组件未声明该消息 |
| `source.session.checked-handler-missing` | 消息已声明但没有处理器（定位到声明） |
| `source.session.checked-arity` | 实参数不等于载荷槽数（定位到声明） |
| `source.session.checked-type-mismatch` | 宿主值类型与槽声明类型不符（定位到槽） |
| `source.session.checked-int-out-of-range` | 宿主 `i64` 落在作者 `int`（i32）域外 |

拒绝不入队、不触发处理器、不改状态、不推进 `generation()`。通过的发送照旧进入原有调度：编译、原子提交与执行都是 ACE AV。AACE 只负责检查，不执行。

`dispatch_ticket()` 给出当前 `(pid, body_generation)` 的票；`send_args_with_ticket` 对别的会话的票返回 `source.session.dispatch-other-session`，对旧正文代的票返回 `source.session.dispatch-stale-generation`，都在检查与调度之前拒绝。该票在默认会话同样可用。

## 候选切换与正文代

`generation()` 是已应用的调度次数；`body_generation` 是正文代。同一正文内连续合法带参派发只推进前者。

- `update_module_checked`：候选先经进程内编译，再（显式会话）按 `body_generation + 1` 取受检结果，再走原有检查回调；全部通过才整体替换编译结果、模块表、正文代与受检结果。任何一步失败保留旧正文、身份、状态与可用事件，已提交的受检结果不被候选的结果覆盖。
- `commit_modules`：显式会话在替换前对传入的模块表取受检结果，失败不替换。`stage_modules` 只编译，不取结果。
- `restart`：正文代递增，先对同一份正文按新代次取结果；失败则保留停止状态与旧结果。
- 停止期间的检查、编辑与调度照旧以 `source.session.stopped` 拒绝。

## 测试与适用范围

`crates/age-ace-session/tests/m4_aace_checked_events.rs` 由 `AUTO_UI_M4_AACE=1` 显式启用，另需 `M4CE_TOOL`、`M4CE_GEN1_DIR`、`M4CE_IDENTITY`、`M4CE_AGE_SAMPLE`（语言仓 `samples/age-counter/main.at`，须在测试工程之外）。启用后缺任何输入即失败；未启用时用例直接返回并在输出里注明未执行，默认产品测试不要求安装研发工具。用例篡改生成包时使用硬链接副本并以 rename 覆盖，不改原制备目录。

已验证范围仅为 Spark Linux ARM64。沿用的执行职责与未覆盖项：

- 无参发送（`send`、`send_to`、`send_to_component`）、`tick*` 与异步完成消息仍只经进程内编译检查，不做受检前置检查。
- `float`/`double` 载荷、不支持类型的载荷由生产方拒绝；会话侧的类型映射保留这两个名字但无受检样本。
- 生产方对 `publication.status = failed` 的组件样本仍给出事件检查结果；组件发射与运行属 UI-291。
- Windows 产品保持 Rust ACE（RACE）；Aunix 与 Windows 的切换验证归 M8.5。通用会话协议与后端整体迁移不在本案范围。

<a id="plan-295-m6-published-abc-and-permits"></a>
## 显式 M6 会话、同源已发布 ABC 与执行许可（PLAN-295，2026-12-26）

在保持 `AgeSession::open`（默认 RACE `race/ace-av`）与 `AgeSession::open_checked`（UI-290 单次 `M4CE/1`）完全不变的前提下，`age-ace-session`（`crates/age-ace-session/src/m6_session.rs`）新增显式 `AgeSession::open_m6` / `open_m6_modules`（`AgeM6Session`），接入语言仓 `auto-host-runtime`（PLAN-1470 / 1475 / 1478）与 `auto-lang-ace-host::inprocess_service`（PLAN-1476）：

- **独立双协议同源核验**：按 `rules-age-component-v1` 或 `rules-age-package-v1` 绑定 `M5PS/1` 长驻会话与 `M4CE/1` 发布器，拒绝 `rules-v1` 及跨配置替代。两协议各自从同一份作者模块表（`AgeM6Module`、`author_inventory_blake3`）独立重算 `m4ce-snapshot/1\n` BLAKE3、文件名、版本、打开代、字节、请求号、组件/实例、发布身份与 `publication.status == "ok"`，**绝不跨协议直接比较摘要**；无发布载荷、同长度换字节、错版本/错实例、部分回显或属于别次请求的合法载荷均在准入前拒绝。
- **真实进程内已发布 ABC 与十轴执行许可**：经 PLAN-1476 `artifact_from_m4ce_publication` → `InProcessServiceHost::admit_artifact` 装载并校验 `published_abc_blake3 == loaded_abc_blake3`，不重建 AV 私有布局、零 `unsafe`、每事件新增外部进程数与本地 RACE 编译数恒为 `0`。检查成功与 `ResultHold` **绝不签发执行许可**；入队前（`PreEnqueue`）核票据、接收方、消息名、参数个数/类型、`i32` 域与受支持无参发送（如 `Reset`），显式拒绝未支持消息（如 `Tick`、`SelectDay(str, int)`），拒绝即 `0` 入队；出队派发前（`InFlight`）经宿主 `HostAuthorityRegistry` 复核 PLAN-1478 `ServiceExecPermit`（拒绝 `CompileTimeEval`、外源注册表、错实例、已撤权及过期代次），`0` 派发、`0` 提交。
- **原子换代、重连与零残留关停**：候选验证与初始化全部通过后才原子切换当前代；坏编辑发布 `source.type-mismatch` 诊断，旧实例仅在原许可仍有效时继续处理；修复换代改变处理器可见行为并令旧票与未撤旧许可全部失效。积压后撤权、跨代积压与重连（递增 `connection_gen`）均零执行；`close()`/`shutdown()` 阻断迟到到达，外部持有按末次释放精确回收一次，终态 `sessions/results/holds/refs/rows/bytes/live_instances/active_call_leases` 全归零且无残留子进程。
- **Spark Linux ARM64 实测证据**：依托 `auto-lang@1675ec11f6`，`m6_aace_age_session` **8/8 PASS**（全用例 `<= 6.40s`，覆盖 Panel 双实例 `[7,0,7]`/`[12,0,5]` vs `[0,0,0]`、Counter 零参 `Reset`、全量负控与换代重连），同步保活 `m4_aace_checked_events` 10/10 与 `age-ace-session` 默认全包 79/79。Windows/Aunix 与真实窗口联验仍归 M8.5。
