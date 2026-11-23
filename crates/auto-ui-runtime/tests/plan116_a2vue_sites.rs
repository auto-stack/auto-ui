//! PLAN-116 T-02/T-06: 020-music-player & 030-video-player A2Vue cold build & Chrome Playwright E2E.
//!
//! Build test:
//!   cargo test -p auto-ui-runtime --features ace-bridge --test plan116_a2vue_sites p116_build_a2vue_sites --locked -- --nocapture
//! Full Chrome browser E2E:
//!   AUTO_UI_ACE_WEB_E2E=1 cargo test -p auto-ui-runtime --features ace-bridge --test plan116_a2vue_sites p116_a2vue_browser_e2e --locked -- --ignored --nocapture

#![cfg(feature = "ace-bridge")]

use auto_ui_runtime::back_proxy::{start, BackProxyConfig, NativeMediaApp};
use auto_ui_runtime::ui::ace_source_prep::prepare_component_source;
use auto_ui_runtime::ui::ace_vue_script::generate_sfcs_with_lane_product_stores;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn examples() -> PathBuf {
    repo_root().join("examples/ui")
}

fn artifacts_root() -> PathBuf {
    PathBuf::from("D:/autostack/plan-artifacts/plan-116")
}

fn artifacts_sites() -> PathBuf {
    artifacts_root().join("sites")
}

fn node_modules_dir() -> &'static str {
    "D:/autostack/auto-ui/examples/ui/030-video-player/gen/front/vue/node_modules"
}

fn playwright_mjs() -> &'static str {
    "D:/autostack/auto-os-config/node_modules/playwright/index.mjs"
}

