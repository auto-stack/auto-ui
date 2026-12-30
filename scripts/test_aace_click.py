"""Explicit Windows input test for the original AutoUI counter.

Run scripts/test_aace_click.py --out NEW_DIR --live-input with either
--aav AAV --host HOST or --native EXE on an unlocked desktop with Pillow
installed. Use --widgets instead of --live-input for widget presses without cursor movement.
"""
import argparse
import ctypes
from ctypes import wintypes
from hashlib import sha256
import json
import http.client
import re
import socket
import os
from pathlib import Path
import subprocess
import sys
import time

from aace_ui_package import official_themes

UI = Path(__file__).resolve().parents[1]
SOURCE = UI / "examples/ui/002-counter/src/front/app.at"
# Button centres in logical pixels for the unmodified 002 layout.
POINTS = {"+": (173, 76), "-": (95, 76), "Reset": (134, 76),
          "Solarized": (123, 120), "Auto": (52, 120), "切换明暗": (205, 120)}
KEYS = {"ArrowUp": (0x26, "Inc"), "ArrowDown": (0x28, "Dec"), "Home": (0x24, "Reset")}
STEPS = [
    (None, 0, "Auto", False),
    ("+", 1, "Auto", False), ("+", 2, "Auto", False), ("-", 1, "Auto", False),
    ("Reset", 0, "Auto", False), ("-", -1, "Auto", False),
    ("ArrowUp", 0, "Auto", False), ("ArrowDown", -1, "Auto", False),
    ("Home", 0, "Auto", False), ("Solarized", 0, "Solarized", False),
    ("切换明暗", 0, "Solarized", True), ("Auto", 0, "Auto", True),
    ("切换明暗", 0, "Auto", False),
]


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def wait_for(proc, read, label, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        require(proc.poll() is None, f"driver exited while waiting for {label}")
        try:
            result = read()
            if result is not None:
                return result
        except (FileNotFoundError, UnicodeDecodeError, json.JSONDecodeError, IndexError):
            pass  # The driver can be in the middle of appending a record.
        time.sleep(0.015)
    raise RuntimeError(f"timeout waiting for {label}")


class WidgetActions:
    """Address actual visible buttons via the runtime's loopback test API."""
    def __init__(self):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.port = s.getsockname()[1]
        self.actions = []
        self.buttons = {}

    def call(self, method, **kwargs):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=1.5)
        try:
            payload = dict(jsonrpc="2.0", method="tools/call", id=1,
                           params=dict(name=method, arguments=kwargs))
            conn.request("POST", "/mcp", json.dumps(payload), {"Content-Type": "application/json"})
            reply = json.load(conn.getresponse())
        finally:
            conn.close()
        require("result" in reply, str(reply))
        result = reply["result"]
        text = result["content"][0]["text"]
        require(not result.get("isError"), text)
        return text

    def click(self, action):
        if not self.buttons:
            # Both demo views are static. Resolve button identities once from
            # the displayed window, then check every response and repaint.
            snapshot = self.call("autoui_snapshot")
            buttons = re.findall(r'button #(vnode_[0-9]+) "([^"]+)"', snapshot)
            require(len(buttons) == 6 and {name for _, name in buttons} == set(POINTS),
                    "unexpected live widget tree")
            self.buttons = {name: ident for ident, name in buttons}
        ident = self.buttons[action]
        response = self.call("autoui_action", element_id=ident, action="press")
        require("status: ok" in response, response)
        self.actions.append(dict(label=action, id=ident, response=response))


