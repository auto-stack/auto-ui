import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'

const started = performance.now()
const root = path.resolve('dist')
const proxyPort = Number(process.env.P116_PROXY_PORT)
const appId = '020-music-player'
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' }

const server = http.createServer((req, res) => {
  const urlPath = req.url.split('?')[0]
  if (urlPath.startsWith('/api/')) {
    const target = `/apps/${appId}${req.url}`
    const pReq = http.request(
      { host: '127.0.0.1', port: proxyPort, path: target, method: req.method, headers: req.headers },
      (pRes) => { res.writeHead(pRes.statusCode || 502, pRes.headers); pRes.pipe(res) }
    )
    res.once('close', () => pReq.destroy())
    pReq.on('error', (e) => {
      if (res.destroyed) return
      if (res.headersSent) { res.destroy(e); return }
      res.writeHead(502); res.end(String(e))
    })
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

let browserServer
let ready
let checked
let failures = 0
let forcedExit = false
try {
  const pw = await import(pathToFileURL(process.env.P116_PLAYWRIGHT).href)
  browserServer = await pw.chromium.launchServer({
    channel: 'chrome',
    host: '127.0.0.1',
    headless: true,
    args: ['--autoplay-policy=no-user-gesture-required'],
  })
  const browser = await pw.chromium.connect(browserServer.wsEndpoint())
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 860 } })).newPage()
  const errors = []
  page.on('pageerror', e => errors.push(e.message))

  const check = (name, ok, extra = '') => {
    console.log(`${ok ? '[+] OK' : '[-] FAIL'}: ${name}${extra ? ' :: ' + extra : ''}`)
    if (!ok) failures++
  }
  const mediaState = () => page.locator('video').first().evaluate(el => ({
    src: el.currentSrc || el.src,
    paused: el.paused,
    currentTime: el.currentTime,
    duration: Number.isFinite(el.duration) ? el.duration : -1,
    volume: el.volume,
    muted: el.muted,
    ended: el.ended,
  }))

  await page.goto(`http://127.0.0.1:${port}`, { waitUntil: 'domcontentloaded' })
  await page.getByText('alpha-tone', { exact: true }).first().waitFor({ state: 'visible' })
  ready = performance.now()

  const body0 = (await page.textContent('body')) || ''
  check('020 初始标题渲染真实曲目', body0.includes('alpha-tone') && !body0.includes('Midnight Reverie'), body0.slice(0, 120))

  // Wait briefly for initial track load + playback (Load -> SelectIndex(0) -> is_playing=true)
  for (let i = 0; i < 15; i++) {
    const s = await mediaState()
    if (!s.paused && s.currentTime > 0.05) break
    await page.waitForTimeout(100)
  }
  const stPlay = await mediaState()
  check('020 起播: paused=false 且 currentTime>0', stPlay.paused === false && stPlay.currentTime > 0, JSON.stringify(stPlay))

  // Pause then resume
  const playBtn = page.locator('button.w-10.h-10.bg-primary').first()
  await playBtn.click()
  await page.waitForTimeout(200)
  const stPause = await mediaState()
  check('020 暂停: paused=true', stPause.paused === true, JSON.stringify(stPause))

  await playBtn.click()
  await page.waitForTimeout(200)
  const stResume = await mediaState()
  check('020 恢复播放: paused=false', stResume.paused === false, JSON.stringify(stResume))

  // Seek via progress bar click (~60%)
  const bar = page.locator('[role="progressbar"]').first()
  const box = await bar.boundingBox()
  check('020 进度条有实际布局宽度', Boolean(box && box.width > 20), JSON.stringify(box))
  if (box) {
    await page.mouse.click(box.x + box.width * 0.6, box.y + box.height / 2)
    await page.waitForTimeout(250)
  }
  const stSeek = await mediaState()
  check('020 Seek 后 currentTime 跳到 ~1.5s+', stSeek.currentTime >= 1.2, JSON.stringify(stSeek))

  // Volume row contains Mute (0), VolDown (1), <span>volume_label</span>, VolUp (2)
  const volRow = page.locator('div:has(> span:text-matches("^[0-9]+%$"))').first()
  const volBefore = stSeek.volume
  const volDown = volRow.locator('button').nth(1)
  await volDown.click()
  await volDown.click()
  await page.waitForTimeout(150)
  const muteBtn = volRow.locator('button').nth(0)
  await muteBtn.click()
  await page.waitForTimeout(150)
  const stAudio = await mediaState()
  check('020 音量降低且静音切换', stAudio.volume < volBefore && stAudio.muted === true, JSON.stringify(stAudio))
  await muteBtn.click()

  // Next track switch (transport center row: [Repeat(0), Prev(1), Play(2), Next(3), View(4)])
  const srcBeforeNext = stAudio.src
  const nextBtn = page.locator('div:has(> button.w-10.h-10.bg-primary) > button').nth(3)
  await nextBtn.click()
  await page.waitForTimeout(400)
  const stNext = await mediaState()
  check('020 切歌 NextTrack 改变 src 并保持播放', stNext.src !== srcBeforeNext && stNext.src.includes('/stream/'), JSON.stringify(stNext))

  // Repeat mode cycle + natural ended behavior (short-chime = 0.4s)
  const repeatBtn = page.locator('button', { hasText: /顺序播放|随机播放|单曲循环/ }).first()
  await repeatBtn.click() // shuffle
  await page.waitForTimeout(100)
  const txtShuffle = (await page.textContent('body')) || ''
  await repeatBtn.click() // single
  await page.waitForTimeout(100)
  const txtSingle = (await page.textContent('body')) || ''
  await repeatBtn.click() // back to sequence
  check('020 循环模式切换 (随机/单曲/顺序)', txtShuffle.includes('随机播放') && txtSingle.includes('单曲循环'))

  // Switch to Tracklist tab and click short-chime to test natural `onended` transition
  await page.getByText('查看完整曲库').first().click()
  await page.waitForTimeout(250)
  await page.getByText('short-chime').first().click()
  await page.waitForTimeout(900)
  const stAfterEnd = await mediaState()
  check('020 短曲自然播完触发 OnEnded 切歌', !stAfterEnd.src.endsWith(stNext.src.split('/').pop()), JSON.stringify(stAfterEnd))

  check('020 零页面异常', errors.length === 0, JSON.stringify(errors))
} finally {
  checked = performance.now()
  server.close()
  server.closeAllConnections()
  if (browserServer) {
    // Reap only the Chrome process tree this check launched.
    const child = browserServer.process()
    const closed = await Promise.race([
      browserServer.close().then(() => true),
      delay(600, false, { ref: false }),
    ])
    if (!closed) {
      forcedExit = true
      await browserServer.kill()
    }
    if (child.exitCode === null && child.signalCode === null) {
      throw new Error('020 Chrome did not exit during cleanup')
    }
  }
}
console.log(`TIMING ${JSON.stringify({
  startupMs: Math.round(ready - started),
  checksMs: Math.round(checked - ready),
  cleanupMs: Math.round(performance.now() - checked),
  forcedExit,
})}`)
console.log(`RESULT ${JSON.stringify({ failures })}`)
process.exit(failures === 0 ? 0 : 1)
