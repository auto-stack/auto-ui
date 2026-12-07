#!/usr/bin/env python3
"""Exercise the DatePicker / DateRangePicker package (PLAN-128) in real native VM and Vue sessions.

Every case runs from a relocated copy of the example plus its package closure
(a second absolute root), drives ordinary controls only, and reads results back
from the application's own state panels.  Exit codes: 0 pass, 1 fail, 2 not_run.

  python verify_date_picker_and_date_range_picker.py --auto-bin <cli> --ui-tool-bin <tool> \
      --out-dir <native-proof> --backend native --prepare
  python verify_date_picker_and_date_range_picker.py ... --backend native --case single-commit
  python verify_date_picker_and_date_range_picker.py ... --backend vue --prepare
  python verify_date_picker_and_date_range_picker.py ... --backend vue --case single-commit \
      [--driver playwright|mcp --browser-mcp-config <config>]
"""
import argparse
from contextlib import contextmanager
from functools import partial
import hashlib
from http.server import ThreadingHTTPServer
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
from threading import Thread
import time
from datetime import date, timedelta

from verify_collection_view import BrowserMcp
from verify_data_table_view import QuietHttp
from verify_file_dialog import Session, free_port, owned_tree, processes, require, windows_for
from verify_pagination import bindable_port
from wayland_session import close_native_window_linux, native_vm_command, prepare_native_env

PLAN = "PLAN-128"
REVISION = 1
ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/date-picker"
NARROW = "examples/date-picker-narrow"
CALENDAR = "examples/ui/016-calendar"
INPUTS = {
    DEMO: ("packages/date-picker", "packages/themes"),
    NARROW: ("packages/date-picker", "packages/themes"),
    CALENDAR: ("packages/date-picker", "packages/themes", "examples/ui/stylekit"),
}
IGNORED = {"gen", "target", "node_modules", ".am", ".auto", "__pycache__", "tmp"}
PUA = "\uee03"
CASES = {
    "single-commit": DEMO, "single-invalid": DEMO, "single-keyboard": DEMO,
    "bounds": DEMO, "external": DEMO, "range-commit": DEMO, "negative": DEMO,
    "visual": NARROW, "visual-dark": NARROW, "exit": DEMO, "reopen": DEMO, "calendar": CALENDAR,
}
SINGLE = "YYYY-MM-DD"
START, END = "开始日期", "结束日期"
READBACK_SINGLE = "单日期读回："
READBACK_RANGE = "范围读回："
EVENTS = "事件："


