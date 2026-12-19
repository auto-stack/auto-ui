---
plan_id: PLAN-279
status: executing
feature_name: M3.5 L1 · Spark X11 嵌套 Weston 部署与原生 Wayland 验证
author: [Codex]
created_at: 2026-12-19
updated_at: 2026-12-19
plan_revision: 1
supersedes_spec_components: []
new_spec_components: []
touched_goals: []
affects: [auto-ui-runtime, auto-ui-tools]
current_step: 2
total_steps: 9
---

# [PLAN-279] M3.5 L1 · Spark X11 嵌套 Weston 部署与原生 Wayland 验证

## 0. 变更摘要

**Spark 独立实施，优先级 P0。** 用户已批准纳入 M3.5，当前为计划草案。T-01 可先调查，T-02 起按实施授权部署。让桌面开发者在同一场 X11 登录中按需开关 Weston、跑真实 Auto 应用、确认客户端确实走 Wayland、关闭后继续原有 X11 工作。只在 Spark 实施，不连接 Windows、Aunix 或等待 OS-103。

## 1. 目标

1. 交一个可重用、每轮隔离、失败可收尾的本地入口与操作说明，包含环境检查、启动、就绪、运行、停止和重开。
2. 在真实桌面证明 ARM64 AV 独立窗的业务、输入、协议与恢复。再用独立 RQHost 验证真正建窗进程。每条路径单独列实测范围，不能用无头截图签收。
3. 不替换用户会话、显示管理器、默认渲染器或系统合成器。不改 Aunix 纯 Wayland 发行特性。UI-277 的 X11 十二轮与双实例仍归原案。A2R 可独立追加观察，不能抵扣 AV。

## 2. 架构方案

X11 宿主只给 Weston 使用原登录的 DISPLAY 与认证。Weston 在本用户专属运行目录监听唯一 Wayland socket。客户端进程树取消 DISPLAY、WAYLAND_SOCKET 和会触发 X11 的覆盖项，显式选择新 WAYLAND_DISPLAY。记录真正创建 surface 的 PID，独立窗查窗口持有者，RQ 模式追到 RQHost。宿主本来就有 Xwayland 不能证明客户端协议。

## 3. 技术栈

