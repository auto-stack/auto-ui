# LSP 的显式 AACE 工程诊断

适用范围为 `auto-lsp` 的显式 M4 诊断后端。依据 [PLAN-289](../../plans/archive/289-m4-aace-lsp-project-diagnostics.md)、语言仓 PLAN-1440 的 `M4PC/1` 协议与交付提交 `aace-dev@68a8f25d8`。默认 RACE 诊断、声明索引、补全和其他 LSP 能力保持原入口。

## 显式选择与配置

只有显式提供完整启动配置才选中生成版诊断；四个必填环境项必须同时存在且有效：

| 环境项 | 含义 |
|---|---|
| `AUTO_LSP_M4_PROJECT_CHECK_TOOL` | `m4-project-check` 的绝对路径 |
| `AUTO_LSP_M4_PROJECT_CHECK_FRONTEND` | `m4-project-check prepare` 生成的绝对目录（`IDENTITY`、`MANIFEST`、`units.bin`） |
| `AUTO_LSP_M4_PROJECT_CHECK_IDENTITY` | 外部记录的 64 位小写十六进制 blake3 身份，须等于目录内 `IDENTITY` |
| `AUTO_LSP_M4_PROJECT_CHECK_CONFIG` | 进入请求并被结果回传的配置键，协议 token 规则 |
| `AUTO_LSP_M4_PROJECT_CHECK_SNAP_ROOT` | 可选；适配器在其下创建并删除每请求私有快照根目录 |
| `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS` | 可选；检查预算毫秒数，范围 `1..=30000`，默认 `15000` |

四项均未设置时保持既有诊断路径。只设置部分项、相对路径、非法配置键/身份、缺工具、缺生成包文件或记录身份与目录身份不符时，显式选择进入具名错误态：`window/showMessage` 与日志报告 `m4.config/*` 或 `m4.tool/*`，不发布也不清空诊断，且**不会**静默改用 RACE 或默认 `ace` 后端。

## 工程快照与请求

一次检查捕获当时全部打开文档的 URI、纯文件名、LSP 版本、每文档打开代、完整内存原文、配置键和预期生成包身份。打开代由每次 `didOpen` 递增；关闭后同名同版本重开仍推进打开代。请求号在进程内单调唯一，随结果回传核对。

`M4PC/1` 快照目录只表达扁平纯文件名，因此：

- 工作区根必须已由 `initialize.rootUri` 宣告且为绝对路径；
- 每个打开文档必须是该根目录的直接子文件，名称为协议纯 `.at` 文件名（`[A-Za-z0-9_.-]+\.at`，非 `.` 开头，不含 `..`，长度 `4..=128` 字节）；
- 文件名与 URI 保持一一映射；同名冲突、根外文档、非文件 URI、嵌套/非法路径明确拒绝（`m4.request/*`），不覆盖工作区磁盘文件，不猜测或混淆 URI；
- 文档数 `1..=64`，单文件 `<= 512 KiB`，总量 `<= 4 MiB`，编码后请求体 `<= 8 MiB`；
- 版本与打开代均须 `>= 1`；包名为工作区目录名按既有 `synthetic_package` 规则规整后的协议 token；入口必须是快照中的文档并置于请求清单首位。

工作区磁盘原文不被写入。适配器为每个请求在配置的根下创建 `auto-lsp-m4-<pid>-<seq>` 私有目录，经 `--snap-root` 交给工具；正常退出、失败、超时、取消或关服后均删除该目录，工具被杀时由宿主清理残留。

## 调度、超时与生命周期

宿主每工程维持单飞调度：同一时刻至多一个 `m4-project-check check` 子进程。新快照到达时取消在途请求，只保留最新待跑请求；候选快照在启动前与发布前均重新核对。子进程标准输入写请求帧，标准输出只取单帧，日志只读标准错误；默认 15 秒检查预算（真实生成版检查在 Spark 约 4.1 秒，留出共享主机负载余量；可用 `AUTO_LSP_M4_PROJECT_CHECK_TIMEOUT_MS` 在 `1..=30000` 毫秒覆盖，缺省负例用短预算验证）。

超时、`didClose`、关服与新快照取代均取消并 `kill`（SIGKILL）后等待回收子进程，再清理私有快照，失败路径不留下孤儿进程或快照目录。关服从取消在途检查、等待工作协程退出后才返回。关文档本身不主动发布或清空诊断；它使覆盖旧快照的结果失效，剩余文档在后续变更后重新检查。

## 响应核对与发布

适配器只接受完整 `M4PC/1` 帧：固定帧头、状态与代码、公告载荷长度、blake3 摘要、精确尾行且尾行后无字节；退出码必须与帧状态一致（`ok=0`、`rejected=2`、`failed=3`）。`rejected`/`failed` 帧、无帧、坏头、截断、摘要不符、尾行/尾随字节错误及退出码错配均为具名拒绝，不解释为结果。

