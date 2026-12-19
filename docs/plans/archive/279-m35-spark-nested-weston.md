---
plan_id: PLAN-279
status: archived
feature_name: M3.5 L1 · Spark X11 嵌套 Weston 部署与原生 Wayland 验证
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 9
total_steps: 9
---

# [PLAN-279] M3.5 L1 · Spark X11 嵌套 Weston 部署与原生 Wayland 验证

## 0. 变更摘要

**Spark 独立实施，优先级 P0。** 用户已批准纳入 M3.5，原方案及其验收顺序如下，实际交付以 §9 为准。T-01 可先调查，T-02 起按实施授权部署。让桌面开发者在同一场 X11 登录中按需开关 Weston、跑真实 Auto 应用、确认客户端确实走 Wayland、关闭后继续原有 X11 工作。只在 Spark 实施，不连接 Windows、Aunix 或等待 OS-103。

## 1. 目标

1. 交一个可重用、每轮隔离、失败可收尾的本地入口与操作说明，包含环境检查、启动、就绪、运行、停止和重开。
2. 在真实桌面证明 ARM64 AV 独立窗的业务、输入、协议与恢复。再用独立 RQHost 验证真正建窗进程。每条路径单独列实测范围，不能用无头截图签收。
3. 不替换用户会话、显示管理器、默认渲染器或系统合成器。不改 Aunix 纯 Wayland 发行特性。UI-277 的 X11 十二轮与双实例仍归原案。A2R 可独立追加观察，不能抵扣 AV。

## 2. 架构方案

X11 宿主只给 Weston 使用原登录的 DISPLAY 与认证。Weston 在本用户专属运行目录监听唯一 Wayland socket。客户端进程树取消 DISPLAY、WAYLAND_SOCKET 和会触发 X11 的覆盖项，显式选择新 WAYLAND_DISPLAY。记录真正创建 surface 的 PID，独立窗查窗口持有者，RQ 模式追到 RQHost。宿主本来就有 Xwayland 不能证明客户端协议。

## 3. 技术栈

