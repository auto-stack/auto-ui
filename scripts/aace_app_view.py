"""Generate a typed AutoUI component from checked widget declarations.

The control reader derives from the AutoUI standalone desktop pilot. It does
not import its package compiler, generated artifacts or runtime bindings.
The application supplies the event methods and the exported functions used
by computed properties.
"""

from __future__ import annotations

import html
import json
import re
from collections import Counter
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path

TYPES = {
    "int": "i32", "str": "String", "Str": "String", "bool": "bool", "float": "f64", "double": "f64",
    "[]str": "Vec<String>", "[]int": "Vec<i32>",
}
IDENT = r"[a-zA-Z_]\w*"
STRING = r'"(?:[^"\\]|\\.)*"'
LEX = re.compile(rf'\s+|//[^\n]*|f?{STRING}|`[^`]*`|grid-item|\b{IDENT}|\d+(?:\.\d+)?|->|=>|!=|==|>=|<=|&&|\|\||[=/:!.{{}}(),+<>*\[\]-]')
TEXT = ('text', 'h1', 'h2', 'h3', 'span', 'a')
ALLOWED = {
    **{name: {'style', 'selectable'} for name in TEXT},
    'button': {'style', 'onclick', 'variant', 'size'}, 'image': {'style'},
    'progress': {'style'}, 'avatar': {'style'},
    'input': {'style', 'oninput', 'onchange', 'placeholder', 'type', 'value'},
    'textarea': {'style', 'oninput', 'placeholder', 'value'},
    'row': {'style'}, 'col': {'style'},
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


def section(src, name, optional=False):
    start = re.search(r'(?m)^    ' + name + r'\s*\{', src)
    if not start:
        if optional:
            return ""
        raise ValueError('missing widget section '+name)
    depth = 1
    for token in re.finditer(rf'//[^\n]*|f?{STRING}|`[^`]*`|[{{}}]', src[start.end():]):
        depth += (token[0] == '{') - (token[0] == '}')
        if not depth:
            return src[start.end():start.end()+token.start()]
    raise ValueError('unterminated widget section '+name)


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

    def callback(self):
        # The language front end checks and lowers bodies. Bind only their messages.
        for token in ('(', ')', '=>', '{'):
            self.take(token)
        depth = 1
        while depth:
            token = self.take()
            depth += (token == '{') - (token == '}')


def literal(value, ty):
    if ty == 'String' and re.fullmatch(STRING, value):
        return value+'.to_string()'
    if (ty == 'bool' and value in ('true', 'false')) or (ty == 'i32' and re.fullmatch('-?[0-9]+', value)):
        return value
    if ty == 'f64' and re.fullmatch(r'-?\d+(?:\.\d+)?', value):
        return value + '_f64'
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
    for line in section(src, "computed", optional=True).splitlines():
        r = Computed(line, fields, getters, functions)
        if not r.peek():
            continue
        key = r.name()
        r.take("=>")
        insert(getters, key, r.expr())
        if key in fields or r.peek():
            raise ValueError(f"invalid computed declaration {line!r}")
    return getters


def records_literal(r):
    """Record table with a consistent set of typed columns."""
    r.take('[')
    rows = []
    while not r.accept(']'):
        r.take('{')
        record = {}
        while not r.accept('}'):
            key = r.name()
            r.take(':')
            value = r.take()
            if not re.fullmatch(STRING, value) and value not in ("true", "false"):
                raise ValueError("expected a string or boolean column")
            value = json.loads(value)
            if rows and key in rows[0] and type(value) != type(rows[0][key]):
                raise ValueError("inconsistent record type for "+key)
            insert(record, key, value)
            if r.peek() != '}':
                r.take(',')
        if not record or (rows and rows[0].keys() != record.keys()):
            raise ValueError("inconsistent record fields")
        rows.append(record)
        if r.peek() != ']':
            r.take(',')
    if not rows:
        raise ValueError("empty record array needs an explicit type")
    return rows


@dataclass
class Schema:
    messages: dict
    fields: dict
    defaults: dict
    getters: dict
    keys: dict
    styles: dict
    records: dict
    inferred: dict

    @classmethod
    def parse(cls, src, functions):
        messages, fields, defaults, keys, styles = {}, {}, {}, {}, {}
        records = {}
        r = Reader(section(src, 'msg', optional=True))
        while r.peek():
            name = r.name()
            args = []
            if r.accept('('):
                args.append(TYPES[r.name()])
                while r.accept(','):
                    args.append(TYPES[r.name()])
                r.take(')')
            insert(messages, name, args)
            if r.peek():
                r.take(',')
        # A zero-argument on arm can declare its own unit message (even if
        # a separate msg block lists only the payload-bearing and public ones).
        # Hide strings and comments. The language frontend checks the bodies.
        arms = re.sub(r'//[^\n]*|f?'+STRING+r'|`[^`]*`', ' ', section(src, 'on', optional=True))
        inferred = {name: [] for name in re.findall(r'\.([A-Za-z_]\w*)\s*->', arms)
                    if name not in messages}
        messages.update(inferred)
        r = Reader(section(src, 'model'))
        while r.peek():
            r.take('var')
            name = r.name()
            if name in records or name in fields:
                raise ValueError('duplicate model field '+name)
            if r.accept('='):
                rows = records_literal(r)
                insert(records, name, rows)
                if re.search(r'\.' + re.escape(name) + r'\s*=(?!=)', arms):
                    insert(fields, name, 'Vec<serde_json::Value>')
                    defaults[name] = 'vec![' + ', '.join(
                        'serde_json::json!(' + quote(row) + ')' for row in rows) + ']'
                continue
            if r.accept('['):
                r.take(']')
                element = r.name()
                if '[]' + element not in TYPES:
                    raise ValueError('unsupported array element '+element)
                ty = TYPES['[]' + element]
                r.take('=')
                values = []
                r.take('[')
                while not r.accept(']'):
                    val = ('-' if r.accept('-') else '') + r.take()
                    values.append(literal(val, TYPES[element]))
                    if r.peek() != ']':
                        r.take(',')
                defaults[name] = f'vec![{", ".join(values)}]'
            else:
                ty = TYPES[r.name()]
                r.take('=')
                val = ('-' if r.accept('-') else '') + r.take()
                defaults[name] = literal(val, ty)
            insert(fields, name, ty)
        r = Reader(section(src, 'bind', optional=True))
        while r.peek():
            key = json.loads(r.take())
            r.take('->')
            r.take('.')
            msg = r.name()
            if messages.get(msg) != []:
                raise ValueError('invalid key route '+msg)
            insert(keys, key, msg)
        for name, value in re.findall(r'(?m)^style\s+(\w+)\s*=\s*('+STRING+r'|\w+(?:\([^)\n]*\))?)', src):
            insert(styles, name, value)
        if messages.get('Init', []) != []:
            raise ValueError('Init cannot take an argument')
        return cls(messages, fields, defaults, computed(src, fields, functions), keys, styles, records, inferred)


class Layout(Reader):
    """Parse view syntax and emit only the typed builder calls of that tree."""
    def __init__(self, src, schema):
        super().__init__(section(src, 'view'))
        self.schema = schema
        self.counts = Counter()
        self.inputs = set()
        self.inline_inputs = {}
        self.synthetic = {}
        self.clicks = 0
        self.sensitive = {}
        self.loop = None
        self.named = {}

    def new_message(self, name, args):
        if name in self.schema.messages:
            raise ValueError('reserved message '+name)
        insert(self.synthetic, name, args)
        return 'AppMsg::'+name

    def ref(self, name):
        if name in self.schema.fields:
            return 'self.'+name
        if name in self.schema.getters:
            return 'self.'+name+'()'
        raise ValueError('unknown field or computed property '+name)

    def item_value(self, *, label=False):
        field = self.loop[2]
        if field not in self.schema.records:
            if label:
                return 'row_item.to_string()'
            return 'row_item.as_str()' if self.schema.fields[field] == 'Vec<String>' else '*row_item'
        self.take('.')
        key = self.name()
        columns = self.schema.records[field][0]
        if key not in columns:
            raise ValueError('unknown record field '+key)
        is_bool = isinstance(columns[key], bool)
        if field in self.schema.fields:
            getter = 'as_bool' if is_bool else 'as_str'
            value = f'row_item["{key}"].{getter}().expect("typed record column {key}")'
        else:
            value = f'row_item.{list(columns).index(key)}'
        return value+'.to_string()' if label and is_bool else value

    def label(self):
        if self.accept('.'):
            return 'format!("{}", '+self.ref(self.name())+')'
        text = self.take()
        if self.loop and text == self.loop[1]:
            return self.item_value(label=True)
        if text.startswith('`'):
            text = 'f'+quote(text[1:-1])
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
            if self.loop and self.loop[0] and self.accept(self.loop[0]):
                parts.append('row_index')
            elif self.loop and self.accept(self.loop[1]):
                parts.append(self.item_value())
            elif self.loop and self.peek() == '.' and self.items[self.at+1] == self.loop[2]:
                for token in ('.', self.loop[2], '.', 'len', '(', ')'):
                    self.take(token)
                field = self.loop[2]
                parts.append('self.'+field+'.len()' if field in self.schema.fields else
                             str(len(self.schema.records[field]))+'_usize')
            elif self.accept('.'):
                parts.append(self.ref(self.name()))
            else:
                op = self.take()
                if op not in ('(', ')', '!', '&&', '||', '==', '!=', '>=', '<=', '>', '<', '-') \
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
            if self.peek() == 'if':
                no = self.style()
            else:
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
        if self.peek() == '(':
            self.callback()
            if change:
                # The field may be declared after the callback in a property block.
                return None
            name = '__Click'+str(self.clicks)
            self.clicks += 1
            return self.new_message(name, [])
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
            values = []
            for i, ty in enumerate(args):
                if i:
                    self.take(',')
                val = ('-' if self.accept('-') else '') + self.take()
                values.append(literal(val, ty))
            action += '(' + ', '.join(values) + ')'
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

    def table(self, parent):
        """Append rows to the actual parent builder; no intermediate layout node."""
        if self.loop or parent not in ('col', 'row'):
            raise ValueError('record iteration requires a row or column')
        self.take('for')
        self.counts['for'] += 1
        var = self.name()
        index = None
        if self.accept(','):
            index, var = var, self.name()
        self.take('in')
        self.take('.')
        field = self.name()
        vector = self.schema.fields.get(field, '').startswith('Vec<')
        if (field not in self.schema.records and not vector) or var == index:
            raise ValueError('invalid record iteration')
        self.loop = index, var, field
        body = self.branch(parent)
        self.loop = None
        if vector:
            source = 'self.' + field
        else:
            records = self.schema.records[field]
            rows = ','.join('('+','.join(quote(r[k]) for k in records[0])+',)' for r in records)
            source = '[' + rows + ']'
        idx = 'row_index' if index else '_'
        return (f'for ({idx}, row_item) in {source}.iter().enumerate() {{ '
                f'builder = builder.child({body}); }}')

    def input(self, kind, props, label, style):
        field = props.get('value')
        action = props.get('oninput') or props.get('onchange')
        if field is not None:
            ty = self.schema.fields.get(field)
            if ty not in ('String', 'f64'):
                raise ValueError('invalid input field '+field)
            if action is None:
                name = '__Input_'+field
                action = self.new_message(name, ['String'])
                insert(self.inline_inputs, field, name)
                self.inputs.add(name)
            if ty == 'f64':
                label = f'self.__number_text("{field}", self.{field})'
            else:
                label = f'self.{field}.clone()'
        if not label or not action:
            raise ValueError('input needs a value and a binding or string callback')
        if props.get('type', '"text"') not in ('"password"', '"text"'):
            raise ValueError('unsupported input type')
        password = props.get('type') == '"password"'
        if password:
            if self.schema.fields.get(field) != 'String':
                raise ValueError('password requires a string field binding')
            self.sensitive[field] = action.removeprefix('AppMsg::')
        placeholder = props.get("placeholder", '""')
        extra = '.password()' if password else ''
        if kind == 'textarea':
            if password:
                raise ValueError("password requires single-line input")
            extra = f'.controlled("{field}".into())'
        widget = f'View::{kind}({placeholder}).value({label}){extra}.on_text({action})'
        if kind == 'textarea' and not style:
            # The stock Iced editor paints a light surface independently of
            # AutoUI. Let the active palette own both the text and its box.
            widget += '.height(80).style("text-foreground placeholder-muted-foreground")'
            return f'View::container({widget}.build()).style("w-full p-2 rounded-lg border border-border").build()'
        return f'View::{kind}({placeholder}).value({label}){extra}{style}.on_text({action}).build()'

    def svg(self):
        """Build the inline SVG document consumed by the native image renderer."""
        args = []

        def tag(name):
            text = '<'+name+(' xmlns="http://www.w3.org/2000/svg"' if name == 'svg' else '')
            seen = set()
            classes = None
            allowed = {'viewBox', 'style'} if name == 'svg' else {
                'stroke', 'stroke-width', 'stroke-linecap', 'transform', 'fill',
                *({'cx', 'cy', 'r'} if name == 'circle' else {'x1', 'x2', 'y1', 'y2'})}
            self.take('(')
            while not self.accept(')'):
                key = self.name()
                while self.accept('-'):
                    key += '-' + self.name()
                if key not in allowed or key in seen:
                    raise ValueError(f'invalid {name} attribute {key}')
                seen.add(key)
                self.take(':')
                if key == 'style':
                    classes = self.style()
                elif self.accept('.'):
                    field = self.name()
                    if self.schema.fields.get(field) != 'String':
                        raise ValueError('expected an SVG string attribute')
                    text += f' {key}="{{}}"'
                    args.append(f'self.{field}.replace("&","&amp;").replace("<","&lt;")'
                                r'.replace(">","&gt;").replace("\"","&quot;")')
                else:
                    value = self.take()
                    if not re.fullmatch(STRING, value):
                        raise ValueError('SVG attributes must be quoted')
                    escaped = html.escape(json.loads(value)).replace('{', '{{').replace('}', '}}')
                    text += f' {key}="{escaped}"'
                if self.peek() != ')':
                    self.take(',')
            return text, classes

        document, classes = tag('svg')
        document += '>'
        self.take('{')
        while not self.accept('}'):
            child = self.name()
            if child not in ('circle', 'line'):
                raise ValueError('unsupported SVG primitive '+child)
            self.counts[child] += 1
            element, _ = tag(child)
            self.take('{')
            self.take('}')
            document += element + '/>'
        src = 'format!(' + ', '.join([quote('svgdoc:'+document+'</svg>'), *args]) + ')'
        return f'View::image_styled({src}, {classes})' if classes else f'View::image({src})'

    def node(self, parent):
        kind = self.take()
        self.counts[kind] += 1
        if kind == 'svg':
            return self.svg()
        if kind == 'scroll':
            self.take('(')
            props = {}
            while not self.accept(')'):
                key = self.name()
                self.take(':')
                if key not in ('style', 'axis'):
                    raise ValueError('unsupported scroll property '+key)
                insert(props, key, self.style() if key == 'style' else json.loads(self.take()))
                if self.peek() != ')':
                    self.take(',')
            axis = props.get('axis', 'y')
            if axis not in ('x', 'y', 'both'):
                raise ValueError('unsupported scroll axis '+str(axis))
            style = f'.style({props["style"]})' if 'style' in props else ''
            child = self.branch('col')
            return (f'View::scrollable({child})'
                    f'.axes(auto_ui_runtime::ui::scroll::ScrollAxes::{axis.upper()}){style}.build()')
        if kind == 'if':
            cond = self.condition()
            yes = self.branch(parent)
            no = 'View::Empty'
            if self.accept('else'):
                no = self.node(parent) if self.peek() == 'if' else self.branch(parent)
            return f'if {cond} {{ {yes} }} else {{ {no} }}'
        if kind in ('spacer', 'divider'):
            classes = 'flex-1' if kind == 'spacer' else 'w-full h-1 bg-gray-200'
            return f'View::container(View::Empty).style("{classes}").build()'
        if kind not in ALLOWED:
            raise ValueError('unsupported widget '+kind)
        children, props, label = [], {}, None
        if kind == 'progress':
            for token in ('(', 'value', ':', '.'):
                self.take(token)
            field = self.name()
            if self.schema.fields.get(field) not in ('i32', 'f64'):
                raise ValueError('progress needs a numeric field')
            for token in (',', 'max', ':'):
                self.take(token)
            maximum = self.take()
            if not maximum.isdigit() or int(maximum) < 1:
                raise ValueError('progress needs a positive max')
            self.take(')')
            label = f'self.{field} as f32 / {maximum}_f32'
        elif kind == 'image':
            self.take('(')
            self.take('src')
            self.take(':')
            label = self.label()
            self.take(')')
        elif kind in ('input', 'textarea') and self.accept('('):
            self.take('value')
            self.take(':')
            self.take('.')
            props['value'] = self.name()
            self.take(')')
        elif kind in TEXT or kind == 'button' or (kind == 'input' and self.peek() != '{'):
            label = self.label()
        if kind in TEXT and self.peek() != '{':
            return f'View::text({label})'
        self.take('{')
        while not self.accept('}'):
            if self.peek() in ALLOWED[kind]:
                name = self.take()
                self.take(':')
                if name == 'style':
                    value = self.style()
                elif name in ('onclick', 'oninput', 'onchange'):
                    value = self.action(name in ('oninput', 'onchange'))
                elif name == 'value':
                    if label is not None:
                        raise ValueError('duplicate input value')
                    self.take('.')
                    value = self.name()
                elif name == 'selectable':
                    value = literal(self.take(), 'bool')
                elif name in ('cols', 'gap'):
                    value = str(int(self.take()))
                else:
                    value = quote(json.loads(self.take()))
                # A layout may repeat the same style at the end of its children.
                # Reject conflicting styles and all repeated event bindings.
                if name != 'style' or props.get(name) != value:
                    insert(props, name, value)
                self.accept(',')
            elif self.peek() == 'for':
                children.append(self.table(kind))
            elif kind in ('col', 'row', 'grid', 'grid-item'):
                children.append(self.node(kind))
            else:
                raise ValueError('unknown '+kind+' property '+self.peek())
        required = {'grid': {'cols'}}
        missing = required.get(kind, set()) - props.keys()
        if missing:
            raise ValueError(f'missing {kind} properties {sorted(missing)}')
        if kind == 'grid-item':
            if parent != 'grid' or len(children) != 1:
                raise ValueError('grid-item requires exactly one child')
            return children[0]
        style = f'.style({props["style"]})' if 'style' in props else ''
        if kind in TEXT:
            classes = props.get("style")
            box = []
            # Iced text applies typography but does not paint its own box.
            # Split literal badge recipes so padding is applied only once.
            if classes and classes.startswith('"'):
                tokens = json.loads(classes).split()
                if any(t.startswith("bg-") for t in tokens):
                    box = [t for t in tokens if re.match(
                        r"^(?:bg-|border|rounded|shadow|[pm][trblxy]?-)", t)]
                    classes = quote(" ".join(t for t in tokens if t not in box))
            text = (f'crate::display_text({label}, {classes})' if classes else f'View::text({label})')
            if 'selectable' in props:
                text += f'.with_selectable({props["selectable"]})'
            if box:
                return f'View::container({text}).style({quote(" ".join(box))}).build()'
            return text
        if kind == 'image':
            return f'View::image_styled({label}, {props["style"]})' if style else f'View::image({label})'
        if kind == 'progress':
            return (f'View::progress_bar_styled({label}, {props["style"]})' if style
                    else f'View::progress_bar({label})')
        if kind == 'avatar':
            return f'View::container(View::Empty){style}.build()'
        if kind == 'button':
            if 'variant' in props or 'size' in props:
                variant, size = props.get('variant', '""'), props.get('size', '""')
                defaults = f'auto_ui_runtime::ui::style::base_defaults::button_default({variant}, {size})'
                classes = props.get('style', '""')
                style = f'.style(&format!("{{}} {{}}", {defaults}, {classes}))'
            if 'onclick' not in props:
                if '__NoAction' not in self.synthetic:
                    self.new_message('__NoAction', [])
                props['onclick'] = 'AppMsg::__NoAction'
            return f'View::button({label}){style}.on_click(|_| {props["onclick"]}).build()'
        if kind in ('input', 'textarea'):
            return self.input(kind, props, label, style)
        if any(n.startswith('for ') for n in children):
            body = ''.join(n if n.startswith('for ') else f'builder = builder.child({n});' for n in children)
            return f'{{ let mut builder = View::{kind}(){style}; {body} builder.build().with_overflow_scroll() }}'
        content = ''.join('.child('+n+')' for n in children)
        if kind == 'grid':
            return f'View::grid().cols({props["cols"]}).spacing({props.get("gap", 0)}){content}{style}.build()'
        return f'View::{kind}(){style}{content}.build().with_overflow_scroll()'

    def emit(self):
        previous_grids = self.counts['grid']
        widget = self.node(None)
        if self.peek():
            raise ValueError('multiple roots are unsupported')
        # Fit windows measure the authored root directly. A Fill wrapper would
        # prevent them from shrinking to their content.
        if self.counts['grid'] == previous_grids:
            return widget
        return (f'View::center(View::scrollable({widget}).build())'
                '.style("w-full h-full bg-muted").build()')


def number_editor(layout):
    """Keep unfinished edits in the control. Only finite numbers reach the model."""
    bindings = {field: msg for field, msg in layout.inline_inputs.items()
                if layout.schema.fields[field] == 'f64'}
    if not bindings:
        return '', '', '', ''
    fields = '#[serde(skip)]\n    __editing: Option<(&\'static str, String)>,'
    defaults = '__editing: None,'
    methods = '''fn __number_text(&self, field: &str, number: f64) -> String {
        match &self.__editing {
            Some((name, text)) if *name == field => text.clone(),
            _ => number.to_string(),
        }
    }'''
    arms = '\n'.join(f'AppMsg::{msg}(s) => Some(("{field}", s.clone())),'
                     for field, msg in bindings.items())
    before = f'''self.__editing = match &msg {{
            {arms}
            _ => None,
        }};
        if let Some((_, text)) = &self.__editing {{
            if !text.parse::<f64>().is_ok_and(f64::is_finite) {{
                if crate::tracing() {{ crate::record_event(&msg, self); }}
                return;
            }}
        }}'''
    return fields, defaults, methods, before


def design_method(schema, dynamic, dark):
    accent = ('theme::set_accent_name(&self.accent_color);'
              if schema.fields.get('accent_color') == 'String' else '')
    dark_expr = ("true" if dark is True else "false") if isinstance(dark, bool) else f"self.{dark}"
    if dynamic:
        apply = f'''if theme::theme_name() != self.{dynamic} || theme::dark_mode() != {dark_expr} {{
            if let Some(tree) = theme::lookup_theme_tree(&self.{dynamic}) {{
                let _ = theme::publish_design_candidate(
                    Some(theme::ThemeCandidate::Tree(tree)), Some({dark_expr}));
            }}
        }}'''
    else:
        apply = f'theme::set_dark_mode({dark_expr});'
    return f'''fn __apply_design(&self) {{
        use auto_ui_runtime::ui::style::theme;
        {apply}
        {accent}
    }}'''


def component(schema, layout, view, family, dynamic, dark):
    """Bind typed input, key and click events to the supplied application."""
    variants, routes, snap = [], [], []
    for name, args in (schema.messages | layout.synthetic).items():
        enum = 'AppMsg::'+name
        variants.append(name+('('+', '.join(args)+')' if args else '')+',')
        if args == ['String']:
            step = f'''let Some(value) = arg else {{return false}};
                self.on({enum}(value.to_string()));'''
        elif len(args) > 1:
            types = ', '.join(args)
            names = ', '.join(f'v{i}' for i in range(len(args)))
            step = (f'let Some(({names})) = arg.and_then(|s| serde_json::from_str::<({types})>(s).ok()) '
                    f'else {{ return false }}; self.on({enum}({names}));')
        elif args:
            step = f'''let Some(value) = arg.and_then(|v| v.parse().ok()) else {{return false}};
                self.on({enum}(value));'''
        else:
            step = f'self.on({enum});'
        routes.append(f'"{name}" => {{ {step} true }},')
    for field, ty in schema.fields.items():
        if field in layout.sensitive:
            continue
        if ty.startswith('Vec<'):
            snap.append(f'm.insert("{field}".to_string(), '
                        f'Value::str(&serde_json::to_string(&self.{field}).unwrap()));')
            continue
        case = {'String': 'str', 'i32': 'Int', 'bool': 'Bool', 'f64': 'Float'}[ty]
        value = f'self.{field}' + ('.as_str()' if ty == 'String' else '')
        snap.append(f'm.insert("{field}".to_string(), Value::{case}({value}));')
    fields = '\n'.join(f'pub {k}: {ty},' for k, ty in schema.fields.items())
    static = not schema.messages and not (layout.synthetic.keys() - {'__NoAction'})
    defaults = '\n'.join(f'{k}: {"Default::default()" if static else v},' for k, v in schema.defaults.items())
    editor, initial, number, before = number_editor(layout)
    init = ('app.on(AppMsg::Init);' if 'Init' in schema.messages else
            'app.__apply_design();\n        if crate::tracing() { crate::record_initial(&app); }')
    key_map = '\n'.join(f'({quote(k)}.to_owned(), ".{msg}".to_owned()),' for k, msg in schema.keys.items())
    keys = '\n'.join(f'{quote(k)} => Some(AppMsg::{msg}),' for k, msg in schema.keys.items())
    # A single bit-grid view can refer to the same projection dozens of times.
    # Compute it on demand at most once between changes to the model.
    cache = '\n'.join(f'{name}: std::cell::OnceCell<{ty}>,'
                      for name, (_, ty) in schema.getters.items())
    getters = '\n'.join(
        f'pub fn {name}(&self) -> {ty} {{ self.projections.{name}.get_or_init(|| {code}).clone() }}'
        for name, (code, ty) in schema.getters.items())
    tick = ''
    if schema.messages.get('Tick') == [] and schema.fields.get('interval') == 'i32':
        tick = """fn tick_msg(&self) -> Option<Self::Msg> { Some(AppMsg::Tick) }
    fn tick_interval_ms(&self) -> Option<u32> {
        u32::try_from(self.interval).ok().filter(|ms| *ms > 0)
    }
    """
    named = ''.join(f'    pub fn view_{k}(&self) -> View<AppMsg> {{ {v} }}\n'
                    for k, v in layout.named.items())
    return f'''
use auto_ui_runtime::ui::{{Component, View}};
pub const SENSITIVE_FIELDS: &[&str] = &{quote(list(layout.sensitive))};
pub const SENSITIVE_MESSAGES: &[&str] = &{quote(list(layout.sensitive.values()))};
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[allow(non_camel_case_types)]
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
    {editor}
    {fields}
}}
impl App {{
    pub const THEME: &'static str = {quote(family)};
    pub fn __new_uninit() -> Self {{
        Self {{
            projections: ComputedValues::default(),
            {initial}
            {defaults}
        }}
    }}
    pub fn new() -> Self {{
        let mut app = Self::__new_uninit();
        {'assert!(app.__init_fields());' if static else ''}
        {init}
        app
    }}
    {number}
    {design_method(schema, dynamic, dark)}
    {getters}
{named}}}
impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}
impl Component for App {{
    type Msg = AppMsg;
    {tick}fn on(&mut self, msg: Self::Msg) {{
        {before}
        let event = crate::tracing().then(|| msg.clone());
        if !self.handle(msg) {{
            crate::calculation_limit(self);
        }}
        self.projections = ComputedValues::default();
        self.__apply_design();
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
        if module in ("themes.themes", "stylekit.styles"):
            continue
        for item in modules[module]["declarations"]:
            name = item["name"]
            if item["kind"] != "fn" or name not in names:
                continue
            parts = re.fullmatch(r'(?:pub\s+)?fn\s+\w+\s*\(([^)]*)\)\s*(\w+)', item["signature"])
            if not parts:
                raise ValueError(f"unsupported exported signature for {name}")
            args = [TYPES[arg.split()[1]] for arg in parts[1].split(",") if arg.strip()]
            insert(result, name, (args, TYPES[parts[2]]))
    return result


def resolve_styles(styles, package):
    """Expand imported recipes from their checked source, retaining named defaults."""
    imports = package["modules"][package["entry_module"]]["imports"]
    recipes = {}
    if "stylekit.styles" in imports:
        module = package["dependencies"]["stylekit"]["modules"]["styles"]
        data = Path(module["path"]).read_bytes()
        if sha256(data).hexdigest() != module["sha256"]:
            raise ValueError("style dependency changed during compilation")
        for item in module["declarations"]:
            if (item["kind"] != "style" or not item["public"]
                    or item["name"] not in imports["stylekit.styles"]):
                continue
            r = Reader(data[item["start"]:item["end"]].decode("utf-8"))
            for word in ("pub", "style", item["name"]):
                r.take(word)
            defaults = {}
            if r.accept('('):
                while not r.accept(')'):
                    key = r.name()
                    for token in (':', 'str', '='):
                        r.take(token)
                    insert(defaults, key, json.loads(r.take()))
                    if r.peek() != ')':
                        r.take(',')
            r.take('=')
            template = json.loads(r.take())
            if r.peek():
                raise ValueError("unsupported style recipe "+item["name"])
            insert(recipes, item["name"], (defaults, template))

    def expand(value):
        if re.fullmatch(STRING, value):
            return value
        r = Reader(value)
        recipe = r.name()
        if recipe not in recipes:
            raise ValueError("unknown style recipe "+recipe)
        defaults, template = recipes[recipe]
        supplied = {}
        if r.accept('('):
            while not r.accept(')'):
                key = r.name()
                if key not in defaults:
                    raise ValueError("unknown style argument "+key)
                r.take(':')
                insert(supplied, key, json.loads(r.take()))
                if r.peek() != ')':
                    r.take(',')
        if r.peek():
            raise ValueError("unexpected style argument "+r.peek())
        params = defaults | supplied
        return quote(re.sub(r'\{(\w+)\}', lambda match: params[match[1]], template))

    return {name: expand(value) for name, value in styles.items()}


def emit(source, package):
    schema = Schema.parse(source, signatures(package))
    design = Reader(section(source, "design"))
    design.take("theme")
    design.take(":")
    dynamic = None
    if design.accept('.'):
        dynamic = design.name()
        if schema.fields.get(dynamic) != "String":
            raise ValueError("theme binding requires a string model field")
        family = json.loads(schema.defaults[dynamic].removesuffix('.to_string()'))
    else:
        family = json.loads(design.take())
    imports = package["modules"][package["entry_module"]]["imports"]
    if family not in imports.get("themes.themes", []):
        raise ValueError(f"undeclared theme {family!r}")
    design.take("mode")
    design.take(":")
    if design.peek() in ('"dark"', '"light"'):
        dark = (design.take() == '"dark"')
        if design.peek():
            raise ValueError("invalid design mode")
    else:
        for token in ("if", "."):
            design.take(token)
        dark = design.name()
        for token in ("{", '"dark"', "}", "else", "{", '"light"', "}"):
            design.take(token)
        if design.peek() or schema.fields.get(dark) != "bool":
            raise ValueError("invalid design mode")
    styles = schema.styles
    schema.styles = resolve_styles(styles, package)
    layout = Layout(source, schema)
    view = layout.emit()
    for name in re.findall(r'(?m)^    view\s+(\w+)\s*\{', source):
        # Named projections share one typed model, message enum and style scope.
        layout.items = list(tokens(section(source, r'view\s+' + name)))
        layout.at = 0
        insert(layout.named, name, layout.emit())
    inventory = dict(controls=layout.counts, inputs=sorted(layout.inputs), records=schema.records,
                     inline_inputs=layout.inline_inputs, synthetic=layout.synthetic,
                     sensitive_fields=list(layout.sensitive), theme_field=dynamic,
                     messages=schema.messages, fields=schema.fields, keys=schema.keys,
                     computed={k: ty for k, (_, ty) in schema.getters.items()},
                     styles=styles, resolved_styles=schema.styles, theme=family, dark_field=dark)
    if schema.inferred:
        inventory["inferred_messages"] = schema.inferred
        inventory["messages"] = {k: v for k, v in schema.messages.items() if k not in schema.inferred}
    return component(schema, layout, view, family, dynamic, dark), inventory
