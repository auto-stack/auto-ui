# Spark 上的嵌套 Weston

在已解锁的 Linux ARM64 原生 X11 登录中验证独立窗与 RQHost。只启动一轮独立的 Weston。已验 Ubuntu 24.04.3、Weston 13.0.0、wayland-utils 1.2.0、Pixman 与 Iced tiny-skia。只计软件渲染的功能结果。原生 X11、嵌套 Wayland、ARM64 来宾和 Aunix x64 的证据分开记录。

## 准备

在 UI 专树根按 [Counter 操作表](counter-iteration.md) 取候选、准备 A/B/restored、原生 `AUTO_BIN` 与 `AUTO_UI_TOOL_BIN`。设 `P` 为已登记的本轮私有材料绝对目录。用 `loginctl` 核当前本机 X11 已激活且未锁屏，`xdpyinfo` 应成功，`XDG_RUNTIME_DIR` 必须是本人 0700 目录。工具在启动前、就绪后、运行中每秒及客户端退出时复核登录状态，遇锁屏即拒绝或终止测试。缺会话不尝试代登。

首次核验固定登录会话、显示号和 Xorg PID。用 X11 本地套接字对端身份和 Xorg 所在 systemd 会话核对，不接受 SSH 转发。若为自动化验证单独启动了本机 Xephyr，须在命令的 `check` 或 `run` 后显式给 `--xephyr-pid "$pid"`。工具核子显示的进程与父 DISPLAY，仍要求同一解锁会话。不要向宿主全局发送测试键鼠。

已安装 Weston 13 时用本机 `weston` 和 `wayland-info`。否则可在 Ubuntu Noble ARM64 上用发行源包的临时副本。以下示例依赖本机已有 X11、Wayland 和 Pixman 运行库。不要改变系统驱动、桌面服务或登录用户权限。

```bash
set -eu
ui=$PWD
launcher=$ui/scripts/spark_weston.py
mkdir "$P/deps"
(
    cd "$P/deps"
    apt-get download weston libweston-13-0 wayland-utils libseat1 \
      libweston-13-dev libwayland-dev libpixman-1-dev libxkbcommon-dev
    for deb in ./*.deb; do dpkg-deb -x "$deb" user; done
)
usr=$P/deps/user/usr
libs=$usr/lib/aarch64-linux-gnu
export PATH="$usr/bin:$PATH"
export LD_LIBRARY_PATH="$libs:$libs/weston${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export WESTON_MODULE_MAP="x11-backend.so=$libs/libweston-13/x11-backend.so;kiosk-shell.so=$libs/weston/kiosk-shell.so"
export WESTON_DATA_DIR="$usr/share/weston"
python3 -B "$launcher" check
```

在独立 Bash 中设置上述变量，完成后退出该 Bash。缺库先核解包路径、`ldd` 和本机 ABI，再从同一发行源补齐，不能放宽套接字权限。未启用 XWayland、自启动、用户 weston.ini 或系统安装。就绪探针仅验 `wl_compositor`、`wl_seat`、`wl_output`、`xdg_wm_base` 与服务进程身份。

## 验证正常关窗

默认 kiosk 没有桌面标题栏。给需要交互关窗的进程显式加本仓 [关闭键模块](../../scripts/spark_weston_close.c)，只给本轮 Weston 的聚焦窗口发送标准关闭请求。先单独编译，不在测试或启动器中临时构建。只使用本人从已核源码编译、不可由其他用户改写的文件。

```bash
close=$P/spark_weston_close.so
inc=$usr/include
gcc -std=gnu11 -g -fPIC -shared -Wall -Wextra -Werror -Wl,-z,defs \
    -I"$inc" -I"$inc/libweston-13" -I"$inc/pixman-1" \
    "$ui/scripts/spark_weston_close.c" "$libs/libweston-13.so.0" -o "$close"
chmod 700 "$close"
python3 -B "$launcher" check --close-module "$close"
python3 -B "$launcher" run -- wayland-info
```

若使用已装的匹配开发包，可改为 `gcc -std=gnu11 -g -fPIC -shared -Wall -Wextra -Werror -Wl,-z,defs "$ui/scripts/spark_weston_close.c" $(pkg-config --cflags --libs libweston-13) -o "$close"`。已验证开发包版本为 13.0.0-4build3。

## 运行

独立窗和 RQ 分别运行，窗口出现后按 [操作表 §2](counter-iteration.md) 验证。焦点在本轮窗口内时按 **Ctrl+Shift+F12** 提交关闭请求。RQ 模式先等待实际标签出现。末窗关闭后，核宿主正常退出、客户端按 EOF 结束和两侧退出码。直接关掉外层 Weston 属于故障路径。终端 Ctrl+C 可中断整轮。

```bash
export AUTO_UI_ENGINE=ace AUTO_UI_BACK_TOPOLOGY=merged
export AUTO_UI_HOLD_MS=120000 AUTO_UI_MIN_FRAMES=500000
app=$P/samples/A/examples/ui/002-counter
run_counter() (
    mode=$1
    out=$P/$2
    mkdir "$out"
    cd "$out"
    export AUTO_UI_EVIDENCE_PATH="$out/av.json"
    export AUTO_UI_ACE_ENTRY_TRACE="$out/entry"
    opts=(--close-module "$close")
    if [[ "$mode" == rq ]]; then opts+=(--rq-host "$AUTO_UI_TOOL_BIN"); fi
    ICED_BACKEND=tiny-skia python3 -B "$launcher" run "${opts[@]}" -- \
        "$AUTO_BIN" run -d "$app" -r av --av-window "$mode" 2>"$out/session.log"
)
run_counter independent av-a-01
run_counter rq rq-a-01
```

每轮更换输出名。B 的首次加号应到 2，再按 ↑ 到 3，恢复 A 则为 1 和 2。RQ 核焦点切出切回和调整窗口后的重绘。只在受控 Counter 会话中加 `--trace`，它仅对本轮建窗进程开启客户端协议诊断，可能包含输入内容。保留所需摘要后删除诊断。核该进程 PID、可执行文件、`get_xdg_surface`、缓冲区提交、按键与指针、`xdg_toplevel.close` 顺序，结合业务证据及画面，不能只看探针。RQ 子进程使用本轮独立运行目录和绝对 Wayland socket，防止误连现有宿主。

## 失败与恢复

- `check` 只查前置。运行期默认就绪 15 秒、业务 150 秒，可在 `--` 前分别给 `--ready-timeout`、`--timeout`。退出码 2 为前置或参数，3 为 Weston 失败，4 为客户端或 RQ 失败，5 为清理未完成，124 为超时，130 为 Ctrl+C。先查 stderr 的第一处失败、实际客户端状态、`pending` 和 `residual`。
- 负控可把独立窗命令中 `--` 后的程序改为 `env -u DISPLAY -u WAYLAND_SOCKET WAYLAND_DISPLAY=ui279-missing-$$ "$AUTO_BIN" ...`，先核新名字未占用。预期无法建窗。另在活动中关闭本轮合成器，必须报失联并回收。之后重新启动，核新 PID、socket、计数 0，再回原登录验 X11。
- RQ 仅对子进程设 `GSETTINGS_BACKEND=memory`，防止工具包在私有运行目录生成 dconf 用户状态。有未清项时只核本轮登记的目录、进程、UID、监听者和文件身份。遇到别人的锁、同名文件或不明来源项应保留。不要全局清理。默认 GPU 路径、IME、剪贴板、拖放及 COSMIC 不在本次验证范围。
