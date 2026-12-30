"""Bind a native AutoUI App to ac.static/1 instead of a Rust update method.

This adapter retains the target's typed Rust projections, controls, children
and in-process service. The complete root and Store state, initialization
and handler implementations come from the AC package.
"""
from collections import Counter
import re

from store_root import emit_surface
from child_store import KINDS, assign, child_bridge, setters


def checked_handlers(package):
    missing = package.get("absent_handlers", [])
    if missing:
        raise ValueError("AC package omitted handlers: " +
                         ", ".join(f"{v['msg']} ({v['reason']})" for v in missing))
    result = {}
    for row in package["entries"]:
        if row["kind"] == "handler":
            if row["msg"] in result:
                raise ValueError(f"duplicate AC handler {row['msg']}")
            result[row["msg"]] = row
    return result


def timer_metadata(face, bindings, cells):
    # AutoUI projects a constant model.interval to its subscription rather
    # than a public field. Keep the AC value checked on every projection.
    if "interval" in bindings or not any(c["name"] == "interval" for c in cells):
        return set(), ""
    period = face.get("tick_ms")
    if type(period) is not int or not 0 < period <= 2**31 - 1 or not any(
            c["name"] == "interval" and c["type"] == "int" and c["width"] == 4 for c in cells):
        raise ValueError("invalid timer metadata")
    return {"interval"}, ('assert_eq!(value.as_i64(), '
                          f'Some({period}), "AC timer drift");\n')


def store_projection(fields, app_fields, cells, keys=None):
    # Some native Store snapshots include the entire root model as a
    # trailing set of typed mirrors. Only accept a complete, disjoint
    # mirror. In particular, never borrow an App field for one missing cell.
    names = re.findall(r"^\s*pub (\w+):", fields, re.M)
    available = {c["name"] for c in cells}
    keys = keys if keys is not None else {n: "st_" + n for n in names}
    missing = {n for n in names if keys[n] not in available}
    if not missing:
        return set(names), ""
    tail = names[-len(missing):]
    types = dict(re.findall(r"^\s*pub (\w+): (.*),$", fields, re.M))
    if (missing != set(app_fields) or missing != set(tail)
            or not missing <= available or len(set(names)) != len(names)
            or any(types.get(n) != app_fields[n] for n in tail)):
        raise ValueError(f"AC projection mismatch, missing Store fields {sorted(missing)}")
    return set(names) - missing, "".join(
        f"\n        self.store.{n}.clone_from(&self.{n});" for n in tail)


def focus_metadata(root, cells):
    key = "__age_p_hidden_focus"
    requests = [c for c in cells if c["name"] == key]
    if not requests:
        return set(), ""
    queue, = requests
    elem = queue.get("elements", {})
    if (queue["type"] != "List" or elem.get("kind") != "str" or elem.get("type") != "str"
            or "fn take_focus_request(" not in root or "self.__focus_request.take()" not in root):
        raise ValueError("invalid focus request queue or missing focus consumer")
    # The native component exposes a single pending request. As in its
    # ordinary handler, last request wins until the renderer takes it.
    return {key}, """
        if let Some(target) = changes.focus {
            self.__focus_request = Some(target);
        }
"""


def navigation_metadata(root, cells):
    key = "__age_p_hidden_navigation"
    requests = [c for c in cells if c["name"] == key]
    if not requests:
        return set(), ""
    queue, = requests
    elem = queue.get("elements", {})
    if (queue["type"] != "List" or elem.get("kind") != "str" or elem.get("type") != "str"
            or "fn __ac_navigation(" not in root):
        raise ValueError("invalid navigation queue or missing navigation consumer")
    return {key}, """
        if !changes.navigation.is_empty() {
            self.__ac_navigation(changes.navigation);
        }
"""


