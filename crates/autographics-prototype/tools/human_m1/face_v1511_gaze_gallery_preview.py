"""Browser checks of all target/person combinations and 84 local AGE frames."""
from playwright.sync_api import sync_playwright

from face_v1511_gaze import ROOT,HELD,targets
from face_v1511_gaze_gallery import AIM,ACTORS,MODES
from verify import require


def ready(page):
    page.evaluate('Promise.all([...document.images].map(img=>img.decode()))')
    require(page.locator('img').count()==5,'Expected real + 4 engine views')


def run():
    with sync_playwright() as auto:
        browser=auto.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
        page=browser.new_page(viewport={'width':1520,'height':1080})
        errors=[]
        page.on('pageerror',lambda e:errors.append(str(e)))
        page.goto((ROOT/'age.html').as_uri())
        ready(page)
        page.screenshot(path=ROOT/'age.png',full_page=True)
        page.click('[data-crop="1"]')
        ready(page)
        page.screenshot(path=ROOT/'age-face.png',full_page=True)
        page.click('[data-crop="0"]')
        seen=set()
        for person in HELD:
            page.select_option('#who',person)
            rows=page.evaluate("""async () => {
                const frames=[]
                for(let i=0;i<21;i++){
                    document.querySelector('[data-index="'+i+'"]').click()
                    const images=[...document.images]
                    await Promise.all(images.map(a=>a.decode()))
                    frames.push(images.map(a=>a.src))
                }
                return frames
            }""")
            for i,((h,v),urls) in enumerate(zip(targets(),rows,strict=True)):
                expected=[(ROOT/'source'/f'{person}_2m_0P_{v}V_{h}H.jpg').as_uri()]
                expected.extend((AIM/k/m/'studio'/f'p{i}.png').as_uri() for k in ACTORS for m in MODES)
                require(expected==urls,'View mismatch at '+person+' '+str(i))
                seen.update(urls)
        require(len(seen)==315,'Missing synchronized target')
        page.click('#center')
        page.click('#play')
        page.wait_for_selector('[data-index="11"][aria-pressed="true"]')
        page.click('#play')
        page.keyboard.press('ArrowDown')
        ready(page)
        for width in (350,780,1160,1520):
            page.set_viewport_size({'width':width,'height':1010})
            require(page.evaluate('document.documentElement.scrollWidth<=innerWidth'),'Overflow '+str(width))
        require(not errors,str(errors))
        print('231 source frames, 84 AGE images, linked target navigation and four viewport widths passed',flush=True)
        browser.close()


if __name__=='__main__':
    run()
