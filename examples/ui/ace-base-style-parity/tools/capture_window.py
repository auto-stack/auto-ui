"""PLAN-132: launch the ACE desktop window and capture its client area (real window, Win32 PrintWindow).

usage: capture_window.py <exe> --out <png> [--dark|--light] [--project <app.at> | --source <app.at>]
                        [--size WxH] [--hold-ms N] [--script S] [--method printwindow|grab]
Prints a JSON line with window/title/client rect/capture method/PIL size.
"""
import argparse, ctypes, json, os, subprocess, sys, time
from ctypes import wintypes
from PIL import Image

try:
    ctypes.WinDLL("user32", use_last_error=True).SetProcessDpiAwarenessContext(-4)
except Exception:
    try:
        ctypes.WinDLL("shcore").SetProcessDpiAwareness(2)
    except Exception:
        pass
user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
PW_CLIENTONLY = 1
PW_RENDERFULLCONTENT = 2


def find_hwnd(pid, timeout=150.0):
    found = []
    proc_pid = pid

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == proc_pid and user32.IsWindowVisible(hwnd):
            r = wintypes.RECT()
            user32.GetClientRect(hwnd, ctypes.byref(r))
            if r.right - r.left > 50 and r.bottom - r.top > 50:
                found.append(hwnd)
            return False
        return True

    deadline = time.time() + timeout
    while time.time() < deadline:
        found.clear()
        user32.EnumWindows(cb, 0)
        if found:
            return found[0]
        time.sleep(0.1)
    return None


def client_size(hwnd):
    """Physical client size: GetClientRect (virtualized for this process) x the
    window's own DPI scale. The Iced window is per-monitor DPI aware, so its
    logical size differs from its physical surface."""
    rect = wintypes.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(rect))
    dpi = user32.GetDpiForWindow(hwnd) or 96
    scale = dpi / 96.0
    return int(round((rect.right - rect.left) * scale)), int(round((rect.bottom - rect.top) * scale))


def printwindow(hwnd, w, h):
    hdc = user32.GetDC(hwnd)
    mem = gdi32.CreateCompatibleDC(hdc)
    bmp = gdi32.CreateCompatibleBitmap(hdc, w, h)
    gdi32.SelectObject(mem, bmp)
    ok = user32.PrintWindow(hwnd, mem, PW_CLIENTONLY | PW_RENDERFULLCONTENT)

    class BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG), ("biHeight", wintypes.LONG),
                    ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
                    ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", wintypes.LONG), ("biYPelsPerMeter", wintypes.LONG),
                    ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD)]

    bi = BITMAPINFOHEADER()
    bi.biSize = ctypes.sizeof(bi)
    bi.biWidth, bi.biHeight, bi.biPlanes, bi.biBitCount = w, -h, 1, 32
    buf = ctypes.create_string_buffer(w * h * 4)
    gdi32.GetDIBits(mem, bmp, 0, h, buf, ctypes.byref(bi), 0)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mem)
    user32.ReleaseDC(hwnd, hdc)
    return bool(ok), Image.frombuffer("RGBA", (w, h), buf, "raw", "BGRA", 0, 1).convert("RGB")


def grab(hwnd):
    pt = wintypes.POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(pt))
    w, h = client_size(hwnd)
    return True, ImageGrab((pt.x, pt.y, pt.x + w, pt.y + h))


