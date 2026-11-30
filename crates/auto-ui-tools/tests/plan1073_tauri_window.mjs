// PLAN-1073 V-B-TAURI window driver: drives a prepared Tauri executable in a
// real WebView2 window over the DevTools protocol and prints one JSON line.
//
// usage: node plan1073_tauri_window.mjs <scenario> <exe> <port>
//   scenarios: invoke | denied | reopen | frontend
//
// IPC is issued from the page the shell actually loaded (`tauri.localhost`),
// through Tauri's own IPC entry point; nothing is stubbed. "Close" is a real
// WM_CLOSE to the app's main window — the same message the title-bar close
// button sends — so the app takes its normal exit path.
import { spawn, execFileSync } from 'node:child_process';

const [scenario, exe, portArg] = process.argv.slice(2);
const port = Number(portArg);
const out = { scenario, ok: false, steps: [] };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const step = async (name, fn) => {
  const t = Date.now();
  try {
    const value = await fn();
    out.steps.push({ name, ok: true, value, ms: Date.now() - t });
    return value;
  } catch (e) {
    out.steps.push({ name, ok: false, error: String(e), ms: Date.now() - t });
    return undefined;
  }
};

function freePort() {
  return Number(execFileSync('node', ['-e', "const s=require('net').createServer();s.listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})"]).toString().trim());
}

