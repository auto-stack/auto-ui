#!/usr/bin/env python3
"""Exercise SearchableSelect (PLAN-137) in real native VM and Vue sessions.

Exit codes: 0 pass, 1 fail, 2 not_run.

  python tests/product/verify_searchable_select.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <out> --backend native --case <case> [--prepare]
  python tests/product/verify_searchable_select.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <out> --backend vue --case <case> [--prepare] \
      [--driver playwright|mcp --browser-mcp-config <config>]
"""
import argparse
from contextlib import contextmanager
from functools import partial
import hashlib
from http.server import ThreadingHTTPServer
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
from verify_file_dialog import Session, require, windows_for
from verify_pagination import bindable_port
from verify_search_field_and_filter_bar import owned_tree
from wayland_session import close_native_window_linux, native_vm_command, prepare_native_env

PLAN = "PLAN-137"
REVISION = 2
ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/searchable-select"
NARROW = "examples/searchable-select-narrow"
AUTOCHARTS = "examples/searchable-select-autocharts"

INPUTS = {
    DEMO: ("packages/searchable-select", "packages/themes"),
    NARROW: ("packages/searchable-select", "packages/themes"),
    AUTOCHARTS: ("packages/searchable-select", "packages/themes"),
}

CASES = {
    "duplicate-select": DEMO,
    "keyboard-ime": DEMO,
    "instances-stale-errors": DEMO,
    "autocharts-csv": AUTOCHARTS,
    "visual-light": NARROW,
    "visual-dark": NARROW,
    "exit": DEMO,
    "reopen": DEMO,
}


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()[:16]


def tree_digest(root: Path) -> str:
    h = hashlib.sha256()
    for p in sorted(root.rglob("*")):
        if p.is_file() and not any(part in ("gen", "node_modules", "dist", "target", ".git", ".auto_cache", "build", ".am", "tmp") for part in p.parts):
            h.update(str(p.relative_to(root)).encode("utf-8"))
            h.update(p.read_bytes())
    return h.hexdigest()[:16]


def copy_tree(src: Path, dst: Path):
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(
        src,
        dst,
        ignore=shutil.ignore_patterns("gen", "node_modules", "dist", "target", ".git"),
    )


def generated_app(args) -> Path:
    return args.out_dir / "source" / CASES[args.case] / "gen" / "front" / "vue"


def manifest_path(args) -> Path:
    return args.out_dir / f"prepare-{args.backend}-{CASES[args.case].replace('/', '_')}.json"


def run_cmd(cmd, cwd, env, timeout=60):
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"command failed ({proc.returncode}): {cmd}\n{proc.stdout}")
    return proc.stdout


def prepare_case(args):
    args.out_dir.mkdir(parents=True, exist_ok=True)
    app_rel = CASES[args.case]
    src_root = args.out_dir / "source"
    copy_tree(ROOT / app_rel, src_root / app_rel)
    for dep in INPUTS[app_rel]:
        copy_tree(ROOT / dep, src_root / dep)

    app_dir = src_root / app_rel
    env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
    vue_digest = ""
    if args.backend == "vue":
        run_cmd([str(args.auto_bin), "gen"], cwd=app_dir, env=env, timeout=60)
        gen_dir = app_dir / "gen" / "front" / "vue"
        require(gen_dir.is_dir(), f"missing generated vue dir: {gen_dir}")
        pnpm_cmd = "pnpm.cmd" if os.name == "nt" else "pnpm"
        if not (gen_dir / "node_modules").exists():
            run_cmd([pnpm_cmd, "install", "--no-frozen-lockfile"], cwd=gen_dir, env=env, timeout=180)
        run_cmd([pnpm_cmd, "build"], cwd=gen_dir, env=env, timeout=90)
        dist_index = gen_dir / "dist" / "index.html"
        require(dist_index.is_file(), f"missing built dist/index.html: {dist_index}")
        vue_digest = sha256_file(dist_index)

    manifest = {
        "plan": PLAN,
        "revision": REVISION,
        "backend": args.backend,
        "case": args.case,
        "app": app_rel,
        "auto_bin": str(args.auto_bin),
        "ui_tool_bin": str(args.ui_tool_bin),
        "source_digest": tree_digest(src_root / app_rel),
        "pkg_digest": tree_digest(src_root / "packages" / "searchable-select"),
        "vue_dist_digest": vue_digest,
        "prepared_at": time.strftime("%Y-%m-%dT%H:%M:%S"),
    }
    manifest_path(args).write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps({"prepared": manifest}, ensure_ascii=False))


