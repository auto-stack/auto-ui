"""V3 Reader consumer checks with a prepared Vue site and matching Rust service.

The Reader checkout supplies its product harness, bundled document assets and
test data. Each invocation owns one temporary library, server and browser.
"""

import argparse
import json
import os
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import parse_qs, urljoin, urlsplit

from playwright.sync_api import sync_playwright
from plan216_web_port_browser import available_memory, full_chromium, host_cpu, require_capacity


def verify_pdf_reopen(args, work):
    from verify_pdf_product import product, frame_of
    from service import reader, TEXT, sha

    with reader(args.binary, work) as (base, call), sync_playwright() as pw, pw.chromium.launch(
            executable_path=args.chrome,
            args=["--disable-gpu", "--no-proxy-server", "--disable-background-networking",
                  "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"]) as browser:
        ctx = browser.new_context(viewport={"width": 1366, "height": 850})
        try:
            page = product(ctx, base, args)
            with page.expect_file_chooser() as chooser:
                page.get_by_text("导入书籍", exact=True).first.click()
            chooser.value.set_files(str(TEXT))
            page.get_by_text("详情", exact=True).wait_for()
            record, = call("/api/library/books")["books"]
            assert record["format"] == "pdf" and record["source_hash"] == "sha256:" + sha(TEXT)
            sessions = set()
            for visit in range(2):
                page.get_by_text("详情", exact=True).click()
                page.get_by_text("继续阅读", exact=True).click()
                frame = frame_of(page)
                sid, = parse_qs(urlsplit(frame.url).query)["session"]
                assert sid and sid not in sessions
                sessions.add(sid)
                assert call("/api/reader/pdf/surface?session_id=" + sid)["ok"]
                assert page.locator('iframe[title="PDF 阅读器"]').count() == 1
                canvas = frame.locator("article canvas").first
                canvas.wait_for(state="visible")
                assert canvas.bounding_box()["width"] > 100
                assert canvas.evaluate("c => c.width > 0 && c.height > 0")
                assert "AutoReader PDF page 1" in frame.locator("article .textLayer").first.inner_text()
                page.screenshot(path=args.out_dir / f"reopen-{visit}.png")
                page.get_by_text("← 书架", exact=True).click()
                page.get_by_text("详情", exact=True).wait_for()
                assert page.locator('iframe[title="PDF 阅读器"], [data-auto-doc-lifecycle]').count() == 0
                assert not call("/api/reader/pdf/surface?session_id=" + sid)["ok"]
            assert not args.errors, args.errors
            print("two PDF canvases, distinct sessions and two confirmed releases", sorted(sessions))
        finally:
            ctx.close()


