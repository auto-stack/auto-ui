// ---- PLAN-120（T-06，G5）：浏览器面 FileDialog 宿主泵 ---------------------
// 桌面面由 Rust `CheckedFileDialogIo` 驱动（宿主读子件 model 的
// `fd_command`/`fd_view`/`fd_event` 邮箱）；Vue 面没有 VmBridge，这里对同一
// 组邮箱做最小实现：虚拟工程树（`__AUTO_UI_FILES`）+ 保存/打开模式的
// confirm/cancel/name/navigate/enter/toggle。投影字段与 DialogModel 的
// camelCase 投影一致，子件 Tick 按原协议消费。
function fileDialogState() {
  return {
    session: 0,
    active: false,
    loading: false,
    dir: '/project',
    pathInput: '/project',
    home: '/project',
    name: '',
    mode: 'openFile',
    config: null,
    selected: new Set(),
    page: 0,
    pageCount: 1,
    overwrite: null,
    error: null,
  };
}

function fileDialogListing(dir) {
  const files = globalThis.__AUTO_UI_FILES ?? {};
  const prefix = dir.endsWith('/') ? dir : dir + '/';
  const dirs = new Map();
  const rows = [];
  for (const [path, text] of Object.entries(files)) {
    if (!path.startsWith(prefix)) continue;
    const rel = path.slice(prefix.length);
    const cut = rel.indexOf('/');
    if (cut !== -1) {
      const name = rel.slice(0, cut);
      dirs.set(name, { id: prefix + name, name, path: prefix + name, isDir: true, size: 0, sizeLabel: '', selected: false });
      continue;
    }
    const size = String(text).length;
    rows.push({ id: path, name: rel, path, isDir: false, size, sizeLabel: `${size} B`, selected: false });
  }
  return [...dirs.values()].sort((a, b) => a.name.localeCompare(b.name))
    .concat(rows.sort((a, b) => a.name.localeCompare(b.name)));
}

function fileDialogResolve(state) {
  if (state.mode === 'saveFile' || state.mode === 'saveFileMulti') {
    const raw = String(state.name).trim() || 'untitled.at';
    const dir = state.dir.endsWith('/') ? state.dir : state.dir + '/';
    return { path: dir + raw, name: raw };
  }
  const first = [...state.selected][0];
  return first === undefined ? null : { path: first, name: first.split('/').pop() };
}

function fileDialogApply(state, command) {
  const op = command === null || typeof command !== 'object' ? null : command.op;
  if (op === 'open') {
    const config = command.config ?? {};
    state.config = config;
    state.session = command.seq ?? 0;
    state.active = true;
    state.mode = config.selectionMode ?? 'openFile';
    state.dir = String(config.initialDirectory ?? '/project') || '/project';
    state.home = state.dir;
    state.pathInput = state.dir;
    state.name = String(config.defaultFileName ?? '');
    state.selected.clear();
    state.overwrite = null;
    state.error = null;
    return null;
  }
  if (op === 'cancel' || op === 'requestClose') {
    if (!state.active) return null;
    state.active = false;
    return { kind: 'cancelled', payload: '' };
  }
  if (op === 'confirm') {
    if (!state.active) return null;
    const file = fileDialogResolve(state);
    if (file === null) {
      state.error = { code: 'file-dialog.selection', message: 'select a file first', recoverable: true };
      return null;
    }
    state.active = false;
    return {
      kind: 'accepted',
      payload: JSON.stringify({ files: [{ path: file.path, name: file.name, size: 0 }] }),
    };
  }
  if (!state.active) return null;
  if (op === 'name' || op === 'saveName') {
    state.name = String(command.value ?? '');
    return null;
  }
  if (op === 'input') {
    state.pathInput = String(command.value ?? '');
    state.dir = state.pathInput;
    return null;
  }
  if (op === 'navigate') {
    state.dir = String(command.path ?? state.dir) || '/';
    state.pathInput = state.dir;
    state.selected.clear();
    return null;
  }
  if (op === 'up') {
    state.dir = state.dir.replace(/\/[^/]+$/, '') || '/';
    state.pathInput = state.dir;
    return null;
  }
  if (op === 'home') {
    state.dir = state.home;
    state.pathInput = state.home;
    return null;
  }
  if (op === 'toggle') {
    const id = String(command.id ?? '');
    if (state.selected.has(id)) state.selected.delete(id);
    else state.selected.add(id);
    return null;
  }
  if (op === 'enter') {
    const row = fileDialogListing(state.dir).find(entry => entry.id === command.id);
    if (row !== undefined && row.isDir) {
      state.dir = row.id;
      state.pathInput = row.id;
      state.selected.clear();
    } else if (row !== undefined) {
      state.selected.add(row.id);
    }
    return null;
  }
  if (op === 'clear') {
    state.selected.clear();
    return null;
  }
  if (op === 'refresh' || op === 'page' || op === 'filter' || op === 'hidden' || op === 'selectCurrent') {
    if (op === 'page') state.page = Math.max(0, Number(command.index) || 0);
    return null;
  }
  return null;
}

function fileDialogProjection(state) {
  const rows = state.active ? fileDialogListing(state.dir).map(row => ({ ...row, selected: state.selected.has(row.id) })) : [];
  const config = state.config ?? {};
  return {
    session: state.session,
    active: state.active,
    loading: state.loading,
    currentDirectory: state.dir,
    pathInput: state.pathInput,
    parent: state.dir === '/' ? null : (state.dir.replace(/\/[^/]+$/, '') || '/'),
    home: state.home,
    roots: [state.home],
    nameQuery: '',
    activeFilterId: config.activeFilterId ?? '',
    showHidden: Boolean(config.showHidden),
    entries: rows,
    totalEntries: rows.length,
    visibleEntries: rows.length,
    visibleFileCount: rows.filter(row => !row.isDir).length,
    page: state.page,
    pageCount: state.pageCount,
    selectedCount: state.selected.size,
    selectedPaths: [...state.selected],
    canAccept: state.active && (state.mode !== 'saveFile' || String(state.name).trim() !== ''),
    mode: state.mode,
    saveName: state.name,
    overwrite: state.overwrite,
    error: state.error,
  };
}

function pumpFileDialogs(frame, slots) {
  if (frame === null || frame === undefined) return;
  const text = value => (typeof value === 'string' ? value : a2x_str_utf8(value));
  const owned = value => a2x_str_to_owned(a2x_str_lit(String(value)));
  for (const context of frame.models.values()) {
    const model = context.model;
    if (model === null || typeof model !== 'object' || !('fd_command' in model) || !('fd_view' in model) || !('fd_event' in model)) {
      continue;
    }
    let slot = context.fileDialogHost;
    if (slot === undefined) {
      // The render context is rebuilt while the child instance persists, so the
      // slot lives in a path-keyed map (the dialog identity is its mount path).
      const key = context.path ?? 'root';
      slot = slots.get(key);
      if (slot === undefined) {
        slot = { lastCommand: '', state: fileDialogState() };
        slots.set(key, slot);
      }
      context.fileDialogHost = slot;
    }
    let command = '';
    try {
      command = text(model.fd_command);
    } catch {
      command = '';
    }
    if (command !== '' && command !== slot.lastCommand) {
      slot.lastCommand = command;
      let parsed = null;
      try {
        parsed = JSON.parse(command);
      } catch {
        parsed = null;
      }
      if (parsed !== null) {
        try {
          const event = fileDialogApply(slot.state, parsed);
          if (event !== null) model.fd_event = owned(JSON.stringify(event));
        } catch {
          // A malformed host reply must not take the whole frame down.
        }
      }
    }
    const view = JSON.stringify(fileDialogProjection(slot.state));
    let previous = '';
    try {
      previous = text(model.fd_view);
    } catch {
      previous = '';
    }
    if (previous !== view) model.fd_view = owned(view);
  }
}

function checkedViewItems(tape) {
  const cells = tape.items;
  const root = { children: [] };
  const stack = [root];
  const timers = [];
  let index = 0;
  const next = () => {
    if (index === cells.length) throw new Error('ace.widget.view: truncated output');
    return a2x_str_utf8(cells[index++]);
  };
  while (index < cells.length) {
    const current = stack[stack.length - 1];
    const operation = next();
    if (operation.startsWith('\u001fE\u001f')) {
      const sep = operation.indexOf('\u001f', 3);
      if (sep < 0) throw new Error('ace.widget.view: invalid element header');
      const element = {
        tag: operation.slice(3, sep),
        site: operation.slice(sep + 1),
        properties: new Map(),
        events: [],
        children: [],
      };
      current.children.push(element);
      stack.push(element);
    } else if (operation.startsWith('\u001fX\u001f')) {
      const tag = operation.slice(3);
      if (stack.length <= 1 || stack.pop().tag !== tag) {
        throw new Error('ace.widget.view: unbalanced elements');
      }
    } else if (operation === 'element') {
      const element = { tag: next(), site: next(), properties: new Map(), events: [], children: [] };
      current.children.push(element);
      stack.push(element);
    } else if (operation === 'text') {
      current.children.push(next());
    } else if (operation === 'timer' && stack.length === 1) {
      const message = next();
      const everyMs = Number(next());
      if (!Number.isInteger(everyMs) || everyMs < 1 || everyMs > 2147483647) {
        throw new Error('ace.widget.timer: invalid interval');
      }
      timers.push({ message, everyMs });
    } else if (operation === 'end') {
      if (stack.length <= 1 || stack.pop().tag !== next()) {
        throw new Error('ace.widget.view: unbalanced elements');
      }
    } else if (stack.length === 1) {
      throw new Error(`ace.widget.view: '${operation}' outside an element`);
    } else if (operation.startsWith('\u001fP\u001f')) {
      current.properties.set(operation.slice(3), next());
    } else if (operation === 'loop-key') {
      current.loopKey = next();
    } else if (operation === 'property') {
      current.properties.set(next(), next());
    } else if (operation === 'value-field') {
      current.valueField = next();
    } else if (operation === 'label') {
      current.children.push(next());
    } else if (operation === 'image-surface-event') {
      const kind = next();
      const message = next();
      if (!isCheckedImageSurface(current.tag) || (kind !== 'onwheel' && kind !== 'onpan')) {
        throw new Error('ace.widget.view: invalid image surface event');
      }
      const types = kind === 'onwheel' ? ['f32'] : ['f32', 'f32', 'str'];
      current.events.push({ kind, message, types, values: [], imageInput: true });
        // Both opcodes use the same scalar payload. Captured values belong
    // to this render: dispatchActions rejects callbacks from stale frames.
    } else if (operation === 'event' || operation === 'view-event') {
      const event = { kind: next(), message: next(), types: [], values: [] };
      const count = Number(next());
      if (!Number.isInteger(count) || count < 0 || count * 2 > cells.length - index) {
        throw new Error('ace.widget.view: invalid event arity');
      }
      for (let argument = 0; argument < count; argument += 1) {
        const type = next();
        const value = next();
        if (type === 'input-text') {
          if (event.inputText !== undefined || value !== '' ||
            !['input', 'textarea'].includes(current.tag) || event.kind !== 'oninput') {
            throw new Error('ace.widget.view: invalid input event placeholder');
          }
          event.inputText = argument;
          event.types.push('str');
        } else {
          event.types.push(widgetScalarType(type));
        }
        event.values.push(value);
      }
      current.events.push(event);
    } else {
      throw new Error(`ace.widget.view: unknown operation '${operation}'`);
    }
  }
  if (stack.length !== 1) throw new Error('ace.widget.view: incomplete elements');
  return root.children;
}

function widgetScalarType(type) {
  if (type === 'str' || type === 'Str') return 'str';
  if (type === 'int' || type === 'i32') return 'i32';
  if (type === 'bool') return 'bool';
  if (type === 'float' || type === 'f32') return 'f32';
  throw new Error(`ace.widget.payload: unsupported type '${type}'`);
}

function widgetScalar(type, value) {
  if (type === 'str' && typeof value === 'string') return a2x_str_to_owned(a2x_str_lit(value));
  if (type === 'bool' && (value === 'true' || value === 'false')) return value === 'true';
  if (type === 'f32' && typeof value === 'number' && Number.isFinite(value)) return Math.fround(value);
  if (type === 'i32' && /^-?\d+$/.test(value)) {
    const number = Number(value);
    if (Number.isInteger(number) && number >= -2147483648 && number <= 2147483647) return number;
  }
  throw new Error(`ace.widget.payload: invalid ${type} value`);
}

function widgetInputs(inputs) {
  // Checked scalar text parameters transfer ownership into each call.
  return inputs.map(value => value instanceof A2xOwnedStr ? a2x_str_clone(value) : value);
}

function widgetArguments(context) {
  const args = widgetInputs(context.inputs);
  if (context.definition.init !== null) args.push(context.model);
  return args;
}

function checkedCanvasTexts(model, name) {
  const list = model === null || model === undefined ? undefined : model[name];
  if (list === undefined || list === null || !Array.isArray(list.items)) return [];
  // 模型里的 owned Str 读取按转移语义记：先 clone 再解码（否则 use-after-free）。
  return list.items.map(item => (typeof item === 'string' ? item : a2x_str_utf8(a2x_str_clone(item))));
}

function checkedCanvasNumber(parts, index, fallback) {
  const value = Number(parts[index]);
  return Number.isFinite(value) ? value : fallback;
}

function checkedCanvasNodes(texts) {
  const nodes = [];
  for (const text of texts) {
    if (!text) continue;
    const parts = text.split(',').map(part => part.trim());
    if (parts.length < 5 || !parts[0]) continue;
    const x = Number(parts[1]);
    const y = Number(parts[2]);
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    nodes.push({ id: parts[0], x, y, shape: parts[3].toLowerCase() === 'rect' ? 'rect' : 'circle',
      color: parts[4] || '#3b82f6', v: parts.slice(5) });
  }
  return nodes;
}

function checkedCanvasHit(nodes, x, y) {
  for (let index = nodes.length - 1; index >= 0; index -= 1) {
    const node = nodes[index];
    if (node.shape === 'rect') {
      const w = checkedCanvasNumber(node.v, 0, 40);
      const h = checkedCanvasNumber(node.v, 1, w);
      if (Math.abs(x - node.x) <= w / 2 && Math.abs(y - node.y) <= h / 2) return node.id;
    } else {
      const r = checkedCanvasNumber(node.v, 0, 16);
      const dx = x - node.x;
      const dy = y - node.y;
      if (dx * dx + dy * dy <= r * r) return node.id;
    }
  }
  return null;
}

function checkedCanvasDraw(canvas, scene) {
  const context = canvas.getContext('2d');
  if (context === null) return;
  const width = canvas.width;
  const height = canvas.height;
  context.clearRect(0, 0, width, height);
  context.fillStyle = scene.clear;
  context.fillRect(0, 0, width, height);
  context.lineCap = 'round';
  context.lineJoin = 'round';
  for (const stroke of scene.strokes) {
    context.strokeStyle = stroke.color;
    context.lineWidth = stroke.width;
    context.beginPath();
    stroke.points.forEach(([x, y], index) => {
      if (index === 0) context.moveTo(x, y);
      else context.lineTo(x, y);
    });
    context.stroke();
  }
  for (const edge of scene.edges) {
    context.strokeStyle = edge.color;
    context.lineWidth = edge.width;
    context.beginPath();
    context.moveTo(edge.x1, edge.y1);
    context.lineTo(edge.x2, edge.y2);
    context.stroke();
  }
  for (const node of scene.nodes) {
    context.fillStyle = node.color;
    if (node.shape === 'rect') {
      const w = checkedCanvasNumber(node.v, 0, 40);
      const h = checkedCanvasNumber(node.v, 1, w);
      context.fillRect(node.x - w / 2, node.y - h / 2, w, h);
    } else {
      const r = checkedCanvasNumber(node.v, 0, 16);
      context.beginPath();
      context.arc(node.x, node.y, r, 0, Math.PI * 2);
      context.fill();
    }
  }
  for (const label of scene.labels) {
    context.fillStyle = label.color;
    context.font = `${label.size}px sans-serif`;
    context.fillText(label.text, label.x, label.y);
  }
}

function checkedCanvasScene(model, name) {
  const texts = suffix => checkedCanvasTexts(model, `${name}_${suffix}`);
  const meta = texts('meta');
  const strokes = [];
  texts('pts').forEach((text, index) => {
    if (!text) return;
    const points = text.split('|').map(pair => pair.split(',')).filter(pair => pair.length === 2)
      .map(([x, y]) => [Number(x), Number(y)]).filter(([x, y]) => Number.isFinite(x) && Number.isFinite(y));
    if (points.length === 0) return;
    const pieces = (meta[index] ?? '').split(',');
    strokes.push({ points, color: pieces[0] || '#111827',
      width: Number(pieces[1]) > 0 ? Number(pieces[1]) : 3, eraser: pieces[2] === '1' });
  });
  const edges = texts('edges').map(text => text.split(',').map(part => part.trim()))
    .filter(parts => parts.length >= 4 && parts.slice(0, 4).every(part => Number.isFinite(Number(part))))
    .map(parts => ({ x1: Number(parts[0]), y1: Number(parts[1]), x2: Number(parts[2]), y2: Number(parts[3]),
      color: parts[4] || '#9ca3af', width: Number(parts[5]) > 0 ? Number(parts[5]) : 2 }));
  const labels = texts('labels').map(text => {
    const parts = text.split(',');
    if (parts.length < 3) return null;
    const x = Number(parts[0]);
    const y = Number(parts[1]);
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    return { x, y, text: parts.slice(2, parts.length - 2).join(',') || parts[2],
      color: parts.length >= 5 ? parts[parts.length - 2] : '#111827',
      size: parts.length >= 5 && Number(parts[parts.length - 1]) > 0 ? Number(parts[parts.length - 1]) : 12 };
  }).filter(label => label !== null);
  return { nodes: checkedCanvasNodes(texts('nodes')), strokes, edges, labels };
}

