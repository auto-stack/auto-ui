"""Index an AutoUI Store package including its embedded service sources."""
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import re

from aace_ui_package import _blocks, _property, _string, resolve_theme_imports, MANIFEST

_LEX = re.compile(r'//[^\n]*|/\*.*?\*/|/\*|f?"(?:\\.|[^"\\])*"|`(?:\\.|[^`\\])*`|\$[A-Za-z0-9_]+|[A-Za-z_]\w*|0[xX][0-9a-fA-F]+|\d+\.\d+|\d+|'
                  r'->|=>|>=|<=|==|!=|\+=|-=|&&|\|\||\?\?|\.\.|\S', re.S)


def decode_string(token):
    if r'\u{' in token:
        token = re.sub(
            r'\\u\{([0-9a-fA-F]+)\}',
            lambda m: json.dumps(chr(int(m.group(1), 16)))[1:-1],
            token,
        )
    return json.loads(token, strict=False)


def check(ok, message):
    if not ok:
        raise ValueError(message)


@dataclass(frozen=True)
class Lexeme:
    text: str
    start: int
    end: int
    newline: bool


def lex(data):
    source = data.decode("utf-8")
    result, pos, offset = [], 0, 0
    for token in _LEX.finditer(source):
        word = token[0]
        check(word not in ('"', '/*'), "unterminated string or comment")
        if word.startswith(('//', '/*')):
            continue
        gap = source[pos:token.start()]
        start = offset + len(gap.encode())
        offset = start + len(word.encode())
        result.append(Lexeme(word, start, offset, "\n" in gap))
        pos = token.end()
    return result


class Reader:
    def __init__(self, tokens):
        self.tokens = tokens
        self.at = 0

    def peek(self, offset=0):
        pos = self.at + offset
        return self.tokens[pos].text if pos < len(self.tokens) else ""

    def take(self, word=None):
        value = self.peek()
        if not value or (word and value != word):
            where = self.tokens[self.at].start if value else "EOF"
            raise ValueError(f"expected {word}, found {value!r} at byte {where}")
        self.at += 1
        return value

    def accept(self, word):
        if self.peek() == word:
            self.take()
            return True
        return False

    def name(self):
        name = self.take()
        check(re.fullmatch(r'[A-Za-z_]\w*', name), f"expected name, got {name}")
        return name

    def block(self, opening="{"):
        self.take(opening)
        start = self.at
        stack = [opening]
        pairs = {"}": "{", "]": "[", ")": "("}
        while stack:
            word = self.take()
            if word in pairs:
                check(stack.pop() == pairs[word], "mismatched closing delimiter")
            elif word in pairs.values():
                stack.append(word)
        return self.tokens[start:self.at-1]

    def typename(self):
        if self.accept('['):
            # Fixed-length list declarations share the Store's list ABI.
            if self.peek().isdigit():
                self.take()
            self.take(']')
            return '[]' + self.typename()
        if self.accept('?'):
            return '?' + self.typename()
        if self.accept('~'):
            return '~' + self.typename()
        if self.accept('Stream'):
            self.take('<')
            ty = self.typename()
            self.take('>')
            return 'Stream<' + ty + '>'
        if self.accept('List'):
            if not self.accept('<'):
                return 'List'
            ty = self.typename()
            self.take('>')
            return '[]' + ty
        name = self.name()
        if self.accept('<'):
            parts = [self.typename()]
            while self.accept(','):
                parts.append(self.typename())
            self.take('>')
            return f"{name}<{','.join(parts)}>"
        return name

    def line(self):
        start = self.at
        while self.peek() and (self.at == start or not self.tokens[self.at].newline):
            if self.peek() in ("[", "(", "{"):
                self.block(self.peek())
            else:
                self.take()
        return self.tokens[start:self.at]


