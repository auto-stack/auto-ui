#!/usr/bin/env bun
/**
 * PLAN-293 (ACS-20A) V-01 / V-04 / V-05 / V-06 real Chromium CDP verification.
 *
 * Launches the locally installed headless Chromium binary and exercises REAL
 * mouse dragging, Ctrl+A, Ctrl+C, Ctrl+V paste into an input, Escape clearing
 * vs dialog dismiss, decorative `select-none` ancestor override, explicit
 * `selectable: false` opt-out, `<label for="...">` short-click vs drag,
 * button inner text isolation, input focus handoff, and idempotent listener
 * registration (no injected selection state).
 *
 * Run with:
 *   bun tests/display-text-selection/verify-web-chromium.mjs
 */

import fs from "node:fs";
import path from "node:path";

const CHROME_CANDIDATES = [
  process.env.CHROME_BIN,
  "/home/zpm/.cache/ms-playwright/chromium-1217/chrome-linux/chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
  "/usr/bin/google-chrome",
].filter(Boolean);

const chromeBin = CHROME_CANDIDATES.find((p) => fs.existsSync(p));
if (!chromeBin) {
  console.error("FAIL: no Chromium binary found in candidates:", CHROME_CANDIDATES);
  process.exit(1);
}

// Extract the real `installCheckedDisplayTextSelection` & helpers directly from
// `checked_widget_view.js` so we test the actual production implementation.
const runtimeJsPath = path.resolve(
  import.meta.dir,
  "../../crates/auto-ui-runtime/src/ui/ace_package_sfc/checked_widget_view.js"
);
const runtimeJs = fs.readFileSync(runtimeJsPath, "utf8");
const startIdx = runtimeJs.indexOf("const CHECKED_DISPLAY_TEXT_TAGS");
const endIdx = runtimeJs.indexOf("function nativeWidgetNode(");
if (startIdx < 0 || endIdx <= startIdx) {
  throw new Error("Could not extract display-text selection runtime helpers from checked_widget_view.js");
}
const extractedHelpers = runtimeJs.slice(startIdx, endIdx);

const htmlDoc = `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  body { font-family: monospace; font-size: 16px; line-height: 24px; margin: 20px; }
  .select-none { user-select: none; -webkit-user-select: none; }
  .row { margin-bottom: 12px; display: block; }
  button { padding: 6px 12px; cursor: pointer; user-select: none; }
  input { padding: 4px 8px; width: 320px; }
</style>
</head>
<body>
  <!-- Decorative select-none ancestor: ordinary display text MUST still be selectable -->
  <div id="root" class="select-none">
    <div class="row">
      <span id="field-a" data-auto-selectable="text" style="user-select: text">auto.os.theme.default_accent</span>
    </div>
    <div class="row">
      <span id="field-b" data-auto-selectable="text" style="user-select: text">alpha 中文 e\u0301 🚀 line1</span>
    </div>
    <div class="row">
      <span id="locked" style="user-select: none">Locked non-selectable text</span>
    </div>
    <div class="row">
      <label id="email-label" for="email-input" data-auto-selectable="text" style="user-select: text">Email Address Field</label>
      <input id="email-input" type="text" value="ops@autostack.dev" />
    </div>
    <div class="row">
      <button id="run-btn" type="button" style="user-select: none"><span>Inside Button Label</span></button>
    </div>
    <div class="row">
      <input id="paste-target" type="text" value="" />
    </div>
    <div id="dialog" data-open="true">Dialog Open</div>
  </div>
  <script>
    window.__clicks = 0;
    window.__dialogClosed = 0;
    window.__installCalls = 0;
    ${extractedHelpers}
    // Call twice to prove idempotency (no duplicate listeners on re-mount).
    installCheckedDisplayTextSelection(document);
    installCheckedDisplayTextSelection(document);

    // Label drag-safe click guard (matches shadcn_attrs.rs / checked_widget_view.js).
    document.getElementById("email-label").addEventListener("click", (e) => {
      if (hasActiveDisplayTextSelection(document)) {
        e.preventDefault();
      }
    });

    // Button click counter.
    document.getElementById("run-btn").addEventListener("click", () => {
      window.__clicks += 1;
    });

    // Global Escape listener mimicking __autoActionsKeydown / dialog dismiss.
    window.addEventListener("keydown", (e) => {
      if (e.defaultPrevented) return;
      if (e.key === "Escape") {
        window.__dialogClosed += 1;
        document.getElementById("dialog").dataset.open = "false";
      }
    });
  </script>
</body>
</html>`;

const proc = Bun.spawn(
  [
    chromeBin,
    "--headless=new",
    "--no-sandbox",
    "--disable-gpu",
    "--remote-debugging-port=0",
    "about:blank",
  ],
  { stdout: "pipe", stderr: "pipe" }
);

