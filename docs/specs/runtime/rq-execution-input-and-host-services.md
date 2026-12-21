# RenderQueue 执行/输入/宿主服务一致性（PLAN-063）

本页是 AutoUI RQ **公开入口、输入/服务/调度面** 的 canonical 规范：VM 与 Rust
两种执行形态的公开 RQ 入口语义、两 Host（standalone rqhost / desktop 会话
broker）的输入与服务桥、帧调度合同。来源：PLAN-063（r4）的实施与实测。
与 [保真合同](rq-fidelity-contract.md)（v2/v3 wire、字体、资源、P-01/02）及
[资源重放](rq-render-packets-and-resources.md) 的分工：那两页管载荷/资源，
本页管执行形态、输入/服务与调度。**未在本页写明的行为不视为已实现。**

## 1. 公开入口与底座选择（T-02 交付）

同一 App 无论 VM 解释执行还是 a2r 编译 exe，公开 RQ 入口走同一 remote 语义；
`rq`/`desktop` 底座声明恒显式，**无静默 Pixels/direct 降级**。

| 轨 | 入口 | 底座信号 | 语义 |
|---|---|---|---|
| VM | `auto run -r vm -q [--render=remote]` | `AUTO_RQHOST_PIPE` + `AUTO_VM_RENDER=remote` | headless v2 客户端采纳 standalone rqhost；无自窗 |
| VM | `auto run -r vm --render=desktop --desktop-endpoint <pipe>`（`-q` 可省） | `AUTO_VM_RENDER=desktop` + `AUTO_DESKTOP_ENDPOINT` | 采纳桌面合成器端点（不孵化）；端点缺席 = 具名报错 |
| VM | `auto run --autodesk-incubate --app386=<注册表id> [--autodesk-broker=<pipe>]` | broker 管道（缺省 `autodesk-broker`，`AUTOOS_BROKER_PIPE` 可改） | 孵化臂：broker 收纳（专用管道分配）→ attach 预算内 Active + 虚拟窗落地（PLAN-074 SD-01） |
| VM | `--render=queue`（或 `-q` 无底座声明） | `AUTO_VM_RENDER` 缺席/`queue` | 显式 legacy queue（DrawList v1） |
| Rust | a2r exe `--render-mode rq\|desktop\|independent` / `-q` / `--desktop-endpoint` | CLI > `AUTO_VM_RENDER` env > pac `desktop_render` > independent | rq/desktop → remote:true headless 臂 |
| 两轨 | 无底座声明 | — | direct（iced 自窗）缺省不变 |

- 值域单源：`render_cli::RenderBase`（`rq|remote|rqhost`、`desktop`、
  `independent`）；VM 侧 `rqhost::resolve_vm_rq_base` 消费同一值域。
- 宿主 attach 预算经 `AUTO_BROKER_ATTACH_BUDGET_MS` 可配置（缺席/非法/0 =
  5000 原值，零行为变化；PLAN-075）——重编译产品 attach 的运维井盖，
  观测行 `[ui-desktop] broker attach budget <n>ms` 仅非默认值打。
- 负控（AC-01）：rq 连不上 = adopt 具名失败；desktop 端点缺席/错名 = 具名
  报错含端点名与"先启动虚拟桌面"提示；未知 `AUTO_VM_RENDER` 值 = 观测行 +
  legacy queue（不冒 remote）；`remote` 缺 `-q` 在 Man 侧激活同一 gate
  （不再静默直渲染）。
