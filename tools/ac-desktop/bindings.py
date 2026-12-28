"""Build-time adapter for a statically generated AutoUI widget tree + AC event module.

The Rust UI emitter supplies typed messages, controls, keyboard routes and themes.
Never link its event or math implementations. Computed getters use native guest
calls as well, including values needed only in conditional subtrees.
"""
from __future__ import annotations
import re
from dataclasses import dataclass

TYPES = {"i32": ("int","0","Int"), "String": ("str",'""',"Str"),
         "bool": ("bool","false","Bool")}
TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|(?<![\w.])\.(\w+)')

@dataclass(frozen=True)
class Getter:
    name: str
    ty: str
    expression: str

    @property
    def symbol(self):
        return "AcRead_" + self.name

    @property
    def slot(self):
        return "ac_result_" + TYPES[self.ty][0]

def projections(source: str, native: str) -> list[Getter]:
    """Resolve named computed dependencies into guest expressions in source order."""
    block = re.search(r'(?ms)^\s*computed\s*\{(.*?)^\s*\}',source)
    if not block:
        return []
    computed = dict(re.findall(r'(?m)^\s*(\w+)\s*=>\s*([^\n]+)',block[1]))
    methods = dict(re.findall(r'pub fn (\w+)\(&self\) -> (\w+) \{', native))
    if not computed or not computed.keys() <= methods.keys():
        raise ValueError("computed fields do not match native view methods")
    def expand(name, stack=()):
        if name in stack:
            raise ValueError("recursive computed binding "+name)
        def replace(m):
            dep=m[1]
            return '('+expand(dep, stack+(name,))+')' if dep in computed else m[0]
        return TOKEN.sub(replace,computed[name].strip())
    return [Getter(k,methods[k],expand(k)) for k in computed]

def overlay(items):
    types = {g.slot:TYPES[g.ty] for g in items}
    return dict(imports="",
                model="\n".join(f"var {k} {t} = {v}" for k,(t,v,_) in types.items()),
                msg="\n".join(g.symbol+"," for g in items),
                on="\n".join(f".{g.symbol} -> {{ .{g.slot} = {g.expression} }}" for g in items))

def storage_keys(src):
    # Persist the actual guest store. The input to this adapter must declare
    # its keys literally, so dynamic keys cannot silently lose their values.
    calls=re.findall(r'\bstorage\.(?:get|set)\s*\(\s*("[^"\n]*"|[^,\n)]+)',src)
    if not all(re.fullmatch(r'"[\w./:-]+"',k) for k in calls):
        raise ValueError("dynamic storage keys need a storage enumerator")
    return sorted(set(calls))


def adapt(native, items, src, receipt):
    """Keep only static UI bindings. Reject changes to this emitter's ABI."""
    def once(s, marker):
        if s.count(marker)!=1:
            raise ValueError(f"expected one generated {marker!r}")
        return s.split(marker)
    prefix, rest=once(native, '    fn on(&mut self, msg: Self::Msg) {')
    _, rest=once(rest, '    fn dispatch_named(')
    component, _=once(rest, '\nimpl App {')
    component='    fn dispatch_named('+component
    # All generated free functions following impl App are removed. A computed
    # property always crosses the guest boundary, never a Rust math helper.
    messages=once(prefix, 'pub enum AppMsg {')[1].split('}',1)[0]
    fields=once(prefix, 'pub struct App {')[1].split('}',1)[0]
    cells={f['name']:f['type'] for f in receipt['cells']}
    handlers={e['msg']:e['payload'] for e in receipt['entries'] if e['kind']=='handler'}
    # Iced emits a placeholder payload and keeps the actual value in its
    # input slot. Named dispatch also populates this slot before on().
    inputs = set(re.findall(r'\boninput:\s*\.(\w+)', src))
    arms=[]
    for line in messages.splitlines():
        if not line.strip():
            continue
        match=re.fullmatch(r'\s*(\w+)(?:\(([^)]+)\))?,\s*',line)
        if not match:
            raise ValueError('unrecognized message '+line)
        name,types=match.groups()
        args=[t.strip() for t in types.split(',')] if types else []
        if [TYPES[t][0] for t in args]!=handlers.get(name):
            raise ValueError('guest message mismatch '+name)
        names=[f'a{i}' for i in range(len(args))]
        pat='('+','.join(names)+')' if names else ''
        params=', '.join(f'Value::{TYPES[t][2]}({n})' for t,n in zip(args,names))
        if name in inputs:
            if args != ["String"] or f"AppMsg::{name}(" not in component:
                raise ValueError("unsupported text input "+name)
            params = "Value::Str(auto_ui_runtime::ui::iced::last_input_text())"
            inputs.remove(name)
        arms.append(f'AppMsg::{name}{pat} => guest.event("{name}", &[{params}]),')
    if inputs:
        raise ValueError(f"unbound input messages {inputs}")
    copy=[]
    for line in fields.splitlines():
        if not line.strip():continue
        m=re.fullmatch(r'\s*pub (\w+): (\w+),\s*',line)
        if not m: raise ValueError('unsupported state '+line)
        name,ty=m.groups()
        if cells.get(name,'').lower()!=TYPES[ty][0]:
            raise ValueError('guest state mismatch '+name)
        copy.append(f'self.{name}=match guest.module.read("{name}") {{ Ok(Value::{TYPES[ty][2]}(v)) => v, _=>panic!("invalid guest field {name}") }};')
    if len(copy)+len({g.slot for g in items})!=len(cells) or len(arms)+len(items)!=len(handlers):
        raise ValueError('state or message count changed')
    getters=[]
    for g in items:
        if handlers.get(g.symbol)!=[] or cells.get(g.slot,'').lower()!=TYPES[g.ty][0]:
            raise ValueError('guest computed binding mismatch '+g.name)
        getters.append(f'''pub fn {g.name}(&self) -> {g.ty} {{
            let mut host=self.ac.as_ref().expect("initialized App").lock().unwrap();
            match host.property("{g.symbol}", "{g.slot}") {{
                Value::{TYPES[g.ty][2]}(v) => v,
                _ => panic!("invalid computed value {g.name}"),
            }}
        }}''')
    prefix=prefix.replace('pub struct App {','pub struct App {\n    ac: Option<std::sync::Arc<std::sync::Mutex<AcHost>>>,')
    prefix=prefix.replace('pub fn __new_uninit() -> Self {\n        Self {',
                          'pub fn __new_uninit() -> Self {\n        Self {\n            ac: None,')
    # No inherited A2R validation code or Rust on() bodies.
    prefix=prefix.replace('// Auto-generated from Auto language by a2rust-ui','// Static AutoUI widget tree. Event and computed code lives in AC.')
    keys=', '.join(storage_keys(src))
    return prefix+'''
    fn on(&mut self, msg: Self::Msg) {
        let host=self.ac.get_or_insert_with(|| std::sync::Arc::new(
            std::sync::Mutex::new(AcHost::open().expect("AC module load")))).clone();
        let mut guest=host.lock().unwrap();
        match msg {
            '''+'\n'.join(arms)+'''
        }.unwrap_or_else(|e| panic!("AC event failed: {e}"));
        '''+'\n'.join(copy)+'''
        theme::set_dark_mode(self.dark_mode);
    }
'''+component+'\nimpl App {\n'+'\n'.join(getters)+'\n}\n'+f'const STORAGE_KEYS: &[&str]=&[{keys}];\n'
