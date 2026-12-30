"""Generate a typed AutoUI component from checked scalar widget declarations.

The control reader derives from the AutoUI standalone desktop pilot. It does
not import its package compiler, generated artifacts or runtime bindings.
The application supplies the event methods and the exported functions used
by computed properties.
"""

from __future__ import annotations

import json
import re
from collections import Counter
from dataclasses import dataclass

TYPES = {"int": "i32", "str": "String", "Str": "String", "bool": "bool", "float": "f64"}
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


class Reader:
    def __init__(self, text):
        self.items = list(tokens(text))
        self.at = 0

    def peek(self):
        return self.items[self.at] if self.at < len(self.items) else ''

    def take(self, want=None):
        token = self.peek()
        if not token or (want is not None and token != want):
            raise ValueError(f'expected {want or "token"} near {self.items[max(0, self.at-3):self.at+6]}')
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


class Computed(Reader):
    """Type the expression from model fields and verified function signatures."""
    levels = {"||": 1, "&&": 2, "==": 3, "!=": 3, "+": 4}

    def __init__(self, text, fields, getters, functions):
        super().__init__(text)
        self.fields = fields
        self.getters = getters
        self.functions = functions

    def value(self):
        if self.accept("if"):
            cond, ty = self.expr()
            if ty != "bool":
                raise ValueError("expected boolean computed condition")
            self.take("{")
            yes, result = self.expr()
            self.take("}")
            self.take("else")
            self.take("{")
            no, other = self.expr()
            self.take("}")
            if result != other:
                raise ValueError("different result types in computed branches")
            return f"if {cond} {{ {yes} }} else {{ {no} }}", result
        if self.accept("."):
            key = self.name()
            if key in self.fields:
                ty = self.fields[key]
                return f"self.{key}" + (".clone()" if ty == "String" else ""), ty
            if key in self.getters:
                return f"self.{key}()", self.getters[key][1]
            raise ValueError(f"unknown or forward reference .{key}")
        if self.peek().startswith('"'):
            return literal(self.take(), "String"), "String"
        if self.peek().isdigit():
            return self.take(), "i32"
        if self.peek() in ("true", "false"):
            return self.take(), "bool"
        name = self.name()
        if name not in self.functions:
            raise ValueError(f"unknown computed function {name}")
        params, result = self.functions[name]
        args = []
        self.take("(")
        for i, expected in enumerate(params):
            if i:
                self.take(",")
            arg, actual = self.expr()
            if actual != expected:
                raise ValueError(f"{name} argument {i+1} expected {expected}, got {actual}")
            args.append(arg)
        self.take(")")
        return f"{name}({', '.join(args)})", result

    def expr(self, prec=0):
        code, ty = self.value()
        if self.accept("."):
            self.take("to_string")
            self.take("(")
            self.take(")")
            code, ty = f"({code}).to_string()", "String"
        while self.levels.get(self.peek(), 0) > prec:
            op = self.take()
            right, other = self.expr(self.levels[op])
            if ty != other or (op in ("&&", "||") and ty != "bool"):
                raise ValueError(f"invalid computed operation {ty} {op} {other}")
            if op == "+" and ty == "String":
                code = f'format!("{{}}{{}}", {code}, {right})'
            else:
                code = f"({code} {op} {right})"
                if op != "+":
                    ty = "bool"
        return code, ty


def computed(src, fields, functions):
    getters = {}
    for line in section(src, "computed").splitlines():
        r = Computed(line, fields, getters, functions)
        if not r.peek():
            continue
        key = r.name()
        r.take("=>")
        insert(getters, key, r.expr())
        if key in fields or r.peek():
            raise ValueError(f"invalid computed declaration {line!r}")
    return getters


