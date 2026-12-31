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
    lines.append("const LITERALS: &[&str] = &" + quote(p.constants) + ";")
    lines.append('const TRACK: &str = ' + quote("vm" if backend == "aav" else "desktop") + ";")
    media_root = p.package.get("media_root")
    lines.append("const MEDIA_ROOT: Option<&str> = "
                 + (f"Some({quote(media_root)})" if media_root else "None") + ";")
    fields, validators = [], []

    def valid(ty, var, mod):
        if ty.startswith("?"):
            return f'(({var}).is_null() || ({valid(ty[1:], var, mod)}))'
        if ty == "Val":
            return "true"
        if ty == "Object":
            return f'({var}).is_object()'
        if ty == "List":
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
        args = ["x", "y", "z"] + [f"more[{j}]" for j in range(8)]
        check(n <= len(args), f"too many parameters {fn.name}")
        lines.append(f"{i} => {call(fn, args[:n])},")
        if fn.name in p.messages:
            variables = [f"x{j}" for j in range(n)]
            pattern = "(" + ",".join(variables) + ")" if variables else ""
            invoke = call(fn, [f"arg(json!({k}))" for k in variables])
            routes.append(f"AppMsg::{fn.name}{pattern} => {invoke},")
    lines.append("_ => unreachable!(),\n}\n}")
    support, begin, navigate, commit = route_code(p, call)
    lines.append(support)
    if getattr(p, "routes", []):
        routes.append("AppMsg::__Navigate(url) => { heap(|a| a.navigate = Some(url)); 0 },")
    routes.append("#[allow(unreachable_patterns)] _ => 0,")
    end = ""
    if any("ui.focus(" in "".join(t.text for t in f.tokens) for f in p.functions):
        begin += "\nlet mut next_focus = None;"
        end = "next_focus = heap(|a| a.focus.take());"
        commit += "\nif next_focus.is_some() { self.focus = next_focus; }"
    complete = "\n".join(_service(p, *s, call) for s in p.services.items())
    if "inputs" in p.initial:
        # Capture prop values for dependency widgets with Init or watch so ADR-19
        # prop changes re-run their Init / watch handlers automatically.
        init_mods = [m for m in p.props if (m, "Init") in p.names]
        watch_mods = [(m, idx, watched, fn)
                      for m, entries in getattr(p, "watches", {}).items()
                      for idx, (watched, fn) in enumerate(entries)]
        for idx, mod in enumerate(init_mods):
            mod_slots = [p.fields[p.name(mod, k)][1] for k in p.props[mod]]
            complete += f"\nlet _prev_{idx}: Vec<V> = vec![" + ", ".join(f"field({s})" for s in mod_slots) + "];"
        for widx, (mod, _, watched, _) in enumerate(watch_mods):
            w_slots = [p.fields[p.name(mod, k)][1] for k in watched]
            complete += f"\nlet _wprev_{widx}: Vec<V> = vec![" + ", ".join(f"field({s})" for s in w_slots) + "];"
        complete += "\n" + call(p.initial["inputs"], []) + ";"
        for idx, mod in enumerate(init_mods):
            mod_slots = [p.fields[p.name(mod, k)][1] for k in p.props[mod]]
            now = "vec![" + ", ".join(f"field({s})" for s in mod_slots) + "]"
            complete += f"\nif _initial || _prev_{idx} != {now} {{ " + call(p.names[mod, "Init"], []) + "; }"
        for widx, (mod, _, watched, fn) in enumerate(watch_mods):
            w_slots = [p.fields[p.name(mod, k)][1] for k in watched]
            now = "vec![" + ", ".join(f"field({s})" for s in w_slots) + "]"
            complete += f"\nif !_initial && _wprev_{widx} != {now} {{ " + call(fn, []) + "; }"
        # A newly mounted controlled widget needs its first identity and
        # revision before it can accept input, even before the timer fires.
        for module in p.props:
            if (module, "Tick") in p.names:
                complete += "\nif _initial { " + call(p.names[module, "Tick"], []) + "; }"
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
        true
    }}
}}''')
    return "\n".join(lines)