def hash_file(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def files_under(root, inputs):
    for directory in inputs:
        for path in sorted((root / directory).rglob("*")):
            if path.is_file() and not (set(path.relative_to(root).parts) & IGNORED):
                yield path


def file_hashes(root, inputs):
    return {path.relative_to(root).as_posix(): hash_file(path) for path in files_under(root, inputs)}


def generated_app(args):
    return args.out_dir / "source" / CASES[args.case] / "gen/front/vue"


def preparation_identity(args):
    app = CASES[args.case]
    inputs = (app, *INPUTS[app])
    source = file_hashes(ROOT, inputs) if app != NARROW else file_hashes(args.out_dir / "source", inputs)
    assert source == file_hashes(args.out_dir / "source", inputs), "missing or stale relocated sources"
    identity = {
        "source": source,
        "tools": {str(path): hash_file(path) for path in (args.auto_bin, args.ui_tool_bin)},
        "app": app,
        "backend": args.backend,
    }
    if args.backend == "vue":
        assert (generated_app(args) / "dist/index.html").is_file(), "prepare the Vue bundle"
        identity["bundle"] = file_hashes(generated_app(args), ("dist",))
    return identity


def prepare(args):
    """Relocate the example + package closure to a second absolute root (AC-01/V-04)."""
    app = CASES[args.case]
    for path in (DEMO, *INPUTS[DEMO]):
        shutil.copytree(ROOT / path, args.out_dir / "source" / path, dirs_exist_ok=True,
                        ignore=shutil.ignore_patterns(*IGNORED))
    if app == NARROW:
        shutil.copytree(args.out_dir / "source" / DEMO, args.out_dir / "source" / NARROW,
                        dirs_exist_ok=True, ignore=shutil.ignore_patterns(*IGNORED))
        pac = args.out_dir / "source" / NARROW / "pac.at"
        pac.write_text(pac.read_text(encoding="utf-8").replace('window: "480x680"', 'window: "420x560"'),
                       encoding="utf-8")
        assert 'window: "420x560"' in pac.read_text(encoding="utf-8")
    for path in (app, *INPUTS[app]):
        if path != NARROW:
            shutil.copytree(ROOT / path, args.out_dir / "source" / path, dirs_exist_ok=True,
                            ignore=shutil.ignore_patterns(*IGNORED))
    commands = []
    if args.backend == "vue":
        pnpm = shutil.which("pnpm")
        if not pnpm:
            raise ValueError("Vue preparation requires pnpm")
        project = generated_app(args)
        commands = [
            ([str(args.auto_bin), "gen", "-p"], project.parents[2]),
            ([pnpm, "install", "--prefer-offline"], project),
            ([pnpm, "exec", "vite", "build", "--mode", "development", "--minify", "false"], project),
        ]
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
        with (args.out_dir / "prepare.log").open("wb") as log:
            for command, cwd in commands:
                subprocess.run(command, cwd=cwd, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    receipt = {"identity": preparation_identity(args),
               "commands": [{"argv": argv, "cwd": str(cwd)} for argv, cwd in commands]}
    (args.out_dir / "prepared.json").write_text(json.dumps(receipt, indent=2), encoding="utf-8")


class Native(Session):
    def __init__(self, args, report, index):
        self.out = args.out_dir
        self.index = index
        self.trace = []
        self.port = bindable_port(free_port())
        self.log = (self.out / f"native-{index}.log").open("wb")
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin), AUTOUI_MCP_PORT=str(self.port),
                   AUTO_VM_STORAGE_FILE=str(self.out / f"vm-storage-{index}.json"))
        env.pop("AUTOUI_TEST_FIXTURES", None)
        prepare_native_env(env)
        self.command = native_vm_command(args.auto_bin, args.ui_tool_bin)
        self.process = subprocess.Popen(self.command, cwd=self.out / "source" / CASES[args.case],
                                        env=env, stdout=self.log, stderr=subprocess.STDOUT,
                                        creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
        self.owned = {self.process.pid}
        try:
            deadline = time.monotonic() + 4
            listener = None
            while time.monotonic() < deadline:
                startup = Path(self.log.name).read_text(encoding="utf-8", errors="replace")
                listener = re.search(r"AutoUI MCP: listening on http://127\.0\.0\.1:(\d+)", startup)
                if listener:
                    self.port = int(listener[1])
                    break
                require(self.process.poll() is None, "native CLI exited during launch")
                time.sleep(.04)
            require(listener, "native MCP listener did not start")
            marker = "Selected:" if CASES[args.case] == CALENDAR else READBACK_SINGLE
            self.wait(lambda tree: marker in tree, timeout=3)
            self.owned |= set(owned_tree(self.process.pid))
            self.windows = windows_for(self.owned)
            require(len(self.windows) == 1, f"expected a single owned window: {self.windows}")
        except BaseException:
            self.cleanup_failure()
            raise
        report["sessions"].append({"command": self.command, "pid": self.process.pid,
                                   "windows": self.windows, "mcp_port": self.port})

    def buttons(self, label):
        pattern = re.compile(r'button #((?:vnode|aura)_\d+) "([^"\n]*)" \{([^}]*)\}')
        found = []
        for match in pattern.finditer(self.snapshot()):
            visible, _, title = match[2].partition(PUA)
            visible = visible.rsplit("\uee02", 1)[-1]
            if visible == label or (not visible and title == label):
                found.append((match[1], "disabled: true" in match[3]))
        return found

    def button(self, label, nth=0):
        deadline = time.monotonic() + 1.8
        while time.monotonic() < deadline:
            enabled = [node for node, disabled in self.buttons(label) if not disabled]
            if len(enabled) > nth:
                return enabled[nth]
            time.sleep(.045)
        raise AssertionError(f"missing enabled native button {label!r} #{nth}")

    def press(self, label, nth=0):
        self.call("autoui_action", element_id=self.button(label, nth), action="press")

    def key(self, key, **_):
        # One painted frame between synthetic strokes is enough for the grid's
        # scoped keys; the shared helper's wider margin is for focus-changing
        # native widgets and would push the keyboard case past the 10 s gate.
        time.sleep(.06)
        self.call("autoui_keyboard", key=key)
        time.sleep(.06)

    def day(self, date, nth=0):
        deadline = time.monotonic() + 1.8
        pattern = re.compile(r'button #((?:vnode|aura)_\d+) "[^"\n]*' + PUA + re.escape(date) + r'"(?: \[[^\n]*\])? \{([^}]*)\}')
        while time.monotonic() < deadline:
            enabled = [m[1] for m in pattern.finditer(self.snapshot()) if "disabled: true" not in m[2]]
            if len(enabled) > nth:
                return enabled[nth]
            time.sleep(.045)
        raise AssertionError(f"missing enabled native day {date}")

    def pick(self, date, nth=0):
        self.call("autoui_action", element_id=self.day(date, nth), action="press")

    def day_disabled(self, date):
        pattern = re.compile(r'button #((?:vnode|aura)_\d+) "[^"\n]*' + PUA + re.escape(date) + r'"(?: \[[^\n]*\])? \{([^}]*)\}')
        found = [(m[1], "disabled: true" in m[2]) for m in pattern.finditer(self.snapshot())]
        require(found and all(disabled for _, disabled in found), f"native day {date} is not disabled: {found}")
        return found[0][0]

    def type(self, placeholder, value):
        self.input(placeholder, value)

    def value(self, placeholder):
        match = re.search(r'input #(?:vnode|aura)_\d+ \{[^}]*placeholder: "' + re.escape(placeholder)
                          + r'"\s+value: "([^"]*)"', self.snapshot())
        require(match, f"missing live native input {placeholder!r}")
        return match[1]

    def input_disabled(self, placeholder):
        match = re.search(r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "' + re.escape(placeholder) + r'"[^}]*\}',
                          self.snapshot())
        require(match, f"missing live native input {placeholder!r}")
        _, reply = self.call("autoui_action", allow_error=True, element_id=match[1], action="type_text", value="2024-01-01")
        return bool(reply) and "status: ok" not in reply

    def enter(self, placeholder):
        # The input's own submit action (onenter) targets exactly this field; the
        # synthetic keyboard tool would route Enter to whichever input is focused.
        match = re.search(r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "' + re.escape(placeholder) + r'"', self.snapshot())
        require(match, f"missing live native input {placeholder!r}")
        self.call("autoui_action", element_id=match[1], action="submit")

    def seen(self, marker, timeout=2):
        self.wait(lambda tree: marker in tree, timeout=timeout)

    def missing(self, marker):
        return marker not in self.snapshot()

    def stale(self, element):
        error, reply = self.call("autoui_action", allow_error=True, element_id=element, action="press")
        require(error, f"stale element {element} accepted a press")

    def grid_titles(self):
        return re.findall(r'button #(?:vnode|aura)_\d+ "\d+' + PUA + r'(\d{4}-\d{2}-\d{2})"', self.snapshot())

    def capture(self, name):
        self.screenshot(Path(name).stem)

    def close(self, check_refusal=False):
        try:
            if "退出示例" in self.snapshot():
                self.press("退出示例")
            else:
                self.close_window()
        except (http.client.RemoteDisconnected, ConnectionResetError):
            pass
        require(self.process.wait(timeout=4) == 0, "normal native shutdown failed")
        remaining = self.owned & processes().keys()
        require(not remaining, f"owned native processes survived: {sorted(remaining)}")
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", self.port))
        if check_refusal:
            connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)
            try:
                connection.request("POST", "/mcp", body=json.dumps({"jsonrpc": "2.0", "id": 1,
                    "method": "tools/call", "params": {"name": "autoui_snapshot", "arguments": {}}}),
                    headers={"Content-Type": "application/json"})
                raise AssertionError("the retired MCP port accepted a connection")
            except ConnectionRefusedError:
                self.trace.append({"closed_mcp": "connection refused", "port": self.port})
            finally:
                connection.close()
        self.trace.append({"exit_code": 0, "port_rebound": self.port, "remaining_owned_processes": []})
        self.save()
        self.log.close()

    def close_window(self):
        import ctypes
        window = self.windows[0]
        handle = window["handle"]
        if os.name == "nt":
            user = ctypes.windll.user32
            user.GetWindowThreadProcessId.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulong)]
            user.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
            owner = ctypes.c_ulong()
            user.GetWindowThreadProcessId(handle, ctypes.byref(owner))
            require(owner.value == window["pid"], "the native window changed ownership")
            require(user.PostMessageW(handle, 0x0010, 0, 0), "could not close the owned VM window")
        else:
            close_native_window_linux(self.process, self.owned)


