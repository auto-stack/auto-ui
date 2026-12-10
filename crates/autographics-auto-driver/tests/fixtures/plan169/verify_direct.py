"""Run the prepared PLAN-169 Windows AV reference through actual window input."""
import argparse
import ctypes as C
from ctypes import wintypes as W
import json
from pathlib import Path
import subprocess
import time

from PIL import ImageChops, ImageGrab


USER32 = C.WinDLL("user32", use_last_error=True)
USER32.SetProcessDpiAwarenessContext.argtypes = [W.HANDLE]
USER32.SetProcessDpiAwarenessContext(W.HANDLE(-4))

for name, args, result in (
    ("FindWindowW", [W.LPCWSTR, W.LPCWSTR], W.HWND),
    ("GetWindowThreadProcessId", [W.HWND, C.POINTER(W.DWORD)], W.DWORD),
    ("GetClientRect", [W.HWND, C.POINTER(W.RECT)], W.BOOL),
    ("ClientToScreen", [W.HWND, C.POINTER(W.POINT)], W.BOOL),
    ("GetCursorPos", [C.POINTER(W.POINT)], W.BOOL),
    ("SetCursorPos", [C.c_int, C.c_int], W.BOOL),
    ("SetForegroundWindow", [W.HWND], W.BOOL),
    ("GetForegroundWindow", [], W.HWND),
    ("WindowFromPoint", [W.POINT], W.HWND),
    ("PostMessageW", [W.HWND, W.UINT, W.WPARAM, W.LPARAM], W.BOOL),
):
    function = getattr(USER32, name)
    function.argtypes = args
    function.restype = result


class MouseInput(C.Structure):
    _fields_ = [
        ("x", W.LONG),
        ("y", W.LONG),
        ("data", W.DWORD),
        ("flags", W.DWORD),
        ("time", W.DWORD),
        ("extra", C.c_size_t),
    ]


class Input(C.Structure):
    _fields_ = [("kind", W.DWORD), ("mouse", MouseInput)]


USER32.SendInput.argtypes = [W.UINT, C.POINTER(Input), C.c_int]
USER32.SendInput.restype = W.UINT


def check(result):
    if not result:
        raise C.WinError(C.get_last_error())
    return result


def wait_until(worker, read, label):
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        value = read()
        if value:
            return value
        if worker.poll() is not None:
            raise RuntimeError(f"window process exited {worker.returncode} waiting for {label}")
        time.sleep(0.02)
    raise TimeoutError(label)


def client_box(window):
    rect = W.RECT()
    origin = W.POINT()
    check(USER32.GetClientRect(window, C.byref(rect)))
    check(USER32.ClientToScreen(window, C.byref(origin)))
    return origin.x, origin.y, origin.x + rect.right, origin.y + rect.bottom


def capture(window, path):
    image = ImageGrab.grab(bbox=client_box(window), all_screens=True).convert("RGB")
    image.save(path)
    return image


def click(window, state):
    x, y, width, height = state["button"]
    scale = state["scale"]
    left, top, _, _ = client_box(window)
    point = W.POINT(left + round((x + width / 2) * scale),
                    top + round((y + height / 2) * scale))
    USER32.SetForegroundWindow(window)
    if USER32.GetForegroundWindow() != window:
        raise RuntimeError("camera button is not in the focused reference window")
    send_left_click(window, point)


def send_left_click(window, point):
    original = W.POINT()
    check(USER32.GetCursorPos(C.byref(original)))
    check(USER32.SetCursorPos(point.x, point.y))
    try:
        if USER32.WindowFromPoint(point) != window:
            raise RuntimeError("click target is obscured or belongs to another window")
        for flag in (0x0002, 0x0004):
            event = Input(0, MouseInput(0, 0, 0, flag, 0, 0))
            check(USER32.SendInput(1, C.byref(event), C.sizeof(event)))
            time.sleep(0.06)
    finally:
        check(USER32.SetCursorPos(original.x, original.y))


def run(exe, source, output):
    start = time.perf_counter()
    output.mkdir(parents=True, exist_ok=False)
    with (output / "window.log").open("w") as log:
        worker = subprocess.Popen([exe, source, output], stdout=log, stderr=log)
        window = None
        try:
            def receipt(pose):
                path = output / f"pose-{pose}.json"
                return json.loads(path.read_text()) if path.is_file() else None

            a = wait_until(worker, lambda: receipt(0), "initial presented frame")
            window = check(USER32.FindWindowW(None, "AGE Camera Reference (PLAN-169)"))
            owner = W.DWORD()
            check(USER32.GetWindowThreadProcessId(window, C.byref(owner)))
            if owner.value != worker.pid or a["pid"] != worker.pid:
                window = None
                raise RuntimeError("reference window process mismatch")
            USER32.SetForegroundWindow(window)
            if USER32.GetForegroundWindow() != window:
                raise RuntimeError("could not focus the reference window")
            time.sleep(0.15)
            before = capture(window, output / "pose-0-window.png")
            click(window, a)
            b = wait_until(worker, lambda: receipt(1), "camera update presented frame")
            time.sleep(0.15)
            after = capture(window, output / "pose-1-window.png")
            x, y, width, height = a["scene"]
            region = tuple(round(v * a["scale"]) for v in (x, y, x + width, y + height))
            diff = ImageChops.difference(before.crop(region), after.crop(region))
            diff.save(output / "scene-difference.png")
            changed = sum(pixel != (0, 0, 0) for pixel in diff.get_flattened_data())
            if (a["dispatches"], b["dispatches"]) != (0, 1) or b["frame"] <= a["frame"]:
                raise AssertionError("expected exactly one Auto message and a newer presented frame")
            if a["scene_png_sha256"] == b["scene_png_sha256"] or changed < 100:
                raise AssertionError("camera move did not change the actual 3D client region")
        finally:
            if worker.poll() is None:
                if window is not None:
                    USER32.PostMessageW(window, 0x0010, 0, 0)
                try:
                    worker.wait(1.0)
                except subprocess.TimeoutExpired:
                    worker.terminate()
                    worker.wait(2.0)
        if worker.returncode != 0:
            raise RuntimeError(f"reference cleanup exit {worker.returncode}")
    summary = {"case": "T-01 direct", "presentation": [a["frame"], b["frame"]],
               "pose": [a["pose"], b["pose"]], "dispatches": b["dispatches"],
               "client_3d_changed_pixels": changed, "elapsed_seconds": time.perf_counter() - start}
    (output / "baseline.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps(summary))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    run(args.exe, args.source, args.output)