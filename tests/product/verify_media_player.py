#!/usr/bin/env python3
"""Exercise the official media-preview consumer through native MCP or Chrome.

Prepare the relocated app, synthetic media, and Vue dependencies before running
the verification command. The run consumes those materials with ordinary controls.
"""
import argparse
import contextlib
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

from verify_file_dialog import Session, free_port, owned_tree, processes, sha, windows_for

REPO = Path(__file__).resolve().parents[2]
APP_SOURCE = REPO / "examples/media-preview"
PACKAGE_SOURCE = REPO / "packages/media-player"
MEDIA_FILES = ("audio.wav", "video.webm", "broken.webm")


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
    if args.backend == "vue":
        env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
        pnpm = shutil.which("pnpm")
        if not pnpm:
            raise RuntimeError("vue_preparation: pnpm is required")
        with (stage / "prepare-vue.log").open("wb") as log:
            subprocess.run([str(args.auto_bin), "gen", "-p"], cwd=app, env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
            subprocess.run([pnpm, "install"], cwd=app / "gen/front/vue", env=env,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
    manifest = {
        "backend": args.backend, "media_port": media_port, "source": inputs,
        "materialized": {name: sha(stage / name) for name in inputs},
        "tools": {"auto": sha(args.auto_bin), "ui_tool": sha(args.ui_tool_bin)},
        "fixtures": {name: sha(media / name) for name in MEDIA_FILES},
    }
    (stage / "prepared.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")


class FixtureFiles(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        name = self.path.removeprefix("/")
        if name not in MEDIA_FILES:
            self.send_error(404)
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
        if byte_range:
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(data)}")
        self.end_headers()
        self.wfile.write(data[start:end + 1])


@contextlib.contextmanager
def fixture_server(media, port):
    with http.server.ThreadingHTTPServer(("127.0.0.1", port), FixtureFiles) as server:
        server.media = media
        worker = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05},
                                  daemon=True)
        worker.start()
        try:
            yield
        finally:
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


class Native(Session):
    def __init__(self, process, port, out, index):
        self.process, self.port, self.out, self.index = process, port, out, index
        self.trace = []
        self.wait_text("未选择媒体", timeout=8)
        self.owned = set(owned_tree(process.pid))
        self.windows = windows_for(self.owned)
        assert len(self.windows) == 1, self.windows

    def wait_text(self, label, timeout=3):
        return self.wait(lambda tree: f'"{label}"' in tree, timeout=timeout)

    def wait_time(self, lower, upper, timeout=3):
        def within(tree):
            match = re.search(r'"(\d+(?:\.\d+)?) / \d+(?:\.\d+)? 秒"', tree)
            return match is not None and lower <= float(match[1]) <= upper
        return self.wait(within, timeout=timeout)

    def fill_seek(self, value):
        match = re.search(r'input #((?:vnode|aura)_\d+) \{[^}]*placeholder: "定位秒数"', self.snapshot())
        assert match, "seeking input is absent"
        self.call("autoui_type", element_id=match[1], text=str(value))

    def close_window(self):
        self.owned |= set(owned_tree(self.process.pid))
        window = self.windows[0]["handle"]
        if os.name == "nt":
            import ctypes
            assert ctypes.windll.user32.PostMessageW(window, 0x10, 0, 0)
        else:
            subprocess.run(["wmctrl", "-i", "-c", window], check=True, timeout=2)
        assert self.process.wait(timeout=5) == 0
        assert not self.owned.intersection(processes())
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            listener.bind(("127.0.0.1", self.port))


class Browser:
    def __init__(self, page):
        self.page = page

    def press(self, label):
        self.page.get_by_role("button", name=label, exact=True).click(timeout=2000)

    def wait_text(self, label, timeout=3):
        self.page.get_by_text(label, exact=True).wait_for(timeout=timeout * 1000)
        return self.page.locator("body").inner_text()

    def wait_time(self, lower, upper, timeout=3):
        self.page.wait_for_function("""([lower, upper]) => {
            const time = document.querySelector("video").currentTime
            return lower <= time && time <= upper
        }""", arg=[lower, upper], timeout=timeout * 1000)

    def fill_seek(self, value):
        self.page.get_by_placeholder("定位秒数").fill(str(value))


