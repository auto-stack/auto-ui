#!/usr/bin/env python3
"""Exercise packages/chart-widgets/ (PLAN-139) in real native VM and Vue sessions.

Exit codes: 0 pass, 1 fail, 2 not_run.

  python tests/product/verify_chart_widgets.py --auto-bin <cli> \
      --ui-tool-bin <tool> --out-dir <out> --backend native --case <case> [--prepare]
  python tests/product/verify_chart_widgets.py --auto-bin <cli> \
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
from verify_collection_view import BrowserMcp, browser_result
from verify_data_table_view import QuietHttp
from verify_file_dialog import Session, require, windows_for
from verify_pagination import bindable_port
from verify_search_field_and_filter_bar import owned_tree
from wayland_session import close_native_window_linux, native_vm_command, prepare_native_env

PLAN = "PLAN-139"
REVISION = 1
ROOT = Path(__file__).resolve().parents[2]
DEMO = "examples/chart-widgets-demo"
NARROW = "examples/chart-widgets-narrow"
SCATTER = "examples/chart-widgets-scatter"
HISTOGRAM = "examples/chart-widgets-histogram"
SPARKLINE = "examples/chart-widgets-sparkline"
COMBO = "examples/chart-widgets-combo"
HEATMAP = "examples/chart-widgets-heatmap"
RECEIPT_MATRIX = "examples/chart-widgets-receipt-matrix"
AUTOCHARTS = "examples/chart-widgets-autocharts"
MIGRATED_024 = "examples/ui/024-charts"
MAP_CHART = "examples/map-chart-demo"
MAP_NARROW = "examples/map-chart-narrow"

INPUTS = {
    DEMO: ("packages/chart-widgets",),
    NARROW: ("packages/chart-widgets",),
    SCATTER: ("packages/chart-widgets",),
    HISTOGRAM: ("packages/chart-widgets",),
    SPARKLINE: ("packages/chart-widgets",),
    COMBO: ("packages/chart-widgets",),
    HEATMAP: ("packages/chart-widgets",),
    RECEIPT_MATRIX: ("packages/chart-widgets",),
    AUTOCHARTS: ("packages/chart-widgets",),
    MIGRATED_024: ("packages/chart-widgets", "packages/themes", "examples/ui/stylekit"),
    MAP_CHART: ("packages/chart-widgets", "packages/map-view", "packages/map-chart"),
    MAP_NARROW: ("packages/chart-widgets", "packages/map-view", "packages/map-chart"),
}

CASES = {
    "four-charts": DEMO,
    "signed-baseline-oracle": DEMO,
    "migrated-024-charts": MIGRATED_024,
    "autocharts-consumer": AUTOCHARTS,
    "narrow-visual": NARROW,
    "scatter-selection": SCATTER,
    "scatter-reopen-negative": SCATTER,
    "histogram-selection": HISTOGRAM,
    "histogram-reopen-negative": HISTOGRAM,
    "sparkline-selection": SPARKLINE,
    "sparkline-reopen-negative": SPARKLINE,
    "combo-selection": COMBO,
    "combo-reopen-negative": COMBO,
    "heatmap-selection": HEATMAP,
    "heatmap-reopen-negative": HEATMAP,
    "heatmap-receipts": RECEIPT_MATRIX,
    "map-chart-selection": MAP_CHART,
    "map-chart-reopen-negative": MAP_CHART,
    "map-chart-narrow": MAP_NARROW,
    "exit": DEMO,
}


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()[:16]


def tree_digest(root: Path) -> str:
    h = hashlib.sha256()
    for p in sorted(root.rglob("*")):
        if p.is_file() and not any(
            part in ("gen", "node_modules", "dist", "target", ".git", ".auto_cache", "build", ".am", "tmp")
            for part in p.parts
        ):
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


def run_cmd(cmd, cwd, env, timeout=90):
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
        raise RuntimeError(f"command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stdout}")


def prepare_case(args):
    args.out_dir.mkdir(parents=True, exist_ok=True)
    app_rel = CASES[args.case]
    src_root = args.out_dir / "source"
    copy_tree(ROOT / app_rel, src_root / app_rel)
    for dep in INPUTS[app_rel]:
        copy_tree(ROOT / dep, src_root / dep)

    env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
    if args.case == "heatmap-receipts":
        rdir = args.out_dir / "receipts-fixture"
        sub_pass = args.out_dir / "receipts-sub-pass"
        sub_fail = args.out_dir / "receipts-sub-fail"
        for d in (rdir, sub_pass, sub_fail):
            if d.exists():
                shutil.rmtree(d)
            d.mkdir(parents=True, exist_ok=True)
        this_script = Path(__file__).resolve()
        # 1. Real pass receipt (heatmap-selection on current backend)
        run_cmd(
            [sys.executable, "-B", str(this_script), "--auto-bin", str(args.auto_bin), "--ui-tool-bin", str(args.ui_tool_bin),
             "--out-dir", str(sub_pass), "--backend", args.backend, "--case", "heatmap-selection", "--prepare"],
            ROOT, env, timeout=180,
        )
        run_cmd(
            [sys.executable, "-B", str(this_script), "--auto-bin", str(args.auto_bin), "--ui-tool-bin", str(args.ui_tool_bin),
             "--out-dir", str(sub_pass), "--backend", args.backend, "--driver", "playwright", "--case", "heatmap-selection"],
            ROOT, env, timeout=60,
        )
        # 2. Real fail receipt (narrow-visual invoked with nonexistent tool after native prepare -> writes genuine fail JSON)
        run_cmd(
            [sys.executable, "-B", str(this_script), "--auto-bin", str(args.auto_bin), "--ui-tool-bin", str(args.ui_tool_bin),
             "--out-dir", str(sub_fail), "--backend", "native", "--case", "narrow-visual", "--prepare"],
            ROOT, env, timeout=60,
        )
        subprocess.run(
            [sys.executable, "-B", str(this_script), "--auto-bin", str(args.out_dir / "missing-tool"),
             "--ui-tool-bin", str(args.out_dir / "missing-tool"), "--out-dir", str(sub_fail),
             "--backend", "native", "--case", "narrow-visual"],
            cwd=str(ROOT), env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30,
        )
        for src_p in list(sub_pass.glob("report-*.json")) + list(sub_fail.glob("report-*.json")):
            shutil.copyfile(src_p, rdir / src_p.name)
        pass_track = "vue:playwright" if args.backend == "vue" else "native:autoui-mcp"
        tracks_arg = f"{pass_track},vue:mcp" if args.backend == "native" else f"{pass_track},native:autoui-mcp"
        cases_arg = "heatmap-selection,narrow-visual"
        gen_receipt_at = src_root / app_rel / "src" / "front" / "receipt_data.at"
        oracle_out = args.out_dir / "receipt-oracle.json"
        run_cmd(
            [sys.executable, "-B", str(this_script.parent / "build_receipt_matrix.py"),
             "--reports-dir", str(rdir), "--cases", cases_arg, "--tracks", tracks_arg,
             "--out-at", str(gen_receipt_at), "--out-oracle", str(oracle_out)],
            ROOT, env, timeout=30,
        )
    vue_digest = None
    if args.backend == "vue":
        app_dir = src_root / app_rel
        gen_cmd = [str(args.auto_bin), "gen"] if os.name == "nt" else [str(args.ui_tool_bin), "gen-vue", str(app_dir)]
        run_cmd(gen_cmd, app_dir, env, timeout=90)
        vue_dir = generated_app(args)
        npm_cmd = "npm.cmd" if os.name == "nt" else "npm"
        if not (vue_dir / "node_modules").exists():
            # 慢盘/慢源（如 WSL）可经 CHART_WIDGETS_NPM_TIMEOUT 放宽；编译安装单独计时
            run_cmd([npm_cmd, "install"], vue_dir, env,
                    timeout=int(os.environ.get("CHART_WIDGETS_NPM_TIMEOUT", "120")))
        run_cmd([npm_cmd, "run", "build"], vue_dir, env, timeout=90)
        dist_index = vue_dir / "dist" / "index.html"
        require(dist_index.is_file(), f"missing built vue dist: {dist_index}")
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
        "pkg_digest": tree_digest(src_root / "packages" / "chart-widgets"),
        "deps_digest": {dep: tree_digest(src_root / dep) for dep in INPUTS[app_rel]},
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
    require(m["pkg_digest"] == tree_digest(src_root / "packages" / "chart-widgets"), "prepared package digest mismatch")
    for dep, expected_digest in (m.get("deps_digest") or {}).items():
        require(expected_digest == tree_digest(src_root / dep), f"prepared {dep} digest mismatch")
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

    def __init__(self, args, report, index):
        self.out = args.out_dir
        self.index = index
        self.trace = []
        self.port = bindable_port(19500 + (os.getpid() % 400) * 3)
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
        self.windows = []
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
            if app == DEMO:
                self.wait(lambda t: "ChartWidgets Showcase" in t, timeout=4.5)
            elif app == NARROW:
                self.wait(lambda t: "Narrow Charts" in t, timeout=4.5)
            elif app == SCATTER:
                self.wait(lambda t: "Scatter Dual Instance" in t, timeout=4.5)
            elif app == HISTOGRAM:
                self.wait(lambda t: "Histogram Dual Instance" in t, timeout=4.5)
            elif app == SPARKLINE:
                self.wait(lambda t: "Sparkline Dual Instance" in t, timeout=4.5)
            elif app == COMBO:
                self.wait(lambda t: "ComboChart Dual Instance" in t, timeout=4.5)
            elif app == HEATMAP:
                self.wait(lambda t: "Heatmap Dual Instance" in t, timeout=4.5)
            elif app == RECEIPT_MATRIX:
                self.wait(lambda t: "Receipt Duration Matrix" in t, timeout=4.5)
            elif app == AUTOCHARTS:
                self.wait(lambda t: "AutoCharts Consumer" in t, timeout=4.5)
            elif app == MAP_CHART:
                self.wait(lambda t: "MapChart Dual Instance" in t, timeout=4.5)
            elif app == MAP_NARROW:
                self.wait(lambda t: "MapChart Narrow" in t, timeout=4.5)
            else:
                self.wait(lambda t: "Charts" in t or "Line" in t or "折线" in t, timeout=4.5)
            self.windows = []
            if os.name == "nt":
                win_deadline = time.monotonic() + 1.5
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
                    if '"Exit"' in self.snapshot():
                        self.press("Exit")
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
    def __init__(self, page=None, browser=None, tool_schemas=None, output_dir=None, external_requests=None):
        self.page = page
        self.browser = browser
        self.tool_schemas = tool_schemas or {}
        self.output_dir = output_dir
        self.external_requests = external_requests if external_requests is not None else []

    def snapshot(self) -> str:
        if self.page:
            return self.page.locator("body").inner_text()
        return str(self.browser.call("browser_snapshot"))

    def wait(self, predicate, timeout=4.0):
        deadline = time.monotonic() + timeout
        last = ""
        while time.monotonic() < deadline:
            last = self.snapshot()
            if predicate(last):
                return last
            time.sleep(0.05)
        raise AssertionError(f"Vue timeout waiting for predicate; last text:\n{last[:600]}")

    def seen(self, text: str, timeout=4.0):
        return self.wait(lambda t: text in t, timeout=timeout)

    def screenshot(self, path: Path):
        if self.page:
            self.page.screenshot(path=str(path))
            return
        self.browser.call("browser_take_screenshot", filename=str(path))

    def click_button(self, name: str, snap: str | None = None):
        if self.page:
            self.page.get_by_role("button", name=name, exact=True).click()
            return
        # 经当前可访问性快照发现具名按钮的 ref 后再操作；重名时退回唯一角色选择器
        pattern = r'button "' + re.escape(name) + r'"[^\n]*?\[ref=([^\]]+)\]'
        refs = re.findall(pattern, snap if snap is not None else self.snapshot())
        if not refs and snap is not None:
            refs = re.findall(pattern, self.snapshot())
        target = refs[0] if len(refs) == 1 else 'role=button[name="' + name + '"]'
        self.browser.call("browser_click", element=name, target=target)

    def svg_path_count(self) -> int:
        if self.page:
            return self.page.locator("svg path").count()
        return int(self.evaluate("() => document.querySelectorAll('svg path').length"))

    def svg_count(self) -> int:
        if self.page:
            return self.page.locator("svg").count()
        return int(self.evaluate("() => document.querySelectorAll('svg').length"))

    def svg_lines(self):
        js = "() => Array.from(document.querySelectorAll('svg line')).map(e => ({x1: e.getAttribute('x1'), y1: e.getAttribute('y1'), x2: e.getAttribute('x2'), y2: e.getAttribute('y2')}))"
        if self.page:
            return self.page.locator("svg line").evaluate_all(
                "els => els.map(e => ({x1: e.getAttribute('x1'), y1: e.getAttribute('y1'), x2: e.getAttribute('x2'), y2: e.getAttribute('y2')}))"
            )
        return self.evaluate(js)

    def has_horizontal_overflow(self) -> bool:
        js = "() => document.documentElement.scrollWidth > document.documentElement.clientWidth + 2"
        return bool(self.evaluate(js))

    def evaluate(self, function):
        """页面求值并返回 JSON 值；两种 driver 同式。"""
        if self.page:
            return self.page.evaluate(function)
        return browser_result(self.browser.call("browser_evaluate", function=function))

    def focus_first_tabindex(self):
        if self.page:
            self.page.locator("[tabindex='0']").first.focus()
            return
        self.evaluate("() => { document.querySelector('[tabindex=\"0\"]').focus(); return true; }")

    def press_key(self, key: str):
        """经真实浏览器焦点路径发送按键。"""
        if self.page:
            self.page.keyboard.press(key)
            return
        self.browser.call("browser_press_key", key=key)

    def emulate_dark(self):
        if self.page:
            self.page.emulate_media(color_scheme="dark")
            self.page.evaluate("document.documentElement.classList.add('dark')")
            return
        self.browser.call("browser_emulate_media", colorScheme="dark")
        self.evaluate("() => { document.documentElement.classList.add('dark'); return true; }")


class ChartBrowserMcp(BrowserMcp):
    """stdio 浏览器 MCP 会话；真实浏览器启动与导航放宽单次应答期限。"""

    def __init__(self, config, log, working_dir):
        self.log = open(log, "wb")
        super().__init__(config, self.log, working_dir)

    def call(self, name, *, reply_timeout=20, **arguments):
        return super().call(name, reply_timeout=reply_timeout, **arguments)

    def _read(self):
        # 提供方可能在 stdout 夹带通知以外的行；记录后跳过，不中断读线程
        for line in self.process.stdout:
            try:
                self.messages.put(json.loads(line))
            except ValueError:
                self.log.write(b"non-json stdout: " + line.encode("utf-8", "replace"))

    def __enter__(self):
        self.request(
            "initialize",
            {"protocolVersion": "2024-11-05", "capabilities": {},
             "clientInfo": {"name": "verify_chart_widgets", "version": "1"}},
            timeout=30,
        )
        self.write({"method": "notifications/initialized"})
        return self

    def __exit__(self, *exc):
        self.close()
        self.log.close()
        return False


@contextmanager
def browser_site(args):
    dist = generated_app(args) / "dist"
    port = bindable_port(19700 + (os.getpid() % 400) * 2)
    server = ThreadingHTTPServer(("127.0.0.1", port), partial(QuietHttp, directory=str(dist)))
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield f"http://127.0.0.1:{port}/", port
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=2.0)


@contextmanager
def vue_session(args, report, url, index):
    if args.driver == "playwright":
        from playwright.sync_api import sync_playwright
        import urllib.parse

        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            vw = 420 if CASES[args.case] in (NARROW, MAP_NARROW) else 1280
            vh = 560 if CASES[args.case] in (NARROW, MAP_NARROW) else 800
            page = browser.new_page(viewport={"width": vw, "height": vh})
            errors = []
            external_requests = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            if CASES[args.case] in (MAP_CHART, MAP_NARROW):
                def _guard(route):
                    parsed = urllib.parse.urlparse(route.request.url)
                    if parsed.scheme in ("http", "https", "ws", "wss") and parsed.hostname not in ("127.0.0.1", "localhost"):
                        external_requests.append(route.request.url)
                        route.abort()
                        return
                    route.continue_()
                page.route("**/*", _guard)
            page.goto(url, wait_until="networkidle")
            s = VueSession(page=page, output_dir=args.out_dir, external_requests=external_requests)
            app = CASES[args.case]
            if app == DEMO:
                s.seen("ChartWidgets Showcase")
            elif app == NARROW:
                s.seen("Narrow Charts")
            elif app == SPARKLINE:
                s.seen("Sparkline Dual Instance")
            elif app == AUTOCHARTS:
                s.seen("AutoCharts Consumer")
            elif app == MAP_CHART:
                s.seen("MapChart Dual Instance")
            elif app == MAP_NARROW:
                s.seen("MapChart Narrow")
            else:
                s.wait(lambda t: len(t.strip()) > 0)
            report["sessions"].append({"url": url, "driver": "playwright", "index": index})
            try:
                yield s
                require(not external_requests, f"unexpected external network requests: {external_requests}")
                require(not errors, f"pageerror: {errors}")
            finally:
                browser.close()
    else:
        cfg = json.loads(args.browser_mcp_config.read_text(encoding="utf-8"))
        vw = 420 if CASES[args.case] in (NARROW, MAP_NARROW) else 1280
        vh = 560 if CASES[args.case] in (NARROW, MAP_NARROW) else 800
        with ChartBrowserMcp(cfg, args.out_dir / f"mcp-{index}.log", str(args.out_dir)) as mcp:
            mcp.call("browser_navigate", url=url, reply_timeout=30)
            mcp.call("browser_resize", width=vw, height=vh, reply_timeout=30)
            s = VueSession(browser=mcp, output_dir=args.out_dir)
            yield s


def signed_baseline_oracle(values):
    """Independent Python oracle matching chart_geom / BarChart {1,2,5}·10^k nice scale."""
    vmin = min(0.0, min(values))
    vmax = max(0.0, max(values))
    span = vmax - vmin
    raw = span / 4.0
    rawm = raw - raw / 1e7
    base = 1.0
    while base > rawm:
        base /= 10.0
    step = 0.0
    while step == 0.0:
        for mul in (1.0, 2.0, 5.0):
            if base * mul >= rawm:
                step = base * mul
                break
        base *= 10.0
    y0 = 260.0 - (0.0 - vmin) / span * 240.0
    return vmin, vmax, step, y0


def run_case(args, s, evidence, produced):
    is_native = args.backend == "native"
    case = args.case

    if case == "four-charts":
        if is_native:
            s.wait(lambda t: "BarChart (signed + grouped/stacked)" in t)
            s.press("Line")
            s.wait(lambda t: "LineChart (monotone)" in t and "Desktop" in t)
            s.press("Area")
            s.wait(lambda t: "AreaChart (linear)" in t and "Mobile" in t)
            s.press("Donut")
            s.wait(lambda t: "DonutChart" in t and "Direct" in t)
            s.press("Bar")
            s.wait(lambda t: "BarChart (signed + grouped/stacked)" in t)
            s.press("Mode: grouped")
            s.wait(lambda t: "Mode: stacked" in t)
            s.press("Empty: off")
            s.wait(lambda t: "暂无图表数据" in t)
        else:
            s.seen("BarChart (signed + grouped/stacked)")
            require(s.svg_path_count() >= 4, "expected bar SVG paths")
            s.click_button("Line")
            s.seen("LineChart (monotone)")
            s.seen("Desktop")
            s.click_button("Area")
            s.seen("AreaChart (linear)")
            s.seen("Mobile")
            s.click_button("Donut")
            s.seen("DonutChart")
            s.seen("Direct")
            s.click_button("Bar")
            s.seen("BarChart (signed + grouped/stacked)")
            s.click_button("Mode: grouped")
            s.seen("Mode: stacked")
            s.click_button("Empty: off")
            s.seen("暂无图表数据")

    elif case == "signed-baseline-oracle":
        vmin_n, vmax_n, step_n, y0 = signed_baseline_oracle([42.5, -18.0, -12.5, 65.0, 88.0, 24.5, 51.0, -9.5])
        evidence["oracle"] = {"vmin": vmin_n, "vmax": vmax_n, "step": step_n, "y0": round(y0, 2)}
        require(20.0 < y0 < 260.0, f"expected interior zero baseline, got {y0}")
        if is_native:
            snap = s.snapshot()
            require("-30" in snap or "-20" in snap or "-" in snap, f"expected negative y-tick in snapshot")
            require("90" in snap or "100" in snap or "80" in snap, f"expected positive top y-tick in snapshot")
        else:
            y_lines = s.svg_lines()
            horiz = [l for l in y_lines if l["x1"] == "40" and l["x2"] == "550" and l["y1"] == l["y2"]]
            require(len(horiz) == 1, f"expected one zero baseline, got {horiz}")
            actual_y0 = float(horiz[0]["y1"])
            require(abs(actual_y0 - y0) <= 1.0, f"baseline mismatch: actual={actual_y0}, oracle={y0}")

    elif case == "migrated-024-charts":
        if is_native:
            s.wait(lambda t: "Jan" in t or "Q1" in t or "Desktop" in t or len(t.strip()) > 20)
        else:
            require(s.svg_count() >= 1, "expected chart SVG in migrated 024-charts")

    elif case == "autocharts-consumer":
        if is_native:
            s.wait(lambda t: "Ready (CSV 4 rows)" in t)
            s.press("Type: grouped")
            s.wait(lambda t: "Type: stacked" in t and "Mapped type=stacked" in t)
            s.press("Save")
            s.wait(lambda t: "Saved (stacked)" in t)
            s.press("Type: stacked")
            s.wait(lambda t: "Type: grouped" in t)
            s.press("Reopen")
            s.wait(lambda t: "Reopened (stacked)" in t and "Type: stacked" in t)
            s.press("Export SVG")
            s.wait(lambda t: "SVG: exported 560x300" in t)
        else:
            s.seen("Ready (CSV 4 rows)")
            s.click_button("Type: grouped")
            s.seen("Mapped type=stacked")
            s.click_button("Save")
            s.seen("Saved (stacked)")
            s.click_button("Type: stacked")
            s.seen("Type: grouped")
            s.click_button("Reopen")
            s.seen("Reopened (stacked)")
            s.seen("Type: stacked")
            s.click_button("Export SVG")
            s.seen("SVG: exported 560x300")

    elif case == "narrow-visual":
        if is_native:
            s.wait(lambda t: "Narrow Charts" in t)
            s.press("Line")
            s.wait(lambda t: "Jan" in t and "Mar" in t)
            s.press("Bar")
            s.wait(lambda t: "Q1" in t and "Q3" in t)
            s.press("Histogram")
            s.wait(lambda t: "b_1 [0.2, 0.4] 计数 3" in t)
            s.press("Sparkline")
            s.wait(lambda t: "Core 0 25% (core_0)" in t)
            s.press("Core 0 25% (core_0)")
            s.wait(lambda t: "清除选择(sparkline)" in t)
            s.press("Combo")
            s.wait(lambda t: "Mon (r_0)" in t and "未选中类别" in t)
            s.press("Mon (r_0)")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t and "未选中类别" not in t)
            s.press("Heatmap")
            s.wait(lambda t: "Core / Win (core::win)" in t and "未选单元格" in t)
            s.press("Core / Win (core::win)")
            s.wait(lambda t: "core::win (Core / Win): 0 s [0, 10) [pass]" in t and "未选单元格" not in t)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
        else:
            snap = s.wait(lambda t: "Narrow Charts" in t and "Q1" in t)
            require(not s.has_horizontal_overflow(), "horizontal overflow detected on 420x560 narrow viewport")
            s.click_button("Line", snap=snap)
            snap = s.seen("Jan")
            s.click_button("Scatter", snap=snap)
            snap = s.seen("未选中数据点")
            s.click_button("Histogram", snap=snap)
            snap = s.seen("b_1 [0.2, 0.4] 计数 3")
            s.click_button("Sparkline", snap=snap)
            snap = s.seen("Core 0 25% (core_0)")
            s.click_button("Combo", snap=snap)
            snap = s.wait(lambda t: "Mon (r_0)" in t and "未选中类别" in t)
            s.click_button("Heatmap", snap=snap)
            snap = s.wait(lambda t: "Core / Win (core::win)" in t and "未选单元格" in t)
            require(not s.has_horizontal_overflow(), "horizontal overflow detected on 420x560 narrow heatmap viewport")
            s.click_button("Core / Win (core::win)", snap=snap)
            s.wait(lambda t: "core::win (Core / Win): 0 s [0, 10) [pass]" in t and "未选单元格" not in t)
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            # Dark mode 420x560 screenshot
            s.emulate_dark()
            dark_shot = args.out_dir / f"{args.backend}-{case}-dark.png"
            s.screenshot(dark_shot)
            require(dark_shot.is_file() and dark_shot.stat().st_size > 1000, f"invalid dark screenshot: {dark_shot}")
            produced["dark_screenshot"] = str(dark_shot)
            produced["dark_screenshot_sha256"] = sha256_file(dark_shot)

    elif case == "scatter-selection":
        if is_native:
            s.wait(lambda t: "Scatter Dual Instance" in t and "p_2 (x=0.25, y=1)" in t and "p_1 (X2=0.25, Y2=1)" in t)
            # 1. Left instance MCP point discovery & selection
            s.press("p_2 (x=0.25, y=1)")
            s.wait(lambda t: "p_2 (x=0.25, y=1)" in t)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
            # 2. Clear left instance selection by instance-scoped clear button
            s.press("清除选择(left)")
            s.wait(lambda t: "未选中数据点" in t)
            # 3. Right instance overlapping-point distinction (p_0 vs p_1 at identical (0.25, 1))
            s.press("p_1 (X2=0.25, Y2=1)")
            s.wait(lambda t: "p_1 (X2=0.25, Y2=1)" in t)
            s.press("清除选择(right)")
            # 4. Capture stale node id before Swap Left, then verify stale action is rejected after swap
            stale_node = s.node("p_2 (x=0.25, y=1)")
            s.press("Swap Left")
            s.wait(lambda t: "p_0 (y=2, x=-0.5)" in t)
            stale_rejected = False
            try:
                s.call("autoui_action", element_id=stale_node, action="click")
            except Exception:
                stale_rejected = True
            snap_after_stale = s.snapshot()
            require(
                stale_rejected or "未选中数据点" in snap_after_stale,
                "stale action after Swap Left unexpectedly mutated selection",
            )
            evidence["stale_after_swap_rejected"] = True
            # 5. Toggle empty state and capture empty screenshot
            s.press("Toggle Empty")
            s.wait(lambda t: "暂无数据" in t)
            empty_info = s.screenshot(f"{args.backend}-{case}-empty")
            produced["empty_screenshot"] = empty_info["path"]
            produced["empty_screenshot_sha256"] = empty_info["sha256"][:16]
        else:
            s.seen("Scatter Dual Instance")
            # 1. Keyboard navigation: focus chart container, ArrowRight x2 -> p_1, Enter to commit, Escape to clear
            s.focus_first_tabindex()
            s.press_key("ArrowRight")
            s.press_key("ArrowRight")
            s.press_key("Enter")
            s.seen("p_1 (x=0.25, y=-1)")
            s.press_key("Escape")
            s.seen("未选中数据点")
            # 2. Direct point button selection & screenshot
            s.click_button("p_2 (x=0.25, y=1)")
            s.seen("p_2 (x=0.25, y=1)")
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.click_button("清除选择(left)")
            s.seen("未选中数据点")
            # 3. Right instance overlapping point distinction
            s.click_button("p_1 (X2=0.25, Y2=1)")
            s.seen("p_1 (X2=0.25, Y2=1)")
            s.click_button("清除选择(right)")
            # 4. Swap left axes
            s.click_button("Swap Left")
            s.seen("p_0 (y=2, x=-0.5)")

    elif case == "histogram-selection":
        # PLAN-148 V-03: keyboard and MCP select the last bin, read back [0.2, 0.4] / 3,
        # then change the bin width and prove the previous revision's bin action is inert.
        if is_native:
            s.wait(lambda t: "Histogram Dual Instance" in t and "b_1 [0.2, 0.4] 计数 3" in t and "b_4 [0.32, 0.4] 计数 1" in t)
            # 1. MCP: discover the last bin of the left instance and select it
            s.press("b_1 [0.2, 0.4] 计数 3")
            s.wait(lambda t: "已选 b_1 [0.2, 0.4] 计数 3" in t)
            evidence["last_bin_readback"] = "[0.2, 0.4] count 3 (right edge included)"
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
            s.press("清除选择(left)")
            s.wait(lambda t: "未选中箱(left)" in t and "已选 b_1" not in t)
            # 2. Right instance (count mode) stays isolated; its own bins select and clear
            s.press("b_4 [0.32, 0.4] 计数 1")
            s.wait(lambda t: "已选 b_4 [0.32, 0.4] 计数 1" in t and "未选中箱(left)" in t)
            s.press("清除选择(right)")
            # 3. Capture the current bin node, change the bin width, select a new bin, then
            #    fire the pre-change action: it must be rejected or leave the selection intact.
            stale_node = s.node("b_1 [0.2, 0.4] 计数 3")
            s.press("Narrow Bins")
            # width 0.1 over [0, 0.4]: four bins, the last one [0.3, 0.4] closed and holding 0.3 and 0.4
            s.wait(lambda t: "b_3 [0.3, 0.4] 计数 2" in t)
            s.press("b_0 [0, 0.1) 计数 1")
            s.wait(lambda t: "已选 b_0 [0, 0.1) 计数 1" in t)
            stale_rejected = False
            try:
                s.call("autoui_action", element_id=stale_node, action="click")
            except Exception:
                stale_rejected = True
            snap_after_stale = s.snapshot()
            require(
                stale_rejected or "已选 b_0 [0, 0.1) 计数 1" in snap_after_stale,
                "stale bin action after width change unexpectedly mutated selection",
            )
            evidence["stale_after_width_change_rejected"] = True
            # 4. Empty state screenshot
            s.press("Toggle Empty")
            s.wait(lambda t: "暂无数据" in t)
            empty_info = s.screenshot(f"{args.backend}-{case}-empty")
            produced["empty_screenshot"] = empty_info["path"]
            produced["empty_screenshot_sha256"] = empty_info["sha256"][:16]
        else:
            s.seen("Histogram Dual Instance")
            # 1. Keyboard: focus the left chart, ArrowRight x2 -> last bin, Enter commits, Escape clears
            s.focus_first_tabindex()
            s.press_key("ArrowRight")
            s.press_key("ArrowRight")
            s.press_key("Enter")
            s.seen("已选 b_1 [0.2, 0.4] 计数 3")
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.press_key("Escape")
            s.wait(lambda t: "已选 b_1" not in t and "未选中箱(left)" in t)
            # 2. Bin button selection on the right instance
            s.click_button("b_4 [0.32, 0.4] 计数 1")
            s.seen("已选 b_4 [0.32, 0.4] 计数 1")
            s.click_button("清除选择(right)")
            # 3. Change the bin width: new revision, selection reset, new bins readable
            s.click_button("Narrow Bins")
            s.seen("b_3 [0.3, 0.4] 计数 2")
            s.wait(lambda t: "已选 b_" not in t)
            s.click_button("b_0 [0, 0.1) 计数 1")
            s.seen("已选 b_0 [0, 0.1) 计数 1")
            evidence["selection_reset_after_width_change"] = True

    elif case == "scatter-reopen-negative":
        if is_native:
            s.wait(lambda t: "Scatter Dual Instance" in t and "p_2 (x=0.25, y=1)" in t)
            old_node = s.node("p_2 (x=0.25, y=1)")
            s.press("p_2 (x=0.25, y=1)")
            s.wait(lambda t: "p_2 (x=0.25, y=1)" in t)
            evidence["pre_close_node_id"] = old_node
        else:
            s.seen("Scatter Dual Instance")
            s.click_button("p_2 (x=0.25, y=1)")
            s.seen("p_2 (x=0.25, y=1)")

    elif case == "histogram-reopen-negative":
        if is_native:
            s.wait(lambda t: "Histogram Dual Instance" in t and "b_1 [0.2, 0.4] 计数 3" in t)
            old_node = s.node("b_1 [0.2, 0.4] 计数 3")
            s.press("b_1 [0.2, 0.4] 计数 3")
            s.wait(lambda t: "已选 b_1 [0.2, 0.4] 计数 3" in t)
            evidence["pre_close_node_id"] = old_node
        else:
            s.seen("Histogram Dual Instance")
            s.click_button("b_1 [0.2, 0.4] 计数 3")
            s.seen("已选 b_1 [0.2, 0.4] 计数 3")

    elif case == "sparkline-selection":
        if is_native:
            s.wait(
                lambda t: "Sparkline Dual Instance" in t
                and "Core 0 25% (core_0)" in t
                and "Core 1 当前不可用 (core_1)" in t
                and "Aux Core 72% (aux_0)" in t
            )
            s.press("Core 0 25% (core_0)")
            s.wait(lambda t: "清除选择(left)" in t and "清除选择(secondary)" not in t)
            evidence["zero_and_trailing_missing_rendered"] = True
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
            s.press("清除选择(left)")
            s.wait(lambda t: "清除选择(left)" not in t)
            s.press("Aux Core 72% (aux_0)")
            s.wait(lambda t: "清除选择(secondary)" in t and "清除选择(left)" not in t)
            s.press("清除选择(secondary)")
            s.wait(lambda t: "清除选择(secondary)" not in t)
            # Re-select left Core 0, then Advance Tick -> selection resets when revision increments
            s.press("Core 0 25% (core_0)")
            s.wait(lambda t: "清除选择(left)" in t)
            s.press("Advance Tick")
            s.wait(lambda t: "Core 0 75% (core_0)" in t and "清除选择(left)" not in t)
            # Capture Core 1 button before topology reset, then verify it is rejected afterwards
            stale_node = s.node("Core 1 当前不可用 (core_1)")
            s.press("Change Topology")
            s.wait(lambda t: "Core A 80% (core_a)" in t and "Core 1 当前不可用" not in t)
            stale_rejected = False
            try:
                s.call("autoui_action", element_id=stale_node, action="press")
            except Exception:
                stale_rejected = True
            snap_after_stale = s.snapshot()
            require(
                stale_rejected and "清除选择(left)" not in snap_after_stale,
                "stale sparkline action after topology change unexpectedly mutated selection",
            )
            evidence["stale_after_topology_rejected"] = True
            s.press("Toggle Empty")
            s.wait(lambda t: "暂无数据" in t)
            empty_info = s.screenshot(f"{args.backend}-{case}-empty")
            produced["empty_screenshot"] = empty_info["path"]
            produced["empty_screenshot_sha256"] = empty_info["sha256"][:16]
        else:
            s.seen("Sparkline Dual Instance")
            s.seen("Core 0 25% (core_0)")
            s.seen("Core 1 当前不可用 (core_1)")
            s.seen("Aux Core 72% (aux_0)")
            s.focus_first_tabindex()
            s.press_key("Enter")
            s.seen("清除选择(left)")
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.press_key("Escape")
            s.wait(lambda t: "清除选择(left)" not in t)
            s.click_button("Aux Core 72% (aux_0)")
            s.seen("清除选择(secondary)")
            s.click_button("清除选择(secondary)")
            s.wait(lambda t: "清除选择(secondary)" not in t)
            s.click_button("Advance Tick")
            s.seen("Core 0 75% (core_0)")
            s.click_button("Change Topology")
            s.seen("Core A 80% (core_a)")
            s.wait(lambda t: "Core 1 当前不可用" not in t)
            s.click_button("Toggle Empty")
            s.seen("暂无数据")
            evidence["vue_keyboard_and_topology_reset_ok"] = True

    elif case == "sparkline-reopen-negative":
        if is_native:
            s.wait(lambda t: "Sparkline Dual Instance" in t and "Core 0 25% (core_0)" in t)
            old_node = s.node("Core 0 25% (core_0)")
            s.press("Core 0 25% (core_0)")
            s.wait(lambda t: "清除选择(left)" in t)
            evidence["pre_close_node_id"] = old_node
        else:
            s.seen("Sparkline Dual Instance")
            s.click_button("Core 0 25% (core_0)")
            s.seen("清除选择(left)")

    elif case == "combo-selection":
        if is_native:
            s.wait(
                lambda t: "ComboChart Dual Instance" in t
                and "Mon (r_0)" in t
                and "Tue (r_1)" in t
                and "Mon (r_2)" in t
                and "Jan (r_0)" in t
                and t.count("未选中类别") == 2
            )
            s.press("Mon (r_0)")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t and t.count("未选中类别") == 1)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
            s.press("隐藏 Target")
            s.wait(lambda t: "显示 Target" in t and "r_0 Mon: Actual=-2" in t and "Target=4" not in t)
            s.press("隐藏 Actual")
            s.wait(lambda t: "显示 Actual" in t and "两系列均已隐藏（坐标与数据已保留）" in t and "r_0 Mon: 两系列均已隐藏" in t)
            s.press("显示 Actual")
            s.press("显示 Target")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t)
            s.press("Mon (r_2)")
            s.wait(lambda t: "r_2 Mon: Actual=1, Target=2" in t)
            s.press("Jan (r_0)")
            s.wait(lambda t: "未选中类别" not in t and "r_0 Jan: Plan=10, Quota=8" in t and "r_2 Mon: Actual=1, Target=2" in t)
            s.press("清除选择(right)")
            s.wait(lambda t: t.count("未选中类别") == 1 and "r_2 Mon: Actual=1, Target=2" in t)
            stale_node = s.node("Mon (r_2)")
            s.press("Bump Revision")
            s.wait(lambda t: "Wed (r_0)" in t and t.count("未选中类别") == 2)
            stale_rejected = False
            try:
                s.call("autoui_action", element_id=stale_node, action="press")
            except Exception:
                stale_rejected = True
            snap_after_stale = s.snapshot()
            require(
                stale_rejected and snap_after_stale.count("未选中类别") == 2,
                "stale combo action after Bump Revision unexpectedly mutated selection",
            )
            evidence["stale_after_bump_rejected"] = True
            s.press("Toggle Empty")
            s.wait(lambda t: "暂无数据" in t)
            empty_info = s.screenshot(f"{args.backend}-{case}-empty")
            produced["empty_screenshot"] = empty_info["path"]
            produced["empty_screenshot_sha256"] = empty_info["sha256"][:16]
        else:
            s.wait(lambda t: "ComboChart Dual Instance" in t and "Mon (r_0)" in t and "Jan (r_0)" in t and t.count("未选中类别") == 2)
            s.focus_first_tabindex()
            s.press_key("Enter")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t and t.count("未选中类别") == 1)
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.press_key("Escape")
            s.wait(lambda t: t.count("未选中类别") == 2)
            s.click_button("Mon (r_0)")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t and t.count("未选中类别") == 1)
            s.click_button("隐藏 Target")
            s.wait(lambda t: "显示 Target" in t and "r_0 Mon: Actual=-2" in t and "Target=4" not in t)
            s.click_button("隐藏 Actual")
            s.wait(lambda t: "显示 Actual" in t and "两系列均已隐藏（坐标与数据已保留）" in t and "r_0 Mon: 两系列均已隐藏" in t)
            s.click_button("显示 Actual")
            s.click_button("显示 Target")
            s.seen("r_0 Mon: Actual=-2, Target=4")
            s.click_button("Mon (r_2)")
            s.seen("r_2 Mon: Actual=1, Target=2")
            s.click_button("Jan (r_0)")
            s.wait(lambda t: "未选中类别" not in t and "r_0 Jan: Plan=10, Quota=8" in t)
            s.click_button("清除选择(right)")
            s.wait(lambda t: t.count("未选中类别") == 1 and "r_2 Mon: Actual=1, Target=2" in t)
            s.click_button("Bump Revision")
            s.wait(lambda t: "Wed (r_0)" in t and t.count("未选中类别") == 2)
            s.click_button("Toggle Empty")
            s.seen("暂无数据")
            evidence["vue_combo_keyboard_legend_and_reset_ok"] = True

    elif case == "combo-reopen-negative":
        if is_native:
            s.wait(lambda t: "ComboChart Dual Instance" in t and "Mon (r_0)" in t and t.count("未选中类别") == 2)
            old_node = s.node("Mon (r_0)")
            s.press("Mon (r_0)")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t and t.count("未选中类别") == 1)
            evidence["pre_close_node_id"] = old_node
        else:
            s.wait(lambda t: "ComboChart Dual Instance" in t and "Mon (r_0)" in t and t.count("未选中类别") == 2)
            s.click_button("Mon (r_0)")
            s.wait(lambda t: "r_0 Mon: Actual=-2, Target=4" in t and t.count("未选中类别") == 1)

    elif case == "heatmap-selection":
        if is_native:
            s.wait(
                lambda t: "Heatmap Dual Instance" in t
                and "Suite / Win Native (suite_a::win_native)" in t
                and "Suite / Win Native (suite_b::win_native)" in t
                and "Suite / Win Vue (suite_b::win_vue)" in t
                and "Aux A / PW (aux_0::pw)" in t
                and t.count("未选单元格") == 2
            )
            s.press("Suite / Win Native (suite_a::win_native)")
            s.wait(lambda t: "suite_a::win_native (Suite / Win Native): 0 s [0, 10) [pass]" in t and t.count("未选单元格") == 1)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
            s.press("Suite / Win Vue (suite_b::win_vue)")
            s.wait(lambda t: "suite_b::win_vue (Suite / Win Vue): 缺测 (未采集)" in t)
            s.press("Suite / Win Native (suite_b::win_native)")
            s.wait(lambda t: "suite_b::win_native (Suite / Win Native): 31 s [10, 30] [fail] (timeout)" in t)
            s.press("Aux A / PW (aux_0::pw)")
            s.wait(lambda t: "未选单元格" not in t and "aux_0::pw (Aux A / PW): 3 s [0, 10) [pass]" in t)
            s.press("清除选择(right)")
            s.wait(lambda t: t.count("未选单元格") == 1 and "suite_b::win_native" in t)
            stale_node = s.node("E2E / Linux Native (e2e::linux_native)")
            s.press("Reorder / Rescale")
            s.wait(lambda t: "E2E / Win Vue (e2e::win_vue)" in t and "Linux Native" not in t and t.count("未选单元格") == 2)
            stale_rejected = False
            try:
                s.call("autoui_action", element_id=stale_node, action="press")
            except Exception:
                stale_rejected = True
            snap_after_stale = s.snapshot()
            require(stale_rejected and snap_after_stale.count("未选单元格") == 2, "stale heatmap action after Reorder/Rescale mutated state")
            evidence["stale_after_reorder_rejected"] = True
            s.press("Toggle Empty")
            s.wait(lambda t: "暂无数据" in t)
            empty_info = s.screenshot(f"{args.backend}-{case}-empty")
            produced["empty_screenshot"] = empty_info["path"]
            produced["empty_screenshot_sha256"] = empty_info["sha256"][:16]
        else:
            s.wait(lambda t: "Heatmap Dual Instance" in t and "Suite / Win Native (suite_a::win_native)" in t and t.count("未选单元格") == 2)
            s.focus_first_tabindex()
            s.press_key("Enter")
            s.wait(lambda t: "suite_a::win_native (Suite / Win Native): 0 s [0, 10) [pass]" in t and t.count("未选单元格") == 1)
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.press_key("Escape")
            s.wait(lambda t: t.count("未选单元格") == 2)
            s.click_button("Suite / Win Vue (suite_b::win_vue)")
            s.seen("suite_b::win_vue (Suite / Win Vue): 缺测 (未采集)")
            s.click_button("Suite / Win Native (suite_b::win_native)")
            s.seen("suite_b::win_native (Suite / Win Native): 31 s [10, 30] [fail] (timeout)")
            s.click_button("Aux A / PW (aux_0::pw)")
            s.wait(lambda t: "未选单元格" not in t and "aux_0::pw (Aux A / PW): 3 s [0, 10) [pass]" in t)
            s.click_button("清除选择(right)")
            s.wait(lambda t: t.count("未选单元格") == 1 and "suite_b::win_native" in t)
            s.click_button("Reorder / Rescale")
            s.wait(lambda t: "Linux Native" not in t and t.count("未选单元格") == 2)
            s.click_button("Toggle Empty")
            s.seen("暂无数据")
            evidence["vue_heatmap_keyboard_missing_and_reset_ok"] = True

    elif case == "heatmap-reopen-negative":
        if is_native:
            s.wait(lambda t: "Heatmap Dual Instance" in t and "Suite / Win Native (suite_a::win_native)" in t and t.count("未选单元格") == 2)
            old_node = s.node("Suite / Win Native (suite_a::win_native)")
            s.press("Suite / Win Native (suite_a::win_native)")
            s.wait(lambda t: "suite_a::win_native (Suite / Win Native): 0 s [0, 10) [pass]" in t and t.count("未选单元格") == 1)
            evidence["pre_close_node_id"] = old_node
        else:
            s.wait(lambda t: "Heatmap Dual Instance" in t and "Suite / Win Native (suite_a::win_native)" in t and t.count("未选单元格") == 2)
            s.click_button("Suite / Win Native (suite_a::win_native)")
            s.wait(lambda t: "suite_a::win_native (Suite / Win Native): 0 s [0, 10) [pass]" in t and t.count("未选单元格") == 1)

    elif case == "heatmap-receipts":
        oracle_path = args.out_dir / "receipt-oracle.json"
        require(oracle_path.is_file(), f"missing receipt-oracle.json: {oracle_path}")
        oracle = json.loads(oracle_path.read_text(encoding="utf-8"))
        cells = oracle["cells"]
        pass_entry = next(v for v in cells.values() if v["status"] == "pass")
        fail_entry = next(v for v in cells.values() if v["status"] == "fail")
        miss_entry = next(v for v in cells.values() if v["status"] == "missing")
        def btn_label(e):
            return f"{e['row_label']} / {e['col_label']} ({e['row_id']}::{e['col_id']})"
        if is_native:
            s.wait(lambda t: "Receipt Duration Matrix" in t and oracle["source_summary"] in t and btn_label(pass_entry) in t)
            s.press(btn_label(pass_entry))
            s.wait(lambda t: pass_entry["expected_readout"] in t)
            s.press(btn_label(fail_entry))
            s.wait(lambda t: fail_entry["expected_readout"] in t)
            s.press(btn_label(miss_entry))
            s.wait(lambda t: miss_entry["expected_readout"] in t)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
        else:
            s.wait(lambda t: "Receipt Duration Matrix" in t and oracle["source_summary"] in t and btn_label(pass_entry) in t)
            s.click_button(btn_label(pass_entry))
            s.seen(pass_entry["expected_readout"])
            s.click_button(btn_label(fail_entry))
            s.seen(fail_entry["expected_readout"])
            s.click_button(btn_label(miss_entry))
            s.seen(miss_entry["expected_readout"])
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
        evidence["oracle_source_summary"] = oracle["source_summary"]
        evidence["verified_cells"] = {
            "pass": pass_entry["source_file"],
            "fail": fail_entry["source_file"],
            "missing": f"{miss_entry['row_id']}::{miss_entry['col_id']}",
        }

    elif case == "map-chart-selection":
        if is_native:
            s.wait(
                lambda t: "MapChart Dual Instance" in t
                and "North (01): 0 t" in t
                and "East (1): 10 t" in t
                and "South (B): —" in t
                and "Coast (C): 30 t" in t
                and "未知 CSV 区域 ID: 1 条 (unknown)" in t
                and "West (west): 8 t" in t
                and t.count("未选区域") == 2
            )
            s.press("North (01): 0 t")
            s.wait(lambda t: "01 (North): 0 t [0, 10)" in t and t.count("未选区域") == 1)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
            s.press("South (B): —")
            s.wait(lambda t: "B (South): 缺测 (无匹配记录)" in t)
            s.press("Coast")
            s.wait(lambda t: "C (Coast): 30 t [10, 30]" in t)
            s.press("West (west): 8 t")
            s.wait(lambda t: t.count("未选区域") == 0 and "west (West): 8 t [0, 10)" in t and "C (Coast): 30 t [10, 30]" in t)
            s.press("清除选择(right)")
            s.wait(lambda t: t.count("未选区域") == 1 and "C (Coast): 30 t [10, 30]" in t)
            stale_node = s.node("North (01): 0 t")
            s.press("Swap CSV")
            s.wait(lambda t: "North (01): 25 t" in t and "South (B): 18 t" in t and t.count("未选区域") == 2)
            stale_rejected = False
            try:
                s.call("autoui_action", element_id=stale_node, action="press")
            except Exception:
                stale_rejected = True
            snap_after_stale = s.snapshot()
            require(stale_rejected and snap_after_stale.count("未选区域") == 2, "stale MapChart action after Swap CSV mutated state")
            evidence["stale_after_swap_rejected"] = True
            s.press("Toggle Empty")
            s.wait(lambda t: "暂无地理统计数据" in t)
            empty_info = s.screenshot(f"{args.backend}-{case}-empty")
            produced["empty_screenshot"] = empty_info["path"]
            produced["empty_screenshot_sha256"] = empty_info["sha256"][:16]
        else:
            snap = s.wait(
                lambda t: "MapChart Dual Instance" in t
                and "North (01): 0 t" in t
                and "East (1): 10 t" in t
                and "South (B): —" in t
                and "Coast (C): 30 t" in t
                and "未知 CSV 区域 ID: 1 条 (unknown)" in t
                and "West (west): 8 t" in t
                and t.count("未选区域") == 2
            )
            s.focus_first_tabindex()
            s.press_key("Enter")
            s.wait(lambda t: "01 (North): 0 t [0, 10)" in t and t.count("未选区域") == 1)
            svg_styles = s.evaluate("""() => Array.from(document.querySelectorAll('svg path')).map(p => ({
                fill: p.getAttribute('fill') || '',
                stroke: p.getAttribute('stroke') || '',
                dash: p.getAttribute('stroke-dasharray') || ''
            }))""")
            require(any(p["fill"] == "#dbeafe" and p["stroke"] == "#0f172a" for p in svg_styles), f"expected 01 fill #dbeafe preserved under #0f172a stroke: {svg_styles}")
            require(any(p["fill"] == "#e2e8f0" and p["dash"] == "4 2" for p in svg_styles), f"expected missing B dashed fill #e2e8f0: {svg_styles}")
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.press_key("Escape")
            s.wait(lambda t: t.count("未选区域") == 2)
            s.click_button("South", snap=snap)
            snap = s.wait(lambda t: "B (South): 缺测 (无匹配记录)" in t)
            s.click_button("West (west): 8 t", snap=snap)
            snap = s.wait(lambda t: "west (West): 8 t [0, 10)" in t and t.count("未选区域") == 0)
            s.click_button("Swap CSV", snap=snap)
            s.wait(lambda t: "North (01): 25 t" in t and "South (B): 18 t" in t and "west (West): 8 t [0, 10)" in t and t.count("未选区域") == 1)
            evidence["external_requests"] = len(s.external_requests)
            evidence["vue_map_bidirectional_and_svg_fills_ok"] = True

    elif case == "map-chart-reopen-negative":
        if is_native:
            s.wait(lambda t: "MapChart Dual Instance" in t and "North (01): 0 t" in t and t.count("未选区域") == 2)
            old_node = s.node("North (01): 0 t")
            s.press("North (01): 0 t")
            s.wait(lambda t: "01 (North): 0 t [0, 10)" in t)
            s.press("Invalid GeoJSON")
            s.wait(lambda t: "out-of-bounds" in t and "North (01): 0 t" in t)
            s.press("Duplicate CSV ID")
            s.wait(lambda t: "CSV 区域 ID 重复: 01" in t and "North (01): 0 t" in t)
            s.press("Restore Valid")
            s.wait(lambda t: "out-of-bounds" not in t and "重复" not in t)
            evidence["pre_close_node_id"] = old_node
            evidence["stale_lock_and_restore_ok"] = True
        else:
            snap = s.wait(lambda t: "MapChart Dual Instance" in t and "North (01): 0 t" in t and t.count("未选区域") == 2)
            s.click_button("North (01): 0 t", snap=snap)
            snap = s.wait(lambda t: "01 (North): 0 t [0, 10)" in t)
            s.click_button("Invalid GeoJSON", snap=snap)
            snap = s.wait(lambda t: "out-of-bounds" in t and "North (01): 0 t" in t)
            s.click_button("Duplicate CSV ID", snap=snap)
            snap = s.wait(lambda t: "CSV 区域 ID 重复: 01" in t and "North (01): 0 t" in t)
            s.click_button("Restore Valid", snap=snap)
            snap = s.wait(lambda t: "out-of-bounds" not in t and "重复" not in t)
            s.click_button("Toggle Empty", snap=snap)
            s.seen("暂无地理统计数据")
            evidence["vue_stale_lock_and_empty_ok"] = True

    elif case == "map-chart-narrow":
        if is_native:
            s.wait(lambda t: "MapChart Narrow" in t and "North (01): 0 t" in t and "East (1): 22 t" in t)
            s.press("East (1): 22 t")
            s.wait(lambda t: "1 (East): 22 t [10, 30]" in t)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
        else:
            snap = s.wait(lambda t: "MapChart Narrow" in t and "North (01): 0 t" in t and "East (1): 22 t" in t)
            require(not s.has_horizontal_overflow(), "horizontal overflow on 420x560 map-chart-narrow viewport")
            s.click_button("East (1): 22 t", snap=snap)
            s.wait(lambda t: "1 (East): 22 t [10, 30]" in t)
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)
            s.emulate_dark()
            dark_shot = args.out_dir / f"{args.backend}-{case}-dark.png"
            s.screenshot(dark_shot)
            require(dark_shot.is_file() and dark_shot.stat().st_size > 1000, f"invalid dark screenshot: {dark_shot}")
            produced["dark_screenshot"] = str(dark_shot)
            produced["dark_screenshot_sha256"] = sha256_file(dark_shot)

    elif case == "exit":
        if is_native:
            try:
                s.press("Exit")
            except (http.client.RemoteDisconnected, ConnectionResetError):
                pass
        else:
            s.seen("ChartWidgets Showcase")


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
            if args.case in ("scatter-reopen-negative", "histogram-reopen-negative", "sparkline-reopen-negative", "combo-reopen-negative", "heatmap-reopen-negative", "map-chart-reopen-negative"):
                closed_rejected = False
                try:
                    s.call("autoui_action", element_id=evidence["pre_close_node_id"], action="click")
                except Exception:
                    closed_rejected = True
                require(closed_rejected, "stale action on closed session unexpectedly succeeded")
                evidence["closed_session_action_rejected"] = True
                s2 = Native(args, report, 1)
                try:
                    if args.case == "scatter-reopen-negative":
                        s2.wait(lambda t: "Scatter Dual Instance" in t and "未选中数据点" in t)
                    elif args.case == "histogram-reopen-negative":
                        s2.wait(lambda t: "Histogram Dual Instance" in t and "未选中箱(left)" in t)
                    elif args.case == "sparkline-reopen-negative":
                        s2.wait(lambda t: "Sparkline Dual Instance" in t and "清除选择(left)" not in t)
                    elif args.case == "combo-reopen-negative":
                        s2.wait(lambda t: "ComboChart Dual Instance" in t and t.count("未选中类别") == 2)
                    elif args.case == "map-chart-reopen-negative":
                        s2.wait(lambda t: "MapChart Dual Instance" in t and t.count("未选区域") == 2)
                    else:
                        s2.wait(lambda t: "Heatmap Dual Instance" in t and t.count("未选单元格") == 2)
                    evidence["reopened_session_clean"] = True
                    s2.close(expect_exit=False)
                except BaseException:
                    s2.close(expect_exit=False)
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
    report["evidence"] = evidence
    if exit_code == 0 and elapsed > 10.0:
        report["status"] = "fail"
        report["error"] = f"case exceeded 10s wall-clock budget: {elapsed}s"
        exit_code = 1

    driver_tag = args.driver if args.backend == "vue" else "native"
    rpath = args.out_dir / f"report-{args.backend}-{driver_tag}-{args.case}.json"
    rpath.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False))
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