fn dedupe_store_blocks(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut drops: Vec<(usize, usize)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut i = 0usize;
    while i + 6 < bytes.len() {
        if &bytes[i..i + 6] == b"store " && (i == 0 || bytes[i - 1] == b'\n') {
            let rest = &src[i + 6..];
            let name_end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let name = rest[..name_end].to_string();
            if let Some(rel) = rest[name_end..].find('{') {
                let open = i + 6 + name_end + rel;
                let mut depth = 0i32;
                let mut j = open;
                while j < bytes.len() {
                    match bytes[j] {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if !seen.insert(name) {
                    drops.push((i, j));
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    for (a, b) in drops {
        out.push_str(&src[cursor..a]);
        cursor = b;
    }
    out.push_str(&src[cursor..]);
    out
}

fn mklink_junction(link: &Path, target: &Path) -> Result<(), String> {
    let link_s = link.to_string_lossy().replace('/', "\\");
    let target_s = target.to_string_lossy().replace('/', "\\");
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J", &link_s, &target_s])
        .output()
        .map_err(|e| format!("mklink spawn: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn build_site(profile: &str, app: &str, units: &[&str], title: &str) -> Result<PathBuf, String> {
    let root = examples().join(app);
    let mut joined = String::new();
    for rel in units {
        let src = std::fs::read_to_string(root.join(rel))
            .map_err(|e| format!("{app}/{rel}: {e}"))?;
        let prepped = prepare_component_source(&root, &src)
            .map(|p| p.source)
            .unwrap_or(src);
        joined.push_str(&prepped);
        joined.push('\n');
    }
    let merged = dedupe_store_blocks(&joined);
    let (multi, stores) = generate_sfcs_with_lane_product_stores(
        &merged,
        "src/front/app.at",
        "@/a2x_rt.mjs",
        "@/a2x_rt.mjs",
    )
    .map_err(|e| format!("{app}: lane gen failed: {e}"))?;

    let out = artifacts_sites().join(profile).join(app);
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(out.join("components/ui/button")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("components/ui/progress")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("stores")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("lib")).map_err(|e| e.to_string())?;
    std::fs::write(out.join("a2x_rt.mjs"), &multi.runtime_mjs).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("lib/utils.ts"),
        "import { type ClassValue, clsx } from 'clsx'\nimport { twMerge } from 'tailwind-merge'\nexport function cn(...inputs: ClassValue[]) {\n  return twMerge(clsx(inputs))\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let shadcn_root = repo_root().join("crates/auto-ui-tools/assets/shadcn-ui");
    for rel in ["button/Button.vue", "button/index.ts", "progress/Progress.vue", "progress/index.ts"] {
        std::fs::copy(shadcn_root.join(rel), out.join("components/ui").join(rel))
            .map_err(|e| format!("copy shadcn {rel}: {e}"))?;
    }
    for s in &stores {
        std::fs::write(out.join("stores").join(format!("use{}.ts", s.name)), &s.code)
            .map_err(|e| e.to_string())?;
    }
    for w in &multi.widgets {
        let target = if w.name == "App" {
            out.join("App.vue")
        } else {
            out.join("components").join(format!("{}.vue", w.name))
        };
        std::fs::write(target, &w.sfc).map_err(|e| e.to_string())?;
    }
    // External components (e.g. 030-video-player/src/front/file_picker.vue)
    let fp = root.join("src/front/file_picker.vue");
    if fp.is_file() {
        std::fs::copy(&fp, out.join("components/FilePicker.vue")).map_err(|e| e.to_string())?;
        let dst = out.join("ext/src/front/file_picker.vue");
        std::fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::copy(&fp, &dst).map_err(|e| e.to_string())?;
    }

    // Minimal Tailwind + base CSS so `hidden`, `w-full`, `h-2`, flex layouts and progress bars have real boxes.
    std::fs::write(
        out.join("tailwind.config.cjs"),
        "module.exports = { content: ['./App.vue', './components/**/*.vue', './index.html'], theme: { extend: {} }, plugins: [] }\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("postcss.config.cjs"),
        "module.exports = { plugins: { tailwindcss: {}, autoprefixer: {} } }\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("index.css"),
        "@tailwind base;\n@tailwind components;\n@tailwind utilities;\n:root { --background: 0 0% 100%; --foreground: 240 10% 4%; --primary: 258 90% 66%; --secondary: 240 5% 96%; }\n.dark { --background: 240 10% 4%; --foreground: 0 0% 98%; --primary: 255 92% 76%; --secondary: 240 6% 13%; }\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("index.html"),
        format!("<!doctype html>\n<html lang=\"en\">\n  <head><meta charset=\"utf-8\" /><title>{title}</title></head>\n  <body><div id=\"app\"></div><script type=\"module\" src=\"/main.js\"></script></body>\n</html>\n"),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("main.js"),
        "import './index.css'\nimport { createApp } from 'vue'\nimport App from './App.vue'\ncreateApp(App).mount('#app')\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("vite.config.js"),
        "import { defineConfig } from 'vite'\nimport vue from '@vitejs/plugin-vue'\nimport { fileURLToPath, URL } from 'node:url'\nexport default defineConfig({ plugins: [vue()], resolve: { alias: { '@': fileURLToPath(new URL('./', import.meta.url)), vue: 'vue/dist/vue.esm-bundler.js' } } })\n",
    )
    .map_err(|e| e.to_string())?;

    let nm = out.join("node_modules");
    if !nm.exists() {
        mklink_junction(&nm, Path::new(node_modules_dir()))?;
    }
    Ok(out)
}

fn run_vite_build(site_dir: &Path) -> Result<(), String> {
    let node = std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into());
    let build = Command::new(&node)
        .args(["node_modules/vite/bin/vite.js", "build"])
        .current_dir(site_dir)
        .output()
        .map_err(|e| format!("vite spawn: {e}"))?;
    if build.status.success() {
        Ok(())
    } else {
        Err(format!(
            "vite build failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr)
        ))
    }
}

fn write_wav(path: &Path, freq: f64, dur_s: f64) {
    let sr: u32 = 8000;
    let n = (sr as f64 * dur_s) as u32;
    let mut pcm = Vec::with_capacity((n * 2) as usize);
    for i in 0..n {
        let t = i as f64 / sr as f64;
        let sample = (12000.0 * (2.0 * std::f64::consts::PI * freq * t).sin()) as i16;
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    let data_len = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&pcm);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, wav).unwrap();
}

const VERIFY_020_MJS: &str = r#"import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'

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
const mediaState = () => page.locator('video').first().evaluate(el => ({
  src: el.currentSrc || el.src,
  paused: el.paused,
  currentTime: el.currentTime,
  duration: Number.isFinite(el.duration) ? el.duration : -1,
  volume: el.volume,
  muted: el.muted,
  ended: el.ended,
}))

await page.goto(`http://127.0.0.1:${port}`, { waitUntil: 'networkidle' })
await page.waitForTimeout(500)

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

await browser.close(); server.close()
console.log(`RESULT ${JSON.stringify({ failures })}`)
process.exit(failures === 0 ? 0 : 1)
"#;

const VERIFY_030_MJS: &str = r#"import http from 'node:http'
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

await page.goto(`http://127.0.0.1:${port}`, { waitUntil: 'networkidle' })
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
"#;

#[test]
fn p116_build_a2vue_sites() {
    let specs = [
        (
            "020-music-player",
            vec![
                "src/front/app.at",
                "src/front/controls.at",
                "src/front/nav_sidebar.at",
                "src/front/queue_drawer.at",
                "src/front/stage.at",
                "src/front/tracklist.at",
                "src/front/viewport.at",
                "src/front/player_store.at",
            ],
            "Music Player",
        ),
        (
            "030-video-player",
            vec![
                "src/front/app.at",
                "src/front/controls.at",
                "src/front/playlist.at",
                "src/front/viewport.at",
                "src/front/player_store.at",
            ],
            "Video Player",
        ),
    ];

    for (app, units, title) in specs {
        let site = build_site("build", app, &units, title).expect("build_site");
        run_vite_build(&site).unwrap_or_else(|e| panic!("{app}: {e}"));
        assert!(site.join("dist/index.html").is_file(), "{app}: dist/index.html produced");
        println!("A2VUE_SITE {app}: vite build OK at {}", site.display());
    }
}

#[test]
#[ignore = "浏览器门：需要 Chrome + Playwright + proxy"]
fn p116_a2vue_browser_e2e() {
    if std::env::var("AUTO_UI_ACE_WEB_E2E").ok().as_deref() != Some("1") {
        eprintln!("not scheduled (set AUTO_UI_ACE_WEB_E2E=1; browser tier)");
        return;
    }
    let audio_root = artifacts_root().join("audio-media-root");
    let _ = std::fs::remove_dir_all(&audio_root);
    write_wav(&audio_root.join("01-alpha-tone.wav"), 440.0, 3.0);
    write_wav(&audio_root.join("02-beta-tone.wav"), 660.0, 3.0);
    write_wav(&audio_root.join("03-short-chime.wav"), 523.25, 0.4);
    write_wav(&audio_root.join("nested/04-nested-tone.wav"), 587.33, 3.0);

    let video_root = artifacts_root().join("video-media-root");
    let _ = std::fs::remove_dir_all(&video_root);
    std::fs::create_dir_all(video_root.join("nested")).unwrap();
    let sample_mp4 = Path::new(r"E:\Video\caelestia.mp4");
    assert!(sample_mp4.is_file(), "expected E:\\Video\\caelestia.mp4 fixture on disk");
    let nested_mp4 = video_root.join("nested/caelestia.mp4");
    std::fs::copy(sample_mp4, &nested_mp4).expect("copy caelestia.mp4 into video-media-root");
    std::fs::write(video_root.join("z-broken.mp4"), b"NOT_A_VALID_MP4").unwrap();

    let proxy = start(BackProxyConfig {
        lazy_sessions: false,
        port: 0,
        sessions: Vec::new(),
        native_media: vec![
            NativeMediaApp {
                app_id: "020-music-player".to_string(),
                media_root: Some(audio_root.to_string_lossy().into_owned()),
            },
            NativeMediaApp {
                app_id: "030-video-player".to_string(),
                media_root: Some(video_root.to_string_lossy().into_owned()),
            },
        ],
        native_photos: Vec::new(),
    })
    .expect("start back_proxy for 020 and 030");

    let site_020 = build_site(
        "e2e",
        "020-music-player",
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/nav_sidebar.at",
            "src/front/queue_drawer.at",
            "src/front/stage.at",
            "src/front/tracklist.at",
            "src/front/viewport.at",
            "src/front/player_store.at",
        ],
        "Music Player",
    )
    .expect("build 020");
    run_vite_build(&site_020).expect("vite 020");
    std::fs::write(site_020.join("verify_020.mjs"), VERIFY_020_MJS).unwrap();

    let site_030 = build_site(
        "e2e",
        "030-video-player",
        &[
            "src/front/app.at",
            "src/front/controls.at",
            "src/front/playlist.at",
            "src/front/viewport.at",
            "src/front/player_store.at",
        ],
        "Video Player",
    )
    .expect("build 030");
    run_vite_build(&site_030).expect("vite 030");
    std::fs::write(site_030.join("verify_030.mjs"), VERIFY_030_MJS).unwrap();

    let node = std::env::var("A2TS_NODE").unwrap_or_else(|_| "node".into());
    for (label, dir, script) in [
        ("020-music-player", &site_020, "verify_020.mjs"),
        ("030-video-player", &site_030, "verify_030.mjs"),
    ] {
        let out = Command::new(&node)
            .arg(script)
            .current_dir(dir)
            .env("P116_PROXY_PORT", proxy.port.to_string())
            .env("P116_PLAYWRIGHT", playwright_mjs())
            .env("P116_LOCAL_VIDEO", &nested_mp4)
            .output()
            .unwrap_or_else(|e| panic!("spawn {script}: {e}"));
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        println!("=== {label} ===\n{stdout}");
        if !stderr.trim().is_empty() {
            println!("=== {label} stderr ===\n{stderr}");
        }
        assert!(
            out.status.success() && stdout.contains("RESULT {\"failures\":0}"),
            "{label} browser verification failed"
        );
    }
}