function launch(variant) {
  const p = freePort();
  const child = spawn(exe, [], {
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${p}` },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stderr = '';
  child.stderr.on('data', (d) => (stderr += d));
  const exited = new Promise((r) => child.on('exit', (code, signal) => r({ code, signal })));
  return { child, port: p, exited, stderr: () => stderr };
}

async function connect(port, timeoutMs = 15000) {
  const until = Date.now() + timeoutMs;
  let targets = [];
  while (Date.now() < until) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      if (targets.some((t) => t.type === 'page' && t.url.startsWith('http://tauri.localhost'))) break;
    } catch {}
    await sleep(50);
  }
  const page = targets.find((t) => t.type === 'page');
  if (!page) throw new Error(`no page target on :${port}`);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let id = 0;
  const pending = new Map();
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id && pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id); }
  };
  const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
  const evaluate = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    const v = r.result && r.result.result;
    if (!v) throw new Error(`evaluate failed: ${JSON.stringify(r)}`);
    if ('exception' in v) throw new Error(v.exception.description || v.exception.type);
    return v.value;
  };
  // The page target exists before the shell's document finished loading and
  // the IPC bridge was injected; evaluate only once both are there.
  const ready = `document.readyState === 'complete' && typeof window.__TAURI_INTERNALS__?.invoke === 'function' && !!document.querySelector('button')`;
  for (let i = 0; i < 200; i++) {
    if ((await evaluate(ready).catch(() => false)) === true) break;
    await sleep(50);
  }
  if ((await evaluate(ready).catch(() => false)) !== true) {
    ws.close();
    throw new Error(`page on :${port} never became ready (${page.url})`);
  }
  return { ws, evaluate, page };
}

// Every expression runs in the page, so `window.__TAURI_INTERNALS__` is the
// shell's own IPC bridge.
const TEXTS = `[...document.querySelectorAll('*')].map(e => e.childElementCount === 0 ? e.textContent.trim() : '').filter(Boolean)`;
const ip = (body) => `(async () => { try { return { ok: true, value: await (async () => (await (${body})) )() }; } catch (e) { return { ok: false, error: String(e) }; } })()`;
const INVOKE = (cmd, args) => `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`;

async function closeWindow(child) {
  // WM_CLOSE (0x0010) to the main window of the app's process.
  const ps = `$p = Get-Process -Id ${child.pid}; Add-Type -Namespace W -Name N -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'; [W.N]::PostMessage($p.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)`;
  execFileSync('powershell', ['-NoProfile', '-Command', ps]);
}

async function run(variant, body) {
  const app = launch(variant);
  try {
    const c = await connect(app.port);
    return await body(c, app);
  } finally {
    if (app.child.exitCode === null) app.child.kill();
  }
}

const scenarios = {
  async invoke() {
    return run('allowed', async (c, app) => {
      const ev = (name, expr, check) => step(name, async () => {
        const r = await c.evaluate(ip(expr));
        if (!r.ok) throw new Error(r.error);
        if (check) check(r.value);
        return r.value;
      });
      await ev('origin_is_the_shell', `location.origin`, (v) => { if (v !== 'http://tauri.localhost') throw new Error(String(v)); });
      await ev('list_notes_seed', INVOKE('list_notes'), (v) => {
        const want = [{ id: 1, title: 'seed one', done: false }, { id: 2, title: 'seed two', done: true }];
        if (JSON.stringify(v) !== JSON.stringify(want)) throw new Error(JSON.stringify(v));
      });
      await ev('add_note_camel_key', INVOKE('add_note', { noteTitle: 'third' }), (v) => {
        if (JSON.stringify(v) !== JSON.stringify({ id: 3, title: 'third', done: false })) throw new Error(JSON.stringify(v));
      });
      await ev('rename_note_two_camel_keys', INVOKE('rename_note', { noteId: 1, noteTitle: 'renamed' }), (v) => {
        if (JSON.stringify(v) !== JSON.stringify({ id: 1, title: 'renamed', done: false })) throw new Error(JSON.stringify(v));
      });
      await ev('rename_note_unknown_is_null', INVOKE('rename_note', { noteId: 99, noteTitle: 'x' }), (v) => { if (v !== null) throw new Error(JSON.stringify(v)); });
      await ev('sum_ids_list_param', INVOKE('sum_ids', { ids: [1, 2, 3] }), (v) => { if (v !== 6) throw new Error(String(v)); });
      await ev('list_notes_sees_the_writes', INVOKE('list_notes'), (v) => {
        if (v.length !== 3 || v[0].title !== 'renamed') throw new Error(JSON.stringify(v));
      });
      // Channel: the stream command pushes one message per note. The IPC form
      // of a Channel is `__CHANNEL__:<callback id>` (what `Channel`
      // serializes to); the callback stays registered for every message and
      // receives `{ message, index }` envelopes.
      await c.evaluate('window.__ticks = []; window.__tickId = "__CHANNEL__:" + window.__TAURI_INTERNALS__.transformCallback((m) => { window.__ticks.push(m); })');
      await ev('note_ticks_channel_events', INVOKE('note_ticks', { onEvent: '__CHANNEL__' }).replace('"__CHANNEL__"', 'window.__tickId'), () => {});
      await step('note_ticks_messages', async () => {
        const got = await c.evaluate(`(async () => { for (let i = 0; i < 40 && (window.__ticks || []).length < 4; i++) await new Promise(r => setTimeout(r, 50)); return window.__ticks || []; })()`);
        // Message envelopes carry `message`; the stream's end is its own
        // `end: true` envelope with the next index.
        const messages = got.filter((envelope) => !envelope.end).map((envelope) => envelope.message);
        const terminator = got.filter((envelope) => envelope.end);
        if (messages.length !== 3 || messages[2].title !== 'third') throw new Error(JSON.stringify(got));
        if (got.some((envelope, i) => envelope.index !== i)) throw new Error('out of order: ' + JSON.stringify(got));
        if (terminator.length !== 1 || terminator[0].index !== 3) throw new Error('stream end: ' + JSON.stringify(got));
        return { messages, end: terminator[0] };
      });
      // Invoke boundary: only contract commands exist.
      out.refusals = [];
      await step('unregistered_command_refused', async () => {
        const r = await c.evaluate(ip(INVOKE('nope')));
        if (r.ok) throw new Error('expected a refusal, got ' + JSON.stringify(r.value));
        if (!r.error.includes('not allowed. Command not found')) throw new Error(r.error);
        out.refusals.push(r.error);
        return r.error;
      });
      await closeWindow(app.child);
      const exit = await Promise.race([app.exited, sleep(8000).then(() => null)]);
      if (!exit) throw new Error('the window did not close on WM_CLOSE');
      out.exit = exit;
    });
  },
  async denied() {
    return run('denied', async (c, app) => {
      const ev = (name, expr) => step(name, async () => {
        const r = await c.evaluate(ip(expr));
        return r.ok ? { allowed: true, value: r.value } : { allowed: false, error: r.error };
      });
      out.granted = await ev('list_notes_still_granted', INVOKE('list_notes'));
      out.revoked = await ev('rename_note_revoked', INVOKE('rename_note', { noteId: 1, noteTitle: 'x' }));
      await closeWindow(app.child);
      out.exit = await Promise.race([app.exited, sleep(8000).then(() => null)]);
    });
  },
  async reopen() {
    const first = await run('allowed', async (c, app) => {
      await step('first_open_add', async () => {
        const r = await c.evaluate(ip(INVOKE('add_note', { noteTitle: 'ephemeral' })));
        if (!r.ok) throw new Error(r.error);
        return r.value;
      });
      await closeWindow(app.child);
      return await Promise.race([app.exited, sleep(8000).then(() => null)]);
    });
    const second = await run('allowed', async (c, app) => {
      const r = await c.evaluate(ip(INVOKE('list_notes')));
      await closeWindow(app.child);
      const exit = await Promise.race([app.exited, sleep(8000).then(() => null)]);
      return { list: r, exit };
    });
    out.first = first;
    out.second = second;
  },
  // Negative control for the UI-handler chain: the denied build has no grant
  // for the command the handler calls, so the same click cannot produce the
  // record.
  async frontend_denied() {
    return run('denied', async (c, app) => {
      const after = await c.evaluate(`(async () => {
        [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Add').click();
        await new Promise(r => setTimeout(r, 800));
        return ${TEXTS};
      })()`);
      if (after.some((t) => t.includes('Added: 1'))) throw new Error('the revoked command still reached the backend: ' + JSON.stringify(after));
      if (!after.some((t) => t.includes('Added: 0')) || !after.some((t) => t.includes('Last: 0 none'))) {
        throw new Error('state changed unexpectedly: ' + JSON.stringify(after));
      }
      out.state = after.filter((t) => t.includes('Added:') || t.includes('Last:'));
      await closeWindow(app.child);
      out.exit = await Promise.race([app.exited, sleep(8000).then(() => null)]);
    });
  },
  async frontend() {
    return run('allowed', async (c, app) => {
      await step('lane_ui_is_rendered', async () => {
        const dom = await c.evaluate(`({ buttons: [...document.querySelectorAll('button')].map(b => b.textContent.trim()), texts: [...document.querySelectorAll('*')].map(e => e.childElementCount === 0 ? e.textContent.trim() : '').filter(Boolean) })`);
        if (!dom.buttons.includes('Ping')) throw new Error(JSON.stringify(dom));
        if (!dom.texts.some((t) => t.includes('Notes: notes'))) throw new Error(JSON.stringify(dom));
        return dom;
      });
      await step('add_button_calls_backend', async () => {
        const before = await c.evaluate(TEXTS);
        if (!before.some((t) => t.includes('Added: 0')) || !before.some((t) => t.includes('Last: 0 none'))) {
          throw new Error('initial state: ' + JSON.stringify(before));
        }
        const after = await c.evaluate(`(async () => {
          [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Add').click();
          for (let i = 0; i < 60; i++) {
            await new Promise(r => setTimeout(r, 50));
            const t = [...document.querySelectorAll('*')].map(e => e.childElementCount === 0 ? e.textContent.trim() : '').filter(Boolean);
            if (t.some(x => x.includes('Added: 1'))) return t;
          }
          return [...document.querySelectorAll('*')].map(e => e.childElementCount === 0 ? e.textContent.trim() : '').filter(Boolean);
        })()`);
        if (!after.some((t) => t.includes('Added: 1'))) throw new Error('not updated: ' + JSON.stringify(after));
        // The record the backend returned (fixture seeds are ids 1 and 2).
        if (!after.some((t) => t.includes('Last: 3 from-ui'))) throw new Error('record not shown: ' + JSON.stringify(after));
        return after.filter((t) => t.includes('Added:') || t.includes('Last:'));
      });
      await step('ping_updates_state', async () => {
        const after = await c.evaluate(`(async () => { [...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Ping').click(); await new Promise(r => setTimeout(r, 200)); return [...document.querySelectorAll('*')].map(e => e.childElementCount === 0 ? e.textContent.trim() : '').filter(Boolean); })()`);
        if (!after.some((t) => t.includes('Notes: pong'))) throw new Error(JSON.stringify(after));
        return after;
      });
      await closeWindow(app.child);
      out.exit = await Promise.race([app.exited, sleep(8000).then(() => null)]);
    });
  },
};

try {
  await scenarios[scenario]();
  out.ok = true;
} catch (e) {
  out.error = String(e && e.stack || e);
}
console.log(JSON.stringify(out));
process.exit(0);