class Vue:
    def __init__(self, page=None, browser=None, tool_schemas=None, output_dir=None):
        self.page = page
        self.browser = browser
        self.tool_schemas = tool_schemas or {}
        self.output_dir = output_dir
        self.last_snapshot = ""

    def remember_snapshot(self, result):
        self.last_snapshot = ""
        snapshot_file = re.search(r"\[Snapshot\]\(([^)]+)\)", result)
        if snapshot_file:
            path = (self.output_dir / snapshot_file[1]).resolve()
            if path.is_relative_to(self.output_dir) and path.is_file():
                self.last_snapshot = path.read_text(encoding="utf-8")
        elif "### Snapshot" in result:
            self.last_snapshot = result

    def snapshot(self):
        if self.page:
            return self.page.locator("body").inner_text(timeout=1500)
        if not self.last_snapshot:
            self.remember_snapshot(self.browser.call("browser_snapshot"))
            require(self.last_snapshot, "browser MCP returned no readable snapshot")
        return self.last_snapshot

    def press(self, label, nth=0):
        if self.page:
            self.page.get_by_role("button", name=label, exact=True).nth(nth).click(timeout=1500)
            return
        from verify_collection_view import browser_button
        self.last_snapshot = ""
        element = browser_button(self.snapshot(), label, nth)
        if "target" in self.tool_schemas["browser_click"]:
            result = self.browser.call("browser_click", target=element)
        else:
            result = self.browser.call("browser_click", element=label, ref=element)
        self.remember_snapshot(result)

    def pick(self, date, nth=0):
        if self.page:
            self.page.locator(f'button[title="{date}"]').nth(nth).click(timeout=1500)
            return
        self.press(date)

    def day_disabled(self, date):
        if self.page:
            locator = self.page.locator(f'button[title="{date}"]')
            require(locator.count() > 0 and all(locator.nth(i).is_disabled() for i in range(locator.count())),
                    f"browser day {date} is not disabled")
            return
        require(re.search(r'button "' + re.escape(date) + r'".*\[disabled\]', self.snapshot()), f"browser day {date} is not disabled")

    def type(self, placeholder, value):
        if self.page:
            self.page.get_by_placeholder(placeholder).fill(value, timeout=1500)
            return
        self.browser.call("browser_type", element=placeholder, ref=placeholder, text=value)

    def value(self, placeholder):
        if self.page:
            return self.page.get_by_placeholder(placeholder).input_value(timeout=1500)
        return re.search(re.escape(placeholder) + r'[^\n]*value="([^"]*)"', self.snapshot())[1]

    def input_disabled(self, placeholder):
        if self.page:
            return self.page.get_by_placeholder(placeholder).is_disabled()
        return bool(re.search(re.escape(placeholder) + r'[^\n]*\[disabled\]', self.snapshot()))

    def enter(self, placeholder):
        if self.page:
            self.page.get_by_placeholder(placeholder).press("Enter", timeout=1500)
            return
        self.browser.call("browser_press_key", key="Enter")

    def key(self, key, **_):
        if self.page:
            self.page.keyboard.press(key)
        else:
            self.remember_snapshot(self.browser.call("browser_press_key", key=key))

    def seen(self, marker, timeout=2):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if marker in (self.snapshot() if self.page else self.browser.evaluate("() => document.body.innerText")):
                return
            time.sleep(.04)
        raise AssertionError(f"browser state timeout: {marker!r}")

    def missing(self, marker):
        return marker not in (self.snapshot() if self.page else self.browser.evaluate("() => document.body.innerText"))

    def grid_titles(self):
        if self.page:
            return self.page.locator("button[title]").evaluate_all("nodes => nodes.map(n => n.title).filter(t => /^\\d{4}-\\d{2}-\\d{2}$/.test(t))")
        return re.findall(r'button "[^"]*' + PUA + r'(\d{4}-\d{2}-\d{2})"', self.snapshot())

    def stale(self, element):
        # Disabled browser controls refuse clicks by construction (asserted through
        # `day_disabled` / `apply_disabled`); there is no stale-id channel to probe.
        return None

    def capture(self, name):
        if self.page:
            self.page.screenshot(path=name, timeout=2200)
        else:
            self.browser.call("browser_take_screenshot", type="png", filename=Path(name).name)


