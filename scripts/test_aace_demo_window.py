"""Exercise one original AutoUI demo through its own window, on AAV, AAC or AA2R.

Run once per build with --demo 003 --exe <path> --out <fresh directory>.
MCP drives the rendered controls. No OS-level input or existing user profile is used.
"""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
import time

from test_aace_app_window import Window, check, write_json


class DemoWindow(Window):
    def verify(self, event, arg=None, **expected):
        """Check the handler trace and wait for its state to reach the published tree."""
        index = len(self.steps)
        while True:
            self.remaining()
            if self.trace.is_file():
                rows = self.trace.read_bytes().split(b"\n")[:-1]
                if len(rows) > index:
                    break
            time.sleep(0.02)
        row = json.loads(rows[index])
        check(row["pid"] == self.process.pid, "foreign trace row")
        check((row["event"], row["arg"]) == (event, arg),
              f"expected {event}, got {row['event']} or unexpected payload")
        state = row["state"]
        check(not self.last or state.keys() == self.last.keys(), "incomplete model")
        check(state.get("password") is None, "password in event trace")
        for name, value in expected.items():
            check(state[name] == value, f"{event} {name}={state[name]!r}, expected {value!r}")
        # MCP state prints floats to two decimal places. Check converted values
        # directly in both rendered text inputs instead of matching float strings.
        self.rendered({k: v for k, v in expected.items() if not isinstance(v, float)})
        self.last = state
        self.steps.append(dict(event=event, arg=arg, checked=expected,
                               elapsed_ms=round((time.monotonic() - self.started) * 1000)))

    def snapshot(self):
        tree = self.call("snapshot", mode="rendered")
        check(tree.startswith("AURA Snapshot v2 (rendered)"), "expected rendered VTree")
        return tree

    def inputs(self):
        # Match whole placeholders. Searching by substring "0" also finds
        # the other field when its converted value contains a zero.
        fields = {}
        for element, body in re.findall(r"(?:input|textarea) #(vnode_\d+) \{([^}]*)\}", self.snapshot()):
            props = dict(re.findall(r'(placeholder|value): "([^"]*)"', body))
            label = props["placeholder"]
            check(label not in fields, f"duplicate placeholder {label}")
            fields[label] = (element, props["value"])
        return fields

    def enter(self, placeholder, field, value, **expected):
        element, _ = self.inputs()[placeholder]
        self.call("action", element_id=element, action="type_text", value=value)
        arg = None if field == "password" else value
        self.verify("__Input_" + field, arg, **expected)

    def printed(self, label, events):
        """Exercise every same-label button by identity, in document order."""
        ids = re.findall(r'button #(vnode_\d+) "' + re.escape(label) + '"', self.snapshot())
        check(len(ids) == len(events), f"{len(ids)} buttons with label {label!r}")
        for element, (event, message) in zip(ids, events):
            self.call("action", element_id=element, action="press")
            self.verify(event, theme_name="Auto", dark_mode=True)
            log = (self.out / "process.log").read_bytes()
            check(message.encode() in log, f"missing feedback for {event}")

    def editor_frame(self, name):
        """Check both lines on the actual dark contact form, including after Submit.

        Iced offscreen screenshots can lose editor glyphs while the presented
        frame still contains them. Keep both captures. The test uses the default
        1280 x 800 layout at the monitor's scale and targets only this HWND.
        """
        import numpy as np
        from PIL import Image
        from aace_perf_window import Client

        hwnd = self.api.window(self.process.pid)
        check(hwnd and self.api.owns(hwnd, self.process.pid), "missing demo window")
        width, height = self.api.size(hwnd)
        check(abs(width / height - 1.6) < 0.01, "contact test requires default desktop size")
        if not self.client:
            self.client = Client(self.graphics, hwnd, (width, height))
        while True:
            self.remaining()
            self.client.read()
            frame = self.client.image
            if frame is not None:
                # Two separate line boxes inside the editor, away from borders.
                counts = [int(np.count_nonzero(frame[
                    round(y0 * height / 800):round(y1 * height / 800),
                    round(685 * width / 1280):round(795 * width / 1280), 1] > 128))
                    for y0, y1 in ((365, 388), (388, 420))]
                # Do not reuse the draft frame for the submission. The receipt
                # contains a green confirmation line below the editor.
                box = frame[round(479*height/800):round(515*height/800),
                            round(693*width/1280):round(1010*width/1280)]
                receipt = np.count_nonzero((box[:, :, 1] > 150) & (box[:, :, 2] < 110)) > 30
                if min(counts) > 30 and receipt == (name == "receipt"):
                    break
            time.sleep(0.02)
        check(self.api.owns(hwnd, self.process.pid), "lost demo window")
        folder = self.out / "client"
        folder.mkdir(exist_ok=True)
        Image.frombytes("RGB", (width, height), frame.tobytes(),
                        "raw", "BGRX").save(folder / (name + ".png"), compress_level=1)
        write_json(folder / (name + ".json"),
                   dict(pid=self.process.pid, width=width, height=height, line_pixels=counts))

    def _close_window_linux_x11(self):
        from Xlib import X, display, protocol

        dpy = display.Display()
        try:
            net_client_list = dpy.intern_atom("_NET_CLIENT_LIST")
            net_wm_pid = dpy.intern_atom("_NET_WM_PID")
            wm_protocols = dpy.intern_atom("WM_PROTOCOLS")
            wm_delete = dpy.intern_atom("WM_DELETE_WINDOW")
            root = dpy.screen().root

            def find_owned():
                found = []
                seen = set()
                candidates = []
                prop = root.get_full_property(net_client_list, X.AnyPropertyType)
                if prop and prop.value:
                    candidates.extend(int(wid) for wid in prop.value)
                else:
                    def walk(win):
                        try:
                            for child in win.query_tree().children:
                                candidates.append(child.id)
                                walk(child)
                        except Exception:
                            pass
                    walk(root)
                for wid in candidates:
                    if wid in seen:
                        continue
                    seen.add(wid)
                    try:
                        win = dpy.create_resource_object("window", wid)
                        pid_prop = win.get_full_property(net_wm_pid, X.AnyPropertyType)
                        if not pid_prop or int(pid_prop.value[0]) != self.process.pid:
                            continue
                        attrs = win.get_attributes()
                        geom = win.get_geometry()
                        if attrs.map_state == X.IsViewable and geom.width > 100 and geom.height > 100:
                            found.append(win)
                    except Exception:
                        continue
                return found

            handles = []
            while not handles and self.process.poll() is None:
                handles = find_owned()
                if not handles:
                    time.sleep(min(0.02, self.remaining()))
            check(len(handles) == 1, f"expected one visible X11 window, found {len(handles)}")
            win, = handles
            pid_prop = win.get_full_property(net_wm_pid, X.AnyPropertyType)
            check(pid_prop and int(pid_prop.value[0]) == self.process.pid, "window changed")
            ev = protocol.event.ClientMessage(
                window=win,
                client_type=wm_protocols,
                data=(32, [wm_delete, X.CurrentTime, 0, 0, 0]),
            )
            win.send_event(ev, event_mask=X.NoEventMask)
            dpy.flush()
            dpy.sync()
        finally:
            dpy.close()
        code = self.process.wait(timeout=max(0.1, self.deadline + 1.2 - time.monotonic()))
        check(code == 0, f"unexpected window exit {code}")
        return code

    def close_window(self):
        """Request a normal close only on the visible window of this test PID."""
        if os.name != "nt":
            return self._close_window_linux_x11()
        import win32con
        import win32gui
        import win32process

        handles = []

        def owned(hwnd, _):
            if (win32gui.IsWindowVisible(hwnd)
                    and win32process.GetWindowThreadProcessId(hwnd)[1] == self.process.pid
                    and min(win32gui.GetClientRect(hwnd)[2:]) > 100):
                handles.append(hwnd)
            return True

        # Model Init may arrive before the first visible frame on a restored
        # profile. Keep the same scenario deadline and still require one HWND.
        while not handles and self.process.poll() is None:
            win32gui.EnumWindows(owned, None)
            if not handles:
                time.sleep(min(0.02, self.remaining()))
        check(len(handles) == 1, f"expected one visible window, found {len(handles)}")
        window, = handles
        check(win32process.GetWindowThreadProcessId(window)[1] == self.process.pid, "window changed")
        win32gui.PostMessage(window, win32con.WM_CLOSE, 0, 0)
        code = self.process.wait(timeout=max(0.1, self.deadline + 1.2 - time.monotonic()))
        check(code == 0, f"unexpected window exit {code}")
        return code

    def check_events(self):
        check(len(self.trace.read_bytes().splitlines()) == len(self.steps), "unexpected event")

    def extra_env(self):
        return {}

    def run(self, scenario):
        self.out.mkdir(parents=True)
        env = dict(os.environ, AUTOUI_MCP_PORT=str(self.port), AUTOUI_AACE_TRACE=str(self.trace),
                   AUTO_VM_STORAGE_FILE=str(getattr(self, "profile", self.out / "profile.json")))
        env.update(self.extra_env())
        env.pop("AUTO_VM_WINDOW", None)
        with (self.out / "process.log").open("wb") as log:
            self.process = subprocess.Popen([self.exe], cwd=self.out, env=env, stdout=log,
                                            stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        report = dict(scenario=scenario.__name__, pid=self.process.pid, steps=self.steps, passed=False)
        try:
            scenario(self)
            self.remaining()
            self.check_events()
            report["exit_code"] = self.close_window()
            report["passed"] = True
        except Exception as exc:
            report["error"] = f"{type(exc).__name__}: {exc}"
        finally:
            if self.process.poll() is None:
                self.process.terminate()
                # Error cleanup only. Successful cases always close through WM_CLOSE.
                try:
                    self.process.wait(timeout=max(0.1, self.started + 9.5 - time.monotonic()))
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    report["cleanup_timeout"] = True
            report["elapsed_ms"] = round((time.monotonic() - self.started) * 1000)
        return report


def hello(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=False)
    ui.capture("hello", "Hello, World!")


def themes(ui):
    auto = ui.capture("auto", "Auto", "Solarized", "切换明暗")
    ui.button("Solarized", "UseSolarized", theme_name="Solarized", dark_mode=False)
    light = ui.capture("solarized")
    check(auto != light, "identical Auto and Solarized screenshots")
    ui.button("切换明暗", "ToggleMode", theme_name="Solarized", dark_mode=True)
    check(light != ui.capture("dark"), "identical light and dark screenshots")
    ui.button("Auto", "UseAuto", theme_name="Auto", dark_mode=True)
    ui.button("切换明暗", "ToggleMode", theme_name="Auto", dark_mode=False)


def counter(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=False, count=0)
    ui.button("+", "__Click2", count=1)
    ui.key("ArrowUp", "Inc", count=2)
    ui.capture("increment", "Counter: 2")
    ui.button("-", "__Click0", count=1)
    ui.button("Reset", "__Click1", count=0)
    ui.key("ArrowDown", "Dec", count=-1)
    ui.key("Home", "Reset", count=0)
    themes(ui)


def converter(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=False, celsius=0.0, fahrenheit=32.0)
    ui.capture("start", "Temperature Converter", "Celsius (°C)", "Fahrenheit (°F)")
    # Keep intermediate input in the active editor without propagating it.
    for partial in ("-", "1e", "NaN"):
        ui.enter("0", "celsius", partial, celsius=0.0, fahrenheit=32.0)
        while True:
            fields = ui.inputs()
            if fields["0"][1] == partial and fields["32"][1] == "32":
                break
            time.sleep(min(0.02, ui.remaining()))
    for label, field, value, c, f in [
        ("0", "celsius", "100", 100.0, 212.0),
        ("32", "fahrenheit", "99", 37.22, 99.0),
        ("0", "celsius", "-40", -40.0, -40.0),
        ("32", "fahrenheit", "0", -17.78, 0.0),
        ("0", "celsius", "37.25", 37.25, 99.05),
    ]:
        ui.enter(label, field, value, celsius=c, fahrenheit=f)
        while True:
            fields = ui.inputs()
            if (float(fields["0"][1]), float(fields["32"][1])) == (c, f):
                break
            time.sleep(min(0.02, ui.remaining()))
    ui.capture("converted", "37.25", "99.05")


def profile(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=False, name="Jane Cooper", status="online")
    ui.capture("profile", "Jane Cooper", "Full Stack Developer", "Active",
               "Passionate about building", "Follow", "Message")


def login(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=False, email="", email_error="", password_error="")
    themes(ui)
    email, password = "Email is required", "Password is required"
    ui.button("Sign In", "Submit", email_error=email, password_error=password)
    ui.capture("required", email, password)
    ui.enter("you@example.com", "email", "demo@example.invalid",
             email="demo@example.invalid", email_error="", password_error=password)
    tree = ui.snapshot()
    check(email not in tree and password in tree, "wrong field error cleared")
    ui.enter("Enter your password", "password", "synthetic", email_error="", password_error="")
    ui.button("Sign In", "Submit", email_error="", password_error="")
    tree = ui.snapshot()
    check(email not in tree and password not in tree, "validation errors still displayed")


def hero(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=True, accent_color="indigo")
    ui.capture("hero", "Build Beautiful Apps", "Write once, run anywhere", "Get Started")
    ui.printed("Get Started", [("GetStarted", "Getting started!")])


def dashboard(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=False, target_progress=86)
    ui.capture("dashboard", "Dashboard", "Campaign Alerts", "123k", "14,582",
               "Avg. Order Value", "$128", "Sarah Johnson", "Emily Davis")


def pricing(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=True)
    ui.capture("pricing", "Pricing Plans", "Single Developer", "$39", "Team", "$99", "Enterprise")
    ui.printed("Buy Now", [("BuyPlan1", "Selected Plan: Single Developer"),
                           ("BuyPlan2", "Selected Plan: Team")])
    ui.printed("Contact Us", [("BuyPlan3", "Selected Plan: Enterprise")])


def articles(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=True)
    ui.capture("articles", "Blog Posts", "Sarah Chen", "Marcus Rodriguez", "Emma Thompson")
    ui.printed("Read more →", [(f"ReadArticle{i}", f"Reading article {i}") for i in range(1, 4)])


def contact(ui):
    ui.verify("Init", theme_name="Auto", dark_mode=True, submitted=False)
    ui.capture("contact", "What are your business hours?", "Do you offer phone support?",
               "How long does it take to get a response?", "Can I schedule a demo?")
    ui.enter("Your name", "name", "Demo", name="Demo")
    ui.enter("you@example.com", "email", "demo@example.invalid", email="demo@example.invalid")
    note = "Desktop test\n第二行"
    ui.enter("How can we help?", "message", note, message=note)
    # Exercise a rendered editor update independently from the subsequent
    # submission. A state snapshot alone cannot verify the multiline repaint.
    ui.capture("draft", note)
    ui.editor_frame("draft")
    ui.button("Send Message", "Submit", submitted=True, message=note)
    ui.capture("receipt", note, "Thank you! Your message has been sent.")
    ui.editor_frame("receipt")


DEMOS = {
    "001": hello, "002": counter, "003": converter, "004": profile, "005": login,
    "006": hero, "007": dashboard, "008": pricing, "009": articles, "010": contact,
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--demo", choices=DEMOS, required=True)
    parser.add_argument("--timeout", type=float, default=8)
    args = parser.parse_args()
    if not 0 < args.timeout <= 8:
        parser.error("timeout must be in (0, 8] seconds")
    exe = args.exe.resolve(strict=True)
    out = args.out.resolve()
    digest = sha256(exe.read_bytes()).hexdigest()
    if args.demo == "010":
        # One WinRT apartment, device and capture session for this entire window.
        import ctypes
        from aace_perf_window import Graphics, Win32
        api = Win32()
        old = api.dpi_context(ctypes.c_void_p(-4))
        graphics = Graphics()
        ui = DemoWindow(exe, out, args.timeout)
        ui.api, ui.graphics, ui.client = api, graphics, None
        try:
            report = ui.run(DEMOS[args.demo])
        finally:
            if ui.client:
                ui.client.close()
            graphics.close()
            if old:
                api.dpi_context(old)
    else:
        report = DemoWindow(exe, out, args.timeout).run(DEMOS[args.demo])
    report.update(executable=str(exe), sha256=digest, demo=args.demo)
    write_json(out / "report.json", report)
    print(args.demo, report["elapsed_ms"], report.get("error", "OK"), flush=True)
    return int(not report["passed"])


if __name__ == "__main__":
    raise SystemExit(main())
