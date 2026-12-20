"""Open index.html over file:// and verify offline playback, navigation and controls."""
from argparse import ArgumentParser
import json
from pathlib import Path
import re
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent


def test_gallery(page, name, screens):
    issues = []
    page.on("pageerror", lambda ex: issues.append(str(ex)))
    page.on("requestfailed", lambda req: issues.append(req.url))
    page.set_default_timeout(6000)
    page.goto((ROOT / "index.html").as_uri() + "?set=" + name)
    page.locator("#app").wait_for(state="visible")
    groups = page.locator("#groups button").all_text_contents()
    assert groups == ["百工", "乡亲", "风物", "手札"]
    assert page.locator("#topics button").count() == 8
    frame = page.locator("#scrub")
    page.wait_for_function("document.querySelector('#scrub').value!=='0'")
    page.click("#play")
    assert page.locator("#play").get_attribute("aria-pressed") == "false"
    page.click("#next")
    at = int(frame.input_value())
    page.keyboard.press("ArrowRight")
    assert int(frame.input_value()) == (at + 1) % 11
    page.keyboard.press("ArrowLeft")
    assert int(frame.input_value()) == at
    page.select_option("#speed", "4")
    page.wait_for_function("(n)=>Number(document.querySelector('#scrub').value)!==n", arg=at)
    page.click("#play")

    def ready():
        page.wait_for_function("""[...document.querySelectorAll('figure:not([hidden]) img')]
            .every(img=>img.complete && img.naturalWidth===1280 && img.naturalHeight===720)""")
        assert page.evaluate("document.documentElement.scrollWidth<=window.innerWidth")

    def photo(key):
        if screens:
            ready()
            page.screenshot(path=ROOT / name / ("gallery_" + key + ".png"), full_page=True)

    ready()
    photo("pair")
    page.click("#zoom")
    page.wait_for_selector("#viewer.close")
    photo("zoom")
    for part, visible in [("new", ["b"]), ("base", ["a"]), ("both", ["a", "b"])]:
        page.click(f'[data-mode="{part}"]')
        ready()
        assert page.locator("figure:visible").evaluate_all("figs=>figs.map(el=>el.id)") == visible
    page.click("#zoom")
    page.emulate_media(reduced_motion="reduce")
    visited = []
    for label, count in zip(groups, [8, 3, 4, 4]):
        page.click(f'#groups [data-id="{label}"]')
        assert page.locator("#topics button").count() == count
        for button in page.locator("#topics button").all():
            button.click()
            key = button.get_attribute("data-id")
            visited.append(key)
            ready()
            assert page.locator("h1").inner_text() in button.inner_text()
            paired = label == "百工"
            assert page.locator("figure:visible").count() == 1 + int(paired)
            if label == "风物":
                assert not page.locator(".controls").is_visible()
            else:
                assert frame.input_value() == "0"
                page.click("#prev")
                ready()
                assert frame.input_value() == frame.get_attribute("max")
                page.click("#next")
                assert frame.input_value() == "0"
            if key in {"journal", "fisherman_yu", "tide_shore"}:
                photo(key)
    assert len(visited) == len(set(visited)) == 19
    page.set_viewport_size({"width": 390, "height": 844})
    page.click('#groups [data-id="百工"]')
    page.click('#topics [data-id="cook"]')
    ready()
    page.click("#next")
    ready()
    photo("mobile")
    assert not issues, issues[:6]
    print("PASS offline viewer", name, len(visited), "chapters")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("name", nargs="?", default="installed")
    parser.add_argument("--screens", action="store_true")
    args = parser.parse_args()
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", args.name):
        parser.error("expected a plain capture set name")
    manifest = (ROOT / args.name / "manifest.js").read_text(encoding="utf-8")
    data = json.loads(manifest.removeprefix("window.REEL=").removesuffix(";"))
    for chapter in data["chapters"]:
        for file in chapter["frames"] + chapter["improved"]:
            assert (ROOT / args.name / file).stat().st_size > 50000, file
    with sync_playwright() as driver:
        browser = driver.chromium.launch(headless=True)
        try:
            test_gallery(browser.new_page(viewport={"width": 1440, "height": 900},
                                          reduced_motion="no-preference"), args.name, args.screens)
        finally:
            browser.close()
