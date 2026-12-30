"""Check fixed AGE views for the shared desktop component representation."""


def _put(table, key, value, at):
    if key in table:
        raise at.error(f"duplicate {key}")
    table[key] = value


def _children(node, kind):
    return [c for c in node.children if c.kind == kind]


def _direct(node, kind):
    # A string or .member nested inside a larger expression is not a literal
    # property or a direct binding. Only peel the grammar's transparent layers.
    while node.kind != kind:
        if len(node.children) != 1 or node.text() != node.children[0].text():
            raise node.error(f"expected a direct {kind}")
        node = node.children[0]
    return node


def _literal(node):
    raw = _direct(node, "str-lit").text()
    if not raw.startswith('"') or not raw.endswith('"') or any(c in raw for c in "\\\r\n"):
        raise node.error("expected a simple quoted UI property")
    return raw[1:-1]


def _ref(node):
    return _direct(node, "leading-dot").one(role="member").text()


def _component(root):
    components, imports = [], set()
    for item in root.children:
        decl = item.one()
        if decl.kind == "fn-item":
            continue  # The AAV session evaluates supported text helpers.
        if decl.kind == "age-node-c-item":
            components.append(decl)
        elif decl.kind == "age-use-module-item":
            path = tuple(decl.one(role=r).text() for r in ("module", "name"))
            names = [c.text() for c in decl.walk() if c.role == "import"]
            if (path != ("themes", "themes") or imports or not names
                    or len(set(names)) != len(names) or set(names) - {"Auto", "Solarized"}):
                raise decl.error("unsupported or repeated theme import")
            imports.update(names)
        else:
            raise decl.error("unsupported declaration")
    if len(components) != 1:
        raise root.error("expected exactly one component")
    component = components[0]
    for part in component.children:
        if part.role == "params":
            raise part.error("component parameters are unsupported")
    return component, imports or {"Auto"}


