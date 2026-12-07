#!/usr/bin/env python3
"""Exercise a source-bound DataTableView in real VM and Vue sessions."""
import argparse
from contextlib import contextmanager
import ctypes
from functools import partial
import hashlib
import http.client
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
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

from verify_collection_view import BrowserMcp, browser_button, browser_result
from verify_file_dialog import Session, free_port, owned_tree, processes, require, windows_for
from verify_pagination import bindable_port
from wayland_session import close_native_window_linux, native_vm_command, prepare_native_env

ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/data-table-view"
DATABASE = "examples/ui/026-database"
INPUTS = {
    DEMO: ("packages/data-table-view", "packages/pagination"),
    DATABASE: ("packages/data-table-view", "packages/pagination", "packages/tree-view", "packages/themes"),
}
IGNORED = {"gen", "target", "node_modules", ".am", ".auto", "__pycache__"}
CASES = {
    "sort": DEMO, "identity": DEMO, "keyboard": DEMO, "statuses": DEMO,
    "visual": DEMO, "remount": DEMO, "reopen": DEMO,
    "database": DATABASE, "database-scope": DATABASE, "business": DATABASE,
}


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
    source = file_hashes(ROOT, inputs)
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
    app = CASES[args.case]
    for path in (app, *INPUTS[app]):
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
        self.is_demo = CASES[args.case] == DEMO
        self.trace = []
        self.port = bindable_port(free_port())
        self.log = (self.out / f"native-{index}.log").open("wb")
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin), AUTOUI_MCP_PORT=str(self.port))
        env.pop("AUTOUI_TEST_FIXTURES", None)
        prepare_native_env(env)
        self.command = native_vm_command(args.auto_bin, args.ui_tool_bin)
        self.process = subprocess.Popen(self.command, cwd=self.out / "source" / CASES[args.case],
                                        env=env, stdout=self.log, stderr=subprocess.STDOUT,
                                        creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
        self.owned = {self.process.pid}
        try:
            deadline = time.monotonic() + 4
            while time.monotonic() < deadline:
                startup = Path(self.log.name).read_text(encoding="utf-8", errors="replace")
                listener = re.search(r"AutoUI MCP: listening on http://127\.0\.0\.1:(\d+)", startup)
                if listener:
                    self.port = int(listener[1])
                    break
                require(self.process.poll() is None, "native CLI exited during launch")
                time.sleep(.04)
            require(listener, "native MCP listener did not start")
            self.wait(lambda tree: "下一页" in tree, timeout=3)
            self.owned |= set(owned_tree(self.process.pid))
            self.windows = windows_for(self.owned)
            require(len(self.windows) == 1, f"expected a single owned window: {self.windows}")
        except BaseException:
            self.cleanup_failure()
            raise
        report["sessions"].append({"command": self.command, "pid": self.process.pid,
                                   "windows": self.windows, "mcp_port": self.port})

    def button(self, label):
        deadline = time.monotonic() + 1.8
        pattern = re.compile(r'button #(vnode_\d+) "([^"\n]*)" \{([^}]*)\}')
        while time.monotonic() < deadline:
            for match in pattern.finditer(self.snapshot()):
                visible, _, title = match[2].partition("\uee03")
                visible = visible.rsplit("\uee02", 1)[-1]
                if "disabled: true" not in match[3] and (visible == label or (not visible and title == label)):
                    return match[1]
            time.sleep(.045)
        raise AssertionError(f"missing enabled native button {label!r}")

    def choose_object(self, label):
        rows = {}
        for line in self.snapshot().splitlines():
            indent = len(line) - len(line.lstrip())
            row = re.match(r"\s*row #(vnode_\d+)", line)
            if row:
                rows[indent] = row[1]
            if re.search(r'text #\S+ "' + re.escape(label) + r'"(?: \{|$)', line):
                element = rows[max(level for level in rows if level < indent)]
                self.call("autoui_action", element_id=element, action="press")
                return
        raise AssertionError(f"database object is missing: {label}")

    def input(self, placeholder, value):
        self.seen(placeholder)
        match = re.search(r'input #(vnode_\d+) \{[^}]*placeholder: "' +
                          re.escape(placeholder) + '"', self.snapshot())
        require(match, f"missing live input {placeholder!r}")
        self.call("autoui_type", element_id=match[1], text=value)

    def rows(self):
        return re.findall(r'button #\S+ "(\d+)\uee03\1"', self.snapshot())

    def seen(self, marker):
        self.wait(lambda tree: marker in tree, timeout=2)

    def missing(self, marker):
        return marker not in self.snapshot()

    def stale(self, element):
        error, reply = self.call("autoui_action", allow_error=True, element_id=element, action="press")
        require(error and "not found" in reply.lower(), reply)

    def capture(self, name):
        self.screenshot(Path(name).stem)

    def assert_column_geometry(self, heading, first_row_id, columns):
        def cell_rects(lines, marker):
            for index, line in enumerate(lines):
                row = re.match(r"( +)row #\S+ @rect\(", line)
                if not row:
                    continue
                indent = len(row[1])
                end = index + 1
                while end < len(lines) and len(lines[end]) - len(lines[end].lstrip()) > indent:
                    end += 1
                if not any(marker in child for child in lines[index + 1:end]):
                    continue
                pattern = " " * (indent + 2) + r"container #\S+ @rect\((\d+),(\d+),(\d+),(\d+)\)"
                rects = [tuple(map(int, match.groups())) for child in lines[index + 1:end]
                         if (match := re.match(pattern, child))]
                if rects:
                    return rects
            return []

        deadline = time.monotonic() + 1
        while True:
            snapshot = self.call("autoui_snapshot", include_styles=False, include_bounds=True)
            lines = snapshot.splitlines()
            header = cell_rects(lines, f'"{heading}')
            body = cell_rects(lines, f'"{first_row_id}\uee03{first_row_id}"')
            if header and body:
                break
            require(time.monotonic() < deadline, f"missing layout bounds for {heading}: {[header, body]}")
            time.sleep(.04)
        for row in (header, body):
            require(len(row) == columns and all(w > 0 and h > 0 for _, _, w, h in row), row)
            require(max(y for _, y, _, _ in row) < min(y + h for _, y, _, h in row), row)
            require(all(left[0] + left[2] <= right[0] + 1 for left, right in zip(row, row[1:])), row)
        require(all(abs(th[0] - td[0]) <= 1 and abs(th[2] - td[2]) <= 1
                    for th, td in zip(header, body)), [header, body])
        return {"header": header, "first_row": body}

    def close(self, check_refusal=False):
        if self.is_demo or "Exit Database" in self.snapshot():
            try:
                self.press("Exit demo" if self.is_demo else "Exit Database")
            except (http.client.RemoteDisconnected, ConnectionResetError):
                pass
        else:
            self.close_window()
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

    def press(self, label):
        self.call("autoui_action", element_id=self.button(label), action="press")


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

    def browser_target(self, tool, label, ref, **arguments):
        if "target" in self.tool_schemas[tool]:
            result = self.browser.call(tool, target=ref, **arguments)
        else:
            result = self.browser.call(tool, element=label, ref=ref, **arguments)
        self.remember_snapshot(result)
        return result

    def snapshot(self):
        if self.page:
            return self.page.locator("body").inner_text(timeout=1500)
        if not self.last_snapshot:
            self.remember_snapshot(self.browser.call("browser_snapshot"))
            require(self.last_snapshot, "browser MCP returned no readable snapshot")
        return self.last_snapshot

    def readback(self):
        if self.page:
            return self.snapshot()
        return self.browser.evaluate("() => document.body.innerText")

    def button(self, label):
        if self.page:
            return self.page.get_by_role("button", name=label, exact=True).element_handle(timeout=1500)
        try:
            return browser_button(self.snapshot(), label)
        except IndexError:
            self.last_snapshot = ""
            try:
                return browser_button(self.snapshot(), label)
            except IndexError as error:
                raise AssertionError(f"missing live browser button {label!r}") from error

    def press(self, label):
        element = self.button(label)
        if self.page:
            element.click(timeout=1500)
        else:
            self.browser_target("browser_click", label, element)

    def choose_object(self, label):
        if self.page:
            self.page.get_by_text(label, exact=True).first.click(timeout=1500)
        else:
            for line in self.snapshot().splitlines():
                if re.search(r": " + re.escape(label) + r"(?:\s+\[ref=\w+\])?$", line):
                    reference = re.search(r"\[ref=(\w+)\]", line)
                    if reference is None:
                        continue
                    ref = reference[1]
                    self.browser_target("browser_click", label, ref)
                    return
            raise AssertionError(f"database object is missing: {label}")

    def rows(self):
        query = "() => Array.from(document.querySelectorAll('tbody button[title]'), el => el.getAttribute('title'))"
        return self.page.evaluate(query) if self.page else self.browser.evaluate(query)

    def database_layout(self, out_dir):
        page = self.page
        wide = page.evaluate("""async () => {
            const table = document.querySelector('table');
            const header = [...table.tHead.rows[0].cells];
            const rows = [...table.tBodies[0].rows];
            const textRight = element => {
                const range = document.createRange();
                range.selectNodeContents(element);
                return range.getBoundingClientRect().right;
            };
            const long = rows[5].cells[1].querySelector('span');
            const cell = long.parentElement.getBoundingClientRect();
            const box = long.getBoundingClientRect();
            const active = document.activeElement;
            await new Promise(requestAnimationFrame);
            await Promise.allSettled(rows[0].getAnimations().map(animation => animation.finished));
            return {
                priceDelta: Math.abs(textRight(header[3].querySelector('button')) -
                    textRight(rows[0].cells[3].querySelector('span'))),
                stockDelta: Math.abs(textRight(header[4].querySelector('button')) -
                    textRight(rows[0].cells[4].querySelector('span'))),
                clipped: long.scrollWidth > long.clientWidth &&
                    getComputedStyle(long).textOverflow === 'ellipsis' &&
                    box.left >= cell.left && box.right <= cell.right &&
                    long.title === long.textContent,
                selected: table.querySelector('button[aria-pressed="true"]')?.title ?? "",
                focused: active.title,
                selectedFill: getComputedStyle(rows[0]).backgroundColor,
                otherFill: getComputedStyle(rows[2]).backgroundColor,
            };
        }""")
        require(wide["priceDelta"] <= 1 and wide["stockDelta"] <= 1 and wide["clipped"], wide)
        require((wide["selected"], wide["focused"]) == ("3", "1") and
                wide["selectedFill"] != wide["otherFill"], wide)
        self.capture(str(out_dir / "wide.png"))

        page.set_viewport_size({"width": 420, "height": 560})
        narrow = page.evaluate("""() => {
            const table = document.querySelector('table');
            const viewport = table.closest('[data-reka-scroll-area-viewport]');
            const pager = [...document.querySelectorAll('button')].filter(el =>
                ['首页', '上一页', '下一页', '末页'].includes(el.title) ||
                (!el.id && ['10', '25', '50'].includes(el.textContent.trim()))
            );
            const allVisible = pager.every(el => {
                const {left, top, right, bottom} = el.getBoundingClientRect();
                return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight;
            });
            return {allVisible, buttons: pager.length, viewport: viewport.clientWidth,
                content: viewport.scrollWidth, pageOverflow: document.documentElement.scrollWidth > innerWidth};
        }""")
        require(narrow["buttons"] == 7 and narrow["allVisible"] and not narrow["pageOverflow"] and
                narrow["content"] > narrow["viewport"] > 0, narrow)
        self.capture(str(out_dir / "narrow.png"))
        viewport = page.locator("[data-reka-scroll-area-viewport]")
        viewport.hover(timeout=1500)
        page.mouse.wheel(600, 0)
        page.wait_for_function("""() => {
            const table = document.querySelector('table');
            const viewport = table.closest('[data-reka-scroll-area-viewport]');
            const lastColumn = table.tHead.rows[0].cells[5].getBoundingClientRect();
            return viewport.scrollLeft > 0 && lastColumn.right <= viewport.getBoundingClientRect().right + 1;
        }""", timeout=1500)
        self.capture(str(out_dir / "narrow-last-column.png"))
        return {"wide": wide, "narrow": narrow}

    def row_text_contrast(self):
        query = """async () => {
            const row = document.querySelector('tbody tr');
            const samples = [row.querySelector('button'), row.cells[1].firstElementChild || row.cells[1]];
            await new Promise(requestAnimationFrame);
            const transitions = samples.flatMap(element => element.getAnimations());
            if (transitions.length) {
                await Promise.race([
                    Promise.allSettled(transitions.map(transition => transition.finished)),
                    new Promise(resolve => setTimeout(resolve, 500)),
                ]);
            }
            const canvas = document.createElement('canvas');
            const context = canvas.getContext('2d', {willReadFrequently: true});
            const luminance = () => {
                const pixels = Array.from(context.getImageData(0, 0, 1, 1).data).slice(0, 3);
                const linear = pixels.map(value => {
                    const channel = value / 255;
                    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
                });
                return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
            };
            return samples.map(element => {
                const layers = [];
                for (let ancestor = element; ancestor; ancestor = ancestor.parentElement) {
                    layers.unshift(getComputedStyle(ancestor).backgroundColor);
                }
                context.fillStyle = '#fff';
                context.fillRect(0, 0, 1, 1);
                for (const layer of layers) {
                    context.fillStyle = layer;
                    context.fillRect(0, 0, 1, 1);
                }
                const background = luminance();
                context.fillStyle = getComputedStyle(element).color;
                context.fillRect(0, 0, 1, 1);
                const foreground = luminance();
                return (Math.max(foreground, background) + 0.05) / (Math.min(foreground, background) + 0.05);
            });
        }"""
        ratios = self.page.evaluate(query) if self.page else self.browser.evaluate(query)
        require(min(ratios) >= 4.5, f"table row text contrast is too low: {ratios}")
        return ratios

    def seen(self, marker):
        if self.page:
            self.page.get_by_text(marker, exact=False).first.wait_for(timeout=1800)
        elif marker not in self.snapshot():
            self.last_snapshot = ""
            require(marker in self.snapshot(), f"missing rendered app state {marker!r}")

    def missing(self, marker):
        return marker not in self.snapshot()

    def stale(self, element):
        from playwright.sync_api import Error
        if self.page:
            try:
                element.click(timeout=700)
            except Error as error:
                require("detached" in str(error).lower() or "not attached" in str(error).lower(), str(error))
                return
            raise AssertionError("the detached action still worked")
        try:
            self.browser_target("browser_click", "obsolete table row", element)
        except AssertionError:
            return
        raise AssertionError("the browser MCP provider accepted an obsolete row reference")

    def input(self, placeholder, value):
        if self.page:
            self.page.get_by_placeholder(placeholder).fill(value, timeout=1500)
        else:
            matches = [line for line in self.snapshot().splitlines()
                       if placeholder in line and "textbox" in line and "[ref=" in line]
            require(len(matches) == 1, f"missing current browser input: {placeholder}")
            ref = re.search(r"\[ref=(\w+)\]", matches[0])[1]
            self.browser_target("browser_type", placeholder, ref, text=value)

    def browser_statuses(self, steps):
        # Exercise normal Playwright clicks inside the actual MCP provider.
        # Batch the short sequence to avoid fetching an interleaved snapshot
        # of every intermediate frame from the provider.
        code = """async (page) => {
            const steps = STEPS;
            const observe = async (label) => {
                await page.getByText(label, {exact: false}).first().waitFor({timeout: 1500});
            };
            for (const [button, message] of steps) {
                await page.getByRole('button', {name: button, exact: true}).click({timeout: 1500});
                if (message) {
                    await observe(message);
                    if (await page.locator('tbody button').count()) {
                        throw new Error(button + ' exposed actionable rows');
                    }
                } else {
                    await page.locator('tbody button[title="2"]').waitFor({timeout: 1500});
                    await page.locator('tbody button[title="10"]').waitFor({timeout: 1500});
                }
            }
            return steps.filter(step => step[1]).map(step => step[1]);
        }""".replace("STEPS", json.dumps(steps))
        tool = ("browser_run_code" if "browser_run_code" in self.tool_schemas
                else "browser_run_code_unsafe")
        result = browser_result(self.browser.call(tool, code=code, reply_timeout=6))
        require(result == [message for _, message in steps if message], f"invalid MCP status readback: {result!r}")
        return result

    def browser_steps(self, steps):
        tool = next((name for name in ("browser_run_code", "browser_run_code_unsafe")
                     if name in self.tool_schemas), None)
        if not self.browser or tool is None:
            return False
        code = """async (page) => {
            const steps = STEPS;
            for (const [action, value] of steps) {
                if (action === 'press') {
                    await page.getByRole('button', {name: value, exact: true}).click({timeout: 1500});
                } else if (action === 'seen') {
                    await page.getByText(value, {exact: false}).first().waitFor({timeout: 1500});
                } else if (action === 'rows') {
                    await page.waitForFunction(expected => {
                        const rows = Array.from(document.querySelectorAll('tbody button[title]'),
                            element => element.getAttribute('title'));
                        return rows.length === expected.length && rows.every((id, index) => id === expected[index]);
                    }, value, {timeout: 1800});
                } else {
                    throw new Error('Unknown product step: ' + action);
                }
            }
            return steps.length;
        }""".replace("STEPS", json.dumps(steps))
        self.last_snapshot = ""
        result = browser_result(self.browser.call(tool, code=code, reply_timeout=6))
        require(result == len(steps), f"incomplete MCP product steps: {result!r}")
        return True

    def key(self, key):
        if self.page:
            self.page.keyboard.press(key)
        else:
            result = self.browser.call("browser_press_key", key=key)
            self.remember_snapshot(result)

    def capture(self, name):
        if self.page:
            self.page.screenshot(path=name, timeout=2200)
        else:
            self.browser.call("browser_take_screenshot", type="png", filename=Path(name).name)


class QuietHttp(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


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
                page = browser.new_page(viewport={"width": 420 if args.case in ("statuses", "visual") else 1150, "height": 560 if args.case in ("statuses", "visual") else 820})
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.goto(url, timeout=4500)
                report["sessions"].append({"command": "Playwright Chromium", "url": url, "version": browser.version})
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
                "clientInfo": {"name": "data-table-view-product", "version": "1"}})
            session["provider"] = init.get("serverInfo")
            browser.write({"method": "notifications/initialized"})
            browser.call("browser_resize", width=420 if args.case in ("statuses", "visual") else 1150,
                         height=560 if args.case in ("statuses", "visual") else 820)
            browser.call("browser_navigate", url=url)
            tools = browser.request("tools/list", {})["tools"]
            schemas = {tool["name"]: tool["inputSchema"].get("properties", {}) for tool in tools}
            yield Vue(browser=browser, tool_schemas=schemas, output_dir=args.out_dir)
            if "browser_close" in schemas:
                browser.call("browser_close", reply_timeout=2.5)
        finally:
            browser.close()
        require(browser.process.returncode == 0, "browser MCP provider did not exit normally")