function checkedCanvasNode(element, owner, frame, path, dispatch) {
  const size = widgetExtent(element.properties.get('coords')) ?? [320, 320];
  const [width, height] = size;
  const sceneName = element.properties.get('scene');
  const clear = element.properties.get('clear') ?? '#ffffff';
  const classes = element.properties.get('style') ?? '';
  const scene = sceneName === undefined ? { nodes: [], strokes: [], edges: [], labels: [] }
    : { clear, ...checkedCanvasScene(owner.model, sceneName) };
  const paint = ({ el }) => checkedCanvasDraw(el, scene);
  const hitEvent = element.events.find(event => event.kind.toLowerCase() === 'onhit');
  const onHit = domEvent => {
    if (hitEvent === undefined) return;
    const rect = domEvent.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const x = (domEvent.clientX - rect.left) * (width / rect.width);
    const y = (domEvent.clientY - rect.top) * (height / rect.height);
    const id = checkedCanvasHit(scene.nodes, x, y);
    if (id === null) return;
    const action = checkedWidgetAction(owner, { ...hitEvent, types: ['str'], values: [id] }, true);
    dispatch(frame, action);
  };
  return h('canvas', {
    key: path,
    class: classes,
    width,
    height,
    style: { width: `${width}px`, height: `${height}px` },
    onVnodeMounted: paint,
    onVnodeUpdated: paint,
    onClick: onHit,
  });
}

function checkedWidgetAction(context, event, acceptsInputValue = false, typesOverride = event.types) {
  let message = event.message;
  for (let owner = context; owner !== null; owner = owner.parent) {
    if (Object.hasOwn(owner.definition.handlers, message)) {
      if (owner.definition.contextHandler === message) {
        throw new Error('ace.widget.context: only the host can deliver widget context');
      }
      if (owner.definition.viewportHandler === message) {
        throw new Error('ace.widget.viewport: only the host can deliver the widget viewport');
      }
      const handler = owner.definition.handlers[message];
      const implicitInputValue = acceptsInputValue && handler.types.length !== 0;
      const inputValue = event.inputText ?? (implicitInputValue ? 0 : null);
      const types = implicitInputValue ? ['str'] : typesOverride;
      if (handler.types.length !== types.length ||
          handler.types.some((type, index) => widgetScalarType(type) !== types[index])) {
        throw new Error(`ace.widget.payload: mismatched arguments for '${message}'`);
      }
      return { path: owner.path, handler, types, values: event.values, inputValue };
    }
    if (!Object.hasOwn(owner.channels, message)) break;
    message = owner.channels[message];
  }
  throw new Error(`ace.widget.event: no checked receiver for '${event.message}'`);
}

// PLAN-1135: a widget that binds "widget:viewport" marks its scroll container with
// `row-height` (pixels per row of items, required), `viewport-cols` (items per row;
// absent means the grid's own breakpoints) and `list-top` (pixels between the scroll
// content top and the first row). The host reads the scroll geometry and delivers the
// visible item range to the bound handler as one str whenever the range moves or the
// widget's frame changes (a widget cannot send from a watch).
function checkedViewportColumns(declared) {
  if (Number.isInteger(declared) && declared > 0) return declared;
  const width = globalThis.innerWidth ?? 0;
  return width >= 1024 ? 3 : width >= 640 ? 2 : 1;
}

function checkedVisibleRange(offset, viewportH, contentH, pitch, cols, listTop) {
  if (!(Number.isFinite(pitch) && pitch > 0 && Number.isFinite(offset) &&
      Number.isFinite(viewportH) && viewportH > 0 && cols > 0)) return null;
  const first = Math.max(0, Math.floor((offset - listTop) / pitch));
  const contentRows = Math.max(0, Math.ceil((contentH - listTop) / pitch));
  const last = Math.min(Math.max(first, Math.ceil((offset + viewportH - listTop) / pitch)), contentRows);
  return [Math.min(first, last) * cols, last * cols];
}

function checkedViewportHooks(frame, owner, element, dispatch, currentFrame) {
  const message = owner.definition.viewportHandler;
  // The container's utilities may be spelled in `style` or in `class`.
  const style = `${element.properties.get('style') ?? ''} ${element.properties.get('class') ?? ''}`;
  if (message === null || !/\boverflow-(?:auto|y-auto)\b/.test(style)) return null;
  const handler = owner.definition.handlers[message];
  if (handler === undefined || handler.types.length !== 1 || widgetScalarType(handler.types[0]) !== 'str') {
    throw new Error(`ace.widget.viewport: '${message}' must take one str`);
  }
  const pitch = Number(element.properties.get('row-height'));
  if (!(Number.isFinite(pitch) && pitch > 0)) {
    throw new Error('ace.widget.viewport: the scroll container needs a positive row-height');
  }
  const declared = Number(element.properties.get('viewport-cols'));
  const listTop = Number(element.properties.get('list-top') ?? 0) || 0;
  // The widget's logical length; the scroll height of a partly loaded page would
  // otherwise read as one row too many.
  const count = Number(element.properties.get('item-count') ?? 0) || 0;
  return {
    onVnodeMounted: ({ el }) => {
      const link = el.__a2xViewport = {
        frame: null, action: null, last: null, fed: null, observer: null,
        // The frame the last delivery left behind is the one to compare against.
        report: () => {
          if (link.frame === null || link.frame !== currentFrame()) return;
          const cols = checkedViewportColumns(declared);
          const range = checkedVisibleRange(el.scrollTop, el.clientHeight, el.scrollHeight, pitch, cols, listTop);
          if (range === null) return;
          if (count > 0) range[1] = Math.min(range[1], count);
          range[0] = Math.min(range[0], range[1]);
          const payload = JSON.stringify({
            start: range[0], end: range[1], offset: el.scrollTop,
            viewportH: el.clientHeight, contentH: el.scrollHeight, cols,
          });
          if (payload === link.last && link.frame === link.fed) return;
          link.last = payload;
          dispatch(link.frame, { ...link.action, values: [payload] });
          link.fed = currentFrame();
        },
      };
      const retarget = () => {
        link.frame = currentFrame();
        link.action = { path: owner.path, handler, types: ['str'], values: null, inputValue: null };
      };
      link.retarget = retarget;
      el.addEventListener('scroll', link.report, { passive: true });
      link.observer = new ResizeObserver(() => link.report());
      link.observer.observe(el);
      retarget();
      link.report();
    },
    // A redraw rebinds the hook; keep following the widget's current frame.
    onVnodeUpdated: ({ el }) => {
      const link = el.__a2xViewport;
      if (link === undefined) return;
      link.retarget();
      queueMicrotask(link.report);
    },
    onVnodeBeforeUnmount: ({ el }) => {
      const link = el.__a2xViewport;
      if (link === undefined) return;
      el.removeEventListener('scroll', link.report);
      link.observer?.disconnect();
      link.frame = null;
      delete el.__a2xViewport;
    },
  };
}

function checkedSvgNode(element) {
  const { tag, properties, children } = element;
  if (!aceSvgTags.has(tag)) throw new Error(`source.age.sfc-svg: unsupported SVG tag '${tag}'`);
  if (element.events.length !== 0) throw new Error(`source.age.sfc-svg: unsupported event on SVG '${tag}'`);
  const props = {};
  if (tag === 'svg') props.xmlns = aceSvgNamespace;
  for (const [key, value] of properties) {
    if (key === 'xmlns' && value === aceSvgNamespace) continue;
    if (!aceSvgProperties.has(key)) throw new Error(`source.age.sfc-svg: unsupported '${key}' on SVG '${tag}'`);
    if (key !== 'style' && key !== 'text') props[key] = value;
  }
  props.class = [properties.get('class'), properties.get('style')];
  const textOnly = tag === 'text' || tag === 'title' || tag === 'desc';
  const content = children.map(child => typeof child !== 'string'
    ? checkedSvgNode(child)
    : textOnly ? child : h('text', child));
  const label = properties.get('text');
  if (content.length === 0 && label !== undefined) content.push(label);
  return h(tag, props, content);
}

function widgetExtent(coords) {
  if (coords === undefined) return null;
  const size = coords.split(/[xX]/).map(value => Math.fround(Number(value.trim())));
  return size.length === 2 && size.every(value => Number.isFinite(value) && value > 0) ? size : null;
}

function logicalBoxStyle(coords, classes) {
  const size = widgetExtent(coords);
  if (size === null) return undefined;
  const utilities = classes.filter(Boolean).join(' ').split(/\s+/);
  if (!utilities.includes('absolute')) return undefined;
  const properties = {};
  const mapping = { left: ['left', 0], right: ['right', 0], w: ['width', 0],
    top: ['top', 1], bottom: ['bottom', 1], h: ['height', 1] };
  for (const token of utilities) {
    const match = /^(left|right|top|bottom|w|h)-\[(-?(?:\d+(?:\.\d+)?|\.\d+))px\]$/.exec(token);
    if (match === null) continue;
    const [property, axis] = mapping[match[1]];
    const percent = Number(match[2]) / size[axis] * 100;
    if (Number.isFinite(percent)) properties[property] = percent + '%';
  }
  return properties;
}

function withWidgetContext(context, model) {
  const message = context.definition.contextHandler;
  if (message === null) return model;
  const width = Math.max(0, Math.min(2147483647, Math.round(globalThis.innerWidth || 0)));
  return context.definition.handlers[message].run(
    ...widgetArguments({ ...context, model }), widgetScalar('str', context.mountToken), width);
}

function checkedOutboundEvents(context, model) {
  const cells = model?.[checkedOutboundField]?.items ?? [];
  const events = [];
  for (let index = 0; index < cells.length;) {
    const message = a2x_str_utf8(cells[index++]);
    if (!Object.hasOwn(context.definition.outbound, message)) {
      throw new Error(`ace.widget.outbound: undeclared message '${message}'`);
    }
    const types = context.definition.outbound[message].map(widgetScalarType);
    if (index + types.length > cells.length) {
      throw new Error(`ace.widget.outbound: incomplete payload for '${message}'`);
    }
    const values = cells.slice(index, index + types.length).map(a2x_str_utf8);
    index += types.length;
    events.push({ message, types, values });
  }
  return events;
}

function* outboundWidgetActions(context, model) {
  for (const event of checkedOutboundEvents(context, model)) {
    if (context.parent === null || !Object.hasOwn(context.channels, event.message)) continue;
    const message = context.channels[event.message];
    yield checkedWidgetAction(context.parent, { ...event, message });
  }
}

function sameWidgetValue(left, right) {
  const pairs = [[left, right]];
  let visited;
  while (pairs.length !== 0) {
    const [before, after] = pairs.pop();
    if (Object.is(before, after)) continue;
    if (before === null || after === null || typeof before !== 'object' || typeof after !== 'object') return false;
    let matches = (visited ??= new WeakMap()).get(before);
    if (matches === undefined) visited.set(before, matches = new WeakSet());
    if (matches.has(after)) continue;
    matches.add(after);
    if (before instanceof A2xOwnedStr && after instanceof A2xOwnedStr) {
      if (a2x_str_utf8(before) !== a2x_str_utf8(after)) return false;
    } else if (before instanceof A2xList && after instanceof A2xList) {
      if (before.items.length !== after.items.length) return false;
      for (const [index, item] of before.items.entries()) pairs.push([item, after.items[index]]);
    } else if (before instanceof A2xDyn && after instanceof A2xDyn) {
      pairs.push([before.type, after.type], [before.value, after.value]);
    } else if (before instanceof A2xObject && after instanceof A2xObject) {
      pairs.push([before.entries, after.entries]);
    } else if (before instanceof Uint8Array && after instanceof Uint8Array) {
      if (before.length !== after.length || !before.every((byte, index) => byte === after[index])) return false;
    } else if (Array.isArray(before) && Array.isArray(after)) {
      if (before.length !== after.length) return false;
      for (const [index, item] of before.entries()) pairs.push([item, after[index]]);
    } else if (Object.getPrototypeOf(before) === Object.prototype &&
               Object.getPrototypeOf(after) === Object.prototype) {
      const fields = Object.keys(before);
      if (fields.length !== Object.keys(after).length) return false;
      for (const field of fields) {
        if (!Object.hasOwn(after, field)) return false;
        pairs.push([before[field], after[field]]);
      }
    } else {
      return false;
    }
  }
  return true;
}

// Only detached Store data crosses page factories, which each own an
// independent checked allocation ledger.
function storeData(value, depth = 0) {
  if (depth > 256) throw new Error('ace.widget.store: value exceeds the transfer depth limit');
  a2x_bill(1);
  const encode = item => storeData(item, depth + 1);
  if (value === null || ['number', 'string', 'boolean', 'bigint'].includes(typeof value)) return value;
  if (value instanceof A2xOwnedStr) return ['text', a2x_str_utf8(value)];
  if (value instanceof A2xList) return ['list', value.elemKind, value.items.map(encode)];
  if (value instanceof A2xVariant) return ['variant', value.disc, encode(value.payload)];
  if (value instanceof A2xDyn) return ['dyn', encode(value.type), encode(value.value)];
  if (value instanceof A2xObject) return ['object', value.entries.map(([key, item]) => [encode(key), encode(item)])];
  if (value instanceof Uint8Array) return ['bytes', value.slice()];
  if (Array.isArray(value)) return ['array', value.map(encode)];
  if (typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype) {
    return ['record', Object.entries(value).map(([key, item]) => [key, encode(item)])];
  }
  throw new Error('ace.widget.store: unsupported checked value');
}

function restoreStoreData(value) {
  a2x_bill(1);
  if (!Array.isArray(value)) return value;
  const [tag, data, payload] = value;
  switch (tag) {
    case 'text': return widgetScalar('str', data);
    case 'bytes': return data.slice();
    case 'array': return data.map(restoreStoreData);
    case 'record': return Object.fromEntries(data.map(([key, item]) => [key, restoreStoreData(item)]));
    case 'list': {
      const list = a2x_list_new(data);
      list.items = payload.map(restoreStoreData);
      return list;
    }
    case 'variant': return new A2xVariant(data, restoreStoreData(payload));
    case 'dyn': return new A2xDyn(restoreStoreData(data), restoreStoreData(payload));
    case 'object': {
      const object = new A2xObject();
      object.entries = data.map(([key, item]) => [restoreStoreData(key), restoreStoreData(item)]);
      return object;
    }
    default: throw new Error('ace.widget.store: malformed value');
  }
}

function widgetEffects() {
  return { focus: [], navigation: [] };
}

function collectWidgetEffects(context, model, effects) {
  for (const target of model?.[checkedFocusField]?.items ?? []) {
    effects.focus.push({ path: context.path, target: a2x_str_utf8(target) });
  }
  const routes = model?.[checkedNavigationField]?.items ?? [];
  for (let index = 0; index < routes.length;) {
    const operation = a2x_str_utf8(routes[index++]);
    if (operation === 'back') effects.navigation.push(null);
    else if (operation === 'push' && index < routes.length) {
      const path = a2x_str_utf8(routes[index++]);
      if (!path.startsWith('/') || path.startsWith('//')) {
        throw new Error('ace.widget.navigation: invalid route ' + path);
      }
      effects.navigation.push(path);
    } else {
      throw new Error('ace.widget.navigation: malformed checked request');
    }
  }
}

function focusTargetId(target) {
  if ((target.startsWith("[id='") && target.endsWith("']")) ||
      (target.startsWith('[id="') && target.endsWith('"]'))) return target.slice(5, -2);
  if (target.startsWith('#')) return target.slice(1);
  return target;
}

function runWidgetWatches(previous, context, effects) {
  const value = (instance, source) => typeof source === 'number' ? instance.inputs[source] : instance.model[source];
  const active = context.definition.watches.filter(watch => previous === undefined
    ? watch.immediate
    : watch.sources.some(source => !sameWidgetValue(value(previous, source), value(context, source))));
  for (const watch of active) {
    context.model = watch.run(...widgetArguments(context));
    collectWidgetEffects(context, context.model, effects);
  }
}

