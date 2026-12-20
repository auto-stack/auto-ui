"""Check both actors, every frame, the time scrubber and all four static comparison modes."""
from playwright.sync_api import sync_playwright
from face_v1511 import ROOT as a


def preview(pw):
    browser=pw.chromium.launch(headless=True,timeout=45000,args=['--disable-gpu','--disable-background-networking'])
    errors=[]
    count=0
    for k in ('f1','m1'):
        page=browser.new_page(viewport={'width':1600,'height':1050})
        page.on('pageerror',lambda err:errors.append(str(err)))
        page.set_default_timeout(45000)
        page.goto((a/'index.html').as_uri())
        page.click('[data-k='+k+']')
        def snap(tab,view,index,label,zoom='full'):
            page.evaluate("""async ([t,v,i,z])=>{
               document.querySelector('[data-tab='+t+']').click()
               const pick=(n,x)=>{let el=document.getElementById(n);el.value=x;el.dispatchEvent(new Event('input'))}
               pick('view',v);pick('frame',i);pick('zoom',z)
               await Promise.all([...document.images].map(el=>el.decode()))
            }""",[tab,view,index,zoom])
            page.locator('#photos').screenshot(path=a/(k+'-'+label+'.png'))
        for tab,v,i,name in [
           ('front','speech_a',5,'closed'),('front','speech_b',8,'speech'),
           ('front','smile_c',7,'smile-blink'),('front','smile_c',1,'smile'),
           ('front','gaze_a',1,'gaze'),('front','gaze_b',14,'blink'),
           ('high','speech_b',8,'high'),('high','smile_c',7,'high-blink'),
           ('sync','speech_a',8,'same'),('bare','smile_c',7,'bare'),
           ('ref','front',0,'front'),('ref','match',0,'angle'),('ref','left',0,'left'),
           ('ref','right',0,'right'),('skin','front',0,'skin'),('naked','match',0,'naked')]:
            snap(tab,v,i,name)
        snap('dental','smile',0,'dental','mouth')
        snap('dental','open',0,'open','mouth')
        snap('front','speech_b',8,'mouth','mouth')
        snap('front','gaze_a',0,'eyes','eye')
        snap('front','speech_a',5,'start')
        page.screenshot(path=a/(k+'-overview.png'),full_page=True)
        print(k,'previews',errors,flush=True)
        for w in (350,780,950,1432):
            page.set_viewport_size({'width':w,'height':980})
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),w
        page.set_viewport_size({'width':1480,'height':1080})
        for link in page.locator('footer a').evaluate_all('nodes=>nodes.map(n=>n.getAttribute("href"))'):
            assert (a/link).is_file(),link
        page.click('#events button:nth-child(2)')
        page.click('#play')
        page.wait_for_function("document.getElementById('frame').value!=='5'",polling=50)
        page.click('#play')
        assert page.locator('#play').inner_text()=='慢放'
        page.click('#reverse')
        assert '同步实拍' in page.locator('figcaption').last.inner_text()
        page.select_option('#field','eye')
        page.click('#curve')
        assert page.locator('#frame').input_value() in ('7','8')
        count+=page.evaluate("""async ()=>{
          let n=0
          for(const tab of document.querySelectorAll('[data-tab]')){
            tab.click()
            const sel=document.getElementById('view'),slider=document.getElementById('frame')
            for(const opt of sel.options){
              sel.value=opt.value;sel.dispatchEvent(new Event('input'))
              for(let i=0;i<(document.getElementById('timeline').hidden?1:16);i++){
                slider.value=i;slider.dispatchEvent(new Event('input'))
                const photos=[...document.images]
                if(photos.length<3)throw Error('No photographs')
                await Promise.all(photos.map(im=>im.decode()))
                n++
              }
            }
          }return n
        }""")
        print(k,'cumulative comparisons',count,flush=True)
        if k=='f1':page.close()
    assert count==698,count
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


if __name__=='__main__':
    with sync_playwright() as pw:
        preview(pw)
