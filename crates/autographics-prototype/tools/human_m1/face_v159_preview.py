"""Optional HTML smoke test and local previews with Playwright Chromium."""
from playwright.sync_api import sync_playwright
from face_v159 import ROOT as a


def preview(pw):
    browser=pw.chromium.launch(headless=True,timeout=15000,args=['--disable-gpu','--disable-background-networking'])
    page=browser.new_page(viewport={'width':1600,'height':1050})
    errors=[]
    page.on('pageerror',lambda err:errors.append(str(err)))
    page.goto((a/'index.html').as_uri(), timeout=10000)
    print('page',page.title(),errors,flush=True)
    page.set_default_timeout(20000)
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
            ('jaw','chin','profile','jaw'),
            ('eye','eyes','front','eye'),('eye','blink','blink','eye'),
            ('eye','gaze','gaze','eye'),('hair','hair','front','hair'),
            ('cross','motion','002643814','full'),('cross','wide','002914589','full'),
            ('naked','naked','match','full'),('naked','open','smile','full')]:
            page.click('[data-tab='+tab+']')
            page.select_option('#view',view)
            page.select_option('#zoom',zoom)
            if tab=='cross':
                page.select_option('#look','transfer')
                snap(k+'-'+name+'-bare')
                page.select_option('#look','playback')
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
            const frame=document.getElementById('frame')
            for(let i=0;i<(tab.dataset.tab==='cross'?32:1);i++){
              if(tab.dataset.tab==='cross'){
                document.getElementById('look').value=i<16?'transfer':'playback'
                frame.value=i%16;frame.dispatchEvent(new Event('input'))}
              await Promise.all(Array.from(document.images,img=>img.decode()))
              total++
            }
          }
        }
      }
      return total
    }""")
    print(checked,'comparisons decoded',flush=True)
    page.click('[data-tab=cross]')
    page.select_option('#look','playback')
    assert (a/page.locator('#clip').get_attribute('href')).is_file()
    page.click('#play')
    page.wait_for_function("document.getElementById('frame').value!=='15'",polling=50)
    page.click('#play')
    page.click('#reverse')
    assert '同步实拍' in page.locator('#photos figcaption').last.inner_text()
    for width in (350,780,950,1432):
        page.set_viewport_size({'width':width,'height':992})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
    # Release the hundreds of decoded portraits before testing the other player.
    page.close()
    page=browser.new_page(viewport={'width':1600,'height':950})
    page.on('pageerror',lambda err:errors.append(str(err)))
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
        # Check 17 -> 0 synchronously, then prove the timer advances again.
        assert page.evaluate("""() => {
          document.getElementById('play').click()
          return document.getElementById('time').value==='0'
        }""")
        page.wait_for_function("document.getElementById('time').value!=='0'",polling=50)
        page.click('#play')
        assert page.locator('#play').inner_text()=='慢放'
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