def project_view(component, helpers, fields, cells):
    """Reconcile typed static View expressions with the actual AC carriers."""
    for cell in cells:
        key = cell["name"]
        ty = fields.get(key)
        if not ty:
            continue
        if cell.get("optional") is True and ty == "serde_json::Value":
            # This surface emits None for initialization and comparisons,
            # but its dynamic field and serde projection carry JSON null.
            field = re.escape(key)
            component = re.sub(rf"(?m)^(            {field}: )None,$",
                               r"\1serde_json::Value::Null,", component)

            def guard(match):
                if match[1] is None:  # quoted literal or comment
                    return match[0]
                negation = "!" if match[1] == "!=" else ""
                return f"{negation}self.{key}.is_null()"

            component = re.sub(rf'"(?:[^"\\]|\\.)*"|//[^\n]*|\bself\.{field} (==|!=) None\b',
                               guard, component)
        nested = [f["name"] for f in cell.get("elements", {}).get("fields", [])
                  if f["kind"] == "list"]
        row = re.fullmatch(r"Vec<(\w+)>", ty)
        if not nested or not row:
            continue
        # The static generator knows the outer row type but can render a
        # nested field as JSON indexing. Restrict the rewrite to a direct
        # text map, a known parent binding, and two proven DTO field types.
        def members(kind):
            body = re.search(rf"(?ms)^pub struct {re.escape(kind)} \{{\n(.*?)^\}}", helpers)
            return dict(re.findall(r"(?m)^    pub (\w+): (.*),$", body[1])) if body else {}

        parent = members(row[1])
        for field in nested:
            item = re.fullmatch(r"Vec<(\w+)>", parent.get(field, ""))
            if not item:
                continue
            types = members(item[1])
            start = rf'\bself\.{re.escape(key)}\.iter\(\)\.(?:flat_)?map\(\|(?P<parent>\w+)\| \{{ '
            # Restrict the search to the same closure. Stop before another
            # closure, a closing brace or a quoted string in the parent.
            call = (rf'(?P<outer>{start}[^{{}}|"\n]*?\b(?P=parent)\.{re.escape(field)}'
                    r'\.iter\(\)\.map\(\|(?P<item>\w+)\| \{ View::text\()'
                    r'(?P=item)\["(?P<member>\w+)"\]\.as_str\(\)\.unwrap_or_default\(\)\.to_string\(\)')

            def typed(match):
                if not match["outer"] or types.get(match["member"]) != "String":
                    return match[0]
                return f'{match["outer"]}{match["item"]}.{match["member"]}.clone()'

            component = re.sub(r'"(?:[^"\\]|\\.)*"|//[^\n]*|' + call, typed, component)
    return component


def projection(cells, bindings, types, mirrors, timer):
    arms, child = [], {}
    for i, cell in enumerate(cells):
        name = cell["name"]
        if name == "interval" and timer:
            body = timer.strip()
        elif name in bindings:
            path = bindings[name]
            body = assign(path, types[path])
            if path.startswith("store."):
                child[i] = (path[6:], types[path])
            elif mirrors:
                body += f" self.store.{path}.clone_from(&self.{path});"
                child[i] = (path, types[path])
        else:
            continue  # outbound queues are taken separately
        arms.append(f"                {i} => {{ {body} }}")
    return "\n".join(arms), child


def linked_surface(tool, out, inputs, package, host=None, *, required_events=None):
    doc = emit_surface(tool, out/"surface.json", inputs, "App", static=True, independent=host is None)
    return assemble(doc, out, package, host, required_events=required_events)


