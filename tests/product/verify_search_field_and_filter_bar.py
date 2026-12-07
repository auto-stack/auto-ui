#!/usr/bin/env python3
"""Exercise the SearchField / FilterBar package (PLAN-129) in real native VM and Vue sessions.

Every case runs from a relocated copy of the example/consumer plus its package closure
(a second absolute root), drives ordinary controls only, and reads results back from the
application's own state panels or real directory/provider listings.
Exit codes: 0 pass, 1 fail, 2 not_run.

  python tests/product/verify_search_field_and_filter_bar.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <native-proof> --backend native --case <case> [--prepare]
  python tests/product/verify_search_field_and_filter_bar.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <vue-proof> --backend vue --case <case> [--prepare] \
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
from verify_file_dialog import Session, free_port, owned_tree as _legacy_owned_tree, processes as _legacy_processes, require, windows_for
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

PLAN = "PLAN-129"
REVISION = 1
ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/search-filter"
NARROW = "examples/search-filter-narrow"
FILE_MANAGER = "examples/ui/027-file-manager"
ASSET_PICKER = "examples/asset-picker"

INPUTS = {
    DEMO: ("packages/search-filter", "packages/themes"),
    NARROW: ("packages/search-filter", "packages/themes"),
    FILE_MANAGER: (
        "packages/search-filter",
        "packages/themes",
        "packages/collection-view",
        "packages/prompt-dialog",
        "examples/ui/stylekit",
    ),
    ASSET_PICKER: (
        "packages/asset-browser",
        "packages/tree-view",
        "packages/pagination",
        "packages/image-viewer",
        "packages/collection-view",
        "packages/search-filter",
    ),
}
IGNORED = {"gen", "target", "node_modules", ".am", ".auto", "__pycache__", "tmp"}
PUA = "\uee03"

CASES = {
    "live-search": DEMO,
    "filter-submit": DEMO,
    "states-config": DEMO,
    "scope-remount": DEMO,
    "negative": DEMO,
    "visual": NARROW,
    "visual-dark": NARROW,
    "file-manager": FILE_MANAGER,
    "asset-browser": ASSET_PICKER,
    "exit": DEMO,
    "reopen": DEMO,
}

LIVE_PH = "搜索当前目录…"
BAR_PH = "搜索资源…"
FM_PH = "搜索当前目录..."
READBACK_LIVE = "即时读回："
READBACK_BAR = "筛选读回："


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
    if app in (NARROW, ASSET_PICKER):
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
        pac.write_text(pac.read_text(encoding="utf-8").replace('window: "480x680"', 'window: "420x560"'),
                       encoding="utf-8")
        assert 'window: "420x560"' in pac.read_text(encoding="utf-8")
    else:
        for path in (app, *INPUTS[app]):
            shutil.copytree(ROOT / path, src_root / path, dirs_exist_ok=True,
                            ignore=shutil.ignore_patterns(*IGNORED))
        if app == ASSET_PICKER:
            # Resolve public fixture paths inside the relocated copy so VM image.thumb finds them.
            app_at = src_root / ASSET_PICKER / "src/front/app.at"
            fixtures = (src_root / ASSET_PICKER / "src/front/public/asset-fixtures").resolve().as_posix()
            text = app_at.read_text(encoding="utf-8").replace('"public/asset-fixtures/', f'"{fixtures}/')
            app_at.write_text(text, encoding="utf-8")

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


def seed_file_manager_dir(root: Path) -> Path:
    # Only the browsed directory is isolated; HOME stays real so the GPU shader cache is warm.
    # An isolated home keeps 027's boot scan small. Its appdata tree must already exist:
    # the runtime's first creation of it under a fresh HOME leaves the first frame pending.
    home = root / "home"
    for sub in ("", "appdata", "appdata/local", "appdata/roaming"):
        (home / sub).mkdir(parents=True, exist_ok=True)
    data = root / "fm-data"
    if data.exists():
        shutil.rmtree(data)
    (data / "nested").mkdir(parents=True)
    (data / "notes.txt").write_text("hello notes\n", encoding="utf-8")
    (data / "report.pdf").write_text("pdf stub\n", encoding="utf-8")
    (data / "photo.png").write_bytes(
        bytes.fromhex(
            "89504e470d0a1a0a0000000d49484452000000010000000108020000009077"
            "53de0000000c4944415408d763f8cfc00000030101"
        )
    )
    (data / "nested" / "inner.txt").write_text("inner\n", encoding="utf-8")
    return data


class Native(Session):
    def __init__(self, args, report, index, fm_home=None, boot_timeout=None):
        self.out = args.out_dir
        self.index = index
        self.trace = []
        self.port = bindable_port(19100 + (os.getpid() % 500) * 3)
        self.log = (self.out / f"native-{index}.log").open("wb")
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        self.back_port = None
        if CASES[args.case] in (FILE_MANAGER, ASSET_PICKER):
            # Both consumers declare api:"rust" for web builds; in native VM mode
            # 027 uses real VM fs/file directly and asset-picker runs its real
            # 1003-item provider in-process with isolated VM HTTP ports, avoiding
            # a cargo build inside the timed test and Windows reserved-port collisions.
            self.back_port = bindable_port(self.port + 1)
            front_port = bindable_port(self.back_port + 1)
            self.command.extend(["--server", "vm", "-B", str(self.back_port), "-F", str(front_port)])
        env = dict(
            os.environ,
            AUTO_UI_TOOL_BIN=str(args.ui_tool_bin),
            AUTOUI_MCP_PORT=str(self.port),
            AUTO_VM_STORAGE_FILE=str(self.out / f"vm-storage-{index}.json"),
        )
        env.pop("AUTOUI_TEST_FIXTURES", None)
        self.fm_home = fm_home
        if fm_home is not None:
            # An empty isolated home keeps 027's boot scan small; the real shader cache
            # lives under the real profile, so only the directory 027 lists is replaced.
            env["USERPROFILE"] = str(fm_home.parent / "home")
            env["HOME"] = str(fm_home.parent / "home")
        prepare_native_env(env)
        self.command = native_vm_command(args.auto_bin, args.ui_tool_bin)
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
            app = CASES[args.case]
            if app == FILE_MANAGER:
                self.wait(
                    lambda tree: "编辑地址" in tree and "搜索当前目录..." in tree and "主目录" in tree,
                    timeout=boot_timeout or 6.0,
                )
            elif app == ASSET_PICKER:
                self.wait(lambda tree: "打开选择器" in tree, timeout=4.0)
            else:
                self.wait(lambda tree: READBACK_LIVE in tree, timeout=3.5)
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
            if "退出示例" not in (self.trace[-1].get("response", {}).get("result", {}).get("content", [{}])[0].get("text", "") if self.trace else ""):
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
        if self.back_port is not None:
            with socket.socket() as probe:
                probe.bind(("127.0.0.1", self.back_port))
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
        by_title = self.page.locator(f'button[title="{label}"]')
        if by_title.count() > 0:
            return by_title
        return self.page.get_by_role("button", name=label, exact=True)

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
                narrow = args.case in ("visual", "visual-dark")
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
                    "clientInfo": {"name": "search-filter-product", "version": "1"},
                },
            )
            session["provider"] = init.get("serverInfo")
            browser.write({"method": "notifications/initialized"})
            browser.call(
                "browser_resize",
                width=420 if args.case in ("visual", "visual-dark") else 480,
                height=560 if args.case in ("visual", "visual-dark") else 680,
            )
            browser.call("browser_navigate", url=url)
            tools = browser.request("tools/list", {})["tools"]
            schemas = {tool["name"]: tool["inputSchema"].get("properties", {}) for tool in tools}
            yield Vue(browser=browser, tool_schemas=schemas, output_dir=args.out_dir)
            if "browser_close" in schemas:
                browser.call("browser_close", reply_timeout=2.5)
        finally:
            browser.close()
        require(browser.process.returncode == 0, "browser MCP provider did not exit normally")


def counts(session):
    """(live events, filter events) from the application readback panel."""
    body = session.snapshot()
    match = re.search(r"事件：即时 (\d+) / 筛选 (\d+)", body)
    require(match, f"missing application counters: {body[-600:]}")
    return int(match[1]), int(match[2])


def press_effect(session, label, settled, attempts=4, wait=0.8):
    """Press until the application-side effect is readable.

    The native action channel can drop a press that arrives while the target
    widget's own Tick handler is parked (PLAN-016 known drop). Every press here
    is idempotent at the application level: the component dedups a repeated
    action, so a retried press still yields exactly one request.
    """
    for attempt in range(attempts):
        try:
            session.press(label)
        except (AssertionError, urllib.error.URLError):
            # The previous press landed and the control left the tree; keep polling for it.
            pass
        try:
            session.wait(settled, timeout=wait)
            return
        except AssertionError:
            if attempt == attempts - 1:
                raise


def eventually(predicate, what, timeout=2.5):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.04)
    raise AssertionError(f"readback did not settle: {what}")


def run_case(args, session, evidence, produced):
    if args.case == "live-search":
        require(counts(session) == (0, 0), "fresh counters")
        session.type(LIVE_PH, "report")
        session.seen(READBACK_LIVE + "report")
        session.seen("事件：即时 1 / 筛选 0")
        # Duplicate same text must not emit a second request.
        session.type(LIVE_PH, "report")
        time.sleep(0.15)
        require(counts(session) == (1, 0), "same-value input must stay silent")
        # Clear immediately submits empty text.
        session.press("清除即时搜索")
        session.seen("事件：即时 2 / 筛选 0")
        session.seen('"reason":"clear"')
        eventually(lambda: session.value(LIVE_PH) == "", "clear empties live input")
        if not isinstance(session, Native) and session.page:
            # Real DOM IME composition sequence in Chromium:
            # compositionstart -> preedit input (zero premature request) -> compositionend -> 1 request.
            loc = session.page.get_by_placeholder(LIVE_PH)
            loc.focus()
            loc.evaluate(
                """el => {
                    el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, data: '' }));
                    el.value = 'zhong';
                    el.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true, data: 'zhong' }));
                }"""
            )
            time.sleep(0.12)
            require(counts(session) == (2, 0), "IME preedit must not emit prematurely in live mode")
            require(session.value(LIVE_PH) == "zhong", "IME preedit keeps draft text")
            loc.evaluate(
                """el => {
                    el.value = '中文';
                    el.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '中文' }));
                }"""
            )
            session.seen(READBACK_LIVE + "中文")
            session.seen("事件：即时 3 / 筛选 0")
            evidence["vue_composition"] = "compositionstart/input(isComposing) emitted 0; compositionend emitted 1"
        evidence["live_search"] = "input once, dedup same text, clear once"

    elif args.case == "filter-submit":
        require(counts(session) == (0, 0), "fresh counters")
        session.type(BAR_PH, "lake")
        time.sleep(0.15)
        require(counts(session) == (0, 0), "submit mode must not emit while typing")
        session.enter(BAR_PH)
        session.seen(READBACK_BAR + "lake | {}")
        session.seen("事件：即时 0 / 筛选 1")
        # Uncommitted draft survives filter change, and filter queries the CONFIRMED text "lake"!
        session.type(BAR_PH, "moun")
        session.press("图片")
        session.seen(READBACK_BAR + 'lake | {"kind":"image"}')
        session.seen("事件：即时 0 / 筛选 2")
        eventually(lambda: session.value(BAR_PH) == "moun", "uncommitted draft survives filter click")
        # Second group carries full filter map; draft still intact.
        session.press("远端")
        session.seen(READBACK_BAR + 'lake | {"kind":"image","source":"remote"}')
        session.seen("事件：即时 0 / 筛选 3")
        require(session.value(BAR_PH) == "moun", "draft survives second group filter")
        # Clear empties text and KEEPS filters.
        session.press("清除搜索")
        session.seen(READBACK_BAR + ' | {"kind":"image","source":"remote"}')
        session.seen("事件：即时 0 / 筛选 4")
        # Slow A -> fast B race: submit "slow" (240ms delay), immediately clear to "" (fast B),
        # wait for late A to arrive and verify stale drop >= 1 and fast B stays visible.
        session.type(BAR_PH, "slow")
        press_effect(session, "搜索", lambda tree: "查询中…" in tree)
        session.press("清除搜索")
        session.seen('筛选读回： | {"kind":"image","source":"remote"}')
        session.seen("旧结果丢弃 1")
        session.seen('结果：查询:|{"kind":"image","source":"remote"}')
        # Reset clears both text and all filters in one request.
        session.press("重置")
        session.seen(READBACK_BAR + " | {}")
        session.seen('"reason":"reset"')
        evidence["filter_submit"] = "submit, draft-kept-on-filter, full-map, clear-keeps-filters, slowA-fastB stale drop, reset"

    elif args.case == "states-config":
        session.press("设为加载")
        session.seen("查询中…")
        # While loading, user can still enter a new query (not locked).
        session.type(LIVE_PH, "during-load")
        session.seen(READBACK_LIVE + "during-load")
        session.press("设为空结果")
        session.seen("无匹配结果")
        session.press("设为错误")
        session.seen("无法加载结果")
        session.press("恢复就绪")
        session.seen("12 项")
        # Named config error locks edits and notifies once.
        session.press("错误配置")
        session.seen("search-filter: 筛选组 ID 重复")
        session.seen("配置错误 1")
        require(session.input_disabled(BAR_PH), "config error must lock FilterBar input")
        session.press("恢复配置")
        eventually(lambda: session.missing("search-filter:"), "restoring valid config clears error")
        require(not session.input_disabled(BAR_PH), "restoring valid config unlocks FilterBar")
        # Disabled locks both components.
        press_effect(session, "禁用切换", lambda tree: True, attempts=1, wait=0.01)
        session.wait(lambda tree: False, timeout=0.2) if False else None
        require(session.input_disabled(LIVE_PH) and session.input_disabled(BAR_PH), "disabled locks both fields")
        # The second toggle must land too: a dropped press would leave the fields disabled.
        for _ in range(4):
            session.press("禁用切换")
            if not session.input_disabled(LIVE_PH):
                break
        require(not session.input_disabled(LIVE_PH) and not session.input_disabled(BAR_PH), "re-enabling unlocks fields")
        evidence["states_config"] = "loading/empty/error/ready, named config error lock+recover, disabled toggle"

    elif args.case == "scope-remount":
        session.type(BAR_PH, "draft-keep")
        session.press("外部设置筛选")
        session.seen(READBACK_BAR + ' | {"kind":"image"}')
        eventually(lambda: session.value(BAR_PH) == "draft-keep", "external filter keeps uncommitted draft")
        session.press("切换 scope")
        session.seen("筛选 bar-b")
        eventually(lambda: session.value(BAR_PH) == "", "scope change rebaselines draft")
        # Unmount and remount must produce a fresh instanceToken.
        session.type(LIVE_PH, "before")
        session.seen(READBACK_LIVE + "before")
        t1 = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', session.snapshot())
        require(t1, "missing first instanceToken")
        session.press("卸载重开")
        eventually(lambda: session.missing("即时搜索（SearchField live）"), "unmounted")
        session.press("卸载重开")
        session.seen("即时搜索（SearchField live）")
        session.type(LIVE_PH, "after")
        session.seen(READBACK_LIVE + "after")
        t2 = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', session.snapshot())
        require(t2 and t2[1] != t1[1], f"remount reused instanceToken: {t1[1]}")
        evidence["scope_remount"] = {"token1": t1[1], "token2": t2[1]}

    elif args.case == "negative":
        require(counts(session) == (0, 0), "fresh counters")
        session.seen("视频")
        error, _ = session.call("autoui_action", allow_error=True, element_id="vnode_999999999", action="press")
        require(error, "bogus vnode accepted a press")
        disabled_opt = session.button_disabled("视频")
        session.stale(disabled_opt)
        session.press("错误配置")
        session.seen("search-filter: 筛选组 ID 重复")
        require(session.input_disabled(BAR_PH), "config error locks input")
        require(counts(session) == (0, 0), "negative controls must not mutate business state")
        evidence["negative"] = "bogus vnode, disabled option, and config-error lock rejected"

    elif args.case in ("visual", "visual-dark"):
        if args.case == "visual-dark":
            session.press("切换明暗")
            time.sleep(0.3)
        session.type(LIVE_PH, "季度财务报表汇总分析文档")
        session.seen(READBACK_LIVE + "季度财务报表汇总分析文档")
        session.type(BAR_PH, "湖泊风景")
        session.press("搜索")
        session.press("图片")
        if args.case == "visual":
            session.seen("2 项")
            shot = args.out_dir / "narrow-light.png"
            produced.append(session.capture(str(shot)))
            evidence["screenshots"] = ["narrow-light.png"]
        else:
            session.press("设为错误")
            session.seen("无法加载结果")
            shot = args.out_dir / "narrow-dark.png"
            produced.append(session.capture(str(shot)))
            evidence["screenshots"] = ["narrow-dark.png"]

    elif args.case == "file-manager":
        # Real 027-file-manager: navigate via ordinary address bar to isolated real directory
        # (notes.txt, report.pdf, photo.png, nested), then exercise live SearchField + clear.
        session.press("编辑地址")
        session.wait(lambda tree: "输入路径后回车..." in tree, timeout=2.5)
        session.type("输入路径后回车...", str(session.fm_home))
        press_effect(session, "跳转", lambda tree: "fm-data" in tree and '"4 个项目"' in tree)
        session.type(FM_PH, "notes")
        filtered = session.wait(lambda tree: '"1 个项目"' in tree, timeout=2.5)
        require("fm-data" in filtered, "live directory filter must not alter current path")
        press_effect(session, "清除目录搜索", lambda tree: '"4 个项目"' in tree)
        evidence["file_manager"] = "027 live SearchField filters real directory (4 -> 1 -> 4) without changing path"

    elif args.case == "asset-browser":
        # Real migrated examples/asset-picker -> AssetPicker -> AssetBrowser -> FilterBar.
        session.press("打开选择器")
        session.wait(lambda tree: "选择资源" in tree and "共 1003 项" in tree, timeout=3.0)
        # 1. Submit search for "Lake" -> 1 item, page=1.
        session.type(BAR_PH, "Lake")
        require("text=Lake" not in session.snapshot(), "submit mode must wait for 搜索/Enter")
        press_effect(session, "搜索", lambda tree: "text=Lake" in tree and "total=1" in tree)
        # 2. Uncommitted draft "draft_keep" survives kind filter switch ("图片类型");
        #    provider queries confirmed text "Lake" + kind=image, page=1.
        session.type(BAR_PH, "draft_keep")
        press_effect(session, "图片类型", lambda tree: "kind=image" in tree and "text=Lake" in tree and "page=1" in tree)
        snap = session.snapshot()
        require('value: "draft_keep"' in snap, "AssetBrowser draft must survive kind filter")
        # 3. Clear search keeps kind=image -> 5 image assets.
        press_effect(session, "清除搜索", lambda tree: "total=5" in tree and "kind=image" in tree and "text=Lake" not in tree)
        # Close the picker before shutting down: a window-close request behind an open
        # dialog is not honoured, so the cancel press is verified by the dialog leaving.
        press_effect(session, "取消", lambda tree: "确认选择" not in tree)
        evidence["asset_browser"] = "AssetPicker/AssetBrowser FilterBar submit, draft-kept-on-kind, clear-keeps-kind (1003 -> 1 -> 5)"

    elif args.case in ("exit", "reopen"):
        session.type(LIVE_PH, "lifecycle")
        session.seen(READBACK_LIVE + "lifecycle")
        token = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', session.snapshot())
        require(token, "missing application request receipt")
        evidence["emitted"] = token[1]
        if args.case == "exit":
            (args.out_dir / "exit-token.txt").write_text(token[1], encoding="utf-8")
        else:
            require(counts(session) == (1, 0), "reopened session must start from fresh counters")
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
            fm_home = seed_file_manager_dir(args.out_dir) if args.case == "file-manager" else None
            evidence = {}
            boot = time.monotonic()
            session = Native(args, report, 0, fm_home=fm_home)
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
    if args.backend == "vue" and args.case in ("negative", "file-manager", "asset-browser"):
        missing = "this case exercises native-only controls (MCP action refusal / VM directory & asset fixture)"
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
