// PLAN-1134（T-04，AC-04 / V-05）：025 的**受检包面 SFC**在真实 Chromium 里挂载。
//
// 输入：`spec.json`
//   { "dir": "<目录，含 component.sfc>", "expected": ["…"], "delay_ms": 900,
//     "kill_status": 403 }
//
// 判据（全部通过才打印 `P1134_CHROME_OK`）：
//   ① SFC 编译/挂载无 page error、无功能性 console error；
//   ② 期望文本全部出现（025 的真实界面 + 桩后端给的进程行）；
//   ③ **请求在途时交互照常生效**：首个快照请求被桩后端扣住的那段时间里点击
//      「性能」，页面立刻切到性能页（服务端此刻仍 pending ≥1）；
//   ④ **迟到结果受版本约束**：放行后快照落地、进程行出现，且当前页签仍是
//      「性能」（后续结果没有把交互改回来）；
//   ⑤ **卸载取消到达传输侧**：请求在途时关页，服务端记录到 aborted。
//
// 用法：node test_p1134_025_package_chrome.mjs <spec.json>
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

/// 桩受检后端：GET /api/system/snapshot 扣住 delay_ms 后返回一份 025 形状的快照；
/// POST /api/system/kill 按 kill_status 应答。
function snapshotBody() {
  const procs = [
    { pid: 4101, name: 'p1134-alpha.exe', cpu: 12.5, mem_mb: 240, disk_kbs: 1.5, net_kbs: 0.5, status: '运行', user: 'tester' },
    { pid: 4102, name: 'p1134-bravo.exe', cpu: 64.25, mem_mb: 512, disk_kbs: 8.0, net_kbs: 2.5, status: '运行', user: 'tester' },
    { pid: 4103, name: 'p1134-charlie.exe', cpu: 3.0, mem_mb: 96, disk_kbs: 0.0, net_kbs: 0.0, status: '运行', user: 'tester' },
    { pid: 4104, name: 'svchost.exe', cpu: 1.0, mem_mb: 64, disk_kbs: 0.25, net_kbs: 0.0, status: '运行', user: 'system' },
    { pid: 4105, name: 'explorer.exe', cpu: 2.5, mem_mb: 128, disk_kbs: 0.5, net_kbs: 0.25, status: '运行', user: 'tester' },
  ];
  return {
    summary: {
      cpu: 42.5, cpu_count: 8, cpu_brand: 'P1134 Virtual CPU',
      mem_used_mb: 4096, mem_total_mb: 16384,
      net_sent_kbs: 128.5, net_recv_kbs: 64.25, proc_count: procs.length,
      os_name: 'Windows', os_version: '11 (26200)', kernel: '26200',
      hostname: 'p1134-host', uptime_s: 7200,
    },
    procs,
    disks: [{ name: 'C:', mount: '/', total_mb: 512000, avail_mb: 256000 }],
    users: ['tester'],
    cores: [40.0, 44.5, 38.0, 47.25, 41.0, 43.5, 39.0, 46.0],
  };
}

const FILE_BROWSER_STUB = `export async function fetchFileBackend(target, options = {}) {
  const url = typeof target === 'string' ? target : String(target && target.url ? target.url : target);
  return fetch('/stub' + url, options);
}
`;