def is_store(root):
    if (root / "src/back").is_dir():
        return True
    front = root / "src/front"
    if front.is_dir():
        for p in front.glob("*.at"):
            raw = p.read_bytes()
            if re.search(rb'(?m)^\s*(?:pub\s+)?store\s+[A-Za-z_]\w*\s*\{', raw):
                return True
            if re.search(rb'(?m)^\s*var\s+[A-Za-z_]\w*\s*=\s*\[\s*\]', raw):
                return True
            if re.search(rb'(?m)^\s*var\s+[A-Za-z_]\w*\s+List\s*(?:<\s*[A-Z]|=|\r?\n|$)', raw):
                return True
    pac = root / "pac.at"
    if not pac.is_file():
        return False
    doc = _blocks(pac.read_bytes())
    for i, token in enumerate(doc):
        if token == "dep" and i + 2 < len(doc):
            dep_path = (pac.parent / _string(_property(doc[i + 2], "path"))).resolve()
            if (dep_path / "package.at").is_file():
                return True
    return False


def declarations(data):
    r = Reader(lex(data))
    while r.peek():
        start = r.tokens[r.at].start
        if r.accept('#'):
            r.block('[')
        public = r.accept('pub')
        kind = r.take()
        if kind == 'view':
            r.take('fn')
        if kind == 'use' and r.accept('.'):
            target_env = r.name()
            check(target_env == 'web', f"unsupported use.{target_env}")
            is_comp = r.accept('component')
            name = r.name()
            r.take('from')
            r.take()
            r.accept(';')
            yield (dict(name=name, kind='use_web' if is_comp else 'use_web_fn', public=public, start=start,
                        end=r.tokens[r.at - 1].end, result=None), [], [])
            continue
        if kind == 'design' and r.peek() == '{':
            body = r.block()
            yield (dict(name='design', kind='design', public=public, start=start,
                        end=r.tokens[r.at - 1].end, result=None), [], body)
            continue
        name = r.name()
        payload = []
        result = None
        if kind == "use":
            while r.accept('.'):
                name += '.' + r.name()
            if r.accept(':'):
                while True:
                    payload.append(r.name())
                    if not r.accept(','):
                        break
            body = []
        elif kind in ('widget', 'store', 'fn', 'type', 'view', 'tag'):
            if r.peek() == '(':
                payload = r.block('(')
            if kind == 'fn' and r.peek() not in ('{', ';'):
                result = r.typename()
            if kind == 'type':
                r.accept('=')
            if kind == 'fn' and r.peek() == ';':
                body = []
                is_extern = True
            else:
                body = r.block()
                is_extern = False
        elif kind in ('var', 'style'):
            if kind == 'var':
                result = r.typename()
            r.take('=')
            body = r.line()
            is_extern = False
        else:
            raise ValueError(f"unsupported Store package item {kind!r} at byte {start}")
        r.accept(';')
        item_dict = dict(name=name, kind=kind, public=public, start=start,
                         end=r.tokens[r.at - 1].end, result=result)
        if kind == 'fn' and is_extern:
            item_dict["extern"] = True
        yield (item_dict, payload, body)


def _routes(tokens):
    """Only a top-level widget section can declare a page."""
    r = Reader(tokens)
    routes = {}
    shapes = set()
    while r.peek():
        if r.peek() in ("(", "{", "["):
            r.block(r.peek())
            continue
        if not r.accept("routes"):
            r.take()
            continue
        check(not routes, "duplicate routes section")
        rules = Reader(r.block())
        while rules.peek():
            path = json.loads(rules.take())
            check(isinstance(path, str) and path.startswith("/"), "expected absolute route")
            segments = path[1:].split("/") if path != "/" else []
            params = [s[1:] for s in segments if s.startswith(":")]
            check(all(re.fullmatch(r":?[A-Za-z_0-9-]+", s) for s in segments)
                  and len(params) == len(set(params)), f"invalid route {path}")
            shape = tuple(":" if s.startswith(":") else s for s in segments)
            check(shape not in shapes, f"duplicate route {path}")
            shapes.add(shape)
            rules.take("->")
            rules.take("use")
            routes[path] = "pages." + rules.name()
            rules.accept(",")
        check("/" in routes, "routes need a home page")
    return routes


def _endpoints(module):
    from aace_store_frontend import canonical
    data = Path(module["path"]).read_bytes()
    check(sha256(data).hexdigest() == module["sha256"], "API changed during resolution")
    endpoints = []
    seen = set()
    for item in canonical(data)[1]:
        if item["kind"] == "api":
            pair = item["method"], item["path"]
            check(pair not in seen, f"duplicate endpoint {pair}")
            seen.add(pair)
            endpoints.append({key: item[key] for key in ("method", "path", "function")})
    return endpoints


