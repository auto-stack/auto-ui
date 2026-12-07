#!/usr/bin/env python3
"""Exercise the official media-preview consumer through native MCP or Chrome.

Prepare the relocated app, synthetic media, and Vue dependencies before running
the verification command. The run consumes those materials with ordinary controls.
"""
import argparse
import contextlib
import ctypes
from functools import partial
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import threading
import time

from verify_file_dialog import Session, free_port, sha, windows_for
from wayland_session import close_native_window_linux

REPO = Path(__file__).resolve().parents[2]
APP_SOURCE = REPO / "examples/media-preview"
PACKAGE_SOURCE = REPO / "packages/media-player"
MEDIA_FILES = ("audio.wav", "video.webm", "broken.webm")
VUE_PROJECT = Path("examples/media-preview/gen/front/vue")
VUE_ASSETS = VUE_PROJECT / "dist"


def directory_inputs(root):
    return {path.relative_to(root).as_posix(): sha(path) for path in sorted(root.rglob("*"))
            if path.is_file()}


def workspace_inputs():
    return {
        str(path.relative_to(REPO)): sha(path)
        for root in (APP_SOURCE, PACKAGE_SOURCE)
        for path in sorted(root.rglob("*.at"))
        if "gen" not in path.relative_to(root).parts
    }


def prepare(args):
    stage = args.out_dir
    stage.mkdir(parents=True, exist_ok=False)
    app = stage / "examples/media-preview"
    inputs = workspace_inputs()
    for name in inputs:
        target = stage / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO / name, target)
    media_port = free_port()
    pane = app / "src/front/media_preview_pane.at"
    pane.write_text(pane.read_text(encoding="utf-8-sig").replace(":4190/", f":{media_port}/"),
                    encoding="utf-8")
    media = stage / "media"
    media.mkdir()
    ffmpeg = args.ffmpeg or shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("fixture_preparation: set --ffmpeg to a build with libvpx and libopus")
    base = [str(ffmpeg), "-hide_banner", "-loglevel", "error", "-nostdin"]
    subprocess.run(base + [
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=22050:duration=4",
        "-c:a", "pcm_s16le", str(media / "audio.wav"),
    ], check=True)
    subprocess.run(base + [
        "-f", "lavfi", "-i", "color=c=red:s=160x90:r=12:d=12",
        "-f", "lavfi", "-i", "color=c=blue:s=160x90:r=12:d=12",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=24",
        "-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0[v]", "-map", "[v]", "-map", "2:a",
        "-c:v", "libvpx", "-pix_fmt", "yuv420p", "-c:a", "libopus", str(media / "video.webm"),
    ], check=True)
    (media / "broken.webm").write_bytes(b"This fixture is not media.\n")
    vue_assets = {}
    if args.backend == "vue":
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin), NODE_ENV="development")
        pnpm = shutil.which("pnpm")
        if not pnpm:
            raise RuntimeError("vue_preparation: pnpm is required")
        with (stage / "prepare-vue.log").open("wb") as log:
            subprocess.run([str(args.auto_bin), "gen", "-p"], cwd=app, env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
            subprocess.run([pnpm, "install"], cwd=stage / VUE_PROJECT, env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
            subprocess.run([pnpm, "exec", "vite", "build", "--mode", "development", "--minify", "false"],
                           cwd=stage / VUE_PROJECT, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
        vue_assets = directory_inputs(stage / VUE_ASSETS)
        assert "index.html" in vue_assets
    manifest = {
        "backend": args.backend, "media_port": media_port, "source": inputs, "vue_assets": vue_assets,
        "materialized": {name: sha(stage / name) for name in inputs},
        "tools": {"auto": sha(args.auto_bin), "ui_tool": sha(args.ui_tool_bin)},
        "fixtures": {name: sha(media / name) for name in MEDIA_FILES},
    }
    (stage / "prepared.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")


class FixtureFiles(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass

    def do_GET(self):
        name = self.path.removeprefix("/")
        if name == "expired.webm":
            self.server.expired_requested.set()
            self.send_error(410)
            return
        if name not in MEDIA_FILES:
            return super().do_GET()
        if name == "audio.wav" and not self.server.audio_ready.wait(timeout=3):
            self.send_error(504)
            return
        data = (self.server.media / name).read_bytes()
        start, end = 0, len(data) - 1
        byte_range = self.headers.get("Range")
        if byte_range:
            match = re.fullmatch(r"bytes=(\d+)-(\d*)", byte_range)
            if not match:
                self.send_error(416)
                return
            start = int(match[1])
            end = min(int(match[2]), end) if match[2] else end
            if start > end:
                self.send_error(416)
                return
        self.send_response(206 if byte_range else 200)
        self.send_header("Content-Type", "audio/wav" if name.endswith(".wav") else "video/webm")
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Cache-Control", "no-store")
        if byte_range:
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(data)}")
        self.end_headers()
        try:
            self.wfile.write(data[start:end + 1])
        except ConnectionError:
            # Replacing the media can cancel an in-flight range request.
            pass


@contextlib.contextmanager
def fixture_server(media, port, site):
    handler = partial(FixtureFiles, directory=site)
    with http.server.ThreadingHTTPServer(("127.0.0.1", port), handler) as server:
        server.media = media
        server.expired_requested = threading.Event()
        server.audio_ready = threading.Event()
        server.audio_ready.set()
        worker = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05},
                                  daemon=True)
        worker.start()
        try:
            yield server
        finally:
            server.audio_ready.set()
            server.shutdown()
            worker.join()


@contextlib.contextmanager
def child(command, cwd, env, log_path):
    with log_path.open("wb") as log:
        process = subprocess.Popen(command, cwd=cwd, env=env, stdout=log,
                                   stderr=subprocess.STDOUT,
                                   creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
                                   start_new_session=os.name != "nt")
        try:
            yield process
        finally:
            if process.poll() is None:
                if os.name == "nt":
                    subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"],
                                   capture_output=True, timeout=5)
                else:
                    import signal
                    os.killpg(process.pid, signal.SIGTERM)
                process.wait(timeout=5)


