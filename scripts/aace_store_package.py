"""Index an AutoUI Store package including its embedded service sources."""
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import re

from aace_ui_package import _blocks, _property, _string, resolve_theme_imports, MANIFEST

_LEX = re.compile(r'//[^\n]*|/\*.*?\*/|/\*|f?"(?:\\.|[^"\\])*"|[A-Za-z_]\w*|\d+|'
                  r'->|=>|>=|<=|==|!=|\+=|-=|&&|\|\||\S', re.S)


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
            self.take(']')
            return '[]' + self.typename()
        if self.accept('?'):
            return '?' + self.typename()
        if self.accept('List'):
            if not self.accept('<'):
                return 'List'
            ty = self.typename()
            self.take('>')
            return '[]' + ty
        return self.name()

    def line(self):
        start = self.at
        while self.peek() and (self.at == start or not self.tokens[self.at].newline):
            if self.peek() in ("[", "(", "{"):
                self.block(self.peek())
            else:
                self.take()
        return self.tokens[start:self.at]


def is_store(root):
    return any(re.search(rb'(?m)^\s*(?:pub\s+)?store\s+[A-Za-z_]\w*\s*\{', p.read_bytes())
               for p in (root / "src/front").glob("*.at"))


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
        name = r.name()
        payload = []
        result = None
        if kind == "use":
            if r.accept('.'):
                name += '.' + r.name()
            if r.accept(':'):
                while True:
                    payload.append(r.name())
                    if not r.accept(','):
                        break
            body = []
        elif kind in ('widget', 'store', 'fn', 'type', 'view'):
            if r.peek() == '(':
                payload = r.block('(')
            if kind == 'fn' and r.peek() != '{':
                result = r.typename()
            if kind == 'type':
                r.accept('=')
            body = r.block()
        elif kind in ('var', 'style'):
            if kind == 'var':
                result = r.typename()
            r.take('=')
            body = r.line()
        else:
            raise ValueError(f"unsupported Store package item {kind!r} at byte {start}")
        r.accept(';')
        yield (dict(name=name, kind=kind, public=public, start=start,
                    end=r.tokens[r.at - 1].end, result=result), payload, body)


def _module(path, back=False):
    data = path.read_bytes()
    imports, defs, exports = {}, [], []
    for item, args, _ in declarations(data):
        name = item["name"]
        if item["kind"] == 'use':
            target = 'back.' + name if back else name
            check(target not in imports, f"duplicate import {target}")
            imports[target] = args
        else:
            check(not any(d["name"] == name for d in defs), f"duplicate {name} in {path}")
            defs.append(item)
            if item["public"] or item["kind"] in ("widget", "store"):
                exports.append(name)
    return dict(path=str(path), sha256=sha256(data).hexdigest(), bytes=len(data),
                imports=imports, declarations=defs, exports=exports)


def _store_deps(pac, doc):
    from aace_app_package import _dependencies
    deps = {}
    for i, token in enumerate(doc):
        if token != "dep":
            continue
        name, value = doc[i+1:i+3]
        check(name not in deps, "duplicate dependency")
        path = (pac.parent / _string(_property(value, "path"))).resolve(strict=True)
        if (path / MANIFEST).is_file() or (path / "src/front").is_dir():
            deps.update(_dependencies(pac, doc[i:i+3]))
            continue
        dep = path / "pac.at"
        check((path / "package.at").is_file(), f"unresolved Store dependency {name}")
        desc = _blocks(dep.read_bytes())
        check(name == _string(_property(desc, "name")), f"package alias mismatch {name}")
        modules = {f.stem: dict(path=str(f), sha256=sha256(f.read_bytes()).hexdigest())
                   for f in sorted(path.glob("*.at")) if f != dep}
        check(name in modules, f"missing root module {name}")
        deps[name] = dict(root=str(path), pac=str(dep), pac_sha256=sha256(dep.read_bytes()).hexdigest(),
                          name=name, version=_string(_property(desc, "version")), modules=modules)
    return deps


def resolve_store(root, entry):
    pac = root / "pac.at"
    raw = pac.read_bytes()
    doc = _blocks(raw)
    deps = _store_deps(pac, doc)
    modules = {}
    for side in ("front", "back"):
        for path in sorted((root / "src" / side).glob("*.at")):
            key = ("back." if side == 'back' else '') + path.stem
            check(re.fullmatch(r"\w+", path.stem), f"invalid module {path}")
            modules[key] = _module(path, side == "back")
    # Local widget packages expose the root widget and its sibling helpers.
    for alias, dep in deps.items():
        if not (Path(dep["root"]) / "package.at").is_file():
            continue
        for key, item in dep["modules"].items():
            if key == 'package':
                continue
            check(key not in modules, f"ambiguous widget dependency {key}")
            widget = _module(Path(item["path"]))
            widget["dependency"] = alias
            modules[key] = widget
    stores = [k for k, m in modules.items() if any(d["kind"] == "store" for d in m["declarations"])]
    check(len(stores) == 1 and entry.stem in modules, "expected one Store and one root")
    theme_names = []
    for key, module in modules.items():
        for target, names in module["imports"].items():
            if target == 'auto.json' and not names:
                continue
            if target == 'themes.themes':
                theme_names.extend(names)
                continue
            if target in modules:
                origin = modules[target]
            else:
                alias, _, child = target.partition('.')
                origin = deps.get(alias, {}).get("modules", {}).get(child)
            check(origin is not None, f"{key}: unknown module {target}")
            missing = set(names) - set(origin.get("exports", []))
            check(not missing, f"{key}: {target} does not export {sorted(missing)}")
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
    order = [key for key in modules if key != entry.stem] + [entry.stem]
    stamp = sha256(json.dumps([entry.stem, inputs], sort_keys=True).encode()).hexdigest()
    return dict(schema="aace.ui-package-input/1", scope="local-service", name=_string(_property(doc, "name")),
                version=_string(_property(doc, "version")), pac=str(pac), pac_sha256=inputs["pac.at"],
                root=str(root), entry=str(entry), entry_module=entry.stem, modules=modules,
                order=order, unreferenced=[], store={"module": stores[0]}, dependencies=deps, themes=themes,
                summary=dict(modules=len(modules), source_bytes=sum(m["bytes"] for m in modules.values())),
                package_sha256=stamp)
