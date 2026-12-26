//! PLAN-297 (ACS-20B V-06 / F-05): Reproducible Web parity test exercising the real
//! `checked_widget_view.js` source (`nativeWidgetNode` attribute emission +
//! `installCheckedDisplayTextSelection` cross-block / pickup / live DOM re-validation).

#![cfg(feature = "ace-bridge")]

use std::path::PathBuf;
use std::process::Command;

#[test]
fn p297_v06_checked_widget_view_js_parity() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let js_path = manifest_dir.join("src/ui/ace_package_sfc/checked_widget_view.js");
    assert!(js_path.exists(), "checked_widget_view.js must exist");

    let script = r#"
const fs = require('fs');
const assert = require('assert');
const src = fs.readFileSync(process.env.JS_PATH, 'utf8');

// 1. Verify nativeWidgetNode actually emits the attributes that collectCheckedVisibleText relies on.
assert(src.includes("props['data-auto-selectable'] = 'false'"), 'explicit selectable:false must emit data-auto-selectable=false');
assert(src.includes("props['data-auto-interactive'] = 'true'"), 'interactive button/row/mouse-area must emit data-auto-interactive=true');
assert(src.includes("props['data-auto-protected'] = 'true'"), 'password input must emit data-auto-protected=true');

// Also exercise the real nativeWidgetNode attribute-decision block.
const startAttr = src.indexOf("  const rawSelectable = properties.get('selectable');");
const endAttr = src.indexOf("  if (tag === 'grid') {");
assert(startAttr > 0 && endAttr > startAttr, 'attribute block located');
const attrFn = new Function(
  'tag', 'properties', 'click', 'selectionCtx', 'CHECKED_DISPLAY_TEXT_TAGS', 'flagged',
  `const props = { style: {} };\n${src.slice(startAttr, endAttr)}\nreturn props;`
);
const tags = new Set(['text', 'label', 'span', 'p']);
const optOutProps = attrFn('text', new Map([['selectable', 'false']]), null, {}, tags, () => false);
assert.strictEqual(optOutProps['data-auto-selectable'], 'false');
const clickableRowProps = attrFn('row', new Map(), () => {}, {}, tags, () => false);
assert.strictEqual(clickableRowProps['data-auto-interactive'], 'true');
const clickableMouseAreaProps = attrFn('mouse-area', new Map(), () => {}, {}, tags, () => false);
assert.strictEqual(clickableMouseAreaProps['data-auto-interactive'], 'true');
const pwProps = attrFn('input', new Map([['type', 'password']]), null, {}, tags, k => k === 'password');
assert.strictEqual(pwProps['data-auto-protected'], 'true');

// 2. Exercise real installCheckedDisplayTextSelection & helpers.
const start = src.indexOf('function isProtectedOrHiddenElement(');
const end = src.indexOf('function nativeWidgetNode(');
assert(start > 0 && end > start, 'helpers slice located');
const slice = src.slice(start, end);

class FakeEl {
  constructor(tag, attrs = {}, children = [], style = {}) {
    this.nodeType = 1;
    this.tagName = tag.toUpperCase();
    this.attrs = { ...attrs };
    this.childNodes = [];
    this.parentElement = null;
    this._style = style;
    for (const c of children) {
      if (typeof c === 'string') {
        this.childNodes.push({ nodeType: 3, nodeValue: c, parentElement: this });
      } else {
        c.parentElement = this;
        this.childNodes.push(c);
      }
    }
  }
  getAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attrs, k) ? this.attrs[k] : null; }
  hasAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attrs, k); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  contains(node) {
    let cur = node;
    while (cur) {
      if (cur === this) return true;
      cur = cur.parentElement;
    }
    return false;
  }
  closest(sel) {
    let cur = this;
    while (cur && cur.nodeType === 1) {
      if (sel === '[data-auto-selectable="text"]' && cur.getAttribute('data-auto-selectable') === 'text') return cur;
      cur = cur.parentElement;
    }
    return null;
  }
}

const bg = new FakeEl('div', {}, ['BackgroundText']);
const headerEl = new FakeEl('p', { 'data-auto-selectable': 'text' }, ['DialogHeader']);
const tr = new FakeEl('tr', {}, [
  new FakeEl('td', {}, ['Name']),
  new FakeEl('td', {}, ['Role']),
]);
const btn = new FakeEl('button', {}, ['SaveAction']);
const clickableRow = new FakeEl('div', { 'data-auto-interactive': 'true' }, ['ClickableRow']);
const secret = new FakeEl('div', { 'data-auto-protected': 'true' }, ['TOP_SECRET_KEY']);
const optOut = new FakeEl('span', { 'data-auto-selectable': 'false' }, ['OptOutNote']);
const hidden = new FakeEl('span', {}, ['HiddenNote'], { display: 'none' });
const modal = new FakeEl('div', { role: 'dialog' }, [
  headerEl,
  new FakeEl('table', {}, [tr]),
  btn,
  clickableRow,
  secret,
  optOut,
  hidden,
]);
const docEl = new FakeEl('html', {});
const body = new FakeEl('body', {}, [bg, modal]);

const listeners = new Map();
const listenerCounts = {};
let buttonClicks = 0;
let copiedWrites = [];
let selectionRangeText = '';

const win = {
  getComputedStyle: el => el?._style ?? {},
  getSelection: () => ({
    isCollapsed: selectionRangeText.length === 0,
    toString: () => selectionRangeText,
    removeAllRanges: () => { selectionRangeText = ''; },
    addRange: r => { selectionRangeText = r.text || ''; },
  }),
  navigator: {
    clipboard: {
      writeText: text => { copiedWrites.push(text); return Promise.resolve(); },
    },
  },
};