const checkedDomEvents = {
  onmousemove: 'onMousemove',
  onmouseenter: 'onMouseenter',
  onmouseleave: 'onMouseleave',
  onclick: 'onClick',
  ondblclick: 'onDblclick',
  oncontextmenu: 'onContextmenu',
  onfocus: 'onFocus',
  onblur: 'onBlur',
  onkeydown: 'onKeydown',
  oninput: 'onInput',
  // PLAN-120（T-15）：受检编辑器光标/选区变化——无载荷事件，处理器经
  // code_editor_cursor_* / selection_len 读回；textarea 以 select 事件近似。
  oncursor: 'onSelect',
  onchange: 'onChange',
  onenter: 'onKeydown',
  onload: 'onLoad',
  onerror: 'onError',
};

const checkedDomKeys = {
  left: 'ArrowLeft',
  right: 'ArrowRight',
  up: 'ArrowUp',
  down: 'ArrowDown',
  home: 'Home',
  end: 'End',
  enter: 'Enter',
  space: ' ',
  escape: 'Escape',
};

function checkedDomBinding(binding) {
  const [event, ...modifiers] = binding.toLowerCase().split('.');
  const flags = new Set(modifiers);
  const keys = modifiers.filter(modifier => Object.hasOwn(checkedDomKeys, modifier));
  if (!Object.hasOwn(checkedDomEvents, event) || flags.size !== modifiers.length ||
      keys.length > 1 || (keys.length === 1 && event !== 'onkeydown') ||
      modifiers.some(modifier => !keys.includes(modifier) && !['self', 'stop', 'prevent'].includes(modifier))) {
    throw new Error(`ace.widget.event: unsupported binding '${binding}'`);
  }
  return { property: checkedDomEvents[event], key: event === 'onenter' ? 'Enter' : checkedDomKeys[keys[0]], flags };
}

function isCheckedImageSurface(tag) {
  return tag === 'image_surface' || tag === 'image-surface' || tag === 'imagesurface';
}

function checkedImageNode(properties, props, path) {
  const source = properties.get('src');
  const cacheIdentity = properties.get('cache_identity');
  const fit = properties.get('fit') ?? 'contain';
  const numeric = (key, fallback) => {
    const value = Number(properties.get(key));
    return Number.isFinite(value) ? value : fallback;
  };
  const zoom = Math.min(64, Math.max(0.05, numeric('zoom', 1)));
  const width = fit === 'contain' || fit === 'cover' || fit === 'width' ? '100%' : 'auto';
  const height = fit === 'contain' || fit === 'cover' ? '100%' : 'auto';
  const { class: classes, style: viewportStyle, ...imageProps } = props;
  if (cacheIdentity === undefined) {
    imageProps.src = source || undefined;
  } else {
    const binding = { value: [source, cacheIdentity] };
    const update = ({ el }) => vAutoVersionedImage.updated(el, binding);
    imageProps.onVnodeMounted = update;
    imageProps.onVnodeUpdated = update;
    imageProps.onVnodeBeforeUnmount = ({ el }) => vAutoVersionedImage.unmounted(el);
  }
  return h('div', {
    key: path,
    class: ['relative overflow-hidden', classes],
    style: { display: 'grid', placeItems: 'center', overflow: 'hidden', ...viewportStyle },
  }, [h('img', {
    ...imageProps,
    key: JSON.stringify([source, cacheIdentity]),
    alt: properties.get('alt') ?? '',
    draggable: false,
    style: {
      width, height, maxWidth: 'none', maxHeight: 'none', userSelect: 'none',
      touchAction: props.onPointerdown ? 'none' : undefined,
      objectFit: fit === 'cover' ? 'cover' : 'contain',
      filter: properties.get('filter'),
      transform: `translate(${numeric('offset_x', 0)}px, ${numeric('offset_y', 0)}px) rotate(${numeric('rotation', 0)}deg) scale(${zoom})`,
    },
  })]);
}

function checkedPanListeners(samples, enabled, run) {
  function end(event) {
    const element = event.currentTarget;
    const sample = samples.get(element);
    if (sample?.id !== event.pointerId) return;
    samples.delete(element);
    if (element.hasPointerCapture(event.pointerId)) element.releasePointerCapture(event.pointerId);
    run([0, 0, 'end']);
  }
  return [
    ['onPointerdown', event => {
      const element = event.currentTarget;
      if (!enabled() || event.button !== 0 || samples.has(element)) return;
      element.setPointerCapture(event.pointerId);
      samples.set(element, { id: event.pointerId, x: event.clientX, y: event.clientY });
      run([0, 0, 'start']);
    }],
    ['onPointermove', event => {
      const sample = samples.get(event.currentTarget);
      if (sample?.id !== event.pointerId) return;
      const dx = event.clientX - sample.x;
      const dy = event.clientY - sample.y;
      sample.x = event.clientX;
      sample.y = event.clientY;
      if (dx !== 0 || dy !== 0) run([dx, dy, 'move']);
    }],
    ['onPointerup', end], ['onPointercancel', end], ['onLostpointercapture', end],
  ];
}

function checkedElementKey(element) {
  return element.loopKey ?? element.properties.get('key');
}

function checkedWidgetIcon(name) {
  if (Object.hasOwn(aceIcons, name)) return aceIcons[name];
  if (aceDynamicIcons === null || typeof name !== 'string' || !/^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/.test(name)) return null;
  const symbol = name === 'loader-circle' ? 'Loader2' : name.split('-')
    .map(part => part[0].toUpperCase() + part.slice(1)).join('');
  return Object.hasOwn(aceDynamicIcons, symbol) ? aceDynamicIcons[symbol] : null;
}

const suspendedModalInputFocus = new WeakSet();

// PLAN-120（T-06）：受检文本的 `${.field}` 插值——桌面面由 Aura 视图构建器
// 解析（AuraTextContent::Interpolated）；Vue 面在渲染时按模型解析同一条
// 文本模板，保证两端同字面。
function checkedInterpolate(text, model) {
  if (typeof text !== 'string' || !text.includes('${')) return text;
  return text.replace(/\$\{([^}]*)\}/g, (_, expr) => {
    let path = expr.trim();
    if (path.startsWith('.')) path = path.slice(1);
    if (path === '') return '';
    let value = model;
    for (const part of path.split('.')) {
      if (value === null || typeof value !== 'object') return '';
      if (part === 'store' && !Object.hasOwn(value, 'store')) continue;
      value = Object.hasOwn(value, part) ? value[part] : value['st_' + part];
      if (value === undefined) return '';
    }
    if (typeof value === 'object' && value !== null && 'value' in value) value = value.value;
    if (typeof value === 'number' || typeof value === 'boolean' || typeof value === 'string') {
      return String(value);
    }
    return '';
  });
}

// Consume a declarative request once, after this pane and its children have
// been patched. Retain the last applied request on the pane itself so that an
// unrelated redraw does not undo a user's manual scroll. A new revision may
// request the same key again, including after the content arrives late.
function positionCheckedPane(el, controller, key, revision, axis) {
  const applied = el.__a2xScrollRequest;
  if (!controller || !key) {
    delete el.__a2xScrollRequest;
    return;
  }
  if (applied?.controller === controller && applied.key === key && applied.revision === revision) return;
  delete el.__a2xScrollRequest;
  // Keys are arbitrary text. As in PLAN-781, the last match in the nearest
  // owning pane wins. Never scroll a more distant ancestor or a nested pane.
  let target;
  for (const candidate of el.querySelectorAll('[data-scroll-anchor]')) {
    if (candidate.getAttribute('data-scroll-anchor') === key &&
        candidate.closest('[data-scroll-pane]') === el) target = candidate;
  }
  if (!target || !target.getClientRects().length) return;
  const pane = el.getBoundingClientRect();
  const child = target.getBoundingClientRect();
  const delta = (start, size, extent) => size > extent || start < 0 ? start
    : Math.max(0, start + size - extent);
  // Native scroll offsets are clamped by the browser. scrollIntoView would
  // also move the page containing the pane.
  if (axis !== 'x' && axis !== 'horizontal') {
    if (!el.clientHeight) return;
    el.scrollTop += delta(child.top - pane.top - el.clientTop, child.height, el.clientHeight);
  }
  if (axis === 'x' || axis === 'horizontal' || axis === 'both') {
    if (!el.clientWidth) return;
    el.scrollLeft += delta(child.left - pane.left - el.clientLeft, child.width, el.clientWidth);
  }
  el.__a2xScrollRequest = { controller, key, revision };
}

const CHECKED_DISPLAY_TEXT_TAGS = new Set([
  'text', 'span', 'p', 'label', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6',
  'th', 'td', 'table-head', 'table-cell',
  'alert-dialog-title', 'alert-dialog-description', 'dialog-title', 'dialog-description',
  'badge', 'codeblock', 'strong', 'em', 'small',
]);

function isEditableDomTarget(target) {
  return !!(target && (
    target.tagName === 'INPUT' ||
    target.tagName === 'TEXTAREA' ||
    target.isContentEditable ||
    target.closest?.('input, textarea, [contenteditable="true"], [contenteditable=""]')
  ));
}

function hasActiveDisplayTextSelection(doc) {
  const win = doc?.defaultView ?? (typeof window !== 'undefined' ? window : null);
  const sel = win?.getSelection?.();
  return !!(sel && !sel.isCollapsed && sel.toString().length > 0);
}

function isProtectedOrHiddenElement(el, win) {
  let cur = el;
  while (cur && cur.nodeType === 1) {
    const tag = String(cur.tagName || '').toUpperCase();
    if (tag === 'INPUT' && String(cur.getAttribute?.('type') ?? cur.type ?? '').toLowerCase() === 'password') {
      return true;
    }
    if (cur.getAttribute?.('data-auto-protected') === 'true') return true;
    if (cur.hasAttribute?.('hidden')) return true;
    if (cur.getAttribute?.('aria-hidden') === 'true') return true;
    const style = win?.getComputedStyle?.(cur);
    if (style && (style.display === 'none' || style.visibility === 'hidden')) return true;
    cur = cur.parentElement ?? null;
  }
  return false;
}

function isInteractiveElement(el) {
  const tag = String(el?.tagName || '').toUpperCase();
  if (tag === 'BUTTON') return true;
  if (tag === 'A' && el.hasAttribute?.('href')) return true;
  if (el?.getAttribute?.('data-auto-interactive') === 'true') return true;
  const role = el?.getAttribute?.('role');
  return role === 'button' || role === 'menuitem';
}

function activeModalScope(doc) {
  const modals = doc?.querySelectorAll?.('[role="dialog"], [role="alertdialog"], [data-auto-modal="true"]');
  if (modals && modals.length > 0) {
    const win = doc?.defaultView ?? (typeof window !== 'undefined' ? window : null);
    for (let i = modals.length - 1; i >= 0; i -= 1) {
      if (!isProtectedOrHiddenElement(modals[i], win)) {
        return modals[i];
      }
    }
  }
  return doc?.body ?? doc?.documentElement ?? null;
}

function collectCheckedVisibleText(root, includeInteractive, win) {
  if (!root || isProtectedOrHiddenElement(root, win)) return '';
  const blocks = [];
  const walk = node => {
    if (!node) return;
    if (node.nodeType === 3) {
      const value = String(node.nodeValue ?? '').trim();
      if (value) blocks.push(value);
      return;
    }
    if (node.nodeType !== 1) return;
    const tag = String(node.tagName || '').toUpperCase();
    if (tag === 'SCRIPT' || tag === 'STYLE') return;
    if (isProtectedOrHiddenElement(node, win)) return;
    if (!includeInteractive) {
      if (isInteractiveElement(node)) return;
      const selAttr = node.getAttribute?.('data-auto-selectable');
      if (selAttr === 'false' || selAttr === 'none') return;
    }
    if (tag === 'TR') {
      const cells = [];
      for (const child of node.childNodes ?? []) {
        const ctag = String(child?.tagName || '').toUpperCase();
        if (ctag === 'TD' || ctag === 'TH') {
          const cellText = collectCheckedVisibleText(child, includeInteractive, win);
          if (cellText) cells.push(cellText.replace(/\n+/g, ' '));
        }
      }
      if (cells.length > 0) blocks.push(cells.join('\t'));
      return;
    }
    for (const child of node.childNodes ?? []) {
      walk(child);
    }
  };
  walk(root);
  return blocks.join('\n');
}

