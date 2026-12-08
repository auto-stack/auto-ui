#!/usr/bin/env python3
"""Shared Wayland-only Linux native session helpers for tests/product/ runners."""

import os
from pathlib import Path
import signal
import stat
import subprocess


def prepare_native_env(env: dict, *, require_wayland: bool = True) -> dict:
    """Prepare process env for native VM execution.

    On Windows, leaves env unchanged.
    On Linux/Unix, forbids X11 fallback: removes DISPLAY and WINIT_UNIX_BACKEND,
    and verifies XDG_RUNTIME_DIR/WAYLAND_DISPLAY points to an active Unix socket.
    """
    if os.name == "nt":
        env.setdefault("AUTO_UI_ENGINE", "ace")
        return env
    env.pop("DISPLAY", None)
    env.pop("WINIT_UNIX_BACKEND", None)
    if require_wayland:
        runtime_dir = env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
        wayland_display = env.get("WAYLAND_DISPLAY")
        if not wayland_display:
            raise RuntimeError("Missing WAYLAND_DISPLAY for Linux Wayland native run")
        sock = Path(runtime_dir) / wayland_display
        if not sock.exists() or not stat.S_ISSOCK(sock.stat().st_mode):
            raise RuntimeError(f"Wayland display socket not found or not a socket: {sock}")
        env["XDG_RUNTIME_DIR"] = runtime_dir
        env["WAYLAND_DISPLAY"] = wayland_display
    return env


def native_vm_command(auto_bin, ui_tool_bin, project_dir: str = ".") -> list[str]:
    """Return the native VM launch command.

    Uses `auto run -r vm` by default; when AUTOUI_DIRECT_VM_TOOL=1 is set or
    `auto_bin` points to `auto-ui-tool`, launches `auto-ui-tool run-vm <project_dir>`.
    """
    auto_path = Path(auto_bin)
    if os.environ.get("AUTOUI_DIRECT_VM_TOOL") == "1" or auto_path.name.startswith("auto-ui-tool"):
        return [str(ui_tool_bin), "run-vm", project_dir]
    return [str(auto_bin), "run", "-r", "vm"]


def wayland_windows_for(pids: set[int]) -> list[dict]:
    """Linux Wayland window attribution via owned live auto-ui-tool processes."""
    result = []
    for pid in sorted(pids):
        comm_path = Path(f"/proc/{pid}/comm")
        stat_path = Path(f"/proc/{pid}/stat")
        if not comm_path.is_file() or not stat_path.is_file():
            continue
        try:
            state = stat_path.read_text(encoding="utf-8", errors="replace")
            rest = state[state.rfind(")") + 2 :].split()
            if rest and rest[0] == "Z":
                continue
            comm = comm_path.read_text(encoding="utf-8", errors="replace").strip()
            if "auto-ui-tool" in comm:
                result.append({"handle": f"wayland-pid:{pid}", "pid": pid, "title": comm})
        except OSError:
            continue
    return result


def close_native_window_linux(process, owned_pids: set[int]) -> None:
    """Close a Linux Wayland native session gracefully without X11 tools."""
    if process.poll() is not None:
        return
    for pid in sorted(owned_pids, reverse=True):
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
    try:
        process.wait(timeout=3.0)
    except subprocess.TimeoutExpired:
        for pid in sorted(owned_pids, reverse=True):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        process.wait(timeout=1.5)