const doc = {
  defaultView: win,
  documentElement: docEl,
  body,
  contains: el => body.contains(el),
  createRange: () => ({ text: '', selectNodeContents(el) { this.text = el.childNodes.map(c => c.nodeValue || '').join(''); } }),
  querySelectorAll: sel => sel.includes('dialog') ? [modal] : [],
  addEventListener(type, fn) {
    if (!listeners.has(type)) listeners.set(type, []);
    listeners.get(type).push(fn);
    listenerCounts[type] = (listenerCounts[type] || 0) + 1;
  },
};

const isEditableDomTarget = el => el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA');

function dispatch(type, target, extra = {}) {
  const ev = {
    type,
    target,
    key: '',
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    isComposing: false,
    keyCode: 0,
    defaultPrevented: false,
    stopped: false,
    preventDefault() { this.defaultPrevented = true; },
    stopImmediatePropagation() { this.stopped = true; },
    ...extra,
  };
  for (const fn of listeners.get(type) || []) {
    fn(ev);
    if (ev.stopped) break;
  }
  if (type === 'click' && !ev.stopped && target === btn) {
    buttonClicks += 1;
  }
  return ev;
}

const fn = new Function('isEditableDomTarget', 'window', `${slice}\nreturn { installCheckedDisplayTextSelection };`);
const { installCheckedDisplayTextSelection } = fn(isEditableDomTarget, win);

// Idempotent install + full pointer/touch coverage
installCheckedDisplayTextSelection(doc);
const countAfterFirst = { ...listenerCounts };
installCheckedDisplayTextSelection(doc);
assert.deepStrictEqual(listenerCounts, countAfterFirst, 'must install listeners once per doc');
for (const evName of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu', 'auxclick', 'touchstart', 'touchmove', 'touchend']) {
  assert.strictEqual(listenerCounts[evName], 1, `missing capture listener for ${evName}`);
}

// Ctrl+A (single block) -> Ctrl+Shift+A -> Ctrl+C MUST copy modal cross-block text, NOT stale single-block!
dispatch('mousedown', headerEl);
dispatch('keydown', headerEl, { ctrlKey: true, key: 'a' });
assert.strictEqual(selectionRangeText, 'DialogHeader');
dispatch('keydown', headerEl, { ctrlKey: true, shiftKey: true, key: 'A' });
assert.strictEqual(selectionRangeText, '', 'Ctrl+Shift+A must clear old native range');
assert.strictEqual(docEl.getAttribute('data-auto-cross-block'), 'active');

// Ctrl+Shift+C must NOT be intercepted (reserved for DevTools / terminal).
const shiftC = dispatch('keydown', body, { ctrlKey: true, shiftKey: true, key: 'C' });
assert.strictEqual(shiftC.defaultPrevented, false);

dispatch('keydown', body, { ctrlKey: true, key: 'c' });
assert.strictEqual(copiedWrites.length, 1);
assert.strictEqual(copiedWrites[0], 'DialogHeader\nName\tRole');

// Live DOM mutation invalidates active cross-block snapshot before Ctrl+C -> 0 writes!
headerEl.childNodes[0].nodeValue = 'MutatedHeader';
dispatch('keydown', body, { ctrlKey: true, key: 'c' });
assert.strictEqual(copiedWrites.length, 1, 'mutated DOM must invalidate stale cross-block copy');
assert.strictEqual(docEl.getAttribute('data-auto-cross-block'), null);

// Pickup mode blocks click, dblclick, contextmenu, pointerup, touchstart (zero accidental activation).
dispatch('keydown', body, { ctrlKey: true, shiftKey: true, key: 'X' });
assert.strictEqual(docEl.getAttribute('data-auto-text-pickup'), 'active');
for (const evName of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu', 'touchstart']) {
  const ev = dispatch(evName, btn);
  assert.strictEqual(ev.stopped, true, `${evName} must be intercepted in pickup mode`);
}
assert.strictEqual(buttonClicks, 0);
dispatch('keydown', body, { ctrlKey: true, key: 'c' });
assert.strictEqual(copiedWrites.length, 2);
assert.strictEqual(copiedWrites[1], 'SaveAction');
assert.strictEqual(docEl.getAttribute('data-auto-text-pickup'), null);

// Click restored after auto-exit.
dispatch('click', btn);
assert.strictEqual(buttonClicks, 1);

// Pickup mode live protection mutation before Ctrl+C -> 0 writes!
dispatch('keydown', body, { ctrlKey: true, shiftKey: true, key: 'X' });
dispatch('mousedown', btn);
btn.setAttribute('data-auto-protected', 'true');
dispatch('keydown', body, { ctrlKey: true, key: 'c' });
assert.strictEqual(copiedWrites.length, 2, 'newly protected node must not copy in pickup mode');
btn.removeAttribute('data-auto-protected');

// Escape exits pickup cleanly and restores clicks.
dispatch('keydown', body, { key: 'Escape' });
assert.strictEqual(docEl.getAttribute('data-auto-text-pickup'), null);
dispatch('click', btn);
assert.strictEqual(buttonClicks, 2);

console.log('V06_WEB_CHECKED_PARITY=OK');
"#;

    let output = Command::new("node")
        .env("JS_PATH", &js_path)
        .arg("-e")
        .arg(script)
        .output()
        .expect("node must be available to run V-06 checked_widget_view.js parity test");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "V-06 JS parity failed:\nstdout={stdout}\nstderr={stderr}"
    );
    assert!(
        stdout.contains("V06_WEB_CHECKED_PARITY=OK"),
        "missing V06 marker:\nstdout={stdout}"
    );
}