def verify_reader(args, work):
    initial_cpu = host_cpu()
    sys.path.insert(0, str(args.reader / "tests/product"))
    from verify_pdf_product import product, routes
    from gen_product_corpus import build_beta, write_epub
    from service import ASSETS, TEXT, launch, sha

    manifest = args.ui.with_suffix(".json")
    if sha(args.binary) != args.sha256.lower() or sha(manifest) != args.manifest_sha256.lower():
        raise RuntimeError("PREP_STALE: service or Vue manifest")
    args.assets = json.loads(manifest.read_bytes())
    if not args.assets or any(sha(args.ui / k) != v for k, v in args.assets.items()):
        raise RuntimeError("PREP_STALE: Vue static site")
    # Keep Reader's product harness and its launch arguments. Resolve the
    # same pinned browser for every format before starting a service.
    if args.chrome is None:
        with sync_playwright() as pw:
            args.chrome = full_chromium(pw, None)
    else:
        args.chrome = full_chromium(None, args.chrome)
    require_capacity(initial_cpu, host_cpu(), available_memory())
    args.errors = []
    if args.case == "pdf-reopen":
        verify_pdf_reopen(args, work)
        return
    if args.case == "pdf":
        routes(args, work)
        assert not args.errors, args.errors
        return

    os.environ.pop("AUTO_READER_PDF_PROBE", None)
    with launch(args.binary, work, "/api/library/books", AUTO_READER_DATA=str(work / "library"),
                AUTO_READER_ENGINE_ASSETS=str(ASSETS)) as (base, call):
        denied = call("/api/library/import", path=TEXT.as_posix(), author="", force=False)
        assert denied["code"] == "unsupported" and not call("/api/library/books")["books"], denied
        path = work / ("target." + args.case)
        key = "First record for " + args.case + "."
        if args.case == "epub":
            write_epub(path, build_beta(), [], "reader-216", "The tide", "Reader")
        elif args.case == "txt":
            path.write_text(key + "\n" + "\n".join(f"Plain line {i}." for i in range(36)), encoding="utf8")
        else:
            path.write_text("# Heading\n\n" + key + "\n", encoding="utf8")

        with sync_playwright() as pw, pw.chromium.launch(
                executable_path=args.chrome,
                args=["--disable-gpu", "--no-proxy-server", "--disable-background-networking",
                      "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"]) as browser:
            ctx = browser.new_context(viewport={"width": 1366, "height": 850})
            try:
                page = product(ctx, base, args)
                page.on("console", lambda msg: args.errors.append(msg.text) if msg.type == "error" else None)
                page.get_by_text("开启你的书库").wait_for()
                with page.expect_file_chooser() as chooser:
                    page.get_by_text("导入书籍", exact=True).first.click()
                assert "." + args.case in chooser.value.element.get_attribute("accept")
                chooser.value.set_files(str(path))
                page.get_by_text("详情", exact=True).wait_for()
                record, = call("/api/library/books")["books"]
                assert record["format"] == args.case and sha(Path(record["managed_path"])) == sha(path)
                sessions = set()
                for visit in range(2):
                    page.get_by_text("详情", exact=True).click()
                    page.get_by_text("继续阅读", exact=True).wait_for()
                    assert page.url.endswith("/book/" + record["book_id"]), page.url
                    if args.case == "epub":
                        endpoint = urljoin(page.url, "/api/reader/epub/open")
                        with page.expect_response(endpoint) as opened:
                            page.get_by_text("继续阅读", exact=True).click()
                        session = opened.value.json()
                        if isinstance(session, str):
                            session = json.loads(session)
                        sid = session["session_id"]
                        assert sid and sid not in sessions
                        sessions.add(sid)
                        query = parse_qs(urlsplit(session["url"]).query)
                        assert query["doc"] == [record["book_id"]] and query["session"] == [sid]
                        page.locator("#epub-engine-host foliate-view").wait_for(state="attached")
                        deadline = time.monotonic() + 2
                        while time.monotonic() < deadline:
                            if any(f is not page.main_frame and "这是变体书的第一章" in
                                   f.locator("body").inner_text(timeout=400) for f in page.frames):
                                break
                            page.wait_for_timeout(45)
                        else:
                            raise AssertionError("No original text in the EPUB renderer")
                        assert page.locator("foliate-view").count() == 1
                    else:
                        page.get_by_text("继续阅读", exact=True).click()
                        page.get_by_text(key, exact=True).wait_for()
                        assert page.locator('[data-scroll-ctl="reading-pane"] [data-scroll-anchor]').count()
                    assert "/book/" + record["book_id"] + "/chapter/1" in page.url, page.url
                    page.screenshot(path=args.out_dir / f"{args.case}-{visit}.png")
                    page.get_by_text("我的书架", exact=True).first.click()
                    page.get_by_text("详情", exact=True).wait_for()
                    assert page.locator("foliate-view, [data-auto-doc-lifecycle]").count() == 0
                assert not args.errors, args.errors
                for sid in sorted(sessions):
                    state = call("/api/reader/session?session_id=" + sid)
                    print("EPUB service record after host release", sid, state["found"])
                print("upload, byte identity, two reads and two returns", args.case, sorted(sessions))
            finally:
                ctx.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["epub", "txt", "md", "pdf", "pdf-reopen"])
    for option in ("reader", "ui", "binary", "out-dir"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--manifest-sha256", required=True)
    parser.add_argument("--chrome", type=Path, help="full Playwright Chromium 1248 executable")
    cli = parser.parse_args()
    start = time.perf_counter()
    try:
        cli.out_dir.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cli.out_dir) as directory:
            verify_reader(cli, Path(directory))
    finally:
        elapsed = time.perf_counter() - start
        print(f"{cli.case} elapsed={elapsed:.6f}s")
    if elapsed > 10:
        raise SystemExit("deadline exceeded")
    print("PASS")
