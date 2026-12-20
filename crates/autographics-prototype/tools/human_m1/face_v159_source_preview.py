"""Verify every synchronized tuple and export selected local AGE reference previews."""
from playwright.sync_api import sync_playwright
from face_v159_source import CAMS,subjects
from face_v159_source_review import DEST,read_json


def ready(page):
    page.evaluate('Promise.all([...document.images].map(a=>a.decode()))')
    assert page.locator('#film img').count()==4


def run():
    report=read_json(DEST/'report.json')
    with sync_playwright() as browser_api:
        browser=browser_api.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
        page=browser.new_page(viewport={'width':1610,'height':1030})
        page.set_default_timeout(12000)
        errors=[]
        page.on('pageerror',lambda e:errors.append(str(e)))
        page.goto((DEST/'index.html').as_uri())
        samples=set()
        for key in subjects():
            page.click('[data-person="'+key+'"]')
            for cam in CAMS:
                page.click('[data-cam="'+cam+'"]')
                photos=page.evaluate("""async () => {
                    const result=[],range=document.getElementById('scrub')
                    for(let i=0;i<16;i++){
                        range.value=i
                        range.dispatchEvent(new Event('input'))
                        await Promise.all([...document.images].map(a=>a.decode()))
                        result.push([...document.images].map(a=>a.src))
                    }
                    return result
                }""")
                for frame,urls in zip(report['actors'][key]['tags'],photos,strict=True):
                    assert len(urls)==4 and all(frame in url and key in url and cam in url for url in urls)
                    samples.update(urls)
                ready(page)
                if cam==CAMS[0]:
                    page.locator('#film').screenshot(path=DEST/(key+'.png'))
                    page.screenshot(path=DEST/(key+'-summary.png'),full_page=True)
                else:
                    page.select_option('#zoom','mouth')
                    ready(page)
                    page.locator('#film').screenshot(path=DEST/(key+'-mouth.png'))
                    page.select_option('#zoom','head')
        assert len(samples)==384
        page.click('#play')
        page.wait_for_function('document.getElementById("scrub").value!=="15"')
        page.click('#play')
        page.select_option('#area','chin')
        page.click('#plot')
        ready(page)
        for width in (350,780,950,1610):
            page.set_viewport_size({'width':width,'height':992})
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
        assert not errors,errors
        print('384 unique images, playback, curve selector and four viewport widths passed')
        browser.close()


if __name__=='__main__':
    run()