def assert_rows(session, expected):
    deadline = time.monotonic() + 1.8
    while time.monotonic() < deadline:
        actual = session.rows()
        if actual == expected:
            return
        time.sleep(.04)
    raise AssertionError(f"expected table row IDs {expected}, actual {actual}")


def instance_token(session):
    body = session.readback() if isinstance(session, Vue) else session.snapshot()
    packet = re.search(r'"instanceToken"\s*:\s*"([^"]+)"', body)
    require(packet, "missing application request receipt")
    return packet[1]


def run_steps(session, steps):
    if isinstance(session, Vue) and session.browser_steps(steps):
        return
    for action, value in steps:
        if action == "rows":
            assert_rows(session, value)
        elif action == "press":
            session.press(value)
        elif action == "seen":
            session.seen(value)
        else:
            raise ValueError(f"unknown product step {action!r}")


def run_case(args, session, evidence):
    if args.case == "sort":
        assert_rows(session, ["2", "10"])
        session.press("Amount")
        assert_rows(session, ["2", "3"])
        session.press("下一页")
        assert_rows(session, ["10", "20"])
        session.seen("Application page 2")
        session.press("Amount ↑")
        assert_rows(session, ["20", "10"])
        session.press("下一页")
        assert_rows(session, ["3", "2"])
        evidence["ordering"] = ["asc [2,3]/[10,20]", "desc [20,10]/[3,2]"]
    elif args.case == "identity":
        assert_rows(session, ["2", "10"])
        session.press("10")
        session.seen("selected 10 events 1")
        stale = session.button("10")
        old_next = session.button("下一页")
        session.press("Same revision")
        assert_rows(session, ["2", "30"])
        session.stale(stale)
        session.stale(old_next)
        session.seen("selected 10 events 1")
        session.press("30")
        session.seen("selected 30 events 2")
        evidence["stale"] = "old row rejected with no app write; current row accepted at unchanged revision"
    elif args.case == "keyboard":
        session.press("2")
        session.seen("selected 2 events 1")
        session.key("ArrowDown")
        session.seen("selected 2 events 1")
        session.key("Enter")
        session.seen("selected 10 events 2")
    elif args.case == "visual":
        assert_rows(session, ["2", "10"])
        session.seen("完整的中文表格列名")
        if isinstance(session, Native):
            evidence["light_columns"] = session.assert_column_geometry("Amount", "2", 3)
        else:
            evidence["light_row_contrast"] = session.row_text_contrast()
        session.capture(str(args.out_dir / "light.png"))
        session.press("Theme")
        if isinstance(session, Native):
            evidence["dark_columns"] = session.assert_column_geometry("Amount", "2", 3)
        else:
            evidence["dark_row_contrast"] = session.row_text_contrast()
        session.capture(str(args.out_dir / "dark.png"))
    elif args.case == "statuses":
        steps = (
            ("Duplicate row", "duplicate_row_id"), ("Ready", ""),
            ("Duplicate column", "duplicate_column_key"), ("Ready", ""),
            ("Loading", "正在加载数据"), ("Error", "Demo load failed"),
            ("Empty", "没有数据"), ("Ready", ""),
        )
        if isinstance(session, Vue) and session.browser and (
            "browser_run_code" in session.tool_schemas or "browser_run_code_unsafe" in session.tool_schemas
        ):
            evidence["states"] = session.browser_statuses(steps)
        else:
            for label, marker in steps:
                session.press(label)
                if marker:
                    session.seen(marker)
                    require(not session.rows(), f"{label} exposed actionable rows")
                else:
                    assert_rows(session, ["2", "10"])
    elif args.case in ("remount", "reopen"):
        session.press("10")
        session.seen("selected 10 events 1")
        evidence["emitted"] = instance_token(session)
        if args.case == "remount":
            session.press("Mount table")
            assert_rows(session, [])
            session.press("Mount table")
            assert_rows(session, ["2", "10"])
            session.press("2")
            session.seen("selected 2 events 2")
            require(instance_token(session) != evidence["emitted"], "remount reused the prior token")
    elif args.case == "database":
        session.choose_object("products")
        sorted_products = ["3", "1", "2", "11", "5", "4", "6", "7", "10", "12"]
        run_steps(session, (
            ("seen", "Unit Price"), ("rows", [str(i) for i in range(1, 11)]),
            ("press", "Unit Price"), ("rows", sorted_products),
        ))
        if isinstance(session, Native):
            session.capture(str(args.out_dir / "wide.png"))
            evidence["native_columns"] = session.assert_column_geometry("Unit Price", "3", 6)
        elif session.page:
            session.press("3")
            session.key("ArrowDown")
            evidence["layout"] = session.database_layout(args.out_dir)
        run_steps(session, (("press", "下一页"), ("rows", ["8", "9"])))
        if isinstance(session, Vue) and session.page:
            session.capture(str(args.out_dir / "narrow-page2.png"))
            session.press("25")
            assert_rows(session, [*sorted_products, "8", "9"])
            session.capture(str(args.out_dir / "narrow-size25.png"))
            session.page.locator("button:not([id])").filter(has_text=re.compile(r"^10$")).click(timeout=1500)
            assert_rows(session, sorted_products)
            session.page.set_viewport_size({"width": 1150, "height": 820})
            session.press("下一页")
            assert_rows(session, ["8", "9"])
        run_steps(session, (
            ("press", "8"), ("press", "Open selected record"),
            ("seen", "Record 8 · Northwoods Cranberry Sauce"),
            ("press", "Product Name"), ("rows", ["3", "1", "2", "4", "5", "6", "10", "9", "8", "11"]),
            ("press", "下一页"), ("rows", ["12", "7"]),
        ))
    elif args.case == "database-scope":
        old_row = session.button("2")
        session.choose_object("regions")
        session.seen("Data unavailable for regions")
        session.stale(old_row)
        require(not session.rows(), "the unavailable table exposed rows")
        session.choose_object("orders")
        run_steps(session, (
            ("seen", "Order ID"), ("press", "10248"),
            ("press", "Open selected record"), ("seen", "Record 10248 · VINET"),
        ))
    else:
        run_steps(session, (
            ("press", "Schema"), ("seen", "Column Definitions"),
            ("press", "SQL"), ("press", "Error Syntax Test"),
            ("press", "▶ Run SQL (Ctrl+Enter)"), ("seen", "SQL Execution Error"),
            ("press", "Customers LIMIT 20"), ("press", "▶ Run SQL (Ctrl+Enter)"),
            ("seen", "Query OK"), ("press", "Data"), ("press", "+ Add Row"),
        ))
        session.input("Company / Name", "PLAN127 Customer")
        run_steps(session, (
            ("press", "Save Record"), ("seen", "1 row staged for insert"),
            ("press", "✓ Commit"), ("seen", "Transaction COMMITTED"),
        ))


