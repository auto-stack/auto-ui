"""Exercise the local micro-pan viewer and decode all 208 unique AGE frames."""
from playwright.sync_api import sync_playwright
from face_v1511_groom_stability import ROOT


def preview(pw):
    folder=ROOT/'stability'
    browser=pw.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
    page=browser.new_page(viewport={'width':1480,'height':1080})
    page.set_default_timeout(8000)
    errors=[]
    page.on('pageerror',lambda err:errors.append(str(err)))
    page.goto((folder/'index.html').as_uri())
    for k in ('f1','m1'):
        page.click('[data-k='+k+']')
        count=page.evaluate("""async () => {
            const seen=new Set()
            for(const b of document.querySelectorAll('[data-area]')){
                b.click()
                const input=document.getElementById('phase')
                for(let i=0;i<13;i++){
                    input.value=i
                    input.dispatchEvent(new Event('input'))
                    const images=Array.from(document.images)
                    await Promise.all(images.map(a=>a.decode()))
                    for(const img of images)seen.add(img.src)
                }
            }
            return seen.size
        }""")
        assert count==104,count
        page.click('[data-area=edge]')
        page.click('#toggle')
        page.wait_for_function("document.getElementById('phase').value==='11'")
        page.click('#toggle')
        page.evaluate("""()=>{
            const t=document.getElementById('phase')
            t.value=6
            t.dispatchEvent(new Event('input'))
        }""")
        page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
        page.screenshot(path=folder/(k+'.png'),full_page=True)
    for width in (350,780,950,1432):
        page.set_viewport_size({'width':width,'height':992})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
    page.goto((folder/'lamps.html').as_uri())
    decoded=page.evaluate("""async () => {
        const images=new Set()
        let combinations=0
        for(const a of document.querySelectorAll('#actor button')){
            a.click()
            for(const l of document.querySelectorAll('#lamps button')){
                l.click()
                for(const r of document.querySelectorAll('#areas button')){
                    r.click()
                    if(document.querySelectorAll('tr[aria-selected=true]').length!==1)throw Error('Bad lamp')
                    if(document.querySelectorAll('#results td').length!==20)throw Error('Bad table')
                    const pictures=Array.from(document.images)
                    await Promise.all(pictures.map(img=>img.decode()))
                    pictures.forEach(img=>images.add(img.src))
                    ++combinations
                }
            }
        }
        return [images.size,combinations]
    }""")
    assert decoded==[16,24],decoded
    for width in (350,780,1050,1432):
        page.set_viewport_size({'width':width,'height':992})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
    page.click('button[value=studio]')
    page.click('button[value=crown]')
    page.evaluate('Promise.all(Array.from(document.images,img=>img.decode()))')
    page.screenshot(path=folder/'lamps.png',full_page=True)
    assert not errors,errors
    print('Decoded 208 micro-pan and 16 lamp images; 24 comparisons, 4 viewport widths, playback OK')
    browser.close()


if __name__=='__main__':
    with sync_playwright() as pw:
        preview(pw)