def _module(path, back=False):
    data = path.read_bytes()
    imports, defs, exports = {}, [], []
    routes = {}
    for item, args, body in declarations(data):
        name = item["name"]
        if item["kind"] in ('use_web', 'use_web_fn'):
            defs.append(item)
        elif item["kind"] == 'design':
            continue
        elif item["kind"] == 'use':
            target = name if name.startswith(("auto.", "std.")) else ('back.' + name if back else name)
            if target in imports:
                for arg in args:
                    if arg not in imports[target]:
                        imports[target].append(arg)
            else:
                imports[target] = list(args)
        else:
            check(not any(d["name"] == name for d in defs), f"duplicate {name} in {path}")
            if item["kind"] == "widget":
                mapping = _routes(body)
                check(not (mapping and routes), "multiple route widgets")
                routes.update(mapping)
            defs.append(item)
            if item["public"] or item["kind"] in ("widget", "store", "type"):
                exports.append(name)
    return dict(path=str(path), sha256=sha256(data).hexdigest(), bytes=len(data),
                imports=imports, declarations=defs, exports=exports, routes=routes)


def _resolve_dep_path(pac_dir, raw_rel):
    cand = (pac_dir / raw_rel)
    if cand.exists():
        return cand.resolve(strict=True)
    if raw_rel.startswith("../"):
        tail = raw_rel[3:]
        cur = pac_dir.resolve()
        for _ in range(6):
            cur = cur.parent
            alt = cur / tail
            if alt.exists():
                return alt.resolve(strict=True)
    return cand.resolve(strict=True)


def _store_deps(pac, doc):
    from aace_app_package import _dependencies
    deps = {}
    for i, token in enumerate(doc):
        if token != "dep":
            continue
        name, value = doc[i+1:i+3]
        check(name not in deps, "duplicate dependency")
        path = _resolve_dep_path(pac.parent, _string(_property(value, "path")))
        if (path / MANIFEST).is_file() or (path / "src/front").is_dir():
            deps.update(_dependencies(pac, doc[i:i+3]))
            continue
        dep = path / "pac.at"
        if (path / "package.at").is_file():
            desc = _blocks(dep.read_bytes())
            check(name.replace("_", "-") == _string(_property(desc, "name")).replace("_", "-"),
                  f"package alias mismatch {name}")
            modules = {f.stem: dict(path=str(f), sha256=sha256(f.read_bytes()).hexdigest())
                       for f in sorted(path.glob("*.at")) if f != dep and f.name != "package.at"}
            check(bool(modules), f"empty widget package {name}")
            deps[name] = dict(root=str(path), pac=str(dep), pac_sha256=sha256(dep.read_bytes()).hexdigest(),
                              name=name, version=_string(_property(desc, "version")), modules=modules)
        elif dep.is_file():
            desc = _blocks(dep.read_bytes())
            modules = {}
            for f in sorted(path.rglob("*.at")):
                if f == dep or f.name == "package.at":
                    continue
                rel = f.relative_to(path).with_suffix("")
                mkey = ".".join(rel.parts)
                modules[mkey] = dict(path=str(f), sha256=sha256(f.read_bytes()).hexdigest())
            check(bool(modules), f"empty library package {name}")
            deps[name] = dict(root=str(path), pac=str(dep), pac_sha256=sha256(dep.read_bytes()).hexdigest(),
                              name=name, version=_string(_property(desc, "version")), modules=modules)
        else:
            raise ValueError(f"unresolved Store dependency {name}")
    return deps