def run(args):
    report = {"backend": args.backend, "driver": args.driver, "case": args.case,
              "platform": sys.platform, "sessions": [], "result": "not_run"}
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
        if args.backend == "native":
            for index in range(2 if args.case == "reopen" else 1):
                evidence = {}
                session = Native(args, report, index)
                try:
                    run_case(args, session, evidence)
                    session.close(check_refusal=args.case == "reopen" and index == 0)
                except BaseException:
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
        if args.case == "reopen":
            require(visits[0]["emitted"] != visits[1]["emitted"], "remount reused the prior instance token")
        report["assertions"] = visits
        report["result"] = "pass"
    except ValueError as error:
        report["error"] = str(error)
    except Exception as error:
        report.update(result="fail", error=repr(error))
    finally:
        report["elapsed_seconds"] = time.monotonic() - started
        if report["result"] == "pass" and report["elapsed_seconds"] > 10:
            report.update(result="fail", error="the product case exceeded 10 seconds")
        (args.out_dir / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(report["result"], report["elapsed_seconds"], report.get("error", ""))
    return 0 if report["result"] == "pass" else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auto-bin", required=True, type=Path)
    parser.add_argument("--ui-tool-bin", required=True, type=Path)
    parser.add_argument("--out-dir", required=True, type=Path)
    parser.add_argument("--backend", required=True, choices=("native", "vue"))
    parser.add_argument("--case", required=True, choices=CASES)
    parser.add_argument("--driver", choices=("playwright", "mcp"), default="mcp")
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
    return run(args)


if __name__ == "__main__":
    raise SystemExit(main())