- **外部 CLI 孵化臂合同（PLAN-074 SD-01——"收纳后 attach Active"从隐式转显式）**：
  - 动词语义：`incubate` = **宿主经注册表装载**（`--app386` id 与桌面注册表
    id 同源；客户端侧 .at 装载经 `AUTO_386_APP_ROOT`，双侧 id 不一致 = 具名
    拒绝）；`adopt` = 外部自持组件零装载（D1，注册表不查）。
  - 线级判据（Active 收敛）：Hello → Welcome/BufferAlloc → Ready →
    **attach 预算（5000ms）内 Active + 虚拟窗（wid）落地**；宿主亡策略随
    端点档（Desktop/Rqhost = exit-on-EOF；Direct/Broker = 30s 重连）。
  - 失败路径全部具名（不吞错，PLAN-074 T-02）：解析拒绝三因分别留痕
    `[autodesk-broker] incubate attach 拒绝：app `<id>` …`（宿主注册表缺席 /
    未命中 / 注册表源编译失败）+ 既有 `[autodesk-broker] incubation …
    failed to reach Active (budget)` 预算终局行；连接面缺席/错名 =
    `broker 孵化失败: …` 具名。静默弃臂不视为已实现。
  - 负控/红线锚：错名孵化零落地 + 具名（`p074_wrong_name_incubation_named_failure`）；
    注册表同名 → 预算内 Active + wid（`p074_broker_incubate_vm_client_attach_active`，
    修复前红证据 UI `c2254800`）。
- 来源观测：`[render] render-mode: <base> (AUTO_VM_RENDER env)`（VM）与
  CLI/env/pac 观测行（Rust exe）——运行选择来源可审计。

### 1.1 产品覆盖能力准入（PLAN-077，2026-11-10）

覆盖判定（[产品覆盖规范](windows-rq-product-coverage.md)）对 todo/video
产品的公开入口行为：

- `style:list-none` **精确放行**（覆盖表差额修复）：native `View::List`
  无 marker 渲染 = list-none 语义成立；`native_queue_set`/`target_set` 的
  `style_prefixes` 增 `"list-none"`（非 `"list-"` 通配——list-disc 等 marker
  渲染未接仍拒绝）。Todo 产品（`auto-todo@0510e05`）Auto/queue 形态过门，
  RqProjector 真渲。
- Video 产品（`auto-video@0922b44`）在 **queue 形态保持覆盖门拒绝**（`tag:video`、
  `style:stroke-1`、`style:native-unstyled`——queue 投影器无 Video 臂，禁静默
  错绘）；**正确公开形态 = remote**（rq/desktop 臂，HeadlessFrameSource +
  mpv widget 真渲，覆盖门不适用）。未知类拒绝契约不变，不放宽覆盖表。
- 负控锚（p077_* 永久反例）：list-none 放行 / list-* 族拒绝 / video queue
  拒绝 / remote 无门 / Todo queue 渲染可用 / Video remote 装配渲染。

## 2. 输入/服务桥（T-03 交付）

线词汇 = InputMsg 1..11（指针/键/字符/滚轮/IME/Action）+ ControlMsg（窗服务）。
两 Host 生产面（对齐 direct iced 事件面）：

| 输入族 | standalone rqhost | desktop 会话 broker |
|---|---|---|
| PointerMoved（hover） | daemon CursorMoved 臂 | `broker_pointer_move`（`__mouse_moved` 臂 WM 未消费时，投影换算同 press） |
| PointerPressed/Released | 真修饰位（daemon `last_modifiers`） | 真修饰位（`desktop.current_modifiers` 事实源） |
| KeyPressed/CharTyped/IME 三态 | LiveInput 沿（既有） | LiveInput 沿（既有） |
| KeyReleased | `LiveInput::KeyReleased`（PLAN-063 首个生产者；Named→VK 同表） | `broker_key_released`（焦点窗） |
| 焦点 | `RqMessage::WindowFocus` → `ControlMsg::Focus` | `wm_focus`/`wm_focus_soft` 焦点变化沿旧窗 blur/新窗 focus |
| 剪贴板（widget 面） | `headless::OsClipboard`（arboard 桥；Primary 同 direct winit 律 None/忽略） | 同左（outproc 客户端同臂） |