class ViewProgram:
    """A fixed view tree. Language tools own model values, handlers and text expressions."""

    def __init__(self, root):
        component, self._themes = _component(root)
        self.name = component.one(role="name").text()
        self.inline: dict[str, tuple[int, int]] = {}
        self._bindings = {}
        self._handlers = {}
        self._text_count = 0
        self._theme_field = self._mode_field = None
        members, messages, fields = {}, {}, {}
        for part in component.one(role="body").children:
            m = part.one()
            if m.kind == "age-on-member":
                self._handler(m)
                continue
            if m.kind == "age-on-widget-member":
                for handler in _children(m, "age-on-widget-handler"):
                    self._handler(handler)
            elif m.kind == "age-msg-member":
                for variant in (n for n in m.walk() if n.kind == "age-msg-variant"):
                    name = variant.one(role="name")
                    if name.kind != "ident" or len(variant.children) != 1:
                        raise variant.error("expected a message without a payload")
                    _put(messages, name.text(), variant, variant)
            elif m.kind == "age-model-member":
                for field in _children(m, "age-model-field"):
                    name = field.one(role="field").text()
                    _put(fields, name, field.one(role="ty").text(), field)
            elif m.kind not in {"age-bind-member", "age-design-member", "age-view-member"}:
                raise m.error("unsupported component member")
            _put(members, m.kind, m, m)
        if "age-msg-member" in members:
            for name, handler in self._handlers.items():
                if name not in messages:
                    raise handler.error(f"undeclared message {name}")
        if "age-bind-member" in members:
            for binding in _children(members["age-bind-member"], "age-bind-key"):
                key = _literal(binding.one(role="key"))
                if not key:
                    raise binding.error("empty key binding")
                event = self._event(binding.one(role="handler").text(), binding)
                _put(self._bindings, key, event, binding)
        if "age-design-member" in members:
            self._design(members["age-design-member"], fields)
        if "age-view-member" not in members:
            raise component.error("missing view")
        # The language backend uses zero-based generated AST rows as handler IDs.
        rows = {id(n): i for i, n in enumerate(root.walk()) if n.kind == "age-inline-lambda"}
        view = members["age-view-member"].one(kind="age-view-item").one()
        self._tree = self._element(view, rows)
        for tag in self.inline:
            if tag in self._handlers or tag in messages:
                raise component.error(f"ambiguous inline event {tag}")

    def _handler(self, node):
        if any(c.role in {"msg_tail", "msg_prefix", "params"} for c in node.children):
            raise node.error("expected an unqualified handler without a payload")
        _put(self._handlers, node.one(role="msg").text(), node, node)

    def _event(self, name, at):
        if name not in self._handlers:
            raise at.error(f"unknown event handler {name}")
        return name

    def _click(self, value, rows):
        expr = value.one()
        if expr.kind != "age-inline-lambda":
            return self._event(_ref(value), value)
        statements = _children(expr, "age-view-stmt")
        if not statements:
            raise expr.error("empty inline handler")
        tag = f"inline_{rows[id(expr)]}"
        _put(self.inline, tag, (statements[0].start, statements[-1].end), expr)
        return tag

    def _design(self, design, fields):
        for entry in _children(design, "age-design-entry"):
            key = entry.one(role="key").text()
            value = entry.one(role="value")
            if key == "theme" and self._theme_field is None:
                self._theme_field = _ref(value)
                if fields.get(self._theme_field) != "str":
                    raise value.error("expected a string theme field")
            elif key == "mode" and self._mode_field is None:
                expr = value.one(kind="age-if-expr")
                self._mode_field = _ref(expr.one(role="cond"))
                if fields.get(self._mode_field) != "bool":
                    raise expr.error("expected a boolean mode selector")
                self._modes = {True: _literal(expr.one(role="then").one(role="value")),
                               False: _literal(expr.one(kind="age-if-else").one(role="value"))}
                if set(self._modes.values()) - {"light", "dark"}:
                    raise expr.error("unknown design mode")
            else:
                raise entry.error(f"unsupported or repeated design key {key}")

    def _element(self, node, rows):
        if node.kind == "age-view-element":
            node = node.one()
        props, children = {}, []
        for item in _children(node, "age-view-item"):
            child = item.one()
            if child.kind == "age-view-entry":
                _put(props, child.one(role="key").text(), child.one(role="value"), child)
            else:
                children.append(child)
        style = _literal(props.pop("style")) if "style" in props else ""
        if node.kind in {"age-text-item", "age-text-props", "age-text-bare"}:
            node.one(role="text")
            selectable = props.pop("selectable").text() if "selectable" in props else "false"
            if selectable not in ("true", "false"):
                raise node.error("expected literal selectable")
            out = dict(kind="text", style=style, selectable=selectable == "true",
                       text=self._text_count)
            self._text_count += 1
        elif node.kind == "age-element-labeled-block" and node.one(role="tag").text() == "button":
            if "onclick" not in props:
                raise node.error("missing button onclick")
            out = dict(kind="button", style=style, text=_literal(node.one(role="label")),
                       event=self._click(props.pop("onclick"), rows))
        elif node.kind == "age-element-block" and node.one(role="tag").text() in {"col", "row"}:
            out = dict(kind=node.one(role="tag").text(), style=style,
                       children=[self._element(child, rows) for child in children])
        else:
            raise node.error("unsupported view element")
        if props:
            raise node.error(f"unsupported {out['kind']} property {next(iter(props))}")
        if children and "children" not in out:
            raise children[0].error(f"unexpected child of {out['kind']}")
        return out

    def blueprint(self):
        """Keep binding and text indices identical across the VM and native targets."""
        return dict(name=self.name, view=self._tree, handlers=[*self._handlers, *self.inline],
                    text_count=self._text_count, bindings=self._bindings,
                    design=dict(theme=self._theme_field, mode=self._mode_field,
                                dark_when=[self._modes[v] == "dark" for v in (False, True)]
                                if self._mode_field else [False, False]))

    def frame(self, seq: int, state: dict, texts: list[str]) -> dict:
        if (not isinstance(texts, list) or len(texts) != self._text_count
                or any(not isinstance(t, str) for t in texts)):
            raise ValueError(f"expected {self._text_count} AAV text values")
        theme = state.get(self._theme_field) if self._theme_field else "Auto"
        if not isinstance(theme, str) or theme not in self._themes:
            raise ValueError(f"missing or undeclared theme {theme!r}")
        mode = "light"
        if self._mode_field:
            flag = state.get(self._mode_field)
            if not isinstance(flag, bool):
                raise ValueError(f"missing or invalid mode field {self._mode_field}")
            mode = self._modes[flag]

        def render(node):
            out = node.copy()
            if node["kind"] == "text":
                out["text"] = texts[node["text"]]
            elif "children" in node:
                out["children"] = [render(child) for child in node["children"]]
            return out

        return dict(seq=seq, theme=theme, dark=mode == "dark",
                    bindings=self._bindings.copy(), view=render(self._tree))
