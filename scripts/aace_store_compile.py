"""Compile Store widget packages and link their local service implementation."""
from concurrent.futures import ThreadPoolExecutor
import json
import re
from pathlib import Path

from aace_store_ir import Program
from aace_store_package import check


def compile_store(package, frontend, out, backend, sdk, vm_src, jobs):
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
    return compile_app(Program(package), backend, sdk, out / "code", vm_src, jobs)


def emit_store(source, package):
    from aace_store_view import Layout
    check(source.replace("\r\n", "\n") == Path(package['entry']).read_text(encoding="utf8"),
          "source is not the package entry")
    return Layout(Program(package)).emit()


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


def bindings(p, groups, backend):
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
                    int=f'integer({var}).is_some()', i64=f'({var}).as_i64().is_some()',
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

    lines.append('''fn host(op:i32,x:i32,y:i32,z:i32) -> i32 {
        if op < 100 { return heap(|a| a.checked(op, x,y,z)); }
        let more = heap(|a| a.more);
        match op - 100 {''')
    routes = []
    for i, fn in enumerate(p.functions):
        n = len(fn.params)
        args = ["x", "y", "z"] + [f"more[{j}]" for j in range(32)]
        check(n <= len(args), f"too many parameters {fn.name}")
        if fn.symbol in getattr(p, "extern_fns", {}):
            sidecar, local_name, fparams, _fres = p.extern_fns[fn.symbol]
            conv = []
            for j, (_pname, pty) in enumerate(fparams):
                av = args[j]
                if pty in ("str", "Str"):
                    conv.append(f"let _a{j} = heap(|a| text(a.get({av}).unwrap_or(&V::Null)));")
                elif pty in ("int", "i64", "u64"):
                    conv.append(f"let _a{j} = heap(|a| integer(a.get({av}).unwrap_or(&V::Null)).unwrap_or(0));")
                elif pty == "bool":
                    conv.append(f"let _a{j} = heap(|a| truthy(a.get({av}).unwrap_or(&V::Null)));")
                else:
                    conv.append(f"let _a{j} = heap(|a| a.get({av}).cloned().unwrap_or(V::Null));")
            call_args = ", ".join(f"_a{j}" for j in range(len(fparams)))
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
        let _initial = matches!(msg, AppMsg::Init);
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