- 客户端消费：headless v2 臂把线输入转 iced 事件（KeyReleased/焦点/修饰
  合成既有）；v1 queue 投影器忽略未知控制/释放（`_` 臂）——旧端安全。
- handler 面剪贴板/对话框等 VM native 沿既有 provider（060/418 交付）。
- 具名边界（不视为已实现）：`ControlMsg::TitleChanged` 端点仍丢弃
  （endpoint.rs 丢弃臂；无生产者，direct 同无运行时改题）；OS scale/DPI
  不下发客户端（daemon 侧 IME 坐标换算已用；客户端恒逻辑像素，Host 合成
  期缩放）；a11y 无协议面；文件对话框客户端进程 unparented。

## 3. 帧调度（T-04 交付；P-03）

- **输入→帧同拍**：rqhost daemon 六事件臂（Live/CursorMoved/Pointer 按松/
  WindowFocus/WindowResized）后联 `pump_window`——输入/焦点/resize 触发的
  帧在同一 update 拍合成，不经档位等待。
- **自适配兜底档**：`Every(duration)` 以时长哈希为订阅 id——有在册客户端
  = 活跃档 15ms（客户端自驱帧：timer/动画/异步产帧的排水节拍，与既有
  预算同律的具名 fallback）；零客户端 = 待命档 250ms（采纳巡逻，空闲近
  零开销）。固定 15ms 不再是唯一帧驱动。
- 客户端泵：`recv_wait(25)` 阻塞等待——wire 消息（输入/ACK/背压）到达即
  派发；组件 timer 粒度上限 25ms（具名边界：组件 timer deadline API 需
  跨 VM/Rust 全 producer 扩 trait，本轮未扩）。
- 呈现反馈：present 物理上屏无测量源——评测终点为合成/present 代理
  （062 r5 同律）；M-01 分段测量点以 T-01 冻结口径（t0..t7，代理具名）。
- P-04（per-App 公平/计量）：**部分交付**——per-client 单拍泵预算切片
  （`PUMP_MSG_BUDGET_PER_TICK=64`，§3.1）；per-App 计量/驻留上限/故障
  隔离机制未实现——后继轮次交付，最终规模组合归 OS063。

## 3.1 运行记录（2026-11-08，rqhost in-proc 真实采纳测量；环境 = 共享开发机安静窗 CPU~15%）

| 指标 | 记录 | 口径 |
|---|---|---|
| M-01 输入→帧到宿主 | p50=0.055ms / p95=3.18ms / max=4.42ms（n=40） | 代理终点=帧到宿主（含客户端 update/编码/线往返/泵收帧）；硬门 p95≤100ms（T-01 冻结）通过；物理上屏归 OS063 |
| M-02 帧节奏 | 重客户端 inter-frame p50=263.7ms（client timer 250ms 档） | 记录；真实刷新 deadline 组合归 OS063 |
| M-04 守恒 | 每点击 ≥1 帧状态推进、≤2 帧（无输入丢失/无洪泛） | 有界守恒（hover/release 语义可 +1 帧） |
| M-05 内存 | 测试进程 working set 36.5MB（守护+客户端 in-proc 合并） | per-App 隔离口径归 OS063 真进程 |
| M-06 启动 | 冷（首客户端 spawn→首帧）60.0ms / 热（第二客户端）36.9ms | 同守护热态；组合/规模化归 OS063 |
| M-07 公平 | 重载（timer 连续帧流）下轻 App 点击 p50=2.97ms / p95=3.11ms | 硬门 p95≤100ms 通过；mild 负载档，泛洪/1-4-8 规模归 OS063 |
| P-04 机制 | `PUMP_MSG_BUDGET_PER_TICK=64` 单客户端单拍泵预算 | 切片公平：重客户端泵不独占守护拍；FIFO 保序不丢 |
| V-03 timer | 零输入 timer 帧 ≥2/1.6s，ticks 逐帧恰 +1（订阅恰一次） | 不依赖输入/守护拍驱动 |
| V-12 重建 | 测试二进制 `27654085…`@`304e1fd3`、Man exe `5178a7b4…`@`347c29f`、auto-ui-tool `7aafb31a…` | t01-freeze §9；哈希不符 = 失败 |

