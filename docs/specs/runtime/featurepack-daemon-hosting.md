# FeaturePack daemon 宿主托管合同（声明、健康、配置边界与单实例）

> PLAN-083 交付合同（SD-01）。Windows 本地 FeaturePack/共享服务 daemon 的
> 宿主侧 canonical 行为：可选能力声明与健康核验、服务/宿主配置分界与受管
> 凭据解析、跨进程单实例门与共享 provider 生命周期。分类：runtime ｜
> 状态：active ｜ 来源计划：docs/plans/083-featurepack-daemon-runtime-contract.md

## 1. 适用范围与所有权

- 本页约束 **auto-ui 运行时宿主侧**：读 `apps.manifest` 声明、ensure（检活/
  spawn/就绪）、跨进程协调、把宿主配置投递给 App 后端。
- daemon 本体（服务实现、业务数据、policy 语义）归对应产品仓；OS 拥有受管
  policy 签发（`scripts/fp_provision_policy.{sh,ps1}`）与真实双应用联合验收；
  Reader/OS App 拥有自己的启动声明与客户端消费。
- 运行时**只**验证声明并精确传递：不生成凭据、不解释授权书内容、不把
  凭据写进公开 manifest 或日志。
- `autoos` 旧链（os-config `AUTOOS_DAEMON`）逐字保留（§8），不因本页改写。

## 2. manifest 声明（`apps.manifest` 条目 `daemon`）

```json
"daemon": {
  "port": 17819,
  "bin": "../../../auto-notes/target/release/notes-service",
  "env_port": "AUTO_HTTP_PORT",
  "health_interface": "notes.fpack/1",
  "ready_timeout_ms": 20000,
  "env": { "NOTES_DATA_DIR": "%APPDATA%/auto-notes/data" },
  "host": {
    "env": { "NOTES_RETRY": "2" },
    "credential": { "env": "NOTES_FP_CRED", "path": "%APPDATA%/auto-notes/data/fp-policy.json", "principal": "fp-reader", "field": "cred" }
  },
  "instance_key": "notes:default",
  "data_root": "%APPDATA%/auto-notes/data"
}
```

| 字段 | 必填 | 语义 | 非法时 |
|---|---|---|---|
| `port` | 是 | 端点端口（`http://127.0.0.1:<port>`） | 解析失败整表宽容跳过（既有） |
| `bin` | 否 | 仓相对可执行路径（平台中性；Windows 缺 `.exe` 自动补）；缺席 = 只探不孵 | — |
| `env_port` | 否 | spawn 期端口覆盖键；缺席 = `<NAME>_BACK_PORT` | 非 env 键语法 → 具名拒绝 |
| `health_interface` | 否 | `<name>/<n>`：名 `[A-Za-z0-9._-]` 首字符字母/数字、版本十进制、≤128 | 具名拒绝（不退回旧探活） |
| `ready_timeout_ms` | 否 | 就绪预算，200..=60000；缺席 = 调用方 5s | 越界具名拒绝 |
| `env` | 否 | **服务进程**非敏感 literal（spawn 时投递） | 空值/控制符/疑似凭据键/长 hex 值 → 具名拒绝 |
| `host.env` | 否 | **宿主后端**非敏感 literal | 同上 |
| `host.credential` | 否 | 受管凭据引用：`env`(注入键)、`path`(policy 文件，可缺省为基目录 `fp-policy.json`)、`principal`、`field`(缺省 `cred`) | 键语法/主体/字段/路径非法或与 literal 同键 → 具名拒绝 |
| `host.consumer_credentials` | 否 | 以桌面注册 App ID 为键、以受管凭据引用为值的非空映射（PLAN-134） | 与 `host.credential` 互斥，消费 App 未登记或凭据不可用时拒绝启动独立后端 |
| `instance_key` | 否 | 受管实例键，`[A-Za-z0-9._:-]`、≤96；缺席 = 条目 `id` | 非法字符/超长/空 → 具名拒绝 |
| `data_root` | 否 | 规范化数据根（`%VAR%`/`$VAR` 展开）；参与实例身份 | 空串/控制符 → 具名拒绝 |
| `strict_identity` | 否 | 严格受管服务身份核验开关（PLAN-141，默认 `false`） | 为 `true` 但缺 `health_interface` 或缺非空 `bin` → 具名拒绝 |

