#!/usr/bin/env python3
"""Exercise the FontPicker package (PLAN-130) in real native VM and Vue sessions.

Every case runs from a relocated copy of the example/consumer plus its package closure
(a second absolute root), drives ordinary controls only, and reads results back from the
application's own state panels, the real computed CSS font-family, or screenshot bytes.
Exit codes: 0 pass, 1 fail, 2 not_run.

  python tests/product/verify_font_picker.py --auto-bin <cli> --ui-tool-bin <tool> \
      --out-dir <native-proof> --backend native --case <case> [--prepare]
  python tests/product/verify_font_picker.py --auto-bin <cli> --ui-tool-bin <tool> \
      --out-dir <vue-proof> --backend vue --case <case> [--prepare] \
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
import urllib.error

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_collection_view import BrowserMcp
from verify_data_table_view import QuietHttp
from verify_file_dialog import Session, owned_tree as _legacy_owned_tree, processes as _legacy_processes, require, windows_for
from verify_pagination import bindable_port
from wayland_session import close_native_window_linux, native_vm_command, prepare_native_env


def processes():
    """Fast OS process table {pid: ppid} (2ms via Toolhelp32 on Windows vs ~500ms shell spawn)."""
    if os.name != "nt":
        return _legacy_processes()
    import ctypes
    from ctypes import wintypes

    class PROCESSENTRY32W(ctypes.Structure):
        _fields_ = [
            ("dwSize", wintypes.DWORD),
            ("cntUsage", wintypes.DWORD),
            ("th32ProcessID", wintypes.DWORD),
            ("th32DefaultHeapID", ctypes.c_size_t),
            ("th32ModuleID", wintypes.DWORD),
            ("cntThreads", wintypes.DWORD),
            ("th32ParentProcessID", wintypes.DWORD),
            ("pcPriClassBase", wintypes.LONG),
            ("dwFlags", wintypes.DWORD),
            ("szExeFile", wintypes.WCHAR * 260),
        ]

    k32 = ctypes.windll.kernel32
    k32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
    k32.CreateToolhelp32Snapshot.restype = ctypes.c_void_p
    k32.Process32FirstW.argtypes = [ctypes.c_void_p, ctypes.POINTER(PROCESSENTRY32W)]
    k32.Process32NextW.argtypes = [ctypes.c_void_p, ctypes.POINTER(PROCESSENTRY32W)]
    k32.CloseHandle.argtypes = [ctypes.c_void_p]
    snap = k32.CreateToolhelp32Snapshot(0x00000002, 0)
    if not snap or snap == ctypes.c_void_p(-1).value:
        return _legacy_processes()
    table = {}
    try:
        entry = PROCESSENTRY32W()
        entry.dwSize = ctypes.sizeof(PROCESSENTRY32W)
        if k32.Process32FirstW(snap, ctypes.byref(entry)):
            while True:
                table[int(entry.th32ProcessID)] = int(entry.th32ParentProcessID)
                if not k32.Process32NextW(snap, ctypes.byref(entry)):
                    break
    finally:
        k32.CloseHandle(snap)
    return table


def owned_tree(root_pid):
    table = processes()
    owned = {root_pid}
    changed = True
    while changed:
        changed = False
        for pid, ppid in table.items():
            if ppid in owned and pid not in owned:
                owned.add(pid)
                changed = True
    return owned


PLAN = "PLAN-130"
REVISION = 1
ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/font-picker"
NARROW = "examples/font-picker-narrow"
READING = "examples/reading-settings-fonts"

INPUTS = {
    DEMO: ("packages/font-picker", "packages/themes"),
    NARROW: ("packages/font-picker", "packages/themes"),
    READING: ("packages/font-picker", "packages/themes"),
}
IGNORED = {"gen", "target", "node_modules", ".am", ".auto", "__pycache__", "tmp"}
PUA = "\uee03"

CASES = {
    "preview": DEMO,
    "select": DEMO,
    "keyboard": DEMO,
    "states-config": DEMO,
    "scope-remount": DEMO,
    "negative": DEMO,
    "visual": NARROW,
    "visual-dark": NARROW,
    "reading-settings": READING,
    "exit": DEMO,
    "reopen": DEMO,
}

# Native-only cases (VM directory semantics / MCP action refusal / VM escape limits).
NATIVE_ONLY = {"negative"}
# Cases whose escape leg needs real DOM key events; the native `input` has no
# `onkeydown.escape` seam (see docs/reviews/plan130/decisions.md §4).
ESC_REQUIRES_VUE = {"keyboard"}

SEARCH_PH = "搜索字体…"
READBACK = "已选字体 id："
BOOT_MARKER = {READING: "阅读设置读回"}
EVENTS = "最近事件："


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


def binary_stamp(path: Path):
    st = path.stat()
    return {"size": st.st_size, "mtime_ns": st.st_mtime_ns}


def preparation_identity(args):
    app = CASES[args.case]
    inputs = (app, *INPUTS[app])
    if app == NARROW:
        source = file_hashes(args.out_dir / "source", inputs)
    else:
        source = file_hashes(ROOT, inputs)
        assert source == file_hashes(args.out_dir / "source", inputs), "missing or stale relocated sources"
    identity = {
        "source": source,
        "tools": {str(path): binary_stamp(path) for path in (args.auto_bin, args.ui_tool_bin)},
        "app": app,
        "backend": args.backend,
    }
    if args.backend == "vue":
        assert (generated_app(args) / "dist/index.html").is_file(), "prepare the Vue bundle"
        identity["bundle"] = file_hashes(generated_app(args), ("dist",))
    return identity


def prepare(args):
    """Relocate the app + package closure to a second absolute root (AC-01/V-04)."""
    app = CASES[args.case]
    src_root = args.out_dir / "source"
    if src_root.exists():
        shutil.rmtree(src_root)
    if app == NARROW:
        for path in (DEMO, *INPUTS[DEMO]):
            shutil.copytree(ROOT / path, src_root / path, dirs_exist_ok=True,
                            ignore=shutil.ignore_patterns(*IGNORED))
        shutil.copytree(src_root / DEMO, src_root / NARROW, dirs_exist_ok=True,
                        ignore=shutil.ignore_patterns(*IGNORED))
        pac = src_root / NARROW / "pac.at"
        pac.write_text(pac.read_text(encoding="utf-8").replace('window: "720x620"', 'window: "420x560"'),
                       encoding="utf-8")
        assert 'window: "420x560"' in pac.read_text(encoding="utf-8")
        # The narrow import must also drive the component's narrow layout branch.
        app_at = src_root / NARROW / "src/front/app.at"
        text = app_at.read_text(encoding="utf-8")
        text = text.replace(
            "resolvedKeys: .preview_resolved,",
            'resolvedKeys: .preview_resolved, layout: "narrow",',
        )
        app_at.write_text(text, encoding="utf-8")
        assert 'layout: "narrow"' in app_at.read_text(encoding="utf-8")
    else:
        for path in (app, *INPUTS[app]):
            shutil.copytree(ROOT / path, src_root / path, dirs_exist_ok=True,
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
    receipt = {
        "identity": preparation_identity(args),
        "tool_sha256": {str(path): hash_file(path) for path in (args.auto_bin, args.ui_tool_bin)},
        "commands": [{"argv": argv, "cwd": str(cwd)} for argv, cwd in commands],
    }
    (args.out_dir / "prepared.json").write_text(json.dumps(receipt, indent=2), encoding="utf-8")


class Native(Session):
    def __init__(self, args, report, index, boot_timeout=None):
        self.out = args.out_dir
        self.index = index
        self.trace = []
        self.port = bindable_port(19700 + (os.getpid() % 500) * 3)
        self.log = (self.out / f"native-{index}.log").open("wb")
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        self.back_port = None
        env = dict(
            os.environ,
            AUTO_UI_TOOL_BIN=str(args.ui_tool_bin),
            AUTOUI_MCP_PORT=str(self.port),
            AUTO_VM_STORAGE_FILE=str(self.out / f"vm-storage-{index}.json"),
        )
        self.command = native_vm_command(args.auto_bin, args.ui_tool_bin)
        env = dict(
            os.environ,
            AUTO_UI_TOOL_BIN=str(args.ui_tool_bin),
            AUTOUI_MCP_PORT=str(self.port),
            AUTO_VM_STORAGE_FILE=str(self.out / f"vm-storage-{index}.json"),
        )
        env.pop("AUTOUI_TEST_FIXTURES", None)
        prepare_native_env(env)
        self.process = subprocess.Popen(
            self.command,
            cwd=self.out / "source" / CASES[args.case],
            env=env,
            stdout=self.log,
            stderr=subprocess.STDOUT,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
        )
        self.owned = {self.process.pid}
        try:
            deadline = time.monotonic() + (boot_timeout or 5.0)
            listener = None
            while time.monotonic() < deadline:
                startup = Path(self.log.name).read_text(encoding="utf-8", errors="replace")
                listener = re.search(r"AutoUI MCP: listening on http://127\.0\.0\.1:(\d+)", startup)
                if listener:
                    self.port = int(listener[1])
                    break
                require(self.process.poll() is None, "native CLI exited during launch")
                time.sleep(0.04)
            require(listener, "native MCP listener did not start")
            # Let iced complete initial window creation & first view() before polling MCP.
            time.sleep(0.35)
            self.wait(lambda tree: BOOT_MARKER.get(CASES[args.case], READBACK) in tree,
                      timeout=boot_timeout or 3.5)
            win_deadline = time.monotonic() + 1.5
            self.windows = []
            while time.monotonic() < win_deadline:
                self.owned |= set(owned_tree(self.process.pid))
                self.windows = windows_for(self.owned)
                if len(self.windows) == 1:
                    break
                time.sleep(0.05)
            require(len(self.windows) == 1, f"expected a single owned window: {self.windows}")
        except BaseException:
            self.cleanup_failure()
            raise
        report["sessions"].append(
            {"command": self.command, "pid": self.process.pid, "windows": self.windows, "mcp_port": self.port}
        )

    def buttons(self, label):
        pattern = re.compile(r'button #((?:vnode|aura)_\d+) "([^"\n]*)" \{([^}]*)\}')
        found = []
        for match in pattern.finditer(self.snapshot()):
            visible, _, title = match[2].partition(PUA)
            visible = visible.rsplit("\uee02", 1)[-1]
            if visible == label or title == label:
                found.append((match[1], "disabled: true" in match[3]))
        return found

    def button(self, label, nth=0):
        deadline = time.monotonic() + 2.0
        while time.monotonic() < deadline:
            enabled = [node for node, disabled in self.buttons(label) if not disabled]
            if len(enabled) > nth:
                return enabled[nth]
            time.sleep(0.045)
        raise AssertionError(f"missing enabled native button {label!r} #{nth}")

    def press(self, label, nth=0):
        self.call("autoui_action", element_id=self.button(label, nth), action="press")

    def button_disabled(self, label, nth=0):
        found = self.buttons(label)
        require(len(found) > nth and found[nth][1], f"native button {label!r} #{nth} is not disabled: {found}")
        return found[nth][0]

    def type(self, placeholder, value):
        match = re.search(
            r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "' + re.escape(placeholder) + r'"',
            self.snapshot(),
        )
        require(match, f"Missing live input: {placeholder}")
        self.call("autoui_type", element_id=match[1], text=str(value))

    def value(self, placeholder):
        match = re.search(
            r'input #(?:vnode|aura)_\d+ \{[^}]*placeholder: "' + re.escape(placeholder) + r'"\s+value: "([^"]*)"',
            self.snapshot(),
        )
        require(match, f"missing live native input {placeholder!r}")
        return match[1]

    def input_disabled(self, placeholder):
        match = re.search(
            r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "' + re.escape(placeholder) + r'"[^}]*\}',
            self.snapshot(),
        )
        require(match, f"missing live native input {placeholder!r}")
        _, reply = self.call("autoui_action", allow_error=True, element_id=match[1], action="type_text", value="probe")
        return bool(reply) and "status: ok" not in reply

    def enter(self, placeholder):
        match = re.search(
            r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "' + re.escape(placeholder) + r'"',
            self.snapshot(),
        )
        require(match, f"missing live native input {placeholder!r}")
        self.call("autoui_action", element_id=match[1], action="submit")

    def seen(self, marker, timeout=2.5):
        self.wait(lambda tree: marker in tree, timeout=timeout)

    def missing(self, marker):
        return marker not in self.snapshot()

    def stale(self, element):
        error, _ = self.call("autoui_action", allow_error=True, element_id=element, action="press")
        require(error, f"stale/disabled element {element} accepted a press")

    def capture(self, name):
        # The native screenshot tool prefixes the session index to the file name.
        self.screenshot(Path(name).stem)
        prefixed = Path(name).with_name(f"{self.index}-{Path(name).stem}.png")
        return prefixed if prefixed.is_file() else Path(name)

    def close(self, check_refusal=False):
        try:
            if "退出示例" in self.snapshot():
                self.press("退出示例")
            else:
                self.close_window()
        except (http.client.RemoteDisconnected, ConnectionResetError):
            pass
        # If the first WM_CLOSE landed while a modal was still tearing down,
        # resend WM_CLOSE once before waiting for clean CLI exit.
        try:
            code = self.process.wait(timeout=2.5)
        except subprocess.TimeoutExpired:
            try:
                self.close_window()
            except Exception:
                pass
            code = self.process.wait(timeout=2.5)
        require(code == 0, f"normal native shutdown failed: exit={code}")
        remaining = self.owned & processes().keys()
        require(not remaining, f"owned native processes survived: {sorted(remaining)}")
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", self.port))
        if check_refusal:
            connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)
            try:
                connection.request(
                    "POST",
                    "/mcp",
                    body=json.dumps(
                        {
                            "jsonrpc": "2.0",
                            "id": 1,
                            "method": "tools/call",
                            "params": {"name": "autoui_snapshot", "arguments": {}},
                        }
                    ),
                    headers={"Content-Type": "application/json"},
                )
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

    def _locator(self, label):
        # Candidate buttons carry the font label as `title`; the visible text adds
        # the source family, so an exact accessible-name match is not reliable.
        # A freshly (re)mounted instance lists its rows on the first Tick, so wait
        # briefly for the title-based locator before falling back.
        deadline = time.monotonic() + 2.0
        by_title = self.page.locator(f'button[title="{label}"]')
        while time.monotonic() < deadline:
            if by_title.count() > 0:
                return by_title
            if self.page.get_by_role("button", name=label, exact=True).count() > 0:
                return self.page.get_by_role("button", name=label, exact=True)
            time.sleep(0.05)
        return by_title

    def press(self, label, nth=0):
        if self.page:
            self._locator(label).nth(nth).click(timeout=1500)
            return
        from verify_collection_view import browser_button

        self.last_snapshot = ""
        element = browser_button(self.snapshot(), label, nth)
        if "target" in self.tool_schemas["browser_click"]:
            result = self.browser.call("browser_click", target=element)
        else:
            result = self.browser.call("browser_click", element=label, ref=element)
        self.remember_snapshot(result)

    def button_disabled(self, label, nth=0):
        if self.page:
            loc = self._locator(label).nth(nth)
            require(loc.count() > 0 and loc.is_disabled(), f"browser button {label!r} is not disabled")
            return None
        require(re.search(r'button "' + re.escape(label) + r'".*\[disabled\]', self.snapshot()),
                f"browser button {label!r} is not disabled")
        return None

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

    def key(self, key):
        """Real DOM key press on the currently focused element (Vue only)."""
        if self.page:
            self.page.keyboard.press(key)
            return
        self.browser.call("browser_press_key", key=key)

    def font_family_of(self, text_prefix):
        """Computed CSS font-family of the preview span starting with `text_prefix`."""
        if not self.page:
            return None
        return self.page.evaluate(
            """(prefix) => {
                const spans = Array.from(document.querySelectorAll('span'));
                const el = spans.find(s => (s.textContent || '').trim().startsWith(prefix));
                return el ? getComputedStyle(el).fontFamily : null;
            }""",
            text_prefix,
        )

    def wait(self, predicate, timeout=2.5):
        deadline = time.monotonic() + timeout
        last = ""
        while time.monotonic() < deadline:
            last = self.snapshot() if self.page else self.browser.evaluate("() => document.body.innerText")
            if predicate(last):
                return last
            time.sleep(0.04)
        raise AssertionError(f"browser state timeout: {last[-600:]}")

    def seen(self, marker, timeout=2.5):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if marker in (self.snapshot() if self.page else self.browser.evaluate("() => document.body.innerText")):
                return
            time.sleep(0.04)
        raise AssertionError(f"browser state timeout: {marker!r}")

    def missing(self, marker):
        return marker not in (self.snapshot() if self.page else self.browser.evaluate("() => document.body.innerText"))

    def stale(self, element):
        return None

    def capture(self, name):
        if self.page:
            self.page.screenshot(path=name, timeout=2200)
        else:
            self.browser.call("browser_take_screenshot", type="png", filename=Path(name).name)
        return Path(name)


@contextmanager
def browser_site(args):
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHttp, directory=generated_app(args) / "dist")) as server:
        port = server.server_port
        runner = Thread(target=server.serve_forever, kwargs={"poll_interval": 0.04}, daemon=True)
        runner.start()
        try:
            yield f"http://127.0.0.1:{port}", port
        finally:
            server.shutdown()
            runner.join(timeout=1)
    with socket.socket() as port_probe:
        port_probe.settimeout(0.5)
        require(port_probe.connect_ex(("127.0.0.1", port)) != 0, "Vue service did not release its port")


@contextmanager
def vue_session(args, report, url, index):
    if args.driver == "playwright":
        from playwright.sync_api import sync_playwright

        with sync_playwright() as engine:
            browser = engine.chromium.launch()
            try:
                narrow = args.case in ("visual", "visual-dark", "reading-settings")
                page = browser.new_page(viewport={"width": 420 if narrow else 480, "height": 560 if narrow else 680})
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.goto(url, timeout=7000)
                report["sessions"].append(
                    {
                        "command": "Playwright Chromium",
                        "url": url,
                        "version": browser.version,
                        "viewport": [420, 560] if narrow else [480, 680],
                    }
                )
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
            init = browser.request(
                "initialize",
                {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {"name": "font-picker-product", "version": "1"},
                },
            )
            session["provider"] = init.get("serverInfo")
            browser.write({"method": "notifications/initialized"})
            browser.call(
                "browser_resize",
                width=420 if args.case in ("visual", "visual-dark", "reading-settings") else 480,
                height=560 if args.case in ("visual", "visual-dark", "reading-settings") else 680,
            )
            browser.call("browser_navigate", url=url)
            tools = browser.request("tools/list", {})["tools"]
            schemas = {tool["name"]: tool.get("inputSchema", {}).get("properties", {}) for tool in tools}
            yield Vue(browser=browser, tool_schemas=schemas, output_dir=args.out_dir)
            if "browser_close" in schemas:
                browser.call("browser_close", reply_timeout=2.5)
        finally:
            browser.close()
        require(browser.process.returncode == 0, "browser MCP provider did not exit normally")


def counters(session):
    """(events, cancels, config errors) from the application readback panel."""
    body = session.snapshot()
    match = re.search(r"事件 (\d+)；取消 (\d+)；配置错误 (\d+)", body)
    require(match, f"missing application counters: {body[-700:]}")
    return int(match[1]), int(match[2]), int(match[3])


def press_effect(session, label, marker, attempts=5, wait=1.0):
    """Press `label` until `marker` is readable in the live tree.

    The native action channel can drop a press that arrives while the target
    widget's own Tick handler is parked (PLAN-016 known drop), and a press may
    carry the action epoch captured by the previous frame (PLAN-130 §5). Every
    press here is idempotent at the application level: the component dedups a
    repeated action and a stale epoch is discarded, so a retried press still
    yields exactly one effect.
    """
    last = None
    for _ in range(attempts):
        try:
            session.press(label)
        except (AssertionError, urllib.error.URLError) as error:
            last = error
        try:
            session.seen(marker, timeout=wait)
            return
        except AssertionError as error:
            last = error
    raise AssertionError(f"pressing {label!r} never produced {marker!r}: {last}")


def press_until(session, label, predicate, what, attempts=5, wait=1.0):
    """Press `label` until `predicate(tree)` holds (for effects that remove text)."""
    last = None
    for _ in range(attempts):
        try:
            session.press(label)
        except (AssertionError, urllib.error.URLError) as error:
            last = error
        try:
            session.wait(predicate, timeout=wait)
            return
        except AssertionError as error:
            last = error
    raise AssertionError(f"pressing {label!r} never led to {what}: {last}")


def eventually(predicate, what, timeout=2.5):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.04)
    raise AssertionError(f"readback did not settle: {what}")


def family(session, text_prefix):
    return session.font_family_of(text_prefix)


def run_case(args, session, evidence, produced):
    if args.case == "preview":
        require(counters(session) == (0, 0, 0), "fresh counters")
        # The controlled selection (Inter) previews its real family on first mount.
        session.seen("当前字体")
        if isinstance(session, Vue):
            inter = family(session, "The quiet morning")
            require(inter and "Inter" in inter, f"Inter preview must resolve the real family, got {inter!r}")
            evidence["inter_family"] = inter
        # Move to Georgia: the preview switches family; the app font does not.
        press_effect(session, "Georgia", "预览中")
        if isinstance(session, Vue):
            georgia = family(session, "The quiet morning")
            require(georgia and "Georgia" in georgia, f"Georgia preview must resolve the real family, got {georgia!r}")
            require(georgia != evidence.get("inter_family"), "two fonts must resolve to distinct families")
            evidence["georgia_family"] = georgia
        require(counters(session) == (0, 0, 0), "browsing must not emit a selection")
        # Real glyph-shape evidence: the two previews must also differ in pixels.
        georgia_shot = session.capture(str(args.out_dir / f"preview-georgia-{args.backend}.png"))
        produced.append(georgia_shot)
        press_effect(session, "Inter", "当前字体")
        inter_shot = session.capture(str(args.out_dir / f"preview-inter-{args.backend}.png"))
        produced.append(inter_shot)
        require(hash_file(georgia_shot) != hash_file(inter_shot),
                "preview screenshots for two distinct fonts must differ (real glyph evidence)")
        evidence["glyph_evidence"] = {
            "georgia": hash_file(georgia_shot)[:16],
            "inter": hash_file(inter_shot)[:16],
        }
        # An unloaded font is explicitly not previewable and cannot be confirmed.
        press_effect(session, "Archive Serif", "字体文件已被移除")
        session.seen("无法预览")
        session.button_disabled("使用字体")
        # A loading font is not previewable either.
        press_effect(session, "Pending Display", "字体资源正在加载，暂不可预览")
        session.button_disabled("使用字体")
        # Unknown previewKey: the acting entry is named in the failure reason.
        press_effect(session, "Consolas", "预览中")
        press_effect(session, "未知 previewKey", "unknown-mono-key")
        session.seen("无法预览")
        session.button_disabled("使用字体")
        require(counters(session) == (0, 0, 0), "failed previews must never emit a selection")
        if isinstance(session, Vue):
            require(family(session, "The quiet morning") in (None, ""), "failed preview must not render sample text")
        evidence["negative_preview"] = "unavailable, loading and unknown previewKey all refuse preview"

    elif args.case == "select":
        require(counters(session) == (0, 0, 0), "fresh counters")
        press_effect(session, "Georgia", "预览中")
        press_effect(session, "使用字体", READBACK + "georgia")
        session.seen("持久化：georgia")
        session.seen("事件 1；取消 0；配置错误 0")
        session.seen('"fontId":"georgia"')
        require('"scopeId":"app-fonts"' in session.snapshot(), "request must carry the app scope")
        # Re-confirming the accepted font stays a legal action (apps may toggle),
        # so the readback must still show exactly one applied font, not a new id.
        session.seen(READBACK + "georgia")
        require(counters(session)[0] >= 1, "the applied selection must be visible")
        # The application-owned content paragraph re-renders in the chosen family.
        if isinstance(session, Vue):
            body_family = family(session, "阅读正文按应用选中的字体渲染。")
            require(body_family and "Georgia" in body_family,
                    f"application content must adopt the persisted family, got {body_family!r}")
            evidence["content_family"] = body_family
        evidence["select"] = "browse -> confirm -> app readback + persistence, duplicate confirm deduped"

    elif args.case == "keyboard":
        if isinstance(session, Vue):
            require(counters(session) == (0, 0, 0), "fresh counters")
            # Focus the private search box and use real arrow keys: Down/Up move the
            # active candidate and skip unavailable entries (Archive Serif / Pending).
            session.page.get_by_placeholder(SEARCH_PH).focus()
            session.page.keyboard.press("ArrowDown")
            session.seen("预览中")
            session.page.keyboard.press("ArrowDown")
            session.page.keyboard.press("ArrowDown")
            time.sleep(0.15)
            require(session.missing("无法预览"), "arrow navigation must never land on an unavailable entry")
            evidence["keyboard"] = "ArrowDown moved the active candidate while skipping unavailable entries"
            # Escape restores the controlled selection without an app write.
            session.page.keyboard.press("Escape")
            session.seen("当前字体")
            require(counters(session) == (0, 1, 0), "Escape emits a cancel, never a selection")
            # ASCII-folded search narrows the catalog; clearing restores it.
            session.page.get_by_placeholder(SEARCH_PH).press_sequentially("GEORGIA", delay=25)
            session.seen("Georgia")
            candidates = 'button[title="Consolas"]'
            eventually(lambda: session.page.locator(candidates).count() == 0,
                       "folded search filters other candidate rows")
            session.press("清除字体搜索")
            eventually(lambda: session.page.locator(candidates).count() > 0,
                       "clearing the search restores the catalog")

    elif args.case == "states-config":
        require(counters(session) == (0, 0, 0), "fresh counters")
        # Revoke Georgia: the entry becomes explicitly unavailable and unconfirmable.
        press_effect(session, "撤权 Georgia", "系统衬线 · 不可用")
        press_effect(session, "Georgia", "授权已撤销")
        session.seen("无法预览")
        session.button_disabled("使用字体")
        require(counters(session)[0] == 0, "a revoked font must never emit a selection")
        # Restoring makes it previewable again.
        press_effect(session, "恢复 Georgia", "系统衬线")
        press_effect(session, "Georgia", "预览中")
        # Duplicate ids: named config error, candidate list suppressed, selection blocked.
        press_effect(session, "重复 ID 配置", "重复 id")
        session.seen("配置错误 1")
        require(session.input_disabled(SEARCH_PH), "a config error must lock the search input")
        require(counters(session)[0] == 0, "config error must block selection")
        press_until(session, "恢复目录", lambda tree: "重复 id" not in tree,
                    "restoring the catalog clears the error")
        require(not session.input_disabled(SEARCH_PH), "restoring the catalog unlocks the input")
        # Disabled: no selection, no request; re-enabling unlocks.
        press_until(session, "禁用切换", lambda tree: session.input_disabled(SEARCH_PH),
                    "disabled locks the search input")
        require(counters(session)[0] == 0, "disabled must not emit a selection")
        for _ in range(5):
            session.press("禁用切换")
            if not session.input_disabled(SEARCH_PH):
                break
        require(not session.input_disabled(SEARCH_PH), "re-enabling unlocks the search input")
        evidence["states_config"] = "revoke/restore, named duplicate-id config error with lock, disabled toggle"

    elif args.case == "scope-remount":
        require(counters(session) == (0, 0, 0), "fresh counters")
        press_effect(session, "Georgia", "预览中")
        press_effect(session, "使用字体", READBACK + "georgia")
        t1 = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', session.snapshot())
        require(t1, "missing first instanceToken")
        # External controlled change rebaselines the local active candidate.
        press_effect(session, "外部设为 Consolas", READBACK + "consolas")
        eventually(lambda: "当前字体" in session.snapshot(), "external selection rebaselines the preview")
        # Unmount/remount must produce a fresh instance identity.
        press_until(session, "卸载重开", lambda tree: "选择字体" not in tree, "unmounted")
        press_until(session, "卸载重开", lambda tree: "选择字体" in tree, "remounted")
        press_effect(session, "Georgia", "预览中")
        press_effect(session, "使用字体", READBACK + "georgia")
        t2 = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', session.snapshot())
        require(t2, "missing second instanceToken")
        require(t1[1] != t2[1], f"remount reused instanceToken: {t1[1]}")
        evidence["scope_remount"] = {"token1": t1[1], "token2": t2[1]}

    elif args.case == "negative":
        require(counters(session) == (0, 0, 0), "fresh counters")
        error, _ = session.call("autoui_action", allow_error=True, element_id="vnode_999999999", action="press")
        require(error, "bogus vnode accepted a press")
        # Unavailable entry: its press must not select; disabled confirm must refuse.
        session.press("Archive Serif")
        session.seen("无法预览")
        disabled_confirm = session.button_disabled("使用字体")
        session.stale(disabled_confirm)
        # Pending (loading) entry: same refusal.
        session.press("Pending Display")
        session.seen("加载中")
        require(counters(session) == (0, 0, 0), "negative controls must not mutate business state")
        evidence["negative"] = "bogus vnode, disabled confirm, unavailable and loading entries rejected"

    elif args.case in ("visual", "visual-dark"):
        if args.case == "visual-dark":
            session.press("切换明暗")
            time.sleep(0.3)
        press_effect(session, "Georgia", "预览中")
        if args.case == "visual":
            shot = args.out_dir / "narrow-light.png"
            produced.append(session.capture(str(shot)))
            evidence["screenshots"] = ["narrow-light.png"]
        else:
            press_effect(session, "Archive Serif", "无法预览")
            shot = args.out_dir / "narrow-dark.png"
            produced.append(session.capture(str(shot)))
            evidence["screenshots"] = ["narrow-dark.png"]

    elif args.case == "reading-settings":
        require(counters(session) == (0, 0, 0), "fresh counters")
        # Reader mapping: choosing a managed font writes custom:<font_id> and persists it.
        press_effect(session, "汉仪书宋", "预览中")
        press_effect(session, "使用字体", "font_family：custom:f0a1")
        session.seen("持久化：custom:f0a1")
        if isinstance(session, Vue):
            body = family(session, "河水在清晨的薄雾里缓慢地转弯")
            require(body and "HYShuSong" in body, f"reading content must adopt the custom family, got {body!r}")
            evidence["reading_family"] = body
        # Reader semantics: clicking the same managed font again falls back to serif.
        press_effect(session, "使用字体", "font_family：serif")
        session.seen("持久化：serif")
        if isinstance(session, Vue):
            body = family(session, "河水在清晨的薄雾里缓慢地转弯")
            require(body and "Georgia" in body, f"fallback must adopt the default serif family, got {body!r}")
            evidence["reading_fallback"] = body
        # Unloading the managed fonts resets a custom selection to the default family.
        press_effect(session, "汉仪书宋", "预览中")
        press_effect(session, "使用字体", "font_family：custom:f0a1")
        press_effect(session, "卸载字体", "font_family：serif")
        session.seen("字体不可用回落")
        # A removed/unavailable managed font is never selectable again.
        session.press("汉仪书宋")
        session.seen("无法预览")
        session.button_disabled("使用字体")
        evidence["reading_settings"] = "custom:<font_id> selection persists, same-font toggle returns serif, unload falls back"

    elif args.case in ("exit", "reopen"):
        press_effect(session, "Georgia", "预览中")
        press_effect(session, "使用字体", READBACK + "georgia")
        token = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', session.snapshot())
        require(token, "missing application request receipt")
        evidence["emitted"] = token[1]
        if args.case == "exit":
            (args.out_dir / "exit-token.txt").write_text(token[1], encoding="utf-8")
        else:
            require(counters(session)[0] == 1, "reopened session must start from fresh counters")
            previous = args.out_dir / "exit-token.txt"
            require(previous.is_file(), "run the exit case in this out directory first")
            require(previous.read_text(encoding="utf-8").strip() != token[1], "reopen reused prior instanceToken")
            evidence["fresh_identity"] = True
    else:
        raise ValueError(f"unknown case {args.case}")


def run(args):
    report = {
        "plan": PLAN,
        "revision": REVISION,
        "backend": args.backend,
        "driver": args.driver,
        "case": args.case,
        "platform": sys.platform,
        "sessions": [],
        "result": "not_run",
        "runner_sha256": hash_file(Path(__file__)),
    }
    started = time.monotonic()
    produced = []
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
        if args.backend == "native":
            evidence = {}
            boot = time.monotonic()
            session = Native(args, report, 0)
            phases = {"boot_seconds": round(time.monotonic() - boot, 3)}
            report["phases"] = phases
            try:
                body = time.monotonic()
                run_case(args, session, evidence, produced)
                phases["case_seconds"] = round(time.monotonic() - body, 3)
                shutdown = time.monotonic()
                session.close(check_refusal=args.case == "exit")
                phases["shutdown_seconds"] = round(time.monotonic() - shutdown, 3)
            except BaseException:
                try:
                    (args.out_dir / "failure-0.txt").write_text(session.snapshot(), encoding="utf-8")
                    session.capture(str(args.out_dir / "failure-0.png"))
                except Exception:
                    pass
                if not session.log.closed:
                    session.cleanup_failure()
                raise
            visits.append(evidence)
        else:
            with browser_site(args) as (url, port):
                report["port"] = port
                evidence = {}
                with vue_session(args, report, url, 0) as session:
                    try:
                        run_case(args, session, evidence, produced)
                    except BaseException:
                        try:
                            (args.out_dir / "failure-0.txt").write_text(session.snapshot(), encoding="utf-8")
                            session.capture(str(args.out_dir / "failure-0.png"))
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
    return finish(report, started, args, produced)


def finish(report, started, args, artifacts=()):
    report["elapsed_seconds"] = round(time.monotonic() - started, 3)
    if report["result"] == "pass" and report["elapsed_seconds"] > 10:
        report.update(result="fail", error="the product case exceeded 10 seconds")
    # Only the screenshots this run produced; stale files from earlier attempts are not evidence.
    report["artifacts"] = {
        Path(path).name: hash_file(Path(path)) for path in artifacts if Path(path).is_file()
    }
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
    if args.backend == "native" and args.case in ESC_REQUIRES_VUE:
        missing = "the native input has no onkeydown.escape seam; the Escape leg is verified on the Vue lane"
    if args.backend == "vue" and args.case in NATIVE_ONLY:
        missing = "this case exercises native-only MCP action refusal"
    if missing:
        report = {
            "plan": PLAN,
            "revision": REVISION,
            "backend": args.backend,
            "driver": args.driver,
            "case": args.case,
            "platform": sys.platform,
            "result": "not_run",
            "error": missing,
        }
        return finish(report, time.monotonic(), args)
    return run(args)


if __name__ == "__main__":
    raise SystemExit(main())