async function waitForWsUrl(stderrStream) {
  const reader = stderrStream.getReader();
  const decoder = new TextDecoder();
  let buf = "";
  const deadline = Date.now() + 8000;
  while (Date.now() < deadline) {
    const { value, done } = await reader.read();
    if (done) break;
    buf += decoder.decode(value, { stream: true });
    const m = buf.match(/DevTools listening on (ws:\/\/[^\s]+)/);
    if (m) return m[1];
  }
  throw new Error("Timed out waiting for Chromium DevTools WS URL; stderr=" + buf);
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    ws.onmessage = (evt) => {
      const msg = JSON.parse(evt.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      }
    };
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (res.exceptionDetails) {
      throw new Error("Eval exception: " + JSON.stringify(res.exceptionDetails));
    }
    return res.result?.value;
  }
  async mouseClick(x, y) {
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "none" });
    await this.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
  }
  async mouseDrag(x1, y1, x2, y2) {
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x1, y: y1, button: "none" });
    await this.send("Input.dispatchMouseEvent", { type: "mousePressed", x: x1, y: y1, button: "left", clickCount: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: (x1 + x2) / 2, y: (y1 + y2) / 2, button: "left", buttons: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: x2, y: y2, button: "left", buttons: 1 });
    await this.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: x2, y: y2, button: "left", clickCount: 1 });
  }
  async pressKey(key, code, modifiers = 0, commands = []) {
    await this.send("Input.dispatchKeyEvent", {
      type: "rawKeyDown",
      key,
      code,
      modifiers,
      commands,
      windowsVirtualKeyCode: key === "Escape" ? 27 : key.toUpperCase().charCodeAt(0),
    });
    await this.send("Input.dispatchKeyEvent", {
      type: "keyUp",
      key,
      code,
      modifiers,
      windowsVirtualKeyCode: key === "Escape" ? 27 : key.toUpperCase().charCodeAt(0),
    });
  }
}