def verify_prepared(args):
    mp = manifest_path(args)
    require(mp.is_file(), f"missing prepare manifest (run --prepare first): {mp}")
    m = json.loads(mp.read_text(encoding="utf-8"))
    src_root = args.out_dir / "source"
    require(m["source_digest"] == tree_digest(src_root / CASES[args.case]), "prepared source digest mismatch")
    require(m["pkg_digest"] == tree_digest(src_root / "packages" / "searchable-select"), "prepared package digest mismatch")
    if args.backend == "vue":
        dist_index = generated_app(args) / "dist" / "index.html"
        require(dist_index.is_file(), f"missing vue dist: {dist_index}")
        require(m["vue_dist_digest"] == sha256_file(dist_index), "prepared vue dist digest mismatch")


class Native(Session):
    def node(self, label, kind="button"):
        matches = []
        for node_id, raw in re.findall(r"\b" + kind + r' #((?:vnode|aura)_\d+) "([^"\n]*)"', self.snapshot()):
            visible, _, title = raw.partition("\uee03")
            visible = visible.rsplit("\uee02", 1)[-1]
            if visible == label or title == label:
                matches.append(node_id)
        require(len(matches) == 1, f"Expected one current {kind}: {label}; found {matches}")
        return matches[0]

    def input(self, placeholder, value):
        match = re.search(
            r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "' + re.escape(placeholder) + r'"',
            self.snapshot(),
        )
        require(match, f"Missing live input: {placeholder}")
        self.call("autoui_type", element_id=match[1], text=str(value))

    def __init__(self, args, report, index):
        self.out = args.out_dir
        self.index = index
        self.trace = []
        self.port = bindable_port(19400 + (os.getpid() % 400) * 3)
        self.log = (self.out / f"native-{index}.log").open("wb")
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
            deadline = time.monotonic() + 5.5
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
            time.sleep(0.35)
            app = CASES[args.case]
            if app == AUTOCHARTS:
                self.wait(lambda t: "载入CSV" in t, timeout=4.0)
            elif app == NARROW:
                self.wait(lambda t: "窄窗选择框" in t, timeout=4.0)
            else:
                self.wait(lambda t: "应用读回" in t, timeout=4.0)
            win_deadline = time.monotonic() + 1.5
            self.windows = []
            while time.monotonic() < win_deadline:
                self.owned |= set(owned_tree(self.process.pid))
                self.windows = windows_for(self.owned)
                if len(self.windows) == 1:
                    break
                time.sleep(0.05)
            require(len(self.windows) == 1, f"expected a single owned window: {self.windows}")
            report["sessions"].append({"command": self.command, "port": self.port, "pid": self.process.pid})
        except BaseException:
            self.close(expect_exit=False)
            raise

    def close_window(self):
        import ctypes

        if not self.windows:
            return
        window = self.windows[0]
        handle = window["handle"]
        if os.name == "nt":
            user = ctypes.windll.user32
            user.GetWindowThreadProcessId.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulong)]
            user.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
            owner = ctypes.c_ulong()
            user.GetWindowThreadProcessId(handle, ctypes.byref(owner))
            if owner.value == window["pid"]:
                user.PostMessageW(handle, 0x0010, 0, 0)
        else:
            close_native_window_linux(self.process, self.owned)

    def close(self, expect_exit=False):
        try:
            if not expect_exit and self.process.poll() is None:
                try:
                    if "退出" in self.snapshot():
                        self.press("退出")
                    else:
                        self.close_window()
                except Exception:
                    self.close_window()
            if self.process.poll() is None:
                try:
                    self.process.wait(timeout=3.0)
                except subprocess.TimeoutExpired:
                    for pid in sorted(self.owned, reverse=True):
                        if os.name == "nt":
                            subprocess.run(["taskkill", "/F", "/PID", str(pid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                        else:
                            try:
                                os.kill(pid, 9)
                            except OSError:
                                pass
                    self.process.wait(timeout=1.5)
            if expect_exit:
                require(self.process.poll() == 0, f"expected clean exit, got {self.process.poll()}")
        finally:
            self.log.close()
        with socket.socket() as probe:
            probe.settimeout(0.4)
            require(probe.connect_ex(("127.0.0.1", self.port)) != 0, f"MCP port {self.port} still open")
        require(not windows_for(self.owned), f"owned windows lingered after exit: {windows_for(self.owned)}")


class VueSession:
    def __init__(self, page=None, browser=None, tool_schemas=None, output_dir=None):
        self.page = page
        self.browser = browser
        self.tool_schemas = tool_schemas or {}
        self.output_dir = output_dir

    def snapshot(self) -> str:
        if self.page:
            return self.page.locator("body").inner_text()
        return str(self.browser.call("browser_snapshot"))

    def wait(self, predicate, timeout=3.0):
        deadline = time.monotonic() + timeout
        last = ""
        while time.monotonic() < deadline:
            last = self.snapshot()
            if (predicate(last) if callable(predicate) else predicate in last):
                return last
            time.sleep(0.04)
        raise AssertionError(f"timed out waiting for UI; tail={last[-400:]}")

    def seen(self, text: str, timeout=3.0):
        return self.wait(text, timeout=timeout)

    def press(self, label: str):
        if self.page:
            btn = self.page.get_by_role("button", name=label).first
            btn.click()
            return
        raise NotImplementedError("browser MCP press not implemented")

    def click_id(self, el_id: str):
        if self.page:
            self.page.locator(f"[id='{el_id}']").click()
            return
        raise NotImplementedError("browser MCP click_id not implemented")

    def type_placeholder(self, ph: str, text: str):
        if self.page:
            loc = self.page.get_by_placeholder(ph).first
            loc.fill(text)
            return
        raise NotImplementedError("browser MCP type not implemented")

    def screenshot(self, path: Path):
        if self.page:
            self.page.screenshot(path=str(path))
            return path
        raise NotImplementedError("browser MCP screenshot not implemented")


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
    with socket.socket() as probe:
        probe.settimeout(0.4)
        require(probe.connect_ex(("127.0.0.1", port)) != 0, "Vue service did not release its port")


@contextmanager
def vue_session(args, report, url, index):
    if args.driver == "playwright":
        from playwright.sync_api import sync_playwright

        with sync_playwright() as engine:
            browser = engine.chromium.launch()
            try:
                narrow = args.case in ("visual-light", "visual-dark")
                page = browser.new_page(viewport={"width": 420 if narrow else 780, "height": 560 if narrow else 720})
                errors = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.goto(url, timeout=7000)
                report["sessions"].append({"command": "Playwright Chromium", "url": url, "version": browser.version})
                yield VueSession(page=page)
                require(not errors, errors)
            finally:
                browser.close()
        return

    with (args.out_dir / f"browser-mcp-{index}.log").open("w", encoding="utf-8") as log:
        config = json.loads(args.browser_mcp_config.read_text(encoding="utf-8-sig"))
        browser = BrowserMcp(config, log, args.out_dir)
        try:
            browser.request(
                "initialize",
                {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {"name": "searchable-select-product", "version": "1"},
                },
            )
            browser.write({"method": "notifications/initialized"})
            browser.call("browser_navigate", url=url)
            tools = browser.request("tools/list", {})["tools"]
            schemas = {t["name"]: t["inputSchema"].get("properties", {}) for t in tools}
            yield VueSession(browser=browser, tool_schemas=schemas, output_dir=args.out_dir)
        finally:
            browser.close()


def press_effect(session, label, settled, attempts=4, wait=0.8):
    for attempt in range(attempts):
        try:
            session.press(label)
        except (AssertionError, urllib.error.URLError):
            pass
        try:
            session.wait(settled, timeout=wait)
            return
        except AssertionError:
            if attempt == attempts - 1:
                raise


def run_case(args, s, evidence, produced):
    is_native = isinstance(s, Native)
    case = args.case

    if case == "duplicate-select":
        if is_native:
            press_effect(s, "请选择列…", lambda t: "类别 · 来源 A" in t and "类别 · 来源 B" in t)
            press_effect(s, "类别 · 来源 A", lambda t: "primary=col-a rev=1 events=1" in t)
            press_effect(s, "主选择框", lambda t: "类别 · 来源 B" in t)
            press_effect(s, "类别 · 来源 B", lambda t: "primary=col-b rev=2 events=2" in t)
            press_effect(s, "清除主选择", lambda t: "primary= rev=3 events=3 reason=clear" in t)
        else:
            s.click_id("demo-primary-trigger")
            s.seen("来源 A")
            s.page.locator("[id$='-opt-col-a']").click()
            s.seen("primary=col-a rev=1 events=1")
            s.click_id("demo-primary-trigger")
            s.seen("来源 B")
            s.page.locator("[id$='-input']").press("ArrowDown")
            s.page.locator("[id$='-input']").press("Enter")
            s.seen("primary=col-b rev=2 events=2")
            s.page.get_by_title("清除主选择").click()
            s.seen("primary= rev=3 events=3 reason=clear")

    elif case == "keyboard-ime":
        if is_native:
            press_effect(s, "请选择列…", lambda t: "类别 · 来源 A" in t)
            s.input("搜索列名或来源…", "不存在的选项")
            s.wait(lambda t: "无匹配结果" in t)
            press_effect(s, "主选择框", lambda t: "无匹配结果" not in t and "primary= rev=0 events=0" in t)
            press_effect(s, "请选择列…", lambda t: "类别 · 来源 A" in t)
            s.input("搜索列名或来源…", "来源 B")
            s.wait(lambda t: "类别 · 来源 B" in t and "类别 · 来源 A" not in t)
            press_effect(s, "类别 · 来源 B", lambda t: "primary=col-b rev=1 events=1" in t)
        else:
            s.click_id("demo-primary-trigger")
            inp = s.page.locator("[id$='-input']").first
            inp.focus()
            inp.evaluate(
                """el => {
                    el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, data: '' }));
                    el.value = 'lei';
                    el.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true, data: 'lei' }));
                }"""
            )
            inp.press("Enter")
            time.sleep(0.1)
            s.seen("primary= rev=0 events=0")
            inp.evaluate(
                """el => {
                    el.value = '类别';
                    el.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '类别' }));
                }"""
            )
            inp.press("Enter")
            s.seen("primary=col-a rev=1 events=1")
            s.click_id("demo-primary-trigger")
            inp2 = s.page.locator("[id$='-input']").first
            inp2.fill("不存在")
            s.seen("无匹配结果")
            inp2.press("Escape")
            s.wait(lambda t: "无匹配结果" not in t)
            focused_id = s.page.evaluate("() => document.activeElement?.id || ''")
            require(focused_id == "demo-primary-trigger", f"Esc did not return focus to trigger: {focused_id}")

    elif case == "instances-stale-errors":
        if is_native:
            press_effect(s, "空ID错误", lambda t: "option id must be a non-empty string" in t)
            press_effect(s, "重复ID错误", lambda t: "option ids must be unique" in t)
            press_effect(s, "恢复选项", lambda t: "option ids must be unique" not in t)
            s.press("重排选项")
            press_effect(s, "请选择列…", lambda t: "数值列 · 金额" in t)
            press_effect(s, "数值列 · 金额", lambda t: "primary=col-c rev=1 events=1" in t and "secondary=sec-1" in t)
        else:
            s.click_id("btn-err-empty")
            s.seen("option id must be a non-empty string")
            s.click_id("btn-err-dup")
            s.seen("option ids must be unique")
            s.click_id("btn-restore")
            s.wait(lambda t: "option ids must be unique" not in t)
            s.click_id("btn-reorder")
            time.sleep(0.08)
            s.click_id("demo-primary-trigger")
            s.page.locator("[id$='-opt-col-c']").click()
            s.seen("primary=col-c rev=1 events=1")
            s.seen("secondary=sec-1")

    elif case == "autocharts-csv":
        if is_native:
            press_effect(s, "载入CSV", lambda t: "indexKey=region" in t and "chartLabels=华北,华东,华南" in t)
            press_effect(s, "region", lambda t: "quarter · 第2列 · 季度" in t)
            press_effect(s, "quarter · 第2列 · 季度", lambda t: "indexKey=quarter" in t and "chartLabels=Q1,Q2,Q3" in t)
            press_effect(s, "profit", lambda t: "fields=sales,profit" in t)
        else:
            s.click_id("btn-load-csv")
            s.seen("indexKey=region")
            s.seen("chartLabels=华北,华东,华南")
            s.click_id("autocharts-category-trigger")
            s.page.locator("[id$='-opt-quarter']").click()
            s.seen("indexKey=quarter")
            s.seen("chartLabels=Q1,Q2,Q3")
            s.click_id("btn-val-profit")
            s.seen("fields=sales,profit")

    elif case in ("visual-light", "visual-dark"):
        dark = case == "visual-dark"
        if dark:
            if is_native:
                s.press("深色")
                s.wait(lambda t: "浅色" in t)
            else:
                s.click_id("btn-theme")
                s.seen("浅色")
            time.sleep(0.15)
        if is_native:
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
        else:
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)

    elif case in ("exit", "reopen"):
        if is_native:
            press_effect(s, "请选择列…", lambda t: "类别 · 来源 A" in t)
            press_effect(s, "类别 · 来源 A", lambda t: "primary=col-a" in t)
            if case == "exit":
                import http.client
                try:
                    s.press("退出")
                except (http.client.RemoteDisconnected, ConnectionResetError):
                    pass
        else:
            s.click_id("demo-primary-trigger")
            s.page.locator("[id$='-opt-col-a']").click()
            s.seen("primary=col-a")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--auto-bin", type=Path, required=True)
    p.add_argument("--ui-tool-bin", type=Path, required=True)
    p.add_argument("--out-dir", type=Path, required=True)
    p.add_argument("--backend", choices=("native", "vue"), required=True)
    p.add_argument("--case", choices=tuple(CASES.keys()), required=True)
    p.add_argument("--prepare", action="store_true")
    p.add_argument("--driver", choices=("playwright", "mcp"), default="playwright")
    p.add_argument("--browser-mcp-config", type=Path, default=None)
    args = p.parse_args()

    if args.backend == "vue" and args.driver == "mcp":
        if args.browser_mcp_config is None or not args.browser_mcp_config.is_file():
            print(json.dumps({"status": "not_run", "reason": "missing --browser-mcp-config"}, ensure_ascii=False))
            return 2

    if args.prepare:
        prepare_case(args)
        return 0

    verify_prepared(args)
    started = time.time()
    t0 = time.monotonic()
    report = {
        "plan": PLAN,
        "backend": args.backend,
        "driver": args.driver if args.backend == "vue" else "autoui-mcp",
        "case": args.case,
        "started_at": time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(started)),
        "sessions": [],
    }
    produced = {}
    evidence = {}

    try:
        if args.backend == "native":
            s = Native(args, report, 0)
            try:
                run_case(args, s, evidence, produced)
                s.close(expect_exit=(args.case == "exit"))
            except BaseException:
                s.close(expect_exit=False)
                raise
        else:
            with browser_site(args) as (url, _port):
                with vue_session(args, report, url, 0) as s:
                    run_case(args, s, evidence, produced)
        report["status"] = "pass"
        exit_code = 0
    except BaseException as exc:
        report["status"] = "fail"
        report["error"] = repr(exc)
        exit_code = 1

    elapsed = round(time.monotonic() - t0, 3)
    report["ended_at"] = time.strftime("%Y-%m-%dT%H:%M:%S")
    report["duration_s"] = elapsed
    report["produced"] = produced
    if exit_code == 0 and elapsed > 10.0:
        report["status"] = "fail"
        report["error"] = f"case exceeded 10s wall-clock budget: {elapsed}s"
        exit_code = 1

    rpath = args.out_dir / f"report-{args.backend}-{args.case}.json"
    rpath.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False))
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
