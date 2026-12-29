"""Compile Calc's declarative widget subset straight to AutoUI View builders.

This module only handles declarations. Event bodies and computed expressions
are sent to the AC source front end. No Rust application emission is consumed.
"""
from __future__ import annotations

import hashlib
import json
import re
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from bindings import Getter, TOKEN

TYPES = {"int": "i32", "str": "String", "Str": "String", "bool": "bool"}
IDENT = r"[a-zA-Z_]\w*"
STRING = r'"(?:[^"\\]|\\.)*"'
LEX = re.compile(rf'\s+|//[^\n]*|f?{STRING}|grid-item|\b{IDENT}|\d+|->|=>|!=|==|>=|<=|&&|\|\||[=/:!.{{}}(),+<>-]')
ALLOWED = {
    'text': {'style'}, 'button': {'style', 'onclick'},
    'input': {'style', 'oninput', 'placeholder'}, 'row': {'style'}, 'col': {'style'},
    'grid': {'style', 'gap', 'cols'}, 'grid-item': set(),
}


def quote(value):
    return json.dumps(value, ensure_ascii=False)


def tokens(text):
    pos = 0
    while pos < len(text):
        hit = LEX.match(text, pos)
        if not hit:
            raise ValueError(f'unsupported view token at {text[pos:pos+48]!r}')
        if not hit[0].isspace() and not hit[0].startswith('//'):
            yield hit[0]
        pos = hit.end()


def section(src, name):
    block = re.search(r'(?ms)^    ' + name + r'\s*\{(.*?)^    \}', src)
    if not block:
        raise ValueError('missing widget section '+name)
    return block[1]


def insert(mapping, key, value):
    if key in mapping:
        raise ValueError("duplicate declaration "+key)
    mapping[key] = value


def projections(src, units):
    """Type a computed property from its Auto declarations, never a Rust method."""
    results = {}
    for unit in units:
        for name, ty in re.findall(r'(?m)^\s*(?:pub )?fn (\w+)\([^)\n]*\)\s+(\w+)\s*\{', unit):
            if ty in TYPES:
                results[name] = TYPES[ty]
    expressions = {}
    for line in section(src, 'computed').splitlines():
        if not line.strip() or line.lstrip().startswith('//'):
            continue
        match = re.fullmatch(r'\s*(\w+)\s*=>\s*(.+)', line)
        if not match:
            raise ValueError(f'unsupported computed property {line}')
        insert(expressions, match[1], match[2].strip())

    def expand(name, stack=()):
        if name in stack:
            raise ValueError("recursive computed binding "+name)
        def ref(m):
            return '(' + expand(m[1], stack+(name,)) + ')' if m[1] in expressions else m[0]
        return TOKEN.sub(ref, expressions[name])

    def result(expr):
        if expr.startswith('if '):
            # Leaf values suffice for supported nested conditionals.
            branches = re.findall(r'\{\s*([^{}]+?)\s*\}', expr)
            types = {result(value) for value in branches}
            if len(types) == 1:
                return types.pop()
        if expr.startswith('"') or '.to_string()' in expr:
            return 'String'
        if re.fullmatch(r'-?\d+', expr):
            return 'i32'
        if expr in ('true', 'false'):
            return 'bool'
        callee = re.match(r'(\w+)\(', expr)
        if callee and callee[1] in results:
            return results[callee[1]]
        raise ValueError('unsupported projection type '+expr)

    return [Getter(n, result(e), expand(n)) for n, e in expressions.items()]


def theme_package(folder, family):
    package = json.loads((folder/'theme-package.json').read_bytes())
    if package['schema'] != 1 or family not in [item['name'] for item in package['families']]:
        raise ValueError('unrecognized theme package or family')
    digest = hashlib.sha256()
    files = {}
    for item in sorted(package['files'], key=lambda f: f['path']):
        name = item['path']
        if not re.fullmatch(r'[\w.-]+', name):
            raise ValueError('unsupported theme file name')
        data = (folder/name).read_bytes()
        if hashlib.sha256(data).hexdigest() != item['sha256']:
            raise ValueError('theme hash mismatch '+name)
        insert(files, name, data)
        digest.update(name.encode() + b'\0' + data)
    source = files[package['module']+'.at'].decode('utf8')
    families = ', '.join(f'({quote(f["name"])}, &{quote(f["modes"])}, {quote(f["default"])})'
                         for f in package['families'])
    ty = 'auto_ui_runtime::ui::desktop_protocol::native_theme_carrier::EmbeddedThemePackage'
    return f'''static __EMBEDDED_THEME_PKG: {ty} = {ty} {{
        owner: {quote(package["owner"])}, package: {quote(package["package"])},
        version: {quote(package["version"])}, digest: "{digest.hexdigest()}",
        families: &[{families}], themes_source: {quote(source)},
    }};
'''