@contextmanager
def browser_site(args):
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHttp, directory=generated_app(args) / "dist")) as server:
        port = server.server_port
        runner = Thread(target=server.serve_forever, kwargs={"poll_interval": .04}, daemon=True)
        runner.start()
        try:
            yield f"http://127.0.0.1:{port}", port
        finally:
            server.shutdown()
            runner.join(timeout=1)
    with socket.socket() as port_probe:
        port_probe.settimeout(.5)
        require(port_probe.connect_ex(("127.0.0.1", port)) != 0, "Vue service did not release its port")


@contextmanager
def vue_session(args, report, url, index):
    if args.driver == "playwright":
        from playwright.sync_api import sync_playwright
        with sync_playwright() as engine:
            browser = engine.chromium.launch()
            try:
                narrow = args.case in ("visual", "visual-dark")
                page = browser.new_page(viewport={"width": 420 if narrow else 480, "height": 560 if narrow else 680})
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.goto(url, timeout=4500)
                report["sessions"].append({"command": "Playwright Chromium", "url": url, "version": browser.version,
                                           "viewport": [420, 560] if narrow else [480, 680]})
                yield Vue(page=page)
                require(not errors, errors)
            finally:
                browser.close()
        return
    with (args.out_dir / f"browser-mcp-{index}.log").open("w", encoding="utf-8") as log:
        config = json.loads(args.browser_mcp_config.read_text(encoding="utf-8-sig"))
        browser = BrowserMcp(config, log, args.out_dir)
        session = {"command": config["command"], "url": url, "pid": browser.process.pid}
        report["sessions"].append(session)
        try:
            init = browser.request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                "clientInfo": {"name": "date-picker-product", "version": "1"}})
            session["provider"] = init.get("serverInfo")
            browser.write({"method": "notifications/initialized"})
            browser.call("browser_resize", width=420 if args.case in ("visual", "visual-dark") else 480, height=560 if args.case in ("visual", "visual-dark") else 680)
            browser.call("browser_navigate", url=url)
            tools = browser.request("tools/list", {})["tools"]
            schemas = {tool["name"]: tool["inputSchema"].get("properties", {}) for tool in tools}
            yield Vue(browser=browser, tool_schemas=schemas, output_dir=args.out_dir)
            if "browser_close" in schemas:
                browser.call("browser_close", reply_timeout=2.5)
        finally:
            browser.close()
        require(browser.process.returncode == 0, "browser MCP provider did not exit normally")