function installCheckedDisplayTextSelection(doc) {
  if (!doc || doc.__a2xDisplayTextSelectionInstalled) return;
  doc.__a2xDisplayTextSelectionInstalled = true;
  let activeBlock = null;
  let activeCrossBlockText = '';
  let activeCrossBlockSnapshot = '';
  let pickupMode = false;
  let pickupSelectedText = '';
  let pickupTargetEl = null;

  const exitPickup = () => {
    pickupMode = false;
    pickupSelectedText = '';
    pickupTargetEl = null;
    doc.documentElement?.removeAttribute?.('data-auto-text-pickup');
  };

  const clearCrossBlock = () => {
    activeCrossBlockText = '';
    activeCrossBlockSnapshot = '';
    doc.__a2xCrossBlockText = '';
    doc.documentElement?.removeAttribute?.('data-auto-cross-block');
  };

  const interceptPickupPointer = event => {
    if (!pickupMode) return;
    const win = doc.defaultView ?? (typeof window !== 'undefined' ? window : null);
    if (event.type === 'mousedown' || event.type === 'click' || event.type === 'pointerdown' || event.type === 'touchstart') {
      const target = event.target?.nodeType === 1 ? event.target : event.target?.parentElement ?? null;
      const scope = activeModalScope(doc);
      if (target && (!scope?.contains || scope.contains(target)) && !isProtectedOrHiddenElement(target, win)) {
        pickupTargetEl = target;
        pickupSelectedText = collectCheckedVisibleText(target, true, win);
      } else {
        pickupTargetEl = null;
        pickupSelectedText = '';
      }
    }
    event.preventDefault();
    event.stopImmediatePropagation();
  };

  doc.addEventListener('pointerdown', interceptPickupPointer, true);
  doc.addEventListener('pointerup', interceptPickupPointer, true);
  doc.addEventListener('mousedown', event => {
    if (pickupMode) {
      interceptPickupPointer(event);
      return;
    }
    const target = typeof Element !== 'undefined' && event.target instanceof Element
      ? event.target
      : (event.target?.nodeType === 1 ? event.target : event.target?.parentElement ?? null);
    if (isEditableDomTarget(target)) {
      activeBlock = null;
      clearCrossBlock();
      return;
    }
    clearCrossBlock();
    const block = target?.closest?.('[data-auto-selectable="text"]') ?? null;
    activeBlock = block;
  }, true);
  doc.addEventListener('mouseup', interceptPickupPointer, true);
  doc.addEventListener('click', interceptPickupPointer, true);
  doc.addEventListener('dblclick', interceptPickupPointer, true);
  doc.addEventListener('contextmenu', interceptPickupPointer, true);
  doc.addEventListener('auxclick', interceptPickupPointer, true);
  doc.addEventListener('touchstart', interceptPickupPointer, true);
  doc.addEventListener('touchmove', interceptPickupPointer, true);
  doc.addEventListener('touchend', interceptPickupPointer, true);
  doc.addEventListener('focusin', event => {
    if (isEditableDomTarget(event.target)) {
      activeBlock = null;
      clearCrossBlock();
      if (pickupMode) exitPickup();
    }
  }, true);
  doc.addEventListener('keydown', event => {
    if (event.isComposing || event.keyCode === 229) return;
    if (isEditableDomTarget(event.target)) return;
    const win = doc.defaultView ?? (typeof window !== 'undefined' ? window : null);
    const sel = win?.getSelection?.();
    const lowerKey = String(event.key || '').toLowerCase();

    if ((event.ctrlKey || event.metaKey) && event.shiftKey && !event.altKey && lowerKey === 'x') {
      if (pickupMode) {
        exitPickup();
      } else {
        clearCrossBlock();
        pickupMode = true;
        pickupSelectedText = '';
        pickupTargetEl = null;
        doc.documentElement?.setAttribute?.('data-auto-text-pickup', 'active');
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      return;
    }

    if (!event.ctrlKey && !event.metaKey && !event.altKey && event.key === 'Escape') {
      if (pickupMode) {
        exitPickup();
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      if (activeCrossBlockText) {
        clearCrossBlock();
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      if (sel && !sel.isCollapsed && sel.toString().length > 0) {
        sel.removeAllRanges();
        event.preventDefault();
        event.stopImmediatePropagation();
      }
      return;
    }

    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.shiftKey && lowerKey === 'a') {
      const scope = activeModalScope(doc);
      const text = collectCheckedVisibleText(scope, pickupMode, win);
      if (text) {
        if (pickupMode) {
          pickupTargetEl = scope;
          pickupSelectedText = text;
        } else {
          // Clear any existing single-block DOM range so cross-block Ctrl+C never copies stale text.
          sel?.removeAllRanges?.();
          activeCrossBlockText = text;
          activeCrossBlockSnapshot = text;
          doc.__a2xCrossBlockText = text;
          doc.documentElement?.setAttribute?.('data-auto-cross-block', 'active');
        }
        event.preventDefault();
      }
      return;
    }

    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && lowerKey === 'a') {
      if (pickupMode) {
        const scope = activeModalScope(doc);
        pickupTargetEl = scope;
        pickupSelectedText = collectCheckedVisibleText(scope, true, win);
        event.preventDefault();
        return;
      }
      const target = typeof Element !== 'undefined' && event.target instanceof Element
        ? event.target
        : (event.target?.nodeType === 1 ? event.target : null);
      const block = (activeBlock && doc.contains(activeBlock) ? activeBlock : null)
        ?? target?.closest?.('[data-auto-selectable="text"]') ?? null;
      if (block && sel) {
        clearCrossBlock();
        const range = doc.createRange();
        range.selectNodeContents(block);
        sel.removeAllRanges();
        sel.addRange(range);
        event.preventDefault();
      }
      return;
    }

    // Reserve Ctrl/Cmd+Shift+C (DevTools / terminal copy).
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && lowerKey === 'c') {
      const hasNativeRange = !!(sel && !sel.isCollapsed && sel.toString().length > 0);
      if (pickupMode) {
        if (pickupSelectedText && pickupTargetEl) {
          const scope = activeModalScope(doc);
          const stillInScope = !scope?.contains || scope.contains(pickupTargetEl);
          const fresh = stillInScope && !isProtectedOrHiddenElement(pickupTargetEl, win)
            ? collectCheckedVisibleText(pickupTargetEl, true, win)
            : '';
          if (fresh && fresh === pickupSelectedText) {
            win?.navigator?.clipboard?.writeText?.(fresh)?.catch?.(() => {});
            doc.__a2xLastCopiedText = fresh;
            doc.__a2xCopyCount = (doc.__a2xCopyCount ?? 0) + 1;
            exitPickup();
          } else {
            pickupTargetEl = null;
            pickupSelectedText = '';
          }
        }
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      if (activeCrossBlockText && !hasNativeRange) {
        const fresh = collectCheckedVisibleText(activeModalScope(doc), false, win);
        if (fresh && fresh === activeCrossBlockSnapshot) {
          win?.navigator?.clipboard?.writeText?.(fresh)?.catch?.(() => {});
          doc.__a2xLastCopiedText = fresh;
          doc.__a2xCopyCount = (doc.__a2xCopyCount ?? 0) + 1;
        } else {
          clearCrossBlock();
        }
        event.preventDefault();
        event.stopImmediatePropagation();
      }
    }
  }, true);
}

function nativeWidgetNode(element, children, click, close, listeners, focusMarker, path, activation, model, viewport = null, selectionCtx = null) {
  const { tag, properties } = element;
  const props = { key: checkedElementKey(element) === undefined ? undefined : path };
  if (focusMarker !== null) props['data-auto-checked-focus'] = focusMarker;
  if (activation !== null) props['data-auto-route-activation'] = activation.marker;
  for (const name of ['id', 'title', 'aria-label', 'aria-expanded', 'role', 'tabindex']) {
    if (properties.has(name)) props[name] = properties.get(name);
  }
  if (tag === 'label' && properties.has('for')) {
    props.for = properties.get('for');
  }
  const layout = {
    button: 'inline-flex items-center',
    col: 'flex flex-col',
    row: 'flex flex-row',
    grid: 'grid',
    spacer: 'flex-1',
    scroll: 'overflow-y-auto',
    'preview-card': 'w-full min-w-0 border rounded-md p-4',
    sidebar_provider: 'flex',
    sidebar_content: 'min-h-0 flex-1 overflow-auto',
    sidebar_group: 'relative flex w-full min-w-0 flex-col p-2',
    sidebar_group_label: 'flex h-8 items-center px-2 text-xs font-medium text-muted-foreground',
    sidebar_group_content: 'w-full text-sm',
    sidebar_menu: 'flex w-full min-w-0 flex-col gap-1',
    sidebar_menu_item: 'relative',
    sidebar_menu_button: 'flex w-full items-center gap-2 rounded-md p-2 text-sm hover:bg-accent [&>svg]:size-4',
    'alert-dialog-header': 'flex flex-col gap-2',
    'alert-dialog-title': 'text-lg font-semibold',
    'alert-dialog-description': 'text-sm text-muted-foreground',
    'alert-dialog-footer': 'flex justify-end gap-2',
    'alert-dialog-cancel': 'rounded-md border border-input px-4 py-2 text-sm',
    'alert-dialog-action': 'rounded-md bg-primary px-4 py-2 text-sm text-primary-foreground',
    'dialog-content': 'flex max-w-full flex-col gap-4 rounded-lg border bg-background p-5 text-foreground shadow-lg',
    'dialog-header': 'flex flex-col gap-2',
    'dialog-title': 'text-lg font-semibold',
    'dialog-description': 'text-sm text-muted-foreground',
    'dialog-footer': 'flex justify-end gap-2',
    // PLAN-120（T-06）：声明式 menubar 族与 toolbar——与 Iced 受检面同族。
    menubar: 'flex items-center gap-1',
    toolbar: 'flex items-center gap-1',
    'menubar-content': 'absolute left-0 z-50 mt-1 min-w-48 rounded-md border bg-background p-1 shadow-md',
    'menubar-item': 'flex w-full items-center gap-2 rounded-md px-2 py-1 text-sm hover:bg-accent text-left',
    'menubar-checkbox-item': 'flex w-full items-center gap-2 rounded-md px-2 py-1 text-sm hover:bg-accent text-left',
    'menubar-label': 'px-2 py-1 text-xs font-medium text-muted-foreground',
    badge: 'inline-flex items-center rounded-full border px-2 py-0.5 text-xs',
    progress: 'w-full h-2 rounded',
  };
  // PLAN-132：未写 style/class 的元素取共用默认表（aceBaseDefaults，与 Iced 投影同一
  // 来源）；写了则整体替换默认值。按钮按 variant × size 查预设，裸按钮无预设。
  const explicit = properties.has('style') || properties.has('class');
  const sharedDefault = explicit ? undefined : aceBaseDefaults[tag];
  const buttonClasses = tag === 'button' && !explicit
    ? aceButtonPresets[`${properties.get('variant') ?? ''}|${properties.get('size') ?? ''}`] || undefined
    : undefined;
  // PLAN-132（AC-05）：可聚焦控件带共用焦点环（aceFocusRing，与模板通道同一来源）；
  // 禁用控件不响应指针并压暗。input/textarea/checkbox 的布尔与字面量属性在下方各自落 DOM。
  const flagged = name => properties.get(name) === true || properties.get(name) === 'true';
  const ring = aceFocusRing[tag];
  props.class = [
    sharedDefault ?? layout[tag], buttonClasses, properties.get('style'), properties.get('class'),
    ...(ring ? [ring] : []),
    ...(flagged('disabled') ? ['disabled:pointer-events-none disabled:opacity-50'] : []),
  ];
  if (properties.has('scroll-anchor')) props['data-scroll-anchor'] = properties.get('scroll-anchor');
  if (viewport !== null) Object.assign(props, viewport);
  if (tag === 'scroll-pane') {
    const axis = properties.get('axis') ?? properties.get('direction') ?? 'y';
    const controller = properties.get('controller');
    const target = properties.get('anchor-target');
    const revision = properties.get('anchor-revision');
    props.class.push(axis === 'x' || axis === 'horizontal' ? 'overflow-x-auto'
      : axis === 'both' ? 'overflow-auto' : 'overflow-y-auto');
    props.key = path;
    props['data-scroll-pane'] = '1';
    if (controller) props['data-scroll-ctl'] = controller;
    const position = ({ el }) => positionCheckedPane(el, controller, target, revision, axis);
    props.onVnodeMounted = node => { position(node); viewport?.onVnodeMounted(node); };
    props.onVnodeUpdated = node => { position(node); viewport?.onVnodeUpdated(node); };
  }
  if (tag === 'doc-surface') {
    // The Web adapter owns the document. Its route Init may only publish the
    // host after an awaited port call returns. Notify it at the DOM boundary,
    // including teardown while the old element is still attached.
    const url = properties.get('url') ?? '';
    const notify = (el, name) => el.dispatchEvent(new CustomEvent(name, { bubbles: true, detail: { url } }));
    props.key = JSON.stringify([path, url]);
    props['data-auto-tag'] = 'doc-surface';
    props['data-auto-doc-lifecycle'] = '1';
    props.onVnodeMounted = node => {
      viewport?.onVnodeMounted(node);
      notify(node.el, 'auto-doc-surface-mounted');
    };
    props.onVnodeBeforeUnmount = node => {
      notify(node.el, 'auto-doc-surface-unmounted');
      viewport?.onVnodeBeforeUnmount(node);
    };
  }
  if (flagged('disabled')) props.disabled = true;
  props.style = logicalBoxStyle(properties.get('coords'), props.class);
  const rawSelectable = properties.get('selectable');
  const explicitSelectable = rawSelectable === true || rawSelectable === 'true'
    ? true
    : (rawSelectable === false || rawSelectable === 'false' ? false : null);
  const inButton = Boolean(selectionCtx?.inButton);
  const inUnselectable = Boolean(selectionCtx?.inUnselectable);
  const isInteractiveBtn = ['button', 'sidebar_menu_button', 'alert-dialog-cancel', 'alert-dialog-action', 'tabs-trigger'].includes(tag)
    || ((tag === 'mouse-area' || tag === 'row') && click !== null);
  if (explicitSelectable === false) {
    props.style = { ...props.style, userSelect: 'none' };
    props['data-auto-selectable'] = 'false';
  } else if (explicitSelectable === true || (CHECKED_DISPLAY_TEXT_TAGS.has(tag) && !inButton && !inUnselectable && !isInteractiveBtn && click === null)) {
    props.style = { ...props.style, userSelect: 'text' };
    props['data-auto-selectable'] = 'text';
    const prevMounted = props.onVnodeMounted;
    props.onVnodeMounted = node => {
      if (node?.el?.ownerDocument) installCheckedDisplayTextSelection(node.el.ownerDocument);
      prevMounted?.(node);
    };
  } else if (isInteractiveBtn) {
    props.style = { ...props.style, userSelect: 'none' };
    props['data-auto-interactive'] = 'true';
  }
  if (tag === 'input' && (properties.get('type') === 'password' || flagged('password'))) {
    props['data-auto-protected'] = 'true';
  }
  if (tag === 'grid') {
    const cols = Number(properties.get('cols') ?? properties.get('columns'));
    const gap = Number(properties.get('gap'));
    const utilities = props.class.filter(Boolean).join(' ');
    if (Number.isInteger(cols) && cols > 0 && cols <= 65535 && !/\bgrid-cols-/.test(utilities)) {
      props.style = { ...props.style, gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` };
    }
    if (Number.isInteger(gap) && gap >= 0 && gap <= 65535 && !/\bgap-/.test(utilities)) {
      props.style = { ...props.style, gap: `${gap}px` };
    }
  }
  for (const [property, callbacks] of listeners) props[property] = callbacks;
  if (tag === 'label' && properties.has('for')) {
    const existingClick = props.onClick;
    props.onClick = event => {
      if (hasActiveDisplayTextSelection(event.currentTarget?.ownerDocument)) {
        event.preventDefault();
        return;
      }
      if (Array.isArray(existingClick)) {
        for (const fn of existingClick) fn(event);
      } else if (typeof existingClick === 'function') {
        existingClick(event);
      }
    };
  }
  const label = checkedInterpolate(properties.get('text'), model);
  if (label !== undefined && children.length === 0) children = [label];
  // 视图文本也可能以 child 字符串进入（tape 的 text cell），与 `text` 属性
  // 同一条 `${…}` 模板解析。
  children = children.map(child => typeof child === 'string' ? checkedInterpolate(child, model) : child);
  if (tag === 'button' && properties.has('icon')) {
    const icon = properties.get('icon');
    const glyph = checkedWidgetIcon(icon);
    if (children.length === 0 && props['aria-label'] === undefined) props['aria-label'] = icon;
    if (glyph !== null) children = [h(glyph, { class: 'size-4', 'aria-hidden': 'true' }), ...children];
  }
  if (click !== null) {
    if ((children.every(child => child === '') || tag === 'mouse-area') && props['aria-label'] === undefined) {
      props['aria-label'] = [click.message, ...click.values].join(' ');
    }
    if (activation !== null && (tag === 'col' || tag === 'div')) {
      props.role ??= 'button';
      props.tabindex ??= '0';
      props.onKeydown ??= event => {
        if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return;
        event.preventDefault();
        event.currentTarget.click();
      };
    }
  }
  if (tag === 'icon') {
    const glyph = checkedWidgetIcon(properties.get('name'));
    const size = Number(properties.get('size'));
    if (Number.isFinite(size) && size > 0) props.size = size;
    return glyph === null ? null : h(glyph, { ...props, 'aria-hidden': 'true' });
  }
  if (tag === 'codeblock') return h('pre', props, [h('code', properties.get('code') ?? '')]);
  // PLAN-120（T-06）：声明式 menubar 族（SD-05 两端同族）。菜单的开关态由
  // <details>/<summary> 承担（menu 元素在 render 里合成），这里只渲染触发器
  // 之外的条目；条目点击经通用 click 派发，外层点击关闭由 render 负责。
  if (tag === 'menubar') return h('div', { ...props, role: 'menubar' }, children);
  if (tag === 'toolbar') return h('div', { ...props, role: 'toolbar' }, children);
  if (tag === 'menubar-trigger') {
    return h('button', { ...props, type: 'button', 'aria-haspopup': 'menu' }, children);
  }
  if (tag === 'menubar-content') return h('div', { ...props, role: 'menu' }, children);
  if (tag === 'menubar-separator') return h('hr', { ...props, role: 'separator' });
  if (tag === 'menubar-label') return h('div', { ...props, role: 'presentation' }, children);
  if (tag === 'menubar-item' || tag === 'menubar-checkbox-item') {
    const title = properties.get('title');
    const shortcut = properties.get('shortcut');
    const icon = properties.get('icon');
    const glyph = icon ? checkedWidgetIcon(icon) : null;
    const checked = tag === 'menubar-checkbox-item' && properties.get('checked') === 'true';
    const parts = [
      tag === 'menubar-checkbox-item'
        ? h('span', { class: 'w-4 text-xs', 'aria-hidden': 'true' }, checked ? '✓' : '')
        : (glyph === null ? null : h(glyph, { class: 'size-4', 'aria-hidden': 'true' })),
      h('span', { class: 'flex-1 truncate text-left' }, title ?? (children.length === 0 ? '' : children)),
      shortcut === undefined ? null : h('span', { class: 'ml-auto text-xs text-muted-foreground' }, shortcut),
    ].filter(part => part !== null);
    return h('button', {
      ...props,
      type: 'button',
      role: tag === 'menubar-checkbox-item' ? 'menuitemcheckbox' : 'menuitem',
      'aria-checked': tag === 'menubar-checkbox-item' ? String(checked) : undefined,
      disabled: properties.get('disabled') === 'true' || properties.get('enabled') === 'false' || click === null,
    }, parts);
  }
  if (tag === 'badge') return h('span', props, children);
  // PLAN-120（T-15/T-06）：受检 `code_editor` 的 Vue 面——CodeMirror 实例按
  // DSL `key` 注册进 editorBridge，`code_editor_*` 内建（natives B 层）按键
  // 寻址；`content` 变化同步回编辑器，键入/选区变化派发 oninput/oncursor。
  if (tag === 'code_editor' || tag === 'code-editor') {
    const editorHost = globalThis.__a2xEditorHost;
    if (editorHost === undefined) {
      throw new Error('ace.widget.editor: editor host is unavailable (code_editor needs the generated editorBridge)');
    }
    const key = properties.get('key') ?? '';
    const content = String(properties.get('content') ?? '');
    // PLAN-120（T-06）：EditorView 的实例存活在 DOM 节点上（`el.__a2xEditor`）。
    // 渲染期闭包每次渲染都是新的，不能把实例存在闭包里，否则更新/卸载钩子
    // 拿到的是 null（内容同步丢失、CM 泄漏、editorBridge 残留）。
    const emit = (property, view) => {
      for (const callback of listeners.get(property) ?? []) {
        callback({
          currentTarget: { value: view.state.doc.toString() },
          target: null,
          preventDefault() {},
          stopPropagation() {},
        });
      }
    };
    const syncContent = (el, text) => {
      const view = el.__a2xEditor;
      if (view === undefined || view.state.doc.toString() === text) return;
      el.__a2xEditorSyncing = true;
      try {
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
      } finally {
        el.__a2xEditorSyncing = false;
      }
    };
    return h('div', {
      ...props,
      class: [...(props.class ?? []), 'w-full min-h-0 overflow-hidden'].filter(Boolean),
      onVnodeMounted: ({ el }) => {
        const apeExts = editorHost.apeExtensions
          ? editorHost.apeExtensions(key, {
              lang: properties.get('lang') ?? '',
              path: properties.get('path') ?? '',
            })
          : [];
        const view = new editorHost.EditorView({
          parent: el,
          state: editorHost.EditorState.create({
            doc: content,
            extensions: [
              editorHost.history(),
              editorHost.keymap.of(editorHost.defaultKeymap),
              editorHost.EditorView.lineWrapping,
              ...apeExts,
              editorHost.EditorView.updateListener.of(update => {
                if (update.docChanged && el.__a2xEditorSyncing !== true) emit('onInput', update.view);
                if (update.docChanged) editorHost.apeOnDocChange?.(key, update.view);
                if (update.selectionSet) emit('onSelect', update.view);
              }),
            ],
          }),
        });
        el.__a2xEditor = view;
        editorHost.registerEditor(key, view);
      },
      onVnodeUpdated: ({ el }) => {
        syncContent(el, String(element.properties.get('content') ?? ''));
        editorHost.apeUpdateTarget?.(key, {
          lang: element.properties.get('lang') ?? '',
          path: element.properties.get('path') ?? '',
        });
      },
      onVnodeBeforeUnmount: ({ el }) => {
        const view = el.__a2xEditor;
        editorHost.apeUnregister?.(key);
        editorHost.unregisterEditor(key, view);
        view?.destroy();
        delete el.__a2xEditor;
      },
    }, children);
  }
  if (tag === 'autodown' && AceStreamingRenderer !== null) {
    return h(AceStreamingRenderer, {
      ...props,
      source: properties.get('content') ?? '',
      streaming: properties.has('streaming') ? flagged('streaming')
        : properties.has('final') && !flagged('final'),
      readingMode: flagged('reading_mode'),
      readingChapterId: properties.get('reading_chapter_id'),
      readingCardId: properties.get('reading_card_id'),
      readingTargetId: properties.get('reading_target_id'),
      darkMode: flagged('dark_mode'),
      accent: properties.get('accent'),
    });
  }
  if (tag === 'separator') return h('hr', props);
  if (tag === 'spacer') return h('div', { ...props, 'aria-hidden': 'true' });
  if (tag === 'checkbox') {
    if (props['aria-label'] === undefined && children.every(child => typeof child === 'string')) {
      const label = children.join(' ');
      if (label) props['aria-label'] = label;
    }
    return h('input', {
      ...props,
      type: 'checkbox',
      checked: properties.get('checked') === 'true',
      // 声明的 `disabled` 与"没有点击接收方"同样使复选框禁用。
      disabled: click === null || properties.get('disabled') === 'true',
    });
  }
  if (tag === 'input' || tag === 'textarea') return h(tag, {
    ...props, ...(tag === 'input' ? { type: properties.get('type') ?? 'text' } : {}),
    value: properties.get('value') ?? '',
    placeholder: properties.get('placeholder'), disabled: properties.get('disabled') === 'true',
    onVnodeBeforeUpdate: (next, previous) => {
      const input = previous.el;
      if (next.props.disabled && !previous.props.disabled && input === document.activeElement &&
          input.closest('dialog:modal')) suspendedModalInputFocus.add(input);
    },
    onVnodeUpdated: ({ el: input, props: updated }) => {
      if (updated.disabled || !suspendedModalInputFocus.delete(input)) return;
      const active = document.activeElement;
      if (active === document.body || active === input.closest('dialog:modal')) {
        input.focus({ preventScroll: true });
      }
    },
  });
  // PLAN-216: the plain image and the progress bar of the template lane. An
  // image is contained unless its fit is `cover`.
  if (tag === 'image' || tag === 'img') {
    const { class: classes, style, ...image } = props;
    return h('img', {
      ...image,
      src: properties.get('src') ?? undefined,
      alt: properties.get('alt') ?? '',
      class: classes,
      draggable: false,
      style: { ...(style ?? {}), objectFit: properties.get('fit') === 'cover' ? 'cover' : 'contain' },
    });
  }
  if (tag === 'progress') {
    const max = Number(properties.get('max') ?? 100);
    const value = Number(properties.get('value') ?? 0);
    return h('progress', { ...props, max, value: Number.isFinite(value) ? value : 0 });
  }
  // PLAN-115（019 A2Vue）：`video` 是 HTML `<video>`，由 src/controls/paused/
  // muted/volume/rate/position 驱动；媒体事件不回传模型。
  if (tag === 'video') {
    const src = properties.get('src');
    const paused = properties.get('paused') === 'true';
    const muted = properties.get('muted') === 'true';
    const controls = properties.get('controls') !== 'false';
    const volume = Number(properties.get('volume') ?? '1');
    const rate = Number(properties.get('rate') ?? '1');
    const position = Number(properties.get('position') ?? '0');
    return h('video', {
      ...props,
      src: src ?? undefined,
      controls,
      muted,
      autoplay: !paused,
      onVnodeMounted: ({ el }) => {
        if (Number.isFinite(volume)) el.volume = Math.min(1, Math.max(0, volume));
        if (Number.isFinite(rate) && rate > 0) el.playbackRate = rate;
        if (Number.isFinite(position) && position > 0) el.currentTime = position;
        if (!paused && typeof el.play === 'function') el.play().catch(() => {});
      },
    }, children);
  }
  if (isCheckedImageSurface(tag)) return checkedImageNode(properties, props, path);
  if (tag === 'outlet' && aceRouting?.outlet) {
    // RouterView forwards even empty attributes to its child. A routed
    // checked page can have a fragment root with nowhere to inherit them.
    if (!props.class.some(Boolean)) delete props.class;
    if (props.style === undefined) delete props.style;
    return h(aceRouting.outlet, props, { default: ({ Component, route }) => Component
      ? h(Component, { key: route.path })
      : h('pre', `ace.route.no-match: no route for ${route.path}`) });
  }
  // PLAN-136（AC-01）：`a` 与 `link` 同走路由链接；只有 `href` 的 `a` 是普通锚点。
  if ((tag === 'link' || tag === 'sidebar_menu_button' || tag === 'a') && aceRouting && properties.has('to')) {
    const activeClass = tag === 'sidebar_menu_button' ? 'bg-accent text-accent-foreground' : 'router-link-active';
    return h(aceRouting.link, {
      ...props,
      to: properties.get('to'),
      activeClass: properties.get('exact') === 'true' ? 'router-link-active' : activeClass,
      exactActiveClass: activeClass,
    }, { default: () => children });
  }
  if (tag === 'drawer') {
    if (properties.get('open') !== 'true') return null;
    return h('div', { class: 'fixed inset-0 z-50 flex items-end' }, [
      close === null ? null : h('button', {
        type: 'button', class: 'absolute inset-0 bg-black/40', 'aria-label': 'Close drawer', onClick: close.run,
      }),
      h('section', {
        ...props, class: ['relative w-full rounded-t-lg border bg-background p-4', props.class], role: 'dialog',
        onKeydown: event => { if (event.key === 'Escape') close?.run(event); },
      }, children),
    ]);
  }
  if (tag === 'a') {
    return h('a', { ...props, href: properties.get('href') ?? '#' }, children);
  }
  // PLAN-136（AC-01）：PLAN-132 r4 列为计划外的缺项标签在受检渲染器里补发射
  // 分支——默认类串只取共用表（aceBaseDefaults，见 nativeWidgetNode 开头），
  // 这里只决定"发成什么元素"。此前这些标签直接抛 unsupported element，
  // 共用默认行到不了 DOM。
  if (tag === 'select') {
    // 选项：直接的文本子项，或 shadcn 形态的 select-item（递归，保持原源顺序）。
    const options = [];
    const textOf = item => item.properties.get('text') ?? item.children.filter(child => typeof child === 'string').join(' ');
    const walk = items => {
      for (const item of items) {
        if (typeof item === 'string') { if (item.trim()) options.push(item.trim()); continue; }
        if (item.tag === 'select-item' || item.tag === 'selectitem') { options.push(textOf(item)); continue; }
        walk(item.children);
      }
    };
    walk(element.children);
    const value = properties.get('value') ?? properties.get('default');
    return h('select', {
      ...props,
      disabled: props.disabled || click === null,
      onChange: event => { for (const callback of listeners.get('onchange') ?? []) callback(event); },
    }, (options.length ? options : [properties.get('placeholder') ?? 'Select']).map(option =>
      h('option', { value: option, selected: value === undefined ? undefined : String(value) === option }, option)));
  }
  if (tag === 'switch') {
    // 胶囊开关：与 Iced 投影同一形态（圆点字形 + 文字），`checked` 驱动 aria-checked。
    const checked = properties.get('checked') === 'true';
    // The thumb is drawn, not a glyph: the web font has no ◉/○ and would fall back.
    const thumb = h('span', {
      'aria-hidden': 'true',
      class: ['inline-block h-3 w-3 shrink-0 rounded-full', checked ? 'bg-primary' : 'bg-muted-foreground', children.length ? 'mr-2' : ''],
    });
    return h('button', {
      ...props, type: 'button', role: 'switch', 'aria-checked': String(checked),
      disabled: props.disabled || click === null,
    }, [thumb, ...children]);
  }
  if (tag === 'radio') {
    if (props['aria-label'] === undefined && children.every(child => typeof child === 'string')) {
      const label = children.join(' ');
      if (label) props['aria-label'] = label;
    }
    return h('input', {
      ...props,
      type: 'radio',
      checked: properties.get('checked') === 'true',
      disabled: click === null || properties.get('disabled') === 'true',
    }, undefined);
  }
  if (tag === 'tooltip') {
    // No hover channel in the checked renderer: the tip stays visible under its trigger.
    return h('span', { ...props, class: [...(props.class ?? []), 'inline-flex flex-col gap-1 items-start'] }, children);
  }
  if (tag === 'popover') {
    if (properties.get('open') !== 'true') return null;
    const popX = Number(properties.get('x') ?? 0);
    const popY = Number(properties.get('y') ?? 0);
    return h('div', {
      ...props,
      class: [...(props.class ?? []), 'fixed z-50 flex flex-col gap-1'].filter(Boolean),
      style: {
        ...(props.style ?? {}),
        left: `${Number.isFinite(popX) ? popX : 0}px`,
        top: `${Number.isFinite(popY) ? popY : 0}px`,
      },
      onVnodeMounted: ({ el }) => {
        const doc = el.ownerDocument;
        const onDown = event => {
          if (!el.contains(event.target)) close?.run(event);
        };
        const onKey = event => {
          if (event.key === 'Escape') {
            if (!isEditableDomTarget(event.target) && hasActiveDisplayTextSelection(doc)) return;
            close?.run(event);
          }
        };
        doc.addEventListener('mousedown', onDown, true);
        doc.addEventListener('keydown', onKey, true);
        el.__a2xDismiss = () => {
          doc.removeEventListener('mousedown', onDown, true);
          doc.removeEventListener('keydown', onKey, true);
        };
      },
      onVnodeBeforeUnmount: ({ el }) => el.__a2xDismiss?.(),
    }, children);
  }
  if (tag === 'alert-dialog' || tag === 'dialog') {
    const dialog = tag === 'dialog';
    return h('dialog', {
      ...props, role: dialog ? 'dialog' : 'alertdialog', 'aria-modal': 'true',
      class: [dialog
        ? 'm-auto max-w-full overflow-visible bg-transparent p-0 backdrop:bg-black/50'
        : 'm-auto w-full max-w-lg rounded-lg border bg-background p-5 text-foreground shadow-lg backdrop:bg-black/50', props.class],
      onVnodeMounted: ({ el: modal }) => { if (!modal.open) modal.showModal(); },
      onCancel: event => {
        event.preventDefault();
        if (dialog) close?.run(event);
      },
      onClick: dialog ? event => {
        if (event.target === event.currentTarget && properties.get('closeOnOutside') !== 'false') {
          close?.run(event);
        }
      } : props.onClick,
    }, children);
  }
  if (tag === 'slot') return h(Fragment, null, children);
  if (tag === 'sidebar_menu_button' && properties.get('active') === 'true') {
    props.class.push('bg-accent text-accent-foreground');
    props['aria-current'] = 'location';
  }
  if (['button', 'sidebar_menu_button', 'alert-dialog-cancel', 'alert-dialog-action'].includes(tag) ||
      ((tag === 'mouse-area' || tag === 'row') && click !== null)) {
    return h('button', { type: 'button', ...props, disabled: properties.get('disabled') === 'true' }, children);
  }
  const native = {
    col: 'div', row: 'div', grid: 'div', 'mouse-area': 'div', scroll: 'div', 'scroll-pane': 'div',
    // PLAN-216：`doc-surface` is the host's mount point (a plain container
    // the page's engine port fills), as in the template lane.
    'doc-surface': 'div',
    'preview-card': 'section', text: 'span', label: 'label',
    sidebar_provider: 'div', sidebar_content: 'div', sidebar_group: 'div',
    sidebar_group_label: 'div', sidebar_group_content: 'div', sidebar_menu: 'ul',
    sidebar_menu_item: 'li',
    'table-header': 'thead', 'table-body': 'tbody', 'table-row': 'tr',
    'table-head': 'th', 'table-cell': 'td',
    'alert-dialog-content': 'div', 'alert-dialog-header': 'div', 'alert-dialog-title': 'h2',
    'alert-dialog-description': 'p', 'alert-dialog-footer': 'div',
    'dialog-content': 'div', 'dialog-header': 'div', 'dialog-title': 'h2',
    'dialog-description': 'p', 'dialog-footer': 'div',
    // PLAN-1134（V-05）：025 这类应用在受检包面里用到的其余原语——`badge` 是
    // shadcn 的徽标（文本经 `text:` 属性进来），`svg`/`path`/`line` 是页面内联
    // 图表的 SVG 原语（属性名保持原样：viewBox/d/stroke/…）。
    badge: 'span',
    svg: 'svg', path: 'path', line: 'line',
    // PLAN-136：tabs/tooltip 族——根的默认外观取共用表；子件只决定元素类型。
    'tabs-list': 'div', 'tabs-content': 'div',
    'tooltip-trigger': 'span', 'tooltip-content': 'span',
    'popover-trigger': 'span', 'popover-content': 'div',
    'tabs-trigger': 'button',
  };
  if (tag === 'tabs-trigger') {
    return h('button', { type: 'button', ...props, 'aria-selected': properties.get('active') === 'true' }, children);
  }
  if (Object.hasOwn(native, tag)) return h(native[tag], props, children);
  if (/^(div|span|p|strong|em|small|h[1-6]|section|article|header|aside|main|table|thead|tbody|tr|th|td|ul|ol|li)$/.test(tag)) {
    return h(tag, props, children);
  }
  throw new Error(`ace.widget.view: unsupported element '${tag}'`);
}

function checkedBackendTarget(pathAndQuery, post) {
  const separator = pathAndQuery.indexOf('?');
  const path = separator === -1 ? pathAndQuery : pathAndQuery.slice(0, separator);
  // A checked binding spells a path parameter's text as it is; encode it.
  const encoded = /^\/api(?:\/.+)+$/.test(path)
    ? path.split('/').map(segment => encodeURIComponent(segment)).join('/') : '';
  if (encoded === '' || post !== (separator === -1)) {
    throw new A2xTrap('Fail', 'http.client: invalid backend request');
  }
  if (post) return encoded;
  const rawQuery = pathAndQuery.slice(separator + 1);
  if (rawQuery === '') return encoded;
  if (new TextEncoder().encode(rawQuery).length > _jsonMaxText) {
    throw new A2xTrap('Budget', 'http.client: JSON request exceeds the text limit');
  }
  const query = new URLSearchParams();
  if (rawQuery.startsWith('{')) {
    let params;
    try {
      params = JSON.parse(rawQuery);
    } catch {
      throw new A2xTrap('Fail', 'http.client: invalid backend query');
    }
    if (params === null || typeof params !== 'object' || Array.isArray(params)) {
      throw new A2xTrap('Fail', 'http.client: invalid backend query');
    }
    for (const [name, value] of Object.entries(params)) {
      if (!['string', 'number', 'boolean'].includes(typeof value)) {
        throw new A2xTrap('Fail', 'http.client: invalid backend query parameter');
      }
      query.append(name, String(value));
    }
    return query.size === 0 ? encoded : `${encoded}?${query}`;
  }
  for (const part of rawQuery.split('&')) {
    const eq = part.indexOf('=');
    if (eq <= 0) {
      throw new A2xTrap('Fail', 'http.client: invalid backend query');
    }
    query.append(part.slice(0, eq), part.slice(eq + 1));
  }
  return `${encoded}?${query}`;
}

async function requestWidgetJson(request, signal, fileBackend) {
  const method = typeof request === 'string' ? 'GET' : request.method ?? 'POST';
  const post = method === 'POST' || method === 'PUT' || method === 'PATCH';
  const url = typeof request === 'string' ? request : request.url;
  const scoped = url.startsWith('auto:back:');
  const app = url.startsWith('auto:app:');
  let target;
  if (scoped) {
    if (fileBackend === null) throw new A2xTrap('Fail', 'http.client: backend session unavailable');
    target = checkedBackendTarget(url.slice('auto:back:'.length), post);
  } else if (app) {
    target = checkedBackendTarget(url.slice('auto:app:'.length), post);
  } else {
    try {
      target = new URL(url, globalThis.location.href);
    } catch {
      throw new A2xTrap('Fail', 'http.client: invalid URL');
    }
    if (target.origin !== globalThis.location.origin || !['http:', 'https:'].includes(target.protocol)) {
      throw new A2xTrap('Fail', 'http.client: request must use the widget origin');
    }
  }
  const options = { signal, mode: 'same-origin', credentials: 'same-origin', method };
  if (post) {
    const payload = typeof request === 'string' ? '' : String(request.json ?? '');
    if (new TextEncoder().encode(payload).length > _jsonMaxText) {
      throw new A2xTrap('Budget', 'http.client: JSON request exceeds the text limit');
    }
    options.headers = { 'Content-Type': 'application/json' };
    options.body = payload;
  }
  try {
    const response = await (scoped ? fileBackend(target, options) : fetch(target, options));
    if (!response.ok) {
      await response.body?.cancel();
      throw new A2xTrap('Fail', 'http.client: response status ' + response.status);
    }
    const reader = response.body?.getReader();
    if (!reader) return new Uint8Array(0);
    const chunks = [];
    let length = 0;
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        length += value.length;
        if (length > _jsonMaxText) {
          await reader.cancel();
          throw new A2xTrap('Budget', 'http.client: JSON response exceeds the text limit');
        }
        chunks.push(value);
      }
    } finally {
      reader.releaseLock();
    }
    const bytes = new Uint8Array(length);
    let offset = 0;
    for (const chunk of chunks) {
      bytes.set(chunk, offset);
      offset += chunk.length;
    }
    return bytes;
  } catch (error) {
    if (signal.aborted || error instanceof A2xTrap) throw error;
    throw new A2xTrap('Fail', 'http.client: request failed');
  }
}

function combineRoutedStores(stores) {
  let last = null;
  let lastParts = null;
  return {
    read() {
      const parts = stores.map(store => store.read());
      if (last !== null && parts.every((part, index) => part === lastParts[index])) return last;
      lastParts = parts;
      last = parts;
      return last;
    },
    subscribe(callback) {
      const stops = stores.map(store => store.subscribe(callback));
      return () => stops.forEach(stop => stop());
    },
    commit(base, next, equals) {
      let committed = true;
      stores.forEach((store, index) => {
        if (!store.commit(base === null ? null : base[index], next[index], equals)) committed = false;
      });
      return committed;
    },
  };
}

function createCheckedWidgetView(root, fileDirectory, fileMutation, preferences = [], fileOpen = null, fileBackend = null, shortcuts = {}, actions = null) {
  // PLAN-120：`actions` 注册表。条件树由 Rust 侧同一解析器编译；读不到的字段
  // 或认不出的式子按禁用处理。
  const actionRegistry = actions ?? { actions: [], toolbar: [] };
  function conditionValue(node, model) {
    switch (node.kind) {
      case 'field': {
        // 导入的 store 字段在模型里带 `st_` 前缀。
        if (Object.hasOwn(model, node.name)) return model[node.name];
        return Object.hasOwn(model, `st_${node.name}`) ? model[`st_${node.name}`] : undefined;
      }
      case 'int': return node.value;
      case 'bool': return node.value;
      case 'not': return !conditionOk(node.operand, model);
      case 'and': return conditionOk(node.left, model) && conditionOk(node.right, model);
      case 'or': return conditionOk(node.left, model) || conditionOk(node.right, model);
      case 'compare': {
        const left = conditionValue(node.left, model);
        const right = conditionValue(node.right, model);
        if ((typeof left !== 'number' && typeof left !== 'boolean') ||
            (typeof right !== 'number' && typeof right !== 'boolean')) return null;
        switch (node.op) {
          case '==': return left === right;
          case '!=': return left !== right;
          case '>': return left > right;
          case '>=': return left >= right;
          case '<': return left < right;
          case '<=': return left <= right;
          default: return null;
        }
      }
      default: return null;
  }
  }
  function conditionOk(node, model) {
    const value = conditionValue(node, model);
    return value === true || (typeof value === 'number' && value !== 0);
  }
  function actionEnabled(handler, model) {
    return actionRegistry.actions.filter(action => action.handler === handler)
      .every(action => action.enabled === null || conditionOk(action.enabled, model));
  }
  // 空的 `toolbar` 占位：按注册表合成一行按钮，点击派发该动作的 handler。
  function actionToolbar(owner) {
    return actionRegistry.toolbar.map(item => {
      if (item.kind === 'sep') return h('span', { class: 'text-border', 'aria-hidden': 'true' }, '|');
      const action = actionRegistry.actions.find(entry => entry.id === item.id);
      if (action === undefined) {
        return h('span', { role: 'alert' }, `ace.actions: unknown action \`${item.id}\``);
      }
      const glyph = action.icon ? checkedWidgetIcon(action.icon) : null;
      return h('button', {
        type: 'button',
        disabled: !actionEnabled(action.handler, owner.model),
        class: 'px-2 py-1',
        onClick: () => {
          if (!actionEnabled(action.handler, owner.model)) return;
          dispatch(current, checkedWidgetAction(owner, { message: action.handler, types: [], values: [] }));
        },
      }, [glyph === null ? null : h(glyph, { class: 'size-4', 'aria-hidden': 'true' }),
          action.title === '' ? action.id : action.title].filter(part => part !== null));
    });
  }
  // A root may bind several Stores (PLAN-111). They behave as one routed Store
  // whose value is the array of each Store's value; the array keeps its
  // identity while no member changed, so the base comparisons below hold.
  const storeBindings = aceRoutedStoreBinding;
  const routedStores = storeBindings === null ? null : storeBindings.map(binding => {
    const store = aceRoutedStoreScope?.(
      JSON.stringify(binding.slice(0, 2)), JSON.stringify(binding[2]));
    if (store === undefined) throw new Error('ace.widget.store: missing application owner');
    return { fields: binding[2], store };
  });
  const storeFields = routedStores?.flatMap(entry => entry.fields) ?? [];
  const fieldSlots = routedStores?.flatMap((entry, at) => entry.fields.map(field => [field, at])) ?? [];
  const routedStore = routedStores === null ? null : combineRoutedStores(routedStores.map(entry => entry.store));
  const rendered = shallowRef(null);
  const appearance = aceAppearance === null ? null : shallowRef(null);
  const requestIssue = shallowRef(null);
  const router = aceRouting?.router;
  const routeFocusKey = Symbol.for('auto.checked-route-focus');
  const routeFocus = router ? (router[routeFocusKey] ??= { origins: [], requested: null, restore: null }) : null;
  const pointerSamples = new WeakMap();
  const panSamples = new WeakMap();
  let current = null;
  let savedPreferences = [];
  let active = true;
  let mounted = false;
  let fileDialogPump = null;
  // PLAN-120（T-06）：对话框槽按视图实例隔离（同一页两个同名应用不共享
  // 选择/命令状态）；卸载时随视图清空（见 onBeforeUnmount）。
  const fileDialogSlots = new Map();
  const scheduled = new Map();
  const focusScopeKey = Symbol.for('auto.checked-widget-focus-scope');
  const focusScope = globalThis[focusScopeKey] = (globalThis[focusScopeKey] ?? 0) + 1;
  let nextFocusMarker = 0;
  let mountNamespace;
  let nextMountToken = 0;
  let directoryRequest = null;
  let mutationRequest = null;
  let initActionsScheduled = false;
  let initActionBudget = null;
  // PLAN-120：持有应用级 Store 的无路由外壳没有路由对象。
  let outletReady = !(routedStore && aceRouting?.outlet && aceComponents[root].handlers.Init?.suspends);
  const pendingHttp = new Set();
  const hasHttp = Object.values(aceComponents).some(component =>
    Object.values(component.handlers).some(handler => handler.suspends));
  let nextTransition = 0;

  // A child that imports the same checked Store sees the root's current
  // fields. Widget fields outside a checked Store stay on the instance.
  const rootStores = aceComponents[root].stores ?? [];
  const sharedFields = new Map();
  for (const definition of Object.values(aceComponents)) {
    if (definition === aceComponents[root]) continue;
    const pairs = [];
    for (const [module, name, fields] of definition.stores ?? []) {
      const shared = rootStores.find(([rootModule, rootName]) => module === rootModule && name === rootName);
      if (shared === undefined) continue;
      const [, , rootFields] = shared;
      if (!sameWidgetValue(fields, rootFields)) {
        throw new Error('ace.widget.store: incompatible nested checked fields');
      }
      pairs.push(...fields);
    }
    if (pairs.length !== 0) sharedFields.set(definition, pairs);
  }

  function shareStoreFields(model, source, fields) {
    let projected = model;
    for (const field of fields) {
      if (sameWidgetValue(model[field], source[field])) continue;
      if (projected === model) projected = { ...model };
      projected[field] = source[field];
    }
    return projected;
  }

  function installRoutedStore(model, data) {
    if (data === null) return model;
    const installed = {};
    fieldSlots.forEach(([field, at], index) => {
      const value = data[at];
      if (value !== null) installed[field] = restoreStoreData(value[routedStores[at].fields.indexOf(field)]);
    });
    return { ...model, ...installed };
  }

  function draw(changes = new Map(), effects = widgetEffects(), storeBase = routedStore?.read() ?? null) {
    const frame = { models: new Map(), timerOwners: new Map(), initActions: new Map(), effects,
      focusTargets: new Map(), activations: new Map(), storeBase };
    const building = new Set();

    function widget(node, inputs, path, parent, channels, suppliedSlot = null) {
      if (building.has(node)) throw new Error('ace.widget.view: recursive component');
      building.add(node);
      const definition = aceComponents[node];
      const context = { definition, inputs, path, parent, channels, model: null };
      if (definition.init !== null) {
        if (frame.models.has(path)) throw new Error('ace.widget.view: duplicate instance key');
        const previous = current?.models.get(path);
        if (definition.contextHandler !== null || definition.viewportHandler !== null) {
          mountNamespace ??= globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
          context.mountToken = previous?.mountToken ?? `vue-${mountNamespace}-${nextMountToken++}`;
        }
        if (changes.has(path)) context.model = changes.get(path);
        else if (previous !== undefined) {
          context.model = path === 'root' && storeBase !== current.storeBase
            ? installRoutedStore(previous.model, storeBase) : previous.model;
        }
        else {
          context.model = withWidgetContext(context, definition.init(...widgetInputs(inputs)));
          if (path === 'root') {
            context.model = installRoutedStore(context.model, storeBase);
            for (const [field, [name, kind]] of Object.entries(aceRouting?.fields ?? {})) {
              const value = aceRouting.params[name];
              if (typeof value !== 'string') throw new Error('ace.route.param: missing ' + name);
              if (kind === 'int' && !/^[+-]?\d+$/.test(value)) throw new Error('ace.route.param: invalid int for ' + name);
              context.model[field] = kind === 'int' ? widgetScalar('i32', Number(value)) : widgetScalar('str', value);
            }
            for (const [key, , restore] of preferences) {
              let value;
              try { value = globalThis.localStorage?.getItem(key); } catch {}
              if (value != null) {
                context.model = definition.handlers[restore].run(...widgetArguments(context), widgetScalar('str', value));
                collectWidgetEffects(context, context.model, frame.effects);
              }
            }
          }
        }
        const fields = sharedFields.get(definition);
        if (fields !== undefined) {
          context.model = shareStoreFields(context.model, frame.models.get('root').model, fields);
        }
        const inputsChanged = previous === undefined ||
          inputs.some((value, index) => !sameWidgetValue(value, previous.inputs[index]));
        if (inputsChanged && Object.hasOwn(definition.handlers, 'Init')) {
          const handler = definition.handlers.Init;
          if (handler.types.length !== 0) throw new Error('ace.widget.init: Init must take no payload');
          if (handler.suspends || fields !== undefined) {
            frame.initActions.set(path, [{ path, handler, types: [], values: [] }]);
          } else {
            context.model = handler.run(...widgetArguments(context));
            collectWidgetEffects(context, context.model, frame.effects);
            const actions = Array.from(outboundWidgetActions(context, context.model));
            if (actions.length !== 0) frame.initActions.set(path, actions);
          }
        } else if (!inputsChanged && current.initActions.has(path)) {
          frame.initActions.set(path, current.initActions.get(path));
        }
        if (definition.watches.length !== 0) runWidgetWatches(previous, context, frame.effects);
        frame.models.set(path, context);
      }
      if (definition.timers.length !== 0) {
        if (frame.timerOwners.has(path)) throw new Error('ace.widget.timer: duplicate instance key');
        frame.timerOwners.set(path, context);
      }
      const children = render(checkedViewItems(definition.view(...widgetArguments(context))), context, path, suppliedSlot);
      building.delete(node);
      return children;
    }

    // PLAN-136: a `tabs` mounts the panel its `default` names (else the first one);
  // the checked renderer has no page state, so the other panels are not rendered.
  function mountedChildren(element) {
    if (element.tag !== 'tabs') return element.children;
    const panels = element.children.filter(child => child.tag === 'tabs-content');
    if (panels.length <= 1) return element.children;
    const wanted = element.properties.get('default');
    const active = panels.find(panel => panel.properties.get('value') === wanted) ?? panels[0];
    return element.children.filter(child => child.tag !== 'tabs-content' || child === active);
  }

function render(items, owner, parentPath, suppliedSlot, selectionCtx = { inButton: false, inUnselectable: false }) {
      const siteOccurrences = new Map();
      return items.map(element => {
        if (typeof element === 'string') return element;
        if (element.tag === 'outlet' && !outletReady) return null;
        if (element.tag === 'svg') return checkedSvgNode(element);
        if ((element.tag === 'alert-dialog' || element.tag === 'dialog') && element.properties.get('open') !== 'true') return null;
        const key = checkedElementKey(element);
        const occurrence = siteOccurrences.get(element.site) ?? 0;
        siteOccurrences.set(element.site, occurrence + 1);
        const path = parentPath + JSON.stringify([element.site, key ?? occurrence]);
        if (element.tag === 'toolbar' && element.children.length === 0) {
          return h('div', { key: path, class: 'flex items-center gap-1' }, actionToolbar(owner));
        }
        if (element.tag === 'slot' && suppliedSlot !== null) {
          return h(Fragment, { key: path }, render(suppliedSlot.items, suppliedSlot.owner, path, suppliedSlot.outer));
        }
        // PLAN-120（T-06）：menubar 的菜单壳——<details>/<summary> 承担开关态
        // （无额外响应式状态，点击外部/条目后由原生 details 关闭）。触发器只
        // 取标题；条目走通用 render，onclick 派发与 disabled 语义不变。
        if (element.tag === 'menubar-menu') {
          const trigger = element.children.find(child => child.tag === 'menubar-trigger');
          const rest = element.children.filter(child => child !== trigger);
          const label = trigger === undefined
            ? ''
            : (trigger.properties.get('text') ?? trigger.children.filter(child => typeof child === 'string').join(' '));
          return h('details', {
            key: path,
            class: 'relative inline-block ace-menubar-menu',
            onVnodeMounted: ({ el }) => {
              const doc = el.ownerDocument;
              const closeIfOutside = event => {
                if (el.open && !el.contains(event.target)) el.open = false;
              };
              const closeOnEscape = event => {
                if (event.key === 'Escape') {
                  if (!isEditableDomTarget(event.target) && hasActiveDisplayTextSelection(doc)) return;
                  el.open = false;
                }
              };
              doc.addEventListener('mousedown', closeIfOutside, true);
              doc.addEventListener('keydown', closeOnEscape, true);
              el.__a2xMenuDismiss = () => {
                doc.removeEventListener('mousedown', closeIfOutside, true);
                doc.removeEventListener('keydown', closeOnEscape, true);
              };
            },
            onVnodeBeforeUnmount: ({ el }) => el.__a2xMenuDismiss?.(),
          }, [
            h('summary', {
              class: 'list-none cursor-pointer select-none rounded px-2 py-1 text-sm hover:bg-accent',
              role: 'menuitem',
              'aria-haspopup': 'menu',
            }, label),
            h('div', {
              class: 'absolute left-0 z-50 mt-1 min-w-48',
            }, render(rest, owner, path, suppliedSlot)),
          ]);
        }
        const site = owner.definition.sites[element.site];
        if (site !== undefined && site.tag === element.tag) {
          const inputs = site.props.map(prop => prop.get !== undefined
            ? prop.get(...(prop.defaulted ? [] : widgetArguments(owner)))
            : widgetScalar(widgetScalarType(prop.type), element.properties.get(prop.name)));
          const slot = element.children.length === 0 ? null : { items: element.children, owner, outer: suppliedSlot };
          return h(Fragment, { key: path }, widget(site.node, inputs, path, owner, site.channels, slot));
        }
        // PLAN-118（T-06）：画布 arm——场景五平行列表（模型字段）→ 绘图 +
        // `onhit` 命中（与 AV/native 同一条 hit_test：rect 半宽高、circle 半径，
        // 逆序遍历）。命中 id 作为 `onhit` 的隐式实参派发。
        if (element.tag === 'canvas') {
          return checkedCanvasNode(element, owner, frame, path, dispatch);
        }
        let click = null;
        let activation = null;
        let close = null;
        const bindings = new Set();
        const listeners = new Map();
        for (const event of element.events) {
          const kind = event.kind.toLowerCase();
          if (bindings.has(kind)) throw new Error(`ace.widget.event: duplicate binding '${event.kind}'`);
          bindings.add(kind);
          if (element.tag === 'autodown' && kind === 'onbookselect') {
            if (event.types.length !== 0) throw new Error('ace.widget.book: selection supplies one text argument');
            const selection = checkedWidgetAction(owner, event, false, ['str']);
            listeners.set('onBookselect', payload => {
              if (!active || current !== frame || element.properties.get('disabled') === 'true') return;
              if (typeof payload !== 'string') throw new Error('ace.widget.book: expected a selection string');
              dispatch(frame, { ...selection, values: [payload] });
            });
            continue;
          }
          // PLAN-118（T-06）：onhit 的命中 id 由渲染层注入（native 侧同款：
          // PackageEventInput::Hit），视图协议里不含显式实参——按 input 位校验。
          const acceptsInputValue = event.types.length === 0 && (kind === 'onhit' ||
            (kind === 'oninput' && ['input', 'textarea'].includes(element.tag)) ||
            (element.tag === 'input' && (kind === 'onchange' || kind === 'onenter')));
          const pointerMove = element.tag === 'mouse-area' && kind === 'onmousemove' && event.types.length === 0;
          const action = checkedWidgetAction(owner, event, acceptsInputValue,
            pointerMove || (kind === 'oncontextmenu' && event.types.length === 0)
              ? ['f32', 'f32']
              : event.types);
          if (isCheckedImageSurface(element.tag) && (kind === 'onpan' || kind === 'onwheel')) {
            const enabled = () => active && current === frame && element.properties.get('disabled') !== 'true';
            const run = values => {
              if (enabled()) dispatch(frame, event.imageInput ? { ...action, values } : action);
            };
            if (kind === 'onpan') {
              for (const [property, listen] of checkedPanListeners(panSamples, enabled, run)) {
                listeners.set(property, listen);
              }
            } else {
              listeners.set('onWheel', domEvent => {
                if (!enabled() || !Number.isFinite(domEvent.deltaY)) return;
                domEvent.preventDefault();
                run([domEvent.deltaY]);
              });
            }
            continue;
          }
          const extent = pointerMove ? element.properties.get('coords') : undefined;
          const dimensions = widgetExtent(extent);
          if (extent !== undefined && dimensions === null) {
            throw new Error('ace.widget.pointer: coords must have a finite positive WxH extent');
          }
          if ((element.tag === 'drawer' || element.tag === 'dialog') && kind === 'onclose') {
            close = { run: domEvent => {
              if (!active || current !== frame || element.properties.get('disabled') === 'true') return;
              domEvent.stopPropagation();
              dispatch(frame, action);
            } };
            continue;
          }
          // PLAN-120（T-06）：`popover` 的 `ondismiss`（点击外部 / Esc）与
          // 对话框的 `onclose` 同一条关闭臂。
          if (element.tag === 'popover' && kind === 'ondismiss') {
            close = { run: domEvent => {
              if (!active || current !== frame || element.properties.get('disabled') === 'true') return;
              domEvent.stopPropagation();
              dispatch(frame, action);
            } };
            continue;
          }
          const { property, key, flags } = checkedDomBinding(kind);
          let clickActivation = null;
          if (property === 'onClick' && click === null) {
            click = event;
            if (routeFocus !== null) {
              clickActivation = registerRouteActivation(frame, owner, element.site, event);
              activation = clickActivation;
            }
          }
          const callbacks = listeners.get(property) ?? [];
          callbacks.push(domEvent => {
            if (!active || current !== frame || element.properties.get('disabled') === 'true' ||
                (key !== undefined && domEvent.key !== key) ||
                (flags.has('self') && domEvent.target !== domEvent.currentTarget)) return;
            if (pointerMove) {
              const [width, height] = dimensions ?? [];
              const values = acePointerSample(domEvent, pointerSamples, width, height);
              if (values !== undefined) {
                domEvent.stopPropagation();
                dispatch(frame, { ...action, values });
              }
              return;
            }
            // PLAN-120（T-15）：`oncontextmenu` 携带 (x, y) 两个数值载荷（编辑器
            // 右键菜单的坐标锚）；坐标取相对元素左上角，与 AV/桌面面同语义。
            if (kind === 'oncontextmenu' && event.types.length === 2) {
              const rect = domEvent.currentTarget.getBoundingClientRect();
              domEvent.preventDefault();
              domEvent.stopPropagation();
              dispatch(frame, {
                ...action,
                values: [domEvent.clientX - rect.left, domEvent.clientY - rect.top],
              });
              return;
            }
            if (kind === 'onmouseleave') pointerSamples.delete(domEvent.currentTarget);
            if (property === 'onClick' || flags.has('stop') || kind === 'onmouseenter' || kind === 'onmouseleave') {
              domEvent.stopPropagation();
            }
            if (flags.has('prevent')) domEvent.preventDefault();
            // PLAN-110：`input (value: .field)` 的绑定字段随视图带出；宿主键入先
            // 回写模型字段，handler 读到的才是最新值。
            if (element.valueField !== undefined && typeof domEvent.currentTarget.value === 'string') {
              owner.model[element.valueField] = widgetScalar('str', domEvent.currentTarget.value);
            }
            if (action.inputValue !== null) {
              const values = action.values.slice();
              values[action.inputValue] = domEvent.currentTarget.value;
              dispatch(frame, { ...action, values });
            } else {
              dispatch(frame, action, null, clickActivation?.duplicate === false ? clickActivation.key : null);
            }
            // PLAN-120（T-06）：事件派发会 stopPropagation，menubar 的包裹层
            // 收不到这次点击——条目激活后在这里关闭所属 <details> 菜单。
            if (property === 'onClick') {
              const details = domEvent.currentTarget?.closest?.('details.ace-menubar-menu');
              if (details !== undefined && details !== null) details.open = false;
            }
          });
          listeners.set(property, callbacks);
        }
        const childSelectionCtx = {
          inButton: Boolean(selectionCtx?.inButton)
            || ['button', 'sidebar_menu_button', 'alert-dialog-cancel', 'alert-dialog-action', 'tabs-trigger'].includes(element.tag)
            || ((element.tag === 'mouse-area' || element.tag === 'row') && click !== null),
          inUnselectable: Boolean(selectionCtx?.inUnselectable)
            || element.properties.get('selectable') === false
            || element.properties.get('selectable') === 'false',
        };
        return nativeWidgetNode(element, render(mountedChildren(element), owner, path, suppliedSlot, childSelectionCtx), click, close, listeners,
          registerFocusTarget(frame, owner, element.properties.get('id')), path, activation, owner.model,
              checkedViewportHooks(frame, owner, element, dispatch, () => current), selectionCtx);
      });
    }

    frame.view = widget(root, [], 'root', null, {});
    return frame;
  }

  function registerFocusTarget(frame, owner, id) {
    if (!owner.definition.focus || !id) return null;
    let targets = frame.focusTargets.get(owner.path);
    if (targets === undefined) {
      targets = new Map();
      frame.focusTargets.set(owner.path, targets);
    }
    const existing = targets.get(id);
    if (existing !== undefined) {
      existing.duplicate = true;
      return null;
    }
    // These VNodes are assembled before Vue renders. A host marker lets
    // the committed frame find its element without relying on a render ref.
    const target = { marker: `${focusScope}-${nextFocusMarker++}`, duplicate: false };
    targets.set(id, target);
    return target.marker;
  }

  function applyFrameFocus(frame) {
    if (!active || current !== frame) return;
    for (let index = frame.effects.focus.length - 1; index >= 0; index -= 1) {
      const { path, target } = frame.effects.focus[index];
      const match = frame.focusTargets.get(path)?.get(focusTargetId(target));
      if (match === undefined || match.duplicate) continue;
      const element = globalThis.document?.querySelector(`[data-auto-checked-focus="${match.marker}"]`);
      if (!element || element.disabled || typeof element.focus !== 'function') continue;
      element.focus();
      break;
    }
    frame.effects.focus.length = 0;
  }

  function registerRouteActivation(frame, owner, site, event) {
    const key = JSON.stringify([owner.definition.name, owner.path, site, event.message, event.types, event.values]);
    const previous = frame.activations.get(key);
    if (previous !== undefined) previous.duplicate = true;
    const target = { key, marker: `${focusScope}-${nextFocusMarker++}`, duplicate: previous !== undefined };
    frame.activations.set(key, target);
    return target;
  }

  function restoreRouteActivation(frame) {
    const pending = routeFocus?.restore;
    if (!active || !mounted || frame === null || current !== frame || !pending || router.currentRoute.value.fullPath !== pending.from) return;
    const target = frame.activations.get(pending.key);
    if (!target || target.duplicate) return;
    const element = document.querySelector(`[data-auto-route-activation="${target.marker}"]`);
    if (!element || element.disabled || !element.matches('button, a[href], [tabindex]')) return;
    element.focus({ preventScroll: true });
    if (document.activeElement === element) routeFocus.restore = null;
  }

  const stopRouteFocus = aceRouting?.outlet ? router.afterEach((to, from, failure) => {
    if (failure || to.fullPath === from.fullPath) return;
    const origin = routeFocus.origins.at(-1);
    const request = routeFocus.requested;
    routeFocus.requested = null;
    routeFocus.restore = null;
    if (origin?.to === from.fullPath && origin.from === to.fullPath) {
      routeFocus.restore = routeFocus.origins.pop();
      void nextTick(() => restoreRouteActivation(current));
    } else if (request?.from === from.fullPath && request.to === to.fullPath) {
      routeFocus.origins.push(request);
    } else {
      routeFocus.origins.length = 0;
    }
  }) : null;

  async function applyFrameNavigation(frame) {
    if (!active || !mounted || aceRouting === null) return;
    for (const path of frame.effects.navigation.splice(0)) {
      if (!active) return;
      if (path === null) aceRouting.router.back();
      else {
        const activation = frame.effects.activation;
        const request = activation == null ? null : {
          key: activation,
          from: router.currentRoute.value.fullPath,
          to: router.resolve(path).fullPath,
        };
        routeFocus.requested = request;
        try {
          await router.push(path);
        } finally {
          if (routeFocus.requested === request) routeFocus.requested = null;
        }
      }
    }
  }

  function keep(frame) {
    const models = frame === null ? [] : Array.from(frame.models.values(), instance => [instance.model, instance.inputs]);
    if (directoryRequest !== null) models.push(...directoryRequest.changes.values());
    for (const transaction of pendingHttp) {
      for (const instance of transaction.models.values()) models.push([instance.model, instance.inputs]);
      models.push(Array.from(transaction.held));
    }
    a2x_widget_keep_models(models);
  }

  function publish(frame) {
    const model = frame.models.get('root')?.model;
    const nextPreferences = preferences.map(([, field]) => {
      const value = model[field];
      return typeof value === 'boolean' ? String(value) : a2x_str_utf8(value);
    });
    if (routedStore !== null) {
      const next = routedStores.map(entry => entry.fields.map(field => storeData(model[field])));
      if (!routedStore.commit(frame.storeBase, next, sameWidgetValue)) return false;
      frame.storeBase = routedStore.read();
    }
    for (const transaction of pendingHttp) {
      // A Web wait rebases onto the current owners when its reply arrives.
      if (!transaction.web && !httpOwnersCurrent(transaction, frame)) cancelWidgetHttp(transaction);
    }
    keep(frame);
    if (current !== null) {
      for (const [index, [key]] of preferences.entries()) {
        if (savedPreferences[index] !== nextPreferences[index]) {
          try { globalThis.localStorage?.setItem(key, nextPreferences[index]); } catch {}
        }
      }
      current.models.clear();
      current.timerOwners.clear();
      current.initActions.clear();
      current.view = null;
    }
    savedPreferences = nextPreferences;
    current = frame;
    rendered.value = frame.view;
    if (appearance !== null) {
      const { family, mode } = aceAppearance;
      const darkToggle = mode.field === undefined ? null : model[mode.field];
      appearance.value = {
        family: family.field === undefined ? family.value : a2x_str_utf8(model[family.field]),
        mode: mode.field === undefined ? mode.value : darkToggle ? mode.whenTrue : mode.whenFalse,
        darkToggle,
      };
    }
    if (frame.effects.focus.length !== 0) void nextTick(() => applyFrameFocus(frame));
    if (mounted) {
      if (routeFocus?.restore) void nextTick(() => restoreRouteActivation(frame));
      if (frame.effects.navigation.length !== 0) void nextTick(() => applyFrameNavigation(frame));
      reconcileTimers(frame.timerOwners);
      startPendingMutation();
      scheduleInitActions();
    }
    return true;
  }

  function refreshRoutedStore() {
    if (!active || current === null || routedStore.read() === current.storeBase || pendingHttp.size !== 0) return;
    a2x_widget_begin_frame();
    try {
      if (!publish(draw())) keep(current);
    } catch (error) {
      keep(current);
      throw error;
    }
  }

  function scheduleInitActions() {
    if (current.initActions.size === 0) initActionBudget = null;
    if (current.initActions.size === 0 || initActionsScheduled || directoryRequest !== null) return;
    initActionsScheduled = true;
    // Mount and patch the VNodes before invoking any parent handlers.
    void nextTick(() => {
      initActionsScheduled = false;
      if (!mounted || current.initActions.size === 0 || directoryRequest !== null) return;
      const frame = current;
      const actions = Array.from(frame.initActions.values()).flat();
      frame.initActions.clear();
      initActionBudget ??= { remaining: 4096 };
      try {
        dispatchActions(frame, actions, null, initActionBudget);
      } catch (error) {
        initActionBudget = null;
        throw error;
      }
    });
  }

  function reconcileTimers(owners) {
    for (const [path, schedule] of scheduled) {
      if (owners.get(path)?.definition === schedule.definition) continue;
      for (const handle of schedule.handles) clearInterval(handle);
      scheduled.delete(path);
    }
    for (const [path, { definition }] of owners) {
      if (scheduled.has(path)) continue;
      const schedule = { definition, handles: [] };
      scheduled.set(path, schedule);
      for (const timer of definition.timers) {
        schedule.handles.push(setInterval(() => {
          const frame = current;
          const owner = frame?.timerOwners.get(path);
          if (!active || owner === undefined || scheduled.get(path) !== schedule) return;
          if (directoryRequest !== null && path === 'root') return;
          if (Array.from(pendingHttp).some(transaction => transaction.touched.has(path))) return;
          const action = checkedWidgetAction(owner, { message: timer.message, types: [], values: [] });
          const enabled = timer.condition === null ? null : () => timer.condition(...widgetArguments(owner));
          dispatch(frame, action, enabled);
        }, timer.interval));
      }
    }
  }

  function pendingDirectoryPath(path, model) {
    if (fileDirectory === null || path !== 'root' || !model.file_request_pending) return null;
    return a2x_str_utf8(model.file_request_path);
  }

  function cancelDirectoryRequest() {
    const request = directoryRequest;
    directoryRequest = null;
    request?.controller.abort();
  }

  async function finishDirectoryRequest(request, path) {
    let directory;
    try {
      directory = await fileDirectory.read(path, request.controller.signal, fileDirectory.includeExtension);
    } catch {
      directory = null;
    }
    if (directoryRequest !== request || !active || current !== request.frame) return;
    directoryRequest = null;
    if (fileDirectory.lease.aborted) {
      keep(current);
      scheduleInitActions();
      return;
    }
    a2x_widget_begin_frame();
    try {
      const entries = a2x_list_new(fileDirectory.entryTag);
      const ownedText = value => a2x_str_to_owned(a2x_str_lit(value));
      for (const entry of directory?.entries ?? []) {
        const row = { ...entry, name: ownedText(entry.name), path: ownedText(entry.path) };
        if (fileDirectory.includeExtension) row.extension = ownedText(entry.extension);
        a2x_list_push(entries, row);
      }
      const listing = { ok: directory !== null, path: ownedText(directory?.path ?? ''), entries };
      const instance = current.models.get('root');
      const handler = instance.definition.handlers[fileDirectory.reply];
      const changes = request.changes;
      const model = handler.run(...widgetArguments({ ...instance, model: changes.get('root') }), listing);
      if (pendingDirectoryPath('root', model) !== null) {
        throw new Error('ace.widget.file-reply: directory reply must clear the pending request');
      }
      changes.set('root', model);
      collectWidgetEffects(instance, model, request.effects);
      if (!publish(draw(changes, request.effects, request.storeBase))) keep(current);
    } catch (error) {
      keep(current);
      throw error;
    }
    deliverMutationReply();
  }

  function startDirectoryRequest(frame, changes, path, effects = widgetEffects(), storeBase = frame.storeBase) {
    cancelDirectoryRequest();
    if (fileDirectory.lease.aborted) {
      keep(current);
      return;
    }
    const request = { frame, changes, effects, storeBase, controller: new AbortController() };
    directoryRequest = request;
    keep(current);
    void finishDirectoryRequest(request, path);
  }

  function startPendingMutation() {
    if (fileMutation === null || fileMutation.lease.aborted || mutationRequest !== null) return;
    const model = current.models.get('root').model;
    if (!model.file_mutation_pending) return;
    const request = { controller: new AbortController(), result: null };
    const operation = a2x_str_utf8(model.file_mutation_operation);
    const path = a2x_str_utf8(model.file_mutation_path);
    const target = a2x_str_utf8(model.file_mutation_target);
    mutationRequest = request;
    void finishMutationRequest(request, operation, path, target);
  }

  async function finishMutationRequest(request, operation, path, target) {
    let ok;
    try {
      ok = await fileMutation.apply(operation, path, target, request.controller.signal);
    } catch {
      ok = false;
    }
    if (!active || mutationRequest !== request || fileMutation.lease.aborted) return;
    request.result = ok;
    deliverMutationReply();
  }

  function deliverMutationReply() {
    if (mutationRequest === null || mutationRequest.result === null || directoryRequest !== null) return;
    if (!active || fileMutation.lease.aborted) return;
    // A pending read owns a newer staged model. Once it settles, deliver
    // to the published root so its state survives navigation and redraws.
    const instance = current.models.get('root');
    a2x_widget_begin_frame();
    try {
      const handler = instance.definition.handlers[fileMutation.reply];
      const model = handler.run(...widgetArguments(instance), mutationRequest.result);
      if (model.file_mutation_pending) {
        throw new Error('ace.widget.file-reply: mutation reply must clear the pending request');
      }
      const path = pendingDirectoryPath('root', model);
      const changes = new Map([['root', model]]);
      const effects = widgetEffects();
      collectWidgetEffects(instance, model, effects);
      const next = draw(changes, effects, current.storeBase);
      // Commit the reply before a refresh can be replaced or canceled.
      const published = publish(next);
      mutationRequest = null;
      if (!published) keep(current);
      if (published && path !== null) startDirectoryRequest(next, changes, path);
    } catch (error) {
      keep(current);
      throw error;
    }
  }

  function httpOwnersCurrent(transition, frame) {
    if (!active || frame === null) return false;
    for (const path of transition.touched) {
      const before = transition.models.get(path);
      const after = frame.models.get(path);
      if (!before || !after || after.definition !== before.definition || after.model !== before.model ||
          !sameWidgetValue(before.inputs, after.inputs)) return false;
    }
    return true;
  }

  function cancelWidgetHttp(transition) {
    pendingHttp.delete(transition);
    transition.controller?.abort();
    transition.iterator.return();
  }

  function* applyWidgetAction(transition, action) {
    if (transition.budget.remaining-- === 0) throw new Error('ace.widget.outbound: transition limit exceeded');
    transition.touched.add(action.path);
    const instance = transition.models.get(action.path);
    const fields = sharedFields.get(instance?.definition);
    if (fields !== undefined) transition.touched.add('root');
    if (transition.controller !== null && !httpOwnersCurrent(transition, current)) return;
    let model = transition.changes.get(action.path) ?? instance.model;
    let inputs = instance.inputs;
    let rootModel;
    if (fields !== undefined) {
      rootModel = transition.changes.get('root') ?? installRoutedStore(
        transition.models.get('root').model,
        transition.storeBase === current.storeBase ? null : transition.storeBase,
      );
      model = shareStoreFields(model, rootModel, fields);
    }
    if (hasHttp || routedStore !== null || fields !== undefined) {
      if (transition.inputs.has(action.path)) {
        inputs = transition.inputs.get(action.path);
      } else {
        // Changes made before a yield belong to the transition's private state.
        [model, inputs] = a2x_widget_copy_state([model, inputs]);
        if (action.path === 'root' && transition.storeBase !== current.storeBase) {
          model = installRoutedStore(model, transition.storeBase);
        }
        transition.inputs.set(action.path, inputs);
      }
    }
    const previous = withWidgetContext({ ...instance, inputs }, model);
    const payload = action.values.map((value, index) => widgetScalar(action.types[index], value));
    const result = action.handler.run(...widgetArguments({ ...instance, inputs, model: previous }), ...payload);
    model = action.handler.suspends ? yield* result : result;
    transition.changes.set(action.path, model);
    if (fields !== undefined) {
      const updatedRoot = shareStoreFields(rootModel, model, fields);
      if (updatedRoot !== rootModel) transition.changes.set('root', updatedRoot);
    }
    collectWidgetEffects(instance, model, transition.effects);
    for (const target of outboundWidgetActions(instance, model)) {
      yield* applyWidgetAction(transition, target);
    }
  }

  function* applyWidgetActions(transition, actions) {
    for (const action of actions) yield* applyWidgetAction(transition, action);
  }

  function dispatch(frame, action, enabled = null, activation = null) {
    dispatchActions(frame, [action], enabled, { remaining: 4096 }, activation);
  }

  function dispatchActions(frame, actions, enabled, budget, activation = null) {
    if (!active || current !== frame) return;
    requestIssue.value = null;
    a2x_widget_begin_frame();
    if (enabled !== null) {
      try {
        if (!enabled()) {
          keep(current);
          return;
        }
      } catch (error) {
        keep(current);
        throw error;
      }
    }
    const transition = {
      sequence: nextTransition++, models: frame.models, touched: new Set(), inputs: new Map(), actions,
      changes: new Map(), effects: widgetEffects(), budget, held: new Set(), controller: null,
      storeBase: routedStore?.read() ?? null, retryable: true,
      opensOutlet: !outletReady && actions.some(action =>
        action.path === 'root' && action.handler === aceComponents[root].handlers.Init),
    };
    transition.effects.activation = activation;
    transition.iterator = applyWidgetActions(transition, actions);
    advanceWidgetActions(transition, 'next');
  }

  function advanceWidgetActions(transition, method, value) {
    try {
      const step = a2x_widget_step(transition.held, () => transition.iterator[method](value));
      if (!httpOwnersCurrent(transition, current)) {
        cancelWidgetHttp(transition);
        keep(current);
      } else if (step.done) {
        pendingHttp.delete(transition);
        const previousOutlet = outletReady;
        outletReady ||= transition.opensOutlet;
        if (!commitWidgetChanges(current, transition.changes, transition.effects, currentStoreBase(transition))) {
          outletReady = previousOutlet;
          keep(current);
        }
        if (routedStore !== null) refreshRoutedStore();
      } else {
        parkWidgetHttp(transition, step.value);
      }
    } catch (error) {
      cancelWidgetHttp(transition);
      keep(current);
      throw error;
    }
  }

  async function resumeWidgetWeb(transition, request) {
    let method = 'next';
    let value;
    try {
      // The runtime settles a Web call itself: `{ ok, value }` or a trap input.
      value = await request;
    } catch (error) {
      method = 'throw';
      value = error;
    }
    if (!pendingHttp.has(transition)) return;
    rebaseWebWait(transition);
    a2x_widget_begin_frame(transition.workBudget);
    try {
      advanceWidgetActions(transition, method, value);
    } catch (error) {
      if (method !== 'throw' || error !== value) throw error;
      requestIssue.value = { retry: null };
    }
  }

  // PLAN-216: a Web wait is user-paced (a picked file), so a sibling
  // transition may well replace the page model meanwhile. The waiting
  // transition adopts the current owners and carries over what it changed
  // before waiting, so its reply lands on the page the user sees now. An
  // owner whose widget definition changed is still left alone.
  function rebaseWebWait(transition) {
    for (const path of transition.touched) {
      const before = transition.models.get(path);
      const after = current?.models.get(path);
      if (before === undefined || after === undefined) continue;
      if (after.definition !== before.definition || after.model === before.model) continue;
      const mine = transition.changes.get(path);
      if (mine !== undefined) {
        const merged = { ...after.model };
        for (const [key, value] of Object.entries(mine)) {
          if (value !== before.model[key]) merged[key] = value;
        }
        transition.changes.set(path, merged);
      }
      transition.models.set(path, after);
    }
  }

  function parkWidgetHttp(transition, request) {
    // PLAN-216: a host-bound Web call (`use.web <fn>` awaited with `.wait`)
    // yields its own Promise. It is neither cancellable nor retryable: the
    // export already runs, so the transition only waits for its outcome.
    if (typeof request?.then === 'function') {
      transition.web = true;
      if (transition.controller === null) {
        transition.models = new Map(transition.models);
        transition.controller = new AbortController();
      }
      transition.workBudget = a2x_widget_work_budget();
      pendingHttp.add(transition);
      keep(current);
      void resumeWidgetWeb(transition, request);
      return;
    }
    // Http.get_json yields a URL. Http.get yields a typed GET descriptor
    // because its continuation consumes text, just like the write methods.
    const read = typeof request === 'string' || request?.method === 'GET';
    const validRequest = typeof request === 'string' || (typeof request?.url === 'string' &&
      (['GET', 'DELETE'].includes(request.method) ? request.json === undefined
        : ['PUT', 'PATCH', undefined, 'POST'].includes(request.method) && typeof request.json === 'string'));
    if (!validRequest) {
      throw new Error('ace.widget.http: invalid request');
    }
    transition.retryable &&= read;
    if (transition.controller === null) {
      transition.models = new Map(transition.models);
      transition.controller = new AbortController();
    }
    const overlapping = Array.from(pendingHttp).filter(other => other !== transition &&
      Array.from(transition.touched).some(path => other.touched.has(path)));
    if (overlapping.some(other => other.sequence > transition.sequence)) {
      cancelWidgetHttp(transition);
      keep(current);
      return;
    }
    for (const other of overlapping) cancelWidgetHttp(other);
    transition.workBudget = a2x_widget_work_budget();
    pendingHttp.add(transition);
    keep(current);
    void resumeWidgetHttp(transition, request);
  }

  async function resumeWidgetHttp(transition, request) {
    let method = 'next';
    let value;
    try {
      value = await requestWidgetJson(request, transition.controller.signal, fileBackend);
    } catch (error) {
      method = 'throw';
      value = error;
    }
    if (!pendingHttp.has(transition)) return;
    a2x_widget_begin_frame(transition.workBudget);
    try {
      advanceWidgetActions(transition, method, value);
    } catch (error) {
      if (method !== 'throw' || error !== value) throw error;
      const { actions, retryable, effects: { activation } } = transition;
      const issue = { retry: null };
      if (retryable) issue.retry = () => {
        if (!active || !current || requestIssue.value !== issue || !actions.every(action => {
          const owner = current.models.get(action.path);
          return owner && Object.values(owner.definition.handlers).includes(action.handler);
        })) return;
        dispatchActions(current, actions, null, { remaining: 4096 }, activation);
      };
      requestIssue.value = issue;
    }
  }

  // PLAN-216: a transition that waited (a picked file, an HTTP read) and left
  // the Store exactly as it found it commits on the Store's current value.
  // Its page changes came from the awaited reply, not from the stale Store. A
  // transition that wrote Store fields keeps its base and is still dropped
  // when the Store moved: that is the lost update the base guards against.
  function currentStoreBase(transition) {
    const base = transition.storeBase;
    const live = routedStore?.read();
    const root = transition.changes.get('root');
    if (routedStore === null || base === null || live === base || root === undefined) return base;
    const wrote = routedStores.some((entry, at) => entry.fields.some((field, index) =>
      !sameWidgetValue(storeData(root[field]), base[at][index])));
    if (wrote) return base;
    transition.changes.set('root', installRoutedStore(root, live));
    return live;
  }

  function commitWidgetChanges(frame, changes, effects, storeBase) {
    let rootModel = changes.get('root');
    if (fileOpen !== null && rootModel?.file_open_pending) {
      const instance = frame.models.get('root');
      const handler = instance.definition.handlers[fileOpen.reply];
      rootModel = handler.run(...widgetArguments({ ...instance, model: rootModel }), fileOpen.unavailable);
      if (rootModel.file_open_pending) {
        throw new Error('ace.widget.file-reply: open reply must clear the pending request');
      }
      changes.set('root', rootModel);
      collectWidgetEffects(instance, rootModel, effects);
    }
    const path = rootModel === undefined ? null : pendingDirectoryPath('root', rootModel);
    if (path !== null) {
      startDirectoryRequest(frame, changes, path, effects, storeBase);
      return true;
    } else {
      const next = draw(changes, effects, storeBase);
      cancelDirectoryRequest();
      if (!publish(next)) return false;
      deliverMutationReply();
      return true;
    }
  }

  function onShortcut(event) {
    if (event.defaultPrevented || event.repeat || event.isComposing || event.metaKey || current === null) return;
    const key = (event.ctrlKey ? 'Ctrl+' : '') + (event.altKey ? 'Alt+' : '') + event.key;
    if (!Object.hasOwn(shortcuts, key)) return;
    // PLAN-120：动作声明了 `enabled_if` 且当前为假时不派发。
    if (!actionEnabled(shortcuts[key], current.models.get('root').model)) return;
    if (key === 'Escape' && document.querySelector('dialog:modal')) return;
    if (key === event.key && key !== 'Escape' && key !== 'Tab' && event.target instanceof Element &&
        event.target.closest('input, textarea, select, [contenteditable="true"]')) return;
    const owner = current.models.get('root');
    const action = checkedWidgetAction(owner, { message: shortcuts[key], types: [], values: [] });
    event.preventDefault();
    dispatch(current, action);
  }
  const hasShortcuts = Object.keys(shortcuts).length !== 0;
  const stopStore = routedStore?.subscribe(refreshRoutedStore);

  onMounted(() => {
    if (current === null) return;
    mounted = true;
    if (routeFocus?.restore) void nextTick(() => restoreRouteActivation(current));
    if (current.effects.navigation.length !== 0) void nextTick(() => applyFrameNavigation(current));
    if (hasShortcuts) window.addEventListener('keydown', onShortcut);
    reconcileTimers(current.timerOwners);
    // PLAN-120（T-06）：FileDialog 子件的宿主泵（见 pumpFileDialogs）。
    fileDialogPump = setInterval(() => {
      if (active && current !== null) pumpFileDialogs(current, fileDialogSlots);
    }, 100);
    if (fileDirectory !== null) {
      const model = current.models.get('root').model;
      const path = pendingDirectoryPath('root', model);
      if (path !== null) startDirectoryRequest(current, new Map([['root', model]]), path);
    }
    startPendingMutation();
    scheduleInitActions();
  });

  onBeforeUnmount(() => {
    if (hasShortcuts) window.removeEventListener('keydown', onShortcut);
    active = false;
    if (fileDialogPump !== null) clearInterval(fileDialogPump);
    fileDialogSlots.clear();
    if (stopRouteFocus !== null) {
      stopRouteFocus();
      delete router[routeFocusKey];
    }
    stopStore?.();
    mounted = false;
    for (const transition of pendingHttp) cancelWidgetHttp(transition);
    cancelDirectoryRequest();
    mutationRequest?.controller.abort();
    mutationRequest = null;
    reconcileTimers(new Map());
    current?.models.clear();
    current?.timerOwners.clear();
    current?.initActions.clear();
    if (current !== null) current.view = null;
    current = null;
    rendered.value = null;
    requestIssue.value = null;
    keep(null);
  });

  a2x_widget_begin_frame();
  try {
    publish(draw());
  } catch (error) {
    keep(null);
    throw error;
  }
  function paletteFor(name) {
    const tree = globalThis.__AUTO_TREE_THEMES__;
    if (tree && Object.hasOwn(tree, name)) return tree[name];
    const composed = globalThis.__AUTO_COMPOSED_THEME__;
    if (composed?.name === name) return composed;
    return Object.hasOwn(aceAppearancePalettes, name) ? aceAppearancePalettes[name] : null;
  }

  function setAppearance(selector, value) {
    const binding = aceAppearance[selector];
    if (!active || current === null || binding.field === undefined) return;
    if (selector === 'family' ? typeof value !== 'string' || !paletteFor(value) : typeof value !== 'boolean') return;
    const model = current.models.get('root').model;
    a2x_widget_begin_frame();
    try {
      const next = { ...model, [binding.field]: selector === 'family' ? widgetScalar('str', value) : value };
      if (!publish(draw(new Map([['root', next]])))) keep(current);
    } catch (error) {
      keep(current);
      throw error;
    }
  }

  function renderView() {
    const issue = requestIssue.value;
    const notice = issue && h('div', { role: 'alert', class: 'flex items-center gap-3 p-3' }, [
      'Unable to complete the request.',
      issue.retry && h('button', { type: 'button', onClick: issue.retry }, 'Retry'),
    ]);
    // Keep the routed subtree in the same fragment when the notice changes.
    const view = [notice, h(Fragment, null, rendered.value)];
    if (appearance?.value == null) return view;
    const { family, mode } = appearance.value;
    const palette = paletteFor(family)?.[mode] ?? {};
    return h('div', {
      'data-auto-theme-root': '1',
      class: ['contents', mode === 'dark' && 'dark'],
      style: Object.fromEntries(Object.entries(palette).map(([key, value]) => [`--${key}`, value])),
    }, view);
  }

  return {
    name: 'AcePackageView',
    setup: () => renderView,
    appearance: appearance === null ? null : {
      family: computed({ get: () => appearance.value?.family, set: value => setAppearance('family', value) }),
      mode: computed({ get: () => appearance.value?.darkToggle, set: value => setAppearance('mode', value) }),
    },
  };
}