class Reader:
    def __init__(self, text):
        self.items = list(tokens(text))
        self.at = 0

    def peek(self):
        return self.items[self.at] if self.at < len(self.items) else ''

    def take(self, want=None):
        token = self.peek()
        if not token or (want is not None and token != want):
            raise ValueError(f'expected {want or "token"} near {self.items[self.at-3:self.at+6]}')
        self.at += 1
        return token

    def accept(self, token):
        if self.peek() == token:
            self.take()
            return True
        return False

    def name(self):
        token = self.take()
        if not re.fullmatch(IDENT, token):
            raise ValueError('expected identifier, got '+token)
        return token


def literal(value, ty):
    if ty == 'String' and re.fullmatch(STRING, value):
        return value+'.to_string()'
    if (ty == 'bool' and value in ('true', 'false')) or (ty == 'i32' and re.fullmatch('-?[0-9]+', value)):
        return value
    raise ValueError(f'invalid {ty} literal {value}')


@dataclass
class Schema:
    messages: dict
    fields: dict
    defaults: dict
    getters: list
    keys: dict
    styles: dict

    @classmethod
    def parse(cls, src, units):
        messages, fields, defaults, keys, styles = {}, {}, {}, {}, {}
        r = Reader(section(src, 'msg'))
        while r.peek():
            name = r.name()
            args = []
            if r.accept('('):
                args.append(TYPES[r.name()])
                r.take(')')
            insert(messages, name, args)
            if r.peek():
                r.take(',')
        r = Reader(section(src, 'model'))
        while r.peek():
            r.take('var')
            name, ty = r.name(), TYPES[r.name()]
            r.take('=')
            val = ('-' if r.accept('-') else '') + r.take()
            insert(fields, name, ty)
            defaults[name] = literal(val, ty)
        r = Reader(section(src, 'bind'))
        while r.peek():
            key = json.loads(r.take())
            r.take('->')
            r.take('.')
            msg = r.name()
            if messages.get(msg) != []:
                raise ValueError('invalid key route '+msg)
            insert(keys, key, msg)
        for name, value in re.findall(r'(?m)^style\s+(\w+)\s*=\s*('+STRING+')', src):
            insert(styles, name, value)
        return cls(messages, fields, defaults, projections(src, units), keys, styles)