def assemble(doc, out, package, host=None, *, required_events=None):
    face = doc["widgets"]["App"]
    root = face["static_root"]
    store = root["store"]
    if package["abi"] != "ac.static/1" or package["build"]["profile"] != "release":
        raise ValueError("expected a static release application")
    if package["root_component"]["name"] != "App" or package["source_sha256"] != doc["inputs"][face["source"]]:
        raise ValueError("root source mismatch")
    handlers = checked_handlers(package)
    for name in root["events"]:
        handler = handlers.get(name, {})
        signature = [KINDS.get(t, t if "record_param" in handler else None)
                     for t in face["messages"][name]]
        if None in signature or handler.get("payload") != signature:
            raise ValueError(f"incompatible {name} payload")
    if set(root["events"]) != {k for k in handlers if not k.startswith("St_")}:
        raise ValueError("incomplete public event coverage")
    if required_events is not None:
        required_events.update(root["events"])
    # Preserve the typed data transfer object. There must be no live native
    # implementation of the Store behind the generated AC view.
    front = doc["native_front"] if host is None else None
    multi = front is not None and "stores" in front
    if multi:
        aliases = root["stores"]
        schemas = front["stores"]
        if (len(aliases) < 2 or len(set(aliases.values())) != len(aliases)
                or set(aliases.values()) != set(schemas) or set(schemas) != set(doc["stores"])
                or aliases.get("store") != store or face["stores"] != aliases
                or front["store"] is not None or front["snapshot"] is not None):
            raise ValueError("inconsistent multi-Store declarations")
    elif store is None:
        if (front is None or front["store"] is not None or front["snapshot"] is not None
                or doc["stores"] or any(name.startswith("St_") for name in handlers)):
            raise ValueError("unexpected Store or handler for a local model")
        aliases, schemas = {}, {}
    else:
        aliases = {"store": store}
        schemas = {store: front if front is not None else {"store": host}}
    # The AC front end keeps the old spelling for unique names. A name
    # shared by multiple owners is scoped by type, never by a local alias.
    by_type = {kind: re.findall(r"^\s*pub (\w+):", schema["store"].split(
        f"pub struct {kind} {{", 1)[-1].split("\n}")[0], re.M)
               for kind, schema in schemas.items()}
    counts = Counter(name for names in by_type.values() for name in names)
    bindings, types, declarations = {}, {}, {}
    mirrors = ""
    for alias, kind in aliases.items():
        if not re.fullmatch(r"[a-zA-Z_]\w*", alias, re.ASCII) or alias in face["fields"]:
            raise ValueError(f"invalid or shadowed Store alias {alias}")
        store_open = f"pub struct {kind} {{"
        declaration = schemas[kind]["store"]
        if declaration.count(store_open) != 1:
            raise ValueError(f"ambiguous native Store {kind}")
        fields = declaration.split(store_open)[1].split("\n}")[0]
        declarations[kind] = (store_open, fields)
        members = by_type[kind]
        if len(set(members)) != len(members):
            raise ValueError(f"duplicate field in {kind}")
        keys = {n: (f"st_{len(kind.encode('utf8'))}_{kind}_{n}" if counts[n] > 1 else f"st_{n}")
                for n in members}
        if multi and any(counts[n] > 1 and not any(c["name"] == keys[n] for c in package["cells"])
                         for n in members):
            raise ValueError(f"ambiguous AC field in {kind}, expected owner-qualified state")
        names, mirror = store_projection(fields, face["fields"], package["cells"], keys)
        if multi and mirror:
            raise ValueError("ambiguous model mirror in multi-Store projection")
        mirrors = mirror
        for name in names:
            key = keys[name]
            if key in bindings or key in face["fields"]:
                raise ValueError(f"ambiguous AC field {key}")
            bindings[key] = f"{alias}.{name}"
        types.update({f"{alias}.{k}": v for k, v in re.findall(
            r"^\s*pub (\w+): (.*),$", fields, re.M)})
    bindings.update({name:name for name in face["fields"]})
    meta, checks = timer_metadata(face, bindings, package["cells"])
    focus, drain = focus_metadata(root["rust"], package["cells"])
    navigation, navigate = navigation_metadata(root["rust"], package["cells"])
    meta.update(focus)
    meta.update(navigation)
    if set(bindings) | meta != {f["name"] for f in package["cells"]}:
        other = {f["name"] for f in package["cells"]}
        raise ValueError(f"AC projection mismatch, missing {sorted(set(bindings)-other)}, extra {sorted(other-set(bindings))}")
    types.update(face["fields"])
    sync, child_fields = projection(package["cells"], bindings, types, mirrors, checks)
    component = setters(set(types.values())) + root["rust"] + """
#[derive(Clone)]
struct AcInstance(std::rc::Rc<std::cell::RefCell<ac_root::Root>>, Option<u64>);
impl AcInstance {
    fn new() -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(ac_root::Root::new().expect("AC init"))), None)
    }
}
impl std::fmt::Debug for AcInstance {
    fn fmt(&self, f:&mut std::fmt::Formatter<'_>)->std::fmt::Result { f.write_str("AcInstance") }
}
impl App {
    fn __ac_sync(&mut self) {
        let changes = self.__ac.0.borrow_mut().changes(self.__ac.1, false).expect("AC state");
        for (i, value) in changes.fields {
            match i {
""" + sync + """
                _ => unreachable!("unknown AC projection field"),
            }
        }
        self.__ac.1 = Some(changes.version);
        // @attach@
""" + drain + navigate + """
    }
}
"""
    if front is not None:
        pre, children, helpers = "", front["children"], front["helpers"]
        children = share_child_messages(children, doc["widgets"])
    else:
        pre, children, helpers, snapshot = split_legacy(host, store)
        schemas[store]["snapshot"] = snapshot
    models, attachments = [], []
    remaining = pre + root["rust"] + children + helpers
    for alias, kind in aliases.items():
        store_open, fields = declarations[kind]
        schema = schemas[kind]
        if multi:
            # Aliases belong to a module, not a type. A child may import
            # the same two stores in the opposite order from its parent.
            names = {a for item in doc["widgets"].values()
                     for a, ty in item.get("stores", {}).items() if ty == kind}
            fields_for_child = {}
            for index, cell in enumerate(package["cells"]):
                path = bindings.get(cell["name"], "")
                if path.startswith(alias + "."):
                    fields_for_child[index] = (path[len(alias)+1:], types[path])
        else:
            names, fields_for_child = {alias}, child_fields
        owner, attach, forwarding = child_bridge(
            kind, schema["store"], remaining, handlers, fields_for_child,
            required_events=required_events, aliases=names, root_alias=alias, qualified=multi)
        if owner:
            attachments.append(attach)
        model = f"#[derive(Clone, Debug, Default)]\n{store_open}{owner}{fields}\n}}\nimpl {kind} {{ fn new() -> Self {{ Self::default() }} }}\n"
        model += "impl " + kind + " {\n" + schema["snapshot"] + "\n}\n"
        models.append(model + forwarding)
    if attachments:
        component = component.replace("// @attach@", " ".join(attachments))
        # Pull the authoritative frame after a child dispatch. Copying
        # another child's stale alias back afterwards could undo changes in
        # a different Store made by the same AC transaction.
        keys = "|".join(map(re.escape, aliases))
        restore = (r"\1" if multi else r"\g<0>\n\1")
        component = re.sub(
            rf"(?m)^( +)self\.(?:{keys}) = (?:self\.\w+\.\w+\.clone\(\)|__child\.\w+);$",
            restore + "if self.__ac.1 != Some(self.__ac.0.borrow().version()) { self.__ac_sync(); }",
            component)
    component = project_view(component, helpers, face["fields"], package["cells"])
    (out/"root.rs").write_text(component, encoding="utf8")
    source = pre + component + "\n" + children + "".join(models) + helpers
    if any(f"impl Component for {kind}" in source for kind in aliases.values()):
        raise ValueError("residual Rust Store logic")
    return compact_snapshots(source)


