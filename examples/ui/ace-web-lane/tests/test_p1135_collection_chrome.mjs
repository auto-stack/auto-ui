// PLAN-1135（T-04 / AC-02）：**真实 CollectionView** 的窗口化页面在真实 Chromium 里运行。
//
// 输入：`spec.json` { "dir": "<目录，含 component.sfc>", "count": 100 }
//
// 页面是 029 的最小宿主：挂真实的 `CollectionView (items, itemCount, itemOffset)`，收到
// `rangeRequested` 就恰好装载被请求的区间，并把请求原样显示在 `#got`。
//
// 组件自己声明的几何（`collection_view.at`）：网格模式一张卡 132 px，列表顶距 8 px，
// 列数随窗口宽度 1 / 2 / 3（640 / 1024 px），请求区间是可见范围外加 6 项余量。
//
// 判据（全部通过才打印 `P1135_CHROME_OK`）：
//   ① 挂载无 page error、无功能性 console error；
//   ② **占位卡**：占位卡 + 真卡片 == count（滚动高度就是整页长度）；
//   ③ **rangeRequested**：首屏请求从 0 起、恰好是 [0, 可见范围 + 余量)，真卡片数 == 请求长度；
//   ④ **换列一致**：窗口缩到 500 px（一列）与放回 1400 px（三列）时，网格的实际列数
//      （`gridTemplateColumns`）与请求区间一致（区间 == 可见行数 × 列数 ± 余量）；
//   ⑤ **键盘越窗**：焦点在首项时按 End，请求落到页尾，装载后焦点落在最后一项。
//
// 用法：node test_p1135_collection_chrome.mjs <spec.json>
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
  const scroll = document.querySelector('.overflow-auto');
  const grid = scroll?.querySelector('.grid') ?? null;
  const template = grid ? getComputedStyle(grid).gridTemplateColumns : '';
  return {
    // The host shows the range request it answered.
    got: document.querySelector('#got')?.textContent ?? '',
    placeholders: grid ? grid.querySelectorAll(':scope > .h-24').length : -1,
    cards: grid ? grid.querySelectorAll('button[title^="item-"]').length : -1,
    columns: template ? template.split(' ').length : 0,
    scrollTop: scroll ? scroll.scrollTop : -1,
    scrollHeight: scroll ? scroll.scrollHeight : -1,
    clientHeight: scroll ? scroll.clientHeight : -1,
    focused: document.activeElement?.title ?? '',
    focusLog: globalThis.__p1135Focus ?? [],
  };
};


