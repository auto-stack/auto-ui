"""Compile Store widget packages and link their local service implementation."""
from concurrent.futures import ThreadPoolExecutor
import json
import re
from pathlib import Path

from aace_store_ir import Program
from aace_store_package import check


def compile_store(package, frontend, out, backend, sdk, vm_src, jobs, *, namespace="ui", emit_trap=True, async_reads=None):
    from aace_app_codegen import compile_app
    from aace_store_frontend import parse_store_module
    from aace_ui import digest, write_json
    ast = out / "ast"
    ast.mkdir(parents=True)

    def parse(name):
        item = package["modules"][name]
        _, stats = parse_store_module(frontend, Path(item["path"]), ast, name)
        check(stats["source"] == item["sha256"], f"source changed during parse: {name}")
        return name, stats

    with ThreadPoolExecutor(max_workers=jobs) as pool:
        modules = dict(pool.map(parse, package['order']))
    write_json(ast / "index.json", dict(frontend=digest(frontend), modules=modules))
    prog = Program(package)
    if async_reads:
        prog.bindings = lambda p, groups, b, _sources: bindings(p, groups, b, async_reads=async_reads)
    return compile_app(prog, backend, sdk, out / "code", vm_src, jobs, namespace=namespace, emit_trap=emit_trap)


def emit_store(source, package, async_reads=None):
    from aace_store_view import Layout
    check(source.replace("\r\n", "\n") == Path(package['entry']).read_text(encoding="utf8"),
          "source is not the package entry")
    return Layout(Program(package), async_reads=async_reads).emit()


def _service(p, name, callback, call):
    """Generate a typed adapter for service:<name> request/completion bindings."""
    def slot(key):
        return p.fields[p.name(p.store, name + "_" + key)][1]

    api = [f for f in p.functions if f.module == "back.api"]
    result = p.messages[callback]
    check(len(result) == 1 and set(p.types[result[0]]) == {"request", "ok", "status", "rows"},
          f"unsupported completion type {result}")
    rows = p.types[result[0]]["rows"]
    listing, = [f for f in api if not f.params and f.result == rows]
    cases = []
    for fn in api:
        args = [f"slot({slot(k)})" for k, t in fn.params]
        invoke = call(fn, args)
        if fn == listing:
            body = "true"
        elif fn.result.startswith("?"):
            body = f"{invoke} != 0"
        elif fn.result == "bool":
            body = f"host(10, {invoke}, 0, 0) == 1"
        else:
            body = f"{{ {invoke}; true }}"
        cases.append(f'"{fn.local_name}" => {body},')
    completion = call(p.names[p.entry, callback], ["arg(completion)"])
    return f'''
        if field({slot("pending")}) == true {{
            let request = field({slot("request")});
            let operation = field({slot("operation")});
            let success = match operation.as_str().unwrap_or_default() {{
                {chr(10).join(cases)}
                _ => {{ heap(|a| a.failed = true); false }}
            }};
            let rows = {call(listing, [])};
            let rows = heap(|a| a.get(rows).cloned().unwrap_or_default());
            let completion = json!({{"request":request, "ok":true,
                "status":if success {{ 0 }} else {{ 404 }}, "rows":rows}});
            {completion};
        }}'''