class Window:
    def __init__(self, proc, launched, activate=True):
        self.actions = None
        self.pid = launched["pid"]
        self.api = api = ctypes.WinDLL("user32", use_last_error=True)
        api.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
        api.WindowFromPoint.argtypes = [wintypes.POINT]
        api.WindowFromPoint.restype = api.GetForegroundWindow.restype = wintypes.HWND
        # Reuse the client-only PrintWindow capture used by the parity tests.
        sys.path.insert(0, str(UI / "examples/ui/ace-base-style-parity/tools"))
        import capture_window
        self.capture = capture_window.printwindow
        self.hwnd = wait_for(proc, lambda: capture_window.find_hwnd(self.pid, 0.1),
                             "visible AutoUI window")
        self.check()
        def ready():
            r = wintypes.RECT()
            if api.GetClientRect(self.hwnd, ctypes.byref(r)) and r.right >= 360 and r.bottom >= 210:
                return True
        wait_for(proc, ready, "initial window resize", 1.5)
        # The initial paint can finish before Windows grants input focus.
        # A test may activate its own new window, never click through another.
        if activate and api.GetForegroundWindow() != self.hwnd:
            api.SetForegroundWindow(self.hwnd)
            try:
                wait_for(proc, lambda: True if api.GetForegroundWindow() == self.hwnd else None,
                         "AutoUI focus", 1.5)
            except RuntimeError:
                self.check()
                api.PostMessageW(self.hwnd, 0x10, 0, 0)
                raise
        rect = wintypes.RECT()
        require(api.GetClientRect(self.hwnd, ctypes.byref(rect)), "no client bounds")
        self.size = rect.right, rect.bottom
        self.scale = rect.right / 360
        require(abs(rect.bottom - 210 * self.scale) <= 2, f"unexpected size {self.size}")

    def check(self):
        owner = wintypes.DWORD()
        self.api.GetWindowThreadProcessId(self.hwnd, ctypes.byref(owner))
        require(owner.value == self.pid and self.api.IsWindowVisible(self.hwnd),
                "AutoUI test window no longer present")

    def input(self, action, seq):
        self.check()
        api, hwnd = self.api, self.hwnd
        if self.actions and action not in KEYS:
            return self.actions.click(action)
        if not self.actions:
            require(api.GetForegroundWindow() == hwnd, "test window lost focus")
        if action in KEYS:
            vk, _ = KEYS[action]
            param = 1 | (api.MapVirtualKeyW(vk, 0) << 16) | (1 << 24)
            require(api.PostMessageW(hwnd, 0x100, vk, param) and
                    api.PostMessageW(hwnd, 0x101, vk, param | (3 << 30)), "key input failed")
            return
        old, cur = wintypes.POINT(), wintypes.POINT()
        pos = wintypes.POINT(*(round(v * self.scale) for v in POINTS[action]))
        require(api.GetCursorPos(ctypes.byref(old)) and api.ClientToScreen(hwnd, ctypes.byref(pos)),
                "cannot locate test window")
        require(api.WindowFromPoint(pos) == hwnd, "button covered by another window")
        require(not api.GetAsyncKeyState(1) & 0x8000, "mouse button already held")
        if seq == 1:
            self.saved = old, pos
        if seq != 2:
            require(api.SetCursorPos(pos.x, pos.y), "cannot position pointer")
        else:
            old, _ = self.saved
        try:
            time.sleep(0.05)
            self.check()
            require(api.GetCursorPos(ctypes.byref(cur)) and (cur.x, cur.y) == (pos.x, pos.y)
                    and api.WindowFromPoint(cur) == hwnd and api.GetForegroundWindow() == hwnd,
                    f"pointer or foreground window changed ({cur.x},{cur.y} vs {pos.x},{pos.y}, focus={api.GetForegroundWindow() == hwnd})")
            api.mouse_event(2, 0, 0, 0, 0)
            try:
                time.sleep(0.05)
            finally:
                api.mouse_event(4, 0, 0, 0, 0)
            time.sleep(0.09)
        finally:
            if seq != 1 and api.GetCursorPos(ctypes.byref(cur)) and (cur.x, cur.y) == (pos.x, pos.y):
                api.SetCursorPos(old.x, old.y)

    def capture_frame(self, background, previous):
        self.check()
        ok, image = self.capture(self.hwnd, *self.size)
        if not ok:
            return None
        color = image.getpixel((image.width - 5, image.height - 5))
        expected = bytes.fromhex(background.removeprefix("#"))
        if max(abs(a - b) for a, b in zip(color, expected)) > 2:
            return None
        # Only the counter text is inside this band. Verify pixel changes and
        # identical repeated states independently of the driver's text trace.
        header = image.crop((0, 0, image.width, round(53 * self.scale)))
        digest = sha256(header.tobytes()).hexdigest()
        if header.getcolors(1) is None and digest != previous:
            return image, digest
        return None