@dataclass
class Schema:
    messages: dict
    fields: dict
    defaults: dict
    getters: dict
    keys: dict
    styles: dict

    @classmethod
    def parse(cls, src, functions):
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
        if messages.get('Init') != []:
            raise ValueError('a desktop widget needs an Init event')
        return cls(messages, fields, defaults, computed(src, fields, functions), keys, styles)


class Layout(Reader):
    """Parse view syntax and emit only the typed builder calls of that tree."""
    def __init__(self, src, schema):
        super().__init__(section(src, 'view'))
        self.schema = schema
        self.counts = Counter()
        self.inputs = set()

    def ref(self, name):
        if name in self.schema.fields:
            return 'self.'+name
        if name in self.schema.getters:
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
        if re.fullmatch(STRING, name):
            return name
        if name not in self.schema.styles:
            raise ValueError('unknown style '+name)
        return self.schema.styles[name]

    def action(self, change):
        self.take('.')
        name = self.name()
        if name not in self.schema.messages:
            raise ValueError('unknown message '+name)
        args = self.schema.messages[name]
        action = 'AppMsg::'+name
        if change:
            if args != ['String']:
                raise ValueError('text input requires a string message')
            self.inputs.add(name)
            return action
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
        if kind == 'text' and self.peek() != '{':
            return f'View::text({label})'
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
        required = {'button': {'onclick'}, 'grid': {'cols'}, 'input': {'oninput'}}
        missing = required.get(kind, set()) - props.keys()
        if missing:
            raise ValueError(f'missing {kind} properties {sorted(missing)}')
        if kind == 'grid-item':
            if parent != 'grid' or len(children) != 1:
                raise ValueError('grid-item requires exactly one child')
            return children[0]
        style = f'.style({props["style"]})' if 'style' in props else ''
        if kind == 'text':
            if 'style' not in props:
                return f'View::text({label})'
            return f'crate::display_text({label}, {props["style"]})'
        if kind == 'button':
            return f'View::button({label}){style}.on_click(|_| {props["onclick"]}).build()'
        if kind == 'input':
            placeholder = props.get("placeholder", '""')
            return f'View::input({placeholder}).value({label}){style}.on_text({props["oninput"]}).build()'
        content = ''.join('.child('+n+')' for n in children)
        if kind == 'grid':
            return f'View::grid().cols({props["cols"]}).spacing({props.get("gap", 0)}){content}{style}.build()'
        return f'View::{kind}(){style}{content}.build().with_overflow_scroll()'

    def emit(self):
        widget = self.node(None)
        if self.peek():
            raise ValueError('multiple roots are unsupported')
        # Keep the authored root width and conditional style intact even when
        # a panel needs more vertical space than the native window can give.
        return (f'View::center(View::scrollable({widget}).build())'
                '.style("w-full h-full bg-muted").build()')


