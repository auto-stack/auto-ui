#!/usr/bin/env python3
"""Run an explicit client in a private, nested Weston on Spark's X11 desktop."""

import argparse
import ctypes
import json
import math
import os
from pathlib import Path
import platform
import re
import secrets
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time

PREFLIGHT, COMPOSITOR, CLIENT, CLEANUP, TIMEOUT = 2, 3, 4, 5, 124
REQUIRED = {"wl_compositor", "xdg_wm_base", "wl_seat", "wl_output"}


class Failure(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def report(stage, **details):
    print(json.dumps(dict(stage=stage, time=round(time.time(), 6), **details)),
          file=sys.stderr, flush=True)


def seconds(value):
    n = float(value)
    if not math.isfinite(n) or n <= 0:
        raise argparse.ArgumentTypeError("positive finite seconds required")
    return n


def positive_int(value):
    n = int(value)
    if n < 1:
        raise argparse.ArgumentTypeError("positive integer required")
    return n


def capture(argv, env, limit, code):
    try:
        result = subprocess.run(argv, env=env, capture_output=True, timeout=limit,
                                text=True, errors="replace", start_new_session=True)
    except subprocess.TimeoutExpired:
        raise Failure(TIMEOUT, f"{argv[0]} timed out") from None
    except OSError as exc:
        raise Failure(code, f"{argv[0]}: {exc}") from exc
    if result.returncode:
        raise Failure(code, f"{argv[0]} returned {result.returncode}")
    return result.stdout


def local_display(value):
    match = re.fullmatch(r":(\d+)(?:\.\d+)?", value)
    if not match:
        raise Failure(PREFLIGHT, "requires a local :N X11 DISPLAY")
    return match.group(1)


def x_server(number):
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(.5)
        connection.connect("/tmp/.X11-unix/X" + number)
        peer = connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
    pid, uid, _ = struct.unpack("iII", peer)
    if uid != os.getuid():
        raise Failure(PREFLIGHT, "X11 server is not owned by this user")
    proc = Path("/proc", str(pid))
    target = os.readlink(proc / "exe")
    if target.endswith(" (deleted)"):
        target = target[: -len(" (deleted)")]
    return pid, Path(target).name


def xorg_scope(pid):
    # On Spark, GDM often leaves loginctl's Display property blank.
    for line in Path("/proc", str(pid), "cgroup").read_text().splitlines():
        if line.startswith("0::"):
            return Path(line[3:]).name
    raise Failure(PREFLIGHT, "Xorg has no systemd session scope")


def parent_display(pid):
    for item in Path("/proc", str(pid), "environ").read_bytes().split(b"\0"):
        if item.startswith(b"DISPLAY="):
            return local_display(os.fsdecode(item[8:]))
    raise Failure(PREFLIGHT, "Xephyr has no parent DISPLAY")


def check_login(host, xephyr_pid, expected=None):
    session = capture(["loginctl", "show-user", str(os.getuid()), "-p", "Display", "--value"],
                      host, 2, PREFLIGHT).strip()
    if not session:
        raise Failure(PREFLIGHT, "no local login session")
    properties = capture(["loginctl", "show-session", session, "-p", "Active", "-p", "User",
                          "-p", "Type", "-p", "Remote", "-p", "LockedHint", "-p", "Display",
                          "-p", "Scope"], host, 2, PREFLIGHT)
    required = {f"User={os.getuid()}", "Active=yes", "LockedHint=no", "Type=x11", "Remote=no"}
    if not required.issubset(properties.splitlines()):
        raise Failure(PREFLIGHT, "requires an active, unlocked local X11 session")
    fields = dict(line.split("=", 1) for line in properties.splitlines() if "=" in line)
    number = local_display(host["DISPLAY"])
    pid, server = x_server(number)
    if xephyr_pid is not None:
        if server != "Xephyr" or pid != xephyr_pid:
            raise Failure(PREFLIGHT, "wrong Xephyr server")
        number = parent_display(pid)
        pid, server = x_server(number)
    if server != "Xorg" or xorg_scope(pid) != fields.get("Scope"):
        raise Failure(PREFLIGHT, "Xorg outside the login session")
    if fields.get("Display") and local_display(fields["Display"]) != number:
        raise Failure(PREFLIGHT, "wrong login DISPLAY")
    identity = session, number, pid, xephyr_pid
    if expected is not None and identity != expected:
        raise Failure(PREFLIGHT, "X11 session changed")
    return identity


def preflight(host, args):
    if platform.system() != "Linux" or platform.machine() != "aarch64":
        raise Failure(PREFLIGHT, "requires Linux AArch64")
    if not host.get("DISPLAY") or host.get("XDG_SESSION_TYPE", "x11") != "x11":
        raise Failure(PREFLIGHT, "requires an X11 session and DISPLAY")
    runtime = Path(host.get("XDG_RUNTIME_DIR", ""))
    if not runtime.is_absolute():
        raise Failure(PREFLIGHT, "missing absolute XDG_RUNTIME_DIR")
    st = runtime.lstat()
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid() or stat.S_IMODE(st.st_mode) != 0o700:
        raise Failure(PREFLIGHT, "XDG_RUNTIME_DIR must be a private 0700 directory owned by you")
    for tool in ("weston", "xdpyinfo", "wayland-info", "loginctl"):
        if not shutil.which(tool):
            raise Failure(PREFLIGHT, f"missing tool: {tool}")
    login = check_login(host, args.xephyr_pid)
    capture(["xdpyinfo"], host, 3, PREFLIGHT)
    version = capture(["weston", "--version"], host, 3, PREFLIGHT).strip()
    help_text = capture(["weston", "--help"], host, 3, PREFLIGHT)
    if "Options for x11:" not in help_text or not all(
            flag in help_text for flag in ("--no-config", "--backend", "--shell", "--socket")):
        raise Failure(PREFLIGHT, "Weston lacks X11 or isolation options")
    if "--renderer" in help_text:
        options = ["--backend=x11", "--renderer=pixman"]
    elif "--use-pixman" in help_text:
        options = ["--backend=x11-backend.so", "--use-pixman"]
    else:
        raise Failure(PREFLIGHT, "no supported Pixman renderer option")
    close_module = args.close_module
    if close_module is not None:
        if (not version.startswith("weston 13.") or not close_module.is_absolute()
                or close_module.name != "spark_weston_close.so" or "," in str(close_module)):
            raise Failure(PREFLIGHT, "use an absolute spark_weston_close.so for Weston 13")
        module = close_module.lstat()
        if (module.st_uid != os.getuid() or not stat.S_ISREG(module.st_mode)
                or module.st_mode & 0o022):
            raise Failure(PREFLIGHT, "unsafe close module owner, type or mode")
        options.append("--modules=" + str(close_module))
    scale = getattr(args, "scale", None)
    if scale is not None:
        options.append(f"--scale={scale}")
    name = "ui279-" + secrets.token_hex(6)
    path = runtime / name
    if len(os.fsencode(path)) >= 108:
        raise Failure(PREFLIGHT, "Wayland socket path too long")
    if os.path.lexists(path) or os.path.lexists(str(path) + ".lock"):
        raise Failure(PREFLIGHT, "socket or lock collision")
    report("check", version=version, weston=shutil.which("weston"), backend="x11",
           renderer="pixman", shell="kiosk", scale=scale or 1,
           close_key=close_module is not None)
    return path, options, login


def client_env(host, name):
    env = host.copy()
    for key in ("DISPLAY", "XAUTHORITY", "XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID",
                "WINIT_UNIX_BACKEND", "GDK_BACKEND", "QT_QPA_PLATFORM", "SDL_VIDEODRIVER",
                "WESTON_MODULE_MAP", "WESTON_DATA_DIR"):
        env.pop(key, None)
    env.update(WAYLAND_DISPLAY=name, XDG_SESSION_TYPE="wayland")
    return env


def verify_peer(path, compositor):
    st = path.lstat()
    if not stat.S_ISSOCK(st.st_mode) or st.st_uid != os.getuid():
        raise Failure(COMPOSITOR, "wrong socket type or owner")
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(.25)
        connection.connect(str(path))
        peer = connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
    pid, uid, _ = struct.unpack("iII", peer)
    if pid != compositor.pid or uid != os.getuid():
        raise Failure(COMPOSITOR, "unexpected socket peer")
    return st.st_dev, st.st_ino


def check_alive(proc):
    if proc.poll() is not None:
        raise Failure(COMPOSITOR, f"Weston exited ({proc.returncode})")


def ready(proc, path, env, limit, cancelled):
    deadline = time.monotonic() + limit
    while True:
        cancelled()
        check_alive(proc)
        if time.monotonic() >= deadline:
            raise Failure(TIMEOUT, "Weston readiness timed out")
        try:
            identity = verify_peer(path, proc)
            break
        except (FileNotFoundError, ConnectionRefusedError):
            time.sleep(.025)
    info = capture(["wayland-info"], env, max(.001, deadline - time.monotonic()), COMPOSITOR)
    missing = REQUIRED.difference(re.findall(r"(?m)^\s*interface:\s*'([^']+)'", info))
    if missing:
        raise Failure(COMPOSITOR, "missing globals: " + ", ".join(sorted(missing)))
    cancelled()
    check_alive(proc)
    if verify_peer(path, proc) != identity:
        raise Failure(COMPOSITOR, "socket changed during readiness")


def become_subreaper():
    # This single-purpose CLI owns its children. Adopt orphaned grandchildren
    # even if the original client starts another process group and exits.
    if Path("/proc/thread-self/children").read_text().strip():
        raise Failure(PREFLIGHT, "run this launcher as a separate process")
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(36, 1, 0, 0, 0):  # PR_SET_CHILD_SUBREAPER
        raise Failure(PREFLIGHT, "cannot supervise client descendants")


def children(exclude):
    # Single-threaded process. An unreaped child PID cannot be recycled.
    pending = []
    for pid in map(int, Path("/proc/thread-self/children").read_text().split()):
        if pid == exclude:
            continue
        try:
            if os.waitpid(pid, os.WNOHANG)[0] == 0:
                pending.append(pid)
        except ChildProcessError:
            pass
    return pending


def drain(exclude):
    # Re-scan after each generation exits. Never send a signal to a PID
    # read from a log, socket, stale PID file or another session.
    for sig, grace in [(signal.SIGTERM, 1.5), (signal.SIGKILL, .7)]:
        sent = set()
        deadline = time.monotonic() + grace
        while time.monotonic() < deadline:
            pending = children(exclude)
            if not pending:
                return []
            for pid in pending:
                if pid not in sent:
                    try:
                        os.kill(pid, sig)
                    except ProcessLookupError:
                        pass
                    sent.add(pid)
            time.sleep(.025)
    return children(exclude)


def owns_listener(pid, endpoint):
    # Connecting as a "probe" would consume the application's rendezvous.
    # Require a listening kernel socket owned by the actual host process.
    if not endpoint.is_socket() or endpoint.is_symlink():
        return False
    for line in Path("/proc/net/unix").read_text(errors="replace").splitlines():
        row = line.split(maxsplit=7)
        if len(row) != 8 or row[7] != str(endpoint) or row[3] != "00010000":
            continue
        for fd in Path("/proc", str(pid), "fd").glob("*"):
            try:
                if os.readlink(fd) == f"socket:[{row[6]}]":
                    return True
            except FileNotFoundError:
                pass
    return False


def start_rq_host(args, client, root, path, compositor, cancelled):
    # Keep the host's rendezvous sockets and claims away from existing RQ
    # instances. libwayland accepts an absolute display name.
    name = root.name[-5:]
    endpoint = root / "autoos-rq" / (name + ".sock")
    if len(os.fsencode(root / "autoos-rq" / (name + "-app-1.sock"))) >= 108:
        raise Failure(PREFLIGHT, "RQ socket path too long")
    # Keep toolkit settings process-local. Otherwise GLib creates dconf/user
    # inside this disposable runtime directory, outside the RQ namespace.
    client.update(XDG_RUNTIME_DIR=str(root), WAYLAND_DISPLAY=str(path),
                  AUTO_RQHOST_WELLKNOWN=name, GSETTINGS_BACKEND="memory")
    rq = subprocess.Popen([args.rq_host, "rqhost", "--pipe", name],
                          env=client, start_new_session=True)
    report("rqhost", pid=rq.pid, exe=shutil.which(args.rq_host))
    deadline = time.monotonic() + args.ready_timeout
    while True:
        cancelled()
        check_alive(compositor)
        if rq.poll() is not None:
            raise Failure(CLIENT, f"RQHost exited before listening ({rq.returncode})")
        if owns_listener(rq.pid, endpoint):
            break
        if time.monotonic() >= deadline:
            raise Failure(TIMEOUT, "RQHost not listening")
        time.sleep(.025)
    return rq


def run(args, host, path, options, login):
    client = client_env(host, path.name)
    start = time.monotonic()
    interruption = None
    check_at = start + 1

    def interrupt(sig, frame):
        nonlocal interruption
        interruption = sig

    def cancelled():
        nonlocal check_at
        if interruption:
            raise Failure(128 + interruption, "interrupted")
        if time.monotonic() >= check_at:
            check_login(host, args.xephyr_pid, login)
            check_at = time.monotonic() + 1

    become_subreaper()
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, interrupt)
    command = ["weston", *options, "--no-config", "--shell=kiosk-shell.so",
               "--socket=" + path.name, "--idle-time=0"]
    code = COMPOSITOR
    compositor = app = rq = rq_root = None
    try:
        compositor = subprocess.Popen(command, env=host, start_new_session=True)
        report("start", socket=path.name, pid=compositor.pid, cwd=os.getcwd())
        ready(compositor, path, client, args.ready_timeout, cancelled)
        check_login(host, args.xephyr_pid, login)
        report("ready", elapsed=round(time.monotonic() - start, 6), globals=sorted(REQUIRED))
        code = CLIENT
        if args.trace:
            client["WAYLAND_DEBUG"] = "client"
        if args.rq_host:
            rq_root = Path(tempfile.mkdtemp(prefix="rq-", dir=path.parent))
            rq = start_rq_host(args, client, rq_root, path, compositor, cancelled)
            client.pop("WAYLAND_DEBUG", None)
            if rq.poll() is not None:
                raise Failure(CLIENT, "RQHost exited before client startup")
        app = subprocess.Popen(args.command, env=client, start_new_session=True)
        report("client", pid=app.pid, exe=shutil.which(args.command[0]))
        deadline = time.monotonic() + args.timeout
        while True:
            cancelled()
            check_alive(compositor)
            rc = app.poll()
            if rc is not None:
                check_alive(compositor)
                if rc != 0 or rq is None or rq.poll() is not None:
                    host_rc = rq.returncode if rq else None
                    report("client-exit", status=rc, rqhost=host_rc)
                    check_login(host, args.xephyr_pid, login)
                    code = 0 if rc == 0 and not host_rc else CLIENT
                    break
            if rq and rq.poll() not in (None, 0):
                raise Failure(CLIENT, f"RQHost failed ({rq.returncode})")
            if time.monotonic() >= deadline:
                raise Failure(TIMEOUT, "client timed out")
            time.sleep(.025)
    except Failure as exc:
        code = exc.code
        report("failure", code=code, reason=str(exc))
    except OSError as exc:
        report("failure", code=code, reason=str(exc))
    finally:
        if compositor is not None:
            # First the app and adopted descendants, then the compositor.
            drain(compositor.pid)
            pending = drain(None)
            compositor.poll()
            if app is not None:
                app.poll()
            if rq is not None:
                rq.poll()
            residual = [p.name for p in (path, path.with_suffix(".lock")) if os.path.lexists(p)]
            if rq_root is not None and not pending:
                try:
                    clean_rq(rq_root)
                except OSError:
                    residual.append(rq_root.name)
            elif rq_root is not None:
                residual.append(rq_root.name)
            report("cleanup", pending=pending, residual=residual,
                   elapsed=round(time.monotonic() - start, 6))
            if pending or residual:
                code = CLEANUP
    return code