Ubuntu ARM64、Weston X11 后端、wayland-info、Python 3 标准库、Rust/Cargo、iced、AutoMan 和 auto-ui-tool。入口按 Bash 书写，Spark 默认 shell 若为 fish，先进入 `bash`。检查本机 Weston 帮助和模块，再参考[官方运行说明](https://wayland.pages.freedesktop.org/weston/toc/running-weston.html)。不同版本的参数名和渲染器选择可能不同。

## 4. 需求分析与背景调查

- 依据 [Design 83 §5](../../../auto-lang/docs/design/83-spark-native-linux-and-arm64.md#local-linux)、[联合路线 L1](../../../auto-lang/docs/design/strategy/v06-m35-delivery-roadmap.md#l1) 和 [UI 开发分工](../design/autoui/m3-linux-runtime-and-delivery.md#local-wayland)。[受检入口](../specs/runtime/linux-av-session.md)与 [Counter 操作表](../guides/counter-iteration.md) 是复用基线。
- 2026-12-19 远程只读看到 aarch64、xdpyinfo、Xwayland，PATH 未发现 weston、wayland-info。SSH 无法证明有解锁桌面。先核本仓 master 已含本案及 UI-263、271、272、275 的归档和实际代码。老检出先同步计划，不重新取号，不覆盖 UI-277 或其他 Agent 的树。
- 单写入者在 Spark 用 `~/autostack/.wt/ui-279/auto-ui`、`plan-279-dev`。同组真正检出兄弟依赖或使用已核路径，禁止链接。按[指南 §1](../../../auto-lang/docs/guides/m35-spark-execution.md)登记仓外本案材料根 P、责任人、清理范围，Cargo 输出和记录按轮分开。主检出只回填计划。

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

以下未执行。P、REV、AUTO_BIN、AUTO_UI_TOOL_BIN 和 app 按 Counter 指南从实际提交取得。先逐项运行指南 §1，再用 §3 的独立工作目录、entry、证据及超时环境包裹下列命令。每次更换目录和轮次，不能覆盖失败记录。 脚本的 run 在前台管理 Weston，保留客户端命令的工作目录。若切换到材料目录，脚本路径用 `$ui/scripts/spark_weston.py`。RQ 回合先按 [UI-277](277-m35-spark-counter-four-modes.md) 的配置核 RQHost 二进制及同一子环境。每回合核实际退出、错误与残留进程。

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
- [ ] T-03 · work · 接 T-01 先写脚本负控及进程替身，证明假就绪、碰撞和错误退出可抓。V-02 / AC-01。
- [ ] T-04 · work · 接 T-02、03 实现 check/run、限时、隔离与收尾，实机验探针。V-01、02 / AC-01。
- [ ] T-05 · work · 接 T-04，预约桌面并与 UI-277 错峰。按 §6 核 X11 对照与三轮独立窗。V-03 / AC-02。
- [ ] T-06 · work · 接 T-04、05 验 RQ、错误 socket、中断、恢复与无泄漏。V-04～06 / AC-02、03。
- [ ] T-07 · work · 接 T-06 补操作指南和 §9，登记真实支持、渲染器、失败、排除和恢复。V-01～06 / AC-01～03。
- [ ] T-08 · review · 独立重放并逐条核 §7，检查没有改发行特性、永久授权和全局清理操作。AC-04。
- [ ] T-09 · merge · 接通过复审，按冻结差额重验，回填路线与文档，按仓规核守卫、折叠证据和清理。AC-05。

## 9. 复审记录

2026-12-19 · stage: new · PLAN-279 r1 · outcome: pass · next: work / T-01。用户批准设计 83 §5 和联合路线 r16 L1 的规划。以上检查未执行。每轮补命令、提交、输入摘要、真实计数、首败、负控、恢复及责任人。不得提交原始日志。

### 2026-12-19 · work · r1 · T-01～02

用户分派 Codex 在 Spark 启动 L1。主检出与专树均干净，基面 `e5df9779214831673e3acb0bbc6b298e5e7b645f`，本机实际采用 Codex 组 `~/.codex/worktrees/ui-279/auto-ui`、`plan-279-dev`。同组只读 auto-lang `9b8f5026f`、auto-down `48cd962`、auto-web `10db131`，未带入 auto-web 主检出未跟踪的 pnpm 锁。材料根 `~/autostack/plan-artifacts/plan-279/auto-ui` 已登记，含临时包、探针和可删构建缓存。

- T-01 · UI-263、272、275 的 b9f8c730、1200e7b7、3a1eeb0d 均为祖先。UI-271 本线采用 6370e495，与路线旧编号 bb2be5ac 的首父差异 stable patch-id 均为 8ddc575ae003102a18c0dc421b8002d386d1c5bd。锁 af65e4d8f71a，Rust 1.100.1。核脚本无 Weston 管理器。按 §6 从 Git 重制 A/B/restored，7 个输入，A 与恢复逐件相同，B 仅 app.at 变化，清单 SHA-256 `816516ecca4689dfa9f85066c12540706b85014fe3e840879183feb8e34137d0`。AutoMan `664b9adc` 原生 debug/auto 与 UI-275 的 df4e2319c9b8 同件。
- T-02 · DGX Spark AArch64 Ubuntu 24.04.3，xdpyinfo 可用，loginctl 按本人本地会话核 x11、Active=yes、LockedHint=no，XDG 目录本人 0700。apt 模拟安装 weston wayland-utils 新增 67、升级 13、删除 0，未作系统变更。改用 apt-get download 解包 weston、libweston-13-0 13.0.0-4build3、wayland-utils 1.2.0-1build1、libseat1 0.8.0-1 共 1388 kB。初查缺 libexec_weston.so.0，加入隔离的 weston 库目录后四件及模块 ldd 无缺，weston --version 为 13.0.0，--help 确认 X11、pixman、独立 socket、shell 和 --no-config。实机就绪另计 T-04。

## 10. 待澄清事项

缺已授权的图形会话由桌面负责人预约，缺安装权限交环境负责人补齐。未看到独立窗或 RQ 真实 surface 不可计通过。只有软件渲染时列出限制并保留硬件验证待办。