公开声明纪律：`env`/`host.env` 中出现疑似凭据键（`cred|token|secret|passwd|
password|apikey|api_key`，大小写不敏感）或形似凭据的值（≥32 位偶数长 hex）一律
**具名拒绝**——凭据通过 `host.credential` 或 `host.consumer_credentials` 受管引用。

### 按消费 App 选择凭据（PLAN-134）

桌面以注册表解析出的消费 App ID 查找 `host.consumer_credentials`，
服务名仍由该 App 的 daemon 声明确定。一个服务可为多个独立后端提供各自
的凭据，缺少消费身份、映射无命中、声明无效或凭据不可取得均具名拒绝。
使用映射的声明在服务未就绪时同样拒绝启动代理，防止向未配置的后端传入
继承环境。采用旧单凭据声明的后端沿用既有启动语义。

独立后端先清除该映射声明的全部凭据环境键，再投递命中引用的值及运行时
确定的服务地址。路由表不记录凭据，进程内后端无法获得这一按 App 配置。

## 3. 健康合同（就绪判定）

- 请求：`GET /api/health`（HTTP/1.x，loopback）。
- 预算：连接/读超时由探测点给出（首检 800ms、轮询 250ms；`ready_timeout_ms`
  约束整体就绪）；响应头 ≤8192B；响应体 ≤8192B（`HealthSpec::DEFAULT_MAX_BODY_BYTES`）。
- 支持集：`Content-Length`、`Transfer-Encoding: chunked`、连接关闭定界；其他
  framing（如 `gzip`）→ 具名拒绝，**不从任意无限 body 假定支持**。
- 响应体：JSON；允许 ≤2 层字符串信封（当前 Notes `JsonResponse<String>` 双层
  编码）；必须是对象，`interface` 与声明逐字相等，`status` 若存在必须为 `ok`。
- 裁决（具名）：
  | 裁决 | 含义 | 复用/拉起 |
  |---|---|---|
  | `Ready` | 2xx + 合法 body + 接口匹配 | 复用（零打扰） |
  | `NoListener` | 连接拒绝/超预算 | 允许 spawn |
  | `OccupiedElsewhere` | 有监听但不是 HTTP 目标（非 HTTP/无响应） | 拒绝复用、**不 spawn** |
  | `WrongInterface` | 2xx 但接口不符（错版/普通占用者） | 拒绝复用、**不 spawn**、不向其投递配置/凭据 |
  | `NotReady` | 非 2xx | 拒绝复用、不 spawn |
  | `BadBody` | 2xx 但坏 JSON/超预算/不支持 framing | 拒绝复用、不 spawn |
- spawn 后按**同一接口**轮询：只有 `Ready` 结束；`WrongInterface` 立即拒绝；
  其余等到预算截止（2xx 早到不提前 ready）。就绪不推导数据库写成功，业务提交
  仍以服务回执为准。
- **无 `health_interface` 声明**时保持既有语义：**只读状态行前缀 `HTTP/1.x 2`**——2xx 前缀即就绪，不读 body、不核 framing/字节预算、**不要求完整响应头**（与旧 `tcp_ping` 的"首段字节前缀判定"逐字同义；超大/截断/怪 framing body、头块永不终止均不影响就绪）。spawn 后轮询同理：非 2xx 继续等，2xx 结束（HTTP 503 初始态不构成终局拒绝）。
- **严格受管身份联动（PLAN-141）**：当 `strict_identity: true` 时，健康裁决 `Ready` 仅是就绪前提而非单独的信任依据；还必须通过 §6 的受管监听归属、进程存活、创建时刻与映像路径核验，才允许复用并投递宿主配置与凭据。

## 4. 服务进程配置（spawn env）

- 投递 `daemon.env` 的非敏感 literal + 端口覆盖键（`env_port`，值 = 端点端口）。
- 端口键由声明 `port` 权威，同名 `env` 项被覆盖（不允许声明与端口不一致）。
- detached spawn：`DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`，stdio 全 null，
  句柄即刻释放；桌面退出不杀共享 daemon（生命周期归 OS/服务自身）。

## 5. 宿主后端配置（公开声明与私有凭据的分界）

- 投递面：**独立进程后端**——native exe 应用子进程、Rust API 后端、显式独立
  模式的 VM HTTP 后端（§13；三者都经桌面 `DesktopBackends` 启动器）子进程。
  投递方式：子进程 `Command`/`TrackedSpawn` 的 env，并在 spawn 前剔除继承的
  同名键（宿主历史值不得泄漏/覆盖）。