def shift(iso, days):
    return (date.fromisoformat(iso) + timedelta(days=days)).isoformat()


def delta(later, earlier):
    return (date.fromisoformat(later) - date.fromisoformat(earlier)).days


def counts(session):
    """(single events, range events) from the application readback panel."""
    body = session.snapshot()
    match = re.search(r"事件：单 (\d+) / 范 (\d+)", body)
    require(match, f"missing application counters: {body[-600:]}")
    return int(match[1]), int(match[2])


def apply_disabled(session, nth=0):
    """A confirm button that is present but disabled (invalid draft / configuration error)."""
    if isinstance(session, Native):
        found = session.buttons("应用")
        require(len(found) > nth and found[nth][1], f"apply must be disabled, got {found}")
        return found[nth][0]
    button = session.page.get_by_role("button", name="应用", exact=True).nth(nth if nth >= 0 else -1)
    require(button.count() > 0 and button.is_disabled(), "browser apply must be disabled")
    return None


def eventually(predicate, what, timeout=2.5):
    """Poll an application readback until it holds (the component syncs on a 50 ms tick)."""
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(.04)
    raise AssertionError(f"readback did not settle: {what}")


def settle(session, placeholder, seconds=.3):
    """Wait until the draft stops changing (queued probe keys drain first)."""
    last, stable_since = session.value(placeholder), time.monotonic()
    while time.monotonic() - stable_since < seconds:
        time.sleep(.05)
        current = session.value(placeholder)
        if current != last:
            last, stable_since = current, time.monotonic()
    return last


def focus_grid(session, placeholder):
    """Tab until a day button owns the keyboard, proven by an arrow moving the draft.

    The probing arrows that are sent before a day button holds focus are queued
    by the native keyboard tool and drain once focus lands, so the caller must
    `settle` before asserting on further keys."""
    before = session.value(placeholder)
    for _ in range(70):
        session.key("Tab")
        session.key("ArrowRight")
        if session.value(placeholder) != before:
            return settle(session, placeholder)
    raise AssertionError("no day button received keyboard focus through Tab")


def open_single(session):
    session.press("打开日历", 0)
    session.seen("2024年2月")
    titles = session.grid_titles()
    require(titles[:1] == ["2024-01-28"] and titles[-1:] == ["2024-03-09"] and len(titles) == 42,
            f"February 2024 grid projection differs: {titles[:2]}…{titles[-1:]} n={len(titles)}")