def playback(driver, report):
    def case(name, behavior):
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

    def audio():
        driver.press("试听 WAV")
        driver.wait_text("已暂停")
        assert re.search(r"0 / 4 秒", driver.wait_text("已暂停"))
        driver.press("播放")
        driver.wait_text("正在播放")
        driver.wait_time(0.3, 3.9)
        driver.press("暂停")
        driver.wait_text("已暂停")

    def repeat_seek():
        driver.press("预览 WebM")
        driver.wait_text("已暂停")
        for requested in (20, 10):
            driver.fill_seek(requested)
            driver.press("定位")
            driver.wait_time(requested - 0.1, requested + 0.1)
        driver.press("播放")
        driver.wait_text("正在播放")
        driver.wait_time(10.3, 14)
        driver.press("暂停")
        driver.wait_text("已暂停")
        driver.fill_seek(10)
        driver.press("定位")
        driver.wait_time(9.9, 10.1)

    def bad_source():
        driver.press("损坏文件")
        driver.wait_text("播放失败")
        driver.press("清除媒体")
        driver.wait_text("未选择媒体")

    case("pcm-wav-play-pause", audio)
    case("vp8-webm-seek-replay", repeat_seek)
    case("invalid-source-and-clear", bad_source)


def verify(args):
    stage = args.out_dir
    manifest = json.loads((stage / "prepared.json").read_text(encoding="utf-8"))
    assert manifest["backend"] == args.backend, "prepare for the selected backend"
    assert manifest["source"] == workspace_inputs(), "prepare after the source changed"
    assert manifest["tools"] == {"auto": sha(args.auto_bin), "ui_tool": sha(args.ui_tool_bin)}
    assert manifest["materialized"] == {name: sha(stage / name) for name in manifest["source"]}
    assert manifest["fixtures"] == {name: sha(stage / "media" / name) for name in MEDIA_FILES}
    app = stage / "examples/media-preview"
    results = {"plan": "090", "revision": 2, "backend": args.backend, "platform": os.name,
               "inputs": manifest, "cases": [], "result": "fail"}
    start = time.monotonic()
    try:
        with fixture_server(stage / "media", manifest["media_port"]):
            env = dict(os.environ, AUTO_UI_TOOL_BIN=str(args.ui_tool_bin))
            if args.backend == "native":
                lib = os.environ.get("AUTO_MPV_LIB")
                if not lib or not Path(lib).is_file():
                    raise RuntimeError("native_preparation: set AUTO_MPV_LIB to the prepared library")
                results["libmpv"] = {"path": lib, "sha256": sha(lib)}
                env.pop("WAYLAND_DISPLAY", None)
                port = free_port()
                env["AUTOUI_MCP_PORT"] = str(port)
                command = [str(args.auto_bin), "run", "-r", "vm", "-B", str(free_port())]
                with child(command, app, env, stage / "native.log") as process:
                    driver = Native(process, port, stage, "native")
                    results["windows"] = driver.windows
                    results["startup_seconds"] = time.monotonic() - start
                    playback(driver, results["cases"])
                    cleanup = time.monotonic()
                    driver.close_window()
                    driver.save()
                    results["cleanup"] = "native window, CLI and owned process tree closed"
                    results["close_seconds"] = time.monotonic() - cleanup
            else:
                from playwright.sync_api import sync_playwright
                port = free_port()
                command = [shutil.which("pnpm"), "exec", "vite", "--host", "127.0.0.1",
                           "--port", str(port), "--strictPort"]
                with child(command, app / "gen/front/vue", env, stage / "vue.log"):
                    with sync_playwright() as playwright:
                        channel = os.environ.get("PLAN090_CHROME_CHANNEL")
                        browser = playwright.chromium.launch(channel=channel)
                        page = browser.new_page(viewport={"width": 420, "height": 560})
                        try:
                            deadline = time.monotonic() + 5
                            while True:
                                try:
                                    page.goto(f"http://127.0.0.1:{port}/", wait_until="domcontentloaded",
                                              timeout=3000)
                                    break
                                except Exception:
                                    if time.monotonic() >= deadline:
                                        raise
                                    time.sleep(.1)
                            driver = Browser(page)
                            driver.wait_text("未选择媒体", timeout=5)
                            results["startup_seconds"] = time.monotonic() - start
                            playback(driver, results["cases"])
                            screenshot = time.monotonic()
                            page.screenshot(path=stage / "vue-narrow.png", timeout=3000)
                            results["screenshot_seconds"] = time.monotonic() - screenshot
                        finally:
                            browser.close()
        elapsed = time.monotonic() - start
        if elapsed > 10:
            raise RuntimeError(f"verification wrapper exceeded 10 seconds ({elapsed:.3f}s)")
        results["result"] = "pass"
    finally:
        results["seconds"] = time.monotonic() - start
        (stage / "result.json").write_text(json.dumps(results, ensure_ascii=False, indent=2),
                                           encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--auto-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--ui-tool-bin", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--out-dir", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--backend", required=True, choices=("native", "vue"))
    parser.add_argument("--prepare", action="store_true")
    parser.add_argument("--ffmpeg", type=Path)
    args = parser.parse_args()
    (prepare if args.prepare else verify)(args)


if __name__ == "__main__":
    main()
