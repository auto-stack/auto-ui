"""Optional HTML smoke test and local previews with Playwright Chromium."""
from playwright.sync_api import sync_playwright
from face_v158 import ROOT as a


def preview(pw):
    browser=pw.chromium.launch(headless=True,timeout=15000,args=['--disable-gpu','--disable-background-networking'])
    page=browser.new_page(viewport={'width':1600,'height':1050})
    errors=[]
    page.on('pageerror',lambda err:errors.append(str(err)))
    page.goto((a/'index.html').as_uri(), timeout=10000)
    print('page',page.title(),errors,flush=True)
    page.set_default_timeout(5500)
    def snap(tag,loc='#photos'):
        page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
        assert page.locator('#photos img').count() in (3,4)
        page.locator(loc).screenshot(path=a/(tag+'.png'))
    for k in ('f1','m1'):
        page.click('[data-k='+k+']')
        for tab,name,view,zoom in [
            ('ref','front','front','full'),('ref','angle','match','full'),
            ('ref','left','left','full'),('ref','right','right','full'),
            ('same','same','match','full'),('jaw','jaw','profile','full'),
            ('smile','mouth','smile','mouth'),('smile','smile','smile','full'),
            ('guard','guard','front','full'),('guard','chin','profile','jaw'),
            ('eye','eyes','front','eye'),('eye','blink','blink','eye'),
            ('eye','gaze','gaze','eye'),('hair','hair','front','hair'),
            ('cross','motion','E009_front','full'),('cross','wide','E010_angle35','full'),
            ('naked','naked','match','full'),('naked','open','smile','full')]:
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
    checked=page.evaluate("""async () => {
      let total=0
      for (const actor of document.querySelectorAll('[data-k]')) {
        actor.click()
        for(const tab of document.querySelectorAll('[data-tab]')) {
          tab.click()
          const sel=document.getElementById('view')
          for (const opt of sel.options) {
            sel.value=opt.value
            sel.dispatchEvent(new Event('input'))
            await Promise.all(Array.from(document.images,img=>img.decode()))
            total++
          }
        }
      }
      return total
    }""")
    print(checked,'comparisons decoded',flush=True)
    page.set_viewport_size({'width':1600,'height':950})
    page.goto((a/'motion/index.html').as_uri())
    for k in ('f1','m1'):
        page.click('[data-k='+k+']')
        assert page.evaluate("""async () => {
          for (let i=0;i<18;i++){
            const t=document.getElementById('time')
            t.value=i
            t.dispatchEvent(new Event('input'))
            await Promise.all(Array.from(document.images,img=>img.decode()))
            if(document.images.length!==4)return false
          }
          return true
        }""")
        page.click('#play')
        page.wait_for_function("document.getElementById('time').value==='1'")
        page.click('#play')
        page.click('#stops button:nth-child(4)')
        page.select_option('#area','mouth')
        page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
        page.screenshot(path=a/'motion'/(k+'.png'))
        page.select_option('#area','face')
    for width in (350,780,950,1432):
        page.set_viewport_size({'width':width,'height':992})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
    print('144 motion frames decoded, play and pause OK',flush=True)
    assert not errors
    browser.close()

if __name__ == '__main__':
    with sync_playwright() as pw:
        preview(pw)