- 键集合：`<NAME>_DAEMON=<url>`（`daemon_env_key` 派生：大写蛇形 + `_DAEMON`）、
  严格身份核验通过时的 `<NAME>_DAEMON_PID=<pid>`（`daemon_pid_env_key` 派生，如 `AUTO_GET_DAEMON_PID`，承载实际监听回环端口的受管服务进程 PID）、
  `host.env` literal、`host.credential.env` = 受管 policy 解析值。
- 拒绝投递与陈旧继承剔除（PLAN-141）：启用 `strict_identity: true` 的 daemon 在身份核验失败、冲突或查询失败时一律按 `Invalid` 具名拒绝（不落入 Rust 后端的 Offline 回退）；对允许在无受管下载能力下继续启动的消费方（如 AutoScape 原生子进程回退浏览器原下载），宿主仍须向子进程应用剔除清单（`host_strip_env`），强制移除陈旧继承的 `<NAME>_DAEMON`、`<NAME>_DAEMON_PID`、`host.env` 及全部声明凭据键。
- 消费 App 身份：声明了 `consumer_credentials` 的 daemon 只对带身份的解析给出配置（PLAN-134）。受管 VM 后端由 `DesktopBackends` 以 App 注册 ID 解析；native exe 应用子进程同样以其注册 ID 解析（PLAN-135，`launch_app_outproc`；已知限制：按 App 目录名启动且目录名与注册 ID 不同的 App，解析时使用的仍是启动名，因而拿不到按 App 签发的凭据）；进程内路径不带身份，不获得凭据。
- 受管凭据解析：读 `path`（或缺省 `<base_dir>/fp-policy.json`），在
  `entries[]` 中按 `principal` 命中取 `field`；值必须非空、无空白/控制符、
  16..=512 字符。错误只回显主体/路径/字段，**不回显值**；Debug 输出打码为
  `<managed-credential>`。
- 明文边界：凭据不出现在公开 manifest、诊断、日志、回执中；只出现在目标
  子进程 env。
- **in-proc 接口缺口（明确记录，不是静默降级）**：VM/解释态 App 的
  `Env.get` 是进程全局（`auto-lang/crates/a2r-std/src/env.rs` = `std::env::var`；
  VM `auto.env.get` 同源），无法给同一进程内多个宿主做凭据隔离。因此：
  - in-proc 只注入非敏感键（地址与 literal），凭据**不写**进程全局；
  - 运行时输出具名缺口诊断（`[plan083] ... 仅独立进程后端持有凭据`）；
  - 「轮流设置同名全局变量」不得作为隔离实现或验收通过方式。
  该缺口需 auto-lang 增加显式上下文（另一仓/另一计划），本页只固定边界。
  进程内缺口不变；需要凭据的 VM 后端按 §13 显式选用独立进程模式。
- 生效时序：宿主配置在后端首次请求前可见——解析/ensure 必须发生在后端
  spawn 之前（桌面启动器在 spawn 前解析共享 provider；在位复用与重开恢复
  不依赖运行期改写全局变量）。

## 6. 实例身份与跨进程单实例门

- 身份 = `user + instance_key + port + 规范化 data_root`（路径统一为小写
  `/` 分隔、去尾斜杠；`<none>` 表示未声明）。仅靠路径文本别名或进程内
  `DID_SPAWN` 标记**不构成**身份。
- 互斥：Windows 以锁文件 `share_mode(0)` 独占打开实现单写者（等价 named
  mutex）；进程异常退出由 OS 关闭句柄释放，无陈旧锁。非 Windows 为
  `create_new` + 陈旧 TTL 回退（Windows 是合同平台）。