def share_child_messages(children, widgets):
    # Each distinct Msg instantiates the entire View<Msg> mapping machinery.
    # For compiler-generated, identical single-action children the payload
    # carries no identity: the parent's distinct enum variants select the
    # target and each child's own on() still handles the action.
    first = {}

    def alias(match):
        widget, action = match.groups()
        if (widget == "App" or widgets.get(widget, {}).get("messages") != {action: []}
                or f"impl Component for {widget} {{\n    type Msg = {widget}Msg;" not in children):
            return match.group()
        name = first.setdefault(action, widget)
        if name == widget:
            return match.group()
        return f'pub use {name}Msg as {widget}Msg;'

    return re.sub(r'^#\[derive\(Clone, Debug, PartialEq\)\]\n'
                  r'pub enum (\w+)Msg \{\n    (\w+),\n\}$', alias, children, flags=re.M)


# Snapshot readers are generated for every component, even large Stores with
# hundreds of scalar fields. Outline the repeated allocation, insertion and
# prefixing paths. Match only the compiler's direct reads inside these methods.
_SNAPSHOT_VALUE = "auto_ui_runtime::ui::auto_val::Value"
_SNAPSHOT_MAP = f"std::collections::HashMap<String, {_SNAPSHOT_VALUE}>"
_SNAPSHOT = re.compile(
    r"^    fn state_snapshot\(&self\) -> " + re.escape(_SNAPSHOT_MAP) + r" \{\n.*?^    \}",
    re.M | re.S)