def run_case(args, session, evidence):
    if args.case == "single-commit":
        require(counts(session) == (0, 0), "fresh counters")
        session.seen(READBACK_SINGLE + "2024-02-29")
        open_single(session)
        session.pick("2024-02-15")
        require(session.value(SINGLE) == "2024-02-15", "day click must draft")
        require(counts(session) == (0, 0), "a day click must not write business state")
        session.press("应用", 0)
        session.seen(READBACK_SINGLE + "2024-02-15")
        session.seen("事件：单 1 / 范 0")
        session.press("应用", 0)
        time.sleep(.25)
        require(counts(session) == (1, 0), "confirming the held value must stay silent")
        session.pick("2024-02-20")
        session.press("取消", 0)
        require(session.value(SINGLE) == "2024-02-15" and session.missing("2024年2月"), "cancel must restore and close")
        session.press("打开日历", 0)
        session.seen("2024年2月")
        session.press("清除", 0)
        session.seen("事件：单 2 / 范 0")
        require(session.value(SINGLE) == "" and READBACK_SINGLE + "2024-02-15" not in session.snapshot(), "clear must empty both ends")
    elif args.case == "single-invalid":
        open_single(session)
        session.type(SINGLE, "2023-02-29")
        session.seen("请输入有效日期（YYYY-MM-DD）")
        apply_disabled(session, 0)
        require(counts(session) == (0, 0), "a non-existent date must never commit")
        require(READBACK_SINGLE + "2024-02-29" in session.snapshot(), "errors keep the held value")
        session.type(SINGLE, "2000-02-29")
        session.enter(SINGLE)
        session.seen(READBACK_SINGLE + "2000-02-29")
        session.seen("事件：单 1 / 范 0")
        session.type(SINGLE, "1900-02-29")
        session.enter(SINGLE)
        time.sleep(.2)
        require(counts(session) == (1, 0), "1900-02-29 must not commit through Enter")
        evidence["errors"] = ["2023-02-29", "1900-02-29 rejected; 2000-02-29 committed through Enter"]
    elif args.case == "single-keyboard":
        open_single(session)
        first = focus_grid(session, SINGLE)
        session.key("ArrowDown")
        down = settle(session, SINGLE, .3)
        require(delta(down, first) == 7, f"ArrowDown must move one week: {first} -> {down}")
        session.key("ArrowLeft")
        left = settle(session, SINGLE, .3)
        require(delta(left, down) == -1, f"ArrowLeft must move one day: {down} -> {left}")
        session.key("ArrowUp")
        up = settle(session, SINGLE, .3)
        require(delta(up, left) == -7, f"ArrowUp must move one week: {left} -> {up}")
        session.key("ArrowRight")
        right = settle(session, SINGLE, .3)
        require(delta(right, up) == 1, f"ArrowRight must move one day: {up} -> {right}")
        require(counts(session) == (0, 0), "arrows never commit")
        session.key("Enter")
        session.seen(READBACK_SINGLE + right)
        session.seen("事件：单 1 / 范 0")
        if not isinstance(session, Native):
            # The real DOM key reaches the focused day button's scoped Escape
            # binding. The native MCP keyboard tool does not route Escape as a
            # scoped key (tool boundary, recorded in the Plan), so the native
            # leg proves the same cancel handler through the 取消 button.
            session.key("Escape")
            require(session.missing("2024年2月"), "Escape on a day button must close the panel")
        else:
            session.press("取消", 0)
            require(session.missing("2024年2月") and session.value(SINGLE) == right, "取消 must close and keep the held value")
        evidence["keyboard"] = {"tab_focus": first, "down": down, "left": left, "up": up, "right": right, "committed": right}
    elif args.case == "bounds":
        session.press("设置边界", 0)
        session.seen("边界：2024-02-10 … 2024-03-15")
        open_single(session)
        stale = session.day_disabled("2024-02-01")
        session.stale(stale)
        session.type(SINGLE, "2024-03-16")
        session.seen("日期超出允许范围")
        apply_disabled(session, 0)
        require(counts(session) == (0, 0), "out-of-range text must never commit")
        session.press("错误边界", 0)
        session.seen("date-picker: minDate 不能晚于 maxDate")
        session.seen("配置错误 2")
        require(session.input_disabled(SINGLE) and session.input_disabled(START), "configuration errors lock every picker")
        session.press("清除边界", 0)
        time.sleep(.25)
        require(session.missing("date-picker:"), "repairing the bounds must clear the error")
    elif args.case == "external":
        open_single(session)
        session.type(SINGLE, "2024-02-20")
        session.press("外部更新单日期", 0)
        session.seen(READBACK_SINGLE + "2025-01-01")
        eventually(lambda: session.value(SINGLE) == "2025-01-01", "external value replaces the typed draft")
        session.seen("2025年1月")
        require(counts(session) == (0, 0), "external updates are not component events")
        session.press("禁用切换", 0)
        require(session.input_disabled(SINGLE), "disabled must lock the input")
        session.press("禁用切换", 0)
        require(not session.input_disabled(SINGLE), "re-enabling must unlock the input")
    elif args.case == "range-commit":
        require(counts(session) == (0, 0), "fresh counters")
        session.press("打开日历", -1)
        session.seen("2024年2月")
        session.pick("2024-02-05", 0)
        session.pick("2024-02-12", 0)
        eventually(lambda: (session.value(START), session.value(END)) == ("2024-02-05", "2024-02-12"), "range picks draft both ends")
        require(counts(session) == (0, 0), "picks only draft the range")
        session.press("应用", -1)
        session.seen(READBACK_RANGE + "2024-02-05 … 2024-02-12")
        session.seen("事件：单 0 / 范 1")
        session.pick("2024-02-20", 0)
        session.pick("2024-02-10", 0)
        eventually(lambda: (session.value(START), session.value(END)) == ("2024-02-10", "2024-02-20"),
                   "reverse picks must be ordered")
        session.press("应用", -1)
        session.seen(READBACK_RANGE + "2024-02-10 … 2024-02-20")
        session.type(START, "2024-05-01")
        session.type(END, "2024-01-01")
        session.seen("开始日期不能晚于结束日期")
        apply_disabled(session, -1)
        require(counts(session) == (0, 2), "reverse typed text must never commit")
        session.press("清除", -1)
        session.seen("事件：单 0 / 范 3")
        require(READBACK_RANGE + "2024-02" not in session.snapshot().replace(READBACK_RANGE + "2024-02-28 … 2024-03-01", ""),
                "clear must empty the range readback")
        session.type(START, "2024-02-28")
        session.type(END, "2024-03-01")
        session.enter(END)
        session.seen(READBACK_RANGE + "2024-02-28 … 2024-03-01")
        evidence["leap_range"] = "2024-02-28 … 2024-03-01 keeps both ends across the leap day"
    elif args.case == "negative":
        require(counts(session) == (0, 0), "fresh counters")
        open_single(session)
        error, reply = session.call("autoui_action", allow_error=True, element_id="vnode_999999999", action="press")
        require(error, "a bogus element id accepted a press")
        session.press("错误边界", 0)
        session.seen("date-picker: minDate 不能晚于 maxDate")
        locked = session.buttons("应用")
        require(locked and all(disabled for _, disabled in locked), "apply must be disabled under a configuration error")
        for node, _ in locked:
            session.stale(node)
        require(counts(session) == (0, 0), "negative controls must not write business state")
        evidence["negative"] = "bogus id and locked controls rejected; counters unchanged"
    elif args.case in ("visual", "visual-dark"):
        if args.case == "visual-dark":
            session.press("切换明暗", 0)
            time.sleep(.35)
        open_single(session)
        session.pick("2024-02-15", 0)
        session.press("应用", 0)
        session.seen(READBACK_SINGLE + "2024-02-15")
        session.type(SINGLE, "2023-02-29")
        session.seen("请输入有效日期（YYYY-MM-DD）")
        if args.case == "visual":
            session.capture(str(args.out_dir / "narrow-light.png"))
            evidence["screenshots"] = ["narrow-light.png"]
        else:
            session.type(SINGLE, "2024-02-16")
            session.press("打开日历", -1)
            session.seen("2024年2月")
            session.capture(str(args.out_dir / "narrow-dark.png"))
            evidence["screenshots"] = ["narrow-dark.png"]
    elif args.case in ("exit", "reopen"):
        # One session per case so each stays inside the 10 s gate. `exit` proves
        # the action + normal shutdown + port refusal and leaves its instance
        # token for `reopen`, which proves a fresh session, a new action and a
        # new identity.
        session.press("打开日历", 0)
        session.seen("2024年2月")
        session.pick("2024-02-15")
        session.press("应用", 0)
        session.seen(READBACK_SINGLE + "2024-02-15")
        body = session.snapshot()
        token = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', body)
        require(token, "missing application request receipt")
        evidence["emitted"] = token[1]
        if args.case == "exit":
            (args.out_dir / "exit-token.txt").write_text(token[1], encoding="utf-8")
        else:
            require(counts(session) == (1, 0), "the reopened session must start from fresh counters")
            previous = args.out_dir / "exit-token.txt"
            require(previous.is_file(), "run the exit case in this out directory first")
            require(previous.read_text(encoding="utf-8").strip() != token[1], "reopen reused the prior instance token")
            evidence["fresh_identity"] = True
    elif args.case == "calendar":
        session.seen("Selected: 2026-06-17")
        session.seen("2026年6月")
        session.pick("2026-06-15")
        session.seen("Selected: 2026-06-17")
        session.press("应用", 0)
        session.seen("Selected: 2026-06-15")
        session.press("下一月", 0)
        session.seen("2026年7月")
        session.seen("Selected: 2026-06-15")
        session.press("上一月", 0)
        session.seen("2026年6月")
        session.press("Today", 0)
        session.seen("Selected: 2026-06-17")
        evidence["calendar"] = "016 keeps its held date through Today while the package owns the grid"
    else:
        raise ValueError(f"unknown case {args.case}")


