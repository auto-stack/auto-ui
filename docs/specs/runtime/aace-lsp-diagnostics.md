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
