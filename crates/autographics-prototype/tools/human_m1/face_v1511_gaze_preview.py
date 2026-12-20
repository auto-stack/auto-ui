"""Validate every held-subject image binding, both target sets and local screenshot layouts."""
from argparse import ArgumentParser
from playwright.sync_api import sync_playwright

from face_v1511_gaze import ROOT,REPORT,HELD,angular
from mv_measure import read_json
from verify import require


def ready(page):
    page.evaluate('Promise.all([...document.images].map(a=>a.decode()))')


def worst_case(page,results):
    errors=[(angular(row['target'],row['single']),key,j)
            for key,subject in results['primary']['subjects'].items()
            for j,row in enumerate(subject['rows'])]
    error,key,j=max(errors)
    page.select_option('#person',key)
    page.select_option('#zoom','1')
    page.locator('[data-pos="'+str(j)+'"]').click()
    ready(page)
    require(f'{error:.2f}°' in page.locator('#measure').inner_text(),'Stale outlier score')
    page.screenshot(path=ROOT/'outlier.png',full_page=True)
    print('Worst single-point error',key,error,flush=True)


def run(only_outlier=False):
    results=read_json(REPORT)
    with sync_playwright() as auto:
        browser=auto.chromium.launch(headless=True,args=['--disable-gpu','--disable-background-networking'])
        page=browser.new_page(viewport={'width':1490,'height':1080})
        errors=[]
        page.on('pageerror',lambda e:errors.append(str(e)))
        page.goto((ROOT/'index.html').as_uri())
        ready(page)
        if only_outlier:
            worst_case(page,results)
            browser.close()
            return
        page.screenshot(path=ROOT/'preview.png',full_page=True)
        seen=set()
        for key in HELD:
            page.select_option('#person',key)
            for group in ('primary','novel'):
                page.click('[data-set="'+group+'"]')
                frames=page.evaluate("""async () => {
                  const shots=[]
                  for(let j=0;j<document.querySelectorAll('[data-pos]').length;j++){
                    document.querySelector('[data-pos="'+j+'"]').dispatchEvent(new MouseEvent('click'))
                    const images=[...document.images]
                    await Promise.all(images.map(img=>img.decode()))
                    shots.push(images.map(img=>img.src))
                  }
                  return shots
                }""")
                for row,pair in zip(results[group]['subjects'][key]['rows'],frames,strict=True):
                    h,v=row['target']
                    base=ROOT/'source'
                    urls=[(base/f'{key}_2m_0P_0V_0H.jpg').as_uri(),(base/f'{key}_2m_0P_{v}V_{h}H.jpg').as_uri()]
                    require(pair==urls,'Incorrectly paired gaze targets')
                    seen.update(pair)
            print('Verified',key,flush=True)
        require(len(seen)==len(HELD)+results['primary']['count'],'Missing test image')
        page.select_option('#zoom','1')
        page.click('#next')
        ready(page)
        page.screenshot(path=ROOT/'interpolation.png',full_page=True)
        page.click('#prev')
        for width in [350,780,1044,1480]:
            page.set_viewport_size({'width':width,'height':1050})
            require(page.evaluate('document.documentElement.scrollWidth<=innerWidth'),'Overflow '+str(width))
        require(not errors,str(errors))
        print('Verified',len(seen),'distinct images, identity and target switching, four viewport widths')
        page.click('[data-set="primary"]')
        worst_case(page,results)
        browser.close()


if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--only-outlier',action='store_true')
    run(**vars(parser.parse_args()))