_SCALAR_READ = re.compile(
    r'^        m\.insert\("(\w+)"\.to_string\(\), ' + _SNAPSHOT_VALUE +
    r'::(str|Int|Bool|Float)\((&?self\.\w+(?: as f64)?)\)\);$', re.M)
_CHILD_READ = re.compile(
    r'^        for \(k, v\) in (self\.\w+\.state_snapshot\(\)) '
    r'\{ m\.insert\(format!\("\{\}\.\{\}", "(\w+)", k\), v\); \}$', re.M)


def compact_snapshots(source):
    used = set()

    def scalar(match):
        name, kind, expr = match.groups()
        used.add(kind)
        return f'        __ac_snapshot_{kind.lower()}(&mut m, "{name}", {expr});'

    def child(match):
        expr, name = match.groups()
        used.add("child")
        return f'        __ac_snapshot_child(&mut m, "{name}", {expr});'

    def snapshot(match):
        return _CHILD_READ.sub(child, _SCALAR_READ.sub(scalar, match.group()))

    source = _SNAPSHOT.sub(snapshot, source)
    for kind, ty in (("str", "&str"), ("Int", "i32"), ("Bool", "bool"),
                     ("Float", "f64"), ("child", _SNAPSHOT_MAP)):
        if kind not in used:
            continue
        body = ('for (k, v) in value { m.insert(format!("{}.{}", name, k), v); }'
                if kind == "child" else
                f'm.insert(name.to_string(), {_SNAPSHOT_VALUE}::{kind}(value));')
        source += (f'\n#[inline(never)]\nfn __ac_snapshot_{kind.lower()}('
                   f'm: &mut {_SNAPSHOT_MAP}, name: &str, value: {ty}) {{ {body} }}\n')
    return source


def split_legacy(host, store):
    a = host.index("#[derive(Clone, Debug, PartialEq)]\npub enum AppMsg {")
    b = host.index("// Auto-generated from Auto language", a)
    helper = host.find("#[allow(unused)]\nfn ", a, b)
    if helper >= 0:
        b = helper
    if host[a:b].count("impl Component for ") != 1 or "\nfn " in host[a:b]:
        raise ValueError("expected an isolated root module")
    first = host.index(f"pub enum {store}Msg {{")
    i = host.rindex("#[derive", 0, first)
    j = host.index("#[allow(unused)]\nfn ", host.index(f"impl Component for {store}"))
    if not a < b <= i < j or host[i:j].count("impl Component for ") != 1:
        raise ValueError("expected an isolated Store")
    begin = host.index("    fn state_snapshot(&self)", host.index(f"impl Component for {store}"))
    end = host.index("\n    }", begin) + len("\n    }")
    return host[:a], host[b:i], host[j:], host[begin:end]