具名未测（本页边界，不视为通过）：M-03 CPU/GPU 时间（GPU 计时平台能力缺席——062 同律具名）、高刷新率适用面（无实测高刷环境）、M-01 物理上屏终点、1/4/8 App 规模组合（全部归 OS063）。

## 4. 旧红适用与关闭（V-11，2026-11-08 全闭）

四个顺序滤程旧红全部定位到系统性根因并修复（非环境豁免）：

| 红 | 根因 | 修复 |
|---|---|---|
| autocenter_translates_hits_with_ops | env 门测试置 `AUTO_NO_AUTOCENTER` 不还原——顺序滤程同进程串染全部后续 `RqProjector::new` | 测试 panic 安全还原（回归保留） |
| stage3_multi_app_stress_n3/n5 | ①压测子臂 `proj_autocenter_off` 合同下，固定点击 (60,40) 未加宿主标题栏偏移（`broker_command_pointer_local` 减 36 → (60,4) 落在按钮上方）；②PLAN-678 居中孪生与 off 子臂错位 | 点击 = off 律孪生按钮中心 + 窗原点 + TITLEBAR_H |
| t3_examples_queue_end_to_end | 同一标题栏偏移缺失（twin 内容坐标 → desktop 点击未加 36）；005 submit 同 | 全部 twin 点击补 TITLEBAR_H；孪生视口改 `vwin_content_size(rect)`（place 后构建） |
| t2_remote_ws_session_end_to_end | **产品缺陷**：`ClientPump::dispatch` 无 `FrameMsg::Resize` 臂——宿主 `sync_broker_client_viewport` 的视口同步被静默丢弃，子面恒 Hello 尺寸（480×900）渲染，与宿主孪生（rect 482×712）错位 | 泵补 Resize 臂（转发端点 + 立即产帧）；孪生视口改内容尺寸同律 |

副产品：视口同步臂修复同时闭合 rqhost/桌面客户端**采纳期与窗 resize 后子面
不重排**的产品缺陷（此前 remote 子面永不跟随宿主窗 resize）。

## 5. 重建身份与计时条件（V-10/V-12）

- 重建集：auto-ui workspace（auto-ui-runtime/auto-ui-tools/auto-macros）+
  Man `auto` exe（ui-extra）+ `auto-ui-tool` + a2r 生成 exe。运行证据绑
  各仓 HEAD + cargo profile + 进程 PID；旧 exe 冒充 = 失败。
- 计时：性能测量仅隔离窗口（AUTO_RQ_TIMING_WINDOW=isolated + 环境负载
  记录）；共享窗 timing_gate=skipped；UI061 冻结预算（W-A/B/C、replay
  p50 门、上传硬零）继续有效，端到端 M 指标不以上游局部门抵扣。

## 6. 分工边界

- UI073：连续媒体/RemoteFrame、精确绘制收口（13 非 exact 族/glyph 残差/
  SVG produce）、资源乱序注入负控；本页供真实接口（generation/release/
  HostCaps/Metric 通道）。
- UI077：todo/video 覆盖能力准入闭合（list-none 放行 + video queue 拒绝
  保持 + 公开形态），交付见[产品覆盖规范](windows-rq-product-coverage.md)。
- OS066：全 Demo/产品最终矩阵（含真实 Todo 业务/持久化、真实 mpv 播放、
  全链重建消费）——Todo 走 queue/Auto、Video 走 remote，按产品覆盖规范
  §4 交接命令/形态。

## 7. Linux 独立 RQHost 与 Unix IPC 实测（PLAN-252 / B04）

