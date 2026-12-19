"""Exercise a prepared PLAN-216 routed Web fixture, including process cleanup."""

import argparse
from contextlib import contextmanager
from pathlib import Path
import socket
import subprocess
import sys
import time
from urllib.request import urlopen

from playwright.sync_api import sync_playwright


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

    def wait_value(value):
        page.wait_for_function(
            "v => document.querySelector('#app').innerText.split(/\\s+/).join(' ').includes(v)",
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

    page.goto(url, wait_until="domcontentloaded")
    wait_value("start")
    click("Change", "web start")
    click("Stamp", f"{prefix} 1")
    click("Mark", f"{prefix} {prefix} 1")
    registered = bindings()
    assert len(registered[0]) == 2 and registered[0] == registered[1], registered
    page.goto(url + "#/other", wait_until="commit")
    wait_value("other")
    assert bindings() == [[], []]
    page.goto(url, wait_until="domcontentloaded")
    wait_value("start")
    assert bindings() == registered
    click("Stamp", prefix)
    assert not errors, errors
    print("passed local, async, sync, release and rebind")


def run(directory, prefix):
    assert (directory / "index.html").is_file(), "prepare the fixture first"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    url = f"http://127.0.0.1:{port}/"
    server = subprocess.Popen(
        [sys.executable, "-B", "-m", "http.server", str(port), "--bind", "127.0.0.1"],
        cwd=directory, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        with phase("playwright_start"):
            pw = sync_playwright().start()
        try:
            with phase("browser_start"):
                browser = pw.chromium.launch(args=[
                    "--disable-gpu", "--no-proxy-server", "--disable-background-networking",
                    "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"])
            try:
                ctx = browser.new_context()
                try:
                    with phase("assertions"):
                        deadline = time.perf_counter() + 2
                        while True:
                            try:
                                with urlopen(url, timeout=.3) as response:
                                    assert response.status == 200
                                break
                            except OSError:
                                if server.poll() is not None or time.perf_counter() > deadline:
                                    raise
                                time.sleep(.05)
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
    finally:
        with phase("server_exit"):
            server.terminate()
            server.wait(timeout=2)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("static", type=Path)
    cli.add_argument("--prefix", default="ts")
    args = cli.parse_args()
    start = time.perf_counter()
    try:
        run(args.static, args.prefix)
    finally:
        elapsed = time.perf_counter() - start
        print(f"total={elapsed:.6f}s")
    if elapsed > 10:
        raise SystemExit("deadline exceeded")
