"""Link AC service COFF entries and in-process routes to the desktop host."""
from hashlib import sha256
import json
from pathlib import Path
import re
import desktop_api
import rust_sidecar

HERE = Path(__file__).resolve().parent
BUILTINS = "enter leave abort lit copy push pull take_error truth".split()


def digest(p):
    return sha256(p.read_bytes()).hexdigest()


def verify(obj: Path, back: Path, receipt=None):
    return _verified(obj, back, receipt)[0]


def _verified(obj, back, receipt):
    meta = json.loads(obj.with_suffix('.services.json').read_bytes())
    if (meta['abi'], meta['target'], meta['object_sha256']) != (
            'ac.services/2', 'x86_64-pc-windows-msvc', digest(obj)):
        raise ValueError('native service object mismatch')
    actual = {'back::' + p.stem: digest(p) for p in back.glob('*.at')}
    if not actual or actual != meta['modules']:
        raise ValueError('native service sources changed')
    if receipt:
        for row in receipt['modules']:
            if row['key'].startswith('back::') and actual.get(row['key']) != row['source_sha256']:
                raise ValueError(f"stale frontend import {row['key']}")
    allowed = json.loads((HERE / 'service_imports.json').read_bytes())
    modules = {}
    reserved = {key.partition('.')[0] for key in allowed}
    for name, (source, abi) in rust_sidecar.service_modules(back).items():
        if name in reserved:
            raise ValueError(f'sidecar shadows service namespace {name}')
        imports = rust_sidecar.text_imports(name, abi)
        used = imports.keys() & meta['imports'].keys()
        if used:
            modules[name] = (source, {key: imports[key][0] for key in sorted(used)})
            allowed.update(imports)
    symbols = set(BUILTINS)
    for key, arities in meta['imports'].items():
        symbol = key.replace('.', '_')
        if symbol in symbols:
            raise ValueError(f'ambiguous service binding {key}')
        symbols.add(symbol)
        if (key not in allowed or not arities or any(type(n) is not int for n in arities)
                or set(arities) - set(allowed[key])):
            raise ValueError(f'unsupported service intrinsic {key} {arities}')
    return meta, modules


def stage_sidecars(modules, out):
    if not modules:
        return '', ''
    dest = out / 'ac_sidecars'
    dest.mkdir(exist_ok=True)
    declarations = ['mod ac_sidecars {']
    arms = []
    for name, (source, imports) in modules.items():
        (dest / f'{name}.rs').write_bytes(source.read_bytes())
        declarations.append(f'    pub(crate) mod {name};')
        for key, arity in imports.items():
            fields = 'abcde'[:arity]
            params = ', '.join(f'text({arg})?' for arg in fields)
            call = 'crate::ac_sidecars::' + key.replace('.', '::')
            arms.append(f'        ("{key}", [{", ".join(fields)}]) => Value::String({call}({params})),')
    return '\n'.join(declarations) + '\n}\n', '\n'.join(arms)


def symbols(meta):
    result = []
    for k in [*BUILTINS, *meta['imports']]:
        arity = 1 if k in ('enter', 'lit', 'copy') else max(meta['imports'].get(k, [0]))
        fields = ''.join(', ' + n for n in "abcde"[:arity])
        result.append(f'binding!(ac_service_{k.replace(".", "_")}_v2, "{k}"{fields});')
    result.append('unsafe fn entry(id:usize, ptr:*mut std::ffi::c_void)->Fallible<i32>{')
    result.append('unsafe extern "C" {')
    ids = [i for name, (i, _) in meta['functions'].items() if name.startswith('api.')]
    if not ids or any(type(i) is not int or i < 0 for i in ids) or len(set(ids)) != len(ids):
        raise ValueError('invalid native API entry points')
    result += [f'fn ac_service_entry_{i}_v1(cx:*mut std::ffi::c_void)->i32;' for i in ids]
    result += ['}', 'match id {']
    result += [f'{i}=>Ok(unsafe{{ac_service_entry_{i}_v1(ptr)}}),' for i in ids]
    result += ['_=>Err("unknown AC service entry".into()),', '}', '}']
    return '\n'.join(result)

def declared_routes(source, calendar=False):
    seen = set()
    for start in re.finditer(r'^[ \t]*(#\s*\[\s*api\b)', source, re.M):
        route = desktop_api.ROUTE.match(source, start.start(1))
        if not route:
            raise ValueError(f'unsupported route at {start.start()}')
        method, path, name, params, _ = route.groups()
        if calendar and (not path.startswith('/api/v1/') or name == 'test_setup'):
            continue
        if (method, path) in seen:
            raise ValueError(f'duplicate service route {method} {path}')
        seen.add((method, path))
        yield method, path, name, params
    if not seen:
        raise ValueError('missing service routes')


