"""Exercise the local micro-pan viewer and decode all 208 unique AGE frames."""
from playwright.sync_api import sync_playwright
from face_v158_hair_stability import ROOT


def preview(pw,filtered=False):
    folder=ROOT/'stability'
    browser=pw.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
    page=browser.new_page(viewport={'width':1480,'height':1080})
    page.set_default_timeout(8000)
    errors=[]
    page.on('pageerror',lambda err:errors.append(str(err)))
    page.goto((folder/('filtered.html' if filtered else 'index.html')).as_uri())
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
        page.screenshot(path=folder/(k+('-filtered' if filtered else '')+'.png'),full_page=True)
    for width in (350,780,950,1432):
        page.set_viewport_size({'width':width,'height':992})
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
    assert not errors,errors
    print('Decoded 208 AGE frames, 4 viewport widths, playback OK')
    browser.close()


if __name__=='__main__':
    with sync_playwright() as pw:
        preview(pw)
        if (ROOT/'stability/filtered.html').is_file():
            preview(pw,True)
