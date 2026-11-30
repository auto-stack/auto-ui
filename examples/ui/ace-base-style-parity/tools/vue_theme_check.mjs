// PLAN-132 V-02: first-frame theme in a real browser.
// usage: node vue_theme_check.mjs <distDir> <light|dark|system> [route]
// Prints JSON: html class, resolved mode, color-scheme, the --primary the page
// starts with, and (for system) the --primary after the OS preference flips.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const [dist, mode, route = '/'] = process.argv.slice(2);
const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..', '..', '..', '..');
let pw = null;
for (const candidate of [process.env.PARITY_PLAYWRIGHT, path.resolve(repoRoot, '..', 'auto-lang', 'packages', 'auto-forge-ui', 'node_modules', 'playwright', 'index.mjs')].filter(Boolean)) {
  try { pw = await import(pathToFileURL(candidate).href); break; } catch { /* next */ }
}
if (!pw) { console.error('playwright not found: set PARITY_PLAYWRIGHT'); process.exit(2); }

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' };
const server = http.createServer((req, res) => {
  const rel = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  let file = path.join(dist, rel);
  if (!fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    if (path.extname(rel)) { res.writeHead(404); res.end(); return; }
    file = path.join(dist, 'index.html');
  }
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
let browser = null;
for (const channel of ['msedge', 'chrome', undefined]) {
  try { browser = await pw.chromium.launch({ headless: true, channel }); break; } catch { /* next */ }
}
const read = (page) => page.evaluate(() => ({
  htmlClass: document.documentElement.className,
  mode: window.__AUTO_UI_THEME__,
  colorScheme: document.documentElement.style.colorScheme,
  primary: getComputedStyle(document.documentElement).getPropertyValue('--primary').trim(),
  bodyBg: getComputedStyle(document.body).backgroundColor,
}));
const out = { mode, route, browser: browser.version() };
for (const scheme of mode === 'system' ? ['light', 'dark'] : [mode]) {
  const context = await browser.newContext({ viewport: { width: 1600, height: 1100 }, deviceScaleFactor: 1, colorScheme: scheme });
  const page = await context.newPage();
  await page.addInitScript(() => {
    window.__firstFrame = null;
    document.addEventListener('DOMContentLoaded', () => {
      window.__firstFrame = {
        mode: window.__AUTO_UI_THEME__,
        primary: getComputedStyle(document.documentElement).getPropertyValue('--primary').trim(),
      };
    });
  });
  await page.goto(`http://127.0.0.1:${server.address().port}${route}`, { waitUntil: 'load' });
  await page.waitForTimeout(500);
  out[`os_${scheme}`] = { ...(await read(page)), firstFrame: await page.evaluate(() => window.__firstFrame) };
  if (mode === 'system' && scheme === 'light') {
    // flip the OS preference while the page is open: the bootstrap must recompute
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.waitForFunction(() => window.__AUTO_UI_THEME__ === 'dark', null, { timeout: 3000 });
    await page.waitForTimeout(200);
    out.os_flip_to_dark = await read(page);
    await page.emulateMedia({ colorScheme: 'light' });
    await page.waitForFunction(() => window.__AUTO_UI_THEME__ === 'light', null, { timeout: 3000 });
    out.os_flip_back_to_light = await read(page);
  }
  await context.close();
}
await browser.close();
server.close();
console.log(JSON.stringify(out, null, 1));
