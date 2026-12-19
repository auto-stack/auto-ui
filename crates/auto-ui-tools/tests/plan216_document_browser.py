"""Probe a prebuilt copy of fixtures/plan216-document with Playwright Chromium.

Prepare with AUTO_UI_ACE_VUE=1 auto-ui-tool gen-vue <copy>, then run vite build
in its gen/front/vue. Pass the resulting static directory as the only argument.
"""

import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from time import monotonic

from playwright.sync_api import sync_playwright


def verify(page, url):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("console", lambda msg: errors.append(msg.text)
            if "Extraneous non-props attributes" in msg.text else None)
    page.set_default_timeout(2000)
    # Observe the lifecycle on the document, without mounting content or
    # emitting any of the host events in the test.
    page.add_init_script("""
      window.lifecycle = []
      for (const kind of ['mounted', 'unmounted']) {
        document.addEventListener('auto-doc-surface-' + kind, event => {
          window.lifecycle.push([kind, event.detail.url, event.target.id,
            event.target.dataset.autoTag, event.target.isConnected])
        })
      }
    """)
    page.goto(url, wait_until="domcontentloaded")
    host = page.locator("#fixture-host")
    host.wait_for()
    assert host.get_attribute("data-auto-doc-lifecycle") == "1"
    pane = page.locator('[data-scroll-pane]').first
    target = page.get_by_text("Target", exact=True)

    def read_position():
        return pane.evaluate("""el => [el.scrollTop, el.querySelector('[data-scroll-pane]').scrollTop,
            window.scrollY, el.dataset.scrollCtl]""")

    def assert_visible():
        assert target.evaluate("""el => {
          const rect = el.getBoundingClientRect()
          const pane = el.closest('[data-scroll-pane]')
          const top = pane.getBoundingClientRect().top + pane.clientTop
          return rect.top >= top && rect.bottom <= top + pane.clientHeight
        }""")
        top, nested, body, _ = read_position()
        assert top > 0 and nested == 0 and body == 0, (top, nested, body)

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def event(kind, name):
        return [kind, "/document/" + name, "fixture-host", "doc-surface", True]

    # The identically named nested anchor cannot handle its parent's request.
    initial = read_position()
    assert initial == [0, 0, 0, "chapter:1"], initial
    assert page.evaluate("window.lifecycle") == [event("mounted", "one")]
    click("More")
    assert_visible()
    pane.evaluate("el => { el.scrollTop = 0 }")
    click("Replace")
    page.wait_for_function("window.lifecycle.length === 3")
    assert read_position() == initial
    click("Seek")
    assert_visible()
    page.goto(url + "#/other", wait_until="commit")
    page.get_by_text("Other route").wait_for()
    page.goto(url + "#/", wait_until="commit")
    host.wait_for()
    events = page.evaluate("window.lifecycle")
    assert events == [
        event("mounted", "one"), event("unmounted", "one"),
        event("mounted", "two"), event("unmounted", "two"),
        event("mounted", "one"),
    ], events
    assert read_position() == initial
    assert not errors, errors


def run(directory):
    assert (directory / "index.html").is_file(), "prepare the checked fixture first"
    handler = partial(SimpleHTTPRequestHandler, directory=directory)
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        worker = Thread(target=server.serve_forever, args=(0.05,))
        worker.start()
        try:
            with sync_playwright() as pw:
                browser = pw.chromium.launch(args=[
                    "--disable-gpu", "--no-proxy-server", "--disable-background-networking",
                    "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
                ])
                try:
                    context = browser.new_context()
                    try:
                        verify(context.new_page(), f"http://127.0.0.1:{server.server_port}/")
                    finally:
                        context.close()
                finally:
                    browser.close()
        finally:
            server.shutdown()
            worker.join()


if __name__ == "__main__":
    start = monotonic()
    try:
        run(Path(sys.argv[1]))
    finally:
        print(f"plan216_document_browser elapsed={monotonic() - start:.6f}s")