def native_process_tree(process):
    import psutil

    parent = psutil.Process(process.pid)
    return {parent, *parent.children(recursive=True)}


class Native(Session):
    def __init__(self, process, port, out, index):
        self.process, self.port, self.out, self.index = process, port, out, index
        self.trace = []
        self.wait_text("未选择媒体", timeout=8)
        deadline = time.monotonic() + 1.0
        while True:
            self.owned = native_process_tree(process)
            self.windows = windows_for({p.pid for p in self.owned})
            if len(self.windows) == 1:
                break
            assert time.monotonic() < deadline, (self.windows, self.owned)
            time.sleep(.02)

    def wait_text(self, label, timeout=3):
        return self.wait(lambda tree: f'"{label}"' in tree, timeout=timeout)

    def wait_time(self, lower, upper, timeout=3):
        def within(tree):
            match = re.search(r'"(\d+(?:\.\d+)?) / \d+(?:\.\d+)? 秒"', tree)
            return match is not None and lower <= float(match[1]) <= upper
        return self.wait(within, timeout=timeout)

    def seek_input(self):
        match = re.search(r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "定位秒数"', self.snapshot())
        assert match, "seeking input is absent"
        return match[1]

    def fill_seek(self, value):
        self.call("autoui_type", element_id=self.seek_input(), text=str(value))

    def submit_seek(self):
        self.call("autoui_action", element_id=self.seek_input(), action="submit")

    def disabled(self, label):
        pattern = r'button #(?:vnode|aura)_\d+ "' + re.escape(label) + r'" \{[^}]*\}'
        button = re.search(pattern, self.snapshot())
        return bool(button and "disabled" in button[0])

    def action_node(self, label, index):
        buttons = re.findall(
            r'button #((?:vnode|aura)_\d+) "' + re.escape(label) + '"', self.snapshot())
        return buttons[index]

    def press_at(self, label, index):
        node = self.action_node(label, index)
        self.call("autoui_action", element_id=node, action="press")
        return node

    def verify_removed(self, node, action="press"):
        error, message = self.call("autoui_action", allow_error=True, element_id=node, action=action)
        assert error and re.search(r"VNode not found|Stale action identity", message), message

    def resize(self, width=420, height=560):
        user = ctypes.windll.user32
        user.SetWindowPos.argtypes = [
            ctypes.c_void_p, ctypes.c_void_p, ctypes.c_int, ctypes.c_int,
            ctypes.c_int, ctypes.c_int, ctypes.c_uint,
        ]
        assert user.SetWindowPos(self.windows[0]["handle"], None, 0, 0, width, height, 0x16)

    def capture(self):
        from ctypes import wintypes
        from PIL import Image
        import win32gui
        import win32ui

        hwnd = self.windows[0]["handle"]
        awareness = ctypes.windll.user32.SetThreadDpiAwarenessContext
        awareness.argtypes = [ctypes.c_void_p]
        awareness.restype = ctypes.c_void_p
        previous_context = awareness(ctypes.c_void_p(-4))  # PER_MONITOR_AWARE_V2
        assert previous_context
        try:
            left, top, right, bottom = win32gui.GetClientRect(hwnd)
            size = (right - left, bottom - top)
            raw_dc = win32gui.GetDC(hwnd)
            window_dc = win32ui.CreateDCFromHandle(raw_dc)
            capture_dc = window_dc.CreateCompatibleDC()
            bitmap = win32ui.CreateBitmap()
            bitmap.CreateCompatibleBitmap(window_dc, *size)
            previous_bitmap = capture_dc.SelectObject(bitmap)
            try:
                print_window = ctypes.windll.user32.PrintWindow
                print_window.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
                # PW_CLIENTONLY | PW_RENDERFULLCONTENT includes the composed GPU surface.
                assert print_window(hwnd, capture_dc.GetSafeHdc(), 3), "Window capture failed"
                return Image.frombytes("RGB", size, bitmap.GetBitmapBits(True), "raw", "BGRX", 0, 1)
            finally:
                capture_dc.SelectObject(previous_bitmap)
                win32gui.DeleteObject(bitmap.GetHandle())
                capture_dc.DeleteDC()
                win32gui.ReleaseDC(hwnd, raw_dc)
        finally:
            awareness(previous_context)

    def screenshot(self, name):
        path = self.out / f"{self.index}-{name}.png"
        self.capture().save(path, compress_level=1)
        return {"path": str(path), "sha256": sha(path)}

    def frame(self, label, channel):
        deadline = time.monotonic() + 1.2
        while True:
            frame = self.capture()
            pixels = frame.resize((80, 100)).get_flattened_data()
            colored = sum(pixel[channel] > 135 and all(
                pixel[channel] > other + 75 for index, other in enumerate(pixel) if index != channel
            ) for pixel in pixels)
            if colored > 80:
                frame.save(self.out / f"{self.index}-{label}.png", compress_level=1)
                return
            assert time.monotonic() < deadline, (label, colored, frame.size)
            time.sleep(.025)

    def close_window(self):
        self.owned |= native_process_tree(self.process)
        window = self.windows[0]["handle"]
        if os.name == "nt":
            assert ctypes.windll.user32.PostMessageW(window, 0x10, 0, 0)
        else:
            close_native_window_linux(self.process, self.owned)
        assert self.process.wait(timeout=5) == 0
        import psutil

        _, remaining = psutil.wait_procs(self.owned, timeout=1.0)
        assert not remaining, remaining
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            listener.bind(("127.0.0.1", self.port))


class Browser:
    def __init__(self, page, out):
        self.page, self.out = page, out

    def press(self, label):
        self.page.get_by_role("button", name=label, exact=True).click(timeout=2000)

    def press_at(self, label, index):
        locator = self.page.get_by_role("button", name=label, exact=True).nth(index)
        node = locator.element_handle(timeout=2000)
        locator.click(timeout=2000)
        return node

    def verify_removed(self, node):
        assert not node.evaluate("(node) => node.isConnected")

    def wait_text(self, label, timeout=3):
        self.page.get_by_text(label, exact=True).first.wait_for(timeout=timeout * 1000)
        return self.page.locator("body").inner_text(timeout=1000)

    def wait_time(self, lower, upper, timeout=3):
        self.page.wait_for_function("""([lower, upper]) => {
            const time = document.querySelector("video").currentTime
            return lower <= time && time <= upper
        }""", arg=[lower, upper], timeout=timeout * 1000)

    def fill_seek(self, value):
        self.page.get_by_placeholder("定位秒数").fill(str(value))

    def submit_seek(self):
        self.page.get_by_placeholder("定位秒数").press("Enter", timeout=2000)

    def disabled(self, label):
        return self.page.get_by_role("button", name=label, exact=True).is_disabled()

    def screenshot(self, name):
        target = self.out / f"vue-{name}.png"
        self.page.screenshot(path=target, timeout=2000, animations="disabled")
        return {"path": str(target), "sha256": sha(target)}

    def frame(self, label, channel):
        self.page.wait_for_function("""channel => {
            const video = document.querySelector("video");
            if (!video.videoWidth || video.seeking) return false;
            const canvas = document.createElement("canvas");
            canvas.width = canvas.height = 1;
            const context = canvas.getContext("2d", {willReadFrequently: true});
            context.drawImage(video, 0, 0, 1, 1);
            const pixel = context.getImageData(0, 0, 1, 1).data;
            return pixel[channel] > 135 && [0, 1, 2].every(
                index => index === channel || pixel[channel] > pixel[index] + 75
            );
        }""", arg=channel, timeout=1500)
        self.screenshot(label)


def case(report, name, behavior):
    then = time.monotonic()
    try:
        behavior()
    except Exception as error:
        report.append({"id": name, "result": "fail", "seconds": time.monotonic() - then,
                       "detail": str(error)})
        raise
    seconds = time.monotonic() - then
    report.append({"id": name, "result": "pass" if seconds <= 10 else "fail", "seconds": seconds})
    assert seconds <= 10, f"{name} exceeded the 10-second case budget"

def playback(driver, server, report):
    def audio():
        server.audio_ready.clear()
        try:
            driver.press("试听 WAV")
            state = driver.wait_text("载入中…")
            assert "时长未知" in state and driver.disabled("定位")
            driver.screenshot("loading")
        finally:
            server.audio_ready.set()
        assert re.search(r"0 / 4 秒", driver.wait_text("已暂停"))
        driver.press("提高音量")
        driver.press("1.5×")
        driver.press("播放")
        driver.wait_text("正在播放")
        driver.wait_time(0.2, 3.9)
        driver.wait_text("60%")
        driver.press("暂停")
        driver.wait_text("已暂停")
        assert driver.disabled("1.5×")
        if isinstance(driver, Browser):
            video = driver.page.locator("video")
            assert video.evaluate("(video) => video.paused && video.volume === .6 && video.playbackRate === 1.5")

    def repeat_seek():
        driver.press("预览 WebM")
        driver.wait_text("已暂停")
        driver.fill_seek(20)
        driver.press("定位")
        driver.wait_time(19.9, 20.1)
        driver.frame("blue-seek", 2)
        driver.press("播放")
        driver.wait_text("正在播放")
        driver.wait_time(20.02, 23)
        driver.fill_seek(10)
        driver.press("定位")
        driver.wait_time(9.9, 10.25)
        driver.frame("red-seek", 0)
        driver.wait_time(10.35, 14)
        driver.fill_seek(10)
        driver.submit_seek()
        driver.wait_time(9.9, 10.25)
        driver.press("暂停")
        driver.wait_text("已暂停")

    def independent_instances():
        if isinstance(driver, Native):
            driver.resize(900, 920)
        driver.press("播放")
        driver.press("打开副视图")
        driver.wait_text("副视图")
        alternate = driver.press_at("试听 WAV", 1)
        timeline = driver.wait_text("已暂停")
        assert re.search(r"0 / 4 秒", timeline)
        driver.press("关闭副视图")
        driver.wait_text("打开副视图")
        driver.verify_removed(alternate)
        driver.wait_time(10.3, 22)
        driver.wait_text("正在播放")
        if isinstance(driver, Native):
            driver.resize()

    def progress_click_and_drag():
        driver.press("预览 WebM")
        driver.wait_text("已暂停")
        driver.fill_seek(10)
        driver.press("定位")
        driver.wait_time(9.9, 10.1)
        driver.frame("typed-red-control", 0)

        bar = driver.page.get_by_role("progressbar")
        box = bar.bounding_box()
        assert box and box["width"] > 10 and box["height"] > 1, box
        y = box["y"] + box["height"] / 2
        driver.page.mouse.move(box["x"] + box["width"] * .75, y)
        driver.page.mouse.down()
        try:
            driver.wait_time(17.8, 18.2)
            driver.page.mouse.move(box["x"] + box["width"] * .85, y, steps=4)
            driver.wait_time(20.2, 20.6)
        finally:
            driver.page.mouse.up()
        driver.frame("pointer-blue-seek", 2)

    def bad_source():
        driver.press("损坏文件")
        driver.wait_text("播放失败")
        assert driver.disabled("定位") and not driver.disabled("播放")
        driver.screenshot("failed-source")
        driver.press("过期地址")
        assert server.expired_requested.wait(timeout=2), "the current media did not fetch the expired URI"
        state = driver.wait_text("播放失败")
        assert "播放结束" not in state and driver.disabled("定位")
        driver.press("清除媒体")
        driver.wait_text("未选择媒体")
        assert driver.disabled("播放")

    case(report, "pcm-wav-play-pause", audio)
    case(report, "vp8-webm-seek-replay", repeat_seek)
    case(report, "independent-instance-and-removed-control", independent_instances)
    if isinstance(driver, Browser):
        case(report, "progress-click-and-drag", progress_click_and_drag)
    case(report, "invalid-source-and-clear", bad_source)


def verify_eof_and_rebind(driver, report):
    def seek_after_eof():
        driver.press("预览 WebM")
        driver.wait_text("已暂停")
        driver.fill_seek(23.5)
        driver.press("定位")
        driver.wait_time(23.3, 23.7)
        driver.press("播放")
        driver.wait_text("播放结束")
        assert not driver.disabled("定位")
        driver.fill_seek(10)
        driver.press("定位")
        driver.wait_time(9.9, 10.25)
        driver.wait_text("已暂停")
        driver.frame("seek-after-eof", 0)

    def rebind():
        if isinstance(driver, Native):
            old_play = driver.node("播放")
            old_seek = driver.node("定位")
            old_input = driver.seek_input()
        else:
            old_play = driver.page.get_by_role("button", name="播放", exact=True).element_handle()
            old_seek = driver.page.get_by_role("button", name="定位", exact=True).element_handle()
            old_input = driver.page.get_by_placeholder("定位秒数").element_handle()

        driver.press("试听 WAV")
        assert "0 / 4 秒" in driver.wait_text("已暂停")
        driver.verify_removed(old_play)
        driver.verify_removed(old_seek)
        if isinstance(driver, Native):
            driver.verify_removed(old_input, "submit")
        else:
            driver.verify_removed(old_input)
        driver.wait_time(0, 0.01)
        driver.press("降低音量")
        driver.wait_text("40%")
        driver.press("播放")
        driver.wait_text("正在播放")
        if isinstance(driver, Native):
            pause = driver.node("暂停")
            driver.wait_time(.3, 3.9)
            assert driver.node("暂停") == pause
            driver.call("autoui_action", element_id=pause, action="press")
        else:
            driver.wait_time(.3, 3.9)
            driver.press("暂停")
        driver.wait_text("已暂停")

    case(report, "seek-after-real-eof", seek_after_eof)
    case(report, "source-change-rejects-held-control", rebind)


def verify_native(args, app, server, results, start):
    stage = args.out_dir
    env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
    lib = os.environ.get("AUTO_MPV_LIB")
    if args.expect_unavailable:
        lib = stage / "nonexistent-libmpv.dll"
        assert not lib.exists()
        env["AUTO_MPV_LIB"] = str(lib)
    elif not lib or not Path(lib).is_file():
        raise RuntimeError("native_preparation: set AUTO_MPV_LIB to the prepared library")
    results["libmpv"] = {"path": str(lib), "sha256": None if args.expect_unavailable else sha(lib)}
    port = free_port()
    env["AUTOUI_MCP_PORT"] = str(port)
    command = [str(args.auto_bin), "run", "-r", "vm", "-B", str(free_port())]
    if args.expect_unavailable:
        def unavailable():
            with child(command, app, env, stage / "native-unavailable.log") as process:
                driver = Native(process, port, stage, "native-unavailable")
                driver.press("预览 WebM")
                state = driver.wait_text("播放后端不可用")
                assert "时长未知" in state
                assert driver.disabled("定位") and driver.disabled("播放")
                driver.screenshot("missing-libmpv")
                driver.close_window()
                driver.save()

        case(results["cases"], "native-missing-libmpv", unavailable)
    else:
        name = "native-eof" if args.check_eof_and_rebind else "native"
        with child(command, app, env, stage / f"{name}.log") as process:
            driver = Native(process, port, stage, name)
            results["windows"] = driver.windows
            driver.resize()
            results["startup_seconds"] = time.monotonic() - start
            if args.check_eof_and_rebind:
                verify_eof_and_rebind(driver, results["cases"])
            else:
                driver.screenshot("empty-light")
                playback(driver, server, results["cases"])
                driver.press("切换主题")
                driver.wait_text("未选择媒体")
                driver.screenshot("empty-dark")
            cleanup = time.monotonic()
            driver.close_window()
            driver.save()
            results["cleanup"] = "native window, CLI and owned process tree closed"
            results["close_seconds"] = time.monotonic() - cleanup

        if args.check_eof_and_rebind:
            return

        def reopen():
            with child(command, app, env, stage / "native-reopen.log") as process:
                again = Native(process, port, stage, "native-reopen")
                again.press("试听 WAV")
                assert re.search(r"0 / 4 秒", again.wait_text("已暂停"))
                again.close_window()
                again.save()

        case(results["cases"], "native-window-exit-and-reopen", reopen)


def verify_vue(args, server, results, start):
    stage = args.out_dir
    from playwright.sync_api import sync_playwright
    with sync_playwright() as playwright:
        channel = os.environ.get("PLAN090_CHROME_CHANNEL")
        with playwright.chromium.launch(channel=channel) as browser:
            results["browser"] = browser.version
            with browser.new_context(viewport={"width": 420, "height": 560}) as context:
                page = context.new_page()
                page.set_default_timeout(2500)
                url = f"http://127.0.0.1:{server.server_port}/"
                page.goto(url, wait_until="commit", timeout=3000)
                driver = Browser(page, stage)
                driver.wait_text("未选择媒体", timeout=3)
                results["startup_seconds"] = time.monotonic() - start
                if args.check_eof_and_rebind:
                    try:
                        verify_eof_and_rebind(driver, results["cases"])
                    finally:
                        page.close()
                    return
                driver.screenshot("empty-light")
                playback(driver, server, results["cases"])
                driver.press("切换主题")
                page.wait_for_function("document.documentElement.classList.contains('dark')", timeout=1500)
                driver.screenshot("empty-dark")

                def reopen():
                    page.close()
                    with browser.new_context(viewport={"width": 420, "height": 560}) as fresh:
                        new_page = fresh.new_page()
                        new_page.goto(url, wait_until="commit", timeout=3000)
                        new_driver = Browser(new_page, stage)
                        new_driver.wait_text("未选择媒体")
                        new_driver.press("试听 WAV")
                        new_page.wait_for_function(
                            'document.querySelector("video").duration === 4', timeout=2000)

                case(results["cases"], "vue-page-exit-and-reopen", reopen)


def verify(args):
    start = time.monotonic()
    stage = args.out_dir
    manifest_file = stage / "prepared.json"
    assert manifest_file.is_file(), "run --prepare to build the fixtures"
    manifest = json.loads(manifest_file.read_text(encoding="utf-8"))
    assert manifest["backend"] == args.backend, "prepare for the selected backend"
    assert manifest["source"] == workspace_inputs(), "prepare after the source changed"
    assert manifest["tools"] == {"auto": sha(args.auto_bin), "ui_tool": sha(args.ui_tool_bin)}, "prepare for current tools"
    assert manifest["materialized"] == {name: sha(stage / name) for name in manifest["source"]}
    assert manifest["fixtures"] == {name: sha(stage / "media" / name) for name in MEDIA_FILES}
    app = stage / "examples/media-preview"
    assert manifest["vue_assets"] == directory_inputs(stage / VUE_ASSETS), "prepare the current Vue site"
    results = {"plan": "090", "revision": 3, "backend": args.backend, "platform": os.name,
               "inputs": manifest, "cases": [], "result": "fail"}
    try:
        site = stage / VUE_ASSETS if args.backend == "vue" else stage / "media"
        with fixture_server(stage / "media", manifest["media_port"], site) as server:
            if args.backend == "native":
                verify_native(args, app, server, results, start)
            else:
                verify_vue(args, server, results, start)
        elapsed = time.monotonic() - start
        if elapsed > 10:
            raise RuntimeError(f"verification wrapper exceeded 10 seconds ({elapsed:.3f}s)")
        results["result"] = "pass"
    finally:
        results["seconds"] = time.monotonic() - start
        name = "result.json"
        if args.expect_unavailable:
            name = "unavailable-result.json"
        elif args.check_eof_and_rebind:
            name = "eof-and-rebind-result.json"
        (stage / name).write_text(json.dumps(results, ensure_ascii=False, indent=2),
                                           encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auto-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--ui-tool-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--out-dir", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--backend", required=True, choices=("native", "vue"))
    parser.add_argument("--prepare", action="store_true")
    variant = parser.add_mutually_exclusive_group()
    variant.add_argument("--expect-unavailable", action="store_true")
    variant.add_argument("--check-eof-and-rebind", action="store_true")
    parser.add_argument("--ffmpeg", type=Path)
    args = parser.parse_args()
    if args.expect_unavailable and (args.backend != "native" or args.prepare):
        parser.error("--expect-unavailable is a Windows native verification run")
    if args.check_eof_and_rebind and args.prepare:
        parser.error("--check-eof-and-rebind consumes prepared materials")
    if args.backend == "native" and os.name != "nt":
        parser.error("native verification in PLAN-090 r3 requires Windows")
    (prepare if args.prepare else verify)(args)


if __name__ == "__main__":
    main()
