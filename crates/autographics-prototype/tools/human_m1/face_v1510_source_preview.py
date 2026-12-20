"""Check release-frame links and export local PNG review stills in Chromium."""
from playwright.sync_api import sync_playwright

from face_v1510_source import ROOT,CAMS,subjects,entry
from verify import require


def ready(page):
    page.evaluate('Promise.all([...document.images].map(a=>a.decode()))')
    require(page.locator('#film img').count()==3,'Camera count changed')


def run():
    with sync_playwright() as api:
        browser=api.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
        page=browser.new_page(viewport={'width':1460,'height':1120})
        failures=[]
        page.on('pageerror',lambda e:failures.append(str(e)))
        page.goto((ROOT/'index.html').as_uri())
        links=set()
        for key in subjects():
            page.locator('[data-key="'+key+'"]').click()
            ready(page)
            page.screenshot(path=ROOT/(key+'.png'),full_page=True)
            rows=page.evaluate("""async () => {
                const result=[],s=document.getElementById('slider')
                for(let i=1;i<=16;++i){
                    s.value=i;s.dispatchEvent(new Event('input'))
                    await Promise.all([...document.images].map(a=>a.decode()))
                    result.push([...document.images].map(a=>a.src))
                }
                return result
            }""")
            for (tag,record),urls in zip(entry(key)['records'].items(),rows,strict=True):
                expected=[(ROOT/key/record['photos'][cam]['name']).as_uri() for cam in CAMS]
                require(urls==expected,'Incorrect camera links on '+key+' '+tag)
                links.update(urls)
            page.locator('#events button').first.click()
            ready(page)
            page.locator('#film').screenshot(path=ROOT/(key+'-start.png'))
            for mode in ('1','2','3','0'):
                page.select_option('#zoom',mode)
                ready(page)
            print(key,len(rows),'triplets',flush=True)
        require(len(links)==240,'Incomplete image set')
        page.select_option('#speed','8')
        current=page.input_value('#slider')
        page.click('#play')
        page.wait_for_function('v=>document.getElementById("slider").value!==v',arg=current)
        page.click('#play')
        page.click('#eye svg')
        ready(page)
        for width in (350,810,990,1460):
            page.set_viewport_size({'width':width,'height':1080})
            require(page.evaluate('document.documentElement.scrollWidth<=innerWidth'),'Overflow '+str(width))
        require(not failures,str(failures))
        browser.close()
        print('Passed 240 image links, 5 clips, playback, 4 crops and 4 viewport widths')


if __name__=='__main__':
    run()