def routes(meta, source, calendar=False, *, async_services=False, async_ui=False):
    arms = []
    helper = """
#[inline(never)]
fn call_route(id: usize, args: Vec<serde_json::Value>) -> Result<Vec<u8>, i32> {
    let result = crate::service_runtime::invoke(id, args).map_err(|_| FAILURE)?;
    serde_json::to_vec(&result).map_err(|_| FAILURE)
}
"""
    if async_services:
        # Keep the worker next to the existing checked dispatcher. Neither
        # host has to expose its raw FFI callbacks or duplicate route parsing.
        helper += 'pub mod async_service { include!("async_service.rs"); }\n'
    uses_post = False
    for method, path, name, params in declared_routes(source, calendar):
        index, names = meta['functions']['api.' + name]
        fields = [s.split() for s in params.split(',') if s.strip()]
        if names != [k for k, t in fields] or len(set(names)) != len(names):
            raise ValueError(f'invalid API signature or duplicate route {name}')
        service = 1 if method == 'GET' else 3
        if calendar:
            keys = ','.join(map(json.dumps, names))
            lines = [f'let args = Args::parse(service, query, payload, &[{keys}])?;']
            args = [f'args.{t}("{k}")?' for k, t in fields]
        elif method == "POST":
            uses_post = True
            if any(ty not in desktop_api.RUST for _, ty in fields):
                raise ValueError(f'unsupported POST field for {name}')
            schema = ', '.join(f'({json.dumps(k)}, Param::{ty.title()})' for k, ty in fields)
            arms.append(f'({service}, "{path}") => call_route({index}, '
                        f'post_args(query, payload, &[{schema}])?),\n')
            continue
        else:
            lines, call = desktop_api.arguments(method, fields)
            args = [arg.removeprefix('&') for arg in call.split(', ')] if call else []
        values = ', '.join(f'serde_json::Value::from({arg})' for arg in args)
        lines.append(f'call_route({index}, vec![{values}])')
        arms.append(f'({service}, "{path}") => {{\n' + '\n'.join(lines) + '\n},\n')
    if calendar:
        host = (HERE / 'calendar_host.rs').read_text('utf8')
        if async_ui:
            from async_ui import once
            if not async_services:
                raise ValueError("async UI requires a service queue")
            host = once(host, "let bytes = dispatch(service, uri, payload)?;", """
            let bytes = match crate::async_events::intercept(service, _seq, uri) {
                Some(reply) => reply?,
                None => dispatch(service, uri, payload)?,
            };""")
        return host.replace('// GENERATED ROUTES', ''.join(arms)).replace('// GENERATED MODULES', helper)
    if uses_post:
        helper += (HERE / 'service_body.rs').read_text('utf8')
    return 'mod desktop_api {\n' + desktop_api.dispatcher(arms) + helper + '\n}\n'


# Only exact literal dispatch keys are eligible. Keep guards, all overloads,
# alternate spellings and the unknown-call fallback. Unrecognised syntax
# stays compiled. Tests can still exercise the complete intrinsic library.
_ARM = re.compile(r'^        \(("[\w.]+"(?: \| "[\w.]+")*), [^\n]+?\)(?: if [^\n]+)? =>', re.M)


def closed_intrinsics(source, imports):
    head, sep, tail = source.partition("    Ok(match (")
    if not sep or tail.splitlines()[0] not in ("key, ids.len()) {", "name, args) {"):
        return source
    body, fallback, rest = tail.partition("\n        _ =>")
    if not fallback:
        return source

    def select(match):
        arm = match.group()
        names = re.findall(r'"([\w.]+)"', match[1])
        return arm if any(key in imports for key in names) else "        #[cfg(test)]\n" + arm

    return head + sep + _ARM.sub(select, body) + fallback + rest


def stage(obj: Path, back: Path, out: Path, receipt=None, calendar=False, *, async_services=False, async_ui=False):
    meta, sidecars = _verified(obj, back, receipt)
    out.mkdir(parents=True, exist_ok=True)
    declarations, arms = stage_sidecars(sidecars, out)
    for item in ('service_runtime.rs', 'service_values.rs', 'service_io.rs'):
        source = (HERE / item).read_text('utf8')
        if item != 'service_runtime.rs':
            source = closed_intrinsics(source, meta['imports'])
        if item == 'service_io.rs' and arms:
            marker = '        // GENERATED SIDECAR IMPORTS'
            if source.count(marker) != 1:
                raise ValueError('missing sidecar dispatch marker')
            source = source.replace(marker, arms)
        (out / item).write_text(source, 'utf8')
    (out / 'constants.json').write_text(json.dumps(meta['constants']), 'utf8')
    (out / 'service_symbols.rs').write_text(symbols(meta), 'utf8')
    source = (back / 'api.at').read_text('utf8')
    generated = routes(meta, source, calendar, async_services=async_services, async_ui=async_ui)
    (out / 'service_routes.rs').write_text(generated, 'utf8')
    modules = declarations + 'mod service_values;\nmod service_runtime;\nmod service_io;\ninclude!("service_routes.rs");\n'
    if async_services:
        (out / 'async_service.rs').write_bytes((HERE / 'async_service.rs').read_bytes())
        owner = 'calendar_host' if calendar else 'desktop_api'
        modules += f'pub use {owner}::async_service;\n'
    return modules