def run(args):
    report = {"plan": PLAN, "revision": REVISION, "backend": args.backend, "driver": args.driver,
              "case": args.case, "platform": sys.platform, "sessions": [], "result": "not_run",
              "runner_sha256": hash_file(Path(__file__))}
    started = time.monotonic()
    try:
        manifest = args.out_dir / "prepared.json"
        if not manifest.is_file():
            raise ValueError("run --prepare before the product case")
        report["prepared"] = json.loads(manifest.read_text(encoding="utf-8"))
        require(report["prepared"]["identity"] == preparation_identity(args), "prepared inputs are stale")
        if args.driver == "mcp" and args.backend == "vue":
            if not args.browser_mcp_config or not args.browser_mcp_config.is_file():
                raise ValueError("a browser MCP config is required")
            report["provider_config_sha256"] = hash_file(args.browser_mcp_config)
        visits = []
        if args.backend == "native" and args.case == "reopen":
            # Same out directory as `exit`: the relocated sources are reused.
            for path in (DEMO, *INPUTS[DEMO]):
                shutil.copytree(ROOT / path, args.out_dir / "source" / path, dirs_exist_ok=True,
                                ignore=shutil.ignore_patterns(*IGNORED))
        if args.backend == "native":
            for index in range(1):
                evidence = {}
                session = Native(args, report, index)
                try:
                    run_case(args, session, evidence)
                    session.close(check_refusal=args.case == "exit")
                except BaseException:
                    try:
                        (args.out_dir / f"failure-{index}.txt").write_text(session.snapshot(), encoding="utf-8")
                        session.capture(str(args.out_dir / f"failure-{index}.png"))
                    except Exception:
                        pass
                    if not session.log.closed:
                        session.cleanup_failure()
                    raise
                visits.append(evidence)
        else:
            with browser_site(args) as (url, port):
                report["port"] = port
                for index in range(2 if args.case == "reopen" else 1):
                    evidence = {}
                    with vue_session(args, report, url, index) as session:
                        try:
                            run_case(args, session, evidence)
                        except BaseException:
                            try:
                                (args.out_dir / f"failure-{index}.txt").write_text(session.snapshot(), encoding="utf-8")
                                session.capture(str(args.out_dir / f"failure-{index}.png"))
                            except Exception:
                                pass
                            raise
                    visits.append(evidence)
        report["assertions"] = visits
        report["result"] = "pass"
    except ValueError as error:
        report["result"] = "not_run"
        report["error"] = str(error)
    except Exception as error:
        report.update(result="fail", error=repr(error))
    return finish(report, started, args)