def _async_reads_code(p, async_reads, call):
    """Emit opt-in non-blocking read-only worker suspension for declared Store handlers."""
    resolved = []
    fn_index = {fn.symbol: i for i, fn in enumerate(p.functions)}
    for msg_name, target in sorted(async_reads.items()):
        check(msg_name in p.messages, f"unknown async_read message {msg_name}")
        if "." in target:
            mod, lname = target.rsplit(".", 1)
            fn = p.names.get((mod, lname))
        else:
            matches = [f for f in p.functions if f.module == "back.api" and f.local_name == target]
            if not matches:
                matches = [f for f in p.functions if f.local_name == target and not f.handler]
            check(len(matches) == 1, f"ambiguous or missing async_read target {target!r}")
            fn = matches[0]
        check(fn is not None, f"unknown async_read target {target!r}")
        resolved.append((msg_name, fn_index[fn.symbol], fn))

    target_arms = []
    for msg_name, idx, _ in resolved:
        pat = "(..)" if p.messages[msg_name] else ""
        target_arms.append(f"AppMsg::{msg_name}{pat} => Some({idx}),")

    arity_arms = []
    worker_arms = []
    seen_idx = set()
    for _, idx, fn in resolved:
        if idx in seen_idx:
            continue
        seen_idx.add(idx)
        n = len(fn.params)
        arity_arms.append(f"{idx} => Some({n}),")
        load_args = [f"arg(args[{j}].clone())" for j in range(n)]
        worker_arms.append(f"{idx} => {call(fn, load_args)},")

    return f'''
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AsyncOutcome {{
    Committed,
    Pending,
    Noop,
    Failed,
}}

enum AsyncStep {{
    Capture {{ target_idx: i32 }},
    Suspended {{ fn_idx: i32, args: Vec<V> }},
    Complete {{ expected_idx: i32, expected_args: Vec<V>, result: V }},
    Consumed,
}}

thread_local! {{
    static ASYNC_STEP: std::cell::RefCell<Option<AsyncStep>> = const {{ std::cell::RefCell::new(None) }};
}}

struct AsyncClear;
impl Drop for AsyncClear {{
    fn drop(&mut self) {{
        ASYNC_STEP.with(|slot| slot.replace(None));
    }}
}}

fn async_read_arity(idx: i32) -> Option<usize> {{
    match idx {{
        {chr(10).join(arity_arms)}
        _ => None,
    }}
}}

fn async_extract_args(arity: usize, x: i32, y: i32, z: i32, more: [i32; 32]) -> Vec<V> {{
    let mut handles = Vec::with_capacity(arity);
    for i in 0..arity {{
        let h = match i {{
            0 => x,
            1 => y,
            2 => z,
            k => more[k - 3],
        }};
        handles.push(h);
    }}
    heap(|a| handles.into_iter().map(|h| a.get(h).cloned().unwrap_or(V::Null)).collect())
}}

fn async_intercept(idx: i32, x: i32, y: i32, z: i32, more: [i32; 32]) -> Option<i32> {{
    let arity = async_read_arity(idx)?;
    ASYNC_STEP.with(|slot| {{
        let mut guard = slot.borrow_mut();
        let state = guard.as_mut()?;
        match std::mem::replace(state, AsyncStep::Consumed) {{
            AsyncStep::Capture {{ target_idx }} if target_idx == idx => {{
                let args = async_extract_args(arity, x, y, z, more);
                *state = AsyncStep::Suspended {{ fn_idx: idx, args }};
                heap(|a| a.failed = true);
                Some(0)
            }}
            AsyncStep::Complete {{ expected_idx, expected_args, result }} if expected_idx == idx => {{
                let args = async_extract_args(arity, x, y, z, more);
                if args == expected_args {{
                    Some(arg(result))
                }} else {{
                    heap(|a| a.failed = true);
                    Some(0)
                }}
            }}
            AsyncStep::Capture {{ target_idx }} => {{
                *state = AsyncStep::Capture {{ target_idx }};
                None
            }}
            _ => {{
                heap(|a| a.failed = true);
                Some(0)
            }}
        }}
    }})
}}

fn run_async_read(fn_idx: i32, args: &[V], model: &V, db: &V) -> Option<V> {{
    heap(|a| a.load(model, db));
    let ret = match fn_idx {{
        {chr(10).join(worker_arms)}
        _ => return None,
    }};
    heap(|a| {{
        let frame = std::mem::take(a);
        if frame.failed {{ None }} else {{ frame.get(ret).cloned() }}
    }})
}}

struct AsyncJob {{
    fn_idx: i32,
    args: Vec<V>,
    model: V,
    db: V,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AsyncTicket(u64);

struct AsyncQueue {{
    jobs: Option<std::sync::mpsc::SyncSender<AsyncJob>>,
    replies: std::sync::mpsc::Receiver<Result<V, String>>,
    accepted: u64,
    returned: u64,
}}

impl AsyncQueue {{
    fn new(capacity: u16) -> std::io::Result<Self> {{
        let cap = usize::from(capacity.max(1));
        let (jobs, incoming) = std::sync::mpsc::sync_channel::<AsyncJob>(cap);
        let (outgoing, replies) = std::sync::mpsc::sync_channel::<Result<V, String>>(cap);
        std::thread::Builder::new()
            .name("aace-async-read".into())
            .spawn(move || {{
                for job in incoming {{
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{
                        if let Ok(ms_raw) = std::env::var("AACE_ASYNC_TEST_DELAY_MS") {{
                            if let Ok(ms) = ms_raw.trim().parse::<u64>() {{
                                if ms > 0 {{
                                    std::thread::sleep(std::time::Duration::from_millis(ms));
                                }}
                            }}
                        }}
                        run_async_read(job.fn_idx, &job.args, &job.model, &job.db)
                    }}));
                    let reply = match outcome {{
                        Ok(Some(v)) => Ok(v),
                        Ok(None) => Err("aace_async_read_failed".to_owned()),
                        Err(_) => Err("aace_async_read_panicked".to_owned()),
                    }};
                    let _ = outgoing.send(reply);
                }}
            }})?;
        Ok(Self {{ jobs: Some(jobs), replies, accepted: 0, returned: 0 }})
    }}

    fn pending(&self) -> u64 {{ self.accepted - self.returned }}

    fn try_submit(&mut self, job: AsyncJob) -> Result<AsyncTicket, &'static str> {{
        let Some(jobs) = self.jobs.as_ref() else {{ return Err("closed"); }};
        if self.pending() >= 1 {{ return Err("full"); }}
        let next = self.accepted.checked_add(1).ok_or("exhausted")?;
        match jobs.try_send(job) {{
            Ok(()) => {{ self.accepted = next; Ok(AsyncTicket(next)) }}
            Err(std::sync::mpsc::TrySendError::Full(_)) => Err("full"),
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {{ self.jobs = None; Err("closed") }}
        }}
    }}

    fn try_result(&mut self) -> Option<(AsyncTicket, Result<V, String>)> {{
        if self.pending() == 0 {{ return None; }}
        let reply = match self.replies.try_recv() {{
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {{
                self.jobs = None;
                Err("aace_async_worker_disconnected".to_owned())
            }}
        }};
        self.returned += 1;
        Some((AsyncTicket(self.returned), reply))
    }}
}}

struct AsyncPending {{
    ticket: AsyncTicket,
    msg: AppMsg,
    fn_idx: i32,
    args: Vec<V>,
    revision: u64,
}}

#[derive(Default)]
struct AsyncDriver {{
    queue: Option<AsyncQueue>,
    pending: Option<AsyncPending>,
    later: std::collections::VecDeque<AppMsg>,
}}

#[derive(Clone, Default)]
pub struct AsyncReads(std::rc::Rc<std::cell::RefCell<AsyncDriver>>);

impl std::fmt::Debug for AsyncReads {{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{
        f.debug_struct("AsyncReads").field("busy", &self.busy()).finish()
    }}
}}

impl AsyncReads {{
    pub fn busy(&self) -> bool {{
        let d = self.0.borrow();
        d.pending.is_some() || !d.later.is_empty()
    }}
}}

fn async_read_target(msg: &AppMsg) -> Option<i32> {{
    match msg {{
        {chr(10).join(target_arms)}
        _ => None,
    }}
}}

impl App {{
    fn start_or_run_sync(&mut self, msg: AppMsg) -> AsyncOutcome {{
        let Some(target_idx) = async_read_target(&msg) else {{
            return if self.handle(msg) {{
                self.revision += 1;
                AsyncOutcome::Committed
            }} else {{
                AsyncOutcome::Failed
            }};
        }};
        let step_result = ASYNC_STEP.with(|slot| {{
            if slot.borrow().is_some() {{
                return Err("nested async entry");
            }}
            slot.replace(Some(AsyncStep::Capture {{ target_idx }}));
            let _clear = AsyncClear;
            let committed = self.handle(msg.clone());
            Ok((committed, slot.take()))
        }});
        match step_result {{
            Ok((true, Some(AsyncStep::Capture {{ .. }} | AsyncStep::Consumed))) => {{
                self.revision += 1;
                AsyncOutcome::Committed
            }}
            Ok((false, Some(AsyncStep::Suspended {{ fn_idx, args }}))) => {{
                let mut d = self.reads.0.borrow_mut();
                if d.queue.is_none() {{
                    let Ok(q) = AsyncQueue::new(1) else {{ return AsyncOutcome::Failed; }};
                    d.queue = Some(q);
                }}
                let job = AsyncJob {{
                    fn_idx,
                    args: args.clone(),
                    model: self.model.clone(),
                    db: self.db.clone(),
                }};
                let Ok(ticket) = d.queue.as_mut().unwrap().try_submit(job) else {{
                    return AsyncOutcome::Failed;
                }};
                d.pending = Some(AsyncPending {{
                    ticket,
                    msg,
                    fn_idx,
                    args,
                    revision: self.revision,
                }});
                AsyncOutcome::Pending
            }}
            _ => AsyncOutcome::Failed,
        }}
    }}

    fn poll_async(&mut self) -> AsyncOutcome {{
        let maybe_done = {{
            let mut d = self.reads.0.borrow_mut();
            if d.pending.is_some() {{
                match d.queue.as_mut().unwrap().try_result() {{
                    None => return AsyncOutcome::Noop,
                    Some((ticket, outcome)) => Some((d.pending.take().unwrap(), ticket, outcome)),
                }}
            }} else {{
                None
            }}
        }};
        if let Some((p, ticket, outcome)) = maybe_done {{
            if p.ticket != ticket || p.revision != self.revision {{
                return AsyncOutcome::Failed;
            }}
            let val = outcome.unwrap_or_else(|err| json!({{"ok": false, "err_code": err}}));
            let res = ASYNC_STEP.with(|slot| {{
                if slot.borrow().is_some() {{
                    return Err("nested async resume");
                }}
                slot.replace(Some(AsyncStep::Complete {{
                    expected_idx: p.fn_idx,
                    expected_args: p.args,
                    result: val,
                }}));
                let _clear = AsyncClear;
                let committed = self.handle(p.msg);
                Ok((committed, slot.take()))
            }});
            return match res {{
                Ok((true, Some(AsyncStep::Consumed))) => {{
                    self.revision += 1;
                    AsyncOutcome::Committed
                }}
                _ => AsyncOutcome::Failed,
            }};
        }}
        let next_msg = self.reads.0.borrow_mut().later.pop_front();
        if let Some(msg) = next_msg {{
            return self.start_or_run_sync(msg);
        }}
        AsyncOutcome::Noop
    }}

    fn on_async_msg(&mut self, msg: AppMsg) -> AsyncOutcome {{
        if matches!(msg, AppMsg::__AsyncPoll) {{
            return self.poll_async();
        }}
        if self.reads.busy() {{
            let mut d = self.reads.0.borrow_mut();
            if d.later.len() >= 256 {{
                return AsyncOutcome::Failed;
            }}
            d.later.push_back(msg);
            return AsyncOutcome::Pending;
        }}
        self.start_or_run_sync(msg)
    }}
}}
'''


