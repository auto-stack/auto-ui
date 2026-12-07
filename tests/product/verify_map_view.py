#!/usr/bin/env python3
"""Exercise packages/map-view/ and AutoWeather integration (PLAN-140) in real native VM and Vue sessions.

Exit codes: 0 pass, 1 fail, 2 not_run.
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

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_collection_view import BrowserMcp
from verify_data_table_view import QuietHttp
from verify_file_dialog import Session, require, windows_for
from verify_pagination import bindable_port
from verify_search_field_and_filter_bar import owned_tree
from wayland_session import close_native_window_linux, native_vm_command, prepare_native_env

PLAN = "PLAN-140"
REVISION = 1
ROOT = Path(__file__).resolve().parents[2]
WEATHER_ROOT = ROOT.parent / "auto-weather"
DEMO = "examples/map-view-demo"
NARROW = "examples/map-view-narrow"
WEATHER = "auto-weather"

INPUTS = {
    DEMO: ("packages/map-view",),
    NARROW: ("packages/map-view",),
    WEATHER: (),
}

CASES = {
    "geojson-oracle": DEMO,
    "invalid-and-empty": DEMO,
    "dual-map-viewport": DEMO,
    "narrow-visual": NARROW,
    "autoweather-city-sync": WEATHER,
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
    src_origin = WEATHER_ROOT if app_rel == WEATHER else (ROOT / app_rel)
    copy_tree(src_origin, src_root / app_rel)
    for dep in INPUTS[app_rel]:
        copy_tree(ROOT / dep, src_root / dep)

    env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin), RUST_MIN_STACK="16777216")
    vue_digest = None
    if args.backend == "vue":
        app_dir = src_root / app_rel
        run_cmd([str(args.auto_bin), "gen"], app_dir, env, timeout=90)
        vue_dir = generated_app(args)
        npm_cmd = "npm.cmd" if os.name == "nt" else "npm"
        if not (vue_dir / "node_modules").exists():
            run_cmd([npm_cmd, "install"], vue_dir, env, timeout=120)
        run_cmd([npm_cmd, "run", "build"], vue_dir, env, timeout=90)
        dist_index = vue_dir / "dist" / "index.html"
        require(dist_index.is_file(), f"missing built vue dist: {dist_index}")
        vue_digest = sha256_file(dist_index)

    pkg_dir = (src_root / WEATHER / "vendor" / "map-view") if app_rel == WEATHER else (src_root / "packages" / "map-view")
    manifest = {
        "plan": PLAN,
        "revision": REVISION,
        "backend": args.backend,
        "case": args.case,
        "app": app_rel,
        "auto_bin": str(args.auto_bin),
        "ui_tool_bin": str(args.ui_tool_bin),
        "source_digest": tree_digest(src_root / app_rel),
        "pkg_digest": tree_digest(pkg_dir),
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
    app_rel = CASES[args.case]
    pkg_dir = (src_root / WEATHER / "vendor" / "map-view") if app_rel == WEATHER else (src_root / "packages" / "map-view")
    require(m["source_digest"] == tree_digest(src_root / app_rel), "prepared source digest mismatch")
    require(m["pkg_digest"] == tree_digest(pkg_dir), "prepared package digest mismatch")
    if args.backend == "vue":
        dist_index = generated_app(args) / "dist" / "index.html"
        require(dist_index.is_file(), f"missing vue dist: {dist_index}")
        require(m["vue_dist_digest"] == sha256_file(dist_index), "prepared vue dist digest mismatch")


def seed_weather_data(data_root: Path):
    wdir = data_root / "auto-weather"
    wdir.mkdir(parents=True, exist_ok=True)
    cities = {
        "cities": [
            {"id": "39.90_116.40", "name": "Beijing", "lat": "39.90", "lon": "116.40"},
            {"id": "31.23_121.47", "name": "Shanghai", "lat": "31.23", "lon": "121.47"},
        ]
    }
    settings = {
        "temp_unit": "c",
        "wind_unit": "kmh",
        "lang": "en",
        "startup": "last",
        "last_id": "39.90_116.40",
    }
    (wdir / "cities.json").write_text(json.dumps(cities), encoding="utf-8")
    (wdir / "settings.json").write_text(json.dumps(settings), encoding="utf-8")
    return wdir


class Native(Session):
    def node(self, label, kind="button"):
        matches = []
        for node_id, raw in re.findall(r"\b" + kind + r' #((?:vnode|aura)_\d+) "([^"\n]*)"', self.snapshot()):
            visible, _, title = raw.partition("\uee03")
            visible = visible.rsplit("\uee02", 1)[-1]
            if visible == label or title == label:
                matches.append(node_id)
        require(len(matches) >= 1, f"Expected at least one current {kind}: {label}; found {matches}")
        return matches[0]

    def press_nth(self, label, nth=0):
        matches = []
        for node_id, raw in re.findall(r'\bbutton #((?:vnode|aura)_\d+) "([^"\n]*)"', self.snapshot()):
            visible, _, title = raw.partition("\uee03")
            visible = visible.rsplit("\uee02", 1)[-1]
            if visible == label or title == label:
                matches.append(node_id)
        require(len(matches) > nth, f"Expected button[{nth}] {label}; found {matches}")
        self.call("autoui_action", element_id=matches[nth], action="press")

    def __init__(self, args, report, index):
        self.out = args.out_dir
        self.index = index
        self.trace = []
        self.port = bindable_port(19600 + (os.getpid() % 400) * 3)
        self.log = (self.out / f"native-{index}.log").open("wb")
        self.command = [str(args.auto_bin), "run", "-r", "vm"]
        env = dict(
            os.environ,
            AUTO_UI_TOOL_BIN=str(args.ui_tool_bin),
            AUTOUI_MCP_PORT=str(self.port),
            AUTO_VM_STORAGE_FILE=str(self.out / f"vm-storage-{index}.json"),
        )
        env.pop("AUTOUI_TEST_FIXTURES", None)
        if CASES[args.case] == WEATHER:
            data_root = self.out / "weather-data"
            wdir = seed_weather_data(data_root)
            env["AUTO_WEATHER_DATA_DIR"] = str(wdir)
            env["AUTO_WEATHER_OFFLINE"] = "1"
            env["LOCALAPPDATA"] = str(data_root)
            env["XDG_DATA_HOME"] = str(data_root)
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
            deadline = time.monotonic() + 6.0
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
                self.wait(lambda t: "MapView Showcase" in t, timeout=4.5)
            elif app == NARROW:
                self.wait(lambda t: "Narrow Map" in t, timeout=4.5)
            else:
                self.wait(lambda t: "City Map" in t, timeout=5.0)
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
    def __init__(self, page=None, browser=None, output_dir=None):
        self.page = page
        self.browser = browser
        self.output_dir = output_dir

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

    def click_button(self, name: str, nth: int = 0):
        if self.page:
            self.page.get_by_role("button", name=name, exact=True).nth(nth).click()
            return
        self.browser.call("browser_click", element=name)

    def svg_circles(self):
        js = "() => Array.from(document.querySelectorAll('svg circle')).map(e => ({cx: parseFloat(e.getAttribute('cx')), cy: parseFloat(e.getAttribute('cy'))}))"
        if self.page:
            return self.page.locator("svg circle").evaluate_all(
                "els => els.map(e => ({cx: parseFloat(e.getAttribute('cx')), cy: parseFloat(e.getAttribute('cy'))}))"
            )
        return self.browser.call("browser_evaluate", function=js)

    def has_horizontal_overflow(self) -> bool:
        js = "() => document.documentElement.scrollWidth > document.documentElement.clientWidth + 2"
        if self.page:
            return self.page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth + 2")
        return bool(self.browser.call("browser_evaluate", function=js))


@contextmanager
def browser_site(args):
    dist = generated_app(args) / "dist"
    port = bindable_port(19800 + (os.getpid() % 400) * 2)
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

        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            vw = 420 if CASES[args.case] == NARROW else 1280
            vh = 560 if CASES[args.case] == NARROW else 800
            page = browser.new_page(viewport={"width": vw, "height": vh})
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.goto(url, wait_until="networkidle")
            s = VueSession(page=page, output_dir=args.out_dir)
            app = CASES[args.case]
            if app == DEMO:
                s.seen("MapView Showcase")
            elif app == NARROW:
                s.seen("Narrow Map")
            else:
                s.seen("City Map")
            report["sessions"].append({"url": url, "driver": "playwright", "index": index})
            try:
                yield s
                require(not errors, f"pageerror: {errors}")
            finally:
                browser.close()
    else:
        cfg = json.loads(args.browser_mcp_config.read_text(encoding="utf-8"))
        with BrowserMcp(cfg, args.out_dir / f"mcp-{index}.log") as mcp:
            mcp.call("browser_navigate", url=url)
            s = VueSession(browser=mcp, output_dir=args.out_dir)
            yield s


def project_oracle(lon: float, lat: float, clon: float = 115.0, clat: float = 32.0, zoom: float = 2.0):
    x = 280.0 + (lon - clon) * (280.0 / 180.0) * zoom
    y = 160.0 - (lat - clat) * (160.0 / 85.0) * zoom
    return x, y


def run_case(args, s, evidence, produced):
    is_native = args.backend == "native"
    case = args.case

    if case == "geojson-oracle":
        ex, ey = project_oracle(116.40, 39.90)
        evidence["beijing_oracle"] = {"cx": round(ex, 2), "cy": round(ey, 2)}
        if is_native:
            s.wait(lambda t: "Beijing" in t and "Shanghai" in t and "DonutZone" in t)
        else:
            s.seen("Beijing")
            s.seen("DonutZone")
            circles = s.svg_circles()
            require(len(circles) >= 4, f"expected >=4 circles, got {circles}")
            matched = any(abs(c["cx"] - ex) <= 1.0 and abs(c["cy"] - ey) <= 1.0 for c in circles)
            require(matched, f"no circle matched Beijing oracle ({ex}, {ey}) in {circles}")

    elif case == "invalid-and-empty":
        if is_native:
            s.press("Invalid GeoJSON")
            s.wait(lambda t: "out-of-bounds" in t and "Beijing" in t)
            s.press("Empty Collection")
            s.wait(lambda t: "暂无地理要素" in t)
            s.press("Valid Dataset")
            s.wait(lambda t: "暂无地理要素" not in t and "Beijing" in t)
            s.press_nth("Beijing", 0)
            s.wait(lambda t: "selA=beijing" in t)
        else:
            s.click_button("Invalid GeoJSON")
            s.seen("out-of-bounds")
            s.seen("Beijing")
            s.click_button("Empty Collection")
            s.seen("暂无地理要素")
            s.click_button("Valid Dataset")
            s.seen("Beijing")
            s.click_button("Beijing", 0)
            s.seen("selA=beijing")

    elif case == "dual-map-viewport":
        if is_native:
            s.wait(lambda t: "Zoom In" in t and "Beijing" in t)
            s.press_nth("Zoom In", 0)
            s.wait(lambda t: "zoomA=4" in t)
            s.press_nth("Beijing", 0)
            s.wait(lambda t: "selA=beijing" in t and "selB=-" in t)
            s.press_nth("Shanghai", 1)
            s.wait(lambda t: "selB=shanghai" in t and "selA=beijing" in t)
        else:
            s.click_button("Zoom In", 0)
            s.seen("zoomA=4")
            s.click_button("Beijing", 0)
            s.seen("selA=beijing")
            s.seen("selB=-")
            s.click_button("Shanghai", 1)
            s.seen("selB=shanghai")
            s.seen("selA=beijing")

    elif case == "narrow-visual":
        if is_native:
            s.wait(lambda t: "Narrow Map" in t and "Beijing" in t)
            s.press("Show Empty")
            s.wait(lambda t: "暂无城市标记" in t)
            s.press("Restore Cities")
            s.wait(lambda t: "Beijing" in t)
            info = s.screenshot(f"{args.backend}-{case}")
            produced["screenshot"] = info["path"]
            produced["screenshot_sha256"] = info["sha256"][:16]
        else:
            s.seen("Narrow Map")
            require(not s.has_horizontal_overflow(), "horizontal overflow on 420x560 narrow viewport")
            s.click_button("Show Empty")
            s.seen("暂无城市标记")
            s.click_button("Restore Cities")
            s.seen("Beijing")
            shot = args.out_dir / f"{args.backend}-{case}.png"
            s.screenshot(shot)
            require(shot.is_file() and shot.stat().st_size > 1000, f"invalid screenshot: {shot}")
            produced["screenshot"] = str(shot)
            produced["screenshot_sha256"] = sha256_file(shot)

    elif case == "autoweather-city-sync":
        if is_native:
            s.wait(lambda t: "City Map" in t and "Beijing" in t and t.count('"Shanghai"') >= 2)
            s.press_nth("Shanghai", 1)
            settings_file = args.out_dir / "weather-data" / "auto-weather" / "settings.json"
            deadline = time.monotonic() + 3.0
            ok = False
            while time.monotonic() < deadline:
                if settings_file.is_file() and "31.23_121.47" in settings_file.read_text(encoding="utf-8"):
                    ok = True
                    break
                time.sleep(0.05)
            require(ok, f"expected last_id=31.23_121.47 persisted in {settings_file}")
        else:
            s.seen("City Map")

    elif case == "exit":
        if is_native:
            try:
                s.press("Exit")
            except (http.client.RemoteDisconnected, ConnectionResetError):
                pass
        else:
            s.seen("MapView Showcase")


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
    driver_tag = args.driver if args.backend == "vue" else "native"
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
    report["evidence"] = evidence
    if exit_code == 0 and elapsed > 10.0:
        report["status"] = "fail"
        report["error"] = f"case exceeded 10s wall-clock budget: {elapsed}s"
        exit_code = 1

    rpath = args.out_dir / f"report-{args.backend}-{driver_tag}-{args.case}.json"
    rpath.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False))
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