def clean_rq(root):
    # Only the one host / one app endpoint names created by this invocation.
    # Never traverse arbitrary client files or clean the login's shared RQ dir.
    ipc = root / "autoos-rq"
    if root.is_symlink() or ipc.is_symlink():
        raise OSError("unexpected link in private RQ directory")
    if ipc.exists():
        for suffix in (".sock", "-app-1.sock", "-lock.lock"):
            item = ipc / (root.name[-5:] + suffix)
            try:
                st = item.lstat()
            except FileNotFoundError:
                continue
            expected = stat.S_ISREG(st.st_mode) if suffix.endswith(".lock") else stat.S_ISSOCK(st.st_mode)
            if expected and st.st_uid == os.getuid() and not st.st_size:
                item.unlink()
        ipc.rmdir()
    root.rmdir()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    check = commands.add_parser("check")
    launch = commands.add_parser("run")
    for action in (check, launch):
        action.add_argument("--xephyr-pid", type=int, help="explicit isolated Xephyr display on this login")
        action.add_argument("--close-module", type=Path,
                            help="optional local Weston 13 Ctrl+Shift+F12 module")
    launch.add_argument("--timeout", type=seconds, default=150)
    launch.add_argument("--ready-timeout", type=seconds, default=15)
    launch.add_argument("--scale", type=positive_int, help="nested Weston output scale factor (>=1)")
    launch.add_argument("--rq-host", metavar="AUTO_UI_TOOL", help="start a private RQHost")
    launch.add_argument("--trace", action="store_true",
                        help="enable client protocol diagnostics for the window owner only")
    launch.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.action == "run":
        if len(args.command) < 2 or args.command[0] != "--":
            parser.error("use run -- COMMAND [ARG ...]")
        args.command = args.command[1:]
    host = os.environ.copy()
    for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "WAYLAND_DEBUG", "WESTON_CONFIG_FILE"):
        host.pop(key, None)
    try:
        path, options, login = preflight(host, args)
        if args.action == "check":
            return 0
        return run(args, host, path, options, login)
    except Failure as exc:
        report("failure", code=exc.code, reason=str(exc))
        return exc.code
    except OSError as exc:
        report("failure", code=PREFLIGHT, reason=str(exc))
        return PREFLIGHT


if __name__ == "__main__":
    sys.exit(main())
