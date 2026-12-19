"""Reader V3 desktop. Prepare once in a fresh directory, then verify one launch.

An explicit prepare command imports a real EPUB, checks the default PDF gate
and compiles concrete routes. Each verify uses a new UI process, browser profile
and loopback service. The isolated library persists across launches.
"""

import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from playwright.sync_api import sync_playwright


def verify(args, base, book, call, env, start):
    out = args.out
    out.mkdir(parents=True, exist_ok=False)
    evidence = out / "evidence.json"
    route = "/book/" + book["book_id"]
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    endpoint = f"http://127.0.0.1:{port}"
    env.update(AUTO_HTTP_BASE=base, AUTO_HTTP_PORT=str(urlsplit(base).port),
               AUTO_UI_AV_ROUTES_SHA256=args.routes_sha, AUTO_UI_AV_PREFETCH=route + "/chapter/1",
               AUTO_UI_EVIDENCE_PATH=str(evidence), AUTO_UI_MIN_FRAMES="8",
               AUTO_UI_TICK_INTERVAL_MS="20", AUTO_UI_HOLD_MS="8500", AUTO_UI_INSTANCES="1",
               AUTO_UI_SCRIPT="5:clickpagemsg:0:CardClick,6:await-page:0:Back",
               WEBVIEW2_USER_DATA_FOLDER=str(out / "webview"),
               WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=(
                   f"--remote-debugging-port={port} --remote-debugging-address=127.0.0.1"))
    with sync_playwright() as pw, (out / "native.log").open("wb") as log:
        launched = time.perf_counter()
        proc = subprocess.Popen([args.tool, "--internal-vm-exec-ace", "src/front/app.at"],
                                cwd=args.reader, env=env, stdin=subprocess.PIPE,
                                stdout=log, stderr=log, creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            while proc.poll() is None and time.perf_counter() - start < 8:
                try:
                    with urlopen(endpoint + "/json/list", timeout=.3) as response:
                        targets = json.load(response)
                except OSError:
                    time.sleep(.05)
                    continue
                urls = [t["url"] for t in targets if t.get("url", "").startswith(
                    base + "/api/reader/asset/native-host.html?")]
                if urls:
                    break
                time.sleep(.05)
            else:
                raise AssertionError("No EPUB surface in the launched WebView2")
            print("WebView2 target", time.perf_counter() - launched)
            browser = pw.chromium.connect_over_cdp(endpoint, timeout=1800)
            deadline = time.perf_counter() + 1
            while time.perf_counter() < deadline:
                pages = [p for ctx in browser.contexts for p in ctx.pages]
                matches = [p for p in pages if p.url in urls]
                if matches:
                    break
                if pages:
                    pages[0].wait_for_timeout(40)
                else:
                    time.sleep(.05)
            page, = matches
            query = parse_qs(urlsplit(page.url).query)
            sid, = query["session"]
            assert sid and query["doc"] == [book["book_id"]]
            page.set_default_timeout(2000)
            page.locator("#seam foliate-view").wait_for(state="attached")
            deadline = time.perf_counter() + 1.5
            while time.perf_counter() < deadline:
                if any(f is not page.main_frame and "这是变体书的第一章" in
                       f.locator("body").inner_text(timeout=350) for f in page.frames):
                    break
                page.wait_for_timeout(50)
            else:
                raise AssertionError("Missing original text")
            assert page.locator("foliate-view").count() == 1
            print("Original EPUB text", time.perf_counter() - launched, sid)
            page.screenshot(path=out / "epub.png")
            proc.stdin.write(b"Back\n")
            proc.stdin.close()
            assert proc.wait(timeout=max(.1, 9.6 - (time.perf_counter() - start))) == 0
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=2)
            proc.stdin.close()
    result = json.loads(evidence.read_bytes())
    transitions = result["routes"]["transitions"]
    assert not result["errors"] and not result["routes"]["page"]["errors"]
    assert [t["path"] for t in transitions] == ["/", route + "/chapter/1", route]
    assert not any(t["error"] for t in transitions)
    lines = (out / "native.log").read_text(encoding="utf8", errors="replace")
    assert "[ace-prepared]" in lines and lines.count("lazy_stubs=0") == 4
    assert "[ace-phase]" not in lines and "[ace-cache] MISS" not in lines
    print("EPUB service record after host release", sid,
          call("/api/reader/session?session_id=" + sid)["found"])


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("operation", choices=["prepare", "verify"])
    for option in ("reader", "tool", "binary", "fixture"):
        cli.add_argument("--" + option, type=lambda p: Path(p).resolve(), required=True)
    for option in ("tool-sha", "binary-sha"):
        cli.add_argument("--" + option, required=True)
    cli.add_argument("--routes-sha")
    cli.add_argument("--out", type=lambda p: Path(p).resolve())
    args = cli.parse_args()
    if args.operation == "verify" and not (args.routes_sha and args.out):
        cli.error("verification requires --routes-sha and a fresh --out")
    start = time.perf_counter()
    sys.path[:0] = [str(args.reader / "tests/product"),
                    str(args.reader / "tests/probe/pdf_authority")]
    from gen_product_corpus import build_beta, write_epub
    from service import ASSETS, TEXT, launch, sha

    if sha(args.tool) != args.tool_sha.lower() or sha(args.binary) != args.binary_sha.lower():
        raise SystemExit("PREP_STALE: tool or Reader binary")
    work = args.fixture / "private"
    cache = args.fixture / "cache"
    sample = work / "sample.epub"
    os.environ.pop("AUTO_READER_PDF_PROBE", None)
    env = dict(os.environ, AUTO_UI_ENGINE="ace", AUTO_AV_CACHE_DIAG="1", AUTO_AV_LAZY="0",
               AUTO_AV_CACHE_DIR=str(cache), AUTO_READER_DATA=str(work / "library"),
               AUTO_UI_BACK_TOPOLOGY="service")
    if args.operation == "prepare":
        args.fixture.mkdir(parents=True, exist_ok=False)
        work.mkdir()
        env.pop("AUTO_UI_AV_ROUTES_SHA256", None)
        write_epub(sample, build_beta(), [], "reader-216", "The tide", "Reader")
    elif sha(cache / "av-routes-v1.json") != args.routes_sha.lower():
        raise SystemExit("PREP_STALE: AV routes")
    with launch(args.binary, work, "/api/library/books", AUTO_READER_DATA=str(work / "library"),
                AUTO_READER_ENGINE_ASSETS=str(ASSETS)) as (base, call):
        if args.operation == "prepare":
            denied = call("/api/library/import", path=TEXT.as_posix(), author="", force=False)
            assert denied["code"] == "unsupported" and not call("/api/library/books")["books"]
            result = call("/api/library/import", path=sample.as_posix(), author="Reader", force=False)
            assert result["code"] == "ok", result
        book, = call("/api/library/books")["books"]
        assert book["format"] == "epub" and sha(Path(book["managed_path"])) == sha(sample)
        if args.operation == "verify":
            verify(args, base, book, call, env, start)
    if args.operation == "prepare":
        route = "/book/" + book["book_id"]
        subprocess.run([args.tool, "--prepare-av-routes", "src/front/app.at", "/",
                        route + "/chapter/1", route], cwd=args.reader, env=env, check=True)
    elapsed = time.perf_counter() - start
    print(args.operation, elapsed)
    if args.operation == "verify" and elapsed > 10:
        raise SystemExit("deadline exceeded")


if __name__ == "__main__":
    main()