def ImageGrab(box):
    from PIL import ImageGrab as IG
    return IG.grab(bbox=box, all_screens=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("exe")
    ap.add_argument("--out", required=True)
    ap.add_argument("--dark", action="store_true")
    ap.add_argument("--light", action="store_true")
    ap.add_argument("--project")
    ap.add_argument("--source")
    ap.add_argument("--size", default="1600x1100")
    ap.add_argument("--position", default="40,40")
    ap.add_argument("--hold-ms", type=int, default=9000)
    ap.add_argument("--script")
    ap.add_argument("--method", default="printwindow")
    ap.add_argument("--accent", default=None)
    ap.add_argument("--click-method", default="mouse", choices=["mouse", "post"])
    ap.add_argument("--key", action="append", default=[], help="virtual key code (decimal) to really press before capturing")
    ap.add_argument("--click", action="append", default=[], help="logical x,y client coords to really click before capturing")
    ap.add_argument("--hover", action="append", default=[], help="logical x,y client coords to really park the pointer on before capturing (no click)")
    ap.add_argument("--press", action="append", default=[], help="logical x,y client coords to really hold the pointer button down on while capturing")
    ap.add_argument("--wheel", action="append", default=[], help="notches:x,y — wheel notches (negative = down) at logical client x,y before capturing")
    ap.add_argument("--settle-ms", type=int, default=3500)
    ap.add_argument("--step", action="append", default=[],
                    help="ordered input: tap:x,y (one real click) | key:vk | park:x,y (move the pointer only) | pclick:x,y | pkey:vk (posted to the window) | wait:ms")
    ap.add_argument("--extra-env", action="append", default=[])
    a = ap.parse_args()
    env = dict(os.environ)
    env["AUTO_VM_WINDOW"] = a.size
    env["AUTO_VM_POSITION"] = a.position
    theme = "dark" if a.dark else "light" if a.light else None
    if theme:
        env["AUTO_UI_THEME"] = theme
    for kv in a.extra_env:
        k, _, v = kv.partition("=")
        env[k] = v
    a.out = os.path.abspath(a.out)
    evidence = a.out + ".evidence.json"
    args = [a.exe, "--evidence", evidence, "--instances", "1", "--hold-ms", str(a.hold_ms), "--min-frames", "1000000000"]
    if a.project:
        args += ["--project", a.project]
    if a.source:
        args += ["--source", a.source]
    if a.script:
        args += ["--script", a.script]
    if theme:
        args += ["--theme", theme]
    if a.accent:
        args += ["--accent", a.accent]
    started = time.time()
    proc = subprocess.Popen(args, env=env, cwd=os.path.dirname(a.exe))
    try:
        hwnd = find_hwnd(proc.pid)
        if not hwnd:
            print(json.dumps({"error": "window not found"}))
            sys.exit(3)
        w, h = client_size(hwnd)
        # wait until the client size is stable (same reading 5 polls apart), then settle
        samples = []
        last = None
        deadline = time.time() + 20
        while time.time() < deadline:
            w, h = client_size(hwnd)
            samples.append((w, h))
            if w == 0 and h == 0:
                break
            if last == (w, h) and len(samples) >= 5:
                break
            last = (w, h)
            time.sleep(0.2)
        time.sleep(a.settle_ms / 1000.0)
        w, h = client_size(hwnd)
        def raise_window(hwnd):
            # A process that does not own the foreground may not take it; attaching
            # to the foreground thread's input queue for the call lifts that rule.
            fg = user32.GetForegroundWindow()
            me = ctypes.windll.kernel32.GetCurrentThreadId()
            theirs = user32.GetWindowThreadProcessId(fg, None) if fg else 0
            user32.SetWindowPos(hwnd, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040)
            if theirs and theirs != me:
                user32.AttachThreadInput(me, theirs, True)
            user32.BringWindowToTop(hwnd)
            user32.SetForegroundWindow(hwnd)
            if theirs and theirs != me:
                user32.AttachThreadInput(me, theirs, False)
            return user32.GetForegroundWindow() == hwnd

        a.skipped = False
        if a.key:
            # A focus ring must not be a hover ring in disguise: park the pointer on
            # the page margin (no control there) before any key goes out.
            raise_window(hwnd)
            park = wintypes.POINT(2, 2)
            user32.ClientToScreen(hwnd, ctypes.byref(park))
            user32.SetCursorPos(park.x, park.y)
            time.sleep(0.4)
        for vk in a.key:
            # A key press is global too: only send it while our window is the foreground.
            if not raise_window(hwnd):
                print("key skipped: window not in the foreground", file=sys.stderr)
                a.skipped = True
                continue
            time.sleep(0.3)
            user32.keybd_event(int(vk), 0, 0, 0)
            user32.keybd_event(int(vk), 0, 2, 0)
            time.sleep(0.6)
        if a.click or a.hover or a.press or a.wheel:
            # real input lands on whatever is on top: raise our window first, and
            # let the window take the foreground before the first click arrives
            raise_window(hwnd)
            time.sleep(0.8)
            raise_window(hwnd)
            time.sleep(0.3)
        def real_click(hwnd, cx, cy, what):
            # A real click on a just-activated window: the first one is often
            # swallowed by the activation itself. Every scripted click is
            # therefore preceded by an activation click on the page corner
            # (2,2), where no control lives.
            for x_, y_ in ((2.0, 2.0), (float(cx), float(cy))):
                # This process is DPI unaware: client coordinates are logical
                # pixels for ClientToScreen and SetCursorPos alike (no scaling).
                pt = wintypes.POINT(int(x_), int(y_))
                user32.ClientToScreen(hwnd, ctypes.byref(pt))
                raise_window(hwnd)
                # Never send a global click onto another application: if the
                # window could not be raised, the point belongs to someone else.
                top = user32.WindowFromPoint(pt)
                if top != hwnd:
                    title = ctypes.create_unicode_buffer(256)
                    user32.GetWindowTextW(top, title, 256)
                    print(f"{what} skipped: window not raised (topmost is {title.value!r})", file=sys.stderr)
                    a.skipped = True
                    return
                user32.SetCursorPos(pt.x, pt.y)
                time.sleep(0.15)
                user32.mouse_event(0x0002, 0, 0, 0, 0)
                user32.mouse_event(0x0004, 0, 0, 0, 0)
                time.sleep(0.4)

        for spec in a.click:
            cx, cy = (float(v) for v in spec.split(","))
            print(f"click: client ({cx},{cy})", file=sys.stderr)
            if a.click_method == "post":
                # post mouse events straight to the window (client coords in the window's own DPI space)
                scale = (user32.GetDpiForWindow(hwnd) or 96) / 96.0
                px, py = int(cx * scale), int(cy * scale)
                lparam = (py << 16) | (px & 0xFFFF)
                user32.PostMessageW(hwnd, 0x0200, 0, lparam)
                user32.PostMessageW(hwnd, 0x0201, 1, lparam)
                time.sleep(0.08)
                user32.PostMessageW(hwnd, 0x0202, 0, lparam)
            else:
                real_click(hwnd, cx, cy, "click")
            time.sleep(0.8)
        for spec in a.hover:
            hx, hy = (float(v) for v in spec.split(","))
            hpt = wintypes.POINT(int(hx), int(hy))
            user32.ClientToScreen(hwnd, ctypes.byref(hpt))
            raise_window(hwnd)
            if user32.WindowFromPoint(hpt) != hwnd:
                print("hover skipped: window not raised", file=sys.stderr)
                a.skipped = True
                continue
            user32.SetCursorPos(hpt.x, hpt.y)
            time.sleep(0.6)
        # A press is held across the capture and released afterwards.
        held = None
        for spec in a.press:
            px_, py_ = (float(v) for v in spec.split(","))
            ppt = wintypes.POINT(int(px_), int(py_))
            user32.ClientToScreen(hwnd, ctypes.byref(ppt))
            raise_window(hwnd)
            if user32.WindowFromPoint(ppt) != hwnd:
                print("press skipped: window not raised", file=sys.stderr)
                a.skipped = True
                continue
            user32.SetCursorPos(ppt.x, ppt.y)
            time.sleep(0.2)
            user32.mouse_event(0x0002, 0, 0, 0, 0)
            held = True
            time.sleep(0.25)
        # A wheel event is global too: only send it while our window owns the point.
        for spec in a.wheel:
            notches, x_, y_ = spec.split(",")
            pt = wintypes.POINT(int(x_), int(y_))
            user32.ClientToScreen(hwnd, ctypes.byref(pt))
            raise_window(hwnd)
            if user32.WindowFromPoint(pt) != hwnd:
                print("wheel skipped: window not raised", file=sys.stderr)
                a.skipped = True
                continue
            user32.SetCursorPos(pt.x, pt.y)
            time.sleep(0.2)
            user32.mouse_event(0x0800, 0, 0, int(notches) * 120, 0)
            time.sleep(0.8)
        # PLAN-136: ordered real input for a multi-step flow (open a sheet, then
        # press Escape or click its close button). `--click` precedes every click
        # with an activation click on the page corner, which an open sheet's
        # overlay would swallow as a dismiss, so `tap` sends exactly one click.
        if a.step and not all(spec.startswith(("pclick:", "pkey:", "wait:")) for spec in a.step):
            raise_window(hwnd)
            time.sleep(0.8)
            raise_window(hwnd)
            time.sleep(0.3)
            # The first real click on a just-activated window is often swallowed
            # by the activation itself: open with one click on the page corner.
            corner = wintypes.POINT(2, 2)
            user32.ClientToScreen(hwnd, ctypes.byref(corner))
            if user32.WindowFromPoint(corner) == hwnd:
                user32.SetCursorPos(corner.x, corner.y)
                time.sleep(0.15)
                user32.mouse_event(0x0002, 0, 0, 0, 0)
                user32.mouse_event(0x0004, 0, 0, 0, 0)
                time.sleep(0.4)
        for spec in a.step:
            kind, _, value = spec.partition(":")
            if kind == "wait":
                time.sleep(int(value) / 1000.0)
                continue
            if kind == "key":
                raise_window(hwnd)
                time.sleep(0.3)
                if not raise_window(hwnd):
                    print("step key skipped: window not in the foreground", file=sys.stderr)
                    a.skipped = True
                    continue
                user32.keybd_event(int(value), 0, 0, 0)
                user32.keybd_event(int(value), 0, 2, 0)
                time.sleep(0.6)
                continue
            if kind == "park":
                # Move the pointer onto the page margin without clicking, so a
                # hover look does not pass for (or mask) a focus ring.
                hx, hy = (float(v) for v in value.split(","))
                hpt = wintypes.POINT(int(hx), int(hy))
                user32.ClientToScreen(hwnd, ctypes.byref(hpt))
                user32.SetCursorPos(hpt.x, hpt.y)
                time.sleep(0.6)
                continue
            if kind == "pkey":
                # A posted key goes straight to the window (no foreground needed).
                user32.PostMessageW(hwnd, 0x0100, int(value), 0)
                time.sleep(0.08)
                user32.PostMessageW(hwnd, 0x0101, int(value), 0)
                time.sleep(0.8)
                continue
            if kind == "pclick":
                # Posted mouse events in the window's own DPI space (see --click-method post).
                cx, cy = (float(v) for v in value.split(","))
                scale = (user32.GetDpiForWindow(hwnd) or 96) / 96.0
                px, py = int(cx * scale), int(cy * scale)
                lparam = (py << 16) | (px & 0xFFFF)
                user32.PostMessageW(hwnd, 0x0200, 0, lparam)
                user32.PostMessageW(hwnd, 0x0201, 1, lparam)
                time.sleep(0.08)
                user32.PostMessageW(hwnd, 0x0202, 0, lparam)
                time.sleep(0.8)
                continue
            if kind != "tap":
                print(f"unknown step {spec!r}", file=sys.stderr)
                a.skipped = True
                continue
            cx, cy = (float(v) for v in value.split(","))
            pt = wintypes.POINT(int(cx), int(cy))
            user32.ClientToScreen(hwnd, ctypes.byref(pt))
            raise_window(hwnd)
            top = user32.WindowFromPoint(pt)
            if top != hwnd:
                # Another window owns the foreground and SetForegroundWindow is
                # refused: float ours above everything instead, so the global
                # click lands on it (and activates it, which lets keys through).
                user32.SetWindowPos(hwnd, ctypes.c_void_p(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010)
                time.sleep(0.5)
                top = user32.WindowFromPoint(pt)
            if top != hwnd:
                title = ctypes.create_unicode_buffer(256)
                user32.GetWindowTextW(top, title, 256)
                print(f"step {spec} skipped: window not raised (topmost is {title.value!r})", file=sys.stderr)
                a.skipped = True
                continue
            user32.SetCursorPos(pt.x, pt.y)
            time.sleep(0.15)
            user32.mouse_event(0x0002, 0, 0, 0, 0)
            user32.mouse_event(0x0004, 0, 0, 0, 0)
            time.sleep(0.8)
        print("capture", hwnd, w, h, file=sys.stderr)
        ok, img = (printwindow(hwnd, w, h) if a.method == "printwindow" else grab(hwnd))
        if held:
            user32.mouse_event(0x0004, 0, 0, 0, 0)
        print("captured", ok, img.size, file=sys.stderr)
        title = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, title, 256)
        print(json.dumps({"out": a.out, "size": list(img.size), "client": [w, h], "method": a.method,
                          "ok": ok, "title": title.value, "pid": proc.pid,
                          "elapsed_s": round(time.time() - started, 3), "input_skipped": a.skipped}))
        black = img.convert("L").getextrema()[1] == 0
        if black:
            # The window was gone (hold deadline) before the capture: nothing to show.
            print("capture rejected: window closed before capture (black image)", file=sys.stderr)
            a.skipped = True
        if a.skipped:
            # An image taken without its input does not show the state it claims.
            sys.exit(4)
        img.save(a.out)
    finally:
        try:
            proc.wait(timeout=a.hold_ms / 1000.0 + 15)
        except subprocess.TimeoutExpired:
            proc.kill()
    # The example exits with 6 when it reaches its hold deadline (expected); the
    # capture itself decides success.
    sys.exit(0 if ok and img.size[0] > 0 else 1)


if __name__ == "__main__":
    sys.exit(main() or 0)
