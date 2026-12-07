#!/usr/bin/env python3
"""Exercise FormFieldLayout (PLAN-138) in real native VM and Vue sessions.

Exit codes: 0 pass, 1 fail, 2 not_run.

  python tests/product/verify_form_field.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <out> --backend native --case <case> [--prepare]
  python tests/product/verify_form_field.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <out> --backend vue --case <case> [--prepare] \
      [--driver playwright|mcp --browser-mcp-config <config>]
"""
import argparse
from contextlib import contextmanager
from functools import partial
import hashlib
import http.client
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

PLAN = "PLAN-138"
REVISION = 2
ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/form-field"
NARROW = "examples/form-field-narrow"
PROMPT_DEMO = "examples/prompt-dialog"
SETTINGS_DEMO = "examples/settings-inspector"

INPUTS = {
    DEMO: (
        "packages/form-field",
        "packages/numeric-fields",
        "packages/date-picker",
        "packages/searchable-select",
        "packages/themes",
    ),
    NARROW: ("packages/form-field", "packages/themes"),
    PROMPT_DEMO: ("packages/prompt-dialog", "packages/form-field", "packages/themes"),
    SETTINGS_DEMO: (
        "packages/property-inspector",
        "packages/form-field",
        "packages/numeric-fields",
        "packages/color-picker",
        "packages/themes",
    ),
}

CASES = {
    "same-label-fields": DEMO,
    "validation-focus": DEMO,
    "prompt-dialog-consumer": PROMPT_DEMO,
    "property-inspector-consumer": SETTINGS_DEMO,
    "composite-controls": DEMO,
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
        ignore=shutil.ignore_patterns("gen", "node_modules", "dist", "target", ".git", ".am", "tmp"),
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
        "pkg_digest": tree_digest(src_root / "packages" / "form-field"),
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
    require(m["pkg_digest"] == tree_digest(src_root / "packages" / "form-field"), "prepared package digest mismatch")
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
            if app == PROMPT_DEMO:
                self.wait(lambda t: "重命名" in t or "新建" in t, timeout=4.5)
            elif app == SETTINGS_DEMO:
                self.wait(lambda t: "SettingsInspector" in t or "阅读" in t or "外观" in t, timeout=4.5)
            elif app == NARROW:
                self.wait(lambda t: "窄窗表单字段" in t, timeout=4.0)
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
            self.page.get_by_role("button", name=label).first.click()
            return
        raise NotImplementedError("browser MCP press not implemented")

    def click_id(self, el_id: str):
        if self.page:
            self.page.locator(f"[id='{el_id}']").click()
            return
        raise NotImplementedError("browser MCP click_id not implemented")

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
                page = browser.new_page(viewport={"width": 420 if narrow else 980, "height": 560 if narrow else 780})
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
                    "clientInfo": {"name": "form-field-product", "version": "1"},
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

    if case == "same-label-fields":
        if is_native:
            s.wait(lambda t: "主记录名称" in t and "备用记录名称" in t)
            press_effect(s, "切换A错误", lambda t: "A格式错误" in t and "备用记录名称" in t)
            press_effect(s, "切换A错误", lambda t: "A格式错误" not in t)
            s.input("输入A…", "新甲")
            s.wait(lambda t: "a=新甲" in t)
        else:
            s.seen("主记录名称")
            s.seen("备用记录名称")
            s.click_id("btn-err-a")
            s.seen("A格式错误")
            s.click_id("btn-err-a")
            s.wait(lambda t: "A格式错误" not in t)
            s.page.locator("[id='ff-input-a']").fill("新甲")
            s.seen("a=新甲")

    elif case == "validation-focus":
        if is_native:
            press_effect(s, "提交校验", lambda t: "B不能为空" in t and "focusCount=1 lastFocus=field-b" in t)
            press_effect(s, "错记录聚焦", lambda t: "focusCount=1" in t)
            press_effect(s, "重复请求", lambda t: "focusCount=1" in t)
            press_effect(s, "禁用B", lambda t: "启用B" in t)
            press_effect(s, "再次聚焦B", lambda t: "focusCount=1" in t)
            press_effect(s, "启用B", lambda t: "禁用B" in t)
            press_effect(s, "再次聚焦B", lambda t: "focusCount=2 lastFocus=field-b" in t)
        else:
            s.click_id("btn-submit-val")
            s.seen("B不能为空")
            s.seen("focusCount=1 lastFocus=field-b")
            require(s.page.evaluate("() => document.activeElement?.id || ''") == "ff-input-b", "submit did not focus B")
            s.click_id("btn-focus-a")
            require(s.page.evaluate("() => document.activeElement?.id || ''") == "ff-input-a", "FocusA failed")
            s.click_id("btn-wrong-rec")
            time.sleep(0.08)
            s.seen("focusCount=1")
            require(s.page.evaluate("() => document.activeElement?.id || ''") != "ff-input-b", "wrong record stole focus")
            s.click_id("btn-dup-req")
            time.sleep(0.08)
            s.seen("focusCount=1")
            require(s.page.evaluate("() => document.activeElement?.id || ''") != "ff-input-b", "dup req stole focus")
            s.click_id("btn-disable-b")
            s.click_id("btn-retry-b")
            time.sleep(0.08)
            s.seen("focusCount=1")
            require(s.page.evaluate("() => document.activeElement?.id || ''") != "ff-input-b", "disabled B stole focus")
            s.click_id("btn-disable-b")
            s.click_id("btn-retry-b")
            s.seen("focusCount=2 lastFocus=field-b")
            require(s.page.evaluate("() => document.activeElement?.id || ''") == "ff-input-b", "retry did not focus B")

    elif case == "prompt-dialog-consumer":
        if is_native:
            s.wait(lambda t: "重命名笔记本" in t)
            press_effect(s, "重命名笔记本", lambda t: "笔记本名称" in t and "输入笔记本的新名称。" in t)
            press_effect(s, "取消", lambda t: "输入笔记本的新名称。" not in t)
        else:
            s.seen("重命名笔记本")
            s.page.get_by_role("button", name="重命名笔记本").click()
            s.seen("笔记本名称")
            s.seen("输入笔记本的新名称。")
            s.page.get_by_role("button", name="取消").click()
            s.wait(lambda t: "输入笔记本的新名称。" not in t)

    elif case == "property-inspector-consumer":
        if is_native:
            s.wait(lambda t: "字号" in t or "SettingsInspector" in t)
        else:
            s.seen("字号")

    elif case == "composite-controls":
        if is_native:
            press_effect(s, "增加一个步长", lambda t: "num=11.00" in t)
            press_effect(s, "请选择类别…", lambda t: "类别一 · 标准" in t)
            press_effect(s, "类别一 · 标准", lambda t: "combo=cat-1" in t)
        else:
            s.page.get_by_title("增加一个步长").click()
            s.seen("num=11.00")
            s.click_id("ff-combo-trigger")
            s.seen("类别一")
            s.page.locator("[id$='-opt-cat-1']").click()
            s.seen("combo=cat-1")

    elif case in ("visual-light", "visual-dark"):
        dark = case == "visual-dark"
        if dark:
            if is_native:
                press_effect(s, "深色", lambda t: "浅色" in t)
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
            s.input("输入A…", "退出前")
            s.wait(lambda t: "a=退出前" in t)
            if case == "exit":
                try:
                    s.press("退出")
                except (http.client.RemoteDisconnected, ConnectionResetError):
                    pass
        else:
            s.page.locator("[id='ff-input-a']").fill("退出前")
            s.seen("a=退出前")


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