Ubuntu ARM64、Weston X11 后端、wayland-info、Python 3 标准库、Rust/Cargo、iced、AutoMan 和 auto-ui-tool。入口按 Bash 书写，Spark 默认 shell 若为 fish，先进入 `bash`。检查本机 Weston 帮助和模块，再参考[官方运行说明](https://wayland.pages.freedesktop.org/weston/toc/running-weston.html)。不同版本的参数名和渲染器选择可能不同。

## 4. 需求分析与背景调查

- 依据 [Design 83 §5](../../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#local-linux)、[联合路线 L1](../../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#l1) 和 [UI 开发分工](../../design/autoui/m3-linux-runtime-and-delivery.md#local-wayland)。[受检入口](../../specs/runtime/linux-av-session.md)与 [Counter 操作表](../../guides/counter-iteration.md) 是复用基线。
- 2026-12-19 远程只读看到 aarch64、xdpyinfo、Xwayland，PATH 未发现 weston、wayland-info。SSH 无法证明有解锁桌面。先核本仓 master 已含本案及 UI-263、271、272、275 的归档和实际代码。老检出先同步计划，不重新取号，不覆盖 UI-277 或其他 Agent 的树。
- 单写入者在 Spark 用 `~/autostack/.wt/ui-279/auto-ui`、`plan-279-dev`。同组真正检出兄弟依赖或使用已核路径，禁止链接。按[指南 §1](../../../../auto-lang/docs/guides/m35-spark-execution.md)登记仓外本案材料根 P、责任人、清理范围，Cargo 输出和记录按轮分开。主检出只回填计划。

## 5. 详细设计

### 5.1 检查与部署

在已授权的本地终端先运行以下只读检查。缺工具逐项记录。先排查已有脚本，能复用则扩展，拟新增路径可以在 §9 写明等价现有入口。

```bash
uname -m
cat /etc/os-release
git status -sb
git rev-parse HEAD
command -v weston wayland-info xdpyinfo
apt-cache policy weston wayland-utils
apt-get -s install --no-install-recommends weston wayland-utils
xdpyinfo | head -n 10
stat -Lc '%U %a %F' "$XDG_RUNTIME_DIR"
```

记录模拟安装前后差额。已有工具满足则跳过安装。有管理员授权且模拟无删除、发行升级、桌面驱动替换后，按相同软件源执行 `sudo apt-get install --no-install-recommends weston wayland-utils`。否则交环境负责人，继续做不依赖桌面的脚本测试。记录安装前是否已有包，禁止自动卸载共享包、持久启动服务、替换系统配置、使用 xhost 放宽访问或向日志写入认证。

### 5.2 一个命令管理一轮

拟增 `scripts/spark_weston.py` 与 `scripts/test_spark_weston.py`。接口至少支持 `check` 和 `run -- <argv...>`。只执行本机调用者显式给出的参数数组，无 shell 拼接、不解释收据。前置失败、超时、子进程退出和清理异常分开返回。拟增 `docs/guides/spark-weston.md`，列出已验证包版本、工具位置、桌面要求、命令和停止办法。

1. 只接受 ARM64、可用 X11 与本人拥有的私有 XDG_RUNTIME_DIR。核权限 0700、目录类型及路径长度。选随机短名，例如 `ui279-<nonce>`，socket 和 lock 已存在就拒绝，禁止删除他人路径。无需复用默认 wayland-0。每轮记录启动时间、版本、输出目录与自己创建的 PID。
2. 运行 `weston --version`、`weston --help`。按实际支持项选择 X11 后端、独立 socket、隔离配置和日志，禁默认启动外部应用、XWayland 与用户自启。可从 `weston -B x11 -S "$sock" --no-config` 起核，旧版按帮助选择 x11-backend.so。仅 Weston 子进程清除继承的 Wayland 连接，保留宿主 X11。明确 EGL 或软件渲染，软件路径只计功能。
3. 有界轮询进程仍活、预期 socket 类型和属主，并在干净子环境运行 `wayland-info` 核 wl_compositor、xdg_wm_base、输入座席与输出。建议就绪上限 15 秒，超时保留首错。文件存在或任意旧 socket 可用都不算就绪。客户端通过独立环境继承新 socket，不改父 shell。
4. 复用 UI-275 的 A、B、restored 和 `AUTO_UI_ENGINE=ace`、`AUTO_UI_BACK_TOPOLOGY=merged`。客户端的独立进程树记录实际 exe、架构、后端、版本、PID、启动关系、首帧与事件。用只针对本轮客户端的协议诊断或等价跟踪确认创建 xdg_surface、提交及输入，结合唯一 socket 与窗口记录。探针连接和应用连接分开。只留脱敏摘要，不收集无关窗口、按键或剪贴板。
5. 正常退出、Ctrl+C、宿主断开、超时均先关测试子树，再正常终止本轮 Weston，有限等待后只处理核过身份的本轮残留。验证原桌面、非本轮会话和用户环境不变，确认 socket/lock 已消失或报出未清项。禁止全局杀进程。重开必须产生新身份。

### 规范增量

仅增加开发工具与操作说明，既有受检运行时和发行包契约不变，无 SD 项。若发现公共入口必须改行为，先保留反例并交运行时负责人复核，不能用脚本隐藏故障。合入时另更新 UI 设计 §8、Counter 操作表和联合路线 L1 的真实结果与限制。

## 6. 测试设计

立项时的计划用例如下。可复现命令及当前参数见[操作指南](../../guides/spark-weston.md)。P、REV、AUTO_BIN、AUTO_UI_TOOL_BIN 和 app 按 Counter 指南从实际提交取得。先逐项运行指南 §1，再用 §3 的独立工作目录、entry、证据及超时环境包裹下列命令。每次更换目录和轮次，不能覆盖失败记录。 脚本的 run 在前台管理 Weston，保留客户端命令的工作目录。若切换到材料目录，脚本路径用 `$ui/scripts/spark_weston.py`。RQ 回合先按 [UI-277](../277-m35-spark-counter-four-modes.md) 的配置核 RQHost 二进制及同一子环境。每回合核实际退出、错误与残留进程。

```bash
python3 -B -m unittest discover -s scripts -p 'test_spark_weston.py' -v
python3 -B scripts/spark_weston.py check
python3 -B scripts/spark_weston.py run -- wayland-info
python3 -B scripts/spark_weston.py run -- "$AUTO_BIN" run -d "$app" -r av --av-window independent
python3 -B scripts/spark_weston.py run -- "$AUTO_BIN" run -d "$app" -r av --av-window rq
```

| 检查 | 输入及独立预期 |
|---|---|
| V-01 | 核工具、会话、版本、后端、实际二进制和锁。移除子进程 DISPLAY、错误目录权限、缺工具逐项应在启动前明确失败 |
| V-02 | 单测替身覆盖 socket 冲突、假就绪、命令带空格、超时、中断、非零退出与外部进程保护。真实 wayland-info 只算就绪 |
| V-03 | 原 X11 跑 A 作对照。嵌套独立窗依次 A、B、恢复 A，初始 0，加号后 1/2/1，↑ 后 2/3/2，照操作表切主题、↓、Reset、关窗再开。B 套 A 判据必须失败 |
| V-04 | RQ 用 A 验点击、键盘、焦点切出切回、缩放或调整大小后重绘、关窗重开，核 RQHost 创建 surface、事件回到业务实例。确认无 X11 客户端回退 |
| V-05 | 替换为不存在的 socket 并取消 DISPLAY、WAYLAND_SOCKET，实际客户端须无法成功开窗。运行中关闭本轮合成器，记录失败与回收，重开正例。再跑 X11 A 验原入口仍正常 |
| V-06 | 比对部署前后包、常驻服务、运行目录、进程与原会话。报告准备、就绪、首窗和关闭耗时，分列设备与软件渲染。IME、剪贴板、拖放和 COSMIC 未实际覆盖的保持未验 |

## 7. 验收标准

- AC-01 · work · V-01、02 已部署可复用入口，真实就绪和错误路径均有可复核结果。
- AC-02 · work · V-03、04 两种 AV 窗口在指定 socket 实跑，独立预期与真实交互一致，排除 X11 回退。
- AC-03 · work · V-05、06 失败可识别、重开成功、资源回收、无持久桌面变化。
- AC-04 · review · 独立核一条业务轨迹与故意错误轨迹，重放错误 socket 和 X11 恢复，核覆盖限制、警告与遗漏。
- AC-05 · merge · 冻结版本的定向并集通过，使用指南和实际支持范围已交接，完成归档及本案清理。

## 8. 执行步骤

- [x] T-01 · work · 登记专树和本机版本，核 UI-275 入口、资产、候选及未提交工作。V-01 / AC-01。
- [x] T-02 · work · 接 T-01 做 §5.1 前后对照，在授权内补包。核实际 X11 会话与 Weston 参数。V-01 / AC-01。
- [x] T-03 · work · 接 T-01 先写脚本负控及进程替身，证明假就绪、碰撞和错误退出可抓。V-02 / AC-01。
- [x] T-04 · work · 接 T-02、03 实现 check/run、限时、隔离与收尾，实机验探针。V-01、02 / AC-01。
- [x] T-05 · work · 接 T-04，预约桌面并与 UI-277 错峰。按 §6 核 X11 对照与三轮独立窗。V-03 / AC-02。
- [x] T-06 · work · 接 T-04、05 验 RQ、错误 socket、中断、恢复与无泄漏。V-04～06 / AC-02、03。
- [x] T-07 · work · 接 T-06 补操作指南和 §9，登记真实支持、渲染器、失败、排除和恢复。V-01～06 / AC-01～03。
- [x] T-08 · review · 独立重放并逐条核 §7，检查没有改发行特性、永久授权和全局清理操作。AC-04。
- [x] T-09 · merge · 接通过复审，按冻结差额重验，回填路线与文档，按仓规核守卫、折叠证据和清理。AC-05。

## 9. 复审记录

2026-12-19 · stage: new · PLAN-279 r1 · outcome: pass · next: work / T-01。用户批准设计 83 §5 和联合路线 r16 L1 的规划。以上检查未执行。每轮补命令、提交、输入摘要、真实计数、首败、负控、恢复及责任人。不得提交原始日志。

### 2026-12-19 · work · r1 · T-01～02

用户分派 Codex 在 Spark 启动 L1。主检出与专树均干净，基面 `e5df9779214831673e3acb0bbc6b298e5e7b645f`，本机实际采用 Codex 组 `~/.codex/worktrees/ui-279/auto-ui`、`plan-279-dev`。同组只读 auto-lang `9b8f5026f`、auto-down `48cd962`、auto-web `10db131`，未带入 auto-web 主检出未跟踪的 pnpm 锁。材料根 `~/autostack/plan-artifacts/plan-279/auto-ui` 已登记，含临时包、探针和可删构建缓存。

- T-01 · UI-263、272、275 的 b9f8c730、1200e7b7、3a1eeb0d 均为祖先。UI-271 本线采用 6370e495，与路线旧编号 bb2be5ac 的首父差异 stable patch-id 均为 8ddc575ae003102a18c0dc421b8002d386d1c5bd。锁 af65e4d8f71a，Rust 1.100.1。核脚本无 Weston 管理器。按 §6 从 Git 重制 A/B/restored，7 个输入，A 与恢复逐件相同，B 仅 app.at 变化，清单 SHA-256 `816516ecca4689dfa9f85066c12540706b85014fe3e840879183feb8e34137d0`。AutoMan `664b9adc` 原生 debug/auto 与 UI-275 的 df4e2319c9b8 同件。
- T-02 · DGX Spark AArch64 Ubuntu 24.04.3，xdpyinfo 可用，loginctl 按本人本地会话核 x11、Active=yes、LockedHint=no，XDG 目录本人 0700。apt 模拟安装 weston wayland-utils 新增 67、升级 13、删除 0，未作系统变更。改用 apt-get download 解包 weston、libweston-13-0 13.0.0-4build3、wayland-utils 1.2.0-1build1、libseat1 0.8.0-1 共 1388 kB。初查缺 libexec_weston.so.0，加入隔离的 weston 库目录后四件及模块 ldd 无缺，weston --version 为 13.0.0，--help 确认 X11、pixman、独立 socket、shell 和 --no-config。实机就绪另计 T-04。

### 2026-12-19 · work · r1 · T-03 完成，T-04～07 部分

实施提交 e4325085（入口和反控）、a92d7c53（指南）、41b31d00（RQ 私有配置）、`7143f56d35aa85ce7a39ffa08a54bfc6f202d3f7`（锁屏复核）。本案仅新增开发脚本及指南，未改运行时、包契约和发行配置。常规 check/run 不编译工具。Kiosk 不提供标题栏关闭键，RQ 进程强停不能代替实际关闭。新增仅本轮显式装入的脚本辅助模块 `scripts/spark_weston_close.c`，在独立准备阶段以匹配 Weston 13 头和库编译，Ctrl+Shift+F12 调用正式 `weston_desktop_surface_close`。不更改全局键盘绑定。

- T-03 / V-02 · `TMPDIR="$P" python3 -B -m unittest discover -s scripts -p test_spark_weston.py -v` 等价 discovery 加计时。初版 16/16，4.506035s。新增 RQ 后首次 18/21（5.345265s），临时目录造成 Unix 地址过长。缩短一次仍 18/21（4.687216s），改用独立短端点后 21/21（5.529751s）。保留 socket 路径上限。最终含锁屏 23/23、0 跳过，Python 3.12 原生，无编译，发现 0.007572s、执行含清理 7.754s、总计 7.761721s。最长 1.284983s，每项含子进程均 ≤10s。
- `test_spark_weston.WestonTests.test_*` 时长（秒）依次为 client_failed 0.329148、compositor_lost 0.370837、dead_before_ready 0.157789、interrupt 0.342597、isolated_argv_and_clean_reopen 0.690305、lock_collision 0.114614、locked_during_run 1.284983、locked_login 0.064735、missing_display 0.028710、missing_tool 0.026942、missing_xdg_shell 0.194446、private_rq 0.299845、probe_timeout 1.155926、rq_preserves_unknown_files 0.408683、rq_start_failure 0.265233、socket_collision 0.138047、stale_socket 0.321501、timeout 0.647695、unrelated_process_survives 0.328223、unsafe_close_module 0.127040、unsafe_runtime 0.028165、wrong_peer 0.238012、wrong_socket_type 0.190099。覆盖真实子进程及 Unix 套接字、错误对端 PID、回收和外部进程保护。
- T-04 / V-01 · 解锁时在原始 X11 用 `scripts/spark_weston.py run -- wayland-info`，Weston 13.0.0 的 x11-backend + kiosk + Pixman，四个全局和 SO_PEERCRED 验证通过，0.053167s 就绪、0.104334s 到回收，无残留。无 DISPLAY、0755 运行目录、缺 weston 均 rc 2。加 loginctl 后锁屏实测 rc 2，未开窗。须在解锁会话重验新版本。
- 准备 · 1390 原生准备占机时先写反例，空闲后 `cargo build --locked --offline -j4 -p auto-ui-tools --features linux-x11 --bin auto-ui-tool` 153.20s，ARM64 dev SHA-256 `99774ba8f804cd752b1235ec4f217492c901d094469f53a09094a7c12d7b6922`。按 Counter §1 跑 `cargo test --locked --offline -j4 -p auto-ui-runtime --features ace-bridge,linux-x11 --test plan275_component_iteration`，--no-run 51.26s，--list 0.34s，--test-threads=1 --nocapture 1.41s，原 inline_increment_and_shortcut_keep_theme_and_restore 1/1、0 排除、体内含关闭 1.06514852s。复用原 Rust 代码，存在原有编译告警，未更改依赖。资源等待与独立调查重叠，未单独计时。

**诊断结果，未签现场。** 后查本地 X11 已由系统 300 秒策略锁屏，GNOME GetActiveTime 反推约 20:48:51 起，覆盖 Counter 轮次。即使 X11 原生 A 控制前后都完成，以下结果也仅供复核，不签 T-05、06。已停止桌面操作，加入本人本机 X11 活跃及锁屏状态检查。

1. X01 进程识别未等实际 entry，120s 配置缩短为 9s 的探针超时。X02 改按 entry PID 核原登录 X11 开关窗 2.503s。W01 向自有 Weston 窗发 XSendEvent 引发 X11 后端断言，默认 wgpu 同轮有 surface 错误，未签 GPU。随后以显式 tiny-skia 和临时 Xephyr 私有显示验证，X11 授权只限私有进程，-no-host-grab、-nolisten tcp，核本人专属 X server 的 PID 后只向隔离显示模拟键鼠。未操作宿主全局输入。N01、N02 小帧上限先关窗，N03～08 达成独立序列。N09～10 等待 RQ 关闭超时 14.2s，属探索失败。普通 desktop-shell 对照 D01 尺寸超出显示，D02～05 发生 Weston -11；不交该模式。Kiosk 的关闭模块随后用真实 xdg_toplevel.close 验通 N11。
2. F01～06 独立三轮与再开，F05 首次 Weston -11、rc 5，未改输入隔离重验 F05b 正常。本案不宣称外部 Weston 稳定性。按操作顺序 A/恢复 0,1,2,2,2,1,0,0,0，B 0,2,3,3,3,2,0,0,0，B 套 A 判错，九帧恢复像素相同，白、fdf6e3、002b36、09090b、白，重开为零。F07、08 真实 RQ 初次关闭后 dconf/user 残留，rc 5。以本轮 RQ 子进程私有 GSETTINGS_BACKEND=memory 处理，F07b/08b 无残留。F07b 的 rqhost PID 3083614、业务 PID 3083658，0→1→2、焦点离返、1024×600→1050×700 重绘、↓ 至 1。协议行 932 close、957 末窗关闭 daemon 退出、992 客户端 HostLost、994 两进程 rc 0，符合 rqhost.rs 与 client_entry.rs 的 EOF 约定。F08b 重开 0，同序退出。错 socket 真实客户端 NoCompositor，工具 101、AutoMan 1、管理器 4。F09 中止合成器 rc 3，F10 重开通过，X03 原 X11 A 开关窗 2.516s。
3. W01、D01～05、N09～11、F05 早期探针由本案逐件按进程、时间、UID、锁和无监听核验，清理 38 个无主套接字和锁；F07、F08 的两个私有 dconf 目录核名、UID、时间及无占用后清理。复查本案运行时路径、进程无残留。dpkg 状态前后 SHA-256 `58aaa677f3369b9a4978eb6c3dfd0b78402ef7897fc6f42eaf74e349c8adfdbd` 相同，无系统安装、服务或会话策略修改。

**stage: work · blocked · next: T-04。** 由用户正常解锁后原实施者按新版本复核。临时复验入口为登记目录 `$P/probes/verify279.sh`，Bash 调用并传唯一新批号。仅在受检本机桌面运行。无原材料时按本案 §6 和专树 `docs/guides/spark-weston.md` 重建。保留 T-07 交接、T-08 独立复审及 T-09 合入清理。尚未交付默认切换。

### 2026-12-19 · work · r1 · 同屏与 RQ 交叉检查

OS-101 执行者交叉复核指出，仅用本人当前 Display 会话检查可能漏掉显示漂移，端点已存在也可能是退出宿主的残件。实机 logind 的 Display 属性为空，已只读核本机 X11 套接字 SO_PEERCRED 及其 Xorg 的 systemd cgroup 对应同一登录 Scope。实现 `76e86619ee35de02cb796546a4f1786444bdbaa9` 固定首次 Session、显示号、PID 与可选隔离 Xephyr 关系，拒绝转发、错误显示、会话切换和旧 RQ 假就绪。Xephyr 只在父 Display 的 Xorg 确属激活且未锁屏的原会话时可用。RQ 必须是对应 PID 持有的内核监听端点。补充从其他两案指向已归档 OS-101 的链接，主检出 62794ee1，核两个目标存在。

首跑 27/28，9.343062s，`test_dead_rq_socket` 0.396006s 复现 bind 后退出 0 仍被采信的竞态。修复后 28/28，0 跳过，发现 0.007408s、执行含清理 9.211s、总计 9.218783s。新反例均在 10s 内。专树脚本编译检查、指南 3 个本地链接和 3 个 Bash 片段语法 0.02s，退出 0。真机锁屏前置退出 2，未开窗。

`test_spark_weston.WestonTests.test_*` 最新时长（秒）为 client_failed 0.348847、compositor_lost 0.296904、dead_before_ready 0.168366、dead_rq_socket 0.327879、explicit_xephyr 0.420244、forwarded_display 0.076562、interrupt 0.362161、isolated_argv_and_clean_reopen 0.686055、lock_collision 0.153496、locked_during_run 1.314168、locked_login 0.094292、missing_display 0.028479、missing_tool 0.042314、missing_xdg_shell 0.202395、other_login_display 0.075887、private_rq 0.356893、probe_timeout 1.172746、rq_preserves_unknown_files 0.400655、rq_start_failure 0.281699、socket_collision 0.167826、stale_socket 0.321533、switch_during_start 0.258755、timeout 0.675888、unrelated_process_survives 0.373668、unsafe_close_module 0.153039、unsafe_runtime 0.026748、wrong_peer 0.217109、wrong_socket_type 0.206161。状态仍为 executing，未作终审或归档。

### 2026-12-19 · work · r1 · 解锁会话 H01 · T-04～07

用户确认已解锁并继续。23:45:51 核原树、分支、锁、工具与只读依赖未变。现场为本人 X11 登录，Active=yes、Remote=no、LockedHint=no。以 `76e86619ee35de02cb796546a4f1786444bdbaa9` 执行 `bash "$P/probes/verify279.sh" H01`，23:46:21 完成十个独立 Weston 回合、一次坏连接及两次原 X11 对照，汇总退出 0。原演练不计入本次。逐轮核 Xorg 所属会话、显示号、PID，测试座席为在该登录内独立启动的 Xephyr，限制 -no-host-grab、-nolisten tcp 和一次性 cookie。真实应用连接嵌套 Weston。操作由私有 X11 测试显示的 XTest 注入，未向宿主全局注入，不申报物理设备覆盖。Xephyr 与脚本前置检查间保留原登录状态。GUI 合同复现按脚本指南和 Counter §2，H01 采用 8600ms、500000 帧上限，观察后主动关窗。

- V-01、02 · 原登录另跑 `run -- wayland-info`，4 个全局、进程凭据、套接字和清理均复核，0.051683s 就绪，0.119793s 到回收，整令 0.17s。真实 SIGINT 130，0.215122s，无残留。此前最终 28 项脚本测试及 1 项组件测试同输入有效。
- V-03 · 原 X11 A 的独立对照 1.070s。H0101、03、05 依次 A/B/恢复，Counter 的初始、加、↑、Solarized、暗、↓、Reset、Auto、明分别为 0,1,2,2,2,1,0,0,0 和 0,2,3,3,3,2,0,0,0 及第一组。B 首点 2 拒 A 的 1，A 与恢复的 9 帧逐像素一致，空白背景白、fdf6e3、002b36、09090b、白。02、04、06 重开 0，无继承派发。三回合首帧取样 0.892/0.894/0.893s，就绪至整轮回收记录为 0.037630→2.738602、0.035929→2.800535、0.035961→2.729261s。重开各轮 1.062154、1.082007、1.066517s，均 exit 0。逐项核 entry=completed、lane=single_file、engine=av、错误空及真协议建立、提交、点击和键盘，应用仅有本轮 Wayland 连接。
- V-04 · H0107 独立 RQHost 3207926 实际建窗，业务 3207968，只有宿主启用客户端协议跟踪。0→1→2，焦点离返、1024×600→1050×700 后重新提交，↓ 至 1。日志 930 行 xdg_toplevel.close、956 末窗关闭、990 HostLost revision 144、993 宿主与业务退出 0。符合 client_entry.rs 的 EOF 约定，关闭模块只请求关闭，未替代输入或退出。H0108 以新 PID、新 socket 重开 0。两轮从启动到就绪 0.068063/0.037985s、首次画面采样 3.844/3.806s、回收 5.538173/3.952350s。
- V-05、06 · H01neg 指向不存在的 socket，禁 DISPLAY 与 WAYLAND_SOCKET，NoCompositor，管理器 4。H0109 主动终止此轮 Weston，管理器 3，0.920980s；H0110 全新身份重开 0，0.977428s。H0111 原登录 X11 960×1360 恢复 A 退出 0，0.981s。所有回合的 pending 和 residual 为空。本人会话仍激活、未锁屏，dpkg 摘要未变，无系统安装、常驻服务和全局输入改动。单轮准备及关闭未独立计时，已计入总时耗。临时材料包括真实 PID、命令、版本、stderr、业务 JSON 与本案自有窗口取样，按收尾规则回收。
- 里程碑双端交接 · 新增仅 Spark 开发工具和操作指南。未改运行时或包，Windows 与 Aunix x64 对本工具不适用；不代替 UI-277、UI-278、OS-102 的主体检查。嵌套的 Pixman 与 tiny-skia 路径仅证明软件功能，外部 Weston 曾有异常退出，保留失败与重开边界。GPU、IME、剪贴板、拖放、COSMIC 和 A2R 独立待验。回退用原 X11 入口。无 SD 项。

**stage: work · outcome: pass · next: T-08。** AC-01～03 由上述结果覆盖，保留独立复核错误连接、恢复与关闭要求。

### 2026-12-19 · stage: review · r1 · final · pass

T-08 在 `76e86619ee35de02cb796546a4f1786444bdbaa9` 核 AC-01～04。主 Agent 独立核 H01 共 10 个唯一 socket、22 个进程身份、业务、画面、RQ 焦点及正常关窗后 EOF，0.128009s。H02 从解锁桌面独立重跑 B、故意错 socket、Wayland A 与 X11 A，6.56s，全部符合预期，首次断言误读及更正见 [正式复审](../../reviews/plan-279.md)。无发行契约影响，SD 空，T-09 核 AC-05。

### 2026-12-19 · stage: merge · r1 · AC-05

在 7c7053d9 主线上 rebase，`git range-diff` 六项均为等价映射，最终实现 76e86619 → `22f482aef9b122cd97d9fc65ea744434c2eb9112`，复审文档 ce5d1d54 → dc7e6741。逐件核脚本、锁、组件、示例、指南和包与已验版本无差异，文档合入 `180c822e9a242c4bb726d321a4fd9fd26fa46675`，主线 ff-only。原复审后只更改设计 §8.1、操作表及计划簿记。指南 SHA-256 `f707f9dcfff7b5055c93a46af08dc063b66a038ace54fb83e8df667aef740dd8`。冻结同版再跑 Python discovery 28/28、0 跳过，执行 10.347s、整令 10.38s，单例计时见前一轮。定向回归复用同版 H01、H02 及已有 Rust 组件结果，不重复占用桌面。交付见 [报告](../../reports/plan-279.md)，跨仓路线交主 Agent 更新。先完成归档，T-09 待核实际清理。

### 2026-12-19 · merge · cleaned · pass · 9/9

归档 `23528d696baad50107d8fe7a5de078198456c0b0`。按用户批准的 Linux 等价守卫核 `~/.codex/worktrees/ui-279` 四棵专树和全部父路径、各仓身份、已合入祖先、空工作区（含忽略项）、check-junctions.sh、全深度链接、挂载和进程占用。各树 0 链接，无额外挂载，用户可读 /proc 的 cwd、exe、fd、maps 无占用。受限系统进程 sshd、systemd --user、sd-pam、ssh-agent、sd_espeak-ng-mb 已另核，未新增桌面服务。移除 auto-ui、只读 auto-lang、auto-down、auto-web 四树及 plan-279-dev、空组。主检出未动其他计划树或 auto-web 既有锁文件。

本案材料仅在 `~/autostack/plan-artifacts/plan-279/auto-ui`，核 dev、deps、samples、probes、构建与回归日志，无外置 SDK 或第二输出目录。deps 中 16 个发行包相对链接均在解包范围内，逐个仅 unlink 链接后全树 0 链接。删除 20,035 个常规文件，共 9,142,268,893 逻辑字节，清空本案目录。四树、分支、材料及空组处理共 3.29s，复查不存在，登记表已刷新。临时 H01、H02 操作脚本随计划清理，后续按 [指南](../../guides/spark-weston.md) 和 Counter 操作表重建。无具名保留，T-09、AC-05 均已完成。

## 10. 待澄清事项

缺已授权的图形会话由桌面负责人预约，缺安装权限交环境负责人补齐。未看到独立窗或 RQ 真实 surface 不可计通过。只有软件渲染时列出限制并保留硬件验证待办。
