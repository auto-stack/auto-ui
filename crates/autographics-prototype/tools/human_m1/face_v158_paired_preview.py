"""Exercise all camera choices on the local Multiface comparison."""
from playwright.sync_api import sync_playwright
from face_v158_paired import ROOT,CAMS,read_json


def run():
    errors=[]
    with sync_playwright() as pw:
        browser=pw.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
        page=browser.new_page(viewport={'width':1540,'height':960})
        page.set_default_timeout(6500)
        page.on('pageerror',lambda exc:errors.append(str(exc)))
        page.goto((ROOT/'index.html').as_uri())
        for tag in read_json(ROOT/'report.json')['cases']:
            page.click('[data-tag='+tag+']')
            for key in CAMS:
                page.click('[data-cam="'+key+'"]')
                page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
                assert page.locator('#film img').count()==4
                if key==CAMS[0]:
                    page.locator('#film').screenshot(path=ROOT/(tag+'.png'))
        for width in (350,780,950,1432):
            page.set_viewport_size({'width':width,'height':992})
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
        assert not errors
        browser.close()
        print('15 aligned rows verified')


if __name__=='__main__':
    run()
