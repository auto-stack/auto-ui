"""Compile local Store functions to target instructions with value handles.

No business-specific functions are installed in the host. A widget instance, the
Store and the embedded service each have their own name space. A service module
can refer to its sibling's exported records without making a value cycle.
"""
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path
import json
import re
import sys

from aace_store_package import Reader, declarations, check, decode_string, lex

# Standalone Store analysis does not always go through the desktop CLI.
_LANG_SCRIPTS = str(Path(__file__).resolve().parents[2] / "auto-lang/scripts")
if _LANG_SCRIPTS not in sys.path:
    sys.path.append(_LANG_SCRIPTS)

PRECEDENCE = {"??": 1, "||": 2, "&&": 3, "==": 4, "!=": 4, "<": 5, ">": 5, "<=": 5, ">=": 5,
              "+": 6, "-": 6, "*": 7, "/": 7, "%": 7}
BINARY = {name: index for index, name in enumerate(
    ("||", "&&", "==", "!=", "<", ">", "<=", ">=", "+", "-", "*", "/", "%"), 20)}


def params(tokens):
    r, result = Reader(tokens), []
    while r.peek():
        r.accept("mut")
        key = r.name()
        r.accept(":")
        ty = "Val" if r.peek() in ("", ",") else r.typename()
        result.append((key, ty))
        r.accept(",")
    return result


def expression(r, types, floor=1):
    token = r.take()
    if token.startswith('f"'):
        node = ("format", decode_string(token[1:]))
    elif token.startswith('`'):
        node = ("format", token[1:-1])
    elif token == "if":
        condition = expression(r, types)
        r.take("{")
        yes = expression(r, types)
        r.take("}")
        r.take("else")
        if r.accept("{"):
            no = expression(r, types)
            r.take("}")
        else:
            check(r.peek() == "if", "expected an else branch")
            no = expression(r, types)
        node = ("choice", condition, yes, no)
    elif token == "(":
        node = expression(r, types)
        r.take(")")
    elif token in ("!", "-"):
        node = ("unary", token, expression(r, types, 8))
    elif token in ("true", "false") or token.isdecimal() or re.fullmatch(r"\d+\.\d+", token):
        node = ("lit", json.loads(token))
    elif re.fullmatch(r"0[xX][0-9a-fA-F]+", token):
        node = ("lit", int(token, 16))
    elif token.startswith('"'):
        node = ("lit", decode_string(token))
    elif token in ("None", "null", "nil"):
        node = ("lit", None)
    elif token == "[":
        node = ("list", arguments(r, types, "]"))
    elif token == "{" or (token in types and r.accept("{")):
        fields = {}
        while not r.accept("}"):
            key = r.name()
            check(key not in fields, f"duplicate record member {key}")
            r.take(":")
            fields[key] = expression(r, types)
            r.accept(",")
        if token in types:
            check(fields.keys() == types[token].keys(), f"missing or extra fields constructing {token}")
        node = ("object", fields)
    elif token == "List" and r.accept("<"):
        r.typename()
        for part in (">", ".", "new", "("):
            r.take(part)
        node = expression(r, types)
        r.take(")")
    elif token == ".":
        node = ("emit", json.loads(r.take())) if r.peek().startswith('"') else ("model", r.name())
    else:
        node = ("id", token)
    while r.peek() and not r.tokens[r.at].newline:
        if r.accept("["):
            node = ("index", node, expression(r, types))
            r.take("]")
        elif r.accept("("):
            node = ("call", node, arguments(r, types, ")"))
        elif r.accept("."):
            name = r.name()
            if name != "wait":
                node = ("member", node, name)
        elif r.peek() == "as" and floor <= 8:
            r.take("as")
            node = ("cast", r.typename(), node)
        elif PRECEDENCE.get(r.peek(), 0) >= floor:
            op = r.take()
            node = ("binary", op, node, expression(r, types, PRECEDENCE[op]+1))
        else:
            break
    return node


def arguments(r, types, end):
    args = []
    while not r.accept(end):
        args.append(expression(r, types))
        if r.peek() != end:
            r.take(",")
    return args


@dataclass
class Function:
    module: str
    name: str
    params: list
    result: str
    body: object
    symbol: str
    handler: bool
    tokens: list
    local_name: str


def api(op, *args):
    return f"ahost({op}, " + ", ".join(map(str, (*args, *([0]*(3-len(args)))))) + ")"


