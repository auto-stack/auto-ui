// PLAN-1156（T-04 / AC-03）：**原 029 整页**（`examples/ui/029-photo-gallery` 生成的受检 SFC）
// 在真实 Chromium 里运行，向受检 back proxy 的真实回环取窗口。
//
// 输入：`spec.json` { "dir": "<目录，含 component.sfc>", "count": 70,
//                    "back": "<受检 back proxy 的应用基址，如 http://127.0.0.1:PORT/apps/checked-desktop>",
//                    "page": 50 }
//
// 页面就是原页：没有替身、没有最小宿主。样式由 Tailwind 按这份 SFC 生成；图标是具名空桩
// （与 1135 的夹具同一做法）。后端走 `@/lib/file-browser` 的那一个注入口，请求打到本服务器的
// 同源路径，再由这里转给 spec 给的 back proxy（JSON 请求会触发预检，代理不答预检）；页面自己的
// 相对请求（扫描、缩略图）同样转给这个代理。
//
// 网格自己声明的几何（`collection_view.at`）：一张卡 132 px，列表顶距 8 px，列数随窗口宽度
// 1 / 2 / 3（640 / 1024 px），请求区间是可见范围外加 6 项余量。
//
// 判据（全部通过才打印 `P1156_CHROME_OK`）：
//   ① 页面自己启动（`OpenGallery` 定时器），无 page error、无功能性 console error；
//   ② 首窗：第一个窗口请求从 0 起、长度 7（页首加余量），应答带总数 70，不是整页；
//   ③ 网格的首个区间请求恰为它显示的范围加余量（按上面的几何算），屏幕上的卡片数等于请求长度；
//   ④ 状态栏显示「70 项内容 · 后端窗口」；
//   ⑤ 一列时滚到未载入的行：请求恰为那一屏的范围加余量，窗口随之移动；
//   ⑤b 窗口读取失败：同一窗口最多发 3 次，然后显示失败；再次滚动即恢复；
//   ⑤c 失败后页面自己的状态行写明「窗口读取失败」；
//   ⑥ 点第一张卡片：页面记下选择，「查看大图」变为可用；点它进入查看器（门槛，不是软步骤）；
//   ⑦ （报告项）键盘 End：D-1135-15 的已知状态，不作门槛。
//
// 用法：node test_p1156_gallery_chrome.mjs <spec.json>
import fs from 'fs';
import path from 'path';
import http from 'http';
import { pathToFileURL } from 'url';
import { execFileSync } from 'child_process';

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
const TAILWIND_CANDIDATES = [
  'd:/autostack/auto-os-config/node_modules/tailwindcss/lib/cli.js',
  'd:/autostack/auto-lang/packages/auto-forge-ui/node_modules/tailwindcss/lib/cli.js',
];

