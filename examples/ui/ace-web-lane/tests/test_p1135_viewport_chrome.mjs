// PLAN-1135（T-03 S4 / AC-02）：**真实 CollectionView** 的窗口化页面在真实 Chromium 里运行。
//
// 输入：`spec.json` { "dir": "<目录，含 component.sfc>", "count": 100 }
//
// 页面是一个最小宿主：挂 `CollectionView (itemCount: count, itemOffset: 0, …)`，收到
// `rangeRequested` 就恰好装载被请求的区间，并把请求原样显示在 `#got`。
//
// 判据（全部通过才打印 `P1135_CHROME_OK`）：
//   ① 挂载无 page error、无功能性 console error；
//   ② **占位卡**：占位卡 + 真卡片 == count（滚动高度就是整页长度）；
//   ③ **rangeRequested**：首屏请求从 0 起、不超出 count，真卡片数 == 请求长度；
//   ④ **换列一致**：窗口缩到 500 px（一列）与放回 1400 px（三列）时，网格的实际
//      列数（`gridTemplateColumns`）与请求区间一致（可见行数 × 列数 + 余量）；
//   ⑤ **键盘越窗**：焦点在首项时按 End，请求落到页尾，装载后焦点落在最后一项。
//
// 用法：node test_p1135_viewport_chrome.mjs <spec.json>
import fs from 'fs';
import path from 'path';
import http from 'http';
import { pathToFileURL } from 'url';

const COMPILER_CANDIDATES = [
  'd:/autostack/auto-lang/packages/auto-forge-ui/node_modules/@vue/compiler-sfc/dist/compiler-sfc.cjs.js',
  'd:/autostack/auto-os-config/node_modules/@vue/compiler-sfc/dist/compiler-sfc.cjs.js',
  'd:/autostack/auto-down/autodown/node_modules/@vue/compiler-sfc/dist/compiler-sfc.cjs.js',
];
const VUE_CANDIDATES = [
  'd:/autostack/auto-lang/packages/auto-forge-ui/node_modules/vue/dist/vue.esm-browser.js',
  'd:/autostack/auto-os-config/node_modules/vue/dist/vue.esm-browser.js',
  'd:/autostack/auto-down/autodown/node_modules/vue/dist/vue.esm-browser.js',
];
const PLAYWRIGHT_CANDIDATES = [
  'd:/autostack/auto-lang/packages/auto-forge-ui/node_modules/playwright/index.mjs',
  'd:/autostack/auto-os-config/node_modules/playwright/index.mjs',
  'd:/autostack/auto-down/autodown/node_modules/playwright/index.mjs',
  'playwright',
];
const ESBUILD_CANDIDATES = [
  'd:/autostack/auto-lang/packages/auto-forge-ui/node_modules/esbuild/lib/main.js',
  'd:/autostack/auto-os-config/node_modules/esbuild/lib/main.js',
  'd:/autostack/auto-down/autodown/node_modules/esbuild/lib/main.js',
];

function firstExisting(candidates) {
  for (const c of candidates) {
    if ((c.includes(':') || c.startsWith('/')) && fs.existsSync(c)) return c;
  }
  return candidates[candidates.length - 1];
}

async function resolvePlaywright() {
  for (const p of PLAYWRIGHT_CANDIDATES) {
    try {
      const target = p.includes(':') || p.startsWith('/') ? pathToFileURL(p).href : p;
      const mod = await import(target);
      return mod.chromium;
    } catch (_) {}
  }
  throw new Error('Playwright not found in standard node_modules locations.');
}