对 `ok` 帧，载荷第一行必须为 `M4PC-AUTO/1`。接收方核对：

1. 已取消则不发布也不清空；请求号、包、入口须与所答请求一致；
2. `affect` 完整覆盖当前打开文档集且无重复，逐文档核对版本与打开代：入口不符为 `StaleEntry`，其余不符为 `DocumentsChanged`；
3. 当前快照的全部文档内容、URI/文件名映射、入口、包须与请求快照一致；同版本同打开代的内容变化也拒绝（入口变化为 `StaleEntry`，其余 `DocumentsChanged`）；
4. 当前包、配置键及预期/实际生成包身份均须一致，否则分别为 `PackageChanged`、`ConfigChanged`、`FrontendChanged`；
5. 每条 `diag`/`unloc` 必须落在受影响文档上；`diag` 的半开字节区间须位于原文、落在字符边界、且 `slice` 等于原文切片，顶层声明区间（若有）也须合法；不满足时整份结果拒绝（`m4.payload/invalid`），不发布也不清空任何文档。

`diag` 按原文半开字节区间转成 LSP UTF-16 `line`/`character`：支持中文、非 BMP 表情（2 个 UTF-16 单元）、LF/CRLF/孤立 CR，以及文件末尾合法空区间。收到的诊断 `source` 固定为 `aace`，`code` 保留协议代码，`severity` 为 error，消息包含代码与原文切片（切片非空时）。

发布规则：

- 有定位诊断的受影响文档发布本次完整定位诊断列表，版本为实际检查的 LSP 版本；
- 本次确认零诊断（既无 `diag` 也无 `unloc`）的受影响文档发布空列表以清空；
- 仅有 `unloc` 的文档不虚构位置、也不按“无诊断”清空；保留 `stage`、`code`、`file`、`reason` 到错误日志（`m4-project-check: unlocated diagnostic ...`），旧发布原样保留；
- 任一核对失败、超时、取消、过期/迟到结果或异常帧均不发布也不清空；配置/工具错误经 `window/showMessage` 报告，纯过期结果记日志。

发布前在宿主读写门内重新捕获当前文档与身份，并在读完整个结果到发布完成期间阻止文档变更穿过，避免旧结果跨新编辑发布。

## 验证与未验范围

已在 Spark Linux ARM64 用真实 `m4-project-check`、真实 `auto-lsp` 进程和预制备生成包验证：

- `crates/auto-lsp/tests/m4_aace_diagnostics.rs`：真实工具的未保存依赖编辑（`bind.unresolved` 指向 `util.at` 原文 `nosuch`）、修复清空、磁盘原文不变；中文/emoji/CRLF 的 UTF-16 区间、EOF 空区间；同名同版本重开推进打开代并重查；真实工具后注入坏帧/截断/退出码错配/失败/拒绝保持上次可见诊断；关文档/关服取消并回收；超时报告；未定位载荷不虚构/不清空；旧结果晚到拒收；非法显式配置报告且不回退；私有快照无残留。
- `crates/auto-lsp/src/m4_project.rs`：请求编码与转义、路径/同名/越限拒绝、运行时配置校验、帧/载荷损坏、版本/打开代/内容/配置/包/前端变化、范围/切片/声明伪造、`unloc`、取消/超时/Spawn 失败的进程回收与快照清理。
- 关闭显式选择时默认路径：LSP 协议与增量/符号/语义 token 等既有用例通过；在 Spark Linux 上原有两项 `diagnostics::tests` 的 Windows 路径断言与 `p971_lsp_cli_real_binary_roundtrip` 的默认 ACE 宿主清理断言保持原失败（默认 `ace.host/unavailable`；ACE 宿主为 Windows-only），未把其算作 M4 通过。

未验证：Windows/Aunix 原生接入、真实 IDE 扩展操作、1432 交付后的受检事件诊断样本；这些归 M8.5-C 与 M4 联合冻结后续验收。`auto-lsp` 未新增声明索引或测试发现接口；它们保持原语言仓/服务器职责。

<a id="plan-294-persistent-m5ps-session"></a>
## 显式长驻工程会话后端（`M5PS/1`，PLAN-294，2026-12-26）

在保留默认 RACE 与既有 `M4PC/1` 单次检查路径完全兼容的前提下，`auto-lsp`（`crates/auto-lsp/src/m5_session.rs` + `backend.rs`）新增基于语言仓 `auto-host-runtime::service_session`（PLAN-1475）与 `service_diagnostic`（PLAN-1470）的显式长驻会话诊断后端：