承接 [PLAN-252](../../plans/archive/252-m3-unix-rqhost.md) 在 `x86_64-unknown-linux-gnu`（Aunix 26.05 + COSMIC / Wayland，交叉宿主构建 `core,ace-candidate,ui-extra` 的 `auto-rqhost` ELF64，SHA-256 `b009be9357d583c1a01f2f398f25d310281f51210b9043b446181e072390d42`）的冻结行为与实机验证；原有 Windows 命名管道、桌面会话 broker 与帧保真范围保持不变。

- **运行目录与权限（`linux_ipc.rs`）**：使用 `$XDG_RUNTIME_DIR/autoos-rq`（`0700`，拒绝缺失/空值/符号链接与 `/tmp` 回退）；端点 `autodesk-rqhost.sock`、`autodesk-rqhost-app-<k>.sock`、锁 `autodesk-rqhost-lock.lock` 与共享段 `autodesk-shm-<pid>-*.seg` 均以 `0600` 创建，连接与 `accept` 均校验 `SO_PEERCRED` 同 UID。
- **单实例仲裁与重复宿主（V-01）**：`auto rqhost` 经非阻塞排他 `flock` 声明唯一实例；第二实例启动命中 `AlreadyRunning` 后输出 `[rqhost] 已有实例在服（autodesk-rqhost-lock 被占）——第二实例退出` 并以退出码 `0` 正常结束，原宿主继续正常服务。
- **两类客户端接入与并发隔离（V-03/V-04）**：
  - 受检 AV（`auto-ace run -r av --av-window rq`）与预编译整包 A2R（`autonix-counter --render-mode rq`、`ui-desktop --launch-installed counter --render-mode rq`）均通过 `ClientTarget::Rqhost` 接入同一活跃 `rqhost` 进程（实机 COSMIC 顶层窗口 `{4278190080, 4278190081}`）。
  - 双客户并发窗口各自推进计数（前窗 B02 点击推进至 `Counter: 2`，关窗后 B02 子进程退出而 B03 窗口存活并继续响应点击 `Counter: 1` 与 `ArrowUp` `Counter: 2`）。
- **退出、EOF 与 Unix 资源回收设计（V-05）**：
  - 末窗关闭时 `rqhost` 输出 `[rqhost] 末窗关闭——daemon 退出` 并停止服务；客户端读端触发 EOF（`[rqhost-client] host lost -> exit（exit-on-EOF 策略档）`）干净退出。
  - **段/锁/套接字回收模型**：正常关闭时 `.seg` 通过 `shm::Mapping::drop` 立即 `unlink`；意外终止或 `SIGTERM` 遗留的死 PID `.seg` 由下一次 `rqhost` 启动时经 `linux_ipc::sweep_stale_segments` 自动清扫（已实机验证 `4058` 残段自动清理）。0 字节 `.sock` 由下一轮 `transport::bind_at` 探测 `ECONNREFUSED` 后回收重建；`autodesk-rqhost-lock.lock` 按 Unix `flock` 语义保留在目录中以避免删除锁文件导致的 inode 竞态。
- **既有 Windows 回归与专项测试**：`desktop_protocol::rqhost`（10/10）、`desktop_protocol::client_entry`（2/2）、`desktop_protocol::shm`（4/4）、`linux_rq_clients`（3/3）。未覆盖项：物理上屏 P95/M-03 GPU 计时、高刷新率与中文 IME/剪贴板（由后续 B06/C02 验收）。

## 8. Spark ARM64 RQ 重绘泵、TTC 去重与失联实证（PLAN-272 SD-02，2026-12-19）

