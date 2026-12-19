"""Exercise a prepared PLAN-216 routed Web fixture, including process cleanup."""

import argparse
import ctypes
from contextlib import contextmanager
from functools import partial
import hashlib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys
from threading import Thread
import time

from playwright.sync_api import sync_playwright


def host_cpu():
    if sys.platform == "win32":
        idle, kernel, user = (ctypes.c_ulonglong() for _ in range(3))
        if not ctypes.windll.kernel32.GetSystemTimes(
            ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user)
        ):
            raise ctypes.WinError()
        # Windows includes idle time in the kernel counter.
        return idle.value, kernel.value + user.value


def available_memory():
    if sys.platform == "win32":
        class MemoryStatus(ctypes.Structure):
            _fields_ = [("length", ctypes.c_uint32), ("load", ctypes.c_uint32),
                        ("total", ctypes.c_uint64), ("available", ctypes.c_uint64),
                        ("remaining_fields", ctypes.c_uint64 * 5)]

        status = MemoryStatus()
        status.length = ctypes.sizeof(status)
        if not ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
            raise ctypes.WinError()
        return status.available


def require_capacity(before, after, available):
    # Sample over driver startup, without waiting for a quieter interval.
    if before is None or after is None:
        return
    total = after[1] - before[1]
    busy = 100 * (1 - (after[0] - before[0]) / total) if total > 0 else 0
    print(f"host_cpu={busy:.1f}% available_bytes={available}", flush=True)
    # Local test admission only. Neither condition is a passing result.
    if busy >= 95 or available < 2 * 1024**3:
        print("BLOCKED: saturated Windows host, browser test not run", file=sys.stderr)
        raise SystemExit(75)


def full_chromium(pw, chrome):
    # Use the full browser bundled for this review, even when headless.
    # Let Playwright resolve its configured install root on each machine.
    exe = Path(chrome or pw.chromium.executable_path).resolve(strict=True)
    if "chromium-1248" not in exe.parts:
        raise RuntimeError(f"expected full Chromium revision 1248, got {exe}")
    with exe.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    print(f"chromium={exe} sha256={digest}", flush=True)
    if sys.platform == "win32" and digest != (
        "7f08161bbeb2853ffe1780a9ded4985087f52efb9725d7d8207aabdd42f7cfb9"
    ):
        raise RuntimeError("unexpected Windows Chromium 1248 executable")
    return exe


@contextmanager
def phase(label):
    started = time.perf_counter()
    try:
        yield
    finally:
        print(f"{label}={time.perf_counter() - started:.6f}s", flush=True)


def exercise(page, url, prefix):
    page.set_default_timeout(3000)
    errors = []
    page.on("pageerror", lambda error: errors.append(error.message))
    page.on("console", lambda msg: errors.append(msg.text) if msg.type == "error" else None)
    page.on("response", lambda res: errors.append(f"{res.status} {res.url}") if res.status >= 400 else None)

    def wait_value(value):
        page.wait_for_function(
            """v => (' ' + document.querySelector('#app').innerText.split(/\\s+/).join(' ') + ' ')
                .includes(' ' + v + ' ')""",
            arg=value)

    def click(label, value):
        page.get_by_role("button", name=label, exact=True).click()
        wait_value(value)
        print(label, page.locator("#app").inner_text().replace("\n", " | "))

    def bindings():
        return page.evaluate("""() => [
            Object.keys(globalThis.__a2xWebImports ?? {}).sort(),
            Object.keys(globalThis.__a2xWebImportRefs ?? {}).sort()
        ]""")

    with phase("first_navigation"):
        response = page.goto(url, wait_until="domcontentloaded")
    assert response is not None and response.status == 200, response
    wait_value("start")
    click("Change", "web start")
    click("Stamp", f"{prefix} 1")
    click("Mark", f"{prefix} {prefix} 1")
    registered = bindings()
    assert len(registered[0]) == 2 and registered[0] == registered[1], registered
    print("registered", registered)
    page.goto(url + "#/other", wait_until="commit")
    wait_value("other")
    released = bindings()
    assert released == [[], []], released
    print("released", released)
    page.goto(url, wait_until="domcontentloaded")
    wait_value("start")
    rebound = bindings()
    assert rebound == registered, rebound
    print("rebound", rebound)
    click("Stamp", f"{prefix} 1")
    print("errors", errors)
    assert not errors, errors
    print("passed local, async, sync, release and rebind")


class StaticFixture(SimpleHTTPRequestHandler):
    def do_GET(self):
        # The fixture has no site icon. Full Chromium still requests one.
        # Serve the original file if present and leave all other errors visible.
        if self.path == "/favicon.ico" and not (Path(self.directory) / "favicon.ico").exists():
            self.send_response(204)
            self.end_headers()
            return
        super().do_GET()


@contextmanager
def static_server(directory):
    handler = partial(StaticFixture, directory=directory)
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    server.daemon_threads = False
    worker = Thread(target=server.serve_forever, args=(0.05,))
    worker.start()
    try:
        yield f"http://127.0.0.1:{server.server_port}/"
    finally:
        with phase("server_exit"):
            server.shutdown()
            server.server_close()
            worker.join()


def run(directory, prefix, chrome):
    assert (directory / "index.html").is_file(), "prepare the fixture first"
    with static_server(directory) as url:
        initial_cpu = host_cpu()
        with phase("playwright_start"):
            pw = sync_playwright().start()
        try:
            require_capacity(initial_cpu, host_cpu(), available_memory())
            with phase("browser_start"):
                # Playwright creates a fresh local user-data-dir per launch
                # and removes it on browser.close(). Keep this fixture offline.
                browser = pw.chromium.launch(
                    executable_path=full_chromium(pw, chrome), headless=True,
                    args=["--disable-gpu", "--disable-gpu-shader-disk-cache",
                          "--no-proxy-server", "--disable-background-networking",
                          "--disable-component-update", "--disable-updater-scheduler",
                          "--disable-sync", "--no-first-run",
                          "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"])
            try:
                print(f"version={browser.version}", flush=True)
                if browser.version != "156.0.8078.4":
                    raise RuntimeError("unexpected Chromium runtime version")
                ctx = browser.new_context()
                try:
                    with phase("assertions"):
                        exercise(ctx.new_page(), url, prefix)
                finally:
                    with phase("context_close"):
                        ctx.close()
            finally:
                with phase("browser_close"):
                    browser.close()
        finally:
            with phase("playwright_stop"):
                pw.stop()


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("static", type=Path)
    cli.add_argument("--prefix", default="ts")
    cli.add_argument("--chrome", type=Path, help="full Playwright Chromium 1248 executable")
    args = cli.parse_args()
    start = time.perf_counter()
    try:
        run(args.static, args.prefix, args.chrome)
    finally:
        elapsed = time.perf_counter() - start
        print(f"total={elapsed:.6f}s")
    if elapsed > 10:
        raise SystemExit("deadline exceeded")