def component(schema, view, family, dark):
    """Bind typed input, key and click events to the supplied application."""
    variants, routes, snap = [], [], []
    for name, args in schema.messages.items():
        enum = 'AppMsg::'+name
        variants.append(name+('('+', '.join(args)+')' if args else '')+',')
        if args == ['String']:
            step = f'''let Some(value) = arg else {{return false}};
                self.on({enum}(value.to_string()));'''
        elif args:
            step = f'''let Some(value) = arg.and_then(|v| v.parse().ok()) else {{return false}};
                self.on({enum}(value));'''
        else:
            step = f'self.on({enum});'
        routes.append(f'"{name}" => {{ {step} true }},')
    for field, ty in schema.fields.items():
        case = {'String': 'str', 'i32': 'Int', 'bool': 'Bool', 'f64': 'Float'}[ty]
        value = f'self.{field}' + ('.as_str()' if ty == 'String' else '')
        snap.append(f'm.insert("{field}".to_string(), Value::{case}({value}));')
    fields = '\n'.join(f'pub {k}: {ty},' for k, ty in schema.fields.items())
    defaults = '\n'.join(f'{k}: {v},' for k, v in schema.defaults.items())
    key_map = '\n'.join(f'({quote(k)}.to_owned(), ".{msg}".to_owned()),' for k, msg in schema.keys.items())
    keys = '\n'.join(f'{quote(k)} => Some(AppMsg::{msg}),' for k, msg in schema.keys.items())
    # A single bit-grid view can refer to the same projection dozens of times.
    # Compute it on demand at most once between changes to the model.
    cache = '\n'.join(f'{name}: std::cell::OnceCell<{ty}>,'
                      for name, (_, ty) in schema.getters.items())
    getters = '\n'.join(
        f'pub fn {name}(&self) -> {ty} {{ self.projections.{name}.get_or_init(|| {code}).clone() }}'
        for name, (code, ty) in schema.getters.items())
    return f'''
use auto_ui_runtime::ui::{{Component, View}};
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub enum AppMsg {{
    {chr(10).join(variants)}
}}
#[derive(Clone, Debug, Default)]
struct ComputedValues {{
    {cache}
}}
#[derive(Clone, Debug, serde::Serialize)]
pub struct App {{
    #[serde(skip)]
    projections: ComputedValues,
    {fields}
}}
impl App {{
    pub const THEME: &'static str = {quote(family)};
    pub fn __new_uninit() -> Self {{
        Self {{
            projections: ComputedValues::default(),
            {defaults}
        }}
    }}
    pub fn new() -> Self {{
        let mut app = Self::__new_uninit();
        app.on(AppMsg::Init);
        app
    }}
    {getters}
}}
impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}
impl Component for App {{
    type Msg = AppMsg;
    fn on(&mut self, msg: Self::Msg) {{
        let event = crate::tracing().then(|| msg.clone());
        if !self.handle(msg) {{
            crate::calculation_limit(self);
        }}
        self.projections = ComputedValues::default();
        auto_ui_runtime::ui::style::theme::set_dark_mode(self.{dark});
        if let Some(event) = event {{
            crate::record_event(&event, self);
        }}
    }}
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
        auto_ui_runtime::ui::iced::renderer::retain_button_grids::<AppMsg>();
        {view}
    }}
}}
'''


def signatures(package):
    """Use exported types from the same checked modules as the runtime."""
    modules = package["modules"]
    imports = modules[package["entry_module"]]["imports"]
    result = {}
    for module, names in imports.items():
        if module == "themes.themes":
            continue
        for item in modules[module]["declarations"]:
            name = item["name"]
            if item["kind"] != "fn" or name not in names:
                continue
            parts = re.fullmatch(r'pub\s+fn\s+\w+\s*\(([^)]*)\)\s*(\w+)', item["signature"])
            if not parts:
                raise ValueError(f"unsupported exported signature for {name}")
            args = [TYPES[arg.split()[1]] for arg in parts[1].split(",") if arg.strip()]
            insert(result, name, (args, TYPES[parts[2]]))
    return result


def emit(source, package):
    schema = Schema.parse(source, signatures(package))
    design = Reader(section(source, "design"))
    design.take("theme")
    design.take(":")
    family = json.loads(design.take())
    imports = package["modules"][package["entry_module"]]["imports"]
    if family not in imports.get("themes.themes", []):
        raise ValueError(f"undeclared theme {family!r}")
    for token in ("mode", ":", "if", "."):
        design.take(token)
    dark = design.name()
    for token in ("{", '"dark"', "}", "else", "{", '"light"', "}"):
        design.take(token)
    if design.peek() or schema.fields.get(dark) != "bool":
        raise ValueError("invalid design mode")
    layout = Layout(source, schema)
    view = layout.emit()
    inventory = dict(controls=layout.counts, inputs=sorted(layout.inputs),
                     messages=schema.messages, fields=schema.fields, keys=schema.keys,
                     computed={k: ty for k, (_, ty) in schema.getters.items()},
                     styles=schema.styles, theme=family, dark_field=dark)
    return component(schema, view, family, dark), inventory