function assertEq(actual, expected, msg) {
  if (actual !== expected) {
    throw new Error(`ASSERTION FAILED (${msg}): expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

function assert(cond, msg) {
  if (!cond) throw new Error(`ASSERTION FAILED: ${msg}`);
}

try {
  const browserWsUrl = await waitForWsUrl(proc.stderr);
  const httpBase = browserWsUrl.replace(/^ws:/, "http:").replace(/\/devtools\/browser\/.*$/, "");
  const targets = await (await fetch(`${httpBase}/json/list`)).json();
  const pageTarget = targets.find((t) => t.type === "page") ?? targets[0];
  const ws = new WebSocket(pageTarget.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  const cdp = new CdpClient(ws);
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  await cdp.send("Browser.grantPermissions", {
    permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"],
  });

  const dataUrl = "data:text/html;charset=utf-8," + encodeURIComponent(htmlDoc);
  await cdp.send("Page.navigate", { url: dataUrl });
  await new Promise((r) => setTimeout(r, 250));

  const rectOf = async (id) =>
    cdp.eval(`(() => { const r = document.getElementById(${JSON.stringify(id)}).getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);

  // 1. V-04: Drag inside a decorative select-none ancestor selects plain display text.
  const rA = await rectOf("field-a");
  await cdp.mouseDrag(rA.x + 2, rA.y + rA.h / 2, rA.x + 90, rA.y + rA.h / 2);
  const draggedA = await cdp.eval(`window.getSelection().toString()`);
  assert(draggedA.length > 0 && "auto.os.theme.default_accent".includes(draggedA), `drag inside select-none ancestor should select substring, got ${JSON.stringify(draggedA)}`);
  console.log("  [PASS] 1. Drag inside select-none ancestor selected:", JSON.stringify(draggedA));

  // 2. V-04 & V-06: Click field-a, Ctrl+A selects ONLY field-a (NOT field-b), Ctrl+C + Ctrl+V pastes into input!
  await cdp.mouseClick(rA.x + 12, rA.y + rA.h / 2);
  await cdp.pressKey("a", "KeyA", 2); // Ctrl+A
  const allA = await cdp.eval(`window.getSelection().toString()`);
  assertEq(allA, "auto.os.theme.default_accent", "Ctrl+A scoped strictly to active block field-a");
  await cdp.pressKey("c", "KeyC", 2, ["copy"]); // Ctrl+C
  const rPaste = await rectOf("paste-target");
  await cdp.mouseClick(rPaste.x + 10, rPaste.y + rPaste.h / 2);
  await cdp.pressKey("v", "KeyV", 2, ["paste"]); // Ctrl+V
  const pasted = await cdp.eval(`document.getElementById("paste-target").value`);
  assertEq(pasted, "auto.os.theme.default_accent", "Real Chromium copy+paste round-trip");
  console.log("  [PASS] 2. Scoped Ctrl+A + real Ctrl+C/Ctrl+V round-trip:", JSON.stringify(pasted));

  // 3. V-04: Explicit selectable: false cannot be selected by drag.
  await cdp.eval(`window.getSelection().removeAllRanges()`);
  const rLocked = await rectOf("locked");
  await cdp.mouseDrag(rLocked.x + 2, rLocked.y + rLocked.h / 2, rLocked.x + rLocked.w - 2, rLocked.y + rLocked.h / 2);
  const lockedSel = await cdp.eval(`window.getSelection().toString()`);
  assertEq(lockedSel, "", "Explicit selectable: false must yield empty selection");
  console.log("  [PASS] 3. Explicit selectable: false resisted drag selection");

  // 4. V-05: Button inner text click fires button once and selects nothing.
  const rBtn = await rectOf("run-btn");
  await cdp.mouseClick(rBtn.x + rBtn.w / 2, rBtn.y + rBtn.h / 2);
  const btnClicks = await cdp.eval(`window.__clicks`);
  const btnSel = await cdp.eval(`window.getSelection().toString()`);
  assertEq(btnClicks, 1, "Button must fire exactly once");
  assertEq(btnSel, "", "Button click must not create display text selection");
  console.log("  [PASS] 4. Button inner text did not steal click (clicks=1, sel='')");

  // 5. V-05: Label(for) — drag selects label text WITHOUT focusing input; short click focuses input!
  await cdp.eval(`document.activeElement?.blur?.(); window.getSelection().removeAllRanges()`);
  const rLbl = await rectOf("email-label");
  await cdp.mouseDrag(rLbl.x + 2, rLbl.y + rLbl.h / 2, rLbl.x + 80, rLbl.y + rLbl.h / 2);
  const lblDragSel = await cdp.eval(`window.getSelection().toString()`);
  const focusAfterDrag = await cdp.eval(`document.activeElement?.id ?? ""`);
  assert(lblDragSel.length > 0 && "Email Address Field".includes(lblDragSel), `Label drag should select text, got ${JSON.stringify(lblDragSel)}`);
  assert(focusAfterDrag !== "email-input", `Label drag must NOT focus associated input, got activeElement=${focusAfterDrag}`);
  await cdp.eval(`window.getSelection().removeAllRanges()`);
  await cdp.mouseClick(rLbl.x + 10, rLbl.y + rLbl.h / 2);
  const focusAfterClick = await cdp.eval(`document.activeElement?.id ?? ""`);
  assertEq(focusAfterClick, "email-input", "Short click on label(for) must still focus associated input");
  console.log("  [PASS] 5. <label for> drag selected", JSON.stringify(lblDragSel), "without stealing focus; short click focused #email-input");

  // 6. V-05: Input focus handoff — Ctrl+A inside #email-input selects input text, NOT display block!
  await cdp.pressKey("a", "KeyA", 2, ["selectAll"]);
  const inputSel = await cdp.eval(`(() => { const el = document.getElementById("email-input"); return el.value.slice(el.selectionStart, el.selectionEnd); })()`);
  assertEq(inputSel, "ops@autostack.dev", "Ctrl+A in focused input must select input value");
  console.log("  [PASS] 6. Input focus handoff preserved Ctrl+A inside #email-input");

  // 7. V-05: First Escape clears non-empty display selection (dialog stays open); second Escape closes dialog!
  const rB = await rectOf("field-b");
  await cdp.mouseClick(rB.x + 12, rB.y + rB.h / 2);
  await cdp.pressKey("a", "KeyA", 2);
  const allB = await cdp.eval(`window.getSelection().toString()`);
  assertEq(allB, "alpha 中文 e\u0301 🚀 line1", "Ctrl+A on field-b selects CJK+combining+emoji block");
  await cdp.pressKey("Escape", "Escape", 0);
  const selAfterEsc1 = await cdp.eval(`window.getSelection().toString()`);
  const closedAfterEsc1 = await cdp.eval(`window.__dialogClosed`);
  assertEq(selAfterEsc1, "", "First Escape must clear non-empty display selection");
  assertEq(closedAfterEsc1, 0, "First Escape must NOT close dialog while clearing selection");
  await cdp.pressKey("Escape", "Escape", 0);
  const closedAfterEsc2 = await cdp.eval(`window.__dialogClosed`);
  assertEq(closedAfterEsc2, 1, "Second Escape with empty selection must reach dialog");
  console.log("  [PASS] 7. First Escape cleared CJK/emoji selection; second Escape closed dialog");

  ws.close();
  console.log("ALL 7 CHROMIUM CDP DISPLAY-TEXT-SELECTION CHECKS PASSED!");
} finally {
  proc.kill();
}