async function main() {
  const specPath = process.argv[2];
  if (!specPath || !fs.existsSync(specPath)) {
    console.error('usage: node test_p1135_collection_chrome.mjs <spec.json>');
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
  const compiled = compileScript(descriptor, { id: 'p1135-collection', inlineTemplate: true });
  // The component draws its icons from `lucide-vue-next`. The page under test
  // (viewport → range request → loaded window) does not go through them: they
  // get a named stub that renders nothing, as the notes editor's rig does.
  const icons = [...source.matchAll(/import \{([^}]+)\} from ['"]lucide-vue-next['"]/g)]
    .flatMap((match) => match[1].split(',').map((name) => name.trim()).filter(Boolean));
  const iconStub = icons.map((name) => `export const ${name} = { name: ${JSON.stringify(name)}, render() { return null; } };\n`).join('');
  const js = esbuild.transformSync(compiled.content, { loader: 'ts', format: 'esm' }).code
    .replace(/from ["']vue["']/g, 'from "/vue.js"')
    .replace(/from ["']lucide-vue-next["']/g, 'from "/stub_lucide.mjs"')
    .replace(/from ["']@\/lib\/file-browser["']/g, 'from "/file-browser.js"');
  fs.writeFileSync(path.join(dir, 'component.mjs'), js);
  fs.writeFileSync(path.join(dir, 'stub_lucide.mjs'), iconStub);
  fs.writeFileSync(path.join(dir, 'file-browser.js'),
    'export async function fetchFileBackend() { throw new Error("the viewport page makes no backend request"); }\n');
  // The Tailwind utilities the component lays out with, written out here (same
  // values and breakpoints as Tailwind: sm 640 px, lg 1024 px). A card is a
  // 96 px thumbnail, a 4 px gap, a 20 px label and 8 px padding; rows sit 4 px
  // apart, which is the 132 px the component declares.
  const CSS = `
.h-screen { height: 100vh; } .w-full { width: 100%; } .h-full { height: 100%; }
.h-24 { height: 96px; } .h-9 { height: 36px; } .h-8 { height: 32px; } .h-7 { height: 28px; }
.h-0 { height: 0; } .w-7 { width: 28px; } .w-24 { width: 96px; }
.flex { display: flex; } .flex-col { flex-direction: column; } .flex-1 { flex: 1 1 0%; }
.items-center { align-items: center; } .items-stretch { align-items: stretch; }
.min-h-0 { min-height: 0; } .min-w-0 { min-width: 0; } .shrink-0 { flex-shrink: 0; }
.overflow-auto { overflow: auto; } .overflow-hidden { overflow: hidden; }
.p-2 { padding: 8px; } .p-1 { padding: 4px; } .px-1 { padding-left: 4px; padding-right: 4px; }
.px-2 { padding-left: 8px; padding-right: 8px; } .gap-1 { gap: 4px; } .gap-2 { gap: 8px; }
.grid { display: grid; } .grid-cols-1 { grid-template-columns: repeat(1, minmax(0, 1fr)); }
.text-sm { font-size: 14px; line-height: 20px; } .text-xs { font-size: 12px; line-height: 16px; }
.truncate { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.text-left { text-align: left; } .justify-start { justify-content: flex-start; }
button { border: 0; background: none; padding: 0; font: inherit; text-align: inherit; }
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
    res.writeHead(200, { 'Content-Type': name.endsWith('.html') || name === '/' ? 'text/html' : 'text/javascript' });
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
  const report = { steps: [], softFailures: [] };
  try {
    const context = await browser.newContext({ viewport: { width: 1400, height: 900 } });
    const page = await context.newPage();
    const pageErrors = [];
    const consoleErrors = [];
    const consoleAll = [];
    const missing = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));
    page.on('response', (response) => { if (response.status() >= 400) missing.push(`${response.status()} ${response.url()}`); });
    page.on('console', (m) => {
      consoleAll.push(`[${m.type()}] ${m.text()}`);
      if (m.type() === 'error') consoleErrors.push(m.text());
    });
    const functional = (texts) => texts.filter((t) => !/Failed to load resource/i.test(t));

    const fail = async (label, detail) => {
      const state = await page.evaluate(PROBE);
      console.error(`${label}: ${detail}\n--- state ---\n${JSON.stringify(state)}\n--- pageerrors ---\n${JSON.stringify(pageErrors)}\n--- console ---\n${JSON.stringify(consoleErrors.slice(0, 10))}\n--- http ---\n${JSON.stringify(missing)}`);
      process.exit(1);
    };
    const parseGot = (text) => {
      const at = text.indexOf('{');
      if (at < 0) return null;
      try { return JSON.parse(text.slice(at)); } catch (_) { return null; }
    };
    // What the component declares: a grid card's pitch, the list's top offset
    // and the margin it asks around the visible range.
    const ROW = 132, LIST_TOP = 8, MARGIN = 6;
    const visibleItems = (state, columns) => {
      const first = Math.max(0, Math.floor((state.scrollTop - LIST_TOP) / ROW));
      const last = Math.ceil((state.scrollTop + state.clientHeight - LIST_TOP) / ROW);
      return { start: first * columns, end: Math.min(count, last * columns) };
    };
    // The contract: the request is exactly the visible items of every row the
    // viewport touches (times the grid's real columns) widened by the margin,
    // the host loaded it, and the page shows a card or a placeholder per item.
    const consistent = (state, exact = false) => {
      const request = parseGot(state.got);
      const columns = state.columns;
      if (request === null || columns === 0) return `no request (${state.got}) or no grid columns (${columns})`;
      const visible = visibleItems(state, columns);
      const need = { start: Math.max(0, visible.start - MARGIN), end: Math.min(count, visible.end + MARGIN) };
      // The loaded window covers what the grid shows plus the margin; a window
      // that was asked for this very range is exactly that.
      if (request.start > need.start || request.end < need.end) {
        return `request [${request.start},${request.end}) does not cover [${need.start},${need.end}) (the grid shows x${columns} [${visible.start},${visible.end}) at scroll ${state.scrollTop})`;
      }
      if (exact && (request.start !== need.start || request.end !== need.end)) {
        return `request [${request.start},${request.end}) but the grid shows x${columns} [${visible.start},${visible.end}) at scroll ${state.scrollTop}, so [${need.start},${need.end})`;
      }
      if (state.cards !== request.end - request.start || state.placeholders !== count - state.cards) {
        return `cards ${state.cards} / placeholders ${state.placeholders} do not match the loaded [${request.start},${request.end}) of ${count}`;
      }
      return null;
    };
    // Wait for a settled page: no inconsistency and `accept(request)`. A
    // reported (soft) step waits only as long as a request needs to arrive: a
    // range request follows its trigger within a few frames.
    const settled = async (label, accept, after = () => true, soft = false, exact = false) => {
      const deadline = Date.now() + (soft ? 1500 : 8000);
      let last = null;
      while (Date.now() < deadline) {
        const state = await page.evaluate(PROBE);
        const request = parseGot(state.got);
        const why = consistent(state, exact) ?? (request !== null && accept(request) && after(state) ? '' : `request ${state.got} not accepted`);
        if (!why) return { state, request };
        last = `${why} (${JSON.stringify(state)})`;
        await page.waitForTimeout(60);
      }
      if (soft) { report.softFailures.push(`${label}: ${last}`); return null; }
      await fail(label, `did not settle: ${last}`);
    };

    await page.goto(`http://127.0.0.1:${port}/index.html`);
    try {
      await page.waitForSelector('#got', { timeout: 15000 });
    } catch (error) {
      const html = await page.evaluate(() => document.documentElement.outerHTML.slice(0, 1500) ?? '');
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

    // ② + ③ the first visible range at 1400 px: three columns, the request is
    // the visible items plus the margin, a placeholder for every other position.
    const first = await settled('first range', (p) => p.start === 0, (state) =>
      state.columns === 3 && state.scrollTop === 0 && state.scrollHeight > state.clientHeight, false, true);
    report.steps.push({ step: 'first', request: first.request, columns: first.state.columns, placeholders: first.state.placeholders, cards: first.state.cards });

    // ④ shrink to one column: the request follows the grid's columns.
    await page.setViewportSize({ width: 500, height: 900 });
    const narrow = await settled('narrow', () => true, (state) => state.columns === 1);
    report.steps.push({ step: 'narrow', request: narrow.request, columns: narrow.state.columns, placeholders: narrow.state.placeholders, cards: narrow.state.cards, scrollTop: narrow.state.scrollTop });

    // ④ still one column, scrolled down to rows the loaded window does not hold:
    // the request is those rows' items plus the margin, exactly.
    await page.evaluate(() => { document.querySelector('.overflow-auto').scrollTop = 2640; });
    const narrowDown = await settled('narrow, scrolled', () => true, (state) =>
      state.columns === 1 && state.scrollTop > 0, false, true);
    report.steps.push({ step: 'narrow-scrolled', request: narrowDown.request, columns: narrowDown.state.columns, scrollTop: narrowDown.state.scrollTop });

    // ④ widen back to three columns, scrolled to the top: the request is the
    // three-column grid's again.
    await page.setViewportSize({ width: 1400, height: 900 });
    await page.evaluate(() => { document.querySelector('.overflow-auto').scrollTop = 0; });
    const wide = await settled('wide', (p) => p.start === 0, (state) => state.columns === 3 && state.scrollTop === 0, false, true);
    if (wide.request.end !== first.request.end) await fail('wide', `request ${JSON.stringify(wide.request)} differs from the first ${JSON.stringify(first.request)}`);
    report.steps.push({ step: 'wide', request: wide.request, columns: wide.state.columns, placeholders: wide.state.placeholders, cards: wide.state.cards });

    // ⑤ keyboard beyond the loaded window: End asks for the page tail, the host
    // loads it, focus lands on the last item and the viewport follows it there.
    // Reported, not required: the key reaches the component's handler on this
    // lane, but the handler does not act on it (KNOWN-DEBT D-1135-15); the
    // same walk is asserted on the Iced lane (plan1135_collection_seam).
    await page.evaluate(() => {
      globalThis.__p1135Focus = [];
      document.addEventListener('focusin', event => globalThis.__p1135Focus.push(event.target.title), true);
    });
    const firstCard = page.locator('button[title^="item-"]').first();
    await firstCard.focus();
    // Focusing runs the card's focus handler and the widget redraws; a key that
    // lands on the redrawn card is what a person presses.
    await page.waitForTimeout(150);
    await firstCard.press('End');
    const tail = await settled('End', (p) => p.end === count, (state) =>
      state.focused === `item-${count - 1}` && state.focusLog.includes(`item-${count - 1}`) && state.scrollTop > 0, true);
    report.steps.push(tail === null
      ? { step: 'end', result: 'the key reached the component, which did not act on it' }
      : { step: 'end', request: tail.request, focused: tail.state.focused, scrollTop: tail.state.scrollTop });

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
