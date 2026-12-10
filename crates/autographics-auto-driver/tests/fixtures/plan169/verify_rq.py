"""Use the built Windows sample for direct, independent RQ and negative controls."""
import argparse
import ctypes as C
from ctypes import wintypes as W
import json
from pathlib import Path
import subprocess
import time
from uuid import uuid4

from PIL import Image, ImageChops
from verify_direct import USER32, capture, check, click, wait_until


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
    foreground = USER32.GetForegroundWindow()
    title = C.create_unicode_buffer(256)
    USER32.GetWindowTextW.argtypes = [W.HWND, W.LPWSTR, C.c_int]
    USER32.GetWindowTextW(foreground, title, len(title))
    raise RuntimeError(f"Could not focus AGE window, foreground is {title.value!r}")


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


def changed(before, after):
    return sum(p != (0, 0, 0) for p in ImageChops.difference(before, after).get_flattened_data())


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
            candidate = check(USER32.FindWindowW(None, TITLE))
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
                candidate = check(USER32.FindWindowW(None, TITLE))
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
        difference = ImageChops.difference(before, after)
        width, height = difference.size
        # T-01 same-binary repetitions observed 9 system-edge pixels here.
        outside_edge = changed(before.crop((0, 0, width, height - 12)),
                               after.crop((0, 0, width, height - 12)))
        outside_edge += changed(before.crop((3, height - 12, width, height)),
                                after.crop((3, height - 12, width, height)))
        system_edge = changed(before.crop((0, height - 12, 3, height)),
                              after.crop((0, height - 12, 3, height)))
        difference.save(rq / f"direct-rq-diff-{pose}.png")
        if outside_edge or system_edge > 9:
            raise AssertionError(f"pose {pose} pixel mismatch: {outside_edge} interior, {system_edge} system-edge")
        print(f"pose {pose}: matching commands, scene and client pixels ({system_edge} system-edge pixels)")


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