def resolve_store(root, entry):
    pac = root / "pac.at"
    raw = pac.read_bytes()
    doc = _blocks(raw)
    deps = _store_deps(pac, doc)
    modules = {}
    for side in ("front", "back"):
        side_dir = root / "src" / side
        if not side_dir.is_dir():
            continue
        for path in sorted(side_dir.glob("*.at")):
            key = ("back." if side == 'back' else '') + path.stem
            check(re.fullmatch(r"\w+", path.stem), f"invalid module {path}")
            modules[key] = _module(path, side == "back")
        if side == "back":
            for sub in sorted(side_dir.iterdir()):
                mod_at = sub / "mod.at"
                if sub.is_dir() and mod_at.is_file():
                    check(re.fullmatch(r"\w+", sub.name), f"invalid module {mod_at}")
                    modules["back." + sub.name] = _module(mod_at, True)
    has_extern_fn = any(
        d.get("extern") for m in modules.values() for d in m["declarations"]
    )
    rust_sidecars = {}
    rust_sidecar_deps = []
    if has_extern_fn:
        for i, tok in enumerate(doc):
            if tok == "rust_sidecar" and i + 1 < len(doc) and isinstance(doc[i + 1], list):
                blk = doc[i + 1]
                in_deps = False
                for j, bt in enumerate(blk):
                    if bt == "deps":
                        in_deps = True
                    elif bt == "modules":
                        in_deps = False
                    elif isinstance(bt, str) and bt.startswith('"') and ":" in bt:
                        raw_s = _string(bt)
                        sname, srel = raw_s.split(":", 1)
                        if in_deps:
                            if srel.startswith("path:"):
                                dpath = (root / srel[5:]).resolve()
                                if dpath.is_dir():
                                    rust_sidecar_deps.append((sname, f'{{ path = "{dpath.as_posix()}" }}'))
                            elif srel.lstrip().startswith("{"):
                                rust_sidecar_deps.append((sname, srel.replace("'", '"')))
                            else:
                                rust_sidecar_deps.append((sname, f'"{srel}"'))
                        else:
                            spath = (root / srel).resolve(strict=True)
                            rust_sidecars[sname] = dict(
                                name=sname, path=str(spath),
                                sha256=sha256(spath.read_bytes()).hexdigest(),
                            )
    # Resolve sibling subdirectories under src/front (e.g. components/) referenced by imports.
    front_dir = root / "src/front"
    subdir_files = {}
    for sub in sorted(front_dir.iterdir()):
        if sub.is_dir():
            for child in sorted(sub.glob("*.at")):
                if child.name not in ("pac.at", "package.at"):
                    subdir_files[f"{sub.name}.{child.stem}"] = child
    changed_sub = True
    while changed_sub:
        changed_sub = False
        for mod_key, mod in list(modules.items()):
            prefix = mod_key.rsplit(".", 1)[0] + "." if "." in mod_key and not mod_key.startswith("back.") else ""
            for target in list(mod["imports"]):
                qualified = prefix + target if prefix and (prefix + target) in subdir_files else target
                if qualified in subdir_files and qualified not in modules:
                    modules[qualified] = _module(subdir_files[qualified])
                    changed_sub = True
                if qualified != target and qualified in subdir_files:
                    mod["imports"][qualified] = mod["imports"].pop(target)
    check(entry.stem in modules, "missing Store entry")
    routes = modules[entry.stem]["routes"]
    pages = root / "src/front/pages"
    filenames = {f"pages.{child.stem}": child for child in sorted(pages.glob("*.at"))}
    for key in dict.fromkeys(routes.values()):
        check(key in filenames, f"unresolved route module {key}")
        module = _module(filenames[key])
        widgets = [item["name"] for item in module["declarations"] if item["kind"] == "widget"]
        check(key.split(".")[1] in widgets, f"missing page widget {key}")
        check(not module["routes"], f"nested routes not supported: {key}")
        modules[key] = module
    # Local widget packages expose the root widget (single-widget package) or
    # whichever widgets from the library are referenced in the app's or
    # dependency widgets' views (fixpoint for transitive widget packages).
    def _scan_refs(mod_infos):
        kebab, ident = set(), set()
        for mod_key, mod_info in mod_infos.items():
            if mod_key.startswith("back."):
                continue
            mod_tokens = lex(Path(mod_info["path"]).read_bytes())
            ident.update(t.text for t in mod_tokens)
            i = 0
            while i < len(mod_tokens) - 2:
                if mod_tokens[i + 1].text == "-":
                    parts = [mod_tokens[i].text]
                    j = i + 1
                    while j + 1 < len(mod_tokens) and mod_tokens[j].text == "-":
                        parts.append(mod_tokens[j + 1].text)
                        kebab.add("_".join(parts))
                        j += 2
                    i = j
                else:
                    i += 1
        return kebab, ident

    # Also discover widget-level `use { package: <alias> from "<rel>" }` packages
    # (and their transitive deps) not listed directly in root pac.at.
    def _discover_inline_deps(mod_infos):
        added = False
        for mod_info in list(mod_infos.values()):
            p = Path(mod_info["path"])
            text = p.read_text(encoding="utf-8", errors="ignore")
            for m in re.finditer(r'use\s*\{\s*package\s*:\s*([A-Za-z_]\w*)\s+from\s+"([^"]+)"\s*\}', text):
                alias, rel = m.group(1), m.group(2)
                if alias in deps:
                    continue
                target_dir = (p.parent / rel).resolve()
                if not target_dir.is_dir() or not (target_dir / "package.at").is_file():
                    continue
                dep_pac = target_dir / "pac.at"
                ver = "0.0.0"
                if dep_pac.is_file():
                    desc = _blocks(dep_pac.read_bytes())
                    ver = _string(_property(desc, "version"))
                mods = {f.stem: dict(path=str(f), sha256=sha256(f.read_bytes()).hexdigest())
                        for f in sorted(target_dir.glob("*.at")) if f != dep_pac and f.name != "package.at"}
                if mods:
                    deps[alias] = dict(
                        root=str(target_dir),
                        pac=str(dep_pac) if dep_pac.is_file() else str(target_dir / "package.at"),
                        pac_sha256=sha256((dep_pac if dep_pac.is_file() else target_dir / "package.at").read_bytes()).hexdigest(),
                        name=alias, version=ver, modules=mods, inline=True,
                    )
                    added = True
        return added

    resolved_deps = set()
    loaded_dep_stems = set()
    changed_deps = True
    while changed_deps:
        changed_deps = _discover_inline_deps(modules)
        used_kebab, used_ident = _scan_refs(modules)
        used_ident_low = {u.lower() for u in used_ident}
        for alias, dep in list(deps.items()):
            if not (Path(dep["root"]) / "package.at").is_file():
                continue
            available = dep["modules"]
            if alias in available:
                pending = [alias]
            else:
                explicit_stems = {
                    t.split(".", 1)[1]
                    for m in modules.values()
                    for t in m["imports"]
                    if t.startswith(alias + ".")
                }
                pending = [stem for stem in available
                           if stem in used_kebab or stem in used_ident
                           or stem in explicit_stems
                           or stem.replace("_", "").lower() in used_ident_low
                           or "".join(w.capitalize() for w in stem.split("_")) in used_ident]
            pending = [s for s in pending if (alias, s) not in loaded_dep_stems]
            if not pending:
                continue
            resolved_deps.add(alias)
            changed_deps = True
            seen = set()
            while pending:
                key = pending.pop()
                if key in seen or (alias, key) in loaded_dep_stems:
                    continue
                seen.add(key)
                loaded_dep_stems.add((alias, key))
                if key in modules:
                    if modules[key]["sha256"] == available[key]["sha256"] or dep.get("inline"):
                        continue
                    raise ValueError(f"ambiguous widget dependency {key}")
                widget = _module(Path(available[key]["path"]))
                check(widget["sha256"] == available[key]["sha256"], f"dependency changed: {key}")
                widget["dependency"] = alias
                modules[key] = widget
                pending.extend(name for name in widget["imports"] if name in available)
    for alias, dep in deps.items():
        if (Path(dep["root"]) / "package.at").is_file() and not dep.get("inline"):
            check(alias in resolved_deps, f"no referenced widgets in dependency {alias}")
    stores = [k for k, m in modules.items() if any(d["kind"] == "store" for d in m["declarations"])]
    has_widget_pkg = any((Path(dep["root"]) / "package.at").is_file() for dep in deps.values())
    has_dynamic_list = any(
        re.search(rb'(?m)^\s*var\s+[A-Za-z_]\w*(?:\s*=\s*\[\s*\]|\s+List\s*(?:<\s*[A-Z]|=|\r?\n|$))', Path(m["path"]).read_bytes())
        for m in modules.values()
    )
    has_back = (root / "src/back").is_dir()
    check((len(stores) >= 1 or has_widget_pkg or has_dynamic_list or has_back) and entry.stem in modules,
          "expected at least one Store or widget package and one root")
    theme_names = []
    checked_mods = set()
    while len(checked_mods) < len(modules):
        for key, module in list(modules.items()):
            if key in checked_mods:
                continue
            checked_mods.add(key)
            for target, names in module["imports"].items():
                if target in ('auto.json', 'std.json', 'auto.math', 'auto.fs', 'auto.file',
                              'auto.image', 'auto.path', 'auto.process', 'auto.env', 'std.env',
                              'auto.rand', 'auto.sqlite', 'auto.http', 'std.http', 'auto.time',
                              'std.time', 'auto.hash', 'auto.term'):
                    continue
                if target == 'themes.themes':
                    theme_names.extend(names)
                    continue
                if target == "store" and not key.startswith("back."):
                    origin = modules[stores[0]]
                elif target in modules:
                    origin = modules[target]
                else:
                    alias, _, child = target.partition('.')
                    if child in modules and modules[child].get("dependency") == alias:
                        origin = modules[child]
                    else:
                        origin = deps.get(alias, {}).get("modules", {}).get(child)
                        if origin is not None and "exports" not in origin:
                            parsed = _module(Path(origin["path"]))
                            parsed["dependency"] = alias
                            mkey = target if "." in child else child
                            modules[mkey] = parsed
                            origin = parsed
                check(origin is not None, f"{key}: unknown module {target}")
                available = set(origin.get("exports", []))
                sibling = (not target.startswith("back.") and not key.startswith("back.")
                           and (target in modules or origin.get("dependency") is not None))
                if sibling and names:
                    # Front modules and workspace UI/brick dependencies share helper
                    # declarations even when some symbols are marked pub (e.g. notesfp).
                    available = available | {d["name"] for d in origin["declarations"]
                                             if d["kind"] in ("fn", "type", "widget", "node")}
                    module.setdefault("legacy_imports", {})[target] = names.copy()
                missing = set(names) - available
                check(not missing, f"{key}: {target} does not export {sorted(missing)}")
    endpoints = _endpoints(modules["back.api"]) if "back.api" in modules else []
    # db imports API types while API imports db functions. Resolve signatures
    # before bodies, avoiding a cycle in the value initialization order.
    themes = resolve_theme_imports(pac, raw, list(dict.fromkeys(theme_names)))
    inputs = {"pac.at": sha256(raw).hexdigest(), "theme": themes["identity_digest"],
              "theme-manifest": themes["manifest_sha256"]}
    for key, module in modules.items():
        inputs[key] = module["sha256"]
    for alias, dep in deps.items():
        inputs[f"dep/{alias}/pac.at"] = dep["pac_sha256"]
        for name, m in dep.get("modules", {}).items():
            inputs[f"dep/{alias}/{name}"] = m["sha256"]
    for sname, sc in rust_sidecars.items():
        inputs[f"sidecar/{sname}"] = sc["sha256"]
    order = [key for key in modules if key != entry.stem] + [entry.stem]
    stamp = sha256(json.dumps([entry.stem, inputs], sort_keys=True).encode()).hexdigest()
    media_root = _string(_property(doc, "media_root")) if "media_root" in doc else None
    return dict(schema="aace.ui-package-input/1", scope="local-service", name=_string(_property(doc, "name")),
                version=_string(_property(doc, "version")), pac=str(pac), pac_sha256=inputs["pac.at"],
                root=str(root), entry=str(entry), entry_module=entry.stem, modules=modules,
                routes=routes, endpoints=endpoints, order=order, media_root=media_root,
                rust_sidecars=rust_sidecars,
                rust_sidecar_deps=rust_sidecar_deps,
                unreferenced=sorted(filenames.keys() - modules.keys()),
                store={"module": stores[0] if stores else None, "modules": stores},
                dependencies=deps, themes=themes,
                summary=dict(modules=len(modules), source_bytes=sum(m["bytes"] for m in modules.values())),
                package_sha256=stamp)