def verify(proc, window, out, backgrounds):
    trace = out / "frames.jsonl"
    results, hashes, previous = [], {}, None
    for seq, (action, count, theme, dark) in enumerate(STEPS):
        if action:
            if seq == 2:
                time.sleep(0.30)
            window.input(action, seq)
        frame = wait_for(proc, lambda: json.loads(trace.read_bytes().splitlines()[seq]),
                         f"frame {seq} after {action}")
        heading, row, themes = frame["view"]["children"]
        if not seq:
            events = {b["text"]: b["event"] for b in row["children"] + themes["children"]}
            require(set(events) == set(POINTS), f"unexpected buttons {events}")
            inline = {events[k] for k in ("+", "-", "Reset")}
            require(len(inline) == 3 and all(s.startswith("inline_") for s in inline),
                    "expected three distinct inline handlers")
            require([events[k] for k in ("Auto", "Solarized", "切换明暗")] ==
                    ["UseAuto", "UseSolarized", "ToggleMode"], "wrong theme actions")
            events.update({key: name for key, (_, name) in KEYS.items()})
        expected = f"Counter: {count}"
        require(frame["seq"] == seq and frame["event"] == events.get(action)
                and frame["texts"] == [expected] and heading["text"] == expected
                and frame["model"] == {"count": count, "theme_name": theme, "dark_mode": dark}
                and frame["theme"] == theme and frame["dark"] is dark,
                f"unexpected frame {seq} after {action}: {frame}")
        background = backgrounds[theme]["dark" if dark else "light"]
        image, digest = wait_for(proc, lambda: window.capture_frame(background, previous),
                                 f"updated screenshot {seq}")
        path = out / f"{seq:02d}.png"
        image.save(path)
        require(hashes.setdefault((theme, dark, count), digest) == digest,
                f"counter text changed for repeated state {seq}")
        previous = digest
        results.append(dict(seq=seq, input=action, event=frame["event"], text=expected,
                            theme=theme, dark=dark, screenshot=path.name, header_sha256=digest))
        print(seq, action, expected, theme, "dark" if dark else "light", flush=True)
    require(len(set(hashes.values())) == len(hashes), "distinct states share the same pixels")
    return results


def command(args, out):
    if args.native:
        return [args.native, "--evidence", out / "window.json", "--hold-ms", "0"]
    return [sys.executable, "-X", "utf8", "-B", UI / "scripts/aace_hello.py",
            "--lang", args.lang, "--source", args.source, "--aav", args.aav,
            "--host", args.host, "--out", out, "--hold-ms", "0"]


def run(args):
    out = args.out.resolve()
    require(not out.exists(), f"use a new directory for --out: {out}")
    package = official_themes()
    cmd = command(args, out)
    if args.native:
        out.mkdir(parents=True)
    env = dict(os.environ, ICED_BACKEND="tiny-skia", AUTO_VM_WINDOW="360x210")
    env.pop("AUTOUI_MCP_PORT", None)
    actions = WidgetActions() if args.widgets else None
    if actions:
        env["AUTOUI_MCP_PORT"] = str(actions.port)
    window = None
    if args.native:
        from aace_isolated import isolated
        session = isolated(cmd, out, {k: env[k] for k in ("ICED_BACKEND", "AUTO_VM_WINDOW", "AUTOUI_MCP_PORT")
                                      if k in env})
    else:
        session = subprocess.Popen(cmd, env=env)
    with session as proc:
        try:
            launch = wait_for(proc, lambda: json.loads((out / "launched.json").read_bytes()),
                              "driver launch record", 25)
            if args.native:
                require(launch["pid"] == proc.pid, "native window must belong to launched EXE")
            window = Window(proc, launch, activate=not actions)
            window.actions = actions
            steps = verify(proc, window, out, package["backgrounds"])
        finally:
            if window and hasattr(window, "saved"):
                old, pos = window.saved
                cur = wintypes.POINT()
                if window.api.GetCursorPos(ctypes.byref(cur)) and (cur.x, cur.y) == (pos.x, pos.y):
                    window.api.SetCursorPos(old.x, old.y)
            if window and proc.poll() is None:
                try:
                    window.check()
                    window.api.PostMessageW(window.hwnd, 0x10, 0, 0)  # WM_CLOSE
                except RuntimeError:
                    pass
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        require(proc.returncode == 0, f"driver exit {proc.returncode}")
    receipt = json.loads((out / "window.json").read_bytes())
    require(receipt["pid"] == window.pid and receipt["seq"] == len(steps) - 1
            and receipt["events"] == [step["event"] for step in steps[1:]]
            and not receipt["errors"], "unexpected final window receipt")
    report = dict(widget_actions=actions.actions if actions else [], pid=window.pid, client=window.size, steps=steps,
                  mode="native" if args.native else "aav", argv=list(map(str, cmd)),
                  theme_identity=package["identity_digest"])
    (out / "clicks.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                                    encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--widgets", action="store_true", help="click rendered widgets without moving the mouse")
    action.add_argument("--live-input", action="store_true",
                        help="allow cursor movement and clicks in the test window")
    parser.add_argument("--lang", type=Path, default=UI.parent / "auto-lang")
    parser.add_argument("--source", type=Path, default=SOURCE)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--aav", type=Path)
    mode.add_argument("--native", type=lambda s: Path(s).resolve())
    parser.add_argument("--host", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if bool(args.host) != bool(args.aav):
        parser.error("use --aav with --host, or --native alone")
    if sys.platform != "win32":
        parser.error("requires Windows")
    try:
        run(args)
    except (RuntimeError, OSError, ValueError, KeyError, ImportError) as exc:
        parser.exit(1, f"Counter test failed: {exc}\n")


if __name__ == "__main__":
    main()