const PROBE = () => {
  const scroll = document.querySelector('#pane');
  const grid = scroll?.querySelector('.grid') ?? scroll?.firstElementChild ?? null;
  const template = grid ? getComputedStyle(grid).gridTemplateColumns : '';
  return {
    // The host shows the range request it answered.
    got: document.querySelector('#got')?.textContent ?? '',
    placeholders: document.querySelectorAll('.p1135-placeholder').length,
    cards: document.querySelectorAll('button[id^="card-"]').length,
    columns: template ? template.split(' ').length : 0,
    scrollTop: scroll ? scroll.scrollTop : -1,
    scrollHeight: scroll ? scroll.scrollHeight : -1,
    clientHeight: scroll ? scroll.clientHeight : -1,
    focused: document.activeElement?.id ?? '',
    focusText: document.querySelector('#focus')?.textContent ?? '',
    keys: globalThis.__p1135Keys ?? [],
    focusLog: globalThis.__p1135Focus ?? [],
    // The range the host last delivered to the windowed widget.
    vp: document.querySelector('#vp')?.textContent ?? '',
    hasEnd: typeof globalThis.__p1135EndHandler,
  };
};


async function main() {
  const specPath = process.argv[2];
  if (!specPath || !fs.existsSync(specPath)) {
    console.error('usage: node test_p1135_viewport_chrome.mjs <spec.json>');
    process.exit(2);
  }
  const spec = JSON.parse(fs.readFileSync(specPath, 'utf8'));
  const dir = spec.dir;
  const count = Number(spec.count ?? 100);
  if (!dir || !fs.existsSync(path.join(dir, 'component.sfc'))) {
    console.error(`missing component.sfc in ${dir}`);
    process.exit(2);
  }
  const compiler = await import(pathToFileURL(firstExisting(COMPILER_CANDIDATES)).href);
  const { parse, compileScript } = compiler.default ?? compiler;
  const vueSource = fs.readFileSync(firstExisting(VUE_CANDIDATES));
  const esbuild = (await import(pathToFileURL(firstExisting(ESBUILD_CANDIDATES)).href)).default ?? {};
  const source = fs.readFileSync(path.join(dir, 'component.sfc'), 'utf8');
  const { descriptor, errors } = parse(source, { filename: 'component.sfc' });
  if (errors && errors.length) {
    console.error(`SFC parse errors: ${JSON.stringify(errors)}`);
    process.exit(1);
  }
  const compiled = compileScript(descriptor, { id: 'p1135-viewport', inlineTemplate: true });
  const js = esbuild.transformSync(compiled.content, { loader: 'ts', format: 'esm' }).code
    .replace(/from ["']vue["']/g, 'from "/vue.js"')
    .replace(/from ["']@\/lib\/file-browser["']/g, 'from "/file-browser.js"');
  fs.writeFileSync(path.join(dir, 'component.mjs'), js);
  fs.writeFileSync(path.join(dir, 'file-browser.js'),
    'export async function fetchFileBackend() { throw new Error("the viewport page makes no backend request"); }\n');
  // The stand-in uses a handful of Tailwind utilities for its layout. Their
  // definitions are written out here (same values and breakpoints as Tailwind:
  // sm 640 px, lg 1024 px) so the grid lays out and the scroll container scrolls.
  const CSS = `
.h-screen { height: 100vh; } .w-full { width: 100%; } .h-24 { height: 96px; }
.flex { display: flex; } .flex-col { flex-direction: column; } .flex-1 { flex: 1 1 0%; }
.min-h-0 { min-height: 0; } .overflow-auto { overflow: auto; } .p-2 { padding: 8px; } .gap-1 { gap: 4px; }
.grid { display: grid; } .grid-cols-1 { grid-template-columns: repeat(1, minmax(0, 1fr)); }
@media (min-width: 640px) { .sm\\:grid-cols-2 { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
@media (min-width: 1024px) { .lg\\:grid-cols-3 { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
`;
  fs.writeFileSync(path.join(dir, 'index.html'), `<!DOCTYPE html>
<html><head><style>html,body,#app{height:100%;margin:0}${CSS}</style></head><body>
<div id="app"></div>
<script type="module">
  import { createApp } from '/vue.js';
  import App from '/component.mjs';
  createApp(App).mount('#app');
</script>
</body></html>
`);
  const tailwindNeeded = /class="/.test(source);
  const server = http.createServer((req, res) => {
    const name = (req.url || '/').split('?')[0];
    if (name === '/vue.js') {
      res.writeHead(200, { 'Content-Type': 'text/javascript' });
      res.end(vueSource);
      return;
    }
    const file = path.join(dir, name === '/' ? 'index.html' : name);
    if (!fs.existsSync(file)) {
      res.writeHead(404);
      res.end('missing ' + name);
      return;
    }
    const type = name.endsWith('.mjs') || name.endsWith('.js') ? 'text/javascript' : 'text/html';
    res.writeHead(200, { 'Content-Type': type });
    res.end(fs.readFileSync(file));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const port = server.address().port;

  const chromium = await resolvePlaywright();
  let browser;
  try {
    browser = await chromium.launch({ headless: true });
  } catch (_) {
    browser = await chromium.launch({ headless: true, channel: 'msedge' });
  }
  const report = { steps: [] };
  try {
    const context = await browser.newContext({ viewport: { width: 1400, height: 900 } });
    const page = await context.newPage();
    const pageErrors = [];
    const consoleErrors = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));
    const consoleAll = [];
    const missing = [];
    page.on('response', (response) => { if (response.status() >= 400) missing.push(`${response.status()} ${response.url()}`); });
    page.on('console', (m) => {
      consoleAll.push(`[${m.type()}] ${m.text()}`);
      if (m.type() === 'error') consoleErrors.push(m.text());
    });
    const functional = (texts) => texts.filter((t) => !/Failed to load resource/i.test(t));

    const fail = async (label, detail) => {
      const state = await page.evaluate(PROBE);
      console.error(`${label}: ${detail}\n--- state ---\n${JSON.stringify(state)}\n--- pageerrors ---\n${JSON.stringify(pageErrors)}\n--- console ---\n${JSON.stringify(consoleErrors.slice(0, 10))}`);
      process.exit(1);
    };
    const parseGot = (text) => {
      const at = text.indexOf('{');
      if (at < 0) return null;
      try { return JSON.parse(text.slice(at)); } catch (_) { return null; }
    };
    // The rows a scroll container shows, and the request that must follow from
    // them: every row touching the viewport, times the grid's columns, widened by
    // the 6-item margin and clamped to the page.
    const ROW = 100, LIST_TOP = 8, MARGIN = 6;
    const visibleItems = (state, columns) => {
      const first = Math.max(0, Math.floor((state.scrollTop - LIST_TOP) / ROW));
      const last = Math.ceil((state.scrollTop + state.clientHeight - LIST_TOP) / ROW);
      return { start: first * columns, end: Math.min(count, last * columns) };
    };
    // The contract: what the host delivered matches the grid on screen (same
    // columns, the items of every row touching the viewport), and the window the
    // host application loaded covers it plus the margin.
    const consistent = (state) => {
      const delivered = parseGot(state.vp);
      const request = parseGot(state.got);
      const columns = state.columns;
      if (delivered === null || request === null || columns === 0) return `no delivery (${state.vp}) or no request (${state.got})`;
      const visible = visibleItems(state, columns);
      if (delivered.cols !== columns || delivered.start !== visible.start || delivered.end !== visible.end) {
        return `delivered [${delivered.start},${delivered.end}) x${delivered.cols} but the grid shows x${columns} [${visible.start},${visible.end}) at scroll ${state.scrollTop}`;
      }
      const need = { start: Math.max(0, visible.start - MARGIN), end: Math.min(count, visible.end + MARGIN) };
      if (request.start > need.start || request.end < need.end) {
        return `loaded [${request.start},${request.end}) does not cover [${need.start},${need.end})`;
      }
      if (state.cards !== request.end - request.start || state.placeholders !== count - state.cards) {
        return `cards ${state.cards} / placeholders ${state.placeholders} do not match the loaded [${request.start},${request.end}) of ${count}`;
      }
      return null;
    };
    // Wait for a settled page: no inconsistency and `accept(request)`.
    const settled = async (label, accept, after = () => true) => {
      const deadline = Date.now() + 6000;
      let last = null;
      while (Date.now() < deadline) {
        const state = await page.evaluate(PROBE);
        const request = parseGot(state.got);
        const why = consistent(state) ?? (request !== null && accept(request) && after(state) ? '' : `request ${state.got} not accepted`);
        if (!why) return { state, request };
        last = `${why} (${JSON.stringify(state)})`;
        await page.waitForTimeout(60);
      }
      await fail(label, `did not settle: ${last}`);
    };

    await page.goto(`http://127.0.0.1:${port}/index.html`);
    try {
      await page.waitForSelector('#got', { timeout: 15000 });
    } catch (error) {
      const html = await page.evaluate(() => document.querySelector('#app')?.innerHTML?.slice(0, 1500) ?? '');
      console.error(`the page did not show #got: ${error.message}
--- html ---
${html}
--- pageerrors ---
${JSON.stringify(pageErrors)}
--- console ---
${JSON.stringify(consoleAll.slice(0, 12))}
--- http ---
${JSON.stringify(missing)}`);
      process.exit(1);
    }

    // ② + ③ the first visible range at 1400 px: three columns, request from 0,
    // a placeholder for every position that is not loaded.
    const first = await settled('first range', (p) => p.start === 0, (state) =>
      state.columns === 3 && state.scrollTop === 0 && state.scrollHeight > state.clientHeight);
    report.steps.push({ step: 'first', request: first.request, columns: first.state.columns, placeholders: first.state.placeholders, cards: first.state.cards });

    // ⑤ keyboard beyond the loaded window: End asks for the page tail, the host
    // loads it, focus lands on the last item and the viewport follows it there.
    await page.evaluate(() => {
      globalThis.__p1135Focus = [];
      document.addEventListener('focusin', event => globalThis.__p1135Focus.push(event.target.id), true);
    });
    const firstCard = page.locator('button[id^="card-"]').first();
    await firstCard.focus();
    await firstCard.press('End');
    const tail = await settled('End', (p) => p.end === count, (state) =>
      state.focused === `card-item-${count - 1}` && state.focusLog.includes(`card-item-${count - 1}`) && state.scrollTop > 0);
    report.steps.push({ step: 'end', request: tail.request, focused: tail.state.focused, scrollTop: tail.state.scrollTop, delivered: parseGot(tail.state.vp) });

    // ④ shrink to one column: the delivered range follows the grid's columns.
    await page.setViewportSize({ width: 500, height: 900 });
    const narrow = await settled('narrow', () => true, (state) => state.columns === 1);
    report.steps.push({ step: 'narrow', request: narrow.request, columns: narrow.state.columns, delivered: parseGot(narrow.state.vp), placeholders: narrow.state.placeholders, cards: narrow.state.cards });

    // ④ widen back to three columns, scrolled to the top: the delivered range
    // and the request are those of the three-column grid again.
    await page.setViewportSize({ width: 1400, height: 900 });
    await page.evaluate(() => { document.querySelector('#pane').scrollTop = 0; });
    const wide = await settled('wide', (p) => p.start === 0, (state) =>
      state.columns === 3 && state.scrollTop === 0 && parseGot(state.vp)?.end === parseGot(first.state.vp)?.end);
    if (wide.request.end !== first.request.end) await fail('wide', `request ${JSON.stringify(wide.request)} differs from the first ${JSON.stringify(first.request)}`);
    report.steps.push({ step: 'wide', request: wide.request, columns: wide.state.columns, delivered: parseGot(wide.state.vp), placeholders: wide.state.placeholders, cards: wide.state.cards });

    if (pageErrors.length || functional(consoleErrors).length) {
      console.error(`page errors: ${JSON.stringify(pageErrors)} / console: ${JSON.stringify(functional(consoleErrors))}`);
      process.exit(1);
    }
    await context.close();
    console.log(`P1135_CHROME_OK ${JSON.stringify(report)}`);
  } finally {
    server.close();
    await browser.close();
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
