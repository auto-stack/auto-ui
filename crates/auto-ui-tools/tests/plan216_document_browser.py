"""Probe a prebuilt plan216-document or plan216-book with Playwright Chromium.

Prepare with AUTO_UI_ACE_VUE=1 auto-ui-tool gen-vue <copy>, then run vite build
in its gen/front/vue. Pass the static directory, then --book for the second
fixture, which requires the PLAN-087 package of @autodown/engine.
"""

import json
import sys
from pathlib import Path
from time import monotonic

from playwright.sync_api import sync_playwright
from plan216_web_port_browser import (
    available_memory, full_chromium, host_cpu, phase, require_capacity, static_server,
)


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


def verify_book(page, url):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(2000)
    page.goto(url, wait_until="domcontentloaded")
    book = page.locator(".autodown-book")
    full = book.inner_text()
    assert full.split() == "Start middle end. Second paragraph.".split(), full
    page.get_by_role("button", name="Card").click()
    assert book.locator(".autodown-book-title").inner_text() == "Inside"
    assert book.inner_text().split() == ["Inside", "middle"]
    book.locator("p").dblclick(position={"x": 8, "y": 8})
    page.wait_for_function("document.querySelector('#selection').textContent !== ''")
    selection = json.loads(page.locator("#selection").inner_text())
    assert selection == {
        "chapterId": "chapter", "cardId": "one", "paragraphId": "p1",
        "targetId": "phrase", "text": "middle", "before": "Start ", "after": " end.",
    }, selection
    page.get_by_role("button", name="Full").click()
    assert book.inner_text() == full
    assert not errors, errors


def run(directory, check):
    assert (directory / "index.html").is_file(), "prepare the checked fixture first"
    with static_server(directory) as url:
        initial_cpu = host_cpu()
        with sync_playwright() as pw:
            require_capacity(initial_cpu, host_cpu(), available_memory())
            with phase("browser_start"):
                browser = pw.chromium.launch(
                    executable_path=full_chromium(pw, None), headless=True,
                    args=["--disable-gpu", "--disable-gpu-shader-disk-cache",
                          "--no-proxy-server", "--disable-background-networking",
                          "--disable-component-update", "--disable-updater-scheduler",
                          "--disable-sync", "--no-first-run",
                          "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"])
            try:
                if browser.version != "156.0.8078.4":
                    raise RuntimeError(f"unexpected Chromium runtime version {browser.version}")
                context = browser.new_context()
                try:
                    with phase("assertions"):
                        check(context.new_page(), url)
                finally:
                    with phase("context_close"):
                        context.close()
            finally:
                with phase("browser_close"):
                    browser.close()


if __name__ == "__main__":
    start = monotonic()
    try:
        run(Path(sys.argv[1]), verify_book if "--book" in sys.argv else verify)
    finally:
        elapsed = monotonic() - start
        print(f"plan216_document_browser elapsed={elapsed:.6f}s")
    if elapsed > 10:
        raise SystemExit("deadline exceeded")