- **Linux 重绘泵**：`rqhost.rs::pump_one_client` 在检测到 `client.frames > frames_before` 时于 `#[cfg(target_os = "linux")]` 推送 `Action::Window(RedrawAll)`，确保独立宿主窗口及时刷新合成帧。
- **多面 `.ttc` 路径级哈希去重**：`glyph_fonts.rs::font_id_for_hash` 增加 `path_to_hash()` 缓存并先扫 `Source::Binary` 再按路径去重扫描 `File`/`SharedFile`，消除首帧 CJK `GlyphRun` 对多面大 `.ttc` 文件的重复 `blake3` 读取；Spark 实测首帧到 `revision` 延迟由 `~10.3s` 降至 **`2.719s`**（`fps` 达 `35.1`），不再停留 `[rqhost] 窗口未登记`。
- **会话隔离与回收实证**：Spark X11（`DISPLAY=:1`）上独立 `auto-ui-tool rqhost --pipe <name>` 接管 `002-counter` 真窗，完成 `ArrowUp` → `1`、点击 `+` → `2`、双实例隔离、杀宿主后客户端 `0.114s` 内 `HostLost` / `rc=0` 退出，以及 Gen 2 重开与 `WM_DELETE_WINDOW` 末窗关闭后双进程均 `rc=0` 退出。
- **并发约束**：`linux_rq_clients` 集成测试进程级改写 `XDG_RUNTIME_DIR`，须以 `--test-threads=1` 串行运行（4/4 PASS）。

## 9. Spark X11 双客户端与代次验证（UI-277）

[Counter 实测](../../guides/spark-counter-matrix.md)中，两客户在同一代 RQHost 获得独立窗口与连接。按宿主 PID、独占端点、本代 adopt 次序及客户 PID 定位。跨代可能复用 `-app-1` 和 XID。

- 先关一窗，客户报告 Closed，另一窗仍可继续计数。末窗关闭时核宿主末窗日志和返回 0，客户端因 EOF 报 HostLost 也符合 §7。
- 本案宿主被 SIGTERM 终止时，核宿主信号退出、无末窗日志、两客户均 HostLost、无本地回退、旧监听消失及新一代绑定。旧共享段在重启时清除。新客户首帧 0，点击加号后变为 1。单凭客户返回 0 或单独的 HostLost 不能区分以上路径。

## 10. Wayland 剪贴板代理、IME 焦点隔离与文件拖放（PLAN-261 / B06，2026-12-21）

- **零新依赖 Wayland 剪贴板宿主代理（`ui/clipboard.rs` + `ControlMsg` `19..=20`）**：保持 `arboard = "3"` 与 `Cargo.lock` 不变；在纯 Wayland/无头客户端下通过 `enable_host_clipboard_proxy()` / `sync_host_clipboard()` / `take_pending_host_clipboard_writes()` 配合只增不改义 `ControlMsg::{ClipboardWrite(19), ClipboardSync(20)}` 由 `iced::clipboard::{read, write}` 代理系统剪贴板；同时保留 Linux X11 `OWNER` 选区保活语义。
- **文件拖放扩展（`InputMsg` `12..=14`）**：`InputMsg` 追加 `FileHovered(12)`、`FileDropped(13)`、`FilesHoveredLeft(14)`；`Component` 提供默认返回 `false` 的 `on_file_hovered`/`on_file_dropped`/`on_files_hovered_left`，`devtools::TickWrap`（`independent`）与 `rqhost` + `HeadlessFrameSource`（`rq`）按发生窗口 `window_id` 精确路由。
- **快捷键与焦点/IME 隔离**：`rqhost::live_inputs_from_keyboard` 在 `Ctrl/Alt/Logo + <alnum>` 时产出 `LiveInput::KeyPressed/KeyReleased`（无重复 `CharTyped`）；`WindowFocus { focused: false }` 先发 `InputMsg::ImeCancelled` 再发 `ControlMsg::Focus { focused: false }`，且 Linux `rq_view` 仅在 `client.focused` 为真时向 `RqIme` 传递 `Some(ime_req)`；`HeadlessFrameSource` 失焦先喂 `InputMethod::Closed` 再喂 `Unfocused` 并推进 `rev`。