- 实例标记：就绪后原子替换写入 `{instance_key, data_root, port, pid, started_at, process_creation_time?, executable_path?, generation, host_pid?}`，**按端口**定位（同端点唯一 owner）。`pid` 记录实际受管服务进程 PID，`host_pid` 记录拉起它的宿主 PID，明确区分宿主与服务监听进程。
- ensure 序（兼容模式，`strict_identity: false`）：快路径探测 → `Ready` 且身份一致（或缺席）→ 复用；否则取锁 → **锁内二次探测** → 仅 `NoListener` 才 spawn → 同接口轮询 → 就绪后写标记 → 释放锁。取锁失败 = 输家：在 `lock_wait` 内有界轮询，见到 `Ready` 即按身份复用；锁释放则重试；超时具名 Offline（携带最后裁决）。失败/超时回收本次标记并释放锁。
- 身份冲突：同端点、标记身份不一致（不同数据根/实例键）→ **具名拒绝**，不得悄悄采用另一数据根的库。标记缺席（手工启动的服务）仅在兼容模式且健康接口已核验时允许复用，并记录 owner 未知。
- 严格受管服务身份绑定（PLAN-141，`strict_identity: true`，Windows 正式桌面 IPv4 回环）：
  1. **首次启动**：宿主在释放子进程句柄前经 `child.as_raw_handle()` 采集 `(pid, GetProcessTimes creation_time, QueryFullProcessImageNameW 规范化路径)`；轮询到 `Ready` 后，必须经 `GetExtendedTcpTable(AF_INET, TCP_TABLE_OWNER_PID_LISTENER)` 核实 `127.0.0.1:<port>` 存在唯一精确回环监听者（且无 `0.0.0.0:<port>` 通配冲突）且其 PID 等于刚启动的子进程 PID，同时确认进程存活（`WaitForSingleObject == WAIT_TIMEOUT`）、创建时刻与声明 `bin` 路径一致，再以 Windows `MoveFileExW` 原子替换写入完整标记并复核一次，方才返回已核验身份（`VerifiedDaemonInstance`）。
  2. **可信复用与并发安全**：绝不允许标记缺席、旧格式缺少 `process_creation_time`/`executable_path`、监听 PID 不符、PID 复用（创建时刻变化）、映像路径不符或系统查询失败时复用。快路径遇到缺标记或监听暂未收敛时，先落入单实例锁门以避免与正在启动写标记的并发赢家竞态；在锁内确认 `Ready` 仍无法通过严格核验时，立即终局具名拒绝，不 spawn、不投递凭据。
  3. **重启与代次失效**：服务退出后端口返回 `NoListener`，锁内先记录旧 `generation` 并删除陈旧标记，再重新 spawn 新实例、核验新 PID 与新创建时刻后递增 `generation` 写回；若端口在旧服务退出后被未受管同接口服务抢占，旧标记核验立即失败并拒绝投递。
  4. **平台边界**：非 Windows 平台遇到 `strict_identity: true` 时 fail-closed 具名拒绝，不降级为无身份复用。

## 7. 共享 provider 生命周期与后端去重

- 声明 daemon 即应用后端（pac `back_port` == `daemon.port`，如 Notes 17819）：
  桌面启动器**不**启动第二份自有后端、不把该端口当"已被占用"拒绝，路由直接
  指向已核验身份的 daemon（`strip: true`）。
- 普通端口占用仍按既有规则具名拒绝；共享复用只发生在声明与身份校验之后。
- 共享 daemon 独立于任一主窗口/宿主进程寿命（detached + 标记归属）；自有
  后端仍由 owned-process 设施按既有规则清理。

## 8. 兼容矩阵

| 场景 | 行为 |
|---|---|
| 无任何新字段（autoos/musk/jade-garden 等） | 旧 2xx 探活、路径式 `bin`、`env_port` 派生、`<NAME>_DAEMON` 注入——**逐字不变** |
| `autoos` 旧链 | `ensure_ready`/`AUTOOS_DAEMON` 原样，不走 manifest 新字段 |
| 仅 `health_interface` | 严格核验；错版/坏 body 拒绝复用且不 spawn |
| `health_interface` + `ready_timeout_ms` | 预算覆盖调用方缺省 |
| 仅 `env` | 服务进程多投递 literal；端口键仍权威 |
| `host.*` | 仅独立进程后端投递；in-proc 见 §5 缺口 |
| `instance_key`/`data_root` | 跨进程门 + 身份核对；缺失 = 条目 id + 无数据根身份 |
| `strict_identity: true`（PLAN-141） | Windows 回环监听 PID + 存活 + 创建时刻 + 映像路径严格绑定；失败按 `Invalid` 拒绝投递并剔除陈旧继承键；缺席保持兼容模式 |
| pac `back_process: "managed"`（§13） | VM 后端走独立受管子进程；未声明 `api: "vm"` 仍走进程内会话（零变化） |
| 未知字段 | 按 manifest 既有宽容（忽略），不阻断启动 |

