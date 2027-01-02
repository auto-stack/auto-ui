"""Emit Store projections as native AutoUI trees. No .at parsing at runtime."""
from collections import Counter
import json
import os
import re
from pathlib import Path

from aace_app_view import quote, resolve_styles, TYPES
from aace_store_package import check, decode_string, lex, Reader
from aace_store_ir import expression, BINARY


class Layout:
    def __init__(self, p, async_reads=None, optimize=None):
        self.p = p
        self.async_reads = dict(async_reads or {})
        self.opt = (os.environ.get("AACE_STORE_VIEW_OPT", "1") != "0") if optimize is None else bool(optimize)
        self.module = p.entry
        self.controls = Counter()
        self.inputs = set()
        self.scope = {}
        self.scope_ref = set()
        self.depth = 0
        self.button_content = 0
        self.inline_font = None
        self.used = set()
        self.styles = {}
        self.focus_inputs = {}
        self.pages = {}
        self.media_pages = set()
        self.has_no_action = False
        self.has_video = False
        self.sensitive_fields = []
        self.sensitive_messages = []
        self.slot_stack = []
        self.named_slots_stack = []
        for (mod, name), tokens in p.recipes.items():
            check(len(tokens) == 1 and tokens[0].text.startswith('"'), f"invalid style {name}")
            self.styles[mod, name] = tokens[0].text
        for mod, item in p.package["modules"].items():
            imports = item["imports"].get("stylekit.styles", [])
            if imports:
                styles = resolve_styles({k:k for k in imports}, dict(p.package, entry_module=mod))
                self.styles.update({(mod, key): value for key, value in styles.items()})

    def field(self, node):
        if node[0] == 'model':
            key = self.p.name(self.module, node[1])
            if key not in self.p.fields:
                key = self.p.resolve_store_field(self.module, node[1])
        else:
            check(node[:2] == ("member", ("model", "store")), f"expected a model binding {node}")
            key = self.p.resolve_store_field(self.module, node[2])
        check(key in self.p.fields, f"unknown field {key}")
        return key

    def _is_borrowed_path(self, node):
        kind = node[0]
        if kind == "id":
            return node[1] in self.scope_ref
        if kind == "model":
            if node[1] in self.scope:
                return node[1] in self.scope_ref
            if (self.module, node[1]) in self.p.computed:
                return False
            return True
        if node[:2] == ("member", ("model", "store")):
            return True
        if kind == "member":
            return self._is_borrowed_path(node[1])
        if kind == "index":
            return self._is_borrowed_path(node[1])
        return False

    def expr_ref(self, node):
        if not self.opt:
            return f"&({self.expr(node)})"
        kind = node[0]
        if kind == "id" and node[1] in self.scope_ref:
            return node[1]
        if kind == "model" and node[1] in self.scope_ref:
            return node[1]
        if kind == "model" and node[1] not in self.scope and (self.module, node[1]) in self.p.computed:
            r = Reader(self.p.computed[self.module, node[1]])
            result = self.expr_ref(self.read(r))
            check(not r.peek(), f"unparsed computed property {node}")
            return result
        if (kind == "model" and node[1] not in self.scope) or node[:2] == ("member", ("model", "store")):
            return f'&self.model["{self.field(node)}"]'
        if kind == "member" and self._is_borrowed_path(node[1]):
            return f'&({self.expr_ref(node[1])})["{node[2]}"]'
        if kind == "index" and self._is_borrowed_path(node[1]):
            return f'lookup({self.expr_ref(node[1])}, {self.expr_ref(node[2])}).unwrap_or(&V::Null)'
        return f'&({self.expr(node)})'

    def expr(self, node):
        kind = node[0]
        if kind == "lit":
            return 'json!(' + quote(node[1]) + ')'
        if kind == 'id':
            return self.scope[node[1]]
        if kind == "model" and node[1] in self.scope:
            return self.scope[node[1]]
        if kind == "model" and (self.module,node[1]) in self.p.computed:
            r = Reader(self.p.computed[self.module,node[1]])
            result = self.expr(self.read(r))
            check(not r.peek(), f"unparsed computed property {node}")
            return result
        if kind == "model" or node[:2] == ("member", ("model", "store")):
            return f'self.model["{self.field(node)}"].clone()'
        if kind == "member":
            return f'({self.expr_ref(node[1])})["{node[2]}"].clone()'
        if kind == "index":
            return f'lookup({self.expr_ref(node[1])}, {self.expr_ref(node[2])}).cloned().unwrap_or(V::Null)'
        if kind == "binary":
            op, lhs, rhs = node[1:]
            if op in ('&&','||'):
                return f'V::Bool({self.test(lhs)} {op} {self.test(rhs)})'
            return f'binary({BINARY[op]},{self.expr_ref(lhs)},{self.expr_ref(rhs)}).unwrap()'
        if kind == "unary" and node[1] == "!":
            return f'V::Bool(!{self.test(node[2])})'
        if kind == "unary" and node[1] == "-":
            return f'binary(29, &json!(0), {self.expr_ref(node[2])}).unwrap()'
        if kind == "list":
            return "V::Array(vec![" + ", ".join(self.expr(x) for x in node[1]) + "])"
        if kind == "call" and node[1] == ("member", ("id", "Env"), "track") and not node[2]:
            return 'V::String(TRACK.to_owned())'
        if kind == "call" and node[1][0] == "member" and node[1][2] == "len" and not node[2]:
            return f'V::from(size({self.expr_ref(node[1][1])}).unwrap())'
        if kind == "call" and node[1][0] == "member" and node[1][2] in ("to_string", "to_str", "str") and not node[2]:
            return f'V::String({self.string(node[1][1])})'
        if kind == "call" and node[1][0] == "member" and node[1][2] == "trim" and not node[2]:
            return f'V::String({self.string(node[1][1])}.trim().to_owned())'
        if kind == "call" and node[1][0] == "member" and node[1][2] in ("lower", "to_lower") and not node[2]:
            return f'V::String({self.string(node[1][1])}.to_lowercase())'
        if kind == "call" and node[1][0] == "member" and node[1][2] in ("upper", "to_upper") and not node[2]:
            return f'V::String({self.string(node[1][1])}.to_uppercase())'
        if kind == "call" and node[1][0] == "member" and node[1][2] == "contains" and len(node[2]) == 1:
            return f'V::Bool({self.string(node[1][1])}.contains(&{self.string(node[2][0])}))'
        if kind == "call" and node[1][0] == "member" and node[1][2] == "starts_with" and len(node[2]) == 1:
            return f'V::Bool({self.string(node[1][1])}.starts_with(&{self.string(node[2][0])}))'
        if kind == "call" and node[1][0] == "member" and node[1][2] == "ends_with" and len(node[2]) == 1:
            return f'V::Bool({self.string(node[1][1])}.ends_with(&{self.string(node[2][0])}))'
        if kind == "call" and node[1][0] == "id":
            name = node[1][1]
            base_mod = self.p.base_module(self.module)
            imports = self.p.package["modules"][base_mod]["imports"]
            owner = next((m for m, names in imports.items() if name in names), base_mod)
            if "." in owner and owner not in self.p.package["modules"]:
                owner = owner.split(".", 1)[1]
            fn = self.p.names[owner, name]
            check(fn.result and not fn.handler and len(fn.params) == len(node[2]),
                  f"invalid view query {name}")
            args = ", ".join(self.expr(v) for v in node[2])
            return f'self.query_{fn.symbol}(vec![{args}])'
        if kind == "format":
            fragments = re.split(r'\$\{([^}]+)\}',node[1])
            parts = []
            for i, chunk in enumerate(fragments):
                if i % 2 == 0:
                    parts.append(quote(chunk) + '.to_owned()')
                else:
                    sub = Reader(lex(chunk.encode()))
                    parts.append(self.string(self.read(sub)))
                    check(not sub.peek(), "trailing interpolation tokens")
            return 'V::String([' + ','.join(parts) + '].concat())'
        if kind == "choice":
            return f'(if {self.test(node[1])} {{ {self.expr(node[2])} }} else {{ {self.expr(node[3])} }})'
        raise ValueError(f"unsupported view expression {node}")

    def string(self, node):
        if node[0] == 'lit' and type(node[1]) is str:
            return quote(node[1]) + '.to_owned()'
        return f'text({self.expr_ref(node)})'

    def test(self, node):
        if self.opt:
            kind = node[0]
            if kind == "lit" and type(node[1]) is bool:
                return "true" if node[1] else "false"
            if kind == "unary" and node[1] == "!":
                return f'(!({self.test(node[2])}))'
            if kind == "binary":
                op, lhs, rhs = node[1:]
                if op in ("&&", "||"):
                    return f'({self.test(lhs)} {op} {self.test(rhs)})'
                if op in ("==", "!="):
                    for expr_side, lit_side in ((lhs, rhs), (rhs, lhs)):
                        if lit_side[0] == "lit":
                            lv = lit_side[1]
                            if type(lv) is str:
                                return f'(({self.expr_ref(expr_side)}).as_str() {op} Some({quote(lv)}))'
                            if type(lv) is bool:
                                bval = "true" if lv else "false"
                                return f'(({self.expr_ref(expr_side)}).as_bool() {op} Some({bval}))'
                            if type(lv) in (int, float):
                                return f'(({self.expr_ref(expr_side)}).as_f64() {op} Some({float(lv)!r}))'
            return f'({self.expr_ref(node)}).as_bool().unwrap()'
        return f'({self.expr(node)}).as_bool().unwrap()'

    def action(self, node, input_callback=False):
        if node[0] == "lambda":
            sub = Reader(node[1])
            node = self.read(sub)
            check(not sub.peek(), f"unsupported lambda action {node}")
        ref, args = (node[1], node[2]) if node[0] == 'call' else (node, [])
        check(ref[0] == "model", f"expected a message {node}")
        cb_key = "__cb_on_" + re.sub(r'(?<!^)(?=[A-Z])', '_', ref[1]).lower()
        if cb_key in self.scope and isinstance(self.scope[cb_key], tuple):
            cb_mod, cb_node = self.scope[cb_key]
            cb_ref = cb_node[1] if cb_node[0] == "call" else cb_node
            name = self.p.name(cb_mod, cb_ref[1])
        else:
            name = self.p.name(self.module, ref[1])
        if name not in self.p.messages:
            cands = [self.p.names[sm, ref[1]] for sm in self.p.stores if (sm, ref[1]) in self.p.names]
            if len(cands) == 1:
                fn = cands[0]
                name = fn.name
                self.p.messages[name] = [ty for _, ty in fn.params]
        types = self.p.messages[name]
        if input_callback:
            if types == ["str"] and not args:
                return f"AppMsg::{name}"
            if types == ["Val"] and not args:
                return f"|_v: String| AppMsg::{name}(V::String(_v))"
            check(len(args) == len(types), f"incorrect input payload {name}")
            bindings, values = [], []
            for idx, arg in enumerate(args):
                if arg in (("id", "$event"), ("id", "$0"),
                           ("member", ("member", ("id", "$event"), "target"), "value")):
                    values.append("_v")
                else:
                    var = f"_a{idx}"
                    rty = TYPES.get(types[idx], "V")
                    bindings.append(f"let {var}: {rty} = serde_json::from_value({self.expr(arg)}).unwrap();")
                    values.append(f"{var}.clone()")
            return f"{{ {' '.join(bindings)} move |_v: String| AppMsg::{name}({', '.join(values)}) }}"
        check(len(args) == len(types), f"incorrect event payload {name}")
        values = [f'serde_json::from_value({self.expr(x)}).unwrap()' for x in args]
        return f"AppMsg::{name}" + ("(" + ",".join(values) + ")" if args else "")

    def read(self, r):
        if r.peek().startswith('f"'):
            return ("format", decode_string(r.take()[1:]))
        if r.peek().startswith('`'):
            return ("format", r.take()[1:-1])
        if r.accept("if"):
            test = self.read(r)
            r.take('{')
            yes = self.read(r)
            r.take('}')
            r.take('else')
            if r.peek() == "if":
                no = self.read(r)
            else:
                r.take('{')
                no = self.read(r)
                r.take('}')
            return ("choice", test, yes, no)
        return expression(r, self.p.types_for(self.module))

    @staticmethod
    def _static_str(expr):
        if expr.startswith('"') and expr.endswith('"'):
            try:
                val = json.loads(expr)
                if isinstance(val, str):
                    return val
            except Exception:
                return None
        return None

    def _prefix_style(self, prefix, style_expr):
        if self.opt:
            s = self._static_str(style_expr)
            if s is not None:
                return quote(f"{prefix} {s}".strip())
        return f'&format!("{prefix} {{}}", {style_expr})'

    def _suffix_style(self, style_expr, suffix):
        if self.opt:
            s = self._static_str(style_expr)
            if s is not None:
                return quote(f"{s} {suffix}".strip())
        return f'&format!("{{}} {suffix}", {style_expr})'

    def style(self, value):
        if value[0] == "id":
            return self.styles[self.module, value[1]]
        if value[0] == "lit":
            if isinstance(value[1], str) and "${" in value[1]:
                return "&" + self.string(("format", value[1]))
            return quote(value[1])
        if value[0] == "choice":
            yes, no = self.style(value[2]), self.style(value[3])
            if yes.startswith('"') and no.startswith('"'):
                return f'if {self.test(value[1])} {{ {yes} }} else {{ {no} }}'
            return f'&(if {self.test(value[1])} {{ ({yes}).to_owned() }} else {{ ({no}).to_owned() }})'
        if value[0] == "styles":
            left, right = self.style(value[1]), self.style(value[2])
            if self.opt:
                ls, rs = self._static_str(left), self._static_str(right)
                if ls is not None and rs is not None:
                    return quote(f"{ls} {rs}".strip())
            return f'&format!("{{}} {{}}", {left}, {right})'
        if value[0] == "list":
            check(value[1], "empty style list")
            items = [self.style(x) for x in value[1]]
            if self.opt:
                statics = [self._static_str(x) for x in items]
                if all(s is not None for s in statics):
                    return quote(" ".join(s for s in statics if s))
            return '&[' + ", ".join(items) + '].join(" ")'
        if value[0] == "binary" and value[1] == "+" and value[3] == ("lit", "%"):
            prefix = value[2]
            if prefix[:3] == ("binary", "+", ("lit", "width:")):
                return f'&format!("w-[{{}}%]", {self.string(prefix[3])})'
        if value[0] in ("member", "model", "format", "call", "binary", "index"):
            return "&" + self.string(value)
        raise ValueError(f"unsupported style {value}")

    def _is_prop_start(self, r):
        if not r.peek():
            return False
        if r.peek().startswith('"'):
            return r.peek(1) == ":"
        if not r.peek().isidentifier():
            return False
        j = 1
        while r.peek(j) in (".", "-") and r.peek(j + 1) and r.peek(j + 1).isidentifier():
            j += 2
        return r.peek(j) == ":"

    def props(self, r, props):
        while self._is_prop_start(r):
            if r.peek().startswith('"'):
                name = json.loads(r.take())
            else:
                name = r.name()
                while r.peek() in (".", "-"):
                    name += r.take() + r.name()
            r.take(":")
            check(name not in props or name == "style", f"duplicate attribute {name}")
            if name in ("oninput", "onclick") and r.peek() == "(" and r.peek(1) == ")":
                r.block("(")
                r.take("=>")
                props[name] = ("lambda", r.block())
            elif name in props:
                props[name] = ("styles", props[name], self.read(r))
            else:
                props[name] = self.read(r)
            r.accept(",")

    def group(self, tokens, kind, style, modifiers=""):
        self.depth += 1
        name = f"row{self.depth}"
        # Content buttons render their own row of labels. Their inline text
        # does not inherit the row's font size from the native button.
        previous = self.inline_font
        self.inline_font = None
        if self.button_content and kind == "row" and style.startswith('"'):
            self.inline_font = next((c for c in json.loads(style).split() if self.font_size(c)), None)
        children = self.children(Reader(tokens), name)
        self.inline_font = previous
        self.depth -= 1
        # A style token alone does not create an Iced scroll viewport.
        # Keep the row's intrinsic width inside a horizontal scrollable.
        horizontal = kind == 'row' and style.startswith('"') and 'overflow-x-auto' in json.loads(style).split()
        if horizontal:
            style = quote(" ".join(c for c in json.loads(style).split()
                                   if c not in ('w-full', 'overflow-x-auto')))
        group = (f'{{let mut {name} = View::{kind}(){modifiers}.style({style});\n'
                 f'{children}\n{name}.build()}}')
        if horizontal:
            return (f'View::scrollable({group})'
                    '.axes(auto_ui_runtime::ui::scroll::ScrollAxes::X).style("w-full h-auto").build()')
        if "overflow-y-auto" in style or "overflow-auto" in style:
            return group + ".with_overflow_scroll()"
        return group

    @staticmethod
    def font_size(cls):
        return re.fullmatch(r"text-(?:xs|sm|base|lg|\d*xl|\[[\d.]+(?:px|rem)\])", cls)

    def route_matches(self, path):
        parts = path.split("/")
        for pattern, _ in self.p.routes:
            segs = pattern.split("/")
            if len(segs) != len(parts):
                continue
            if all((s.startswith(":") and p) or s == p for s, p in zip(segs, parts)):
                return True
        return False

    def conditional(self, r, parent):
        test = self.test(self.read(r))
        yes = self.children(Reader(r.block()), parent)
        no = ''
        if r.accept('else'):
            no = self.conditional(r, parent) if r.accept("if") else self.children(Reader(r.block()), parent)
        return f'if {test} {{\n{yes}\n}} else {{\n{no}\n}}'

    def children(self, r, parent):
        lines = []
        while r.peek():
            if r.accept('for'):
                key = r.name()
                idx_key = None
                if r.accept(","):
                    idx_key = key
                    key = r.name()
                r.take("in")
                rows_node = self.read(r)
                rows = self.expr_ref(rows_node) if self.opt else self.expr(rows_node).removesuffix(".clone()")
                if r.accept("key"):
                    r.take(":")
                    check(r.take() == key, "expected row key")
                    while r.accept("."):
                        r.name()
                previous = dict(self.scope)
                previous_ref = set(self.scope_ref)
                if idx_key is not None:
                    self.scope[idx_key] = f'V::from(_idx_{idx_key} as i64)'
                    self.scope_ref.discard(idx_key)
                self.scope[key] = f'{key}.clone()'
                self.scope_ref.add(key)
                body = self.children(Reader(r.block()), parent)
                self.scope = previous
                self.scope_ref = previous_ref
                if idx_key is not None:
                    lines.append(f'for (_idx_{idx_key}, {key}) in ({rows}).as_array().unwrap().iter().enumerate() {{\n{body}\n}}')
                else:
                    lines.append(f'for {key} in ({rows}).as_array().unwrap() {{\n{body}\n}}')
            elif r.accept("if"):
                lines.append(self.conditional(r, parent))
            elif r.accept(";"):
                continue
            elif r.peek() == "style" and r.peek(1) == ":":
                r.take("style")
                r.take(":")
                self.read(r)
                r.accept(",")
            else:
                lines.append(f'{parent} = {parent}.child({self.node(r)});')
        return "\n".join(lines)

    def inline(self, module, tokens, scope, width="w-full", scope_ref=None):
        saved = self.module, self.scope, self.scope_ref
        self.module, self.scope = module, scope
        self.scope_ref = set(scope_ref) if scope_ref is not None else set()
        self.used.add(module)
        r = Reader(tokens)
        if r.peek() in ("for", "if"):
            result = self.group(tokens, "col", quote(width))
        else:
            result = self.node(r)
            if r.peek():
                result = self.group(tokens, "col", quote(width))
        self.module, self.scope, self.scope_ref = saved
        return result

    def svg_children(self, r, buf):
        lines = []
        while r.peek():
            if r.accept("for"):
                key = r.name()
                r.take("in")
                rows_node = self.read(r)
                rows = self.expr_ref(rows_node) if self.opt else self.expr(rows_node).removesuffix(".clone()")
                previous = dict(self.scope)
                previous_ref = set(self.scope_ref)
                self.scope[key] = f"{key}.clone()"
                self.scope_ref.add(key)
                body = self.svg_children(Reader(r.block()), buf)
                self.scope = previous
                self.scope_ref = previous_ref
                lines.append(f"for {key} in ({rows}).as_array().unwrap() {{\n{body}\n}}")
            elif r.accept("if"):
                test = self.test(self.read(r))
                yes = self.svg_children(Reader(r.block()), buf)
                no = ""
                if r.accept("else"):
                    no = self.svg_children(Reader(r.block()), buf)
                lines.append(f"if {test} {{\n{yes}\n}} else {{\n{no}\n}}")
            else:
                tag = r.name()
                attrs = {}
                if r.peek() == "(":
                    args = Reader(r.block("("))
                    self.props(args, attrs)
                    check(not args.peek(), f"unparsed svg attributes {tag}: {args.peek()}")
                inner = Reader(r.block() if r.peek() == "{" else [])
                self.props(inner, attrs)
                inner_nodes = inner.tokens[inner.at:]
                attrs.pop("key", None)
                lines.append(f'{buf}.push_str("<{tag}");')
                for k, v in attrs.items():
                    lines.append(f'{buf}.push_str(" {k}=\\""); svg_escape(&mut {buf}, &({self.string(v)})); {buf}.push(\'"\');')
                if inner_nodes:
                    lines.append(f'{buf}.push(\'>\');')
                    ir = Reader(inner_nodes)
                    if tag in ("text", "tspan", "title") and ir.peek() not in ("for", "if") and (
                        ir.peek() in (".", "(") or (ir.peek() and ir.peek()[0] in ('"', 'f'))
                        or ir.peek(1) not in ("(", "{")
                    ):
                        expr = self.read(ir)
                        lines.append(f'svg_escape(&mut {buf}, &({self.string(expr)}));')
                    else:
                        lines.append(self.svg_children(ir, buf))
                    lines.append(f'{buf}.push_str("</{tag}>");')
                else:
                    lines.append(f'{buf}.push_str("/>");')
        return "\n".join(lines)

    def node(self, r):
        kind = r.name()
        if r.peek() == "-":
            parts = [kind]
            while r.peek() == "-":
                r.take("-")
                parts.append(r.name())
            kebab = "-".join(parts)
            pascal = "".join(p.capitalize() for p in parts)
            if kebab == "grid-item":
                self.controls["grid-item"] += 1
                return self.group(r.block(), "row", '"w-full justify-center"')
            kind = pascal if pascal in self.p.widgets else kebab
        self.controls[kind] += 1
        if kind == "outlet":
            if not self.p.routes:
                return 'View::col().style("flex-1 w-full bg-background").build()'
            check(self.module == self.p.entry and not self.pages,
                  "an outlet requires a single routed shell")
            cases = []
            for _, module in self.p.routes:
                if module in self.pages:
                    continue
                method = "page_" + module.replace(".", "_")
                page = self.inline(module, self.p.views[module, ""], {})
                self.pages[module] = f'fn {method}(&self) -> View<AppMsg> {{ {page} }}'
                cases.append(f'Some(({quote(module)}, _)) => self.{method}(),')
            return ('match resolve_route(&self.route) {' + "\n".join(cases)
                    + '_ => View::Empty }')
        props = {}
        if r.peek() == "(":
            # `text (.expr + "...") { ... }` uses parens for a grouped label expression,
            # not a property list. Only parse `(...)` as properties when it starts with
            # `name:` or is empty `()`.
            if kind == "text" and r.peek(1) != ")" and not self._is_prop_start(Reader(r.tokens[r.at + 1:])):
                pass
            else:
                args = Reader(r.block("("))
                self.props(args, props)
                check(not args.peek(), f"unparsed properties {kind}: {args.peek()}")
        if kind in ("input", "textarea") and r.peek() not in ("{", "(") and "value" not in props:
            props["value"] = self.read(r)
        if kind in getattr(self.p, "web_components", set()):
            if r.peek() == "{":
                r.block()
            return "View::Empty"
        if kind in self.p.widgets:
            mod = self.p.widgets[kind]
            slot_tokens = r.block() if r.peek() == "{" else []
            if slot_tokens and self._is_prop_start(Reader(slot_tokens)):
                sr = Reader(slot_tokens)
                self.props(sr, props)
                slot_tokens = sr.tokens[sr.at:]
            if mod not in self.p.props:
                args = {k for k in props if k != "key" and self.p.name(mod,k) not in self.p.input_fields and self.p.name(mod,k) not in self.p.fields}
                check(args.issubset(self.p.callbacks[mod].keys()), f"unexpected widget arguments {kind}")
            inline_scope = {}
            for pk, pv in props.items():
                if pk != "key" and pk not in self.p.callbacks.get(mod, {}) and self.p.name(mod, pk) not in self.p.input_fields and self.p.name(mod, pk) in self.p.fields:
                    inline_scope[pk] = self.expr(pv)
            named_slots = {}
            if slot_tokens:
                # Check if widget body supplies named `slot (name: "...") { ... }` blocks.
                sr = Reader(slot_tokens)
                all_named = True
                while sr.peek():
                    if sr.peek() == "slot" and sr.peek(1) == "(":
                        sr.take("slot")
                        sp = Reader(sr.block("("))
                        sprops = {}
                        self.props(sp, sprops)
                        sbody = sr.block() if sr.peek() == "{" else []
                        if "name" in sprops and sprops["name"][0] == "lit":
                            named_slots[sprops["name"][1]] = self.group(sbody, "col", '"w-full h-full"')
                        else:
                            all_named = False
                            break
                    else:
                        all_named = False
                        break
                if all_named and named_slots:
                    self.slot_stack.append('View::Empty')
                    self.named_slots_stack.append(named_slots)
                else:
                    slot_expr = self.group(slot_tokens, "col", '"w-full"')
                    self.slot_stack.append(slot_expr)
                    self.named_slots_stack.append({})
            else:
                self.slot_stack.append('View::Empty')
                self.named_slots_stack.append({})
            result = self.inline(mod, self.p.views[mod,""], inline_scope)
            self.slot_stack.pop()
            self.named_slots_stack.pop()
            return result
        if kind in self.p.fragments:
            mod, params, tokens = self.p.fragments[kind]
            pdefs = getattr(self.p, "fragment_defaults", {}).get(kind, {})
            if r.peek() == "{":
                blk = r.block()
                if blk and self._is_prop_start(Reader(blk)):
                    br = Reader(blk)
                    self.props(br, props)
                    check(not br.peek(), f"unexpected children of {kind}")
                else:
                    check(not blk, f"unexpected children of {kind}")
            props.pop("key", None)
            param_types = dict(params)
            param_names = set(param_types)
            check(set(props).issubset(param_names) and (param_names - set(props)).issubset(pdefs),
                  f"wrong view arguments {kind}")
            scope = dict(self.scope)
            scope_ref = set(self.scope_ref)
            saved_mod = self.module
            for name, val in pdefs.items():
                if name not in props:
                    self.module = mod
                    scope[name] = self.expr(val)
                    scope_ref.discard(name)
            self.module = saved_mod
            for name, v in props.items():
                if param_types.get(name) == "msg":
                    vref = v[1] if v[0] == "call" else v
                    up_key = ("__cb_on_" + re.sub(r'(?<!^)(?=[A-Z])', '_', vref[1]).lower()) if vref[0] == "model" else ""
                    if up_key in self.scope and isinstance(self.scope[up_key], tuple):
                        scope[f"__cb_{name}"] = self.scope[up_key]
                    else:
                        scope[f"__cb_{name}"] = (self.module, v)
                    scope_ref.discard(f"__cb_{name}")
                else:
                    scope[name] = self.expr(v)
                    scope_ref.discard(name)
            return self.inline(mod, tokens, scope, width="w-auto", scope_ref=scope_ref)

        label = None
        if (kind in ('text', 'h1', 'h2', 'alert-dialog-title', 'alert-dialog-description',
                     'dialog-title', 'dialog-description')
                or (kind in ('button', 'alert-dialog-cancel', 'alert-dialog-action',
                             'menubar-trigger', 'menubar-sub-trigger')
                    and r.peek() != '{' and not props)):
            if kind == 'text' and r.peek() == '{':
                blk = r.block()
                if not blk:
                    label = ("lit", "")
                elif self._is_prop_start(Reader(blk)):
                    br = Reader(blk)
                    self.props(br, props)
                    label = self.read(br) if br.peek() else props.pop("text", ("lit", ""))
                else:
                    peek_block = Reader(blk)
                    label = self.read(peek_block)
                    check(not peek_block.peek(), "unexpected trailing tokens in text block")
            # In 'button "OK" (onclick: .Submit)' the argument list belongs
            # to the element, not the quoted label.
            elif (r.peek().startswith('"') and r.peek(1) == '(') or (r.peek() == '.' and r.peek(2) == '('):
                if r.peek() == '.':
                    r.take('.')
                    label = ("model", r.name())
                else:
                    label = ("lit", decode_string(r.take()))
                args = Reader(r.block("("))
                self.props(args, props)
                check(not args.peek(), f"unparsed attributes on {kind}")
            else:
                label = self.read(r)
        children = Reader(r.block() if r.peek() == '{' else [])
        self.props(children, props)
        # Collect child nodes while allowing interleaved/trailing properties (e.g.
        # onclick:, oncontextmenu.prevent:, class:, style:, cols:, gap:) inside `{ ... }`.
        nodes = []
        depth = 0
        rem = children.tokens[children.at:]
        idx = 0
        while idx < len(rem):
            if depth == 0 and rem[idx].text != "svgdoc":
                # Handle `on "custom-event": <expr>` listener lines inside `{ ... }`.
                if (rem[idx].text == "on" and idx + 2 < len(rem)
                        and rem[idx + 1].text.startswith('"') and rem[idx + 2].text == ":"):
                    ev_name = decode_string(rem[idx + 1].text)
                    sub = Reader(rem[idx + 3:])
                    props["on:" + ev_name] = self.read(sub)
                    sub.accept(",")
                    idx += 3 + sub.at
                    continue
                # Check if rem[idx:] starts a property `name(.part)*:` (not a control).
                j = idx
                if rem[j].text.isidentifier():
                    j += 1
                    while j + 1 < len(rem) and rem[j].text in (".", "-") and rem[j + 1].text.isidentifier():
                        j += 2
                    if j < len(rem) and rem[j].text == ":":
                        sub = Reader(rem[idx:])
                        self.props(sub, props)
                        idx += sub.at
                        continue
            tok = rem[idx]
            if tok.text in ("{", "(", "["):
                depth += 1
            elif tok.text in ("}", ")", "]"):
                depth -= 1
            nodes.append(tok)
            idx += 1
        style = self.style(props.pop('style', props.pop('class', ('lit', ''))))
        if kind == "link" or (kind == "sidebar_menu_button" and "to" in props):
            path = props.pop("to")
            check(path[0] == "lit" and self.route_matches(path[1]), f"unknown route link {path}")
            exact = props.pop("exact", ("lit", False))
            check(exact[0] == "lit" and type(exact[1]) is bool, "invalid exact link")
            is_current = f"self.route == {quote(path[1])}" if exact[1] else (
                f"self.route == {quote(path[1])} || self.route.starts_with({quote(path[1] + '/')})")
            action = f'AppMsg::__Navigate({self.string(path)})'
            content = self.group(nodes, 'row', '"w-full gap-2 items-center"')
            check(not props, f"unexpected link properties {props.keys()}")
            base = "w-full px-3 py-2 rounded-md" if kind != "link" else "w-auto"
            return ('label_button(View::Button { label:String::new(), '
                    + f'onclick:{action}, disabled:false, content:Some(Box::new({content})), '
                    + f'style:Style::parse(&format!("{base} {{}} {{}}", {style}, '
                    + f'if {is_current} {{"bg-accent"}} else {{"bg-transparent"}})).ok(), '
                    + 'on_right_click:None, keyboard:None })')
        if kind == "grid":
            props.pop("key", None)
            cols = props.pop("cols", None)
            gap = props.pop("gap", ("lit", 0))
            if cols is not None:
                check(gap[0] == "lit" and type(gap[1]) is int and gap[1] >= 0, "invalid grid gap")
                if cols[0] == "lit":
                    check(type(cols[1]) is int and cols[1] > 0, "invalid grid size")
                    cols_expr = str(cols[1])
                else:
                    cols_expr = f"usize::try_from(integer(&({self.expr(cols)})).unwrap_or(1)).unwrap_or(1).max(1)"
                out = self.group(nodes, 'grid', style, f'.cols({cols_expr}).spacing({gap[1]})')
            else:
                out = self.group(nodes, 'col', style)
        elif kind == "badge":
            variant = props.pop("variant", ("lit", "default"))
            vcls = {
                "default": "bg-primary text-primary-foreground",
                "secondary": "bg-secondary text-secondary-foreground",
                "destructive": "bg-destructive text-destructive-foreground",
                "outline": "border text-foreground",
            }.get(variant[1] if variant[0] == "lit" else "default", "bg-secondary text-secondary-foreground")
            btext = props.pop("text", label)
            bstyle = self._prefix_style(f"w-auto px-2 py-0.5 rounded-full text-xs font-medium {vcls}", style)
            if btext is not None:
                out = f'View::row().style({bstyle}).child(crate::display_text({self.string(btext)}, "text-xs")).build()'
            else:
                out = self.group(nodes, "row", bstyle)
        elif kind == "slot":
            if "name" in props:
                slot_name = self.string(props.pop("name"))
                fallback = self.group(nodes, "col", '"w-full"') if nodes else "View::Empty"
                supplied = self.named_slots_stack[-1] if self.named_slots_stack else {}
                arms = [f'{quote(k)} => {v},' for k, v in supplied.items()]
                out = f'match ({slot_name}).as_str() {{ {" ".join(arms)} _ => {fallback} }}'
            else:
                check(not nodes, "unexpected slot children")
                out = self.slot_stack[-1] if self.slot_stack else "View::Empty"
        elif kind in ("alert-dialog", "dialog"):
            open_expr = self.test(props.pop("open"))
            if "onclose" in props:
                self.action(props.pop("onclose"))
            props.pop("closeOnOutside", None)
            inner = self.group(nodes, "col", '"w-full max-w-md rounded-lg border bg-card p-4 gap-3 shadow-lg"')
            out = f'if {open_expr} {{ {inner} }} else {{ View::Empty }}'
        elif kind in ("alert-dialog-content", "alert-dialog-header", "alert-dialog-footer",
                      "dialog-content", "dialog-header", "dialog-footer"):
            props.pop("showCloseButton", None)
            props.pop("portalToTheme", None)
            container = "row" if kind.endswith("-footer") else "col"
            dcls = "w-full gap-2 justify-end" if kind.endswith("-footer") else "w-full gap-2"
            out = self.group(nodes, container, self._prefix_style(dcls, style))
        elif kind in ("table", "table-header", "table-body", "table-row", "table-head", "table-cell"):
            props.pop("key", None)
            if kind in ("table", "table-header", "table-body"):
                out = self.group(nodes, "col", self._prefix_style("w-full", style))
            elif kind == "table-row":
                rstyle = self._prefix_style("w-full items-center", style)
                right = f"Some({self.action(props.pop('oncontextmenu.prevent'))})" if "oncontextmenu.prevent" in props else "None"
                if "onclick" in props:
                    action = self.action(props.pop("onclick"))
                    self.button_content += 1
                    content = self.group(nodes, "row", '"w-full items-center"')
                    self.button_content -= 1
                    out = ('label_button(View::Button { label:String::new(), '
                           + f'onclick:{action}, disabled:false, content:Some(Box::new({content})), '
                           + f'style:Style::parse({rstyle}).ok(), on_right_click:{right}, keyboard:None' + '})')
                elif right != "None":
                    content = self.group(nodes, "row", rstyle)
                    out = (f'View::MouseArea {{ content: Box::new({content}), on_enter: None, on_exit: None, '
                           f'on_double_click: None, on_click: None, on_context_menu: {right}, '
                           f'on_release: None, on_move: None, logical_extent: None, style: Style::parse({rstyle}).ok() }}')
                else:
                    out = self.group(nodes, "row", rstyle)
            elif kind == "table-head":
                props.pop("aria-sort", None)
                htext = props.pop("text", label)
                hstyle = self._prefix_style("flex-1", style)
                if "onclick" in props:
                    action = self.action(props.pop("onclick"))
                    out = ('View::Button { ' + f'label:{self.string(htext or ("lit", ""))}, onclick:{action}, '
                           + f'disabled:false, content:None, style:Style::parse({hstyle}).ok(), '
                           + 'on_right_click:None, keyboard:None }')
                    check(not nodes, "unexpected table-head children")
                elif htext is not None:
                    out = f'View::row().style({hstyle}).child(crate::display_text({self.string(htext)}, {style})).build()'
                    check(not nodes, "unexpected table-head children")
                else:
                    out = self.group(nodes, "row", hstyle)
            else:
                ctext = props.pop("text", label)
                cstyle = self._prefix_style("flex-1", style)
                if ctext is not None and not nodes:
                    out = f'View::row().style({cstyle}).child(crate::display_text({self.string(ctext)}, {style})).build()'
                else:
                    out = self.group(nodes, "row", cstyle)
        elif kind in ("scroll", "scroll-pane"):
            orientation = props.pop("orientation", props.pop("axis", ("lit", "vertical")))
            props.pop("controller", None)
            props.pop("anchor-target", None)
            props.pop("anchor-revision", None)
            axes = {
                "horizontal": "ScrollAxes::X",
                "x": "ScrollAxes::X",
                "both": "ScrollAxes::BOTH",
            }.get(orientation[1] if orientation[0] == "lit" else "vertical", "ScrollAxes::Y")
            inner = self.group(nodes, "col", '"w-full"')
            out = (f'View::scrollable({inner})'
                   f'.axes(auto_ui_runtime::ui::scroll::{axes}).style({style}).build()')
        elif kind in ("menubar", "menubar-menu", "menubar-sub"):
            props.pop("value", None)
            props.pop("memo", None)
            out = self.group(nodes, "row", self._prefix_style("items-center gap-1", style))
        elif kind in ("menubar-trigger", "menubar-sub-trigger"):
            tlabel = props.pop("title", props.pop("text", label)) or ("lit", "")
            props.pop("icon", None)
            out = f'crate::display_text({self.string(tlabel)}, {self._prefix_style("px-2 py-1 text-xs text-foreground", style)})'
        elif kind in ("menubar-content", "menubar-sub-content"):
            # Validate menu item actions while keeping popup content closed until opened.
            self.group(nodes, "col", '"w-auto"')
            out = "View::Empty"
        elif kind in ("menubar-item", "menubar-checkbox-item"):
            tlabel = props.pop("title", label) or ("lit", "")
            props.pop("icon", None)
            props.pop("shortcut", None)
            props.pop("checked", None)
            enabled = props.pop("enabled", None)
            disabled = f'!({self.test(enabled)})' if enabled is not None else 'false'
            action = self.action(props.pop("onclick")) if "onclick" in props else self.no_action()
            out = ('View::Button {' + f'label:{self.string(tlabel)}, onclick:{action}, disabled:{disabled}, '
                   + f'content:None, style:Style::parse({style}).ok(), on_right_click:None, keyboard:None' + '}')
        elif kind == "menubar-separator":
            out = 'View::row().style("h-px w-full bg-border").build()'
        elif kind == "toolbar":
            titems = getattr(self.p, "toolbar_items", [])
            actions = getattr(self.p, "actions", {})
            parts = []
            for tkind, aid in titems:
                if tkind == "sep":
                    parts.append('View::row().style("w-px h-4 bg-border mx-1").build()')
                elif tkind == "action" and aid in actions:
                    amod, spec = actions[aid]
                    saved_m = self.module
                    self.module = amod
                    act = self.action(spec["handler"])
                    lbl = self.string(spec.get("title", ("lit", aid)))
                    dis = "false"
                    if "enabled_if" in spec and spec["enabled_if"][0] == "lit":
                        er = Reader(lex(spec["enabled_if"][1].encode()))
                        dis = f'!({self.test(self.read(er))})'
                    self.module = saved_m
                    parts.append(
                        f'View::Button {{ label:{lbl}, onclick:{act}, disabled:{dis}, '
                        'content:None, style:Style::parse("h-6 px-2 text-xs rounded hover:bg-muted").ok(), '
                        'on_right_click:None, keyboard:None }'
                    )
            self.depth += 1
            tname = f"row{self.depth}"
            body = "".join(f"{tname} = {tname}.child({p});\n" for p in parts)
            out = f'{{ let mut {tname} = View::row().style(&format!("items-center gap-1 {{}}", {style}));\n{body}{tname}.build() }}'
        elif kind == "popover":
            open_expr = self.test(props.pop("open", ("lit", True)))
            px = props.pop("x", None)
            py = props.pop("y", None)
            pl = props.pop("placement", None)
            on_dismiss = f"Some({self.action(props.pop('ondismiss'))})" if "ondismiss" in props else "None"
            if pl is not None:
                pl_expr = (f'match ({self.string(pl)}).as_str() {{ '
                           '"top" => auto_ui_runtime::ui::view::PopoverPlacement::Top, '
                           '"top-start" => auto_ui_runtime::ui::view::PopoverPlacement::TopStart, '
                           '"top-end" => auto_ui_runtime::ui::view::PopoverPlacement::TopEnd, '
                           '"bottom" => auto_ui_runtime::ui::view::PopoverPlacement::Bottom, '
                           '"bottom-start" => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart, '
                           '"bottom-end" => auto_ui_runtime::ui::view::PopoverPlacement::BottomEnd, '
                           '"left" => auto_ui_runtime::ui::view::PopoverPlacement::Left, '
                           '"right" => auto_ui_runtime::ui::view::PopoverPlacement::Right, '
                           '"right-top" => auto_ui_runtime::ui::view::PopoverPlacement::RightTop, '
                           '"modal" => auto_ui_runtime::ui::view::PopoverPlacement::Modal, '
                           '_ => auto_ui_runtime::ui::view::PopoverPlacement::BottomStart }')
            else:
                pl_expr = "auto_ui_runtime::ui::view::PopoverPlacement::BottomStart"
            if px is not None or py is not None:
                x_val = f"number(&({self.expr(px)})).unwrap_or(0.0) as f32" if px is not None else "0.0"
                y_val = f"number(&({self.expr(py)})).unwrap_or(0.0) as f32" if py is not None else "0.0"
                anchor = f"auto_ui_runtime::ui::view::PopoverAnchor::Point {{ x: {x_val}, y: {y_val} }}"
                content = self.group(nodes, "col", style)
            else:
                pr = Reader(nodes)
                if pr.peek():
                    if pr.accept("if"):
                        pa = f"pa{self.depth}"
                        self.depth += 1
                        cond_body = self.conditional(pr, pa)
                        self.depth -= 1
                        first = f'{{ let mut {pa} = View::col(); {cond_body} {pa}.build() }}'
                    else:
                        first = self.node(pr)
                    if pr.peek():
                        anchor = f"auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new({first}))"
                        content = self.group(pr.tokens[pr.at:], "col", style)
                    else:
                        anchor = "auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::Empty))"
                        content = first
                else:
                    anchor = "auto_ui_runtime::ui::view::PopoverAnchor::Widget(Box::new(View::Empty))"
                    content = "View::Empty"
            out = (f'View::Popover {{ anchor: {anchor}, content: Box::new({content}), '
                   f'placement: {pl_expr}, open: {open_expr}, on_dismiss: {on_dismiss} }}')
        elif kind == "spacer":
            check(not nodes, "unexpected spacer children")
            out = f'View::container(View::Empty).style({style}).build()'
        elif kind == "window_thumbnail":
            wid_expr = self.string(props.pop("wid", ("lit", "")))
            fb_expr = self.string(props.pop("fallback_icon", ("lit", "app-window")))
            check(not nodes, "unexpected window_thumbnail children")
            out = f'View::WindowThumbnail {{ wid: {wid_expr}, fallback_icon: {fb_expr}, style: Style::parse({style}).ok() }}'
        elif kind == "workspace_preview":
            ws_expr = self.string(props.pop("ws", ("lit", "")))
            fb_expr = self.string(props.pop("fallback", props.pop("fallback_icon", ("lit", "app-window"))))
            check(not nodes, "unexpected workspace_preview children")
            out = f'View::WorkspacePreview {{ ws: {ws_expr}, fallback_icon: {fb_expr}, style: Style::parse({style}).ok() }}'
        elif kind == "taskbar":
            out = self.group(nodes, "row", style)
        elif kind == "code_editor":
            key_expr = self.string(props.pop("key", ("lit", "editor")))
            val_expr = self.string(props.pop("content", props.pop("value", ("lit", ""))))
            lang_expr = self.string(props.pop("lang", ("lit", "auto")))
            line_nums = self.test(props.pop("line_numbers")) if "line_numbers" in props else "true"
            wrap_expr = self.test(props.pop("wrap")) if "wrap" in props else "false"
            readonly_expr = self.test(props.pop("readonly")) if "readonly" in props else "false"
            show_expr = self.test(props.pop("show")) if "show" in props else None
            tab_w = (f"usize::try_from(integer(&({self.expr(props.pop('tab_width'))})).unwrap_or(4)).unwrap_or(4).max(1)"
                     if "tab_width" in props else "4")
            props.pop("insert_spaces", None)
            props.pop("show_whitespace", None)
            on_chg = "None"
            if "oninput" in props:
                ev = props.pop("oninput")
                ref = ev[1] if ev[0] == "call" else ev
                if ref[0] == "model" and (self.module, ref[1]) in self.p.names:
                    fn = self.p.names[self.module, ref[1]]
                    if not fn.params:
                        on_chg = f"Some(AppMsg::{fn.name})"
                    elif len(fn.params) == 1 and fn.params[0][1] in ("str", "Str"):
                        on_chg = f'Some(AppMsg::{fn.name}(format!("__aace_ce_key__:{{}}", {key_expr})))'
                    elif len(fn.params) == 1:
                        on_chg = f'Some(AppMsg::{fn.name}(V::String(format!("__aace_ce_key__:{{}}", {key_expr}))))'
                    else:
                        on_chg = f"Some({self.action(ev)})"
                else:
                    on_chg = f"Some({self.action(ev)})"
            on_cur = f'Some({self.action(props.pop("oncursor"))})' if "oncursor" in props else "None"
            on_ctx = "None"
            if "oncontextmenu" in props:
                ev = props.pop("oncontextmenu")
                ref = ev[1] if ev[0] == "call" else ev
                if ref[0] == "model" and (self.module, ref[1]) in self.p.names:
                    fn = self.p.names[self.module, ref[1]]
                    if not fn.params:
                        on_ctx = f"Some(AppMsg::{fn.name})"
                    elif len(fn.params) == 2:
                        on_ctx = f"Some(AppMsg::{fn.name}(V::from(0), V::from(0)))"
            check(not nodes, "unexpected code_editor children")
            ed = (f'View::CodeEditor {{ key: {key_expr}, value: {val_expr}, lang: {lang_expr}, '
                  f'line_numbers: {line_nums}, wrap: {wrap_expr}, vi: false, highlight_current_line: true, '
                  f'readonly: {readonly_expr}, tab_width: {tab_w}, font_size: 13.0, on_change: {on_chg}, '
                  f'on_cursor: {on_cur}, on_context_menu: {on_ctx}, search: String::new(), '
                  f'style: Style::parse({style}).ok() }}')
            out = f'if {show_expr} {{ {ed} }} else {{ View::Empty }}' if show_expr is not None else ed
        elif kind in ("autodown", "autodown_editor"):
            key_expr = self.string(props.pop("key", ("lit", kind)))
            val_expr = self.string(props.pop("content", props.pop("value", ("lit", ""))))
            is_final = self.test(props.pop("final")) if "final" in props else "true"
            on_link = "None"
            if "on:open-wiki-link" in props:
                ev = props.pop("on:open-wiki-link")
                ref = ev[1] if ev[0] == "call" else ev
                if ref[0] == "model" and (self.module, ref[1]) in self.p.names:
                    fn = self.p.names[self.module, ref[1]]
                    if len(fn.params) == 2:
                        p0 = "m.target" if fn.params[0][1] in ("str", "Str") else "V::String(m.target)"
                        p1 = "m.anchor" if fn.params[1][1] in ("str", "Str") else "V::String(m.anchor)"
                        on_link = f"Some(auto_ui_runtime::ui::view::LinkCallback::new(|m| AppMsg::{fn.name}({p0}, {p1})))"
            on_change = "None"
            ev_chg = props.pop("oninput", None)
            ev_chg2 = props.pop("onchange", None)
            ev_chg = ev_chg if ev_chg is not None else ev_chg2
            if ev_chg is not None:
                ref = ev_chg[1] if ev_chg[0] == "call" else ev_chg
                if ref[0] == "model":
                    mname = self.p.name(self.module, ref[1])
                    if mname in self.p.messages and not self.p.messages[mname]:
                        on_change = f"Some(AppMsg::{mname})"
            for opt_k in ("format", "doc_links", "lossless_mode", "doc_uid", "doc_key", "doc_rev",
                          "can_edit", "show_actions", "dark_mode", "placeholder",
                          "reading_mode", "reading_chapter_id", "reading_card_id", "reading_target_id",
                          "onbookselect",
                          "on:open-doc-link", "on:rich-patch", "on:rich-fallback",
                          "on:rich-undo", "on:rich-redo"):
                props.pop(opt_k, None)
            check(not nodes, f"unexpected {kind} children")
            if kind == "autodown":
                key_expr = f"auto_ui_runtime::ui::autodown_editor::core::read_view_key(&({key_expr}))"
            out = (f'View::col().style({style}).child(View::AutodownEditor {{ '
                   f'key: {key_expr}, value: {val_expr}, is_final: {is_final}, '
                   f'on_change: {on_change}, on_focus: None, on_link: {on_link}, '
                   f'placeholder: None, style: None }}).build()')
        elif kind in ('row','col','div','span','p','h3','h4','code','pre','container','aside','main',
                    'header','footer','section','nav','article','label','popover-trigger','popover-content',
                    'thead','tbody','tr','th','td','select',
                    'sidebar','sidebar_provider','sidebar_header',
                    'sidebar_footer','sidebar_inset','sidebar_content','sidebar_group',
                    'sidebar_group_label','sidebar_group_content','sidebar_menu','sidebar_menu_item'):
            cls = dict(sidebar_group_label="px-2 py-1 text-xs text-muted-foreground",
                       sidebar_content="w-full flex-1 overflow-y-auto",
                       sidebar_group_content="w-full", sidebar_menu_item="w-full",
                       sidebar_group="w-full gap-1", sidebar_menu="w-full gap-1")
            if kind in cls:
                style = self._suffix_style(style, cls[kind])
            if kind == "sidebar_provider" and style.startswith('"'):
                # An auto-width column stretches inside its parent in CSS.
                # Iced shrinks it to zero if its only child is a fill-width menu.
                style = re.sub(r'(?<=[\s"])w-auto(?=[\s"])', 'w-full', style)
            container = 'row' if kind in ('row', 'span', 'tr', 'select') else 'col'
            props.pop('key', None)
            props.pop('style_obj', None)
            if kind == 'select':
                props.pop('value', None)
                props.pop('onchange', None)
                props.pop('disabled', None)
            props.pop('draggable', None)
            props.pop('title', None)
            props.pop('id', None)
            props.pop('tabindex', None)
            props.pop('row-height', None)
            props.pop('list-top', None)
            props.pop('item-count', None)
            props.pop('positioned-children', None)
            props.pop('retain-hidden', None)
            props.pop('scroll-anchor', None)
            for ev in list(props):
                if ev in ('ondragstart', 'ondragover.prevent', 'ondrop', 'onfocus', 'onblur', 'ondblclick') or ev.startswith('onkeydown.'):
                    self.action(props.pop(ev))
            on_enter = f"Some({self.action(props.pop('onmouseenter'))})" if "onmouseenter" in props else "None"
            on_exit = f"Some({self.action(props.pop('onmouseleave'))})" if "onmouseleave" in props else "None"
            ctx_ev = props.pop("oncontextmenu.prevent", props.pop("oncontextmenu", None))
            on_ctx = f"Some({self.action(ctx_ev)})" if ctx_ev is not None else "None"
            if kind in ("span", "p", "h3", "h4", "code", "pre", "label", "div", "th", "td") and "text" in props and not nodes:
                stext = props.pop("text")
                out = f'View::row().style({style}).child(crate::display_text({self.string(stext)}, {style})).build()'
            elif 'onclick' in props and on_enter == "None" and on_exit == "None" and on_ctx == "None":
                action = self.action(props.pop('onclick'))
                self.button_content += 1
                content = self.group(nodes, container, '"w-full"')
                self.button_content -= 1
                out = ('label_button(View::Button { label:String::new(), '
                       + f'onclick:{action}, disabled:false, content:Some(Box::new({content})), '
                       + f'style:Style::parse({style}).ok(), on_right_click:None, keyboard:None' + '})')
            elif 'onclick' in props or on_enter != "None" or on_exit != "None" or on_ctx != "None":
                on_click = f"Some({self.action(props.pop('onclick'))})" if "onclick" in props else "None"
                inner = self.group(nodes, container, style)
                out = (f'View::MouseArea {{ content: Box::new({inner}), on_enter: {on_enter}, '
                       f'on_exit: {on_exit}, on_double_click: None, on_click: {on_click}, '
                       f'on_context_menu: {on_ctx}, on_release: None, on_move: None, '
                       f'logical_extent: None, style: None }}')
            else:
                out = self.group(nodes, container, style)
        elif kind in ("input", "textarea"):
            if kind == "input" and props.get("type") == ("lit", "checkbox"):
                props.pop("type")
                cb_ev = props.pop("onclick", props.pop("onchange", props.pop("ontoggle", None)))
                action = self.action(cb_ev) if cb_ev is not None else self.no_action()
                checked = self.test(props.pop("checked", ("lit", False)))
                clabel = self.string(props.pop("text", ("lit", "")))
                props.pop("disabled", None)
                out = ('View::Checkbox {' + f'is_checked:{checked}, label:{clabel}, '
                       + f'on_toggle:Some({action}), style:Style::parse({style}).ok()' + '}')
                check(not nodes, "unexpected checkbox children")
            else:
                binding = props.pop("value", None)
                input_type = props.pop("type", None)
                password = False
                if input_type is not None:
                    check(input_type[0] == "lit" and input_type[1] in ("password", "text", "number", "search", "email", "url", "date", "time"),
                          f"unsupported input type {input_type}")
                    password = input_type == ("lit", "password")
                    check(not password or kind == "input", "password requires single-line input")
                placeholder = self.string(props.pop("placeholder", ("lit", "")))
                on_in = props.pop("oninput", None)
                on_ch = props.pop("onchange", None)
                target = on_in if on_in is not None else on_ch
                field = None
                if binding is not None and (binding[0] == "model" or binding[:2] == ("member", ("model", "store"))):
                    field = self.field(binding)
                    self.inputs.add(field)
                    val_expr = f'text(&self.model["{field}"])'
                elif binding is not None:
                    val_expr = self.string(binding)
                else:
                    val_expr = 'String::new()'
                out = f'View::{kind}({placeholder}).value({val_expr})'
                if password:
                    out += '.password()'
                if target is not None:
                    implicit = (getattr(self.p, "inline_inputs", {}).get((self.module, binding[-1]))
                                if binding is not None and binding[0] == "model" else None)
                    callback = f'AppMsg::{implicit}' if implicit else self.action(target, True)
                    if "id" in props:
                        props.pop("id")
                        self.focus_inputs[callback.split("::")[-1].removeprefix(self.module + "_")] = placeholder
                    out += f'.on_text({callback})'
                    if password and field is not None:
                        if field not in self.sensitive_fields:
                            self.sensitive_fields.append(field)
                        msg_name = callback.split("::")[-1]
                        if msg_name not in self.sensitive_messages:
                            self.sensitive_messages.append(msg_name)
                elif "id" in props:
                    props.pop("id")
                if kind == 'textarea':
                    ctrl_key = field or f"{self.module}_ro_{self.controls[kind]}"
                    out += f'.controlled("{ctrl_key}".into())'
                if 'label' in props or 'validationMessage' in props:
                    label = self.string(props.pop("label", ("lit", "")))
                    validation = self.string(props.pop("validationMessage", ("lit", "")))
                    out += f'.accessibility({label}, {validation})'
                keys = []
                for binding in list(props):
                    if binding.startswith("onkeydown."):
                        key = binding.split('.')[1]
                        keys.append(f'("{key}".into(), {self.action(props.pop(binding))})')
                if keys:
                    out += '.navigation(vec![' + ', '.join(keys) + '])'
                if 'onenter' in props:
                    out += f'.on_submit({self.action(props.pop("onenter"))})'
                elif 'onenter.exact' in props:
                    out += f'.on_submit({self.action(props.pop("onenter.exact"))})'
                for opt in ('oncompositionstart', 'oncompositionend', 'onfocus', 'onblur',
                            'aria-label', 'aria-describedby', 'aria-invalid', 'required', 'readonly',
                            'title', 'height', 'width', 'rows', 'cols'):
                    props.pop(opt, None)
                if 'disabled' in props:
                    out += f'.disabled({self.test(props.pop("disabled"))})'
                out += f'.style({style}).build()'
                check(not nodes, f"unexpected children of {kind}")
        elif kind == "option":
            props.pop("value", None)
            props.pop("selected", None)
            olabel = props.pop("text", label or ("lit", ""))
            if "onclick" in props:
                oact = self.action(props.pop("onclick"))
                out = ('View::Button {' + f'label:{self.string(olabel)}, onclick:{oact}, disabled:false, '
                       + f'content:None, style:Style::parse({style}).ok(), on_right_click:None, keyboard:None' + '}')
            else:
                out = f'crate::display_text({self.string(olabel)}, {style})'
            check(not nodes, "unexpected option children")
        elif kind == "checkbox":
            cb_ev = props.pop('onclick', props.pop('onchange', props.pop('ontoggle', None)))
            action = self.action(cb_ev) if cb_ev is not None else self.no_action()
            checked = self.test(props.pop('checked'))
            clabel = self.string(props.pop('text', ('lit', '')))
            props.pop('disabled', None)
            out = ('View::Checkbox {' + f'is_checked:{checked}, label:{clabel}, '
                   + f'on_toggle:Some({action}), style:Style::parse({style}).ok()' + '}')
            check(not nodes, "unexpected checkbox children")
        elif kind == "progress":
            value = self.expr(props.pop("value"))
            maximum = self.expr(props.pop("max", ("lit", 100)))
            onseek = props.pop("onseek", None)
            check(not nodes, "progress expects no children")
            progress_expr = (f'(number(&({value})).unwrap_or(0.0) / '
                             f'number(&({maximum})).unwrap_or(100.0).max(1e-6)) as f32')
            if onseek is not None:
                ref, sargs = (onseek[1], onseek[2]) if onseek[0] == "call" else (onseek, [])
                check(ref[0] == "model", f"expected seek message {onseek}")
                sname = self.p.name(self.module, ref[1])
                stypes = self.p.messages[sname]
                bindings, values = [], []
                for idx, arg in enumerate(sargs):
                    if arg in (("id", "$0"), ("id", "$event")):
                        values.append("_frac as f64")
                    else:
                        var = f"_s{idx}"
                        rty = TYPES.get(stypes[idx], "V")
                        bindings.append(f"let {var}: {rty} = serde_json::from_value({self.expr(arg)}).unwrap();")
                        values.append(f"{var}.clone()")
                if not sargs and len(stypes) == 1:
                    values.append("_frac as f64")
                handler = (f'Some(auto_ui_runtime::ui::view::PointerMoveHandler::new({{ '
                           f'{" ".join(bindings)} move |_frac: f32, _| '
                           f'AppMsg::{sname}({", ".join(values)}) }}))')
                out = (f'View::ProgressBar {{ progress: {progress_expr}, '
                       f'style: Style::parse({style}).ok(), on_seek: {handler} }}')
            else:
                out = f'View::progress_bar_styled({progress_expr}, {style})'
        elif kind == "video":
            check(not nodes, "video expects no children")
            self.has_video = True
            if self.module in dict(self.p.routes).values():
                self.media_pages.add(self.module)
            media = self.string(props.pop("src"))
            controls = self.test(props.pop("controls", ("lit", False)))
            title = self.string(props.pop("title")) if "title" in props else None
            paused = self.test(props.pop("paused")) if "paused" in props else "true"
            position = f'number(&({self.expr(props.pop("position"))}))' if "position" in props else "None"
            seek_rev = (f'integer(&({self.expr(props.pop("seekRevision"))})).map(|v| v as i64)'
                        if "seekRevision" in props else "None")
            volume = f'integer(&({self.expr(props.pop("volume"))})).unwrap_or(100)' if "volume" in props else "100"
            muted = self.test(props.pop("muted")) if "muted" in props else "false"
            rate = f'number(&({self.expr(props.pop("rate"))})).unwrap_or(1.0)' if "rate" in props else "1.0"
            res_id = self.string(props.pop("resourceId")) if "resourceId" in props else None
            res_rev = self.string(props.pop("resourceRevision")) if "resourceRevision" in props else None
            sess_key = self.string(props.pop("sessionKey")) if "sessionKey" in props else None
            props.pop("playsinline", None)
            props.pop("preload", None)
            props.pop("controlRevision", None)
            props.pop("onaudiotrack", None)
            vkey = self.string(props.pop("key")) if "key" in props else None
            def _media_cb(prop_name, variant):
                ev = props.pop(prop_name, None)
                if ev is None:
                    return "None"
                ref, margs = (ev[1], ev[2]) if ev[0] == "call" else (ev, [])
                check(ref[0] == "model" and len(margs) <= 1, f"expected media message {ev}")
                mname = self.p.name(self.module, ref[1])
                mtypes = self.p.messages.get(mname, [])
                if not mtypes:
                    call_expr = f"AppMsg::{mname}"
                else:
                    call_expr = f"AppMsg::{mname}(v)"
                return (
                    'Some(auto_ui_runtime::ui::view::MediaEventHandler::new(|payload| match payload { '
                    f'auto_ui_runtime::ui::view::MediaEventPayload::{variant}(v) => {call_expr}, '
                    '_ => unreachable!() }))'
                )
            on_time = _media_cb("ontimeupdate", "Time")
            on_meta = _media_cb("onloadedmetadata", "Duration")
            on_play = _media_cb("onplaystatechange", "Playing")
            on_err = _media_cb("onmediaerror", "Error")
            on_ended = f"Some({self.action(props.pop('onended'))})" if "onended" in props else "None"
            on_click_ev = props.pop("onclick", None)
            observed = props.pop("onmediaobserved", None)
            if observed is not None:
                ref, oargs = (observed[1], observed[2]) if observed[0] == "call" else (observed, [])
                check(ref[0] == "model" and len(oargs) <= 1, f"expected observation message {observed}")
                oname = self.p.name(self.module, ref[1])
                rid_expr = res_id or 'String::new()'
                rrev_expr = res_rev or 'String::new()'
                sk_expr = f'Some({sess_key}).filter(|s: &String| !s.is_empty())' if sess_key else 'None'
                tracking = (
                    'Some(auto_ui_runtime::ui::view::TrackedVideo { '
                    f'identity: [{rid_expr}, {rrev_expr}], '
                    f'session_key: {sk_expr}, '
                    'observed: auto_ui_runtime::ui::view::MediaEventHandler::new(|payload| match payload { '
                    f'auto_ui_runtime::ui::view::MediaEventPayload::Observation(s) => AppMsg::{oname}(s), '
                    '_ => unreachable!() }) })'
                )
            else:
                tracking = "None"
            mkey_src = sess_key or vkey
            media_key = f'Some({mkey_src}).filter(|s: &String| !s.is_empty())' if mkey_src else 'None'
            label_expr = title or 'src.clone()'
            video_expr = (
                '{ let src = crate::aace_video_src(' + media + '); View::Video { '
                f'label:{label_expr}, src, paused:{paused}, position:{position}, '
                f'seek_revision:{seek_rev}, tracking:{tracking}, volume:{volume}, '
                f'muted:{muted}, rate:{rate}, on_time_update:{on_time}, on_loaded_metadata:{on_meta}, '
                f'on_play_state:{on_play}, on_ended:{on_ended}, on_media_error:{on_err}, media_key:{media_key}, '
                f'style:Style::parse({style}).ok(), controls:{controls} }} }}'
            )
            if on_click_ev is not None:
                oc = self.action(on_click_ev)
                out = (
                    f'View::MouseArea {{ content: Box::new({video_expr}), on_enter: None, '
                    f'on_exit: None, on_double_click: None, on_click: Some({oc}), '
                    f'on_context_menu: None, on_release: None, on_move: None, '
                    f'logical_extent: None, style: Style::parse({style}).ok() }}'
                )
            else:
                out = video_expr
        elif kind == "svg":
            props.pop("key", None)
            self.depth += 1
            buf = f"_svg{self.depth}"
            attr_lines = []
            for k in list(props):
                v = props.pop(k)
                attr_lines.append(f'{buf}.push_str(" {k}=\\""); svg_escape(&mut {buf}, &({self.string(v)})); {buf}.push(\'"\');')
            body_lines = self.svg_children(Reader(nodes), buf)
            self.depth -= 1
            out = (f'{{ let mut {buf} = String::from("svgdoc:<svg xmlns=\\"http://www.w3.org/2000/svg\\""); '
                   f'{" ".join(attr_lines)} {buf}.push(\'>\'); {body_lines} '
                   f'{buf}.push_str("</svg>"); View::image_styled({buf}, {style}) }}')
        elif kind == "mouse-area":
            props.pop("key", None)
            props.pop("title", None)
            props.pop("sample-button-positions", None)
            props.pop("escape-active", None)
            on_enter = f"Some({self.action(props.pop('onmouseenter'))})" if "onmouseenter" in props else "None"
            on_exit = f"Some({self.action(props.pop('onmouseleave'))})" if "onmouseleave" in props else "None"
            on_click = f"Some({self.action(props.pop('onclick'))})" if "onclick" in props else "None"
            md_ev = props.pop("onmousedown.prevent", props.pop("onmousedown", None))
            if md_ev is not None:
                md = self.action(md_ev)
                if on_click == "None":
                    on_click = f"Some({md})"
            on_dbl = f"Some({self.action(props.pop('ondblclick'))})" if "ondblclick" in props else "None"
            ctx_ev = props.pop("oncontextmenu.prevent", props.pop("oncontextmenu", None))
            on_ctx = f"Some({self.action(ctx_ev)})" if ctx_ev is not None else "None"
            on_rel = f"Some({self.action(props.pop('onmouseup'))})" if "onmouseup" in props else "None"
            for k in list(props):
                if k.startswith("onkeydown."):
                    self.action(props.pop(k))
            if "onmousemove" in props:
                mv = props.pop("onmousemove")
                ref = mv[1] if mv[0] == "call" else mv
                check(ref[0] == "model", f"expected pointer move message {mv}")
                mname = self.p.name(self.module, ref[1])
                mtypes = self.p.messages.get(mname, ["float", "float"])
                def _mv_arg(var, ty):
                    if ty == "float":
                        return f"{var} as f64"
                    if ty == "int":
                        return f"{var} as i32"
                    return f"V::from({var} as f64)"
                ax = _mv_arg("x", mtypes[0] if len(mtypes) > 0 else "float")
                ay = _mv_arg("y", mtypes[1] if len(mtypes) > 1 else "float")
                on_move = (f'Some(auto_ui_runtime::ui::view::PointerMoveHandler::new('
                           f'move |x: f32, y: f32| AppMsg::{mname}({ax}, {ay})))')
            else:
                on_move = "None"
            if "coords" in props:
                cnode = props.pop("coords")
                check(cnode[0] == "lit" and isinstance(cnode[1], str) and "x" in cnode[1], f"invalid coords {cnode}")
                cw, ch = cnode[1].split("x", 1)
                extent = f"Some(({float(cw)}_f32, {float(ch)}_f32))"
            else:
                extent = "None"
            content = self.group(nodes, "col", '"w-full h-full"') if nodes else 'View::row().style("w-full h-full").build()'
            out = (f'View::MouseArea {{ content: Box::new({content}), on_enter: {on_enter}, '
                   f'on_exit: {on_exit}, on_double_click: {on_dbl}, on_click: {on_click}, '
                   f'on_context_menu: {on_ctx}, on_release: {on_rel}, on_move: {on_move}, '
                   f'logical_extent: {extent}, style: Style::parse({style}).ok() }}')
        elif kind == "canvas":
            scene = props.pop("scene")
            check(scene[0] == "model", f"expected model scene prefix on canvas: {scene}")
            prefix = self.p.name(self.module, scene[1])
            empty = "serde_json::Value::Null"
            parts = []
            for suffix in ("_pts", "_meta", "_nodes", "_edges", "_labels"):
                fk = prefix + suffix
                parts.append(f'&self.model["{fk}"]' if fk in self.p.fields else f"&{empty}")
            scene_expr = f"store_canvas_scene({', '.join(parts)})"
            extent = "None"
            if "coords" in props:
                coords = props.pop("coords")
                check(coords[0] == "lit" and "x" in coords[1], f"invalid canvas coords: {coords}")
                cw, ch = coords[1].split("x", 1)
                extent = f"Some(({float(cw):.1f}f32, {float(ch):.1f}f32))"
            clear = f"Some({self.string(props.pop('clear'))})" if "clear" in props else "None"
            def _pen(ev_key):
                if ev_key not in props:
                    return "None"
                ev = props.pop(ev_key)
                ref = ev[1] if ev[0] == "call" else ev
                check(ref[0] == "model", f"unsupported canvas {ev_key}: {ev}")
                fn = self.p.names[self.module, ref[1]]
                return f"Some(auto_ui_runtime::ui::view::PointerMoveHandler::new(|x, y| AppMsg::{fn.name}(x as f64, y as f64)))"
            on_start = _pen("onpenstart")
            on_move = _pen("onpenmove")
            on_end = _pen("onpenend")
            on_hit = "None"
            if "onhit" in props:
                ev = props.pop("onhit")
                ref = ev[1] if ev[0] == "call" else ev
                check(ref[0] == "model", f"unsupported canvas onhit: {ev}")
                fn = self.p.names[self.module, ref[1]]
                on_hit = f'Some(auto_ui_runtime::ui::view::ElementHitHandler::new_labeled(|id| AppMsg::{fn.name}(id), {quote(fn.name)}))'
            check(not nodes, "unexpected canvas children")
            out = (f"View::Canvas {{ scene: {scene_expr}, logical_extent: {extent}, clear: {clear}, "
                   f"on_pen_start: {on_start}, on_pen_move: {on_move}, on_pen_end: {on_end}, "
                   f"on_hit: {on_hit}, style: Style::parse({style}).ok() }}")
        elif kind == "terminal":
            tkey = self.string(props.pop("key", ("lit", "terminal")))
            tcols = f'integer(&({self.expr(props.pop("cols"))})).unwrap_or(80).clamp(1, 512) as u16' if "cols" in props else "80u16"
            trows = f'integer(&({self.expr(props.pop("rows"))})).unwrap_or(24).clamp(1, 256) as u16' if "rows" in props else "24u16"
            if "lines" in props:
                tlines = f'({self.expr(props.pop("lines"))}).as_array().map(|a| a.iter().map(text).collect::<Vec<String>>()).unwrap_or_default()'
            else:
                tlines = "Vec::new()"
            tscroll = f'integer(&({self.expr(props.pop("scroll_offset"))})).unwrap_or(0).max(0) as u16' if "scroll_offset" in props else "0u16"
            tpre = f'Some({self.string(props.pop("preedit"))}).filter(|s| !s.is_empty())' if "preedit" in props else "None"
            ton_sel = f'Some({self.action(props.pop("onselect"))})' if "onselect" in props else "None"
            ton_menu = f'Some({self.action(props.pop("onmenu"))})' if "onmenu" in props else "None"
            ton_in = "None"
            if "oninput" in props:
                ev_ti = props.pop("oninput")
                ref_ti = ev_ti[1] if ev_ti[0] == "call" else ev_ti
                if ref_ti[0] == "model":
                    mname_ti = self.p.name(self.module, ref_ti[1])
                    mtypes_ti = self.p.messages.get(mname_ti, [])
                    if not mtypes_ti:
                        ton_in = f"Some(AppMsg::{mname_ti})"
                    elif mtypes_ti == ["str"]:
                        ton_in = f"Some(AppMsg::{mname_ti}(String::new()))"
            tcr = f'integer(&({self.expr(props.pop("cursor_row"))})).unwrap_or(0).max(0) as u16' if "cursor_row" in props else "0u16"
            tcc = f'integer(&({self.expr(props.pop("cursor_col"))})).unwrap_or(0).max(0) as u16' if "cursor_col" in props else "0u16"
            thist = f'integer(&({self.expr(props.pop("history"))})).unwrap_or(0)' if "history" in props else "0"
            tscheme = f'integer(&({self.expr(props.pop("scheme"))})).unwrap_or(-1)' if "scheme" in props else "-1"
            tshort = []
            for sk in list(props):
                if sk.startswith("onkeydown."):
                    kn = sk.removeprefix("onkeydown.").removesuffix(".prevent")
                    tshort.append(f'({quote(kn)}.to_owned(), {self.action(props.pop(sk))})')
            check(not nodes, "unexpected terminal children")
            out = (
                f'View::Terminal {{ key: {tkey}, cols: {tcols}, rows: {trows}, lines: {tlines}, '
                f'scroll_offset: {tscroll}, preedit: {tpre}, on_select: {ton_sel}, on_menu: {ton_menu}, '
                f'on_input: {ton_in}, cursor_row: {tcr}, cursor_col: {tcc}, history: {thist}, '
                f'scheme: {tscheme}, shortcuts: vec![{", ".join(tshort)}], style: Style::parse({style}).ok() }}'
            )
        elif kind == "doc-surface":
            for opt in ("url", "height", "width", "id", "title"):
                props.pop(opt, None)
            out = self.group(nodes, "col", style) if nodes else f'View::col().style({style}).build()'
        elif kind == "image_surface":
            src = self.string(props.pop("src"))
            for opt in ("cache_identity", "alt", "fit", "zoom", "offset_x", "offset_y", "rotation"):
                props.pop(opt, None)
            for ev in ("onload", "onerror", "onwheel", "onpan", "ondblclick", "ondragstart", "ondrag", "ondragend"):
                props.pop(ev, None)
            check(not nodes, "unexpected image_surface children")
            out = f'View::image_styled({src}, {style})'
        elif kind in ("image", "img"):
            src = self.string(props.pop("src", ("lit", "")))
            for opt in ("alt", "fit", "width", "height", "loading"):
                props.pop(opt, None)
            check(not nodes, f"unexpected {kind} children")
            out = f'View::image_styled({src}, {style})'
        elif kind == 'icon':
            icon = self.string(props.pop("name"))
            size = self.string(props.pop("size", ("lit",16)))
            if "state" in props:
                st = self.test(props.pop("state"))
                style = f'&format!("{{}} {{}}", {style}, if {st} {{"text-primary"}} else {{"text-muted-foreground"}})'
            out = f'store_icon({icon}, {size}, {style})'
            check(not nodes, "unexpected icon children")
        elif kind in ("text", "h1", "h2", "alert-dialog-title", "alert-dialog-description", "dialog-title", "dialog-description") and "onclick" not in props:
            if "text" in props:
                label = props.pop("text")
            if label is None:
                label = ("lit", "")
            props.pop("id", None)
            props.pop("role", None)
            props.pop("title", None)
            # Native selectable text draws glyphs only. Keep the selection
            # surface, but paint its background and padding on a content box.
            classes = json.loads(style).split() if style.startswith('"') else []
            if self.inline_font and style.startswith('"') and not any(map(self.font_size, classes)):
                classes.append(self.inline_font)
                style = quote(" ".join(classes))
            if any(c.startswith("bg-") for c in classes):
                box = ("bg-", "rounded", "shadow", "border", "p-", "px-", "py-",
                       "pt-", "pb-", "pl-", "pr-", "m-", "mx-", "my-", "mt-",
                       "mb-", "ml-", "mr-", "w-", "h-", "max-w-", "min-w-")
                outer = quote(" ".join(["w-auto"] + [c for c in classes if c.startswith(box)]))
                inner = quote(" ".join(c for c in classes if not c.startswith(box)))
                text = f'crate::display_text({self.string(label)}, {inner})'
                out = f'View::row().style({outer}).child({text}).build()'
            else:
                out = f'crate::display_text({self.string(label)}, {style})'
            check(not nodes, "unexpected text children")
        elif kind in ("text", "button", "sidebar_menu_button", "alert-dialog-cancel", "alert-dialog-action"):
            if 'onclick' in props:
                action = self.action(props.pop('onclick'))
            else:
                self.has_no_action = True
                action = 'AppMsg::__NoAction'
            if 'variant' in props:
                v = props.pop("variant")
                check(v[0] == 'lit' and v[1] in ('ghost', 'text', 'default', 'primary', 'secondary', 'outline', 'destructive', 'link'),
                      f"unknown button variant {v}")
                if v[1] in ('ghost', 'text'):
                    style = self._prefix_style("bg-transparent", style)
            if 'active' in props:
                active = self.test(props.pop('active'))
                if kind == "sidebar_menu_button":
                    style = self._prefix_style("w-full px-2", style)
                style = f'&format!("{{}} {{}}",{style}, if {active} {{"bg-accent"}} else {{"bg-transparent"}})'
            disabled = self.test(props.pop("disabled")) if 'disabled' in props else (
                'true' if action == "AppMsg::__NoAction" else 'false')
            props.pop('key', None)
            props.pop('style_obj', None)
            props.pop('size', None)
            props.pop('aria-pressed', None)
            for ev in ('onfocus', 'onblur'):
                if ev in props:
                    self.action(props.pop(ev))
            label = label or props.pop("text",props.pop("title",("lit","")))
            props.pop("title", None)
            keyboard = 'None'
            focus = props.pop('id', None)
            bindings = []
            for key in list(props):
                if key.startswith("onkeydown.") and key.endswith(".prevent"):
                    bindings.append(f'({quote(key.split(".")[1])}.into(), {self.action(props.pop(key))})')
            if focus:
                keyboard = ('Some(auto_ui_runtime::ui::view::ButtonKeyboard {'
                            f'focus_key:{self.string(focus)}, bindings:vec![{",".join(bindings)}]' + '})')
            if "icon" in props:
                content = f'Some(Box::new(store_icon({self.string(props.pop("icon"))}, "14".into(), "")))'
            elif nodes:
                # A shrink-to-content row collapses a flex child to zero width.
                width = "w-full" if kind == "sidebar_menu_button" else "w-auto"
                content = f'Some(Box::new({self.group(nodes,"row",quote(width + " items-center gap-1"))}))'
            else:
                content = 'None'
            ctx_ev = props.pop('oncontextmenu.prevent', props.pop('oncontextmenu', None))
            on_right = f"Some({self.action(ctx_ev)})" if ctx_ev is not None else "None"
            out = ('View::Button {' + f'label:{self.string(label)}, onclick:{action}, disabled:{disabled}, '
                   + f'content:{content}, style:Style::parse({style}).ok(), on_right_click:{on_right}, keyboard:{keyboard}' + '}')
            if content != 'None':
                out = 'label_button(' + out + ')'
        else:
            raise ValueError(f"unknown control {kind}")
        check(not props, f"unhandled properties on {kind}: {list(props)}")
        return out

    def emit(self):
        p = self.p
        main = self.inline(p.entry, p.views[p.entry,""], {})
        projections = {}
        for (module, name), tokens in p.views.items():
            if name:
                projections[name] = self.inline(module, tokens, {})
        referenced_mods = {p.entry} | set(dict(p.routes).values())
        changed = True
        while changed:
            changed = False
            for m in list(referenced_mods):
                for target in p.package["modules"].get(m, {}).get("imports", {}):
                    if target in p.package["modules"] and target not in referenced_mods:
                        referenced_mods.add(target)
                        changed = True
        expected_widgets = {m for m in p.widgets.values()
                            if p.base_module(m) in referenced_mods or p.package["modules"][p.base_module(m)].get("dependency")}
        fragment_only = {m for m, _, _ in p.fragments.values()} - set(p.widgets.values())
        used_widgets = self.used - fragment_only
        check(used_widgets == expected_widgets, "unresolved Store widget ownership")
        if p.entry in p.design:
            design = Reader(p.design[p.entry])
            design.take("theme")
            design.take(":")
            if design.accept("."):
                dynamic = design.name()
                family = json.loads(p.defaults[dynamic][1][0].text)
            else:
                dynamic = None
                family = json.loads(design.take())
            imports = p.package["modules"][p.entry]["imports"]
            if "themes.themes" in imports:
                check(family in imports["themes.themes"], f"unknown theme {family}")
            design.take("mode")
            design.take(":")
            if design.peek() in ('"dark"', '"light"'):
                static_dark = (design.take() == '"dark"')
                dark = None
                check(not design.peek(), "invalid design")
            else:
                static_dark = None
                for token in ("if", "."):
                    design.take(token)
                dark = design.name()
                for token in ('{','"dark"','}','else','{','"light"','}'):
                    design.take(token)
                check(not design.peek(), "invalid design")
                if dark not in p.fields:
                    cands = [p.name(sm, dark) for sm in p.stores if p.name(sm, dark) in p.fields]
                    if len(cands) == 1:
                        dark = cands[0]
                    else:
                        dark, static_dark = None, True
                if dark is not None:
                    check(p.fields[dark][0] == "bool", "invalid design")
        else:
            dynamic, dark, static_dark, family = None, None, None, "Auto"
        variants, routes = [], []
        for name, types in p.messages.items():
            if not types:
                variants.append(name)
                route = f"self.on(AppMsg::{name});"
            elif len(types) == 1:
                ty = TYPES.get(types[0],"V")
                variants.append(f"{name}({ty})")
                arg = "Some(s.to_string())" if ty == "String" else f"serde_json::from_str::<{ty}>(s).ok()"
                route = (f'let Some(v) = arg.and_then(|s| {arg}) else {{ return false; }}; '
                         f'self.on(AppMsg::{name}(v));')
            else:
                ty = ",".join(TYPES.get(t, "V") for t in types)
                variants.append(f"{name}({ty})")
                args = ",".join(f'v.{i}' for i in range(len(types)))
                route = (f'let Some(v) = arg.and_then(|s| serde_json::from_str::<({ty})>(s).ok()) '
                         f'else {{ return false; }}; self.on(AppMsg::{name}({args}));')
            routes.append(f'"{name}" => {{ {route} true }},')
        named = "\n".join(f"pub fn view_{k}(&self) -> View<AppMsg> {{ {v} }}" for k,v in projections.items())
        fields = {k:t for k,(t,i) in p.fields.items() if not p.defaults[k][0].startswith("back.")}
        inventory = dict(controls=self.controls, inputs=sorted(self.inputs), messages=p.messages,
                         types=p.types, fields=fields, projections=list(projections),
                         widgets=p.widgets, fragments=list(p.fragments), services=p.services,
                         theme=family, theme_field=dynamic, dark_field=dark,
                         sensitive_fields=self.sensitive_fields,
                         inline_inputs={p.name(m, f): h for (m, f), h in p.inline_inputs.items()})
        tick = ''
        timers = [f for f in p.functions
                  if f.handler and f.local_name == "Tick" and (f.module, f.local_name) not in getattr(p, "timers", {})]
        if getattr(p, "timers", None) or timers:
            if "tick" in p.initial:
                variants.append("__TickAll")
                conds = []
                ms_lines = ["let mut best: Option<u32> = None;"]
                for (module, msg), spec in getattr(p, "timers", {}).items():
                    period, cond = spec if isinstance(spec, tuple) else (spec, None)
                    check(p.messages[p.name(module, msg)] == [] and int(period) > 0, "invalid timer")
                    if cond is not None:
                        saved_mod = self.module
                        self.module = module
                        guard = self.test(cond)
                        self.module = saved_mod
                        conds.append(guard)
                        ms_lines.append(f"if {guard} {{ best = Some(best.map_or({int(period)}, |b| b.min({int(period)}))); }}")
                    else:
                        conds.append("true")
                        ms_lines.append(f"best = Some(best.map_or({int(period)}, |b| b.min({int(period)})));")
                if timers:
                    conds.append("true")
                    for t in timers:
                        if p.name(t.module, "interval") in p.fields:
                            iv = f'u32::try_from(integer(&self.model["{p.name(t.module, "interval")}"]).unwrap_or(0)).ok().filter(|v| *v != 0)'
                            ms_lines.append(f"if let Some(v) = {iv} {{ best = Some(best.map_or(v, |b| b.min(v))); }}")
                        else:
                            ms_lines.append("best = Some(best.map_or(100, |b| b.min(100)));")
                ms_lines.append("best")
                any_active = "true" if "true" in conds else (" || ".join(f"({c})" for c in conds) if conds else "false")
                tick = (f"fn tick_msg(&self) -> Option<Self::Msg> {{\n    "
                        + f"if {any_active} {{ Some(AppMsg::__TickAll) }} else {{ None }}\n}}\n"
                        + "fn tick_interval_ms(&self) -> Option<u32> {\n    "
                        + "\n    ".join(ms_lines) + "\n}")
            else:
                msg_arms, ms_arms = [], []
                for (module, msg), spec in getattr(p, "timers", {}).items():
                    period, cond = spec if isinstance(spec, tuple) else (spec, None)
                    check(p.messages[p.name(module, msg)] == [] and int(period) > 0, "invalid timer")
                    mname = p.name(module, msg)
                    if cond is not None:
                        saved_mod = self.module
                        self.module = module
                        guard = self.test(cond)
                        self.module = saved_mod
                        msg_arms.append(f"if {guard} {{ return Some(AppMsg::{mname}); }}")
                        ms_arms.append(f"if {guard} {{ return Some({int(period)}); }}")
                    else:
                        msg_arms.append(f"return Some(AppMsg::{mname});")
                        ms_arms.append(f"return Some({int(period)});")
                if timers:
                    timer, = timers
                    interval = p.name(timer.module, "interval")
                    msg_arms.append(f"Some(AppMsg::{timer.name})")
                    ms_arms.append(f'u32::try_from(integer(&self.model["{interval}"])?).ok().filter(|v| *v != 0)')
                else:
                    if not any(a.startswith("return Some") for a in msg_arms):
                        msg_arms.append("None")
                        ms_arms.append("None")
                tick = (f"fn tick_msg(&self) -> Option<Self::Msg> {{\n    "
                        + "\n    ".join(msg_arms) + "\n}\n"
                        + "fn tick_interval_ms(&self) -> Option<u32> {\n    "
                        + "\n    ".join(ms_arms) + "\n}")
        state, defaults, skip = '', '', ''
        if self.has_no_action and not getattr(p, "routes", []):
            variants.append("__NoAction")
            skip = 'if matches!(msg, AppMsg::__NoAction) { return; }'
        if getattr(p, "routes", []):
            check(self.pages and "/" in dict(p.routes), "missing routing outlet or root page")
            variants += ["__Navigate(String)", "__NoAction"]
            named += "\n" + "\n".join(self.pages.values())
            state += '#[serde(skip)] route: String,\n'
            defaults += ', route: "/".to_owned()'
            skip = 'if matches!(msg, AppMsg::__NoAction) { return; }'
            inventory["routes"] = dict(p.routes)
            inventory["media_pages"] = sorted(self.media_pages)
            if self.media_pages:
                check(not tick, "multiple tick subscriptions on media route")
                mask = " | ".join(f"Some(({quote(name)}, _))" for name in sorted(self.media_pages))
                tick = f'''fn tick_msg(&self) -> Option<Self::Msg> {{ Some(AppMsg::__NoAction) }}
                fn tick_interval_ms(&self) -> Option<u32> {{
                    matches!(resolve_route(&self.route), {mask}).then_some(33)
                }}'''
        elif self.has_video and not tick:
            if "__NoAction" not in variants:
                variants.append("__NoAction")
            skip = 'if matches!(msg, AppMsg::__NoAction) { return; }'
            tick = '''fn tick_msg(&self) -> Option<Self::Msg> { Some(AppMsg::__NoAction) }
                fn tick_interval_ms(&self) -> Option<u32> { Some(33) }'''
        if any("ui.focus(" in "".join(t.text for t in f.tokens) for f in p.functions):
            state += '#[serde(skip)] focus: Option<String>,\n'
            defaults += ', focus: None'
            input_ids = [f'{quote(event)} => format!("auto_input_{{}}_0_false", {value}),'
                         for event, value in self.focus_inputs.items()]
            tick += '''
    fn take_focus_request(&mut self) -> Option<auto_ui_runtime::ui::component::FocusRequest> {
        let key = self.focus.take()?;
        let id = match key.as_str() {
            ''' + "\n".join(input_ids) + '''
            key => key.strip_prefix("[id='")?.strip_suffix("']")?.to_owned(),
        };
        Some(auto_ui_runtime::ui::component::FocusRequest::new(id, Default::default(), 0))
    }'''
        if self.async_reads:
            check(not tick, "async_reads cannot be combined with an existing root timer")
            variants.append("__AsyncPoll")
            state += '#[serde(skip)] pub revision: u64,\n    #[serde(skip)] pub reads: AsyncReads,\n'
            defaults += ', revision: 0, reads: AsyncReads::default()'
            tick = '''fn tick_msg(&self) -> Option<Self::Msg> {
        if self.reads.busy() { Some(AppMsg::__AsyncPoll) } else { None }
    }
    fn tick_interval_ms(&self) -> Option<u32> {
        if self.reads.busy() { Some(8) } else { None }
    }'''
        if state:
            state = "\n    " + state
        if skip:
            skip = "\n        " + skip
        theme_sync = ""
        if dark:
            fam_expr = f'self.model["{dynamic}"].as_str().unwrap()' if dynamic else quote(family)
            theme_sync = f'''
        let family = {fam_expr};
        let dark = self.model["{dark}"].as_bool().unwrap();
        if theme::theme_name() != family || theme::dark_mode() != dark {{
            if let Some(tree) = theme::lookup_theme_tree(family) {{
                let _ = theme::publish_design_candidate(Some(theme::ThemeCandidate::Tree(tree)), Some(dark));
            }}
        }}'''
        elif static_dark is not None:
            fam_expr = f'self.model["{dynamic}"].as_str().unwrap()' if dynamic else quote(family)
            dval = "true" if static_dark else "false"
            theme_sync = f'''
        let family = {fam_expr};
        let dark = {dval};
        if theme::theme_name() != family || theme::dark_mode() != dark {{
            if let Some(tree) = theme::lookup_theme_tree(family) {{
                let _ = theme::publish_design_candidate(Some(theme::ThemeCandidate::Tree(tree)), Some(dark));
            }} else {{
                theme::set_dark_mode(dark);
            }}
        }}'''
        if self.async_reads:
            on_body = f'''        let event = crate::tracing().then(|| msg.clone());
        match self.on_async_msg(msg) {{
            AsyncOutcome::Committed => {{}}
            AsyncOutcome::Pending | AsyncOutcome::Noop => return,
            AsyncOutcome::Failed => {{
                crate::calculation_limit(self);
                return;
            }}
        }}{theme_sync}
        if let Some(accent) = self.model["accent_color"].as_str() {{theme::set_accent_name(accent);}}
        if let Some(event) = event {{crate::record_event(&event,self);}}'''
        else:
            on_body = f'''        let event = crate::tracing().then(|| msg.clone());
        if !self.handle(msg) {{
            crate::calculation_limit(self);
            return;
        }}{theme_sync}
        if let Some(accent) = self.model["accent_color"].as_str() {{theme::set_accent_name(accent);}}
        if let Some(event) = event {{crate::record_event(&event,self);}}'''
        key_map_entries = []
        key_arms = []
        seen_keys = set()
        for binding, kmod, khandler in getattr(p, "key_bindings", []):
            mname = p.name(kmod, khandler)
            if mname not in p.messages or p.messages[mname]:
                continue
            if binding in seen_keys:
                continue
            seen_keys.add(binding)
            key_map_entries.append(f"({quote(binding)}.to_owned(), {quote('.' + khandler)}.to_owned())")
            variants_k = [binding]
            if "+" in binding:
                pfx, tail = binding.rsplit("+", 1)
                if len(tail) == 1 and tail.isalpha():
                    alt = pfx + "+" + (tail.lower() if tail.isupper() else tail.upper())
                    if alt not in seen_keys:
                        variants_k.append(alt)
                        seen_keys.add(alt)
            pats = " | ".join(quote(v) for v in variants_k)
            key_arms.append(f"{pats} => Some(AppMsg::{mname}),")
        key_methods = ""
        if key_map_entries:
            key_methods = (
                f"\n    fn key_bindings(&self) -> std::collections::HashMap<String, String> {{\n"
                f"        std::collections::HashMap::from([{', '.join(key_map_entries)}])\n"
                f"    }}\n"
                f"    fn key_message(&self, key: &str) -> Option<Self::Msg> {{\n"
                f"        match key {{\n            "
                + "\n            ".join(key_arms)
                + "\n            _ => None,\n        }\n    }"
            )
        app = f'''
use auto_ui_runtime::ui::{{Component, View, style::Style}};
pub const SENSITIVE_FIELDS: &[&str] = &[{",".join(quote(f) for f in self.sensitive_fields)}];
pub const SENSITIVE_MESSAGES: &[&str] = &[{",".join(quote(m) for m in self.sensitive_messages)}];
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[allow(non_camel_case_types)]
pub enum AppMsg {{ {",".join(variants)} }}

#[derive(Clone, Debug, serde::Serialize)]
pub struct App {{
    #[serde(flatten)]
    model: V,
    #[serde(skip)]
    db: V,
    #[serde(skip)]
    temporary: bool,
    #[serde(skip)]
    query_cache: std::cell::RefCell<std::collections::HashMap<(&'static str, String), V>>,{state}
}}

fn store_icon(name: String, size:String, style:&str) -> View<AppMsg> {{
    let src = if name.starts_with("iconfile:") || name.starts_with("hicon:") || name.starts_with("lucide:") {{
        name
    }} else {{
        format!("lucide:{{name}}")
    }};
    View::image_styled(src, &format!("{{style}} w-[{{size}}px] h-[{{size}}px]"))
}}

#[allow(dead_code)]
fn svg_escape(out: &mut String, text: &str) {{
    for ch in text.chars() {{
        match ch {{
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }}
    }}
}}

// A content button paints its own child tree, but the native accessibility
// and automation layers use the button label. Reflect visible text into both.
fn label_button(mut button: View<AppMsg>) -> View<AppMsg> {{
    fn collect(view: &View<AppMsg>, out: &mut Vec<String>) {{
        match view {{
            View::Text {{ content, .. }} => out.push(content.clone()),
            View::Row {{ children, .. }} | View::Column {{ children, .. }} => {{
                for child in children {{ collect(child, out); }}
            }}
            _ => {{}}
        }}
    }}
    if let View::Button {{ label, content:Some(tree), .. }} = &mut button {{
        if label.is_empty() {{
            let mut parts = vec![];
            collect(tree, &mut parts);
            *label = parts.join(" ");
        }}
    }}
    button
}}

impl App {{
    pub const THEME:&'static str = {quote(family)};
    pub fn new() -> Self {{
        let mut app = Self{{ model: json!({{}}), db: json!({{}}), temporary: false, query_cache: Default::default(){defaults} }};
        assert!(app.initialize(), "Store initialization failed, local database left unchanged");
        {"app.on(AppMsg::Init);" if "Init" in p.messages else ""}
        app
    }}
    {named}
}}

impl Default for App {{
    fn default() -> Self {{ Self::new() }}
}}

impl Component for App {{
    type Msg = AppMsg;
    {tick}
    fn on(&mut self, msg: Self::Msg) {{
        use auto_ui_runtime::ui::style::theme;{skip}
{on_body}
    }}
    fn dispatch_named(&mut self, name:&str, arg:Option<&str>) -> bool {{
        match name {{
            {chr(10).join(routes)}
            _ => false,
        }}
    }}{key_methods}
    fn state_snapshot(&self) -> std::collections::HashMap<String,auto_ui_runtime::ui::auto_val::Value> {{
        use auto_ui_runtime::ui::auto_val::Value;
        self.model.as_object().unwrap().iter().map(|(key, value)| (key.clone(), match value {{
            V::Bool(b) => Value::Bool(*b),
            V::Number(n) => if let Some(i) = integer(value) {{ Value::Int(i) }} else {{ Value::Float(n.as_f64().unwrap()) }},
            _ => Value::str(&text(value)),
        }})).collect()
    }}
    fn view(&self) -> View<Self::Msg> {{ {main} }}
}}
'''
        return app, inventory