async function main() {
  const specPath = process.argv[2];
  if (!specPath || !fs.existsSync(specPath)) {
    console.error('usage: node test_p1134_025_package_chrome.mjs <spec.json>');
    process.exit(2);
  }
  const spec = JSON.parse(fs.readFileSync(specPath, 'utf8'));
  const dir = spec.dir;
  let delayMs = spec.delay_ms ?? 120;
  const killStatus = spec.kill_status ?? 403;
  const expected = spec.expected || [];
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
  const compiled = compileScript(descriptor, { id: 'p1134-025', inlineTemplate: true });
  const js = esbuild.transformSync(compiled.content, { loader: 'ts', format: 'esm' }).code
    .replace(/from ["']vue["']/g, 'from "/vue.js"')
    .replace(/from ["']@\/lib\/file-browser["']/g, 'from "/file-browser.js"');
  fs.writeFileSync(path.join(dir, 'component.mjs'), js);
  fs.writeFileSync(path.join(dir, 'file-browser.js'), FILE_BROWSER_STUB);
  fs.writeFileSync(
    path.join(dir, 'index.html'),
    `<!DOCTYPE html>
<html><body>
<div id="app"></div>
<script type="module">
  import { createApp } from '/vue.js';
  import App from '/component.mjs';
  createApp(App).mount('#app');
</script>
</body></html>
`,
  );

  const state = { pending: 0, snapshot_requests: 0, snapshot_served: 0, aborted: 0, killed: [], paths: [] };
  const server = http.createServer((req, res) => {
    const raw = req.url || '/';
    const url = raw.split('?')[0];
    if (state.paths.length < 40) state.paths.push(`${req.method} ${raw}`);
    if (url === '/vue.js') {
      res.writeHead(200, { 'Content-Type': 'text/javascript' });
      res.end(vueSource);
      return;
    }
    // 验收控制位：`GET /control/delay/<ms>` 把下一次请求的扣留时长改成该值。
    if (url.startsWith('/control/delay/')) {
      delayMs = Number(url.slice('/control/delay/'.length)) || 0;
      res.writeHead(200, { 'Content-Type': 'text/plain' });
      res.end(String(delayMs));
      return;
    }
    if (url.startsWith('/stub/')) {
      const target = url.slice('/stub'.length);
      if (target === '/api/system/snapshot') {
        state.pending += 1;
        state.snapshot_requests += 1;
        let done = false;
        req.on('aborted', () => {
          state.aborted += 1;
          if (!done) {
            done = true;
            state.pending -= 1;
          }
        });
        setTimeout(() => {
          if (done) return;
          done = true;
          const body = JSON.stringify(snapshotBody());
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(body);
          state.snapshot_served += 1;
          state.pending -= 1;
        }, delayMs);
        return;
      }
      if (target === '/api/system/kill') {
        state.killed.push(target);
        res.writeHead(killStatus, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ ok: killStatus < 400, code: 'sys.kill.permission_denied', pid: 0 }));
        return;
      }
      res.writeHead(404);
      res.end('not found');
      return;
    }
    const name = url === '/' ? '/index.html' : url;
    const file = path.resolve(path.join(dir, name));
    if (!file.startsWith(path.resolve(dir)) || !fs.existsSync(file)) {
      res.writeHead(404);
      res.end('not found');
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
  const report = { timings: {}, state };
  try {
    const context = await browser.newContext();
    const page = await context.newPage();
    const pageErrors = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));
    const consoleErrors = [];
    const consoleAll = [];
    page.on('console', (m) => {
      consoleAll.push(`[${m.type()}] ${m.text()}`);
      if (m.type() === 'error') consoleErrors.push(m.text());
    });
    const functional = (texts) => texts.filter((t) => !/Failed to load resource/i.test(t));

    const started = Date.now();
    await page.goto(`http://127.0.0.1:${port}/index.html`);
    await page.waitForSelector('#app', { timeout: 15000, state: 'attached' });
    // 挂载诊断：首帧要等 store 的 Init（桩后端扣住 delay_ms）。最多等 4 s。
    const mountDeadline = Date.now() + 4000;
    let mountedText = '';
    while (Date.now() < mountDeadline) {
      mountedText = await page.evaluate(() => document.querySelector('#app')?.innerText || '');
      if (mountedText.trim()) break;
      await page.waitForTimeout(100);
    }
    if (!mountedText.trim()) {
      console.error(
        `mounted but rendered nothing. page errors=${JSON.stringify(pageErrors)} console=${JSON.stringify(
          functional(consoleErrors),
        )} console_all=${JSON.stringify(consoleAll.slice(0, 12))} html=${(
          await page.evaluate(() => document.querySelector('#app')?.innerHTML || '')
        ).slice(0, 300)}`,
      );
      process.exit(1);
    }
    report.timings.mounted_ms = Date.now() - started;

    // ② 真实 HTTP 落地：首帧的快照（桩后端 delay 120 ms）把进程行交给受检客户端。
    const expectLanded = async (label) => {
      const deadline = Date.now() + 8000;
      while (Date.now() < deadline) {
        const text = await page.evaluate(() => {
          const el = document.querySelector('#app');
          return el ? `${el.innerText}
${el.textContent}` : '';
        });
        const missing = expected.filter((e) => !text.includes(e));
        if (!missing.length) return text;
        await page.waitForTimeout(100);
      }
      const text = await page.evaluate(() => {
        const el = document.querySelector('#app');
        return el ? `${el.innerText}
${el.textContent}` : '';
      });
      console.error(
        `${label}: missing expected text: ${JSON.stringify(expected.filter((e) => !text.includes(e)))}` +
          `
--- state ---
${JSON.stringify(state)}` +
          `
--- console ---
${JSON.stringify(consoleAll.slice(0, 12))}` +
          `
--- pageerrors ---
${JSON.stringify(pageErrors)}` +
          `
--- body ---
${text.slice(0, 1200)}`,
      );
      process.exit(1);
    };
    await expectLanded("after mount");

    // ③ 请求在途时交互照常：把下一次读取扣住 900 ms，点表头触发一次读，再切「性能」。
    await fetch(`${"http://127.0.0.1:"}${port}/control/delay/900`);
    await page.getByRole('button', { name: /名称|CPU %/ }).first().click({ timeout: 5000 });
    const pendingDeadline = Date.now() + 3000;
    while (state.pending < 1 && Date.now() < pendingDeadline) {
      await page.waitForTimeout(20);
    }
    if (state.pending < 1) {
      console.error(`expected the sort read to be in flight before the tab click (${JSON.stringify(state)})`);
      process.exit(1);
    }
    const pendingBeforeTab = state.pending;
    await page.getByRole('button', { name: /性能/ }).first().click({ timeout: 5000 });
    await page.waitForFunction(
      () => (document.querySelector('#app')?.innerText || '').includes('CPU 使用率实时曲线'),
      { timeout: 5000 },
    );
    const pendingDuringInteraction = state.pending;
    report.timings.tab_switch_ms = Date.now() - started;
    report.timings.pending_before_tab = pendingBeforeTab;
    report.timings.pending_during_interaction = pendingDuringInteraction;
    if (pendingDuringInteraction < 1) {
      console.error('the interaction did not happen while the request was in flight');
      process.exit(1);
    }

    // ④ 迟到结果受版本约束：放行后数据落地，但页签仍是「性能」（没有被结果改回）。
    await page.waitForTimeout(1200);
    const bodyAfter = await page.evaluate(() => document.querySelector('#app')?.innerText || '');
    if (!bodyAfter.includes('CPU 使用率实时曲线')) {
      console.error('the late snapshot pushed the app off the performance tab');
      process.exit(1);
    }
    await fetch(`${"http://127.0.0.1:"}${port}/control/delay/120`);
    await page.getByRole('button', { name: /进程/ }).first().click({ timeout: 5000 });
    await expectLanded("after the late reply");

    // ⑤ 卸载取消：再扣住一次读取，然后在请求在途时关页。
    await fetch(`${"http://127.0.0.1:"}${port}/control/delay/900`);
    await page.getByRole('button', { name: /名称|CPU %/ }).first().click({ timeout: 5000 });
    const closeDeadline = Date.now() + 3000;
    while (state.pending < 1 && Date.now() < closeDeadline) {
      await page.waitForTimeout(20);
    }
    const pendingBeforeClose = state.pending;
    await page.close();
    await new Promise((resolve) => setTimeout(resolve, 300));
    report.timings.pending_before_close = pendingBeforeClose;
    report.timings.aborted = state.aborted;
    if (pendingBeforeClose < 1) {
      console.error(`expected a snapshot request in flight before the close (pending=${pendingBeforeClose})`);
      process.exit(1);
    }
    if (state.aborted < 1) {
      console.error('closing the page did not abort the in-flight snapshot request (transport never saw the cancel)');
      process.exit(1);
    }

    if (pageErrors.length || functional(consoleErrors).length) {
      console.error(`page errors: ${JSON.stringify(pageErrors)} / console: ${JSON.stringify(functional(consoleErrors))}`);
      process.exit(1);
    }
    await context.close();
    report.state = state;
    console.log(`[t] mount ${report.timings.mounted_ms}ms tab-switch ${report.timings.tab_switch_ms}ms`);
    console.log(`P1134_CHROME_OK ${JSON.stringify(report)}`);
  } finally {
    server.close();
    await browser.close();
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});