## 9. 债务关闭映射

| 债 | 原缺口 | 本合同的收口 |
|---|---|---|
| DEBT-003 | 2xx 前缀即 ready，不核 body/interface | §3 健康合同（`health_interface` + 具名裁决 + 预算/framing） |
| DEBT-004 | spawn env 仅端口键；宿主拿不到凭据 | §4/§5 服务/宿主配置分界 + 受管凭据解析 + 子进程精确投递（in-proc 缺口具名） |
| DEBT-005 | ping→spawn 无跨进程互斥，可双 spawn | §6 身份 + 独占锁 + 锁内二次探测 + 输家复用 + 标记核对（spawn 事件 = 1） |

债务在实现交付后关闭（本页随合并落主干）；OS 侧真实双应用验收仍归 OS-067 T-04。

## 10. 消费接口（OS / Reader）

- OS：声明 `health_interface`/`instance_key`/`data_root`/`env`/`host.*` 并提供
  受管 policy；`bin` 用路径式发布件（不带命令行）。真实双宿主编排由 OS 拥有。
- Reader：宿主后端 env 键固定 `<NAME>_DAEMON`（`015_NOTES_DAEMON`）+ 自有凭据
  键（`NOTES_FP_CRED` 由 `host.credential.env` 声明）；`NOTES_DAEMON` 保持
  独立/测试覆盖语义。
- AutoGet 严格身份消费接口（PLAN-141）：
  - 宿主在核验通过后投递 `AUTO_GET_DAEMON`、`AUTO_GET_DAEMON_PID`（实际监听 PID）与按消费 App 签发的凭据（AutoScape 为 `AUTOGET_HANDOFF_CRED`；下载中心与 Explorer 为各自 `DOWNLOADS_FP_CRED`）。
  - 生命周期边界：宿主在子进程启动投递时刻担保端点归属，不动态改写已运行子进程环境。AutoScape 原生客户端每次发送带凭据请求前按 `GetExtendedTcpTable` 核对监听 PID == `AUTO_GET_DAEMON_PID`，不符则零请求并回退浏览器原下载；服务重启后须经桌面宿主重启消费进程以获取新代次身份。
  - 诊断只暴露：实例身份（`instance_key/port/data_root/pid/creation_time/generation/bin`）、健康裁决、policy 主体/路径/字段，不含任何凭据值。

## 11. 当前缺口与不可达（如实记录）

- in-proc 宿主凭据隔离（§5）需 auto-lang 显式上下文；本版只保证不写全局。
  需要凭据的 VM 后端经 §13 的显式独立模式获得与 Rust 后端同等的子进程投递。
- 受管 VM 后端（下载中心与 Explorer 代理）在桌面启动期受宿主严格身份门保护；运行期服务重启后的代理侧主动 TCP 监听表复核因 AutoLang VM 标准库尚无对应 FFI 未覆盖，现行合同要求重启服务时随同重启桌面代理。
- `strict_identity: true` 首版仅覆盖 Windows 正式桌面与 IPv4 回环端点（`127.0.0.1`），非 Windows 平台 fail-closed 拒绝。
- 真实 Vue `DesktopBackends` 的 Rust 后端编译/启动档未在 PLAN-083 执行
  （`PLAN053_PROBE_DIR` 门）；共享判定与端口豁免有单测，子进程 env 投递有
  接线与用例，但"真后端首请求看到配置"的端到端证据归 OS 联合验收。
- Notes 真实桌面双窗口（主窗口 + Vue 启动器）编排未在本计划跑；去重规则以
  `back_port == daemon.port` 判定并用单测钉死。
- §13 受管 VM 后端只绑 loopback；未选独立模式的进程内 VM 会话与 Rust 后端
  的监听地址不在本节改变范围。

## 12. 证据

PLAN-083 §9 的 T-01～T-04 回执：`osconfig_daemon` 39、`daemon_instance` 7、
`featurepack_daemon_hosting` 4（真多进程 spawn=1）、`featurepack_daemon_launch`
1（真实 launch 注入/复用）、compiler `app_registry` 34、tools
`desktop_backends` 3。夹具 `fp_daemon_fixture` 为测试专用 bin（无
`FP_FIXTURE_PORT` 即 exit 2）。