class Layout(Reader):
    """Parse view syntax and emit only the typed builder calls of that tree."""
    def __init__(self, src, schema):
        super().__init__(section(src, 'view'))
        self.schema = schema
        self.computed = {g.name for g in schema.getters}
        self.counts = Counter()

    def ref(self, name):
        if name in self.schema.fields:
            return 'self.'+name
        if name in self.computed:
            return 'self.'+name+'()'
        raise ValueError('unknown field or computed property '+name)

    def label(self):
        if self.accept('.'):
            return 'format!("{}", '+self.ref(self.name())+')'
        text = self.take()
        if re.fullmatch(STRING, text):
            return text
        if not text.startswith('f"'):
            raise ValueError('unsupported label '+text)
        params = []

        def interpolation(match):
            value = self.ref(match[1])
            if match[2]:
                value += ' + '+match[2]
            params.append(value)
            return '{}'

        template = re.sub(r'\$\{\.(\w+)(?:\s*\+\s*(\d+))?\}', interpolation, text[1:])
        if '$' in template or not params:
            raise ValueError('unsupported label expression '+text)
        return 'format!('+template+', '+', '.join(params)+')'

    def condition(self):
        # Preserve authored grouping. This subset shares Rust operator precedence.
        parts = []
        while self.peek() != '{':
            if self.accept('.'):
                parts.append(self.ref(self.name()))
            else:
                op = self.take()
                if op not in ('(', ')', '!', '&&', '||', '==', '!=', '>=', '<=', '>', '<') \
                        and not re.fullmatch(STRING+r'|\d+', op):
                    raise ValueError('unsupported view condition '+op)
                parts.append(op)
        return ' '.join(parts)

    def style(self):
        if self.accept('if'):
            cond = self.condition()
            self.take('{')
            yes = self.style()
            self.take('}')
            self.take('else')
            self.take('{')
            no = self.style()
            self.take('}')
            return f'if {cond} {{ {yes} }} else {{ {no} }}'
        name = self.take()
        return name if re.fullmatch(STRING, name) else self.schema.styles[name]

    def action(self, change):
        self.take('.')
        name = self.name()
        args = self.schema.messages[name]
        action = 'AppMsg::'+name
        if change:
            if args != ['String']:
                raise ValueError('text input requires a string message')
            return action+'(String::new())'
        if args:
            self.take('(')
            action += '('+literal(self.take(), args[0])+')'
            self.take(')')
        return action

    def branch(self, parent):
        self.take('{')
        nodes = []
        while not self.accept('}'):
            nodes.append(self.node(parent))
        if len(nodes) == 1:
            return nodes[0]
        if not nodes:
            return 'View::Empty'
        ctor = 'row().style("gap-1")' if parent == 'row' else 'col()'
        return 'View::'+ctor+''.join('.child('+n+')' for n in nodes)+'.build()'

    def node(self, parent):
        kind = self.take()
        self.counts[kind] += 1
        if kind == 'if':
            cond = self.condition()
            yes = self.branch(parent)
            no = self.branch(parent) if self.accept('else') else 'View::Empty'
            return f'if {cond} {{ {yes} }} else {{ {no} }}'
        if kind not in ALLOWED:
            raise ValueError('unsupported widget '+kind)
        label = self.label() if kind in ('text', 'button', 'input') else None
        self.take('{')
        children, props = [], {}
        while not self.accept('}'):
            if self.peek() in ALLOWED[kind]:
                name = self.take()
                self.take(':')
                if name == 'style':
                    value = self.style()
                elif name in ('onclick', 'oninput'):
                    value = self.action(name == 'oninput')
                elif name in ('cols', 'gap'):
                    value = str(int(self.take()))
                else:
                    value = quote(json.loads(self.take()))
                insert(props, name, value)
                self.accept(',')
            elif label is None:
                children.append(self.node(kind))
            else:
                raise ValueError('unknown '+kind+' property '+self.peek())
        if kind == 'grid-item':
            if parent != 'grid' or len(children) != 1:
                raise ValueError('grid-item requires exactly one child')
            return children[0]
        if parent is None:
            # A standalone Windows window scrolls instead of clipping tall panels.
            props['style'] = '"w-full h-full overflow-y-auto bg-card"'
        style = f'.style({props["style"]})' if 'style' in props else ''
        if kind == 'text':
            return f'View::text_styled({label}, {props["style"]})'
        if kind == 'button':
            return f'View::button({label}){style}.on_click(|_| {props["onclick"]}).build()'
        if kind == 'input':
            return f'View::input({props["placeholder"]}).value({label}){style}.on_change({props["oninput"]}).build()'
        content = ''.join('.child('+n+')' for n in children)
        if kind == 'grid':
            return f'View::grid().cols({props["cols"]}).spacing({props["gap"]}){content}{style}.build()'
        return f'View::{kind}(){style}{content}.build().with_overflow_scroll()'

    def emit(self):
        widget = self.node(None)
        if self.peek():
            raise ValueError('multiple roots are unsupported')
        return widget


