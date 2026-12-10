"""Use the built Windows sample for direct, independent RQ and negative controls."""
import argparse
import ctypes as C
from ctypes import wintypes as W
import json
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

from PIL import Image, ImageChops
from verify_direct import USER32, capture, check, click, client_box, send_left_click, wait_until


TITLE = "AGE Camera RenderQueue (PLAN-169)"


def read(path):
    return json.loads(path.read_text()) if path.is_file() else None


def verify_pid(window, pid):
    owner = W.DWORD()
    check(USER32.GetWindowThreadProcessId(window, C.byref(owner)))
    if owner.value != pid:
        raise RuntimeError(f"unexpected window owner: {owner.value}, wanted {pid}")


def focus(window):
    USER32.SetForegroundWindow(window)
    if USER32.GetForegroundWindow() == window:
        return
    # The legacy daemon can open its window behind the current foreground app.
    # Activate its non-client caption with native input before clicking the button.
    USER32.SetWindowPos.argtypes = [W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT]
    USER32.SetWindowPos.restype = W.BOOL
    USER32.GetWindowRect.argtypes = [W.HWND, C.POINTER(W.RECT)]
    USER32.GetWindowRect.restype = W.BOOL
    show_without_moving = 0x43  # SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE
    check(USER32.SetWindowPos(window, W.HWND(-1), 0, 0, 0, 0, show_without_moving))
    try:
        frame = W.RECT()
        check(USER32.GetWindowRect(window, C.byref(frame)))
        left, top, right, _ = client_box(window)
        if frame.top < top:
            caption = W.POINT((left + right) // 2, (frame.top + top) // 2)
            send_left_click(window, caption)
        if USER32.GetForegroundWindow() == window:
            return
    finally:
        check(USER32.SetWindowPos(window, W.HWND(-2), 0, 0, 0, 0, show_without_moving))
    raise RuntimeError(f"Could not focus AGE window, foreground is {window_title(USER32.GetForegroundWindow())!r}")


def window_title(window):
    title = C.create_unicode_buffer(256)
    USER32.GetWindowTextW.argtypes = [W.HWND, W.LPWSTR, C.c_int]
    USER32.GetWindowTextW(window, title, len(title))
    return title.value


def use_square_test_corners(window):
    if sys.getwindowsversion().build < 22000:
        return
    # Rounded DWM corners sample the desktop behind the client screenshot.
    # Change the chrome only on the independently owned, short-lived test window.
    set_attribute = C.WinDLL("dwmapi").DwmSetWindowAttribute
    set_attribute.argtypes = [W.HWND, W.DWORD, C.c_void_p, W.DWORD]
    set_attribute.restype = C.c_long
    dont_round = C.c_int(1)
    result = set_attribute(window, 33, C.byref(dont_round), C.sizeof(dont_round))
    if result != 0:
        raise RuntimeError(f"could not disable test-window DWM rounding: {result & 0xffffffff:#010x}")


def visible_windows(pid):
    enum_proc = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    USER32.EnumWindows.argtypes = [enum_proc, W.LPARAM]
    USER32.IsWindowVisible.argtypes = [W.HWND]
    USER32.IsWindowVisible.restype = W.BOOL
    found = []

    @enum_proc
    def collect(window, _):
        owner = W.DWORD()
        USER32.GetWindowThreadProcessId(window, C.byref(owner))
        if owner.value == pid and USER32.IsWindowVisible(window):
            found.append(window)
        return True

    check(USER32.EnumWindows(collect, 0))
    return found


def camera_window(worker):
    return wait_until(
        worker,
        lambda: next((h for h in visible_windows(worker.pid) if window_title(h) == TITLE), None),
        "visible camera window",
    )


def changed(before, after):
    return sum(p != (0, 0, 0) for p in ImageChops.difference(before, after).get_flattened_data())


def verify_dispatches(output, updated):
    expected = {"application-0.json"}
    if updated:
        expected.add("application-1.json")
    actual = {path.name for path in output.glob("application-*.json")}
    if actual != expected:
        raise AssertionError(f"unexpected AV dispatch history: {sorted(actual)}, wanted {sorted(expected)}")


def run(exe, source, output, mode, pipe=None):
    started = time.perf_counter()
    output.mkdir(parents=True, exist_ok=False)
    direct = mode == "direct"
    pipe = pipe or f"plan169-{uuid4().hex}"
    extra = [f"--{mode}"] if mode in ("drop-input", "hold-camera") else []
    window = None
    client = None
    with (output / "host.log").open("w") as host_log, (output / "client.log").open("w") as client_log:
        args = [exe, "direct", source, output] if direct else [exe, "host", pipe, output, *extra]
        host = subprocess.Popen(args, stdout=host_log, stderr=host_log)
        try:
            if not direct:
                client = subprocess.Popen([exe, "client", source, output, pipe],
                                          stdout=client_log, stderr=client_log)
            a = wait_until(host, lambda: read(output / "frame-0.json"), "initial AGE frame")
            owner = client if client is not None else host
            observed = wait_until(owner, lambda: read(output / "application-0.json"), "initial app state")
            candidate = camera_window(host)
            verify_pid(candidate, host.pid)
            window = candidate
            if observed["pid"] != owner.pid or a["pid"] != host.pid:
                raise AssertionError("unexpected app or GPU owner")
            if client is not None and visible_windows(client.pid):
                raise AssertionError("RQ application owns a visible window")
            if mode == "disconnect":
                client.terminate()
                client.wait(2)
                host.wait(3)
                window = None
            else:
                use_square_test_corners(window)
                focus(window)
                time.sleep(0.12)
                before = capture(window, output / "frame-0-window.png")
                click(window, a)
                if mode == "drop-input":
                    time.sleep(0.5)
                    if read(output / "application-1.json") or read(output / "frame-1.json"):
                        raise AssertionError("input loss control accidentally changed state")
                else:
                    b = wait_until(host, lambda: read(output / "frame-1.json"), "updated AGE frame")
                    state = wait_until(owner, lambda: read(output / "application-1.json"), "updated app state")
                    time.sleep(0.12)
                    after = capture(window, output / "frame-1-window.png")
                    x, y, w, h = a["scene"]
                    region = tuple(round(v * a["scale"]) for v in (x, y, x + w, y + h))
                    scene_changed = changed(before.crop(region), after.crop(region))
                    stable_mesh = (a["mesh_uploads"], b["mesh_uploads"]) == (1, 1)
                    if b["frame"] <= a["frame"] or state["pose"] != 1 or not stable_mesh:
                        raise AssertionError("expected one AV mutation, new presentation and one upload")
                    if mode == "hold-camera":
                        if b["scene_png_sha256"] != a["scene_png_sha256"] or scene_changed:
                            raise AssertionError("camera loss control unexpectedly rendered a new camera")
                    elif b["scene_png_sha256"] == a["scene_png_sha256"] or scene_changed < 100:
                        raise AssertionError("camera mutation failed to change the actual 3D client region")
                check(USER32.PostMessageW(window, 0x0010, 0, 0))
                host.wait(3)
                window = None
                if client is not None and client.wait(2) != 0:
                    raise RuntimeError(f"client close exit {client.returncode}")
            if host.returncode != 0 or read(output / "released.json") != {"targets": 0}:
                raise AssertionError("host failed to release all targets on exit")
            verify_dispatches(output, updated=mode not in ("disconnect", "drop-input"))
        finally:
            if host.poll() is None and window is not None:
                USER32.PostMessageW(window, 0x0010, 0, 0)
            for worker in (host, client):
                if worker is not None and worker.poll() is None:
                    try:
                        worker.wait(0.5)
                    except subprocess.TimeoutExpired:
                        worker.terminate()
                        worker.wait(2.0)
    result = {"mode": mode, "elapsed_seconds": time.perf_counter() - started,
              "host_pid": host.pid, "app_pid": client.pid if client else host.pid}
    if mode in ("direct", "rq", "hold-camera"):
        result["scene_changed_pixels"] = scene_changed
    (output / "result.json").write_text(json.dumps(result, indent=2))
    print(json.dumps(result))
    if result["elapsed_seconds"] > 10.0:
        raise AssertionError("single acceptance case exceeds 10 seconds including cleanup")


def legacy(exe, source, output, mode):
    start = time.perf_counter()
    output.mkdir(parents=True, exist_ok=False)
    pipe = f"plan169-old-{uuid4().hex}"
    with (output / "host.log").open("w") as host_log, (output / "client.log").open("w") as client_log:
        host = subprocess.Popen([exe, "legacy-host", pipe], stdout=host_log, stderr=host_log)
        client = subprocess.Popen([exe, "client" if mode == "reject-age" else "legacy-ui",
                                   source, output, pipe], stdout=client_log, stderr=client_log)
        window = None
        try:
            if mode == "reject-age":
                if client.wait(6) == 0:
                    raise AssertionError("old Iced host accepted an AGE-required session")
                diagnostic = (output / "client.log").read_text(encoding="utf-8")
                if "age/static-scene/1" not in diagnostic or visible_windows(client.pid):
                    raise AssertionError(f"missing required-capability rejection: {diagnostic}")
            else:
                log = output / "host.log"
                wait_until(host, lambda: "first frame" in log.read_text(encoding="utf-8"), "legacy UI frame")
                candidate = camera_window(host)
                verify_pid(candidate, host.pid)
                window = candidate
                focus(window)
                capture(window, output / "legacy-before.png")
                USER32.GetDpiForWindow.argtypes = [W.HWND]
                scale = USER32.GetDpiForWindow(window) / 96.0
                click(window, {"button": [16, 16, 116, 30], "scale": scale})
                state = wait_until(client, lambda: read(output / "application-1.json"), "legacy input dispatch")
                if state["pose"] != 1:
                    raise AssertionError("legacy UI click did not dispatch")
                check(USER32.PostMessageW(window, 0x0010, 0, 0))
                host.wait(3)
                window = None
                client.wait(2)
                verify_dispatches(output, updated=True)
        finally:
            if host.poll() is None and window is not None:
                USER32.PostMessageW(window, 0x0010, 0, 0)
            for worker in (client, host):
                if worker.poll() is None:
                    worker.terminate()
                    worker.wait(2)
    elapsed = time.perf_counter() - start
    print(json.dumps({"mode": mode, "elapsed_seconds": elapsed}))
    if elapsed > 10.0:
        raise AssertionError("legacy case took more than 10 seconds")


def compare(direct, rq):
    for pose in range(2):
        a = read(direct / f"frame-{pose}.json")
        b = read(rq / f"frame-{pose}.json")
        state_a = read(direct / f"application-{pose}.json")
        state_b = read(rq / f"application-{pose}.json")
        if state_a["pose"] != pose or state_b["pose"] != pose or state_a["camera"] != state_b["camera"]:
            raise AssertionError(f"AV camera state differs at pose {pose}")
        for key in ("command_sha256", "scene_png_sha256", "window_target_sha256", "scale"):
            if a[key] != b[key]:
                raise AssertionError(f"direct/RQ {key} differs at pose {pose}: {a[key]} vs {b[key]}")
        before = Image.open(direct / f"frame-{pose}-window.png").convert("RGB")
        after = Image.open(rq / f"frame-{pose}-window.png").convert("RGB")
        if before.size != after.size:
            raise AssertionError(f"pose {pose}: client sizes differ: {before.size} vs {after.size}")
        difference = ImageChops.difference(before, after)
        difference.save(rq / f"direct-rq-diff-{pose}.png")
        if difference.getbbox():
            raise AssertionError(f"pose {pose}: {changed(before, after)} client pixels differ")
        print(f"pose {pose}: matching commands, scene and exact client pixels")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    case = commands.add_parser("run")
    case.add_argument("exe", type=Path)
    case.add_argument("source", type=Path)
    case.add_argument("output", type=Path)
    case.add_argument("mode", choices=("direct", "rq", "drop-input", "hold-camera", "disconnect", "legacy-ui", "reject-age"))
    case.add_argument("--pipe")
    pair = commands.add_parser("compare")
    pair.add_argument("direct", type=Path)
    pair.add_argument("rq", type=Path)
    args = parser.parse_args()
    if args.command == "compare":
        compare(args.direct, args.rq)
    elif args.mode in ("legacy-ui", "reject-age"):
        legacy(args.exe, args.source, args.output, args.mode)
    else:
        run(args.exe, args.source, args.output, args.mode, args.pipe)
