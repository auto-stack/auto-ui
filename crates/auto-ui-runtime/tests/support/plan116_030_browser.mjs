import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'

const root = path.resolve('dist')
const proxyPort = Number(process.env.P116_PROXY_PORT)
const localSample = process.env.P116_LOCAL_VIDEO
const appId = '030-video-player'
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' }

const server = http.createServer((req, res) => {
  const urlPath = req.url.split('?')[0]
  if (urlPath.startsWith('/api/')) {
    const target = `/apps/${appId}${req.url}`
    const pReq = http.request(
      { host: '127.0.0.1', port: proxyPort, path: target, method: req.method, headers: req.headers },
      (pRes) => { res.writeHead(pRes.statusCode || 502, pRes.headers); pRes.pipe(res) }
    )
    pReq.on('error', (e) => { res.writeHead(502); res.end(String(e)) })
    req.pipe(pReq)
    return
  }
  const rel = urlPath === '/' ? '/index.html' : urlPath
  const file = path.join(root, rel)
  if (!fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); res.end(); return }
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' })
  res.end(fs.readFileSync(file))
})
await new Promise(r => server.listen(0, '127.0.0.1', r))
const port = server.address().port

const pw = await import(pathToFileURL(process.env.P116_PLAYWRIGHT).href)
const browser = await pw.chromium.launch({
  channel: 'chrome',
  headless: true,
  args: ['--autoplay-policy=no-user-gesture-required'],
})
const page = await (await browser.newContext({ viewport: { width: 1280, height: 860 } })).newPage()
const errors = []
page.on('pageerror', e => errors.push(e.message))

let failures = 0
const check = (name, ok, extra = '') => {
  console.log(`${ok ? '[+] OK' : '[-] FAIL'}: ${name}${extra ? ' :: ' + extra : ''}`)
  if (!ok) failures++
}
const videoState = () => page.locator('video').first().evaluate(el => ({
  src: el.currentSrc || el.src,
  paused: el.paused,
  currentTime: el.currentTime,
  duration: Number.isFinite(el.duration) ? el.duration : -1,
  volume: el.volume,
  muted: el.muted,
  playbackRate: el.playbackRate,
  videoWidth: el.videoWidth,
  videoHeight: el.videoHeight,
  errorCode: el.error ? el.error.code : null,
}))

// Video can keep streaming while the page is ready. Wait for the queue and
// real decode below instead of waiting for media requests to stop.
await page.goto(`http://127.0.0.1:${port}`, { waitUntil: 'domcontentloaded' })
await page.locator('.queue-item').first().waitFor({ timeout: 10000 })

// Verify recursive scan groups + nested caelestia.mp4 + corrupt fixture
const body0 = (await page.textContent('body')) || ''
check('030 递归媒体库含嵌套分组与根目录', body0.includes('nested') && body0.includes('根目录') && body0.includes('caelestia'))

// Click caelestia
await page.locator('.queue-item', { hasText: 'caelestia' }).first().click()
for (let i = 0; i < 20; i++) {
  const s = await videoState()
  if (s.videoWidth > 0 && s.currentTime > 0 && !s.paused) break
  await page.waitForTimeout(200)
}
const stPlay = await videoState()
check('030 真解码: videoWidth>0, duration>0, currentTime>0', stPlay.videoWidth > 0 && stPlay.duration > 0 && stPlay.currentTime > 0 && !stPlay.paused, JSON.stringify(stPlay))

// Pause toggle
const togglePlay = page.locator('button.transport-playpause').first()
await togglePlay.click()
await page.waitForTimeout(200)
const stPause = await videoState()
check('030 暂停后 paused=true', stPause.paused === true, JSON.stringify(stPause))
await togglePlay.click()
await page.waitForTimeout(200)

// Seek progress bar (~50%)
const bar = page.locator('[role="progressbar"]').first()
const box = await bar.boundingBox()
check('030 进度条布局宽度 > 20', Boolean(box && box.width > 20), JSON.stringify(box))
if (box) {
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height / 2)
  await page.waitForTimeout(350)
}
const stSeek = await videoState()
check('030 Seek 后 currentTime 落在中段', stSeek.currentTime >= stSeek.duration * 0.35, JSON.stringify(stSeek))

// Playback rate + Mute + Volume
await page.locator('button.rate-btn').first().click()
await page.locator('button.vol-mute + button').first().click()
await page.locator('button.vol-mute').first().click()
await page.waitForTimeout(200)
const stCtrl = await videoState()
check('030 倍速/音量/静音同步到 <video>', stCtrl.playbackRate > 1 && stCtrl.muted === true && stCtrl.volume < stPlay.volume, JSON.stringify(stCtrl))
await page.locator('button.vol-mute').first().click()

// Error recovery: select corrupt file then recover back to caelestia
await page.locator('.queue-item', { hasText: 'z-broken' }).first().click()
await page.waitForTimeout(600)
const stErr = await videoState()
const bodyErr = (await page.textContent('body')) || ''
check('030 坏媒体错误上报并保持界面存活', stErr.errorCode !== null || bodyErr.includes('播放失败') || bodyErr.includes('解码'), JSON.stringify(stErr))

await page.locator('.queue-item', { hasText: 'caelestia' }).first().click()
for (let i = 0; i < 20; i++) {
  const s = await videoState()
  if (s.videoWidth > 0 && !s.paused && s.errorCode === null) break
  await page.waitForTimeout(200)
}
const stRec = await videoState()
check('030 坏媒体后切回有效视频恢复解码', stRec.videoWidth > 0 && !stRec.paused && stRec.errorCode === null, JSON.stringify(stRec))

// Local file picker (`file_picker.vue` -> URL.createObjectURL -> blob:)
if (localSample && fs.existsSync(localSample)) {
  const fileInput = page.locator('input[type="file"]').first()
  await fileInput.setInputFiles(localSample)
  await page.waitForTimeout(400)
  const stLocal = await videoState()
  check('030 本地文件选择器生成 blob: URL 并起播', stLocal.src.startsWith('blob:'), JSON.stringify(stLocal))
}

check('030 零页面异常', errors.length === 0, JSON.stringify(errors))

await browser.close(); server.close()
console.log(`RESULT ${JSON.stringify({ failures })}`)
process.exit(failures === 0 ? 0 : 1)
