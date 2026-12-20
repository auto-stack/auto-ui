"""Optional HTML smoke test and PNG previews using locally installed Chrome."""
from playwright.sync_api import sync_playwright
from face_v155 import ROOT as a


def preview(pw):
    browser=pw.chromium.launch(channel='chrome',headless=True,timeout=15000,args=['--disable-gpu','--disable-background-networking'])
    page=browser.new_page(viewport={'width':1432,'height':1050})
    errors=[]
    page.on('pageerror',lambda err:errors.append(str(err)))
    page.goto((a/'index.html').as_uri(), timeout=10000)
    print('page',page.title(),errors,flush=True)
    page.set_default_timeout(5500)
    def snap(tag,loc='#triptych'):
        page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
        assert page.locator('#triptych img').count()==3
        page.locator(loc).screenshot(path=a/(tag+'.png'))
    for k in ('f1','m1'):
        page.click('[data-k='+k+']')
        for tab,name,view,zoom in [
            ('ref','front','front','full'),('ref','angle','match','full'),
            ('ref','left','left','full'),('ref','right','right','full'),
            ('basis','basis','front','full'),('basis','shell','angle35','full'),
            ('transfer','transfer','match','full'),('bare','bare','front','full'),
            ('bare','lids','front','eye'),('bare','blink','blink','eye'),
            ('same','matched','match','full'),('fiber','fiber','front','hair'),
            ('eyes','eyes','front','eye'),('motion','jitter','side','ear')]:
            page.click('[data-tab='+tab+']')
            page.select_option('#view',view)
            page.select_option('#zoom',zoom)
            snap(k+'-'+name)
        page.click('[data-tab=ref]')
        page.select_option('#zoom','full')
        page.select_option('#view','front')
        page.wait_for_function('[...document.images].every(i=>i.naturalWidth>0)')
        page.screenshot(path=a/(k+'-overview.png'),full_page=True)
    print('screens',errors,flush=True)
    for width in (350,780,950,1432):
        page.set_viewport_size({'width':width,'height':992})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
        if width==350:page.screenshot(path=a/'mobile.png')
    for link in page.locator('a').evaluate_all('nodes=>nodes.map(n=>n.getAttribute("href"))'):
        assert (a/link).exists(),link
    assert not errors
    browser.close()

if __name__ == '__main__':
    with sync_playwright() as pw:
        preview(pw)
