// PLAN-132: local screenshots of the Vue interaction states, driven by real input.
// usage: node vue_states.mjs <distDir> <outDir> <light|dark>
//
// For each sample the page receives a real pointer hover, a real pointer press
// and a real keyboard Tab (the only way to obtain :focus-visible). No state
// class is added by hand. Every state writes a cropped PNG and the computed
// style that carries the state (background, text, border, outline, shadow).
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const [dist, outDir, scheme] = process.argv.slice(2);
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
for (const channel of ['msedge', 'chrome', undefined]) {
  try { browser = await pw.chromium.launch({ headless: true, channel }); break; } catch { /* next */ }
}
const context = await browser.newContext({ viewport: { width: 1600, height: 1100 }, deviceScaleFactor: 2, colorScheme: scheme });
const page = await context.newPage();
await page.goto(`http://127.0.0.1:${port}/`, { waitUntil: 'networkidle' });
await page.waitForTimeout(600);
await page.evaluate(() => document.fonts.ready);

// Samples that own an interaction state on the demo root page.
const SAMPLES = [
  ['b-primary', 'button'], ['b-outline', 'button'], ['b-ghost', 'button'], ['b-link', 'button'],
  ['b-disabled', 'button'], ['f-input', 'input'], ['f-checkbox', 'checkbox'], ['f-slider', 'slider'],
];

const style = (el) => {
  const s = getComputedStyle(el);
  return {
    background: s.backgroundColor, color: s.color, borderColor: s.borderTopColor,
    borderWidth: s.borderTopWidth, outline: `${s.outlineStyle} ${s.outlineWidth} ${s.outlineColor}`,
    outlineOffset: s.outlineOffset, shadow: s.boxShadow, opacity: s.opacity,
  };
};

async function shoot(id, state, el) {
  const file = path.join(outDir, `vue-${id}-${state}-${scheme}.png`);
  const box = await el.boundingBox();
  await page.screenshot({ path: file, clip: { x: Math.max(0, box.x - 12), y: Math.max(0, box.y - 12), width: box.width + 24, height: box.height + 24 } });
  return { file, style: await el.evaluate(style) };
}

const report = { scheme, browser: browser.version(), samples: {} };
for (const [id, kind] of SAMPLES) {
  const selector = kind === 'checkbox' ? `#${id}, input#${id}` : `#${id}`;
  const el = page.locator(selector).first();
  if (await el.count() === 0) { report.samples[id] = { missing: true }; continue; }
  await el.scrollIntoViewIfNeeded();
  const box = await el.boundingBox();
  const cx = box.x + box.width / 2, cy = box.y + box.height / 2;
  const entry = {};
  // rest: pointer parked away from every sample
  await page.mouse.move(5, 5);
  await page.waitForTimeout(250);
  entry.rest = await shoot(id, 'rest', el);
  // hover: a real pointer move onto the element
  await page.mouse.move(cx, cy, { steps: 4 });
  await page.waitForTimeout(250);
  entry.hover = await shoot(id, 'hover', el);
  // press: the pointer button is held down on the element
  await page.mouse.down();
  await page.waitForTimeout(150);
  entry.press = await shoot(id, 'press', el);
  await page.mouse.up();
  // focus ring: Tab until the element itself is focused by the keyboard
  await page.evaluate(() => document.activeElement && document.activeElement.blur());
  await page.mouse.move(5, 5);
  let focused = false;
  for (let i = 0; i < 80 && !focused; i++) {
    await page.keyboard.press('Tab');
    focused = await el.evaluate(node => node === document.activeElement);
  }
  entry.focus = focused ? await shoot(id, 'focus', el) : { missing: true, reason: 'not reached by Tab' };
  report.samples[id] = entry;
}
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, `vue-states-${scheme}.json`), JSON.stringify(report, null, 1));
// One line per sample and state so the run can be checked at a glance.
for (const [id, entry] of Object.entries(report.samples)) {
  for (const state of ['rest', 'hover', 'press', 'focus']) {
    const s = entry[state];
    console.log(`${scheme} ${id} ${state}: ${s.style ? `bg=${s.style.background} color=${s.style.color} border=${s.style.borderColor} outline=${s.style.outline} shadow=${s.style.shadow}` : 'MISSING'}`);
  }
}
await browser.close();
server.close();