class Program:
    unit_limit = 16500

    def __init__(self, package):
        self.package = package
        self.timers = {}
        self.inline_inputs, self.event_types, self.streams, self.unhandled = {}, {}, {}, {}
        self.routes = list(package.get("routes", {}).items())
        self.entry = package["entry_module"]
        self.store = package["store"]["module"]
        self.stores = {}
        self.store_by_name = {}
        self.store_name = None
        self.functions, self.names, self.messages = [], {}, {}
        self.types, self.module_types, self.fields, self.defaults = {}, {}, {}, {}
        self.views, self.widgets, self.recipes, self.fragments = {}, {}, {}, {}
        self.callbacks, self.services, self.design, self.constants = {}, {}, {}, []
        self.file_bindings, self.storage_bindings, self.key_bindings = {}, [], []
        self.widget_context_bindings = []
        self.initial = {}
        self.input_fields, self.computed, self.outputs, self.props, self.watches = {}, {}, {}, {}, {}
        self.web_components = set()
        self.actions = {}
        self.toolbar_items = []
        self.fragment_defaults = {}
        self.symbols = {}
        self.scope_module = {}
        self.extern_fns = {}
        for module in package["order"]:
            item = package["modules"][module]
            data = Path(item["path"]).read_bytes()
            check(sha256(data).hexdigest() == item["sha256"], f"module changed: {module}")
            widget_count = 0
            for decl, args, body in declarations(data):
                key, kind = decl["name"], decl["kind"]
                if kind == 'type':
                    members = dict(params(body))
                    self.module_types[module, key] = members
                    self.types.setdefault(key, members)
                elif kind == 'var':
                    self.field(module, key, decl["result"], body)
                elif kind == 'tag':
                    self.event_types[key] = body
                elif kind == 'fn':
                    if (decl["result"] or "").startswith("Stream<"):
                        # A stream endpoint is a subscription declaration, not a
                        # scalar request. Reject calls through the local binder.
                        check([t.text for t in body] == ["return","bus",".","subscribe","(",")"],
                              f"unknown stream source {key}")
                        self.streams[module, key] = decl["result"]
                        continue
                    fn = self.add(module, key, params(args), decl['result'], body, False)
                    if decl.get("extern"):
                        sidecar = module.split(".", 1)[1] if module.startswith("back.") else module
                        check(sidecar in package.get("rust_sidecars", {}),
                              f"extern fn {module}.{key} has no matching rust_sidecar")
                        self.extern_fns[fn.symbol] = (sidecar, key, fn.params, fn.result)
                elif kind in ('widget', 'store'):
                    scope = module
                    if kind == 'store':
                        self.store_name = key
                        self.stores[module] = key
                        self.store_by_name[key] = module
                    if kind == 'widget':
                        if (item.get("dependency") or args) and self._is_stateless_widget(body):
                            r_view = Reader(body)
                            vblock = None
                            while r_view.peek():
                                sk = r_view.name()
                                if sk in ("view", "msg") and r_view.peek() != "{":
                                    r_view.name()
                                blk = r_view.block()
                                if sk == "view":
                                    vblock = blk
                            plist, pdefs = self._prop_params(args)
                            self.fragments[key] = (module, plist, vblock)
                            self.fragment_defaults[key] = pdefs
                            continue
                        if widget_count > 0:
                            scope = f"{module}__{key}"
                            self.scope_module[scope] = module
                        widget_count += 1
                        self.widgets[key] = scope
                        if item.get("dependency"):
                            self.widget_props(scope, args)
                        else:
                            self.callbacks[scope] = dict(params(args))
                    self.component(scope, body, is_store=(kind == 'store'))
                elif kind == 'style':
                    self.recipes[module, key] = body
                elif kind == 'view':
                    self.fragments[key] = (module, params(args), body)
                elif kind == 'use_web':
                    self.web_components.add(key)
                elif kind == 'use_web_fn':
                    if not hasattr(self, "web_fns"):
                        self.web_fns = set()
                    self.web_fns.add(key)
                else:
                    check(kind in ('use', 'design'), f"unexpected Store declaration {kind}")
        self.wire_callbacks()
        self.bind_inputs()
        for _, callback in self.services.items():
            for ty in self.messages.get(callback, []):
                for name in (ty, *(v.lstrip("?[]") for v in self.types.get(ty, {}).values())):
                    back_def = self.module_types.get(("back.api", name))
                    if back_def is None:
                        continue
                    for (mod, mname), members in self.module_types.items():
                        if not mod.startswith("back.") and mname == name:
                            check(back_def == members, f"inconsistent record layout {name}")
        for kind in ("model", "database"):
            self.initial[kind] = self.add(self.entry, "__init_" + kind, [], None, [], False)
        if self.input_fields:
            self.initial["inputs"] = self.add(self.entry, "__sync_props", [], None, [], False)
        extra_ticks = [f for f in self.functions
                       if f.handler and f.local_name == "Tick" and (f.module, f.local_name) not in self.timers]
        if len(extra_ticks) + len(self.timers) > 1:
            self.initial["tick"] = self.add(self.entry, "__tick_all", [], None, [], False)
        self.units = [Lower(self, f).emit() for f in self.functions]
        self.floats, self.strings = {}, {}

    @staticmethod
    def _is_stateless_widget(body):
        r = Reader(body)
        seen = []
        while r.peek():
            key = r.name()
            if key in ("view", "msg") and r.peek() != "{":
                r.name()
            r.block()
            seen.append(key)
        return seen == ["view"] or (len(seen) == 2 and set(seen) == {"msg", "view"})

    def _prop_params(self, args):
        r = Reader(args)
        out = []
        defaults = {}
        while r.peek():
            name = r.name()
            r.take(":")
            ty = r.typename()
            if r.accept("="):
                start = r.at
                defaults[name] = expression(r, self.types)
            out.append((name, ty))
            r.accept(",")
        return out, defaults

    def base_module(self, module):
        return self.scope_module.get(module, module)

    def types_for(self, module):
        base = self.base_module(module)
        result = dict(self.types)
        imports = self.package["modules"].get(base, {}).get("imports", {})
        for origin, names in imports.items():
            resolved = origin.split(".", 1)[1] if "." in origin and origin not in self.package["modules"] else origin
            for name in names:
                if (resolved, name) in self.module_types:
                    result[name] = self.module_types[resolved, name]
                elif (origin, name) in self.module_types:
                    result[name] = self.module_types[origin, name]
        for (mod, name), members in self.module_types.items():
            if mod in (module, base):
                result[name] = members
        return result

    def widget_props(self, module, args):
        r = Reader(args)
        fields = {}
        self.props[module] = fields
        self.callbacks[module] = {}
        while r.peek():
            name = r.name()
            r.take(":")
            ty = r.typename()
            if ty == "msg":
                self.callbacks[module][name] = "msg"
                r.accept(",")
                continue
            if r.accept("="):
                start = r.at
                expression(r, self.types_for(module))
                default_tokens = r.tokens[start:r.at]
            else:
                default_src = {"str": '""', "Str": '""', "bool": "false", "int": "0", "float": "0.0",
                               "List": "[]", "Object": "{}"}.get(ty, "[]" if ty.startswith("[]") else "null")
                default_tokens = lex(default_src.encode())
            self.field(module, name, ty, default_tokens)
            fields[name] = ty
            r.accept(",")

    @staticmethod
    def _matches_widget_tag(body, i, key):
        if body[i].text == key and i + 1 < len(body) and body[i+1].text in ("(", "{"):
            return i + 1
        parts = [body[i].text]
        j = i + 1
        while j + 1 < len(body) and body[j].text == "-":
            parts.append(body[j + 1].text)
            j += 2
        if len(parts) >= 2 and j < len(body) and body[j].text in ("(", "{"):
            if "".join(p.capitalize() for p in parts) == key:
                return j
        return None

    @staticmethod
    def _subst_id(node, replacements):
        if not isinstance(node, tuple) or not node:
            return node
        if node[0] == "id" and node[1] in replacements:
            return replacements[node[1]]
        return tuple(
            [Program._subst_id(x, replacements) for x in v] if isinstance(v, list)
            else {k: Program._subst_id(val, replacements) for k, val in v.items()} if isinstance(v, dict)
            else Program._subst_id(v, replacements)
            for v in node
        )

    def _find_widget_owners(self, key, include_named=False):
        owners = []
        for (parent, view_name), body in self.views.items():
            if view_name and not include_named:
                continue
            types = self.types_for(parent)
            # Track enclosing `for <var> in <iter> { ... }` and `if <cond> { ... }` scopes by brace depth.
            depth = 0
            loop_scopes = []
            cond_scopes = []
            else_chain = {}
            i = 0
            while i < len(body):
                tok = body[i].text
                if tok == "for" and i + 3 < len(body) and body[i + 2].text == "in":
                    var_name = body[i + 1].text
                    r_iter = Reader(body[i + 3:])
                    iter_expr = expression(r_iter, types)
                    j = i + 3 + r_iter.at
                    while j < len(body) and body[j].text != "{":
                        j += 1
                    if j < len(body):
                        loop_scopes.append((depth + 1, var_name, iter_expr))
                elif tok == "if" and (i == 0 or body[i - 1].text != "else"):
                    r_cond = Reader(body[i + 1:])
                    cond_expr = expression(r_cond, types)
                    j = i + 1 + r_cond.at
                    if j < len(body) and body[j].text == "{":
                        cond_scopes.append((depth + 1, cond_expr))
                        else_chain[depth + 1] = cond_expr
                elif tok == "{":
                    depth += 1
                elif tok == "}":
                    closed_cond = else_chain.pop(depth, None)
                    loop_scopes = [s for s in loop_scopes if s[0] < depth]
                    cond_scopes = [s for s in cond_scopes if s[0] < depth]
                    if closed_cond is not None and i + 1 < len(body) and body[i + 1].text == "else":
                        neg = ("unary", "!", closed_cond)
                        if i + 2 < len(body) and body[i + 2].text == "{":
                            cond_scopes.append((depth, neg))
                        elif i + 2 < len(body) and body[i + 2].text == "if":
                            r_cond = Reader(body[i + 3:])
                            cond_expr = expression(r_cond, types)
                            j = i + 3 + r_cond.at
                            if j < len(body) and body[j].text == "{":
                                cond_scopes.append((depth, ("binary", "&&", neg, cond_expr)))
                                else_chain[depth] = ("binary", "||", closed_cond, cond_expr)
                    depth -= 1
                paren = self._matches_widget_tag(body, i, key)
                if paren is not None:
                    env = {}
                    for _, vname, iexpr in loop_scopes:
                        env[vname] = ("choice",
                                      ("binary", ">", ("call", ("member", iexpr, "len"), []), ("lit", 0)),
                                      ("index", iexpr, ("lit", 0)),
                                      ("lit", ""))
                    mounted = None
                    for _, cexpr in cond_scopes:
                        mounted = cexpr if mounted is None else ("binary", "&&", mounted, cexpr)
                    preader = Reader(body[paren:])
                    pblock = preader.block(preader.peek())
                    slot_names = []
                    if preader.peek() == "{":
                        sbody = preader.block()
                        si = 0
                        while si + 2 < len(sbody):
                            if sbody[si].text == "slot" and sbody[si + 1].text == "(":
                                sr = Reader(sbody[si + 1:])
                                sp = Reader(sr.block("("))
                                while sp.peek():
                                    sk = sp.name()
                                    sp.take(":")
                                    sv = expression(sp, types)
                                    if sk == "name" and sv[0] == "lit" and isinstance(sv[1], str):
                                        slot_names.append(sv[1])
                                    sp.accept(",")
                            si += 1
                    owners.append((parent, Reader(pblock), env, mounted, slot_names))
                i += 1
        return owners

    def wire_props(self, key, module):
        owners = self._find_widget_owners(key, include_named=False)
        if not owners:
            owners = self._find_widget_owners(key, include_named=True)
        if not owners:
            # A dependency widget instantiated only inside a stateless fragment
            # (e.g. Thumbnail -> ThumbnailContent inside a loop) is inlined per item.
            frag_hit = any(
                self._matches_widget_tag(tokens, i, key) is not None
                for _, _, tokens in self.fragments.values()
                for i in range(len(tokens))
            )
            if frag_hit and (module, "") in self.views:
                plist = list(self.props[module].items())
                for ck, cv in self.callbacks.get(module, {}).items():
                    if cv == "msg":
                        plist.append((ck, "msg"))
                pdefs = {}
                for fkey, (fmod, ftoks) in list(self.defaults.items()):
                    if fmod == module:
                        local = fkey.removeprefix(module + "_")
                        pdefs[local] = expression(Reader(ftoks), self.types_for(module))
                self.fragments[key] = (module, plist, self.views[module, ""])
                self.fragment_defaults[key] = pdefs
                del self.widgets[key]
                del self.props[module]
                return
            del self.widgets[key]
            self.props.pop(module, None)
            self.callbacks.pop(module, None)
            return
        outputs = self.outputs[module]
        if len(owners) == 1:
            parent, r, env, mounted, slot_names = owners[0]
            if slot_names and self.name(module, "__supplied_slot_names") in self.defaults:
                self.defaults[self.name(module, "__supplied_slot_names")] = (
                    module, lex(json.dumps(json.dumps(slot_names)).encode())
                )
            while r.peek():
                name = r.name()
                r.take(":")
                expr = expression(r, self.types_for(parent))
                if env:
                    expr = self._subst_id(expr, env)
                if name == "key":
                    pass
                elif name in self.props[module]:
                    if name == "open" and mounted is not None:
                        expr = ("binary", "&&", mounted, expr)
                    self.input_fields[self.name(module, name)] = (parent, expr)
                elif name in self.callbacks.get(module, {}) and self.callbacks[module][name] == "msg":
                    target = expr
                    if (expr[0] == "call" and expr[1][0] == "model"
                            and len(expr[2]) == 1 and expr[2][0] in (("id", "$event"), ("id", "$0"))):
                        target = expr[1]
                    check(target[0] == "model", f"unknown callback target on {key}: {name}")
                    self.callbacks[module][name] = self.names[parent, target[1]]
                else:
                    target = expr
                    if (expr[0] == "call" and expr[1][0] == "model"
                            and len(expr[2]) == 1 and expr[2][0] in (("id", "$event"), ("id", "$0"))):
                        target = expr[1]
                    event_key = name[2:].lstrip("_") if name.startswith("on") else ""
                    check(name.startswith("on") and event_key in outputs and target[0] == "model",
                          f"unknown property on {key}: {name}")
                    fn = self.names[parent, target[1]]
                    check(len(outputs[event_key]) == len(fn.params)
                          and all(a == b or b == "Val" for a, (_, b) in zip(outputs[event_key], fn.params)),
                          f"wrong event type {name}")
                    outputs[event_key] = fn
                r.accept(",")
        else:
            prop_branches = {name: [] for name in self.props[module]}
            event_branches = {ekey: [] for ekey in outputs}
            cb_branches = {cname: [] for cname in self.callbacks.get(module, {})}
            for parent, r, env, mounted, _slot_names in owners:
                while r.peek():
                    name = r.name()
                    r.take(":")
                    expr = expression(r, self.types_for(parent))
                    if env:
                        expr = self._subst_id(expr, env)
                    if name == "key":
                        pass
                    elif name in self.props[module]:
                        if name == "open" and mounted is not None:
                            expr = ("binary", "&&", mounted, expr)
                        prop_branches[name].append((parent, mounted, expr))
                    elif name in cb_branches:
                        target = expr
                        if (expr[0] == "call" and expr[1][0] == "model"
                                and len(expr[2]) == 1 and expr[2][0] in (("id", "$event"), ("id", "$0"))):
                            target = expr[1]
                        check(target[0] == "model", f"unknown callback target on {key}: {name}")
                        cb_branches[name].append((parent, mounted, self.names[parent, target[1]]))
                    else:
                        target = expr
                        if (expr[0] == "call" and expr[1][0] == "model"
                                and len(expr[2]) == 1 and expr[2][0] in (("id", "$event"), ("id", "$0"))):
                            target = expr[1]
                        event_key = name[2:].lstrip("_") if name.startswith("on") else ""
                        check(name.startswith("on") and event_key in outputs and target[0] == "model",
                              f"unknown property on {key}: {name}")
                        fn = self.names[parent, target[1]]
                        expected_types = outputs[event_key]
                        check(len(expected_types) == len(fn.params)
                              and all(a == b or b == "Val" for a, (_, b) in zip(expected_types, fn.params)),
                              f"wrong event type {name}")
                        event_branches[event_key].append((parent, mounted, fn))
                    r.accept(",")
            for name, branches in prop_branches.items():
                if branches:
                    fkey = self.name(module, name)
                    dmod, dtoks = self.defaults[fkey]
                    dexpr = expression(Reader(dtoks), self.types_for(dmod))
                    self.input_fields[fkey] = ("multi", branches, (dmod, dexpr))
            for event_key, branches in event_branches.items():
                if branches:
                    outputs[event_key] = ("multi", branches)
            for cname, branches in cb_branches.items():
                if branches:
                    uniq = {fn.symbol: fn for _, _, fn in branches}
                    self.callbacks[module][cname] = next(iter(uniq.values())) if len(uniq) == 1 else ("multi", branches)
                else:
                    self.callbacks[module].pop(cname, None)
        # Unbound widget outputs still have their emit argument counts checked
        # during lowering and execute as checked no-ops at runtime.

    def wire_callbacks(self):
        for key, module in list(self.widgets.items()):
            if module in self.props or self.outputs.get(module):
                self.props.setdefault(module, {})
                self.wire_props(key, module)
                continue
            required = self.callbacks[module]
            if not required:
                continue
            found_site = None
            search_views = [(self.entry, self.views[self.entry, ""])] + [
                (m, toks) for (m, vname), toks in self.views.items()
                if not vname and m != self.entry and m != module
            ]
            for owner_mod, toks in search_views:
                r = Reader(toks)
                while r.peek() and not (r.peek() == key and r.peek(1) in ("(", "{")):
                    r.take()
                if r.peek() == key:
                    r.take(key)
                    found_site = (owner_mod, Reader(r.block(r.peek())))
                    break
            if found_site is None:
                self.callbacks[module] = {}
                del self.widgets[key]
                continue
            owner_mod, props = found_site
            resolved = {}
            while props.peek():
                name = props.name()
                props.take(":")
                if name == "key":
                    expression(props, self.types_for(owner_mod))
                    props.accept(',')
                    continue
                check(name in required and name not in resolved, f"unexpected property {key}.{name}")
                if required[name] == "msg":
                    props.take(".")
                    callback = props.name()
                    check((owner_mod, callback) in self.names, f"unknown parent callback {callback}")
                    resolved[name] = callback if owner_mod == self.entry else (owner_mod, callback)
                else:
                    ty = required[name]
                    default = {"str": '""', "bool": "false", "int": "0"}.get(ty)
                    if ty.startswith("[]") or ty == "List":
                        default = "[]"
                    check(default is not None, f"unsupported property type {ty}")
                    self.field(module, name, ty, lex(default.encode()))
                    pexpr = expression(props, self.types_for(owner_mod))
                    def _uses_free_id(nd):
                        if not isinstance(nd, tuple) or not nd:
                            return False
                        if nd[0] == "id":
                            ident = nd[1]
                            return (ident not in ("store", "true", "false")
                                    and ident not in self.store_by_name
                                    and self.name(owner_mod, ident) not in self.fields
                                    and (owner_mod, ident) not in self.names)
                        if nd[0] == "member":
                            return _uses_free_id(nd[1])
                        return any(_uses_free_id(c) for c in nd[1:])
                    if not _uses_free_id(pexpr):
                        self.input_fields[self.name(module, name)] = (owner_mod, pexpr)
                    resolved[name] = None
                props.accept(',')
            check(required.keys() == resolved.keys(), f"incorrect callback list for {key}")
            self.callbacks[module] = {k: v for k, v in resolved.items() if v}
        # Order input prop sync top-down so parent widgets receive updated
        # inputs before nested child widgets (e.g. App -> MediaPlayer -> TransportControls).
        if self.input_fields:
            owner_of = {field: self.defaults[field][0] for field in self.input_fields}
            ordered = {}
            placed = {self.entry}
            remaining = list(self.input_fields.items())
            while remaining:
                progressed = False
                next_rem = []
                for field, spec in remaining:
                    parents = [p for p, _, _ in spec[1]] if spec[0] == "multi" else [spec[0]]
                    if all(p in placed for p in parents):
                        ordered[field] = spec
                        placed.add(owner_of[field])
                        progressed = True
                    else:
                        next_rem.append((field, spec))
                if not progressed:
                    for field, item in next_rem:
                        ordered[field] = item
                    break
                remaining = next_rem
            self.input_fields = ordered

    def bind_inputs(self):
        """Bind an input value before executing its original zero-arg callback."""
        for (module, _), tokens in self.views.items():
            for i, t in enumerate(tokens[:-1]):
                if t.text not in ("input", "textarea") or tokens[i+1].text != "{":
                    continue
                props = Reader(tokens[i+1:]).block()
                indices = {p.text:j + 2 for j,p in enumerate(props[:-2])
                           if props[j+1].text == ":" and p.text in ("value", "oninput")}
                if set(indices) != {"value", "oninput"}:
                    continue
                value = expression(Reader(props[indices["value"]:]), self.types_for(module))
                if value[0] != "model":
                    continue
                field = value[1]
                action = Reader(props[indices["oninput"]:])
                if action.accept("("):
                    action.take(")")
                    action.take("=>")
                    body = action.block()
                elif action.accept("."):
                    name = action.name()
                    if self.names[module, name].params:
                        continue
                    body = lex(f".{name}()".encode())
                else:
                    continue
                check(self.fields[self.name(module, field)][0] == "str", "input field must be str")
                fn = self.add(module, "Input_" + field, [("text_value", "str")], None,
                              body, True)
                self.messages[fn.name] = ["str"]
                self.inline_inputs[module, field] = fn.name

    def imported_stores(self, module):
        base = self.base_module(module)
        imports = self.package["modules"].get(base, {}).get("imports", {})
        found = [m for m in imports if m in self.stores]
        if "store" in imports and self.store not in found:
            found.append(self.store)
        return found or list(self.stores)

    def resolve_store_field(self, module, field_name):
        candidates = []
        for mod in self.imported_stores(module):
            full = self.name(mod, field_name)
            if full in self.fields:
                candidates.append(full)
        check(len(candidates) == 1, f"ambiguous or unknown store field {module}.{field_name}: {candidates}")
        return candidates[0]

    def resolve_store_call(self, module, owner_name, key):
        if owner_name in self.store_by_name:
            return self.store_by_name[owner_name]
        candidates = [mod for mod in self.imported_stores(module) if (mod, key) in self.names]
        if not candidates:
            candidates = [mod for mod in self.stores if (mod, key) in self.names]
        check(len(candidates) == 1, f"ambiguous or unknown store handler {module}.{owner_name}.{key}: {candidates}")
        return candidates[0]

    def name(self, module, local):
        if module == self.entry:
            return local
        return module.replace(".", "_") + "_" + local

    def field(self, module, key, ty, tokens):
        name = self.name(module, key)
        check(name not in self.fields, f"duplicate field {name}")
        self.fields[name] = (ty, str(len(self.fields)))
        self.defaults[name] = (module, tokens)

    def component(self, module, body, is_store=False):
        r = Reader(body)
        blocks = {}
        uses = []
        while r.peek():
            key = r.name()
            if key == 'view':
                name = "" if r.peek() == "{" else r.name()
                self.views[module, name] = r.block()
            elif key == 'use':
                uses.append(r.block())
            else:
                check(key in ('model','on','msg','design','bind','computed','timer','routes','style','watch','actions') and key not in blocks,
                      f"unsupported or duplicate component member {key}")
                if key == 'msg' and r.peek() != '{':
                    r.name()
                blocks[key] = r.block()
        if 'actions' in blocks:
            ar = Reader(blocks['actions'])
            while ar.peek():
                ak = ar.name()
                if ak == 'action':
                    pr = Reader(ar.block('('))
                    spec = {}
                    while pr.peek():
                        pk = pr.name()
                        pr.take(':')
                        spec[pk] = expression(pr, self.types_for(module))
                        pr.accept(',')
                    aid = spec.get('id', ('lit', ''))[1]
                    if aid:
                        self.actions[aid] = (module, spec)
                elif ak == 'toolbar':
                    tr = Reader(ar.block())
                    while tr.peek():
                        tk = tr.name()
                        if tk == 'sep':
                            self.toolbar_items.append(('sep', None))
                        elif tk == 'item':
                            ir = Reader(tr.block('('))
                            spec = {}
                            while ir.peek():
                                ik = ir.name()
                                ir.take(':')
                                spec[ik] = expression(ir, self.types_for(module))
                                ir.accept(',')
                            if 'action' in spec and spec['action'][0] == 'lit':
                                self.toolbar_items.append(('action', spec['action'][1]))
                else:
                    if ar.peek() == '(':
                        ar.block('(')
                    if ar.peek() == '{':
                        ar.block()
        for use_block in uses:
            s = Reader(use_block)
            s.take('package')
            s.take(':')
            alias = s.name()
            s.take('from')
            path = (Path(self.package["modules"][self.base_module(module)]["path"]).parent / json.loads(s.take())).resolve()
            if alias in self.package["dependencies"]:
                check(path == Path(self.package["dependencies"][alias]["root"]),
                      f"component dependency path mismatch {alias}")
            else:
                check((path / "package.at").is_file(), f"unknown component dependency {alias}")
        if 'timer' in blocks:
            t = Reader(blocks["timer"])
            while t.peek():
                key = t.name()
                args = Reader(t.block("("))
                args.take("every_ms")
                args.take(":")
                ms = args.take()
                check(ms.isdecimal() and 0 < int(ms) <= 2**31-1, "invalid timer duration")
                cond = None
                if args.accept(",") and args.accept("when"):
                    args.take(":")
                    cond = expression(args, self.types_for(module))
                check(not args.peek(), f"unexpected timer options in {module}.{key}")
                self.timers[module, key] = (int(ms), cond) if cond is not None else int(ms)
                t.accept(",")
        if 'design' in blocks:
            self.design[module] = blocks["design"]
        if 'bind' in blocks:
            s = Reader(blocks["bind"])
            while s.peek():
                binding = json.loads(s.take())
                s.take("->")
                s.take(".")
                handler = s.name()
                if binding.startswith("service:"):
                    self.services[binding.split(":", 1)[1]] = handler
                elif binding in ("file:list", "file:root", "file:mutate", "file:open"):
                    self.file_bindings[binding] = (module, handler)
                elif binding.startswith("storage:"):
                    parts = binding.split(":", 2)
                    check(len(parts) == 3, f"invalid storage binding {binding}")
                    self.storage_bindings.append((parts[1], parts[2], module, handler))
                elif binding == "widget:context":
                    self.widget_context_bindings.append((module, handler))
                elif binding.startswith("widget:"):
                    pass
                else:
                    self.key_bindings.append((binding, module, handler))
                s.accept(",")
        s = Reader(blocks.get('model', []))
        while s.peek():
            s.accept("var")
            name = s.name()
            if s.peek() == "=":
                nxt = s.peek(1)
                if nxt == "[":
                    ty = "List"
                elif nxt == "{":
                    ty = "Object"
                elif nxt in ("null", "None", "nil"):
                    ty = "?Object"
                elif nxt in ("true", "false"):
                    ty = "bool"
                elif nxt.startswith('"'):
                    ty = "str"
                elif re.fullmatch(r"\d+\.\d+", nxt):
                    ty = "float"
                elif nxt.isdecimal():
                    ty = "int"
                else:
                    ty = None
                check(ty, f"missing type for {name}")
            else:
                ty = s.typename()
            s.take("=")
            self.field(module, name, ty, s.line())
        s = Reader(blocks.get('computed', []))
        while s.peek():
            name = s.name()
            s.take('=>')
            expr_tokens = list(s.line())
            while s.peek() and (expr_tokens[-1].text in ("&&", "||", "+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "??")
                                or s.peek() == "else"):
                expr_tokens.extend(s.line())
            self.computed[module, name] = expr_tokens
        s = Reader(blocks.get('msg', []))
        self.outputs[module] = {}
        declared = {}
        has_msg = 'msg' in blocks
        while s.peek():
            emitted = s.peek().startswith('"')
            name = json.loads(s.take()) if emitted else s.name()
            types = []
            if s.accept("("):
                while not s.accept(")"):
                    types.append(s.typename())
                    s.accept(",")
            check(name not in declared, f"duplicate message {name}")
            if emitted:
                self.outputs[module][name] = types
            else:
                declared[name] = types
            s.accept(",")
        s = Reader(blocks.get("on", []))
        while s.peek():
            s.take(".")
            name = s.name()
            expected = declared.pop(name, None) if has_msg else None
            args = []
            if s.accept("("):
                while not s.accept(")"):
                    arg = s.name()
                    if expected is not None:
                        check(len(args) < len(expected), f"too many params for {name}")
                        ty = expected[len(args)]
                        if s.peek() not in (",", ")"):
                            check(ty == s.typename(), f"mismatched argument for {name}")
                    else:
                        s.accept(":")
                        ty = "Val" if s.peek() in (",", ")") else s.typename()
                    args.append((arg, ty))
                    s.accept(",")
            if expected is not None:
                if len(args) == 0 and len(expected) > 0:
                    expected = []
                else:
                    check(len(args) == len(expected), f"missing argument for {name}")
            else:
                expected = [ty for _, ty in args]
            s.take("->")
            if (module, name) in self.names and self.names[module, name].handler:
                fn = self.names[module, name]
                fn.tokens = s.block()
                continue
            fn = self.add(module, name, args, None, s.block(), True)
            if module not in self.stores:
                self.messages[fn.name] = expected
        if has_msg and declared and module not in self.stores:
            cbs = self.callbacks.get(module, {})
            for mname, mtypes in list(declared.items()):
                cb_name = "on_" + re.sub(r'(?<!^)(?=[A-Z])', '_', mname).lower()
                if cbs.get(cb_name) == "msg":
                    fparams = [(f"_a{i}", ty) for i, ty in enumerate(mtypes)]
                    fbody = lex(f"{cb_name}({', '.join(f'_a{i}' for i in range(len(mtypes)))})".encode())
                    fn = self.add(module, mname, fparams, None, fbody, True)
                    fn._auto_fwd = True
                    self.messages[fn.name] = list(mtypes)
                    del declared[mname]
        if 'watch' in blocks:
            w = Reader(blocks["watch"])
            entries = []
            while w.peek():
                watched = []
                while True:
                    w.take(".")
                    watched.append(w.name())
                    if not w.accept(","):
                        break
                w.take("->")
                fn = self.add(module, f"__watch_{len(entries)}", [], None, w.block(), False)
                entries.append((watched, fn))
                w.accept(",")
            self.watches[module] = entries
        if declared:
            # A component or store may retain a declared but unreachable message.
            # It gets no callable ABI entry; view references are checked by Layout.
            self.unhandled[module] = declared

    def add(self, module, key, args, ty, body, handler):
        check((module, key) not in self.names, f"duplicate function {module}.{key}")
        start, end = (body[0].start, body[-1].end) if body else (0, 0)
        if not handler and ty is None and any(t.text == "return" for t in body):
            ty = "Val"
        from types import SimpleNamespace
        fn = Function(module, self.name(module, key), args, ty or "unit",
                      SimpleNamespace(start=start, end=end), f"au{len(self.functions)}",
                      handler, body, key)
        self.names[module, key] = fn
        self.functions.append(fn)
        return fn

    def literal(self, value):
        if value is None:
            return '0'
        key = json.dumps(value, ensure_ascii=False)
        if key not in self.constants:
            self.constants.append(key)
        return api(1, self.constants.index(key))

    @staticmethod
    def bindings(program, groups, backend, sources):
        from aace_store_compile import bindings
        return bindings(program, groups, backend)


class Lower:
    """AACE owns control flow and all calls. Handles live for one dispatch only."""

    def __init__(self, program, fn):
        self.p = program
        self.f = fn
        self.module = fn.module
        self.locals = {key: f"x{i}" for i, (key, _) in enumerate(fn.params)}
        self.local_types = {key: ty for key, ty in fn.params}
        self.next = 0
        self.try_depth = 0
        self.loop_try_depths = []
        self.lines = []
        self.line = self.lines.append

    def temp(self, value):
        self.next += 1
        name = f"v{self.next}"
        self.line(f"var {name} int = {value}")
        return name

    def emit(self):
        args = ", ".join(name + " int" for name in self.locals.values())
        self.line(f"fn {self.f.symbol}({args}) int {{")
        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }")
        if self.f == self.p.initial.get("inputs"):
            for key, spec in self.p.input_fields.items():
                if spec[0] == "multi":
                    _, branches, (dmod, dexpr) = spec
                    closes = 0
                    for idx, (parent, mounted, expr) in enumerate(branches):
                        self.module = parent
                        if idx > 0:
                            self.line("else {")
                            closes += 1
                        cond = api(10, self.value(mounted)) if mounted is not None else "1"
                        self.line(f"if {cond} != 0 {{")
                        val = self.value(expr)
                        if self.p.fields[key][0] == "float":
                            val = api(63, val)
                        self.line(api(3, self.slot(key), val))
                        self.line("}")
                    self.line("else {")
                    self.module = dmod
                    val = self.value(dexpr)
                    if self.p.fields[key][0] == "float":
                        val = api(63, val)
                    self.line(api(3, self.slot(key), val))
                    self.line("}")
                    for _ in range(closes):
                        self.line("}")
                else:
                    parent, expr = spec
                    self.module = parent
                    val = self.value(expr)
                    if self.p.fields[key][0] == "float":
                        val = api(63, val)
                    self.line(api(3, self.slot(key), val))
        elif self.f == self.p.initial.get("tick"):
            entry_timers = [(k, v) for k, v in self.p.timers.items() if k[0] == self.p.entry]
            other_timers = [(k, v) for k, v in self.p.timers.items() if k[0] != self.p.entry]
            extra_ticks = [f for f in self.p.functions
                           if f.handler and f.local_name == "Tick" and (f.module, f.local_name) not in self.p.timers]
            for (module, msg), spec in entry_timers:
                _, cond = spec if isinstance(spec, tuple) else (spec, None)
                fn = self.p.names[module, msg]
                if cond is not None:
                    self.module = module
                    self.line(f"if {api(10, self.value(cond))} != 0 {{")
                    self.line(f"{fn.symbol}()")
                    self.line("}")
                else:
                    self.line(f"{fn.symbol}()")
            if "inputs" in self.p.initial:
                self.line(f'{self.p.initial["inputs"].symbol}()')
            for (module, msg), spec in other_timers:
                _, cond = spec if isinstance(spec, tuple) else (spec, None)
                fn = self.p.names[module, msg]
                if cond is not None:
                    self.module = module
                    self.line(f"if {api(10, self.value(cond))} != 0 {{")
                    self.line(f"{fn.symbol}()")
                    self.line("}")
                else:
                    self.line(f"{fn.symbol}()")
            for fn in extra_ticks:
                self.line(f"{fn.symbol}()")
        elif self.f in self.p.initial.values():
            db = self.f == self.p.initial['database']
            for key, (module, tokens) in self.p.defaults.items():
                if module.startswith('back.') == db:
                    self.module = module
                    r = Reader(tokens)
                    value = self.value(expression(r, self.p.types_for(self.module)))
                    check(not r.peek(), f"invalid initializer {key}")
                    if self.p.fields[key][0] == "float":
                        value = api(63, value)
                    self.line(api(3, self.slot(key), value))
        elif self.module == "back.api" and any(
                e["function"] == self.f.local_name and e["path"] in ("/api/photos/window", "/api/photos/neighbors")
                for e in self.p.package.get("endpoints", [])):
            ep = next(e for e in self.p.package["endpoints"] if e["function"] == self.f.local_name)
            if ep["path"] == "/api/photos/window":
                check(len(self.f.params) == 6, "photo_window expects 6 args")
                self.line(api(50, 0, "x3"))
                self.line(api(50, 1, "x4"))
                self.line(api(50, 2, "x5"))
                self.line(f"return {api(82, 'x0', 'x1', 'x2')}")
            else:
                check(len(self.f.params) == 4, "photo_neighbors expects 4 args")
                self.line(api(50, 0, "x3"))
                self.line(f"return {api(83, 'x0', 'x1', 'x2')}")
        elif self.f.symbol in self.p.extern_fns:
            # Sidecar extern function dispatched directly from Rust host()
            self.line("return 0")
        else:
            for (module, field), handler in self.p.inline_inputs.items():
                if self.f.name == handler:
                    self.line(api(3, self.slot(self.p.name(module, field)), "x0"))
            for i, (key, _) in enumerate(self.f.params):
                self.locals[key] = self.temp(f"x{i}")
            if getattr(self.f, "_auto_fwd", False):
                cb_key = "on_" + re.sub(r"(?<!^)(?=[A-Z])", "_", self.f.local_name).lower()
                if cb_key not in self.p.callbacks.get(self.module, {}):
                    self.line("return 0")
                    return "\n".join(self.lines) + "\n}\n"
            try:
                self.block(self.f.tokens, tail=True)
            except (ValueError, KeyError) as e:
                raise ValueError(f"{self.f.name}: {e}") from e
            if self.f.handler and not getattr(self.f, "_auto_fwd", False) and self.module in self.p.callbacks:
                cb_key = "on_" + re.sub(r"(?<!^)(?=[A-Z])", "_", self.f.local_name).lower()
                cb_raw = self.p.callbacks[self.module].get(cb_key)
                cb_fn = None
                if isinstance(cb_raw, Function):
                    cb_fn = cb_raw
                elif isinstance(cb_raw, tuple) and cb_raw in self.p.names:
                    cb_fn = self.p.names[cb_raw]
                if cb_fn is not None:
                    call_args = [f"x{i}" for i in range(len(cb_fn.params))]
                    self.line(f"{cb_fn.symbol}(" + ", ".join(call_args) + ")")
        if not self.lines[-1].startswith("return "):
            self.line("return 0")
        return "\n".join(self.lines) + "\n}\n"

    def slot(self, name):
        return self.p.fields[name][1]

    def field(self, node):
        if node[:2] in (("member", ("model", "store")), ("member", ("id", "store"))):
            return self.slot(self.p.resolve_store_field(self.module, node[2]))
        if node[0] == "member" and node[1][0] == "id" and node[1][1] in self.p.store_by_name:
            return self.slot(self.p.name(self.p.store_by_name[node[1][1]], node[2]))
        if node[0] == "model" or (node[0] == "id" and node[1] not in self.locals):
            return self.slot(self.p.name(self.module, node[1]))

    @staticmethod
    def _const_json(node):
        kind = node[0]
        if kind == "lit":
            return True, node[1]
        if kind == "unary" and node[1] == "-" and node[2][0] == "lit" and isinstance(node[2][1], (int, float)):
            return True, -node[2][1]
        if kind == "list":
            out = []
            for item in node[1]:
                ok, val = Lower._const_json(item)
                if not ok:
                    return False, None
                out.append(val)
            return True, out
        if kind == "object":
            out = {}
            for k, item in node[1].items():
                ok, val = Lower._const_json(item)
                if not ok:
                    return False, None
                out[k] = val
            return True, out
        return False, None

    def value(self, node):
        kind = node[0]
        if kind == "lit":
            return self.p.literal(node[1])
        if kind in ("list", "object"):
            ok, const_val = self._const_json(node)
            if ok:
                return self.p.literal(const_val)
        if kind == "cast":
            cast_op = {"int": 43, "float": 63, "str": 39}.get(node[1])
            check(cast_op is not None, f"unsupported cast {node[1]}")
            return api(cast_op, self.value(node[2]))
        if kind == "choice":
            out = self.temp(0)
            self.line(f"if {api(10, self.value(node[1]))} != 0 {{")
            self.line(f"{out} = {self.value(node[2])}")
            self.line("} else {")
            self.line(f"{out} = {self.value(node[3])}")
            self.line("}")
            return out
        if kind == "format":
            text = self.p.literal("")
            for i, chunk in enumerate(re.split(r"\$\{([^{}]+)\}", node[1])):
                if i % 2:
                    r = Reader(lex(chunk.encode()))
                    item = self.value(expression(r, self.p.types_for(self.module)))
                    check(not r.peek(), f"bad interpolation {chunk}")
                else:
                    check("$" + "{" not in chunk, "bad interpolation")
                    if not chunk:
                        continue
                    item = self.p.literal(chunk)
                if text.count("ahost(") >= 6:
                    text = self.temp(text)
                if item.count("ahost(") >= 6:
                    item = self.temp(item)
                text = api(BINARY["+"], text, item)
            return text
        if kind == "model" and (self.module, node[1]) in self.p.computed:
            r = Reader(self.p.computed[self.module,node[1]])
            result = self.value(expression(r, self.p.types_for(self.module)))
            check(not r.peek(), f"unsupported computed reference {node}")
            return result
        slot = self.field(node)
        if slot is not None:
            return api(2, slot)
        if kind == "id":
            return self.locals[node[1]]
        if kind in ("index", "member"):
            return api(4, self.value(node[1]),
                       self.p.literal(node[2]) if kind == "member" else self.value(node[2]))
        if kind == "list":
            out = self.temp(api(6))
            for item in node[1]:
                self.line(api(7, out, self.value(item)))
            return out
        if kind == "object":
            out = self.temp(api(8))
            for key, item in node[1].items():
                self.line(api(9, out, self.p.literal(key), self.value(item)))
            return out
        if kind == "binary":
            op, lhs, rhs = node[1:]
            if op == "??":
                acc = self.temp(self.value(lhs))
                self.line(f"if {api(48, acc)} != 0 {{")
                self.line(f"{acc} = {self.value(rhs)}")
                self.line("}")
                return acc
            if op in ("||", "&&"):
                acc = self.temp(self.value(lhs))
                cmp = "==" if op == "||" else "!="
                self.line(f"if {api(10, acc)} {cmp} 0 {{")
                self.line(f"{acc} = {self.value(rhs)}")
                self.line("}")
                return acc
            # The generated parser has a bounded expression stack. Spill
            # long chains without regrouping adjacent string/number additions.
            left = self.value(lhs)
            if left.count("ahost(") >= 6:
                left = self.temp(left)
            right = self.value(rhs)
            if right.count("ahost(") >= 6:
                right = self.temp(right)
            return api(BINARY[op], left, right)
        if kind == "unary":
            return api(13 if node[1] == "!" else 14, self.value(node[2]))
        check(kind == 'call', f"unsupported expression: {node}")
        ref = node[1]
        if ref[:2] == ("member", ("id", "Http")):
            if (ref[2] == "get_json" and len(node[2]) == 1
                    and node[2][0] == ("lit", "/api/media/scan")
                    and not any(e["path"] == "/api/media/scan" for e in self.p.package["endpoints"])):
                return api(54)
            from aace_store_service import local_call
            try:
                fn, params = local_call(ref[2], node[2], self.p.package["endpoints"], self.p.names)
                parsed_cache = {}
                eval_params = []
                for (_, pty), x in zip(fn.params, params):
                    if isinstance(x, tuple) and x and x[0] == "__json_field__":
                        _, pay_node, fname = x
                        pid = id(pay_node)
                        if pid not in parsed_cache:
                            parsed_cache[pid] = self.temp(api(17, self.value(pay_node)))
                        eval_params.append(api(4, parsed_cache[pid], self.p.literal(fname)))
                    else:
                        v = self.value(x)
                        if pty in ("int", "i64", "u64"):
                            v = api(43, v)
                        eval_params.append(v)
                call_expr = fn.symbol + "(" + ", ".join(eval_params) + ")"
                if ref[2] in ("get", "post", "put") and fn.result not in ("str", "Str", "unit"):
                    return api(18, call_expr)
                return call_expr
            except ValueError:
                if ref[2] == "get_json" and len(node[2]) == 1:
                    return api(81, self.value(node[2][0]))
                if ref[2] == "get" and len(node[2]) == 1:
                    return api(99, 3, api(99, 0, self.value(node[2][0])))
                if ref[2] in ("post", "post_json") and len(node[2]) == 2:
                    return api(99, 4, self.value(node[2][0]), self.value(node[2][1]))
                raise
        if ref[0] == "member" and ref[2] in ("as", "to") and len(node[2]) == 1 and node[2][0][0] == "id":
            target_ty = node[2][0][1]
            cast_op = {"int": 43, "i64": 43, "u64": 43, "float": 63, "str": 39, "Str": 39}.get(target_ty)
            check(cast_op is not None, f"unsupported cast {target_ty}")
            return api(cast_op, self.value(ref[1]))
        args = [self.value(v) for v in node[2]]
        module = self.module
        base_mod = self.p.base_module(module)
        imports = self.p.package["modules"][base_mod]["imports"]
        key = ref[-1]
        if ref[0] == "member":
            owner = ref[1]
            if owner in (("id", "store"), ("model", "store")) or (owner[0] == "id" and owner[1] in self.p.store_by_name):
                module = self.p.resolve_store_call(self.module, owner[1], key)
            elif owner in (("id", "rand"), ("id", "Rand")) and key == "secure_hex" and len(args) == 1:
                return api(100, 2, args[0])
            elif owner in (("id", "rand"), ("id", "Rand")) and key == "last_error" and not args:
                return api(100, 3)
            elif owner in (("id", "sqlite"), ("id", "Sqlite")):
                if key == "open" and len(args) == 1:
                    return api(101, 0, args[0])
                if key == "last_error" and not args:
                    return api(101, 1)
                if key == "clear_error" and not args:
                    return api(101, 5)
                raise ValueError(f"unsupported sqlite.{key}/{len(args)}")
            elif owner == ("id", "Env") and key == "track" and not args:
                return api(19)
            elif owner in (("id", "Env"), ("id", "env")) and key == "get" and len(args) == 1:
                return api(76, *args)
            elif owner in (("id", "Env"), ("id", "env")) and key == "local_data_dir" and not args:
                return api(100, 4)
            elif owner in (("id", "Env"), ("id", "env")) and key == "set" and len(args) == 2:
                return api(96, *args)
            elif owner in (("id", "Time"), ("id", "time")) and key == "now_ms" and not args:
                return api(74)
            elif owner in (("id", "Time"), ("id", "time")) and key == "local_clock_json" and not args:
                return api(98, 0)
            elif owner in (("id", "Time"), ("id", "time")) and key == "now_sec" and not args:
                return api(98, 1)
            elif owner in (("id", "Time"), ("id", "time")) and key == "local_timestamp" and not args:
                return api(98, 2)
            elif owner in (("id", "Time"), ("id", "time")) and key == "sleep_ms" and len(args) == 1:
                return api(98, 4, args[0])
            elif owner in (("id", "Hash"), ("id", "hash")) and key == "file_sha256" and len(args) == 1:
                return api(77, 33, args[0])
            elif owner == ("id", "http"):
                if key == "get" and len(args) == 1:
                    return api(99, 0, args[0])
                if key == "last_status" and not args:
                    return api(99, 1)
                if key == "post_bearer" and len(args) == 3:
                    self.line(api(50, 0, args[2]))
                    return api(99, 2, args[0], args[1])
                if key == "post_json" and len(args) == 2:
                    return api(99, 4, args[0], args[1])
                if key == "post_json_reply" and len(args) == 2:
                    return api(99, 8, args[0], args[1])
                if key == "put" and len(args) == 2:
                    return api(99, 9, args[0], args[1])
                if key == "delete" and len(args) == 1:
                    return api(99, 10, args[0])
                if key == "post" and len(args) == 2:
                    return api(99, 11, args[0], args[1])
                if key == "upload_receive" and len(args) == 4:
                    self.line(api(50, 0, args[2]))
                    self.line(api(50, 1, args[3]))
                    return api(99, 12, args[0], args[1])
                if key == "upload_metadata" and len(args) == 1:
                    return api(99, 13, args[0])
                if key == "upload_commit" and len(args) == 2:
                    return api(99, 14, args[0], args[1])
                if key == "upload_reject" and len(args) == 3:
                    self.line(api(50, 0, args[2]))
                    return api(99, 15, args[0], args[1])
                if key == "upload_error" and len(args) == 2:
                    return api(99, 16, args[0], args[1])
                if key == "file_response" and len(args) == 3:
                    self.line(api(50, 0, args[2]))
                    return api(99, 17, args[0], args[1])
                if key == "transfer_download" and len(args) == 3:
                    self.line(api(50, 0, args[2]))
                    return api(99, 5, args[0], args[1])
                raise ValueError(f"unsupported http.{key}/{len(args)}")
            elif owner == ("id", "Process") and key == "exit" and len(args) == 1:
                return api(69, *args)
            elif owner == ("id", "process") and key == "spawn" and len(args) == 1:
                return api(37)
            elif owner == ("id", "Term"):
                term_ops = {
                    "engine_spawn": (0, 2), "engine_free": (1, 1),
                    "engine_write_line": (2, 2), "engine_interrupt": (3, 1),
                    "engine_resize": (4, 3), "engine_rows": (5, 1),
                    "engine_is_exited": (6, 1),
                }
                check(key in term_ops, f"unsupported Term.{key}")
                sub, count = term_ops[key]
                check(count == len(args), f"incorrect argument count Term.{key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(102, sub, *(args[:2]))
            elif owner == ("id", "zip") and "zip" not in self.locals:
                zip_ops = {"list_json": (0, 1), "read_text": (1, 3), "extract_entry": (2, 4)}
                check(key in zip_ops, f"unsupported zip.{key}")
                sub, count = zip_ops[key]
                check(count == len(args), f"incorrect argument count zip.{key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(103, sub, *(args[:2]))
            elif owner == ("id", "fs") and "fs" not in self.locals:
                fs_ops = {
                    "join": (0, 2), "mtime": (1, 1), "read_dir_names": (2, 1),
                    "dir_names": (2, 1), "read_dir": (3, 1), "rename": (4, 2),
                    "copy_recursive": (5, 2), "canonical": (6, 1), "session_root": (7, 0),
                    "session_list": (8, 1), "session_mutate": (9, 3), "is_dir": (10, 1),
                    "file_size": (11, 1), "size": (11, 1), "exists": (12, 1),
                    "create_dir": (13, 1), "mkdir_all": (26, 1),
                    "write_text": (14, 2), "write": (14, 2), "remove_dir": (15, 1), "remove_dir_all": (27, 1),
                    "delete": (16, 1), "tree": (19, 2), "read_text": (20, 1),
                    "metadata": (21, 1), "list_dir": (22, 1),
                    "versioned_read": (28, 1), "versioned_write": (29, 4),
                    "read_text_range": (23, 3), "read_bytes": (24, 1), "write_bytes": (25, 2),
                    "parent": (36, 1), "filename": (37, 1), "ext": (17, 1), "open_default": (38, 1),
                    "walk": (39, 1),
                    "read_file_b64": (30, 1), "b64_inspect": (31, 1),
                    "file_identity": (32, 1), "write_b64_exclusive": (34, 2),
                }
                check(key in fs_ops, f"unsupported fs.{key}")
                sub, count = fs_ops[key]
                check(count == len(args), f"incorrect argument count fs.{key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(77, sub, *(args[:2]))
            elif owner in (("id", "file"), ("id", "File")) and owner[1] not in self.locals:
                file_ops = {
                    "is_dir": (10, 1), "size": (11, 1), "exists": (12, 1),
                    "create_dir": (13, 1), "write_text": (14, 2), "remove_dir": (15, 1),
                    "remove_dir_all": (27, 1),
                    "delete": (16, 1), "read_text": (20, 1), "read_text_range": (23, 3),
                    "read_bytes": (24, 1), "write_bytes": (25, 2), "copy": (35, 2),
                }
                check(key in file_ops, f"unsupported file.{key}")
                sub, count = file_ops[key]
                check(count == len(args), f"incorrect argument count file.{key}")
                if count == 3:
                    self.line(api(50, 0, args[2]))
                    return api(77, sub, args[0], args[1])
                return api(77, sub, *args)
            elif owner == ("id", "Regex"):
                if key == "test" and len(args) == 2:
                    return api(94, 0, args[0], args[1])
                if key == "replace" and len(args) == 4:
                    self.line(api(50, 0, args[2]))
                    self.line(api(50, 1, args[3]))
                    return api(94, 1, args[0], args[1])
                raise ValueError(f"unsupported Regex.{key}/{len(args)}")
            elif owner == ("id", "frame") and key in ("begin_ms", "present_ms") and not args:
                return api(92, 0 if key == "begin_ms" else 1)
            elif owner == ("id", "path") and "path" not in self.locals and key == "extension" and len(args) == 1:
                return api(77, 17, args[0])
            elif owner == ("id", "image") and key == "thumb" and len(args) == 2:
                return api(77, 18, args[0], args[1])
            elif owner == ("id", "image"):
                img_ops = {
                    "open_session": (0, 1), "snapshot": (1, 1), "current_uri": (2, 1),
                    "names": (3, 1), "navigate": (4, 2), "request_view": (5, 5),
                    "close_session": (6, 1), "session_stats": (7, 1),
                }
                check(key in img_ops, f"unsupported image.{key}")
                sub, count = img_ops[key]
                check(count == len(args), f"incorrect argument count image.{key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(87, sub, *(args[:2]))
            elif owner == ("id", "sys"):
                sys_ops = {
                    "cpu_usage": (0, 0), "cpu_count": (1, 0), "cpu_brand": (2, 0),
                    "mem_used_mb": (3, 0), "mem_total_mb": (4, 0), "net_sent_kbs": (5, 0),
                    "net_recv_kbs": (6, 0), "os_name": (7, 0), "os_version": (8, 0),
                    "kernel_version": (9, 0), "hostname": (10, 0), "uptime_s": (11, 0),
                    "cpu_core_usage": (12, 1), "processes": (13, 0), "disks": (14, 0),
                    "users": (15, 0), "kill": (16, 1),
                }
                check(key in sys_ops, f"unsupported sys.{key}")
                sub, count = sys_ops[key]
                check(count == len(args), f"incorrect argument count sys.{key}")
                return api(64, sub, *args)
            elif owner == ("id", "router") and key in ("push", "param") and len(args) == 1:
                return api(44 if key == "push" else 45, *args)
            elif owner == ("id", "storage") and key in ("get", "set"):
                check(len(args) == (1 if key == "get" else 2), "bad storage operation")
                return api(46 if key == "get" else 47, *args)
            elif owner == ("id", "ui") and key == "focus" and len(args) == 1:
                return api(38, *args)
            elif owner == ("id", "str") and key == "uuid" and not args:
                return api(35)
            elif owner == ("id", "math") and key in ("floor", "cos", "sin") and len(args) == 1:
                return api({"floor": 49, "cos": 59, "sin": 60}[key], *args)
            elif owner == ("id", "math") and key == "atan2" and len(args) == 2:
                return api(61, *args)
            elif owner == ("id", "math") and key == "random" and not args:
                return api(75)
            elif owner == ("id", "json"):
                if key == "to_value" and len(args) == 1:
                    return api(89, *args)
                if key == "has_key" and len(args) == 2:
                    return api(71, *args)
                if key == "object_text" and len(args) == 3:
                    return api(72, *args)
                if key == "object_i32" and len(args) == 3:
                    return api(73, *args)
                if key == "get" and len(args) == 2:
                    return api(97, 0, args[0], args[1])
                if key == "get_at" and len(args) == 2:
                    return api(97, 1, args[0], args[1])
                if key == "len" and len(args) == 1:
                    return api(97, 2, args[0])
                if key == "as_string" and len(args) == 1:
                    return api(97, 3, args[0])
                if key == "as_int" and len(args) == 1:
                    return api(97, 4, args[0])
                if key == "is_valid" and len(args) == 1:
                    return api(97, 5, args[0])
                if key == "type_of" and len(args) == 1:
                    return api(97, 6, args[0])
                if key == "as_bool" and len(args) == 1:
                    return api(97, 7, args[0])
                if key == "keys" and len(args) == 1:
                    return api(97, 8, args[0])
                check((len(args) == 1 or (key == "stringify" and len(args) in (2, 3)))
                      and key in ("parse", "stringify", "from_value", "encode"),
                      f"unsupported json.{key}")
                return api({"parse": 17, "stringify": 18, "from_value": 18, "encode": 18}[key], args[0])
            elif owner[0] == "id" and owner[1] not in self.locals and "back." + owner[1] in imports:
                module = "back." + owner[1]
            elif key == "find" and len(args) in (1, 2):
                if len(args) == 1:
                    return api(56, self.value(owner), args[0])
                return api(57, self.value(owner), args[0], args[1])
            elif key == "slice" and len(args) == 1:
                return api(68, self.value(owner), args[0])
            elif key == "char_at" and len(args) == 1:
                return api(78 if self.module.startswith("back.") else 79, self.value(owner), args[0])
            elif key == "body" and not args:
                return api(99, 3, self.value(owner))
            elif key == "status" and not args:
                return api(99, 7, self.value(owner))
            elif key == "is_terminal" and not args:
                return api(99, 6, self.value(owner))
            elif key in ("to_upper", "upper", "to_uppercase") and not args:
                return api(100, 5, self.value(owner))
            elif key == "is_digit" and not args:
                return api(100, 6, self.value(owner))
            elif key == "sort" and not args:
                if owner[0] in ("member", "index"):
                    recv = self.temp(self.value(owner))
                    res = self.temp(api(98, 3, recv))
                    self.assign(owner, recv)
                    return res
                return api(98, 3, self.value(owner))
            elif key == "exec" and len(args) == 1:
                return api(101, 2, self.value(owner), args[0])
            elif key == "query" and len(args) == 1:
                return api(101, 3, self.value(owner), args[0])
            elif key == "last_insert_rowid" and not args:
                return api(101, 4, self.value(owner))
            else:
                op, count = {"push": (7, 1), "len": (5, 0), "lower": (15, 0), "to_lower": (15, 0), "to_lowercase": (15, 0),
                             "contains": (16, 1), "clone": (33, 0), "move": (33, 0), "substr": (34, 2),
                             "to_string": (39, 0), "to_str": (39, 0), "str": (39, 0), "trim": (42, 0),
                             "to_int": (43, 0), "parse_float": (52, 0), "to_float": (52, 0),
                             "split": (55, 1), "slice": (58, 2), "sub": (58, 2),
                             "replace": (62, 2), "remove": (65, 1), "starts_with": (66, 1),
                             "ends_with": (67, 1), "pop": (70, 0), "codepoint_at": (78, 1),
                             "charCodeAt": (78, 1), "char_at": (79, 1), "to_codepoint": (80, 0),
                             "join": (84, 1), "len_bytes": (93, 0), "byte_len": (93, 0),
                             "get": (4, 1), "set": (9, 2)}[key]
                check(count == len(args), f"incorrect argument count {key}")
                args = [self.temp(a) if a.count("ahost(") >= 4 else a for a in args]
                if key in ("push", "remove", "pop", "set") and owner[0] in ("member", "index"):
                    recv = self.temp(self.value(owner))
                    res = self.temp(api(op, recv, *args))
                    self.assign(owner, recv)
                    return res
                recv = self.value(owner)
                if recv.count("ahost(") >= 4:
                    recv = self.temp(recv)
                return api(op, recv, *args)
        elif ref[0] == "id":
            if key == "Some" and len(args) == 1:
                return args[0]
            if key == "json_str" and len(args) == 1:
                return api(18, args[0])
            if key == "json_object_text" and len(args) == 3:
                return api(72, *args)
            if key == "json_object_i32" and len(args) == 3:
                return api(73, *args)
            if key == "dialog_open" and len(args) in (0, 1):
                return api(85, *(args or [self.p.literal("")]), 0)
            if key == "dialog_save" and len(args) in (0, 1):
                return api(85, *(args or [self.p.literal("")]), 1)
            if key == "file_basename" and len(args) == 1:
                return api(86, *args)
            if key == "console_log" and len(args) == 1:
                return api(90, 0, args[0])
            if key == "console_lines" and not args:
                return api(90, 1)
            if key == "console_clear" and not args:
                return api(90, 2)
            if key in getattr(self.p, "web_fns", set()):
                return self.p.literal("")
            if key in (
                "engine_spawn_ex", "engine_free", "engine_write_line", "engine_write_raw",
                "engine_rows_for", "engine_pump_for", "engine_apply_resize_for",
                "engine_viewport_cols", "engine_viewport_rows", "engine_cursor_row",
                "engine_cursor_col", "engine_backlog_pending_mb", "engine_backlog_paused",
                "engine_backlog_take_alerts", "engine_backlog_dropped", "engine_interrupt",
                "engine_is_exited", "engine_menu_take", "window_width", "window_height",
                "config_profiles", "config_default_profile", "config_profiles_full",
                "config_spawn_program", "config_spawn_argv", "config_spawn_cwd",
                "engine_scroll_pending_for", "engine_pend_resize_geom", "engine_history",
            ):
                t_ops = {
                    "engine_spawn_ex": (7, 5), "engine_free": (1, 1),
                    "engine_write_line": (2, 2), "engine_write_raw": (2, 2),
                    "engine_rows_for": (5, 2), "engine_pump_for": (8, 2),
                    "engine_apply_resize_for": (9, 2), "engine_viewport_cols": (10, 1),
                    "engine_viewport_rows": (11, 1), "engine_cursor_row": (12, 1),
                    "engine_cursor_col": (13, 1), "engine_backlog_pending_mb": (14, 1),
                    "engine_backlog_paused": (15, 1), "engine_backlog_take_alerts": (16, 1),
                    "engine_backlog_dropped": (17, 1), "engine_interrupt": (3, 1),
                    "engine_is_exited": (6, 1), "engine_menu_take": (18, 0),
                    "window_width": (19, 0), "window_height": (20, 0),
                    "config_profiles": (21, 0), "config_default_profile": (22, 0),
                    "config_profiles_full": (23, 0), "config_spawn_program": (24, 1),
                    "config_spawn_argv": (25, 1), "config_spawn_cwd": (26, 1),
                    "engine_scroll_pending_for": (27, 2), "engine_pend_resize_geom": (28, 2),
                    "engine_history": (29, 1),
                }
                sub, count = t_ops[key]
                check(count == len(args), f"incorrect argument count {key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(102, sub, *(args[:2]))
            if key in ("clipboard_set_text", "clipboard_set") and len(args) == 1:
                return api(100, 0, args[0])
            if key in ("clipboard_get_text", "clipboard_get") and not args:
                return api(100, 1)
            if key == "type_of" and len(args) == 1:
                return api(97, 6, args[0])
            if key in ("print", "shell_add_recent", "assert", "assert_eq"):
                return api(37)
            if key == "scroll_state" and len(args) == 1:
                return api(91, 0, args[0])
            if key == "scroll_to" and len(args) == 3:
                self.line(api(50, 0, args[2]))
                return api(91, 1, args[0], args[1])
            if key in ("diff_files", "diff_files_window", "diff_dirs", "diff_snapshots"):
                diff_ops = {
                    "diff_files": (0, 3), "diff_files_window": (1, 5),
                    "diff_dirs": (2, 2), "diff_snapshots": (3, 2),
                }
                sub, count = diff_ops[key]
                check(count == len(args), f"incorrect argument count {key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(95, sub, *(args[:2]))
            if key.startswith("code_editor_"):
                ce_ops = {
                    "code_editor_text": (0, 1),
                    "code_editor_set_text": (1, 2),
                    "code_editor_cursor_line": (2, 1),
                    "code_editor_cursor_col": (3, 1),
                    "code_editor_selection_len": (4, 1),
                    "code_editor_undo": (5, 1),
                    "code_editor_redo": (6, 1),
                    "code_editor_cut": (7, 1),
                    "code_editor_copy": (8, 1),
                    "code_editor_paste": (9, 1),
                    "code_editor_select_all": (10, 1),
                    "code_editor_fold_toggle": (11, 2),
                    "code_editor_fold_hidden_count": (12, 1),
                    "code_editor_delta": (13, 1),
                    "code_editor_load_file": (14, 2),
                    "code_editor_set_cursor": (15, 3),
                    "code_editor_edit": (16, 4),
                    "code_editor_search": (17, 2),
                    "code_editor_document_open": (18, 2),
                    "code_editor_document_close": (19, 1),
                    "code_editor_document_load": (20, 2),
                    "code_editor_document_save": (21, 2),
                    "code_editor_document_state": (22, 1),
                    "code_editor_disk_stamp": (23, 1),
                    "code_editor_apply_edits": (24, 2),
                    "code_editor_draft": (25, 2),
                    "code_editor_ape_outline": (26, 1),
                    "code_editor_ape_state": (27, 0),
                    "code_editor_ape_action": (28, 1),
                    "code_editor_ape_diff_catalog": (29, 0),
                    "code_editor_ape_diff": (30, 6),
                    "code_editor_ape_tab_open": (31, 3),
                    "code_editor_ape_tab_event": (32, 3),
                    "code_editor_ape_tab_close": (33, 1),
                    "code_editor_ape_tab_view": (34, 1),
                    "code_editor_ape_task_catalog": (35, 0),
                    "code_editor_ape_task_run": (36, 4),
                    "code_editor_ape_task_poll": (37, 2),
                    "code_editor_ape_task_cancel": (38, 1),
                    "code_editor_ape_syntax_viewport": (39, 4),
                    "code_editor_ape_folding": (40, 3),
                    "code_editor_ape_decorations": (41, 3),
                    "code_editor_ape_lsp_symbols": (42, 2),
                    "code_editor_ape_lsp_navigate": (43, 5),
                    "code_editor_ape_lsp_format": (44, 4),
                    "code_editor_ape_doc_event": (45, 3),
                    "code_editor_parse_json": (46, 1),
                    "code_editor_focus": (47, 1),
                    "code_editor_get_selection": (48, 1),
                    "code_editor_view_snapshot": (49, 1),
                    "code_editor_view_restore": (50, 3),
                    "code_editor_reveal_range": (51, 4),
                    "code_editor_set_find_highlights": (52, 3),
                    "code_editor_replace_batch": (53, 2),
                    "code_editor_replace_range": (54, 4),
                    "code_editor_extract_outline": (55, 3),
                    "code_editor_resolve_anchor": (56, 4),
                    "code_editor_schedule_anchor_reveal": (57, 11),
                    "code_editor_cancel_anchor_reveal": (58, 0),
                    "code_editor_read_mode_copy": (59, 0),
                    "code_editor_read_mode_select_all": (60, 0),
                }
                check(key in ce_ops, f"unsupported {key}")
                sub, count = ce_ops[key]
                check(count == len(args), f"incorrect argument count {key}")
                for idx_a, extra in enumerate(args[2:]):
                    self.line(api(50, idx_a, extra))
                return api(88, sub, *(args[:2]))
            if key in self.p.callbacks.get(module, {}):
                cb = self.p.callbacks[module][key]
                if isinstance(cb, tuple) and cb and cb[0] == "multi":
                    arg_temps = [self.temp(a) for a in args]
                    saved_mod = self.module
                    closes = 0
                    for idx, (parent, mounted, fn) in enumerate(cb[1]):
                        self.module = parent
                        if idx > 0:
                            self.line("else {")
                            closes += 1
                        cond = api(10, self.value(mounted)) if mounted is not None else "1"
                        self.line(f"if {cond} != 0 {{")
                        self.line(f"{fn.symbol}(" + ", ".join(arg_temps[:len(fn.params)]) + ")")
                        self.line("}")
                    for _ in range(closes):
                        self.line("}")
                    self.module = saved_mod
                    return api(37)
                if cb == "msg":
                    return api(37)
                if isinstance(cb, Function):
                    module, key = cb.module, cb.local_name
                elif isinstance(cb, tuple):
                    module, key = cb
                else:
                    module, key = self.p.entry, cb
            else:
                for origin, imported in imports.items():
                    if key in imported:
                        module = origin.split(".", 1)[1] if "." in origin and origin not in self.p.package["modules"] else origin
                if (module, key) not in self.p.names and (base_mod, key) in self.p.names:
                    module = base_mod
        elif ref[0] == "emit" or (ref[0] == "model" and (module, key) not in self.p.names and key in self.p.outputs.get(module, {})):
            event = self.p.outputs[module][key]
            if isinstance(event, tuple) and event[0] == "multi":
                arg_temps = [self.temp(a) for a in args]
                saved_mod = self.module
                closes = 0
                for idx, (parent, mounted, fn) in enumerate(event[1]):
                    check(len(fn.params) == len(arg_temps), f"incorrect argument count {fn.name}")
                    self.module = parent
                    if idx > 0:
                        self.line("else {")
                        closes += 1
                    cond = api(10, self.value(mounted)) if mounted is not None else "1"
                    self.line(f"if {cond} != 0 {{")
                    self.line(f"{fn.symbol}(" + ", ".join(arg_temps) + ")")
                    self.line("}")
                for _ in range(closes):
                    self.line("}")
                self.module = saved_mod
                return api(37)
            if not isinstance(event, Function):
                check(len(args) == len(event), f"incorrect argument count {key}")
                for arg in args:
                    self.temp(arg)
                return api(37)
            module, key = event.module, event.local_name
        else:
            check(ref[0] == "model", f"invalid receiver {ref}")
        fn = self.p.names[module, key]
        check(len(fn.params) == len(args), f"incorrect argument count {fn.name}")
        return f"{fn.symbol}(" + ", ".join(args) + ")"

    def assign(self, node, value):
        slot = self.field(node)
        if slot is not None:
            key = (self.p.resolve_store_field(self.module, node[2])
                   if node[:2] in (("member", ("model", "store")), ("member", ("id", "store")))
                   else self.p.name(self.p.store_by_name[node[1][1]], node[2])
                   if node[0] == "member" and node[1][0] == "id" and node[1][1] in self.p.store_by_name
                   else self.p.name(self.module, node[1]))
            if self.p.fields[key][0] == "float":
                value = api(63, value)
            self.line(api(3, slot, value))
        elif node[0] == "id":
            if self.local_types.get(node[1]) == "float":
                value = api(63, value)
            self.line(f"{self.locals[node[1]]} = {value}")
        else:
            check(node[0] in ("index", "member"), "invalid assignment target")
            key = self.p.literal(node[2]) if node[0] == "member" else self.value(node[2])
            obj = self.temp(self.value(node[1]))
            self.line(api(9, obj, key, value))
            self.assign(node[1], obj)

    def conditional(self, r, tail=False):
        test = self.value(expression(r, self.p.types_for(self.module)))
        self.line(f"if {api(10, test)} != 0 {{")
        self.block(r.block(), tail=tail)
        if r.accept("else"):
            self.line("} else {")
            if r.accept("if"):
                self.conditional(r, tail=tail)
            else:
                self.block(r.block(), tail=tail)
        self.line("}")

    def block(self, tokens, tail=False):
        r = Reader(tokens)
        outer = self.locals.copy()
        outer_types = self.local_types.copy()
        while r.peek():
            if r.accept("var") or r.accept("let"):
                key = r.name()
                ty = None
                if r.peek() != "=":
                    ty = r.typename()
                r.take("=")
                val = self.value(expression(r, self.p.types_for(self.module)))
                if ty == "float":
                    val = api(63, val)
                self.locals[key] = self.temp(val)
                if ty:
                    self.local_types[key] = ty
            elif r.accept("if"):
                self.conditional(r)
            elif r.accept("is"):
                subj = self.temp(self.value(expression(r, self.p.types_for(self.module))))
                arms_r = Reader(r.block())
                first_arm = True
                closed = False
                while arms_r.peek():
                    if arms_r.accept("else") or arms_r.accept("_"):
                        arms_r.take("->")
                        body = arms_r.block() if arms_r.peek() == "{" else arms_r.line()
                        if first_arm:
                            self.block(body)
                        else:
                            self.line("} else {")
                            self.block(body)
                            self.line("}")
                            closed = True
                        first_arm = False
                    else:
                        pat = self.value(expression(arms_r, self.p.types_for(self.module)))
                        arms_r.take("->")
                        body = arms_r.block() if arms_r.peek() == "{" else arms_r.line()
                        cond = api(BINARY["=="], subj, pat)
                        if first_arm:
                            self.line(f"if {api(10, cond)} != 0 {{")
                            first_arm = False
                        else:
                            self.line(f"}} else if {api(10, cond)} != 0 {{")
                        self.block(body)
                    arms_r.accept(",")
                if not first_arm and not closed:
                    self.line("}")
            elif r.accept("loop"):
                self.line("for ahost(51, 0, 0, 0) == 0 {")
                self.loop_try_depths.append(self.try_depth)
                self.block(r.block())
                self.loop_try_depths.pop()
                self.line("}")
            elif r.accept("for") or r.accept("while"):
                scope = self.locals.copy()
                if r.peek(1) == 'in':
                    key = r.name()
                    r.take('in')
                    first = expression(r, self.p.types_for(self.module))
                    if r.accept(".."):
                        end_expr = expression(r, self.p.types_for(self.module))
                        i = self.temp(api(53, self.value(first)))
                        limit = self.temp(api(53, self.value(end_expr)))
                        self.line(f"for {i} < {limit} {{")
                        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }")
                        self.locals[key] = self.temp(api(11, i))
                        self.line(f"{i} = {i} + 1")
                    else:
                        rows = self.temp(self.value(first))
                        i = self.temp(0)
                        self.line(f"for {i} < {api(12, rows)} {{")
                        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }")
                        self.locals[key] = self.temp(api(4, rows, api(11, i)))
                        self.line(f"{i} = {i} + 1")
                else:
                    cond_expr = expression(r, self.p.types_for(self.module))
                    before = len(self.lines)
                    test = self.value(cond_expr)
                    if len(self.lines) == before:
                        self.line(f"for {api(10, test)} != 0 {{")
                        self.line("if ahost(51, 0, 0, 0) != 0 { return 0 }")
                    else:
                        prelude = self.lines[before:]
                        del self.lines[before:]
                        self.line("for ahost(51, 0, 0, 0) == 0 {")
                        self.lines.extend(prelude)
                        self.line(f"if {api(10, test)} == 0 {{ break }}")
                self.loop_try_depths.append(self.try_depth)
                self.block(r.block())
                self.loop_try_depths.pop()
                self.locals = scope
                self.line("}")

            elif r.accept("try"):
                body = r.block()
                r.take("catch")
                if r.accept("("):
                    err_name = r.name()
                    r.take(")")
                else:
                    err_name = r.name() if r.peek() != "{" else None
                fallback = r.block()
                probe = Reader(body)
                if probe.peek() == "let":
                    probe.take("let")
                    probe.name()
                    if probe.peek() != "=":
                        probe.typename()
                    probe.take("=")
                    parsed = expression(probe, self.p.types_for(self.module))
                    if parsed[:2] == ("call", ("member", ("id", "json"), "parse")):
                        self.line(f"if {api(36,self.value(parsed[2][0]))} != 0 {{")
                        self.block(body)
                        self.line("} else {")
                        fb_scope = dict(self.locals)
                        if err_name:
                            self.locals[err_name] = self.temp(self.p.literal("error"))
                        self.block(fallback)
                        self.locals = fb_scope
                        self.line("}")
                        continue
                # Store outputs, REST adapters and fallible statements share
                # the calling frame. Save the arena before executing `try`.
                self.line(api(40))
                self.try_depth += 1
                self.block(body)
                self.try_depth -= 1
                self.line(f"if {api(41)} != 0 {{")
                fb_scope = dict(self.locals)
                if err_name:
                    self.locals[err_name] = self.temp(self.p.literal("error"))
                self.block(fallback)
                self.locals = fb_scope
                self.line("}")
            elif r.accept("break"):
                base = self.loop_try_depths[-1] if self.loop_try_depths else 0
                for _ in range(self.try_depth - base):
                    self.line(api(41))
                self.line("break")
            elif r.accept("continue"):
                base = self.loop_try_depths[-1] if self.loop_try_depths else 0
                for _ in range(self.try_depth - base):
                    self.line(api(41))
                self.line("continue")
            elif r.accept("return"):
                payload = r.peek() and not r.tokens[r.at].newline
                value = self.value(expression(r, self.p.types_for(self.module))) if payload else "0"
                if self.try_depth > 0:
                    ret_var = self.temp(value)
                    self.line(f"if {api(51)} == 0 {{")
                    for _ in range(self.try_depth):
                        self.line(api(41))
                    self.line(f"return {ret_var}")
                    self.line("}")
                else:
                    self.line("return " + value)
            else:
                node = expression(r, self.p.types_for(self.module))
                if r.peek() in ("=", "-=", "+="):
                    op = r.take()
                    rhs = expression(r, self.p.types_for(self.module))
                    if (op == "=" and node[0] == "model"
                            and self.p.fields.get(self.p.name(self.module, node[1]), (None,))[0] == "str"
                            and rhs[:2] == ("call", ("member", ("id", "router"), "param"))
                            and len(rhs[2]) == 1):
                        self.assign(node, api(45, self.value(rhs[2][0]), 1))
                    else:
                        self.assign(node, self.value(rhs if op == "=" else ("binary", op[0], node, rhs)))
                elif tail and not r.peek() and self.f.result != "unit":
                    self.line("return " + self.value(node))
                else:
                    check(node[0] == "call", f"unexpected expression {node}")
                    val = self.value(node)
                    if not re.fullmatch(r"v\d+", val):
                        self.line(val)
            while r.accept(";"):
                pass
        self.locals = outer
        self.local_types = outer_types