def bindings(p, groups, backend, async_reads=None):
    from aace_store_dispatch import query_methods, route_code
    def quote(value):
        return json.dumps(value, ensure_ascii=False)
    lines = [Path(__file__).with_name("aace_store_host.rs").read_text(encoding="utf8")]
    ui_gen_dir = Path(__file__).resolve().parents[1] / "crates/auto-ui-compiler/src/ui_gen"
    has_autodown = any(
        t.text in ("autodown", "autodown_editor")
        for toks in p.views.values() for t in toks
    )
    if has_autodown:
        bridge = (ui_gen_dir / "editor_bridge.rs").read_text(encoding="utf8")
        bridge = bridge.replace(
            'editor.m6_scroll_state()',
            '{ let vp = editor.viewport_state(); (vp.first_visible_line, vp.scroll_y as u64) }',
        )
        bridge = bridge.replace(
            'if parse_json(&ce::code_editor_reveal_range(key, &request.to_string()))["ok"] != true {',
            'let _pos = |off: usize| -> ce::EditorPosition {\n'
            '                let pref = &self.text[..off];\n'
            '                let ln = pref.bytes().filter(|&v| v == b\'\\n\').count();\n'
            '                let col = pref.rsplit(\'\\n\').next().unwrap_or_default().len();\n'
            '                ce::EditorPosition { line: ln, byte: col }\n'
            '            };\n'
            '            let _ = request;\n'
            '            if ce::code_editor_reveal_range(key, ce::EditorRange { start: _pos(a), end: _pos(b) }, Some(self.rev), None).status != ce::RevealStatus::Applied {',
        )
        lines.append("#[allow(dead_code, unused_imports)]\nmod __native_editor_ops {\n"
                     + "pub(super) fn read_mode_copy() -> bool { auto_ui_runtime::ui::autodown_editor::core::read_mode_copy() }\n"
                     + "pub(super) fn read_mode_select_all() -> bool { auto_ui_runtime::ui::autodown_editor::core::read_mode_select_all() }\n"
                     + bridge + "\n"
                     + (ui_gen_dir / "editor_outline.rs").read_text(encoding="utf8") + "\n"
                     + (ui_gen_dir / "editor_anchor.rs").read_text(encoding="utf8") + "\n}")
    else:
        lines.append("""#[allow(dead_code, unused_variables)]
mod __native_editor_ops {
    use serde_json::{json, Value};
    pub(super) fn read_mode_copy() -> bool { false }
    pub(super) fn read_mode_select_all() -> bool { false }
    pub(super) fn parse_json(raw: &str) -> Value { serde_json::from_str(raw).unwrap_or_else(|e| json!({"ok":false,"error":e.to_string()})) }
    pub(super) fn focus(_k: &str) -> bool { false }
    pub(super) fn get_selection(_k: &str) -> String { String::new() }
    pub(super) fn view_snapshot(_k: &str) -> String { String::new() }
    pub(super) fn view_restore(_k: &str, _r: &str, _g: i64) -> String { json!({"status":"stale"}).to_string() }
    pub(super) fn reveal_range(_k: &str, _a: i64, _b: i64, _f: bool) -> bool { false }
    pub(super) fn set_find_highlights(_k: &str, _r: &str, _a: i64) -> bool { false }
    pub(super) fn replace_batch(_k: &str, _r: &str) -> bool { false }
    pub(super) fn replace_range(_k: &str, _a: i64, _b: i64, _s: &str) -> bool { false }
    pub(super) fn extract_outline(_s: &str, _f: &str, _r: i64) -> String { json!({"ok":false}).to_string() }
    pub(super) fn resolve_anchor(_s: &str, _f: &str, _r: i64, _q: &str) -> String { json!({"status":"missing"}).to_string() }
    pub(super) fn schedule_anchor_reveal(_s: i64, _k: &str, _m: &str, _l: i64, _a: &str, _i: &str, _us: i64, _ue: i64, _u: i64, _g: i64, _lb: &str) -> bool { false }
    pub(super) fn cancel_anchor_reveal() -> bool { false }
}""")
    lines.append("const LITERALS: &[&str] = &" + quote(p.constants) + ";")
    lines.append('const TRACK: &str = ' + quote("vm" if backend == "aav" else "desktop") + ";")
    media_root = p.package.get("media_root")
    lines.append("const MEDIA_ROOT: Option<&str> = "
                 + (f"Some({quote(media_root)})" if media_root else "None") + ";")
    fields, validators = [], []

    def valid(ty, var, mod):
        if ty.startswith("?"):
            return f'(({var}).is_null() || ({valid(ty[1:], var, mod)}))'
        if ty in ("Val", "any"):
            return "true"
        if ty in ("Object", "object", "Map", "map"):
            return f'({var}).is_object()'
        if ty in ("List", "list"):
            return f'({var}).is_array()'
        if length := re.fullmatch(r"\[(\d+)\](.+)", ty):
            size, element = length.groups()
            return f'({var}).as_array().is_some_and(|a| a.len() == {int(size)} && a.iter().all(|v| {valid(element, "v", mod)}))'
        if ty.startswith("[]"):
            return f'({var}).as_array().is_some_and(|a| a.iter().all(|v| {valid(ty[2:], "v", mod)}))'
        types = p.types_for(mod)
        if ty in types:
            return " && ".join(valid(t, f'&({var})["{k}"]', mod) for k, t in types[ty].items())
        return dict(str=f'({var}).is_string()', Str=f'({var}).is_string()',
                    int=f'({var}).as_i64().is_some()', i64=f'({var}).as_i64().is_some()',
                    u64=f'({var}).as_u64().is_some()',
                    float=f'({var}).is_number()', bool=f'({var}).is_boolean()')[ty]

    for key, (ty, _) in p.fields.items():
        mod = p.defaults[key][0]
        db = mod.startswith("back.")
        fields.append(f'("{key}",{str(db).lower()})')
        validators.append(valid(ty, f'&{"db" if db else "model"}["{key}"]', mod))
    lines.append("const FIELDS: &[(&str,bool)] = &[" + ",".join(fields) + "];")
    lines.append("fn valid_fields(model: &V, db: &V) -> bool {\n" + " &&\n".join(validators) + "\n}")
    units = {p.functions[i].symbol:(unit, local + 2)
             for unit, group in enumerate(groups) for local, i in enumerate(group)}

    def call(fn, args):
        unit, entry = units[fn.symbol]
        params = ", ".join(args)
        if backend == "aav":
            return f"vm::run_abc({unit}, {entry}, &[{params}])"
        return f"abc{unit}::{fn.symbol}({params})"

    local_get_arms = []
    seen_get_paths = set()
    for ep in p.package.get("endpoints", []):
        if ep.get("method") != "GET" or ":" in ep.get("path", ""):
            continue
        efn = p.names.get(("back.api", ep["function"]))
        if efn is None or efn.params or efn.symbol not in units:
            continue
        epath = ep["path"]
        if epath in seen_get_paths:
            continue
        seen_get_paths.add(epath)
        local_get_arms.append(
            f'{json.dumps(epath)} => {{ let h = {call(efn, [])}; '
            f'let body = heap(|a| {{ let v = a.get(h).cloned().unwrap_or(V::Null); '
            f'if let V::String(s) = v {{ s }} else {{ v.to_string() }} }}); '
            f'return arg(json!({{"status": 200, "body": body}})); }}'
        )
    local_get_block = ""
    if local_get_arms:
        local_get_block = (
            '\n        if op == 99 && x == 0 && !heap(|a| a.failed) {\n'
            '            if let Some(u) = heap(|a| a.get(y).and_then(|v| v.as_str()).map(|s| s.to_owned())) {\n'
            '                if u.starts_with(\'/\') {\n'
            '                    let path = u.split(\'?\').next().unwrap_or(&u);\n'
            '                    match path {\n                        '
            + '\n                        '.join(local_get_arms)
            + '\n                        _ => {}\n'
            '                    }\n'
            '                }\n'
            '            }\n'
            '        }'
        )

    lines.append('''fn host(op:i32,x:i32,y:i32,z:i32) -> i32 {''' + local_get_block + '''
        if op < 1000 { return heap(|a| a.checked(op, x,y,z)); }
        let more = heap(|a| a.more);'''
        + ('\n        if let Some(res) = async_intercept(op - 1000, x, y, z, more) { return res; }' if async_reads else '')
        + '''
        match op - 1000 {''')
    routes = []
    for i, fn in enumerate(p.functions):
        n = len(fn.params)
        args = ["x", "y", "z"] + [f"more[{j}]" for j in range(32)]
        check(n <= len(args), f"too many parameters {fn.name}")
        if fn.symbol in getattr(p, "extern_fns", {}):
            sidecar, local_name, fparams, _fres = p.extern_fns[fn.symbol]
            sc_types = []
            sc_info = p.package.get("rust_sidecars", {}).get(sidecar)
            if sc_info and Path(sc_info["path"]).is_file():
                m_sig = re.search(rf"pub\s+fn\s+{re.escape(local_name)}\s*\(([^)]*)\)",
                                  Path(sc_info["path"]).read_text(encoding="utf-8", errors="ignore"))
                if m_sig:
                    for part in m_sig.group(1).split(","):
                        if ":" in part:
                            sc_types.append(part.split(":", 1)[1].strip())
            conv = []
            call_arg_list = []
            for j, (_pname, pty) in enumerate(fparams):
                av = args[j]
                if pty in ("str", "Str"):
                    conv.append(f"let _a{j} = heap(|a| text(a.get({av}).unwrap_or(&V::Null)));")
                    rs_ty = sc_types[j] if j < len(sc_types) else ""
                    call_arg_list.append(f"_a{j}" if rs_ty == "String" else f"_a{j}.as_str()")
                elif pty in ("int", "i64", "u64"):
                    conv.append(f"let _a{j} = heap(|a| integer(a.get({av}).unwrap_or(&V::Null)).unwrap_or(0));")
                    call_arg_list.append(f"_a{j}")
                elif pty == "bool":
                    conv.append(f"let _a{j} = heap(|a| truthy(a.get({av}).unwrap_or(&V::Null)));")
                    call_arg_list.append(f"_a{j}")
                else:
                    conv.append(f"let _a{j} = heap(|a| a.get({av}).cloned().unwrap_or(V::Null));")
                    call_arg_list.append(f"_a{j}")
            call_args = ", ".join(call_arg_list)
            lines.append(f"{i} => {{ {' '.join(conv)} arg(V::from(crate::{sidecar}::{local_name}({call_args}))) }},")
        else:
            lines.append(f"{i} => {call(fn, args[:n])},")
        if fn.name in p.messages:
            variables = [f"x{j}" for j in range(n)]
            pattern = "(" + ",".join(variables) + ")" if variables else ""
            invoke = call(fn, [f"arg(resolve_ce_msg(json!({k})))" for k in variables])
            routes.append(f"AppMsg::{fn.name}{pattern} => {invoke},")
    lines.append("_ => unreachable!(),\n}\n}")
    support, begin, navigate, commit = route_code(p, call)
    lines.append(support)
    if getattr(p, "routes", []):
        routes.append("AppMsg::__Navigate(url) => { heap(|a| a.navigate = Some(url)); 0 },")
    if "tick" in p.initial:
        routes.append(f"AppMsg::__TickAll => {call(p.initial['tick'], [])},")
    routes.append("#[allow(unreachable_patterns)] _ => 0,")
    end = ""
    if any("ui.focus(" in "".join(t.text for t in f.tokens) for f in p.functions):
        begin += "\nlet mut next_focus = None;"
        end = "next_focus = heap(|a| a.focus.take());"
        commit += "\nif next_focus.is_some() { self.focus = next_focus; }"
    complete = "\n".join(_service(p, *s, call) for s in p.services.items())
    if getattr(p, "storage_bindings", None):
        restore_lines = []
        for sidx, (skey, sfld, smod, shandler) in enumerate(p.storage_bindings):
            sslot = p.fields[p.name(smod, sfld)][1]
            begin += f"\nlet _sprev_{sidx} = field({sslot});"
            restore_lines.append(
                f'let _sv_{sidx} = storage_get({quote(skey)}); '
                f'if !_sv_{sidx}.is_empty() {{ {call(p.names[smod, shandler], [f"arg(V::String(_sv_{sidx}))"])}; }}'
            )
            complete += (
                f'\nlet _snow_{sidx} = field({sslot}); '
                f'if !_initial && _snow_{sidx} != _sprev_{sidx} {{ '
                f'heap(|a| a.writes.push(({quote(skey)}.to_owned(), text(&_snow_{sidx})))); }}'
            )
        complete = f'if _initial {{ {" ".join(restore_lines)} }}\n' + complete
    if getattr(p, "file_bindings", None):
        fb = p.file_bindings
        drain = []
        if "file:mutate" in fb:
            fmod, fhandler = fb["file:mutate"]
            s_pend = p.fields[p.name(fmod, "file_mutation_pending")][1]
            s_op = p.fields[p.name(fmod, "file_mutation_operation")][1]
            s_path = p.fields[p.name(fmod, "file_mutation_path")][1]
            s_tgt = p.fields[p.name(fmod, "file_mutation_target")][1]
            drain.append(f'''
            if field({s_pend}) == true {{
                let _op = text(&field({s_op}));
                let _path = text(&field({s_path}));
                let _tgt = text(&field({s_tgt}));
                let _ok = auto_host_runtime::file_session::FileMutation::from_request(&_op, &_path, &_tgt)
                    .is_some_and(|m| file_session().mutate(m).is_ok());
                {call(p.names[fmod, fhandler], ["arg(V::Bool(_ok))"])};
                _progressed = true;
            }}''')
        if "file:list" in fb:
            fmod, fhandler = fb["file:list"]
            s_pend = p.fields[p.name(fmod, "file_request_pending")][1]
            s_path = p.fields[p.name(fmod, "file_request_path")][1]
            drain.append(f'''
            if field({s_pend}) == true {{
                let _path = text(&field({s_path}));
                let _res = if _path.is_empty() {{
                    file_session().list_root()
                }} else {{
                    file_session().list(std::path::Path::new(&_path))
                }};
                let _listing = match _res {{
                    Ok(l) => json!({{"ok": true, "path": l.path, "entries": l.entries}}),
                    Err(_) => json!({{"ok": false, "path": "", "entries": []}}),
                }};
                {call(p.names[fmod, fhandler], ["arg(_listing)"])};
                _progressed = true;
            }}''')
        if "file:open" in fb:
            fmod, fhandler = fb["file:open"]
            s_pend = p.fields[p.name(fmod, "file_open_pending")][1]
            drain.append(f'''
            if field({s_pend}) == true {{
                {call(p.names[fmod, fhandler], ["arg(V::from(0))"])};
                _progressed = true;
            }}''')
        if drain:
            complete += "\nfor _ in 0..4 { let mut _progressed = false;" + "\n".join(drain) + "\nif !_progressed { break; } }"
    if "inputs" in p.initial:
        # Capture prop and watched values at the start of dispatch so any change
        # during the handler, __tick_all, or __sync_props triggers Init / watch.
        init_mods = [m for m in p.props if (m, "Init") in p.names]
        watch_mods = [(m, idx, watched, fn)
                      for m, entries in getattr(p, "watches", {}).items()
                      for idx, (watched, fn) in enumerate(entries)]
        for idx, mod in enumerate(init_mods):
            mod_slots = [p.fields[p.name(mod, k)][1] for k in p.props[mod]]
            begin += f"\nlet _prev_{idx}: Vec<V> = vec![" + ", ".join(f"field({s})" for s in mod_slots) + "];"
        for widx, (mod, _, watched, _) in enumerate(watch_mods):
            w_slots = [p.fields[p.name(mod, k)][1] for k in watched]
            begin += f"\nlet _wprev_{widx}: Vec<V> = vec![" + ", ".join(f"field({s})" for s in w_slots) + "];"
        complete += "\n" + call(p.initial["inputs"], []) + ";"
        for idx, mod in enumerate(init_mods):
            mod_slots = [p.fields[p.name(mod, k)][1] for k in p.props[mod]]
            now = "vec![" + ", ".join(f"field({s})" for s in mod_slots) + "]"
            complete += f"\nif _initial || _prev_{idx} != {now} {{ " + call(p.names[mod, "Init"], []) + "; }"
        for widx, (mod, _, watched, fn) in enumerate(watch_mods):
            w_slots = [p.fields[p.name(mod, k)][1] for k in watched]
            now = "vec![" + ", ".join(f"field({s})" for s in w_slots) + "]"
            complete += f"\nif _initial || _wprev_{widx} != {now} {{ " + call(fn, []) + "; }"
        # A newly mounted controlled widget needs its first identity and
        # revision before it can accept input, even before the timer fires.
        for module in p.props:
            if (module, "Tick") in p.names:
                complete += "\nif _initial { " + call(p.names[module, "Tick"], []) + "; }"
    if getattr(p, "widget_context_bindings", None):
        ctx_calls = []
        for cidx, (cmod, chandler) in enumerate(p.widget_context_bindings):
            cfn = p.names[cmod, chandler]
            cargs = [f'arg(V::String(format!("ctx-{cmod}-{cidx}")))', 'arg(V::from(1200))'][:len(cfn.params)]
            ctx_calls.append(call(cfn, cargs) + ";")
        complete += "\nif _initial { " + " ".join(ctx_calls) + " }"
    lines.append('''fn resolve_ce_msg(v: V) -> V {
    if let V::String(ref s) = v {
        if let Some(key) = s.strip_prefix("__aace_ce_key__:") {
            return V::String(auto_ui_runtime::ui::code_editor::code_editor_text(key).unwrap_or_default());
        }
    }
    v
}
''')
    if async_reads:
        lines.append(_async_reads_code(p, async_reads, call))
    lines.append(f'''
const DATABASE_KEY: &str = concat!("aace.store.v1.", {quote(p.package["name"])});
impl App {{
    {query_methods(p, call)}
    fn initialize(&mut self) -> bool {{
        let saved = storage_get(DATABASE_KEY);
        heap(|a| a.load(&self.model, &self.db));
        let Some((model, mut db)) = enter(|| {{
            {call(p.initial["model"], [])};
            {call(p.initial["database"], [])};
        }}) else {{ return false; }};
        if !saved.is_empty() {{
            if let Some(previous) = serde_json::from_str::<V>(&saved).ok()
                .filter(|v| valid_fields(&model, v)) {{
                db = previous;
            }} else {{
                // Keep a corrupt or newer snapshot intact. The default data
                // remains usable for this session, without replacing the file.
                eprintln!("Store snapshot is invalid, using temporary data");
                self.temporary = true;
            }}
        }}
        self.model = model;
        self.db = db;
        self.query_cache.borrow_mut().clear();
        true
    }}

    fn handle(&mut self, msg: AppMsg) -> bool {{
        heap(|a| a.load(&self.model, &self.db));
        {begin}
        let _initial = {"matches!(msg, AppMsg::Init)" if "Init" in p.messages else "false"};
        let Some((model, db)) = enter(|| {{
            match msg {{
                {chr(10).join(routes)}
            }};
            {navigate}
            {complete}
            {end}
        }}) else {{ return false; }};
        {commit}
        if !self.temporary && self.db != db {{ storage_set(DATABASE_KEY, &db.to_string()); }}
        self.model = model;
        self.db = db;
        self.query_cache.borrow_mut().clear();
        true
    }}
}}''')
    return "\n".join(lines)
