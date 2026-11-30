# PLAN-090 执行证据

实现提交 `38191fe1e27068f27e2ee1dd70a6a0131c949af6`，分支
`codex/ui-090-media-player`。基线和依赖见 [T-01 决策](decisions.md)。
最终 Windows debug 工具 SHA-256
`2B2BB188BE211073E997861FB5CBC28DC6C544EE1BC516E474FB3C75FECB4EC1`。
原始输入、过程日志、截图和结果均在 `D:/autostack/plan-artifacts/plan-090/`。

## 已验证行为

- 独立 `TransportControls` 通过 Native 和 Vue 的正式包导入接入。普通操作产生
  `play/pause/volume/mute/rate/seek` 请求，附同一资源身份和 `baseRevision`。
  两次输入 12.25 秒产生相邻序号，`12.25abc` 给出 `invalid_control`。
- 可选定位序号的实际引擎探针在 Windows VM 和 Chrome 均观察到同值二次定位。
  正式样例中使用普通输入定位到 20、10 秒，继续播放超过 10.3 秒，再定位 10 秒。
  Windows 最终运行的三个播放用例均通过，整体时间门未通过。
- Windows 双实例探针发现主副两个真实时钟 1.583 / 24.008 秒和 0 / 4 秒。
  关闭副视图后主视图继续播放，已移除的 MCP 按钮返回 `VNode not found`。
  同 App 显式共享对照中，关闭副视图后保留一次 mpv 分配并继续推进时钟。
  Chrome 显式共享探针中，关闭副视图前后仍为同一个正在播放的媒体元素。
- 020/030 已通过正式包生成，Windows VM 经真实 Rust 媒体服务扫描、选择、播放和暂停。
  回灌分别观察到约 0.495 / 20 秒与 0.5 / 24.008 秒。早期 Chrome 正例同样由两个
  真实服务读取并解码；最终补跑遇到加载停滞和测试清理超时。以上 Vue 正例按
  原运行工具指纹留存，最新的双例完整行为门仍需重放。

## 实测时间

| 范围 | 实测结果 | 准备 | 执行/清理 |
|---|---|---|---|
| `video_contract` | 4/4 | 五个测试目标共用 debug 编译 4m11s | 0.72 秒 |
| `mpv_contract` | 15/15，实配 libmpv 与合成 WebM | 同上 | 13.31 秒 |
| `mpv_engine` | 11/11，实际软件渲染 | 同上 | 1.85 秒 |
| `mpv_channel` | 9/10。首轮输入的前 12 秒静态帧令签名判据失败 | 同上 | 42.77 秒 |
| `mpv_channel` 单项回放 | 换为逐帧变化的 `testsrc2` 后 1080p 60/60、4K 30/30，原断言通过 | 生成 640×360、30fps VP8 | 1.87 秒 |
| `media_player_component` | 1/1，移根后的正式包和样例生成 | 同上 | 1.776 秒，含临时目录清理 |
| `verify_media_player.py --backend native` | 最终 3/3 行为通过，窗口、CLI、进程树正常退出，MCP 端口可以重绑 | 合成夹具单独准备 | 11.774 秒，启动 2.234 秒，关闭 2.543 秒，超过 10 秒 |
| `verify_media_player.py --backend vue` | 早期 3/3 行为通过，整次超过 10 秒 | 独立生成和依赖安装 | 早期 41.205 秒。最终浏览器就绪超时，0 项，64.180 秒 |

新增用例使用 debug 工具。最终 Windows 单项分别为 PCM WAV 真实推进与暂停
1.85 秒、VP8 WebM 同值二次定位 3.82 秒、损坏源错误及清空 1.30 秒。
早期 Vue 三项分别为 0.691、0.806、0.156 秒。Native 最终回执
`t05-final-native/result.json` SHA-256
`59A3F40D873EA694B8D105F65C8C2650CEC332B2C3A1B52B0C0CACABC374DA9E`。
Vue 最终回执 t05-final-vue/result.json SHA-256 3EAEEB97D12ED63431555D6F1BAB3BF526ACB2610A733D51F20E2921C2782444。原 MPV 通道失败和成功回放均保留，回放日志 SHA-256
`191FEB1D30F2866B191106704BDD2F9EAC90E0E15EB3B4FDEBB68E3023962D9D`。

## 剩余验收

- Linux 探针使用 Ubuntu 22.04 隔离解包的 libmpv 0.34.1。实际读回 API 1.109、
  软件渲染上下文成功以及 `loadfile` 返回 `playlist_entry_id`。
  工具依赖下载恢复后，`ace-av-core` 在固定 `auto-lang` 修订下仍有 26 个
  Linux 编译错误，首个为 `platform_io.rs:4216` 的 `E0407 map_open_flags`。
  Linux 还没有运行正式样例。依赖构建日志
  `linux-tool-build-direct.log` SHA-256
  `E0F7578D64D3504FED2EBB2731FB2B95E05670D5B038235437682B7A104DC898`。
- 两个产品探针需关闭全程 10 秒限制。双主题、焦点、窄窗、Q-01 字形、缺后端及
  正常退出重开仍需完整证据。绑到最终二进制的旧源帧／事件重放和消费应用复验
  仍归 T-05。独立复审与合入按 T-07/T-08 排在 work 验收之后。

## 拟纳入的规范

