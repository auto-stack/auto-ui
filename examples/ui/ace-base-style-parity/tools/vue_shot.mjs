// PLAN-132 scratch: screenshot a built Vue dist with Playwright.
// usage: node vue_shot.mjs <distDir> <outPng> <route> <light|dark>
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const [dist, out, route, scheme] = process.argv.slice(2);
// Playwright source: $PARITY_PLAYWRIGHT, else the sibling auto-lang checkout's auto-forge-ui.
const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..', '..', '..', '..');
const candidates = [process.env.PARITY_PLAYWRIGHT, path.resolve(repoRoot, '..', 'auto-lang', 'packages', 'auto-forge-ui', 'node_modules', 'playwright', 'index.mjs')].filter(Boolean);
let pw = null;
for (const candidate of candidates) {
  try { pw = await import(pathToFileURL(candidate).href); break; } catch { /* next */ }
}
if (!pw) { console.error('playwright not found: set PARITY_PLAYWRIGHT to its index.mjs'); process.exit(2); }
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2', '.ttf': 'font/ttf' };
const server = http.createServer((req, res) => {
  let rel = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  let file = path.join(dist, rel);
  if (!fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    if (path.extname(rel)) { res.writeHead(404); res.end(); return; }
    file = path.join(dist, 'index.html');
  }
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const port = server.address().port;
let browser = null;
const channels = ['msedge', 'chrome', undefined];
for (const channel of channels) {
  try { browser = await pw.chromium.launch({ headless: true, channel }); break; } catch (e) { /* next */ }
}
if (!browser) { console.error('no browser'); process.exit(2); }
const context = await browser.newContext({ viewport: { width: 1600, height: 1100 }, deviceScaleFactor: 2, colorScheme: scheme });
const page = await context.newPage();
const errors = [];
page.on('pageerror', e => errors.push(String(e)));
page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto(`http://127.0.0.1:${port}${route}`, { waitUntil: 'networkidle' });
await page.waitForTimeout(800);
await page.evaluate(() => document.fonts.ready);
await page.screenshot({ path: out });
const info = await page.evaluate(() => ({
  htmlClass: document.documentElement.className,
  htmlTheme: window.__AUTO_UI_THEME__,
  colorScheme: getComputedStyle(document.documentElement).colorScheme,
  bodyBg: getComputedStyle(document.body).backgroundColor,
  bodyColor: getComputedStyle(document.body).color,
  bodyFont: getComputedStyle(document.body).fontFamily,
  scroll: [document.documentElement.scrollWidth, document.documentElement.scrollHeight],
  route: location.pathname,
  interLoaded: [400, 500, 600].map(w => document.fonts.check(`${w} 16px Inter`)),
  faces: [...document.fonts].map(f => `${f.family}:${f.weight}:${f.status}`).join(','),
  h1Font: (() => { const h = document.querySelector('h1'); return h ? getComputedStyle(h).fontFamily.slice(0, 40) : null; })(),
}));
console.log(JSON.stringify({ out, route, scheme, browser: browser.version(), ...info, errors }, null, 1));
await browser.close();
server.close();