function firstExisting(candidates) {
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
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

// The grid's declared geometry: a card's pitch, the list's top offset, the margin.
const ROW = 132, LIST_TOP = 8, MARGIN = 6;

// What the page shows. The cards of the real grid are buttons whose title is
// the photo's id.
const PROBE = () => {
  const scroll = document.querySelector('.overflow-auto');
  const grid = scroll?.querySelector('.grid') ?? null;
  const template = grid ? getComputedStyle(grid).gridTemplateColumns : '';
  const cards = grid ? [...grid.querySelectorAll('button[title]')].filter((b) => /^[0-9a-f]{64}$/.test(b.title)) : [];
  const text = document.body.innerText;
  return {
    cards: cards.length,
    firstCard: cards[0]?.title ?? '',
    columns: template ? template.split(' ').length : 0,
    scrollTop: scroll ? scroll.scrollTop : -1,
    scrollHeight: scroll ? scroll.scrollHeight : -1,
    clientHeight: scroll ? scroll.clientHeight : -1,
    status: /(\d+) 项内容 · ([^\n]*)/.exec(text)?.[0] ?? '',
    selected: /已选 (\S+)/.exec(text)?.[1] ?? '',
    viewer: text.includes('返回网格'),
    openDisabled: [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === '查看大图')?.disabled ?? null,
    focused: document.activeElement?.title ?? '',
  };
};

// The range the grid asks for at a scroll position: every row the viewport
// touches (times its real columns), widened by the margin, cut at the page.
const expectedRange = (state, count, pageEnd) => {
  const first = Math.max(0, Math.floor((state.scrollTop - LIST_TOP) / ROW));
  const last = Math.ceil((state.scrollTop + state.clientHeight - LIST_TOP) / ROW);
  return { start: Math.max(0, first * state.columns - MARGIN), end: Math.min(count, pageEnd, last * state.columns + MARGIN) };
};

async function main() {
  const specPath = process.argv[2];
  if (!specPath || !fs.existsSync(specPath)) {
    console.error('usage: node test_p1156_gallery_chrome.mjs <spec.json>');
    process.exit(2);
  }
  const spec = JSON.parse(fs.readFileSync(specPath, 'utf8'));
  const dir = spec.dir;
  const count = Number(spec.count ?? 70);
  // The page's length: the grid never asks past the end of its page.
  const pageEnd = Number(spec.page ?? 50);
  const back = String(spec.back ?? '').replace(/\/$/, '');
  if (!dir || !fs.existsSync(path.join(dir, 'component.sfc'))) {
    console.error(`missing component.sfc in ${dir}`);
    process.exit(2);
  }
  if (!/^http:\/\/127\.0\.0\.1:\d+\/apps\/checked-desktop$/.test(back)) {
    console.error(`spec.back must be the checked back proxy's app base, got ${back}`);
    process.exit(2);
  }
  const app = new URL(back);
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
  const compiled = compileScript(descriptor, { id: 'p1156-gallery', inlineTemplate: true });
  // The page draws its icons from `lucide-vue-next`: they get a named stub
  // that renders nothing, as the 1135 rigs do.
  const icons = [...source.matchAll(/import \{([^}]+)\} from ['"]lucide-vue-next['"]/g)]
    .flatMap((match) => match[1].split(',').map((name) => name.trim()).filter(Boolean));
  const iconStub = icons.map((name) => `export const ${name} = { name: ${JSON.stringify(name)}, render() { return null; } };\n`).join('');
  const js = esbuild.transformSync(compiled.content, { loader: 'ts', format: 'esm' }).code
    .replace(/from ["']vue["']/g, 'from "/vue.js"')
    .replace(/from ["']lucide-vue-next["']/g, 'from "/stub_lucide.mjs"')
    .replace(/from ["']@\/lib\/file-browser["']/g, 'from "/file-browser.js"');
  fs.writeFileSync(path.join(dir, 'component.mjs'), js);
  fs.writeFileSync(path.join(dir, 'stub_lucide.mjs'), iconStub);
  // The page's one entry to its backend: a scoped request goes to the app's
  // base on this server (same-origin), which forwards it to the back proxy.
  fs.writeFileSync(path.join(dir, 'file-browser.js'), [
    `const base = ${JSON.stringify(app.pathname)};`,
    'export async function fetchFileBackend(target, options = {}) {',
    '  return fetch(base + target, options);',
    '}',
    '',
  ].join('\n'));
  // The page's own stylesheet: Tailwind run over this very SFC.
  fs.writeFileSync(path.join(dir, 'tailwind.in.css'), '@tailwind base;\n@tailwind components;\n@tailwind utilities;\n');
  const tailwind = firstExisting(TAILWIND_CANDIDATES);
  if (!fs.existsSync(tailwind)) {
    console.error('Tailwind CLI not found: the page would lay out without its stylesheet');
    process.exit(1);
  }
  execFileSync(process.execPath, [tailwind, '-i', path.join(dir, 'tailwind.in.css'), '-o', path.join(dir, 'tailwind.out.css'),
    '--content', path.join(dir, 'component.sfc'), '--minify'], { stdio: 'ignore' });
  const css = fs.readFileSync(path.join(dir, 'tailwind.out.css'), 'utf8');
  fs.writeFileSync(path.join(dir, 'index.html'), `<!DOCTYPE html>
<html><head><meta charset="utf-8"><style>html,body,#app{height:100%;margin:0}${css}</style></head><body>
<div id="app"></div>
<script type="module">
  import { createApp } from '/vue.js';
  import App from '/component.mjs';
  createApp(App).mount('#app');
</script>
</body></html>
`);
  // A request may already carry the app's base (the backend stub) or not (the
  // page's own relative scan and the thumbnails): both go to the proxy under it.
  const forward = (req, res) => {
    const requestPath = req.url.startsWith(app.pathname) ? req.url : `${app.pathname}${req.url}`;
    const headers = { ...req.headers, host: `${app.hostname}:${app.port}` };
    const upstream = http.request({ host: app.hostname, port: app.port, path: requestPath, method: req.method, headers }, (reply) => {
      res.writeHead(reply.statusCode ?? 502, reply.headers);
      reply.pipe(res);
    });
    upstream.on('error', () => { res.writeHead(502); res.end(); });
    req.pipe(upstream);
  };
  // The rig's own switch: the next `count` window reads answer 503.
  let failWindows = 0;
  const setFailWindows = (count) => { failWindows = count; };
  const server = http.createServer((req, res) => {
    const name = (req.url || '/').split('?')[0];
    if (name === '/__rig/fail-windows') {
      setFailWindows(Number(new URL(req.url, 'http://x').searchParams.get('count') ?? 0));
      res.writeHead(200, { 'Content-Type': 'text/plain' });
      res.end('ok');
      return;
    }
    if (failWindows > 0 && /\/photos\/window/.test(name)) {
      failWindows -= 1;
      res.writeHead(503, { 'Content-Type': 'application/json' });
      res.end('{"error":"unavailable"}');
      return;
    }
    if (name === '/vue.js') {
      res.writeHead(200, { 'Content-Type': 'text/javascript' });
      res.end(vueSource);
      return;
    }
    if (/^\/(apps\/|api\/)/.test(name)) { forward(req, res); return; }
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
    // Every window request the page sent, with the service's answer.
    const windows = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));
    page.on('console', (m) => {
      consoleAll.push(`[${m.type()}] ${m.text()}`);
      if (m.type() === 'error') consoleErrors.push(m.text());
    });
    page.on('response', (response) => { if (response.status() >= 400) missing.push(`${response.status()} ${response.request().method()} ${response.url()}`); });
    page.on('request', (req) => {
      if (!/\/api\/photos\/(window|scan|neighbors)/.test(req.url())) return;
      let body = null;
      try { body = req.postDataJSON(); } catch (_) {}
      windows.push({ kind: /photos\/(\w+)/.exec(req.url())[1], body });
    });
    page.on('response', async (response) => {
      if (!/\/api\/photos\/window/.test(response.url())) return;
      const request = windows.find((w) => w.kind === 'window' && w.answer === undefined);
      if (!request) return;
      try {
        const json = await response.json();
        request.answer = { start: json.start, total: json.total, items: (json.items ?? []).length, first: json.items?.[0]?.title ?? '' };
      } catch (error) {
        request.answer = { error: String(error) };
      }
    });
    const functional = (texts) => texts.filter((t) => !/Failed to load resource/i.test(t));
    const fail = async (label, detail) => {
      const state = await page.evaluate(PROBE).catch((error) => ({ error: String(error) }));
      const text = await page.evaluate(() => document.body.innerText.slice(0, 600)).catch(() => '');
      console.error(`${label}: ${detail}\n--- state ---\n${JSON.stringify(state)}\n--- text ---\n${text}\n--- windows ---\n${JSON.stringify(windows)}\n--- http ---\n${JSON.stringify(missing.slice(0, 8))}\n--- pageerrors ---\n${JSON.stringify(pageErrors)}\n--- console ---\n${JSON.stringify(functional(consoleAll).slice(0, 12))}`);
      process.exit(1);
    };
    // Wait until `accept(windows, state)` returns null.
    const settled = async (label, accept, soft = false) => {
      const deadline = Date.now() + (soft ? 1500 : 8000);
      let last = null;
      while (Date.now() < deadline) {
        const state = await page.evaluate(PROBE);
        last = accept(windows, state);
        if (last === null) return { state, windows: windows.slice() };
        await page.waitForTimeout(60);
      }
      if (soft) { report.softFailures.push(`${label}: ${last}`); return null; }
      await fail(label, `did not settle: ${last}`);
    };
    const answered = (ws) => ws.filter((w) => w.kind === 'window' && w.answer !== undefined);
    // Scroll the grid once it is on screen: after a resize or while a window
    // loads, the result area briefly shows other content.
    const scrollGridTo = (top) => page.waitForFunction((y) => {
      const scroll = document.querySelector('.overflow-auto');
      if (scroll === null) return false;
      scroll.scrollTop = y;
      return true;
    }, top, { timeout: 8000 });
    const range = (w) => [w.body.start, w.body.limit];
    const askedExactly = (w, state) => {
      const need = expectedRange(state, count, pageEnd);
      return w.body.start === need.start && w.body.limit === need.end - need.start
        ? null : `the ask is (${w.body.start},${w.body.limit}), the grid shows [${need.start},${need.end})`;
    };

    await page.goto(`http://127.0.0.1:${port}/index.html`);

    // ② + ③ + ④ the page starts itself: the first window, then the grid's
    // first range; three columns at 1400 px.
    const first = await settled('first window', (ws, state) => {
      const done = answered(ws);
      if (done.length < 1) return `no window answered yet (${done.length})`;
      const w0 = done[0];
      if (w0.body?.start !== 0 || w0.body?.limit !== 7) return `the first window is (${w0.body?.start},${w0.body?.limit}), not (0,7)`;
      if (w0.answer.total !== count) return `the first answer's total is ${w0.answer.total}, not ${count}`;
      if (w0.answer.items !== 7) return `the first answer carries ${w0.answer.items} items, not 7`;
      if (done.length < 2) return `the grid's range not answered yet (${done.length})`;
      const w1 = done[1];
      if (w1.body?.start !== 0) return `the grid's first range starts at ${w1.body?.start}`;
      const why = askedExactly(w1, state);
      if (why) return why;
      if (state.columns !== 3) return `${state.columns} columns, not 3`;
      if (state.cards !== w1.body.limit) return `${state.cards} cards on screen, the window holds ${w1.body.limit}`;
      if (!state.status.includes(`${count} 项内容`)) return `the status is ${JSON.stringify(state.status)}`;
      return null;
    });
    report.steps.push({ step: 'first', windows: answered(first.windows).map(range), columns: first.state.columns, cards: first.state.cards, status: first.state.status });

    // ⑤ one column, scrolled to rows the loaded window does not hold.
    await page.setViewportSize({ width: 620, height: 900 });
    await scrollGridTo(5280);
    const narrow = await settled('narrow, scrolled', (ws, state) => {
      if (state.columns !== 1) return `${state.columns} columns, not 1`;
      const last = answered(ws).at(-1);
      if (!last) return 'no window answered';
      const why = askedExactly(last, state);
      if (why) return why;
      if (last.body.start === 0) return `the ask still starts at 0 (scroll ${state.scrollTop})`;
      if (state.cards !== last.body.limit) return `${state.cards} cards, the window holds ${last.body.limit}`;
      return null;
    });
    const lastNarrow = answered(narrow.windows).at(-1);
    report.steps.push({ step: 'narrow-scrolled', request: range(lastNarrow), columns: narrow.state.columns, cards: narrow.state.cards, scrollTop: narrow.state.scrollTop });

    // ⑤b a window read that fails: the page sends the same window again, up
    // to three sends in all, then shows the failure; the next scroll reads it.
    await fetch(`http://127.0.0.1:${port}/__rig/fail-windows?count=3`);
    const beforeFailure = windows.filter((w) => w.kind === 'window').length;
    const failedBefore = missing.length;
    await scrollGridTo(2640);
    const failed = await settled('failed reads', (ws, state) => {
      const sent = ws.filter((w) => w.kind === 'window').slice(beforeFailure);
      const failedReads = missing.length - failedBefore;
      if (failedReads < 3) return `only ${failedReads} failed reads so far (sent ${JSON.stringify(sent.map(range))})`;
      return null;
    }, false);
    void failed;
    await page.waitForTimeout(600);
    const afterFailure = await page.evaluate(PROBE);
    // The page says so in its own status line (a claim is checked, not logged).
    const failedText = (await page.evaluate(() => document.body.innerText)).split(String.fromCharCode(10)).map((line) => line.trim());
    if (!failedText.some((line) => line.includes('窗口读取失败'))) {
      await fail('failed reads', `the page does not say the window failed: ${JSON.stringify(failedText.slice(0, 12))}`);
    }
    report.steps.push({ step: 'failed', sent: windows.filter((w) => w.kind === 'window').slice(beforeFailure).map(range), failedReads: missing.length - failedBefore, status: afterFailure.status, text: (await page.evaluate(() => document.body.innerText)).split(String.fromCharCode(10)).filter((line) => /失败|重试|错误/.test(line)).slice(0, 4) });
    // The page stops asking after three sends of the same window.
    const sentCount = windows.filter((w) => w.kind === 'window').length;
    await page.waitForTimeout(2500);
    if (windows.filter((w) => w.kind === 'window').length !== sentCount) {
      await fail('failed reads', `the page kept asking after three failed sends: ${JSON.stringify(windows.filter((w) => w.kind === 'window').slice(sentCount).map(range))}`);
    }
    // A new intent (another scroll) reads the window again and recovers.
    await scrollGridTo(1320);
    const recovered = await settled('recovered', (ws, state) => {
      const last = answered(ws).at(-1);
      if (!last || last.body.start === 0) return 'no new window answered';
      const why = askedExactly(last, state);
      if (why) return why;
      if (state.cards !== last.body.limit) return `${state.cards} cards, the window holds ${last.body.limit}`;
      return null;
    });
    report.steps.push({ step: 'recovered', request: range(answered(recovered.windows).at(-1)), cards: recovered.state.cards, status: recovered.state.status });

    // ⑥ select the first card of the page top, open it in the viewer.
    await page.setViewportSize({ width: 1400, height: 900 });
    await scrollGridTo(0);
    await page.waitForTimeout(300);
    await page.locator('.grid button[title]').first().click();
    const selected = await settled('select', (ws, state) => state.selected !== '' && state.openDisabled === false ? null : `selected ${JSON.stringify(state.selected)}, open disabled ${state.openDisabled}`);
    report.steps.push({ step: 'select', selected: selected.state.selected, openDisabled: selected.state.openDisabled });
    await page.getByRole('button', { name: '查看大图' }).click();
    const opened = await settled('open', (ws, state) => state.viewer ? null : 'the viewer did not open');
    report.steps.push({ step: 'open', viewer: true, neighbours: opened.windows.filter((w) => w.kind === 'neighbors').length });

    // ⑦ keyboard beyond the loaded window (reported: KNOWN-DEBT D-1135-15).
    // Back to the grid first when the viewer is showing.
    if (report.steps.some((step) => step.step === 'open' && step.viewer)) {
      await page.getByRole('button', { name: '返回网格' }).click();
    }
    await scrollGridTo(0);
    const reportedFrom = report.softFailures.length;
    const focused = page.locator('.grid button[title]').first();
    await focused.focus();
    await page.waitForTimeout(150);
    await focused.press('End');
    const before = answered(windows).length;
    const tail = await settled('End', (ws, state) => {
      const last = answered(ws).at(-1);
      return last && answered(ws).length > before && last.body.start + last.body.limit >= count ? null : 'the key did not ask for the page tail';
    }, true);
    // The key is a report item only (D-1135-15): it never gates.
    report.softFailures.splice(reportedFrom);
    report.steps.push(tail === null
      ? { step: 'end', result: 'the key reached the component, which did not act on it (D-1135-15)' }
      : { step: 'end', request: range(answered(tail.windows).at(-1)), focused: tail.state.focused });

    if (report.softFailures.length) {
      await fail('steps', `soft steps did not hold: ${JSON.stringify(report.softFailures)}`);
    }
    if (pageErrors.length || functional(consoleErrors).length) {
      await fail('errors', `page errors ${JSON.stringify(pageErrors)} / console ${JSON.stringify(functional(consoleErrors).slice(0, 6))}`);
    }
    if (missing.filter((line) => !/^503 .*\/photos\/window$/.test(line)).length) {
      await fail('http', JSON.stringify(missing.slice(0, 8)));
    }
    await context.close();
    console.log(`P1156_CHROME_OK ${JSON.stringify(report)}`);
  } finally {
    server.close();
    await browser.close();
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