def finish(report, started, args):
    report["elapsed_seconds"] = round(time.monotonic() - started, 3)
    if report["result"] == "pass" and report["elapsed_seconds"] > 10:
        report.update(result="fail", error="the product case exceeded 10 seconds")
    report["artifacts"] = {path.name: hash_file(path) for path in sorted(args.out_dir.glob("*.png"))}
    (args.out_dir / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(report["result"], report["elapsed_seconds"], report.get("error", ""))
    return {"pass": 0, "fail": 1, "not_run": 2}[report["result"]]


def missing_prerequisites(args):
    if args.backend == "native" and os.name != "nt":
        return "native VM product cases run on Windows; the Linux lane is recorded as not_run (route VMware arrangement)"
    if args.backend == "vue" and args.driver == "playwright":
        try:
            import playwright  # noqa: F401
        except ImportError:
            return "the playwright python package is missing"
    if args.backend == "vue" and args.driver == "mcp" and not (
        args.browser_mcp_config and args.browser_mcp_config.is_file()
    ):
        return "a browser MCP provider config is required"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--auto-bin", required=True, type=Path)
    parser.add_argument("--ui-tool-bin", required=True, type=Path)
    parser.add_argument("--out-dir", required=True, type=Path)
    parser.add_argument("--backend", required=True, choices=("native", "vue"))
    parser.add_argument("--case", required=True, choices=CASES)
    parser.add_argument("--driver", choices=("playwright", "mcp"), default="playwright")
    parser.add_argument("--browser-mcp-config", type=Path)
    parser.add_argument("--prepare", action="store_true")
    args = parser.parse_args()
    for field in ("auto_bin", "ui_tool_bin", "out_dir", "browser_mcp_config"):
        path = getattr(args, field)
        if path:
            setattr(args, field, path.resolve())
    args.out_dir.mkdir(parents=True, exist_ok=True)
    if args.prepare:
        prepare(args)
        return 0
    missing = missing_prerequisites(args)
    if args.backend == "vue" and args.case in ("negative", "calendar"):
        missing = "this case exercises native-only controls (MCP action refusal / VM exit button)"
    if missing:
        report = {"plan": PLAN, "revision": REVISION, "backend": args.backend, "driver": args.driver,
                  "case": args.case, "platform": sys.platform, "result": "not_run", "error": missing}
        return finish(report, time.monotonic(), args)
    return run(args)


if __name__ == "__main__":
    raise SystemExit(main())