- **显式选择与互斥**：新增四项必填配置 `AUTO_LSP_M5_PROJECT_SESSION_{TOOL,FRONTEND,IDENTITY,CONFIG}` 与两项可选配置 `AUTO_LSP_M5_PROJECT_SESSION_{SNAP_ROOT,TIMEOUT_MS}`（范围 `1..=30000` ms，默认 `15000` ms）。未配置时保持旧路径；同时配置 M4 与 M5（`m5.config/conflict`）、缺项（`m5.config/incomplete`）、配置键与前端包不符（`m5.config/frontend-config-mismatch`）或身份失配时均进入具名错误态，**零子进程启动、绝不静默回退至 RACE 或 M4**。声明索引、符号查询、补全与悬停不触发会话启动。
- **连接隔离、非阻塞核验与发布准入**：按 `ConnectionKey { workspace_root, config, frontend_dir, frontend_identity }` 隔离长驻连接；启动预检与每请求校验均在 `tokio::task::spawn_blocking` 中执行（不阻塞 Tokio 异步线程与文档锁），对 `IDENTITY`/`MANIFEST` 逐字节校验并对 `tool`/`session-driver` 核验文件元数据印章（任意变更或重连均触发全量 BLAKE3 重算）。发布前（`admit_m5_publication`）在宿主读写门内逐项核验取消状态、连接代次与失效信号、`impl_choice`、会话令牌、`seq > 0`、`request_id`、全量文档清单/版本/打开代/内容摘要与 `PublishIntent`（仅获准的 `PublishCleanClear`/`PublishDiagnostics` 可发布或清空），并以对应持有快照原文换算 0 基 UTF-16 范围。无执行权，不执行用户程序。
- **持有替换、异常保旧与进程树回收**：每次发布成功即签发 `ResultHold` 并立即显式释放上一轮旧持有；旧持有可在替换及会话关闭后只读存活至末次本地释放。`didClose`、同名重开、后发编辑覆盖、取消与 `shutdown` 均撤销迟到结果的发布资格。区分 `Responsive`、`Blocked`（超时）与 `Disconnected`（崩溃/退出）三态，故障期间保留上次有效诊断，按 PLAN-1475 回收子进程树并递增 `connection_gen` 重连重检；健康关服后会话、结果、持有、引用与字节计数全部归零，失联路径零残留子进程与临时快照。
- **Spark Linux ARM64 实测证据**：依托 `auto-lang@1675ec11f6` 制备 `rules-v1` 与 `rules-age-component-v1` 两套 `M5PS/1` 前端包，真实 `auto-lsp` stdio 实测 `m6_aace_lsp_session` **8/8 PASS**（全用例 `<= 8.43s`），覆盖双文件与组件三代连续编辑同 PID/同会话复用、与独立 `M4PC/1` 对照一致、30 轮连续编辑零残留、超时/`SIGKILL`/重连/进程树回收及配置互斥；同步保活 `m4_aace_diagnostics` 10/10、`m5_aace_component_diagnostics` 7/7 及默认 RACE 路径。Windows/Aunix 与真实 IDE 实机仍归 M8.5。

<a id="plan-298-cross-dir-and-multi-layout"></a>
## 多布局符号解析与跨目录诊断边界（UI-298 SD-298-02，2026-12-28）

- **单符号点号导入与工作区包前缀解析**：`workspace::resolve_use_statement` 除完整模块路径（`use util`、`use pac.lib.util`）外，还支持单符号点号导入（`use util.hello`）及匹配 `workspace_root` 目录名/合成包名（`synthetic_package`）的工作区限定导入（`use ws.util.hello`），先试完整路径、再试去尾符号父模块；仅当首段严格匹配 `workspace_root` 时才剥离包前缀，避免误剥无关祖先目录。未打开子目录文件（`cross`：`lib/util.at`）的悬停与跳转保持可用。
- **嵌套打开文档边界（M8.5 定稿）**：`M4PC/1` / `M5PS/1` 与 RACE `packages` lane 的 `valid_id` 均不承载嵌套模块路径；双轨对**已打开**的子目录文档（如 `lib/util.at`）维持显式拒绝/不支持（`m5.request/unsupported-path` 与 RACE `source.unsupported`），零静默降级。
- **语言侧 `use` 语法边界（诚实记录，不在 LSP 伪造或吞错）**：在 `auto-lang@8fdf05c4f1` 上，`use ws.util.hello`（`dotted`）与 `use util.hello`（`direct`）双轨诊断均一致通过（干净 / `bind.unresolved` vs `source.undefined`）；`use pac.*` 因 `pac` 为语言保留字（`r-pac`）被 AACE `rules-v1` 报 `source.syntax.5/8/9`、被 RACE 报 `source.unsupported`；`use util: hello`（`flat`）在 AACE `rules-v1` 通过、在 RACE `ace-frontend-autoparser` 报 `source.syntax`（`expected fn, found :`）。`auto-lsp` 原样透传生产方诊断，不改写语言语法或吞错。
