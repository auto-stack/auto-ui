"""Check the camera controls and capture the uncropped 4-up browser panels."""
from playwright.sync_api import sync_playwright
from face_v157_paired import ROOT


def preview(pw):
    browser=pw.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
    page=browser.new_page(viewport={'width':1520,'height':1050})
    errors=[]
    page.on('pageerror',lambda e:errors.append(str(e)))
    page.goto((ROOT/'index.html').as_uri())
    page.set_default_timeout(12000)
    assert page.locator('#views button').count()==6
    for i in range(6):
        page.locator('#views button').nth(i).click()
        page.wait_for_function("i=>document.querySelectorAll('#views button')[i].getAttribute('aria-pressed')==='true'",arg=i)
        page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
        assert page.locator('#frames img').count()==4
        key=page.evaluate("slug(data.views[view])")
        if i in (0,4):
            page.locator('#frames').screenshot(path=ROOT/(key[:3]+'.png'))
        page.locator('#frames').screenshot(path=ROOT/(key+'.png'))
        for j in range(3):
            page.locator('#scope button').nth(j).click()
            page.locator('#mode button').nth(j).click()
            assert page.locator('#regions tr').count()==7
    page.click('#zoom')
    assert page.locator('#zoom').get_attribute('aria-pressed')=='true'
    for w in [350,780,950,1520]:
        page.set_viewport_size({'width':w,'height':950})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),w
    browser.close()
    assert not errors,errors
    print('checked 6 camera panels and 4 viewport sizes')


if __name__=='__main__':
    with sync_playwright() as pw:
        preview(pw)