SD-01 记录受控请求序号、秒和音量单位、倍速候选、失效校验、时钟与定位目标分离、
实际回灌和错误反馈。SD-02 记录资源换代、按 App 归属的共享引用和默认独立挂载。
Vue 的显式共享会在同 App 的活视口之间转移一个媒体元素。消费方使用
`showControls: false` 时可以单独保留引擎挂载。最终规范须以补齐的产品门证据为准。

## r3 首批验收

2026-11-30。Windows 原生 VM 与 Vue Chrome 158.0.8127.37 通过产品验收。Linux 原生按 r3 延后，标记 not_run。实现继续沿用原来的播放运行时，工具已用原工作树和固定三项关联依赖构建。验收使用 auto-ui-tool SHA-256 150643f9fe77ee40861119a9b736efdf1e4f0c34bf1c002099153b928b9d1a2e 和 libmpv SHA-256 673e6397920ab64a9c5b3a618f7f16d38854efe72b58665f1f84e4e873b763a4。

| 执行入口 | 执行结果 | 墙钟 |
|---|---|---:|
| media_player_component，重定位的包通过项目生成 | 1 通过，生成与清理 1.763 秒 | 2.134 秒 |
| video_contract | 4 通过，0 跳过 | 0.747 秒 |
| mpv_contract，含 seek 代际、暂停保持、EOS、真实音量与倍速 | 15 通过，0 跳过 | 3.556 秒 |
| mpv_engine，实库和实际像素写缓冲 | 11 通过，0 跳过 | 1.337 秒 |
| mpv_channel，运动夹具，1080p 60 帧与 4K 30 帧 | 10 通过，0 跳过 | 2.407 秒 |
| verify_media_player.py --backend native | 5 通过，含启动、窗口采集、进程释放、同端口重开 | 9.724 秒 |
| verify_media_player.py --backend vue | 5 通过，含浏览器启动、新页面重开和再次解码 | 3.721 秒 |
| verify_media_player.py --backend native --expect-unavailable | 1 通过，显式缺库启动与清理 | 2.617 秒 |

四项 Rust 运行时测试顺序总计 8.058 秒。cargo test --no-run 的 dev/test 准备 71 秒。Native 测试启动 1.499 秒、初次关闭及写入动作记录 0.544 秒。Vue 测试启动至页面空态 1.024 秒。发现和其他独立清理阶段未单列。产品入口既往的 12.320 秒、10.145 秒和 10.273 秒内部超时收据留于 scratch。Vue 前端已改在独立准备阶段生成未压缩 development 产物；Windows 采集使用所属窗口的 Win32 合成客户区并按 DPI 处理。未改变窗口/退出判据。

| 新产品用例 | 真实判据 | Windows / Vue 秒 |
|---|---|---:|
| pcm-wav-play-pause | HTTP 暂停返回数据时显示载入与未知时长；PCM 时长 4 秒，实际时钟推进，再确认暂停、60% 音量和 1.5× | 1.972429 / 0.486245 |
| vp8-webm-seek-replay | 20 秒蓝帧，实际起播至 20 秒以上；两次 10 秒定位间时钟推进，红帧和第二次普通 Enter/提交读回 | 2.231531 / 0.781051 |
| independent-instance-and-removed-control | 第二实例实际读取 4 秒 WAV，关闭后主 WebM 连续播放；旧原生 MCP ID 被拒绝或旧 DOM 节点脱离 | 0.451529 / 0.233556 |
| invalid-source-and-clear | 损坏片源和真实 HTTP 410 分别进入失败态，定位禁用，清空回到空态 | 0.808592 / 0.192925 |
| native-window-exit-and-reopen / vue-page-exit-and-reopen | 原生重用同 MCP 端口，两个前台会话退出码 0，归属进程关闭；Vue 关闭旧页面，在新浏览器上下文再次读回时长 | 1.736843 / 0.301731 |
| native-missing-libmpv | 指向不存在的库，普通选源读回后端不可用、未知时长，播放与定位禁用 | 2.095478 / 不适用 |

T-04 当前 Vue 两例真实扫描/回灌证据及既往 Windows 迁移结果写入计划 §9。T-03 补充共享会话复测使用同一核心工具。Windows 两个挂载均报告 0.917 秒；关闭一个后剩余挂载到 1.167 秒，日志只出现一次引擎创建。Chrome 两次查询均只有一个有效 DOM video，关闭第二视口后仍是原对象，保持播放，时间 0.408 → 0.812 秒。

Q-01 本计划受影响项按实窗评估。Windows 420×560 外窗在 200% DPI 下捕获 814×1049 客户区，浏览器视口 420×560。核对播放/暂停文案、10 / 24.008 秒、定位秒数、状态字形、红蓝画面、焦点轮廓、失败和禁用显示。窄 Windows 窗可经真实滚动到音量与倍速，滚动后改变倍速；深色静止态和深色控件截图均完整。此结果关闭本计划的文字验收，公共渲染器 DEBT-006 仍按原范围管理。

Vue 另以 420×560、设备比例 2 的实页核对主播放按钮的 :hover、定位输入的 :focus 和三个优先控件的视口坐标，完成明暗截图，耗时 1.454 秒。原生窗补充截图与滚动探针耗时 3.405 秒。原生当前按钮样式未声明独立 hover 视觉，悬停前后截图像素一致，焦点外框可见。旧 mpv_engine 单例 real_render_context_lifecycle_when_libmpv_is_present 在无库环境输出 SKIP（0.208 秒）；这个对照不计为真实解码，缺库产品行为由独立 native gate 断言。