def component(schema, view, bindings):
    """Public AutoUI component surface, linked through checked AC bindings."""
    variants, routes, snap = [], [], []
    for name, args in schema.messages.items():
        enum = 'AppMsg::'+name
        variants.append(name+('('+', '.join(args)+')' if args else '')+',')
        if len(args) > 1:
            # dispatch_named is a single-string compatibility API. Typed
            # multi-argument messages still travel through Component::on.
            continue
        if args == ['String']:
            step = f'''let Some(value) = arg else {{return false}};
                auto_ui_runtime::ui::iced::store_input_text(value);
                self.on({enum}(value.to_string()));'''
        elif args:
            step = f'''let Some(value) = arg.and_then(|v| v.parse().ok()) else {{return false}};
                self.on({enum}(value));'''
        else:
            step = f'self.on({enum});'
        routes.append(f'"{name}" => {{ {step} true }},')
    for field, ty in schema.fields.items():
        case = {'String': 'str(&', 'i32': 'Int(', 'bool': 'Bool('}[ty]
        snap.append(f'm.insert("{field}".to_string(), Value::{case}self.{field}));')
    fields = '\n'.join(f'pub {k}: {ty},' for k, ty in schema.fields.items())
    defaults = '\n'.join(f'{k}: {v},' for k, v in schema.defaults.items())
    key_map = '\n'.join(f'({quote(k)}.to_owned(), ".{msg}".to_owned()),' for k, msg in schema.keys.items())
    keys = '\n'.join(f'{quote(k)} => Some(AppMsg::{msg}),' for k, msg in schema.keys.items())
    return f'''
use auto_ui_runtime::ui::{{Component, View}};
#[derive(Clone, Debug, PartialEq)]
pub enum AppMsg {{
    {chr(10).join(variants)}
}}
#[derive(Clone, Debug)]
pub struct App {{
    {bindings["field"]}
    {fields}
}}
impl App {{
    pub fn __new_uninit() -> Self {{
        Self {{
            {bindings["init"]}
            {defaults}
        }}
    }}
    pub fn new() -> Self {{
        let mut app = Self::__new_uninit();
        app.on(AppMsg::Init);
        app
    }}
    {bindings["getters"]}
}}
impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}
impl Component for App {{
    type Msg = AppMsg;
    {bindings["on"]}
    fn dispatch_named(&mut self, name: &str, arg: Option<&str>) -> bool {{
        match name {{
            {chr(10).join(routes)}
            _ => false,
        }}
    }}
    fn key_bindings(&self) -> std::collections::HashMap<String, String> {{
        std::collections::HashMap::from([{key_map}])
    }}
    fn key_message(&self, key: &str) -> Option<Self::Msg> {{
        match key {{
            {keys}
            _ => None,
        }}
    }}
    fn state_snapshot(&self) -> std::collections::HashMap<String, auto_ui_runtime::ui::auto_val::Value> {{
        use auto_ui_runtime::ui::auto_val::Value;
        let mut m = std::collections::HashMap::new();
        {chr(10).join(snap)}
        m
    }}
    fn view(&self) -> View<Self::Msg> {{
        {view}
    }}
}}
'''


class NativeWindow:
    def __init__(self, project: Path, surface=None):
        front = project/'src/front'
        self.source = (front/'app.at').read_text('utf8')
        units = [p.read_text('utf8') for p in sorted(front.glob('*.at'))]
        self.schema = Schema.parse(self.source, units)
        design = section(self.source, 'design')
        if not re.fullmatch(r'\s*theme:\s*"Auto"\s+mode:\s*if\s+\.dark_mode\s*'
                            r'\{\s*"dark"\s*\}\s*else\s*\{\s*"light"\s*\}\s*', design):
            raise ValueError('unsupported design for Calc desktop')
        self.theme = theme_package(project/'vendor/themes', 'Auto')
        if surface is not None:
            app = surface["widgets"]["App"]
            if (surface["stores"] or len(surface["widgets"]) != 1 or app["props"]
                    or app["named_views"] or app["router"] or app["watch"] or app["actions"]
                    or app["timers"] or app["tick_ms"] or app["components"]):
                raise ValueError("scalar binding cannot own this surface")
            if (app["messages"] != self.schema.messages or app["fields"] != self.schema.fields
                    or app["keys"] != {k: "."+v for k, v in self.schema.keys.items()}
                    or app["computed"] != [g.name for g in self.schema.getters]):
                raise ValueError("AURA and AC scalar signatures differ")
            self.inventory = dict(app["controls"], keys=len(app["keys"]),
                                  fields=len(app["fields"]), messages=len(app["messages"]),
                                  getters=len(app["computed"]), frontend=surface["abi"])
            self.view = app["view"]
            return
        tree = Layout(self.source, self.schema)
        self.view = tree.emit()
        self.inventory = dict(tree.counts, keys=len(self.schema.keys),
                              fields=len(self.schema.fields), messages=len(self.schema.messages),
                              getters=len(self.schema.getters))

    def assemble(self, receipt):
        import static_bindings
        schema = self.schema
        parts = static_bindings.generate(receipt, self.source, schema.fields,
                                         schema.messages, schema.getters)
        return ('#![cfg_attr(windows, windows_subsystem = "windows")]\n' +
                self.theme + component(schema, self.view, parts) + '\n' + parts["host"] + '\n')