## 13. 显式独立 VM 后端（PLAN-133 SD-01）

本节是 §5 in-proc 缺口的产品侧出口：VM 后端经 pac **显式**选用独立进程后，
拿到与 Rust 后端同等的子进程配置投递。未选用的 `api: "vm"` 逐字保持 §5 的
进程内会话行为。

### 13.1 声明

| pac 键 | 取值 | 规则 |
|---|---|---|
| `api` | `"vm"`（或缺省） | 独立模式只对 VM 后端生效；`api: "rust"` + `back_process` 具名拒绝 |
| `back_process` | `"managed"` | 唯一合法值；其他值具名拒绝；缺省 = 进程内会话 |
| `back_port` | 非零 | 独立模式必填；缺省/为 0 具名拒绝 |
| `daemon` | manifest 条目 id | 依赖 daemon；缺省回退 app.id 查表（DEBT-007 语义） |

`DesktopBackend::read` 解析并随生成的 `desktop-backends.json` 传递；旧
bundle JSON 无 `process` 字段按未声明处理。

### 13.2 启动顺序（唯一路径）

1. **端口核验**：受管后端与 Rust 后端同一张唯一性/占用表——重复指派或已
   被占用在任何子进程启动之前具名拒绝，占用者不受影响。
2. **daemon 与配置**：`resolve_declared_backend`（与 Rust 分支同一入口）。独立
   模式下只有 `Ready(env)` 可继续：`Invalid`（声明非法）、`Offline`（未就绪、
   接口不符、受管配置不可读/无主体条目）、`NotDeclared`（未登记）一律具名
   拒绝——**不沿用** Rust 分支的「Offline 不阻断」降级，也不落入进程内后端。
3. **子进程**：本工具二进制自身（`current_exe`）的 `--internal-vm-http-server
   <api.at>` 臂，cwd = App 根，并把 `<工程>/src/front` 注入 `AUTO_SOURCE_DIRS`
   （与 `serve_vm` 同款：split 形态 `api.at` 的 `use types` 从前端目录解析）。
   env：`AUTO_HTTP_PORT=<back_port>`，剔除 `AUTO_HTTP_BASE`，再按 §5 同序投递
   宿主配置（先剔除继承同名键再写值）。
4. **就绪**：子进程按 AutoMan `auto service --server vm` 的同一服务入口启动
   （`development` 档，监听 `127.0.0.1:<back_port>`），bind 完成即翻 Ready。宿主
   只认 `GET /__auto/health/ready` 的 2xx，且回执的服务身份必须就是本子进程
   （`bound` = `127.0.0.1:<back_port>`、`instance_id` 以 `svc-<子进程 pid>-`
   开头；定长或 chunked 体均可）。404（Rust 生成后端探针的宽判）、204、他人
   监听、坏 JSON 一律按未就绪继续等；不以 TCP connect 冒充就绪；预算 60s。
5. **路由**：就绪后才写 `desktop-proxies.json`——`{id, target:
   "http://127.0.0.1:<back_port>", strip: true}`，只含 URL 与路由标识；
   `/apps/<id>/api/...` 剥离前缀后直达该 App 自己的后端。

### 13.3 失败与生命周期

| 情形 | 结果 |
|---|---|
| 子进程在就绪前退出（`api.at` 不可执行等） | 具名 `受管 VM 后端在就绪前退出（status …）`，回收该子进程，无路由 |
| 就绪超预算 / 取消 | 具名失败，回收该子进程，无路由 |
| daemon 未就绪、错版、配置缺失、声明非法 | 具名拒绝，不起子进程；daemon 与占用者存活 |
| 多 App 中任一失败 | 整次启动具名失败；已起的自有子进程随启动器回收 |
| 桌面关闭 | 只回收自己起的受管子进程；daemon 不归桌面所有，继续存活 |

凭据值只出现在目标子进程 env：路由文件、诊断与日志不含凭据（诊断只回显
主体/路径/字段）。

### 13.4 证据

`crates/auto-ui-tools/tests/plan133_managed_vm_backend.rs`（真实
`auto-ui-tool` 子进程 + 受控 loopback daemon）：V-01 单后端 PID/端口/健康身份/
真实 POST；V-02 双 App 隔离与同名继承负控；V-03 端口占用、配置失败族、回收；
V-04 未声明模式保持进程内会话。单测见 `desktop_backends::tests`。
