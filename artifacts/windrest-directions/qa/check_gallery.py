"""Check the offline player, image loading and keyboard support with Chromium."""
import argparse
import json
import re
from pathlib import Path
from tempfile import TemporaryDirectory

from playwright.sync_api import sync_playwright
from capture import ROOT, REPO, GAME, STAGES, DIRECTIONS, TIMES, metadata


def inside_browser(page,name,screens):
    errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.on("requestfailed",lambda r:errors.append(r.url))
    page.set_default_timeout(20000)
    page.goto((ROOT/"index.html").as_uri()+"?set="+name)
    page.locator("main").wait_for(state="visible")
    assert page.locator("#jobs button").count()==8
    assert page.locator("figure").count()==4
    frame=page.locator("#frame")
    def wait():
        page.wait_for_function("""ready && [...document.querySelectorAll('figure img')].every(img=>img.complete&&img.naturalWidth>0)""")
        assert page.evaluate("document.documentElement.scrollWidth<=window.innerWidth")
        assert page.evaluate("""[...document.querySelectorAll('.frame img')].every(img=>{
          let r=img.getBoundingClientRect(), f=img.parentElement.getBoundingClientRect()
          return img.naturalWidth===1280 && img.naturalHeight===720 &&
                 r.left<=f.left+1 && r.top<=f.top+1 && r.bottom>=f.bottom-1 && r.right>=f.right-1
        })""")
        assert page.evaluate("[...document.querySelectorAll('.top,.bottom')].every(el=>el.scrollWidth<=el.clientWidth+1)")
        assert not errors,errors
    def photo(title):
        wait()
        if screens:
            page.screenshot(path=ROOT/name/("viewer_"+title+".png"),full_page=True,
                            animations="disabled")
    def go(n):
        frame.evaluate("(e,n)=>{e.value=n;e.dispatchEvent(new Event('input'))}",n)
    def click(parent,value):
        page.locator(f'#{parent} button[data-value="{value}"]').click()
        wait()
    wait()
    start=frame.input_value()
    page.wait_for_function("v=>document.querySelector('#frame').value!==v",arg=start)
    page.click("#play")
    go(5)
    photo("ranks")
    page.keyboard.press("ArrowLeft")
    assert frame.input_value()=="4"
    page.click("#next")
    assert frame.input_value()=="5"
    page.keyboard.press("s")
    click("modes","dir")
    click("tiers","4")
    photo("directions")
    page.locator(".frame").first.click()
    wait()
    assert page.locator("figure").count()==1
    click("filters","west")
    click("tiers","3")
    page.click("#zoom")
    photo("full")
    assert page.locator(".frame img").get_attribute("src").endswith("combat_west_3_5.png")
    page.click("#zoom")
    page.keyboard.press("Escape")
    wait()
    assert page.locator("figure").count()==4
    page.select_option("#fps","3")
    page.wait_for_function("document.querySelector('#frame').value!=='5'")
    page.keyboard.press("Space")
    page.locator("#play").focus()
    page.keyboard.press("Space")
    if page.locator("#play").get_attribute("aria-pressed")=="true":
        page.click("#play")
    go(5)
    for idx,key in enumerate(STAGES):
        page.keyboard.press(str(idx+1))
        wait()
        assert page.locator("h1").text_content()==STAGES[key][0]
        if key=="lumber":
            photo("forest")
        if key=="fishing":
            photo("pier")
        if key=="cook":
            photo("kitchen")
    page.set_viewport_size(dict(width=1080,height=740))
    click("modes","rank")
    click("filters","north")
    wait()
    page.set_viewport_size(dict(width=390,height=850))
    click("jobs","lumber")
    click("modes","dir")
    click("tiers","3")
    photo("mobile")
    page.set_viewport_size(dict(width=360,height=740))
    click("jobs","fruit")
    click("modes","one")
    wait()
    print(f"PASS {name} · 8 trades, 3 modes, zoom, keyboard, desktop and mobile.",flush=True)


def fixture(path):
    # Browser tests can run before a new build exists. Reuse prior unmodified
    # screen captures for UI checks only. No game assertions use these copies.
    base=REPO/"artifacts/windrest-trades/qa/installed"
    p=json.loads((GAME/"project.json").read_bytes())
    for key in STAGES:
        job=p["trades"]["jobs"][key]
        for field in ("tools","icons"):
            job[field]=(job[field][:2]*2)
        for direction in DIRECTIONS:
            for rank in range(1,5):
                for i in range(len(TIMES)):
                    (path/f"{key}_{direction}_{rank}_{i}.png").hardlink_to(
                        base/f"{key}_t{1+(rank-1)%2}_{i:02}.png")
    metadata(path, STAGES, p)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("name",nargs="?",default="installed")
    p.add_argument("--screens",action="store_true")
    p.add_argument("--fixture",action="store_true")
    args=p.parse_args()
    assert re.fullmatch("[a-zA-Z0-9_-]+",args.name)
    with TemporaryDirectory(prefix="_ui_",dir=ROOT) as tmp, sync_playwright() as runner:
        if args.fixture:
            fixture(Path(tmp))
            args.name=Path(tmp).name
        browser=runner.chromium.launch(headless=True)
        try:
            page=browser.new_page(viewport={"width":1440,"height":900},reduced_motion="no-preference")
            inside_browser(page,args.name,args.screens)
        finally:
            browser.close()


if __name__=="__main__":
    main()
